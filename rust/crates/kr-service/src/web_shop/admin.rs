//! Loopback-only embedded Web Admin API (`/api/admin/*`) backed by in-process `admin_ops`.

use super::{
    TokenDigest, WebShopAuth, digest_eq,
    http::{Request, Response, Status},
};
use crate::{
    account_bridge::Bridge,
    account_worker::AccountService,
    accounts::{
        AccountSummary, Admin, AuditFilter, ChatMuteReason, Error, ItemGrant, SCHEMA_VERSION,
        Store, Validate,
    },
    admin_ops::{
        self, Command, F4EraseRecordParams, F4EvaluateTitleParams, F4RedeemCouponParams,
        F4UpgradeItemParams, F6_RUNTIME_ACTOR, F6ClaimEventParams, LiveSessionRegistry, Secret,
        close_live_room_in_process, evict_runtime_account, execute_with_audit, f3_policy_check,
        f4_erase_record_in_store, f4_evaluate_title_in_store, f4_policy_check,
        f4_redeem_coupon_in_store, f4_upgrade_item_in_store, f5_policy_check,
        f6_claim_event_in_store, f7_policy_check, kick_account_everywhere,
        list_live_rooms_in_process, load_f4_policy, load_f6_policy, policy_audit_paths,
        push_live_cash18, push_live_lucci135, random_idempotency_key, resolve_voucher_item_spec,
        with_live_store,
    },
    f6_runtime::F6Reward,
    operations::RoomTarget,
    room_service::Hub,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::task::spawn_blocking;
use zeroize::Zeroizing;

static NEXT_ADMIN_OP_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Default)]
pub struct AdminPolicyPaths {
    pub f3: Option<PathBuf>,
    pub f4: Option<PathBuf>,
    pub f5: Option<PathBuf>,
    pub f6: Option<PathBuf>,
    pub f7: Option<PathBuf>,
}

pub struct AdminContext {
    pub token_digest: TokenDigest,
    pub database: PathBuf,
    pub policy_paths: AdminPolicyPaths,
    pub bridge: Option<Bridge>,
    pub live_sessions: Arc<LiveSessionRegistry>,
    pub(crate) lobby_chat: Arc<crate::ingame_tls::lobby_chat::Directory>,
    pub(crate) full_game_hub:
        Arc<Mutex<Option<Arc<crate::ingame_tls::live_fullgame::LiveFullGameHub>>>>,
    pub unlock_all_state: Arc<AtomicBool>,
    pub(crate) shop_ssi1_catalog: Option<Arc<crate::account_serving::LoadedShopSsi1Catalog>>,
    pub(crate) hub: Option<Arc<Hub>>,
    pub epoch: Option<i64>,
    pub instance: Option<String>,
}

impl AdminContext {
    pub fn is_unlock_all(&self) -> bool {
        self.unlock_all_state.load(Ordering::Relaxed)
    }

    pub fn set_unlock_all(&self, unlock_all: bool) {
        self.unlock_all_state.store(unlock_all, Ordering::SeqCst);
        if let Ok(guard) = self.full_game_hub.lock()
            && let Some(ref fg) = *guard
        {
            fg.set_unlock_all(unlock_all);
        }
    }

    fn current_full_game_hub(
        &self,
    ) -> Option<Arc<crate::ingame_tls::live_fullgame::LiveFullGameHub>> {
        self.full_game_hub
            .lock()
            .ok()
            .and_then(|guard| guard.clone())
    }
}

struct AdminError {
    status: Status,
    code: &'static str,
    message: String,
}

impl AdminError {
    fn bad_request(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: Status::BadRequest,
            code,
            message: message.into(),
        }
    }

    fn conflict(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: Status::Conflict,
            code,
            message: message.into(),
        }
    }

    fn unavailable(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: Status::Unavailable,
            code,
            message: message.into(),
        }
    }

    fn internal(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status: Status::Internal,
            code,
            message: message.into(),
        }
    }

    fn into_response(self) -> Response {
        Response::json_with_status(
            self.status,
            &json!({
                "ok": false,
                "error": self.code,
                "message": self.message,
            }),
        )
    }
}

impl From<Error> for AdminError {
    fn from(error: Error) -> Self {
        match error {
            Error::InvalidInput => Self::bad_request("invalid_input", error.to_string()),
            Error::InvalidCredentials | Error::InvalidSession => {
                Self::bad_request("invalid_principal", error.to_string())
            }
            Error::Conflict | Error::ActiveSession | Error::InstanceRequired => {
                Self::conflict("conflict", error.to_string())
            }
            Error::InsufficientFunds | Error::InsufficientQuantity | Error::Exhausted => {
                Self::conflict("insufficient_funds", error.to_string())
            }
            Error::Busy => Self::unavailable("database_busy", error.to_string()),
            Error::Storage | Error::Schema | Error::Entropy | Error::ClockRollback => {
                Self::internal("storage_error", error.to_string())
            }
        }
    }
}

type RouteResult = Result<Response, AdminError>;

fn now_unix_secs() -> Result<i64, AdminError> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| AdminError::internal("clock_error", "System clock before UNIX_EPOCH"))
        .and_then(|d| {
            i64::try_from(d.as_secs())
                .map_err(|_| AdminError::internal("clock_error", "System clock overflow"))
        })
}

fn next_op_seq() -> u64 {
    let seq = NEXT_ADMIN_OP_ID.fetch_add(1, Ordering::Relaxed);
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(1);
    ts.wrapping_mul(1000).wrapping_add(seq).max(1)
}

fn validate_write_audit<'a>(actor: &'a str, reason: &'a str) -> Result<Admin<'a>, AdminError> {
    let actor = actor.trim();
    let reason = reason.trim();
    if actor.is_empty() || reason.is_empty() {
        return Err(AdminError::bad_request(
            "missing_audit_fields",
            "Actor và Reason không được để trống.",
        ));
    }
    let admin = Admin { actor, reason };
    admin.validate().map_err(|_| {
        AdminError::bad_request(
            "invalid_audit_fields",
            "Actor (1..64 ký tự) hoặc Reason (1..256 ký tự) không hợp lệ.",
        )
    })?;
    Ok(admin)
}

fn read_actor_from_request(request: &Request) -> String {
    request
        .header("x-admin-actor")
        .map(str::trim)
        .filter(|actor| (1..=64).contains(&actor.len()) && !actor.chars().any(char::is_control))
        .unwrap_or("web-admin")
        .to_owned()
}

fn percent_decode(input: &str) -> Result<String, AdminError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut idx = 0;
    while idx < bytes.len() {
        match bytes[idx] {
            b'+' => {
                out.push(b' ');
                idx += 1;
            }
            b'%' => {
                if idx + 2 >= bytes.len() {
                    return Err(AdminError::bad_request(
                        "invalid_query",
                        "Invalid percent-encoding in query string",
                    ));
                }
                let hi = (bytes[idx + 1] as char)
                    .to_digit(16)
                    .ok_or_else(|| AdminError::bad_request("invalid_query", "Invalid hex"))?;
                let lo = (bytes[idx + 2] as char)
                    .to_digit(16)
                    .ok_or_else(|| AdminError::bad_request("invalid_query", "Invalid hex"))?;
                out.push(((hi << 4) | lo) as u8);
                idx += 3;
            }
            byte => {
                out.push(byte);
                idx += 1;
            }
        }
    }
    String::from_utf8(out)
        .map_err(|_| AdminError::bad_request("invalid_query", "Query is not valid UTF-8"))
}

fn parse_query(query: Option<&str>) -> Result<HashMap<String, String>, AdminError> {
    let mut map = HashMap::new();
    let Some(raw) = query else {
        return Ok(map);
    };
    if raw.is_empty() {
        return Ok(map);
    }
    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair
            .split_once('=')
            .ok_or_else(|| AdminError::bad_request("invalid_query", "Malformed query parameter"))?;
        let key = percent_decode(k)?;
        let val = percent_decode(v)?;
        if map.insert(key, val).is_some() {
            return Err(AdminError::bad_request(
                "invalid_query",
                "Duplicate query parameter",
            ));
        }
    }
    Ok(map)
}

fn query_i64(params: &HashMap<String, String>, key: &str) -> Result<Option<i64>, AdminError> {
    match params.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(raw) => raw
            .parse::<i64>()
            .map(Some)
            .map_err(|_| AdminError::bad_request("invalid_query", format!("Invalid {key}"))),
    }
}

fn query_u8(
    params: &HashMap<String, String>,
    key: &str,
    default: u8,
    max: u8,
) -> Result<u8, AdminError> {
    let val = match params.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => default,
        Some(raw) => raw
            .parse::<u8>()
            .map_err(|_| AdminError::bad_request("invalid_query", format!("Invalid {key}")))?,
    };
    if !(1..=max).contains(&val) {
        return Err(AdminError::bad_request(
            "invalid_query",
            format!("{key} must be 1..={max}"),
        ));
    }
    Ok(val)
}

async fn run_db<T, F>(ctx: &AdminContext, op: F) -> Result<T, AdminError>
where
    T: Send + 'static,
    F: FnOnce(&mut Store) -> Result<T, Error> + Send + 'static,
{
    let db = ctx.database.clone();
    spawn_blocking(move || {
        let mut op = Some(op);
        for attempt in 0..15 {
            match Store::open_existing(&db) {
                Ok(mut store) => {
                    let f = op.take().expect("single execution");
                    return f(&mut store).map_err(AdminError::from);
                }
                Err(Error::Busy) if attempt < 14 => {
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
                Err(err) => return Err(AdminError::from(err)),
            }
        }
        Err(AdminError::from(Error::Busy))
    })
    .await
    .map_err(|_| AdminError::internal("task_panicked", "Database task failed"))?
}

#[derive(Serialize)]
struct UserRowResponse {
    #[serde(flatten)]
    summary: AccountSummary,
    live_online: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AccountActionInput {
    actor: String,
    reason: String,
    account_id: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetGmInput {
    actor: String,
    reason: String,
    account_id: i64,
    is_gm: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateUserInput {
    actor: String,
    reason: String,
    login: String,
    display_name: String,
    password: Zeroizing<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RenameUserInput {
    actor: String,
    reason: String,
    account_id: i64,
    display_name: String,
    expected_version: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PasswordResetInput {
    actor: String,
    reason: String,
    account_id: i64,
    password: Zeroizing<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrantItemInput {
    actor: String,
    reason: String,
    player_id: i64,
    sku_id: String,
    quantity: u32,
    grant: ItemGrant,
    #[serde(default)]
    idempotency_key: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrantLucciInput {
    actor: String,
    reason: String,
    player_id: i64,
    lucci_delta: i64,
    #[serde(default)]
    idempotency_key: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GrantCashInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    player_id: i64,
    cash_delta: i64,
    #[serde(default)]
    idempotency_key: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServerUnlockAllInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    unlock_all: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VoucherItemSpecInput {
    sku_id: String,
    #[serde(default = "default_voucher_item_qty")]
    quantity: u32,
}

fn default_voucher_item_qty() -> u32 {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VoucherCreateInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    coupon_code: String,
    #[serde(default)]
    lucci_reward: u64,
    #[serde(default)]
    cash_reward: u64,
    #[serde(default)]
    items: Vec<VoucherItemSpecInput>,
    #[serde(default)]
    max_uses: u64,
    #[serde(default = "default_true_flag")]
    enabled: bool,
    #[serde(default)]
    note: String,
}

fn default_true_flag() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VoucherToggleInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    coupon_code: String,
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct VoucherDeleteInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    coupon_code: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShopOverrideInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    item_key: u32,
    price: u32,
    #[serde(default)]
    ref_price: u32,
    currency: u8,
    #[serde(default = "default_true_flag")]
    enabled: bool,
    #[serde(default)]
    note: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShopOverrideDeleteInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    item_key: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShopCampaignCreateInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    name: String,
    discount_percent: u8,
    target_scope: String,
    #[serde(default)]
    item_keys: Vec<u32>,
    start_utc: i64,
    end_utc: i64,
    #[serde(default = "default_true_flag")]
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShopCampaignToggleInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    id: i64,
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShopCampaignDeleteInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    id: i64,
}

fn default_tl_duration() -> u32 {
    30
}

fn default_tl_grade() -> u8 {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TlShopUpsertInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    #[serde(default)]
    tl_item_key: Option<u32>,
    sys_item_id: u32,
    title: String,
    #[serde(default)]
    desc_text: String,
    #[serde(default = "default_voucher_item_qty")]
    qty: u32,
    #[serde(default = "default_tl_duration")]
    duration_days: u32,
    #[serde(default = "default_tl_grade")]
    grade: u8,
    #[serde(default)]
    currency: u8,
    #[serde(default)]
    orig_price: u32,
    #[serde(default)]
    sale_price: u32,
    #[serde(default)]
    badge_text: String,
    #[serde(default = "default_true_flag")]
    is_hot: bool,
    #[serde(default)]
    start_utc: i64,
    #[serde(default)]
    end_utc: i64,
    #[serde(default = "default_true_flag")]
    enabled: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TlShopDeleteInput {
    #[serde(default)]
    actor: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    tl_item_key: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct F6ClaimRewardInput {
    #[serde(default)]
    lucci: Option<i64>,
    #[serde(default)]
    sku_id: Option<String>,
    #[serde(default)]
    quantity: Option<u32>,
    #[serde(default)]
    grant: Option<ItemGrant>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct F6ClaimInput {
    actor: String,
    reason: String,
    #[serde(default)]
    account: Option<String>,
    #[serde(default)]
    player_id: Option<i64>,
    event_id: String,
    #[serde(default)]
    claim_id: Option<String>,
    reward: F6ClaimRewardInput,
    #[serde(default)]
    now_unix: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct F4CouponInput {
    actor: String,
    reason: String,
    #[serde(default)]
    account: Option<String>,
    #[serde(default)]
    player_id: Option<i64>,
    coupon_id: u64,
    #[serde(default)]
    request_id: Option<u64>,
    offer: String,
    #[serde(default)]
    issued_to: Option<u64>,
    #[serde(default)]
    issued_at_unix: Option<u64>,
    #[serde(default)]
    now_unix: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct F4EraseInput {
    actor: String,
    reason: String,
    #[serde(default)]
    account: Option<String>,
    #[serde(default)]
    player_id: Option<i64>,
    #[serde(default)]
    request_id: Option<u64>,
    sku: String,
    scope: String,
    #[serde(default)]
    now_unix: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct F4UpgradeInput {
    actor: String,
    reason: String,
    #[serde(default)]
    account: Option<String>,
    #[serde(default)]
    player_id: Option<i64>,
    #[serde(default)]
    request_id: Option<u64>,
    sku: String,
    family: String,
    level: u16,
    roll_bps: u16,
    #[serde(default)]
    now_unix: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct F4TitleInput {
    actor: String,
    reason: String,
    #[serde(default)]
    account: Option<String>,
    #[serde(default)]
    player_id: Option<i64>,
    title: String,
    #[serde(default)]
    now_unix: Option<i64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MuteSetInput {
    actor: String,
    reason: String,
    player_id: i64,
    #[serde(default)]
    duration_seconds: Option<u32>,
    #[serde(default)]
    mute_reason: Option<ChatMuteReason>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MuteClearInput {
    actor: String,
    reason: String,
    player_id: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuildCreateAdminInput {
    actor: String,
    reason: String,
    leader_player_id: i64,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuildMemberAdminInput {
    actor: String,
    reason: String,
    guild_id: i64,
    player_id: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GuildDisbandAdminInput {
    actor: String,
    reason: String,
    guild_id: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CloseRoomInput {
    actor: String,
    reason: String,
    room_id: u32,
    session: u16,
    generation: u64,
    instance: String,
    epoch: i64,
}

fn require_method(request: &Request, expected: &str) -> Result<(), Status> {
    request.require_method(expected)
}

fn parse_json<T: serde::de::DeserializeOwned>(request: &Request) -> Result<T, AdminError> {
    request.json_object().map_err(|_| {
        AdminError::bad_request(
            "invalid_json",
            "Body JSON không hợp lệ hoặc thiếu trường bắt buộc.",
        )
    })
}

pub(super) async fn route(
    ctx: &AdminContext,
    service: &AccountService,
    web_shop_auth: &WebShopAuth,
    request: &Request,
) -> Result<Response, Status> {
    let digest = request.digest().ok_or(Status::Unauthorized)?;
    if !digest_eq(&digest, &ctx.token_digest) {
        return Err(Status::Unauthorized);
    }
    match dispatch_authed(ctx, service, web_shop_auth, request).await {
        Ok(Ok(response)) => Ok(response),
        Ok(Err(admin_err)) => Ok(admin_err.into_response()),
        Err(status) => Err(status),
    }
}

async fn dispatch_authed(
    ctx: &AdminContext,
    service: &AccountService,
    web_shop_auth: &WebShopAuth,
    request: &Request,
) -> Result<RouteResult, Status> {
    let path = request.path();
    match path {
        "/api/admin/overview" => {
            require_method(request, "GET")?;
            if request.query().is_some() {
                return Ok(Err(AdminError::bad_request(
                    "unexpected_query",
                    "Unexpected query string",
                )));
            }
            Ok(overview(ctx, service).await)
        }
        "/api/admin/server/unlock-all" => {
            require_method(request, "POST")?;
            Ok(server_set_unlock_all(ctx, request).await)
        }
        "/api/admin/users" => {
            require_method(request, "GET")?;
            Ok(users_list(ctx, request).await)
        }
        "/api/admin/users/detail" => {
            require_method(request, "GET")?;
            Ok(user_detail(ctx, service, request).await)
        }
        "/api/admin/users/create" => {
            require_method(request, "POST")?;
            Ok(user_create(ctx, request).await)
        }
        "/api/admin/users/enable" => {
            require_method(request, "POST")?;
            Ok(user_set_disabled(ctx, web_shop_auth, request, false).await)
        }
        "/api/admin/users/disable" => {
            require_method(request, "POST")?;
            Ok(user_set_disabled(ctx, web_shop_auth, request, true).await)
        }
        "/api/admin/users/set-gm" => {
            require_method(request, "POST")?;
            Ok(user_set_gm(ctx, request).await)
        }
        "/api/admin/users/kick" => {
            require_method(request, "POST")?;
            Ok(user_kick(ctx, web_shop_auth, request).await)
        }
        "/api/admin/users/rename" => {
            require_method(request, "POST")?;
            Ok(user_rename(ctx, request).await)
        }
        "/api/admin/users/password-reset" => {
            require_method(request, "POST")?;
            Ok(user_password_reset(ctx, web_shop_auth, request).await)
        }
        "/api/admin/users/match-history" => {
            require_method(request, "GET")?;
            Ok(user_match_history(ctx, request).await)
        }
        "/api/admin/economy/state" => {
            require_method(request, "GET")?;
            Ok(economy_state(ctx, service, request).await)
        }
        "/api/admin/economy/grant-item" => {
            require_method(request, "POST")?;
            Ok(economy_grant_item(ctx, request).await)
        }
        "/api/admin/economy/grant-lucci" => {
            require_method(request, "POST")?;
            Ok(economy_grant_lucci(ctx, request).await)
        }
        "/api/admin/economy/grant-cash" => {
            require_method(request, "POST")?;
            Ok(economy_grant_cash(ctx, request).await)
        }
        "/api/admin/vouchers" => {
            require_method(request, "GET")?;
            Ok(vouchers_list(ctx, service, request).await)
        }
        "/api/admin/vouchers/create" => {
            require_method(request, "POST")?;
            Ok(vouchers_create(ctx, service, request).await)
        }
        "/api/admin/vouchers/toggle" => {
            require_method(request, "POST")?;
            Ok(vouchers_toggle(ctx, request).await)
        }
        "/api/admin/vouchers/delete" => {
            require_method(request, "POST")?;
            Ok(vouchers_delete(ctx, request).await)
        }
        "/api/admin/shop/items" => {
            require_method(request, "GET")?;
            Ok(shop_items_list(ctx, request).await)
        }
        "/api/admin/shop/override" => {
            require_method(request, "POST")?;
            Ok(shop_override_upsert(ctx, request).await)
        }
        "/api/admin/shop/override-delete" => {
            require_method(request, "POST")?;
            Ok(shop_override_delete(ctx, request).await)
        }
        "/api/admin/shop/campaigns" => {
            require_method(request, "GET")?;
            Ok(shop_campaigns_list(ctx, request).await)
        }
        "/api/admin/shop/campaigns/create" => {
            require_method(request, "POST")?;
            Ok(shop_campaigns_create(ctx, request).await)
        }
        "/api/admin/shop/campaigns/toggle" => {
            require_method(request, "POST")?;
            Ok(shop_campaigns_toggle(ctx, request).await)
        }
        "/api/admin/shop/campaigns/delete" => {
            require_method(request, "POST")?;
            Ok(shop_campaigns_delete(ctx, request).await)
        }
        "/api/admin/shop/tlshop" => {
            require_method(request, "GET")?;
            Ok(shop_tlshop_list(ctx, request).await)
        }
        "/api/admin/shop/tlshop/upsert" => {
            require_method(request, "POST")?;
            Ok(shop_tlshop_upsert(ctx, request).await)
        }
        "/api/admin/shop/tlshop/delete" => {
            require_method(request, "POST")?;
            Ok(shop_tlshop_delete(ctx, request).await)
        }
        "/api/admin/liveops/policy-audit" => {
            require_method(request, "GET")?;
            Ok(liveops_policy_audit(ctx, request).await)
        }
        "/api/admin/liveops/f6-claim-event" => {
            require_method(request, "POST")?;
            Ok(liveops_f6_claim(ctx, request).await)
        }
        "/api/admin/liveops/f4-redeem-coupon" => {
            require_method(request, "POST")?;
            Ok(liveops_f4_coupon(ctx, service, request).await)
        }
        "/api/admin/liveops/f4-erase-record" => {
            require_method(request, "POST")?;
            Ok(liveops_f4_erase(ctx, request).await)
        }
        "/api/admin/liveops/f4-upgrade-item" => {
            require_method(request, "POST")?;
            Ok(liveops_f4_upgrade(ctx, request).await)
        }
        "/api/admin/liveops/f4-evaluate-title" => {
            require_method(request, "POST")?;
            Ok(liveops_f4_title(ctx, request).await)
        }
        "/api/admin/moderation/mute-set" => {
            require_method(request, "POST")?;
            Ok(moderation_mute_set(ctx, request).await)
        }
        "/api/admin/moderation/mute-clear" => {
            require_method(request, "POST")?;
            Ok(moderation_mute_clear(ctx, request).await)
        }
        "/api/admin/moderation/abuse-list" => {
            require_method(request, "GET")?;
            Ok(moderation_abuse_list(ctx, request).await)
        }
        "/api/admin/moderation/guild" => {
            require_method(request, "GET")?;
            Ok(moderation_guild_get(ctx, request).await)
        }
        "/api/admin/moderation/guild-create" => {
            require_method(request, "POST")?;
            Ok(moderation_guild_create(ctx, request).await)
        }
        "/api/admin/moderation/guild-member-add" => {
            require_method(request, "POST")?;
            Ok(moderation_guild_member(ctx, request, true).await)
        }
        "/api/admin/moderation/guild-member-remove" => {
            require_method(request, "POST")?;
            Ok(moderation_guild_member(ctx, request, false).await)
        }
        "/api/admin/moderation/guild-disband" => {
            require_method(request, "POST")?;
            Ok(moderation_guild_disband(ctx, request).await)
        }
        "/api/admin/rooms" => {
            require_method(request, "GET")?;
            Ok(rooms_list(ctx, request).await)
        }
        "/api/admin/rooms/close" => {
            require_method(request, "POST")?;
            Ok(rooms_close(ctx, request).await)
        }
        "/api/admin/audit" => {
            require_method(request, "GET")?;
            Ok(audit_list(ctx, request).await)
        }
        _ => Err(Status::NotFound),
    }
}

async fn overview(ctx: &AdminContext, service: &AccountService) -> RouteResult {
    let online_count = ctx.live_sessions.online_account_ids().len();
    let room_count = match (&ctx.hub, ctx.epoch, &ctx.instance) {
        (Some(hub), Some(epoch), Some(instance)) => hub
            .admin_room_details(instance, epoch)
            .map(|rooms| rooms.len())
            .unwrap_or(0),
        _ => 0,
    };
    let catalog_items = service.settings().catalog().items.len()
        + ctx
            .shop_ssi1_catalog
            .as_ref()
            .map_or(0, |c| c.meta_by_key.len());
    Ok(Response::json(&json!({
        "ok": true,
        "schema_version": SCHEMA_VERSION,
        "online_accounts": online_count,
        "active_rooms": room_count,
        "catalog_items": catalog_items,
        "unlock_all": ctx.is_unlock_all(),
        "live_rooms_wired": ctx.hub.is_some() && ctx.epoch.is_some() && ctx.instance.is_some(),
    })))
}

fn resolve_optional_audit(
    request: &Request,
    actor: Option<&str>,
    reason: Option<&str>,
    default_reason: &'static str,
) -> Result<(String, String), AdminError> {
    let resolved_actor = match actor {
        Some(explicit) => explicit.trim().to_owned(),
        None => read_actor_from_request(request),
    };
    let resolved_reason = match reason {
        Some(explicit) => explicit.trim().to_owned(),
        None => default_reason.to_owned(),
    };
    validate_write_audit(&resolved_actor, &resolved_reason)?;
    Ok((resolved_actor, resolved_reason))
}

fn build_combined_catalog_items(ctx: &AdminContext, service: &AccountService) -> Vec<Value> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Some(ssi1) = ctx.shop_ssi1_catalog.as_deref() {
        for item in ssi1.admin_preview_items() {
            if seen.insert(item.sku_id.clone()) {
                let currency_label = if item.currency == 0 { "XU" } else { "Lucci" };
                out.push(json!({
                    "sku_id": item.sku_id,
                    "item_key": item.item_key,
                    "sys_item_id": item.sys_item_id,
                    "category": if item.currency == 0 { "shop_cash" } else { "shop_lucci" },
                    "price_lucci": if item.currency == 1 { u64::from(item.price) } else { 0 },
                    "price_cash": if item.currency == 0 { u64::from(item.price) } else { 0 },
                    "currency": currency_label,
                    "bundle_count": item.bundle_count,
                    "name": item.name,
                }));
            }
        }
    }
    for item in service.settings().catalog().items.iter().take(200) {
        if seen.insert(item.sku_id.clone()) {
            out.push(json!({
                "sku_id": item.sku_id,
                "category": item.category,
                "price_lucci": item.price_lucci,
                "price_cash": 0,
                "currency": "Lucci",
                "grant": item.grant,
            }));
        }
    }
    out
}

async fn server_set_unlock_all(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: ServerUnlockAllInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:server-unlock-all",
    )?;
    let unlock_all = input.unlock_all;
    run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        execute_with_audit(
            store,
            &admin,
            Command::ServerSetUnlockAll { unlock_all },
            None,
        )
    })
    .await?;
    ctx.set_unlock_all(unlock_all);
    Ok(Response::json(&json!({
        "ok": true,
        "unlock_all": ctx.is_unlock_all(),
    })))
}

async fn users_list(ctx: &AdminContext, request: &Request) -> RouteResult {
    let params = parse_query(request.query())?;
    let query = params.get("q").cloned();
    let limit = query_u8(&params, "limit", 30, 50)?;
    let online_set = ctx.live_sessions.online_account_ids();
    let rows = run_db(ctx, move |store| {
        let summaries = store.search_accounts(query.as_deref(), limit)?;
        Ok(summaries
            .into_iter()
            .map(|summary| {
                let live_online = online_set.contains(&summary.account_id);
                UserRowResponse {
                    summary,
                    live_online,
                }
            })
            .collect::<Vec<_>>())
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "users": rows,
    })))
}

async fn user_detail(
    ctx: &AdminContext,
    service: &AccountService,
    request: &Request,
) -> RouteResult {
    let params = parse_query(request.query())?;
    let account_id = query_i64(&params, "account_id")?;
    let player_id = query_i64(&params, "player_id")?;
    let login = params
        .get("login")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if account_id.is_none() && player_id.is_none() && login.is_none() {
        return Err(AdminError::bad_request(
            "missing_target",
            "Provide account_id, player_id, or login",
        ));
    }
    let now = now_unix_secs()?;
    let online_set = ctx.live_sessions.online_account_ids();
    let catalog_skus = build_combined_catalog_items(ctx, service);
    let detail = run_db(ctx, move |store| {
        let resolved_account = if let Some(aid) = account_id {
            aid
        } else if let Some(ref l) = login {
            store.lookup(l)?.account_id
        } else if let Some(pid) = player_id {
            let pid_text = pid.to_string();
            let matches = store.search_accounts(Some(&pid_text), 10)?;
            matches
                .into_iter()
                .find(|row| row.player_id == pid)
                .map(|row| row.account_id)
                .ok_or(Error::InvalidInput)?
        } else {
            return Err(Error::InvalidInput);
        };
        let player = store.player_for_account(resolved_account)?;
        let aid_text = resolved_account.to_string();
        let summaries = store.search_accounts(Some(&aid_text), 50)?;
        let summary = summaries
            .into_iter()
            .find(|s| s.account_id == resolved_account)
            .ok_or(Error::InvalidInput)?;
        let profile = store.get_profile(player.player_id)?;
        let cash = store.get_cash(player.player_id)?;
        let mute = store.social_mute_status(player.player_id, now)?;
        let guild_view = store.social_guild_view(player.player_id, None, now)?;
        let equipped = store.list_equipped(player.player_id)?;
        Ok(json!({
            "ok": true,
            "user": UserRowResponse {
                live_online: online_set.contains(&summary.account_id),
                summary,
            },
            "profile": profile,
            "cash": cash,
            "mute": mute.map(|m| json!({"muted_until": m.mute_until, "reason": m.reason.as_str()})),
            "guild": guild_view.map(|gv| json!({"guild": gv.guild, "members": gv.members})),
            "equipped": equipped,
            "catalog_skus": catalog_skus,
        }))
    })
    .await?;
    Ok(Response::json(&detail))
}

async fn user_create(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: CreateUserInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        execute_with_audit(
            store,
            &admin,
            Command::Create {
                login: input.login.trim().to_owned(),
                name: input.display_name.trim().to_owned(),
                password: Secret::new((*input.password).clone()),
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "player": out["player"],
    })))
}

async fn user_set_disabled(
    ctx: &AdminContext,
    web_shop_auth: &WebShopAuth,
    request: &Request,
    disabled: bool,
) -> RouteResult {
    let input: AccountActionInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let auth = web_shop_auth.clone();
    let bridge = ctx.bridge.clone();
    let live = ctx.live_sessions.clone();
    let account_id = input.account_id;
    let disconnected = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        let player = store.player_for_account(account_id)?;
        let cmd = if disabled {
            Command::Disable { account_id }
        } else {
            Command::Enable { account_id }
        };
        execute_with_audit(store, &admin, cmd, None)?;
        let kicked = if disabled {
            evict_runtime_account(
                account_id,
                player.player_id,
                Some(&auth),
                bridge.as_ref(),
                Some(&live),
            )?
        } else {
            0
        };
        Ok(kicked)
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "account_id": account_id,
        "disabled": disabled,
        "disconnected_connections": disconnected,
    })))
}

async fn user_set_gm(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: SetGmInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let account_id = input.account_id;
    let is_gm = input.is_gm;
    run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        execute_with_audit(store, &admin, Command::SetGm { account_id, is_gm }, None)
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "account_id": account_id,
        "is_gm": is_gm,
    })))
}

async fn user_kick(
    ctx: &AdminContext,
    web_shop_auth: &WebShopAuth,
    request: &Request,
) -> RouteResult {
    let input: AccountActionInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let auth = web_shop_auth.clone();
    let bridge = ctx.bridge.clone();
    let live = ctx.live_sessions.clone();
    let (player, disconnected) = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        kick_account_everywhere(
            store,
            &admin,
            input.account_id,
            Some(&auth),
            bridge.as_ref(),
            Some(&live),
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "account_id": player.account_id,
        "player_id": player.player_id,
        "display_name": player.display_name,
        "disconnected_connections": disconnected,
    })))
}

async fn user_rename(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: RenameUserInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        execute_with_audit(
            store,
            &admin,
            Command::Rename {
                account_id: input.account_id,
                name: input.display_name.trim().to_owned(),
                expected_version: input.expected_version,
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "player": out["player"],
    })))
}

async fn user_password_reset(
    ctx: &AdminContext,
    web_shop_auth: &WebShopAuth,
    request: &Request,
) -> RouteResult {
    let input: PasswordResetInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let auth = web_shop_auth.clone();
    let bridge = ctx.bridge.clone();
    let live = ctx.live_sessions.clone();
    let account_id = input.account_id;
    let disconnected = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        let player = store.player_for_account(account_id)?;
        execute_with_audit(
            store,
            &admin,
            Command::Reset {
                account_id,
                password: Secret::new((*input.password).clone()),
            },
            None,
        )?;
        evict_runtime_account(
            account_id,
            player.player_id,
            Some(&auth),
            bridge.as_ref(),
            Some(&live),
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "account_id": account_id,
        "disconnected_connections": disconnected,
    })))
}

async fn user_match_history(ctx: &AdminContext, request: &Request) -> RouteResult {
    let params = parse_query(request.query())?;
    let account_id = query_i64(&params, "account_id")?
        .ok_or_else(|| AdminError::bad_request("missing_account_id", "Missing account_id"))?;
    let limit = query_u8(&params, "limit", 25, 100)?;
    let actor = read_actor_from_request(request);
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: "web-admin:match-history",
        };
        execute_with_audit(
            store,
            &admin,
            Command::MatchHistoryAccount { account_id, limit },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "matches": out["matches"],
    })))
}

async fn economy_state(
    ctx: &AdminContext,
    service: &AccountService,
    request: &Request,
) -> RouteResult {
    let params = parse_query(request.query())?;
    let player_id = query_i64(&params, "player_id")?
        .ok_or_else(|| AdminError::bad_request("missing_player_id", "Missing player_id"))?;
    let ledger_limit = query_u8(&params, "ledger_limit", 30, 100)?;
    let actor = read_actor_from_request(request);
    let catalog = build_combined_catalog_items(ctx, service);
    let payload = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: "web-admin:economy-state",
        };
        let profile_out =
            execute_with_audit(store, &admin, Command::ProfileGet { player_id }, None)?;
        let inv_out =
            execute_with_audit(store, &admin, Command::InventoryList { player_id }, None)?;
        let led_out = execute_with_audit(
            store,
            &admin,
            Command::LedgerList {
                player_id,
                limit: ledger_limit,
            },
            None,
        )?;
        let cash_led_out = execute_with_audit(
            store,
            &admin,
            Command::CashLedgerList {
                player_id,
                limit: ledger_limit,
            },
            None,
        )?;
        Ok(json!({
            "ok": true,
            "profile": profile_out["profile"],
            "cash": profile_out["cash"],
            "equipped": profile_out["equipped"],
            "inventory": inv_out["inventory"],
            "ledger": led_out["ledger"],
            "cash_ledger": cash_led_out["cash_ledger"],
            "catalog_items": catalog,
        }))
    })
    .await?;
    Ok(Response::json(&payload))
}

async fn economy_grant_item(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: GrantItemInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    input.grant.validate()?;
    let key = match input
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(explicit) => explicit.to_owned(),
        None => random_idempotency_key("web-admin-item")
            .map_err(|e| AdminError::internal("entropy_error", e.to_string()))?,
    };
    let item = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        execute_with_audit(
            store,
            &admin,
            Command::AdminGrantItem {
                player_id: input.player_id,
                sku_id: input.sku_id.trim().to_owned(),
                quantity: input.quantity,
                grant: input.grant,
                idempotency_key: key,
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "item": item,
    })))
}

async fn economy_grant_lucci(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: GrantLucciInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let key = match input
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(explicit) => explicit.to_owned(),
        None => random_idempotency_key("web-admin-lucci")
            .map_err(|e| AdminError::internal("entropy_error", e.to_string()))?,
    };
    let player_id = input.player_id;
    let (entry, display_name) = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        let entry = execute_with_audit(
            store,
            &admin,
            Command::AdminGrantLucci {
                player_id,
                lucci_delta: input.lucci_delta,
                idempotency_key: key,
            },
            None,
        )?;
        let name = store
            .search_accounts(Some(&player_id.to_string()), 10)
            .ok()
            .and_then(|rows| {
                rows.into_iter()
                    .find(|r| r.player_id == player_id)
                    .map(|r| r.display_name)
            })
            .unwrap_or_default();
        Ok((entry, name))
    })
    .await?;
    let new_lucci = entry["profile"]["lucci"].as_i64().unwrap_or(0);
    let fg = ctx.current_full_game_hub();
    let pushed_live = if !display_name.is_empty() {
        push_live_lucci135(
            player_id,
            &display_name,
            new_lucci,
            &ctx.lobby_chat,
            fg.as_ref(),
        )
    } else {
        false
    };
    Ok(Response::json(&json!({
        "ok": true,
        "balance_after": entry["profile"]["lucci"],
        "pushed_live": pushed_live,
        "ledger": entry,
    })))
}

async fn economy_grant_cash(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: GrantCashInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:grant-cash",
    )?;
    let key = match input
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(explicit) => explicit.to_owned(),
        None => random_idempotency_key("web-admin-cash")
            .map_err(|e| AdminError::internal("entropy_error", e.to_string()))?,
    };
    let player_id = input.player_id;
    let (entry, display_name) = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        let entry = execute_with_audit(
            store,
            &admin,
            Command::AdminGrantCash {
                player_id,
                cash_delta: input.cash_delta,
                idempotency_key: key,
            },
            None,
        )?;
        let name = store
            .search_accounts(Some(&player_id.to_string()), 10)
            .ok()
            .and_then(|rows| {
                rows.into_iter()
                    .find(|r| r.player_id == player_id)
                    .map(|r| r.display_name)
            })
            .unwrap_or_default();
        Ok((entry, name))
    })
    .await?;
    let new_cash = entry["cash"].as_u64().unwrap_or(0);
    let fg = ctx.current_full_game_hub();
    let pushed_live = if !display_name.is_empty() {
        push_live_cash18(
            player_id,
            &display_name,
            new_cash,
            &ctx.lobby_chat,
            fg.as_ref(),
        )
    } else {
        false
    };
    Ok(Response::json(&json!({
        "ok": true,
        "cash": new_cash,
        "balance_after": new_cash,
        "pushed_live": pushed_live,
        "ledger": entry,
    })))
}

async fn vouchers_list(
    ctx: &AdminContext,
    service: &AccountService,
    request: &Request,
) -> RouteResult {
    if request.query().is_some() {
        return Err(AdminError::bad_request(
            "unexpected_query",
            "Unexpected query string",
        ));
    }
    let actor = read_actor_from_request(request);
    let catalog_items = build_combined_catalog_items(ctx, service);
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: "web-admin:voucher-list",
        };
        execute_with_audit(store, &admin, Command::VoucherList {}, None)
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "vouchers": out["vouchers"],
        "catalog_items": catalog_items,
    })))
}

async fn vouchers_create(
    ctx: &AdminContext,
    service: &AccountService,
    request: &Request,
) -> RouteResult {
    let input: VoucherCreateInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:voucher-create",
    )?;
    if input.items.len() > 32 {
        return Err(AdminError::bad_request(
            "too_many_items",
            "Tối đa 32 vật phẩm thưởng cho mỗi Voucher.",
        ));
    }
    let shop_ssi1 = ctx.shop_ssi1_catalog.as_deref();
    let catalog = service.settings().catalog();
    let mut resolved_items = Vec::with_capacity(input.items.len());
    for spec in &input.items {
        let resolved =
            resolve_voucher_item_spec(&spec.sku_id, spec.quantity, shop_ssi1, Some(catalog))?;
        resolved_items.push(resolved);
    }
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        execute_with_audit(
            store,
            &admin,
            Command::VoucherCreate {
                coupon_code: input.coupon_code,
                lucci_reward: input.lucci_reward,
                cash_reward: input.cash_reward,
                items: resolved_items,
                max_uses: input.max_uses,
                enabled: input.enabled,
                note: input.note,
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "voucher": out["voucher"],
    })))
}

async fn vouchers_toggle(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: VoucherToggleInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:voucher-toggle",
    )?;
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        execute_with_audit(
            store,
            &admin,
            Command::VoucherToggle {
                coupon_code: input.coupon_code,
                enabled: input.enabled,
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "voucher": out["voucher"],
    })))
}

async fn vouchers_delete(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: VoucherDeleteInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:voucher-delete",
    )?;
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        execute_with_audit(
            store,
            &admin,
            Command::VoucherDelete {
                coupon_code: input.coupon_code,
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "deleted": out["deleted"],
    })))
}

async fn shop_items_list(ctx: &AdminContext, request: &Request) -> RouteResult {
    let params = parse_query(request.query())?;
    for key in params.keys() {
        if !matches!(key.as_str(), "q" | "currency" | "overridden_only" | "limit") {
            return Err(AdminError::bad_request(
                "unexpected_query",
                "Unexpected query parameter",
            ));
        }
    }
    let q = params.get("q").cloned().unwrap_or_default();
    let currency_filter = match params.get("currency").map(|s| s.trim()) {
        None | Some("") | Some("all") => None,
        Some("0") | Some("cash") | Some("xu") => Some(0u8),
        Some("1") | Some("lucci") | Some("vang") => Some(1u8),
        Some(_) => {
            return Err(AdminError::bad_request(
                "invalid_currency",
                "currency phải là all, 0 (Xu) hoặc 1 (Vàng).",
            ));
        }
    };
    let overridden_only = matches!(
        params.get("overridden_only").map(|s| s.trim()),
        Some("1" | "true" | "yes")
    );
    let limit = match params.get("limit") {
        Some(raw) => raw
            .parse::<usize>()
            .map_err(|_| AdminError::bad_request("invalid_limit", "limit không hợp lệ"))?
            .clamp(1, 500),
        None => 80,
    };
    let now = now_unix_secs()?;
    let actor = read_actor_from_request(request);
    let cat_opt = ctx.shop_ssi1_catalog.clone();

    let (overrides, campaigns) = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: "web-admin:shop-items-list",
        };
        store.operator_event(&admin, "shop-items-list", ("service", "shop_items"), "ok")?;
        if let Some(cat) = &cat_opt {
            cat.sync_from_store(store, now);
        }
        Ok((
            store.list_shop_item_overrides()?,
            store.list_shop_sale_campaigns()?,
        ))
    })
    .await?;

    if let Some(cat) = &ctx.shop_ssi1_catalog {
        let (total_catalog, total_matching, items) =
            cat.search_admin_items(&q, currency_filter, overridden_only, limit, now);
        return Ok(Response::json(&json!({
            "ok": true,
            "now_utc": now,
            "total_catalog_items": total_catalog,
            "total_matching": total_matching,
            "overrides_count": overrides.len(),
            "fxstock_checksums": cat.fxstock_checksums(),
            "items": items,
        })));
    }

    // Lightweight fallback when `shop_ssi1_catalog` is absent (e.g. unit test without fxstock files).
    let q_low = q.trim().to_lowercase();
    let active_camps: Vec<_> = campaigns
        .iter()
        .filter(|c| c.enabled && now >= c.start_utc && now < c.end_utc)
        .collect();
    let mut fallback_items = Vec::new();
    for ov in &overrides {
        if let Some(cf) = currency_filter
            && ov.currency != cf
        {
            continue;
        }
        if !q_low.is_empty()
            && !ov.item_key.to_string().contains(&q_low)
            && !ov.note.to_lowercase().contains(&q_low)
        {
            continue;
        }
        let mut max_disc = 0u8;
        if ov.enabled {
            for c in &active_camps {
                let m = match c.target_scope.as_str() {
                    "all" => true,
                    "lucci" => ov.currency == 1,
                    "cash" => ov.currency == 0,
                    "items" => c.item_keys.contains(&ov.item_key),
                    _ => false,
                };
                if m && c.discount_percent > max_disc {
                    max_disc = c.discount_percent;
                }
            }
        }
        let eff_price = if max_disc > 0 && ov.price > 0 {
            u32::try_from((u64::from(ov.price) * u64::from(100 - max_disc)) / 100)
                .unwrap_or(ov.price)
        } else {
            ov.price
        };
        let eff_ref = if max_disc > 0 && ov.price > 0 {
            ov.ref_price.max(ov.price)
        } else {
            ov.ref_price
        };
        fallback_items.push(json!({
            "sku_id": format!("kr-item-{}", ov.item_key),
            "item_key": ov.item_key,
            "sys_item_id": 0,
            "item_type": 0,
            "bundle_count": 1,
            "name": format!("Item #{}", ov.item_key),
            "base_price": ov.price,
            "base_ref_price": ov.ref_price,
            "base_currency": ov.currency,
            "effective_price": eff_price,
            "effective_ref_price": eff_ref,
            "effective_currency": ov.currency,
            "enabled": ov.enabled,
            "has_override": true,
            "override_note": ov.note,
            "active_discount_percent": max_disc,
        }));
    }
    let total_matching = fallback_items.len();
    fallback_items.truncate(limit);
    Ok(Response::json(&json!({
        "ok": true,
        "now_utc": now,
        "total_catalog_items": overrides.len(),
        "total_matching": total_matching,
        "overrides_count": overrides.len(),
        "fxstock_checksums": [],
        "items": fallback_items,
    })))
}

async fn shop_override_upsert(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: ShopOverrideInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:shop-override",
    )?;
    if input.currency > 1 {
        return Err(AdminError::bad_request(
            "invalid_currency",
            "Loại tiền tệ phải là 0 (Xu/Cash) hoặc 1 (Vàng/Lucci).",
        ));
    }
    let now = now_unix_secs()?;
    let cat_opt = ctx.shop_ssi1_catalog.clone();
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        let res = execute_with_audit(
            store,
            &admin,
            Command::ShopOverrideUpsert {
                item_key: input.item_key,
                price: input.price,
                ref_price: input.ref_price,
                currency: input.currency,
                enabled: input.enabled,
                note: input.note,
            },
            None,
        )?;
        if let Some(cat) = &cat_opt {
            cat.sync_from_store(store, now);
        }
        Ok(res)
    })
    .await?;
    let checksums = ctx
        .shop_ssi1_catalog
        .as_ref()
        .map(|c| c.fxstock_checksums())
        .unwrap_or_default();
    Ok(Response::json(&json!({
        "ok": true,
        "override": out["override"],
        "fxstock_checksums": checksums,
    })))
}

async fn shop_override_delete(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: ShopOverrideDeleteInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:shop-override-delete",
    )?;
    let now = now_unix_secs()?;
    let cat_opt = ctx.shop_ssi1_catalog.clone();
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        let res = execute_with_audit(
            store,
            &admin,
            Command::ShopOverrideDelete {
                item_key: input.item_key,
            },
            None,
        )?;
        if let Some(cat) = &cat_opt {
            cat.sync_from_store(store, now);
        }
        Ok(res)
    })
    .await?;
    let checksums = ctx
        .shop_ssi1_catalog
        .as_ref()
        .map(|c| c.fxstock_checksums())
        .unwrap_or_default();
    Ok(Response::json(&json!({
        "ok": true,
        "deleted": out["deleted"],
        "fxstock_checksums": checksums,
    })))
}

async fn shop_campaigns_list(ctx: &AdminContext, request: &Request) -> RouteResult {
    let params = parse_query(request.query())?;
    if !params.is_empty() {
        return Err(AdminError::bad_request(
            "unexpected_query",
            "Unexpected query parameter",
        ));
    }
    let now = now_unix_secs()?;
    let actor = read_actor_from_request(request);
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: "web-admin:shop-campaigns-list",
        };
        execute_with_audit(store, &admin, Command::ShopCampaignList {}, None)
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "now_utc": now,
        "campaigns": out["campaigns"],
    })))
}

async fn shop_campaigns_create(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: ShopCampaignCreateInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:shop-campaign-create",
    )?;
    let now = now_unix_secs()?;
    let cat_opt = ctx.shop_ssi1_catalog.clone();
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        let res = execute_with_audit(
            store,
            &admin,
            Command::ShopCampaignCreate {
                name: input.name,
                discount_percent: input.discount_percent,
                target_scope: input.target_scope,
                item_keys: input.item_keys,
                start_utc: input.start_utc,
                end_utc: input.end_utc,
                enabled: input.enabled,
            },
            None,
        )?;
        if let Some(cat) = &cat_opt {
            cat.sync_from_store(store, now);
        }
        Ok(res)
    })
    .await?;
    let checksums = ctx
        .shop_ssi1_catalog
        .as_ref()
        .map(|c| c.fxstock_checksums())
        .unwrap_or_default();
    Ok(Response::json(&json!({
        "ok": true,
        "campaign": out["campaign"],
        "fxstock_checksums": checksums,
    })))
}

async fn shop_campaigns_toggle(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: ShopCampaignToggleInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:shop-campaign-toggle",
    )?;
    let now = now_unix_secs()?;
    let cat_opt = ctx.shop_ssi1_catalog.clone();
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        let res = execute_with_audit(
            store,
            &admin,
            Command::ShopCampaignToggle {
                id: input.id,
                enabled: input.enabled,
            },
            None,
        )?;
        if let Some(cat) = &cat_opt {
            cat.sync_from_store(store, now);
        }
        Ok(res)
    })
    .await?;
    let checksums = ctx
        .shop_ssi1_catalog
        .as_ref()
        .map(|c| c.fxstock_checksums())
        .unwrap_or_default();
    Ok(Response::json(&json!({
        "ok": true,
        "campaign": out["campaign"],
        "fxstock_checksums": checksums,
    })))
}

async fn shop_campaigns_delete(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: ShopCampaignDeleteInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:shop-campaign-delete",
    )?;
    let now = now_unix_secs()?;
    let cat_opt = ctx.shop_ssi1_catalog.clone();
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        let res = execute_with_audit(
            store,
            &admin,
            Command::ShopCampaignDelete { id: input.id },
            None,
        )?;
        if let Some(cat) = &cat_opt {
            cat.sync_from_store(store, now);
        }
        Ok(res)
    })
    .await?;
    let checksums = ctx
        .shop_ssi1_catalog
        .as_ref()
        .map(|c| c.fxstock_checksums())
        .unwrap_or_default();
    Ok(Response::json(&json!({
        "ok": true,
        "deleted": out["deleted"],
        "fxstock_checksums": checksums,
    })))
}

async fn shop_tlshop_list(ctx: &AdminContext, request: &Request) -> RouteResult {
    let params = parse_query(request.query())?;
    if !params.is_empty() {
        return Err(AdminError::bad_request(
            "unexpected_query",
            "Unexpected query parameter",
        ));
    }
    let now = now_unix_secs()?;
    let actor = read_actor_from_request(request);
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: "web-admin:shop-tlshop-list",
        };
        execute_with_audit(store, &admin, Command::TlShopList {}, None)
    })
    .await?;
    let preview_items = ctx
        .shop_ssi1_catalog
        .as_ref()
        .map(|c| c.admin_preview_items().to_vec())
        .unwrap_or_default();
    Ok(Response::json(&json!({
        "ok": true,
        "now_utc": now,
        "items": out["items"],
        "catalog_preview": preview_items,
    })))
}

async fn shop_tlshop_upsert(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: TlShopUpsertInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:shop-tlshop-upsert",
    )?;
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        execute_with_audit(
            store,
            &admin,
            Command::TlShopUpsert {
                tl_item_key: input.tl_item_key,
                sys_item_id: input.sys_item_id,
                title: input.title,
                desc_text: input.desc_text,
                qty: input.qty,
                duration_days: input.duration_days,
                grade: input.grade,
                currency: input.currency,
                orig_price: input.orig_price,
                sale_price: input.sale_price,
                badge_text: input.badge_text,
                is_hot: input.is_hot,
                start_utc: input.start_utc,
                end_utc: input.end_utc,
                enabled: input.enabled,
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "item": out["item"],
    })))
}

async fn shop_tlshop_delete(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: TlShopDeleteInput = parse_json(request)?;
    let (actor, reason) = resolve_optional_audit(
        request,
        input.actor.as_deref(),
        input.reason.as_deref(),
        "web-admin:shop-tlshop-delete",
    )?;
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: &reason,
        };
        execute_with_audit(
            store,
            &admin,
            Command::TlShopDelete {
                tl_item_key: input.tl_item_key,
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "deleted": out["deleted"],
    })))
}

async fn liveops_policy_audit(ctx: &AdminContext, request: &Request) -> RouteResult {
    let params = parse_query(request.query())?;
    if !params.is_empty() {
        return Err(AdminError::bad_request(
            "unexpected_query",
            "Unexpected query parameter",
        ));
    }
    let actor = read_actor_from_request(request);
    let paths = ctx.policy_paths.clone();
    let db = ctx.database.clone();
    let payload = spawn_blocking(move || -> Result<Value, AdminError> {
        let summary = policy_audit_paths(
            paths.f3.as_deref(),
            paths.f4.as_deref(),
            paths.f5.as_deref(),
            paths.f6.as_deref(),
            paths.f7.as_deref(),
        )
        .map_err(|e| AdminError::bad_request("policy_audit_failed", e.to_string()))?;
        let f3_detail = f3_policy_check(paths.f3.as_deref())
            .map_err(|e| AdminError::bad_request("f3_policy_error", e.to_string()))?;
        let f4_detail = f4_policy_check(paths.f4.as_deref())
            .map_err(|e| AdminError::bad_request("f4_policy_error", e.to_string()))?;
        let f5_detail = f5_policy_check(paths.f5.as_deref())
            .map_err(|e| AdminError::bad_request("f5_policy_error", e.to_string()))?;
        let f6_policy = load_f6_policy(paths.f6.as_deref())
            .map_err(|e| AdminError::bad_request("f6_policy_error", e.to_string()))?;
        let f6_enabled_systems = f6_policy
            .enabled_systems()
            .map(|(name, _)| name.to_owned())
            .collect::<Vec<_>>();
        let f6_extended_systems = f6_policy
            .enabled_extended_systems()
            .map(|(name, _)| name.to_owned())
            .collect::<Vec<_>>();
        let f7_detail = f7_policy_check(paths.f7.as_deref())
            .map_err(|e| AdminError::bad_request("f7_policy_error", e.to_string()))?;
        with_live_store(&db, |store| {
            let admin = Admin {
                actor: &actor,
                reason: "web-admin:policy-audit",
            };
            store.operator_event(&admin, "policy-audit", ("service", "policies"), "ok")
        })?;
        Ok(json!({
            "ok": true,
            "summary": summary,
            "details": {
                "f3": f3_detail,
                "f4": f4_detail,
                "f5": f5_detail,
                "f6": {
                    "configured": paths.f6.is_some(),
                    "enabled_systems": f6_enabled_systems,
                    "enabled_extended_systems": f6_extended_systems,
                },
                "f7": f7_detail,
            }
        }))
    })
    .await
    .map_err(|_| AdminError::internal("task_panicked", "Policy audit task failed"))??;
    Ok(Response::json(&payload))
}

async fn liveops_f6_claim(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: F6ClaimInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    if input.actor.trim() == F6_RUNTIME_ACTOR {
        return Err(AdminError::bad_request(
            "reserved_actor",
            "Actor reserved for F6 runtime",
        ));
    }
    let Some(f6_path) = ctx.policy_paths.f6.clone() else {
        return Err(AdminError::bad_request(
            "f6_disabled",
            "Chưa cấu hình f6_events_policy trên server này.",
        ));
    };
    let now = match input.now_unix {
        Some(ts) => ts,
        None => now_unix_secs()?,
    };
    let db = ctx.database.clone();
    let result = spawn_blocking(move || -> Result<Value, AdminError> {
        let policy = load_f6_policy(Some(&f6_path))
            .map_err(|e| AdminError::bad_request("f6_policy_error", e.to_string()))?;
        with_live_store(&db, |_| Ok(()))?;
        let mut store = Store::open_existing(&db)?;
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        let account = input
            .account
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let claim_id = input
            .claim_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let reward = match (&input.reward.lucci, input.reward.sku_id.as_deref()) {
            (Some(amount), None) => F6Reward::Lucci { amount: *amount },
            (None, Some(sku)) if !sku.trim().is_empty() => F6Reward::Item {
                sku_id: sku.trim(),
                quantity: input.reward.quantity.unwrap_or(1),
                grant: input.reward.grant.unwrap_or(ItemGrant::Permanent),
            },
            _ => {
                return Err(AdminError::bad_request(
                    "invalid_reward",
                    "Chọn chính xác một phần thưởng: lucci hoặc sku_id.",
                ));
            }
        };
        f6_claim_event_in_store(
            &mut store,
            &admin,
            policy,
            F6ClaimEventParams {
                account,
                player_id: input.player_id,
                event_id: input.event_id.trim(),
                claim_id,
                reward,
                now,
            },
        )
        .map_err(|e| AdminError::bad_request("f6_claim_rejected", e.to_string()))
    })
    .await
    .map_err(|_| AdminError::internal("task_panicked", "F6 claim task failed"))??;
    Ok(Response::json(&json!({
        "ok": true,
        "result": result,
    })))
}

async fn liveops_f4_coupon(
    ctx: &AdminContext,
    service: &AccountService,
    request: &Request,
) -> RouteResult {
    let input: F4CouponInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let Some(f4_path) = ctx.policy_paths.f4.clone() else {
        return Err(AdminError::bad_request(
            "f4_disabled",
            "Chưa cấu hình f4_extended_policy trên server này.",
        ));
    };
    let now = match input.now_unix {
        Some(ts) => ts,
        None => now_unix_secs()?,
    };
    let now_u64 = u64::try_from(now)
        .map_err(|_| AdminError::bad_request("invalid_now", "Invalid now_unix"))?;
    let issued_at = input.issued_at_unix.unwrap_or(now_u64);
    let request_id = input.request_id.unwrap_or_else(next_op_seq);
    let catalog = service.settings().catalog().clone();
    let db = ctx.database.clone();
    let result = spawn_blocking(move || -> Result<Value, AdminError> {
        let (policy, _) = load_f4_policy(Some(&f4_path))
            .map_err(|e| AdminError::bad_request("f4_policy_error", e.to_string()))?;
        with_live_store(&db, |_| Ok(()))?;
        let mut store = Store::open_existing(&db)?;
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        let account = input
            .account
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let resolved_player = admin_ops::resolve_operator_player(&store, account, input.player_id)
            .map_err(|e| AdminError::bad_request("invalid_player", e.to_string()))?;
        let issued_to = match input.issued_to {
            Some(id) => id,
            None => {
                let resolved_str = resolved_player.to_string();
                let summaries = store.search_accounts(Some(&resolved_str), 10)?;
                let account_id = summaries
                    .into_iter()
                    .find(|s| s.player_id == resolved_player)
                    .map(|s| s.account_id)
                    .ok_or(Error::InvalidInput)?;
                u64::try_from(account_id).map_err(|_| Error::InvalidInput)?
            }
        };
        f4_redeem_coupon_in_store(
            &mut store,
            &admin,
            &policy,
            &catalog,
            F4RedeemCouponParams {
                account,
                player_id: input.player_id,
                coupon_id: input.coupon_id,
                request_id,
                offer: input.offer.trim(),
                issued_to,
                issued_at,
                now,
            },
        )
        .map_err(|e| AdminError::bad_request("f4_coupon_rejected", e.to_string()))
    })
    .await
    .map_err(|_| AdminError::internal("task_panicked", "F4 coupon task failed"))??;
    Ok(Response::json(&json!({
        "ok": true,
        "result": result,
    })))
}

async fn liveops_f4_erase(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: F4EraseInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let Some(f4_path) = ctx.policy_paths.f4.clone() else {
        return Err(AdminError::bad_request(
            "f4_disabled",
            "Chưa cấu hình f4_extended_policy trên server này.",
        ));
    };
    let now = match input.now_unix {
        Some(ts) => ts,
        None => now_unix_secs()?,
    };
    let request_id = input.request_id.unwrap_or_else(next_op_seq);
    let db = ctx.database.clone();
    let result = spawn_blocking(move || -> Result<Value, AdminError> {
        let (policy, _) = load_f4_policy(Some(&f4_path))
            .map_err(|e| AdminError::bad_request("f4_policy_error", e.to_string()))?;
        with_live_store(&db, |_| Ok(()))?;
        let mut store = Store::open_existing(&db)?;
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        let account = input
            .account
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        f4_erase_record_in_store(
            &mut store,
            &admin,
            &policy,
            F4EraseRecordParams {
                account,
                player_id: input.player_id,
                request_id,
                sku: input.sku.trim(),
                scope: input.scope.trim(),
                now,
            },
        )
        .map_err(|e| AdminError::bad_request("f4_erase_rejected", e.to_string()))
    })
    .await
    .map_err(|_| AdminError::internal("task_panicked", "F4 erase task failed"))??;
    Ok(Response::json(&json!({
        "ok": true,
        "result": result,
    })))
}

async fn liveops_f4_upgrade(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: F4UpgradeInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let Some(f4_path) = ctx.policy_paths.f4.clone() else {
        return Err(AdminError::bad_request(
            "f4_disabled",
            "Chưa cấu hình f4_extended_policy trên server này.",
        ));
    };
    let now = match input.now_unix {
        Some(ts) => ts,
        None => now_unix_secs()?,
    };
    let request_id = input.request_id.unwrap_or_else(next_op_seq);
    let db = ctx.database.clone();
    let result = spawn_blocking(move || -> Result<Value, AdminError> {
        let (policy, _) = load_f4_policy(Some(&f4_path))
            .map_err(|e| AdminError::bad_request("f4_policy_error", e.to_string()))?;
        with_live_store(&db, |_| Ok(()))?;
        let mut store = Store::open_existing(&db)?;
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        let account = input
            .account
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        f4_upgrade_item_in_store(
            &mut store,
            &admin,
            &policy,
            F4UpgradeItemParams {
                account,
                player_id: input.player_id,
                request_id,
                sku: input.sku.trim(),
                family: input.family.trim(),
                level: input.level,
                roll_bps: input.roll_bps,
                now,
            },
        )
        .map_err(|e| AdminError::bad_request("f4_upgrade_rejected", e.to_string()))
    })
    .await
    .map_err(|_| AdminError::internal("task_panicked", "F4 upgrade task failed"))??;
    Ok(Response::json(&json!({
        "ok": true,
        "result": result,
    })))
}

async fn liveops_f4_title(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: F4TitleInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let Some(f4_path) = ctx.policy_paths.f4.clone() else {
        return Err(AdminError::bad_request(
            "f4_disabled",
            "Chưa cấu hình f4_extended_policy trên server này.",
        ));
    };
    let now = match input.now_unix {
        Some(ts) => ts,
        None => now_unix_secs()?,
    };
    let db = ctx.database.clone();
    let result = spawn_blocking(move || -> Result<Value, AdminError> {
        let (policy, _) = load_f4_policy(Some(&f4_path))
            .map_err(|e| AdminError::bad_request("f4_policy_error", e.to_string()))?;
        with_live_store(&db, |_| Ok(()))?;
        let mut store = Store::open_existing(&db)?;
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        let account = input
            .account
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        f4_evaluate_title_in_store(
            &mut store,
            &admin,
            &policy,
            F4EvaluateTitleParams {
                account,
                player_id: input.player_id,
                title: input.title.trim(),
                now,
            },
        )
        .map_err(|e| AdminError::bad_request("f4_title_rejected", e.to_string()))
    })
    .await
    .map_err(|_| AdminError::internal("task_panicked", "F4 title task failed"))??;
    Ok(Response::json(&json!({
        "ok": true,
        "result": result,
    })))
}

async fn moderation_mute_set(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: MuteSetInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let duration_seconds = input.duration_seconds.filter(|&d| d > 0).ok_or_else(|| {
        AdminError::bad_request("invalid_mute_duration", "Cần truyền duration_seconds > 0.")
    })?;
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        execute_with_audit(
            store,
            &admin,
            Command::SocialMuteSet {
                player_id: input.player_id,
                duration_seconds,
                mute_reason: input.mute_reason.unwrap_or(ChatMuteReason::Moderation),
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "expires_at": out["expires_at"],
    })))
}

async fn moderation_mute_clear(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: MuteClearInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        execute_with_audit(
            store,
            &admin,
            Command::SocialMuteClear {
                player_id: input.player_id,
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "cleared": out["cleared"],
    })))
}

async fn moderation_abuse_list(ctx: &AdminContext, request: &Request) -> RouteResult {
    let params = parse_query(request.query())?;
    let sender_id = query_i64(&params, "player_id")?;
    let before_id = query_i64(&params, "before_id")?;
    let limit = query_u8(&params, "limit", 40, 100)?;
    let actor = read_actor_from_request(request);
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: "web-admin:social-abuse-list",
        };
        execute_with_audit(
            store,
            &admin,
            Command::SocialAbuseList {
                sender_id,
                before_id,
                limit,
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "events": out["events"],
    })))
}

async fn moderation_guild_get(ctx: &AdminContext, request: &Request) -> RouteResult {
    let params = parse_query(request.query())?;
    let guild_id = query_i64(&params, "guild_id")?;
    let player_id = query_i64(&params, "player_id")?;
    let now = now_unix_secs()?;
    let actor = read_actor_from_request(request);
    let payload = run_db(ctx, move |store| {
        let admin = Admin {
            actor: &actor,
            reason: "web-admin:social-guild-get",
        };
        match (guild_id, player_id) {
            (Some(gid), None) => {
                let out = execute_with_audit(
                    store,
                    &admin,
                    Command::SocialGuildGet { guild_id: gid },
                    None,
                )?;
                Ok(json!({
                    "ok": true,
                    "guild": out["guild"],
                    "members": out["members"],
                }))
            }
            (None, Some(pid)) => match store.social_guild_view(pid, None, now)? {
                Some(view) => {
                    let out = execute_with_audit(
                        store,
                        &admin,
                        Command::SocialGuildGet {
                            guild_id: view.guild.id,
                        },
                        None,
                    )?;
                    Ok(json!({
                        "ok": true,
                        "guild": out["guild"],
                        "members": out["members"],
                    }))
                }
                None => Ok(json!({
                    "ok": true,
                    "guild": Value::Null,
                    "members": [],
                })),
            },
            _ => Err(Error::InvalidInput),
        }
    })
    .await?;
    Ok(Response::json(&payload))
}

async fn moderation_guild_create(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: GuildCreateAdminInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        execute_with_audit(
            store,
            &admin,
            Command::SocialGuildCreate {
                leader_player_id: input.leader_player_id,
                name: input.name.trim().to_owned(),
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "guild": out["guild"],
    })))
}

async fn moderation_guild_member(ctx: &AdminContext, request: &Request, add: bool) -> RouteResult {
    let input: GuildMemberAdminInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let out = run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        let cmd = if add {
            Command::SocialGuildMemberAdd {
                guild_id: input.guild_id,
                player_id: input.player_id,
            }
        } else {
            Command::SocialGuildMemberRemove {
                guild_id: input.guild_id,
                player_id: input.player_id,
            }
        };
        execute_with_audit(store, &admin, cmd, None)
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "changed": out["changed"],
    })))
}

async fn moderation_guild_disband(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: GuildDisbandAdminInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    run_db(ctx, move |store| {
        let admin = Admin {
            actor: input.actor.trim(),
            reason: input.reason.trim(),
        };
        execute_with_audit(
            store,
            &admin,
            Command::SocialGuildDisband {
                guild_id: input.guild_id,
            },
            None,
        )
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "disbanded": true,
    })))
}

async fn rooms_list(ctx: &AdminContext, request: &Request) -> RouteResult {
    if request.query().is_some() {
        return Err(AdminError::bad_request(
            "unexpected_query",
            "Unexpected query string",
        ));
    }
    let (Some(hub), Some(epoch), Some(instance)) =
        (ctx.hub.clone(), ctx.epoch, ctx.instance.clone())
    else {
        return Ok(Response::json(&json!({
            "ok": true,
            "rooms": [],
            "live_rooms_wired": false,
        })));
    };
    let actor = read_actor_from_request(request);
    let rooms = list_live_rooms_in_process(
        ctx.database.clone(),
        actor,
        "web-admin:list-rooms".into(),
        hub,
        instance,
        epoch,
    )
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "rooms": rooms,
        "live_rooms_wired": true,
    })))
}

async fn rooms_close(ctx: &AdminContext, request: &Request) -> RouteResult {
    let input: CloseRoomInput = parse_json(request)?;
    validate_write_audit(&input.actor, &input.reason)?;
    let (Some(hub), Some(epoch), Some(instance)) =
        (ctx.hub.clone(), ctx.epoch, ctx.instance.clone())
    else {
        return Err(AdminError::unavailable(
            "rooms_unavailable",
            "Quản lý phòng trực tiếp chưa sẵn sàng trên tiến trình này.",
        ));
    };
    let target = RoomTarget {
        room_id: input.room_id,
        session: input.session,
        generation: input.generation,
        instance: input.instance,
        epoch: input.epoch,
    };
    let result = close_live_room_in_process(
        ctx.database.clone(),
        input.actor.trim().to_owned(),
        input.reason.trim().to_owned(),
        hub,
        instance,
        epoch,
        target,
    )
    .await?;
    if let Some(err_msg) = result.get("error").and_then(Value::as_str) {
        return Err(AdminError::conflict("close_room_rejected", err_msg));
    }
    Ok(Response::json(&json!({
        "ok": true,
        "result": result,
    })))
}

async fn audit_list(ctx: &AdminContext, request: &Request) -> RouteResult {
    let params = parse_query(request.query())?;
    let actor = params
        .get("actor")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let operation = params
        .get("operation")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let target_kind = params
        .get("target_kind")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let target_id = params
        .get("target_id")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let before_id = query_i64(&params, "before_id")?;
    let limit = query_u8(&params, "limit", 50, 100)?;
    let rows = run_db(ctx, move |store| {
        store.operator_audit(AuditFilter {
            actor,
            operation,
            target_kind,
            target_id,
            before_id,
            limit: Some(limit),
            ..AuditFilter::default()
        })
    })
    .await?;
    Ok(Response::json(&json!({
        "ok": true,
        "rows": rows,
    })))
}
