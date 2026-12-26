// Event-family codecs kept as a child module of `f6_events` to preserve its public API.
use super::*;

/// `Time Shop` (`TLShop` `C->S 594` / `S->C 612`, `u8 tag + blob32`) and
/// `DropTheTem` (`C->S 595` / `S->C 613`, `u8 tag + blob32`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TlShopFrame {
    pub tag: u8,
    pub inner: Vec<u8>,
}

impl TlShopFrame {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let tag = r.u8()?;
        let blob = r.blob()?;
        r.finish()?;
        let inner = decode_smart_stream_18(&blob, 16_384)?;
        Ok(Self { tag, inner })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let stream = encode_smart_stream_18_raw(&self.inner)?;
        let mut out = Writer::default();
        out.u8(self.tag)?;
        out.blob(&stream)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TlShopCatalogEntry {
    pub tl_item_key: u32,
    pub flag: u8,
    pub sys_item_id: u32,
    pub title: Vec<u8>,
    pub qty: u32,
    pub duration_days: u32,
    pub grade: u32,
    pub badge_text: Vec<u8>,
    pub desc_text: Vec<u8>,
    pub category: u32,
    /// `0` = Lucci / game currency.
    pub currency: u8,
    pub orig_price: u32,
    pub sale_price: u32,
    pub is_hot: u8,
}

/// `S->C 612 tag 6` (`0x008EB8A6 -> 0x008EB920 -> 0x008ECA20`, cached as `tlsc.ssd` — MUST precede `tag 0` & `tag 7`!).
pub fn encode_tlshop_catalog_612_tag6(items: &[TlShopCatalogEntry]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + items.len() * 64);
    inner.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        inner.extend_from_slice(&item.tl_item_key.to_le_bytes());
        inner.push(item.flag);
        inner.extend_from_slice(&item.sys_item_id.to_le_bytes());
        push_str32(&mut inner, &item.title)?;
        inner.extend_from_slice(&item.qty.to_le_bytes());
        inner.extend_from_slice(&item.duration_days.to_le_bytes());
        inner.extend_from_slice(&item.grade.to_le_bytes());
        push_str32(&mut inner, &item.badge_text)?;
        push_str32(&mut inner, &item.desc_text)?;
        inner.extend_from_slice(&item.category.to_le_bytes());
        inner.push(item.currency);
        inner.extend_from_slice(&item.orig_price.to_le_bytes());
        inner.extend_from_slice(&item.sale_price.to_le_bytes());
        inner.push(item.is_hot);
    }
    TlShopFrame { tag: 6, inner }.encode()
}

/// `S->C 612 tag 0` (`0x008EBC10 -> 0x00536870`, `30B` inner: instantiates `CTLShopDlg`).
pub fn encode_tlshop_open_612_tag0(
    mode: u8,
    err_code: u8,
    refresh_sn: u64,
    expire_systemtime: [u8; 16],
    remain_refresh: u32,
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(30);
    inner.push(mode);
    inner.push(err_code);
    inner.extend_from_slice(&refresh_sn.to_le_bytes());
    inner.extend_from_slice(&expire_systemtime);
    inner.extend_from_slice(&remain_refresh.to_le_bytes());
    TlShopFrame { tag: 0, inner }.encode()
}

/// `S->C 612 tag 7` (`0x008EB897 -> 0x008EB9C0 -> 0x00536610`: `u32_le count + count * (str32 buyer_name, u32_le tl_item_key)`).
pub fn encode_tlshop_slots_612_tag7(slots: &[(&[u8], u32)]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + slots.len() * 16);
    inner.extend_from_slice(&(slots.len() as u32).to_le_bytes());
    for &(label, key) in slots {
        push_str32(&mut inner, label)?;
        inner.extend_from_slice(&key.to_le_bytes());
    }
    TlShopFrame { tag: 7, inner }.encode()
}

/// `S->C 612 tag 8` (`0x008EBA70 -> 0x008EDC50`, `63B` inner):
/// `u8 tab_idx(0|1), u64_le refresh_sn_ymdhms, u32_le remain_refresh, 10 * (u32_le tl_item_key, u8 is_sold_out)`.
pub fn encode_tlshop_board_612_tag8(
    tab_idx: u8,
    refresh_sn_ymdhms: u64,
    remain_refresh: u32,
    cards: &[(u32, u8); 10],
) -> io::Result<Vec<u8>> {
    if tab_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut inner = Vec::with_capacity(63);
    inner.push(tab_idx);
    inner.extend_from_slice(&refresh_sn_ymdhms.to_le_bytes());
    inner.extend_from_slice(&remain_refresh.to_le_bytes());
    for &(tl_item_key, sold_out) in cards {
        inner.extend_from_slice(&tl_item_key.to_le_bytes());
        inner.push(sold_out);
    }
    TlShopFrame { tag: 8, inner }.encode()
}

/// `S->C 612 tag 1` (`0x008EBFB0 -> 0x00536710`: purchase ack).
pub fn encode_tlshop_buy_612_tag1(
    slot_idx: u8,
    err_code: u8,
    tl_item_key: u32,
    rewards: &[(u32, u32, u32)],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(16 + rewards.len() * 12);
    inner.push(slot_idx);
    inner.push(err_code);
    inner.extend_from_slice(&tl_item_key.to_le_bytes());
    inner.push(u8::try_from(rewards.len()).map_err(|_| bad_seasonal_body())?);
    for &(sys_id, qty, dur) in rewards {
        inner.extend_from_slice(&sys_id.to_le_bytes());
        inner.extend_from_slice(&qty.to_le_bytes());
        inner.extend_from_slice(&dur.to_le_bytes());
    }
    TlShopFrame { tag: 1, inner }.encode()
}

/// `S->C 613 tag 0` (`DropTheTem` `0x005D2CB0 -> 0x0051A960`: `u8 player_idx, u8 err(0), u32 season_id, u32 cd_sys_item_id, 16B ts, u32 season_point, 2 * 16B board_costs`).
pub fn encode_dropthetem_open_613_tag0_full(
    player_idx: u8,
    err_code: u8,
    season_id: u32,
    cd_sys_item_id: u32,
    expire_ts: [u8; 16],
    season_point: u32,
    board_costs: [[u32; 4]; 2],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(62);
    inner.push(player_idx);
    inner.push(err_code);
    inner.extend_from_slice(&season_id.to_le_bytes());
    inner.extend_from_slice(&cd_sys_item_id.to_le_bytes());
    inner.extend_from_slice(&expire_ts);
    inner.extend_from_slice(&season_point.to_le_bytes());
    for costs in &board_costs {
        for &v in costs {
            inner.extend_from_slice(&v.to_le_bytes());
        }
    }
    TlShopFrame { tag: 0, inner }.encode()
}

/// Legacy default wrapper for `S->C 613 tag 0`.
pub fn encode_dropthetem_open_613_tag0(expire_ts: [u8; 16]) -> io::Result<Vec<u8>> {
    encode_dropthetem_open_613_tag0_full(
        0,
        0,
        1,
        700_001,
        expire_ts,
        0,
        [[1, 1, 0, 1], [3, 2, 0, 2]],
    )
}

/// Decoded `C->S 595` (`CDropTheTemMgr`, `0x005D2A90`) request variants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropTheTemRequest595 {
    /// `tag 0`: Open `CDTTDlg`.
    Open { player_idx: u8 },
    /// `tag 1`: Close `CDTTDlg`.
    Close { player_idx: u8 },
    /// `tag 2`: Spin board (`board_kind`: `0` = Lower, `1` = High).
    Spin { player_idx: u8, board_kind: u8 },
    /// `tag 3`: Refresh 8-slot board using CD Boom.
    Refresh { player_idx: u8, board_kind: u8 },
    /// `tag 4`: Claim Mileage Point Reward (`reward_idx`: `0..=3`).
    ClaimPointReward {
        player_idx: u8,
        reward_kind: u8,
        reward_idx: u8,
    },
    /// `tag 5`: Ack to `S->C 613 tag 8`.
    Ack { player_idx: u8, err: u8 },
    /// `tag 6`: Toggle slot lock on `(board_kind, slot_idx)`.
    ToggleLock {
        player_idx: u8,
        board_kind: u8,
        slot_idx: u8,
    },
    /// `tag 7`: Free PC-Room board refresh.
    PcRoomRefresh { player_idx: u8, board_kind: u8 },
    /// `tag 8`: Open `CDTTSeasonShopDlg`.
    OpenSeasonShop { player_idx: u8 },
    /// `tag 9`: Buy Season Shop item (normal tab).
    BuySeasonShopNormal { player_idx: u8, shop_item_uid: u32 },
    /// `tag 10`: Buy Season Shop item (special/collection tab).
    BuySeasonShopSpecial { player_idx: u8, shop_item_uid: u32 },
}

impl DropTheTemRequest595 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let frame = TlShopFrame::decode(body)?;
        let b = &frame.inner;
        let need = |n: usize| -> io::Result<()> {
            if b.len() < n {
                Err(bad_seasonal_body())
            } else {
                Ok(())
            }
        };
        let u32_at = |off: usize| -> u32 {
            u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
        };
        match frame.tag {
            0 => {
                need(1)?;
                Ok(Self::Open { player_idx: b[0] })
            }
            1 => {
                need(1)?;
                Ok(Self::Close { player_idx: b[0] })
            }
            2 => {
                need(2)?;
                Ok(Self::Spin {
                    player_idx: b[0],
                    board_kind: b[1],
                })
            }
            3 => {
                need(2)?;
                Ok(Self::Refresh {
                    player_idx: b[0],
                    board_kind: b[1],
                })
            }
            4 => {
                need(3)?;
                Ok(Self::ClaimPointReward {
                    player_idx: b[0],
                    reward_kind: b[1],
                    reward_idx: b[2],
                })
            }
            5 => {
                need(2)?;
                Ok(Self::Ack {
                    player_idx: b[0],
                    err: b[1],
                })
            }
            6 => {
                need(3)?;
                Ok(Self::ToggleLock {
                    player_idx: b[0],
                    board_kind: b[1],
                    slot_idx: b[2],
                })
            }
            7 => {
                need(2)?;
                Ok(Self::PcRoomRefresh {
                    player_idx: b[0],
                    board_kind: b[1],
                })
            }
            8 => {
                need(1)?;
                Ok(Self::OpenSeasonShop { player_idx: b[0] })
            }
            9 => {
                need(5)?;
                Ok(Self::BuySeasonShopNormal {
                    player_idx: b[0],
                    shop_item_uid: u32_at(1),
                })
            }
            10 => {
                need(5)?;
                Ok(Self::BuySeasonShopSpecial {
                    player_idx: b[0],
                    shop_item_uid: u32_at(1),
                })
            }
            _ => Err(bad_seasonal_body()),
        }
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let (tag, inner) = match *self {
            Self::Open { player_idx } => (0, vec![player_idx]),
            Self::Close { player_idx } => (1, vec![player_idx]),
            Self::Spin {
                player_idx,
                board_kind,
            } => (2, vec![player_idx, board_kind]),
            Self::Refresh {
                player_idx,
                board_kind,
            } => (3, vec![player_idx, board_kind]),
            Self::ClaimPointReward {
                player_idx,
                reward_kind,
                reward_idx,
            } => (4, vec![player_idx, reward_kind, reward_idx]),
            Self::Ack { player_idx, err } => (5, vec![player_idx, err]),
            Self::ToggleLock {
                player_idx,
                board_kind,
                slot_idx,
            } => (6, vec![player_idx, board_kind, slot_idx]),
            Self::PcRoomRefresh {
                player_idx,
                board_kind,
            } => (7, vec![player_idx, board_kind]),
            Self::OpenSeasonShop { player_idx } => (8, vec![player_idx]),
            Self::BuySeasonShopNormal {
                player_idx,
                shop_item_uid,
            } => {
                let mut v = Vec::with_capacity(5);
                v.push(player_idx);
                v.extend_from_slice(&shop_item_uid.to_le_bytes());
                (9, v)
            }
            Self::BuySeasonShopSpecial {
                player_idx,
                shop_item_uid,
            } => {
                let mut v = Vec::with_capacity(5);
                v.push(player_idx);
                v.extend_from_slice(&shop_item_uid.to_le_bytes());
                (10, v)
            }
        };
        TlShopFrame { tag, inner }.encode()
    }
}

/// One of the 8 fixed board slots in `S->C 613 tag 1/2` (`0x0051A590`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DttSlotWire {
    pub slot_uid: u32,
    pub is_s_item: u8,
    pub sys_item_id: u32,
    pub count: u32,
    pub period_days: u32,
    pub label: Vec<u8>,
}

/// One board (`0` = Lower, `1` = High) in `S->C 613 tag 1/2`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DttBoardWire {
    pub board_kind: u8,
    pub pcroom_refresh_left: u32,
    pub next_refresh_ts: [u8; 16],
    pub slots: [DttSlotWire; 8],
}

/// `S->C 613 tag 1` (single board) or `tag 2` (both boards) (`0x005D2FD0 -> 0x0051A590`).
pub fn encode_dropthetem_boards_613(
    player_idx: u8,
    reset_locks: u8,
    my_point: u32,
    claimed: [u32; 4],
    boards: &[DttBoardWire],
    season_point: Option<u32>,
) -> io::Result<Vec<u8>> {
    let tag = match boards.len() {
        1 => 1u8,
        2 => 2u8,
        _ => return Err(bad_seasonal_body()),
    };
    let mut inner = Vec::with_capacity(32 + boards.len() * 256);
    inner.push(player_idx);
    inner.push(reset_locks);
    inner.extend_from_slice(&my_point.to_le_bytes());
    for c in claimed {
        inner.extend_from_slice(&c.to_le_bytes());
    }
    for board in boards {
        inner.push(board.board_kind);
        inner.extend_from_slice(&board.pcroom_refresh_left.to_le_bytes());
        inner.extend_from_slice(&board.next_refresh_ts);
        for slot in &board.slots {
            inner.extend_from_slice(&slot.slot_uid.to_le_bytes());
            inner.push(slot.is_s_item);
            inner.extend_from_slice(&slot.sys_item_id.to_le_bytes());
            inner.extend_from_slice(&slot.count.to_le_bytes());
            inner.extend_from_slice(&slot.period_days.to_le_bytes());
            push_str32(&mut inner, &slot.label)?;
        }
    }
    if let Some(sp) = season_point {
        inner.extend_from_slice(&sp.to_le_bytes());
    }
    TlShopFrame { tag, inner }.encode()
}

/// One of the 4 fixed mileage point rewards in `S->C 613 tag 3` (`0x0051AC40`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DttPointRewardWire {
    pub reward_uid: u32,
    pub reward_kind: u8,
    pub required_point: u32,
    pub sys_item_id: u32,
    pub count: u32,
    pub period_days: u32,
    pub name: Vec<u8>,
    pub desc: Vec<u8>,
    pub extra: u32,
}

/// `S->C 613 tag 3` (`0x005D31D0 -> 0x0051AC40`): 4 fixed mileage point rewards.
pub fn encode_dropthetem_point_rewards_613_tag3(
    rewards: &[DttPointRewardWire; 4],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(256);
    for r in rewards {
        inner.extend_from_slice(&r.reward_uid.to_le_bytes());
        inner.push(r.reward_kind);
        inner.extend_from_slice(&r.required_point.to_le_bytes());
        inner.extend_from_slice(&r.sys_item_id.to_le_bytes());
        inner.extend_from_slice(&r.count.to_le_bytes());
        inner.extend_from_slice(&r.period_days.to_le_bytes());
        push_str32(&mut inner, &r.name)?;
        push_str32(&mut inner, &r.desc)?;
        inner.extend_from_slice(&r.extra.to_le_bytes());
    }
    TlShopFrame { tag: 3, inner }.encode()
}

/// `S->C 613 tag 4` (`0x005D3260 -> 0x0051A830`): updated mileage claim flags `[u32; 4]`.
pub fn encode_dropthetem_claim_flags_613_tag4(
    player_idx: u8,
    claimed: [u32; 4],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(17);
    inner.push(player_idx);
    for c in claimed {
        inner.extend_from_slice(&c.to_le_bytes());
    }
    TlShopFrame { tag: 4, inner }.encode()
}

/// Payload for `S->C 613 tag 5` (`0x005D3690 -> 0x0051AD50`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DttSpinResult613 {
    pub player_idx: u8,
    pub err_code: u8,
    pub win_slot_idx: u32,
    pub new_cd_count: u32,
    pub unlocked_slot_on_win: bool,
    pub item_uid: u32,
    pub is_s_item: u8,
    pub sys_item_id: u32,
    pub count: u32,
    pub period_days: u32,
    pub name: Vec<u8>,
    pub has_lock_update: bool,
    pub new_lock_extra_cd: u32,
    pub board_kind: u8,
    pub unlocked_slot_idx: u8,
}

/// `S->C 613 tag 5` (`0x005D3690 -> 0x0051AD50`): spin animation + reward result.
pub fn encode_dropthetem_spin_result_613_tag5(res: &DttSpinResult613) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(64 + res.name.len());
    inner.push(res.player_idx);
    inner.push(res.err_code);
    inner.extend_from_slice(&res.win_slot_idx.to_le_bytes());
    inner.extend_from_slice(&res.new_cd_count.to_le_bytes());
    inner.push(u8::from(res.unlocked_slot_on_win));
    inner.extend_from_slice(&res.item_uid.to_le_bytes());
    inner.push(res.is_s_item);
    inner.extend_from_slice(&res.sys_item_id.to_le_bytes());
    inner.extend_from_slice(&res.count.to_le_bytes());
    inner.extend_from_slice(&res.period_days.to_le_bytes());
    push_str32(&mut inner, &res.name)?;
    inner.push(u8::from(res.has_lock_update));
    inner.extend_from_slice(&res.new_lock_extra_cd.to_le_bytes());
    inner.push(res.board_kind);
    inner.push(res.unlocked_slot_idx);
    TlShopFrame { tag: 5, inner }.encode()
}

/// `S->C 613 tag 6` (`0x005D3710 -> 0x0051AC00`): board refresh result.
pub fn encode_dropthetem_refresh_result_613_tag6(
    player_idx: u8,
    err_code: u8,
    new_cd_count: u32,
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(6);
    inner.push(player_idx);
    inner.push(err_code);
    inner.extend_from_slice(&new_cd_count.to_le_bytes());
    TlShopFrame { tag: 6, inner }.encode()
}

/// `S->C 613 tag 7` (`0x005D3760 -> 0x0051AA80`): mileage point reward claim result.
#[allow(clippy::too_many_arguments)]
pub fn encode_dropthetem_point_reward_result_613_tag7(
    player_idx: u8,
    err_code: u8,
    reward_idx: u8,
    item_uid: u32,
    sys_item_id: u32,
    count: u32,
    period_days: u32,
    name: &[u8],
    desc: &[u8],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(32 + name.len() + desc.len());
    inner.push(player_idx);
    inner.push(err_code);
    inner.push(reward_idx);
    inner.extend_from_slice(&item_uid.to_le_bytes());
    inner.extend_from_slice(&sys_item_id.to_le_bytes());
    inner.extend_from_slice(&count.to_le_bytes());
    inner.extend_from_slice(&period_days.to_le_bytes());
    push_str32(&mut inner, name)?;
    push_str32(&mut inner, desc)?;
    TlShopFrame { tag: 7, inner }.encode()
}

/// `S->C 613 tag 9` (`0x005D38C0 -> 0x0051A8D0`): slot lock toggle result.
pub fn encode_dropthetem_lock_result_613_tag9(
    player_idx: u8,
    ok: bool,
    board_kind: u8,
    slot_idx: u8,
    is_locked: u8,
    total_lock_extra_cd: u32,
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(9);
    inner.push(player_idx);
    inner.push(u8::from(ok));
    inner.push(board_kind);
    inner.push(slot_idx);
    inner.push(is_locked);
    inner.extend_from_slice(&total_lock_extra_cd.to_le_bytes());
    TlShopFrame { tag: 9, inner }.encode()
}

/// One Season Shop catalog entry in `S->C 613 tag 12` (`0x005D3A10 -> 0x005D4AE0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DttSeasonShopItemWire {
    pub shop_uid: u32,
    pub sys_item_id: u32,
    pub count: u32,
    pub period_days: u32,
    pub name: Vec<u8>,
    pub desc: Vec<u8>,
    pub price_season_point: u32,
    pub stock_limit: u32,
    pub is_special: u8,
    pub extra_desc: Vec<u8>,
    pub is_owned: u8,
    pub category: u8,
    pub sort_order: u32,
}

/// `S->C 613 tag 12` (`0x005D3A10 -> 0x005D4AE0`): Season Point Shop catalog.
pub fn encode_dropthetem_season_shop_613_tag12(
    player_idx: u8,
    season_point: u32,
    items: &[DttSeasonShopItemWire],
) -> io::Result<Vec<u8>> {
    let count = u8::try_from(items.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(6 + items.len() * 64);
    inner.push(player_idx);
    inner.extend_from_slice(&season_point.to_le_bytes());
    inner.push(count);
    for it in items {
        inner.extend_from_slice(&it.shop_uid.to_le_bytes());
        inner.extend_from_slice(&it.sys_item_id.to_le_bytes());
        inner.extend_from_slice(&it.count.to_le_bytes());
        inner.extend_from_slice(&it.period_days.to_le_bytes());
        push_str32(&mut inner, &it.name)?;
        push_str32(&mut inner, &it.desc)?;
        inner.extend_from_slice(&it.price_season_point.to_le_bytes());
        inner.extend_from_slice(&it.stock_limit.to_le_bytes());
        inner.push(it.is_special);
        push_str32(&mut inner, &it.extra_desc)?;
        inner.push(it.is_owned);
        inner.push(it.category);
        inner.extend_from_slice(&it.sort_order.to_le_bytes());
    }
    TlShopFrame { tag: 12, inner }.encode()
}

/// `S->C 613 tag 13` (`0x005D3950 -> 0x0051AB40`): Season Shop purchase result.
#[allow(clippy::too_many_arguments)]
pub fn encode_dropthetem_season_shop_buy_613_tag13(
    player_idx: u8,
    err_code: u8,
    new_season_point: u32,
    item_uid: u32,
    sys_item_id: u32,
    count: u32,
    period_days: u32,
    name: &[u8],
    desc: &[u8],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(34 + name.len() + desc.len());
    inner.push(player_idx);
    inner.push(err_code);
    inner.extend_from_slice(&new_season_point.to_le_bytes());
    inner.extend_from_slice(&item_uid.to_le_bytes());
    inner.extend_from_slice(&sys_item_id.to_le_bytes());
    inner.extend_from_slice(&count.to_le_bytes());
    inner.extend_from_slice(&period_days.to_le_bytes());
    push_str32(&mut inner, name)?;
    push_str32(&mut inner, desc)?;
    TlShopFrame { tag: 13, inner }.encode()
}
