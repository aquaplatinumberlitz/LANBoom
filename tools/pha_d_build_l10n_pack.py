#!/usr/bin/env python3
"""Dựng Pha D1 và kiểm tĩnh D2; chỉ giữ bộ 949x cần để bàn giao cho D3."""

import argparse
from collections import Counter
import csv
import importlib
import io
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory
from xml.etree import ElementTree

if __name__ == '__main__':
    sys.dont_write_bytecode = True

import l10n_949x as codec
from patch_wine_compare import INPUT_SHA, OUTPUT_SHA, transform
import player_package as player

TOOLS = Path(__file__).resolve().parent
LANGS = ('vi', 'en')
POLISH_REF = '4de739484823fe1d17f7d92daba64146f9ae0c40'
ART_REF = '9b9b068df555fcabea2d0692bd507cde9202ed36'
STRING = 'ClientData/ClientString'
KNOWN_SKIPS = {
    'en': {('FxContents', 'RPG/RPG_IntroDlg_Hero_002', 'not I16 v2')},
    'vi': {('FxContents', 'RPG/RPG_IntroDlg_Hero_004', 'not I16 v2'),
           ('FxContents', 'CAPass/CAPassHome_Back', 'not I16 v2')},
}
CATALOGS = {'vi': 'catalog.csv', 'en': 'catalog_en.csv'}


def command(*args, cwd=None):
    return subprocess.run([str(a) for a in args], cwd=cwd, check=True,
                          stdout=subprocess.PIPE, text=True,
                          env=os.environ | {'PYTHONDONTWRITEBYTECODE': '1',
                                            'GIT_OPTIONAL_LOCKS': '0'}).stdout


def python(*args):
    return command(sys.executable, '-B', *args)


def require_revision(root, revision):
    if (command('git', 'rev-parse', 'HEAD', cwd=root).strip() != revision
            or command('git', 'status', '--porcelain', '--untracked-files=no', cwd=root).strip()):
        raise ValueError(f'{root.name}: cần checkout sạch tại {revision[:7]}')


def json_write(path, data):
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')


def read_json(path):
    return json.loads(path.read_bytes())


def pin(path):
    return dict(path=str(path), bytes=path.stat().st_size, sha256=player.digest(path))


def prepare_catalogs(source, scratch):
    paths = {}
    stats = {}
    for lang, name in CATALOGS.items():
        path = source / name
        with path.open(encoding='utf-8', newline='') as stream:
            reader = csv.DictReader(stream)
            field = 'status' if lang == 'vi' else 'en_status'
            rows = list(reader)
            counts = Counter(row[field] for row in rows)
            stats[lang] = dict(rows=len(rows), statuses=dict(sorted(counts.items())),
                               sha256=player.digest(path))
            if lang == 'vi':
                # The EXE literal builder reads the bilingual schema's vi_status.
                path = scratch / name
                with path.open('x', encoding='utf-8', newline='') as out:
                    writer = csv.DictWriter(out, [*reader.fieldnames, 'vi_status'])
                    writer.writeheader()
                    writer.writerows(row | {'vi_status': row['status']} for row in rows)
        paths[lang] = path
    return paths, stats


def image_entry(path):
    if path.suffix == '.png':
        return path.parent.as_posix()
    if path.suffix == '.jpg':
        return path.with_suffix('').as_posix()
    return None


def image_files(root):
    return {p.relative_to(root): p for p in sorted(root.rglob('*'))
            if p.is_file() and image_entry(p) is not None}


def merge_images(authoritative, fallbacks, out):
    """Fill missing entries; leave every frame of a supplied entry alone."""
    files = image_files(authoritative)
    entries = {image_entry(path) for path in files}
    fallback_files = {}
    for root in fallbacks:
        fallback_files.update(image_files(root))
    added = {p: source for p, source in fallback_files.items() if image_entry(p) not in entries}
    merged = added | files
    for path, source in merged.items():
        target = out / path
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
    return dict(source_files=len(files), fallback_entries=sorted({image_entry(p) for p in added}))


def render_images(polish, art, kr, vn, scratch):
    render = scratch / 'art'
    python('-c', '''
from pathlib import Path
import sys
sys.path.insert(0, sys.argv[1])
import l10n_ui_art_fix as art
kr, vn, out = map(Path, sys.argv[2:])
font = (vn / 'cxuni.fft').read_bytes()
art.render_ui(kr, font, out)
for lang in ('en', 'vi'):
    art.render_login(kr, font, out, lang)
art.fix_vi_background(vn, out)
''', art / 'tools', kr, vn, render)
    return {
        lang: merge_images(polish / 'l10n/images' / lang,
                           [render / 'en-drawn'] + ([render / 'vi-drawn'] if lang == 'vi' else []),
                           scratch / f'image-dir-{lang}')
        for lang in LANGS
    }


def read_index(idf, path):
    cipher = path.read_bytes()
    key = int.from_bytes(cipher[:4], 'little')
    plain = idf.decrypt_idx(cipher, key)
    _, entries, end = idf.parse_idx(plain)
    if end != len(plain) or codec.encrypt_idx(plain, key) != cipher:
        raise ValueError(f'Kiểm khứ hồi index thất bại: {path.name}')
    return entries


def read_blob(stream, entry):
    name, offset, size, _, _ = entry
    stream.seek(offset)
    raw = stream.read(size)
    if len(raw) != size:
        raise ValueError(f'Entry vượt cuối pack: {name}')
    return raw


def verify_index_entries(idf, base, standalone, joined, original, build, shared, tail,
                         classify_image):
    """Verify relocation and packed bytes, then decode everything that was appended."""
    if not len(base) == len(standalone) == len(joined):
        raise ValueError('Số entry của các index khác nhau')
    counts = Counter()
    for kr, single, merged in zip(base, standalone, joined):
        name, offset, size, key, crc = single
        if kr == single:
            if merged != kr or offset + size > tail['kr_bytes']:
                raise ValueError(f'Entry gốc đổi hoặc vượt prefix: {name}')
            continue
        if (kr[0] != name or offset < tail['kr_bytes']
                or merged != (name, offset + tail['delta'], size, key, crc)
                or merged[1] + size > tail['end']):
            raise ValueError(f'Entry nối sai offset hoặc vượt phạm vi: {name}')
        raw = read_blob(shared, merged)
        if raw != read_blob(build, single):
            raise ValueError(f'Entry nối khác bản riêng: {name}')
        blob = idf.unpack_entry(name, raw, key, crc)
        if name == STRING:
            client_string_payload(blob)
            counts['text'] += 1
        else:
            classify_image(blob)
            counts['sprites'] += 1
            if raw == read_blob(original, kr):
                counts['identical'] += 1
    return counts


def verify_shared(idf, classify_image, kr, scratch, shared, report):
    counts = {lang: {} for lang in ('ko', *LANGS)}
    identical = {lang: {} for lang in LANGS}
    report_packs = report['packs']
    if (report['order'] != list(LANGS)
            or {p.stem for p in shared.glob('*.idd')} != set(report_packs)):
        raise ValueError('Share report không khớp các pack chung')
    for stem, pack in report_packs.items():
        idd, idx = f'{stem}.idd', f'{stem}.idx'
        base = read_index(idf, kr / idx)
        if (shared / 'ko' / idx).read_bytes() != (kr / idx).read_bytes():
            raise ValueError(f'Index KR đã đổi: {idx}')
        counts['ko'][stem] = 0
        ksize = (kr / idd).stat().st_size
        player.prefix_equal(kr / idd, shared / idd)
        total = (shared / idd).stat().st_size
        if pack['kr_bytes'] != ksize or pack['shared_bytes'] != total:
            raise ValueError(f'Share report có kích thước sai: {idd}')
        start = ksize
        with (kr / idd).open('rb') as original, (shared / idd).open('rb') as joined:
            for lang in LANGS:
                row = pack['tails'][lang]
                if row.get('offset', start) != start:
                    raise ValueError(f'Đuôi pack sai ranh giới: {lang}/{idd}')
                end = start + row['bytes']
                build = scratch / f'949x-{lang}'
                separate_index = build / idx
                index = read_index(idf, shared / lang / idx)
                if separate_index.exists():
                    if (build / idd).stat().st_size != ksize + row['bytes']:
                        raise ValueError(f'Đuôi pack sai kích thước: {lang}/{idd}')
                    with (build / idd).open('rb') as standalone:
                        changes = verify_index_entries(
                            idf, base, read_index(idf, separate_index), index, original, standalone,
                            joined, dict(kr_bytes=ksize, delta=start - ksize, end=end), classify_image)
                elif index == base and not row['bytes']:
                    changes = Counter()
                else:
                    raise ValueError(f'Index bản dịch thiếu: {lang}/{idx}')
                if (changes['sprites'] + changes['text'] != row['moved_entries']
                        or changes['text'] != int(stem == 'FxDesktop')):
                    raise ValueError(f'Số entry nối sai: {lang}/{idd}')
                counts[lang][stem] = changes['sprites']
                if changes['identical']:
                    identical[lang][stem] = changes['identical']
                start = end
        if start != total:
            raise ValueError(f'Đuôi pack không chứa đúng số byte: {idd}')
        for lang in counts:
            if player.digest(shared / lang / idx) != report['index_sha256'][lang][idx]:
                raise ValueError(f'Share report sai hash: {lang}/{idx}')
    return counts, identical


def pack_entry(idf, path, index, name):
    matches = [row for row in read_index(idf, index) if row[0] == name]
    if len(matches) != 1:
        raise ValueError(f'Index thiếu hoặc lặp {name}')
    row = matches[0]
    with path.open('rb') as stream:
        return idf.unpack_entry(name, read_blob(stream, row), row[3], row[4])


def client_string_payload(blob):
    if int.from_bytes(blob[:4], 'little') != len(blob) - 4:
        raise ValueError('ClientString: sai chiều dài blob')
    return blob[4:]


def ssi_ui_texts(raw):
    values = {}
    at = 2
    for _ in range(struct.unpack_from('<H', raw)[0]):
        key, at = codec.lstr(raw, at)
        value, at = codec.lstr(raw, at)
        key = codec.decode(key)
        if key in codec.UI_TEXT_LIMITS:
            if key in values:
                raise ValueError(f'SSI: lặp {key}')
            values[key] = codec.decode(value)
    if at != len(raw):
        raise ValueError('SSI: dư dữ liệu')
    return values


def client_string_ui_texts(text):
    # The rest of the game's XML-like resource need not be well-formed XML.
    values = {}
    for match in re.finditer(r'<Elem>(.*?)</Elem>', text, re.S):
        block = match[1]
        key = re.search(r'<key>(.*?)</key>', block, re.S)
        if key is None or key[1] not in codec.UI_TEXT_LIMITS:
            continue
        value = re.search(r'<string(?:\s*/>|>(.*?)</string>)', block, re.S)
        if value is None or key[1] in values:
            raise ValueError(f'ClientString: thiếu giá trị hoặc lặp {key[1]}')
        values[key[1]] = ''.join(ElementTree.fromstring(value[0]).itertext())
    return values


def check_ui_texts(values, source):
    if values.keys() != codec.UI_TEXT_LIMITS.keys():
        raise ValueError(f'{source}: không đọc được đủ chuỗi có giới hạn')
    for key, value in values.items():
        codec.checked_ui_text(key, value, source)
    return {key: len(codec.encode(values[key])) for key in sorted(values)}


def verify_ui(idf, kr, scratch, shared):
    results = {}
    for lang in ('ko', *LANGS):
        data = kr if lang == 'ko' else scratch / f'949x-{lang}'
        ssi = ssi_ui_texts(codec.ssi_read((data / 'csysstr.ssd').read_bytes()))
        blob = pack_entry(idf, shared / 'FxDesktop.idd', shared / lang / 'FxDesktop.idx', STRING)
        client = client_string_ui_texts(codec.decode(client_string_payload(blob)))
        results[lang] = {
            'ssi': check_ui_texts(ssi, f'{lang}/csysstr.ssd'),
            'client_string': check_ui_texts(client, f'{lang}/ClientString'),
        }
    return results


def verify_oneclick(i16, idf, shared, approved):
    from PIL import Image

    def sprite(lang):
        blob = pack_entry(idf, shared / 'FxDesktop.idd', shared / lang / 'FxDesktop.idx', player.ONECLICK)
        (_, png), = i16.to_pngs(blob)
        with Image.open(io.BytesIO(png)) as image:
            rgba = image.convert('RGBA')
        if rgba.size != (129, 111):
            raise ValueError(f'OneClick_Back sai kích thước: {lang}')
        return rgba.getchannel('A').tobytes(), i16.parse(blob)['frames']

    base = sprite('ko')
    for lang in LANGS:
        with Image.open(approved / f'OneClick_Back_{lang}.png') as image:
            expected = image.convert('RGBA').getchannel('A').tobytes()
        if sprite(lang) != base or expected != base[0]:
            raise ValueError(f'OneClick_Back không giữ frame hoặc alpha gốc: {lang}')


def build_exes(pe, catalogs, scratch, result):
    rebuilt, _ = transform(pe.read_bytes())
    source = scratch / 'CA-r2-stage-social-cmp.exe'
    source.write_bytes(rebuilt)
    results = {}
    for lang in ('ko', *LANGS):
        work = scratch / 'pe' / lang
        flags = ('--lang', lang, '--catalog', catalogs[lang]) if lang in LANGS else ()
        python(TOOLS / 'l10n_949x_patch.py', '--src', source, '--out', work, *flags)
        tag = f'-{lang}' if flags else ''
        patch = read_json(work / f'patch{tag}.json')
        target = result / 'exe' / lang / 'CA.exe'
        target.parent.mkdir(parents=True)
        (work / f'CA-r2-l10n-949x{tag}.exe').replace(target)
        digest = player.digest(target)
        literals = patch['exe_literals']
        if digest != patch['exe_sha256'] or (len(literals['strings']), literals['operands_patched']) != (
                (39, 44) if lang in LANGS else (0, 0)):
            raise ValueError(f'Bản vá exe không đúng số chuỗi hoặc hash: {lang}')
        results[lang] = dict(sha256=digest, literals=len(literals['strings']),
                             operands=literals['operands_patched'])
    return results


def release_base(kr, out):
    # Source tree also contains host probes and previous runtime logs.
    excluded = {'krdump32.exe', 'krhook.dll', 'krhookmem.exe', 'krhookpro.exe', 'krlaunch.exe'}
    for path in sorted(kr.rglob('*')):
        if not path.is_file() or path.suffix.lower() in {'.i64', '.log'} or path.name in excluded:
            continue
        target = out / path.relative_to(kr)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.symlink_to(path)
    (out / 'CALog.log').touch(exist_ok=False)


def preflight(kr, scratch, result, fonts, runtime, art_tools, approved, counts):
    shared = result / 'shared'
    base = scratch / 'base'
    release_base(kr, base)
    stages = {}
    # player_package needs a linear IDD chain, while share_pack has separate index
    # directories. Only the first stage supplies the IDD; the second adds indices.
    for lang in LANGS:
        stage = scratch / f'release-{lang}'
        stage.mkdir()
        for path in (shared / lang).glob('*.idx'):
            (stage / path.name).symlink_to(path)
        if lang == 'vi':
            for path in shared.glob('*.idd'):
                (stage / path.name).symlink_to(path)
        stages[lang] = stage
    languages = {}
    for lang in counts:
        data = kr if lang == 'ko' else result / f'949x-{lang}'
        languages[lang] = dict(encoding='949x', data=str(data), fonts=str(fonts),
                               executable=pin(result / 'exe' / lang / 'CA.exe'),
                               video=pin(data / 'nm.bik'), index_stage='base' if lang == 'ko' else lang,
                               images=sum(counts[lang].values()))
    recipe = scratch / 'player-recipe.json'
    json_write(recipe, dict(base=str(base), languages=languages,
                            pack_stages=[dict(language=lang, root=str(stages[lang])) for lang in LANGS]))
    runtime_recipe = scratch / 'linux-runtime.json'
    json_write(runtime_recipe, dict(launcher=pin(runtime / 'kr-player'),
                                    companion=pin(runtime / 'kr-prelogin'), ports=list(player.KR_PORTS)))
    out = scratch / 'preflight-package'
    flags = ('--require-release-assets',)
    build = json.loads(python(TOOLS / 'player_package.py', '--recipe', recipe,
                              '--out', out, '--linux-runtime', runtime_recipe,
                              '--oneclick-assets', approved, '--codec-dir', art_tools, *flags))
    receipt = python(TOOLS / 'player_package.py', '--preflight', out, *flags).strip()
    match = re.fullmatch(r'PREFLIGHT PASS: .* files=(\d+) ports=(\d+)', receipt)
    if not match:
        raise ValueError('Không đọc được biên nhận preflight')
    return dict(status='pass', require_release_assets=True, layout='linux', files=int(match[1]),
                ports=int(match[2]), manifest_sha256=build['manifest_sha256'],
                oneclick_release_png_sha256=player.ONECLICK_PINS,
                guide_png_sha256={key: row['sha256'] for key, row in build['guide_images'].items()})


def build(out, local, kr, polish, art, vn):
    out = out.resolve()
    runs = (local / 'runs').resolve(strict=True)
    if out.parent != runs or out.exists():
        raise ValueError('--out phải là thư mục mới trực tiếp trong thư mục runs dùng chung')
    if shutil.disk_usage(out.parent).free <= 150_000_000_000:
        raise ValueError('Cần hơn 150 GB trống trước khi dựng pack')
    require_revision(polish, POLISH_REF)
    require_revision(art, ART_REF)
    print('Kiểm catalog và codec 949x', flush=True)
    validation = python(polish / 'tools/l10n_validate.py').splitlines()[-1]
    if validation != '0 errors':
        raise ValueError('Catalog chưa qua kiểm')
    python(TOOLS / 'l10n_949x.py', 'selftest')
    sys.path.insert(0, str(polish / 'tools'))
    previous_bytecode = sys.dont_write_bytecode
    sys.dont_write_bytecode = True
    try:
        idf = importlib.import_module('idf')
        i16 = importlib.import_module('i16')
        classify_image = importlib.import_module('l10n_build').image_shape
    finally:
        sys.dont_write_bytecode = previous_bytecode
        sys.path.pop(0)
    proof = local / 'research/codex/l1-release-preflight-r1'
    approved = local / 'assets/oneclick-l10n'
    pe = local / 'research/codex/rust-m1-r1/native-r1-frozen-inputs/010-CA-r2-stage-social.exe'
    with TemporaryDirectory(prefix=f'.{out.name}-', dir=runs) as path:
        scratch = Path(path)
        result = scratch / 'result'
        result.mkdir()
        catalogs, text = prepare_catalogs(polish / 'l10n', scratch)
        print('Ghép lớp sprite dự phòng và ảnh bàn giao', flush=True)
        images = render_images(polish, art, kr, vn, scratch)
        for lang in LANGS:
            print(f'Dựng UTF-8 và chuyển sang 949x: {lang}', flush=True)
            utf8 = scratch / f'utf8-{lang}'
            converted = scratch / f'949x-{lang}'
            python(polish / 'tools/l10n_build.py', '--kr', kr, '--vn', vn,
                   '--lang', lang, '--encoding', 'utf-8', '--catalog', catalogs[lang],
                   '--image-dir', scratch / f'image-dir-{lang}', '--out', utf8)
            build_report = read_json(utf8 / 'build-report.json')
            stats = build_report['images']
            skips = {(r['pack'], r['entry'], r['reason']) for r in stats['reasons']}
            if skips != KNOWN_SKIPS[lang] or stats['skipped'] != len(skips):
                raise ValueError(f'{lang}: sprite bỏ qua không khớp danh sách đã biết: {sorted(skips)}')
            images[lang].update(replaced=stats['replaced'], skipped=stats['reasons'])
            python(TOOLS / 'l10n_949x.py', 'convert', '--src', utf8, '--out', converted)
            data = result / converted.name
            data.mkdir()
            (utf8 / 'build-report.json').replace(data / 'build-report.json')
            for item in converted.iterdir():
                if item.suffix in {'.ssd', '.ini', '.bik', '.json'}:
                    item.replace(data / item.name)

        print('Nối pack và kiểm lại index, sprite, chuỗi UI', flush=True)
        shared = result / 'shared'
        python(polish / 'tools/l10n_share_pack.py', '--kr', kr, '--out', shared,
               *(f'{lang}={scratch / f"949x-{lang}"}' for lang in LANGS))
        report_path = shared / 'share-report.json'
        counts, identical = verify_shared(idf, classify_image, kr, scratch, shared, read_json(report_path))
        for lang in LANGS:
            if sum(counts[lang].values()) != images[lang]['replaced']:
                raise ValueError(f'{lang}: số sprite sau khi nối không khớp bản dựng')
        ui = verify_ui(idf, kr, result, shared)
        verify_oneclick(i16, idf, shared, approved)

        print('Dựng CA.exe và chạy preflight phát hành offline', flush=True)
        exes = build_exes(pe, catalogs, scratch, result)
        fonts = scratch / 'fonts'
        fonts.mkdir()
        for name in ('CxUni', 'CxUniBold', 'CxUniGulim', 'CxUniGulimBold'):
            folder = local / 'fonts-949x' if 'Gulim' in name else proof / 'media/vi/fonts'
            path = folder / f'{name}.fft'
            (fonts / path.name).symlink_to(path.resolve(strict=True))
        release = preflight(kr, scratch, result, fonts, proof / 'cp364-offline/build/linux/debug',
                            art / 'tools', approved, counts)
        summary = dict(schema='kre-pha-d-d1-d2-l10n-pack-v1', task='p482', source='emu_choice',
                       status='confirmed', scope='D1 and static D2 only; D3 pending',
                       provenance=dict(build='KR 00967', l10n_polish_95=POLISH_REF,
                                       l10n_ui_art_fix=ART_REF, pe_input_sha256=INPUT_SHA,
                                       pe_compare_sha256=OUTPUT_SHA),
                       catalog_validation=validation, codec_selftest='pass', text=text, images=images,
                       shared=dict(share_report_sha256=player.digest(report_path),
                                   idd_sha256={p.name: player.digest(p) for p in sorted(shared.glob('*.idd'))},
                                   sprite_entries_by_pack=counts, byte_identical_to_kr=identical,
                                   index_and_entry_roundtrip='pass'),
                       ui_text_limits=dict(status='pass', limits=codec.UI_TEXT_LIMITS, lengths_949x=ui),
                       exe=exes, fonts_sha256={f.name: player.digest(f) for f in sorted(fonts.iterdir())},
                       oneclick_shared='pass', preflight=release,
                       cleanup_bytes=sum(f.stat().st_size for f in scratch.rglob('*')
                                         if f.is_file() and not f.is_symlink()
                                         and not f.is_relative_to(result)))
        json_write(result / 'summary.json', summary)
        result.rename(out)
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path)
    parser.add_argument('--dry-check', action='store_true', help='Kiểm codec, không cần client hoặc game pack')
    args = parser.parse_args()
    if args.dry_check:
        print(python(TOOLS / 'l10n_949x.py', 'selftest').strip())
        return
    if args.out is None:
        parser.error('Cần --out để dựng pack')
    checkout = player.common_checkout()
    boom = checkout.parent.parent
    try:
        summary = build(args.out, checkout / 'local', boom / 'clients/kr-00967',
                        boom / 'work/l10n-polish-95', checkout.parent / 'boom-re-l10n',
                        boom / 'clients/vn-116')
    except subprocess.CalledProcessError as error:
        label = next((Path(arg).name for arg in error.cmd if arg.endswith('.py')), error.cmd[0])
        parser.exit(1, f'{label}: mã thoát {error.returncode}\n'
                       + '\n'.join((error.stdout or '').splitlines()[-20:]) + '\n')
    except (OSError, ValueError) as error:
        parser.exit(1, f'{error}\n')
    print(json.dumps(dict(out=str(args.out), shared=summary['shared'], exe=summary['exe'],
                          preflight=summary['preflight']), ensure_ascii=False))


if __name__ == '__main__':
    main()
