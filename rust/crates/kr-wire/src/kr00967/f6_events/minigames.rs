// Event-family codecs kept as a child module of `f6_events` to preserve its public API.
use super::*;

/// F6-11A: LuckyCard (`CLuckyCardSelectDlg`, `S->C 584` & `C->S 216`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LuckyCardOfferWire {
    /// `1` = Lucci (`qty_or_amount`), `2` = Count Item (`item_sys_id, qty`),
    /// `3` = Period Item (`item_sys_id, period_days`), `4` = Exp (`qty_or_amount`),
    /// `7` = Permanent (`period = 99999`), `11` = LuckyBean (`151821 | 152111`).
    pub reward_type: u16,
    pub item_sys_id: u32,
    pub qty_or_amount: u32,
    pub period_or_extra: u32,
}

/// `S->C 584 (0x248)` (`sub_E5D3A0 -> sub_E853D0`): deliver 3 post-match LuckyCards.
pub fn encode_lucky_card_offer_584(
    player_idx: u8,
    cards: &[LuckyCardOfferWire],
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(player_idx.min(1))?;
    out.count8(cards.len())?;
    for c in cards {
        out.u16(c.reward_type)?;
        out.u32(c.item_sys_id)?;
        out.u32(c.qty_or_amount)?;
        out.u32(c.period_or_extra)?;
    }
    Ok(out.0)
}

/// `C->S 216 (0xD8)` (`sub_E91E90`): player picks a LuckyCard (`0..2`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LuckyCardPickRequest216 {
    pub player_idx: u8,
    pub card_idx: u8,
}

impl LuckyCardPickRequest216 {
    pub const OPCODE: u32 = 216;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let card_idx = r.u8()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            card_idx,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u8(self.card_idx)?;
        Ok(out.0)
    }
}

/// F6-11B: `CAMarble` (`CCAMarbleGameDlg`, `C->S 733` @ `sub_C4A230`).
/// `action`: `0` = roll dice, `1` = sync on open, `2 | 3 | 4` = claim lap/milestone reward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CaMarbleRequest733 {
    pub board_id: u8,
    pub action: u8,
    pub player_idx: u8,
}

impl CaMarbleRequest733 {
    pub const OPCODE: u32 = 733;

    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let board_id = r.u8()?;
        let action = r.u8()?;
        let player_idx = r.u8()?;
        r.finish()?;
        Ok(Self {
            board_id,
            action,
            player_idx,
        })
    }

    pub fn encode(self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.board_id)?;
        out.u8(self.action)?;
        out.u8(self.player_idx)?;
        Ok(out.0)
    }
}

/// F6-11C: `Bingo` native reward popup (`S->C 32 case 16` @ `sub_DA4840` / `sub_82E1E0`
/// -> `CBingGoRewarDlgImgBack` `sub_C23A20` + `sub_C242E0`).
pub fn encode_bingo_reward_popup_32(
    bingo_num: u32,
    title: &[u8],
    desc: &[u8],
    reward_items: [u32; 3],
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(16)?;
    out.u32(bingo_num)?;
    out.string(title)?;
    out.string(desc)?;
    for item_id in reward_items {
        out.u32(item_id)?;
    }
    Ok(out.0)
}

/// `S->C 719` (`0x00D787C0 -> 0x004914E0`): configures live `CGlobalUI` event
/// buttons (`(0, 4)` = `BtTLShop`, `(1, 8)` = `BtDailyCa`, `(2, 11)` = `BtMagicMarket`)
/// plus dynamic bottom-bar button names read at `0x004915FC` (`GlobalUI/BtMagicMarket`).
pub fn encode_global_ui_buttons_719(buttons: &[(u32, u32, bool)]) -> io::Result<Vec<u8>> {
    encode_global_ui_buttons_719_with_names(buttons, &[])
}

pub fn encode_global_ui_buttons_719_with_names(
    buttons: &[(u32, u32, bool)],
    dynamic_names: &[&[u8]],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(8 + buttons.len() * 9 + dynamic_names.len() * 28);
    inner.extend_from_slice(&(buttons.len() as u32).to_le_bytes());
    for &(category, btn_kind, enabled) in buttons {
        if category > 3 || btn_kind > 13 {
            return Err(bad_seasonal_body());
        }
        inner.extend_from_slice(&category.to_le_bytes());
        inner.extend_from_slice(&btn_kind.to_le_bytes());
        inner.push(u8::from(enabled));
    }
    inner.extend_from_slice(&(dynamic_names.len() as u32).to_le_bytes());
    for &name in dynamic_names {
        push_str32(&mut inner, name)?;
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let mut out = Writer::default();
    out.u8(1)?;
    out.blob(&stream)?;
    Ok(out.0)
}

/// Unified `CGachaponSingleton` (`KR 00967`, `0x12a9ec0`) codecs for
/// `CBasketDlg` (`568`/`569`/`572`/`564` -> `292`/`293`/`290`),
/// `CBingBingDlg` (`562`/`564` -> `290`) and `CBigLuckBoxDlg` (`563` -> `290`).
/// See `docs/f6/re-gachapon-protocol.md` for exact `kr-full.exe` VAs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketListRequest569 {
    pub basket_type: u8,
}

impl BasketListRequest569 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let basket_type = r.u8()?;
        r.finish()?;
        Ok(Self { basket_type })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.basket_type)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketWhackRequest568 {
    pub slot_mode: u8,
    pub field_a: u32,
    pub hammer_sys_item_id: u32,
    pub egg_id: u32,
    pub whack_count: u32,
    pub selected_idx: u32,
    pub flag1: u8,
    pub flag2: u8,
}

impl BasketWhackRequest568 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let slot_mode = r.u8()?;
        let field_a = r.u32()?;
        let hammer_sys_item_id = r.u32()?;
        let egg_id = r.u32()?;
        let whack_count = r.u32()?;
        let selected_idx = r.u32()?;
        let flag1 = r.u8()?;
        let flag2 = r.u8()?;
        r.finish()?;
        Ok(Self {
            slot_mode,
            field_a,
            hammer_sys_item_id,
            egg_id,
            whack_count,
            selected_idx,
            flag1,
            flag2,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.slot_mode)?;
        out.u32(self.field_a)?;
        out.u32(self.hammer_sys_item_id)?;
        out.u32(self.egg_id)?;
        out.u32(self.whack_count)?;
        out.u32(self.selected_idx)?;
        out.u8(self.flag1)?;
        out.u8(self.flag2)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketThrowAwayRequest572 {
    pub egg_id: u32,
    pub slot_mode: u8,
}

impl BasketThrowAwayRequest572 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let egg_id = r.u32()?;
        let slot_mode = r.u8()?;
        r.finish()?;
        Ok(Self { egg_id, slot_mode })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u32(self.egg_id)?;
        out.u8(self.slot_mode)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BingBingSpinRequest562 {
    pub card_mode: u8,
    pub coupon_sn: u32,
    pub count: u32,
}

impl BingBingSpinRequest562 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let card_mode = r.u8()?;
        let coupon_sn = r.u32()?;
        let count = r.u32()?;
        r.finish()?;
        Ok(Self {
            card_mode,
            coupon_sn,
            count,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.card_mode)?;
        out.u32(self.coupon_sn)?;
        out.u32(self.count)?;
        Ok(out.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigLuckBoxOpenRequest563 {
    pub box_type: u8,
    pub item_sn: u32,
}

impl BigLuckBoxOpenRequest563 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let box_type = r.u8()?;
        let item_sn = r.u32()?;
        r.finish()?;
        Ok(Self { box_type, item_sn })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.box_type)?;
        out.u32(self.item_sn)?;
        Ok(out.0)
    }
}

/// `C->S 571 (0x23b)` (`0x1076adb` / `0xbec4b0`): open Basket Egg dialog request (`u8 mode`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketOpenRequest571 {
    pub mode: u8,
}

impl BasketOpenRequest571 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let mode = r.u8()?;
        r.finish()?;
        Ok(Self { mode })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.mode)?;
        Ok(out.0)
    }
}

/// `C->S 575 (0x23f)` (`0xbec645` / `0x1076c67`): open `CBigLuckBoxDlg` request (`u8 player_idx`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BigLuckBoxOpenDlgRequest575 {
    pub player_idx: u8,
}

impl BigLuckBoxOpenDlgRequest575 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        r.finish()?;
        Ok(Self { player_idx })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        Ok(out.0)
    }
}

/// `S->C 295 (0x127)` (`0xd85a30`): open `CBigLuckBoxDlg` (`u8 player_idx(0..1), u32 preferred_box_sys_id`).
pub fn encode_open_bigluckbox_295(
    player_idx: u8,
    preferred_box_sys_id: u32,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(player_idx.min(1))?;
    out.u32(preferred_box_sys_id)?;
    Ok(out.0)
}

/// `S->C 682 (0x2aa)` (`CBigLuckBoxDlg::sub_BB5670 -> sub_BB5750`): list available BigLuckBox `sys_item_id`s.
pub fn encode_bigluckbox_list_682(box_sys_item_ids: &[u32]) -> io::Result<Vec<u8>> {
    let count = u8::try_from(box_sys_item_ids.len()).map_err(|_| bad_seasonal_body())?;
    let mut out = Writer::default();
    out.u8(count)?;
    for &id in box_sys_item_ids {
        out.u32(id)?;
    }
    Ok(out.0)
}

/// `C->S 774 (0x306)` (`0x117571e` `case 86`): open SelectionBox (`CSelectionItemBoxDlg`) from MyPage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionBoxOpenRequest774 {
    pub player_idx: u8,
    pub box_sys_item_id: u32,
}

impl SelectionBoxOpenRequest774 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let box_sys_item_id = r.u32()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            box_sys_item_id,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.box_sys_item_id)?;
        Ok(out.0)
    }
}

/// One selectable reward entry inside `S->C 744` (`CSelectionItemBoxDlg::sub_D787F0 -> sub_C6FA50`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionBoxOption744 {
    pub sys_item_id: u32,
    pub qty: u32,
    pub period_days: u32,
    pub desc: Vec<u8>,
    pub expire_year: u16,
    pub expire_month: u16,
    pub expire_day: u16,
}

/// `S->C 744 (0x2e8)` (`sub_D787F0`): open `CSelectionItemBoxDlg` with selectable item list.
pub fn encode_selection_box_open_744(
    player_idx: u8,
    box_sys_item_id: u32,
    options: &[SelectionBoxOption744],
) -> io::Result<Vec<u8>> {
    let mut inner = Vec::with_capacity(options.len() * 48);
    for opt in options {
        inner.extend_from_slice(&opt.sys_item_id.to_le_bytes());
        inner.extend_from_slice(&opt.qty.to_le_bytes());
        inner.extend_from_slice(&opt.period_days.to_le_bytes());
        push_str32(&mut inner, &opt.desc)?;
        inner.extend_from_slice(&encode_systemtime_16(
            opt.expire_year,
            opt.expire_month,
            opt.expire_day,
            23,
        ));
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    let count = u32::try_from(options.len()).map_err(|_| bad_seasonal_body())?;
    let mut out = Writer::default();
    out.u8(player_idx.min(1))?;
    out.u32(box_sys_item_id)?;
    out.u32(count)?;
    out.blob(&stream)?;
    Ok(out.0)
}

/// `C->S 773 (0x305)` (`sub_C708F0` at `0xc70a61`): player confirms chosen option index in `CSelectionItemBoxDlg`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionBoxChooseRequest773 {
    pub player_idx: u8,
    pub box_sys_item_id: u32,
    pub selected_idx: u32,
}

impl SelectionBoxChooseRequest773 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let box_sys_item_id = r.u32()?;
        let selected_idx = r.u32()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            box_sys_item_id,
            selected_idx,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.box_sys_item_id)?;
        out.u32(self.selected_idx)?;
        Ok(out.0)
    }
}

/// `S->C 745 (0x2e9)` (`sub_C70190`): `CSelectionItemBoxDlg` success reply (`u8 ok=1, u32 chosen_sys_item_id`).
pub fn encode_selection_box_result_745_ok(chosen_sys_item_id: u32) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(1)?;
    out.u32(chosen_sys_item_id)?;
    Ok(out.0)
}

/// `S->C 745 (0x2e9)` (`sub_C70190`): `CSelectionItemBoxDlg` error reply (`u8 ok=0, u8 err_code 1..=5`).
pub fn encode_selection_box_result_745_err(err_code: u8) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(0)?;
    out.u8(err_code)?;
    Ok(out.0)
}

/// `C->S 586 (0x24a)` (`0xbec5c0`): open `CBbokkiDlg` (`MarbleCoin` / Hũ Ngọc) (`u8 player_idx`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinOpenRequest586 {
    pub player_idx: u8,
}

impl MarbleCoinOpenRequest586 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        r.finish()?;
        Ok(Self { player_idx })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        Ok(out.0)
    }
}

/// `S->C 328 (0x148)` (`sub_D85AF0 -> sub_12A9B00`): open `CBbokkiDlg` (`u8 player_idx, u32 preferred_coin_id, u8 bonus_flag`).
pub fn encode_marble_coin_open_328(
    player_idx: u8,
    preferred_coin_sys_id: u32,
    bonus_flag: u8,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(player_idx.min(1))?;
    out.u32(preferred_coin_sys_id)?;
    out.u8(bonus_flag)?;
    Ok(out.0)
}

/// `C->S 587 (0x24b)` (`0xc06ed0`): request MarbleCoin key list & counts (`u8 player_idx`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinListRequest587 {
    pub player_idx: u8,
}

impl MarbleCoinListRequest587 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        r.finish()?;
        Ok(Self { player_idx })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        Ok(out.0)
    }
}

/// `S->C 329 (0x149)` (`sub_C07FF0`): deliver MarbleCoin `(coin_sys_item_id, owned_qty)` pairs.
pub fn encode_marble_coin_list_329(reset_idx: bool, entries: &[(u32, u32)]) -> io::Result<Vec<u8>> {
    let count = u32::try_from(entries.len()).map_err(|_| bad_seasonal_body())?;
    let mut out = Writer::default();
    out.u8(u8::from(reset_idx))?;
    out.u32(count)?;
    for &(coin_sys_id, owned_qty) in entries {
        out.u32(coin_sys_id)?;
        out.u32(owned_qty)?;
    }
    Ok(out.0)
}

/// `C->S 588 (0x24c)` (`0xc04120`): crack a MarbleCoin jar (`CBbokkiDlg`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinCrackRequest588 {
    pub player_idx: u8,
    pub jar_slot_idx: u8,
    pub use_count: u8,
    pub is_bonus: u8,
    pub is_blood: u8,
    pub coin_sys_item_id: u32,
}

impl MarbleCoinCrackRequest588 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let jar_slot_idx = r.u8()?;
        let use_count = r.u8()?;
        let is_bonus = r.u8()?;
        let is_blood = r.u8()?;
        let coin_sys_item_id = r.u32()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            jar_slot_idx,
            use_count,
            is_bonus,
            is_blood,
            coin_sys_item_id,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u8(self.jar_slot_idx)?;
        out.u8(self.use_count)?;
        out.u8(self.is_bonus)?;
        out.u8(self.is_blood)?;
        out.u32(self.coin_sys_item_id)?;
        Ok(out.0)
    }
}

/// `C->S 589 (0x24d)` (`0xc06ff7`): MarbleCoin try-again / confirm (`u8 player_idx, u32 coin_sys_id, u8 flag`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinRetryRequest589 {
    pub player_idx: u8,
    pub coin_sys_item_id: u32,
    pub flag: u8,
}

impl MarbleCoinRetryRequest589 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let coin_sys_item_id = r.u32()?;
        let flag = r.u8()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            coin_sys_item_id,
            flag,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.coin_sys_item_id)?;
        out.u8(self.flag)?;
        Ok(out.0)
    }
}

/// `C->S 590 (0x24e)` (`0xc07096`): MarbleCoin regenerate jars (`u8 player_idx, u8 is_blood, u8 is_bonus, u8 flag`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinRegenRequest590 {
    pub player_idx: u8,
    pub is_blood: u8,
    pub is_bonus: u8,
    pub flag: u8,
}

impl MarbleCoinRegenRequest590 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let is_blood = r.u8()?;
        let is_bonus = r.u8()?;
        let flag = r.u8()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            is_blood,
            is_bonus,
            flag,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u8(self.is_blood)?;
        out.u8(self.is_bonus)?;
        out.u8(self.flag)?;
        Ok(out.0)
    }
}

/// `C->S 592 (0x250)` (`0xc098d4`): MarbleCoin bonus-board toggle (`u8 player_idx, u32 coin_sys_id, u8 enter_bonus, u8 flag`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarbleCoinBonusRequest592 {
    pub player_idx: u8,
    pub coin_sys_item_id: u32,
    pub enter_bonus: u8,
    pub flag: u8,
}

impl MarbleCoinBonusRequest592 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let coin_sys_item_id = r.u32()?;
        let enter_bonus = r.u8()?;
        let flag = r.u8()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            coin_sys_item_id,
            enter_bonus,
            flag,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.coin_sys_item_id)?;
        out.u8(self.enter_bonus)?;
        out.u8(self.flag)?;
        Ok(out.0)
    }
}

/// One preview reward slot in `S->C 330` (`sub_C08170`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarbleCoinPreviewSlot330 {
    pub slot_idx: u32,
    pub group_id: u32,
    pub reward_sys_item_id: u32,
    pub qty: u32,
    pub period_days: u32,
    pub extra: u32,
}

/// `S->C 330 (0x14a)` (`sub_C08170`): deliver preview/bonus jar rewards.
pub fn encode_marble_coin_preview_330(slots: &[MarbleCoinPreviewSlot330]) -> io::Result<Vec<u8>> {
    let count = u32::try_from(slots.len()).map_err(|_| bad_seasonal_body())?;
    let mut out = Writer::default();
    out.u32(count)?;
    for s in slots {
        out.u32(s.slot_idx)?;
        out.u32(s.group_id)?;
        out.u32(s.reward_sys_item_id)?;
        out.u32(s.qty)?;
        out.u32(s.period_days)?;
        out.u32(s.extra)?;
    }
    Ok(out.0)
}

/// `S->C 331 (0x14b)` (`sub_C083E0`): MarbleCoin gauge / mode sync reply.
pub fn encode_marble_coin_state_331(
    ok: bool,
    player_idx: u8,
    coin_sys_item_id: u32,
    is_bonus: bool,
    trigger_bonus_anim: bool,
    gauge_add: u32,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(u8::from(ok))?;
    out.u8(player_idx.min(1))?;
    out.u32(coin_sys_item_id)?;
    out.u8(u8::from(is_bonus))?;
    out.u8(u8::from(trigger_bonus_anim))?;
    out.u32(gauge_add)?;
    Ok(out.0)
}

/// `S->C 332 (0x14c)` (`sub_C08540`): MarbleCoin blood-mode flag reply.
pub fn encode_marble_coin_blood_332(flag: u8) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(flag)?;
    Ok(out.0)
}

/// `C->S 722 (0x2d2)` (`CItemPeriodChangerDlg::sub_C90D80`): apply TimeStop (`77_173`) to a timed item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeStopRequest722 {
    pub player_idx: u8,
    pub timestop_sys_item_id: u32,
    pub target_sys_item_id: u32,
}

impl TimeStopRequest722 {
    pub fn decode(body: &[u8]) -> io::Result<Self> {
        let mut r = Reader::new(body)?;
        let player_idx = r.u8()?;
        let timestop_sys_item_id = r.u32()?;
        let target_sys_item_id = r.u32()?;
        r.finish()?;
        Ok(Self {
            player_idx,
            timestop_sys_item_id,
            target_sys_item_id,
        })
    }

    pub fn encode(&self) -> io::Result<Vec<u8>> {
        let mut out = Writer::default();
        out.u8(self.player_idx)?;
        out.u32(self.timestop_sys_item_id)?;
        out.u32(self.target_sys_item_id)?;
        Ok(out.0)
    }
}

/// `S->C 317 (0x13d)` (`sub_D84410`) success branch:
/// `u8 ok(1), u8 player_idx, u32 timestop_sys_id, u32 target_sys_id, 8*u16 SYSTEMTIME (CRecvPacket+128), u32 new_hours`.
pub fn encode_timestop_result_317_ok(
    player_idx: u8,
    timestop_sys_item_id: u32,
    target_sys_item_id: u32,
    expire_year: u16,
    expire_month: u16,
    expire_day: u16,
    new_hours: u32,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(1)?;
    out.u8(player_idx.min(1))?;
    out.u32(timestop_sys_item_id)?;
    out.u32(target_sys_item_id)?;
    // `CRecvPacket::vtable+128` (`sub_14EE150`) executes 8 sequential `ReadU16` (`+64`) calls.
    out.u16(expire_year)?;
    out.u16(expire_month)?;
    out.u16(0)?; // wDayOfWeek
    out.u16(expire_day)?;
    out.u16(0)?; // wHour
    out.u16(0)?; // wMinute
    out.u16(0)?; // wSecond
    out.u16(0)?; // wMilliseconds
    out.u32(new_hours)?;
    Ok(out.0)
}

/// `S->C 317 (0x13d)` (`sub_D84410`) failure branch (`PeriodChange_fail`).
pub fn encode_timestop_result_317_err(
    player_idx: u8,
    timestop_sys_item_id: u32,
    target_sys_item_id: u32,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(0)?;
    out.u8(player_idx.min(1))?;
    out.u32(timestop_sys_item_id)?;
    out.u32(target_sys_item_id)?;
    Ok(out.0)
}

/// `S->C 294 (0x126)` (`0xd85940`): server-side open `CBasketDlg` (`u8 mode(0..1), u8 flag, u32 item_id`).
pub fn encode_open_basket_294(mode: u8, flag: u8, item_id: u32) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(mode.min(1))?;
    out.u8(flag)?;
    out.u32(item_id)?;
    Ok(out.0)
}

/// Entry inside `S->C 292` (`CBasketDlg::0x129ac60`) `CISmartStream`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BasketEggEntry292 {
    pub egg_id: u32,
    pub hammer_sys_item_id: u32,
    pub egg_group_or_cost: u32,
    pub label: Vec<u8>,
    pub egg_color: u8,
}

/// `S->C 292 (0x124)` (`0x129ac60`): `u32 count` + (when `count > 0`) `CISmartStream`.
pub fn encode_basket_list_292(entries: &[BasketEggEntry292]) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    let count = u32::try_from(entries.len()).map_err(|_| bad_seasonal_body())?;
    out.u32(count)?;
    if !entries.is_empty() {
        let mut inner = Vec::with_capacity(entries.len() * 24);
        for e in entries {
            inner.extend_from_slice(&e.egg_id.to_le_bytes());
            inner.extend_from_slice(&e.hammer_sys_item_id.to_le_bytes());
            inner.extend_from_slice(&e.egg_group_or_cost.to_le_bytes());
            push_str32(&mut inner, &e.label)?;
            inner.push(e.egg_color);
        }
        let stream = encode_smart_stream_18_raw(&inner)?;
        out.blob(&stream)?;
    }
    Ok(out.0)
}

/// `S->C 293 (0x125)` (`0x129ae70`): `u32 count`, `count * (u32 sys_item_id, u32 qty)`.
pub fn encode_basket_display_293(items: &[(u32, u32)]) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    let count = u32::try_from(items.len()).map_err(|_| bad_seasonal_body())?;
    out.u32(count)?;
    for &(sys_item_id, qty) in items {
        out.u32(sys_item_id)?;
        out.u32(qty)?;
    }
    Ok(out.0)
}

/// Single reward item inside `S->C 290` (`0x12aa56d`) `CISmartStream`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GachaponRewardItem290 {
    pub item_sn: u32,
    pub sys_item_id: u32,
    pub term_or_expire: u32,
    pub qty: u32,
    pub extra_flag: u32,
    pub prize_label: Vec<u8>,
    /// Verified at `CA.exe 0x12aa5e7 -> [ebp-0xf0] -> 0x12aa856`: nonzero triggers
    /// the `GetOfflinePrize` modal popup (`"Quà nhận được khi bạn vắng mặt: %s"`).
    /// Must be `0` for live draws.
    pub is_rare_announce: u8,
    /// Sub-items actually inserted into `CInventory` (`0x11aece0`) as `(sys_item_id, term, qty)`.
    pub bag_inserts: Vec<(u32, u32, u32)>,
}

/// Unified `S->C 290 (0x122)` (`0x12aa3c8`) success payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GachaponSuccess290 {
    pub slot_or_kind: u8,
    pub consumed_item_sn: u32,
    pub consumed_qty: u32,
    pub bonus_coupon_add: u32,
    pub timestamp_bits: u64,
    pub result_flag: u8,
    pub param_a: u32,
    pub is_offline_prize: u8,
    pub is_multi_mode: u8,
    pub is_alt_mode: u8,
    pub param_b: u32,
    pub rewards: Vec<GachaponRewardItem290>,
    pub extra_display: Vec<(u32, u32)>,
}

/// `S->C 290 (0x122)` error branch (`0x12aa2f8..0x12aa3c3`).
pub fn encode_gachapon_result_290_err(
    err_a: u32,
    err_b: u32,
    err_code: i8,
    extra: Option<u32>,
) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(0)?;
    out.u32(err_a)?;
    out.u32(err_b)?;
    out.u8(err_code as u8)?;
    match err_code {
        3 => out.u8(extra.unwrap_or(0) as u8)?,
        7 => out.u32(extra.unwrap_or(0))?,
        _ => {}
    }
    Ok(out.0)
}

/// `S->C 290 (0x122)` success branch (`0x12aa3c8..0x12aaae0`).
pub fn encode_gachapon_result_290_ok(res: &GachaponSuccess290) -> io::Result<Vec<u8>> {
    let mut out = Writer::default();
    out.u8(1)?;
    out.u8(res.slot_or_kind)?;
    out.u32(res.consumed_item_sn)?;
    out.u32(res.consumed_qty)?;
    out.u32(res.bonus_coupon_add)?;
    out.u64(res.timestamp_bits)?;
    out.u8(res.result_flag)?;
    out.u32(res.param_a)?;
    out.u8(res.is_offline_prize)?;
    out.u8(res.is_multi_mode)?;
    out.u8(res.is_alt_mode)?;
    out.u32(res.param_b)?;

    let mut inner = Vec::with_capacity(64 + res.rewards.len() * 48);
    let reward_cnt = u8::try_from(res.rewards.len()).map_err(|_| bad_seasonal_body())?;
    inner.push(reward_cnt);
    for item in &res.rewards {
        inner.extend_from_slice(&item.item_sn.to_le_bytes());
        inner.extend_from_slice(&item.sys_item_id.to_le_bytes());
        inner.extend_from_slice(&item.term_or_expire.to_le_bytes());
        inner.extend_from_slice(&item.qty.to_le_bytes());
        inner.extend_from_slice(&item.extra_flag.to_le_bytes());
        push_str32(&mut inner, &item.prize_label)?;
        inner.push(item.is_rare_announce);
        let sub_cnt = u8::try_from(item.bag_inserts.len()).map_err(|_| bad_seasonal_body())?;
        inner.push(sub_cnt);
        for &(sub_sys_id, sub_term, sub_qty) in &item.bag_inserts {
            inner.extend_from_slice(&sub_sys_id.to_le_bytes());
            inner.extend_from_slice(&sub_term.to_le_bytes());
            inner.extend_from_slice(&sub_qty.to_le_bytes());
        }
    }
    let extra_cnt = u8::try_from(res.extra_display.len()).map_err(|_| bad_seasonal_body())?;
    inner.push(extra_cnt);
    for &(sys_id, qty) in &res.extra_display {
        inner.extend_from_slice(&sys_id.to_le_bytes());
        inner.extend_from_slice(&qty.to_le_bytes());
    }
    let stream = encode_smart_stream_18_raw(&inner)?;
    out.blob(&stream)?;
    Ok(out.0)
}
