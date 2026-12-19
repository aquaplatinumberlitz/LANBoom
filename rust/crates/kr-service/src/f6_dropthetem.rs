//! F6-05: Drop The Tem (`Săn Đồ Hiếm` — `CDTTDlg` & `CDTTSeasonShopDlg`) engine.
//!
//! Wires `C->S 595` (`DropTheTemRequest595`) and `S->C 613` (`tag 0..=13`) onto atomic
//! SQLite persistence (`0015_f6_dropthetem.sql` -> `f6_dtt_state`, `f6_dtt_season_purchases`,
//! `player_inventory`) with 100% Free-to-Play economy (`CD Boom` `sys_item_id = 700_001`
//! purchasable with Lucci in TLShop and Giọt in Cửa Hàng Bong Bóng).

use std::io;

use kr_wire::kr00967::{
    f6_events::{
        DropTheTemRequest595, DttBoardWire, DttPointRewardWire, DttSeasonShopItemWire, DttSlotWire,
        DttSpinResult613, encode_ctimestamp_16, encode_dropthetem_boards_613,
        encode_dropthetem_claim_flags_613_tag4, encode_dropthetem_lock_result_613_tag9,
        encode_dropthetem_open_613_tag0_full, encode_dropthetem_point_reward_result_613_tag7,
        encode_dropthetem_point_rewards_613_tag3, encode_dropthetem_refresh_result_613_tag6,
        encode_dropthetem_season_shop_613_tag12, encode_dropthetem_season_shop_buy_613_tag13,
        encode_dropthetem_spin_result_613_tag5,
    },
    text949x,
};

use crate::accounts::{Error as AccountError, F6DttStateRow, ItemGrant, Store};
use crate::f5_choco_router::C4Delivery;

/// Canonical `CSysItemMgr` ID for `CD Boom` (`fxstock2.ini` `2000001..2000007` -> `sys_item_id = 700_001`).
pub const DTT_CD_SYS_ID: u32 = 700_001;

pub const DTT_SEASON_ID: u32 = 1;
pub const LOWER_SPIN_COST: u32 = 1;
pub const LOWER_REFRESH_COST: u32 = 1;
pub const LOWER_LOCK_EXTRA_PER_SLOT: u32 = 1;
pub const LOWER_POINT_GAIN: u32 = 10;

pub const HIGH_SPIN_COST: u32 = 3;
pub const HIGH_REFRESH_COST: u32 = 2;
pub const HIGH_LOCK_EXTRA_PER_SLOT: u32 = 2;
pub const HIGH_POINT_GAIN: u32 = 30;

pub const MAX_LOCKED_SLOTS_PER_BOARD: u32 = 3;

#[derive(Clone, Copy, Debug)]
pub struct DttPoolItem {
    pub sys_item_id: u32,
    pub qty: u32,
    pub period_days: u32,
    pub is_s_item: bool,
    pub name_vi: &'static str,
    pub name_en: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct DttMileageRewardSpec {
    pub reward_uid: u32,
    pub reward_kind: u8,
    pub required_point: u32,
    pub sys_item_id: u32,
    pub qty: u32,
    pub period_days: u32,
    pub name_vi: &'static str,
    pub name_en: &'static str,
    pub desc_vi: &'static str,
    pub desc_en: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct DttSeasonShopSpec {
    pub shop_uid: u32,
    pub sys_item_id: u32,
    pub qty: u32,
    pub period_days: u32,
    pub price_season_point: u32,
    pub is_special: bool,
    pub category: u8,
    pub name_vi: &'static str,
    pub name_en: &'static str,
    pub desc_vi: &'static str,
    pub desc_en: &'static str,
}

/// 12-item Lower Board pool (all verified `CSysItemMgr` IDs).
pub const LOWER_POOL: &[DttPoolItem] = &[
    DttPoolItem {
        sys_item_id: 150_443,
        qty: 3,
        period_days: 0,
        is_s_item: true,
        name_vi: "Búa đập trứng",
        name_en: "Egg Hammer",
    },
    DttPoolItem {
        sys_item_id: 150_457,
        qty: 3,
        period_days: 0,
        is_s_item: true,
        name_vi: "Vé BingBing",
        name_en: "BingBing Ticket",
    },
    DttPoolItem {
        sys_item_id: 1,
        qty: 15,
        period_days: 0,
        is_s_item: false,
        name_vi: "Kim",
        name_en: "Needle",
    },
    DttPoolItem {
        sys_item_id: 2,
        qty: 15,
        period_days: 0,
        is_s_item: false,
        name_vi: "Phi tiêu",
        name_en: "Dart",
    },
    DttPoolItem {
        sys_item_id: 10_031,
        qty: 10,
        period_days: 0,
        is_s_item: false,
        name_vi: "Khiên",
        name_en: "Shield",
    },
    DttPoolItem {
        sys_item_id: 10_008,
        qty: 5,
        period_days: 0,
        is_s_item: false,
        name_vi: "Loa",
        name_en: "Speaker",
    },
    DttPoolItem {
        sys_item_id: 151_350,
        qty: 50,
        period_days: 0,
        is_s_item: false,
        name_vi: "Mồi cám",
        name_en: "Orange Bait",
    },
    DttPoolItem {
        sys_item_id: 151_351,
        qty: 50,
        period_days: 0,
        is_s_item: false,
        name_vi: "Mồi tôm",
        name_en: "Shrimp Bait",
    },
    DttPoolItem {
        sys_item_id: 151_352,
        qty: 50,
        period_days: 0,
        is_s_item: false,
        name_vi: "Mồi giun",
        name_en: "Worm Bait",
    },
    DttPoolItem {
        sys_item_id: 610_001,
        qty: 10,
        period_days: 0,
        is_s_item: false,
        name_vi: "Thức ăn thú cưng",
        name_en: "Pet Feed",
    },
    DttPoolItem {
        sys_item_id: 151_887,
        qty: 3,
        period_days: 0,
        is_s_item: false,
        name_vi: "Vé phân giải",
        name_en: "Resolution Ticket",
    },
    DttPoolItem {
        sys_item_id: 151_248,
        qty: 2,
        period_days: 0,
        is_s_item: true,
        name_vi: "Đồng hồ cát",
        name_en: "Hourglass",
    },
];

/// 12-item High Board pool (premium F2P rewards).
pub const HIGH_POOL: &[DttPoolItem] = &[
    DttPoolItem {
        sys_item_id: 150_443,
        qty: 6,
        period_days: 0,
        is_s_item: true,
        name_vi: "Búa đập trứng",
        name_en: "Egg Hammer",
    },
    DttPoolItem {
        sys_item_id: 150_457,
        qty: 6,
        period_days: 0,
        is_s_item: true,
        name_vi: "Vé BingBing",
        name_en: "BingBing Ticket",
    },
    DttPoolItem {
        sys_item_id: 151_248,
        qty: 5,
        period_days: 0,
        is_s_item: true,
        name_vi: "Đồng hồ cát",
        name_en: "Hourglass",
    },
    DttPoolItem {
        sys_item_id: 151_705,
        qty: 1,
        period_days: 30,
        is_s_item: true,
        name_vi: "Cần câu chuyên nghiệp",
        name_en: "Pro Fishing Rod",
    },
    DttPoolItem {
        sys_item_id: 151_419,
        qty: 3,
        period_days: 0,
        is_s_item: false,
        name_vi: "Đá mở khóa thú cưng",
        name_en: "Limitless Unseal",
    },
    DttPoolItem {
        sys_item_id: 151_887,
        qty: 8,
        period_days: 0,
        is_s_item: false,
        name_vi: "Vé phân giải",
        name_en: "Resolution Ticket",
    },
    DttPoolItem {
        sys_item_id: 10_031,
        qty: 25,
        period_days: 0,
        is_s_item: false,
        name_vi: "Khiên",
        name_en: "Shield",
    },
    DttPoolItem {
        sys_item_id: 1,
        qty: 30,
        period_days: 0,
        is_s_item: false,
        name_vi: "Kim",
        name_en: "Needle",
    },
    DttPoolItem {
        sys_item_id: 10_008,
        qty: 15,
        period_days: 0,
        is_s_item: false,
        name_vi: "Loa",
        name_en: "Speaker",
    },
    DttPoolItem {
        sys_item_id: 610_001,
        qty: 25,
        period_days: 0,
        is_s_item: false,
        name_vi: "Thức ăn thú cưng",
        name_en: "Pet Feed",
    },
    DttPoolItem {
        sys_item_id: 151_352,
        qty: 120,
        period_days: 0,
        is_s_item: false,
        name_vi: "Mồi giun",
        name_en: "Worm Bait",
    },
    DttPoolItem {
        sys_item_id: 2,
        qty: 30,
        period_days: 0,
        is_s_item: false,
        name_vi: "Phi tiêu",
        name_en: "Dart",
    },
];

/// 4 fixed Mileage Point milestones (`10 / 30 / 60 / 100 P`).
pub const MILEAGE_REWARDS: [DttMileageRewardSpec; 4] = [
    DttMileageRewardSpec {
        reward_uid: 1001,
        reward_kind: 1,
        required_point: 10,
        sys_item_id: 1,
        qty: 15,
        period_days: 0,
        name_vi: "Kim (x15)",
        name_en: "Needle (x15)",
        desc_vi: "Thưởng mốc 10 điểm",
        desc_en: "10P Milestone",
    },
    DttMileageRewardSpec {
        reward_uid: 1002,
        reward_kind: 1,
        required_point: 30,
        sys_item_id: 150_443,
        qty: 3,
        period_days: 0,
        name_vi: "Búa đập trứng (x3)",
        name_en: "Egg Hammer (x3)",
        desc_vi: "Thưởng mốc 30 điểm",
        desc_en: "30P Milestone",
    },
    DttMileageRewardSpec {
        reward_uid: 1003,
        reward_kind: 1,
        required_point: 60,
        sys_item_id: 150_457,
        qty: 3,
        period_days: 0,
        name_vi: "Vé BingBing (x3)",
        name_en: "BingBing Ticket (x3)",
        desc_vi: "Thưởng mốc 60 điểm",
        desc_en: "60P Milestone",
    },
    DttMileageRewardSpec {
        reward_uid: 1004,
        reward_kind: 1,
        required_point: 100,
        sys_item_id: 151_248,
        qty: 5,
        period_days: 0,
        name_vi: "Đồng hồ cát (x5)",
        name_en: "Hourglass (x5)",
        desc_vi: "Thưởng mốc 100 điểm",
        desc_en: "100P Milestone",
    },
];

/// Curated Season Point Shop catalog (`CDTTSeasonShopDlg`, `S->C 613 tag 12/13`).
pub const SEASON_SHOP_ITEMS: &[DttSeasonShopSpec] = &[
    DttSeasonShopSpec {
        shop_uid: 2001,
        sys_item_id: 150_443,
        qty: 5,
        period_days: 0,
        price_season_point: 10,
        is_special: false,
        category: 0,
        name_vi: "Búa đập trứng (x5)",
        name_en: "Egg Hammer (x5)",
        desc_vi: "Đổi bằng điểm mùa",
        desc_en: "Season Point exchange",
    },
    DttSeasonShopSpec {
        shop_uid: 2002,
        sys_item_id: 150_457,
        qty: 5,
        period_days: 0,
        price_season_point: 20,
        is_special: false,
        category: 0,
        name_vi: "Vé BingBing (x5)",
        name_en: "BingBing Ticket (x5)",
        desc_vi: "Đổi bằng điểm mùa",
        desc_en: "Season Point exchange",
    },
    DttSeasonShopSpec {
        shop_uid: 2003,
        sys_item_id: 151_248,
        qty: 3,
        period_days: 0,
        price_season_point: 30,
        is_special: false,
        category: 0,
        name_vi: "Đồng hồ cát (x3)",
        name_en: "Hourglass (x3)",
        desc_vi: "Đổi bằng điểm mùa",
        desc_en: "Season Point exchange",
    },
    DttSeasonShopSpec {
        shop_uid: 2004,
        sys_item_id: 151_705,
        qty: 1,
        period_days: 30,
        price_season_point: 50,
        is_special: true,
        category: 1,
        name_vi: "Cần câu chuyên nghiệp",
        name_en: "Pro Fishing Rod",
        desc_vi: "50 SP",
        desc_en: "50 SP",
    },
    DttSeasonShopSpec {
        shop_uid: 2005,
        sys_item_id: 151_419,
        qty: 5,
        period_days: 0,
        price_season_point: 60,
        is_special: true,
        category: 1,
        name_vi: "Đá mở khóa thú cưng (x5)",
        name_en: "Limitless Unseal (x5)",
        desc_vi: "60 SP",
        desc_en: "60 SP",
    },
    DttSeasonShopSpec {
        shop_uid: 2006,
        sys_item_id: 151_887,
        qty: 10,
        period_days: 0,
        price_season_point: 80,
        is_special: true,
        category: 1,
        name_vi: "Vé phân giải (x10)",
        name_en: "Resolution Ticket (x10)",
        desc_vi: "80 SP",
        desc_en: "80 SP",
    },
];

#[derive(Default)]
pub struct F6DropTheTemEngine {
    english: bool,
}

impl F6DropTheTemEngine {
    pub fn new(english: bool) -> Self {
        Self { english }
    }

    fn encode_label(&self, vi: &str, en: &str) -> Vec<u8> {
        if self.english {
            en.as_bytes().to_vec()
        } else {
            text949x::encode(vi).unwrap_or_else(|_| vi.as_bytes().to_vec())
        }
    }

    fn cd_candidate_skus() -> Vec<String> {
        vec![
            format!("kr-sysitem-{DTT_CD_SYS_ID}"),
            "kr-item-2000001".to_owned(),
            "kr-item-2000002".to_owned(),
            "kr-item-2000007".to_owned(),
            "kr-item-1700058".to_owned(),
            format!("kr-item-{DTT_CD_SYS_ID}"),
        ]
    }

    fn pool_for(board_kind: u8) -> &'static [DttPoolItem] {
        if board_kind == 0 {
            LOWER_POOL
        } else {
            HIGH_POOL
        }
    }

    fn splitmix64(mut x: u64) -> u64 {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn default_board(board_kind: u8) -> [u8; 8] {
        if board_kind == 0 {
            [0, 1, 2, 3, 4, 5, 6, 7]
        } else {
            [0, 1, 2, 3, 4, 5, 6, 7]
        }
    }

    fn roll_board(current: [u8; 8], lock_mask: u8, board_kind: u8, seed: u64) -> [u8; 8] {
        let pool_len = Self::pool_for(board_kind).len();
        let mut next = current;
        let mut used = [false; 32];
        for (idx, &val) in current.iter().enumerate() {
            if (lock_mask & (1u8 << idx)) != 0 {
                used[(val as usize) % pool_len] = true;
            }
        }
        let mut state = seed;
        for (idx, slot) in next.iter_mut().enumerate() {
            if (lock_mask & (1u8 << idx)) != 0 {
                continue;
            }
            state = Self::splitmix64(state ^ ((idx as u64) << 8) ^ u64::from(board_kind));
            let start = (state as usize) % pool_len;
            let mut pick = start;
            for step in 0..pool_len {
                let cand = (start + step) % pool_len;
                if !used[cand] {
                    pick = cand;
                    break;
                }
            }
            used[pick] = true;
            *slot = pick as u8;
        }
        next
    }

    fn claimed_array(mask: u8) -> [u32; 4] {
        [
            u32::from((mask & 1) != 0),
            u32::from((mask & 2) != 0),
            u32::from((mask & 4) != 0),
            u32::from((mask & 8) != 0),
        ]
    }

    fn lock_extra_cd(board_kind: u8, lock_mask: u8) -> u32 {
        let locked = lock_mask.count_ones();
        let unit = if board_kind == 0 {
            LOWER_LOCK_EXTRA_PER_SLOT
        } else {
            HIGH_LOCK_EXTRA_PER_SLOT
        };
        locked.saturating_mul(unit)
    }

    fn build_board_wire(
        &self,
        board_kind: u8,
        slots_idx: [u8; 8],
        pcroom_refresh_left: u32,
        next_refresh_ts: [u8; 16],
    ) -> DttBoardWire {
        let pool = Self::pool_for(board_kind);
        let slots = std::array::from_fn(|i| {
            let p = &pool[(slots_idx[i] as usize) % pool.len()];
            DttSlotWire {
                slot_uid: 100 + u32::from(board_kind) * 50 + (i as u32),
                is_s_item: u8::from(p.is_s_item),
                sys_item_id: p.sys_item_id,
                count: p.qty,
                period_days: p.period_days,
                label: self.encode_label(p.name_vi, p.name_en),
            }
        });
        DttBoardWire {
            board_kind,
            pcroom_refresh_left,
            next_refresh_ts,
            slots,
        }
    }

    fn build_point_rewards_wire(&self) -> [DttPointRewardWire; 4] {
        std::array::from_fn(|i| {
            let r = &MILEAGE_REWARDS[i];
            DttPointRewardWire {
                reward_uid: r.reward_uid,
                reward_kind: r.reward_kind,
                required_point: r.required_point,
                sys_item_id: r.sys_item_id,
                count: r.qty,
                period_days: r.period_days,
                name: self.encode_label(r.name_vi, r.name_en),
                desc: self.encode_label(r.desc_vi, r.desc_en),
                extra: 0,
            }
        })
    }

    fn build_season_shop_wire(&self, state: &F6DttStateRow) -> Vec<DttSeasonShopItemWire> {
        SEASON_SHOP_ITEMS
            .iter()
            .enumerate()
            .map(|(idx, it)| {
                let owned = u8::from(state.purchased_shop_uids.contains(&it.shop_uid));
                DttSeasonShopItemWire {
                    shop_uid: it.shop_uid,
                    sys_item_id: it.sys_item_id,
                    count: it.qty,
                    period_days: it.period_days,
                    name: self.encode_label(it.name_vi, it.name_en),
                    desc: self.encode_label(it.desc_vi, it.desc_en),
                    price_season_point: it.price_season_point,
                    stock_limit: 1,
                    is_special: u8::from(it.is_special),
                    extra_desc: Vec::new(),
                    is_owned: owned,
                    category: it.category,
                    sort_order: (idx as u32) + 1,
                }
            })
            .collect()
    }

    fn next_refresh_timestamp(now_utc: i64) -> [u8; 16] {
        // Compute (now + 60 min) in UTC/KST-safe civil date components for SQL TIMESTAMP_STRUCT
        let target = now_utc.saturating_add(3600).max(0);
        let days = target / 86_400;
        let sod = (target % 86_400) as u32;
        let hour = (sod / 3600) as u16;
        let minute = ((sod % 3600) / 60) as u16;
        let second = (sod % 60) as u16;
        // Howard Hinnant civil_from_days
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u16;
        let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u16;
        let year = (if month <= 2 { y + 1 } else { y }) as u16;
        let mut out = [0u8; 16];
        out[0..2].copy_from_slice(&year.to_le_bytes());
        out[2..4].copy_from_slice(&month.to_le_bytes());
        out[4..6].copy_from_slice(&day.to_le_bytes());
        out[6..8].copy_from_slice(&hour.to_le_bytes());
        out[8..10].copy_from_slice(&minute.to_le_bytes());
        out[10..12].copy_from_slice(&second.to_le_bytes());
        out
    }

    pub fn dispatch(
        &mut self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let req = DropTheTemRequest595::decode(body)?;
        let expire_ts = encode_ctimestamp_16(2027, 12, 31, 23);
        let next_refresh_ts = Self::next_refresh_timestamp(now_utc);
        let state = store
            .f6_dtt_load_or_seed(
                player_id,
                Self::default_board(0),
                Self::default_board(1),
                now_utc,
            )
            .map_err(io::Error::other)?;

        match req {
            DropTheTemRequest595::Open { player_idx } => {
                // Reset transient slot locks on dialog open (matches DTT_SlotLock_HelpMsg03:
                // locks reset when dialog is closed/reopened!).
                let _ = store.f6_dtt_save_locks(player_id, 0, 0, now_utc);
                let tag0 = encode_dropthetem_open_613_tag0_full(
                    player_idx,
                    0,
                    state.season_id,
                    DTT_CD_SYS_ID,
                    expire_ts,
                    state.season_point,
                    [
                        [
                            LOWER_SPIN_COST,
                            LOWER_REFRESH_COST,
                            0,
                            LOWER_LOCK_EXTRA_PER_SLOT,
                        ],
                        [
                            HIGH_SPIN_COST,
                            HIGH_REFRESH_COST,
                            0,
                            HIGH_LOCK_EXTRA_PER_SLOT,
                        ],
                    ],
                )?;
                let boards = [
                    self.build_board_wire(
                        0,
                        state.lower_board,
                        state.pcroom_refresh_left,
                        next_refresh_ts,
                    ),
                    self.build_board_wire(
                        1,
                        state.high_board,
                        state.pcroom_refresh_left,
                        next_refresh_ts,
                    ),
                ];
                let tag2 = encode_dropthetem_boards_613(
                    player_idx,
                    0,
                    state.my_point,
                    Self::claimed_array(state.claimed_mask),
                    &boards,
                    Some(state.season_point),
                )?;
                let tag3 =
                    encode_dropthetem_point_rewards_613_tag3(&self.build_point_rewards_wire())?;
                // IMPORTANT: Send `tag 3` (mileage milestones) & `tag 2` (boards + points) BEFORE
                // `tag 0` because `tag 0` constructs `CDTTDlg` and immediately calls `OnInitDialog`
                // (`0x005C0E4B`) which reads the 4 milestone labels (`10P/30P/60P/100P`) from manager state!
                Ok(vec![
                    C4Delivery::packet(player_id, 613, tag3),
                    C4Delivery::packet(player_id, 613, tag2),
                    C4Delivery::packet(player_id, 613, tag0),
                ])
            }
            DropTheTemRequest595::Close { .. } => {
                // Clear slot locks when closing DTT (matches help text).
                let _ = store.f6_dtt_save_locks(player_id, 0, 0, now_utc);
                Ok(Vec::new())
            }
            DropTheTemRequest595::Ack { .. } => Ok(Vec::new()),
            DropTheTemRequest595::ToggleLock {
                player_idx,
                board_kind,
                slot_idx,
            } => {
                if board_kind > 1 || slot_idx >= 8 {
                    let pkt = encode_dropthetem_lock_result_613_tag9(
                        player_idx, false, board_kind, slot_idx, 0, 0,
                    )?;
                    return Ok(vec![C4Delivery::packet(player_id, 613, pkt)]);
                }
                let mut lower_mask = state.lower_lock_mask;
                let mut high_mask = state.high_lock_mask;
                let mask = if board_kind == 0 {
                    &mut lower_mask
                } else {
                    &mut high_mask
                };
                let bit = 1u8 << slot_idx;
                let (ok, is_locked) = if (*mask & bit) != 0 {
                    *mask &= !bit;
                    (true, 0u8)
                } else if mask.count_ones() >= MAX_LOCKED_SLOTS_PER_BOARD {
                    (false, 0u8)
                } else {
                    *mask |= bit;
                    (true, 1u8)
                };
                let updated_mask = *mask;
                if ok {
                    let _ = store.f6_dtt_save_locks(player_id, lower_mask, high_mask, now_utc);
                }
                let extra = Self::lock_extra_cd(board_kind, updated_mask);
                let pkt = encode_dropthetem_lock_result_613_tag9(
                    player_idx, ok, board_kind, slot_idx, is_locked, extra,
                )?;
                Ok(vec![C4Delivery::packet(player_id, 613, pkt)])
            }
            DropTheTemRequest595::Spin {
                player_idx,
                board_kind,
            } => {
                if board_kind > 1 {
                    return Ok(Vec::new());
                }
                let cur_board = if board_kind == 0 {
                    state.lower_board
                } else {
                    state.high_board
                };
                let cur_lock = if board_kind == 0 {
                    state.lower_lock_mask
                } else {
                    state.high_lock_mask
                };
                let base_cost = if board_kind == 0 {
                    LOWER_SPIN_COST
                } else {
                    HIGH_SPIN_COST
                };
                let lock_extra = Self::lock_extra_cd(board_kind, cur_lock);
                let total_cost = base_cost.saturating_add(lock_extra);
                let seed = Self::splitmix64(
                    (player_id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
                        ^ (now_utc as u64)
                        ^ (state.spin_seq.wrapping_add(1) << 16)
                        ^ u64::from(board_kind),
                );
                let win_slot_idx = (seed as usize) % 8;
                let pool = Self::pool_for(board_kind);
                let won = &pool[(cur_board[win_slot_idx] as usize) % pool.len()];
                let win_bit = 1u8 << win_slot_idx;
                let unlocked_on_win = (cur_lock & win_bit) != 0;
                let next_lock = cur_lock & !win_bit;
                let next_board = Self::roll_board(
                    cur_board,
                    next_lock,
                    board_kind,
                    Self::splitmix64(seed ^ 0xA5A5_5A5A),
                );
                let point_gain = if board_kind == 0 {
                    LOWER_POINT_GAIN
                } else {
                    HIGH_POINT_GAIN
                };
                let reward_sku = format!("kr-sysitem-{}", won.sys_item_id);
                let reward_grant = if won.period_days > 0 && won.qty <= 1 {
                    ItemGrant::Timed {
                        duration_seconds: u64::from(won.period_days) * 86_400,
                    }
                } else {
                    ItemGrant::Stackable { max_stack: 9999 }
                };
                let key = format!(
                    "f6-dtt-spin-{player_id}-{board_kind}-{}-{}",
                    state.spin_seq + 1,
                    now_utc
                );
                match store.f6_dtt_spin_atomic(
                    player_id,
                    &Self::cd_candidate_skus(),
                    total_cost,
                    board_kind,
                    next_board,
                    next_lock,
                    point_gain,
                    point_gain,
                    &reward_sku,
                    reward_grant,
                    won.qty,
                    &key,
                    now_utc,
                ) {
                    Ok(receipt) => {
                        let new_lock_extra = Self::lock_extra_cd(board_kind, next_lock);
                        let item_uid = 900_000 + ((receipt.state.spin_seq as u32) & 0xFFFF);
                        let tag5 = encode_dropthetem_spin_result_613_tag5(&DttSpinResult613 {
                            player_idx,
                            err_code: 0,
                            win_slot_idx: win_slot_idx as u32,
                            new_cd_count: receipt.new_cd_count,
                            unlocked_slot_on_win: unlocked_on_win,
                            item_uid,
                            is_s_item: u8::from(won.is_s_item),
                            sys_item_id: won.sys_item_id,
                            count: won.qty,
                            period_days: won.period_days,
                            name: self.encode_label(won.name_vi, won.name_en),
                            has_lock_update: unlocked_on_win,
                            new_lock_extra_cd: new_lock_extra,
                            board_kind,
                            unlocked_slot_idx: win_slot_idx as u8,
                        })?;
                        let updated_slots = if board_kind == 0 {
                            receipt.state.lower_board
                        } else {
                            receipt.state.high_board
                        };
                        let board_wire = self.build_board_wire(
                            board_kind,
                            updated_slots,
                            receipt.state.pcroom_refresh_left,
                            next_refresh_ts,
                        );
                        let tag1 = encode_dropthetem_boards_613(
                            player_idx,
                            0,
                            receipt.state.my_point,
                            Self::claimed_array(receipt.state.claimed_mask),
                            &[board_wire],
                            Some(receipt.state.season_point),
                        )?;
                        Ok(vec![
                            C4Delivery::packet(player_id, 613, tag5),
                            C4Delivery::packet(player_id, 613, tag1),
                        ])
                    }
                    Err(AccountError::InsufficientQuantity) => {
                        let tag5 = encode_dropthetem_spin_result_613_tag5(&DttSpinResult613 {
                            player_idx,
                            err_code: 1,
                            win_slot_idx: 0,
                            new_cd_count: 0,
                            unlocked_slot_on_win: false,
                            item_uid: 0,
                            is_s_item: 0,
                            sys_item_id: 0,
                            count: 0,
                            period_days: 0,
                            name: Vec::new(),
                            has_lock_update: false,
                            new_lock_extra_cd: 0,
                            board_kind,
                            unlocked_slot_idx: 0,
                        })?;
                        Ok(vec![C4Delivery::packet(player_id, 613, tag5)])
                    }
                    Err(err) => Err(io::Error::other(err)),
                }
            }
            DropTheTemRequest595::Refresh {
                player_idx,
                board_kind,
            }
            | DropTheTemRequest595::PcRoomRefresh {
                player_idx,
                board_kind,
            } => {
                if board_kind > 1 {
                    return Ok(Vec::new());
                }
                let use_pcroom = matches!(req, DropTheTemRequest595::PcRoomRefresh { .. });
                let cur_board = if board_kind == 0 {
                    state.lower_board
                } else {
                    state.high_board
                };
                let cur_lock = if board_kind == 0 {
                    state.lower_lock_mask
                } else {
                    state.high_lock_mask
                };
                let cost = if board_kind == 0 {
                    LOWER_REFRESH_COST
                } else {
                    HIGH_REFRESH_COST
                };
                let seed = Self::splitmix64(
                    (player_id as u64)
                        ^ (now_utc as u64)
                        ^ (state.spin_seq.wrapping_add(7) << 20)
                        ^ 0xD177_F605,
                );
                let next_board = Self::roll_board(cur_board, cur_lock, board_kind, seed);
                match store.f6_dtt_refresh_atomic(
                    player_id,
                    &Self::cd_candidate_skus(),
                    cost,
                    use_pcroom,
                    board_kind,
                    next_board,
                    now_utc,
                ) {
                    Ok(receipt) => {
                        let tag6 = encode_dropthetem_refresh_result_613_tag6(
                            player_idx,
                            0,
                            receipt.new_cd_count,
                        )?;
                        let updated_slots = if board_kind == 0 {
                            receipt.state.lower_board
                        } else {
                            receipt.state.high_board
                        };
                        let board_wire = self.build_board_wire(
                            board_kind,
                            updated_slots,
                            receipt.state.pcroom_refresh_left,
                            next_refresh_ts,
                        );
                        let tag1 = encode_dropthetem_boards_613(
                            player_idx,
                            0,
                            receipt.state.my_point,
                            Self::claimed_array(receipt.state.claimed_mask),
                            &[board_wire],
                            Some(receipt.state.season_point),
                        )?;
                        Ok(vec![
                            C4Delivery::packet(player_id, 613, tag6),
                            C4Delivery::packet(player_id, 613, tag1),
                        ])
                    }
                    Err(AccountError::InsufficientQuantity) => {
                        let tag6 = encode_dropthetem_refresh_result_613_tag6(player_idx, 1, 0)?;
                        Ok(vec![C4Delivery::packet(player_id, 613, tag6)])
                    }
                    Err(err) => Err(io::Error::other(err)),
                }
            }
            DropTheTemRequest595::ClaimPointReward {
                player_idx,
                reward_idx,
                ..
            } => {
                let Some(spec) = MILEAGE_REWARDS.get(usize::from(reward_idx)) else {
                    let pkt = encode_dropthetem_point_reward_result_613_tag7(
                        player_idx,
                        1,
                        reward_idx,
                        0,
                        0,
                        0,
                        0,
                        &[],
                        &[],
                    )?;
                    return Ok(vec![C4Delivery::packet(player_id, 613, pkt)]);
                };
                let reward_sku = format!("kr-sysitem-{}", spec.sys_item_id);
                let grant = ItemGrant::Stackable { max_stack: 9999 };
                let key = format!(
                    "f6-dtt-mileage-{player_id}-{}-{reward_idx}",
                    state.season_id
                );
                match store.f6_dtt_claim_point_reward_atomic(
                    player_id,
                    reward_idx,
                    spec.required_point,
                    &reward_sku,
                    grant,
                    spec.qty,
                    &key,
                    now_utc,
                ) {
                    Ok(updated) => {
                        let name = self.encode_label(spec.name_vi, spec.name_en);
                        let desc = self.encode_label(spec.desc_vi, spec.desc_en);
                        let tag7 = encode_dropthetem_point_reward_result_613_tag7(
                            player_idx,
                            0,
                            reward_idx,
                            spec.reward_uid,
                            spec.sys_item_id,
                            spec.qty,
                            spec.period_days,
                            &name,
                            &desc,
                        )?;
                        let tag4 = encode_dropthetem_claim_flags_613_tag4(
                            player_idx,
                            Self::claimed_array(updated.claimed_mask),
                        )?;
                        Ok(vec![
                            C4Delivery::packet(player_id, 613, tag7),
                            C4Delivery::packet(player_id, 613, tag4),
                        ])
                    }
                    Err(AccountError::InsufficientFunds | AccountError::Conflict) => {
                        let tag7 = encode_dropthetem_point_reward_result_613_tag7(
                            player_idx,
                            2,
                            reward_idx,
                            0,
                            0,
                            0,
                            0,
                            &[],
                            &[],
                        )?;
                        Ok(vec![C4Delivery::packet(player_id, 613, tag7)])
                    }
                    Err(err) => Err(io::Error::other(err)),
                }
            }
            DropTheTemRequest595::OpenSeasonShop { player_idx } => {
                let items = self.build_season_shop_wire(&state);
                let tag12 = encode_dropthetem_season_shop_613_tag12(
                    player_idx,
                    state.season_point,
                    &items,
                )?;
                Ok(vec![C4Delivery::packet(player_id, 613, tag12)])
            }
            DropTheTemRequest595::BuySeasonShopNormal {
                player_idx,
                shop_item_uid,
            }
            | DropTheTemRequest595::BuySeasonShopSpecial {
                player_idx,
                shop_item_uid,
            } => {
                let Some(spec) = SEASON_SHOP_ITEMS
                    .iter()
                    .find(|it| it.shop_uid == shop_item_uid)
                else {
                    let pkt = encode_dropthetem_season_shop_buy_613_tag13(
                        player_idx,
                        1,
                        state.season_point,
                        0,
                        0,
                        0,
                        0,
                        &[],
                        &[],
                    )?;
                    return Ok(vec![C4Delivery::packet(player_id, 613, pkt)]);
                };
                let reward_sku = format!("kr-sysitem-{}", spec.sys_item_id);
                let grant = if spec.period_days > 0 && spec.qty <= 1 {
                    ItemGrant::Timed {
                        duration_seconds: u64::from(spec.period_days) * 86_400,
                    }
                } else {
                    ItemGrant::Stackable { max_stack: 9999 }
                };
                let key = format!("f6-dtt-seasonbuy-{player_id}-{shop_item_uid}");
                match store.f6_dtt_buy_season_shop_atomic(
                    player_id,
                    shop_item_uid,
                    spec.price_season_point,
                    &reward_sku,
                    grant,
                    spec.qty,
                    &key,
                    now_utc,
                ) {
                    Ok(updated) => {
                        let name = self.encode_label(spec.name_vi, spec.name_en);
                        let desc = self.encode_label(spec.desc_vi, spec.desc_en);
                        let tag13 = encode_dropthetem_season_shop_buy_613_tag13(
                            player_idx,
                            0,
                            updated.season_point,
                            spec.shop_uid,
                            spec.sys_item_id,
                            spec.qty,
                            spec.period_days,
                            &name,
                            &desc,
                        )?;
                        let items = self.build_season_shop_wire(&updated);
                        let tag12 = encode_dropthetem_season_shop_613_tag12(
                            player_idx,
                            updated.season_point,
                            &items,
                        )?;
                        Ok(vec![
                            C4Delivery::packet(player_id, 613, tag13),
                            C4Delivery::packet(player_id, 613, tag12),
                        ])
                    }
                    Err(AccountError::InsufficientFunds | AccountError::Conflict) => {
                        let tag13 = encode_dropthetem_season_shop_buy_613_tag13(
                            player_idx,
                            2,
                            state.season_point,
                            0,
                            0,
                            0,
                            0,
                            &[],
                            &[],
                        )?;
                        Ok(vec![C4Delivery::packet(player_id, 613, tag13)])
                    }
                    Err(err) => Err(io::Error::other(err)),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::Admin;
    use kr_wire::kr00967::f6_events::TlShopFrame;
    use std::path::PathBuf;

    struct TempDir(PathBuf);
    impl TempDir {
        fn new() -> Self {
            static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let id = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let p =
                std::env::temp_dir().join(format!("kr-f6-dtt-test-{}-{id}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o700)).unwrap();
            }
            Self(p)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const ADMIN: Admin<'static> = Admin {
        actor: "dtt-test",
        reason: "unit test",
    };

    #[test]
    fn dtt_open_lock_spin_refresh_mileage_season_shop_persist_across_reopen() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let dir = TempDir::new();
        let db = dir.0.join("accounts.sqlite");
        let now = 1_760_000_000i64;
        let player_id = {
            let mut store = Store::open(&db).unwrap();
            store.begin_instance(&ADMIN, now).unwrap();
            let p = store
                .create_account(&ADMIN, "dttuser", "DttUser", b"DttPass123456!", now)
                .unwrap();
            // Grant 10 CD Boom (sys_item_id = 700_001 -> kr-sysitem-700001 avoids fxstock stock_id=700001 collision)
            store
                .admin_grant_item(
                    &ADMIN,
                    p.player_id,
                    "kr-sysitem-700001",
                    ItemGrant::Stackable { max_stack: 9999 },
                    10,
                    "seed-dtt-cd",
                    Some(now),
                )
                .unwrap();

            let mut eng = F6DropTheTemEngine::new(false);

            // 1. Open -> receives tag 3 + tag 2 + tag 0 (rewards & boards populated before CDTTDlg::DoModal)
            let open_out = eng
                .dispatch(
                    &mut store,
                    p.player_id,
                    &DropTheTemRequest595::Open { player_idx: 0 }
                        .encode()
                        .unwrap(),
                    now,
                )
                .unwrap();
            assert_eq!(open_out.len(), 3);
            assert_eq!(TlShopFrame::decode(&open_out[0].body).unwrap().tag, 3);
            assert_eq!(TlShopFrame::decode(&open_out[1].body).unwrap().tag, 2);
            assert_eq!(TlShopFrame::decode(&open_out[2].body).unwrap().tag, 0);

            // 2. Toggle lock on Lower slot 0 -> succeeds, extra CD = 1
            let lock_out = eng
                .dispatch(
                    &mut store,
                    p.player_id,
                    &DropTheTemRequest595::ToggleLock {
                        player_idx: 0,
                        board_kind: 0,
                        slot_idx: 0,
                    }
                    .encode()
                    .unwrap(),
                    now + 1,
                )
                .unwrap();
            let lock_frame = TlShopFrame::decode(&lock_out[0].body).unwrap();
            assert_eq!(lock_frame.tag, 9);
            assert_eq!(lock_frame.inner[1], 1); // ok = true
            assert_eq!(lock_frame.inner[4], 1); // is_locked = 1
            assert_eq!(
                u32::from_le_bytes(lock_frame.inner[5..9].try_into().unwrap()),
                1
            );

            // 3. Spin Lower board with 1 locked slot -> costs 1 + 1 = 2 CD (10 -> 8), gains +10 P & +10 SP!
            let spin_out = eng
                .dispatch(
                    &mut store,
                    p.player_id,
                    &DropTheTemRequest595::Spin {
                        player_idx: 0,
                        board_kind: 0,
                    }
                    .encode()
                    .unwrap(),
                    now + 2,
                )
                .unwrap();
            assert_eq!(spin_out.len(), 2);
            let spin_frame = TlShopFrame::decode(&spin_out[0].body).unwrap();
            assert_eq!(spin_frame.tag, 5);
            assert_eq!(spin_frame.inner[1], 0); // err_code = 0
            let new_cd = u32::from_le_bytes(spin_frame.inner[6..10].try_into().unwrap());
            assert_eq!(new_cd, 8);
            assert_eq!(TlShopFrame::decode(&spin_out[1].body).unwrap().tag, 1);

            // 4. Refresh Lower board -> costs 1 CD (8 -> 7)
            let ref_out = eng
                .dispatch(
                    &mut store,
                    p.player_id,
                    &DropTheTemRequest595::Refresh {
                        player_idx: 0,
                        board_kind: 0,
                    }
                    .encode()
                    .unwrap(),
                    now + 3,
                )
                .unwrap();
            let ref_frame = TlShopFrame::decode(&ref_out[0].body).unwrap();
            assert_eq!(ref_frame.tag, 6);
            assert_eq!(ref_frame.inner[1], 0);
            assert_eq!(
                u32::from_le_bytes(ref_frame.inner[2..6].try_into().unwrap()),
                7
            );

            // 5. Claim 10P Mileage Reward (idx 0 -> Kim x15) -> succeeds; second claim rejected!
            let claim_out = eng
                .dispatch(
                    &mut store,
                    p.player_id,
                    &DropTheTemRequest595::ClaimPointReward {
                        player_idx: 0,
                        reward_kind: 1,
                        reward_idx: 0,
                    }
                    .encode()
                    .unwrap(),
                    now + 4,
                )
                .unwrap();
            assert_eq!(claim_out.len(), 2);
            let c7 = TlShopFrame::decode(&claim_out[0].body).unwrap();
            assert_eq!(c7.tag, 7);
            assert_eq!(c7.inner[1], 0);
            let dup = eng
                .dispatch(
                    &mut store,
                    p.player_id,
                    &DropTheTemRequest595::ClaimPointReward {
                        player_idx: 0,
                        reward_kind: 1,
                        reward_idx: 0,
                    }
                    .encode()
                    .unwrap(),
                    now + 5,
                )
                .unwrap();
            assert_eq!(TlShopFrame::decode(&dup[0].body).unwrap().inner[1], 2);

            // 6. Open Season Shop & Buy item 2001 (cost 10 SP -> 0 SP)
            let ss_open = eng
                .dispatch(
                    &mut store,
                    p.player_id,
                    &DropTheTemRequest595::OpenSeasonShop { player_idx: 0 }
                        .encode()
                        .unwrap(),
                    now + 6,
                )
                .unwrap();
            assert_eq!(TlShopFrame::decode(&ss_open[0].body).unwrap().tag, 12);

            let ss_buy = eng
                .dispatch(
                    &mut store,
                    p.player_id,
                    &DropTheTemRequest595::BuySeasonShopNormal {
                        player_idx: 0,
                        shop_item_uid: 2001,
                    }
                    .encode()
                    .unwrap(),
                    now + 7,
                )
                .unwrap();
            assert_eq!(ss_buy.len(), 2);
            let b13 = TlShopFrame::decode(&ss_buy[0].body).unwrap();
            assert_eq!(b13.tag, 13);
            assert_eq!(b13.inner[1], 0);
            assert_eq!(u32::from_le_bytes(b13.inner[2..6].try_into().unwrap()), 0);

            p.player_id
        };

        // 7. Reopen SQLite Store & verify full persistence!
        let store2 = Store::open(&db).unwrap();
        let st2 = store2
            .f6_dtt_load_or_seed(player_id, [0; 8], [0; 8], now + 100)
            .unwrap();
        assert_eq!(st2.my_point, 10);
        assert_eq!(st2.season_point, 0);
        assert_eq!(st2.claimed_mask, 1);
        assert!(st2.purchased_shop_uids.contains(&2001));
        let inv = store2.list_inventory(player_id, now + 100).unwrap();
        assert!(
            inv.iter()
                .any(|i| i.sku_id == "kr-sysitem-700001" && i.quantity == 7)
        );
        assert!(
            inv.iter()
                .any(|i| i.sku_id == "kr-sysitem-1" && i.quantity >= 15)
        );
        assert!(
            inv.iter()
                .any(|i| i.sku_id == "kr-sysitem-150443" && i.quantity >= 5)
        );
    }
}
