//! KR 00967 game-stage bodies (after the opcode), using the KR typed primitives.
//! Static layouts: #868/#884 (`docs/protocol/f2-special-mode-inround-wire-re.md`)
//! and #875 (`docs/protocol/f2-result175-and-score-banner-re.md`), IDB SHA-256
//! `6be15a1fccea0837ee95c50893345e9f13dc217b0fa570975b5c284f0d547fd1`.
//! Select codecs by direction and active component. They check wire shape;
//! round membership, effect semantics, and scoring authority belong to the caller.

pub use super::RebirthToGhost;
use super::{decode_bytes, encode_bytes, put, uint};
use crate::{FRAME_OVERHEAD, MAX_FRAME_LEN, Width};
use std::{io, num::NonZeroU8};

const MAX_BODY: usize = MAX_FRAME_LEN - FRAME_OVERHEAD;

fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn invalid_input(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, size: usize) -> io::Result<&'a [u8]> {
        let (field, remaining) = self
            .0
            .split_at_checked(size)
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        self.0 = remaining;
        Ok(field)
    }

    fn read<T: Field>(&mut self) -> io::Result<T> {
        T::read(self)
    }

    fn entries<T: Field>(&mut self, count: usize) -> io::Result<Vec<T>> {
        if count > self.0.len() / T::SIZE {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        (0..count).map(|_| self.read()).collect()
    }

    fn counted<C: Field + TryInto<usize>, T: Field>(&mut self) -> io::Result<Vec<T>> {
        let count = self
            .read::<C>()?
            .try_into()
            .map_err(|_| invalid_data("F2 count does not fit usize"))?;
        self.entries(count)
    }

    fn rest(&mut self) -> &'a [u8] {
        std::mem::take(&mut self.0)
    }
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn require_space(&self, len: usize) -> io::Result<()> {
        if len > MAX_BODY - self.0.len() {
            return Err(invalid_input("F2 body exceeds frame limit"));
        }
        Ok(())
    }

    fn bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.require_space(bytes.len())?;
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    fn write<T: Field>(&mut self, value: &T) -> io::Result<()> {
        value.write(self)
    }

    fn entries<T: Field>(&mut self, entries: &[T]) -> io::Result<()> {
        if entries.len() > (MAX_BODY - self.0.len()) / T::SIZE {
            return Err(invalid_input("F2 list exceeds frame limit"));
        }
        for entry in entries {
            self.write(entry)?;
        }
        Ok(())
    }

    fn counted<C: Field + TryFrom<usize>, T: Field>(&mut self, entries: &[T]) -> io::Result<()> {
        let count = C::try_from(entries.len())
            .map_err(|_| invalid_input("F2 list count exceeds wire width"))?;
        self.write(&count)?;
        self.entries(entries)
    }
}

// This trait is private; list element widths come only from the layouts below.
trait Field: Sized {
    const SIZE: usize;
    fn read(r: &mut Reader<'_>) -> io::Result<Self>;
    fn write(&self, w: &mut Writer) -> io::Result<()>;
}

macro_rules! uint_field {
    ($ty:ty, $width:ident) => {
        impl Field for $ty {
            const SIZE: usize = size_of::<Self>();

            fn read(r: &mut Reader<'_>) -> io::Result<Self> {
                Ok(uint(r.take(Self::SIZE)?, Width::$width)? as Self)
            }

            fn write(&self, w: &mut Writer) -> io::Result<()> {
                w.bytes(&put(u64::from(*self), Width::$width)?)
            }
        }
    };
}

uint_field!(u8, U8);
uint_field!(u16, U16);
uint_field!(u32, U32);

impl<T: Field + Copy + Default, const N: usize> Field for [T; N] {
    const SIZE: usize = T::SIZE * N;

    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        let mut values = [T::default(); N];
        for value in &mut values {
            *value = r.read()?;
        }
        Ok(values)
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        for value in self {
            w.write(value)?;
        }
        Ok(())
    }
}

macro_rules! write_fields {
    ($w:expr, $($value:expr),+ $(,)?) => {{
        $( $w.write($value)?; )+
        Ok(())
    }};
}

macro_rules! fixed_fields {
    ($(#[$attr:meta])* $name:ident { $($field:ident: $ty:ty),+ $(,)? }) => {
        $(#[$attr])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name {
            $(pub $field: $ty),+
        }

        impl Field for $name {
            const SIZE: usize = 0 $(+ <$ty as Field>::SIZE)+;

            fn read(r: &mut Reader<'_>) -> io::Result<Self> {
                Ok(Self { $($field: r.read()?),+ })
            }

            fn write(&self, w: &mut Writer) -> io::Result<()> {
                write_fields!(w, $(&self.$field),+)
            }
        }
    };
}

macro_rules! body_codec {
    ($name:ident, $opcode:literal, $read:expr, $write:expr) => {
        impl $name {
            pub const OPCODE: u32 = $opcode;

            pub fn decode(body: &[u8]) -> io::Result<Self> {
                if body.len() > MAX_BODY {
                    return Err(invalid_data("F2 body exceeds frame limit"));
                }
                let mut reader = Reader(body);
                let packet = ($read)(&mut reader)?;
                if !reader.0.is_empty() {
                    return Err(invalid_data("trailing bytes in F2 body"));
                }
                Ok(packet)
            }

            pub fn encode(&self) -> io::Result<Vec<u8>> {
                let mut writer = Writer::default();
                ($write)(self, &mut writer)?;
                Ok(writer.0)
            }
        }
    };
}

fixed_fields!(
    /// S→C 110 game-stage read at 0xE5E2C0, without the room-stage suffix.
    PackedState110 { slot: u8, packed_state: u32 }
);
body_codec!(PackedState110, 110, Field::read, Field::write);

fixed_fields!(
    /// Shared S→C 186 component update consumed by 0xDF3960.
    ComponentEvent186 { field_a: u8, field_b: u8, value: u32 }
);
body_codec!(ComponentEvent186, 186, Field::read, Field::write);

fixed_fields!(
    /// C→S 159 from the Hamster and Rabbit tick handlers.
    CatchTick159 { slot: u8 }
);
body_codec!(CatchTick159, 159, Field::read, Field::write);

fixed_fields!(
    /// S→C 182 in the Hamster component at 0x6619D0.
    HamsterSync182 { slot: u16, a: u16, b: u16, key: u16, value: u16 }
);
body_codec!(HamsterSync182, 182, Field::read, Field::write);

fixed_fields!(
    /// S→C 182 in the Rabbit component at 0xF5FC50. Its bool reader
    /// normalizes a nonzero flag; this codec preserves the original byte.
    RabbitSync182 { fields: HamsterSync182, flag: u8 }
);
body_codec!(RabbitSync182, 182, Field::read, Field::write);

fixed_fields!(GridValue {
    x: u8,
    y: u8,
    value: u32
});

/// Common subtypes of S→C Zombie 212 and Gumiho 357. State numbers below
/// identify client transitions and do not assign gameplay roles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoleSync {
    State3 {
        slot: u8,
    },
    State1 {
        slot_a: u8,
        slot_b: u8,
    },
    Timer {
        slot: u8,
        flag: u8,
    },
    Effect4 {
        value: u32,
        a: u8,
        b: u8,
    },
    Effect5 {
        value: u32,
        a: u8,
        b: u8,
    },
    Grid {
        slot: u8,
        /// The reader skips the list if there is no entity. A present
        /// zero count and an absent list are distinct on the wire.
        entries: Option<Vec<GridValue>>,
    },
    Callback {
        slot: u8,
    },
    Bonus {
        slot: u8,
        value: u32,
        /// Opaque encoded bytes passed to 0x136D410. Only presence and
        /// frame bounds can be checked until its layout is pinned.
        bonus_wire: Vec<u8>,
    },
}

impl RoleSync {
    fn read(subtype: u8, r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(match subtype {
            0 => Self::State3 { slot: r.read()? },
            2 => Self::State1 {
                slot_a: r.read()?,
                slot_b: r.read()?,
            },
            3 => Self::Timer {
                slot: r.read()?,
                flag: r.read()?,
            },
            4 => Self::Effect4 {
                value: r.read()?,
                a: r.read()?,
                b: r.read()?,
            },
            5 => Self::Effect5 {
                value: r.read()?,
                a: r.read()?,
                b: r.read()?,
            },
            6 => Self::Grid {
                slot: r.read()?,
                entries: (!r.0.is_empty())
                    .then(|| r.counted::<u8, _>())
                    .transpose()?,
            },
            7 => Self::Callback { slot: r.read()? },
            8 => Self::Bonus {
                slot: r.read()?,
                value: r.read()?,
                bonus_wire: nonempty(r.rest())?.to_vec(),
            },
            _ => return Err(invalid_data("unknown F2 role sync subtype")),
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        match self {
            Self::State3 { slot } => write_fields!(w, &0u8, slot),
            Self::State1 { slot_a, slot_b } => write_fields!(w, &2u8, slot_a, slot_b),
            Self::Timer { slot, flag } => write_fields!(w, &3u8, slot, flag),
            Self::Effect4 { value, a, b } => write_fields!(w, &4u8, value, a, b),
            Self::Effect5 { value, a, b } => write_fields!(w, &5u8, value, a, b),
            Self::Grid { slot, entries } => {
                w.write(&6u8)?;
                w.write(slot)?;
                if let Some(entries) = entries {
                    w.counted::<u8, _>(entries)?;
                }
                Ok(())
            }
            Self::Callback { slot } => write_fields!(w, &7u8, slot),
            Self::Bonus {
                slot,
                value,
                bonus_wire,
            } => {
                if bonus_wire.is_empty() {
                    return Err(invalid_input("F2 bonus tail is empty"));
                }
                w.write(&8u8)?;
                w.write(slot)?;
                w.write(value)?;
                w.bytes(bonus_wire)
            }
        }
    }
}

fn nonempty(bytes: &[u8]) -> io::Result<&[u8]> {
    if bytes.is_empty() {
        Err(io::ErrorKind::UnexpectedEof.into())
    } else {
        Ok(bytes)
    }
}

/// S→C Zombie component body, reader 0xFB1D00.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ZombieSync212 {
    Shared(RoleSync),
    State2 { slot: u8 },
}

body_codec!(ZombieSync212, 212, Self::read, Self::write);

impl ZombieSync212 {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        match r.read()? {
            1 => Ok(Self::State2 { slot: r.read()? }),
            subtype => Ok(Self::Shared(RoleSync::read(subtype, r)?)),
        }
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        match self {
            Self::Shared(shared) => shared.write(w),
            Self::State2 { slot } => write_fields!(w, &1u8, slot),
        }
    }
}

/// S→C Gumiho component body, reader 0x65CE70.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GumihoSync357 {
    Shared(RoleSync),
    State2 {
        slot: u8,
        /// Exact nonzero flag and the slot it enables; None emits flag zero.
        secondary: Option<(NonZeroU8, u8)>,
    },
    Subtype9 {
        slot: u8,
    },
}

body_codec!(GumihoSync357, 357, Self::read, Self::write);

impl GumihoSync357 {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        match r.read()? {
            1 => Ok(Self::State2 {
                slot: r.read()?,
                secondary: read_flagged(r)?,
            }),
            9 => Ok(Self::Subtype9 { slot: r.read()? }),
            subtype => Ok(Self::Shared(RoleSync::read(subtype, r)?)),
        }
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        match self {
            Self::Shared(shared) => shared.write(w),
            Self::State2 { slot, secondary } => {
                w.write(&1u8)?;
                w.write(slot)?;
                write_flagged(w, secondary)
            }
            Self::Subtype9 { slot } => write_fields!(w, &9u8, slot),
        }
    }
}

fn read_flagged<T: Field>(r: &mut Reader<'_>) -> io::Result<Option<(NonZeroU8, T)>> {
    NonZeroU8::new(r.read()?)
        .map(|flag| Ok((flag, r.read()?)))
        .transpose()
}

fn write_flagged<T: Field>(w: &mut Writer, value: &Option<(NonZeroU8, T)>) -> io::Result<()> {
    match value {
        Some((flag, value)) => write_fields!(w, &flag.get(), value),
        None => w.write(&0u8),
    }
}

fixed_fields!(RoleCommandEntry {
    a: u8,
    b: u8,
    value: u32,
    tail: u16
});

/// Shared C→S layouts of Zombie 182 and Gumiho 236.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoleCommand {
    Kind0 {
        a: u8,
        b: u8,
    },
    Kind2 {
        slot: u8,
        table_a: u8,
        table_b: u8,
    },
    Kind3 {
        slot: u8,
        table_a: u8,
        table_b: u8,
    },
    Kind4 {
        slot: u8,
        entries: Vec<RoleCommandEntry>,
    },
    Kind5 {
        slot: u8,
    },
}

impl RoleCommand {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(match r.read::<u8>()? {
            0 => Self::Kind0 {
                a: r.read()?,
                b: r.read()?,
            },
            2 => Self::Kind2 {
                slot: r.read()?,
                table_a: r.read()?,
                table_b: r.read()?,
            },
            3 => Self::Kind3 {
                slot: r.read()?,
                table_a: r.read()?,
                table_b: r.read()?,
            },
            4 => Self::Kind4 {
                slot: r.read()?,
                entries: r.counted::<u8, _>()?,
            },
            5 => Self::Kind5 { slot: r.read()? },
            _ => return Err(invalid_data("unknown F2 role command kind")),
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        match self {
            Self::Kind0 { a, b } => write_fields!(w, &0u8, a, b),
            Self::Kind2 {
                slot,
                table_a,
                table_b,
            } => write_fields!(w, &2u8, slot, table_a, table_b),
            Self::Kind3 {
                slot,
                table_a,
                table_b,
            } => write_fields!(w, &3u8, slot, table_a, table_b),
            Self::Kind4 { slot, entries } => {
                w.write(&4u8)?;
                w.write(slot)?;
                w.counted::<u8, _>(entries)
            }
            Self::Kind5 { slot } => write_fields!(w, &5u8, slot),
        }
    }
}

/// C→S Zombie command. This is separate from the S→C catch modes' 182.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZombieCommand182(pub RoleCommand);
body_codec!(
    ZombieCommand182,
    182,
    |r| RoleCommand::read(r).map(Self),
    |msg: &Self, w| msg.0.write(w)
);

/// C→S Gumiho command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GumihoCommand236(pub RoleCommand);
body_codec!(
    GumihoCommand236,
    236,
    |r| RoleCommand::read(r).map(Self),
    |msg: &Self, w| msg.0.write(w)
);

fixed_fields!(ColoringTile {
    key: u16,
    x: u16,
    y: u16,
    color_a: u8,
    color_b: u8
});

/// S→C Coloring component body, reader 0x639280.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColoringSync351 {
    Token(u16),
    Tile {
        tile: ColoringTile,
        values: [u32; 2],
    },
    Coordinates {
        a: u32,
        b: u32,
        tiles: Vec<[u32; 2]>,
    },
    Counts([u32; 2]),
    Tiles(Vec<ColoringTile>),
    Effect {
        slot: u8,
        value: u32,
    },
    Timer {
        slot: u8,
        stamp: u32,
        duration: u32,
    },
}

body_codec!(ColoringSync351, 351, Self::read, Self::write);

impl ColoringSync351 {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(match r.read::<u16>()? {
            1 => Self::Token(r.read()?),
            2 => Self::Tile {
                tile: r.read()?,
                values: r.read()?,
            },
            3 => Self::Coordinates {
                a: r.read()?,
                b: r.read()?,
                tiles: r.counted::<u32, _>()?,
            },
            4 => Self::Counts(r.read()?),
            5 => Self::Tiles(r.counted::<u16, _>()?),
            6 => Self::Effect {
                slot: r.read()?,
                value: r.read()?,
            },
            7 => Self::Timer {
                slot: r.read()?,
                stamp: r.read()?,
                duration: r.read()?,
            },
            _ => return Err(invalid_data("unknown Coloring 351 subtype")),
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        match self {
            Self::Token(token) => write_fields!(w, &1u16, token),
            Self::Tile { tile, values } => write_fields!(w, &2u16, tile, values),
            Self::Coordinates { a, b, tiles } => {
                w.write(&3u16)?;
                w.write(a)?;
                w.write(b)?;
                w.counted::<u32, _>(tiles)
            }
            Self::Counts(counts) => write_fields!(w, &4u16, counts),
            Self::Tiles(tiles) => {
                w.write(&5u16)?;
                w.counted::<u16, _>(tiles)
            }
            Self::Effect { slot, value } => write_fields!(w, &6u16, slot, value),
            Self::Timer {
                slot,
                stamp,
                duration,
            } => write_fields!(w, &7u16, slot, stamp, duration),
        }
    }
}

/// C→S Coloring replies at 0x639350 and 0x6383F0. S→C 229 is unrelated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColoringCommand229 {
    Position { token: u16, x: u16, y: u16 },
    Values([u32; 4]),
}

body_codec!(ColoringCommand229, 229, Self::read, Self::write);

impl ColoringCommand229 {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(match r.read::<u16>()? {
            1 => Self::Position {
                token: r.read()?,
                x: r.read()?,
                y: r.read()?,
            },
            2 => Self::Values(r.read()?),
            _ => return Err(invalid_data("unknown Coloring 229 kind")),
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        match self {
            Self::Position { token, x, y } => write_fields!(w, &1u16, token, x, y),
            Self::Values(values) => write_fields!(w, &2u16, values),
        }
    }
}

/// S→C SuperFighter sync at 0xFCE1C0, shared by both component classes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SuperFighterSync659 {
    Command2 {
        entity: u32,
    },
    Command21100 {
        entity: u32,
    },
    Command21200 {
        entity: u32,
    },
    Command21400 {
        token: u32,
        pairs: [[u8; 2]; 5],
    },
    /// The up to ten entries in this branch come from a local container.
    Command21500 {
        token: u32,
    },
}

body_codec!(SuperFighterSync659, 659, Self::read, Self::write);

impl SuperFighterSync659 {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(match r.read::<u32>()? {
            2 => Self::Command2 { entity: r.read()? },
            21100 => Self::Command21100 { entity: r.read()? },
            21200 => Self::Command21200 { entity: r.read()? },
            21400 => Self::Command21400 {
                token: r.read()?,
                pairs: r.read()?,
            },
            21500 => Self::Command21500 { token: r.read()? },
            _ => return Err(invalid_data("unknown SuperFighter 659 command")),
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        match self {
            Self::Command2 { entity } => write_fields!(w, &2u32, entity),
            Self::Command21100 { entity } => write_fields!(w, &21100u32, entity),
            Self::Command21200 { entity } => write_fields!(w, &21200u32, entity),
            Self::Command21400 { token, pairs } => write_fields!(w, &21400u32, token, pairs),
            Self::Command21500 { token } => write_fields!(w, &21500u32, token),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum SuperFighterReportKind {
    Kind1 = 1,
    Kind2 = 2,
}

/// C→S SuperFighter report at 0xFCE820/0xFCE950. Pairs run to the end
/// of the body; list_value is preserved separately from the pair count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuperFighterReport256 {
    pub kind: SuperFighterReportKind,
    pub token_low_byte: u8,
    pub list_value: u32,
    pub pairs: Vec<[u32; 2]>,
}

body_codec!(SuperFighterReport256, 256, Self::read, Self::write);

impl SuperFighterReport256 {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        let kind = match r.read::<u8>()? {
            1 => SuperFighterReportKind::Kind1,
            2 => SuperFighterReportKind::Kind2,
            _ => return Err(invalid_data("unknown SuperFighter 256 kind")),
        };
        let token_low_byte = r.read()?;
        let list_value = r.read()?;
        let pair_size = <[u32; 2] as Field>::SIZE;
        if !r.0.len().is_multiple_of(pair_size) {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(Self {
            kind,
            token_low_byte,
            list_value,
            pairs: r.entries(r.0.len() / pair_size)?,
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        w.write(&(self.kind as u8))?;
        w.write(&self.token_low_byte)?;
        w.write(&self.list_value)?;
        w.entries(&self.pairs)
    }
}

/// S→C CAPong component body, reader 0x6A42D0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CapongSync353 {
    List(Vec<u16>),
    Scores([u32; 2]),
    PositionRequest(u32),
    BoxTile {
        coord_a: u16,
        coord_b: u16,
        a: u32,
        b: u32,
    },
    ObjectValue {
        object_index: u32,
        value: u32,
    },
    ObjectPositionRequest {
        a: u32,
        b: u32,
        flag: u8,
    },
    ObjectPosition {
        object_index: u32,
        coord_a: u32,
        coord_b: u32,
        flag: u8,
    },
    TargetTile {
        x: u32,
        y: u32,
    },
    MapValue(u32),
}

body_codec!(CapongSync353, 353, Self::read, Self::write);

impl CapongSync353 {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(match r.read::<u16>()? {
            0 => Self::List(r.counted::<u16, _>()?),
            1 => Self::Scores(r.read()?),
            2 => Self::PositionRequest(r.read()?),
            4 => Self::BoxTile {
                coord_a: r.read()?,
                coord_b: r.read()?,
                a: r.read()?,
                b: r.read()?,
            },
            5 => Self::ObjectValue {
                object_index: r.read()?,
                value: r.read()?,
            },
            6 => Self::ObjectPositionRequest {
                a: r.read()?,
                b: r.read()?,
                flag: r.read()?,
            },
            7 => Self::ObjectPosition {
                object_index: r.read()?,
                coord_a: r.read()?,
                coord_b: r.read()?,
                flag: r.read()?,
            },
            8 => Self::TargetTile {
                x: r.read()?,
                y: r.read()?,
            },
            9 => Self::MapValue(r.read()?),
            _ => return Err(invalid_data("unknown CAPong 353 subtype")),
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        match self {
            Self::List(entries) => {
                w.write(&0u16)?;
                w.counted::<u16, _>(entries)
            }
            Self::Scores(scores) => write_fields!(w, &1u16, scores),
            Self::PositionRequest(value) => write_fields!(w, &2u16, value),
            Self::BoxTile {
                coord_a,
                coord_b,
                a,
                b,
            } => {
                write_fields!(w, &4u16, coord_a, coord_b, a, b)
            }
            Self::ObjectValue {
                object_index,
                value,
            } => {
                write_fields!(w, &5u16, object_index, value)
            }
            Self::ObjectPositionRequest { a, b, flag } => write_fields!(w, &6u16, a, b, flag),
            Self::ObjectPosition {
                object_index,
                coord_a,
                coord_b,
                flag,
            } => {
                write_fields!(w, &7u16, object_index, coord_a, coord_b, flag)
            }
            Self::TargetTile { x, y } => write_fields!(w, &8u16, x, y),
            Self::MapValue(value) => write_fields!(w, &9u16, value),
        }
    }
}

/// C→S CAPong position replies at 0x6A46A0 and 0x6A4760.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapongCommand231 {
    Position {
        value: u32,
        x: u16,
        y: u16,
    },
    ObjectPosition {
        a: u32,
        b: u32,
        x: u16,
        y: u16,
        flag: u8,
    },
}

body_codec!(CapongCommand231, 231, Self::read, Self::write);

impl CapongCommand231 {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(match r.read::<u16>()? {
            2 => Self::Position {
                value: r.read()?,
                x: r.read()?,
                y: r.read()?,
            },
            3 => Self::ObjectPosition {
                a: r.read()?,
                b: r.read()?,
                x: r.read()?,
                y: r.read()?,
                flag: r.read()?,
            },
            _ => return Err(invalid_data("unknown CAPong 231 kind")),
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        match self {
            Self::Position { value, x, y } => write_fields!(w, &2u16, value, x, y),
            Self::ObjectPosition { a, b, x, y, flag } => write_fields!(w, &3u16, a, b, x, y, flag),
        }
    }
}

/// S→C 175 blob envelope at 0xE5F610 (reader +92).
/// The result context, rows and mode-specific scores are opaque here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Result175 {
    /// Serialized blob after removing the outer length and KR chunk encoding;
    /// any inner serialization/compression header is still present.
    pub serialized_blob: Vec<u8>,
}

body_codec!(Result175, 175, Self::read, Self::write);

impl Result175 {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        let len = usize::try_from(r.read::<u32>()?)
            .map_err(|_| invalid_data("175 blob length does not fit usize"))?;
        if len > MAX_BODY - u32::SIZE {
            return Err(invalid_data("175 blob exceeds frame limit"));
        }
        Ok(Self {
            serialized_blob: decode_bytes(nonempty(r.take(len)?)?)?,
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        if self.serialized_blob.is_empty() {
            return Err(invalid_input("175 blob is empty"));
        }
        w.write(
            &u32::try_from(self.serialized_blob.len())
                .map_err(|_| invalid_input("175 blob exceeds wire width"))?,
        )?;
        w.require_space(self.serialized_blob.len())?;
        w.bytes(&encode_bytes(&self.serialized_blob)?)
    }
}

/// S→C 180 normal return control at 0xE64950. The 0xE72490 special
/// path depends on client context; roster-bearing bodies are outside
/// this codec because #875 does not pin their wire layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Return180 {
    pub control: u8,
    pub policy: u8,
    /// Exact nonzero byte at +2 and opaque mode u32 at +3.
    /// None emits the three-byte control with flag zero.
    pub mode: Option<(NonZeroU8, u32)>,
}

body_codec!(Return180, 180, Self::read, Self::write);

impl Return180 {
    fn read(r: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            control: r.read()?,
            policy: r.read()?,
            mode: read_flagged(r)?,
        })
    }

    fn write(&self, w: &mut Writer) -> io::Result<()> {
        w.write(&self.control)?;
        w.write(&self.policy)?;
        write_flagged(w, &self.mode)
    }
}
