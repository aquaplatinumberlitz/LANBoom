//! F6 Unified Gachapon & Basket Egg (`알쏭달쏭 쾅쾅` / `CGachaponSingleton`) engine.
//!
//! Supports `KR 00967` opcodes verified in `docs/f6/re-gachapon-protocol.md`:
//! - `C->S 569` (`0x239`): `CBasketDlg` open / request egg basket list -> `S->C 292` + `S->C 293`
//! - `C->S 568` (`0x238`): `CBasketDlg` whack egg -> atomic SQLite hammer deduction & reward grant -> `S->C 290`
//! - `C->S 572` (`0x23c`): `CBasketDlg` throw away current egg -> fresh `S->C 292`
//! - `C->S 564` (`0x234`): close gachapon dialog -> clean no-op
//! - `C->S 562` (`0x232`): `CBingBingDlg` spin (shared engine; client-side gated by `0x4960a0`)
//! - `C->S 563` (`0x233`): `CBigLuckBoxDlg` open (shared engine)
//!
//! 100% Free-to-Play LANBoom policy: hammers/tickets are obtained with free Lucci or
//! in-game rewards only; loot weights are transparent server design constants.

#![deny(unsafe_code)]

use crate::{
    accounts::{Error as AccountError, ItemGrant, Store},
    f5_choco_router::C4Delivery,
};
use kr_wire::kr00967::{
    f6_events::{
        BasketEggEntry292, BasketListRequest569, BasketOpenRequest571, BasketThrowAwayRequest572,
        BasketWhackRequest568, BigLuckBoxOpenRequest563, BingBingSpinRequest562,
        GachaponRewardItem290, GachaponSuccess290, encode_basket_display_293,
        encode_basket_list_292, encode_gachapon_result_290_err, encode_gachapon_result_290_ok,
        encode_open_basket_294,
    },
    lucci135, wire_lucci_u32,
};
use std::{collections::HashMap, io};

/// Verified `KR 00967` Hammer item IDs from `fxstock1.ini`:
/// - `150443` (`stock_id = 1500590`, `스페셜 쾅쾅망치`, `ItemHammer11`)
/// - `150444` (`stock_id = 1500592`, `스페셜 쾅쾅망치 플러스`, `ItemHammer12`)
/// - `87002`  (`stock_id = 1501440`, `쾅쾅 망치(쿠폰용)`, `Icon/ItemHammer`)
pub const SPECIAL_HAMMER_SYS_ID: u32 = 150_443;
pub const SPECIAL_HAMMER_STOCK_ID: u32 = 1_500_590;
pub const PLUS_HAMMER_SYS_ID: u32 = 150_444;
pub const PLUS_HAMMER_STOCK_ID: u32 = 1_500_592;
pub const COUPON_HAMMER_SYS_ID: u32 = 87_002;
pub const COUPON_HAMMER_STOCK_ID: u32 = 1_501_440;
/// Verified `KR 00967` BingBing Coupon item IDs from `fxstock3.ini`:
/// - `150457` (`stock_id = 8000281`, `럭키빙빙_글로리`, `Icon/ItemLottery26`)
/// - `153450` (`stock_id = 8000140`, `감마데이 가챠폰`, `Icon/ItemLottery30`)
/// - `153451` (`stock_id = 8000141`, `감마데이 황금 가챠폰`, `Icon/ItemLottery31`)
pub const BINGBING_GLORY_SYS_ID: u32 = 150_457;
pub const BINGBING_COUPON_STOCK_ID: u32 = 8_000_281;
pub const BINGBING_GAMMA_SYS_ID: u32 = 153_450;
pub const BINGBING_GAMMA_STOCK_ID: u32 = 8_000_140;
pub const BINGBING_GOLDEN_SYS_ID: u32 = 153_451;
pub const BINGBING_GOLDEN_STOCK_ID: u32 = 8_000_141;

/// Transparent LANBoom Basket Egg loot table (100% free-to-play design weights;
/// every `sys_item_id` is verified in `kr-00967` `fxstock*.ini` and `ingame_tls/inventory.rs`).
#[derive(Clone, Copy, Debug)]
pub struct GachaponLootEntry {
    pub sys_item_id: u32,
    pub qty: u32,
    pub weight: u32,
    pub permanent: bool,
    pub is_rare: bool,
    pub duplicate_lucci: u64,
    pub label_vi: &'static str,
    pub label_en: &'static [u8],
}

pub const BASKET_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: 50_001, // Needle
        qty: 10,
        weight: 28,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x10)",
        label_en: b"Needle (x10)",
    },
    GachaponLootEntry {
        sys_item_id: 50_002, // Shield
        qty: 10,
        weight: 26,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x10)",
        label_en: b"Shield (x10)",
    },
    GachaponLootEntry {
        sys_item_id: 50_004, // Spring
        qty: 10,
        weight: 20,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Lò xo (x10)",
        label_en: b"Spring (x10)",
    },
    GachaponLootEntry {
        sys_item_id: 151_350, // Fishing bait
        qty: 50,
        weight: 16,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Mồi cám (x50)",
        label_en: b"Orange Bait (x50)",
    },
    GachaponLootEntry {
        sys_item_id: 151_348, // Basic Fishing Rod
        qty: 1,
        weight: 7,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 3_000,
        label_vi: "Cần câu cơ bản",
        label_en: b"Basic Fishing Rod",
    },
    GachaponLootEntry {
        sys_item_id: 150_552, // Verified SlotDeco/cosmetic
        qty: 1,
        weight: 3,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Vật phẩm hiếm Alsong",
        label_en: b"Rare Alsong Prize",
    },
];

#[derive(Clone, Debug, Default)]
struct PlayerGachaponState {
    egg_seq: u32,
    spin_seq: u64,
    rng_state: u64,
}

impl PlayerGachaponState {
    fn next_rand(&mut self, salt: u64) -> u64 {
        if self.rng_state == 0 {
            self.rng_state = 0x9E37_79B9_7F4A_7C15 ^ salt;
        }
        // SplitMix64 step — deterministic when seeded, well-distributed for weighted draws.
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[derive(Default)]
pub struct F6GachaponEngine {
    players: HashMap<i64, PlayerGachaponState>,
    english: bool,
}

impl F6GachaponEngine {
    pub fn with_english(english: bool) -> Self {
        Self {
            players: HashMap::new(),
            english,
        }
    }

    pub const fn recognizes(opcode: u32) -> bool {
        matches!(opcode, 562 | 563 | 564 | 568 | 569 | 570 | 571 | 572)
    }

    fn state_mut(&mut self, player_id: i64) -> &mut PlayerGachaponState {
        self.players.entry(player_id).or_default()
    }

    fn basket_entries(egg_seq: u32, _english: bool) -> Vec<BasketEggEntry292> {
        let base_id = 1000u32.saturating_add(egg_seq.saturating_mul(3));
        // Verified via `CBasketDlg::0x12999b9 -> 0x129f8b0` (`"%s%.2d"`):
        // this `str32` field is the `ObjectTable/ObjectTable` egg template prefix
        // (`"Egg/Basic"` -> `Egg/Basic00`..`Egg/Basic05`), NOT a UI display title.
        let egg_template_prefix = b"Egg/Basic".to_vec();
        vec![
            BasketEggEntry292 {
                egg_id: base_id + 1,
                hammer_sys_item_id: SPECIAL_HAMMER_SYS_ID,
                egg_group_or_cost: 1,
                label: egg_template_prefix.clone(),
                egg_color: ((egg_seq % 5) + 1) as u8,
            },
            BasketEggEntry292 {
                egg_id: base_id + 2,
                hammer_sys_item_id: PLUS_HAMMER_SYS_ID,
                egg_group_or_cost: 2,
                label: egg_template_prefix.clone(),
                egg_color: (((egg_seq + 1) % 5) + 1) as u8,
            },
            BasketEggEntry292 {
                egg_id: base_id + 3,
                hammer_sys_item_id: COUPON_HAMMER_SYS_ID,
                egg_group_or_cost: 3,
                label: egg_template_prefix,
                egg_color: (((egg_seq + 2) % 5) + 1) as u8,
            },
        ]
    }

    fn basket_display_counts(entries: &[BasketEggEntry292]) -> Vec<(u32, u32)> {
        entries.iter().map(|entry| (entry.egg_id, 99)).collect()
    }

    fn pick_loot(roll: u64) -> &'static GachaponLootEntry {
        let total: u64 = BASKET_LOOT_TABLE.iter().map(|e| u64::from(e.weight)).sum();
        let mut cursor = roll % total.max(1);
        for entry in BASKET_LOOT_TABLE {
            let w = u64::from(entry.weight);
            if cursor < w {
                return entry;
            }
            cursor -= w;
        }
        &BASKET_LOOT_TABLE[0]
    }

    fn candidate_consume_skus(sys_item_id: u32) -> Vec<String> {
        let mut out = vec![
            format!("kr-sysitem-{sys_item_id}"),
            format!("kr-item-{sys_item_id}"),
        ];
        let stock_alias = match sys_item_id {
            SPECIAL_HAMMER_SYS_ID => Some(SPECIAL_HAMMER_STOCK_ID),
            PLUS_HAMMER_SYS_ID => Some(PLUS_HAMMER_STOCK_ID),
            COUPON_HAMMER_SYS_ID => Some(COUPON_HAMMER_STOCK_ID),
            BINGBING_GLORY_SYS_ID => Some(BINGBING_COUPON_STOCK_ID),
            BINGBING_GAMMA_SYS_ID => Some(BINGBING_GAMMA_STOCK_ID),
            BINGBING_GOLDEN_SYS_ID => Some(BINGBING_GOLDEN_STOCK_ID),
            _ => None,
        };
        if let Some(stock_id) = stock_alias {
            out.push(format!("kr-item-{stock_id}"));
        }
        out
    }

    pub fn dispatch(
        &mut self,
        store: &mut Store,
        player_id: i64,
        opcode: u32,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        match opcode {
            564 => Ok(Vec::new()),
            571 => {
                let req = BasketOpenRequest571::decode(body)?;
                Ok(vec![C4Delivery::packet(
                    player_id,
                    294,
                    encode_open_basket_294(req.mode.min(1), 0, 0)?,
                )])
            }
            569 => {
                let _req = BasketListRequest569::decode(body)?;
                let english = self.english;
                let egg_seq = self.state_mut(player_id).egg_seq;
                let entries = Self::basket_entries(egg_seq, english);
                let counts = Self::basket_display_counts(&entries);
                Ok(vec![
                    C4Delivery::packet(player_id, 292, encode_basket_list_292(&entries)?),
                    C4Delivery::packet(player_id, 293, encode_basket_display_293(&counts)?),
                ])
            }
            570 => {
                let _req = BasketListRequest569::decode(body)?;
                let english = self.english;
                let egg_seq = self.state_mut(player_id).egg_seq;
                let entries = Self::basket_entries(egg_seq, english);
                let counts = Self::basket_display_counts(&entries);
                Ok(vec![C4Delivery::packet(
                    player_id,
                    293,
                    encode_basket_display_293(&counts)?,
                )])
            }
            572 => {
                let _req = BasketThrowAwayRequest572::decode(body)?;
                let english = self.english;
                let state = self.state_mut(player_id);
                state.egg_seq = state.egg_seq.saturating_add(1);
                let entries = Self::basket_entries(state.egg_seq, english);
                let counts = Self::basket_display_counts(&entries);
                Ok(vec![
                    C4Delivery::packet(player_id, 292, encode_basket_list_292(&entries)?),
                    C4Delivery::packet(player_id, 293, encode_basket_display_293(&counts)?),
                ])
            }
            568 => {
                let req = BasketWhackRequest568::decode(body)?;
                let hammer_sys_id = if req.hammer_sys_item_id != 0 {
                    req.hammer_sys_item_id
                } else {
                    SPECIAL_HAMMER_SYS_ID
                };
                let whack_count = req.whack_count.clamp(1, 5);
                self.execute_draws(
                    store,
                    player_id,
                    req.slot_mode,
                    hammer_sys_id,
                    whack_count,
                    "basket",
                    now_utc,
                )
            }
            562 => {
                let req = BingBingSpinRequest562::decode(body)?;
                let count = req.count.clamp(1, 5);
                let coupon_id = if req.coupon_sn != 0 {
                    req.coupon_sn
                } else {
                    BINGBING_GLORY_SYS_ID
                };
                self.execute_draws(
                    store,
                    player_id,
                    req.card_mode,
                    coupon_id,
                    count,
                    "bingbing",
                    now_utc,
                )
            }
            563 => {
                let req = BigLuckBoxOpenRequest563::decode(body)?;
                let box_id = if req.item_sn != 0 {
                    req.item_sn
                } else {
                    SPECIAL_HAMMER_SYS_ID
                };
                self.execute_draws(
                    store,
                    player_id,
                    req.box_type,
                    box_id,
                    1,
                    "bigluckbox",
                    now_utc,
                )
            }
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported F6 gachapon opcode",
            )),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_draws(
        &mut self,
        store: &mut Store,
        player_id: i64,
        slot_mode: u8,
        consume_sys_id: u32,
        count: u32,
        tag: &str,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let english = self.english;
        let consume_skus = Self::candidate_consume_skus(consume_sys_id);
        let mut rewards = Vec::with_capacity(count as usize);
        let mut lucci_sync: Option<i64> = None;

        for draw_idx in 0..count {
            let (seq, roll) = {
                let st = self.state_mut(player_id);
                st.spin_seq = st.spin_seq.saturating_add(1);
                let salt = (player_id as u64)
                    .wrapping_mul(0x517C_C1B7_2722_0A95)
                    ^ (now_utc as u64)
                    ^ st.spin_seq;
                (st.spin_seq, st.next_rand(salt))
            };
            let prize = Self::pick_loot(roll);
            let reward_sku = format!("kr-sysitem-{}", prize.sys_item_id);
            let reward_grant = if prize.permanent {
                ItemGrant::Permanent
            } else {
                ItemGrant::Stackable { max_stack: 9999 }
            };
            let idem_key = format!("f6-{tag}-{player_id}-{now_utc}-{seq}-{draw_idx}");
            match store.f6_gachapon_spin_atomic(
                player_id,
                &consume_skus,
                1,
                &reward_sku,
                reward_grant,
                prize.qty,
                prize.duplicate_lucci,
                &idem_key,
                now_utc,
            ) {
                Ok(receipt) => {
                    if receipt.fallback_lucci_credited > 0 {
                        lucci_sync = Some(receipt.profile.lucci);
                    }
                    let label: Vec<u8> = if english {
                        prize.label_en.to_vec()
                    } else {
                        kr_wire::kr00967::text949x::encode(prize.label_vi)
                            .unwrap_or_else(|_| prize.label_vi.as_bytes().to_vec())
                    };
                    let bag_inserts = if receipt.fallback_lucci_credited > 0 {
                        Vec::new()
                    } else {
                        vec![(prize.sys_item_id, 0, prize.qty)]
                    };
                    rewards.push(GachaponRewardItem290 {
                        // Verified at `0x12aa755`: `CA.exe` looks up this first `u32` via
                        // `FindItemInfoBySysItemId` (`0x11e0e40`) before inserting `bag_inserts`
                        // (`0x11aece0`) and pushing onto `CBasketDlg`'s reward vector (`0x12aa92c`).
                        item_sn: prize.sys_item_id,
                        sys_item_id: prize.sys_item_id,
                        term_or_expire: 0,
                        qty: prize.qty,
                        extra_flag: 0,
                        prize_label: label,
                        is_rare_announce: u8::from(prize.is_rare),
                        bag_inserts,
                    });
                }
                Err(AccountError::InsufficientQuantity) => {
                    if rewards.is_empty() {
                        // Error code 1 = insufficient hammers / coupons (`0x12aa2f8`).
                        return Ok(vec![C4Delivery::packet(
                            player_id,
                            290,
                            encode_gachapon_result_290_err(consume_sys_id, 0, 1, None)?,
                        )]);
                    }
                    break;
                }
                Err(_) => {
                    if rewards.is_empty() {
                        return Ok(vec![C4Delivery::packet(
                            player_id,
                            290,
                            encode_gachapon_result_290_err(consume_sys_id, 0, 2, None)?,
                        )]);
                    }
                    break;
                }
            }
        }

        let consumed_qty = u32::try_from(rewards.len()).unwrap_or(1);
        // Windows OLE Automation DATE (`VariantTimeToSystemTime` at `0x11aed71`):
        // days since 1899-12-30 UTC (Unix epoch 1970-01-01 = 25569.0).
        // `0.0` (year 1899) causes `ATL::CTime` inside `0x11aece0` to throw `CAtlException`.
        let ole_date_bits =
            (25_569.0_f64 + (now_utc.max(1_700_000_000) as f64) / 86_400.0_f64).to_bits();
        let ok_body = encode_gachapon_result_290_ok(&GachaponSuccess290 {
            slot_or_kind: slot_mode,
            consumed_item_sn: consume_sys_id,
            consumed_qty,
            bonus_coupon_add: 0,
            timestamp_bits: ole_date_bits,
            result_flag: 0,
            param_a: 0,
            is_offline_prize: 0,
            // Always 0 so `CGachaponSingleton` invokes `IGachaponHandler::vtable[2]`
            // (`CBingBingDlg::0x12a60b0` & `CBasketDlg::0x12965a0`) for both 1x and 5x spins.
            is_multi_mode: 0,
            is_alt_mode: 0,
            param_b: 0,
            rewards,
            extra_display: Vec::new(),
        })?;
        let mut out = vec![C4Delivery::packet(player_id, 290, ok_body)];
        if let Some(bal) = lucci_sync {
            out.push(C4Delivery::packet(
                player_id,
                135,
                lucci135(0, wire_lucci_u32(bal)?)?,
            ));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Admin, Store};
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    const TEST_ADMIN: Admin<'static> = Admin {
        actor: "f6-gachapon-test",
        reason: "unit-test",
    };

    static NEXT_TEST_DB: AtomicU64 = AtomicU64::new(1);

    fn temp_db_path(tag: &str) -> PathBuf {
        let id = NEXT_TEST_DB.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("f6-gacha-{tag}-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).expect("mkdir");
        dir.join("accounts.sqlite")
    }

    fn fresh_store_and_player(tag: &str) -> (PathBuf, Store, i64) {
        let db = temp_db_path(tag);
        let mut store = Store::open(&db).expect("open store");
        let account = store
            .create_account(
                &TEST_ADMIN,
                "basket_tester",
                "BasketTester",
                b"StrongPass123!",
                Some(1_700_000_000),
            )
            .expect("create account");
        (db, store, account.player_id)
    }

    #[test]
    fn basket_open_and_throw_away_return_valid_292_and_293_packets() {
        let (db, mut store, pid) = fresh_store_and_player("open");
        let mut engine = F6GachaponEngine::default();
        let req569 = BasketListRequest569 { basket_type: 0 }.encode().unwrap();
        let out = engine
            .dispatch(&mut store, pid, 569, &req569, 1_700_000_010)
            .unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].opcode, 292);
        assert_eq!(out[1].opcode, 293);

        let req572 = BasketThrowAwayRequest572 {
            egg_id: 1001,
            slot_mode: 0,
        }
        .encode()
        .unwrap();
        let out2 = engine
            .dispatch(&mut store, pid, 572, &req572, 1_700_000_015)
            .unwrap();
        assert_eq!(out2.len(), 2);
        assert_eq!(out2[0].opcode, 292);
        assert_ne!(out[0].body, out2[0].body, "throw-away rotates egg ids");
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn basket_whack_rejects_without_hammer_and_succeeds_atomically_with_reopen_persistence() {
        let db = temp_db_path("persist");
        let pid = {
            let mut store = Store::open(&db).expect("open");
            let account = store
                .create_account(
                    &TEST_ADMIN,
                    "egg_player",
                    "EggPlayer",
                    b"StrongPass123!",
                    Some(1_700_000_000),
                )
                .expect("create account");
            let pid = account.player_id;
            let mut engine = F6GachaponEngine::default();

            let whack_body = BasketWhackRequest568 {
                slot_mode: 0,
                field_a: 1,
                hammer_sys_item_id: SPECIAL_HAMMER_SYS_ID,
                egg_id: 1001,
                whack_count: 1,
                selected_idx: 0,
                flag1: 1,
                flag2: 0,
            }
            .encode()
            .unwrap();

            // 1. No hammer -> S->C 290 error (`ok == 0`), zero items granted.
            let err_out = engine
                .dispatch(&mut store, pid, 568, &whack_body, 1_700_000_020)
                .unwrap();
            assert_eq!(err_out.len(), 1);
            assert_eq!(err_out[0].opcode, 290);
            assert_eq!(
                kr_wire::read_uint(&err_out[0].body[..1], kr_wire::Width::U8).unwrap(),
                0
            );
            assert!(
                store
                    .list_inventory(pid, 1_700_000_020)
                    .unwrap()
                    .is_empty()
            );

            // 2. Grant 3 hammers -> whack once -> 2 hammers remain + reward persisted!
            let hammer_sku = format!("kr-sysitem-{SPECIAL_HAMMER_SYS_ID}");
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    &hammer_sku,
                    ItemGrant::Stackable { max_stack: 9999 },
                    3,
                    "seed-hammers",
                    Some(1_700_000_021),
                )
                .unwrap();
            let ok_out = engine
                .dispatch(&mut store, pid, 568, &whack_body, 1_700_000_025)
                .unwrap();
            assert_eq!(ok_out[0].opcode, 290);
            assert_eq!(
                kr_wire::read_uint(&ok_out[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );
            pid
        };

        // 3. Reopen SQLite from scratch (simulates server restart / relogin).
        let reopened = Store::open(&db).expect("reopen");
        let inv = reopened.list_inventory(pid, 1_700_000_050).unwrap();
        let hammer_sku = format!("kr-sysitem-{SPECIAL_HAMMER_SYS_ID}");
        let hammer_row = inv.iter().find(|i| i.sku_id == hammer_sku).expect("hammers");
        assert_eq!(hammer_row.quantity, 2);
        let reward_rows: Vec<_> = inv.iter().filter(|i| i.sku_id != hammer_sku).collect();
        assert_eq!(reward_rows.len(), 1, "exactly one reward granted in SQLite");
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn atomic_spin_idempotency_and_duplicate_permanent_fallback_credit_lucci() {
        let (db, store, pid) = fresh_store_and_player("idem");
        let hammer_sku = format!("kr-sysitem-{SPECIAL_HAMMER_SYS_ID}");
        store
            .admin_grant_item(
                &TEST_ADMIN,
                pid,
                &hammer_sku,
                ItemGrant::Stackable { max_stack: 9999 },
                5,
                "seed-5",
                Some(1_700_000_010),
            )
            .unwrap();
        let cands = vec![hammer_sku.clone()];

        // First spin wins permanent rod (`151348`).
        let r1 = store
            .f6_gachapon_spin_atomic(
                pid,
                &cands,
                1,
                "kr-sysitem-151348",
                ItemGrant::Permanent,
                1,
                3_000,
                "spin-key-1",
                1_700_000_020,
            )
            .unwrap();
        assert!(!r1.replayed);
        assert_eq!(r1.consumed_remaining_qty, 4);
        assert_eq!(r1.fallback_lucci_credited, 0);

        // Replay exact same key -> idempotent, does NOT deduct another hammer!
        let replay = store
            .f6_gachapon_spin_atomic(
                pid,
                &cands,
                1,
                "kr-sysitem-151348",
                ItemGrant::Permanent,
                1,
                3_000,
                "spin-key-1",
                1_700_000_021,
            )
            .unwrap();
        assert!(replay.replayed);
        assert_eq!(replay.consumed_remaining_qty, 4);

        // Second distinct spin hits same permanent rod -> credits +3000 Lucci fallback!
        let r2 = store
            .f6_gachapon_spin_atomic(
                pid,
                &cands,
                1,
                "kr-sysitem-151348",
                ItemGrant::Permanent,
                1,
                3_000,
                "spin-key-2",
                1_700_000_022,
            )
            .unwrap();
        assert!(!r2.replayed);
        assert_eq!(r2.consumed_remaining_qty, 3);
        assert_eq!(r2.fallback_lucci_credited, 3_000);
        assert_eq!(r2.profile.lucci, r1.profile.lucci + 3_000);
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn bingbing_spin_1x_and_5x_deduct_glory_coupons_and_persist_after_reopen() {
        let db = temp_db_path("bingbing");
        let pid = {
            let mut store = Store::open(&db).expect("open");
            let account = store
                .create_account(
                    &TEST_ADMIN,
                    "bingbing_player",
                    "BingBingTester",
                    b"StrongPass123!",
                    Some(1_700_000_000),
                )
                .expect("create account");
            let pid = account.player_id;
            let mut engine = F6GachaponEngine::default();

            let spin1 = BingBingSpinRequest562 {
                card_mode: 0,
                coupon_sn: BINGBING_GLORY_SYS_ID,
                count: 1,
            }
            .encode()
            .unwrap();
            // 1. 0 coupons -> error `ok == 0`
            let err_out = engine
                .dispatch(&mut store, pid, 562, &spin1, 1_700_000_010)
                .unwrap();
            assert_eq!(err_out[0].opcode, 290);
            assert_eq!(
                kr_wire::read_uint(&err_out[0].body[..1], kr_wire::Width::U8).unwrap(),
                0
            );

            // 2. Grant 7 BingBing Glory coupons (150457) -> spin 1x + spin 5x -> 1 remaining
            let coupon_sku = format!("kr-sysitem-{BINGBING_GLORY_SYS_ID}");
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    &coupon_sku,
                    ItemGrant::Stackable { max_stack: 9999 },
                    7,
                    "seed-bingbing-7",
                    Some(1_700_000_011),
                )
                .unwrap();
            let ok1 = engine
                .dispatch(&mut store, pid, 562, &spin1, 1_700_000_012)
                .unwrap();
            assert_eq!(
                kr_wire::read_uint(&ok1[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );

            let spin5 = BingBingSpinRequest562 {
                card_mode: 0,
                coupon_sn: BINGBING_GLORY_SYS_ID,
                count: 5,
            }
            .encode()
            .unwrap();
            let ok5 = engine
                .dispatch(&mut store, pid, 562, &spin5, 1_700_000_015)
                .unwrap();
            assert_eq!(
                kr_wire::read_uint(&ok5[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );
            pid
        };

        let reopened = Store::open(&db).expect("reopen");
        let inv = reopened.list_inventory(pid, 1_700_000_050).unwrap();
        let coupon_sku = format!("kr-sysitem-{BINGBING_GLORY_SYS_ID}");
        let coupon_row = inv.iter().find(|i| i.sku_id == coupon_sku).expect("coupons");
        assert_eq!(coupon_row.quantity, 1, "7 - 1 - 5 = 1 coupon left");
        assert!(
            inv.iter().any(|i| i.sku_id != coupon_sku),
            "at least one reward persisted across reopen"
        );
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }
}
