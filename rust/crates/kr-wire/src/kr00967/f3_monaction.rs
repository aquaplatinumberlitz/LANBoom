//! Phase B3 PvE body codecs for KR 00967, pending a two-client capture.
//!
//! Sources: the P291, P302, and P309 protocol notes and matching JSON in
//! `docs/evidence/content/f3-pve-{boss-hp-damage-transition,monaction-204-authority,
//! monster-table-and-stage-progression}-re.json`. P302 and P309 report an IDB
//! hash mismatch; P309 verified the embedded executable hash against the pin.
//! These layouts describe the observed client paths, without establishing
//! server policy for ownership, HP, damage, phase, clear, or rewards.
//!
//! The receive table at `0xE5DE9C` in `0xE5D3A0` uses `opcode - 20` for
//! indices 0..=254. S→C 132 and 180 use indices 112 and 160, respectively.
//! Their C→S writers use the same opcode numbers with different bodies. The
//! object readers for 203/204/205 are separate from this table (indices
//! 183/184/185 have no specific handler in the recorded table; 184 is an
//! explicit fallback). Opcode 306 bypasses the table (306 - 20 = 286).

#![deny(unsafe_code)]

use super::f3_pve::{F3WireError, F3WireStatus};
pub use super::f3_pve::{
    MonAction187, MonAction188, MonActionDelegationCandidate, MonActionStep132Candidate,
    MonActionStep132Payload, MonActionStep180Candidate, MonActionStep180Payload,
    MonDamageReport130, MonStateReport129, MonsterAttackReqCandidate, RemoveSyncObject205,
};
use crate::{CodecError, FRAME_OVERHEAD, MAX_FRAME_LEN, Width, read_uint, write_uint};

pub const STATUS: F3WireStatus = F3WireStatus::StaticCandidatePendingCapture;

const MAX_BODY_LEN: usize = MAX_FRAME_LEN - FRAME_OVERHEAD;

/// The `opcode - 20` index used by the measured `CGameStage::OnPacket` path.
/// The byte table itself covers indices 0..=254; 306 computes 286 and then
/// takes its direct handler instead of indexing that table.
pub const fn opcode_index(opcode: u32) -> Option<u32> {
    if opcode >= 20 {
        Some(opcode - 20)
    } else {
        None
    }
}

pub const OPCODE_INDEX_132: u32 = 112;
pub const OPCODE_INDEX_180: u32 = 160;
pub const OPCODE_INDEX_203: u32 = 183;
pub const OPCODE_INDEX_204: u32 = 184;
pub const OPCODE_INDEX_205: u32 = 185;
pub const OPCODE_INDEX_306: u32 = 286;

/// Static reader/writer anchors; all remain `StaticCandidatePendingCapture`.
pub const MON_ACTION_132_WRITER_VAS: [u32; 3] = [0xF50DD0, 0xF53320, 0xF55560];
pub const MON_ACTION_180_WRITER_VAS: [u32; 3] = [0x629940, 0x6292A0, 0x627DE0];
pub const MON_ACTION_180_READER_VA: u32 = 0xE72490;
pub const MONSTER_ATTACK_REQ_READER_VAS: [u32; 2] = [0x6C1BC0, 0xF3B740];

impl MonsterAttackReqCandidate {
    /// The client guard is measured at both reader VAs above. This constructor
    /// only checks the candidate state range enforced by the retained codec.
    pub const OPCODE: u32 = 180;

    pub fn new(host: bool, attack_seq: u32, state: u8) -> Result<Self, F3WireError> {
        let candidate = Self {
            host,
            attack_seq,
            state,
        };
        candidate.encode()?;
        Ok(candidate)
    }
}

/// S→C 203, read at `0x115CBF0` and registered via `0x115CCB0`.
/// Stage matching and object registration are outside the body codec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpawnMonsterCandidate {
    pub stage: u8,
    pub object_id: u16,
    pub owner_slot: u8,
    pub class_selector: i16,
    /// Passed to object initialization by the client. Preserve all 28 bytes.
    pub raw: [u8; 28],
}

impl SpawnMonsterCandidate {
    pub const OPCODE: u32 = 203;
    pub const READER_VA: u32 = 0x115CBF0;

    pub const fn new(
        stage: u8,
        object_id: u16,
        owner_slot: u8,
        class_selector: i16,
        raw: [u8; 28],
    ) -> Self {
        Self {
            stage,
            object_id,
            owner_slot,
            class_selector,
            raw,
        }
    }

    /// In the `CGONpcBasicMon` path, `0x115E090` reads the little-endian
    /// dword at raw+20. `0x73C650` matches it against definition offset +0x3C.
    /// Apply this projection only after identifying that object class.
    pub fn basic_mon_definition_key(&self) -> u32 {
        let [.., a, b, c, d, _, _, _, _] = self.raw;
        u32::from_le_bytes([a, b, c, d])
    }

    /// In the same path, the first two i16 values override the position
    /// only when both differ from -1. Other object types may use the bytes
    /// differently.
    pub fn basic_mon_position_override(&self) -> Option<(i16, i16)> {
        let [a, b, c, d, ..] = self.raw;
        let (first, second) = (i16::from_le_bytes([a, b]), i16::from_le_bytes([c, d]));
        (first != -1 && second != -1).then_some((first, second))
    }

    pub fn decode(body: &[u8]) -> Result<Self, F3WireError> {
        let mut reader = BodyReader::new(body)?;
        let spawn = Self::read(&mut reader)?;
        reader.finish()?;
        Ok(spawn)
    }

    pub fn encode(&self) -> Result<Vec<u8>, F3WireError> {
        let mut body = Vec::with_capacity(34);
        self.append(&mut body)?;
        Ok(body)
    }

    fn read(reader: &mut BodyReader<'_>) -> Result<Self, F3WireError> {
        Ok(Self::new(
            reader.byte()?,
            reader.word()?,
            reader.byte()?,
            reader.word()? as i16,
            *reader.take::<28>()?,
        ))
    }

    fn append(&self, body: &mut Vec<u8>) -> Result<(), F3WireError> {
        append_uint(body, self.stage, Width::U8)?;
        append_uint(body, self.object_id, Width::U16)?;
        append_uint(body, self.owner_slot, Width::U8)?;
        append_uint(body, self.class_selector as u16, Width::U16)?;
        body.extend_from_slice(&self.raw);
        Ok(())
    }
}

/// S→C 204 goes through `0x115CB10` to `0x115D2E0`. The existing
/// [MonActionDelegationCandidate] handles the `u16 object_id, u8 slot` body
/// with its local validation bounds. The slot is matched against the local
/// roster, and no C→S writer is established.
pub const MON_ACTION_DELEGATION_READER_VA: u32 = 0x115D2E0;
pub const MON_ACTION_204_READER_VA: u32 = MON_ACTION_DELEGATION_READER_VA;

/// S→C 205, from `0x115CB10` to `0x115D130`. The two opaque dwords are
/// passed to the object's vtable +148; removal and death semantics are pending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonsterAction205Candidate {
    pub object_id: u16,
    pub arg0: u32,
    pub arg1: u32,
}

impl MonsterAction205Candidate {
    pub const OPCODE: u32 = 205;
    pub const READER_VA: u32 = 0x115D130;

    pub const fn new(object_id: u16, arg0: u32, arg1: u32) -> Self {
        Self {
            object_id,
            arg0,
            arg1,
        }
    }

    pub fn decode(body: &[u8]) -> Result<Self, F3WireError> {
        let mut reader = BodyReader::new(body)?;
        let action = Self::new(reader.word()?, reader.dword()?, reader.dword()?);
        reader.finish()?;
        Ok(action)
    }

    pub fn encode(&self) -> Result<Vec<u8>, F3WireError> {
        let mut body = Vec::with_capacity(10);
        append_uint(&mut body, self.object_id, Width::U16)?;
        append_uint(&mut body, self.arg0, Width::U32)?;
        append_uint(&mut body, self.arg1, Width::U32)?;
        Ok(body)
    }
}

/// Bodies read by the two documented subcommands of S→C 306.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreateBoxMonPayload {
    /// Subcommand 9 calls `0xB9E710` after reading these values.
    Sub9 { bytes: [u8; 5], value: u32 },
    /// Subcommand 12 calls `0xE704E0` for the box, then reads a 203 body.
    Sub12 {
        row: i16,
        col: i16,
        spawn: SpawnMonsterCandidate,
    },
}

impl CreateBoxMonPayload {
    pub const fn subcommand(&self) -> u8 {
        match self {
            Self::Sub9 { .. } => 9,
            Self::Sub12 { .. } => 12,
        }
    }
}

/// S→C 306 (`CreateBoxMon`), directly dispatched to `0xE684E0`. The
/// reader does not establish a boss HP, phase change, or damage sync payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreateBoxMonCandidate {
    pub a: u16,
    pub b: u16,
    pub payload: CreateBoxMonPayload,
}

impl CreateBoxMonCandidate {
    pub const OPCODE: u32 = 306;
    pub const READER_VA: u32 = 0xE684E0;

    pub const fn new(a: u16, b: u16, payload: CreateBoxMonPayload) -> Self {
        Self { a, b, payload }
    }

    /// Only handles subcommands 9 and 12. The client ignores other values.
    pub fn decode(body: &[u8]) -> Result<Self, F3WireError> {
        let mut reader = BodyReader::new(body)?;
        let sub = reader.byte()?;
        let a = reader.word()?;
        let b = reader.word()?;
        let payload = match sub {
            9 => {
                let mut bytes = [0; 5];
                for byte in &mut bytes {
                    *byte = reader.byte()?;
                }
                CreateBoxMonPayload::Sub9 {
                    bytes,
                    value: reader.dword()?,
                }
            }
            12 => CreateBoxMonPayload::Sub12 {
                row: reader.word()? as i16,
                col: reader.word()? as i16,
                spawn: SpawnMonsterCandidate::read(&mut reader)?,
            },
            _ => return Err(unsupported_kind(Self::OPCODE, sub.into())),
        };
        reader.finish()?;
        Ok(Self::new(a, b, payload))
    }

    pub fn encode(&self) -> Result<Vec<u8>, F3WireError> {
        let mut body = write_uint(self.payload.subcommand().into(), Width::U8)?;
        append_uint(&mut body, self.a, Width::U16)?;
        append_uint(&mut body, self.b, Width::U16)?;
        match self.payload {
            CreateBoxMonPayload::Sub9 { bytes, value } => {
                for byte in bytes {
                    append_uint(&mut body, byte, Width::U8)?;
                }
                append_uint(&mut body, value, Width::U32)?;
            }
            CreateBoxMonPayload::Sub12 { row, col, spawn } => {
                append_uint(&mut body, row as u16, Width::U16)?;
                append_uint(&mut body, col as u16, Width::U16)?;
                spawn.append(&mut body)?;
            }
        }
        Ok(body)
    }
}

/// Additional C→S 132 tails documented by P291 and P302.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonAction132Extension {
    /// Writer `0xF55560` gets two values from `0xF56900`.
    Kind27(u16, u16),
    /// Writer `0xF53640` gets one byte from the script object.
    Kind32(u8),
    /// Writer `0xF539E0` suppresses the all-ones sentinel.
    Kind35(u32),
    /// Writer `0xF572E0` writes a blob. Preserve its wire bytes after the
    /// kind without interpreting its internal framing or length.
    Kind37(Vec<u8>),
}

impl MonAction132Extension {
    pub const fn action_kind(&self) -> u16 {
        match self {
            Self::Kind27(..) => 27,
            Self::Kind32(_) => 32,
            Self::Kind35(_) => 35,
            Self::Kind37(_) => 37,
        }
    }
}

/// C→S 132, with the prefix from `0xF50DD0`/`0xF53320`. The S→C
/// handler `0xE610C0` uses a different body; it does not assign the host or
/// read the boss HP getter directly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MonAction132Candidate {
    Step(MonActionStep132Candidate),
    Extended {
        session_or_owner: u32,
        object_id: u16,
        payload: MonAction132Extension,
    },
}

impl MonAction132Candidate {
    pub const OPCODE: u32 = MonActionStep132Candidate::OPCODE;
    pub const S2C_HANDLER_VA: u32 = 0xE610C0;

    pub const fn new_extended(
        session_or_owner: u32,
        object_id: u16,
        payload: MonAction132Extension,
    ) -> Self {
        Self::Extended {
            session_or_owner,
            object_id,
            payload,
        }
    }

    pub fn decode(body: &[u8]) -> Result<Self, F3WireError> {
        if body.len() > MAX_BODY_LEN {
            return Err(CodecError::FrameTooLarge.into());
        }
        let mut reader = BodyReader::new(body)?;
        let session_or_owner = reader.dword()?;
        let object_id = reader.word()?;
        let payload = match reader.word()? {
            27 => MonAction132Extension::Kind27(reader.word()?, reader.word()?),
            32 => MonAction132Extension::Kind32(reader.byte()?),
            35 => MonAction132Extension::Kind35(validate_kind35(reader.dword()?)?),
            37 => {
                let bytes = reader.0.to_vec();
                reader.0 = &[];
                MonAction132Extension::Kind37(bytes)
            }
            _ => return MonActionStep132Candidate::decode(body).map(Self::Step),
        };
        reader.finish()?;
        Ok(Self::new_extended(session_or_owner, object_id, payload))
    }

    pub fn encode(&self) -> Result<Vec<u8>, F3WireError> {
        let (session_or_owner, object_id, payload) = match self {
            Self::Step(step) => return step.encode(),
            Self::Extended {
                session_or_owner,
                object_id,
                payload,
            } => (*session_or_owner, *object_id, payload),
        };
        let mut body = write_uint(session_or_owner.into(), Width::U32)?;
        append_uint(&mut body, object_id, Width::U16)?;
        append_uint(&mut body, payload.action_kind(), Width::U16)?;
        match payload {
            MonAction132Extension::Kind27(first, second) => {
                append_uint(&mut body, *first, Width::U16)?;
                append_uint(&mut body, *second, Width::U16)?;
            }
            MonAction132Extension::Kind32(value) => append_uint(&mut body, *value, Width::U8)?,
            MonAction132Extension::Kind35(value) => {
                append_uint(&mut body, validate_kind35(*value)?, Width::U32)?;
            }
            MonAction132Extension::Kind37(bytes) => {
                if bytes.len() > MAX_BODY_LEN - body.len() {
                    return Err(CodecError::FrameTooLarge.into());
                }
                body.extend_from_slice(bytes);
            }
        }
        Ok(body)
    }
}

/// Construct the existing C→S 180 body from writers `0x629940`, `0x6292A0`
/// and `0x627DE0`. It reports object actions; the client-only
/// `RollAttack::MonsterAttackReq` guards at `0x6C1BC0`/`0xF3B740` do not
/// establish a wire damage field for 180. S→C 180 takes the exit/advance
/// paths at `0xE72490` or `0xE64950`; its full body remains unconfirmed.
pub const fn mon_action_step_180(
    object_id: u16,
    payload: MonActionStep180Payload,
) -> MonActionStep180Candidate {
    MonActionStep180Candidate { object_id, payload }
}

fn unsupported_kind(opcode: u32, kind: u16) -> F3WireError {
    F3WireError::UnsupportedMonActionKind { opcode, kind }
}

fn validate_kind35(value: u32) -> Result<u32, F3WireError> {
    if value == u32::MAX {
        return Err(CodecError::FieldOutOfRange.into());
    }
    Ok(value)
}

fn append_uint(body: &mut Vec<u8>, value: impl Into<u64>, width: Width) -> Result<(), F3WireError> {
    body.extend(write_uint(value.into(), width)?);
    Ok(())
}

struct BodyReader<'a>(&'a [u8]);

impl<'a> BodyReader<'a> {
    fn new(body: &'a [u8]) -> Result<Self, F3WireError> {
        if body.len() > MAX_BODY_LEN {
            return Err(CodecError::FrameTooLarge.into());
        }
        Ok(Self(body))
    }

    fn take<const N: usize>(&mut self) -> Result<&'a [u8; N], F3WireError> {
        let (field, rest) = self
            .0
            .split_first_chunk::<N>()
            .ok_or(F3WireError::TruncatedEof)?;
        self.0 = rest;
        Ok(field)
    }

    fn byte(&mut self) -> Result<u8, F3WireError> {
        Ok(read_uint(self.take::<1>()?, Width::U8)? as u8)
    }

    fn word(&mut self) -> Result<u16, F3WireError> {
        Ok(read_uint(self.take::<2>()?, Width::U16)? as u16)
    }

    fn dword(&mut self) -> Result<u32, F3WireError> {
        Ok(read_uint(self.take::<4>()?, Width::U32)? as u32)
    }

    fn finish(self) -> Result<(), F3WireError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(F3WireError::TrailingBytes)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dispatch_indices_match_opcode_minus_20() {
        assert_eq!(opcode_index(132), Some(OPCODE_INDEX_132));
        assert_eq!(opcode_index(180), Some(OPCODE_INDEX_180));
        assert_eq!(opcode_index(203), Some(OPCODE_INDEX_203));
        assert_eq!(opcode_index(204), Some(OPCODE_INDEX_204));
        assert_eq!(opcode_index(205), Some(OPCODE_INDEX_205));
        assert_eq!(opcode_index(306), Some(OPCODE_INDEX_306));
    }

    #[test]
    fn spawn_monster_round_trips_and_projects_key() {
        let mut raw = [0u8; 28];
        raw[20..24].copy_from_slice(&0x0102_0304u32.to_le_bytes());
        let value = SpawnMonsterCandidate::new(3, 77, 2, -4, raw);
        let encoded = value.encode().unwrap();
        assert_eq!(SpawnMonsterCandidate::decode(&encoded).unwrap(), value);
        assert_eq!(value.basic_mon_definition_key(), 0x0102_0304);
        assert_eq!(value.basic_mon_position_override(), Some((0, 0)));
        assert!(SpawnMonsterCandidate::decode(&encoded[..33]).is_err());
        assert!(SpawnMonsterCandidate::decode(&[encoded.as_slice(), &[0]].concat()).is_err());
    }

    #[test]
    fn monster_205_round_trips_and_rejects_trailing_bytes() {
        let value = MonsterAction205Candidate::new(9, 0x1122_3344, 0x5566_7788);
        let encoded = value.encode().unwrap();
        assert_eq!(MonsterAction205Candidate::decode(&encoded).unwrap(), value);
        assert!(MonsterAction205Candidate::decode(&[encoded.as_slice(), &[0]].concat()).is_err());
    }

    #[test]
    fn create_box_mon_subcommands_round_trip_and_reject_unknown() {
        let sub9 = CreateBoxMonCandidate::new(
            1,
            2,
            CreateBoxMonPayload::Sub9 {
                bytes: [3, 4, 5, 6, 7],
                value: 8,
            },
        );
        let encoded = sub9.encode().unwrap();
        assert_eq!(CreateBoxMonCandidate::decode(&encoded).unwrap(), sub9);

        let spawn = SpawnMonsterCandidate::new(2, 10, 0, 1, [0; 28]);
        let sub12 = CreateBoxMonCandidate::new(
            3,
            4,
            CreateBoxMonPayload::Sub12 {
                row: -2,
                col: 7,
                spawn,
            },
        );
        let encoded = sub12.encode().unwrap();
        assert_eq!(CreateBoxMonCandidate::decode(&encoded).unwrap(), sub12);

        let mut unknown = encoded;
        unknown[0] = write_uint(8, Width::U8).unwrap()[0];
        assert!(CreateBoxMonCandidate::decode(&unknown).is_err());
    }

    #[test]
    fn extended_132_round_trips_and_checks_sentinel() {
        let value = MonAction132Candidate::new_extended(
            0x1234_5678,
            44,
            MonAction132Extension::Kind27(1, 2),
        );
        let encoded = value.encode().unwrap();
        assert_eq!(MonAction132Candidate::decode(&encoded).unwrap(), value);

        let blob =
            MonAction132Candidate::new_extended(1, 2, MonAction132Extension::Kind37(vec![9, 8, 7]));
        let encoded = blob.encode().unwrap();
        assert_eq!(MonAction132Candidate::decode(&encoded).unwrap(), blob);

        let sentinel =
            MonAction132Candidate::new_extended(1, 2, MonAction132Extension::Kind35(u32::MAX));
        assert!(sentinel.encode().is_err());
    }

    #[test]
    fn existing_204_and_180_codecs_round_trip() {
        let delegation = MonActionDelegationCandidate::new(204, 12, 3).unwrap();
        assert_eq!(
            MonActionDelegationCandidate::decode(&delegation.encode().unwrap()).unwrap(),
            delegation
        );
        let action = mon_action_step_180(12, MonActionStep180Payload::Kind3(4, 5));
        assert_eq!(
            MonActionStep180Candidate::decode(&action.encode().unwrap()).unwrap(),
            action
        );
        assert!(MonActionDelegationCandidate::decode(&[0]).is_err());
        let request = MonsterAttackReqCandidate::new(true, 99, 34).unwrap();
        assert_eq!(
            MonsterAttackReqCandidate::decode(&request.encode().unwrap()).unwrap(),
            request
        );
        assert!(MonsterAttackReqCandidate::new(false, 0, 33).is_err());
    }
}
