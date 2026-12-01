//! Body codecs for the KR 00967 F6 trigger and reward paths.
//!
//! See `docs/protocol/f6-event-trigger-and-reward-wire-re.md` (p316) and
//! `docs/protocol/f6-f7-events-custommap-wire-flow-re.md` (p283). p316 refines
//! the 174 tail and separates the two lobby handlers, but its IDB differs
//! from the requested pin. These codecs use the existing crate integer
//! profile; the live frame mode, server acceptance, and reward authority
//! remain unverified.

#![deny(unsafe_code)]

use super::f6_events::Stage553EventCandidate;
use crate::{CodecError, Width, read_uint, write_uint};

/// A feature selection supplied by the caller, independent of wire fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F6TriggerKind {
    StageTrigger,
    RewardBoxRequest,
    LuckyEvent,
    PowerUpKit,
    InstanceReward,
    PCRoomBenefit,
}

/// Returns the body opcode for an allowed feature. PCRoomBenefit has no
/// route in these codecs; the policy check does not interpret opaque bytes.
pub const fn validate_f6_trigger_kind(kind: F6TriggerKind) -> Result<u16, CodecError> {
    match kind {
        F6TriggerKind::StageTrigger => Ok(StageTrigger321::OPCODE),
        F6TriggerKind::RewardBoxRequest => Ok(RewardBoxRequest174::OPCODE),
        F6TriggerKind::LuckyEvent => Ok(LuckyEvent553::OPCODE),
        F6TriggerKind::PowerUpKit => Ok(LobbyRewardOpcode::PowerUpKit.opcode()),
        F6TriggerKind::InstanceReward => Ok(LobbyRewardOpcode::InstanceReward.opcode()),
        F6TriggerKind::PCRoomBenefit => Err(CodecError::FieldOutOfRange),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TriggerPrefix {
    pub auxiliary_a: u8,
    pub auxiliary_b: u8,
    pub event_id: u16,
}

impl TriggerPrefix {
    /// The 321 handler's gate, also inherited by the 174 it constructs.
    /// There is no separate bound on `auxiliary_b`.
    pub const fn validate(self) -> Result<(), CodecError> {
        if self.auxiliary_a > 24 || self.event_id > 0x14e {
            return Err(CodecError::FieldOutOfRange);
        }
        Ok(())
    }

    fn read(reader: &mut BodyReader<'_>) -> Result<Self, CodecError> {
        let prefix = Self {
            auxiliary_a: reader.u8()?,
            auxiliary_b: reader.u8()?,
            event_id: reader.u16()?,
        };
        prefix.validate()?;
        Ok(prefix)
    }

    fn write(self, body: &mut Vec<u8>) -> Result<(), CodecError> {
        self.validate()?;
        body.extend(write_uint(self.auxiliary_a.into(), Width::U8)?);
        body.extend(write_uint(self.auxiliary_b.into(), Width::U8)?);
        body.extend(write_uint(self.event_id.into(), Width::U16)?);
        Ok(())
    }
}

/// S→C 321. Reads after the prefix depend on the stage entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageTrigger321<'a> {
    pub prefix: TriggerPrefix,
    pub entity_bytes: &'a [u8],
}

impl<'a> StageTrigger321<'a> {
    pub const OPCODE: u16 = 321;

    pub fn encode(self) -> Result<Vec<u8>, CodecError> {
        let mut body = Vec::new();
        self.prefix.write(&mut body)?;
        body.extend_from_slice(self.entity_bytes);
        Ok(body)
    }

    pub fn decode(body: &'a [u8]) -> Result<Self, CodecError> {
        let mut reader = BodyReader(body);
        Ok(Self {
            prefix: TriggerPrefix::read(&mut reader)?,
            entity_bytes: reader.0,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RewardBoxCell {
    pub y_cell: u16,
    pub x_cell: u16,
}

/// C→S 174, emitted when an entity accepts the stage trigger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RewardBoxRequest174 {
    pub prefix: TriggerPrefix,
    pub x: u16,
    pub y: u16,
    pub cells: Vec<RewardBoxCell>,
}

impl RewardBoxRequest174 {
    pub const OPCODE: u16 = 174;

    pub fn encode(&self) -> Result<Vec<u8>, CodecError> {
        let count = checked_count(self.cells.len())?;
        let mut body = Vec::with_capacity(10 + usize::from(count) * 4);
        self.prefix.write(&mut body)?;
        body.extend(write_uint(self.x.into(), Width::U16)?);
        body.extend(write_uint(self.y.into(), Width::U16)?);
        body.extend(write_uint(count.into(), Width::U16)?);
        for cell in &self.cells {
            body.extend(write_uint(cell.y_cell.into(), Width::U16)?);
            body.extend(write_uint(cell.x_cell.into(), Width::U16)?);
        }
        Ok(body)
    }

    pub fn decode(body: &[u8]) -> Result<Self, CodecError> {
        let mut reader = BodyReader(body);
        let prefix = TriggerPrefix::read(&mut reader)?;
        let x = reader.u16()?;
        let y = reader.u16()?;
        let count = usize::from(reader.u16()?);
        // Check the declared size before allocating the collection.
        check_body_len(reader.0.len(), count * 4)?;
        let mut cells = Vec::with_capacity(count);
        for _ in 0..count {
            cells.push(RewardBoxCell {
                y_cell: reader.u16()?,
                x_cell: reader.u16()?,
            });
        }
        Ok(Self {
            prefix,
            x,
            y,
            cells,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LuckyEventKind {
    Lucci,
    Exp,
}

/// S→C 553. This is a client notification, with no observed reward write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LuckyEvent553 {
    /// Unmapped values select no known message key and are preserved.
    pub kind: u8,
    pub value: u16,
    /// Only 1 selects the start branch. All other bytes select the end branch.
    pub phase: u8,
}

impl LuckyEvent553 {
    pub const OPCODE: u16 = Stage553EventCandidate::OPCODE;

    pub const fn known_kind(self) -> Option<LuckyEventKind> {
        match self.kind {
            1 => Some(LuckyEventKind::Lucci),
            2 => Some(LuckyEventKind::Exp),
            _ => None,
        }
    }

    pub const fn is_start(self) -> bool {
        self.phase == 1
    }

    pub fn encode(self) -> Result<Vec<u8>, CodecError> {
        Stage553EventCandidate {
            flag_a: self.kind,
            value: self.value,
            flag_b: self.phase,
        }
        .encode()
    }

    pub fn decode(body: &[u8]) -> Result<Self, CodecError> {
        let candidate = Stage553EventCandidate::decode(body)?;
        Ok(Self {
            kind: candidate.flag_a,
            value: candidate.value,
            phase: candidate.flag_b,
        })
    }
}

/// S→C lobby result handler selection. The two status tables differ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyRewardOpcode {
    PowerUpKit,
    InstanceReward,
}

impl LobbyRewardOpcode {
    pub const fn opcode(self) -> u16 {
        match self {
            Self::PowerUpKit => 418,
            Self::InstanceReward => 419,
        }
    }

    pub const fn has_item_tail(self, status: u16) -> bool {
        match self {
            Self::PowerUpKit => !matches!(status, 0 | 2 | 3),
            Self::InstanceReward => status == 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LobbyRewardItem<'a> {
    pub extra: u32,
    /// Already encoded text bytes. No live frame mode or charset is assumed.
    pub text_bytes: &'a [u8],
}

/// Body shared by 418/419. Validation covers the static item branch layout;
/// it does not perform the client's catalog lookup or stage checks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LobbyReward<'a> {
    pub opcode: LobbyRewardOpcode,
    pub group: u8,
    pub status: u16,
    pub key: u32,
    pub item: Option<LobbyRewardItem<'a>>,
}

impl<'a> LobbyReward<'a> {
    pub fn encode(self) -> Result<Vec<u8>, CodecError> {
        if self.opcode.has_item_tail(self.status) != self.item.is_some() {
            return Err(CodecError::InvalidLength);
        }
        let mut body = Vec::new();
        body.extend(write_uint(self.group.into(), Width::U8)?);
        body.extend(write_uint(self.status.into(), Width::U16)?);
        body.extend(write_uint(self.key.into(), Width::U32)?);
        if let Some(item) = self.item {
            validate_item_group(self.group)?;
            let count = checked_count(item.text_bytes.len())?;
            body.extend(write_uint(item.extra.into(), Width::U32)?);
            body.extend(write_uint(count.into(), Width::U16)?);
            body.extend_from_slice(item.text_bytes);
        }
        Ok(body)
    }

    pub fn decode(opcode: LobbyRewardOpcode, body: &'a [u8]) -> Result<Self, CodecError> {
        let mut reader = BodyReader(body);
        let group = reader.u8()?;
        let status = reader.u16()?;
        let key = reader.u32()?;
        let item = if opcode.has_item_tail(status) {
            validate_item_group(group)?;
            let extra = reader.u32()?;
            let count = usize::from(reader.u16()?);
            Some(LobbyRewardItem {
                extra,
                text_bytes: reader.take(count)?,
            })
        } else {
            None
        };
        check_body_len(reader.0.len(), 0)?;
        Ok(Self {
            opcode,
            group,
            status,
            key,
            item,
        })
    }
}

fn validate_item_group(group: u8) -> Result<(), CodecError> {
    if group > 1 {
        return Err(CodecError::FieldOutOfRange);
    }
    Ok(())
}

fn checked_count(len: usize) -> Result<u16, CodecError> {
    u16::try_from(len).map_err(|_| CodecError::FieldOutOfRange)
}

fn check_body_len(actual: usize, expected: usize) -> Result<(), CodecError> {
    use std::cmp::Ordering::{Equal, Greater, Less};

    match actual.cmp(&expected) {
        Less => Err(CodecError::TruncatedEof),
        Equal => Ok(()),
        Greater => Err(CodecError::InvalidLength),
    }
}

struct BodyReader<'a>(&'a [u8]);

impl<'a> BodyReader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], CodecError> {
        if self.0.len() < count {
            return Err(CodecError::TruncatedEof);
        }
        let (field, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(field)
    }

    fn u8(&mut self) -> Result<u8, CodecError> {
        Ok(read_uint(self.take(1)?, Width::U8)? as u8)
    }

    fn u16(&mut self) -> Result<u16, CodecError> {
        Ok(read_uint(self.take(2)?, Width::U16)? as u16)
    }

    fn u32(&mut self) -> Result<u32, CodecError> {
        Ok(read_uint(self.take(4)?, Width::U32)? as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prefix() -> TriggerPrefix {
        TriggerPrefix {
            auxiliary_a: 24,
            auxiliary_b: 255,
            event_id: 0x14e,
        }
    }

    #[test]
    fn trigger_321_round_trips_with_unmeasured_entity_tail() {
        let packet = StageTrigger321 {
            prefix: prefix(),
            entity_bytes: &[0xaa, 0xbb],
        };
        let encoded = packet.encode().expect("321 encodes");
        assert_eq!(StageTrigger321::decode(&encoded), Ok(packet));
    }

    #[test]
    fn trigger_321_rejects_guard_boundaries() {
        let mut bad = prefix();
        bad.auxiliary_a = 25;
        assert_eq!(
            StageTrigger321 {
                prefix: bad,
                entity_bytes: &[],
            }
            .encode(),
            Err(CodecError::FieldOutOfRange)
        );

        let mut body = StageTrigger321 {
            prefix: prefix(),
            entity_bytes: &[],
        }
        .encode()
        .expect("prefix encodes");
        let invalid_event = write_uint(0x14f, Width::U16).expect("u16 profile can encode boundary");
        body[2..4].copy_from_slice(&invalid_event);
        assert_eq!(
            StageTrigger321::decode(&body),
            Err(CodecError::FieldOutOfRange)
        );
    }

    #[test]
    fn trigger_174_round_trips_counted_cells() {
        let packet = RewardBoxRequest174 {
            prefix: prefix(),
            x: 400,
            y: 800,
            cells: vec![
                RewardBoxCell {
                    y_cell: 3,
                    x_cell: 4,
                },
                RewardBoxCell {
                    y_cell: 5,
                    x_cell: 6,
                },
            ],
        };
        let encoded = packet.encode().expect("174 encodes");
        assert_eq!(RewardBoxRequest174::decode(&encoded), Ok(packet));
    }

    #[test]
    fn trigger_174_rejects_truncated_or_trailing_cells() {
        let packet = RewardBoxRequest174 {
            prefix: prefix(),
            x: 1,
            y: 2,
            cells: vec![RewardBoxCell {
                y_cell: 3,
                x_cell: 4,
            }],
        };
        let mut encoded = packet.encode().expect("174 encodes");
        encoded.pop();
        assert_eq!(
            RewardBoxRequest174::decode(&encoded),
            Err(CodecError::TruncatedEof)
        );
        let mut encoded = packet.encode().expect("174 encodes");
        encoded.push(0);
        assert_eq!(
            RewardBoxRequest174::decode(&encoded),
            Err(CodecError::InvalidLength)
        );
    }

    #[test]
    fn trigger_553_round_trips_known_and_unknown_kinds() {
        for packet in [
            LuckyEvent553 {
                kind: 1,
                value: 500,
                phase: 1,
            },
            LuckyEvent553 {
                kind: 9,
                value: 0,
                phase: 2,
            },
        ] {
            let encoded = packet.encode().expect("553 encodes");
            assert_eq!(LuckyEvent553::decode(&encoded), Ok(packet));
        }
    }

    #[test]
    fn trigger_418_and_419_round_trip_branch_rules() {
        let power_up = LobbyReward {
            opcode: LobbyRewardOpcode::PowerUpKit,
            group: 1,
            status: 4,
            key: 10,
            item: Some(LobbyRewardItem {
                extra: 20,
                text_bytes: b"ok",
            }),
        };
        let encoded = power_up.encode().expect("418 encodes");
        assert_eq!(LobbyReward::decode(power_up.opcode, &encoded), Ok(power_up));

        let instance = LobbyReward {
            opcode: LobbyRewardOpcode::InstanceReward,
            group: 0,
            status: 0,
            key: 11,
            item: None,
        };
        let encoded = instance.encode().expect("419 encodes");
        assert_eq!(LobbyReward::decode(instance.opcode, &encoded), Ok(instance));
    }

    #[test]
    fn trigger_418_and_419_reject_invalid_tails_and_groups() {
        let invalid_tail = LobbyReward {
            opcode: LobbyRewardOpcode::InstanceReward,
            group: 0,
            status: 0,
            key: 1,
            item: Some(LobbyRewardItem {
                extra: 2,
                text_bytes: b"bad",
            }),
        };
        assert_eq!(invalid_tail.encode(), Err(CodecError::InvalidLength));

        let invalid_group = LobbyReward {
            opcode: LobbyRewardOpcode::PowerUpKit,
            group: 2,
            status: 1,
            key: 1,
            item: Some(LobbyRewardItem {
                extra: 2,
                text_bytes: b"bad",
            }),
        };
        assert_eq!(invalid_group.encode(), Err(CodecError::FieldOutOfRange));
    }

    #[test]
    fn pcr_room_benefit_is_rejected_fail_closed() {
        assert_eq!(
            validate_f6_trigger_kind(F6TriggerKind::PCRoomBenefit),
            Err(CodecError::FieldOutOfRange)
        );
        assert_eq!(
            validate_f6_trigger_kind(F6TriggerKind::StageTrigger),
            Ok(321)
        );
        assert_eq!(
            validate_f6_trigger_kind(F6TriggerKind::RewardBoxRequest),
            Ok(174)
        );
        assert_eq!(validate_f6_trigger_kind(F6TriggerKind::LuckyEvent), Ok(553));
        assert_eq!(validate_f6_trigger_kind(F6TriggerKind::PowerUpKit), Ok(418));
        assert_eq!(
            validate_f6_trigger_kind(F6TriggerKind::InstanceReward),
            Ok(419)
        );
    }
}

/// C→S routes whose writer is traced in p466. No request confers reward
/// authority. Attendance and LuckyCard have no verified response opcode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeasonalRequest {
    CAPass(SeasonalBuffer),
    MagicMarket(SeasonalBuffer),
    MagicBookOpen {
        profile: u8,
        context: u8,
    },
    MagicBookQuery {
        arg: u16,
        context: u8,
    },
    MagicBookFilter {
        name: Vec<u8>,
        arg: u16,
        context: u8,
        keys: Vec<u32>,
    },
    FishingStart {
        args: [u32; 9],
    },
    FishingActor {
        action: FishingAction,
        actor_key: u32,
    },
    Attendance {
        arg: u8,
    },
    LuckyCard {
        value: u8,
    },
}

use super::{
    f4_shop_mypage::{Reader, Writer},
    f6_events::{SeasonalBuffer, SeasonalBufferRoute},
};
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FishingAction {
    Tag1,
    Tag2,
}

impl SeasonalRequest {
    pub const fn opcode(&self) -> u32 {
        match self {
            Self::CAPass(_) => 668,
            Self::MagicMarket(_) => 667,
            Self::MagicBookOpen { .. } => 576,
            Self::MagicBookQuery { .. } => 607,
            Self::MagicBookFilter { .. } => 608,
            Self::FishingStart { .. } | Self::FishingActor { .. } => 664,
            Self::Attendance { .. } => 549,
            Self::LuckyCard { .. } => 216,
        }
    }

    pub const fn recognizes(opcode: u32) -> bool {
        matches!(opcode, 668 | 667 | 576 | 607 | 608 | 664 | 549 | 216)
    }

    pub fn decode(opcode: u32, body: &[u8]) -> io::Result<Self> {
        use SeasonalBufferRoute::{CAPassRequest, MagicMarketRequest};
        let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid seasonal request");
        let mut input = Reader::new(body)?;
        let request = match opcode {
            668 => return SeasonalBuffer::decode(CAPassRequest, body).map(Self::CAPass),
            667 => return SeasonalBuffer::decode(MagicMarketRequest, body).map(Self::MagicMarket),
            576 => Self::MagicBookOpen {
                profile: input.u8()?,
                context: input.u8()?,
            },
            607 => Self::MagicBookQuery {
                arg: input.u16()?,
                context: input.u8()?,
            },
            608 => Self::MagicBookFilter {
                name: input.string()?,
                arg: input.u16()?,
                context: input.u8()?,
                keys: input.list32(4, Reader::u32)?,
            },
            664 => match input.u32()? {
                0 => Self::FishingStart {
                    args: input.array(Reader::u32)?,
                },
                tag @ (1 | 2) => Self::FishingActor {
                    action: if tag == 1 {
                        FishingAction::Tag1
                    } else {
                        FishingAction::Tag2
                    },
                    actor_key: input.u32()?,
                },
                _ => return Err(invalid()),
            },
            549 => {
                if input.u8()? != 1 {
                    return Err(invalid());
                }
                let arg = input.u8()?;
                if input.u8()? != 0 {
                    return Err(invalid());
                }
                Self::Attendance { arg }
            }
            216 => {
                let value = input.u8()?;
                if input.u8()? != value {
                    return Err(invalid());
                }
                Self::LuckyCard { value }
            }
            _ => return Err(invalid()),
        };
        input.finish()?;
        Ok(request)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        use SeasonalBufferRoute::{CAPassRequest, MagicMarketRequest};
        let mut out = Writer::default();
        match self {
            Self::CAPass(packet) => return packet.encode(CAPassRequest),
            Self::MagicMarket(packet) => return packet.encode(MagicMarketRequest),
            Self::MagicBookOpen { profile, context } => {
                out.u8(*profile)?;
                out.u8(*context)?;
            }
            Self::MagicBookQuery { arg, context } => {
                out.u16(*arg)?;
                out.u8(*context)?;
            }
            Self::MagicBookFilter {
                name,
                arg,
                context,
                keys,
            } => {
                out.string(name)?;
                out.u16(*arg)?;
                out.u8(*context)?;
                out.count32(keys.len())?;
                for &key in keys {
                    out.u32(key)?;
                }
            }
            Self::FishingStart { args } => {
                out.u32(0)?;
                for &arg in args {
                    out.u32(arg)?;
                }
            }
            Self::FishingActor { action, actor_key } => {
                out.u32(match action {
                    FishingAction::Tag1 => 1,
                    FishingAction::Tag2 => 2,
                })?;
                out.u32(*actor_key)?;
            }
            Self::Attendance { arg } => {
                out.u8(1)?;
                out.u8(*arg)?;
                out.u8(0)?;
            }
            Self::LuckyCard { value } => {
                out.u8(*value)?;
                out.u8(*value)?;
            }
        }
        Ok(out.0)
    }
}
