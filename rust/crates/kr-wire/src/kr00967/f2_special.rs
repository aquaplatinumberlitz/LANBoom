//! KR 00967 Wave 3B + Wave 4 wire codecs for:
//! - Captain Mode (`room_mode == 12`, `CGOCaptainBomber` `C->S 219`, `S->C 204/205`)
//! - 17 `B2` Special Maps in-round sync (`212`, `357`, `154/155`, `206..208`, `354`, `369`)
//! - Polite `CA Hero` / Lua quest trigger guard (`C->S 44`)
//! - Multi-channel `S->C 14` (`channel_list`), `C->S 5` (`channel_select`), `S->C 7` (`redirect`)
//! - Plaza Pond Fishing (`CFishingMan` `C->S 664 tag 0..2` <-> `S->C 651 tag 0..8`)
use super::{decode_bytes, encode_bytes, put, uint};
use crate::Width;
use std::io;

pub const CAPTAIN_ROOM_MODE: u8 = 12;
pub const AIBATTLE_S1_ROOM_MODE: u8 = 16;
pub const AIBATTLE_S2_ROOM_MODE: u8 = 33;
pub const TUTORIAL_ROOM_MODE: u8 = 15;

/// Valid Captain (`BomberAttr`) character IDs unlocked with `max_power <= 9`.
pub const CAPTAIN_CHARACTER_IDS: &[u16] = &[
    4000, 4001, 4002, 4003, 4004, 4005, 4007, 4008, 4009, 4010, 4011, 4012, 4013, 4014, 4015, 4016,
    4017, 4020, 4021, 4022, 4023, 4024, 4027, 4028,
];

pub fn is_captain_character(character: u16) -> bool {
    CAPTAIN_CHARACTER_IDS.contains(&character)
}

/// Maps a regular `BomberAttr` character selector (`0..=28`) to its crowned Captain
/// `BomberAttr` (`4000..=4028`), falling back to `4000` (Captain Bazzi) for unmapped IDs.
pub fn captain_character_for_base(base: u16) -> u16 {
    if is_captain_character(base) {
        return base;
    }
    let candidate = 4000u16.saturating_add(base % 100);
    if is_captain_character(candidate) {
        candidate
    } else {
        4000
    }
}

/// `CGOCaptainBomber` (`0xB77121` kill `13B` / `0xE6FB80` hit `17B`) `C->S 219`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptainEvent219 {
    /// `sub == 1` (`13B`): `u8(1), u32 victim_slot, u32 killer_slot, u32 tick`
    Kill {
        sub: u8,
        victim_slot: u32,
        killer_slot: u32,
        tick: u32,
    },
    /// `sub != 1` (`17B`): `u8 sub, u32 victim_slot, u32 attacker_slot, u32 hp_remain, u32 tick`
    Hit {
        sub: u8,
        victim_slot: u32,
        attacker_slot: u32,
        hp_remain: u32,
        tick: u32,
    },
}

impl CaptainEvent219 {
    pub const OPCODE: u32 = 219;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        match body.len() {
            13 => Ok(Self::Kill {
                sub: uint(&body[..1], Width::U8)? as u8,
                victim_slot: uint(&body[1..5], Width::U32)? as u32,
                killer_slot: uint(&body[5..9], Width::U32)? as u32,
                tick: uint(&body[9..13], Width::U32)? as u32,
            }),
            17 => Ok(Self::Hit {
                sub: uint(&body[..1], Width::U8)? as u8,
                victim_slot: uint(&body[1..5], Width::U32)? as u32,
                attacker_slot: uint(&body[5..9], Width::U32)? as u32,
                hp_remain: uint(&body[9..13], Width::U32)? as u32,
                tick: uint(&body[13..17], Width::U32)? as u32,
            }),
            _ => Err(io::Error::other("unsupported CaptainEvent219 size")),
        }
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        match self {
            Self::Kill {
                sub,
                victim_slot,
                killer_slot,
                tick,
            } => {
                out.extend(put(u64::from(sub), Width::U8)?);
                out.extend(put(u64::from(victim_slot), Width::U32)?);
                out.extend(put(u64::from(killer_slot), Width::U32)?);
                out.extend(put(u64::from(tick), Width::U32)?);
            }
            Self::Hit {
                sub,
                victim_slot,
                attacker_slot,
                hp_remain,
                tick,
            } => {
                out.extend(put(u64::from(sub), Width::U8)?);
                out.extend(put(u64::from(victim_slot), Width::U32)?);
                out.extend(put(u64::from(attacker_slot), Width::U32)?);
                out.extend(put(u64::from(hp_remain), Width::U32)?);
                out.extend(put(u64::from(tick), Width::U32)?);
            }
        }
        Ok(out)
    }
}

/// `S->C 204` (`3B`): `u16 entity_or_slot, u8 state` (Captain / AI entity state).
pub fn encode_entity_state204(slot: u16, state: u8) -> io::Result<Vec<u8>> {
    let mut out = put(u64::from(slot), Width::U16)?;
    out.extend(put(u64::from(state), Width::U8)?);
    Ok(out)
}

/// `S->C 205` (`10B`): `u16 entity_or_slot, u32 hp, u32 max_hp`.
pub fn encode_entity_hp205(slot: u16, hp: u32, max_hp: u32) -> io::Result<Vec<u8>> {
    let mut out = put(u64::from(slot), Width::U16)?;
    out.extend(put(u64::from(hp), Width::U32)?);
    out.extend(put(u64::from(max_hp), Width::U32)?);
    Ok(out)
}

/// `C->S 154` (`Bula` capture/pickup) & `C->S 155` (`Bula` hit/drop) permissive decoders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulaAction {
    pub slot: u8,
    pub target: u32,
}

impl BulaAction {
    pub const CAPTURE_OPCODE: u32 = 154;
    pub const HIT_OPCODE: u32 = 155;

    pub fn decode_permissive(body: &[u8]) -> io::Result<Self> {
        match body.len() {
            1 => Ok(Self {
                slot: uint(body, Width::U8)? as u8,
                target: 0,
            }),
            2 => Ok(Self {
                slot: uint(&body[..1], Width::U8)? as u8,
                target: uint(&body[1..2], Width::U8)? as u32,
            }),
            5 => Ok(Self {
                slot: uint(&body[..1], Width::U8)? as u8,
                target: uint(&body[1..5], Width::U32)? as u32,
            }),
            8 => Ok(Self {
                slot: (uint(&body[..4], Width::U32)? as u32).min(255) as u8,
                target: uint(&body[4..8], Width::U32)? as u32,
            }),
            _ if body.len() >= 4 => Ok(Self {
                slot: (uint(&body[..4], Width::U32)? as u32).min(255) as u8,
                target: 0,
            }),
            _ => Err(io::Error::other("unsupported BulaAction size")),
        }
    }
}

/// `S->C 207` (`Bula` owner sync, `2B`: `u8 owner_slot, u8 state`) & `S->C 208` (`9B`: `u8 sub, u32 red, u32 blue`).
pub fn encode_bula_owner207(owner_slot: u8, state: u8) -> io::Result<Vec<u8>> {
    let mut out = put(u64::from(owner_slot), Width::U8)?;
    out.extend(put(u64::from(state), Width::U8)?);
    Ok(out)
}

pub fn encode_bula_score208(red_score: u32, blue_score: u32) -> io::Result<Vec<u8>> {
    let mut out = put(1, Width::U8)?;
    out.extend(put(u64::from(red_score), Width::U32)?);
    out.extend(put(u64::from(blue_score), Width::U32)?);
    Ok(out)
}

/// `S->C 369` (`CatchTail` chain sync: `u8 leader_slot, u8 tail_slot`).
pub fn encode_catch_tail369(leader_slot: u8, tail_slot: u8) -> io::Result<Vec<u8>> {
    let mut out = put(u64::from(leader_slot), Width::U8)?;
    out.extend(put(u64::from(tail_slot), Width::U8)?);
    Ok(out)
}

/// `S->C 351 sub 4` (`0x6396E0` -> `0x639C40`): paints floor cells `(x, y)` in `Coloring01`
/// (`u16(4), u32 slot, u32 color (0=Red, 1=Blue), u32 count, count × (u32 x, u32 y)`).
pub fn encode_coloring_paint351_sub4(
    slot: u32,
    color: u32,
    cells: &[(u16, u16)],
) -> io::Result<Vec<u8>> {
    let mut out = put(4, Width::U16)?;
    out.extend(put(u64::from(slot), Width::U32)?);
    out.extend(put(u64::from(color), Width::U32)?);
    out.extend(put(cells.len() as u64, Width::U32)?);
    for &(x, y) in cells {
        out.extend(put(u64::from(x), Width::U32)?);
        out.extend(put(u64::from(y), Width::U32)?);
    }
    Ok(out)
}

/// `S->C 351 sub 5` (`0x639800`): live `Coloring01` scoreboard (`u16(5), u32 red_tiles, u32 blue_tiles`).
pub fn encode_coloring_scores351_sub5(red_tiles: u32, blue_tiles: u32) -> io::Result<Vec<u8>> {
    let mut out = put(5, Width::U16)?;
    out.extend(put(u64::from(red_tiles), Width::U32)?);
    out.extend(put(u64::from(blue_tiles), Width::U32)?);
    Ok(out)
}

/// `C->S 44` (`0x2C`, `13B` @ `0xFC3360`): Lua quest/dialog trigger (`CA Hero` / Tutorial).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LuaQuestTrigger44 {
    pub trigger_id: u32,
    pub arg1: u32,
    pub arg2: u32,
    pub flag: u8,
}

impl LuaQuestTrigger44 {
    pub const OPCODE: u32 = 44;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.len() != 13 {
            return Err(io::Error::other("unsupported LuaQuestTrigger44 size"));
        }
        Ok(Self {
            trigger_id: uint(&body[..4], Width::U32)? as u32,
            arg1: uint(&body[4..8], Width::U32)? as u32,
            arg2: uint(&body[8..12], Width::U32)? as u32,
            flag: uint(&body[12..13], Width::U8)? as u8,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = put(u64::from(self.trigger_id), Width::U32)?;
        out.extend(put(u64::from(self.arg1), Width::U32)?);
        out.extend(put(u64::from(self.arg2), Width::U32)?);
        out.extend(put(u64::from(self.flag), Width::U8)?);
        Ok(out)
    }
}

// =========================================================================
// Channel Directory (`S->C 14`), Channel Select (`C->S 5`), Redirect (`S->C 7`)
// =========================================================================

pub const CHANNEL_SELECT_OPCODE: u32 = 5;
pub const CHANNEL_REDIRECT_OPCODE: u32 = 7;
pub const CHANNEL_LIST_OPCODE: u32 = 14;
pub const CHANNEL_STATUS_OPCODE: u32 = 16;

pub const CHANNEL_KIND_FREE: u8 = 0;
pub const CHANNEL_KIND_BEGINNER: u8 = 1;
/// KR-00967 `CChannelMoveDlg` (`0x0056BCD3` case 1, Row 1 Col 2 `Xếp hạng`) channel group kind.
/// On KR builds (`0x0056B757`), `CChannelMoveDlg` omits `case 9` (`0x50`) and enables `Xếp hạng`
/// when `S->C 14` advertises `0x33` (or `0x2C..=0x46`); selecting it sends `C->S 5` `extra = 0x33`.
pub const CHANNEL_KIND_RANKED_GROUP: u8 = 0x33;
pub const CHANNEL_KIND_CA_JJANG: u8 = 0x50;
pub const CHANNEL_KIND_NO_ITEM: u8 = 0x6C;
/// KR-00967 `CChannelSelectStage` (`0x0056BCB0` case 2) & `CLobbyStage` (`0x00DAE310` `== 128`)
/// Exchange (`Phòng Giao Dịch` / `CExchangeLobbyStrategy` -> `CExchangeStage` Stage 16).
pub const CHANNEL_KIND_EXCHANGE: u8 = 0x80;
pub const CHANNEL_KIND_HIDDEN_CATCH: u8 = 0xC8;
pub const CHANNEL_KIND_HERO_FORBIDDEN: u8 = 0x82;
pub const DEFAULT_CHANNEL_GROUP_TYPE: u8 = 10;

pub const LOBBY_TYPE_SQUARE_PLAZA: u32 = 0;
pub const LOBBY_TYPE_CLASSIC: u32 = 1;
pub const LOBBY_TYPE_WITH_SQUARE_UI: u32 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelEntrySpec {
    pub name_949x: Vec<u8>,
    pub capacity: u32,
    pub channel_kind: u8,
    pub group_type: u8,
    pub lobby_type: u32,
}

impl ChannelEntrySpec {
    pub fn write_inner(&self, out: &mut Vec<u8>) -> io::Result<()> {
        if self.channel_kind == CHANNEL_KIND_HERO_FORBIDDEN {
            return Err(io::Error::other(
                "CA Hero channel_kind 0x82 is strictly forbidden",
            ));
        }
        if self.name_949x.is_empty() || self.name_949x.len() > 64 {
            return Err(io::Error::other("invalid channel name length"));
        }
        out.extend_from_slice(&(self.name_949x.len() as u32).to_le_bytes());
        out.extend_from_slice(&self.name_949x);
        out.extend_from_slice(&self.capacity.to_le_bytes());
        out.push(self.channel_kind);
        out.push(self.group_type);
        out.extend_from_slice(&[1, 0, 10, 0, 10]);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&720u16.to_le_bytes());
        out.extend_from_slice(&[0, 100, 0, 0]);
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&self.lobby_type.to_le_bytes());
        Ok(())
    }
}

/// Encodes `S->C 14` (`0x13A1DE0`) matching `channel2_001.ssd`.
pub fn encode_channel_list14(entries: &[ChannelEntrySpec]) -> io::Result<Vec<u8>> {
    if entries.is_empty() || entries.len() > 64 {
        return Err(io::Error::other("unsupported channel list count"));
    }
    let mut inner = Vec::new();
    inner.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for entry in entries {
        entry.write_inner(&mut inner)?;
    }
    let mut stream = Vec::with_capacity(6 + inner.len());
    stream.push(0x18);
    let inner_len = u32::try_from(inner.len() + 1).map_err(io::Error::other)?;
    stream.extend_from_slice(&inner_len.to_le_bytes());
    stream.push(0);
    stream.extend_from_slice(&inner);

    let mut body = put(1, Width::U8)?;
    body.extend(put(stream.len() as u64, Width::U32)?);
    body.extend(encode_bytes(&stream)?);
    Ok(body)
}

/// Encodes `S->C 16` (`0x13A3060`) live channel occupancy & online status (`1u32` = online)
/// so `CanEnterChannel` (`0xD7F4D0`) enables every channel group in `ChannelMoveDlg`.
pub fn encode_channel_status16(count: u16, user_count_each: i16) -> io::Result<Vec<u8>> {
    if count == 0 || count > 64 {
        return Err(io::Error::other("unsupported channel status count"));
    }
    let mut inner = Vec::with_capacity(2 + usize::from(count) * 6);
    inner.extend_from_slice(&count.to_le_bytes());
    for _ in 0..count {
        inner.extend_from_slice(&user_count_each.to_le_bytes());
        inner.extend_from_slice(&1u32.to_le_bytes());
    }
    let mut stream = Vec::with_capacity(6 + inner.len());
    stream.push(0x18);
    let inner_len = u32::try_from(inner.len() + 1).map_err(io::Error::other)?;
    stream.extend_from_slice(&inner_len.to_le_bytes());
    stream.push(0);
    stream.extend_from_slice(&inner);

    let mut body = put(stream.len() as u64, Width::U32)?;
    body.extend(encode_bytes(&stream)?);
    Ok(body)
}

/// Encodes `S->C 273` (`0xD693FB` / `0x940290` -> `0xD72FD0`) for in-bounds `user_idx = 1`
/// with valid empty quest/script streams.
///
/// Using `slot = 2` previously caused `CChannelSelectDlg::OnPacket` (`0x940290`) -> `sub_D7FF40`
/// -> `sub_12C0630(2)` -> `sub_12BB900` to read out-of-bounds past `CUserQuestMan`'s 2-slot
/// `CUserQuestLog[2]` array (`0x12C0360`) whenever `CAMarble2.luc` was active, faulting at
/// `0x012BB978`. Using in-bounds `slot = 1` with a full empty `S->C 273` body preserves slot 0
/// in 1P mode (`1 >= local_count`), parses cleanly in 2P mode (`1 < local_count`), and sets
/// `[0x54EAE0() + 0x4E] = 1` (`0x55B5D0(1)`) to unblock `RequestChannelMove` (`C->S 5`).
pub fn encode_lobby_quest_sync273() -> io::Result<Vec<u8>> {
    super::f6_events::encode_quest_list_273(1, 0, &[], &[])
}

/// `C->S 5` (`9B` mode=2 @ `0xD4E0BD`): `u8 group_type, u32 sub_idx, u32 extra`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelSelect5 {
    pub group_type: u8,
    pub sub_idx: u32,
    pub extra: u32,
}

impl ChannelSelect5 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.len() != 9 {
            return Err(io::Error::other("unsupported ChannelSelect5 size"));
        }
        Ok(Self {
            group_type: uint(&body[..1], Width::U8)? as u8,
            sub_idx: uint(&body[1..5], Width::U32)? as u32,
            extra: uint(&body[5..9], Width::U32)? as u32,
        })
    }
}

/// Projects `group_type` and `sub_idx` into the `14B` `S->C 7` (`0xD5882C`) redirect body
/// while preserving `ip` and `port` at `template[6..14]`.
pub fn redirect7_with_sub_idx(
    template: &[u8],
    group_type: u8,
    sub_idx: u32,
) -> io::Result<Vec<u8>> {
    if template.len() != 14 {
        return Err(io::Error::other("unsupported redirect7 template size"));
    }
    let mut out = put(1, Width::U8)?;
    out.extend(put(u64::from(group_type), Width::U8)?);
    out.extend(put(u64::from(sub_idx), Width::U32)?);
    out.extend_from_slice(&template[6..14]);
    Ok(out)
}

/// Extracts `u32 sub_idx` from the 15-byte tail (`tail[2..6]`, written at `0x13AE8AC`)
/// of a `C->S 6` (`ChannelBind`, `36..=85B`) payload.
pub fn channel_bind6_sub_idx(body: &[u8]) -> Option<u32> {
    if !(36..=85).contains(&body.len()) {
        return None;
    }
    let tail = body.get(body.len() - 15..)?;
    uint(&tail[2..6], Width::U32).ok().map(|v| v as u32)
}

/// Projects `sub_idx` (`[16..20]`) and `channel_kind` (`[20]`) into the `37B` `S->C 17`
/// (`0x840470` / `0xD82020`) channel-enter body while preserving all remaining bytes.
pub fn channel_enter17_for_spec(
    template: &[u8],
    sub_idx: u32,
    channel_kind: u8,
) -> io::Result<Vec<u8>> {
    if channel_kind == CHANNEL_KIND_HERO_FORBIDDEN {
        return Err(io::Error::other(
            "CA Hero channel_kind 0x82 is strictly forbidden",
        ));
    }
    if template.len() != 37 {
        return Err(io::Error::other("unsupported channel17 template size"));
    }
    let mut out = template.to_vec();
    out[16..20].copy_from_slice(&put(u64::from(sub_idx), Width::U32)?);
    out[20..21].copy_from_slice(&put(u64::from(channel_kind), Width::U8)?);
    Ok(out)
}

// =========================================================================
// Plaza Pond Fishing (`CFishingMan` `C->S 664` <-> `S->C 651`)
// =========================================================================

pub const FISHING_REQ_OPCODE: u32 = 664;
pub const FISHING_EVT_OPCODE: u32 = 651;

pub const FISHING_BASIC_ROD_SYS_ID: u32 = 151_348;
pub const FISHING_PASTE_BAIT_SYS_ID: u32 = 151_350;
pub const FISHING_DEFAULT_FISH_SYS_ID: u32 = 979;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FishingReq664 {
    /// `tag == 0` (`36B` native `0x5E3195`: `u32(0), u32 slot, u32 rod_id, u32 bait_id, i32 px, i32 py, u32 dir, i32 cork_x, i32 cork_y`;
    /// also accepts `21B` compact synthetic form).
    Start {
        slot: u32,
        rod_sys_id: u32,
        bait_sys_id: u32,
        player_x: i32,
        player_y: i32,
        dir: u32,
        cork_x: i32,
        cork_y: i32,
    },
    /// `tag == 1` (`8B` native `0x5E1FF4`: `u32(1), u32 slot`; or `5B` compact): Cancel cast.
    CancelCast { slot: u32 },
    /// `tag == 2` (`8B` native `0x5E329E`: `u32(2), u32 slot`): Pull rod on fish bite!
    PullRod { slot: u32 },
    /// `tag == 4` (`8B` native `0x5EC13E`: `u32(4), u32 page`): Fishing ranking/board query.
    BoardQuery { page: u32 },
}

impl FishingReq664 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.len() < 4 {
            return Err(io::Error::other("FishingReq664 missing tag"));
        }
        let tag = uint(&body[..4], Width::U32)? as u32;
        match tag {
            0 if body.len() >= 36 => Ok(Self::Start {
                slot: uint(&body[4..8], Width::U32)? as u32,
                rod_sys_id: uint(&body[8..12], Width::U32)? as u32,
                bait_sys_id: uint(&body[12..16], Width::U32)? as u32,
                player_x: uint(&body[16..20], Width::U32)? as u32 as i32,
                player_y: uint(&body[20..24], Width::U32)? as u32 as i32,
                dir: uint(&body[24..28], Width::U32)? as u32,
                cork_x: uint(&body[28..32], Width::U32)? as u32 as i32,
                cork_y: uint(&body[32..36], Width::U32)? as u32 as i32,
            }),
            0 if body.len() >= 21 => {
                let dir = u32::from(uint(&body[4..5], Width::U8)? as u8);
                let x_px = uint(&body[5..9], Width::U32)? as u32 as i32;
                let y_px = uint(&body[9..13], Width::U32)? as u32 as i32;
                Ok(Self::Start {
                    slot: 0,
                    rod_sys_id: uint(&body[13..17], Width::U32)? as u32,
                    bait_sys_id: uint(&body[17..21], Width::U32)? as u32,
                    player_x: x_px,
                    player_y: y_px,
                    dir,
                    cork_x: x_px,
                    cork_y: y_px,
                })
            }
            1 => {
                let slot = if body.len() >= 8 {
                    uint(&body[4..8], Width::U32)? as u32
                } else if body.len() >= 5 {
                    u32::from(uint(&body[4..5], Width::U8)? as u8)
                } else {
                    0
                };
                Ok(Self::CancelCast { slot })
            }
            2 => {
                let slot = if body.len() >= 8 {
                    uint(&body[4..8], Width::U32)? as u32
                } else {
                    0
                };
                Ok(Self::PullRod { slot })
            }
            4 => {
                let page = if body.len() >= 8 {
                    uint(&body[4..8], Width::U32)? as u32
                } else {
                    0
                };
                Ok(Self::BoardQuery { page })
            }
            _ => Err(io::Error::other("unsupported FishingReq664 tag")),
        }
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        match self {
            Self::Start {
                slot,
                rod_sys_id,
                bait_sys_id,
                player_x,
                player_y,
                dir,
                cork_x,
                cork_y,
            } => {
                out.extend(put(0, Width::U32)?);
                out.extend(put(u64::from(slot), Width::U32)?);
                out.extend(put(u64::from(rod_sys_id), Width::U32)?);
                out.extend(put(u64::from(bait_sys_id), Width::U32)?);
                out.extend(put(u64::from(player_x as u32), Width::U32)?);
                out.extend(put(u64::from(player_y as u32), Width::U32)?);
                out.extend(put(u64::from(dir), Width::U32)?);
                out.extend(put(u64::from(cork_x as u32), Width::U32)?);
                out.extend(put(u64::from(cork_y as u32), Width::U32)?);
            }
            Self::CancelCast { slot } => {
                out.extend(put(1, Width::U32)?);
                out.extend(put(u64::from(slot), Width::U32)?);
            }
            Self::PullRod { slot } => {
                out.extend(put(2, Width::U32)?);
                out.extend(put(u64::from(slot), Width::U32)?);
            }
            Self::BoardQuery { page } => {
                out.extend(put(4, Width::U32)?);
                out.extend(put(u64::from(page), Width::U32)?);
            }
        }
        Ok(out)
    }
}

/// `S->C 651` (`0x5E1B40`, jump table `0x5E1C80`) Plaza Pond Fishing server events:
/// - `tag 0` -> `0x5E2380` (idle/AFK stop notice, `0B`)
/// - `tag 1` -> `0x5E24B0` (clear catch result, `0B`)
/// - `tag 2` -> `0x5E2920` (stop local player fishing, `0B`)
/// - `tag 3` -> `0x5E2970` (catch fail / miss, `u32 fail_code, u8 auto_restart`)
/// - `tag 4` -> `0x5E2CA0` (`SpawnCast`: `blob32` wrapping `35B` `CISmartStream`)
/// - `tag 5` -> `0x5E2D30` (remote actor fishing pose: `u32 slot, u32 pose_state`)
/// - `tag 6` -> `0x5E2E00` (peer overhead catch icon: `u32 slot, u32 fish_sys_id, u32 extra`)
/// - `tag 7` -> `0x5E2F60` (`FishBite`: `u8 bite_state`, `0` = active bite + splash)
/// - `tag 8` -> `0x5E24F0` (`FishCaught`: `u32 fish_sys_id, u32 reward_kind, u32 size_units, u32 extra, u8 auto_continue`)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FishingEvt651 {
    /// `tag == 0` (`0x5E2380`): `u32(0)` idle/AFK stop notice.
    IdleStopNotice,
    /// `tag == 1` (`0x5E24B0`): `u32(1)` clear previous catch result.
    ClearCatchResult,
    /// `tag == 2` (`0x5E2920`): `u32(2)` stop local player fishing cleanly (`0B` body).
    Cancel,
    /// `tag == 3` (`0x5E2970`): `u32(3), u32 fail_code, u8 auto_restart`
    CatchFail { fail_code: u32, auto_restart: u8 },
    /// `tag == 4` (`0x5E2CA0` -> `0x51C9E0` -> `0x5E2050`):
    /// `u32(4)` + `blob32` wrapping `35B` `CISmartStream` (`6B` hdr + `29B` inner payload:
    /// `u32 slot, u32 rod_id, u32 bait_id, u32 bait_remain, i32 cork_x, i32 cork_y, u32 dir, u8 state`).
    SpawnCast {
        slot: u32,
        rod_sys_id: u32,
        bait_sys_id: u32,
        bait_remain: u32,
        cork_x: i32,
        cork_y: i32,
        dir: u32,
        state: u8,
    },
    /// `tag == 5` (`0x5E2D30`): `u32(5), u32 slot, u32 pose_state`
    RemotePose { slot: u32, pose_state: u32 },
    /// `tag == 6` (`0x5E2E00`): `u32(6), u32 slot, u32 fish_sys_id, u32 extra`
    PeerCatchEffect {
        slot: u32,
        fish_sys_id: u32,
        extra: u32,
    },
    /// `tag == 7` (`0x5E2F60`): `u32(7), u8 bite_state` (`0` = active bite + splash!)
    FishBite { bite_state: u8 },
    /// `tag == 8` (`0x5E24F0`): `u32(8), u32 fish_sys_id, u32 reward_kind, u32 size_units, u32 extra, u8 auto_continue`
    FishCaught {
        fish_sys_id: u32,
        reward_kind: u32,
        size_units: u32,
        extra: u32,
        auto_continue: u8,
    },
}

impl FishingEvt651 {
    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        match self {
            Self::IdleStopNotice => {
                out.extend(put(0, Width::U32)?);
            }
            Self::ClearCatchResult => {
                out.extend(put(1, Width::U32)?);
            }
            Self::Cancel => {
                out.extend(put(2, Width::U32)?);
            }
            Self::CatchFail {
                fail_code,
                auto_restart,
            } => {
                out.extend(put(3, Width::U32)?);
                out.extend(put(u64::from(fail_code), Width::U32)?);
                out.extend(put(u64::from(auto_restart), Width::U8)?);
            }
            Self::SpawnCast {
                slot,
                rod_sys_id,
                bait_sys_id,
                bait_remain,
                cork_x,
                cork_y,
                dir,
                state,
            } => {
                let mut inner = Vec::with_capacity(35);
                inner.push(0x18);
                inner.extend_from_slice(&30u32.to_le_bytes()); // 1 (selector) + 29B payload
                inner.push(0);
                inner.extend_from_slice(&slot.to_le_bytes());
                inner.extend_from_slice(&rod_sys_id.to_le_bytes());
                inner.extend_from_slice(&bait_sys_id.to_le_bytes());
                inner.extend_from_slice(&bait_remain.to_le_bytes());
                inner.extend_from_slice(&cork_x.to_le_bytes());
                inner.extend_from_slice(&cork_y.to_le_bytes());
                inner.extend_from_slice(&dir.to_le_bytes());
                inner.push(state);
                debug_assert_eq!(inner.len(), 35);

                out.extend(put(4, Width::U32)?);
                out.extend(put(inner.len() as u64, Width::U32)?);
                out.extend(encode_bytes(&inner)?);
            }
            Self::RemotePose { slot, pose_state } => {
                out.extend(put(5, Width::U32)?);
                out.extend(put(u64::from(slot), Width::U32)?);
                out.extend(put(u64::from(pose_state), Width::U32)?);
            }
            Self::PeerCatchEffect {
                slot,
                fish_sys_id,
                extra,
            } => {
                out.extend(put(6, Width::U32)?);
                out.extend(put(u64::from(slot), Width::U32)?);
                out.extend(put(u64::from(fish_sys_id), Width::U32)?);
                out.extend(put(u64::from(extra), Width::U32)?);
            }
            Self::FishBite { bite_state } => {
                out.extend(put(7, Width::U32)?);
                out.extend(put(u64::from(bite_state), Width::U8)?);
            }
            Self::FishCaught {
                fish_sys_id,
                reward_kind,
                size_units,
                extra,
                auto_continue,
            } => {
                out.extend(put(8, Width::U32)?);
                out.extend(put(u64::from(fish_sys_id), Width::U32)?);
                out.extend(put(u64::from(reward_kind), Width::U32)?);
                out.extend(put(u64::from(size_units), Width::U32)?);
                out.extend(put(u64::from(extra), Width::U32)?);
                out.extend(put(u64::from(auto_continue), Width::U8)?);
            }
        }
        Ok(out)
    }
}

pub type FishingTag4Tuple = (u32, u32, u32, u32, i32, i32, u32, u8);

impl FishingEvt651 {
    pub fn decode_tag4_inner(body: &[u8]) -> io::Result<FishingTag4Tuple> {
        if body.len() != 43 || uint(&body[..4], Width::U32)? != 4 {
            return Err(io::Error::other("invalid FishingEvt651 tag 4 envelope"));
        }
        let n = uint(&body[4..8], Width::U32)? as usize;
        if n != 35 {
            return Err(io::Error::other("invalid FishingEvt651 tag 4 stream len"));
        }
        let s = decode_bytes(&body[8..43])?;
        if s[0] != 0x18 || u32::from_le_bytes(s[1..5].try_into().unwrap()) != 30 || s[5] != 0 {
            return Err(io::Error::other(
                "invalid FishingEvt651 tag 4 CISmartStream",
            ));
        }
        Ok((
            u32::from_le_bytes(s[6..10].try_into().unwrap()),
            u32::from_le_bytes(s[10..14].try_into().unwrap()),
            u32::from_le_bytes(s[14..18].try_into().unwrap()),
            u32::from_le_bytes(s[18..22].try_into().unwrap()),
            i32::from_le_bytes(s[22..26].try_into().unwrap()),
            i32::from_le_bytes(s[26..30].try_into().unwrap()),
            u32::from_le_bytes(s[30..34].try_into().unwrap()),
            s[34],
        ))
    }
}

/// `S->C 495` (`0x82D4E0`) for `CLobbySquareStage` (`Stage 11`, `lobby_type == 0`):
/// `u32 square_id, blob32(CISmartStream u32(0)), str16 map_name, str16 theme, u32 aux`.
pub const LOBBY_SQUARE_MAP_OPCODE: u32 = 495;

pub fn encode_lobby_square_map495(
    square_id: u32,
    map_name: &str,
    theme: &str,
    aux: u32,
) -> io::Result<Vec<u8>> {
    let mut out = put(u64::from(square_id), Width::U32)?;
    out.extend(super::f4_shop_mypage::encode_memory_stream_raw_blob(
        &0u32.to_le_bytes(),
    )?);
    out.extend(
        super::PlazaMap {
            map: map_name.into(),
            theme: theme.into(),
            aux,
        }
        .encode()?,
    );
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captain_219_kill_and_hit_roundtrip_and_character_mapping_is_bounded() {
        let kill = CaptainEvent219::Kill {
            sub: 1,
            victim_slot: 1,
            killer_slot: 0,
            tick: 4200,
        };
        let encoded_kill = kill.encode().unwrap();
        assert_eq!(encoded_kill.len(), 13);
        assert_eq!(CaptainEvent219::decode(&encoded_kill).unwrap(), kill);

        let hit = CaptainEvent219::Hit {
            sub: 2,
            victim_slot: 0,
            attacker_slot: 1,
            hp_remain: 2,
            tick: 3800,
        };
        let encoded_hit = hit.encode().unwrap();
        assert_eq!(encoded_hit.len(), 17);
        assert_eq!(CaptainEvent219::decode(&encoded_hit).unwrap(), hit);

        assert_eq!(captain_character_for_base(0), 4000);
        assert_eq!(captain_character_for_base(5), 4005);
        assert_eq!(captain_character_for_base(6), 4000); // 4006 is locked/absent
        assert_eq!(captain_character_for_base(28), 4028);
        assert!(is_captain_character(captain_character_for_base(99)));
    }

    #[test]
    fn channel_list14_forbids_ca_hero_0x82_and_encodes_plaza_and_hiddencatch_channels() {
        let forbidden = ChannelEntrySpec {
            name_949x: b"Hero".to_vec(),
            capacity: 800,
            channel_kind: CHANNEL_KIND_HERO_FORBIDDEN,
            group_type: 10,
            lobby_type: LOBBY_TYPE_WITH_SQUARE_UI,
        };
        assert!(encode_channel_list14(&[forbidden]).is_err());

        let channels = vec![
            ChannelEntrySpec {
                name_949x: b"Tu Do 1".to_vec(),
                capacity: 800,
                channel_kind: CHANNEL_KIND_FREE,
                group_type: 10,
                lobby_type: LOBBY_TYPE_WITH_SQUARE_UI,
            },
            ChannelEntrySpec {
                name_949x: b"Quang Truong Cau Ca".to_vec(),
                capacity: 800,
                channel_kind: CHANNEL_KIND_FREE,
                group_type: 10,
                lobby_type: LOBBY_TYPE_SQUARE_PLAZA,
            },
            ChannelEntrySpec {
                name_949x: b"Tim Diem Khac".to_vec(),
                capacity: 800,
                channel_kind: CHANNEL_KIND_HIDDEN_CATCH,
                group_type: 10,
                lobby_type: LOBBY_TYPE_WITH_SQUARE_UI,
            },
        ];
        let body = encode_channel_list14(&channels).unwrap();
        assert_eq!(uint(&body[..1], Width::U8).unwrap(), 1);
        let slen = uint(&body[1..5], Width::U32).unwrap() as usize;
        let stream = decode_bytes(&body[5..5 + slen]).unwrap();
        assert_eq!(stream[0], 0x18);
        assert_eq!(u16::from_le_bytes([stream[6], stream[7]]), 3);

        let status = encode_channel_status16(3, 2).unwrap();
        let st_len = uint(&status[..4], Width::U32).unwrap() as usize;
        let st_stream = decode_bytes(&status[4..4 + st_len]).unwrap();
        assert_eq!(st_stream[0], 0x18);
        assert_eq!(u16::from_le_bytes([st_stream[6], st_stream[7]]), 3);
        assert_eq!(i16::from_le_bytes([st_stream[8], st_stream[9]]), 2);
        assert_eq!(
            u32::from_le_bytes([st_stream[10], st_stream[11], st_stream[12], st_stream[13]]),
            1
        );
    }

    #[test]
    fn fishing_664_and_651_tag4_and_tag8_match_cfishingman_layout() {
        let req = FishingReq664::Start {
            slot: 0,
            rod_sys_id: FISHING_BASIC_ROD_SYS_ID,
            bait_sys_id: FISHING_PASTE_BAIT_SYS_ID,
            player_x: 360,
            player_y: 300,
            dir: 2,
            cork_x: 400,
            cork_y: 300,
        };
        let encoded_req = req.encode().unwrap();
        assert_eq!(encoded_req.len(), 36);
        assert_eq!(FishingReq664::decode(&encoded_req).unwrap(), req);

        let evt4 = FishingEvt651::SpawnCast {
            slot: 0,
            rod_sys_id: FISHING_BASIC_ROD_SYS_ID,
            bait_sys_id: FISHING_PASTE_BAIT_SYS_ID,
            bait_remain: 199,
            cork_x: 400,
            cork_y: 300,
            dir: 2,
            state: 1,
        }
        .encode()
        .unwrap();
        let decoded = FishingEvt651::decode_tag4_inner(&evt4).unwrap();
        assert_eq!(
            decoded,
            (
                0,
                FISHING_BASIC_ROD_SYS_ID,
                FISHING_PASTE_BAIT_SYS_ID,
                199,
                400,
                300,
                2,
                1,
            )
        );

        let evt7 = FishingEvt651::FishBite { bite_state: 0 }.encode().unwrap();
        assert_eq!(evt7.len(), 5);
        assert_eq!(uint(&evt7[..4], Width::U32).unwrap(), 7);

        let evt8 = FishingEvt651::FishCaught {
            fish_sys_id: FISHING_DEFAULT_FISH_SYS_ID,
            reward_kind: 1,
            size_units: 350,
            extra: 500,
            auto_continue: 0,
        }
        .encode()
        .unwrap();
        assert_eq!(evt8.len(), 21);
        assert_eq!(uint(&evt8[..4], Width::U32).unwrap(), 8);
    }

    #[test]
    fn lua_quest_trigger_44_decodes_13_bytes_without_error() {
        let trig = LuaQuestTrigger44 {
            trigger_id: 1001,
            arg1: 2,
            arg2: 0,
            flag: 1,
        };
        let bytes = trig.encode().unwrap();
        assert_eq!(bytes.len(), 13);
        assert_eq!(LuaQuestTrigger44::decode(&bytes).unwrap(), trig);
    }

    #[test]
    fn channel_enter17_projects_sub_idx_and_hidden_catch_kind_while_forbidding_hero() {
        let mut tmpl = vec![0xA5u8; 16];
        tmpl.extend(put(0, Width::U32).unwrap());
        tmpl.extend(vec![0x5Au8; 17]);
        assert_eq!(tmpl.len(), 37);
        assert_eq!(
            channel_enter17_for_spec(&tmpl, 0, CHANNEL_KIND_FREE).unwrap(),
            tmpl
        );
        let hc = channel_enter17_for_spec(&tmpl, 2, CHANNEL_KIND_HIDDEN_CATCH).unwrap();
        assert_eq!(hc.len(), 37);
        assert_eq!(uint(&hc[16..20], Width::U32).unwrap(), 2);
        assert_eq!(
            uint(&hc[20..21], Width::U8).unwrap() as u8,
            CHANNEL_KIND_HIDDEN_CATCH
        );
        assert!(channel_enter17_for_spec(&tmpl, 1, CHANNEL_KIND_HERO_FORBIDDEN).is_err());
    }

    #[test]
    fn lobby_square_map495_encodes_five_fields_matching_0x82d4e0() {
        let body = encode_lobby_square_map495(0, "LobbySquare01", "Square", 0).unwrap();
        assert_eq!(uint(&body[..4], Width::U32).unwrap(), 0);
        let blob_len = uint(&body[4..8], Width::U32).unwrap() as usize;
        assert_eq!(blob_len, 10);
        let stream = decode_bytes(&body[8..8 + blob_len]).unwrap();
        assert_eq!(stream, vec![0x18, 5, 0, 0, 0, 0, 0, 0, 0, 0]);
        let tail = &body[8 + blob_len..];
        let parsed = super::super::PlazaMap::decode(tail).unwrap();
        assert_eq!(parsed.map, "LobbySquare01");
        assert_eq!(parsed.theme, "Square");
        assert_eq!(parsed.aux, 0);
    }

    #[test]
    fn lobby_quest_sync273_uses_in_bounds_slot_1_full_empty_payload() {
        let body = encode_lobby_quest_sync273().unwrap();
        assert_eq!(uint(&body[..1], Width::U8).unwrap(), 1);
        assert_eq!(
            body,
            super::super::f6_events::encode_quest_list_273(1, 0, &[], &[]).unwrap()
        );
    }
}
