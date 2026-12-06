//! KR 00967 `HiddenCatch` (`Tìm điểm khác biệt`, `room_mode == 28 | 29 | 31`) wire codecs.
//!
//! Covers:
//! - `CCreateHiddenCatchDlg` (`0x774930`, `0x774D00`, `0x775180`): `14B` room metadata tail on `S->C 86` (`25B`) & `S->C 87` (`21B`)
//! - `CHiddenCatchWaitingRoomStage` (`0x6E54D0`) / `CHiddenCatchSingleWaitingStage` (`0x778180`):
//!   `C->S 640, 611, 641, 243, 246, 249, 250, 251` <-> `S->C 618, 615, 634, 641`
//! - `CHiddenCatchGameStageNew` (`0x71BD00`):
//!   `C->S 240, 238, 231(sub 0), 248` <-> `S->C 614, 617, 619, 620, 624, 625, 627`
use super::{decode_bytes, encode_bytes, put, uint};
use crate::Width;
use std::io;

pub const HC_MODE_NORMAL: u8 = 28;
pub const HC_MODE_COMPETITION: u8 = 29;
pub const HC_MODE_SINGLE: u8 = 31;

pub const HC_COIN_SYS_ID: u32 = 151_211;
pub const HC_BOARD_WIDTH: u16 = 381;
pub const HC_BOARD_HEIGHT: u16 = 436;

pub const HC_STAGE_WAITING_ROOM: u8 = 12;
pub const HC_STAGE_IN_GAME: u8 = 13;

// Client -> Server opcodes
pub const HC_C2S_HINT_231: u32 = 231;
pub const HC_C2S_SPACE_CLICK_237: u32 = 237;
pub const HC_C2S_CLICK_238: u32 = 238;
pub const HC_C2S_SETTINGS_239: u32 = 239;
pub const HC_C2S_READY_240: u32 = 240;
pub const HC_C2S_SETTINGS_243: u32 = 243;
pub const HC_C2S_START_244: u32 = 244;
pub const HC_C2S_ITEM_USE_245: u32 = 245;
pub const HC_C2S_SINGLE_START_246: u32 = 246;
pub const HC_C2S_RETURN_ROOM_248: u32 = 248;
pub const HC_C2S_SINGLE_START_249: u32 = 249;
pub const HC_C2S_THEME_SELECT_250: u32 = 250;
pub const HC_C2S_SLOT_TOGGLE_251: u32 = 251;
pub const HC_C2S_ENTER_SYNC_611: u32 = 611;
pub const HC_C2S_STAGE_ENTER_640: u32 = 640;
pub const HC_C2S_COIN_CHECK_641: u32 = 641;

// Server -> Client opcodes
pub const HC_S2C_PUZZLE_STATE_614: u32 = 614;
pub const HC_S2C_PUZZLE_LIST_615: u32 = 615;
pub const HC_S2C_MATCH_PUZZLES_616: u32 = 616;
pub const HC_S2C_CORRECT_HIT_617: u32 = 617;
pub const HC_S2C_ROOM_INFO_618: u32 = 618;
pub const HC_S2C_WRONG_CLICK_619: u32 = 619;
pub const HC_S2C_ROUND_BANNER_620: u32 = 620;
pub const HC_S2C_GAME_END_624: u32 = 624;
pub const HC_S2C_HINT_625: u32 = 625;
pub const HC_S2C_TIMER_SCORE_627: u32 = 627;
pub const HC_S2C_COIN_STATUS_634: u32 = 634;
pub const HC_S2C_COIN_REPLY_641: u32 = 641;

pub const fn is_hidden_catch_room_mode(mode: u8) -> bool {
    matches!(mode, HC_MODE_NORMAL | HC_MODE_COMPETITION | HC_MODE_SINGLE)
}

pub const fn hc_submode_for_room_mode(mode: u8) -> u32 {
    match mode {
        HC_MODE_COMPETITION => 1,
        HC_MODE_SINGLE => 3,
        _ => 0,
    }
}

/// `14B` metadata read by `0x775180` on `S->C 86` / `S->C 87` and `0x6FB2C0` on `S->C 618`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HiddenCatchRoomMeta {
    pub difficulty: u32,
    pub submode: u32,
    pub flag_a: u8,
    pub flag_b: u8,
    pub theme_id: u32,
}

impl HiddenCatchRoomMeta {
    pub fn for_mode(mode: u8, difficulty: u32, theme_id: u32) -> Self {
        Self {
            difficulty: difficulty.min(3),
            submode: hc_submode_for_room_mode(mode),
            flag_a: 0,
            flag_b: u8::from(mode == HC_MODE_SINGLE),
            theme_id,
        }
    }

    pub fn encode_14b(self) -> io::Result<Vec<u8>> {
        let mut out = put(u64::from(self.difficulty), Width::U32)?;
        out.extend(put(u64::from(self.submode), Width::U32)?);
        out.extend(put(u64::from(self.flag_a), Width::U8)?);
        out.extend(put(u64::from(self.flag_b), Width::U8)?);
        out.extend(put(u64::from(self.theme_id), Width::U32)?);
        Ok(out)
    }

    /// `S->C 618` (`0x6FB2C0`, `22B`): `14B` metadata + `u32 extra_a` + `u32 extra_b`.
    pub fn encode_room_info_618(self, extra_a: u32, extra_b: u32) -> io::Result<Vec<u8>> {
        let mut out = self.encode_14b()?;
        out.extend(put(u64::from(extra_a), Width::U32)?);
        out.extend(put(u64::from(extra_b), Width::U32)?);
        Ok(out)
    }
}

/// Appends the mandatory `0x775180` `14B` HiddenCatch tail onto `11B` `S->C 86` (`25B` total).
pub fn create86_hidden_catch(base_11b: &[u8], meta: HiddenCatchRoomMeta) -> io::Result<Vec<u8>> {
    if base_11b.len() != 11 {
        return Err(io::Error::other("unsupported create86 base length"));
    }
    let mut out = base_11b.to_vec();
    out.extend(meta.encode_14b()?);
    Ok(out)
}

/// Appends the mandatory `0x775180` `14B` HiddenCatch tail onto `7B` `S->C 87` (`21B` total).
pub fn join87_hidden_catch(base_7b: &[u8], meta: HiddenCatchRoomMeta) -> io::Result<Vec<u8>> {
    if base_7b.len() != 7 {
        return Err(io::Error::other("unsupported join87 base length"));
    }
    let mut out = base_7b.to_vec();
    out.extend(meta.encode_14b()?);
    Ok(out)
}

/// Extracts `(difficulty, theme_id)` from `CCreateHiddenCatchDlg` `C->S 81` (`0x774C5B..0x774C99`).
pub fn create81_hidden_catch_params(mut body: &[u8]) -> io::Result<(u32, u32)> {
    let _title = super::room_string(&mut body)?;
    let _password = super::room_string(&mut body)?;
    if body.len() != 52 {
        return Err(io::Error::other("unsupported create81 tail length"));
    }
    let difficulty = uint(&body[4..8], Width::U32)? as u32;
    let theme_id = uint(&body[12..16], Width::U32)? as u32;
    Ok((difficulty.min(3), theme_id))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HiddenCatchDiffSpot {
    pub diff_id: u8,
    pub x: u16,
    pub y: u16,
    pub radius: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HiddenCatchPuzzleDef {
    pub pak_name: String,
    pub diffs: Vec<HiddenCatchDiffSpot>,
}

/// Encodes `S->C 615` (`0x6DBED0`): `u32 stream_len` + `encode_bytes(CISmartStream)`
/// containing `u32 puzzle_count`, then `puzzle_count * (str32 pak_name, u8 diff_count, diff_count * (u8 id, u16 x, u16 y))`.
pub fn encode_puzzle_list_615(puzzles: &[HiddenCatchPuzzleDef]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::new();
    inner.extend_from_slice(&(puzzles.len() as u32).to_le_bytes());
    for puzzle in puzzles {
        let name_bytes = puzzle.pak_name.as_bytes();
        inner.extend_from_slice(&(name_bytes.len() as u32).to_le_bytes());
        inner.extend_from_slice(name_bytes);
        let diff_count = u8::try_from(puzzle.diffs.len()).map_err(io::Error::other)?;
        inner.push(diff_count);
        for d in &puzzle.diffs {
            inner.push(d.diff_id);
            inner.extend_from_slice(&d.x.to_le_bytes());
            inner.extend_from_slice(&d.y.to_le_bytes());
        }
    }
    let mut stream = Vec::with_capacity(6 + inner.len());
    stream.push(0x18);
    let payload_len = u32::try_from(inner.len() + 1).map_err(io::Error::other)?;
    stream.extend_from_slice(&payload_len.to_le_bytes());
    stream.push(0);
    stream.extend_from_slice(&inner);

    let mut out = put(stream.len() as u64, Width::U32)?;
    out.extend(encode_bytes(&stream)?);
    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HcUpdateSettings243 {
    pub difficulty: u32,
    pub submode: u32,
    pub flag_a: u8,
    pub flag_b: u8,
}

impl HcUpdateSettings243 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.len() < 10 {
            return Err(io::Error::other("unsupported HcUpdateSettings243 size"));
        }
        Ok(Self {
            difficulty: uint(&body[..4], Width::U32)? as u32,
            submode: uint(&body[4..8], Width::U32)? as u32,
            flag_a: uint(&body[8..9], Width::U8)? as u8,
            flag_b: uint(&body[9..10], Width::U8)? as u8,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HcClick238 {
    pub round_id: u32,
    pub slot: u32,
    pub x: u32,
    pub y: u32,
}

impl HcClick238 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.len() != 16 {
            return Err(io::Error::other("unsupported HcClick238 size"));
        }
        Ok(Self {
            round_id: uint(&body[..4], Width::U32)? as u32,
            slot: uint(&body[4..8], Width::U32)? as u32,
            x: uint(&body[8..12], Width::U32)? as u32,
            y: uint(&body[12..16], Width::U32)? as u32,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = put(u64::from(self.round_id), Width::U32)?;
        out.extend(put(u64::from(self.slot), Width::U32)?);
        out.extend(put(u64::from(self.x), Width::U32)?);
        out.extend(put(u64::from(self.y), Width::U32)?);
        Ok(out)
    }
}

/// `C->S 231` (`sub == 0`, `6B` @ `0x7219A0`): `u16(0), u32 slot` Hint request.
pub fn decode_hint_req_231(body: &[u8]) -> Option<u32> {
    if body.len() != 6 || uint(&body[..2], Width::U16).ok()? != 0 {
        return None;
    }
    Some(uint(&body[2..6], Width::U32).ok()? as u32)
}

/// `C->S 248` (`1B`): `u8 continue_flag` after `HiddenCatch` settlement.
pub fn decode_return_room_248(body: &[u8]) -> io::Result<u8> {
    if body.is_empty() {
        return Ok(0);
    }
    Ok(uint(&body[..1], Width::U8)? as u8)
}

/// `S->C 614` (`0x71E1C0`, `34B`): Puzzle init / state update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HcPuzzleState614 {
    pub slot: u32,
    pub theme_id: u32,
    pub img_id: u32,
    pub total_diffs: u32,
    pub is_hit: u8,
    pub flag2: u8,
    pub round_id: u32,
    pub x: u32,
    pub y: u32,
    pub extra: u32,
}

impl HcPuzzleState614 {
    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = put(u64::from(self.slot), Width::U32)?;
        out.extend(put(u64::from(self.theme_id), Width::U32)?);
        out.extend(put(u64::from(self.img_id), Width::U32)?);
        out.extend(put(u64::from(self.total_diffs), Width::U32)?);
        out.extend(put(u64::from(self.is_hit), Width::U8)?);
        out.extend(put(u64::from(self.flag2), Width::U8)?);
        out.extend(put(u64::from(self.round_id), Width::U32)?);
        out.extend(put(u64::from(self.x), Width::U32)?);
        out.extend(put(u64::from(self.y), Width::U32)?);
        out.extend(put(u64::from(self.extra), Width::U32)?);
        Ok(out)
    }
}

/// `S->C 617` (`0x71F2E0`, `8B`): Correct difference hit (`HC_Check` circle).
pub fn encode_correct_hit_617(actor_slot: u32, diff_index: u32) -> io::Result<Vec<u8>> {
    let mut out = put(u64::from(actor_slot), Width::U32)?;
    out.extend(put(u64::from(diff_index), Width::U32)?);
    Ok(out)
}

/// `S->C 619` (`0x71C8E0`, `16B`): Wrong click (`HC_X` penalty).
pub fn encode_wrong_click_619(
    actor_slot: u32,
    round_id: u32,
    x: u32,
    y: u32,
) -> io::Result<Vec<u8>> {
    let mut out = put(u64::from(actor_slot), Width::U32)?;
    out.extend(put(u64::from(round_id), Width::U32)?);
    out.extend(put(u64::from(x), Width::U32)?);
    out.extend(put(u64::from(y), Width::U32)?);
    Ok(out)
}

/// `S->C 625` (`0x71F490`, `4B`): Hint zoom on unfound difference.
pub fn encode_hint_625(actor_slot: u32) -> io::Result<Vec<u8>> {
    put(u64::from(actor_slot), Width::U32)
}

/// `S->C 627` (`0x71CBFC`, `8B`): Timer & score sync.
pub fn encode_timer_score_627(remain_ms: u32, score: u32) -> io::Result<Vec<u8>> {
    let mut out = put(u64::from(remain_ms), Width::U32)?;
    out.extend(put(u64::from(score), Width::U32)?);
    Ok(out)
}

/// `S->C 620` (`1B`): Round start/transition banner (`1` = start).
pub fn encode_round_banner_620(kind: u8) -> io::Result<Vec<u8>> {
    put(u64::from(kind), Width::U8)
}

/// `S->C 634` (`2B`): Arcade coin status (`ok = 1, remain = 50`).
pub fn encode_coin_status_634(ok: u8, remain: u8) -> io::Result<Vec<u8>> {
    let mut out = put(u64::from(ok), Width::U8)?;
    out.extend(put(u64::from(remain), Width::U8)?);
    Ok(out)
}

/// `S->C 641` (`4B`): Coin check reply.
pub fn encode_coin_reply_641(coins: u32) -> io::Result<Vec<u8>> {
    put(u64::from(coins), Width::U32)
}

pub fn decode_puzzle_list_615_count(body: &[u8]) -> io::Result<u32> {
    if body.len() < 10 {
        return Err(io::Error::other("truncated 615"));
    }
    let slen = uint(&body[..4], Width::U32)? as usize;
    let stream = decode_bytes(&body[4..4 + slen])?;
    if stream[0] != 0x18 || stream[5] != 0 {
        return Err(io::Error::other("invalid 615 CISmartStream"));
    }
    Ok(u32::from_le_bytes(stream[6..10].try_into().unwrap()))
}

/// `S->C 196` (`7B`): No-tile-drop `Play196` (`sub_kind = 3` -> `0xE73C09` in `0xE73760`),
/// enabling `[stage + 0x6220]` in `CHiddenCatchGameStageNew` without touching `15x13` bomb tiles.
pub fn encode_hc_play196() -> io::Result<Vec<u8>> {
    let mut out = put(3, Width::U8)?;
    out.extend(put(0, Width::U32)?);
    out.extend(put(0, Width::U16)?);
    Ok(out)
}

/// `S->C 175` (`CISmartStream` `0x18`, `131B` active slot rows compatible with
/// `patch_rank175_progression` for both 1P solo `mode=31` and 2P+ `mode=28/29`).
pub fn encode_hc_rank175(roster_slots_teams: &[(u8, u8)], winner_slot: u8) -> io::Result<Vec<u8>> {
    let mut active_slots = std::collections::BTreeSet::new();
    for &(slot, _) in roster_slots_teams {
        if slot < 16 {
            active_slots.insert(slot);
        }
    }
    let mut inner = vec![0u8; 16];
    inner[9] = 255;
    for slot in 0..16u8 {
        if active_slots.contains(&slot) {
            let mut row = vec![0u8; 131];
            row[0] = 1;
            row[5] = if slot == winner_slot { 1 } else { 2 };
            inner.extend(row);
        } else {
            inner.push(0);
        }
    }
    let mut stream = vec![24u8];
    stream.extend_from_slice(&((inner.len() + 1) as u32).to_le_bytes());
    stream.push(0);
    stream.extend(inner);
    let mut out = put(stream.len() as u64, Width::U32)?;
    out.extend(encode_bytes(&stream)?);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiddencatch_create86_and_join87_append_14b_meta_and_615_encodes_puzzles() {
        let meta = HiddenCatchRoomMeta::for_mode(HC_MODE_SINGLE, 1, 0);
        let c86 = create86_hidden_catch(&[0x5a; 11], meta).unwrap();
        assert_eq!(c86.len(), 25);
        let j87 = join87_hidden_catch(&[0x5a; 7], meta).unwrap();
        assert_eq!(j87.len(), 21);
        let r618 = meta.encode_room_info_618(0, 0).unwrap();
        assert_eq!(r618.len(), 22);

        let puzzles = vec![HiddenCatchPuzzleDef {
            pak_name: "HCPuzzle01".to_string(),
            diffs: vec![
                HiddenCatchDiffSpot {
                    diff_id: 0,
                    x: 80,
                    y: 90,
                    radius: 28,
                },
                HiddenCatchDiffSpot {
                    diff_id: 1,
                    x: 220,
                    y: 180,
                    radius: 28,
                },
            ],
        }];
        let b615 = encode_puzzle_list_615(&puzzles).unwrap();
        assert_eq!(decode_puzzle_list_615_count(&b615).unwrap(), 1);
    }

    #[test]
    fn hiddencatch_238_614_617_619_exact_byte_sizes() {
        let click = HcClick238 {
            round_id: 0,
            slot: 0,
            x: 82,
            y: 91,
        };
        let encoded_click = click.encode().unwrap();
        assert_eq!(encoded_click.len(), 16);
        assert_eq!(HcClick238::decode(&encoded_click).unwrap(), click);

        let p614 = HcPuzzleState614 {
            slot: 0,
            theme_id: 0,
            img_id: 0,
            total_diffs: 5,
            is_hit: 0,
            flag2: 0,
            round_id: 0,
            x: 0,
            y: 0,
            extra: 0,
        }
        .encode()
        .unwrap();
        assert_eq!(p614.len(), 34);
        assert_eq!(encode_correct_hit_617(0, 2).unwrap().len(), 8);
        assert_eq!(encode_wrong_click_619(0, 0, 12, 34).unwrap().len(), 16);
        assert_eq!(encode_hint_625(0).unwrap().len(), 4);
        assert_eq!(encode_timer_score_627(60_000, 100).unwrap().len(), 8);
    }
}
