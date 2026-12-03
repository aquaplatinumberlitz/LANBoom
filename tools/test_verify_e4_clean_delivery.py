"""Exercise the five archive smoke pipeline and its failure cleanup without Cargo/Docker."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

from test_player_package import fake_elf, fake_pe, file_pin, index

import verify_e4_clean_delivery as verifier


def binaries_fixture(root):
    directories = []
    for platform, suffix, header, names in (
        ('linux', '', fake_elf(), verifier.LINUX_BINS),
        ('windows', '.exe', fake_pe(), verifier.WINDOWS_BINS),
    ):
        directory = root / f'bins-{platform}'
        directory.mkdir()
        for name in names:
            (directory / (name + suffix)).write_bytes(header)
        directories.append(directory)
    return directories


def player_fixture(root):
    base = root / 'base'
    base.mkdir(parents=True)
    (base / 'fx.idd').write_bytes(b'KR')
    (base / 'fx.idx').write_bytes(index(0, 2))
    (base / 'nm.bik').write_bytes(b'fixture video')
    languages = {}
    for language in ('vi', 'en', 'ko'):
        directory = root / language
        directory.mkdir()
        executable = directory / 'CA.exe'
        executable.write_bytes(fake_pe())
        (directory / 'csysstr.ssd').write_text(language, encoding='utf-8')
        languages[language] = dict(encoding='949x', data=str(directory), fonts=str(directory),
                                   video=file_pin(base / 'nm.bik'), executable=file_pin(executable),
                                   index_stage='base', images='pending')
    return dict(base=str(base), languages=languages)


class CleanDeliveryTests(unittest.TestCase):
    def test_release_wine_check_rejects_slot_only_and_checks_loader_modes(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            wine = root / 'data/wine'
            config = {'wine': 'wine/bin/wine'}
            for name, content in {
                'bin/wine': b'#!/bin/sh\nexec /usr/bin/wine "$@"\n',
                'bin/wineserver': fake_elf(), 'lib/wine/x86_64-unix/ntdll.so': fake_elf(),
                'share/wine/wine.inf': b'data',
            }.items():
                path = wine / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(content)
                path.chmod(0o755)
            with self.assertRaisesRegex(ValueError, 'ELF64'):
                verifier.check_portable_wine(root, config)
            (wine / 'bin/wine').write_bytes(fake_elf())
            verifier.check_portable_wine(root, config)
            (wine / 'bin/wineserver').chmod(0o644)
            with self.assertRaisesRegex(ValueError, '0755.*wineserver'):
                verifier.check_portable_wine(root, config)

    def test_dry_fixture_cli_checks_five_archives_then_removes_scratch(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / 'kết quả.json'
            script = Path(verifier.__file__)
            result = subprocess.run(
                [sys.executable, '-B', str(script), '--dry-fixture', '--out-summary', str(output)],
                cwd=directory, capture_output=True, text=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            summary = json.loads(output.read_bytes())
            self.assertEqual(summary['status'], 'passed')
            self.assertEqual({item['filename'] for item in summary['artifacts']}, {
                'BoomServer-Linux.tar.gz', 'BoomServer-Windows.zip', 'LANBoom-Windows-Setup.zip',
                'LANBooM_client.zip', 'LANBoom-Linux.tar.gz',
            })
            for row in summary['artifacts']:
                self.assertGreater(row['bytes'], 0)
                self.assertRegex(row['sha256'], '^[0-9a-f]{64}$')
            self.assertEqual(set(summary['release_metadata']), {'SHA256SUMS.txt', 'release-manifest.json'})
            self.assertTrue(summary['unicode_path_verified'])
            self.assertFalse(summary['docker_s1_verified'])
            self.assertEqual(summary['binaries'], 'synthetic')
            self.assertTrue(summary['scratch_removed'])
            self.assertGreater(summary['deleted_bytes'], 0)
            scratch = result.stderr.split('E4 scratch: ', 1)[1].splitlines()[0]
            self.assertFalse((verifier.ROOT / 'local' / scratch).exists())

    def test_failed_preflight_does_not_report_unicode_success_and_cleans_scratch(self):
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / 'result.json'
            with patch.object(verifier, 'check_installer', side_effect=ValueError('fixture failure')):
                self.assertEqual(verifier.main(['--dry-fixture', '--out-summary', str(output)]), 1)
            summary = json.loads(output.read_bytes())
            self.assertEqual(summary['status'], 'failed')
            self.assertFalse(summary['unicode_path_verified'])
            self.assertTrue(summary['scratch_removed'])
            self.assertGreater(summary['deleted_bytes'], 0)

    def test_s1_accepts_timestamp_first_and_requires_both_clean_stops(self):
        output = (
            'Docker build output\n'
            '{"at_unix_ms":1,"delivery":{"received":48},"event":"delivery","passed":true}\n'
            '{"at_unix_ms":2,"event":"load_complete","players":2,"rooms":1}\n'
            'S1 Docker (offline loopback, prebuilt JSON): persistent pinned invite\n'
        )
        self.assertEqual(verifier.s1_delivery(output, ['0', '0']), {'received': 48})
        with self.assertRaisesRegex(ValueError, 'exits'):
            verifier.s1_delivery(output, ['0', '137'])

    def test_docker_cleanup_uses_only_the_run_resource_names(self):
        ident = 'kre-s1-smoke-1234abcd'
        with (patch.object(verifier, 'docker_call', side_effect=['present', '', 'present', '', 'present', '']),
              patch.object(verifier.subprocess, 'run') as removal):
            verifier.remove_docker('docker', ident)
        self.assertEqual([call.args[0] for call in removal.call_args_list], [
            ['docker', 'rm', '-fv', ident], ['docker', 'image', 'rm', ident], ['docker', 'volume', 'rm', ident],
        ])
