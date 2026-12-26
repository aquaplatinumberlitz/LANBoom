//! KR 00967 mode 2 Shop and MyPage payloads, after frame decryption.
//! Layouts come from the static client records #857, #867, #876, #880 and #885
//! in docs/protocol, with the packet 20 suffix order from #845's evidence.
//! Strings hold native bytes without applying a character set or name policy.
//! These codecs do not establish server admission, ACK pairing or persistence.

use super::{decode_bytes, encode_bytes, inventory::Inventory566, put, uint};
use crate::{FRAME_OVERHEAD, MAX_FRAME_LEN, Width};
use std::{io, num::NonZeroU8};

mod shop;
pub use shop::*;
mod fxstock;
pub use fxstock::*;

const MAX_BODY: usize = MAX_FRAME_LEN - FRAME_OVERHEAD;

fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn invalid_input(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

pub(super) struct Reader<'a>(pub(super) &'a [u8]);

impl<'a> Reader<'a> {
    pub(super) fn new(body: &'a [u8]) -> io::Result<Self> {
        if body.len() > MAX_BODY {
            return Err(invalid_data("Shop/MyPage body too large"));
        }
        Ok(Self(body))
    }

    pub(super) fn take(&mut self, len: usize) -> io::Result<&'a [u8]> {
        let (field, rest) = self
            .0
            .split_at_checked(len)
            .ok_or(io::ErrorKind::UnexpectedEof)?;
        self.0 = rest;
        Ok(field)
    }

    pub(super) fn u8(&mut self) -> io::Result<u8> {
        Ok(uint(self.take(1)?, Width::U8)? as u8)
    }

    pub(super) fn u16(&mut self) -> io::Result<u16> {
        Ok(uint(self.take(2)?, Width::U16)? as u16)
    }

    pub(super) fn u32(&mut self) -> io::Result<u32> {
        Ok(uint(self.take(4)?, Width::U32)? as u32)
    }

    pub(super) fn u64(&mut self) -> io::Result<u64> {
        uint(self.take(8)?, Width::U64)
    }

    pub(super) fn bool(&mut self) -> io::Result<bool> {
        Ok(self.u8()? != 0)
    }

    fn literal_one(&mut self) -> io::Result<()> {
        if self.u8()? != 1 {
            return Err(invalid_data("expected literal u8 1"));
        }
        Ok(())
    }

    pub(super) fn string(&mut self) -> io::Result<Vec<u8>> {
        let len = usize::from(self.u16()?);
        decode_bytes(self.take(len)?)
    }

    pub(super) fn count32(&mut self) -> io::Result<usize> {
        usize::try_from(self.u32()?).map_err(|_| invalid_data("u32 length exceeds usize"))
    }

    pub(super) fn blob(&mut self) -> io::Result<Vec<u8>> {
        let len = self.count32()?;
        decode_bytes(self.take(len)?)
    }

    pub(super) fn array<T: Default, const N: usize>(
        &mut self,
        mut read: impl FnMut(&mut Self) -> io::Result<T>,
    ) -> io::Result<[T; N]> {
        let mut values = std::array::from_fn(|_| T::default());
        for value in &mut values {
            *value = read(self)?;
        }
        Ok(values)
    }

    pub(super) fn list<T>(
        &mut self,
        count: usize,
        min_entry_len: usize,
        mut read: impl FnMut(&mut Self) -> io::Result<T>,
    ) -> io::Result<Vec<T>> {
        if count > self.0.len() / min_entry_len {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        (0..count).map(|_| read(self)).collect()
    }

    pub(super) fn list8<T>(
        &mut self,
        min_entry_len: usize,
        read: impl FnMut(&mut Self) -> io::Result<T>,
    ) -> io::Result<Vec<T>> {
        let count = usize::from(self.u8()?);
        self.list(count, min_entry_len, read)
    }

    pub(super) fn list32<T>(
        &mut self,
        min_entry_len: usize,
        read: impl FnMut(&mut Self) -> io::Result<T>,
    ) -> io::Result<Vec<T>> {
        let count = self.count32()?;
        self.list(count, min_entry_len, read)
    }

    fn when<T>(
        &mut self,
        present: bool,
        read: impl FnOnce(&mut Self) -> io::Result<T>,
    ) -> io::Result<Option<T>> {
        present.then(|| read(self)).transpose()
    }

    pub(super) fn finish(self) -> io::Result<()> {
        if !self.0.is_empty() {
            return Err(invalid_data("trailing Shop/MyPage bytes"));
        }
        Ok(())
    }
}

#[derive(Default)]
pub(super) struct Writer(pub(super) Vec<u8>);

impl Writer {
    fn field(&mut self, value: u64, width: Width) -> io::Result<()> {
        let bytes = put(value, width)?;
        self.check_capacity(bytes.len())?;
        self.0.extend(bytes);
        Ok(())
    }

    pub(super) fn check_capacity(&self, len: usize) -> io::Result<()> {
        if len > MAX_BODY - self.0.len() {
            return Err(invalid_input("Shop/MyPage body too large"));
        }
        Ok(())
    }

    pub(super) fn u8(&mut self, value: u8) -> io::Result<()> {
        self.field(value.into(), Width::U8)
    }

    pub(super) fn u16(&mut self, value: u16) -> io::Result<()> {
        self.field(value.into(), Width::U16)
    }

    pub(super) fn u32(&mut self, value: u32) -> io::Result<()> {
        self.field(value.into(), Width::U32)
    }

    pub(super) fn u64(&mut self, value: u64) -> io::Result<()> {
        self.field(value, Width::U64)
    }

    pub(super) fn string(&mut self, bytes: &[u8]) -> io::Result<()> {
        let len = u16::try_from(bytes.len()).map_err(|_| invalid_input("string too long"))?;
        self.u16(len)?;
        self.chunked_bytes(bytes)
    }

    pub(super) fn count32(&mut self, count: usize) -> io::Result<()> {
        let count = u32::try_from(count).map_err(|_| invalid_input("count exceeds u32"))?;
        self.u32(count)
    }

    pub(super) fn count8(&mut self, count: usize) -> io::Result<()> {
        let count = u8::try_from(count).map_err(|_| invalid_input("count exceeds u8"))?;
        self.u8(count)
    }

    pub(super) fn blob(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.count32(bytes.len())?;
        self.chunked_bytes(bytes)
    }

    pub(super) fn chunked_bytes(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.check_capacity(bytes.len())?;
        self.0.extend(encode_bytes(bytes)?);
        Ok(())
    }
}

/// C→S 573 Shop entry request. The same opcode in the other direction differs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShopOpen573 {
    pub local_index: u8,
}

impl ShopOpen573 {
    pub const OPCODE: u32 = 573;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let local_index = input.u8()?;
        input.finish()?;
        Ok(Self { local_index })
    }
}

/// S→C 297 Shop handshake reply. Any nonzero byte decodes as true.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShopHandshake297 {
    pub ok: bool,
}

impl ShopHandshake297 {
    pub const OPCODE: u32 = 297;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let ok = input.bool()?;
        input.finish()?;
        Ok(Self { ok })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        put(self.ok.into(), Width::U8)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopCatalogEntry38 {
    pub name: Vec<u8>,
    pub value: u32,
}

/// C→S 38 catalog request after the successful handshake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopCatalog38 {
    pub mode: u8,
    pub entries: Vec<ShopCatalogEntry38>,
    pub local_index: u8,
}

impl ShopCatalog38 {
    pub const OPCODE: u32 = 38;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let mode = input.u8()?;
        let entries = input.list8(2 + 4, |input| {
            Ok(ShopCatalogEntry38 {
                name: input.string()?,
                value: input.u32()?,
            })
        })?;
        let local_index = input.u8()?;
        input.finish()?;
        Ok(Self {
            mode,
            entries,
            local_index,
        })
    }
}

/// Validates the C→S 109 body from the successful Shop handshake path.
pub fn validate_shop109(body: &[u8]) -> io::Result<()> {
    let mut input = Reader::new(body)?;
    input.literal_one()?;
    input.finish()
}

/// Decodes the C→S 109 stage flag (`1` on Shop/stage enter, `0` on Shop/stage exit at `0x1071F39`).
pub fn decode_shop109_flag(body: &[u8]) -> io::Result<u8> {
    let mut input = Reader::new(body)?;
    let flag = input.u8()?;
    if flag > 1 {
        return Err(invalid_input("shop 109 flag must be 0 or 1"));
    }
    input.finish()?;
    Ok(flag)
}

/// S→C 258 (`0x102`) Shop exit acknowledgment consumed at `0x13210FF -> 0x1322280 -> 0x13222C0`,
/// which resets `CShopEnterMgr+0x10 = 1` (`0x1037EA0`) so `SIÊU THỊ` can be entered repeatedly.
pub const SHOP_EXIT_ACK_S2C_OPCODE: u32 = 258;

pub fn encode_shop_exit_258(
    stringtable_checksum: u32,
    packagemap_checksum: u32,
    fxstock_checksums: &[u32],
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(1)?;
    out.count32(fxstock_checksums.len())?;
    for &word in fxstock_checksums {
        out.u32(word)?;
    }
    // 0x132235F passes word0 to 0x119CAA0 (packagemap) and 0x1322373 passes word1 to 0x119C9B0 (stringtable).
    out.u32(packagemap_checksum)?;
    out.u32(stringtable_checksum)?;
    out.u8(0)?;
    out.u32(0)?;
    out.string(b"")?;
    out.blob(b"")?;
    Ok(out.0)
}

/// Validates the C→S 702 body from the MyPage pending-index path.
pub fn validate_mypage702(body: &[u8]) -> io::Result<()> {
    let mut input = Reader::new(body)?;
    input.literal_one()?;
    input.finish()
}

/// Validates the empty C→S 548 MyPage request.
pub fn validate_mypage548(body: &[u8]) -> io::Result<()> {
    Reader::new(body)?.finish()
}

/// C→S 201 MyPage / UserPage profile request (`0xD73E47` own `flag=1`, `0xD74E8B` peer `flag=0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyPageProfile201 {
    pub name: Vec<u8>,
    pub is_own: bool,
}

impl MyPageProfile201 {
    pub const OPCODE: u32 = 201;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let name = input.string()?;
        let flag = input.u8()?;
        let is_own = match flag {
            1 => true,
            0 => false,
            _ => return Err(invalid_data("invalid MyPageProfile201 flag")),
        };
        input.finish()?;
        Ok(Self { name, is_own })
    }
}

/// C→S 69 MyPage / UserPage request (`0xD73C50` own `flag=1, u8 local_index`;
/// `0x9FEC40` / `0xA29310` / `0xD74E50` peer `flag=0` with no `local_index` byte).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyPageSelect69 {
    pub name: Vec<u8>,
    pub is_own: bool,
    pub local_index: u8,
}

impl MyPageSelect69 {
    pub const OPCODE: u32 = 69;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let name = input.string()?;
        let flag = input.u8()?;
        let (is_own, local_index) = match flag {
            1 => (true, input.u8()?),
            0 => (false, 0),
            _ => return Err(invalid_data("invalid MyPageSelect69 flag")),
        };
        input.finish()?;
        Ok(Self {
            name,
            is_own,
            local_index,
        })
    }
}

/// C→S 536 (`UserPage Dialog` status/avatar followup at `0x133220E`, `string target_name`).
pub const PEER_STATUS_QUERY_C2S_OPCODE: u32 = 536;
/// S→C 253 (`UserPage::OnServerPacket` `0x1331B00` -> `0x1333B50` -> `CAvatarWnd::OnPacket253` `0xCCB970`).
pub const PEER_AVATAR_S2C_OPCODE: u32 = 253;
/// C→S 574 (`CCashInventoryDlg` enter, 1-byte `u8 local_index`).
pub const CASH_INVENTORY_ENTER_C2S_OPCODE: u32 = 574;
/// C→S 580 (`CCashInventoryDlg` command, `u8 local_index, u8 sub_cmd, ...`).
pub const CASH_INVENTORY_REQ_C2S_OPCODE: u32 = 580;
/// S→C 404 (`CCashInventoryDlg::OnPacket` at `0x1081E20`, closes `"CI_WaitDlgGetList"`).
pub const CASH_INVENTORY_S2C_OPCODE: u32 = 404;

pub fn validate_cash_inventory574(body: &[u8]) -> io::Result<u8> {
    let mut input = Reader::new(body)?;
    let local_index = input.u8()?;
    if local_index > 1 {
        return Err(invalid_data("invalid cash inventory local_index"));
    }
    input.finish()?;
    Ok(local_index)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CashInventory580 {
    pub local_index: u8,
    pub sub_cmd: u8,
}

impl CashInventory580 {
    pub const OPCODE: u32 = CASH_INVENTORY_REQ_C2S_OPCODE;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let local_index = input.u8()?;
        if local_index > 1 {
            return Err(invalid_data("invalid cash inventory local_index"));
        }
        let sub_cmd = input.u8()?;
        if sub_cmd == 0 {
            input.finish()?;
        }
        Ok(Self {
            local_index,
            sub_cmd,
        })
    }
}

/// S→C 404 (`0x1081E20`): `sub_cmd == 0` (`GetList` `0x1081E7D`) writes `u8(0), u8(1), u16(0)`
/// to dismiss `"CI_WaitDlgGetList"` and display an empty locker table; other `sub_cmd`s write
/// `u8(sub_cmd), u8(0)`.
pub fn encode_cash_inventory_404(sub_cmd: u8) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(sub_cmd)?;
    if sub_cmd == 0 {
        out.u8(1)?;
        out.u16(0)?;
    } else {
        out.u8(0)?;
    }
    Ok(out.0)
}

/// Client guard outcomes for S→C 20. These flags are not wire fields.
/// Default describes a branch with all guarded reads absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stage20Layout {
    pub sub_d95c30: bool,
    pub sub_ca4ce0: bool,
    pub sub_8c8270: bool,
    pub sub_844760: bool,
    pub sub_9c8df0: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage20ExtraProfile {
    pub tag: u8,
    pub words: [u32; 4],
    pub name: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage20Block844760 {
    Absent,
    Present { flag: NonZeroU8, words: [u16; 8] },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage20Group {
    pub key: u32,
    pub values: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage20ExtraGroups {
    /// This word precedes the common string and blobs; the groups follow them.
    pub word: u32,
    pub groups: Vec<Stage20Group>,
}

/// S→C 20 profile and wallet fields (0xD6E890). The guarded layouts also
/// draw on `profile_20` in f4-cosmetics-visual-projection-re.json (#845).
/// The client may switch to CShopStageNew when its local intent is 14.
/// There is no intent byte in this payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage20 {
    pub local_index: u8,
    pub value_a: u8,
    pub value_b: u32,
    pub remain_lucci: u32,
    pub value_d: u32,
    pub value_e: u32,
    pub extra_profile: Option<Stage20ExtraProfile>,
    pub sub_ca4ce0: Option<(bool, u32)>,
    pub sub_8c8270: Option<u8>,
    pub block_844760: Option<Stage20Block844760>,
    pub words: [u32; 2],
    pub byte: u8,
    pub word: u32,
    pub name: Vec<u8>,
    pub blob: Vec<u8>,
    pub blobs: Vec<Vec<u8>>,
    pub extra_groups: Option<Stage20ExtraGroups>,
}

pub mod kr_sysitem_map;
pub use kr_sysitem_map::lookup_recovered_sysitem;
mod stock_items;
pub use stock_items::{
    MAX_BAG_PAGES, MAX_EXT_SLOTS, bag_page_increment, ext_slot_increment, parse_fxstock_sysitems,
    parse_fxstock_sysitems_with_tabs, stock_bomb_index,
};

pub const BOMB_SLOTS_S2C: u32 = 654;
pub const BOMB_CHANGE_C2S: u32 = 666;
pub const PERMANENT_BOMB_SLOTS: usize = 2;

/// DIYBomb writer 0x117DD50, distinct from S→C 666 (custom map).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BombChange {
    pub local: u32,
    pub slot: u32,
    pub item: u32,
    pub equip: bool,
}

impl BombChange {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        if body.len() != 27 || input.u32()? != 0 {
            return Err(invalid_data("invalid DIYBomb request"));
        }
        let stream = input.blob()?;
        input.finish()?;
        // Raw CMemoryStream: magic, inner length, compression flag, 3 LE words + bool.
        let Some(raw) = stream.strip_prefix(&[0x18, 14, 0, 0, 0, 0]) else {
            return Err(invalid_data("invalid DIYBomb stream"));
        };
        if raw[12] > 1 {
            return Err(invalid_data("invalid DIYBomb action"));
        }
        let word = |i: usize| u32::from_le_bytes(raw[i..i + 4].try_into().expect("fixed length"));
        Ok(Self {
            local: word(0),
            slot: word(4),
            item: word(8),
            equip: raw[12] == 1,
        })
    }
}

/// KR 00967 DIYBomb slots: 0xD8AC30 reads status + stream, 0x518660 reads
/// the local player and vector. Only the first two slots are permanent.
pub fn bomb_slots_654(local: u32, items: [u32; PERMANENT_BOMB_SLOTS]) -> io::Result<Vec<u8>> {
    let mut raw = local.to_le_bytes().to_vec();
    raw.extend_from_slice(&6u32.to_le_bytes());
    for index in 0..6u32 {
        raw.extend_from_slice(&index.to_le_bytes());
        let item = items.get(index as usize);
        raw.extend_from_slice(&item.copied().unwrap_or_default().to_le_bytes());
        raw.push(u8::from(item.is_some()));
        raw.extend_from_slice(&[0; 16]);
    }
    let mut out = Writer::default();
    out.u32(0)?;
    out.0.extend(encode_memory_stream_raw_blob(&raw)?);
    Ok(out.0)
}

/// Encode a pre-framed `CMemoryStream` buffer (`0x18` + `u32 inner_len` + `inner`)
/// matching `CRecvPacket +0x5c`.
pub fn encode_memory_stream_blob(stream_bytes: &[u8]) -> io::Result<Vec<u8>> {
    if stream_bytes.len() <= 5 || stream_bytes[0] != 0x18 {
        return Err(invalid_input("invalid CMemoryStream buffer"));
    }
    let inner_len = u32::from_le_bytes(
        stream_bytes[1..5]
            .try_into()
            .map_err(|_| invalid_input("CMemoryStream len"))?,
    ) as usize;
    if 5usize.checked_add(inner_len) != Some(stream_bytes.len()) {
        return Err(invalid_input("CMemoryStream buffer length mismatch"));
    }
    let mut out = Writer::default();
    out.blob(stream_bytes)?;
    Ok(out.0)
}

/// Encode an uncompressed `CMemoryStream` blob matching `CRecvPacket +0x5c`
/// (`0x014EB430` -> `0x014EAB40` -> `0x014E9560`).
pub fn encode_memory_stream_raw_blob(raw: &[u8]) -> io::Result<Vec<u8>> {
    if raw.is_empty() {
        return Err(invalid_input("CMemoryStream raw payload must be non-empty"));
    }
    let inner_len =
        u32::try_from(1 + raw.len()).map_err(|_| invalid_input("CMemoryStream exceeds u32"))?;
    let mut buf = Vec::with_capacity(5 + inner_len as usize);
    buf.push(0x18);
    buf.extend_from_slice(&inner_len.to_le_bytes());
    buf.push(0x00);
    buf.extend_from_slice(raw);
    encode_memory_stream_blob(&buf)
}

/// Encode a zlib-compressed `CMemoryStream` blob (`0x01` flag + `u32 raw_len` + zlib stream).
pub fn encode_memory_stream_zlib_blob(raw: &[u8]) -> io::Result<Vec<u8>> {
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;

    if raw.is_empty() {
        return Err(invalid_input("CMemoryStream raw payload must be non-empty"));
    }
    let raw_len =
        u32::try_from(raw.len()).map_err(|_| invalid_input("CMemoryStream exceeds u32"))?;
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(raw)?;
    let compressed = enc.finish()?;
    let inner_len = u32::try_from(
        5usize
            .checked_add(compressed.len())
            .ok_or_else(|| invalid_input("CMemoryStream exceeds u32"))?,
    )
    .map_err(|_| invalid_input("CMemoryStream exceeds u32"))?;
    let mut buf = Vec::with_capacity(5 + inner_len as usize);
    buf.push(0x18);
    buf.extend_from_slice(&inner_len.to_le_bytes());
    buf.push(0x01);
    buf.extend_from_slice(&raw_len.to_le_bytes());
    buf.extend_from_slice(&compressed);
    encode_memory_stream_blob(&buf)
}

/// Encode S→C 51 `CSysItem` delivery sequence (`sub_11E1470 -> sub_11E51A0 -> sub_11DFAF0`):
/// packet 0 is `u16 chunk_count`, followed by `chunk_count` zlib-compressed `CMemoryStream` chunks.
pub fn encode_sys_item_catalog_51_packets(
    records: &[SysItemCatalogRecord],
    chunk_size: usize,
) -> io::Result<Vec<Vec<u8>>> {
    if records.is_empty() || chunk_size == 0 {
        return Err(invalid_input(
            "S->C 51 requires non-empty records and chunk_size > 0",
        ));
    }
    let chunks: Vec<&[SysItemCatalogRecord]> = records.chunks(chunk_size).collect();
    let chunk_count = u16::try_from(chunks.len())
        .map_err(|_| invalid_input("S->C 51 chunk count exceeds u16"))?;
    let mut packets = Vec::with_capacity(1 + chunks.len());
    packets.push(chunk_count.to_le_bytes().to_vec());
    for chunk in chunks {
        let count_u32 = u32::try_from(chunk.len())
            .map_err(|_| invalid_input("S->C 51 chunk len exceeds u32"))?;
        let mut raw = Vec::with_capacity(4 + chunk.len() * 64);
        raw.extend_from_slice(&count_u32.to_le_bytes());
        for rec in chunk {
            let icon_len = u32::try_from(rec.icon.len())
                .map_err(|_| invalid_input("S->C 51 icon exceeds u32"))?;
            let name_len = u32::try_from(rec.name.len())
                .map_err(|_| invalid_input("S->C 51 name exceeds u32"))?;
            raw.extend_from_slice(&rec.item_id.to_le_bytes());
            raw.push(rec.item_type);
            raw.extend_from_slice(&icon_len.to_le_bytes());
            raw.extend_from_slice(&rec.icon);
            raw.extend_from_slice(&rec.field_56.to_le_bytes());
            raw.extend_from_slice(&rec.field_68.to_le_bytes());
            raw.extend_from_slice(&rec.field_80.to_le_bytes());
            raw.extend_from_slice(&name_len.to_le_bytes());
            raw.extend_from_slice(&rec.name);
            raw.push(rec.rarity_grade);
            raw.extend_from_slice(&rec.field_128.to_le_bytes());
            raw.push(rec.field_140);
        }
        packets.push(encode_memory_stream_zlib_blob(&raw)?);
    }
    Ok(packets)
}

/// S->C 64 `fxstock` chunk carrying a real `CMemoryStream` (`0x0119BEB0`).
pub fn encode_shop_stock_part_64(
    total_parts: u32,
    part_index: u32,
    stream_bytes: &[u8],
) -> io::Result<Vec<u8>> {
    if total_parts == 0 || part_index >= total_parts {
        return Err(invalid_input("invalid S->C 64 part indices"));
    }
    let mut out = Writer::default();
    out.u32(total_parts)?;
    out.u32(part_index)?;
    let blob = encode_memory_stream_blob(stream_bytes)?;
    out.check_capacity(blob.len())?;
    out.0.extend(blob);
    Ok(out.0)
}

/// S->C 65 `packagemap.ini` `CMemoryStream` payload (`0x0119C2D0`).
pub fn encode_shop_packagemap_65(stream_bytes: &[u8]) -> io::Result<Vec<u8>> {
    encode_memory_stream_blob(stream_bytes)
}

/// S->C 231 `stringtable.ini` `CMemoryStream` payload (`0x0119C130`).
pub fn encode_shop_stringtable_231(stream_bytes: &[u8]) -> io::Result<Vec<u8>> {
    encode_memory_stream_blob(stream_bytes)
}

/// S->C 406 `product.ini` `CMemoryStream` payload (`0x0119C460`).
pub fn encode_shop_product_406(stream_bytes: &[u8]) -> io::Result<Vec<u8>> {
    encode_memory_stream_blob(stream_bytes)
}

/// S->C 675 (`0x2A3`) Shop category tree `CMemoryStream` payload (`0x0107ECC0` -> `0x0119C590`).
pub fn encode_shop_categories_675(entries: &[(u32, u32, &[u8])]) -> io::Result<Vec<u8>> {
    if entries.is_empty() || entries.len() > usize::from(u16::MAX) {
        return Err(invalid_input("invalid S->C 675 category count"));
    }
    let mut raw = Vec::with_capacity(2 + entries.len() * 16);
    raw.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    for &(cat_id, sub_id, name) in entries {
        let name_len =
            u32::try_from(name.len()).map_err(|_| invalid_input("category name exceeds u32"))?;
        raw.extend_from_slice(&cat_id.to_le_bytes());
        raw.extend_from_slice(&sub_id.to_le_bytes());
        raw.extend_from_slice(&name_len.to_le_bytes());
        raw.extend_from_slice(name);
    }
    encode_memory_stream_raw_blob(&raw)
}

/// Default `bag_pages` (`5` pages = `40` slots in `sub_1184490 = 8 * bag_pages`)
/// and `ext_slots` (`0` unlocked 2x2 corners around the character, max `4`)
/// for S->C 23 (`0x13E4100`).
pub const DEFAULT_PROFILE_23_BAG_PAGES: u16 = 5;
pub const DEFAULT_PROFILE_23_EXT_SLOTS: u8 = 0;

/// S->C 23 (`0xD6F100` -> `0x13E4100`) local-player profile payload for 1P or 2P split-keyboard.
///
/// Populates `sub_13E4790(i, level)`, `sub_13E5070(i, 1)` (Lucci cap tier),
/// `sub_13E4950(i, lucci)`, `sub_13E4FD0(i, bag_pages)`, and `sub_13E5020(i, ext_slots)`
/// for every local slot `i in 0..players.len()` so both `sub_1220360` channel-level
/// checks (for 2P room create/join!) and `CShopBuyDlg` / MyPage slot gates pass cleanly.
pub fn encode_profile_23_local_players(players: &[(u16, u32, u16, u8)]) -> io::Result<Vec<u8>> {
    if !(1..=2).contains(&players.len()) {
        return Err(io::Error::other("unsupported S->C 23 local player count"));
    }
    let mut out = Writer::default();
    out.u8(0)?; // v34 = regular mode
    out.u8(players.len() as u8)?; // v55 = local player count (1 or 2)

    for &(level, lucci, bag_pages, ext_slots) in players {
        // Per-player record i (exact reader order in 0x13E4100)
        out.u16(level)?; // sub_13E4790(i, level)
        out.u8(2)?; // sub_13E2380 (matches S->C 62 flags value 2; 0 blocks Lobby chat at 0x12753CC)
        out.u32(0)?; // sub_13E2440
        out.u8(0)?; // sub_13E25A0
        out.u32(0)?; // sub_13E2600
        out.u8(0)?; // sub_13E24A0
        let lucci_cap_tier: u8 = if lucci > 3_000_000 { 4 } else { 1 };
        out.u8(lucci_cap_tier)?; // sub_13E5070 (lucci cap tier; 3_000_000 * tier)
        out.u32(lucci)?; // sub_13E4950 (remain lucci)
        out.u32(0)?; // sub_13E3820
        out.u8(0)?; // sub_13E3880
        out.u32(0)?; // sub_13E3EB0
        out.u8(0)?; // sub_13E52A0
        out.u16(bag_pages)?; // sub_13E4FD0 (bag_pages; 8 * bag_pages slots)
        out.u8(ext_slots.min(MAX_EXT_SLOTS))?; // sub_13E5020 (0..=4 corner 2x2 clusters)
        out.string(b"")?; // sub_13E5490 (+76)
        out.u8(0)?; // sub_13E5550
        out.u8(0)?; // sub_13E5590
        out.u32(0)?; // sub_13E5640
        let v24 = encode_memory_stream_raw_blob(&[0u8; 17])?; // sub_5DD200 -> sub_5DD500 (u8 + 4*u32)
        out.check_capacity(v24.len())?;
        out.0.extend(v24);
        out.u8(0)?; // sub_13E4C40
        out.u8(0)?; // sub_13E4C70
        out.u8(0)?; // sub_13E4CA0
    }

    // sub_703B30() == true (sub_456AD0(12) == 0): for j in 0..v55, sub_13E5690 reads 4 * u32
    for _ in 0..(4 * players.len()) {
        out.u32(0)?;
    }

    // Common CMemoryStream v26 (+92): v34 == 0 loops m in 0..v55, n in 0..2 calling sub_13E58C0 (u16 count = 0)
    let v26_raw = vec![0u8; 4 * players.len()];
    let v26 = encode_memory_stream_raw_blob(&v26_raw)?;
    out.check_capacity(v26.len())?;
    out.0.extend(v26);

    // sub_703870() == true (sub_456AD0(377) == 0): for ii in 0..v55, 1 string (+76)
    for _ in 0..players.len() {
        out.string(b"")?;
    }

    Ok(out.0)
}

/// S->C 23 (`0xD6F100` -> `0x13E4100`) single local-player profile payload.
///
/// Populates `sub_13E4790(0, level)`, `sub_13E5070(0, 1)` (Lucci cap tier),
/// `sub_13E4950(0, lucci)`, `sub_13E4FD0(0, bag_pages)`, and `sub_13E5020(0, ext_slots)`
/// so `CShopBuyDlg` level, bag-capacity (`8 * bag_pages`), and equip-extension
/// (`8 + 4 * ext_slots`) gates pass without synthetic hooks.
pub fn encode_profile_23_single_player(
    level: u16,
    lucci: u32,
    bag_pages: u16,
    ext_slots: u8,
) -> io::Result<Vec<u8>> {
    encode_profile_23_local_players(&[(level, lucci, bag_pages, ext_slots)])
}

/// Win32 `SYSTEMTIME` wire layout (`8 x u16` little-endian) for S->C 564 (`TimeMgr::SetServerTime`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WireSystemTime {
    pub year: u16,
    pub month: u16,
    pub day_of_week: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub milliseconds: u16,
}

impl WireSystemTime {
    /// Converts UTC Unix seconds into a Win32 `SYSTEMTIME` using Howard Hinnant's `civil_from_days`.
    #[must_use]
    pub fn from_unix_secs(unix_secs: u64) -> Self {
        let days = (unix_secs / 86_400) as i64;
        let secs_of_day = unix_secs % 86_400;
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
        let y = yoe as i64 + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u16;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u16;
        let year = (y + i64::from(month <= 2)) as u16;
        let day_of_week = (days + 4).rem_euclid(7) as u16;
        Self {
            year,
            month,
            day_of_week,
            day,
            hour: (secs_of_day / 3600) as u16,
            minute: ((secs_of_day % 3600) / 60) as u16,
            second: (secs_of_day % 60) as u16,
            milliseconds: 0,
        }
    }
}

/// S->C 564 (`0x00D6D680`): sets `TimeMgr::SetServerTime(&st)` (`0x012F9400`) and passes a no-op
/// `local_index = 0xFF` (`> 1`) with an empty 2-byte `CMemoryStream` (`29` bytes total).
pub fn encode_server_time_564(time: WireSystemTime) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    for field in [
        time.year,
        time.month,
        time.day_of_week,
        time.day,
        time.hour,
        time.minute,
        time.second,
        time.milliseconds,
    ] {
        out.u16(field)?;
    }
    out.u8(0xff)?;
    let empty_stream = encode_memory_stream_raw_blob(&[0u8; 2])?;
    out.check_capacity(empty_stream.len())?;
    out.0.extend_from_slice(&empty_stream);
    Ok(out.0)
}

/// S->C 64 empty `fxstock` chunk (1 part, part 0, `u32(0)` item count).
pub fn encode_empty_shop_stock_64() -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u32(1)?;
    out.u32(0)?;
    let blob = encode_memory_stream_raw_blob(&[0u8; 4])?;
    out.check_capacity(blob.len())?;
    out.0.extend(blob);
    Ok(out.0)
}

/// S->C 65 empty `packagemap.ini` (`u16(0)` count).
pub fn encode_empty_shop_packagemap_65() -> io::Result<Vec<u8>> {
    encode_memory_stream_raw_blob(&[0u8; 2])
}

/// S->C 231 empty `stringtable.ini` (`u16(0)` count) activating `[+0x1C] = 1`.
pub fn encode_empty_shop_stringtable_231() -> io::Result<Vec<u8>> {
    encode_memory_stream_raw_blob(&[0u8; 2])
}

/// S->C 406 empty `product.ini` (`u64(0)` version + `u16(0)` count).
pub fn encode_empty_shop_product_406() -> io::Result<Vec<u8>> {
    encode_memory_stream_raw_blob(&[0u8; 10])
}

/// Extended own-profile fields projected into `S->C 70` (`is_own = 1`, `0xADF740`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MyPageUserInfo70Profile {
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    pub level: u16,
    pub exp: u32,
    pub next_exp: u32,
    pub self_intro: Vec<u8>,
    pub show_self_intro: u8,
    pub guild_name: Vec<u8>,
    pub guild_mark: u16,
    pub couple_ring_id: u32,
    pub partner_name: Vec<u8>,
    pub couple_days: u32,
    pub couple_intro: Vec<u8>,
    pub couple_message: Vec<u8>,
    pub couple_ring_name: Vec<u8>,
    pub title_w1: u32,
    pub title_w2: u32,
    pub lucci: u32,
}

/// S->C 70 (`PUserInfoResult::Deserialize` at `0x00ADF740`): opens `CMyPageDialog` via `0x00D6BFF0`
/// (`+0x24 = 0`, `+0x1C = 1`, `+0x20 = local_index`) with KR 00967 static guard layout
/// (`299 + 2 * name.len()` bytes total when profile fields are empty).
pub fn encode_mypage_user_info_70(local_index: u8, name: &[u8]) -> io::Result<Vec<u8>> {
    encode_mypage_user_info_70_with_profile(local_index, name, &MyPageUserInfo70Profile::default())
}

/// S->C 70 own MyPage projection carrying persisted `self_intro`, `show_self_intro`,
/// `title`, `guild`, `couple`, and progression fields.
pub fn encode_mypage_user_info_70_with_profile(
    local_index: u8,
    name: &[u8],
    profile: &MyPageUserInfo70Profile,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    let write_u32s = |out: &mut Writer, count: usize| -> io::Result<()> {
        for _ in 0..count {
            out.u32(0)?;
        }
        Ok(())
    };
    out.u32(0)?; // +0x24 result = 0
    out.u32(1)?; // +0x1c is_own = 1
    out.u8(local_index)?; // +0x20 local_index
    out.string(name)?; // +0x44 real/display name
    out.u8(0)?; // +0x74 gender
    out.string(&profile.self_intro)?; // +0x22c self_intro
    out.string(b"")?; // +0x214 birth
    out.u8(profile.show_self_intro)?; // +0x210 show_self_intro
    out.u32(profile.wins)?; // +0x78 wins
    out.u32(profile.draws)?; // +0x7c draws
    out.u32(profile.losses)?; // +0x80 losses
    out.u32(profile.exp)?; // +0x8c exp
    out.u32(profile.next_exp)?; // +0x90 next_exp
    out.u32(0)?; // +0x94 ladder rank
    out.u8(0)?; // +0x1cd online state (own MyPage ignores)
    write_u32s(&mut out, 2)?; // +0x1d0, +0x1d4
    out.string(b"")?; // +0x1d8
    out.u16(0)?; // +0x1f0
    out.string(b"")?; // +0x1f4
    out.u32(0)?; // +0x20c
    out.u8(0)?;
    out.u8(0)?;
    out.u8(0)?;
    out.u32(0)?;
    out.u8(u8::try_from(profile.level).unwrap_or(u8::MAX))?; // +0xa4 level medal tier (u8)
    write_u32s(&mut out, 5)?;
    out.u8(0)?;
    out.u32(profile.exp)?; // +0x1a0 exp
    out.u32(profile.next_exp)?; // +0x1a4 next_exp
    write_u32s(&mut out, 2)?;
    out.u32(0)?;
    out.u8(0)?;
    write_u32s(&mut out, 4)?;
    out.u8(0)?;
    out.u32(0)?;
    out.u8(0)?;
    write_u32s(&mut out, 6)?;
    out.u8(0)?;
    write_u32s(&mut out, 8)?;
    out.string(&profile.guild_name)?; // +0x244 guild tab name
    out.u16(profile.guild_mark)?; // +0x25c guild mark
    out.string(name)?; // +0x2c display name
    out.string(&profile.guild_name)?; // +0x5c left-panel guild name
    out.u32(u32::from(profile.level))?; // +0x98 left-panel level
    out.u32(profile.lucci)?; // +0x9c left-panel Lucci (CUserPageDlg::Render)
    write_u32s(&mut out, 2)?; // +0x1c4, +0x1c8
    out.u8(0)?;
    out.u32(0)?; // +0x28
    out.u32(profile.couple_ring_id)?; // +0x260 couple ring
    out.u8(0)?;
    out.u8(0)?;
    out.string(&profile.partner_name)?; // +0x268 partner name
    out.u32(profile.couple_days)?; // +0x280 couple days
    out.string(&profile.couple_intro)?; // +0x284 couple intro
    out.string(&profile.couple_message)?; // +0x29c shared couple message
    out.u8(0)?; // +0x2b8 solo level
    out.u32(0)?; // +0x2bc solo exp
    out.u8(u8::from(!profile.couple_ring_name.is_empty()))?; // +0x2c0 has custom couple ring name
    out.string(&profile.couple_ring_name)?; // +0x2c4 couple ring name ([%s])
    write_u32s(&mut out, 2)?;
    out.u8(0)?;
    out.u8(0)?;
    out.u32(0)?;
    out.string(b"")?; // +0x314
    write_u32s(&mut out, 3)?; // +0x2e6 SYSTEMTIME words (12B)
    out.u32(profile.title_w1)?; // +0xc8 title w1
    out.u32(profile.title_w2)?; // +0xcc title w2
    out.u32(0)?;
    out.u8(0)?;
    write_u32s(&mut out, 4)?;
    Ok(out.0)
}

/// Peer user profile fields projected into S→C 70 (`is_own = 0`, `0xADF740` -> `0xD6BFF0` ->
/// `UserPage Dialog` at `0x1331BF0`, `0x1098B30`, `0x108AEF0`, `0x10B3720`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeerUserInfo70 {
    pub name: Vec<u8>,
    pub wins: u32,
    pub draws: u32,
    pub losses: u32,
    pub guild_role: u8,
    pub guild_name: Vec<u8>,
    pub guild_mark: u16,
    pub level: u16,
    pub exp: u32,
    pub next_exp: u32,
    pub equipped_sys_item_ids: Vec<u32>,
}

/// S→C 70 error result (`+0x24 = 1`, `"NotRegisteredId"` at `0xD6BFF0`) when target name is absent.
pub fn encode_user_info_70_not_found() -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u32(1)?;
    Ok(out.0)
}

/// Extended peer profile & online location fields for `S->C 70` (`0x109AF80` / `0x1099F10`).
///
/// `online_state` (`+0x1cd` -> `CUserInfoDlg + 0x42c4` @ `0x109B015..0x109B1D8`):
/// - `0`: `'NotLogged'` (offline)
/// - `1`: `'LoggedInLoginServer'` (connecting to login server — NEVER use for online channel peers!)
/// - `10` (`0x0A`): online in channel (`room_number = 0xFFFF` -> `'UsingChannelWaitRoom'` Lobby,
///   `in_square = true` -> `'UsingChannelSquare'`, `room_number < 0xFFFE` -> `'UsingGameRoom'`)
/// - `11` (`0x0B`): `'LoggedToBnBShopServer'` (in Shop)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PeerUserInfo70Ext {
    pub self_intro: Vec<u8>,
    pub show_self_intro: u8,
    pub online_state: u8,
    pub channel_idx: u32,
    pub square_area_id: u32,
    pub channel_name: Vec<u8>,
    pub room_number: u16,
    pub room_title: Vec<u8>,
    pub in_square: bool,
    pub couple_ring_id: u32,
    pub partner_name: Vec<u8>,
    pub couple_days: u32,
    pub couple_intro: Vec<u8>,
    pub couple_message: Vec<u8>,
    pub couple_ring_name: Vec<u8>,
    pub title_w1: u32,
    pub title_w2: u32,
    pub lucci: u32,
}

impl Default for PeerUserInfo70Ext {
    fn default() -> Self {
        Self::online_lobby_default()
    }
}

impl PeerUserInfo70Ext {
    pub fn online_lobby_default() -> Self {
        Self {
            self_intro: Vec::new(),
            show_self_intro: 1,
            online_state: 10,
            channel_idx: 0,
            square_area_id: 0,
            channel_name: b"Kenh 1".to_vec(),
            room_number: 0xFFFF,
            room_title: Vec::new(),
            in_square: false,
            couple_ring_id: 0,
            partner_name: Vec::new(),
            couple_days: 0,
            couple_intro: Vec::new(),
            couple_message: Vec::new(),
            couple_ring_name: Vec::new(),
            title_w1: 0,
            title_w2: 0,
            lucci: 0,
        }
    }
}

/// S→C 70 peer inspection (`+0x24 = 0`, `+0x1C = 0` with `local_index` omitted per `0xADF77D`).
pub fn encode_peer_user_info_70(peer: &PeerUserInfo70) -> io::Result<Vec<u8>> {
    encode_peer_user_info_70_ext(peer, &PeerUserInfo70Ext::online_lobby_default())
}

/// S→C 70 peer inspection with explicit online location, `self_intro`, `show_self_intro`,
/// `couple`, and `title` fields.
pub fn encode_peer_user_info_70_ext(
    peer: &PeerUserInfo70,
    ext: &PeerUserInfo70Ext,
) -> io::Result<Vec<u8>> {
    let equipped_len = u32::try_from(peer.equipped_sys_item_ids.len())
        .map_err(|_| invalid_input("peer equipped item count overflow"))?;
    let next_exp = peer.next_exp.max(peer.exp.saturating_add(1));
    let mut out = Writer::default();
    let write_u32s = |out: &mut Writer, count: usize| -> io::Result<()> {
        for _ in 0..count {
            out.u32(0)?;
        }
        Ok(())
    };
    out.u32(0)?; // +0x24 result = 0 (OK)
    out.u32(0)?; // +0x1C is_own = 0 (peer UserPage Dialog; omits local_index u8!)
    out.string(&peer.name)?; // +0x44 nickname / real name row (0x133284E)
    out.u8(0)?; // +0x74 gender
    out.string(&ext.self_intro)?; // +0x22c self_intro (@ 0x1098C8C)
    out.string(b"")?; // +0x214 birth
    out.u8(ext.show_self_intro)?; // +0x210 show_self_intro (1 = public, 0 = "Private")
    out.u32(peer.wins)?; // +0x78 wins
    out.u32(peer.draws)?; // +0x7c draws
    out.u32(peer.losses)?; // +0x80 losses
    out.u32(peer.exp)?; // +0x8c current EXP on Tab0 ("Kinh nghiệm: %u / %u" @ 0x1098EEE)
    out.u32(next_exp)?; // +0x90 next EXP on Tab0 (@ 0x1098EFE)
    out.u32(0)?; // +0x94 ladder rank
    out.u8(ext.online_state)?; // +0x1cd online state (10 = channel, 11 = shop, 0 = offline; NEVER guild_role!)
    out.u32(ext.channel_idx)?; // +0x1d0 channel index (@ 0x1099F29 -> CChannelInfo mode)
    out.u32(ext.square_area_id)?; // +0x1d4 square area id (@ 0x1099F4A)
    out.string(&ext.channel_name)?; // +0x1d8 channel display name (@ 0x1099F59 -> LobbySquare_LocationForm)
    out.u16(ext.room_number)?; // +0x1f0 room number (0xFFFF = UsingChannelWaitRoom Lobby, else room_id)
    out.string(&ext.room_title)?; // +0x1f4 room title (@ 0x109A28E -> UsingGameRoom)
    out.u32(u32::from(ext.in_square))?; // +0x20c in_square (@ 0x109A2A9 -> UsingChannelSquare)
    out.u8(0)?; // +0xa0
    out.u8(0)?; // +0xa1
    out.u8(0)?; // +0xa2
    out.u32(0)?; // +0xa8
    out.u8(u8::try_from(peer.level.max(1)).unwrap_or(u8::MAX))?; // +0xa4 level medal icon (sub_1274FB0)
    write_u32s(&mut out, 5)?; // +0xac..+0xc4
    out.u8(0)?; // +0xc0
    out.u32(peer.exp)?; // +0x1a0 current EXP (level tooltip)
    out.u32(next_exp)?; // +0x1a4 next EXP (sub_1275370)
    out.u32(0)?; // +0x1a8
    out.u32(equipped_len)?; // +0xf8 equipped avatar items (0xADF9F0..0xADFACF)
    for &sys_item_id in &peer.equipped_sys_item_ids {
        out.u32(sys_item_id)?;
        out.u8(1)?;
        out.u32(0)?;
        out.u32(0)?;
    }
    out.u32(0)?;
    out.u8(0)?;
    write_u32s(&mut out, 4)?;
    out.u8(0)?;
    out.u32(0)?;
    out.u8(0)?;
    write_u32s(&mut out, 6)?;
    out.u8(0)?;
    write_u32s(&mut out, 8)?;
    out.string(&peer.guild_name)?; // +0x244 Guild tab guild name
    out.u16(peer.guild_mark)?; // +0x25c Guild tab mark
    out.string(&peer.name)?; // +0x2c display name
    out.string(&peer.guild_name)?; // +0x5c left-panel Guild ("Hội") string (@ 0x1331E04 -> 0x1332BE7)
    out.u32(u32::from(peer.level.max(1)))?; // +0x98 left-panel Level ("Cấp") number (@ 0x13320E8 -> 0x1332166)
    out.u32(ext.lucci)?; // +0x9c left-panel Lucci ("VÀNG" @ 0x1331BF0 -> 0x1332540)
    write_u32s(&mut out, 2)?; // +0x1c4, +0x1c8
    out.u8(peer.guild_role)?; // +0x1cc guild role
    out.u32(0)?; // +0x28
    out.u32(ext.couple_ring_id)?; // +0x260 Couple tab ring (@ 0x108AF2D)
    out.u8(0)?; // +0x265
    out.u8(0)?; // +0x264
    out.string(&ext.partner_name)?; // +0x268 Couple tab partner (@ 0x108AF3C)
    out.u32(ext.couple_days)?; // +0x280 Couple days (@ 0x108B260)
    out.string(&ext.couple_intro)?; // +0x284 couple intro
    out.string(&ext.couple_message)?; // +0x29c shared couple message
    out.u8(0)?; // +0x2b8 solo level (@ 0x108B091)
    out.u32(0)?; // +0x2bc solo exp (@ 0x108B0C4)
    out.u8(u8::from(!ext.couple_ring_name.is_empty()))?; // +0x2c0 has custom couple ring name (@ 0x108B122)
    out.string(&ext.couple_ring_name)?; // +0x2c4 couple ring name ([%s] @ 0x108B156)
    write_u32s(&mut out, 2)?; // +0x2dc, +0x2e0
    out.u8(0)?;
    out.u8(0)?;
    out.u32(0)?; // +0x32c vec<u8> len = 0
    out.string(b"")?; // +0x314 scrambled status note (empty -> clean)
    write_u32s(&mut out, 3)?; // +0x2e6 SYSTEMTIME words (12B)
    out.u32(ext.title_w1)?; // +0xc8 title w1
    out.u32(ext.title_w2)?; // +0xcc title w2
    out.u32(0)?;
    out.u8(0)?;
    write_u32s(&mut out, 4)?;
    Ok(out.0)
}

/// C→S 536 (`0x133220E`): `string target_name` emitted when `UserPage Dialog` opens.
pub fn decode_peer_status_query536(body: &[u8]) -> io::Result<Vec<u8>> {
    let mut input = Reader::new(body)?;
    let name = input.string()?;
    input.finish()?;
    Ok(name)
}

/// S→C 253 (`0x1331B00` -> `0x1333B50` -> `CAvatarWnd::OnPacket253` at `0xCCB970`):
/// enables left-panel avatar drawing (`+0xf964 = 1`) with `char_id` (`0..=11`, `4` = Bazzi)
/// and optional equipped `sys_item_id` overlays.
pub fn encode_peer_avatar_253(char_id: u16, equipped_sys_item_ids: &[u32]) -> io::Result<Vec<u8>> {
    let equipped_len = u16::try_from(equipped_sys_item_ids.len())
        .map_err(|_| invalid_input("peer avatar equipped count overflow"))?;
    let mut out = Writer::default();
    out.u8(0)?; // 0xCC9B14: deco slot pair count = 0
    out.u8(0)?; // 0xCC9B80: pet_a
    out.u8(0)?; // 0xCC9B93: pet_b
    out.u8(0)?; // 0xCC9BA6: pet_c
    out.u16(0)?; // 0xCCBA66: level flag color index (0 = Red)
    out.u16(char_id)?; // 0xCCBA85: [this + 0x111c] character index (0 = Dao, 4 = Bazzi)
    out.u16(equipped_len)?; // 0xCCBA9E: equipped sys_item_id count
    for &sys_item_id in equipped_sys_item_ids {
        out.u32(sys_item_id)?;
    }
    out.u16(0)?; // 0xCCBAE4: effect sys_item_id count = 0
    Ok(out.0)
}

/// S→C 746 (`0xD6B604` -> `0x122B7A0`): KR `Width::U32` server-backed game option flags.
/// Must be `kr_wire::write_uint(..., Width::U32)` (NOT raw LE bytes: `[0, 0, 0, 0]` decodes to
/// `0x96CA_5395`, setting bit 0 = 1 and preventing `0x122BC40` from emitting `C→S 776`).
pub fn encode_game_options_746(flags: u32) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u32(flags)?;
    Ok(out.0)
}

/// C→S 776 (`0x122BC40`): `(string user_name, u32 game_option_flags)` emitted on `CGameOptionDlg::OnOK`
/// when server-backed option `0x19` (`OptionDlgRejectLucciPresent` on `Cộng đồng` tab) changes.
pub fn decode_game_options_save_776(body: &[u8]) -> io::Result<(Vec<u8>, u32)> {
    let mut input = Reader::new(body)?;
    let user_name = input.string()?;
    let flags = input.u32()?;
    input.finish()?;
    Ok((user_name, flags))
}

#[cfg(test)]
mod tests;

// Fixed payloads from p466. Field names do not confer inventory authority.
macro_rules! fixed_f4_body {
    ($name:ident, $opcode:literal, $($field:ident: $ty:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct $name {
            $(pub $field: $ty),+
        }

        impl $name {
            pub const OPCODE: u32 = $opcode;

            pub fn decode(body: &[u8]) -> io::Result<Self> {
                let mut input = Reader::new(body)?;
                let packet = Self { $($field: input.$ty()?),+ };
                input.finish()?;
                Ok(packet)
            }

            pub fn encode(&self) -> io::Result<Vec<u8>> {
                let mut out = Writer::default();
                $(out.$ty(self.$field)?;)+
                Ok(out.0)
            }
        }
    };
}

fixed_f4_body!(PetCare583, 583, group: u8, pet_key: u32, material_key: u32, arg: u32);
fixed_f4_body!(PetBag584, 584, group: u8);
fixed_f4_body!(PetBag333, 333, result: u8);
fixed_f4_body!(TitleSelect593, 593, profile: u8, a: u32, b: u32);
fixed_f4_body!(LevelUpChest707, 707, group: u8, item_key: u32);
fixed_f4_body!(PowerUpKit719, 719, group: u8, item_key: u32);
fixed_f4_body!(InstanceReward720, 720, group: u8, item_key: u32);

/// C->S 508 (`0x1174160` / `0x1177B40`): MyPage right-click "Delete item" with password confirmation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemDelete508 {
    pub sys_item_id: u32,
    pub password: Vec<u8>,
    pub ekey_a: Vec<u8>,
    pub ekey_b: Vec<u8>,
}

impl ItemDelete508 {
    pub fn decode_kr00967(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let sys_item_id = r.u32()?;
        let password = r.string()?;
        let ekey_a = if !r.0.is_empty() {
            r.string()?
        } else {
            Vec::new()
        };
        let ekey_b = if !r.0.is_empty() {
            r.string()?
        } else {
            Vec::new()
        };
        r.finish()?;
        Ok(Self {
            sys_item_id,
            password,
            ekey_a,
            ekey_b,
        })
    }
}

/// Guard decisions belong to the client build and shop context. Guessing a
/// layout by parsing until one fits can change the meaning of later fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectGift524Layout {
    pub recipient_flag: bool,
    pub extra_string: bool,
    pub tpa: bool,
    pub item_byte: bool,
    pub final_byte: bool,
}

/// Direct 524 only (literal zero). The 229/4 retry is a separate path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectGift524 {
    pub item_key: u32,
    pub recipient: Vec<u8>,
    pub recipient_flag: Option<u8>,
    pub message: Vec<u8>,
    pub extra_string: Option<Vec<u8>>,
    pub tpa: Option<[Vec<u8>; 2]>,
    pub item_byte: Option<u8>,
    pub final_byte: Option<u8>,
}

impl DirectGift524 {
    pub const OPCODE: u32 = 524;

    pub fn decode(body: &[u8], layout: DirectGift524Layout) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let item_key = input.u32()?;
        let recipient = input.string()?;
        let recipient_flag = input.when(layout.recipient_flag, Reader::u8)?;
        let message = input.string()?;
        let extra_string = input.when(layout.extra_string, Reader::string)?;
        let tpa = input.when(layout.tpa, |input| input.array(Reader::string))?;
        if input.u8()? != 0 {
            return Err(invalid_data("expected direct gift marker"));
        }
        let item_byte = input.when(layout.item_byte, Reader::u8)?;
        let final_byte = input.when(layout.final_byte, Reader::u8)?;
        input.finish()?;
        Ok(Self {
            item_key,
            recipient,
            recipient_flag,
            message,
            extra_string,
            tpa,
            item_byte,
            final_byte,
        })
    }

    pub fn encode(&self, layout: DirectGift524Layout) -> io::Result<Vec<u8>> {
        if layout
            != (DirectGift524Layout {
                recipient_flag: self.recipient_flag.is_some(),
                extra_string: self.extra_string.is_some(),
                tpa: self.tpa.is_some(),
                item_byte: self.item_byte.is_some(),
                final_byte: self.final_byte.is_some(),
            })
        {
            return Err(invalid_input("gift fields do not match guards"));
        }
        let mut out = Writer::default();
        out.u32(self.item_key)?;
        out.string(&self.recipient)?;
        if let Some(flag) = self.recipient_flag {
            out.u8(flag)?;
        }
        out.string(&self.message)?;
        if let Some(value) = &self.extra_string {
            out.string(value)?;
        }
        if let Some(values) = &self.tpa {
            for value in values {
                out.string(value)?;
            }
        }
        out.u8(0)?;
        if let Some(value) = self.item_byte {
            out.u8(value)?;
        }
        if let Some(value) = self.final_byte {
            out.u8(value)?;
        }
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coupon526 {
    pub code: Vec<u8>,
    pub recipient: Vec<u8>,
    pub message: Vec<u8>,
}

impl Coupon526 {
    pub const OPCODE: u32 = 526;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let value = Self {
            code: input.string()?,
            recipient: input.string()?,
            message: input.string()?,
        };
        input.finish()?;
        Ok(value)
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.string(&self.code)?;
        out.string(&self.recipient)?;
        out.string(&self.message)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Coupon236Fields {
    List {
        header: [u8; 8],
        items: Vec<[u32; 4]>,
    },
    ErrorArg(u32),
    /// Branch forwarded to another reader whose layout remains unresolved.
    Opaque(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coupon236 {
    pub status: u8,
    pub fields: Coupon236Fields,
}

fn coupon236_reads_list(status: u8, alternate: bool) -> bool {
    if alternate {
        matches!(status, 1 | 15)
    } else {
        matches!(status, 0 | 3)
    }
}

impl Coupon236 {
    pub const OPCODE: u32 = 236;

    /// `alternate` is the 0x5B64D0 client guard.
    pub fn decode(body: &[u8], alternate: bool) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let status = input.u8()?;
        let fields = if coupon236_reads_list(status, alternate) {
            let count = input.count32()?;
            let header = decode_bytes(input.take(8)?)?
                .try_into()
                .expect("fixed block");
            let items = input.list(count, 16, |input| input.array(Reader::u32))?;
            Coupon236Fields::List { header, items }
        } else if !alternate && status == 9 {
            Coupon236Fields::ErrorArg(input.u32()?)
        } else {
            return Ok(Self {
                status,
                fields: Coupon236Fields::Opaque(input.0.to_vec()),
            });
        };
        input.finish()?;
        Ok(Self { status, fields })
    }

    pub fn encode(&self, alternate: bool) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.status)?;
        let list = coupon236_reads_list(self.status, alternate);
        match &self.fields {
            Coupon236Fields::List { header, items } if list => {
                out.count32(items.len())?;
                out.chunked_bytes(header)?;
                for row in items {
                    for &value in row {
                        out.u32(value)?;
                    }
                }
            }
            Coupon236Fields::ErrorArg(value) if !alternate && self.status == 9 => {
                out.u32(*value)?
            }
            Coupon236Fields::Opaque(bytes) if !list && (alternate || self.status != 9) => {
                out.check_capacity(bytes.len())?;
                out.0.extend_from_slice(bytes);
            }
            _ => return Err(invalid_input("coupon fields do not match status")),
        }
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coupon237 {
    pub result: u8,
    pub arg: u32,
    pub items: Option<Vec<(u32, u32)>>,
}

impl Coupon237 {
    pub const OPCODE: u32 = 237;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let result = input.u8()?;
        let arg = input.u32()?;
        let items = input.when(result == 0, |input| {
            input.list8(8, |input| Ok((input.u32()?, input.u32()?)))
        })?;
        input.finish()?;
        Ok(Self { result, arg, items })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.items.is_some() != (self.result == 0) {
            return Err(invalid_input("coupon result items do not match status"));
        }
        let mut out = Writer::default();
        out.u8(self.result)?;
        out.u32(self.arg)?;
        if let Some(items) = &self.items {
            out.count8(items.len())?;
            for &(a, b) in items {
                out.u32(a)?;
                out.u32(b)?;
            }
        }
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CouponGiftNotice345 {
    pub text: Vec<u8>,
}

impl CouponGiftNotice345 {
    pub const OPCODE: u32 = 345;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let text = input.string()?;
        input.finish()?;
        Ok(Self { text })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.string(&self.text)?;
        Ok(out.0)
    }
}

impl DirectGift524 {
    /// Decodes a KR 00967 Direct Gift `C->S 524` (`0x103D65B`), accepting both
    /// `0xCA4CE0() == 1` (`final_byte` present) and `0xCA4CE0() == 0` (`final_byte` absent).
    pub fn decode_kr00967(body: &[u8]) -> io::Result<Self> {
        let with_final = DirectGift524Layout {
            recipient_flag: false,
            extra_string: true,
            tpa: true,
            item_byte: true,
            final_byte: true,
        };
        if let Ok(gift) = Self::decode(body, with_final) {
            return Ok(gift);
        }
        let without_final = DirectGift524Layout {
            final_byte: false,
            ..with_final
        };
        Self::decode(body, without_final)
    }
}

/// C→S 527 Event Coupon submission (`0xC9B948`: `str serial, [str tpa_name, str tpa_birth]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coupon527 {
    pub serial: Vec<u8>,
    pub tpa_name: Vec<u8>,
    pub tpa_birth: Vec<u8>,
}

impl Coupon527 {
    pub const OPCODE: u32 = 527;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let serial = input.string()?;
        let (tpa_name, tpa_birth) = if input.0.is_empty() {
            (Vec::new(), Vec::new())
        } else {
            (input.string()?, input.string()?)
        };
        input.finish()?;
        Ok(Self {
            serial,
            tpa_name,
            tpa_birth,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.string(&self.serial)?;
        out.string(&self.tpa_name)?;
        out.string(&self.tpa_birth)?;
        Ok(out.0)
    }
}

/// C→S 529 MyPage item sell-back request (`0x11A29EB`: `u32 shop_item_key, u32 slot_or_uid`,
/// plus `str lock_password` when `0x7D2DE0() == 1` @ `0x11A2B52`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopSellBack529 {
    pub shop_item_key: u32,
    pub slot_or_uid: u32,
    pub lock_password: Option<Vec<u8>>,
}

impl ShopSellBack529 {
    pub const OPCODE: u32 = 529;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let shop_item_key = input.u32()?;
        let slot_or_uid = input.u32()?;
        let lock_password = if input.0.is_empty() {
            None
        } else {
            Some(input.string()?)
        };
        input.finish()?;
        Ok(Self {
            shop_item_key,
            slot_or_uid,
            lock_password,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.shop_item_key)?;
        out.u32(self.slot_or_uid)?;
        if let Some(pwd) = &self.lock_password {
            out.string(pwd)?;
        }
        Ok(out.0)
    }
}

/// S→C 244: My Page result for a normal inventory entry (0x1322460).
pub fn sell_result_244(name: &[u8], item_id: u32, refund: u32) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(0)?;
    out.string(name)?;
    out.u32(item_id)?;
    out.u32(0)?;
    out.u32(refund)?;
    Ok(out.0)
}

/// S→C 245 MyPage item sell-back reply (`0xD7AC20`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShopSellResult245 {
    pub local_index: u8,
    pub result: u8,
    pub refunded: Option<(u64, u32, u32)>,
}

impl ShopSellResult245 {
    pub const OPCODE: u32 = 245;

    pub fn ok(local_index: u8, item_uid: u64, refund_lucci: u32, remain_lucci: u32) -> Self {
        Self {
            local_index,
            result: 0,
            refunded: Some((item_uid, refund_lucci, remain_lucci)),
        }
    }

    pub fn error(local_index: u8, result: u8) -> Self {
        Self {
            local_index,
            result: if result == 0 { 4 } else { result },
            refunded: None,
        }
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let local_index = input.u8()?;
        let result = input.u8()?;
        let refunded = input.when(result == 0, |input| {
            Ok((input.u64()?, input.u32()?, input.u32()?))
        })?;
        input.finish()?;
        Ok(Self {
            local_index,
            result,
            refunded,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if self.refunded.is_some() != (self.result == 0) {
            return Err(invalid_input(
                "ShopSellResult245 fields do not match result",
            ));
        }
        let mut out = Writer::default();
        out.u8(self.local_index)?;
        out.u8(self.result)?;
        if let Some((item_uid, refund_lucci, remain_lucci)) = self.refunded {
            out.u64(item_uid)?;
            out.u32(refund_lucci)?;
            out.u32(remain_lucci)?;
        }
        Ok(out.0)
    }
}

/// S→C 230 unread gift notification badge (`0xD6D910`: `u32 unread_count`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GiftCount230 {
    pub unread_count: u32,
}

impl GiftCount230 {
    pub const OPCODE: u32 = 230;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let unread_count = input.u32()?;
        input.finish()?;
        Ok(Self { unread_count })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.unread_count)?;
        Ok(out.0)
    }
}

/// C→S 637 internal slash command (`0x11AB300`: e.g. `"/sc"`, `"UpdateFxItem"` after `535`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlashCommand637 {
    pub command: Vec<u8>,
    pub argument: Vec<u8>,
}

impl SlashCommand637 {
    pub const OPCODE: u32 = 637;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let command = input.string()?;
        let argument = if input.0.is_empty() {
            Vec::new()
        } else {
            input.string()?
        };
        input.finish()?;
        Ok(Self { command, argument })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.string(&self.command)?;
        out.string(&self.argument)?;
        Ok(out.0)
    }
}

/// One entry in C→S 749 WishList / Try-On multi-item purchase (`0x11A4920` + `0x11A5170`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopWishBuyEntry749 {
    pub sub_opcode: u32,
    pub special_strings: Option<[Vec<u8>; 3]>,
    pub item: ShopBuySingle506,
}

/// C→S 749 (`0x2ED` @ `0x11A4920`) player WishList / Avatar Try-On multi-item cart buy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopWishBuy749 {
    pub entries: Vec<ShopWishBuyEntry749>,
}

impl ShopWishBuy749 {
    pub const OPCODE: u32 = 749;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let count = usize::try_from(input.u32()?)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "u32 count"))?;
        if count > 64 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "749 entry count exceeds wishlist limit",
            ));
        }
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let sub_opcode = input.u32()?;
            let special_strings = match sub_opcode {
                506 => None,
                565 => Some([input.string()?, input.string()?, input.string()?]),
                _ => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "unsupported 749 sub_opcode",
                    ));
                }
            };
            let local_index = input.u8()?;
            let item_key = input.u32()?;
            let currency = input.u8()?;
            let is_package = input.bool()?;
            let flag_rent_or_event = input.bool()?;
            let flag_oneplusone = input.bool()?;
            let flag_ca4ce0 = input.bool()?;
            entries.push(ShopWishBuyEntry749 {
                sub_opcode,
                special_strings,
                item: ShopBuySingle506 {
                    local_index,
                    item_key,
                    currency,
                    is_package,
                    flag_rent_or_event,
                    flag_oneplusone,
                    flag_ca4ce0,
                },
            });
        }
        input.finish()?;
        Ok(Self { entries })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.count32(self.entries.len())?;
        for entry in &self.entries {
            out.u32(entry.sub_opcode)?;
            if let Some(strings) = &entry.special_strings {
                for s in strings {
                    out.string(s)?;
                }
            }
            out.u8(entry.item.local_index)?;
            out.u32(entry.item.item_key)?;
            out.u8(entry.item.currency)?;
            out.u8(u8::from(entry.item.is_package))?;
            out.u8(u8::from(entry.item.flag_rent_or_event))?;
            out.u8(u8::from(entry.item.flag_oneplusone))?;
            out.u8(u8::from(entry.item.flag_ca4ce0))?;
        }
        Ok(out.0)
    }
}

/// C→S 223 PetBag equip/unequip (`0x1055B54`: `u32 bag_sub_type, u32 slot_idx`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PetBagEquip223 {
    pub bag_sub_type: u32,
    pub slot_idx: u32,
}

impl PetBagEquip223 {
    pub const OPCODE: u32 = 223;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let bag_sub_type = input.u32()?;
        let slot_idx = input.u32()?;
        input.finish()?;
        Ok(Self {
            bag_sub_type,
            slot_idx,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.bag_sub_type)?;
        out.u32(self.slot_idx)?;
        Ok(out.0)
    }
}

/// S→C 333 PetBag equip confirmation (`0xD72010`: `u8 local_idx, u32 bag_sub_type, u32 slot_idx`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PetBagReply333Full {
    pub local_index: u8,
    pub bag_sub_type: u32,
    pub slot_idx: u32,
}

impl PetBagReply333Full {
    pub const OPCODE: u32 = 333;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let local_index = input.u8()?;
        let bag_sub_type = input.u32()?;
        let slot_idx = input.u32()?;
        input.finish()?;
        Ok(Self {
            local_index,
            bag_sub_type,
            slot_idx,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.local_index)?;
        out.u32(self.bag_sub_type)?;
        out.u32(self.slot_idx)?;
        Ok(out.0)
    }
}

/// C→S 68 `PModifyUserInfo` (`0x1323EC0` / `0xADA890`): saves `self_intro`, `show_self_intro`,
/// `couple_intro`, and optional in-game password change (`is_pwd_changed != 0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModifyUserInfo68 {
    pub local_index: u8,
    pub new_password: Vec<u8>,
    pub real_name: Vec<u8>,
    pub open_real_name: u8,
    pub self_intro: Vec<u8>,
    pub show_self_intro: u8,
    pub email: Vec<u8>,
    pub couple_intro: Vec<u8>,
    pub is_pwd_changed: u8,
}

impl ModifyUserInfo68 {
    pub const OPCODE: u32 = 68;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let local_index = input.u8()?;
        let new_password = input.string()?;
        let real_name = input.string()?;
        let open_real_name = input.u8()?;
        let self_intro = input.string()?;
        let show_self_intro = input.u8()?;
        let email = input.string()?;
        let couple_intro = input.string()?;
        let is_pwd_changed = if input.0.is_empty() { 0 } else { input.u8()? };
        input.finish()?;
        Ok(Self {
            local_index,
            new_password,
            real_name,
            open_real_name,
            self_intro,
            show_self_intro,
            email,
            couple_intro,
            is_pwd_changed,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.local_index)?;
        out.string(&self.new_password)?;
        out.string(&self.real_name)?;
        out.u8(self.open_real_name)?;
        out.string(&self.self_intro)?;
        out.u8(self.show_self_intro)?;
        out.string(&self.email)?;
        out.string(&self.couple_intro)?;
        out.u8(self.is_pwd_changed)?;
        Ok(out.0)
    }
}

/// C→S 64 secondary password request (`0x76BD70`: `u8 mode, str pwd1, [str pwd2]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecondPassword64 {
    pub mode: u8,
    pub password_a: Vec<u8>,
    pub password_b: Option<Vec<u8>>,
}

impl SecondPassword64 {
    pub const OPCODE: u32 = 64;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let mode = input.u8()?;
        let password_a = input.string()?;
        let password_b = if input.0.is_empty() {
            None
        } else {
            Some(input.string()?)
        };
        input.finish()?;
        Ok(Self {
            mode,
            password_a,
            password_b,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.mode)?;
        out.string(&self.password_a)?;
        if let Some(pwd2) = &self.password_b {
            out.string(pwd2)?;
        }
        Ok(out.0)
    }
}

/// S→C 62 secondary password reply (`0xD7C170`: `u8 mode, u8 result, u8 fail_count`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SecondPasswordReply62 {
    pub mode: u8,
    pub result: u8,
    pub fail_count: u8,
}

impl SecondPasswordReply62 {
    pub const OPCODE: u32 = 62;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let mode = input.u8()?;
        let result = input.u8()?;
        let fail_count = input.u8()?;
        input.finish()?;
        Ok(Self {
            mode,
            result,
            fail_count,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.mode)?;
        out.u8(self.result)?;
        out.u8(self.fail_count)?;
        Ok(out.0)
    }
}

/// C→S 215 `XEM HẠNG` leaderboard request (`0x109C7FC`: `u32 rank_type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RankRequest215 {
    pub rank_type: u32,
}

impl RankRequest215 {
    pub const OPCODE: u32 = 215;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let rank_type = input.u32()?;
        input.finish()?;
        Ok(Self { rank_type })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.rank_type)?;
        Ok(out.0)
    }
}

/// S→C 583 `CRankDlg` leaderboard payload (`0xC5CFE0`: `blob32` `CISmartStream` carrying
/// `u32_le count` + `count × (u32_le name_len, raw_name_bytes, u16_le score)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankList583 {
    pub entries: Vec<(Vec<u8>, u16)>,
}

impl RankList583 {
    pub const OPCODE: u32 = 583;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let count = u32::try_from(self.entries.len())
            .map_err(|_| invalid_input("583 rank count overflow"))?;
        let mut raw = Vec::new();
        raw.extend_from_slice(&count.to_le_bytes());
        for (name, score) in &self.entries {
            let len = u32::try_from(name.len())
                .map_err(|_| invalid_input("583 rank name length overflow"))?;
            raw.extend_from_slice(&len.to_le_bytes());
            raw.extend_from_slice(name);
            raw.extend_from_slice(&score.to_le_bytes());
        }
        encode_memory_stream_raw_blob(&raw)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let stream = input.blob()?;
        input.finish()?;
        if stream.len() < 10 || stream[0] != 0x18 || stream[5] != 0 {
            return Err(invalid_data("invalid 583 CISmartStream envelope"));
        }
        let inner_len = u32::from_le_bytes(stream[1..5].try_into().expect("4 bytes")) as usize;
        if 5usize.checked_add(inner_len) != Some(stream.len()) {
            return Err(invalid_data("583 CISmartStream inner length mismatch"));
        }
        let mut cur = &stream[6..];
        let count = u32::from_le_bytes(
            cur.get(..4)
                .ok_or_else(|| invalid_data("583 count truncated"))?
                .try_into()
                .expect("4 bytes"),
        ) as usize;
        cur = &cur[4..];
        if count > cur.len() / 6 {
            return Err(invalid_data("583 rank count exceeds buffer"));
        }
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let name_len = u32::from_le_bytes(
                cur.get(..4)
                    .ok_or_else(|| invalid_data("583 name len truncated"))?
                    .try_into()
                    .expect("4 bytes"),
            ) as usize;
            cur = &cur[4..];
            let (name, rest) = cur
                .split_at_checked(name_len)
                .ok_or_else(|| invalid_data("583 name truncated"))?;
            cur = rest;
            let score = u16::from_le_bytes(
                cur.get(..2)
                    .ok_or_else(|| invalid_data("583 score truncated"))?
                    .try_into()
                    .expect("2 bytes"),
            );
            cur = &cur[2..];
            entries.push((name.to_vec(), score));
        }
        if !cur.is_empty() {
            return Err(invalid_data("trailing bytes in 583 CISmartStream"));
        }
        Ok(Self { entries })
    }
}

/// C→S 639 MyPage / Peer `XEM HẠNG` request (`0x109C2DE` / `0x109C3BB`: `u8 mode` + `str target_name`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonsterRankReq639 {
    pub mode: u8,
    pub target_name: Vec<u8>,
}

impl MonsterRankReq639 {
    pub const OPCODE: u32 = 639;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let mode = input.u8()?;
        let target_name = input.string()?;
        input.finish()?;
        Ok(Self { mode, target_name })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.mode)?;
        out.string(&self.target_name)?;
        Ok(out.0)
    }
}

/// S→C 362 `CMonsterRankDlg` modal payload (`0xD6A84D` + `0x13E58C0`: `blob32` `CISmartStream`
/// carrying `u32_le target_name_len, target_name, u8 mode, u16_le count, count × (u32_le key_len, key, i8 grade)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonsterRankReply362 {
    pub target_name: Vec<u8>,
    pub mode: u8,
    pub entries: Vec<(Vec<u8>, i8)>,
}

impl MonsterRankReply362 {
    pub const OPCODE: u32 = 362;

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let count = u16::try_from(self.entries.len())
            .map_err(|_| invalid_input("362 monster rank count overflow"))?;
        let name_len = u32::try_from(self.target_name.len())
            .map_err(|_| invalid_input("362 target name length overflow"))?;
        let mut raw = Vec::new();
        raw.extend_from_slice(&name_len.to_le_bytes());
        raw.extend_from_slice(&self.target_name);
        raw.push(self.mode);
        raw.extend_from_slice(&count.to_le_bytes());
        for (stage_key, grade) in &self.entries {
            let klen = u32::try_from(stage_key.len())
                .map_err(|_| invalid_input("362 stage key length overflow"))?;
            raw.extend_from_slice(&klen.to_le_bytes());
            raw.extend_from_slice(stage_key);
            raw.push(grade.to_le_bytes()[0]);
        }
        encode_memory_stream_raw_blob(&raw)
    }

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let stream = input.blob()?;
        input.finish()?;
        if stream.len() < 13 || stream[0] != 0x18 || stream[5] != 0 {
            return Err(invalid_data("invalid 362 CISmartStream envelope"));
        }
        let inner_len = u32::from_le_bytes(stream[1..5].try_into().expect("4 bytes")) as usize;
        if 5usize.checked_add(inner_len) != Some(stream.len()) {
            return Err(invalid_data("362 CISmartStream inner length mismatch"));
        }
        let mut cur = &stream[6..];
        let name_len = u32::from_le_bytes(
            cur.get(..4)
                .ok_or_else(|| invalid_data("362 target name len truncated"))?
                .try_into()
                .expect("4 bytes"),
        ) as usize;
        cur = &cur[4..];
        let (target_name, rest) = cur
            .split_at_checked(name_len)
            .ok_or_else(|| invalid_data("362 target name truncated"))?;
        cur = rest;
        let (&mode, rest) = cur
            .split_first()
            .ok_or_else(|| invalid_data("362 mode truncated"))?;
        cur = rest;
        let count = u16::from_le_bytes(
            cur.get(..2)
                .ok_or_else(|| invalid_data("362 count truncated"))?
                .try_into()
                .expect("2 bytes"),
        ) as usize;
        cur = &cur[2..];
        if count > cur.len() / 5 {
            return Err(invalid_data("362 entry count exceeds buffer"));
        }
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let klen = u32::from_le_bytes(
                cur.get(..4)
                    .ok_or_else(|| invalid_data("362 key len truncated"))?
                    .try_into()
                    .expect("4 bytes"),
            ) as usize;
            cur = &cur[4..];
            let (stage_key, rest) = cur
                .split_at_checked(klen)
                .ok_or_else(|| invalid_data("362 key truncated"))?;
            cur = rest;
            let (&g, rest) = cur
                .split_first()
                .ok_or_else(|| invalid_data("362 grade truncated"))?;
            cur = rest;
            entries.push((stage_key.to_vec(), i8::from_le_bytes([g])));
        }
        if !cur.is_empty() {
            return Err(invalid_data("trailing bytes in 362 CISmartStream"));
        }
        Ok(Self {
            target_name: target_name.to_vec(),
            mode,
            entries,
        })
    }
}

/// C→S 12 channel list / move request (`0x82CB47` / `0xD75CA5`: `u32 channel_id`;
/// `0xD47DFD`: `u32(2), u32 channel_type`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelMoveReq12 {
    pub channel_id: u32,
    pub channel_type: Option<u32>,
}

impl ChannelMoveReq12 {
    pub const OPCODE: u32 = 12;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let channel_id = input.u32()?;
        let channel_type = if body.len() == 8 {
            Some(input.u32()?)
        } else {
            None
        };
        input.finish()?;
        Ok(Self {
            channel_id,
            channel_type,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.channel_id)?;
        if let Some(ct) = self.channel_type {
            out.u32(ct)?;
        }
        Ok(out.0)
    }
}

/// C→S 65 `PChannelMovePreReq` (`0x4CCD20`: `[str host_key], u8 local_count, count × (str user_id, u32 token)`, or `0B` probe).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelMovePre65 {
    pub host_key: Option<Vec<u8>>,
    pub users: Vec<(Vec<u8>, u32)>,
}

impl ChannelMovePre65 {
    pub const OPCODE: u32 = 65;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        if body.is_empty() {
            return Ok(Self {
                host_key: None,
                users: Vec::new(),
            });
        }
        let try_parse = |has_host_key: bool| -> io::Result<Self> {
            let mut input = Reader::new(body)?;
            let host_key = input.when(has_host_key, Reader::string)?;
            let count = usize::from(input.u8()?);
            if !(1..=2).contains(&count) {
                return Err(invalid_data("65 local_count out of 1..=2"));
            }
            let mut users = Vec::with_capacity(count);
            for _ in 0..count {
                users.push((input.string()?, input.u32()?));
            }
            input.finish()?;
            Ok(Self { host_key, users })
        };
        try_parse(false).or_else(|_| try_parse(true))
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        if !(1..=2).contains(&self.users.len()) {
            return Err(invalid_input("65 local_count must be 1..=2"));
        }
        let mut out = Writer::default();
        if let Some(host_key) = &self.host_key {
            out.string(host_key)?;
        }
        out.u8(self.users.len() as u8)?;
        for (user_id, token) in &self.users {
            out.string(user_id)?;
            out.u32(*token)?;
        }
        Ok(out.0)
    }
}

/// S→C 63 `PChannelMovePreAck` (`0x4CDEC0`: `u8 ok`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelMovePreAck63 {
    pub ok: bool,
}

impl ChannelMovePreAck63 {
    pub const OPCODE: u32 = 63;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let ok = input.bool()?;
        input.finish()?;
        Ok(Self { ok })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(u8::from(self.ok))?;
        Ok(out.0)
    }
}

/// S→C 603 (`0xD87F20 -> 0x48F500`): MyPage Title string dictionary (`CISmartStream` blob:
/// `u32_le count` + `count × (u32_le title_id, str32 prefix_word, str32 suffix_word, str32 desc)`).
pub const TITLE_DICT_S2C_OPCODE: u32 = 603;

/// S→C 604 (`0xD87FA0`): MyPage unlocked Title roster & equipped `(title_w1, title_w2)` pair.
pub const TITLE_USER_LIST_S2C_OPCODE: u32 = 604;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TitleDictionaryEntry603<'a> {
    pub title_id: u32,
    pub prefix_word: &'a [u8],
    pub suffix_word: &'a [u8],
    pub description: &'a [u8],
}

pub fn encode_title_dictionary_603(entries: &[TitleDictionaryEntry603<'_>]) -> io::Result<Vec<u8>> {
    let count =
        u32::try_from(entries.len()).map_err(|_| invalid_input("603 title count overflow"))?;
    let mut raw = Vec::new();
    raw.extend_from_slice(&count.to_le_bytes());
    for entry in entries {
        raw.extend_from_slice(&entry.title_id.to_le_bytes());
        for s in [entry.prefix_word, entry.suffix_word, entry.description] {
            let slen =
                u32::try_from(s.len()).map_err(|_| invalid_input("603 string length overflow"))?;
            raw.extend_from_slice(&slen.to_le_bytes());
            raw.extend_from_slice(s);
        }
    }
    encode_memory_stream_raw_blob(&raw)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleUnlockedEntry604 {
    pub title_id: u32,
    pub progress: u32,
    pub target: u32,
    pub status: u32,
    pub is_new: u8,
}

pub fn encode_user_titles_604(
    entries: &[TitleUnlockedEntry604],
    equipped_w1: u32,
    equipped_w2: u32,
) -> io::Result<Vec<u8>> {
    let count =
        u32::try_from(entries.len()).map_err(|_| invalid_input("604 title count overflow"))?;
    let mut out = Writer::default();
    out.u8(1)?; // 1 local profile (index 0)
    out.u32(count)?;
    for entry in entries {
        out.u32(entry.title_id)?;
        out.u32(entry.progress)?;
        out.u32(entry.target)?;
        out.u32(entry.status)?;
        out.u8(entry.is_new)?;
        // Obtained TIMESTAMP_STRUCT (`0x14ED9C0`: 6 × u16 + 1 × u32)
        for w in [2026u16, 1, 1, 0, 0, 0] {
            out.u16(w)?;
        }
        out.u32(0)?;
        // Expiry TIMESTAMP_STRUCT (`0x14ED9C0`: 6 × u16 + 1 × u32)
        for w in [2099u16, 12, 31, 0, 0, 0] {
            out.u16(w)?;
        }
        out.u32(0)?;
    }
    out.u32(equipped_w1)?;
    out.u32(equipped_w2)?;
    Ok(out.0)
}

#[cfg(test)]
mod wave2a_deep_f4_wire_tests;
