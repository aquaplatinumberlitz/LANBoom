//! F6-09 Battle Pass (`CAPass` / `CCAPassMgr` / `CCAPassMain`) real SQLite-backed F2P engine.
//!
//! Verified against `CA.exe` `KR 00967` (`docs/f6/re-capass.md`):
//! - `C->S 668 tag 0` (`Open`) -> `S->C 661 tag 1, 2, 3, 4, 5, 6, 7, 0`
//! - `C->S 668 tag 1` (`Close`) -> no-op
//! - `C->S 668 tag 2` (`StoreBuy`) -> atomic SQLite currency deduction + reward/Plus unlock -> `S->C 661 tag 8` (+ `tag 7` + `S->C 135`)
//! - `C->S 668 tag 3` (`ClaimPointTier`) -> atomic SQLite point/Plus/history check + reward grant -> `S->C 661 tag 9`
//!
//! 100% Free-to-Play LANBoom policy: points are earned from real matches (`+100` play / `+150` win)
//! and Daily Missions (`+50`), and Boom Pass Plus unlocks with free Lucci (`3_000 Vàng`).

#![deny(unsafe_code)]

use crate::{
    accounts::{Error as AccountError, ItemGrant, Store},
    f5_choco_router::C4Delivery,
};
use kr_wire::kr00967::{
    f6_events::{
        CaPassClientAction, CaPassPointTierEntry, CaPassStoreItemEntry, CaPassStoreMenuEntry,
        decode_capass_request_668, encode_capass_open_661_tag0,
        encode_capass_point_claim_result_661_tag9, encode_capass_point_history_661_tag6,
        encode_capass_point_store_661_tag4, encode_capass_season_661_tag1,
        encode_capass_store_buy_result_661_tag8, encode_capass_store_items_661_tag3,
        encode_capass_store_menu_661_tag2, encode_capass_store_restrictions_661_tag5,
        encode_capass_user_state_661_tag7, encode_ctimestamp_16,
    },
    lucci135, wire_lucci_u32,
};
use std::io;

pub const CAPASS_SEASON_ID: u32 = 1;
pub const CAPASS_MAX_TIER: u32 = 10;

/// LANBoom F6-09 synthetic items registered in `S->C 51` (`account_serving.rs`):
/// - `700_200`: `item_type = 100` -> `sub_94A820` treats as Lucci (`Vàng`) balance!
/// - `700_201`: `item_type = 1` (`Item/CApassCoin`) -> stackable `Xu Boom Pass` earned in Pass tiers.
/// - `700_202`: `item_type = 1` (`Item/CAPassPlus`) -> display icon for Boom Pass Plus unlock in Coin Shop.
pub const CAPASS_LUCCI_CURRENCY_SYS_ID: u32 = 700_200;
pub const CAPASS_COIN_SYS_ID: u32 = 700_201;
pub const CAPASS_PLUS_UNLOCK_SYS_ID: u32 = 700_202;

#[derive(Clone, Copy, Debug)]
pub struct CaPassTierSpec {
    pub point_item_sn: u32,
    pub req_points: u32,
    pub is_plus: bool,
    pub reward_sys_item_id: u32,
    pub reward_qty: u32,
    pub permanent: bool,
    pub desc_vi: &'static str,
    pub desc_en: &'static str,
}

pub const CAPASS_TIERS: &[CaPassTierSpec] = &[
    // Basic Track (top row, `track = "Basic"`, sn = 1..=10)
    CaPassTierSpec {
        point_item_sn: 1,
        req_points: 100,
        is_plus: false,
        reward_sys_item_id: CAPASS_COIN_SYS_ID,
        reward_qty: 50,
        permanent: false,
        desc_vi: "Xu Boom Pass x50",
        desc_en: "Boom Pass Coin x50",
    },
    CaPassTierSpec {
        point_item_sn: 2,
        req_points: 200,
        is_plus: false,
        reward_sys_item_id: 50_001,
        reward_qty: 15,
        permanent: false,
        desc_vi: "Kim x15",
        desc_en: "Needle x15",
    },
    CaPassTierSpec {
        point_item_sn: 3,
        req_points: 300,
        is_plus: false,
        reward_sys_item_id: crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID,
        reward_qty: 3,
        permanent: false,
        desc_vi: "Búa đập trứng x3",
        desc_en: "Egg Hammer x3",
    },
    CaPassTierSpec {
        point_item_sn: 4,
        req_points: 400,
        is_plus: false,
        reward_sys_item_id: CAPASS_COIN_SYS_ID,
        reward_qty: 80,
        permanent: false,
        desc_vi: "Xu Boom Pass x80",
        desc_en: "Boom Pass Coin x80",
    },
    CaPassTierSpec {
        point_item_sn: 5,
        req_points: 500,
        is_plus: false,
        reward_sys_item_id: crate::f6_gachapon::BINGBING_GLORY_SYS_ID,
        reward_qty: 3,
        permanent: false,
        desc_vi: "Vé BingBing x3",
        desc_en: "BingBing Ticket x3",
    },
    CaPassTierSpec {
        point_item_sn: 6,
        req_points: 600,
        is_plus: false,
        reward_sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
        reward_qty: 5,
        permanent: false,
        desc_vi: "CD Boom x5",
        desc_en: "Boom CD x5",
    },
    CaPassTierSpec {
        point_item_sn: 7,
        req_points: 700,
        is_plus: false,
        reward_sys_item_id: CAPASS_COIN_SYS_ID,
        reward_qty: 100,
        permanent: false,
        desc_vi: "Xu Boom Pass x100",
        desc_en: "Boom Pass Coin x100",
    },
    CaPassTierSpec {
        point_item_sn: 8,
        req_points: 800,
        is_plus: false,
        reward_sys_item_id: crate::f6_gachapon::BIGLUCKBOX_GENERAL_SYS_ID,
        reward_qty: 3,
        permanent: false,
        desc_vi: "Hộp quà may mắn x3",
        desc_en: "Lucky Gift Box x3",
    },
    CaPassTierSpec {
        point_item_sn: 9,
        req_points: 900,
        is_plus: false,
        reward_sys_item_id: crate::f6_gachapon::TIMESTOP_SYS_ID,
        reward_qty: 1,
        permanent: false,
        desc_vi: "Ngưng thời gian x1",
        desc_en: "Time Stop x1",
    },
    CaPassTierSpec {
        point_item_sn: 10,
        req_points: 1000,
        is_plus: false,
        reward_sys_item_id: crate::f6_gachapon::SELECTION_BOX_GENERAL_SYS_ID,
        reward_qty: 1,
        permanent: false,
        desc_vi: "Hộp chọn quà LANBoom x1",
        desc_en: "LANBoom Selection Box x1",
    },
    // Plus Track (bottom row, `track = "Plus"`, sn = 101..=110)
    CaPassTierSpec {
        point_item_sn: 101,
        req_points: 100,
        is_plus: true,
        reward_sys_item_id: CAPASS_COIN_SYS_ID,
        reward_qty: 100,
        permanent: false,
        desc_vi: "Xu Boom Pass x100",
        desc_en: "Boom Pass Coin x100",
    },
    CaPassTierSpec {
        point_item_sn: 102,
        req_points: 200,
        is_plus: true,
        reward_sys_item_id: 50_002,
        reward_qty: 20,
        permanent: false,
        desc_vi: "Khiên x20",
        desc_en: "Shield x20",
    },
    CaPassTierSpec {
        point_item_sn: 103,
        req_points: 300,
        is_plus: true,
        reward_sys_item_id: crate::f6_gachapon::MMARBLE_HAMMER_SYS_ID,
        reward_qty: 5,
        permanent: false,
        desc_vi: "Đập ma thuật x5",
        desc_en: "Magic Marble Hammer x5",
    },
    CaPassTierSpec {
        point_item_sn: 104,
        req_points: 400,
        is_plus: true,
        reward_sys_item_id: crate::f6_gachapon::MARBLE_KEY_STD_SYS_ID,
        reward_qty: 5,
        permanent: false,
        desc_vi: "Chìa khóa báu thú x5",
        desc_en: "Marble Jar Key x5",
    },
    CaPassTierSpec {
        point_item_sn: 105,
        req_points: 500,
        is_plus: true,
        reward_sys_item_id: CAPASS_COIN_SYS_ID,
        reward_qty: 150,
        permanent: false,
        desc_vi: "Xu Boom Pass x150",
        desc_en: "Boom Pass Coin x150",
    },
    CaPassTierSpec {
        point_item_sn: 106,
        req_points: 600,
        is_plus: true,
        reward_sys_item_id: crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID,
        reward_qty: 5,
        permanent: false,
        desc_vi: "Búa đập trứng x5",
        desc_en: "Egg Hammer x5",
    },
    CaPassTierSpec {
        point_item_sn: 107,
        req_points: 700,
        is_plus: true,
        reward_sys_item_id: crate::f6_gachapon::BINGBING_GLORY_SYS_ID,
        reward_qty: 5,
        permanent: false,
        desc_vi: "Vé BingBing x5",
        desc_en: "BingBing Ticket x5",
    },
    CaPassTierSpec {
        point_item_sn: 108,
        req_points: 800,
        is_plus: true,
        reward_sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
        reward_qty: 10,
        permanent: false,
        desc_vi: "CD Boom x10",
        desc_en: "Boom CD x10",
    },
    CaPassTierSpec {
        point_item_sn: 109,
        req_points: 900,
        is_plus: true,
        reward_sys_item_id: crate::f6_gachapon::TIMESTOP_SYS_ID,
        reward_qty: 2,
        permanent: false,
        desc_vi: "Ngưng thời gian x2",
        desc_en: "Time Stop x2",
    },
    CaPassTierSpec {
        point_item_sn: 110,
        req_points: 1000,
        is_plus: true,
        reward_sys_item_id: crate::f6_gachapon::SELECTION_BOX_BOMB_SYS_ID,
        reward_qty: 1,
        permanent: false,
        desc_vi: "Hộp chọn bom nước x1",
        desc_en: "Water Bomb Selection Box x1",
    },
];

#[derive(Clone, Copy, Debug)]
pub struct CaPassShopItemSpec {
    pub shop_uid: u32,
    pub reward_sys_item_id: u32,
    pub reward_qty: u32,
    pub limit_type: u32,
    pub limit_count: u32,
    pub use_lucci: bool,
    pub price: u32,
    pub req_points: u32,
    pub unlock_plus_pass: bool,
    pub desc_vi: &'static str,
    pub desc_en: &'static str,
}

pub const CAPASS_SHOP_ITEMS: &[CaPassShopItemSpec] = &[
    CaPassShopItemSpec {
        shop_uid: 1001,
        reward_sys_item_id: CAPASS_PLUS_UNLOCK_SYS_ID,
        reward_qty: 1,
        limit_type: 3, // season
        limit_count: 1,
        use_lucci: true,
        price: 3_000,
        req_points: 0,
        unlock_plus_pass: true,
        desc_vi: "Mở khóa Boom Pass Plus",
        desc_en: "Unlock Boom Pass Plus",
    },
    CaPassShopItemSpec {
        shop_uid: 1002,
        reward_sys_item_id: crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID,
        reward_qty: 5,
        limit_type: 3,
        limit_count: 10,
        use_lucci: false,
        price: 50,
        req_points: 0,
        unlock_plus_pass: false,
        desc_vi: "Búa đập trứng x5",
        desc_en: "Egg Hammer x5",
    },
    CaPassShopItemSpec {
        shop_uid: 1003,
        reward_sys_item_id: crate::f6_gachapon::BINGBING_GLORY_SYS_ID,
        reward_qty: 5,
        limit_type: 3,
        limit_count: 10,
        use_lucci: false,
        price: 50,
        req_points: 0,
        unlock_plus_pass: false,
        desc_vi: "Vé BingBing x5",
        desc_en: "BingBing Ticket x5",
    },
    CaPassShopItemSpec {
        shop_uid: 1004,
        reward_sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
        reward_qty: 5,
        limit_type: 3,
        limit_count: 10,
        use_lucci: false,
        price: 50,
        req_points: 0,
        unlock_plus_pass: false,
        desc_vi: "CD Boom x5",
        desc_en: "Boom CD x5",
    },
    CaPassShopItemSpec {
        shop_uid: 1005,
        reward_sys_item_id: crate::f6_gachapon::MMARBLE_HAMMER_SYS_ID,
        reward_qty: 5,
        limit_type: 3,
        limit_count: 10,
        use_lucci: false,
        price: 50,
        req_points: 0,
        unlock_plus_pass: false,
        desc_vi: "Đập ma thuật x5",
        desc_en: "Magic Marble Hammer x5",
    },
    CaPassShopItemSpec {
        shop_uid: 1006,
        reward_sys_item_id: crate::f6_gachapon::MARBLE_KEY_STD_SYS_ID,
        reward_qty: 5,
        limit_type: 3,
        limit_count: 10,
        use_lucci: false,
        price: 50,
        req_points: 0,
        unlock_plus_pass: false,
        desc_vi: "Chìa khóa báu thú x5",
        desc_en: "Marble Jar Key x5",
    },
    CaPassShopItemSpec {
        shop_uid: 1007,
        reward_sys_item_id: crate::f6_gachapon::TIMESTOP_SYS_ID,
        reward_qty: 1,
        limit_type: 3,
        limit_count: 5,
        use_lucci: false,
        price: 80,
        req_points: 0,
        unlock_plus_pass: false,
        desc_vi: "Ngưng thời gian x1",
        desc_en: "Time Stop x1",
    },
    CaPassShopItemSpec {
        shop_uid: 1008,
        reward_sys_item_id: crate::f6_gachapon::SELECTION_BOX_GENERAL_SYS_ID,
        reward_qty: 1,
        limit_type: 3,
        limit_count: 3,
        use_lucci: false,
        price: 100,
        req_points: 0,
        unlock_plus_pass: false,
        desc_vi: "Hộp chọn quà LANBoom x1",
        desc_en: "LANBoom Selection Box x1",
    },
];

fn encode_label(vi: &str, en: &str, english: bool) -> Vec<u8> {
    if english {
        en.as_bytes().to_vec()
    } else {
        kr_wire::kr00967::text949x::encode(vi).unwrap_or_else(|_| en.as_bytes().to_vec())
    }
}

fn ctimestamp_from_unix(ts: i64) -> [u8; 16] {
    let clamped = ts.max(0);
    let days = clamped.div_euclid(86_400);
    let sod = clamped.rem_euclid(86_400);
    let hour = (sod / 3_600) as u16;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u16;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u16;
    if m <= 2 {
        y += 1;
    }
    let year = u16::try_from(y.clamp(2000, 2099)).unwrap_or(2027);
    encode_ctimestamp_16(year, m, d, hour)
}

#[derive(Default)]
pub struct F6CaPassEngine {
    english: bool,
}

impl F6CaPassEngine {
    pub fn with_english(english: bool) -> Self {
        Self { english }
    }

    pub fn dispatch(
        &mut self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let action = decode_capass_request_668(body)?;
        let start_ts = encode_ctimestamp_16(2026, 1, 1, 0);
        let end_ts = encode_ctimestamp_16(2027, 12, 31, 23);
        let menu_name = b"LANBoom".to_vec();

        match action {
            CaPassClientAction::Open { player_idx } => {
                let p_idx = player_idx.min(1);
                let snap = store
                    .f6_capass_load_or_init(player_id, CAPASS_SEASON_ID, now_utc)
                    .map_err(|_| io::Error::other("capass load failed"))?;
                let menus = vec![CaPassStoreMenuEntry {
                    menu_id: 1,
                    menu_name: menu_name.clone(),
                    sort_order: 1,
                    start_ts,
                    end_ts,
                }];
                let store_items: Vec<CaPassStoreItemEntry> = CAPASS_SHOP_ITEMS
                    .iter()
                    .map(|it| {
                        let desc = encode_label(it.desc_vi, it.desc_en, self.english);
                        CaPassStoreItemEntry {
                            shop_uid: it.shop_uid,
                            menu_name: menu_name.clone(),
                            reward_sys_item_id: it.reward_sys_item_id,
                            reward_qty: it.reward_qty,
                            reward_period_days: 0,
                            limit_type: it.limit_type,
                            limit_count: it.limit_count,
                            coin_sys_item_id: if it.use_lucci {
                                CAPASS_LUCCI_CURRENCY_SYS_ID
                            } else {
                                CAPASS_COIN_SYS_ID
                            },
                            coin_price: it.price,
                            req_pass_points: it.req_points,
                            desc1: desc.clone(),
                            desc2: desc,
                        }
                    })
                    .collect();
                let tiers: Vec<CaPassPointTierEntry> = CAPASS_TIERS
                    .iter()
                    .map(|t| CaPassPointTierEntry {
                        point_item_sn: t.point_item_sn,
                        req_points: t.req_points,
                        track: if t.is_plus {
                            b"plus".to_vec()
                        } else {
                            b"basic".to_vec()
                        },
                        reward_sys_item_id: t.reward_sys_item_id,
                        reward_qty: t.reward_qty,
                        reward_period_days: 0,
                        desc: encode_label(t.desc_vi, t.desc_en, self.english),
                    })
                    .collect();
                let restrictions: Vec<(u32, u32, [u8; 16])> = snap
                    .shop_counts
                    .iter()
                    .map(|&(uid, cnt, at)| (uid, cnt, ctimestamp_from_unix(at)))
                    .collect();
                let history: Vec<(&[u8], u32, [u8; 16])> = snap
                    .claimed_sns
                    .iter()
                    .map(|&(sn, at)| {
                        let track: &[u8] = if sn >= 100 { b"plus" } else { b"basic" };
                        (track, sn, ctimestamp_from_unix(at))
                    })
                    .collect();
                Ok(vec![
                    C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_season_661_tag1(
                            CAPASS_SEASON_ID,
                            CAPASS_MAX_TIER,
                            start_ts,
                            end_ts,
                        )?,
                    ),
                    C4Delivery::packet(player_id, 661, encode_capass_store_menu_661_tag2(&menus)?),
                    C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_store_items_661_tag3(&store_items)?,
                    ),
                    C4Delivery::packet(player_id, 661, encode_capass_point_store_661_tag4(&tiers)?),
                    C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_store_restrictions_661_tag5(p_idx, &restrictions)?,
                    ),
                    C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_point_history_661_tag6(p_idx, &history)?,
                    ),
                    C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_user_state_661_tag7(snap.pass_points, snap.has_plus)?,
                    ),
                    C4Delivery::packet(player_id, 661, encode_capass_open_661_tag0(p_idx, 0)?),
                ])
            }
            CaPassClientAction::Close { .. } => Ok(Vec::new()),
            CaPassClientAction::ClaimPointTier {
                player_idx,
                point_item_sn,
            } => {
                let p_idx = player_idx.min(1);
                let Some(spec) = CAPASS_TIERS
                    .iter()
                    .find(|t| t.point_item_sn == point_item_sn)
                else {
                    return Ok(vec![C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_point_claim_result_661_tag9(
                            p_idx,
                            1,
                            0,
                            0,
                            0,
                            point_item_sn,
                            b"",
                        )?,
                    )]);
                };
                let reward_sku = format!("kr-sysitem-{}", spec.reward_sys_item_id);
                let grant = if spec.permanent {
                    ItemGrant::Permanent
                } else {
                    ItemGrant::Stackable { max_stack: 9999 }
                };
                let key =
                    format!("f6-capass-claim-{player_id}-s{CAPASS_SEASON_ID}-sn{point_item_sn}");
                let desc = encode_label(spec.desc_vi, spec.desc_en, self.english);
                match store.f6_capass_claim_tier_atomic(
                    player_id,
                    CAPASS_SEASON_ID,
                    point_item_sn,
                    spec.req_points,
                    spec.is_plus,
                    &reward_sku,
                    grant,
                    spec.reward_qty,
                    &key,
                    now_utc,
                ) {
                    Ok(_) => Ok(vec![C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_point_claim_result_661_tag9(
                            p_idx,
                            0,
                            spec.reward_sys_item_id,
                            spec.reward_qty,
                            0,
                            point_item_sn,
                            &desc,
                        )?,
                    )]),
                    Err(AccountError::Conflict) => Ok(vec![C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_point_claim_result_661_tag9(
                            p_idx,
                            2,
                            0,
                            0,
                            0,
                            point_item_sn,
                            b"",
                        )?,
                    )]),
                    Err(AccountError::InsufficientFunds) => Ok(vec![C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_point_claim_result_661_tag9(
                            p_idx,
                            3,
                            0,
                            0,
                            0,
                            point_item_sn,
                            b"",
                        )?,
                    )]),
                    Err(_) => Ok(vec![C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_point_claim_result_661_tag9(
                            p_idx,
                            1,
                            0,
                            0,
                            0,
                            point_item_sn,
                            b"",
                        )?,
                    )]),
                }
            }
            CaPassClientAction::StoreBuy {
                player_idx,
                shop_uid,
            } => {
                let p_idx = player_idx.min(1);
                let now_ts = ctimestamp_from_unix(now_utc);
                let Some(spec) = CAPASS_SHOP_ITEMS.iter().find(|s| s.shop_uid == shop_uid) else {
                    return Ok(vec![C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_store_buy_result_661_tag8(
                            p_idx, 1, 0, 0, 0, b"", 0, 0, shop_uid, now_ts,
                        )?,
                    )]);
                };
                let coin_skus: Vec<String> = if spec.use_lucci {
                    Vec::new()
                } else {
                    vec![
                        format!("kr-sysitem-{CAPASS_COIN_SYS_ID}"),
                        format!("kr-item-{CAPASS_COIN_SYS_ID}"),
                    ]
                };
                let reward_sku = if spec.unlock_plus_pass {
                    None
                } else {
                    Some(format!("kr-sysitem-{}", spec.reward_sys_item_id))
                };
                let key =
                    format!("f6-capass-buy-{player_id}-s{CAPASS_SEASON_ID}-u{shop_uid}-{now_utc}");
                let desc = encode_label(spec.desc_vi, spec.desc_en, self.english);
                let coin_sys_id = if spec.use_lucci {
                    CAPASS_LUCCI_CURRENCY_SYS_ID
                } else {
                    CAPASS_COIN_SYS_ID
                };
                match store.f6_capass_shop_buy_atomic(
                    player_id,
                    CAPASS_SEASON_ID,
                    shop_uid,
                    spec.req_points,
                    spec.limit_count,
                    &coin_skus,
                    spec.price,
                    reward_sku.as_deref(),
                    ItemGrant::Stackable { max_stack: 9999 },
                    spec.reward_qty,
                    spec.unlock_plus_pass,
                    &key,
                    now_utc,
                ) {
                    Ok(receipt) => {
                        let mut out = Vec::new();
                        if let Some(new_lucci) = receipt.new_lucci {
                            out.push(C4Delivery::packet(
                                player_id,
                                135,
                                lucci135(p_idx, wire_lucci_u32(new_lucci)?)?,
                            ));
                        }
                        if spec.unlock_plus_pass {
                            out.push(C4Delivery::packet(
                                player_id,
                                661,
                                encode_capass_user_state_661_tag7(
                                    receipt.snapshot.pass_points,
                                    receipt.snapshot.has_plus,
                                )?,
                            ));
                        }
                        out.push(C4Delivery::packet(
                            player_id,
                            661,
                            encode_capass_store_buy_result_661_tag8(
                                p_idx,
                                0,
                                spec.reward_sys_item_id,
                                spec.reward_qty,
                                0,
                                &desc,
                                if spec.use_lucci { 0 } else { coin_sys_id },
                                if spec.use_lucci { 0 } else { spec.price },
                                shop_uid,
                                now_ts,
                            )?,
                        ));
                        Ok(out)
                    }
                    Err(AccountError::Conflict) => Ok(vec![C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_store_buy_result_661_tag8(
                            p_idx, 2, 0, 0, 0, b"", 0, 0, shop_uid, now_ts,
                        )?,
                    )]),
                    Err(AccountError::InsufficientFunds | AccountError::InsufficientQuantity) => {
                        Ok(vec![C4Delivery::packet(
                            player_id,
                            661,
                            encode_capass_store_buy_result_661_tag8(
                                p_idx, 3, 0, 0, 0, b"", 0, 0, shop_uid, now_ts,
                            )?,
                        )])
                    }
                    Err(_) => Ok(vec![C4Delivery::packet(
                        player_id,
                        661,
                        encode_capass_store_buy_result_661_tag8(
                            p_idx, 1, 0, 0, 0, b"", 0, 0, shop_uid, now_ts,
                        )?,
                    )]),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::Admin;
    use kr_wire::kr00967::{
        custom_map::{decode_smart_stream_18, encode_smart_stream_18_raw},
        f6_events::{SeasonalBuffer, SeasonalBufferRoute},
    };

    const TEST_ADMIN: Admin<'static> = Admin {
        actor: "f6-capass-test",
        reason: "unit test",
    };

    fn encode_668(tag: u32, inner: &[u8]) -> Vec<u8> {
        SeasonalBuffer {
            tag,
            payload: encode_smart_stream_18_raw(inner).unwrap(),
        }
        .encode(SeasonalBufferRoute::CAPassRequest)
        .unwrap()
    }

    #[test]
    fn f6_09_capass_points_claim_shop_plus_and_persist_after_reopen() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let dir = std::env::temp_dir().join(format!("f6-capass-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let db = dir.join("svc.db");
        let now = 1_700_000_000;

        let pid = {
            let mut store = Store::open(&db).expect("open");
            let acc = store
                .create_account(
                    &TEST_ADMIN,
                    "passer",
                    "PassQA",
                    b"StrongPass123!",
                    Some(now),
                )
                .expect("create");
            let pid = acc.player_id;
            store
                .admin_grant_lucci(&TEST_ADMIN, pid, 5_000, "seed-lucci", Some(now))
                .unwrap();

            let mut eng = F6CaPassEngine::with_english(false);

            // 1. Open -> returns 8 packets (`tags 1,2,3,4,5,6,7,0`)
            let open_out = eng
                .dispatch(&mut store, pid, &encode_668(0, &[0]), now + 1)
                .unwrap();
            let tags: Vec<u32> = open_out
                .iter()
                .map(|d| {
                    assert_eq!(d.opcode, 661);
                    SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &d.body)
                        .unwrap()
                        .tag
                })
                .collect();
            assert_eq!(tags, vec![1, 2, 3, 4, 5, 6, 7, 0]);

            // 2. Claim Tier 1 with 0 points MUST fail (`err_code = 3`)!
            let mut claim1_inner = vec![0u8];
            claim1_inner.extend_from_slice(&1u32.to_le_bytes());
            let fail_claim = eng
                .dispatch(&mut store, pid, &encode_668(3, &claim1_inner), now + 2)
                .unwrap();
            let b9 = SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &fail_claim[0].body)
                .unwrap();
            assert_eq!(b9.tag, 9);
            assert_eq!(decode_smart_stream_18(&b9.payload, 256).unwrap()[1], 3);

            // 3. Award +250 Pass points (simulating matches/missions), then claim Tier 1 (100P -> 50 Pass Coins)!
            store
                .f6_capass_add_points(pid, CAPASS_SEASON_ID, 250, now + 3)
                .unwrap();
            let ok_claim = eng
                .dispatch(&mut store, pid, &encode_668(3, &claim1_inner), now + 4)
                .unwrap();
            let b9_ok = SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &ok_claim[0].body)
                .unwrap();
            assert_eq!(b9_ok.tag, 9);
            assert_eq!(decode_smart_stream_18(&b9_ok.payload, 256).unwrap()[1], 0);

            // 4. Duplicate claim of Tier 1 MUST fail (`err_code = 2`)!
            let dup_claim = eng
                .dispatch(&mut store, pid, &encode_668(3, &claim1_inner), now + 5)
                .unwrap();
            let b9_dup =
                SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &dup_claim[0].body)
                    .unwrap();
            assert_eq!(decode_smart_stream_18(&b9_dup.payload, 256).unwrap()[1], 2);

            // 5. Claim Plus Tier 101 BEFORE unlocking Plus MUST fail (`err_code = 3`)!
            let mut claim101_inner = vec![0u8];
            claim101_inner.extend_from_slice(&101u32.to_le_bytes());
            let plus_fail = eng
                .dispatch(&mut store, pid, &encode_668(3, &claim101_inner), now + 6)
                .unwrap();
            let b9_pf =
                SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &plus_fail[0].body)
                    .unwrap();
            assert_eq!(decode_smart_stream_18(&b9_pf.payload, 256).unwrap()[1], 3);

            // 6. Buy Boom Pass Plus (`shop_uid = 1001`, 3000 Lucci) -> unlocks Plus + deducts Lucci!
            let mut buy_plus = vec![0u8];
            buy_plus.extend_from_slice(&1001u32.to_le_bytes());
            let buy_out = eng
                .dispatch(&mut store, pid, &encode_668(2, &buy_plus), now + 7)
                .unwrap();
            assert!(buy_out.iter().any(|d| d.opcode == 135));
            let b8_ok = buy_out
                .iter()
                .filter(|d| d.opcode == 661)
                .map(|d| SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &d.body).unwrap())
                .find(|b| b.tag == 8)
                .unwrap();
            assert_eq!(decode_smart_stream_18(&b8_ok.payload, 256).unwrap()[1], 0);

            // 7. Now claim Plus Tier 101 (100P -> +100 Pass Coins) succeeds!
            let plus_ok = eng
                .dispatch(&mut store, pid, &encode_668(3, &claim101_inner), now + 8)
                .unwrap();
            let b9_pok =
                SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &plus_ok[0].body).unwrap();
            assert_eq!(decode_smart_stream_18(&b9_pok.payload, 256).unwrap()[1], 0);

            // 8. Spend 50 Pass Coins (`shop_uid = 1002` -> Egg Hammer x5)!
            let mut buy_hammer = vec![0u8];
            buy_hammer.extend_from_slice(&1002u32.to_le_bytes());
            let buy_h = eng
                .dispatch(&mut store, pid, &encode_668(2, &buy_hammer), now + 9)
                .unwrap();
            let b8_h =
                SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &buy_h[0].body).unwrap();
            assert_eq!(b8_h.tag, 8);
            assert_eq!(decode_smart_stream_18(&b8_h.payload, 256).unwrap()[1], 0);
            pid
        };

        // Reopen SQLite from scratch and verify 100% persistence!
        let reopened = Store::open(&db).expect("reopen");
        let snap = reopened
            .f6_capass_load_or_init(pid, CAPASS_SEASON_ID, now + 100)
            .unwrap();
        assert_eq!(snap.pass_points, 250);
        assert!(snap.has_plus);
        assert_eq!(
            snap.claimed_sns
                .iter()
                .map(|&(sn, _)| sn)
                .collect::<Vec<_>>(),
            vec![1, 101]
        );
        let inv = reopened.list_inventory(pid, now + 100).unwrap();
        assert_eq!(
            inv.iter()
                .find(|i| i.sku_id == format!("kr-sysitem-{CAPASS_COIN_SYS_ID}"))
                .unwrap()
                .quantity,
            100 // 50 (tier 1) + 100 (tier 101) - 50 (shop 1002)
        );
        assert_eq!(
            inv.iter()
                .find(|i| {
                    i.sku_id == format!("kr-sysitem-{}", crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID)
                })
                .unwrap()
                .quantity,
            5
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
