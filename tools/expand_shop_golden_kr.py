#!/usr/bin/env python3
"""Idempotently expand server/shop-ssi1/fxstock0..3.ini with:

1. Already-localized, priced (`price > 0`, `bundle > 0`), real-icon hidden rows
   (`tab[0] >= 10`) whose `item_id` is not yet visible in the Shop:
   - Pet (`type=59`)            -> tab (1, 7)
   - Numbered Bomb (`type=14`)  -> tab (2, 2)
   - Specific CharDeco (`12`)   -> tab (2, 4) for A/D, (2, 7) for E, (2, 9) for G/I
   - Specific IDDeco (`18`)     -> tab (3, 6)
   - Fanfare (`4`)              -> tab (3, 8)
   - Speaker (`15`)             -> tab (1, 4)
   - SetCharDeco (`21`)         -> tab (0, 6)

2. 16 verified KR 00967 Golden hot items appended to `fxstock3.ini` (keys 1690001..1690016):
   - 6 playable characters (`type=16`, tab `(2, 3)`): Lucy, Siêu Su, Siêu HooU,
     Siêu Lei, Siêu Lucy, Siêu Sang Trọng
   - 5 newest water balloons (`type=14`, tab `(2, 2)`): Bomb730/732/735/736/737
   - 5 newest effects (`type=12`, tab `(2, 9)`): CharDeco_G3166..3169, G3171
"""

from __future__ import annotations

import argparse
import json
import re
import struct
import sys
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
sys.path.insert(0, str(TOOLS))

import l10n_949x as t949  # noqa: E402
import shop_l10n_audit as sa  # noqa: E402

DEFAULT_KR = Path('/home/admin/boom/clients/kr-00967')
DEFAULT_SRV = REPO / 'server/shop-ssi1'
HANGUL_RE = re.compile(r'[\uac00-\ud7a3\u3131-\u318e]')

GENERIC_ICONS = {
    '',
    'NULL',
    'Item/AvatarDeco',
    'Icon/AvatarDeco',
    'Item/CharDeco',
    'Icon/CharDeco',
    'Item/Bomb',
    'Icon/Bomb',
    'Icon/SlotDeco',
    'Item/SlotDeco',
    'Item/MotionBlur',
    'Icon/MotionBlur',
}

# (key, item_type, item_id, icon, name_vi, price, ref_price, currency, tab)
GOLDEN_HOT_ITEMS = [
    # Characters (type=16, tab 2/3) — canonical VI names matching l10n_v5_overrides.json
    (1690001, 16, 990011, 'Item/Bomber11', 'Kiêu Sa', 9900, 9900, 0, (2, 3)),
    (1690002, 16, 990125, 'Item/Bomber25', 'Siêu Thiên Sứ', 9900, 9900, 0, (2, 3)),
    (1690003, 16, 990129, 'Item/Bomber29', 'Siêu Tí Điệu', 9900, 9900, 0, (2, 3)),
    (1690004, 16, 990130, 'Item/Bomber30', 'Siêu Ánh Sao', 9900, 9900, 0, (2, 3)),
    (1690005, 16, 990131, 'Item/Bomber31', 'Siêu Kiêu Sa', 9900, 9900, 0, (2, 3)),
    (1690006, 16, 990150, 'Item/Bomber150', 'Siêu Mắt Biếc', 9900, 9900, 0, (2, 3)),
    # Newest Water Balloons (type=14, tab 2/2) — all verified in CharTE.idx
    (1690007, 14, 20730, 'Item/Bomb730', 'Bom Cáo Bạc', 9900, 9900, 0, (2, 2)),
    (1690008, 14, 20732, 'Item/Bomb732', 'Bom Nữ Chính', 9900, 9900, 0, (2, 2)),
    (1690009, 14, 20735, 'Item/Bomb735', 'Bom Ong Mật', 9900, 9900, 0, (2, 2)),
    (1690010, 14, 20736, 'Item/Bomb736', 'Bom Cáo Sa Mạc', 9900, 9900, 0, (2, 2)),
    (1690011, 14, 20737, 'Item/Bomb737', 'Bom Hải Cẩu', 9900, 9900, 0, (2, 2)),
    # Newest Effects (type=12, tab 2/9) — all verified in CharTE.idx (G3166..G3171)
    (1690012, 12, 39166, 'Item/CharDeco_G3166', 'H.ứng Bạc Hà', 9900, 9900, 0, (2, 9)),
    (1690013, 12, 39167, 'Item/CharDeco_G3167', 'Thỏ Theo Sau', 9900, 9900, 0, (2, 9)),
    (1690014, 12, 39168, 'Item/CharDeco_G3168', 'Nụ Hoa Sao', 9900, 9900, 0, (2, 9)),
    (1690015, 12, 39169, 'Item/CharDeco_G3169', 'H.ứng Nữ Chính', 9900, 9900, 0, (2, 9)),
    (1690016, 12, 39171, 'Item/CharDeco_G3171', 'Túi Đá Quý', 9900, 9900, 0, (2, 9)),
]


def parse_records(raw: bytes) -> list[dict]:
    count = struct.unpack_from('<I', raw, 0)[0]
    off = 4
    recs = []
    for _ in range(count):
        key = struct.unpack_from('<I', raw, off)[0]
        off += 4
        item_type = raw[off]
        off += 1
        nl = struct.unpack_from('<I', raw, off)[0]
        off += 4
        name = raw[off:off + nl]
        off += nl
        w1 = struct.unpack_from('<I', raw, off)[0]
        off += 4
        item_id = struct.unpack_from('<I', raw, off)[0]
        off += 4
        bundle = struct.unpack_from('<I', raw, off)[0]
        off += 4
        il = struct.unpack_from('<I', raw, off)[0]
        off += 4
        icon = raw[off:off + il]
        off += il
        price = struct.unpack_from('<I', raw, off)[0]
        off += 4
        ref_price = struct.unpack_from('<I', raw, off)[0]
        off += 4
        mid = bytearray(raw[off:off + 12])
        off += 12
        currency = raw[off]
        off += 1
        tail = bytearray(raw[off:off + 83])
        off += 83
        recs.append({
            'key': key,
            'item_type': item_type,
            'name': name,
            'w1': w1,
            'item_id': item_id,
            'bundle': bundle,
            'icon': icon,
            'price': price,
            'ref_price': ref_price,
            'mid': mid,
            'currency': currency,
            'tail': tail,
        })
    if off != len(raw):
        raise ValueError(f'Trailing bytes in fxstock stream: {off} != {len(raw)}')
    return recs


def serialize_records(recs: list[dict]) -> bytes:
    out = bytearray(struct.pack('<I', len(recs)))
    for r in recs:
        out += struct.pack('<IBI', r['key'], r['item_type'], len(r['name']))
        out += r['name']
        out += struct.pack('<IIII', r['w1'], r['item_id'], r['bundle'], len(r['icon']))
        out += r['icon']
        out += struct.pack('<II', r['price'], r['ref_price'])
        out += r['mid']
        out.append(r['currency'])
        out += r['tail']
    return bytes(out)


def target_tab_for_recovered(item_type: int, field_68: int, cate1: str) -> tuple[int, int] | None:
    if item_type == 14:
        return (2, 2)
    if item_type == 3:
        return (2, 8)
    if item_type == 10:
        return {1: (3, 2), 4: (3, 3), 6: (3, 4), 7: (3, 5)}.get(field_68)
    if item_type == 19:
        # CA.exe 0x00B34600:
        #   11 (41)=hat, 4 (40)=wig, 6 (60)=old hat -> Nón (2,4)
        #   10 (21)=outfit, 2 (20)=old outfit, 12 (22)=full set -> Áo (2,5)
        #   1 (10)=face, 5 (50)=eyewear/glasses -> Mặt (2,6)
        #   3 (30)=bag/backpack -> Cánh/phụ kiện lưng (2,7)
        return {
            11: (2, 4), 4: (2, 4), 6: (2, 4),
            10: (2, 5), 2: (2, 5), 12: (2, 5),
            1: (2, 6), 5: (2, 6),
            3: (2, 7),
        }.get(field_68)
    if item_type == 12:
        if cate1 in ('특수효과', '샤샤샥') or field_68 in (6, 8):
            return (2, 9)
        if field_68 in (3, 4) or cate1 == '액세서리':
            return (2, 7)
        return (2, 4)
    return None


def target_tab_for_hidden(item_type: int, icon: str) -> tuple[int, int] | None:
    if item_type == 59:
        return (1, 7)
    if item_type == 14 and re.match(r'^(Item|Icon)/Bomb\d+$', icon):
        return (2, 2)
    if item_type == 12:
        m = re.match(r'^(Item|Icon)/CharDeco_([A-I])\d+$', icon)
        if not m:
            return None
        letter = m.group(2)
        if letter == 'E':
            return (2, 7)
        if letter in ('G', 'I'):
            return (2, 9)
        return (2, 4)
    if item_type == 18 and re.match(r'^(Item|Icon)/IDDeco_C\d+$', icon):
        return (3, 6)
    if item_type == 4 and re.match(r'^(Item|Icon)/Fanfare\d+$', icon):
        return (3, 8)
    if item_type == 15:
        return (1, 4)
    if item_type == 21 and 'setchardeco_' in icon.lower():
        return (0, 6)
    return None


def icon_exists(item_type: int, item_id: int, icon: str, pack_entries: set[str]) -> bool:
    norm = sa.normalize_kr00967_icon(item_type, item_id, icon)
    ic_chk = (norm or icon).lower()
    if item_type == 14:
        m = re.match(r'^(?:item|icon)/bomb(\d+)$', ic_chk)
        if not m:
            return False
        n = int(m.group(1))
        return f'icon/bomb{n:03d}icon' in pack_entries or f'icon/bomb{n}icon' in pack_entries
    if item_type == 12:
        m = re.match(r'^(?:item|icon)/chardeco_([a-i])(\d+)$', ic_chk)
        if not m:
            return False
        ltr, num = m.group(1), int(m.group(2))
        return f'icon/chardeco_{ltr}{num:04d}icon' in pack_entries
    if item_type == 18:
        m = re.match(r'^(?:item|icon)/iddeco_c(\d+)$', ic_chk)
        if not m:
            return False
        return f'icon/itemiddeco_c{int(m.group(1)):04d}' in pack_entries
    if item_type == 4:
        leaf = ic_chk.split('/')[-1]
        return f'icon/{leaf}' in pack_entries
    if item_type == 16:
        return ic_chk in pack_entries
    return ic_chk in pack_entries or (ic_chk + 'icon') in pack_entries


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument('--kr', type=Path, default=DEFAULT_KR)
    ap.add_argument('--srv', type=Path, default=DEFAULT_SRV)
    ap.add_argument('--apply', action='store_true')
    args = ap.parse_args()

    pack_entries = {k.lower() for k in sa.load_pack_entries(args.kr)}
    rec_map_path = TOOLS / 'kr_sysitem_recovered_map.json'
    recovered_map: dict[tuple[int, int], dict] = {}
    if rec_map_path.is_file():
        for e in json.loads(rec_map_path.read_text(encoding='utf-8')).get('entries', []):
            recovered_map[(e['item_type'], e['item_id'])] = e
    parts = []
    for i in range(4):
        p = args.srv / f'fxstock{i}.ini'
        orig = p.read_bytes()
        raw = t949.ssi_read(orig)
        parts.append((i, p, orig, parse_records(raw)))

    vis_type_ids = {
        (r['item_type'], r['item_id'])
        for _, _, _, recs in parts
        for r in recs
        if r['tail'][15] < 10 and r['item_id'] != 0
    }
    vis_ids = {iid for _, iid in vis_type_ids}
    all_keys = {r['key'] for _, _, _, recs in parts for r in recs}

    # Pick clean template records from fxstock for Golden additions
    tmpl_by_type = {}
    for _, _, _, recs in parts:
        for r in recs:
            if r['tail'][15] < 10 and r['item_type'] in (16, 14, 12) and r['tail'][14] == 1:
                if r['mid'][5] == 0 and r['mid'][6] == 0 and r['currency'] == 0:
                    tmpl_by_type.setdefault(r['item_type'], r)

    # 1. Normalize character VI names, dedup exact visible clones, enable curated hidden rows
    changed_parts: set[int] = set()
    char_renames = {
        'NV Ánh Sao': 'Ánh Sao',
        'Nhân vật Ánh Sao': 'Ánh Sao',
        'NV Thiên Sứ': 'Thiên Sứ',
        'Nhân vật Thiên Sứ': 'Thiên Sứ',
        'NV Tí Điệu': 'Tí Điệu',
        'Nhân vật Tí Điệu': 'Tí Điệu',
        'Lucy': 'Kiêu Sa',
        'Siêu Su': 'Siêu Thiên Sứ',
        'Siêu HooU': 'Siêu Tí Điệu',
        'Siêu Lei': 'Siêu Ánh Sao',
        'Siêu Lucy': 'Siêu Kiêu Sa',
        'Siêu Sang Trọng': 'Siêu Mắt Biếc',
        'Siêu Khò Khò': 'Siêu Mắt Biếc',
    }
    renamed = 0
    deduped = 0
    moved_tab = 0
    seen_visible_tuples: set[tuple] = set()
    # Keep canonical (lowest key) row per (tab, item_id, rental, currency, bundle)
    for i, _, _, recs in parts:
        for r in recs:
            # Move stray dash effect (`1600028`, type=12) out of NV tab (2,3) into H.ứng (2,9).
            if r['key'] == 1600028 and r['item_type'] == 12 and (r['tail'][15], r['tail'][16]) == (2, 3):
                r['tail'][15] = 2
                r['tail'][16] = 9
                moved_tab += 1
                changed_parts.add(i)
            nm = t949.decode(r['name'])
            if r['item_type'] == 16 and nm in char_renames:
                # Only rename Bomber150 (`990150`), never Bomber24 (`150871` = Siêu Khò Khò)!
                if nm == 'Siêu Khò Khò' and r['item_id'] != 990150:
                    pass
                else:
                    new_b = t949.encode(char_renames[nm])
                    if new_b != r['name']:
                        r['name'] = new_b
                        renamed += 1
                        changed_parts.add(i)
            if r['tail'][15] < 10 and r['item_id'] != 0:
                rental = struct.unpack_from('<H', r['mid'], 5)[0]
                sig = (r['tail'][15], r['tail'][16], r['item_id'], rental, r['currency'], r['bundle'])
                if sig in seen_visible_tuples:
                    r['tail'][15] = 255
                    r['tail'][16] = 0
                    deduped += 1
                    changed_parts.add(i)
                    continue
                seen_visible_tuples.add(sig)

    enabled = []
    enabled_by_type: dict[int, int] = {}
    enabled_by_tab: dict[tuple[int, int], int] = {}
    enabled_via_recovered = 0
    revived_expired = 0
    END_9999 = struct.pack('<8H', 9999, 12, 0, 31, 0, 0, 0, 0)
    START_1999 = struct.pack('<8H', 1999, 1, 0, 1, 0, 0, 0, 0)

    # First pass: revive expired already-visible rows.
    for i, _, _, recs in parts:
        for r in recs:
            if r['tail'][15] < 10:
                end_yr = struct.unpack_from('<H', r['tail'], 67)[0]
                if end_yr < 2027 and r['price'] > 0 and r['bundle'] > 0:
                    r['tail'][51:67] = START_1999
                    r['tail'][67:83] = END_9999
                    r['mid'][7:11] = b'\x00\x00\x00\x00'
                    r['tail'][6:10] = b'\x00\x00\x00\x00'
                    r['tail'][14] = 1
                    revived_expired += 1
                    changed_parts.add(i)

    # Second pass: unlock priced, Hangul-free hidden items (prefer permanent SKU first).
    hidden_candidates = []
    for i, _, _, recs in parts:
        for r in recs:
            if r['tail'][15] >= 10:
                rental = struct.unpack_from('<H', r['mid'], 5)[0]
                hidden_candidates.append((0 if rental == 0 else 1, r['key'], i, r))
    hidden_candidates.sort(key=lambda x: (x[0], x[1]))

    for _pref, _key, i, r in hidden_candidates:
        tp = r['item_type']
        iid = r['item_id']
        if iid == 0 or (tp, iid) in vis_type_ids:
            continue
        if r['price'] == 0 or r['bundle'] == 0:
            continue
        icon = r['icon'].decode('ascii', 'ignore')
        via_rec = False
        tab = None
        if icon not in GENERIC_ICONS:
            tab = target_tab_for_hidden(tp, icon)
            if tab is not None and not icon_exists(tp, iid, icon, pack_entries):
                tab = None
        if tab is None and (tp, iid) in recovered_map:
            rec_e = recovered_map[(tp, iid)]
            tab = target_tab_for_recovered(tp, rec_e['field_68'], rec_e.get('cate1', ''))
            via_rec = tab is not None
        if tab is None:
            continue
        nm = t949.decode(r['name'])
        if HANGUL_RE.search(nm) or '??' in nm or not nm.strip():
            continue
        # Enable! Clear any draw/limited restriction, mark listed, set active window.
        r['mid'][7:11] = b'\x00\x00\x00\x00'
        r['tail'][6:10] = b'\x00\x00\x00\x00'
        r['tail'][14] = 1
        r['tail'][15] = tab[0]
        r['tail'][16] = tab[1]
        r['tail'][51:67] = START_1999
        r['tail'][67:83] = END_9999
        vis_type_ids.add((tp, iid))
        vis_ids.add(iid)
        enabled.append((i, r['key'], tp, iid, tab, icon, nm))
        enabled_by_type[tp] = enabled_by_type.get(tp, 0) + 1
        enabled_by_tab[tab] = enabled_by_tab.get(tab, 0) + 1
        if via_rec:
            enabled_via_recovered += 1
        changed_parts.add(i)

    # 2. Append Golden hot items to fxstock3.ini (idempotent by key/item_id)
    added = []
    p3_recs = parts[3][3]
    for key, itype, iid, icon, name_vi, price, ref_price, cur, tab in GOLDEN_HOT_ITEMS:
        if key in all_keys or iid in vis_ids:
            continue
        if not icon_exists(itype, iid, icon, pack_entries):
            raise RuntimeError(f'Missing KR sprite for Golden item {icon}')
        tmpl = tmpl_by_type[itype]
        mid = bytearray(tmpl['mid'])
        mid[5:7] = b'\x00\x00'  # permanent
        mid[7:11] = b'\x00\x00\x00\x00'
        tail = bytearray(tmpl['tail'])
        tail[6:10] = b'\x00\x00\x00\x00'
        tail[14] = 1
        tail[15] = tab[0]
        tail[16] = tab[1]
        p3_recs.append({
            'key': key,
            'item_type': itype,
            'name': t949.encode(name_vi),
            'w1': key,
            'item_id': iid,
            'bundle': 1,
            'icon': icon.encode('ascii'),
            'price': price,
            'ref_price': ref_price,
            'mid': mid,
            'currency': cur,
            'tail': tail,
        })
        all_keys.add(key)
        vis_ids.add(iid)
        added.append((key, itype, iid, tab, icon, name_vi))
        changed_parts.add(3)

    print(f'Renamed chars:   {renamed}')
    print(f'Moved tabs:      {moved_tab}')
    print(f'Deduped visible: {deduped}')
    print(f'Revived expired: {revived_expired}')
    print(f'Hidden enabled:  {len(enabled)} (via_recovered={enabled_via_recovered}) by_type={dict(sorted(enabled_by_type.items()))}')
    print(f'  by_tab={dict(sorted(enabled_by_tab.items()))}')
    print(f'Golden added:    {len(added)}')
    for row in added:
        print('  +', row)
    if args.apply:
        for i, p, orig, recs in parts:
            if i in changed_parts:
                p.write_bytes(t949.ssi_write(orig, serialize_records(recs)))
                print(f'Wrote {p} ({len(recs)} records)')
    else:
        print('(dry-run — pass --apply to write)')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
