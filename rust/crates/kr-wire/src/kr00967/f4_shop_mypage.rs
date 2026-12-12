//! KR 00967 mode 2 Shop and MyPage payloads, after frame decryption.
//! Layouts come from the static client records #857, #867, #876, #880 and #885
//! in docs/protocol, with the packet 20 suffix order from #845's evidence.
//! Strings hold native bytes without applying a character set or name policy.
//! These codecs do not establish server admission, ACK pairing or persistence.

use super::{decode_bytes, encode_bytes, inventory::Inventory566, put, uint};
use crate::{FRAME_OVERHEAD, MAX_FRAME_LEN, Width};
use std::{io, num::NonZeroU8};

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

impl Stage20 {
    pub const OPCODE: u32 = 20;
    pub const SHOP_INTENT: u32 = 14;

    pub fn decode(body: &[u8], layout: Stage20Layout) -> io::Result<Self> {
        Self::decode_inner(body, layout, false).map(|(stage, _)| stage)
    }

    /// Decodes S→C 20 including the `0xD8CA80` `list32<u32>` block verified by `p354`.
    pub fn decode_with_d8ca80(body: &[u8], layout: Stage20Layout) -> io::Result<(Self, Vec<u32>)> {
        Self::decode_inner(body, layout, true)
    }

    fn decode_inner(
        body: &[u8],
        layout: Stage20Layout,
        read_d8ca80: bool,
    ) -> io::Result<(Self, Vec<u32>)> {
        let mut input = Reader::new(body)?;
        let local_index = input.u8()?;
        let value_a = input.u8()?;
        let value_b = input.u32()?;
        let remain_lucci = input.u32()?;
        let value_d = input.u32()?;
        let value_e = input.u32()?;
        let extra_profile = input.when(layout.sub_d95c30, |input| {
            Ok(Stage20ExtraProfile {
                tag: input.u8()?,
                words: input.array(Reader::u32)?,
                name: input.string()?,
            })
        })?;
        let sub_ca4ce0 =
            input.when(layout.sub_ca4ce0, |input| Ok((input.bool()?, input.u32()?)))?;
        let sub_8c8270 = input.when(layout.sub_8c8270, Reader::u8)?;
        let block_844760 = input.when(layout.sub_844760, |input| {
            Ok(match NonZeroU8::new(input.u8()?) {
                None => Stage20Block844760::Absent,
                Some(flag) => Stage20Block844760::Present {
                    flag,
                    words: input.array(Reader::u16)?,
                },
            })
        })?;
        let d8ca80_words = if read_d8ca80 {
            input.list32(4, Reader::u32)?
        } else {
            Vec::new()
        };
        let words = input.array(Reader::u32)?;
        let byte = input.u8()?;
        let word = input.u32()?;
        let extra_word = input.when(layout.sub_9c8df0, Reader::u32)?;
        let name = input.string()?;
        let blob = input.blob()?;
        let blobs = input.list32(4, Reader::blob)?;
        let extra_groups = extra_word
            .map(|word| {
                Ok::<_, io::Error>(Stage20ExtraGroups {
                    word,
                    groups: input.list32(8, |input| {
                        Ok(Stage20Group {
                            key: input.u32()?,
                            values: input.list32(4, Reader::u32)?,
                        })
                    })?,
                })
            })
            .transpose()?;
        input.finish()?;
        Ok((
            Self {
                local_index,
                value_a,
                value_b,
                remain_lucci,
                value_d,
                value_e,
                extra_profile,
                sub_ca4ce0,
                sub_8c8270,
                block_844760,
                words,
                byte,
                word,
                name,
                blob,
                blobs,
                extra_groups,
            },
            d8ca80_words,
        ))
    }

    /// Optional fields must match the receiving client's guards.
    pub fn encode(&self) -> io::Result<Vec<u8>> {
        self.encode_inner(None)
    }

    /// Encodes S→C 20 including the `0xD8CA80` `list32<u32>` block verified by `p354`.
    pub fn encode_with_d8ca80(&self, d8ca80_words: &[u32]) -> io::Result<Vec<u8>> {
        self.encode_inner(Some(d8ca80_words))
    }

    fn encode_inner(&self, d8ca80_words: Option<&[u32]>) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.local_index)?;
        out.u8(self.value_a)?;
        for value in [self.value_b, self.remain_lucci, self.value_d, self.value_e] {
            out.u32(value)?;
        }
        if let Some(extra) = &self.extra_profile {
            out.u8(extra.tag)?;
            for word in extra.words {
                out.u32(word)?;
            }
            out.string(&extra.name)?;
        }
        if let Some((flag, word)) = self.sub_ca4ce0 {
            out.u8(flag.into())?;
            out.u32(word)?;
        }
        if let Some(byte) = self.sub_8c8270 {
            out.u8(byte)?;
        }
        match self.block_844760 {
            None => {}
            Some(Stage20Block844760::Absent) => out.u8(0)?,
            Some(Stage20Block844760::Present { flag, words }) => {
                out.u8(flag.get())?;
                for word in words {
                    out.u16(word)?;
                }
            }
        }
        if let Some(d8ca80_words) = d8ca80_words {
            out.count32(d8ca80_words.len())?;
            for &word in d8ca80_words {
                out.u32(word)?;
            }
        }
        for word in self.words {
            out.u32(word)?;
        }
        out.u8(self.byte)?;
        out.u32(self.word)?;
        if let Some(extra) = &self.extra_groups {
            out.u32(extra.word)?;
        }
        out.string(&self.name)?;
        out.blob(&self.blob)?;
        out.count32(self.blobs.len())?;
        for blob in &self.blobs {
            out.blob(blob)?;
        }
        if let Some(extra) = &self.extra_groups {
            out.count32(extra.groups.len())?;
            for group in &extra.groups {
                out.u32(group.key)?;
                out.count32(group.values.len())?;
                for &value in &group.values {
                    out.u32(value)?;
                }
            }
        }
        Ok(out.0)
    }
}

/// One selected catalog record as written by 0x10723F0. Ambiguous fields
/// are named by their catalog offsets; no price or currency policy is applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopBuyRecord535 {
    pub key: u32,
    pub value_d4: u32,
    pub metadata: u32,
    pub quantity: u32,
    pub days: u32,
    pub base_price: u32,
    pub reference_price: u32,
    pub value_50: u32,
    pub currency: u8,
    pub value_128: u8,
    pub name: Vec<u8>,
    pub extra: Vec<u8>,
}

impl ShopBuyRecord535 {
    const MIN_LEN: usize = 8 * 4 + 2 + 2 * 2;

    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        Ok(Self {
            key: input.u32()?,
            value_d4: input.u32()?,
            metadata: input.u32()?,
            quantity: input.u32()?,
            days: input.u32()?,
            base_price: input.u32()?,
            reference_price: input.u32()?,
            value_50: input.u32()?,
            currency: input.u8()?,
            value_128: input.u8()?,
            name: input.string()?,
            extra: input.string()?,
        })
    }

    fn write(&self, out: &mut Writer) -> io::Result<()> {
        for word in [
            self.key,
            self.value_d4,
            self.metadata,
            self.quantity,
            self.days,
            self.base_price,
            self.reference_price,
            self.value_50,
        ] {
            out.u32(word)?;
        }
        out.u8(self.currency)?;
        out.u8(self.value_128)?;
        out.string(&self.name)?;
        out.string(&self.extra)
    }
}

/// C→S 535 purchase request for the selected records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopBuy535 {
    pub stage_context: u32,
    pub records: Vec<ShopBuyRecord535>,
}

/// C→S 506 single-item Shop purchase (`0x11A4270 -> 0x11A5170`).
pub const SHOP_BUY_SINGLE_C2S_OPCODE: u32 = 506;

/// C→S 506 single-item Shop purchase request (`10B` wire payload).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShopBuySingle506 {
    pub local_index: u8,
    pub item_key: u32,
    pub currency: u8,
    pub is_package: bool,
    pub flag_rent_or_event: bool,
    pub flag_oneplusone: bool,
    pub flag_ca4ce0: bool,
}

impl ShopBuySingle506 {
    pub const OPCODE: u32 = SHOP_BUY_SINGLE_C2S_OPCODE;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let local_index = input.u8()?;
        let item_key = input.u32()?;
        let currency = input.u8()?;
        let is_package = input.bool()?;
        let flag_rent_or_event = input.bool()?;
        let flag_oneplusone = input.bool()?;
        let flag_ca4ce0 = input.bool()?;
        input.finish()?;
        Ok(Self {
            local_index,
            item_key,
            currency,
            is_package,
            flag_rent_or_event,
            flag_oneplusone,
            flag_ca4ce0,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.local_index)?;
        out.u32(self.item_key)?;
        out.u8(self.currency)?;
        out.u8(u8::from(self.is_package))?;
        out.u8(u8::from(self.flag_rent_or_event))?;
        out.u8(u8::from(self.flag_oneplusone))?;
        out.u8(u8::from(self.flag_ca4ce0))?;
        Ok(out.0)
    }
}

impl ShopBuy535 {
    pub const OPCODE: u32 = 535;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let stage_context = input.u32()?;
        let records = input.list32(ShopBuyRecord535::MIN_LEN, ShopBuyRecord535::read)?;
        input.finish()?;
        Ok(Self {
            stage_context,
            records,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.stage_context)?;
        out.count32(self.records.len())?;
        for record in &self.records {
            record.write(&mut out)?;
        }
        Ok(out.0)
    }
}

/// Layout of result 4 when the client reaches and confirms the gift retry dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShopGiftRetryLayout {
    pub sub_5705c0: bool,
    pub sub_1041a00: bool,
}

/// External client state for the S→C 229 Shop reader (#885).
/// Default describes a branch with all guarded reads absent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShopBuy229Layout {
    /// 0x9C8DF0 enables the bool and item key on results 0/2/37/47/48.
    pub item_preview: bool,
    /// Combined 0x4961E0, 0x1220830 and catalog condition 0x11E8F70.
    /// Result 47 never reads the counted entries, even with these guards set.
    pub entries: bool,
    /// None when the dialog path does not read the retry fields.
    pub gift_retry: Option<ShopGiftRetryLayout>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShopBuy229Fields {
    None,
    Item {
        preview: Option<(bool, u32)>,
        words: [u16; 8],
        entries: Option<Vec<(u32, u64)>>,
    },
    GiftRetry {
        key: u32,
        recipient: Vec<u8>,
        message: Vec<u8>,
        password: Option<Vec<u8>>,
        tpa: Option<[Vec<u8>; 2]>,
    },
    Word(u32),
    MultipleBuy(bool),
}

#[derive(Clone, Copy)]
enum BuyResultLayout {
    Empty,
    Item,
    Gift,
    Word,
    Multiple,
}

fn buy_result_layout(result: u8) -> Option<BuyResultLayout> {
    use BuyResultLayout::*;
    let layout = match result {
        0 | 2 | 37 | 47 | 48 => Item,
        4 => Gift,
        6 | 9 | 15 | 24 => Word,
        60 => Multiple,
        1
        | 3
        | 5
        | 7
        | 8
        | 10..=14
        | 16..=23
        | 25..=32
        | 34..=36
        | 38..=43
        | 45
        | 46
        | 49..=59
        | 61
        | 63..=71 => Empty,
        _ => return None,
    };
    Some(layout)
}

/// S→C 229 Shop result. A result code only identifies a client reader branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopBuy229 {
    pub result: u8,
    pub fields: ShopBuy229Fields,
}

impl ShopBuy229 {
    pub const OPCODE: u32 = 229;

    pub fn decode(body: &[u8], layout: ShopBuy229Layout) -> io::Result<Self> {
        use ShopBuy229Fields::*;
        let mut input = Reader::new(body)?;
        let result = input.u8()?;
        let branch =
            buy_result_layout(result).ok_or_else(|| invalid_data("unknown Shop result code"))?;
        let fields = match branch {
            BuyResultLayout::Empty => None,
            BuyResultLayout::Item => Item {
                preview: input.when(layout.item_preview, |input| {
                    Ok((input.bool()?, input.u32()?))
                })?,
                words: input.array(Reader::u16)?,
                entries: input.when(layout.entries && result != 47, |input| {
                    input.list32(12, |input| Ok((input.u32()?, input.u64()?)))
                })?,
            },
            BuyResultLayout::Gift => {
                if let Some(gift) = layout.gift_retry {
                    GiftRetry {
                        key: input.u32()?,
                        recipient: input.string()?,
                        message: input.string()?,
                        password: input.when(gift.sub_5705c0, Reader::string)?,
                        tpa: input.when(gift.sub_1041a00, |input| input.array(Reader::string))?,
                    }
                } else {
                    None
                }
            }
            BuyResultLayout::Word => Word(input.u32()?),
            BuyResultLayout::Multiple => MultipleBuy(input.bool()?),
        };
        input.finish()?;
        Ok(Self { result, fields })
    }

    /// Checks the result and field shape against the receiving client's guards.
    pub fn encode(&self, layout: ShopBuy229Layout) -> io::Result<Vec<u8>> {
        use ShopBuy229Fields::*;
        let mut out = Writer::default();
        let branch = buy_result_layout(self.result)
            .ok_or_else(|| invalid_input("unknown Shop result code"))?;
        out.u8(self.result)?;
        match (branch, &self.fields) {
            (BuyResultLayout::Empty, None) => {}
            (BuyResultLayout::Gift, None) if layout.gift_retry.is_none() => {}
            (
                BuyResultLayout::Item,
                Item {
                    preview,
                    words,
                    entries,
                },
            ) if preview.is_some() == layout.item_preview
                && entries.is_some() == (layout.entries && self.result != 47) =>
            {
                if let Some((flag, key)) = preview {
                    out.u8((*flag).into())?;
                    out.u32(*key)?;
                }
                for &word in words {
                    out.u16(word)?;
                }
                if let Some(entries) = entries {
                    out.count32(entries.len())?;
                    for &(key, value) in entries {
                        out.u32(key)?;
                        out.u64(value)?;
                    }
                }
            }
            (
                BuyResultLayout::Gift,
                GiftRetry {
                    key,
                    recipient,
                    message,
                    password,
                    tpa,
                },
            ) if layout.gift_retry
                == Some(ShopGiftRetryLayout {
                    sub_5705c0: password.is_some(),
                    sub_1041a00: tpa.is_some(),
                }) =>
            {
                out.u32(*key)?;
                out.string(recipient)?;
                out.string(message)?;
                if let Some(password) = password {
                    out.string(password)?;
                }
                if let Some(tpa) = tpa {
                    for value in tpa {
                        out.string(value)?;
                    }
                }
            }
            (BuyResultLayout::Word, Word(word)) => out.u32(*word)?,
            (BuyResultLayout::Multiple, MultipleBuy(ok)) => out.u8((*ok).into())?,
            _ => return Err(invalid_input("Shop result fields do not match the branch")),
        }
        Ok(out.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MyPageEquip519Extra {
    pub catalog_value: u8,
    pub derived_value: u8,
}

/// C→S 519 equip/clear writer. Token 0 is used by the cleanup path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyPageEquip519 {
    pub index: u8,
    pub slot: u8,
    pub token: u32,
    pub name: Vec<u8>,
    pub extra: Option<MyPageEquip519Extra>,
}

impl MyPageEquip519 {
    pub const OPCODE: u32 = 519;

    /// `has_extra` is the writer's 0x8750F0 guard outcome.
    pub fn decode(body: &[u8], has_extra: bool) -> io::Result<Self> {
        let mut input = Reader::new(body)?;
        let index = input.u8()?;
        let slot = input.u8()?;
        let token = input.u32()?;
        let name = input.string()?;
        let extra = input.when(has_extra, |input| {
            Ok(MyPageEquip519Extra {
                catalog_value: input.u8()?,
                derived_value: input.u8()?,
            })
        })?;
        input.finish()?;
        Ok(Self {
            index,
            slot,
            token,
            name,
            extra,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.index)?;
        out.u8(self.slot)?;
        out.u32(self.token)?;
        out.string(&self.name)?;
        if let Some(extra) = self.extra {
            out.u8(extra.catalog_value)?;
            out.u8(extra.derived_value)?;
        }
        Ok(out.0)
    }
}

/// Whether either uncharacterized guarded block occurs in a 235 payload.
/// The caller must know both blocks are absent before applying this codec.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MyPage235Layout {
    pub sub_11dc4a0: bool,
    pub sub_11dc4e0: bool,
}

impl MyPage235Layout {
    fn check(self) -> io::Result<()> {
        if self.sub_11dc4a0 || self.sub_11dc4e0 {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "guarded MyPage 235 block layout is unknown",
            ));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyPage235Extended {
    pub flag: NonZeroU8,
    pub value: u32,
    pub strings: [Vec<u8>; 2],
}

/// MyPage inventory record. Neutral names retain the static reader order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyPage235Record {
    pub extended: Option<MyPage235Extended>,
    pub a: u32,
    pub b: u8,
    pub words: [u32; 3],
    pub c: u8,
    pub d: u8,
    pub e: u16,
    pub strings: [Vec<u8>; 2],
}

impl MyPage235Record {
    const MIN_LEN: usize = 1 + 4 + 1 + 3 * 4 + 2 + 2 + 2 * 2;

    fn read(input: &mut Reader<'_>) -> io::Result<Self> {
        let extended = match NonZeroU8::new(input.u8()?) {
            None => None,
            Some(flag) => Some(MyPage235Extended {
                flag,
                value: input.u32()?,
                strings: input.array(Reader::string)?,
            }),
        };
        Ok(Self {
            extended,
            a: input.u32()?,
            b: input.u8()?,
            words: input.array(Reader::u32)?,
            c: input.u8()?,
            d: input.u8()?,
            e: input.u16()?,
            strings: input.array(Reader::string)?,
        })
    }

    fn write(&self, out: &mut Writer) -> io::Result<()> {
        if let Some(extended) = &self.extended {
            out.u8(extended.flag.get())?;
            out.u32(extended.value)?;
            for value in &extended.strings {
                out.string(value)?;
            }
        } else {
            out.u8(0)?;
        }
        out.u32(self.a)?;
        out.u8(self.b)?;
        for word in self.words {
            out.u32(word)?;
        }
        out.u8(self.c)?;
        out.u8(self.d)?;
        out.u16(self.e)?;
        for value in &self.strings {
            out.string(value)?;
        }
        Ok(())
    }
}

/// S→C 235 MyPage inventory data and reopen/refresh tail, with the two
/// uncharacterized guarded blocks absent. No 519 ACK pairing is established.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MyPageInventory235 {
    pub groups: Vec<Vec<MyPage235Record>>,
    pub tail: u8,
}

impl MyPageInventory235 {
    pub const OPCODE: u32 = 235;

    pub fn decode(body: &[u8], layout: MyPage235Layout) -> io::Result<Self> {
        layout.check()?;
        let mut input = Reader::new(body)?;
        let groups = input.list8(1, |input| {
            input.list8(MyPage235Record::MIN_LEN, MyPage235Record::read)
        })?;
        let tail = input.u8()?;
        input.finish()?;
        Ok(Self { groups, tail })
    }

    pub fn encode(&self, layout: MyPage235Layout) -> io::Result<Vec<u8>> {
        layout.check()?;
        let mut out = Writer::default();
        out.count8(self.groups.len())?;
        for group in &self.groups {
            out.count8(group.len())?;
            for record in group {
                record.write(&mut out)?;
            }
        }
        out.u8(self.tail)?;
        Ok(out.0)
    }
}

/// C→S 566 notification from the type-35 catalog branch. Type 35 is not
/// serialized, and the single index byte is not an equip/unequip command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MyPageType35Notification566 {
    pub index: u8,
}

impl MyPageType35Notification566 {
    pub const OPCODE: u32 = Inventory566::OPCODE;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        Ok(Self {
            index: Inventory566::decode(body)?.a,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        Inventory566 { a: self.index }.encode()
    }
}

pub const SHOP_STOCK_S2C_OPCODE: u32 = 64;
pub const SHOP_PACKAGEMAP_S2C_OPCODE: u32 = 65;
pub const SHOP_STRINGTABLE_S2C_OPCODE: u32 = 231;
pub const SHOP_PRODUCT_S2C_OPCODE: u32 = 406;
pub const SHOP_SERVER_TIME_S2C_OPCODE: u32 = 564;
pub const SHOP_CATEGORIES_S2C_OPCODE: u32 = 675;
pub const MYPAGE_USER_INFO_S2C_OPCODE: u32 = 70;

/// Default KR 00967 Shop category/sub-category tree (`(cat_id, sub_id, cp949_name)`):
/// 38 entries covering the 5 top-level tabs (`0, 1, 2, 3, 6`), `(0, 1)` default home required
/// by `0x01A30360`, `(1..3, 1)` `"전체"` buckets populated by `0x011B33F3`, and the 29 active
/// `(cat_id, sub_id)` pairs in `fxstock0..3.ini` for `S->C 675` (`0x0107ECC0` -> `0x0119C590`).
pub const DEFAULT_KR00967_SHOP_CATEGORIES: &[(u32, u32, &[u8])] = &[
    (0, 0, &[0xc3, 0xdf, 0xc3, 0xb5]),
    (0, 1, &[0xc3, 0xdf, 0xc3, 0xb5]),
    (0, 2, &[0xbd, 0xc5, 0xbb, 0xf3]),
    (0, 3, &[0xc0, 0xce, 0xb1, 0xe2]),
    (0, 4, &[0xc6, 0xd0, 0xc5, 0xb0, 0xc1, 0xf6]),
    (0, 5, &[0xb7, 0xe7, 0xc2, 0xee]),
    (0, 6, &[0xbc, 0xb1, 0xb9, 0xb0]),
    (0, 7, &[0xbb, 0xc7, 0xb3, 0xa2]),
    (0, 8, &[0xba, 0xce, 0xbd, 0xba, 0xc5, 0xcd]),
    (1, 0, &[0xb0, 0xd4, 0xc0, 0xd3]),
    (1, 1, &[0xc0, 0xfc, 0xc3, 0xbc]),
    (1, 2, &[0xb9, 0xe6, 0xc0, 0xe5]),
    (1, 3, &[0xb9, 0xd9, 0xb4, 0xc3]),
    (1, 4, &[0xb1, 0xe2, 0xb4, 0xc9]),
    (1, 5, &[0xb3, 0xac, 0xbd, 0xc3]),
    (1, 6, &[0xc4, 0xbf, 0xc7, 0xc3]),
    (1, 7, &[0xc6, 0xea]),
    (2, 0, &[0xc4, 0xb3, 0xb8, 0xaf, 0xc5, 0xcd]),
    (2, 1, &[0xc0, 0xfc, 0xc3, 0xbc]),
    (2, 2, &[0xb9, 0xb0, 0xc7, 0xb3, 0xbc, 0xb1]),
    (2, 3, &[0xc4, 0xb3, 0xb8, 0xaf, 0xc5, 0xcd]),
    (2, 4, &[0xb8, 0xf0, 0xc0, 0xda]),
    (2, 5, &[0xbf, 0xca]),
    (2, 6, &[0xbe, 0xf3, 0xb1, 0xbc]),
    (2, 7, &[0xb3, 0xaf, 0xb0, 0xb3]),
    (2, 8, &[0xbc, 0xbc, 0xc6, 0xae]),
    (2, 9, &[0xc8, 0xbf, 0xb0, 0xfa]),
    (3, 0, &[0xc4, 0xa1, 0xc0, 0xe5]),
    (3, 1, &[0xc0, 0xfc, 0xc3, 0xbc]),
    (3, 2, &[0xb9, 0xe8, 0xb0, 0xe6]),
    (3, 3, &[0xb1, 0xea, 0xb9, 0xdf]),
    (3, 4, &[0xb9, 0xd9, 0xb4, 0xda]),
    (3, 5, &[0xc0, 0xcc, 0xc6, 0xe5, 0xc6, 0xae]),
    (3, 6, &[0xbe, 0xc6, 0xc0, 0xcc, 0xb5, 0xf0]),
    (3, 7, &[0xb0, 0xe8, 0xb1, 0xde]),
    (3, 8, &[0xc8, 0xbf, 0xb0, 0xfa]),
    (6, 0, &[0xbc, 0xbc, 0xc6, 0xae]),
    (6, 1, &[0xbc, 0xbc, 0xc6, 0xae]),
];

/// `adler32(0, inner)` stream checksums (`CMemoryStream + 0x14`, `0x014EA760`)
/// for KR 00967 `fxstock0..3.ini` and `packagemap.ini`.
pub const KR00967_FXSTOCK_STREAM_CHECKSUMS: [u32; 4] =
    [0x0432_be8b, 0xf57e_9cc9, 0xa277_f5ea, 0x15f8_57d9];
pub const KR00967_PACKAGEMAP_STREAM_CHECKSUM: u32 = 0xfb22_5c8c;

/// `adler32(0, inner)` stream checksums for shipped `pha-d-l10n-pack-v9` 949x
/// Vietnamese and English `fxstock0..3.ini` files, allowing standalone S1 servers
/// (which carry zero client `.ini` files) to preserve local localized Shop stock.
pub const VI949X_FXSTOCK_STREAM_CHECKSUMS: [u32; 4] =
    [0xfd32_15eb, 0xbd37_2287, 0x6174_e9aa, 0x53ca_fe25];
pub const EN949X_FXSTOCK_STREAM_CHECKSUMS: [u32; 4] =
    [0x95db_1b24, 0xf03c_dd5d, 0xcfff_207c, 0xf7f7_3f31];

/// Localized Vietnamese (`949x-vi`) 38-entry Shop category tree (`S->C 675`).
pub const DEFAULT_VI949X_SHOP_CATEGORIES: &[(u32, u32, &[u8])] = &[
    (
        0,
        0,
        &[0xc7, 0x9d, 0xd2, 0x78, 0x20, 0x78, 0x75, 0xd2, 0x56, 0x74],
    ),
    (
        0,
        1,
        &[0xc7, 0x9d, 0xd2, 0x78, 0x20, 0x78, 0x75, 0xd2, 0x56, 0x74],
    ),
    (0, 2, &[0x4d, 0xd2, 0x98, 0x69]),
    (0, 3, &[0x48, 0x6f, 0x74]),
    (0, 4, &[0x47, 0xc7, 0x83, 0x69]),
    (0, 5, &[0x56, 0xc7, 0x4c, 0x4e, 0x47]),
    (0, 6, &[0x51, 0x75, 0xc7, 0x6c]),
    (0, 7, &[0x51, 0x75, 0x61, 0x79]),
    (0, 8, &[0x42, 0x6f, 0x6f, 0x73, 0x74]),
    (
        1,
        0,
        &[0x54, 0x72, 0xc7, 0x82, 0x20, 0x63, 0x68, 0xc9, 0x6e, 0x69],
    ),
    (1, 1, &[0x54, 0xd2, 0x56, 0x74, 0x20, 0x63, 0xd2, 0x54]),
    (1, 2, &[0x43, 0x68, 0xd3, 0x44]),
    (1, 3, &[0x4b, 0x69, 0x6d]),
    (
        1,
        4,
        &[0x54, 0x69, 0xd2, 0x84, 0x6e, 0x20, 0xc7, 0x78, 0x63, 0x68],
    ),
    (1, 5, &[0x43, 0xc7, 0x6d]),
    (1, 6, &[0xc7, 0x9d, 0xc7, 0x84, 0x69]),
    (1, 7, &[0x50, 0x65, 0x74]),
    (
        2,
        0,
        &[0x4e, 0x68, 0xc7, 0x6e, 0x6e, 0x20, 0x76, 0xd2, 0x64, 0x74],
    ),
    (2, 1, &[0x54, 0x2e, 0x63, 0xd2, 0x54]),
    (2, 2, b"Boom"),
    (2, 3, &[0x4e, 0x56]),
    (2, 4, &[0x4e, 0xc7, 0x83, 0x6e]),
    (2, 5, &[0xc7, 0x4d, 0x6f]),
    (2, 6, &[0x4d, 0xd2, 0x6e, 0x74]),
    (2, 7, &[0x43, 0xc7, 0x6d, 0x6e, 0x68]),
    (2, 8, &[0x42, 0xd2, 0x96]),
    (2, 9, &[0x48, 0x2e, 0xd3, 0x46, 0x6e, 0x67]),
    (
        3,
        0,
        &[0x54, 0x72, 0x61, 0x6e, 0x67, 0x20, 0x74, 0x72, 0xc7, 0x78],
    ),
    (3, 1, &[0x54, 0xd2, 0x56, 0x74, 0x20, 0x63, 0xd2, 0x54]),
    (3, 2, &[0x4e, 0xd2, 0x78, 0x6e]),
    (3, 3, &[0x43, 0xd2, 0x9a]),
    (3, 4, &[0x53, 0xc7, 0x6c, 0x6e]),
    (3, 5, &[0x48, 0x2e, 0xd3, 0x46, 0x6e, 0x67]),
    (3, 6, &[0x49, 0x44]),
    (3, 7, &[0x43, 0xd2, 0x56, 0x70]),
    (3, 8, &[0x4b, 0x68, 0xc7, 0x6d, 0x63]),
    (6, 0, &[0x42, 0xd2, 0x96, 0x20, 0xa9, 0xa2, 0xd2, 0x90]),
    (6, 1, &[0x42, 0xd2, 0x96, 0x20, 0xa9, 0xa2, 0xd2, 0x90]),
];

/// Localized English (`949x-en`) 38-entry Shop category tree (`S->C 675`).
pub const DEFAULT_EN949X_SHOP_CATEGORIES: &[(u32, u32, &[u8])] = &[
    (0, 0, b"Featured"),
    (0, 1, b"Featured"),
    (0, 2, b"New"),
    (0, 3, b"Hot"),
    (0, 4, b"Pack"),
    (0, 5, b"Lucci"),
    (0, 6, b"Gift"),
    (0, 7, b"Draw"),
    (0, 8, b"Boost"),
    (1, 0, b"Game"),
    (1, 1, b"All"),
    (1, 2, b"Host"),
    (1, 3, b"Needle"),
    (1, 4, b"Utility"),
    (1, 5, b"Fish"),
    (1, 6, b"Couple"),
    (1, 7, b"Pet"),
    (2, 0, b"Character"),
    (2, 1, b"All"),
    (2, 2, b"Bomb"),
    (2, 3, b"Char"),
    (2, 4, b"Hat"),
    (2, 5, b"Top"),
    (2, 6, b"Face"),
    (2, 7, b"Wing"),
    (2, 8, b"Set"),
    (2, 9, b"FX"),
    (3, 0, b"Decor"),
    (3, 1, b"All"),
    (3, 2, b"BG"),
    (3, 3, b"Flag"),
    (3, 4, b"Floor"),
    (3, 5, b"FX"),
    (3, 6, b"ID"),
    (3, 7, b"Tier"),
    (3, 8, b"Bonus"),
    (6, 0, b"Set"),
    (6, 1, b"Set"),
];

/// Locale selector for standalone servers without a mounted client `ssi1` directory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShopFallbackLocale {
    Ko,
    Vi,
    En,
}

impl ShopFallbackLocale {
    pub fn from_tag(tag: &str) -> Option<Self> {
        let trimmed = tag.trim();
        if trimmed.eq_ignore_ascii_case("vi") || trimmed.eq_ignore_ascii_case("vn") {
            Some(Self::Vi)
        } else if trimmed.eq_ignore_ascii_case("en") {
            Some(Self::En)
        } else if trimmed.eq_ignore_ascii_case("ko") || trimmed.eq_ignore_ascii_case("kr") {
            Some(Self::Ko)
        } else {
            None
        }
    }

    pub const fn fxstock_checksums(self) -> &'static [u32; 4] {
        match self {
            Self::Ko => &KR00967_FXSTOCK_STREAM_CHECKSUMS,
            Self::Vi => &VI949X_FXSTOCK_STREAM_CHECKSUMS,
            Self::En => &EN949X_FXSTOCK_STREAM_CHECKSUMS,
        }
    }

    pub const fn shop_categories(self) -> &'static [(u32, u32, &'static [u8])] {
        match self {
            Self::Ko => DEFAULT_KR00967_SHOP_CATEGORIES,
            Self::Vi => DEFAULT_VI949X_SHOP_CATEGORIES,
            Self::En => DEFAULT_EN949X_SHOP_CATEGORIES,
        }
    }
}

/// Adler-32 with initial seed `0` (`s1 = 0, s2 = 0`), matching `0x00405E70(0, buf, len)`
/// used by `CA.exe` for `ssi1` file headers and `[CMemoryStream + 0x14]`.
pub fn adler32_seed0(bytes: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65_521;
    let mut s1 = 0u32;
    let mut s2 = 0u32;
    for &b in bytes {
        s1 = (s1 + u32::from(b)) % MOD_ADLER;
        s2 = (s2 + s1) % MOD_ADLER;
    }
    (s2 << 16) | s1
}

/// Parsed KR 00967 `ssi1` Shop cache file (`b"ssi1" + u32 file_crc + CMemoryStream`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ssi1Stream {
    pub file_crc: u32,
    pub stream_checksum: u32,
    pub stream_bytes: Vec<u8>,
}

/// Parse and verify a KR 00967 `ssi1` Shop cache file against its header CRC and
/// `CMemoryStream` length (`0x18` magic + `u32 inner_len` + `inner`).
pub fn parse_ssi1_stream(bytes: &[u8]) -> io::Result<Ssi1Stream> {
    if bytes.len() < 14 || bytes.len() > MAX_FRAME_LEN {
        return Err(invalid_data("ssi1 file size out of bounds"));
    }
    if &bytes[..4] != b"ssi1" {
        return Err(invalid_data("invalid ssi1 magic"));
    }
    let file_crc = u32::from_le_bytes(
        bytes[4..8]
            .try_into()
            .map_err(|_| invalid_data("ssi1 crc"))?,
    );
    let stream_bytes = &bytes[8..];
    if adler32_seed0(stream_bytes) != file_crc {
        return Err(invalid_data("ssi1 file crc mismatch"));
    }
    if stream_bytes[0] != 0x18 {
        return Err(invalid_data("invalid CMemoryStream magic"));
    }
    let inner_len = u32::from_le_bytes(
        stream_bytes[1..5]
            .try_into()
            .map_err(|_| invalid_data("CMemoryStream len"))?,
    ) as usize;
    if inner_len == 0 || 5usize.checked_add(inner_len) != Some(stream_bytes.len()) {
        return Err(invalid_data("CMemoryStream inner length mismatch"));
    }
    let stream_checksum = adler32_seed0(&stream_bytes[5..]);
    Ok(Ssi1Stream {
        file_crc,
        stream_checksum,
        stream_bytes: stream_bytes.to_vec(),
    })
}

/// Authoritative item currency and base price parsed from `fxstock0..3.ini`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FxStockPriceEntry {
    pub key: u32,
    pub currency: u8,
    pub price: u32,
}

/// S→C 51 (`0x33`) `CSysItem` catalog delivery opcode (`sub_D6D7E0 -> sub_11E1470`).
pub const SYS_ITEM_CATALOG_S2C_OPCODE: u32 = 51;

/// One `CSysItem` record carried in an S→C 51 `CMemoryStream` chunk (`sub_11DFAF0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SysItemCatalogRecord {
    pub item_id: u32,
    pub item_type: u8,
    pub icon: Vec<u8>,
    pub field_56: u32,
    pub field_68: u32,
    pub field_80: u32,
    pub name: Vec<u8>,
    pub rarity_grade: u8,
    pub field_128: u16,
    pub field_140: u8,
}

struct FxStockParsedRecord<'a> {
    key: u32,
    item_type: u8,
    name: &'a [u8],
    item_id: u32,
    bundle_count: u32,
    rental_days: u16,
    icon: &'a [u8],
    price: u32,
    ref_price: u32,
    currency: u8,
    char_hint: u16,
    shop_tab: [u8; 2],
}

/// Server-side Shop item metadata parsed from KR 00967 `fxstock*.ini` (`0x1198CE0`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxStockItemMeta {
    /// Nonzero for a rental. Duration is taken from stock, never the request.
    pub rental_days: u16,
    pub key: u32,
    pub item_type: u8,
    pub item_id: u32,
    pub bundle_count: u32,
    pub price: u32,
    pub ref_price: u32,
    pub currency: u8,
    pub name: Vec<u8>,
}

/// Effective price, crossed-out reference price, currency (`0 = Xu/Cash`, `1 = Vàng/Lucci`),
/// and visibility (`enabled`) applied when dynamically rewriting an `fxstock` `Ssi1Stream`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FxStockRecordPatch {
    pub price: u32,
    pub ref_price: u32,
    pub currency: u8,
    pub enabled: bool,
}

fn visit_fxstock_records(
    stream_bytes: &[u8],
    mut visit: impl FnMut(FxStockParsedRecord<'_>),
) -> io::Result<()> {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    const MAX_FXSTOCK_RAW: usize = 4 * 1024 * 1024;
    const NEWSHOP_RECORD_FIXED_MIN: usize = 5 + 4 + 12 + 4 + 8 + 13 + 15 + 68;

    if stream_bytes.len() <= 5 || stream_bytes[0] != 0x18 {
        return Err(invalid_data("invalid fxstock CMemoryStream header"));
    }
    let inner_len = u32::from_le_bytes(
        stream_bytes[1..5]
            .try_into()
            .map_err(|_| invalid_data("fxstock inner len"))?,
    ) as usize;
    if inner_len == 0 || 5usize.checked_add(inner_len) != Some(stream_bytes.len()) {
        return Err(invalid_data("fxstock inner length mismatch"));
    }

    let payload = &stream_bytes[5..];
    let decompressed: Vec<u8>;
    let raw: &[u8] = match payload[0] {
        0x00 => &payload[1..],
        0x01 => {
            if payload.len() < 5 {
                return Err(invalid_data("fxstock zlib header truncated"));
            }
            let uncompressed_len = u32::from_le_bytes(
                payload[1..5]
                    .try_into()
                    .map_err(|_| invalid_data("fxstock uncompressed len"))?,
            ) as usize;
            if uncompressed_len > MAX_FXSTOCK_RAW {
                return Err(invalid_data("fxstock uncompressed payload exceeds limit"));
            }
            let mut decoder = ZlibDecoder::new(&payload[5..]).take(uncompressed_len as u64 + 1);
            let mut buf = Vec::with_capacity(uncompressed_len);
            decoder.read_to_end(&mut buf)?;
            if buf.len() != uncompressed_len {
                return Err(invalid_data("fxstock uncompressed length mismatch"));
            }
            decompressed = buf;
            &decompressed
        }
        _ => return Err(invalid_data("unsupported fxstock CMemoryStream flag")),
    };

    fn take_slice<'a>(cur: &mut &'a [u8], len: usize) -> io::Result<&'a [u8]> {
        let (head, rest) = cur
            .split_at_checked(len)
            .ok_or_else(|| invalid_data("fxstock record truncated"))?;
        *cur = rest;
        Ok(head)
    }
    fn read_le_u32(cur: &mut &[u8]) -> io::Result<u32> {
        let bytes = take_slice(cur, 4)?;
        Ok(u32::from_le_bytes(
            bytes.try_into().map_err(|_| invalid_data("fxstock u32"))?,
        ))
    }

    let mut cur = raw;
    let count = usize::try_from(read_le_u32(&mut cur)?)
        .map_err(|_| invalid_data("fxstock count exceeds usize"))?;
    if count > cur.len() / NEWSHOP_RECORD_FIXED_MIN {
        return Err(invalid_data("fxstock record count exceeds buffer capacity"));
    }

    for _ in 0..count {
        let key = read_le_u32(&mut cur)?;
        let item_type = take_slice(&mut cur, 1)?[0];
        let name_len = usize::try_from(read_le_u32(&mut cur)?)
            .map_err(|_| invalid_data("fxstock name len"))?;
        let name = take_slice(&mut cur, name_len)?;
        let _w1 = read_le_u32(&mut cur)?;
        let item_id = read_le_u32(&mut cur)?;
        let bundle_count = read_le_u32(&mut cur)?;
        let icon_len = usize::try_from(read_le_u32(&mut cur)?)
            .map_err(|_| invalid_data("fxstock icon len"))?;
        let icon = take_slice(&mut cur, icon_len)?;
        let price = read_le_u32(&mut cur)?;
        let ref_price = read_le_u32(&mut cur)?;
        let mid = take_slice(&mut cur, 12)?;
        let currency = take_slice(&mut cur, 1)?[0];
        let tail = take_slice(&mut cur, 15 + 68)?;
        let char_hint = u16::from_le_bytes([tail[4], tail[5]]);
        // KR 00967: LevelChanger +15 = 1 day, captain set = 7,
        // black dragon wings = 7/30, unlimited character = 0.
        visit(FxStockParsedRecord {
            rental_days: u16::from_le_bytes([mid[5], mid[6]]),
            key,
            item_type,
            name,
            item_id,
            bundle_count,
            icon,
            price,
            ref_price,
            currency,
            char_hint,
            shop_tab: [tail[15], tail[16]],
        });
    }
    if !cur.is_empty() {
        return Err(invalid_data("trailing bytes in fxstock stream"));
    }
    Ok(())
}

/// Parse `(key, currency, price)` entries from a KR 00967 `fxstock*.ini`
/// `CMemoryStream` buffer (`0x1198CE0` layout).
pub fn parse_fxstock_prices(stream_bytes: &[u8]) -> io::Result<Vec<FxStockPriceEntry>> {
    let mut entries = Vec::new();
    visit_fxstock_records(stream_bytes, |rec| {
        entries.push(FxStockPriceEntry {
            key: rec.key,
            currency: rec.currency,
            price: rec.price,
        });
    })?;
    Ok(entries)
}

/// Parse `(item_key, sys_item_id)` mappings from a KR 00967 `fxstock*.ini`
/// `CMemoryStream`, skipping entries with `item_id == 0`.
pub fn parse_fxstock_item_ids(stream_bytes: &[u8]) -> io::Result<Vec<(u32, u32)>> {
    let mut pairs = Vec::new();
    visit_fxstock_records(stream_bytes, |rec| {
        if rec.item_id != 0 {
            pairs.push((rec.key, rec.item_id));
        }
    })?;
    Ok(pairs)
}

/// Parse full server-side `FxStockItemMeta` records from a KR 00967 `fxstock*.ini` `CMemoryStream`.
pub fn parse_fxstock_metas(stream_bytes: &[u8]) -> io::Result<Vec<FxStockItemMeta>> {
    let mut metas = Vec::new();
    visit_fxstock_records(stream_bytes, |rec| {
        metas.push(FxStockItemMeta {
            rental_days: rec.rental_days,
            key: rec.key,
            item_type: rec.item_type,
            item_id: rec.item_id,
            bundle_count: rec.bundle_count.max(1),
            price: rec.price,
            ref_price: rec.ref_price,
            currency: rec.currency,
            name: rec.name.to_vec(),
        });
    })?;
    Ok(metas)
}

/// Dynamically rewrite a KR 00967 `fxstock*.ini` `Ssi1Stream` with live price, `ref_price`
/// (crossed-out original price for `% OFF` badges), `currency` (`0 = Xu/Cash`, `1 = Vàng/Lucci`),
/// and `enabled` (`false` omits the record and decrements `count`), re-compressing and
/// recomputing `stream_checksum` (`Stage20` / `258` CRC) and `file_crc`.
///
/// Returns `Ok(base.clone())` without zlib re-compression if no record in `base` changed.
pub fn rewrite_fxstock_stream(
    base: &Ssi1Stream,
    mut resolve: impl FnMut(u32, u32, u32, u8) -> FxStockRecordPatch,
) -> io::Result<Ssi1Stream> {
    use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
    use std::io::{Read, Write};

    const MAX_FXSTOCK_RAW: usize = 4 * 1024 * 1024;
    const NEWSHOP_RECORD_FIXED_MIN: usize = 5 + 4 + 12 + 4 + 8 + 13 + 15 + 68;

    let stream_bytes = base.stream_bytes.as_slice();
    if stream_bytes.len() <= 5 || stream_bytes[0] != 0x18 {
        return Err(invalid_data("invalid fxstock CMemoryStream header"));
    }
    let inner_len = u32::from_le_bytes(
        stream_bytes[1..5]
            .try_into()
            .map_err(|_| invalid_data("fxstock inner len"))?,
    ) as usize;
    if inner_len == 0 || 5usize.checked_add(inner_len) != Some(stream_bytes.len()) {
        return Err(invalid_data("fxstock inner length mismatch"));
    }
    let payload = &stream_bytes[5..];
    let decompressed: Vec<u8>;
    let raw: &[u8] = match payload[0] {
        0x00 => &payload[1..],
        0x01 => {
            if payload.len() < 5 {
                return Err(invalid_data("fxstock zlib header truncated"));
            }
            let uncompressed_len = u32::from_le_bytes(
                payload[1..5]
                    .try_into()
                    .map_err(|_| invalid_data("fxstock uncompressed len"))?,
            ) as usize;
            if uncompressed_len > MAX_FXSTOCK_RAW {
                return Err(invalid_data("fxstock uncompressed payload exceeds limit"));
            }
            let mut decoder = ZlibDecoder::new(&payload[5..]).take(uncompressed_len as u64 + 1);
            let mut buf = Vec::with_capacity(uncompressed_len);
            decoder.read_to_end(&mut buf)?;
            if buf.len() != uncompressed_len {
                return Err(invalid_data("fxstock uncompressed length mismatch"));
            }
            decompressed = buf;
            &decompressed
        }
        _ => return Err(invalid_data("unsupported fxstock CMemoryStream flag")),
    };

    fn take_at(buf: &[u8], off: &mut usize, len: usize) -> io::Result<(usize, usize)> {
        let start = *off;
        let end = start
            .checked_add(len)
            .filter(|&e| e <= buf.len())
            .ok_or_else(|| invalid_data("fxstock record truncated"))?;
        *off = end;
        Ok((start, end))
    }
    fn u32_at(buf: &[u8], off: &mut usize) -> io::Result<u32> {
        let (s, e) = take_at(buf, off, 4)?;
        Ok(u32::from_le_bytes(
            buf[s..e]
                .try_into()
                .map_err(|_| invalid_data("fxstock u32"))?,
        ))
    }

    let mut off = 0usize;
    let count = usize::try_from(u32_at(raw, &mut off)?)
        .map_err(|_| invalid_data("fxstock count exceeds usize"))?;
    if count > (raw.len() - off) / NEWSHOP_RECORD_FIXED_MIN {
        return Err(invalid_data("fxstock record count exceeds buffer capacity"));
    }

    struct SlicedRecord {
        prefix: (usize, usize),
        mid: (usize, usize),
        tail: (usize, usize),
        patch: FxStockRecordPatch,
    }
    let mut records = Vec::with_capacity(count);
    let mut any_changed = false;

    for _ in 0..count {
        let rec_start = off;
        let key = u32_at(raw, &mut off)?;
        let _ = take_at(raw, &mut off, 1)?; // item_type
        let name_len = usize::try_from(u32_at(raw, &mut off)?)
            .map_err(|_| invalid_data("fxstock name len"))?;
        let _ = take_at(raw, &mut off, name_len)?;
        let _ = take_at(raw, &mut off, 12)?; // _w1, item_id, bundle_count
        let icon_len = usize::try_from(u32_at(raw, &mut off)?)
            .map_err(|_| invalid_data("fxstock icon len"))?;
        let _ = take_at(raw, &mut off, icon_len)?;
        let prefix_end = off;

        let orig_price = u32_at(raw, &mut off)?;
        let orig_ref_price = u32_at(raw, &mut off)?;
        let mid = take_at(raw, &mut off, 12)?;
        let (cur_s, _) = take_at(raw, &mut off, 1)?;
        let orig_currency = raw[cur_s];
        let tail = take_at(raw, &mut off, 15 + 68)?;

        let mut patch = resolve(key, orig_price, orig_ref_price, orig_currency);
        if patch.currency > 1 {
            patch.currency = 1;
        }
        if !patch.enabled
            || patch.price != orig_price
            || patch.ref_price != orig_ref_price
            || patch.currency != orig_currency
        {
            any_changed = true;
        }
        records.push(SlicedRecord {
            prefix: (rec_start, prefix_end),
            mid,
            tail,
            patch,
        });
    }
    if off != raw.len() {
        return Err(invalid_data("trailing bytes in fxstock stream"));
    }
    if !any_changed {
        return Ok(base.clone());
    }

    let mut new_raw = Vec::with_capacity(raw.len());
    new_raw.extend_from_slice(&0u32.to_le_bytes());
    let mut kept_count = 0u32;
    for rec in records {
        if !rec.patch.enabled {
            continue;
        }
        kept_count = kept_count.saturating_add(1);
        new_raw.extend_from_slice(&raw[rec.prefix.0..rec.prefix.1]);
        new_raw.extend_from_slice(&rec.patch.price.to_le_bytes());
        new_raw.extend_from_slice(&rec.patch.ref_price.to_le_bytes());
        new_raw.extend_from_slice(&raw[rec.mid.0..rec.mid.1]);
        new_raw.push(rec.patch.currency);
        new_raw.extend_from_slice(&raw[rec.tail.0..rec.tail.1]);
    }
    new_raw[..4].copy_from_slice(&kept_count.to_le_bytes());

    let raw_len_u32 =
        u32::try_from(new_raw.len()).map_err(|_| invalid_input("fxstock raw exceeds u32"))?;
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
    encoder.write_all(&new_raw)?;
    let compressed = encoder.finish()?;
    let new_inner_len = u32::try_from(
        1usize
            .checked_add(4)
            .and_then(|n| n.checked_add(compressed.len()))
            .ok_or_else(|| invalid_input("fxstock inner len overflow"))?,
    )
    .map_err(|_| invalid_input("fxstock inner len exceeds u32"))?;

    let mut out_stream = Vec::with_capacity(5 + new_inner_len as usize);
    out_stream.push(0x18);
    out_stream.extend_from_slice(&new_inner_len.to_le_bytes());
    out_stream.push(0x01);
    out_stream.extend_from_slice(&raw_len_u32.to_le_bytes());
    out_stream.extend_from_slice(&compressed);

    let stream_checksum = adler32_seed0(&out_stream[5..]);
    let file_crc = adler32_seed0(&out_stream);
    Ok(Ssi1Stream {
        file_crc,
        stream_checksum,
        stream_bytes: out_stream,
    })
}

fn parse_trailing_digits(bytes: &[u8]) -> Option<u32> {
    let end = bytes.len();
    let mut start = end;
    while start > 0 && bytes[start - 1].is_ascii_digit() {
        start -= 1;
    }
    if start == end {
        return None;
    }
    std::str::from_utf8(&bytes[start..end]).ok()?.parse().ok()
}

fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn infer_avatar_slot_kind(name: &[u8]) -> u32 {
    // Fallback for uncategorized rows only. 10 -> 21 (outfit), 11 -> 41 (hat).
    let lower: Vec<u8> = name.iter().map(|b| b.to_ascii_lowercase()).collect();
    if contains_bytes(&lower, b"wing")
        || contains_bytes(&lower, b"scarf")
        || contains_bytes(&lower, b"bag")
        || contains_bytes(&lower, b"c\xc7\x6dnh")
        || contains_bytes(name, &[0xb3, 0xaf, 0xb0, 0xb3]) // 날개
        || contains_bytes(name, &[0xbd, 0xba, 0xc4, 0xab, 0xc7, 0xc1])
    // 스카프
    {
        return 5;
    }
    if contains_bytes(&lower, b"glass")
        || contains_bytes(&lower, b"face")
        || contains_bytes(&lower, b"eye")
        || contains_bytes(&lower, b"mask")
        || contains_bytes(name, &[0xbe, 0xc8, 0xb0, 0xe6]) // 안경
        || contains_bytes(name, &[0xbe, 0xf3, 0xb1, 0xbc]) // 얼굴
        || contains_bytes(name, &[0xc7, 0xa5, 0xc1, 0xa4]) // 표정
        || contains_bytes(name, &[0xbf, 0xad, 0xb9, 0xde, 0xbe, 0xc6])
    // 열받아
    {
        return 1;
    }
    if contains_bytes(&lower, b"shirt")
        || contains_bytes(&lower, b"suit")
        || contains_bytes(&lower, b"dress")
        || contains_bytes(&lower, b"outfit")
        || contains_bytes(&lower, b"coat")
        || contains_bytes(&lower, b"\xc7\x4do") // Áo (949x)
        || contains_bytes(name, &[0xbf, 0xca]) // 옷
        || contains_bytes(name, &[0xb1, 0xb3, 0xba, 0xb9]) // 교복
        || contains_bytes(name, &[0xb8, 0xe9, 0x54]) // 면T
        || contains_bytes(name, &[0xbf, 0xf8, 0xc7, 0xc7, 0xbd, 0xba])
    // 원피스
    {
        return 10;
    }
    11
}

/// LANBoom page limit. Native type 13 also includes unrelated currency bags.
pub const MAX_BAG_PAGES: u16 = 40;
pub fn bag_page_increment(sys_id: u32) -> u16 {
    match sys_id {
        10_016 => 1,
        152_703 => 5,
        152_689 => 10,
        _ => 0,
    }
}

fn avatar_set_fields(item_id: u32) -> Option<(u32, u32, u32)> {
    // (hat, outfit, expression, character, hat index, outfit index, face index).
    // Some sets do not include a face. Indices are independent per layer.
    const SETS: [[u32; 7]; 7] = [
        [153201, 153202, 153203, 10, 3016, 3016, 3018],
        [152385, 152387, 152386, 9, 3011, 3011, 3009],
        [150154, 150155, 150156, 6, 3009, 3009, 3009],
        [151560, 151561, 0, 9, 3, 3, 0],
        [36196, 36195, 36194, 121, 5, 1, 3],
        [150361, 150360, 0, 123, 3008, 3008, 0],
        [35586, 35585, 0, 6, 29, 30, 0],
    ];
    for [hat, shirt, face, c, h, s, f] in SETS {
        if item_id == hat {
            return Some((c, 11, h));
        }
        if item_id == shirt {
            return Some((c, 10, s));
        }
        if face != 0 && item_id == face {
            return Some((c, 1, f));
        }
    }
    // Captain sunglasses live in the eyewear layer, despite the Shop face tab.
    (item_id == 150362).then_some((123, 5, 3003))
}

fn infer_sysitem_fields(
    item_type: u8,
    item_id: u32,
    icon: &[u8],
    name: &[u8],
    char_hint: u16,
    shop_tab: [u8; 2],
) -> (u32, u32, u32) {
    match item_type {
        // Bomber character unlock items (`cat = 16`): `CSysItem +0x38` matches character ID
        // (`0..=11`, `120..=131`, `150..=151`, `3000..=3004`; `0x00C6FD30` -> `0x007AEB00`).
        // Characters `8..=11` (`Sue`, `HooU`, `Lei`, `Lucy`) additionally require
        // `field_68 == char_id` and `field_80 == 3` in `sub_1181B20` (`0x1181B20`).
        16 => {
            let char_id = if item_id == 153_047 {
                10
            } else if let Some(suffix) = icon
                .strip_prefix(b"Item/Bomber")
                .or_else(|| icon.strip_prefix(b"Item/bomber"))
                && let Ok(s) = std::str::from_utf8(suffix)
                && let Ok(raw_idx) = s.parse::<u32>()
            {
                if (0..=11).contains(&raw_idx) {
                    raw_idx
                } else if (20..=31).contains(&raw_idx) {
                    100 + raw_idx
                } else {
                    0
                }
            } else {
                0
            };
            if (8..=11).contains(&char_id) {
                (char_id, char_id, 3)
            } else {
                (char_id, 0, 0)
            }
        }
        // 0x11A95F0: limit, increment, counter (1 = inventory pages).
        13 if bag_page_increment(item_id) != 0 => (
            u32::from(MAX_BAG_PAGES),
            u32::from(bag_page_increment(item_id)),
            1,
        ),
        // Bomb skins (`cat = 14`): `sub_1168A90(field_80)` formats `"Icon/Bomb%03dIcon"`.
        // `CharTE` has contiguous `Bomb001icon..Bomb060icon` (zero gaps).
        14 => {
            let bomb_idx = icon
                .strip_prefix(b"Item/Bomb")
                .or_else(|| icon.strip_prefix(b"Icon/Bomb"))
                .and_then(parse_trailing_digits)
                .filter(|&n| (1..=200).contains(&n))
                .or_else(|| {
                    (20_001..=20_060)
                        .contains(&item_id)
                        .then_some(item_id - 20_000)
                })
                .unwrap_or_else(|| 1 + (item_id % 60));
            (0, 0, bomb_idx)
        }
        // Avatar cosmetics (`cat = 19`): `sub_1168F80(dst, field_68, field_80, field_56)`
        // -> `sub_1168FF0` permutes to `sub_B340B0(dst, char_id=field_56, slot=field_68, seq=field_80)`
        // -> `"Icon/A%02d_%2d_%04dIcon"`.
        19 => {
            // KR 00967 stock has a generic Item/AvatarDeco, not an asset index.
            // Visual matches to CharTE (not authoritative Nexon SysItem data).
            // The same SysItem can appear in an unlisted row before its Shop row.
            if let Some(fields) = avatar_set_fields(item_id) {
                return fields;
            }
            let slot = match shop_tab {
                [2, 4] => 11,
                [2, 5] => 10,
                [2, 6] => 1,
                [2, 7] => 5,
                _ => infer_avatar_slot_kind(name),
            };
            // 0xB34030 resolves the character through Attr/BomberAttr before
            // formatting Axx. For missing sets use a real asset in the same slot.
            let character = match char_hint {
                5 | 6 | 8 | 9 | 10 => u32::from(char_hint),
                20 | 21 | 23 => 100 + u32::from(char_hint),
                26 => 126,
                _ => 6,
            };
            let character = if slot == 5 { 6 } else { character };
            let seq = if slot == 5 {
                1 + item_id % 4
            } else {
                [3, 4, 5, 6][item_id as usize % 4]
            };
            (character, slot, seq)
        }
        // Character decorations (`cat = 12`): `sub_1168E40` -> `"Icon/CharDeco_%c%04dIcon"`.
        12 => {
            if item_id == 299_999 {
                return (0, 4, 124);
            }
            if item_id == 679 {
                return (0, 4, 9);
            }
            if let Some(rest) = icon
                .strip_prefix(b"Icon/CharDeco_")
                .or_else(|| icon.strip_prefix(b"Item/CharDeco_"))
                && let Some(&letter) = rest.first()
                && letter.is_ascii_uppercase()
                && let Some(num) = parse_trailing_digits(&rest[1..])
            {
                return (0, u32::from(letter - b'A'), num);
            }
            let letter_idx = if item_id.is_multiple_of(2) { 6 } else { 4 };
            (0, letter_idx, 1 + (item_id % 6))
        }
        // Emoticons (`cat = 3`): `sub_1168C90` -> `"Icon/Emotion_%c%03dIcon"` (`Emotion_H000..079`).
        3 => (0, 7, item_id % 80),
        // Fanfare (`cat = 4`): `sub_1169310(field_56)`.
        4 => (parse_trailing_digits(icon).unwrap_or(0), 0, 0),
        // ID Deco (`cat = 18`): `sub_1169180(field_56)` -> `"Icon/ItemIDDeco_C%04d"`.
        18 => (parse_trailing_digits(icon).unwrap_or(1), 0, 0),
        // Pet items (`cat = 59`): `CSysItem +0x38` indexes `CUserPetMan` (`1..=94`).
        59 => {
            let pet_type = if let Some(suffix) = icon
                .strip_prefix(b"Item/Pet")
                .or_else(|| icon.strip_prefix(b"Item/ItemPet"))
                && let Ok(s) = std::str::from_utf8(suffix)
                && let Ok(pt) = s.parse::<u32>()
                && (1..=94).contains(&pt)
            {
                pt
            } else if (600_001..=600_094).contains(&item_id) {
                item_id - 600_000
            } else {
                0
            };
            (pet_type, 0, 0)
        }
        // TLShop Sandglass (`cat = 34` / `0x22`, `0x008ECF40 -> 0x11E1020(0x22, 5)`): `151_248` (`Icon/Sandglass`).
        34 if item_id == 151_248 || icon == b"Icon/Sandglass" => (5, 0, 0),
        // Pet care consumables (`cat = 60`): `0x11E1020(0x3C, mode)` matches `CSysItem +0x38` (`1..=6`).
        60 => (
            match item_id {
                610_001 => 1,
                610_002 => 2,
                610_003 => 3,
                610_004 => 4,
                610_005 => 5,
                151_419 => 6,
                _ => 0,
            },
            0,
            0,
        ),
        _ => (0, 0, 0),
    }
}

/// Parse `CSysItem` catalog records from a KR 00967 `fxstock*.ini` `CMemoryStream`,
/// skipping records with `item_id == 0`.
pub fn parse_fxstock_sysitems(stream_bytes: &[u8]) -> io::Result<Vec<SysItemCatalogRecord>> {
    Ok(parse_fxstock_sysitems_with_tabs(stream_bytes)?
        .into_iter()
        .map(|(record, _)| record)
        .collect())
}

/// Keep the category for resolving unlisted duplicates across stock parts.
pub fn parse_fxstock_sysitems_with_tabs(
    stream_bytes: &[u8],
) -> io::Result<Vec<(SysItemCatalogRecord, [u8; 2])>> {
    let mut records = Vec::new();
    visit_fxstock_records(stream_bytes, |rec| {
        if rec.item_id != 0 {
            let (field_56, field_68, field_80) = infer_sysitem_fields(
                rec.item_type,
                rec.item_id,
                rec.icon,
                rec.name,
                rec.char_hint,
                rec.shop_tab,
            );
            records.push((
                SysItemCatalogRecord {
                    item_id: rec.item_id,
                    item_type: rec.item_type,
                    icon: rec.icon.to_vec(),
                    field_56,
                    field_68,
                    field_80,
                    name: rec.name.to_vec(),
                    rarity_grade: 0,
                    field_128: 0,
                    field_140: 0,
                },
                rec.shop_tab,
            ));
        }
    })?;
    Ok(records)
}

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
/// for S->C 23 (`0x13E4100`).
pub const DEFAULT_PROFILE_23_BAG_PAGES: u16 = 5;

/// S->C 23 (`0xD6F100` -> `0x13E4100`) local-player profile payload for 1P or 2P split-keyboard.
///
/// Populates `sub_13E4790(i, level)`, `sub_13E5070(i, 1)` (Lucci cap tier),
/// `sub_13E4950(i, lucci)`, and `sub_13E4FD0(i, bag_pages)` for every local slot
/// `i in 0..players.len()` so both `sub_1220360` channel-level checks (for 2P room
/// create/join!) and `CShopBuyDlg` gates pass cleanly.
pub fn encode_profile_23_local_players(players: &[(u16, u32, u16)]) -> io::Result<Vec<u8>> {
    if !(1..=2).contains(&players.len()) {
        return Err(io::Error::other("unsupported S->C 23 local player count"));
    }
    let mut out = Writer::default();
    out.u8(0)?; // v34 = regular mode
    out.u8(players.len() as u8)?; // v55 = local player count (1 or 2)

    for &(level, lucci, bag_pages) in players {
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
        out.u8(0)?; // sub_13E5020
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
/// `sub_13E4950(0, lucci)`, and `sub_13E4FD0(0, bag_pages)` so `CShopBuyDlg`
/// level and bag-capacity (`8 * bag_pages`) gates pass without synthetic hooks.
pub fn encode_profile_23_single_player(
    level: u16,
    lucci: u32,
    bag_pages: u16,
) -> io::Result<Vec<u8>> {
    encode_profile_23_local_players(&[(level, lucci, bag_pages)])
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
mod tests {
    use super::*;

    #[test]
    fn diy_bomb_registration_and_permanent_slots() {
        let mut body = [
            150, 202, 83, 149, 150, 202, 83, 134, 150, 202, 93, 141, 150, 202, 83, 149, 150, 202,
            83, 149, 192, 164, 83, 149, 165, 107, 91,
        ];
        let change = BombChange {
            local: 0,
            slot: 0,
            item: 153198,
            equip: true,
        };
        assert_eq!(BombChange::decode(&body).unwrap(), change);
        body[26] = 90;
        assert_eq!(
            BombChange::decode(&body).unwrap(),
            BombChange {
                equip: false,
                ..change
            }
        );
        body[26] = 88;
        assert!(BombChange::decode(&body).is_err());
        assert!(BombChange::decode(&body[..26]).is_err());
        let slots = bomb_slots_654(0, [153198, 0]).unwrap();
        let (_, _, _, raw) = decode_memory_stream(&slots[4..]);
        assert_eq!(raw.len(), 8 + 6 * 25);
        assert_eq!(raw[4], 6);
        assert_eq!(raw[12..16], 153198u32.to_le_bytes());
        assert_eq!(
            raw[8..]
                .as_chunks::<25>()
                .0
                .iter()
                .map(|r| r[8])
                .collect::<Vec<_>>(),
            [1, 1, 0, 0, 0, 0]
        );
    }

    fn decode_memory_stream(wire: &[u8]) -> (u8, u32, u8, Vec<u8>) {
        let mut r = Reader::new(wire).unwrap();
        let buf = r.blob().unwrap();
        r.finish().unwrap();
        assert!(buf.len() > 5);
        let magic = buf[0];
        let inner_len = u32::from_le_bytes(buf[1..5].try_into().unwrap());
        assert_eq!(buf.len(), 5 + inner_len as usize);
        (magic, inner_len, buf[5], buf[6..].to_vec())
    }

    #[test]
    fn memory_stream_empty_shop_encoders_match_wire_layout() {
        assert!(encode_memory_stream_raw_blob(&[]).is_err());

        let p64 = encode_empty_shop_stock_64().unwrap();
        let mut r64 = Reader::new(&p64).unwrap();
        assert_eq!(r64.u32().unwrap(), 1);
        assert_eq!(r64.u32().unwrap(), 0);
        let stock_blob = r64.blob().unwrap();
        r64.finish().unwrap();
        assert_eq!(stock_blob, [0x18, 5, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(p64.len(), 8 + 4 + 10);

        for (wire, expected_raw) in [
            (encode_empty_shop_packagemap_65().unwrap(), vec![0u8; 2]),
            (encode_empty_shop_stringtable_231().unwrap(), vec![0u8; 2]),
            (encode_empty_shop_product_406().unwrap(), vec![0u8; 10]),
        ] {
            let (magic, inner_len, flag, raw) = decode_memory_stream(&wire);
            assert_eq!(magic, 0x18);
            assert_eq!(inner_len as usize, 1 + expected_raw.len());
            assert_eq!(flag, 0x00);
            assert_eq!(raw, expected_raw);
        }
    }

    fn build_ssi1(inner: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(13 + inner.len());
        out.extend_from_slice(b"ssi1");
        out.extend_from_slice(&[0; 4]);
        out.push(0x18);
        out.extend_from_slice(&(inner.len() as u32).to_le_bytes());
        out.extend_from_slice(inner);
        let file_crc = adler32_seed0(&out[8..]);
        out[4..8].copy_from_slice(&file_crc.to_le_bytes());
        out
    }

    #[test]
    fn adler32_seed0_and_ssi1_parser_round_trip() {
        assert_eq!(adler32_seed0(&[]), 0);
        assert_eq!(adler32_seed0(b"abc"), (0x024a << 16) | 0x0126);

        let raw_ssi1 = build_ssi1(&[0x00, 0x01, 0x02, 0x03, 0x04]);
        let parsed = parse_ssi1_stream(&raw_ssi1).unwrap();
        assert_eq!(parsed.stream_checksum, adler32_seed0(&[0x00, 1, 2, 3, 4]));
        assert_eq!(parsed.stream_bytes, raw_ssi1[8..]);

        let zlib_ssi1 = build_ssi1(&[0x01, 0x04, 0x00, 0x00, 0x00, 0x78, 0xda]);
        let parsed_zlib = parse_ssi1_stream(&zlib_ssi1).unwrap();
        assert_eq!(
            parsed_zlib.stream_checksum,
            adler32_seed0(&[0x01, 0x04, 0x00, 0x00, 0x00, 0x78, 0xda])
        );

        let mut bad_magic = raw_ssi1.clone();
        bad_magic[0] = b'x';
        assert!(parse_ssi1_stream(&bad_magic).is_err());

        let mut bad_crc = raw_ssi1.clone();
        bad_crc[4] ^= 0xff;
        assert!(parse_ssi1_stream(&bad_crc).is_err());

        assert!(parse_ssi1_stream(&build_ssi1(&[])).is_err());

        let mut bad_stream = raw_ssi1;
        bad_stream[8] = 0x19;
        let new_crc = adler32_seed0(&bad_stream[8..]);
        bad_stream[4..8].copy_from_slice(&new_crc.to_le_bytes());
        assert!(parse_ssi1_stream(&bad_stream).is_err());
    }

    #[test]
    fn real_shop_part_encoders_validate_bounds() {
        let ssi1 = build_ssi1(&[0x00, 0x10, 0x20]);
        let parsed = parse_ssi1_stream(&ssi1).unwrap();
        let part0 = encode_shop_stock_part_64(2, 0, &parsed.stream_bytes).unwrap();
        let part1 = encode_shop_stock_part_64(2, 1, &parsed.stream_bytes).unwrap();
        let mut r0 = Reader::new(&part0).unwrap();
        assert_eq!(r0.u32().unwrap(), 2);
        assert_eq!(r0.u32().unwrap(), 0);
        assert_eq!(r0.blob().unwrap(), parsed.stream_bytes);
        r0.finish().unwrap();

        let mut r1 = Reader::new(&part1).unwrap();
        assert_eq!(r1.u32().unwrap(), 2);
        assert_eq!(r1.u32().unwrap(), 1);
        assert_eq!(r1.blob().unwrap(), parsed.stream_bytes);
        r1.finish().unwrap();

        assert!(encode_shop_stock_part_64(0, 0, &parsed.stream_bytes).is_err());
        assert!(encode_shop_stock_part_64(2, 2, &parsed.stream_bytes).is_err());
        assert_eq!(
            encode_shop_packagemap_65(&parsed.stream_bytes).unwrap(),
            encode_shop_stringtable_231(&parsed.stream_bytes).unwrap()
        );
        assert_eq!(
            encode_shop_product_406(&parsed.stream_bytes).unwrap(),
            encode_memory_stream_blob(&parsed.stream_bytes).unwrap()
        );
    }

    #[test]
    fn shop_categories_675_encodes_memory_stream_tree() {
        assert!(encode_shop_categories_675(&[]).is_err());

        let wire = encode_shop_categories_675(DEFAULT_KR00967_SHOP_CATEGORIES).unwrap();
        let (magic, inner_len, flag, raw) = decode_memory_stream(&wire);
        assert_eq!(magic, 0x18);
        assert_eq!(flag, 0x00);
        assert_eq!(inner_len as usize, 1 + raw.len());

        let count = u16::from_le_bytes(raw[..2].try_into().unwrap());
        assert_eq!(count, 38);
        let mut cursor = &raw[2..];
        let mut parsed = Vec::new();
        for _ in 0..count {
            let cat_id = u32::from_le_bytes(cursor[0..4].try_into().unwrap());
            let sub_id = u32::from_le_bytes(cursor[4..8].try_into().unwrap());
            let len = u32::from_le_bytes(cursor[8..12].try_into().unwrap()) as usize;
            let name = &cursor[12..12 + len];
            parsed.push((cat_id, sub_id, name));
            cursor = &cursor[12 + len..];
        }
        assert!(cursor.is_empty());
        assert!(parsed.contains(&(0, 1, &[0xc3, 0xdf, 0xc3, 0xb5][..])));
        assert!(parsed.contains(&(1, 1, &[0xc0, 0xfc, 0xc3, 0xbc][..])));
        assert!(parsed.contains(&(2, 1, &[0xc0, 0xfc, 0xc3, 0xbc][..])));
        assert!(parsed.contains(&(3, 1, &[0xc0, 0xfc, 0xc3, 0xbc][..])));
        assert_eq!(
            parsed.first().copied(),
            Some((0, 0, &[0xc3, 0xdf, 0xc3, 0xb5][..]))
        );
        assert_eq!(
            parsed.last().copied(),
            Some((6, 1, &[0xbc, 0xbc, 0xc6, 0xae][..]))
        );

        for (tag, expected) in [
            ("vi", ShopFallbackLocale::Vi),
            ("EN", ShopFallbackLocale::En),
            ("ko", ShopFallbackLocale::Ko),
        ] {
            let loc = ShopFallbackLocale::from_tag(tag).unwrap();
            assert_eq!(loc, expected);
            assert_eq!(loc.shop_categories().len(), 38);
            assert_eq!(loc.fxstock_checksums().len(), 4);
            let encoded = encode_shop_categories_675(loc.shop_categories()).unwrap();
            let (_, _, _, loc_raw) = decode_memory_stream(&encoded);
            assert_eq!(u16::from_le_bytes(loc_raw[..2].try_into().unwrap()), 38);
        }
        assert!(ShopFallbackLocale::from_tag("fr").is_none());
    }

    #[test]
    fn server_time_564_encodes_systemtime_and_noop_local_index() {
        let t0 = WireSystemTime::from_unix_secs(0);
        assert_eq!(
            t0,
            WireSystemTime {
                year: 1970,
                month: 1,
                day_of_week: 4,
                day: 1,
                hour: 0,
                minute: 0,
                second: 0,
                milliseconds: 0,
            }
        );

        let leap = WireSystemTime::from_unix_secs(1_709_164_800);
        assert_eq!(
            (leap.year, leap.month, leap.day, leap.day_of_week),
            (2024, 2, 29, 4)
        );

        let now = WireSystemTime::from_unix_secs(1_795_996_800);
        assert_eq!(
            (now.year, now.month, now.day, now.day_of_week),
            (2026, 11, 30, 1)
        );

        let wire = encode_server_time_564(now).unwrap();
        assert_eq!(wire.len(), 29);
        let mut r = Reader::new(&wire[..17]).unwrap();
        assert_eq!(r.u16().unwrap(), 2026);
        assert_eq!(r.u16().unwrap(), 11);
        assert_eq!(r.u16().unwrap(), 1);
        assert_eq!(r.u16().unwrap(), 30);
        assert_eq!(r.u16().unwrap(), 0);
        assert_eq!(r.u16().unwrap(), 0);
        assert_eq!(r.u16().unwrap(), 0);
        assert_eq!(r.u16().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0xff);
        r.finish().unwrap();
        let (magic, inner_len, flag, raw) = decode_memory_stream(&wire[17..]);
        assert_eq!(magic, 0x18);
        assert_eq!(inner_len, 3);
        assert_eq!(flag, 0x00);
        assert_eq!(raw, vec![0, 0]);
    }

    #[test]
    fn mypage_user_info_70_encodes_exact_kr00967_layout() {
        assert_eq!(encode_mypage_user_info_70(0, b"").unwrap().len(), 299);
        let wire = encode_mypage_user_info_70(1, b"CookieA").unwrap();
        assert_eq!(wire.len(), 299 + 2 * b"CookieA".len());

        let mut r = Reader::new(&wire).unwrap();
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 1);
        assert_eq!(r.u8().unwrap(), 1);
        assert_eq!(r.string().unwrap(), b"CookieA");
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.string().unwrap(), b"");
        assert_eq!(r.string().unwrap(), b"");
        assert_eq!(r.u8().unwrap(), 0);
        for _ in 0..6 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.string().unwrap(), b"");
        assert_eq!(r.u16().unwrap(), 0);
        assert_eq!(r.string().unwrap(), b"");
        assert_eq!(r.u32().unwrap(), 0);
        for _ in 0..3 {
            assert_eq!(r.u8().unwrap(), 0);
        }
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        for _ in 0..5 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.u8().unwrap(), 0);
        for _ in 0..4 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        for _ in 0..4 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        for _ in 0..6 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.u8().unwrap(), 0);
        for _ in 0..8 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.string().unwrap(), b"");
        assert_eq!(r.u16().unwrap(), 0);
        assert_eq!(r.string().unwrap(), b"CookieA");
        assert_eq!(r.string().unwrap(), b"");
        for _ in 0..4 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.u8().unwrap(), 0);
        for _ in 0..2 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.string().unwrap(), b"");
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.string().unwrap(), b"");
        assert_eq!(r.string().unwrap(), b"");
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.string().unwrap(), b"");
        for _ in 0..2 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.string().unwrap(), b"");
        for _ in 0..5 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        for _ in 0..4 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        r.finish().unwrap();
    }

    #[test]
    fn shop_buy_single_506_roundtrip_and_length_bounds() {
        let req = ShopBuySingle506 {
            local_index: 2,
            item_key: 1_600_377,
            currency: 1,
            is_package: false,
            flag_rent_or_event: true,
            flag_oneplusone: false,
            flag_ca4ce0: true,
        };
        let wire = req.encode().unwrap();
        assert_eq!(wire.len(), 10);
        assert_eq!(ShopBuySingle506::decode(&wire).unwrap(), req);
        assert!(ShopBuySingle506::decode(&wire[..9]).is_err());

        let mut extended = wire;
        extended.push(0);
        assert!(ShopBuySingle506::decode(&extended).is_err());
    }

    #[test]
    fn parse_fxstock_prices_reads_raw_and_zlib_records() {
        use flate2::{Compression, write::ZlibEncoder};
        use std::io::Write;

        let build_record = |key: u32, currency: u8, price: u32| -> Vec<u8> {
            let mut rec = Vec::new();
            rec.extend_from_slice(&key.to_le_bytes());
            rec.push(1);
            rec.extend_from_slice(&4u32.to_le_bytes());
            rec.extend_from_slice(b"test");
            rec.extend_from_slice(&[0; 12]);
            rec.extend_from_slice(&4u32.to_le_bytes());
            rec.extend_from_slice(b"icon");
            rec.extend_from_slice(&price.to_le_bytes());
            rec.extend_from_slice(&price.to_le_bytes());
            rec.extend_from_slice(&[0; 12]);
            rec.push(currency);
            rec.extend_from_slice(&[0; 15 + 68]);
            rec
        };

        let mut empty_raw = Vec::new();
        empty_raw.extend_from_slice(&0u32.to_le_bytes());
        let empty_ssi1 = build_ssi1(&[&[0x00], empty_raw.as_slice()].concat());
        let empty_stream = parse_ssi1_stream(&empty_ssi1).unwrap().stream_bytes;
        assert_eq!(parse_fxstock_prices(&empty_stream).unwrap(), Vec::new());

        let mut raw = Vec::new();
        raw.extend_from_slice(&2u32.to_le_bytes());
        raw.extend_from_slice(&build_record(1_600_377, 1, 1));
        raw.extend_from_slice(&build_record(1_600_283, 1, 1000));

        let raw_ssi1 = build_ssi1(&[&[0x00], raw.as_slice()].concat());
        let raw_stream = parse_ssi1_stream(&raw_ssi1).unwrap().stream_bytes;
        assert_eq!(
            parse_fxstock_prices(&raw_stream).unwrap(),
            vec![
                FxStockPriceEntry {
                    key: 1_600_377,
                    currency: 1,
                    price: 1,
                },
                FxStockPriceEntry {
                    key: 1_600_283,
                    currency: 1,
                    price: 1000,
                },
            ]
        );

        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&raw).unwrap();
        let compressed = enc.finish().unwrap();
        let mut inner = vec![0x01];
        inner.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        inner.extend_from_slice(&compressed);
        let zlib_ssi1 = build_ssi1(&inner);
        let zlib_stream = parse_ssi1_stream(&zlib_ssi1).unwrap().stream_bytes;
        assert_eq!(
            parse_fxstock_prices(&zlib_stream).unwrap(),
            vec![
                FxStockPriceEntry {
                    key: 1_600_377,
                    currency: 1,
                    price: 1,
                },
                FxStockPriceEntry {
                    key: 1_600_283,
                    currency: 1,
                    price: 1000,
                },
            ]
        );
    }

    #[test]
    fn parse_fxstock_sysitems_and_encode_51_packets() {
        use flate2::read::ZlibDecoder;
        use std::io::Read;

        let build_record = |key: u32, cat: u8, name: &[u8], item_id: u32, icon: &[u8]| -> Vec<u8> {
            let mut rec = Vec::new();
            rec.extend_from_slice(&key.to_le_bytes());
            rec.push(cat);
            rec.extend_from_slice(&(name.len() as u32).to_le_bytes());
            rec.extend_from_slice(name);
            rec.extend_from_slice(&key.to_le_bytes());
            rec.extend_from_slice(&item_id.to_le_bytes());
            rec.extend_from_slice(&1u32.to_le_bytes());
            rec.extend_from_slice(&(icon.len() as u32).to_le_bytes());
            rec.extend_from_slice(icon);
            rec.extend_from_slice(&1u32.to_le_bytes());
            rec.extend_from_slice(&1u32.to_le_bytes());
            rec.extend_from_slice(&[0; 12]);
            rec.push(1);
            rec.extend_from_slice(&[0; 15 + 68]);
            rec
        };

        let mut raw = Vec::new();
        raw.extend_from_slice(&3u32.to_le_bytes());
        raw.extend_from_slice(&build_record(1_600_377, 69, b"rod", 151_348, b"rod_ico"));
        raw.extend_from_slice(&build_record(99, 10, b"pkg", 0, b"pkg_ico"));
        raw.extend_from_slice(&build_record(1_600_033, 5, b"badge", 16, b"badge_ico"));

        let ssi1 = build_ssi1(&[&[0x00], raw.as_slice()].concat());
        let stream = parse_ssi1_stream(&ssi1).unwrap().stream_bytes;
        let records = parse_fxstock_sysitems(&stream).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].item_id, 151_348);
        assert_eq!(records[0].item_type, 69);
        assert_eq!(records[0].icon, b"rod_ico");
        assert_eq!(records[0].name, b"rod");
        assert_eq!(records[1].item_id, 16);

        assert!(encode_sys_item_catalog_51_packets(&[], 10).is_err());
        assert!(encode_sys_item_catalog_51_packets(&records, 0).is_err());

        let packets = encode_sys_item_catalog_51_packets(&records, 1).unwrap();
        assert_eq!(packets.len(), 3);
        assert_eq!(packets[0], 2u16.to_le_bytes());

        let mut r = Reader::new(&packets[1]).unwrap();
        let blob = r.blob().unwrap();
        r.finish().unwrap();
        assert_eq!(blob[0], 0x18);
        let inner_len = u32::from_le_bytes(blob[1..5].try_into().unwrap()) as usize;
        assert_eq!(5 + inner_len, blob.len());
        assert_eq!(blob[5], 0x01);
        let raw_len = u32::from_le_bytes(blob[6..10].try_into().unwrap()) as usize;
        let mut decompressed = Vec::new();
        ZlibDecoder::new(&blob[10..])
            .read_to_end(&mut decompressed)
            .unwrap();
        assert_eq!(decompressed.len(), raw_len);

        let mut expected = Vec::new();
        expected.extend_from_slice(&1u32.to_le_bytes());
        expected.extend_from_slice(&151_348u32.to_le_bytes());
        expected.push(69);
        expected.extend_from_slice(&7u32.to_le_bytes());
        expected.extend_from_slice(b"rod_ico");
        expected.extend_from_slice(&[0; 12]);
        expected.extend_from_slice(&3u32.to_le_bytes());
        expected.extend_from_slice(b"rod");
        expected.push(0);
        expected.extend_from_slice(&0u16.to_le_bytes());
        expected.push(0);
        assert_eq!(decompressed, expected);
    }

    #[test]
    fn encode_profile_23_single_player_matches_13e4100_layout() {
        let body = encode_profile_23_single_player(7, 100_030, DEFAULT_PROFILE_23_BAG_PAGES)
            .expect("encode S->C 23 single player");
        let mut r = Reader::new(&body).unwrap();
        assert_eq!(r.u8().unwrap(), 0); // v34
        assert_eq!(r.u8().unwrap(), 1); // v55
        assert_eq!(r.u16().unwrap(), 7); // level
        assert_eq!(r.u8().unwrap(), 2); // sub_13E2380 verified account
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 1); // lucci cap tier
        assert_eq!(r.u32().unwrap(), 100_030); // lucci
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u16().unwrap(), DEFAULT_PROFILE_23_BAG_PAGES);
        assert_eq!(r.u8().unwrap(), 0);
        assert!(r.string().unwrap().is_empty());
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        let v24 = r.blob().unwrap();
        assert_eq!(v24[0], 0x18);
        assert_eq!(u32::from_le_bytes(v24[1..5].try_into().unwrap()), 18);
        assert_eq!(v24[5], 0x00);
        assert_eq!(v24[6..], [0u8; 17]);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        for _ in 0..4 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        let v26 = r.blob().unwrap();
        assert_eq!(v26[0], 0x18);
        assert_eq!(u32::from_le_bytes(v26[1..5].try_into().unwrap()), 5);
        assert_eq!(v26[5], 0x00);
        assert_eq!(v26[6..], [0u8; 4]);
        assert!(r.string().unwrap().is_empty());
        r.finish().unwrap();
    }

    #[test]
    fn encode_profile_23_local_players_two_player_matches_13e4100_layout() {
        let body = encode_profile_23_local_players(&[
            (3, 50_000, DEFAULT_PROFILE_23_BAG_PAGES),
            (5, 75_000, DEFAULT_PROFILE_23_BAG_PAGES),
        ])
        .expect("encode S->C 23 two local players");
        let mut r = Reader::new(&body).unwrap();
        assert_eq!(r.u8().unwrap(), 0); // v34
        assert_eq!(r.u8().unwrap(), 2); // v55 = 2 local players
        for (exp_level, exp_lucci) in [(3u16, 50_000u32), (5u16, 75_000u32)] {
            assert_eq!(r.u16().unwrap(), exp_level);
            assert_eq!(r.u8().unwrap(), 2);
            assert_eq!(r.u32().unwrap(), 0);
            assert_eq!(r.u8().unwrap(), 0);
            assert_eq!(r.u32().unwrap(), 0);
            assert_eq!(r.u8().unwrap(), 0);
            assert_eq!(r.u8().unwrap(), 1);
            assert_eq!(r.u32().unwrap(), exp_lucci);
            assert_eq!(r.u32().unwrap(), 0);
            assert_eq!(r.u8().unwrap(), 0);
            assert_eq!(r.u32().unwrap(), 0);
            assert_eq!(r.u8().unwrap(), 0);
            assert_eq!(r.u16().unwrap(), DEFAULT_PROFILE_23_BAG_PAGES);
            assert_eq!(r.u8().unwrap(), 0);
            assert!(r.string().unwrap().is_empty());
            assert_eq!(r.u8().unwrap(), 0);
            assert_eq!(r.u8().unwrap(), 0);
            assert_eq!(r.u32().unwrap(), 0);
            let v24 = r.blob().unwrap();
            assert_eq!(v24[0], 0x18);
            assert_eq!(v24[6..], [0u8; 17]);
            assert_eq!(r.u8().unwrap(), 0);
            assert_eq!(r.u8().unwrap(), 0);
            assert_eq!(r.u8().unwrap(), 0);
        }
        for _ in 0..8 {
            assert_eq!(r.u32().unwrap(), 0);
        }
        let v26 = r.blob().unwrap();
        assert_eq!(v26[0], 0x18);
        assert_eq!(u32::from_le_bytes(v26[1..5].try_into().unwrap()), 9);
        assert_eq!(v26[5], 0x00);
        assert_eq!(v26[6..], [0u8; 8]);
        assert!(r.string().unwrap().is_empty());
        assert!(r.string().unwrap().is_empty());
        r.finish().unwrap();
    }
}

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
mod wave2a_deep_f4_wire_tests {
    use super::*;

    #[test]
    fn coupon527_sell245_gift230_slash637_modify68_rank583_and_channel65_roundtrip() {
        let c527 = Coupon527 {
            serial: b"N7BOOM2026".to_vec(),
            tpa_name: Vec::new(),
            tpa_birth: Vec::new(),
        };
        assert_eq!(Coupon527::decode(&c527.encode().unwrap()).unwrap(), c527);

        let sell_req = ShopSellBack529 {
            shop_item_key: 3_500_003,
            slot_or_uid: 7,
            lock_password: None,
        };
        assert_eq!(
            ShopSellBack529::decode(&sell_req.encode().unwrap()).unwrap(),
            sell_req
        );
        let sell_req_pwd = ShopSellBack529 {
            shop_item_key: 3_700_053,
            slot_or_uid: 4,
            lock_password: Some(b"boom77".to_vec()),
        };
        assert_eq!(
            ShopSellBack529::decode(&sell_req_pwd.encode().unwrap()).unwrap(),
            sell_req_pwd
        );

        let sell_ok = ShopSellResult245::ok(0, 42, 250_000, 350_000);
        assert_eq!(
            ShopSellResult245::decode(&sell_ok.encode().unwrap()).unwrap(),
            sell_ok
        );
        let sell_err = ShopSellResult245::error(0, 4);
        assert_eq!(
            ShopSellResult245::decode(&sell_err.encode().unwrap()).unwrap(),
            sell_err
        );

        let g230 = GiftCount230 { unread_count: 3 };
        assert_eq!(GiftCount230::decode(&g230.encode().unwrap()).unwrap(), g230);

        let sc = SlashCommand637 {
            command: b"/sc".to_vec(),
            argument: b"UpdateFxItem".to_vec(),
        };
        assert_eq!(SlashCommand637::decode(&sc.encode().unwrap()).unwrap(), sc);

        let wb749 = ShopWishBuy749 {
            entries: vec![
                ShopWishBuyEntry749 {
                    sub_opcode: 506,
                    special_strings: None,
                    item: ShopBuySingle506 {
                        local_index: 0,
                        item_key: 1600401,
                        currency: 1,
                        is_package: false,
                        flag_rent_or_event: false,
                        flag_oneplusone: false,
                        flag_ca4ce0: false,
                    },
                },
                ShopWishBuyEntry749 {
                    sub_opcode: 506,
                    special_strings: None,
                    item: ShopBuySingle506 {
                        local_index: 0,
                        item_key: 1600402,
                        currency: 1,
                        is_package: false,
                        flag_rent_or_event: false,
                        flag_oneplusone: false,
                        flag_ca4ce0: false,
                    },
                },
            ],
        };
        assert_eq!(
            ShopWishBuy749::decode(&wb749.encode().unwrap()).unwrap(),
            wb749
        );

        let m68 = ModifyUserInfo68 {
            local_index: 0,
            new_password: b"boom77".to_vec(),
            real_name: b"CookieA".to_vec(),
            open_real_name: 1,
            self_intro: b"Xin chao Boom!".to_vec(),
            show_self_intro: 1,
            email: b"a@b.vn".to_vec(),
            couple_intro: b"Love".to_vec(),
            is_pwd_changed: 1,
        };
        assert_eq!(
            ModifyUserInfo68::decode(&m68.encode().unwrap()).unwrap(),
            m68
        );

        let r215 = RankRequest215 { rank_type: 1 };
        assert_eq!(
            RankRequest215::decode(&r215.encode().unwrap()).unwrap(),
            r215
        );
        let r583 = RankList583 {
            entries: vec![(b"CookieA".to_vec(), 15), (b"CookieB".to_vec(), 9)],
        };
        assert_eq!(RankList583::decode(&r583.encode().unwrap()).unwrap(), r583);
        let r639 = MonsterRankReq639 {
            mode: 0,
            target_name: b"CookieA".to_vec(),
        };
        assert_eq!(
            MonsterRankReq639::decode(&r639.encode().unwrap()).unwrap(),
            r639
        );
        let r362 = MonsterRankReply362 {
            target_name: b"CookieA".to_vec(),
            mode: 0,
            entries: vec![(b"mon01".to_vec(), 5)],
        };
        assert_eq!(
            MonsterRankReply362::decode(&r362.encode().unwrap()).unwrap(),
            r362
        );

        let pre65 = ChannelMovePre65 {
            host_key: None,
            users: vec![(b"CookieA".to_vec(), 12345)],
        };
        assert_eq!(
            ChannelMovePre65::decode(&pre65.encode().unwrap()).unwrap(),
            pre65
        );
        let ack63 = ChannelMovePreAck63 { ok: true };
        assert_eq!(
            ChannelMovePreAck63::decode(&ack63.encode().unwrap()).unwrap(),
            ack63
        );
        let req12_short = ChannelMoveReq12 {
            channel_id: 0,
            channel_type: None,
        };
        assert_eq!(
            ChannelMoveReq12::decode(&req12_short.encode().unwrap()).unwrap(),
            req12_short
        );
        let req12_typed = ChannelMoveReq12 {
            channel_id: 2,
            channel_type: Some(0x80),
        };
        assert_eq!(
            ChannelMoveReq12::decode(&req12_typed.encode().unwrap()).unwrap(),
            req12_typed
        );
        assert_eq!(
            ChannelMovePre65::decode(&[]).unwrap(),
            ChannelMovePre65 {
                host_key: None,
                users: Vec::new()
            }
        );

        let dict603 = encode_title_dictionary_603(&[TitleDictionaryEntry603 {
            title_id: 1_001_000,
            prefix_word: b"Cao thu",
            suffix_word: b"Boom",
            description: b"Thang 50 tran",
        }])
        .unwrap();
        assert!(!dict603.is_empty());
        let list604 = encode_user_titles_604(
            &[TitleUnlockedEntry604 {
                title_id: 1_001_000,
                progress: 50,
                target: 50,
                status: 2,
                is_new: 0,
            }],
            1_001_000,
            2_017_000,
        )
        .unwrap();
        // 1 (u8) + 4 (u32) + 1 * (17 + 32) + 8 = 62 bytes
        assert_eq!(list604.len(), 62);

        let opt746 = encode_game_options_746(0).unwrap();
        assert_eq!(opt746, vec![0x96, 0xca, 0x53, 0x95]);
        assert_eq!(crate::read_uint(&opt746, crate::Width::U32).unwrap(), 0);
        let mut pkt776 = Writer::default();
        pkt776.string(b"CookieA").unwrap();
        pkt776.u32(1).unwrap();
        let (u776, f776) = decode_game_options_save_776(&pkt776.0).unwrap();
        assert_eq!(u776, b"CookieA");
        assert_eq!(f776, 1);
    }

    #[test]
    fn rewrite_fxstock_stream_updates_price_currency_discount_and_disable_with_valid_crc() {
        fn synth_record(
            key: u32,
            item_id: u32,
            name: &[u8],
            price: u32,
            ref_price: u32,
            currency: u8,
        ) -> Vec<u8> {
            let mut r = Vec::new();
            r.extend_from_slice(&key.to_le_bytes());
            r.push(18); // item_type
            r.extend_from_slice(&(name.len() as u32).to_le_bytes());
            r.extend_from_slice(name);
            r.extend_from_slice(&0u32.to_le_bytes()); // _w1
            r.extend_from_slice(&item_id.to_le_bytes());
            r.extend_from_slice(&1u32.to_le_bytes()); // bundle_count
            let icon = b"Item/Test";
            r.extend_from_slice(&(icon.len() as u32).to_le_bytes());
            r.extend_from_slice(icon);
            r.extend_from_slice(&price.to_le_bytes());
            r.extend_from_slice(&ref_price.to_le_bytes());
            let mut mid = [0u8; 12];
            if key == 1002 {
                mid[5..7].copy_from_slice(&365u16.to_le_bytes());
            }
            r.extend_from_slice(&mid);
            r.push(currency);
            r.extend_from_slice(&[0u8; 15 + 68]); // _tail
            r
        }

        let mut raw = Vec::new();
        raw.extend_from_slice(&3u32.to_le_bytes());
        raw.extend_from_slice(&synth_record(1001, 50001, b"LucciHat", 40_000, 0, 1));
        raw.extend_from_slice(&synth_record(1002, 50002, b"CashWing", 1_200, 0, 0));
        raw.extend_from_slice(&synth_record(1003, 50003, b"HiddenItem", 900, 0, 0));

        let mut stream_bytes = Vec::with_capacity(6 + raw.len());
        stream_bytes.push(0x18);
        stream_bytes.extend_from_slice(&((1 + raw.len()) as u32).to_le_bytes());
        stream_bytes.push(0x00); // uncompressed base
        stream_bytes.extend_from_slice(&raw);
        let mut ssi1_file = b"ssi1".to_vec();
        ssi1_file.extend_from_slice(&adler32_seed0(&stream_bytes).to_le_bytes());
        ssi1_file.extend_from_slice(&stream_bytes);
        let base = parse_ssi1_stream(&ssi1_file).expect("valid base ssi1");

        // No-op rewrite returns identical stream & checksum without re-encoding
        let unchanged = rewrite_fxstock_stream(&base, |_, p, rp, c| FxStockRecordPatch {
            price: p,
            ref_price: rp,
            currency: c,
            enabled: true,
        })
        .expect("noop rewrite");
        assert_eq!(unchanged, base);

        // Rewrite: flip 1001 Vàng (1) -> Xu (0) at 500 with ref_price 1000, flip 1002 Xu (0) -> Vàng (1) at 25000, disable 1003!
        let patched = rewrite_fxstock_stream(&base, |key, p, rp, c| match key {
            1001 => FxStockRecordPatch {
                price: 500,
                ref_price: 1_000,
                currency: 0,
                enabled: true,
            },
            1002 => FxStockRecordPatch {
                price: 25_000,
                ref_price: 50_000,
                currency: 1,
                enabled: true,
            },
            1003 => FxStockRecordPatch {
                price: p,
                ref_price: rp,
                currency: c,
                enabled: false,
            },
            _ => unreachable!(),
        })
        .expect("patched rewrite");

        assert_ne!(patched.stream_checksum, base.stream_checksum);
        let mut patched_file = b"ssi1".to_vec();
        patched_file.extend_from_slice(&patched.file_crc.to_le_bytes());
        patched_file.extend_from_slice(&patched.stream_bytes);
        let reparsed = parse_ssi1_stream(&patched_file).expect("valid patched ssi1");
        assert_eq!(reparsed.stream_checksum, patched.stream_checksum);

        let metas = parse_fxstock_metas(&reparsed.stream_bytes).expect("metas");
        assert_eq!(metas.len(), 2);
        assert_eq!((metas[0].rental_days, metas[1].rental_days), (0, 365));
        assert_eq!(
            (
                metas[0].key,
                metas[0].price,
                metas[0].ref_price,
                metas[0].currency
            ),
            (1001, 500, 1_000, 0)
        );
        assert_eq!(
            (
                metas[1].key,
                metas[1].price,
                metas[1].ref_price,
                metas[1].currency
            ),
            (1002, 25_000, 50_000, 1)
        );
    }
}
