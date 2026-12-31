//! Measured room body layouts; no session, authority, timer or membership state.
use super::{decode_bytes, encode_bytes, put, uint};
use crate::{Width, read_uint};
use std::io;

/// Packed S→C 106/110 slot fields from KR 00967 `sub_1240A20`/`sub_124B7B0`
/// (PR #838, PR #847). `raw` retains all bits, including opaque fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PackedSlotState {
    pub active: bool,
    pub ready_group: u8,
    pub team: u8,
    pub aux_flag: bool,
    pub raw: u32,
}

/// Decode the state word after transport decoding.
pub const fn decode_packed_slot_state(raw: u32) -> PackedSlotState {
    PackedSlotState {
        active: (raw & 1) != 0,
        ready_group: ((raw >> 2) & 0x7) as u8,
        team: ((raw >> 5) & 0x1f) as u8,
        aux_flag: (raw & (1 << 10)) != 0,
        raw,
    }
}

/// Replace the five team bits as in KR 00967 `sub_DCACC0` (PR #838, PR #847),
/// preserving every other bit of the full 32-bit carrier.
pub const fn with_packed_slot_team(raw: u32, team: u8) -> u32 {
    (raw & !0x03e0) | (((team as u32) & 0x1f) << 5)
}

/// Static client thresholds as `(min_players, min_teams)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomModeMinThresholds {
    pub helper_va: u32,
    pub by_mode: &'static [(u32, (u8, u8))],
    pub default: (u8, u8),
}

/// KR 00967 `sub_138A940` room-mode (`a4`) branches and initial default (PR #847).
/// Separate `game_type` branches (`a3`) can also affect the client gate.
/// `kr_static` provenance: `docs/evidence/content/f2-f3-create-room-mode-wire-re.json`.
pub const ROOM_MODE_MIN_THRESHOLDS: RoomModeMinThresholds = RoomModeMinThresholds {
    helper_va: 0x138A940,
    by_mode: &[
        (14, (1, 1)),
        (16, (1, 1)),
        (17, (1, 1)),
        (18, (2, 2)), // SuperFighter
        (19, (1, 1)), // Popcade
        (20, (2, 2)),
        (21, (2, 2)), // SuperFighter
        (22, (1, 1)),
        (25, (2, 2)), // SuperFighter
        (32, (1, 1)),
        (33, (1, 1)),
        (39, (1, 1)),
    ],
    default: (2, 2),
};

/// Static C→S Create Room sender and Free/Manner selector DWORD values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CreateRoom81Anchors {
    pub sender_va: u32,
    pub selectors: [(u32, RoomTeamSelector); 2],
}

/// KR 00967 `sub_DB35E0` (PR #847). The selector is the second DWORD after
/// the title and password branch; its relation to game type is unproven.
pub const CREATE_ROOM_81_ANCHORS: CreateRoom81Anchors = CreateRoom81Anchors {
    sender_va: 0xDB35E0,
    selectors: [(0, RoomTeamSelector::Free), (1, RoomTeamSelector::Manner)],
};

/// KR 00967 `sub_DCAD80` return codes (PR #831, PR #847). `sub_DE0310` sends
/// C→S 104 only for 0 or 1. The other codes are 2: filter/policy, 3: not ready,
/// 4: too few players, 5: capacity, 6: too few teams, 7: balance/roster,
/// and 12: secondary policy.
pub const START_GATE_RETURN_CODES: [u8; 9] = [0, 1, 2, 3, 4, 5, 6, 7, 12];

fn supported_player_body(body: &[u8]) -> bool {
    // Preserve the original measured fixed-size carriers, including opaque
    // fields. Other name sizes must use the explicit zero-account schema.
    [200, 204].contains(&body.len())
        || super::PlayerTemplate::parse_account(body).is_ok()
        || super::PlayerTemplate::is_valid_account_with_accessories(body)
}

/// Actual KR room UI producers:92/u8+u16 and97/u8. One local player
/// only; this does not establish multi-local-player or entitlement support.
pub fn character92(body: &[u8]) -> io::Result<u16> {
    local_character92(body, 1).map(|(_, character)| character)
}
/// Current KR D61990 writes its local ordinal as u8 and character as u16.
/// Multi-local serving remains separately gated until native room acceptance.
pub fn local_character92(body: &[u8], count: usize) -> io::Result<(usize, u16)> {
    if !(1..=2).contains(&count) || body.len() != 3 {
        return Err(io::Error::other("unsupported character92 envelope"));
    }
    let local = uint(&body[..1], Width::U8)? as usize;
    if local >= count {
        return Err(io::Error::other("unsupported character92 local player"));
    }
    Ok((local, uint(&body[1..], Width::U16)? as u16))
}

pub fn team97(body: &[u8]) -> io::Result<u8> {
    local_team97(body, 1).map(|(_, team)| team)
}
/// D61890 calls678F10(local, team): high/low four bits, then typed u8.
/// Supports KR 00967 team IDs 0, 1, 3, 5, 6, and 7 (button mapping 0x00DD9DA0 / 0x01389C80 / 0x01389D10 / 0x01389D50).
pub fn local_team97(body: &[u8], count: usize) -> io::Result<(usize, u8)> {
    let (local, team) = local_team97_extended(body, count)?;
    if !matches!(team, 0 | 1 | 3 | 5 | 6 | 7) {
        return Err(io::Error::other("unsupported team97 team"));
    }
    Ok((local, team))
}

/// Full four-bit request field for the opt-in Free multi-bucket policy.
pub fn local_team97_extended(body: &[u8], count: usize) -> io::Result<(usize, u8)> {
    if !(1..=2).contains(&count) || body.len() != 1 {
        return Err(io::Error::other("unsupported team97 envelope"));
    }
    let packed = uint(body, Width::U8)? as u8;
    let local = usize::from(packed >> 4);
    let team = packed & 15;
    if local >= count {
        return Err(io::Error::other("unsupported team97/local player"));
    }
    Ok((local, team))
}

/// Native DC6700 reads character from bits16..28 of the slot state.
/// Preserve every other bit; choice entitlement belongs to the service.
pub fn player106_character(body: &[u8], character: u16) -> io::Result<Vec<u8>> {
    if !supported_player_body(body) || character > 0x1fff {
        return Err(io::Error::other("unsupported player character projection"));
    }
    let mut out = body.to_vec();
    let prior = uint(&body[12..16], Width::U32)?;
    out[12..16].copy_from_slice(&put(
        (prior & !0x1fff0000) | (u64::from(character) << 16),
        Width::U32,
    )?);
    Ok(out)
}

pub fn player106(
    template: &[u8],
    identity: u32,
    slot: u8,
    team: u8,
    ready: bool,
    chief: bool,
) -> io::Result<Vec<u8>> {
    if !supported_player_body(template) || uint(&template[1..5], Width::U32)? != u64::from(identity)
    {
        return Err(io::Error::other("wrong pinned player106 identity"));
    }
    player106_state(template, slot, team, ready, chief)
}

/// CSetPlayerPacket (0xAE3360) reads a flag at +5 gating the effect
/// at +8. Zero is a real Fanfare index, distinct from a disabled flag.
pub fn set_player106_fanfare(body: &mut [u8], index: u16) -> io::Result<()> {
    if !supported_player_body(body) || index >= 999 {
        return Err(io::Error::other("unsupported player106 fanfare"));
    }
    body[5] = put(1, Width::U8)?[0];
    body[8..12].copy_from_slice(&put(u64::from(index), Width::U32)?);
    Ok(())
}

/// CSetPlayerPacket (`0x00AE342F`) reads `body[7]` into `packet+0x28`, which
/// `0x00D5F935` writes to `slotRecord + 0x18` (`Character/CaptainFlag` in waiting room).
pub fn set_player106_captain(body: &mut [u8], is_captain: bool) -> io::Result<()> {
    if !supported_player_body(body) {
        return Err(io::Error::other("unsupported player106 body"));
    }
    body[7] = put(u64::from(is_captain), Width::U8)?[0];
    Ok(())
}

pub fn player106_state(
    template: &[u8],
    slot: u8,
    team: u8,
    ready: bool,
    chief: bool,
) -> io::Result<Vec<u8>> {
    // KR-00967 CReadyStage encodes player106 team in bits 5..9 (0x00d61853: `shr ax, 5; and ax, 0x1f`)
    // and supports all 8 color swatches (0..=7) plus extended FreeMultiTeam buckets (0..=15).
    // Previously restricting to `0 | 1 | 3 | 5 | 6` disconnected any player clicking Orange(2),
    // Cyan(4), or Pink(7) in normal 8-color PvP rooms (DEF-7F-02).
    if !supported_player_body(template) || slot >= 26 || team > 15 {
        return Err(io::Error::other("unsupported player106 slot/team"));
    }
    let mut body = template.to_vec();
    body[0] = put(u64::from(slot), Width::U8)?[0];
    let prior = uint(&body[12..16], Width::U32)?;
    let low = if chief {
        2
    } else if ready {
        4
    } else {
        0
    };
    body[12..16].copy_from_slice(&put(
        (prior & 0xffff0000) | low | (u64::from(team) << 5),
        Width::U32,
    )?);
    Ok(body)
}

/// Measured Free/Manner team selector, echoed by 86/87/180. It has no
/// established relationship to Attr/MapGroup or to Start121's roomtype.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum RoomTeamSelector {
    Free = 0,
    Manner = 1,
}

#[derive(PartialEq, Eq)]
pub struct Create81 {
    pub title: Vec<u8>,
    pub password: Vec<u8>,
    /// First DWORD after the two strings. Its room-mode interpretation is
    /// opt-in; historical producers treated the carrier as opaque.
    pub room_mode: u32,
    pub team_selector: RoomTeamSelector,
}

impl std::fmt::Debug for Create81 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Create81")
            .field("title", &self.title)
            .field("password_set", &!self.password.is_empty())
            .field("room_mode", &self.room_mode)
            .field("team_selector", &self.team_selector)
            .finish()
    }
}

pub(crate) fn room_string(body: &mut &[u8]) -> io::Result<Vec<u8>> {
    let (length, rest) = body
        .split_at_checked(2)
        .ok_or_else(|| io::Error::other("missing room string length"))?;
    let n = uint(length, Width::U16)? as usize;
    let (value, tail) = rest
        .split_at_checked(n)
        .filter(|_| n <= 32)
        .ok_or_else(|| io::Error::other("invalid room string length"))?;
    let value = decode_bytes(value)?;
    if value.iter().any(|&b| b < 32 || b == 127) {
        return Err(io::Error::other("room string contains control bytes"));
    }
    *body = tail;
    Ok(value)
}

fn append_room_string(body: &mut Vec<u8>, value: &[u8]) -> io::Result<()> {
    if value.len() > 32 || value.iter().any(|&b| b < 32 || b == 127) {
        return Err(io::Error::other("invalid room string"));
    }
    body.extend(put(value.len() as u64, Width::U16)?);
    body.extend(encode_bytes(value)?);
    Ok(())
}

pub fn create81(mut body: &[u8]) -> io::Result<Create81> {
    let title = room_string(&mut body)?;
    let password = room_string(&mut body)?;
    if body.len() != 52 {
        return Err(io::Error::other("create81 title or carrier size"));
    }
    let room_mode = uint(&body[..4], Width::U32)? as u32;
    // Lobby Practice (`LUYỆN TẬP`, `0x9900F0` / `0x774F50`) and HiddenCatch / AIBattleSeason2
    // dialogs can submit an empty room title while keeping `room_mode == 0` strict.
    if title.is_empty() && !matches!(room_mode, 15 | 28 | 29 | 31 | 33) {
        return Err(io::Error::other("create81 title or carrier size"));
    }
    let team_selector = match uint(&body[4..8], Width::U32)? {
        0 => RoomTeamSelector::Free,
        1 => RoomTeamSelector::Manner,
        2 | 3 if matches!(room_mode, 28 | 29 | 31) => RoomTeamSelector::Free,
        _ => return Err(io::Error::other("unsupported fixed room selector")),
    };
    for field in body[8..48].as_chunks::<4>().0 {
        uint(field, Width::U32)?;
    }
    for field in body[48..].as_chunks::<1>().0 {
        uint(field, Width::U8)?;
    }
    Ok(Create81 {
        title,
        password,
        room_mode,
        team_selector,
    })
}

pub fn create81_title(body: &[u8]) -> io::Result<Vec<u8>> {
    let request = create81(body)?;
    if !request.password.is_empty() {
        return Err(io::Error::other("passworded create81 requires opt-in"));
    }
    Ok(request.title)
}

/// Decodes `C->S 81` when `c2_c3.utilities` is opted in, preserving raw
/// selector `0..=3` (`0 = Free`, `1 = Manner`, `2 = Random`, `3 = No-Item`)
/// and allowing empty room titles to fall back in the room authority.
pub fn create81_with_c2_utilities(mut body: &[u8]) -> io::Result<(Create81, u8)> {
    let title = room_string(&mut body)?;
    let password = room_string(&mut body)?;
    if body.len() != 52 {
        return Err(io::Error::other("create81 title or carrier size"));
    }
    let room_mode = uint(&body[..4], Width::U32)? as u32;
    let raw_selector = uint(&body[4..8], Width::U32)?;
    let team_selector = match raw_selector {
        0 | 2 | 3 => RoomTeamSelector::Free,
        1 => RoomTeamSelector::Manner,
        _ => return Err(io::Error::other("unsupported fixed room selector")),
    };
    for field in body[8..48].as_chunks::<4>().0 {
        uint(field, Width::U32)?;
    }
    for field in body[48..].as_chunks::<1>().0 {
        uint(field, Width::U8)?;
    }
    Ok((
        Create81 {
            title,
            password,
            room_mode,
            team_selector,
        },
        raw_selector as u8,
    ))
}

/// C→S 101 and S→C 115 share their body, per KR 00967 DDF206/DC6FC0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotToggle {
    pub slot: u8,
    pub enabled: bool,
}

impl SlotToggle {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let [slot, enabled] = body else {
            return Err(io::Error::other("invalid slot toggle length"));
        };
        let slot = uint(&[*slot], Width::U8)? as u8;
        let enabled = uint(&[*enabled], Width::U8)?;
        if slot >= 16 || enabled > 1 {
            return Err(io::Error::other("invalid slot toggle fields"));
        }
        Ok(Self {
            slot,
            enabled: enabled == 1,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        if self.slot >= 16 {
            return Err(io::Error::other("slot toggle outside client table"));
        }
        room_scalars(&[
            (self.slot.into(), Width::U8),
            (self.enabled.into(), Width::U8),
        ])
    }
}

fn room_scalars(fields: &[(u64, Width)]) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    for &(value, width) in fields {
        body.extend(put(value, width)?);
    }
    Ok(body)
}

/// C→S 102, KR 00967 DCBDF0.
pub fn kick102(body: &[u8]) -> io::Result<(u32, u8)> {
    if body.len() != 5 {
        return Err(io::Error::other("invalid kick102 length"));
    }
    Ok((
        uint(&body[..4], Width::U32)? as u32,
        uint(&body[4..], Width::U8)? as u8,
    ))
}

/// S→C 107 kick branch. The normal departure codec retains flag zero.
pub fn kicked107(slot: u8, identity: u32) -> io::Result<Vec<u8>> {
    room_scalars(&[
        (slot.into(), Width::U8),
        (identity.into(), Width::U32),
        (1, Width::U8),
    ])
}

/// S→C 118 prompt (DC75C0); C→S 103 response (DC77C2).
pub fn vote_kick118(question_key: u32) -> io::Result<Vec<u8>> {
    put(question_key.into(), Width::U32)
}

pub fn vote_kick103(body: &[u8]) -> io::Result<(u32, bool)> {
    let (question_key, decision) = kick102(body)?;
    if decision > 1 {
        return Err(io::Error::other("invalid vote kick decision"));
    }
    Ok((question_key, decision == 1))
}

/// C→S 105 / S→C 122, KR 00967 DD5D59/DC93D0.
pub fn room_title105(mut body: &[u8]) -> io::Result<Vec<u8>> {
    let title = room_string(&mut body)?;
    if title.is_empty() || !body.is_empty() {
        return Err(io::Error::other("invalid room title request"));
    }
    Ok(title)
}

pub fn room_title122(title: &[u8]) -> io::Result<Vec<u8>> {
    if title.is_empty() {
        return Err(io::Error::other("empty room title"));
    }
    let mut body = Vec::new();
    append_room_string(&mut body, title)?;
    Ok(body)
}

/// C→S 90 / S→C 97 (DD6994/DD6AF4, DD6C10/DD6DE0).
/// Raw option bytes have no implied Random Map or No Item semantics.
pub struct RoomOptions90 {
    pub title: Vec<u8>,
    pub password: Vec<u8>,
    pub options: Option<(u8, u8)>,
}

impl RoomOptions90 {
    pub fn decode(mut body: &[u8]) -> io::Result<Self> {
        let title = room_string(&mut body)?;
        let password = room_string(&mut body)?;
        let options = match body {
            [] => None,
            [selector, mode] => Some((
                uint(&[*selector], Width::U8)? as u8,
                uint(&[*mode], Width::U8)? as u8,
            )),
            _ => return Err(io::Error::other("invalid room options tail")),
        };
        if title.is_empty() {
            return Err(io::Error::other("empty room options title"));
        }
        Ok(Self {
            title,
            password,
            options,
        })
    }

    pub fn decode_allow_empty_title(mut body: &[u8]) -> io::Result<Self> {
        let title = room_string(&mut body)?;
        let password = room_string(&mut body)?;
        let options = match body {
            [] => None,
            [selector, mode] => Some((
                uint(&[*selector], Width::U8)? as u8,
                uint(&[*mode], Width::U8)? as u8,
            )),
            _ => return Err(io::Error::other("invalid room options tail")),
        };
        Ok(Self {
            title,
            password,
            options,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut body = room_title122(&self.title)?;
        append_room_string(&mut body, &self.password)?;
        if let Some((selector, mode)) = self.options {
            body.extend(room_scalars(&[
                (selector.into(), Width::U8),
                (mode.into(), Width::U8),
            ])?);
        }
        Ok(body)
    }
}

pub fn password260(success: bool) -> io::Result<Vec<u8>> {
    put(success.into(), Width::U8)
}

/// S→C 111 (DC6AF0). The service supplies an explicit ai_value; the
/// client enum and bot profile in Start121 remain unpinned.
pub fn ai_slot111(
    slot: u8,
    present: bool,
    relative_slot: u8,
    ai_value: i16,
) -> io::Result<Vec<u8>> {
    if slot >= 16 || (present && relative_slot >= 16) {
        return Err(io::Error::other("invalid AI slot"));
    }
    room_scalars(&[
        (slot.into(), Width::U16),
        (present.into(), Width::U8),
        (relative_slot.into(), Width::U16),
        (u64::from(ai_value as u16), Width::U16),
    ])
}

pub fn join82_context(body: &[u8]) -> io::Result<()> {
    if body.len() != 11 {
        return Err(io::Error::other("join82 size"));
    }
    let widths = [Width::U16, Width::U32, Width::U16, Width::U8, Width::U16];
    let expected = [1, 1, 0, 1, 5];
    let mut at = 0;
    for (w, expected) in widths.into_iter().zip(expected) {
        let n = match w {
            Width::U8 => 1,
            Width::U16 => 2,
            Width::U32 => 4,
            Width::U64 => 8,
        };
        if uint(&body[at..at + n], w)? != expected {
            return Err(io::Error::other("wrong fixed room join context"));
        }
        at += n;
    }
    Ok(())
}

/// Uncompressed Floor582 with zero visible, hidden and auxiliary item counts.
pub fn empty_floor582() -> io::Result<Vec<u8>> {
    let stream = [24, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let mut body = put(stream.len() as u64, Width::U32)?;
    body.extend(encode_bytes(&stream)?);
    Ok(body)
}

pub fn zero585_setup(body: &[u8]) -> io::Result<bool> {
    Ok(body.len() == 4 && uint(body, Width::U32)? == 0)
}

/// Parsed offsets of the measured raw Start profile-list branch. The map name
/// is length-prefixed; offsets after it must not depend on ExVillage01's length.
struct StartLayout {
    stream: Vec<u8>,
    size: usize,
    name_end: usize,
    count_offset: usize,
    rows: usize,
    count: usize,
}
fn start_layout(body: &[u8]) -> io::Result<StartLayout> {
    let error = || io::Error::other("unsupported Start map/profile layout");
    if !(93..=2048).contains(&body.len()) || uint(&body[..1], Width::U8)? != 0 {
        return Err(error());
    }
    let size = uint(&body[1..5], Width::U32)? as usize;
    if size.checked_add(23) != Some(body.len()) {
        return Err(error());
    }
    let stream = decode_bytes(&body[5..5 + size])?;
    if stream.len() < 44
        || stream[0] != 24
        || stream[5] != 0
        || u32::from_le_bytes(stream[1..5].try_into().expect("bounded")) as usize != size - 5
    {
        return Err(error());
    }
    let name_size = u32::from_le_bytes(stream[28..32].try_into().expect("bounded")) as usize;
    if !(1..=64).contains(&name_size) {
        return Err(error());
    }
    let name_end = 32 + name_size;
    let base_rows = 43 + name_size;
    if base_rows > size
        || !stream[32..name_end]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(error());
    }
    let roomtype = stream[36 + name_size];
    let extra = super::room_selection::start121_mode_extra_len(roomtype, &stream[base_rows..])
        .ok_or_else(error)?;
    let rows = base_rows + extra;
    let count_offset = base_rows - 5;
    let count = usize::from(stream[count_offset]);
    if !(1..=8).contains(&count)
        || (count == 1 && !super::is_solo_start_room_mode(roomtype))
        || size != rows + count * 26
    {
        return Err(error());
    }
    Ok(StartLayout {
        stream,
        size,
        name_end,
        count_offset,
        rows,
        count,
    })
}

/// CP020 raw profile-list prefix. The roomtype byte is carried as read;
/// only roomtype 0 has a measured contract here. No F2 IDs are inferred.
#[derive(Debug, PartialEq, Eq)]
pub struct Start121Map {
    pub map_code: u16,
    pub name: Vec<u8>,
    pub dynamic_index: u32,
    pub roomtype: u8,
}

pub fn start121_map_context(body: &[u8]) -> io::Result<Start121Map> {
    let parsed = start_layout(body)?;
    let name_end = parsed.name_end;
    Ok(Start121Map {
        map_code: u16::from_le_bytes(parsed.stream[26..28].try_into().expect("bounded")),
        name: parsed.stream[32..name_end].to_vec(),
        dynamic_index: u32::from_le_bytes(
            parsed.stream[name_end..name_end + 4]
                .try_into()
                .expect("bounded"),
        ),
        roomtype: parsed.stream[name_end + 4],
    })
}

pub fn start121_map(body: &[u8]) -> io::Result<(u16, Vec<u8>)> {
    let map = start121_map_context(body)?;
    Ok((map.map_code, map.name))
}

/// KR 00967 DC86FF reads a signed triple immediately after the roster count.
/// E59F30 selects the alternate stage factory when its first value is not -1.
/// Use the E575B0 reset triple; keep the room selector, roster and outer tail.
pub fn start121_map_component(body: &[u8]) -> io::Result<Vec<u8>> {
    let mut layout = start_layout(body)?;
    layout.stream[layout.count_offset + 1..layout.count_offset + 4].fill(u8::MAX);
    let mut out = body.to_vec();
    out[5..5 + layout.size].copy_from_slice(&encode_bytes(&layout.stream)?);
    Ok(out)
}

/// Map code and dynamic index of the measured eight byte S→C117 branch.
pub fn map117_selection(body: &[u8]) -> io::Result<(u16, u32)> {
    if body.len() != 8 {
        return Err(io::Error::other("unsupported map117 size"));
    }
    Ok((
        uint(&body[2..4], Width::U16)? as u16,
        uint(&body[4..8], Width::U32)? as u32,
    ))
}

/// Select the independently retained two-row branch from a measured expanded
/// Start. Identity is absent from these rows; only contiguous slots0/1 qualify.
pub fn start121_duel(body: &[u8]) -> io::Result<Vec<u8>> {
    start121_roster(body, &[0, 1])
}

/// Select measured contiguous rows without expanding or changing their teams.
/// Admission decides which profiles have native acceptance; this is wire only.
pub fn start121_roster(body: &[u8], teams: &[u8]) -> io::Result<Vec<u8>> {
    if !matches!(teams.len(), 2 | 4 | 8) || teams.iter().any(|team| *team > 1) {
        return Err(io::Error::other("unsupported roster Start teams"));
    }
    let parsed = start_layout(body)?;
    let StartLayout {
        stream,
        size,
        count_offset,
        rows,
        count,
        ..
    } = parsed;
    if teams.len() > count {
        return Err(io::Error::other("unsupported roster Start count"));
    }
    for (slot, team) in teams.iter().enumerate() {
        let row = &stream[rows + slot * 26..rows + (slot + 1) * 26];
        if row[0] != slot as u8
            || row[2] != slot as u8
            || u16::from_le_bytes([row[3], row[4]]) != slot as u16
            || row[5] != *team
        {
            return Err(io::Error::other("unsupported roster Start slot/team"));
        }
    }
    let selected_size = rows + teams.len() * 26;
    let mut out_stream = stream[..selected_size].to_vec();
    out_stream[1..5].copy_from_slice(&((selected_size - 5) as u32).to_le_bytes());
    out_stream[count_offset] = teams.len() as u8;
    let mut out = body[..1].to_vec();
    out.extend(put(selected_size as u64, Width::U32)?);
    out.extend(encode_bytes(&out_stream)?);
    out.extend_from_slice(&body[5 + size..]);
    Ok(out)
}

/// One current player in a Start. Character Attr key is independent of slot
/// and spawn: native M7e control reverses keys0/1 while retaining both others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartPlayer {
    pub slot: u8,
    pub spawn: u8,
    pub character: u16,
    pub team: u8,
}

/// Read character keys by slot from the measured Start roster layout.
pub fn start121_characters(body: &[u8]) -> io::Result<Vec<(u8, u16)>> {
    let StartLayout { stream, rows, .. } = start_layout(body)?;
    Ok(stream[rows..]
        .as_chunks::<26>()
        .0
        .iter()
        .map(|row| (row[0], u16::from_le_bytes([row[3], row[4]])))
        .collect())
}

/// Build current player rows from explicit fields, retaining the measured map
/// prefix and outer tail. Service admission owns supported characters/rosters;
/// accepting a wire shape here does not establish native compatibility.
pub fn start121_players(template: &[u8], players: &[StartPlayer]) -> io::Result<Vec<u8>> {
    if !(1..=8).contains(&players.len())
        || (players.len() == 1
            && !super::is_solo_start_room_mode(start121_map_context(template)?.roomtype))
    {
        return Err(io::Error::other("Start player count outside bound"));
    }
    // Validate the retained source profile, not newly supplied player values.
    let base = start121_duel(template)?;
    let StartLayout {
        stream,
        size,
        count_offset,
        rows,
        ..
    } = start_layout(&base)?;
    const ROW_TAIL: [u8; 20] = [
        0, 0, 255, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    ];
    // Opaque flags/partner/u32s remain exactly the measured row branch. Do not
    // silently transplant an unmeasured profile into this serializer.
    for row in stream[rows..].as_chunks::<26>().0 {
        if row[1] != 0 || row[6..] != ROW_TAIL {
            return Err(io::Error::other("unsupported Start player row branch"));
        }
    }
    let mut ordered = players.to_vec();
    ordered.sort_by_key(|player| player.slot);
    let mut slots = std::collections::BTreeSet::new();
    let mut spawns = std::collections::BTreeSet::new();
    let mut selected = stream[..rows].to_vec();
    selected[count_offset] = ordered.len() as u8;
    for player in ordered {
        if player.slot >= 8
            || player.spawn >= 8
            || player.character > 0x1fff
            || player.team > 31
            || !slots.insert(player.slot)
            || !spawns.insert(player.spawn)
        {
            return Err(io::Error::other("invalid or duplicate Start player fields"));
        }
        selected.extend([player.slot, 0, player.spawn]);
        selected.extend(player.character.to_le_bytes());
        selected.push(player.team);
        selected.extend(ROW_TAIL);
    }
    let selected_size = selected.len();
    selected[1..5].copy_from_slice(&((selected_size - 5) as u32).to_le_bytes());
    let mut out = base[..1].to_vec();
    out.extend(put(selected_size as u64, Width::U32)?);
    out.extend(encode_bytes(&selected)?);
    out.extend_from_slice(&base[5 + size..]);
    Ok(out)
}

pub fn start121_teams(body: &[u8], teams: &[u8]) -> io::Result<Vec<u8>> {
    if teams.len() != 8 || teams.iter().any(|team| *team > 1) {
        return Err(io::Error::other("expected measured eight start121 teams"));
    }
    let StartLayout {
        mut stream,
        size,
        rows,
        count,
        ..
    } = start_layout(body)?;
    if count != teams.len() {
        return Err(io::Error::other("eight start121 count mismatch"));
    }
    for (slot, team) in teams.iter().enumerate() {
        let at = rows + 26 * slot;
        if stream[at] != slot as u8
            || stream[at + 2] != slot as u8
            || u16::from_le_bytes([stream[at + 3], stream[at + 4]]) != slot as u16
        {
            return Err(io::Error::other("eight start121 row slot"));
        }
        stream[at + 5] = *team;
    }
    let mut out = body[..5].to_vec();
    out.extend(encode_bytes(&stream)?);
    out.extend_from_slice(&body[5 + size..]);
    Ok(out)
}

const EMPTY_START121_PET_SECTION_13: [u8; 13] = [
    0x5a, // u8 v74 = 0 (sub_12456A0)
    0xa5, 0x69, // u16 pet count = 0
    0x96, 0xca, 0x53, 0x93, // u32 stream len = 6
    0x96, 0xca, 0x52, 0x8d, 0xa5, 0x69, // encoded empty CISmartStream [0x18, 1, 0, 0, 0, 0]
];

/// Patches the `0x646A70` outer pet list inside `S->C 121` (`0xDC7F30`), staying
/// byte-identical when `pets` is empty.
/// True iff `body` carries the measured 18-byte `Start121` tail containing
/// `EMPTY_START121_PET_SECTION_13` (`0xE190B0` / `0x12456A0`) so `start121_pets`
/// can project active battle `PetInfo` entries.
pub fn start121_supports_pets(body: &[u8]) -> bool {
    start_layout(body).is_ok_and(|StartLayout { size, .. }| {
        let tail = &body[5 + size..];
        tail.len() == 18 && tail[3..16] == EMPTY_START121_PET_SECTION_13
    })
}

pub fn start121_pets(body: &[u8], pets: &[(u8, &super::PetInfo)]) -> io::Result<Vec<u8>> {
    if pets.is_empty() {
        return Ok(body.to_vec());
    }
    if pets.len() > 8 {
        return Err(io::Error::other("Start pet count outside bound"));
    }
    let StartLayout { size, .. } = start_layout(body)?;
    let tail_start = 5 + size;
    let tail = &body[tail_start..];
    if tail.len() != 18 || tail[3..16] != EMPTY_START121_PET_SECTION_13 {
        return Err(io::Error::other("unsupported Start121 pet tail"));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut ordered = pets.to_vec();
    ordered.sort_by_key(|&(slot, _)| slot);
    let mut inner = Vec::new();
    for (slot, pet) in ordered {
        if slot >= 8 || !seen.insert(slot) {
            return Err(io::Error::other("invalid or duplicate Start pet slot"));
        }
        inner.extend_from_slice(&u32::from(slot).to_le_bytes());
        pet.encode_inner(&mut inner)?;
    }
    let mut stream = Vec::with_capacity(6 + inner.len());
    stream.push(0x18);
    let payload_len = u32::try_from(inner.len() + 1).map_err(io::Error::other)?;
    stream.extend_from_slice(&payload_len.to_le_bytes());
    stream.push(0);
    stream.extend_from_slice(&inner);

    let mut out = Vec::with_capacity(body.len() + stream.len());
    out.extend_from_slice(&body[..tail_start + 3]);
    out.extend(put(1, Width::U8)?); // u8 v74 = 1 (enable battle pet spawn 0xE190B0 / 0x12456A0)
    out.extend(put(pets.len() as u64, Width::U16)?);
    out.extend(put(stream.len() as u64, Width::U32)?);
    out.extend(encode_bytes(&stream)?);
    out.extend_from_slice(&tail[16..]);
    Ok(out)
}

/// Read the UDP port shared by the native process. One local actor uses
/// the 23-byte shape; two actors use 24 bytes. The per-actor words do not
/// identify a DB owner or room slot (both were zero in the 2P capture).
pub fn loading99_port(body: &[u8], local_count: usize) -> io::Result<u16> {
    if !matches!((local_count, body.len()), (1, 23) | (2, 24)) {
        return Err(io::Error::other("unsupported loading99 size"));
    }
    let port = uint(&body[8..10], Width::U16)? as u16;
    if port == 0 {
        return Err(io::Error::other("loading UDP port zero"));
    }
    Ok(port)
}

pub fn peer153(
    template: &[u8],
    key: u32,
    recipient: u8,
    endpoints: &[(u32, u16)],
) -> io::Result<Vec<u8>> {
    if template.len() < 35
        || !matches!(endpoints.len(), 2 | 4 | 8)
        || usize::from(recipient) >= endpoints.len()
    {
        return Err(io::Error::other("unsupported diagnostic peer153"));
    }
    let mut out = template[..35].to_vec();
    out[15..19].copy_from_slice(&put(u64::from(key), Width::U32)?);
    for (slot, remote_endpoint) in endpoints.iter().enumerate() {
        let active = true;
        out.extend(put(u64::from(active), Width::U8)?);
        if active {
            let (ip, port) = if slot != usize::from(recipient) {
                *remote_endpoint
            } else {
                (0, 0)
            };
            if slot != usize::from(recipient) && (ip == 0 || port == 0) {
                return Err(io::Error::other("missing current peer endpoint"));
            }
            for (address, endpoint) in [(ip, port), (0, 0), (0, 0)] {
                out.extend(put(u64::from(address), Width::U32)?);
                out.extend(put(u64::from(endpoint), Width::U16)?);
            }
        }
    }
    for _ in endpoints.len()..26 {
        out.extend(put(0, Width::U8)?);
    }
    Ok(out)
}

/// Explicit slot table: absent slots get only the inactive byte. The first35
/// bytes are the measured branch; self endpoints remain zero.
pub fn peer153_players(
    template: &[u8],
    key: u32,
    recipient: u8,
    players: &[(u8, u32, u16)],
) -> io::Result<Vec<u8>> {
    peer153_for_local_slots(template, key, &[recipient], players)
}

/// Keep each local actor present with zero endpoints so the client retains
/// both actors. A Windows 2P diagnostic with two occupied local rows and no
/// remote peers reached the running game clock. Mixed routing is separate.
pub fn peer153_for_local_slots(
    template: &[u8],
    key: u32,
    local_slots: &[u8],
    players: &[(u8, u32, u16)],
) -> io::Result<Vec<u8>> {
    let local_pair = match local_slots {
        [_] => false,
        [a, b] if a != b => true,
        _ => return Err(io::Error::other("invalid local peer slots")),
    };
    if template.len() < 35 || !(1..=8).contains(&players.len()) {
        return Err(io::Error::other("unsupported player peer roster"));
    }
    let mut slots = std::collections::BTreeMap::new();
    for &(slot, ip, port) in players {
        let valid_endpoint = (ip != 0 && port != 0)
            || (local_pair && local_slots.contains(&slot) && ip == 0 && port == 0);
        if slot >= 8 || !valid_endpoint || slots.insert(slot, (ip, port)).is_some() {
            return Err(io::Error::other("invalid player peer slot/endpoint"));
        }
    }
    if local_slots.iter().any(|slot| !slots.contains_key(slot)) {
        return Err(io::Error::other("peer recipient outside roster"));
    }
    let mut out = template[..35].to_vec();
    out[15..19].copy_from_slice(&put(u64::from(key), Width::U32)?);
    for slot in 0..26 {
        out.extend(put(u64::from(slots.contains_key(&slot)), Width::U8)?);
        if let Some(&(ip, port)) = slots.get(&slot) {
            let (ip, port) = if local_slots.contains(&slot) {
                (0, 0)
            } else {
                (ip, port)
            };
            for (ip, port) in [(ip, port), (0, 0), (0, 0)] {
                out.extend(put(u64::from(ip), Width::U32)?);
                out.extend(put(u64::from(port), Width::U16)?);
            }
        }
    }
    Ok(out)
}

pub fn listing91_title(body: &[u8]) -> io::Result<Vec<u8>> {
    if body.len() < 16 || uint(&body[..2], Width::U16)? != 1 {
        return Err(io::Error::other("listing count"));
    }
    let n = uint(&body[2..6], Width::U32)? as usize;
    if n != body.len() - 6 {
        return Err(io::Error::other("listing blob size"));
    }
    let stream = decode_bytes(&body[6..])?;
    if stream.len() < 16
        || stream[0] != 0x18
        || u32::from_le_bytes(stream[1..5].try_into().expect("checked stream")) as usize != n - 5
        || stream[5] != 0
    {
        return Err(io::Error::other("listing envelope"));
    }
    let row = &stream[6..];
    if row.len() < 32
        || u16::from_le_bytes(row[..2].try_into().expect("checked row")) != 1
        || u32::from_le_bytes(row[2..6].try_into().expect("checked row")) != 1
    {
        return Err(io::Error::other("fixed listing tuple"));
    }
    let len = u32::from_le_bytes(row[6..10].try_into().expect("checked row")) as usize;
    if !(1..=32).contains(&len) || row.len() != 32 + len {
        return Err(io::Error::other("listing title size"));
    }
    Ok(row[10..10 + len].to_vec())
}

pub fn create81_selector(body: &[u8]) -> io::Result<u8> {
    let request = create81(body)?;
    if !request.password.is_empty() {
        return Err(io::Error::other("passworded create81 requires opt-in"));
    }
    Ok(request.team_selector as u8)
}

pub fn selector_reply(body: &[u8], opcode: u32, selector: u8) -> io::Result<Vec<u8>> {
    let offset = match (opcode, body.len()) {
        (86, 11) => 7,
        (87, 7) => 5,
        (180, 3)
            if read_uint(&body[..1], Width::U8).map_err(io::Error::other)? == 0
                && read_uint(&body[2..], Width::U8).map_err(io::Error::other)? == 0 =>
        {
            1
        }
        _ => return Err(io::Error::other("unsupported mode reply")),
    };
    if selector > 1 {
        return Err(io::Error::other("unsupported mode selector"));
    }
    let mut out = body.to_vec();
    out[offset] = put(u64::from(selector), Width::U8)?[0];
    Ok(out)
}

pub fn listing91_replace_title(body: &[u8], title: &[u8]) -> io::Result<Vec<u8>> {
    listing91_title(body)?;
    if !(1..=32).contains(&title.len()) || title.iter().any(|b| *b < 32 || *b == 127) {
        return Err(io::Error::other("listing title bytes"));
    }
    let stream = decode_bytes(&body[6..])?;
    let row = &stream[6..];
    let old = u32::from_le_bytes(row[6..10].try_into().expect("validated row")) as usize;
    let mut updated = row[..6].to_vec();
    updated.extend_from_slice(&(title.len() as u32).to_le_bytes());
    updated.extend_from_slice(title);
    updated.extend_from_slice(&row[10 + old..]);
    let mut blob = vec![0x18];
    blob.extend_from_slice(&((updated.len() + 1) as u32).to_le_bytes());
    blob.push(0);
    blob.extend(updated);
    let mut out = body[..2].to_vec();
    out.extend(put(blob.len() as u64, Width::U32)?);
    out.extend(encode_bytes(&blob)?);
    Ok(out)
}

pub fn join87(template: &[u8], slot: u8) -> io::Result<Vec<u8>> {
    if template.len() != 7 || uint(&template[..1], Width::U8)? != 0 {
        return Err(io::Error::other("wrong join87 template"));
    }
    let mut out = template.to_vec();
    out[1] = put(u64::from(slot), Width::U8)?[0];
    Ok(out)
}

/// CP226 measured list rows, retaining22 opaque bytes without interpretation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListingRow {
    pub session: u16,
    pub room_id: u32,
    pub title: Vec<u8>,
    pub opaque: [u8; 22],
}
impl ListingRow {
    /// KR D9D720 reader sites D9D7E3/D9D817: measured current/capacity.
    /// Native Wine proof: room-membership.md#rust-room-population.
    /// The other20 opaque bytes stay exact.
    pub fn set_population(&mut self, current: usize, capacity: usize) -> io::Result<()> {
        if capacity == 0 || capacity > 26 || current > capacity {
            return Err(io::Error::other("invalid room list population"));
        }
        self.opaque[5] = u8::try_from(current).map_err(io::Error::other)?;
        self.opaque[7] = u8::try_from(capacity).map_err(io::Error::other)?;
        Ok(())
    }

    /// KR D9D720 reader site D9D785 -> `row + 0x60` (`0x811E1D` password prompt gate).
    pub fn set_passworded(&mut self, passworded: bool) {
        self.opaque[0] = u8::from(passworded);
    }

    pub fn is_passworded(&self) -> bool {
        self.opaque[0] != 0
    }
}

/// C→S 83 (`CLobbyRoomUIWnd::OnQuickJoin` at `0x810DE0`):
/// `u8 local_count`, `local_count * u16 ch`, `u16 mode_filter`, `u16 sub_filter`, `u8 flag`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickJoin83 {
    pub characters: Vec<u16>,
    pub mode_filter: u16,
    pub sub_filter: u16,
    pub flag: u8,
}

impl QuickJoin83 {
    pub const OPCODE: u32 = 83;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let Some(first) = body.get(..1) else {
            return Err(io::Error::other("missing quickjoin83 local count"));
        };
        let count = uint(first, Width::U8)? as usize;
        if !(1..=2).contains(&count) || body.len() != 1 + 2 * count + 5 {
            return Err(io::Error::other("unsupported quickjoin83 length"));
        }
        let mut characters = Vec::with_capacity(count);
        for chunk in body[1..1 + 2 * count].as_chunks::<2>().0 {
            characters.push(uint(chunk, Width::U16)? as u16);
        }
        let tail = &body[1 + 2 * count..];
        Ok(Self {
            characters,
            mode_filter: uint(&tail[..2], Width::U16)? as u16,
            sub_filter: uint(&tail[2..4], Width::U16)? as u16,
            flag: uint(&tail[4..5], Width::U8)? as u8,
        })
    }
}

/// C→S 84 (`CLobbyRoomUIWnd` extended quick-join at `0x8112A0`):
/// `u8 local_count`, `local_count * u16 ch`, `u16 a`, `u16 b`, `u16 c`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuickJoin84 {
    pub characters: Vec<u16>,
    pub words: [u16; 3],
}

impl QuickJoin84 {
    pub const OPCODE: u32 = 84;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let Some(first) = body.get(..1) else {
            return Err(io::Error::other("missing quickjoin84 local count"));
        };
        let count = uint(first, Width::U8)? as usize;
        if !(1..=2).contains(&count) || body.len() != 1 + 2 * count + 6 {
            return Err(io::Error::other("unsupported quickjoin84 length"));
        }
        let mut characters = Vec::with_capacity(count);
        for chunk in body[1..1 + 2 * count].as_chunks::<2>().0 {
            characters.push(uint(chunk, Width::U16)? as u16);
        }
        let tail = &body[1 + 2 * count..];
        Ok(Self {
            characters,
            words: [
                uint(&tail[..2], Width::U16)? as u16,
                uint(&tail[2..4], Width::U16)? as u16,
                uint(&tail[4..6], Width::U16)? as u16,
            ],
        })
    }
}

/// S→C 519 (`CLobbyRoomUIWnd::OnQuickJoinTarget` at `0x816820`): `u16 session, u32 room_id`.
pub fn quick_join_target519(session: u16, room_id: u32) -> io::Result<Vec<u8>> {
    if session == 0 || room_id == 0 {
        return Err(io::Error::other("invalid quick join room tuple"));
    }
    room_scalars(&[(session.into(), Width::U16), (room_id.into(), Width::U32)])
}

/// C→S 23 (`CPrepareStage` room invitation at `0xDD520E`):
/// `u16 session`, `u32 room_id`, `string target_name`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomInvite23 {
    pub session: u16,
    pub room_id: u32,
    pub target_name: Vec<u8>,
}

impl RoomInvite23 {
    pub const OPCODE: u32 = 23;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.len() < 9 {
            return Err(io::Error::other("invalid room invite 23 length"));
        }
        let session = uint(&body[..2], Width::U16)? as u16;
        let room_id = uint(&body[2..6], Width::U32)? as u32;
        let tail = &body[6..];
        let (len_bytes, rest) = tail
            .split_at_checked(2)
            .ok_or_else(|| io::Error::other("missing invite target length"))?;
        let n = uint(len_bytes, Width::U16)? as usize;
        if !(1..=32).contains(&n) || rest.len() != n {
            return Err(io::Error::other("invalid invite target length"));
        }
        let target_name = decode_bytes(rest)?;
        Ok(Self {
            session,
            room_id,
            target_name,
        })
    }
}

/// S→C 26 (`CLobbyStage::OnRoomInvite` at `0xDA3B60`, KR `00967` `0x1220520() == 0` branch):
/// `u16 session, u32 room_id, string inviter, string receiver, string password`.
pub fn encode_room_invite26(
    session: u16,
    room_id: u32,
    inviter_name: &[u8],
    receiver_name: &[u8],
    password: &[u8],
) -> io::Result<Vec<u8>> {
    if session == 0
        || room_id == 0
        || inviter_name.is_empty()
        || inviter_name.len() > 32
        || receiver_name.is_empty()
        || receiver_name.len() > 32
        || password.len() > 32
    {
        return Err(io::Error::other("invalid room invite 26 fields"));
    }
    let mut body = room_scalars(&[(session.into(), Width::U16), (room_id.into(), Width::U32)])?;
    for s in [inviter_name, receiver_name] {
        body.extend(put(s.len() as u64, Width::U16)?);
        body.extend(encode_bytes(s)?);
    }
    append_room_string(&mut body, password)?;
    Ok(body)
}

/// C→S 253 (add map bookmark, `0x7F9499` / `0xCBD9F9`) and C→S 254 (remove, `0x7F9519` / `0xCBDA79`).
pub fn decode_map_bookmark_name(body: &[u8]) -> io::Result<String> {
    let (len_bytes, rest) = body
        .split_at_checked(2)
        .ok_or_else(|| io::Error::other("missing map bookmark length"))?;
    let n = uint(len_bytes, Width::U16)? as usize;
    if !(1..=64).contains(&n) || rest.len() != n {
        return Err(io::Error::other("invalid map bookmark length"));
    }
    let raw = decode_bytes(rest)?;
    if !raw.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_') {
        return Err(io::Error::other("invalid map bookmark name bytes"));
    }
    String::from_utf8(raw).map_err(io::Error::other)
}

/// S→C 336 (`CFavoriteMapMgr::OnBookmarkList` at `0xD89470`): `u32 count`, `count * string map_name`.
pub fn encode_map_bookmarks336(names: &[String]) -> io::Result<Vec<u8>> {
    if names.len() > 50 {
        return Err(io::Error::other("map bookmark list exceeds 50-entry cap"));
    }
    let mut out = put(names.len() as u64, Width::U32)?;
    for name in names {
        let raw = name.as_bytes();
        if !(1..=64).contains(&raw.len())
            || !raw.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_')
        {
            return Err(io::Error::other("invalid map bookmark entry"));
        }
        out.extend(put(raw.len() as u64, Width::U16)?);
        out.extend(encode_bytes(raw)?);
    }
    Ok(out)
}
fn row_read(data: &[u8], width: Width) -> io::Result<u64> {
    read_uint(data, width).map_err(io::Error::other)
}
fn row_put(value: u64, width: Width) -> io::Result<Vec<u8>> {
    crate::write_uint(value, width).map_err(io::Error::other)
}
pub fn listing91_from_rows(rows: &[ListingRow]) -> io::Result<Vec<u8>> {
    let count = u16::try_from(rows.len()).map_err(io::Error::other)?;
    let mut out = row_put(u64::from(count), Width::U16)?;
    if rows.is_empty() {
        return Ok(out);
    }
    let mut inner = Vec::new();
    for row in rows {
        if row.session == 0
            || row.room_id == 0
            || !(1..=32).contains(&row.title.len())
            || row.title.iter().any(|c| *c < 32 || *c == 127)
        {
            return Err(io::Error::other("unsupported measured listing row"));
        }
        inner.extend_from_slice(&row.session.to_le_bytes());
        inner.extend_from_slice(&row.room_id.to_le_bytes());
        inner.extend_from_slice(&(row.title.len() as u32).to_le_bytes());
        inner.extend_from_slice(&row.title);
        inner.extend_from_slice(&row.opaque);
    }
    let mut stream = vec![0x18];
    stream.extend_from_slice(&((inner.len() + 1) as u32).to_le_bytes());
    stream.push(0);
    stream.extend(inner);
    out.extend(row_put(stream.len() as u64, Width::U32)?);
    out.extend(encode_bytes(&stream)?);
    Ok(out)
}
pub fn listing91_parse_rows(body: &[u8]) -> io::Result<Vec<ListingRow>> {
    if body.len() < 2 {
        return Err(io::Error::other("count"));
    }
    let count = row_read(&body[..2], Width::U16)? as usize;
    if count == 0 {
        if body.len() != 2 {
            return Err(io::Error::other("empty tail"));
        }
        return Ok(Vec::new());
    }
    if body.len() < 6 {
        return Err(io::Error::other("blob size"));
    }
    let size = row_read(&body[2..6], Width::U32)? as usize;
    if body.len() != 6 + size {
        return Err(io::Error::other("blob length"));
    }
    let stream = decode_bytes(&body[6..])?;
    if size < 6
        || stream[0] != 0x18
        || stream[5] != 0
        || u32::from_le_bytes(stream[1..5].try_into().unwrap()) as usize != size - 5
    {
        return Err(io::Error::other("envelope"));
    }
    let mut cursor = 6;
    let mut rows = Vec::new();
    for _ in 0..count {
        if stream.len() - cursor < 32 {
            return Err(io::Error::other("row prefix"));
        }
        let b = &stream[cursor..];
        let session = u16::from_le_bytes(b[..2].try_into().unwrap());
        let room_id = u32::from_le_bytes(b[2..6].try_into().unwrap());
        let len = u32::from_le_bytes(b[6..10].try_into().unwrap()) as usize;
        if !(1..=32).contains(&len) || b.len() < 32 + len {
            return Err(io::Error::other("row title"));
        }
        rows.push(ListingRow {
            session,
            room_id,
            title: b[10..10 + len].to_vec(),
            opaque: b[10 + len..32 + len].try_into().unwrap(),
        });
        cursor += 32 + len;
    }
    if cursor != stream.len() {
        return Err(io::Error::other("unparsed row bytes"));
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_choice_selectors_preserve_single_player_and_reject_foreign_ordinals() {
        // Raw bytes follow the current static D61890/D61990 writers and
        // 678F10 packer. Second-local vectors are not native runtime evidence.
        for (raw, local, team) in [(0x5a, 0, 0), (0x59, 0, 3), (0x4a, 1, 0), (0x49, 1, 3)] {
            assert_eq!(local_team97(&[raw], 2).unwrap(), (local, team));
            if local == 0 {
                assert_eq!(team97(&[raw]).unwrap(), team);
            } else {
                assert!(team97(&[raw]).is_err());
            }
        }
        assert_eq!(local_character92(&[0x5a, 0xa5, 0x68], 2).unwrap(), (0, 1));
        assert_eq!(local_character92(&[0x5b, 0xa5, 0x68], 2).unwrap(), (1, 1));
        assert!(character92(&[0x5b, 0xa5, 0x68]).is_err());
        for count in [0, 1, 2, 3] {
            assert!(local_team97(&[0x79], count).is_err()); // foreign local ordinal2
            assert!(local_character92(&[0x58, 0xa5, 0x68], count).is_err());
        }
        assert!(local_team97(&[0x48], 2).is_err()); // unsupported team2
        assert!(local_team97(&[0x49, 0], 2).is_err());
        assert!(local_character92(&[0x5b, 0xa5], 2).is_err());
    }

    #[test]
    fn team97_and_player106_support_coloring_two_team_and_four_team_ids() {
        // Live r11 Coloring01:149 Guest B C->S 97 byte 0x5f (unmasked 0x05 -> local=0, team=5).
        assert_eq!(team97(&[0x5f]).unwrap(), 5);
        for (raw, team) in [
            (0x5a, 0),
            (0x5b, 1),
            (0x59, 3),
            (0x5f, 5),
            (0x5c, 6),
            (0x5d, 7),
        ] {
            assert_eq!(team97(&[raw]).unwrap(), team);
        }
        for raw in [0x58, 0x5e] {
            // teams 2 and 4 stay rejected
            assert!(team97(&[raw]).is_err());
        }
        let template = [0u8; 204];
        let body5 = player106_state(&template, 1, 5, false, false).unwrap();
        let body6 = player106_state(&template, 2, 6, true, false).unwrap();
        assert_eq!(uint(&body5[12..16], Width::U32).unwrap() & 0xffff, 5 << 5);
        assert_eq!(
            uint(&body6[12..16], Width::U32).unwrap() & 0xffff,
            4 | (6 << 5)
        );
    }
    #[test]
    fn create81_keeps_the_measured_team_selector_and_cp949_title_bytes() {
        // Existing Windows two-local create81 input, also used by the room
        // service tests. Mutations exercise the parser, not native behavior.
        let captured = "a5796d7ca955561ee3b52b059446e81ae952a56996ca539596ca539496ca539096ca539096ca539596ca539596ca53956935ac6a96ca539596ca539596ca539596ca53955a5a5a5a";
        let mut body: Vec<u8> = captured
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        let request = create81(&body).unwrap();
        assert_eq!(request.team_selector, RoomTeamSelector::Manner);
        assert_eq!(request.title.len(), 16);
        assert!(request.title.iter().any(|byte| !byte.is_ascii()));
        assert_eq!(create81_title(&body).unwrap(), request.title);
        let offset = 8 + request.title.len();
        body[offset..offset + 4].copy_from_slice(&put(0, Width::U32).unwrap());
        assert_eq!(
            create81(&body).unwrap(),
            Create81 {
                title: request.title,
                password: Vec::new(),
                room_mode: request.room_mode,
                team_selector: RoomTeamSelector::Free,
            }
        );
        body[offset..offset + 4].copy_from_slice(&put(2, Width::U32).unwrap());
        assert!(create81(&body).is_err());
        assert!(create81_selector(&body).is_err());
    }

    #[test]
    fn native_six_player_start_retains_map_and_rejects_inconsistent_count() {
        // CP283 native run eca76a98, not an encoder-generated oracle.
        // docs/evidence/rust-service/m7e-selected-rosters.json.
        let captured = "5a96ca534796ca9e8d96ca539596ca539596ca539596ca5395a6f3539597dc539596ca539eff9c2bd0f1ab3ff996fb63f096ca539596ca559596ca539596ca52959635539569ca53959635ac6a96ca539596ca539596cb539496ca539596ca536a6935ac9596ca536a96ca539596c8539596ca52979635539569ca53959635ac6a96ca539596ca539596c9539696ca509596ca536a6935ac9596ca536a96ca539596ce539595ca53919635539569ca53959635ac6a96ca539596ca539597cf539096ca509596ca536a6935ac9596ca536a96ca5395a5695a22a55aa56996ca539396ca528da5695a5a";
        let body: Vec<u8> = captured
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        let parsed = start_layout(&body).unwrap();
        assert_eq!(parsed.count, 6);
        assert_eq!(
            start121_map_context(&body).unwrap(),
            Start121Map {
                map_code: 278,
                name: b"ExVillage01".to_vec(),
                dynamic_index: 0,
                roomtype: 0,
            }
        );
        assert_eq!(start121_map(&body).unwrap(), (278, b"ExVillage01".to_vec()));
        let ordinary = start121_map_component(&body).unwrap();
        let restored = start_layout(&ordinary).unwrap();
        assert_eq!(
            &restored.stream[parsed.name_end + 7..parsed.name_end + 10],
            &[0xff; 3]
        );
        assert_eq!(restored.stream[parsed.rows..], parsed.stream[parsed.rows..]);
        assert_eq!(
            start121_map_context(&ordinary).unwrap(),
            start121_map_context(&body).unwrap()
        );
        assert_eq!(start121_map_component(&ordinary).unwrap(), ordinary);
        // Actual chosen characters/teams are not the retained diagnostic rows.
        assert!(start121_duel(&body).is_err());
        let mut stream = parsed.stream;
        stream[parsed.rows - 5] = 7;
        let mut malformed = body[..5].to_vec();
        malformed.extend(encode_bytes(&stream).unwrap());
        malformed.extend_from_slice(&body[5 + parsed.size..]);
        assert!(start121_map(&malformed).is_err());
    }

    #[test]
    fn four_peer_endpoints_are_distinct_self_zero_and_all_inactive_slots_explicit() {
        let endpoints = [
            (0x0a4d0002, 32001),
            (0x0a4d0003, 32002),
            (0x0a4d0004, 32003),
            (0x0a4d0005, 32004),
        ];
        for recipient in 0..4 {
            let body = peer153(&[0; 97], 12346, recipient, &endpoints).unwrap();
            assert_eq!(body.len(), 133);
            let mut at = 35;
            for (slot, endpoint) in endpoints.iter().enumerate() {
                assert_eq!(uint(&body[at..at + 1], Width::U8).unwrap(), 1);
                at += 1;
                let expected = if slot == usize::from(recipient) {
                    (0, 0)
                } else {
                    *endpoint
                };
                assert_eq!(
                    uint(&body[at..at + 4], Width::U32).unwrap(),
                    u64::from(expected.0)
                );
                assert_eq!(
                    uint(&body[at + 4..at + 6], Width::U16).unwrap(),
                    u64::from(expected.1)
                );
                for offset in [6, 12] {
                    assert_eq!(
                        uint(&body[at + offset..at + offset + 4], Width::U32).unwrap(),
                        0
                    );
                    assert_eq!(
                        uint(&body[at + offset + 4..at + offset + 6], Width::U16).unwrap(),
                        0
                    );
                }
                at += 18;
            }
            for _ in 4..26 {
                assert_eq!(uint(&body[at..at + 1], Width::U8).unwrap(), 0);
                at += 1;
            }
            assert_eq!(at, body.len());
        }
        assert!(peer153(&[0; 97], 12346, 4, &endpoints).is_err());
        assert!(peer153(&[0; 97], 12346, 0, &endpoints[..3]).is_err());
        let mut missing = endpoints;
        missing[1] = (0, 0);
        assert!(peer153(&[0; 97], 12346, 0, &missing).is_err());
        assert_eq!(
            peer153(&[0; 97], 12346, 0, &endpoints[..2]).unwrap().len(),
            97
        );
    }

    #[test]
    fn start121_pets_patches_outer_list_and_keeps_empty_byte_identical() {
        let captured = "5a96ca534796ca9e8d96ca539596ca539596ca539596ca5395a6f3539597dc539596ca539eff9c2bd0f1ab3ff996fb63f096ca539596ca559596ca539596ca52959635539569ca53959635ac6a96ca539596ca539596cb539496ca539596ca536a6935ac9596ca536a96ca539596c8539596ca52979635539569ca53959635ac6a96ca539596ca539596c9539696ca509596ca536a6935ac9596ca536a96ca539596ce539595ca53919635539569ca53959635ac6a96ca539596ca539597cf539096ca509596ca536a6935ac9596ca536a96ca5395a5695a22a55aa56996ca539396ca528da5695a5a";
        let body: Vec<u8> = captured
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        assert_eq!(start121_pets(&body, &[]).unwrap(), body);

        let pet = super::super::PetInfo::for_pet_type(1, b"CookieA").unwrap();
        let projected = start121_pets(&body, &[(0, &pet)]).unwrap();
        assert!(projected.len() > body.len());
        let parsed = start_layout(&body).unwrap();
        let tail_start = 5 + parsed.size;
        assert_eq!(&projected[..tail_start + 3], &body[..tail_start + 3]);
        assert_eq!(&projected[projected.len() - 2..], &body[body.len() - 2..]);
        assert_eq!(
            uint(&projected[tail_start + 3..tail_start + 4], Width::U8).unwrap(),
            1
        );
        assert_eq!(
            uint(&projected[tail_start + 4..tail_start + 6], Width::U16).unwrap(),
            1
        );
        let stream_len =
            uint(&projected[tail_start + 6..tail_start + 10], Width::U32).unwrap() as usize;
        let stream =
            decode_bytes(&projected[tail_start + 10..tail_start + 10 + stream_len]).unwrap();
        assert_eq!(stream[0], 0x18);
        assert_eq!(stream[5], 0);
        let mut inner = &stream[6..];
        let slot = u32::from_le_bytes(inner[..4].try_into().unwrap());
        inner = &inner[4..];
        let decoded = super::super::PetInfo::decode_inner(&mut inner, true).unwrap();
        assert_eq!(slot, 0);
        assert_eq!(decoded, pet);
        assert!(inner.is_empty());

        // Rejects duplicate or out-of-range slots.
        assert!(start121_pets(&body, &[(8, &pet)]).is_err());
        assert!(start121_pets(&body, &[(0, &pet), (0, &pet)]).is_err());
    }

    #[test]
    fn practice_create81_and_lobby_social_room_codecs_round_trip() {
        let mut practice_81 = Vec::new();
        append_room_string(&mut practice_81, b"").unwrap();
        append_room_string(&mut practice_81, b"").unwrap();
        practice_81.extend(put(15, Width::U32).unwrap());
        for _ in 0..11 {
            practice_81.extend(put(0, Width::U32).unwrap());
        }
        for _ in 0..4 {
            practice_81.extend(put(0, Width::U8).unwrap());
        }
        let parsed = create81(&practice_81).unwrap();
        assert_eq!(parsed.title, b"");
        assert_eq!(parsed.room_mode, 15);

        let mut normal_empty = Vec::new();
        append_room_string(&mut normal_empty, b"").unwrap();
        append_room_string(&mut normal_empty, b"").unwrap();
        for _ in 0..12 {
            normal_empty.extend(put(0, Width::U32).unwrap());
        }
        for _ in 0..4 {
            normal_empty.extend(put(0, Width::U8).unwrap());
        }
        assert!(create81(&normal_empty).is_err());

        let mut row = ListingRow {
            session: 3,
            room_id: 7,
            title: b"Secret".to_vec(),
            opaque: [0; 22],
        };
        assert!(!row.is_passworded());
        row.set_passworded(true);
        assert!(row.is_passworded());
        row.set_passworded(false);
        assert!(!row.is_passworded());

        let qj83_bytes: Vec<u8> = [0x5b, 0xa5, 0x69, 0xa5, 0x69, 0xa5, 0x69, 0x5a].into();
        let qj83 = QuickJoin83::decode(&qj83_bytes).unwrap();
        assert_eq!(qj83.characters, vec![0]);
        assert_eq!(qj83.mode_filter, 0);
        assert_eq!(qj83.sub_filter, 0);
        assert_eq!(qj83.flag, 0);

        let mut qj84_bytes = put(1, Width::U8).unwrap();
        for w in [5u64, 0, 1, 2] {
            qj84_bytes.extend(put(w, Width::U16).unwrap());
        }
        let qj84 = QuickJoin84::decode(&qj84_bytes).unwrap();
        assert_eq!(qj84.characters, vec![5]);
        assert_eq!(qj84.words, [0, 1, 2]);

        let qj519 = quick_join_target519(2, 42).unwrap();
        assert_eq!(qj519.len(), 6);
        assert!(quick_join_target519(0, 42).is_err());

        let mut inv23_bytes = room_scalars(&[(3, Width::U16), (9, Width::U32)]).unwrap();
        inv23_bytes.extend(put(7, Width::U16).unwrap());
        inv23_bytes.extend(encode_bytes(b"CookieB").unwrap());
        let inv23 = RoomInvite23::decode(&inv23_bytes).unwrap();
        assert_eq!(inv23.session, 3);
        assert_eq!(inv23.room_id, 9);
        assert_eq!(inv23.target_name, b"CookieB");

        let inv26 = encode_room_invite26(3, 9, b"CookieA", b"CookieB", b"1234").unwrap();
        assert_eq!(inv26.len(), 2 + 4 + (2 + 7) + (2 + 7) + (2 + 4));
        let mut tail = &inv26[6 + 9 + 9..];
        assert_eq!(room_string(&mut tail).unwrap(), b"1234");
        assert!(tail.is_empty());
        assert!(encode_room_invite26(0, 9, b"CookieA", b"CookieB", b"").is_err());

        let mut bm = put(8, Width::U16).unwrap();
        bm.extend(encode_bytes(b"Forest07").unwrap());
        assert_eq!(decode_map_bookmark_name(&bm).unwrap(), "Forest07");
        let list336 =
            encode_map_bookmarks336(&["Forest07".to_string(), "MonGolem01".to_string()]).unwrap();
        assert_eq!(uint(&list336[..4], Width::U32).unwrap(), 2);
    }

    #[test]
    fn fanfare_zero_is_enabled_without_touching_identity_or_packed_state() {
        let mut body = vec![0x5a; 204];
        let baseline = body.clone();
        assert!(set_player106_fanfare(&mut body, 999).is_err());
        assert_eq!(body, baseline);
        set_player106_fanfare(&mut body, 0).unwrap();
        assert_eq!(uint(&body[5..6], Width::U8).unwrap(), 1);
        assert_eq!(uint(&body[8..12], Width::U32).unwrap(), 0);
        assert_eq!(body[..5], baseline[..5]);
        assert_eq!(body[6..8], baseline[6..8]);
        assert_eq!(body[12..], baseline[12..]);
    }

    #[test]
    fn player106_state_accepts_all_8_color_swatches_and_rejects_out_of_range_team() {
        let mut tpl = vec![0u8; 200];
        tpl[1..5].copy_from_slice(&put(1001, Width::U32).unwrap());
        for team in 0u8..=15 {
            let encoded = player106_state(&tpl, 1, team, false, false)
                .unwrap_or_else(|e| panic!("team {team} should be accepted (DEF-7F-02): {e}"));
            let flags = uint(&encoded[12..16], Width::U32).unwrap();
            assert_eq!((flags >> 5) & 0x1f, u64::from(team));
        }
        assert!(player106_state(&tpl, 1, 16, false, false).is_err());
    }
}
