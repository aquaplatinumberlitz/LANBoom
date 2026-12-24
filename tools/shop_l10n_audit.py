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
DIRECT_ICON_TYPES = frozenset({13, 15, 26, 32, 34, 59, 60})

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
    (32, 'IconRedJamStone'),
    (32, 'QuestPetEgg'),
    (34, 'Icon/ItemHammer'),
    (34, 'Icon/ItemHammer16'),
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
TYPE32_ADD_ICON_PREFIX = frozenset({
    'ItemDIYCoin',
    'ItemDiamond00',
    'ItemDiamond01',
    'ItemDiamond02',
    'ItemDiamond03',
    'ItemDice',
    'ItemQtrigger_Ring',
    'ItemQtrigger_Violet',
    'ItemStarSeed',
    'Item_Stamp',
    'Itemtrigger_Green',
    'Itemtrigger_Red',
    'Itemtrigger_cube01',
    'Itemtrigger_cube02',
    'Itemtrigger_cube03',
    'Itemtrigger_cube04',
    'Itemtrigger_pyramid01',
    'Itemtrigger_pyramid02',
    'Itemtrigger_pyramid03',
    'Itemtrigger_pyramid04',
    'Itemtrigger_pyramid05',
    'Itemtrigger_pyramid06',
    'Itemtrigger_pyramid07',
    'Itemtrigger_pyramid08',
    'LeiTicket',
    'RPG_ItemJewelR_004',
    'itemlure',
    'itemreel',
    'note_blue',
    'note_green',
    'note_orange',
    'note_sblue',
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
    elif item_type == 15:
        if icon in SPEAKER_CASE_FIXES:
            return SPEAKER_CASE_FIXES[icon]
        if icon in SPEAKER_LINE_FIXES:
            return 'Item/' + icon[len('LineFriends/'):]
    elif item_type == 32 and icon in TYPE32_ADD_ICON_PREFIX:
        return 'Icon/' + icon
    elif item_type == 13 and icon == 'Item/LucciBagX50':
        return 'Item/LucciBagx50'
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
    for icon in sorted(SPEAKER_LINE_FIXES | TYPE32_ADD_ICON_PREFIX):
        if f'b"{icon}"' not in src:
            missing.append(f'icon literal {icon}')
    for lit in (
        'ItemItemPetKey',
        'Item/LucciBagX50',
        'Item/LucciBagx50',
        *SPEAKER_CASE_FIXES.keys(),
        *SPEAKER_CASE_FIXES.values(),
        *SET_CASE_FIXES.keys(),
        *SET_CASE_FIXES.values(),
    ):
        if f'b"{lit}"' not in src:
            missing.append(f'literal {lit}')
    return missing


def audit_shop_and_pet_l10n(
    kr_root: Path = DEFAULT_KR,
    srv_dir: Path = DEFAULT_SRV,
    overrides_path: Path = DEFAULT_OVERRIDES,
    rust_file: Path | None = REPO / 'rust/crates/kr-wire/src/kr00967/f4_shop_mypage.rs',
) -> dict:
    if str(TOOLS) not in sys.path:
        sys.path.insert(0, str(TOOLS))
    import l10n_949x as t949

    entries = load_pack_entries(kr_root)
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
        if (
            r['item_type'] in DIRECT_ICON_TYPES
            and norm_icon
            and norm_icon not in entries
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
