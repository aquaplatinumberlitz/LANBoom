"""Dựng payload người chơi từ input đã pin, không sửa pack hoặc output L1 nguồn.

Recipe local khai base, pack_stages theo thứ tự nối và ba languages. Không tự
đổi offset .idx: một stage mới phải chứa nguyên byte pack stage trước ở đầu.
"""
import argparse
import re
import hashlib
import ipaddress
import io
import json
from pathlib import Path, PurePosixPath
import shutil
import stat
import struct
import subprocess
import sys
import tarfile
import zipfile

from content_census import decrypt_idx, parse_idx

ROOT = Path(__file__).resolve().parents[1]
LANGUAGES = ('vi', 'en', 'ko')
KR_PORTS = tuple(range(3808, 4000, 10))
DEFAULT_FRIENDS_DIRECTORY = ('wss://relay.damus.io', 'wss://nostr.mom',
                             'wss://nos.lol', 'wss://relay.primal.net')
DEFAULT_LAUNCHER_ART = ROOT / 'local/assets/launcher/launch.png'
BACKDROP = 'payload/launcher/backdrop.jpg'
LAUNCHER_LAYERS = {
    'background': 'payload/launcher/animated/background.jpg',
    'hair': 'payload/launcher/animated/hair.png',
    'orb': 'payload/launcher/animated/orb.png',
}
ONECLICK = 'LoginStage/OneClick_Back'
ONECLICK_PINS = {
    'vi': '0626678ddd677574c8ca5fd85db76622657d03be2a4735d52884d3b5abf1b3fa',
    'en': 'edb6c40fca829b7689b967c3e2b7de216e3a7b1dcdb6dfac70ec4bf7a61ea7bc',
}
TRIAL_EXE_PINS = {
    'vi': '73dca293b7268acd575f2784c657b437396765dbdba9441854a1af0fe9574c1e',
    'en': 'b337f4b30227e9b75aa57e871c93b84c82c53b5e6f0a805905c07d564b435691',
    'ko': '2f84bd42073dfe062d4117a45b0cbaf642a7e708b732a5e48bcb9cb8f35aeab7',
}


GOLEM_100_PINS = {
    'vi': 'a94eb884108577b3f8e01319bc427fa93b8f23d2cdbfd72b70e3c75da4f88cb3',
    'en': '33dbcb39dea0c427ff709056d04287e3e75939346a8753f68904a3d20d2a39b1',
    'ko': '4b8288365e83db982cfde22ca94e6daa85e533581053671c104501eb44814015',
}


GOLEM_INTERVAL_OFFSET = 0xA2D333


def stage_golem_interval(path, language):
    """Only the staged v13 copy, before manifest and launcher pins are computed."""
    if digest(path) != TRIAL_EXE_PINS[language]:
        raise ValueError(f'CA.exe đầu vào 200 ms sai: {language}')
    with path.open('r+b') as stream:
        stream.seek(GOLEM_INTERVAL_OFFSET)
        if stream.read(4) != struct.pack('<I', 200):
            raise ValueError('Sai chu kỳ Golem nguồn')
        stream.seek(GOLEM_INTERVAL_OFFSET)
        stream.write(bytes([100]))
    if digest(path) != GOLEM_100_PINS[language]:
        raise ValueError(f'CA.exe đầu ra 100 ms sai: {language}')


def verify_client_set(languages):
    exe_pins = {}
    for language in LANGUAGES:
        files = languages.get(language, {}).get('files', [])
        clients = [row['payload'] for row in files if row['path'].casefold() == 'ca.exe']
        if len(clients) != 1:
            raise ValueError(f'Gói thiếu CA.exe 949x đã pin: {language}')
        exe_pins[language] = clients[0]['sha256']
    if exe_pins not in (TRIAL_EXE_PINS, GOLEM_100_PINS):
        raise ValueError('Gói cần đủ ba CA.exe 949x đã pin cùng chu kỳ Golem')


def common_checkout():
    result = subprocess.run(['git', 'rev-parse', '--path-format=absolute', '--git-common-dir'],
                            cwd=ROOT, check=True, capture_output=True, text=True)
    return Path(result.stdout.strip()).parent


def local_asset(name):
    primary = ROOT / name
    return primary if primary.is_file() else common_checkout() / name

LOCAL_EXTENSIONS = {'.ini', '.ssd', '.fft', '.bik'}
GUIDE_IMAGES = {
    'o1-create-room.png': dict(path='local/assets/guide/o1-create-room.png', bytes=225709,
                               sha256='1f0fadaf574286e27209a26173f66bce3cdca9e5d236c034826a478a8e2fcc5d'),
    'o1-join-code.png': dict(path='local/assets/guide/o1-join-code.png', bytes=163457,
                             sha256='7807840cfa64adf2b6238ee36bf05127447eb0fdb9023ff18e8bcb90e44a7d11'),
    'o1-join-lan.png': dict(path='local/assets/guide/o1-join-lan.png', bytes=160845,
                            sha256='ca4ee7d9ab98fc1764d78b9b3dccb06bb2d0f593ee4f109c1e5a47096be28d94'),
}


def digest(path):
    with Path(path).open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def _manifest_rows(manifest):
    """Return every payload file row from the player manifest."""
    rows = []
    for pack in manifest.get('packs', []):
        rows.extend(pack.get('parts', []))
    rows.extend(row['payload'] for row in manifest.get('common', []))
    for language in manifest.get('languages', {}).values():
        rows.extend(row['payload'] for row in language.get('files', []))
    rows.extend(manifest.get('guides', {}).values())
    rows.extend(manifest.get('guide_images', {}).values())
    if manifest.get('launcher_art'):
        rows.append(manifest['launcher_art'])
    for row in (manifest.get('launcher_layers') or {}).values():
        rows.append(row)
    return rows


def _check_row(root, row, label):
    if not isinstance(row, dict) or set(('path', 'bytes', 'sha256')) - row.keys():
        raise ValueError(f'{label} thiếu pin file')
    path = root / relative(row['path'])
    if not path.is_file() or path.is_symlink():
        raise ValueError(f'{label} thiếu file')
    if path.stat().st_size != row['bytes'] or digest(path) != row['sha256']:
        raise ValueError(f'{label} không khớp hash')
    return path


def _check_language_images(languages):
    for language, entry in languages.items():
        images = entry.get('images')
        if not isinstance(images, str) or not images.strip():
            raise ValueError(f'Ngôn ngữ {language} cần images là chuỗi không rỗng')


def preflight(package, require_release_assets=False):
    """Verify the exact immutable O1 install directory without network access."""
    root = Path(package).resolve(strict=True)
    if not root.is_dir():
        raise ValueError('Thư mục gói không hợp lệ')
    entries = {p.name for p in root.iterdir()}
    branded = 'data' in entries and bool(entries & {'LANBoom.exe', 'LANBoom'})
    linux = branded and 'LANBoom' in entries
    executable = 'LANBoom' if linux else 'LANBoom.exe' if branded else 'kr-player.exe'
    bundle = root / 'data' if branded else root
    launcher_path = bundle / 'launcher.json'
    manifest_path = bundle / 'manifest.json'
    manifest_name = manifest_path.relative_to(root).as_posix()
    config_name = launcher_path.relative_to(root).as_posix()
    if require_release_assets and not (bundle / BACKDROP).is_file():
        raise ValueError(f'Thiếu ảnh nền phát hành: {BACKDROP}')
    if branded and entries != {executable, 'data'}:
        raise ValueError('Gói LANBoom chỉ cho phép launcher và thư mục data ở ngoài')
    paths = list(root.rglob('*'))
    if any(path.is_symlink() for path in paths):
        raise ValueError('Gói không cho phép symlink')
    if not launcher_path.is_file() or not manifest_path.is_file():
        raise ValueError('Thiếu launcher.json hoặc manifest.json')
    launcher = json.loads(launcher_path.read_text(encoding='utf-8'))
    manifest = json.loads(manifest_path.read_text(encoding='utf-8'))
    if manifest.get('schema') != 'kre-player-package-v1':
        raise ValueError('Schema manifest người chơi không hợp lệ')
    if launcher.get('manifest_sha256') != digest(manifest_path):
        raise ValueError('launcher.json không khớp hash manifest.json')

    if require_release_assets:
        if not branded or (manifest.get('launcher_art') or {}).get('path') != BACKDROP:
            raise ValueError('Gói phát hành thiếu pin ảnh nền hoặc sai layout LANBoom')
        for name, pin in GUIDE_IMAGES.items():
            row = manifest.get('guide_images', {}).get(name, {})
            if (row.get('path'), row.get('bytes'), row.get('sha256')) != (
                    f'player/{name}', pin['bytes'], pin['sha256']):
                raise ValueError(f'Gói phát hành thiếu ảnh hướng dẫn đã pin: {name}')
        verify_client_set(manifest.get('languages', {}))
        desktop = next((pack for pack in manifest.get('packs', [])
                        if pack['path'] == 'FxDesktop.idd'), {})
        if not any(part['path'] == 'payload/oneclick/FxDesktop.idd.tail'
                   for part in desktop.get('parts', [])):
            raise ValueError('Gói phát hành thiếu ảnh OneClick_Back đã ghép')
    _check_language_images(manifest.get('languages', {}))
    rows = _manifest_rows(manifest)
    expected = {}
    for row in rows:
        path = (bundle.relative_to(root) / relative(row['path']))
        if path.as_posix() in expected:
            raise ValueError('Manifest lặp đường dẫn')
        _check_row(bundle, row, f'Manifest {path}')
        expected[path.as_posix()] = dict(bytes=row['bytes'], sha256=row['sha256'])

    # launcher.json pins every immutable staged file except itself.
    pins = launcher.get('file_hashes')
    if not isinstance(pins, dict) or manifest_name not in pins:
        raise ValueError('launcher.json thiếu file_hashes')
    for name, row in pins.items():
        path = relative(name)
        if path.as_posix() == config_name:
            raise ValueError('launcher.json không được tự pin')
        if not isinstance(row, dict) or set(row) != {'bytes', 'sha256'}:
            raise ValueError(f'launcher.json thiếu pin file: {name}')
        _check_row(root, dict(path=name, **row), f'launcher.json {name}')
        pin = dict(bytes=row['bytes'], sha256=row['sha256'])
        if path.as_posix() in expected and expected[path.as_posix()] != pin:
            raise ValueError(f'launcher.json pin khác manifest: {path}')
        expected[path.as_posix()] = pin
    actual = {
        path.relative_to(root).as_posix()
        for path in paths if path.is_file() and path != launcher_path
    }
    if any(not path.is_file() and not path.is_dir() for path in paths):
        raise ValueError('Gói chỉ cho phép file thường và thư mục')
    if actual != set(expected):
        extra = sorted(actual - set(expected))
        missing = sorted(set(expected) - actual)
        raise ValueError(f'File gói ngoài/thiếu pin: extra={extra[:3]} missing={missing[:3]}')
    if branded and actual != set(pins):
        raise ValueError('launcher.json phải pin mọi file trong gói LANBoom')
    if expected[manifest_name]['sha256'] != digest(manifest_path):
        raise ValueError('file_hashes không khớp manifest.json')

    if launcher.get('ports') != list(KR_PORTS):
        raise ValueError('Recipe cổng KR phải đầy đủ 3808–3998 bước 10')
    if not (root / executable).is_file():
        raise ValueError(f'Thiếu launcher {executable}')
    companion = launcher.get('companion')
    if not isinstance(companion, str) or not (bundle / relative(companion)).is_file():
        raise ValueError('Thiếu companion trong gói')
    suffix = '' if linux else '.exe'
    if branded:
        if companion != f'bin/kr-prelogin{suffix}':
            raise ValueError('Đường dẫn companion không khớp gói LANBoom')
        check_exe = linux_exe if linux else windows_exe
        check_exe(root / executable)
        check_exe(bundle / companion)
        if linux:
            _check_linux_mode(root / executable)
            _check_linux_mode(bundle / companion)
    if 'wine' in launcher:
        wine = bundle / relative(launcher['wine'])
        if not wine.is_file() or not wine.is_relative_to(bundle / 'wine'):
            raise ValueError('Thiếu runtime Wine trong gói')
        if linux:
            runtime = bundle / 'wine'
            entry = wine.relative_to(runtime).as_posix()
            for path in runtime.rglob('*'):
                if path.is_file() and wine_file_mode(path.relative_to(runtime), path, entry=entry) == 0o755:
                    _check_linux_mode(path)
    if 'friends' in launcher:
        _preflight_friends(bundle, launcher['friends'], suffix, branded)
    elif not branded:
        raise ValueError('Thiếu server/exporter O1')
    for path in paths:
        if path.is_file() and path.name.casefold() == 'calog.log' and path.stat().st_size:
            raise ValueError('CALog phải rỗng trước khi cài')
    return dict(package=str(root), manifest_sha256=digest(manifest_path), files=len(actual), ports=len(KR_PORTS))


def _preflight_friends(bundle, friends, suffix, branded):
    if not isinstance(friends, dict):
        raise ValueError('Thiếu server/exporter O1')
    server_root = bundle / relative(friends.get('package', ''))
    service_manifest = server_root / 'manifest.json'
    if not service_manifest.is_file() or digest(service_manifest) != friends.get('manifest_sha256'):
        raise ValueError('Manifest server không khớp launcher.json')
    service = server_root / 'bin' / f'kr-service{suffix}'
    if not service.is_file():
        raise ValueError(f'Thiếu server/{service.name}')
    if not (server_root / 'kr_pack_export.py').is_file():
        raise ValueError('Thiếu exporter/kr_pack_export.py')
    python = friends.get('python')
    if not isinstance(python, str) or not (bundle / relative(python)).is_file():
        raise ValueError('Thiếu Python companion runtime')
    if branded:
        (windows_exe if suffix else linux_exe)(service)
        from rust_package_runtime import PREBUILT_SCOPES, verify
        manifest = verify(server_root, friends['manifest_sha256'], check_modes=not suffix)
        target = 'x86_64-pc-windows-gnu' if suffix else 'x86_64-unknown-linux-gnu'
        if manifest.get('target') != target or manifest.get('pack_scope') not in PREBUILT_SCOPES:
            raise ValueError('Gói server O1 không khớp nền tảng hoặc phạm vi pack')
        if not suffix:
            _check_linux_mode(bundle / python)
            for row in manifest['files']:
                if row['path'].startswith('bin/'):
                    _check_linux_mode(server_root / row['path'])


def relative(value):
    if not isinstance(value, str):
        raise ValueError('Đường dẫn payload không hợp lệ')
    path = PurePosixPath(value)
    if (not value or path.is_absolute() or '\\' in value or ':' in value
            or any(part in {'', '.', '..'} for part in value.split('/'))):
        raise ValueError('Đường dẫn payload không hợp lệ')
    return path


def pin(source):
    source = Path(source['path']).resolve(strict=True)
    if not source.is_file():
        raise ValueError('Input phải là file thường')
    return source


def checked_pin(row):
    path = pin(row)
    if path.stat().st_size != row['bytes'] or digest(path) != row['sha256']:
        raise ValueError('Input không khớp pin')
    return path


def prefix_equal(prefix, candidate):
    with prefix.open('rb') as left, candidate.open('rb') as right:
        while block := left.read(1024 * 1024):
            if right.read(len(block)) != block:
                raise ValueError('Pack stage mới không giữ nguyên prefix trước; không được tái dùng idx')


def stage_launcher_art(source, out):
    # Pillow is needed only when a source image is present.
    from PIL import Image, ImageOps

    destination = 'payload/launcher/backdrop.jpg'
    target = out / destination
    target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with Image.open(source) as original:
        art = ImageOps.exif_transpose(original).convert('RGB')
        art.thumbnail((1920, 1080), Image.Resampling.LANCZOS)
        with target.open('xb') as stream:
            art.save(stream, 'JPEG', quality=92, subsampling=0, optimize=True)
    return dict(path=destination, bytes=target.stat().st_size, sha256=digest(target))


def stage_launcher_layers(source_root, out):
    """Stage the optional transparent launcher animation layers."""
    source_root = Path(source_root)
    rows = {}
    for name, destination in LAUNCHER_LAYERS.items():
        source = source_root / name
        suffix = '.jpg' if name == 'background' else '.png'
        source = source.with_suffix(suffix)
        if not source.is_file():
            return None
        target = out / destination
        target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        with source.open('rb') as src, target.open('xb') as dst:
            shutil.copyfileobj(src, dst, length=1024 * 1024)
        rows[name] = dict(path=destination, bytes=target.stat().st_size, sha256=digest(target))
    return rows


def validate_guide_images():
    for name, pin in GUIDE_IMAGES.items():
        path = local_asset(pin['path'])
        if not path.is_file() or (path.stat().st_size, digest(path)) != (pin['bytes'], pin['sha256']):
            raise ValueError(f'Thiếu ảnh hướng dẫn phát hành đã pin: {name}')


def oneclick_codec(codec_dir):
    # Same reviewed codec as the L1 asset build. Read the sibling checkout,
    # or allow the release builder to point at its own copy explicitly.
    path = Path(codec_dir) if codec_dir else common_checkout().parent / 'boom-re-l10n/tools'
    if not (path / 'i16.py').is_file() or not (path / 'idf.py').is_file():
        raise ValueError('Cần codec i16.py và idf.py từ boom-re-l10n (dùng --codec-dir)')
    sys.path.insert(0, str(path))
    try:
        import i16
        import idf
        import boomproto  # Load the dependency before restoring sys.path.
        assert boomproto.crc32
        return i16, idf
    finally:
        sys.path.pop(0)


def patch_oneclick(codec, idd, tail, index, destination, png):
    from PIL import Image
    from l10n_949x import encrypt_idx

    i16, idf = codec
    cipher = index.read_bytes()
    idx_key, = struct.unpack_from('<I', cipher)
    plain = bytearray(decrypt_idx(cipher))
    version, entries, end = idf.parse_idx(plain)
    if version is None or end != len(plain):
        raise ValueError('Index FxDesktop không đúng định dạng')
    matches = []
    position = 12
    for name, offset, size, key, crc in entries:
        length, = struct.unpack_from('<I', plain, position)
        position += 4 + length
        if name == ONECLICK:
            matches.append((position, offset, size, key, crc))
        position += 16
    if len(matches) != 1:
        raise ValueError('Index thiếu hoặc lặp OneClick_Back')
    position, offset, size, key, crc = matches[0]
    with idd.open('rb') as stream:
        stream.seek(offset)
        original = idf.unpack_entry(ONECLICK, stream.read(size), key, crc)
    with Image.open(png) as img:
        approved = img.convert('RGBA')
    def rendered(blob):
        (_, data), = i16.to_pngs(blob)
        with Image.open(io.BytesIO(data)) as img:
            return img.convert('RGBA')
    prior = rendered(original)
    if prior.size != (129, 111) or approved.size != prior.size:
        raise ValueError('Kích thước OneClick_Back không khớp')
    if prior.getchannel('A').tobytes() != approved.getchannel('A').tobytes():
        raise ValueError('Alpha OneClick_Back không khớp ảnh gốc')
    # Approval pins the artwork and bounds above the hotspots at y=54.
    # Encoding must also preserve the original frame table and alpha mask.
    encoded = i16.encode(original, [approved.tobytes()])
    decoded = rendered(encoded)
    if (i16.parse(encoded)['frames'] != i16.parse(original)['frames']
            or decoded.size != approved.size
            or decoded.getchannel('A').tobytes() != approved.getchannel('A').tobytes()):
        raise ValueError('OneClick_Back không giữ nguyên frame, khung ảnh hoặc alpha')
    intend, actual = approved.tobytes(), decoded.tobytes()
    if any(intend[i:i+3] != actual[i:i+3] for i in range(0, len(intend), 4) if intend[i+3]):
        raise ValueError('Màu OneClick_Back khác ảnh đã duyệt sau kiểm khứ hồi')
    if key and crc not in (0, 1):
        crc = idf._crc32(key, encoded)
    raw = idf.encrypt_entry(encoded, key) if key else encoded
    if idf.unpack_entry(ONECLICK, raw, key, crc) != encoded:
        raise ValueError('Kiểm khứ hồi dữ liệu OneClick_Back thất bại')
    offset = idd.stat().st_size + tail.stat().st_size
    with tail.open('ab') as stream:
        stream.write(raw)
    struct.pack_into('<IIII', plain, position, offset, len(raw), key, crc)
    destination.write_bytes(encrypt_idx(plain, idx_key))


def build(recipe, out, launcher_art=DEFAULT_LAUNCHER_ART, require_release_assets=False,
          oneclick_assets=None, codec_dir=None):
    interval = recipe.get('golem_interval_ms', 200)
    if type(interval) is not int or interval not in (100, 200):
        raise ValueError('golem_interval_ms phải là 100 hoặc 200')
    if set(recipe['languages']) != set(LANGUAGES):
        raise ValueError('Gói phải khai đủ vi/en/ko đã vá')
    _check_language_images(recipe['languages'])
    default_art_requested = launcher_art == DEFAULT_LAUNCHER_ART
    if default_art_requested:
        launcher_art = local_asset('local/assets/launcher/launch.png')
    if require_release_assets and (launcher_art is None or not launcher_art.is_file()):
        raise ValueError(f'Thiếu ảnh nền phát hành để dựng {BACKDROP}')
    if require_release_assets:
        validate_guide_images()
        oneclick_assets = oneclick_assets or local_asset(
            'local/assets/oneclick-l10n/APPROVED.md').parent
        for language in LANGUAGES:
            if recipe['languages'][language]['executable']['sha256'] != TRIAL_EXE_PINS[language]:
                raise ValueError(f'CA.exe chưa khớp bản 949x đã pin: {language}')
    codec = oneclick_codec(codec_dir) if oneclick_assets else None
    base = Path(recipe['base']).resolve(strict=True)
    files = {p.relative_to(base).as_posix(): p for p in base.rglob('*') if p.is_file()}
    if len({name.casefold() for name in files}) != len(files):
        raise ValueError('Input có tên trùng trên Windows')
    out = Path(out)
    out.mkdir(mode=0o700, parents=False, exist_ok=False)
    payload = {}

    def save(source, destination, offset=0, *, client_language=None):
        relative(destination)
        source = Path(source)
        target = out / destination
        target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        with source.open('rb') as src, target.open('xb') as dst:
            src.seek(offset)
            shutil.copyfileobj(src, dst, length=1024 * 1024)
        if interval == 100 and client_language is not None:
            stage_golem_interval(target, client_language)
        row = dict(path=destination, bytes=target.stat().st_size, sha256=digest(target))
        payload[destination] = row
        return row

    art = (stage_launcher_art(launcher_art, out)
           if launcher_art is not None and launcher_art.is_file() else None)
    if art is not None:
        payload[art['path']] = art
    animation_layers = (
        stage_launcher_layers(local_asset('assets/launcher/animated'), out)
        if default_art_requested else None
    )
    if animation_layers:
        payload.update(animation_layers)

    packs, pack_sources = [], {}
    originals = {name: p for name, p in files.items() if p.suffix.lower() == '.idd'}
    if not originals:
        raise ValueError('Không tìm thấy pack gốc')
    stages = recipe.get('pack_stages', [])
    if [stage['language'] for stage in stages] not in [[], ['vi'], ['vi', 'en']]:
        raise ValueError('Thứ tự pack phải là KR → vi → en')
    stage_roots = {stage['language']: Path(stage['root']).resolve(strict=True) for stage in stages}
    for name, original in sorted(originals.items()):
        current = original
        parts = [save(original, 'payload/base/' + name)]
        for stage in stages:
            candidate = stage_roots[stage['language']] / name
            if not candidate.exists():
                continue
            prefix_equal(current, candidate)
            if candidate.stat().st_size > current.stat().st_size:
                parts.append(save(candidate, 'payload/tails/' + stage['language'] + '/' + name + '.tail',
                                  current.stat().st_size))
            current = candidate
        pack_sources[name] = current
        packs.append(dict(path=name, parts=parts, bytes=current.stat().st_size, sha256=digest(current)))

    common, localized = [], {}
    for name, source in sorted(files.items()):
        relative(name)
        if source.suffix.lower() in {'.idd', '.idx'} or name.casefold() == 'ca.exe':
            continue
        if source.suffix.lower() in LOCAL_EXTENSIONS:
            localized[name] = source
        else:
            common.append(dict(path=name, payload=save(source, 'payload/common/' + name)))
    languages = {}
    localized_pack = None
    if codec:
        localized_pack = next((pack for pack in packs if pack['path'] == 'FxDesktop.idd'), None)
        if localized_pack is None:
            raise ValueError('Thiếu FxDesktop.idd để ghép OneClick_Back')
        desktop = pack_sources[localized_pack['path']]
        desktop_tail = out / 'payload/oneclick/FxDesktop.idd.tail'
        desktop_tail.parent.mkdir(parents=True)
        desktop_tail.touch(exist_ok=False)
    for language in LANGUAGES:
        entry = recipe['languages'][language]
        if entry.get('encoding') != '949x':
            raise ValueError('Mọi client, kể cả ko, phải là bản vá 949x')
        executable = checked_pin(entry['executable'])
        overrides = dict(localized)
        for root_name in ['data', 'fonts']:
            asset_root = Path(entry[root_name]).resolve(strict=True)
            for source in asset_root.rglob('*'):
                if source.is_file() and source.suffix.lower() in LOCAL_EXTENSIONS:
                    overrides[source.relative_to(asset_root).as_posix()] = source
        overrides['nm.bik'] = checked_pin(entry['video'])
        overrides['CA.exe'] = executable
        index_stage = entry['index_stage']
        if index_stage != 'base' and index_stage not in stage_roots:
            raise ValueError('Index stage chưa có pack')
        for pack in packs:
            name = str(PurePosixPath(pack['path']).with_suffix('.idx'))
            source = base / name
            # A stage may replace only some packs; inherit earlier indices.
            if index_stage != 'base':
                for stage in stages:
                    candidate = stage_roots[stage['language']] / name
                    if candidate.exists():
                        source = candidate
                    if stage['language'] == index_stage:
                        break
            for _, offset, size, _ in parse_idx(decrypt_idx(source.read_bytes())):
                if offset + size > pack['bytes']:
                    raise ValueError('Idx trỏ ra ngoài pack chung')
            if codec and language in ONECLICK_PINS and pack is localized_pack:
                png = Path(oneclick_assets) / f'OneClick_Back_{language}.png'
                if digest(png) != ONECLICK_PINS[language]:
                    raise ValueError(f'OneClick_Back không khớp ảnh đã duyệt: {language}')
                patched = out / 'payload/oneclick' / f'FxDesktop.{language}.idx'
                patch_oneclick(codec, desktop, desktop_tail, source, patched, png)
                source = patched
            overrides[name] = source
        rows = []
        for name, source in sorted(overrides.items()):
            relative(name)
            payload_row = save(source, 'payload/languages/' + language + '/' + name,
                               client_language=language if name == 'CA.exe' else None)
            rows.append(dict(path=name, payload=payload_row))
        languages[language] = dict(encoding='949x', images=entry['images'], files=rows)
        if codec and language in ONECLICK_PINS:
            (out / 'payload/oneclick' / f'FxDesktop.{language}.idx').unlink()
    if localized_pack is not None:
        tail = dict(path=desktop_tail.relative_to(out).as_posix(),
                    bytes=desktop_tail.stat().st_size, sha256=digest(desktop_tail))
        localized_pack['parts'].append(tail)
        payload[tail['path']] = tail
        localized_pack['bytes'] += tail['bytes']
        with desktop.open('rb') as stream:
            combined = hashlib.file_digest(stream, 'sha256')
        combined.update(desktop_tail.read_bytes())
        localized_pack['sha256'] = combined.hexdigest()
    guides = {
        f'player/guide.{language}.md': save(ROOT / f'docs/player/guide.{language}.md',
                                           f'player/guide.{language}.md')
        for language in LANGUAGES
    }
    guide_images = {}
    for name, expected in GUIDE_IMAGES.items():
        source = local_asset(expected['path'])
        if not source.is_file():
            continue
        if source.stat().st_size != expected['bytes'] or digest(source) != expected['sha256']:
            if require_release_assets:
                raise ValueError(f'Ảnh hướng dẫn không khớp pin: {name}')
            continue
        guide_images[name] = save(source, f'player/{name}')
    screenshot = ROOT / 'docs/player/o1-launcher.jpg'
    screenshot_pin = save(screenshot, 'player/o1-launcher.jpg') if screenshot.is_file() else None
    guide_image = 'player/images/boomserver-s1.png'
    guide_assets = {guide_image: save(ROOT / 'docs' / guide_image, guide_image)} if (ROOT / 'docs' / guide_image).is_file() else {}
    manifest = dict(schema='kre-player-package-v1', packs=packs, common=common, languages=languages,
                    limits='Payload được dựng và kiểm hash; chưa chứng nhận cài sạch, client song song hoặc native Internet.')
    if guide_images:
        manifest['guide_images'] = guide_images
    if art is not None:
        manifest['launcher_art'] = art
    if animation_layers:
        manifest['launcher_layers'] = animation_layers
    path = out / 'manifest.json'
    path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n')
    return dict(manifest_sha256=digest(path), payload_bytes=sum(row['bytes'] for row in payload.values()),
                languages=list(languages), packs=len(packs), guides=guides, guide_images=guide_images,
                guide_screenshot=screenshot_pin, guide_assets=guide_assets)


def _validate_web_shop_url(value):
    """Validate optional F4-d HTTP IPv4 origin matching kr-player Config::web_shop_url."""
    if not isinstance(value, str) or value.strip() != value or not 0 < len(value) <= 64:
        raise ValueError('URL cửa hàng web không hợp lệ')
    if any(ord(ch) < 32 or ord(ch) == 127 for ch in value) or not value.startswith('http://'):
        raise ValueError('URL cửa hàng web không hợp lệ')
    rest = value[7:]
    if any(ch in rest for ch in ('@', '?', '#')):
        raise ValueError('URL cửa hàng web không hợp lệ')
    if '/' in rest:
        authority, tail = rest.split('/', 1)
        if tail:
            raise ValueError('URL cửa hàng web không hợp lệ')
    else:
        authority = rest
    try:
        host, port_text = authority.rsplit(':', 1)
        if not port_text.isdigit():
            raise ValueError('URL cửa hàng web không hợp lệ')
        ip = ipaddress.IPv4Address(host)
        port = int(port_text)
    except ValueError as err:
        raise ValueError('URL cửa hàng web không hợp lệ') from err
    if ip.is_unspecified or ip.is_multicast or int(ip) == 0xffffffff or not 1 <= port <= 65535:
        raise ValueError('URL cửa hàng web không hợp lệ')
    return value


def _friends_sandbox(server, player, player_sha256, manifest):
    """Tạo hồ sơ F4 từ pack gốc đã pin, rồi cập nhật hash gói server nhúng."""
    from kr_f4_catalog_export import F4_PACK_SHA256, STANDARD, build_export, load_json
    from kr_pack_export import Pack, encode, verified_packs
    from rust_package_runtime import FRIENDS_SANDBOX_PROFILE, friends_pack, verify

    paths = friends_pack(player, player_sha256, F4_PACK_SHA256)
    with verified_packs(player, F4_PACK_SHA256, paths) as files:
        packs = {name[:-4]: Pack(stream, files[name[:-4] + '.idd'])
                 for name, stream in files.items() if name.endswith('.idx')}
        profile = build_export(packs, load_json(STANDARD), {}, unlock_all=True)

    rows = {row['path']: row for row in manifest['files']}
    profile_path = server / FRIENDS_SANDBOX_PROFILE
    with profile_path.open('xb') as file:
        file.write(encode(profile))
    profile_path.chmod(0o400)
    runner = server / 'kr-package.py'
    rows[runner.name].update(bytes=runner.stat().st_size, sha256=digest(runner))
    rows[profile_path.name] = dict(path=profile_path.name, bytes=profile_path.stat().st_size,
                                  sha256=digest(profile_path), mode=0o400)
    manifest.update(friends_unlock_all=True, files=[rows[name] for name in sorted(rows)])
    path = server / 'manifest.json'
    path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    pin = digest(path)
    if manifest.get('self_host') is True:
        (server / 'manifest.sha256').write_text(pin + '\n', encoding='ascii')
    verify(server, pin, check_modes=False)
    return pin


def windows_exe(path):
    with Path(path).open('rb') as f:
        header = f.read(64)
        if len(header) != 64 or header[:2] != b'MZ':
            raise ValueError('Binary không phải PE x86-64')
        offset, = struct.unpack_from('<I', header, 60)
        f.seek(offset)
        if f.read(6) != b'PE\0\0\x64\x86':
            raise ValueError('Binary không phải PE x86-64')


def windows_gui_exe(path):
    """Verify PE64 x86-64 Windows GUI subsystem and ensure per-user asInvoker manifest."""
    path = Path(path)
    windows_exe(path)
    data = path.read_bytes()
    offset, = struct.unpack_from('<I', data, 60)
    opt = offset + 24
    if len(data) < opt + 70:
        raise ValueError('Trình cài thiếu header OptionalHeader PE64')
    magic, = struct.unpack_from('<H', data, opt)
    subsystem, = struct.unpack_from('<H', data, opt + 68)
    if magic != 0x020b or subsystem != 2:
        raise ValueError('LANBoom-Setup.exe phải là PE64 WINDOWS_GUI (không cửa sổ cmd)')
    manifest_tag = b'<requestedExecutionLevel'
    if manifest_tag in data:
        if any(bad in data for bad in (b'requireAdministrator', b'highestAvailable')):
            raise ValueError('LANBoom-Setup.exe không được đòi quyền Admin/UAC')
        if b'asInvoker' not in data:
            raise ValueError('LANBoom-Setup.exe phải dùng mức quyền asInvoker')
    elif b'runas' in data.lower() or b'hklm' in data.lower():
        raise ValueError('Trình cài không được nâng quyền hoặc ghi HKLM')


def linux_exe(path):
    path = Path(path)
    with path.open('rb') as f:
        header = f.read(20)
    if (len(header) != 20 or header[:7] != b'\x7fELF\x02\x01\x01'
            or struct.unpack_from('<H', header, 18)[0] != 0x3e):
        raise ValueError('Binary không phải ELF64 x86-64')
    if path.stat().st_size > 20:
        data = path.read_bytes()
        too_new = sorted({int(m) for m in re.findall(rb'GLIBC_2\.(\d+)\x00', data) if int(m) >= 40})
        if too_new:
            raise ValueError(
                f'Binary Linux liên kết GLIBC quá mới (2.{too_new[-1]} > 2.39): {path.name}'
            )


def _check_linux_mode(path):
    if stat.S_IMODE(path.stat().st_mode) != 0o755:
        raise ValueError(f'File thực thi Linux phải có quyền 0755: {path.name}')


def _script_or_elf(path):
    with path.open('rb') as f:
        magic = f.read(4)
    return magic.startswith(b'#!') or magic == b'\x7fELF'


def wine_file_mode(name, source, *, entry):
    runtime_code = name.parts[0] in {'bin', 'lib'} and (
        re.search(r'\.so(?:\.[\d.]+)?$', name.name) or _script_or_elf(source)
    )
    return 0o755 if name.as_posix() == entry or runtime_code else 0o644


def _stage_file(source, destination, mode=None):
    destination.parent.mkdir(exist_ok=True, parents=True)
    with source.open('rb') as src, destination.open('xb') as dst:
        shutil.copyfileobj(src, dst)
    if mode is not None:
        destination.chmod(mode)


def _stage_wine(spec, output):
    if not isinstance(spec, dict) or set(spec) != {'entry', 'files'} or not isinstance(spec['files'], dict):
        raise ValueError('Recipe Wine yêu cầu entry và files đã pin')
    entry = relative(spec['entry']).as_posix()
    sources = {relative(name): checked_pin(row) for name, row in spec['files'].items()}
    if PurePosixPath(entry) not in sources or not _script_or_elf(sources[PurePosixPath(entry)]):
        raise ValueError('Entry Wine phải là file thực thi đã pin')
    for name, source in sources.items():
        _stage_file(source, output / 'wine' / name, wine_file_mode(name, source, entry=entry))
    return f'wine/{entry}'


def _stage_friends(spec, output, player_sha256, ports, *, linux, unlock_all):
    from kr_pack_export import PACK_SHA256
    from rust_package_runtime import PREBUILT_SCOPES, friends_pack, verify

    required = {'package', 'manifest_sha256'}
    if not linux:
        required.add('python_files')
    if not isinstance(spec, dict) or not required <= spec.keys() <= required | {'python_files'}:
        raise ValueError('Recipe O1 yêu cầu gói server và pin runtime Python nếu kèm theo')
    friends_pack(output, player_sha256, PACK_SHA256)
    package = Path(spec['package']).resolve()
    source_sha256 = spec['manifest_sha256']
    manifest = verify(package, source_sha256)
    target = 'x86_64-unknown-linux-gnu' if linux else 'x86_64-pc-windows-gnu'
    if manifest['target'] != target or manifest.get('pack_scope') not in PREBUILT_SCOPES:
        raise ValueError('Gói server O1 không khớp nền tảng hoặc phạm vi pack')
    if 'friends_unlock_all' in manifest:
        raise ValueError('Cần gói server nguồn chưa đóng sandbox O1')
    template = json.loads((package / 'config.template.json').read_bytes())
    two = template['diagnostic_two_lobby']
    expected_ports = set(KR_PORTS)
    if (set(ports) != expected_ports or set(template['ports']) != expected_ports
            or set(two['wcp_ports']) != expected_ports
            or not expected_ports <= set(two['login_candidate_ports'])
            or (two['login_port'], two['channel_port']) != (3838, 3858)):
        raise ValueError('O1 yêu cầu profile cổng đã đo với client KR 00967, không dùng profile kr-load')

    python_name = 'python3' if linux else 'python.exe'
    python_files = {}
    for name, row in spec.get('python_files', {}).items():
        if not linux and (not re.fullmatch(r'[a-zA-Z0-9_.-]+', name) or name in ('.', '..')):
            raise ValueError('Tên file Python embeddable không hợp lệ')
        python_files[relative(name)] = checked_pin(row)
    python_pin = python_files.get(PurePosixPath(python_name))
    if 'python_files' in spec or not linux:
        if python_pin is None:
            raise ValueError('Thiếu Python companion runtime đã pin')
        (linux_exe if linux else windows_exe)(python_pin)
    service_name = 'bin/kr-service' if linux else 'bin/kr-service.exe'
    (linux_exe if linux else windows_exe)(package / service_name)

    server = output / 'friends-server'
    for row in manifest['files']:
        name = row['path']
        source = (Path(__file__).with_name('rust_package_runtime.py')
                  if unlock_all and name == 'kr-package.py' else package / name)
        if linux and name.startswith('bin/'):
            row['mode'] = 0o755
        # The sandbox step may need to replace the staged manifest and runner pin.
        _stage_file(source, server / name, row['mode'] if linux else None)
    server_manifest = server / 'manifest.json'
    if linux:
        server_manifest.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    else:
        _stage_file(package / 'manifest.json', server_manifest)
    server_sha256 = digest(server_manifest)
    if manifest.get('self_host') is True:
        (server / 'manifest.sha256').write_text(server_sha256 + '\n', encoding='ascii')
    if unlock_all:
        server_sha256 = _friends_sandbox(server, output, player_sha256, manifest)

    python_dir = output / 'friends-python'
    for name, source in python_files.items():
        _stage_file(source, python_dir / name, 0o755 if linux and _script_or_elf(source) else None)
    if python_pin is None:
        python_dir.mkdir()
        wrapper = python_dir / python_name
        wrapper.write_text('#!/bin/sh\nexec python3 "$@"\n', encoding='ascii')
        wrapper.chmod(0o755)
    return dict(package='friends-server', manifest_sha256=server_sha256,
                python=f'friends-python/{python_name}')


def windows_runtime(recipe, output, manifest_sha256):
    """Stage only pinned first-party programs, public certificates and launch settings."""
    return _runtime(recipe, Path(output), manifest_sha256, linux=False)


def linux_runtime(recipe, output, manifest_sha256):
    """Stage the native Linux launcher, with optional Wine and O1 runtimes."""
    return _runtime(recipe, Path(output), manifest_sha256, linux=True)


def _runtime(recipe, output, manifest_sha256, *, linux):
    required = {'launcher', 'companion', 'ports'}
    online = {'certificate', 'prelogin_certificate', 'server', 'prelogin_server'}
    optional = {'server_name', 'release_url', 'web_shop_url', 'friends', 'friends_directory',
                'friends_unlock_all'}
    if linux:
        optional.add('wine')
    if not required <= recipe.keys() <= required | optional | online or (recipe.keys() & online not in (set(), online)):
        raise ValueError('Recipe runtime có trường thiếu hoặc không hỗ trợ')
    if not linux and not online <= recipe.keys() and 'friends' not in recipe:
        raise ValueError('Cần gói O1 hoặc cấu hình máy chủ')
    friends_unlock_all = recipe.get('friends_unlock_all', False)
    if 'friends_unlock_all' in recipe and (type(friends_unlock_all) is not bool or 'friends' not in recipe):
        raise ValueError('friends_unlock_all phải là boolean và chỉ dùng với gói O1')
    release_url = recipe.get('release_url', '')
    if not isinstance(release_url, str):
        raise ValueError('Link phát hành phải là chuỗi')
    release_url = release_url.strip()
    if release_url and (len(release_url) > 2048 or not re.fullmatch(
            r"https://drive\.google\.com/[a-zA-Z0-9\-._~/%?&=+#:@!$',;()*]+", release_url)):
        raise ValueError('Link phát hành phải là HTTPS Google Drive')
    raw_web_shop_url = recipe.get('web_shop_url')
    web_shop_url = None
    if raw_web_shop_url is not None:
        if not isinstance(raw_web_shop_url, str):
            raise ValueError('URL cửa hàng web không hợp lệ')
        if raw_web_shop_url != '':
            if not online <= recipe.keys():
                raise ValueError('web_shop_url yêu cầu cấu hình máy chủ online')
            web_shop_url = _validate_web_shop_url(raw_web_shop_url)
    server_name = recipe.get('server_name', '')
    if (not isinstance(server_name, str) or len(server_name) > 64
            or any(not ch.isprintable() for ch in server_name)):
        raise ValueError('Tên máy chủ không hợp lệ')
    if digest(output / 'manifest.json') != manifest_sha256:
        raise ValueError('Manifest game không khớp pin')
    for key in ('server', 'prelogin_server') if online <= recipe.keys() else ():
        host, port = recipe[key].rsplit(':', 1)
        ip = ipaddress.IPv4Address(host)
        if ip.is_unspecified or ip.is_multicast or int(ip) == 0xffffffff or not 1 <= int(port) <= 65535:
            raise ValueError('Endpoint launcher không hợp lệ')
    ports = recipe['ports']
    if (not isinstance(ports, list) or not 1 <= len(ports) <= 32
            or any(type(port) is not int or not 1 <= port <= 65535 for port in ports)
            or len(set(ports)) != len(ports)):
        raise ValueError('Cổng loopback không hợp lệ')

    suffix = '' if linux else '.exe'
    executable, companion = f'LANBoom{suffix}', f'bin/kr-prelogin{suffix}'
    check_exe = linux_exe if linux else windows_exe
    files = {
        executable: checked_pin(recipe['launcher']),
        companion: checked_pin(recipe['companion']),
    }
    if online <= recipe.keys():
        files.update({'account.der': checked_pin(recipe['certificate']),
                      'prelogin.der': checked_pin(recipe['prelogin_certificate'])})
    for name, source in files.items():
        if name in (executable, companion):
            check_exe(source)
        elif not 0 < source.stat().st_size <= 8192:
            raise ValueError('Chứng thư công khai vượt giới hạn')
    for name, source in files.items():
        _stage_file(source, output / name, 0o755 if linux and name in (executable, companion) else None)
    config = dict(ports=ports, companion=companion, bundle='.', manifest_sha256=manifest_sha256,
                  installation='game', state='state', udp_backend='portable')
    if 'wine' in recipe:
        config['wine'] = _stage_wine(recipe['wine'], output)
    if online <= recipe.keys():
        config.update(server=recipe['server'], prelogin_server=recipe['prelogin_server'],
                      certificate='account.der', prelogin_certificate='prelogin.der')
    if 'friends' in recipe:
        config['friends'] = _stage_friends(recipe['friends'], output, manifest_sha256, ports,
                                           linux=linux, unlock_all=friends_unlock_all)
        directory = recipe.get('friends_directory', list(DEFAULT_FRIENDS_DIRECTORY))
        if (not isinstance(directory, list) or len(directory) > 4
                or any(not isinstance(url, str) or not re.fullmatch(r'wss://[a-zA-Z0-9./:-]{1,250}', url) for url in directory)):
            raise ValueError('Danh sách relay tra cứu O1 không hợp lệ')
        config['friends_directory'] = directory
    if server_name.strip():
        config['server_name'] = server_name.strip()
    if release_url:
        config['release_url'] = release_url
    if web_shop_url is not None:
        config['web_shop_url'] = web_shop_url
    if linux:
        for asset in ('icon.svg', 'icon-256.png'):
            _stage_file(ROOT / 'assets' / 'brand' / asset, output / asset)
        (output / 'LANBoom.desktop.template').write_text(
            '[Desktop Entry]\nType=Application\nName=LANBoom\n'
            'Exec="/absolute/path/to/LANBoom" %u\nIcon=/absolute/path/to/data/icon.svg\n'
            'Terminal=false\nCategories=Game;\nMimeType=x-scheme-handler/lanboom;\n',
            encoding='utf-8')
        (output / 'HUONG-DAN-LINUX.txt').write_text(
            'Giải nén cả gói vào thư mục bạn có quyền ghi. Trong trình quản lý tệp, mở LANBoom.\n'
            'Nếu tệp chưa được phép chạy, mở Thuộc tính → Quyền và bật quyền thực thi.\n'
            'Để thêm vào menu, sao chép data/LANBoom.desktop.template vào ~/.local/share/applications/\n'
            'với tên LANBoom.desktop, rồi sửa Exec và Icon thành đường dẫn đầy đủ tới LANBoom và data/icon.svg.\n',
            encoding='utf-8')
    else:
        (output / 'MO-GAME.txt').write_text(
            'Giải nén cả gói rồi mở LANBoom.exe. Không chạy game khi đang xem file ZIP.\n'
            'Muốn tạo lối tắt Desktop, mở Cài đặt trong Launcher.\n'
            + ('Chọn Phòng riêng để mở phòng hoặc vào phòng bạn bè. Nếu Windows hỏi, '
               'chọn Cho phép để bạn bè cùng mạng LAN tìm thấy phòng.\n'
               if 'friends' in recipe else
               'Chọn Server, bấm CHƠI rồi đăng nhập trong game.\n'),
            encoding='utf-8-sig',
        )
    data = output / 'data'
    data.mkdir()
    for path in output.iterdir():
        if path.name not in ('data', executable):
            path.rename(data / path.name)
    config['file_hashes'] = {
        path.relative_to(output).as_posix(): dict(bytes=path.stat().st_size, sha256=digest(path))
        for path in sorted(output.rglob('*')) if path.is_file()
    }
    with (data / 'launcher.json').open('x') as file:
        json.dump(config, file, indent=2)
        file.write('\n')
    return {name: pin['sha256'] for name, pin in config['file_hashes'].items()
            if not name.startswith(('data/payload/', 'data/player/'))} | {
        'data/launcher.json': digest(data / 'launcher.json'),
    }


def write_archive(package, archive):
    if archive.name != 'LANBooM_client.zip' or archive.is_relative_to(package):
        raise ValueError('Gói ZIP phải tên LANBooM_client.zip và nằm ngoài thư mục staging')
    with zipfile.ZipFile(archive, 'x', zipfile.ZIP_DEFLATED, compresslevel=3) as zipped:
        for path in sorted(package.rglob('*')):
            if path.is_file():
                zipped.write(path, path.relative_to(package))


def _archive_paths(package, archive, suffix):
    package, archive = Path(package).resolve(), Path(archive).resolve()
    if not archive.name.endswith(suffix) or archive.is_relative_to(package):
        raise ValueError(f'Archive phải có đuôi {suffix} và nằm ngoài thư mục staging')
    return package, archive


def write_windows_installer(package, archive, *, setup_exe, boom_server, require_release_assets=False):
    """Đóng LANBoom-Windows-Setup.zip gồm LANBoom-Setup.exe + payload LANBoom/ + BoomServer/."""
    from rust_package_runtime import verify as verify_service

    package, archive = _archive_paths(package, archive, '.zip')
    setup_exe = Path(setup_exe).resolve(strict=True)
    boom_server = Path(boom_server).resolve(strict=True)
    if archive.is_relative_to(boom_server) or setup_exe.is_relative_to(archive.parent) and setup_exe == archive:
        raise ValueError('Đường dẫn Setup ZIP xung đột với payload đầu vào')
    windows_gui_exe(setup_exe)
    receipt = preflight(package, require_release_assets)
    if not (package / 'LANBoom.exe').is_file():
        raise ValueError('Setup yêu cầu gói LANBoom Windows')
    sidecar = boom_server / 'manifest.sha256'
    if not sidecar.is_file() or not (boom_server / 'BoomServer.exe').is_file():
        raise ValueError('Setup yêu cầu gói BoomServer Windows hợp lệ')
    server_manifest = verify_service(boom_server, sidecar.read_text(encoding='ascii').strip(), check_modes=False)
    if server_manifest.get('target') != 'x86_64-pc-windows-gnu' or server_manifest.get('self_host') is not True:
        raise ValueError('Gói BoomServer kèm Setup sai target Windows hoặc thiếu self_host')
    with zipfile.ZipFile(archive, 'x', zipfile.ZIP_DEFLATED, compresslevel=3) as zipped:
        info = zipfile.ZipInfo('LANBoom-Setup.exe')
        info.external_attr = (0o100755 & 0xffff) << 16
        zipped.writestr(info, setup_exe.read_bytes(), zipfile.ZIP_DEFLATED, compresslevel=3)
        for path in sorted(package.rglob('*')):
            zipped.write(path, Path('LANBoom') / path.relative_to(package))
        for path in sorted(boom_server.rglob('*')):
            zipped.write(path, Path('BoomServer') / path.relative_to(boom_server))
    return receipt


def write_linux_archive(package, archive, *, require_release_assets=False):
    package, archive = _archive_paths(package, archive, '.tar.gz')
    receipt = preflight(package, require_release_assets)
    if not (package / 'LANBoom').is_file():
        raise ValueError('Archive yêu cầu gói LANBoom Linux')
    with tarfile.open(archive, 'x:gz', compresslevel=3) as tar:
        for path in sorted(package.rglob('*')):
            tar.add(path, path.relative_to(package).as_posix(), recursive=False)
    return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--recipe', type=Path)
    parser.add_argument('--out', type=Path)
    parser.add_argument('--preflight', type=Path, help='Kiểm offline đúng thư mục gói trước native')
    runtime = parser.add_mutually_exclusive_group()
    runtime.add_argument('--windows-runtime', type=Path, help='Recipe launcher và companion Windows đã pin')
    runtime.add_argument('--linux-runtime', type=Path, help='Recipe launcher, companion và Wine (nếu có) đã pin')
    parser.add_argument('--launcher-art', type=Path, default=DEFAULT_LAUNCHER_ART,
                        help='Ảnh nền launcher (mặc định: local/assets/launcher/launch.png)')
    parser.add_argument('--require-release-assets', action='store_true')
    parser.add_argument('--oneclick-assets', type=Path)
    parser.add_argument('--codec-dir', type=Path)
    parser.add_argument('--zip', type=Path, help='Tạo LANBooM_client.zip nội bộ trong local/')
    parser.add_argument('--windows-setup', type=Path, help='Tạo LANBoom-Windows-Setup.zip trong local/')
    parser.add_argument('--setup-exe', type=Path, help='Đường dẫn LANBoom-Setup.exe (kr-setup.exe) cho --windows-setup')
    parser.add_argument('--boom-server', type=Path, help='Thư mục BoomServer Windows đã đóng gói cho --windows-setup')
    parser.add_argument('--tar-gz', type=Path, help='Tạo LANBoom-Linux.tar.gz trong local/')
    args = parser.parse_args()
    if args.preflight is not None:
        try:
            result = preflight(args.preflight, args.require_release_assets)
        except (ValueError, OSError, json.JSONDecodeError) as error:
            print(f'PREFLIGHT FAIL: {error}')
            raise SystemExit(1)
        print(f"PREFLIGHT PASS: {result['package']} files={result['files']} ports={result['ports']}")
        return
    if args.recipe is None or args.out is None:
        parser.error('--recipe và --out là bắt buộc khi build')
    output = args.out.resolve()
    local = (ROOT / 'local').resolve()
    if not output.is_relative_to(local):
        local = (common_checkout() / 'local').resolve()
    if output == local or not output.is_relative_to(local):
        parser.error('Gói và tài sản client phải ở local/')
    archives = []
    for flag, path, runtime_recipe, writer, name in (
        ('--zip', args.zip, args.windows_runtime, write_archive, 'zip'),
        ('--windows-setup', args.windows_setup, args.windows_runtime, write_windows_installer, 'windows_setup'),
        ('--tar-gz', args.tar_gz, args.linux_runtime, write_linux_archive, 'tar_gz'),
    ):
        if path is not None:
            archive = path.resolve()
            if not runtime_recipe or not archive.is_relative_to(local) or archive.is_relative_to(output):
                parser.error(f'{flag} yêu cầu recipe runtime tương ứng và đường dẫn trong local/ ngoài staging')
            archives.append((archive, writer, name))
    if len({archive for archive, _, _ in archives}) != len(archives):
        parser.error('Các archive phải có đường dẫn khác nhau')
    summary = build(json.loads(args.recipe.read_text()), output, args.launcher_art,
                    args.require_release_assets, args.oneclick_assets, args.codec_dir)
    for name, recipe, stage in (('windows_runtime', args.windows_runtime, windows_runtime),
                                ('linux_runtime', args.linux_runtime, linux_runtime)):
        if recipe is not None:
            summary[name] = stage(json.loads(recipe.read_text(encoding='utf-8')), output, summary['manifest_sha256'])
    if args.windows_setup is not None and (args.setup_exe is None or args.boom_server is None):
        parser.error('--windows-setup yêu cầu --setup-exe và --boom-server')
    for archive, writer, name in archives:
        if name == 'zip':
            preflight(output, args.require_release_assets)
            writer(output, archive)
        elif name == 'windows_setup':
            writer(output, archive, setup_exe=args.setup_exe, boom_server=args.boom_server,
                   require_release_assets=args.require_release_assets)
        else:
            writer(output, archive, require_release_assets=args.require_release_assets)
        summary[f'{name}_sha256'] = digest(archive)
    print(json.dumps(summary))


if __name__ == '__main__':
    main()
