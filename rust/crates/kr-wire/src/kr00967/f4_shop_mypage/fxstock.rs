use super::*;

/// Adler-32 with initial seed `0` (`s1 = 0, s2 = 0`), matching `0x00405E70(0, buf, len)`
/// used by `CA.exe` for `ssi1` file headers and `[CMemoryStream + 0x14]`.
pub fn adler32_seed0(bytes: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    let mut s1 = 0u32;
    let mut s2 = 0u32;
    for &b in bytes {
        s1 = (s1 + u32::from(b)) % MOD_ADLER;
        s2 = (s2 + s1) % MOD_ADLER;
    }
    (s2 << 16) | s1
}

/// Parsed KR 00967 `ssi1` Shop cache file (`b"ssi1" + u32 file_crc + CMemoryStream`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ssi1Stream {
    pub file_crc: u32,
    pub stream_checksum: u32,
    pub stream_bytes: Vec<u8>,
}

/// Parse and verify a KR 00967 `ssi1` Shop cache file against its header CRC and
/// `CMemoryStream` length (`0x18` magic + `u32 inner_len` + `inner`).
pub fn parse_ssi1_stream(bytes: &[u8]) -> io::Result<Ssi1Stream> {
    if bytes.len() < 14 || bytes.len() > MAX_FRAME_LEN {
        return Err(invalid_data("ssi1 file size out of bounds"));
    }
    if &bytes[..4] != b"ssi1" {
        return Err(invalid_data("invalid ssi1 magic"));
    }
    let file_crc = u32::from_le_bytes(
        bytes[4..8]
            .try_into()
            .map_err(|_| invalid_data("ssi1 crc"))?,
    );
    let stream_bytes = &bytes[8..];
    if adler32_seed0(stream_bytes) != file_crc {
        return Err(invalid_data("ssi1 file crc mismatch"));
    }
    if stream_bytes[0] != 0x18 {
        return Err(invalid_data("invalid CMemoryStream magic"));
    }
    let inner_len = u32::from_le_bytes(
        stream_bytes[1..5]
            .try_into()
            .map_err(|_| invalid_data("CMemoryStream len"))?,
    ) as usize;
    if inner_len == 0 || 5usize.checked_add(inner_len) != Some(stream_bytes.len()) {
        return Err(invalid_data("CMemoryStream inner length mismatch"));
    }
    let stream_checksum = adler32_seed0(&stream_bytes[5..]);
    Ok(Ssi1Stream {
        file_crc,
        stream_checksum,
        stream_bytes: stream_bytes.to_vec(),
    })
}

/// Authoritative item currency and base price parsed from `fxstock0..3.ini`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FxStockPriceEntry {
    pub key: u32,
    pub currency: u8,
    pub price: u32,
}

/// S→C 51 (`0x33`) `CSysItem` catalog delivery opcode (`sub_D6D7E0 -> sub_11E1470`).
pub const SYS_ITEM_CATALOG_S2C_OPCODE: u32 = 51;

/// One `CSysItem` record carried in an S→C 51 `CMemoryStream` chunk (`sub_11DFAF0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SysItemCatalogRecord {
    pub item_id: u32,
    pub item_type: u8,
    pub icon: Vec<u8>,
    pub field_56: u32,
    pub field_68: u32,
    pub field_80: u32,
    pub name: Vec<u8>,
    pub rarity_grade: u8,
    pub field_128: u16,
    pub field_140: u8,
}

pub(crate) struct FxStockParsedRecord<'a> {
    key: u32,
    pub(crate) item_type: u8,
    pub(crate) name: &'a [u8],
    pub(crate) item_id: u32,
    bundle_count: u32,
    rental_days: u16,
    pub(crate) icon: &'a [u8],
    price: u32,
    ref_price: u32,
    currency: u8,
    pub(crate) char_hint: u16,
    pub(crate) shop_tab: [u8; 2],
}

/// Server-side Shop item metadata parsed from KR 00967 `fxstock*.ini` (`0x1198CE0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxStockItemMeta {
    /// Nonzero for a rental. Duration is taken from stock, never the request.
    pub rental_days: u16,
    pub key: u32,
    pub item_type: u8,
    pub item_id: u32,
    pub bundle_count: u32,
    pub price: u32,
    pub ref_price: u32,
    pub currency: u8,
    pub name: Vec<u8>,
}

/// Normalize known broken KR 00967 `fxstock` icon paths to real sprite entries
/// verified present in `fx.idx`, `CharTE.idx`, or `FxDesktop.idx`.
///
/// Only verified mappings are rewritten here; categories resolved by `CA.exe`
/// via `field_56`/`field_68`/`field_80` (such as `cat = 14` bombs and
/// `cat = 19` cosmetics) are left untouched.
pub fn normalize_kr00967_icon(item_type: u8, item_id: u32, icon: &[u8]) -> Option<Vec<u8>> {
    match item_type {
        // Early KR pets list `Item/PetNNN` even though `fx.idx` stores
        // `Item/ItemPetNNN` (causing the orange gift-box fallback), and
        // Dragoni (`150151`) carries `Item/AvatarDeco` on legacy rows.
        59 => {
            if let Some(suffix) = icon.strip_prefix(b"Item/Pet")
                && matches!(
                    suffix,
                    b"001" | b"002" | b"003" | b"005" | b"010" | b"012" | b"013"
                )
            {
                let mut out = Vec::with_capacity(b"Item/ItemPet".len() + suffix.len());
                out.extend_from_slice(b"Item/ItemPet");
                out.extend_from_slice(suffix);
                Some(out)
            } else if item_id == 150_151 && icon == b"Item/AvatarDeco" {
                Some(b"Item/ItemPet004".to_vec())
            } else {
                None
            }
        }
        // Pet seal key misses the `/` separator in `fxstock1.ini`.
        60 if icon == b"ItemItemPetKey" => Some(b"Item/ItemPetKey".to_vec()),
        // Hammers miss the `Icon/` prefix in `fxstock1.ini`.
        34 if matches!(icon, b"ItemHammer11" | b"ItemHammer12") => {
            let mut out = Vec::with_capacity(b"Icon/".len() + icon.len());
            out.extend_from_slice(b"Icon/");
            out.extend_from_slice(icon);
            Some(out)
        }
        // `ItemHammer16` (`151619`, 매직 성탄쾅쾅 망치) is absent from KR 00967's
        // `CharTE.idx`; map it to the sparkling Christmas holly hammer (`ItemHammer08`).
        34 if icon == b"Icon/ItemHammer16" => Some(b"Icon/ItemHammer08".to_vec()),
        // `Icon/ItemHammer` (`87002`, coupon hammer in `CBasketDlg` slot 3) is absent from
        // KR 00967's `CharTE.idx`; map it to verified `Icon/ItemHammer13`.
        34 if icon == b"Icon/ItemHammer" => Some(b"Icon/ItemHammer13".to_vec()),
        // Speakers stored under `Icon/` or `LineFriends/` live under `Item/` in `fx.idx`.
        15 if icon == b"Icon/ItemSpeaker_star" => Some(b"Item/ItemSpeaker_star".to_vec()),
        15 if icon == b"Item/ItemSpeaker_christmas_hat" => {
            Some(b"Item/ItemSpeaker_Christmas_Hat".to_vec())
        }
        15 if icon == b"Item/ItemSpeaker_christmas_snowman" => {
            Some(b"Item/ItemSpeaker_Christmas_SnowMan".to_vec())
        }
        15 if icon == b"Item/ItemSpeaker_christmas_tree" => {
            Some(b"Item/ItemSpeaker_Christmas_Tree".to_vec())
        }
        15 if matches!(
            icon,
            b"LineFriends/ItemSpeaker_Line_Boss"
                | b"LineFriends/ItemSpeaker_Line_Brown"
                | b"LineFriends/ItemSpeaker_Line_Choco"
                | b"LineFriends/ItemSpeaker_Line_Cony"
                | b"LineFriends/ItemSpeaker_Line_James"
        ) =>
        {
            let tail = &icon[b"LineFriends/".len()..];
            let mut out = Vec::with_capacity(b"Item/".len() + tail.len());
            out.extend_from_slice(b"Item/");
            out.extend_from_slice(tail);
            Some(out)
        }
        // `CSysItem` case 32 (`CA.exe 0x11e02b4 -> 0x1169f20`) unconditionally
        // formats `Icon/%s` in Shop cards. Do NOT prepend `Icon/` here — doing so
        // produces `Icon/Icon/...` orange gift boxes (e.g. `ItemStarSeed`,
        // `ItemQtrigger_Violet`, `LeiTicket`, `itemreel`). Fix only bare typos
        // and strip redundant `Icon/` prefixes verified in `CharTE.idx`.
        32 if icon == b"IconRedJamStone" => Some(b"RedJamStone".to_vec()),
        32 if matches!(
            icon,
            b"Icon/ExcCoupon_Blue"
                | b"Icon/ExcCoupon_Green"
                | b"Icon/ExcCoupon_Red"
                | b"Icon/Monthly_Speaker"
        ) =>
        {
            Some(icon[b"Icon/".len()..].to_vec())
        }
        // `type = 20` (`10023`, Shashashak Plus / Vút vút cộng) is not routed
        // through `sub_1168E40` by CA.exe's Shop renderer; `fx.idx` ships
        // `Item/AdvMotionBlur` rather than `Item/MotionBlur`.
        20 if icon == b"Item/MotionBlur" => Some(b"Item/AdvMotionBlur".to_vec()),
        // Exact case fixes verified against `fx.idx` and `CharTE.idx`.
        13 if icon == b"Item/LucciBagX50" => Some(b"Item/LucciBagx50".to_vec()),
        26 if icon == b"Icon/SetCharDeco_0073Icon" => Some(b"Icon/SetCharDeco_0073icon".to_vec()),
        26 if icon == b"Icon/SetHanarum_0006icon" => Some(b"Icon/SetHanarum_0006Icon".to_vec()),
        26 if icon == b"Icon/Set_DecorationIcon" => Some(b"Icon/Set_decorationicon".to_vec()),
        26 if icon == b"Icon/set_defaulticon" => Some(b"Icon/Set_defaulticon".to_vec()),
        _ => None,
    }
}

/// Effective price, crossed-out reference price, currency (`0 = Xu/Cash`, `1 = Vàng/Lucci`),
/// and visibility (`enabled`) applied when dynamically rewriting an `fxstock` `Ssi1Stream`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FxStockRecordPatch {
    pub price: u32,
    pub ref_price: u32,
    pub currency: u8,
    pub enabled: bool,
    /// When set, clears draw/limited restrictions (`mid[7..11]`, `tail[6..10]`),
    /// marks the row listed (`tail[14] = 1`), and moves it to `[tab, subtab]`.
    pub direct_buy_tab: Option<[u8; 2]>,
    /// When set, writes `tail[19..23]` (NewShop `Phổ biến` descending sort score).
    pub popularity_rank: Option<u32>,
}

pub(crate) fn visit_fxstock_records(
    stream_bytes: &[u8],
    mut visit: impl FnMut(FxStockParsedRecord<'_>),
) -> io::Result<()> {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    const MAX_FXSTOCK_RAW: usize = 4 * 1024 * 1024;
    const NEWSHOP_RECORD_FIXED_MIN: usize = 5 + 4 + 12 + 4 + 8 + 13 + 15 + 68;

    if stream_bytes.len() <= 5 || stream_bytes[0] != 0x18 {
        return Err(invalid_data("invalid fxstock CMemoryStream header"));
    }
    let inner_len = u32::from_le_bytes(
        stream_bytes[1..5]
            .try_into()
            .map_err(|_| invalid_data("fxstock inner len"))?,
    ) as usize;
    if inner_len == 0 || 5usize.checked_add(inner_len) != Some(stream_bytes.len()) {
        return Err(invalid_data("fxstock inner length mismatch"));
    }

    let payload = &stream_bytes[5..];
    let decompressed: Vec<u8>;
    let raw: &[u8] = match payload[0] {
        0x00 => &payload[1..],
        0x01 => {
            if payload.len() < 5 {
                return Err(invalid_data("fxstock zlib header truncated"));
            }
            let uncompressed_len = u32::from_le_bytes(
                payload[1..5]
                    .try_into()
                    .map_err(|_| invalid_data("fxstock uncompressed len"))?,
            ) as usize;
            if uncompressed_len > MAX_FXSTOCK_RAW {
                return Err(invalid_data("fxstock uncompressed payload exceeds limit"));
            }
            let mut decoder = ZlibDecoder::new(&payload[5..]).take(uncompressed_len as u64 + 1);
            let mut buf = Vec::with_capacity(uncompressed_len);
            decoder.read_to_end(&mut buf)?;
            if buf.len() != uncompressed_len {
                return Err(invalid_data("fxstock uncompressed length mismatch"));
            }
            decompressed = buf;
            &decompressed
        }
        _ => return Err(invalid_data("unsupported fxstock CMemoryStream flag")),
    };

    fn take_slice<'a>(cur: &mut &'a [u8], len: usize) -> io::Result<&'a [u8]> {
        let (head, rest) = cur
            .split_at_checked(len)
            .ok_or_else(|| invalid_data("fxstock record truncated"))?;
        *cur = rest;
        Ok(head)
    }
    fn read_le_u32(cur: &mut &[u8]) -> io::Result<u32> {
        let bytes = take_slice(cur, 4)?;
        Ok(u32::from_le_bytes(
            bytes.try_into().map_err(|_| invalid_data("fxstock u32"))?,
        ))
    }

    let mut cur = raw;
    let count = usize::try_from(read_le_u32(&mut cur)?)
        .map_err(|_| invalid_data("fxstock count exceeds usize"))?;
    if count > cur.len() / NEWSHOP_RECORD_FIXED_MIN {
        return Err(invalid_data("fxstock record count exceeds buffer capacity"));
    }

    for _ in 0..count {
        let key = read_le_u32(&mut cur)?;
        let item_type = take_slice(&mut cur, 1)?[0];
        let name_len = usize::try_from(read_le_u32(&mut cur)?)
            .map_err(|_| invalid_data("fxstock name len"))?;
        let name = take_slice(&mut cur, name_len)?;
        let _w1 = read_le_u32(&mut cur)?;
        let item_id = read_le_u32(&mut cur)?;
        let bundle_count = read_le_u32(&mut cur)?;
        let icon_len = usize::try_from(read_le_u32(&mut cur)?)
            .map_err(|_| invalid_data("fxstock icon len"))?;
        let icon = take_slice(&mut cur, icon_len)?;
        let price = read_le_u32(&mut cur)?;
        let ref_price = read_le_u32(&mut cur)?;
        let mid = take_slice(&mut cur, 12)?;
        let currency = take_slice(&mut cur, 1)?[0];
        let tail = take_slice(&mut cur, 15 + 68)?;
        let char_hint = u16::from_le_bytes([tail[4], tail[5]]);
        // KR 00967: LevelChanger +15 = 1 day, captain set = 7,
        // black dragon wings = 7/30, unlimited character = 0.
        visit(FxStockParsedRecord {
            rental_days: u16::from_le_bytes([mid[5], mid[6]]),
            key,
            item_type,
            name,
            item_id,
            bundle_count,
            icon,
            price,
            ref_price,
            currency,
            char_hint,
            shop_tab: [tail[15], tail[16]],
        });
    }
    if !cur.is_empty() {
        return Err(invalid_data("trailing bytes in fxstock stream"));
    }
    Ok(())
}

/// Parse `(key, currency, price)` entries from a KR 00967 `fxstock*.ini`
/// `CMemoryStream` buffer (`0x1198CE0` layout).
pub fn parse_fxstock_prices(stream_bytes: &[u8]) -> io::Result<Vec<FxStockPriceEntry>> {
    let mut entries = Vec::new();
    visit_fxstock_records(stream_bytes, |rec| {
        entries.push(FxStockPriceEntry {
            key: rec.key,
            currency: rec.currency,
            price: rec.price,
        });
    })?;
    Ok(entries)
}

/// Parse `(item_key, sys_item_id)` mappings from a KR 00967 `fxstock*.ini`
/// `CMemoryStream`, skipping entries with `item_id == 0`.
pub fn parse_fxstock_item_ids(stream_bytes: &[u8]) -> io::Result<Vec<(u32, u32)>> {
    let mut pairs = Vec::new();
    visit_fxstock_records(stream_bytes, |rec| {
        if rec.item_id != 0 {
            pairs.push((rec.key, rec.item_id));
        }
    })?;
    Ok(pairs)
}

/// Parse full server-side `FxStockItemMeta` records from a KR 00967 `fxstock*.ini` `CMemoryStream`.
pub fn parse_fxstock_metas(stream_bytes: &[u8]) -> io::Result<Vec<FxStockItemMeta>> {
    let mut metas = Vec::new();
    visit_fxstock_records(stream_bytes, |rec| {
        metas.push(FxStockItemMeta {
            rental_days: rec.rental_days,
            key: rec.key,
            item_type: rec.item_type,
            item_id: rec.item_id,
            bundle_count: rec.bundle_count.max(1),
            price: rec.price,
            ref_price: rec.ref_price,
            currency: rec.currency,
            name: rec.name.to_vec(),
        });
    })?;
    Ok(metas)
}

/// Dynamically rewrite a KR 00967 `fxstock*.ini` `Ssi1Stream` with live price, `ref_price`
/// (crossed-out original price for `% OFF` badges), `currency` (`0 = Xu/Cash`, `1 = Vàng/Lucci`),
/// and `enabled` (`false` omits the record and decrements `count`), re-compressing and
/// recomputing `stream_checksum` (`Stage20` / `258` CRC) and `file_crc`.
///
/// Returns `Ok(base.clone())` without zlib re-compression if no record in `base` changed.
pub fn rewrite_fxstock_stream(
    base: &Ssi1Stream,
    mut resolve: impl FnMut(u32, u32, u32, u8) -> FxStockRecordPatch,
) -> io::Result<Ssi1Stream> {
    use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
    use std::io::{Read, Write};

    const MAX_FXSTOCK_RAW: usize = 4 * 1024 * 1024;
    const NEWSHOP_RECORD_FIXED_MIN: usize = 5 + 4 + 12 + 4 + 8 + 13 + 15 + 68;
    const DATE_1999_01_01: [u8; 8] = [0xcf, 0x07, 0x01, 0x00, 0x00, 0x00, 0x01, 0x00];
    const DATE_2019_04_01: [u8; 8] = [0xe3, 0x07, 0x04, 0x00, 0x00, 0x00, 0x01, 0x00];
    const DATE_9999_12_31: [u8; 8] = [0x0f, 0x27, 0x0c, 0x00, 0x00, 0x00, 0x1f, 0x00];

    let stream_bytes = base.stream_bytes.as_slice();
    if stream_bytes.len() <= 5 || stream_bytes[0] != 0x18 {
        return Err(invalid_data("invalid fxstock CMemoryStream header"));
    }
    let inner_len = u32::from_le_bytes(
        stream_bytes[1..5]
            .try_into()
            .map_err(|_| invalid_data("fxstock inner len"))?,
    ) as usize;
    if inner_len == 0 || 5usize.checked_add(inner_len) != Some(stream_bytes.len()) {
        return Err(invalid_data("fxstock inner length mismatch"));
    }
    let payload = &stream_bytes[5..];
    let decompressed: Vec<u8>;
    let raw: &[u8] = match payload[0] {
        0x00 => &payload[1..],
        0x01 => {
            if payload.len() < 5 {
                return Err(invalid_data("fxstock zlib header truncated"));
            }
            let uncompressed_len = u32::from_le_bytes(
                payload[1..5]
                    .try_into()
                    .map_err(|_| invalid_data("fxstock uncompressed len"))?,
            ) as usize;
            if uncompressed_len > MAX_FXSTOCK_RAW {
                return Err(invalid_data("fxstock uncompressed payload exceeds limit"));
            }
            let mut decoder = ZlibDecoder::new(&payload[5..]).take(uncompressed_len as u64 + 1);
            let mut buf = Vec::with_capacity(uncompressed_len);
            decoder.read_to_end(&mut buf)?;
            if buf.len() != uncompressed_len {
                return Err(invalid_data("fxstock uncompressed length mismatch"));
            }
            decompressed = buf;
            &decompressed
        }
        _ => return Err(invalid_data("unsupported fxstock CMemoryStream flag")),
    };

    fn take_at(buf: &[u8], off: &mut usize, len: usize) -> io::Result<(usize, usize)> {
        let start = *off;
        let end = start
            .checked_add(len)
            .filter(|&e| e <= buf.len())
            .ok_or_else(|| invalid_data("fxstock record truncated"))?;
        *off = end;
        Ok((start, end))
    }
    fn u32_at(buf: &[u8], off: &mut usize) -> io::Result<u32> {
        let (s, e) = take_at(buf, off, 4)?;
        Ok(u32::from_le_bytes(
            buf[s..e]
                .try_into()
                .map_err(|_| invalid_data("fxstock u32"))?,
        ))
    }

    let mut off = 0usize;
    let count = usize::try_from(u32_at(raw, &mut off)?)
        .map_err(|_| invalid_data("fxstock count exceeds usize"))?;
    if count > (raw.len() - off) / NEWSHOP_RECORD_FIXED_MIN {
        return Err(invalid_data("fxstock record count exceeds buffer capacity"));
    }

    struct SlicedRecord {
        prefix_before_icon: (usize, usize),
        icon_slice: (usize, usize),
        icon_override: Option<Vec<u8>>,
        mid: (usize, usize),
        tail: (usize, usize),
        patch: FxStockRecordPatch,
    }
    let mut records = Vec::with_capacity(count);
    let mut any_changed = false;

    for _ in 0..count {
        let rec_start = off;
        let key = u32_at(raw, &mut off)?;
        let (type_s, _) = take_at(raw, &mut off, 1)?; // item_type
        let item_type = raw[type_s];
        let name_len = usize::try_from(u32_at(raw, &mut off)?)
            .map_err(|_| invalid_data("fxstock name len"))?;
        let _ = take_at(raw, &mut off, name_len)?;
        let _ = take_at(raw, &mut off, 4)?; // _w1
        let item_id = u32_at(raw, &mut off)?;
        let _ = take_at(raw, &mut off, 4)?; // bundle_count
        let prefix_before_icon_end = off;
        let icon_len = usize::try_from(u32_at(raw, &mut off)?)
            .map_err(|_| invalid_data("fxstock icon len"))?;
        let icon_slice = take_at(raw, &mut off, icon_len)?;
        let icon_override =
            normalize_kr00967_icon(item_type, item_id, &raw[icon_slice.0..icon_slice.1]);

        let orig_price = u32_at(raw, &mut off)?;
        let orig_ref_price = u32_at(raw, &mut off)?;
        let mid = take_at(raw, &mut off, 12)?;
        let (cur_s, _) = take_at(raw, &mut off, 1)?;
        let orig_currency = raw[cur_s];
        let tail = take_at(raw, &mut off, 15 + 68)?;

        let mut patch = resolve(key, orig_price, orig_ref_price, orig_currency);
        if patch.currency > 1 {
            patch.currency = 1;
        }
        let tab_changed = patch.direct_buy_tab.is_some_and(|tab| {
            raw[mid.0 + 7..mid.0 + 11] != [0; 4]
                || raw[tail.0 + 6..tail.0 + 10] != [0; 4]
                || raw[tail.0 + 14] != 1
                || raw[tail.0 + 15..tail.0 + 17] != tab
                || raw[tail.0 + 19..tail.0 + 23] == [0xff; 4]
                || u16::from_le_bytes([raw[tail.0 + 67], raw[tail.0 + 68]]) < 2099
        }) || patch
            .popularity_rank
            .is_some_and(|rank| raw[tail.0 + 19..tail.0 + 23] != rank.to_le_bytes());
        if !patch.enabled
            || patch.price != orig_price
            || patch.ref_price != orig_ref_price
            || patch.currency != orig_currency
            || tab_changed
            || icon_override.is_some()
        {
            any_changed = true;
        }
        records.push(SlicedRecord {
            prefix_before_icon: (rec_start, prefix_before_icon_end),
            icon_slice,
            icon_override,
            mid,
            tail,
            patch,
        });
    }
    if off != raw.len() {
        return Err(invalid_data("trailing bytes in fxstock stream"));
    }
    if !any_changed {
        return Ok(base.clone());
    }

    let mut new_raw = Vec::with_capacity(raw.len());
    new_raw.extend_from_slice(&0u32.to_le_bytes());
    let mut kept_count = 0u32;
    for rec in records {
        if !rec.patch.enabled {
            continue;
        }
        kept_count = kept_count.saturating_add(1);
        new_raw.extend_from_slice(&raw[rec.prefix_before_icon.0..rec.prefix_before_icon.1]);
        let icon_bytes = rec
            .icon_override
            .as_deref()
            .unwrap_or(&raw[rec.icon_slice.0..rec.icon_slice.1]);
        let icon_len_u32 = u32::try_from(icon_bytes.len())
            .map_err(|_| invalid_input("fxstock icon exceeds u32"))?;
        new_raw.extend_from_slice(&icon_len_u32.to_le_bytes());
        new_raw.extend_from_slice(icon_bytes);
        new_raw.extend_from_slice(&rec.patch.price.to_le_bytes());
        new_raw.extend_from_slice(&rec.patch.ref_price.to_le_bytes());
        if let Some(tab) = rec.patch.direct_buy_tab {
            let mut mid_buf = raw[rec.mid.0..rec.mid.1].to_vec();
            mid_buf[7..11].fill(0);
            new_raw.extend_from_slice(&mid_buf);
            new_raw.push(rec.patch.currency);
            let mut tail_buf = raw[rec.tail.0..rec.tail.1].to_vec();
            tail_buf[6..10].fill(0);
            tail_buf[14] = 1;
            tail_buf[15..17].copy_from_slice(&tab);
            // Clear legacy `0xffffffff` block sentinel and expired `1999-01-01`
            // display dates (`tail[67..75]`) so promoted rows render on page 1.
            if let Some(rank) = rec.patch.popularity_rank {
                tail_buf[19..23].copy_from_slice(&rank.to_le_bytes());
            } else if tail_buf[19..23] == [0xff; 4] {
                tail_buf[19..23].fill(0);
            }
            if tail_buf[35..37] == 1999u16.to_le_bytes() {
                tail_buf[35..43].copy_from_slice(&DATE_2019_04_01);
            }
            if tail_buf[51..53] == 9999u16.to_le_bytes() {
                tail_buf[51..59].copy_from_slice(&DATE_1999_01_01);
            }
            if u16::from_le_bytes([tail_buf[67], tail_buf[68]]) < 2099 {
                tail_buf[67..75].copy_from_slice(&DATE_9999_12_31);
            }
            new_raw.extend_from_slice(&tail_buf);
        } else if let Some(rank) = rec.patch.popularity_rank {
            new_raw.extend_from_slice(&raw[rec.mid.0..rec.mid.1]);
            new_raw.push(rec.patch.currency);
            let mut tail_buf = raw[rec.tail.0..rec.tail.1].to_vec();
            tail_buf[19..23].copy_from_slice(&rank.to_le_bytes());
            new_raw.extend_from_slice(&tail_buf);
        } else {
            new_raw.extend_from_slice(&raw[rec.mid.0..rec.mid.1]);
            new_raw.push(rec.patch.currency);
            new_raw.extend_from_slice(&raw[rec.tail.0..rec.tail.1]);
        }
    }
    new_raw[..4].copy_from_slice(&kept_count.to_le_bytes());

    let raw_len_u32 =
        u32::try_from(new_raw.len()).map_err(|_| invalid_input("fxstock raw exceeds u32"))?;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&new_raw)?;
    let compressed = encoder.finish()?;
    let new_inner_len = u32::try_from(
        1usize
            .checked_add(4)
            .and_then(|n| n.checked_add(compressed.len()))
            .ok_or_else(|| invalid_input("fxstock inner len overflow"))?,
    )
    .map_err(|_| invalid_input("fxstock inner len exceeds u32"))?;

    let mut out_stream = Vec::with_capacity(5 + new_inner_len as usize);
    out_stream.push(0x18);
    out_stream.extend_from_slice(&new_inner_len.to_le_bytes());
    out_stream.push(0x01);
    out_stream.extend_from_slice(&raw_len_u32.to_le_bytes());
    out_stream.extend_from_slice(&compressed);

    let stream_checksum = adler32_seed0(&out_stream[5..]);
    let file_crc = adler32_seed0(&out_stream);
    Ok(Ssi1Stream {
        file_crc,
        stream_checksum,
        stream_bytes: out_stream,
    })
}
