//! Map localized stock rows to the native SysItem fields used by Shop and MyPage.
use super::{SysItemCatalogRecord, fxstock::visit_fxstock_records};
use std::io;

fn parse_trailing_digits(bytes: &[u8]) -> Option<u32> {
    let end = bytes.len();
    let mut start = end;
    while start > 0 && bytes[start - 1].is_ascii_digit() {
        start -= 1;
    }
    if start == end {
        return None;
    }
    std::str::from_utf8(&bytes[start..end]).ok()?.parse().ok()
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn infer_avatar_slot_kind(name: &[u8]) -> u32 {
    // Fallback for uncategorized rows only. 10 -> 21 (outfit), 11 -> 41 (hat).
    let lower: Vec<u8> = name.iter().map(|b| b.to_ascii_lowercase()).collect();
    if contains_bytes(&lower, b"wing")
        || contains_bytes(&lower, b"scarf")
        || contains_bytes(&lower, b"bag")
        || contains_bytes(&lower, b"c\xc7\x6dnh")
        || contains_bytes(name, &[0xb3, 0xaf, 0xb0, 0xb3]) // 날개
        || contains_bytes(name, &[0xbd, 0xba, 0xc4, 0xab, 0xc7, 0xc1])
    // 스카프
    {
        return 5;
    }
    if lower.starts_with(b"bc ")
        || contains_bytes(&lower, b"glass")
        || contains_bytes(&lower, b"face")
        || contains_bytes(&lower, b"eye")
        || contains_bytes(&lower, b"mask")
        || contains_bytes(name, &[0xbe, 0xc8, 0xb0, 0xe6]) // 안경
        || contains_bytes(name, &[0xbe, 0xf3, 0xb1, 0xbc]) // 얼굴
        || contains_bytes(name, &[0xc7, 0xa5, 0xc1, 0xa4]) // 표정
        || contains_bytes(name, &[0xbf, 0xad, 0xb9, 0xde, 0xbe, 0xc6])
    // 열받아
    {
        return 1;
    }
    if contains_bytes(&lower, b"shirt")
        || contains_bytes(&lower, b"suit")
        || contains_bytes(&lower, b"dress")
        || contains_bytes(&lower, b"outfit")
        || contains_bytes(&lower, b"coat")
        || contains_bytes(&lower, b"\xc7\x4do") // Áo (949x)
        || contains_bytes(name, &[0xbf, 0xca]) // 옷
        || contains_bytes(name, &[0xb1, 0xb3, 0xba, 0xb9]) // 교복
        || contains_bytes(name, &[0xb8, 0xe9, 0x54]) // 면T
        || contains_bytes(name, &[0xbf, 0xf8, 0xc7, 0xc7, 0xbd, 0xba])
    // 원피스
    {
        return 10;
    }
    11
}

/// LANBoom limits for native `type == 13` expansion items (`sub_11A95F0`).
/// - `counter == 0` (`sub_13E5020` / `sub_13E5000`): character equip-extension corners (`0..=4`,
///   each corner unlocks a 2x2 cluster of 4 slots around the character; `4 * ext_slots + 8`).
/// - `counter == 1` (`sub_13E4FD0` / `sub_13E4FB0`): inventory bag pages (`20..=40`, 8 slots/page).
///
/// Native type 13 also includes unrelated currency bags.
pub const MAX_EXT_SLOTS: u8 = 4;
pub fn ext_slot_increment(sys_id: u32) -> u8 {
    match sys_id {
        10_006 => 1,
        _ => 0,
    }
}

pub const MAX_BAG_PAGES: u16 = 40;
pub fn bag_page_increment(sys_id: u32) -> u16 {
    match sys_id {
        10_016 => 1,
        153_448 => 3, // Túi vật phẩm X3 (fxstock2.ini key 1700008, Item/ItemBagX3)
        152_703 => 5,
        152_689 => 10,
        _ => 0,
    }
}

// KR 00967 fxstock: outfit names ending in 의상, 드레스, 패딩, 예복 or 연미복
// outside avatar tabs 2/4..7, plus 사또복. IDs survive localization and
// hidden aliases. This identifies the layer only, not the exact artwork.
fn event_outfit(item_id: u32) -> bool {
    const OUTFITS: &[u32] = &[
        31042, 35102, 35537, 35575, 35580, 35592, 35779, 35902, 36007, 36014, 36056, 36059, 36066,
        36164, 36263, 36369, 150026, 150029, 150791, 150794, 150862, 150864, 150927, 151050,
        151087, 151091, 151162, 151166, 151293, 151298, 151458, 151462, 151523, 151549, 151719,
        151759, 151765, 151832, 151870, 151954, 151958, 152061, 152116, 152120, 152167, 152172,
        152188, 152201, 152214, 152233, 152289, 152299, 152315, 152322, 152339, 152376, 152435,
        152449, 152494, 152540, 152549, 152586, 152608, 152611, 152692, 152697, 152713, 152717,
        152851, 152863, 152899, 152907, 152964, 153004, 153008, 153028, 153029, 153068, 153072,
        153082, 153160, 153167, 153186, 153318, 153322, 153399, 153403, 153431, 153486, 153489,
        153518, 153556, 153567, 153595, 153597, 153619, 153677, 700003, 700009,
    ];
    OUTFITS.binary_search(&item_id).is_ok()
}

fn avatar_set_fields(item_id: u32) -> Option<(u32, u32, u32)> {
    // (hat, outfit, expression, character, hat index, outfit index, face index).
    // Some sets do not include a face. Indices are independent per layer.
    const SETS: [[u32; 7]; 7] = [
        [153201, 153202, 153203, 10, 4, 4, 2],
        [152385, 152387, 152386, 9, 14, 14, 11],
        [150154, 150155, 150156, 6, 3009, 3009, 3009],
        [151560, 151561, 0, 9, 3, 3, 0],
        [36196, 36195, 36194, 121, 5, 1, 3],
        [150361, 150360, 0, 123, 3008, 3008, 0],
        [35586, 35585, 0, 6, 29, 30, 0],
    ];
    for [hat, shirt, face, c, h, s, f] in SETS {
        if item_id == hat {
            return Some((c, 11, h));
        }
        if item_id == shirt {
            return Some((c, 10, s));
        }
        if face != 0 && item_id == face {
            return Some((c, 1, f));
        }
    }
    // Captain sunglasses live in the eyewear layer, despite the Shop face tab.
    (item_id == 150362).then_some((123, 5, 3003))
}

/// A numbered stock icon takes precedence over a generic alias.  The KR 00967
/// CharTE catalog contains numbered bomb art through `Bomb737`; keeping the
/// native suffix prevents valid high-number rows such as Bomb295/Bomb310 from
/// falling back to the legacy item-id heuristic.
pub fn stock_bomb_index(icon: &[u8]) -> Option<u32> {
    let digits = icon
        .strip_prefix(b"Item/Bomb")
        .or_else(|| icon.strip_prefix(b"Icon/Bomb"))?;
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    parse_trailing_digits(digits).filter(|&n| (1..=737).contains(&n))
}

fn infer_sysitem_fields(
    item_type: u8,
    item_id: u32,
    icon: &[u8],
    name: &[u8],
    char_hint: u16,
    shop_tab: [u8; 2],
) -> (u32, u32, u32) {
    match item_type {
        // Bomber character unlock items (`cat = 16`): `CSysItem +0x38` matches character ID
        // (`0..=11`, `120..=131`, `150..=151`, `3000..=3004`; `0x00C6FD30` -> `0x007AEB00`).
        // Characters `8..=11` (`Sue`, `HooU`, `Lei`, `Lucy`) additionally require
        // `field_68 == char_id` and `field_80 == 3` in `sub_1181B20` (`0x1181B20`).
        16 => {
            let char_id = if item_id == 153_047 {
                10
            } else if let Some(suffix) = icon
                .strip_prefix(b"Item/Bomber")
                .or_else(|| icon.strip_prefix(b"Item/bomber"))
                && let Ok(s) = std::str::from_utf8(suffix)
                && let Ok(raw_idx) = s.parse::<u32>()
            {
                if (0..=11).contains(&raw_idx) || matches!(raw_idx, 150 | 151) {
                    raw_idx
                } else if (20..=31).contains(&raw_idx) {
                    100 + raw_idx
                } else {
                    0
                }
            } else {
                0
            };
            if (8..=11).contains(&char_id) {
                (char_id, char_id, 3)
            } else {
                (char_id, 0, 0)
            }
        }
        // 0x11A95F0: limit, increment, counter (0 = equip extension corners, 1 = inventory pages).
        13 if ext_slot_increment(item_id) != 0 => (
            u32::from(MAX_EXT_SLOTS),
            u32::from(ext_slot_increment(item_id)),
            0,
        ),
        13 if bag_page_increment(item_id) != 0 => (
            u32::from(MAX_BAG_PAGES),
            u32::from(bag_page_increment(item_id)),
            1,
        ),
        // Slot decorations (`cat = 10`): `sub_1169440 -> 0x00B98CF0` formats
        // `"Icon/Slot%02d_%04dIcon"` with `(field_68=slot_code, field_56=deco_id)`.
        10 => super::kr_sysitem_map::lookup_recovered_sysitem(10, item_id).unwrap_or((0, 0, 0)),
        // Bomb skins (`cat = 14`): `sub_1168A90(field_80)` formats `"Icon/Bomb%03dIcon"`.
        // Prefer explicit `fxstock` art, then exact recovered Nexon CDN mapping,
        // then the legacy item-id fallback for still-unmapped generic aliases.
        14 => {
            if let Some(bomb_idx) = stock_bomb_index(icon) {
                (0, 0, bomb_idx)
            } else if let Some(fields) =
                super::kr_sysitem_map::lookup_recovered_sysitem(14, item_id)
            {
                fields
            } else {
                let bomb_idx = if (20_001..=20_060).contains(&item_id) {
                    item_id - 20_000
                } else {
                    1 + (item_id % 60)
                };
                (0, 0, bomb_idx)
            }
        }
        // Avatar cosmetics (`cat = 19`): `sub_1168F80(dst, field_68, field_80, field_56)`
        // -> `sub_1168FF0` permutes to `sub_B340B0(dst, char_id=field_56, slot=field_68, seq=field_80)`
        // -> `"Icon/A%02d_%2d_%04dIcon"`.
        19 => {
            // KR 00967 stock has a generic Item/AvatarDeco, not an asset index.
            // Prefer explicit measured set overrides and exact Nexon CDN matches.
            // The same SysItem can appear in an unlisted row before its Shop row.
            if let Some(fields) = avatar_set_fields(item_id) {
                return fields;
            }
            if let Some(fields) = super::kr_sysitem_map::lookup_recovered_sysitem(19, item_id) {
                return fields;
            }
            let slot = match shop_tab {
                [2, 4] => 11,
                [2, 5] => 10,
                [2, 6] => 1,
                [2, 7] => 5,
                _ if event_outfit(item_id) => 10,
                _ => infer_avatar_slot_kind(name),
            };
            // 0xB34030 resolves the character through Attr/BomberAttr before
            // formatting Axx. For missing sets use a real asset in the same slot.
            // `char_hint` is a stock grouping hint, not a CharTE avatar ID.
            // Most hints (4/5/20/21/23/26...) have no matching Axx icon in
            // the KR client; passing them through makes CA.exe request a
            // missing `Icon/A03_*`-style asset and display the gift-box
            // placeholder.  The native generic projection used by the old
            // client selects one of the three verified generic avatar sets.
            // Explicit set rows above retain their measured character IDs.
            // Verified against FxContents `Attr/BomberAttr` (`0xB34030`):
            // char_id 2 maps to `Character/C03` which has 0 `Icon/A03_*` entries
            // in KR 00967 (guaranteed orange gift-box fallback), whereas:
            //   5 -> C06 (262 icons), 6 -> C02 (283 icons), 8 -> C08 (224 icons).
            let character = match char_hint {
                5 | 6 | 8 => u32::from(char_hint),
                _ => [5, 6, 8][item_id as usize % 3],
            };
            let character = if slot == 5 { 6 } else { character };
            let seq = if slot == 5 {
                1 + item_id % 4
            } else {
                [3, 4, 5, 6][item_id as usize % 4]
            };
            (character, slot, seq)
        }
        // Character decorations (`cat = 12`) & MotionBlur plus (`cat = 20`):
        // `sub_1168E40` -> `"Icon/CharDeco_%c%04dIcon"`.
        12 | 20 => {
            if item_id == 299_999 {
                return (0, 4, 124);
            }
            if item_id == 679 {
                return (0, 4, 9);
            }
            if let Some(rest) = icon
                .strip_prefix(b"Icon/CharDeco_")
                .or_else(|| icon.strip_prefix(b"Item/CharDeco_"))
                && let Some(&letter) = rest.first()
                && letter.is_ascii_uppercase()
                && let Some(num) = parse_trailing_digits(&rest[1..])
            {
                return (0, u32::from(letter - b'A'), num);
            }
            if let Some(fields) =
                super::kr_sysitem_map::lookup_recovered_sysitem(item_type, item_id)
            {
                return fields;
            }
            // Explicit art above wins. Tab 2/9 mixes trails and other effects;
            // 2/7 also contains vehicles. Do not infer either layer by tab alone.
            if matches!(icon, b"Item/MotionBlur" | b"Icon/MotionBlur") {
                // I0001 has no icon. Keep the placeholder in the verified I range.
                return (0, 8, 2 + item_id % 5);
            }
            // KR 날개 rows in 2/7, including their generic 255/0 aliases.
            // Generic rows have no CharDeco letter in the icon. Their Shop
            // tab is the stable discriminator: 2/7 is the E (wing) layer and
            // 2/9 is the I (MotionBlur) layer. Keep the legacy fallback only
            // for other tabs whose generic aliases still need a best effort.
            let letter_idx = match shop_tab {
                [2, 7] => 4,
                [2, 9] => 8,
                _ => match item_id {
                    702 | 703 | 35077 | 35096 | 35397 | 35819 | 35910 | 36032 | 150325 | 150585
                    | 150810 => 4,
                    _ if item_id.is_multiple_of(2) => 6,
                    _ => 4,
                },
            };
            let seq = if letter_idx == 8 {
                // `CharDeco_I0001` does not exist in KR 00967 (guaranteed orange gift box,
                // e.g. `152364` Mưa lá rụng). Keep within verified `I0002..I0006`.
                2 + (item_id % 5)
            } else {
                1 + (item_id % 6)
            };
            (0, letter_idx, seq)
        }
        // Emoticons (`cat = 3`): `sub_1168C90` -> `"Icon/Emotion_%c%03dIcon"`.
        // Prefer exact recovered Nexon CDN mapping; fallback stays within
        // contiguous `Emotion_H000..=067` (`H068..079` do not exist in EmoTE.idx).
        3 => super::kr_sysitem_map::lookup_recovered_sysitem(3, item_id).unwrap_or((
            0,
            7,
            item_id % 68,
        )),
        // Fanfare (`cat = 4`): `sub_1169310(field_56)`.
        4 => (parse_trailing_digits(icon).unwrap_or(0), 0, 0),
        // GradeDeco (`cat = 28`, `CA.exe 0x11e024b -> 0x116a600`):
        // `Icon/GradeDeco_S%03dicon` with `field_68` (or `CAJJangGradeDeco_S%03dicon` if `field_80 == 1`).
        // Verified 1-to-1 against Golden `05_Slot_06_RankDecor/003_11m11s.jpg`.
        28 => match item_id {
            14_001..=14_004 => (0, item_id - 14_000, 0),
            _ => (0, 0, 0),
        },
        // LadderDeco (`cat = 29`, `CA.exe 0x11e0292 -> 0x116a650`):
        // `Icon/LadderDeco_%c%03dicon` with `(field_68 / 1000 + '@', field_68 % 1000)`.
        // Verified 1-to-1 against Golden `05_Slot_06_RankDecor/003..004.jpg`
        // (note KR 00967 swaps Blue Heart `14111 -> A012` and Pink Heart `14112 -> A011`).
        29 => match item_id {
            14_101 => (0, 1001, 0),
            14_102 => (0, 1002, 0),
            14_103 => (0, 1003, 0),
            14_111 => (0, 1012, 0),
            14_112 => (0, 1011, 0),
            _ => (0, 0, 0),
        },
        // ID Deco (`cat = 18`): `sub_1169180(field_56)` -> `"Icon/ItemIDDeco_C%04d"`.
        18 => (parse_trailing_digits(icon).unwrap_or(1), 0, 0),
        // MagicMarket tickets (`cat = 82`): `CSysItem +0x38` (`field_56`) is the
        // ticket subtype looked up by `0x007BC010 -> 0x011E1020(0x52, subtype)`:
        // 1 = ResolutionTicket (151887), 2 = SynthesisTicket (152056), 3 = ProtectionPotion (152057).
        82 => match item_id {
            151_887 => (1, 0, 0),
            152_056 => (2, 0, 0),
            152_057 => (3, 0, 0),
            _ => (0, 0, 0),
        },
        // Pet items (`cat = 59`): `CSysItem +0x38` indexes `CUserPetMan` (`1..=94`).
        59 => {
            let pet_type = if let Some(suffix) = icon
                .strip_prefix(b"Item/Pet")
                .or_else(|| icon.strip_prefix(b"Item/ItemPet"))
                && let Ok(s) = std::str::from_utf8(suffix)
                && let Ok(pt) = s.parse::<u32>()
                && (1..=94).contains(&pt)
            {
                pt
            } else if (600_001..=600_094).contains(&item_id) {
                item_id - 600_000
            // `드라고니` is a legacy AvatarDeco SKU rather than an Item/PetNN
            // icon.  The KR PetTable still identifies it as GreenDragon (type 4).
            // Keep this explicit mapping ahead of the zero fallback so buying
            // key=4100192 cannot create an unusable pet_type=0 record.
            } else if item_id == 150_151 {
                4
            } else {
                0
            };
            (pet_type, 0, 0)
        }
        // TLShop Sandglass (`cat = 34` / `0x22`, `0x008ECF40 -> 0x11E1020(0x22, 5)`): `151_248` (`Icon/Sandglass`).
        34 if item_id == 151_248 || icon == b"Icon/Sandglass" => (5, 0, 0),
        // Pet care consumables (`cat = 60`): `0x11E1020(0x3C, mode)` matches `CSysItem +0x38` (`1..=6`).
        60 => (
            match item_id {
                610_001 => 1,
                610_002 => 2,
                610_003 => 3,
                610_004 => 4,
                610_005 => 5,
                151_419 => 6,
                _ => 0,
            },
            0,
            0,
        ),
        _ => (0, 0, 0),
    }
}

/// Parse `CSysItem` catalog records from a KR 00967 `fxstock*.ini` `CMemoryStream`,
/// skipping records with `item_id == 0`.
pub fn parse_fxstock_sysitems(stream_bytes: &[u8]) -> io::Result<Vec<SysItemCatalogRecord>> {
    Ok(parse_fxstock_sysitems_with_tabs(stream_bytes)?
        .into_iter()
        .map(|(record, _)| record)
        .collect())
}

/// Keep the category for resolving unlisted duplicates across stock parts.
pub fn parse_fxstock_sysitems_with_tabs(
    stream_bytes: &[u8],
) -> io::Result<Vec<(SysItemCatalogRecord, [u8; 2])>> {
    let mut records = Vec::new();
    visit_fxstock_records(stream_bytes, |rec| {
        if rec.item_id != 0 {
            let (field_56, field_68, field_80) = infer_sysitem_fields(
                rec.item_type,
                rec.item_id,
                rec.icon,
                rec.name,
                rec.char_hint,
                rec.shop_tab,
            );
            records.push((
                SysItemCatalogRecord {
                    item_id: rec.item_id,
                    item_type: rec.item_type,
                    icon: rec.icon.to_vec(),
                    field_56,
                    field_68,
                    field_80,
                    name: rec.name.to_vec(),
                    rarity_grade: 0,
                    field_128: 0,
                    field_140: 0,
                },
                rec.shop_tab,
            ));
        }
    })?;
    Ok(records)
}

#[test]
fn stock_bomb_index_requires_known_art_and_a_numeric_suffix() {
    for (icon, expected) in [
        ("Item/Bomb295", 295),
        ("Icon/Bomb310", 310),
        ("Item/Bomb737", 737),
        ("Item/BombXYZ295", 1),
        ("Item/Bomb", 1),
    ] {
        assert_eq!(
            infer_sysitem_fields(14, 20_001, icon.as_bytes(), b"", 0, [0, 0]).2,
            expected
        );
    }
}

#[test]
fn legacy_dragoni_sku_maps_to_green_dragon_pet_type() {
    assert_eq!(
        infer_sysitem_fields(59, 150_151, b"Item/AvatarDeco", b"", 0, [0, 0]).0,
        4
    );
}

#[test]
fn generic_char_deco_rows_use_shop_layer_and_special_character_hint() {
    assert_eq!(
        infer_sysitem_fields(12, 70_002, b"Item/CharDeco", b"", 0, [2, 7]),
        (0, 4, 1)
    );
    assert_eq!(
        infer_sysitem_fields(12, 70_003, b"Item/CharDeco", b"", 0, [2, 9]),
        (0, 8, 5)
    );
    for (hint, expected) in [(4u16, 5u32), (27, 8), (28, 5)] {
        assert_eq!(
            infer_sysitem_fields(
                19,
                70_100 + u32::from(hint),
                b"Item/AvatarDeco",
                b"",
                hint,
                [2, 5]
            )
            .0,
            expected
        );
    }
    // Regression: `153_432` (BC gau meo) now resolves to Nexon's exact `(9, 1, 12)` (`A09_10_0012`).
    assert_eq!(
        infer_sysitem_fields(19, 153_432, b"Item/AvatarDeco", b"BC gau meo", 2, [0, 7]),
        (9, 1, 12)
    );
    // Regression: unmapped char_id 2 maps to C03 (0 Icon/A03_* entries in KR 00967); fallback avoids 2.
    assert_eq!(
        infer_sysitem_fields(19, 999_432, b"Item/AvatarDeco", b"BC gau meo", 2, [0, 7]),
        (5, 1, 3)
    );
    // `153_186` now resolves to Nexon's exact `(120, 10, 76)` (Luxury Marid outfit).
    assert_eq!(
        infer_sysitem_fields(19, 153_186, b"Item/AvatarDeco", b"", 0, [0, 7]),
        (120, 10, 76)
    );
    // Unmapped outfit keeps verified fallback `(5, 10, 5)`.
    assert_eq!(
        infer_sysitem_fields(19, 999_186, b"Item/AvatarDeco", b"", 0, [2, 5]),
        (5, 10, 5)
    );
    // Regression: cat 20 MotionBlur plus (`10023`, Vút vút cộng) must not fall to (0,0,0).
    assert_eq!(
        infer_sysitem_fields(20, 10_023, b"Item/MotionBlur", b"", 0, [2, 9]),
        (0, 8, 5)
    );
}

#[test]
fn real_generic_avatar_rows_use_verified_charte_sets() {
    let root =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../server/shop-ssi1");
    for idx in 0..4 {
        let bytes = std::fs::read(root.join(format!("fxstock{idx}.ini"))).unwrap();
        let stream = super::parse_ssi1_stream(&bytes).unwrap();
        for (rec, _tab) in parse_fxstock_sysitems_with_tabs(&stream.stream_bytes).unwrap() {
            if rec.item_type == 19
                && avatar_set_fields(rec.item_id).is_none()
                && super::kr_sysitem_map::lookup_recovered_sysitem(19, rec.item_id).is_none()
            {
                assert!(
                    matches!(rec.field_56, 5 | 6 | 8),
                    "unsupported generic avatar {} -> {}",
                    rec.item_id,
                    rec.field_56
                );
            }
        }
    }
}

#[test]
fn reviewed_shop_rows_keep_their_native_avatar_layers() {
    // These rows are deliberately outside the ordinary avatar tabs.  They
    // were the regression samples for GE-BUG-010: an outfit in Tab 0/6/255
    // must still render in the outfit layer (10) or full-set layer (12, sc=22
    // per CA.exe 0x00B34600), never as a hat (11).
    for item_id in [35_779, 36_059, 152_201] {
        assert_eq!(
            infer_sysitem_fields(19, item_id, b"Item/AvatarDeco", b"", 4, [0, 7]).1,
            10,
            "outfit row {item_id} was mapped to the wrong layer"
        );
    }
    assert_eq!(
        infer_sysitem_fields(19, 153_028, b"Item/AvatarDeco", b"", 4, [0, 7]),
        (120, 12, 3)
    );
    // Visually approved FxDesktop CharDeco_I (`샤샤샥`) and Emotion_C001 (`사랑의 캔디`).
    assert_eq!(
        infer_sysitem_fields(12, 152_132, b"Item/MotionBlur", b"", 0, [0, 8]),
        (0, 8, 26)
    );
    assert_eq!(
        infer_sysitem_fields(3, 375, b"Shop/EmotSmile", b"", 0, [2, 8]),
        (0, 2, 1)
    );
    // GradeDeco (`cat = 28`) & LadderDeco (`cat = 29`) verified against CA.exe & Golden.
    assert_eq!(
        infer_sysitem_fields(28, 14_003, b" ", b"", 0, [3, 7]),
        (0, 3, 0)
    );
    assert_eq!(
        infer_sysitem_fields(29, 14_103, b" ", b"", 0, [3, 7]),
        (0, 1003, 0)
    );
    assert_eq!(
        infer_sysitem_fields(29, 14_111, b"Item/LevelIcon000", b"", 0, [3, 7]),
        (0, 1012, 0)
    );
    assert_eq!(
        infer_sysitem_fields(29, 14_112, b"Item/LevelIcon000", b"", 0, [3, 7]),
        (0, 1011, 0)
    );
}

#[test]
fn reviewed_chardeco_rows_keep_motionblur_wing_and_glasses_layers() {
    // `10_007` (MotionBlur) resolves to Nexon's exact `(0, 8, 0)` (`CharDeco_I0000icon`).
    assert_eq!(
        infer_sysitem_fields(12, 10_007, b"Item/MotionBlur", b"", 0, [2, 9]),
        (0, 8, 0)
    );
    // `702` (`천사날개` Angel Wings) resolves to Golden-verified `(0, 4, 3)` (`CharDeco_E0003`).
    assert_eq!(
        infer_sysitem_fields(12, 702, b"Item/CharDeco", b"", 0, [2, 7]),
        (0, 4, 3)
    );
    assert_eq!(
        infer_sysitem_fields(12, 150_383, b"Item/CharDeco_A0001", b"", 0, [2, 4]),
        (0, 0, 1)
    );
}

#[test]
fn reviewed_bag_expansion_rows_are_the_only_page_increments() {
    assert_eq!(ext_slot_increment(10_006), 1);
    assert_eq!(ext_slot_increment(10_016), 0);
    assert_eq!(MAX_EXT_SLOTS, 4);
    assert_eq!(bag_page_increment(10_006), 0);
    assert_eq!(bag_page_increment(10_016), 1);
    assert_eq!(bag_page_increment(153_448), 3);
    assert_eq!(bag_page_increment(152_703), 5);
    assert_eq!(bag_page_increment(152_689), 10);
    assert_eq!(bag_page_increment(160_377), 0);
    assert_eq!(MAX_BAG_PAGES, 40);
    assert_eq!(
        infer_sysitem_fields(13, 10_006, b"Item/ItemBag", b"", 1, [1, 4]),
        (4, 1, 0)
    );
    assert_eq!(
        infer_sysitem_fields(13, 153_448, b"Item/ItemBagX3", b"", 0, [1, 4]),
        (40, 3, 1)
    );
}

#[test]
fn bomber_150_and_151_map_to_their_native_character_ids() {
    assert_eq!(
        infer_sysitem_fields(16, 990_150, b"Item/Bomber150", b"", 0, [2, 3]),
        (150, 0, 0)
    );
    assert_eq!(
        infer_sysitem_fields(16, 990_151, b"Item/Bomber151", b"", 0, [2, 3]),
        (151, 0, 0)
    );
    assert_eq!(
        infer_sysitem_fields(16, 990_011, b"Item/Bomber11", b"", 0, [2, 3]),
        (11, 11, 3)
    );
}

#[test]
fn generic_chardeco_i_and_emotion_stay_within_verified_idx_ranges() {
    // Regression: unmapped `CharDeco_I` fallback must skip missing `CharDeco_I0001`.
    assert_eq!(
        infer_sysitem_fields(12, 999_996, b"Item/CharDeco", b"", 0, [2, 9]),
        (0, 8, 3)
    );
    // Regression: `Emotion_H068..079` do not exist in KR 00967 `EmoTE.idx`.
    for id in [
        79u32, 308, 309, 1_029, 1_030, 1_036, 31_110, 31_117, 999_079,
    ] {
        let (_, _, seq) = infer_sysitem_fields(3, id, b"Shop/EmotSmile", b"", 0, [2, 8]);
        assert!(seq < 68, "emotion {id} mapped to missing H{seq:03}");
    }
}

#[test]
fn recovered_nexon_sysitem_mappings_override_fallbacks() {
    assert_eq!(
        infer_sysitem_fields(14, 700_006, b"Item/Bomb", b"", 0, [2, 2]),
        (0, 0, 256)
    );
    assert_eq!(
        infer_sysitem_fields(14, 700_007, b"Item/Bomb", b"", 0, [2, 2]),
        (0, 0, 255)
    );
    assert_eq!(
        infer_sysitem_fields(14, 700_020, b"Item/Bomb", b"", 0, [2, 2]),
        (0, 0, 227)
    );
    assert_eq!(
        infer_sysitem_fields(14, 153_510, b"Item/Bomb", b"", 0, [2, 2]),
        (0, 0, 314)
    );
    assert_eq!(
        infer_sysitem_fields(14, 153_511, b"Item/Bomb", b"", 0, [2, 2]),
        (0, 0, 315)
    );
    assert_eq!(
        infer_sysitem_fields(14, 153_512, b"Item/Bomb", b"", 0, [2, 2]),
        (0, 0, 316)
    );
    assert_eq!(
        infer_sysitem_fields(12, 152_364, b"Item/CharDeco", b"", 0, [2, 9]),
        (0, 6, 224)
    );
    // Explicit fxstock icon still takes precedence over recovered map (35143 -> Bomb025).
    assert_eq!(
        infer_sysitem_fields(14, 35_143, b"Item/Bomb025", b"", 0, [2, 2]),
        (0, 0, 25)
    );
    // Unmapped tab 2/9 MotionBlur keeps verified I0002..I0006 fallback.
    assert_eq!(
        infer_sysitem_fields(12, 70_003, b"Item/CharDeco", b"", 0, [2, 9]),
        (0, 8, 5)
    );
}
