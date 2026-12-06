//! Full dedicated `HiddenCatch` (`Tìm điểm khác biệt`, `room_mode == 28 | 29 | 31`)
//! room & in-game engine for KR 00967.
#![deny(unsafe_code)]

use kr_wire::kr00967::{
    RoomTeamSelector,
    f2_result175::{RESULT175_OPCODE, RETURN180_OPCODE},
    hidden_catch::{
        HC_BOARD_HEIGHT, HC_BOARD_WIDTH, HC_C2S_CLICK_238, HC_C2S_COIN_CHECK_641,
        HC_C2S_ENTER_SYNC_611, HC_C2S_HINT_231, HC_C2S_ITEM_USE_245, HC_C2S_READY_240,
        HC_C2S_RETURN_ROOM_248, HC_C2S_SETTINGS_239, HC_C2S_SETTINGS_243, HC_C2S_SINGLE_START_246,
        HC_C2S_SINGLE_START_249, HC_C2S_SLOT_TOGGLE_251, HC_C2S_SPACE_CLICK_237,
        HC_C2S_STAGE_ENTER_640, HC_C2S_START_244, HC_C2S_THEME_SELECT_250, HC_S2C_COIN_REPLY_641,
        HC_S2C_COIN_STATUS_634, HC_S2C_CORRECT_HIT_617, HC_S2C_GAME_END_624, HC_S2C_HINT_625,
        HC_S2C_MATCH_PUZZLES_616, HC_S2C_PUZZLE_LIST_615, HC_S2C_PUZZLE_STATE_614,
        HC_S2C_ROOM_INFO_618, HC_S2C_ROUND_BANNER_620, HC_S2C_TIMER_SCORE_627,
        HC_S2C_WRONG_CLICK_619, HcClick238, HcPuzzleState614, HcUpdateSettings243,
        HiddenCatchDiffSpot, HiddenCatchPuzzleDef, HiddenCatchRoomMeta, decode_hint_req_231,
        decode_return_room_248, encode_coin_reply_641, encode_coin_status_634,
        encode_correct_hit_617, encode_hc_rank175, encode_hint_625, encode_puzzle_list_615,
        encode_round_banner_620, encode_timer_score_627, encode_wrong_click_619,
        is_hidden_catch_room_mode,
    },
    return180,
};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::time::{Duration, Instant};

pub const HC_ROUND_DURATION_MS: u32 = 90_000;
pub const HC_HIT_SCORE: u32 = 200;
pub const HC_WIN_LUCCI_REWARD: u64 = 400;
pub const HC_WIN_EXP_REWARD: u64 = 120;

pub type HcPacket = (&'static str, u32, Vec<u8>);

pub fn default_hidden_catch_puzzles() -> Vec<HiddenCatchPuzzleDef> {
    vec![
        HiddenCatchPuzzleDef {
            pak_name: "HCPuzzle01".to_string(),
            diffs: vec![
                HiddenCatchDiffSpot {
                    diff_id: 0,
                    x: 322,
                    y: 129,
                    radius: 36,
                },
                HiddenCatchDiffSpot {
                    diff_id: 1,
                    x: 210,
                    y: 129,
                    radius: 36,
                },
                HiddenCatchDiffSpot {
                    diff_id: 2,
                    x: 100,
                    y: 129,
                    radius: 36,
                },
                HiddenCatchDiffSpot {
                    diff_id: 3,
                    x: 100,
                    y: 270,
                    radius: 36,
                },
                HiddenCatchDiffSpot {
                    diff_id: 4,
                    x: 240,
                    y: 270,
                    radius: 36,
                },
            ],
        },
        HiddenCatchPuzzleDef {
            pak_name: "HCPuzzle02".to_string(),
            diffs: vec![
                HiddenCatchDiffSpot {
                    diff_id: 0,
                    x: 322,
                    y: 129,
                    radius: 36,
                },
                HiddenCatchDiffSpot {
                    diff_id: 1,
                    x: 210,
                    y: 129,
                    radius: 36,
                },
                HiddenCatchDiffSpot {
                    diff_id: 2,
                    x: 100,
                    y: 129,
                    radius: 36,
                },
                HiddenCatchDiffSpot {
                    diff_id: 3,
                    x: 100,
                    y: 270,
                    radius: 36,
                },
                HiddenCatchDiffSpot {
                    diff_id: 4,
                    x: 240,
                    y: 270,
                    radius: 36,
                },
            ],
        },
    ]
}

pub const fn is_hidden_catch_opcode(opcode: u32) -> bool {
    matches!(
        opcode,
        HC_C2S_HINT_231
            | HC_C2S_SPACE_CLICK_237
            | HC_C2S_CLICK_238
            | HC_C2S_SETTINGS_239
            | HC_C2S_READY_240
            | HC_C2S_SETTINGS_243
            | HC_C2S_START_244
            | HC_C2S_ITEM_USE_245
            | HC_C2S_SINGLE_START_246
            | HC_C2S_RETURN_ROOM_248
            | HC_C2S_SINGLE_START_249
            | HC_C2S_THEME_SELECT_250
            | HC_C2S_SLOT_TOGGLE_251
            | HC_C2S_ENTER_SYNC_611
            | HC_C2S_STAGE_ENTER_640
            | HC_C2S_COIN_CHECK_641
    )
}

#[derive(Clone, Debug)]
pub struct HiddenCatchMatch {
    pub round: u64,
    pub puzzle_index: usize,
    pub round_id: u32,
    pub ready_slots: BTreeSet<u8>,
    pub found_diffs: BTreeSet<u8>,
    pub scores_by_slot: BTreeMap<u8, u32>,
    pub hints_used: BTreeMap<u8, u8>,
    pub stamps_count: u32,
    pub started_at: Option<Instant>,
    pub settled: bool,
    pub winner_slot: Option<u8>,
}

#[derive(Clone, Debug)]
pub struct HiddenCatchRoomState {
    pub mode: u8,
    pub meta: HiddenCatchRoomMeta,
    pub puzzles: Vec<HiddenCatchPuzzleDef>,
    pub active_match: Option<HiddenCatchMatch>,
}

impl HiddenCatchRoomState {
    pub fn new(mode: u8, difficulty: u32, theme_id: u32) -> Self {
        Self {
            mode,
            meta: HiddenCatchRoomMeta::for_mode(mode, difficulty, theme_id),
            puzzles: default_hidden_catch_puzzles(),
            active_match: None,
        }
    }

    pub fn waiting_sync_packets(&self) -> io::Result<Vec<HcPacket>> {
        Ok(vec![
            (
                "hc618-room",
                HC_S2C_ROOM_INFO_618,
                self.meta.encode_room_info_618(0, 0)?,
            ),
            (
                "hc615-puzzles",
                HC_S2C_PUZZLE_LIST_615,
                encode_puzzle_list_615(&self.puzzles)?,
            ),
            (
                "hc616-puzzles",
                HC_S2C_MATCH_PUZZLES_616,
                encode_puzzle_list_615(&self.puzzles)?,
            ),
            (
                "hc634-coin",
                HC_S2C_COIN_STATUS_634,
                encode_coin_status_634(1, 50)?,
            ),
        ])
    }

    pub fn begin_match(&mut self, round: u64) {
        self.active_match = Some(HiddenCatchMatch {
            round,
            puzzle_index: 0,
            round_id: 0,
            ready_slots: BTreeSet::new(),
            found_diffs: BTreeSet::new(),
            scores_by_slot: BTreeMap::new(),
            hints_used: BTreeMap::new(),
            stamps_count: 0,
            started_at: None,
            settled: false,
            winner_slot: None,
        });
    }

    pub fn on_waiting_packet(&mut self, opcode: u32, body: &[u8]) -> io::Result<Vec<HcPacket>> {
        match opcode {
            HC_C2S_STAGE_ENTER_640 | HC_C2S_ENTER_SYNC_611 => self.waiting_sync_packets(),
            HC_C2S_COIN_CHECK_641 => Ok(vec![
                (
                    "hc641-coin",
                    HC_S2C_COIN_REPLY_641,
                    encode_coin_reply_641(50)?,
                ),
                (
                    "hc634-coin",
                    HC_S2C_COIN_STATUS_634,
                    encode_coin_status_634(1, 50)?,
                ),
            ]),
            HC_C2S_SETTINGS_239 | HC_C2S_SETTINGS_243 => {
                let upd = HcUpdateSettings243::decode(body)?;
                self.meta.difficulty = upd.difficulty.min(3);
                self.meta.submode = upd.submode.min(3);
                self.meta.flag_a = upd.flag_a;
                self.meta.flag_b = upd.flag_b;
                Ok(vec![(
                    "hc618-room",
                    HC_S2C_ROOM_INFO_618,
                    self.meta.encode_room_info_618(0, 0)?,
                )])
            }
            HC_C2S_THEME_SELECT_250 => {
                if body.len() >= 4 {
                    let theme = kr_wire::read_uint(&body[..4], kr_wire::Width::U32)
                        .map_err(io::Error::other)? as u32;
                    self.meta.theme_id = theme;
                }
                Ok(vec![(
                    "hc618-theme",
                    HC_S2C_ROOM_INFO_618,
                    self.meta.encode_room_info_618(0, 0)?,
                )])
            }
            HC_C2S_SLOT_TOGGLE_251 => Ok(Vec::new()),
            _ => Ok(Vec::new()),
        }
    }

    /// Records `C->S 240` (`HcReady240`) from a player without mutating the room's `Loading99` barrier.
    pub fn record_ready_240(&mut self, actor_slot: u8) {
        if let Some(m) = self.active_match.as_mut() {
            m.ready_slots.insert(actor_slot);
        }
    }

    /// Starts the `HiddenCatch` round once both `Loading99` is armed and all players have sent `C->S 240`.
    pub fn try_start_round(
        &mut self,
        roster_slots_teams: &[(u8, u8)],
        now: Instant,
    ) -> io::Result<Vec<HcPacket>> {
        let Some(m) = self.active_match.as_mut() else {
            return Ok(Vec::new());
        };
        if m.started_at.is_some() || m.ready_slots.len() < roster_slots_teams.len() {
            return Ok(Vec::new());
        }
        m.started_at = Some(now);
        Ok(vec![
            (
                "hc620-start",
                HC_S2C_ROUND_BANNER_620,
                encode_round_banner_620(1)?,
            ),
            (
                "hc627-timer",
                HC_S2C_TIMER_SCORE_627,
                encode_timer_score_627((HC_ROUND_DURATION_MS / 1_000).min(99), 0)?,
            ),
        ])
    }

    /// Handles `C->S 240` (`HcReady240`) once the client enters `Stage 13` and loads the puzzle pack.
    pub fn on_player_ready_240(
        &mut self,
        actor_slot: u8,
        roster_slots_teams: &[(u8, u8)],
        now: Instant,
    ) -> io::Result<Vec<HcPacket>> {
        self.record_ready_240(actor_slot);
        self.try_start_round(roster_slots_teams, now)
    }

    /// Handles Active Item `0x12C` (`300`, `ITEM [Ctrl]`) use (`C->S 127 subtype 0`),
    /// broadcasting `S->C 625(actor_slot)` (`0x71F490 -> 0x668FC0`) so `CGOHiddenCatchBomber`
    /// stamps at `(player_x, player_y)` and emits `C->S 238(round_id, slot, px, py)`.
    pub fn on_stamp_trigger_127(&mut self, actor_slot: u8) -> io::Result<Vec<HcPacket>> {
        let Some(m) = self.active_match.as_ref() else {
            return Ok(Vec::new());
        };
        if m.settled {
            return Ok(Vec::new());
        }
        Ok(vec![(
            "hc625-stamp",
            HC_S2C_HINT_625,
            encode_hint_625(u32::from(actor_slot))?,
        )])
    }

    /// Evaluates a `16B` `C->S 238` spot-the-difference click (`0..381 x 0..436`).
    /// Returns `(broadcast_packets, settled_winner_slot)`.
    pub fn on_click_238(
        &mut self,
        actor_slot: u8,
        body: &[u8],
        roster_slots_teams: &[(u8, u8)],
        selector: RoomTeamSelector,
        now: Instant,
    ) -> io::Result<(Vec<HcPacket>, Option<u8>)> {
        let click = HcClick238::decode(body)?;
        let Some(m) = self.active_match.as_mut() else {
            return Ok((Vec::new(), None));
        };
        if m.settled {
            return Ok((Vec::new(), None));
        }
        m.stamps_count = m.stamps_count.saturating_add(1);
        let puzzle = &self.puzzles[m.puzzle_index % self.puzzles.len()];
        let x = click.x.min(u32::from(HC_BOARD_WIDTH));
        let y = click.y.min(u32::from(HC_BOARD_HEIGHT));

        let hit = puzzle.diffs.iter().find(|spot| {
            if m.found_diffs.contains(&spot.diff_id) {
                return false;
            }
            let dx = i64::from(x) - i64::from(spot.x);
            let dy = i64::from(y) - i64::from(spot.y);
            let r = i64::from(spot.radius);
            dx * dx + dy * dy <= r * r
        });

        let elapsed_ms = m.started_at.map_or(0, |t| {
            now.duration_since(t)
                .as_millis()
                .min(HC_ROUND_DURATION_MS as u128) as u32
        });
        let remain_ms = HC_ROUND_DURATION_MS.saturating_sub(elapsed_ms);

        let mut out = Vec::new();
        if let Some(spot) = hit {
            m.found_diffs.insert(spot.diff_id);
            let score_entry = m.scores_by_slot.entry(actor_slot).or_insert(0);
            *score_entry = score_entry.saturating_add(HC_HIT_SCORE);
            let actor_score = *score_entry;
            let is_clear = m.found_diffs.len() >= puzzle.diffs.len();
            let actor_team = roster_slots_teams
                .iter()
                .find_map(|&(s, t)| (s == actor_slot).then_some(t))
                .unwrap_or(0);

            out.push((
                "hc614-hit",
                HC_S2C_PUZZLE_STATE_614,
                HcPuzzleState614 {
                    slot: u32::from(actor_slot),
                    theme_id: u32::from(spot.x),
                    img_id: u32::from(spot.y),
                    total_diffs: m.puzzle_index as u32,
                    is_hit: 1,
                    flag2: u8::from(is_clear),
                    round_id: m.found_diffs.len() as u32,
                    x: u32::from(spot.x),
                    y: u32::from(spot.y),
                    extra: u32::from(actor_team),
                }
                .encode()?,
            ));
            out.push((
                "hc627-score",
                HC_S2C_TIMER_SCORE_627,
                encode_timer_score_627((remain_ms / 1_000).min(99), actor_score)?,
            ));

            if is_clear {
                out.push((
                    "hc617-stage-clear",
                    HC_S2C_CORRECT_HIT_617,
                    encode_correct_hit_617(u32::from(actor_slot), m.puzzle_index as u32)?,
                ));
                let (end_packets, winner_slot) =
                    Self::build_settlement_packets(m, roster_slots_teams, selector)?;
                out.extend(end_packets);
                return Ok((out, Some(winner_slot)));
            }
            Ok((out, None))
        } else {
            out.push((
                "hc619-miss",
                HC_S2C_WRONG_CLICK_619,
                encode_wrong_click_619(u32::from(actor_slot), click.round_id, x, y)?,
            ));
            Ok((out, None))
        }
    }

    pub fn on_hint_231(&mut self, actor_slot: u8, body: &[u8]) -> io::Result<Vec<HcPacket>> {
        if decode_hint_req_231(body).is_none() {
            return Ok(Vec::new());
        }
        let Some(m) = self.active_match.as_mut() else {
            return Ok(Vec::new());
        };
        if m.settled {
            return Ok(Vec::new());
        }
        let used = m.hints_used.entry(actor_slot).or_insert(0);
        if *used >= 3 {
            return Ok(Vec::new());
        }
        *used += 1;
        Ok(vec![(
            "hc625-hint",
            HC_S2C_HINT_625,
            encode_hint_625(u32::from(actor_slot))?,
        )])
    }

    pub fn on_return_room_248(
        &mut self,
        body: &[u8],
        selector: RoomTeamSelector,
    ) -> io::Result<Vec<HcPacket>> {
        let _flag = decode_return_room_248(body)?;
        self.active_match = None;
        let mut out = vec![("hc180-return", RETURN180_OPCODE, return180(selector as u8)?)];
        out.extend(self.waiting_sync_packets()?);
        Ok(out)
    }

    pub fn poll_timeout(
        &mut self,
        roster_slots_teams: &[(u8, u8)],
        selector: RoomTeamSelector,
        now: Instant,
    ) -> io::Result<Option<(Vec<HcPacket>, u8)>> {
        let Some(m) = self.active_match.as_mut() else {
            return Ok(None);
        };
        if m.settled {
            return Ok(None);
        }
        let Some(started_at) = m.started_at else {
            return Ok(None);
        };
        if now.duration_since(started_at) < Duration::from_millis(u64::from(HC_ROUND_DURATION_MS)) {
            return Ok(None);
        }
        let (packets, winner_slot) =
            Self::build_settlement_packets(m, roster_slots_teams, selector)?;
        Ok(Some((packets, winner_slot)))
    }

    fn build_settlement_packets(
        m: &mut HiddenCatchMatch,
        roster_slots_teams: &[(u8, u8)],
        _selector: RoomTeamSelector,
    ) -> io::Result<(Vec<HcPacket>, u8)> {
        m.settled = true;
        let winner_slot = roster_slots_teams
            .iter()
            .max_by_key(|&&(slot, _)| m.scores_by_slot.get(&slot).copied().unwrap_or(0))
            .map_or(0, |&(slot, _)| slot);
        m.winner_slot = Some(winner_slot);

        let rank175 = encode_hc_rank175(roster_slots_teams, winner_slot)?;

        let packets = vec![
            ("hc624-end", HC_S2C_GAME_END_624, Vec::new()),
            ("hc175-result", RESULT175_OPCODE, rank175),
        ];
        Ok((packets, winner_slot))
    }
}

pub fn is_hidden_catch_start_trigger(mode: Option<u8>, opcode: u32) -> bool {
    mode.is_some_and(is_hidden_catch_room_mode)
        && matches!(
            opcode,
            HC_C2S_START_244 | HC_C2S_SINGLE_START_246 | HC_C2S_SINGLE_START_249 | 104
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiddencatch_engine_runs_ready_hit_miss_hint_and_win_settlement() {
        let mut engine = HiddenCatchRoomState::new(31, 1, 0);
        let waiting = engine.waiting_sync_packets().unwrap();
        assert_eq!(waiting.len(), 4);

        engine.begin_match(1);
        let now = Instant::now();
        let roster = [(0u8, 0u8)];
        let init = engine.on_player_ready_240(0, &roster, now).unwrap();
        assert!(init.iter().any(|&(_, op, _)| op == HC_S2C_ROUND_BANNER_620));
        assert!(init.iter().any(|&(_, op, _)| op == HC_S2C_TIMER_SCORE_627));

        // Miss click at (5, 5)
        let miss_click = HcClick238 {
            round_id: 0,
            slot: 0,
            x: 5,
            y: 5,
        }
        .encode()
        .unwrap();
        let (miss_out, miss_win) = engine
            .on_click_238(0, &miss_click, &roster, RoomTeamSelector::Free, now)
            .unwrap();
        assert!(miss_win.is_none());
        assert_eq!(miss_out[0].1, HC_S2C_WRONG_CLICK_619);

        // Hit all 5 differences on HCPuzzle01!
        let coords = [(322, 129), (210, 129), (100, 129), (100, 270), (240, 270)];
        let mut final_win = None;
        let mut final_packets = Vec::new();
        for (x, y) in coords {
            let body = HcClick238 {
                round_id: 0,
                slot: 0,
                x,
                y,
            }
            .encode()
            .unwrap();
            let (pkts, win) = engine
                .on_click_238(0, &body, &roster, RoomTeamSelector::Free, now)
                .unwrap();
            assert!(pkts.iter().any(|&(_, op, _)| op == HC_S2C_PUZZLE_STATE_614));
            if win.is_some() {
                assert!(pkts.iter().any(|&(_, op, _)| op == HC_S2C_CORRECT_HIT_617));
                final_win = win;
                final_packets = pkts;
            }
        }
        assert_eq!(final_win, Some(0));
        assert!(
            final_packets
                .iter()
                .any(|&(_, op, _)| op == HC_S2C_GAME_END_624)
        );
        assert!(
            final_packets
                .iter()
                .any(|&(_, op, _)| op == RESULT175_OPCODE)
        );

        // Return to waiting room via C->S 248
        let ret = engine
            .on_return_room_248(&[0x5a], RoomTeamSelector::Free)
            .unwrap();
        assert!(ret.iter().any(|&(_, op, _)| op == RETURN180_OPCODE));
    }
}
