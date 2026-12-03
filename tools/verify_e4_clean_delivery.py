#!/usr/bin/env python3
"""Dựng năm archive E4/E5, kiểm từ bản giải nén và tùy chọn chạy S1 offline."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import signal
import stat
import subprocess
import sys
import tempfile
import zipfile

import player_package as player
import release_bundle as release
import rust_package_runtime as runtime
import rust_service_package as server

ROOT = release.ROOT
UNICODE_DIR = 'Thư mục Nguyễn Văn A 2026'
LINUX = 'x86_64-unknown-linux-gnu'
WINDOWS = release.WINDOWS_TARGET
DOCKER_BASE = 'python:3.12-slim-trixie'
SERVICE_BINS = ('kr-service', 'kr-admin', 'kr-launch-identity', 'boom-server')
PLAYER_BINS = ('kr-player', 'kr-prelogin')
LINUX_BINS = SERVICE_BINS + ('kr-load', 'kr-companion') + PLAYER_BINS
WINDOWS_BINS = SERVICE_BINS + PLAYER_BINS


def file_info(path):
    return dict(bytes=path.stat().st_size, sha256=player.digest(path))


def pin(path):
    return dict(path=str(path.resolve()), **file_info(path))


def tool(name, *args, cwd, env):
    result = subprocess.run(
        [sys.executable, '-B', '-E', str(ROOT / 'tools' / f'{name}.py'), *map(str, args)],
        cwd=cwd, env=env, check=True, stdout=subprocess.PIPE, text=True,
    )
    return json.loads(result.stdout)


def build_servers(args, paths, scratch, env):
    from test_kr_pack_install import fake_recipe

    base = scratch / 'server-base.json'
    base.write_text(json.dumps(fake_recipe(scratch / 'wire')), encoding='utf-8')
    python = args.windows_python
    if args.dry_fixture:
        from test_player_package import fake_pe
        from unittest.mock import patch

        python = scratch / 'mock-python.zip'
        with zipfile.ZipFile(python, 'x') as archive:
            archive.writestr('python.exe', fake_pe())
        # Only this fixture path bypasses the official embedded Python pin.
        with patch.object(server, 'WINDOWS_PYTHON_SHA256', player.digest(python)):
            for target, binaries, kind in (
                (LINUX, args.linux_bins, 'server_linux'), (WINDOWS, args.windows_bins, 'server_win')
            ):
                package = scratch / kind
                server.build(json.loads(base.read_bytes()), binaries, package, target,
                             pack_scope='full-game', self_host=True, pack_data=server.PACK_DATA,
                             windows_python=python if target == WINDOWS else None)
                server.write_server_archive(package, paths[kind], windows=target == WINDOWS, root_name='BoomServer')
    else:
        python = python or player.local_asset('local/cache/python-3.13.9-embed-amd64.zip')
        for target, binaries, kind in (
            (LINUX, args.linux_bins, 'server_linux'), (WINDOWS, args.windows_bins, 'server_win')
        ):
            extra = ['--windows-python', python] if target == WINDOWS else []
            tool('rust_service_package', '--base', base, '--binary-dir', binaries, '--target', target,
                 '--out', scratch / kind, '--pack-scope', 'full-game', '--self-host',
                 '--pack-data', server.PACK_DATA, '--archive-out', paths[kind], *extra, cwd=scratch, env=env)
    return file_info(python)


def build_players(args, paths, scratch):
    if args.player_recipe:
        recipe = json.loads(args.player_recipe.read_bytes())
    else:
        from test_verify_e4_clean_delivery import player_fixture

        recipe = player_fixture(scratch / 'player-input')
    if args.wine_recipe:
        wine = json.loads(args.wine_recipe.read_bytes())
    else:
        entry = scratch / 'wine-slot'
        entry.write_bytes(b'#!/bin/sh\nexit 126\n')
        wine = dict(entry='bin/wine', files={'bin/wine': pin(entry)})
    # The smoke never launches the game or connects to these endpoints.
    certificate = scratch / 'public-certificate.fixture'
    certificate.write_bytes(b'E4 test fixture; no TLS endpoint')
    options = dict(ports=list(player.KR_PORTS), certificate=pin(certificate),
                   prelogin_certificate=pin(certificate), server='127.0.0.1:2000',
                   prelogin_server='127.0.0.1:2001')
    for windows, binaries in ((False, args.linux_bins), (True, args.windows_bins)):
        suffix = '.exe' if windows else ''
        launcher = args.windows_player_stub if windows and args.windows_player_stub else binaries / f'kr-player{suffix}'
        staging = scratch / ('player-windows' if windows else 'player-linux')
        package = player.build(recipe, staging, launcher_art=None)
        spec = dict(launcher=pin(launcher), companion=pin(binaries / f'kr-prelogin{suffix}'), **options)
        if windows:
            player.windows_runtime(spec, staging, package['manifest_sha256'])
            player.write_windows_installer(staging, paths['win_setup'])
            player.write_archive(staging, paths['win_portable'])
        else:
            player.linux_runtime(spec | {'wine': wine}, staging, package['manifest_sha256'])
            player.write_linux_archive(staging, paths['linux_player'])


def check_installer(root):
    cmd = (root / 'Install-LANBoom.cmd').read_text(encoding='ascii')
    ps = (root / 'install.ps1').read_text(encoding='utf-8-sig')
    # The PowerShell path is the per-user equivalent of %LOCALAPPDATA%\LANBoom.
    required = ('-LiteralPath', "GetFolderPath('LocalApplicationData')", "Join-Path $LocalAppData 'LANBoom'", 'HKCU:')
    if ('-File "%~dp0install.ps1"' not in cmd or not all(token in ps for token in required)
            or re.search(r'\b(?:runas|requireAdministrator|HKLM)\b', cmd + ps, re.IGNORECASE)):
        raise ValueError('Windows Setup không thỏa đường dẫn Unicode và cài theo người dùng')


def extract_check(archive, kind, destination, *, release_assets=False):
    _, platform, role = release.ARTIFACTS[kind]
    windows = platform == 'windows'
    release.extract_archive(archive, destination, windows=windows)
    if role == 'server':
        root = destination / 'BoomServer'
        expected = (root / 'manifest.sha256').read_text(encoding='ascii').strip()
        manifest = runtime.verify(root, expected, check_modes=not windows)
        if (manifest.get('target') != (WINDOWS if windows else LINUX)
                or manifest.get('pack_scope') != 'full-game' or manifest.get('self_host') is not True):
            raise ValueError('Archive BoomServer không đúng target hoặc scope S1 full-game')
        runtime.bundled_pack_data(root, manifest, 'full-game')
    else:
        root = destination
        if kind == 'win_setup':
            check_installer(root)
            root /= 'LANBoom'
        player.preflight(root, require_release_assets=release_assets)
        if not windows:
            config = json.loads((root / 'data/launcher.json').read_bytes())
            if not config.get('wine'):
                raise ValueError('Gói Linux thiếu slot Wine')
            if release_assets:
                check_portable_wine(root, config)
        if release_assets:
            check_friends_release(archive, root, kind, windows)
    return root


def check_portable_wine(root, config):
    if config.get('wine') != 'wine/bin/wine':
        raise ValueError('Gói Linux phát hành phải dùng Wine đi kèm')
    runtime_dir = root / 'data/wine'
    for name in ('wine', 'wineserver'):
        path = runtime_dir / 'bin' / name
        player.linux_exe(path)
        if stat.S_IMODE(path.stat().st_mode) != 0o755:
            raise ValueError(f'Wine đi kèm cần quyền 0755: {name}')
    for name in ('lib/wine/x86_64-unix/ntdll.so', 'share/wine/wine.inf'):
        if not (runtime_dir / name).is_file():
            raise ValueError(f'Wine đi kèm thiếu {name}')


def check_friends_release(archive, root, kind, windows):
    name = f'data/friends-server/{runtime.FRIENDS_SANDBOX_PROFILE}'
    manifest = json.loads((root / 'data/friends-server/manifest.json').read_bytes())
    if manifest.get('pack_scope') != 'full-game' or manifest.get('friends_unlock_all') is not True:
        raise ValueError('Gói LANBoom phát hành cần O1 full-game và friends_unlock_all')
    if windows:
        with zipfile.ZipFile(archive) as zipped:
            mode = zipped.getinfo(('LANBoom/' if kind == 'win_setup' else '') + name).external_attr >> 16
    else:
        mode = (root / name).stat().st_mode
    if stat.S_IMODE(mode) != 0o400:
        raise ValueError('Archive phải giữ quyền 0400 của friends-economy.json')


def docker_call(docker, *args):
    return subprocess.run([docker, *args], check=True, text=True, capture_output=True, timeout=120).stdout.strip()


def verify_restore(docker, ident, backup):
    admin = ('exec', ident, '/opt/boom/bin/kr-admin')
    schema = json.loads(docker_call(docker, *admin, 'verify-backup', backup))['schema']
    folder = '/tmp/e4-restore'
    destination = f'{folder}/accounts.sqlite'
    docker_call(docker, 'exec', ident, 'mkdir', '-m', '700', folder)
    restored = json.loads(docker_call(docker, *admin, 'restore', backup, destination))['schema']
    code = '''
import json, sqlite3, sys

def inspect(path):
    with sqlite3.connect('file:' + path + '?mode=ro&immutable=1', uri=True) as db:
        data = list(db.iterdump())
        counts = [db.execute(query).fetchone()[0] for query in (
            "SELECT COUNT(*) FROM accounts WHERE login IN ('alphaone', 'betatwo')",
            "SELECT COUNT(*) FROM matches WHERE state = 'complete'",
            "SELECT COUNT(*) FROM match_players",
        )]
    return data, counts

source, _ = inspect(sys.argv[1])
destination, counts = inspect(sys.argv[2])
print(json.dumps([source == destination, counts]))
'''
    equal, (accounts, matches, players) = json.loads(
        docker_call(docker, 'exec', ident, 'python3', '-c', code, backup, destination)
    )
    if restored != schema or not equal or (accounts, matches, players) != (2, 1, 2):
        raise ValueError('Snapshot khôi phục không khớp nguồn, hai tài khoản thử và một ván hoàn tất')
    return dict(schema=schema, restored_accounts=accounts, restored_matches=matches, restored_match_players=players)


def docker_probe():
    """Proxy for the unchanged S1 harness; observes only this run's resources."""
    args = sys.argv[1:]
    docker = os.environ['E4_DOCKER']
    journal = Path(os.environ['E4_DOCKER_JOURNAL'])
    if args[:1] == ['build']:
        ident = args[args.index('-t') + 1]
        if not re.fullmatch(r'kre-s1-smoke-[a-f0-9]{8}', ident):
            raise ValueError('Tên tài nguyên Docker của S1 không hợp lệ')
        journal.joinpath('ident').write_text(ident, encoding='ascii')
        args[1:1] = ['--network', 'none', '--force-rm']
    elif args[:1] == ['run']:
        ident = journal.joinpath('ident').read_text(encoding='ascii')
        if args[args.index('--name') + 1] != ident or args[args.index('--network') + 1] != 'none':
            raise ValueError('S1 phải chạy trong container riêng với --network none')
        # Name the otherwise anonymous state volume so cleanup can verify it on
        # both paths, including a Docker failure immediately after creation.
        args[1:1] = ['--mount', f'type=volume,source={ident},target=/state']
    elif len(args) == 5 and args[0] == 'exec' and args[2:4] == ['/opt/boom/bin/kr-admin', 'verify-backup']:
        evidence = verify_restore(docker, args[1], args[4])
        journal.joinpath('backup.json').write_text(json.dumps(evidence), encoding='utf-8')
        return 0
    elif args[:1] == ['stop'] and journal.joinpath('ident').exists():
        ident = journal.joinpath('ident').read_text(encoding='ascii')
        if args[-1] == ident:
            result = subprocess.run([docker, *args], check=False)
            if result.returncode == 0:
                state = docker_call(docker, 'inspect', '-f', '{{.State.ExitCode}}', ident)
                with journal.joinpath('exits').open('a', encoding='ascii') as output:
                    print(state, file=output)
            return result.returncode
    return subprocess.run([docker, *args], check=False).returncode


def remove_docker(docker, ident):
    """Retry S1's finally and verify removal without pruning shared resources."""
    resources = (
        (('container', 'ls', '-aq', '--filter', f'name=^/{ident}$'), ('rm', '-fv', ident)),
        (('image', 'ls', '-q', '--filter', f'reference={ident}:latest'), ('image', 'rm', ident)),
        (('volume', 'ls', '-q', '--filter', f'name=^{ident}$'), ('volume', 'rm', ident)),
    )
    failures = []
    for listing, removal in resources:
        try:
            if docker_call(docker, *listing):
                subprocess.run([docker, *removal], check=False, capture_output=True, timeout=120)
            if docker_call(docker, *listing):
                failures.append(listing[0])
        except (OSError, subprocess.SubprocessError):
            failures.append(listing[0])
    if failures:
        raise RuntimeError('Không xác nhận đã dọn tài nguyên Docker: ' + ', '.join(failures))


def s1_delivery(output, exits):
    rows = [json.loads(line) for line in output.splitlines() if line.startswith('{')]
    deliveries = [row for row in rows if row.get('event') == 'delivery']
    load = [row for row in rows if row.get('event') == 'load_complete']
    if (len(deliveries) != 1 or deliveries[0].get('passed') is not True
            or len(load) != 1 or (load[0]['players'], load[0]['rooms']) != (2, 1)
            or 'persistent pinned invite' not in output or exits != ['0', '0']):
        raise ValueError(f'Docker S1 thiếu bằng chứng: delivery={len(deliveries)}, load={len(load)}, exits={exits}')
    return deliveries[0]['delivery']


def run_docker_s1(bundle, scratch, env, summary):
    docker = shutil.which('docker')
    if not docker:
        raise RuntimeError('Không tìm thấy Docker')
    # Fail locally if the image is absent rather than letting Docker pull it.
    base_image = docker_call(docker, 'image', 'inspect', '--format', '{{.Id}}', DOCKER_BASE)
    journal = scratch / 'docker'
    journal.mkdir()
    proxy = journal / 'docker'
    proxy.write_text(
        '#!/usr/bin/env python3\nimport sys\n'
        f'sys.path.insert(0, {str(ROOT / "tools")!r})\n'
        'from verify_e4_clean_delivery import docker_probe\nraise SystemExit(docker_probe())\n',
        encoding='utf-8',
    )
    proxy.chmod(0o700)
    env = env | dict(E4_DOCKER=str(Path(docker).absolute()), E4_DOCKER_JOURNAL=str(journal),
                     PATH=str(journal) + os.pathsep + env['PATH'])
    summary['docker_resources_removed'] = False
    try:
        with subprocess.Popen(
            [sys.executable, '-B', '-E', str(ROOT / 'tools/test_s1_install.py'), '--bundle', str(bundle)],
            cwd=scratch, env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
            text=True, start_new_session=True,
        ) as process:
            try:
                output, _ = process.communicate(timeout=600)
            except (subprocess.TimeoutExpired, KeyboardInterrupt):
                os.killpg(process.pid, signal.SIGKILL)
                process.communicate()
                raise
        if process.returncode:
            print(output, file=sys.stderr, end='')
            raise RuntimeError(f'Docker S1 thất bại (exit {process.returncode})')
        exits = (journal / 'exits').read_text(encoding='ascii').splitlines()
        delivery = s1_delivery(output, exits)
        summary['docker_s1'] = dict(
            network='none', players=2, rounds=1, persistent_invite=True, shutdown_exit_codes=[0, 0],
            backup_verified=True, **json.loads((journal / 'backup.json').read_bytes()),
            delivery=delivery, base_image=dict(tag=DOCKER_BASE, id=base_image),
            docker_server=docker_call(docker, 'version', '--format', '{{.Server.Version}}'),
        )
    finally:
        ident = journal / 'ident'
        if ident.is_file():
            remove_docker(docker, ident.read_text(encoding='ascii'))
        summary['docker_resources_removed'] = True
    summary['docker_s1_verified'] = True


def verify_bundle(output, scratch, summary, *, release_assets):
    verified = release.verify_dir(output)
    summary['release_bundle_schema'] = verified['schema']
    summary['artifacts'] = verified['artifacts']
    summary['release_metadata'] = {name: file_info(output / name) for name in (release.SUMS, release.MANIFEST)}
    unicode_root = scratch / UNICODE_DIR
    unicode_root.mkdir()
    for kind, (name, _, _) in release.ARTIFACTS.items():
        extract_check(output / name, kind, unicode_root / kind, release_assets=release_assets)
    summary['unicode_path_verified'] = True
    summary['release_assets_verified'] = release_assets
    return verified


def verify(args, scratch, summary):
    if args.verify_release_dir:
        verify_bundle(args.verify_release_dir, scratch, summary, release_assets=True)
        return
    if args.run_docker_s1 and shutil.disk_usage('/home').free <= 150_000_000_000:
        raise RuntimeError('/home cần hơn 150 GB trống trước khi chạy Docker S1')
    tmp = scratch / 'subprocess-tmp'
    tmp.mkdir()
    env = os.environ | dict(TMPDIR=str(tmp), PYTHONDONTWRITEBYTECODE='1')
    if args.dry_fixture:
        from test_verify_e4_clean_delivery import binaries_fixture

        args.linux_bins, args.windows_bins = binaries_fixture(scratch)
    elif not args.windows_bins:
        parent = args.linux_bins.parent
        args.windows_bins = ((parent.parent / WINDOWS) if parent.name == LINUX else parent / WINDOWS) / args.linux_bins.name
    if args.windows_player_stub:
        from test_player_package import fake_pe

        args.windows_player_stub = scratch / 'kr-player-stub.exe'
        args.windows_player_stub.write_bytes(fake_pe())
    summary['binary_inputs'] = {
        target: {name + suffix: file_info(
            args.windows_player_stub if target == WINDOWS and name == 'kr-player' and args.windows_player_stub
            else directory / (name + suffix)
        ) for name in names}
        for target, directory, suffix, names in (
            (LINUX, args.linux_bins, '', LINUX_BINS), (WINDOWS, args.windows_bins, '.exe', WINDOWS_BINS)
        )
    }
    archives = scratch / 'archives'
    archives.mkdir()
    paths = {kind: archives / row[0] for kind, row in release.ARTIFACTS.items()}
    summary['windows_python'] = build_servers(args, paths, scratch, env)
    build_players(args, paths, scratch)
    output = scratch / 'release'
    flags = [arg for kind, archive in paths.items() for arg in ('--' + kind.replace('_', '-'), archive)]
    built = tool('release_bundle', *flags, '--out-dir', output, '--version', 'e4-e5-smoke', cwd=scratch, env=env)
    verified = verify_bundle(output, scratch, summary, release_assets=False)
    if built != verified:
        raise ValueError('Manifest phát hành không khớp kết quả kiểm lại')
    if args.run_docker_s1:
        bundle = extract_check(output / paths['server_linux'].name, 'server_linux', scratch / 'docker-extract')
        run_docker_s1(bundle, scratch, env, summary)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument('--linux-bins', type=Path)
    source.add_argument('--dry-fixture', action='store_true', help='Header ELF/PE giả, không chạy Docker')
    source.add_argument('--verify-release-dir', type=Path, help='Kiểm năm archive phát hành đã dựng')
    parser.add_argument('--windows-bins', type=Path, help='Mặc định dò Cargo target Windows cạnh target Linux')
    parser.add_argument('--windows-python', type=Path, help='ZIP Python nhúng đã pin, mặc định dùng cache repo')
    parser.add_argument('--windows-player-stub', action='store_true', help='Khai rõ dùng PE giả thay launcher Windows')
    parser.add_argument('--player-recipe', type=Path, help='Recipe payload đã pin (đường dẫn tuyệt đối); mặc định dùng fixture')
    parser.add_argument('--wine-recipe', type=Path, help='Recipe slot Wine đã pin; mặc định dùng entry giả')
    parser.add_argument('--run-docker-s1', action='store_true')
    parser.add_argument('--out-summary', type=Path, required=True)
    args = parser.parse_args(argv)
    if (args.dry_fixture or args.verify_release_dir) and any((
        args.windows_bins, args.windows_python, args.windows_player_stub,
        args.player_recipe, args.wine_recipe, args.run_docker_s1,
    )):
        parser.error('--dry-fixture và --verify-release-dir chỉ dùng với --out-summary')
    for field in ('linux_bins', 'windows_bins', 'windows_python', 'player_recipe', 'wine_recipe',
                  'verify_release_dir', 'out_summary'):
        value = getattr(args, field)
        if value is not None:
            setattr(args, field, value.resolve())
    local = (ROOT / 'local').resolve()
    made_local = False
    try:
        local.mkdir()
        made_local = True
    except FileExistsError:
        if not local.is_dir():
            raise
    summary = dict(
        schema='kre-e4-e5-clean-delivery-v1', status='failed', artifacts=[],
        binaries='synthetic' if args.dry_fixture else 'supplied',
        windows_player='synthetic' if (args.dry_fixture or args.windows_player_stub) else 'supplied',
        player_payload='supplied' if args.player_recipe else 'fixture',
        wine_slot='supplied' if args.wine_recipe else 'fixture', server_recipe='s1-test-fixture',
        unicode_path_verified=False, release_assets_verified=False, docker_s1_verified=False,
        scratch_removed=False, deleted_bytes=0,
    )
    if args.verify_release_dir:
        summary.update(binaries='archive', windows_player='archive', player_payload='archive',
                       wine_slot='archive', server_recipe='archive')
    try:
        with tempfile.TemporaryDirectory(prefix='tmp-e4-verify-', dir=local) as directory:
            scratch = Path(directory)
            print(f'E4 scratch: {scratch.name}', file=sys.stderr, flush=True)
            try:
                verify(args, scratch, summary)
            finally:
                summary['deleted_bytes'] = sum(
                    path.stat().st_size for path in scratch.rglob('*') if path.is_file() and not path.is_symlink()
                )
        summary['status'] = 'passed'
    except (Exception, KeyboardInterrupt) as error:
        summary['error'] = type(error).__name__
        print(f'Kiểm định E4/E5 thất bại: {error}', file=sys.stderr)
    finally:
        summary['scratch_removed'] = (
            ('scratch' in locals() and not scratch.exists()) and summary.get('docker_resources_removed', True)
        )
        if not summary['scratch_removed']:
            summary['status'] = 'failed'
        args.out_summary.parent.mkdir(parents=True, exist_ok=True)
        args.out_summary.write_text(json.dumps(summary, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
        if made_local and not any(local.iterdir()):
            local.rmdir()
    return 0 if summary['status'] == 'passed' else 1


def interrupted(*_):
    raise KeyboardInterrupt('Lượt kiểm đã bị ngắt')


if __name__ == '__main__':
    signal.signal(signal.SIGTERM, interrupted)
    raise SystemExit(main())
