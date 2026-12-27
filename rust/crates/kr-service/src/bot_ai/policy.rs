//! 3-Tier Bot AI Policy (`BotMode`), 4 Difficulty Profiles (`BotDifficulty`),
//! reserved bot identities (`__bot_01`..`__bot_64`), and persisted per-account
//! matchmaking bot preferences (`BotPreferenceStore`).

use crate::platform;
use kr_wire::kr00967::{PetInfo, SlotAccessoryPacket};
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fmt, io,
    path::{Path, PathBuf},
    str::FromStr,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

pub const BOT_LOGIN_PREFIX: &str = "__bot_";
pub const MAX_BOT_ACCOUNTS: usize = 64;

/// Complete 31-character KR 00967 Bomber pool unlocked for AI Bots, ordered to
/// showcase hidden/special legends (`3000` Rodumani/Hải tặc, `3001` Santa/Ông già Noel,
/// `3002` Chiến binh huyền thoại, `3003` Gấu Brown LINE Friends, `3004` Thỏ Cony LINE Friends),
/// Luxury/Hero icons (`150..=151`, `120..=131`), and Classic/Avatar stars (`0..=11`).
/// Filtered against the active room's admitted `characters::Catalog` at join time.
pub const POPULAR_BOT_CHARACTERS: [u16; 31] = [
    3000, 3001, 3002, 3003, 3004, 151, 150, 120, 121, 123, 124, 0, 1, 6, 3, 127, 129, 8, 9, 5, 125,
    126, 7, 4, 130, 131, 10, 11, 2, 122, 128,
];

/// Language edition for nostalgic 2005–2010 AI Bot nicknames (`VI`, `EN`, `KO`).
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum BotLocale {
    #[default]
    Vi,
    En,
    Ko,
}

impl BotLocale {
    pub const ALL: [Self; 3] = [Self::Vi, Self::En, Self::Ko];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Vi => "vi",
            Self::En => "en",
            Self::Ko => "ko",
        }
    }

    pub fn from_tag(raw: &str) -> Option<Self> {
        let lower = raw.trim().to_ascii_lowercase();
        let head = lower
            .split(['_', '-', '.'])
            .next()
            .unwrap_or(lower.as_str());
        match head {
            "vi" | "vn" | "vie" | "vietnamese" => Some(Self::Vi),
            "en" | "eng" | "english" => Some(Self::En),
            "ko" | "kr" | "kor" | "korean" => Some(Self::Ko),
            _ => None,
        }
    }

    /// Returns `(locale, pinned_by_explicit_env)` checking `BOOM_BOT_LANG`,
    /// `BOOM_SHOP_LANG`, and finally `LC_ALL`/`LANG` (defaulting to `Vi`).
    pub fn from_env() -> (Self, bool) {
        for key in ["BOOM_BOT_LANG", "BOOM_SHOP_LANG"] {
            if let Ok(val) = std::env::var(key)
                && let Some(loc) = Self::from_tag(&val)
            {
                return (loc, true);
            }
        }
        for key in ["LC_ALL", "LANG"] {
            if let Ok(val) = std::env::var(key)
                && let Some(loc) = Self::from_tag(&val)
            {
                return (loc, false);
            }
        }
        (Self::Vi, false)
    }

    /// Detect unambiguous Hangul (`Ko`) or accented Vietnamese (`Vi`) script from a
    /// host nickname or room title when the server has no explicit `BOOM_BOT_LANG` pin.
    pub fn detect_from_text(text: &str) -> Option<Self> {
        let mut has_vi_diacritic = false;
        for ch in text.chars() {
            if ('\u{AC00}'..='\u{D7A3}').contains(&ch) || ('\u{3131}'..='\u{318E}').contains(&ch) {
                return Some(Self::Ko);
            }
            if !ch.is_ascii() && ch.is_alphabetic() {
                has_vi_diacritic = true;
            }
        }
        if has_vi_diacritic {
            Some(Self::Vi)
        } else {
            None
        }
    }

    pub const fn names(self) -> &'static [&'static str; MAX_BOT_ACCOUNTS] {
        match self {
            Self::Vi => &BOT_NAMES_VI,
            Self::En => &BOT_NAMES_EN,
            Self::Ko => &BOT_NAMES_KO,
        }
    }
}

/// 64 nostalgic 2005–2010 Vietnamese "trẻ trung xì-tin" net-cafe / Yahoo! 360 /
/// Audition / Boom Online nicknames (`5..=12` 949x bytes, zero HUD clipping).
pub const BOT_NAMES_VI: [&str; MAX_BOT_ACCOUNTS] = [
    "PéKẹo9x",
    "NhócQuậy9x",
    "KúnKute",
    "BơSữa2k",
    "MèoNgố9x",
    "GấuKute",
    "ThỏBông9x",
    "SócNhí8x",
    "PéDâu9x",
    "KẹoMút9x",
    "BánhBèo9x",
    "TràSữa9x",
    "TắcKèPro",
    "CúnXìTin",
    "PéMậpKute",
    "NấmLùn9x",
    "ỐcTiêuPro",
    "BắpRangBơ",
    "KemChanh9x",
    "XoàiLắc9x",
    "PéBôngXinh",
    "BoyNgầu9x",
    "GirlXìTin",
    "NhócLì8x",
    "TiaChớp9x",
    "VuaBóng9x",
    "TrùmNét8x",
    "BọtNước9x",
    "PéNaKute",
    "PéBiPro",
    "HeoSữa9x",
    "VịtCon9x",
    "CáoNhỏPro",
    "MâyHồng9x",
    "SaoBăng8x",
    "GióLốcPro",
    "SấmSét9x",
    "BãoTuyết9x",
    "PéSuXinh",
    "KẹoBông9x",
    "SữaChua9x",
    "MìCayVip",
    "ĐậuĐỏ9x",
    "BíNgôVip",
    "TáoXanh9x",
    "DưaHấu9x",
    "NhoTímKute",
    "CamNgọt9x",
    "PéMiu9x",
    "TômHùmVip",
    "CuaĐỏPro",
    "CáHeoXinh",
    "NhímKute",
    "OngVàng9x",
    "BướmXinh",
    "NắngMai9x",
    "MưaRào8x",
    "ÁnhTrăng9x",
    "CỏBaLá9x",
    "LáPhong8x",
    "HảiTặcNhí",
    "SiêuQuậy8x",
    "PéBỏngVip",
    "BoomPro2008",
];

/// Backwards-compatible default alias for `BOT_NAMES_VI`.
pub const BOT_DISPLAY_NAMES: [&str; MAX_BOT_ACCOUNTS] = BOT_NAMES_VI;

/// 64 nostalgic 2005–2010 English MSN Messenger / MySpace / MapleStory / LAN-party
/// gamer nicknames (`6..=12` 949x bytes).
pub const BOT_NAMES_EN: [&str; MAX_BOT_ACCOUNTS] = [
    "xXBombKingXx",
    "KawaiiBubble",
    "Sk8erBoi07",
    "StarGirl2008",
    "PixelNinja99",
    "AquaSplash06",
    "CuteAngel9x",
    "ShadowWolf08",
    "CandyPop2007",
    "CyberKid2005",
    "NeonSkater",
    "ChibiPanda",
    "xXCoolCatXx",
    "SunnyBunny09",
    "FrostByte07",
    "BubbleQueen",
    "HyperSonic08",
    "LuckyStar777",
    "SweetPea2006",
    "TurboRacer09",
    "EmoKid2007",
    "LanPartyPro",
    "PirateKing08",
    "SantaClaus07",
    "HeroBlade99",
    "BrownBearVIP",
    "ConyBunnyVIP",
    "xXFireStorm",
    "MoonLight06",
    "CherrySoda08",
    "MapleHero07",
    "MsnBuddy2006",
    "SparklePop",
    "BlueDragon08",
    "PinkMuffin",
    "DizzyDuck09",
    "NightOwl2007",
    "SugarRush08",
    "WaveRider05",
    "BlitzKid2008",
    "JellyBean07",
    "SilverWing09",
    "GoldenCrown",
    "TinyTiger06",
    "CoolBreeze08",
    "MagicWand07",
    "SnowFlake09",
    "RocketBoy06",
    "PeachTea2008",
    "CookieMon07",
    "FlashStep99",
    "CloudNine08",
    "HappyFeet06",
    "MintCandy09",
    "StormChaser",
    "VelvetSky07",
    "BazziMaster",
    "DaoLegend08",
    "NeedleClutch",
    "WaterLord07",
    "xXDreamerXx",
    "ArcadePro06",
    "RetroGamer09",
    "BoomLegend08",
];

/// 64 nostalgic 2005–2010 Korean PC방 / Cyworld 미니홈피 / 버디버디 / 크아 얼짱·지존
/// Hangul nicknames (`8..=12` CP949/949x bytes).
pub const BOT_NAMES_KO: [&str; MAX_BOT_ACCOUNTS] = [
    "물풍선제왕",
    "얼짱배찌",
    "지존다오",
    "귀요미디즈니",
    "꼬마해적왕",
    "싸이감성",
    "도토리부자",
    "피시방고수",
    "바늘신공",
    "물줄기장인",
    "천사마리드",
    "간지우니",
    "깜찍케피",
    "초코송이99",
    "딸기우유07",
    "별빛천사",
    "달빛요정",
    "폭풍드리블",
    "번개손놀림",
    "무적산타",
    "전설의용사",
    "곰돌이대장",
    "토끼공주님",
    "비눗방울톡",
    "솜사탕구름",
    "민트초코칩",
    "바나나킥08",
    "새콤달콤이",
    "캔디소녀",
    "불꽃카리스마",
    "체리블라썸",
    "푸른바다별",
    "하늘바라기",
    "해바라기씨",
    "네잎클로버",
    "은하수여행",
    "눈꽃송이",
    "아이스크림",
    "붕어빵장수",
    "떡볶이요정",
    "우주최강자",
    "크아짱2007",
    "명품플레이",
    "황금왕관",
    "천사의날개",
    "꼬마마법사",
    "잠꾸러기곰",
    "장난꾸러기",
    "햇살가득히",
    "보라빛향기",
    "레몬에이드",
    "피치공주09",
    "슈팅스타06",
    "럭키세븐77",
    "미니홈피짱",
    "버디버디왕",
    "다람쥐토리",
    "아기펭귄톡",
    "돌고래점프",
    "무지개물방울",
    "바람의검심",
    "빛의속도로",
    "승리의여신",
    "크아영웅08",
];

pub fn is_reserved_bot_login(login: &str) -> bool {
    login.to_ascii_lowercase().starts_with(BOT_LOGIN_PREFIX)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotIdentity {
    pub index: u8,
    pub login: String,
    pub display_name: &'static str,
}

pub fn bot_identity(index: usize) -> BotIdentity {
    bot_identity_for_locale(index, BotLocale::Vi)
}

pub fn bot_identity_for_locale(index: usize, locale: BotLocale) -> BotIdentity {
    let clamped = index % MAX_BOT_ACCOUNTS;
    BotIdentity {
        index: (clamped + 1) as u8,
        login: format!("{BOT_LOGIN_PREFIX}{:02}", clamped + 1),
        display_name: locale.names()[clamped],
    }
}

pub fn bot_index_for_any_name(display_name: &str) -> Option<usize> {
    for loc in BotLocale::ALL {
        if let Some(idx) = loc.names().iter().position(|&n| n == display_name) {
            return Some(idx);
        }
    }
    None
}

// Verified cosmetic & companion asset IDs present in shipped `friends-economy.json` & KR 00967 packs:
const BOMB_DECO_IDS: [u32; 16] = [
    1, 37, 75, 111, 147, 183, 219, 255, 291, 327, 502, 538, 578, 614, 651, 687,
];
const SLOT01_IDS: [u16; 16] = [
    1, 45, 89, 134, 178, 222, 266, 311, 355, 399, 443, 1010, 3016, 3061, 3105, 3149,
];
const SLOT04_IDS: [u16; 16] = [
    1, 44, 88, 131, 174, 217, 260, 304, 348, 391, 434, 1014, 3019, 3063, 3106, 3149,
];
const SLOT06_IDS: [u16; 16] = [
    1, 18, 35, 52, 69, 86, 103, 120, 137, 1003, 3006, 3023, 3041, 3059, 3078, 3159,
];
const SLOT07_IDS: [u16; 16] = [
    1, 20, 39, 58, 77, 96, 115, 134, 153, 172, 3002, 3021, 3040, 3059, 3078, 3097,
];
const CHAR_DECO_A_IDS: [u32; 16] = [
    12, 42, 70, 98, 126, 155, 183, 211, 239, 267, 295, 323, 351, 379, 3010, 3039,
];
const CHAR_DECO_B_IDS: [u32; 16] = [1, 3, 5, 7, 9, 11, 14, 16, 18, 20, 22, 24, 26, 28, 30, 32];
const CHAR_DECO_D_IDS: [u32; 16] = [
    16, 30, 39, 48, 57, 66, 75, 84, 93, 102, 111, 3003, 3012, 3021, 3030, 3039,
];
const CHAR_DECO_E_IDS: [u32; 16] = [
    1, 25, 41, 57, 73, 89, 105, 121, 137, 153, 169, 185, 3008, 3024, 3040, 3056,
];
const CHAR_DECO_G_IDS: [u32; 16] = [
    1, 37, 73, 109, 145, 181, 217, 253, 289, 325, 361, 397, 3017, 3053, 3089, 3125,
];
const BOT_PET_TYPES: [u32; 16] = [1, 6, 11, 16, 21, 26, 31, 36, 41, 46, 51, 56, 61, 66, 71, 76];

fn avatar_outfit_for_character(character_key: u16, index: usize) -> Option<(u32, u32, u32, u32)> {
    let pick = index % 4;
    let (avatar_id, s10, s21, s41): (u32, [u32; 4], [u32; 4], [u32; 4]) = match character_key {
        6 => (2, [1, 2, 3, 4], [1, 2, 3, 4], [1, 2, 3, 4]),
        5 => (6, [1, 2, 3, 4], [1, 2, 3, 4], [1, 3, 4, 5]),
        8 => (8, [1, 2, 3, 4], [1, 2, 3, 4], [1, 2, 3, 4]),
        9 => (9, [1, 2, 3, 4], [1, 2, 3, 4], [1, 2, 3, 4]),
        120 => (10, [1, 2, 3, 5], [2, 3, 4, 5], [1, 2, 3, 4]),
        121 => (11, [1, 2, 3, 4], [1, 2, 3, 4], [1, 2, 3, 4]),
        123 => (13, [1, 2, 3, 4], [1, 2, 3, 4], [1, 2, 3, 4]),
        126 => (19, [1, 2, 3, 4], [1, 2, 3, 4], [1, 2, 3, 4]),
        127 => (20, [1, 2, 3, 3002], [1, 2, 3, 4], [1, 2, 3, 4]),
        128 => (21, [1, 2, 3, 4], [1, 2, 3, 4], [1, 2, 3, 4]),
        10 => (22, [1, 2, 3, 4], [1, 2, 3, 4], [1, 2, 3, 4]),
        11 => (
            26,
            [3001, 3002, 3003, 3004],
            [3001, 3002, 3003, 3004],
            [3001, 3002, 3003, 3004],
        ),
        _ => return None,
    };
    Some((
        avatar_id,
        s10[pick],
        s21[(pick + 1) % 4],
        s41[(pick + 2) % 4],
    ))
}

/// Full VIP fashion loadout tailored to `(index, character_key)`:
/// - 4-piece Waiting Room VIP slot set (`Slot01` backdrop, `Slot04` pedestal, `Slot06` flag, `Slot07` nameplate)
/// - Designer `BombDeco` water balloon
/// - Majestic `CharDeco_D` wings/cape + `CharDeco_E` glowing aura + `CharDeco_G` magic ground ring
/// - Character-appropriate `AvatarDeco` 3-piece hair/outfit/face OR `CharDeco_A`/`CharDeco_B` crown & glasses
///   (while keeping `3000..=3004` hidden-icon heads unobstructed so Rodumani/Santa/Warrior/Brown/Cony shine!).
pub fn bot_cosmetics_for_index_and_char(index: usize, character_key: u16) -> SlotAccessoryPacket {
    let h = index.wrapping_mul(7);
    let slot_decos = vec![
        (1, SLOT01_IDS[index % SLOT01_IDS.len()]),
        (4, SLOT04_IDS[(h + 3) % SLOT04_IDS.len()]),
        (6, SLOT06_IDS[(h + 5) % SLOT06_IDS.len()]),
        (7, SLOT07_IDS[(h + 9) % SLOT07_IDS.len()]),
    ];
    let bomb_decos = vec![(BOMB_DECO_IDS[(h + 1) % BOMB_DECO_IDS.len()], 0, 0)];

    let mut char_decos = Vec::with_capacity(5);
    let mut avatar_decos = Vec::new();
    if let Some((avatar_id, d10, d21, d41)) = avatar_outfit_for_character(character_key, index) {
        avatar_decos.push((avatar_id, 10, d10));
        avatar_decos.push((avatar_id, 21, d21));
        avatar_decos.push((avatar_id, 41, d41));
    } else if !matches!(character_key, 3000..=3004) {
        char_decos.push((
            u32::MAX,
            0,
            CHAR_DECO_A_IDS[(h + 2) % CHAR_DECO_A_IDS.len()],
        ));
        if matches!(character_key, 0..=4 | 7) {
            char_decos.push((
                u32::MAX,
                1,
                CHAR_DECO_B_IDS[(h + 4) % CHAR_DECO_B_IDS.len()],
            ));
        }
    }
    char_decos.push((
        u32::MAX,
        3,
        CHAR_DECO_D_IDS[(h + 6) % CHAR_DECO_D_IDS.len()],
    ));
    char_decos.push((
        u32::MAX,
        4,
        CHAR_DECO_E_IDS[(h + 8) % CHAR_DECO_E_IDS.len()],
    ));
    char_decos.push((
        u32::MAX,
        6,
        CHAR_DECO_G_IDS[(h + 11) % CHAR_DECO_G_IDS.len()],
    ));

    SlotAccessoryPacket {
        slot_decos,
        char_decos,
        key: 0xFF,
        aux: 0,
        bomb_decos,
        avatar_decos,
    }
}

/// Default full VIP cosmetic loadout for `index`.
pub fn bot_cosmetics_for_index(index: usize) -> SlotAccessoryPacket {
    let char_key = POPULAR_BOT_CHARACTERS[index % POPULAR_BOT_CHARACTERS.len()];
    bot_cosmetics_for_index_and_char(index, char_key)
}

/// Active companion `PetInfo` (`1..=94`) visible in both Waiting Room and Battle.
pub fn bot_pet_for_index(index: usize, owner_name_949x: &[u8]) -> Option<PetInfo> {
    let pet_type = BOT_PET_TYPES[index % BOT_PET_TYPES.len()];
    PetInfo::for_pet_type(pet_type, owner_name_949x).ok()
}

/// Veteran medal `level` projected into `S->C 106` (`UserSimpleInfo`), scaled by difficulty.
pub fn bot_level_for_index(index: usize, difficulty: BotDifficulty) -> u16 {
    let i = (index % MAX_BOT_ACCOUNTS) as u16;
    match difficulty {
        BotDifficulty::Easy => 20 + ((i * 7) % 31),
        BotDifficulty::Normal => 65 + ((i * 11) % 66),
        BotDifficulty::Hard => 155 + ((i * 13) % 126),
        BotDifficulty::Pro => 305 + ((i * 17) % 141),
    }
}

/// Tier 3 Server / Host Bot AI Policy.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum BotMode {
    /// Bots completely disabled everywhere (100% human-vs-human).
    #[default]
    #[serde(alias = "none")]
    Off,
    /// Room hosts may summon/kick bots in normal waiting rooms (`/bot add|fill|clear`),
    /// while Matchmaking / Ranked / Tournament queues stay 100% human-vs-human.
    #[serde(alias = "room_only")]
    RoomOnly,
    /// Waiting-room `/bot` controls AND opt-in matchmaking/tournament bot-fill enabled.
    Full,
}

impl BotMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::RoomOnly => "room-only",
            Self::Full => "full",
        }
    }

    pub const fn allows_room_bots(self) -> bool {
        matches!(self, Self::RoomOnly | Self::Full)
    }

    pub const fn allows_matchmaking_bots(self) -> bool {
        matches!(self, Self::Full)
    }
}

impl fmt::Display for BotMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BotMode {
    type Err = io::Error;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" | "none" | "false" | "0" => Ok(Self::Off),
            "room-only" | "room_only" | "room" => Ok(Self::RoomOnly),
            "full" | "on" | "true" | "1" => Ok(Self::Full),
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected bot mode: off | room-only | full",
            )),
        }
    }
}

/// Layer 4 Humanized AI Difficulty Profiles.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BotDifficulty {
    Easy,
    #[default]
    Normal,
    Hard,
    Pro,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DifficultyProfile {
    pub decision_tick_ms: u64,
    /// Percentage (`0..=100`) chance to hesitate for one decision beat when safe.
    pub hesitation_pct: u8,
    /// Upper cap on simultaneous active bombs placed by this bot (still bounded
    /// by the character's current live bomb capacity!).
    pub max_simultaneous_bombs: usize,
    /// Propagate multi-bomb chain-detonation ETAs across overlapping rays.
    pub chain_danger_awareness: bool,
    /// Predict enemy movement direction and trap choke-points/corridors.
    pub corridor_trapping: bool,
    /// Allow staggered multi-bomb pressure when safe escape remains verified.
    pub multi_bomb_pressure: bool,
    /// Trigger Needle self-rescue (`350..900ms` human delay) when trapped.
    pub use_active_items: bool,
    /// Minimum reaction delay before popping Needle when trapped (`ms`).
    pub needle_delay_range_ms: (u64, u64),
}

impl BotDifficulty {
    pub const ALL: [Self; 4] = [Self::Easy, Self::Normal, Self::Hard, Self::Pro];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Easy => "easy",
            Self::Normal => "normal",
            Self::Hard => "hard",
            Self::Pro => "pro",
        }
    }

    pub const fn label_vi(self) -> &'static str {
        match self {
            Self::Easy => "Tập sự (Easy)",
            Self::Normal => "Thường (Normal)",
            Self::Hard => "Khó (Hard)",
            Self::Pro => "Cao thủ (Pro)",
        }
    }

    pub const fn profile(self) -> DifficultyProfile {
        match self {
            Self::Easy => DifficultyProfile {
                decision_tick_ms: 360,
                hesitation_pct: 20,
                max_simultaneous_bombs: 1,
                chain_danger_awareness: false,
                corridor_trapping: false,
                multi_bomb_pressure: false,
                use_active_items: false,
                needle_delay_range_ms: (1200, 1600),
            },
            Self::Normal => DifficultyProfile {
                decision_tick_ms: 230,
                hesitation_pct: 6,
                max_simultaneous_bombs: 3,
                chain_danger_awareness: true,
                corridor_trapping: false,
                multi_bomb_pressure: false,
                use_active_items: true,
                needle_delay_range_ms: (1000, 1450),
            },
            Self::Hard => DifficultyProfile {
                decision_tick_ms: 140,
                hesitation_pct: 1,
                max_simultaneous_bombs: 6,
                chain_danger_awareness: true,
                corridor_trapping: true,
                multi_bomb_pressure: true,
                use_active_items: true,
                needle_delay_range_ms: (800, 1250),
            },
            Self::Pro => DifficultyProfile {
                decision_tick_ms: 90,
                hesitation_pct: 0,
                max_simultaneous_bombs: 10,
                chain_danger_awareness: true,
                corridor_trapping: true,
                multi_bomb_pressure: true,
                use_active_items: true,
                needle_delay_range_ms: (650, 1000),
            },
        }
    }

    pub fn from_token(token: &str) -> Option<Self> {
        match token.trim().to_lowercase().as_str() {
            "easy" | "tapsu" | "tập_sự" | "de" | "dễ" => Some(Self::Easy),
            "normal" | "thuong" | "thường" | "medium" | "tb" => Some(Self::Normal),
            "hard" | "kho" | "khó" => Some(Self::Hard),
            "pro" | "caothu" | "cao_thủ" | "expert" | "master" => Some(Self::Pro),
            _ => None,
        }
    }
}

impl fmt::Display for BotDifficulty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for BotDifficulty {
    type Err = io::Error;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::from_token(raw).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "expected bot difficulty: easy | normal | hard | pro",
            )
        })
    }
}

#[derive(Default)]
struct PreferenceCache {
    by_account: HashMap<i64, bool>,
    by_name: HashMap<String, bool>,
}

/// Tier 2 Per-Player Matchmaking Bot-Fill Preference Store.
///
/// Persists registered account preferences in `<database>.bot-preferences.sqlite`
/// (`bot_preferences` table) so `accounts.sqlite`'s `SCHEMA_VERSION` stays untouched,
/// while keeping an in-memory cache for O(1) synchronous matchmaking lookups and
/// passwordless trial/guest accounts.
pub struct BotPreferenceStore {
    db_path: Option<PathBuf>,
    writer: Mutex<()>,
    cache: Mutex<PreferenceCache>,
}

impl Default for BotPreferenceStore {
    fn default() -> Self {
        Self {
            db_path: None,
            writer: Mutex::new(()),
            cache: Mutex::new(PreferenceCache::default()),
        }
    }
}

impl BotPreferenceStore {
    pub fn sidecar_path(accounts_db: &Path) -> PathBuf {
        let mut os = accounts_db.as_os_str().to_os_string();
        os.push(".bot-preferences.sqlite");
        PathBuf::from(os)
    }

    pub fn open(accounts_db: Option<&Path>) -> io::Result<Self> {
        let Some(base) = accounts_db else {
            return Ok(Self::default());
        };
        let path = Self::sidecar_path(base);
        if let Some(parent) = path.parent() {
            platform::provision_private_dir(parent)?;
        }
        match platform::private_options()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                platform::private_file(&path)?;
            }
            Err(err) => return Err(err),
        }
        let conn = Connection::open_with_flags(
            &path,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .map_err(io::Error::other)?;
        conn.busy_timeout(std::time::Duration::from_millis(250))
            .map_err(io::Error::other)?;
        conn.execute_batch(
            "PRAGMA journal_mode=WAL;
             PRAGMA synchronous=FULL;
             CREATE TABLE IF NOT EXISTS bot_preferences (
                 account_id INTEGER PRIMARY KEY,
                 allow_matchmaking_bots INTEGER NOT NULL CHECK (allow_matchmaking_bots IN (0, 1)),
                 updated_at INTEGER NOT NULL
             );",
        )
        .map_err(io::Error::other)?;
        let mut by_account = HashMap::new();
        {
            let mut stmt = conn
                .prepare("SELECT account_id, allow_matchmaking_bots FROM bot_preferences")
                .map_err(io::Error::other)?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)? != 0))
                })
                .map_err(io::Error::other)?;
            for row in rows {
                let (account_id, allow) = row.map_err(io::Error::other)?;
                if account_id > 0 {
                    by_account.insert(account_id, allow);
                }
            }
        }
        Ok(Self {
            db_path: Some(path),
            writer: Mutex::new(()),
            cache: Mutex::new(PreferenceCache {
                by_account,
                by_name: HashMap::new(),
            }),
        })
    }

    pub fn get(&self, account_id: Option<i64>, player_name: &str) -> bool {
        let Ok(guard) = self.cache.lock() else {
            return true;
        };
        let norm_name = player_name.trim().to_lowercase();
        if let Some(id) = account_id.filter(|&id| id > 0)
            && let Some(&allow) = guard.by_account.get(&id)
        {
            return allow;
        }
        if !norm_name.is_empty()
            && let Some(&allow) = guard.by_name.get(&norm_name)
        {
            return allow;
        }
        true
    }

    pub fn set(
        &self,
        account_id: Option<i64>,
        player_name: &str,
        allow_matchmaking_bots: bool,
    ) -> io::Result<()> {
        let norm_name = player_name.trim().to_lowercase();
        // Serialize writers through publication, but keep lookups available
        // while SQLite is busy. A failed write must not affect matchmaking.
        let _writer = self
            .writer
            .lock()
            .map_err(|_| io::Error::other("preference writer unavailable"))?;
        if let (Some(path), Some(id)) = (&self.db_path, account_id.filter(|&id| id > 0)) {
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let conn = Connection::open_with_flags(
                path,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )
            .map_err(io::Error::other)?;
            conn.busy_timeout(std::time::Duration::from_millis(250))
                .map_err(io::Error::other)?;
            conn.execute(
                "INSERT INTO bot_preferences (account_id, allow_matchmaking_bots, updated_at)
                 VALUES (?1, ?2, ?3)
                 ON CONFLICT(account_id) DO UPDATE SET
                     allow_matchmaking_bots = excluded.allow_matchmaking_bots,
                     updated_at = excluded.updated_at",
                params![id, i64::from(allow_matchmaking_bots), now],
            )
            .map_err(io::Error::other)?;
        }
        {
            let mut guard = self
                .cache
                .lock()
                .map_err(|_| io::Error::other("bot preference cache unavailable"))?;
            if let Some(id) = account_id.filter(|&id| id > 0) {
                guard.by_account.insert(id, allow_matchmaking_bots);
            }
            if !norm_name.is_empty() {
                if guard.by_name.len() >= 4096 && !guard.by_name.contains_key(&norm_name) {
                    guard.by_name.clear();
                }
                guard.by_name.insert(norm_name, allow_matchmaking_bots);
            }
        }
        Ok(())
    }
}
