//! F6-04: Real `CDailyMissionMgr` (`Nhiệm Vụ Bong Bóng` & `Siêu Thị Bong Bóng` —
//! `C→S 759` / `S→C 712` / `S→C 713`) + calendar-day-locked daily attendance.
//!
//! Protocol verified from `CA.exe` (KR `00967`, `docs/f6/re-dailymission-attendance.md`):
//! - `C→S 759 action = 0`: Explicit open (`BtDailyCa` click) → `S→C 712 sub_cmd = 0 (show_ui = true)`
//!   + `sub_cmd = 2 (DMPoint balance)` + `S→C 713 (tooltip badge)`.
//! - `C→S 759 action = 1`: Silent stage-enter sync → `S→C 712 sub_cmd = 1 (show_ui = false)`
//!   + `sub_cmd = 2` + `S→C 713` (zero unwanted modal popups on Lobby enter / Lobby Back).
//! - `C→S 759 action = 2`: Claim completed mission (`u32 mission_id`) → atomic SQLite transaction
//!   enforcing `progress >= goal` & strictly 1 claim per UTC calendar day (`day_key = now / 86400`),
//!   crediting `DMPoint` coins + bonus Lucci → `S→C 712 sub_cmd = 3` + `S→C 135` + `S→C 713`.
//! - `C→S 759 action = 3`: Midnight rollover refresh → `S→C 712 sub_cmd = 4` + `S→C 713`.
//! - `C→S 759 action = 4`: Shop purchase (`u32 stock_id`) → atomic SQLite transaction deducting
//!   `DMPoint` coins and granting the item into `player_inventory` → `S→C 712 sub_cmd = 5`
//!   (`result_code = 5` success, `1` bag full, `2` not enough coins).

use crate::accounts::{Error as StoreError, F6DailyMissionRow, F6GrantSpec, ItemGrant, Store};
use crate::f5_choco_router::C4Delivery;
use kr_wire::kr00967::{
    f6_events::{
        DailyMissionRequest759, DailyMissionStockEntry, DailyMissionUserEntry,
        encode_attendance_gauge_713, encode_daily_mission_buy_712_sub5,
        encode_daily_mission_claim_712_sub3, encode_daily_mission_coin_712_sub2,
        encode_daily_mission_list_712_sub4, encode_daily_mission_open_712,
    },
    lucci135, wire_lucci_u32,
};
use std::collections::HashMap;
use std::io;

/// Bonus Lucci awarded alongside `DMPoint` coins when claiming a completed Daily Mission.
pub const DAILY_MISSION_LUCCI_BONUS: u64 = 500;

#[derive(Clone, Copy, Debug)]
pub struct DailyShopItem {
    pub stock_id: u32,
    pub sys_item_id: u32,
    pub qty: u32,
    pub period_days: u32,
    pub cost_coins: u32,
    pub name_vi: &'static str,
    pub name_en: &'static str,
    pub desc_vi: &'static str,
    pub desc_en: &'static str,
}

/// Curated 100% free-to-play `Siêu Thị Bong Bóng` (`DailyMission_TapShop`) items.
/// Every `sys_item_id` is verified in KR `00967` `fxstock0..3.ini`.
pub const DAILY_SHOP_CATALOG: &[DailyShopItem] = &[
    DailyShopItem {
        stock_id: 1,
        sys_item_id: 151_248, // Đồng hồ cát (Sandglass)
        qty: 2,
        period_days: 0,
        cost_coins: 10,
        name_vi: "Đồng hồ cát",
        name_en: "Sandglass",
        desc_vi: "Dùng mua đồ tại Cửa hàng Thời gian",
        desc_en: "Currency for Time Limit Shop",
    },
    DailyShopItem {
        stock_id: 2,
        sys_item_id: crate::f6_magic_market::RESOLUTION_TICKET_SYS_ID, // Vé phân giải (151887)
        qty: 2,
        period_days: 0,
        cost_coins: 15,
        name_vi: "Vé phân giải",
        name_en: "Disassemble Ticket",
        desc_vi: "Dùng phân giải đồ tại Chợ Ma Thuật",
        desc_en: "Used to disassemble items in MagicMarket",
    },
    DailyShopItem {
        stock_id: 3,
        sys_item_id: crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID, // Búa đập trứng (150443)
        qty: 2,
        period_days: 0,
        cost_coins: 20,
        name_vi: "Búa đập trứng",
        name_en: "Egg Hammer",
        desc_vi: "Dùng đập trứng may mắn miễn phí",
        desc_en: "Free hammer for Whack-an-Egg",
    },
    DailyShopItem {
        stock_id: 4,
        sys_item_id: crate::f6_gachapon::BINGBING_GLORY_SYS_ID, // Vé quay BingBing (150457)
        qty: 2,
        period_days: 0,
        cost_coins: 20,
        name_vi: "Vé quay BingBing",
        name_en: "BingBing Ticket",
        desc_vi: "Dùng quay thẻ BingBing may mắn",
        desc_en: "Free ticket for Lucky BingBing",
    },
    DailyShopItem {
        stock_id: 5,
        sys_item_id: 151_350, // Mồi cám
        qty: 100,
        period_days: 0,
        cost_coins: 15,
        name_vi: "Mồi cám",
        name_en: "Orange Bait",
        desc_vi: "Mồi câu cá Quảng trường (x100)",
        desc_en: "Plaza fishing bait (x100)",
    },
    DailyShopItem {
        stock_id: 6,
        sys_item_id: 1, // Kim (Needle)
        qty: 10,
        period_days: 0,
        cost_coins: 15,
        name_vi: "Kim",
        name_en: "Needle",
        desc_vi: "Thoát bong bóng nước trong trận (x10)",
        desc_en: "Escape water bubble in-match (x10)",
    },
    DailyShopItem {
        stock_id: 7,
        sys_item_id: 10_008, // Loa (Speaker)
        qty: 5,
        period_days: 0,
        cost_coins: 20,
        name_vi: "Loa",
        name_en: "Speaker",
        desc_vi: "Nhắn tin toàn kênh (x5)",
        desc_en: "Channel broadcast speaker (x5)",
    },
    DailyShopItem {
        stock_id: 8,
        sys_item_id: 151_348, // Cần câu cơ bản
        qty: 1,
        period_days: 30,
        cost_coins: 30,
        name_vi: "Cần câu cơ bản",
        name_en: "Basic Fishing Rod",
        desc_vi: "Cần câu cá Quảng trường (30 ngày)",
        desc_en: "Plaza fishing rod (30 days)",
    },
];

fn encode_949x(s: &str) -> Vec<u8> {
    kr_wire::kr00967::text949x::encode(s).unwrap_or_else(|_| {
        s.chars()
            .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
            .collect()
    })
}

fn day_key_to_expire_ymd_hms(day_key: i64) -> [u16; 6] {
    // End of UTC day `day_key` (`YYYY-MM-DD 23:59:59`) via Howard Hinnant's civil_from_days.
    let z = day_key.max(0) + 719_468;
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
    [y.clamp(1970, 9999) as u16, m, d, 23, 59, 59]
}

fn to_wire_mission(row: &F6DailyMissionRow, day_key: i64) -> DailyMissionUserEntry {
    DailyMissionUserEntry {
        mission_id: row.mission_id,
        key_suffix: row.mission_key.as_bytes().to_vec(),
        is_rewarded: row.rewarded,
        progress: row.progress.min(row.goal),
        goal: row.goal,
        reward_coins: row.reward_coins,
        expire_ymd_hms: day_key_to_expire_ymd_hms(day_key),
    }
}

fn badge_counts(missions: &[F6DailyMissionRow]) -> (u32, u32) {
    let remaining = missions
        .iter()
        .filter(|m| !m.rewarded && m.progress < m.goal)
        .count() as u32;
    let claimable = missions
        .iter()
        .filter(|m| !m.rewarded && m.progress >= m.goal)
        .count() as u32;
    (remaining, claimable)
}

#[derive(Default)]
pub struct F6DailyMissionEngine {
    english: bool,
    buy_seq: HashMap<i64, u64>,
}

impl F6DailyMissionEngine {
    pub fn with_english(english: bool) -> Self {
        Self {
            english,
            buy_seq: HashMap::new(),
        }
    }

    fn shop_entries(&self) -> Vec<DailyMissionStockEntry> {
        DAILY_SHOP_CATALOG
            .iter()
            .enumerate()
            .map(|(idx, item)| DailyMissionStockEntry {
                stock_id: item.stock_id,
                sys_item_id: item.sys_item_id,
                name: if self.english {
                    item.name_en.as_bytes().to_vec()
                } else {
                    encode_949x(item.name_vi)
                },
                qty: item.qty,
                period_days: item.period_days,
                cost_coins: item.cost_coins,
                desc: if self.english {
                    item.desc_en.as_bytes().to_vec()
                } else {
                    encode_949x(item.desc_vi)
                },
                sort_order: (idx as u32) + 1,
            })
            .collect()
    }

    /// Silent tooltip badge packet (`S->C 713`) pushed on Lobby enter without opening any dialog.
    pub fn lobby_badge_packet(
        &self,
        store: &Store,
        player_id: i64,
        now_utc: i64,
    ) -> io::Result<Option<C4Delivery>> {
        let Ok(snap) = store.f6_daily_load_or_seed(player_id, now_utc) else {
            return Ok(None);
        };
        let (remaining, claimable) = badge_counts(&snap.missions);
        Ok(Some(C4Delivery::packet(
            player_id,
            713,
            encode_attendance_gauge_713(remaining, claimable)?,
        )))
    }

    pub fn dispatch(
        &mut self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let req = DailyMissionRequest759::decode(body)?;
        let mut out = Vec::new();
        match req {
            DailyMissionRequest759::Open { user_idx } => {
                let snap = store
                    .f6_daily_load_or_seed(player_id, now_utc)
                    .map_err(|_| io::Error::other("daily mission load failed"))?;
                let stocks = self.shop_entries();
                let wire_missions: Vec<_> = snap
                    .missions
                    .iter()
                    .map(|m| to_wire_mission(m, snap.day_key))
                    .collect();
                let (remaining, claimable) = badge_counts(&snap.missions);
                out.push(C4Delivery::packet(
                    player_id,
                    712,
                    encode_daily_mission_open_712(0, true, user_idx, &stocks, &wire_missions)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    712,
                    encode_daily_mission_coin_712_sub2(user_idx, snap.dm_coins)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    713,
                    encode_attendance_gauge_713(remaining, claimable)?,
                ));
            }
            DailyMissionRequest759::Sync { user_idx } => {
                let snap = store
                    .f6_daily_load_or_seed(player_id, now_utc)
                    .map_err(|_| io::Error::other("daily mission sync failed"))?;
                let stocks = self.shop_entries();
                let wire_missions: Vec<_> = snap
                    .missions
                    .iter()
                    .map(|m| to_wire_mission(m, snap.day_key))
                    .collect();
                let (remaining, claimable) = badge_counts(&snap.missions);
                out.push(C4Delivery::packet(
                    player_id,
                    712,
                    encode_daily_mission_open_712(1, false, user_idx, &stocks, &wire_missions)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    712,
                    encode_daily_mission_coin_712_sub2(user_idx, snap.dm_coins)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    713,
                    encode_attendance_gauge_713(remaining, claimable)?,
                ));
            }
            DailyMissionRequest759::DayRolloverRefresh { user_idx } => {
                let snap = store
                    .f6_daily_load_or_seed(player_id, now_utc)
                    .map_err(|_| io::Error::other("daily mission rollover failed"))?;
                let wire_missions: Vec<_> = snap
                    .missions
                    .iter()
                    .map(|m| to_wire_mission(m, snap.day_key))
                    .collect();
                let (remaining, claimable) = badge_counts(&snap.missions);
                out.push(C4Delivery::packet(
                    player_id,
                    712,
                    encode_daily_mission_list_712_sub4(user_idx, &wire_missions)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    713,
                    encode_attendance_gauge_713(remaining, claimable)?,
                ));
            }
            DailyMissionRequest759::Claim {
                user_idx,
                mission_id,
            } => {
                let day_key = now_utc.div_euclid(86_400);
                match store.f6_daily_claim_mission(
                    player_id,
                    mission_id,
                    DAILY_MISSION_LUCCI_BONUS,
                    now_utc,
                ) {
                    Ok(receipt) => {
                        let wire_m = to_wire_mission(&receipt.mission, day_key);
                        out.push(C4Delivery::packet(
                            player_id,
                            712,
                            encode_daily_mission_claim_712_sub3(
                                user_idx,
                                receipt.dm_coins,
                                &wire_m,
                            )?,
                        ));
                        if receipt.newly_claimed && receipt.lucci_bonus > 0 {
                            let wire_bal = wire_lucci_u32(receipt.profile.lucci)?;
                            out.push(C4Delivery::packet(player_id, 135, lucci135(0, wire_bal)?));
                        }
                        if let Ok(snap) = store.f6_daily_load_or_seed(player_id, now_utc) {
                            let (remaining, claimable) = badge_counts(&snap.missions);
                            out.push(C4Delivery::packet(
                                player_id,
                                713,
                                encode_attendance_gauge_713(remaining, claimable)?,
                            ));
                        }
                    }
                    Err(_) => {
                        // Incomplete or invalid mission_id: refresh current state cleanly with zero mutation.
                        if let Ok(snap) = store.f6_daily_load_or_seed(player_id, now_utc) {
                            let wire_missions: Vec<_> = snap
                                .missions
                                .iter()
                                .map(|m| to_wire_mission(m, snap.day_key))
                                .collect();
                            out.push(C4Delivery::packet(
                                player_id,
                                712,
                                encode_daily_mission_list_712_sub4(user_idx, &wire_missions)?,
                            ));
                            out.push(C4Delivery::packet(
                                player_id,
                                712,
                                encode_daily_mission_coin_712_sub2(user_idx, snap.dm_coins)?,
                            ));
                        }
                    }
                }
            }
            DailyMissionRequest759::ShopBuy { user_idx, stock_id } => {
                let Some(item) = DAILY_SHOP_CATALOG.iter().find(|s| s.stock_id == stock_id) else {
                    let cur_coins = store
                        .f6_daily_load_or_seed(player_id, now_utc)
                        .map(|s| s.dm_coins)
                        .unwrap_or(0);
                    out.push(C4Delivery::packet(
                        player_id,
                        712,
                        encode_daily_mission_buy_712_sub5(0, user_idx, stock_id, cur_coins)?,
                    ));
                    return Ok(out);
                };
                let seq = self.buy_seq.entry(player_id).or_insert(0);
                *seq = seq.saturating_add(1);
                let idem_key = format!("f6-dmshop-{player_id}-{now_utc}-{}", *seq);
                let grant = if item.period_days > 0 {
                    ItemGrant::Timed {
                        duration_seconds: u64::from(item.period_days) * 86_400,
                    }
                } else {
                    ItemGrant::Stackable { max_stack: 9_999 }
                };
                let spec = F6GrantSpec {
                    sku_id: format!("kr-item-{}", item.sys_item_id),
                    grant,
                    quantity: item.qty,
                };
                match store.f6_daily_shop_buy_atomic(
                    player_id,
                    stock_id,
                    item.cost_coins,
                    &spec,
                    &idem_key,
                    now_utc,
                ) {
                    Ok(receipt) => {
                        // Verified at `0x009D3FA1`: `result_code == 5` displays `DailyMission_PurchaseSuccess`.
                        out.push(C4Delivery::packet(
                            player_id,
                            712,
                            encode_daily_mission_buy_712_sub5(
                                5,
                                user_idx,
                                stock_id,
                                receipt.dm_coins,
                            )?,
                        ));
                    }
                    Err(StoreError::InsufficientFunds) => {
                        let cur_coins = store
                            .f6_daily_load_or_seed(player_id, now_utc)
                            .map(|s| s.dm_coins)
                            .unwrap_or(0);
                        out.push(C4Delivery::packet(
                            player_id,
                            712,
                            encode_daily_mission_buy_712_sub5(2, user_idx, stock_id, cur_coins)?,
                        ));
                    }
                    Err(StoreError::Conflict) => {
                        let cur_coins = store
                            .f6_daily_load_or_seed(player_id, now_utc)
                            .map(|s| s.dm_coins)
                            .unwrap_or(0);
                        out.push(C4Delivery::packet(
                            player_id,
                            712,
                            encode_daily_mission_buy_712_sub5(1, user_idx, stock_id, cur_coins)?,
                        ));
                    }
                    Err(_) => {
                        let cur_coins = store
                            .f6_daily_load_or_seed(player_id, now_utc)
                            .map(|s| s.dm_coins)
                            .unwrap_or(0);
                        out.push(C4Delivery::packet(
                            player_id,
                            712,
                            encode_daily_mission_buy_712_sub5(0, user_idx, stock_id, cur_coins)?,
                        ));
                    }
                }
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{
        Admin, MatchEndReason, MatchExit, MatchFinish, MatchKey, MatchOutcome, MatchParticipant,
        MatchPlayerFinish, MatchStart,
    };
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    fn temp_store(tag: &str) -> (std::path::PathBuf, Store, i64, i64) {
        let dir = std::env::temp_dir().join(format!(
            "lanboom-f6-dm-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let db = dir.join("accounts.sqlite");
        let mut store = Store::open(&db).unwrap();
        let admin = Admin {
            actor: "f6-dm-test",
            reason: "unit-test",
        };
        store.begin_instance(&admin, 100).unwrap();
        let p = store
            .create_account(&admin, "dmtester", "DmTester", b"StrongPass123!", 100)
            .unwrap();
        (dir, store, p.account_id, p.player_id)
    }

    #[test]
    fn daily_mission_login_checkin_locks_once_per_day_and_unlocks_next_day() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let (dir, mut store, _, pid) = temp_store("checkin");
        let mut eng = F6DailyMissionEngine::with_english(false);
        let day1 = 1_797_600_000i64; // UTC day N
        let day2 = day1 + 86_400; // UTC day N+1

        // 1. Open dialog -> Login (mission 1) is 1/1 claimable, NormalPlay (2) is 0/1 incomplete
        let open_pkts = eng
            .dispatch(
                &mut store,
                pid,
                &DailyMissionRequest759::Open { user_idx: 0 }
                    .encode()
                    .unwrap(),
                day1,
            )
            .unwrap();
        assert_eq!(open_pkts.len(), 3);
        assert_eq!(open_pkts[0].opcode, 712);
        assert_eq!(open_pkts[1].opcode, 712);
        assert_eq!(open_pkts[2].opcode, 713);

        // 2. Claiming incomplete mission 2 (NormalPlay) must NOT grant coins or Lucci
        let before_lucci = store.get_profile(pid).unwrap().lucci;
        let _ = eng
            .dispatch(
                &mut store,
                pid,
                &DailyMissionRequest759::Claim {
                    user_idx: 0,
                    mission_id: 2,
                }
                .encode()
                .unwrap(),
                day1 + 1,
            )
            .unwrap();
        assert_eq!(
            store.f6_daily_load_or_seed(pid, day1 + 1).unwrap().dm_coins,
            0
        );
        assert_eq!(store.get_profile(pid).unwrap().lucci, before_lucci);

        // 3. Claim Login daily check-in (mission 1) -> +20 DMPoint + 500 Lucci
        let claim_pkts = eng
            .dispatch(
                &mut store,
                pid,
                &DailyMissionRequest759::Claim {
                    user_idx: 0,
                    mission_id: 1,
                }
                .encode()
                .unwrap(),
                day1 + 2,
            )
            .unwrap();
        assert!(claim_pkts.iter().any(|p| p.opcode == 135));
        let snap1 = store.f6_daily_load_or_seed(pid, day1 + 2).unwrap();
        assert_eq!(snap1.dm_coins, 20);
        assert_eq!(snap1.total_checkin_days, 1);
        assert!(snap1.missions[0].rewarded);
        assert_eq!(
            store.get_profile(pid).unwrap().lucci,
            before_lucci + DAILY_MISSION_LUCCI_BONUS as i64
        );

        // 4. Double-claim same calendar day -> ZERO extra coins or Lucci!
        let _ = eng
            .dispatch(
                &mut store,
                pid,
                &DailyMissionRequest759::Claim {
                    user_idx: 0,
                    mission_id: 1,
                }
                .encode()
                .unwrap(),
                day1 + 300,
            )
            .unwrap();
        assert_eq!(
            store
                .f6_daily_load_or_seed(pid, day1 + 300)
                .unwrap()
                .dm_coins,
            20
        );
        assert_eq!(
            store.get_profile(pid).unwrap().lucci,
            before_lucci + DAILY_MISSION_LUCCI_BONUS as i64
        );

        // 5. Reopen SQLite DB (simulating server restart + relogin) -> state persists!
        drop(store);
        let mut store2 = Store::open(&dir.join("accounts.sqlite")).unwrap();
        let snap_reopen = store2.f6_daily_load_or_seed(pid, day1 + 600).unwrap();
        assert_eq!(snap_reopen.dm_coins, 20);
        assert!(snap_reopen.missions[0].rewarded);

        // 6. Next calendar day -> Login mission unlocks fresh while wallet keeps 20 coins!
        let snap_next = store2.f6_daily_load_or_seed(pid, day2).unwrap();
        assert_eq!(snap_next.dm_coins, 20);
        assert!(!snap_next.missions[0].rewarded);
        let _ = eng
            .dispatch(
                &mut store2,
                pid,
                &DailyMissionRequest759::Claim {
                    user_idx: 0,
                    mission_id: 1,
                }
                .encode()
                .unwrap(),
                day2 + 5,
            )
            .unwrap();
        let snap_next_after = store2.f6_daily_load_or_seed(pid, day2 + 5).unwrap();
        assert_eq!(snap_next_after.dm_coins, 40);
        assert_eq!(snap_next_after.total_checkin_days, 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn match_completion_unlocks_play_and_win_missions_and_shop_buy_is_atomic() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let (dir, mut store, aid, pid) = temp_store("match_shop");
        let admin = Admin {
            actor: "f6-dm-test",
            reason: "peer",
        };
        let peer = store
            .create_account(&admin, "dmpeer", "DmPeer", b"StrongPass123!", 100)
            .unwrap();
        let mut eng = F6DailyMissionEngine::with_english(false);
        let day1 = 1_797_600_100i64;

        // Finish a real match where `pid` wins!
        let key = MatchKey {
            boot_epoch: 1,
            room_session: 1,
            room_id: 1,
            room_generation: 1,
            round: 1,
        };
        store
            .begin_match(
                &MatchStart {
                    key: key.clone(),
                    map_code: 278,
                    map_name: "ExVillage01".into(),
                    started_at: day1,
                    players: vec![
                        MatchParticipant {
                            account_id: aid,
                            player_id: pid,
                            slot: 0,
                            character_key: 0,
                            team: 0,
                        },
                        MatchParticipant {
                            account_id: peer.account_id,
                            player_id: peer.player_id,
                            slot: 1,
                            character_key: 1,
                            team: 1,
                        },
                    ],
                },
                day1,
            )
            .unwrap();
        store
            .finish_match(
                &key,
                &MatchFinish {
                    ended_at: day1 + 45,
                    reason: MatchEndReason::Elimination,
                    players: vec![
                        MatchPlayerFinish {
                            slot: 0,
                            outcome: MatchOutcome::Win,
                            exit: MatchExit::Present,
                            pickup_lucci: 0,
                        },
                        MatchPlayerFinish {
                            slot: 1,
                            outcome: MatchOutcome::Loss,
                            exit: MatchExit::Present,
                            pickup_lucci: 0,
                        },
                    ],
                },
                day1 + 45,
            )
            .unwrap();

        let snap = store.f6_daily_load_or_seed(pid, day1 + 46).unwrap();
        assert_eq!(snap.missions[1].progress, 1); // NormalPlay
        assert_eq!(snap.missions[2].progress, 1); // NormalWin

        // Claim NormalPlay (+30 coins) -> buy stock_id 3 (Búa đập trứng x2, costs 20) -> 10 coins left!
        eng.dispatch(
            &mut store,
            pid,
            &DailyMissionRequest759::Claim {
                user_idx: 0,
                mission_id: 2,
            }
            .encode()
            .unwrap(),
            day1 + 47,
        )
        .unwrap();
        assert_eq!(
            store
                .f6_daily_load_or_seed(pid, day1 + 47)
                .unwrap()
                .dm_coins,
            30
        );

        let buy_ok = eng
            .dispatch(
                &mut store,
                pid,
                &DailyMissionRequest759::ShopBuy {
                    user_idx: 0,
                    stock_id: 3,
                }
                .encode()
                .unwrap(),
                day1 + 48,
            )
            .unwrap();
        assert_eq!(buy_ok.len(), 1);
        assert_eq!(
            store
                .f6_daily_load_or_seed(pid, day1 + 48)
                .unwrap()
                .dm_coins,
            10
        );
        let inv = store.list_inventory(pid, day1 + 48).unwrap();
        assert!(
            inv.iter()
                .any(|i| i.sku_id == "kr-item-150443" && i.quantity == 2)
        );

        // Second buy of stock_id 3 (costs 20, only 10 left) -> fails cleanly with zero mutation!
        let _ = eng
            .dispatch(
                &mut store,
                pid,
                &DailyMissionRequest759::ShopBuy {
                    user_idx: 0,
                    stock_id: 3,
                }
                .encode()
                .unwrap(),
                day1 + 49,
            )
            .unwrap();
        assert_eq!(
            store
                .f6_daily_load_or_seed(pid, day1 + 49)
                .unwrap()
                .dm_coins,
            10
        );
        let inv2 = store.list_inventory(pid, day1 + 49).unwrap();
        assert!(
            inv2.iter()
                .any(|i| i.sku_id == "kr-item-150443" && i.quantity == 2)
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
