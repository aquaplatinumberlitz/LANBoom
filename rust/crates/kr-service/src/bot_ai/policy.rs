//! 3-Tier Bot AI Policy (`BotMode`), 4 Difficulty Profiles (`BotDifficulty`),
//! reserved bot identities (`__bot_01`..`__bot_64`), and persisted per-account
//! matchmaking bot preferences (`BotPreferenceStore`).

use crate::platform;
use kr_wire::kr00967::SlotAccessoryPacket;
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

/// Popular classic characters in KR 00967 (`Bazzi`, `Dao`, `Dizni`, `Marid`,
/// `Mos`, `Ethi`, `Kephi`, `Uni`, `Su`). Filtered against the active room's
/// admitted `characters::Catalog` at join time.
pub const POPULAR_BOT_CHARACTERS: [u16; 9] = [0, 1, 3, 6, 5, 4, 7, 9, 2];

/// 64 natural Vietnamese display names, each strictly `3..=10` 949x bytes so
/// every waiting-room and in-round HUD slot renders without truncation/overflow.
pub const BOT_DISPLAY_NAMES: [&str; MAX_BOT_ACCOUNTS] = [
    "BéBỏng",
    "KhòKhò",
    "TiaChớp",
    "BọtNước",
    "MậpÚ",
    "NhanhNhảu",
    "SiêuQuậy",
    "CuaĐỏ",
    "GióLốc",
    "SóngXanh",
    "BãoTuyết",
    "MèoCon",
    "CáoNhỏ",
    "ThỏTrắng",
    "GấuMập",
    "SócNâu",
    "ỐcTiêu",
    "KẹoNgọt",
    "BắpRang",
    "KemDâu",
    "ĐậuĐỏ",
    "NấmLùn",
    "BíNgô",
    "TáoXanh",
    "MâyTrắng",
    "SaoBăng",
    "LửaNhỏ",
    "SấmSét",
    "CúnCon",
    "VịtVàng",
    "ChimSẻ",
    "CáHeo",
    "RùaCon",
    "NhímNhỏ",
    "OngVàng",
    "BướmXinh",
    "BánhBao",
    "MìCay",
    "TràSữa",
    "DưaHấu",
    "XoàiNon",
    "ĐàoTiên",
    "NhoTím",
    "CamNgọt",
    "KhóiLam",
    "NắngMai",
    "MưaRào",
    "SươngMù",
    "ĐáCuội",
    "LáPhong",
    "CỏBaLá",
    "HoaNắng",
    "BóngĐêm",
    "ÁnhTrăng",
    "SaoĐêm",
    "MặtTrời",
    "GióNam",
    "SóngBiển",
    "HảiÂu",
    "SanHô",
    "NgọcTrai",
    "SaoBiển",
    "CátVàng",
    "ĐảoXa",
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
    let clamped = index % MAX_BOT_ACCOUNTS;
    BotIdentity {
        index: (clamped + 1) as u8,
        login: format!("{BOT_LOGIN_PREFIX}{:02}", clamped + 1),
        display_name: BOT_DISPLAY_NAMES[clamped],
    }
}

/// Stylish unlocked water-balloon + slot backdrop cosmetics per bot index.
pub fn bot_cosmetics_for_index(index: usize) -> SlotAccessoryPacket {
    let balloon_id = (index % 8) + 1;
    let slot_id = (index % 4) + 1;
    let bomb_sku = format!("decoration.CharTE.BombDeco.Bomb{balloon_id:04}");
    let slot_sku = format!("decoration.EmoTE.Slot.Slot01_{slot_id:04}");
    SlotAccessoryPacket::from_equipped_skus([bomb_sku.as_str(), slot_sku.as_str()])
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
                needle_delay_range_ms: (700, 900),
            },
            Self::Normal => DifficultyProfile {
                decision_tick_ms: 230,
                hesitation_pct: 6,
                max_simultaneous_bombs: 3,
                chain_danger_awareness: true,
                corridor_trapping: false,
                multi_bomb_pressure: false,
                use_active_items: true,
                needle_delay_range_ms: (550, 900),
            },
            Self::Hard => DifficultyProfile {
                decision_tick_ms: 140,
                hesitation_pct: 1,
                max_simultaneous_bombs: 6,
                chain_danger_awareness: true,
                corridor_trapping: true,
                multi_bomb_pressure: true,
                use_active_items: true,
                needle_delay_range_ms: (420, 720),
            },
            Self::Pro => DifficultyProfile {
                decision_tick_ms: 90,
                hesitation_pct: 0,
                max_simultaneous_bombs: 10,
                chain_danger_awareness: true,
                corridor_trapping: true,
                multi_bomb_pressure: true,
                use_active_items: true,
                needle_delay_range_ms: (350, 520),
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
    cache: Mutex<PreferenceCache>,
}

impl Default for BotPreferenceStore {
    fn default() -> Self {
        Self {
            db_path: None,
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
        Ok(())
    }
}
