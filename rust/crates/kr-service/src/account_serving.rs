//! Account lobby/basic adapter with explicit fixed or DB zero-profile mode.
//! The launcher is private; this does not expose a public password API.
#[cfg(test)]
#[path = "f3_pve_policy_config_tests.rs"]
mod f3_pve_policy_config_tests;
#[cfg(test)]
#[path = "f4_extended_policy_config_tests.rs"]
mod f4_extended_policy_config_tests;
#[cfg(test)]
#[path = "f4a_economy_wire_tests.rs"]
mod f4a_economy_wire_tests;
#[cfg(test)]
#[path = "f6_policy_config_tests.rs"]
mod f6_policy_config_tests;
#[cfg(test)]
#[path = "f7_f5_policy_config_tests.rs"]
mod f7_f5_policy_config_tests;
#[cfg(test)]
#[path = "live_policy_wiring_tests.rs"]
mod live_policy_wiring_tests;

use crate::{
    account_bridge::{self, Bridge},
    account_worker::{AccountService, Client, EconomySettings, Worker},
    accounts::{CatalogAccess, EconomyPolicy, ShopCatalog, Store, Token},
    choco_chat::{F5CoupleRuntime, F5PlazaRuntime, F5SocialPolicy, F5SocialRuntimeSnapshot},
    custom_map_store::{CustomMapPolicy, CustomMapStore},
    f3_pve_policy::F3PvePolicy,
    f3_pve_runtime::F3PveRegistry,
    f4_extended_policy::{
        BoosterTicketPolicy, GiftCouponPolicy, LevelRewardPolicy, LucciVaultPolicy, PolicyError,
        PowerupKitPolicy, PrimarySession, RecordEraserPolicy, SecondPasswordPolicy, TitlePolicy,
        UpgradePolicy,
    },
    f4_security_kits::F4SecurityKitsRuntime,
    f6_policy::F6EventPolicy,
    f6_runtime::{F6EventRuntime, F6EventStatusSnapshot},
    platform::{self, local_ipc},
    web_shop,
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs, io,
    net::Ipv4Addr,
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    sync::{Semaphore, oneshot, watch},
    task::JoinSet,
    time::timeout,
};
use zeroize::Zeroizing;

pub(crate) fn validate_projection(
    packets: &std::collections::HashMap<String, crate::Reply>,
    name: &[u8],
) -> io::Result<()> {
    use kr_wire::{Width, read_uint};
    let field = |bytes: &[u8], width| read_uint(bytes, width).map_err(io::Error::other);
    let body = &packets["own291"].payload;
    let size = field(&body[1..5], Width::U32)? as usize;
    if field(&body[..1], Width::U8)? != 1 || size != 108 + name.len() || body.len() != 13 + size {
        return Err(io::Error::other("unsupported account zero-profile body"));
    }
    let decoded = crate::lobby::decode_bytes(&body[5..5 + size])?;
    let mut expected = vec![0x18];
    expected.extend_from_slice(&((size - 5) as u32).to_le_bytes());
    expected.push(0);
    expected.extend_from_slice(&(name.len() as u32).to_le_bytes());
    expected.extend_from_slice(name);
    expected.extend([0; 98]);
    if decoded != expected
        || field(&body[5 + size..9 + size], Width::U32)? != 0
        || body[9 + size..]
            .iter()
            .any(|b| *b != kr_wire::write_uint(0, Width::U8).expect("constant")[0])
    {
        return Err(io::Error::other(
            "unsupported account zero-profile contents",
        ));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub backup: Option<crate::operations::BackupSchedule>,
    #[serde(default)]
    pub prelogin_tls: Option<crate::ingame_tls::Config>,
    #[serde(default)]
    pub public_launcher: Option<crate::public_launcher::Config>,
    #[serde(default)]
    pub persist_character: bool,
    #[serde(default)]
    pub persist_matches: bool,
    pub database: PathBuf,
    pub launch_socket: PathBuf,
    pub launch_ttl_seconds: u64,
    #[serde(default = "default_worker_queue_capacity")]
    pub worker_queue_capacity: usize,
    #[serde(default)]
    pub profile_mode: ProfileMode,
    /// All clients in this deployment must carry the owner's 949x patch.
    /// Default false retains ASCII-only native admission for unpatched clients.
    #[serde(default)]
    pub patched_949x_names: bool,
    #[serde(default)]
    pub max_sessions: Option<usize>,
    /// Diagnostic test accounts only, keyed by display name: value written into the
    /// auth reply's empty identity string (L1 room-title editing). Empty by default.
    #[serde(default)]
    pub diagnostic_identity_strings: std::collections::BTreeMap<String, String>,
    /// F4 match rewards. Absent means `enabled: false`: no ledger row is
    /// written and M6 `match_players.reward` stays 0. Enabling requires
    /// `persist_matches`, because only journaled matches settle.
    #[serde(default)]
    pub economy_policy: EconomyPolicy,
    /// F4 shop catalog. Absent means empty: every purchase/equip is rejected.
    #[serde(default)]
    pub shop_catalog: ShopCatalog,
    /// Optional external JSON file containing `{ economy_policy, shop_catalog, summary? }`
    /// (e.g., emitted by `tools/kr_f4_catalog_export.py`). Must not be combined with
    /// non-default inline `economy_policy` or `shop_catalog`.
    #[serde(default)]
    pub economy_profile_path: Option<PathBuf>,
    /// Optional external `equipment_rules.json` validated against `shop_catalog`
    /// at startup in shadow mode (`source=emu_choice`, `status=design`).
    /// Omitting it preserves the default `KrCompat` path with zero change.
    #[serde(default)]
    pub equipment_rules_path: Option<PathBuf>,
    /// Optional F6 event policy JSON. Omitting it disables all F6 systems.
    #[serde(default)]
    pub f6_events_policy: Option<PathBuf>,
    /// Optional F4 extended policy JSON. Omitting it disables all nine policies.
    #[serde(default)]
    pub f4_extended_policy: Option<PathBuf>,
    /// Optional F3 PvE policy JSON. Omitting it leaves PvE disabled.
    #[serde(default)]
    pub f3_pve_policy: Option<PathBuf>,
    /// Optional F7 custom map policy JSON. Omitted means disabled.
    #[serde(default)]
    pub f7_custom_map_policy: Option<PathBuf>,
    /// Optional F5 social policy JSON. Omitted means disabled.
    #[serde(default)]
    pub f5_social_policy: Option<PathBuf>,
    /// Opt-in F4-a projection: emit static-confirmed `S->C 135` (`remain_lucci`)
    /// after lobby `own291` and settled post-match `175` replies.
    #[serde(default)]
    pub emit_lucci_135: bool,
    /// Opt-in F4 B1 projection: emit the minimal zero-record `S->C 23` profile
    /// after lobby entry. Requires database-backed account profiles.
    #[serde(default)]
    #[cfg(not(test))]
    pub emit_f4_profile_23: bool,
    /// Opt-in F4 B1 probe replies for Shop `20` and MyPage `69`.
    /// Requires the database-backed profile projection above.
    #[serde(default)]
    #[cfg(not(test))]
    pub emit_f4_shop_20_reply: bool,
    /// Opt-in r8 Shop follow-up probe. Requires both F4 lobby and Shop replies.
    #[serde(default)]
    #[cfg(not(test))]
    pub allow_f4_shop_521_746: bool,
    /// Optional directory of KR 00967 `ssi1` Shop cache files (`fxstock0..9.ini`,
    /// `packagemap.ini`, `stringtable.ini`, `product.ini`) for Stage20 checksums
    /// and paced `S->C 64/65/231/406` replies. Requires `allow_f4_shop_521_746`.
    #[serde(default)]
    #[cfg(not(test))]
    pub f4_shop_ssi1_dir: Option<PathBuf>,
    /// Opt-in bounded B4 wire observation on authenticated in-game TLS.
    #[serde(default)]
    pub enable_b4_live_probe: bool,
    /// Opt-in F4-a projection: write DB `profile.level` (`Lv.%3d` at
    /// `UserSimpleInfo` offset `+11..+13`) into outgoing `S->C 291` (`own291`).
    #[serde(default)]
    pub project_own291_level: bool,
    /// Opt-in O1 preset flag: expose `CatalogAccess { unlock_all: true }` from
    /// validated DB account mode without mutating DB inventory or Lucci.
    #[serde(default)]
    pub unlock_all_catalog: bool,
    /// Player release mode: lifts diagnostic per-session probe counters and
    /// soft-guards auxiliary lobby/waiting-room UI packets instead of disconnecting.
    #[serde(default)]
    pub player_full_game_mode: bool,
    /// Optional embedded F4-d HTTP web shop listener bound to DB account mode.
    #[serde(default)]
    pub web_shop: Option<crate::web_shop::Config>,
}
#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileMode {
    #[default]
    Fixed,
    DatabaseZero,
}
fn default_worker_queue_capacity() -> usize {
    32
}
const MAX_ECONOMY_PROFILE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_POLICY_BYTES: u64 = 4096;
const DEFAULT_F3_PVE_MAX_ROOMS: usize = 64;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EconomyProfileFile {
    economy_policy: EconomyPolicy,
    shop_catalog: ShopCatalog,
    #[serde(default)]
    summary: Option<serde::de::IgnoredAny>,
}

/// F4 extended policy settings. Each section validates on deserialization.
#[derive(Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct F4ExtendedPolicyBundle {
    pub powerup_kits: PowerupKitPolicy,
    pub booster_tickets: BoosterTicketPolicy,
    pub titles: TitlePolicy,
    pub level_rewards: LevelRewardPolicy,
    pub lucci_vault: LucciVaultPolicy,
    pub record_erasers: RecordEraserPolicy,
    pub gift_coupons: GiftCouponPolicy,
    pub second_password: SecondPasswordPolicy,
    pub upgrades: UpgradePolicy,
}

struct LoadedSettings {
    economy: EconomySettings,
    f5: Option<F5SocialPolicy>,
    f6: Option<Arc<F6EventPolicy>>,
    f6_runtime_policy: Option<F6EventPolicy>,
    f7: CustomMapPolicy,
    f4_security_kits: Arc<F4SecurityKitsRuntime>,
    f3_pve_policy: Arc<F3PvePolicy>,
    f3_pve_registry: Arc<F3PveRegistry>,
    #[cfg(not(test))]
    shop_ssi1_catalog: Option<Arc<LoadedShopSsi1Catalog>>,
}

#[derive(Clone, Debug, serde::Serialize)]
pub(crate) struct AdminShopStockMeta {
    pub sku_id: String,
    pub item_key: u32,
    pub sys_item_id: u32,
    pub item_type: u8,
    pub bundle_count: u32,
    pub price: u32,
    pub ref_price: u32,
    /// `0` = `XU` (Cash), `1` = `VÀNG` (Lucci)
    pub currency: u8,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EffectiveShopItemState {
    pub price: u32,
    pub ref_price: u32,
    pub currency: u8,
    pub enabled: bool,
    pub discount_percent: u8,
}

#[derive(Clone, Debug, serde::Serialize)]
pub(crate) struct AdminShopCatalogRow {
    pub sku_id: String,
    pub item_key: u32,
    pub sys_item_id: u32,
    pub item_type: u8,
    pub bundle_count: u32,
    pub name: String,
    pub base_price: u32,
    pub base_ref_price: u32,
    pub base_currency: u8,
    pub effective_price: u32,
    pub effective_ref_price: u32,
    pub effective_currency: u8,
    pub enabled: bool,
    pub has_override: bool,
    pub override_note: String,
    pub active_discount_percent: u8,
}

#[derive(Debug)]
struct ShopPricingOverlay {
    rules_revision: u64,
    last_db_poll_unix: i64,
    overrides: std::collections::BTreeMap<u32, crate::accounts::ShopItemOverrideRecord>,
    campaigns: Vec<crate::accounts::ShopSaleCampaignRecord>,
    cached_key: Option<(u64, Vec<(i64, u8)>)>,
    effective_parts: Arc<Vec<kr_wire::kr00967::f4_shop_mypage::Ssi1Stream>>,
    effective_checksums: Vec<u32>,
    effective_by_key: std::collections::HashMap<u32, EffectiveShopItemState>,
}

/// Validated KR 00967 `ssi1` Shop cache bundle loaded from `f4_shop_ssi1_dir`.
#[derive(Clone, Debug)]
pub(crate) struct LoadedShopSsi1Catalog {
    pub(crate) fxstock_parts: Vec<kr_wire::kr00967::f4_shop_mypage::Ssi1Stream>,
    pub(crate) packagemap: Option<kr_wire::kr00967::f4_shop_mypage::Ssi1Stream>,
    pub(crate) stringtable: Option<kr_wire::kr00967::f4_shop_mypage::Ssi1Stream>,
    pub(crate) product: Option<kr_wire::kr00967::f4_shop_mypage::Ssi1Stream>,
    pub(crate) lucci_prices: std::collections::HashMap<u32, u32>,
    pub(crate) cash_prices: std::collections::HashMap<u32, u32>,
    pub(crate) item_ids_by_key: std::collections::HashMap<u32, u32>,
    pub(crate) sys_items_by_id:
        std::collections::BTreeMap<u32, kr_wire::kr00967::f4_shop_mypage::SysItemCatalogRecord>,
    pub(crate) meta_by_key: std::collections::HashMap<u32, AdminShopStockMeta>,
    pub(crate) admin_preview_items: Vec<AdminShopStockMeta>,
    pub(crate) bomber_unlock_sys_ids: Vec<u32>,
    pub(crate) sys_item_51_packets: Vec<Vec<u8>>,
    pub(crate) shop_categories_675_wire: Option<Vec<u8>>,
    pricing_overlay: Arc<std::sync::RwLock<ShopPricingOverlay>>,
    database_path: Arc<std::sync::OnceLock<PathBuf>>,
}

impl LoadedShopSsi1Catalog {
    #[cfg_attr(test, allow(dead_code))]
    fn read_shop_categories_675(path: &Path) -> io::Result<Option<Vec<u8>>> {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > 16 * 1024 {
            return Err(io::Error::other("invalid shop_categories.tsv"));
        }
        let text = fs::read_to_string(path)?;
        let mut owned: Vec<(u32, u32, Vec<u8>)> = Vec::new();
        for raw_line in text.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut parts = line.split('\t');
            let cat_id: u32 = parts
                .next()
                .ok_or_else(|| io::Error::other("shop_categories.tsv missing cat_id"))?
                .parse()
                .map_err(|_| io::Error::other("shop_categories.tsv invalid cat_id"))?;
            let sub_id: u32 = parts
                .next()
                .ok_or_else(|| io::Error::other("shop_categories.tsv missing sub_id"))?
                .parse()
                .map_err(|_| io::Error::other("shop_categories.tsv invalid sub_id"))?;
            let hex_str = parts
                .next()
                .ok_or_else(|| io::Error::other("shop_categories.tsv missing hex"))?;
            if hex_str.len() % 2 != 0 || parts.next().is_some() {
                return Err(io::Error::other("shop_categories.tsv invalid hex field"));
            }
            let mut bytes = Vec::with_capacity(hex_str.len() / 2);
            for chunk in hex_str.as_bytes().as_chunks::<2>().0 {
                let s = std::str::from_utf8(chunk)
                    .map_err(|_| io::Error::other("shop_categories.tsv non-utf8 hex"))?;
                let b = u8::from_str_radix(s, 16)
                    .map_err(|_| io::Error::other("shop_categories.tsv invalid hex byte"))?;
                bytes.push(b);
            }
            owned.push((cat_id, sub_id, bytes));
        }
        if owned.is_empty() {
            return Ok(None);
        }
        let refs: Vec<(u32, u32, &[u8])> = owned
            .iter()
            .map(|(c, s, b)| (*c, *s, b.as_slice()))
            .collect();
        kr_wire::kr00967::f4_shop_mypage::encode_shop_categories_675(&refs).map(Some)
    }
    #[cfg_attr(test, allow(dead_code))]
    fn read_regular_ssi1(
        path: &Path,
    ) -> io::Result<Option<kr_wire::kr00967::f4_shop_mypage::Ssi1Stream>> {
        let meta = match fs::symlink_metadata(path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        if meta.file_type().is_symlink()
            || !meta.is_file()
            || meta.len() > kr_wire::MAX_FRAME_LEN as u64
        {
            return Err(io::Error::other("invalid ssi1 cache file"));
        }
        let bytes = fs::read(path)?;
        kr_wire::kr00967::f4_shop_mypage::parse_ssi1_stream(&bytes).map(Some)
    }

    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn load(dir: &Path) -> io::Result<Self> {
        use kr_wire::kr00967::f4_shop_mypage::{
            encode_shop_packagemap_65, encode_shop_product_406, encode_shop_stock_part_64,
            encode_shop_stringtable_231, stock_bomb_index,
        };
        if dir.as_os_str().is_empty()
            || dir
                .components()
                .any(|part| matches!(part, Component::ParentDir))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid f4_shop_ssi1_dir path",
            ));
        }
        for parent in dir
            .ancestors()
            .skip(1)
            .filter(|p| !p.as_os_str().is_empty())
        {
            let meta = fs::symlink_metadata(parent)?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "f4_shop_ssi1_dir parents must be directories without symlinks",
                ));
            }
        }
        let dir_meta = fs::symlink_metadata(dir)?;
        if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
            return Err(io::Error::other(
                "f4_shop_ssi1_dir must be a real directory",
            ));
        }
        let mut fxstock_parts = Vec::new();
        for idx in 0..10 {
            let Some(part) = Self::read_regular_ssi1(&dir.join(format!("fxstock{idx}.ini")))?
            else {
                break;
            };
            fxstock_parts.push(part);
        }
        if fxstock_parts.is_empty() {
            return Err(io::Error::other("f4_shop_ssi1_dir missing fxstock0.ini"));
        }
        // KR 00967 has zero direct-buy Dragoni (item_id=150151) rows, and hides
        // Basket Egg hammers (`150443` / `150444`) under tab `[255, 0]` with
        // draw-only flag `0x20000000` and Cash currency. Promote them into
        // free/Lucci direct-buy tabs (`[0, 5]` matches Magic Marble hammers).
        const DRAGONI_FREE_STOCK_KEY: u32 = 3_620_176;
        const SPECIAL_HAMMER_X1_STOCK_KEY: u32 = 1_500_590;
        const SPECIAL_HAMMER_X10_STOCK_KEY: u32 = 1_500_591;
        const PLUS_HAMMER_X1_STOCK_KEY: u32 = 1_500_592;
        const PLUS_HAMMER_X10_STOCK_KEY: u32 = 1_500_593;
        const COUPON_HAMMER_X3_STOCK_KEY: u32 = 1_600_579;
        const COUPON_HAMMER_X5_STOCK_KEY: u32 = 1_501_440;
        const BLUE_HAMMER_X1_STOCK_KEY: u32 = 1_601_121;
        const BLUE_HAMMER_X10_STOCK_KEY: u32 = 1_601_123;
        const BLUE_PLUS_HAMMER_X1_STOCK_KEY: u32 = 1_601_124;
        const BLUE_PLUS_HAMMER_X10_STOCK_KEY: u32 = 1_601_126;
        const HEART_HAMMER_X1_STOCK_KEY: u32 = 1_500_443;
        const HEART_HAMMER_X10_STOCK_KEY: u32 = 1_500_445;
        const HEART_PLUS_HAMMER_X1_STOCK_KEY: u32 = 1_500_446;
        const HEART_PLUS_HAMMER_X10_STOCK_KEY: u32 = 1_500_448;
        const PREMIUM_HAMMER_X1_STOCK_KEY: u32 = 1_600_555;
        const PREMIUM_HAMMER_X10_STOCK_KEY: u32 = 1_600_557;
        const XMAS_HAMMER_X1_STOCK_KEY: u32 = 1_600_730;
        const XMAS_HAMMER_X10_STOCK_KEY: u32 = 1_600_731;
        const BINGBING_GOLDEN_STOCK_KEY: u32 = 8_000_141;
        const BINGBING_GLORY_STOCK_KEY: u32 = 8_000_281;
        const BINGBING_GAMMA_STOCK_KEY: u32 = 8_000_140;
        for part in &mut fxstock_parts {
            *part = kr_wire::kr00967::f4_shop_mypage::rewrite_fxstock_stream(
                part,
                |key, price, ref_price, currency| {
                    let patch = match key {
                        DRAGONI_FREE_STOCK_KEY => (0, 0, 0, Some([1, 7]), None),
                        // Set popularity (`tail[19..23]`) above stock max (425) so all
                        // promoted Lucci Egg Hammers sit at the top of `Đề xuất -> VÀNG`.
                        SPECIAL_HAMMER_X1_STOCK_KEY => (900, 900, 1, Some([0, 5]), Some(999)),
                        PLUS_HAMMER_X1_STOCK_KEY => (1_200, 1_200, 1, Some([0, 5]), Some(998)),
                        SPECIAL_HAMMER_X10_STOCK_KEY => (9_000, 9_000, 1, Some([0, 5]), Some(997)),
                        PLUS_HAMMER_X10_STOCK_KEY => (12_000, 12_000, 1, Some([0, 5]), Some(996)),
                        COUPON_HAMMER_X3_STOCK_KEY => (2_700, 2_700, 1, Some([0, 5]), Some(995)),
                        COUPON_HAMMER_X5_STOCK_KEY => (4_500, 4_500, 1, Some([0, 5]), Some(994)),
                        BLUE_HAMMER_X1_STOCK_KEY => (900, 900, 1, Some([0, 5]), Some(993)),
                        BLUE_HAMMER_X10_STOCK_KEY => (9_000, 9_000, 1, Some([0, 5]), Some(992)),
                        BLUE_PLUS_HAMMER_X1_STOCK_KEY => (1_200, 1_200, 1, Some([0, 5]), Some(991)),
                        BLUE_PLUS_HAMMER_X10_STOCK_KEY => {
                            (12_000, 12_000, 1, Some([0, 5]), Some(990))
                        }
                        HEART_HAMMER_X1_STOCK_KEY => (900, 900, 1, Some([0, 5]), Some(989)),
                        HEART_HAMMER_X10_STOCK_KEY => (9_000, 9_000, 1, Some([0, 5]), Some(988)),
                        HEART_PLUS_HAMMER_X1_STOCK_KEY => {
                            (1_200, 1_200, 1, Some([0, 5]), Some(987))
                        }
                        HEART_PLUS_HAMMER_X10_STOCK_KEY => {
                            (12_000, 12_000, 1, Some([0, 5]), Some(986))
                        }
                        PREMIUM_HAMMER_X1_STOCK_KEY => (1_800, 1_800, 1, Some([0, 5]), Some(985)),
                        PREMIUM_HAMMER_X10_STOCK_KEY => {
                            (18_000, 18_000, 1, Some([0, 5]), Some(984))
                        }
                        XMAS_HAMMER_X1_STOCK_KEY => (1_500, 1_500, 1, Some([0, 5]), Some(983)),
                        XMAS_HAMMER_X10_STOCK_KEY => (15_000, 15_000, 1, Some([0, 5]), Some(982)),
                        BINGBING_GOLDEN_STOCK_KEY => (1_500, 1_500, 1, Some([0, 5]), Some(981)),
                        BINGBING_GLORY_STOCK_KEY => (1_000, 1_000, 1, Some([0, 5]), Some(980)),
                        BINGBING_GAMMA_STOCK_KEY => (1_000, 1_000, 1, Some([0, 5]), Some(979)),
                        _ => (price, ref_price, currency, None, None),
                    };
                    kr_wire::kr00967::f4_shop_mypage::FxStockRecordPatch {
                        price: patch.0,
                        ref_price: patch.1,
                        currency: patch.2,
                        enabled: true,
                        direct_buy_tab: patch.3,
                        popularity_rank: patch.4,
                    }
                },
            )?;
        }
        let total_parts = u32::try_from(fxstock_parts.len())
            .map_err(|_| io::Error::other("fxstock part count out of range"))?;
        let mut lucci_prices = std::collections::HashMap::new();
        let mut cash_prices = std::collections::HashMap::new();
        let mut item_ids_by_key = std::collections::HashMap::new();
        let mut meta_by_key = std::collections::HashMap::new();
        let mut sys_items_by_id = std::collections::BTreeMap::<
            u32,
            kr_wire::kr00967::f4_shop_mypage::SysItemCatalogRecord,
        >::new();
        for (idx, part) in fxstock_parts.iter().enumerate() {
            encode_shop_stock_part_64(total_parts, idx as u32, &part.stream_bytes)?;
            for entry in kr_wire::kr00967::f4_shop_mypage::parse_fxstock_prices(&part.stream_bytes)
                .unwrap_or_default()
            {
                if entry.currency == 1 {
                    lucci_prices.insert(entry.key, entry.price);
                } else if entry.currency == 0 {
                    cash_prices.insert(entry.key, entry.price);
                }
            }
            for (key, item_id) in
                kr_wire::kr00967::f4_shop_mypage::parse_fxstock_item_ids(&part.stream_bytes)
                    .unwrap_or_default()
            {
                item_ids_by_key.insert(key, item_id);
            }
            for meta in kr_wire::kr00967::f4_shop_mypage::parse_fxstock_metas(&part.stream_bytes)
                .unwrap_or_default()
            {
                let decoded_name = kr_wire::kr00967::text949x::decode(&meta.name)
                    .unwrap_or_else(|_| String::from_utf8_lossy(&meta.name).into_owned())
                    .trim()
                    .to_owned();
                meta_by_key.entry(meta.key).or_insert(AdminShopStockMeta {
                    sku_id: format!("kr-item-{}", meta.key),
                    item_key: meta.key,
                    sys_item_id: meta.item_id,
                    item_type: meta.item_type,
                    bundle_count: meta.bundle_count.max(1),
                    price: meta.price,
                    ref_price: meta.ref_price,
                    currency: meta.currency,
                    name: decoded_name,
                });
            }
            for (mut rec, tab) in
                kr_wire::kr00967::f4_shop_mypage::parse_fxstock_sysitems_with_tabs(
                    &part.stream_bytes,
                )
                .unwrap_or_default()
            {
                // KR 00967 CSysItem case 10 (`0x011DFF23 -> 0x01169440 -> 0x00B98CF0`):
                // `field_68` is the slot layer (`01`=Nền, `04`=Cờ, `06`=Sàn, `07`=H.ứng)
                // and `field_56` is the 1-based deco ID (`Icon/Slot%02d_%04dIcon`).
                // KR 00967 My Page also uses `field_68` for the four clickable tiles.
                // `fxstock` omits the per-item deco ID, so keep `field_56` inside the
                // verified contiguous `EmoTE` `1..=50` range rather than invalid `0`.
                if rec.item_type == 10
                    && matches!(tab, [3, 2..=5])
                    && matches!(rec.icon.as_slice(), b"Icon/SlotDeco" | b"Item/SlotDeco")
                {
                    if rec.field_56 == 0 {
                        rec.field_68 = [1, 4, 6, 7][usize::from(tab[1] - 2)];
                        rec.field_56 = 1 + (rec.item_id % 50);
                    }
                    sys_items_by_id.insert(rec.item_id, rec);
                    continue;
                }
                // 36296 occurs with a generic icon both before and after Bomb059.
                // Keep the first numbered row for both catalog and worn gear.
                let numbered_bomb = rec.item_type == 14
                    && stock_bomb_index(&rec.icon).is_some()
                    && sys_items_by_id.get(&rec.item_id).is_some_and(|old| {
                        old.item_type == 14 && stock_bomb_index(&old.icon).is_none()
                    });
                // A generic AvatarDeco alias can precede the actual Pet icon (150151).
                // Prefer the decoded species over a placeholder, regardless of stock order.
                if numbered_bomb
                    || (rec.item_type == 19 && matches!(tab, [2, 4..=7]))
                    || (rec.item_type == 59
                        && rec.field_56 != 0
                        // Dragoni (150151) is listed first as a generic
                        // AvatarDeco row and later as the real Pet row.
                        // Prefer the decoded species regardless of the
                        // placeholder row's category.
                        && sys_items_by_id.get(&rec.item_id).is_some_and(|old| {
                            old.item_type != 59
                                || old.field_56 == 0
                                || (rec.icon.starts_with(b"Item/ItemPet")
                                    && !old.icon.starts_with(b"Item/ItemPet"))
                        }))
                {
                    sys_items_by_id.insert(rec.item_id, rec);
                } else {
                    sys_items_by_id.entry(rec.item_id).or_insert(rec);
                }
            }
        }

        // Normalize verified broken KR 00967 icon paths (`Item/PetNNN`, `ItemHammer11/12`,
        // `ItemItemPetKey`, speaker prefixes, fishing/quest items, and case mismatches)
        // so `CSysItem` (`S->C 51`) matches `fxstock` and resolves real `.idx` sprites.
        for rec in sys_items_by_id.values_mut() {
            if let Some(normalized) = kr_wire::kr00967::f4_shop_mypage::normalize_kr00967_icon(
                rec.item_type,
                rec.item_id,
                &rec.icon,
            ) {
                rec.icon = normalized;
            }
            // `CBingBingDlg::0x12a2333 -> 0x12a2468` lists every `item_type == 34` record
            // whose `CSysItem+0x38` (`field_56`) is `0`. Mark non-ticket `type 34` items
            // (egg hammers, sandglass, DTT CD, marble keys) with `field_56 = 1` so BingBing
            // shows ONLY BingBing tickets (`ItemLottery*`). `CBasketDlg` uses `S->C 292` and
            // does not inspect `field_56`.
            if rec.item_type == 34 && !crate::f6_gachapon::is_bingbing_ticket_sys_id(rec.item_id) {
                rec.field_56 = 1;
            }
        }

        // Ensure every playable Bomber character ID (`2..=11`, `120..=131`, `150..=151`, `3000..=3004`)
        // has a `cat = 16` `CSysItem` record (`+0x38 = char_id`) so `Unlock All 100%` unlocks every character.
        if !sys_items_by_id.is_empty() {
            let covered_chars: std::collections::HashSet<u32> = sys_items_by_id
                .values()
                .filter(|r| r.item_type == 16 && r.field_56 != 0)
                .map(|r| r.field_56)
                .collect();
            for char_id in (2u32..=11)
                .chain(120..=131)
                .chain(150..=151)
                .chain(3000..=3004)
            {
                if covered_chars.contains(&char_id) {
                    continue;
                }
                let mut synth_id = 990_000u32.saturating_add(char_id);
                while sys_items_by_id.contains_key(&synth_id) {
                    synth_id = synth_id.saturating_add(1);
                }
                let (field_68, field_80) = if (8..=11).contains(&char_id) {
                    (char_id, 3)
                } else {
                    (0, 0)
                };
                sys_items_by_id.insert(
                    synth_id,
                    kr_wire::kr00967::f4_shop_mypage::SysItemCatalogRecord {
                        item_id: synth_id,
                        item_type: 16,
                        icon: b"Item/Bomber2".to_vec(),
                        field_56: char_id,
                        field_68,
                        field_80,
                        name: format!("Bomber {char_id}").into_bytes(),
                        rarity_grade: 0,
                        field_128: 0,
                        field_140: 0,
                    },
                );
            }
            // Register LANBoom F6-06 SelectionBox (`item_type = 86`, `sub_1174FC0 case 86`)
            // entries into `S->C 51` so players can open them directly from MyPage (`C->S 774`).
            for (sys_id, icon, name_vi) in [
                (
                    crate::f6_gachapon::SELECTION_BOX_GENERAL_SYS_ID,
                    b"Icon/ItemBigLuckBox15".as_slice(),
                    "Hộp chọn quà LANBoom",
                ),
                (
                    crate::f6_gachapon::SELECTION_BOX_BOMB_SYS_ID,
                    b"Icon/ItemBigLuckBox03".as_slice(),
                    "Hộp chọn bom nước",
                ),
            ] {
                let encoded_name = kr_wire::kr00967::text949x::encode(name_vi)
                    .unwrap_or_else(|_| name_vi.as_bytes().to_vec());
                sys_items_by_id.entry(sys_id).or_insert_with(|| {
                    kr_wire::kr00967::f4_shop_mypage::SysItemCatalogRecord {
                        item_id: sys_id,
                        item_type: 86,
                        icon: icon.to_vec(),
                        field_56: 0,
                        field_68: 0,
                        field_80: 0,
                        name: encoded_name,
                        rarity_grade: 0,
                        field_128: 0,
                        field_140: 0,
                    }
                });
            }
            // Register LANBoom F6-09 CAPass currency & Pass Plus display entries into `S->C 51`:
            // - `700_200` (`item_type = 100`): recognized as Lucci balance by `sub_94A820`
            // - `700_201` (`item_type = 1`): stackable `Xu Boom Pass` earned in Pass tiers
            // - `700_202` (`item_type = 1`): `Boom Pass Plus` unlock card in Pass Coin Shop
            for (sys_id, item_type, icon, name_vi) in [
                (
                    crate::f6_capass::CAPASS_LUCCI_CURRENCY_SYS_ID,
                    100u8,
                    b"Item/CApassCoin".as_slice(),
                    "Vàng (Lucci)",
                ),
                (
                    crate::f6_capass::CAPASS_COIN_SYS_ID,
                    1u8,
                    b"Item/CApassCoin".as_slice(),
                    "Xu Boom Pass",
                ),
                (
                    crate::f6_capass::CAPASS_PLUS_UNLOCK_SYS_ID,
                    1u8,
                    b"Item/CAPassPlus".as_slice(),
                    "Boom Pass Plus",
                ),
                (
                    crate::f6_ccfesta::FESTA_VOTE_TICKET_SYS_ID,
                    87u8,
                    b"Icon/IconEventItem_G".as_slice(),
                    "Phiếu bình chọn Lễ hội",
                ),
            ] {
                let encoded_name = kr_wire::kr00967::text949x::encode(name_vi)
                    .unwrap_or_else(|_| name_vi.as_bytes().to_vec());
                sys_items_by_id.entry(sys_id).or_insert_with(|| {
                    kr_wire::kr00967::f4_shop_mypage::SysItemCatalogRecord {
                        item_id: sys_id,
                        item_type,
                        icon: icon.to_vec(),
                        field_56: 0,
                        field_68: 0,
                        field_80: 0,
                        name: encoded_name,
                        rarity_grade: 0,
                        field_128: 0,
                        field_140: 0,
                    }
                });
            }

            // Register client-only KR 00967 sprites (`CharTE`/`EmoTE`/`fx` entries with no
            // `fxstock0..3.ini` row, e.g. `Bomb147`, `Bomb219`) into `S->C 51` under `900_000..`
            // so BingBing rewards display and equip natively without patching `CA.exe`.
            for entry in crate::f6_hidden_rewards::BINGBING_CLIENT_ONLY_POOL {
                sys_items_by_id.entry(entry.sys_item_id).or_insert_with(|| {
                    let encoded_name = kr_wire::kr00967::text949x::encode(entry.label_vi)
                        .unwrap_or_else(|_| entry.label_en.to_vec());
                    kr_wire::kr00967::f4_shop_mypage::SysItemCatalogRecord {
                        item_id: entry.sys_item_id,
                        item_type: entry.item_type,
                        icon: entry.icon.to_vec(),
                        field_56: entry.field_56,
                        field_68: entry.field_68,
                        field_80: entry.field_80,
                        name: encoded_name,
                        rarity_grade: 0,
                        field_128: 0,
                        field_140: 0,
                    }
                });
            }

            crate::kr00967_catalog_validator::validate_character_catalog(&sys_items_by_id)?;
        }

        let bomber_unlock_sys_ids: Vec<u32> = sys_items_by_id
            .values()
            .filter(|r| r.item_type == 16 && r.field_56 != 0)
            .map(|r| r.item_id)
            .collect();

        let mut preview_candidates: Vec<AdminShopStockMeta> = meta_by_key
            .values()
            .filter(|m| m.item_key != 0 && m.sys_item_id != 0 && !m.name.is_empty())
            .cloned()
            .collect();
        preview_candidates.sort_by_key(|m| (m.currency == 0, m.item_key));
        let mut admin_preview_items = Vec::with_capacity(240);
        // Include up to 120 Lucci items + up to 120 Cash (XU) items so Admin dropdowns cover both currencies!
        let mut lucci_cnt = 0usize;
        let mut cash_cnt = 0usize;
        for item in preview_candidates {
            if item.currency == 1 && lucci_cnt < 120 {
                lucci_cnt += 1;
                admin_preview_items.push(item);
            } else if item.currency == 0 && item.price > 0 && cash_cnt < 120 {
                cash_cnt += 1;
                admin_preview_items.push(item);
            }
            if lucci_cnt >= 120 && cash_cnt >= 120 {
                break;
            }
        }

        let sys_item_51_packets = if sys_items_by_id.is_empty() {
            Vec::new()
        } else {
            let records: Vec<_> = sys_items_by_id.values().cloned().collect();
            kr_wire::kr00967::f4_shop_mypage::encode_sys_item_catalog_51_packets(&records, 1500)?
        };
        let packagemap = Self::read_regular_ssi1(&dir.join("packagemap.ini"))?;
        if let Some(stream) = &packagemap {
            encode_shop_packagemap_65(&stream.stream_bytes)?;
        }
        let stringtable = Self::read_regular_ssi1(&dir.join("stringtable.ini"))?;
        if let Some(stream) = &stringtable {
            encode_shop_stringtable_231(&stream.stream_bytes)?;
        }
        let product = Self::read_regular_ssi1(&dir.join("product.ini"))?;
        if let Some(stream) = &product {
            encode_shop_product_406(&stream.stream_bytes)?;
        }
        let shop_categories_675_wire =
            match Self::read_shop_categories_675(&dir.join("shop_categories.ini"))? {
                Some(wire) => Some(wire),
                None => Self::read_shop_categories_675(&dir.join("shop_categories.tsv"))?,
            };
        let base_checksums: Vec<u32> = fxstock_parts.iter().map(|p| p.stream_checksum).collect();
        let initial_effective: std::collections::HashMap<u32, EffectiveShopItemState> = meta_by_key
            .values()
            .map(|m| {
                (
                    m.item_key,
                    EffectiveShopItemState {
                        price: m.price,
                        ref_price: m.ref_price,
                        currency: m.currency,
                        enabled: true,
                        discount_percent: 0,
                    },
                )
            })
            .collect();
        let pricing_overlay = Arc::new(std::sync::RwLock::new(ShopPricingOverlay {
            rules_revision: 0,
            last_db_poll_unix: 0,
            overrides: std::collections::BTreeMap::new(),
            campaigns: Vec::new(),
            cached_key: Some((0, Vec::new())),
            effective_parts: Arc::new(fxstock_parts.clone()),
            effective_checksums: base_checksums,
            effective_by_key: initial_effective,
        }));
        Ok(Self {
            fxstock_parts,
            packagemap,
            stringtable,
            product,
            lucci_prices,
            cash_prices,
            item_ids_by_key,
            sys_items_by_id,
            meta_by_key,
            admin_preview_items,
            bomber_unlock_sys_ids,
            sys_item_51_packets,
            shop_categories_675_wire,
            pricing_overlay,
            database_path: Arc::new(std::sync::OnceLock::new()),
        })
    }

    pub(crate) fn now_unix_secs() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1_735_689_600, |d| {
                i64::try_from(d.as_secs()).unwrap_or(1_735_689_600)
            })
    }

    fn active_campaigns_at(
        campaigns: &[crate::accounts::ShopSaleCampaignRecord],
        now_unix: i64,
    ) -> Vec<&crate::accounts::ShopSaleCampaignRecord> {
        campaigns
            .iter()
            .filter(|c| c.enabled && now_unix >= c.start_utc && now_unix < c.end_utc)
            .collect()
    }

    fn active_campaign_sig(
        campaigns: &[crate::accounts::ShopSaleCampaignRecord],
        now_unix: i64,
    ) -> Vec<(i64, u8)> {
        let mut sig: Vec<(i64, u8)> = Self::active_campaigns_at(campaigns, now_unix)
            .into_iter()
            .map(|c| (c.id, c.discount_percent))
            .collect();
        sig.sort_unstable();
        sig
    }

    fn compute_item_state(
        item_key: u32,
        orig_price: u32,
        orig_ref_price: u32,
        orig_currency: u8,
        overrides: &std::collections::BTreeMap<u32, crate::accounts::ShopItemOverrideRecord>,
        active_campaigns: &[&crate::accounts::ShopSaleCampaignRecord],
    ) -> EffectiveShopItemState {
        let (enabled, currency, base_price, mut ref_price) =
            if let Some(ov) = overrides.get(&item_key) {
                (ov.enabled, ov.currency.min(1), ov.price, ov.ref_price)
            } else {
                (true, orig_currency.min(1), orig_price, orig_ref_price)
            };
        if !enabled {
            return EffectiveShopItemState {
                price: base_price,
                ref_price,
                currency,
                enabled: false,
                discount_percent: 0,
            };
        }
        let mut max_discount = 0u8;
        for camp in active_campaigns {
            let matches_scope = match camp.target_scope.as_str() {
                "all" => true,
                "lucci" => currency == 1,
                "cash" => currency == 0,
                "items" => {
                    camp.item_keys.binary_search(&item_key).is_ok()
                        || camp.item_keys.contains(&item_key)
                }
                _ => false,
            };
            if matches_scope && camp.discount_percent > max_discount {
                max_discount = camp.discount_percent.min(100);
            }
        }
        let price = if max_discount > 0 && base_price > 0 {
            ref_price = ref_price.max(base_price);
            u32::try_from(
                (u64::from(base_price) * u64::from(100u8.saturating_sub(max_discount))) / 100,
            )
            .unwrap_or(base_price)
        } else {
            base_price
        };
        EffectiveShopItemState {
            price,
            ref_price,
            currency,
            enabled: true,
            discount_percent: max_discount,
        }
    }

    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn attach_database(&self, db: PathBuf) {
        let _ = self.database_path.set(db.clone());
        if let Ok(store) = Store::open_existing(&db) {
            self.sync_from_store(&store, Self::now_unix_secs());
        }
    }

    pub(crate) fn sync_from_store(&self, store: &Store, now_unix: i64) {
        let Ok(ov_list) = store.list_shop_item_overrides() else {
            return;
        };
        let Ok(campaigns) = store.list_shop_sale_campaigns() else {
            return;
        };
        let mut ov_map = std::collections::BTreeMap::new();
        for ov in ov_list {
            ov_map.insert(ov.item_key, ov);
        }
        if let Ok(mut guard) = self.pricing_overlay.write() {
            guard.last_db_poll_unix = now_unix;
            if guard.overrides != ov_map || guard.campaigns != campaigns {
                guard.rules_revision = guard.rules_revision.wrapping_add(1).max(1);
                guard.overrides = ov_map;
                guard.campaigns = campaigns;
                guard.cached_key = None;
            }
        }
        let _ = self.ensure_overlay_at(now_unix);
    }

    fn ensure_overlay_at(
        &self,
        now_unix: i64,
    ) -> Arc<Vec<kr_wire::kr00967::f4_shop_mypage::Ssi1Stream>> {
        if let Some(db) = self.database_path.get() {
            let need_poll = self
                .pricing_overlay
                .read()
                .ok()
                .is_some_and(|g| (now_unix - g.last_db_poll_unix).abs() >= 2);
            if need_poll
                && let Ok(store) = Store::open_existing(db)
                && let (Ok(ov_list), Ok(campaigns)) = (
                    store.list_shop_item_overrides(),
                    store.list_shop_sale_campaigns(),
                )
            {
                let mut ov_map = std::collections::BTreeMap::new();
                for ov in ov_list {
                    ov_map.insert(ov.item_key, ov);
                }
                if let Ok(mut guard) = self.pricing_overlay.write() {
                    guard.last_db_poll_unix = now_unix;
                    if guard.overrides != ov_map || guard.campaigns != campaigns {
                        guard.rules_revision = guard.rules_revision.wrapping_add(1).max(1);
                        guard.overrides = ov_map;
                        guard.campaigns = campaigns;
                        guard.cached_key = None;
                    }
                }
            }
        }

        if let Ok(guard) = self.pricing_overlay.read() {
            let sig = (
                guard.rules_revision,
                Self::active_campaign_sig(&guard.campaigns, now_unix),
            );
            if guard.cached_key.as_ref() == Some(&sig) {
                return guard.effective_parts.clone();
            }
        }

        let Ok(mut guard) = self.pricing_overlay.write() else {
            return Arc::new(self.fxstock_parts.clone());
        };
        let sig = (
            guard.rules_revision,
            Self::active_campaign_sig(&guard.campaigns, now_unix),
        );
        if guard.cached_key.as_ref() == Some(&sig) {
            return guard.effective_parts.clone();
        }

        let active = Self::active_campaigns_at(&guard.campaigns, now_unix);
        let mut effective_by_key = std::collections::HashMap::with_capacity(self.meta_by_key.len());
        for (&key, meta) in &self.meta_by_key {
            effective_by_key.insert(
                key,
                Self::compute_item_state(
                    key,
                    meta.price,
                    meta.ref_price,
                    meta.currency,
                    &guard.overrides,
                    &active,
                ),
            );
        }

        let mut new_parts = Vec::with_capacity(self.fxstock_parts.len());
        for part in &self.fxstock_parts {
            let rewritten = kr_wire::kr00967::f4_shop_mypage::rewrite_fxstock_stream(
                part,
                |key, orig_p, orig_rp, orig_c| {
                    let st = Self::compute_item_state(
                        key,
                        orig_p,
                        orig_rp,
                        orig_c,
                        &guard.overrides,
                        &active,
                    );
                    effective_by_key.entry(key).or_insert(st);
                    kr_wire::kr00967::f4_shop_mypage::FxStockRecordPatch {
                        price: st.price,
                        ref_price: st.ref_price,
                        currency: st.currency,
                        enabled: st.enabled,
                        direct_buy_tab: None,
                        popularity_rank: None,
                    }
                },
            )
            .unwrap_or_else(|_| part.clone());
            new_parts.push(rewritten);
        }

        let checksums: Vec<u32> = new_parts.iter().map(|p| p.stream_checksum).collect();
        let parts_arc = Arc::new(new_parts);
        guard.effective_parts = parts_arc.clone();
        guard.effective_checksums = checksums;
        guard.effective_by_key = effective_by_key;
        guard.cached_key = Some(sig);
        parts_arc
    }

    pub(crate) fn effective_fxstock_parts(
        &self,
    ) -> Arc<Vec<kr_wire::kr00967::f4_shop_mypage::Ssi1Stream>> {
        self.ensure_overlay_at(Self::now_unix_secs())
    }

    pub(crate) fn fxstock_checksums(&self) -> Vec<u32> {
        let parts = self.effective_fxstock_parts();
        parts.iter().map(|part| part.stream_checksum).collect()
    }

    pub(crate) fn effective_item_state(&self, item_key: u32) -> Option<EffectiveShopItemState> {
        let _ = self.ensure_overlay_at(Self::now_unix_secs());
        if let Ok(guard) = self.pricing_overlay.read()
            && let Some(&st) = guard.effective_by_key.get(&item_key)
        {
            return Some(st);
        }
        if let Some(&p) = self.lucci_prices.get(&item_key) {
            return Some(EffectiveShopItemState {
                price: p,
                ref_price: 0,
                currency: 1,
                enabled: true,
                discount_percent: 0,
            });
        }
        if let Some(&p) = self.cash_prices.get(&item_key) {
            return Some(EffectiveShopItemState {
                price: p,
                ref_price: 0,
                currency: 0,
                enabled: true,
                discount_percent: 0,
            });
        }
        None
    }

    pub(crate) fn lucci_price(&self, item_key: u32) -> Option<u32> {
        self.effective_item_state(item_key)
            .filter(|st| st.enabled && st.currency == 1)
            .map(|st| st.price)
    }

    pub(crate) fn cash_price(&self, item_key: u32) -> Option<u32> {
        self.effective_item_state(item_key)
            .filter(|st| st.enabled && st.currency == 0)
            .map(|st| st.price)
    }

    pub(crate) fn has_stock_key(&self, item_key: u32) -> bool {
        let exists = self.lucci_prices.contains_key(&item_key)
            || self.cash_prices.contains_key(&item_key)
            || self.item_ids_by_key.contains_key(&item_key);
        if !exists {
            return false;
        }
        self.effective_item_state(item_key)
            .is_none_or(|st| st.enabled)
    }

    pub(crate) fn search_admin_items(
        &self,
        query: &str,
        currency_filter: Option<u8>,
        overridden_only: bool,
        limit: usize,
        now_unix: i64,
    ) -> (usize, usize, Vec<AdminShopCatalogRow>) {
        let _ = self.ensure_overlay_at(now_unix);
        let q_lower = query.trim().to_lowercase();
        let cap = limit.clamp(1, 500);
        let total_catalog = self.meta_by_key.len();
        let Ok(guard) = self.pricing_overlay.read() else {
            return (total_catalog, 0, Vec::new());
        };
        let mut keys: Vec<u32> = self.meta_by_key.keys().copied().collect();
        keys.sort_unstable();
        let mut total_matching = 0usize;
        let mut rows = Vec::with_capacity(cap.min(128));
        for key in keys {
            let Some(meta) = self.meta_by_key.get(&key) else {
                continue;
            };
            let ov_opt = guard.overrides.get(&key);
            if overridden_only && ov_opt.is_none() {
                continue;
            }
            let eff = guard
                .effective_by_key
                .get(&key)
                .copied()
                .unwrap_or(EffectiveShopItemState {
                    price: meta.price,
                    ref_price: meta.ref_price,
                    currency: meta.currency,
                    enabled: true,
                    discount_percent: 0,
                });
            if let Some(cf) = currency_filter
                && eff.currency != cf
            {
                continue;
            }
            if !q_lower.is_empty() {
                let key_str = key.to_string();
                let sys_str = meta.sys_item_id.to_string();
                let matches_q = meta.name.to_lowercase().contains(&q_lower)
                    || key_str.contains(&q_lower)
                    || sys_str.contains(&q_lower)
                    || meta.sku_id.to_lowercase().contains(&q_lower);
                if !matches_q {
                    continue;
                }
            }
            total_matching += 1;
            if rows.len() < cap {
                rows.push(AdminShopCatalogRow {
                    sku_id: meta.sku_id.clone(),
                    item_key: meta.item_key,
                    sys_item_id: meta.sys_item_id,
                    item_type: meta.item_type,
                    bundle_count: meta.bundle_count,
                    name: meta.name.clone(),
                    base_price: meta.price,
                    base_ref_price: meta.ref_price,
                    base_currency: meta.currency,
                    effective_price: eff.price,
                    effective_ref_price: eff.ref_price,
                    effective_currency: eff.currency,
                    enabled: eff.enabled,
                    has_override: ov_opt.is_some(),
                    override_note: ov_opt.map(|o| o.note.clone()).unwrap_or_default(),
                    active_discount_percent: eff.discount_percent,
                });
            }
        }
        (total_catalog, total_matching, rows)
    }

    pub(crate) fn stock_meta(&self, item_key: u32) -> Option<&AdminShopStockMeta> {
        self.meta_by_key.get(&item_key)
    }

    pub(crate) fn stock_meta_for_sys_item_id(
        &self,
        sys_item_id: u32,
    ) -> Option<&AdminShopStockMeta> {
        self.item_key_for_sys_item_id(sys_item_id)
            .and_then(|k| self.meta_by_key.get(&k))
    }

    pub(crate) fn admin_preview_items(&self) -> &[AdminShopStockMeta] {
        &self.admin_preview_items
    }

    pub(crate) fn bomber_unlock_sys_ids(&self) -> &[u32] {
        &self.bomber_unlock_sys_ids
    }

    pub(crate) fn sys_item_id(&self, item_key: u32) -> Option<u32> {
        self.item_ids_by_key.get(&item_key).copied()
    }

    pub(crate) fn item_key_for_sys_item_id(&self, sys_item_id: u32) -> Option<u32> {
        self.all_item_keys_for_sys_item_id(sys_item_id)
            .into_iter()
            .next()
    }

    pub(crate) fn all_item_keys_for_sys_item_id(&self, sys_item_id: u32) -> Vec<u32> {
        let mut keys: Vec<u32> = self
            .item_ids_by_key
            .iter()
            .filter_map(|(&k, &v)| (v == sys_item_id).then_some(k))
            .collect();
        keys.sort_unstable();
        keys
    }

    pub(crate) fn native_sys_id(&self, sku: &str) -> Option<u32> {
        if let Some(key) = sku.strip_prefix("kr-item-") {
            self.sys_item_id(key.parse().ok()?)
        } else {
            sku.strip_prefix("kr-sysitem-")?.parse().ok()
        }
    }

    pub(crate) fn is_bomb(&self, id: u32) -> bool {
        self.sys_items_by_id
            .get(&id)
            .is_some_and(|r| r.item_type == 14)
    }

    /// Only SlotDeco selectors with an observed, clickable My Page tile.
    pub(crate) fn decor_tile(&self, id: u32) -> Option<u8> {
        self.sys_items_by_id
            .get(&id)
            .filter(|rec| rec.item_type == 10 && matches!(rec.field_68, 1 | 4 | 6 | 7))
            .map(|rec| 219 + rec.field_68 as u8)
    }

    pub(crate) fn uses_cosmetic_subslot(&self, id: u32) -> bool {
        self.sys_items_by_id
            .get(&id)
            .is_some_and(|r| matches!(r.item_type, 4 | 5 | 6 | 10 | 12 | 18 | 19 | 28 | 29))
    }

    pub(crate) fn is_battle_slot_item(&self, id: u32) -> bool {
        self.sys_items_by_id
            .get(&id)
            .is_some_and(|r| r.item_type == 1)
    }

    /// Mirrors KR 00967 `CA.exe 0x11e8a20` stackable consumable `item_type` table.
    pub(crate) fn is_stackable_sys_item(&self, id: u32) -> bool {
        self.sys_items_by_id.get(&id).is_some_and(|r| {
            matches!(
                r.item_type,
                1 | 15
                    | 34
                    | 37
                    | 38
                    | 40
                    | 45
                    | 46
                    | 47
                    | 49
                    | 53
                    | 54
                    | 55
                    | 56
                    | 60
                    | 61
                    | 63
                    | 64
                    | 66
                    | 68
                    | 70
                    | 74
                    | 80
                    | 81
                    | 82
                    | 83
                    | 84
                    | 86
            )
        })
    }

    /// LevelChanger in slot 218 changes the room medal only. Both durations
    /// of each stock item resolve to the same sysitem; 217 is a separate badge.
    pub(crate) fn room_level_delta(
        &self,
        equipped: &[crate::accounts::EquippedItem],
    ) -> Option<i16> {
        let eq = equipped.iter().find(|eq| eq.slot == "kr-slot-t6-218")?;
        let rec = self.sys_items_by_id.get(&self.native_sys_id(&eq.sku_id)?)?;
        if rec.item_type != 6 || rec.icon != b"Shop/LevelChanger" {
            return None;
        }
        let index = rec.item_id.checked_sub(95)?;
        [-15, -30, -45, -90, 15, 30, 45, 90]
            .get(index as usize)
            .copied()
    }

    /// Fanfare uses the 106 prefix, not a Slot backdrop. Match the native
    /// subslot and icon; field_56 alone can be zero for an unknown icon.
    pub(crate) fn room_fanfare(&self, equipped: &[crate::accounts::EquippedItem]) -> Option<u16> {
        let eq = equipped.iter().find(|eq| eq.slot == "kr-slot-t4-216")?;
        let rec = self.sys_items_by_id.get(&self.native_sys_id(&eq.sku_id)?)?;
        let index = rec.icon.strip_prefix(b"Item/Fanfare")?;
        if rec.item_type != 4 || index.len() != 3 || !index.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let id = std::str::from_utf8(index).ok()?.parse::<u16>().ok()?;
        (id < 999 && u32::from(id) == rec.field_56).then_some(id)
    }

    /// Equipped `IDDeco` (`item_type == 18`, `IDDeco_C%04d`) carried at
    /// `UserSimpleInfo + 0xCC` in `S->C 106` (`0x00D2DAA0 -> 0x01276D80`).
    pub(crate) fn room_id_deco(&self, equipped: &[crate::accounts::EquippedItem]) -> u32 {
        for eq in equipped {
            let Some(sys_id) = self.native_sys_id(&eq.sku_id) else {
                continue;
            };
            let Some(rec) = self.sys_items_by_id.get(&sys_id) else {
                continue;
            };
            if rec.item_type != 18 {
                continue;
            }
            if rec.field_56 > 0 {
                return rec.field_56;
            }
            let icon_str = std::str::from_utf8(&rec.icon).unwrap_or("");
            let digits: String = icon_str
                .chars()
                .rev()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            if let Ok(id) = digits.parse::<u32>()
                && id > 0
            {
                return id;
            }
        }
        0
    }

    pub(crate) fn project_equipped_accessories<'a>(
        &self,
        skus: impl IntoIterator<Item = &'a str>,
    ) -> kr_wire::kr00967::SlotAccessoryPacket {
        let sku_list: Vec<&str> = skus.into_iter().collect();
        let mut out =
            kr_wire::kr00967::SlotAccessoryPacket::from_equipped_skus(sku_list.iter().copied());
        for sku in sku_list {
            let Some(sys_id) = self.native_sys_id(sku) else {
                continue;
            };
            let Some(rec) = self.sys_items_by_id.get(&sys_id) else {
                continue;
            };
            let icon_str = std::str::from_utf8(&rec.icon).unwrap_or("");
            let leaf = icon_str.strip_prefix("Item/").unwrap_or(icon_str);
            match rec.item_type {
                // CharDeco / MotionBlur (`Item/CharDeco_A0126`, `Item/C0_CharDeco_A0001`, `Item/MotionBlur`)
                12 | 20 if out.char_decos.len() < 9 => {
                    let parsed = if let Some(tail) = leaf.strip_prefix("CharDeco_") {
                        let mut bytes = tail.bytes();
                        bytes
                            .next()
                            .filter(|b| (b'A'..=b'I').contains(b))
                            .and_then(|b| {
                                tail[1..]
                                    .parse::<u32>()
                                    .ok()
                                    .filter(|&d| d > 0)
                                    .map(|d| (u32::MAX, u32::from(b - b'A'), d))
                            })
                    } else if let Some(after_c) = leaf.strip_prefix('C')
                        && let Some((var_s, tail)) = after_c.split_once("_CharDeco_")
                        && let Ok(variant) = var_s.parse::<u32>()
                        && variant < 8
                    {
                        let mut bytes = tail.bytes();
                        bytes
                            .next()
                            .filter(|b| (b'A'..=b'I').contains(b))
                            .and_then(|b| {
                                tail[1..]
                                    .parse::<u32>()
                                    .ok()
                                    .filter(|&d| d > 0)
                                    .map(|d| (variant, u32::from(b - b'A'), d))
                            })
                    } else {
                        None
                    };
                    let triple = parsed.unwrap_or({
                        if rec.item_type == 12
                            && rec.field_68 <= 8
                            && (rec.field_80 != 0 || rec.field_68 == 8)
                        {
                            (u32::MAX, rec.field_68, rec.field_80)
                        } else {
                            (u32::MAX, 0, 126)
                        }
                    });
                    if !out.char_decos.contains(&triple) {
                        out.char_decos.push(triple);
                    }
                }
                // BombDeco (`Item/Bomb` / `Item/Bomb037` / `sys_id = 20001..`)
                14 if out.bomb_decos.len() < 9 => {
                    // Use the same sprite index as S→C 51, including generic Item/Bomb icons.
                    let bomb_id = rec.field_80;
                    if !out.bomb_decos.iter().any(|&(b, _, _)| b == bomb_id) {
                        out.bomb_decos.push((bomb_id, 0, 0));
                    }
                }
                // SlotDeco / Room Slot / Badge / IDDeco / Fanfare (`O do`: cat 4, 5, 6, 10, 18, 28, 29)
                4 | 5 | 6 | 10 | 18 | 28 | 29 if out.slot_decos.len() < 9 => {
                    // LevelChanger stock rows are category 29 in KR 00967
                    // (`Item/LevelIconNNN`), not category 5.  The latter is
                    // an older local alias and left the peer projection at
                    // the default 0xFF for real level-hide items.
                    if matches!(rec.item_type, 5 | 29)
                        && out.key == 0xFF
                        && let Some(idx) = leaf
                            .strip_prefix("LevelIcon")
                            .and_then(|s| s.parse::<u8>().ok())
                            .filter(|&v| v < 0xFF)
                    {
                        out.key = idx;
                    }
                    // Slot01_0001 is an actual orange backdrop, not a placeholder.
                    // A badge, fanfare or hidden rank does not grant that backdrop.
                    // Real KR 00967 `cat = 10` rows use generic `Icon/SlotDeco` /
                    // `Item/SlotDeco` icons with `(field_68 = slot, field_56 = deco_id)`
                    // from `CSysItem` (`kr_sysitem_map.rs` / `account_serving.rs:581`).
                    let pair = leaf
                        .strip_prefix("Slot")
                        .and_then(|s| s.split_once('_'))
                        .and_then(|(sl, id)| {
                            let sl = sl.parse::<u8>().ok().filter(|&v| v <= 8)?;
                            let id = id.parse::<u16>().ok().filter(|&v| v > 0)?;
                            Some((sl, id))
                        })
                        .or_else(|| {
                            (rec.item_type == 10
                                && matches!(
                                    rec.icon.as_slice(),
                                    b"Icon/SlotDeco" | b"Item/SlotDeco"
                                )
                                && (1..=8).contains(&rec.field_68)
                                && rec.field_56 > 0
                                && rec.field_56 <= u32::from(u16::MAX))
                            .then_some((rec.field_68 as u8, rec.field_56 as u16))
                        });
                    if let Some(pair) = pair
                        && !out.slot_decos.contains(&pair)
                    {
                        out.slot_decos.push(pair);
                    }
                }
                // AvatarDeco (`Item/A<char>_<slot>_<id>`)
                19 if out.avatar_decos.len() < 9 => {
                    if let Some(rest) = leaf.strip_prefix('A')
                        && let Some((c_str, tail)) = rest.split_once('_')
                        && let Some((s_str, d_str)) = tail.split_once('_')
                        && let (Ok(c), Ok(s), Ok(d)) = (
                            c_str.parse::<u32>(),
                            s_str.parse::<u32>(),
                            d_str.parse::<u32>(),
                        )
                        && d > 0
                        && !out.avatar_decos.contains(&(c, s, d))
                    {
                        out.avatar_decos.push((c, s, d));
                    } else if leaf == "AvatarDeco" && rec.field_80 != 0 {
                        let triple = (rec.field_56, rec.field_68, rec.field_80);
                        if !out.avatar_decos.contains(&triple) {
                            out.avatar_decos.push(triple);
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    pub(crate) fn sys_item_51_packets(&self) -> &[Vec<u8>] {
        &self.sys_item_51_packets
    }

    pub(crate) fn shop_categories_675_wire(&self) -> Option<&[u8]> {
        self.shop_categories_675_wire.as_deref()
    }

    pub(crate) fn packagemap_checksum(&self) -> Option<u32> {
        self.packagemap.as_ref().map(|part| part.stream_checksum)
    }

    pub(crate) fn stringtable_checksum(&self) -> Option<u32> {
        self.stringtable.as_ref().map(|part| part.stream_checksum)
    }
}

fn load_economy_profile_file(path: &Path) -> io::Result<(EconomyPolicy, ShopCatalog)> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(io::Error::other("invalid economy_profile_path"));
    }
    let meta = fs::metadata(path)?;
    if !meta.is_file() || meta.len() > MAX_ECONOMY_PROFILE_BYTES {
        return Err(io::Error::other("economy profile file size out of bounds"));
    }
    let bytes = fs::read(path)?;
    let parsed: EconomyProfileFile = serde_json::from_slice(&bytes)
        .map_err(|_| io::Error::other("invalid economy profile json"))?;
    let _ = parsed.summary;
    Ok((parsed.economy_policy, parsed.shop_catalog))
}

fn validate_policy_path(path: &Path, policy_name: &str) -> io::Result<()> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid {policy_name} path"),
        ));
    }
    for parent in path
        .ancestors()
        .skip(1)
        .filter(|p| !p.as_os_str().is_empty())
    {
        if !fs::symlink_metadata(parent)?.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{policy_name} parents must be directories without symlinks"),
            ));
        }
    }
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{policy_name} must be a regular file without symlinks"),
        ));
    }
    Ok(())
}

impl Config {
    /// Load and validate the F3 PvE policy. An omitted profile leaves PvE disabled.
    pub fn f3_pve_policy(&self) -> io::Result<F3PvePolicy> {
        let Some(path) = self.f3_pve_policy.as_deref() else {
            return Ok(F3PvePolicy::default());
        };
        validate_policy_path(path, "f3_pve_policy")?;
        let contents = fs::read_to_string(path)?;
        serde_json::from_str(&contents)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    /// Load and validate the configured F6 event policy.
    /// If no profile is configured, all systems are disabled.
    pub fn f6_event_policy(&self) -> io::Result<F6EventPolicy> {
        match self.read_f6_event_policy()? {
            Some(source) => F6EventPolicy::from_json_str(&source),
            None => Ok(F6EventPolicy::disabled_default()),
        }
    }

    fn read_f6_event_policy(&self) -> io::Result<Option<String>> {
        let Some(path) = self.f6_events_policy.as_deref() else {
            return Ok(None);
        };
        validate_policy_path(path, "f6_events_policy")?;
        fs::read_to_string(path).map(Some)
    }

    /// Load and validate the F4 extended policies. An omitted profile leaves
    /// all nine policies disabled.
    pub fn f4_extended_policy(&self) -> io::Result<F4ExtendedPolicyBundle> {
        let Some(path) = self.f4_extended_policy.as_deref() else {
            return Ok(F4ExtendedPolicyBundle::default());
        };
        validate_policy_path(path, "f4_extended_policy")?;
        let contents = fs::read_to_string(path)?;
        // A derived struct also accepts positional arrays. Require an object
        // and deserialize typed fields directly so duplicate keys are rejected.
        if !contents.trim_start().starts_with('{') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "f4_extended_policy must be a JSON object",
            ));
        }
        serde_json::from_str(&contents)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    /// Load and validate the configured F7 custom map policy. Omission keeps
    /// custom maps disabled with the strict built-in defaults.
    pub fn f7_custom_map_policy(&self) -> io::Result<CustomMapPolicy> {
        let Some(path) = self.f7_custom_map_policy.as_deref() else {
            return Ok(CustomMapPolicy::default());
        };
        validate_policy_path(path, "f7_custom_map_policy")?;
        let metadata = fs::metadata(path)?;
        if metadata.len() > MAX_POLICY_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "f7_custom_map_policy file size out of bounds",
            ));
        }
        let contents = fs::read(path)?;
        serde_json::from_slice(&contents)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
    }

    /// Load and validate the configured F5 social policy. Omission disables
    /// all optional social routes.
    pub fn f5_social_policy(&self) -> io::Result<F5SocialPolicy> {
        let Some(path) = self.f5_social_policy.as_deref() else {
            return Ok(F5SocialPolicy::default());
        };
        validate_policy_path(path, "f5_social_policy")?;
        F5SocialPolicy::load_from_path(path)
    }

    /// Build the optional F7 store beside the account database. Disabled or
    /// omitted policies do not create or touch a directory.
    pub(crate) fn open_custom_map_store(
        &self,
        policy: CustomMapPolicy,
    ) -> io::Result<Option<CustomMapStore>> {
        if !policy.enabled {
            return Ok(None);
        }
        // Use the full database filename so databases with the same stem do
        // not share custom maps.
        let mut root = self.database.as_os_str().to_os_string();
        root.push(".custom-maps");
        let root = PathBuf::from(root);
        // The store checks every existing path component for symlinks.
        let store = CustomMapStore::new(&root, policy)
            .map_err(|error| io::Error::other(format!("custom map startup: {error}")))?;
        platform::provision_private_dir(&root)?;
        Ok(Some(store))
    }

    /// Validated economy for the account worker; defaults stay disabled.
    #[cfg(test)]
    pub(crate) fn economy(&self) -> io::Result<EconomySettings> {
        self.economy_with_extended(self.f4_extended_policy()?)
    }

    pub(crate) fn is_english_shop(&self) -> bool {
        #[cfg(not(test))]
        {
            self.f4_shop_ssi1_dir
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .is_some_and(|s| s.ends_with("-en") || s == "en")
        }
        #[cfg(test)]
        {
            false
        }
    }

    pub(crate) fn is_vietnamese_shop(&self) -> bool {
        #[cfg(not(test))]
        {
            self.f4_shop_ssi1_dir
                .as_ref()
                .and_then(|p| p.file_name())
                .and_then(|n| n.to_str())
                .is_some_and(|s| s.ends_with("-vi") || s == "vi")
        }
        #[cfg(test)]
        {
            false
        }
    }

    fn economy_with_extended(
        &self,
        extended: F4ExtendedPolicyBundle,
    ) -> io::Result<EconomySettings> {
        let (policy, catalog) = if let Some(path) = &self.economy_profile_path {
            if self.economy_policy != EconomyPolicy::default()
                || !self.shop_catalog.items.is_empty()
            {
                return Err(io::Error::other(
                    "economy_profile_path cannot be combined with inline economy config",
                ));
            }
            load_economy_profile_file(path)?
        } else {
            (self.economy_policy.clone(), self.shop_catalog.clone())
        };
        let settings = EconomySettings::new(policy, catalog)
            .map_err(|_| io::Error::other("invalid economy policy or shop catalog"))?;
        if let Some(rules) = crate::equipment_rules::EquipmentRuleCatalog::load_optional(
            self.equipment_rules_path.as_deref(),
            settings.catalog(),
        )
        .map_err(|e| io::Error::other(format!("invalid equipment_rules_path: {e}")))?
        {
            eprintln!(
                "{}",
                serde_json::json!({
                    "event": "native_equipment_rules_shadow_loaded",
                    "source": crate::equipment_rules::SOURCE,
                    "status": crate::equipment_rules::STATUS,
                    "rules": rules.len(),
                })
            );
        }
        if settings.rewards_enabled() && !self.persist_matches {
            return Err(io::Error::other(
                "economy rewards require persisted matches",
            ));
        }
        let emit_f4_profile_23 = {
            #[cfg(not(test))]
            {
                self.emit_f4_profile_23
            }
            #[cfg(test)]
            {
                false
            }
        };
        let emit_f4_shop_20_reply = {
            #[cfg(not(test))]
            {
                self.emit_f4_shop_20_reply
            }
            #[cfg(test)]
            {
                false
            }
        };
        #[cfg(not(test))]
        if self.allow_f4_shop_521_746 && (!emit_f4_shop_20_reply || !emit_f4_profile_23) {
            return Err(io::Error::other(
                "allow_f4_shop_521_746 requires emit_f4_shop_20_reply and emit_f4_profile_23",
            ));
        }
        #[cfg(not(test))]
        if self.f4_shop_ssi1_dir.is_some() && !self.allow_f4_shop_521_746 {
            return Err(io::Error::other(
                "f4_shop_ssi1_dir requires allow_f4_shop_521_746",
            ));
        }
        if emit_f4_shop_20_reply && !emit_f4_profile_23 {
            return Err(io::Error::other(
                "emit_f4_shop_20_reply requires emit_f4_profile_23",
            ));
        }
        if (settings.rewards_enabled()
            || !settings.catalog().items.is_empty()
            || self.emit_lucci_135
            || emit_f4_profile_23
            || emit_f4_shop_20_reply
            || self.project_own291_level
            || self.unlock_all_catalog)
            && self.profile_mode != ProfileMode::DatabaseZero
        {
            return Err(io::Error::other("economy requires database profiles"));
        }
        settings
            .with_extended_policies(
                extended.booster_tickets,
                extended.level_rewards,
                extended.lucci_vault,
            )
            .map_err(|_| io::Error::other("invalid extended economy policies"))?
            .with_extended_ops_policies(
                extended.gift_coupons,
                extended.record_erasers,
                extended.upgrades,
                extended.titles,
            )
            .map_err(|_| io::Error::other("invalid extended economy operation policies"))
    }
    pub fn validate(&self) -> io::Result<()> {
        self.load_settings().map(|_| ())
    }

    fn load_settings(&self) -> io::Result<LoadedSettings> {
        let (f6, f6_runtime_policy) = if let Some(source) = self.read_f6_event_policy()? {
            // The runtime takes policy ownership; the shop keeps a separate
            // policy view. Parse both from the same read of the profile.
            (
                Some(Arc::new(F6EventPolicy::from_json_str(&source)?)),
                Some(F6EventPolicy::from_json_str(&source)?),
            )
        } else {
            (None, None)
        };
        let f3_pve_policy = Arc::new(self.f3_pve_policy()?);
        let f3_pve_registry = if f3_pve_policy.enabled {
            Arc::new(F3PveRegistry::new(*f3_pve_policy, DEFAULT_F3_PVE_MAX_ROOMS))
        } else {
            Arc::new(F3PveRegistry::default())
        };
        let f4_bundle = self.f4_extended_policy()?;
        let f4_security_kits = Arc::new(
            F4SecurityKitsRuntime::from_bundle(&f4_bundle)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?,
        );
        let f7 = self.f7_custom_map_policy()?;
        let f5 = self
            .f5_social_policy
            .as_ref()
            .map(|_| self.f5_social_policy())
            .transpose()?;
        let economy = self.economy_with_extended(f4_bundle)?;
        if let Some(backup) = &self.backup {
            backup.validate()?;
        }
        if self.enable_b4_live_probe && self.prelogin_tls.is_none() {
            return Err(io::Error::other(
                "enable_b4_live_probe requires prelogin_tls",
            ));
        }
        if let Some(tls) = &self.prelogin_tls {
            if self.profile_mode != ProfileMode::DatabaseZero || !self.patched_949x_names {
                return Err(io::Error::other("in-game TLS requires patched DB profiles"));
            }
            tls.validate()?;
        }
        if self.patched_949x_names && self.profile_mode != ProfileMode::DatabaseZero {
            return Err(io::Error::other("949x names require database profiles"));
        }
        if let Some(public) = &self.public_launcher {
            if self.profile_mode != ProfileMode::DatabaseZero {
                return Err(io::Error::other(
                    "public launcher requires database profiles",
                ));
            }
            public.validate()?;
        }
        if let Some(web_shop) = &self.web_shop {
            if self.profile_mode != ProfileMode::DatabaseZero {
                return Err(io::Error::other("web shop requires database profiles"));
            }
            if web_shop.unlock_all != self.unlock_all_catalog {
                return Err(io::Error::other(
                    "web_shop.unlock_all must match unlock_all_catalog",
                ));
            }
            web_shop.validate()?;
        }
        if ((self.persist_character || self.persist_matches)
            && self.profile_mode != ProfileMode::DatabaseZero)
            || !(30..=120).contains(&self.launch_ttl_seconds)
            || self.database == self.launch_socket
            || !(1..=64).contains(&self.worker_queue_capacity)
            || self.max_sessions.is_some_and(|n| !(1..=128).contains(&n))
            || (self.profile_mode == ProfileMode::Fixed && self.max_sessions.is_some())
            || self.diagnostic_identity_strings.len() > 8
        {
            return Err(io::Error::other("invalid account serving bounds"));
        }
        for path in [&self.database, &self.launch_socket] {
            if !path.is_absolute()
                || path
                    .components()
                    .any(|c| matches!(c, std::path::Component::ParentDir))
            {
                return Err(io::Error::other(
                    "account paths must be absolute trusted paths",
                ));
            }
            let parent = path
                .parent()
                .ok_or_else(|| io::Error::other("account parent missing"))?;
            platform::private_dir(parent)?;
        }
        #[cfg(not(test))]
        let shop_ssi1_catalog = self
            .f4_shop_ssi1_dir
            .as_deref()
            .map(LoadedShopSsi1Catalog::load)
            .transpose()?
            .map(Arc::new);
        #[cfg(not(test))]
        let economy = {
            let mut settings = economy;
            if let Some(cat) = &shop_ssi1_catalog {
                let index = Arc::make_mut(&mut settings.pet_catalog);
                for (key, id) in &cat.item_ids_by_key {
                    if let Some(record) = cat.sys_items_by_id.get(id)
                        && record.item_type == 59
                        && (1..=94).contains(&record.field_56)
                    {
                        let pet = crate::accounts::PetIdentity {
                            kind: record.field_56,
                            item: *id,
                            name: record.name.clone(),
                        };
                        index.insert(format!("kr-item-{key}"), pet.clone());
                        if *id == 600_001 {
                            index.insert("kr-item-600001".into(), pet.clone());
                            index.insert("collection.fx.Pet.Pet_001".into(), pet.clone());
                        }
                        index.insert(format!("kr-sysitem-{id}"), pet);
                    }
                }
            }
            settings
        };
        platform::private_file(&self.database)?;
        Ok(LoadedSettings {
            economy,
            f5,
            f6,
            f6_runtime_policy,
            f7,
            f4_security_kits,
            f3_pve_policy,
            f3_pve_registry,
            #[cfg(not(test))]
            shop_ssi1_catalog,
        })
    }
}
struct F6StatusRequest {
    now_unix: i64,
    reply: mpsc::Sender<F6EventStatusSnapshot>,
}

struct F6StatusConnection {
    requests: mpsc::SyncSender<F6StatusRequest>,
    task: thread::JoinHandle<()>,
}

/// Owns the status channel for the thread that keeps the runtime and its
/// borrowed SQLite store together. The channel accepts only snapshot reads.
struct F6StatusRuntime(Mutex<Option<F6StatusConnection>>);

impl F6StatusRuntime {
    async fn open(database: PathBuf, policy: F6EventPolicy) -> io::Result<Self> {
        let (requests, incoming) = mpsc::sync_channel::<F6StatusRequest>(0);
        let (startup, ready) = oneshot::channel();
        let task = thread::Builder::new()
            .name("kr-f6-status".into())
            .spawn(move || {
                let store = Store::open_existing(&database);
                let runtime = match store
                    .as_ref()
                    .map_err(|error| *error)
                    .and_then(|store| F6EventRuntime::new(store, policy))
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = startup.send(Err(io::Error::other(format!(
                            "F6 runtime startup: {error:?}"
                        ))));
                        return;
                    }
                };
                if startup.send(Ok(())).is_ok() {
                    for F6StatusRequest { now_unix, reply } in incoming {
                        let _ = reply.send(runtime.status_snapshot(now_unix));
                    }
                }
            })?;
        ready.await.map_err(io::Error::other)??;
        Ok(Self(Mutex::new(Some(F6StatusConnection {
            requests,
            task,
        }))))
    }

    fn snapshot(&self, now_unix: i64) -> Option<F6EventStatusSnapshot> {
        let (reply, response) = mpsc::channel();
        // The rendezvous queues no requests and the runtime does no DB I/O
        // after startup. Keep the connection alive through the reply.
        let connection = self.0.lock().ok()?;
        connection
            .as_ref()?
            .requests
            .send(F6StatusRequest { now_unix, reply })
            .ok()?;
        response.recv().ok()
    }

    async fn shutdown(&self) -> io::Result<()> {
        let connection = self
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take();
        if let Some(F6StatusConnection { requests, task }) = connection {
            drop(requests);
            tokio::task::spawn_blocking(move || task.join())
                .await
                .map_err(io::Error::other)?
                .map_err(|_| io::Error::other("F6 runtime thread failed"))?;
        }
        Ok(())
    }
}

// Share the fixed profile index and live policies across Active clones.
#[derive(Default)]
struct ActiveSettings {
    fixed_profiles: HashMap<u32, Vec<u8>>,
    f5_social_policy: Arc<F5SocialPolicy>,
    f6_event_runtime: Option<F6StatusRuntime>,
    f4_security_kits: Arc<F4SecurityKitsRuntime>,
    f3_pve_policy: Arc<F3PvePolicy>,
    f3_pve_registry: Arc<F3PveRegistry>,
    database: Option<PathBuf>,
    live_sessions: Arc<crate::admin_ops::LiveSessionRegistry>,
    lobby_chat: Arc<crate::ingame_tls::lobby_chat::Directory>,
    unlock_all_state: Arc<AtomicBool>,
    full_game_hub: Arc<Mutex<Option<Arc<crate::ingame_tls::live_fullgame::LiveFullGameHub>>>>,
}

#[derive(Clone)]
pub(crate) struct Active {
    pub(crate) authenticated: Option<Arc<crate::authenticated_peer::Hub>>,
    pub bridge: Bridge,
    pub client: Client,
    pub(crate) service: Option<AccountService>,
    pub(crate) emit_lucci_135: bool,
    #[cfg(not(test))]
    pub(crate) emit_f4_profile_23: bool,
    #[cfg(not(test))]
    pub(crate) emit_f4_shop_20_reply: bool,
    #[cfg(not(test))]
    allow_f4_shop_521_746: bool,
    #[cfg(not(test))]
    shop_ssi1_catalog: Option<Arc<LoadedShopSsi1Catalog>>,
    pub(crate) project_own291_level: bool,
    pub(crate) player_full_game_mode: bool,
    pub(crate) web_shop: Option<crate::web_shop::WebShopAuth>,
    projections: Arc<ActiveSettings>,
    projection: Option<Arc<kr_wire::kr00967::AccountTemplate>>,
}
impl Active {
    #[cfg(test)]
    pub(crate) fn login_test_client(client: Client) -> Self {
        Self {
            authenticated: None,
            bridge: Bridge::new(client.clone(), 4, Duration::from_secs(30)).unwrap(),
            client,
            service: None,
            emit_lucci_135: false,
            #[cfg(not(test))]
            emit_f4_profile_23: false,
            #[cfg(not(test))]
            emit_f4_shop_20_reply: false,
            project_own291_level: false,
            player_full_game_mode: false,
            web_shop: None,
            projections: Arc::default(),
            projection: None,
        }
    }
    pub(crate) fn database(&self) -> Option<&Path> {
        self.projections.database.as_deref()
    }
    pub(crate) fn live_sessions(&self) -> &Arc<crate::admin_ops::LiveSessionRegistry> {
        &self.projections.live_sessions
    }
    pub(crate) fn lobby_chat(&self) -> &Arc<crate::ingame_tls::lobby_chat::Directory> {
        &self.projections.lobby_chat
    }
    pub(crate) fn unlock_all_state(&self) -> &Arc<AtomicBool> {
        &self.projections.unlock_all_state
    }
    pub(crate) fn is_unlock_all(&self) -> bool {
        self.projections.unlock_all_state.load(Ordering::Relaxed)
    }
    pub(crate) fn full_game_hub(
        &self,
    ) -> &Arc<Mutex<Option<Arc<crate::ingame_tls::live_fullgame::LiveFullGameHub>>>> {
        &self.projections.full_game_hub
    }
    pub(crate) fn bridge(&self) -> Bridge {
        self.bridge.clone()
    }
    pub(crate) fn account_service(&self) -> Option<&AccountService> {
        self.service.as_ref()
    }
    pub(crate) fn emit_f4_profile_23(&self) -> bool {
        #[cfg(not(test))]
        {
            self.emit_f4_profile_23
        }
        #[cfg(test)]
        {
            false
        }
    }
    pub(crate) fn emit_f4_shop_20_reply(&self) -> bool {
        #[cfg(not(test))]
        {
            self.emit_f4_shop_20_reply
        }
        #[cfg(test)]
        {
            false
        }
    }
    pub(crate) fn allow_f4_shop_521_746(&self) -> bool {
        #[cfg(not(test))]
        {
            self.allow_f4_shop_521_746
        }
        #[cfg(test)]
        {
            false
        }
    }
    pub(crate) fn shop_ssi1_catalog(&self) -> Option<Arc<LoadedShopSsi1Catalog>> {
        #[cfg(not(test))]
        {
            self.shop_ssi1_catalog.clone()
        }
        #[cfg(test)]
        {
            None
        }
    }
    pub(crate) fn f4_security_kits(&self) -> &Arc<F4SecurityKitsRuntime> {
        &self.projections.f4_security_kits
    }
    /// Read-only process-local F5 state. Packet routing remains owned by the
    /// Schema 9 worker and its existing mute/block checks.
    #[allow(dead_code, reason = "available to a future status consumer")]
    pub fn f5_social_runtime_snapshot(&self) -> F5SocialRuntimeSnapshot {
        let policy = self.projections.f5_social_policy.as_ref();
        // There is no serving route that populates inbox, couple or plaza state.
        let couples = F5CoupleRuntime::new(policy);
        let plaza = F5PlazaRuntime::new(policy);
        F5SocialRuntimeSnapshot::new(policy, &[], &couples, &plaza)
    }
    /// Read-only F6 status. An omitted policy has no runtime and is reported
    /// as absent, preserving the fail-closed default.
    #[allow(dead_code, reason = "available to a future status consumer")]
    pub fn f6_event_status_snapshot(&self, now_unix: i64) -> Option<F6EventStatusSnapshot> {
        self.projections
            .f6_event_runtime
            .as_ref()
            .and_then(|runtime| runtime.snapshot(now_unix))
    }
    // Available to a future PvE dispatch consumer.
    #[allow(dead_code)]
    pub(crate) fn f3_pve_policy(&self) -> &Arc<F3PvePolicy> {
        &self.projections.f3_pve_policy
    }
    // Available to a future PvE dispatch consumer.
    #[allow(dead_code)]
    pub fn f3_pve_registry(&self) -> &Arc<F3PveRegistry> {
        &self.projections.f3_pve_registry
    }
    pub(crate) fn catalog_access(&self) -> CatalogAccess {
        CatalogAccess {
            unlock_all: self.is_unlock_all(),
        }
    }
    pub(crate) fn match_items(&self, persist_matches: bool) -> Option<MatchItems> {
        let service = self.account_service()?;
        if !self.is_unlock_all() && !(persist_matches && service.settings().rewards_enabled()) {
            return None;
        }
        Some(MatchItems {
            service: service.clone(),
            access: self.catalog_access(),
        })
    }
    pub(crate) async fn issue_web_shop_token(
        &self,
        token: &Token,
        player: i64,
    ) -> Option<crate::web_shop::WebShopToken> {
        let auth = self.web_shop.as_ref()?;
        if self.is_unlock_all() {
            let _operation = auth.launcher_operation().await;
            let (hard, idle) = self.client.session_deadlines(token, player).await.ok()?;
            let observed = std::time::Instant::now();
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()?;
            let deadline = Duration::from_secs(u64::try_from(idle.unwrap_or(hard).min(hard)).ok()?);
            let lifetime = deadline.checked_sub(now)?;
            auth.issue_until(player, Some(observed.checked_add(lifetime)?))
                .ok()
        } else {
            let authorized = self
                .client
                .try_authorize_current(token, player)
                .ok()?
                .wait()
                .await
                .ok()?;
            (authorized.player_id == player)
                .then(|| auth.issue_token(player).ok())
                .flatten()
        }
    }

    pub(crate) async fn logout_public(&self, token: Token, player: i64) -> io::Result<bool> {
        if let Some(auth) = self.web_shop.as_ref().filter(|_| self.is_unlock_all()) {
            let operation = auth.launcher_operation().await;
            let active = self.clone();
            // Finish revocation even if the RPC times out while SQLite is
            // committing the logout. The operation guard bounds this task.
            return tokio::spawn(async move {
                let _operation = operation;
                active.finish_public_logout(&token, player).await
            })
            .await
            .map_err(|_| io::Error::other("public logout task unavailable"))?;
        }
        self.finish_public_logout(&token, player).await
    }

    async fn finish_public_logout(&self, token: &Token, player: i64) -> io::Result<bool> {
        let logged_out = match self.client.try_logout_current(token, player) {
            Ok(pending) => pending.wait().await.is_ok(),
            Err(_) => false,
        };
        if logged_out {
            if let Some(auth) = &self.web_shop {
                auth.revoke_player(player);
            }
            let second_password = self
                .f4_security_kits()
                .second_password
                .revoke_session(Self::public_primary_session(token, player));
            self.bridge
                .forget_session(token, player)
                .map_err(|_| io::Error::other("public logout registry unavailable"))?;
            match second_password {
                Ok(()) | Err(PolicyError::Disabled) => {}
                Err(error) => return Err(io::Error::other(error)),
            }
        }
        Ok(logged_out)
    }

    /// Use only after authenticating this token for the player. Each account
    /// has one DB player; key its state by player ID and distinguish logins by
    /// a nonzero fingerprint of the random token, without retaining the token.
    pub(crate) fn public_primary_session(token: &Token, player: i64) -> PrimarySession {
        let digest = Sha256::digest(token.expose_secret().as_bytes());
        PrimarySession {
            account: u64::try_from(player).expect("authenticated player ID is positive"),
            session: u64::from_le_bytes(digest[..8].try_into().expect("eight digest bytes")).max(1),
        }
    }
}
#[derive(Clone)]
pub(crate) struct MatchItems {
    pub(crate) service: AccountService,
    pub(crate) access: CatalogAccess,
}
struct AdminEndpointGuard(Option<PathBuf>);
impl Drop for AdminEndpointGuard {
    fn drop(&mut self) {
        if let Some(state_dir) = self.0.take() {
            crate::self_host::remove_admin_endpoint(&state_dir);
        }
    }
}

pub(crate) struct Owner {
    pub(crate) prelogin_tls: Option<quinn::Endpoint>,
    pub(crate) public_launcher: Option<crate::public_launcher::Opened>,
    pub(crate) web_shop: Option<crate::web_shop::Opened>,
    pub(crate) boot_epoch: Option<i64>,
    worker: Worker,
    live_worker: Option<Worker>,
    pub active: Active,
    pub listener: Option<local_ipc::Listener>,
    admin_endpoint: AdminEndpointGuard,
    _instance: fs::File,
}
impl Owner {
    pub async fn open(
        config: &Config,
        projections: std::collections::HashMap<u32, Vec<u8>>,
        projection: Option<Arc<kr_wire::kr00967::AccountTemplate>>,
    ) -> io::Result<Self> {
        let settings = config.load_settings()?;
        if (config.profile_mode == ProfileMode::DatabaseZero) != projection.is_some() {
            return Err(io::Error::other(
                "account projection mode/template mismatch",
            ));
        }
        let instance = crate::operations::lock_database(&config.database)?;
        let listener = local_ipc::Listener::bind(&config.launch_socket)?;
        let public_launcher = match &config.public_launcher {
            Some(public) => Some(public.open().await?),
            None => None,
        };
        let web_shop = match &config.web_shop {
            Some(ws) => {
                let opened = web_shop::open(ws.clone()).await?;
                let maps = config.open_custom_map_store(settings.f7)?;
                Some(
                    opened
                        .with_policies(settings.f6, maps)
                        .with_f4_security_kits(settings.f4_security_kits.clone())
                        .with_f3_pve_registry(settings.f3_pve_registry.clone()),
                )
            }
            None => None,
        };
        let prelogin_tls = config
            .prelogin_tls
            .as_ref()
            .map(crate::ingame_tls::Config::open)
            .transpose()?;
        let worker = Worker::open_with_economy(
            config.database.clone(),
            config.worker_queue_capacity,
            Duration::from_secs(3),
            settings.economy,
        )
        .await
        .map_err(|e| io::Error::other(format!("account worker startup: {e:?}")))?;
        // The account service and bridge share this worker's client policy.
        if let Some(policy) = settings.f5.clone()
            && let Err(error) = worker.client().attach_f5_social_policy(policy)
        {
            let _ = worker.shutdown().await;
            return Err(io::Error::other(format!(
                "F5 social policy startup: {error:?}"
            )));
        }
        let f6_event_runtime = match settings.f6_runtime_policy {
            Some(policy) => match F6StatusRuntime::open(config.database.clone(), policy).await {
                Ok(runtime) => Some(runtime),
                Err(error) => {
                    let _ = worker.shutdown().await;
                    return Err(error);
                }
            },
            None => None,
        };
        let boot_epoch = if projection.is_some() {
            Some(
                worker
                    .client()
                    .try_begin_instance()
                    .map_err(|e| io::Error::other(format!("account instance startup: {e:?}")))?
                    .wait()
                    .await
                    .map_err(|e| io::Error::other(format!("account instance start: {e:?}")))?,
            )
        } else {
            None
        };
        let mut bridge = match Bridge::new(
            worker.client(),
            if projection.is_some() {
                config.max_sessions.unwrap_or(32)
            } else {
                projections.len()
            },
            Duration::from_secs(config.launch_ttl_seconds),
        ) {
            Ok(bridge) => bridge,
            Err(error) => {
                let _ = worker.shutdown().await;
                return Err(io::Error::other(format!(
                    "account bridge startup: {error:?}"
                )));
            }
        };
        let live_worker = if projection.is_some() {
            let live = Worker::open_live(config.database.clone(), 64, Duration::from_secs(1))
                .await
                .map_err(|error| {
                    io::Error::other(format!("live authorization startup: {error:?}"))
                })?;
            bridge = bridge.with_live_authorization(live.client());
            Some(live)
        } else {
            None
        };
        let initial_unlock_all = if projection.is_some() {
            Store::open_existing(&config.database)
                .ok()
                .and_then(|s| s.get_unlock_all_override().ok().flatten())
                .unwrap_or(config.unlock_all_catalog)
        } else {
            config.unlock_all_catalog
        };
        let unlock_all_state = Arc::new(AtomicBool::new(initial_unlock_all));
        let full_game_hub = Arc::new(Mutex::new(None));
        bridge = bridge
            .with_patched_949x_names(config.patched_949x_names)
            .with_unlock_all_state(unlock_all_state.clone());
        let live_sessions = Arc::new(crate::admin_ops::LiveSessionRegistry::default());
        let lobby_chat = Arc::new(if config.patched_949x_names {
            crate::ingame_tls::lobby_chat::Directory::for_database(&config.database)?
        } else {
            crate::ingame_tls::lobby_chat::Directory::default()
        });
        let admin_shop_catalog = {
            #[cfg(not(test))]
            {
                if projection.is_some()
                    && let Some(cat) = &settings.shop_ssi1_catalog
                {
                    cat.attach_database(config.database.clone());
                }
                settings.shop_ssi1_catalog.clone()
            }
            #[cfg(test)]
            {
                None
            }
        };
        let mut admin_endpoint = AdminEndpointGuard(None);
        let web_shop = match web_shop {
            Some(opened) => {
                let opened = opened.with_unlock_all_state(unlock_all_state.clone());
                if let std::net::SocketAddr::V4(bind_v4) = opened.local_addr()?
                    && *bind_v4.ip() == Ipv4Addr::LOCALHOST
                {
                    let state_dir = config
                        .database
                        .parent()
                        .ok_or_else(|| io::Error::other("account parent missing"))?
                        .to_path_buf();
                    let token_digest = crate::self_host::ensure_admin_token_digest(&state_dir)?;
                    crate::self_host::write_admin_endpoint(&state_dir, bind_v4)?;
                    admin_endpoint.0 = Some(state_dir);
                    Some(opened.with_admin(web_shop::AdminContext {
                        token_digest,
                        database: config.database.clone(),
                        policy_paths: web_shop::AdminPolicyPaths {
                            f3: config.f3_pve_policy.clone(),
                            f4: config.f4_extended_policy.clone(),
                            f5: config.f5_social_policy.clone(),
                            f6: config.f6_events_policy.clone(),
                            f7: config.f7_custom_map_policy.clone(),
                        },
                        bridge: Some(bridge.clone()),
                        live_sessions: live_sessions.clone(),
                        lobby_chat: lobby_chat.clone(),
                        full_game_hub: full_game_hub.clone(),
                        unlock_all_state: unlock_all_state.clone(),
                        shop_ssi1_catalog: admin_shop_catalog,
                        hub: None,
                        epoch: boot_epoch,
                        instance: None,
                    }))
                } else {
                    Some(opened)
                }
            }
            None => None,
        };
        Ok(Self {
            prelogin_tls,
            public_launcher,
            boot_epoch,
            active: Active {
                authenticated: None,
                bridge,
                client: worker.client(),
                service: Some(
                    worker
                        .service()
                        .with_b4_live_probe(config.enable_b4_live_probe),
                ),
                emit_lucci_135: config.emit_lucci_135,
                #[cfg(not(test))]
                emit_f4_profile_23: config.emit_f4_profile_23,
                #[cfg(not(test))]
                emit_f4_shop_20_reply: config.emit_f4_shop_20_reply,
                #[cfg(not(test))]
                allow_f4_shop_521_746: config.allow_f4_shop_521_746,
                #[cfg(not(test))]
                shop_ssi1_catalog: settings.shop_ssi1_catalog,
                project_own291_level: config.project_own291_level,
                player_full_game_mode: config.player_full_game_mode,
                web_shop: web_shop.as_ref().map(crate::web_shop::Opened::auth),
                projections: Arc::new(ActiveSettings {
                    fixed_profiles: projections,
                    f5_social_policy: Arc::new(settings.f5.unwrap_or_default()),
                    f6_event_runtime,
                    f4_security_kits: settings.f4_security_kits,
                    f3_pve_policy: settings.f3_pve_policy,
                    f3_pve_registry: settings.f3_pve_registry,
                    database: (config.profile_mode == ProfileMode::DatabaseZero)
                        .then(|| config.database.clone()),
                    live_sessions,
                    lobby_chat,
                    unlock_all_state,
                    full_game_hub,
                }),
                projection,
            },
            web_shop,
            worker,
            live_worker,
            listener: Some(listener),
            admin_endpoint,
            _instance: instance,
        })
    }
    pub async fn shutdown(mut self) -> io::Result<()> {
        if let Some(state_dir) = self.admin_endpoint.0.take() {
            crate::self_host::remove_admin_endpoint(&state_dir);
        }
        let f6_shutdown = match &self.active.projections.f6_event_runtime {
            Some(runtime) => runtime.shutdown().await,
            None => Ok(()),
        };
        if let Some(live) = self.live_worker {
            live.shutdown()
                .await
                .map_err(|e| io::Error::other(format!("live authorization shutdown: {e:?}")))?;
        }
        self.worker
            .shutdown()
            .await
            .map_err(|e| io::Error::other(format!("account worker shutdown: {e:?}")))?;
        f6_shutdown
    }
}
pub(crate) struct Secret(pub(crate) Zeroizing<String>);
impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(|s| Self(Zeroizing::new(s)))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LaunchRequest {
    pub(crate) session: Secret,
    pub(crate) player_id: i64,
    pub(crate) peer: Ipv4Addr,
    #[serde(default)]
    pub(crate) reported_login_ipv4: Option<Ipv4Addr>,
}
pub(crate) struct PreparedLaunch {
    response: Zeroizing<String>,
    launch: Option<crate::account_bridge::Launch>,
}
impl PreparedLaunch {
    pub(crate) fn bytes(&self) -> &[u8] {
        self.response.as_bytes()
    }
    pub(crate) fn delivered(self) {
        if let Some(launch) = self.launch {
            launch.delivered();
        }
    }
}
async fn issue(
    stream: &mut local_ipc::Stream,
    active: &Active,
    peers: &[Ipv4Addr],
) -> io::Result<()> {
    let mut input = Zeroizing::new(Vec::new());
    let mut chunk = Zeroizing::new([0u8; 256]);
    loop {
        let n = stream.read(&mut chunk[..]).await?;
        if n == 0 {
            return Err(io::Error::other("incomplete private launch request"));
        }
        input.extend_from_slice(&chunk[..n]);
        if input.len() > 4096 {
            return Err(io::Error::other("private launch request bound"));
        }
        if input.contains(&b'\n') {
            if input.iter().position(|b| *b == b'\n') != Some(input.len() - 1) {
                return Err(io::Error::other(
                    "one launch request per control connection",
                ));
            }
            break;
        }
    }
    let request: LaunchRequest = serde_json::from_slice(&input)
        .map_err(|_| io::Error::other("invalid private launch request"))?;
    let prepared = prepare_launch(request, active, peers).await?;
    stream.write_all(prepared.bytes()).await?;
    prepared.delivered();
    Ok(())
}
pub(crate) async fn prepare_launch(
    request: LaunchRequest,
    active: &Active,
    peers: &[Ipv4Addr],
) -> io::Result<PreparedLaunch> {
    if !peers.contains(&request.peer) {
        return Err(io::Error::other("launch peer outside allowlist"));
    }
    let session = Token::parse(&request.session.0)
        .map_err(|_| io::Error::other("invalid private launch session"))?;
    if active.projection.is_none() && request.reported_login_ipv4.is_some() {
        return Err(io::Error::other(
            "fixed profile metadata must be configured",
        ));
    }
    let issued = active
        .bridge
        .issue_metadata(
            &session,
            request.player_id,
            request.peer,
            request.reported_login_ipv4,
        )
        .await;
    let launch = match issued {
        Ok(launch) => launch,
        Err(account_bridge::Error::Backend(
            error @ (crate::account_worker::Error::Busy
            | crate::account_worker::Error::QueueExpired
            | crate::account_worker::Error::Backend(crate::accounts::Error::Busy)),
        )) => {
            let reason = match error {
                crate::account_worker::Error::Busy => "account_queue_full",
                crate::account_worker::Error::QueueExpired => "account_queue_expired",
                _ => "database_busy",
            };
            return Ok(PreparedLaunch {
                response: Zeroizing::new(format!(
                    "{{\"ok\":false,\"error\":\"busy_retry\",\"reason\":\"{reason}\"}}\n"
                )),
                launch: None,
            });
        }
        Err(error) => {
            return Err(io::Error::other(format!(
                "private launch denied: {error:?}"
            )));
        }
    };
    // Fixed mode keeps its fixture fence. Database mode uses the authenticated
    // player's bounded zero-profile template, never an IP-selected identity.
    let launch_name = kr_wire::kr00967::text949x::encode_name(&launch.player.display_name)?;
    if active.projection.is_none()
        && (launch.player.profile_version != 1
            || active
                .projections
                .fixed_profiles
                .get(&launch.player.wire_id)
                .is_none_or(|name| name.as_slice() != launch_name))
    {
        return Err(io::Error::other("unsupported account profile projection"));
    }
    let player = serde_json::to_string(&launch.player)
        .map_err(|_| io::Error::other("player serialization failed"))?;
    let companion = active
        .authenticated
        .as_ref()
        .map(|hub| {
            hub.offer(
                kr_tunnel::router::Owner {
                    player: launch.player.wire_id,
                    session: launch.generation(),
                },
                Duration::from_secs(60),
            )
        })
        .transpose()?;
    let companion = if let Some(offer) = companion {
        Zeroizing::new(format!(
            ",\"peer_transport\":{}",
            serde_json::to_string(&offer).map_err(io::Error::other)?
        ))
    } else {
        Zeroizing::new(String::new())
    };
    let response = Zeroizing::new(format!(
        "{{\"ok\":true,\"player\":{player},\"frontend\":\"{}\"{}}}\n",
        launch.token().expose_secret(),
        *companion
    ));
    Ok(PreparedLaunch {
        response,
        launch: Some(launch),
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn connection(
    mut socket: tokio::net::TcpStream,
    id: u64,
    profile: &crate::Validated,
    active: &Active,
    log: crate::Log,
    mut stop: watch::Receiver<bool>,
    start: std::time::Instant,
) -> io::Result<()> {
    use kr_wire::{Receiver, Width, encode, write_uint};
    let peer = match socket.peer_addr()?.ip() {
        std::net::IpAddr::V4(peer) => peer,
        _ => return Err(io::Error::other("account IPv4 profile only")),
    };
    let endpoints = profile
        .config
        .diagnostic_two_lobby
        .as_ref()
        .expect("validated account endpoints");
    let bound = profile.bound.as_ref().expect("validated account profiles");
    let port = socket.local_addr()?.port();
    socket.set_nodelay(true)?;
    let write_limit = Duration::from_millis(profile.config.write_timeout_ms);
    timeout(write_limit, socket.write_all(&profile.bootstrap))
        .await
        .map_err(|_| io::Error::other("account hello timeout"))??;
    let mut rx = Receiver::new(40);
    let mut buf = [0u8; 4096];
    loop {
        if let Some(packet) = rx.next_packet().map_err(io::Error::other)? {
            if packet.opcode == 0
                && packet.payload.len() == 28
                && endpoints.wcp_ports.contains(&port)
            {
                if rx.next_packet().map_err(io::Error::other)?.is_some() {
                    return Err(io::Error::other("extra account WCP request"));
                }
                timeout(write_limit, socket.write_all(&profile.wcp_second))
                    .await
                    .map_err(|_| io::Error::other("account WCP timeout"))??;
                let n = tokio::select! {_=stop.changed()=>return Ok(()),v=timeout(Duration::from_secs(profile.config.idle_timeout_seconds),socket.read(&mut buf))=>v.map_err(|_|io::Error::other("account WCP idle"))??};
                return if n == 0 {
                    rx.finish().map_err(io::Error::other)
                } else {
                    Err(io::Error::other("extra account WCP data"))
                };
            }
            let (owned, lease, echo) = if packet.opcode == 1
                && (port == endpoints.login_port || endpoints.login_candidate_ports.contains(&port))
            {
                let result = tokio::select! {
                    _=stop.changed()=>return Ok(()),
                    v=active.bridge.login_for_profile(&packet.payload, peer, id, |player| {
                        if active.projection.is_some() { return Some(peer); }
                        bound.actors.get(&player.wire_id)
                            .filter(|actor| kr_wire::kr00967::text949x::encode_name(&player.display_name)
                                .is_ok_and(|name| actor.name == name))
                            .map(|actor| actor.reported_login_ipv4.unwrap_or(peer))
                    })=>v
                };
                let login = match result {
                    Ok(login) => login,
                    Err(_) => {
                        let reply = encode(&profile.error_header, 4, &[0x5b], 43)
                            .map_err(io::Error::other)?;
                        timeout(write_limit, socket.write_all(&reply))
                            .await
                            .map_err(|_| io::Error::other("account denial timeout"))??;
                        crate::emit(&log,crate::stamp(start,serde_json::json!({"event":"account_login_denied","connection":id,"policy":"failclosed_no_identity_grant"}))).await?;
                        // Keep only measured ancillary60/15 after result1, no retry/resume assumption.
                        let mut budget = 0;
                        loop {
                            while let Some(packet) = rx.next_packet().map_err(io::Error::other)? {
                                if !matches!(
                                    (packet.opcode, packet.payload.len()),
                                    (60, 20) | (15, 31)
                                ) || budget >= 64
                                {
                                    return Err(io::Error::other(
                                        "account rejected ancillary bound",
                                    ));
                                }
                                budget += 1;
                            }
                            let cap = buf.len().min(rx.remaining_capacity());
                            if cap == 0 {
                                return Err(io::Error::other("account denial receive bound"));
                            }
                            let n = tokio::select! {_=stop.changed()=>return Ok(()),v=timeout(Duration::from_secs(profile.config.idle_timeout_seconds),socket.read(&mut buf[..cap]))=>v.map_err(|_|io::Error::other("account denial idle"))??};
                            if n == 0 {
                                return rx.finish().map_err(io::Error::other);
                            }
                            rx.push(&buf[..n]).map_err(io::Error::other)?;
                        }
                    }
                };
                (login.player.clone(), Lease::Login(Some(login)), true)
            } else if packet.opcode == 6 && port == endpoints.channel_port {
                let channel = tokio::select! {_=stop.changed()=>return Ok(()),v=active.bridge.channel(&packet.payload,peer,id)=>v.map_err(|e|io::Error::other(format!("account channel rejected: {e:?}")))?};
                (channel.player.clone(), Lease::Channel(channel), false)
            } else {
                return Err(io::Error::other("account first opcode/endpoint rejected"));
            };
            let owned_name = kr_wire::kr00967::text949x::encode_name(&owned.display_name)?;
            let actor = if active.projection.is_some() {
                bound.actors.values().min_by_key(|actor| actor.identity)
            } else {
                bound
                    .actors
                    .values()
                    .find(|a| a.identity == owned.wire_id && a.name == owned_name)
                    .filter(|_| owned.profile_version == 1)
            }
            .ok_or_else(|| io::Error::other("unsupported owned account profile"))?;
            // The issued frontend and channel lease own the identity. Source IPv4
            // remains a transport restriction, never a selector for room ownership.
            let mut packets = actor.packets.clone();
            if let Some(template) = &active.projection {
                let rendered = template.project(owned.wire_id, &owned_name, 0)?;
                let own_payload = if active.project_own291_level {
                    let svc = active
                        .service
                        .as_ref()
                        .ok_or_else(|| io::Error::other("own291 level service absent"))?;
                    let profile = svc
                        .profile_get(owned.player_id)
                        .await
                        .map_err(|_| io::Error::other("own291 level profile lookup"))?;
                    let raw_level = kr_wire::kr00967::wire_level_u16(profile.level)?;
                    let raw_exp = u64::try_from(profile.exp)
                        .map_err(|_| io::Error::other("negative profile exp"))?;
                    let unlock_all = active.is_unlock_all();
                    let level = crate::ingame_tls::display_level_u16(raw_level, unlock_all);
                    let exp_u64 = crate::ingame_tls::display_exp_u64(raw_exp, unlock_all);
                    let exp_permille = svc.settings().policy().exp_permille_for(exp_u64);
                    kr_wire::kr00967::own291_with_progression(&owned_name, level, exp_permille)?
                } else {
                    rendered.own291
                };
                packets
                    .get_mut("auth_A")
                    .expect("validated auth template")
                    .payload = rendered.auth;
                packets
                    .get_mut("own291")
                    .expect("validated own template")
                    .payload = own_payload;
            }
            let auto_id = endpoints
                .account_admission
                .as_ref()
                .filter(|cfg| cfg.player_full_game_mode)
                .map(|_| format!("Player{}", owned.player_id));
            if let Some(id) = endpoints
                .account_admission
                .as_ref()
                .and_then(|cfg| cfg.diagnostic_identity_strings.get(&owned.display_name))
                .or(auto_id.as_ref())
            {
                let auth = packets.get_mut("auth_A").expect("validated auth reply");
                auth.payload = kr_wire::kr00967::with_identity_string(
                    &auth.payload,
                    owned_name.len(),
                    id.as_bytes(),
                )?;
            }
            if echo {
                let Lease::Login(Some(login)) = &lease else {
                    unreachable!()
                };
                // Echo u32 sits 44 bytes before the end (86 + name for the base layout).
                let offset = packets["auth_A"].payload.len() - 44;
                packets
                    .get_mut("auth_A")
                    .expect("validated auth reply")
                    .payload[offset..offset + 4]
                    .copy_from_slice(
                        &write_uint(login.echo.into(), Width::U32).map_err(io::Error::other)?,
                    );
            }
            crate::emit(&log,crate::stamp(start,serde_json::json!({"event":"account_binding","connection":id,"player_id":owned.player_id,"identity":owned.wire_id,"profile_version":owned.profile_version,"transport":if echo{"login"}else{"channel"},"policy":"backend_owned_fixed_zero_profile"}))).await?;
            let (live_reg, mut kicked) = active.live_sessions().register_tcp(&owned);
            let _live_reg = live_reg;
            let flow = crate::lobby::Flow::for_identity(!echo, owned.wire_id, &owned_name);
            return tokio::select! {
                res = crate::local_lobby_connection(
                    socket,
                    id,
                    profile,
                    &packets,
                    flow,
                    None,
                    Some(lease),
                    Some((rx, packet)),
                    log,
                    stop,
                    start,
                ) => res,
                _ = kicked.changed() => Ok(()),
            };
        }
        let cap = buf.len().min(rx.remaining_capacity());
        if cap == 0 {
            return Err(io::Error::other("account receive bound"));
        }
        let n = tokio::select! {_=stop.changed()=>return Ok(()),v=timeout(Duration::from_secs(profile.config.idle_timeout_seconds),socket.read(&mut buf[..cap]))=>v.map_err(|_|io::Error::other("account first request idle"))??};
        if n == 0 {
            return rx.finish().map_err(io::Error::other);
        }
        rx.push(&buf[..n]).map_err(io::Error::other)?;
    }
}
pub(crate) async fn control(
    listener: local_ipc::Listener,
    active: Active,
    peers: Vec<Ipv4Addr>,
    mut stop: watch::Receiver<bool>,
) -> io::Result<()> {
    let listener = Arc::new(listener);
    let permits = Arc::new(Semaphore::new(4));
    let peers = Arc::new(peers);
    let mut jobs = JoinSet::new();
    loop {
        tokio::select! {
            _=stop.changed()=>break,
            result=jobs.join_next(), if !jobs.is_empty()=>{ result.expect("nonempty jobs").map_err(io::Error::other)?; },
            pair=listener.accept()=>{
                let mut stream=pair?;
                let Ok(permit)=permits.clone().try_acquire_owned() else { drop(stream); continue; };
                let active=active.clone();let peers=peers.clone();let mut stop=stop.clone();
                let listener=listener.clone();
                jobs.spawn(async move {
                    let _permit=permit;
                    let result=tokio::select! {
                        _=stop.changed()=>return,
                        result=timeout(Duration::from_secs(3),async {
                            listener.authenticate(&mut stream).await?;
                            issue(&mut stream,&active,&peers).await
                        })=>result,
                    };
                    if !matches!(result,Ok(Ok(()))) {
                        let response:&[u8]=if result.is_err(){b"{\"ok\":false,\"error\":\"busy_retry\"}\n"}else{b"{\"ok\":false,\"error\":\"denied\"}\n"};
                        let _=timeout(Duration::from_millis(200),stream.write_all(response)).await;
                    }
                });
            }
        }
    }
    jobs.abort_all();
    while jobs.join_next().await.is_some() {}
    Ok(())
}
pub(crate) enum Lease {
    Login(Option<account_bridge::Login>),
    Channel(account_bridge::Channel),
}
impl Lease {
    pub async fn authorize(&mut self, activity: bool) -> io::Result<()> {
        if let Self::Channel(channel) = self {
            let result = if activity {
                channel.check().await
            } else {
                channel.check_idle().await
            };
            result.map_err(|e| io::Error::other(format!("account channel denied: {e:?}")))?;
        }
        Ok(())
    }
    pub fn redirected(&mut self) -> io::Result<()> {
        if let Self::Login(login) = self {
            login
                .take()
                .ok_or_else(|| io::Error::other("account redirect already delivered"))?
                .redirected()
                .map_err(|e| io::Error::other(format!("account redirect failed: {e:?}")))?;
        }
        Ok(())
    }
}
