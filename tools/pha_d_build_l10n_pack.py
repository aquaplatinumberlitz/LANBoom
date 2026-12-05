#!/usr/bin/env python3
"""Dựng Pha D1 và kiểm tĩnh D2; chỉ giữ bộ 949x cần để bàn giao cho D3."""

import argparse
from collections import Counter
import csv
import hashlib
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

import pefile

if __name__ == '__main__':
    sys.dont_write_bytecode = True

import l10n_949x as codec
import l10n_ui_linter as ui_linter
import l10n_v5_sprites as v5_sprites
import native_pe_wait_compat
from patch_wine_compare import INPUT_SHA, OUTPUT_SHA, transform
import player_package as player

TOOLS = Path(__file__).resolve().parent
LANGS = ('vi', 'en')
POLISH_REF = 'bf45c3afb2ec5ff7162972ffc12662b38c5be5cd'
ART_REF = '9b9b068df555fcabea2d0692bd507cde9202ed36'
STRING = 'ClientData/ClientString'
KNOWN_SKIPS = {
    'en': {('FxContents', 'RPG/RPG_IntroDlg_Hero_002', 'not I16 v2'),
           ('FxContents', 'SandBox/DlgSandBox_RecommendPrepare',
            'ảnh con 0: alpha bán trong suốt nhưng ảnh gốc không có luồng alpha')},
    'vi': {('FxContents', 'RPG/RPG_IntroDlg_Hero_004', 'not I16 v2'),
           ('FxContents', 'CAPass/CAPassHome_Back', 'not I16 v2'),
           ('FxContents', 'SandBox/DlgSandBox_RecommendPrepare',
            'ảnh con 0: alpha bán trong suốt nhưng ảnh gốc không có luồng alpha')},
}
EN_POPTAG_SKIP_OVERRIDES = {
    ('fx', 'CustomMap/Btn_confirm'),
    ('fx', 'CustomMap/Btn_popup_save'),
    ('fx', 'CustomMap/Btn_ViewBrick_on'),
    ('fx', 'CustomMap/Popup_Save_cut'),
}
SHOP_CATEGORIES = {
    'vi': (
        (0, 0, 'Đề xuất'), (0, 1, 'Đề xuất'), (0, 2, 'Mới'), (0, 3, 'Hot'),
        (0, 4, 'Gói'), (0, 5, 'VÀNG'), (0, 6, 'Quà'), (0, 7, 'Rút thăm'), (0, 8, 'Tăng tốc'),
        (1, 0, 'Trò chơi'), (1, 1, 'Tất cả'), (1, 2, 'Chủ phòng'), (1, 3, 'Kim'),
        (1, 4, 'Chức năng'), (1, 5, 'Câu cá'), (1, 6, 'Cặp đôi'), (1, 7, 'Thú cưng'),
        (2, 0, 'Nhân vật'), (2, 1, 'Tất cả'), (2, 2, 'Bóng nước'), (2, 3, 'Nhân vật'),
        (2, 4, 'Mũ'), (2, 5, 'Áo'), (2, 6, 'Mặt'), (2, 7, 'Cánh'), (2, 8, 'Bộ'), (2, 9, 'Hiệu ứng'),
        (3, 0, 'Trang trí'), (3, 1, 'Tất cả'), (3, 2, 'Nền'), (3, 3, 'Cờ'),
        (3, 4, 'Sàn'), (3, 5, 'H.ứng'), (3, 6, 'ID'), (3, 7, 'Cấp'), (3, 8, 'Khác'),
        (6, 0, 'Bộ đồ'), (6, 1, 'Bộ đồ'),
    ),
    'en': (
        (0, 0, 'Featured'), (0, 1, 'Featured'), (0, 2, 'New'), (0, 3, 'Hot'),
        (0, 4, 'Pack'), (0, 5, 'Lucci'), (0, 6, 'Gift'), (0, 7, 'Draw'), (0, 8, 'Boost'),
        (1, 0, 'Game'), (1, 1, 'All'), (1, 2, 'Host'), (1, 3, 'Needle'),
        (1, 4, 'Utility'), (1, 5, 'Fishing'), (1, 6, 'Couple'), (1, 7, 'Pet'),
        (2, 0, 'Character'), (2, 1, 'All'), (2, 2, 'Balloon'), (2, 3, 'Char'),
        (2, 4, 'Hat'), (2, 5, 'Outfit'), (2, 6, 'Face'), (2, 7, 'Wings'), (2, 8, 'Set'), (2, 9, 'Effect'),
        (3, 0, 'Decor'), (3, 1, 'All'), (3, 2, 'BG'), (3, 3, 'Flag'),
        (3, 4, 'Floor'), (3, 5, 'FX'), (3, 6, 'ID'), (3, 7, 'Rank'), (3, 8, 'Bonus'),
        (6, 0, 'Set'), (6, 1, 'Set'),
    ),
}
CATALOGS = {'vi': 'catalog.csv', 'en': 'catalog_en.csv'}
RESULT_ENTRY = 'Game/ResultImg'
APPROVED_EXE_SHA = '5fcb696d0c36c3b5e161c6a63bf03588f62aedf602eeea7b61941b07e9d40b09'
KO_WAIT_COMPAT_EXE_SHA = 'c2de50e6a160f2bea00484c9fe9356c52b214e1e2715073b0c3617a65d5097bc'
APPROVED_RANGE = slice(0x12ea000, 0x1e65e00)
MANUAL_LOGIN = (
    (0xcfa746, '01', '00'), (0xfadf3d, '0f8439020000', 'e93a02000090'),
    (0xfae226, '7422', 'eb22'), (0xcfc286, '04', '0c'), (0xcfc28d, '08', '80'),
    (0xd0552b, '08', '80'), (0xd056eb, '08', '80'),
)
# Image sizes and frame IDs for KR 00967; the crop coordinates come from FxStage.
RESULT_ATLASES = {
    12: ((988, 16), (63, 64, *range(96, 109))),
    9: ((1010, 12), (49, *range(138, 154), 219)),
}
# None retains the exact KR pixels in that frame's crop.
RESULT_LABELS = {
    'vi': {
        12: ('THUA!!', 'HÒA!!', 'THƯỞNG ĐẤU', 'THƯỞNG ĐẤU', 'SỰ KIỆN', 'EXP',
             'VÀNG', 'VIP', 'VIP', 'PHÒNG VIP', 'PHÒNG VIP', 'HỖ TRỢ', 'HỖ TRỢ', 'BB', 'BB'),
        9: (None, '+100% NET', '2X VÀNG TIỆM', 'ĐẤU', 'SỰ KIỆN', 'EXP', 'VÀNG',
            'VÉ VIP', 'PHÒNG VIP', 'QUÀ VIP', 'BB', 'ĐIỂM G', 'TÂN THỦ',
            'HẠ ĐỘI TR.', 'NHIỆM VỤ+', 'THÚ', 'GÀ CON', None),
    },
    'en': {
        12: (None, None, 'BATTLE', 'BATTLE', 'EVENT', 'EXP', 'LUCCI', 'VIP', 'VIP',
             'VIP RM', 'VIP RM', 'PITY', 'PITY', 'BB', 'BB'),
        9: (None, '+100% PC', '2X LUCCI PC', 'BATTLE', 'EVENT', 'EXP', 'LUCCI',
            'VIP PASS', 'VIP RM', 'VIP PITY', 'BB', 'GUILD PT', 'NEWBIE',
            'CAPTAIN KO', 'MISSION+', 'PET', 'CHICK', None),
    },
}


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


def write_shop_categories_ini(path, lang):
    lines = [f'# Localized Shop categories ({lang}, 949x hex)']
    for cat_id, sub_id, label in SHOP_CATEGORIES[lang]:
        lines.append(f'{cat_id}\t{sub_id}\t{codec.encode(label).hex()}')
    path.write_text('\n'.join(lines) + '\n', encoding='utf-8')


def prepare_images_review(source_csv, scratch, custom_entries=None):
    dst = scratch / 'images_review_v6.csv'
    custom_vi = (custom_entries or {}).get('vi', set())
    custom_en = (custom_entries or {}).get('en', set()) | EN_POPTAG_SKIP_OVERRIDES
    with source_csv.open(encoding='utf-8-sig', newline='') as stream:
        reader = csv.DictReader(stream)
        fields = list(reader.fieldnames)
        rows = list(reader)
    for row in rows:
        key = (row['pack'], row['entry'])
        if key in custom_vi:
            row['status'] = 'custom_v6'
        if key in custom_en:
            row['status_en'] = 'custom_v6'
    with dst.open('x', encoding='utf-8', newline='') as out:
        writer = csv.DictWriter(out, fields)
        writer.writeheader()
        writer.writerows(rows)
    return dst


def run_l10n_build(polish_tools, extra_keys, argv, scratch=None):
    if scratch is not None:
        ek_file = Path(scratch) / 'extra_keys_payload.json'
        json_write(ek_file, extra_keys)
        runner = (
            'import json, pathlib, sys; '
            f'sys.path.insert(0, {str(polish_tools)!r}); '
            'import l10n_build; '
            f'l10n_build.EXTRA_KEYS.update(json.loads(pathlib.Path({str(ek_file)!r}).read_text(encoding="utf-8"))); '
            f'sys.argv = [{str(polish_tools / "l10n_build.py")!r}] + {[str(a) for a in argv]!r}; '
            'l10n_build.main()'
        )
        python('-c', runner)
        return
    with TemporaryDirectory(prefix='.l10n-ek-') as tmp:
        run_l10n_build(polish_tools, extra_keys, argv, scratch=Path(tmp))


def prepare_catalogs(source, scratch, overrides=None):
    paths = {}
    stats = {}
    for lang, name in CATALOGS.items():
        path = source / name
        with path.open(encoding='utf-8-sig', newline='') as stream:
            reader = csv.DictReader(stream)
            field = 'status' if lang == 'vi' else 'en_status'
            fields = list(reader.fieldnames)
            if lang == 'vi' and 'vi_status' not in fields:
                fields.append('vi_status')
            rows = list(reader)
            lang_ov = (overrides or {}).get(lang, {})
            for row in rows:
                if lang == 'vi':
                    row['vi_status'] = row['status']
                if row['id'] in lang_ov:
                    row[lang] = lang_ov[row['id']]
                    row[field] = 'translated' if lang == 'vi' else 'manual'
                    if lang == 'vi':
                        row['vi_status'] = 'translated'
            for ex in (overrides or {}).get('exe_literal_rows', ()):
                extra_row = {k: '' for k in fields}
                extra_row['id'] = ex['id']
                extra_row['ko'] = ex['ko']
                extra_row[lang] = ex[lang]
                extra_row[field] = 'translated' if lang == 'vi' else 'manual'
                if lang == 'vi':
                    extra_row['vi_status'] = 'translated'
                rows.append(extra_row)
            counts = Counter(row[field] for row in rows)
            if lang == 'vi' or overrides is not None:
                path = scratch / name
                with path.open('x', encoding='utf-8', newline='') as out:
                    writer = csv.DictWriter(out, fields)
                    writer.writeheader()
                    writer.writerows(rows)
            stats[lang] = dict(rows=len(rows), statuses=dict(sorted(counts.items())),
                               sha256=player.digest(path))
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


def read_result_atlases(i16, blob):
    from PIL import Image

    sprite = i16.parse(blob)
    sheets, cells = {}, {}
    for sub, ((w, h), frame_ids) in RESULT_ATLASES.items():
        if tuple(sprite['sizes'][sub]) != (h, w):
            raise ValueError(f'ResultImg/{sub}: sai kích thước ảnh gốc')
        frames = {}
        for frame_id, record in enumerate(sprite['frames']):
            image_id, *box = struct.unpack_from('<5i', record, 12)
            if image_id == sub:
                frames[frame_id] = tuple(box)
        if tuple(frames) != frame_ids:
            raise ValueError(f'ResultImg/{sub}: danh sách frame không khớp KR 00967')
        cells[sub] = list(frames.values())
        sheets[sub] = Image.frombytes('RGBA', (w, h), i16.decode_image(sprite['images'][sub], w, h)[0])
    return sprite['frames'], sheets, cells


def result_label(text, box, font_at_size, colors):
    from PIL import Image, ImageDraw, ImageFilter

    x1, _, x2, h = box
    has_plus = text.endswith('+')
    core = text[:-1] if has_plus else text
    plus_rows = ('00100', '00100', '11111', '00100', '00100')
    for size in range(14, 7, -1):
        font = font_at_size(size)
        left, top, right, bottom = font.getbbox(core)
        plus_extra = 7 if has_plus else 0
        w, ink_h = right - left + 2 + plus_extra, max(bottom - top + 2, 7 if has_plus else 0)
        # Allow one transparent column inside each crop, outside the one-pixel stroke.
        if w > x2 - x1 - 2 or ink_h > min(h, 14):
            continue
        ink = Image.new('L', (w, ink_h))
        ImageDraw.Draw(ink).text((1 - left, 1 - top), core, font=font, fill=255)
        # These KR I16 streams can encode only binary alpha.
        ink = ink.point(lambda value: 255 if value >= 128 else 0)
        core_bb = ink.getbbox()
        if not core_bb:
            break
        if has_plus:
            _, m_top, _, m_bot = font.getbbox('M')
            cap_y0 = 1 - top + m_top
            cap_y1 = 1 - top + m_bot
            px = min(w - 6, core_bb[2] + 2)
            py = max(1, min(ink_h - 6, (cap_y0 + cap_y1 - 5) // 2))
            ipx = ink.load()
            for dy, prow in enumerate(plus_rows):
                for dx, bit in enumerate(prow):
                    if bit == '1':
                        ipx[px + dx, py + dy] = 255
        label = Image.new('RGBA', ink.size)
        label.paste((18, 20, 25, 255), (0, 0, w, ink_h), ink.filter(ImageFilter.MaxFilter(3)))
        for y in range(ink_h):
            color = tuple(a + (b - a) * y // (ink_h - 1) for a, b in zip(*colors))
            row = ink.crop((0, y, w, y + 1))
            label.paste(color + (255,), (0, y, w, y + 1), row)
        return label.crop(label.getchannel('A').getbbox())
    raise ValueError(f'ResultImg: nhãn {text!r} không lọt khung {box}')


def validate_result_atlas(image, size, cells, labels, original):
    if image.size != size:
        raise ValueError(f'ResultImg: sai kích thước {image.size}, cần {size}')
    end = 0
    alpha = image.getchannel('A')
    for box, text in zip(cells, labels, strict=True):
        x1, y1, x2, y2 = box
        if x1 != end or x1 + 2 >= x2 or x2 > size[0] or (y1, y2) != (0, size[1]):
            raise ValueError(f'ResultImg: khung không khớp atlas: {box}')
        end = x2
        if text is None:
            # Some KR cells already have opaque border pixels; verify their full crop instead.
            if image.crop(box).tobytes() != original.crop(box).tobytes():
                raise ValueError(f'ResultImg: pixel KR đã đổi tại {box}')
        else:
            for x in (x1, x2 - 1):
                if alpha.crop((x, y1, x + 1, y2)).getbbox():
                    raise ValueError(f'ResultImg: alpha tràn biên tại cột {x}, khung {box}')
        if not alpha.crop((x1 + 1, y1, x2 - 1, y2)).getbbox():
            raise ValueError(f'ResultImg: ô rỗng tại {box}')
    if end != size[0]:
        raise ValueError('ResultImg: khung không phủ hết atlas')


def render_result_atlas(original, size, cells, labels, font_at_size):
    from PIL import Image

    atlas = Image.new('RGBA', size)
    for box, text in zip(cells, labels, strict=True):
        if text is None:
            atlas.paste(original.crop(box), box[:2])
            continue
        colors = {
            'THUA!!': ((245, 248, 252), (110, 117, 130)),
            'HÒA!!': ((199, 255, 213), (21, 166, 88)),
        }.get(text, ((255, 252, 224), (255, 188, 72)))
        label = result_label(text, box, font_at_size, colors)
        x1, _, x2, h = box
        atlas.paste(label, (x1 + (x2 - x1 - label.width) // 2, (h - label.height) // 2))
    validate_result_atlas(atlas, size, cells, labels, original)
    return atlas


def render_images(polish, art, kr, vn, scratch, idf, i16):
    from PIL import ImageFont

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
    # Precedence (highest to lowest): v6_sprites -> ART_REF (lang-drawn) -> l10n-polish-95
    images = {
        lang: merge_images(render / f'{lang}-drawn',
                           [polish / 'l10n/images' / lang],
                           scratch / f'image-dir-{lang}')
        for lang in LANGS
    }
    blob = pack_entry(idf, kr / 'FxStage.idd', kr / 'FxStage.idx', RESULT_ENTRY)
    _, originals, cells = read_result_atlases(i16, blob)
    fonts = {size: ImageFont.truetype('DejaVuSansCondensed-Bold.ttf', size) for size in range(8, 15)}
    for lang in LANGS:
        target = scratch / f'image-dir-{lang}' / 'FxStage' / RESULT_ENTRY
        target.mkdir(parents=True, exist_ok=True)
        for sub, (size, _) in RESULT_ATLASES.items():
            atlas = render_result_atlas(originals[sub], size, cells[sub], RESULT_LABELS[lang][sub],
                                        fonts.__getitem__)
            atlas.save(target / f'{sub}.png')
    v5_out = scratch / 'v6-sprites'
    v5_sprites.build_all(
        kr, v5_out, idf, i16,
        vn_root=vn,
    )
    for lang in LANGS:
        src_root = v5_out / lang
        dst_root = scratch / f'image-dir-{lang}'
        overlaid_entries = {
            image_entry(f.relative_to(src_root))
            for f in src_root.rglob('*')
            if f.is_file() and image_entry(f.relative_to(src_root)) is not None
        }
        for entry_rel in overlaid_entries:
            prior_dir = dst_root / entry_rel
            if prior_dir.is_dir():
                shutil.rmtree(prior_dir)
            prior_jpg = dst_root / f'{entry_rel}.jpg'
            if prior_jpg.is_file():
                prior_jpg.unlink()
        v5_count = 0
        for f in sorted(src_root.rglob('*')):
            if not f.is_file():
                continue
            dest = dst_root / f.relative_to(src_root)
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(f, dest)
            v5_count += 1
        images[lang]['v5_overlaid_files'] = v5_count
        art_entries = {image_entry(p) for p in image_files(render / f'{lang}-drawn')}
        images[lang]['custom_keys'] = {
            tuple(e.split('/', 1)) for e in (overlaid_entries | art_entries)
        }
    return images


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


def review_result_atlases(sheets, cells, destination):
    from PIL import Image, ImageDraw

    width, scale = 260, 4
    left, top, row_height = 76, 32, 87
    review = Image.new('RGBA', (left + width * scale + 12, top + 6 * row_height), '#283649')
    draw = ImageDraw.Draw(review)
    draw.text((12, 9), 'FxStage/Game/ResultImg   |   x = 0..259   |   4x', fill='white')
    for sub, boxes in cells.items():
        for lang, atlases in sheets.items():
            atlas = atlases[sub]
            h = atlas.height * scale
            draw.text((12, top + h // 2), f'{lang} {sub}.png', fill='white')
            crop = atlas.crop((0, 0, width, atlas.height))
            review.alpha_composite(crop.resize((width * scale, h), Image.Resampling.NEAREST),
                                   (left, top))
            for x, *_ in boxes:
                if x >= width:
                    break
                mark = left + x * scale
                draw.line((mark, top, mark, top + h + 2), fill='#75a5c1')
                draw.text((mark + 2, top + h + 3), str(x), fill='#c8dded')
            top += row_height
    review.convert('RGB').save(destination)


def verify_result_atlases(i16, idf, shared, scratch, result):
    from PIL import Image

    sheets = {}
    for lang in ('ko', *LANGS):
        blob = pack_entry(idf, shared / 'FxStage.idd', shared / lang / 'FxStage.idx', RESULT_ENTRY)
        frames, atlases, cells = read_result_atlases(i16, blob)
        if lang == 'ko':
            kr_frames, kr_cells = frames, cells
        else:
            if frames != kr_frames:
                raise ValueError(f'ResultImg: record frame đã đổi: {lang}')
            for sub, atlas in atlases.items():
                validate_result_atlas(atlas, RESULT_ATLASES[sub][0], cells[sub],
                                      RESULT_LABELS[lang][sub], sheets['ko'][sub])
                path = scratch / f'image-dir-{lang}' / 'FxStage' / RESULT_ENTRY / f'{sub}.png'
                with Image.open(path) as expected:
                    if atlas.tobytes() != expected.convert('RGBA').tobytes():
                        raise ValueError(f'ResultImg: pixel sau khi đóng pack bị đổi: {lang}/{sub}')
        sheets[lang] = atlases
    review = result / 'review-result-atlas-v2.png'
    review_result_atlases(sheets, kr_cells, review)
    return dict(status='pass', frame_records='unchanged', redrawn_cell_boundaries='transparent',
                kr_cells='pixel-identical', review_sha256=player.digest(review))


def approved_compatibility(root):
    shared = None
    for lang in ('ko', *LANGS):
        image = (root / lang / 'CA.exe').read_bytes()
        if lang == 'ko' and hashlib.sha256(image).hexdigest() != APPROVED_EXE_SHA:
            raise ValueError('CA.exe approved ko không khớp hash pin')
        pe = pefile.PE(data=image, fast_load=True)
        l10n, = [sec for sec in pe.sections if sec.Name.rstrip(b'\0') == b'.l10n']
        if l10n.PointerToRawData != APPROVED_RANGE.stop:
            raise ValueError(f'CA.exe approved {lang}: dải tương thích không kết thúc trước .l10n')
        snapshot = 0x1a966fc - pe.OPTIONAL_HEADER.ImageBase
        if pe.get_data(snapshot, 4) != bytes(4):
            raise ValueError(f'CA.exe approved {lang}: cờ snapshot chưa được đặt lại')
        if shared is None:
            shared = image[APPROVED_RANGE]
        elif shared != image[APPROVED_RANGE]:
            raise ValueError(f'CA.exe approved {lang}: dải tương thích khác bản ko')
    return shared


def replace_exe_bytes(image, offset, old, new, label):
    before, after = map(bytes.fromhex, (old, new))
    end = offset + len(before)
    if len(before) != len(after) or image[offset:end] != before:
        raise ValueError(f'{label}: byte không khớp tại {offset:#x}')
    image[offset:end] = after


def compatible_exe(source, lang, shared):
    image = bytearray(source)
    image[APPROVED_RANGE] = shared
    for offset, old, new in MANUAL_LOGIN:
        replace_exe_bytes(image, offset, old, new, 'select_manual_login')
    pre_wait_sha = hashlib.sha256(image).hexdigest()
    known = native_pe_wait_compat.KNOWN
    previous = known.get(pre_wait_sha)
    known[pre_wait_sha] = lang
    try:
        patched, receipt = native_pe_wait_compat.patch_bytes(bytes(image), pre_wait_sha)
    finally:
        if previous is None:
            del known[pre_wait_sha]
        else:
            known[pre_wait_sha] = previous
    if lang == 'ko' and hashlib.sha256(patched).hexdigest() != KO_WAIT_COMPAT_EXE_SHA:
        raise ValueError('CA.exe ko sau native_pe_wait_compat không khớp hash pin')

    image = bytearray(patched)
    replace_exe_bytes(image, 0xcfb143, '0f855b090000', '909090909090', 'CP341')
    pe = pefile.PE(data=patched, fast_load=True)
    rva = 0x112aab8 - pe.OPTIONAL_HEADER.ImageBase
    section = pe.get_section_by_rva(rva)
    if section is None or pe.get_offset_from_rva(rva) != 0xd2aab8:
        raise ValueError('C4-PLAZA-ASSETS: ánh xạ PE không khớp')
    replace_exe_bytes(image, 0xd2aab8, 'c780cc67000001000000', 'c780cc67000000000000',
                      'C4-PLAZA-ASSETS')
    char_off = pe.FILE_HEADER.get_field_absolute_offset('Characteristics')
    replace_exe_bytes(image, char_off, '0301', '2301', 'R47-LAA')
    return bytes(image), receipt['result_sha256']


def build_exes(pe, catalogs, scratch, result, approved):
    rebuilt, _ = transform(pe.read_bytes())
    source = scratch / 'CA-r2-stage-social-cmp.exe'
    source.write_bytes(rebuilt)
    shared = approved_compatibility(approved)
    results = {}
    for lang in ('ko', *LANGS):
        work = scratch / 'pe' / lang
        flags = ('--lang', lang, '--catalog', catalogs[lang]) if lang in LANGS else ()
        python(TOOLS / 'l10n_949x_patch.py', '--src', source, '--out', work, *flags)
        tag = f'-{lang}' if flags else ''
        patch = read_json(work / f'patch{tag}.json')
        image = (work / f'CA-r2-l10n-949x{tag}.exe').read_bytes()
        digest = hashlib.sha256(image).hexdigest()
        literals = patch['exe_literals']
        if digest != patch['exe_sha256'] or (len(literals['strings']), literals['operands_patched']) != (
                (41, 46) if lang in LANGS else (0, 0)):
            raise ValueError(f'Bản vá exe không đúng số chuỗi hoặc hash: {lang}')
        image, wait_sha = compatible_exe(image, lang, shared)
        target = result / 'exe' / lang / 'CA.exe'
        target.parent.mkdir(parents=True)
        target.write_bytes(image)
        results[lang] = dict(sha256=hashlib.sha256(image).hexdigest(), l10n_sha256=digest,
                             wait_sha256=wait_sha, literals=len(literals['strings']),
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


def player_images(lang, counts):
    return f'pha-d-{sum(counts.values())}' if lang in LANGS else 'kr'


def preflight(kr, scratch, result, fonts, runtime, art_tools, approved, counts, cert):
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
                               images=player_images(lang, counts[lang]))
    recipe = dict(base=str(base), languages=languages,
                  pack_stages=[dict(language=lang, root=str(stages[lang])) for lang in LANGS])
    linux = scratch / 'preflight-linux'
    windows = scratch / 'preflight-windows'
    build = player.build(recipe, linux, require_release_assets=True,
                         oneclick_assets=approved, codec_dir=art_tools)
    shutil.copytree(linux, windows, copy_function=os.link)
    manifest_sha = build['manifest_sha256']
    linux_bin = runtime / 'linux/debug'
    windows_bin = runtime / 'windows/x86_64-pc-windows-gnu/release'
    player.linux_runtime(dict(launcher=pin(linux_bin / 'kr-player'),
                              companion=pin(linux_bin / 'kr-prelogin'), ports=list(player.KR_PORTS)),
                         linux, manifest_sha)
    player.windows_runtime(dict(launcher=pin(windows_bin / 'kr-player.exe'),
                                companion=pin(windows_bin / 'kr-prelogin.exe'), ports=list(player.KR_PORTS),
                                server='127.0.0.1:3828', prelogin_server='127.0.0.1:3838',
                                certificate=pin(cert / 'account.der'),
                                prelogin_certificate=pin(cert / 'prelogin.der')),
                           windows, manifest_sha)
    layouts = {}
    for name, package, write, archive_name in (
        ('linux', linux, player.write_linux_archive, 'LANBoom-Linux.tar.gz'),
        ('windows', windows, lambda p, a, **_: player.write_archive(p, a), 'LANBooM_client.zip'),
    ):
        archive = scratch / archive_name
        if name == 'windows':
            player.preflight(package, require_release_assets=True)
        receipt = write(package, archive, require_release_assets=True)
        if receipt is None:
            receipt = player.preflight(package, require_release_assets=True)
        layouts[name] = dict(files=receipt['files'], ports=receipt['ports'],
                             archive_sha256=player.digest(archive))
    return dict(status='pass', require_release_assets=True, layouts=layouts, manifest_sha256=manifest_sha,
                oneclick_release_png_sha256=player.ONECLICK_PINS,
                guide_png_sha256={key: row['sha256'] for key, row in build['guide_images'].items()})


def build(out, local, kr, polish, art, vn, scratch_root=None):
    out = out.resolve()
    runs = (local / 'runs').resolve(strict=True)
    if out.parent != runs or out.exists():
        raise ValueError('--out phải là thư mục mới trực tiếp trong thư mục runs dùng chung')
    if shutil.disk_usage(out.parent).free <= 150_000_000_000:
        raise ValueError('Cần hơn 150 GB trống trước khi dựng pack')
    require_revision(polish, POLISH_REF)
    require_revision(art, ART_REF)
    print('Kiểm catalog, UI linter và codec 949x', flush=True)
    validation = python(polish / 'tools/l10n_validate.py').splitlines()[-1]
    if validation != '0 errors':
        raise ValueError('Catalog chưa qua kiểm')
    if ui_linter.lint(polish / 'l10n') != 0:
        raise ValueError('UI linter phát hiện lỗi tràn khung hoặc giãn chữ')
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
    temp_parent = runs
    if scratch_root is not None:
        temp_parent = scratch_root.resolve()
        temp_parent.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix=f'.{out.name}-', dir=temp_parent) as path:
        scratch = Path(path)
        result = scratch / 'result'
        result.mkdir()
        overrides = read_json(TOOLS / 'l10n_v5_overrides.json')
        extra_keys = overrides.get('extra_keys', {})
        catalogs, text = prepare_catalogs(polish / 'l10n', scratch, overrides=overrides)
        print('Ghép lớp sprite dự phòng và ảnh bàn giao', flush=True)
        images = render_images(polish, art, kr, vn, scratch, idf, i16)
        custom_entries = {lang: images[lang].pop('custom_keys') for lang in LANGS}
        images_review = prepare_images_review(polish / 'l10n/images_review.csv', scratch,
                                              custom_entries=custom_entries)
        for lang in LANGS:
            print(f'Dựng UTF-8 và chuyển sang 949x: {lang}', flush=True)
            utf8 = scratch / f'utf8-{lang}'
            converted = scratch / f'949x-{lang}'
            run_l10n_build(
                polish / 'tools', extra_keys,
                ['--kr', kr, '--vn', vn,
                 '--lang', lang, '--encoding', 'utf-8', '--catalog', catalogs[lang],
                 '--images', images_review,
                 '--en', polish / 'l10n/.cache/poptag-client',
                 '--allow-shape-change',
                 '--image-dir', scratch / f'image-dir-{lang}', '--out', utf8],
                scratch=scratch,
            )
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
            shutil.copyfile(kr / 'packagemap.ini', data / 'packagemap.ini')
            write_shop_categories_ini(data / 'shop_categories.ini', lang)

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
        result_atlas = verify_result_atlases(i16, idf, shared, scratch, result)

        print('Dựng CA.exe và chạy preflight phát hành offline', flush=True)
        exes = build_exes(pe, catalogs, scratch, result, local /
                          'research/codex/l1-vi-login-art-r1/payload-approved-vi/payload/languages')
        fonts = scratch / 'fonts'
        fonts.mkdir()
        for name in ('CxUni', 'CxUniBold', 'CxUniGulim', 'CxUniGulimBold'):
            folder = local / 'fonts-949x' if 'Gulim' in name else proof / 'media/vi/fonts'
            path = folder / f'{name}.fft'
            (fonts / path.name).symlink_to(path.resolve(strict=True))
        release = preflight(kr, scratch, result, fonts, proof / 'cp364-offline/build',
                            art / 'tools', approved, counts,
                            local / 'research/codex/m8-internet-package/lab-r3/payload')
        summary = dict(schema='kre-pha-d-e10-l10n-pack-v7', task='p500b', source='emu_choice',
                       status='confirmed', scope='D1 and static D2; Wine acceptance recorded separately',
                       provenance=dict(build='KR 00967', l10n_polish_95=POLISH_REF,
                                       l10n_ui_art_fix=ART_REF, pe_input_sha256=INPUT_SHA,
                                       pe_compare_sha256=OUTPUT_SHA, approved_ko_sha256=APPROVED_EXE_SHA),
                       catalog_validation=validation, codec_selftest='pass', text=text, images=images,
                       shared=dict(share_report_sha256=player.digest(report_path),
                                   idd_sha256={p.name: player.digest(p) for p in sorted(shared.glob('*.idd'))},
                                   sprite_entries_by_pack=counts, byte_identical_to_kr=identical,
                                   index_and_entry_roundtrip='pass'),
                       ui_text_limits=dict(status='pass', limits=codec.UI_TEXT_LIMITS, lengths_949x=ui),
                       exe=exes, fonts_sha256={f.name: player.digest(f) for f in sorted(fonts.iterdir())},
                       oneclick_shared='pass', result_atlas=result_atlas, preflight=release,
                       cleanup_bytes=sum(f.stat().st_size for f in scratch.rglob('*')
                                         if f.is_file() and not f.is_symlink()
                                         and not f.is_relative_to(result)))
        json_write(result / 'summary.json', summary)
        result.rename(out)
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path)
    parser.add_argument('--scratch', type=Path, help='Thư mục tạm tùy chọn để dựng pack')
    parser.add_argument('--polish', type=Path, help='Checkout nguồn sạch tại revision polish đã pin')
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
                        args.polish or boom / 'work/l10n-polish-95', checkout.parent / 'boom-re-l10n',
                        boom / 'clients/vn-116', scratch_root=args.scratch)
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
