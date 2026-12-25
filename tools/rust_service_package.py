"""Đóng gói server kèm dữ liệu JSON đã xuất sẵn; --game-dir ở máy cài chỉ để xuất lại."""
import argparse
import copy
import json
from pathlib import Path
import re
import shutil
import struct
import tarfile
import tempfile
import zipfile

from rust_package_runtime import PREBUILT_SCOPES, digest, executable, verify

ROOT = Path(__file__).resolve().parents[1]
# python-3.13.9-embed-amd64.zip from python.org, same runtime as CP388.
WINDOWS_PYTHON_SHA256 = '91d828c2da3a029b41699e918674a0cb379c02cf20dab9c501306885f837402a'
DEPLOY_FILES = ('Dockerfile', 'compose.yaml', 'install.sh', 'boom-server.service', 'Dockerfile.dockerignore')
# Bản export mặc định đã commit theo docs/evidence/owner-directives/pack-data-rights.json.
PACK_DATA = ROOT / 'server' / 'pack-data' / 'g1'
FULL_GAME_DATA = ROOT / 'server' / 'pack-data' / 'full-game'
SHOP_SSI1 = ROOT / 'server' / 'shop-ssi1'
MAP_NAMES = ROOT / 'server' / 'map-names'
OPT_IN_CATALOGS = {'f2-optin': 'f2-mode-catalog.json', 'f3-optin': 'f3-pve-catalog.json'}
PACK_SCOPES = ('g1', 'f1', 'f1-a', *OPT_IN_CATALOGS, 'full-game')


def build(config, binaries, out, target, source_root=None, *, pack_scope=None,
          external_tls=False, self_host=False, windows_python=None, pack_data=None,
          shop_ssi1=None, f2_maps=None, f3_maps=None, full_game_maps=None):
    if pack_scope is not None and pack_scope not in PACK_SCOPES:
        raise ValueError('Phạm vi pack không hợp lệ')
    map_selection = {}
    for adapter, maps in (('f2', f2_maps), ('f3', f3_maps)):
        scope, flag = f'{adapter}-optin', f'--{adapter}-map'
        if pack_scope != scope:
            if maps is not None:
                raise ValueError(f'{flag} chỉ dùng với {scope}')
        elif (not isinstance(maps, (list, tuple)) or not 1 <= len(maps) <= 16
              or any(not isinstance(name, str) or re.fullmatch(r'[A-Za-z0-9_]{1,64}', name) is None
                     for name in maps)
              or len(set(maps)) != len(maps)):
            raise ValueError(f'{scope} yêu cầu 1–16 tên map KR hợp lệ và khác nhau qua {flag}')
        else:
            map_selection[f'{adapter}_maps'] = list(maps)
    if pack_scope != 'full-game' and full_game_maps is not None:
        raise ValueError('--full-game-map chỉ dùng với full-game')
    if full_game_maps is not None:
        if (not 2 <= len(full_game_maps) <= 1024 or len(set(full_game_maps)) != len(full_game_maps)
                or any(not isinstance(name, str) or re.fullmatch(r'[A-Za-z0-9_]{1,64}', name) is None
                       for name in full_game_maps)):
            raise ValueError('full-game yêu cầu 2–1024 tên map KR hợp lệ và khác nhau')
    windows = target == 'x86_64-pc-windows-gnu'
    if not windows and target not in {'x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu'}:
        raise ValueError('Target Linux GNU hoặc Windows GNU không được hỗ trợ')
    if self_host and (pack_scope is None or external_tls or windows != (windows_python is not None)):
        raise ValueError('S1 yêu cầu gói từ pack, cấp TLS tại máy cài và Python kèm theo trên Windows')
    if not self_host and windows_python is not None:
        raise ValueError('Chỉ gói S1 dùng Python kèm theo')
    if windows_python is not None and digest(windows_python) != WINDOWS_PYTHON_SHA256:
        raise ValueError('Python nhúng không khớp SHA-256 đã pin')
    if windows and pack_scope is None:
        raise ValueError('Gói Windows yêu cầu dữ liệu từ pack KR 00967')
    if pack_data is not None and pack_scope not in PREBUILT_SCOPES:
        raise ValueError('Dữ liệu JSON đóng sẵn chỉ dùng với phạm vi g1 hoặc f1 hoặc full-game')
    if self_host and pack_data is None:
        raise ValueError('Gói S1 yêu cầu dữ liệu JSON đóng sẵn; người dùng cuối không chọn thư mục game')
    if pack_data is not None:
        from kr_pack_export import prebuilt
        pack_data = (prebuilt(pack_data, full_game=True, selected_maps=full_game_maps)
                     if pack_scope == 'full-game' else prebuilt(pack_data))
    source_root = Path.cwd() if source_root is None else Path(source_root)
    out = Path(out)
    out.mkdir(mode=0o700, parents=False, exist_ok=False)
    (out / 'data').mkdir(mode=0o700)
    (out / 'bin').mkdir(mode=0o700)
    rows = {}

    def save(source, relative, expected=None, mode=0o400):
        source = Path(source)
        if not source.is_file():
            raise ValueError('Nguồn gói phải là file thường')
        before = dict(bytes=source.stat().st_size, sha256=digest(source))
        if expected is not None and before != expected:
            raise ValueError('Fixture nguồn không khớp pin')
        destination = out / relative
        if not destination.exists():
            shutil.copyfile(source, destination)
            destination.chmod(mode)
        if destination.stat().st_size != before['bytes'] or digest(destination) != before['sha256']:
            raise ValueError('File thay đổi trong khi đóng gói')
        rows[relative] = dict(path=relative, mode=mode, **before)
        return relative

    def assets(value):
        if isinstance(value, dict):
            if {'path', 'bytes', 'sha256'} <= value.keys():
                if (type(value['bytes']) is not int or not 0 <= value['bytes'] <= 65536
                        or len(value['sha256']) != 64
                        or any(char not in '0123456789abcdef' for char in value['sha256'])):
                    raise ValueError('Pin fixture không hợp lệ')
                source = Path(value['path'])
                if not source.is_absolute():
                    source = source_root / source
                suffix = '.json' if source.suffix == '.json' else '.bin'
                relative = 'data/' + value['sha256'] + suffix
                save(source, relative, dict(bytes=value['bytes'], sha256=value['sha256']))
                value['path'] = relative
            for child in value.values():
                assets(child)
        elif isinstance(value, list):
            for child in value:
                assets(child)

    value = copy.deepcopy(config)
    admission = value['diagnostic_two_lobby']['account_admission']
    if (admission.get('profile_mode') != 'database_zero'
            or not value.get('authenticated_relay')
            or value['diagnostic_two_lobby']['fixed_room'].get('endpoint_policy') != 'authenticated_relay'):
        raise ValueError('Gói yêu cầu account database và relay xác thực hiện hành')
    if pack_scope == 'full-game':
        # MonGolem01 publishes 22 object positions together, often two
        # updates in one burst. Match the per-route receiver capacity.
        relay = value['authenticated_relay']
        if relay.get('queue_messages') == 32:
            relay['queue_messages'] = 64
    if self_host and not admission.get('prelogin_tls'):
        raise ValueError('Gói S1 yêu cầu prelogin_tls')
    if pack_scope is not None:
        two = value['diagnostic_two_lobby']
        managed = two['managed_rooms']
        room = two['fixed_room']
        if not managed.get('player_round') or not managed.get('player_choices') or room.get('battle'):
            raise ValueError('Xuất pack yêu cầu managed player round có lựa chọn và không dùng legacy Battle')
        for key in ('terrain', 'bomb_cancellation', 'map_profile'):
            room.pop(key, None)
        room.setdefault('map_choices', [])
        for choice in room['map_choices']:
            for key in ('terrain', 'bomb_cancellation', 'map_profile'):
                choice.pop(key, None)
        managed['player_round'].pop('pack_stats', None)
        if not external_tls:
            for section in ('public_launcher', 'prelogin_tls'):
                if admission.get(section) is not None:
                    admission[section]['certificate'] = '@INSTALL@'
    assets(value)
    admission.update(database='@STATE@/accounts.sqlite', launch_socket='@STATE@/launch.sock')
    # Public TLS pins are assets; matching private keys are provisioned separately.
    for section, key in [('public_launcher', 'launcher.pk8'), ('prelogin_tls', 'prelogin.pk8')]:
        if admission.get(section) is not None:
            admission[section]['private_key'] = '@STATE@/' + key
            admission[section].setdefault('session_ttl_seconds', 28_800)
            admission[section].setdefault('session_idle_seconds', 1_800)
    architecture = None
    binary_names = ['kr-service', 'kr-admin']
    if not windows:
        binary_names += ['kr-companion']
    if pack_scope is not None:
        binary_names += ['kr-launch-identity']
        if not windows:
            binary_names += ['kr-load']
    has_win_gui = self_host and windows and (Path(binaries) / 'boom-server-gui.exe').is_file()
    if self_host:
        binary_names += ['boom-server-gui'] if has_win_gui else ['boom-server']
    has_linux_gui = self_host and not windows and (Path(binaries) / 'boom-server-gui').is_file()
    if has_linux_gui:
        binary_names += ['boom-server-gui']
    for name in binary_names:
        relative = executable(Path(), name, target)
        source = Path(binaries) / relative.name
        with source.open('rb') as stream:
            if windows:
                dos = stream.read(64)
                if len(dos) != 64 or dos[:2] != b'MZ':
                    raise ValueError('Gói Windows yêu cầu binary PE x86-64')
                stream.seek(struct.unpack_from('<I', dos, 60)[0])
                # PE signature, IMAGE_FILE_MACHINE_AMD64, and PE32+ magic.
                header = stream.read(26)
                if (len(header) != 26 or header[:6] != b'PE\0\0\x64\x86'
                        or header[24:] != b'\x0b\x02'):
                    raise ValueError('Gói Windows yêu cầu binary PE x86-64')
            else:
                header = stream.read(20)
                if len(header) != 20 or header[:6] != b'\x7fELF\x02\x01':
                    raise ValueError('Gói server yêu cầu binary ELF64 little-endian')
                machine = struct.unpack_from('<H', header, 18)[0]
                if machine not in [62, 183] or architecture not in [None, machine]:
                    raise ValueError('Các binary phải cùng kiến trúc Linux được hỗ trợ')
                architecture = machine
        if windows and name in ('boom-server', 'boom-server-gui'):
            dest = 'BoomServer.exe'
        elif not windows and name == 'boom-server-gui':
            dest = 'BoomServer'
        else:
            dest = relative.as_posix()
        save(source, dest, mode=0o500)
    if (architecture == 62 and not target.startswith('x86_64-')) or (architecture == 183 and not target.startswith('aarch64-')):
        raise ValueError('Target khai báo không khớp ELF machine')
    template = out / 'config.template.json'
    template.write_text(json.dumps(value, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    template.chmod(0o400)
    rows[template.name] = dict(path=template.name, bytes=template.stat().st_size, sha256=digest(template), mode=0o400)
    save(Path(__file__).with_name('rust_package_runtime.py'), 'kr-package.py', mode=0o500)
    manifest = dict(schema='kre-service-package-v1', target=target,
                    files=[rows[key] for key in sorted(rows)],
                    limits='Validated input recipe and fixture pins, not a fresh export from pack. Requires compatible Linux ABI and Python; Internet/native/load/restore/soak acceptance remains separate.')
    manifest.update({'pe_machine': 0x8664} if windows else {'elf_machine': architecture})
    if pack_scope is not None:
        support = ('kr_pack_export.py', 'kr_pack_config.py', 'content_census.py',
                   'export_map_profile.py', 'rust_map_profile.py')
        if pack_scope == 'full-game':
            support += ('kr_f1e_script_audit.py', 'l10n_949x.py')
        catalog = OPT_IN_CATALOGS.get(pack_scope)
        if catalog is not None:
            # Đặt exporter sâu một cấp để phép tra Path(__file__).parents[1] trỏ vào gốc gói.
            (out / 'kr_pack_export').mkdir(mode=0o700)
            (out / 'docs/evidence/content').mkdir(mode=0o700, parents=True)
            for name in (catalog, 'f2-f3-tile-grid-census.json'):
                relative = 'docs/evidence/content/' + name
                save(ROOT / relative, relative)
        for name in support:
            relative = 'kr_pack_export/__init__.py' if catalog is not None and name == 'kr_pack_export.py' else name
            save(ROOT / 'tools' / name, relative)
        (out / 'server').mkdir(mode=0o700)
        for name in ('probe_codec.py', 'room_title.py'):
            save(ROOT / 'server' / name, 'server/' + name)
        manifest.update(pack_scope=pack_scope, files=[rows[key] for key in sorted(rows)],
                        limits='Pack KR 00967 được kiểm và xuất ở máy cài. Bundle chỉ giữ mẫu wire và cấu hình vận hành.')
        if catalog is not None:
            manifest.update(map_selection, limits='Yêu cầu pack KR 00967 ở máy cài. '
                                                   'Gói giữ mẫu wire, cấu hình, catalog và census cho phạm vi đã chọn.')
    if pack_data is not None:
        # Chỉ JSON map/vật phẩm/chỉ số nhân vật; không chứa .idx/.idd/.bik/.exe/.dll của client.
        (out / 'pack-data').mkdir(mode=0o700)
        for source in sorted(pack_data.iterdir()):
            if source.suffix != '.json':
                raise ValueError('Dữ liệu đóng sẵn chỉ được chứa file JSON')
            save(source, 'pack-data/' + source.name)
        export_manifest = json.loads((pack_data / 'manifest.json').read_bytes())
        manifest.update(pack_data='pack-data', pack_data_identity=export_manifest['identity'],
                        files=[rows[key] for key in sorted(rows)],
                        limits='Kèm dữ liệu JSON xuất sẵn từ pack KR 00967 (pack-data/, kiểm hash hai lớp). '
                               'Không kèm file client; --game-dir chỉ để xuất lại khi dev/build.')
        if pack_scope == 'full-game' and full_game_maps is not None:
            manifest['full_game_maps'] = list(full_game_maps)
    if shop_ssi1 is None and self_host and pack_scope == 'full-game' and (SHOP_SSI1 / 'fxstock0.ini').is_file():
        shop_ssi1 = SHOP_SSI1
    if shop_ssi1 is not None:
        shop_src = Path(shop_ssi1)
        if not (shop_src / 'fxstock0.ini').is_file():
            raise ValueError('Thư mục shop-ssi1 thiếu fxstock0.ini')
        (out / 'shop-ssi1').mkdir(mode=0o700)
        for source in sorted(shop_src.iterdir()):
            if source.is_file() and re.fullmatch(r'fxstock[0-9]\.ini', source.name):
                save(source, 'shop-ssi1/' + source.name)
        manifest.update(shop_ssi1='shop-ssi1', files=[rows[key] for key in sorted(rows)])
    if self_host and pack_scope == 'full-game' and (MAP_NAMES / 'fxdynmapinfo.vi.ssd').is_file():
        (out / 'map-names').mkdir(mode=0o700)
        for source in sorted(MAP_NAMES.iterdir()):
            if source.is_file() and re.fullmatch(r'(fxdynmapinfo\.(vi|en)\.ssd|map_display_names\.json)', source.name):
                save(source, 'map-names/' + source.name)
        manifest.update(map_names='map-names', files=[rows[key] for key in sorted(rows)])
    if self_host:
        if windows:
            (out / 'python').mkdir(mode=0o700)
            with zipfile.ZipFile(windows_python) as archive, tempfile.TemporaryDirectory() as directory:
                for item in archive.infolist():
                    if item.is_dir() or not item.filename.isascii() or not all(
                            c.isalnum() or c in '.-_' for c in item.filename):
                        raise ValueError('Tên file Python nhúng không hợp lệ')
                    source = Path(directory) / item.filename
                    with archive.open(item) as origin, source.open('xb') as target_file:
                        shutil.copyfileobj(origin, target_file)
                    save(source, 'python/' + item.filename, mode=0o500 if item.filename.endswith('.exe') else 0o400)
        else:
            (out / 'deploy').mkdir(mode=0o700)
            for name in DEPLOY_FILES:
                save(ROOT / 'server' / 'self-host' / name, 'deploy/' + name,
                     mode=0o500 if name == 'install.sh' else 0o400)
        (out / 'player' / 'images').mkdir(mode=0o700, parents=True)
        for name in ('guide.vi.md', 'guide.en.md', 'guide.ko.md',
                     'admin.vi.md', 'admin.en.md', 'admin.ko.md',
                     'images/boomserver-s1.png'):
            save(ROOT / 'docs' / 'player' / name, 'player/' + name)
        for name in ('server-icon.svg', 'server-icon-256.png'):
            save(ROOT / 'assets' / 'brand' / name, name)
        if has_linux_gui:
            desktop = out / 'BoomServer.desktop.template'
            desktop.write_text(
                '[Desktop Entry]\nType=Application\nName=BoomServer\n'
                'Exec="/absolute/path/to/BoomServer"\n'
                'Icon=/absolute/path/to/server-icon.svg\n'
                'Terminal=false\nCategories=Game;Network;\n',
                encoding='utf-8',
            )
            desktop.chmod(0o400)
            save(desktop, desktop.name)
        readme = out / 'README-SERVER.txt'
        linux_gui_header = (
            'Giải nén cả gói. Trên Linux desktop, mở thẳng ./BoomServer để dùng cửa sổ điều khiển\n'
            '(đặt tên Server, bấm Chạy, sao chép mã mời SV-…, mở Quản trị GM, bật/tắt Unlock All, Sao lưu).\n'
            'Để thêm vào menu ứng dụng, sao chép BoomServer.desktop.template vào ~/.local/share/applications/BoomServer.desktop\n'
            'rồi sửa Exec và Icon thành đường dẫn đầy đủ tới BoomServer và server-icon.svg.\n\n'
            'Với máy chủ không màn hình / VPS, dùng Docker Compose trong thư mục gói:\n'
            if has_linux_gui else
            'Giải nén cả gói. Với Docker Compose, chạy các lệnh sau trong thư mục gói:\n'
        )
        instructions = (
            'Giải nén cả gói, mở BoomServer.exe, đặt tên Server rồi bấm Chạy.\n'
            'Khi Server đã chạy, sao chép mã mời SV-… gửi cho người chơi và bấm Quản trị GM để mở trang điều hành cục bộ.\n'
            'Dùng Sao lưu để lưu dữ liệu và Dừng trước khi tắt máy.\n'
            if windows else
            linux_gui_header +
            '  docker compose -f deploy/compose.yaml up -d\n'
            '  docker compose -f deploy/compose.yaml exec boom /opt/boom/bin/boom-server short-invite\n'
            '  docker compose -f deploy/compose.yaml exec boom /opt/boom/bin/boom-server admin-url\n'
            'Nếu dùng systemd, chạy sudo ./deploy/install.sh "Boom Club", rồi lấy mã mời hoặc URL quản trị\n'
            'bằng sudo -u boom-server boom-server short-invite | admin-url (mở từ xa qua ssh -L <port>:127.0.0.1:<port> operator@example.invalid).\n'
            'Giữ và sao lưu dữ liệu Server.\n'
        )
        readme.write_text('BoomServer — Tự mở Server\n\n' + instructions +
                          '\nXem player/guide.vi.md và player/admin.vi.md để biết thêm.\n',
                          encoding='utf-8-sig' if windows else 'utf-8')
        readme.chmod(0o400)
        save(readme, readme.name)
        manifest.update(self_host=True, files=[rows[key] for key in sorted(rows)])
    path = out / 'manifest.json'
    path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    path.chmod(0o400)
    result = digest(path)
    if self_host:
        sidecar = out / 'manifest.sha256'
        sidecar.write_text(result + '\n', encoding='ascii')
        sidecar.chmod(0o400)
    verify(out, result)
    return result


def write_server_archive(package, archive, *, windows, root_name):
    members = [package, *sorted(package.rglob('*'))]
    if windows:
        with zipfile.ZipFile(archive, 'x', zipfile.ZIP_DEFLATED, compresslevel=3) as zipped:
            for path in members:
                zipped.write(path, Path(root_name) / path.relative_to(package))
    else:
        with tarfile.open(archive, 'x:gz', compresslevel=3) as tar:
            for path in members:
                tar.add(path, (Path(root_name) / path.relative_to(package)).as_posix(), recursive=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--base', type=Path, required=True)
    parser.add_argument('--binary-dir', type=Path, required=True)
    parser.add_argument('--target', required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--pack-scope', choices=PACK_SCOPES, default='g1')
    parser.add_argument('--f2-map', dest='f2_maps', action='append', help='Tên map F2 opt-in chính xác; có thể lặp lại')
    parser.add_argument('--f3-map', dest='f3_maps', action='append', help='Tên map F3 opt-in chính xác; có thể lặp lại')
    parser.add_argument('--full-game-map', dest='full_game_maps', action='append',
                        help='Tên map full-game đã pin cho QA; có thể lặp lại, ít nhất hai map')
    parser.add_argument('--external-tls', action='store_true',
                        help='Giữ pin TLS công khai hiện có; cấp private key qua state')
    parser.add_argument('--legacy-fixtures', action='store_true',
                        help='Gói cũ từ fixture đã pin, dành cho tái lập/rollback')
    parser.add_argument('--self-host', action='store_true', help='Bao gồm BoomServer và các file triển khai S1')
    parser.add_argument('--windows-python', type=Path, help='ZIP Python nhúng x64 đã pin của gói Windows S1')
    parser.add_argument('--archive', action='store_true', help='Tạo ZIP hoặc tar.gz bên cạnh thư mục gói S1')
    parser.add_argument('--archive-out', type=Path,
                        help='Tạo BoomServer-Windows.zip hoặc BoomServer-Linux.tar.gz tại đường dẫn chỉ định trong local/')
    parser.add_argument('--pack-data', type=Path,
                        help='Thư mục JSON xuất sẵn cho g1/f1/full-game (mặc định server/pack-data/g1 hoặc full-game); '
                             'tạo lại bằng kr_pack_export.py --prebuilt-out')
    parser.add_argument('--no-pack-data', action='store_true',
                        help='Không kèm JSON xuất sẵn; máy cài phải dùng --game-dir (không dùng cho S1)')
    args = parser.parse_args()
    if (args.archive or args.archive_out) and not args.self_host:
        parser.error('--archive và --archive-out yêu cầu --self-host')
    if args.pack_scope in OPT_IN_CATALOGS:
        if args.pack_data is not None:
            parser.error('--pack-data chỉ dùng với g1 hoặc f1 hoặc full-game')
        if args.legacy_fixtures:
            parser.error(f'--legacy-fixtures không dùng với {args.pack_scope}')
    if args.full_game_maps and args.pack_scope != 'full-game':
        parser.error('--full-game-map chỉ dùng với --pack-scope full-game')
    pack_data = (args.pack_data or (FULL_GAME_DATA if args.pack_scope == 'full-game' else PACK_DATA)
                 if args.pack_scope in PREBUILT_SCOPES and not (args.no_pack_data or args.legacy_fixtures)
                 else None)
    out = args.out.resolve()
    local = (ROOT / 'local').resolve()
    if out == local or not out.is_relative_to(local):
        parser.error('Cấu hình/fixture chỉ được đóng gói vào local/')
    windows = args.target == 'x86_64-pc-windows-gnu'
    suffix = '.zip' if windows else '.tar.gz'
    archive = None
    if args.archive_out:
        archive = args.archive_out.resolve()
        if not archive.is_relative_to(local) or archive.is_relative_to(out) or not archive.name.endswith(suffix):
            parser.error(f'--archive-out yêu cầu file {suffix} trong local/ ngoài staging')
    elif args.archive:
        archive = out.with_name(out.name + suffix)
    try:
        value = json.loads(args.base.read_text(encoding='utf-8'))
        result = build(value, args.binary_dir, out, args.target, args.base.resolve().parent,
                       pack_scope=None if args.legacy_fixtures else args.pack_scope, external_tls=args.external_tls,
                       self_host=args.self_host, windows_python=args.windows_python,
                       pack_data=pack_data, f2_maps=args.f2_maps, f3_maps=args.f3_maps,
                       full_game_maps=args.full_game_maps)
        if archive is not None:
            write_server_archive(out, archive, windows=windows,
                                 root_name='BoomServer' if args.archive_out else out.name)
    except (ValueError, OSError, KeyError, TypeError) as error:
        parser.exit(1, f'Không thể đóng gói: {error}\n')
    print(json.dumps(dict(result='package_built_and_verified', manifest_sha256=result)))


if __name__ == '__main__':
    main()
