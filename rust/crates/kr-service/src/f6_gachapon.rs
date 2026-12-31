//! F6 Unified Gachapon & Basket Egg (`알쏭달쏭 쾅쾅` / `CGachaponSingleton`) engine.
//!
//! Supports `KR 00967` opcodes verified in `docs/f6/re-gachapon-protocol.md`:
//! - `C->S 569` (`0x239`): `CBasketDlg` open / request egg basket list -> `S->C 292` + `S->C 293`
//! - `C->S 568` (`0x238`): `CBasketDlg` whack egg -> atomic SQLite hammer deduction & reward grant -> `S->C 290`
//! - `C->S 572` (`0x23c`): `CBasketDlg` throw away / consume egg set -> rotate server `egg_seq`, no reply (avoids wiping reveal & resetting hammer)
//! - `C->S 564` (`0x234`): close gachapon dialog -> clean no-op
//! - `C->S 562` (`0x232`): `CBingBingDlg` spin (shared engine; client-side gated by `0x4960a0`)
//! - `C->S 563` (`0x233`): `CBigLuckBoxDlg` open (shared engine)
//!
//! 100% Free-to-Play LANBoom policy: hammers/tickets are obtained with free Lucci or
//! in-game rewards only; loot weights are transparent server design constants.

#![deny(unsafe_code)]

use crate::{
    accounts::{Error as AccountError, F6ConsumeSpec, F6GrantSpec, ItemGrant, Store},
    f5_choco_router::C4Delivery,
};
use kr_wire::kr00967::{
    f6_events::{
        BasketEggEntry292, BasketListRequest569, BasketOpenRequest571, BasketThrowAwayRequest572,
        BasketWhackRequest568, BigLuckBoxOpenDlgRequest575, BigLuckBoxOpenRequest563,
        BingBingSpinRequest562, GachaponRewardItem290, GachaponSuccess290,
        MarbleCoinBonusRequest592, MarbleCoinCrackRequest588, MarbleCoinListRequest587,
        MarbleCoinOpenRequest586, MarbleCoinPreviewSlot330, MarbleCoinRegenRequest590,
        MarbleCoinRetryRequest589, SelectionBoxChooseRequest773, SelectionBoxOpenRequest774,
        SelectionBoxOption744, TimeStopRequest722, encode_basket_display_293,
        encode_basket_list_292, encode_bigluckbox_list_682, encode_gachapon_result_290_err,
        encode_gachapon_result_290_ok, encode_marble_coin_blood_332, encode_marble_coin_list_329,
        encode_marble_coin_open_328, encode_marble_coin_preview_330, encode_marble_coin_state_331,
        encode_open_basket_294, encode_open_bigluckbox_295, encode_selection_box_open_744,
        encode_selection_box_result_745_err, encode_selection_box_result_745_ok,
        encode_timestop_result_317_err, encode_timestop_result_317_ok,
    },
    lucci135, wire_lucci_u32,
};
use std::{collections::HashMap, io};

/// Verified `KR 00967` Hammer item IDs from `fxstock1..2.ini`:
/// - `150443` (`stock_id = 1500590/1500591`, `스페셜 쾅쾅망치`, `ItemHammer11`)
/// - `150444` (`stock_id = 1500592/1500593`, `스페셜 쾅쾅망치 플러스`, `ItemHammer12`)
/// - `87002`  (`stock_id = 1501440/1600579`, `쾅쾅 망치(쿠폰용)`, `Icon/ItemHammer`)
/// - `87004`  (`stock_id = 1601121..23/1601130/3700058`, `블루 쾅쾅`, `Icon/ItemHammer03`)
/// - `87005`  (`stock_id = 1601124..26`, `블루 쾅쾅 플러스`, `Icon/ItemHammer04`)
/// - `87007`  (`stock_id = 1500443..45/1600627..29`, `하트 쾅쾅`, `Icon/ItemHammer06`)
/// - `87006`  (`stock_id = 1500446..48/1600630..32`, `하트 쾅쾅 플러스`, `Icon/ItemHammer05`)
/// - `87011`  (`stock_id = 1600555..57/1601500`, `프리미엄 쾅쾅망치`, `Icon/ItemHammer10`)
/// - `151619` (`stock_id = 1501887..88/1600730..31`, `성탄 쾅쾅`, `Icon/ItemHammer16` -> `08`)
pub const SPECIAL_HAMMER_SYS_ID: u32 = 150_443;
pub const SPECIAL_HAMMER_STOCK_ID: u32 = 1_500_590;
pub const PLUS_HAMMER_SYS_ID: u32 = 150_444;
pub const PLUS_HAMMER_STOCK_ID: u32 = 1_500_592;
pub const COUPON_HAMMER_SYS_ID: u32 = 87_002;
pub const COUPON_HAMMER_STOCK_ID: u32 = 1_501_440;
pub const BLUE_HAMMER_SYS_ID: u32 = 87_004;
pub const BLUE_PLUS_HAMMER_SYS_ID: u32 = 87_005;
pub const HEART_HAMMER_SYS_ID: u32 = 87_007;
pub const HEART_PLUS_HAMMER_SYS_ID: u32 = 87_006;
pub const PREMIUM_HAMMER_SYS_ID: u32 = 87_011;
pub const XMAS_HAMMER_SYS_ID: u32 = 151_619;
/// `sys_item_id = 1` (`Item/Niddle`), `2` (`Item/Dart`), `10_031` (`Item/Shield`), `173` (`Item/Spring`).
/// (Previously mis-mapped to `50_001/50_002/50_004`, which are `Item/ItemCoupleRing*` in KR 00967!)
pub const BATTLE_NEEDLE_SYS_ID: u32 = 1;
pub const BATTLE_DART_SYS_ID: u32 = 2;
pub const BATTLE_SHIELD_SYS_ID: u32 = 10_031;
pub const BATTLE_SPRING_SYS_ID: u32 = 173;

/// Verified `KR 00967` BingBing Coupon item IDs (`item_type = 34`, `field_56 = 0` in `S->C 51`
/// so `CBingBingDlg::0x12a2468` lists ONLY BingBing tickets and never egg hammers).
/// - `150457` (`stock_id = 8000281`, `럭키빙빙_글로리`, `Icon/ItemLottery26`)
/// - `153450` (`stock_id = 8000140`, `감마데이 가챠폰`, `Icon/ItemLottery30`)
/// - `153451` (`stock_id = 8000141`, `감마데이 황금 가챠폰`, `Icon/ItemLottery31`)
pub const BINGBING_GLORY_SYS_ID: u32 = 150_457;
pub const BINGBING_COUPON_STOCK_ID: u32 = 8_000_281;
pub const BINGBING_GAMMA_SYS_ID: u32 = 153_450;
pub const BINGBING_GAMMA_STOCK_ID: u32 = 8_000_140;
pub const BINGBING_GOLDEN_SYS_ID: u32 = 153_451;
pub const BINGBING_GOLDEN_STOCK_ID: u32 = 8_000_141;

pub const fn is_bingbing_ticket_sys_id(sys_item_id: u32) -> bool {
    matches!(
        sys_item_id,
        BINGBING_GLORY_SYS_ID
            | BINGBING_GAMMA_SYS_ID
            | BINGBING_GOLDEN_SYS_ID
            | 152_206
            | 152_264
            | 152_265
    )
}

/// Verified `KR 00967` BigLuckBox `sys_item_id`s from `fxstock1..3.ini` (`type = 34`,
/// `Icon/ItemBigLuckBox00..15`), exposed via `S->C 682` inside `CBigLuckBoxDlg`.
pub const BIGLUCKBOX_GENERAL_SYS_ID: u32 = 150_732;
pub const BIGLUCKBOX_CHAR_SYS_ID: u32 = 152_052;
pub const BIGLUCKBOX_PET_SYS_ID: u32 = 152_053;
pub const BIGLUCKBOX_BOMB_SYS_ID: u32 = 152_054;
pub const BIGLUCKBOX_EVENT_SYS_ID: u32 = 153_591;

pub const BIGLUCKBOX_CATALOG_SYS_IDS: &[u32] = &[
    BIGLUCKBOX_GENERAL_SYS_ID,
    BIGLUCKBOX_CHAR_SYS_ID,
    BIGLUCKBOX_PET_SYS_ID,
    BIGLUCKBOX_BOMB_SYS_ID,
    BIGLUCKBOX_EVENT_SYS_ID,
];

/// Verified `KR 00967` `MMarble` (`CBasketDlg mode=1`) hammers & `MarbleCoin` (`CBbokkiDlg`) keys:
/// - `151108` (`Icon/ItemHammer14`, `Đập ma thuật`)
/// - `151109` (`Icon/ItemHammer15`, `Đập ma thuật nâng cao`)
/// - `150565` (`Icon/ItemBbokkiKey00`, `Chìa khóa báu thú`)
/// - `150583` (`Icon/ItemBbokkiKey01`, `Chìa khóa báu thú+`)
/// - `150946` (`Icon/ItemBbokkiKey05`, `Chìa khóa rồng thần`)
pub const MMARBLE_HAMMER_SYS_ID: u32 = 151_108;
pub const MMARBLE_PLUS_HAMMER_SYS_ID: u32 = 151_109;
pub const MARBLE_KEY_STD_SYS_ID: u32 = 150_565;
pub const MARBLE_KEY_PLUS_SYS_ID: u32 = 150_583;
pub const MARBLE_KEY_DRAGON_SYS_ID: u32 = 150_946;

pub const MARBLE_COIN_CATALOG_SYS_IDS: &[u32] = &[
    MARBLE_KEY_STD_SYS_ID,
    MARBLE_KEY_PLUS_SYS_ID,
    MARBLE_KEY_DRAGON_SYS_ID,
];

/// Verified `KR 00967` `TimeStop` item (`fxstock1.ini`: `stock_id = 1_500_474`, `kind = 38`,
/// `icon = Item/ItemTimeStop`, opens `CItemPeriodChangerDlg` / `Shop/S_DlgTimeStop`).
pub const TIMESTOP_SYS_ID: u32 = 77_173;
pub const TIMESTOP_STOCK_ID: u32 = 1_500_474;

pub const MMARBLE_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: 151_912,
        qty: 5,
        weight: 26,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Bột đỏ (x5)",
        label_en: b"Red Powder (x5)",
    },
    GachaponLootEntry {
        sys_item_id: 151_913,
        qty: 3,
        weight: 22,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Bột vàng (x3)",
        label_en: b"Gold Powder (x3)",
    },
    GachaponLootEntry {
        sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
        qty: 3,
        weight: 20,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "CD Boom (x3)",
        label_en: b"Boom CD (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 151_248,
        qty: 2,
        weight: 16,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Đồng hồ cát (x2)",
        label_en: b"Sandglass (x2)",
    },
    GachaponLootEntry {
        sys_item_id: 151_419,
        qty: 3,
        weight: 11,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Đá mở khóa thú cưng (x3)",
        label_en: b"Pet Unlock Stone (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 150_552,
        qty: 1,
        weight: 5,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Trang trí Ngọc Phép hiếm",
        label_en: b"Rare Magic Marble Prize",
    },
];

pub const MARBLE_COIN_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_NEEDLE_SYS_ID,
        qty: 15,
        weight: 26,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x15)",
        label_en: b"Needle (x15)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SHIELD_SYS_ID,
        qty: 15,
        weight: 24,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x15)",
        label_en: b"Shield (x15)",
    },
    GachaponLootEntry {
        sys_item_id: SPECIAL_HAMMER_SYS_ID,
        qty: 3,
        weight: 20,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Búa đập trứng (x3)",
        label_en: b"Egg Hammer (x3)",
    },
    GachaponLootEntry {
        sys_item_id: BINGBING_GLORY_SYS_ID,
        qty: 3,
        weight: 15,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Vé BingBing (x3)",
        label_en: b"BingBing Ticket (x3)",
    },
    GachaponLootEntry {
        sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
        qty: 3,
        weight: 10,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "CD Boom (x3)",
        label_en: b"Boom CD (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 20_010,
        qty: 1,
        weight: 5,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Bom nước Hũ Ngọc #10",
        label_en: b"Marble Jar Bomb #10",
    },
];

/// LANBoom F6-06 SelectionBox (`item_type = 86`, `sub_1174FC0 case 86`) `sys_item_id`s
/// registered into `S->C 51` (`account_serving.rs`).
pub const SELECTION_BOX_GENERAL_SYS_ID: u32 = 700_100;
pub const SELECTION_BOX_BOMB_SYS_ID: u32 = 700_101;

#[derive(Clone, Copy, Debug)]
pub struct SelectionBoxChoiceSpec {
    pub sys_item_id: u32,
    pub qty: u32,
    pub permanent: bool,
    pub period_days: u32,
    pub desc_vi: &'static str,
    pub desc_en: &'static str,
}

pub const SELECTION_BOX_GENERAL_CHOICES: &[SelectionBoxChoiceSpec] = &[
    SelectionBoxChoiceSpec {
        sys_item_id: SPECIAL_HAMMER_SYS_ID,
        qty: 5,
        permanent: false,
        period_days: 0,
        desc_vi: "Búa đập trứng x5",
        desc_en: "Egg Hammer x5",
    },
    SelectionBoxChoiceSpec {
        sys_item_id: BINGBING_GLORY_SYS_ID,
        qty: 5,
        permanent: false,
        period_days: 0,
        desc_vi: "Vé quay BingBing x5",
        desc_en: "BingBing Ticket x5",
    },
    SelectionBoxChoiceSpec {
        sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
        qty: 5,
        permanent: false,
        period_days: 0,
        desc_vi: "CD Boom x5",
        desc_en: "Boom CD x5",
    },
    SelectionBoxChoiceSpec {
        sys_item_id: 151_248,
        qty: 3,
        permanent: false,
        period_days: 0,
        desc_vi: "Đồng hồ cát x3",
        desc_en: "Sandglass x3",
    },
    SelectionBoxChoiceSpec {
        sys_item_id: 151_419,
        qty: 3,
        permanent: false,
        period_days: 0,
        desc_vi: "Đá mở khóa thú cưng x3",
        desc_en: "Pet Unlock Stone x3",
    },
    SelectionBoxChoiceSpec {
        sys_item_id: 151_705,
        qty: 1,
        permanent: true,
        period_days: 0,
        desc_vi: "Cần câu chuyên nghiệp",
        desc_en: "Pro Fishing Rod",
    },
];

pub const SELECTION_BOX_BOMB_CHOICES: &[SelectionBoxChoiceSpec] = &[
    SelectionBoxChoiceSpec {
        sys_item_id: 20_001,
        qty: 1,
        permanent: true,
        period_days: 0,
        desc_vi: "Bom nước cổ điển #1",
        desc_en: "Classic Water Bomb #1",
    },
    SelectionBoxChoiceSpec {
        sys_item_id: 20_005,
        qty: 1,
        permanent: true,
        period_days: 0,
        desc_vi: "Bom nước phong cách #5",
        desc_en: "Style Water Bomb #5",
    },
    SelectionBoxChoiceSpec {
        sys_item_id: 20_010,
        qty: 1,
        permanent: true,
        period_days: 0,
        desc_vi: "Bom nước đặc biệt #10",
        desc_en: "Special Water Bomb #10",
    },
    SelectionBoxChoiceSpec {
        sys_item_id: 20_015,
        qty: 1,
        permanent: true,
        period_days: 0,
        desc_vi: "Bom nước ngôi sao #15",
        desc_en: "Star Water Bomb #15",
    },
    SelectionBoxChoiceSpec {
        sys_item_id: 20_020,
        qty: 1,
        permanent: true,
        period_days: 0,
        desc_vi: "Bom nước cực phẩm #20",
        desc_en: "Elite Water Bomb #20",
    },
];

pub const BIGLUCKBOX_GENERAL_LOOT: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_NEEDLE_SYS_ID,
        qty: 15,
        weight: 26,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x15)",
        label_en: b"Needle (x15)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SHIELD_SYS_ID,
        qty: 15,
        weight: 24,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x15)",
        label_en: b"Shield (x15)",
    },
    GachaponLootEntry {
        sys_item_id: SPECIAL_HAMMER_SYS_ID,
        qty: 3,
        weight: 20,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Búa đập trứng (x3)",
        label_en: b"Egg Hammer (x3)",
    },
    GachaponLootEntry {
        sys_item_id: BINGBING_GLORY_SYS_ID,
        qty: 3,
        weight: 16,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Vé BingBing (x3)",
        label_en: b"BingBing Ticket (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 151_248,
        qty: 2,
        weight: 10,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Đồng hồ cát (x2)",
        label_en: b"Sandglass (x2)",
    },
    GachaponLootEntry {
        sys_item_id: 151_705,
        qty: 1,
        weight: 4,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Cần câu chuyên nghiệp",
        label_en: b"Pro Fishing Rod",
    },
];

pub const BIGLUCKBOX_CHAR_LOOT: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_NEEDLE_SYS_ID,
        qty: 20,
        weight: 30,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x20)",
        label_en: b"Needle (x20)",
    },
    GachaponLootEntry {
        sys_item_id: 10_008,
        qty: 10,
        weight: 25,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Loa (x10)",
        label_en: b"Megaphone (x10)",
    },
    GachaponLootEntry {
        sys_item_id: 151_887,
        qty: 5,
        weight: 25,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Vé phân giải (x5)",
        label_en: b"Disassemble Ticket (x5)",
    },
    GachaponLootEntry {
        sys_item_id: 151_705,
        qty: 1,
        weight: 12,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 4_000,
        label_vi: "Cần câu chuyên nghiệp",
        label_en: b"Pro Fishing Rod",
    },
    GachaponLootEntry {
        sys_item_id: 150_552,
        qty: 1,
        weight: 8,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 6_000,
        label_vi: "Trang trí hiếm",
        label_en: b"Rare Cosmetic",
    },
];

pub const BIGLUCKBOX_PET_LOOT: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: 610_001,
        qty: 20,
        weight: 35,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Thức ăn thú cưng (x20)",
        label_en: b"Pet Food (x20)",
    },
    GachaponLootEntry {
        sys_item_id: 151_419,
        qty: 3,
        weight: 25,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Đá mở khóa thú cưng (x3)",
        label_en: b"Pet Unlock Stone (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 151_351,
        qty: 50,
        weight: 20,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Mồi tôm (x50)",
        label_en: b"Shrimp Bait (x50)",
    },
    GachaponLootEntry {
        sys_item_id: 151_352,
        qty: 50,
        weight: 12,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Mồi giun (x50)",
        label_en: b"Worm Bait (x50)",
    },
    GachaponLootEntry {
        sys_item_id: 600_001,
        qty: 1,
        weight: 8,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Thú cưng Rồng Xanh",
        label_en: b"Green Dragon Pet",
    },
];

pub const BIGLUCKBOX_BOMB_LOOT: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: 20_001,
        qty: 1,
        weight: 25,
        permanent: true,
        is_rare: false,
        duplicate_lucci: 3_000,
        label_vi: "Bom nước #1",
        label_en: b"Water Bomb #1",
    },
    GachaponLootEntry {
        sys_item_id: 20_005,
        qty: 1,
        weight: 25,
        permanent: true,
        is_rare: false,
        duplicate_lucci: 3_000,
        label_vi: "Bom nước #5",
        label_en: b"Water Bomb #5",
    },
    GachaponLootEntry {
        sys_item_id: 20_010,
        qty: 1,
        weight: 20,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 4_000,
        label_vi: "Bom nước #10",
        label_en: b"Water Bomb #10",
    },
    GachaponLootEntry {
        sys_item_id: 20_015,
        qty: 1,
        weight: 18,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 4_500,
        label_vi: "Bom nước #15",
        label_en: b"Water Bomb #15",
    },
    GachaponLootEntry {
        sys_item_id: 20_020,
        qty: 1,
        weight: 12,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Bom nước #20",
        label_en: b"Water Bomb #20",
    },
];

pub const BIGLUCKBOX_EVENT_LOOT: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
        qty: 3,
        weight: 30,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "CD Boom (x3)",
        label_en: b"Boom CD (x3)",
    },
    GachaponLootEntry {
        sys_item_id: SPECIAL_HAMMER_SYS_ID,
        qty: 5,
        weight: 25,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Búa đập trứng (x5)",
        label_en: b"Egg Hammer (x5)",
    },
    GachaponLootEntry {
        sys_item_id: BINGBING_GLORY_SYS_ID,
        qty: 5,
        weight: 20,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Vé BingBing (x5)",
        label_en: b"BingBing Ticket (x5)",
    },
    GachaponLootEntry {
        sys_item_id: 151_913,
        qty: 3,
        weight: 15,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Bột vàng (x3)",
        label_en: b"Gold Powder (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 150_552,
        qty: 1,
        weight: 10,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 6_000,
        label_vi: "Vật phẩm hiếm sự kiện",
        label_en: b"Rare Event Prize",
    },
];

/// Transparent LANBoom Basket Egg loot table (100% free-to-play design weights;
/// every `sys_item_id` is verified in `kr-00967` `fxstock*.ini` and `ingame_tls/inventory.rs`).
#[derive(Clone, Copy, Debug)]
pub struct GachaponLootEntry {
    pub sys_item_id: u32,
    pub qty: u32,
    pub weight: u32,
    pub permanent: bool,
    pub is_rare: bool,
    pub duplicate_lucci: u64,
    pub label_vi: &'static str,
    pub label_en: &'static [u8],
}

pub const BASKET_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_NEEDLE_SYS_ID, // Needle
        qty: 10,
        weight: 28,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x10)",
        label_en: b"Needle (x10)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SHIELD_SYS_ID, // Shield
        qty: 10,
        weight: 26,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x10)",
        label_en: b"Shield (x10)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SPRING_SYS_ID, // Spring
        qty: 10,
        weight: 20,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Lò xo (x10)",
        label_en: b"Spring (x10)",
    },
    GachaponLootEntry {
        sys_item_id: 151_350, // Fishing bait
        qty: 50,
        weight: 16,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Mồi cám (x50)",
        label_en: b"Orange Bait (x50)",
    },
    GachaponLootEntry {
        sys_item_id: 151_348, // Basic Fishing Rod
        qty: 1,
        weight: 7,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 3_000,
        label_vi: "Cần câu cơ bản",
        label_en: b"Basic Fishing Rod",
    },
    GachaponLootEntry {
        sys_item_id: 150_552, // Verified SlotDeco/cosmetic
        qty: 1,
        weight: 3,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Vật phẩm hiếm Alsong",
        label_en: b"Rare Alsong Prize",
    },
];

/// Loot table for `PLUS_HAMMER_SYS_ID` (`150444`, `Búa đập đặc biệt Plus`).
/// `source=design` (Namu Wiki does not publish exact drop rates for KR hammers);
/// every `sys_item_id` is verified in KR `00967` `fxstock0..3.ini`.
pub const BASKET_PLUS_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_SHIELD_SYS_ID, // Shield
        qty: 15,
        weight: 22,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x15)",
        label_en: b"Shield (x15)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_NEEDLE_SYS_ID, // Needle
        qty: 15,
        weight: 20,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x15)",
        label_en: b"Needle (x15)",
    },
    GachaponLootEntry {
        sys_item_id: 151_248, // Sandglass
        qty: 2,
        weight: 18,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Đồng hồ cát (x2)",
        label_en: b"Sandglass (x2)",
    },
    GachaponLootEntry {
        sys_item_id: 150_512, // All Speaker (`Icon/ItemSpeaker_all`)
        qty: 5,
        weight: 16,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Loa toàn bộ (x5)",
        label_en: b"All Speaker (x5)",
    },
    GachaponLootEntry {
        sys_item_id: 150_336, // Star Speaker (`Icon/ItemSpeaker_star`)
        qty: 3,
        weight: 10,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Loa ngôi sao (x3)",
        label_en: b"Star Speaker (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 151_419, // Pet Unlock Stone
        qty: 3,
        weight: 6,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Đá mở khóa thú cưng (x3)",
        label_en: b"Pet Unlock Stone (x3)",
    },
    GachaponLootEntry {
        sys_item_id: TIMESTOP_SYS_ID, // TimeStop (`77173`)
        qty: 1,
        weight: 5,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Ngưng thời gian",
        label_en: b"Time Stop",
    },
    GachaponLootEntry {
        sys_item_id: 20_010, // Blue sea bomb (`Item/Bomb`)
        qty: 1,
        weight: 3,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Bóng bơi biển xanh",
        label_en: b"Blue Sea Bomb",
    },
];

/// Loot table for `COUPON_HAMMER_SYS_ID` (`87002`, `쾅쾅 망치(쿠폰용)`).
/// `source=design`: KR 00967 ships no built-in loot/probability table in client packs.
pub const BASKET_COUPON_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_NEEDLE_SYS_ID,
        qty: 10,
        weight: 26,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x10)",
        label_en: b"Needle (x10)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SHIELD_SYS_ID,
        qty: 10,
        weight: 24,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x10)",
        label_en: b"Shield (x10)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SPRING_SYS_ID,
        qty: 10,
        weight: 18,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Lò xo (x10)",
        label_en: b"Spring (x10)",
    },
    GachaponLootEntry {
        sys_item_id: 151_350,
        qty: 60,
        weight: 14,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Mồi cám (x60)",
        label_en: b"Orange Bait (x60)",
    },
    GachaponLootEntry {
        sys_item_id: BINGBING_GLORY_SYS_ID,
        qty: 1,
        weight: 9,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Vé BingBing (x1)",
        label_en: b"BingBing Ticket (x1)",
    },
    GachaponLootEntry {
        sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
        qty: 1,
        weight: 6,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "CD Boom (x1)",
        label_en: b"Boom CD (x1)",
    },
    GachaponLootEntry {
        sys_item_id: 151_348,
        qty: 1,
        weight: 3,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 3_000,
        label_vi: "Cần câu cơ bản",
        label_en: b"Basic Fishing Rod",
    },
];

/// Summer-themed loot table for `BLUE_HAMMER_SYS_ID` (`87004`, `블루 쾅쾅` / Xanh ấm áp).
/// `source=design`: inspired by Namu Wiki summer-event theme; all IDs verified in `fxstock`.
pub const BASKET_BLUE_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: 151_350,
        qty: 60,
        weight: 26,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Mồi cám (x60)",
        label_en: b"Orange Bait (x60)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SHIELD_SYS_ID,
        qty: 12,
        weight: 24,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x12)",
        label_en: b"Shield (x12)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SPRING_SYS_ID,
        qty: 12,
        weight: 18,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Lò xo (x12)",
        label_en: b"Spring (x12)",
    },
    GachaponLootEntry {
        sys_item_id: 151_912,
        qty: 3,
        weight: 14,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Bột đỏ (x3)",
        label_en: b"Red Powder (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 151_348,
        qty: 1,
        weight: 8,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 3_000,
        label_vi: "Cần câu cơ bản",
        label_en: b"Basic Fishing Rod",
    },
    GachaponLootEntry {
        sys_item_id: 20_009, // Watermelon beach bomb (`Item/Bomb`)
        qty: 1,
        weight: 6,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 4_500,
        label_vi: "Bóng bãi biển dưa hấu",
        label_en: b"Watermelon Beach Bomb",
    },
    GachaponLootEntry {
        sys_item_id: 20_010, // Blue sea bomb (`Item/Bomb`)
        qty: 1,
        weight: 4,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Bóng bơi biển xanh",
        label_en: b"Blue Sea Bomb",
    },
];

/// Summer-Plus loot table for `BLUE_PLUS_HAMMER_SYS_ID` (`87005`, `블루 쾅쾅 플러스`).
/// `source=design`: higher rare/summer-bomb rates than `87004`.
pub const BASKET_BLUE_PLUS_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_SHIELD_SYS_ID,
        qty: 15,
        weight: 22,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x15)",
        label_en: b"Shield (x15)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SPRING_SYS_ID,
        qty: 15,
        weight: 18,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Lò xo (x15)",
        label_en: b"Spring (x15)",
    },
    GachaponLootEntry {
        sys_item_id: 151_248,
        qty: 2,
        weight: 16,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Đồng hồ cát (x2)",
        label_en: b"Sandglass (x2)",
    },
    GachaponLootEntry {
        sys_item_id: 151_913,
        qty: 3,
        weight: 14,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Bột vàng (x3)",
        label_en: b"Gold Powder (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 151_705,
        qty: 1,
        weight: 10,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 4_500,
        label_vi: "Cần câu chuyên nghiệp",
        label_en: b"Pro Fishing Rod",
    },
    GachaponLootEntry {
        sys_item_id: 20_009,
        qty: 1,
        weight: 8,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 4_500,
        label_vi: "Bóng bãi biển dưa hấu",
        label_en: b"Watermelon Beach Bomb",
    },
    GachaponLootEntry {
        sys_item_id: 20_010,
        qty: 1,
        weight: 7,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Bóng bơi biển xanh",
        label_en: b"Blue Sea Bomb",
    },
    GachaponLootEntry {
        sys_item_id: TIMESTOP_SYS_ID,
        qty: 1,
        weight: 5,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Ngưng thời gian",
        label_en: b"Time Stop",
    },
];

/// Anniversary/Heart loot table for `HEART_HAMMER_SYS_ID` (`87007`, `하트 쾅쾅` / Tím bùm bùm).
/// `source=design`: inspired by Namu Wiki anniversary/love theme; all IDs verified in `fxstock`.
pub const BASKET_HEART_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_NEEDLE_SYS_ID,
        qty: 12,
        weight: 26,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x12)",
        label_en: b"Needle (x12)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SHIELD_SYS_ID,
        qty: 12,
        weight: 22,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x12)",
        label_en: b"Shield (x12)",
    },
    GachaponLootEntry {
        sys_item_id: 150_512,
        qty: 5,
        weight: 18,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Loa toàn bộ (x5)",
        label_en: b"All Speaker (x5)",
    },
    GachaponLootEntry {
        sys_item_id: BINGBING_GLORY_SYS_ID,
        qty: 2,
        weight: 14,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Vé BingBing (x2)",
        label_en: b"BingBing Ticket (x2)",
    },
    GachaponLootEntry {
        sys_item_id: 150_552, // Love All Speaker (`Item/ItemSpeaker_love_all`)
        qty: 1,
        weight: 8,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Loa tình yêu toàn bộ",
        label_en: b"Love All Speaker",
    },
    GachaponLootEntry {
        sys_item_id: 20_006, // Pink Heart Bomb (`Item/Bomb`)
        qty: 1,
        weight: 7,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 4_500,
        label_vi: "Bom tim hồng #6",
        label_en: b"Pink Heart Bomb #6",
    },
    GachaponLootEntry {
        sys_item_id: 20_008, // Pink Heart Bomb (`Item/Bomb`)
        qty: 1,
        weight: 5,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Bom tim hồng #8",
        label_en: b"Pink Heart Bomb #8",
    },
];

/// Anniversary/Heart-Plus loot table for `HEART_PLUS_HAMMER_SYS_ID` (`87006`, `하트 쾅쾅 플러스`).
/// `source=design`: higher rare/love-item rates than `87007`.
pub const BASKET_HEART_PLUS_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_NEEDLE_SYS_ID,
        qty: 15,
        weight: 20,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x15)",
        label_en: b"Needle (x15)",
    },
    GachaponLootEntry {
        sys_item_id: 150_336,
        qty: 5,
        weight: 18,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Loa ngôi sao (x5)",
        label_en: b"Star Speaker (x5)",
    },
    GachaponLootEntry {
        sys_item_id: 151_248,
        qty: 2,
        weight: 16,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Đồng hồ cát (x2)",
        label_en: b"Sandglass (x2)",
    },
    GachaponLootEntry {
        sys_item_id: 151_419,
        qty: 3,
        weight: 12,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Đá mở khóa thú cưng (x3)",
        label_en: b"Pet Unlock Stone (x3)",
    },
    GachaponLootEntry {
        sys_item_id: BINGBING_GLORY_SYS_ID,
        qty: 3,
        weight: 10,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Vé BingBing (x3)",
        label_en: b"BingBing Ticket (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 150_552,
        qty: 1,
        weight: 8,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Loa tình yêu toàn bộ",
        label_en: b"Love All Speaker",
    },
    GachaponLootEntry {
        sys_item_id: 20_006,
        qty: 1,
        weight: 6,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 4_500,
        label_vi: "Bom tim hồng #6",
        label_en: b"Pink Heart Bomb #6",
    },
    GachaponLootEntry {
        sys_item_id: 20_008,
        qty: 1,
        weight: 5,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Bom tim hồng #8",
        label_en: b"Pink Heart Bomb #8",
    },
    GachaponLootEntry {
        sys_item_id: TIMESTOP_SYS_ID,
        qty: 1,
        weight: 5,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Ngưng thời gian",
        label_en: b"Time Stop",
    },
];

/// Premium holiday loot table for `PREMIUM_HAMMER_SYS_ID` (`87011`, `프리미엄 쾅쾅망치`, 1800 Lucci).
/// `source=design`: highest-tier classic egg hammer; all icons verified present in KR 00967 packs.
pub const BASKET_PREMIUM_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: 151_248,
        qty: 3,
        weight: 18,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Đồng hồ cát (x3)",
        label_en: b"Sandglass (x3)",
    },
    GachaponLootEntry {
        sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
        qty: 3,
        weight: 16,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "CD Boom (x3)",
        label_en: b"Boom CD (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 151_419,
        qty: 4,
        weight: 15,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Đá mở khóa thú cưng (x4)",
        label_en: b"Pet Unlock Stone (x4)",
    },
    GachaponLootEntry {
        sys_item_id: 151_913,
        qty: 4,
        weight: 13,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Bột vàng (x4)",
        label_en: b"Gold Powder (x4)",
    },
    GachaponLootEntry {
        sys_item_id: BINGBING_GLORY_SYS_ID,
        qty: 4,
        weight: 11,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Vé BingBing (x4)",
        label_en: b"BingBing Ticket (x4)",
    },
    GachaponLootEntry {
        sys_item_id: TIMESTOP_SYS_ID,
        qty: 1,
        weight: 9,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Ngưng thời gian",
        label_en: b"Time Stop",
    },
    GachaponLootEntry {
        sys_item_id: 151_705,
        qty: 1,
        weight: 7,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Cần câu chuyên nghiệp",
        label_en: b"Pro Fishing Rod",
    },
    GachaponLootEntry {
        sys_item_id: 150_552,
        qty: 1,
        weight: 6,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 6_000,
        label_vi: "Loa tình yêu toàn bộ",
        label_en: b"Love All Speaker",
    },
    GachaponLootEntry {
        sys_item_id: 20_010,
        qty: 1,
        weight: 5,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 6_000,
        label_vi: "Bóng bơi biển xanh",
        label_en: b"Blue Sea Bomb",
    },
];

/// Christmas loot table for `XMAS_HAMMER_SYS_ID` (`151619`, `성탄 쾅쾅` / Búa Noel Phép).
/// `source=design`: inspired by Namu Wiki Christmas-event theme; all icons verified in KR packs.
pub const BASKET_XMAS_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_NEEDLE_SYS_ID,
        qty: 12,
        weight: 22,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x12)",
        label_en: b"Needle (x12)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SHIELD_SYS_ID,
        qty: 12,
        weight: 20,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x12)",
        label_en: b"Shield (x12)",
    },
    GachaponLootEntry {
        sys_item_id: 150_336,
        qty: 5,
        weight: 16,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Loa ngôi sao (x5)",
        label_en: b"Star Speaker (x5)",
    },
    GachaponLootEntry {
        sys_item_id: 151_248,
        qty: 2,
        weight: 14,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Đồng hồ cát (x2)",
        label_en: b"Sandglass (x2)",
    },
    GachaponLootEntry {
        sys_item_id: BINGBING_GLORY_SYS_ID,
        qty: 3,
        weight: 11,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Vé BingBing (x3)",
        label_en: b"BingBing Ticket (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 20_004, // Noel Bomb (`Item/Bomb`)
        qty: 1,
        weight: 7,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 4_500,
        label_vi: "Bom Noel #4",
        label_en: b"Noel Bomb #4",
    },
    GachaponLootEntry {
        sys_item_id: 20_015, // Noel Bomb (`Item/Bomb`)
        qty: 1,
        weight: 5,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 5_000,
        label_vi: "Bom Noel #15",
        label_en: b"Noel Bomb #15",
    },
    GachaponLootEntry {
        sys_item_id: TIMESTOP_SYS_ID,
        qty: 1,
        weight: 5,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Ngưng thời gian",
        label_en: b"Time Stop",
    },
];

#[derive(Clone, Debug, Default)]
struct PlayerGachaponState {
    egg_seq: u32,
    mmarble_seq: u32,
    last_basket_type: u8,
    spin_seq: u64,
    rng_state: u64,
}

/// Golden BingBing (`153451`, `감마데이 황금 가챠폰` / `Icon/ItemLottery31`) loot table.
/// `source=design`: higher rare/permanent rates than standard BingBing tickets.
pub const BINGBING_GOLDEN_LOOT_TABLE: &[GachaponLootEntry] = &[
    GachaponLootEntry {
        sys_item_id: BATTLE_NEEDLE_SYS_ID,
        qty: 20,
        weight: 18,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Kim (x20)",
        label_en: b"Needle (x20)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_SHIELD_SYS_ID,
        qty: 20,
        weight: 18,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Khiên (x20)",
        label_en: b"Shield (x20)",
    },
    GachaponLootEntry {
        sys_item_id: BATTLE_DART_SYS_ID,
        qty: 15,
        weight: 14,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Phi tiêu (x15)",
        label_en: b"Dart (x15)",
    },
    GachaponLootEntry {
        sys_item_id: 151_248,
        qty: 3,
        weight: 14,
        permanent: false,
        is_rare: false,
        duplicate_lucci: 0,
        label_vi: "Đồng hồ cát (x3)",
        label_en: b"Sandglass (x3)",
    },
    GachaponLootEntry {
        sys_item_id: 151_419,
        qty: 4,
        weight: 12,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Đá mở khóa thú cưng (x4)",
        label_en: b"Pet Unlock Stone (x4)",
    },
    GachaponLootEntry {
        sys_item_id: TIMESTOP_SYS_ID,
        qty: 1,
        weight: 9,
        permanent: false,
        is_rare: true,
        duplicate_lucci: 0,
        label_vi: "Ngưng thời gian",
        label_en: b"Time Stop",
    },
    GachaponLootEntry {
        sys_item_id: 150_552,
        qty: 1,
        weight: 6,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 6_000,
        label_vi: "Loa tình yêu toàn bộ",
        label_en: b"Love All Speaker",
    },
    GachaponLootEntry {
        sys_item_id: 20_010,
        qty: 1,
        weight: 5,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 6_000,
        label_vi: "Bóng bơi biển xanh",
        label_en: b"Blue Sea Bomb",
    },
    GachaponLootEntry {
        sys_item_id: 20_015,
        qty: 1,
        weight: 4,
        permanent: true,
        is_rare: true,
        duplicate_lucci: 6_000,
        label_vi: "Bom Noel #15",
        label_en: b"Noel Bomb #15",
    },
];

impl PlayerGachaponState {
    fn next_rand(&mut self, salt: u64) -> u64 {
        if self.rng_state == 0 {
            self.rng_state = 0x9E37_79B9_7F4A_7C15 ^ salt;
        }
        // SplitMix64 step — deterministic when seeded, well-distributed for weighted draws.
        self.rng_state = self.rng_state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng_state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

#[derive(Default)]
pub struct F6GachaponEngine {
    players: HashMap<i64, PlayerGachaponState>,
    english: bool,
}

impl F6GachaponEngine {
    pub fn with_english(english: bool) -> Self {
        Self {
            players: HashMap::new(),
            english,
        }
    }

    pub const fn recognizes(opcode: u32) -> bool {
        matches!(
            opcode,
            562 | 563
                | 564
                | 568
                | 569
                | 570
                | 571
                | 572
                | 575
                | 586
                | 587
                | 588
                | 589
                | 590
                | 591
                | 592
                | 722
                | 724
                | 753
                | 773
                | 774
        )
    }

    fn state_mut(&mut self, player_id: i64) -> &mut PlayerGachaponState {
        self.players.entry(player_id).or_default()
    }

    fn basket_entries(egg_seq: u32, _english: bool) -> Vec<BasketEggEntry292> {
        const BASKET_HAMMERS: &[u32] = &[
            SPECIAL_HAMMER_SYS_ID,
            PLUS_HAMMER_SYS_ID,
            COUPON_HAMMER_SYS_ID,
            BLUE_HAMMER_SYS_ID,
            BLUE_PLUS_HAMMER_SYS_ID,
            HEART_HAMMER_SYS_ID,
            HEART_PLUS_HAMMER_SYS_ID,
            PREMIUM_HAMMER_SYS_ID,
            XMAS_HAMMER_SYS_ID,
        ];
        // Wrap `egg_seq % 100` so `egg_id` stays strictly in `1001..=1900` and never
        // collides with `MMarble` (`egg_id >= 2000`).
        let base_id =
            1000u32.saturating_add((egg_seq % 100).saturating_mul(BASKET_HAMMERS.len() as u32));
        // Verified via `CBasketDlg::0x12999b9 -> 0x129f8b0` (`"%s%.2d"`):
        // this `str32` field is the `ObjectTable/ObjectTable` egg template prefix
        // (`"Egg/Basic"` -> `Egg/Basic00`..`Egg/Basic05`), NOT a UI display title.
        let egg_template_prefix = b"Egg/Basic".to_vec();
        BASKET_HAMMERS
            .iter()
            .enumerate()
            .map(|(i, &hammer_id)| BasketEggEntry292 {
                egg_id: base_id + (i as u32) + 1,
                hammer_sys_item_id: hammer_id,
                egg_group_or_cost: (i as u32) + 1,
                label: egg_template_prefix.clone(),
                egg_color: (((egg_seq + i as u32) % 5) + 1) as u8,
            })
            .collect()
    }

    fn mmarble_entries(mmarble_seq: u32, _english: bool) -> Vec<BasketEggEntry292> {
        let base_id = 2000u32.saturating_add(mmarble_seq.saturating_mul(3));
        // Verified via `ObjectTable/ObjectTable`: `"Egg/Marble"` -> `Egg/Marble00..09`
        // (`Shop/S_DlgMMarbleAppearV/BlinkV/BreakV/DisplayV`), rendering the 10 glowing
        // Magic Marbles right on the stone pedestals.
        let template_prefix = b"Egg/Marble".to_vec();
        vec![
            BasketEggEntry292 {
                egg_id: base_id + 1,
                hammer_sys_item_id: MMARBLE_HAMMER_SYS_ID,
                egg_group_or_cost: 1,
                label: template_prefix.clone(),
                egg_color: ((mmarble_seq % 9) + 1) as u8,
            },
            BasketEggEntry292 {
                egg_id: base_id + 2,
                hammer_sys_item_id: MMARBLE_PLUS_HAMMER_SYS_ID,
                egg_group_or_cost: 2,
                label: template_prefix.clone(),
                egg_color: (((mmarble_seq + 1) % 9) + 1) as u8,
            },
            BasketEggEntry292 {
                egg_id: base_id + 3,
                hammer_sys_item_id: SPECIAL_HAMMER_SYS_ID,
                egg_group_or_cost: 3,
                label: template_prefix,
                egg_color: (((mmarble_seq + 2) % 9) + 1) as u8,
            },
        ]
    }

    fn basket_display_counts(entries: &[BasketEggEntry292]) -> Vec<(u32, u32)> {
        entries.iter().map(|entry| (entry.egg_id, 99)).collect()
    }

    fn loot_table_for(tag: &str, consume_sys_id: u32) -> &'static [GachaponLootEntry] {
        if tag == "bigluckbox" {
            return match consume_sys_id {
                BIGLUCKBOX_GENERAL_SYS_ID => BIGLUCKBOX_GENERAL_LOOT,
                BIGLUCKBOX_CHAR_SYS_ID => BIGLUCKBOX_CHAR_LOOT,
                BIGLUCKBOX_PET_SYS_ID => BIGLUCKBOX_PET_LOOT,
                BIGLUCKBOX_BOMB_SYS_ID => BIGLUCKBOX_BOMB_LOOT,
                BIGLUCKBOX_EVENT_SYS_ID => BIGLUCKBOX_EVENT_LOOT,
                _ => BIGLUCKBOX_GENERAL_LOOT,
            };
        }
        if tag == "marblecoin" {
            return MARBLE_COIN_LOOT_TABLE;
        }
        if tag == "bingbing" {
            return if consume_sys_id == BINGBING_GOLDEN_SYS_ID {
                BINGBING_GOLDEN_LOOT_TABLE
            } else {
                BASKET_PLUS_LOOT_TABLE
            };
        }
        if matches!(
            consume_sys_id,
            MMARBLE_HAMMER_SYS_ID | MMARBLE_PLUS_HAMMER_SYS_ID
        ) {
            return MMARBLE_LOOT_TABLE;
        }
        match consume_sys_id {
            PLUS_HAMMER_SYS_ID => BASKET_PLUS_LOOT_TABLE,
            COUPON_HAMMER_SYS_ID => BASKET_COUPON_LOOT_TABLE,
            BLUE_HAMMER_SYS_ID => BASKET_BLUE_LOOT_TABLE,
            BLUE_PLUS_HAMMER_SYS_ID => BASKET_BLUE_PLUS_LOOT_TABLE,
            HEART_HAMMER_SYS_ID => BASKET_HEART_LOOT_TABLE,
            HEART_PLUS_HAMMER_SYS_ID => BASKET_HEART_PLUS_LOOT_TABLE,
            PREMIUM_HAMMER_SYS_ID => BASKET_PREMIUM_LOOT_TABLE,
            XMAS_HAMMER_SYS_ID => BASKET_XMAS_LOOT_TABLE,
            _ => BASKET_LOOT_TABLE,
        }
    }

    fn pick_runtime_prize(
        tag: &str,
        consume_sys_id: u32,
        roll: u64,
        owned_sys_ids: &std::collections::HashSet<u32>,
    ) -> GachaponLootEntry {
        if tag == "basket" && !crate::f6_hidden_rewards::EGG_HIDDEN_FXSTOCK_POOL.is_empty() {
            let pool = crate::f6_hidden_rewards::EGG_HIDDEN_FXSTOCK_POOL;
            let unowned: Vec<_> = pool
                .iter()
                .filter(|e| !owned_sys_ids.contains(&e.sys_item_id))
                .collect();
            if !unowned.is_empty() {
                let entry = unowned[(roll as usize) % unowned.len()];
                return GachaponLootEntry {
                    sys_item_id: entry.sys_item_id,
                    qty: 1,
                    weight: 1,
                    permanent: true,
                    is_rare: true,
                    duplicate_lucci: 5_000,
                    label_vi: entry.label_vi,
                    label_en: entry.label_en,
                };
            }
            // All hidden Egg items collected (100%): fall through to the consumable/battle
            // loot table (Needle, Shield, Spring, Bait, etc.).
        }
        if tag == "bingbing" && !crate::f6_hidden_rewards::BINGBING_CLIENT_ONLY_POOL.is_empty() {
            let pool = crate::f6_hidden_rewards::BINGBING_CLIENT_ONLY_POOL;
            let unowned: Vec<_> = pool
                .iter()
                .filter(|e| !owned_sys_ids.contains(&e.sys_item_id))
                .collect();
            if !unowned.is_empty() {
                let entry = unowned[(roll as usize) % unowned.len()];
                return GachaponLootEntry {
                    sys_item_id: entry.sys_item_id,
                    qty: 1,
                    weight: 1,
                    permanent: true,
                    is_rare: true,
                    duplicate_lucci: 8_000,
                    label_vi: entry.label_vi,
                    label_en: entry.label_en,
                };
            }
            // All client-only BingBing sprites collected (100%): fall through to
            // `BINGBING_GOLDEN_LOOT_TABLE` / `BASKET_PLUS_LOOT_TABLE` (Needle, Shield, Dart, etc.).
        }
        let loot_table = Self::loot_table_for(tag, consume_sys_id);
        let picked = Self::pick_loot(loot_table, roll);
        GachaponLootEntry {
            sys_item_id: picked.sys_item_id,
            qty: picked.qty,
            weight: picked.weight,
            permanent: picked.permanent,
            is_rare: picked.is_rare,
            duplicate_lucci: picked.duplicate_lucci,
            label_vi: picked.label_vi,
            label_en: picked.label_en,
        }
    }

    fn pick_loot(table: &'static [GachaponLootEntry], roll: u64) -> &'static GachaponLootEntry {
        let total: u64 = table.iter().map(|e| u64::from(e.weight)).sum();
        let mut cursor = roll % total.max(1);
        for entry in table {
            let w = u64::from(entry.weight);
            if cursor < w {
                return entry;
            }
            cursor -= w;
        }
        &table[0]
    }

    fn selection_choices_for(box_sys_item_id: u32) -> &'static [SelectionBoxChoiceSpec] {
        match box_sys_item_id {
            SELECTION_BOX_BOMB_SYS_ID => SELECTION_BOX_BOMB_CHOICES,
            _ => SELECTION_BOX_GENERAL_CHOICES,
        }
    }

    fn candidate_consume_skus(sys_item_id: u32) -> Vec<String> {
        let mut out = vec![
            format!("kr-sysitem-{sys_item_id}"),
            format!("kr-item-{sys_item_id}"),
        ];
        // Include EVERY verified `fxstock0..3.ini` bundle stock key for each consumable
        // `sys_item_id` (x1, x3, x5, x10, x50) because Shop purchases (`C->S 506`) store
        // `kr-item-<stock_key>`. Missing x10 keys (`1500591`, `1500593`) previously caused
        // `InsufficientQuantity` -> `S->C 290 err_code=1` (`GachaponItemUserHasTooManyItem`).
        let stock_aliases: &[u32] = match sys_item_id {
            SPECIAL_HAMMER_SYS_ID => &[SPECIAL_HAMMER_STOCK_ID, 1_500_591],
            PLUS_HAMMER_SYS_ID => &[PLUS_HAMMER_STOCK_ID, 1_500_593],
            COUPON_HAMMER_SYS_ID => &[COUPON_HAMMER_STOCK_ID, 1_600_579],
            BLUE_HAMMER_SYS_ID => &[1_601_121, 1_601_122, 1_601_123, 1_601_130, 3_700_058],
            BLUE_PLUS_HAMMER_SYS_ID => &[1_601_124, 1_601_125, 1_601_126],
            HEART_HAMMER_SYS_ID => &[
                1_500_443, 1_500_444, 1_500_445, 1_600_627, 1_600_628, 1_600_629,
            ],
            HEART_PLUS_HAMMER_SYS_ID => &[
                1_500_446, 1_500_447, 1_500_448, 1_600_630, 1_600_631, 1_600_632,
            ],
            PREMIUM_HAMMER_SYS_ID => &[1_600_555, 1_600_556, 1_600_557, 1_601_500],
            XMAS_HAMMER_SYS_ID => &[1_501_887, 1_501_888, 1_600_730, 1_600_731],
            BINGBING_GLORY_SYS_ID => &[BINGBING_COUPON_STOCK_ID],
            BINGBING_GAMMA_SYS_ID => &[BINGBING_GAMMA_STOCK_ID],
            BINGBING_GOLDEN_SYS_ID => &[BINGBING_GOLDEN_STOCK_ID],
            BIGLUCKBOX_GENERAL_SYS_ID => &[
                1_501_004, 1_501_005, 1_501_006, 1_501_127, 1_501_128, 1_501_129, 1_501_435,
                1_501_436, 1_501_437,
            ],
            BIGLUCKBOX_CHAR_SYS_ID => &[1_600_733, 1_700_059],
            BIGLUCKBOX_PET_SYS_ID => &[1_600_735, 1_700_019, 1_700_020],
            BIGLUCKBOX_BOMB_SYS_ID => &[1_600_734],
            BIGLUCKBOX_EVENT_SYS_ID => &[5_310_000],
            MMARBLE_HAMMER_SYS_ID => &[
                1_600_532, 1_600_533, 1_600_534, 3_700_088, 3_700_089, 3_700_090,
            ],
            MMARBLE_PLUS_HAMMER_SYS_ID => &[
                1_600_535, 1_600_536, 1_600_537, 3_700_091, 3_700_092, 3_700_093,
            ],
            MARBLE_KEY_STD_SYS_ID => &[
                1_500_751, 1_500_804, 1_500_806, 1_500_995, 1_501_074, 1_501_076, 1_501_078,
                1_502_098, 1_502_099, 1_502_100, 1_600_356, 1_600_358, 1_600_360, 1_601_826,
                1_601_858,
            ],
            MARBLE_KEY_PLUS_SYS_ID => &[
                1_500_779, 1_500_805, 1_500_807, 1_500_996, 1_501_075, 1_501_077, 1_501_079,
                1_501_795, 1_502_101, 1_502_102, 1_502_103, 1_600_357, 1_600_359, 1_600_361,
                1_601_827, 1_601_859,
            ],
            MARBLE_KEY_DRAGON_SYS_ID => &[1_501_163, 1_501_164, 1_501_165],
            TIMESTOP_SYS_ID => &[TIMESTOP_STOCK_ID],
            _ => &[],
        };
        for &stock_id in stock_aliases {
            out.push(format!("kr-item-{stock_id}"));
        }
        out
    }

    fn marble_coin_owned_entries(store: &Store, player_id: i64, now_utc: i64) -> Vec<(u32, u32)> {
        let inv = store.list_inventory(player_id, now_utc).unwrap_or_default();
        MARBLE_COIN_CATALOG_SYS_IDS
            .iter()
            .map(|&coin_id| {
                let cands = Self::candidate_consume_skus(coin_id);
                let qty: u32 = inv
                    .iter()
                    .filter(|i| i.active && cands.contains(&i.sku_id))
                    .map(|i| u32::try_from(i.quantity.max(0)).unwrap_or(0))
                    .fold(0u32, u32::saturating_add);
                (coin_id, qty)
            })
            .collect()
    }

    fn preferred_owned_marble_coin(store: &Store, player_id: i64, now_utc: i64) -> u32 {
        let entries = Self::marble_coin_owned_entries(store, player_id, now_utc);
        entries
            .iter()
            .copied()
            .find(|&(_, qty)| qty > 0)
            .map(|(id, _)| id)
            .unwrap_or(MARBLE_KEY_STD_SYS_ID)
    }

    fn preferred_owned_bigluckbox(store: &Store, player_id: i64, now_utc: i64) -> u32 {
        let Ok(inv) = store.list_inventory(player_id, now_utc) else {
            return BIGLUCKBOX_GENERAL_SYS_ID;
        };
        for &box_id in BIGLUCKBOX_CATALOG_SYS_IDS {
            let cands = Self::candidate_consume_skus(box_id);
            if inv
                .iter()
                .any(|item| item.active && item.quantity > 0 && cands.contains(&item.sku_id))
            {
                return box_id;
            }
        }
        BIGLUCKBOX_GENERAL_SYS_ID
    }

    pub fn dispatch(
        &mut self,
        store: &mut Store,
        player_id: i64,
        opcode: u32,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        match opcode {
            564 => Ok(Vec::new()),
            571 => {
                let req = BasketOpenRequest571::decode(body)?;
                Ok(vec![C4Delivery::packet(
                    player_id,
                    294,
                    encode_open_basket_294(req.mode.min(1), 0, 0)?,
                )])
            }
            569 => {
                let req = BasketListRequest569::decode(body)?;
                let english = self.english;
                let st = self.state_mut(player_id);
                st.last_basket_type = req.basket_type;
                let entries = if req.basket_type == 1 {
                    Self::mmarble_entries(st.mmarble_seq, english)
                } else {
                    Self::basket_entries(st.egg_seq, english)
                };
                let counts = Self::basket_display_counts(&entries);
                Ok(vec![
                    C4Delivery::packet(player_id, 292, encode_basket_list_292(&entries)?),
                    C4Delivery::packet(player_id, 293, encode_basket_display_293(&counts)?),
                ])
            }
            570 => {
                let _req = BasketListRequest569::decode(body)?;
                let english = self.english;
                let st = self.state_mut(player_id);
                let entries = if st.last_basket_type == 1 {
                    Self::mmarble_entries(st.mmarble_seq, english)
                } else {
                    Self::basket_entries(st.egg_seq, english)
                };
                let counts = Self::basket_display_counts(&entries);
                Ok(vec![C4Delivery::packet(
                    player_id,
                    293,
                    encode_basket_display_293(&counts)?,
                )])
            }
            572 => {
                let req = BasketThrowAwayRequest572::decode(body)?;
                let state = self.state_mut(player_id);
                let is_mmarble = req.egg_id >= 2000 || state.last_basket_type == 1;
                if is_mmarble {
                    state.mmarble_seq = state.mmarble_seq.saturating_add(1);
                } else {
                    state.egg_seq = state.egg_seq.saturating_add(1);
                }
                // Verified in `CA.exe`: `CBasketDlg::0x12965fa` (`S->C 290` ok handler) and
                // `0x1298e3b` (`TRỨNG MỚI` button, which locally calls `0x12987b0` keeping
                // the selected hammer `[0x4d4]`) BOTH emit `C->S 572` as a fire-and-forget
                // accounting notice. Replying immediately with `S->C 292`/`293` triggers
                // `0x1294e20`, which wipes the cracked egg reward reveal AND switches the
                // selected hammer back to the highest-quantity hammer in the bag.
                Ok(Vec::new())
            }
            568 => {
                let req = BasketWhackRequest568::decode(body)?;
                let hammer_sys_id = if req.hammer_sys_item_id != 0 {
                    req.hammer_sys_item_id
                } else {
                    SPECIAL_HAMMER_SYS_ID
                };
                let whack_count = req.whack_count.clamp(1, 5);
                self.execute_draws(
                    store,
                    player_id,
                    req.slot_mode,
                    hammer_sys_id,
                    whack_count,
                    "basket",
                    now_utc,
                )
            }
            562 => {
                let req = BingBingSpinRequest562::decode(body)?;
                let count = req.count.clamp(1, 5);
                let coupon_id = if req.coupon_sn != 0 {
                    req.coupon_sn
                } else {
                    BINGBING_GOLDEN_SYS_ID
                };
                if !is_bingbing_ticket_sys_id(coupon_id) {
                    return Ok(vec![C4Delivery::packet(
                        player_id,
                        290,
                        encode_gachapon_result_290_err(coupon_id, 0, 5, None)?,
                    )]);
                }
                self.execute_draws(
                    store,
                    player_id,
                    req.card_mode,
                    coupon_id,
                    count,
                    "bingbing",
                    now_utc,
                )
            }
            563 => {
                let req = BigLuckBoxOpenRequest563::decode(body)?;
                let box_id = if req.item_sn != 0 {
                    req.item_sn
                } else {
                    BIGLUCKBOX_GENERAL_SYS_ID
                };
                self.execute_draws(
                    store,
                    player_id,
                    req.box_type,
                    box_id,
                    1,
                    "bigluckbox",
                    now_utc,
                )
            }
            575 => {
                let req = BigLuckBoxOpenDlgRequest575::decode(body)?;
                let preferred = Self::preferred_owned_bigluckbox(store, player_id, now_utc);
                Ok(vec![C4Delivery::packet(
                    player_id,
                    295,
                    encode_open_bigluckbox_295(req.player_idx.min(1), preferred)?,
                )])
            }
            586 => {
                let req = MarbleCoinOpenRequest586::decode(body)?;
                let preferred = Self::preferred_owned_marble_coin(store, player_id, now_utc);
                Ok(vec![C4Delivery::packet(
                    player_id,
                    328,
                    encode_marble_coin_open_328(req.player_idx.min(1), preferred, 0)?,
                )])
            }
            587 => {
                let _req = MarbleCoinListRequest587::decode(body)?;
                let entries = Self::marble_coin_owned_entries(store, player_id, now_utc);
                Ok(vec![C4Delivery::packet(
                    player_id,
                    329,
                    encode_marble_coin_list_329(true, &entries)?,
                )])
            }
            588 => {
                let req = MarbleCoinCrackRequest588::decode(body)?;
                let coin_id = if req.coin_sys_item_id != 0 {
                    req.coin_sys_item_id
                } else {
                    MARBLE_KEY_STD_SYS_ID
                };
                let use_qty = u32::from(req.use_count.clamp(1, 3));
                let mut out = self.execute_draws_with_cost(
                    store,
                    player_id,
                    req.player_idx.min(1),
                    coin_id,
                    1,
                    use_qty,
                    "marblecoin",
                    now_utc,
                )?;
                let succeeded = out.first().is_some_and(|d| {
                    d.opcode == 290
                        && kr_wire::read_uint(&d.body[..1], kr_wire::Width::U8).ok() == Some(1)
                });
                if succeeded {
                    let entries = Self::marble_coin_owned_entries(store, player_id, now_utc);
                    out.push(C4Delivery::packet(
                        player_id,
                        331,
                        encode_marble_coin_state_331(
                            true,
                            req.player_idx.min(1),
                            coin_id,
                            req.is_bonus != 0,
                            false,
                            10,
                        )?,
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        329,
                        encode_marble_coin_list_329(false, &entries)?,
                    ));
                }
                Ok(out)
            }
            589 => {
                let req = MarbleCoinRetryRequest589::decode(body)?;
                let entries = Self::marble_coin_owned_entries(store, player_id, now_utc);
                Ok(vec![
                    C4Delivery::packet(
                        player_id,
                        331,
                        encode_marble_coin_state_331(
                            true,
                            req.player_idx.min(1),
                            req.coin_sys_item_id,
                            false,
                            false,
                            0,
                        )?,
                    ),
                    C4Delivery::packet(
                        player_id,
                        329,
                        encode_marble_coin_list_329(false, &entries)?,
                    ),
                ])
            }
            590 => {
                let req = MarbleCoinRegenRequest590::decode(body)?;
                let entries = Self::marble_coin_owned_entries(store, player_id, now_utc);
                let pref = Self::preferred_owned_marble_coin(store, player_id, now_utc);
                Ok(vec![
                    C4Delivery::packet(
                        player_id,
                        331,
                        encode_marble_coin_state_331(
                            true,
                            req.player_idx.min(1),
                            pref,
                            req.is_bonus != 0,
                            false,
                            0,
                        )?,
                    ),
                    C4Delivery::packet(
                        player_id,
                        329,
                        encode_marble_coin_list_329(false, &entries)?,
                    ),
                ])
            }
            591 => {
                let entries = Self::marble_coin_owned_entries(store, player_id, now_utc);
                Ok(vec![
                    C4Delivery::packet(player_id, 332, encode_marble_coin_blood_332(0)?),
                    C4Delivery::packet(
                        player_id,
                        329,
                        encode_marble_coin_list_329(false, &entries)?,
                    ),
                ])
            }
            592 => {
                let req = MarbleCoinBonusRequest592::decode(body)?;
                let preview: Vec<MarbleCoinPreviewSlot330> = (0..12u32)
                    .map(|idx| {
                        let e =
                            &MARBLE_COIN_LOOT_TABLE[idx as usize % MARBLE_COIN_LOOT_TABLE.len()];
                        MarbleCoinPreviewSlot330 {
                            slot_idx: idx,
                            group_id: 0,
                            reward_sys_item_id: e.sys_item_id,
                            qty: e.qty,
                            period_days: 0,
                            extra: 0,
                        }
                    })
                    .collect();
                Ok(vec![
                    C4Delivery::packet(player_id, 330, encode_marble_coin_preview_330(&preview)?),
                    C4Delivery::packet(
                        player_id,
                        331,
                        encode_marble_coin_state_331(
                            true,
                            req.player_idx.min(1),
                            req.coin_sys_item_id,
                            req.enter_bonus != 0,
                            false,
                            0,
                        )?,
                    ),
                ])
            }
            722 => {
                let req = TimeStopRequest722::decode(body)?;
                if req.timestop_sys_item_id != TIMESTOP_SYS_ID || req.target_sys_item_id == 0 {
                    return Ok(vec![C4Delivery::packet(
                        player_id,
                        317,
                        encode_timestop_result_317_err(
                            req.player_idx,
                            req.timestop_sys_item_id,
                            req.target_sys_item_id,
                        )?,
                    )]);
                }
                let seq = {
                    let st = self.state_mut(player_id);
                    st.spin_seq = st.spin_seq.saturating_add(1);
                    st.spin_seq
                };
                let timestop_skus = Self::candidate_consume_skus(req.timestop_sys_item_id);
                let target_skus = Self::candidate_consume_skus(req.target_sys_item_id);
                let idem_key = format!(
                    "f6-timestop-{player_id}-{}-{now_utc}-{seq}",
                    req.target_sys_item_id
                );
                match store.f6_timestop_make_permanent_atomic(
                    player_id,
                    &timestop_skus,
                    &target_skus,
                    &idem_key,
                    now_utc,
                ) {
                    Ok(_) => Ok(vec![C4Delivery::packet(
                        player_id,
                        317,
                        encode_timestop_result_317_ok(
                            req.player_idx,
                            req.timestop_sys_item_id,
                            req.target_sys_item_id,
                            2100,
                            1,
                            1,
                            2_400_000,
                        )?,
                    )]),
                    Err(_) => Ok(vec![C4Delivery::packet(
                        player_id,
                        317,
                        encode_timestop_result_317_err(
                            req.player_idx,
                            req.timestop_sys_item_id,
                            req.target_sys_item_id,
                        )?,
                    )]),
                }
            }
            724 => Ok(Vec::new()),
            753 => Ok(vec![C4Delivery::packet(
                player_id,
                682,
                encode_bigluckbox_list_682(BIGLUCKBOX_CATALOG_SYS_IDS)?,
            )]),
            774 => {
                let req = SelectionBoxOpenRequest774::decode(body)?;
                let cands = Self::candidate_consume_skus(req.box_sys_item_id);
                let owns_box = store
                    .list_inventory(player_id, now_utc)
                    .map(|inv| {
                        inv.iter()
                            .any(|i| i.active && i.quantity > 0 && cands.contains(&i.sku_id))
                    })
                    .unwrap_or(false);
                if !owns_box {
                    return Ok(vec![C4Delivery::packet(
                        player_id,
                        745,
                        encode_selection_box_result_745_err(1)?,
                    )]);
                }
                let english = self.english;
                let choices = Self::selection_choices_for(req.box_sys_item_id);
                let wire_opts: Vec<SelectionBoxOption744> = choices
                    .iter()
                    .map(|c| {
                        let desc = if english {
                            c.desc_en.as_bytes().to_vec()
                        } else {
                            kr_wire::kr00967::text949x::encode(c.desc_vi)
                                .unwrap_or_else(|_| c.desc_vi.as_bytes().to_vec())
                        };
                        SelectionBoxOption744 {
                            sys_item_id: c.sys_item_id,
                            qty: c.qty,
                            period_days: c.period_days,
                            desc,
                            expire_year: 2027,
                            expire_month: 12,
                            expire_day: 31,
                        }
                    })
                    .collect();
                Ok(vec![C4Delivery::packet(
                    player_id,
                    744,
                    encode_selection_box_open_744(
                        req.player_idx.min(1),
                        req.box_sys_item_id,
                        &wire_opts,
                    )?,
                )])
            }
            773 => {
                let req = SelectionBoxChooseRequest773::decode(body)?;
                let choices = Self::selection_choices_for(req.box_sys_item_id);
                let Some(choice) = choices.get(req.selected_idx as usize) else {
                    return Ok(vec![C4Delivery::packet(
                        player_id,
                        745,
                        encode_selection_box_result_745_err(1)?,
                    )]);
                };
                let grant_sku = format!("kr-sysitem-{}", choice.sys_item_id);
                if choice.permanent {
                    let already_has = store
                        .list_inventory(player_id, now_utc)
                        .map(|inv| {
                            inv.iter().any(|i| {
                                i.active
                                    && (i.sku_id == grant_sku
                                        || i.sku_id == format!("kr-item-{}", choice.sys_item_id))
                            })
                        })
                        .unwrap_or(false);
                    if already_has {
                        return Ok(vec![C4Delivery::packet(
                            player_id,
                            745,
                            encode_selection_box_result_745_err(5)?,
                        )]);
                    }
                }
                let seq = {
                    let st = self.state_mut(player_id);
                    st.spin_seq = st.spin_seq.saturating_add(1);
                    st.spin_seq
                };
                let consumes = vec![F6ConsumeSpec {
                    candidate_skus: Self::candidate_consume_skus(req.box_sys_item_id),
                    quantity: 1,
                }];
                let grants = vec![F6GrantSpec {
                    sku_id: grant_sku,
                    grant: if choice.permanent {
                        ItemGrant::Permanent
                    } else {
                        ItemGrant::Stackable { max_stack: 9999 }
                    },
                    quantity: choice.qty,
                }];
                let idem_key = format!(
                    "f6-selbox-{player_id}-{}-{}-{now_utc}-{seq}",
                    req.box_sys_item_id, req.selected_idx
                );
                match store.f6_exchange_items_atomic(
                    player_id, &consumes, 0, &grants, 0, &idem_key, now_utc,
                ) {
                    Ok(_) => Ok(vec![C4Delivery::packet(
                        player_id,
                        745,
                        encode_selection_box_result_745_ok(choice.sys_item_id)?,
                    )]),
                    Err(AccountError::InsufficientQuantity) => Ok(vec![C4Delivery::packet(
                        player_id,
                        745,
                        encode_selection_box_result_745_err(1)?,
                    )]),
                    Err(_) => Ok(vec![C4Delivery::packet(
                        player_id,
                        745,
                        encode_selection_box_result_745_err(4)?,
                    )]),
                }
            }
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported F6 gachapon opcode",
            )),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_draws(
        &mut self,
        store: &mut Store,
        player_id: i64,
        slot_mode: u8,
        consume_sys_id: u32,
        count: u32,
        tag: &str,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        self.execute_draws_with_cost(
            store,
            player_id,
            slot_mode,
            consume_sys_id,
            count,
            1,
            tag,
            now_utc,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn execute_draws_with_cost(
        &mut self,
        store: &mut Store,
        player_id: i64,
        slot_mode: u8,
        consume_sys_id: u32,
        count: u32,
        cost_per_draw: u32,
        tag: &str,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let english = self.english;
        let consume_skus = Self::candidate_consume_skus(consume_sys_id);
        let mut owned_sys_ids: std::collections::HashSet<u32> =
            if matches!(tag, "basket" | "bingbing") {
                store
                    .list_inventory(player_id, now_utc)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|item| item.active && item.quantity > 0)
                    .filter_map(|item| {
                        item.sku_id
                            .strip_prefix("kr-sysitem-")
                            .or_else(|| item.sku_id.strip_prefix("kr-item-"))
                            .and_then(|s| s.parse::<u32>().ok())
                    })
                    .collect()
            } else {
                std::collections::HashSet::new()
            };
        let mut rewards = Vec::with_capacity(count as usize);
        let mut lucci_sync: Option<i64> = None;

        for draw_idx in 0..count {
            let (seq, roll) = {
                let st = self.state_mut(player_id);
                st.spin_seq = st.spin_seq.saturating_add(1);
                let salt = (player_id as u64).wrapping_mul(0x517C_C1B7_2722_0A95)
                    ^ (now_utc as u64)
                    ^ st.spin_seq;
                (st.spin_seq, st.next_rand(salt))
            };
            let prize = Self::pick_runtime_prize(tag, consume_sys_id, roll, &owned_sys_ids);
            let reward_sku = format!("kr-sysitem-{}", prize.sys_item_id);
            let reward_grant = if prize.permanent {
                ItemGrant::Permanent
            } else {
                ItemGrant::Stackable { max_stack: 9999 }
            };
            let idem_key = format!("f6-{tag}-{player_id}-{now_utc}-{seq}-{draw_idx}");
            match store.f6_gachapon_spin_atomic(
                player_id,
                &consume_skus,
                cost_per_draw.max(1),
                &reward_sku,
                reward_grant,
                prize.qty,
                prize.duplicate_lucci,
                &idem_key,
                now_utc,
            ) {
                Ok(receipt) => {
                    if matches!(tag, "basket" | "bingbing") {
                        owned_sys_ids.insert(prize.sys_item_id);
                    }
                    if receipt.fallback_lucci_credited > 0 {
                        lucci_sync = Some(receipt.profile.lucci);
                    }
                    let label: Vec<u8> = if english {
                        prize.label_en.to_vec()
                    } else {
                        kr_wire::kr00967::text949x::encode(prize.label_vi)
                            .unwrap_or_else(|_| prize.label_vi.as_bytes().to_vec())
                    };
                    let bag_inserts = if receipt.fallback_lucci_credited > 0 {
                        Vec::new()
                    } else {
                        vec![(prize.sys_item_id, 0, prize.qty)]
                    };
                    rewards.push(GachaponRewardItem290 {
                        // Verified at `0x12aa755`: `CA.exe` looks up this first `u32` via
                        // `FindItemInfoBySysItemId` (`0x11e0e40`) before inserting `bag_inserts`
                        // (`0x11aece0`) and pushing onto `CBasketDlg`'s reward vector (`0x12aa92c`).
                        item_sn: prize.sys_item_id,
                        sys_item_id: prize.sys_item_id,
                        // Verified in `CBasketDlg::0x1296a0f` (`0x1199e00` -> `+0x68` -> badge slot):
                        // pass `qty` here for stackables so pedestals show real count instead of `0`,
                        // while `bag_inserts` below keeps `term = 0` (stackable, non-timed).
                        term_or_expire: if prize.permanent { 0 } else { prize.qty },
                        qty: prize.qty,
                        extra_flag: 0,
                        prize_label: label,
                        // Verified at `CA.exe 0x12aa5e7 -> 0x12aa856`: nonzero triggers the
                        // `GetOfflinePrize` popup ("Quà nhận được khi bạn vắng mặt: %s").
                        is_rare_announce: 0,
                        bag_inserts,
                    });
                }
                Err(AccountError::InsufficientQuantity) => {
                    if rewards.is_empty() {
                        // Do NOT emit err_code 1/2: `CBasketDlg` maps both to
                        // `GachaponItemUserHasTooManyItem` (`0x1296319`/`0x1296331`).
                        // Code 5 falls through to `BasketDlgDefault` with `(5, sys_id)`.
                        return Ok(vec![C4Delivery::packet(
                            player_id,
                            290,
                            encode_gachapon_result_290_err(consume_sys_id, 0, 5, None)?,
                        )]);
                    }
                    break;
                }
                Err(_) => {
                    if rewards.is_empty() {
                        return Ok(vec![C4Delivery::packet(
                            player_id,
                            290,
                            encode_gachapon_result_290_err(consume_sys_id, 0, 6, None)?,
                        )]);
                    }
                    break;
                }
            }
        }

        let consumed_qty = u32::try_from(rewards.len())
            .unwrap_or(1)
            .saturating_mul(cost_per_draw.max(1));
        // Windows OLE Automation DATE (`VariantTimeToSystemTime` at `0x11aed71`):
        // days since 1899-12-30 UTC (Unix epoch 1970-01-01 = 25569.0).
        // `0.0` (year 1899) causes `ATL::CTime` inside `0x11aece0` to throw `CAtlException`.
        let ole_date_bits =
            (25_569.0_f64 + (now_utc.max(1_700_000_000) as f64) / 86_400.0_f64).to_bits();
        let ok_body = encode_gachapon_result_290_ok(&GachaponSuccess290 {
            slot_or_kind: slot_mode,
            consumed_item_sn: consume_sys_id,
            consumed_qty,
            bonus_coupon_add: 0,
            timestamp_bits: ole_date_bits,
            result_flag: 0,
            param_a: 0,
            is_offline_prize: 0,
            // Always 0 so `CGachaponSingleton` invokes `IGachaponHandler::vtable[2]`
            // (`CBingBingDlg::0x12a60b0` & `CBasketDlg::0x12965a0`) for both 1x and 5x spins.
            is_multi_mode: 0,
            is_alt_mode: 0,
            param_b: 0,
            rewards,
            extra_display: Vec::new(),
        })?;
        let mut out = vec![C4Delivery::packet(player_id, 290, ok_body)];
        if let Some(bal) = lucci_sync {
            out.push(C4Delivery::packet(
                player_id,
                135,
                lucci135(0, wire_lucci_u32(bal)?)?,
            ));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::accounts::{Admin, Store};
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    const TEST_ADMIN: Admin<'static> = Admin {
        actor: "f6-gachapon-test",
        reason: "unit-test",
    };

    static NEXT_TEST_DB: AtomicU64 = AtomicU64::new(1);

    fn temp_db_path(tag: &str) -> PathBuf {
        let id = NEXT_TEST_DB.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("f6-gacha-{tag}-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).expect("mkdir");
        dir.join("accounts.sqlite")
    }

    fn fresh_store_and_player(tag: &str) -> (PathBuf, Store, i64) {
        let db = temp_db_path(tag);
        let mut store = Store::open(&db).expect("open store");
        let account = store
            .create_account(
                &TEST_ADMIN,
                "basket_tester",
                "BasketTester",
                b"StrongPass123!",
                Some(1_700_000_000),
            )
            .expect("create account");
        (db, store, account.player_id)
    }

    #[test]
    fn basket_open_and_throw_away_return_valid_292_and_293_packets() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let (db, mut store, pid) = fresh_store_and_player("open");
        let mut engine = F6GachaponEngine::default();
        let req569 = BasketListRequest569 { basket_type: 0 }.encode().unwrap();
        let out = engine
            .dispatch(&mut store, pid, 569, &req569, 1_700_000_010)
            .unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].opcode, 292);
        assert_eq!(out[1].opcode, 293);

        let req572 = BasketThrowAwayRequest572 {
            egg_id: 1001,
            slot_mode: 0,
        }
        .encode()
        .unwrap();
        let out2 = engine
            .dispatch(&mut store, pid, 572, &req572, 1_700_000_015)
            .unwrap();
        assert!(
            out2.is_empty(),
            "C->S 572 must not push 292/293 (would wipe reward reveal and reset selected hammer)"
        );
        // Reopening (C->S 569) serves freshly rotated egg IDs.
        let out3 = engine
            .dispatch(&mut store, pid, 569, &req569, 1_700_000_016)
            .unwrap();
        assert_eq!(out3.len(), 2);
        assert_eq!(out3[0].opcode, 292);
        assert_ne!(out[0].body, out3[0].body, "throw-away rotates egg ids");
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn basket_whack_rejects_without_hammer_and_succeeds_atomically_with_reopen_persistence() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let db = temp_db_path("persist");
        let pid = {
            let mut store = Store::open(&db).expect("open");
            let account = store
                .create_account(
                    &TEST_ADMIN,
                    "egg_player",
                    "EggPlayer",
                    b"StrongPass123!",
                    Some(1_700_000_000),
                )
                .expect("create account");
            let pid = account.player_id;
            let mut engine = F6GachaponEngine::default();

            let whack_body = BasketWhackRequest568 {
                slot_mode: 0,
                field_a: 1,
                hammer_sys_item_id: SPECIAL_HAMMER_SYS_ID,
                egg_id: 1001,
                whack_count: 1,
                selected_idx: 0,
                flag1: 1,
                flag2: 0,
            }
            .encode()
            .unwrap();

            // 1. No hammer -> S->C 290 error (`ok == 0`), zero items granted.
            let err_out = engine
                .dispatch(&mut store, pid, 568, &whack_body, 1_700_000_020)
                .unwrap();
            assert_eq!(err_out.len(), 1);
            assert_eq!(err_out[0].opcode, 290);
            assert_eq!(
                kr_wire::read_uint(&err_out[0].body[..1], kr_wire::Width::U8).unwrap(),
                0
            );
            assert!(store.list_inventory(pid, 1_700_000_020).unwrap().is_empty());

            // 2. Grant 3 hammers -> whack once -> 2 hammers remain + reward persisted!
            let hammer_sku = format!("kr-sysitem-{SPECIAL_HAMMER_SYS_ID}");
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    &hammer_sku,
                    ItemGrant::Stackable { max_stack: 9999 },
                    3,
                    "seed-hammers",
                    Some(1_700_000_021),
                )
                .unwrap();
            let ok_out = engine
                .dispatch(&mut store, pid, 568, &whack_body, 1_700_000_025)
                .unwrap();
            assert_eq!(ok_out[0].opcode, 290);
            assert_eq!(
                kr_wire::read_uint(&ok_out[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );
            pid
        };

        // 3. Reopen SQLite from scratch (simulates server restart / relogin).
        let reopened = Store::open(&db).expect("reopen");
        let inv = reopened.list_inventory(pid, 1_700_000_050).unwrap();
        let hammer_sku = format!("kr-sysitem-{SPECIAL_HAMMER_SYS_ID}");
        let hammer_row = inv
            .iter()
            .find(|i| i.sku_id == hammer_sku)
            .expect("hammers");
        assert_eq!(hammer_row.quantity, 2);
        let reward_rows: Vec<_> = inv.iter().filter(|i| i.sku_id != hammer_sku).collect();
        assert_eq!(reward_rows.len(), 1, "exactly one reward granted in SQLite");
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn plus_hammer_uses_dedicated_loot_table_and_consumes_atomically() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        assert_eq!(
            BASKET_PLUS_LOOT_TABLE.iter().map(|e| e.weight).sum::<u32>(),
            100
        );
        let sig = |table: &[GachaponLootEntry]| -> Vec<(u32, u32, u32)> {
            table
                .iter()
                .map(|e| (e.sys_item_id, e.qty, e.weight))
                .collect()
        };
        assert_eq!(
            sig(F6GachaponEngine::loot_table_for(
                "basket",
                PLUS_HAMMER_SYS_ID
            )),
            sig(BASKET_PLUS_LOOT_TABLE)
        );
        assert_eq!(
            sig(F6GachaponEngine::loot_table_for(
                "basket",
                SPECIAL_HAMMER_SYS_ID
            )),
            sig(BASKET_LOOT_TABLE)
        );
        assert!(
            BASKET_PLUS_LOOT_TABLE
                .iter()
                .any(|e| e.sys_item_id == TIMESTOP_SYS_ID)
        );
        assert!(
            BASKET_PLUS_LOOT_TABLE
                .iter()
                .any(|e| e.sys_item_id == 150_512)
        );

        // Test Shop x10 bundle SKUs (`1500591` for 150443, `1500593` for 150444) AND
        // Magic Marble Shop bundle SKU (`1600532` for 151108).
        let (db, mut store, pid) = fresh_store_and_player("plus-hammer");
        let plus_sku = "kr-item-1500593".to_string();
        let std_sku = "kr-item-1500591".to_string();
        let marble_sku = "kr-item-1600532".to_string();
        for (sku, qty) in [(&plus_sku, 2u32), (&std_sku, 1), (&marble_sku, 1)] {
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    sku,
                    ItemGrant::Stackable { max_stack: 9999 },
                    qty,
                    &format!("seed-bundle-{sku}"),
                    Some(1_700_000_010),
                )
                .unwrap();
        }
        let mut engine = F6GachaponEngine::default();
        let whack_body = BasketWhackRequest568 {
            slot_mode: 0,
            field_a: 1,
            hammer_sys_item_id: PLUS_HAMMER_SYS_ID,
            egg_id: 1002,
            whack_count: 1,
            selected_idx: 0,
            flag1: 1,
            flag2: 0,
        }
        .encode()
        .unwrap();
        let out = engine
            .dispatch(&mut store, pid, 568, &whack_body, 1_700_000_020)
            .unwrap();
        assert_eq!(out[0].opcode, 290);
        assert_eq!(
            kr_wire::read_uint(&out[0].body[..1], kr_wire::Width::U8).unwrap(),
            1
        );
        let whack_std = BasketWhackRequest568 {
            slot_mode: 0,
            field_a: 1,
            hammer_sys_item_id: SPECIAL_HAMMER_SYS_ID,
            egg_id: 1001,
            whack_count: 1,
            selected_idx: 0,
            flag1: 1,
            flag2: 0,
        }
        .encode()
        .unwrap();
        let out_std = engine
            .dispatch(&mut store, pid, 568, &whack_std, 1_700_000_021)
            .unwrap();
        assert_eq!(
            kr_wire::read_uint(&out_std[0].body[..1], kr_wire::Width::U8).unwrap(),
            1
        );
        let whack_marble = BasketWhackRequest568 {
            slot_mode: 1,
            field_a: 1,
            hammer_sys_item_id: MMARBLE_HAMMER_SYS_ID,
            egg_id: 2001,
            whack_count: 1,
            selected_idx: 0,
            flag1: 1,
            flag2: 0,
        }
        .encode()
        .unwrap();
        let out_marble = engine
            .dispatch(&mut store, pid, 568, &whack_marble, 1_700_000_022)
            .unwrap();
        assert_eq!(
            kr_wire::read_uint(&out_marble[0].body[..1], kr_wire::Width::U8).unwrap(),
            1
        );
        let inv = store.list_inventory(pid, 1_700_000_025).unwrap();
        let plus_row = inv.iter().find(|i| i.sku_id == plus_sku).unwrap();
        assert_eq!(plus_row.quantity, 1);
        assert!(inv.iter().all(|i| i.sku_id != std_sku));
        assert!(inv.iter().all(|i| i.sku_id != marble_sku));
        let reward_rows: Vec<_> = inv.iter().filter(|i| i.sku_id != plus_sku).collect();
        assert!(!reward_rows.is_empty());
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn atomic_spin_idempotency_and_duplicate_permanent_fallback_credit_lucci() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let (db, store, pid) = fresh_store_and_player("idem");
        let hammer_sku = format!("kr-sysitem-{SPECIAL_HAMMER_SYS_ID}");
        store
            .admin_grant_item(
                &TEST_ADMIN,
                pid,
                &hammer_sku,
                ItemGrant::Stackable { max_stack: 9999 },
                5,
                "seed-5",
                Some(1_700_000_010),
            )
            .unwrap();
        let cands = vec![hammer_sku.clone()];

        // First spin wins permanent rod (`151348`).
        let r1 = store
            .f6_gachapon_spin_atomic(
                pid,
                &cands,
                1,
                "kr-sysitem-151348",
                ItemGrant::Permanent,
                1,
                3_000,
                "spin-key-1",
                1_700_000_020,
            )
            .unwrap();
        assert!(!r1.replayed);
        assert_eq!(r1.consumed_remaining_qty, 4);
        assert_eq!(r1.fallback_lucci_credited, 0);

        // Replay exact same key -> idempotent, does NOT deduct another hammer!
        let replay = store
            .f6_gachapon_spin_atomic(
                pid,
                &cands,
                1,
                "kr-sysitem-151348",
                ItemGrant::Permanent,
                1,
                3_000,
                "spin-key-1",
                1_700_000_021,
            )
            .unwrap();
        assert!(replay.replayed);
        assert_eq!(replay.consumed_remaining_qty, 4);

        // Second distinct spin hits same permanent rod -> credits +3000 Lucci fallback!
        let r2 = store
            .f6_gachapon_spin_atomic(
                pid,
                &cands,
                1,
                "kr-sysitem-151348",
                ItemGrant::Permanent,
                1,
                3_000,
                "spin-key-2",
                1_700_000_022,
            )
            .unwrap();
        assert!(!r2.replayed);
        assert_eq!(r2.consumed_remaining_qty, 3);
        assert_eq!(r2.fallback_lucci_credited, 3_000);
        assert_eq!(r2.profile.lucci, r1.profile.lucci + 3_000);
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn bingbing_spin_1x_and_5x_deduct_glory_coupons_and_persist_after_reopen() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let db = temp_db_path("bingbing");
        let pid = {
            let mut store = Store::open(&db).expect("open");
            let account = store
                .create_account(
                    &TEST_ADMIN,
                    "bingbing_player",
                    "BingBingTester",
                    b"StrongPass123!",
                    Some(1_700_000_000),
                )
                .expect("create account");
            let pid = account.player_id;
            let mut engine = F6GachaponEngine::default();

            let spin1 = BingBingSpinRequest562 {
                card_mode: 0,
                coupon_sn: BINGBING_GLORY_SYS_ID,
                count: 1,
            }
            .encode()
            .unwrap();
            // 1. 0 coupons -> error `ok == 0`
            let err_out = engine
                .dispatch(&mut store, pid, 562, &spin1, 1_700_000_010)
                .unwrap();
            assert_eq!(err_out[0].opcode, 290);
            assert_eq!(
                kr_wire::read_uint(&err_out[0].body[..1], kr_wire::Width::U8).unwrap(),
                0
            );

            // 2. Grant 7 BingBing Glory coupons (150457) -> spin 1x + spin 5x -> 1 remaining
            let coupon_sku = format!("kr-sysitem-{BINGBING_GLORY_SYS_ID}");
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    &coupon_sku,
                    ItemGrant::Stackable { max_stack: 9999 },
                    7,
                    "seed-bingbing-7",
                    Some(1_700_000_011),
                )
                .unwrap();
            let ok1 = engine
                .dispatch(&mut store, pid, 562, &spin1, 1_700_000_012)
                .unwrap();
            assert_eq!(
                kr_wire::read_uint(&ok1[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );

            let spin5 = BingBingSpinRequest562 {
                card_mode: 0,
                coupon_sn: BINGBING_GLORY_SYS_ID,
                count: 5,
            }
            .encode()
            .unwrap();
            let ok5 = engine
                .dispatch(&mut store, pid, 562, &spin5, 1_700_000_015)
                .unwrap();
            assert_eq!(
                kr_wire::read_uint(&ok5[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );
            pid
        };

        let reopened = Store::open(&db).expect("reopen");
        let inv = reopened.list_inventory(pid, 1_700_000_050).unwrap();
        let coupon_sku = format!("kr-sysitem-{BINGBING_GLORY_SYS_ID}");
        let coupon_row = inv
            .iter()
            .find(|i| i.sku_id == coupon_sku)
            .expect("coupons");
        assert_eq!(coupon_row.quantity, 1, "7 - 1 - 5 = 1 coupon left");
        assert!(
            inv.iter().any(|i| i.sku_id != coupon_sku),
            "at least one reward persisted across reopen"
        );
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn f6_06_bigluckbox_open_list_roll_and_selection_box_exact_choice_persist_in_sqlite() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let db = temp_db_path("f6-06-boxes");
        let pid = {
            let mut store = Store::open(&db).expect("open");
            let account = store
                .create_account(
                    &TEST_ADMIN,
                    "box_tester",
                    "BoxTester",
                    b"StrongPass123!",
                    Some(1_700_000_000),
                )
                .expect("create account");
            let pid = account.player_id;
            let mut engine = F6GachaponEngine::default();

            // Seed 3 BigLuckBoxes (150732) and 2 SelectionBoxes (700100).
            let blb_sku = format!("kr-sysitem-{BIGLUCKBOX_GENERAL_SYS_ID}");
            let sel_sku = format!("kr-sysitem-{SELECTION_BOX_GENERAL_SYS_ID}");
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    &blb_sku,
                    ItemGrant::Stackable { max_stack: 9999 },
                    3,
                    "seed-blb",
                    Some(1_700_000_010),
                )
                .unwrap();
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    &sel_sku,
                    ItemGrant::Stackable { max_stack: 9999 },
                    2,
                    "seed-sel",
                    Some(1_700_000_011),
                )
                .unwrap();

            // 1. Open BigLuckBox dialog (575 -> 295) & fetch box list (753 -> 682).
            let open575 = BigLuckBoxOpenDlgRequest575 { player_idx: 0 }
                .encode()
                .unwrap();
            let d295 = engine
                .dispatch(&mut store, pid, 575, &open575, 1_700_000_012)
                .unwrap();
            assert_eq!(d295.len(), 1);
            assert_eq!(d295[0].opcode, 295);

            let d682 = engine
                .dispatch(&mut store, pid, 753, &[], 1_700_000_013)
                .unwrap();
            assert_eq!(d682.len(), 1);
            assert_eq!(d682[0].opcode, 682);

            // 2. Roll BigLuckBox (563 -> 290): consumes 1 box (3 -> 2) & grants prize.
            let roll563 = BigLuckBoxOpenRequest563 {
                box_type: 0,
                item_sn: BIGLUCKBOX_GENERAL_SYS_ID,
            }
            .encode()
            .unwrap();
            let d290 = engine
                .dispatch(&mut store, pid, 563, &roll563, 1_700_000_014)
                .unwrap();
            assert_eq!(d290[0].opcode, 290);
            assert_eq!(
                kr_wire::read_uint(&d290[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );

            // 3. Open SelectionBox (774 -> 744) & choose idx 5 (Pro Fishing Rod 151705, permanent).
            let open774 = SelectionBoxOpenRequest774 {
                player_idx: 0,
                box_sys_item_id: SELECTION_BOX_GENERAL_SYS_ID,
            }
            .encode()
            .unwrap();
            let d744 = engine
                .dispatch(&mut store, pid, 774, &open774, 1_700_000_015)
                .unwrap();
            assert_eq!(d744.len(), 1);
            assert_eq!(d744[0].opcode, 744);

            let choose773 = SelectionBoxChooseRequest773 {
                player_idx: 0,
                box_sys_item_id: SELECTION_BOX_GENERAL_SYS_ID,
                selected_idx: 5,
            }
            .encode()
            .unwrap();
            let d745 = engine
                .dispatch(&mut store, pid, 773, &choose773, 1_700_000_016)
                .unwrap();
            assert_eq!(d745.len(), 1);
            assert_eq!(d745[0].opcode, 745);
            assert_eq!(
                kr_wire::read_uint(&d745[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );
            assert_eq!(
                kr_wire::read_uint(&d745[0].body[1..5], kr_wire::Width::U32).unwrap(),
                151_705
            );

            // 4. Choosing the same permanent rod again returns err_code=5 (AlreadyHasItem) and does NOT consume the 2nd box!
            let dup745 = engine
                .dispatch(&mut store, pid, 773, &choose773, 1_700_000_017)
                .unwrap();
            assert_eq!(dup745[0].opcode, 745);
            assert_eq!(
                kr_wire::read_uint(&dup745[0].body[..1], kr_wire::Width::U8).unwrap(),
                0
            );
            assert_eq!(
                kr_wire::read_uint(&dup745[0].body[1..2], kr_wire::Width::U8).unwrap(),
                5
            );
            pid
        };

        // 5. Reopen SQLite from scratch -> verify exact persistence!
        let reopened = Store::open(&db).expect("reopen");
        let inv = reopened.list_inventory(pid, 1_700_000_050).unwrap();
        let blb_sku = format!("kr-sysitem-{BIGLUCKBOX_GENERAL_SYS_ID}");
        let sel_sku = format!("kr-sysitem-{SELECTION_BOX_GENERAL_SYS_ID}");
        assert_eq!(
            inv.iter().find(|i| i.sku_id == blb_sku).unwrap().quantity,
            2
        );
        assert_eq!(
            inv.iter().find(|i| i.sku_id == sel_sku).unwrap().quantity,
            1
        );
        assert!(
            inv.iter().any(|i| i.sku_id == "kr-sysitem-151705"),
            "chosen permanent Pro Fishing Rod persisted in SQLite"
        );
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn f6_07_mmarble_and_marble_coin_deduct_atomically_and_persist_after_reopen() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let db = temp_db_path("f6-07-marble");
        let pid = {
            let mut store = Store::open(&db).expect("open");
            let account = store
                .create_account(
                    &TEST_ADMIN,
                    "marble_tester",
                    "MarbleTester",
                    b"StrongPass123!",
                    Some(1_700_000_000),
                )
                .expect("create account");
            let pid = account.player_id;
            let mut engine = F6GachaponEngine::default();

            let mm_sku = format!("kr-sysitem-{MMARBLE_HAMMER_SYS_ID}");
            let key_sku = format!("kr-sysitem-{MARBLE_KEY_STD_SYS_ID}");
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    &mm_sku,
                    ItemGrant::Stackable { max_stack: 9999 },
                    4,
                    "seed-mm",
                    Some(1_700_000_010),
                )
                .unwrap();
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    &key_sku,
                    ItemGrant::Stackable { max_stack: 9999 },
                    5,
                    "seed-key",
                    Some(1_700_000_011),
                )
                .unwrap();

            // 1. MMarble (`basket_type = 1`) returns egg_id >= 2000 & hammer 151108, and whacks atomically.
            let req569 = BasketListRequest569 { basket_type: 1 }.encode().unwrap();
            let mm_list = engine
                .dispatch(&mut store, pid, 569, &req569, 1_700_000_012)
                .unwrap();
            assert_eq!(mm_list.len(), 2);
            assert_eq!(mm_list[0].opcode, 292);
            let whack_mm = BasketWhackRequest568 {
                slot_mode: 0,
                field_a: 1,
                hammer_sys_item_id: MMARBLE_HAMMER_SYS_ID,
                egg_id: 2001,
                whack_count: 1,
                selected_idx: 0,
                flag1: 1,
                flag2: 0,
            }
            .encode()
            .unwrap();
            let mm_res = engine
                .dispatch(&mut store, pid, 568, &whack_mm, 1_700_000_013)
                .unwrap();
            assert_eq!(mm_res[0].opcode, 290);
            assert_eq!(
                kr_wire::read_uint(&mm_res[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );

            // 2. MarbleCoin open (`586 -> 328`), list (`587 -> 329`), crack (`588 -> 290 + 331`), regen (`590 -> 331 + 329`).
            let o586 = MarbleCoinOpenRequest586 { player_idx: 0 }.encode().unwrap();
            let r328 = engine
                .dispatch(&mut store, pid, 586, &o586, 1_700_000_014)
                .unwrap();
            assert_eq!(r328[0].opcode, 328);

            let l587 = MarbleCoinListRequest587 { player_idx: 0 }.encode().unwrap();
            let r329 = engine
                .dispatch(&mut store, pid, 587, &l587, 1_700_000_015)
                .unwrap();
            assert_eq!(r329[0].opcode, 329);

            let c588 = MarbleCoinCrackRequest588 {
                player_idx: 0,
                jar_slot_idx: 2,
                use_count: 2,
                is_bonus: 0,
                is_blood: 0,
                coin_sys_item_id: MARBLE_KEY_STD_SYS_ID,
            }
            .encode()
            .unwrap();
            let r_crack = engine
                .dispatch(&mut store, pid, 588, &c588, 1_700_000_016)
                .unwrap();
            assert_eq!(r_crack[0].opcode, 290);
            assert_eq!(
                kr_wire::read_uint(&r_crack[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );
            assert!(r_crack.iter().any(|d| d.opcode == 331));
            pid
        };

        let reopened = Store::open(&db).expect("reopen");
        let inv = reopened.list_inventory(pid, 1_700_000_050).unwrap();
        assert_eq!(
            inv.iter()
                .find(|i| i.sku_id == format!("kr-sysitem-{MMARBLE_HAMMER_SYS_ID}"))
                .unwrap()
                .quantity,
            3
        );
        assert_eq!(
            inv.iter()
                .find(|i| i.sku_id == format!("kr-sysitem-{MARBLE_KEY_STD_SYS_ID}"))
                .unwrap()
                .quantity,
            3
        );
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn f6_08_timestop_upgrades_timed_item_and_rejects_permanent_or_missing() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let db = temp_db_path("f6-08-timestop");
        let now = 1_700_000_010;
        let pid = {
            let mut store = Store::open(&db).expect("open store");
            let account = store
                .create_account(
                    &TEST_ADMIN,
                    "ts_tester",
                    "TimeStopTester",
                    b"StrongPass123!",
                    Some(now),
                )
                .expect("create account");
            let pid = account.player_id;
            // Seed 2x TimeStop (`77_173`) and a 7-day timed Water Bomb (`20_001`).
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    &format!("kr-sysitem-{TIMESTOP_SYS_ID}"),
                    ItemGrant::Stackable { max_stack: 99 },
                    2,
                    "seed-ts",
                    Some(now),
                )
                .unwrap();
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    "kr-sysitem-20001",
                    ItemGrant::Timed {
                        duration_seconds: 7 * 86_400,
                    },
                    1,
                    "seed-timed-bomb",
                    Some(now),
                )
                .unwrap();

            let mut engine = F6GachaponEngine::with_english(false);
            let req = TimeStopRequest722 {
                player_idx: 0,
                timestop_sys_item_id: TIMESTOP_SYS_ID,
                target_sys_item_id: 20_001,
            }
            .encode()
            .unwrap();
            let d317 = engine
                .dispatch(&mut store, pid, 722, &req, now + 5)
                .unwrap();
            assert_eq!(d317.len(), 1);
            assert_eq!(d317[0].opcode, 317);
            assert_eq!(
                kr_wire::read_uint(&d317[0].body[..1], kr_wire::Width::U8).unwrap(),
                1
            );

            // Second TimeStop on the already-permanent item MUST fail (`ok=0`) and NOT consume TimeStop!
            let d317_dup = engine
                .dispatch(&mut store, pid, 722, &req, now + 6)
                .unwrap();
            assert_eq!(d317_dup[0].opcode, 317);
            assert_eq!(
                kr_wire::read_uint(&d317_dup[0].body[..1], kr_wire::Width::U8).unwrap(),
                0
            );
            pid
        };

        let reopened = Store::open(&db).expect("reopen");
        let inv = reopened.list_inventory(pid, now + 100).unwrap();
        let ts_item = inv
            .iter()
            .find(|i| i.sku_id == format!("kr-sysitem-{TIMESTOP_SYS_ID}"))
            .unwrap();
        assert_eq!(ts_item.quantity, 1, "only 1 TimeStop consumed");
        let bomb = inv.iter().find(|i| i.sku_id == "kr-sysitem-20001").unwrap();
        assert_eq!(bomb.grant_kind, "permanent");
        assert_eq!(bomb.expires_at, None);
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn all_nine_basket_hammers_have_dedicated_tables_and_consume_shop_skus() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let (db, mut store, pid) = fresh_store_and_player("all-hammers");
        let now = 1_700_000_500;
        let cases: &[(u32, u32, &[GachaponLootEntry])] = &[
            (SPECIAL_HAMMER_SYS_ID, 1_500_590, BASKET_LOOT_TABLE),
            (PLUS_HAMMER_SYS_ID, 1_500_592, BASKET_PLUS_LOOT_TABLE),
            (COUPON_HAMMER_SYS_ID, 1_600_579, BASKET_COUPON_LOOT_TABLE),
            (BLUE_HAMMER_SYS_ID, 1_601_121, BASKET_BLUE_LOOT_TABLE),
            (
                BLUE_PLUS_HAMMER_SYS_ID,
                1_601_124,
                BASKET_BLUE_PLUS_LOOT_TABLE,
            ),
            (HEART_HAMMER_SYS_ID, 1_500_443, BASKET_HEART_LOOT_TABLE),
            (
                HEART_PLUS_HAMMER_SYS_ID,
                1_500_446,
                BASKET_HEART_PLUS_LOOT_TABLE,
            ),
            (PREMIUM_HAMMER_SYS_ID, 1_600_555, BASKET_PREMIUM_LOOT_TABLE),
            (XMAS_HAMMER_SYS_ID, 1_600_730, BASKET_XMAS_LOOT_TABLE),
        ];
        // `basket_entries` exposes all 9 hammers with egg_ids strictly < 2000.
        let entries = F6GachaponEngine::basket_entries(99, false);
        assert_eq!(entries.len(), 9);
        assert!(entries.iter().all(|e| e.egg_id >= 1001 && e.egg_id < 2000));

        let mut engine = F6GachaponEngine::with_english(false);
        let mut ts = now;
        for &(sys_id, stock_id, expected_table) in cases {
            ts += 10;
            assert_eq!(
                F6GachaponEngine::loot_table_for("basket", sys_id)
                    .first()
                    .map(|e| e.sys_item_id),
                expected_table.first().map(|e| e.sys_item_id)
            );
            assert!(expected_table.iter().all(|e| e.weight > 0));
            let sku = format!("kr-item-{stock_id}");
            store
                .admin_grant_item(
                    &TEST_ADMIN,
                    pid,
                    &sku,
                    ItemGrant::Stackable { max_stack: 99 },
                    2,
                    &format!("seed-{stock_id}"),
                    Some(ts),
                )
                .unwrap();
            let req = BasketWhackRequest568 {
                slot_mode: 0,
                field_a: 1,
                hammer_sys_item_id: sys_id,
                egg_id: 1001,
                whack_count: 1,
                selected_idx: 0,
                flag1: 0,
                flag2: 0,
            }
            .encode()
            .unwrap();
            let out = engine.dispatch(&mut store, pid, 568, &req, ts + 1).unwrap();
            assert_eq!(out[0].opcode, 290);
            assert_eq!(
                kr_wire::read_uint(&out[0].body[..1], kr_wire::Width::U8).unwrap(),
                1,
                "hammer {sys_id} ({sku}) must succeed"
            );
            let inv = store.list_inventory(pid, ts + 2).unwrap();
            let rem = inv.iter().find(|i| i.sku_id == sku).unwrap().quantity;
            assert_eq!(rem, 1, "hammer {sys_id} ({sku}) must consume exactly 1");
        }
        // BingBing (C->S 562) must REJECT egg hammers (e.g. 87004) and accept Golden ticket 153451.
        let bad_bb = BingBingSpinRequest562 {
            card_mode: 0,
            coupon_sn: BLUE_HAMMER_SYS_ID,
            count: 1,
        }
        .encode()
        .unwrap();
        let bad_out = engine
            .dispatch(&mut store, pid, 562, &bad_bb, ts + 20)
            .unwrap();
        assert_eq!(bad_out[0].opcode, 290);
        assert_eq!(
            kr_wire::read_uint(&bad_out[0].body[..1], kr_wire::Width::U8).unwrap(),
            0,
            "BingBing must reject egg hammer 87004"
        );
        // Verify Blue hammer qty untouched.
        let inv_check = store.list_inventory(pid, ts + 21).unwrap();
        assert_eq!(
            inv_check
                .iter()
                .find(|i| i.sku_id == "kr-item-1601121")
                .unwrap()
                .quantity,
            1
        );
        // Seed and spin Golden BingBing ticket (153451 / 8000141).
        store
            .admin_grant_item(
                &TEST_ADMIN,
                pid,
                "kr-item-8000141",
                ItemGrant::Stackable { max_stack: 99 },
                2,
                "seed-golden-bb",
                Some(ts + 25),
            )
            .unwrap();
        let ok_bb = BingBingSpinRequest562 {
            card_mode: 0,
            coupon_sn: BINGBING_GOLDEN_SYS_ID,
            count: 1,
        }
        .encode()
        .unwrap();
        let ok_out = engine
            .dispatch(&mut store, pid, 562, &ok_bb, ts + 26)
            .unwrap();
        assert_eq!(ok_out[0].opcode, 290);
        assert_eq!(
            kr_wire::read_uint(&ok_out[0].body[..1], kr_wire::Width::U8).unwrap(),
            1,
            "BingBing must accept Golden ticket 153451"
        );
        assert_eq!(
            F6GachaponEngine::loot_table_for("bingbing", BINGBING_GOLDEN_SYS_ID)
                .first()
                .map(|e| e.sys_item_id),
            Some(BATTLE_NEEDLE_SYS_ID)
        );
        let _ = std::fs::remove_dir_all(db.parent().unwrap());
    }

    #[test]
    fn egg_and_bingbing_pools_are_disjoint_and_include_bomb147_bomb219() {
        let egg = crate::f6_hidden_rewards::EGG_HIDDEN_FXSTOCK_POOL;
        let bb = crate::f6_hidden_rewards::BINGBING_CLIENT_ONLY_POOL;
        assert!(egg.len() > 1_000);
        assert!(bb.len() > 4_000);

        let egg_ids: std::collections::HashSet<u32> = egg.iter().map(|e| e.sys_item_id).collect();
        let bb_ids: std::collections::HashSet<u32> = bb.iter().map(|e| e.sys_item_id).collect();
        assert_eq!(egg_ids.len(), egg.len());
        assert_eq!(bb_ids.len(), bb.len());
        assert!(egg_ids.is_disjoint(&bb_ids));
        assert!(bb.iter().any(|e| e.item_type == 14 && e.field_80 == 147));
        assert!(bb.iter().any(|e| e.item_type == 14 && e.field_80 == 219));
        assert!(
            !bb.iter()
                .any(|e| e.item_type == 14 && matches!(e.field_80, 67 | 68))
        );

        let mut owned = std::collections::HashSet::new();
        let ep = F6GachaponEngine::pick_runtime_prize("basket", SPECIAL_HAMMER_SYS_ID, 42, &owned);
        assert!(ep.permanent && ep.is_rare && egg_ids.contains(&ep.sys_item_id));
        owned.insert(ep.sys_item_id);
        let ep_same_roll =
            F6GachaponEngine::pick_runtime_prize("basket", SPECIAL_HAMMER_SYS_ID, 42, &owned);
        assert_ne!(
            ep_same_roll.sys_item_id, ep.sys_item_id,
            "owned egg reward must never repeat while unowned items remain"
        );
        // When 100% of Egg pool is owned, fall back to the consumable loot table (Needle/Shield/Spring/...).
        let ep_full =
            F6GachaponEngine::pick_runtime_prize("basket", SPECIAL_HAMMER_SYS_ID, 0, &egg_ids);
        assert!(
            BASKET_LOOT_TABLE
                .iter()
                .any(|e| e.sys_item_id == ep_full.sys_item_id),
            "100% collected egg pool must fall back to consumable loot table"
        );
        assert_eq!(ep_full.sys_item_id, BATTLE_NEEDLE_SYS_ID);

        let bp =
            F6GachaponEngine::pick_runtime_prize("bingbing", BINGBING_GOLDEN_SYS_ID, 42, &owned);
        assert!(bp.permanent && bp.is_rare && bb_ids.contains(&bp.sys_item_id));
        owned.insert(bp.sys_item_id);
        let bp_same_roll =
            F6GachaponEngine::pick_runtime_prize("bingbing", BINGBING_GOLDEN_SYS_ID, 42, &owned);
        assert_ne!(
            bp_same_roll.sys_item_id, bp.sys_item_id,
            "owned bingbing reward must never repeat while unowned items remain"
        );
        // When 100% of BingBing pool is owned, fall back to BINGBING_GOLDEN_LOOT_TABLE (Needle/Shield/Dart/...).
        let bp_full =
            F6GachaponEngine::pick_runtime_prize("bingbing", BINGBING_GOLDEN_SYS_ID, 0, &bb_ids);
        assert!(
            BINGBING_GOLDEN_LOOT_TABLE
                .iter()
                .any(|e| e.sys_item_id == bp_full.sys_item_id),
            "100% collected bingbing pool must fall back to consumable loot table"
        );
        assert_eq!(bp_full.sys_item_id, BATTLE_NEEDLE_SYS_ID);
        // Verify all-but-one remaining item picks that exact last missing item 100% of the time.
        let last_bb = bb[bb.len() - 1].sys_item_id;
        let almost_all_bb: std::collections::HashSet<u32> =
            bb_ids.iter().copied().filter(|&id| id != last_bb).collect();
        for roll in 0..5 {
            assert_eq!(
                F6GachaponEngine::pick_runtime_prize(
                    "bingbing",
                    BINGBING_GOLDEN_SYS_ID,
                    roll,
                    &almost_all_bb,
                )
                .sys_item_id,
                last_bb
            );
        }

        // Verify live `server/shop-ssi1` loads cleanly with all Egg & BingBing items in `S->C 51`.
        let ssi_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../server/shop-ssi1");
        if ssi_dir.is_dir() {
            let ssi_dir = ssi_dir.canonicalize().unwrap();
            let catalog = crate::account_serving::LoadedShopSsi1Catalog::load(&ssi_dir).unwrap();
            for e in egg {
                assert!(
                    catalog.sys_items_by_id.contains_key(&e.sys_item_id),
                    "missing egg hidden item {} in S->C 51",
                    e.sys_item_id
                );
            }
            for e in bb {
                assert!(
                    catalog.sys_items_by_id.contains_key(&e.sys_item_id),
                    "missing bingbing client-only item {} in S->C 51",
                    e.sys_item_id
                );
            }
            assert!(catalog.sys_item_51_packets().len() >= 2);
            for pkt in catalog.sys_item_51_packets() {
                assert!(pkt.len() < kr_wire::MAX_FRAME_LEN);
            }
        }
    }
}
