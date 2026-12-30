#!/usr/bin/env python3
"""Static audit gate for KR 00967 Shop icons and dynamic Pet L10n keys.

Checks (zero Wine required, read-only against KR client & server/shop-ssi1):
1. Every high-confidence direct-icon row in `fxstock0..3.ini` (types 13, 15,
   26, 32, 34, 59, 60 — after applying the exact same normalization rules as
   `kr_wire::kr00967::f4_shop_mypage::normalize_kr00967_icon`) resolves to a
   real entry across `fx`, `CharTE`, `EmoTE`, `FxAsset`, `FxContents`, and
   `FxDesktop` (only explicitly listed known-unpacked exceptions are skipped).
2. Every `PetNNN` (`item_type == 59`) present in `fxstock0..3.ini` (plus
   Dragoni `Pet004`) has an exact canonical `Pet_AbilityDesc_PetNNN` key in
   KR `csysstr.ssd` OR `tools/l10n_v5_overrides.json` `extra_keys`.
3. Every visible row (`tab[0] < 10`) in `server/shop-ssi1/fxstock0..3.ini` has
   zero Hangul leftovers, zero raw-key patterns, zero `??`, zero duplicate keys,
   zero `bundle == 0`, and zero empty icon paths.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import struct
import sys
import zlib

TOOLS = Path(__file__).resolve().parent
REPO = TOOLS.parent
DEFAULT_KR = Path('/home/admin/boom/clients/kr-00967')
DEFAULT_SRV = REPO / 'server/shop-ssi1'
DEFAULT_OVERRIDES = TOOLS / 'l10n_v5_overrides.json'

PACK_STEMS = ('fx', 'CharTE', 'EmoTE', 'FxAsset', 'FxContents', 'FxDesktop')

# Categories whose icon strings are resolved by `normalize_kr00967_icon` and
# then loaded directly from KR `.idx` archives (not replaced via field_56/68/80).
DIRECT_ICON_TYPES = frozenset({13, 15, 20, 26, 32, 34, 59, 60})

# Verified upstream rows with no matching sprite in KR 00967 `.idx` archives.
# Keep this allowlist narrow so any newly broken icon fails the gate immediately.
KNOWN_MISSING_DIRECT_ICONS = frozenset({
    # Hidden `tab=(255, 0)` rows with no sprite in KR 00967 `.idx`
    (13, 'Item/CharDeco'),
    (15, 'NULL'),
    (26, 'Icon/Icon_100WonSet'),
    (26, 'Icon/Item1000WonSet'),
    (26, 'Icon/Item500WonSet'),
    (26, 'Icon/Item700WonSet'),
    (26, 'Icon/Item700WonSet_Mon'),
    (32, 'ExcCoupon_yellow'),
    (32, 'ItemQtrigger_Jewelcandy'),
    (32, 'Itemtrigger_featherBlack'),
    (32, 'Itemtrigger_featherBlue'),
    (32, 'Itemtrigger_featherRed'),
    (32, 'Itemtrigger_featherYellow'),
    # Visible/hidden upstream rows with no direct sprite entry
    (32, 'BombQItem'),
    (32, 'Icon/QuestPetEgg'),
    (32, 'QuestPetEgg'),
})

PET_SUFFIX_FIXES = frozenset({'001', '002', '003', '005', '010', '012', '013'})
SPEAKER_LINE_FIXES = frozenset({
    'LineFriends/ItemSpeaker_Line_Boss',
    'LineFriends/ItemSpeaker_Line_Brown',
    'LineFriends/ItemSpeaker_Line_Choco',
    'LineFriends/ItemSpeaker_Line_Cony',
    'LineFriends/ItemSpeaker_Line_James',
})
SPEAKER_CASE_FIXES = {
    'Icon/ItemSpeaker_star': 'Item/ItemSpeaker_star',
    'Item/ItemSpeaker_christmas_hat': 'Item/ItemSpeaker_Christmas_Hat',
    'Item/ItemSpeaker_christmas_snowman': 'Item/ItemSpeaker_Christmas_SnowMan',
    'Item/ItemSpeaker_christmas_tree': 'Item/ItemSpeaker_Christmas_Tree',
}
SET_CASE_FIXES = {
    'Icon/SetCharDeco_0073Icon': 'Icon/SetCharDeco_0073icon',
    'Icon/SetHanarum_0006icon': 'Icon/SetHanarum_0006Icon',
    'Icon/Set_DecorationIcon': 'Icon/Set_decorationicon',
    'Icon/set_defaulticon': 'Icon/Set_defaulticon',
}
# `CA.exe 0x11e02b4 -> 0x1169f20` unconditionally formats `Icon/%s` for `item_type == 32`.
# Strip redundant `Icon/` prefixes so CA.exe never loads `Icon/Icon/...`.
TYPE32_STRIP_ICON_PREFIX = frozenset({
    'Icon/ExcCoupon_Blue',
    'Icon/ExcCoupon_Green',
    'Icon/ExcCoupon_Red',
    'Icon/Monthly_Speaker',
})


def normalize_kr00967_icon(item_type: int, item_id: int, icon: str) -> str:
    """Mirror `kr_wire::kr00967::f4_shop_mypage::normalize_kr00967_icon`."""
    if item_type == 59:
        if icon.startswith('Item/Pet') and icon[len('Item/Pet'):] in PET_SUFFIX_FIXES:
            return 'Item/ItemPet' + icon[len('Item/Pet'):]
        if item_id == 150_151 and icon == 'Item/AvatarDeco':
            return 'Item/ItemPet004'
    elif item_type == 60 and icon == 'ItemItemPetKey':
        return 'Item/ItemPetKey'
    elif item_type == 34 and icon in ('ItemHammer11', 'ItemHammer12'):
        return 'Icon/' + icon
    elif item_type == 34 and icon == 'Icon/ItemHammer16':
        return 'Icon/ItemHammer08'
    elif item_type == 34 and icon == 'Icon/ItemHammer':
        return 'Icon/ItemHammer13'
    elif item_type == 15:
        if icon in SPEAKER_CASE_FIXES:
            return SPEAKER_CASE_FIXES[icon]
        if icon in SPEAKER_LINE_FIXES:
            return 'Item/' + icon[len('LineFriends/'):]
    elif item_type == 32 and icon == 'IconRedJamStone':
        return 'RedJamStone'
    elif item_type == 32 and icon in TYPE32_STRIP_ICON_PREFIX:
        return icon[len('Icon/'):]
    elif item_type == 13 and icon == 'Item/LucciBagX50':
        return 'Item/LucciBagx50'
    elif item_type == 20 and icon == 'Item/MotionBlur':
        return 'Item/AdvMotionBlur'
    elif item_type == 26 and icon in SET_CASE_FIXES:
        return SET_CASE_FIXES[icon]
    return icon


def parse_fxstock_ssi1(path: Path) -> list[dict]:
    blob = path.read_bytes()
    raw = None
    for off in (8, 12, 16):
        if off + 10 > len(blob):
            continue
        try:
            slen = struct.unpack_from('<I', blob, off + 1)[0]
            if off + 5 + slen == len(blob) and blob[off + 5] == 1:
                ulen = struct.unpack_from('<I', blob, off + 6)[0]
                data = zlib.decompress(blob[off + 10:])
                if len(data) == ulen:
                    raw = data
                    break
        except Exception:
            continue
    if raw is None:
        raise ValueError(f'Cannot decompress fxstock SSI1 stream: {path}')
    cur = 0

    def r32() -> int:
        nonlocal cur
        v = struct.unpack_from('<I', raw, cur)[0]
        cur += 4
        return v

    def take(n: int) -> bytes:
        nonlocal cur
        s = raw[cur:cur + n]
        cur += n
        return s

    rows = []
    for _ in range(r32()):
        key = r32()
        item_type = take(1)[0]
        name_bytes = take(r32())
        _w1 = r32()
        item_id = r32()
        bundle = r32()
        icon = take(r32()).decode('ascii', 'replace')
        price = r32()
        ref_price = r32()
        _mid = take(12)
        currency = take(1)[0]
        tail = take(15 + 68)
        rows.append({
            'key': key,
            'item_type': item_type,
            'name_bytes': name_bytes,
            'item_id': item_id,
            'bundle': bundle,
            'icon': icon,
            'price': price,
            'ref_price': ref_price,
            'currency': currency,
            'tab': (tail[15], tail[16]),
        })
    if cur != len(raw):
        raise ValueError(f'Trailing bytes in fxstock stream {path}: {len(raw) - cur}')
    return rows


def parse_csysstr_keys(path: Path) -> set[str]:
    if str(TOOLS) not in sys.path:
        sys.path.insert(0, str(TOOLS))
    import l10n_949x as t949

    raw = t949.ssi_read(path.read_bytes())
    count = struct.unpack_from('<H', raw, 0)[0]
    cur = 2
    keys: set[str] = set()
    for _ in range(count):
        klen = struct.unpack_from('<I', raw, cur)[0]
        cur += 4
        keys.add(raw[cur:cur + klen].decode('ascii', 'replace'))
        cur += klen
        vlen = struct.unpack_from('<I', raw, cur)[0]
        cur += 4 + vlen
    if cur != len(raw):
        raise ValueError(f'Trailing bytes in csysstr.ssd: {len(raw) - cur}')
    return keys


def load_pack_entries(kr_root: Path) -> set[str]:
    if str(TOOLS) not in sys.path:
        sys.path.insert(0, str(TOOLS))
    import kr_table_decode as td

    entries: set[str] = set()
    for stem in PACK_STEMS:
        entries.update(td.Pack(kr_root, stem).entries.keys())
    return entries


def check_rust_parity(rust_file: Path) -> list[str]:
    """Ensure every Python normalization literal appears in Rust."""
    src = rust_file.read_text(encoding='utf-8')
    missing = []
    for suf in sorted(PET_SUFFIX_FIXES):
        if f'b"{suf}"' not in src:
            missing.append(f'pet suffix {suf}')
    for icon in sorted(SPEAKER_LINE_FIXES | TYPE32_STRIP_ICON_PREFIX):
        if f'b"{icon}"' not in src:
            missing.append(f'icon literal {icon}')
    for lit in (
        'ItemItemPetKey',
        'Item/AdvMotionBlur',
        'Item/MotionBlur',
        'Item/LucciBagX50',
        'Item/LucciBagx50',
        'Icon/ItemHammer16',
        'Icon/ItemHammer08',
        'IconRedJamStone',
        'RedJamStone',
        *SPEAKER_CASE_FIXES.keys(),
        *SPEAKER_CASE_FIXES.values(),
        *SET_CASE_FIXES.keys(),
        *SET_CASE_FIXES.values(),
    ):
        if f'b"{lit}"' not in src:
            missing.append(f'literal {lit}')
    return missing


def load_bomber_attr_map(kr_root: Path) -> dict[int, str]:
    """Parse `FxContents/Attr/BomberAttr` (`0xB34030`) -> `{char_id: 'C02'}`."""
    if str(TOOLS) not in sys.path:
        sys.path.insert(0, str(TOOLS))
    import kr_table_decode as td

    raw = td.Pack(kr_root, 'FxContents').read('Attr/BomberAttr')
    mapping: dict[int, str] = {}
    pos = 0
    while True:
        idx = raw.find(b'Character/', pos)
        if idx < 4:
            break
        slen = struct.unpack_from('<I', raw, idx - 4)[0]
        if 10 <= slen <= 30:
            s = raw[idx:idx + slen].decode('ascii', 'replace')
            after = idx + slen
            cid = struct.unpack_from('<I', raw, after)[0]
            if s.startswith('Character/C'):
                mapping[cid] = s[len('Character/'):]
            pos = after + 4
        else:
            pos = idx + 10
    return mapping


def check_rust_stock_items_parity(
    stock_items_file: Path,
    bomber_attr: dict[int, str],
    entries_lower: set[str],
) -> list[str]:
    """Verify `stock_items.rs` indirect S->C 51 mappings resolve real KR sprites."""
    src = stock_items_file.read_text(encoding='utf-8')
    issues: list[str] = []
    m = re.search(r'let\s+character\s*=\s*match\s+char_hint\s*\{([^}]*)\}', src)
    if not m:
        issues.append('missing type=19 char_hint fallback match in stock_items.rs')
    else:
        block = m.group(1)
        if '[2, 6, 8]' in block or '2 | 6 | 8' in block:
            issues.append('type=19 fallback still uses broken char_id 2 (Character/C03, 0 icons)')
        fb = re.search(r'\[([0-9,\s]+)\]\[item_id', block)
        if not fb:
            issues.append('missing type=19 fallback array in stock_items.rs')
        else:
            cids = [int(x.strip()) for x in fb.group(1).split(',') if x.strip()]
            slot_codes = {1: 10, 10: 21, 11: 41}
            for cid in cids:
                code = bomber_attr.get(cid)
                if not code or not code.startswith('C'):
                    issues.append(f'type=19 fallback char_id={cid} missing from Attr/BomberAttr')
                    continue
                axx = f'A{code[1:]}'
                for slot, scode in slot_codes.items():
                    for seq in (3, 4, 5, 6):
                        p = f'icon/{axx}_{scode:02d}_{seq:04d}icon'.lower()
                        if p not in entries_lower:
                            issues.append(f'type=19 missing sprite for char_id={cid} ({axx}) slot={slot} seq={seq}: {p}')
    if '12 | 20 =>' not in src:
        issues.append('stock_items.rs does not handle cat=20 (MotionBlur plus) alongside cat=12')
    if 'b"bc "' not in src:
        issues.append('stock_items.rs infer_avatar_slot_kind missing Vietnamese "bc " face prefix')
    collapsed = re.sub(r'\s+', '', src).replace(',)', ')')
    if 'unwrap_or((0,7,item_id%68))' not in collapsed and '3=>(0,7,item_id%68)' not in collapsed:
        issues.append('stock_items.rs type=3 Emotion must use % 68 fallback (Emotion_H068..079 missing in EmoTE.idx)')
    for t_check in ('lookup_recovered_sysitem(10, item_id)', 'lookup_recovered_sysitem(14, item_id)', 'lookup_recovered_sysitem(19, item_id)', 'lookup_recovered_sysitem(item_type, item_id)', 'lookup_recovered_sysitem(3, item_id)'):
        if t_check not in src:
            issues.append(f'stock_items.rs missing {t_check}')
    if 'if letter_idx == 8' not in src or '2 + (item_id % 5)' not in src:
        issues.append('stock_items.rs type=12/20 CharDeco_I must skip missing I0001 (use 2 + item_id % 5)')
    return issues


def audit_indirect_icons(
    kr_rows: list[dict],
    srv_rows: list[dict],
    entries_lower: set[str],
    bomber_attr: dict[int, str],
    stock_items_file: Path | None,
) -> dict:
    """Audit indirect S->C 51 icon mappings (types 10, 12, 14, 18, 19, 20)."""
    broken_indirect: list[str] = []
    # 1. type=14 (Bomb%03dIcon)
    for r in srv_rows:
        if r['item_type'] != 14 or r['tab'][0] >= 10:
            continue
        m = re.match(r'^(?:Item|Icon)/Bomb(\d+)$', r['icon'])
        if m:
            idx = int(m.group(1))
        elif 20_001 <= r['item_id'] <= 20_060:
            idx = r['item_id'] - 20_000
        else:
            idx = 1 + (r['item_id'] % 60)
        p = f'icon/bomb{idx:03d}icon'
        if p not in entries_lower:
            broken_indirect.append(f"bomb:{r['key']}:{r['item_id']}:{p}")
    # 2. type=18 (IDDeco -> Icon/ItemIDdeco_C%04d)
    for r in srv_rows:
        if r['item_type'] != 18 or r['tab'][0] >= 10:
            continue
        if r['icon'] == 'Item/AvatarDeco' and r['key'] == 1_700_007:
            # Verified upstream KR 00967 placeholder row (`153386`, 잠자리 아이디치장);
            # stock_items.rs falls back to `(1, 0, 0)` -> `Icon/ItemIDdeco_C0001`.
            if 'icon/itemiddeco_c0001' not in entries_lower:
                broken_indirect.append('iddeco_fallback:icon/itemiddeco_c0001')
            continue
        m = re.search(r'(\d+)$', r['icon'])
        if not m:
            broken_indirect.append(f"iddeco:{r['key']}:{r['icon']}")
            continue
        p = f'icon/itemiddeco_c{int(m.group(1)):04d}'
        if p not in entries_lower:
            broken_indirect.append(f"iddeco:{r['key']}:{r['icon']}->{p}")
    # 3. type=12/20 MotionBlur I0002..I0006 & explicit CharDeco_*
    for idx in range(2, 7):
        p = f'icon/chardeco_i{idx:04d}icon'
        if p not in entries_lower:
            broken_indirect.append(f'motionblur_fallback:{p}')
    for r in srv_rows:
        if r['item_type'] in (12, 20) and r['tab'][0] < 10 and 'CharDeco_' in r['icon']:
            m = re.search(r'CharDeco_([A-Z])(\d+)', r['icon'])
            if m:
                p = f'icon/chardeco_{m.group(1)}{int(m.group(2)):04d}icon'.lower()
                if p not in entries_lower:
                    broken_indirect.append(f"chardeco:{r['key']}:{r['icon']}->{p}")
    # 4. type=19 eyewear fallback (char_id=6 -> A02_50_0001..0004)
    for seq in range(1, 5):
        p = f'icon/a02_50_{seq:04d}icon'
        if p not in entries_lower:
            broken_indirect.append(f'eyewear_fallback:{p}')
    # 5. type=3 Emotion (`Icon/Emotion_H%03dIcon`, contiguous 000..=067 in EmoTE.idx)
    for r in srv_rows:
        if r['item_type'] != 3 or r['tab'][0] >= 10:
            continue
        seq = r['item_id'] % 68
        p = f'icon/emotion_h{seq:03d}icon'
        if p not in entries_lower:
            broken_indirect.append(f"emotion:{r['key']}:{r['item_id']}:{p}")
    # 5. Rust stock_items.rs parity against Attr/BomberAttr & CharTE
    stock_issues = (
        check_rust_stock_items_parity(stock_items_file, bomber_attr, entries_lower)
        if stock_items_file and stock_items_file.is_file()
        else []
    )
    # 6. Validate recovered Nexon 1-to-1 map (`tools/kr_sysitem_recovered_map.json`)
    recovered_map_path = TOOLS / 'kr_sysitem_recovered_map.json'
    recovered_count = 0
    if recovered_map_path.is_file():
        rec_data = json.loads(recovered_map_path.read_text(encoding='utf-8'))
        slot_codes_19 = {1: 10, 2: 20, 3: 30, 4: 40, 5: 50, 6: 60, 10: 21, 11: 41, 12: 22}
        for e in rec_data.get('entries', []):
            recovered_count += 1
            t = e['item_type']
            f56, f68, f80 = e['field_56'], e['field_68'], e['field_80']
            if t == 14:
                p = f'icon/bomb{f80:03d}icon'
            elif t == 12:
                p = f'icon/chardeco_{chr(65 + f68)}{f80:04d}icon'.lower()
            elif t == 10:
                if f68 not in (1, 4, 6, 7) or f56 == 0:
                    broken_indirect.append(f"recovered_slotdeco:{e['item_id']}:{f56}:{f68}")
                    continue
                p = f'icon/slot{f68:02d}_{f56:04d}icon'
            elif t == 3:
                p = f'icon/emotion_{chr(65 + f68)}{f80:03d}icon'.lower()
            elif t == 19:
                code = bomber_attr.get(f56)
                sc = slot_codes_19.get(f68)
                if not code or not sc:
                    broken_indirect.append(f"recovered_avatar:{e['item_id']}:{f56}:{f68}:{f80}")
                    continue
                p = f'icon/a{code[1:]}_{sc:02d}_{f80:04d}icon'.lower()
            else:
                continue
            if p not in entries_lower:
                broken_indirect.append(f"recovered:{t}:{e['item_id']}:{p}")
    # 7. Informational count for type=10 SlotDeco rows lacking authoritative field_80
    slot_deco_unmapped = sum(
        1
        for r in srv_rows
        if r['item_type'] == 10
        and r['tab'][0] < 10
        and r['icon'] in ('Item/SlotDeco', 'Icon/SlotDeco')
        and not (r['tab'][0] == 3 and 2 <= r['tab'][1] <= 5)
    )
    return {
        'broken_indirect_icons': sorted(set(broken_indirect)),
        'stock_items_issues': stock_issues,
        'recovered_sysitem_entries': recovered_count,
        'slot_deco_unmapped_rows': slot_deco_unmapped,
    }


def audit_shop_and_pet_l10n(
    kr_root: Path = DEFAULT_KR,
    srv_dir: Path = DEFAULT_SRV,
    overrides_path: Path = DEFAULT_OVERRIDES,
    rust_file: Path | None = REPO / 'rust/crates/kr-wire/src/kr00967/f4_shop_mypage/fxstock.rs',
    stock_items_file: Path | None = REPO / 'rust/crates/kr-wire/src/kr00967/f4_shop_mypage/stock_items.rs',
) -> dict:
    if str(TOOLS) not in sys.path:
        sys.path.insert(0, str(TOOLS))
    import l10n_949x as t949

    entries = load_pack_entries(kr_root)
    entries_lower = {e.lower() for e in entries}
    bomber_attr = load_bomber_attr_map(kr_root)
    kr_keys = parse_csysstr_keys(kr_root / 'csysstr.ssd')
    overrides = json.loads(overrides_path.read_text(encoding='utf-8'))
    extra_keys = set(overrides.get('extra_keys', {}).keys())

    kr_rows = [r for i in range(4) for r in parse_fxstock_ssi1(kr_root / f'fxstock{i}.ini')]
    srv_rows = [r for i in range(4) for r in parse_fxstock_ssi1(srv_dir / f'fxstock{i}.ini')]

    broken_direct: set[tuple[int, str]] = set()
    pet_nums: set[str] = {'Pet004'}
    normalized_count = 0
    for r in kr_rows:
        orig_icon = r['icon']
        norm_icon = normalize_kr00967_icon(r['item_type'], r['item_id'], orig_icon)
        if norm_icon != orig_icon:
            normalized_count += 1
        if r['item_type'] == 59:
            m = re.search(r'(Pet\d+)', norm_icon)
            if m:
                pet_nums.add(m.group(1))
        # `item_type == 32` formats `Icon/%s` inside CA.exe (`0x1169f20`).
        lookup_icon = f'Icon/{norm_icon}' if r['item_type'] == 32 and norm_icon else norm_icon
        if (
            r['item_type'] in DIRECT_ICON_TYPES
            and norm_icon
            and lookup_icon not in entries
            and (r['item_type'], norm_icon) not in KNOWN_MISSING_DIRECT_ICONS
        ):
            broken_direct.add((r['item_type'], norm_icon))

    missing_pet_desc = sorted(
        f'Pet_AbilityDesc_{p}'
        for p in pet_nums
        if f'Pet_AbilityDesc_{p}' not in kr_keys and f'Pet_AbilityDesc_{p}' not in extra_keys
    )

    visible_srv = [r for r in srv_rows if r['tab'][0] < 10]
    seen_keys: set[int] = set()
    dup_keys: list[int] = []
    zero_bundles: list[int] = []
    empty_icons: list[int] = []
    hangul_names: list[tuple[int, str]] = []
    raw_key_names: list[tuple[int, str]] = []
    garbled_names: list[tuple[int, str]] = []
    for r in visible_srv:
        k = r['key']
        if k in seen_keys:
            dup_keys.append(k)
        seen_keys.add(k)
        if r['bundle'] == 0:
            zero_bundles.append(k)
        if not r['icon']:
            empty_icons.append(k)
        try:
            txt = t949.decode(r['name_bytes']) if hasattr(t949, 'decode') else r['name_bytes'].decode('cp949', 'replace')
        except Exception:
            txt = r['name_bytes'].decode('cp949', 'replace')
        if re.search(r'[\uac00-\ud7af]', txt):
            hangul_names.append((k, txt))
        if re.search(r'[A-Za-z]+_[A-Za-z0-9_]{3,}', txt):
            raw_key_names.append((k, txt))
        if '??' in txt:
            garbled_names.append((k, txt))

    rust_parity_missing = check_rust_parity(rust_file) if rust_file and rust_file.is_file() else []
    indirect = audit_indirect_icons(kr_rows, srv_rows, entries_lower, bomber_attr, stock_items_file)

    ok = not (
        broken_direct
        or missing_pet_desc
        or dup_keys
        or zero_bundles
        or empty_icons
        or hangul_names
        or raw_key_names
        or garbled_names
        or rust_parity_missing
        or indirect['broken_indirect_icons']
        or indirect['stock_items_issues']
    )
    return {
        'ok': ok,
        'kr_rows': len(kr_rows),
        'srv_visible_rows': len(visible_srv),
        'normalized_rows': normalized_count,
        'broken_direct_icons': sorted(broken_direct),
        'known_missing_direct_icons_count': len(KNOWN_MISSING_DIRECT_ICONS),
        'pet_icons_checked': len(pet_nums),
        'missing_pet_ability_desc': missing_pet_desc,
        'dup_keys': dup_keys,
        'zero_bundles': zero_bundles,
        'empty_icons': empty_icons,
        'hangul_names': hangul_names,
        'raw_key_names': raw_key_names,
        'garbled_names': garbled_names,
        'rust_parity_missing': rust_parity_missing,
        **indirect,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--kr', type=Path, default=DEFAULT_KR)
    parser.add_argument('--srv', type=Path, default=DEFAULT_SRV)
    parser.add_argument('--overrides', type=Path, default=DEFAULT_OVERRIDES)
    parser.add_argument('--json-out', type=Path)
    args = parser.parse_args()
    report = audit_shop_and_pet_l10n(args.kr, args.srv, args.overrides)
    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if report['ok'] else 1


if __name__ == '__main__':
    raise SystemExit(main())
