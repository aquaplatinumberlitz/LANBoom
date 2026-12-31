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
from xml.sax.saxutils import escape as xml_escape

import pefile

if __name__ == '__main__':
    sys.dont_write_bytecode = True

import content_census
import l10n_949x as codec
import l10n_ui_linter as ui_linter
import l10n_v5_sprites as v5_sprites
import native_pe_wait_compat
from patch_wine_compare import INPUT_SHA, OUTPUT_SHA, transform
import player_package as player

TOOLS = Path(__file__).resolve().parent
LANGS = ('vi', 'en')
POLISH_REF = 'bf45c3afb2ec5ff7162972ffc12662b38c5be5cd'
ART_REF = '3eff75d0371cc4b39806981f6cade0b1396ee908'
STRING = 'ClientData/ClientString'
KNOWN_SKIPS = {
    'en': {('FxContents', 'RPG/RPG_IntroDlg_Hero_002', 'not I16 v2')},
    'vi': {('FxContents', 'RPG/RPG_IntroDlg_Hero_004', 'not I16 v2')},
}
EN_POPTAG_SKIP_OVERRIDES = {
    ('fx', 'CustomMap/Btn_confirm'),
    ('fx', 'CustomMap/Btn_popup_save'),
    ('fx', 'CustomMap/Btn_ViewBrick_on'),
    ('fx', 'CustomMap/Popup_Save_cut'),
}
SHOP_CATEGORIES = ui_linter.DEFAULT_SHOP_CATEGORIES
CATALOGS = {'vi': 'catalog.csv', 'en': 'catalog_en.csv'}
RESULT_ENTRY = 'Game/ResultImg'
APPROVED_EXE_SHA = '5fcb696d0c36c3b5e161c6a63bf03588f62aedf602eeea7b61941b07e9d40b09'
KO_WAIT_COMPAT_EXE_SHA = 'b73771ce7a3caedc04d8a53705e700158ef33344ede9e7d4a57cc235cfd2fa48'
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
            'HẠ THỦ LĨNH', 'NHIỆM VỤ+', 'THÚ', 'GÀ CON', None),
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
            'getattr(l10n_build, "PARTICLES", set()).add(" 을/를"); '
            '_en = getattr(l10n_build, "EN", None); '
            '_orig_fmt = getattr(_en, "formatting", None); '
            '(_orig_fmt is not None and setattr(_en, "formatting", lambda old, new: True '
            'if ("[업그레이드 %d/%d]" in old and new.count("%s") == 2 and "%d" not in new) '
            'else _orig_fmt(old, new))); '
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
            if lang == 'en' and overrides is not None and 'en_notes' not in fields:
                fields.append('en_notes')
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
                    elif lang_ov[row['id']] == '' and 'empty_on_purpose' not in (row.get('en_notes') or ''):
                        notes = row.get('en_notes') or ''
                        row['en_notes'] = f'{notes};empty_on_purpose' if notes else 'empty_on_purpose'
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


def overlay_v9_sprites(v9_sprites_dir, scratch, images):
    if v9_sprites_dir is None or not v9_sprites_dir.is_dir():
        return
    for lang in LANGS:
        v9_src = v9_sprites_dir / lang
        if not v9_src.is_dir():
            continue
        dst_root = scratch / f'image-dir-{lang}'
        v9_entries = {
            image_entry(f.relative_to(v9_src))
            for f in v9_src.rglob('*')
            if f.is_file() and image_entry(f.relative_to(v9_src)) is not None
        }
        for entry_rel in v9_entries:
            prior_dir = dst_root / entry_rel
            if prior_dir.is_dir():
                shutil.rmtree(prior_dir)
            prior_jpg = dst_root / f'{entry_rel}.jpg'
            if prior_jpg.is_file():
                prior_jpg.unlink()
        v9_count = 0
        for f in sorted(v9_src.rglob('*')):
            if not f.is_file() or image_entry(f.relative_to(v9_src)) is None:
                continue
            dest = dst_root / f.relative_to(v9_src)
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(f, dest)
            v9_count += 1
        images[lang]['v9_overlaid_files'] = v9_count
        images[lang]['custom_keys'] |= {tuple(e.split('/', 1)) for e in v9_entries}


def render_images(polish, art, kr, vn, scratch, idf, i16, v9_sprites_dir=None):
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
    overlay_v9_sprites(v9_sprites_dir, scratch, images)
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


HANGUL_RE = re.compile(r'[\uAC00-\uD7A3\u3131-\u318E\u1100-\u11FF]')
SAY_ATTR_RE = re.compile(r'\b(say\d\d)(\s*=\s*")([^"]*)(")')

DETAIL_DESC_EXACT = {
    '거대 골렘 (소탕)(10개 배치 제한)': ('Khổng lồ Đá (Quét sạch) (Giới hạn 10)', 'Giant Golem (Sweep) (Max 10)'),
    '거북이': ('Rùa', 'Turtle'),
    '고장난 우주선': ('Đĩa bay hỏng', 'Broken UFO'),
    '광석 운반차': ('Xe chở quặng', 'Minecart'),
    '꼬마알 (10개 배치 제한)': ('Trứng nhỏ (Giới hạn 10)', 'Baby Egg (Max 10)'),
    '납작한 딱쿵이': ('Nhím bẹp', 'Flat Spiky'),
    '니트로(탈것 강화)': ('Nitro (Tăng cường thú cưỡi)', 'Nitro (Mount Boost)'),
    '다트': ('Phi tiêu', 'Dart'),
    '대왕 거북 (소탕)(10개 배치 제한)': ('Vua Rùa (Quét sạch) (Giới hạn 10)', 'King Turtle (Sweep) (Max 10)'),
    '대왕 문어 (소탕)(10개 배치 제한)': ('Bạch tuộc chúa (Quét sạch) (Giới hạn 10)', 'King Octopus (Sweep) (Max 10)'),
    '돌돌이 아래': ('Quái lăn xuống', 'Roller Down'),
    '돌돌이 오른쪽': ('Quái lăn phải', 'Roller Right'),
    '돌돌이 왼쪽': ('Quái lăn trái', 'Roller Left'),
    '돌돌이 위': ('Quái lăn lên', 'Roller Up'),
    '드래곤': ('Rồng', 'Dragon'),
    '드릴': ('Mũi khoan', 'Drill'),
    '딱쿵이 상하이동': ('Nhím gai đi lên xuống', 'Spiky Up/Down'),
    '딱쿵이 좌우이동': ('Nhím gai đi trái phải', 'Spiky Left/Right'),
    '레일. 광석 운반차를 탑승하면 레일 위에서 매우 빠르게 이동할 수 있어요.': (
        'Đường ray. Cưỡi xe chở quặng giúp di chuyển cực nhanh trên đường ray.',
        'Rail. Ride a minecart to move super fast along the rail.',
    ),
    '레일. 광석 운반차를 탑승하면, 레일 위에서 매우 빠르게 이동할 수 있어요.': (
        'Đường ray. Cưỡi xe chở quặng giúp di chuyển cực nhanh trên đường ray.',
        'Rail. Ride a minecart to move super fast along the rail.',
    ),
    '레트로 개구리': ('Ếch cổ điển', 'Retro Frog'),
    '레트로 달팽이': ('Ốc sên cổ điển', 'Retro Snail'),
    '레트로 닭': ('Gà cổ điển', 'Retro Chicken'),
    '레트로 돼지': ('Heo cổ điển', 'Retro Pig'),
    '레트로 마우스': ('Chuột cổ điển', 'Retro Mouse'),
    '레트로 맨홀. 맨홀 위에서 물풍선이 폭발하면 맵에 설치된 다른 맨홀에서도 1칸 길이의 물줄기가 나와요.': (
        'Nắp cống cổ điển. Bóng nước nổ trên nắp cống sẽ phun tia nước dài 1 ô từ các nắp cống khác.',
        'Retro Manhole. Popping a bubble on it shoots a 1-tile water jet from all other manholes.',
    ),
    '레트로 오리': ('Vịt cổ điển', 'Retro Duck'),
    '레트로 핀블록. 물풍선이 가시에 닿으면 즉시 폭발해요': (
        'Khối gai cổ điển. Bóng nước chạm gai sẽ nổ ngay lập tức.',
        'Retro Spike Block. Water balloons pop immediately on contact.',
    ),
    '레트로 핀타일. 물풍선이 가시에 닿으면 즉시 폭발해요': (
        'Ô gai cổ điển. Bóng nước chạm gai sẽ nổ ngay lập tức.',
        'Retro Spike Tile. Water balloons pop immediately on contact.',
    ),
    '롤러 스케이트': ('Giày trượt patin', 'Roller Skates'),
    '루돌프': ('Tuần lộc', 'Rudolph'),
    '마귀(물풍선 자동 설치)': ('Quỷ (Tự động đặt bóng nước)', 'Devil (Auto-drop Balloons)'),
    '마귀(반대로 걷기)': ('Quỷ (Đi ngược hướng)', 'Devil (Reverse Controls)'),
    '맨홀. 맨홀 위에서 물풍선이 폭발하면 맵에 설치된 다른 맨홀에서도 1칸 길이의 물줄기가 나와요.': (
        'Nắp cống. Bóng nước nổ trên nắp cống sẽ phun tia nước dài 1 ô từ các nắp cống khác.',
        'Manhole. Popping a bubble on it shoots a 1-tile water jet from all other manholes.',
    ),
    '모터(탈것 강화)': ('Động cơ (Tăng cường thú cưỡi)', 'Motor (Mount Boost)'),
    '무선 물폭탄': ('Bom nước điều khiển', 'RC Water Bomb'),
    '문어': ('Bạch tuộc', 'Octopus'),
    '문워크': ('Đi lùi Moonwalk', 'Moonwalk'),
    '물약': ('Bình thuốc', 'Potion'),
    '물줄기 1x1 (10개 배치 제한)': ('Tia nước 1x1 (Giới hạn 10)', 'Water Jet 1x1 (Max 10)'),
    '물줄기 4x1 아래쪽 (10개 배치 제한)': ('Tia nước 4x1 xuống (Giới hạn 10)', 'Water Jet 4x1 Down (Max 10)'),
    '물줄기 4x1 오른쪽 (10개 배치 제한)': ('Tia nước 4x1 phải (Giới hạn 10)', 'Water Jet 4x1 Right (Max 10)'),
    '물줄기 4x1 왼쪽 (10개 배치 제한)': ('Tia nước 4x1 trái (Giới hạn 10)', 'Water Jet 4x1 Left (Max 10)'),
    '물줄기 4x1 위쪽 (10개 배치 제한)': ('Tia nước 4x1 lên (Giới hạn 10)', 'Water Jet 4x1 Up (Max 10)'),
    '물총(10발)': ('Súng nước (10 phát)', 'Water Gun (10 shots)'),
    '물총(1발)': ('Súng nước (1 phát)', 'Water Gun (1 shot)'),
    '물풍선': ('Bóng nước', 'Water Balloon'),
    '바나나 껍질(1개)': ('Vỏ chuối (1 cái)', 'Banana Peel (x1)'),
    '바나나 껍질(2개)': ('Vỏ chuối (2 cái)', 'Banana Peel (x2)'),
    '바나나 껍질(3개)': ('Vỏ chuối (3 cái)', 'Banana Peel (x3)'),
    '바나나 껍질(8개)': ('Vỏ chuối (8 cái)', 'Banana Peel (x8)'),
    '바늘': ('Kim chích', 'Needle'),
    '뱀파이어 핀타일. 물풍선이 가시에 닿으면 즉시 폭발해요': (
        'Ô gai Ma cà rồng. Bóng nước chạm gai sẽ nổ ngay lập tức.',
        'Vampire Spike Tile. Water balloons pop immediately on contact.',
    ),
    '버럭이 (소탕)': ('Quái Nóng Nảy (Quét sạch)', 'Rage Mon (Sweep)'),
    '보라 별몬 (소탕)': ('Quái Sao Tím (Quét sạch)', 'Purple Star Mon (Sweep)'),
    '본드': ('Keo dán', 'Glue'),
    '부엉이': ('Cú mèo', 'Owl'),
    '붉은 악마': ('Quỷ đỏ', 'Red Devil'),
    '붐힐 오일(탈것 강화)': ('Dầu Boom Hill (Tăng cường thú cưỡi)', 'Boomhill Oil (Mount Boost)'),
    '블랙루시 맨홀. 맨홀 위에서 물풍선이 폭발하면 맵에 설치된 다른 맨홀에서도 1칸 길이의 물줄기가 나와요.': (
        'Nắp cống Black Lucci. Bóng nước nổ trên nắp cống sẽ phun tia nước dài 1 ô từ các nắp cống khác.',
        'Black Lucci Manhole. Popping a bubble on it shoots a 1-tile water jet from all other manholes.',
    ),
    '빨간 별몬 (소탕)': ('Quái Sao Đỏ (Quét sạch)', 'Red Star Mon (Sweep)'),
    '산소통': ('Bình oxy', 'Oxygen Tank'),
    '성게. 물풍선이 가시에 닿으면 즉시 폭발. 밀기 가능': (
        'Cầu gai. Bóng nước chạm gai nổ ngay lập tức. Đẩy được.',
        'Sea Urchin. Pops water balloons on contact. Pushable.',
    ),
    '센서': ('Cảm biến', 'Sensor'),
    '스케이트': ('Giày trượt', 'Skates'),
    '스패너(탈것 강화)': ('Cờ lê (Tăng cường thú cưỡi)', 'Wrench (Mount Boost)'),
    '스페셜! 거미줄 무한 설치. (거미줄을 밟으면 잠시 느려짐)': (
        'Đặc biệt! Đặt mạng nhện vô hạn. (Giẫm vào sẽ bị chậm tạm thời)',
        'Special! Unlimited spiderwebs. (Stepping on a web briefly slows players)',
    ),
    '스페셜! 랜덤블록 (좋은 아이템 혹은 악어 몬스터)': (
        'Đặc biệt! Khối ngẫu nhiên (Vật phẩm xịn hoặc Quái Cá sấu)',
        'Special! Random Block (Good item or Crocodile monster)',
    ),
    '스페셜! 바나나껍질 무한 설치. (바나나껍질을 밟으면 벽에 닿을때까지 미끄러짐)': (
        'Đặc biệt! Đặt vỏ chuối vô hạn. (Giẫm vào sẽ trượt cho đến khi chạm tường)',
        'Special! Unlimited banana peels. (Players slide until hitting a wall)',
    ),
    '스페셜! 밟으면 깨진다. (깨진 후 3초 뒤 복구됨. 깨진 상태에서 밟으면 사망.)': (
        'Đặc biệt! Giẫm lên sẽ vỡ. (Hồi phục sau 3 giây. Giẫm lúc đang vỡ sẽ bị hạ.)',
        'Special! Breaks when stepped on. (Restores after 3s. Stepping while broken is fatal.)',
    ),
    '스페셜! 밟으면 사망': ('Đặc biệt! Giẫm lên là bị hạ', 'Special! Instant KO when stepped on'),
    '스페셜! 밟으면 승리': ('Đặc biệt! Giẫm lên là chiến thắng', 'Special! Instant Win when stepped on'),
    '스페셜! 압정 1회 설치 (물풍선이 압정에 닿으면 즉시 폭발. 압정은 물줄기에 닿으면 사라짐)': (
        'Đặc biệt! Đặt đinh ghim 1 lần (Bóng nước chạm đinh nổ ngay. Đinh biến mất khi trúng tia nước)',
        'Special! Place 1 tack (Pops balloons on contact; disappears when hit by water)',
    ),
    '스페셜! 좀비시야 (시야가 5x5로 축소)': (
        'Đặc biệt! Tầm nhìn Zombie (Thu hẹp tầm nhìn còn 5x5)',
        'Special! Zombie Vision (Shrinks vision to 5x5)',
    ),
    '스페셜! 트랩 무한 설치 (트랩에 플레이어가 닿으면 물풍선에 가둬짐)': (
        'Đặc biệt! Đặt bẫy vô hạn (Người chơi chạm bẫy sẽ bị nhốt vào bóng nước)',
        'Special! Unlimited traps (Traps players inside a water balloon on contact)',
    ),
    '스프링': ('Lò xo', 'Spring'),
    '신발': ('Giày đá bóng', 'Kick'),
    '실드': ('Khiên', 'Shield'),
    '아이돌 (소탕)': ('Quái Idol (Quét sạch)', 'Idol Mon (Sweep)'),
    '압정': ('Đinh ghim', 'Thumbtack'),
    '액체': ('Bình nước', 'Fluid'),
    '얼음총(10발)': ('Súng băng (10 phát)', 'Ice Gun (10 shots)'),
    '얼음총(1발)': ('Súng băng (1 phát)', 'Ice Gun (1 shot)'),
    '연쇄 폭발 블록. 물줄기에 닿으면 1칸의 물줄기로 폭발하는 연쇄 폭발 블록이에요. 근처에 다른 폭발 블록이 있다면 이어서 연쇄 폭발해요.': (
        'Khối nổ liên hoàn. Trúng tia nước sẽ nổ tia 1 ô và kích nổ dây chuyền các khối nổ gần đó.',
        'Chain Bomb Block. Explodes with a 1-tile jet when hit and triggers nearby bomb blocks.',
    ),
    '우주선': ('Đĩa bay', 'UFO'),
    '울트라 물풍선': ('Siêu bóng nước', 'Ultra Balloon'),
    '워터미사일 아래 (10개 배치 제한)': ('Tên lửa nước xuống (Giới hạn 10)', 'Water Missile Down (Max 10)'),
    '워터미사일 오른쪽 (10개 배치 제한)': ('Tên lửa nước phải (Giới hạn 10)', 'Water Missile Right (Max 10)'),
    '워터미사일 왼쪽 (10개 배치 제한)': ('Tên lửa nước trái (Giới hạn 10)', 'Water Missile Left (Max 10)'),
    '워터미사일 위쪽 (10개 배치 제한)': ('Tên lửa nước lên (Giới hạn 10)', 'Water Missile Up (Max 10)'),
    '워터미사일 추격 (10개 배치 제한)': ('Tên lửa nước đuổi theo (Giới hạn 10)', 'Homing Water Missile (Max 10)'),
    '유령': ('Hồn ma', 'Ghost'),
    '작살 (사용 시 플레이어가 바라보는 방향의 가장 가까운 벽에 작살 설치 후 설치된 위치로 빠르게 이동)': (
        'Lao móc (Bắn vào bức tường gần nhất phía trước và kéo người chơi lao nhanh tới đó)',
        'Harpoon (Latches onto the nearest wall ahead and pulls the player rapidly to it)',
    ),
    '작은 스노우몬 (소탕)': ('Quái Tuyết nhỏ (Quét sạch)', 'Small Snowmon (Sweep)'),
    '장갑': ('Găng tay ném', 'Glove'),
    '전체 실드': ('Khiên toàn đội', 'Team Shield'),
    '조이스틱': ('Tay cầm điều khiển', 'Joystick'),
    '주유소 (카트 연료 충전)': ('Trạm xăng (Nạp nhiên liệu xe)', 'Gas Station (Refuels Kart)'),
    '쫄쫄이 (소탕)': ('Quái Tay Sai (Quét sạch)', 'Minion (Sweep)'),
    '초록 악마': ('Quỷ xanh', 'Green Devil'),
    '치킨통': ('Xô gà rán', 'Chicken Bucket'),
    '쿠키 스케이트': ('Giày trượt bánh quy', 'Cookie Skates'),
    '큰 스노우몬 (소탕)': ('Quái Tuyết lớn (Quét sạch)', 'Big Snowmon (Sweep)'),
    '탱크': ('Xe tăng', 'Tank'),
    '토끼': ('Thỏ', 'Rabbit'),
    '통조림(탈것 강화)': ('Đồ hộp (Tăng cường thú cưỡi)', 'Canned Food (Mount Boost)'),
    '투명 물풍선': ('Bóng nước tàng hình', 'Invisible Balloon'),
    '투시경': ('Kính nhìn xuyên', 'X-Ray Glasses'),
    '트랩': ('Bẫy', 'Trap'),
    '푸다닥 악어 (소탕)': ('Cá sấu (Quét sạch)', 'Crocodile (Sweep)'),
    '핀블록. 물풍선이 가시에 닿으면 즉시 폭발해요': (
        'Khối gai. Bóng nước chạm gai sẽ nổ ngay lập tức.',
        'Spike Block. Water balloons pop immediately on contact.',
    ),
    '핀타일. 물풍선이 가시에 닿으면 즉시 폭발해요': (
        'Ô gai. Bóng nước chạm gai sẽ nổ ngay lập tức.',
        'Spike Tile. Water balloons pop immediately on contact.',
    ),
    '해적 문어': ('Bạch tuộc hải tặc', 'Pirate Octopus'),
    '해적거북이': ('Rùa hải tặc', 'Pirate Turtle'),
    '황제 펭귄 (소탕)(10개 배치 제한)': ('Chim cánh cụt vua (Quét sạch) (Giới hạn 10)', 'Emperor Penguin (Sweep) (Max 10)'),
}

DIRS_KO = {
    '위쪽': ('lên', 'Up'),
    '아래쪽': ('xuống', 'Down'),
    '왼쪽': ('trái', 'Left'),
    '오른쪽': ('phải', 'Right'),
}
TEAMS_KO = {
    '빨간팀': ('Đội Đỏ', 'Red Team'),
    '파란팀': ('Đội Xanh', 'Blue Team'),
    '초록팀': ('Đội Lá', 'Green Team'),
    '보라팀': ('Đội Tím', 'Purple Team'),
}


def translate_detail_desc(ko: str, lang: str) -> str:
    idx = 0 if lang == 'vi' else 1
    if ko in DETAIL_DESC_EXACT:
        return DETAIL_DESC_EXACT[ko][idx]
    m = re.fullmatch(r'스페셜! (\d+)번 부활 가능 \(부서지면 부활 횟수도 차감\. 여러 개를 설치해도 최대 부활 횟수만 적용\)', ko)
    if m:
        n = m.group(1)
        return (f'Đặc biệt! Hồi sinh {n} lần (Bị phá sẽ trừ lượt hồi sinh. Đặt nhiều ô cũng chỉ tính mức tối đa)'
                if lang == 'vi' else
                f'Special! Revive {n}x (Breaking reduces revives. Multiple tiles only apply max count)')
    m = re.fullmatch(r'스페셜! 게임 시작 (\d+)초 후 파괴되는 블록', ko)
    if m:
        n = m.group(1)
        return (f'Đặc biệt! Khối tự vỡ sau {n} giây từ lúc bắt đầu'
                if lang == 'vi' else
                f'Special! Block breaks {n}s after game start')
    m = re.fullmatch(r'스페셜! 단단한 블록을 게임 시작 (\d+)초 후 생성 \(블록이 생성될때 타일 위에 서있으면 사망\)', ko)
    if m:
        n = m.group(1)
        return (f'Đặc biệt! Tạo khối cứng sau {n} giây (Đứng trên ô lúc khối xuất hiện sẽ bị hạ)'
                if lang == 'vi' else
                f'Special! Spawns solid block after {n}s (Standing on tile when spawned is fatal)')
    m = re.fullmatch(r'스페셜! 밟는 동안 이동 방향 (위쪽|아래쪽|왼쪽|오른쪽) 고정', ko)
    if m:
        d = DIRS_KO[m.group(1)][idx]
        return (f'Đặc biệt! Cố định hướng đi {d} khi đang giẫm'
                if lang == 'vi' else
                f'Special! Locks movement {d} while stepped on')
    m = re.fullmatch(r'스페셜! (빨간팀|파란팀|초록팀|보라팀) 무한부활\. \(체력(\d+), 부서지면 기능 상실\)', ko)
    if m:
        t = TEAMS_KO[m.group(1)][idx]
        hp = m.group(2)
        return (f'Đặc biệt! {t} hồi sinh vô hạn. (HP {hp}, vỡ là mất tác dụng)'
                if lang == 'vi' else
                f'Special! {t} infinite revive. (HP {hp}, lost if destroyed)')
    m = re.fullmatch(r'스페셜! (빨간팀|파란팀|초록팀|보라팀)이 오래 밟으면 \1 승리', ko)
    if m:
        t = TEAMS_KO[m.group(1)][idx]
        return (f'Đặc biệt! {t} đứng giữ đủ lâu sẽ thắng'
                if lang == 'vi' else
                f'Special! {t} wins by holding this tile')
    m = re.fullmatch(r'스페셜! 유령 (\d+)초 마다 반복 생성 \(플레이어가 유령에 닿으면 사망\.\s*유령은 벽을 통과하지 못함\)', ko)
    if m:
        n = m.group(1)
        return (f'Đặc biệt! Tạo Hồn ma mỗi {n} giây (Chạm ma sẽ bị hạ. Ma không xuyên tường)'
                if lang == 'vi' else
                f'Special! Spawns Ghost every {n}s (Touching ghost is fatal; cannot pass walls)')
    m = re.fullmatch(r'(뱀파이어 )?컨베이어 벨트 \((위쪽|아래쪽|왼쪽|오른쪽) -?> (위쪽|아래쪽|왼쪽|오른쪽) 이동, 속도(\d+)\)', ko)
    if m:
        vamp = ('Ma cà rồng ' if lang == 'vi' else 'Vampire ') if m.group(1) else ''
        d1 = DIRS_KO[m.group(2)][idx]
        d2 = DIRS_KO[m.group(3)][idx]
        sp = m.group(4)
        return (f'Băng chuyền {vamp}({d1} -> {d2}, tốc độ {sp})'
                if lang == 'vi' else
                f'{vamp}Conveyor Belt ({d1} -> {d2}, Speed {sp})')
    raise ValueError(f'Unmapped CustomTileList DetailDesc: {ko!r}')


def xml_unescape(s: str) -> str:
    return (s.replace('&lt;', '<').replace('&gt;', '>').replace('&quot;', '"')
            .replace('&apos;', "'").replace('&#10;', '\n').replace('&#13;', '\r').replace('&amp;', '&'))


def strip_hangul_comments(text: str, strip_hash=True) -> str:
    text = re.sub(r'<!--.*?-->', '', text, flags=re.S)
    if not strip_hash:
        return text
    out_lines = []
    for ln in text.splitlines(keepends=True):
        s = ln.lstrip()
        if (s.startswith('#') or s.startswith('!!')) and HANGUL_RE.search(s):
            continue
        if '#' in ln and HANGUL_RE.search(ln[ln.index('#'):]):
            idx_h = ln.index('#')
            if '"' not in ln[idx_h:]:
                eol = '\r\n' if ln.endswith('\r\n') else ('\n' if ln.endswith('\n') else '')
                ln = ln[:idx_h].rstrip(' \t\r\n') + eol
        out_lines.append(ln)
    return ''.join(out_lines)


def map_tail_offset(buf: bytes) -> int:
    version, _, _, width, height = struct.unpack_from('<5i', buf, 0)
    block8 = struct.unpack_from('<8i', buf, 20)
    off = 80 + 8 * block8[0]
    rects = struct.unpack_from('<i', buf, off)[0]
    off += 4 + 16 * rects
    cell = 2 if version == 1000 else 3
    off += width * height * cell * 4
    drops = struct.unpack_from('<i', buf, off)[0]
    off += 4
    for _ in range(drops):
        ln = struct.unpack_from('<I', buf, off)[0]
        off += 4 + ln + 4
    _, placements = struct.unpack_from('<2i', buf, off)
    off += 8
    for _ in range(placements):
        ln = struct.unpack_from('<I', buf, off)[0]
        off += 4 + ln + 3
    return off


def build_extra_ssds(kr: Path, cat: dict[str, str], lang: str) -> dict[str, bytes]:
    out = {}
    orig_ch = (kr / 'channel2_001.ssd').read_bytes()
    raw_ch = codec.ssi_read(orig_ch)
    n_ch = struct.unpack_from('<H', raw_ch, 0)[0]
    pos = 2
    buf = bytearray(raw_ch[:2])
    for i in range(n_ch):
        old_b, pos = codec.lstr(raw_ch, pos)
        old_s = old_b.decode('cp949')
        val = cat.get(f'channel2_001.ssd:{i}') or old_s
        if HANGUL_RE.search(val):
            raise ValueError(f'{lang}: channel2_001.ssd:{i} còn Hangul: {val!r}')
        buf += codec.packed(codec.encode(val))
        buf += raw_ch[pos:pos + 27]
        pos += 27
    if pos != len(raw_ch):
        raise ValueError('channel2_001.ssd: dư dữ liệu')
    out['channel2_001.ssd'] = codec.ssi_write(orig_ch, bytes(buf))

    orig_sp = (kr / 'spcc.ssd').read_bytes()
    raw_sp = codec.ssi_read(orig_sp)
    n_sp = struct.unpack_from('<H', raw_sp, 0)[0]
    pos = 2
    buf = bytearray(raw_sp[:2])
    for i in range(n_sp):
        old_b, pos = codec.lstr(raw_sp, pos)
        old_s = old_b.decode('cp949')
        val = cat.get(f'spcc.ssd:{i}') or old_s
        if HANGUL_RE.search(val):
            raise ValueError(f'{lang}: spcc.ssd:{i} còn Hangul: {val!r}')
        buf += codec.packed(codec.encode(val))
    buf += raw_sp[pos:]
    out['spcc.ssd'] = codec.ssi_write(orig_sp, bytes(buf))

    orig_ms = (kr / 'multisvr.ssd').read_bytes()
    raw_ms = codec.ssi_read(orig_ms)
    srv_cnt = raw_ms[0]
    pos = 1
    buf = bytearray(raw_ms[:1])
    for _ in range(srv_cnt * 3):
        lstr_off = pos
        old_b, pos = codec.lstr(raw_ms, pos)
        old_s = old_b.decode('cp949')
        key = f'multisvr.ssd:{lstr_off}'
        val = cat[key] if key in cat else old_s
        if HANGUL_RE.search(val):
            raise ValueError(f'{lang}: {key} còn Hangul: {val!r}')
        buf += codec.packed(codec.encode(val))
    buf += raw_ms[pos:]
    out['multisvr.ssd'] = codec.ssi_write(orig_ms, bytes(buf))
    return out


def build_pack_text_entries(idf, kr: Path, cat: dict[str, str], lang: str) -> dict[str, list[tuple[str, bytes]]]:
    repl: dict[str, list[tuple[str, bytes]]] = {}
    _idx_cache = {}

    def kr_entries(pack: str):
        if pack not in _idx_cache:
            _idx_cache[pack] = read_index(idf, kr / f'{pack}.idx')
        return _idx_cache[pack]

    def read_kr_blob(pack: str, entry_tup):
        with (kr / f'{pack}.idd').open('rb') as f:
            return idf.unpack_entry(entry_tup[0], read_blob(f, entry_tup), entry_tup[3], entry_tup[4])

    tpl_say_ov = {
        '할퀸다!': ('Cào nè!', 'Scratch!'),
        '밟혀죽는구나!!!': ('Bị giẫm bẹp rồi!!!', 'Got squashed!!!'),
        '밟으면 죽는다!!!!': ('Giẫm vào là tiêu!!!!', 'Step on them to crush!!!!'),
    }
    for e in kr_entries('FxMap'):
        name = e[0]
        if name.startswith('Map/'):
            blob = read_kr_blob('FxMap', e)
            if b'<mapscript' not in blob:
                continue
            off = map_tail_offset(blob)
            pos = off
            tail_blobs = []
            while pos < len(blob):
                ln = struct.unpack_from('<i', blob, pos)[0]
                pos += 4
                tail_blobs.append(blob[pos:pos + ln])
                pos += ln
            if pos != len(blob):
                raise ValueError(f'FxMap:{name}: sai cấu trúc đuôi map')
            changed = False
            new_tails = []
            for tb in tail_blobs:
                if b'<mapscript' not in tb:
                    new_tails.append(tb)
                    continue
                has_nul = tb.endswith(b'\x00')
                body_b = tb[:-1] if has_nul else tb
                txt = body_b.decode('cp949')
                if not HANGUL_RE.search(txt):
                    new_tails.append(tb)
                    continue
                no_xml_cmt = re.sub(r'<!--.*?-->', '', txt, flags=re.S)
                expected_says = sum(1 for _ in SAY_ATTR_RE.finditer(no_xml_cmt))
                txt_clean = strip_hangul_comments(txt, strip_hash=True)
                say_idx = [0]

                def repl_say(m):
                    j = say_idx[0]
                    say_idx[0] += 1
                    attr, mid, val, q2 = m.groups()
                    if not HANGUL_RE.search(val):
                        return m.group(0)
                    cid = f'FxMap:{name}:{attr}#{j}'
                    tr = (cat.get(cid) or val).replace('"', "'")
                    if HANGUL_RE.search(tr):
                        raise ValueError(f'{lang}: {cid} còn Hangul: {tr!r}')
                    return f'{attr}{mid}{tr}{q2}'

                txt_new = SAY_ATTR_RE.sub(repl_say, txt_clean)
                if say_idx[0] != expected_says:
                    raise ValueError(f'FxMap:{name}: lệch chỉ số sayNN ({say_idx[0]} != {expected_says})')
                enc_b = codec.encode(txt_new) + (b'\x00' if has_nul else b'')
                if enc_b != tb:
                    changed = True
                new_tails.append(enc_b)
            if changed:
                rebuilt = blob[:off] + b''.join(struct.pack('<i', len(t)) + t for t in new_tails)
                if content_census.parse_map(rebuilt)['parse'] != 'exact':
                    raise ValueError(f'FxMap:{name}: kiểm parse_map thất bại')
                repl.setdefault('FxMap', []).append((name, rebuilt))

        elif name.startswith('MapScriptTemplate/'):
            blob = read_kr_blob('FxMap', e)
            txt = blob[4:].decode('cp949')
            if not HANGUL_RE.search(txt):
                continue
            txt_new = strip_hangul_comments(txt, strip_hash=True)
            for ko_s, (vi_s, en_s) in tpl_say_ov.items():
                txt_new = txt_new.replace(f'"{ko_s}"', f'"{vi_s if lang == "vi" else en_s}"')
            if HANGUL_RE.search(txt_new):
                raise ValueError(f'{lang}: FxMap:{name} còn Hangul')
            enc_b = codec.encode(txt_new)
            repl.setdefault('FxMap', []).append((name, struct.pack('<I', len(enc_b)) + enc_b))

    for e in kr_entries('fx'):
        name = e[0]
        if name.startswith('CustomMap/'):
            blob = read_kr_blob('fx', e)
            if len(blob) < 4 or struct.unpack_from('<I', blob, 0)[0] != len(blob) - 4:
                continue
            try:
                txt = blob[4:].decode('utf-8')
            except UnicodeDecodeError:
                continue
            if not HANGUL_RE.search(txt):
                continue
            txt_clean = re.sub(r'<!--.*?-->', '', txt, flags=re.S).replace('/>ㄴ', '/>')
            idx_counter = [0]

            def repl_cm(m):
                j = idx_counter[0]
                idx_counter[0] += 1
                attr, eq_q, raw_val, q2 = m.groups()
                if not HANGUL_RE.search(raw_val):
                    return m.group(0)
                cid = f'fx:{name}:{attr}#{j}'
                tr = cat.get(cid) or xml_unescape(raw_val)
                return f'{attr}{eq_q}{xml_escape(tr, {chr(34): "&quot;", chr(39): "&apos;", chr(10): "&#10;"})}{q2}'

            txt_new = re.sub(r'\b(Desc|Name|Title)(=")([^"]*)(")', repl_cm, txt_clean)
            if name == 'CustomMap/CustomTileList':
                def repl_dd(m):
                    eq_q, raw_val, q2 = m.groups()
                    if not HANGUL_RE.search(raw_val):
                        return m.group(0)
                    tr = translate_detail_desc(xml_unescape(raw_val), lang)
                    return f'DetailDesc{eq_q}{xml_escape(tr, {chr(34): "&quot;", chr(39): "&apos;"})}{q2}'
                txt_new = re.sub(r'\bDetailDesc(=")([^"]*)(")', repl_dd, txt_new)
            if HANGUL_RE.search(txt_new):
                raise ValueError(f'{lang}: fx:{name} còn Hangul')
            ElementTree.fromstring(txt_new)
            enc_b = txt_new.encode('utf-8')
            repl.setdefault('fx', []).append((name, struct.pack('<I', len(enc_b)) + enc_b))

        elif name in ('ObjectTable/SpeakerTable', 'MotionBlur/MotionBlurTable',
                      'Pet/PetTable', 'Pet/PetRandomTable'):
            blob = read_kr_blob('fx', e)
            txt = blob[4:].decode('utf-8')
            if not HANGUL_RE.search(txt):
                continue
            txt_new = re.sub(r'<!--.*?-->', '', txt, flags=re.S)
            txt_new = re.sub(r'<Comment\b[^>]*>.*?</Comment>', '', txt_new, flags=re.S)
            txt_new = re.sub(r'(<(?:Author|LastAuthor)>)(.*?)(</(?:Author|LastAuthor)>)', r'\1Nexon\3', txt_new)
            txt_new = txt_new.replace('맑은 고딕', 'Malgun Gothic').replace('돋움', 'Dotum').replace('굴림', 'Gulim')
            if name == 'ObjectTable/SpeakerTable':
                def repl_row(rm):
                    row_xml = rm.group(0)
                    datas = list(re.finditer(r'(<Data[^>]*>)(.*?)(</Data>)', row_xml, re.S))
                    if len(datas) >= 2:
                        row_id = xml_unescape(datas[0].group(2)).strip()
                        ko_val = xml_unescape(datas[1].group(2))
                        if HANGUL_RE.search(ko_val):
                            cid = f'fx:ObjectTable/SpeakerTable:{row_id}'
                            tr = cat.get(cid) or ko_val
                            esc_tr = xml_escape(tr, {'"': '&quot;', "'": '&apos;'})
                            d1 = datas[1]
                            row_xml = row_xml[:d1.start(2)] + esc_tr + row_xml[d1.end(2):]
                    return row_xml
                txt_new = re.sub(r'<Row\b[^>]*>.*?</Row>', repl_row, txt_new, flags=re.S)
                txt_new = txt_new.replace('>/랫서<', '>/gaudo<' if lang == 'vi' else '>/redpanda<')
                txt_new = re.sub(r'ss:Name="[^"]*"', 'ss:Name="SpeakerTable"', txt_new)
            else:
                def strip_note_data(dm):
                    open_tag, inner, close_tag = dm.groups()
                    return f'{open_tag}{close_tag}' if HANGUL_RE.search(inner) else dm.group(0)
                txt_new = re.sub(r'(<(?:ss:)?Data\b[^>]*>)(.*?)(</(?:ss:)?Data>)', strip_note_data, txt_new, flags=re.S)
                txt_new = re.sub(r'ss:Name="[^"]*[\uAC00-\uD7A3][^"]*"', 'ss:Name="Sheet1"', txt_new)
            if HANGUL_RE.search(txt_new):
                raise ValueError(f'{lang}: fx:{name} còn Hangul')
            ElementTree.fromstring(txt_new)
            enc_b = txt_new.encode('utf-8')
            repl.setdefault('fx', []).append((name, struct.pack('<I', len(enc_b)) + enc_b))

    for e in kr_entries('FxDesktop'):
        name = e[0]
        if name.startswith('Quest/c'):
            blob = read_kr_blob('FxDesktop', e)
            lines = blob.decode('cp949').splitlines(keepends=True)
            out_lines = []
            for idx_ln, line in enumerate(lines, 1):
                eol = '\r\n' if line.endswith('\r\n') else ('\n' if line.endswith('\n') else '')
                body = line[:-len(eol)] if eol else line
                cid = f'FxDesktop:{name}:{idx_ln}'
                tr_val = cat.get(cid)

                def repl_lua_lit(m):
                    lit = m.group(1)
                    if not HANGUL_RE.search(lit) or '--' in body[:m.start()]:
                        return m.group(0)
                    if tr_val is None:
                        raise ValueError(f'{lang}: thiếu chuỗi Lua {cid}')
                    safe = tr_val.replace('\\', '\\\\').replace('"', '\\"').replace('\r', '').replace('\n', '\\n')
                    return f'"{safe}"'

                new_body = re.sub(r'"((?:[^"\\]|\\.)*)"', repl_lua_lit, body)
                in_q = False
                esc = False
                cmt_at = None
                for ci, ch in enumerate(new_body):
                    if esc:
                        esc = False
                        continue
                    if ch == '\\' and in_q:
                        esc = True
                        continue
                    if ch == '"':
                        in_q = not in_q
                    elif not in_q and new_body[ci:ci + 2] == '--':
                        cmt_at = ci
                        break
                if cmt_at is not None and HANGUL_RE.search(new_body[cmt_at:]):
                    new_body = new_body[:cmt_at].rstrip(' \t')
                if new_body.count('"') % 2 != 0 and '--' not in new_body:
                    raise ValueError(f'{lang}: lệch dấu nháy Lua tại {name}:{idx_ln}')
                if HANGUL_RE.search(new_body):
                    raise ValueError(f'{lang}: Lua {name}:{idx_ln} còn Hangul')
                out_lines.append(new_body + eol)
            repl.setdefault('FxDesktop', []).append((name, codec.encode(''.join(out_lines))))

        elif name == 'Help/Help':
            blob = read_kr_blob('FxDesktop', e)
            parts = blob.decode('cp949').split('\r\n')
            new_parts = [cat.get(f'FxDesktop:Help/Help:{i}') or ln if HANGUL_RE.search(ln) else ln
                         for i, ln in enumerate(parts)]
            joined = '\r\n'.join(new_parts)
            if HANGUL_RE.search(joined):
                raise ValueError(f'{lang}: FxDesktop:Help/Help còn Hangul')
            repl.setdefault('FxDesktop', []).append((name, codec.encode(joined)))

        elif name in ('NoticeImg/Contract', 'NoticeImg/Notice2PW'):
            tr = cat.get(f'FxDesktop:{name}')
            if not tr or HANGUL_RE.search(tr):
                raise ValueError(f'{lang}: FxDesktop:{name} thiếu hoặc còn Hangul')
            norm_tr = tr.replace('\r\n', '\n').replace('\n', '\r\n')
            repl.setdefault('FxDesktop', []).append((name, codec.encode(norm_tr)))

        elif name in ('ClientData/StageClearEventNpc', 'ClientData/StageClearEventNpcBoss'):
            blob = read_kr_blob('FxDesktop', e)
            txt = strip_hangul_comments(blob[4:].decode('cp949'), strip_hash=True)
            if HANGUL_RE.search(txt):
                raise ValueError(f'{lang}: FxDesktop:{name} còn Hangul')
            ElementTree.fromstring(txt)
            enc_b = codec.encode(txt)
            repl.setdefault('FxDesktop', []).append((name, struct.pack('<I', len(enc_b)) + enc_b))

    for e in kr_entries('FxStage'):
        if e[0] == 'StageCredit/Credit':
            blob = read_kr_blob('FxStage', e)
            parts = blob.decode('cp949').split('\r\n')
            new_parts = []
            for i, ln in enumerate(parts):
                if HANGUL_RE.search(ln):
                    lead = ln[:len(ln) - len(ln.lstrip())]
                    trail = ln[len(ln.rstrip()):]
                    tr = cat.get(f'FxStage:StageCredit/Credit:{i}') or ln.strip()
                    ln = lead + tr + trail
                new_parts.append(ln)
            joined = '\r\n'.join(new_parts)
            if HANGUL_RE.search(joined):
                raise ValueError(f'{lang}: FxStage:StageCredit/Credit còn Hangul')
            repl.setdefault('FxStage', []).append(('StageCredit/Credit', codec.encode(joined)))

    for e in kr_entries('FxContents'):
        name = e[0]
        if name in ('SandBox/GadgetTable', 'RPG/SkillTable', 'RPG/SnowBallSkillTable', 'RPG/ZzolmanSkillTable'):
            blob = read_kr_blob('FxContents', e)
            txt = strip_hangul_comments(blob[4:].decode('cp949'), strip_hash=True)
            if HANGUL_RE.search(txt):
                raise ValueError(f'{lang}: FxContents:{name} còn Hangul')
            ElementTree.fromstring(txt)
            enc_b = codec.encode(txt)
            repl.setdefault('FxContents', []).append((name, struct.pack('<I', len(enc_b)) + enc_b))

    return repl


def append_pack_entries(idf, kr_root: Path, converted_dir: Path, pack: str,
                        replacements: list[tuple[str, bytes]]) -> None:
    if not replacements:
        return
    idx_path = converted_dir / f'{pack}.idx'
    idd_path = converted_dir / f'{pack}.idd'
    if not idx_path.is_file():
        shutil.copyfile(kr_root / f'{pack}.idx', idx_path)
        shutil.copyfile(kr_root / f'{pack}.idd', idd_path)
    cipher = idx_path.read_bytes()
    key = int.from_bytes(cipher[:4], 'little')
    plain = bytearray(idf.decrypt_idx(cipher, key))
    version, entries, end = idf.parse_idx(plain)
    if version is None or end != len(plain):
        raise ValueError(f'Index không hợp lệ: {idx_path}')
    repl_map = dict(replacements)
    cur_size = idd_path.stat().st_size
    p = 12
    with idd_path.open('ab') as idd_stream:
        for name, _, _, ekey, crc in entries:
            n = struct.unpack_from('<i', plain, p)[0]
            p += 4 + n
            if name in repl_map:
                blob = repl_map.pop(name)
                new_crc = idf._crc32(ekey, blob) if (ekey and crc not in (0, 1)) else crc
                raw = idf.encrypt_entry(blob, ekey) if ekey else blob
                if idf.unpack_entry(name, raw, ekey, new_crc) != blob:
                    raise ValueError(f'Kiểm khứ hồi entry thất bại: {pack}/{name}')
                struct.pack_into('<IIII', plain, p, cur_size, len(raw), ekey, new_crc)
                idd_stream.write(raw)
                cur_size += len(raw)
            p += 16
    if repl_map:
        raise ValueError(f'{pack}: không tìm thấy entry trong index: {sorted(repl_map)[:5]}')
    idx_path.write_bytes(codec.encrypt_idx(bytes(plain), key))


def verify_pack_text_blob(name: str, blob: bytes) -> None:
    if name.startswith('Map/'):
        if content_census.parse_map(blob)['parse'] != 'exact':
            raise ValueError(f'Map hỏng sau khi nối: {name}')
        return
    if name.startswith(('CustomMap/', 'ObjectTable/', 'MotionBlur/', 'Pet/')):
        if int.from_bytes(blob[:4], 'little') != len(blob) - 4:
            raise ValueError(f'XML UTF-8 sai chiều dài: {name}')
        txt = blob[4:].decode('utf-8')
        if HANGUL_RE.search(txt):
            raise ValueError(f'XML UTF-8 còn Hangul: {name}')
        ElementTree.fromstring(txt)
        return
    if name in ('Help/Help', 'NoticeImg/Contract', 'NoticeImg/Notice2PW', 'StageCredit/Credit') or name.startswith('Quest/c'):
        txt = codec.decode(blob)
        if HANGUL_RE.search(txt):
            raise ValueError(f'Entry văn bản 949x còn Hangul: {name}')
        return
    if int.from_bytes(blob[:4], 'little') != len(blob) - 4:
        raise ValueError(f'Entry XML 949x sai chiều dài: {name}')
    txt = codec.decode(blob[4:])
    if HANGUL_RE.search(txt):
        raise ValueError(f'Entry XML 949x còn Hangul: {name}')
    if not name.startswith('MapScriptTemplate/'):
        ElementTree.fromstring(txt)


def verify_index_entries(idf, base, standalone, joined, original, build, shared, tail,
                         classify_image, text_entries=()):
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
        elif name in text_entries:
            verify_pack_text_blob(name, blob)
            counts['text'] += 1
        else:
            classify_image(blob)
            counts['sprites'] += 1
            if raw == read_blob(original, kr):
                counts['identical'] += 1
    return counts


def verify_shared(idf, classify_image, kr, scratch, shared, report, text_by_lang_pack=None):
    counts = {lang: {} for lang in ('ko', *LANGS)}
    text_counts = {lang: {} for lang in ('ko', *LANGS)}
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
        text_counts['ko'][stem] = 0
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
                extra_texts = (text_by_lang_pack or {}).get(lang, {}).get(stem, set())
                expected_text = int(stem == 'FxDesktop') + len(extra_texts)
                if separate_index.exists():
                    if (build / idd).stat().st_size != ksize + row['bytes']:
                        raise ValueError(f'Đuôi pack sai kích thước: {lang}/{idd}')
                    with (build / idd).open('rb') as standalone:
                        changes = verify_index_entries(
                            idf, base, read_index(idf, separate_index), index, original, standalone,
                            joined, dict(kr_bytes=ksize, delta=start - ksize, end=end),
                            classify_image, text_entries=extra_texts)
                elif index == base and not row['bytes']:
                    changes = Counter()
                else:
                    raise ValueError(f'Index bản dịch thiếu: {lang}/{idx}')
                if (changes['sprites'] + changes['text'] != row['moved_entries']
                        or changes['text'] != expected_text):
                    raise ValueError(f'Số entry nối sai: {lang}/{idd}')
                counts[lang][stem] = changes['sprites']
                text_counts[lang][stem] = changes['text']
                if changes['identical']:
                    identical[lang][stem] = changes['identical']
                start = end
        if start != total:
            raise ValueError(f'Đuôi pack không chứa đúng số byte: {idd}')
        for lang in counts:
            if player.digest(shared / lang / idx) != report['index_sha256'][lang][idx]:
                raise ValueError(f'Share report sai hash: {lang}/{idx}')
    return counts, identical, text_counts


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
    # 0x010fe517 (`je +0x3e` after `0x00c1b690`): NOP so LastSelectedId00 saves the typed
    # Login ID (`this+0x2064`) instead of overwriting it with the S->C 4 display_name.
    replace_exe_bytes(image, 0xcfe517, '743e', '9090', 'LOGIN-ID-SAVE')
    pe = pefile.PE(data=patched, fast_load=True)
    rva = 0x112aab8 - pe.OPTIONAL_HEADER.ImageBase
    section = pe.get_section_by_rva(rva)
    if section is None or pe.get_offset_from_rva(rva) != 0xd2aab8:
        raise ValueError('C4-PLAZA-ASSETS: ánh xạ PE không khớp')
    replace_exe_bytes(image, 0xd2aab8, 'c780cc67000001000000', 'c780cc67000000000000',
                      'C4-PLAZA-ASSETS')
    # WDA-LSTRCATA: CWDAAgent::UnpackPak (0x013B54E0..0x013B5A0E) calls IAT slot
    # 0x016EA174 (kernel32.dll!lstrcatA) to build ".idx"/".idd"/".pak" paths, which
    # build_wine_copy.py left pointing to .repair ud2 trap 0x022617B8. Place an
    # inline 45-byte Win32 stdcall lstrcatA stub in .m8wait + 0x20 and redirect IAT.
    m8wait, = [sec for sec in pe.sections if sec.Name.rstrip(b'\0') == b'.m8wait']
    lstrcat_stub = bytes.fromhex(
        '57568b7c240c89fa8b74241085ff741685f67412803f00740347ebf8'
        '8a068807464784c075f689d05e5fc20800'
    )
    stub_rel = 0x20
    if m8wait.Misc_VirtualSize > stub_rel or stub_rel + len(lstrcat_stub) > m8wait.SizeOfRawData:
        raise ValueError('WDA-LSTRCATA: không đủ vùng trống trong .m8wait')
    stub_file_off = m8wait.PointerToRawData + stub_rel
    if image[stub_file_off:stub_file_off + len(lstrcat_stub)] != bytes(len(lstrcat_stub)):
        raise ValueError('WDA-LSTRCATA: vùng .m8wait + 0x20 không rỗng')
    image[stub_file_off:stub_file_off + len(lstrcat_stub)] = lstrcat_stub
    vsize_off = m8wait.get_field_absolute_offset('Misc_VirtualSize')
    image[vsize_off:vsize_off + 4] = struct.pack('<I', stub_rel + len(lstrcat_stub))
    iat_off = pe.get_offset_from_rva(0x016EA174 - pe.OPTIONAL_HEADER.ImageBase)
    replace_exe_bytes(
        image,
        iat_off,
        'b8172602',
        struct.pack('<I', pe.OPTIONAL_HEADER.ImageBase + m8wait.VirtualAddress + stub_rel).hex(),
        'WDA-LSTRCATA',
    )
    char_off = pe.FILE_HEADER.get_field_absolute_offset('Characteristics')
    replace_exe_bytes(image, char_off, '0301', '2301', 'R47-LAA')
    # UI-BTN-NO-WHITE-FLASH: CUIButton::OnRender (0x01508238 / 0x01508551) replaces
    # the entire button sprite (e.g. 193x57 PRE_Bt_Start) with an opaque solid-white
    # silhouette ([0x01A8AB40] = RGB(255,255,255)) on phase-1 strobe ticks (tick % 4 == 0).
    # Jump unconditionally to the normal sprite draw path while keeping phase-2 tooltips intact.
    for btn_va, expected_off, old_hex, new_hex in (
        (0x01508238, 0x1108238, '751d', 'eb1d'),
        (0x01508551, 0x1108551, '0f85b3000000', 'e9b400000090'),
    ):
        btn_rva = btn_va - pe.OPTIONAL_HEADER.ImageBase
        if pe.get_section_by_rva(btn_rva) is None or pe.get_offset_from_rva(btn_rva) != expected_off:
            raise ValueError('UI-BTN-NO-WHITE-FLASH: ánh xạ PE không khớp')
        replace_exe_bytes(image, expected_off, old_hex, new_hex, 'UI-BTN-NO-WHITE-FLASH')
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
                (49, 59) if lang in LANGS else (0, 0)):
            raise ValueError(f'Bản vá exe không đúng số chuỗi hoặc hash: {lang}')
        image, wait_sha = compatible_exe(image, lang, shared)
        import lucci_tower_patch
        image, lucci_sha = lucci_tower_patch.apply_bytes(image)
        import f6_bingbing_assets
        image, bingbing_sha = f6_bingbing_assets.apply_bytes(image)
        import crash_handler_patch
        image, crash_sha = crash_handler_patch.apply_bytes(image)
        target = result / 'exe' / lang / 'CA.exe'
        target.parent.mkdir(parents=True)
        target.write_bytes(image)
        results[lang] = dict(sha256=crash_sha, l10n_sha256=digest,
                             wait_sha256=wait_sha, lucci_sha256=lucci_sha,
                             bingbing_sha256=bingbing_sha,
                             crash_sha256=crash_sha,
                             literals=len(literals['strings']),
                             operands=literals['operands_patched'])
    return results


def release_base(kr, out):
    import kr_pack_export

    # Source tree also contains host probes and previous runtime logs.
    excluded = {'krdump32.exe', 'krhook.dll', 'krhookmem.exe', 'krhookpro.exe', 'krlaunch.exe'}
    for path in sorted(kr.rglob('*')):
        if not path.is_file() or path.suffix.lower() in {'.i64', '.log'} or path.name in excluded:
            continue
        target = out / path.relative_to(kr)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.symlink_to(path)
    ndadata = out / 'ndadata'
    ndadata.mkdir(parents=True, exist_ok=True)
    for pak in ('HCPuzzle01', 'HCPuzzle02'):
        for ext in ('.pak', '.idx', '.idd'):
            existing = ndadata / f'{pak}{ext}'
            if existing.is_symlink() or existing.exists():
                existing.unlink()
        kr_pack_export.write_procedural_hiddencatch_pack(ndadata, pak)
    (out / 'CALog.log').touch(exist_ok=False)


def player_images(lang, counts):
    return f'pha-d-{sum(counts.values())}' if lang in LANGS else 'kr'


def stage_chainfo_banners(kr, result):
    """Rebuild all 26 `FxDesktop:Etc/ChaInfo_Char*` banners from `S_CHA_SPECS` (VI & EN)."""
    import io
    from PIL import Image
    import f6_l10n_polish as f6
    import l10n_v5_sprites as v5

    shared = result / 'shared'
    for lang in LANGS:
        updates = {}
        for ch_name, vi_t, vi_s, en_t, en_s in v5.S_CHA_SPECS:
            if ch_name == 'S_ChaRandom':
                continue
            ci_entry = 'Etc/ChaInfo_Char' + ch_name[len('S_Cha'):]
            raw = f6.fba.extract_pack_entry(kr / 'FxDesktop.idx', kr / 'FxDesktop.idd', ci_entry)
            kr_im = Image.open(io.BytesIO(f6.fba.i16.to_pngs(raw)[0][1])).convert('RGBA')
            title = vi_t if lang == 'vi' else en_t
            subtitle = vi_s if lang == 'vi' else en_s
            updates[ci_entry] = f6.encode_single_frame(raw, v5.make_chainfo_banner(kr_im, ch_name, title, subtitle))
        f6.fba.upsert_pack_entries(shared / lang / 'FxDesktop.idx', shared / 'FxDesktop.idd', updates)


def stage_f6_sprites(kr, result):
    """Append VI then EN to the common IDDs and patch exe/{lang}/CA.exe before pinning."""
    import f6_l10n_polish as f6
    sprites = f6.build_all_sprites(kr)
    for lang in LANGS:
        f6.apply_to_game_dir(result / f'949x-{lang}', kr, lang,
                             shared=result / 'shared', sprites=sprites)
        # Never silently skip CA.exe patches when staging separated pack layouts.
        ca_exe = result / 'exe' / lang / 'CA.exe'
        if not ca_exe.is_file():
            raise FileNotFoundError(f'Missing {ca_exe}; refusing to stage unpatched F6 release pack')
        f6.patch_ca_exe_all_f6(ca_exe)
        raw_exe = ca_exe.read_bytes()
        if b'F6Menu/MagicMarket' not in raw_exe or b'F6Menu/CAMarble' not in raw_exe:
            raise RuntimeError(f'F6 2-dropdown patch verification failed for {ca_exe}')
    stage_chainfo_banners(kr, result)


def release_recipe(kr, scratch, result, fonts, counts):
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
    # Inject procedural HiddenCatch puzzles (HCPuzzle01/02) directly into the shared
    # FxHiddenCatch.{idd,idx} chain for all languages (vi, en, ko) so CHiddenCatchGameStageNew
    # renders the puzzle board and emits C->S 240 without failing on missing pack entries.
    import kr_pack_export
    hc_idd = stages['vi'] / 'FxHiddenCatch.idd'
    if hc_idd.is_symlink() or hc_idd.is_file():
        hc_src_idd = hc_idd.resolve()
        hc_idd.unlink()
        shutil.copyfile(hc_src_idd, hc_idd)
        hc_idx_targets = []
        for idx_candidate in [*(stages[lang] / 'FxHiddenCatch.idx' for lang in LANGS), base / 'FxHiddenCatch.idx']:
            if idx_candidate.is_symlink() or idx_candidate.is_file():
                src_idx = idx_candidate.resolve()
                idx_candidate.unlink()
                shutil.copyfile(src_idx, idx_candidate)
                hc_idx_targets.append(idx_candidate)
        if hc_idx_targets:
            kr_pack_export.inject_procedural_hiddencatch_shared(hc_idd, hc_idx_targets)
    languages = {}
    for lang in counts:
        data = kr if lang == 'ko' else result / f'949x-{lang}'
        languages[lang] = dict(encoding='949x', data=str(data), fonts=str(fonts),
                               executable=pin(result / 'exe' / lang / 'CA.exe'),
                               video=pin(data / 'nm.bik'), index_stage='base' if lang == 'ko' else lang,
                               images=player_images(lang, counts[lang]))
    return dict(base=str(base), languages=languages,
                  pack_stages=[dict(language=lang, root=str(stages[lang])) for lang in LANGS])


def preflight(kr, scratch, result, fonts, runtime, art_tools, approved, counts, cert,
              linux_bins=None, golem_interval_ms=100):
    recipe = release_recipe(kr, scratch, result, fonts, counts)
    recipe['golem_interval_ms'] = golem_interval_ms
    linux = scratch / 'preflight-linux'
    windows = scratch / 'preflight-windows'
    build = player.build(recipe, linux, require_release_assets=True,
                         oneclick_assets=approved, codec_dir=art_tools)
    shutil.copytree(linux, windows, copy_function=os.link)
    manifest_sha = build['manifest_sha256']
    linux_bin = linux_bins or (runtime / 'linux/debug')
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
                golem_interval_ms=golem_interval_ms,
                oneclick_release_png_sha256=player.ONECLICK_PINS,
                guide_png_sha256={key: row['sha256'] for key, row in build['guide_images'].items()})


def build(out, local, kr, polish, art, vn, scratch_root=None, v9_sprites_dir=None, linux_bins=None,
          golem_interval_ms=100):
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
        cat_lookup = {}
        for lang in LANGS:
            with catalogs[lang].open(encoding='utf-8-sig', newline='') as stream:
                cmap = {r['id']: r[lang] for r in csv.DictReader(stream)}
            for ek, ev in extra_keys.items():
                if lang in ev:
                    cmap[ek] = ev[lang]
            cat_lookup[lang] = cmap
        print('Ghép lớp sprite dự phòng và ảnh bàn giao', flush=True)
        if v9_sprites_dir is None and (runs / 'p508-v9-sprites').is_dir():
            v9_sprites_dir = runs / 'p508-v9-sprites'
        images = render_images(polish, art, kr, vn, scratch, idf, i16, v9_sprites_dir=v9_sprites_dir)
        custom_entries = {lang: images[lang].pop('custom_keys') for lang in LANGS}
        images_review = prepare_images_review(polish / 'l10n/images_review.csv', scratch,
                                              custom_entries=custom_entries)
        text_by_lang_pack = {lang: {} for lang in LANGS}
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
            for ssd_name, ssd_bytes in build_extra_ssds(kr, cat_lookup[lang], lang).items():
                (converted / ssd_name).write_bytes(ssd_bytes)
            for pack_stem, pack_entries in sorted(build_pack_text_entries(idf, kr, cat_lookup[lang], lang).items()):
                append_pack_entries(idf, kr, converted, pack_stem, pack_entries)
                text_by_lang_pack[lang][pack_stem] = {name for name, _ in pack_entries}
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
        counts, identical, text_counts = verify_shared(
            idf, classify_image, kr, scratch, shared, read_json(report_path),
            text_by_lang_pack=text_by_lang_pack)
        for lang in LANGS:
            if sum(counts[lang].values()) != images[lang]['replaced']:
                raise ValueError(f'{lang}: số sprite sau khi nối không khớp bản dựng')
        stage_f6_sprites(kr, result)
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
                            local / 'research/codex/m8-internet-package/lab-r3/payload',
                            linux_bins=linux_bins, golem_interval_ms=golem_interval_ms)
        summary = dict(schema='kre-pha-d-e10-l10n-pack-v9', task='p508', source='emu_choice',
                       status='confirmed', scope='D1 and static D2; Wine acceptance recorded separately',
                       provenance=dict(build='KR 00967', l10n_polish_95=POLISH_REF,
                                       l10n_ui_art_fix=ART_REF, pe_input_sha256=INPUT_SHA,
                                       pe_compare_sha256=OUTPUT_SHA, approved_ko_sha256=APPROVED_EXE_SHA),
                       catalog_validation=validation, codec_selftest='pass', text=text, images=images,
                       shared=dict(share_report_sha256=player.digest(report_path),
                                   idd_sha256={p.name: player.digest(p) for p in sorted(shared.glob('*.idd'))},
                                   sprite_entries_by_pack=counts, text_entries_by_pack=text_counts,
                                   byte_identical_to_kr=identical, index_and_entry_roundtrip='pass'),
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
    parser.add_argument('--v9-sprites', type=Path, help='Thư mục sprite studio v9 tùy chọn (vi/en)')
    parser.add_argument('--linux-bins', type=Path, help='Thư mục binary Linux (kr-player, kr-prelogin) cho preflight')
    parser.add_argument('--golem-interval-ms', type=int, choices=(100, 200), default=100,
                        help='Chu kỳ Golem cho gói preflight (mặc định 100; dùng 200 để rollback)')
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
                        boom / 'clients/vn-116', scratch_root=args.scratch,
                        v9_sprites_dir=args.v9_sprites, linux_bins=args.linux_bins,
                        golem_interval_ms=args.golem_interval_ms)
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
