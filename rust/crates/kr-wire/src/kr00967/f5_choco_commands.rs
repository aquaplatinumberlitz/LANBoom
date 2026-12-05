//! Phase B4 inner command codecs for the KR 00967 CHOCOPacket family.
//!
//! The command IDs, subtype gates, field order, and field widths come from
//! `f5-choco-chat-friend-guild-commands-re.md` and its evidence record.  The
//! outer CHOCO header, route, acknowledgement values, and operation semantics
//! are not established by that evidence.  These codecs therefore cover only
//! the measured inner framing and validate every measured range.

#![deny(unsafe_code)]

use super::{decode_bytes, encode_bytes};
use crate::{Width, read_uint, write_uint};
use encoding_rs::EUC_KR;
use std::io;

pub const CHOCO_PACKET_TYPE: u32 = 730;
pub const CHOCO_SEND_TYPE: u32 = 763;
pub const CHOCO_TEAM_SEND_TYPE: u32 = 259;
pub const GUILD_NOTICE_PACKET_TYPE: u32 = 614;

pub const FRIEND_LIST_ID: u32 = 0x4001;
pub const FRIEND_INFO_ID: u32 = 0x4002;
pub const FRIEND_ADD_ID: u32 = 0x4003;
pub const FRIEND_ACCEPT_ID: u32 = 0x4004;
pub const FRIEND_BLOCK_ID: u32 = 0x4005;
pub const FRIEND_REMOVE_ID: u32 = 0x4008;

pub const GUILD_LIST_ID: u32 = 0x7003;
pub const NOTE_BOX_ID: u32 = 0x6001;
pub const NOTE_SEND_ID: u32 = 0x6002;
pub const NOTE_PROCESS_ID: u32 = 0x6003;
pub const NOTE_INFO_ID: u32 = 0x6004;
pub const NOTE_BOX2_ID: u32 = 0x6005;
pub const NOTE_ACCUSE_ID: u32 = 0x6006;

const MAX_BODY: usize = 65_536 - crate::FRAME_OVERHEAD;
// CHOCO std::string fields have no measured fixed width.  The length prefix
// and the existing frame bound are the only safe limits for those fields.
const MAX_CHOCO_TEXT: usize = MAX_BODY;

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid KR 00967 CHOCO command")
}

fn range() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "CHOCO command field out of range",
    )
}

fn put(value: u64, width: Width) -> io::Result<Vec<u8>> {
    write_uint(value, width).map_err(io::Error::other)
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> io::Result<Self> {
        if bytes.len() > MAX_BODY {
            return Err(invalid());
        }
        Ok(Self { bytes })
    }

    fn take(&mut self, length: usize) -> io::Result<&'a [u8]> {
        let (head, tail) = self
            .bytes
            .split_at_checked(length)
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        self.bytes = tail;
        Ok(head)
    }

    fn uint(&mut self, width: Width) -> io::Result<u64> {
        read_uint(
            self.take(match width {
                Width::U8 => 1,
                Width::U16 => 2,
                Width::U32 => 4,
                Width::U64 => 8,
            })?,
            width,
        )
        .map_err(io::Error::other)
    }

    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.uint(Width::U8)? as u8)
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(self.uint(Width::U32)? as u32)
    }

    fn bytes(&mut self, max: usize) -> io::Result<Vec<u8>> {
        let length = self.uint(Width::U16)? as usize;
        if length > max {
            return Err(invalid());
        }
        decode_bytes(self.take(length)?).map_err(|_| invalid())
    }

    fn finish(self) -> io::Result<()> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(invalid())
        }
    }
}

fn append_bytes(out: &mut Vec<u8>, bytes: &[u8], max: usize) -> io::Result<()> {
    if bytes.len() > max || bytes.len() > u16::MAX as usize {
        return Err(range());
    }
    out.extend(put(bytes.len() as u64, Width::U16)?);
    out.extend(encode_bytes(bytes).map_err(|_| invalid())?);
    Ok(())
}

fn cp949(value: &str) -> io::Result<Vec<u8>> {
    let (bytes, _, lossy) = EUC_KR.encode(value);
    if lossy {
        return Err(range());
    }
    Ok(bytes.into_owned())
}

/// The subtype gates measured by `CCHOCOMan::OnPacket`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum ChocoSubtype {
    Chat = 0,
    GuildChat = 1,
    Shout = 2,
    Whisper = 3,
    ChatReply = 4,
    GuildChatReply = 5,
    ShoutReply = 6,
    WhisperReply = 7,
}

impl ChocoSubtype {
    pub fn decode(value: u8) -> io::Result<Self> {
        match value {
            0 => Ok(Self::Chat),
            1 => Ok(Self::GuildChat),
            2 => Ok(Self::Shout),
            3 => Ok(Self::Whisper),
            4 => Ok(Self::ChatReply),
            5 => Ok(Self::GuildChatReply),
            6 => Ok(Self::ShoutReply),
            7 => Ok(Self::WhisperReply),
            _ => Err(invalid()),
        }
    }
}

/// A measured CHOCOPacket subtype followed by its inner body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChocoInnerFrame {
    pub subtype: ChocoSubtype,
    pub body: Vec<u8>,
}

impl ChocoInnerFrame {
    pub fn new(subtype: ChocoSubtype, body: Vec<u8>) -> io::Result<Self> {
        if body.len() > MAX_BODY {
            return Err(range());
        }
        Ok(Self { subtype, body })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut out = put(self.subtype as u64, Width::U8)?;
        out.extend_from_slice(&self.body);
        Ok(out)
    }

    pub fn decode(encoded: &[u8]) -> io::Result<Self> {
        let mut reader = Reader::new(encoded)?;
        let subtype = ChocoSubtype::decode(reader.u8()?)?;
        let remaining = reader.bytes.len();
        let body = reader.take(remaining)?.to_vec();
        reader.finish()?;
        Self::new(subtype, body)
    }

    pub fn validate(&self) -> io::Result<()> {
        if self.body.len() > MAX_BODY {
            Err(range())
        } else {
            Ok(())
        }
    }
}

/// P_CHOCO_WHISPERMSG, whose two byte strings are ANSI/byte strings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhisperCommand {
    pub first: Vec<u8>,
    pub second: Vec<u8>,
}

impl WhisperCommand {
    pub const SUBTYPES: [ChocoSubtype; 3] = [
        ChocoSubtype::Whisper,
        ChocoSubtype::ShoutReply,
        ChocoSubtype::WhisperReply,
    ];

    pub fn new(first: &[u8], second: &[u8]) -> io::Result<Self> {
        if first.len() > MAX_CHOCO_TEXT || second.len() > MAX_CHOCO_TEXT {
            return Err(range());
        }
        Ok(Self {
            first: first.to_vec(),
            second: second.to_vec(),
        })
    }

    pub fn from_text(first: &str, second: &str) -> io::Result<Self> {
        Self::new(&cp949(first)?, &cp949(second)?)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut out = Vec::new();
        append_bytes(&mut out, &self.first, MAX_CHOCO_TEXT)?;
        append_bytes(&mut out, &self.second, MAX_CHOCO_TEXT)?;
        Ok(out)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut reader = Reader::new(body)?;
        let value = Self::new(
            &reader.bytes(MAX_CHOCO_TEXT)?,
            &reader.bytes(MAX_CHOCO_TEXT)?,
        )?;
        reader.finish()?;
        Ok(value)
    }

    pub fn validate(&self) -> io::Result<()> {
        if self.first.len() > MAX_CHOCO_TEXT || self.second.len() > MAX_CHOCO_TEXT {
            Err(range())
        } else {
            Ok(())
        }
    }

    pub fn frame(&self, subtype: ChocoSubtype) -> io::Result<ChocoInnerFrame> {
        if !Self::SUBTYPES.contains(&subtype) {
            return Err(range());
        }
        ChocoInnerFrame::new(subtype, self.encode()?)
    }

    pub fn decode_frame(frame: &ChocoInnerFrame) -> io::Result<Self> {
        if !Self::SUBTYPES.contains(&frame.subtype) {
            return Err(invalid());
        }
        Self::decode(&frame.body)
    }
}

/// P_CHOCO_GUILDCHATMSG, with its measured subtype and u32 field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildChatCommand {
    pub subtype: ChocoSubtype,
    pub text: Vec<u8>,
    pub value: u32,
}

impl GuildChatCommand {
    pub fn new(subtype: ChocoSubtype, text: &[u8], value: u32) -> io::Result<Self> {
        if !matches!(
            subtype,
            ChocoSubtype::GuildChat | ChocoSubtype::ChatReply | ChocoSubtype::GuildChatReply
        ) {
            return Err(range());
        }
        if text.len() > MAX_CHOCO_TEXT {
            return Err(range());
        }
        Ok(Self {
            subtype,
            text: text.to_vec(),
            value,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut out = put(self.subtype as u64, Width::U8)?;
        append_bytes(&mut out, &self.text, MAX_CHOCO_TEXT)?;
        out.extend(put(self.value.into(), Width::U32)?);
        Ok(out)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut reader = Reader::new(body)?;
        let subtype = ChocoSubtype::decode(reader.u8()?)?;
        let text = reader.bytes(MAX_CHOCO_TEXT)?;
        let value = reader.u32()?;
        reader.finish()?;
        Self::new(subtype, &text, value)
    }

    pub fn validate(&self) -> io::Result<()> {
        if !matches!(
            self.subtype,
            ChocoSubtype::GuildChat | ChocoSubtype::ChatReply | ChocoSubtype::GuildChatReply
        ) || self.text.len() > MAX_CHOCO_TEXT
        {
            Err(range())
        } else {
            Ok(())
        }
    }

    pub fn frame(&self) -> io::Result<ChocoInnerFrame> {
        let encoded = self.encode()?;
        ChocoInnerFrame::new(self.subtype, encoded[1..].to_vec())
    }

    pub fn decode_frame(frame: &ChocoInnerFrame) -> io::Result<Self> {
        let mut body = put(frame.subtype as u64, Width::U8)?;
        body.extend_from_slice(&frame.body);
        Self::decode(&body)
    }
}

/// Friend add request data read by `CNMRequestNewFriendData`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendAddCommand {
    pub first_number: u32,
    pub first_text: Vec<u8>,
    pub numbers: [u32; 5],
    pub second_text: Vec<u8>,
    pub third_text: Vec<u8>,
    pub final_number: u32,
    pub note: Vec<u8>,
    pub flag: u8,
}

impl FriendAddCommand {
    pub const ID: u32 = FRIEND_ADD_ID;

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        first_number: u32,
        first_text: &[u8],
        numbers: [u32; 5],
        second_text: &[u8],
        third_text: &[u8],
        final_number: u32,
        note: &[u8],
        flag: u8,
    ) -> io::Result<Self> {
        if first_text.len() > 64 || second_text.len() > 64 || third_text.len() > 64 {
            return Err(range());
        }
        if note.len() > 256 {
            return Err(range());
        }
        Ok(Self {
            first_number,
            first_text: first_text.to_vec(),
            numbers,
            second_text: second_text.to_vec(),
            third_text: third_text.to_vec(),
            final_number,
            note: note.to_vec(),
            flag,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut out = put(self.first_number.into(), Width::U32)?;
        append_bytes(&mut out, &self.first_text, 64)?;
        for number in self.numbers {
            out.extend(put(number.into(), Width::U32)?);
        }
        append_bytes(&mut out, &self.second_text, 64)?;
        append_bytes(&mut out, &self.third_text, 64)?;
        out.extend(put(self.final_number.into(), Width::U32)?);
        append_bytes(&mut out, &self.note, 256)?;
        out.extend(put(self.flag.into(), Width::U8)?);
        Ok(out)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut reader = Reader::new(body)?;
        let first_number = reader.u32()?;
        let first_text = reader.bytes(64)?;
        let mut numbers = [0; 5];
        for number in &mut numbers {
            *number = reader.u32()?;
        }
        let second_text = reader.bytes(64)?;
        let third_text = reader.bytes(64)?;
        let final_number = reader.u32()?;
        let note = reader.bytes(MAX_CHOCO_TEXT)?;
        let flag = reader.u8()?;
        reader.finish()?;
        Self::new(
            first_number,
            &first_text,
            numbers,
            &second_text,
            &third_text,
            final_number,
            &note,
            flag,
        )
    }

    pub fn validate(&self) -> io::Result<()> {
        if self.first_text.len() > 64
            || self.second_text.len() > 64
            || self.third_text.len() > 64
            || self.note.len() > 256
        {
            Err(range())
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FriendListCommand;

impl FriendListCommand {
    pub const ID: u32 = FRIEND_LIST_ID;

    pub const fn new() -> Self {
        Self
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        Ok(Vec::new())
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.is_empty() {
            Ok(Self)
        } else {
            Err(invalid())
        }
    }

    pub fn validate(&self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendAcceptCommand {
    pub values: [u32; 3],
}

impl FriendAcceptCommand {
    pub const ID: u32 = FRIEND_ACCEPT_ID;

    pub const fn new(values: [u32; 3]) -> Self {
        Self { values }
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut out = Vec::with_capacity(12);
        for value in self.values {
            out.extend(put(value.into(), Width::U32)?);
        }
        Ok(out)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut reader = Reader::new(body)?;
        let mut values = [0; 3];
        for value in &mut values {
            *value = reader.u32()?;
        }
        reader.finish()?;
        Ok(Self { values })
    }

    pub fn validate(&self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendRemoveCommand {
    pub values: [u32; 8],
}

impl FriendRemoveCommand {
    pub const ID: u32 = FRIEND_REMOVE_ID;

    pub const fn new(values: [u32; 8]) -> Self {
        Self { values }
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut out = Vec::with_capacity(32);
        for value in self.values {
            out.extend(put(value.into(), Width::U32)?);
        }
        Ok(out)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut reader = Reader::new(body)?;
        let mut values = [0; 8];
        for value in &mut values {
            *value = reader.u32()?;
        }
        reader.finish()?;
        Ok(Self { values })
    }

    pub fn validate(&self) -> io::Result<()> {
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendBlockCommand {
    pub values: [u32; 7],
}

impl FriendBlockCommand {
    pub const ID: u32 = FRIEND_BLOCK_ID;

    pub const fn new(values: [u32; 7]) -> Self {
        Self { values }
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut out = Vec::with_capacity(28);
        for value in self.values {
            out.extend(put(value.into(), Width::U32)?);
        }
        Ok(out)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut reader = Reader::new(body)?;
        let mut values = [0; 7];
        for value in &mut values {
            *value = reader.u32()?;
        }
        reader.finish()?;
        Ok(Self { values })
    }

    pub fn validate(&self) -> io::Result<()> {
        Ok(())
    }
}

/// Guild notice packet type 614.  Subcommands 1 and 3 are the measured
/// two-u32 forms; 2 and 4 additionally carry two byte strings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuildNoticeCommand {
    Invite {
        first: u32,
        second: u32,
    },
    InviteWithText {
        value: u32,
        first_text: Vec<u8>,
        second_text: Vec<u8>,
    },
    Status {
        first: u32,
        second: u32,
    },
    StatusWithText {
        first: u32,
        second: u32,
        first_text: Vec<u8>,
        second_text: Vec<u8>,
    },
}

impl GuildNoticeCommand {
    pub fn invite(first: u32, second: u32) -> Self {
        Self::Invite { first, second }
    }

    pub fn invite_with_text(value: u32, first_text: &[u8], second_text: &[u8]) -> io::Result<Self> {
        if first_text.len() > MAX_CHOCO_TEXT || second_text.len() > MAX_CHOCO_TEXT {
            return Err(range());
        }
        Ok(Self::InviteWithText {
            value,
            first_text: first_text.to_vec(),
            second_text: second_text.to_vec(),
        })
    }

    pub fn status(first: u32, second: u32) -> Self {
        Self::Status { first, second }
    }

    pub fn status_with_text(
        first: u32,
        second: u32,
        first_text: &[u8],
        second_text: &[u8],
    ) -> io::Result<Self> {
        if first_text.len() > MAX_CHOCO_TEXT || second_text.len() > MAX_CHOCO_TEXT {
            return Err(range());
        }
        Ok(Self::StatusWithText {
            first,
            second,
            first_text: first_text.to_vec(),
            second_text: second_text.to_vec(),
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut out = Vec::new();
        match self {
            Self::Invite { first, second } => {
                out.extend(put(1, Width::U8)?);
                out.extend(put((*first).into(), Width::U32)?);
                out.extend(put((*second).into(), Width::U32)?);
            }
            Self::InviteWithText {
                value,
                first_text,
                second_text,
            } => {
                out.extend(put(2, Width::U8)?);
                out.extend(put((*value).into(), Width::U32)?);
                append_bytes(&mut out, first_text, MAX_CHOCO_TEXT)?;
                append_bytes(&mut out, second_text, MAX_CHOCO_TEXT)?;
            }
            Self::Status { first, second } => {
                out.extend(put(3, Width::U8)?);
                out.extend(put((*first).into(), Width::U32)?);
                out.extend(put((*second).into(), Width::U32)?);
            }
            Self::StatusWithText {
                first,
                second,
                first_text,
                second_text,
            } => {
                out.extend(put(4, Width::U8)?);
                out.extend(put((*first).into(), Width::U32)?);
                out.extend(put((*second).into(), Width::U32)?);
                append_bytes(&mut out, first_text, MAX_CHOCO_TEXT)?;
                append_bytes(&mut out, second_text, MAX_CHOCO_TEXT)?;
            }
        }
        Ok(out)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut reader = Reader::new(body)?;
        let command = match reader.u8()? {
            1 => Self::Invite {
                first: reader.u32()?,
                second: reader.u32()?,
            },
            2 => Self::InviteWithText {
                value: reader.u32()?,
                first_text: reader.bytes(MAX_CHOCO_TEXT)?,
                second_text: reader.bytes(MAX_CHOCO_TEXT)?,
            },
            3 => Self::Status {
                first: reader.u32()?,
                second: reader.u32()?,
            },
            4 => Self::StatusWithText {
                first: reader.u32()?,
                second: reader.u32()?,
                first_text: reader.bytes(MAX_CHOCO_TEXT)?,
                second_text: reader.bytes(MAX_CHOCO_TEXT)?,
            },
            _ => return Err(invalid()),
        };
        reader.finish()?;
        Ok(command)
    }

    pub fn validate(&self) -> io::Result<()> {
        let valid = match self {
            Self::Invite { .. } | Self::Status { .. } => true,
            Self::InviteWithText {
                first_text,
                second_text,
                ..
            }
            | Self::StatusWithText {
                first_text,
                second_text,
                ..
            } => first_text.len() <= MAX_CHOCO_TEXT && second_text.len() <= MAX_CHOCO_TEXT,
        };
        if valid { Ok(()) } else { Err(range()) }
    }
}

/// The six measured Messenger note/mail command IDs and their inner framing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum NoteCommandId {
    Box = NOTE_BOX_ID,
    Send = NOTE_SEND_ID,
    Process = NOTE_PROCESS_ID,
    Info = NOTE_INFO_ID,
    Box2 = NOTE_BOX2_ID,
    Accuse = NOTE_ACCUSE_ID,
}

impl NoteCommandId {
    pub fn decode(value: u32) -> io::Result<Self> {
        match value {
            NOTE_BOX_ID => Ok(Self::Box),
            NOTE_SEND_ID => Ok(Self::Send),
            NOTE_PROCESS_ID => Ok(Self::Process),
            NOTE_INFO_ID => Ok(Self::Info),
            NOTE_BOX2_ID => Ok(Self::Box2),
            NOTE_ACCUSE_ID => Ok(Self::Accuse),
            _ => Err(invalid()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteCommandFrame {
    pub command: NoteCommandId,
    pub payload: Vec<u8>,
}

impl NoteCommandFrame {
    pub fn new(command: NoteCommandId, payload: Vec<u8>) -> io::Result<Self> {
        if payload.len() > MAX_BODY {
            return Err(range());
        }
        Ok(Self { command, payload })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut out = put(self.command as u64, Width::U32)?;
        out.extend(put(self.payload.len() as u64, Width::U32)?);
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut reader = Reader::new(body)?;
        let command = NoteCommandId::decode(reader.u32()?)?;
        let length = reader.u32()? as usize;
        if length > MAX_BODY {
            return Err(invalid());
        }
        let payload = reader.take(length)?.to_vec();
        reader.finish()?;
        Self::new(command, payload)
    }

    pub fn validate(&self) -> io::Result<()> {
        if self.payload.len() > MAX_BODY {
            Err(range())
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip<T>(
        value: &T,
        encode: fn(&T) -> io::Result<Vec<u8>>,
        decode: fn(&[u8]) -> io::Result<T>,
    ) where
        T: PartialEq + std::fmt::Debug,
    {
        let bytes = encode(value).expect("encode");
        assert_eq!(decode(&bytes).expect("decode"), *value);
    }

    #[test]
    fn subtype_frame_round_trip_and_rejects_unknown() {
        let frame = ChocoInnerFrame::new(ChocoSubtype::Whisper, vec![1, 2, 3]).expect("frame");
        round_trip(&frame, ChocoInnerFrame::encode, ChocoInnerFrame::decode);
        let unknown = put(8, Width::U8).expect("unknown subtype");
        assert!(ChocoInnerFrame::decode(&unknown).is_err());
    }

    #[test]
    fn whisper_round_trip_and_bounds() {
        let command = WhisperCommand::from_text("친구", "안녕").expect("cp949");
        round_trip(&command, WhisperCommand::encode, WhisperCommand::decode);
        assert!(WhisperCommand::new(&[0; MAX_CHOCO_TEXT + 1], &[]).is_err());
    }

    #[test]
    fn friend_commands_round_trip() {
        let add = FriendAddCommand::new(1, b"a", [2, 3, 4, 5, 6], b"b", b"c", 7, b"note", 1)
            .expect("add");
        round_trip(&add, FriendAddCommand::encode, FriendAddCommand::decode);
        let accept = FriendAcceptCommand::new([1, 2, 3]);
        round_trip(
            &accept,
            FriendAcceptCommand::encode,
            FriendAcceptCommand::decode,
        );
        let list = FriendListCommand::new();
        round_trip(&list, FriendListCommand::encode, FriendListCommand::decode);
        let remove = FriendRemoveCommand::new([1, 2, 3, 4, 5, 6, 7, 8]);
        round_trip(
            &remove,
            FriendRemoveCommand::encode,
            FriendRemoveCommand::decode,
        );
        assert!(FriendAddCommand::new(0, b"", [0; 5], b"", b"", 0, &[0; 257], 0).is_err());
    }

    #[test]
    fn guild_notice_and_note_frame_round_trip() {
        let guild_chat =
            GuildChatCommand::new(ChocoSubtype::GuildChat, b"hello", 42).expect("guild chat");
        round_trip(
            &guild_chat,
            GuildChatCommand::encode,
            GuildChatCommand::decode,
        );
        let guild_frame = guild_chat.frame().expect("guild frame");
        assert_eq!(
            GuildChatCommand::decode_frame(&guild_frame).expect("frame decode"),
            guild_chat
        );

        let notice = GuildNoticeCommand::StatusWithText {
            first: 1,
            second: 2,
            first_text: b"a".to_vec(),
            second_text: b"b".to_vec(),
        };
        let notice_bytes = notice.encode().expect("notice");
        assert_eq!(
            GuildNoticeCommand::decode(&notice_bytes).expect("decode"),
            notice
        );
        let invite = GuildNoticeCommand::invite(3, 4);
        round_trip(
            &invite,
            GuildNoticeCommand::encode,
            GuildNoticeCommand::decode,
        );

        let note = NoteCommandFrame::new(NoteCommandId::Send, vec![9, 8, 7]).expect("note");
        round_trip(&note, NoteCommandFrame::encode, NoteCommandFrame::decode);
        assert!(NoteCommandFrame::decode(&[0, 0, 0, 0]).is_err());
    }
}

/// P_CHOCO_GUILDCHATMSG in object mode. The subtype belongs to the frame
/// header; 730/sub4 is the server object and 763/sub5 its client counterpart.
/// The u32's server authority is not established by the client reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildChatObject {
    pub text: Vec<u8>,
    pub value: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuildChatObjectDirection {
    ToClient,
    FromClient,
}

impl GuildChatObjectDirection {
    pub const fn opcode(self) -> u32 {
        match self {
            Self::ToClient => CHOCO_PACKET_TYPE,
            Self::FromClient => CHOCO_SEND_TYPE,
        }
    }

    pub const fn subtype(self) -> u32 {
        match self {
            Self::ToClient => 4,
            Self::FromClient => 5,
        }
    }
}

impl GuildChatObject {
    pub fn from_text(text: &str, value: u32) -> io::Result<Self> {
        if text.len() > MAX_BODY * 3 {
            return Err(range());
        }
        let text = cp949(text)?;
        if text.len() > MAX_BODY - 6 {
            return Err(range());
        }
        Ok(Self { text, value })
    }

    pub fn decode(
        direction: GuildChatObjectDirection,
        opcode: u32,
        mode: u32,
        subtype: u32,
        body: &[u8],
    ) -> io::Result<Self> {
        if opcode != direction.opcode()
            || mode != super::OBJECT_PACKET_MODE
            || subtype != direction.subtype()
        {
            return Err(invalid());
        }
        let mut reader = Reader::new(body)?;
        let value = Self {
            text: reader.bytes(MAX_BODY - 6)?,
            value: reader.u32()?,
        };
        reader.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Vec::new();
        append_bytes(&mut out, &self.text, MAX_BODY - 6)?;
        out.extend(put(self.value.into(), Width::U32)?);
        Ok(out)
    }

    pub fn encode_frame(
        &self,
        direction: GuildChatObjectDirection,
        sequence: u32,
    ) -> io::Result<Vec<u8>> {
        super::encode_object(
            direction.opcode(),
            direction.subtype(),
            &self.encode()?,
            sequence,
        )
        .map_err(io::Error::other)
    }

    pub fn text(&self) -> io::Result<std::borrow::Cow<'_, str>> {
        let text = super::text949x::decode(&self.text).map_err(|_| invalid())?;
        if super::text949x::encode(&text).map_err(|_| invalid())? != self.text {
            return Err(invalid());
        }
        Ok(std::borrow::Cow::Owned(text))
    }
}

/// `P_CHOCO_SHOUTMSG` (`0x4D6160` / `0x4D61E0` / `0x4D632B`) for Megaphone object
/// packets (`C->S 763` `mode=200` `subtype=2/3` and `S->C 730` `mode=200` `subtype=5`),
/// plus classic `C->S 76` (`0xD1B58E`) and `S->C 74` banner codecs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShoutObjectCommand {
    pub local_index: u8,
    pub speaker_kind: u8,
    pub color_a: u8,
    pub color_b: u8,
    pub speaker_sys_id: Option<u32>,
    pub lines: Vec<String>,
}

impl ShoutObjectCommand {
    pub const C2S_OPCODE: u32 = CHOCO_SEND_TYPE;
    pub const S2C_OPCODE: u32 = CHOCO_PACKET_TYPE;
    pub const C2S_SUBTYPE: u32 = 2;
    pub const S2C_SUBTYPE: u32 = 5;

    pub fn from_lines(speaker_kind: u8, lines: Vec<String>) -> io::Result<Self> {
        if !(1..=3).contains(&lines.len()) {
            return Err(range());
        }
        for line in &lines {
            let encoded = super::text949x::encode(line).map_err(|_| range())?;
            if encoded.len() > 512 {
                return Err(range());
            }
        }
        Ok(Self {
            local_index: 0,
            speaker_kind,
            color_a: 0,
            color_b: 0,
            speaker_sys_id: None,
            lines,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if !(1..=3).contains(&self.lines.len()) {
            return Err(range());
        }
        let mut out = Vec::new();
        for byte in [
            self.local_index,
            self.speaker_kind,
            self.color_a,
            self.color_b,
            self.lines.len() as u8,
        ] {
            out.extend(put(byte.into(), Width::U8)?);
        }
        for line in &self.lines {
            let raw = super::text949x::encode(line).map_err(|_| range())?;
            append_bytes(&mut out, &raw, 512)?;
        }
        Ok(out)
    }

    pub fn decode(mode: u32, subtype: u32, body: &[u8]) -> io::Result<Self> {
        if mode != super::OBJECT_PACKET_MODE || !matches!(subtype, 2 | 3 | 5 | 6) {
            return Err(invalid());
        }
        // Canonical `0x4D61E0` layout: `4 * u8 + u8 line_count(1..=3) + line_count * str`.
        if body.len() >= 7 {
            let mut r = Reader::new(body)?;
            let b0 = r.u8()?;
            let b1 = r.u8()?;
            let b2 = r.u8()?;
            let b3 = r.u8()?;
            let count = r.u8()?;
            if (1..=3).contains(&count) {
                let mut lines = Vec::with_capacity(usize::from(count));
                let mut ok = true;
                for _ in 0..count {
                    match r
                        .bytes(512)
                        .and_then(|raw| super::text949x::decode(&raw).map_err(|_| invalid()))
                    {
                        Ok(text) => lines.push(text),
                        Err(_) => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok && r.finish().is_ok() {
                    return Ok(Self {
                        local_index: b0,
                        speaker_kind: b1,
                        color_a: b2,
                        color_b: b3,
                        speaker_sys_id: None,
                        lines,
                    });
                }
            }
        }
        if subtype == 3 {
            let mut r = Reader::new(body)?;
            let first = super::text949x::decode(&r.bytes(512)?).map_err(|_| invalid())?;
            let second = super::text949x::decode(&r.bytes(512)?).map_err(|_| invalid())?;
            r.finish()?;
            return Ok(Self {
                local_index: 0,
                speaker_kind: 0,
                color_a: 0,
                color_b: 0,
                speaker_sys_id: None,
                lines: vec![if second.is_empty() { first } else { second }],
            });
        }
        // Also accept `(u32 speaker_sys_id, str sender_name, str message)` stream shape.
        let mut r = Reader::new(body)?;
        let speaker_sys_id = r.u32()?;
        let _sender_name = super::text949x::decode(&r.bytes(64)?).map_err(|_| invalid())?;
        let message = super::text949x::decode(&r.bytes(512)?).map_err(|_| invalid())?;
        r.finish()?;
        Ok(Self {
            local_index: 0,
            speaker_kind: u8::from(matches!(speaker_sys_id, 150_512 | 150_552)),
            color_a: 0,
            color_b: 0,
            speaker_sys_id: Some(speaker_sys_id),
            lines: vec![message],
        })
    }
}

/// Classic multi-line speaker packet `C->S 76` (`0xD1B58E`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpeakerClassic76 {
    pub local_index: u8,
    pub speaker_kind: u8,
    pub color_r: u8,
    pub color_g: u8,
    pub lines: Vec<String>,
}

impl SpeakerClassic76 {
    pub const OPCODE: u32 = 76;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let local_index = r.u8()?;
        let speaker_kind = r.u8()?;
        let color_r = r.u8()?;
        let color_g = r.u8()?;
        let line_count = r.u8()?;
        if !(1..=3).contains(&line_count) {
            return Err(invalid());
        }
        let mut lines = Vec::with_capacity(usize::from(line_count));
        for _ in 0..line_count {
            let raw = r.bytes(512)?;
            lines.push(super::text949x::decode(&raw).map_err(|_| invalid())?);
        }
        r.finish()?;
        Ok(Self {
            local_index,
            speaker_kind,
            color_r,
            color_g,
            lines,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if !(1..=3).contains(&self.lines.len()) {
            return Err(range());
        }
        let mut out = Vec::new();
        for b in [
            self.local_index,
            self.speaker_kind,
            self.color_r,
            self.color_g,
            self.lines.len() as u8,
        ] {
            out.extend(put(b.into(), Width::U8)?);
        }
        for line in &self.lines {
            let raw = super::text949x::encode(line).map_err(|_| range())?;
            append_bytes(&mut out, &raw, 512)?;
        }
        Ok(out)
    }
}

/// Broadcast Megaphone Banner `S->C 74`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MegaphoneBanner74 {
    pub kind: u8,
    pub sender_name: String,
    pub message: String,
}

impl MegaphoneBanner74 {
    pub const OPCODE: u32 = 74;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let kind = r.u8()?;
        let sender_name = super::text949x::decode(&r.bytes(64)?).map_err(|_| invalid())?;
        let message = super::text949x::decode(&r.bytes(512)?).map_err(|_| invalid())?;
        r.finish()?;
        Ok(Self {
            kind,
            sender_name,
            message,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = put(self.kind.into(), Width::U8)?;
        let sender_raw = super::text949x::encode(&self.sender_name).map_err(|_| range())?;
        let msg_raw = super::text949x::encode(&self.message).map_err(|_| range())?;
        append_bytes(&mut out, &sender_raw, 64)?;
        append_bytes(&mut out, &msg_raw, 512)?;
        Ok(out)
    }
}
