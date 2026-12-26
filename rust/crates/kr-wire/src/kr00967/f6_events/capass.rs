// Event-family codecs kept as a child module of `f6_events` to preserve its public API.
use super::*;

/// `CA Pass` (`C->S 668` / `S->C 661` `u32 tag + blob32` inner `0x18` encoders).
/// Verified against `CA.exe` `CCAPassMgr::OnPacket` (`0x009599C0`, tags `0..=9`).
///
/// `S->C 661 tag 2` (`0x0095A340 -> 0x005027F0`): CAPass Coin Shop category tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaPassStoreMenuEntry {
    pub menu_id: u32,
    pub menu_name: Vec<u8>,
    pub sort_order: u32,
    pub start_ts: [u8; 16],
    pub end_ts: [u8; 16],
}

/// `S->C 661 tag 3` (`0x0095A430 -> 0x005025C0`, 108B): CAPass Coin Shop item entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaPassStoreItemEntry {
    pub shop_uid: u32,
    pub menu_name: Vec<u8>,
    pub reward_sys_item_id: u32,
    pub reward_qty: u32,
    pub reward_period_days: u32,
    pub limit_type: u32,
    pub limit_count: u32,
    pub coin_sys_item_id: u32,
    pub coin_price: u32,
    pub req_pass_points: u32,
    pub desc1: Vec<u8>,
    pub desc2: Vec<u8>,
}

/// `S->C 661 tag 4` (`0x0095A5C0 -> 0x00502430`, 68B): CAPass Point Shop tier reward entry.
/// `track` MUST be `b"Basic"` (top row) or `b"Plus"` (bottom row, checked at `0x009415B0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaPassPointTierEntry {
    pub point_item_sn: u32,
    pub req_points: u32,
    pub track: Vec<u8>,
    pub reward_sys_item_id: u32,
    pub reward_qty: u32,
    pub reward_period_days: u32,
    pub desc: Vec<u8>,
}

/// Windows `SYSTEMTIME` (`8 * u16_le`: `[wYear, wMonth, wDayOfWeek(0), wDay, wHour, wMinute, wSecond, wMilliseconds]`),
/// read by `TLShop` `S->C 612 tag 0` (`0x00536AC0 -> 0x014E9DA0 -> 0x01497530`).
pub fn encode_systemtime_16(year: u16, month: u16, day: u16, hour: u16) -> [u8; 16] {
    let words = [year, month, 0, day, hour, 0, 0, 0];
    let mut out = [0u8; 16];
    for (i, w) in words.into_iter().enumerate() {
        out[i * 2..i * 2 + 2].copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// SQL `TIMESTAMP_STRUCT` (`[year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16, fraction_ns: u32]`),
/// read by `0x004CA340 -> 0x014E9A40` in `CA Pass` (`S->C 661 tag 1 / 2 / 5 / 6 / 8`)
/// and `DropTheTem` (`S->C 613 tag 0` -> `0x01497540`).
pub fn encode_ctimestamp_16(year: u16, month: u16, day: u16, hour: u16) -> [u8; 16] {
    let words = [year, month, day, hour, 0, 0, 0, 0];
    let mut out = [0u8; 16];
    for (i, w) in words.into_iter().enumerate() {
        out[i * 2..i * 2 + 2].copy_from_slice(&w.to_le_bytes());
    }
    out
}

pub fn encode_capass_reply_661(tag: u32, inner: &[u8]) -> io::Result<Vec<u8>> {
    let stream = encode_smart_stream_18_raw(inner)?;
    SeasonalBuffer {
        tag,
        payload: stream,
    }
    .encode(SeasonalBufferRoute::CAPassReply)
}

/// `S->C 661 tag 0` (`0x0095A050 -> 0x00502A90`): Open ACK (`u8 player_idx, u8 err_code`).
pub fn encode_capass_open_661_tag0(player_idx: u8, err_code: u8) -> io::Result<Vec<u8>> {
    encode_capass_reply_661(0, &[player_idx, err_code])
}

/// `S->C 661 tag 1` (`0x0095A1F0 -> 0x00502220`): Season config (`u8 count=1 + u32 season_id, u32 max_tier, CTimestamp16 start, CTimestamp16 end`).
pub fn encode_capass_season_661_tag1(
    season_id: u32,
    max_tier: u32,
    start_ts: [u8; 16],
    end_ts: [u8; 16],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(41);
    inner.push(1);
    inner.extend_from_slice(&season_id.to_le_bytes());
    inner.extend_from_slice(&max_tier.to_le_bytes());
    inner.extend_from_slice(&start_ts);
    inner.extend_from_slice(&end_ts);
    encode_capass_reply_661(1, &inner)
}

/// `S->C 661 tag 2` (`0x0095A340 -> 0x005027F0`): Store menu tabs.
pub fn encode_capass_store_menu_661_tag2(menus: &[CaPassStoreMenuEntry]) -> io::Result<Vec<u8>> {
    let count = u8::try_from(menus.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(1 + menus.len() * 48);
    inner.push(count);
    for m in menus {
        inner.extend_from_slice(&m.menu_id.to_le_bytes());
        push_str32(&mut inner, &m.menu_name)?;
        inner.extend_from_slice(&m.sort_order.to_le_bytes());
        inner.extend_from_slice(&m.start_ts);
        inner.extend_from_slice(&m.end_ts);
    }
    encode_capass_reply_661(2, &inner)
}

/// `S->C 661 tag 3` (`0x0095A430 -> 0x005025C0`): Store item catalog (108B records).
pub fn encode_capass_store_items_661_tag3(items: &[CaPassStoreItemEntry]) -> io::Result<Vec<u8>> {
    let count = u32::try_from(items.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(4 + items.len() * 64);
    inner.extend_from_slice(&count.to_le_bytes());
    for it in items {
        inner.extend_from_slice(&it.shop_uid.to_le_bytes());
        push_str32(&mut inner, &it.menu_name)?;
        inner.extend_from_slice(&it.reward_sys_item_id.to_le_bytes());
        inner.extend_from_slice(&it.reward_qty.to_le_bytes());
        inner.extend_from_slice(&it.reward_period_days.to_le_bytes());
        inner.extend_from_slice(&it.limit_type.to_le_bytes());
        inner.extend_from_slice(&it.limit_count.to_le_bytes());
        inner.extend_from_slice(&it.coin_sys_item_id.to_le_bytes());
        inner.extend_from_slice(&it.coin_price.to_le_bytes());
        inner.extend_from_slice(&it.req_pass_points.to_le_bytes());
        push_str32(&mut inner, &it.desc1)?;
        push_str32(&mut inner, &it.desc2)?;
    }
    encode_capass_reply_661(3, &inner)
}

/// `S->C 661 tag 4` (`0x0095A5C0 -> 0x00502430`): Point Shop tier rewards (Basic & Plus rows).
pub fn encode_capass_point_store_661_tag4(tiers: &[CaPassPointTierEntry]) -> io::Result<Vec<u8>> {
    let count = u8::try_from(tiers.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(1 + tiers.len() * 40);
    inner.push(count);
    for t in tiers {
        inner.extend_from_slice(&t.point_item_sn.to_le_bytes());
        inner.extend_from_slice(&t.req_points.to_le_bytes());
        push_str32(&mut inner, &t.track)?;
        inner.extend_from_slice(&t.reward_sys_item_id.to_le_bytes());
        inner.extend_from_slice(&t.reward_qty.to_le_bytes());
        inner.extend_from_slice(&t.reward_period_days.to_le_bytes());
        push_str32(&mut inner, &t.desc)?;
    }
    encode_capass_reply_661(4, &inner)
}

/// `S->C 661 tag 5` (`0x0095A770 -> 0x00502940`): Store purchase restriction counters.
pub fn encode_capass_store_restrictions_661_tag5(
    player_idx: u8,
    counts: &[(u32, u32, [u8; 16])],
) -> io::Result<Vec<u8>> {
    let n = u32::try_from(counts.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(5 + counts.len() * 24);
    inner.push(player_idx);
    inner.extend_from_slice(&n.to_le_bytes());
    for &(shop_uid, bought_count, ts) in counts {
        inner.extend_from_slice(&shop_uid.to_le_bytes());
        inner.extend_from_slice(&bought_count.to_le_bytes());
        inner.extend_from_slice(&ts);
    }
    encode_capass_reply_661(5, &inner)
}

/// `S->C 661 tag 6` (`0x0095A8A0 -> 0x00502310`): Point Shop claimed tier history.
pub fn encode_capass_point_history_661_tag6(
    player_idx: u8,
    claims: &[(&[u8], u32, [u8; 16])],
) -> io::Result<Vec<u8>> {
    let n = u32::try_from(claims.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(5 + claims.len() * 28);
    inner.push(player_idx);
    inner.extend_from_slice(&n.to_le_bytes());
    for &(label, point_item_sn, ts) in claims {
        push_str32(&mut inner, label)?;
        inner.extend_from_slice(&point_item_sn.to_le_bytes());
        inner.extend_from_slice(&ts);
    }
    encode_capass_reply_661(6, &inner)
}

/// `S->C 661 tag 7` (`0x0095AA10 -> 0x00502A20`): User Battle Pass points & Plus unlock flag.
pub fn encode_capass_user_state_661_tag7(pass_points: u32, has_plus: bool) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(5);
    inner.extend_from_slice(&pass_points.to_le_bytes());
    inner.push(u8::from(has_plus));
    encode_capass_reply_661(7, &inner)
}

/// `S->C 661 tag 8` (`0x0095AAC0 -> 0x00502B90`): CAPass Coin Shop purchase result (reply to `C->S 668 tag 2`).
#[allow(clippy::too_many_arguments)]
pub fn encode_capass_store_buy_result_661_tag8(
    player_idx: u8,
    err_code: u8,
    reward_sys_item_id: u32,
    reward_qty: u32,
    reward_period_days: u32,
    desc: &[u8],
    coin_sys_item_id: u32,
    coin_spent: u32,
    shop_uid: u32,
    ts: [u8; 16],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(48 + desc.len());
    inner.push(player_idx);
    inner.push(err_code);
    inner.extend_from_slice(&reward_sys_item_id.to_le_bytes());
    inner.extend_from_slice(&reward_qty.to_le_bytes());
    inner.extend_from_slice(&reward_period_days.to_le_bytes());
    push_str32(&mut inner, desc)?;
    inner.extend_from_slice(&coin_sys_item_id.to_le_bytes());
    inner.extend_from_slice(&coin_spent.to_le_bytes());
    inner.extend_from_slice(&shop_uid.to_le_bytes());
    inner.extend_from_slice(&ts);
    encode_capass_reply_661(8, &inner)
}

/// `S->C 661 tag 9` (`0x0095ADD0 -> 0x00502AF0`): Point Shop tier claim result (reply to `C->S 668 tag 3`).
pub fn encode_capass_point_claim_result_661_tag9(
    player_idx: u8,
    err_code: u8,
    reward_sys_item_id: u32,
    reward_qty: u32,
    reward_period_days: u32,
    point_item_sn: u32,
    desc: &[u8],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(24 + desc.len());
    inner.push(player_idx);
    inner.push(err_code);
    inner.extend_from_slice(&reward_sys_item_id.to_le_bytes());
    inner.extend_from_slice(&reward_qty.to_le_bytes());
    inner.extend_from_slice(&reward_period_days.to_le_bytes());
    inner.extend_from_slice(&point_item_sn.to_le_bytes());
    push_str32(&mut inner, desc)?;
    encode_capass_reply_661(9, &inner)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaPassClientAction {
    Open { player_idx: u8 },
    Close { player_idx: u8 },
    StoreBuy { player_idx: u8, shop_uid: u32 },
    ClaimPointTier { player_idx: u8, point_item_sn: u32 },
}

pub fn decode_capass_request_668(body: &[u8]) -> io::Result<CaPassClientAction> {
    let buf = SeasonalBuffer::decode(SeasonalBufferRoute::CAPassRequest, body)?;
    let inner = decode_smart_stream_18(&buf.payload, 1024)?;
    match buf.tag {
        0 => Ok(CaPassClientAction::Open {
            player_idx: inner.first().copied().unwrap_or(0),
        }),
        1 => Ok(CaPassClientAction::Close {
            player_idx: inner.first().copied().unwrap_or(0),
        }),
        2 => {
            if inner.len() < 5 {
                return Err(bad_seasonal_body());
            }
            Ok(CaPassClientAction::StoreBuy {
                player_idx: inner[0],
                shop_uid: u32::from_le_bytes(inner[1..5].try_into().expect("4B")),
            })
        }
        3 => {
            if inner.len() < 5 {
                return Err(bad_seasonal_body());
            }
            Ok(CaPassClientAction::ClaimPointTier {
                player_idx: inner[0],
                point_item_sn: u32::from_le_bytes(inner[1..5].try_into().expect("4B")),
            })
        }
        _ => Err(bad_seasonal_body()),
    }
}
