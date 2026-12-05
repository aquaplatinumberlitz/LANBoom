//! Separate CSquareStage packet bodies, from P465/P467.
use super::{Reader, Writer, decode_bytes, encode_bytes, invalid};
use crate::kr00967::{
    PetInfo, SlotAccessoryPacket, f4_shop_mypage::encode_memory_stream_raw_blob, text949x,
};
use std::io;

macro_rules! empty {
    ($name:ident, $opcode:literal) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name;
        impl $name {
            pub const OPCODE: u32 = $opcode;
            pub fn decode(body: &[u8]) -> io::Result<Self> {
                Reader::new(body)?.finish()?;
                Ok(Self)
            }
            pub fn encode(&self) -> io::Result<Vec<u8>> {
                Ok(Vec::new())
            }
        }
    };
}

empty!(PlazaEnter, 689);
empty!(PlazaLoad, 647);
empty!(PlazaLoaded, 648);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlazaConnect {
    Failed,
    Endpoint(PlazaEndpoint),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlazaEndpoint {
    pub selector: u8,
    pub aux: u32,
    pub ip_u32: u32,
    pub port_u16: u16,
}

impl PlazaConnect {
    pub const OPCODE: u32 = 535;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let value = if r.flag()? {
            Self::Endpoint(PlazaEndpoint {
                selector: r.u8()?,
                aux: r.u32()?,
                ip_u32: r.u32()?,
                port_u16: r.u16()?,
            })
        } else {
            Self::Failed
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.flag(&matches!(self, Self::Endpoint(_)))?;
        if let Self::Endpoint(ep) = self {
            w.u8(&ep.selector)?;
            w.u32(&ep.aux)?;
            w.u32(&ep.ip_u32)?;
            w.u16(&ep.port_u16)?;
        }
        w.finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
pub enum PlazaStage {
    Lobby = 11,
    Square = 20,
}

impl PlazaStage {
    pub const OPCODE: u32 = 103;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let value = match r.u16()? {
            11 => Self::Lobby,
            20 => Self::Square,
            _ => return Err(invalid()),
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u16(&(*self as u16))?;
        w.finish()
    }
}

social_record!(PlazaMap, 495, { map: text, theme: text, aux: u32 });
social_record!(PlazaActorLeave, 499, { square_slot: u16 });
social_record!(PlazaLeave, 690, { selector: u8, local_key: u32 });
social_record!(PlazaMove, 654, { slot: u16, action: u16, x: u16, y: u16 });
// C→S 653 (`0x1128BF0` → `0x14EBF10`) writes 8 raw little-endian bytes
// (`[u16 slot, u16 action, u16 x, u16 y]`), matching each 8-byte entry in S→C 500.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlazaPosition {
    pub actor_action: u32,
    pub coords: u32,
}

impl PlazaPosition {
    pub const OPCODE: u32 = 653;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let raw = decode_bytes(r.take(8)?)?;
        r.finish()?;
        Ok(Self {
            actor_action: u32::from_le_bytes(raw[..4].try_into().expect("four bytes")),
            coords: u32::from_le_bytes(raw[4..8].try_into().expect("four bytes")),
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut raw = [0u8; 8];
        raw[..4].copy_from_slice(&self.actor_action.to_le_bytes());
        raw[4..8].copy_from_slice(&self.coords.to_le_bytes());
        let mut w = Writer::default();
        w.extend(&encode_bytes(&raw)?)?;
        w.finish()
    }
}

impl From<PlazaPosition> for PlazaMove {
    fn from(position: PlazaPosition) -> Self {
        Self {
            slot: position.actor_action as u16,
            action: (position.actor_action >> 16) as u16,
            x: position.coords as u16,
            y: (position.coords >> 16) as u16,
        }
    }
}

social_record!(PlazaStateRequest, 655, { slot: u16, state: u8 });
social_record!(PlazaActorState, 502, { slot: u16, state: u8 });
social_record!(PlazaAction, 650, {
    slot: u16,
    seq: u32,
    tile_x: u8,
    tile_y: u8,
    bomb_range: u8,
    bomb_skin: u32,
    flags: u8,
});
social_record!(PlazaBubbleRequest, 652, { local_index: u8, message: text });
social_record!(PlazaPublicBubble, 505, { slot: u16, color: u32, message: text });
social_record!(PlazaPortalRequest, 664, { action: u32, to_area: u32 });

/// Decoded bytes of the outer memory stream, preserving its wrapper and
/// compression. Use `from_inner` for an uncompressed stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlazaBlob(Vec<u8>);

impl PlazaBlob {
    pub fn from_inner(inner: &[u8]) -> io::Result<Self> {
        let encoded = encode_memory_stream_raw_blob(inner)?;
        Self::read(&mut Reader::new(&encoded)?)
    }

    /// Encode the `UserSimpleInfo` inner stream read by `CSquareStage`
    /// `S->C 496/498` (`0x1132DFC -> 0xD2D310`) so `0x1134EC0` matches the local name.
    pub fn from_user_simple_info(name: &[u8], level: u16) -> io::Result<Self> {
        crate::kr00967::player::account_name(name)?;
        let mut inner = Vec::with_capacity(102 + name.len());
        inner.extend((name.len() as u32).to_le_bytes());
        inner.extend_from_slice(name);
        let mut tail = [0u8; 98];
        tail[11..13].copy_from_slice(&level.to_le_bytes());
        inner.extend_from_slice(&tail);
        Self::from_inner(&inner)
    }

    pub fn stream(&self) -> &[u8] {
        &self.0
    }

    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        let size = r.u32()? as usize;
        let stream = decode_bytes(r.take(size)?)?;
        if stream.len() < 6
            || stream[0] != 0x18
            || u32::from_le_bytes(stream[1..5].try_into().expect("four bytes")) as usize
                != stream.len() - 5
        {
            return Err(invalid());
        }
        Ok(Self(stream))
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        w.u32(&(self.0.len() as u32))?;
        w.extend(&encode_bytes(&self.0)?)
    }
}

fn read_accessories(r: &mut Reader<'_>) -> io::Result<SlotAccessoryPacket> {
    let start = r.0;
    r.take(2)?;
    let slots = usize::from(r.u8()?);
    r.take(slots * 3)?;
    let characters = usize::from(r.u8()?);
    r.take(characters * 12 + 2)?;
    let bombs = usize::try_from(r.u32()?).map_err(|_| invalid())?;
    r.take(bombs.checked_mul(12).ok_or_else(invalid)?)?;
    let avatars = usize::from(r.u8()?);
    r.take(avatars * 12 + 17)?;
    SlotAccessoryPacket::decode(&start[..start.len() - r.0.len()])
}

/// Shared entry of S→C 496 and 498. Pet is sent separately in 503.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlazaActor {
    pub square_slot: u16,
    pub player_id: u32,
    pub profile: PlazaBlob,
    pub character: u8,
    pub character_variant: u8,
    pub x: u16,
    pub y: u16,
    pub actor_state: u8,
    pub accessories: SlotAccessoryPacket,
    pub extra: PlazaBlob,
    pub lookup_key: u64,
    pub extensions: Vec<PlazaBlob>,
}

impl PlazaActor {
    pub const OPCODE: u32 = 498;

    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        let mut actor = Self {
            square_slot: r.u16()?,
            player_id: r.u32()?,
            profile: PlazaBlob::read(r)?,
            character: r.u8()?,
            character_variant: r.u8()?,
            x: r.u16()?,
            y: r.u16()?,
            actor_state: r.u8()?,
            accessories: read_accessories(r)?,
            extra: PlazaBlob::read(r)?,
            lookup_key: r.u64()?,
            extensions: Vec::new(),
        };
        let count = r.u32()? as usize;
        if count > r.0.len() / 10 {
            return Err(invalid());
        }
        for _ in 0..count {
            actor.extensions.push(PlazaBlob::read(r)?);
        }
        Ok(actor)
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        w.u16(&self.square_slot)?;
        w.u32(&self.player_id)?;
        self.profile.write(w)?;
        w.u8(&self.character)?;
        w.u8(&self.character_variant)?;
        w.u16(&self.x)?;
        w.u16(&self.y)?;
        w.u8(&self.actor_state)?;
        w.extend(&self.accessories.encode()?)?;
        self.extra.write(w)?;
        w.u64(&self.lookup_key)?;
        w.u32(&u32::try_from(self.extensions.len()).map_err(|_| invalid())?)?;
        for blob in &self.extensions {
            blob.write(w)?;
        }
        Ok(())
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let value = Self::read(&mut r)?;
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        self.write(&mut w)?;
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlazaActors(pub Vec<PlazaActor>);

impl PlazaActors {
    pub const OPCODE: u32 = 496;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let count = r.u16()?;
        let mut actors = Vec::new();
        for _ in 0..count {
            actors.push(PlazaActor::read(&mut r)?);
        }
        r.finish()?;
        Ok(Self(actors))
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u16(&u16::try_from(self.0.len()).map_err(|_| invalid())?)?;
        for actor in &self.0 {
            actor.write(&mut w)?;
        }
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlazaPetDelta {
    FeatureOff,
    Clear,
    Set(PetInfo),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlazaCosmetics {
    pub slot: u16,
    pub flags: u8,
    pub accessories: SlotAccessoryPacket,
    pub extra: PlazaBlob,
    pub pet: PlazaPetDelta,
}

impl PlazaCosmetics {
    pub const OPCODE: u32 = 503;

    pub fn decode(body: &[u8], pet_gate: bool, pet_extra: bool) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let slot = r.u16()?;
        let flags = r.u8()?;
        let accessories = read_accessories(&mut r)?;
        let extra = PlazaBlob::read(&mut r)?;
        let pet = if !pet_gate {
            PlazaPetDelta::FeatureOff
        } else if r.flag()? {
            PlazaPetDelta::Set(PetInfo::decode_blob(&mut r.0, pet_extra)?)
        } else {
            PlazaPetDelta::Clear
        };
        r.finish()?;
        Ok(Self {
            slot,
            flags,
            accessories,
            extra,
            pet,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u16(&self.slot)?;
        w.u8(&self.flags)?;
        w.extend(&self.accessories.encode()?)?;
        self.extra.write(&mut w)?;
        match &self.pet {
            PlazaPetDelta::FeatureOff => {}
            PlazaPetDelta::Clear => w.flag(&false)?,
            PlazaPetDelta::Set(pet) => {
                w.flag(&true)?;
                w.extend(&pet.encode_blob()?)?;
            }
        }
        w.finish()
    }
}

/// S→C 500 uses raw little-endian words per entry, unlike 654's primitives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlazaMovement {
    pub slot: i16,
    pub action: i16,
    pub x: i16,
    pub y: i16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlazaMovements(pub Vec<PlazaMovement>);

impl PlazaMovements {
    pub const OPCODE: u32 = 500;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let count = usize::from(r.u16()?);
        let entries = r.take(count * 8)?;
        r.finish()?;
        let mut movements = Vec::with_capacity(count);
        for entry in entries.as_chunks::<8>().0 {
            let entry = decode_bytes(entry)?;
            let word = |i| i16::from_le_bytes([entry[i], entry[i + 1]]);
            movements.push(PlazaMovement {
                slot: word(0),
                action: word(2),
                x: word(4),
                y: word(6),
            });
        }
        Ok(Self(movements))
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        w.u16(&u16::try_from(self.0.len()).map_err(|_| invalid())?)?;
        for entry in &self.0 {
            let mut raw = [0; 8];
            for (out, word) in raw.as_chunks_mut::<2>().0.iter_mut().zip([
                entry.slot,
                entry.action,
                entry.x,
                entry.y,
            ]) {
                out.copy_from_slice(&word.to_le_bytes());
            }
            w.extend(&encode_bytes(&raw)?)?;
        }
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlazaMotionOverride {
    pub motion: PlazaMove,
    pub actor_state: Option<u8>,
}

impl PlazaMotionOverride {
    pub const OPCODE: u32 = 501;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let motion = PlazaMove::decode(r.take(8)?)?;
        let actor_state = (r.u8()? != 0).then(|| r.u8()).transpose()?;
        r.finish()?;
        Ok(Self {
            motion,
            actor_state,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer(self.motion.encode()?);
        w.flag(&self.actor_state.is_some())?;
        if let Some(state) = self.actor_state {
            w.u8(&state)?;
        }
        w.finish()
    }
}

fn read_line(r: &mut Reader<'_>) -> io::Result<String> {
    let size = usize::from(r.u16()?);
    let bytes = decode_bytes(r.take(size)?)?;
    let line = text949x::decode(&bytes)?;
    if text949x::encode(&line)? != bytes {
        return Err(invalid());
    }
    Ok(line)
}

fn write_line(w: &mut Writer, value: &str) -> io::Result<()> {
    if value.len() > super::MAX_BODY * 3 {
        return Err(invalid());
    }
    let bytes = text949x::encode(value)?;
    w.u16(&u16::try_from(bytes.len()).map_err(|_| invalid())?)?;
    w.extend(&encode_bytes(&bytes)?)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlazaChat(pub String);

impl PlazaChat {
    pub const OPCODE: u32 = 18;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let value = Self(read_line(&mut r)?);
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        write_line(&mut w, &self.0)?;
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlazaChatLine {
    pub line: String,
    pub style: u8,
}

impl PlazaChatLine {
    pub const OPCODE: u32 = 28;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let value = Self {
            line: read_line(&mut r)?,
            style: r.u8()?,
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        write_line(&mut w, &self.line)?;
        w.u8(&self.style)?;
        w.finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlazaChatBubble {
    pub line: String,
    pub alternate_line: Option<String>,
    pub tint_flag: u8,
    pub aux: u8,
    pub force: u8,
}

impl PlazaChatBubble {
    pub const OPCODE: u32 = 421;

    pub fn decode(body: &[u8], marker_gate: bool) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let line = read_line(&mut r)?;
        let alternate_line = (marker_gate && line == "//")
            .then(|| read_line(&mut r))
            .transpose()?;
        let value = Self {
            line,
            alternate_line,
            tint_flag: r.u8()?,
            aux: r.u8()?,
            force: r.u8()?,
        };
        r.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut w = Writer::default();
        write_line(&mut w, &self.line)?;
        if let Some(alternate) = &self.alternate_line {
            if self.line != "//" {
                return Err(invalid());
            }
            write_line(&mut w, alternate)?;
        }
        w.u8(&self.tint_flag)?;
        w.u8(&self.aux)?;
        w.u8(&self.force)?;
        w.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plaza_blob_user_simple_info_matches_d2d310_stream_layout() {
        let blob = PlazaBlob::from_user_simple_info(b"CookieA", 2).unwrap();
        let stream = blob.stream();
        assert_eq!(stream.len(), 115);
        assert_eq!(stream[0], 0x18);
        assert_eq!(u32::from_le_bytes(stream[1..5].try_into().unwrap()), 110);
        let account_blob = crate::kr00967::user_simple_info_blob(b"CookieA", 2).unwrap();
        let expected_len =
            crate::read_uint(&account_blob[..4], crate::Width::U32).unwrap() as usize;
        let expected_stream =
            crate::kr00967::decode_bytes(&account_blob[4..4 + expected_len]).unwrap();
        assert_eq!(stream, expected_stream.as_slice());
        assert!(PlazaBlob::from_user_simple_info(b"", 1).is_err());
        assert!(PlazaBlob::from_user_simple_info(b"A", 1).is_err());
    }

    #[test]
    fn plaza_position_653_matches_0x1128bf0_raw_le_words() {
        let mut raw = [0u8; 8];
        raw[0..2].copy_from_slice(&1u16.to_le_bytes()); // slot = 1
        raw[2..4].copy_from_slice(&3u16.to_le_bytes()); // action = 3
        raw[4..6].copy_from_slice(&1780u16.to_le_bytes()); // x = 1780 (tx=44)
        raw[6..8].copy_from_slice(&700u16.to_le_bytes()); // y = 700 (ty=17)
        let wire = encode_bytes(&raw).unwrap();
        let pos = PlazaPosition::decode(&wire).unwrap();
        let mv: PlazaMove = pos.into();
        assert_eq!((mv.slot, mv.action, mv.x, mv.y), (1, 3, 1780, 700));
        assert_eq!(pos.encode().unwrap(), wire);
    }
}
