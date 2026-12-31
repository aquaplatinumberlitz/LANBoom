//! Measured zero-profile106 transformation, preserving opaque fields.
//! CP018/020/026/199 layout and Python four_player_profile reference.
use super::{decode_bytes, encode_bytes};
use crate::{Width, read_uint, write_uint};
use std::io;

fn uint(data: &[u8], width: Width) -> io::Result<u64> {
    read_uint(data, width).map_err(io::Error::other)
}
fn put(value: u64, width: Width) -> io::Result<Vec<u8>> {
    write_uint(value, width).map_err(io::Error::other)
}

const DEFAULT_EMPTY_ACCESSORY_28: [u8; 28] = [
    0xa5, 0x69, // u16(0) skipped
    0x5a, // u8 vec_a_count = 0
    0x5a, // u8 vec_b_count = 0
    0xa5, 0x5a, // u8 key = 0xFF, u8 aux = 0
    0x96, 0xca, 0x53, 0x95, // u32 bomb_count = 0
    0x5a, // u8 vec_c_count = 0
    0x96, 0xca, 0x53, 0x95, 0x96, 0xca, 0x53, 0x95, // 2*u32(0) (sub_844650)
    0x5a, 0x96, 0xca, 0x53, 0x95, 0xa5, 0x69, 0xa5,
    0x69, // u8(0), u32(0), u16(0), u16(0) (sub_826E60)
];

const MAX_SLOT_DECOS: usize = 9;
const MAX_CHAR_DECOS: usize = 9;
const MAX_BOMB_DECOS: usize = 8;
const MAX_AVATAR_DECOS: usize = 16;
const MAX_PLAYER106_ACCESSORY_BODY: usize = 2048;

/// Decoded `CSlotAccessoryPacket` tail (`0x00AE3950`) embedded at suffix bytes
/// `[29..]` of `S->C 106` (`CSetPlayerPacket`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotAccessoryPacket {
    /// `vector_a`: `(slot_idx [0..=8], deco_id)` -> `Slot/Slot%02d_%04d` (`0x00B98CF0`).
    pub slot_decos: Vec<(u8, u16)>,
    /// `vector_b`: `(char_variant [u32::MAX = universal], slot_idx [0..=8], deco_id)`
    /// -> `CharDeco/CharDeco_%c%04d` or `CharDeco/C%02d_CharDeco_%c%04d` (`0x00B6A810`).
    pub char_decos: Vec<(u32, u32, u32)>,
    /// `key` (`0xFF` = none) and `aux` (`0` = default).
    pub key: u8,
    pub aux: u8,
    /// `bombs`: `(bomb_id, expl_id, unk)` -> `BombDeco/Bomb%03d` (`0x00B368B0`),
    /// `BombExplosion/BombExplosion%03d` (`0x00B36D00`).
    pub bomb_decos: Vec<(u32, u32, u32)>,
    /// `vector_c`: `(char_id, slot_idx, deco_id)` -> `AvatarDeco/A%02d_%2d_%04d` (`0x00B34030`).
    pub avatar_decos: Vec<(u32, u32, u32)>,
}

impl Default for SlotAccessoryPacket {
    fn default() -> Self {
        Self {
            slot_decos: Vec::new(),
            char_decos: Vec::new(),
            key: 0xFF,
            aux: 0,
            bomb_decos: Vec::new(),
            avatar_decos: Vec::new(),
        }
    }
}

impl SlotAccessoryPacket {
    /// Returns `true` when all cosmetic vectors are empty and `(key, aux)` equal defaults.
    pub fn is_empty(&self) -> bool {
        self.slot_decos.is_empty()
            && self.char_decos.is_empty()
            && self.bomb_decos.is_empty()
            && self.avatar_decos.is_empty()
            && self.key == 0xFF
            && self.aux == 0
    }

    /// Encode this packet in the exact wire order consumed by `CSlotAccessoryPacket::read` (`0x00AE3950`).
    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.slot_decos.len() > MAX_SLOT_DECOS
            || self.char_decos.len() > MAX_CHAR_DECOS
            || self.bomb_decos.len() > MAX_BOMB_DECOS
            || self.avatar_decos.len() > MAX_AVATAR_DECOS
        {
            return Err(io::Error::other("accessory vector exceeds capacity"));
        }
        for &(slot_idx, _) in &self.slot_decos {
            if slot_idx > 8 {
                return Err(io::Error::other("slot deco index out of range"));
            }
        }
        for &(variant, slot_idx, _) in &self.char_decos {
            let valid_variant = variant == u32::MAX || variant == u32::MAX - 1 || variant < 8;
            if !valid_variant || slot_idx > 8 {
                return Err(io::Error::other("char deco variant or slot out of range"));
            }
        }

        let mut out = Vec::with_capacity(28);
        out.extend(put(0, Width::U16)?);
        out.extend(put(self.slot_decos.len() as u64, Width::U8)?);
        for &(slot_idx, deco_id) in &self.slot_decos {
            out.extend(put(u64::from(slot_idx), Width::U8)?);
            out.extend(put(u64::from(deco_id), Width::U16)?);
        }
        out.extend(put(self.char_decos.len() as u64, Width::U8)?);
        for &(variant, slot_idx, deco_id) in &self.char_decos {
            out.extend(put(u64::from(variant), Width::U32)?);
            out.extend(put(u64::from(slot_idx), Width::U32)?);
            out.extend(put(u64::from(deco_id), Width::U32)?);
        }
        out.extend(put(u64::from(self.key), Width::U8)?);
        out.extend(put(u64::from(self.aux), Width::U8)?);
        out.extend(put(self.bomb_decos.len() as u64, Width::U32)?);
        for &(bomb_id, expl_id, unk) in &self.bomb_decos {
            out.extend(put(u64::from(bomb_id), Width::U32)?);
            out.extend(put(u64::from(expl_id), Width::U32)?);
            out.extend(put(u64::from(unk), Width::U32)?);
        }
        out.extend(put(self.avatar_decos.len() as u64, Width::U8)?);
        for &(char_id, slot_idx, deco_id) in &self.avatar_decos {
            out.extend(put(u64::from(char_id), Width::U32)?);
            out.extend(put(u64::from(slot_idx), Width::U32)?);
            out.extend(put(u64::from(deco_id), Width::U32)?);
        }
        out.extend_from_slice(&DEFAULT_EMPTY_ACCESSORY_28[11..]);
        Ok(out)
    }

    /// Strictly decode and validate an encoded `CSlotAccessoryPacket` slice.
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let mut offset = 0usize;
        let take = |bytes: &[u8], offset: &mut usize, width: Width| -> io::Result<u64> {
            let len = match width {
                Width::U8 => 1,
                Width::U16 => 2,
                Width::U32 => 4,
                Width::U64 => 8,
            };
            let slice = bytes
                .get(*offset..*offset + len)
                .ok_or_else(|| io::Error::other("truncated accessory packet"))?;
            *offset += len;
            uint(slice, width)
        };

        let _skip = take(bytes, &mut offset, Width::U16)?;
        let vec_a_count = take(bytes, &mut offset, Width::U8)? as usize;
        if vec_a_count > MAX_SLOT_DECOS {
            return Err(io::Error::other("slot deco count exceeds capacity"));
        }
        let mut slot_decos = Vec::with_capacity(vec_a_count);
        for _ in 0..vec_a_count {
            let slot_idx = take(bytes, &mut offset, Width::U8)? as u8;
            if slot_idx > 8 {
                return Err(io::Error::other("slot deco index out of range"));
            }
            let deco_id = take(bytes, &mut offset, Width::U16)? as u16;
            slot_decos.push((slot_idx, deco_id));
        }

        let vec_b_count = take(bytes, &mut offset, Width::U8)? as usize;
        if vec_b_count > MAX_CHAR_DECOS {
            return Err(io::Error::other("char deco count exceeds capacity"));
        }
        let mut char_decos = Vec::with_capacity(vec_b_count);
        for _ in 0..vec_b_count {
            let variant = take(bytes, &mut offset, Width::U32)? as u32;
            let slot_idx = take(bytes, &mut offset, Width::U32)? as u32;
            let deco_id = take(bytes, &mut offset, Width::U32)? as u32;
            let valid_variant = variant == u32::MAX || variant == u32::MAX - 1 || variant < 8;
            if !valid_variant || slot_idx > 8 {
                return Err(io::Error::other("char deco variant or slot out of range"));
            }
            char_decos.push((variant, slot_idx, deco_id));
        }

        let key = take(bytes, &mut offset, Width::U8)? as u8;
        let aux = take(bytes, &mut offset, Width::U8)? as u8;

        let bomb_count = take(bytes, &mut offset, Width::U32)? as usize;
        if bomb_count > MAX_BOMB_DECOS {
            return Err(io::Error::other("bomb deco count exceeds capacity"));
        }
        let mut bomb_decos = Vec::with_capacity(bomb_count);
        for _ in 0..bomb_count {
            let bomb_id = take(bytes, &mut offset, Width::U32)? as u32;
            let expl_id = take(bytes, &mut offset, Width::U32)? as u32;
            let unk = take(bytes, &mut offset, Width::U32)? as u32;
            bomb_decos.push((bomb_id, expl_id, unk));
        }

        let vec_c_count = take(bytes, &mut offset, Width::U8)? as usize;
        if vec_c_count > MAX_AVATAR_DECOS {
            return Err(io::Error::other("avatar deco count exceeds capacity"));
        }
        let mut avatar_decos = Vec::with_capacity(vec_c_count);
        for _ in 0..vec_c_count {
            let char_id = take(bytes, &mut offset, Width::U32)? as u32;
            let slot_idx = take(bytes, &mut offset, Width::U32)? as u32;
            let deco_id = take(bytes, &mut offset, Width::U32)? as u32;
            avatar_decos.push((char_id, slot_idx, deco_id));
        }

        if bytes.get(offset..) != Some(&DEFAULT_EMPTY_ACCESSORY_28[11..]) {
            return Err(io::Error::other("invalid accessory footer"));
        }
        Ok(Self {
            slot_decos,
            char_decos,
            key,
            aux,
            bomb_decos,
            avatar_decos,
        })
    }

    /// Deterministically project canonical catalog SKU strings (`tools/kr_f4_catalog_export.py`)
    /// into wire fields for room admission, safely ignoring unknown SKUs.
    pub fn from_equipped_skus<'a>(skus: impl IntoIterator<Item = &'a str>) -> Self {
        let mut out = Self::default();
        for sku in skus {
            if let Some(rest) = sku.strip_prefix("decoration.CharTE.BombDeco.Bomb")
                && let Ok(bomb_id) = rest.parse::<u32>()
                && bomb_id > 0
                && !out.bomb_decos.iter().any(|&(b, _, _)| b == bomb_id)
                && out.bomb_decos.len() < MAX_BOMB_DECOS
            {
                out.bomb_decos.push((bomb_id, 0, 0));
            } else if let Some(rest) = sku.strip_prefix("decoration.CharTE.CharDeco.")
                && let Some((variant, slot_idx, deco_id)) = parse_char_deco_leaf(rest)
                && !out.char_decos.contains(&(variant, slot_idx, deco_id))
                && out.char_decos.len() < MAX_CHAR_DECOS
            {
                out.char_decos.push((variant, slot_idx, deco_id));
            } else if let Some(rest) = sku.strip_prefix("decoration.EmoTE.Slot.Slot")
                && let Some((slot_str, id_str)) = rest.split_once('_')
                && let (Ok(slot_idx), Ok(deco_id)) = (slot_str.parse::<u8>(), id_str.parse::<u16>())
                && slot_idx <= 8
                && deco_id > 0
                && !out.slot_decos.contains(&(slot_idx, deco_id))
                && out.slot_decos.len() < MAX_SLOT_DECOS
            {
                out.slot_decos.push((slot_idx, deco_id));
            } else if let Some(rest) = sku.strip_prefix("decoration.CharTE.AvatarDeco.A")
                && let Some((char_str, tail)) = rest.split_once('_')
                && let Some((slot_str, id_str)) = tail.split_once('_')
                && let (Ok(char_id), Ok(slot_idx), Ok(deco_id)) = (
                    char_str.parse::<u32>(),
                    slot_str.parse::<u32>(),
                    id_str.parse::<u32>(),
                )
                && deco_id > 0
                && !out.avatar_decos.contains(&(char_id, slot_idx, deco_id))
                && out.avatar_decos.len() < MAX_AVATAR_DECOS
            {
                out.avatar_decos.push((char_id, slot_idx, deco_id));
            }
        }
        out
    }
}

fn parse_char_deco_leaf(leaf: &str) -> Option<(u32, u32, u32)> {
    let parse_letter_digits = |tail: &str| -> Option<(u32, u32)> {
        let mut bytes = tail.bytes();
        let letter = bytes.next()?;
        if !(b'A'..=b'I').contains(&letter) {
            return None;
        }
        let slot_idx = u32::from(letter - b'A');
        let deco_id = tail[1..].parse::<u32>().ok()?;
        Some((slot_idx, deco_id))
    };
    if let Some(tail) = leaf.strip_prefix("CharDeco_") {
        let (slot_idx, deco_id) = parse_letter_digits(tail)?;
        return Some((u32::MAX, slot_idx, deco_id));
    }
    if let Some(after_c) = leaf.strip_prefix('C')
        && let Some((var_str, tail)) = after_c.split_once("_CharDeco_")
        && let Ok(variant) = var_str.parse::<u32>()
        && variant < 8
    {
        let (slot_idx, deco_id) = parse_letter_digits(tail)?;
        return Some((variant, slot_idx, deco_id));
    }
    None
}

/// Retain the opaque prefix/suffix from one pinned106. The measured profile
/// branch has a name and 98 zero bytes; both106 names must agree. No optional
/// accessory/profile branch is inferred or silently projected.
pub struct PlayerTemplate {
    prefix: Vec<u8>,
    before_outer_name: Vec<u8>,
    suffix: Vec<u8>,
}
impl PlayerTemplate {
    /// Live rooms without a paired seat must not inherit the capture's partner.
    /// KR 00967 AE3536 → D5F810: values below 16 select an occupied seat.
    pub fn without_room_partner(mut self) -> Self {
        self.before_outer_name[0] = 0xa5; // encoded u8(255)
        self
    }

    pub fn parse(body: &[u8]) -> io::Result<Self> {
        Self::parse_name_branch(body, false)
    }
    /// Candidate general account projection. The zero-profile layout remains
    /// fixed; variable names need their own native acceptance before serving.
    pub fn parse_account(body: &[u8]) -> io::Result<Self> {
        Self::parse_name_branch(body, true)
    }
    fn parse_name_branch(body: &[u8], account: bool) -> io::Result<Self> {
        if !(if account {
            (196..=220).contains(&body.len())
        } else {
            [200, 204].contains(&body.len())
        }) {
            return Err(io::Error::other("unsupported player106 template size"));
        }
        Self::parse_with_length_rule(body, account, false)
    }
    fn parse_with_length_rule(
        body: &[u8],
        account: bool,
        allow_variable_suffix: bool,
    ) -> io::Result<Self> {
        if body.len() < 25 {
            return Err(io::Error::other("unsupported player106 template size"));
        }
        let size = uint(&body[16..20], Width::U32)? as usize;
        if !(if account {
            (111..=123).contains(&size)
        } else {
            matches!(size, 113 | 115)
        }) || 25 + size > body.len()
        {
            return Err(io::Error::other("unsupported player106 profile size"));
        }
        let stream = decode_bytes(&body[20..20 + size])?;
        if stream[0] != 0x18
            || u32::from_le_bytes(stream[1..5].try_into().expect("bounded profile")) as usize
                != size - 5
            || stream[5] != 0
        {
            return Err(io::Error::other("unsupported player106 envelope"));
        }
        let length =
            u32::from_le_bytes(stream[6..10].try_into().expect("bounded profile")) as usize;
        let expected_len = 190 + 2 * length;
        let valid_total_len = if allow_variable_suffix {
            body.len() >= expected_len && body.len() <= MAX_PLAYER106_ACCESSORY_BODY
        } else {
            body.len() == expected_len
        };
        let tail98 = &stream[10 + length..];
        let valid_profile_tail = if allow_variable_suffix {
            tail98.len() == 98
                && tail98[..11] == [0; 11]
                && tail98[13..17] == [0; 4]
                && tail98[21..] == [0; 77]
        } else {
            tail98 == [0; 98]
        };
        if !(if account {
            (3..=15).contains(&length)
        } else {
            matches!(length, 5 | 7)
        }) || size != 108 + length
            || !valid_profile_tail
            || !valid_total_len
        {
            return Err(io::Error::other("unsupported player106 zero-profile"));
        }
        let tail = &body[20 + size..];
        let outer = uint(&tail[3..5], Width::U16)? as usize;
        if outer != length
            || tail.len() < 5 + outer
            || decode_bytes(&tail[5..5 + outer])? != stream[10..10 + length]
        {
            return Err(io::Error::other("player106 names disagree"));
        }
        if account {
            account_name(&stream[10..10 + length])?;
        }
        Ok(Self {
            prefix: body[..16].to_vec(),
            before_outer_name: tail[..3].to_vec(),
            suffix: tail[5 + outer..].to_vec(),
        })
    }
    pub fn project(&self, identity: u32, name: &[u8]) -> io::Result<Vec<u8>> {
        if identity == 0
            || !matches!(name.len(), 5 | 7)
            || !name.is_ascii()
            || name.iter().any(|c| !(32..=126).contains(c))
        {
            return Err(io::Error::other("unsupported player106 identity/name"));
        }
        self.project_name(identity, name, None, None, 0, 0)
    }
    pub fn project_account(&self, identity: u32, name: &[u8]) -> io::Result<Vec<u8>> {
        account_name(name)?;
        if identity == 0 {
            return Err(io::Error::other("zero account wire identity"));
        }
        self.project_name(identity, name, None, None, 0, 0)
    }
    /// Project an account with optional `CSlotAccessoryPacket` cosmetics. When `accessories.is_empty()`,
    /// output is 100% byte-identical to `project_account`.
    pub fn project_account_with_accessories(
        &self,
        identity: u32,
        name: &[u8],
        accessories: &SlotAccessoryPacket,
    ) -> io::Result<Vec<u8>> {
        self.project_account_with_cosmetics(identity, name, accessories, None)
    }
    /// Project an account with optional `CSlotAccessoryPacket` cosmetics and optional `PetInfo`.
    /// Output is 100% byte-identical to `project_account` when both are empty/absent.
    /// True iff this `S->C 106` template carries the measured 57-byte `0x5a` +
    /// `DEFAULT_EMPTY_ACCESSORY_28` profile suffix capable of projecting `PetInfo`
    /// and `CSlotAccessoryPacket` cosmetics.
    pub fn supports_cosmetics(&self) -> bool {
        self.suffix.len() == 57
            && self.suffix[12] == 0x5a
            && self.suffix[29..] == DEFAULT_EMPTY_ACCESSORY_28
    }
    pub fn project_account_with_cosmetics(
        &self,
        identity: u32,
        name: &[u8],
        accessories: &SlotAccessoryPacket,
        pet: Option<&super::PetInfo>,
    ) -> io::Result<Vec<u8>> {
        self.project_account_with_cosmetics_and_level(identity, name, accessories, pet, 0)
    }
    /// Project an account with optional `CSlotAccessoryPacket` cosmetics, optional `PetInfo`,
    /// and optional `UserSimpleInfo` level (`Lv.%3d` medal at `tail[11..13]`).
    /// Output is 100% byte-identical to `project_account` when all three are empty/zero.
    pub fn project_account_with_cosmetics_and_level(
        &self,
        identity: u32,
        name: &[u8],
        accessories: &SlotAccessoryPacket,
        pet: Option<&super::PetInfo>,
        level: u16,
    ) -> io::Result<Vec<u8>> {
        self.project_account_with_profile(identity, name, accessories, pet, level, 0)
    }
    /// Project an account with optional `CSlotAccessoryPacket` cosmetics, `PetInfo`,
    /// `UserSimpleInfo` level (`tail[11..13]`), and `IDDeco` ID (`tail[17..21]`,
    /// read into `profile + 0xCC` at `0x00D2D410` -> `0x01276D80` `IDDeco_C%04d`).
    pub fn project_account_with_profile(
        &self,
        identity: u32,
        name: &[u8],
        accessories: &SlotAccessoryPacket,
        pet: Option<&super::PetInfo>,
        level: u16,
        id_deco: u32,
    ) -> io::Result<Vec<u8>> {
        account_name(name)?;
        if identity == 0 {
            return Err(io::Error::other("zero account wire identity"));
        }
        if accessories.is_empty() && pet.is_none() && level == 0 && id_deco == 0 {
            return self.project_name(identity, name, None, None, 0, 0);
        }
        if self.suffix.len() != 57
            || self.suffix[12] != 0x5a
            || self.suffix[29..] != DEFAULT_EMPTY_ACCESSORY_28
        {
            return Err(io::Error::other("unsupported player106 accessory suffix"));
        }
        let pet_blob = pet.map(|info| info.encode_blob()).transpose()?;
        let encoded_accessories = if accessories.is_empty() {
            None
        } else {
            Some(accessories.encode()?)
        };
        self.project_name(
            identity,
            name,
            pet_blob.as_deref(),
            encoded_accessories.as_deref(),
            level,
            id_deco,
        )
    }
    /// Validate an `S->C 106` body carrying a variable-length `PetInfo` and/or `CSlotAccessoryPacket` suffix.
    pub fn is_valid_account_with_accessories(body: &[u8]) -> bool {
        let Ok(parsed) = Self::parse_with_length_rule(body, true, true) else {
            return false;
        };
        if parsed.suffix.len() < 57 {
            return false;
        }
        let Ok(present) = uint(&parsed.suffix[12..13], Width::U8) else {
            return false;
        };
        let mut tail = &parsed.suffix[13..];
        if present != 0 && super::PetInfo::decode_blob(&mut tail, true).is_err() {
            return false;
        }
        tail.len() >= 16 + DEFAULT_EMPTY_ACCESSORY_28.len()
            && SlotAccessoryPacket::decode(&tail[16..]).is_ok()
    }
    fn project_name(
        &self,
        identity: u32,
        name: &[u8],
        pet_blob: Option<&[u8]>,
        accessories_tail: Option<&[u8]>,
        level: u16,
        id_deco: u32,
    ) -> io::Result<Vec<u8>> {
        let mut inner = (name.len() as u32).to_le_bytes().to_vec();
        inner.extend_from_slice(name);
        let mut tail98 = [0u8; 98];
        tail98[11..13].copy_from_slice(&level.to_le_bytes());
        tail98[17..21].copy_from_slice(&id_deco.to_le_bytes());
        inner.extend_from_slice(&tail98);
        let mut stream = vec![0x18];
        stream.extend_from_slice(&((inner.len() + 1) as u32).to_le_bytes());
        stream.push(0);
        stream.extend(inner);
        let mut body = self.prefix.clone();
        body[1..5].copy_from_slice(&put(u64::from(identity), Width::U32)?);
        body.extend(put(stream.len() as u64, Width::U32)?);
        body.extend(encode_bytes(&stream)?);
        body.extend_from_slice(&self.before_outer_name);
        body.extend(put(name.len() as u64, Width::U16)?);
        body.extend(encode_bytes(name)?);
        match (pet_blob, accessories_tail) {
            (None, None) => body.extend_from_slice(&self.suffix),
            (pet, accessories) => {
                body.extend_from_slice(&self.suffix[..12]);
                if let Some(blob) = pet {
                    body.push(put(1, Width::U8)?[0]);
                    body.extend_from_slice(blob);
                } else {
                    body.push(self.suffix[12]);
                }
                body.extend_from_slice(&self.suffix[13..29]);
                if let Some(tail) = accessories {
                    body.extend_from_slice(tail);
                } else {
                    body.extend_from_slice(&self.suffix[29..]);
                }
            }
        }
        Ok(body)
    }
}

pub(super) fn account_name(name: &[u8]) -> io::Result<()> {
    super::text949x::validate_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn example() -> Vec<u8> {
        let name = b"KRLocal";
        let mut stream = vec![0x18];
        stream.extend_from_slice(&110u32.to_le_bytes());
        stream.push(0);
        stream.extend_from_slice(&7u32.to_le_bytes());
        stream.extend(name);
        stream.extend([0; 98]);
        let mut body = vec![0; 16];
        body[1..5].copy_from_slice(&put(1, Width::U32).unwrap());
        body[12..16].copy_from_slice(&put(0x12340002, Width::U32).unwrap());
        body.extend(put(stream.len() as u64, Width::U32).unwrap());
        body.extend(encode_bytes(&stream).unwrap());
        body.extend([1, 2, 3]); // opaque bytes retained, no semantics assigned
        body.extend(put(7, Width::U16).unwrap());
        body.extend(encode_bytes(name).unwrap());
        body.extend([0x17; 57]); // opaque accessory suffix
        assert_eq!(body.len(), 204);
        body
    }
    #[test]
    fn account_does_not_inherit_room_partner_from_capture() {
        let mut base = example();
        let field = 20 + uint(&base[16..20], Width::U32).unwrap() as usize;
        for seat in [0, 1, 7, 15, 255] {
            base[field] = put(seat, Width::U8).unwrap()[0];
            let template = PlayerTemplate::parse(&base).unwrap();
            assert_eq!(template.project(1, b"KRLocal").unwrap(), base);
            let template = template.without_room_partner();
            for name in [b"New".as_slice(), b"CookieA", b"LongPlayerName"] {
                let row = template.project_account(70001, name).unwrap();
                let after = 20 + uint(&row[16..20], Width::U32).unwrap() as usize;
                assert_eq!(uint(&row[after..after + 1], Width::U8).unwrap(), 255);
                assert_eq!(&row[after + 1..after + 3], &base[field + 1..field + 3]);
                PlayerTemplate::parse_account(&row).unwrap();
            }
        }
    }

    #[test]
    fn shorter_name_and_unrelated_identity_keep_opaque_fields_and_both_names() {
        let base = example();
        let template = PlayerTemplate::parse(&base).unwrap();
        assert_eq!(template.project(1, b"KRLocal").unwrap(), base);
        let projected = template.project(70000, b"KRNew").unwrap();
        assert_eq!(projected.len(), 200);
        assert_eq!(uint(&projected[1..5], Width::U32).unwrap(), 70000);
        assert_eq!(&projected[5..16], &base[5..16]);
        assert_eq!(&projected[projected.len() - 57..], &[0x17; 57]);
        let reparsed = PlayerTemplate::parse(&projected).unwrap();
        assert_eq!(reparsed.project(1, b"KRLocal").unwrap(), base);
        for (identity, name) in [
            (0, b"KRNew".as_slice()),
            (1, b"short!".as_slice()),
            (1, b"bad\x01xxx".as_slice()),
        ] {
            assert!(template.project(identity, name).is_err());
        }
    }
    #[test]
    fn malformed_envelope_profile_variant_and_disagreeing_names_fail_closed() {
        let base = example();
        for size in [0, 16, 199, 201, 203] {
            assert!(PlayerTemplate::parse(&base[..size]).is_err());
        }
        for encoded_size in [0, 112, 114, 116, u32::MAX] {
            let mut bad = base.clone();
            bad[16..20].copy_from_slice(&put(encoded_size as u64, Width::U32).unwrap());
            assert!(PlayerTemplate::parse(&bad).is_err());
        }
        for kind in 0..4 {
            let mut bad = base.clone();
            let mut stream = decode_bytes(&bad[20..135]).unwrap();
            match kind {
                0 => stream[0] = 0x19,
                1 => stream[5] = 1,
                2 => stream[10 + 7] = 1, // nonzero optional profile content
                _ => stream[10] ^= 1,    // inner name disagrees with outer name
            }
            bad[20..135].copy_from_slice(&encode_bytes(&stream).unwrap());
            assert!(PlayerTemplate::parse(&bad).is_err());
        }
    }

    fn example_with_empty_accessory() -> Vec<u8> {
        let mut base = example();
        let suffix_start = base.len() - 57;
        base[suffix_start + 12] = 0x5a;
        base[suffix_start + 29..].copy_from_slice(&DEFAULT_EMPTY_ACCESSORY_28);
        base
    }

    #[test]
    fn default_empty_accessory_matches_verified_28_byte_wire_slice() {
        let def = SlotAccessoryPacket::default();
        assert!(def.is_empty());
        let encoded = def.encode().unwrap();
        assert_eq!(encoded, DEFAULT_EMPTY_ACCESSORY_28);
        assert_eq!(SlotAccessoryPacket::decode(&encoded).unwrap(), def);
    }

    #[test]
    fn accessory_round_trip_and_projection_preserve_empty_bytes() {
        let base = example_with_empty_accessory();
        let template = PlayerTemplate::parse(&base).unwrap();
        let empty = SlotAccessoryPacket::default();
        assert_eq!(
            template
                .project_account_with_accessories(70001, b"CookieA", &empty)
                .unwrap(),
            template.project_account(70001, b"CookieA").unwrap()
        );

        let full = SlotAccessoryPacket {
            slot_decos: vec![(1, 1)],
            char_decos: vec![(u32::MAX, 0, 126), (2, 1, 15)],
            key: 0xFF,
            aux: 0,
            bomb_decos: vec![(2, 0, 0)],
            avatar_decos: vec![(1, 2, 30)],
        };
        let encoded = full.encode().unwrap();
        assert_eq!(SlotAccessoryPacket::decode(&encoded).unwrap(), full);

        let projected = template
            .project_account_with_accessories(70001, b"CookieA", &full)
            .unwrap();
        assert_eq!(projected.len(), 204 + 3 + 24 + 12 + 12);
        assert!(PlayerTemplate::is_valid_account_with_accessories(
            &projected
        ));
        assert!(PlayerTemplate::parse_account(&projected).is_err());
        let slot_body =
            super::super::room::player106(&projected, 70001, 0, 0, false, true).unwrap();
        let char_body = super::super::room::player106_character(&slot_body, 2).unwrap();
        assert!(PlayerTemplate::is_valid_account_with_accessories(
            &char_body
        ));

        let mut truncated = projected.clone();
        truncated.pop();
        assert!(!PlayerTemplate::is_valid_account_with_accessories(
            &truncated
        ));
    }

    #[test]
    fn from_equipped_skus_parses_known_targets_and_ignores_unknowns() {
        let parsed = SlotAccessoryPacket::from_equipped_skus([
            "decoration.CharTE.CharDeco.CharDeco_A0126",
            "decoration.CharTE.CharDeco.C02_CharDeco_B0015",
            "decoration.CharTE.BombDeco.Bomb002",
            "decoration.EmoTE.Slot.Slot01_0001",
            "decoration.CharTE.AvatarDeco.A01_02_0030",
            "consumable.FxContents.Attr.ItemAttr.Needle",
            "decoration.CharTE.BombDeco.Bomb000",
            "decoration.EmoTE.Slot.Slot99_0001",
            "unknown.sku.entry",
        ]);
        assert_eq!(parsed.slot_decos, vec![(1, 1)]);
        assert_eq!(parsed.char_decos, vec![(u32::MAX, 0, 126), (2, 1, 15)]);
        assert_eq!(parsed.bomb_decos, vec![(2, 0, 0)]);
        assert_eq!(parsed.avatar_decos, vec![(1, 2, 30)]);
        assert!(!parsed.is_empty());
    }

    #[test]
    fn profile_id_deco_encodes_at_tail98_offset_17_and_keeps_zero_identical() {
        let base = example_with_empty_accessory();
        let template = PlayerTemplate::parse(&base).unwrap();
        let empty = SlotAccessoryPacket::default();
        let zero = template
            .project_account_with_profile(70001, b"CookieA", &empty, None, 12, 0)
            .unwrap();
        let compat = template
            .project_account_with_cosmetics_and_level(70001, b"CookieA", &empty, None, 12)
            .unwrap();
        assert_eq!(zero, compat);

        let with_id = template
            .project_account_with_profile(70001, b"CookieA", &empty, None, 12, 169)
            .unwrap();
        let size = uint(&with_id[16..20], Width::U32).unwrap() as usize;
        let stream = super::decode_bytes(&with_id[20..20 + size]).unwrap();
        // Header [24, len_u32, 0] + name_len_u32 + "CookieA" (7B) + tail98.
        let tail98 = &stream[6 + 4 + 7..];
        assert_eq!(tail98.len(), 98);
        assert_eq!(u16::from_le_bytes(tail98[11..13].try_into().unwrap()), 12);
        assert_eq!(u32::from_le_bytes(tail98[17..21].try_into().unwrap()), 169);
        assert!(PlayerTemplate::is_valid_account_with_accessories(&with_id));
        let mut p106 = super::super::player106(&with_id, 70001, 0, 0, false, true).unwrap();
        super::super::set_player106_captain(&mut p106, true).unwrap();
        assert!(PlayerTemplate::is_valid_account_with_accessories(&p106));
        let p106_again = super::super::player106(&p106, 70001, 0, 0, false, true).unwrap();
        assert_eq!(uint(&p106_again[7..8], Width::U8).unwrap(), 1);
    }

    #[test]
    fn pet_and_cosmetic_projection_round_trips_and_preserves_baseline() {
        let base = example_with_empty_accessory();
        let template = PlayerTemplate::parse(&base).unwrap();
        let empty = SlotAccessoryPacket::default();
        let pet = super::super::PetInfo::from_equipped_skus(
            [
                "decoration.CharTE.BombDeco.Bomb002",
                "collection.fx.Pet.Pet_051",
            ],
            b"CookieA",
        )
        .unwrap();
        assert_eq!(pet.kind, 51);
        assert_eq!(pet.expiry, 86_400);
        assert_eq!(pet.extra, Some(0));

        // Pet only (accessories empty).
        let pet_only = template
            .project_account_with_cosmetics(70001, b"CookieA", &empty, Some(&pet))
            .unwrap();
        assert!(pet_only.len() > 204);
        assert!(PlayerTemplate::is_valid_account_with_accessories(&pet_only));

        // Both Pet and accessories.
        let accessories = SlotAccessoryPacket::from_equipped_skus([
            "decoration.EmoTE.Slot.Slot01_0001",
            "decoration.CharTE.BombDeco.Bomb002",
        ]);
        let both = template
            .project_account_with_cosmetics(70001, b"CookieA", &accessories, Some(&pet))
            .unwrap();
        assert_eq!(both.len(), pet_only.len() + 3 + 12);
        assert!(PlayerTemplate::is_valid_account_with_accessories(&both));

        // Pet + accessories + veteran medal level + hidden character 3003 (Brown).
        let with_level = template
            .without_room_partner()
            .project_account_with_cosmetics_and_level(
                70001,
                b"CookieA",
                &accessories,
                Some(&pet),
                388,
            )
            .unwrap();
        assert!(PlayerTemplate::is_valid_account_with_accessories(
            &with_level
        ));
        let after = 20 + uint(&with_level[16..20], Width::U32).unwrap() as usize;
        assert_eq!(uint(&with_level[after..after + 1], Width::U8).unwrap(), 255);
        let p106 = super::super::player106(&with_level, 70001, 1, 3, true, false).unwrap();
        let p106_brown = super::super::player106_character(&p106, 3003).unwrap();
        assert!(PlayerTemplate::is_valid_account_with_accessories(
            &p106_brown
        ));

        // Non-zero pet branch fails validation if suffix[12] != 0x5a.
        let mut bad_base = example();
        let bad_offset = bad_base.len() - 57 + 29;
        bad_base[bad_offset..].copy_from_slice(&DEFAULT_EMPTY_ACCESSORY_28);
        let bad_template = PlayerTemplate::parse(&bad_base).unwrap();
        assert!(
            bad_template
                .project_account_with_cosmetics(70001, b"CookieA", &empty, Some(&pet))
                .is_err()
        );
    }
}
