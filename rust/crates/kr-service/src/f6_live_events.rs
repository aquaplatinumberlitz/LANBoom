//! Wave 3A live interactive event dialogs (`Quest`, `Attendance`, `CA Pass`,
//! `Time Shop TLShop`, `DropTheTem`, `MagicMarket` & `MagicBook`).
//!
//! All `CISmartStream` (`0x18`) payloads follow the verified `kr-full.exe`
//! binary serializers (`u32_le` `str32` prefixes, `[0x18, u32_le(1 + inner_len), 0, ...inner]`).

#![deny(unsafe_code)]

use crate::{
    accounts::{Admin, ItemGrant, Store},
    f5_choco_router::C4Delivery,
};
use kr_wire::kr00967::{
    CASH_SYNC_S2C_OPCODE, cash18,
    f6_events::{
        AttendanceDayEntry, AttendanceRequest549, CaPassClientAction, CaPassTierEntry,
        MagicBookListingEntry, QuestClientRequest, QuestEntry48, QuestTableRow277,
        TlShopCatalogEntry, TlShopFrame, decode_capass_request_668,
        decode_quest_dlg_open_512, encode_attendance_712,
        encode_attendance_gauge_713, encode_capass_claim_661_tag8, encode_capass_exchange_661_tag9,
        encode_capass_open_661_tag0, encode_capass_season_661_tag1, encode_capass_tiers_661_tag3,
        encode_capass_user_state_661_tag7, encode_ctimestamp_16,
        encode_global_ui_buttons_719_with_names, encode_magic_book_listings_451,
        encode_magic_book_open_450, encode_magic_book_rewards_454,
        encode_quest_list_273,
        encode_quest_reward_674, encode_quest_single_276, encode_quest_table_277,
        encode_quest_update_274, encode_systemtime_16, encode_tlshop_board_612_tag8,
        encode_tlshop_buy_612_tag1, encode_tlshop_catalog_612_tag6, encode_tlshop_open_612_tag0,
        encode_tlshop_slots_612_tag7,
    },
    f6_triggers::SeasonalRequest,
    lucci135, wire_cash_u32, wire_lucci_u32,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io,
};

const EVENT_ADMIN: Admin<'static> = Admin {
    actor: "f6-live-events",
    reason: "wave3a-event-reward",
};

const QUEST_SPECS: [(u32, &[u8], u32, u32, u32); 3] = [
    (101, b"Novice.luc", 2500, 100, 151350),
    (102, b"ZombieHuman.luc", 3000, 150, 151348),
    (103, b"AttendanceKing.luc", 1000, 100, 151350),
];

#[derive(Clone, Debug)]
struct PlayerLiveEventState {
    quests: BTreeMap<u32, QuestEntry48>,
    active_quest_id: u32,
    stamped_days: BTreeSet<u32>,
    pass_points: u32,
    has_premium_pass: bool,
    claimed_pass_tiers: BTreeSet<(u32, u8)>,
    tlshop_refresh_sn: u64,
    tlshop_remain_refresh: u32,
    tlshop_rotation: usize,
    tlshop_sold_mask: u16,
    tlshop_board_sn: u64,
    action_seq: u64,
}

impl Default for PlayerLiveEventState {
    fn default() -> Self {
        let mut quests = BTreeMap::new();
        for &(quest_id, _, reward_lucci, reward_exp, reward_item_id) in &QUEST_SPECS {
            // Quest 101 (`Novice.luc`: `Log6 == 0` shows `DoneBtn00`) starts active/claimable;
            // Quest 102 (`ZombieHuman.luc`: `Log3 == 0` shows `DoneBtn00`) starts available (`0`).
            let state = match quest_id {
                101 | 103 => 2,
                _ => 0,
            };
            quests.insert(
                quest_id,
                QuestEntry48 {
                    quest_id,
                    steps: [0, 0, 0, 0, 1, 0],
                    state,
                    reward_lucci,
                    reward_exp,
                    reward_item_id,
                    is_new: 1,
                    is_repeat: 0,
                },
            );
        }
        Self {
            quests,
            active_quest_id: 101,
            stamped_days: BTreeSet::new(),
            pass_points: 300,
            has_premium_pass: true,
            claimed_pass_tiers: BTreeSet::new(),
            // `0x008ED360` parses `refresh_sn` as decimal `YYYYMMDDHHMMSS` into `ATL::CTime`!
            tlshop_refresh_sn: 20_271_231_235_900,
            tlshop_remain_refresh: 5,
            tlshop_rotation: 0,
            tlshop_sold_mask: 0,
            tlshop_board_sn: 20_271_231_235_900,
            action_seq: 0,
        }
    }
}

#[derive(Default)]
pub struct F6LiveEventsEngine {
    players: HashMap<i64, PlayerLiveEventState>,
    gachapon: crate::f6_gachapon::F6GachaponEngine,
    magic_market: crate::f6_magic_market::F6MagicMarketEngine,
    daily_mission: crate::f6_daily_mission::F6DailyMissionEngine,
    dropthetem: crate::f6_dropthetem::F6DropTheTemEngine,
    english: bool,
}

impl F6LiveEventsEngine {
    pub fn with_english(english: bool) -> Self {
        Self {
            players: HashMap::new(),
            gachapon: crate::f6_gachapon::F6GachaponEngine::with_english(english),
            magic_market: crate::f6_magic_market::F6MagicMarketEngine::with_english(english),
            daily_mission: crate::f6_daily_mission::F6DailyMissionEngine::with_english(english),
            dropthetem: crate::f6_dropthetem::F6DropTheTemEngine::new(english),
            english,
        }
    }

    pub const fn recognizes(opcode: u32) -> bool {
        crate::f6_gachapon::F6GachaponEngine::recognizes(opcode)
            || matches!(
                opcode,
                44..=50
                    | 216
                    | 512
                    | 549
                    | 576
                    | 594
                    | 595
                    | 607
                    | 608
                    | 664
                    | 667
                    | 668
                    | 759
                    | 762
                    | 764
                    | 765
            )
    }

    fn state_mut(&mut self, player_id: i64) -> &mut PlayerLiveEventState {
        self.players.entry(player_id).or_default()
    }

    fn tlshop_catalog(english: bool) -> Vec<TlShopCatalogEntry> {
        if english {
            return vec![
                TlShopCatalogEntry {
                    tl_item_key: 1,
                    flag: 1,
                    sys_item_id: 151348,
                    title: b"Basic Fishing Rod".to_vec(),
                    qty: 1,
                    duration_days: 30,
                    grade: 1,
                    badge_text: b"-80%".to_vec(),
                    desc_text: b"Special Lucci rod".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 500,
                    sale_price: 100,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 2,
                    flag: 1,
                    sys_item_id: 151350,
                    title: b"Orange Bait".to_vec(),
                    qty: 200,
                    duration_days: 30,
                    grade: 1,
                    badge_text: b"-70%".to_vec(),
                    desc_text: b"Lucci fishing bait".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 1000,
                    sale_price: 300,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 3,
                    flag: 1,
                    sys_item_id: 151351,
                    title: b"Shrimp Bait".to_vec(),
                    qty: 200,
                    duration_days: 30,
                    grade: 2,
                    badge_text: b"-70%".to_vec(),
                    desc_text: b"Premium shrimp bait".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 2000,
                    sale_price: 600,
                    is_hot: 0,
                },
                TlShopCatalogEntry {
                    tl_item_key: 4,
                    flag: 1,
                    sys_item_id: 151352,
                    title: b"Worm Bait".to_vec(),
                    qty: 200,
                    duration_days: 30,
                    grade: 2,
                    badge_text: b"-70%".to_vec(),
                    desc_text: b"Fast-bite worm bait".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 4000,
                    sale_price: 1200,
                    is_hot: 0,
                },
                TlShopCatalogEntry {
                    tl_item_key: 5,
                    flag: 1,
                    sys_item_id: 151349,
                    title: b"Apprentice Rod".to_vec(),
                    qty: 1,
                    duration_days: 30,
                    grade: 2,
                    badge_text: b"-70%".to_vec(),
                    desc_text: b"Durable fishing rod".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 5000,
                    sale_price: 1500,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 6,
                    flag: 1,
                    sys_item_id: 151705,
                    title: b"Pro Fishing Rod".to_vec(),
                    qty: 1,
                    duration_days: 30,
                    grade: 3,
                    badge_text: b"-75%".to_vec(),
                    desc_text: b"Pro angler rod".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 8000,
                    sale_price: 2000,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 7,
                    flag: 1,
                    sys_item_id: crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID,
                    title: b"Egg Hammer".to_vec(),
                    qty: 5,
                    duration_days: 0,
                    grade: 2,
                    badge_text: b"FREE".to_vec(),
                    desc_text: b"Whack-an-Egg Lucci hammer".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 2500,
                    sale_price: 1000,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 8,
                    flag: 1,
                    sys_item_id: crate::f6_gachapon::BINGBING_GLORY_SYS_ID,
                    title: b"BingBing Ticket".to_vec(),
                    qty: 5,
                    duration_days: 0,
                    grade: 2,
                    badge_text: b"FREE".to_vec(),
                    desc_text: b"Lucky BingBing free Lucci ticket".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 3000,
                    sale_price: 1500,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 9,
                    flag: 1,
                    sys_item_id: crate::f6_magic_market::RESOLUTION_TICKET_SYS_ID,
                    title: b"Disassemble Ticket".to_vec(),
                    qty: 5,
                    duration_days: 0,
                    grade: 2,
                    badge_text: b"FREE".to_vec(),
                    desc_text: b"MagicMarket Lucci ticket".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 1000,
                    sale_price: 300,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 10,
                    flag: 1,
                    sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
                    title: b"Boom CD".to_vec(),
                    qty: 5,
                    duration_days: 0,
                    grade: 2,
                    badge_text: b"FREE".to_vec(),
                    desc_text: b"Drop The Tem Lucci CD".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 2500,
                    sale_price: 1000,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 11,
                    flag: 1,
                    sys_item_id: crate::f6_gachapon::BIGLUCKBOX_GENERAL_SYS_ID,
                    title: b"Lucky Gift Box".to_vec(),
                    qty: 3,
                    duration_days: 0,
                    grade: 3,
                    badge_text: b"FREE".to_vec(),
                    desc_text: b"BigLuckBox Lucci pack".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 3000,
                    sale_price: 1200,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 12,
                    flag: 1,
                    sys_item_id: crate::f6_gachapon::SELECTION_BOX_GENERAL_SYS_ID,
                    title: b"LANBoom Selection Box".to_vec(),
                    qty: 1,
                    duration_days: 0,
                    grade: 3,
                    badge_text: b"FREE".to_vec(),
                    desc_text: b"Pick your favorite prize".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 4000,
                    sale_price: 1500,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 13,
                    flag: 1,
                    sys_item_id: crate::f6_gachapon::MMARBLE_HAMMER_SYS_ID,
                    title: b"Magic Marble Hammer".to_vec(),
                    qty: 5,
                    duration_days: 0,
                    grade: 2,
                    badge_text: b"FREE".to_vec(),
                    desc_text: b"Magic Marble Lucci hammer".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 2500,
                    sale_price: 1000,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 14,
                    flag: 1,
                    sys_item_id: crate::f6_gachapon::MARBLE_KEY_STD_SYS_ID,
                    title: b"Marble Jar Key".to_vec(),
                    qty: 5,
                    duration_days: 0,
                    grade: 2,
                    badge_text: b"FREE".to_vec(),
                    desc_text: b"Marble Coin Jar Lucci key".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 2500,
                    sale_price: 1000,
                    is_hot: 1,
                },
                TlShopCatalogEntry {
                    tl_item_key: 15,
                    flag: 1,
                    sys_item_id: crate::f6_gachapon::TIMESTOP_SYS_ID,
                    title: b"Time Stop".to_vec(),
                    qty: 1,
                    duration_days: 0,
                    grade: 3,
                    badge_text: b"FREE".to_vec(),
                    desc_text: b"Make a timed item permanent".to_vec(),
                    category: 1,
                    currency: 0,
                    orig_price: 6000,
                    sale_price: 3000,
                    is_hot: 1,
                },
            ];
        }
        vec![
            TlShopCatalogEntry {
                tl_item_key: 1,
                flag: 1,
                sys_item_id: 151348,
                title: Self::encode_tlshop_949x("Cần câu cơ bản"),
                qty: 1,
                duration_days: 30,
                grade: 1,
                badge_text: Self::encode_tlshop_949x("Mua thành công Cần câu cơ bản!"),
                desc_text: Self::encode_tlshop_949x("Cần câu Lucci ưu đãi"),
                category: 1,
                currency: 0,
                orig_price: 500,
                sale_price: 100,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 2,
                flag: 1,
                sys_item_id: 151350,
                title: Self::encode_tlshop_949x("Mồi cám"),
                qty: 200,
                duration_days: 30,
                grade: 1,
                badge_text: Self::encode_tlshop_949x("Mua thành công Mồi cám (x200)!"),
                desc_text: Self::encode_tlshop_949x("Mồi câu cá Lucci"),
                category: 1,
                currency: 0,
                orig_price: 1000,
                sale_price: 300,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 3,
                flag: 1,
                sys_item_id: 151351,
                title: Self::encode_tlshop_949x("Mồi tôm"),
                qty: 200,
                duration_days: 30,
                grade: 2,
                badge_text: Self::encode_tlshop_949x("Mua thành công Mồi tôm (x200)!"),
                desc_text: Self::encode_tlshop_949x("Mồi tôm cao cấp"),
                category: 1,
                currency: 0,
                orig_price: 2000,
                sale_price: 600,
                is_hot: 0,
            },
            TlShopCatalogEntry {
                tl_item_key: 4,
                flag: 1,
                sys_item_id: 151352,
                title: Self::encode_tlshop_949x("Mồi giun"),
                qty: 200,
                duration_days: 30,
                grade: 2,
                badge_text: Self::encode_tlshop_949x("Mua thành công Mồi giun (x200)!"),
                desc_text: Self::encode_tlshop_949x("Mồi giun siêu nhạy"),
                category: 1,
                currency: 0,
                orig_price: 4000,
                sale_price: 1200,
                is_hot: 0,
            },
            TlShopCatalogEntry {
                tl_item_key: 5,
                flag: 1,
                sys_item_id: 151349,
                title: Self::encode_tlshop_949x("Cần câu tập sự"),
                qty: 1,
                duration_days: 30,
                grade: 2,
                badge_text: Self::encode_tlshop_949x("Mua thành công Cần câu tập sự!"),
                desc_text: Self::encode_tlshop_949x("Cần câu tập sự bền bỉ"),
                category: 1,
                currency: 0,
                orig_price: 5000,
                sale_price: 1500,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 6,
                flag: 1,
                sys_item_id: 151705,
                title: Self::encode_tlshop_949x("Cần câu chuyên nghiệp"),
                qty: 1,
                duration_days: 30,
                grade: 3,
                badge_text: Self::encode_tlshop_949x("Mua thành công Cần câu chuyên nghiệp!"),
                desc_text: Self::encode_tlshop_949x("Cần câu chuyên nghiệp"),
                category: 1,
                currency: 0,
                orig_price: 8000,
                sale_price: 2000,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 7,
                flag: 1,
                sys_item_id: crate::f6_gachapon::SPECIAL_HAMMER_SYS_ID,
                title: Self::encode_tlshop_949x("Búa đập trứng"),
                qty: 5,
                duration_days: 0,
                grade: 2,
                badge_text: Self::encode_tlshop_949x("Mua thành công Búa đập trứng (x5)!"),
                desc_text: Self::encode_tlshop_949x("Búa đập trứng Lucci miễn phí"),
                category: 1,
                currency: 0,
                orig_price: 2500,
                sale_price: 1000,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 8,
                flag: 1,
                sys_item_id: crate::f6_gachapon::BINGBING_GLORY_SYS_ID,
                title: Self::encode_tlshop_949x("Vé quay BingBing"),
                qty: 5,
                duration_days: 0,
                grade: 2,
                badge_text: Self::encode_tlshop_949x("Mua thành công Vé quay BingBing (x5)!"),
                desc_text: Self::encode_tlshop_949x("Vé quay BingBing Lucci miễn phí"),
                category: 1,
                currency: 0,
                orig_price: 3000,
                sale_price: 1500,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 9,
                flag: 1,
                sys_item_id: crate::f6_magic_market::RESOLUTION_TICKET_SYS_ID,
                title: Self::encode_tlshop_949x("Vé phân giải"),
                qty: 5,
                duration_days: 0,
                grade: 2,
                badge_text: Self::encode_tlshop_949x("Mua thành công Vé phân giải (x5)!"),
                desc_text: Self::encode_tlshop_949x("Vé phân giải Chợ Ma Thuật"),
                category: 1,
                currency: 0,
                orig_price: 1000,
                sale_price: 300,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 10,
                flag: 1,
                sys_item_id: crate::f6_dropthetem::DTT_CD_SYS_ID,
                title: Self::encode_tlshop_949x("CD Boom"),
                qty: 5,
                duration_days: 0,
                grade: 2,
                badge_text: Self::encode_tlshop_949x("Mua thành công CD Boom (x5)!"),
                desc_text: Self::encode_tlshop_949x("CD quay Săn Đồ Hiếm miễn phí"),
                category: 1,
                currency: 0,
                orig_price: 2500,
                sale_price: 1000,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 11,
                flag: 1,
                sys_item_id: crate::f6_gachapon::BIGLUCKBOX_GENERAL_SYS_ID,
                title: Self::encode_tlshop_949x("Hộp quà may mắn"),
                qty: 3,
                duration_days: 0,
                grade: 3,
                badge_text: Self::encode_tlshop_949x("Mua thành công Hộp quà may mắn (x3)!"),
                desc_text: Self::encode_tlshop_949x("Rương siêu may mắn bằng Vàng"),
                category: 1,
                currency: 0,
                orig_price: 3000,
                sale_price: 1200,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 12,
                flag: 1,
                sys_item_id: crate::f6_gachapon::SELECTION_BOX_GENERAL_SYS_ID,
                title: Self::encode_tlshop_949x("Hộp chọn quà LANBoom"),
                qty: 1,
                duration_days: 0,
                grade: 3,
                badge_text: Self::encode_tlshop_949x("Mua thành công Hộp chọn quà LANBoom!"),
                desc_text: Self::encode_tlshop_949x("Tự chọn món quà yêu thích"),
                category: 1,
                currency: 0,
                orig_price: 4000,
                sale_price: 1500,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 13,
                flag: 1,
                sys_item_id: crate::f6_gachapon::MMARBLE_HAMMER_SYS_ID,
                title: Self::encode_tlshop_949x("Đập ma thuật"),
                qty: 5,
                duration_days: 0,
                grade: 2,
                badge_text: Self::encode_tlshop_949x("Mua thành công Đập ma thuật (x5)!"),
                desc_text: Self::encode_tlshop_949x("Búa đập Ngọc Phép bằng Vàng"),
                category: 1,
                currency: 0,
                orig_price: 2500,
                sale_price: 1000,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 14,
                flag: 1,
                sys_item_id: crate::f6_gachapon::MARBLE_KEY_STD_SYS_ID,
                title: Self::encode_tlshop_949x("Chìa khóa báu thú"),
                qty: 5,
                duration_days: 0,
                grade: 2,
                badge_text: Self::encode_tlshop_949x("Mua thành công Chìa khóa báu thú (x5)!"),
                desc_text: Self::encode_tlshop_949x("Chìa mở Hũ Ngọc bằng Vàng"),
                category: 1,
                currency: 0,
                orig_price: 2500,
                sale_price: 1000,
                is_hot: 1,
            },
            TlShopCatalogEntry {
                tl_item_key: 15,
                flag: 1,
                sys_item_id: crate::f6_gachapon::TIMESTOP_SYS_ID,
                title: Self::encode_tlshop_949x("Ngưng thời gian"),
                qty: 1,
                duration_days: 0,
                grade: 3,
                badge_text: Self::encode_tlshop_949x("Mua thành công Ngưng thời gian!"),
                desc_text: Self::encode_tlshop_949x("Biến vật phẩm thuê thành Vĩnh viễn"),
                category: 1,
                currency: 0,
                orig_price: 6000,
                sale_price: 3000,
                is_hot: 1,
            },
        ]
    }

    fn quest_sync_packets(&mut self, player_id: i64) -> io::Result<Vec<C4Delivery>> {
        let state = self.state_mut(player_id);
        // Only register quests backed by mounted WDA scripts (`AttendanceKing.luc`) in
        // `S->C 277`/`273` so `CA.exe` never pops up missing-script dialogs referencing
        // `Novice.luc` / `ZombieHuman.luc` when exiting or leaving the Lobby.
        let mounted: Vec<_> = QUEST_SPECS
            .iter()
            .copied()
            .filter(|&(qid, _, _, _, _)| qid == 103)
            .collect();
        let table_rows: Vec<_> = mounted
            .iter()
            .map(|&(quest_id, script, _, _, _)| QuestTableRow277 {
                quest_id,
                script_name: script.to_vec(),
                flag: 1,
            })
            .collect();
        let entries: Vec<_> = mounted
            .iter()
            .filter_map(|&(qid, _, _, _, _)| state.quests.get(&qid).copied())
            .collect();
        let scripts: Vec<_> = mounted
            .iter()
            .map(|&(qid, script, _, _, _)| (qid, script))
            .collect();
        Ok(vec![
            C4Delivery::packet(player_id, 277, encode_quest_table_277(&table_rows)?),
            C4Delivery::packet(
                player_id,
                273,
                encode_quest_list_273(0, 103, &entries, &scripts)?,
            ),
        ])
    }

    pub fn lobby_enter_packets(&mut self, player_id: i64) -> io::Result<Vec<C4Delivery>> {
        let _ = self.state_mut(player_id);
        // Omit `277`/`273` (`AttendanceKing.luc`) and the inactive 2023 Nexon Birthday `CAPass`
        // (`661`) season broadcast on Lobby enter so:
        // - `CA.exe` never pops up `AttendanceKing.luc` dialogs when pressing Lobby Back;
        // - Both `BtDailyCa` (`(1, 8)`) and `BOOM PASS` (`(1, 9)`) stay cleanly hidden on the
        //   Lobby toolbar while working live events (`BtTLShop`, `BtMagicMarket`) remain active.
        // Enable verified F6 toolbar entries:
        // - `(0, 0)` = `BtBasket` (F6-02 Đập trứng may mắn)
        // - `(0, 1)` = `BtMMarble` (F6-07 Ngọc Phép)
        // - `(0, 2)` = `BtMarbleCoin` (F6-07 Hũ Ngọc)
        // - `(0, 3)` = `BtBigLuckBox` (F6-06 Rương siêu may mắn)
        // - `(0, 4)` = `BtTLShop` (F6-03 Cửa hàng Thời gian)
        // - `(0, 5)` = `BtBingBing` (F6-01 Quay BingBing)
        // - `(0, 6)` = `BtDropTheTem` (F6-05 Săn Đồ Hiếm + Điểm mùa)
        // - `(1, 8)` = `BtDailyCa` (F6-04 Nhiệm Vụ Bong Bóng & Điểm danh ngày; silent sync on stage enter, zero popup spam!)
        // - `(2, 11)` = `BtMagicMarket` (F6-03 Chợ Ma Thuật)
        // Keep unfinished `(1, 9)` = `BOOM PASS` (F6-09) cleanly hidden until verified.
        Ok(vec![C4Delivery::packet(
            player_id,
            719,
            encode_global_ui_buttons_719_with_names(
                &[
                    (0, 0, true),
                    (0, 1, true),
                    (0, 2, true),
                    (0, 3, true),
                    (0, 4, true),
                    (0, 5, true),
                    (0, 6, true),
                    (1, 8, true),
                    (1, 9, false),
                    (1, 10, true),
                    (2, 11, true),
                ],
                &[],
            )?,
        )])
    }

    fn grant_lucci_and_item(
        store: &mut Store,
        player_id: i64,
        key_prefix: &str,
        lucci_delta: i64,
        sys_item_id: Option<(u32, u32)>,
        now_utc: i64,
    ) -> io::Result<Option<C4Delivery>> {
        let mut new_lucci = None;
        if lucci_delta > 0 {
            let key = format!("{key_prefix}-lucci");
            if let Ok(receipt) =
                store.admin_grant_lucci(&EVENT_ADMIN, player_id, lucci_delta, &key, Some(now_utc))
            {
                new_lucci = Some(receipt.profile.lucci);
            }
        }
        if let Some((item_id, qty)) = sys_item_id
            && item_id > 0
            && qty > 0
        {
            let sku_id = format!("kr-item-{item_id}");
            let key = format!("{key_prefix}-item");
            let grant = if qty <= 1 {
                ItemGrant::Permanent
            } else {
                ItemGrant::Stackable { max_stack: 9999 }
            };
            let _ = store.admin_grant_item(
                &EVENT_ADMIN,
                player_id,
                &sku_id,
                grant,
                qty.min(999),
                &key,
                Some(now_utc),
            );
        }
        if let Some(balance) = new_lucci {
            let wire_bal = wire_lucci_u32(balance)?;
            return Ok(Some(C4Delivery::packet(
                player_id,
                135,
                lucci135(0, wire_bal)?,
            )));
        }
        Ok(None)
    }

    pub fn dispatch(
        &mut self,
        store: &mut Store,
        player_id: i64,
        opcode: u32,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        if crate::f6_gachapon::F6GachaponEngine::recognizes(opcode) {
            return self
                .gachapon
                .dispatch(store, player_id, opcode, body, now_utc);
        }
        if QuestClientRequest::recognizes(opcode) {
            return self.handle_quest(store, player_id, opcode, body, now_utc);
        }
        match opcode {
            512 => {
                if decode_quest_dlg_open_512(body)?.is_some() {
                    return self.quest_sync_packets(player_id);
                }
                if body.len() <= 4096 {
                    return Ok(Vec::new());
                }
                Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "oversized 512 probe",
                ))
            }
            549 => self.handle_attendance(store, player_id, body, now_utc),
            759 => self
                .daily_mission
                .dispatch(store, player_id, body, now_utc),
            668 => self.handle_capass(store, player_id, body, now_utc),
            762 => {
                if body.len() != 10 {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "invalid 762 CAMission body",
                    ));
                }
                let synth = AttendanceRequest549 {
                    action: 0,
                    tab: 0,
                    day_or_flag: 0,
                }
                .encode()?;
                self.handle_attendance(store, player_id, &synth, now_utc)
            }
            594 => self.handle_tlshop(store, player_id, body, now_utc),
            595 => self
                .dropthetem
                .dispatch(store, player_id, body, now_utc),
            667 => self.handle_magic_market(store, player_id, body, now_utc),
            576 | 607 | 608 => self.handle_magic_book(player_id, opcode, body),
            216 | 664 => {
                let _ = SeasonalRequest::decode(opcode, body)?;
                Ok(Vec::new())
            }
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported F6 live event opcode",
            )),
        }
    }

    fn handle_quest(
        &mut self,
        store: &mut Store,
        player_id: i64,
        opcode: u32,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let req = QuestClientRequest::decode(opcode, body)?;
        let state = self.state_mut(player_id);
        let mut out = Vec::new();
        match req {
            QuestClientRequest::Query47 { .. } => {}
            QuestClientRequest::LuaTrigger44 { script_code, .. } => {
                // `DoneBtn` clicks inside Lua quests (`Novice.luc` / `ZombieHuman.luc`) send
                // `C->S 44` (`script_code` == `quest_id` or `0` for active quest).
                let qid = if state.quests.contains_key(&script_code) {
                    script_code
                } else {
                    state.active_quest_id
                };
                if qid == 103 {
                    let next_day = (1u32..=7)
                        .find(|d| !state.stamped_days.contains(d))
                        .unwrap_or(7);
                    let newly_stamped = state.stamped_days.insert(next_day);
                    let stamped_len = state.stamped_days.len() as u32;
                    if let Some(entry) = state.quests.get_mut(&103) {
                        entry.steps[0] = stamped_len;
                        entry.steps[5] = next_day;
                        entry.state = if stamped_len >= 7 { 3 } else { 2 };
                        let updated = *entry;
                        out.push(C4Delivery::packet(
                            player_id,
                            276,
                            encode_quest_single_276(0, &updated)?,
                        ));
                        out.push(C4Delivery::packet(
                            player_id,
                            274,
                            encode_quest_update_274(0, &[updated])?,
                        ));
                    }
                    out.push(C4Delivery::packet(
                        player_id,
                        713,
                        encode_attendance_gauge_713(stamped_len, 7)?,
                    ));
                    if newly_stamped {
                        let key = format!("f6-att-{player_id}-d{next_day}");
                        if let Some(lucci_pkt) = Self::grant_lucci_and_item(
                            store,
                            player_id,
                            &key,
                            i64::from(next_day) * 1000,
                            Some((151350, next_day * 10)),
                            now_utc,
                        )? {
                            out.push(lucci_pkt);
                        }
                    }
                } else if let Some(entry) = state.quests.get_mut(&qid) {
                    let first_claim = entry.steps[5] == 0 && entry.state != 3;
                    if qid == 101 {
                        entry.steps[0] = 3;
                        entry.steps[5] = if entry.steps[5] == 0 { 1 } else { 11 };
                        entry.state = 2;
                    } else {
                        entry.steps[1] = 2;
                        entry.steps[5] = 1;
                        entry.state = 3;
                    }
                    let updated = *entry;
                    out.push(C4Delivery::packet(
                        player_id,
                        276,
                        encode_quest_single_276(0, &updated)?,
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        274,
                        encode_quest_update_274(0, &[updated])?,
                    ));
                    if first_claim {
                        let key = format!("f6-quest-lua-{player_id}-{qid}");
                        if let Some(lucci_pkt) = Self::grant_lucci_and_item(
                            store,
                            player_id,
                            &key,
                            i64::from(updated.reward_lucci),
                            Some((updated.reward_item_id, 1)),
                            now_utc,
                        )? {
                            out.push(lucci_pkt);
                        }
                    }
                }
            }
            QuestClientRequest::SyncTable50 { .. } => {
                let entries: Vec<_> = state.quests.values().copied().collect();
                out.push(C4Delivery::packet(
                    player_id,
                    274,
                    encode_quest_update_274(0, &entries)?,
                ));
            }
            QuestClientRequest::Accept46 { user_idx, quest_id } => {
                if let Some(entry) = state.quests.get_mut(&quest_id) {
                    if entry.state == 0 {
                        // Advance immediately to completable (`state == 2`) or active (`1` -> `2`)
                        // so players can both start and complete quests interactively!
                        entry.state = 2;
                        entry.steps[0] = entry.steps[4].max(1);
                    }
                    state.active_quest_id = quest_id;
                    let updated = *entry;
                    out.push(C4Delivery::packet(
                        player_id,
                        276,
                        encode_quest_single_276(user_idx, &updated)?,
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        274,
                        encode_quest_update_274(user_idx, &[updated])?,
                    ));
                }
            }
            QuestClientRequest::StepProgress45 {
                user_idx,
                quest_id,
                progress_arg,
            } => {
                if let Some(entry) = state.quests.get_mut(&quest_id) {
                    entry.steps[0] = entry.steps[0].saturating_add(progress_arg.max(1));
                    if entry.steps[0] >= entry.steps[4].max(1) && entry.state < 3 {
                        entry.state = 2;
                    }
                    let updated = *entry;
                    out.push(C4Delivery::packet(
                        player_id,
                        276,
                        encode_quest_single_276(user_idx, &updated)?,
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        274,
                        encode_quest_update_274(user_idx, &[updated])?,
                    ));
                }
            }
            QuestClientRequest::Cancel49 { user_idx, quest_id } => {
                if let Some(entry) = state.quests.get_mut(&quest_id) {
                    if entry.state != 3 {
                        entry.state = 0;
                        entry.steps[0] = 0;
                    }
                    if state.active_quest_id == quest_id {
                        state.active_quest_id = 0;
                    }
                    let updated = *entry;
                    out.push(C4Delivery::packet(
                        player_id,
                        276,
                        encode_quest_single_276(user_idx, &updated)?,
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        274,
                        encode_quest_update_274(user_idx, &[updated])?,
                    ));
                }
            }
            QuestClientRequest::Claim48 {
                user_idx, quest_id, ..
            }
            | QuestClientRequest::SelectClaim764 {
                user_idx, quest_id, ..
            } => {
                if let Some(entry) = state.quests.get_mut(&quest_id) {
                    let already_done = entry.state == 3;
                    entry.state = 3;
                    entry.steps[0] = entry.steps[4].max(1);
                    let updated = *entry;
                    out.push(C4Delivery::packet(
                        player_id,
                        276,
                        encode_quest_single_276(user_idx, &updated)?,
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        274,
                        encode_quest_update_274(user_idx, &[updated])?,
                    ));
                    let mut words = [0u32; 12];
                    words[0] = quest_id;
                    words[1] = updated.reward_lucci;
                    words[2] = updated.reward_item_id;
                    words[3] = 1;
                    out.push(C4Delivery::packet(
                        player_id,
                        674,
                        encode_quest_reward_674(b"Quest Complete!", &words)?,
                    ));
                    if !already_done {
                        let key = format!("f6-quest-{player_id}-{quest_id}");
                        if let Some(lucci_pkt) = Self::grant_lucci_and_item(
                            store,
                            player_id,
                            &key,
                            i64::from(updated.reward_lucci),
                            Some((updated.reward_item_id, 1)),
                            now_utc,
                        )? {
                            out.push(lucci_pkt);
                        }
                    }
                }
            }
            QuestClientRequest::Refresh765 { user_idx, quest_id } => {
                if let Some(&entry) = state.quests.get(&quest_id) {
                    out.push(C4Delivery::packet(
                        player_id,
                        276,
                        encode_quest_single_276(user_idx, &entry)?,
                    ));
                }
            }
        }
        Ok(out)
    }

    fn handle_attendance(
        &mut self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let req = AttendanceRequest549::decode(body)?;
        let english = self.english;
        let state = self.state_mut(player_id);
        let mut grant_day = None;
        let is_stamp_click = (req.action == 1 && req.day_or_flag != 0) || req.action == 2;
        if is_stamp_click {
            let target_day = if (1..=7).contains(&req.day_or_flag) {
                u32::from(req.day_or_flag)
            } else {
                (1..=7)
                    .find(|d| !state.stamped_days.contains(d))
                    .unwrap_or(1)
            };
            if state.stamped_days.insert(target_day) {
                grant_day = Some(target_day);
            }
        }
        let stamped_len = state.stamped_days.len() as u32;
        if let Some(att_quest) = state.quests.get_mut(&103) {
            att_quest.steps[0] = stamped_len;
            if let Some(day) = grant_day {
                att_quest.steps[5] = day;
            }
            att_quest.state = if stamped_len >= 7 { 3 } else { 2 };
        }
        let days: Vec<_> = (1u32..=7)
            .map(|day_no| {
                let stamped = state.stamped_days.contains(&day_no);
                AttendanceDayEntry {
                    day_no,
                    reward_sys_id: 151350,
                    label: format!("Day {day_no}").into_bytes(),
                    qty: day_no * 10,
                    state: if stamped { 2 } else { 1 },
                    extra_b: day_no * 1000,
                    desc: if english {
                        format!("Day {day_no} check-in reward").into_bytes()
                    } else {
                        format!("Thuong diem danh ngay {day_no}").into_bytes()
                    },
                    extra_c: 0,
                }
            })
            .collect();
        // `S->C 712` jump table (`0x009D34B0`):
        // - `sub_cmd == 0` (`0x009D3720 -> 0x009D2D80`) calls `CDailyMissionDlg::DoModal()` on ANY stage
        //   when `show_ui == true` (explicit open `action == 0`, stamp `action == 2`, or toolbar
        //   `BtDailyCa` click `(1, tab, day_or_flag >= 1)`).
        // - `sub_cmd == 1` (`0x009D39E0`) with `show_ui == false` silently updates calendar state on
        //   background Lobby enter polls (`(1, 0, 0)`).
        let is_quest_inner_open = req.action == 1 && req.day_or_flag == 1;
        let show_ui =
            req.action == 0 || req.action == 2 || (req.action == 1 && req.day_or_flag >= 1);
        let sub_cmd = u16::from(!show_ui);
        let mut out = if is_quest_inner_open {
            self.quest_sync_packets(player_id)?
        } else {
            Vec::new()
        };
        out.extend([
            C4Delivery::packet(
                player_id,
                712,
                encode_attendance_712(sub_cmd, show_ui, req.tab, &days)?,
            ),
            C4Delivery::packet(player_id, 713, encode_attendance_gauge_713(stamped_len, 7)?),
        ]);
        if let Some(day) = grant_day {
            let key = format!("f6-att-{player_id}-d{day}");
            if let Some(lucci_pkt) = Self::grant_lucci_and_item(
                store,
                player_id,
                &key,
                i64::from(day) * 1000,
                Some((151350, day * 10)),
                now_utc,
            )? {
                out.push(lucci_pkt);
            }
        }
        Ok(out)
    }

    fn handle_capass(
        &mut self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let action = decode_capass_request_668(body)?;
        let english = self.english;
        let state = self.state_mut(player_id);
        let start_ts = encode_ctimestamp_16(2026, 1, 1, 0);
        let end_ts = encode_ctimestamp_16(2027, 12, 31, 23);
        let mut out = Vec::new();
        match action {
            CaPassClientAction::Open { mode } => {
                let tiers: Vec<_> = (1u32..=10)
                    .map(|tier| CaPassTierEntry {
                        tier,
                        key: format!("Tier{tier:02}").into_bytes(),
                        req_pts: tier * 100,
                        free_sys_id: 151350,
                        free_qty: tier * 10,
                        free_c: 0,
                        free_d: 0,
                        prem_sys_id: 151348,
                        prem_qty: 1,
                        prem_c: 0,
                        free_desc: if english {
                            format!("CA Pass Tier {tier} Reward").into_bytes()
                        } else {
                            format!("Qua CA Pass cap {tier}").into_bytes()
                        },
                        prem_desc: if english {
                            format!("Premium Tier {tier} Reward").into_bytes()
                        } else {
                            format!("Qua Premium cap {tier}").into_bytes()
                        },
                    })
                    .collect();
                out.push(C4Delivery::packet(
                    player_id,
                    661,
                    encode_capass_season_661_tag1(1, 10, start_ts, end_ts)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    661,
                    encode_capass_tiers_661_tag3(&tiers)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    661,
                    encode_capass_user_state_661_tag7(state.pass_points, state.has_premium_pass)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    661,
                    encode_capass_open_661_tag0(mode, 0)?,
                ));
            }
            CaPassClientAction::Close => {}
            CaPassClientAction::Claim { is_premium, tier } => {
                let tier = tier.clamp(1, 10);
                let track = is_premium.min(1);
                let first_claim = state.claimed_pass_tiers.insert((tier, track));
                let (sys_id, qty) = if track == 1 {
                    (151348, 1)
                } else {
                    (151350, tier * 10)
                };
                out.push(C4Delivery::packet(
                    player_id,
                    661,
                    encode_capass_claim_661_tag8(
                        track,
                        0,
                        tier,
                        sys_id,
                        qty,
                        b"CA Pass Reward",
                        end_ts,
                    )?,
                ));
                if first_claim {
                    let key = format!("f6-capass-{player_id}-t{tier}-p{track}");
                    if let Some(lucci_pkt) = Self::grant_lucci_and_item(
                        store,
                        player_id,
                        &key,
                        i64::from(tier) * 1500,
                        Some((sys_id, qty)),
                        now_utc,
                    )? {
                        out.push(lucci_pkt);
                    }
                }
            }
            CaPassClientAction::Exchange { mode, points } => {
                state.pass_points = state.pass_points.saturating_add(points.clamp(10, 1000));
                let new_pts = state.pass_points;
                out.push(C4Delivery::packet(
                    player_id,
                    661,
                    encode_capass_user_state_661_tag7(new_pts, state.has_premium_pass)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    661,
                    encode_capass_exchange_661_tag9(mode, 0, new_pts, b"OK")?,
                ));
            }
        }
        Ok(out)
    }

    fn encode_tlshop_949x(s: &str) -> Vec<u8> {
        kr_wire::kr00967::text949x::encode(s).unwrap_or_else(|_| {
            s.chars()
                .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
                .collect()
        })
    }

    fn unix_to_utc_ymdhms(ts: i64) -> (u16, u16, u16, u16, u16, u16) {
        let clamped = ts.max(0);
        let days = clamped.div_euclid(86_400);
        let sod = clamped.rem_euclid(86_400);
        let hour = (sod / 3_600) as u16;
        let minute = ((sod % 3_600) / 60) as u16;
        let second = (sod % 60) as u16;

        // Howard Hinnant's civil_from_days algorithm (1970-01-01 = day 0).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let mut y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u16;
        let m = if mp < 10 { mp + 3 } else { mp - 9 } as u16;
        if m <= 2 {
            y += 1;
        }
        let year = u16::try_from(y.clamp(2000, 2099)).unwrap_or(2027);
        (year, m, d, hour, minute, second)
    }

    fn systemtime_16_ymdhms(y: u16, m: u16, d: u16, h: u16, min: u16, sec: u16) -> [u8; 16] {
        let mut out = [0u8; 16];
        out[0..2].copy_from_slice(&y.to_le_bytes());
        out[2..4].copy_from_slice(&m.to_le_bytes());
        out[6..8].copy_from_slice(&d.to_le_bytes());
        out[8..10].copy_from_slice(&h.to_le_bytes());
        out[10..12].copy_from_slice(&min.to_le_bytes());
        out[12..14].copy_from_slice(&sec.to_le_bytes());
        out
    }

    fn handle_tlshop(
        &mut self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let frame = TlShopFrame::decode(body)?;
        let active_db = store
            .list_active_tlshop_flash_items(now_utc)
            .unwrap_or_default();
        let (catalog, expire_ts, base_refresh_sn) = if !active_db.is_empty() {
            let min_end = active_db
                .iter()
                .filter_map(|i| (i.end_utc > now_utc).then_some(i.end_utc))
                .min();
            let max_updated = active_db.iter().map(|i| i.updated_at).max().unwrap_or(0);
            let (exp_ts, ref_sn) = if let Some(end_ts) = min_end {
                let (y, m, d, h, min, sec) = Self::unix_to_utc_ymdhms(end_ts);
                let rev_sec =
                    (u64::from(sec) + u64::try_from(max_updated.rem_euclid(60)).unwrap_or(0)) % 60;
                let sn = u64::from(y) * 10_000_000_000
                    + u64::from(m) * 100_000_000
                    + u64::from(d) * 1_000_000
                    + u64::from(h) * 10_000
                    + u64::from(min) * 100
                    + rev_sec;
                (Self::systemtime_16_ymdhms(y, m, d, h, min, sec), sn)
            } else {
                let rev_sec = u64::try_from(max_updated.rem_euclid(60)).unwrap_or(0);
                (
                    encode_systemtime_16(2027, 12, 31, 23),
                    20_271_231_235_900 + rev_sec,
                )
            };
            let entries: Vec<TlShopCatalogEntry> = active_db
                .into_iter()
                .map(|row| TlShopCatalogEntry {
                    tl_item_key: row.tl_item_key,
                    flag: 1,
                    sys_item_id: row.sys_item_id,
                    title: Self::encode_tlshop_949x(&row.title),
                    qty: row.qty.max(1),
                    duration_days: row.duration_days,
                    grade: u32::from(row.grade.clamp(1, 3)),
                    badge_text: Self::encode_tlshop_949x(&row.badge_text),
                    desc_text: Self::encode_tlshop_949x(&row.desc_text),
                    category: 1,
                    currency: row.currency.min(1),
                    orig_price: row.orig_price,
                    sale_price: row.sale_price,
                    is_hot: u8::from(row.is_hot),
                })
                .collect();
            (entries, exp_ts, ref_sn)
        } else {
            (
                Self::tlshop_catalog(self.english),
                encode_systemtime_16(2027, 12, 31, 23),
                20_271_231_235_900,
            )
        };

        let n = catalog.len().max(1);
        let english = self.english;
        let state = self.state_mut(player_id);
        state.action_seq = state.action_seq.saturating_add(1);
        let seq = state.action_seq;
        let effective_sn =
            base_refresh_sn.saturating_add(u64::try_from(state.tlshop_rotation % 59).unwrap_or(0));
        if state.tlshop_board_sn != effective_sn {
            state.tlshop_board_sn = effective_sn;
            state.tlshop_sold_mask = 0;
        }
        state.tlshop_refresh_sn = effective_sn;
        let mut out = Vec::new();

        let encode_slots = |rot: usize| -> io::Result<Vec<u8>> {
            const LABELS_EN: [&str; 6] = ["Uni", "Dizni", "Dao", "Bazzi", "Marid", "Cappi"];
            const LABELS_VI: [&str; 6] = [
                "Bé Bỏng",
                "Mật Ngọt",
                "Nhanh Nhẩu",
                "Khò Khò",
                "Mắt Xanh",
                "Thịt Mỡ",
            ];
            let labels = if english { &LABELS_EN } else { &LABELS_VI };
            let owned: Vec<(Vec<u8>, u32)> = (0..6)
                .map(|i| {
                    let key = catalog[(rot + i) % n].tl_item_key;
                    (Self::encode_tlshop_949x(labels[i]), key)
                })
                .collect();
            let refs: Vec<(&[u8], u32)> = owned.iter().map(|(b, k)| (b.as_slice(), *k)).collect();
            encode_tlshop_slots_612_tag7(&refs)
        };
        let build_board = |rot: usize, sold_mask: u16| -> [(u32, u8); 10] {
            std::array::from_fn(|i| {
                let sold = u8::from(((sold_mask >> i) & 1) != 0);
                (catalog[(rot + i) % n].tl_item_key, sold)
            })
        };

        match frame.tag {
            0 => {
                // CRITICAL ORDER (`0x008EB8F4` jump table):
                // 1) `tag 6` (`tlsc.ssd` catalog)
                // 2) `tag 8` (`tab 0` & `tab 1` 10-card boards in `[CTLShopMgr + 0x38]`)
                // 3) `tag 0` (`30B` open with decimal `YYYYMMDDHHMMSS` `refresh_sn` -> creates `CTLShopDlg`)
                // 4) `tag 7` (winner ticker entries -> requires `[CTLShopMgr + 0] != 0`!)
                let slots_pkt = encode_slots(state.tlshop_rotation)?;
                let board0 = build_board(state.tlshop_rotation, state.tlshop_sold_mask);
                let board1 = build_board(state.tlshop_rotation + 2, 0);
                out.push(C4Delivery::packet(
                    player_id,
                    612,
                    encode_tlshop_catalog_612_tag6(&catalog)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    612,
                    encode_tlshop_board_612_tag8(
                        0,
                        state.tlshop_refresh_sn,
                        state.tlshop_remain_refresh,
                        &board0,
                    )?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    612,
                    encode_tlshop_board_612_tag8(
                        1,
                        state.tlshop_refresh_sn,
                        state.tlshop_remain_refresh,
                        &board1,
                    )?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    612,
                    encode_tlshop_open_612_tag0(
                        0,
                        0,
                        state.tlshop_refresh_sn,
                        expire_ts,
                        state.tlshop_remain_refresh,
                    )?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    612,
                    encode_tlshop_catalog_612_tag6(&catalog)?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    612,
                    encode_tlshop_board_612_tag8(
                        0,
                        state.tlshop_refresh_sn,
                        state.tlshop_remain_refresh,
                        &board0,
                    )?,
                ));
                out.push(C4Delivery::packet(player_id, 612, slots_pkt));
            }
            4 => {
                out.push(C4Delivery::packet(
                    player_id,
                    612,
                    encode_slots(state.tlshop_rotation)?,
                ));
            }
            2 | 5 => {
                if state.tlshop_remain_refresh > 0 {
                    state.tlshop_rotation = (state.tlshop_rotation + 1) % n.max(6);
                    state.tlshop_refresh_sn = base_refresh_sn
                        .saturating_add(u64::try_from(state.tlshop_rotation % 59).unwrap_or(0));
                    state.tlshop_board_sn = state.tlshop_refresh_sn;
                    state.tlshop_remain_refresh = state.tlshop_remain_refresh.saturating_sub(1);
                    state.tlshop_sold_mask = 0;
                }
                let board0 = build_board(state.tlshop_rotation, state.tlshop_sold_mask);
                out.push(C4Delivery::packet(
                    player_id,
                    612,
                    encode_tlshop_board_612_tag8(
                        0,
                        state.tlshop_refresh_sn,
                        state.tlshop_remain_refresh,
                        &board0,
                    )?,
                ));
                out.push(C4Delivery::packet(
                    player_id,
                    612,
                    encode_slots(state.tlshop_rotation)?,
                ));
            }
            1 => {
                // Real `CA.exe` `0x008EDA80` layout (18B):
                //   u8 tab_idx, u64_le refresh_sn, u8 slot_idx, u32_le tl_item_key, u32_le qty_or_flag
                // Backwards-compatible fallback for synthetic 5B test frames: `[slot_idx, tl_item_key_u32]`.
                let (tab_idx, slot_idx, parsed_key) = if frame.inner.len() >= 14 {
                    let t = frame.inner[0].min(1);
                    let s = frame.inner[9];
                    let k = u32::from_le_bytes(frame.inner[10..14].try_into().expect("4B"));
                    (t, s, k)
                } else {
                    let s = frame.inner.first().copied().unwrap_or(0);
                    let k = if frame.inner.len() >= 5 {
                        u32::from_le_bytes(frame.inner[1..5].try_into().expect("4B"))
                    } else {
                        0
                    };
                    (0u8, s, k)
                };
                let board_cards = build_board(state.tlshop_rotation, state.tlshop_sold_mask);
                let slot_fallback_key = board_cards
                    .get(usize::from(slot_idx))
                    .map(|(k, _)| *k)
                    .unwrap_or(catalog[0].tl_item_key);
                let requested_key = if parsed_key == 0 {
                    slot_fallback_key
                } else {
                    parsed_key
                };
                let entry = catalog
                    .iter()
                    .find(|c| c.tl_item_key == requested_key)
                    .unwrap_or(&catalog[0]);

                // Reject re-buying a slot that is already sold out on the current board.
                if usize::from(slot_idx) < 10
                    && ((state.tlshop_sold_mask >> usize::from(slot_idx)) & 1) != 0
                {
                    out.push(C4Delivery::packet(
                        player_id,
                        612,
                        encode_tlshop_buy_612_tag1(tab_idx, 1, entry.tl_item_key, &[])?,
                    ));
                    return Ok(out);
                }

                let idem_key = format!("f6-tlshop-{player_id}-{seq}");
                // Real `CTLShopDlg` (`0x008EC066`) deducts `entry.grade` Sandglasses (`151248`)
                // on the client when buying a normal card. Consume Sandglasses atomically
                // on real 18B client frames when `currency == 0` so client counter & SQLite
                // stay 1:1; fall back to Lucci/Cash cart for flash-sale Cash items & 5B tests.
                let sandglass_cost = entry.grade.max(1);
                let try_sandglass = entry.currency == 0 && frame.inner.len() >= 14;
                if try_sandglass {
                    let grant = if entry.duration_days > 0 {
                        ItemGrant::Timed {
                            duration_seconds: u64::from(entry.duration_days) * 86_400,
                        }
                    } else {
                        ItemGrant::Stackable { max_stack: 9_999 }
                    };
                    match store.f6_exchange_items_atomic(
                        player_id,
                        &[crate::accounts::F6ConsumeSpec {
                            candidate_skus: vec![
                                "kr-item-151248".into(),
                                "kr-sysitem-151248".into(),
                                "kr-item-1501500".into(),
                            ],
                            quantity: sandglass_cost,
                        }],
                        0,
                        &[crate::accounts::F6GrantSpec {
                            sku_id: if entry.sys_item_id == crate::f6_dropthetem::DTT_CD_SYS_ID {
                                format!("kr-sysitem-{}", entry.sys_item_id)
                            } else {
                                format!("kr-item-{}", entry.sys_item_id)
                            },
                            grant,
                            quantity: entry.qty.max(1),
                        }],
                        0,
                        &idem_key,
                        now_utc,
                    ) {
                        Ok(receipt) => {
                            let _ = store.f6_daily_increment_progress(
                                player_id,
                                &["ShopPurchase"],
                                1,
                                now_utc,
                            );
                            if usize::from(slot_idx) < 10 {
                                state.tlshop_sold_mask |= 1u16 << usize::from(slot_idx);
                            }
                            let updated_board =
                                build_board(state.tlshop_rotation, state.tlshop_sold_mask);
                            out.push(C4Delivery::packet(
                                player_id,
                                612,
                                encode_tlshop_buy_612_tag1(
                                    tab_idx,
                                    0,
                                    entry.tl_item_key,
                                    &[(entry.sys_item_id, entry.qty, entry.duration_days)],
                                )?,
                            ));
                            out.push(C4Delivery::packet(
                                player_id,
                                612,
                                encode_tlshop_board_612_tag8(
                                    tab_idx,
                                    state.tlshop_refresh_sn,
                                    state.tlshop_remain_refresh,
                                    &updated_board,
                                )?,
                            ));
                            let wire_bal = wire_lucci_u32(receipt.profile.lucci)?;
                            out.push(C4Delivery::packet(player_id, 135, lucci135(0, wire_bal)?));
                            return Ok(out);
                        }
                        Err(_) => {
                            out.push(C4Delivery::packet(
                                player_id,
                                612,
                                encode_tlshop_buy_612_tag1(tab_idx, 1, entry.tl_item_key, &[])?,
                            ));
                            return Ok(out);
                        }
                    }
                }

                let (lucci_cost, cash_cost) = if entry.currency == 1 {
                    (0u64, u64::from(entry.sale_price))
                } else {
                    (u64::from(entry.sale_price), 0u64)
                };
                match store.purchase_native_lucci_cart(
                    player_id,
                    &[crate::accounts::NativeCartLine {
                        rental_days: 0,
                        item_key: entry.sys_item_id,
                        bundle_quantity: entry.qty.max(1),
                        lucci_cost,
                        cash_cost,
                    }],
                    &idem_key,
                    now_utc,
                ) {
                    Ok(receipt) => {
                        if usize::from(slot_idx) < 10 {
                            state.tlshop_sold_mask |= 1u16 << usize::from(slot_idx);
                        }
                        let updated_board =
                            build_board(state.tlshop_rotation, state.tlshop_sold_mask);
                        out.push(C4Delivery::packet(
                            player_id,
                            612,
                            encode_tlshop_buy_612_tag1(
                                tab_idx,
                                0,
                                entry.tl_item_key,
                                &[(entry.sys_item_id, entry.qty, entry.duration_days)],
                            )?,
                        ));
                        out.push(C4Delivery::packet(
                            player_id,
                            612,
                            encode_tlshop_board_612_tag8(
                                tab_idx,
                                state.tlshop_refresh_sn,
                                state.tlshop_remain_refresh,
                                &updated_board,
                            )?,
                        ));
                        if entry.currency == 1 {
                            let wire_cash = wire_cash_u32(receipt.cash_balance)?;
                            out.push(C4Delivery::packet(
                                player_id,
                                CASH_SYNC_S2C_OPCODE,
                                cash18(0, wire_cash)?,
                            ));
                        } else {
                            let wire_bal = wire_lucci_u32(receipt.profile.lucci)?;
                            out.push(C4Delivery::packet(player_id, 135, lucci135(0, wire_bal)?));
                        }
                    }
                    Err(_) => {
                        out.push(C4Delivery::packet(
                            player_id,
                            612,
                            encode_tlshop_buy_612_tag1(tab_idx, 1, entry.tl_item_key, &[])?,
                        ));
                    }
                }
            }
            _ => {}
        }
        Ok(out)
    }

    fn handle_magic_market(
        &mut self,
        store: &mut Store,
        player_id: i64,
        body: &[u8],
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        self.magic_market.handle(store, player_id, body, now_utc)
    }

    fn handle_magic_book(
        &mut self,
        player_id: i64,
        opcode: u32,
        body: &[u8],
    ) -> io::Result<Vec<C4Delivery>> {
        let _ = SeasonalRequest::decode(opcode, body)?;
        let listings = vec![
            MagicBookListingEntry {
                book_id: 1,
                sys_item_id: 151348,
                price: 500,
                seller_or_title: b"Sach phep co ban".to_vec(),
                qty: 1,
                grade: 1,
                remain_sec: 3600,
                flag: 0,
            },
            MagicBookListingEntry {
                book_id: 2,
                sys_item_id: 151350,
                price: 1000,
                seller_or_title: b"Sach phep cau ca".to_vec(),
                qty: 20,
                grade: 2,
                remain_sec: 3600,
                flag: 0,
            },
        ];
        match opcode {
            576 => Ok(vec![
                C4Delivery::packet(player_id, 450, encode_magic_book_open_450()?),
                C4Delivery::packet(player_id, 451, encode_magic_book_listings_451(&listings)?),
            ]),
            607 => Ok(vec![C4Delivery::packet(
                player_id,
                451,
                encode_magic_book_listings_451(&listings)?,
            )]),
            608 => Ok(vec![C4Delivery::packet(
                player_id,
                454,
                encode_magic_book_rewards_454(&[(151350, 5, b"MagicBook")])?,
            )]),
            _ => Ok(Vec::new()),
        }
    }
}

const WDA_MOUNT_KEY: u32 = 0x05B2_01FC;

const CAPASS_UIDATA_LUA: &[u8] = br#"NumberData = {}
StringData = {}

function Init()
  return 0
end

function InitMain()
  StringData["CloseBtn_Path"] = "CAMission/BT_Close"
  NumberData["CloseBtn_PosX"] = 752
  NumberData["CloseBtn_PosY"] = 14
  StringData["DontShowBox_Path"] = "CustomMap/PopupTheme_CheckBox"
  NumberData["DontShowBox_PosX"] = 735
  NumberData["DontShowBox_PosY"] = 17
  StringData["MissionBtn_Path"] = "CAPass/CAPassQuestBtn"
  NumberData["MissionBtn_PosX"] = 48
  NumberData["MissionBtn_PosY"] = 104
  StringData["CAPassJPGBack0_Path"] = "CAPass/CAPassHome_Back"
  StringData["CAPassJPGBack1_Path"] = "CAPass/CAPassPointShop_back"
  StringData["CAPassJPGBack2_Path"] = "CAPass/CAPassQuest_Back"
  StringData["CAPassJPGBack3_Path"] = "CAPass/CAPassShop_Back"
  for i = 0, 3 do
    StringData["CAPassCategory" .. i .. "_Path"] = "CAMission/BT_Tap"
    NumberData["CAPassCategory" .. i .. "_PosX"] = 48 + i * 108
    NumberData["CAPassCategory" .. i .. "_PosY"] = 58
    if i == 0 then
      NumberData["CAPassCategory" .. i .. "_visible"] = 0
    else
      NumberData["CAPassCategory" .. i .. "_visible"] = 1
    end
  end
  return 0
end

function InitHome()
  StringData["GameStartBtn_Path"] = "CAPass/CAPassQuestBtn"
  NumberData["GameStartBtn_PosX"] = 330
  NumberData["GameStartBtn_PosY"] = 520
  NumberData["GameStartBtn_Visible"] = 1
  NumberData["CAPassHome_EffectObjectValid"] = 0
  StringData["CAPassHome_EffectObjectName"] = ""
  NumberData["CAPassHome_EffectObjectPosX"] = 0
  NumberData["CAPassHome_EffectObjectPosY"] = 0
  NumberData["CAPassHome_EffectObjectDoNotRefeat"] = 0
  return 0
end

function InitPointShop()
  NumberData["PointShopWindowPosX"] = 222
  NumberData["PointShopWindowPosY"] = 226
  NumberData["PointShopWindowWidth"] = 530
  NumberData["PointShopWindowHeight"] = 335
  NumberData["PointShopItemBasePoint"] = 100
  StringData["PassBuyBtn_Path"] = "CAMission/CAPassPlus"
  NumberData["PassBuyBtn_PosX"] = 56
  NumberData["PassBuyBtn_PosY"] = 392
  NumberData["ShortCutItemCount"] = 0
  NumberData["PointProgressBarCount"] = 0
  StringData["PointProgressBar_Path"] = "CAMission/Img_Gauge"
  NumberData["PointProgressBar_PosX"] = 236
  NumberData["PointProgressBar_PosY"] = 234
  NumberData["PointProgressBar_MoveSpped"] = 4
  NumberData["PointProgressBar_EditWidth"] = 480
  StringData["PointScore_Path"] = "CustomMap/PageNum"
  NumberData["PointScore_PosX"] = 128
  NumberData["PointScore_PosY"] = 342
  NumberData["PointScore_GapPosX"] = 12
  StringData["UserPointImg_Path"] = "CustomMap/PageNum"
  NumberData["UserPointImg_PosX"] = 128
  NumberData["UserPointImg_PosY"] = 342
  NumberData["UserPointImg_GapPosX"] = 12
  StringData["PointGauge_Path"] = "CAMission/Img_Gauge"
  NumberData["PointGauge_PosX"] = 240
  NumberData["PointGauge_PosY"] = 374
  NumberData["PointGauge_10ptWidth_1"] = 10
  NumberData["PointGauge_10ptWidth_2"] = 10
  NumberData["PointGauge_GapPosX"] = 96
  StringData["PointItemBackTopImg_Path"] = "MagicMarket/Dlg_MMResolution_Result_itembg"
  StringData["PointItemBackBottomImg_Path"] = "MagicMarket/Dlg_MMResolution_Result_itembg"
  StringData["PointItemPeriodImg_Path"] = "Item/CAPassPoint"
  NumberData["PointItemBackImgTop_X"] = 244
  NumberData["PointItemBackImgTop_Y"] = 250
  NumberData["PointItemBackImgBottom_X"] = 244
  NumberData["PointItemBackImgBottom_Y"] = 410
  NumberData["PointItemBackImg_GapX"] = 96
  NumberData["PointItemImgTop_GapX"] = 14
  NumberData["PointItemImgTop_GapY"] = 14
  NumberData["PointItemImgBottom_GapX"] = 14
  NumberData["PointItemImgBottom_GapY"] = 14
  StringData["PointItemGetBackTopImg_Path"] = "CAMission/BT_GetItem"
  StringData["PointItemGetBackBottomImg_Path"] = "CAMission/BT_GetItem"
  NumberData["PointItemGetBtnTop_GapX"] = 8
  NumberData["PointItemGetBtnTop_GapY"] = 68
  NumberData["PointItemGetBtnBottom_GapX"] = 8
  NumberData["PointItemGetBtnBottom_GapY"] = 68
  StringData["PointItemTooltip_Path"] = "Etc/TLShop_Tooltip"
  NumberData["PointItemToolTip_ItemName_PosX"] = 14
  NumberData["PointItemToolTip_ItemName_PosY"] = 12
  NumberData["PointItemToolTip_ItemName_Color"] = 16777215
  NumberData["PointItemToolTip_ItemInfo_PosX"] = 14
  NumberData["PointItemToolTip_ItemInfo_PosY"] = 36
  NumberData["PointItemToolTip_ItemInfo_Color"] = 14540253
  NumberData["PointItemToolTip_Item_PosX"] = 14
  NumberData["PointItemToolTip_Item_PosY"] = 14
  NumberData["PointItemScrollRectPosX"] = 240
  NumberData["PointItemScrollRectPosY"] = 544
  NumberData["PointItemScrollRectWidth"] = 492
  NumberData["PointItemScrollRectHeight"] = 14
  StringData["PointItemScrollBall_Path"] = "CAMission/Scroll_Ball"
  StringData["PointItemScrollUp_Path"] = "CAMission/ScrollUp"
  StringData["PointItemScrollDown_Path"] = "CAMission/ScrollDown"
  return 0
end

function InitQuest()
  NumberData["CAPassQuest_BackPosX"] = 0
  NumberData["CAPassQuest_BackPosY"] = 0
  NumberData["CAPassQuest_ListPosX"] = 230
  NumberData["CAPassQuest_ListPosY"] = 235
  NumberData["CAPassQuest_ListGapPos"] = 48
  StringData["PassBuyBtn_Path"] = "CAMission/CAPassPlus"
  NumberData["PassBuyBtn_PosX"] = 56
  NumberData["PassBuyBtn_PosY"] = 392
  StringData["CAPassQuest_SmallPoint_Path"] = "CustomMap/PageNum"
  NumberData["CAPassQuest_SmallPoint_PosX"] = 80
  NumberData["CAPassQuest_SmallPoint_PosY"] = 152
  NumberData["CAPassQuest_SmallPoint_GapPosX"] = 10
  StringData["CAPassQuest_BigPoint_Path"] = "CustomMap/PageNum"
  NumberData["CAPassQuest_BigPoint_PosX"] = 80
  NumberData["CAPassQuest_BigPoint_PosY"] = 152
  NumberData["CAPassQuest_BigPoint_GapPosX"] = 12
  StringData["CAPassQuest_Gauge_Path"] = "CAMission/Img_Gauge"
  NumberData["CAPassQuest_Gauge_PosX"] = 230
  NumberData["CAPassQuest_Gauge_PosY"] = 160
  NumberData["CAPassQuest_Gauge_Width"] = 480
  NumberData["CAPassQuest_MAXPoint"] = 1000
  NumberData["CAPassQuest_GaugeItem_StartPosX"] = 230
  StringData["CAPassQuest_GaugeItem_Top_Path"] = "Item/CAPassFree"
  StringData["CAPassQuest_GaugeItem_Bottom_Path"] = "Item/CAPassPlus"
  NumberData["CAPassQuest_CoinItemSN"] = 151350
  NumberData["CAPassQuest_GaugeItem_Count"] = 0
  StringData["CAPassQuest_TooltipRect_Path"] = "Etc/TLShop_Tooltip"
  StringData["PointItemTooltip_Path"] = "Etc/TLShop_Tooltip"
  return 0
end

function InitShop()
  StringData["ShopItem_TooltipImg_Path"] = "Etc/TLShop_Tooltip"
  NumberData["ShopItem_SlotBack_Width"] = 110
  NumberData["ShopItem_SlotBack_Height"] = 140
  NumberData["ShopItem_ItemIcon_PosX"] = 20
  NumberData["ShopItem_ItemIcon_PosY"] = 20
  StringData["ShopItem_ItemBuyLimit_Path"] = "CustomMap/PageNum"
  NumberData["ShopItem_ItemBuyLimit_GapPosX"] = 10
  StringData["ShopItem_PeriodImg_Path"] = "Item/CAPassCoin"
  StringData["ShopItem_ItemCheck_Path"] = "CustomMap/PopupTheme_CheckBox"
  StringData["ShopItem_Title_Path"] = "CAMission/CAPass"
  StringData["UserPointImg_Path"] = "CustomMap/PageNum"
  NumberData["UserPointImg_GapPosX"] = 10
  StringData["ShopItem_LucciNum_Path"] = "CustomMap/PageNum"
  NumberData["ShopItem_LucciNum_GapPosX"] = 10
  StringData["ShopItem_PageNumber_path"] = "CustomMap/PageNum"
  NumberData["ShopItem_PageNumber_GapPosX"] = 10
  StringData["ShopItem_Next_Path"] = "CAMission/ScrollDown"
  StringData["ShopItem_Prev_Path"] = "CAMission/ScrollUp"
  StringData["ShopItem_ItemBuy_Path"] = "CAMission/BT_GetItem"
  return 0
end

function InitShopBuy()
  StringData["ShopBuy_Dlg_Path"] = "CAMission/Img_PopUp"
  StringData["ShopBuy_BtCancel_Path"] = "CAMission/BT_Close"
  StringData["ShopBuy_BtBuy_Path"] = "CAMission/BT_GetItem"
  StringData["ShopBuy_LevelBack_Path"] = "CAMission/Img_Cover"
  return 0
end

function InitShopBuyReward()
  StringData["ShopBuyReward_Dlg_Path"] = "CAMission/Img_PopUp"
  StringData["ShopBuyReward_BtOk_Path"] = "CAMission/BT_GetItem"
  return 0
end
"#;

const CAPASS_GAMESTART_LUA: &[u8] = br#"NumberData = {}
StringData = {}

function Init()
  StringData["BackImg"] = "CAMission/Img_PopUp"
  NumberData["BackPosX"] = 250
  NumberData["BackPosY"] = 180
  NumberData["Start_BtnCount"] = 0
  return 0
end
"#;

pub const ATTENDANCE_KING_LUA: &[u8] = br#"NumberData = {}
StringData = {}

function OnShowQuest()
  NumberData.IsSystemQuest = 1
  StringData.QuestName = "\199\157i\210zm danh 7 ng\199ly"

  NumberData.Back_Visible = 1
  StringData.Back_Path = "Quest/Event_2006_07_01"

  NumberData.QuestBtn_Visible = 1
  StringData.QuestBtn_Path = "Quest/Event_2006_07_01_List"

  local stamped = NumberData.Log1 or 0
  if stamped < 0 then stamped = 0 end
  if stamped > 7 then stamped = 7 end

  NumberData.DoneBtn_Count = 1
  NumberData.DoneBtn00_Visible = 0
  StringData.DoneBtn00_Path = "Quest/Event_2006_07_01_Bt02"
  NumberData.DoneBtn00_PosX = 229
  NumberData.DoneBtn00_PosY = 310
  if stamped < 7 then
    NumberData.DoneBtn00_Visible = 1
  end

  NumberData.Img_Count = 5
  NumberData.Img00_Frame = 0
  NumberData.Img00_PosX = 46
  NumberData.Img00_PosY = 234

  StringData.Img01_Path = "Quest/Event_2006_07_01_Bar01"
  NumberData.Img01_Frame = 0
  NumberData.Img01_PosX = 46
  NumberData.Img01_PosY = 301

  StringData.Img02_Path = "Quest/Event_2006_07_01_Count"
  NumberData.Img02_Frame = 0
  NumberData.Img02_PosX = 151
  NumberData.Img02_PosY = 249

  StringData.Img03_Path = "Quest/Event_2006_07_01_Count"
  NumberData.Img03_Frame = stamped
  NumberData.Img03_PosX = 182
  NumberData.Img03_PosY = 249

  StringData.Img04_Path = "Quest/Event_2006_07_01_Item"
  NumberData.Img04_Frame = 1
  NumberData.Img04_PosX = 160
  NumberData.Img04_PosY = 311

  NumberData.Msg_Count = 4
  NumberData.Msg00_Style = 0
  NumberData.Msg00_TextColor = 6750208
  NumberData.Msg00_OutlineColor = 0
  NumberData.Msg00_PosX = 144
  NumberData.Msg00_PosY = 169
  StringData.Msg00_Content = "S\211N ki\210\132n \199\157i\210zm danh h\199lng ng\199ly!"

  NumberData.Msg01_Style = 0
  NumberData.Msg01_TextColor = 6750208
  NumberData.Msg01_OutlineColor = 0
  NumberData.Msg01_PosX = 144
  NumberData.Msg01_PosY = 185
  StringData.Msg01_Content = "S\210\142 ng\199ly \169\162\199o \169\162i\210zm danh: " .. stamped .. " / 7 ng\199ly"

  NumberData.Msg02_Style = 0
  NumberData.Msg02_TextColor = 6750208
  NumberData.Msg02_OutlineColor = 0
  NumberData.Msg02_PosX = 144
  NumberData.Msg02_PosY = 201
  if stamped > 0 then
    StringData.Msg02_Content = "\199\157\199o \169\162i\210zm danh h\199\132m nay th\199lnh c\199\132ng!"
  else
    StringData.Msg02_Content = "Nh\210Vn n\199\136t d\201\131\210\152i \169\162\210z \169\162i\210zm danh nh\210dn qu\199l!"
  end

  NumberData.Msg03_Style = 0
  NumberData.Msg03_TextColor = 16765303
  NumberData.Msg03_OutlineColor = 0
  NumberData.Msg03_PosX = 59
  NumberData.Msg03_PosY = 339
  StringData.Msg03_Content = "+1,000 V\199lng"
  return 0
end

function OnNaviButtonClicked()
  return 0
end
"#;

pub const ATTENDANCE_KING_LUA_EN: &[u8] = br#"NumberData = {}
StringData = {}

function OnShowQuest()
  NumberData.IsSystemQuest = 1
  StringData.QuestName = "7-Day Check-In"

  NumberData.Back_Visible = 1
  StringData.Back_Path = "Quest/Event_2006_07_01"

  NumberData.QuestBtn_Visible = 1
  StringData.QuestBtn_Path = "Quest/Event_2006_07_01_List"

  local stamped = NumberData.Log1 or 0
  if stamped < 0 then stamped = 0 end
  if stamped > 7 then stamped = 7 end

  NumberData.DoneBtn_Count = 1
  NumberData.DoneBtn00_Visible = 0
  StringData.DoneBtn00_Path = "Quest/Event_2006_07_01_Bt02"
  NumberData.DoneBtn00_PosX = 229
  NumberData.DoneBtn00_PosY = 310
  if stamped < 7 then
    NumberData.DoneBtn00_Visible = 1
  end

  NumberData.Img_Count = 5
  NumberData.Img00_Frame = 0
  NumberData.Img00_PosX = 46
  NumberData.Img00_PosY = 234

  StringData.Img01_Path = "Quest/Event_2006_07_01_Bar01"
  NumberData.Img01_Frame = 0
  NumberData.Img01_PosX = 46
  NumberData.Img01_PosY = 301

  StringData.Img02_Path = "Quest/Event_2006_07_01_Count"
  NumberData.Img02_Frame = 0
  NumberData.Img02_PosX = 151
  NumberData.Img02_PosY = 249

  StringData.Img03_Path = "Quest/Event_2006_07_01_Count"
  NumberData.Img03_Frame = stamped
  NumberData.Img03_PosX = 182
  NumberData.Img03_PosY = 249

  StringData.Img04_Path = "Quest/Event_2006_07_01_Item"
  NumberData.Img04_Frame = 1
  NumberData.Img04_PosX = 160
  NumberData.Img04_PosY = 311

  NumberData.Msg_Count = 4
  NumberData.Msg00_Style = 0
  NumberData.Msg00_TextColor = 6750208
  NumberData.Msg00_OutlineColor = 0
  NumberData.Msg00_PosX = 144
  NumberData.Msg00_PosY = 169
  StringData.Msg00_Content = "Daily Check-In Event!"

  NumberData.Msg01_Style = 0
  NumberData.Msg01_TextColor = 6750208
  NumberData.Msg01_OutlineColor = 0
  NumberData.Msg01_PosX = 144
  NumberData.Msg01_PosY = 185
  StringData.Msg01_Content = "Days checked in: " .. stamped .. " / 7"

  NumberData.Msg02_Style = 0
  NumberData.Msg02_TextColor = 6750208
  NumberData.Msg02_OutlineColor = 0
  NumberData.Msg02_PosX = 144
  NumberData.Msg02_PosY = 201
  if stamped > 0 then
    StringData.Msg02_Content = "Checked in for today!"
  else
    StringData.Msg02_Content = "Click below to claim your reward!"
  end

  NumberData.Msg03_Style = 0
  NumberData.Msg03_TextColor = 16765303
  NumberData.Msg03_OutlineColor = 0
  NumberData.Msg03_PosX = 59
  NumberData.Msg03_PosY = 339
  StringData.Msg03_Content = "+1,000 Lucci"
  return 0
end

function OnNaviButtonClicked()
  return 0
end
"#;

fn adler32_with_seed(seed: u32, data: &[u8]) -> u32 {
    let mut s1 = seed & 0xFFFF;
    let mut s2 = (seed >> 16) & 0xFFFF;
    for &b in data {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    (s2 << 16) | s1
}

fn zlib_stored_stream(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + 32);
    out.extend_from_slice(&[0x78, 0x01]);
    if raw.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    } else {
        let chunks: Vec<&[u8]> = raw.chunks(65_535).collect();
        for (idx, chunk) in chunks.iter().enumerate() {
            let is_last = idx + 1 == chunks.len();
            out.push(u8::from(is_last));
            let len = chunk.len() as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    out.extend_from_slice(&adler32_with_seed(1, raw).to_be_bytes());
    out
}

fn encrypt_wda_idx(plain: &[u8], mount_key: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(plain.len());
    let word_count = plain.len() / 4;
    let mut prev_plain = mount_key;
    for i in 0..word_count {
        let word = u32::from_le_bytes(plain[i * 4..i * 4 + 4].try_into().expect("4B"));
        let enc = word ^ prev_plain;
        out.extend_from_slice(&enc.to_le_bytes());
        prev_plain = word;
    }
    for (j, &b) in plain[word_count * 4..].iter().enumerate() {
        let mask = ((prev_plain >> (j * 8)) & 0xFF) as u8;
        out.push(b ^ mask);
    }
    out
}

fn build_single_script_wda_pak(names: &[&[u8]], script_body: &[u8]) -> Vec<u8> {
    let mut idx_plain = Vec::with_capacity(128);
    idx_plain.extend_from_slice(&0u32.to_le_bytes());
    idx_plain.extend_from_slice(&0x0Fu32.to_le_bytes());
    idx_plain.extend_from_slice(&(names.len() as u32).to_le_bytes());
    let size = script_body.len() as u32;
    for name in names {
        idx_plain.extend_from_slice(&(name.len() as u32).to_le_bytes());
        idx_plain.extend_from_slice(name);
        idx_plain.extend_from_slice(&0u32.to_le_bytes());
        idx_plain.extend_from_slice(&size.to_le_bytes());
        idx_plain.extend_from_slice(&0u32.to_le_bytes());
        idx_plain.extend_from_slice(&0u32.to_le_bytes());
    }
    let idx_enc = encrypt_wda_idx(&idx_plain, WDA_MOUNT_KEY);
    let z_idx = zlib_stored_stream(&idx_enc);
    let z_idd = zlib_stored_stream(script_body);

    let mut pak = Vec::with_capacity(8 + 16 + z_idx.len() + z_idd.len());
    pak.extend_from_slice(b"PACK0001");
    pak.extend_from_slice(&(z_idx.len() as u32).to_le_bytes());
    pak.extend_from_slice(&(idx_enc.len() as u32).to_le_bytes());
    pak.extend_from_slice(&z_idx);
    pak.extend_from_slice(&(z_idd.len() as u32).to_le_bytes());
    pak.extend_from_slice(&(script_body.len() as u32).to_le_bytes());
    pak.extend_from_slice(&z_idd);
    pak
}

/// Upgrades the 15-byte KR `00967` `0x69` bootstrap frame (`0x013AEFE0`) to
/// advertise `wda_url` (`has_wda = 1` -> `CWDAAgent::SetURL` at `0x013AF0CC`),
/// while leaving synthetic unit-test buffers (`hello[0] != 0x69`) untouched.
pub fn build_wda_bootstrap_hello(base_hello: &[u8], wda_url: &str) -> Vec<u8> {
    let url_bytes = wda_url.as_bytes();
    if base_hello.len() != 15
        || base_hello[0] != 0x69
        || base_hello[1..3] != [0x00, 0x0C]
        || base_hello[14] != 0x00
        || url_bytes.is_empty()
        || url_bytes.len() > 256
    {
        return base_hello.to_vec();
    }
    let body_len = 11 + 1 + 1 + 2 + url_bytes.len() + 4 + 1;
    let mut out = Vec::with_capacity(3 + body_len);
    out.push(0x69);
    out.extend_from_slice(&(body_len as u16).to_be_bytes());
    out.extend_from_slice(&base_hello[3..14]);
    out.push(1);
    out.push(0);
    out.extend_from_slice(&(url_bytes.len() as u16).to_be_bytes());
    out.extend_from_slice(url_bytes);
    out.extend_from_slice(&1u32.to_be_bytes());
    out.push(0);
    out
}

/// Builds a valid empty `ssi1` `wda.lst` (`0x013B6FE0 -> 0x014EA7C0` with `0x00405E70` seed-0 Adler-32).
pub fn build_wda_lst_bytes() -> Vec<u8> {
    let stream = [0x18u8, 5, 0, 0, 0, 0, 0, 0, 0, 0];
    let checksum = adler32_with_seed(0, &stream);
    let mut out = Vec::with_capacity(8 + stream.len());
    out.extend_from_slice(b"ssi1");
    out.extend_from_slice(&checksum.to_le_bytes());
    out.extend_from_slice(&stream);
    out
}

/// Builds `CAPassUIData.pak` (`PACK0001`, mounted with `0x05B201FC` at `0x013B6BF9`).
pub fn build_capass_uidata_pak_bytes() -> Vec<u8> {
    build_single_script_wda_pak(
        &[
            b"Quest/cCAPassUIData",
            b"Quest/cCAPassUIData.luc",
            b"Quest/cCAPassUIData.lua",
        ],
        CAPASS_UIDATA_LUA,
    )
}

/// Builds `CAPassGameStart.pak` (`PACK0001`, requested alongside `CAPassUIData.luc` in `CCAPassMgr::Init` `0x0095861D`).
pub fn build_capass_gamestart_pak_bytes() -> Vec<u8> {
    build_single_script_wda_pak(
        &[
            b"Quest/cCAPassGameStart",
            b"Quest/cCAPassGameStart.luc",
            b"Quest/cCAPassGameStart.lua",
        ],
        CAPASS_GAMESTART_LUA,
    )
}

/// Builds `AttendanceKing.pak` (`PACK0001`, mounted via `CWDAAgent` for `AttendanceKing.luc`).
pub fn build_attendance_king_pak_bytes(english: bool) -> Vec<u8> {
    build_single_script_wda_pak(
        &[
            b"Quest/cAttendanceKing",
            b"Quest/cAttendanceKing.luc",
            b"Quest/cAttendanceKing.lua",
        ],
        if english {
            ATTENDANCE_KING_LUA_EN
        } else {
            ATTENDANCE_KING_LUA
        },
    )
}

/// Valid 1-entry dummy `PACK0001` `.pak` (`version = 0x0F`) so optional cosmetic `.pak`
/// requests unpack cleanly without leaving `-1` handles in `CWDAAgent::BatchProcess`.
pub fn build_empty_wda_pak_bytes() -> Vec<u8> {
    build_single_script_wda_pak(&[b"_empty"], b"--\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        accounts::Admin, f6_event_dispatcher::F6EventDispatcher, f6_policy::F6EventPolicy,
    };
    use kr_wire::{
        Width,
        kr00967::{
            custom_map::encode_smart_stream_18_raw,
            decode_lucci135,
            f6_events::{SeasonalBuffer, SeasonalBufferRoute},
        },
        write_uint,
    };
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    const NOW: i64 = 1_798_761_600;
    static NEXT_DIR: AtomicU64 = AtomicU64::new(1);

    fn temp_store() -> (PathBuf, Store, i64, i64) {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("f6-live-events-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&dir).expect("dir");
        let mut store = Store::open(&dir.join("accounts.sqlite")).expect("store");
        let admin = Admin {
            actor: "test",
            reason: "f6-live",
        };
        let player = store
            .create_account(
                &admin,
                "liveuser",
                "LiveUser",
                b"test-only-password",
                Some(NOW),
            )
            .expect("create account");
        let seeded = store
            .admin_grant_lucci(&admin, player.player_id, 10_000, "seed-lucci", Some(NOW))
            .expect("seed lucci");
        (dir, store, player.player_id, seeded.profile.lucci)
    }

    #[test]
    fn full_game_policy_validates_and_live_events_grant_and_debit_lucci() {
        let _serial = crate::accounts::TEST_SERIAL.lock().unwrap();
        let (dir, mut store, player_id, lucci_before) = temp_store();
        let policy = F6EventPolicy::full_game_default();
        let _dispatcher = F6EventDispatcher::new(&store, policy).expect("dispatcher init");

        let mut engine = F6LiveEventsEngine::default();
        let enter = engine.lobby_enter_packets(player_id).expect("lobby enter");
        assert_eq!(
            enter.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![719]
        );

        // 1. Quest: accept (`46`) on 102 -> `276, 274`; claim (`764`) on 101 grants +2500 Lucci & emits `276, 674, 135`.
        let mut accept_body = write_uint(0, Width::U8).unwrap();
        accept_body.extend(write_uint(102, Width::U32).unwrap());
        let accept_out = engine
            .dispatch(&mut store, player_id, 46, &accept_body, NOW)
            .expect("quest accept");
        assert_eq!(
            accept_out.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![276, 274]
        );

        let mut claim_body = write_uint(0, Width::U8).unwrap();
        claim_body.extend(write_uint(101, Width::U32).unwrap());
        claim_body.extend(write_uint(0, Width::U32).unwrap());
        let claim_out = engine
            .dispatch(&mut store, player_id, 764, &claim_body, NOW)
            .expect("quest claim");
        assert_eq!(
            claim_out.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![276, 274, 674, 135]
        );
        let after_quest = i64::from(decode_lucci135(&claim_out[3].body).unwrap().1);
        assert_eq!(after_quest, lucci_before + 2_500);

        // 2. Attendance: background poll `[1, 0, 0]` (`5b5a5a`) returns `712, 713` without granting;
        // `[1, 0, 1]` (`5b5a5b`, `0x00CF9080` `CQuestInner` + Day 1 stamp) syncs `277, 273` + `712, 713, 135`.
        let poll_out = engine
            .dispatch(&mut store, player_id, 549, &[0x5b, 0x5a, 0x5a], NOW)
            .expect("attendance poll");
        assert_eq!(
            poll_out.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![712, 713]
        );
        let stamp_out = engine
            .dispatch(&mut store, player_id, 549, &[0x5b, 0x5a, 0x5b], NOW)
            .expect("attendance stamp");
        assert_eq!(
            stamp_out.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![277, 273, 712, 713, 135]
        );
        let after_att = i64::from(decode_lucci135(&stamp_out[4].body).unwrap().1);
        assert_eq!(after_att, after_quest + 1_000);

        // 3. CA Pass: open (`tag 0` -> `4 x 661`) + claim (`tag 2` `[0, 1u32]` -> `661, 135`).
        let cap_open = SeasonalBuffer {
            tag: 0,
            payload: encode_smart_stream_18_raw(&[0]).unwrap(),
        }
        .encode(SeasonalBufferRoute::CAPassRequest)
        .unwrap();
        let cap_open_out = engine
            .dispatch(&mut store, player_id, 668, &cap_open, NOW)
            .expect("capass open");
        assert_eq!(cap_open_out.len(), 4);
        assert!(cap_open_out.iter().all(|p| p.opcode == 661));

        let mut claim_inner = vec![0u8];
        claim_inner.extend_from_slice(&1u32.to_le_bytes());
        let cap_claim = SeasonalBuffer {
            tag: 2,
            payload: encode_smart_stream_18_raw(&claim_inner).unwrap(),
        }
        .encode(SeasonalBufferRoute::CAPassRequest)
        .unwrap();
        let cap_claim_out = engine
            .dispatch(&mut store, player_id, 668, &cap_claim, NOW)
            .expect("capass claim");
        assert_eq!(
            cap_claim_out.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![661, 135]
        );
        let after_cap = i64::from(decode_lucci135(&cap_claim_out[1].body).unwrap().1);
        assert_eq!(after_cap, after_att + 1_500);

        // 4. TLShop (`594`): open (`tag 0` -> `tag 7, tag 0, tag 6` in order!) + buy (`tag 1` debits 100 Lucci!).
        let tl_open = TlShopFrame {
            tag: 0,
            inner: vec![0],
        }
        .encode()
        .unwrap();
        let tl_open_out = engine
            .dispatch(&mut store, player_id, 594, &tl_open, NOW)
            .expect("tlshop open");
        let tl_tags: Vec<u8> = tl_open_out
            .iter()
            .map(|p| TlShopFrame::decode(&p.body).unwrap().tag)
            .collect();
        assert_eq!(tl_tags, vec![6, 8, 8, 0, 6, 8, 7]);

        let mut buy_inner = vec![0u8];
        buy_inner.extend_from_slice(&1u32.to_le_bytes());
        let tl_buy = TlShopFrame {
            tag: 1,
            inner: buy_inner,
        }
        .encode()
        .unwrap();
        let tl_buy_out = engine
            .dispatch(&mut store, player_id, 594, &tl_buy, NOW)
            .expect("tlshop buy");
        assert_eq!(
            tl_buy_out.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![612, 612, 135]
        );
        let after_tl = i64::from(decode_lucci135(&tl_buy_out[2].body).unwrap().1);
        assert_eq!(after_tl, after_cap - 100);

        // 5. DropTheTem (`595 -> 613`), MagicMarket (`667 -> 672`), MagicBook (`576 -> 450, 451`).
        let dtt_req = TlShopFrame {
            tag: 0,
            inner: vec![0],
        }
        .encode()
        .unwrap();
        let dtt_out = engine
            .dispatch(&mut store, player_id, 595, &dtt_req, NOW)
            .expect("dropthetem");
        assert_eq!(dtt_out.len(), 3);
        assert!(dtt_out.iter().all(|p| p.opcode == 613));

        let mm_open = SeasonalBuffer {
            tag: 0,
            payload: encode_smart_stream_18_raw(&[0]).unwrap(),
        }
        .encode(SeasonalBufferRoute::MagicMarketRequest)
        .unwrap();
        let mm_out = engine
            .dispatch(&mut store, player_id, 667, &mm_open, NOW)
            .expect("magic market");
        assert_eq!(mm_out.len(), 9);
        assert!(mm_out.iter().all(|p| p.opcode == 672));

        let mut mb_open = write_uint(0, Width::U8).unwrap();
        mb_open.extend(write_uint(0, Width::U8).unwrap());
        let mb_out = engine
            .dispatch(&mut store, player_id, 576, &mb_open, NOW)
            .expect("magic book");
        assert_eq!(
            mb_out.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![450, 451]
        );

        // 6. `CRPGQuestDlg::OnCreate` (`C->S 512` `[i8(7), i8(0), i16(0), i8(1), i8(0)]`) & `CDailyMissionMgr` (`C->S 759`).
        let mut q512 = write_uint(7, Width::U8).unwrap();
        q512.extend(write_uint(0, Width::U8).unwrap());
        q512.extend(write_uint(0, Width::U16).unwrap());
        q512.extend(write_uint(1, Width::U8).unwrap());
        q512.extend(write_uint(0, Width::U8).unwrap());
        let q512_out = engine
            .dispatch(&mut store, player_id, 512, &q512, NOW)
            .expect("quest dlg open 512");
        assert_eq!(
            q512_out.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![277, 273]
        );

        let mut dm759 = write_uint(0, Width::U16).unwrap();
        dm759.extend(write_uint(0, Width::U8).unwrap());
        let dm759_out = engine
            .dispatch(&mut store, player_id, 759, &dm759, NOW)
            .expect("daily mission 759");
        assert_eq!(
            dm759_out.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![712, 712, 713]
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn wda_bootstrap_and_capass_pak_roundtrip() {
        let synthetic = [0u8; 15];
        assert_eq!(
            build_wda_bootstrap_hello(&synthetic, "http://10.77.0.1:41992/"),
            synthetic
        );

        let real_base = [
            0x69u8, 0x00, 0x0C, 0x00, 0x00, 0x00, 0x03, 0xC7, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            0x00,
        ];
        let url = "http://10.77.0.1:41992/";
        let upgraded = build_wda_bootstrap_hello(&real_base, url);
        assert_eq!(upgraded[0], 0x69);
        let body_len = usize::from(u16::from_be_bytes([upgraded[1], upgraded[2]]));
        assert_eq!(3 + body_len, upgraded.len());
        assert_eq!(&upgraded[3..14], &real_base[3..14]);
        assert_eq!(upgraded[14], 1);
        assert_eq!(upgraded[15], 0);
        let url_len = usize::from(u16::from_be_bytes([upgraded[16], upgraded[17]]));
        assert_eq!(url_len, url.len());
        assert_eq!(&upgraded[18..18 + url_len], url.as_bytes());
        assert_eq!(&upgraded[18 + url_len..], &[0, 0, 0, 1, 0]);

        let lst = build_wda_lst_bytes();
        assert_eq!(&lst[..4], b"ssi1");
        let hdr_crc = u32::from_le_bytes(lst[4..8].try_into().unwrap());
        assert_eq!(hdr_crc, adler32_with_seed(0, &lst[8..]));

        let pak = build_capass_uidata_pak_bytes();
        assert_eq!(&pak[..8], b"PACK0001");
        let z_idx_len = u32::from_le_bytes(pak[8..12].try_into().unwrap()) as usize;
        let idx_len = u32::from_le_bytes(pak[12..16].try_into().unwrap()) as usize;
        let z_idx = &pak[16..16 + z_idx_len];
        assert_eq!(&z_idx[..3], &[0x78, 0x01, 0x01]);
        let idx_enc = &z_idx[7..7 + idx_len];
        let first_enc = u32::from_le_bytes(idx_enc[0..4].try_into().unwrap());
        let ver_enc = u32::from_le_bytes(idx_enc[4..8].try_into().unwrap());
        assert_eq!(first_enc ^ WDA_MOUNT_KEY, 0);
        assert_eq!(ver_enc, 0x0F);

        let idd_hdr = 16 + z_idx_len;
        let z_idd_len = u32::from_le_bytes(pak[idd_hdr..idd_hdr + 4].try_into().unwrap()) as usize;
        let idd_len =
            u32::from_le_bytes(pak[idd_hdr + 4..idd_hdr + 8].try_into().unwrap()) as usize;
        assert_eq!(idd_hdr + 8 + z_idd_len, pak.len());
        assert_eq!(idd_len, CAPASS_UIDATA_LUA.len());
    }

    #[test]
    fn custom_tlshop_flash_items_override_catalog_respect_schedule_and_support_cash_and_lucci_buys()
    {
        use crate::accounts::UpsertTlShopFlashItemParams;
        use kr_wire::kr00967::decode_cash18;

        let _serial = crate::accounts::TEST_SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (dir, mut store, player_id, lucci_before) = temp_store();
        let admin = Admin {
            actor: "owner",
            reason: "p522-tlshop-flash",
        };
        store
            .admin_grant_cash(&admin, player_id, 5_000, "seed-cash", Some(NOW))
            .expect("seed cash");

        let flash_cash = store
            .upsert_tlshop_flash_item(
                &admin,
                &UpsertTlShopFlashItemParams {
                    tl_item_key: None,
                    sys_item_id: 151_705,
                    title: "Cần câu VIP Flash Sale".into(),
                    desc_text: "Giảm 90% Xu giờ vàng".into(),
                    qty: 2,
                    duration_days: 30,
                    grade: 3,
                    currency: 1, // Xu / Cash in CTLShopDlg
                    orig_price: 5_000,
                    sale_price: 500,
                    badge_text: "-90%".into(),
                    is_hot: true,
                    start_utc: NOW - 60,
                    end_utc: NOW + 3_600,
                    enabled: true,
                },
                Some(NOW),
            )
            .expect("upsert flash cash");

        let mut engine = F6LiveEventsEngine::default();
        let tl_open = TlShopFrame {
            tag: 0,
            inner: vec![0],
        }
        .encode()
        .unwrap();
        let open_pkts = engine
            .dispatch(&mut store, player_id, 594, &tl_open, NOW)
            .expect("tlshop open active");
        assert_eq!(open_pkts.len(), 7);

        // Buy the custom Cash flash item -> debits 500 Cash, leaves Lucci untouched, emits [612, 18]!
        let mut buy_inner = vec![0u8];
        buy_inner.extend_from_slice(&flash_cash.tl_item_key.to_le_bytes());
        let tl_buy = TlShopFrame {
            tag: 1,
            inner: buy_inner,
        }
        .encode()
        .unwrap();
        let buy_pkts = engine
            .dispatch(&mut store, player_id, 594, &tl_buy, NOW)
            .expect("tlshop cash buy");
        assert_eq!(
            buy_pkts.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![612, 612, CASH_SYNC_S2C_OPCODE]
        );
        assert_eq!(decode_cash18(&buy_pkts[2].body).unwrap(), (0, 4_500));
        assert_eq!(store.get_cash(player_id).unwrap(), 4_500);
        assert_eq!(store.get_profile(player_id).unwrap().lucci, lucci_before);

        // Re-buying the same sold-out slot 0 on the same board fails cleanly (`err_code = 1`) with zero extra debit!
        let sold_out_retry = engine
            .dispatch(&mut store, player_id, 594, &tl_buy, NOW)
            .expect("sold out retry");
        assert_eq!(sold_out_retry.len(), 1);
        assert_eq!(sold_out_retry[0].opcode, 612);
        let sold_frame = TlShopFrame::decode(&sold_out_retry[0].body).unwrap();
        assert_eq!(sold_frame.tag, 1);
        assert_eq!(sold_frame.inner[1], 1); // err_code = 1 (sold out)
        assert_eq!(store.get_cash(player_id).unwrap(), 4_500);

        // Advance time past `end_utc` -> flash item auto-expires and TLShop falls back to default Lucci items!
        assert!(
            store
                .list_active_tlshop_flash_items(NOW + 7_200)
                .unwrap()
                .is_empty()
        );
        let fallback_buy = TlShopFrame {
            tag: 1,
            inner: vec![0, 1, 0, 0, 0],
        }
        .encode()
        .unwrap();
        let fb_pkts = engine
            .dispatch(&mut store, player_id, 594, &fallback_buy, NOW + 7_200)
            .expect("fallback buy");
        assert_eq!(
            fb_pkts.iter().map(|p| p.opcode).collect::<Vec<_>>(),
            vec![612, 612, 135]
        );

        // Exhaust all 5 refreshes -> 6th refresh keeps remain_refresh == 0 and does not rotate!
        let refresh_req = TlShopFrame {
            tag: 2,
            inner: vec![0],
        }
        .encode()
        .unwrap();
        let mut last_sn = 0u64;
        for step in 0..7 {
            let ref_pkts = engine
                .dispatch(&mut store, player_id, 594, &refresh_req, NOW + 7_200 + step)
                .expect("refresh");
            let b_frame = TlShopFrame::decode(&ref_pkts[0].body).unwrap();
            assert_eq!(b_frame.tag, 8);
            let sn = u64::from_le_bytes(b_frame.inner[1..9].try_into().unwrap());
            let rem = u32::from_le_bytes(b_frame.inner[9..13].try_into().unwrap());
            if step < 5 {
                assert_eq!(rem, (4 - step) as u32);
            } else {
                assert_eq!(rem, 0);
                assert_eq!(sn, last_sn);
            }
            last_sn = sn;
        }

        let _ = std::fs::remove_dir_all(dir);
    }
}
