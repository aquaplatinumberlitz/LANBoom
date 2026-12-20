//! F6-11 Minigames Engine (`LuckyCard`, `CAMarble`, `Bingo`) backed by SQLite migration `0018`.
//!
//! All wire formats match `kr-full.exe` (`docs/f6/re-minigames.md`) with 0 bytes `.exe` patch:
//! - `LuckyCard` (`CLuckyCardSelectDlg`): `S->C 584` offer at match end -> `C->S 216` pick.
//! - `CAMarble` (`CCAMarbleGameDlg`): `S->C 277`/`273`/`274` `"CAMarble2.luc"` + `C->S 733` actions.
//! - `Bingo` (`CBingGoRewarDlgImgBack`): `S->C 32 case 16` popup + persistent 5x5 SQLite card.

#![deny(unsafe_code)]

use crate::{
    accounts::{Admin, F6CaMarbleStateRow, ItemGrant, Store},
    f5_choco_router::C4Delivery,
};
use kr_wire::kr00967::{
    f6_events::{
        CaMarbleRequest733, LuckyCardOfferWire, LuckyCardPickRequest216, QuestEntry48,
        QuestTableRow277, encode_bingo_reward_popup_32, encode_lucky_card_offer_584,
        encode_quest_list_273, encode_quest_update_274,
    },
    lucci135, wire_lucci_u32,
};
use serde::{Deserialize, Serialize};
use std::io;

pub const CAMARBLE_QUEST_ID: u32 = 201;
pub const CAMARBLE_SCRIPT_NAME: &[u8] = b"CAMarble2.luc";

const MINIGAME_ADMIN: Admin<'static> = Admin {
    actor: "f6-minigames",
    reason: "f6-11-minigame-reward",
};

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct StoredLuckyCard {
    reward_type: u16,
    item_sys_id: u32,
    qty_or_amount: u32,
    period_or_extra: u32,
}

impl From<LuckyCardOfferWire> for StoredLuckyCard {
    fn from(c: LuckyCardOfferWire) -> Self {
        Self {
            reward_type: c.reward_type,
            item_sys_id: c.item_sys_id,
            qty_or_amount: c.qty_or_amount,
            period_or_extra: c.period_or_extra,
        }
    }
}

#[derive(Default)]
pub struct F6MinigamesEngine {
    english: bool,
    roll_nonce: u64,
}

impl F6MinigamesEngine {
    pub fn with_english(english: bool) -> Self {
        Self {
            english,
            roll_nonce: 0,
        }
    }

    pub fn camarble_table_row() -> QuestTableRow277 {
        QuestTableRow277 {
            quest_id: CAMARBLE_QUEST_ID,
            script_name: CAMARBLE_SCRIPT_NAME.to_vec(),
            flag: 1,
        }
    }

    pub fn camarble_quest_entry(row: &F6CaMarbleStateRow) -> QuestEntry48 {
        // `CCAMarbleGameDlg::sub_C49230` decodes `steps[2]` as 6 decimal digits:
        // - 1 / 10 / 100: slot 0 / 1 / 2 already claimed (`ĐÃ NHẬN` stamp)
        // - 1000 / 10000 / 100000: slot 0 / 1 / 2 button (`8002`/`8003`/`8004`) enabled to claim!
        let mut dec_flags = 0u32;
        if (row.reward_flags & 1) != 0 {
            dec_flags += 1;
        } else if row.stars >= 1 {
            dec_flags += 1_000;
        }
        if (row.reward_flags & 2) != 0 {
            dec_flags += 10;
        } else if row.stars >= 3 {
            dec_flags += 10_000;
        }
        if (row.reward_flags & 4) != 0 {
            dec_flags += 100;
        } else if row.lap_count >= 1 {
            dec_flags += 100_000;
        }
        QuestEntry48 {
            quest_id: CAMARBLE_QUEST_ID,
            steps: [
                row.last_dice.clamp(1, 6),
                row.lap_count
                    .saturating_mul(100)
                    .saturating_add(row.tile_pos.clamp(1, 22)),
                dec_flags,
                row.dice_left,
                row.stars.min(999),
                0,
            ],
            state: 1,
            reward_lucci: 0,
            reward_exp: 0,
            reward_item_id: 0,
            is_new: 0,
            is_repeat: 0,
        }
    }

    /// Build `S->C 273` carrying only `"CAMarble2.luc"` so Lobby toolbar button `6037`
    /// (`Quest/Marble_GlobalBar_Bt.bmp`) lights up immediately without any modal popup.
    pub fn camarble_lobby_sync_273(
        &self,
        store: &mut Store,
        player_id: i64,
        now_utc: i64,
    ) -> io::Result<C4Delivery> {
        let row = store
            .f6_camarble_load_or_init(player_id, 0, now_utc)
            .map_err(|e| io::Error::other(format!("camarble init failed: {e:?}")))?;
        let entry = Self::camarble_quest_entry(&row);
        let body = encode_quest_list_273(
            0,
            CAMARBLE_QUEST_ID,
            &[entry],
            &[(CAMARBLE_QUEST_ID, CAMARBLE_SCRIPT_NAME)],
        )?;
        Ok(C4Delivery::packet(player_id, 273, body))
    }

    /// Handle `C->S 733` (`CaMarbleRequest733`) from `CCAMarbleGameDlg`.
    pub fn handle_camarble_733(
        &mut self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let req = CaMarbleRequest733::decode(body)?;
        let board_id = req.board_id.min(2);
        let mut out = Vec::new();
        match req.action {
            1 => {
                // Open/sync dialog (`sub_C473D0 -> sub_C4A230(1)`)
                let row = store
                    .f6_camarble_load_or_init(player_id, board_id, now_utc)
                    .map_err(|e| io::Error::other(format!("camarble sync failed: {e:?}")))?;
                let entry = Self::camarble_quest_entry(&row);
                out.push(C4Delivery::packet(
                    player_id,
                    274,
                    encode_quest_update_274(req.player_idx.min(1), &[entry])?,
                ));
            }
            0 => {
                // Roll Dice (`Button 8000` @ `(580, 327)`)
                let cur = store
                    .f6_camarble_load_or_init(player_id, board_id, now_utc)
                    .map_err(|e| io::Error::other(format!("camarble load failed: {e:?}")))?;
                self.roll_nonce = self.roll_nonce.wrapping_add(1);
                let hash = (player_id as u64)
                    .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                    .wrapping_add(now_utc as u64)
                    .wrapping_add(u64::from(cur.tile_pos) * 31)
                    .wrapping_add(self.roll_nonce * 17);
                let dice = ((hash % 6) as u32) + 1;
                let dest_tile = ((cur.tile_pos + dice - 1) % 22) + 1;
                let (lucci_reward, item_reward) = if dest_tile.is_multiple_of(2) {
                    (1_000i64, Some(("kr-item-50001", 3u32)))
                } else {
                    (1_500i64, Some(("kr-item-150443", 1u32)))
                };
                match store
                    .f6_camarble_roll_atomic(
                        player_id,
                        board_id,
                        dice,
                        lucci_reward,
                        item_reward,
                        now_utc,
                    )
                    .map_err(|e| io::Error::other(format!("camarble roll failed: {e:?}")))?
                {
                    Some((updated, new_lucci)) => {
                        let entry = Self::camarble_quest_entry(&updated);
                        out.push(C4Delivery::packet(
                            player_id,
                            274,
                            encode_quest_update_274(req.player_idx.min(1), &[entry])?,
                        ));
                        let wire_bal = wire_lucci_u32(new_lucci)?;
                        out.push(C4Delivery::packet(player_id, 135, lucci135(0, wire_bal)?));
                    }
                    None => {
                        let entry = Self::camarble_quest_entry(&cur);
                        out.push(C4Delivery::packet(
                            player_id,
                            274,
                            encode_quest_update_274(req.player_idx.min(1), &[entry])?,
                        ));
                    }
                }
            }
            2..=4 => {
                // Claim Milestone (`Button 8002/8003/8004`)
                let slot_idx = req.action - 2;
                let (lucci_reward, item_reward) = match slot_idx {
                    0 => (2_500i64, Some(("kr-item-50001", 5u32))),
                    1 => (5_000i64, Some(("kr-item-150443", 2u32))),
                    _ => (10_000i64, Some(("kr-item-151821", 3u32))),
                };
                match store
                    .f6_camarble_claim_milestone_atomic(
                        player_id,
                        board_id,
                        slot_idx,
                        lucci_reward,
                        item_reward,
                        now_utc,
                    )
                    .map_err(|e| io::Error::other(format!("camarble milestone failed: {e:?}")))?
                {
                    Some((updated, new_lucci)) => {
                        let entry = Self::camarble_quest_entry(&updated);
                        out.push(C4Delivery::packet(
                            player_id,
                            274,
                            encode_quest_update_274(req.player_idx.min(1), &[entry])?,
                        ));
                        let wire_bal = wire_lucci_u32(new_lucci)?;
                        out.push(C4Delivery::packet(player_id, 135, lucci135(0, wire_bal)?));
                    }
                    None => {
                        let cur = store
                            .f6_camarble_load_or_init(player_id, board_id, now_utc)
                            .map_err(|e| {
                                io::Error::other(format!("camarble load failed: {e:?}"))
                            })?;
                        let entry = Self::camarble_quest_entry(&cur);
                        out.push(C4Delivery::packet(
                            player_id,
                            274,
                            encode_quest_update_274(req.player_idx.min(1), &[entry])?,
                        ));
                    }
                }
            }
            _ => {}
        }
        Ok(out)
    }

    /// F6-11A: Create a fresh 3-card post-match LuckyCard offer in SQLite and encode `S->C 584`.
    pub fn create_lucky_card_offer(
        &mut self,
        store: &mut Store,
        player_id: i64,
        round_tag: i64,
        now_utc: i64,
    ) -> io::Result<C4Delivery> {
        let cards = [
            LuckyCardOfferWire {
                reward_type: 1, // Lucci
                item_sys_id: 150_443,
                qty_or_amount: 1_500,
                period_or_extra: 0,
            },
            LuckyCardOfferWire {
                reward_type: 2, // Count Item: Moi cam x10
                item_sys_id: 151_350,
                qty_or_amount: 10,
                period_or_extra: 0,
            },
            LuckyCardOfferWire {
                reward_type: 2, // Count Item: Bua dap trung x2
                item_sys_id: 150_443,
                qty_or_amount: 2,
                period_or_extra: 0,
            },
        ];
        let stored: Vec<StoredLuckyCard> =
            cards.iter().copied().map(StoredLuckyCard::from).collect();
        let cards_json = serde_json::to_string(&stored)
            .map_err(|e| io::Error::other(format!("luckycard json: {e}")))?;
        let _offer_id = store
            .f6_luckycard_create_offer(player_id, round_tag, &cards_json, now_utc)
            .map_err(|e| io::Error::other(format!("luckycard create: {e:?}")))?;
        Ok(C4Delivery::packet(
            player_id,
            584,
            encode_lucky_card_offer_584(0, &cards)?,
        ))
    }

    /// F6-11A: Handle `C->S 216` (`LuckyCardPickRequest216`), claiming atomically with anti-dupe.
    pub fn handle_lucky_card_216(
        &mut self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let req = LuckyCardPickRequest216::decode(body)?;
        let card_idx = req.card_idx.min(2);
        let Some((offer_id, cards_json)) = store
            .f6_luckycard_claim_latest(player_id, card_idx, now_utc)
            .map_err(|e| io::Error::other(format!("luckycard claim: {e:?}")))?
        else {
            return Ok(Vec::new());
        };
        let cards: Vec<StoredLuckyCard> = serde_json::from_str(&cards_json).unwrap_or_default();
        let Some(&chosen) = cards.get(usize::from(card_idx)) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        let key = format!("f6-lc-{player_id}-{offer_id}");
        match chosen.reward_type {
            1 => {
                if let Ok(receipt) = store.admin_grant_lucci(
                    &MINIGAME_ADMIN,
                    player_id,
                    i64::from(chosen.qty_or_amount.max(1)),
                    &key,
                    Some(now_utc),
                ) {
                    let wire_bal = wire_lucci_u32(receipt.profile.lucci)?;
                    out.push(C4Delivery::packet(player_id, 135, lucci135(0, wire_bal)?));
                }
            }
            2 | 3 | 7 | 11 => {
                let sku = format!("kr-item-{}", chosen.item_sys_id);
                let qty = chosen.qty_or_amount.clamp(1, 99);
                let grant = if chosen.reward_type == 7 {
                    ItemGrant::Permanent
                } else {
                    ItemGrant::Stackable { max_stack: 9999 }
                };
                let _ = store.admin_grant_item(
                    &MINIGAME_ADMIN,
                    player_id,
                    &sku,
                    grant,
                    qty,
                    &key,
                    Some(now_utc),
                );
            }
            _ => {}
        }
        Ok(out)
    }

    /// F6-11C: Execute an atomic Bingo draw and return native `S->C 32 case 16` popup + `S->C 135`.
    pub fn handle_bingo_draw(
        &mut self,
        store: &mut Store,
        player_id: i64,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        self.roll_nonce = self.roll_nonce.wrapping_add(1);
        let seed = (player_id as u64)
            .wrapping_mul(0x517C_C1B7_2722_0A95)
            .wrapping_add(now_utc as u64)
            .wrapping_add(self.roll_nonce * 29);
        let encode_text = |s: &str| -> Vec<u8> {
            kr_wire::kr00967::text949x::encode(s).unwrap_or_else(|_| {
                s.chars()
                    .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
                    .collect()
            })
        };
        let mut out = Vec::new();
        match store
            .f6_bingo_draw_atomic(player_id, seed, now_utc)
            .map_err(|e| io::Error::other(format!("bingo draw: {e:?}")))?
        {
            Some(receipt) => {
                let (title, desc) = if self.english {
                    let t = format!(
                        "BINGO #{}\r\n({} draws left)",
                        receipt.drawn_number, receipt.state.draws_left
                    );
                    let d = if receipt.newly_completed_lines > 0 {
                        format!(
                            "Line +{}! +{} Lucci",
                            receipt.newly_completed_lines, receipt.lucci_reward
                        )
                    } else {
                        format!("+{} Lucci, Hammer x1", receipt.lucci_reward)
                    };
                    (t, d)
                } else {
                    let t = format!(
                        "BINGO SỐ {}!\r\n(Còn {} lượt)",
                        receipt.drawn_number, receipt.state.draws_left
                    );
                    let d = if receipt.newly_completed_lines > 0 {
                        format!(
                            "Đủ {} hàng! +{} Vàng",
                            receipt.newly_completed_lines, receipt.lucci_reward
                        )
                    } else {
                        format!("+{} Vàng + Búa x1", receipt.lucci_reward)
                    };
                    (t, d)
                };
                out.push(C4Delivery::packet(
                    player_id,
                    32,
                    encode_bingo_reward_popup_32(
                        receipt.drawn_number,
                        &encode_text(&title),
                        &encode_text(&desc),
                        [receipt.reward_sys_item_id, 0, 0],
                    )?,
                ));
                let wire_bal = wire_lucci_u32(receipt.new_lucci)?;
                out.push(C4Delivery::packet(player_id, 135, lucci135(0, wire_bal)?));
            }
            None => {
                let (title, desc) = if self.english {
                    (
                        "BINGO\r\nNo draws left!".to_owned(),
                        "Play a match for +1 draw".to_owned(),
                    )
                } else {
                    (
                        "BINGO\r\nHết lượt rút!".to_owned(),
                        "Chơi trận nhận +1 lượt".to_owned(),
                    )
                };
                out.push(C4Delivery::packet(
                    player_id,
                    32,
                    encode_bingo_reward_popup_32(
                        0,
                        &encode_text(&title),
                        &encode_text(&desc),
                        [0, 0, 0],
                    )?,
                ));
            }
        }
        Ok(out)
    }

    /// Award `+1` CAMarble dice and `+1` Bingo draw when a player completes a match.
    pub fn on_match_completed(
        &mut self,
        store: &mut Store,
        player_id: i64,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let updated = store
            .f6_camarble_add_dice(player_id, 0, 1, now_utc)
            .map_err(|e| io::Error::other(format!("camarble add dice: {e:?}")))?;
        let _ = store.f6_bingo_add_draws(player_id, 1, now_utc);
        let entry = Self::camarble_quest_entry(&updated);
        Ok(vec![C4Delivery::packet(
            player_id,
            274,
            encode_quest_update_274(0, &[entry])?,
        )])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::TEST_SERIAL;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    const NOW: i64 = 1_798_761_600;

    fn fresh_store() -> (std::path::PathBuf, Store, i64) {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("f6-minigames-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).expect("mkdir");
        let mut store = Store::open(&dir.join("accounts.sqlite")).expect("open");
        let player = store
            .create_account(
                &MINIGAME_ADMIN,
                "mgplayer",
                "MgPlayer",
                b"test-only-password",
                Some(NOW),
            )
            .expect("create player");
        (dir, store, player.player_id)
    }

    #[test]
    fn f6_11_luckycard_camarble_bingo_atomic_and_relogin_persist() {
        let _serial = TEST_SERIAL.lock().unwrap();
        let (dir, mut store, pid) = fresh_store();
        let mut engine = F6MinigamesEngine::with_english(false);

        // 1. CAMarble: init (5 dice) -> roll -> milestone 0 -> double-claim rejected
        let sync = engine
            .camarble_lobby_sync_273(&mut store, pid, NOW)
            .expect("sync");
        assert_eq!(sync.opcode, 273);

        let roll_req = CaMarbleRequest733 {
            board_id: 0,
            action: 0,
            player_idx: 0,
        }
        .encode()
        .unwrap();
        let rolled = engine
            .handle_camarble_733(&mut store, pid, &roll_req, NOW + 1)
            .expect("roll");
        assert_eq!(
            rolled.iter().map(|d| d.opcode).collect::<Vec<_>>(),
            vec![274, 135]
        );
        let st_after_roll = store.f6_camarble_load_or_init(pid, 0, NOW + 2).unwrap();
        assert_eq!(st_after_roll.dice_left, 4);
        assert!(st_after_roll.tile_pos > 1);

        let claim0 = CaMarbleRequest733 {
            board_id: 0,
            action: 2,
            player_idx: 0,
        }
        .encode()
        .unwrap();
        let c1 = engine
            .handle_camarble_733(&mut store, pid, &claim0, NOW + 3)
            .expect("claim0");
        assert_eq!(
            c1.iter().map(|d| d.opcode).collect::<Vec<_>>(),
            vec![274, 135]
        );
        // Duplicate claim does NOT grant Lucci again
        let c2 = engine
            .handle_camarble_733(&mut store, pid, &claim0, NOW + 4)
            .expect("claim0 dup");
        assert_eq!(c2.iter().map(|d| d.opcode).collect::<Vec<_>>(), vec![274]);

        // 2. Bingo: draw 1 -> S->C 32 + 135 -> draws_left 5 -> 4
        let b1 = engine
            .handle_bingo_draw(&mut store, pid, NOW + 5)
            .expect("bingo");
        assert_eq!(
            b1.iter().map(|d| d.opcode).collect::<Vec<_>>(),
            vec![32, 135]
        );
        let b_state = store.f6_bingo_load_or_init(pid, NOW + 6).unwrap();
        assert_eq!(b_state.draws_left, 4);
        assert_ne!(b_state.drawn_mask, 0);

        // 3. LuckyCard: create offer (S->C 584) -> pick card 0 (Lucci +1500) -> duplicate pick ignored
        let offer = engine
            .create_lucky_card_offer(&mut store, pid, 77, NOW + 7)
            .expect("offer");
        assert_eq!(offer.opcode, 584);
        let pick0 = LuckyCardPickRequest216 {
            player_idx: 0,
            card_idx: 0,
        }
        .encode()
        .unwrap();
        let picked = engine
            .handle_lucky_card_216(&mut store, pid, &pick0, NOW + 8)
            .expect("pick0");
        assert_eq!(
            picked.iter().map(|d| d.opcode).collect::<Vec<_>>(),
            vec![135]
        );
        let dup_pick = engine
            .handle_lucky_card_216(&mut store, pid, &pick0, NOW + 9)
            .expect("dup pick");
        assert!(dup_pick.is_empty());

        // 4. Match completion awards +1 dice & +1 Bingo draw
        let match_done = engine
            .on_match_completed(&mut store, pid, NOW + 10)
            .expect("match done");
        assert_eq!(
            match_done.iter().map(|d| d.opcode).collect::<Vec<_>>(),
            vec![274]
        );

        // 5. Reopen SQLite (simulating relogin/server restart) & verify all 3 persisted
        drop(store);
        let mut reopened = Store::open_existing(&dir.join("accounts.sqlite")).expect("reopen");
        let marble2 = reopened.f6_camarble_load_or_init(pid, 0, NOW + 20).unwrap();
        assert_eq!(marble2.dice_left, 5); // 5 - 1 roll + 1 match reward
        assert_eq!(marble2.reward_flags, 1);
        assert_eq!(marble2.tile_pos, st_after_roll.tile_pos);

        let bingo2 = reopened.f6_bingo_load_or_init(pid, NOW + 20).unwrap();
        assert_eq!(bingo2.draws_left, 5); // 5 - 1 draw + 1 match reward
        assert_eq!(bingo2.drawn_mask, b_state.drawn_mask);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
