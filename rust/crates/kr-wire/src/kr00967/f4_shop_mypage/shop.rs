use super::*;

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
    (2, 8, &[0x42, 0x2e, 0x63, 0xd2, 0x54, 0x6d]), // "B.cảm" (Emotion)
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
