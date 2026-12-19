//! F6-03: Real MagicMarket (`Chợ Ma Thuật` — `C→S 667` / `S→C 672`) engine.
//!
//! Protocol verified from `CA.exe` (KR `00967`, `docs/f6/re-magicmarket-tlshop.md`):
//! - `C→S 667 tag 0`: Open -> send catalog tables (`tag 1, 2, 3, 4, 5, 6, 14, 17`)
//!   BEFORE `tag 0` (`enable_mask = 0x03`: Resolution + Production enabled).
//! - `C→S 667 tag 2`: Disassemble (`Resolution`) -> atomically consumes 1
//!   `ResolutionTicket (151887)` per item + every submitted item in SQLite,
//!   and grants native MagicMarket Powder (`151911` White / `151912` Red / `151913` Gold).
//! - `C→S 667 tag 3`: Craft (`Production`) -> atomically consumes all required
//!   recipe powders in SQLite and grants the crafted reward item.
//! - Zero fake/free grants: insufficient tickets, items, or powders fail cleanly
//!   with zero SQLite mutation.

use crate::accounts::{F6ConsumeSpec, F6GrantSpec, ItemGrant, Store};
use crate::f5_choco_router::C4Delivery;
use kr_wire::kr00967::f6_events::{
    decode_magic_market_craft_667_tag3, decode_magic_market_disassemble_667_tag2,
    decode_magic_market_request_667, encode_magic_market_craft_672_tag11,
    encode_magic_market_disassemble_672_tag8, encode_magic_market_open_672_tag0,
    encode_magic_market_powder_menu_672_tag17, encode_magic_market_prod_list_672_tag5,
    encode_magic_market_prod_reward_672_tag4, encode_magic_market_prod_stuff_672_tag3,
    encode_magic_market_syn_prob_672_tag6, encode_magic_market_table_672,
};
use std::collections::BTreeMap;
use std::io;

/// Native KR `00967` MagicMarket ticket & powder `sys_item_id`s (`fxstock0..3.ini`).
pub const RESOLUTION_TICKET_SYS_ID: u32 = 151_887;
pub const RESOLUTION_TICKET_STOCK_KEY: u32 = 1_502_178;
pub const MM_POWDER_WHITE_SYS_ID: u32 = 151_911;
pub const MM_POWDER_WHITE_STOCK_KEY: u32 = 1_600_547;
pub const MM_POWDER_RED_SYS_ID: u32 = 151_912;
pub const MM_POWDER_RED_STOCK_KEY: u32 = 1_600_548;
pub const MM_POWDER_GOLD_SYS_ID: u32 = 151_913;
pub const MM_POWDER_GOLD_STOCK_KEY: u32 = 1_600_549;
pub const SYNTHESIS_TICKET_SYS_ID: u32 = 152_056;
pub const PROTECTION_POTION_SYS_ID: u32 = 152_057;

#[derive(Clone, Copy, Debug)]
pub struct CraftRecipe {
    pub prod_id: u32,
    pub stuff_group_id: u32,
    pub reward_sys_item_id: u32,
    pub reward_qty: u32,
    pub period_days: u32,
    pub materials: &'static [(u32, u32)],
    pub desc_vi: &'static str,
    pub desc_en: &'static [u8],
}

/// Curated 100% free-to-play MagicMarket Production (`Chế tạo`) recipes.
/// Every `reward_sys_item_id` and `material_sys_item_id` exists in KR `00967` `fxstock0..3.ini`.
pub const CRAFT_RECIPES: &[CraftRecipe] = &[
    CraftRecipe {
        prod_id: 1,
        stuff_group_id: 1,
        reward_sys_item_id: 1, // Kim (Needle)
        reward_qty: 5,
        period_days: 0,
        materials: &[(MM_POWDER_WHITE_SYS_ID, 2)],
        desc_vi: "Chế tạo thành công Kim (x5)!",
        desc_en: b"Crafted Needle (x5)!".as_slice(),
    },
    CraftRecipe {
        prod_id: 2,
        stuff_group_id: 2,
        reward_sys_item_id: crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID, // Búa đập trứng (150443)
        reward_qty: 2,
        period_days: 0,
        materials: &[(MM_POWDER_WHITE_SYS_ID, 2), (MM_POWDER_RED_SYS_ID, 1)],
        desc_vi: "Chế tạo thành công Búa đập trứng (x2)!",
        desc_en: b"Crafted Egg Hammer (x2)!".as_slice(),
    },
    CraftRecipe {
        prod_id: 3,
        stuff_group_id: 3,
        reward_sys_item_id: crate::f6_gachapon::BINGBING_GLORY_SYS_ID, // Vé quay BingBing (150457)
        reward_qty: 2,
        period_days: 0,
        materials: &[(MM_POWDER_RED_SYS_ID, 2)],
        desc_vi: "Chế tạo thành công Vé BingBing (x2)!",
        desc_en: b"Crafted BingBing Ticket (x2)!".as_slice(),
    },
    CraftRecipe {
        prod_id: 4,
        stuff_group_id: 4,
        reward_sys_item_id: 10_008, // Loa (Speaker)
        reward_qty: 5,
        period_days: 0,
        materials: &[(MM_POWDER_WHITE_SYS_ID, 3)],
        desc_vi: "Chế tạo thành công Loa (x5)!",
        desc_en: b"Crafted Speaker (x5)!".as_slice(),
    },
    CraftRecipe {
        prod_id: 5,
        stuff_group_id: 5,
        reward_sys_item_id: 20_003, // Bom cầu vồng (Rainbow Bomb)
        reward_qty: 1,
        period_days: 0,
        materials: &[(MM_POWDER_RED_SYS_ID, 2), (MM_POWDER_GOLD_SYS_ID, 1)],
        desc_vi: "Chế tạo thành công Bom Cầu Vồng!",
        desc_en: b"Crafted Rainbow Bomb!".as_slice(),
    },
    CraftRecipe {
        prod_id: 6,
        stuff_group_id: 6,
        reward_sys_item_id: 151_705, // Cần câu chuyên nghiệp (Pro Fishing Rod)
        reward_qty: 1,
        period_days: 30,
        materials: &[(MM_POWDER_GOLD_SYS_ID, 2)],
        desc_vi: "Chế tạo thành công Cần câu chuyên nghiệp!",
        desc_en: b"Crafted Pro Fishing Rod!".as_slice(),
    },
];

/// Candidate SQLite `player_inventory.sku_id` aliases for a KR `00967` `sys_item_id`.
pub fn candidate_skus_for_sys_id(sys_item_id: u32) -> Vec<String> {
    let mut skus = vec![
        format!("kr-item-{sys_item_id}"),
        format!("kr-sysitem-{sys_item_id}"),
    ];
    let aliases: &[u32] = match sys_item_id {
        RESOLUTION_TICKET_SYS_ID => &[RESOLUTION_TICKET_STOCK_KEY],
        MM_POWDER_WHITE_SYS_ID => &[MM_POWDER_WHITE_STOCK_KEY],
        MM_POWDER_RED_SYS_ID => &[MM_POWDER_RED_STOCK_KEY],
        MM_POWDER_GOLD_SYS_ID => &[MM_POWDER_GOLD_STOCK_KEY],
        crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID => &[1_500_590],
        crate::f6_gachapon::BINGBING_GLORY_SYS_ID => &[8_000_281],
        151_348 => &[1_501_628, 1_600_377],
        151_349 => &[1_501_629],
        151_350 => &[1_501_630],
        151_351 => &[1_501_631],
        151_352 => &[1_501_632],
        151_705 => &[1_501_970],
        1 => &[1_101],
        3 => &[1_103],
        20_003 => &[7_003],
        _ => &[],
    };
    for &key in aliases {
        let s = format!("kr-item-{key}");
        if !skus.contains(&s) {
            skus.push(s);
        }
    }
    skus
}

fn is_protected_from_disassemble(sys_item_id: u32) -> bool {
    matches!(
        sys_item_id,
        0 | RESOLUTION_TICKET_SYS_ID
            | MM_POWDER_WHITE_SYS_ID
            | MM_POWDER_RED_SYS_ID
            | MM_POWDER_GOLD_SYS_ID
            | SYNTHESIS_TICKET_SYS_ID
            | PROTECTION_POTION_SYS_ID
    )
}

#[derive(Default)]
pub struct F6MagicMarketEngine {
    english: bool,
    seq_by_player: BTreeMap<i64, u64>,
}

impl F6MagicMarketEngine {
    pub fn with_english(english: bool) -> Self {
        Self {
            english,
            seq_by_player: BTreeMap::new(),
        }
    }

    fn next_seq(&mut self, player_id: i64) -> u64 {
        let entry = self.seq_by_player.entry(player_id).or_insert(0);
        *entry = entry.saturating_add(1);
        *entry
    }

    pub fn handle(
        &mut self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let (tag, inner) = decode_magic_market_request_667(body)?;
        let seq = self.next_seq(player_id);
        let mut out = Vec::new();
        match tag {
            0 => {
                // CRITICAL ORDER (`docs/f6/re-magicmarket-tlshop.md`):
                // All catalog tables (tags 1, 2, 3, 4, 5, 6, 14, 17) MUST precede tag 0
                // because every catalog handler aborts if `m_pDlg != nullptr`.
                let res_menu: &[(&[u8], u32)] = &[
                    (b"category", 1),
                    (b"category", 3),
                    (b"category", 4),
                    (b"category", 10),
                    (b"category", 12),
                    (b"category", 14),
                    (b"category", 15),
                    (b"category", 16),
                    (b"category", 18),
                    (b"category", 19),
                    (b"category", 20),
                    (b"category", 69),
                    (b"category", 70),
                ];
                // MUST be non-empty so `__UpdateAllResolutionList` (`0x007BEDA4`) does not return early.
                let res_except: &[(&[u8], u32)] = &[
                    (b"category", 82),
                    (b"category", 61),
                    (b"itemsn", RESOLUTION_TICKET_SYS_ID),
                    (b"itemsn", MM_POWDER_WHITE_SYS_ID),
                    (b"itemsn", MM_POWDER_RED_SYS_ID),
                    (b"itemsn", MM_POWDER_GOLD_SYS_ID),
                ];

                let prod_list: Vec<(u32, u32, u32)> = CRAFT_RECIPES
                    .iter()
                    .map(|r| (r.prod_id, r.stuff_group_id, r.reward_sys_item_id))
                    .collect();
                let mut prod_stuff: Vec<(u32, u32, u32)> = Vec::new();
                for r in CRAFT_RECIPES {
                    for &(mat_id, mat_qty) in r.materials {
                        prod_stuff.push((r.stuff_group_id, mat_id, mat_qty));
                    }
                }
                let prod_reward: Vec<(u32, u32, u32, u32)> = CRAFT_RECIPES
                    .iter()
                    .map(|r| (r.prod_id, r.reward_sys_item_id, r.reward_qty, r.period_days))
                    .collect();

                let powder_menu: &[(_, _, _, &[u8])] = &[
                    (MM_POWDER_WHITE_SYS_ID, 1, 10, b"WhitePowder".as_slice()),
                    (MM_POWDER_RED_SYS_ID, 2, 20, b"RedPowder".as_slice()),
                    (MM_POWDER_GOLD_SYS_ID, 3, 30, b"GoldPowder".as_slice()),
                ];

                out.push(C4Delivery::packet(
                    player_id,
                    672,
                    encode_magic_market_table_672(1, res_menu)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    672,
                    encode_magic_market_table_672(2, res_except)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    672,
                    encode_magic_market_prod_stuff_672_tag3(&prod_stuff)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    672,
                    encode_magic_market_prod_reward_672_tag4(&prod_reward)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    672,
                    encode_magic_market_prod_list_672_tag5(&prod_list)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    672,
                    encode_magic_market_syn_prob_672_tag6(&[(1, 1, 100, 0)])?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    672,
                    encode_magic_market_table_672(14, res_except)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    672,
                    encode_magic_market_powder_menu_672_tag17(powder_menu)?,
                ));
                // disable_mask (`0x007A3BD8..0x007A3C95`): 0 = enabled, 1 = disabled!
                // bit0=Resolution(0), bit1=Production(0), bit2=Synthesis(1) => 0x04 enables Phân giải + Chế tạo!
                out.push(C4Delivery::packet(
                    player_id,
                    672,
                    encode_magic_market_open_672_tag0(0, 0, 0x04)?,
                ));
            }
            1 => {}
            2 => {
                // Disassemble (`Resolution`): consume 1 ResolutionTicket per item + all submitted items.
                let Ok((_tab_mode, items)) = decode_magic_market_disassemble_667_tag2(&inner)
                else {
                    out.push(C4Delivery::packet(
                        player_id,
                        672,
                        encode_magic_market_disassemble_672_tag8(1, &[])?,
                    ));
                    return Ok(out);
                };
                if items.is_empty()
                    || items
                        .iter()
                        .any(|it| it.qty == 0 || is_protected_from_disassemble(it.sys_item_id))
                {
                    out.push(C4Delivery::packet(
                        player_id,
                        672,
                        encode_magic_market_disassemble_672_tag8(2, &[])?,
                    ));
                    return Ok(out);
                }

                let total_units: u32 = items
                    .iter()
                    .try_fold(0u32, |acc, it| acc.checked_add(it.qty))
                    .unwrap_or(0);
                if total_units == 0 || total_units > 50 {
                    out.push(C4Delivery::packet(
                        player_id,
                        672,
                        encode_magic_market_disassemble_672_tag8(2, &[])?,
                    ));
                    return Ok(out);
                }

                let mut consumes = Vec::with_capacity(1 + items.len());
                consumes.push(F6ConsumeSpec {
                    candidate_skus: candidate_skus_for_sys_id(RESOLUTION_TICKET_SYS_ID),
                    quantity: total_units,
                });
                for it in &items {
                    consumes.push(F6ConsumeSpec {
                        candidate_skus: candidate_skus_for_sys_id(it.sys_item_id),
                        quantity: it.qty,
                    });
                }

                // Deterministic powder yield: 2 White + 1 Red per disassembled unit,
                // plus 1 Gold bonus when disassembling >= 2 units or high-tier gear (`sys_id >= 150_000`).
                let white_qty = total_units.saturating_mul(2);
                let red_qty = total_units;
                let gold_qty = if total_units >= 2 || items.iter().any(|i| i.sys_item_id >= 150_000)
                {
                    1
                } else {
                    0
                };

                let mut grants = vec![
                    F6GrantSpec {
                        sku_id: format!("kr-item-{MM_POWDER_WHITE_SYS_ID}"),
                        grant: ItemGrant::Stackable { max_stack: 9_999 },
                        quantity: white_qty,
                    },
                    F6GrantSpec {
                        sku_id: format!("kr-item-{MM_POWDER_RED_SYS_ID}"),
                        grant: ItemGrant::Stackable { max_stack: 9_999 },
                        quantity: red_qty,
                    },
                ];
                let mut rewards_wire = vec![
                    (MM_POWDER_WHITE_SYS_ID, white_qty),
                    (MM_POWDER_RED_SYS_ID, red_qty),
                ];
                if gold_qty > 0 {
                    grants.push(F6GrantSpec {
                        sku_id: format!("kr-item-{MM_POWDER_GOLD_SYS_ID}"),
                        grant: ItemGrant::Stackable { max_stack: 9_999 },
                        quantity: gold_qty,
                    });
                    rewards_wire.push((MM_POWDER_GOLD_SYS_ID, gold_qty));
                }

                let idem_key = format!("f6-mm-dis-{player_id}-{seq}");
                match store.f6_exchange_items_atomic(
                    player_id, &consumes, 0, &grants, 0, &idem_key, now_utc,
                ) {
                    Ok(_) => {
                        out.push(C4Delivery::packet(
                            player_id,
                            672,
                            encode_magic_market_disassemble_672_tag8(0, &rewards_wire)?,
                        ));
                    }
                    Err(_) => {
                        out.push(C4Delivery::packet(
                            player_id,
                            672,
                            encode_magic_market_disassemble_672_tag8(1, &[])?,
                        ));
                    }
                }
            }
            3 => {
                // Craft (`Production`): validate recipe, atomically consume powders, grant reward.
                let Ok((_tab_mode, prod_id, stuff_group_id)) =
                    decode_magic_market_craft_667_tag3(&inner)
                else {
                    out.push(C4Delivery::packet(
                        player_id,
                        672,
                        encode_magic_market_craft_672_tag11(1, 0, 0, b"")?,
                    ));
                    return Ok(out);
                };
                let Some(recipe) = CRAFT_RECIPES
                    .iter()
                    .find(|r| r.prod_id == prod_id && r.stuff_group_id == stuff_group_id)
                else {
                    out.push(C4Delivery::packet(
                        player_id,
                        672,
                        encode_magic_market_craft_672_tag11(1, 0, 0, b"")?,
                    ));
                    return Ok(out);
                };

                let consumes: Vec<F6ConsumeSpec> = recipe
                    .materials
                    .iter()
                    .map(|&(mat_sys_id, mat_qty)| F6ConsumeSpec {
                        candidate_skus: candidate_skus_for_sys_id(mat_sys_id),
                        quantity: mat_qty,
                    })
                    .collect();
                let grant = if recipe.period_days > 0 {
                    ItemGrant::Timed {
                        duration_seconds: u64::from(recipe.period_days) * 86_400,
                    }
                } else {
                    ItemGrant::Stackable { max_stack: 9_999 }
                };
                let grants = vec![F6GrantSpec {
                    sku_id: format!("kr-item-{}", recipe.reward_sys_item_id),
                    grant,
                    quantity: recipe.reward_qty,
                }];

                let idem_key = format!("f6-mm-craft-{player_id}-{seq}");
                match store.f6_exchange_items_atomic(
                    player_id, &consumes, 0, &grants, 0, &idem_key, now_utc,
                ) {
                    Ok(_) => {
                        let desc_owned: Vec<u8> = if self.english {
                            recipe.desc_en.to_vec()
                        } else {
                            kr_wire::kr00967::text949x::encode(recipe.desc_vi)
                                .unwrap_or_else(|_| recipe.desc_vi.as_bytes().to_vec())
                        };
                        out.push(C4Delivery::packet(
                            player_id,
                            672,
                            encode_magic_market_craft_672_tag11(
                                0,
                                recipe.reward_sys_item_id,
                                recipe.reward_qty,
                                &desc_owned,
                            )?,
                        ));
                    }
                    Err(_) => {
                        out.push(C4Delivery::packet(
                            player_id,
                            672,
                            encode_magic_market_craft_672_tag11(1, 0, 0, b"")?,
                        ));
                    }
                }
            }
            _ => {}
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Admin, Store};
    use kr_wire::kr00967::{
        custom_map::{decode_smart_stream_18, encode_smart_stream_18_raw},
        f6_events::{SeasonalBuffer, SeasonalBufferRoute},
    };
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    fn make_req_667(tag: u32, inner: &[u8]) -> Vec<u8> {
        let stream = encode_smart_stream_18_raw(inner).unwrap();
        SeasonalBuffer {
            tag,
            payload: stream,
        }
        .encode(SeasonalBufferRoute::MagicMarketRequest)
        .unwrap()
    }

    fn decode_reply_672(body: &[u8]) -> (u32, Vec<u8>) {
        let buf = SeasonalBuffer::decode(SeasonalBufferRoute::MagicMarketReply, body).unwrap();
        let inner = decode_smart_stream_18(&buf.payload, 4096).unwrap();
        (buf.tag, inner)
    }

    fn fresh_store_with_player() -> (PathBuf, Store, i64) {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("lanboom-f6-mm-test-{}-{seq}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let db_path = dir.join("mm.sqlite");
        let mut store = Store::open(&db_path).unwrap();
        let admin = Admin {
            actor: "test",
            reason: "seed",
        };
        let p = store
            .create_account(&admin, "mmuser", "MMPlayer", b"StrongPass123", Some(1_000))
            .unwrap();
        (dir, store, p.player_id)
    }

    #[test]
    fn magic_market_open_sends_tables_before_tag0_with_enable_mask() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let (dir, mut store, pid) = fresh_store_with_player();
        let mut engine = F6MagicMarketEngine::with_english(false);
        let req = make_req_667(0, &[0]);
        let replies = engine.handle(&mut store, pid, &req, 1_100).unwrap();
        let tags: Vec<u32> = replies
            .iter()
            .map(|d| {
                assert_eq!(d.opcode, 672);
                decode_reply_672(&d.body).0
            })
            .collect();
        assert_eq!(tags, vec![1, 2, 3, 4, 5, 6, 14, 17, 0]);
        let (_, open_inner) = decode_reply_672(&replies.last().unwrap().body);
        assert_eq!(open_inner, vec![0, 0, 0x04]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn magic_market_disassemble_and_craft_consume_and_persist_atomically() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let (dir, mut store, pid) = fresh_store_with_player();
        let admin = Admin {
            actor: "test",
            reason: "seed",
        };
        // Seed 2 Resolution Tickets (151887) + 1 Fishing Rod (151348).
        store
            .admin_grant_item(
                &admin,
                pid,
                &format!("kr-item-{RESOLUTION_TICKET_SYS_ID}"),
                ItemGrant::Stackable { max_stack: 999 },
                2,
                "seed-ticket",
                Some(1_001),
            )
            .unwrap();
        store
            .admin_grant_item(
                &admin,
                pid,
                "kr-item-151348",
                ItemGrant::Stackable { max_stack: 99 },
                1,
                "seed-rod",
                Some(1_002),
            )
            .unwrap();

        let mut engine = F6MagicMarketEngine::with_english(false);

        // 1) Disassembling an UNOWNED item fails cleanly with zero mutation!
        let mut bad_dis = vec![0u8, 1u8];
        bad_dis.extend_from_slice(&151_349u32.to_le_bytes());
        bad_dis.extend_from_slice(&1u32.to_le_bytes());
        bad_dis.extend_from_slice(&1u32.to_le_bytes());
        let bad_rep = engine
            .handle(&mut store, pid, &make_req_667(2, &bad_dis), 1_010)
            .unwrap();
        let (t, inner) = decode_reply_672(&bad_rep[0].body);
        assert_eq!(t, 8);
        assert_eq!(inner[1], 1); // err_code = 1
        assert_eq!(
            store
                .list_inventory(pid, 1_010)
                .unwrap()
                .iter()
                .find(|i| i.sku_id == format!("kr-item-{RESOLUTION_TICKET_SYS_ID}"))
                .unwrap()
                .quantity,
            2
        );

        // 2) Disassembling OWNED rod (151348) succeeds: consumes 1 ticket + 1 rod, grants 2 White + 1 Red + 1 Gold!
        let mut ok_dis = vec![0u8, 1u8];
        ok_dis.extend_from_slice(&151_348u32.to_le_bytes());
        ok_dis.extend_from_slice(&1u32.to_le_bytes());
        ok_dis.extend_from_slice(&1u32.to_le_bytes());
        let ok_rep = engine
            .handle(&mut store, pid, &make_req_667(2, &ok_dis), 1_020)
            .unwrap();
        let (t, inner) = decode_reply_672(&ok_rep[0].body);
        assert_eq!(t, 8);
        assert_eq!(inner[1], 0); // err_code = 0
        assert_eq!(inner[2], 3); // 3 powder types

        let inv = store.list_inventory(pid, 1_020).unwrap();
        assert!(inv.iter().all(|i| i.sku_id != "kr-item-151348")); // consumed!
        assert_eq!(
            inv.iter()
                .find(|i| i.sku_id == format!("kr-item-{RESOLUTION_TICKET_SYS_ID}"))
                .unwrap()
                .quantity,
            1
        );
        assert_eq!(
            inv.iter()
                .find(|i| i.sku_id == format!("kr-item-{MM_POWDER_WHITE_SYS_ID}"))
                .unwrap()
                .quantity,
            2
        );
        assert_eq!(
            inv.iter()
                .find(|i| i.sku_id == format!("kr-item-{MM_POWDER_RED_SYS_ID}"))
                .unwrap()
                .quantity,
            1
        );

        // 3) Craft Recipe 2 (2 White + 1 Red -> 2x Egg Hammer 150443): succeeds and consumes all White + Red!
        let mut craft_ok = vec![0u8];
        craft_ok.extend_from_slice(&2u32.to_le_bytes());
        craft_ok.extend_from_slice(&2u32.to_le_bytes());
        let rep = engine
            .handle(&mut store, pid, &make_req_667(3, &craft_ok), 1_030)
            .unwrap();
        let (t, inner) = decode_reply_672(&rep[0].body);
        assert_eq!(t, 11);
        assert_eq!(inner[1], 0);
        let reward_id = u32::from_le_bytes(inner[2..6].try_into().unwrap());
        let reward_qty = u32::from_le_bytes(inner[6..10].try_into().unwrap());
        assert_eq!(reward_id, crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID);
        assert_eq!(reward_qty, 2);

        // 4) Crafting Recipe 2 AGAIN fails cleanly because powders are now 0!
        let rep2 = engine
            .handle(&mut store, pid, &make_req_667(3, &craft_ok), 1_040)
            .unwrap();
        let (t2, inner2) = decode_reply_672(&rep2[0].body);
        assert_eq!(t2, 11);
        assert_eq!(inner2[1], 1); // err_code = 1

        // 5) Reopen SQLite from disk and verify true persistence!
        drop(store);
        let reopened = Store::open(&dir.join("mm.sqlite")).unwrap();
        let inv2 = reopened.list_inventory(pid, 1_050).unwrap();
        assert_eq!(
            inv2.iter()
                .find(|i| i.sku_id
                    == format!("kr-item-{}", crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID))
                .unwrap()
                .quantity,
            2
        );
        assert!(
            inv2.iter()
                .all(|i| i.sku_id != format!("kr-item-{MM_POWDER_WHITE_SYS_ID}"))
        );
        assert!(
            inv2.iter()
                .all(|i| i.sku_id != format!("kr-item-{MM_POWDER_RED_SYS_ID}"))
        );
        assert_eq!(
            inv2.iter()
                .find(|i| i.sku_id == format!("kr-item-{MM_POWDER_GOLD_SYS_ID}"))
                .unwrap()
                .quantity,
            1
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
