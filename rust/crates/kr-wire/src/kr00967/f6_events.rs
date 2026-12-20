//! KR 00967 F6 event anchors from p233 (`kr_static`, pending live Wine capture).
//! See `docs/protocol/f5-f6-f7-ingame-wire-re.md` and
//! `docs/evidence/content/f5-f6-f7-ingame-wire-re.json` (IDA DB SHA-256
//! `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`).
//! These entries establish neither a live dispatch route nor server policy.

#![deny(unsafe_code)]

use crate::{CodecError, Width, read_uint, write_uint};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F6EventWireStatus {
    /// A bounded body or prefix codec follows the static reader order.
    StaticCandidatePendingCapture,
    /// Static anchor only; this entry has no payload codec.
    UnmeasuredPendingCapture,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F6StageKind {
    GameStage,
    LobbyStage,
}

impl F6StageKind {
    /// `CGameStage::OnPacket` or the `CStage::OnPacket` lobby dispatch path.
    pub const fn dispatcher_va(self) -> u32 {
        match self {
            Self::GameStage => 0xE5D3A0,
            Self::LobbyStage => 0xD68C90,
        }
    }
}

/// p233 names both tables for `CGameStage::OnPacket` without mapping them per opcode.
pub const C_GAME_STAGE_JUMP_TABLE_VAS: [u32; 2] = [0xE5DF9C, 0xE5E0DC];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct F6EventAnchor {
    pub stage: F6StageKind,
    pub opcode: u16,
    pub handler_va: u32,
    /// `None` when p233 does not pin a jump table for this opcode.
    pub jump_table_va: Option<u32>,
    pub status: F6EventWireStatus,
    pub note: &'static str,
}

impl F6EventAnchor {
    const fn unmeasured(
        stage: F6StageKind,
        opcode: u16,
        handler_va: u32,
        note: &'static str,
    ) -> Self {
        Self {
            stage,
            opcode,
            handler_va,
            jump_table_va: match stage {
                F6StageKind::GameStage => Some(C_GAME_STAGE_JUMP_TABLE_VAS[0]),
                F6StageKind::LobbyStage => None,
            },
            status: F6EventWireStatus::UnmeasuredPendingCapture,
            note,
        }
    }
}

use F6StageKind::{GameStage, LobbyStage};

pub static F6_EVENT_ANCHORS: &[F6EventAnchor] = &[
    F6EventAnchor::unmeasured(
        GameStage,
        321,
        0xE6AA90,
        "Event ID <= 0x14E; accepting stage entity triggers C->S 174.",
    ),
    F6EventAnchor::unmeasured(GameStage, 322, 0xE6AEB0, "Shared event reward reader."),
    F6EventAnchor::unmeasured(GameStage, 323, 0xE6AEB0, "Shared event reward reader."),
    F6EventAnchor::unmeasured(GameStage, 548, 0xE69440, "Conditional reward fields."),
    F6EventAnchor::unmeasured(
        GameStage,
        549,
        0xE69D30,
        "Delegates to event state routine.",
    ),
    F6EventAnchor {
        stage: GameStage,
        opcode: Stage553EventCandidate::OPCODE,
        handler_va: 0xE69D80,
        jump_table_va: Some(C_GAME_STAGE_JUMP_TABLE_VAS[0]),
        status: Stage553EventCandidate::STATUS,
        note: "Reads u8, u16, u8.",
    },
    F6EventAnchor::unmeasured(GameStage, 566, 0xE6D830, "Conditional RPG reward fields."),
    F6EventAnchor::unmeasured(GameStage, 568, 0xE75C90, "Stage status depends on branch."),
    F6EventAnchor::unmeasured(GameStage, 569, 0xE76ED0, "Stage status depends on branch."),
    F6EventAnchor::unmeasured(GameStage, 574, 0xE75CB0, "Stage status depends on branch."),
    F6EventAnchor::unmeasured(GameStage, 576, 0xE763A0, "Stage status depends on branch."),
    F6EventAnchor::unmeasured(GameStage, 577, 0xE760B0, "Stage status depends on branch."),
    F6EventAnchor::unmeasured(LobbyStage, 408, 0xD7B2B0, "Status branches 0..=5."),
    F6EventAnchor::unmeasured(LobbyStage, 409, 0xD7B5D0, "Leading u8 must be nonzero."),
    F6EventAnchor::unmeasured(LobbyStage, 413, 0xD7B2B0, "Status branches 0..=5."),
    F6EventAnchor::unmeasured(LobbyStage, 414, 0xD7C2C0, "Mode gate: 11, 14, or 21."),
    F6EventAnchor {
        stage: LobbyStage,
        opcode: Lobby418PrefixCandidate::OPCODE,
        handler_va: 0xD852C0,
        jump_table_va: None,
        status: Lobby418PrefixCandidate::STATUS,
        note: "Reads a u8, u16, u32 prefix; remaining fields depend on the branch.",
    },
    F6EventAnchor::unmeasured(
        LobbyStage,
        419,
        0xD852C0,
        "Shares the u8, u16, u32 prefix reader; remaining fields depend on the branch.",
    ),
];

/// Looks up static metadata by stage and opcode without enabling dispatch.
pub fn f6_event_anchor(stage: F6StageKind, opcode: u16) -> Option<&'static F6EventAnchor> {
    F6_EVENT_ANCHORS
        .iter()
        .find(|anchor| anchor.stage == stage && anchor.opcode == opcode)
}

fn exact_body<const N: usize>(body: &[u8]) -> Result<&[u8; N], CodecError> {
    body.try_into().map_err(|_| {
        if body.len() < N {
            CodecError::TruncatedEof
        } else {
            CodecError::InvalidLength
        }
    })
}

/// Static body candidate for opcode 553; field meanings remain unverified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stage553EventCandidate {
    pub flag_a: u8,
    pub value: u16,
    pub flag_b: u8,
}

impl Stage553EventCandidate {
    pub const OPCODE: u16 = 553;
    pub const STATUS: F6EventWireStatus = F6EventWireStatus::StaticCandidatePendingCapture;

    pub fn encode(self) -> Result<Vec<u8>, CodecError> {
        let mut body = Vec::with_capacity(4);
        body.extend(write_uint(self.flag_a.into(), Width::U8)?);
        body.extend(write_uint(self.value.into(), Width::U16)?);
        body.extend(write_uint(self.flag_b.into(), Width::U8)?);
        Ok(body)
    }

    pub fn decode(body: &[u8]) -> Result<Self, CodecError> {
        let body = exact_body::<4>(body)?;
        Ok(Self {
            flag_a: read_uint(&body[..1], Width::U8)? as u8,
            value: read_uint(&body[1..3], Width::U16)? as u16,
            flag_b: read_uint(&body[3..], Width::U8)? as u8,
        })
    }
}

/// Static prefix candidate for opcode 418; branch-dependent fields are opaque.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lobby418PrefixCandidate {
    pub kind: u8,
    pub param: u16,
    pub value: u32,
}

impl Lobby418PrefixCandidate {
    pub const OPCODE: u16 = 418;
    pub const STATUS: F6EventWireStatus = F6EventWireStatus::StaticCandidatePendingCapture;

    pub fn encode_prefix(self) -> Result<Vec<u8>, CodecError> {
        let mut prefix = Vec::with_capacity(7);
        prefix.extend(write_uint(self.kind.into(), Width::U8)?);
        prefix.extend(write_uint(self.param.into(), Width::U16)?);
        prefix.extend(write_uint(self.value.into(), Width::U32)?);
        Ok(prefix)
    }

    /// Expects exactly the seven prefix bytes, excluding any branch fields.
    pub fn decode_prefix(prefix: &[u8]) -> Result<Self, CodecError> {
        let prefix = exact_body::<7>(prefix)?;
        Ok(Self {
            kind: read_uint(&prefix[..1], Width::U8)? as u8,
            param: read_uint(&prefix[1..3], Width::U16)? as u16,
            value: read_uint(&prefix[3..], Width::U32)? as u32,
        })
    }
}

use super::f4_shop_mypage::{Reader, Writer};
use std::io;

/// Direction and consumer bounds are part of the p466 contract. Nested
/// seasonal records are preserved as bytes until independently verified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeasonalBufferRoute {
    CAPassRequest,
    CAPassReply,
    MagicMarketRequest,
    MagicMarketReply,
}

impl SeasonalBufferRoute {
    pub const fn opcode(self) -> u32 {
        match self {
            Self::CAPassRequest => 668,
            Self::CAPassReply => 661,
            Self::MagicMarketRequest => 667,
            Self::MagicMarketReply => 672,
        }
    }

    const fn valid_tag(self, tag: u32) -> bool {
        match self {
            Self::CAPassRequest => matches!(tag, 0..=3),
            Self::CAPassReply => matches!(tag, 0..=9),
            Self::MagicMarketRequest => matches!(tag, 0..=4),
            Self::MagicMarketReply => matches!(tag, 0..=17),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeasonalBuffer {
    pub tag: u32,
    pub payload: Vec<u8>,
}

fn bad_seasonal_body() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid seasonal body")
}

impl SeasonalBuffer {
    pub fn decode(route: SeasonalBufferRoute, body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let tag = input.u32()?;
        if !route.valid_tag(tag) {
            return Err(bad_seasonal_body());
        }
        let payload = input.blob()?;
        input.finish()?;
        Ok(Self { tag, payload })
    }

    pub fn encode(&self, route: SeasonalBufferRoute) -> io::Result<Vec<u8>> {
        if !route.valid_tag(self.tag) {
            return Err(bad_seasonal_body());
        }
        let mut out = Writer::default();
        out.u32(self.tag)?;
        out.blob(&self.payload)?;
        Ok(out.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MagicBookReplyKind {
    Open,
    Listings,
    Case453,
    Case454,
}

impl MagicBookReplyKind {
    pub const fn opcode(self) -> u32 {
        match self {
            Self::Open => 450,
            Self::Listings => 451,
            Self::Case453 => 453,
            Self::Case454 => 454,
        }
    }

    const fn has_status_prefix(self) -> bool {
        matches!(self, Self::Open | Self::Listings)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MagicBookReply {
    Status {
        status: u8,
        payload: Option<Vec<u8>>,
    },
    /// Entire encoded body of a separately dispatched, unresolved reader.
    Opaque(Vec<u8>),
}

impl MagicBookReply {
    pub fn decode(kind: MagicBookReplyKind, body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        if !kind.has_status_prefix() {
            return Ok(Self::Opaque(body.to_vec()));
        }
        let status = input.u8()?;
        let payload = if status == 0 {
            None
        } else {
            Some(input.blob()?)
        };
        input.finish()?;
        Ok(Self::Status { status, payload })
    }

    pub fn encode(&self, kind: MagicBookReplyKind) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::Status { status, payload }
                if kind.has_status_prefix() && (*status != 0) == payload.is_some() =>
            {
                out.u8(*status)?;
                if let Some(payload) = payload {
                    out.blob(payload)?;
                }
            }
            Self::Opaque(bytes) if !kind.has_status_prefix() => {
                out.check_capacity(bytes.len())?;
                out.0.extend_from_slice(bytes);
            }
            _ => return Err(bad_seasonal_body()),
        }
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FishingReply651 {
    pub tag: u32,
    /// Encoded tag-specific fields. p466 does not establish their layout.
    pub encoded_tail: Vec<u8>,
}

impl FishingReply651 {
    pub const OPCODE: u32 = 651;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let tag = input.u32()?;
        if tag > 8 {
            return Err(bad_seasonal_body());
        }
        Ok(Self {
            tag,
            encoded_tail: input.0.to_vec(),
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.tag > 8 {
            return Err(bad_seasonal_body());
        }
        let mut out = Writer::default();
        out.u32(self.tag)?;
        out.check_capacity(self.encoded_tail.len())?;
        out.0.extend_from_slice(&self.encoded_tail);
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MagicMarketError673 {
    pub message: Vec<u8>,
}

impl MagicMarketError673 {
    pub const OPCODE: u32 = 673;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let message = input.string()?;
        input.finish()?;
        Ok(Self { message })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.string(&self.message)?;
        Ok(out.0)
    }
}

// ============================================================================
// Wave 3A Live Interactive Event Schemas (`kr-full.exe` 0x18 CISmartStream)
// ============================================================================

use super::custom_map::{decode_smart_stream_18, encode_smart_stream_18_raw};

fn push_str32(out: &mut Vec<u8>, text: &[u8]) -> io::Result<()> {
    if text.len() > 512 || text.contains(&0) {
        return Err(bad_seasonal_body());
    }
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text);
    Ok(())
}

#[cfg(test)]
fn read_str32(input: &mut &[u8]) -> io::Result<Vec<u8>> {
    let (len_b, rest) = input.split_at_checked(4).ok_or_else(bad_seasonal_body)?;
    let len = u32::from_le_bytes(len_b.try_into().expect("4B")) as usize;
    if len > 512 {
        return Err(bad_seasonal_body());
    }
    let (s, tail) = rest.split_at_checked(len).ok_or_else(bad_seasonal_body)?;
    if s.contains(&0) {
        return Err(bad_seasonal_body());
    }
    *input = tail;
    Ok(s.to_vec())
}

/// `S->C 277` (`0x00D6A2CD -> 0x012B36C0`): populates `CQuestTable`
/// (`[0x19D89AC + 0x2A8]`) so `CQuestDlg` (`0x012B89EF`) resolves each
/// `quest_id` to its client `.luc` quest script (`Quest/c<Name>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuestTableRow277 {
    pub quest_id: u32,
    pub script_name: Vec<u8>,
    pub flag: u8,
}

pub fn encode_quest_table_277(rows: &[QuestTableRow277]) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.count32(rows.len())?;
    for row in rows {
        out.u32(row.quest_id)?;
        out.string(&row.script_name)?;
        out.u8(row.flag)?;
    }
    Ok(out.0)
}

pub fn decode_quest_table_277(body: &[u8]) -> io::Result<Vec<QuestTableRow277>> {
    let mut input = Reader::new(body)?;
    let rows = input.list32(7, |r| {
        Ok(QuestTableRow277 {
            quest_id: r.u32()?,
            script_name: r.string()?,
            flag: r.u8()?,
        })
    })?;
    input.finish()?;
    Ok(rows)
}

/// 48-byte `QuestEntry` (`0x0087F5E0`, read raw `0x30` bytes at `0x012BB3F5`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuestEntry48 {
    pub quest_id: u32,
    pub steps: [u32; 6],
    /// `0` = available, `1` = active, `2` = completable/claimable, `3` = completed.
    pub state: u32,
    pub reward_lucci: u32,
    pub reward_exp: u32,
    pub reward_item_id: u32,
    pub is_new: u8,
    pub is_repeat: u8,
}

impl QuestEntry48 {
    pub fn to_bytes(self) -> [u8; 48] {
        let mut out = [0u8; 48];
        out[0..4].copy_from_slice(&self.quest_id.to_le_bytes());
        for (i, &val) in self.steps.iter().enumerate() {
            out[4 + i * 4..8 + i * 4].copy_from_slice(&val.to_le_bytes());
        }
        out[28..32].copy_from_slice(&self.state.to_le_bytes());
        out[32..36].copy_from_slice(&self.reward_lucci.to_le_bytes());
        out[36..40].copy_from_slice(&self.reward_exp.to_le_bytes());
        out[40..44].copy_from_slice(&self.reward_item_id.to_le_bytes());
        out[44] = self.is_new;
        out[45] = self.is_repeat;
        out
    }

    pub fn from_bytes(bytes: &[u8; 48]) -> Self {
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("4B"));
        Self {
            quest_id: word(0),
            steps: [word(4), word(8), word(12), word(16), word(20), word(24)],
            state: word(28),
            reward_lucci: word(32),
            reward_exp: word(36),
            reward_item_id: word(40),
            is_new: bytes[44],
            is_repeat: bytes[45],
        }
    }
}

/// Encodes `S->C 273` (`0x00CE1C8F -> 0x012BB330` + `0x012BB6D6` + `0x00CE1DA9`):
/// `u8 user_idx, u32 active_quest_id, u32 count, blob32[count * 48B], u32(0), blob32[scripts + 0u32], u8(0)`.
pub fn encode_quest_list_273(
    user_idx: u8,
    active_quest_id: u32,
    entries: &[QuestEntry48],
    scripts: &[(u32, &[u8])],
) -> io::Result<Vec<u8>> {
    let mut entries_inner = Vec::with_capacity(entries.len() * 48);
    for entry in entries {
        entries_inner.extend_from_slice(&entry.to_bytes());
    }
    let entries_stream = encode_smart_stream_18_raw(&entries_inner)?;

    let mut scripts_inner = Vec::with_capacity(scripts.len() * 24 + 4);
    for &(qid, name) in scripts {
        if qid == 0 || name.starts_with(b"CAHero") || name.starts_with(b"PCRoom") {
            return Err(bad_seasonal_body());
        }
        scripts_inner.extend_from_slice(&qid.to_le_bytes());
        push_str32(&mut scripts_inner, name)?;
    }
    scripts_inner.extend_from_slice(&0u32.to_le_bytes());
    let scripts_stream = encode_smart_stream_18_raw(&scripts_inner)?;

    let mut out = Writer::default();
    out.u8(user_idx)?;
    out.u32(active_quest_id)?;
    out.count32(entries.len())?;
    out.blob(&entries_stream)?;
    out.u32(0)?;
    out.blob(&scripts_stream)?;
    out.u8(0)?;
    Ok(out.0)
}

/// Encodes `S->C 274` (`0x00CE2304`): `u8 user_idx, u32 count, blob32[count * 48B]`.
pub fn encode_quest_update_274(user_idx: u8, entries: &[QuestEntry48]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(entries.len() * 48);
    for entry in entries {
        inner.extend_from_slice(&entry.to_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u8(user_idx)?;
    out.count32(entries.len())?;
    out.blob(&stream)?;
    Ok(out.0)
}

/// Encodes `S->C 276` (`0x00CE74B0`): `u8 user_idx, blob32[48B]`.
pub fn encode_quest_single_276(user_idx: u8, entry: &QuestEntry48) -> io::Result<Vec<u8>> {
    let stream = encode_smart_stream_18_raw(&entry.to_bytes())?;
    let mut out = Writer::default();
    out.u8(user_idx)?;
    out.blob(&stream)?;
    Ok(out.0)
}

/// Encodes `S->C 674` (`0x00D02B00 -> 0x00507420`): `u32 sub(2), blob32[str32 msg, 12 * u32_le]`.
pub fn encode_quest_reward_674(message: &[u8], words: &[u32; 12]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(64);
    push_str32(&mut inner, message)?;
    for &w in words {
        inner.extend_from_slice(&w.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u32(2)?;
    out.blob(&stream)?;
    Ok(out.0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuestClientRequest {
    LuaTrigger44 {
        flag: u8,
        script_code: u32,
        action_id: u32,
        extra: u32,
    },
    StepProgress45 {
        user_idx: u8,
        quest_id: u32,
        progress_arg: u32,
    },
    Accept46 {
        user_idx: u8,
        quest_id: u32,
    },
    Query47 {
        raw: Vec<u8>,
    },
    Claim48 {
        user_idx: u8,
        quest_id: u32,
        reward_arg: u32,
    },
    Cancel49 {
        user_idx: u8,
        quest_id: u32,
    },
    SyncTable50 {
        quest_ids: Vec<u32>,
    },
    SelectClaim764 {
        user_idx: u8,
        quest_id: u32,
        reward_choice: u32,
    },
    Refresh765 {
        user_idx: u8,
        quest_id: u32,
    },
}

impl QuestClientRequest {
    pub const fn recognizes(opcode: u32) -> bool {
        matches!(opcode, 44..=50 | 764 | 765)
    }

    pub fn decode(opcode: u32, body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let req = match opcode {
            44 => Self::LuaTrigger44 {
                flag: r.u8()?,
                script_code: r.u32()?,
                action_id: r.u32()?,
                extra: r.u32()?,
            },
            45 => Self::StepProgress45 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
                progress_arg: r.u32()?,
            },
            46 => Self::Accept46 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
            },
            47 => {
                if body.len() > 64 {
                    return Err(bad_seasonal_body());
                }
                return Ok(Self::Query47 { raw: body.to_vec() });
            }
            48 => Self::Claim48 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
                reward_arg: r.u32()?,
            },
            49 => Self::Cancel49 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
            },
            50 => Self::SyncTable50 {
                quest_ids: r.list32(4, Reader::u32)?,
            },
            764 => Self::SelectClaim764 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
                reward_choice: r.u32()?,
            },
            765 => Self::Refresh765 {
                user_idx: r.u8()?,
                quest_id: r.u32()?,
            },
            _ => return Err(bad_seasonal_body()),
        };
        r.finish()?;
        Ok(req)
    }
}

/// Decodes `C->S 512` (`0x00C2FAB0` `CRPGQuestDlg::OnCreate`:
/// `WriteI8(7), WriteI8(0), WriteI16(0), WriteI8(local_count), WriteI8(0)`).
/// Returns `Ok(Some(local_count))` for Quest dialog open, or `Ok(None)` for unrelated `512` probes.
pub fn decode_quest_dlg_open_512(body: &[u8]) -> io::Result<Option<u8>> {
    if body.len() != 6 {
        return Ok(None);
    }
    let mut r = Reader::new(body)?;
    let cmd = r.u8()?;
    let sub0 = r.u8()?;
    let sub1 = r.u16()?;
    let local_count = r.u8()?;
    let zero = r.u8()?;
    r.finish()?;
    if cmd == 7 && sub0 == 0 && sub1 == 0 && zero == 0 {
        Ok(Some(local_count))
    } else {
        Ok(None)
    }
}

/// Decodes `C->S 759` (`0x009D2CAF` / `0x009D2D2E` / `0x009CE535` / `0x009CA997` / `0x009DCC40`).
///
/// Verified actions:
/// - `0`: Open `CDailyMissionDlg` (`u16(0), u8(user_idx)`, 3B)
/// - `1`: Silent stage-enter sync (`u16(1), u8(user_idx)`, 3B)
/// - `2`: Claim mission reward (`u16(2), u8(user_idx), u32(mission_id)`, 7B)
/// - `3`: Midnight rollover refresh (`u16(3), u8(user_idx)`, 3B)
/// - `4`: Shop purchase with DMPoint coins (`u16(4), u8(user_idx), u32(stock_id)`, 7B)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DailyMissionRequest759 {
    Open { user_idx: u8 },
    Sync { user_idx: u8 },
    Claim { user_idx: u8, mission_id: u32 },
    DayRolloverRefresh { user_idx: u8 },
    ShopBuy { user_idx: u8, stock_id: u32 },
}

impl DailyMissionRequest759 {
    pub const OPCODE: u32 = 759;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let action = r.u16()?;
        let user_idx = r.u8()?;
        if user_idx > 1 {
            return Err(bad_seasonal_body());
        }
        let req = match action {
            0 => Self::Open { user_idx },
            1 => Self::Sync { user_idx },
            2 => {
                let mission_id = r.u32()?;
                Self::Claim {
                    user_idx,
                    mission_id,
                }
            }
            3 => Self::DayRolloverRefresh { user_idx },
            4 => {
                let stock_id = r.u32()?;
                Self::ShopBuy { user_idx, stock_id }
            }
            _ => return Err(bad_seasonal_body()),
        };
        r.finish()?;
        Ok(req)
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        match self {
            Self::Open { user_idx } => {
                w.u16(0)?;
                w.u8(user_idx)?;
            }
            Self::Sync { user_idx } => {
                w.u16(1)?;
                w.u8(user_idx)?;
            }
            Self::Claim {
                user_idx,
                mission_id,
            } => {
                w.u16(2)?;
                w.u8(user_idx)?;
                w.u32(mission_id)?;
            }
            Self::DayRolloverRefresh { user_idx } => {
                w.u16(3)?;
                w.u8(user_idx)?;
            }
            Self::ShopBuy { user_idx, stock_id } => {
                w.u16(4)?;
                w.u8(user_idx)?;
                w.u32(stock_id)?;
            }
        }
        Ok(w.0)
    }
}

/// Legacy helper kept for existing tests; delegates to [`DailyMissionRequest759::decode`].
pub fn decode_daily_mission_759(body: &[u8]) -> io::Result<(u16, u8)> {
    let mut r = Reader::new(body)?;
    let action = r.u16()?;
    let tab = r.u8()?;
    r.finish()?;
    if action > 2 || tab > 1 {
        return Err(bad_seasonal_body());
    }
    Ok((action, tab))
}

/// `C->S 549` (`3B` Attendance / DailyMission query & check-in stamp).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttendanceRequest549 {
    pub action: u8,
    pub tab: u8,
    pub day_or_flag: u8,
}

impl AttendanceRequest549 {
    pub const OPCODE: u32 = 549;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let req = Self {
            action: r.u8()?,
            tab: r.u8()?,
            day_or_flag: r.u8()?,
        };
        r.finish()?;
        if req.action > 2 || req.tab > 1 {
            return Err(bad_seasonal_body());
        }
        Ok(req)
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.action)?;
        out.u8(self.tab)?;
        out.u8(self.day_or_flag)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttendanceDayEntry {
    pub day_no: u32,
    pub reward_sys_id: u32,
    pub label: Vec<u8>,
    pub qty: u32,
    pub state: u32,
    pub extra_b: u32,
    pub desc: Vec<u8>,
    pub extra_c: u32,
}

/// `S->C 712` (`0x009D3420 -> 0x009D39E0` / `0x009D3720`):
/// `u16 sub_cmd, u8 show_ui, u8 tab_idx, blob32[count * AttendanceDayEntry], u32 tail_count(0)`.
pub fn encode_attendance_712(
    sub_cmd: u16,
    show_ui: bool,
    tab_idx: u8,
    days: &[AttendanceDayEntry],
) -> io::Result<Vec<u8>> {
    if sub_cmd > 5 || tab_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut inner = Vec::with_capacity(4 + days.len() * 40);
    inner.extend_from_slice(&(days.len() as u32).to_le_bytes());
    for d in days {
        inner.extend_from_slice(&d.day_no.to_le_bytes());
        inner.extend_from_slice(&d.reward_sys_id.to_le_bytes());
        push_str32(&mut inner, &d.label)?;
        inner.extend_from_slice(&d.qty.to_le_bytes());
        inner.extend_from_slice(&d.state.to_le_bytes());
        inner.extend_from_slice(&d.extra_b.to_le_bytes());
        push_str32(&mut inner, &d.desc)?;
        inner.extend_from_slice(&d.extra_c.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u16(sub_cmd)?;
    out.u8(u8::from(show_ui))?;
    out.u8(tab_idx)?;
    out.blob(&stream)?;
    out.u32(0)?;
    Ok(out.0)
}

/// `S->C 713` (`0x009D34D0`): `u32 remaining_missions, u32 claimable_rewards`.
pub fn encode_attendance_gauge_713(current: u32, target: u32) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u32(current)?;
    out.u32(target)?;
    Ok(out.0)
}

/// Shop item entry inside `S->C 712 sub_cmd 0/1` (`0x009D4BA0` `stDailyMissionStock`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyMissionStockEntry {
    pub stock_id: u32,
    pub sys_item_id: u32,
    pub name: Vec<u8>,
    pub qty: u32,
    pub period_days: u32,
    pub cost_coins: u32,
    pub desc: Vec<u8>,
    pub sort_order: u32,
}

/// Mission row in `S->C 712 sub_cmd 0/1/3/4` (`0x009D4B20` `stDailyMissionUserData`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DailyMissionUserEntry {
    pub mission_id: u32,
    /// Suffix for `DailyMission_Mission_<key>` & `DailyMission_Guide_<key>` in `csysstr.ssd`.
    pub key_suffix: Vec<u8>,
    pub is_rewarded: bool,
    pub progress: u32,
    pub goal: u32,
    pub reward_coins: u32,
    pub expire_ymd_hms: [u16; 6],
}

fn write_daily_mission_user_entry(out: &mut Writer, m: &DailyMissionUserEntry) -> io::Result<()> {
    out.u32(m.mission_id)?;
    out.string(&m.key_suffix)?;
    out.u8(u8::from(m.is_rewarded))?;
    out.u32(m.progress)?;
    out.u32(m.goal)?;
    out.u32(m.reward_coins)?;
    for w in m.expire_ymd_hms {
        out.u16(w)?;
    }
    out.u32(0)?;
    Ok(())
}

/// `S->C 712 sub_cmd 0` (`0x009D3720` open) or `sub_cmd 1` (`0x009D39E0` silent sync).
pub fn encode_daily_mission_open_712(
    sub_cmd: u16,
    show_ui: bool,
    user_idx: u8,
    stocks: &[DailyMissionStockEntry],
    missions: &[DailyMissionUserEntry],
) -> io::Result<Vec<u8>> {
    if sub_cmd > 1 || user_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut inner = Vec::with_capacity(4 + stocks.len() * 48);
    inner.extend_from_slice(&(stocks.len() as u32).to_le_bytes());
    for s in stocks {
        inner.extend_from_slice(&s.stock_id.to_le_bytes());
        inner.extend_from_slice(&s.sys_item_id.to_le_bytes());
        push_str32(&mut inner, &s.name)?;
        inner.extend_from_slice(&s.qty.to_le_bytes());
        inner.extend_from_slice(&s.period_days.to_le_bytes());
        inner.extend_from_slice(&s.cost_coins.to_le_bytes());
        push_str32(&mut inner, &s.desc)?;
        inner.extend_from_slice(&s.sort_order.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u16(sub_cmd)?;
    out.u8(u8::from(show_ui))?;
    out.u8(user_idx)?;
    out.blob(&stream)?;
    out.u32(u32::try_from(missions.len()).map_err(|_| bad_seasonal_body())?)?;
    for m in missions {
        write_daily_mission_user_entry(&mut out, m)?;
    }
    Ok(out.0)
}

/// `S->C 712 sub_cmd 2` (`0x009D3C30`): update Daily Mission coin (`DMPoint`) balance.
pub fn encode_daily_mission_coin_712_sub2(user_idx: u8, coin_count: u32) -> io::Result<Vec<u8>> {
    if user_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut out = Writer::default();
    out.u16(2)?;
    out.u8(user_idx)?;
    out.u32(coin_count)?;
    Ok(out.0)
}

/// `S->C 712 sub_cmd 3` (`0x009D3CC0`): mission claim reward ack + updated mission row.
pub fn encode_daily_mission_claim_712_sub3(
    user_idx: u8,
    new_coin_count: u32,
    mission: &DailyMissionUserEntry,
) -> io::Result<Vec<u8>> {
    if user_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut out = Writer::default();
    out.u16(3)?;
    out.u8(user_idx)?;
    out.u32(new_coin_count)?;
    write_daily_mission_user_entry(&mut out, mission)?;
    Ok(out.0)
}

/// `S->C 712 sub_cmd 4` (`0x009D3DE0`): mission list refresh (day rollover).
pub fn encode_daily_mission_list_712_sub4(
    user_idx: u8,
    missions: &[DailyMissionUserEntry],
) -> io::Result<Vec<u8>> {
    if user_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut out = Writer::default();
    out.u16(4)?;
    out.u8(user_idx)?;
    out.u32(u32::try_from(missions.len()).map_err(|_| bad_seasonal_body())?)?;
    for m in missions {
        write_daily_mission_user_entry(&mut out, m)?;
    }
    Ok(out.0)
}

/// `S->C 712 sub_cmd 5` (`0x009D3EA0`): Daily Mission Shop purchase reply.
/// `result_code`: `5` = success (`DailyMission_PurchaseSuccess`), `1` = bag full, `2` = not enough coins.
pub fn encode_daily_mission_buy_712_sub5(
    result_code: u32,
    user_idx: u8,
    stock_id: u32,
    new_coin_count: u32,
) -> io::Result<Vec<u8>> {
    if user_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut out = Writer::default();
    out.u16(5)?;
    out.u32(result_code)?;
    out.u8(user_idx)?;
    out.u32(stock_id)?;
    out.u32(new_coin_count)?;
    Ok(out.0)
}

/// `CA Pass` (`C->S 668` / `S->C 661` `u32 tag + blob32` inner `0x18` encoders).
/// Verified against `CA.exe` `CCAPassMgr::OnPacket` (`0x009599C0`, tags `0..=9`).
///
/// `S->C 661 tag 2` (`0x0095A340 -> 0x005027F0`): CAPass Coin Shop category tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaPassStoreMenuEntry {
    pub menu_id: u32,
    pub menu_name: Vec<u8>,
    pub sort_order: u32,
    pub start_ts: [u8; 16],
    pub end_ts: [u8; 16],
}

/// `S->C 661 tag 3` (`0x0095A430 -> 0x005025C0`, 108B): CAPass Coin Shop item entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaPassStoreItemEntry {
    pub shop_uid: u32,
    pub menu_name: Vec<u8>,
    pub reward_sys_item_id: u32,
    pub reward_qty: u32,
    pub reward_period_days: u32,
    pub limit_type: u32,
    pub limit_count: u32,
    pub coin_sys_item_id: u32,
    pub coin_price: u32,
    pub req_pass_points: u32,
    pub desc1: Vec<u8>,
    pub desc2: Vec<u8>,
}

/// `S->C 661 tag 4` (`0x0095A5C0 -> 0x00502430`, 68B): CAPass Point Shop tier reward entry.
/// `track` MUST be `b"Basic"` (top row) or `b"Plus"` (bottom row, checked at `0x009415B0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CaPassPointTierEntry {
    pub point_item_sn: u32,
    pub req_points: u32,
    pub track: Vec<u8>,
    pub reward_sys_item_id: u32,
    pub reward_qty: u32,
    pub reward_period_days: u32,
    pub desc: Vec<u8>,
}

/// Windows `SYSTEMTIME` (`8 * u16_le`: `[wYear, wMonth, wDayOfWeek(0), wDay, wHour, wMinute, wSecond, wMilliseconds]`),
/// read by `TLShop` `S->C 612 tag 0` (`0x00536AC0 -> 0x014E9DA0 -> 0x01497530`).
pub fn encode_systemtime_16(year: u16, month: u16, day: u16, hour: u16) -> [u8; 16] {
    let words = [year, month, 0, day, hour, 0, 0, 0];
    let mut out = [0u8; 16];
    for (i, w) in words.into_iter().enumerate() {
        out[i * 2..i * 2 + 2].copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// SQL `TIMESTAMP_STRUCT` (`[year: u16, month: u16, day: u16, hour: u16, minute: u16, second: u16, fraction_ns: u32]`),
/// read by `0x004CA340 -> 0x014E9A40` in `CA Pass` (`S->C 661 tag 1 / 2 / 5 / 6 / 8`)
/// and `DropTheTem` (`S->C 613 tag 0` -> `0x01497540`).
pub fn encode_ctimestamp_16(year: u16, month: u16, day: u16, hour: u16) -> [u8; 16] {
    let words = [year, month, day, hour, 0, 0, 0, 0];
    let mut out = [0u8; 16];
    for (i, w) in words.into_iter().enumerate() {
        out[i * 2..i * 2 + 2].copy_from_slice(&w.to_le_bytes());
    }
    out
}

pub fn encode_capass_reply_661(tag: u32, inner: &[u8]) -> io::Result<Vec<u8>> {
    let stream = encode_smart_stream_18_raw(inner)?;
    SeasonalBuffer {
        tag,
        payload: stream,
    }
    .encode(SeasonalBufferRoute::CAPassReply)
}

/// `S->C 661 tag 0` (`0x0095A050 -> 0x00502A90`): Open ACK (`u8 player_idx, u8 err_code`).
pub fn encode_capass_open_661_tag0(player_idx: u8, err_code: u8) -> io::Result<Vec<u8>> {
    encode_capass_reply_661(0, &[player_idx, err_code])
}

/// `S->C 661 tag 1` (`0x0095A1F0 -> 0x00502220`): Season config (`u8 count=1 + u32 season_id, u32 max_tier, CTimestamp16 start, CTimestamp16 end`).
pub fn encode_capass_season_661_tag1(
    season_id: u32,
    max_tier: u32,
    start_ts: [u8; 16],
    end_ts: [u8; 16],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(41);
    inner.push(1);
    inner.extend_from_slice(&season_id.to_le_bytes());
    inner.extend_from_slice(&max_tier.to_le_bytes());
    inner.extend_from_slice(&start_ts);
    inner.extend_from_slice(&end_ts);
    encode_capass_reply_661(1, &inner)
}

/// `S->C 661 tag 2` (`0x0095A340 -> 0x005027F0`): Store menu tabs.
pub fn encode_capass_store_menu_661_tag2(menus: &[CaPassStoreMenuEntry]) -> io::Result<Vec<u8>> {
    let count = u8::try_from(menus.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(1 + menus.len() * 48);
    inner.push(count);
    for m in menus {
        inner.extend_from_slice(&m.menu_id.to_le_bytes());
        push_str32(&mut inner, &m.menu_name)?;
        inner.extend_from_slice(&m.sort_order.to_le_bytes());
        inner.extend_from_slice(&m.start_ts);
        inner.extend_from_slice(&m.end_ts);
    }
    encode_capass_reply_661(2, &inner)
}

/// `S->C 661 tag 3` (`0x0095A430 -> 0x005025C0`): Store item catalog (108B records).
pub fn encode_capass_store_items_661_tag3(items: &[CaPassStoreItemEntry]) -> io::Result<Vec<u8>> {
    let count = u32::try_from(items.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(4 + items.len() * 64);
    inner.extend_from_slice(&count.to_le_bytes());
    for it in items {
        inner.extend_from_slice(&it.shop_uid.to_le_bytes());
        push_str32(&mut inner, &it.menu_name)?;
        inner.extend_from_slice(&it.reward_sys_item_id.to_le_bytes());
        inner.extend_from_slice(&it.reward_qty.to_le_bytes());
        inner.extend_from_slice(&it.reward_period_days.to_le_bytes());
        inner.extend_from_slice(&it.limit_type.to_le_bytes());
        inner.extend_from_slice(&it.limit_count.to_le_bytes());
        inner.extend_from_slice(&it.coin_sys_item_id.to_le_bytes());
        inner.extend_from_slice(&it.coin_price.to_le_bytes());
        inner.extend_from_slice(&it.req_pass_points.to_le_bytes());
        push_str32(&mut inner, &it.desc1)?;
        push_str32(&mut inner, &it.desc2)?;
    }
    encode_capass_reply_661(3, &inner)
}

/// `S->C 661 tag 4` (`0x0095A5C0 -> 0x00502430`): Point Shop tier rewards (Basic & Plus rows).
pub fn encode_capass_point_store_661_tag4(tiers: &[CaPassPointTierEntry]) -> io::Result<Vec<u8>> {
    let count = u8::try_from(tiers.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(1 + tiers.len() * 40);
    inner.push(count);
    for t in tiers {
        inner.extend_from_slice(&t.point_item_sn.to_le_bytes());
        inner.extend_from_slice(&t.req_points.to_le_bytes());
        push_str32(&mut inner, &t.track)?;
        inner.extend_from_slice(&t.reward_sys_item_id.to_le_bytes());
        inner.extend_from_slice(&t.reward_qty.to_le_bytes());
        inner.extend_from_slice(&t.reward_period_days.to_le_bytes());
        push_str32(&mut inner, &t.desc)?;
    }
    encode_capass_reply_661(4, &inner)
}

/// `S->C 661 tag 5` (`0x0095A770 -> 0x00502940`): Store purchase restriction counters.
pub fn encode_capass_store_restrictions_661_tag5(
    player_idx: u8,
    counts: &[(u32, u32, [u8; 16])],
) -> io::Result<Vec<u8>> {
    let n = u32::try_from(counts.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(5 + counts.len() * 24);
    inner.push(player_idx);
    inner.extend_from_slice(&n.to_le_bytes());
    for &(shop_uid, bought_count, ts) in counts {
        inner.extend_from_slice(&shop_uid.to_le_bytes());
        inner.extend_from_slice(&bought_count.to_le_bytes());
        inner.extend_from_slice(&ts);
    }
    encode_capass_reply_661(5, &inner)
}

/// `S->C 661 tag 6` (`0x0095A8A0 -> 0x00502310`): Point Shop claimed tier history.
pub fn encode_capass_point_history_661_tag6(
    player_idx: u8,
    claims: &[(&[u8], u32, [u8; 16])],
) -> io::Result<Vec<u8>> {
    let n = u32::try_from(claims.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(5 + claims.len() * 28);
    inner.push(player_idx);
    inner.extend_from_slice(&n.to_le_bytes());
    for &(label, point_item_sn, ts) in claims {
        push_str32(&mut inner, label)?;
        inner.extend_from_slice(&point_item_sn.to_le_bytes());
        inner.extend_from_slice(&ts);
    }
    encode_capass_reply_661(6, &inner)
}

/// `S->C 661 tag 7` (`0x0095AA10 -> 0x00502A20`): User Battle Pass points & Plus unlock flag.
pub fn encode_capass_user_state_661_tag7(pass_points: u32, has_plus: bool) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(5);
    inner.extend_from_slice(&pass_points.to_le_bytes());
    inner.push(u8::from(has_plus));
    encode_capass_reply_661(7, &inner)
}

/// `S->C 661 tag 8` (`0x0095AAC0 -> 0x00502B90`): CAPass Coin Shop purchase result (reply to `C->S 668 tag 2`).
#[allow(clippy::too_many_arguments)]
pub fn encode_capass_store_buy_result_661_tag8(
    player_idx: u8,
    err_code: u8,
    reward_sys_item_id: u32,
    reward_qty: u32,
    reward_period_days: u32,
    desc: &[u8],
    coin_sys_item_id: u32,
    coin_spent: u32,
    shop_uid: u32,
    ts: [u8; 16],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(48 + desc.len());
    inner.push(player_idx);
    inner.push(err_code);
    inner.extend_from_slice(&reward_sys_item_id.to_le_bytes());
    inner.extend_from_slice(&reward_qty.to_le_bytes());
    inner.extend_from_slice(&reward_period_days.to_le_bytes());
    push_str32(&mut inner, desc)?;
    inner.extend_from_slice(&coin_sys_item_id.to_le_bytes());
    inner.extend_from_slice(&coin_spent.to_le_bytes());
    inner.extend_from_slice(&shop_uid.to_le_bytes());
    inner.extend_from_slice(&ts);
    encode_capass_reply_661(8, &inner)
}

/// `S->C 661 tag 9` (`0x0095ADD0 -> 0x00502AF0`): Point Shop tier claim result (reply to `C->S 668 tag 3`).
pub fn encode_capass_point_claim_result_661_tag9(
    player_idx: u8,
    err_code: u8,
    reward_sys_item_id: u32,
    reward_qty: u32,
    reward_period_days: u32,
    point_item_sn: u32,
    desc: &[u8],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(24 + desc.len());
    inner.push(player_idx);
    inner.push(err_code);
    inner.extend_from_slice(&reward_sys_item_id.to_le_bytes());
    inner.extend_from_slice(&reward_qty.to_le_bytes());
    inner.extend_from_slice(&reward_period_days.to_le_bytes());
    inner.extend_from_slice(&point_item_sn.to_le_bytes());
    push_str32(&mut inner, desc)?;
    encode_capass_reply_661(9, &inner)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaPassClientAction {
    Open { player_idx: u8 },
    Close { player_idx: u8 },
    StoreBuy { player_idx: u8, shop_uid: u32 },
    ClaimPointTier { player_idx: u8, point_item_sn: u32 },
}

pub fn decode_capass_request_668(body: &[u8]) -> io::Result<CaPassClientAction> {
    let buf = SeasonalBuffer::decode(SeasonalBufferRoute::CAPassRequest, body)?;
    let inner = decode_smart_stream_18(&buf.payload, 1024)?;
    match buf.tag {
        0 => Ok(CaPassClientAction::Open {
            player_idx: inner.first().copied().unwrap_or(0),
        }),
        1 => Ok(CaPassClientAction::Close {
            player_idx: inner.first().copied().unwrap_or(0),
        }),
        2 => {
            if inner.len() < 5 {
                return Err(bad_seasonal_body());
            }
            Ok(CaPassClientAction::StoreBuy {
                player_idx: inner[0],
                shop_uid: u32::from_le_bytes(inner[1..5].try_into().expect("4B")),
            })
        }
        3 => {
            if inner.len() < 5 {
                return Err(bad_seasonal_body());
            }
            Ok(CaPassClientAction::ClaimPointTier {
                player_idx: inner[0],
                point_item_sn: u32::from_le_bytes(inner[1..5].try_into().expect("4B")),
            })
        }
        _ => Err(bad_seasonal_body()),
    }
}

/// `Time Shop` (`TLShop` `C->S 594` / `S->C 612`, `u8 tag + blob32`) and
/// `DropTheTem` (`C->S 595` / `S->C 613`, `u8 tag + blob32`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TlShopFrame {
    pub tag: u8,
    pub inner: Vec<u8>,
}

impl TlShopFrame {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let tag = r.u8()?;
        let blob = r.blob()?;
        r.finish()?;
        let inner = decode_smart_stream_18(&blob, 16_384)?;
        Ok(Self { tag, inner })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let stream = encode_smart_stream_18_raw(&self.inner)?;
        let mut out = Writer::default();
        out.u8(self.tag)?;
        out.blob(&stream)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TlShopCatalogEntry {
    pub tl_item_key: u32,
    pub flag: u8,
    pub sys_item_id: u32,
    pub title: Vec<u8>,
    pub qty: u32,
    pub duration_days: u32,
    pub grade: u32,
    pub badge_text: Vec<u8>,
    pub desc_text: Vec<u8>,
    pub category: u32,
    /// `0` = Lucci / game currency.
    pub currency: u8,
    pub orig_price: u32,
    pub sale_price: u32,
    pub is_hot: u8,
}

/// `S->C 612 tag 6` (`0x008EB8A6 -> 0x008EB920 -> 0x008ECA20`, cached as `tlsc.ssd` — MUST precede `tag 0` & `tag 7`!).
pub fn encode_tlshop_catalog_612_tag6(items: &[TlShopCatalogEntry]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + items.len() * 64);
    inner.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        inner.extend_from_slice(&item.tl_item_key.to_le_bytes());
        inner.push(item.flag);
        inner.extend_from_slice(&item.sys_item_id.to_le_bytes());
        push_str32(&mut inner, &item.title)?;
        inner.extend_from_slice(&item.qty.to_le_bytes());
        inner.extend_from_slice(&item.duration_days.to_le_bytes());
        inner.extend_from_slice(&item.grade.to_le_bytes());
        push_str32(&mut inner, &item.badge_text)?;
        push_str32(&mut inner, &item.desc_text)?;
        inner.extend_from_slice(&item.category.to_le_bytes());
        inner.push(item.currency);
        inner.extend_from_slice(&item.orig_price.to_le_bytes());
        inner.extend_from_slice(&item.sale_price.to_le_bytes());
        inner.push(item.is_hot);
    }
    TlShopFrame { tag: 6, inner }.encode()
}

/// `S->C 612 tag 0` (`0x008EBC10 -> 0x00536870`, `30B` inner: instantiates `CTLShopDlg`).
pub fn encode_tlshop_open_612_tag0(
    mode: u8,
    err_code: u8,
    refresh_sn: u64,
    expire_systemtime: [u8; 16],
    remain_refresh: u32,
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(30);
    inner.push(mode);
    inner.push(err_code);
    inner.extend_from_slice(&refresh_sn.to_le_bytes());
    inner.extend_from_slice(&expire_systemtime);
    inner.extend_from_slice(&remain_refresh.to_le_bytes());
    TlShopFrame { tag: 0, inner }.encode()
}

/// `S->C 612 tag 7` (`0x008EB897 -> 0x008EB9C0 -> 0x00536610`: `u32_le count + count * (str32 buyer_name, u32_le tl_item_key)`).
pub fn encode_tlshop_slots_612_tag7(slots: &[(&[u8], u32)]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + slots.len() * 16);
    inner.extend_from_slice(&(slots.len() as u32).to_le_bytes());
    for &(label, key) in slots {
        push_str32(&mut inner, label)?;
        inner.extend_from_slice(&key.to_le_bytes());
    }
    TlShopFrame { tag: 7, inner }.encode()
}

/// `S->C 612 tag 8` (`0x008EBA70 -> 0x008EDC50`, `63B` inner):
/// `u8 tab_idx(0|1), u64_le refresh_sn_ymdhms, u32_le remain_refresh, 10 * (u32_le tl_item_key, u8 is_sold_out)`.
pub fn encode_tlshop_board_612_tag8(
    tab_idx: u8,
    refresh_sn_ymdhms: u64,
    remain_refresh: u32,
    cards: &[(u32, u8); 10],
) -> io::Result<Vec<u8>> {
    if tab_idx > 1 {
        return Err(bad_seasonal_body());
    }
    let mut inner = Vec::with_capacity(63);
    inner.push(tab_idx);
    inner.extend_from_slice(&refresh_sn_ymdhms.to_le_bytes());
    inner.extend_from_slice(&remain_refresh.to_le_bytes());
    for &(tl_item_key, sold_out) in cards {
        inner.extend_from_slice(&tl_item_key.to_le_bytes());
        inner.push(sold_out);
    }
    TlShopFrame { tag: 8, inner }.encode()
}

/// `S->C 612 tag 1` (`0x008EBFB0 -> 0x00536710`: purchase ack).
pub fn encode_tlshop_buy_612_tag1(
    slot_idx: u8,
    err_code: u8,
    tl_item_key: u32,
    rewards: &[(u32, u32, u32)],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(16 + rewards.len() * 12);
    inner.push(slot_idx);
    inner.push(err_code);
    inner.extend_from_slice(&tl_item_key.to_le_bytes());
    inner.push(u8::try_from(rewards.len()).map_err(|_| bad_seasonal_body())?);
    for &(sys_id, qty, dur) in rewards {
        inner.extend_from_slice(&sys_id.to_le_bytes());
        inner.extend_from_slice(&qty.to_le_bytes());
        inner.extend_from_slice(&dur.to_le_bytes());
    }
    TlShopFrame { tag: 1, inner }.encode()
}

/// `S->C 613 tag 0` (`DropTheTem` `0x005D2CB0 -> 0x0051A960`: `u8 player_idx, u8 err(0), u32 season_id, u32 cd_sys_item_id, 16B ts, u32 season_point, 2 * 16B board_costs`).
pub fn encode_dropthetem_open_613_tag0_full(
    player_idx: u8,
    err_code: u8,
    season_id: u32,
    cd_sys_item_id: u32,
    expire_ts: [u8; 16],
    season_point: u32,
    board_costs: [[u32; 4]; 2],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(62);
    inner.push(player_idx);
    inner.push(err_code);
    inner.extend_from_slice(&season_id.to_le_bytes());
    inner.extend_from_slice(&cd_sys_item_id.to_le_bytes());
    inner.extend_from_slice(&expire_ts);
    inner.extend_from_slice(&season_point.to_le_bytes());
    for costs in &board_costs {
        for &v in costs {
            inner.extend_from_slice(&v.to_le_bytes());
        }
    }
    TlShopFrame { tag: 0, inner }.encode()
}

/// Legacy default wrapper for `S->C 613 tag 0`.
pub fn encode_dropthetem_open_613_tag0(expire_ts: [u8; 16]) -> io::Result<Vec<u8>> {
    encode_dropthetem_open_613_tag0_full(
        0,
        0,
        1,
        700_001,
        expire_ts,
        0,
        [[1, 1, 0, 1], [3, 2, 0, 2]],
    )
}

/// Decoded `C->S 595` (`CDropTheTemMgr`, `0x005D2A90`) request variants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropTheTemRequest595 {
    /// `tag 0`: Open `CDTTDlg`.
    Open { player_idx: u8 },
    /// `tag 1`: Close `CDTTDlg`.
    Close { player_idx: u8 },
    /// `tag 2`: Spin board (`board_kind`: `0` = Lower, `1` = High).
    Spin { player_idx: u8, board_kind: u8 },
    /// `tag 3`: Refresh 8-slot board using CD Boom.
    Refresh { player_idx: u8, board_kind: u8 },
    /// `tag 4`: Claim Mileage Point Reward (`reward_idx`: `0..=3`).
    ClaimPointReward {
        player_idx: u8,
        reward_kind: u8,
        reward_idx: u8,
    },
    /// `tag 5`: Ack to `S->C 613 tag 8`.
    Ack { player_idx: u8, err: u8 },
    /// `tag 6`: Toggle slot lock on `(board_kind, slot_idx)`.
    ToggleLock {
        player_idx: u8,
        board_kind: u8,
        slot_idx: u8,
    },
    /// `tag 7`: Free PC-Room board refresh.
    PcRoomRefresh { player_idx: u8, board_kind: u8 },
    /// `tag 8`: Open `CDTTSeasonShopDlg`.
    OpenSeasonShop { player_idx: u8 },
    /// `tag 9`: Buy Season Shop item (normal tab).
    BuySeasonShopNormal { player_idx: u8, shop_item_uid: u32 },
    /// `tag 10`: Buy Season Shop item (special/collection tab).
    BuySeasonShopSpecial { player_idx: u8, shop_item_uid: u32 },
}

impl DropTheTemRequest595 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let frame = TlShopFrame::decode(body)?;
        let b = &frame.inner;
        let need = |n: usize| -> io::Result<()> {
            if b.len() < n {
                Err(bad_seasonal_body())
            } else {
                Ok(())
            }
        };
        let u32_at = |off: usize| -> u32 {
            u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
        };
        match frame.tag {
            0 => {
                need(1)?;
                Ok(Self::Open { player_idx: b[0] })
            }
            1 => {
                need(1)?;
                Ok(Self::Close { player_idx: b[0] })
            }
            2 => {
                need(2)?;
                Ok(Self::Spin {
                    player_idx: b[0],
                    board_kind: b[1],
                })
            }
            3 => {
                need(2)?;
                Ok(Self::Refresh {
                    player_idx: b[0],
                    board_kind: b[1],
                })
            }
            4 => {
                need(3)?;
                Ok(Self::ClaimPointReward {
                    player_idx: b[0],
                    reward_kind: b[1],
                    reward_idx: b[2],
                })
            }
            5 => {
                need(2)?;
                Ok(Self::Ack {
                    player_idx: b[0],
                    err: b[1],
                })
            }
            6 => {
                need(3)?;
                Ok(Self::ToggleLock {
                    player_idx: b[0],
                    board_kind: b[1],
                    slot_idx: b[2],
                })
            }
            7 => {
                need(2)?;
                Ok(Self::PcRoomRefresh {
                    player_idx: b[0],
                    board_kind: b[1],
                })
            }
            8 => {
                need(1)?;
                Ok(Self::OpenSeasonShop { player_idx: b[0] })
            }
            9 => {
                need(5)?;
                Ok(Self::BuySeasonShopNormal {
                    player_idx: b[0],
                    shop_item_uid: u32_at(1),
                })
            }
            10 => {
                need(5)?;
                Ok(Self::BuySeasonShopSpecial {
                    player_idx: b[0],
                    shop_item_uid: u32_at(1),
                })
            }
            _ => Err(bad_seasonal_body()),
        }
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let (tag, inner) = match *self {
            Self::Open { player_idx } => (0, vec![player_idx]),
            Self::Close { player_idx } => (1, vec![player_idx]),
            Self::Spin {
                player_idx,
                board_kind,
            } => (2, vec![player_idx, board_kind]),
            Self::Refresh {
                player_idx,
                board_kind,
            } => (3, vec![player_idx, board_kind]),
            Self::ClaimPointReward {
                player_idx,
                reward_kind,
                reward_idx,
            } => (4, vec![player_idx, reward_kind, reward_idx]),
            Self::Ack { player_idx, err } => (5, vec![player_idx, err]),
            Self::ToggleLock {
                player_idx,
                board_kind,
                slot_idx,
            } => (6, vec![player_idx, board_kind, slot_idx]),
            Self::PcRoomRefresh {
                player_idx,
                board_kind,
            } => (7, vec![player_idx, board_kind]),
            Self::OpenSeasonShop { player_idx } => (8, vec![player_idx]),
            Self::BuySeasonShopNormal {
                player_idx,
                shop_item_uid,
            } => {
                let mut v = Vec::with_capacity(5);
                v.push(player_idx);
                v.extend_from_slice(&shop_item_uid.to_le_bytes());
                (9, v)
            }
            Self::BuySeasonShopSpecial {
                player_idx,
                shop_item_uid,
            } => {
                let mut v = Vec::with_capacity(5);
                v.push(player_idx);
                v.extend_from_slice(&shop_item_uid.to_le_bytes());
                (10, v)
            }
        };
        TlShopFrame { tag, inner }.encode()
    }
}

/// One of the 8 fixed board slots in `S->C 613 tag 1/2` (`0x0051A590`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DttSlotWire {
    pub slot_uid: u32,
    pub is_s_item: u8,
    pub sys_item_id: u32,
    pub count: u32,
    pub period_days: u32,
    pub label: Vec<u8>,
}

/// One board (`0` = Lower, `1` = High) in `S->C 613 tag 1/2`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DttBoardWire {
    pub board_kind: u8,
    pub pcroom_refresh_left: u32,
    pub next_refresh_ts: [u8; 16],
    pub slots: [DttSlotWire; 8],
}

/// `S->C 613 tag 1` (single board) or `tag 2` (both boards) (`0x005D2FD0 -> 0x0051A590`).
pub fn encode_dropthetem_boards_613(
    player_idx: u8,
    reset_locks: u8,
    my_point: u32,
    claimed: [u32; 4],
    boards: &[DttBoardWire],
    season_point: Option<u32>,
) -> io::Result<Vec<u8>> {
    let tag = match boards.len() {
        1 => 1u8,
        2 => 2u8,
        _ => return Err(bad_seasonal_body()),
    };
    let mut inner = Vec::with_capacity(32 + boards.len() * 256);
    inner.push(player_idx);
    inner.push(reset_locks);
    inner.extend_from_slice(&my_point.to_le_bytes());
    for c in claimed {
        inner.extend_from_slice(&c.to_le_bytes());
    }
    for board in boards {
        inner.push(board.board_kind);
        inner.extend_from_slice(&board.pcroom_refresh_left.to_le_bytes());
        inner.extend_from_slice(&board.next_refresh_ts);
        for slot in &board.slots {
            inner.extend_from_slice(&slot.slot_uid.to_le_bytes());
            inner.push(slot.is_s_item);
            inner.extend_from_slice(&slot.sys_item_id.to_le_bytes());
            inner.extend_from_slice(&slot.count.to_le_bytes());
            inner.extend_from_slice(&slot.period_days.to_le_bytes());
            push_str32(&mut inner, &slot.label)?;
        }
    }
    if let Some(sp) = season_point {
        inner.extend_from_slice(&sp.to_le_bytes());
    }
    TlShopFrame { tag, inner }.encode()
}

/// One of the 4 fixed mileage point rewards in `S->C 613 tag 3` (`0x0051AC40`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DttPointRewardWire {
    pub reward_uid: u32,
    pub reward_kind: u8,
    pub required_point: u32,
    pub sys_item_id: u32,
    pub count: u32,
    pub period_days: u32,
    pub name: Vec<u8>,
    pub desc: Vec<u8>,
    pub extra: u32,
}

/// `S->C 613 tag 3` (`0x005D31D0 -> 0x0051AC40`): 4 fixed mileage point rewards.
pub fn encode_dropthetem_point_rewards_613_tag3(
    rewards: &[DttPointRewardWire; 4],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(256);
    for r in rewards {
        inner.extend_from_slice(&r.reward_uid.to_le_bytes());
        inner.push(r.reward_kind);
        inner.extend_from_slice(&r.required_point.to_le_bytes());
        inner.extend_from_slice(&r.sys_item_id.to_le_bytes());
        inner.extend_from_slice(&r.count.to_le_bytes());
        inner.extend_from_slice(&r.period_days.to_le_bytes());
        push_str32(&mut inner, &r.name)?;
        push_str32(&mut inner, &r.desc)?;
        inner.extend_from_slice(&r.extra.to_le_bytes());
    }
    TlShopFrame { tag: 3, inner }.encode()
}

/// `S->C 613 tag 4` (`0x005D3260 -> 0x0051A830`): updated mileage claim flags `[u32; 4]`.
pub fn encode_dropthetem_claim_flags_613_tag4(
    player_idx: u8,
    claimed: [u32; 4],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(17);
    inner.push(player_idx);
    for c in claimed {
        inner.extend_from_slice(&c.to_le_bytes());
    }
    TlShopFrame { tag: 4, inner }.encode()
}

/// Payload for `S->C 613 tag 5` (`0x005D3690 -> 0x0051AD50`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DttSpinResult613 {
    pub player_idx: u8,
    pub err_code: u8,
    pub win_slot_idx: u32,
    pub new_cd_count: u32,
    pub unlocked_slot_on_win: bool,
    pub item_uid: u32,
    pub is_s_item: u8,
    pub sys_item_id: u32,
    pub count: u32,
    pub period_days: u32,
    pub name: Vec<u8>,
    pub has_lock_update: bool,
    pub new_lock_extra_cd: u32,
    pub board_kind: u8,
    pub unlocked_slot_idx: u8,
}

/// `S->C 613 tag 5` (`0x005D3690 -> 0x0051AD50`): spin animation + reward result.
pub fn encode_dropthetem_spin_result_613_tag5(res: &DttSpinResult613) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(64 + res.name.len());
    inner.push(res.player_idx);
    inner.push(res.err_code);
    inner.extend_from_slice(&res.win_slot_idx.to_le_bytes());
    inner.extend_from_slice(&res.new_cd_count.to_le_bytes());
    inner.push(u8::from(res.unlocked_slot_on_win));
    inner.extend_from_slice(&res.item_uid.to_le_bytes());
    inner.push(res.is_s_item);
    inner.extend_from_slice(&res.sys_item_id.to_le_bytes());
    inner.extend_from_slice(&res.count.to_le_bytes());
    inner.extend_from_slice(&res.period_days.to_le_bytes());
    push_str32(&mut inner, &res.name)?;
    inner.push(u8::from(res.has_lock_update));
    inner.extend_from_slice(&res.new_lock_extra_cd.to_le_bytes());
    inner.push(res.board_kind);
    inner.push(res.unlocked_slot_idx);
    TlShopFrame { tag: 5, inner }.encode()
}

/// `S->C 613 tag 6` (`0x005D3710 -> 0x0051AC00`): board refresh result.
pub fn encode_dropthetem_refresh_result_613_tag6(
    player_idx: u8,
    err_code: u8,
    new_cd_count: u32,
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(6);
    inner.push(player_idx);
    inner.push(err_code);
    inner.extend_from_slice(&new_cd_count.to_le_bytes());
    TlShopFrame { tag: 6, inner }.encode()
}

/// `S->C 613 tag 7` (`0x005D3760 -> 0x0051AA80`): mileage point reward claim result.
#[allow(clippy::too_many_arguments)]
pub fn encode_dropthetem_point_reward_result_613_tag7(
    player_idx: u8,
    err_code: u8,
    reward_idx: u8,
    item_uid: u32,
    sys_item_id: u32,
    count: u32,
    period_days: u32,
    name: &[u8],
    desc: &[u8],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(32 + name.len() + desc.len());
    inner.push(player_idx);
    inner.push(err_code);
    inner.push(reward_idx);
    inner.extend_from_slice(&item_uid.to_le_bytes());
    inner.extend_from_slice(&sys_item_id.to_le_bytes());
    inner.extend_from_slice(&count.to_le_bytes());
    inner.extend_from_slice(&period_days.to_le_bytes());
    push_str32(&mut inner, name)?;
    push_str32(&mut inner, desc)?;
    TlShopFrame { tag: 7, inner }.encode()
}

/// `S->C 613 tag 9` (`0x005D38C0 -> 0x0051A8D0`): slot lock toggle result.
pub fn encode_dropthetem_lock_result_613_tag9(
    player_idx: u8,
    ok: bool,
    board_kind: u8,
    slot_idx: u8,
    is_locked: u8,
    total_lock_extra_cd: u32,
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(9);
    inner.push(player_idx);
    inner.push(u8::from(ok));
    inner.push(board_kind);
    inner.push(slot_idx);
    inner.push(is_locked);
    inner.extend_from_slice(&total_lock_extra_cd.to_le_bytes());
    TlShopFrame { tag: 9, inner }.encode()
}

/// One Season Shop catalog entry in `S->C 613 tag 12` (`0x005D3A10 -> 0x005D4AE0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DttSeasonShopItemWire {
    pub shop_uid: u32,
    pub sys_item_id: u32,
    pub count: u32,
    pub period_days: u32,
    pub name: Vec<u8>,
    pub desc: Vec<u8>,
    pub price_season_point: u32,
    pub stock_limit: u32,
    pub is_special: u8,
    pub extra_desc: Vec<u8>,
    pub is_owned: u8,
    pub category: u8,
    pub sort_order: u32,
}

/// `S->C 613 tag 12` (`0x005D3A10 -> 0x005D4AE0`): Season Point Shop catalog.
pub fn encode_dropthetem_season_shop_613_tag12(
    player_idx: u8,
    season_point: u32,
    items: &[DttSeasonShopItemWire],
) -> io::Result<Vec<u8>> {
    let count = u8::try_from(items.len()).map_err(|_| bad_seasonal_body())?;
    let mut inner = Vec::with_capacity(6 + items.len() * 64);
    inner.push(player_idx);
    inner.extend_from_slice(&season_point.to_le_bytes());
    inner.push(count);
    for it in items {
        inner.extend_from_slice(&it.shop_uid.to_le_bytes());
        inner.extend_from_slice(&it.sys_item_id.to_le_bytes());
        inner.extend_from_slice(&it.count.to_le_bytes());
        inner.extend_from_slice(&it.period_days.to_le_bytes());
        push_str32(&mut inner, &it.name)?;
        push_str32(&mut inner, &it.desc)?;
        inner.extend_from_slice(&it.price_season_point.to_le_bytes());
        inner.extend_from_slice(&it.stock_limit.to_le_bytes());
        inner.push(it.is_special);
        push_str32(&mut inner, &it.extra_desc)?;
        inner.push(it.is_owned);
        inner.push(it.category);
        inner.extend_from_slice(&it.sort_order.to_le_bytes());
    }
    TlShopFrame { tag: 12, inner }.encode()
}

/// `S->C 613 tag 13` (`0x005D3950 -> 0x0051AB40`): Season Shop purchase result.
#[allow(clippy::too_many_arguments)]
pub fn encode_dropthetem_season_shop_buy_613_tag13(
    player_idx: u8,
    err_code: u8,
    new_season_point: u32,
    item_uid: u32,
    sys_item_id: u32,
    count: u32,
    period_days: u32,
    name: &[u8],
    desc: &[u8],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(34 + name.len() + desc.len());
    inner.push(player_idx);
    inner.push(err_code);
    inner.extend_from_slice(&new_season_point.to_le_bytes());
    inner.extend_from_slice(&item_uid.to_le_bytes());
    inner.extend_from_slice(&sys_item_id.to_le_bytes());
    inner.extend_from_slice(&count.to_le_bytes());
    inner.extend_from_slice(&period_days.to_le_bytes());
    push_str32(&mut inner, name)?;
    push_str32(&mut inner, desc)?;
    TlShopFrame { tag: 13, inner }.encode()
}

/// `MagicMarket` (`C->S 667` / `S->C 672` `u32 tag + blob32`) helpers.
pub fn encode_magic_market_reply_672(tag: u32, inner: &[u8]) -> io::Result<Vec<u8>> {
    let stream = encode_smart_stream_18_raw(inner)?;
    SeasonalBuffer {
        tag,
        payload: stream,
    }
    .encode(SeasonalBufferRoute::MagicMarketReply)
}

pub fn encode_magic_market_table_672(tag: u32, entries: &[(&[u8], u32)]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 16);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(name, val) in entries {
        push_str32(&mut inner, name)?;
        inner.extend_from_slice(&val.to_le_bytes());
    }
    encode_magic_market_reply_672(tag, &inner)
}

pub fn encode_magic_market_open_672_tag0(mode: u8, err_code: u8, flag: u8) -> io::Result<Vec<u8>> {
    encode_magic_market_reply_672(0, &[mode, err_code, flag])
}

pub fn encode_magic_market_disassemble_672_tag8(
    err_code: u8,
    rewards: &[(u32, u32)],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(3 + rewards.len() * 8);
    inner.push(0);
    inner.push(err_code);
    inner.push(u8::try_from(rewards.len()).map_err(|_| bad_seasonal_body())?);
    for &(sys_id, qty) in rewards {
        inner.extend_from_slice(&sys_id.to_le_bytes());
        inner.extend_from_slice(&qty.to_le_bytes());
    }
    encode_magic_market_reply_672(8, &inner)
}

pub fn encode_magic_market_craft_672_tag11(
    err_code: u8,
    sys_item_id: u32,
    qty: u32,
    desc: &[u8],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(22 + desc.len());
    inner.push(0);
    inner.push(err_code);
    inner.extend_from_slice(&sys_item_id.to_le_bytes());
    inner.extend_from_slice(&qty.to_le_bytes());
    inner.extend_from_slice(&0u32.to_le_bytes());
    inner.extend_from_slice(&0u32.to_le_bytes());
    push_str32(&mut inner, desc)?;
    encode_magic_market_reply_672(11, &inner)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MagicMarketDisassembleItem {
    pub sys_item_id: u32,
    pub qty: u32,
    pub item_sn: u32,
}

/// Decode `C->S 667 tag 2` inner (`0x007C39C0`: `u8 tab_mode, u8 count, count * (u32 sys_item_id, u32 qty, u32 item_sn)`).
pub fn decode_magic_market_disassemble_667_tag2(
    inner: &[u8],
) -> io::Result<(u8, Vec<MagicMarketDisassembleItem>)> {
    if inner.len() < 2 {
        return Err(bad_seasonal_body());
    }
    let tab_mode = inner[0];
    let count = usize::from(inner[1]);
    if count > 64 || inner.len() < 2 + count * 12 {
        return Err(bad_seasonal_body());
    }
    let mut items = Vec::with_capacity(count);
    let mut off = 2;
    for _ in 0..count {
        let sys_item_id = u32::from_le_bytes(inner[off..off + 4].try_into().expect("4B"));
        let qty = u32::from_le_bytes(inner[off + 4..off + 8].try_into().expect("4B"));
        let item_sn = u32::from_le_bytes(inner[off + 8..off + 12].try_into().expect("4B"));
        items.push(MagicMarketDisassembleItem {
            sys_item_id,
            qty,
            item_sn,
        });
        off += 12;
    }
    Ok((tab_mode, items))
}

/// Decode `C->S 667 tag 3` inner (`0x007C3980`: `u8 tab_mode, u32 prod_id, u32 stuff_group_id`).
pub fn decode_magic_market_craft_667_tag3(inner: &[u8]) -> io::Result<(u8, u32, u32)> {
    if inner.len() < 9 {
        return Err(bad_seasonal_body());
    }
    let tab_mode = inner[0];
    let prod_id = u32::from_le_bytes(inner[1..5].try_into().expect("4B"));
    let stuff_group_id = u32::from_le_bytes(inner[5..9].try_into().expect("4B"));
    Ok((tab_mode, prod_id, stuff_group_id))
}

/// `S->C 672 tag 5` (`__OnUpdateProductionList`, `0x0052D8B0`):
/// `u8 count + count * (u32 prod_id, u32 stuff_group_id, u32 display_sys_item_id)`.
pub fn encode_magic_market_prod_list_672_tag5(entries: &[(u32, u32, u32)]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 12);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(prod_id, stuff_group_id, display_sys_item_id) in entries {
        inner.extend_from_slice(&prod_id.to_le_bytes());
        inner.extend_from_slice(&stuff_group_id.to_le_bytes());
        inner.extend_from_slice(&display_sys_item_id.to_le_bytes());
    }
    encode_magic_market_reply_672(5, &inner)
}

/// `S->C 672 tag 3` (`__OnUpdateProductionStuffList`, `0x0052DB00`):
/// `u8 count + count * (u32 stuff_group_id, u32 material_sys_item_id, u32 required_qty)`.
pub fn encode_magic_market_prod_stuff_672_tag3(entries: &[(u32, u32, u32)]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 12);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(stuff_group_id, material_sys_item_id, required_qty) in entries {
        inner.extend_from_slice(&stuff_group_id.to_le_bytes());
        inner.extend_from_slice(&material_sys_item_id.to_le_bytes());
        inner.extend_from_slice(&required_qty.to_le_bytes());
    }
    encode_magic_market_reply_672(3, &inner)
}

/// `S->C 672 tag 4` (`__OnUpdateProductionReward`, `0x0052D9D0`):
/// `u8 count + count * (u32 prod_id, u32 reward_sys_item_id, u32 reward_qty, u32 period_days)`.
pub fn encode_magic_market_prod_reward_672_tag4(
    entries: &[(u32, u32, u32, u32)],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 16);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(prod_id, reward_sys_item_id, reward_qty, period_days) in entries {
        inner.extend_from_slice(&prod_id.to_le_bytes());
        inner.extend_from_slice(&reward_sys_item_id.to_le_bytes());
        inner.extend_from_slice(&reward_qty.to_le_bytes());
        inner.extend_from_slice(&period_days.to_le_bytes());
    }
    encode_magic_market_reply_672(4, &inner)
}

/// `S->C 672 tag 6` (`__OnUpdateSynthesisRewardProb`, `0x0052E440`):
/// `u8 count + count * (u32, u32, u32, u32)`.
pub fn encode_magic_market_syn_prob_672_tag6(
    entries: &[(u32, u32, u32, u32)],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 16);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(a, b, c, d) in entries {
        inner.extend_from_slice(&a.to_le_bytes());
        inner.extend_from_slice(&b.to_le_bytes());
        inner.extend_from_slice(&c.to_le_bytes());
        inner.extend_from_slice(&d.to_le_bytes());
    }
    encode_magic_market_reply_672(6, &inner)
}

/// `S->C 672 tag 17` (`__OnUpdateSynthesisPowderMenu`, `0x0052E310`):
/// `u8 count + count * (u32 powder_sys_item_id, u32 grade, u32 bonus, str32 name)`.
pub fn encode_magic_market_powder_menu_672_tag17(
    entries: &[(u32, u32, u32, &[u8])],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(1 + entries.len() * 24);
    inner.push(u8::try_from(entries.len()).map_err(|_| bad_seasonal_body())?);
    for &(sys_id, grade, bonus, name) in entries {
        inner.extend_from_slice(&sys_id.to_le_bytes());
        inner.extend_from_slice(&grade.to_le_bytes());
        inner.extend_from_slice(&bonus.to_le_bytes());
        push_str32(&mut inner, name)?;
    }
    encode_magic_market_reply_672(17, &inner)
}

pub fn decode_magic_market_request_667(body: &[u8]) -> io::Result<(u32, Vec<u8>)> {
    let buf = SeasonalBuffer::decode(SeasonalBufferRoute::MagicMarketRequest, body)?;
    let inner = decode_smart_stream_18(&buf.payload, 4096)?;
    Ok((buf.tag, inner))
}

/// `MagicBook` (`S->C 410..413, 449..454` & `C->S 606..610`) codecs verified against
/// `kr-full.exe` (`docs/f6/re-exchange-magicbook.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MagicBookKeyWire {
    pub mat1_item_id: u32,
    pub mat2_item_id: u32,
    pub result_item_id: u32,
    pub extra: u8,
}

impl MagicBookKeyWire {
    fn write_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.mat1_item_id.to_le_bytes());
        out.extend_from_slice(&self.mat2_item_id.to_le_bytes());
        out.extend_from_slice(&self.result_item_id.to_le_bytes());
        out.push(self.extra);
    }
}

/// `MagicBookItem` (`sub_D96BA0`): wire item inside `S->C 410` (bag) and `S->C 453` (buy result).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MagicBookItemWire {
    pub key: MagicBookKeyWire,
    pub uid: u32,
    pub tradable: u8,
    pub qty_or_level: u32,
    pub filetime: [u8; 8],
}

impl MagicBookItemWire {
    fn write_to(&self, out: &mut Vec<u8>) {
        self.key.write_to(out);
        out.extend_from_slice(&self.uid.to_le_bytes());
        out.push(self.tradable);
        out.extend_from_slice(&self.qty_or_level.to_le_bytes());
        out.extend_from_slice(&self.filetime);
    }
}

/// `MagicBookListing` (`sub_1153D60` + `sub_D96EA0`): wire listing inside `S->C 450` & `451`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MagicBookListingEntry {
    pub book_id: u32,
    pub sys_item_id: u32,
    pub price: u32,
    pub seller_or_title: Vec<u8>,
    pub qty: u32,
    pub grade: u32,
    pub remain_sec: u32,
    pub flag: u8,
}

impl MagicBookListingEntry {
    /// Construct a listing matching `sub_1153D60` (`listing_uid`, `qty_or_level`, `price_cash`,
    /// `seller_name`, `MagicBookKey(mat1, mat2, result_item_id, extra)`).
    pub fn from_market_row(
        listing_uid: u32,
        qty_or_level: u32,
        price_cash: u32,
        seller_name: Vec<u8>,
        mat1_item_id: u32,
        mat2_item_id: u32,
        result_item_id: u32,
    ) -> Self {
        Self {
            book_id: listing_uid,
            sys_item_id: qty_or_level,
            price: price_cash,
            seller_or_title: seller_name,
            qty: mat1_item_id,
            grade: mat2_item_id,
            remain_sec: result_item_id,
            flag: 0,
        }
    }
}

fn encode_magic_book_listings_stream(items: &[MagicBookListingEntry]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + items.len() * 44);
    inner.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        inner.extend_from_slice(&item.book_id.to_le_bytes());
        inner.extend_from_slice(&item.sys_item_id.to_le_bytes());
        inner.extend_from_slice(&item.price.to_le_bytes());
        push_str32(&mut inner, &item.seller_or_title)?;
        inner.extend_from_slice(&item.qty.to_le_bytes());
        inner.extend_from_slice(&item.grade.to_le_bytes());
        inner.extend_from_slice(&item.remain_sec.to_le_bytes());
        inner.push(item.flag);
    }
    encode_smart_stream_18_raw(&inner)
}

pub fn encode_magic_book_open_450() -> io::Result<Vec<u8>> {
    encode_magic_book_open_450_listings(&[])
}

pub fn encode_magic_book_open_450_listings(items: &[MagicBookListingEntry]) -> io::Result<Vec<u8>> {
    let stream = encode_magic_book_listings_stream(items)?;
    MagicBookReply::Status {
        status: 1,
        payload: Some(stream),
    }
    .encode(MagicBookReplyKind::Open)
}

pub fn encode_magic_book_listings_451(items: &[MagicBookListingEntry]) -> io::Result<Vec<u8>> {
    let stream = encode_magic_book_listings_stream(items)?;
    MagicBookReply::Status {
        status: 1,
        payload: Some(stream),
    }
    .encode(MagicBookReplyKind::Listings)
}

/// `S->C 410` (`sub_D7B940 -> sub_11D1760`): player's MagicBook inventory.
///
/// Exact binary layout (`sub_11D1760`): `SYSTEMTIME[16]`, `u8 player_idx`, `u32 count`,
/// `count * MagicBookItemWire` (`sub_D96BA0`).
pub fn encode_magic_book_bag_410(
    player_idx: u8,
    items: &[MagicBookItemWire],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(21 + items.len() * 30);
    inner.extend_from_slice(&encode_systemtime_16(2026, 12, 19, 0));
    inner.push(player_idx);
    inner.extend_from_slice(&(items.len() as u32).to_le_bytes());
    for item in items {
        item.write_to(&mut inner);
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.blob(&stream)?;
    Ok(out.0)
}

/// `S->C 411` (`sub_D7B9C0 -> sub_13A5F00` -> `sub_13A5F80`): allowed registration prices (5-6 options).
pub fn encode_magic_book_prices_411(prices: &[u32]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + prices.len() * 4);
    inner.extend_from_slice(&(prices.len() as u32).to_le_bytes());
    for &price in prices {
        inner.extend_from_slice(&price.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.blob(&stream)?;
    Ok(out.0)
}

/// `S->C 412` (`sub_D7BA40 -> sub_13A5C20`): `(result_item_id, category_id)` map.
pub fn encode_magic_book_categories_412(entries: &[(u32, u32)]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + entries.len() * 8);
    inner.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for &(item_id, cat_id) in entries {
        inner.extend_from_slice(&item_id.to_le_bytes());
        inner.extend_from_slice(&cat_id.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.blob(&stream)?;
    Ok(out.0)
}

/// `S->C 413` (`sub_D7BAC0 -> sub_13A5FA0`): allowed MagicBook result item IDs.
pub fn encode_magic_book_allowed_items_413(item_ids: &[u32]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + item_ids.len() * 4);
    inner.extend_from_slice(&(item_ids.len() as u32).to_le_bytes());
    for &id in item_ids {
        inner.extend_from_slice(&id.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.blob(&stream)?;
    Ok(out.0)
}

/// `S->C 449` (`sub_D76FA0`): enter `CMagicBookMarketStage` (Stage 21).
pub fn encode_magic_book_enter_449(ok: u8, notice: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(ok)?;
    if ok != 0 {
        out.string(notice)?;
    }
    Ok(out.0)
}

/// `S->C 452` (`sub_D7C5C0`): register/sell MagicBook ACK.
pub fn encode_magic_book_register_ack_452(
    player_idx: u8,
    ok: u8,
    remove_from_bag: u8,
    book_uid: u32,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(player_idx)?;
    out.u8(ok)?;
    if ok != 0 {
        out.u8(remove_from_bag)?;
        out.u32(book_uid)?;
    }
    Ok(out.0)
}

/// `S->C 453` (`sub_1156010`): buy MagicBook result (`err = 0` success + item, `1` AlreadyHave, `2` Processing, `3` PurchaseFailed).
pub fn encode_magic_book_buy_result_453(
    ok: u8,
    err: u32,
    bought: Option<&MagicBookItemWire>,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(ok)?;
    if ok != 0 {
        out.u32(err)?;
        if err == 0 {
            let item = bought.ok_or_else(bad_seasonal_body)?;
            let mut inner = Vec::with_capacity(32);
            item.write_to(&mut inner);
            let stream = encode_smart_stream_18_raw(&inner)?;
            out.blob(&stream)?;
        }
    }
    Ok(out.0)
}

pub fn decode_magic_book_enter_606(body: &[u8]) -> io::Result<u8> {
    let mut r = Reader::new(body)?;
    let player_idx = r.u8()?;
    r.finish()?;
    Ok(player_idx)
}

pub fn decode_magic_book_cat_607(body: &[u8]) -> io::Result<(u16, u8)> {
    let mut r = Reader::new(body)?;
    let cat_id = r.u16()?;
    let page = r.u8()?;
    r.finish()?;
    Ok((cat_id, page))
}

pub fn decode_magic_book_search_608(body: &[u8]) -> io::Result<(Vec<u8>, u16, u8, Vec<u32>)> {
    let mut r = Reader::new(body)?;
    let query = r.string()?;
    let page = r.u16()?;
    let flag = r.u8()?;
    let count = r.count32()?;
    let ids = r.list(count, 4, |r| r.u32())?;
    r.finish()?;
    Ok((query, page, flag, ids))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagicBookRegisterRequest609 {
    pub player_idx: u8,
    pub book_uid: u32,
    pub price_cash: u32,
}

impl MagicBookRegisterRequest609 {
    pub const OPCODE: u32 = 609;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let book_uid = r.u32()?;
        let price_cash = r.u32()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            book_uid,
            price_cash,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.book_uid)?;
        out.u32(self.price_cash)?;
        Ok(out.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MagicBookBuyRequest610 {
    pub mat1_item_id: u32,
    pub mat2_item_id: u32,
    pub result_item_id: u32,
    pub listing_uid: u32,
}

impl MagicBookBuyRequest610 {
    pub const OPCODE: u32 = 610;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let mat1_item_id = r.u32()?;
        let mat2_item_id = r.u32()?;
        let result_item_id = r.u32()?;
        let listing_uid = r.u32()?;
        r.finish()?;
        Ok(Self {
            mat1_item_id,
            mat2_item_id,
            result_item_id,
            listing_uid,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.mat1_item_id)?;
        out.u32(self.mat2_item_id)?;
        out.u32(self.result_item_id)?;
        out.u32(self.listing_uid)?;
        Ok(out.0)
    }
}

pub fn encode_magic_book_rewards_454(rewards: &[(u32, u32, &[u8])]) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(4 + rewards.len() * 16);
    inner.extend_from_slice(&(rewards.len() as u32).to_le_bytes());
    for &(item_id, qty, desc) in rewards {
        inner.extend_from_slice(&item_id.to_le_bytes());
        inner.extend_from_slice(&qty.to_le_bytes());
        push_str32(&mut inner, desc)?;
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u8(1)?;
    out.blob(&stream)?;
    Ok(out.0)
}

/// F6-10 Exchange (`CExchangeStage`, Stage 16): `C->S 111`, `S->C 143, 144, 145, 147`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExchangeOfferItemWire {
    pub sys_item_id: u32,
    pub expire_systemtime: [u8; 16],
    pub qty: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExchangeOfferWire {
    pub lucci: u32,
    pub items: Vec<ExchangeOfferItemWire>,
}

impl ExchangeOfferWire {
    fn read_from(r: &mut Reader<'_>) -> io::Result<Self> {
        let lucci = r.u32()?;
        let count = usize::from(r.u8()?);
        let items = r.list(count, 21, |r| {
            let sys_item_id = r.u32()?;
            let raw = super::decode_bytes(r.take(16)?)?;
            let expire_systemtime: [u8; 16] = raw.try_into().map_err(|_| bad_seasonal_body())?;
            let qty = r.u8()?;
            Ok(ExchangeOfferItemWire {
                sys_item_id,
                expire_systemtime,
                qty,
            })
        })?;
        Ok(Self { lucci, items })
    }

    fn write_to(&self, out: &mut Writer) -> io::Result<()> {
        out.u32(self.lucci)?;
        out.count8(self.items.len())?;
        for item in &self.items {
            out.u32(item.sys_item_id)?;
            let enc = super::encode_bytes(&item.expire_systemtime)?;
            out.check_capacity(enc.len())?;
            out.0.extend_from_slice(&enc);
            out.u8(item.qty)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExchangeAction111 {
    Unlock,
    LockOffer(ExchangeOfferWire),
    Execute,
    Other(u8),
}

impl ExchangeAction111 {
    pub const OPCODE: u32 = 111;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let action = r.u8()?;
        let res = match action {
            2 => Self::Unlock,
            3 => Self::LockOffer(ExchangeOfferWire::read_from(&mut r)?),
            5 => Self::Execute,
            other => Self::Other(other),
        };
        r.finish()?;
        Ok(res)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        match self {
            Self::Unlock => out.u8(2)?,
            Self::LockOffer(offer) => {
                out.u8(3)?;
                offer.write_to(&mut out)?;
            }
            Self::Execute => out.u8(5)?,
            Self::Other(code) => out.u8(*code)?,
        }
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExchangeEvent144 {
    None,
    Unlocked(Vec<u8>),
    PartnerReady(Vec<u8>),
    WaitToConfirm,
    Canceled(Vec<u8>),
    Reset(Vec<u8>),
    ExchangePressed(Vec<u8>),
    WaitExchange,
    TradeComplete(ExchangeOfferWire, ExchangeOfferWire),
    Leaved,
    Joined,
    ResetOnError,
    AlreadyHave,
    IllegalLucci,
    FullOfBag,
}

impl ExchangeEvent144 {
    fn write_to(&self, out: &mut Writer) -> io::Result<()> {
        match self {
            Self::None => out.u8(0)?,
            Self::Unlocked(name) => {
                out.u8(1)?;
                out.string(name)?;
            }
            Self::PartnerReady(name) => {
                out.u8(4)?;
                out.string(name)?;
            }
            Self::WaitToConfirm => out.u8(5)?,
            Self::Canceled(name) => {
                out.u8(6)?;
                out.string(name)?;
            }
            Self::Reset(name) => {
                out.u8(7)?;
                out.string(name)?;
            }
            Self::ExchangePressed(name) => {
                out.u8(8)?;
                out.string(name)?;
            }
            Self::WaitExchange => out.u8(9)?,
            Self::TradeComplete(seat0_recv, seat1_recv) => {
                out.u8(10)?;
                seat0_recv.write_to(out)?;
                seat1_recv.write_to(out)?;
            }
            Self::Leaved => out.u8(11)?,
            Self::Joined => out.u8(12)?,
            Self::ResetOnError => out.u8(13)?,
            Self::AlreadyHave => out.u8(16)?,
            Self::IllegalLucci => out.u8(17)?,
            Self::FullOfBag => out.u8(18)?,
        }
        Ok(())
    }
}

pub fn encode_exchange_state_143(state: u8, event: &ExchangeEvent144) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(state)?;
    event.write_to(&mut out)?;
    Ok(out.0)
}

pub fn encode_exchange_event_144(event: &ExchangeEvent144) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    event.write_to(&mut out)?;
    Ok(out.0)
}

pub fn encode_exchange_offer_145(seat: u8, offer: &ExchangeOfferWire) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(seat)?;
    offer.write_to(&mut out)?;
    Ok(out.0)
}

pub fn encode_exchange_ssn_147(ok: u8) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(ok)?;
    Ok(out.0)
}

/// Decodes `CExchangeLobbyStrategy::SendCreateRoom` (`C->S 81` @ `0x00DAF2E0`):
/// `u8 room_type, str title, u32 char0, u32 char1, str password, u8 flag`
/// Verified against `sub_DAE9B0` + `sub_DAEFB0`:
/// - `room_type == 0`: `Phòng trao đổi` (2-seat Exchange, Stage 16 `CExchangeStage`, no password)
/// - `room_type == 1`: `Phòng chat` (12-seat ChatRoom, Stage 17 `CChatRoomStage`, optional password)
///
/// Rewrites into a standard `create81` body with `team_selector = 1` for Exchange rooms so
/// `S->C 86`/`87` flip `byte[0] = 1` (entering Stage 16 `CExchangeStage`).
pub fn rewrite_exchange_create81(body: &[u8]) -> io::Result<Option<(Vec<u8>, bool)>> {
    let mut r = Reader::new(body)?;
    let Ok(room_type) = r.u8() else {
        return Ok(None);
    };
    let is_exchange = room_type == 0;
    let Ok(title) = r.string() else {
        return Ok(None);
    };
    let Ok(_char0) = r.u32() else {
        return Ok(None);
    };
    let Ok(_char1) = r.u32() else {
        return Ok(None);
    };
    let Ok(password) = r.string() else {
        return Ok(None);
    };
    let Ok(_flag) = r.u8() else {
        return Ok(None);
    };
    if r.finish().is_err() {
        return Ok(None);
    }
    let out_title = if title.is_empty() {
        b"Exchange".as_slice()
    } else {
        title.as_slice()
    };
    let mut out = Writer::default();
    out.string(out_title)?;
    out.string(&password)?;
    out.u32(0)?; // room_mode = 0
    out.u32(if is_exchange { 1 } else { 0 })?; // team_selector = 1 -> S->C 86/87 byte0=1 -> Stage 16!
    for _ in 0..10 {
        out.u32(0)?;
    }
    for _ in 0..4 {
        out.u8(0)?;
    }
    Ok(Some((out.0, is_exchange)))
}

/// F6-11A: LuckyCard (`CLuckyCardSelectDlg`, `S->C 584` & `C->S 216`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LuckyCardOfferWire {
    /// `1` = Lucci (`qty_or_amount`), `2` = Count Item (`item_sys_id, qty`),
    /// `3` = Period Item (`item_sys_id, period_days`), `4` = Exp (`qty_or_amount`),
    /// `7` = Permanent (`period = 99999`), `11` = LuckyBean (`151821 | 152111`).
    pub reward_type: u16,
    pub item_sys_id: u32,
    pub qty_or_amount: u32,
    pub period_or_extra: u32,
}

/// `S->C 584 (0x248)` (`sub_E5D3A0 -> sub_E853D0`): deliver 3 post-match LuckyCards.
pub fn encode_lucky_card_offer_584(
    player_idx: u8,
    cards: &[LuckyCardOfferWire],
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(player_idx.min(1))?;
    out.count8(cards.len())?;
    for c in cards {
        out.u16(c.reward_type)?;
        out.u32(c.item_sys_id)?;
        out.u32(c.qty_or_amount)?;
        out.u32(c.period_or_extra)?;
    }
    Ok(out.0)
}

/// `C->S 216 (0xD8)` (`sub_E91E90`): player picks a LuckyCard (`0..2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LuckyCardPickRequest216 {
    pub player_idx: u8,
    pub card_idx: u8,
}

impl LuckyCardPickRequest216 {
    pub const OPCODE: u32 = 216;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let card_idx = r.u8()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            card_idx,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u8(self.card_idx)?;
        Ok(out.0)
    }
}

/// F6-11B: `CAMarble` (`CCAMarbleGameDlg`, `C->S 733` @ `sub_C4A230`).
/// `action`: `0` = roll dice, `1` = sync on open, `2 | 3 | 4` = claim lap/milestone reward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaMarbleRequest733 {
    pub board_id: u8,
    pub action: u8,
    pub player_idx: u8,
}

impl CaMarbleRequest733 {
    pub const OPCODE: u32 = 733;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let board_id = r.u8()?;
        let action = r.u8()?;
        let player_idx = r.u8()?;
        r.finish()?;
        Ok(Self {
            board_id,
            action,
            player_idx,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.board_id)?;
        out.u8(self.action)?;
        out.u8(self.player_idx)?;
        Ok(out.0)
    }
}

/// F6-11C: `Bingo` native reward popup (`S->C 32 case 16` @ `sub_DA4840` / `sub_82E1E0`
/// -> `CBingGoRewarDlgImgBack` `sub_C23A20` + `sub_C242E0`).
pub fn encode_bingo_reward_popup_32(
    bingo_num: u32,
    title: &[u8],
    desc: &[u8],
    reward_items: [u32; 3],
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(16)?;
    out.u32(bingo_num)?;
    out.string(title)?;
    out.string(desc)?;
    for item_id in reward_items {
        out.u32(item_id)?;
    }
    Ok(out.0)
}

/// `S->C 719` (`0x00D787C0 -> 0x004914E0`): configures live `CGlobalUI` event
/// buttons (`(0, 4)` = `BtTLShop`, `(1, 8)` = `BtDailyCa`, `(2, 11)` = `BtMagicMarket`)
/// plus dynamic bottom-bar button names read at `0x004915FC` (`GlobalUI/BtMagicMarket`).
pub fn encode_global_ui_buttons_719(buttons: &[(u32, u32, bool)]) -> io::Result<Vec<u8>> {
    encode_global_ui_buttons_719_with_names(buttons, &[])
}

pub fn encode_global_ui_buttons_719_with_names(
    buttons: &[(u32, u32, bool)],
    dynamic_names: &[&[u8]],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(8 + buttons.len() * 9 + dynamic_names.len() * 28);
    inner.extend_from_slice(&(buttons.len() as u32).to_le_bytes());
    for &(category, btn_kind, enabled) in buttons {
        if category > 3 || btn_kind > 13 {
            return Err(bad_seasonal_body());
        }
        inner.extend_from_slice(&category.to_le_bytes());
        inner.extend_from_slice(&btn_kind.to_le_bytes());
        inner.push(u8::from(enabled));
    }
    inner.extend_from_slice(&(dynamic_names.len() as u32).to_le_bytes());
    for &name in dynamic_names {
        push_str32(&mut inner, name)?;
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u8(1)?;
    out.blob(&stream)?;
    Ok(out.0)
}

/// Unified `CGachaponSingleton` (`KR 00967`, `0x12a9ec0`) codecs for
/// `CBasketDlg` (`568`/`569`/`572`/`564` -> `292`/`293`/`290`),
/// `CBingBingDlg` (`562`/`564` -> `290`) and `CBigLuckBoxDlg` (`563` -> `290`).
/// See `docs/f6/re-gachapon-protocol.md` for exact `kr-full.exe` VAs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketListRequest569 {
    pub basket_type: u8,
}

impl BasketListRequest569 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let basket_type = r.u8()?;
        r.finish()?;
        Ok(Self { basket_type })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.basket_type)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketWhackRequest568 {
    pub slot_mode: u8,
    pub field_a: u32,
    pub hammer_sys_item_id: u32,
    pub egg_id: u32,
    pub whack_count: u32,
    pub selected_idx: u32,
    pub flag1: u8,
    pub flag2: u8,
}

impl BasketWhackRequest568 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let slot_mode = r.u8()?;
        let field_a = r.u32()?;
        let hammer_sys_item_id = r.u32()?;
        let egg_id = r.u32()?;
        let whack_count = r.u32()?;
        let selected_idx = r.u32()?;
        let flag1 = r.u8()?;
        let flag2 = r.u8()?;
        r.finish()?;
        Ok(Self {
            slot_mode,
            field_a,
            hammer_sys_item_id,
            egg_id,
            whack_count,
            selected_idx,
            flag1,
            flag2,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.slot_mode)?;
        out.u32(self.field_a)?;
        out.u32(self.hammer_sys_item_id)?;
        out.u32(self.egg_id)?;
        out.u32(self.whack_count)?;
        out.u32(self.selected_idx)?;
        out.u8(self.flag1)?;
        out.u8(self.flag2)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketThrowAwayRequest572 {
    pub egg_id: u32,
    pub slot_mode: u8,
}

impl BasketThrowAwayRequest572 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let egg_id = r.u32()?;
        let slot_mode = r.u8()?;
        r.finish()?;
        Ok(Self { egg_id, slot_mode })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.egg_id)?;
        out.u8(self.slot_mode)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BingBingSpinRequest562 {
    pub card_mode: u8,
    pub coupon_sn: u32,
    pub count: u32,
}

impl BingBingSpinRequest562 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let card_mode = r.u8()?;
        let coupon_sn = r.u32()?;
        let count = r.u32()?;
        r.finish()?;
        Ok(Self {
            card_mode,
            coupon_sn,
            count,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.card_mode)?;
        out.u32(self.coupon_sn)?;
        out.u32(self.count)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigLuckBoxOpenRequest563 {
    pub box_type: u8,
    pub item_sn: u32,
}

impl BigLuckBoxOpenRequest563 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let box_type = r.u8()?;
        let item_sn = r.u32()?;
        r.finish()?;
        Ok(Self { box_type, item_sn })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.box_type)?;
        out.u32(self.item_sn)?;
        Ok(out.0)
    }
}

/// `C->S 571 (0x23b)` (`0x1076adb` / `0xbec4b0`): open Basket Egg dialog request (`u8 mode`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketOpenRequest571 {
    pub mode: u8,
}

impl BasketOpenRequest571 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let mode = r.u8()?;
        r.finish()?;
        Ok(Self { mode })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.mode)?;
        Ok(out.0)
    }
}

/// `C->S 575 (0x23f)` (`0xbec645` / `0x1076c67`): open `CBigLuckBoxDlg` request (`u8 player_idx`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigLuckBoxOpenDlgRequest575 {
    pub player_idx: u8,
}

impl BigLuckBoxOpenDlgRequest575 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        r.finish()?;
        Ok(Self { player_idx })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        Ok(out.0)
    }
}

/// `S->C 295 (0x127)` (`0xd85a30`): open `CBigLuckBoxDlg` (`u8 player_idx(0..1), u32 preferred_box_sys_id`).
pub fn encode_open_bigluckbox_295(
    player_idx: u8,
    preferred_box_sys_id: u32,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(player_idx.min(1))?;
    out.u32(preferred_box_sys_id)?;
    Ok(out.0)
}

/// `S->C 682 (0x2aa)` (`CBigLuckBoxDlg::sub_BB5670 -> sub_BB5750`): list available BigLuckBox `sys_item_id`s.
pub fn encode_bigluckbox_list_682(box_sys_item_ids: &[u32]) -> io::Result<Vec<u8>> {
    let count = u8::try_from(box_sys_item_ids.len()).map_err(|_| bad_seasonal_body())?;
    let mut out = Writer::default();
    out.u8(count)?;
    for &id in box_sys_item_ids {
        out.u32(id)?;
    }
    Ok(out.0)
}

/// `C->S 774 (0x306)` (`0x117571e` `case 86`): open SelectionBox (`CSelectionItemBoxDlg`) from MyPage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionBoxOpenRequest774 {
    pub player_idx: u8,
    pub box_sys_item_id: u32,
}

impl SelectionBoxOpenRequest774 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let box_sys_item_id = r.u32()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            box_sys_item_id,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.box_sys_item_id)?;
        Ok(out.0)
    }
}

/// One selectable reward entry inside `S->C 744` (`CSelectionItemBoxDlg::sub_D787F0 -> sub_C6FA50`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionBoxOption744 {
    pub sys_item_id: u32,
    pub qty: u32,
    pub period_days: u32,
    pub desc: Vec<u8>,
    pub expire_year: u16,
    pub expire_month: u16,
    pub expire_day: u16,
}

/// `S->C 744 (0x2e8)` (`sub_D787F0`): open `CSelectionItemBoxDlg` with selectable item list.
pub fn encode_selection_box_open_744(
    player_idx: u8,
    box_sys_item_id: u32,
    options: &[SelectionBoxOption744],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(options.len() * 48);
    for opt in options {
        inner.extend_from_slice(&opt.sys_item_id.to_le_bytes());
        inner.extend_from_slice(&opt.qty.to_le_bytes());
        inner.extend_from_slice(&opt.period_days.to_le_bytes());
        push_str32(&mut inner, &opt.desc)?;
        inner.extend_from_slice(&encode_systemtime_16(
            opt.expire_year,
            opt.expire_month,
            opt.expire_day,
            23,
        ));
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let count = u32::try_from(options.len()).map_err(|_| bad_seasonal_body())?;
    let mut out = Writer::default();
    out.u8(player_idx.min(1))?;
    out.u32(box_sys_item_id)?;
    out.u32(count)?;
    out.blob(&stream)?;
    Ok(out.0)
}

/// `C->S 773 (0x305)` (`sub_C708F0` at `0xc70a61`): player confirms chosen option index in `CSelectionItemBoxDlg`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionBoxChooseRequest773 {
    pub player_idx: u8,
    pub box_sys_item_id: u32,
    pub selected_idx: u32,
}

impl SelectionBoxChooseRequest773 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let box_sys_item_id = r.u32()?;
        let selected_idx = r.u32()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            box_sys_item_id,
            selected_idx,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.box_sys_item_id)?;
        out.u32(self.selected_idx)?;
        Ok(out.0)
    }
}

/// `S->C 745 (0x2e9)` (`sub_C70190`): `CSelectionItemBoxDlg` success reply (`u8 ok=1, u32 chosen_sys_item_id`).
pub fn encode_selection_box_result_745_ok(chosen_sys_item_id: u32) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(1)?;
    out.u32(chosen_sys_item_id)?;
    Ok(out.0)
}

/// `S->C 745 (0x2e9)` (`sub_C70190`): `CSelectionItemBoxDlg` error reply (`u8 ok=0, u8 err_code 1..=5`).
pub fn encode_selection_box_result_745_err(err_code: u8) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(0)?;
    out.u8(err_code)?;
    Ok(out.0)
}

/// `C->S 586 (0x24a)` (`0xbec5c0`): open `CBbokkiDlg` (`MarbleCoin` / Hũ Ngọc) (`u8 player_idx`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinOpenRequest586 {
    pub player_idx: u8,
}

impl MarbleCoinOpenRequest586 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        r.finish()?;
        Ok(Self { player_idx })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        Ok(out.0)
    }
}

/// `S->C 328 (0x148)` (`sub_D85AF0 -> sub_12A9B00`): open `CBbokkiDlg` (`u8 player_idx, u32 preferred_coin_id, u8 bonus_flag`).
pub fn encode_marble_coin_open_328(
    player_idx: u8,
    preferred_coin_sys_id: u32,
    bonus_flag: u8,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(player_idx.min(1))?;
    out.u32(preferred_coin_sys_id)?;
    out.u8(bonus_flag)?;
    Ok(out.0)
}

/// `C->S 587 (0x24b)` (`0xc06ed0`): request MarbleCoin key list & counts (`u8 player_idx`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinListRequest587 {
    pub player_idx: u8,
}

impl MarbleCoinListRequest587 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        r.finish()?;
        Ok(Self { player_idx })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        Ok(out.0)
    }
}

/// `S->C 329 (0x149)` (`sub_C07FF0`): deliver MarbleCoin `(coin_sys_item_id, owned_qty)` pairs.
pub fn encode_marble_coin_list_329(reset_idx: bool, entries: &[(u32, u32)]) -> io::Result<Vec<u8>> {
    let count = u32::try_from(entries.len()).map_err(|_| bad_seasonal_body())?;
    let mut out = Writer::default();
    out.u8(u8::from(reset_idx))?;
    out.u32(count)?;
    for &(coin_sys_id, owned_qty) in entries {
        out.u32(coin_sys_id)?;
        out.u32(owned_qty)?;
    }
    Ok(out.0)
}

/// `C->S 588 (0x24c)` (`0xc04120`): crack a MarbleCoin jar (`CBbokkiDlg`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinCrackRequest588 {
    pub player_idx: u8,
    pub jar_slot_idx: u8,
    pub use_count: u8,
    pub is_bonus: u8,
    pub is_blood: u8,
    pub coin_sys_item_id: u32,
}

impl MarbleCoinCrackRequest588 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let jar_slot_idx = r.u8()?;
        let use_count = r.u8()?;
        let is_bonus = r.u8()?;
        let is_blood = r.u8()?;
        let coin_sys_item_id = r.u32()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            jar_slot_idx,
            use_count,
            is_bonus,
            is_blood,
            coin_sys_item_id,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u8(self.jar_slot_idx)?;
        out.u8(self.use_count)?;
        out.u8(self.is_bonus)?;
        out.u8(self.is_blood)?;
        out.u32(self.coin_sys_item_id)?;
        Ok(out.0)
    }
}

/// `C->S 589 (0x24d)` (`0xc06ff7`): MarbleCoin try-again / confirm (`u8 player_idx, u32 coin_sys_id, u8 flag`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinRetryRequest589 {
    pub player_idx: u8,
    pub coin_sys_item_id: u32,
    pub flag: u8,
}

impl MarbleCoinRetryRequest589 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let coin_sys_item_id = r.u32()?;
        let flag = r.u8()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            coin_sys_item_id,
            flag,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.coin_sys_item_id)?;
        out.u8(self.flag)?;
        Ok(out.0)
    }
}

/// `C->S 590 (0x24e)` (`0xc07096`): MarbleCoin regenerate jars (`u8 player_idx, u8 is_blood, u8 is_bonus, u8 flag`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinRegenRequest590 {
    pub player_idx: u8,
    pub is_blood: u8,
    pub is_bonus: u8,
    pub flag: u8,
}

impl MarbleCoinRegenRequest590 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let is_blood = r.u8()?;
        let is_bonus = r.u8()?;
        let flag = r.u8()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            is_blood,
            is_bonus,
            flag,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u8(self.is_blood)?;
        out.u8(self.is_bonus)?;
        out.u8(self.flag)?;
        Ok(out.0)
    }
}

/// `C->S 592 (0x250)` (`0xc098d4`): MarbleCoin bonus-board toggle (`u8 player_idx, u32 coin_sys_id, u8 enter_bonus, u8 flag`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinBonusRequest592 {
    pub player_idx: u8,
    pub coin_sys_item_id: u32,
    pub enter_bonus: u8,
    pub flag: u8,
}

impl MarbleCoinBonusRequest592 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let coin_sys_item_id = r.u32()?;
        let enter_bonus = r.u8()?;
        let flag = r.u8()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            coin_sys_item_id,
            enter_bonus,
            flag,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.coin_sys_item_id)?;
        out.u8(self.enter_bonus)?;
        out.u8(self.flag)?;
        Ok(out.0)
    }
}

/// One preview reward slot in `S->C 330` (`sub_C08170`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarbleCoinPreviewSlot330 {
    pub slot_idx: u32,
    pub group_id: u32,
    pub reward_sys_item_id: u32,
    pub qty: u32,
    pub period_days: u32,
    pub extra: u32,
}

/// `S->C 330 (0x14a)` (`sub_C08170`): deliver preview/bonus jar rewards.
pub fn encode_marble_coin_preview_330(slots: &[MarbleCoinPreviewSlot330]) -> io::Result<Vec<u8>> {
    let count = u32::try_from(slots.len()).map_err(|_| bad_seasonal_body())?;
    let mut out = Writer::default();
    out.u32(count)?;
    for s in slots {
        out.u32(s.slot_idx)?;
        out.u32(s.group_id)?;
        out.u32(s.reward_sys_item_id)?;
        out.u32(s.qty)?;
        out.u32(s.period_days)?;
        out.u32(s.extra)?;
    }
    Ok(out.0)
}

/// `S->C 331 (0x14b)` (`sub_C083E0`): MarbleCoin gauge / mode sync reply.
pub fn encode_marble_coin_state_331(
    ok: bool,
    player_idx: u8,
    coin_sys_item_id: u32,
    is_bonus: bool,
    trigger_bonus_anim: bool,
    gauge_add: u32,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(u8::from(ok))?;
    out.u8(player_idx.min(1))?;
    out.u32(coin_sys_item_id)?;
    out.u8(u8::from(is_bonus))?;
    out.u8(u8::from(trigger_bonus_anim))?;
    out.u32(gauge_add)?;
    Ok(out.0)
}

/// `S->C 332 (0x14c)` (`sub_C08540`): MarbleCoin blood-mode flag reply.
pub fn encode_marble_coin_blood_332(flag: u8) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(flag)?;
    Ok(out.0)
}

/// `C->S 722 (0x2d2)` (`CItemPeriodChangerDlg::sub_C90D80`): apply TimeStop (`77_173`) to a timed item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeStopRequest722 {
    pub player_idx: u8,
    pub timestop_sys_item_id: u32,
    pub target_sys_item_id: u32,
}

impl TimeStopRequest722 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let timestop_sys_item_id = r.u32()?;
        let target_sys_item_id = r.u32()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            timestop_sys_item_id,
            target_sys_item_id,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.timestop_sys_item_id)?;
        out.u32(self.target_sys_item_id)?;
        Ok(out.0)
    }
}

/// `S->C 317 (0x13d)` (`sub_D84410`) success branch:
/// `u8 ok(1), u8 player_idx, u32 timestop_sys_id, u32 target_sys_id, 8*u16 SYSTEMTIME (CRecvPacket+128), u32 new_hours`.
pub fn encode_timestop_result_317_ok(
    player_idx: u8,
    timestop_sys_item_id: u32,
    target_sys_item_id: u32,
    expire_year: u16,
    expire_month: u16,
    expire_day: u16,
    new_hours: u32,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(1)?;
    out.u8(player_idx.min(1))?;
    out.u32(timestop_sys_item_id)?;
    out.u32(target_sys_item_id)?;
    // `CRecvPacket::vtable+128` (`sub_14EE150`) executes 8 sequential `ReadU16` (`+64`) calls.
    out.u16(expire_year)?;
    out.u16(expire_month)?;
    out.u16(0)?; // wDayOfWeek
    out.u16(expire_day)?;
    out.u16(0)?; // wHour
    out.u16(0)?; // wMinute
    out.u16(0)?; // wSecond
    out.u16(0)?; // wMilliseconds
    out.u32(new_hours)?;
    Ok(out.0)
}

/// `S->C 317 (0x13d)` (`sub_D84410`) failure branch (`PeriodChange_fail`).
pub fn encode_timestop_result_317_err(
    player_idx: u8,
    timestop_sys_item_id: u32,
    target_sys_item_id: u32,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(0)?;
    out.u8(player_idx.min(1))?;
    out.u32(timestop_sys_item_id)?;
    out.u32(target_sys_item_id)?;
    Ok(out.0)
}

/// `S->C 294 (0x126)` (`0xd85940`): server-side open `CBasketDlg` (`u8 mode(0..1), u8 flag, u32 item_id`).
pub fn encode_open_basket_294(mode: u8, flag: u8, item_id: u32) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(mode.min(1))?;
    out.u8(flag)?;
    out.u32(item_id)?;
    Ok(out.0)
}

/// Entry inside `S->C 292` (`CBasketDlg::0x129ac60`) `CISmartStream`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketEggEntry292 {
    pub egg_id: u32,
    pub hammer_sys_item_id: u32,
    pub egg_group_or_cost: u32,
    pub label: Vec<u8>,
    pub egg_color: u8,
}

/// `S->C 292 (0x124)` (`0x129ac60`): `u32 count` + (when `count > 0`) `CISmartStream`.
pub fn encode_basket_list_292(entries: &[BasketEggEntry292]) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    let count = u32::try_from(entries.len()).map_err(|_| bad_seasonal_body())?;
    out.u32(count)?;
    if !entries.is_empty() {
        let mut inner = Vec::with_capacity(entries.len() * 24);
        for e in entries {
            inner.extend_from_slice(&e.egg_id.to_le_bytes());
            inner.extend_from_slice(&e.hammer_sys_item_id.to_le_bytes());
            inner.extend_from_slice(&e.egg_group_or_cost.to_le_bytes());
            push_str32(&mut inner, &e.label)?;
            inner.push(e.egg_color);
        }
        let stream = encode_smart_stream_18_raw(&inner)?;
        out.blob(&stream)?;
    }
    Ok(out.0)
}

/// `S->C 293 (0x125)` (`0x129ae70`): `u32 count`, `count * (u32 sys_item_id, u32 qty)`.
pub fn encode_basket_display_293(items: &[(u32, u32)]) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    let count = u32::try_from(items.len()).map_err(|_| bad_seasonal_body())?;
    out.u32(count)?;
    for &(sys_item_id, qty) in items {
        out.u32(sys_item_id)?;
        out.u32(qty)?;
    }
    Ok(out.0)
}

/// Single reward item inside `S->C 290` (`0x12aa56d`) `CISmartStream`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GachaponRewardItem290 {
    pub item_sn: u32,
    pub sys_item_id: u32,
    pub term_or_expire: u32,
    pub qty: u32,
    pub extra_flag: u32,
    pub prize_label: Vec<u8>,
    pub is_rare_announce: u8,
    /// Sub-items actually inserted into `CInventory` (`0x11aece0`) as `(sys_item_id, term, qty)`.
    pub bag_inserts: Vec<(u32, u32, u32)>,
}

/// Unified `S->C 290 (0x122)` (`0x12aa3c8`) success payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GachaponSuccess290 {
    pub slot_or_kind: u8,
    pub consumed_item_sn: u32,
    pub consumed_qty: u32,
    pub bonus_coupon_add: u32,
    pub timestamp_bits: u64,
    pub result_flag: u8,
    pub param_a: u32,
    pub is_offline_prize: u8,
    pub is_multi_mode: u8,
    pub is_alt_mode: u8,
    pub param_b: u32,
    pub rewards: Vec<GachaponRewardItem290>,
    pub extra_display: Vec<(u32, u32)>,
}

/// `S->C 290 (0x122)` error branch (`0x12aa2f8..0x12aa3c3`).
pub fn encode_gachapon_result_290_err(
    err_a: u32,
    err_b: u32,
    err_code: i8,
    extra: Option<u32>,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(0)?;
    out.u32(err_a)?;
    out.u32(err_b)?;
    out.u8(err_code as u8)?;
    match err_code {
        3 => out.u8(extra.unwrap_or(0) as u8)?,
        7 => out.u32(extra.unwrap_or(0))?,
        _ => {}
    }
    Ok(out.0)
}

/// `S->C 290 (0x122)` success branch (`0x12aa3c8..0x12aaae0`).
pub fn encode_gachapon_result_290_ok(res: &GachaponSuccess290) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(1)?;
    out.u8(res.slot_or_kind)?;
    out.u32(res.consumed_item_sn)?;
    out.u32(res.consumed_qty)?;
    out.u32(res.bonus_coupon_add)?;
    out.u64(res.timestamp_bits)?;
    out.u8(res.result_flag)?;
    out.u32(res.param_a)?;
    out.u8(res.is_offline_prize)?;
    out.u8(res.is_multi_mode)?;
    out.u8(res.is_alt_mode)?;
    out.u32(res.param_b)?;

    let mut inner = Vec::with_capacity(64 + res.rewards.len() * 48);
    let reward_cnt = u8::try_from(res.rewards.len()).map_err(|_| bad_seasonal_body())?;
    inner.push(reward_cnt);
    for item in &res.rewards {
        inner.extend_from_slice(&item.item_sn.to_le_bytes());
        inner.extend_from_slice(&item.sys_item_id.to_le_bytes());
        inner.extend_from_slice(&item.term_or_expire.to_le_bytes());
        inner.extend_from_slice(&item.qty.to_le_bytes());
        inner.extend_from_slice(&item.extra_flag.to_le_bytes());
        push_str32(&mut inner, &item.prize_label)?;
        inner.push(item.is_rare_announce);
        let sub_cnt = u8::try_from(item.bag_inserts.len()).map_err(|_| bad_seasonal_body())?;
        inner.push(sub_cnt);
        for &(sub_sys_id, sub_term, sub_qty) in &item.bag_inserts {
            inner.extend_from_slice(&sub_sys_id.to_le_bytes());
            inner.extend_from_slice(&sub_term.to_le_bytes());
            inner.extend_from_slice(&sub_qty.to_le_bytes());
        }
    }
    let extra_cnt = u8::try_from(res.extra_display.len()).map_err(|_| bad_seasonal_body())?;
    inner.push(extra_cnt);
    for &(sys_id, qty) in &res.extra_display {
        inner.extend_from_slice(&sys_id.to_le_bytes());
        inner.extend_from_slice(&qty.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    out.blob(&stream)?;
    Ok(out.0)
}

#[cfg(test)]
mod wave3a_f6_codec_tests {
    use super::*;

    #[test]
    fn quest_table_state_accept_progress_cancel_and_reward_encode_cleanly() {
        let rows = vec![
            QuestTableRow277 {
                quest_id: 101,
                script_name: b"WelcomeToBnB.luc".to_vec(),
                flag: 1,
            },
            QuestTableRow277 {
                quest_id: 102,
                script_name: b"Novice.luc".to_vec(),
                flag: 1,
            },
        ];
        let body277 = encode_quest_table_277(&rows).expect("277");
        assert_eq!(decode_quest_table_277(&body277).expect("decode 277"), rows);

        let entry = QuestEntry48 {
            quest_id: 101,
            steps: [1, 0, 0, 0, 1, 0],
            state: 2,
            reward_lucci: 2500,
            reward_exp: 100,
            reward_item_id: 151350,
            is_new: 1,
            is_repeat: 0,
        };
        assert_eq!(QuestEntry48::from_bytes(&entry.to_bytes()), entry);

        // `CAHero*` & `PCRoom*` scripts are rejected fail-closed in `S->C 273`.
        assert!(encode_quest_list_273(0, 101, &[entry], &[(999, b"CAHeroQuest.luc")]).is_err());
        assert!(encode_quest_list_273(0, 101, &[entry], &[(999, b"PCRoomDaily.luc")]).is_err());

        let body273 =
            encode_quest_list_273(0, 101, &[entry], &[(101, b"WelcomeToBnB.luc")]).expect("273");
        let mut r = Reader::new(&body273).unwrap();
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 101);
        assert_eq!(r.u32().unwrap(), 1);
        let entries_stream = r.blob().unwrap();
        assert_eq!(r.u32().unwrap(), 0);
        let scripts_stream = r.blob().unwrap();
        assert_eq!(r.u8().unwrap(), 0);
        r.finish().unwrap();
        let entries_inner = decode_smart_stream_18(&entries_stream, 4096).unwrap();
        assert_eq!(entries_inner.len(), 48);
        let scripts_inner = decode_smart_stream_18(&scripts_stream, 4096).unwrap();
        let mut sr: &[u8] = &scripts_inner;
        assert_eq!(u32::from_le_bytes(sr[..4].try_into().unwrap()), 101);
        sr = &sr[4..];
        assert_eq!(read_str32(&mut sr).unwrap(), b"WelcomeToBnB.luc");
        assert_eq!(sr, &0u32.to_le_bytes());

        let mut open512 = Writer::default();
        open512.u8(7).unwrap();
        open512.u8(0).unwrap();
        open512.u16(0).unwrap();
        open512.u8(1).unwrap();
        open512.u8(0).unwrap();
        assert_eq!(decode_quest_dlg_open_512(&open512.0).unwrap(), Some(1));
        assert_eq!(decode_quest_dlg_open_512(&[0x5a; 4]).unwrap(), None);

        let mut dm759 = Writer::default();
        dm759.u16(1).unwrap();
        dm759.u8(0).unwrap();
        assert_eq!(decode_daily_mission_759(&dm759.0).unwrap(), (1, 0));

        assert!(!encode_quest_update_274(0, &[entry]).unwrap().is_empty());
        assert!(!encode_quest_single_276(0, &entry).unwrap().is_empty());
        assert!(
            !encode_quest_reward_674(
                b"Quest Complete!",
                &[101, 2500, 151350, 1, 0, 0, 0, 0, 0, 0, 0, 0],
            )
            .unwrap()
            .is_empty()
        );

        let mut req46 = Writer::default();
        req46.u8(0).unwrap();
        req46.u32(102).unwrap();
        assert_eq!(
            QuestClientRequest::decode(46, &req46.0).unwrap(),
            QuestClientRequest::Accept46 {
                user_idx: 0,
                quest_id: 102,
            }
        );
        let mut req764 = Writer::default();
        req764.u8(0).unwrap();
        req764.u32(101).unwrap();
        req764.u32(2).unwrap();
        assert_eq!(
            QuestClientRequest::decode(764, &req764.0).unwrap(),
            QuestClientRequest::SelectClaim764 {
                user_idx: 0,
                quest_id: 101,
                reward_choice: 2,
            }
        );
    }

    #[test]
    fn attendance_capass_tlshop_magic_market_and_magic_book_roundtrip() {
        let att_req = AttendanceRequest549::decode(&[0x5b, 0x5a, 0x5a]).expect("549 poll");
        assert_eq!(
            att_req,
            AttendanceRequest549 {
                action: 1,
                tab: 0,
                day_or_flag: 0,
            }
        );
        assert_eq!(att_req.encode().unwrap(), vec![0x5b, 0x5a, 0x5a]);
        let days = [AttendanceDayEntry {
            day_no: 1,
            reward_sys_id: 151350,
            label: b"Day 1".to_vec(),
            qty: 10,
            state: 1,
            extra_b: 1000,
            desc: b"Thuong ngay 1".to_vec(),
            extra_c: 0,
        }];
        assert!(
            !encode_attendance_712(0, false, 0, &days)
                .unwrap()
                .is_empty()
        );
        assert!(!encode_attendance_gauge_713(1, 7).unwrap().is_empty());

        let cts = encode_ctimestamp_16(2027, 12, 31, 23);
        assert_eq!(u16::from_le_bytes([cts[4], cts[5]]), 31);
        assert_eq!(u16::from_le_bytes([cts[6], cts[7]]), 23);
        let ts = encode_systemtime_16(2027, 12, 31, 23);
        assert_eq!(u16::from_le_bytes([ts[4], ts[5]]), 0);
        assert_eq!(u16::from_le_bytes([ts[6], ts[7]]), 31);
        let cap1 = encode_capass_season_661_tag1(1, 10, cts, cts).unwrap();
        let cap1_dec = SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &cap1).unwrap();
        assert_eq!(cap1_dec.tag, 1);
        assert!(
            !decode_smart_stream_18(&cap1_dec.payload, 4096)
                .unwrap()
                .is_empty()
        );
        assert!(!encode_capass_open_661_tag0(0, 0).unwrap().is_empty());
        let cap4 = encode_capass_point_store_661_tag4(&[CaPassPointTierEntry {
            point_item_sn: 1,
            req_points: 100,
            track: b"Basic".to_vec(),
            reward_sys_item_id: 700_201,
            reward_qty: 50,
            reward_period_days: 0,
            desc: b"Pass Coin x50".to_vec(),
        }])
        .unwrap();
        let cap4_dec = SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &cap4).unwrap();
        assert_eq!(cap4_dec.tag, 4);
        let cap4_inner = decode_smart_stream_18(&cap4_dec.payload, 4096).unwrap();
        assert_eq!(cap4_inner[0], 1);
        assert_eq!(cap4_inner.len(), 1 + 4 + 4 + (4 + 5) + 4 + 4 + 4 + (4 + 13));
        assert!(
            !encode_capass_store_menu_661_tag2(&[CaPassStoreMenuEntry {
                menu_id: 1,
                menu_name: b"LANBoom".to_vec(),
                sort_order: 1,
                start_ts: cts,
                end_ts: cts,
            }])
            .unwrap()
            .is_empty()
        );
        assert!(
            !encode_capass_store_items_661_tag3(&[CaPassStoreItemEntry {
                shop_uid: 1001,
                menu_name: b"LANBoom".to_vec(),
                reward_sys_item_id: 150_443,
                reward_qty: 5,
                reward_period_days: 0,
                limit_type: 3,
                limit_count: 5,
                coin_sys_item_id: 700_201,
                coin_price: 50,
                req_pass_points: 0,
                desc1: b"Hammer".to_vec(),
                desc2: b"Egg hammer".to_vec(),
            }])
            .unwrap()
            .is_empty()
        );
        assert!(
            !encode_capass_store_restrictions_661_tag5(0, &[(1001, 1, cts)])
                .unwrap()
                .is_empty()
        );
        assert!(
            !encode_capass_point_history_661_tag6(0, &[(b"Basic", 1, cts)])
                .unwrap()
                .is_empty()
        );
        assert!(
            !encode_capass_user_state_661_tag7(250, true)
                .unwrap()
                .is_empty()
        );
        assert!(
            !encode_capass_store_buy_result_661_tag8(
                0, 0, 150_443, 5, 0, b"Hammer", 700_201, 50, 1001, cts,
            )
            .unwrap()
            .is_empty()
        );
        assert!(
            !encode_capass_point_claim_result_661_tag9(0, 0, 700_201, 50, 0, 1, b"Pass Coin x50")
                .unwrap()
                .is_empty()
        );

        let tl0 = encode_tlshop_open_612_tag0(0, 0, 1, ts, 3).unwrap();
        let tl0_dec = TlShopFrame::decode(&tl0).unwrap();
        assert_eq!(tl0_dec.tag, 0);
        assert_eq!(tl0_dec.inner.len(), 30);
        let dtt = encode_dropthetem_open_613_tag0(cts).unwrap();
        let dtt_dec = TlShopFrame::decode(&dtt).unwrap();
        assert_eq!(dtt_dec.tag, 0);
        assert_eq!(dtt_dec.inner.len(), 62);

        let mm_req = SeasonalBuffer {
            tag: 2,
            payload: encode_smart_stream_18_raw(&[1, 2]).unwrap(),
        }
        .encode(SeasonalBufferRoute::MagicMarketRequest)
        .unwrap();
        assert_eq!(
            decode_magic_market_request_667(&mm_req).unwrap(),
            (2, vec![1, 2])
        );
        assert!(
            !encode_magic_market_open_672_tag0(0, 0, 0)
                .unwrap()
                .is_empty()
        );
        assert!(!encode_magic_book_open_450().unwrap().is_empty());
        assert!(
            !encode_global_ui_buttons_719(&[
                (0, 4, true),
                (1, 7, true),
                (1, 8, true),
                (2, 11, true)
            ])
            .unwrap()
            .is_empty()
        );
    }

    #[test]
    fn gachapon_and_basket_codecs_round_trip_and_match_kr00967_layout() {
        let req569 = BasketListRequest569 { basket_type: 0 };
        assert_eq!(
            BasketListRequest569::decode(&req569.encode().unwrap()).unwrap(),
            req569
        );

        let req568 = BasketWhackRequest568 {
            slot_mode: 0,
            field_a: 1,
            hammer_sys_item_id: 150443,
            egg_id: 1001,
            whack_count: 1,
            selected_idx: 0,
            flag1: 1,
            flag2: 0,
        };
        assert_eq!(
            BasketWhackRequest568::decode(&req568.encode().unwrap()).unwrap(),
            req568
        );

        let req572 = BasketThrowAwayRequest572 {
            egg_id: 1001,
            slot_mode: 0,
        };
        assert_eq!(
            BasketThrowAwayRequest572::decode(&req572.encode().unwrap()).unwrap(),
            req572
        );

        let req562 = BingBingSpinRequest562 {
            card_mode: 1,
            coupon_sn: 42,
            count: 5,
        };
        assert_eq!(
            BingBingSpinRequest562::decode(&req562.encode().unwrap()).unwrap(),
            req562
        );

        let req563 = BigLuckBoxOpenRequest563 {
            box_type: 0,
            item_sn: 77,
        };
        assert_eq!(
            BigLuckBoxOpenRequest563::decode(&req563.encode().unwrap()).unwrap(),
            req563
        );

        let list292 = encode_basket_list_292(&[BasketEggEntry292 {
            egg_id: 1001,
            hammer_sys_item_id: 150443,
            egg_group_or_cost: 1,
            label: b"Alsong Egg".to_vec(),
            egg_color: 2,
        }])
        .unwrap();
        assert!(list292.len() > 10);

        let disp293 = encode_basket_display_293(&[(50001, 5), (151350, 10)]).unwrap();
        assert_eq!(disp293.len(), 4 + 2 * 8);

        let err290 = encode_gachapon_result_290_err(1, 0, 3, Some(2)).unwrap();
        assert_eq!(err290.len(), 1 + 4 + 4 + 1 + 1);
        let mut r_err = Reader::new(&err290).unwrap();
        assert_eq!(r_err.u8().unwrap(), 0);
        assert_eq!(r_err.u32().unwrap(), 1);
        assert_eq!(r_err.u32().unwrap(), 0);
        assert_eq!(r_err.u8().unwrap(), 3);
        assert_eq!(r_err.u8().unwrap(), 2);
        r_err.finish().unwrap();

        let ok290 = encode_gachapon_result_290_ok(&GachaponSuccess290 {
            slot_or_kind: 0,
            consumed_item_sn: 150443,
            consumed_qty: 1,
            bonus_coupon_add: 0,
            timestamp_bits: 0,
            result_flag: 0,
            param_a: 0,
            is_offline_prize: 0,
            is_multi_mode: 0,
            is_alt_mode: 0,
            param_b: 0,
            rewards: vec![GachaponRewardItem290 {
                item_sn: 50001,
                sys_item_id: 50001,
                term_or_expire: 0,
                qty: 5,
                extra_flag: 0,
                prize_label: b"Needle x5".to_vec(),
                is_rare_announce: 0,
                bag_inserts: vec![(50001, 0, 5)],
            }],
            extra_display: Vec::new(),
        })
        .unwrap();
        let mut r_ok = Reader::new(&ok290).unwrap();
        assert_eq!(r_ok.u8().unwrap(), 1);
        assert_eq!(r_ok.u8().unwrap(), 0);
        assert_eq!(r_ok.u32().unwrap(), 150443);
        assert_eq!(r_ok.u32().unwrap(), 1);
        assert!(ok290.len() > 40);
    }

    #[test]
    fn dropthetem_595_and_613_codecs_round_trip() {
        let cases = [
            DropTheTemRequest595::Open { player_idx: 0 },
            DropTheTemRequest595::Close { player_idx: 0 },
            DropTheTemRequest595::Spin {
                player_idx: 0,
                board_kind: 1,
            },
            DropTheTemRequest595::Refresh {
                player_idx: 0,
                board_kind: 0,
            },
            DropTheTemRequest595::ClaimPointReward {
                player_idx: 0,
                reward_kind: 1,
                reward_idx: 2,
            },
            DropTheTemRequest595::Ack {
                player_idx: 0,
                err: 0,
            },
            DropTheTemRequest595::ToggleLock {
                player_idx: 0,
                board_kind: 0,
                slot_idx: 5,
            },
            DropTheTemRequest595::PcRoomRefresh {
                player_idx: 0,
                board_kind: 1,
            },
            DropTheTemRequest595::OpenSeasonShop { player_idx: 0 },
            DropTheTemRequest595::BuySeasonShopNormal {
                player_idx: 0,
                shop_item_uid: 101,
            },
            DropTheTemRequest595::BuySeasonShopSpecial {
                player_idx: 0,
                shop_item_uid: 202,
            },
        ];
        for c in &cases {
            let wire = c.encode().unwrap();
            assert_eq!(&DropTheTemRequest595::decode(&wire).unwrap(), c);
        }

        let ts = encode_ctimestamp_16(2027, 12, 31, 23);
        let slot = DttSlotWire {
            slot_uid: 1,
            is_s_item: 1,
            sys_item_id: 150_443,
            count: 3,
            period_days: 0,
            label: b"Hammer".to_vec(),
        };
        let board = DttBoardWire {
            board_kind: 0,
            pcroom_refresh_left: 3,
            next_refresh_ts: ts,
            slots: std::array::from_fn(|_| slot.clone()),
        };
        let b1 = encode_dropthetem_boards_613(
            0,
            0,
            20,
            [1, 0, 0, 0],
            std::slice::from_ref(&board),
            Some(30),
        )
        .unwrap();
        assert_eq!(TlShopFrame::decode(&b1).unwrap().tag, 1);
        let b2 =
            encode_dropthetem_boards_613(0, 0, 20, [1, 0, 0, 0], &[board.clone(), board], Some(30))
                .unwrap();
        assert_eq!(TlShopFrame::decode(&b2).unwrap().tag, 2);

        let rew = DttPointRewardWire {
            reward_uid: 10,
            reward_kind: 1,
            required_point: 10,
            sys_item_id: 50_001,
            count: 15,
            period_days: 0,
            name: b"Needle".to_vec(),
            desc: b"10P".to_vec(),
            extra: 0,
        };
        let r3 = encode_dropthetem_point_rewards_613_tag3(&std::array::from_fn(|_| rew.clone()))
            .unwrap();
        assert_eq!(TlShopFrame::decode(&r3).unwrap().tag, 3);
        let r4 = encode_dropthetem_claim_flags_613_tag4(0, [1, 0, 0, 0]).unwrap();
        assert_eq!(TlShopFrame::decode(&r4).unwrap().inner.len(), 17);
        let r5 = encode_dropthetem_spin_result_613_tag5(&DttSpinResult613 {
            player_idx: 0,
            err_code: 0,
            win_slot_idx: 3,
            new_cd_count: 4,
            unlocked_slot_on_win: false,
            item_uid: 9001,
            is_s_item: 0,
            sys_item_id: 50_001,
            count: 10,
            period_days: 0,
            name: b"Needle".to_vec(),
            has_lock_update: false,
            new_lock_extra_cd: 0,
            board_kind: 0,
            unlocked_slot_idx: 0,
        })
        .unwrap();
        assert_eq!(TlShopFrame::decode(&r5).unwrap().tag, 5);
        let r6 = encode_dropthetem_refresh_result_613_tag6(0, 0, 3).unwrap();
        assert_eq!(TlShopFrame::decode(&r6).unwrap().inner.len(), 6);
        let r7 = encode_dropthetem_point_reward_result_613_tag7(
            0, 0, 0, 9002, 50_001, 15, 0, b"Needle", b"10P",
        )
        .unwrap();
        assert_eq!(TlShopFrame::decode(&r7).unwrap().tag, 7);
        let r9 = encode_dropthetem_lock_result_613_tag9(0, true, 0, 2, 1, 1).unwrap();
        assert_eq!(TlShopFrame::decode(&r9).unwrap().inner.len(), 9);
        let r12 = encode_dropthetem_season_shop_613_tag12(
            0,
            50,
            &[DttSeasonShopItemWire {
                shop_uid: 101,
                sys_item_id: 150_443,
                count: 5,
                period_days: 0,
                name: b"Hammer".to_vec(),
                desc: b"Season".to_vec(),
                price_season_point: 20,
                stock_limit: 1,
                is_special: 0,
                extra_desc: Vec::new(),
                is_owned: 0,
                category: 0,
                sort_order: 1,
            }],
        )
        .unwrap();
        assert_eq!(TlShopFrame::decode(&r12).unwrap().tag, 12);
        let r13 = encode_dropthetem_season_shop_buy_613_tag13(
            0, 0, 30, 9003, 150_443, 5, 0, b"Hammer", b"Season",
        )
        .unwrap();
        assert_eq!(TlShopFrame::decode(&r13).unwrap().tag, 13);
    }

    #[test]
    fn f6_06_bigluckbox_and_selection_box_wire_roundtrip() {
        let open575 = BigLuckBoxOpenDlgRequest575 { player_idx: 0 }
            .encode()
            .unwrap();
        assert_eq!(
            BigLuckBoxOpenDlgRequest575::decode(&open575).unwrap(),
            BigLuckBoxOpenDlgRequest575 { player_idx: 0 }
        );
        let open295 = encode_open_bigluckbox_295(0, 150_732).unwrap();
        let mut r295 = Reader::new(&open295).unwrap();
        assert_eq!(r295.u8().unwrap(), 0);
        assert_eq!(r295.u32().unwrap(), 150_732);
        r295.finish().unwrap();

        let list682 = encode_bigluckbox_list_682(&[150_732, 152_052, 152_053]).unwrap();
        let mut r682 = Reader::new(&list682).unwrap();
        assert_eq!(r682.u8().unwrap(), 3);
        assert_eq!(r682.u32().unwrap(), 150_732);
        assert_eq!(r682.u32().unwrap(), 152_052);
        assert_eq!(r682.u32().unwrap(), 152_053);
        r682.finish().unwrap();

        let sel774 = SelectionBoxOpenRequest774 {
            player_idx: 0,
            box_sys_item_id: 700_100,
        }
        .encode()
        .unwrap();
        assert_eq!(
            SelectionBoxOpenRequest774::decode(&sel774).unwrap(),
            SelectionBoxOpenRequest774 {
                player_idx: 0,
                box_sys_item_id: 700_100,
            }
        );

        let sel744 = encode_selection_box_open_744(
            0,
            700_100,
            &[SelectionBoxOption744 {
                sys_item_id: 150_443,
                qty: 5,
                period_days: 0,
                desc: b"Hammer x5".to_vec(),
                expire_year: 2027,
                expire_month: 12,
                expire_day: 31,
            }],
        )
        .unwrap();
        let mut r744 = Reader::new(&sel744).unwrap();
        assert_eq!(r744.u8().unwrap(), 0);
        assert_eq!(r744.u32().unwrap(), 700_100);
        assert_eq!(r744.u32().unwrap(), 1);
        let stream = r744.blob().unwrap();
        r744.finish().unwrap();
        assert_eq!(stream[0], 0x18);

        let sel773 = SelectionBoxChooseRequest773 {
            player_idx: 0,
            box_sys_item_id: 700_100,
            selected_idx: 2,
        }
        .encode()
        .unwrap();
        assert_eq!(
            SelectionBoxChooseRequest773::decode(&sel773).unwrap(),
            SelectionBoxChooseRequest773 {
                player_idx: 0,
                box_sys_item_id: 700_100,
                selected_idx: 2,
            }
        );

        let ok745 = encode_selection_box_result_745_ok(150_443).unwrap();
        let mut rok = Reader::new(&ok745).unwrap();
        assert_eq!(rok.u8().unwrap(), 1);
        assert_eq!(rok.u32().unwrap(), 150_443);
        rok.finish().unwrap();

        let err745 = encode_selection_box_result_745_err(5).unwrap();
        let mut rerr = Reader::new(&err745).unwrap();
        assert_eq!(rerr.u8().unwrap(), 0);
        assert_eq!(rerr.u8().unwrap(), 5);
        rerr.finish().unwrap();
    }

    #[test]
    fn f6_07_marble_coin_wire_roundtrip() {
        let o586 = MarbleCoinOpenRequest586 { player_idx: 0 }.encode().unwrap();
        assert_eq!(
            MarbleCoinOpenRequest586::decode(&o586).unwrap(),
            MarbleCoinOpenRequest586 { player_idx: 0 }
        );
        let r328 = encode_marble_coin_open_328(0, 150_565, 0).unwrap();
        let mut rr = Reader::new(&r328).unwrap();
        assert_eq!(rr.u8().unwrap(), 0);
        assert_eq!(rr.u32().unwrap(), 150_565);
        assert_eq!(rr.u8().unwrap(), 0);
        rr.finish().unwrap();

        let l587 = MarbleCoinListRequest587 { player_idx: 0 }.encode().unwrap();
        assert_eq!(
            MarbleCoinListRequest587::decode(&l587).unwrap(),
            MarbleCoinListRequest587 { player_idx: 0 }
        );
        let r329 = encode_marble_coin_list_329(true, &[(150_565, 5), (150_583, 2)]).unwrap();
        let mut rl = Reader::new(&r329).unwrap();
        assert_eq!(rl.u8().unwrap(), 1);
        assert_eq!(rl.u32().unwrap(), 2);
        assert_eq!(rl.u32().unwrap(), 150_565);
        assert_eq!(rl.u32().unwrap(), 5);
        assert_eq!(rl.u32().unwrap(), 150_583);
        assert_eq!(rl.u32().unwrap(), 2);
        rl.finish().unwrap();

        let c588 = MarbleCoinCrackRequest588 {
            player_idx: 0,
            jar_slot_idx: 4,
            use_count: 1,
            is_bonus: 0,
            is_blood: 0,
            coin_sys_item_id: 150_565,
        }
        .encode()
        .unwrap();
        assert_eq!(
            MarbleCoinCrackRequest588::decode(&c588).unwrap(),
            MarbleCoinCrackRequest588 {
                player_idx: 0,
                jar_slot_idx: 4,
                use_count: 1,
                is_bonus: 0,
                is_blood: 0,
                coin_sys_item_id: 150_565,
            }
        );

        let r330 = encode_marble_coin_preview_330(&[MarbleCoinPreviewSlot330 {
            slot_idx: 0,
            group_id: 0,
            reward_sys_item_id: 50_001,
            qty: 10,
            period_days: 0,
            extra: 0,
        }])
        .unwrap();
        let mut rp = Reader::new(&r330).unwrap();
        assert_eq!(rp.u32().unwrap(), 1);
        assert_eq!(rp.u32().unwrap(), 0);
        assert_eq!(rp.u32().unwrap(), 0);
        assert_eq!(rp.u32().unwrap(), 50_001);
        assert_eq!(rp.u32().unwrap(), 10);
        assert_eq!(rp.u32().unwrap(), 0);
        assert_eq!(rp.u32().unwrap(), 0);
        rp.finish().unwrap();

        let r331 = encode_marble_coin_state_331(true, 0, 150_565, false, false, 10).unwrap();
        let mut rs = Reader::new(&r331).unwrap();
        assert_eq!(rs.u8().unwrap(), 1);
        assert_eq!(rs.u8().unwrap(), 0);
        assert_eq!(rs.u32().unwrap(), 150_565);
        assert_eq!(rs.u8().unwrap(), 0);
        assert_eq!(rs.u8().unwrap(), 0);
        assert_eq!(rs.u32().unwrap(), 10);
        rs.finish().unwrap();

        let r332 = encode_marble_coin_blood_332(0).unwrap();
        let mut rb = Reader::new(&r332).unwrap();
        assert_eq!(rb.u8().unwrap(), 0);
        rb.finish().unwrap();
    }

    #[test]
    fn f6_08_timestop_wire_roundtrip() {
        let req = TimeStopRequest722 {
            player_idx: 0,
            timestop_sys_item_id: 77_173,
            target_sys_item_id: 20_001,
        };
        let bytes = req.encode().unwrap();
        assert_eq!(TimeStopRequest722::decode(&bytes).unwrap(), req);

        let ok317 =
            encode_timestop_result_317_ok(0, 77_173, 20_001, 2100, 1, 1, 2_400_000).unwrap();
        let mut rok = Reader::new(&ok317).unwrap();
        assert_eq!(rok.u8().unwrap(), 1);
        assert_eq!(rok.u8().unwrap(), 0);
        assert_eq!(rok.u32().unwrap(), 77_173);
        assert_eq!(rok.u32().unwrap(), 20_001);
        assert_eq!(rok.u16().unwrap(), 2100);
        assert_eq!(rok.u16().unwrap(), 1);
        assert_eq!(rok.u16().unwrap(), 0);
        assert_eq!(rok.u16().unwrap(), 1);
        assert_eq!(rok.u16().unwrap(), 0);
        assert_eq!(rok.u16().unwrap(), 0);
        assert_eq!(rok.u16().unwrap(), 0);
        assert_eq!(rok.u16().unwrap(), 0);
        assert_eq!(rok.u32().unwrap(), 2_400_000);
        rok.finish().unwrap();

        let err317 = encode_timestop_result_317_err(0, 77_173, 20_001).unwrap();
        let mut rerr = Reader::new(&err317).unwrap();
        assert_eq!(rerr.u8().unwrap(), 0);
        assert_eq!(rerr.u8().unwrap(), 0);
        assert_eq!(rerr.u32().unwrap(), 77_173);
        assert_eq!(rerr.u32().unwrap(), 20_001);
        rerr.finish().unwrap();
    }

    #[test]
    fn f6_10_exchange_and_magic_book_wire_roundtrip() {
        let reg = MagicBookRegisterRequest609 {
            player_idx: 0,
            book_uid: 42,
            price_cash: 500,
        };
        assert_eq!(
            MagicBookRegisterRequest609::decode(&reg.encode().unwrap()).unwrap(),
            reg
        );

        let buy = MagicBookBuyRequest610 {
            mat1_item_id: 151_911,
            mat2_item_id: 151_912,
            result_item_id: 150_443,
            listing_uid: 7,
        };
        assert_eq!(
            MagicBookBuyRequest610::decode(&buy.encode().unwrap()).unwrap(),
            buy
        );

        let book = MagicBookItemWire {
            key: MagicBookKeyWire {
                mat1_item_id: 151_911,
                mat2_item_id: 151_912,
                result_item_id: 150_443,
                extra: 0,
            },
            uid: 42,
            tradable: 1,
            qty_or_level: 1,
            filetime: [0; 8],
        };
        assert!(
            !encode_magic_book_bag_410(0, std::slice::from_ref(&book))
                .unwrap()
                .is_empty()
        );
        assert!(
            !encode_magic_book_prices_411(&[100, 200, 500, 1000, 2000])
                .unwrap()
                .is_empty()
        );
        assert!(
            !encode_magic_book_categories_412(&[(150_443, 1)])
                .unwrap()
                .is_empty()
        );
        assert!(
            !encode_magic_book_allowed_items_413(&[150_443, 150_457])
                .unwrap()
                .is_empty()
        );
        assert!(!encode_magic_book_enter_449(1, b"").unwrap().is_empty());
        assert!(
            !encode_magic_book_register_ack_452(0, 1, 1, 42)
                .unwrap()
                .is_empty()
        );
        assert!(
            !encode_magic_book_buy_result_453(1, 0, Some(&book))
                .unwrap()
                .is_empty()
        );
        assert!(
            !encode_magic_book_buy_result_453(1, 3, None)
                .unwrap()
                .is_empty()
        );

        let offer = ExchangeOfferWire {
            lucci: 12_000,
            items: vec![ExchangeOfferItemWire {
                sys_item_id: 150_443,
                expire_systemtime: [1; 16],
                qty: 2,
            }],
        };
        let lock = ExchangeAction111::LockOffer(offer.clone());
        assert_eq!(
            ExchangeAction111::decode(&lock.encode().unwrap()).unwrap(),
            lock
        );
        assert_eq!(
            ExchangeAction111::decode(&ExchangeAction111::Unlock.encode().unwrap()).unwrap(),
            ExchangeAction111::Unlock
        );
        assert_eq!(
            ExchangeAction111::decode(&ExchangeAction111::Execute.encode().unwrap()).unwrap(),
            ExchangeAction111::Execute
        );
        assert!(
            !encode_exchange_state_143(2, &ExchangeEvent144::Joined)
                .unwrap()
                .is_empty()
        );
        assert!(
            !encode_exchange_event_144(&ExchangeEvent144::TradeComplete(
                offer.clone(),
                ExchangeOfferWire::default()
            ))
            .unwrap()
            .is_empty()
        );
        assert!(!encode_exchange_offer_145(0, &offer).unwrap().is_empty());
        assert!(!encode_exchange_ssn_147(1).unwrap().is_empty());

        // Exchange C->S 81 rewrite round-trip into standard create81 (`room_type = 0` = Exchange Stage 16)!
        let mut ex81 = Writer::default();
        ex81.u8(0).unwrap();
        ex81.string(b"TradeRoom").unwrap();
        ex81.u32(0).unwrap();
        ex81.u32(0).unwrap();
        ex81.string(b"").unwrap();
        ex81.u8(0).unwrap();
        let (rewritten, is_ex) = rewrite_exchange_create81(&ex81.0).unwrap().unwrap();
        assert!(is_ex);
        let parsed = crate::kr00967::create81(&rewritten).unwrap();
        assert_eq!(parsed.title, b"TradeRoom");
        assert_eq!(
            parsed.team_selector,
            crate::kr00967::RoomTeamSelector::Manner
        );
    }

    #[test]
    fn f6_11_lucky_card_camarble_and_bingo_wire_roundtrip() {
        let cards = [
            LuckyCardOfferWire {
                reward_type: 1,
                item_sys_id: 1,
                qty_or_amount: 1500,
                period_or_extra: 0,
            },
            LuckyCardOfferWire {
                reward_type: 2,
                item_sys_id: 50_001,
                qty_or_amount: 5,
                period_or_extra: 0,
            },
            LuckyCardOfferWire {
                reward_type: 2,
                item_sys_id: 150_443,
                qty_or_amount: 2,
                period_or_extra: 0,
            },
        ];
        let body584 = encode_lucky_card_offer_584(0, &cards).unwrap();
        let mut r584 = Reader::new(&body584).unwrap();
        assert_eq!(r584.u8().unwrap(), 0);
        assert_eq!(r584.u8().unwrap(), 3);
        assert_eq!(r584.u16().unwrap(), 1);
        assert_eq!(r584.u32().unwrap(), 1);
        assert_eq!(r584.u32().unwrap(), 1500);
        assert_eq!(r584.u32().unwrap(), 0);

        let pick216 = LuckyCardPickRequest216 {
            player_idx: 0,
            card_idx: 2,
        };
        assert_eq!(
            LuckyCardPickRequest216::decode(&pick216.encode().unwrap()).unwrap(),
            pick216
        );

        let cm733 = CaMarbleRequest733 {
            board_id: 0,
            action: 0,
            player_idx: 0,
        };
        assert_eq!(
            CaMarbleRequest733::decode(&cm733.encode().unwrap()).unwrap(),
            cm733
        );

        let bingo32 =
            encode_bingo_reward_popup_32(7, b"Bingo #7", b"Nhan 1,000 Vang!", [50_001, 150_443, 0])
                .unwrap();
        let mut r32 = Reader::new(&bingo32).unwrap();
        assert_eq!(r32.u8().unwrap(), 16);
        assert_eq!(r32.u32().unwrap(), 7);
        assert_eq!(r32.string().unwrap(), b"Bingo #7");
        assert_eq!(r32.string().unwrap(), b"Nhan 1,000 Vang!");
        assert_eq!(r32.u32().unwrap(), 50_001);
        assert_eq!(r32.u32().unwrap(), 150_443);
        assert_eq!(r32.u32().unwrap(), 0);
        r32.finish().unwrap();
    }
}
