//! Shared in-process administrative operations for `kr-admin`, `/api/admin/*`, and `/gm`.
//! Core `&mut Store` functions never acquire `.instance.lock`; offline CLI wrappers own that lock.

use crate::{
    account_bridge::{Bridge, local::LocalAuthority},
    account_serving::F4ExtendedPolicyBundle,
    accounts::{
        self, Admin, AuditFilter, AuditRow, ChatMuteReason, Error, HistoryFilter, ItemGrant,
        ItemUpgradeOperation, LedgerEntry, Player, RecordEraserOperation, SCHEMA_VERSION,
        ShopCatalog, Store, Token,
    },
    choco_chat::{F5PlazaZone, F5SocialPolicy},
    custom_map_store::CustomMapPolicy,
    f3_pve_policy::{
        DispatchRejection, F3PvePolicy, MonsterAttackGuard, PveAuthority, PveModeFamily,
    },
    f4_extended_policy::{
        BASIS_POINTS, CouponRequest, Decision, OperationKey, RecordScope, TitleUnlockDecision,
        UpgradeFamily,
    },
    f4_security_kits::F4SecurityKitsRuntime,
    f6_policy::{F6EventPolicy, F6QuotaTracker, QuotaRejection},
    f6_runtime::{ClaimError, ClaimOutcome, F6Claim, F6EventRuntime, F6Reward},
    operations::{self, RoomTarget},
    room_service::{AdminRoomDetail, Hub},
    web_shop::WebShopAuth,
};
use kr_tunnel::prelogin;
use serde::{
    Deserialize, Serialize,
    de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor},
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tokio::{sync::watch, time::timeout};
use zeroize::Zeroizing;

pub type OpsResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub struct Secret(pub Zeroizing<String>);

impl Secret {
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }
}

impl<'de> Deserialize<'de> for Secret {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(|s| Self(Zeroizing::new(s)))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminRequest {
    pub actor: String,
    pub reason: String,
    pub command: Command,
}

#[derive(Deserialize)]
#[serde(tag = "op", deny_unknown_fields)]
pub enum Command {
    #[serde(rename = "audit-list")]
    AuditList {
        #[serde(default)]
        filter: AuditFilter,
    },
    #[serde(rename = "list-rooms")]
    ListRooms {},
    #[serde(rename = "close-room")]
    CloseRoom { target: RoomTarget },
    #[serde(rename = "f2-runtime")]
    F2Runtime {
        target: RoomTarget,
        command: operations::F2Command,
    },
    #[serde(rename = "delete")]
    Delete { account_id: i64 },
    #[serde(rename = "recovery-reset")]
    RecoveryReset { account_id: i64 },
    #[serde(rename = "match-history-account")]
    MatchHistoryAccount { account_id: i64, limit: u8 },
    #[serde(rename = "match-history-room")]
    MatchHistoryRoom { room_id: u32, limit: u8 },
    #[serde(rename = "init")]
    Init {},
    #[serde(rename = "begin-instance")]
    BeginInstance {},
    #[serde(rename = "create")]
    Create {
        login: String,
        name: String,
        password: Secret,
    },
    #[serde(rename = "lookup")]
    Lookup { login: String },
    #[serde(rename = "search-accounts")]
    SearchAccounts {
        #[serde(default)]
        query: Option<String>,
        #[serde(default)]
        limit: Option<u8>,
    },
    #[serde(rename = "login")]
    Login {
        login: String,
        password: Secret,
        ttl_seconds: i64,
    },
    #[serde(rename = "authorize")]
    Authorize { token: Secret, player_id: i64 },
    #[serde(rename = "revoke", alias = "kick")]
    Revoke { account_id: i64 },
    #[serde(rename = "disable")]
    Disable { account_id: i64 },
    #[serde(rename = "enable")]
    Enable { account_id: i64 },
    #[serde(rename = "set-gm")]
    SetGm { account_id: i64, is_gm: bool },
    #[serde(rename = "rename")]
    Rename {
        account_id: i64,
        name: String,
        expected_version: i64,
    },
    #[serde(rename = "password-reset")]
    Reset { account_id: i64, password: Secret },
    #[serde(rename = "profile-get")]
    ProfileGet { player_id: i64 },
    #[serde(rename = "ledger-list")]
    LedgerList { player_id: i64, limit: u8 },
    #[serde(rename = "inventory-list")]
    InventoryList { player_id: i64 },
    #[serde(rename = "admin-grant-lucci")]
    AdminGrantLucci {
        player_id: i64,
        /// Positive grant or negative correction; never below a zero balance.
        lucci_delta: i64,
        idempotency_key: String,
    },
    #[serde(rename = "admin-grant-cash")]
    AdminGrantCash {
        player_id: i64,
        /// Positive grant or negative deduction (clamped at 0).
        cash_delta: i64,
        idempotency_key: String,
    },
    #[serde(rename = "cash-ledger-list")]
    CashLedgerList { player_id: i64, limit: u8 },
    #[serde(rename = "server-set-unlock-all")]
    ServerSetUnlockAll { unlock_all: bool },
    #[serde(rename = "voucher-list")]
    VoucherList {},
    #[serde(rename = "voucher-create")]
    VoucherCreate {
        coupon_code: String,
        #[serde(default)]
        lucci_reward: u64,
        #[serde(default)]
        cash_reward: u64,
        #[serde(default)]
        items: Vec<accounts::VoucherRewardItem>,
        #[serde(default)]
        max_uses: u64,
        #[serde(default = "default_voucher_enabled")]
        enabled: bool,
        #[serde(default)]
        note: String,
    },
    #[serde(rename = "voucher-toggle")]
    VoucherToggle { coupon_code: String, enabled: bool },
    #[serde(rename = "voucher-delete")]
    VoucherDelete { coupon_code: String },
    #[serde(rename = "shop-override-list")]
    ShopOverrideList {},
    #[serde(rename = "shop-override-upsert")]
    ShopOverrideUpsert {
        item_key: u32,
        price: u32,
        #[serde(default)]
        ref_price: u32,
        currency: u8,
        #[serde(default = "default_voucher_enabled")]
        enabled: bool,
        #[serde(default)]
        note: String,
    },
    #[serde(rename = "shop-override-delete")]
    ShopOverrideDelete { item_key: u32 },
    #[serde(rename = "shop-campaign-list")]
    ShopCampaignList {},
    #[serde(rename = "shop-campaign-create")]
    ShopCampaignCreate {
        name: String,
        discount_percent: u8,
        target_scope: String,
        #[serde(default)]
        item_keys: Vec<u32>,
        start_utc: i64,
        end_utc: i64,
        #[serde(default = "default_voucher_enabled")]
        enabled: bool,
    },
    #[serde(rename = "shop-campaign-toggle")]
    ShopCampaignToggle { id: i64, enabled: bool },
    #[serde(rename = "shop-campaign-delete")]
    ShopCampaignDelete { id: i64 },
    #[serde(rename = "tlshop-list")]
    TlShopList {},
    #[serde(rename = "tlshop-upsert")]
    TlShopUpsert {
        #[serde(default)]
        tl_item_key: Option<u32>,
        sys_item_id: u32,
        title: String,
        #[serde(default)]
        desc_text: String,
        #[serde(default = "default_one_u32")]
        qty: u32,
        #[serde(default = "default_thirty_u32")]
        duration_days: u32,
        #[serde(default = "default_one_u8")]
        grade: u8,
        #[serde(default)]
        currency: u8,
        #[serde(default)]
        orig_price: u32,
        #[serde(default)]
        sale_price: u32,
        #[serde(default)]
        badge_text: String,
        #[serde(default = "default_voucher_enabled")]
        is_hot: bool,
        #[serde(default)]
        start_utc: i64,
        #[serde(default)]
        end_utc: i64,
        #[serde(default = "default_voucher_enabled")]
        enabled: bool,
    },
    #[serde(rename = "tlshop-delete")]
    TlShopDelete { tl_item_key: u32 },
    #[serde(rename = "admin-grant-item")]
    AdminGrantItem {
        player_id: i64,
        sku_id: String,
        quantity: u32,
        grant: ItemGrant,
        idempotency_key: String,
    },
    #[serde(rename = "social-friend-list")]
    SocialFriendList { player_id: i64 },
    #[serde(rename = "social-block-list")]
    SocialBlockList { player_id: i64 },
    #[serde(rename = "social-mute-set")]
    SocialMuteSet {
        player_id: i64,
        duration_seconds: u32,
        mute_reason: ChatMuteReason,
    },
    #[serde(rename = "social-mute-clear")]
    SocialMuteClear { player_id: i64 },
    #[serde(rename = "social-abuse-list")]
    SocialAbuseList {
        sender_id: Option<i64>,
        before_id: Option<i64>,
        limit: u8,
    },
    #[serde(rename = "social-guild-create")]
    SocialGuildCreate { leader_player_id: i64, name: String },
    #[serde(rename = "social-guild-get")]
    SocialGuildGet { guild_id: i64 },
    #[serde(rename = "social-guild-member-add")]
    SocialGuildMemberAdd { guild_id: i64, player_id: i64 },
    #[serde(rename = "social-guild-member-remove")]
    SocialGuildMemberRemove { guild_id: i64, player_id: i64 },
    #[serde(rename = "social-guild-disband")]
    SocialGuildDisband { guild_id: i64 },
    #[serde(rename = "social-ranking-list")]
    SocialRankingList { offset: u32, limit: u32 },
    #[serde(rename = "f6-policy-check")]
    F6PolicyCheck {
        policy_path: Option<PathBuf>,
        at_unix_secs: Option<i64>,
    },
    #[serde(rename = "f4-policy-check")]
    F4PolicyCheck { policy_path: Option<PathBuf> },
    #[serde(rename = "f3-policy-check")]
    F3PolicyCheck { policy_path: Option<PathBuf> },
    #[serde(rename = "f5-policy-check")]
    F5PolicyCheck { policy_path: Option<PathBuf> },
}

fn default_voucher_enabled() -> bool {
    true
}

fn default_one_u32() -> u32 {
    1
}

fn default_thirty_u32() -> u32 {
    30
}

fn default_one_u8() -> u8 {
    1
}

impl Command {
    pub fn audit_context(&self) -> (&'static str, &'static str, String, bool) {
        use Command::*;
        let account = |op, id: &i64, recorded| (op, "account", id.to_string(), recorded);
        let player = |op, id: &i64, recorded| (op, "player", id.to_string(), recorded);
        let guild = |op, id: &i64, recorded| (op, "guild", id.to_string(), recorded);
        let login = |op, value: &str, recorded| {
            let id = if (3..=32).contains(&value.len())
                && value
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_')
            {
                value.to_ascii_lowercase()
            } else {
                "invalid-login".into()
            };
            (op, "login", id, recorded)
        };
        match self {
            MatchHistoryAccount { account_id, .. } => {
                account("match_history_account", account_id, false)
            }
            MatchHistoryRoom { room_id, .. } => {
                ("match_history_room", "room", room_id.to_string(), false)
            }
            Init {} => ("init", "service", "database".into(), false),
            BeginInstance {} => ("begin_instance", "service", "instance".into(), true),
            Create { login: value, .. } => login("create_account", value, true),
            Lookup { login: value } => login("lookup", value, false),
            SearchAccounts { .. } => ("search_accounts", "service", "accounts".into(), false),
            Login { login: value, .. } => login("login", value, false),
            Authorize { player_id, .. } => ("authorize", "player", player_id.to_string(), false),
            Revoke { account_id } => account("revoke", account_id, true),
            Disable { account_id } => account("disable", account_id, true),
            Enable { account_id } => account("enable", account_id, true),
            SetGm { account_id, .. } => account("set_gm", account_id, true),
            Rename { account_id, .. } => account("rename_player", account_id, true),
            Reset { account_id, .. } => account("reset_password", account_id, true),
            RecoveryReset { account_id } => account("reset_recovery", account_id, true),
            Delete { account_id } => account("delete_account", account_id, true),
            AuditList { .. } => ("audit_list", "service", "audit".into(), false),
            ProfileGet { player_id } => player("profile_get", player_id, false),
            LedgerList { player_id, .. } => player("ledger_list", player_id, false),
            CashLedgerList { player_id, .. } => player("cash_ledger_list", player_id, false),
            InventoryList { player_id } => player("inventory_list", player_id, false),
            AdminGrantLucci { player_id, .. } => player("admin_grant_lucci", player_id, true),
            AdminGrantCash { player_id, .. } => player("admin_grant_cash", player_id, true),
            ServerSetUnlockAll { .. } => {
                ("server_set_unlock_all", "server", "unlock_all".into(), true)
            }
            VoucherList {} => ("voucher_list", "service", "vouchers".into(), false),
            VoucherCreate { coupon_code, .. } => (
                "voucher_create",
                "voucher",
                accounts::normalize_voucher_code(coupon_code)
                    .unwrap_or_else(|| "invalid-voucher".into()),
                true,
            ),
            VoucherToggle { coupon_code, .. } => (
                "voucher_toggle",
                "voucher",
                accounts::normalize_voucher_code(coupon_code)
                    .unwrap_or_else(|| "invalid-voucher".into()),
                true,
            ),
            VoucherDelete { coupon_code } => (
                "voucher_delete",
                "voucher",
                accounts::normalize_voucher_code(coupon_code)
                    .unwrap_or_else(|| "invalid-voucher".into()),
                true,
            ),
            ShopOverrideList {} => (
                "shop_override_list",
                "service",
                "shop_overrides".into(),
                false,
            ),
            ShopOverrideUpsert { item_key, .. } => (
                "shop_item_override_upsert",
                "shop_item",
                item_key.to_string(),
                true,
            ),
            ShopOverrideDelete { item_key } => (
                "shop_item_override_delete",
                "shop_item",
                item_key.to_string(),
                true,
            ),
            ShopCampaignList {} => (
                "shop_campaign_list",
                "service",
                "shop_campaigns".into(),
                false,
            ),
            ShopCampaignCreate { name, .. } => (
                "shop_campaign_create",
                "shop_campaign",
                name.trim().chars().take(48).collect(),
                true,
            ),
            ShopCampaignToggle { id, .. } => (
                "shop_campaign_toggle",
                "shop_campaign",
                id.to_string(),
                true,
            ),
            ShopCampaignDelete { id } => (
                "shop_campaign_delete",
                "shop_campaign",
                id.to_string(),
                true,
            ),
            TlShopList {} => ("tlshop_list", "service", "tlshop".into(), false),
            TlShopUpsert { sys_item_id, .. } => (
                "tlshop_flash_item_upsert",
                "tlshop_item",
                sys_item_id.to_string(),
                true,
            ),
            TlShopDelete { tl_item_key } => (
                "tlshop_flash_item_delete",
                "tlshop_item",
                tl_item_key.to_string(),
                true,
            ),
            AdminGrantItem { player_id, .. } => player("admin_grant_item", player_id, true),
            SocialFriendList { player_id } => player("social_friend_list", player_id, false),
            SocialBlockList { player_id } => player("social_block_list", player_id, false),
            SocialMuteSet { player_id, .. } => player("social_mute_set", player_id, true),
            SocialMuteClear { player_id } => player("social_mute_clear", player_id, true),
            SocialAbuseList {
                sender_id: Some(id),
                ..
            } => player("social_abuse_list", id, false),
            SocialAbuseList {
                sender_id: None, ..
            } => ("social_abuse_list", "service", "social_abuse".into(), false),
            SocialGuildCreate {
                leader_player_id, ..
            } => player("social_guild_create", leader_player_id, true),
            SocialGuildGet { guild_id } => guild("social_guild_get", guild_id, false),
            SocialGuildMemberAdd { guild_id, .. } => {
                guild("social_guild_member_add", guild_id, true)
            }
            SocialGuildMemberRemove { guild_id, .. } => {
                guild("social_guild_member_remove", guild_id, true)
            }
            SocialGuildDisband { guild_id } => guild("social_guild_disband", guild_id, true),
            SocialRankingList { .. } => ("social_ranking_list", "service", "ranking".into(), false),
            F6PolicyCheck { .. } => ("f6_policy_check", "service", "f6_policy".into(), false),
            F4PolicyCheck { .. } => ("f4_policy_check", "service", "f4_policy".into(), false),
            F3PolicyCheck { .. } => ("f3_policy_check", "service", "f3_policy".into(), false),
            F5PolicyCheck { .. } => ("f5_policy_check", "service", "f5_policy".into(), false),
            ListRooms {} | CloseRoom { .. } | F2Runtime { .. } => {
                unreachable!("handled by live admin")
            }
        }
    }
}

pub type F6CheckFn = fn(Option<&Path>, Option<i64>) -> io::Result<Value>;

pub fn execute_with_audit(
    s: &mut Store,
    admin: &Admin<'_>,
    cmd: Command,
    f6_check: Option<F6CheckFn>,
) -> Result<Value, Error> {
    admin.validate()?;
    let (op, kind, id, recorded) = cmd.audit_context();
    let result = execute_command(s, admin, cmd, f6_check);
    match &result {
        Ok(value) if recorded && value["replayed"] == true => {
            s.operator_event(admin, op, (kind, &id), "replayed")?;
        }
        Ok(_) if !recorded => {
            s.operator_event(admin, op, (kind, &id), "ok")?;
        }
        Err(e) => {
            s.operator_event(admin, op, (kind, &id), &e.to_string())?;
        }
        _ => {}
    }
    result
}

pub fn execute_command(
    s: &mut Store,
    admin: &Admin<'_>,
    command: Command,
    f6_check: Option<F6CheckFn>,
) -> Result<Value, Error> {
    Ok(match command {
        Command::AuditList { filter } => json!({"audit": s.operator_audit(filter)?}),
        Command::Delete { account_id } => {
            s.delete_account(admin, account_id, None)?;
            json!({"ok": true})
        }
        Command::RecoveryReset { account_id } => {
            let code = s.reset_recovery(admin, account_id, None)?;
            json!({"recovery_code": code.as_str()})
        }
        Command::ListRooms {} | Command::CloseRoom { .. } | Command::F2Runtime { .. } => {
            return Err(Error::InvalidInput);
        }
        Command::MatchHistoryAccount { account_id, limit } => {
            json!({"matches": s.match_history(admin, HistoryFilter::Account(account_id), limit)?})
        }
        Command::MatchHistoryRoom { room_id, limit } => {
            json!({"matches": s.match_history(admin, HistoryFilter::Room(room_id), limit)?})
        }
        Command::Init {} => json!({"schema": SCHEMA_VERSION}),
        Command::BeginInstance {} => json!({"epoch": s.begin_instance(admin, accounts::utc()?)?}),
        Command::Create {
            login,
            name,
            password,
        } => {
            json!({"player": s.create_account(admin, &login, &name, password.0.as_bytes(), None)?})
        }
        Command::Lookup { login } => json!({"player": s.lookup(&login)?}),
        Command::SearchAccounts { query, limit } => {
            json!({"users": s.search_accounts(query.as_deref(), limit.unwrap_or(25))?})
        }
        Command::Login {
            login,
            password,
            ttl_seconds,
        } => {
            let g = s.login_current(&login, password.0.as_bytes(), ttl_seconds)?;
            json!({"player": g.player, "expires_at": g.expires_at, "token": g.token.expose_secret()})
        }
        Command::Authorize { token, player_id } => {
            json!({"player": s.authorize(&Token::parse(&token.0)?, player_id, accounts::utc()?)?})
        }
        Command::Revoke { account_id } => {
            s.revoke(admin, account_id, None)?;
            json!({"ok": true})
        }
        Command::Disable { account_id } => {
            s.set_disabled(admin, account_id, true, None)?;
            json!({"ok": true})
        }
        Command::Enable { account_id } => {
            s.set_disabled(admin, account_id, false, None)?;
            json!({"ok": true})
        }
        Command::SetGm { account_id, is_gm } => {
            s.set_gm_role(admin, account_id, is_gm, None)?;
            json!({"ok": true, "account_id": account_id, "is_gm": is_gm})
        }
        Command::Rename {
            account_id,
            name,
            expected_version,
        } => json!({"player": s.rename_player(admin, account_id, &name, expected_version, None)?}),
        Command::Reset {
            account_id,
            password,
        } => {
            s.reset_password(admin, account_id, password.0.as_bytes(), None)?;
            json!({"ok": true})
        }
        Command::ProfileGet { player_id } => json!({
            "profile": s.get_profile(player_id)?,
            "cash": s.get_cash(player_id)?,
            "equipped": s.list_equipped(player_id)?,
        }),
        Command::LedgerList { player_id, limit } => {
            json!({"ledger": s.list_ledger(player_id, limit)?})
        }
        Command::CashLedgerList { player_id, limit } => {
            json!({"cash_ledger": s.list_cash_ledger(player_id, limit)?})
        }
        Command::InventoryList { player_id } => {
            json!({"inventory": s.list_inventory(player_id, accounts::utc()?)?})
        }
        Command::AdminGrantLucci {
            player_id,
            lucci_delta,
            idempotency_key,
        } => serde_json::to_value(s.admin_grant_lucci(
            admin,
            player_id,
            lucci_delta,
            &idempotency_key,
            None,
        )?)
        .map_err(|_| Error::Storage)?,
        Command::AdminGrantCash {
            player_id,
            cash_delta,
            idempotency_key,
        } => serde_json::to_value(s.admin_grant_cash(
            admin,
            player_id,
            cash_delta,
            &idempotency_key,
            None,
        )?)
        .map_err(|_| Error::Storage)?,
        Command::ServerSetUnlockAll { unlock_all } => {
            let applied = s.set_unlock_all_override(admin, unlock_all, None)?;
            json!({"ok": true, "unlock_all": applied})
        }
        Command::VoucherList {} => {
            json!({"vouchers": s.list_vouchers()?})
        }
        Command::VoucherCreate {
            coupon_code,
            lucci_reward,
            cash_reward,
            items,
            max_uses,
            enabled,
            note,
        } => {
            let voucher = s.create_custom_voucher(
                admin,
                &accounts::CreateCustomVoucherParams {
                    coupon_code,
                    lucci_reward,
                    cash_reward,
                    items,
                    max_uses,
                    enabled,
                    note,
                },
                None,
            )?;
            json!({"ok": true, "voucher": voucher})
        }
        Command::VoucherToggle {
            coupon_code,
            enabled,
        } => {
            let voucher = s.toggle_custom_voucher(admin, &coupon_code, enabled, None)?;
            json!({"ok": true, "voucher": voucher})
        }
        Command::VoucherDelete { coupon_code } => {
            let deleted = s.delete_custom_voucher(admin, &coupon_code, None)?;
            json!({"ok": true, "deleted": deleted})
        }
        Command::ShopOverrideList {} => {
            json!({"overrides": s.list_shop_item_overrides()?})
        }
        Command::ShopOverrideUpsert {
            item_key,
            price,
            ref_price,
            currency,
            enabled,
            note,
        } => {
            let override_row = s.upsert_shop_item_override(
                admin,
                &accounts::UpsertShopItemOverrideParams {
                    item_key,
                    price,
                    ref_price,
                    currency,
                    enabled,
                    note,
                },
                None,
            )?;
            json!({"ok": true, "override": override_row})
        }
        Command::ShopOverrideDelete { item_key } => {
            let deleted = s.delete_shop_item_override(admin, item_key, None)?;
            json!({"ok": true, "deleted": deleted})
        }
        Command::ShopCampaignList {} => {
            json!({"campaigns": s.list_shop_sale_campaigns()?})
        }
        Command::ShopCampaignCreate {
            name,
            discount_percent,
            target_scope,
            item_keys,
            start_utc,
            end_utc,
            enabled,
        } => {
            let campaign = s.create_shop_sale_campaign(
                admin,
                &accounts::CreateShopSaleCampaignParams {
                    name,
                    discount_percent,
                    target_scope,
                    item_keys,
                    start_utc,
                    end_utc,
                    enabled,
                },
                None,
            )?;
            json!({"ok": true, "campaign": campaign})
        }
        Command::ShopCampaignToggle { id, enabled } => {
            let campaign = s.toggle_shop_sale_campaign(admin, id, enabled, None)?;
            json!({"ok": true, "campaign": campaign})
        }
        Command::ShopCampaignDelete { id } => {
            let deleted = s.delete_shop_sale_campaign(admin, id, None)?;
            json!({"ok": true, "deleted": deleted})
        }
        Command::TlShopList {} => {
            json!({"items": s.list_tlshop_flash_items()?})
        }
        Command::TlShopUpsert {
            tl_item_key,
            sys_item_id,
            title,
            desc_text,
            qty,
            duration_days,
            grade,
            currency,
            orig_price,
            sale_price,
            badge_text,
            is_hot,
            start_utc,
            end_utc,
            enabled,
        } => {
            let item = s.upsert_tlshop_flash_item(
                admin,
                &accounts::UpsertTlShopFlashItemParams {
                    tl_item_key,
                    sys_item_id,
                    title,
                    desc_text,
                    qty,
                    duration_days,
                    grade,
                    currency,
                    orig_price,
                    sale_price,
                    badge_text,
                    is_hot,
                    start_utc,
                    end_utc,
                    enabled,
                },
                None,
            )?;
            json!({"ok": true, "item": item})
        }
        Command::TlShopDelete { tl_item_key } => {
            let deleted = s.delete_tlshop_flash_item(admin, tl_item_key, None)?;
            json!({"ok": true, "deleted": deleted})
        }
        Command::AdminGrantItem {
            player_id,
            sku_id,
            quantity,
            grant,
            idempotency_key,
        } => serde_json::to_value(s.admin_grant_item(
            admin,
            player_id,
            &sku_id,
            grant,
            quantity,
            &idempotency_key,
            None,
        )?)
        .map_err(|_| Error::Storage)?,
        Command::SocialFriendList { player_id } => {
            json!({"friends": s.list_friends(player_id, accounts::utc()?)?})
        }
        Command::SocialBlockList { player_id } => {
            json!({"blocks": s.list_blocks(player_id, accounts::utc()?)?})
        }
        Command::SocialMuteSet {
            player_id,
            duration_seconds,
            mute_reason,
        } => {
            json!({"expires_at": s.admin_set_social_mute(admin, player_id, duration_seconds, mute_reason)?})
        }
        Command::SocialMuteClear { player_id } => {
            json!({"cleared": s.admin_clear_social_mute(admin, player_id)?})
        }
        Command::SocialAbuseList {
            sender_id,
            before_id,
            limit,
        } => {
            json!({"events": s.list_chat_abuse(sender_id, before_id, limit)?})
        }
        Command::SocialGuildCreate {
            leader_player_id,
            name,
        } => {
            json!({"guild": s.admin_create_guild(admin, leader_player_id, &name)?})
        }
        Command::SocialGuildGet { guild_id } => {
            let (guild, members) = s.get_guild(guild_id)?;
            json!({"guild": guild, "members": members})
        }
        Command::SocialGuildMemberAdd {
            guild_id,
            player_id,
        } => {
            json!({"changed": s.admin_add_guild_member(admin, guild_id, player_id)?})
        }
        Command::SocialGuildMemberRemove {
            guild_id,
            player_id,
        } => {
            json!({"changed": s.admin_remove_guild_member(admin, guild_id, player_id)?})
        }
        Command::SocialGuildDisband { guild_id } => {
            s.admin_disband_guild(admin, guild_id)?;
            json!({"ok": true})
        }
        Command::SocialRankingList { offset, limit } => {
            json!({"ranking": s.ranking(offset, limit)?})
        }
        Command::F6PolicyCheck {
            policy_path,
            at_unix_secs,
        } => {
            let check = f6_check.ok_or(Error::InvalidInput)?;
            check(policy_path.as_deref(), at_unix_secs).map_err(|_| Error::InvalidInput)?
        }
        Command::F4PolicyCheck { policy_path } => {
            f4_policy_check(policy_path.as_deref()).map_err(|_| Error::InvalidInput)?
        }
        Command::F3PolicyCheck { policy_path } => {
            f3_policy_check(policy_path.as_deref()).map_err(|_| Error::InvalidInput)?
        }
        Command::F5PolicyCheck { policy_path } => {
            f5_policy_check(policy_path.as_deref()).map_err(|_| Error::InvalidInput)?
        }
    })
}

/// Bounded SQLite WAL `Busy` retry helper for live in-process admin operations.
/// Never acquires `.instance.lock` because the live `Owner` already holds it.
pub fn with_live_store<T>(
    database: &Path,
    mut op: impl FnMut(&mut Store) -> Result<T, Error>,
) -> Result<T, Error> {
    let deadline = Instant::now() + Duration::from_millis(2500);
    loop {
        let result = Store::open_existing(database).and_then(|mut store| op(&mut store));
        match result {
            Err(Error::Busy) if Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(20));
            }
            other => return other,
        }
    }
}

pub fn random_idempotency_key(prefix: &str) -> io::Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(io::Error::other)?;
    Ok(format!("{prefix}-{:032x}", u128::from_be_bytes(bytes)))
}

pub(crate) fn resolve_voucher_item_spec(
    raw_sku: &str,
    quantity: u32,
    shop_ssi1: Option<&crate::account_serving::LoadedShopSsi1Catalog>,
    _catalog: Option<&ShopCatalog>,
) -> Result<accounts::VoucherRewardItem, Error> {
    if quantity == 0 || quantity > 100_000 {
        return Err(Error::InvalidInput);
    }
    let trimmed = raw_sku.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err(Error::InvalidInput);
    }
    if let Some(rest) = trimmed.strip_prefix("kr-item-") {
        let key = rest.parse::<u32>().map_err(|_| Error::InvalidInput)?;
        if key == 0 {
            return Err(Error::InvalidInput);
        }
        if let Some(meta) = shop_ssi1.and_then(|c| c.stock_meta(key)) {
            return Ok(accounts::VoucherRewardItem {
                sku_id: format!("kr-item-{key}"),
                shop_item_key: key,
                sys_item_id: meta.sys_item_id,
                quantity,
                label: meta.name.clone(),
            });
        }
        return Ok(accounts::VoucherRewardItem {
            sku_id: format!("kr-item-{key}"),
            shop_item_key: key,
            sys_item_id: 0,
            quantity,
            label: String::new(),
        });
    }
    if let Some(rest) = trimmed.strip_prefix("kr-sysitem-") {
        let sys_id = rest.parse::<u32>().map_err(|_| Error::InvalidInput)?;
        if sys_id == 0 {
            return Err(Error::InvalidInput);
        }
        if let Some(meta) = shop_ssi1.and_then(|c| c.stock_meta_for_sys_item_id(sys_id)) {
            return Ok(accounts::VoucherRewardItem {
                sku_id: meta.sku_id.clone(),
                shop_item_key: meta.item_key,
                sys_item_id: sys_id,
                quantity,
                label: meta.name.clone(),
            });
        }
        return Ok(accounts::VoucherRewardItem {
            sku_id: format!("kr-sysitem-{sys_id}"),
            shop_item_key: 0,
            sys_item_id: sys_id,
            quantity,
            label: String::new(),
        });
    }
    if trimmed.bytes().all(|b| b.is_ascii_digit()) {
        let num = trimmed.parse::<u32>().map_err(|_| Error::InvalidInput)?;
        if num == 0 {
            return Err(Error::InvalidInput);
        }
        if let Some(meta) = shop_ssi1.and_then(|c| c.stock_meta(num)) {
            return Ok(accounts::VoucherRewardItem {
                sku_id: meta.sku_id.clone(),
                shop_item_key: meta.item_key,
                sys_item_id: meta.sys_item_id,
                quantity,
                label: meta.name.clone(),
            });
        }
        if let Some(meta) = shop_ssi1.and_then(|c| c.stock_meta_for_sys_item_id(num)) {
            return Ok(accounts::VoucherRewardItem {
                sku_id: meta.sku_id.clone(),
                shop_item_key: meta.item_key,
                sys_item_id: num,
                quantity,
                label: meta.name.clone(),
            });
        }
        return Ok(accounts::VoucherRewardItem {
            sku_id: format!("kr-item-{num}"),
            shop_item_key: num,
            sys_item_id: 0,
            quantity,
            label: String::new(),
        });
    }
    accounts::sku(trimmed)?;
    let (shop_item_key, sys_item_id) = if let Some(char_idx) = trimmed
        .strip_prefix("character.")
        .and_then(|s| s.parse::<u32>().ok())
    {
        let sys_id = shop_ssi1
            .and_then(|c| {
                c.bomber_unlock_sys_ids()
                    .get(char_idx.saturating_sub(2) as usize)
                    .copied()
            })
            .unwrap_or(0);
        let key = if sys_id != 0 {
            shop_ssi1
                .and_then(|c| c.item_key_for_sys_item_id(sys_id))
                .unwrap_or(0)
        } else {
            0
        };
        (key, sys_id)
    } else {
        (0, 0)
    };
    Ok(accounts::VoucherRewardItem {
        sku_id: trimmed.to_owned(),
        shop_item_key,
        sys_item_id,
        quantity,
        label: String::new(),
    })
}

pub(crate) fn push_live_cash18(
    player_id: i64,
    display_name: &str,
    cash: u64,
    lobby_chat: &crate::ingame_tls::lobby_chat::Directory,
    full_game: Option<&Arc<crate::ingame_tls::live_fullgame::LiveFullGameHub>>,
) -> bool {
    let Ok(wire_cash) = kr_wire::kr00967::wire_cash_u32(cash) else {
        return false;
    };
    let Ok(body) = kr_wire::kr00967::cash18(0, wire_cash) else {
        return false;
    };
    let packets = [(kr_wire::kr00967::CASH_SYNC_S2C_OPCODE, body)];
    if let Some(fg) = full_game
        && fg.deliver_packets_to_player(player_id, &packets)
    {
        return true;
    }
    lobby_chat
        .deliver_packets_to_player(display_name, &packets)
        .unwrap_or(false)
}

pub(crate) fn push_live_lucci135(
    player_id: i64,
    display_name: &str,
    lucci: i64,
    lobby_chat: &crate::ingame_tls::lobby_chat::Directory,
    full_game: Option<&Arc<crate::ingame_tls::live_fullgame::LiveFullGameHub>>,
) -> bool {
    let Ok(wire_lucci) = kr_wire::kr00967::wire_lucci_u32(lucci) else {
        return false;
    };
    let Ok(body) = kr_wire::kr00967::lucci135(0, wire_lucci) else {
        return false;
    };
    let packets = [(135u32, body)];
    if let Some(fg) = full_game
        && fg.deliver_packets_to_player(player_id, &packets)
    {
        return true;
    }
    lobby_chat
        .deliver_packets_to_player(display_name, &packets)
        .unwrap_or(false)
}

pub fn validate_policy_path(path: &Path, policy_name: &str) -> io::Result<()> {
    if path.as_os_str().is_empty()
        || path
            .components()
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid {policy_name} path"),
        ));
    }
    for parent in path
        .ancestors()
        .skip(1)
        .filter(|parent| !parent.as_os_str().is_empty())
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

struct DuplicateSeed;
struct DuplicateVisitor;

impl<'de> DeserializeSeed<'de> for DuplicateSeed {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<(), D::Error> {
        deserializer.deserialize_any(DuplicateVisitor)
    }
}

impl<'de> Visitor<'de> for DuplicateVisitor {
    type Value = ();

    fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("a JSON value")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<(), M::Error> {
        let mut keys = std::collections::BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !keys.insert(key) {
                return Err(serde::de::Error::custom("duplicate JSON field"));
            }
            map.next_value_seed(DuplicateSeed)?;
        }
        Ok(())
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut sequence: S) -> Result<(), S::Error> {
        while sequence.next_element_seed(DuplicateSeed)?.is_some() {}
        Ok(())
    }

    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_string<E>(self, _: String) -> Result<(), E> {
        Ok(())
    }
    fn visit_none<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
}

pub fn reject_duplicate_json(input: &str) -> Result<(), serde_json::Error> {
    let mut deserializer = serde_json::Deserializer::from_str(input);
    deserializer.deserialize_any(DuplicateVisitor)?;
    deserializer.end()
}

pub fn load_f4_policy(path: Option<&Path>) -> io::Result<(F4ExtendedPolicyBundle, Value)> {
    let Some(path) = path else {
        return Ok((F4ExtendedPolicyBundle::default(), json!({})));
    };
    validate_policy_path(path, "f4_extended_policy")?;
    let contents = fs::read_to_string(path)?;
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid f4_extended_policy configuration",
        )
    };
    if !contents.trim_start().starts_with('{') {
        return Err(invalid());
    }
    reject_duplicate_json(&contents).map_err(|_| invalid())?;
    let policy: F4ExtendedPolicyBundle = serde_json::from_str(&contents).map_err(|_| invalid())?;
    let value: Value = serde_json::from_str(&contents).map_err(|_| invalid())?;
    Ok((policy, value))
}

pub fn f4_policy_check(policy_path: Option<&Path>) -> io::Result<Value> {
    let (_policy, value) = load_f4_policy(policy_path)?;
    let policies = [
        "powerup_kits",
        "booster_tickets",
        "titles",
        "level_rewards",
        "lucci_vault",
        "record_erasers",
        "gift_coupons",
        "second_password",
        "upgrades",
    ]
    .into_iter()
    .map(|name| {
        let enabled = value
            .get(name)
            .and_then(|policy| policy.get("enabled"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        (name.into(), json!({"enabled": enabled, "active": enabled}))
    })
    .collect::<serde_json::Map<_, _>>();
    Ok(json!({"default_enabled": false, "policies": policies}))
}

pub fn f2_modes_status() -> serde_json::Result<Value> {
    serde_json::to_value(crate::room_modes::status_snapshot())
}

pub fn f4_security_kits_status(policy_path: Option<&Path>) -> OpsResult<Value> {
    let (bundle, _) = load_f4_policy(policy_path)?;
    let snapshot = F4SecurityKitsRuntime::from_bundle(&bundle)?.snapshot()?;
    Ok(json!({
        "default_enabled": false,
        "snapshot": snapshot,
        "policy_enabled": {
            "powerup_kits": bundle.powerup_kits.enabled,
            "second_password": bundle.second_password.enabled,
        },
        "powerup_kits_non_empty": !bundle.powerup_kits.kits.is_empty(),
    }))
}

pub fn load_f3_policy(policy_path: Option<&Path>) -> io::Result<F3PvePolicy> {
    match policy_path {
        None => Ok(F3PvePolicy::default()),
        Some(path) => {
            validate_policy_path(path, "f3_pve_policy")?;
            let contents = fs::read_to_string(path)?;
            serde_json::from_str(&contents).map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid f3_pve_policy configuration",
                )
            })
        }
    }
}

pub fn f3_policy_check(policy_path: Option<&Path>) -> io::Result<Value> {
    let policy = load_f3_policy(policy_path)?;
    let monster_s1_dispatch = match policy.ensure_dispatch_allowed(PveModeFamily::MonsterS1) {
        Ok(()) => "allowed",
        Err(DispatchRejection::Disabled) => "disabled",
        Err(DispatchRejection::WineEvidenceRequired(_)) => "wine_evidence_required",
    };
    let monster_attack_authority = match MonsterAttackGuard::AUTHORITY {
        PveAuthority::HostCandidate => "host_candidate",
        PveAuthority::ServerAuthoritative => "server_authoritative",
        PveAuthority::Unmeasured => "unmeasured",
    };
    Ok(json!({
        "default_enabled": F3PvePolicy::default().enabled,
        "enabled": policy.enabled,
        "authority_default": "unmeasured",
        "dispatch": {"monster_s1": monster_s1_dispatch},
        "monster_attack_guard": {
            "authority": monster_attack_authority,
            "requires_current_host": true,
            "requires_current_round_epoch": true,
            "requires_increasing_attack_sequence": true,
        },
    }))
}

pub fn load_f6_policy(path: Option<&Path>) -> io::Result<F6EventPolicy> {
    let Some(path) = path else {
        return Ok(F6EventPolicy::disabled_default());
    };
    validate_policy_path(path, "f6_events_policy")?;
    F6EventPolicy::from_path(path)
}

pub fn load_f7_policy(policy_path: Option<&Path>) -> OpsResult<CustomMapPolicy> {
    Ok(match policy_path {
        None => CustomMapPolicy::default(),
        Some(path) => {
            validate_policy_path(path, "f7_custom_map_policy")?;
            CustomMapPolicy::from_path(path)?
        }
    })
}

pub fn f7_policy_check(policy_path: Option<&Path>) -> OpsResult<Value> {
    let policy = load_f7_policy(policy_path)?;
    Ok(json!({
        "default_enabled": false,
        "enabled": policy.enabled,
        "max_maps_per_owner": policy.max_maps_per_owner,
        "max_payload_bytes": policy.max_payload_bytes,
        "wire_contract": "unmeasured",
    }))
}

pub fn load_f5_policy(policy_path: Option<&Path>) -> io::Result<F5SocialPolicy> {
    match policy_path {
        None => Ok(F5SocialPolicy::default()),
        Some(path) => {
            validate_policy_path(path, "f5_social_policy")?;
            let contents = fs::read_to_string(path)?;
            if !contents.trim_start().starts_with('{') || reject_duplicate_json(&contents).is_err()
            {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid f5_social_policy configuration",
                ));
            }
            F5SocialPolicy::load_from_path(path).map_err(|error| {
                io::Error::new(
                    error.kind(),
                    format!("invalid f5_social_policy configuration: {error}"),
                )
            })
        }
    }
}

pub fn f5_all_disabled(policy: &F5SocialPolicy) -> bool {
    !policy.whisper
        && !policy.guild_chat
        && policy.megaphone.is_none()
        && policy.note_inbox_cap.is_none()
        && !policy.couple
        && policy.plaza_zones.is_empty()
}

pub fn f5_policy_check(policy_path: Option<&Path>) -> io::Result<Value> {
    let policy = load_f5_policy(policy_path)?;
    let plaza_names = policy
        .plaza_zones
        .keys()
        .map(|zone| match zone {
            F5PlazaZone::LobbySquare => "lobby_square",
            F5PlazaZone::LobbyCaffe => "lobby_caffe",
            F5PlazaZone::LobbyClothing => "lobby_clothing",
            F5PlazaZone::LobbyJewelry => "lobby_jewelry",
            F5PlazaZone::LobbyPet => "lobby_pet",
            F5PlazaZone::Square => "square",
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    Ok(json!({
        "whisper": policy.whisper,
        "guild_chat": policy.guild_chat,
        "megaphone": policy.megaphone.is_some(),
        "note_inbox_cap": policy.note_inbox_cap.map(|cap| cap.get()),
        "couple": policy.couple,
        "plaza_zones": {
            "count": plaza_names.len(),
            "names": plaza_names,
        },
        "all_disabled": f5_all_disabled(&policy),
    }))
}

pub fn policy_audit_paths(
    f3: Option<&Path>,
    f4: Option<&Path>,
    f5: Option<&Path>,
    f6: Option<&Path>,
    f7: Option<&Path>,
) -> OpsResult<Value> {
    let f3 = load_f3_policy(f3)?;
    let (f4, _) = load_f4_policy(f4)?;
    let f5 = load_f5_policy(f5)?;
    let f6 = load_f6_policy(f6)?;
    let f7 = load_f7_policy(f7)?;
    Ok(json!({
        "F3": {"enabled": f3.enabled},
        "F4": {"enabled": f4.powerup_kits.enabled || f4.booster_tickets.enabled
            || f4.titles.enabled || f4.level_rewards.enabled || f4.lucci_vault.enabled
            || f4.record_erasers.enabled || f4.gift_coupons.enabled
            || f4.second_password.enabled || f4.upgrades.enabled},
        "F5": {"enabled": !f5_all_disabled(&f5)},
        "F6": {"enabled": f6.enabled_systems().next().is_some()
            || f6.enabled_extended_systems().next().is_some()},
        "F7": {"enabled": f7.enabled},
    }))
}

pub fn f4_coupon_catalog(path: Option<&Path>) -> OpsResult<ShopCatalog> {
    use accounts::Validate;
    let Some(path) = path else {
        return Ok(ShopCatalog::default());
    };
    validate_policy_path(path, "shop_catalog")?;
    let contents = fs::read_to_string(path)?;
    let invalid = "invalid shop_catalog configuration";
    if !contents.trim_start().starts_with('{') {
        return Err(invalid.into());
    }
    let catalog: ShopCatalog = serde_json::from_str(&contents).map_err(|_| invalid)?;
    catalog.validate().map_err(|_| invalid)?;
    Ok(catalog)
}

pub fn validate_label<'a>(label: &'a str, name: &str) -> OpsResult<&'a str> {
    if label.is_empty() || label.trim() != label || label.chars().any(char::is_control) {
        return Err(format!("invalid {name}").into());
    }
    Ok(label)
}

pub fn resolve_operator_player(
    store: &Store,
    account: Option<&str>,
    player_id: Option<i64>,
) -> OpsResult<i64> {
    if player_id.is_some_and(|id| id <= 0) {
        return Err("invalid --player-id".into());
    }
    let account_player = account
        .map(|login| store.lookup(login).map(|player| player.player_id))
        .transpose()?;
    let resolved = match (player_id, account_player) {
        (Some(id), Some(account_id)) if id != account_id => {
            return Err("--account and --player-id identify different players".into());
        }
        (Some(id), _) | (None, Some(id)) => id,
        (None, None) => return Err(Error::InvalidInput.into()),
    };
    store.get_profile(resolved)?;
    Ok(resolved)
}

pub struct F4RedeemCouponParams<'a> {
    pub account: Option<&'a str>,
    pub player_id: Option<i64>,
    pub coupon_id: u64,
    pub request_id: u64,
    pub offer: &'a str,
    pub issued_to: u64,
    pub issued_at: u64,
    pub now: i64,
}

pub fn f4_redeem_coupon_in_store(
    store: &mut Store,
    admin: &Admin<'_>,
    policy: &F4ExtendedPolicyBundle,
    catalog: &ShopCatalog,
    params: F4RedeemCouponParams<'_>,
) -> OpsResult<Value> {
    admin.validate()?;
    let offer = validate_label(params.offer, "--offer")?;
    if params.coupon_id == 0 || params.request_id == 0 || params.issued_to == 0 || params.now < 0 {
        return Err(Error::InvalidInput.into());
    }
    let now_u64 = u64::try_from(params.now)?;
    if params.issued_at > now_u64 {
        return Err("--issued-at-unix must not exceed --now-unix".into());
    }
    if !policy.gift_coupons.enabled {
        return Err("F4 gift coupon policy is disabled".into());
    }
    let player_id = resolve_operator_player(store, params.account, params.player_id)?;
    let request = CouponRequest {
        key: OperationKey {
            account: params.issued_to,
            id: params.request_id,
        },
        coupon_id: params.coupon_id,
        offer,
        issued_to: params.issued_to,
        issued_at: params.issued_at,
        now: now_u64,
        locally_issued: true,
    };
    let (entry, replayed, result) = match store.redeem_gift_coupon(
        player_id,
        request,
        &policy.gift_coupons,
        &policy.lucci_vault,
        catalog,
    )? {
        Decision::Apply(entry) => (entry, false, "ok"),
        Decision::Replay(entry) => (entry, true, "replayed"),
    };
    let target = json!({
        "player_id": player_id,
        "coupon_id": request.coupon_id,
        "ledger_id": entry.id,
    })
    .to_string();
    let audit_id = store
        .operator_event(admin, "f4_redeem_coupon", ("f4_coupon", &target), result)
        .map_err(|error| {
            format!("F4 coupon redemption already committed; operator audit failed: {error}")
        })?;
    Ok(json!({
        "player_id": player_id,
        "coupon_id": request.coupon_id,
        "replayed": replayed,
        "ledger": entry,
        "operator_audit_request_id": audit_id,
    }))
}

pub struct F4EvaluateTitleParams<'a> {
    pub account: Option<&'a str>,
    pub player_id: Option<i64>,
    pub title: &'a str,
    pub now: i64,
}

pub fn f4_evaluate_title_in_store(
    store: &mut Store,
    admin: &Admin<'_>,
    policy: &F4ExtendedPolicyBundle,
    params: F4EvaluateTitleParams<'_>,
) -> OpsResult<Value> {
    admin.validate()?;
    if params.now < 0 {
        return Err("invalid --now-unix".into());
    }
    let title = validate_label(params.title, "--title")?;
    if !policy.titles.enabled {
        return Err("F4 title policy is disabled".into());
    }
    let player_id = resolve_operator_player(store, params.account, params.player_id)?;
    let (decision, eligible, notify_after_commit) =
        match store.evaluate_title_unlock(player_id, title, &policy.titles, params.now)? {
            Some(TitleUnlockDecision::New {
                notify_after_commit,
            }) => ("eligible", true, notify_after_commit),
            Some(TitleUnlockDecision::AlreadyUnlocked) => ("already_unlocked", true, false),
            None => ("not_eligible", false, false),
        };
    let target = json!({"player_id": player_id, "title": title, "decision": decision}).to_string();
    let audit_id = store.operator_event(admin, "f4_evaluate_title", ("f4_title", &target), "ok")?;
    Ok(json!({
        "player_id": player_id,
        "decision": decision,
        "eligible": eligible,
        "notify_after_commit": notify_after_commit,
        "persisted": false,
        "operator_audit_request_id": audit_id,
    }))
}

fn f4_mutation_summary(
    store: &mut Store,
    admin: &Admin<'_>,
    operation: &str,
    target_kind: &str,
    decision: Decision<LedgerEntry>,
    mut target: Value,
) -> OpsResult<Value> {
    let (entry, replayed, result) = match decision {
        Decision::Apply(entry) => (entry, false, "ok"),
        Decision::Replay(entry) => (entry, true, "replayed"),
    };
    target["ledger_id"] = json!(entry.id);
    let audit_id = store
        .operator_event(admin, operation, (target_kind, &target.to_string()), result)
        .map_err(|error| {
            format!("{operation} already committed; operator audit failed: {error}")
        })?;
    target["replayed"] = json!(replayed);
    target["ledger"] = json!(entry);
    target["operator_audit_request_id"] = json!(audit_id);
    Ok(target)
}

pub struct F4EraseRecordParams<'a> {
    pub account: Option<&'a str>,
    pub player_id: Option<i64>,
    pub request_id: u64,
    pub sku: &'a str,
    pub scope: &'a str,
    pub now: i64,
}

pub fn f4_erase_record_in_store(
    store: &mut Store,
    admin: &Admin<'_>,
    policy: &F4ExtendedPolicyBundle,
    params: F4EraseRecordParams<'_>,
) -> OpsResult<Value> {
    admin.validate()?;
    if params.request_id == 0 {
        return Err("invalid --request-id".into());
    }
    if params.now < 0 {
        return Err("invalid --now-unix".into());
    }
    let sku = validate_label(params.sku, "--sku")?;
    let scope = match params.scope {
        "level" => RecordScope::Level,
        "win_loss" => RecordScope::WinLoss,
        _ => return Err("invalid --scope (expected level or win_loss)".into()),
    };
    if !policy.record_erasers.enabled {
        return Err("F4 record eraser policy is disabled".into());
    }
    let player_id = resolve_operator_player(store, params.account, params.player_id)?;
    let request = RecordEraserOperation {
        key: params.request_id,
        sku,
        scope,
    };
    let decision =
        store.apply_record_eraser(player_id, request, &policy.record_erasers, params.now)?;
    f4_mutation_summary(
        store,
        admin,
        "f4_erase_record",
        "f4_eraser",
        decision,
        json!({"player_id": player_id, "request_id": params.request_id, "sku": sku, "scope": params.scope}),
    )
}

pub struct F4UpgradeItemParams<'a> {
    pub account: Option<&'a str>,
    pub player_id: Option<i64>,
    pub request_id: u64,
    pub sku: &'a str,
    pub family: &'a str,
    pub level: u16,
    pub roll_bps: u16,
    pub now: i64,
}

pub fn f4_upgrade_item_in_store(
    store: &mut Store,
    admin: &Admin<'_>,
    policy: &F4ExtendedPolicyBundle,
    params: F4UpgradeItemParams<'_>,
) -> OpsResult<Value> {
    admin.validate()?;
    if params.request_id == 0 {
        return Err("invalid --request-id".into());
    }
    if params.now < 0 {
        return Err("invalid --now-unix".into());
    }
    let sku = validate_label(params.sku, "--sku")?;
    if params.roll_bps >= BASIS_POINTS {
        return Err("invalid --roll-bps (expected 0..9999)".into());
    }
    let family = match params.family {
        "item" => UpgradeFamily::Item,
        "pet" => UpgradeFamily::Pet,
        "water_balloon" => UpgradeFamily::WaterBalloon,
        "rpg_gear" => UpgradeFamily::RpgGear,
        _ => {
            return Err("invalid --family (expected item, pet, water_balloon or rpg_gear)".into());
        }
    };
    if !policy.upgrades.enabled {
        return Err("F4 upgrade policy is disabled".into());
    }
    let player_id = resolve_operator_player(store, params.account, params.player_id)?;
    let request = ItemUpgradeOperation {
        key: params.request_id,
        sku,
        family,
        level: params.level,
        roll_bps: params.roll_bps,
    };
    let decision = store.apply_item_upgrade(player_id, request, &policy.upgrades, params.now)?;
    f4_mutation_summary(
        store,
        admin,
        "f4_upgrade_item",
        "f4_upgrade",
        decision,
        json!({"player_id": player_id, "request_id": params.request_id, "sku": sku, "family": params.family, "level": params.level}),
    )
}

pub const F6_RUNTIME_ACTOR: &str = "f6-event-runtime";
pub const F6_CLAIM_OP: &str = "f6_claim_event";
pub const F6_CLAIM_TARGET: &str = "f6_event_claim";

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct F6ClaimAudit {
    pub digest: String,
    pub event_id: String,
    pub season_key: Option<String>,
}

fn audit_rows(store: &Store, filter: impl Fn() -> AuditFilter) -> Result<Vec<AuditRow>, Error> {
    let mut before_id = None;
    let mut rows = Vec::new();
    loop {
        let page = store.operator_audit(AuditFilter {
            before_id,
            limit: Some(100),
            ..filter()
        })?;
        let Some(last) = page.last() else {
            return Ok(rows);
        };
        before_id = Some(last.id);
        rows.extend(page);
    }
}

pub fn f6_policy_rejection(rejection: QuotaRejection) -> Box<dyn std::error::Error + Send + Sync> {
    format!("F6 claim rejected: {rejection:?}").into()
}

pub fn check_f6_claim_history(
    store: &Store,
    policy: &F6EventPolicy,
    claim: &F6ClaimAudit,
    player_id: i64,
    now: i64,
) -> OpsResult<()> {
    let incomplete = || "incomplete F6 claim audit history";
    let mut metadata = HashMap::new();
    for row in audit_rows(store, || AuditFilter {
        operation: Some(F6_CLAIM_OP.into()),
        target_kind: Some(F6_CLAIM_TARGET.into()),
        result: Some("ok".into()),
        ..AuditFilter::default()
    })? {
        let record: F6ClaimAudit =
            serde_json::from_str(row.target_id.as_deref().ok_or_else(incomplete)?)
                .map_err(|_| incomplete())?;
        if metadata.insert(record.digest.clone(), record).is_some() {
            return Err(incomplete().into());
        }
    }
    let (mut hourly, mut minute, mut daily, mut seasonal) = (0u64, 0u64, 0u64, 0u64);
    for row in audit_rows(store, || AuditFilter {
        actor: Some(F6_RUNTIME_ACTOR.into()),
        ..AuditFilter::default()
    })? {
        let (digest, _) = row
            .reason
            .strip_prefix("f6:v1:")
            .and_then(|reason| reason.split_once(':'))
            .ok_or_else(incomplete)?;
        let previous = metadata.remove(digest).ok_or_else(incomplete)?;
        if digest == claim.digest {
            return Err("duplicate F6 claim".into());
        }
        if previous.event_id != claim.event_id {
            continue;
        }
        let target = row
            .target_id
            .as_deref()
            .and_then(|id| id.parse::<i64>().ok())
            .filter(|_| row.target_kind.as_deref() == Some("player"))
            .ok_or_else(incomplete)?;
        if row.at_utc > now {
            return Err(f6_policy_rejection(QuotaRejection::ClockRegression));
        }
        minute += u64::from(row.at_utc / 60 == now / 60);
        if target == player_id {
            hourly += u64::from(row.at_utc / 3_600 == now / 3_600);
            daily += u64::from(row.at_utc / 86_400 == now / 86_400);
            seasonal += u64::from(previous.season_key == claim.season_key);
        }
    }
    if !metadata.is_empty() {
        return Err(incomplete().into());
    }

    let extended = policy
        .enabled_extended_systems()
        .find(|(name, _)| *name == claim.event_id);
    let rates = match extended {
        Some((_, system)) => system.rate_caps,
        None => {
            policy
                .enabled_systems()
                .find(|(name, _)| *name == claim.event_id)
                .ok_or(Error::InvalidInput)?
                .1
                .rate_caps
        }
    };
    if hourly >= u64::from(rates.per_account_per_hour) {
        return Err(f6_policy_rejection(QuotaRejection::AccountQuotaExceeded));
    }
    if minute >= u64::from(rates.global_per_minute) {
        return Err(f6_policy_rejection(QuotaRejection::GlobalQuotaExceeded));
    }
    if let Some((_, system)) = extended {
        if daily >= u64::from(system.max_grants_per_day) {
            return Err(f6_policy_rejection(
                QuotaRejection::ExtendedDailyQuotaExceeded,
            ));
        }
        if seasonal >= u64::from(system.max_grants_per_season) {
            return Err(f6_policy_rejection(
                QuotaRejection::ExtendedSeasonQuotaExceeded,
            ));
        }
    }
    Ok(())
}

pub struct F6ClaimEventParams<'a> {
    pub account: Option<&'a str>,
    pub player_id: Option<i64>,
    pub event_id: &'a str,
    pub claim_id: Option<&'a str>,
    pub reward: F6Reward<'a>,
    pub now: i64,
}

pub fn f6_claim_event_preflight(
    policy: &F6EventPolicy,
    admin: &Admin<'_>,
    event_id: &str,
    claim_id: Option<&str>,
    now: i64,
) -> OpsResult<()> {
    admin.validate()?;
    if admin.actor == F6_RUNTIME_ACTOR {
        return Err("reserved F6 runtime operator".into());
    }
    if claim_id.is_some_and(|id| !(1..=128).contains(&id.len()) || id.chars().any(char::is_control))
    {
        return Err("invalid --claim-id".into());
    }
    policy
        .check_operation(&mut F6QuotaTracker::default(), event_id, 1, now)
        .map_err(f6_policy_rejection)?;
    Ok(())
}

pub fn f6_claim_event_in_store(
    store: &mut Store,
    admin: &Admin<'_>,
    policy: F6EventPolicy,
    params: F6ClaimEventParams<'_>,
) -> OpsResult<Value> {
    f6_claim_event_preflight(&policy, admin, params.event_id, params.claim_id, params.now)?;
    let account_player_id = params
        .account
        .map(|login| {
            store
                .lookup(login)
                .map(|player| player.player_id)
                .map_err(|error| format!("F6 account lookup failed: {error}"))
        })
        .transpose()?;
    let player_id = match (params.player_id, account_player_id) {
        (Some(pid), Some(apid)) if pid != apid => {
            return Err("--account and --player-id identify different players".into());
        }
        (Some(pid), _) | (None, Some(pid)) => pid,
        (None, None) => return Err(Error::InvalidInput.into()),
    };
    store
        .get_profile(player_id)
        .map_err(|error| format!("F6 player lookup failed: {error}"))?;

    let identity = serde_json::to_vec(&(
        "kr-admin/f6-claim-event/v1",
        params.event_id,
        player_id,
        params.claim_id,
    ))?;
    let key = Sha256::digest(&identity)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    let audit = F6ClaimAudit {
        digest: Sha256::digest(key.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        event_id: params.event_id.into(),
        season_key: policy
            .enabled_extended_systems()
            .find(|(name, _)| *name == params.event_id)
            .map(|(_, system)| system.season_key.clone()),
    };
    check_f6_claim_history(store, &policy, &audit, player_id, params.now)?;
    let target_id = serde_json::to_string(&audit)?;
    let mut runtime = F6EventRuntime::new(store, policy)?;
    match runtime.claim(
        F6Claim {
            key: &key,
            system: params.event_id,
            player_id,
            reward: params.reward,
        },
        params.now,
    ) {
        Ok(ClaimOutcome::Granted) => {}
        Ok(ClaimOutcome::Replayed) => return Err("duplicate F6 claim".into()),
        Err(ClaimError::Policy(rejection)) => return Err(f6_policy_rejection(rejection)),
        Err(ClaimError::Accounts(error)) => return Err(error.into()),
        Err(error) => return Err(format!("F6 claim rejected: {error:?}").into()),
    }

    let operator_audit_id = store
        .operator_event(admin, F6_CLAIM_OP, (F6_CLAIM_TARGET, &target_id), "ok")
        .map_err(|error| format!("F6 grant committed; operator audit failed: {error}"))?;
    Ok(json!({
        "granted": true,
        "event_id": params.event_id,
        "player_id": player_id,
        "claimed_at_unix": params.now,
        "reward": params.reward,
        "operator_audit_request_id": operator_audit_id,
    }))
}

static NEXT_LIVE_REG: AtomicU64 = AtomicU64::new(1);

enum LiveHandle {
    Quinn {
        connection: quinn::Connection,
        authorities: Vec<LocalAuthority>,
    },
    Tcp {
        cancel: watch::Sender<bool>,
    },
}

struct LiveConnectionEntry {
    account_ids: Vec<i64>,
    handle: LiveHandle,
}

/// Thread-safe registry of live in-game connections for online presence and immediate kick.
#[derive(Default)]
pub struct LiveSessionRegistry {
    entries: Mutex<HashMap<u64, LiveConnectionEntry>>,
}

pub struct LiveRegistration {
    registry: Arc<LiveSessionRegistry>,
    id: u64,
}

impl Drop for LiveRegistration {
    fn drop(&mut self) {
        if let Ok(mut entries) = self.registry.entries.lock() {
            entries.remove(&self.id);
        }
    }
}

impl LiveSessionRegistry {
    pub fn register_quinn(
        self: &Arc<Self>,
        authorities: &[LocalAuthority],
        connection: quinn::Connection,
    ) -> LiveRegistration {
        let id = NEXT_LIVE_REG.fetch_add(1, Ordering::Relaxed);
        let account_ids = authorities
            .iter()
            .map(|a| a.player().account_id)
            .collect::<Vec<_>>();
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(
                id,
                LiveConnectionEntry {
                    account_ids,
                    handle: LiveHandle::Quinn {
                        connection,
                        authorities: authorities.to_vec(),
                    },
                },
            );
        }
        LiveRegistration {
            registry: self.clone(),
            id,
        }
    }

    pub fn update_quinn(
        &self,
        reg: &LiveRegistration,
        authorities: &[LocalAuthority],
        connection: quinn::Connection,
    ) {
        let account_ids = authorities
            .iter()
            .map(|a| a.player().account_id)
            .collect::<Vec<_>>();
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(
                reg.id,
                LiveConnectionEntry {
                    account_ids,
                    handle: LiveHandle::Quinn {
                        connection,
                        authorities: authorities.to_vec(),
                    },
                },
            );
        }
    }

    pub fn register_tcp(
        self: &Arc<Self>,
        player: &Player,
    ) -> (LiveRegistration, watch::Receiver<bool>) {
        let id = NEXT_LIVE_REG.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = watch::channel(false);
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(
                id,
                LiveConnectionEntry {
                    account_ids: vec![player.account_id],
                    handle: LiveHandle::Tcp { cancel: tx },
                },
            );
        }
        (
            LiveRegistration {
                registry: self.clone(),
                id,
            },
            rx,
        )
    }

    pub fn is_account_online(&self, account_id: i64) -> bool {
        self.entries.lock().is_ok_and(|entries| {
            entries
                .values()
                .any(|e| e.account_ids.contains(&account_id))
        })
    }

    pub fn online_account_ids(&self) -> HashSet<i64> {
        let Ok(entries) = self.entries.lock() else {
            return HashSet::new();
        };
        entries
            .values()
            .flat_map(|e| e.account_ids.iter().copied())
            .collect()
    }

    pub fn kick_account(&self, account_id: i64) -> usize {
        let removed = {
            let Ok(mut entries) = self.entries.lock() else {
                return 0;
            };
            let keys: Vec<u64> = entries
                .iter()
                .filter_map(|(&k, entry)| entry.account_ids.contains(&account_id).then_some(k))
                .collect();
            keys.into_iter()
                .filter_map(|k| entries.remove(&k))
                .collect::<Vec<_>>()
        };
        let count = removed.len();
        for entry in removed {
            match entry.handle {
                LiveHandle::Quinn {
                    connection,
                    authorities,
                } => {
                    for authority in &authorities {
                        authority.retire_kicked();
                    }
                    connection.close(
                        prelogin::ACCOUNT_SESSION_ENDED.into(),
                        b"account session ended",
                    );
                }
                LiveHandle::Tcp { cancel } => {
                    let _ = cancel.send(true);
                }
            }
        }
        count
    }
}

/// Revoke DB session + web shop token + bridge entry + live QUIC/TCP connection.
pub fn kick_account_everywhere(
    store: &mut Store,
    admin: &Admin<'_>,
    account_id: i64,
    web_shop_auth: Option<&WebShopAuth>,
    bridge: Option<&Bridge>,
    live_sessions: Option<&LiveSessionRegistry>,
) -> Result<(Player, usize), Error> {
    let player = store.player_for_account(account_id)?;
    store.revoke(admin, account_id, None)?;
    evict_runtime_account(
        account_id,
        player.player_id,
        web_shop_auth,
        bridge,
        live_sessions,
    )
    .map(|disconnected| (player, disconnected))
}

pub fn evict_runtime_account(
    account_id: i64,
    player_id: i64,
    web_shop_auth: Option<&WebShopAuth>,
    bridge: Option<&Bridge>,
    live_sessions: Option<&LiveSessionRegistry>,
) -> Result<usize, Error> {
    if let Some(auth) = web_shop_auth {
        auth.revoke_player(player_id);
    }
    if let Some(bridge) = bridge {
        bridge.forget_player(player_id);
    }
    let disconnected = live_sessions.map_or(0, |reg| reg.kick_account(account_id));
    Ok(disconnected)
}

pub(crate) async fn list_live_rooms_in_process(
    database: PathBuf,
    actor: String,
    reason: String,
    hub: Arc<Hub>,
    instance: String,
    epoch: i64,
) -> Result<Vec<AdminRoomDetail>, Error> {
    let db_finish = database.clone();
    let (audit_id, rooms_result) = tokio::task::spawn_blocking(move || {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        let audit_id = with_live_store(&database, |store| {
            store.operator_event(&admin, "list_rooms", ("service", "rooms"), "pending")
        })?;
        let rooms = hub.admin_room_details(&instance, epoch);
        Ok::<_, Error>((audit_id, rooms))
    })
    .await
    .map_err(|_| Error::Storage)??;
    let outcome = if rooms_result.is_ok() {
        "ok"
    } else {
        "rejected"
    };
    tokio::task::spawn_blocking(move || {
        with_live_store(&db_finish, |store| {
            store.finish_operator_event(&audit_id, outcome)
        })
    })
    .await
    .map_err(|_| Error::Storage)??;
    rooms_result.map_err(|_| Error::Storage)
}

pub(crate) async fn close_live_room_in_process(
    database: PathBuf,
    actor: String,
    reason: String,
    hub: Arc<Hub>,
    instance: String,
    epoch: i64,
    target: RoomTarget,
) -> Result<Value, Error> {
    let db_finish = database.clone();
    let (audit_id, response, ticket) = tokio::task::spawn_blocking(move || {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        let audit_target = if target.instance.len() != 32
            || !target.instance.bytes().all(|b| b.is_ascii_hexdigit())
        {
            "invalid-instance".to_owned()
        } else {
            target.audit_id()
        };
        let audit_id = with_live_store(&database, |store| {
            store.operator_event(&admin, "close_room", ("room", &audit_target), "pending")
        })?;
        let (response, ticket) = if target.epoch == epoch && target.instance == instance {
            match hub.operator_close(target.key()) {
                Ok(Some(ticket)) => (json!({"ok": true}), ticket),
                Ok(None) => (json!({"error": "room not found"}), None),
                Err(_) => (json!({"error": "room service unavailable"}), None),
            }
        } else {
            (json!({"error": "stale service epoch"}), None)
        };
        Ok::<_, Error>((audit_id, response, ticket))
    })
    .await
    .map_err(|_| Error::Storage)??;
    let mut outcome = if response.get("error").is_some() {
        "rejected"
    } else {
        "ok"
    };
    let response = if let Some(ticket) = ticket
        && !matches!(
            timeout(Duration::from_secs(7), ticket.wait()).await,
            Ok(Ok(()))
        ) {
        outcome = "journal_unconfirmed";
        json!({"error": "room closed; match journal not confirmed"})
    } else {
        response
    };
    tokio::task::spawn_blocking(move || {
        with_live_store(&db_finish, |store| {
            store.finish_operator_event(&audit_id, outcome)
        })
    })
    .await
    .map_err(|_| Error::Storage)??;
    Ok(response)
}
