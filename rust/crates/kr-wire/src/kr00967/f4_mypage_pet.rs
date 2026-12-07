//! Phase B1 MyPage equip and pet projection codecs for KR 00967.
//!
//! The layouts in this module are the statically measured field order from
//! `f4-mypage-equip-519-and-pet-428-re.md` (#880) and the visual projection
//! record in #845.  They describe decoded packet bodies only: server
//! acceptance, item meaning, and the relationship between 519 and 235 remain
//! unmeasured.
#![deny(unsafe_code)]

use super::{decode_bytes, encode_bytes, put, uint};
use crate::Width;
use std::io;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes }
    }

    fn take(&mut self, length: usize) -> io::Result<&'a [u8]> {
        if self.bytes.len() < length {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "short MyPage payload",
            ));
        }
        let (head, tail) = self.bytes.split_at(length);
        self.bytes = tail;
        Ok(head)
    }

    fn u8(&mut self) -> io::Result<u8> {
        Ok(uint(self.take(1)?, Width::U8)? as u8)
    }

    fn u16(&mut self) -> io::Result<u16> {
        Ok(uint(self.take(2)?, Width::U16)? as u16)
    }

    fn u32(&mut self) -> io::Result<u32> {
        Ok(uint(self.take(4)?, Width::U32)? as u32)
    }

    fn raw(&mut self, length: usize) -> io::Result<Vec<u8>> {
        Ok(self.take(length)?.to_vec())
    }

    fn blob16(&mut self) -> io::Result<Vec<u8>> {
        let length = usize::from(self.u16()?);
        decode_bytes(self.take(length)?)
    }

    fn blob32(&mut self) -> io::Result<Vec<u8>> {
        let length = usize::try_from(self.u32()?).map_err(io::Error::other)?;
        decode_bytes(self.take(length)?)
    }

    fn finish(self) -> io::Result<()> {
        if self.bytes.is_empty() {
            Ok(())
        } else {
            Err(invalid("trailing MyPage payload"))
        }
    }
}

#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    fn field(&mut self, value: u64, width: Width) -> io::Result<()> {
        self.bytes.extend(put(value, width)?);
        Ok(())
    }

    fn raw(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    fn blob16(&mut self, bytes: &[u8]) -> io::Result<()> {
        let encoded = encode_bytes(bytes)?;
        let length = u16::try_from(encoded.len()).map_err(io::Error::other)?;
        self.field(u64::from(length), Width::U16)?;
        self.raw(&encoded);
        Ok(())
    }

    fn blob32(&mut self, bytes: &[u8]) -> io::Result<()> {
        let encoded = encode_bytes(bytes)?;
        let length = u32::try_from(encoded.len()).map_err(io::Error::other)?;
        self.field(u64::from(length), Width::U32)?;
        self.raw(&encoded);
        Ok(())
    }
}

/// C→S 519 (`u8 index, u8 slot, u32 token, encoded name`).
///
/// The two guard-derived bytes are emitted together when present.  The IDA
/// path proves their position, but not their business meaning.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equip519Request {
    pub index: u8,
    pub slot: u8,
    pub token: u32,
    pub name: Vec<u8>,
    pub guard_bytes: Option<[u8; 2]>,
}

impl Equip519Request {
    pub const OPCODE: u32 = 519;

    pub fn validate(&self) -> io::Result<()> {
        if self.name.len() > usize::from(u16::MAX) {
            return Err(invalid("519 name exceeds u16 length"));
        }
        Ok(())
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut output = Writer::default();
        output.field(u64::from(self.index), Width::U8)?;
        output.field(u64::from(self.slot), Width::U8)?;
        output.field(u64::from(self.token), Width::U32)?;
        output.blob16(&self.name)?;
        if let Some(bytes) = self.guard_bytes {
            output.raw(&put(u64::from(bytes[0]), Width::U8)?);
            output.raw(&put(u64::from(bytes[1]), Width::U8)?);
        }
        Ok(output.bytes)
    }

    pub fn decode(body: &[u8], has_guard_bytes: bool) -> io::Result<Self> {
        let mut input = Reader::new(body);
        let request = Self {
            index: input.u8()?,
            slot: input.u8()?,
            token: input.u32()?,
            name: input.blob16()?,
            guard_bytes: if has_guard_bytes {
                Some([input.u8()?, input.u8()?])
            } else {
                None
            },
        };
        input.finish()?;
        request.validate()?;
        Ok(request)
    }
}

/// A conditional 235 block.  The reader sites are proven, while their inner
/// fields are not recovered in #880; preserving the exact encoded bytes keeps
/// the projection lossless without assigning an unsupported meaning.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Equip235GuardBlock {
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Equip235DecodeOptions {
    pub first_guard_len: usize,
    pub second_guard_len: usize,
}

/// One record in S→C 235.  Field names intentionally retain wire-order names
/// because no item semantics or slot mapping is established by static RE.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equip235Record {
    pub extended: Option<(u32, Vec<u8>, Vec<u8>)>,
    pub a: u32,
    pub b: u8,
    pub c: u32,
    pub d: u32,
    pub e: u32,
    pub f: u8,
    pub g: u8,
    pub h: u16,
    pub name_a: Vec<u8>,
    pub name_b: Vec<u8>,
    pub first_guard: Option<Equip235GuardBlock>,
    pub second_guard: Option<Equip235GuardBlock>,
}

impl Equip235Record {
    fn decode(input: &mut Reader<'_>, options: &Equip235DecodeOptions) -> io::Result<Self> {
        let extended = if input.u8()? == 0 {
            None
        } else {
            Some((input.u32()?, input.blob16()?, input.blob16()?))
        };
        let record = Self {
            extended,
            a: input.u32()?,
            b: input.u8()?,
            c: input.u32()?,
            d: input.u32()?,
            e: input.u32()?,
            f: input.u8()?,
            g: input.u8()?,
            h: input.u16()?,
            name_a: input.blob16()?,
            name_b: input.blob16()?,
            first_guard: if options.first_guard_len == 0 {
                None
            } else {
                Some(Equip235GuardBlock {
                    bytes: input.raw(options.first_guard_len)?,
                })
            },
            second_guard: if options.second_guard_len == 0 {
                None
            } else {
                Some(Equip235GuardBlock {
                    bytes: input.raw(options.second_guard_len)?,
                })
            },
        };
        Ok(record)
    }

    fn encode(&self, output: &mut Writer) -> io::Result<()> {
        output.field(u64::from(self.extended.is_some() as u8), Width::U8)?;
        if let Some((value, first, second)) = &self.extended {
            output.field(u64::from(*value), Width::U32)?;
            output.blob16(first)?;
            output.blob16(second)?;
        }
        output.field(u64::from(self.a), Width::U32)?;
        output.field(u64::from(self.b), Width::U8)?;
        output.field(u64::from(self.c), Width::U32)?;
        output.field(u64::from(self.d), Width::U32)?;
        output.field(u64::from(self.e), Width::U32)?;
        output.field(u64::from(self.f), Width::U8)?;
        output.field(u64::from(self.g), Width::U8)?;
        output.field(u64::from(self.h), Width::U16)?;
        output.blob16(&self.name_a)?;
        output.blob16(&self.name_b)?;
        if let Some(block) = &self.first_guard {
            output.raw(&block.bytes);
        }
        if let Some(block) = &self.second_guard {
            output.raw(&block.bytes);
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equip235Group {
    pub records: Vec<Equip235Record>,
}

/// S→C 235 grouped MyPage projection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Equip235Projection {
    pub groups: Vec<Equip235Group>,
    pub tail: u8,
}

impl Equip235Projection {
    pub const OPCODE: u32 = 235;

    pub fn validate(&self) -> io::Result<()> {
        if self.groups.len() > usize::from(u8::MAX)
            || self
                .groups
                .iter()
                .any(|group| group.records.len() > usize::from(u8::MAX))
        {
            return Err(invalid("235 group or record count exceeds u8"));
        }
        Ok(())
    }

    pub fn decode(body: &[u8], options: &Equip235DecodeOptions) -> io::Result<Self> {
        let mut input = Reader::new(body);
        let group_count = usize::from(input.u8()?);
        let mut groups = Vec::with_capacity(group_count);
        for _ in 0..group_count {
            let record_count = usize::from(input.u8()?);
            let mut records = Vec::with_capacity(record_count);
            for _ in 0..record_count {
                records.push(Equip235Record::decode(&mut input, options)?);
            }
            groups.push(Equip235Group { records });
        }
        let tail = input.u8()?;
        input.finish()?;
        Ok(Self { groups, tail })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut output = Writer::default();
        let groups = u8::try_from(self.groups.len()).map_err(io::Error::other)?;
        output.field(u64::from(groups), Width::U8)?;
        for group in &self.groups {
            let count = u8::try_from(group.records.len()).map_err(io::Error::other)?;
            output.field(u64::from(count), Width::U8)?;
            for record in &group.records {
                record.encode(&mut output)?;
            }
        }
        output.field(u64::from(self.tail), Width::U8)?;
        Ok(output.bytes)
    }
}

/// The fixed-width Windows SYSTEMTIME representation used inside petInfo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SystemTimeWire {
    pub words: [u16; 8],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PetInfo {
    pub name: Vec<u8>,
    pub kind: u8,
    pub id: u32,
    pub variant: u32,
    pub description: Vec<u8>,
    pub flags: u8,
    pub values: [u32; 4],
    pub starts_at: SystemTimeWire,
    pub ends_at: SystemTimeWire,
    pub expiry: u32,
    pub extra: Option<u32>,
}

impl PetInfo {
    /// Maximum KR 00967 `PetType` entry verified in `Pet/PetTable`.
    pub const MAX_PET_TYPE: u32 = 94;

    pub fn validate(&self) -> io::Result<()> {
        if u32::try_from(self.name.len()).is_err() || u32::try_from(self.description.len()).is_err()
        {
            return Err(invalid("petInfo string exceeds u32 length"));
        }
        Ok(())
    }

    /// Builds an active, non-expired `PetInfo` for `pet_type` (`1..=94`) so both
    /// waiting room (`0x1405D00`, `expiry > 0`) and battle (`0x1405EF0`, `now < starts_at`)
    /// render paths accept and display the pet.
    pub fn for_pet_type(pet_type: u32, name: &[u8]) -> io::Result<Self> {
        if pet_type == 0 || pet_type > Self::MAX_PET_TYPE {
            return Err(invalid("pet_type out of range"));
        }
        let info = Self {
            name: name.to_vec(),
            kind: pet_type as u8,
            id: pet_type,
            variant: 0,
            description: Vec::new(),
            flags: 0,
            values: [0; 4],
            starts_at: SystemTimeWire {
                words: [2099, 1, 4, 1, 0, 0, 0, 0],
            },
            ends_at: SystemTimeWire {
                words: [2099, 1, 4, 1, 0, 0, 0, 0],
            },
            expiry: 86_400,
            extra: Some(0),
        };
        info.validate()?;
        Ok(info)
    }

    /// Builds a MyPage `CPetWnd`-compatible 14-field `PetInfo` (`0x1405920` / `0x11D1A10`)
    /// where `kind` (`+0x18`) indexes `CUserPetMan` (`1..=94`), `id` (`+0x1C`) holds `pet_sys_id`
    /// (`600001..=600094`), `flags` (`+0x3C`) holds `upgrade_level` (`0..=3`), `values[0]` (`+0x40`)
    /// holds `is_limitless_unsealed`, `expiry` (`+0x74`) holds affection/seal (`0..=10`), and
    /// `extra` (`+0x50`) holds `pet_bag_id` (`0xFFFF_FFFF` when none).
    #[allow(clippy::too_many_arguments)]
    pub fn for_mypage_pet(
        pet_type: u32,
        pet_sys_id: u32,
        owner_name: &[u8],
        pet_display_name: &[u8],
        affection: u32,
        upgrade_level: u8,
        is_limitless_unsealed: bool,
        pet_bag_id: u32,
    ) -> io::Result<Self> {
        if pet_type == 0 || pet_type > Self::MAX_PET_TYPE {
            return Err(invalid("pet_type out of range"));
        }
        let info = Self {
            name: owner_name.to_vec(),
            kind: pet_type as u8,
            id: pet_sys_id,
            variant: 1,
            description: pet_display_name.to_vec(),
            flags: upgrade_level.min(3),
            values: [u32::from(is_limitless_unsealed), 0, 0, 0],
            starts_at: SystemTimeWire {
                words: [2099, 1, 4, 1, 0, 0, 0, 0],
            },
            ends_at: SystemTimeWire {
                words: [2099, 1, 4, 1, 0, 0, 0, 0],
            },
            expiry: affection,
            extra: Some(pet_bag_id),
        };
        info.validate()?;
        Ok(info)
    }

    /// Selects the first valid equipped pet SKU matching canonical format
    /// `collection.fx.Pet.Pet_NNN` (`1..=94`), safely ignoring other SKUs.
    pub fn from_equipped_skus<'a>(
        skus: impl IntoIterator<Item = &'a str>,
        display_name: &[u8],
    ) -> Option<Self> {
        for sku in skus {
            if let Some(rest) = sku.strip_prefix("collection.fx.Pet.Pet_")
                && let Ok(pet_type) = rest.parse::<u32>()
                && let Ok(pet) = Self::for_pet_type(pet_type, display_name)
            {
                return Some(pet);
            }
        }
        None
    }

    /// Reads one raw little-endian `PetInfo` record from a decoded `CISmartStream` (`0x1405920`).
    pub fn decode_inner(bytes: &mut &[u8], has_extra: bool) -> io::Result<Self> {
        fn take<'a>(buf: &mut &'a [u8], len: usize) -> io::Result<&'a [u8]> {
            if buf.len() < len {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "short CISmartStream PetInfo",
                ));
            }
            let (head, tail) = buf.split_at(len);
            *buf = tail;
            Ok(head)
        }
        fn read_u8(buf: &mut &[u8]) -> io::Result<u8> {
            Ok(take(buf, 1)?[0])
        }
        fn read_u16(buf: &mut &[u8]) -> io::Result<u16> {
            Ok(u16::from_le_bytes(
                take(buf, 2)?.try_into().expect("2 bytes"),
            ))
        }
        fn read_u32(buf: &mut &[u8]) -> io::Result<u32> {
            Ok(u32::from_le_bytes(
                take(buf, 4)?.try_into().expect("4 bytes"),
            ))
        }
        fn read_str32(buf: &mut &[u8]) -> io::Result<Vec<u8>> {
            let len = usize::try_from(read_u32(buf)?).map_err(io::Error::other)?;
            if len > 1024 {
                return Err(invalid("petInfo string exceeds bound"));
            }
            Ok(take(buf, len)?.to_vec())
        }

        let name = read_str32(bytes)?;
        let kind = read_u8(bytes)?;
        let id = read_u32(bytes)?;
        let variant = read_u32(bytes)?;
        let description = read_str32(bytes)?;
        let flags = read_u8(bytes)?;
        let mut values = [0; 4];
        for value in &mut values {
            *value = read_u32(bytes)?;
        }
        let mut read_time = || -> io::Result<SystemTimeWire> {
            let mut words = [0; 8];
            for word in &mut words {
                *word = read_u16(bytes)?;
            }
            Ok(SystemTimeWire { words })
        };
        let starts_at = read_time()?;
        let ends_at = read_time()?;
        let expiry = read_u32(bytes)?;
        let extra = has_extra.then(|| read_u32(bytes)).transpose()?;
        Ok(Self {
            name,
            kind,
            id,
            variant,
            description,
            flags,
            values,
            starts_at,
            ends_at,
            expiry,
            extra,
        })
    }

    /// Writes one raw little-endian `PetInfo` record into a `CISmartStream` inner buffer (`0x1405920`).
    pub fn encode_inner(&self, inner: &mut Vec<u8>) -> io::Result<()> {
        self.validate()?;
        inner.extend_from_slice(&(self.name.len() as u32).to_le_bytes());
        inner.extend_from_slice(&self.name);
        inner.push(self.kind);
        inner.extend_from_slice(&self.id.to_le_bytes());
        inner.extend_from_slice(&self.variant.to_le_bytes());
        inner.extend_from_slice(&(self.description.len() as u32).to_le_bytes());
        inner.extend_from_slice(&self.description);
        inner.push(self.flags);
        for value in self.values {
            inner.extend_from_slice(&value.to_le_bytes());
        }
        for time in [self.starts_at, self.ends_at] {
            for word in time.words {
                inner.extend_from_slice(&word.to_le_bytes());
            }
        }
        inner.extend_from_slice(&self.expiry.to_le_bytes());
        if let Some(extra) = self.extra {
            inner.extend_from_slice(&extra.to_le_bytes());
        }
        Ok(())
    }

    /// Encodes this `PetInfo` as a wire-encoded `CISmartStream` blob (`CReceivedPacketBase+0x5C`).
    pub fn encode_blob(&self) -> io::Result<Vec<u8>> {
        let mut inner = Vec::new();
        self.encode_inner(&mut inner)?;
        let mut stream = Vec::with_capacity(6 + inner.len());
        stream.push(0x18);
        let payload_len = u32::try_from(inner.len() + 1).map_err(io::Error::other)?;
        stream.extend_from_slice(&payload_len.to_le_bytes());
        stream.push(0);
        stream.extend_from_slice(&inner);
        let mut out = put(
            u64::try_from(stream.len()).map_err(io::Error::other)?,
            Width::U32,
        )?;
        out.extend(encode_bytes(&stream)?);
        Ok(out)
    }

    /// Decodes a wire-encoded `CISmartStream` blob carrying one `PetInfo` (`CReceivedPacketBase+0x5C`).
    pub fn decode_blob(bytes: &mut &[u8], has_extra: bool) -> io::Result<Self> {
        if bytes.len() < 4 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "short pet blob length",
            ));
        }
        let stream_len =
            usize::try_from(uint(&bytes[..4], Width::U32)?).map_err(io::Error::other)?;
        if bytes.len() < 4 + stream_len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "short pet blob payload",
            ));
        }
        let stream = decode_bytes(&bytes[4..4 + stream_len])?;
        *bytes = &bytes[4 + stream_len..];
        if stream.len() < 6
            || stream[0] != 0x18
            || stream[5] != 0
            || u32::from_le_bytes(stream[1..5].try_into().expect("4 bytes")) as usize
                != stream.len() - 5
        {
            return Err(invalid("invalid CISmartStream pet envelope"));
        }
        let mut inner = &stream[6..];
        let info = Self::decode_inner(&mut inner, has_extra)?;
        if !inner.is_empty() {
            return Err(invalid("trailing CISmartStream PetInfo bytes"));
        }
        Ok(info)
    }
}

/// S→C 428 room pet update.  `present == 0` is the clear branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pet428Projection {
    pub room_slot: u16,
    pub present: u8,
    pub pet: Option<PetInfo>,
}

impl Pet428Projection {
    pub const OPCODE: u32 = 428;

    pub fn validate(&self) -> io::Result<()> {
        if self.present == 0 && self.pet.is_some() {
            return Err(invalid("428 clear branch cannot carry petInfo"));
        }
        if self.present != 0 && self.pet.is_none() {
            return Err(invalid("428 present branch requires petInfo"));
        }
        if let Some(pet) = &self.pet {
            pet.validate()?;
        }
        Ok(())
    }

    pub fn decode(body: &[u8], has_pet_extra: bool) -> io::Result<Self> {
        let mut input = Reader::new(body);
        let room_slot = input.u16()?;
        let present = input.u8()?;
        let pet = if present == 0 {
            None
        } else {
            let mut rest = input.bytes;
            let info = PetInfo::decode_blob(&mut rest, has_pet_extra)?;
            input.bytes = rest;
            Some(info)
        };
        input.finish()?;
        let projection = Self {
            room_slot,
            present,
            pet,
        };
        projection.validate()?;
        Ok(projection)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut output = Writer::default();
        output.field(u64::from(self.room_slot), Width::U16)?;
        output.field(u64::from(self.present), Width::U8)?;
        if let Some(pet) = &self.pet {
            output.raw(&pet.encode_blob()?);
        }
        Ok(output.bytes)
    }
}

/// S→C 226 (`0xD6D440 -> 0x11CE880 -> 0x141E790`): MyPage `CUserPetMan` Pet roster
/// (`u8 local_idx`, `blob32` `CISmartStream` carrying `u32_le count` + `count × PetInfo`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PetList226 {
    pub local_index: u8,
    pub pets: Vec<PetInfo>,
}

impl PetList226 {
    pub const OPCODE: u32 = 226;

    pub fn validate(&self) -> io::Result<()> {
        if self.local_index > 1 {
            return Err(invalid("226 local_index must be 0 or 1"));
        }
        for pet in &self.pets {
            pet.validate()?;
        }
        Ok(())
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let count = u32::try_from(self.pets.len()).map_err(io::Error::other)?;
        let mut inner = Vec::new();
        inner.extend_from_slice(&count.to_le_bytes());
        for pet in &self.pets {
            pet.encode_inner(&mut inner)?;
        }
        let mut stream = Vec::with_capacity(6 + inner.len());
        stream.push(0x18);
        let payload_len = u32::try_from(inner.len() + 1).map_err(io::Error::other)?;
        stream.extend_from_slice(&payload_len.to_le_bytes());
        stream.push(0);
        stream.extend_from_slice(&inner);

        let mut output = Writer::default();
        output.field(u64::from(self.local_index), Width::U8)?;
        output.blob32(&stream)?;
        Ok(output.bytes)
    }

    pub fn decode(body: &[u8], has_pet_extra: bool) -> io::Result<Self> {
        let mut input = Reader::new(body);
        let local_index = input.u8()?;
        let stream = input.blob32()?;
        input.finish()?;
        if stream.len() < 10
            || stream[0] != 0x18
            || stream[5] != 0
            || u32::from_le_bytes(stream[1..5].try_into().expect("4 bytes")) as usize
                != stream.len() - 5
        {
            return Err(invalid("invalid CISmartStream 226 pet list envelope"));
        }
        let count = u32::from_le_bytes(stream[6..10].try_into().expect("4 bytes")) as usize;
        if count > 94 {
            return Err(invalid("226 pet list count exceeds MAX_PET_TYPE"));
        }
        let mut inner = &stream[10..];
        let mut pets = Vec::with_capacity(count);
        for _ in 0..count {
            pets.push(PetInfo::decode_inner(&mut inner, has_pet_extra)?);
        }
        if !inner.is_empty() {
            return Err(invalid("trailing CISmartStream 226 pet list bytes"));
        }
        let list = Self { local_index, pets };
        list.validate()?;
        Ok(list)
    }
}

/// Pet speech/idle sync shared by `C->S 205` (`0xB94A10`) and `S->C 425`
/// (`0xDE3850` waiting room / `0xE76F30` in battle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PetSay205 {
    pub in_battle: u8,
    pub slot: u16,
    pub pet_type: u16,
    pub say_action: u16,
    pub say_index: u16,
}

impl PetSay205 {
    pub const C2S_OPCODE: u32 = 205;
    pub const S2C_OPCODE: u32 = 425;

    pub fn validate(&self) -> io::Result<()> {
        if self.in_battle > 1 {
            return Err(invalid("PetSay205 in_battle flag must be 0 or 1"));
        }
        Ok(())
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.len() != 9 {
            return Err(invalid("PetSay205 requires 9 wire bytes"));
        }
        let mut input = Reader::new(body);
        let in_battle = input.u8()?;
        let slot = input.u16()?;
        let pet_type = input.u16()?;
        let say_action = input.u16()?;
        let say_index = input.u16()?;
        input.finish()?;
        let out = Self {
            in_battle,
            slot,
            pet_type,
            say_action,
            say_index,
        };
        out.validate()?;
        Ok(out)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut output = Writer::default();
        output.field(u64::from(self.in_battle), Width::U8)?;
        output.field(u64::from(self.slot), Width::U16)?;
        output.field(u64::from(self.pet_type), Width::U16)?;
        output.field(u64::from(self.say_action), Width::U16)?;
        output.field(u64::from(self.say_index), Width::U16)?;
        Ok(output.bytes)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pet291Guards {
    pub add_five_words: bool,
    pub add_four_words: bool,
    pub add_name: bool,
    pub add_three_tail_bytes: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pet291Record {
    pub first_text: Vec<u8>,
    pub a: u8,
    pub b: u8,
    pub c: u32,
    pub d: u8,
    pub e: u32,
    pub f: u16,
    pub words: [u32; 4],
    pub g: u8,
    pub h: u32,
    pub second_text: Vec<u8>,
    pub shorts: [u16; 5],
    pub values: [u32; 6],
    pub i: u8,
    pub five_words: Option<[u32; 5]>,
    pub four_words: Option<[u32; 4]>,
    pub extra_name: Option<Vec<u8>>,
    pub final_byte: u8,
}

impl Pet291Record {
    fn decode(input: &mut Reader<'_>, guards: &Pet291Guards) -> io::Result<Self> {
        let first_text = input.blob32()?;
        let a = input.u8()?;
        let b = input.u8()?;
        let c = input.u32()?;
        let d = input.u8()?;
        let e = input.u32()?;
        let f = input.u16()?;
        let mut words = [0; 4];
        for word in &mut words {
            *word = input.u32()?;
        }
        let g = input.u8()?;
        let h = input.u32()?;
        let second_text = input.blob32()?;
        let mut shorts = [0; 5];
        for short in &mut shorts {
            *short = input.u16()?;
        }
        let mut values = [0; 6];
        for value in &mut values {
            *value = input.u32()?;
        }
        let i = input.u8()?;
        let five_words = if guards.add_five_words {
            let mut words = [0; 5];
            for word in &mut words {
                *word = input.u32()?;
            }
            Some(words)
        } else {
            None
        };
        let four_words = if guards.add_four_words {
            let mut words = [0; 4];
            for word in &mut words {
                *word = input.u32()?;
            }
            Some(words)
        } else {
            None
        };
        let extra_name = if guards.add_name {
            Some(input.blob32()?)
        } else {
            None
        };
        let final_byte = input.u8()?;
        Ok(Self {
            first_text,
            a,
            b,
            c,
            d,
            e,
            f,
            words,
            g,
            h,
            second_text,
            shorts,
            values,
            i,
            five_words,
            four_words,
            extra_name,
            final_byte,
        })
    }

    fn encode(&self, output: &mut Writer) -> io::Result<()> {
        output.blob32(&self.first_text)?;
        output.field(u64::from(self.a), Width::U8)?;
        output.field(u64::from(self.b), Width::U8)?;
        output.field(u64::from(self.c), Width::U32)?;
        output.field(u64::from(self.d), Width::U8)?;
        output.field(u64::from(self.e), Width::U32)?;
        output.field(u64::from(self.f), Width::U16)?;
        for word in self.words {
            output.field(u64::from(word), Width::U32)?;
        }
        output.field(u64::from(self.g), Width::U8)?;
        output.field(u64::from(self.h), Width::U32)?;
        output.blob32(&self.second_text)?;
        for short in self.shorts {
            output.field(u64::from(short), Width::U16)?;
        }
        for value in self.values {
            output.field(u64::from(value), Width::U32)?;
        }
        output.field(u64::from(self.i), Width::U8)?;
        if let Some(words) = self.five_words {
            for word in words {
                output.field(u64::from(word), Width::U32)?;
            }
        }
        if let Some(words) = self.four_words {
            for word in words {
                output.field(u64::from(word), Width::U32)?;
            }
        }
        if let Some(name) = &self.extra_name {
            output.blob32(name)?;
        }
        output.field(u64::from(self.final_byte), Width::U8)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pet291Profile {
    pub active: u8,
    pub record: Option<Pet291Record>,
    pub experience: u32,
    pub state: u8,
    pub tail: Option<[u8; 3]>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pet291Projection {
    pub profiles: Vec<Pet291Profile>,
}

impl Pet291Projection {
    pub const OPCODE: u32 = 291;

    pub fn validate(&self) -> io::Result<()> {
        if !(1..=2).contains(&self.profiles.len()) {
            return Err(invalid("291 supports one or two local profiles"));
        }
        for profile in &self.profiles {
            if (profile.active == 0) != profile.record.is_none() {
                return Err(invalid("291 active flag and record disagree"));
            }
        }
        Ok(())
    }

    pub fn decode(body: &[u8], local_users: usize, guards: &Pet291Guards) -> io::Result<Self> {
        if !(1..=2).contains(&local_users) {
            return Err(invalid("291 supports one or two local profiles"));
        }
        let mut input = Reader::new(body);
        let mut profiles = Vec::with_capacity(local_users);
        for _ in 0..local_users {
            let active = input.u8()?;
            let record = if active == 0 {
                None
            } else {
                Some(Pet291Record::decode(&mut input, guards)?)
            };
            let experience = input.u32()?;
            let state = input.u8()?;
            let tail = if guards.add_three_tail_bytes {
                Some([input.u8()?, input.u8()?, input.u8()?])
            } else {
                None
            };
            profiles.push(Pet291Profile {
                active,
                record,
                experience,
                state,
                tail,
            });
        }
        input.finish()?;
        Ok(Self { profiles })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut output = Writer::default();
        for profile in &self.profiles {
            output.field(u64::from(profile.active), Width::U8)?;
            if profile.active != 0 {
                profile
                    .record
                    .as_ref()
                    .ok_or_else(|| invalid("active 291 profile requires a record"))?
                    .encode(&mut output)?;
            }
            output.field(u64::from(profile.experience), Width::U32)?;
            output.field(u64::from(profile.state), Width::U8)?;
            if let Some(tail) = profile.tail {
                for byte in tail {
                    output.field(u64::from(byte), Width::U8)?;
                }
            }
        }
        Ok(output.bytes)
    }
}

/// C→S 566 notification.  It is kept here as the MyPage-facing name while
/// retaining the same measured one-byte layout as the inventory codec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pet566Notification {
    pub index: u8,
}

impl Pet566Notification {
    pub const OPCODE: u32 = 566;

    pub const fn validate(self) -> io::Result<()> {
        Ok(())
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        self.validate()?;
        put(u64::from(self.index), Width::U8)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.len() != 1 {
            return Err(invalid("566 expects one byte"));
        }
        Ok(Self {
            index: uint(body, Width::U8)? as u8,
        })
    }
}

pub type MyPageEquip519 = Equip519Request;
pub type MyPageEquip235 = Equip235Projection;
pub type Pet428 = Pet428Projection;
pub type Pet106 = Player106Projection;
pub type Pet106Projection = Player106Projection;
pub type Pet291 = Pet291Projection;
pub type Pet566 = Pet566Notification;

/// Strongly typed 106 player/accessory projection.  The opaque profile/blob
/// fields remain bytes because #880 identifies their boundaries but not their
/// inner record contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player106Projection {
    pub slot: u8,
    pub identity: u32,
    pub flags: [u8; 3],
    pub packed: u32,
    pub packed_raw: [u8; 4],
    pub profile: Vec<u8>,
    pub tail_flags: [u8; 3],
    pub name_a: Vec<u8>,
    pub name_b: Vec<u8>,
    pub trailing_blob: Vec<u8>,
    pub pet: Option<PetInfo>,
    pub accessory: Accessory106,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Accessory106 {
    pub a: Vec<(u8, u16)>,
    pub b: Vec<[u32; 3]>,
    pub key: u8,
    pub aux: u8,
    pub bombs: Vec<[u32; 3]>,
    pub c: Vec<[u32; 3]>,
}

impl Accessory106 {
    fn validate(&self) -> io::Result<()> {
        if self.a.len() > usize::from(u8::MAX)
            || self.b.len() > usize::from(u8::MAX)
            || self.bombs.len() > usize::from(u8::MAX)
            || self.c.len() > usize::from(u8::MAX)
        {
            return Err(invalid("106 accessory vector exceeds u8 count"));
        }
        Ok(())
    }
}

impl Player106Projection {
    pub const OPCODE: u32 = 106;

    pub fn validate(&self) -> io::Result<()> {
        self.accessory.validate()?;
        if let Some(pet) = &self.pet {
            pet.validate()?;
        }
        Ok(())
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.validate()?;
        let mut output = Writer::default();
        output.field(u64::from(self.slot), Width::U8)?;
        output.field(u64::from(self.identity), Width::U32)?;
        for flag in self.flags {
            output.field(u64::from(flag), Width::U8)?;
        }
        output.field(u64::from(self.packed), Width::U32)?;
        output.raw(&self.packed_raw);
        output.blob32(&self.profile)?;
        for flag in self.tail_flags {
            output.field(u64::from(flag), Width::U8)?;
        }
        output.blob16(&self.name_a)?;
        output.blob16(&self.name_b)?;
        output.blob32(&self.trailing_blob)?;
        output.field(u64::from(self.pet.is_some() as u8), Width::U8)?;
        if let Some(pet) = &self.pet {
            output.raw(&pet.encode_blob()?);
        }
        encode_accessory(&self.accessory, &mut output)?;
        Ok(output.bytes)
    }

    pub fn decode(body: &[u8], has_pet_extra: bool) -> io::Result<Self> {
        let mut input = Reader::new(body);
        let slot = input.u8()?;
        let identity = input.u32()?;
        let mut flags = [0; 3];
        for flag in &mut flags {
            *flag = input.u8()?;
        }
        let packed = input.u32()?;
        let packed_raw = input
            .take(4)?
            .try_into()
            .map_err(|_| invalid("packed width"))?;
        let profile = input.blob32()?;
        let mut tail_flags = [0; 3];
        for flag in &mut tail_flags {
            *flag = input.u8()?;
        }
        let name_a = input.blob16()?;
        let name_b = input.blob16()?;
        let trailing_blob = input.blob32()?;
        let pet = if input.u8()? == 0 {
            None
        } else {
            let mut rest = input.bytes;
            let info = PetInfo::decode_blob(&mut rest, has_pet_extra)?;
            input.bytes = rest;
            Some(info)
        };
        let accessory = decode_accessory(&mut input)?;
        input.finish()?;
        Ok(Self {
            slot,
            identity,
            flags,
            packed,
            packed_raw,
            profile,
            tail_flags,
            name_a,
            name_b,
            trailing_blob,
            pet,
            accessory,
        })
    }
}

fn decode_count(input: &mut Reader<'_>, minimum: usize) -> io::Result<usize> {
    let count = usize::from(input.u8()?);
    if count > input.bytes.len() / minimum {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "short accessory vector",
        ));
    }
    Ok(count)
}

fn decode_accessory(input: &mut Reader<'_>) -> io::Result<Accessory106> {
    let _reserved = input.u16()?;
    let count_a = decode_count(input, 3)?;
    let mut a = Vec::with_capacity(count_a);
    for _ in 0..count_a {
        a.push((input.u8()?, input.u16()?));
    }
    let count_b = decode_count(input, 12)?;
    let mut b = Vec::with_capacity(count_b);
    for _ in 0..count_b {
        b.push([input.u32()?, input.u32()?, input.u32()?]);
    }
    let key = input.u8()?;
    let aux = input.u8()?;
    let count_bombs = decode_count(input, 12)?;
    let mut bombs = Vec::with_capacity(count_bombs);
    for _ in 0..count_bombs {
        bombs.push([input.u32()?, input.u32()?, input.u32()?]);
    }
    let count_c = decode_count(input, 12)?;
    let mut c = Vec::with_capacity(count_c);
    for _ in 0..count_c {
        c.push([input.u32()?, input.u32()?, input.u32()?]);
    }
    Ok(Accessory106 {
        a,
        b,
        key,
        aux,
        bombs,
        c,
    })
}

fn encode_accessory(accessory: &Accessory106, output: &mut Writer) -> io::Result<()> {
    output.field(0, Width::U16)?;
    output.field(
        u64::from(u8::try_from(accessory.a.len()).map_err(io::Error::other)?),
        Width::U8,
    )?;
    for &(index, value) in &accessory.a {
        output.field(u64::from(index), Width::U8)?;
        output.field(u64::from(value), Width::U16)?;
    }
    output.field(
        u64::from(u8::try_from(accessory.b.len()).map_err(io::Error::other)?),
        Width::U8,
    )?;
    for triple in &accessory.b {
        for value in *triple {
            output.field(u64::from(value), Width::U32)?;
        }
    }
    output.field(u64::from(accessory.key), Width::U8)?;
    output.field(u64::from(accessory.aux), Width::U8)?;
    output.field(
        u64::from(u8::try_from(accessory.bombs.len()).map_err(io::Error::other)?),
        Width::U8,
    )?;
    for triple in &accessory.bombs {
        for value in *triple {
            output.field(u64::from(value), Width::U32)?;
        }
    }
    output.field(
        u64::from(u8::try_from(accessory.c.len()).map_err(io::Error::other)?),
        Width::U8,
    )?;
    for triple in &accessory.c {
        for value in *triple {
            output.field(u64::from(value), Width::U32)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pet() -> PetInfo {
        PetInfo {
            name: b"pet".to_vec(),
            kind: 1,
            id: 2,
            variant: 3,
            description: b"desc".to_vec(),
            flags: 4,
            values: [5, 6, 7, 8],
            starts_at: SystemTimeWire { words: [1; 8] },
            ends_at: SystemTimeWire { words: [2; 8] },
            expiry: 9,
            extra: Some(10),
        }
    }

    #[test]
    fn equip519_round_trip_with_optional_guard_bytes() {
        let request = Equip519Request {
            index: 1,
            slot: 7,
            token: 0x1234_5678,
            name: b"hat".to_vec(),
            guard_bytes: Some([9, 10]),
        };
        let bytes = request.encode().unwrap();
        assert_eq!(Equip519Request::decode(&bytes, true).unwrap(), request);
        assert!(Equip519Request::decode(&bytes, false).is_err());
    }

    #[test]
    fn equip235_round_trip_preserves_groups_extensions_and_tail() {
        let projection = Equip235Projection {
            groups: vec![Equip235Group {
                records: vec![Equip235Record {
                    extended: Some((7, b"a".to_vec(), b"b".to_vec())),
                    a: 1,
                    b: 2,
                    c: 3,
                    d: 4,
                    e: 5,
                    f: 6,
                    g: 7,
                    h: 8,
                    name_a: b"x".to_vec(),
                    name_b: b"y".to_vec(),
                    first_guard: Some(Equip235GuardBlock { bytes: vec![1, 2] }),
                    second_guard: Some(Equip235GuardBlock { bytes: vec![3] }),
                }],
            }],
            tail: 1,
        };
        let bytes = projection.encode().unwrap();
        let options = Equip235DecodeOptions {
            first_guard_len: 2,
            second_guard_len: 1,
        };
        assert_eq!(
            Equip235Projection::decode(&bytes, &options).unwrap(),
            projection
        );
    }

    #[test]
    fn pet428_clear_and_present_branches_are_strict() {
        let clear = Pet428Projection {
            room_slot: 12,
            present: 0,
            pet: None,
        };
        let bytes = clear.encode().unwrap();
        assert_eq!(Pet428Projection::decode(&bytes, false).unwrap(), clear);
        let present = Pet428Projection {
            room_slot: 12,
            present: 1,
            pet: Some(pet()),
        };
        let bytes = present.encode().unwrap();
        assert_eq!(Pet428Projection::decode(&bytes, true).unwrap(), present);
        assert!(Pet428Projection::decode(&bytes, false).is_err());
    }

    #[test]
    fn pet566_is_exactly_one_wire_byte() {
        let notification = Pet566Notification { index: 4 };
        let bytes = notification.encode().unwrap();
        assert_eq!(Pet566Notification::decode(&bytes).unwrap(), notification);
        assert!(Pet566Notification::decode(&[0, 0]).is_err());
    }

    #[test]
    fn player106_round_trip_keeps_opaque_player_and_accessory_fields() {
        let player = Player106Projection {
            slot: 1,
            identity: 42,
            flags: [2, 3, 4],
            packed: 0x1122_3344,
            packed_raw: [5, 6, 7, 8],
            profile: vec![9, 10],
            tail_flags: [11, 12, 13],
            name_a: b"a".to_vec(),
            name_b: b"b".to_vec(),
            trailing_blob: vec![14, 15],
            pet: Some(pet()),
            accessory: Accessory106 {
                a: vec![(1, 2)],
                b: vec![[3, 4, 5]],
                key: 6,
                aux: 7,
                bombs: vec![[8, 9, 10]],
                c: vec![[11, 12, 13]],
            },
        };
        let bytes = player.encode().unwrap();
        assert_eq!(Player106Projection::decode(&bytes, true).unwrap(), player);
    }

    #[test]
    fn pet291_round_trip_supports_active_and_inactive_local_profiles() {
        let record = Pet291Record {
            first_text: vec![1],
            a: 2,
            b: 3,
            c: 4,
            d: 5,
            e: 6,
            f: 7,
            words: [8, 9, 10, 11],
            g: 12,
            h: 13,
            second_text: vec![14],
            shorts: [15, 16, 17, 18, 19],
            values: [20, 21, 22, 23, 24, 25],
            i: 26,
            five_words: Some([27, 28, 29, 30, 31]),
            four_words: Some([32, 33, 34, 35]),
            extra_name: Some(vec![36]),
            final_byte: 37,
        };
        let projection = Pet291Projection {
            profiles: vec![
                Pet291Profile {
                    active: 1,
                    record: Some(record),
                    experience: 38,
                    state: 39,
                    tail: Some([40, 41, 42]),
                },
                Pet291Profile {
                    active: 0,
                    record: None,
                    experience: 43,
                    state: 44,
                    tail: Some([45, 46, 47]),
                },
            ],
        };
        let bytes = projection.encode().unwrap();
        assert_eq!(
            Pet291Projection::decode(
                &bytes,
                2,
                &Pet291Guards {
                    add_five_words: true,
                    add_four_words: true,
                    add_name: true,
                    add_three_tail_bytes: true,
                }
            )
            .unwrap(),
            projection
        );
    }

    #[test]
    fn pet_from_equipped_skus_validates_pet_table_range_and_blobs() {
        assert!(PetInfo::from_equipped_skus(["collection.fx.Pet.Pet_000"], b"CookieA").is_none());
        assert!(PetInfo::from_equipped_skus(["collection.fx.Pet.Pet_095"], b"CookieA").is_none());
        let pet = PetInfo::from_equipped_skus(
            [
                "decoration.EmoTE.Slot.Slot01_0001",
                "collection.fx.Pet.Pet_001",
            ],
            b"CookieA",
        )
        .unwrap();
        assert_eq!(pet.kind, 1);
        assert_eq!(pet.id, 1);
        assert_eq!(pet.expiry, 86_400);
        assert_eq!(pet.starts_at.words[0], 2099);
        assert_eq!(pet.extra, Some(0));
        let blob = pet.encode_blob().unwrap();
        let mut slice = blob.as_slice();
        assert_eq!(PetInfo::decode_blob(&mut slice, true).unwrap(), pet);
        assert!(slice.is_empty());
    }

    #[test]
    fn pet205_round_trips_r43a_capture_and_battle_say() {
        let captured = [0x5a, 0xa5, 0x69, 0xa5, 0x68, 0x5a, 0x96, 0xa5, 0x69];
        let decoded = PetSay205::decode(&captured).unwrap();
        assert_eq!(
            decoded,
            PetSay205 {
                in_battle: 0,
                slot: 0,
                pet_type: 1,
                say_action: 0xFFFF,
                say_index: 0,
            }
        );
        assert_eq!(decoded.encode().unwrap(), captured);

        let battle = PetSay205 {
            in_battle: 1,
            slot: 2,
            pet_type: 15,
            say_action: 4,
            say_index: 1,
        };
        assert_eq!(
            PetSay205::decode(&battle.encode().unwrap()).unwrap(),
            battle
        );
        assert!(PetSay205::decode(&[0x5a]).is_err());
        assert!(
            PetSay205::decode(&[0x58, 0xa5, 0x69, 0xa5, 0x68, 0x5a, 0x96, 0xa5, 0x69]).is_err()
        );
    }
}
