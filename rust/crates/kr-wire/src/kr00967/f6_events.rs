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

mod quest;
pub use quest::*;
mod capass;
pub use capass::*;
mod tlshop_dropthetem;
pub use tlshop_dropthetem::*;
mod magic_market;
pub use magic_market::*;
mod magic_book;
pub use magic_book::*;
mod exchange;
pub use exchange::*;
mod minigames;
pub use minigames::*;
#[cfg(test)]
mod wave3a_f6_codec_tests;
