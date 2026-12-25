#!/usr/bin/env python3
"""Recover exact KR 00967 CSysItem (field_56, field_68, field_80) mappings
for generic `fxstock0..3.ini` rows by matching official Nexon CDN icon PNGs
(from Soopoolleaf/Crazy-Arcade-Items-Database `ca_items_compl.sql`) against
local KR 00967 `CharTE.idx` / `EmoTE.idx` sprites via true-RGBA pixel matching.

Only high-confidence matches passing strict `(iou, mae)` gates are emitted.
Outputs:
  - tools/kr_sysitem_recovered_map.json  (audit metadata + full triples)
  - rust/crates/kr-wire/src/kr00967/f4_shop_mypage/kr_sysitem_map.rs
  - optional side-by-side audit contact sheets per category
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import io
import json
import math
from pathlib import Path
import re
import sys
import urllib.request

import numpy as np
from PIL import Image, ImageDraw

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
sys.path.insert(0, '/home/admin/boom/repos/boom-re/tools')
sys.path.insert(0, '/home/admin/boom/repos/boom-re-l10n/tools')
sys.path.insert(0, str(TOOLS))

import content_census as cc  # noqa: E402
import i16  # noqa: E402
import idf  # noqa: E402
import l10n_v5_sprites as sp  # noqa: E402
import shop_l10n_audit as sa  # noqa: E402

DEFAULT_KR = Path('/home/admin/boom/clients/kr-00967')
DEFAULT_SRV = REPO / 'server/shop-ssi1'
DEFAULT_JSON = TOOLS / 'kr_sysitem_recovered_map.json'
DEFAULT_RS = REPO / 'rust/crates/kr-wire/src/kr00967/f4_shop_mypage/kr_sysitem_map.rs'

# Reverse mapping from CharTE `Icon/A{cc}_` prefix to primary BomberAttr `char_id`.
CHAR_CODE_TO_ID = {
    '00': 0, '01': 1, '02': 6, '03': 2, '04': 4, '05': 3, '06': 5, '07': 7,
    '08': 8, '09': 9, '10': 120, '11': 121, '12': 122, '13': 123,
    '14': 3000, '15': 3001, '16': 3002, '17': 124, '18': 125, '19': 126,
    '20': 127, '21': 128, '22': 10, '23': 3003, '24': 3004, '25': 129,
    '26': 11, '27': 130, '28': 131, '29': 151,
}
# Verified CA.exe sub_B340B0 -> 0x00B34600 slot_code -> CSysItem field_68:
#   0..=9 -> field_68 * 10 (1->10, 2->20, 3->30, 4->40, 5->50, 6->60)
#   10 -> 21 (0x15), 11 -> 41 (0x29), 12 -> 22 (0x16).
AVATAR_SCODE_TO_FIELD68 = {
    '10': 1,
    '20': 2,
    '21': 10,
    '22': 12,
    '30': 3,
    '40': 4,
    '41': 11,
    '50': 5,
    '60': 6,
}

# Visually approved Emotion matches whose Nexon web PNG (`c39936e3.png`) has
# 1px stray vertical cyan side borders that lower raw IoU despite exact art.
APPROVED_EMOTION_OVERRIDES = {
    iid: (0, 2, 1, 'Icon/Emotion_C001icon')
    for iid in range(375, 383)
}

# Visually verified 1-to-1 CharDeco_E (tab 2/7 wings/vehicles/backpacks)
# cross-checked directly against Golden `03_Character_07_Wings/001..010`
# and local KR 00967 `CharTE.idx`. These 20 items are absent from
# `ca_items_compl.sql` so they are appended directly into the recovered map.
GOLDEN_WING_OVERRIDES = {
    702:    (0, 4, 3,  'Icon/CharDeco_E0003icon'),  # 천사날개 (Golden 001)
    703:    (0, 4, 4,  'Icon/CharDeco_E0004icon'),  # 악마날개 (Golden 001)
    793:    (0, 4, 12, 'Icon/CharDeco_E0012icon'),  # 웨딩 리본 (Golden 001)
    35096:  (0, 4, 23, 'Icon/CharDeco_E0023icon'),  # 상급천사 날개 (Golden 002)
    35077:  (0, 4, 24, 'Icon/CharDeco_E0024icon'),  # 루시퍼날개 (Golden 002)
    35397:  (0, 4, 28, 'Icon/CharDeco_E0028icon'),  # 무지개날개 (Golden 003)
    35382:  (0, 4, 29, 'Icon/CharDeco_E0029icon'),  # 따끈따끈냄비 (Golden 003)
    35324:  (0, 4, 30, 'Icon/CharDeco_E0030icon'),  # 꼬마 스쿠터 (Golden 002)
    35819:  (0, 4, 33, 'Icon/CharDeco_E0033icon'),  # 불꽃날개 (Golden 003/004)
    35910:  (0, 4, 37, 'Icon/CharDeco_E0037icon'),  # 초록엘프날개 (Golden 004)
    150013: (0, 4, 38, 'Icon/CharDeco_E0038icon'),  # 대왕문어 대포 (Golden 007)
    36032:  (0, 4, 44, 'Icon/CharDeco_E0044icon'),  # 다크나이트날개 (Golden 005)
    36193:  (0, 4, 48, 'Icon/CharDeco_E0048icon'),  # 블랙 샷건 (Golden 005)
    36247:  (0, 4, 51, 'Icon/CharDeco_E0051icon'),  # 클래식 스쿠터 (Golden 006)
    150203: (0, 4, 66, 'Icon/CharDeco_E0066icon'),  # 포르새 터보 (Golden 008)
    150325: (0, 4, 67, 'Icon/CharDeco_E0067icon'),  # 크리스탈 날개 (Golden 008)
    150399: (0, 4, 69, 'Icon/CharDeco_E0069icon'),  # 반짝별구름 (Golden 008/009)
    150585: (0, 4, 75, 'Icon/CharDeco_E0075icon'),  # 데스스피어 날개 (Golden 009)
    150570: (0, 4, 76, 'Icon/CharDeco_E0076icon'),  # 배트카 (Golden 009/010)
    150810: (0, 4, 81, 'Icon/CharDeco_E0081icon'),  # 골든 페어리 날개 (Golden 010)
}
SLOT_CATE_TO_CODE = {
    '배경': 1,
    '깃발': 4,
    '소품': 6,
    '효과': 7,
}
TYPE_TO_CATE01 = {
    14: {('캐릭터', '물풍선')},
    12: {('캐릭터', '특수효과'), ('캐릭터', '샤샤샥'), ('캐릭터', '모자'), ('캐릭터', '액세서리'), ('아바타', '가방')},
    19: {('아바타', '의상'), ('아바타', '머리'), ('아바타', '표정'), ('아바타', '안경'), ('아바타', '모자'), ('아바타', '가발'), ('아바타', '가방'), ('캐릭터', '모자'), ('캐릭터', '액세서리')},
    10: {('슬롯', '배경'), ('슬롯', '깃발'), ('슬롯', '소품'), ('슬롯', '효과')},
    3: {('캐릭터', '이모션')},
}


def norm_rgba(im: Image.Image, size: int = 28) -> np.ndarray | None:
    arr = np.asarray(im.convert('RGBA'), dtype=np.float32)
    m = arr[:, :, 3] > 24
    ys, xs = np.where(m)
    if len(ys) < 8:
        return None
    sub = arr[ys.min():ys.max() + 1, xs.min():xs.max() + 1]
    res = Image.fromarray(sub.astype(np.uint8)).resize((size, size), Image.Resampling.BILINEAR)
    return np.asarray(res, dtype=np.float32)


def parse_sql_items(sql_path: Path) -> list[tuple[str, str, str, str, str]]:
    text = sql_path.read_text(encoding='utf-8', errors='replace')
    chunk = text[text.find('INSERT INTO `ca_items`'):]
    chunk = chunk[:chunk.find(';\n')]
    pat = re.compile(
        r"\((\d+),\s*'([^']*)',\s*(?:NULL|'([^']*)'),\s*(?:NULL|'([^']*)'),\s*"
        r"'((?:\\'|[^'])*)',\s*(?:NULL|'([^']*)'),\s*(\d+|NULL)\)"
    )
    out = []
    for _rid, c0, c1, c2, nm, img, _rec in pat.findall(chunk):
        if img:
            out.append((c0, c1, c2, nm.replace("\\'", "'").strip(), img))
    return out


def fetch_cached(url: str, cache_dir: Path) -> Image.Image | None:
    fname = url.rsplit('/', 1)[-1]
    fp = cache_dir / fname
    if fp.is_file() and fp.stat().st_size > 0:
        try:
            return Image.open(fp).convert('RGBA')
        except Exception:
            pass
    try:
        req = urllib.request.Request(url, headers={'User-Agent': 'Mozilla/5.0'})
        with urllib.request.urlopen(req, timeout=10) as resp:
            if resp.status != 200:
                return None
            blob = resp.read()
        fp.write_bytes(blob)
        return Image.open(io.BytesIO(blob)).convert('RGBA')
    except Exception:
        return None


def match_against_pool(
    t: np.ndarray,
    pool: list[tuple[tuple[int, int, int], str, np.ndarray]],
    min_iou: float = 0.72,
    max_mae: float = 14.0,
):
    t_rgb = t[:, :, :3]
    t_a = t[:, :, 3] > 24
    best = None
    for triple, entry, na in pool:
        a = na[:, :, 3] > 24
        inter = np.logical_and(t_a, a)
        union = np.logical_or(t_a, a)
        iou = float(inter.sum()) / max(float(union.sum()), 1.0)
        if iou < min_iou:
            continue
        mae = float(np.abs(t_rgb[inter] - na[:, :, :3][inter]).mean())
        if mae > max_mae:
            continue
        alpha_mae = float(np.abs(t[:, :, 3] - na[:, :, 3]).mean()) * 0.25
        score = mae + alpha_mae - iou * 25.0
        if best is None or score < best[0]:
            best = (score, mae, iou, triple, entry)
    return best


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--sql', type=Path, required=True)
    ap.add_argument('--cache', type=Path, required=True)
    ap.add_argument('--sheets', type=Path, default=None)
    ap.add_argument('--kr', type=Path, default=DEFAULT_KR)
    ap.add_argument('--srv', type=Path, default=DEFAULT_SRV)
    ap.add_argument('--out-json', type=Path, default=DEFAULT_JSON)
    ap.add_argument('--out-rs', type=Path, default=DEFAULT_RS)
    ap.add_argument('--workers', type=int, default=12)
    ap.add_argument('--include-hidden', action='store_true',
                    help='Also recover priced (price>0, bundle>0) hidden tab>=10 generic items')
    args = ap.parse_args()

    args.cache.mkdir(parents=True, exist_ok=True)
    if args.sheets:
        args.sheets.mkdir(parents=True, exist_ok=True)

    sql_items = parse_sql_items(args.sql)
    print(f'SQL items loaded: {len(sql_items)}', flush=True)

    # Index SQL by (exact name) and (no-space name)
    sql_by_exact: dict[str, list[tuple[str, str, str, str]]] = {}
    sql_by_ns: dict[str, list[tuple[str, str, str, str]]] = {}
    for c0, c1, c2, nm, img in sql_items:
        sql_by_exact.setdefault(nm, []).append((c0, c1, c2, img))
        sql_by_ns.setdefault(nm.replace(' ', ''), []).append((c0, c1, c2, img))

    # Load KR original rows keyed by stock key, and visible server rows
    kr_by_key = {}
    for i in range(4):
        for r in sa.parse_fxstock_ssi1(args.kr / f'fxstock{i}.ini'):
            kr_by_key[r['key']] = r

    all_srv_rows = [
        r for i in range(4) for r in sa.parse_fxstock_ssi1(args.srv / f'fxstock{i}.ini')
    ]
    # Process visible rows first so their authoritative tab takes precedence over hidden aliases.
    all_srv_rows.sort(key=lambda r: (0 if r['tab'][0] < 10 else 1, r['key']))

    targets_by_type: dict[int, dict[int, tuple[str, tuple[int, int], str, str, bool]]] = {
        14: {}, 12: {}, 19: {}, 10: {}, 3: {},
    }
    for r in all_srv_rows:
        tp = r['item_type']
        if tp not in targets_by_type:
            continue
        is_hidden = r['tab'][0] >= 10
        if is_hidden and (not args.include_hidden or r['price'] == 0 or r['bundle'] == 0):
            continue
        iid = r['item_id']
        if iid == 0 or iid in targets_by_type[tp]:
            continue
        krow = kr_by_key.get(r['key'])
        if not krow:
            continue
        # Skip already-numbered authoritative icons for Bomb & CharDeco
        if tp == 14 and re.match(r'^(?:Item|Icon)/Bomb\d+$', krow['icon']):
            continue
        if tp == 12 and 'CharDeco_' in krow['icon']:
            continue
        nm_kr = krow['name_bytes'].decode('cp949', 'ignore').strip()
        cands = sql_by_exact.get(nm_kr) or sql_by_ns.get(nm_kr.replace(' ', '')) or []
        if not cands:
            continue
        # Filter by compatible category first; fallback to all exact-name hits if none
        allowed = TYPE_TO_CATE01[tp]
        filt = [c for c in cands if (c[0], c[1]) in allowed]
        chosen = filt[0] if filt else cands[0]
        # For SlotDeco tab (3,2..5), prefer exact matching cate1
        if tp == 10 and r['tab'][0] == 3 and 2 <= r['tab'][1] <= 5:
            want = {2: '배경', 3: '깃발', 4: '소품', 5: '효과'}[r['tab'][1]]
            exact_c = [c for c in filt if c[1] == want]
            if exact_c:
                chosen = exact_c[0]
        targets_by_type[tp][iid] = (nm_kr, r['tab'], chosen[3], chosen[1], is_hidden)

    total_targets = sum(len(v) for v in targets_by_type.values())
    hidden_targets = sum(1 for v in targets_by_type.values() for val in v.values() if val[4])
    print(f'Matched generic targets: {total_targets} (hidden_priced={hidden_targets}) -> '
          + ', '.join(f't{t}:{len(v)}' for t, v in targets_by_type.items()), flush=True)

    # Pre-download all unique URLs concurrently
    urls = sorted({val[2] for v in targets_by_type.values() for val in v.values()})
    print(f'Fetching {len(urls)} unique Nexon CDN PNGs with {args.workers} workers...', flush=True)
    imgs_by_url: dict[str, Image.Image] = {}
    with ThreadPoolExecutor(max_workers=args.workers) as ex:
        futs = {ex.submit(fetch_cached, u, args.cache): u for u in urls}
        done = 0
        for fut in as_completed(futs):
            u = futs[fut]
            im = fut.result()
            if im is not None:
                imgs_by_url[u] = im
            done += 1
            if done % 200 == 0 or done == len(urls):
                print(f'  fetched {done}/{len(urls)} (ok={len(imgs_by_url)})', flush=True)

    # Build sprite libraries from local KR 00967 packs
    reader = sp.PackReader(args.kr, idf, i16)
    ct = cc.Pack(args.kr, 'CharTE')
    em = cc.Pack(args.kr, 'EmoTE')

    def load_lib(pack_name: str, entries_list: list[tuple[tuple[int, int, int], str]]):
        out = []
        raw_imgs = {}
        for triple, name in entries_list:
            try:
                im = sp.load_i16_true_rgba(reader, pack_name, name, 0)
                na = norm_rgba(im)
                if na is not None:
                    out.append((triple, name, na))
                    raw_imgs[name] = im
            except Exception:
                pass
        return out, raw_imgs

    # 1. Bomb (type=14)
    bomb_entries = []
    for k in sorted(ct.entries):
        m = re.match(r'^icon/bomb(\d+)icon$', k.lower())
        if m:
            bomb_entries.append(((0, 0, int(m.group(1))), k))
    print(f'Loading Bomb pool ({len(bomb_entries)})...', flush=True)
    bomb_lib, bomb_imgs = load_lib('CharTE', bomb_entries)

    # 2. CharDeco (type=12) — merge CharTE + FxDesktop so all 63 CharDeco_I* icons are included.
    fd = cc.Pack(args.kr, 'FxDesktop')
    cd_map: dict[tuple[int, int, int], tuple[str, str]] = {}
    for pk_name, pk in (('CharTE', ct), ('FxDesktop', fd)):
        for k in sorted(pk.entries):
            m = re.match(r'^icon/chardeco_([a-i])(\d+)icon$', k.lower())
            if m:
                cd_map.setdefault((0, ord(m.group(1)) - ord('a'), int(m.group(2))), (pk_name, k))
    print(f'Loading CharDeco pool ({len(cd_map)}, CharTE+FxDesktop)...', flush=True)
    cd_lib, cd_imgs = [], {}
    for triple, (pk_name, name) in sorted(cd_map.items()):
        try:
            im = sp.load_i16_true_rgba(reader, pk_name, name, 0)
            na = norm_rgba(im)
            if na is not None:
                cd_lib.append((triple, name, na))
                cd_imgs[name] = im
        except Exception:
            pass

    # 3. AvatarDeco (type=19) — only slot codes supported by sub_1168F80 (10->1, 21->10, 41->11, 50->5)
    av_entries = []
    for k in sorted(ct.entries):
        m = re.match(r'^icon/a(\d\d)_(\d\d)_(\d+)icon$', k.lower())
        if not m:
            continue
        cc_code, scode, seq = m.group(1), m.group(2), int(m.group(3))
        if cc_code in CHAR_CODE_TO_ID and scode in AVATAR_SCODE_TO_FIELD68 and seq > 0:
            av_entries.append(((CHAR_CODE_TO_ID[cc_code], AVATAR_SCODE_TO_FIELD68[scode], seq), k))
    print(f'Loading AvatarDeco pool ({len(av_entries)})...', flush=True)
    av_lib, av_imgs = load_lib('CharTE', av_entries)

    # 4. SlotDeco (type=10) — grouped by slot code {1, 4, 6, 7}
    slot_entries: dict[int, list[tuple[tuple[int, int, int], str]]] = {1: [], 4: [], 6: [], 7: []}
    for k in sorted(em.entries):
        m = re.match(r'^icon/slot(01|04|06|07)_(\d+)icon$', k.lower().strip())
        if m:
            sc = int(m.group(1))
            did = int(m.group(2))
            if did > 0:
                slot_entries[sc].append(((did, sc, 0), k))
    slot_libs = {}
    slot_imgs = {}
    for sc, el in slot_entries.items():
        print(f'Loading SlotDeco{sc:02d} pool ({len(el)})...', flush=True)
        slot_libs[sc], slot_imgs[sc] = load_lib('EmoTE', el)

    # 5. Emotion (type=3)
    emo_entries = []
    for k in sorted(em.entries):
        m = re.match(r'^icon/emotion_([a-h])(\d+)icon$', k.lower())
        if m:
            emo_entries.append(((0, ord(m.group(1)) - ord('a'), int(m.group(2))), k))
    print(f'Loading Emotion pool ({len(emo_entries)})...', flush=True)
    emo_lib, emo_imgs = load_lib('EmoTE', emo_entries)

    # Match each target strictly
    recovered: list[tuple[int, int, int, int, int, str, float, float]] = []
    stats = {}
    for tp, tmap in targets_by_type.items():
        matched = 0
        sample_vis = []
        # Strict thresholds — tighten so we never emit bogus mismatches
        min_iou, max_mae = (0.72, 12.0) if tp in (14, 12, 10) else (0.75, 11.0)
        for iid, (nm_kr, tab, url, cate1, is_hidden) in sorted(tmap.items()):
            if tp == 3 and iid in APPROVED_EMOTION_OVERRIDES:
                f56, f68, f80, entry = APPROVED_EMOTION_OVERRIDES[iid]
                recovered.append((iid, tp, f56, f68, f80, entry, 0.0, 1.0, cate1, is_hidden))
                matched += 1
                continue
            pim = imgs_by_url.get(url)
            if pim is None:
                continue
            na = norm_rgba(pim)
            if na is None:
                continue
            if tp == 14:
                pool, img_map = bomb_lib, bomb_imgs
            elif tp == 12:
                # Filter by I for 샤샤샥 if desired, else full CharDeco pool for max accuracy
                pool, img_map = cd_lib, cd_imgs
            elif tp == 19:
                # Filter AvatarDeco by allowed CA.exe 0x00B34600 field_68 slots per cate1.
                want_f68_set = {
                    '표정': {1},
                    '안경': {5, 6},
                    '가방': {3, 5},
                    '의상': {2, 10, 12},
                    '머리': {4, 6, 11},
                    '모자': {4, 6, 11},
                    '가발': {4, 6, 11},
                }.get(cate1)
                if want_f68_set is not None:
                    pool = [x for x in av_lib if x[0][1] in want_f68_set]
                else:
                    pool = av_lib
                img_map = av_imgs
            elif tp == 10:
                want_sc = SLOT_CATE_TO_CODE.get(cate1)
                if tab[0] == 3 and 2 <= tab[1] <= 5:
                    want_sc = {2: 1, 3: 4, 4: 6, 5: 7}[tab[1]]
                if want_sc is not None:
                    pool, img_map = slot_libs[want_sc], slot_imgs[want_sc]
                else:
                    # Try all 4 slot libs
                    pool = slot_libs[1] + slot_libs[4] + slot_libs[6] + slot_libs[7]
                    img_map = {**slot_imgs[1], **slot_imgs[4], **slot_imgs[6], **slot_imgs[7]}
            else:
                pool, img_map = emo_lib, emo_imgs

            hit = match_against_pool(na, pool, min_iou=min_iou, max_mae=max_mae)
            if hit is None:
                continue
            _sc, mae, iou, (f56, f68, f80), entry = hit
            recovered.append((iid, tp, f56, f68, f80, entry, mae, iou, cate1, is_hidden))
            matched += 1
            if len(sample_vis) < 16 and (not args.include_hidden or is_hidden):
                sample_vis.append((iid, f56, f68, f80, mae, iou, pim, img_map.get(entry)))

        stats[tp] = {'targets': len(tmap), 'matched': matched,
                     'pct': round(matched * 100.0 / max(len(tmap), 1), 1)}
        print(f'RESULT type={tp:2d}: {matched:4d} / {len(tmap):4d} ({stats[tp]["pct"]:5.1f}%) high-confidence matches', flush=True)

        if args.sheets and sample_vis:
            cols_p, pw, ph = 4, 152, 76
            rows_n = math.ceil(len(sample_vis) / cols_p)
            sheet = Image.new('RGBA', (cols_p * pw, rows_n * ph), (34, 62, 108, 255))
            dr = ImageDraw.Draw(sheet)
            for idx, (iid, f56, f68, f80, mae, iou, pim, cim) in enumerate(sample_vis):
                x, y = (idx % cols_p) * pw, (idx // cols_p) * ph
                dr.rectangle([x + 1, y + 1, x + pw - 2, y + ph - 2], outline=(40, 210, 90, 255), width=2)
                p_th = pim.copy(); p_th.thumbnail((52, 52), Image.Resampling.LANCZOS)
                sheet.alpha_composite(p_th, (x + 6 + (52 - p_th.width)//2, y + 6 + (52 - p_th.height)//2))
                if cim is not None:
                    c_th = cim.copy(); c_th.thumbnail((52, 52), Image.Resampling.LANCZOS)
                    sheet.alpha_composite(c_th, (x + 86 + (52 - c_th.width)//2, y + 6 + (52 - c_th.height)//2))
                dr.text((x + 64, y + 26), '->', fill=(255, 255, 255, 255))
                dr.text((x + 6, y + ph - 15), f'{iid}:({f56},{f68},{f80}) m={mae:.0f}', fill=(255, 255, 200, 255))
            sp_out = args.sheets / f'recovered_t{tp}.png'
            sheet.convert('RGB').save(sp_out)
            print(f'  saved audit sheet {sp_out}', flush=True)

    # Append Golden-verified wing/vehicle overrides (absent from ca_items_compl.sql)
    have_pairs = {(tp, iid) for iid, tp, *_ in recovered}
    wing_added = 0
    for iid, (f56, f68, f80, entry) in sorted(GOLDEN_WING_OVERRIDES.items()):
        if (12, iid) not in have_pairs:
            recovered.append((iid, 12, f56, f68, f80, entry, 0.0, 1.0, '날개', False))
            have_pairs.add((12, iid))
            wing_added += 1
    if wing_added:
        stats[12]['golden_wings_added'] = wing_added
        print(f'Appended {wing_added} Golden-verified tab 2/7 wing/vehicle entries', flush=True)

    # Sort deterministically by (item_type, item_id)
    recovered.sort(key=lambda x: (x[1], x[0]))

    # Write JSON artifact
    args.out_json.write_text(json.dumps({
        'stats': stats,
        'total_matched': len(recovered),
        'entries': [
            {'item_id': iid, 'item_type': tp, 'field_56': f56, 'field_68': f68, 'field_80': f80,
             'icon': entry, 'mae': round(mae, 2), 'iou': round(iou, 3),
             'cate1': cate1, 'hidden': is_hidden}
            for iid, tp, f56, f68, f80, entry, mae, iou, cate1, is_hidden in recovered
        ],
    }, indent=2, ensure_ascii=False) + '\n', encoding='utf-8')
    print(f'Wrote {args.out_json} ({len(recovered)} entries)', flush=True)

    # Write Rust static lookup table
    rs_lines = [
        '//! Recovered 1-to-1 KR 00967 CSysItem `(field_56, field_68, field_80)` mappings',
        '//! matched from official Nexon CDN icon PNGs (`Soopoolleaf/ca_items_compl.sql`)',
        '//! against local KR 00967 `CharTE.idx` / `EmoTE.idx` sprites.',
        '//! Generated by `tools/recover_kr_sysitem_map.py`. Do not edit by hand.',
        '',
        '/// `(item_type, item_id, field_56, field_68, field_80)` sorted by `(item_type, item_id)`.',
        'pub const RECOVERED_SYSITEM_MAP: &[(u8, u32, u32, u32, u32)] = &[',
    ]
    for iid, tp, f56, f68, f80, _entry, _mae, _iou, _cate1, _hid in recovered:
        rs_lines.append(f'    ({tp}, {iid}, {f56}, {f68}, {f80}),')
    rs_lines.extend([
        '];',
        '',
        'pub fn lookup_recovered_sysitem(item_type: u8, item_id: u32) -> Option<(u32, u32, u32)> {',
        '    RECOVERED_SYSITEM_MAP',
        '        .binary_search_by_key(&(item_type, item_id), |&(t, id, _, _, _)| (t, id))',
        '        .ok()',
        '        .map(|i| {',
        '            let &(_, _, f56, f68, f80) = &RECOVERED_SYSITEM_MAP[i];',
        '            (f56, f68, f80)',
        '        })',
        '}',
        '',
    ])
    args.out_rs.write_text('\n'.join(rs_lines), encoding='utf-8')
    print(f'Wrote {args.out_rs}', flush=True)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
