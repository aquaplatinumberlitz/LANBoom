#!/usr/bin/env python3
"""Kiểm và chạy gói server độc lập với repo; hash manifest lấy từ bản bàn giao."""
import argparse
from contextlib import contextmanager
import hashlib
import ipaddress
import json
import os
from pathlib import Path, PurePosixPath
import stat
import signal
import socket
import subprocess
import sys
import struct
import xml.etree.ElementTree as ET
import time

# ``python -I`` removes the script directory from sys.path.  The standalone
# package runner still needs its sibling exporter/config modules, while -I
# must continue to isolate environment and user-site imports.
package_dir = str(Path(__file__).resolve().parent)
if package_dir not in sys.path:
    sys.path.insert(0, package_dir)


_OPT_IN_ADAPTERS = {'f2-optin': 'f2', 'f3-optin': 'f3'}
PREBUILT_SCOPES = ('g1', 'f1', 'full-game')
FRIENDS_SANDBOX_PROFILE = 'friends-economy.json'
BOT_MODES = ('off', 'room-only', 'full')
BOT_DIFFICULTIES = ('easy', 'normal', 'hard', 'pro')

_F6_CORE_SYSTEMS = (
    'CAPass', 'Câu cá', 'DIYBomb', 'DTT', 'Exchange', 'GrowSprout',
    'HoneyButterChip', 'LineFriends', 'LuckyCard', 'MagicMarket', 'MineExplore',
    'MonWars', 'Nhiệm vụ', 'Partners', 'Pet', 'RetroWriggle', 'SelectionBox',
    'Sự kiện TakeCareOfEvent', 'Sự kiện theo tiền tố Event',
)

_S1_STANDARD_LEVEL_THRESHOLDS = [
    0, 400, 1000, 1800, 2800, 3800, 6300, 7300, 8300, 10800, 11800, 12800,
    15300, 16300, 17300, 22500, 23500, 24500, 27000, 28000, 29000, 31500, 32500, 33500,
    36000, 37000, 38000, 40500, 41500, 42500, 50100, 51100, 52100, 54600, 55600, 56600,
    59100, 60100, 61100, 63600, 64600, 65600, 68100, 69100, 70100, 75300, 79900, 84500,
    92100, 96700, 101500, 109300, 114100, 118900, 126700, 131500, 136300, 144100, 148900, 153700,
    # Extend smoothly to KR 00967 true max level (Lv. 585, "만렙" in AgainMaxLevelUp quests):
    # +5,000 EXP per level above Lv. 60 -> Lv. 585 = 2,778,700 EXP.
    *(153700 + 5000 * step for step in range(1, 526)),
]


def _write_private_json(path, payload):
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'w', encoding='utf-8') as stream:
        json.dump(payload, stream, ensure_ascii=False, separators=(',', ':'))
        stream.write('\n')
    return path


def _default_full_game_policies(policies_dir):
    policies_dir.mkdir(mode=0o700, exist_ok=True)
    f3 = _write_private_json(policies_dir / 'f3-pve-policy.json', {
        'enabled': True,
        'allow_large_f3_grids': True,
    })
    f4 = _write_private_json(policies_dir / 'f4-extended-policy.json', {
        'powerup_kits': {
            'enabled': True,
            'max_equipped_slots': 2,
            'kits': [{'sku': 'kit.powerup.standard', 'bonus': {'bombs': 1, 'blast': 1, 'speed': 1}}],
        },
        'booster_tickets': {
            'enabled': True,
            'exp_percent': 150,
            'lucci_percent': 150,
            'bonus_cap': {'exp': 500, 'lucci': 500},
            'allowed_rooms': [{'room_group': 'normal', 'mode': 'free', 'maps': ['Forest07', 'Tomb12', 'Village10']}],
        },
        'titles': {
            'enabled': True,
            'equip_slot': 'title',
            'notify_on_unlock': True,
            'unlock_table': [{'title': 'starter', 'condition': 'first_login'}],
        },
        'level_rewards': {
            'enabled': True,
            'character_milestones': None,
            'level_up_lucci_table': [{'character': 0, 'level': 2, 'lucci': 500}],
        },
        'lucci_vault': {
            'enabled': True,
            'base_lucci_cap': 100000,
            'expansion_step': 50000,
            'max_expansions': 10,
            'max_lucci_cap': 1000000,
        },
        'record_erasers': {
            'enabled': True,
            'allowed_scopes': ['win_loss'],
            'require_audit': True,
            'erasers': [{'sku': 'item.record_eraser', 'reset_to': {'win_loss': {'wins': 0, 'losses': 0}}}],
        },
        'gift_coupons': {
            'enabled': True,
            'giftable_skus': ['item.gift.starter'],
            'gift_limits': {'max_quantity': 10, 'max_per_window': 20, 'window_seconds': 3600},
            'coupon_offers': [{'offer': 'welcome', 'valid_for_seconds': 86400,
                               'grant': {'sku': 'item.gift.starter', 'quantity': 1}}],
        },
        'second_password': {
            'enabled': False,
            'max_failed_attempts': 5,
            'failure_window_seconds': 900,
            'cooldown_seconds': 300,
        },
        'upgrades': {
            'enabled': True,
            'recipes': [{
                'family': 'item',
                'sku': 'item.upgrade.base',
                'from_level': 1,
                'to_level': 2,
                'max_level': 5,
                'materials': [{'sku': 'item.upgrade.stone', 'quantity': 1}],
                'lucci_cost': 100,
                'success_bps': 10000,
                'on_failure': 'keep',
                'charge_on_failure': False,
            }],
        },
    })
    f5 = _write_private_json(policies_dir / 'f5-social-policy.json', {
        'whisper': True,
        'guild_chat': True,
        'megaphone': {
            'global': True,
            'channel': True,
            'cooldown_seconds': 5,
            'window_seconds': 3600,
            'quota': 64,
        },
        'note_inbox_cap': 100,
        'couple': True,
        'plaza_zones': {
            'square': {'max_occupants': 32, 'seats': 8},
        },
    })
    f6 = _write_private_json(policies_dir / 'f6-events-policy.json', {
        'schema': 'kre.f6-events-policy.v1',
        'default_enabled': False,
        'systems': {
            name: {
                'enabled': True,
                'start_utc': '2020-01-01T00:00:00Z',
                'end_utc': '2036-01-01T00:00:00Z',
                'rate_caps': {'per_account_per_hour': 60, 'global_per_minute': 600},
            }
            for name in _F6_CORE_SYSTEMS
        },
    })
    f7 = _write_private_json(policies_dir / 'f7-custom-map-policy.json', {
        'enabled': True,
        'max_maps_per_owner': 16,
        'max_payload_bytes': 8192,
    })
    return dict(f3=f3, f4=f4, f5=f5, f6=f6, f7=f7)


def digest(path):
    value = hashlib.sha256()
    with Path(path).open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()


def link_or_reparse(path):
    info = path.lstat()
    return (stat.S_ISLNK(info.st_mode)
            or bool(getattr(info, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT))


def executable(root, name, target):
    return root / 'bin' / (name + ('.exe' if target.endswith('-windows-gnu') else ''))


def member(root, name):
    relative = PurePosixPath(name)
    if (not name or ':' in name or '\\' in name or relative.is_absolute() or relative.as_posix() != name
            or any(part in ['.', '..'] for part in relative.parts)):
        raise ValueError('Đường dẫn manifest không hợp lệ')
    path = root
    for part in relative.parts:
        path = path / part
        if link_or_reparse(path):
            raise ValueError('Gói không cho phép symlink hoặc reparse point')
    if not path.resolve().is_relative_to(root.resolve()):
        raise ValueError('Đường dẫn vượt gói')
    return path


def verify(root, expected_sha256, *, check_modes=None):
    root = Path(root).resolve(strict=True)
    manifest = member(root, 'manifest.json')
    if digest(manifest) != expected_sha256:
        raise ValueError('Manifest không khớp hash bàn giao')
    data = json.loads(manifest.read_text(encoding='utf-8'))
    if data.get('schema') != 'kre-service-package-v1' or not data.get('files'):
        raise ValueError('Schema gói không hợp lệ')
    if check_modes is None:
        check_modes = os.name != 'nt'
    names = set()
    for row in data['files']:
        path = member(root, row['path'])
        if row['path'] in names or row['path'] == 'manifest.json':
            raise ValueError('Đường dẫn manifest bị lặp')
        names.add(row['path'])
        info = path.stat()
        if (not stat.S_ISREG(info.st_mode) or info.st_size != row['bytes']
                or digest(path) != row['sha256']
                or (check_modes and stat.S_IMODE(info.st_mode) != row['mode'])):
            raise ValueError('File gói không khớp manifest')
    actual = set()
    for path in root.rglob('*'):
        if link_or_reparse(path):
            raise ValueError('Gói không cho phép symlink hoặc reparse point')
        if path.is_file() and path != manifest:
            actual.add(path.relative_to(root).as_posix())
    if data.get('self_host') is True:
        sidecar = member(root, 'manifest.sha256')
        if sidecar.read_text(encoding='ascii').strip() != expected_sha256:
            raise ValueError('Mã SHA-256 của gói S1 không khớp bàn giao')
        actual.remove('manifest.sha256')
    if actual != names:
        raise ValueError('Gói chứa file ngoài manifest')
    return data


def private_state(root, state, admin=None):
    root = Path(root).resolve(strict=True)
    state = Path(state)
    if not state.is_absolute() or state.resolve().is_relative_to(root):
        raise ValueError('State phải ở đường dẫn tuyệt đối riêng ngoài gói')
    if os.name == 'nt':
        admin = admin or str(root / 'bin/kr-admin.exe')
        # Create with an explicit inheritable DACL in a trusted existing parent.
        subprocess.run([admin, 'private-dir', str(state)], check=True, stdout=subprocess.DEVNULL)
    else:
        state.mkdir(mode=0o700, parents=True, exist_ok=True)
        if state.is_symlink() or state.stat().st_uid != os.getuid() or state.stat().st_mode & 0o077:
            raise ValueError('State phải thuộc người chạy và có quyền 0700')
    return state.resolve()


@contextmanager
def package_lock(state):
    path = state / 'service.lock'
    if os.name == 'nt':
        import msvcrt
        if path.exists() or path.is_symlink():
            if link_or_reparse(path) or not path.is_file():
                raise ValueError('Khoá runner phải là file thường')
        flags = os.O_RDWR | os.O_CREAT | os.O_BINARY
    else:
        import fcntl
        flags = os.O_WRONLY | os.O_CREAT | os.O_NOFOLLOW
    fd = os.open(path, flags, 0o600)
    try:
        if os.name == 'nt':
            msvcrt.locking(fd, msvcrt.LK_NBLCK, 1)
        else:
            fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield fd
    finally:
        os.close(fd)


def package_tls(root, state):
    config = json.loads((root / 'config.template.json').read_text(encoding='utf-8'))
    admission = config['diagnostic_two_lobby']['account_admission']
    return {key: state / (key + '-identity') for key in ('public_launcher', 'prelogin_tls')
            if (admission.get(key) or {}).get('certificate') == '@INSTALL@'}


def init_tls(root, state, target):
    for destination in package_tls(root, state).values():
        if not destination.exists():
            subprocess.run([str(executable(root, 'kr-launch-identity', target)), str(destination)],
                           check=True, cwd=state, stdout=subprocess.DEVNULL)
        if link_or_reparse(destination) or not all((destination / name).is_file()
                                                for name in ('private.pk8', 'certificate.der')):
            raise ValueError('TLS identity chưa đầy đủ; cần provision lại trong state riêng')


def configure_friends(config):
    two = config['diagnostic_two_lobby']
    admission = two['account_admission']
    tls = admission.get('prelogin_tls') or {}
    if tls.get('certificate') != '@INSTALL@' or not admission.get('patched_949x_names'):
        raise ValueError('O1 yêu cầu TLS tự sinh và client 949x')
    config.update(bind='127.0.0.1', allowed_peers=['127.0.0.1'], network_scope='private_lab')
    config.pop('udp_relay', None)
    for actor in two['actors']:
        actor['peer'] = '127.0.0.1'
        actor.pop('reported_login_ipv4', None)
    for key in ('public_launcher', 'backup', 'diagnostic_identity_strings'):
        admission.pop(key, None)
    with (socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as login,
          socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as peer):
        login.bind(('127.0.0.1', 0))
        peer.bind(('127.0.0.1', 0))
        tls.update(bind=f'127.0.0.1:{login.getsockname()[1]}', friends_guest_only=True,
                   prelogin_seconds=180, admissions_per_ip_per_minute=60,
                   max_connections=24, max_unauthenticated=16, max_per_ip=24)
        relay = f'127.0.0.1:{peer.getsockname()[1]}'
        relay_cfg = config['authenticated_relay']
        relay_cfg.update(
            bind=relay,
            advertise=relay,
            max_peers=max(32, relay_cfg.get('max_peers', 8)),
            route_capacity=max(256, relay_cfg.get('route_capacity', 16)),
        )


def _concrete_ipv4(host):
    ip = ipaddress.IPv4Address(host)
    if ip.is_unspecified or ip.is_multicast or str(ip) == '255.255.255.255':
        raise ValueError('Địa chỉ IPv4 không hợp lệ')
    return ip


def _validated_policy_path(value, label):
    """Return a resolved JSON-object policy path after fail-closed checks."""
    candidate = Path(value)
    absolute = candidate if candidate.is_absolute() else Path.cwd() / candidate
    current = Path(absolute.anchor)
    try:
        for part in absolute.parts[1:]:
            current /= part
            info = current.lstat()
            if stat.S_ISLNK(info.st_mode) or bool(
                    getattr(info, 'st_file_attributes', 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
                raise ValueError(f'{label} không được là symlink hoặc nằm trong parent symlink')
        info = absolute.stat()
        if not stat.S_ISREG(info.st_mode):
            raise ValueError(f'{label} phải là file thường')
        with absolute.open('r', encoding='utf-8') as stream:
            policy = json.load(stream)
        if not isinstance(policy, dict):
            raise ValueError(f'{label} phải là JSON object')
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as error:
        raise ValueError(f'{label} không hợp lệ') from error
    return absolute.resolve(strict=True)


def configure_economy(config, *, friends=False, s1=False, economy_profile=None,
                      emit_lucci_135=False, project_own291_level=False,
                      emit_f4_profile_23: bool = False,
                      web_shop_bind=None, unlock_all=False,
                      f4_extended_policy=None, f3_pve_policy=None, f6_events_policy=None,
                      f5_social_policy=None, f7_custom_map_policy=None):
    """Apply opt-in F4 economy, S->C 135/291, unlock_all, and embedded web shop settings."""
    if (economy_profile is None and not emit_lucci_135 and not project_own291_level
            and not emit_f4_profile_23
            and web_shop_bind is None and not unlock_all and f4_extended_policy is None
            and f3_pve_policy is None and f6_events_policy is None
            and f5_social_policy is None and f7_custom_map_policy is None):
        return
    admission = config['diagnostic_two_lobby']['account_admission']
    if economy_profile is not None:
        profile = Path(economy_profile)
        if not os.path.lexists(profile) or link_or_reparse(profile) or not profile.is_file():
            raise ValueError('Hồ sơ kinh tế F4 không hợp lệ')
        admission['economy_profile_path'] = str(profile.resolve())
        admission['persist_matches'] = True
        if friends:
            admission['unlock_all_catalog'] = True
    for value, key, label in (
            (f4_extended_policy, 'f4_extended_policy', 'Hồ sơ policy F4 extended'),
            (f3_pve_policy, 'f3_pve_policy', 'Hồ sơ policy F3 PvE'),
            (f6_events_policy, 'f6_events_policy', 'Hồ sơ policy F6 events'),
            (f5_social_policy, 'f5_social_policy', 'Hồ sơ policy F5 social'),
            (f7_custom_map_policy, 'f7_custom_map_policy', 'Hồ sơ policy F7 custom map')):
        if value is not None:
            admission[key] = str(_validated_policy_path(value, label))
    if unlock_all:
        if admission.get('profile_mode') != 'database_zero':
            raise ValueError('unlock_all yêu cầu profile_mode database_zero')
        admission['unlock_all_catalog'] = True
    if emit_lucci_135:
        if admission.get('profile_mode') != 'database_zero':
            raise ValueError('emit_lucci_135 yêu cầu profile_mode database_zero')
        admission['emit_lucci_135'] = True
    if project_own291_level:
        if admission.get('profile_mode') != 'database_zero':
            raise ValueError('project_own291_level yêu cầu profile_mode database_zero')
        admission['project_own291_level'] = True
    if emit_f4_profile_23:
        if admission.get('profile_mode') != 'database_zero':
            raise ValueError('emit_f4_profile_23 yêu cầu profile_mode database_zero')
        admission['emit_f4_profile_23'] = True
    if web_shop_bind is not None:
        if admission.get('profile_mode') != 'database_zero':
            raise ValueError('web_shop yêu cầu profile_mode database_zero')
        try:
            host, port_text = web_shop_bind.rsplit(':', 1)
            ip = _concrete_ipv4(host)
            port = int(port_text)
        except ValueError as err:
            raise ValueError('Địa chỉ web_shop không hợp lệ') from err
        if port < 1 or port > 65535:
            raise ValueError('Địa chỉ web_shop không hợp lệ')
        if friends or s1:
            allowed_peers = ['127.0.0.1']
        else:
            peers = []
            for peer in config.get('allowed_peers') or []:
                try:
                    peers.append(str(_concrete_ipv4(peer)))
                except ValueError:
                    pass
            allowed_peers = list(dict.fromkeys(peers)) or ['127.0.0.1']
        admission['web_shop'] = {
            'bind': f'{ip}:{port}',
            'allowed_peers': allowed_peers,
            'max_connections': 16,
            'request_timeout_ms': 2000,
            'max_body_bytes': 8192,
            'session_ttl_seconds': 300,
            'unlock_all': bool(admission.get('unlock_all_catalog', False)),
        }


def opt_in_pack_maps(manifest, args, scope, needs_pack):
    selected = None
    for opt_in_scope, adapter in _OPT_IN_ADAPTERS.items():
        key, flag = f'{adapter}_maps', f'--{adapter}-map'
        cli_maps = getattr(args, key)
        if scope != opt_in_scope:
            if key in manifest or cli_maps is not None:
                raise ValueError(f'{flag} và {key} chỉ dùng với {opt_in_scope}')
            continue
        if cli_maps is not None and not needs_pack:
            raise ValueError(f'{flag} chỉ dùng với export, run, prepare-friends hoặc prepare-s1')
        if key in manifest and cli_maps is not None:
            raise ValueError(f'Chỉ chọn {flag} hoặc {key} trong manifest')
        if key in manifest or cli_maps is not None:
            selected = manifest.get(key, cli_maps)
            if (not isinstance(selected, list) or not selected
                    or any(not isinstance(name, str) or not name.strip() for name in selected)):
                raise ValueError(f'{flag} hoặc {key} phải chứa danh sách tên map không rỗng')
    if scope in _OPT_IN_ADAPTERS and needs_pack and selected is None:
        adapter = _OPT_IN_ADAPTERS[scope]
        raise ValueError(f'{scope} yêu cầu --{adapter}-map hoặc {adapter}_maps trong manifest')
    return selected


def prepare(root, state, cache=None, scope=None, f1_maps=None, *, opt_in_maps=None, full_game_maps=None,
            friends=False, s1=False,
            economy_profile=None, emit_lucci_135=False, project_own291_level=False,
            emit_f4_profile_23: bool = False, allow_coop_single_team_start: bool | None = None,
            web_shop_bind=None, unlock_all=False, f4_extended_policy=None,
            f3_pve_policy=None, f6_events_policy=None, f5_social_policy=None,
            f7_custom_map_policy=None, friends_sandbox_profile=None,
            friends_shop_ssi1_dir=None, s1_shop_ssi1_dir=None, fxdynmapinfo=None, map_lang='vi',
            bot_mode=None, initial_bots=None, bot_difficulty=None):
    if friends and s1:
        raise ValueError('O1 và S1 dùng hai cấu hình phục vụ riêng')
    has_bot_opts = (bot_mode is not None or initial_bots is not None or bot_difficulty is not None)
    effective_bot_mode = None
    effective_initial_bots = 0
    effective_bot_difficulty = 'normal'
    if friends or s1 or has_bot_opts:
        effective_bot_mode = ('full' if (friends or s1) else 'off') if bot_mode is None else bot_mode
        if effective_bot_mode not in BOT_MODES:
            raise ValueError('Chế độ Bot AI không hợp lệ')
        effective_initial_bots = 0 if initial_bots is None else initial_bots
        if (isinstance(effective_initial_bots, bool)
                or not isinstance(effective_initial_bots, int)
                or not (0 <= effective_initial_bots <= 7)):
            raise ValueError('Số Bot khởi đầu phải nằm trong khoảng 0..7')
        effective_bot_difficulty = 'normal' if bot_difficulty is None else bot_difficulty
        if effective_bot_difficulty not in BOT_DIFFICULTIES:
            raise ValueError('Độ khó Bot AI không hợp lệ')
    if friends_sandbox_profile is not None and (not friends or economy_profile is not None or web_shop_bind is not None):
        raise ValueError('Sandbox O1 dùng hồ sơ kinh tế đóng sẵn và web shop loopback')
    if scope in _OPT_IN_ADAPTERS and (cache is None or not opt_in_maps):
        raise ValueError(f'{scope} yêu cầu cache và danh sách map đã chọn')
    if scope == 'full-game':
        if cache is None:
            raise ValueError('full-game yêu cầu dữ liệu JSON đã xuất từ pack')
        from kr_pack_export import full_game_maps as read_full_game_maps
        full_maps = read_full_game_maps(cache, selected_maps=full_game_maps)
    state = private_state(root, state)
    launch_socket = state / 'launch.sock'
    config = json.loads((root / 'config.template.json').read_text(encoding='utf-8'))
    two = config['diagnostic_two_lobby']
    room = two.get('fixed_room')
    if scope == 'full-game':
        # MonGolem01 publishes 22 object positions together and can emit two
        # updates in one burst. Keep the runtime S1/O1 config in step with the
        # full-game package builder; leaving the recipe's 32-message default
        # here drops valid co-op state before it reaches QUIC.
        relay = config.get('authenticated_relay')
        if isinstance(relay, dict) and relay.get('queue_messages') == 32:
            relay['queue_messages'] = 64
    if scope == 'full-game' or allow_coop_single_team_start:
        managed = two.get('managed_rooms')
        if (not isinstance(room, dict) or not isinstance(managed, dict)
                or not isinstance(managed.get('player_round'), dict)):
            feature = 'full-game' if scope == 'full-game' else 'allow_coop_single_team_start'
            raise ValueError(f'{feature} yêu cầu fixed_room và managed_rooms.player_round')
        if scope == 'full-game' and (managed.get('player_choices') is not True
                                     or managed.get('round_profile') is not None):
            raise ValueError('full-game yêu cầu managed_rooms.player_choices và không dùng round_profile')
    if scope != 'full-game' and isinstance(room, dict):
        if allow_coop_single_team_start:
            room['allow_coop_single_team_start'] = True
        else:
            room.pop('allow_coop_single_team_start', None)
    admission = two['account_admission']
    admission.update(database=str(state / 'accounts.sqlite'), launch_socket=str(launch_socket))
    for section, key in [('public_launcher', 'launcher.pk8'), ('prelogin_tls', 'prelogin.pk8')]:
        if admission.get(section) is not None:
            admission[section]['private_key'] = str(state / key)
    if friends:
        configure_friends(config)
    for section, directory in package_tls(root, state).items():
        if friends and section != 'prelogin_tls':
            continue
        cert = directory / 'certificate.der'
        admission[section].update(private_key=str(directory / 'private.pk8'),
                                  certificate=dict(path=str(cert), bytes=cert.stat().st_size,
                                                   sha256=digest(cert)))
    if s1:
        admin_env = os.environ.get('BOOM_ADMIN_PORT', '').strip()
        need_auto_admin = web_shop_bind is None and admission.get('profile_mode') == 'database_zero'
        fixed_admin_port = None
        if need_auto_admin and admin_env and admin_env != '0':
            if not (admin_env.isascii() and admin_env.isdigit()):
                raise ValueError('BOOM_ADMIN_PORT không hợp lệ')
            fixed_admin_port = int(admin_env)
            if fixed_admin_port < 1 or fixed_admin_port > 65535:
                raise ValueError('BOOM_ADMIN_PORT không hợp lệ')
            web_shop_bind = f'127.0.0.1:{fixed_admin_port}'
        # Reserve all ports together so we never choose the same port twice.
        # Rust verifies the service is ready before accepting the first S1 session.
        with (socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as prelogin,
              socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as relay,
              socket.socket(socket.AF_INET, socket.SOCK_STREAM) as launcher,
              socket.socket(socket.AF_INET, socket.SOCK_STREAM) as admin_http):
            for listener in (prelogin, relay, launcher):
                listener.bind(('127.0.0.1', 0))
            spare = None
            try:
                if fixed_admin_port is not None and launcher.getsockname()[1] == fixed_admin_port:
                    spare = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
                    spare.bind(('127.0.0.1', 0))
                    launcher_port = spare.getsockname()[1]
                else:
                    launcher_port = launcher.getsockname()[1]
                if need_auto_admin and web_shop_bind is None:
                    admin_http.bind(('127.0.0.1', 0))
                    web_shop_bind = f'127.0.0.1:{admin_http.getsockname()[1]}'
                prelogin_addr = f'127.0.0.1:{prelogin.getsockname()[1]}'
                relay_addr = f'127.0.0.1:{relay.getsockname()[1]}'
                launcher_addr = f'127.0.0.1:{launcher_port}'
            finally:
                if spare is not None:
                    spare.close()
        config.update(
            bind='127.0.0.1',
            network_scope='private_lab',
            max_connections=max(96, config.get('max_connections', 16)),
        )
        for actor in config['diagnostic_two_lobby']['actors']:
            actor.pop('reported_login_ipv4', None)
            actor['peer'] = f"127.0.0.{1 + actor['identity']}"
        config['allowed_peers'] = list(dict.fromkeys([
            '127.0.0.1', *(actor['peer'] for actor in config['diagnostic_two_lobby']['actors'])
        ]))
        primary = admission['prelogin_tls']
        s1_max_conn = max(64, primary.get('max_connections', 8))
        primary.update(
            bind=prelogin_addr,
            max_connections=s1_max_conn,
            max_unauthenticated=max(16, min(16, primary.get('max_unauthenticated', 8))),
            max_per_ip=s1_max_conn,
            admissions_per_ip_per_minute=max(120, primary.get('admissions_per_ip_per_minute', 5)),
            prelogin_seconds=max(60, primary.get('prelogin_seconds', 10)),
        )
        # Both HTTPS and prelogin use the single leaf pinned in the invite.
        admission['public_launcher'] = {
            'bind': launcher_addr, 'certificate': primary['certificate'], 'private_key': primary['private_key'],
            'max_connections': 64, 'timeout_ms': 2000,
            'session_ttl_seconds': primary['session_ttl_seconds'],
            'session_idle_seconds': primary['session_idle_seconds']
        }
        s1_relay = config['authenticated_relay']
        s1_relay.update(
            bind=relay_addr,
            advertise=relay_addr,
            max_peers=max(96, s1_relay.get('max_peers', 32)),
            route_capacity=max(1024, s1_relay.get('route_capacity', 256)),
        )
    run = state / 'runs' / str(time.time_ns())
    run.mkdir(mode=0o700, parents=True)
    if friends_sandbox_profile is not None:
        # Rust requires either an external profile or inline economy settings.
        admission.pop('economy_policy', None)
        admission.pop('shop_catalog', None)
        economy_profile = friends_sandbox_profile
        unlock_all = emit_lucci_135 = project_own291_level = emit_f4_profile_23 = True
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
            listener.bind(('127.0.0.1', 0))
            web_shop_bind = f'127.0.0.1:{listener.getsockname()[1]}'
        admission['emit_f4_shop_20_reply'] = True
        admission['allow_f4_shop_521_746'] = True
        if friends_shop_ssi1_dir is not None:
            admission['f4_shop_ssi1_dir'] = str(Path(friends_shop_ssi1_dir).resolve())
    if scope == 'full-game' and (friends or s1) and admission.get('profile_mode') == 'database_zero':
        admission['player_full_game_mode'] = True
        if admission.get('prelogin_tls') is not None and admission.get('patched_949x_names') is True:
            admission['enable_b4_live_probe'] = True
        if s1:
            if economy_profile is None and 'economy_policy' not in admission:
                admission['persist_matches'] = True
                admission['economy_policy'] = {
                    'enabled': True,
                    'win': {'exp': 100, 'lucci': 100},
                    'loss': {'exp': 30, 'lucci': 30},
                    'draw': {'exp': 50, 'lucci': 50},
                    'grant_on_disconnect_or_left': False,
                    'level_thresholds': _S1_STANDARD_LEVEL_THRESHOLDS,
                }
            emit_lucci_135 = True
            project_own291_level = True
            emit_f4_profile_23 = True
            admission['emit_f4_shop_20_reply'] = True
            admission['allow_f4_shop_521_746'] = True
            if s1_shop_ssi1_dir is not None:
                admission['f4_shop_ssi1_dir'] = str(Path(s1_shop_ssi1_dir).resolve())
        if any(p is None for p in (f3_pve_policy, f4_extended_policy, f5_social_policy,
                                   f6_events_policy, f7_custom_map_policy)):
            defaults = _default_full_game_policies(run / 'policies')
            f3_pve_policy = defaults['f3'] if f3_pve_policy is None else f3_pve_policy
            f4_extended_policy = defaults['f4'] if f4_extended_policy is None else f4_extended_policy
            f5_social_policy = defaults['f5'] if f5_social_policy is None else f5_social_policy
            f6_events_policy = defaults['f6'] if f6_events_policy is None else f6_events_policy
            f7_custom_map_policy = defaults['f7'] if f7_custom_map_policy is None else f7_custom_map_policy
    configure_economy(config, friends=friends, s1=s1, economy_profile=economy_profile,
                      emit_lucci_135=emit_lucci_135, project_own291_level=project_own291_level,
                      emit_f4_profile_23=emit_f4_profile_23,
                      web_shop_bind=web_shop_bind, unlock_all=unlock_all,
                      f4_extended_policy=f4_extended_policy, f3_pve_policy=f3_pve_policy,
                      f6_events_policy=f6_events_policy, f5_social_policy=f5_social_policy,
                      f7_custom_map_policy=f7_custom_map_policy)
    if effective_bot_mode is not None:
        config['bot_mode'] = effective_bot_mode
        config['initial_bots'] = effective_initial_bots
        config['bot_difficulty'] = effective_bot_difficulty
        if effective_bot_mode != 'off':
            relay_cfg = config.get('authenticated_relay')
            if isinstance(relay_cfg, dict):
                if isinstance(relay_cfg.get('max_peers'), int):
                    relay_cfg['max_peers'] = max(32, relay_cfg['max_peers'])
                if isinstance(relay_cfg.get('route_capacity'), int):
                    relay_cfg['route_capacity'] = max(256, relay_cfg['route_capacity'])
    if cache is not None:
        from kr_pack_config import configure
        from kr_pack_export import F1, G1
        wire = run / 'wire'
        wire.mkdir(mode=0o700)
        maps = G1 if scope == 'g1' else F1 if scope == 'f1' else f1_maps
        if scope in _OPT_IN_ADAPTERS:
            maps = opt_in_maps
        if scope == 'full-game':
            configure(config, root, cache, wire, full_maps, scope,
                      unlock_all=bool(unlock_all or friends or s1),
                      allow_coop_single_team_start=allow_coop_single_team_start,
                      fxdynmapinfo=fxdynmapinfo, map_lang=map_lang)
        else:
            configure(config, root, cache, wire, maps, scope, unlock_all=friends)
    runtime = run / 'config.json'
    fd = os.open(runtime, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, 'w', encoding='utf-8') as stream:
        json.dump(config, stream, ensure_ascii=False, separators=(',', ':'))
        stream.write('\n')
    return runtime, run / 'service', state / 'accounts.sqlite'


def bundled_pack_data(root, manifest, scope):
    """JSON xuất sẵn trong gói (pack-data-rights.json), đã qua verify của manifest gói."""
    if manifest.get('pack_data') != 'pack-data' or scope not in PREBUILT_SCOPES:
        return None
    from kr_pack_export import prebuilt
    data = member(root, 'pack-data')
    selected = manifest.get('full_game_maps') if scope == 'full-game' else None
    return (prebuilt(data, full_game=True, selected_maps=selected)
            if scope == 'full-game' else prebuilt(data))


def friends_pack(player, expected_sha256, pins):
    """Select original package members pinned by the launcher manifest."""
    path = member(player, 'manifest.json')
    if path.stat().st_size > 4 * 1024 * 1024 or digest(path) != expected_sha256:
        raise ValueError('Manifest gói người chơi không khớp')
    value = json.loads(path.read_bytes())
    if value.get('schema') != 'kre-player-package-v1':
        raise ValueError('Cần gói người chơi KR')
    files = {}
    for name, hash_value in pins.items():
        if name.endswith('.idd'):
            rows = (row['parts'][0] for row in value['packs'] if row['path'].casefold() == name.casefold())
        else:
            rows = (row['payload'] for language in value['languages'].values()
                    for row in language['files'] if row['path'].casefold() == name.casefold())
        pin = next((row for row in rows if row['sha256'] == hash_value), None)
        if pin is None:
            raise ValueError(f'Gói người chơi thiếu pack gốc: {name}')
        files[name] = member(player, pin['path'])
    return files

def main(emit_f4_profile_23: bool = False, *, allow_coop_single_team_start: bool | None = None):
    # The verified package stays immutable even when owned by the runner.
    sys.dont_write_bytecode = True
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('command', choices=['verify', 'init-db', 'init-tls', 'restore-db', 'migrate-db', 'export', 'run', 'prepare-friends', 'prepare-s1'])
    parser.add_argument('--manifest-sha256', required=True)
    parser.add_argument('--state', type=Path)
    parser.add_argument('--snapshot', type=Path)
    parser.add_argument('--game-dir', type=Path,
                        help='Tuỳ chọn dev/build: xuất lại từ thư mục game KR 00967 thay cho JSON đóng sẵn; '
                             'O1 dùng gốc gói người chơi')
    parser.add_argument('--f1-map', action='append', help='Tên map chính xác trong gói thử F1-a')
    parser.add_argument('--f2-map', dest='f2_maps', action='append',
                        help='Tên map F2 opt-in; lặp lại hoặc dùng danh sách f2_maps trong manifest')
    parser.add_argument('--f3-map', dest='f3_maps', action='append',
                        help='Tên map F3 opt-in; lặp lại hoặc dùng danh sách f3_maps trong manifest')
    parser.add_argument('--player-manifest-sha256', help='Pin manifest gói người chơi, chỉ dùng với O1')
    parser.add_argument('--shop-lang', choices=('vi', 'en', 'ko'), default='vi',
                        help='Ngôn ngữ danh mục Siêu thị nội bộ khi chạy prepare-friends')
    parser.add_argument('--economy-profile', type=Path, help='File JSON profile kinh tế F4 tuỳ chọn')
    parser.add_argument('--emit-lucci-135', action='store_true', help='Bật phát S->C 135 sau own291 và 175')
    parser.add_argument('--project-own291-level', action='store_true', help='Chiếu level hồ sơ vào S->C 291 (own291)')
    parser.add_argument('--emit-f4-profile-23', action='store_true', help='Bật phát hồ sơ F4 23')
    parser.add_argument('--allow-coop-single-team-start', action='store_true', default=None,
                        help='Cho phép bắt đầu ván co-op khi chỉ có một đội')
    parser.add_argument('--web-shop-bind', help='Địa chỉ IPv4:port mở F4-d HTTP web shop nội bộ')
    parser.add_argument('--unlock-all', action='store_true', help='Bật chế độ F4 O1 unlock_all_catalog không ghi DB')
    parser.add_argument('--f4-extended-policy', type=Path, help='File JSON policy F4 extended tuỳ chọn')
    parser.add_argument('--f3-pve-policy', type=Path, help='File JSON policy F3 PvE tuỳ chọn')
    parser.add_argument('--f6-events-policy', type=Path, help='File JSON policy F6 events tuỳ chọn')
    parser.add_argument('--f5-social-policy', type=Path, help='File JSON policy F5 social tuỳ chọn')
    parser.add_argument('--f7-custom-map-policy', type=Path, help='File JSON policy F7 custom map tuỳ chọn')
    parser.add_argument('--bot-mode', choices=BOT_MODES, default=None,
                        help='Chính sách Bot AI: off | room-only | full')
    parser.add_argument('--initial-bots', type=int, default=None,
                        help='Số Bot AI tự vào phòng đầu tiên (0..7)')
    parser.add_argument('--bot-difficulty', choices=BOT_DIFFICULTIES, default=None,
                        help='Độ khó Bot AI mặc định: easy | normal | hard | pro')
    args = parser.parse_args()
    emit_f4_profile_23 = args.emit_f4_profile_23 or emit_f4_profile_23
    allow_coop_single_team_start = args.allow_coop_single_team_start or allow_coop_single_team_start
    root = Path(__file__).resolve().parent
    try:
        manifest = verify(root, args.manifest_sha256)
        target = manifest['target']
        if (os.name == 'nt') != target.endswith('-windows-gnu'):
            raise ValueError('Gói không khớp với hệ điều hành đang chạy')
        # Windows' embeddable Python does not include the script directory.
        # Add it only once every member of the package has been verified.
        if os.name == 'nt':
            sys.path.insert(0, str(root))
        scope = manifest.get('pack_scope')
        if scope is not None and scope not in (*PREBUILT_SCOPES, 'f1-a', *_OPT_IN_ADAPTERS):
            raise ValueError('Phạm vi pack trong gói không hợp lệ')
        full_game_map_selection = manifest.get('full_game_maps') if scope == 'full-game' else None
        if full_game_map_selection is not None and (
                not isinstance(full_game_map_selection, list)
                or not 2 <= len(full_game_map_selection) <= 1024
                or len(set(full_game_map_selection)) != len(full_game_map_selection)
                or any(not isinstance(name, str) for name in full_game_map_selection)):
            raise ValueError('full_game_maps trong manifest không hợp lệ')
        needs_pack = scope is not None and args.command in ('export', 'run', 'prepare-friends', 'prepare-s1')
        opt_in_maps = opt_in_pack_maps(manifest, args, scope, needs_pack)
        export_options = ({'maps': opt_in_maps, _OPT_IN_ADAPTERS[scope]: True}
                          if needs_pack and opt_in_maps is not None else {})
        if needs_pack and scope == 'full-game':
            export_options = {'full_game': True}
            if full_game_map_selection is not None:
                export_options['full_game_maps'] = full_game_map_selection
        friends_sandbox = (args.command == 'prepare-friends'
                           and manifest.get('friends_unlock_all') is True)
        if allow_coop_single_team_start and args.command not in ('run', 'prepare-friends', 'prepare-s1'):
            raise ValueError('--allow-coop-single-team-start chỉ dùng với run, prepare-friends hoặc prepare-s1')
        if (args.bot_mode is not None or args.initial_bots is not None
                or args.bot_difficulty is not None) and args.command not in ('run', 'prepare-friends', 'prepare-s1'):
            raise ValueError('Cờ Bot AI chỉ dùng với run, prepare-friends hoặc prepare-s1')
        if args.initial_bots is not None and not (0 <= args.initial_bots <= 7):
            raise ValueError('Số Bot khởi đầu phải nằm trong khoảng 0..7')
        if args.command == 'verify':
            print('Gói khớp manifest bàn giao.')
            return
        if (args.command == 'prepare-friends') != (args.player_manifest_sha256 is not None):
            raise ValueError('Chỉ prepare-friends yêu cầu pin manifest gói người chơi')
        if args.state is None:
            raise ValueError('Cần --state riêng')
        if (args.snapshot is not None) != (args.command == 'restore-db'):
            raise ValueError('Chỉ restore-db dùng và yêu cầu --snapshot')
        if (args.economy_profile is not None or args.emit_lucci_135 or args.project_own291_level
                or emit_f4_profile_23
                or args.web_shop_bind is not None or args.unlock_all
                or args.f4_extended_policy is not None or args.f3_pve_policy is not None
                or args.f6_events_policy is not None or args.f5_social_policy is not None
                or args.f7_custom_map_policy is not None) and args.command not in ('run', 'prepare-friends', 'prepare-s1'):
            raise ValueError('Cờ policy chỉ dùng với run, prepare-friends hoặc prepare-s1')
        if scope == 'f1-a' and args.command == 'prepare-friends':
            raise ValueError('Catalog thử F1-a chỉ dùng với export hoặc run, không hỗ trợ O1')
        if (scope == 'f1-a' and args.command in ('export', 'run')) != bool(args.f1_map):
            raise ValueError('Gói F1-a yêu cầu --f1-map khi export hoặc run')
        sandbox_profile = None
        if friends_sandbox:
            if args.economy_profile is not None or args.web_shop_bind is not None:
                raise ValueError('Sandbox O1 dùng hồ sơ kinh tế đóng sẵn và web shop loopback')
            if not any(row['path'] == FRIENDS_SANDBOX_PROFILE for row in manifest['files']):
                raise ValueError('Sandbox O1 yêu cầu pin hồ sơ kinh tế trong manifest')
            sandbox_profile = member(root, FRIENDS_SANDBOX_PROFILE)
        # Mặc định dùng JSON đóng sẵn trong gói; --game-dir chỉ là đường xuất lại cho dev/build.
        prebuilt = (bundled_pack_data(root, manifest, scope)
                    if needs_pack and args.game_dir is None and args.command != 'prepare-friends' else None)
        if needs_pack and args.game_dir is None and prebuilt is None:
            raise ValueError('Gói này không kèm JSON đóng sẵn cho lệnh đã chọn; cần --game-dir')
        if not needs_pack and args.game_dir is not None:
            raise ValueError('--game-dir chỉ dùng khi export, run hoặc chuẩn bị server từ gói pack')
        if args.command in ('export', 'prepare-friends') and scope is None:
            raise ValueError('Gói này dùng fixture; cần gói xuất từ pack')
        if args.command != 'prepare-friends' and args.game_dir is not None and args.state.resolve().is_relative_to(args.game_dir.resolve()):
            raise ValueError('State phải nằm ngoài thư mục game chỉ đọc')
        admin = str(executable(root, 'kr-admin', target))
        state = private_state(root, args.state, admin)
        database = state / 'accounts.sqlite'
        if args.command == 'prepare-s1':
            # The caller holds the runner lock for its entire lifetime. S1
            # owns its TLS identity and never uses an externally installed key.
            if not manifest.get('self_host') or not needs_pack or 'prelogin_tls' not in package_tls(root, state):
                raise ValueError('Cần gói S1 phát hành cùng cấu hình cấp chứng chỉ khi cài')
            init_tls(root, state, target)
            if prebuilt is not None:
                cache = prebuilt
            else:
                from kr_pack_export import export
                cache, _ = export(args.game_dir, state / 'pack-cache', **export_options)
            s1_fxdyn = None
            s1_shop_dir = None
            if args.game_dir is not None:
                cand_fxdyn = args.game_dir / 'fxdynmapinfo.ssd'
                if os.path.lexists(cand_fxdyn) and not link_or_reparse(cand_fxdyn) and cand_fxdyn.is_file():
                    s1_fxdyn = cand_fxdyn
                cand_fx = args.game_dir / 'fxstock0.ini'
                if (os.path.lexists(cand_fx) and not link_or_reparse(cand_fx) and cand_fx.is_file()
                        and not any(link_or_reparse(p) for p in [args.game_dir, *args.game_dir.parents] if str(p))):
                    s1_shop_dir = args.game_dir
            if s1_shop_dir is None and manifest.get('shop_ssi1') == 'shop-ssi1':
                cand_shop = member(root, 'shop-ssi1')
                if (cand_shop / 'fxstock0.ini').is_file():
                    s1_shop_dir = cand_shop
            s1_map_lang = os.environ.get('BOOM_SHOP_LANG', args.shop_lang)
            if s1_fxdyn is None and manifest.get('map_names') == 'map-names':
                cand_map_dir = member(root, 'map-names')
                for lang_try in (s1_map_lang, 'vi'):
                    cand_map_ssd = cand_map_dir / f'fxdynmapinfo.{lang_try}.ssd'
                    if (os.path.lexists(cand_map_ssd) and not link_or_reparse(cand_map_ssd)
                            and cand_map_ssd.is_file()):
                        s1_fxdyn = cand_map_ssd
                        break
            runtime, out, _ = prepare(root, state, cache, scope, s1=True, opt_in_maps=opt_in_maps,
                                      full_game_maps=full_game_map_selection,
                                      economy_profile=args.economy_profile,
                                      emit_lucci_135=args.emit_lucci_135,
                                      project_own291_level=args.project_own291_level,
                                      emit_f4_profile_23=emit_f4_profile_23,
                                      allow_coop_single_team_start=allow_coop_single_team_start,
                                      web_shop_bind=args.web_shop_bind,
                                      unlock_all=args.unlock_all,
                                      f4_extended_policy=args.f4_extended_policy,
                                      f3_pve_policy=args.f3_pve_policy,
                                      f6_events_policy=args.f6_events_policy,
                                      f5_social_policy=args.f5_social_policy,
                                      f7_custom_map_policy=args.f7_custom_map_policy,
                                      s1_shop_ssi1_dir=s1_shop_dir,
                                      fxdynmapinfo=s1_fxdyn, map_lang=s1_map_lang,
                                      bot_mode=args.bot_mode,
                                      initial_bots=args.initial_bots,
                                      bot_difficulty=args.bot_difficulty)
            payload = {'runtime': str(runtime), 'out': str(out)}
            ws = json.loads(runtime.read_bytes())['diagnostic_two_lobby']['account_admission'].get('web_shop')
            if ws is not None:
                payload['web_shop_url'] = f"http://{ws['bind']}/"
                payload['admin_port'] = int(ws['bind'].rsplit(':', 1)[1])
            print(json.dumps(payload))
            return
        with package_lock(state) as lock_fd:
            if args.command == 'restore-db':
                subprocess.run([admin, 'restore', str(args.snapshot.absolute()), str(database)], check=True, cwd=root)
                return
            if args.command == 'migrate-db':
                subprocess.run([admin, 'migrate', str(database)], check=True, cwd=root)
                return
            if args.command == 'init-tls':
                init_tls(root, state, target)
                return
            if args.command == 'init-db':
                if database.exists():
                    raise ValueError('DB đã tồn tại; không ghi đè bằng init-db')
                init_tls(root, state, target)
                request = dict(actor='package-init', reason='Initial package installation', command=dict(op='init'))
                subprocess.run([admin, str(database)],
                               input=json.dumps(request), text=True, check=True, cwd=root)
                return
            cache = prebuilt
            if prebuilt is not None and args.command == 'export':
                print(json.dumps(dict(cache=str(prebuilt), reused=True, prebuilt=True)))
                return
            if needs_pack and prebuilt is None:
                from kr_pack_export import MAPS, PACK_SHA256, export
                if args.command == 'prepare-friends':
                    files = friends_pack(args.game_dir, args.player_manifest_sha256, PACK_SHA256)
                    cache, reused = export(args.game_dir / 'payload', state / 'pack-cache', pack_files=files,
                                           **export_options)
                else:
                    options = export_options or dict(maps=args.f1_map or MAPS, f1=bool(args.f1_map))
                    cache, reused = export(args.game_dir, state / 'pack-cache', **options)
                if args.command == 'export':
                    print(json.dumps(dict(cache=str(cache), reused=reused)))
                    return
            if args.command == 'prepare-friends':
                command = [str(executable(root, 'kr-launch-identity', target)),
                           str(state / 'prelogin_tls-identity')]
                if not (state / 'prelogin_tls-identity').exists():
                    subprocess.run(command, check=True, cwd=state, stdout=subprocess.DEVNULL)
                if not database.exists():
                    request = dict(actor='friends-init', reason='Local friends room', command=dict(op='init'))
                    subprocess.run([admin, str(database)], input=json.dumps(request), text=True, check=True,
                                   cwd=root, stdout=subprocess.DEVNULL)
                friends_shop_dir = None
                friends_fxdyn = None
                if friends_sandbox and args.game_dir is not None:
                    for rel_shop in (f'payload/languages/{args.shop_lang}', 'payload/common'):
                        cand_dir = args.game_dir / rel_shop
                        cand_fx = cand_dir / 'fxstock0.ini'
                        if (friends_shop_dir is None and os.path.lexists(cand_fx)
                                and not link_or_reparse(cand_fx) and cand_fx.is_file()
                                and not any(link_or_reparse(p) for p in [cand_dir, *cand_dir.parents] if str(p))):
                            friends_shop_dir = cand_dir
                        cand_fxdyn = cand_dir / 'fxdynmapinfo.ssd'
                        if (friends_fxdyn is None and os.path.lexists(cand_fxdyn)
                                and not link_or_reparse(cand_fxdyn) and cand_fxdyn.is_file()
                                and not any(link_or_reparse(p) for p in [cand_dir, *cand_dir.parents] if str(p))):
                            friends_fxdyn = cand_fxdyn
                config, out, _ = prepare(root, state, cache, scope, friends=True, opt_in_maps=opt_in_maps,
                                         full_game_maps=full_game_map_selection,
                                         economy_profile=args.economy_profile,
                                         emit_lucci_135=args.emit_lucci_135,
                                         project_own291_level=args.project_own291_level,
                                         emit_f4_profile_23=emit_f4_profile_23,
                                         allow_coop_single_team_start=allow_coop_single_team_start,
                                         web_shop_bind=args.web_shop_bind,
                                         unlock_all=args.unlock_all,
                                         f4_extended_policy=args.f4_extended_policy,
                                         f3_pve_policy=args.f3_pve_policy,
                                         f6_events_policy=args.f6_events_policy,
                                         f5_social_policy=args.f5_social_policy,
                                         f7_custom_map_policy=args.f7_custom_map_policy,
                                         friends_sandbox_profile=sandbox_profile,
                                         friends_shop_ssi1_dir=friends_shop_dir,
                                         fxdynmapinfo=friends_fxdyn, map_lang=args.shop_lang,
                                         bot_mode=args.bot_mode,
                                         initial_bots=args.initial_bots,
                                         bot_difficulty=args.bot_difficulty)
                value = json.loads(config.read_bytes())
                admission = value['diagnostic_two_lobby']['account_admission']
                tls = admission['prelogin_tls']
                payload = dict(config=str(config), out=str(out), address=tls['bind'],
                               certificate=tls['certificate']['path'], ports=value['ports'])
                # kr-player's Friends response rejects fields outside its fixed schema.
                if admission.get('web_shop') is not None and not (friends_sandbox or scope == 'full-game'):
                    payload['web_shop_url'] = f"http://{admission['web_shop']['bind']}/"
                print(json.dumps(payload, ensure_ascii=True))
                return
            if not database.is_file():
                raise ValueError('Cần init-db hoặc restore DB trước khi chạy')
            config, out, _ = prepare(root, state, cache, scope, args.f1_map,
                                     full_game_maps=full_game_map_selection,
                                     opt_in_maps=opt_in_maps,
                                     economy_profile=args.economy_profile,
                                     emit_lucci_135=args.emit_lucci_135,
                                     project_own291_level=args.project_own291_level,
                                     emit_f4_profile_23=emit_f4_profile_23,
                                     allow_coop_single_team_start=allow_coop_single_team_start,
                                     web_shop_bind=args.web_shop_bind,
                                     unlock_all=args.unlock_all,
                                     f4_extended_policy=args.f4_extended_policy,
                                     f3_pve_policy=args.f3_pve_policy,
                                     f6_events_policy=args.f6_events_policy,
                                     f5_social_policy=args.f5_social_policy,
                                     f7_custom_map_policy=args.f7_custom_map_policy,
                                     bot_mode=args.bot_mode,
                                     initial_bots=args.initial_bots,
                                     bot_difficulty=args.bot_difficulty)
            service = str(executable(root, 'kr-service', target))
            command = [service, '--config', str(config), '--out', str(out)]
            if os.name == 'nt':
                # Keep the runner lock while the child drains the same console event.
                signal.signal(signal.SIGINT, lambda *_: None)
                signal.signal(signal.SIGBREAK, lambda *_: None)
                sys.exit(subprocess.run(command, cwd=root).returncode)
            os.set_inheritable(lock_fd, True)
            os.chdir(root)
            os.execv(service, ['kr-service', *command[1:]])
    except (ValueError, OSError, KeyError, IndexError, struct.error, ET.ParseError, subprocess.SubprocessError) as error:
        parser.exit(1, f'Không thể sử dụng gói: {error}\n')


if __name__ == '__main__':
    main()
