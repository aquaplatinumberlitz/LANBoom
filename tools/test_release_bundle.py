"""Kiểm quy trình gom và xác thực 3 archive phát hành từ fixture nhỏ."""
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))

import player_package as player
import release_bundle as release
import rust_service_package as server
from test_kr_pack_install import fake_recipe
from test_player_package import fake_elf, fake_gui_pe, fake_pe, file_pin


class ReleaseTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name)
        cls.local = cls.root / 'local'
        cls.local.mkdir()
        cls.inputs = {kind: cls.local / name for kind, (name, _, _) in release.ARTIFACTS.items()}
        for windows in (True, False):
            suffix = '.exe' if windows else ''
            platform = 'win' if windows else 'linux'
            binary = fake_pe() if windows else fake_elf()
            binaries = cls.local / f'binaries-{platform}'
            binaries.mkdir()
            for name in ('kr-service', 'kr-admin', 'kr-launch-identity', 'boom-server', 'kr-companion', 'kr-load'):
                (binaries / (name + suffix)).write_bytes(binary)
            program = file_pin(binaries / ('kr-companion' + suffix))
            cert = binaries / 'public.der'
            cert.write_bytes(b'Public certificate fixture')
            staging = cls.local / f'player-{platform}'
            staging.mkdir()
            (staging / 'manifest.json').write_text('{"schema": "kre-player-package-v1"}\n', encoding='utf-8')
            pin = player.digest(staging / 'manifest.json')
            spec = dict(launcher=program, companion=program, ports=list(player.KR_PORTS),
                        certificate=file_pin(cert), prelogin_certificate=file_pin(cert),
                        server='127.0.0.1:2000', prelogin_server='127.0.0.1:2001')
            python = None
            if windows:
                python = cls.local / 'python.zip'
                with zipfile.ZipFile(python, 'w') as zipped:
                    zipped.writestr('python.exe', fake_pe())
            target = 'x86_64-pc-windows-gnu' if windows else 'x86_64-unknown-linux-gnu'
            package = cls.local / f'server-{platform}'
            with patch.object(server, 'WINDOWS_PYTHON_SHA256', player.digest(python) if python else None):
                server.build(fake_recipe(cls.local / f'wire-{platform}'), binaries, package, target,
                             pack_scope='full-game', self_host=True, pack_data=server.FULL_GAME_DATA, windows_python=python)
            if not windows:
                server.write_server_archive(package, cls.inputs['server_linux'], windows=False, root_name='BoomServer')

            if windows:
                setup_exe = cls.local / 'LANBoom-Setup.exe'
                setup_exe.write_bytes(fake_gui_pe())
                player.windows_runtime(spec, staging, pin)
                player.write_windows_installer(staging, cls.inputs['win_setup'],
                                               setup_exe=setup_exe, boom_server=package)
            else:
                player.linux_runtime(spec, staging, pin)
                player.write_linux_archive(staging, cls.inputs['linux_player'])

    def cli(self, *args):
        with (patch.object(release, 'ROOT', self.root), patch.object(sys, 'argv', ['release_bundle.py', *args]),
              redirect_stdout(StringIO()) as printed):
            release.main()
        return json.loads(printed.getvalue())

    def test_build_and_verify_cli_and_detect_a_one_byte_edit(self):
        output = self.local / 'Bản phát hành tiếng Việt'
        flags = [arg for kind, path in self.inputs.items() for arg in ('--' + kind.replace('_', '-'), str(path))]
        manifest = self.cli(*flags, '--out-dir', str(output), '--version', 'v1.2.3')
        self.assertEqual(manifest['schema'], 'kre-release-bundle-v2')
        self.assertEqual(manifest['version'], 'v1.2.3')
        self.assertEqual(self.cli('--verify-dir', str(output)), manifest)
        self.assertEqual(json.loads((output / 'release-manifest.json').read_text()), manifest)
        expected_sums = []
        for (kind, (name, platform, role)), row in zip(release.ARTIFACTS.items(), manifest['artifacts'], strict=True):
            pin = player.digest(self.inputs[kind])
            self.assertEqual(row, dict(filename=name, sha256=pin, bytes=self.inputs[kind].stat().st_size,
                                       platform=platform, role=role))
            expected_sums.append(f'{pin}  {name}')
        self.assertEqual((output / 'SHA256SUMS.txt').read_text().splitlines(), expected_sums)

        artifact = output / self.inputs['win_setup'].name
        with artifact.open('r+b') as stream:
            byte = stream.read(1)
            stream.seek(0)
            stream.write(bytes([byte[0] ^ 1]))
        with redirect_stderr(StringIO()) as error, self.assertRaises(SystemExit) as failure:
            self.cli('--verify-dir', str(output))
        self.assertEqual(failure.exception.code, 1)
        self.assertIn('không khớp manifest', error.getvalue())

    def test_verify_checks_both_metadata_files(self):
        output = self.local / 'metadata'
        manifest = release.build_bundle(self.inputs, output, 'v2')
        sums = output / 'SHA256SUMS.txt'
        original = sums.read_bytes()
        sums.write_bytes(original.replace(b'  ', b' ', 1))
        with self.assertRaisesRegex(ValueError, 'SHA256SUMS'):
            release.verify_dir(output)
        sums.write_bytes(original)
        manifest['artifacts'][0]['platform'] = 'linux'
        (output / 'release-manifest.json').write_text(json.dumps(manifest), encoding='utf-8')
        with self.assertRaisesRegex(ValueError, 'artifact'):
            release.verify_dir(output)

    def test_extracts_player_archives_into_unicode_path_and_checks_their_payload(self):
        with tempfile.TemporaryDirectory() as temp:
            for kind in ('win_setup', 'linux_player'):
                parent = Path(temp) / kind
                parent.mkdir()
                target = parent / 'Thư mục LANBoom Tiếng Việt'
                release.extract_archive(self.inputs[kind], target, windows=kind != 'linux_player')
                root = target / 'LANBoom' if kind == 'win_setup' else target
                self.assertEqual(player.preflight(root)['manifest_sha256'], player.digest(root / 'data/manifest.json'))
                (root / 'data/manifest.json').write_text('{}', encoding='utf-8')
                with self.assertRaises(ValueError):
                    player.preflight(root)

    def test_rejects_bad_input_archive_without_publishing(self):
        bad = self.local / 'wrong-windows.zip'
        with zipfile.ZipFile(self.inputs['win_setup']) as original, zipfile.ZipFile(bad, 'w') as modified:
            for name in original.namelist():
                content = original.read(name) if name != 'LANBoom-Setup.exe' else fake_gui_pe(subsystem=3)
                modified.writestr(name, content)
        output = self.local / 'rejected'
        with self.assertRaisesRegex(ValueError, 'WINDOWS_GUI'):
            release.build_bundle(self.inputs | {'win_setup': bad}, output, 'v1')
        self.assertFalse(output.exists())

    def test_extract_rejects_unsafe_archive_members(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            bad_zip = root / 'bad.zip'
            with zipfile.ZipFile(bad_zip, 'w') as zipped:
                zipped.writestr('../escape', b'Unsafe fixture')
            with self.assertRaises(ValueError):
                release.extract_archive(bad_zip, root / 'zip-target', windows=True)
            bad_tar = root / 'bad.tar.gz'
            with tarfile.open(bad_tar, 'w:gz') as tar:
                entry = tarfile.TarInfo('archived-link')
                entry.type = tarfile.SYMTYPE
                entry.linkname = 'outside'
                tar.addfile(entry)
            with self.assertRaises(ValueError):
                release.extract_archive(bad_tar, root / 'tar-target', windows=False)
            self.assertFalse((root / 'escape').exists())


if __name__ == '__main__':
    unittest.main()
