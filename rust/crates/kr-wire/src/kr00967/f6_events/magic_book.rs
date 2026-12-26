// Event-family codecs kept as a child module of `f6_events` to preserve its public API.
use super::*;

/// `MagicBook` (`S->C 410..413, 449..454` & `C->S 606..610`) codecs verified against
/// `kr-full.exe` (`docs/f6/re-exchange-magicbook.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MagicBookKeyWire {
    pub mat1_item_id: u32,
    pub mat2_item_id: u32,
    pub result_item_id: u32,
    pub extra: u8,
}

impl MagicBookKeyWire {
    fn write_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.mat1_item_id.to_le_bytes());
        out.extend_from_slice(&self.mat2_item_id.to_le_bytes());
        out.extend_from_slice(&self.result_item_id.to_le_bytes());
        out.push(self.extra);
    }
}

/// `MagicBookItem` (`sub_D96BA0`): wire item inside `S->C 410` (bag) and `S->C 453` (buy result).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MagicBookItemWire {
    pub key: MagicBookKeyWire,
    pub uid: u32,
    pub tradable: u8,
    pub qty_or_level: u32,
    pub filetime: [u8; 8],
}

impl MagicBookItemWire {
    fn write_to(&self, out: &mut Vec<u8>) {
        self.key.write_to(out);
        out.extend_from_slice(&self.uid.to_le_bytes());
        out.push(self.tradable);
        out.extend_from_slice(&self.qty_or_level.to_le_bytes());
        out.extend_from_slice(&self.filetime);
    }
}

/// `MagicBookListing` (`sub_1153D60` + `sub_D96EA0`): wire listing inside `S->C 450` & `451`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MagicBookListingEntry {
    pub book_id: u32,
    pub sys_item_id: u32,
    pub price: u32,
    pub seller_or_title: Vec<u8>,
    pub qty: u32,
    pub grade: u32,
    pub remain_sec: u32,
    pub flag: u8,
}

impl MagicBookListingEntry {
    /// Construct a listing matching `sub_1153D60` (`listing_uid`, `qty_or_level`, `price_cash`,
    /// `seller_name`, `MagicBookKey(mat1, mat2, result_item_id, extra)`).
    pub fn from_market_row(
        listing_uid: u32,
        qty_or_level: u32,
        price_cash: u32,
        seller_name: Vec<u8>,
        mat1_item_id: u32,
        mat2_item_id: u32,
        result_item_id: u32,
    ) -> Self {
        Self {
            book_id: listing_uid,
            sys_item_id: qty_or_level,
            price: price_cash,
            seller_or_title: seller_name,
            qty: mat1_item_id,
            grade: mat2_item_id,
            remain_sec: result_item_id,
            flag: 0,
        }
    }
}

fn encode_magic_book_listings_stream(items: &[MagicBookListingEntry]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + items.len() * 44);
    inner.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        inner.extend_from_slice(&item.book_id.to_le_bytes());
        inner.extend_from_slice(&item.sys_item_id.to_le_bytes());
        inner.extend_from_slice(&item.price.to_le_bytes());
        push_str32(&mut inner, &item.seller_or_title)?;
        inner.extend_from_slice(&item.qty.to_le_bytes());
        inner.extend_from_slice(&item.grade.to_le_bytes());
        inner.extend_from_slice(&item.remain_sec.to_le_bytes());
        inner.push(item.flag);
    }
    encode_smart_stream_18_raw(&inner)
}

pub fn encode_magic_book_open_450() -> io::Result<Vec<u8>> {
    encode_magic_book_open_450_listings(&[])
}

pub fn encode_magic_book_open_450_listings(items: &[MagicBookListingEntry]) -> io::Result<Vec<u8>> {
    let stream = encode_magic_book_listings_stream(items)?;
    MagicBookReply::Status {
        status: 1,
        payload: Some(stream),
    }
    .encode(MagicBookReplyKind::Open)
}

pub fn encode_magic_book_listings_451(items: &[MagicBookListingEntry]) -> io::Result<Vec<u8>> {
    let stream = encode_magic_book_listings_stream(items)?;
    MagicBookReply::Status {
        status: 1,
        payload: Some(stream),
    }
    .encode(MagicBookReplyKind::Listings)
}

/// `S->C 410` (`sub_D7B940 -> sub_11D1760`): player's MagicBook inventory.
///
/// Exact binary layout (`sub_11D1760`): `SYSTEMTIME[16]`, `u8 player_idx`, `u32 count`,
/// `count * MagicBookItemWire` (`sub_D96BA0`).
pub fn encode_magic_book_bag_410(
    player_idx: u8,
    items: &[MagicBookItemWire],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(21 + items.len() * 30);
    inner.extend_from_slice(&encode_systemtime_16(2026, 12, 19, 0));
    inner.push(player_idx);
    inner.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        item.write_to(&mut inner);
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.blob(&stream)?;
    Ok(out.0)
}

/// `S->C 411` (`sub_D7B9C0 -> sub_13A5F00` -> `sub_13A5F80`): allowed registration prices (5-6 options).
pub fn encode_magic_book_prices_411(prices: &[u32]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + prices.len() * 4);
    inner.extend_from_slice(&(prices.len() as u32).to_le_bytes());
    for &price in prices {
        inner.extend_from_slice(&price.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.blob(&stream)?;
    Ok(out.0)
}

/// `S->C 412` (`sub_D7BA40 -> sub_13A5C20`): `(result_item_id, category_id)` map.
pub fn encode_magic_book_categories_412(entries: &[(u32, u32)]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + entries.len() * 8);
    inner.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for &(item_id, cat_id) in entries {
        inner.extend_from_slice(&item_id.to_le_bytes());
        inner.extend_from_slice(&cat_id.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.blob(&stream)?;
    Ok(out.0)
}

/// `S->C 413` (`sub_D7BAC0 -> sub_13A5FA0`): allowed MagicBook result item IDs.
pub fn encode_magic_book_allowed_items_413(item_ids: &[u32]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + item_ids.len() * 4);
    inner.extend_from_slice(&(item_ids.len() as u32).to_le_bytes());
    for &id in item_ids {
        inner.extend_from_slice(&id.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.blob(&stream)?;
    Ok(out.0)
}

/// `S->C 449` (`sub_D76FA0`): enter `CMagicBookMarketStage` (Stage 21).
pub fn encode_magic_book_enter_449(ok: u8, notice: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(ok)?;
    if ok != 0 {
        out.string(notice)?;
    }
    Ok(out.0)
}

/// `S->C 452` (`sub_D7C5C0`): register/sell MagicBook ACK.
pub fn encode_magic_book_register_ack_452(
    player_idx: u8,
    ok: u8,
    remove_from_bag: u8,
    book_uid: u32,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(player_idx)?;
    out.u8(ok)?;
    if ok != 0 {
        out.u8(remove_from_bag)?;
        out.u32(book_uid)?;
    }
    Ok(out.0)
}

/// `S->C 453` (`sub_1156010`): buy MagicBook result (`err = 0` success + item, `1` AlreadyHave, `2` Processing, `3` PurchaseFailed).
pub fn encode_magic_book_buy_result_453(
    ok: u8,
    err: u32,
    bought: Option<&MagicBookItemWire>,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(ok)?;
    if ok != 0 {
        out.u32(err)?;
        if err == 0 {
            let item = bought.ok_or_else(bad_seasonal_body)?;
            let mut inner = Vec::with_capacity(32);
            item.write_to(&mut inner);
            let stream = encode_smart_stream_18_raw(&inner)?;
            out.blob(&stream)?;
        }
    }
    Ok(out.0)
}

pub fn decode_magic_book_enter_606(body: &[u8]) -> io::Result<u8> {
    let mut r = Reader::new(body)?;
    let player_idx = r.u8()?;
    r.finish()?;
    Ok(player_idx)
}

pub fn decode_magic_book_cat_607(body: &[u8]) -> io::Result<(u16, u8)> {
    let mut r = Reader::new(body)?;
    let cat_id = r.u16()?;
    let page = r.u8()?;
    r.finish()?;
    Ok((cat_id, page))
}

pub fn decode_magic_book_search_608(body: &[u8]) -> io::Result<(Vec<u8>, u16, u8, Vec<u32>)> {
    let mut r = Reader::new(body)?;
    let query = r.string()?;
    let page = r.u16()?;
    let flag = r.u8()?;
    let count = r.count32()?;
    let ids = r.list(count, 4, |r| r.u32())?;
    r.finish()?;
    Ok((query, page, flag, ids))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagicBookRegisterRequest609 {
    pub player_idx: u8,
    pub book_uid: u32,
    pub price_cash: u32,
}

impl MagicBookRegisterRequest609 {
    pub const OPCODE: u32 = 609;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let book_uid = r.u32()?;
        let price_cash = r.u32()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            book_uid,
            price_cash,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.book_uid)?;
        out.u32(self.price_cash)?;
        Ok(out.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagicBookBuyRequest610 {
    pub mat1_item_id: u32,
    pub mat2_item_id: u32,
    pub result_item_id: u32,
    pub listing_uid: u32,
}

impl MagicBookBuyRequest610 {
    pub const OPCODE: u32 = 610;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let mat1_item_id = r.u32()?;
        let mat2_item_id = r.u32()?;
        let result_item_id = r.u32()?;
        let listing_uid = r.u32()?;
        r.finish()?;
        Ok(Self {
            mat1_item_id,
            mat2_item_id,
            result_item_id,
            listing_uid,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.mat1_item_id)?;
        out.u32(self.mat2_item_id)?;
        out.u32(self.result_item_id)?;
        out.u32(self.listing_uid)?;
        Ok(out.0)
    }
}

pub fn encode_magic_book_rewards_454(rewards: &[(u32, u32, &[u8])]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + rewards.len() * 16);
    inner.extend_from_slice(&(rewards.len() as u32).to_le_bytes());
    for &(item_id, qty, desc) in rewards {
        inner.extend_from_slice(&item_id.to_le_bytes());
        inner.extend_from_slice(&qty.to_le_bytes());
        push_str32(&mut inner, desc)?;
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u8(1)?;
    out.blob(&stream)?;
    Ok(out.0)
}
