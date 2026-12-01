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
import struct
import subprocess
import sys
import zipfile

from content_census import decrypt_idx, parse_idx

ROOT = Path(__file__).resolve().parents[1]
LANGUAGES = ('vi', 'en', 'ko')
KR_PORTS = tuple(range(3808, 4000, 10))
DEFAULT_LAUNCHER_ART = ROOT / 'local/assets/launcher/launch.png'
BACKDROP = 'payload/launcher/backdrop.jpg'
ONECLICK = 'LoginStage/OneClick_Back'
ONECLICK_PINS = {
    'vi': '0626678ddd677574c8ca5fd85db76622657d03be2a4735d52884d3b5abf1b3fa',
    'en': 'edb6c40fca829b7689b967c3e2b7de216e3a7b1dcdb6dfac70ec4bf7a61ea7bc',
}
TRIAL_EXE_PINS = {
    'vi': '11e2ab05eff120585b61fb445e9bbcd31c5aeac4e35347e7a112b500826e00ed',
    'en': '2465eca52e54f51b862eb66c04aa90ab2f647500f979f540f2c6ec9b1d2ae84f',
    'ko': 'f73a9657827b2750f4b2d343df6db6a86885866088af65ccba163949fa52ebd2',
}


def common_checkout():
    result = subprocess.run(['git', 'rev-parse', '--path-format=absolute', '--git-common-dir'],
                            cwd=ROOT, check=True, capture_output=True, text=True)
    return Path(result.stdout.strip()).parent


def local_asset(name):
    primary = ROOT / name
    return primary if primary.is_file() else common_checkout() / name

LOCAL_EXTENSIONS = {'.ini', '.ssd', '.fft', '.bik'}
GUIDE_IMAGES = {
    'o1-create-room.png': dict(path='local/assets/guide/o1-create-room.png', bytes=663107,
                               sha256='2b3fd18f84c2cfb0fe9558d1c7622aa6a9f48dd3f3558ae93d2eda50d2b02107'),
    'o1-join-code.png': dict(path='local/assets/guide/o1-join-code.png', bytes=665161,
                             sha256='37b3b8230c349d637a1ac439788f593adb23560d2d9162a6925d19935d82ec40'),
    'o1-join-lan.png': dict(path='local/assets/guide/o1-join-lan.png', bytes=662275,
                            sha256='a501e611dcdb898f54c31f73e04ff362d20806eacff4fae6d71e0a999df81b4a'),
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


def preflight(package, require_release_assets=False):
    """Verify the exact immutable O1 install directory without network access."""
    root = Path(package).resolve(strict=True)
    if not root.is_dir():
        raise ValueError('Thư mục gói không hợp lệ')
    branded = (root / 'data/launcher.json').is_file()
    bundle = root / 'data' if branded else root
    launcher_path = bundle / 'launcher.json'
    manifest_path = bundle / 'manifest.json'
    manifest_name = manifest_path.relative_to(root).as_posix()
    config_name = launcher_path.relative_to(root).as_posix()
    if require_release_assets and not (bundle / BACKDROP).is_file():
        raise ValueError(f'Thiếu ảnh nền phát hành: {BACKDROP}')
    if branded and {p.name for p in root.iterdir()} != {'LANBoom.exe', 'data'}:
        raise ValueError('Gói LANBoom chỉ cho phép LANBoom.exe và thư mục data ở ngoài')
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
        for language, exe_sha in TRIAL_EXE_PINS.items():
            files = manifest.get('languages', {}).get(language, {}).get('files', [])
            executable = next((row['payload'] for row in files if row['path'] == 'CA.exe'), {})
            if executable.get('sha256') != exe_sha:
                raise ValueError(f'Gói thiếu CA.exe tương thích CP341: {language}')
        desktop = next((pack for pack in manifest.get('packs', [])
                        if pack['path'] == 'FxDesktop.idd'), {})
        if not any(part['path'] == 'payload/oneclick/FxDesktop.idd.tail'
                   for part in desktop.get('parts', [])):
            raise ValueError('Gói phát hành thiếu ảnh OneClick_Back đã ghép')
    rows = _manifest_rows(manifest)
    expected = {}
    for row in rows:
        path = (bundle.relative_to(root) / relative(row['path']))
        if path.as_posix() in expected:
            raise ValueError('Manifest lặp đường dẫn')
        _check_row(bundle, row, f'Manifest {path}')
        expected[path.as_posix()] = dict(bytes=row['bytes'], sha256=row['sha256'])

    # launcher.json pins every immutable file copied by windows_runtime().
    pins = launcher.get('file_hashes')
    if not isinstance(pins, dict) or manifest_name not in pins:
        raise ValueError('launcher.json thiếu file_hashes')
    for name, row in pins.items():
        path = relative(name)
        if path.as_posix() == config_name:
            raise ValueError('launcher.json không được tự pin')
        _check_row(root, dict(path=name, **row), f'launcher.json {name}')
        pin = dict(bytes=row['bytes'], sha256=row['sha256'])
        if path.as_posix() in expected and expected[path.as_posix()] != pin:
            raise ValueError(f'launcher.json pin khác manifest: {path}')
        expected[path.as_posix()] = pin
    actual = {
        path.relative_to(root).as_posix()
        for path in root.rglob('*')
        if path.is_file() and not path.is_symlink() and path != launcher_path
    }
    if any(path.is_symlink() for path in root.rglob('*')):
        raise ValueError('Gói không cho phép symlink')
    if actual != set(expected):
        extra = sorted(actual - set(expected))
        missing = sorted(set(expected) - actual)
        raise ValueError(f'File gói ngoài/thiếu pin: extra={extra[:3]} missing={missing[:3]}')
    if expected[manifest_name]['sha256'] != digest(manifest_path):
        raise ValueError('file_hashes không khớp manifest.json')

    if launcher.get('ports') != list(KR_PORTS):
        raise ValueError('Recipe cổng KR phải đầy đủ 3808–3998 bước 10')
    if not (root / ('LANBoom.exe' if branded else 'kr-player.exe')).is_file():
        raise ValueError('Thiếu launcher LANBoom.exe')
    companion = launcher.get('companion')
    if not isinstance(companion, str) or not (bundle / relative(companion)).is_file():
        raise ValueError('Thiếu companion trong gói')
    friends = launcher.get('friends')
    if not isinstance(friends, dict):
        raise ValueError('Thiếu server/exporter O1')
    server_root = bundle / relative(friends.get('package', ''))
    service_manifest = server_root / 'manifest.json'
    if not service_manifest.is_file() or digest(service_manifest) != friends.get('manifest_sha256'):
        raise ValueError('Manifest server không khớp launcher.json')
    if not (server_root / 'bin' / 'kr-service.exe').is_file():
        raise ValueError('Thiếu server/kr-service.exe')
    if not (server_root / 'kr_pack_export.py').is_file():
        raise ValueError('Thiếu exporter/kr_pack_export.py')
    python = friends.get('python')
    if not isinstance(python, str) or not (bundle / relative(python)).is_file():
        raise ValueError('Thiếu Python companion runtime')
    for path in root.rglob('*'):
        if path.is_file() and path.name.casefold() == 'calog.log' and path.stat().st_size:
            raise ValueError('CALog phải rỗng trước khi cài')
    return dict(package=str(root), manifest_sha256=digest(manifest_path), files=len(actual), ports=len(KR_PORTS))


def relative(value):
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
        art.thumbnail((960, 720), Image.Resampling.LANCZOS)
        with target.open('xb') as stream:
            art.save(stream, 'JPEG', quality=92, subsampling=0, optimize=True)
    return dict(path=destination, bytes=target.stat().st_size, sha256=digest(target))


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
    if launcher_art == DEFAULT_LAUNCHER_ART:
        launcher_art = local_asset('local/assets/launcher/launch.png')
    if require_release_assets and (launcher_art is None or not launcher_art.is_file()):
        raise ValueError(f'Thiếu ảnh nền phát hành để dựng {BACKDROP}')
    if require_release_assets:
        validate_guide_images()
        oneclick_assets = oneclick_assets or local_asset(
            'local/assets/oneclick-l10n/APPROVED.md').parent
        for language in LANGUAGES:
            if recipe['languages'][language]['executable']['sha256'] != TRIAL_EXE_PINS[language]:
                raise ValueError(f'CA.exe chưa khớp bản CP341: {language}')
    codec = oneclick_codec(codec_dir) if oneclick_assets else None
    if set(recipe['languages']) != set(LANGUAGES):
        raise ValueError('Gói phải khai đủ vi/en/ko đã vá')
    base = Path(recipe['base']).resolve(strict=True)
    files = {p.relative_to(base).as_posix(): p for p in base.rglob('*') if p.is_file()}
    if len({name.casefold() for name in files}) != len(files):
        raise ValueError('Input có tên trùng trên Windows')
    out = Path(out)
    out.mkdir(mode=0o700, parents=False, exist_ok=False)
    payload = {}

    def save(source, destination, offset=0):
        relative(destination)
        source = Path(source)
        target = out / destination
        target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        with source.open('rb') as src, target.open('xb') as dst:
            src.seek(offset)
            shutil.copyfileobj(src, dst, length=1024 * 1024)
        row = dict(path=destination, bytes=target.stat().st_size, sha256=digest(target))
        payload[destination] = row
        return row

    art = (stage_launcher_art(launcher_art, out)
           if launcher_art is not None and launcher_art.is_file() else None)
    if art is not None:
        payload[art['path']] = art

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
            rows.append(dict(path=name, payload=save(source, 'payload/languages/' + language + '/' + name)))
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


def windows_runtime(recipe, output, manifest_sha256):
    """Stage only pinned first-party programs, public certificates and launch settings."""
    required = {'launcher', 'companion', 'ports'}
    online = {'certificate', 'prelogin_certificate', 'server', 'prelogin_server'}
    optional = {'server_name', 'release_url', 'web_shop_url', 'friends', 'friends_directory',
                'friends_unlock_all'}
    if not required <= recipe.keys() <= required | optional | online or (recipe.keys() & online not in (set(), online)):
        raise ValueError('Recipe Windows có trường thiếu hoặc không hỗ trợ')
    if not online <= recipe.keys() and 'friends' not in recipe:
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

    def windows_exe(path):
        with path.open('rb') as f:
            header = f.read(64)
            if len(header) != 64 or header[:2] != b'MZ':
                raise ValueError('Binary không phải PE x86-64')
            offset, = struct.unpack_from('<I', header, 60)
            f.seek(offset)
            if f.read(6) != b'PE\0\0\x64\x86':
                raise ValueError('Binary không phải PE x86-64')

    files = {
        'LANBoom.exe': checked_pin(recipe['launcher']),
        'bin/kr-prelogin.exe': checked_pin(recipe['companion']),
    }
    if online <= recipe.keys():
        files.update({'account.der': checked_pin(recipe['certificate']),
                      'prelogin.der': checked_pin(recipe['prelogin_certificate'])})
    for name, source in files.items():
        if name.endswith('.exe'):
            windows_exe(source)
        if name.endswith('.der') and not 0 < source.stat().st_size <= 8192:
            raise ValueError('Chứng thư công khai vượt giới hạn')
    (output / 'bin').mkdir()
    for name, source in files.items():
        with source.open('rb') as src, (output / name).open('xb') as dst:
            shutil.copyfileobj(src, dst)
    config = dict(ports=ports, companion='bin/kr-prelogin.exe', bundle='.', manifest_sha256=manifest_sha256,
                  installation='game', state='state', udp_backend='portable')
    if online <= recipe.keys():
        config.update(server=recipe['server'], prelogin_server=recipe['prelogin_server'],
                      certificate='account.der', prelogin_certificate='prelogin.der')
    if 'friends' in recipe:
        spec = recipe['friends']
        if set(spec) != {'package', 'manifest_sha256', 'python_files'}:
            raise ValueError('Recipe O1 yêu cầu gói server và Python embeddable đã pin')
        from rust_package_runtime import PREBUILT_SCOPES, friends_pack, verify
        from kr_pack_export import PACK_SHA256
        friends_pack(output, manifest_sha256, PACK_SHA256)
        package = Path(spec['package']).resolve()
        manifest = verify(package, spec['manifest_sha256'])
        scope = manifest.get('pack_scope')
        if manifest['target'] != 'x86_64-pc-windows-gnu' or scope not in PREBUILT_SCOPES:
            raise ValueError('Cần gói server Windows xuất dữ liệu từ pack')
        if 'friends_unlock_all' in manifest:
            raise ValueError('Cần gói server nguồn chưa đóng sandbox O1')
        template = json.loads((package / 'config.template.json').read_bytes())
        two = template['diagnostic_two_lobby']
        expected_ports = set(range(3808, 4000, 10))
        if (set(ports) != expected_ports or set(template['ports']) != expected_ports
                or set(two['wcp_ports']) != expected_ports
                or not expected_ports <= set(two['login_candidate_ports'])
                or (two['login_port'], two['channel_port']) != (3838, 3858)):
            raise ValueError('O1 yêu cầu profile cổng đã đo với client KR 00967, không dùng profile kr-load')
        runtime = {f"friends-server/{row['path']}": package / row['path'] for row in manifest['files']}
        runtime['friends-server/manifest.json'] = package / 'manifest.json'
        if friends_unlock_all:
            # A verified legacy server may predate the sandbox option.
            runtime['friends-server/kr-package.py'] = Path(__file__).with_name('rust_package_runtime.py')
        elif scope == 'full-game' and manifest.get('self_host') is True:
            runtime['friends-server/manifest.sha256'] = package / 'manifest.sha256'
        for name, row in spec['python_files'].items():
            if not re.fullmatch(r'[a-zA-Z0-9_.-]+', name) or name in ('.', '..'):
                raise ValueError('Tên file Python embeddable không hợp lệ')
            runtime[f'friends-python/{name}'] = checked_pin(row)
        windows_exe(runtime['friends-python/python.exe'])
        for name, source in runtime.items():
            destination = output / name
            destination.parent.mkdir(exist_ok=True, parents=True)
            with source.open('rb') as src, destination.open('xb') as dst:
                shutil.copyfileobj(src, dst)
        friends_sha256 = (_friends_sandbox(output / 'friends-server', output, manifest_sha256, manifest)
                          if friends_unlock_all else spec['manifest_sha256'])
        config['friends'] = dict(package='friends-server', manifest_sha256=friends_sha256,
                                 python='friends-python/python.exe')
        directory = recipe.get('friends_directory', ['wss://relay.damus.io', 'wss://nostr.mom'])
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
        if path.name not in ('data', 'LANBoom.exe'):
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--recipe', type=Path)
    parser.add_argument('--out', type=Path)
    parser.add_argument('--preflight', type=Path, help='Kiểm offline đúng thư mục gói trước native')
    parser.add_argument('--windows-runtime', type=Path, help='Recipe local chứa launcher, companion và certificate đã pin')
    parser.add_argument('--launcher-art', type=Path, default=DEFAULT_LAUNCHER_ART,
                        help='Ảnh nền launcher (mặc định: local/assets/launcher/launch.png)')
    parser.add_argument('--require-release-assets', action='store_true')
    parser.add_argument('--oneclick-assets', type=Path)
    parser.add_argument('--codec-dir', type=Path)
    parser.add_argument('--zip', type=Path, help='Tạo LANBooM_client.zip trong local/')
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
    local = (ROOT / 'local').resolve(strict=True)
    output = args.out.resolve()
    if output == local or not output.is_relative_to(local):
        parser.error('Gói và tài sản client phải ở local/')
    archive = args.zip.resolve() if args.zip else None
    if archive is not None and (not args.windows_runtime or not archive.is_relative_to(local)):
        parser.error('--zip yêu cầu --windows-runtime và đường dẫn trong local/')
    summary = build(json.loads(args.recipe.read_text()), output, args.launcher_art,
                    args.require_release_assets, args.oneclick_assets, args.codec_dir)
    if args.windows_runtime:
        summary['windows_runtime'] = windows_runtime(
            json.loads(args.windows_runtime.read_text()), output, summary['manifest_sha256'])
    if archive:
        preflight(output, args.require_release_assets)
        write_archive(output, archive)
        summary['zip_sha256'] = digest(archive)
    print(json.dumps(summary))


if __name__ == '__main__':
    main()
