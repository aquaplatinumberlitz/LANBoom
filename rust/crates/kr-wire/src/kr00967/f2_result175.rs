#![deny(unsafe_code)]

//! Phase B2 codecs for KR00967 stage result (`S->C 175`) and return (`S->C
//! 180`).  The static reader confirms the branch fields and their guards, but
//! does not establish a mode-family mapping or a server scoring formula.  The
//! codec therefore keeps those values as typed wire codes and preserves an
//! opaque extension tail.

use super::{put, uint};
use crate::Width;
use std::io;

/// KR00967 server-to-client result opcode.
pub const RESULT175_OPCODE: u32 = 175;
/// KR00967 server-to-client return opcode.
pub const RETURN180_OPCODE: u32 = 180;

const RESULT175_FLAGS: u8 = 0x1f;
const PARTICIPANT_FLAGS: u8 = 0x03;

/// Stage category at result-context `+8`.  The values are client categories;
/// they do not identify a mode family on the wire.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultCategory(u8);

impl ResultCategory {
    pub const fn code(self) -> u8 {
        self.0
    }

    pub fn new(code: u8) -> io::Result<Self> {
        if code <= 6 {
            Ok(Self(code))
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported result175 category",
            ))
        }
    }
}

/// Result outcome code stored by the client result handler.  The static
/// branch observes codes 0, 2, 3, and 4; code 1 remains accepted as an
/// unlabelled client value rather than being assigned a server meaning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResultOutcome(u8);

impl ResultOutcome {
    pub const fn code(self) -> u8 {
        self.0
    }

    pub fn new(code: u8) -> io::Result<Self> {
        if code <= 4 {
            Ok(Self(code))
        } else {
            Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported result175 outcome",
            ))
        }
    }
}

/// Mode-specific score/banner projection.  `code` and `value` are preserved
/// independently because the static reader does not identify their UI label.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScoreBanner175 {
    pub code: u16,
    pub value: u32,
}

impl ScoreBanner175 {
    pub const fn new(code: u16, value: u32) -> Self {
        Self { code, value }
    }
}

/// One active participant projected by the 175 result handler.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultParticipant175 {
    pub slot: u8,
    pub identity: u32,
    pub score: u32,
    pub rank: u16,
    pub mvp: bool,
    pub mission_clear: bool,
    /// Raw +43, +45, +47, +49 progression bytes from the client row.
    pub progression: [u8; 4],
}

impl ResultParticipant175 {
    pub const fn new(
        slot: u8,
        identity: u32,
        score: u32,
        rank: u16,
        mvp: bool,
        mission_clear: bool,
        progression: [u8; 4],
    ) -> Self {
        Self {
            slot,
            identity,
            score,
            rank,
            mvp,
            mission_clear,
            progression,
        }
    }
}

/// Typed projection of the confirmed result-screen fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Result175 {
    pub category: ResultCategory,
    pub outcome: ResultOutcome,
    pub bonus: u32,
    /// Present only when the category score route supplies two team slots.
    pub team_scores: Option<[u32; 2]>,
    pub banner: Option<ScoreBanner175>,
    pub rank: Option<u16>,
    pub mvp_slot: Option<u8>,
    pub mission_clear: Option<bool>,
    pub participants: Vec<ResultParticipant175>,
    /// Bytes not assigned by the static reader; retained byte-for-byte.
    pub extension: Vec<u8>,
}

impl Result175 {
    pub const OPCODE: u32 = RESULT175_OPCODE;
    pub const MAX_PARTICIPANTS: usize = 32;
    pub const MAX_EXTENSION_BYTES: usize = u16::MAX as usize;

    pub fn new(
        category: u8,
        outcome: u8,
        bonus: u32,
        participants: Vec<ResultParticipant175>,
    ) -> io::Result<Self> {
        let result = Self {
            category: ResultCategory::new(category)?,
            outcome: ResultOutcome::new(outcome)?,
            bonus,
            participants,
            ..Self::default()
        };
        result.validate()?;
        Ok(result)
    }

    /// Validate category guards, slot uniqueness, bounded counts, and branch
    /// flags before a body is emitted.
    pub fn validate(&self) -> io::Result<()> {
        if self.participants.len() > Self::MAX_PARTICIPANTS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "too many result175 participants",
            ));
        }
        if self.extension.len() > Self::MAX_EXTENSION_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "oversized result175 extension",
            ));
        }

        let mut seen = 0u32;
        for participant in &self.participants {
            if participant.slot >= Self::MAX_PARTICIPANTS as u8 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "result175 participant slot out of range",
                ));
            }
            let bit = 1u32 << participant.slot;
            if seen & bit != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "duplicate result175 participant slot",
                ));
            }
            seen |= bit;
        }

        if self.category.code() != 4 && self.category.code() != 6 && self.team_scores.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "team scores require result175 category 4 or 6",
            ));
        }
        if let Some(slot) = self.mvp_slot
            && (slot >= Self::MAX_PARTICIPANTS as u8 || seen & (1u32 << slot) == 0)
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "result175 MVP slot is not an active participant",
            ));
        }
        Ok(())
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut out = put(u64::from(self.category.code()), Width::U8)?;
        out.extend(put(u64::from(self.outcome.code()), Width::U8)?);
        out.extend(put(u64::from(self.bonus), Width::U32)?);

        let mut flags = 0u8;
        if self.team_scores.is_some() {
            flags |= 1 << 0;
        }
        if self.banner.is_some() {
            flags |= 1 << 1;
        }
        if self.rank.is_some() {
            flags |= 1 << 2;
        }
        if self.mvp_slot.is_some() {
            flags |= 1 << 3;
        }
        if self.mission_clear.is_some() {
            flags |= 1 << 4;
        }
        out.extend(put(u64::from(flags), Width::U8)?);

        if let Some([left, right]) = self.team_scores {
            out.extend(put(u64::from(left), Width::U32)?);
            out.extend(put(u64::from(right), Width::U32)?);
        }
        if let Some(banner) = self.banner {
            out.extend(put(u64::from(banner.code), Width::U16)?);
            out.extend(put(u64::from(banner.value), Width::U32)?);
        }
        if let Some(rank) = self.rank {
            out.extend(put(u64::from(rank), Width::U16)?);
        }
        if let Some(slot) = self.mvp_slot {
            out.extend(put(u64::from(slot), Width::U8)?);
        }
        if let Some(mission_clear) = self.mission_clear {
            out.extend(put(u64::from(mission_clear as u8), Width::U8)?);
        }

        out.extend(put(self.participants.len() as u64, Width::U8)?);
        for participant in &self.participants {
            out.extend(put(u64::from(participant.slot), Width::U8)?);
            out.extend(put(u64::from(participant.identity), Width::U32)?);
            out.extend(put(u64::from(participant.score), Width::U32)?);
            out.extend(put(u64::from(participant.rank), Width::U16)?);
            let participant_flags =
                u8::from(participant.mvp) | (u8::from(participant.mission_clear) << 1);
            out.extend(put(u64::from(participant_flags), Width::U8)?);
            for progress in participant.progression {
                out.extend(put(u64::from(progress), Width::U8)?);
            }
        }

        out.extend(put(self.extension.len() as u64, Width::U16)?);
        out.extend_from_slice(&self.extension);
        Ok(out)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut reader = ResultReader(body);
        let category = ResultCategory::new(reader.u8()?)?;
        let outcome = ResultOutcome::new(reader.u8()?)?;
        let bonus = reader.u32()?;
        let flags = reader.u8()?;
        if flags & !RESULT175_FLAGS != 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "reserved result175 flags",
            ));
        }

        let team_scores = if flags & (1 << 0) != 0 {
            Some([reader.u32()?, reader.u32()?])
        } else {
            None
        };
        let banner = if flags & (1 << 1) != 0 {
            Some(ScoreBanner175::new(reader.u16()?, reader.u32()?))
        } else {
            None
        };
        let rank = if flags & (1 << 2) != 0 {
            Some(reader.u16()?)
        } else {
            None
        };
        let mvp_slot = if flags & (1 << 3) != 0 {
            Some(reader.u8()?)
        } else {
            None
        };
        let mission_clear = if flags & (1 << 4) != 0 {
            Some(reader.bool()?)
        } else {
            None
        };

        let participant_count = usize::from(reader.u8()?);
        if participant_count > Self::MAX_PARTICIPANTS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "too many result175 participants",
            ));
        }
        let mut participants = Vec::with_capacity(participant_count);
        for _ in 0..participant_count {
            let slot = reader.u8()?;
            let identity = reader.u32()?;
            let score = reader.u32()?;
            let rank = reader.u16()?;
            let participant_flags = reader.u8()?;
            if participant_flags & !PARTICIPANT_FLAGS != 0 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "reserved result175 participant flags",
                ));
            }
            let mut progression = [0u8; 4];
            for value in &mut progression {
                *value = reader.u8()?;
            }
            participants.push(ResultParticipant175::new(
                slot,
                identity,
                score,
                rank,
                participant_flags & 1 != 0,
                participant_flags & 2 != 0,
                progression,
            ));
        }

        let extension_len = usize::from(reader.u16()?);
        let extension = reader.take(extension_len)?.to_vec();
        if !reader.0.is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "trailing result175 bytes",
            ));
        }

        let result = Self {
            category,
            outcome,
            bonus,
            team_scores,
            banner,
            rank,
            mvp_slot,
            mission_clear,
            participants,
            extension,
        };
        result.validate()?;
        Ok(result)
    }
}

/// The ordinary 180 return wrapper.  A mode is read only when the flag at
/// `+2` is non-zero; without it the client consumes the three-byte control
/// form (`policy`, zero flag, zero reserved byte).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Return180Normal {
    pub policy: u8,
    pub mode: Option<u32>,
}

impl Return180Normal {
    pub const OPCODE: u32 = RETURN180_OPCODE;

    pub const fn new(policy: u8, mode: Option<u32>) -> Self {
        Self { policy, mode }
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = put(u64::from(self.policy), Width::U8)?;
        match self.mode {
            Some(mode) => {
                out.extend(put(1, Width::U8)?);
                out.extend(put(u64::from(mode), Width::U32)?);
            }
            None => {
                out.extend(put(0, Width::U8)?);
                out.extend(put(0, Width::U8)?);
            }
        }
        Ok(out)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        match body.len() {
            3 => {
                let policy = uint(&body[..1], Width::U8)? as u8;
                let has_mode = uint(&body[1..2], Width::U8)? as u8;
                let reserved = uint(&body[2..3], Width::U8)? as u8;
                if has_mode != 0 || reserved != 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid return180 no-mode control",
                    ));
                }
                Ok(Self::new(policy, None))
            }
            6 => {
                let policy = uint(&body[..1], Width::U8)? as u8;
                let has_mode = uint(&body[1..2], Width::U8)? as u8;
                if has_mode == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "return180 mode body has a clear mode flag",
                    ));
                }
                let mode = uint(&body[2..6], Width::U32)? as u32;
                Ok(Self::new(policy, Some(mode)))
            }
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported return180 normal length",
            )),
        }
    }
}

/// Dispatcher-visible 180 branch.  The special `E72490` path consumes no
/// reader fields; the normal `E64950` path uses [`Return180Normal`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Return180 {
    Special,
    Normal(Return180Normal),
}

impl Return180 {
    pub const OPCODE: u32 = RETURN180_OPCODE;

    pub const fn special() -> Self {
        Self::Special
    }

    pub const fn normal(policy: u8, mode: Option<u32>) -> Self {
        Self::Normal(Return180Normal::new(policy, mode))
    }

    /// Empty body selects the special branch; non-empty bodies must satisfy
    /// the ordinary branch grammar.
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.is_empty() {
            Ok(Self::Special)
        } else {
            Ok(Self::Normal(Return180Normal::decode(body)?))
        }
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        match self {
            Self::Special => Ok(Vec::new()),
            Self::Normal(normal) => normal.encode(),
        }
    }
}

/// Backward-compatible descriptive alias for callers that name the dispatch
/// result as a branch rather than an opcode packet.
pub type Return180Branch = Return180;

struct ResultReader<'a>(&'a [u8]);

impl<'a> ResultReader<'a> {
    fn take(&mut self, len: usize) -> io::Result<&'a [u8]> {
        let (head, tail) = self
            .0
            .split_at_checked(len)
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        self.0 = tail;
        Ok(head)
    }

    fn width(&mut self, width: Width) -> io::Result<u64> {
        let len = match width {
            Width::U8 => 1,
            Width::U16 => 2,
            Width::U32 => 4,
            Width::U64 => 8,
        };
        uint(self.take(len)?, width)
    }

    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.width(Width::U8)? as u8)
    }

    fn u16(&mut self) -> io::Result<u16> {
        Ok(self.width(Width::U16)? as u16)
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(self.width(Width::U32)? as u32)
    }

    fn bool(&mut self) -> io::Result<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "non-boolean result175 flag",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn result175_round_trip_preserves_projection_and_extension() {
        let mut result = Result175::new(
            4,
            2,
            55,
            vec![ResultParticipant175::new(
                1,
                0x1020_3040,
                900,
                1,
                true,
                true,
                [43, 45, 47, 49],
            )],
        )
        .expect("valid result");
        result.team_scores = Some([10, 8]);
        result.banner = Some(ScoreBanner175::new(7, 1234));
        result.rank = Some(1);
        result.mvp_slot = Some(1);
        result.mission_clear = Some(true);
        result.extension = vec![0xde, 0xad, 0xbe, 0xef];
        let body = result.encode().expect("encode");
        assert_eq!(Result175::decode(&body).expect("decode"), result);
    }

    #[test]
    fn result175_rejects_wrong_category_team_scores_and_duplicate_slots() {
        let mut result = Result175::new(1, 0, 0, Vec::new()).expect("valid result");
        result.team_scores = Some([1, 2]);
        assert!(result.encode().is_err());
        result.team_scores = None;
        result.participants = vec![
            ResultParticipant175::default(),
            ResultParticipant175::default(),
        ];
        assert!(result.validate().is_err());
    }

    #[test]
    fn return180_round_trips_special_no_mode_and_mode_branches() {
        let cases = [
            Return180::special(),
            Return180::normal(0, None),
            Return180::normal(2, Some(19)),
        ];
        for case in cases {
            assert_eq!(
                Return180::decode(&case.encode().expect("encode")).expect("decode"),
                case
            );
        }
    }

    #[test]
    fn return180_rejects_ambiguous_control_lengths_and_flags() {
        assert!(Return180::decode(&[0; 2]).is_err());
        let no_mode = Return180::normal(0, None).encode().expect("encode");
        let mut bad_no_mode = no_mode.clone();
        bad_no_mode[1] = put(1, Width::U8).expect("put")[0];
        assert!(Return180::decode(&bad_no_mode).is_err());
        let mode = Return180::normal(0, Some(19)).encode().expect("encode");
        let mut bad_mode = mode;
        bad_mode[1] = put(0, Width::U8).expect("put")[0];
        assert!(Return180::decode(&bad_mode).is_err());
    }
}
