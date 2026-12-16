"""Kiểm prefix/idx/hash của gói; dữ liệu nhỏ tự dựng không là oracle native."""
import io
import hashlib
import json
from pathlib import Path
import os
import shutil
import stat
import struct
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parent))

from player_package import (KR_PORTS, ROOT, TRIAL_EXE_PINS, build, digest, linux_runtime, preflight,
                            windows_runtime, write_linux_archive, write_windows_installer)
from rust_package_runtime import friends_pack
import player_package as package
import rust_service_package as server
import stage_portable_wine as portable_wine
from test_kr_pack_install import fake_recipe


def index(offset, size):
    name = b'owned-test'
    raw = struct.pack('<IIII', 0, 0, 1, len(name)) + name + struct.pack('<IIII', offset, size, 0, 0)
    raw += bytes(-len(raw) % 4)
    words = struct.unpack('<' + 'I' * (len(raw) // 4), raw)
    return struct.pack('<' + 'I' * len(words), 0x31415926, *(a ^ b for a, b in zip(words, words[1:])))


def fake_elf(bits=64, machine=62):
    header = bytearray(32)
    header[:7] = b'\x7fELF' + bytes([2 if bits == 64 else 1, 1, 1])
    struct.pack_into('<H', header, 18, machine)
    return header


def fake_pe():
    header = bytearray(64)
    header[:2] = b'MZ'
    struct.pack_into('<I', header, 60, 64)
    return header + b'PE\0\0\x64\x86' + bytes(18) + b'\x0b\x02'


def fake_gui_pe(manifest=b'<requestedExecutionLevel level="asInvoker" uiAccess="false"/>', subsystem=2):
    header = bytearray(64)
    header[:2] = b'MZ'
    struct.pack_into('<I', header, 60, 64)
    opt = bytearray(96)
    struct.pack_into('<H', opt, 0, 0x020b)
    struct.pack_into('<H', opt, 68, subsystem)
    return bytes(header) + b'PE\0\0\x64\x86' + bytes(18) + bytes(opt) + manifest


def file_pin(path):
    return dict(path=str(path), bytes=path.stat().st_size, sha256=digest(path))


class PackageTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.no_art = self.root / 'absent.png'
        self.base = self.root / 'base'
        self.base.mkdir()
        (self.base / 'fx.idd').write_bytes(b'KR')
        (self.base / 'fx.idx').write_bytes(index(0, 2))
        (self.base / 'support.dll').write_bytes(b'common')
        (self.base / 'nm.bik').write_bytes(b'video')
        (self.base / 'CA.exe').write_bytes(b'original-must-not-be-selected')
        (self.base / 'csysstr.ssd').write_bytes(b'KR text')
        self.recipe = dict(base=str(self.base), pack_stages=[], languages={})
        for language in ['vi', 'en', 'ko']:
            data = self.root / language
            data.mkdir()
            (data / 'CA.exe').write_bytes(('patched-949x-' + language).encode())
            (data / 'csysstr.ssd').write_bytes(language.encode())
            def pin(path):
                return dict(path=str(path), bytes=path.stat().st_size, sha256=digest(path))
            self.recipe['languages'][language] = dict(encoding='949x', data=str(data), fonts=str(data),
                video=pin(self.base / 'nm.bik'), executable=pin(data / 'CA.exe'), index_stage='base', images='pending')

    def test_friends_uses_original_prefix_and_original_index(self):
        stage = self.root / 'vi-pack'
        stage.mkdir()
        (stage / 'fx.idd').write_bytes(b'KRVI')
        (stage / 'fx.idx').write_bytes(index(2, 2))
        self.recipe['pack_stages'] = [dict(language='vi', root=str(stage))]
        self.recipe['languages']['vi']['index_stage'] = 'vi'
        output = self.root / 'output'
        build(self.recipe, output, self.no_art)
        manifest = digest(output / 'manifest.json')
        pins = {name: digest(self.base / name) for name in ('fx.idx', 'fx.idd')}
        chosen = friends_pack(output, manifest, pins)
        self.assertEqual(chosen['fx.idd'].read_bytes(), b'KR')
        self.assertEqual(chosen['fx.idx'].read_bytes(), index(0, 2))
        self.assertNotEqual(chosen['fx.idx'], output / 'payload/languages/vi/fx.idx')
        with self.assertRaisesRegex(ValueError, 'pack gốc'):
            friends_pack(output, manifest, pins | {'fx.idx': '0' * 64})

    def friends_recipe(self, scope, linux=False):
        from rust_service_package import build as build_service
        from test_kr_pack_install import fake_recipe

        binaries = self.root / ('binaries-' + scope)
        binaries.mkdir()
        names = ['kr-service', 'kr-admin', 'kr-launch-identity', 'player']
        names += ['kr-companion', 'kr-load', 'python3'] if linux else ['python']
        for name in names:
            (binaries / (name if linux else name + '.exe')).write_bytes(fake_elf() if linux else fake_pe())
        source = self.root / ('server-' + scope)
        config = fake_recipe(self.root / ('wire-' + scope))
        config['ports'] = list(KR_PORTS)
        config['diagnostic_two_lobby'].update(wcp_ports=list(KR_PORTS), login_candidate_ports=list(KR_PORTS),
                                               login_port=3838, channel_port=3858)
        target = 'x86_64-unknown-linux-gnu' if linux else 'x86_64-pc-windows-gnu'
        expected = build_service(config, binaries, source, target, pack_scope=scope)

        def pin(name):
            return file_pin(binaries / (name if linux else name + '.exe'))

        python_files = {'python3': pin('python3')} if linux else {'python.exe': pin('python')}
        return dict(launcher=pin('player'), companion=pin('player'), ports=list(KR_PORTS),
                    friends=dict(package=str(source), manifest_sha256=expected, python_files=python_files))

    def test_legacy_friends_launcher_bytes_match_when_unlock_all_is_absent_or_false(self):
        pins = {name: digest(self.base / name) for name in ('fx.idx', 'fx.idd')}
        payload = self.root / 'payload-only'
        manifest = build(self.recipe, payload, self.no_art)['manifest_sha256']
        for scope in ('g1', 'f1'):
            recipe = self.friends_recipe(scope)
            results = []
            for options in ({}, {'friends_unlock_all': False}):
                with self.subTest(scope=scope, options=options), patch('kr_pack_export.PACK_SHA256', pins):
                    output = self.root / f'{scope}-{bool(options)}'
                    shutil.copytree(payload, output)
                    windows_runtime(recipe | options, output, manifest)
                    path = output / 'data/launcher.json'
                    results.append(path.read_bytes())
                    launcher = json.loads(results[-1])
                    self.assertEqual(launcher['friends_directory'], [
                        'wss://relay.damus.io', 'wss://nostr.mom', 'wss://nos.lol', 'wss://relay.primal.net'])
                    self.assertEqual(launcher['friends']['manifest_sha256'], recipe['friends']['manifest_sha256'])
                    self.assertNotIn('unlock_all', launcher['friends'])
                    self.assertFalse((output / 'data/friends-server/friends-economy.json').exists())
            self.assertEqual(*results)

    def _stage_windows_server_fixture(self, name='boom-server-win'):
        bins = self.root / f'{name}-bins'
        bins.mkdir()
        for bin_name in ('kr-service', 'kr-admin', 'kr-launch-identity', 'boom-server'):
            (bins / f'{bin_name}.exe').write_bytes(fake_pe())
        python_zip = self.root / f'{name}-python.zip'
        with zipfile.ZipFile(python_zip, 'w') as zipped:
            zipped.writestr('python.exe', fake_pe())
        package = self.root / name
        with patch.object(server, 'WINDOWS_PYTHON_SHA256', digest(python_zip)):
            server.build(fake_recipe(self.root / f'{name}-wire'), bins, package, 'x86_64-pc-windows-gnu',
                         pack_scope='full-game', self_host=True, pack_data=server.FULL_GAME_DATA,
                         windows_python=python_zip)
        return package

    def test_windows_installer_wraps_verified_gui_setup_client_and_server(self):
        output = self.root / 'windows'
        recipe = self.friends_recipe('g1')
        summary = build(self.recipe, output, self.no_art)
        pins = {name: digest(self.base / name) for name in ('fx.idx', 'fx.idd')}
        with patch('kr_pack_export.PACK_SHA256', pins):
            windows_runtime(recipe | {'friends_directory': []}, output, summary['manifest_sha256'])
        self.assertEqual(json.loads((output / 'data/launcher.json').read_text())['friends_directory'], [])
        setup_exe = self.root / 'LANBoom-Setup.exe'
        setup_exe.write_bytes(fake_gui_pe())
        boom_server = self._stage_windows_server_fixture()
        archive = self.root / 'LANBoom-Windows-Setup.zip'
        extracted = self.root / 'Thư mục LANBoom Tiếng Việt'
        write_windows_installer(output, archive, setup_exe=setup_exe, boom_server=boom_server)
        with zipfile.ZipFile(archive) as zipped:
            self.assertEqual({name.split('/')[0] for name in zipped.namelist()},
                             {'LANBoom-Setup.exe', 'LANBoom', 'BoomServer'})
            zipped.extractall(extracted)
        self.assertEqual(preflight(extracted / 'LANBoom')['manifest_sha256'], summary['manifest_sha256'])
        self.assertTrue((extracted / 'BoomServer/BoomServer.exe').is_file())
        self.assertTrue((extracted / 'BoomServer/manifest.sha256').is_file())

        bad_setup = self.root / 'bad-uac.exe'
        bad_setup.write_bytes(fake_gui_pe(b'<requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>'))
        with self.assertRaisesRegex(ValueError, 'Admin|UAC'):
            write_windows_installer(output, self.root / 'bad-uac.zip', setup_exe=bad_setup, boom_server=boom_server)

        (output / 'LANBoom.exe').write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'hash'):
            write_windows_installer(output, self.root / 'bad.zip', setup_exe=setup_exe, boom_server=boom_server)

    def test_images_must_be_a_nonblank_string_in_recipe_and_manifest(self):
        output = self.root / 'linux'
        entry = self.recipe['languages']['en']
        invalid = (0, [], '', ' \t', None)
        for images in invalid:
            languages = self.recipe['languages'] | {'en': entry | {'images': images}}
            with self.subTest(recipe=images), self.assertRaisesRegex(ValueError, 'en.*images'):
                build(self.recipe | {'languages': languages}, output, self.no_art)
        self.assertFalse(output.exists())
        manifest_sha = build(self.recipe, output, self.no_art)['manifest_sha256']
        recipe = self.friends_recipe('g1', linux=True)
        pins = {name: digest(self.base / name) for name in ('fx.idx', 'fx.idd')}
        with patch('kr_pack_export.PACK_SHA256', pins):
            linux_runtime(recipe, output, manifest_sha)
        self.assertEqual(preflight(output)['manifest_sha256'], manifest_sha)
        manifest_path = output / 'data/manifest.json'
        config_path = output / 'data/launcher.json'
        manifest = json.loads(manifest_path.read_bytes())
        config = json.loads(config_path.read_bytes())
        for images in invalid:
            manifest['languages']['en']['images'] = images
            manifest_path.write_text(json.dumps(manifest))
            config['manifest_sha256'] = digest(manifest_path)
            config['file_hashes']['data/manifest.json'] = {
                'bytes': manifest_path.stat().st_size, 'sha256': config['manifest_sha256'],
            }
            config_path.write_text(json.dumps(config))
            with self.subTest(manifest=images), self.assertRaisesRegex(ValueError, 'en.*images'):
                preflight(output)

    def test_linux_runtime_and_archive_preserve_wine_friends_and_executable_modes(self):
        output = self.root / 'linux'
        recipe = self.friends_recipe('g1', linux=True)
        wine, wine32, library = (self.root / name for name in ('wine', 'wine32', 'wine.so'))
        wine.write_bytes(b'#!/bin/sh\nexit 0\n')
        wine32.write_bytes(fake_elf(32, 3))
        library.write_bytes(b'fixture library')
        recipe['wine'] = dict(entry='bin/wine', files={
            'bin/wine': file_pin(wine), 'bin/wine32': file_pin(wine32), 'lib/wine.so': file_pin(library),
        })
        summary = build(self.recipe, output, self.no_art)
        pins = {name: digest(self.base / name) for name in ('fx.idx', 'fx.idd')}
        with patch('kr_pack_export.PACK_SHA256', pins):
            linux_runtime(recipe, output, summary['manifest_sha256'])
        config_path = output / 'data/launcher.json'
        config = json.loads(config_path.read_text())
        self.assertEqual(config['wine'], 'wine/bin/wine')
        self.assertEqual(config['friends']['python'], 'friends-python/python3')
        desktop = (output / 'data/LANBoom.desktop.template').read_text()
        self.assertIn('Terminal=false', desktop)
        self.assertIn('Icon=/absolute/path/to/data/icon.svg', desktop)
        self.assertIn('MimeType=x-scheme-handler/lanboom;', desktop)
        self.assertIn('%u', desktop)
        self.assertTrue((output / 'data/icon.svg').is_file())
        self.assertTrue((output / 'data/icon-256.png').is_file())
        self.assertIn('Giải nén', (output / 'data/HUONG-DAN-LINUX.txt').read_text(encoding='utf-8'))
        for bad in ('wine/bin/missing', 'wine/../bin/kr-prelogin', '/bin/sh'):
            config_path.write_text(json.dumps(config | {'wine': bad}))
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                preflight(output)
        config_path.write_text(json.dumps(config))
        (output / 'data/wine/bin/link').symlink_to(wine)
        with self.assertRaisesRegex(ValueError, 'symlink'):
            preflight(output)
        (output / 'data/wine/bin/link').unlink()

        archive = self.root / 'LANBoom-Linux.tar.gz'
        extracted = self.root / 'Thư mục LANBoom Tiếng Việt'
        write_linux_archive(output, archive)
        with tarfile.open(archive) as tar:
            self.assertTrue(all(not Path(member.name).is_absolute() for member in tar.getmembers()))
            tar.extractall(extracted, filter='fully_trusted')
        self.assertEqual(preflight(extracted)['manifest_sha256'], summary['manifest_sha256'])
        for name in ('LANBoom', 'data/bin/kr-prelogin', 'data/wine/bin/wine', 'data/wine/bin/wine32',
                     'data/wine/lib/wine.so',
                     'data/friends-server/bin/kr-service', 'data/friends-python/python3'):
            self.assertEqual(stat.S_IMODE((extracted / name).stat().st_mode), 0o755, name)
        self.assertEqual((extracted / 'data/wine/lib/wine.so').read_bytes(), library.read_bytes())
        (extracted / 'data/wine/lib/wine.so').chmod(0o644)
        with self.assertRaisesRegex(ValueError, '0755.*wine.so'):
            preflight(extracted)

    def wine_tarball(self, unsafe=None):
        archive = self.root / 'wine.tar.xz'
        with tarfile.open(archive, 'w:xz') as tar:
            for name, data in {
                'bin/wine': fake_elf(), 'bin/wineserver': fake_elf(),
                'lib/wine/x86_64-unix/ntdll.so': fake_elf(), 'share/wine/wine.inf': b'data',
                'include/wine/example.h': b'header', 'share/man/man1/wine.1': b'manpage',
            }.items():
                member = tarfile.TarInfo(f'{portable_wine.WINE_VERSION}/{name}')
                member.size = len(data)
                tar.addfile(member, io.BytesIO(data))
            for name in ['bin/wineboot', *([unsafe] if unsafe else [])]:
                member = tarfile.TarInfo(f'{portable_wine.WINE_VERSION}/{name}')
                member.type = tarfile.SYMTYPE
                member.linkname = 'wine' if name != unsafe else '../../bin/sh'
                tar.addfile(member)
        return archive

    def test_portable_wine_filters_aliases_and_pins_relocated_runtime(self):
        archive = self.wine_tarball()
        normalized = self.root / 'Wine đã chuẩn hóa'
        with self.assertRaisesRegex(ValueError, 'SHA-256'):
            portable_wine.stage(archive, normalized)
        self.assertFalse(normalized.exists())
        with patch.object(portable_wine, 'WINE_SHA256', digest(archive)):
            wine = portable_wine.stage(archive, normalized)
        self.assertEqual(set(wine['files']), {
            'bin/wine', 'bin/wineserver', 'lib/wine/x86_64-unix/ntdll.so', 'share/wine/wine.inf',
        })
        self.assertFalse(any(p.is_symlink() for p in normalized.rglob('*')))
        output = self.root / 'player'
        recipe = self.friends_recipe('g1', linux=True) | {'wine': wine}
        manifest = build(self.recipe, output, self.no_art)['manifest_sha256']
        pins = {name: digest(self.base / name) for name in ('fx.idx', 'fx.idd')}
        with patch('kr_pack_export.PACK_SHA256', pins):
            linux_runtime(recipe, output, manifest)
        self.assertEqual(preflight(output)['manifest_sha256'], manifest)
        for name, pin in wine['files'].items():
            staged = output / 'data/wine' / name
            self.assertEqual(digest(staged), pin['sha256'])
            self.assertEqual(stat.S_IMODE(staged.stat().st_mode), 0o755 if name != 'share/wine/wine.inf' else 0o644)

    def test_portable_wine_rejects_links_and_traversal_in_kept_tree(self):
        for name in ('lib/wine/alias', 'lib/../../escape'):
            with self.subTest(name=name):
                archive = self.wine_tarball(name)
                output = self.root / 'runtime'
                with patch.object(portable_wine, 'WINE_SHA256', digest(archive)), self.assertRaises(ValueError):
                    portable_wine.stage(archive, output)
                self.assertFalse(output.exists())

    def unlock_all_fixture(self):
        import kr_f4_catalog_export as f4
        from test_kr_pack_install import fake_game, fake_pair, string

        game = self.root / 'game'
        fake_game(game)

        def object_table(name):
            entry = string(name)
            return struct.pack('<I', 1) + entry + struct.pack('<I', 8 + len(entry)) + b'x'

        for stem, table in f4.OBJECT_TABLES.items():
            leaf = {'fx': 'Pet/Pet_001', 'CharTE': 'CharDeco/CharDeco_A0126', 'EmoTE': 'Slot/Slot01_0001'}[stem]
            fake_pair(game, stem, {f'ObjectTable/{table}': object_table(leaf)})
        for path in game.iterdir():
            shutil.copyfile(path, self.base / path.name)
        pins = {path.name: digest(path) for path in game.iterdir()}
        f4_pins = {name: pins[name] for name in f4.F4_PACK_SHA256}
        standard = f4.load_json(f4.STANDARD) | {'consumables': {}}
        return pins, f4_pins, standard

    def test_linux_unlock_all_profile_mode_survives_archive_and_preflight(self):
        import kr_f4_catalog_export as f4
        from rust_package_runtime import FRIENDS_SANDBOX_PROFILE, verify

        pins, f4_pins, standard = self.unlock_all_fixture()
        recipe = self.friends_recipe('full-game', linux=True)
        output = self.root / 'linux-unlock-all'
        manifest = build(self.recipe, output, self.no_art)['manifest_sha256']
        with (patch('kr_pack_export.PACK_SHA256', pins), patch.object(f4, 'F4_PACK_SHA256', f4_pins),
              patch.object(f4, 'load_json', return_value=standard)):
            linux_runtime(recipe | {'friends_unlock_all': True}, output, manifest)
        profile = Path('data/friends-server') / FRIENDS_SANDBOX_PROFILE
        self.assertEqual(stat.S_IMODE((output / profile).stat().st_mode), 0o400)
        self.assertEqual(preflight(output)['manifest_sha256'], manifest)
        archive = self.root / 'LANBoom-Linux-unlock-all.tar.gz'
        extracted = self.root / 'Thư mục Linux Tiếng Việt'
        write_linux_archive(output, archive)
        with tarfile.open(archive) as tar:
            tar.extractall(extracted, filter='fully_trusted')
        self.assertEqual(stat.S_IMODE((extracted / profile).stat().st_mode), 0o400)
        self.assertEqual(preflight(extracted)['manifest_sha256'], manifest)
        selected = verify(extracted / profile.parent,
                          digest(extracted / profile.parent / 'manifest.json'), check_modes=True)
        self.assertIs(selected['friends_unlock_all'], True)

    def test_linux_runtime_rejects_wrong_launcher_or_companion_architecture(self):
        output = self.root / 'linux'
        summary = build(self.recipe, output, self.no_art)
        good, bad = (self.root / name for name in ('good', 'bad'))
        good.write_bytes(fake_elf())
        recipe = dict(launcher=file_pin(good), companion=file_pin(good), ports=list(KR_PORTS))
        for key, elf in (('launcher', fake_elf(32, 3)), ('companion', fake_elf(machine=183))):
            bad.write_bytes(elf)
            with self.subTest(key=key), self.assertRaisesRegex(ValueError, 'ELF64 x86-64'):
                linux_runtime(recipe | {key: file_pin(bad)}, output, summary['manifest_sha256'])
            self.assertFalse((output / 'LANBoom').exists())
        too_new = self.root / 'glibc243'
        too_new.write_bytes(bytes(fake_elf()) + b'\x00GLIBC_2.43\x00')
        with self.assertRaisesRegex(ValueError, 'GLIBC quá mới'):
            linux_runtime(recipe | {'launcher': file_pin(too_new)}, output, summary['manifest_sha256'])
        ok_glibc = self.root / 'glibc239'
        ok_glibc.write_bytes(bytes(fake_elf()) + b'\x00GLIBC_2.39\x00')
        linux_runtime(recipe | {'launcher': file_pin(ok_glibc)}, output, summary['manifest_sha256'])

    def test_full_game_friends_packages_standard_unlock_all_catalog_without_schema_changes(self):
        import kr_f4_catalog_export as f4
        from rust_package_runtime import FRIENDS_SANDBOX_PROFILE, verify

        pins, f4_pins, standard = self.unlock_all_fixture()
        recipe = self.friends_recipe('full-game')
        original = Path(recipe['friends']['package'])
        output = self.root / 'windows'
        manifest = build(self.recipe, output, self.no_art)['manifest_sha256']
        with (patch('kr_pack_export.PACK_SHA256', pins), patch.object(f4, 'F4_PACK_SHA256', f4_pins),
              patch.object(f4, 'load_json', return_value=standard)):
            windows_runtime(recipe | {'friends_unlock_all': True}, output, manifest)
        launcher = json.loads((output / 'data/launcher.json').read_bytes())
        friends = launcher['friends']
        self.assertEqual(set(friends), {'package', 'manifest_sha256', 'python'})
        staged = output / 'data' / friends['package']
        selected = verify(staged, friends['manifest_sha256'], check_modes=False)
        self.assertEqual(selected['pack_scope'], 'full-game')
        self.assertIs(selected['friends_unlock_all'], True)
        self.assertEqual(digest(original / 'manifest.json'), recipe['friends']['manifest_sha256'])
        self.assertFalse((original / FRIENDS_SANDBOX_PROFILE).exists())
        profile = json.loads((staged / FRIENDS_SANDBOX_PROFILE).read_bytes())
        self.assertEqual(profile['economy_policy'], standard['economy_policy'])
        skus = {item['sku_id']: item['price_lucci'] for item in profile['shop_catalog']['items']}
        self.assertEqual(skus, dict.fromkeys(('character.0', 'character.1', 'collection.fx.Pet.Pet_001',
                                             'decoration.CharTE.CharDeco.CharDeco_A0126',
                                             'decoration.EmoTE.Slot.Slot01_0001'), 0))
        preflight(output)

    def test_friends_unlock_all_rejects_non_boolean_values_and_online_only_recipes(self):
        base = dict(launcher=None, companion=None, ports=[], friends={})
        for value in (None, 0, 1, 'true', []):
            with self.subTest(value=value), self.assertRaisesRegex(ValueError, 'friends_unlock_all'):
                windows_runtime(base | {'friends_unlock_all': value}, self.root, '')
        del base['friends']
        with self.assertRaisesRegex(ValueError, 'friends_unlock_all'):
            windows_runtime(base | dict(friends_unlock_all=True, certificate=None, prelogin_certificate=None,
                                        server=None, prelogin_server=None), self.root, '')

    def test_sequential_shared_pack_and_distinct_indices(self):
        for language, data, offset in [('vi', b'KRVI', 2), ('en', b'KRVIEN', 4)]:
            root = self.root / language
            (root / 'fx.idd').write_bytes(data)
            (root / 'fx.idx').write_bytes(index(offset, 2))
            self.recipe['pack_stages'].append(dict(language=language, root=str(root)))
            self.recipe['languages'][language]['index_stage'] = language
        output = self.root / 'output'
        summary = build(self.recipe, output, self.no_art)
        self.assertEqual(set(summary['guides']), {f'player/guide.{lang}.md' for lang in ('vi', 'en', 'ko')})
        for relative, pin in summary['guides'].items():
            packaged = output / relative
            self.assertEqual(packaged.read_bytes(), (ROOT / 'docs' / relative).read_bytes())
            self.assertEqual(digest(packaged), pin['sha256'])
        asset = 'player/images/boomserver-s1.png'
        self.assertEqual(digest(output / asset), summary['guide_assets'][asset]['sha256'])
        manifest = json.loads((output / 'manifest.json').read_text())
        pack = manifest['packs'][0]
        self.assertEqual(b''.join((output / part['path']).read_bytes() for part in pack['parts']), b'KRVIEN')
        self.assertEqual(len(pack['parts']), 3)
        for language, offset in [('vi', 2), ('en', 4), ('ko', 0)]:
            rows = manifest['languages'][language]['files']
            idx = next(row for row in rows if row['path'] == 'fx.idx')
            self.assertEqual((output / idx['payload']['path']).read_bytes(), index(offset, 2))
            exe = next(row for row in rows if row['path'] == 'CA.exe')
            self.assertIn(b'patched-949x', (output / exe['payload']['path']).read_bytes())
        self.assertNotIn('original-must-not', (output / 'manifest.json').read_text())

    @patch('player_package.GOLEM_INTERVAL_OFFSET', 2)
    def test_golem_candidate_and_rollback_from_same_inputs(self):
        originals, candidates = {}, {}
        for lang, entry in self.recipe['languages'].items():
            path = self.root / lang / 'CA.exe'
            path.write_bytes(lang.encode() + struct.pack('<I', 200) + b'end')
            entry['executable'] = file_pin(path)
            originals[lang] = digest(path)
            candidates[lang] = hashlib.sha256(lang.encode() + struct.pack('<I', 100) + b'end').hexdigest()
        with patch.dict(TRIAL_EXE_PINS, originals), patch.dict(package.GOLEM_100_PINS, candidates):
            manifests = []
            for label, option, expected in [('trial', {'golem_interval_ms': 100}, candidates),
                                            ('rollback', {}, originals)]:
                output = self.root / label
                build({**self.recipe, **option}, output, self.no_art)
                langs = json.loads((output / 'manifest.json').read_bytes())['languages']
                package.verify_client_set(langs)
                manifests.append(langs)
                for lang, data in langs.items():
                    pin = next(row['payload'] for row in data['files'] if row['path'] == 'CA.exe')
                    self.assertEqual(pin['sha256'], expected[lang])
                    self.assertEqual(digest(output / pin['path']), expected[lang])
                    self.assertEqual(digest(self.root / lang / 'CA.exe'), originals[lang])
            with self.assertRaisesRegex(ValueError, 'cùng chu kỳ'):
                package.verify_client_set(dict(manifests[0], ko=manifests[1]['ko']))
            with patch.dict(package.GOLEM_100_PINS, vi='wrong'):
                with self.assertRaisesRegex(ValueError, 'đầu ra'):
                    build(dict(self.recipe, golem_interval_ms=100), self.root / 'bad', self.no_art)

    def test_golem_invalid_selection_or_unknown_input(self):
        for interval in (None, True, 100.0, 150, '100'):
            with self.assertRaisesRegex(ValueError, 'golem_interval_ms'):
                build(dict(self.recipe, golem_interval_ms=interval), self.root / 'bad', self.no_art)
        with self.assertRaisesRegex(ValueError, 'đầu vào'):
            build(dict(self.recipe, golem_interval_ms=100), self.root / 'bad', self.no_art)

    def test_launcher_art_is_optional_and_pins_resized_jpeg(self):
        from PIL import Image

        no_art = self.root / 'without-art'
        bare = build(self.recipe, no_art, self.no_art)
        self.assertNotIn('launcher_art', json.loads((no_art / 'manifest.json').read_text()))

        source = self.root / 'launch.png'
        Image.new('RGB', (1450, 1085), (35, 145, 235)).save(source)
        output = self.root / 'with-art'
        summary = build(self.recipe, output, source)
        pin = json.loads((output / 'manifest.json').read_text())['launcher_art']
        staged = output / pin['path']
        self.assertEqual(pin['sha256'], digest(staged))
        self.assertEqual(pin['bytes'], staged.stat().st_size)
        self.assertEqual(summary['payload_bytes'] - bare['payload_bytes'], pin['bytes'])
        with Image.open(staged) as art:
            self.assertEqual(art.format, 'JPEG')
            self.assertEqual(art.size, (1443, 1080))

    def test_release_assets_reject_missing_backdrop_before_staging(self):
        output = self.root / 'release'
        with self.assertRaisesRegex(ValueError, 'backdrop.jpg'):
            build(self.recipe, output, self.no_art, require_release_assets=True)
        self.assertFalse(output.exists())
        output.mkdir()
        with self.assertRaisesRegex(ValueError, 'backdrop.jpg'):
            preflight(output, require_release_assets=True)

    def test_release_assets_reject_stale_ca_exe_pin_before_staging(self):
        art = self.root / 'launch.png'
        art.touch()
        for language, current in TRIAL_EXE_PINS.items():
            self.recipe['languages'][language]['executable']['sha256'] = current
        self.recipe['languages']['en']['executable']['sha256'] = (
            '2465eca52e54f51b862eb66c04aa90ab2f647500f979f540f2c6ec9b1d2ae84f')
        output = self.root / 'release'
        with patch('player_package.validate_guide_images'):
            with self.assertRaisesRegex(ValueError, '949x đã pin: en'):
                build(self.recipe, output, art, require_release_assets=True)
        self.assertFalse(output.exists())

    def test_release_assets_reject_non_laa_vi_ca_exe_pin(self):
        art = self.root / 'launch.png'
        art.touch()
        for language, current in TRIAL_EXE_PINS.items():
            self.recipe['languages'][language]['executable']['sha256'] = current
        self.recipe['languages']['vi']['executable']['sha256'] = (
            '2bd1141b37d7055771f6dab6a575739194449c825bdce14cd307b467167563bd')
        output = self.root / 'release-non-laa'
        with patch('player_package.validate_guide_images'):
            with self.assertRaisesRegex(ValueError, '949x đã pin: vi'):
                build(self.recipe, output, art, require_release_assets=True)
        self.assertFalse(output.exists())

    def test_english_built_on_original_prefix_is_rejected(self):
        for language, data in [('vi', b'KRVI'), ('en', b'KREN')]:
            root = self.root / language
            (root / 'fx.idd').write_bytes(data)
            self.recipe['pack_stages'].append(dict(language=language, root=str(root)))
        with self.assertRaisesRegex(ValueError, 'prefix'):
            build(self.recipe, self.root / 'output', self.no_art)
        self.assertFalse((self.root / 'output/manifest.json').exists())

    def test_windows_bundle_pins_companion_and_rejects_a_non_pe_binary(self):
        def pin(path):
            return dict(path=str(path), bytes=path.stat().st_size, sha256=digest(path))
        program = self.root / 'first-party.exe'
        header = bytearray(64)
        header[:2] = b'MZ'
        struct.pack_into('<I', header, 60, 64)
        program.write_bytes(header + b'PE\0\0\x64\x86')
        cert = self.root / 'public.der'
        cert.write_bytes(b'test-only-public-certificate')
        output = self.root / 'windows'
        summary = build(self.recipe, output, self.no_art)
        recipe = dict(launcher=pin(program), companion=pin(cert), certificate=pin(cert),
                      prelogin_certificate=pin(cert), server='127.0.0.1:2000',
                      prelogin_server='127.0.0.1:2001', ports=[3838, 3938])
        with self.assertRaisesRegex(ValueError, 'PE x86-64'):
            windows_runtime(recipe, output, summary['manifest_sha256'])
        self.assertFalse((output / 'LANBoom.exe').exists())
        recipe['companion'] = pin(program)
        recipe['release_url'] = 'https://drive.google.com.evil.invalid/drive/folders/example'
        with self.assertRaisesRegex(ValueError, 'HTTPS Google Drive'):
            windows_runtime(recipe, output, summary['manifest_sha256'])
        self.assertFalse((output / 'LANBoom.exe').exists())
        recipe['release_url'] = 'https://drive.google.com/drive/folders/example?usp=sharing'
        recipe['server_name'] = 'Máy chủ thử'
        runtime = windows_runtime(recipe, output, summary['manifest_sha256'])
        config = json.loads((output / 'data/launcher.json').read_text())
        self.assertEqual(config['companion'], 'bin/kr-prelogin.exe')
        self.assertEqual(config['udp_backend'], 'portable')
        self.assertIn('data/manifest.json', config['file_hashes'])
        self.assertIn('data/bin/kr-prelogin.exe', config['file_hashes'])
        self.assertIn('data/MO-GAME.txt', config['file_hashes'])
        self.assertEqual(config['server_name'], recipe['server_name'])
        self.assertEqual(config['release_url'], recipe['release_url'])
        self.assertEqual(runtime['data/bin/kr-prelogin.exe'], digest(program))
        self.assertEqual(config['manifest_sha256'], digest(output / 'data/manifest.json'))
        self.assertEqual({p.name for p in output.iterdir()}, {'LANBoom.exe', 'data'})

    def test_windows_bundle_validates_and_pins_optional_web_shop_url(self):
        def pin(path):
            return dict(path=str(path), bytes=path.stat().st_size, sha256=digest(path))
        program = self.root / 'first-party.exe'
        header = bytearray(64)
        header[:2] = b'MZ'
        struct.pack_into('<I', header, 60, 64)
        program.write_bytes(header + b'PE\0\0\x64\x86')
        cert = self.root / 'public.der'
        cert.write_bytes(b'test-only-public-certificate')

        for idx, valid_url in enumerate(('http://127.0.0.1:8080/', 'http://10.77.0.1:8081')):
            output = self.root / f'win-valid-{idx}'
            summary = build(self.recipe, output, self.no_art)
            recipe = dict(launcher=pin(program), companion=pin(program), certificate=pin(cert),
                          prelogin_certificate=pin(cert), server='127.0.0.1:2000',
                          prelogin_server='127.0.0.1:2001', ports=[3838, 3938],
                          web_shop_url=valid_url)
            windows_runtime(recipe, output, summary['manifest_sha256'])
            config = json.loads((output / 'data/launcher.json').read_text())
            self.assertEqual(config['web_shop_url'], valid_url)

        for idx, bad_url in enumerate((
            'https://127.0.0.1:8080/',
            'http://0.0.0.0:8080/',
            'http://127.0.0.1:0/',
            'http://224.0.0.1:8080/',
            'http://255.255.255.255:8080/',
            'http://127.0.0.1:8080/shop',
            'http://127.0.0.1:8080?x=1',
            'http://user@127.0.0.1:8080/',
            ' http://127.0.0.1:8080/',
            'http://localhost:8080/',
        )):
            with self.subTest(bad_url=bad_url):
                output = self.root / f'win-bad-{idx}'
                summary = build(self.recipe, output, self.no_art)
                recipe = dict(launcher=pin(program), companion=pin(program), certificate=pin(cert),
                              prelogin_certificate=pin(cert), server='127.0.0.1:2000',
                              prelogin_server='127.0.0.1:2001', ports=[3838, 3938],
                              web_shop_url=bad_url)
                with self.assertRaisesRegex(ValueError, 'URL cửa hàng web'):
                    windows_runtime(recipe, output, summary['manifest_sha256'])

        no_online = self.root / 'win-no-online'
        summary = build(self.recipe, no_online, self.no_art)
        with self.assertRaisesRegex(ValueError, 'Cần gói O1|web_shop_url'):
            windows_runtime(
                dict(launcher=pin(program), companion=pin(program), ports=[3838, 3938],
                     web_shop_url='http://127.0.0.1:8080/'),
                no_online, summary['manifest_sha256'])

    def test_wrong_executable_pin_and_unpatched_korean_are_rejected(self):
        self.recipe['languages']['ko']['encoding'] = 'cp949'
        with self.assertRaisesRegex(ValueError, '949x'):
            build(self.recipe, self.root / 'output', self.no_art)
        self.recipe['languages']['ko']['encoding'] = '949x'
        self.recipe['languages']['vi']['executable']['sha256'] = '0' * 64
        with self.assertRaisesRegex(ValueError, 'pin'):
            build(self.recipe, self.root / 'output2', self.no_art)

    def test_o1_preflight_checks_hashes_ports_and_components(self):
        output = self.root / 'preflight'
        build(self.recipe, output, self.no_art)
        for name in ('kr-player.exe', 'kr-prelogin.exe'):
            (output / name).write_bytes(name.encode())
        server = output / 'friends-server'
        (server / 'bin').mkdir(parents=True)
        (server / 'bin' / 'kr-service.exe').write_bytes(b'service')
        (server / 'kr_pack_export.py').write_bytes(b'# exporter\n')
        service_rows = []
        for path in (server / 'bin' / 'kr-service.exe', server / 'kr_pack_export.py'):
            service_rows.append(dict(path=path.relative_to(server).as_posix(),
                                     mode=os.stat(path).st_mode & 0o777,
                                     bytes=path.stat().st_size, sha256=digest(path)))
        service_manifest = dict(schema='kre-service-package-v1', target='x86_64-pc-windows-gnu',
                                files=service_rows, pack_scope='g1')
        (server / 'manifest.json').write_text(json.dumps(service_manifest) + '\n')
        python = output / 'friends-python'
        python.mkdir()
        (python / 'python.exe').write_bytes(b'python')
        launcher = dict(ports=list(KR_PORTS), companion='kr-prelogin.exe',
                        manifest_sha256=digest(output / 'manifest.json'),
                        friends=dict(package='friends-server', manifest_sha256=digest(server / 'manifest.json'),
                                      python='friends-python/python.exe'))
        launcher['file_hashes'] = {
            path.relative_to(output).as_posix(): dict(bytes=path.stat().st_size, sha256=digest(path))
            for path in output.rglob('*') if path.is_file()
        }
        (output / 'launcher.json').write_text(json.dumps(launcher) + '\n')
        result = preflight(output)
        self.assertEqual(result['ports'], len(KR_PORTS))

        tampered = output / 'friends-server' / 'kr_pack_export.py'
        tampered.write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'hash'):
            preflight(output)

    def test_o1_preflight_rejects_incomplete_recipe_and_nonempty_calog(self):
        output = self.root / 'preflight-fail'
        output.mkdir()
        (output / 'manifest.json').write_text(json.dumps({'schema': 'kre-player-package-v1'}))
        (output / 'launcher.json').write_text(json.dumps({'manifest_sha256': digest(output / 'manifest.json')}))
        (output / 'CALog.log').write_bytes(b'stale')
        with self.assertRaisesRegex(ValueError, 'CALog|file_hashes|cổng'):
            preflight(output)


if __name__ == '__main__':
    unittest.main()
