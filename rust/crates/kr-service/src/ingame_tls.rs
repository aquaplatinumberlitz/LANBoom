//! Native credential ingress only inside pinned TLS13. One connection owns
//! the whole 1P/2P roster; native addresses/echoes never find another owner.
use crate::{
    FixturePin, Validated,
    account_bridge::local::{
        LocalAuthority, LocalSession,
        native::{self, Driver, Lane, Templates},
    },
    account_worker::{AccountService, Client},
    f5_choco_bridge::F5ChocoBridge,
    f6_event_dispatcher::F6EventDispatcher,
    f7_custom_map_sync::CustomMapSyncRoom,
};
use kr_tunnel::prelogin;
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs, io,
    net::{IpAddr, Ipv4Addr, SocketAddrV4},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{
    sync::{Mutex as AsyncMutex, Semaphore, mpsc, watch},
    task::JoinSet,
};
pub(crate) mod bot_cmd;
pub(crate) mod gm;
pub(crate) mod live_fullgame;
pub(crate) mod lobby_chat;
mod room;

/// Language of server-authored notices, independent of player text and KR packet shape.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NoticeLocale {
    #[default]
    En,
    Vi,
    Ko,
}

impl NoticeLocale {
    /// Build a style-0 S→C 28 lobby notice for the recipient of the failed whisper.
    pub fn whisper_target_offline(self, target: &str) -> io::Result<Vec<u8>> {
        let text = match self {
            Self::En => format!("[Whisper] {target} is not in lobby"),
            Self::Vi => format!("[Thì thầm] {target} không có trong sảnh"),
            Self::Ko => format!("[귓속말] {target} 님이 대기실에 없습니다"),
        };
        kr_wire::kr00967::room_chat28_literal(&text)
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub bind: SocketAddrV4,
    #[serde(default)]
    pub friends_guest_only: bool,
    pub certificate: FixturePin,
    pub private_key: PathBuf,
    pub max_connections: usize,
    pub max_unauthenticated: usize,
    /// Live owners sharing one allowlisted public IP (e.g. NAT).
    pub max_per_ip: usize,
    pub prelogin_seconds: u64,
    #[serde(default = "default_admissions_per_ip_per_minute")]
    pub admissions_per_ip_per_minute: usize,
    pub session_ttl_seconds: i64,
    pub session_idle_seconds: i64,
}
const fn default_admissions_per_ip_per_minute() -> usize {
    5
}
impl Config {
    pub(crate) fn validate(&self) -> io::Result<()> {
        if (self.friends_guest_only && !self.bind.ip().is_loopback())
            || self.bind.port() == 0
            || self.bind.ip().is_multicast()
            || self.bind.ip().is_broadcast()
            || !(1..=128).contains(&self.max_connections)
            || !(1..=16).contains(&self.max_unauthenticated)
            || self.max_unauthenticated > self.max_connections
            || !(1..=self.max_connections).contains(&self.max_per_ip)
            || !(1..=120).contains(&self.admissions_per_ip_per_minute)
            || !(10..=180).contains(&self.prelogin_seconds)
            || !(1..=86400).contains(&self.session_ttl_seconds)
            || !(1..=self.session_ttl_seconds).contains(&self.session_idle_seconds)
            || !self.private_key.is_absolute()
            || self
                .private_key
                .components()
                .any(|p| matches!(p, std::path::Component::ParentDir))
        {
            return Err(io::Error::other("prelogin TLS bounds"));
        }
        let parent = self
            .private_key
            .parent()
            .ok_or_else(|| io::Error::other("prelogin key parent"))?;
        crate::platform::private_dir(parent)?;
        let file = crate::platform::private_file(&self.private_key)?;
        if file.len() == 0 || file.len() > 8192 {
            return Err(io::Error::other("prelogin key has invalid length"));
        }
        Ok(())
    }
    pub(crate) fn open(&self) -> io::Result<quinn::Endpoint> {
        self.validate()?;
        let server =
            prelogin::server_config(self.certificate.load()?, fs::read(&self.private_key)?)?;
        kr_tunnel::server_endpoint(server, self.bind.into())
    }
}
struct Peer {
    since: Instant,
    attempts: usize,
    active: usize,
}
#[derive(Default)]
struct Admission {
    peers: HashMap<IpAddr, Peer>,
}
struct Permit {
    shared: Arc<Mutex<Admission>>,
    peer: IpAddr,
}
impl Admission {
    fn admit(
        shared: &Arc<Mutex<Self>>,
        peer: IpAddr,
        max: usize,
        attempts: usize,
        now: Instant,
    ) -> io::Result<Permit> {
        let mut table = shared
            .lock()
            .map_err(|_| io::Error::other("prelogin admission"))?;
        table.peers.retain(|_, row| {
            row.active != 0 || now.saturating_duration_since(row.since) < Duration::from_secs(60)
        });
        if !table.peers.contains_key(&peer) && table.peers.len() >= 256 {
            return Err(io::Error::other("prelogin peer table bound"));
        }
        let row = table.peers.entry(peer).or_insert(Peer {
            since: now,
            attempts: 0,
            active: 0,
        });
        if now.saturating_duration_since(row.since) >= Duration::from_secs(60) {
            row.since = now;
            row.attempts = 0;
        }
        if row.active >= max || row.attempts >= attempts {
            return Err(io::Error::other("prelogin peer bound"));
        }
        row.active += 1;
        row.attempts += 1;
        Ok(Permit {
            shared: shared.clone(),
            peer,
        })
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        if let Ok(mut table) = self.shared.lock()
            && let Some(row) = table.peers.get_mut(&self.peer)
        {
            row.active = row.active.saturating_sub(1);
        }
    }
}
struct Close(quinn::Connection);
impl Drop for Close {
    fn drop(&mut self) {
        self.0.close(0u8.into(), b"native transport ended");
    }
}
struct EndpointClose(quinn::Endpoint);
impl Drop for EndpointClose {
    fn drop(&mut self) {
        self.0.close(0u8.into(), b"native listener ended");
    }
}
type Owner = Arc<AsyncMutex<Option<Driver>>>;
pub(super) struct Resources {
    owner: Owner,
    client: Client,
    templates: Templates,
    hello: Vec<u8>,
    wda_channel_hello: Option<(u16, Vec<u8>)>,
    wcp: Vec<u8>,
    ports: Vec<u16>,
    config: Config,
    bytes: Mutex<prelogin::TrafficBudget>,
    events: mpsc::Sender<serde_json::Value>,
    hub: Option<Arc<crate::room_service::Hub>>,
    lobby: AsyncMutex<Option<crate::room_service::LocalLobby>>,
    lobby_chat: Arc<lobby_chat::Directory>,
    patched_chat: bool,
    persist_character: bool,
    authenticated: Option<Arc<crate::authenticated_peer::Hub>>,
    pub(super) account_service: Option<AccountService>,
    pub(super) emit_lucci_135: bool,
    pub(super) emit_f4_profile_23: bool,
    pub(super) emit_f4_shop_20_reply: bool,
    pub(super) allow_f4_shop_521_746: bool,
    pub(super) shop_ssi1_catalog: Option<Arc<crate::account_serving::LoadedShopSsi1Catalog>>,
    shop_probe_counts: Mutex<ShopProbeCounts>,
    pub(super) enable_b4_live_probe: bool,
    b4_probe_counts: Mutex<B4ProbeCounts>,
    pub(super) project_own291_level: bool,
    pub(super) player_full_game_mode: bool,
    pub(super) unlock_all_state: Arc<std::sync::atomic::AtomicBool>,
    pub(super) database: Option<PathBuf>,
    pub(super) bridge: Option<crate::account_bridge::Bridge>,
    pub(super) web_shop_auth: Option<crate::web_shop::WebShopAuth>,
    pub(super) live_sessions: Arc<crate::admin_ops::LiveSessionRegistry>,
    live_registration: Mutex<Option<crate::admin_ops::LiveRegistration>>,
    pub(super) full_game: Option<Arc<live_fullgame::LiveFullGameHub>>,
    pub(crate) bot_manager: Option<Arc<crate::bot_ai::BotManager>>,
}

impl Resources {
    pub(super) fn is_unlock_all(&self) -> bool {
        self.unlock_all_state
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    pub(super) fn gm_env(&self) -> gm::GmEnv<'_> {
        gm::GmEnv {
            database: self.database.as_deref(),
            catalog: self
                .account_service
                .as_ref()
                .map(|svc| svc.settings().catalog()),
            shop_ssi1_catalog: self.shop_ssi1_catalog.as_deref(),
            unlock_all_state: Some(&self.unlock_all_state),
            emit_economy_sync: self.emit_lucci_135,
            web_shop_auth: self.web_shop_auth.as_ref(),
            bridge: self.bridge.as_ref(),
            live_sessions: &self.live_sessions,
            lobby_chat: &self.lobby_chat,
            hub: self.hub.as_ref(),
            full_game: self.full_game.as_ref(),
        }
    }

    fn update_live_registration(
        &self,
        authorities: &[crate::account_bridge::local::LocalAuthority],
        connection: &quinn::Connection,
    ) {
        if authorities.is_empty() {
            return;
        }
        if let Ok(mut slot) = self.live_registration.lock() {
            match slot.as_ref() {
                Some(existing) => {
                    self.live_sessions
                        .update_quinn(existing, authorities, connection.clone());
                }
                None => {
                    *slot = Some(
                        self.live_sessions
                            .register_quinn(authorities, connection.clone()),
                    );
                }
            }
        }
    }
}

/// One budget per QUIC connection, shared by its native streams.
#[derive(Default)]
struct ShopProbeCounts {
    shop_521_count: u8,
    shop_746_count: u8,
    shop_501_count: u8,
    shop_523_count: u8,
    shop_744_count: u8,
    shop_745_count: u8,
    shop_505_count: u8,
    shop_581_count: u8,
    shop_followup_count: u8,
    game_option_flags: u32,
}

impl ShopProbeCounts {
    #[cfg(test)]
    fn observe(&mut self, opcode: u32, body: &[u8]) -> io::Result<Option<u8>> {
        self.observe_with_mode(opcode, body, false)
    }

    fn observe_with_mode(
        &mut self,
        opcode: u32,
        body: &[u8],
        unlimited: bool,
    ) -> io::Result<Option<u8>> {
        let (count, valid_body, limit) = match opcode {
            521 => (&mut self.shop_521_count, body.is_empty(), 16),
            746 => (&mut self.shop_746_count, body.is_empty(), 16),
            501 => (&mut self.shop_501_count, body.is_empty(), 16),
            523 => (&mut self.shop_523_count, body.is_empty(), 16),
            744 => (&mut self.shop_744_count, body.len() == 4, 16),
            745 => (&mut self.shop_745_count, body.is_empty(), 16),
            505 => (&mut self.shop_505_count, body.len() == 1, 16),
            581 => (&mut self.shop_581_count, body.len() == 4, 16),
            12
            | 64
            | 65
            | 66
            | 68
            | 71
            | 77
            | 79
            | 80
            | 92
            | 114
            | 215
            | 223
            | 229
            | 265
            | 504
            | 506
            | 507
            | 508
            | 512..=514
            | 516
            | 519
            | 522
            | 524
            | 526
            | 527
            | 529
            | 531
            | 535..=537
            | 541
            | 544
            | 549
            | 551
            | 554
            | 559
            | 566
            | 567
            | 571
            | 574
            | 575
            | 577
            | 578
            | 580
            | 583
            | 584
            | 586
            | 593
            | 611..=632
            | 637..=640
            | 642
            | 644
            | 645
            | 681
            | 685..=688
            | 696
            | 703
            | 704
            | 708
            | 726
            | 749
            | 750
            | 752
            | 756
            | 758
            | 769..=771
            | 775
            | 776
            | 777 => (&mut self.shop_followup_count, body.len() <= 4096, 64),
            _ => return Ok(None),
        };
        if !valid_body || (!unlimited && *count >= limit) {
            return Err(io::Error::other("native F4 shop probe shape/budget"));
        }
        *count = count.saturating_add(1);
        Ok(Some(*count))
    }
}

#[derive(Clone, Copy)]
enum B4ProbeFamily {
    F6,
    F7,
    F5,
}

impl B4ProbeFamily {
    fn for_opcode(opcode: u32) -> Option<Self> {
        match opcode {
            321 | 553 | 418 | 419 => Some(Self::F6),
            _ if CustomMapSyncRoom::is_live_probe_opcode(opcode) => Some(Self::F7),
            _ if F5ChocoBridge::is_live_probe_opcode(opcode) => Some(Self::F5),
            _ => None,
        }
    }

    fn observed_event(self) -> &'static str {
        match self {
            Self::F6 => "native_tls_b4_f6_observed",
            Self::F7 => "native_tls_b4_f7_observed",
            Self::F5 => "native_tls_b4_f5_observed",
        }
    }

    fn body_limit(self) -> usize {
        match self {
            Self::F6 | Self::F5 => 4096,
            Self::F7 => 65_536,
        }
    }
}

/// One independent counter per family, shared by the connection's streams.
#[derive(Default)]
struct B4ProbeCounts {
    f6: u8,
    f7: u8,
    f5: u8,
}

impl B4ProbeCounts {
    #[cfg(test)]
    fn take(&mut self, family: B4ProbeFamily, bytes: usize) -> io::Result<u8> {
        self.take_with_mode(family, bytes, false)
    }

    fn take_with_mode(
        &mut self,
        family: B4ProbeFamily,
        bytes: usize,
        unlimited: bool,
    ) -> io::Result<u8> {
        let (count, frame_limit) = match family {
            B4ProbeFamily::F6 => (&mut self.f6, 32),
            B4ProbeFamily::F7 => (&mut self.f7, 32),
            B4ProbeFamily::F5 => (&mut self.f5, 64),
        };
        if (!unlimited && *count >= frame_limit - 1) || bytes > family.body_limit() {
            return Err(io::Error::other("native B4 live probe budget"));
        }
        *count = count.saturating_add(1);
        Ok(*count)
    }
}

fn observe_b4_live_probe(
    resources: &Resources,
    opcode: u32,
    mode: u32,
    subtype: u32,
    body: &[u8],
) -> io::Result<bool> {
    let Some(family) = B4ProbeFamily::for_opcode(opcode) else {
        return Ok(false);
    };
    let count = resources
        .b4_probe_counts
        .lock()
        .map_err(|_| io::Error::other("native B4 live probe budget"))?
        .take_with_mode(family, body.len(), resources.player_full_game_mode)?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": family.observed_event(),
        "opcode": opcode,
        "mode": mode,
        "subtype": subtype,
        "bytes": body.len(),
        "count": count,
    }));
    match family {
        B4ProbeFamily::F6 => {
            F6EventDispatcher::dispatch_live_probe(opcode, body)
                .map_err(|_| io::Error::other("native B4 F6 wire candidate"))?;
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_b4_f6_dispatched",
                "opcode": opcode,
                "count": count,
                "mode": "wire_only",
            }));
        }
        // The static F7 anchors do not establish how to decode a request.
        B4ProbeFamily::F7 => {
            if !CustomMapSyncRoom::observe_live_probe(opcode, body) {
                return Err(io::Error::other("native B4 F7 wire candidate"));
            }
        }
        B4ProbeFamily::F5 => {
            F5ChocoBridge::observe_live_probe(opcode, mode, subtype, body)
                .map_err(|_| io::Error::other("native B4 F5 wire candidate"))?;
        }
    }
    Ok(true)
}

/// The log schema contains only service-chosen labels and numeric protocol
/// metadata. Never serialize an underlying error's text or packet body.
#[derive(Debug)]
struct NativeFailure {
    guard: &'static str,
    opcode: Option<u32>,
    subtype: Option<u8>,
    poll_stage: Option<&'static str>,
    stream_id: Option<u64>,
    /// The peer closed the QUIC connection with application code zero while
    /// a stream task was still being joined. This is an orderly client close,
    /// not a service lifecycle failure.
    expected_close: bool,
}
impl std::fmt::Display for NativeFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.guard)
    }
}
impl std::error::Error for NativeFailure {}

fn native_failure(
    error: io::Error,
    fallback: &'static str,
    opcode: Option<u32>,
    subtype: Option<u8>,
) -> io::Error {
    if error.get_ref().is_some_and(|e| e.is::<NativeFailure>()) {
        return error;
    }
    let guard = match error.to_string().as_str() {
        "room slot does not belong to this transport" => "foreign_room_slot",
        "native owner byte bound" => "native_byte_budget",
        "native B4 live probe budget" => "native_b4_probe_budget",
        "native B4 F6 wire candidate" | "native B4 F5 wire candidate" => "native_b4_probe_shape",
        "native ancillary bound" => "native_ancillary_budget",
        "native read deadline" => "native_frame_deadline",
        "native checksum" => "native_frame_checksum",
        "native frame bound" => "native_frame_size",
        "native account clock rollback" => "account_clock_rollback",
        "native account worker busy" => "account_worker_busy",
        "native account worker queue expired" => "account_worker_queue_expired",
        "native account worker unavailable" => "account_worker_unavailable",
        "native account storage" => "account_storage",
        "native account owner stale" => "account_owner_stale",
        "native account roster mismatch" => "account_roster_mismatch",
        "native owner denied" => "account_authority",
        "native login denied" => "login_denied",
        "native chat rate bound" => "chat_rate_bound",
        "native session ended" => "account_session_ended",
        "native lobby owner retired" | "native room channel retired" => "retired_membership",
        "report observation phase" => "life_report_phase",
        "unsupported closed-result202 envelope" => "result_tail_shape",
        "active battle exit202 not ported" => "result_tail_phase",
        "incomplete life recipient roster" => "life_recipient_roster",
        "room recipient queue unavailable" => "room_recipient_queue",
        "unsupported Start104 envelope" => "start_shape",
        "unsupported result selector" | "unsupported room selector" => "result_selector",
        "journal missing current outcome" => "journal_missing_outcome",
        "match journal duplicate transition" => "journal_duplicate_finish",
        "match journal round not retired" => "journal_round_not_retired",
        "no pending outcome" | "duplicate/stale outcome completion" => "result_completion",
        "missing validated life170 body" | "missing current life clear" => "life_publication",
        "native room timer queue bound" => "room_timer_queue",
        "native room batch retired" => "retired_room_batch",
        "prelogin lifetime bound" => "prelogin_deadline",
        "native stream admission bound" => "stream_admission",
        _ if error.kind() == io::ErrorKind::UnexpectedEof => "native_stream_eof",
        _ => fallback,
    };
    io::Error::new(
        error.kind(),
        NativeFailure {
            guard,
            opcode,
            subtype,
            poll_stage: None,
            stream_id: None,
            expected_close: false,
        },
    )
}

fn room_poll_failure(error: io::Error, stage: &'static str, opcode: Option<u32>) -> io::Error {
    let mut error = native_failure(error, "room_poll", opcode, None);
    if let Some(failure) = error
        .get_mut()
        .and_then(|error| error.downcast_mut::<NativeFailure>())
    {
        failure.poll_stage = Some(stage);
    }
    error
}

fn room_poll_stream(error: io::Error, id: u64) -> io::Error {
    let mut error = native_failure(error, "room_poll", None, None);
    if let Some(failure) = error
        .get_mut()
        .and_then(|error| error.downcast_mut::<NativeFailure>())
    {
        failure.stream_id = Some(id);
    }
    error
}

fn close_for_session_end(connection: &quinn::Connection, result: &io::Result<()>) {
    if matches!(result, Err(error) if error.get_ref()
        .and_then(|e| e.downcast_ref::<NativeFailure>())
        .is_some_and(|f| f.guard == "account_session_ended"))
    {
        connection.close(
            prelogin::ACCOUNT_SESSION_ENDED.into(),
            b"account session ended",
        );
    }
}

fn owner_ended(result: &io::Result<()>) -> serde_json::Value {
    let mut event = serde_json::json!({"event":"native_tls_owner_ended","ok":result.is_ok()});
    if let Err(error) = result {
        let failure = error
            .get_ref()
            .and_then(|e| e.downcast_ref::<NativeFailure>());
        event["guard"] = serde_json::json!(failure.map_or("owner_lifecycle", |f| f.guard));
        event["opcode"] = serde_json::json!(failure.and_then(|f| f.opcode));
        event["subtype"] = serde_json::json!(failure.and_then(|f| f.subtype));
        if failure.is_some_and(|f| f.expected_close) {
            event["classification"] = serde_json::json!("expected_peer_close");
        }
        if let Some(stage) = failure.and_then(|f| f.poll_stage) {
            event["poll_stage"] = serde_json::json!(stage);
        }
        if let Some(stream_id) = failure.and_then(|f| f.stream_id) {
            event["stream_id"] = serde_json::json!(stream_id);
        }
    }
    event
}

fn mark_expected_peer_close(result: &mut io::Result<()>) {
    if let Err(error) = result
        && let Some(failure) = error
            .get_mut()
            .and_then(|inner| inner.downcast_mut::<NativeFailure>())
    {
        failure.expected_close = true;
    }
}

// accept_bi, the current native read and the owner health timer can
// all become ready when the same peer closes QUIC. Match the typed
// close disposition; never reinterpret protocol/DB failures as a close.
fn peer_closed_normally(reason: &quinn::ConnectionError) -> bool {
    matches!(reason, quinn::ConnectionError::ApplicationClosed(close) if close.error_code.into_inner() == 0)
}

fn charge_bytes(resources: &Resources, input: &native::Input, active: bool) -> io::Result<()> {
    let size = input.payload_len() + kr_wire::FRAME_OVERHEAD;
    if !resources
        .bytes
        .lock()
        .map_err(|_| io::Error::other("native byte budget unavailable"))?
        .allow(size, active, Instant::now())
    {
        return Err(io::Error::other("native owner byte bound"));
    }
    Ok(())
}

/// A MyPage character change temporarily removes the previous avatar's
/// cosmetics on exit; reopening sends the inverse 512. Ordinary equipment
/// commits omit the second 79. Match only this close sequence per stream.
#[derive(Default)]
enum ProfileExit {
    #[default]
    Idle,
    Equipment,
    Character,
    Closing,
}

impl ProfileExit {
    fn observe(&mut self, opcode: u32) -> bool {
        use ProfileExit::*;
        if opcode == 15 {
            return false;
        }
        let refresh = matches!(self, Closing) && opcode == 512;
        *self = match (&*self, opcode) {
            (_, 771) | (Equipment, 770) => Equipment,
            (Equipment, 79) => Character,
            (Character, 114) => Closing,
            _ => Idle,
        };
        refresh
    }
}

// Only this full, non-empty group was observed for the MyPage decoration
// strip. Partial or unfamiliar reports must not authorize a removal.
fn profile_items_770(body: &[u8]) -> Option<Vec<u32>> {
    let (header, entries) = body.split_at_checked(6)?;
    let count = usize::from(header[5] ^ 0x5a);
    if header[..5] != [0, 1, 0, 1, 0].map(|b| b ^ 0x5a)
        || !(1..=16).contains(&count)
        || entries.len() != 4 * count
    {
        return None;
    }
    entries
        .as_chunks::<4>()
        .0
        .iter()
        .map(|v| {
            let id = kr_wire::read_uint(v, kr_wire::Width::U32).ok()? as u32;
            (id != 0).then_some(id)
        })
        .collect()
}

async fn stream(
    mut send: quinn::SendStream,
    mut recv: quinn::RecvStream,
    id: u64,
    resources: Arc<Resources>,
    transport: quinn::Connection,
    guest_name: Option<String>,
    live: Option<Arc<live_fullgame::ConnectionLive>>,
) -> io::Result<()> {
    let port = prelogin::accept_header(&mut recv, &resources.ports)
        .await
        .map_err(|e| native_failure(e, "native_stream_header", None, None))?;
    let hello_frame = match &resources.wda_channel_hello {
        Some((ch_port, wda_hello)) if *ch_port == port => wda_hello.as_slice(),
        _ => resources.hello.as_slice(),
    };
    tokio::time::timeout(Duration::from_secs(2), send.write_all(hello_frame))
        .await
        .map_err(|_| io::Error::other("native hello deadline"))?
        .map_err(io::Error::other)?;
    let mut sequence = 40;
    let first = match native::read(&mut recv, &mut sequence).await {
        Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
        result => result.map_err(|e| native_failure(e, "native_frame_read", None, None))?,
    };
    if first.opcode == 0 {
        tokio::time::timeout(Duration::from_secs(2), send.write_all(&resources.wcp))
            .await
            .map_err(|_| io::Error::other("native WCP deadline"))?
            .map_err(io::Error::other)?;
        let mut extra = [0; 1];
        let _ = tokio::time::timeout(Duration::from_secs(120), recv.read(&mut extra)).await;
        return Ok(());
    }
    if first.opcode == 6
        && let Some(live) = &live
        && live.hub.has_social()
        && resources.lobby.lock().await.is_some()
    {
        // The auxiliary lane borrows the primary authority only while its
        // matching Plaza entry is pending. Its failure retires only this lane.
        if let Err(error) = live
            .square(&resources, id, first, sequence, &mut send, &mut recv)
            .await
        {
            let mut event = owner_ended(&Err(native_failure(error, "native_square", None, None)));
            event["event"] = serde_json::json!("native_tls_square_stream_ended");
            let _ = resources.events.try_send(event);
        }
        return Ok(());
    }
    let mut first = first;
    let mut pre65_rebind = false;
    if first.opcode == 5 && resources.player_full_game_mode && first.payload_len() == 9 {
        resources.lobby.lock().await.take();
        if let Some(bm) = &resources.bot_manager {
            let bm = bm.clone();
            tokio::spawn(async move {
                bm.sweep_humanless_rooms().await;
            });
        }
        let (moved_player, target_idx) = {
            let mut owner = resources.owner.lock().await;
            let driver = owner
                .as_mut()
                .ok_or_else(|| io::Error::other("native hot channel owner absent"))?;
            let pid = driver.authorities().first().map(|a| a.player().player_id);
            let idx = driver
                .redirect_hot_channel_select(&mut send, first.body(), 43)
                .await?;
            (pid, idx)
        };
        if let (Some(live), Some(pid)) = (&live, moved_player) {
            live.hub.evict_primary_for_channel_move(pid).await;
        }
        let _ = resources.events.try_send(serde_json::json!({
            "event": "native_tls_channel_switched",
            "sub_idx": target_idx,
            "via": "stream5",
            "stream_id": id,
        }));
        let mut extra = [0u8; 1];
        let _ = tokio::time::timeout(Duration::from_secs(3), recv.read(&mut extra)).await;
        return Ok(());
    }
    if first.opcode == 65 {
        if !resources.player_full_game_mode
            && kr_wire::kr00967::f4_shop_mypage::ChannelMovePre65::decode(first.body()).is_err()
        {
            return Err(native_failure(
                io::Error::other("native channel move pre65 shape"),
                "native_first_opcode",
                Some(65),
                None,
            ));
        }
        let ack_body = kr_wire::kr00967::f4_shop_mypage::ChannelMovePreAck63 { ok: true }
            .encode()
            .map_err(io::Error::other)?;
        let ack_frame = kr_wire::kr00967::encode(63, &ack_body, 43).map_err(io::Error::other)?;
        tokio::time::timeout(Duration::from_secs(2), send.write_all(&ack_frame))
            .await
            .map_err(|_| io::Error::other("native channel move ack63 deadline"))?
            .map_err(io::Error::other)?;
        let _ = resources.events.try_send(serde_json::json!({
            "event": "native_tls_channel_move_pre65_acked",
            "stream_id": id,
        }));
        loop {
            match tokio::time::timeout(
                Duration::from_secs(15),
                native::read(&mut recv, &mut sequence),
            )
            .await
            {
                Err(_) => return Ok(()),
                Ok(Err(error))
                    if matches!(
                        error.kind(),
                        io::ErrorKind::UnexpectedEof
                            | io::ErrorKind::ConnectionReset
                            | io::ErrorKind::NotConnected
                    ) =>
                {
                    return Ok(());
                }
                Ok(Err(error)) => {
                    return Err(native_failure(error, "native_frame_read", Some(65), None));
                }
                Ok(Ok(next_input)) if next_input.opcode == 66 => {
                    continue;
                }
                Ok(Ok(next_input)) if next_input.opcode == 5 && next_input.payload_len() == 9 => {
                    resources.lobby.lock().await.take();
                    if let Some(bm) = &resources.bot_manager {
                        let bm = bm.clone();
                        tokio::spawn(async move {
                            bm.sweep_humanless_rooms().await;
                        });
                    }
                    let (moved_player, target_idx) = {
                        let mut owner = resources.owner.lock().await;
                        let driver = owner
                            .as_mut()
                            .ok_or_else(|| io::Error::other("native hot channel owner absent"))?;
                        let pid = driver.authorities().first().map(|a| a.player().player_id);
                        let idx = driver
                            .redirect_hot_channel_select(&mut send, next_input.body(), 46)
                            .await?;
                        (pid, idx)
                    };
                    if let (Some(live), Some(pid)) = (&live, moved_player) {
                        live.hub.evict_primary_for_channel_move(pid).await;
                    }
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_channel_switched",
                        "sub_idx": target_idx,
                        "via": "pre65_5",
                        "stream_id": id,
                    }));
                    let mut extra = [0u8; 1];
                    let _ =
                        tokio::time::timeout(Duration::from_secs(3), recv.read(&mut extra)).await;
                    return Ok(());
                }
                Ok(Ok(next_input)) if next_input.opcode == 6 => {
                    resources.lobby.lock().await.take();
                    if let Some(bm) = &resources.bot_manager {
                        let bm = bm.clone();
                        tokio::spawn(async move {
                            bm.sweep_humanless_rooms().await;
                        });
                    }
                    let moved_player = {
                        let mut owner_guard = resources.owner.lock().await;
                        if let Some(driver) = owner_guard.as_mut() {
                            let pid = driver.authorities().first().map(|a| a.player().player_id);
                            if resources.player_full_game_mode {
                                let target_idx =
                                    driver.prepare_hot_channel_rebind(next_input.body())?;
                                let _ = resources.events.try_send(serde_json::json!({
                                    "event": "native_tls_channel_switched",
                                    "sub_idx": target_idx,
                                    "via": "pre65",
                                    "stream_id": id,
                                }));
                            } else {
                                let _ = driver.prepare_hot_channel_rebind(next_input.body());
                            }
                            pid
                        } else {
                            None
                        }
                    };
                    if let (Some(live), Some(pid)) = (&live, moved_player) {
                        live.hub.evict_primary_for_channel_move(pid).await;
                    }
                    first = next_input;
                    pre65_rebind = resources.player_full_game_mode;
                    break;
                }
                Ok(Ok(_)) if resources.player_full_game_mode => continue,
                Ok(Ok(_)) => return Ok(()),
            }
        }
    }
    let mut lane = match first.opcode {
        1 | 62 => Lane::login(id)?,
        6 if pre65_rebind => Lane::channel_after_pre65(id)?,
        6 => Lane::channel(id)?,
        66 => return Ok(()),
        _ => {
            return Err(native_failure(
                io::Error::other("native first opcode"),
                "native_first_opcode",
                Some(first.opcode),
                None,
            ));
        }
    };
    let mut pending = Some(first);
    let mut map_requests = 0u32;
    let mut last_lobby_table238_sent: Option<Instant> = None;
    let mut f4_lobby_585_count = 0u32;
    let mut f4_shop_573_count = 0u32;
    let mut f4_shop_20_count = 0u8;
    let mut f4_mypage_69_count = 0u8;
    let mut f4_ui_request_count = 0u32;
    let mut f4_sys_item_51_sent = false;
    let mut f4_shop_exit_pending_return = false;
    let mut room_character_change = false;
    let mut profile_exit = ProfileExit::default();
    let mut profile_items = None;
    let mut awaiting_preview_reset = false;
    let mut session_map_bookmarks: Vec<String> = Vec::new();
    let mut stage_exit_103_sent = false;
    let mut room = room::State::default();
    let mut primary: Option<live_fullgame::Primary> = None;
    let mut lobby_fishing = crate::plaza_fishing::PlazaFishingState::default();
    let mut clock = tokio::time::interval(Duration::from_millis(100));
    let mut last = (None, None);
    let result = async {
        loop {
            let input = if let Some(input) = pending.take() {
                input
            } else {
                // Retain this read future across ticks so fragmented native
                // headers are never lost by cancellation and a fresh read.
                let probe = resources.enable_b4_live_probe;
                let full_game = resources.player_full_game_mode;
                let player_mode = full_game && lane.in_lobby();
                let live_limits = live.as_ref().filter(|_| lane.in_lobby());
                let read = native::read_with_payload_limit(&mut recv, &mut sequence, move |opcode| {
                    if let Some(limit) = live_limits.and_then(|live| live.hub.body_limit(opcode)) {
                        Some(limit)
                    } else if probe {
                        B4ProbeFamily::for_opcode(opcode)
                            .map(B4ProbeFamily::body_limit)
                            .or(player_mode.then_some(4096))
                    } else if player_mode || (full_game && matches!(opcode, 691 | 692)) {
                        Some(if opcode == 268 { 65_536 } else { 4096 })
                    } else {
                        None
                    }
                });
                tokio::pin!(read);
                loop {
                    tokio::select! {
                        input = &mut read => {
                            match input {
                                Err(e) if lane.is_closing_after_channel_move()
                                    && matches!(
                                        e.kind(),
                                        io::ErrorKind::UnexpectedEof
                                            | io::ErrorKind::ConnectionReset
                                            | io::ErrorKind::NotConnected
                                    ) =>
                                {
                                    return Ok(());
                                }
                                Err(e) if e.kind() == io::ErrorKind::NotConnected
                                    && transport.close_reason().as_ref().is_some_and(peer_closed_normally) =>
                                {
                                    // Own the normal close at the connection level. Do
                                    // not mark the DB roster stale here while its health
                                    // poll can still be running.
                                    return Ok(());
                                }
                                result => break result.map_err(|e|
                                    native_failure(e, "native_frame_read", None, None))?,
                            }
                        }
                        _ = clock.tick(), if lane.in_lobby() => {
                            let mut owner = resources.owner.lock().await;
                            let driver = owner.as_mut().ok_or_else(|| io::Error::other("native owner absent"))?;
                            room.poll(driver, &mut lane, &mut send, &resources, id).await
                                .map_err(|error| room_poll_stream(error, id))?;
                            if lobby_fishing.is_active() {
                                for (op, body) in lobby_fishing.poll_timer(Instant::now())? {
                                    driver.lobby_reply(&mut lane, &mut send, op, &body).await?;
                                    if op == kr_wire::kr00967::f2_special::FISHING_EVT_OPCODE
                                        && body.len() == 5
                                    {
                                        let _ = resources.events.try_send(serde_json::json!({
                                            "event": "native_tls_plaza_fishing_bite_651",
                                            "stream_id": id,
                                        }));
                                    }
                                }
                            }
                        }
                        delivery = async { primary.as_mut().expect("registered primary").recv().await }, if primary.is_some() => {
                            let delivery = delivery?;
                            let mut owner = resources.owner.lock().await;
                            let driver = owner.as_mut().ok_or_else(|| io::Error::other("native owner absent"))?;
                            live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery).await?;
                            primary.as_mut().expect("registered primary").sent(&delivery);
                        }
                    }
                }
            };
            let subtype = if input.opcode == 127 {
                input.body().get(..1).and_then(|body|
                    kr_wire::read_uint(body, kr_wire::Width::U8).ok()).map(|v| v as u8)
            } else {
                None
            };
            last = (Some(input.opcode), subtype);
            charge_bytes(&resources, &input, lane.in_lobby())?;
            let mut owner = resources.owner.lock().await;
            if matches!(input.opcode, 1 | 62)
                && owner
                    .as_ref()
                    .is_none_or(|d| !d.has_roster() && d.login_connection() != id)
            {
                *owner = Some(Driver::new(
                    LocalSession::new(resources.client.clone(), id)
                        .map_err(|_| io::Error::other("native owner creation"))?
                        .with_guest_name(guest_name.clone())
                        .with_unlock_all_state(resources.unlock_all_state.clone()),
                    resources.templates.clone(),
                )?);
            }
            let driver = owner
                .as_mut()
                .ok_or_else(|| io::Error::other("native owner absent"))?;
            let opcode = input.opcode;
            // In-room character selection (92) can bracket a transient 512
            // removal. Keep dispatching it, but do not erase MyPage gear.
            if opcode == 771 {
                profile_items = None;
            } else if opcode == 770 && matches!(profile_exit, ProfileExit::Equipment) {
                profile_items = profile_items_770(input.body());
            }
            let profile_refresh = profile_exit.observe(opcode);
            let mode = if opcode == 512 {
                input.body().get(..1).and_then(|b| kr_wire::read_uint(b, kr_wire::Width::U8).ok())
            } else {
                None
            };
            // The next MyPage open can report the inverse of the preview,
            // even though the new 224 already shows the committed equipment.
            let profile_switch = profile_refresh && !room.in_room() && mode == Some(3);
            let character_refresh = if room.in_room() {
                awaiting_preview_reset = false;
                opcode == 512 && room_character_change
            } else if opcode == 512 {
                let reset = awaiting_preview_reset && mode == Some(9);
                awaiting_preview_reset = profile_switch;
                reset
            } else {
                false
            };
            if opcode != 15 {
                room_character_change = opcode == 92 && room.in_room();
            }
            if lane.is_closing_after_channel_move() && resources.player_full_game_mode {
                continue;
            }
            if opcode == 44
                && room::f2_special::consume_lua_trigger_44(input.body(), &resources).is_ok()
            {
                driver.inspect().await?;
                continue;
            }
            if opcode == 5
                && resources.player_full_game_mode
                && lane.in_lobby()
                && !room.in_room()
                && input.payload_len() == 9
            {
                let moved_player = driver.authorities().first().map(|a| a.player().player_id);
                if let Some(p) = primary.take() {
                    p.close().await;
                }
                if let (Some(live), Some(pid)) = (&live, moved_player) {
                    live.hub.evict_primary_for_channel_move(pid).await;
                }
                *resources.lobby.lock().await = None;
                let target_idx = driver
                    .switch_channel_from_lobby(&mut lane, &mut send, input.body())
                    .await?;
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_channel_switched",
                    "sub_idx": target_idx,
                    "stream_id": id,
                }));
                continue;
            }
            if resources.player_full_game_mode
                && lane.in_lobby()
                && !room.in_room()
                && matches!(
                    opcode,
                    12 | 65 | 66 | 647 | 648 | 650 | 652 | 653 | 654 | 655 | 664
                )
            {
                driver.inspect().await?;
                if opcode == 12 {
                    let is_leave_move = input
                        .body()
                        .get(..4)
                        .and_then(|b| kr_wire::read_uint(b, kr_wire::Width::U32).ok())
                        == Some(2);
                    if !is_leave_move
                        && let Some(lobby_tmpl) = resources.templates.lobby.as_ref()
                    {
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                14,
                                &lobby_tmpl.channel_list.clone(),
                            )
                            .await?;
                        if let Ok(status16) =
                            kr_wire::kr00967::f2_special::encode_channel_status16(5, 2)
                        {
                            driver.lobby_reply(&mut lane, &mut send, 16, &status16).await?;
                        }
                    }
                    // Unblock `0x12D8820` (`[0x54EAE0() + 0x4E] = 1` via `S->C 273`) at the head of
                    // `[CChannelMgr + 0x14C]` and set `[CPlayerMgr + ack_684] = 1` (`S->C 684`) so
                    // `0x12D2E40` -> `0xD4DF30` immediately sends `C->S 5` on this lobby stream!
                    if let Ok(sync273) = kr_wire::kr00967::f2_special::encode_lobby_quest_sync273()
                    {
                        driver.lobby_reply(&mut lane, &mut send, 273, &sync273).await?;
                    }
                    driver.lobby_reply(&mut lane, &mut send, 684, &[]).await?;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_channel_move_12_replied",
                        "stream_id": id,
                        "is_leave_move": is_leave_move,
                    }));
                    continue;
                }
                if opcode == 65 {
                    let ack_body =
                        kr_wire::write_uint(1, kr_wire::Width::U8).map_err(io::Error::other)?;
                    driver.lobby_reply(&mut lane, &mut send, 63, &ack_body).await?;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_channel_move_65_acked",
                        "stream_id": id,
                    }));
                    continue;
                }
                if matches!(opcode, 66 | 650 | 652 | 653 | 654 | 655) {
                    continue;
                }
                if opcode == 648 {
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_lobby_square_loaded",
                        "stream_id": id,
                    }));
                    continue;
                }
                if opcode == 647 {
                    if driver.selected_channel_idx() == 1
                        && let Some(auth) = driver.authorities().first()
                    {
                        let player = auth.player();
                        let name_bytes =
                            kr_wire::kr00967::text949x::encode_name(&player.display_name)
                                .unwrap_or_else(|_| b"Player1".to_vec());
                        let profile =
                            kr_wire::kr00967::PlazaBlob::from_user_simple_info(&name_bytes, 1)?;
                        let actor = kr_wire::kr00967::PlazaActor {
                            square_slot: 1,
                            player_id: player.wire_id,
                            profile,
                            character: 0,
                            character_variant: 0,
                            x: 820,
                            y: 340,
                            actor_state: 0,
                            accessories: kr_wire::kr00967::SlotAccessoryPacket::default(),
                            extra: kr_wire::kr00967::PlazaBlob::from_inner(&[0])?,
                            lookup_key: u64::from(player.wire_id),
                            extensions: Vec::new(),
                        };
                        let actors_body = kr_wire::kr00967::PlazaActors(vec![actor]).encode()?;
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::PlazaActors::OPCODE,
                                &actors_body,
                            )
                            .await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_lobby_square_actors_496_sent",
                            "stream_id": id,
                        }));
                        if let Ok(sync273) =
                            kr_wire::kr00967::f2_special::encode_lobby_quest_sync273()
                        {
                            driver.lobby_reply(&mut lane, &mut send, 273, &sync273).await?;
                        }
                    } else {
                        let stage_20 = kr_wire::kr00967::PlazaStage::Square.encode()?;
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::PlazaStage::OPCODE,
                                &stage_20,
                            )
                            .await?;
                        let defaults78 =
                            kr_wire::write_uint(0, kr_wire::Width::U32).map_err(io::Error::other)?;
                        driver.lobby_reply(&mut lane, &mut send, 78, &defaults78).await?;
                    }
                    continue;
                }
                if opcode == 664 {
                    let outcome = lobby_fishing.on_request_664(input.body(), Instant::now())?;
                    for (op, body) in &outcome.replies {
                        driver.lobby_reply(&mut lane, &mut send, *op, body).await?;
                    }
                    if outcome.fish_caught
                        && let Some(auth) = driver.authorities().first()
                    {
                        credit_system_lucci_reward(
                            &resources,
                            auth.player().player_id,
                            outcome.lucci_earned,
                            "plaza_fishing_catch",
                        )
                        .await?;
                        emit_lucci_135(driver, &mut lane, &mut send, &resources, "plaza_fishing")
                            .await?;
                    }
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_plaza_fishing_664",
                        "fish_caught": outcome.fish_caught,
                        "lucci_earned": outcome.lucci_earned,
                        "stream_id": id,
                    }));
                    continue;
                }
            }
            if let Some(live) = &live
                && lane.in_lobby()
                && matches!(opcode, 81 | 82)
                && let Some(owner) = driver.authorities().first()
            {
                live.hub.check_room_selection(owner.player().player_id).await?;
            }
            if let Some(live) = &live
                && lane.in_lobby()
                && !room.in_room()
                && opcode == 18
                && driver.authorities().len() == 1
                && live.hub.is_plaza_chat_shortcut(input.body())
            {
                live.take_frame_with_mode(resources.player_full_game_mode)?;
                driver.inspect().await?;
                let owner = driver
                    .authorities()
                    .first()
                    .ok_or_else(|| io::Error::other("native full-game owner absent"))?
                    .clone();
                for delivery in live
                    .hub
                    .enter_plaza_shortcut(owner, primary.as_ref())
                    .await?
                {
                    live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery).await?;
                }
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_c4_plaza_shortcut",
                    "stream_id": id,
                }));
                continue;
            }
            if let Some(live) = &live
                && resources.player_full_game_mode
                && lane.in_lobby()
                && (!room.in_room() || room.in_waiting_room())
                && opcode == 18
                && let Some(synth_input) = live.hub.f6_chat_shortcut_input(input.body())
            {
                live.take_frame_with_mode(true)?;
                driver.inspect().await?;
                let owner = driver
                    .authorities()
                    .first()
                    .ok_or_else(|| io::Error::other("native full-game owner absent"))?
                    .clone();
                let deliveries = live
                    .hub
                    .dispatch(
                        live_fullgame::Family::F6,
                        owner,
                        primary.as_ref(),
                        synth_input?,
                        &resources,
                    )
                    .await?;
                for delivery in deliveries {
                    live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery).await?;
                }
                continue;
            }
            if room.packet(&input, driver, &mut lane, &mut send, &resources, id).await.map_err(|e|
                native_failure(e, "room_request", last.0, last.1))? {
                continue;
            }
            if opcode == kr_wire::kr00967::f4_shop_mypage::BOMB_CHANGE_C2S
                && resources.allow_f4_shop_521_746
                && lane.in_lobby() && (!room.in_room() || room.in_waiting_room())
                && let Ok(change) = kr_wire::kr00967::f4_shop_mypage::BombChange::decode(input.body())
            {
                driver.inspect().await?;
                // MyPage inventory 224 currently projects only the primary authority.
                if change.local == 0 && let Some(owner) = driver.authorities().first() {
                    let player_id = owner.player().player_id;
                    let persisted = persist_bomb_change(player_id, &resources, change).await;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event":"native_tls_f4_bomb_registration", "player_id":player_id,
                        "slot":change.slot, "sys_item_id":change.item, "equip":change.equip,
                        "persisted":persisted
                    }));
                }
                continue;
            }
            if let Some(live) = &live
                && let Some(family) = live.hub.family_for_input(&input)
            {
                live.take_frame_with_mode(resources.player_full_game_mode)?;
                let allowed = match family {
                    live_fullgame::Family::Plaza => lane.in_lobby() && !room.in_room(),
                    _ => lane.in_lobby() && (!room.in_room() || room.in_waiting_room()),
                };
                if !allowed {
                    if resources.player_full_game_mode {
                        driver.inspect().await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_live_fullgame_soft_rejected",
                            "opcode": opcode,
                            "reason": "outside_lobby",
                        }));
                        continue;
                    }
                    return Err(io::Error::other("native full-game request outside lobby"));
                }
                driver.inspect().await?;
                if opcode == 594 {
                    maybe_emit_f4_sys_item_51(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        &mut f4_sys_item_51_sent,
                    )
                    .await?;
                }
                let owner = driver.authorities().first()
                    .ok_or_else(|| io::Error::other("native full-game owner absent"))?.clone();
                let in_room = room.in_room();
                let in_waiting_room = room.in_waiting_room();
                let req_subtype = input.subtype();
                let owner_player_id = owner.player().player_id;
                let equip_512_body = (opcode == 512 && !character_refresh).then(|| input.body().to_vec());
                match live
                    .hub
                    .dispatch(family, owner, primary.as_ref(), input, &resources)
                    .await
                {
                    Ok(deliveries) => {
                        for delivery in deliveries {
                            live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery).await?;
                            if let Some(primary) = &mut primary {
                                primary.sent(&delivery);
                            }
                        }
                        if opcode == 268
                            && req_subtype == 6
                            && in_waiting_room
                            && let Ok(res) =
                                live.hub
                                    .resolve_custom_map_for_room(owner_player_id, None, None)
                        {
                            let _ = room.select_loaded_custom_map(&res);
                        }
                        if let Some(body512) = equip_512_body.as_deref()
                            && let Some((sys_item_id, item_key, slot_idx, equip_flag, persisted)) =
                                persist_f4_changes(
                                    owner_player_id,
                                    &resources,
                                    body512,
                                    profile_switch.then_some(profile_items.as_deref().unwrap_or_default()),
                                )
                                .await
                        {
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_f4_equip_770_persisted",
                                "opcode": 512,
                                "player_id": owner_player_id,
                                "sys_item_id": sys_item_id,
                                "item_key": item_key,
                                "slot_idx": slot_idx,
                                "equip_flag": equip_flag,
                                "persisted": persisted,
                            }));
                        }
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_live_fullgame_dispatched",
                            "opcode": opcode,
                            "subtype": req_subtype,
                            "in_room": in_room,
                        }));
                    }
                    Err(error) if resources.player_full_game_mode => {
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_live_fullgame_soft_rejected",
                            "opcode": opcode,
                            "reason": error.to_string(),
                        }));
                    }
                    Err(error) => return Err(error),
                }
                continue;
            }
            if opcode == 79
                && let Some(primary) = &mut primary
                && primary.acknowledge_exit_notice(input.body())
            {
                driver.inspect().await?;
                continue;
            }
            if opcode == 86
                && let Some(primary) = &mut primary
                && primary.acknowledge_return(input.body())
            {
                let catalog = resources
                    .lobby
                    .lock()
                    .await
                    .as_mut()
                    .ok_or_else(|| io::Error::other("native lobby absent on Plaza return"))?
                    .catalog()?;
                driver.reply_lobby_ready(&mut lane, &mut send).await?;
                for (opcode, body) in &catalog.packets {
                    driver.lobby_reply(&mut lane, &mut send, *opcode, body).await?;
                }
                room.set_catalog(&catalog);
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_c4_plaza_returned",
                    "stream_id": id,
                }));
                continue;
            }
            if opcode == 86
                && input.body().is_empty()
                && lane.in_lobby()
                && !room.in_room()
                && (resources.allow_f4_shop_521_746 || resources.player_full_game_mode)
            {
                for auth in driver.authorities() {
                    auth.authorize_activity()
                        .await
                        .map_err(Driver::authority_error)?;
                }
                let mut lobby_guard = resources.lobby.lock().await;
                let lobby_ref = lobby_guard
                    .as_mut()
                    .ok_or_else(|| io::Error::other("native lobby absent on stage return"))?;
                let catalog = lobby_ref.catalog()?;
                let lobby_users = lobby_ref.lobby_users()?;
                drop(lobby_guard);
                if f4_shop_exit_pending_return {
                    f4_shop_exit_pending_return = false;
                    driver.reply_lobby_ready(&mut lane, &mut send).await?;
                    let exit_ack = encode_f4_shop_exit_258(&resources)?;
                    driver
                        .lobby_reply(
                            &mut lane,
                            &mut send,
                            kr_wire::kr00967::f4_shop_mypage::SHOP_EXIT_ACK_S2C_OPCODE,
                            &exit_ack,
                        )
                        .await?;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f4_shop_exit_258_emitted",
                        "ack_258_bytes": exit_ack.len(),
                        "via": "stage_return_86",
                    }));
                } else if stage_exit_103_sent {
                    // `CLobbyStage` (`Stage 11`) emits a single `C->S 86(0B)` handshake upon
                    // finishing construction after `S->C 103(11)`; complete Lobby readiness
                    // without re-sending `S->C 103(11)` so `Stage 11` does not recreate in a loop.
                    stage_exit_103_sent = false;
                    driver.reply_lobby_ready(&mut lane, &mut send).await?;
                } else {
                    // Direct `C->S 86` (`0B`) while `in_room == false` (e.g. exiting
                    // `CCustomMapStage` `Stage 23` Map Editor via `THOÁT` @ `0x111E2DF`):
                    // emit `S->C 103(11)` (`0x111E460 -> SetStage(11)`) once, then await
                    // `Stage 11`'s arrival `86` above.
                    stage_exit_103_sent = true;
                    let stage_103 = kr_wire::write_uint(11, kr_wire::Width::U16)
                        .map_err(io::Error::other)?;
                    driver.lobby_reply(&mut lane, &mut send, 103, &stage_103).await?;
                    driver.reply_lobby_ready(&mut lane, &mut send).await?;
                }
                for (opcode, body) in &catalog.packets {
                    driver.lobby_reply(&mut lane, &mut send, *opcode, body).await?;
                }
                emit_lucci_135(driver, &mut lane, &mut send, &resources, "stage_return").await?;
                if resources.enable_b4_live_probe {
                    let users = emit_b4_lobby_user_list_69(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        &lobby_users,
                    )
                    .await?;
                    room.set_last_lobby_users(users);
                }
                room.set_catalog(&catalog);
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_f4_stage_returned_to_lobby",
                    "stream_id": id,
                }));
                continue;
            }
            if resources.enable_b4_live_probe
                && matches!(
                    B4ProbeFamily::for_opcode(opcode),
                    Some(B4ProbeFamily::F6 | B4ProbeFamily::F7)
                )
                && observe_b4_live_probe(
                    &resources,
                    opcode,
                    input.mode(),
                    input.subtype(),
                    input.body(),
                )?
            {
                if matches!(B4ProbeFamily::for_opcode(opcode), Some(B4ProbeFamily::F7))
                    && lane.in_lobby()
                    && let Some((reply_sub, reply_body)) = CustomMapSyncRoom::empty_list_reply_for_probe(
                        opcode,
                        input.mode(),
                        input.subtype(),
                        input.body(),
                    )?
                {
                    let reply_opcode = kr_wire::kr00967::custom_map::S2C_CUSTOM_MAP_OPCODE;
                    driver
                        .lobby_object_reply(&mut lane, &mut send, reply_opcode, reply_sub, &reply_body)
                        .await?;
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_b4_f7_replied",
                        "opcode": reply_opcode,
                        "subtype": reply_sub,
                        "bytes": reply_body.len(),
                    }));
                }
                continue;
            }
            if resources.enable_b4_live_probe
                && matches!(B4ProbeFamily::for_opcode(opcode), Some(B4ProbeFamily::F5))
            {
                let _ = observe_b4_live_probe(
                    &resources,
                    opcode,
                    input.mode(),
                    input.subtype(),
                    input.body(),
                );
                continue;
            }
            if resources.emit_f4_profile_23 && lane.in_lobby() {
                if opcode == 585 {
                    if !kr_wire::kr00967::zero585_setup(input.body()).unwrap_or(false) {
                        return Err(io::Error::other("native F4 lobby 585 shape"));
                    }
                    if !resources.player_full_game_mode && f4_lobby_585_count >= 8 {
                        return Err(io::Error::other("native F4 lobby 585 budget"));
                    }
                    f4_lobby_585_count = f4_lobby_585_count.saturating_add(1);
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f4_lobby_585_ignored",
                        "count": f4_lobby_585_count,
                    }));
                    continue;
                }
                if opcode == 573 {
                    if input.payload_len() != 1 {
                        return Err(io::Error::other("native F4 shop 573 shape"));
                    }
                    if !resources.player_full_game_mode && f4_shop_573_count >= 8 {
                        return Err(io::Error::other("native F4 shop 573 budget"));
                    }
                    f4_shop_573_count = f4_shop_573_count.saturating_add(1);
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f4_shop_573_received",
                        "bytes": input.payload_len(),
                    }));
                    let ack = kr_wire::write_uint(1, kr_wire::Width::U8)
                        .map_err(|e| io::Error::other(format!("f4 shop 297 encode: {e}")))?;
                    driver.lobby_reply(&mut lane, &mut send, 297, &ack).await?;
                    continue;
                }
                if resources.emit_f4_shop_20_reply && opcode == 109 {
                    if (resources.allow_f4_shop_521_746 || resources.player_full_game_mode)
                        && kr_wire::kr00967::f4_shop_mypage::decode_shop109_flag(input.body())
                            .is_ok_and(|flag| flag == 0)
                    {
                        driver.inspect().await?;
                        // Reset CShopEnterMgr+0x10 = 1 while CShopStageNew (which inherits
                        // CCommonStage::OnPacket at 0xD68C90) is active, then instruct
                        // CShopStageNew::OnStageChange103 (0x1076820) to transition back to
                        // CLobbyStage (11) or CPrepareStage (12).
                        let exit_ack = encode_f4_shop_exit_258(&resources)?;
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::f4_shop_mypage::SHOP_EXIT_ACK_S2C_OPCODE,
                                &exit_ack,
                            )
                            .await?;
                        let target_stage: u16 = if room.in_room() { 12 } else { 11 };
                        let stage_103 = kr_wire::write_uint(target_stage.into(), kr_wire::Width::U16)
                            .map_err(io::Error::other)?;
                        driver.lobby_reply(&mut lane, &mut send, 103, &stage_103).await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f4_shop_109_exit_observed",
                            "bytes": input.payload_len(),
                            "target_stage": target_stage,
                        }));
                        if !room.in_room() {
                            f4_shop_exit_pending_return = true;
                        } else {
                            emit_lucci_135(driver, &mut lane, &mut send, &resources, "shop_exit")
                                .await?;
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_f4_shop_exit_258_emitted",
                                "ack_258_bytes": exit_ack.len(),
                                "via": "room_direct",
                            }));
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_f4_stage_returned_to_lobby",
                                "stream_id": id,
                                "in_room": true,
                            }));
                        }
                        continue;
                    }
                    f4_shop_20_count = validate_f4_shop20_request_with_mode(
                        input.body(),
                        f4_shop_20_count,
                        resources.player_full_game_mode,
                    )?;
                    maybe_emit_f4_sys_item_51(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        &mut f4_sys_item_51_sent,
                    )
                    .await?;
                    if resources.allow_f4_shop_521_746 {
                        emit_f4_shop_profile_23(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            "shop_enter",
                        )
                        .await?;
                        let unix_secs = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map_or(1_735_689_600, |duration| duration.as_secs());
                        let time_payload =
                            kr_wire::kr00967::f4_shop_mypage::encode_server_time_564(
                                kr_wire::kr00967::f4_shop_mypage::WireSystemTime::from_unix_secs(
                                    unix_secs,
                                ),
                            )?;
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::f4_shop_mypage::SHOP_SERVER_TIME_S2C_OPCODE,
                                &time_payload,
                            )
                            .await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f4_shop_564_emitted",
                            "bytes": time_payload.len(),
                            "count": f4_shop_20_count,
                        }));
                    }
                    let remain_lucci = current_account_lucci(driver, &resources).await;
                    let payload = if resources.allow_f4_shop_521_746 {
                        if let Some(cat) = &resources.shop_ssi1_catalog {
                            catalog_ready_f4_shop20_payload_with(
                                remain_lucci,
                                cat.stringtable_checksum().unwrap_or(0),
                                cat.packagemap_checksum().unwrap_or(
                                    kr_wire::kr00967::f4_shop_mypage::KR00967_PACKAGEMAP_STREAM_CHECKSUM,
                                ),
                                &cat.fxstock_checksums(),
                            )?
                        } else {
                            let loc = fallback_shop_locale(&resources);
                            catalog_ready_f4_shop20_payload_with(
                                remain_lucci,
                                0,
                                kr_wire::kr00967::f4_shop_mypage::KR00967_PACKAGEMAP_STREAM_CHECKSUM,
                                loc.fxstock_checksums(),
                            )?
                        }
                    } else {
                        minimal_f4_shop20_payload(remain_lucci)?
                    };
                    driver
                        .lobby_reply(
                            &mut lane,
                            &mut send,
                            kr_wire::kr00967::f4_shop_mypage::Stage20::OPCODE,
                            &payload,
                        )
                        .await?;
                    if resources.allow_f4_shop_521_746 {
                        emit_cash_18(driver, &mut lane, &mut send, &resources, "shop_enter_20")
                            .await?;
                    }
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f4_shop_20_emitted",
                        "bytes": payload.len(),
                        "count": f4_shop_20_count,
                    }));
                    continue;
                }
                if (resources.emit_f4_shop_20_reply || resources.player_full_game_mode)
                    && opcode == 69
                {
                    f4_mypage_69_count = validate_f4_mypage69_request_with_mode(
                        input.body(),
                        f4_mypage_69_count,
                        resources.player_full_game_mode,
                    )?;
                    let req = kr_wire::kr00967::f4_shop_mypage::MyPageSelect69::decode(
                        input.body(),
                    )
                    .map_err(|_| io::Error::other("native F4 MyPage 69 shape"))?;
                    if !req.is_own {
                        driver.inspect().await?;
                        emit_peer_user_profile_response(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &mut f4_sys_item_51_sent,
                            &req.name,
                            false,
                        )
                        .await?;
                        continue;
                    }
                    if resources.enable_b4_live_probe && !room.in_room() {
                        let lobby_users = {
                            let mut lobby = resources.lobby.lock().await;
                            match lobby.as_mut() {
                                Some(lobby_ref) => lobby_ref.lobby_users().unwrap_or_default(),
                                None => Vec::new(),
                            }
                        };
                        let refreshed = emit_b4_lobby_user_list_69(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &lobby_users,
                        )
                        .await?;
                        room.set_last_lobby_users(refreshed);
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f4_mypage_69_emitted",
                            "bytes": 0,
                            "count": f4_mypage_69_count,
                        }));
                    } else {
                        let payload = minimal_f4_mypage69_payload()?;
                        // p352 proved S->C 69 feeds 0xD2F670 and does not by itself open CMyPageDialog.
                        driver.lobby_reply(&mut lane, &mut send, 69, &payload).await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f4_mypage_69_emitted",
                            "bytes": payload.len(),
                            "count": f4_mypage_69_count,
                        }));
                    }
                    if resources.allow_f4_shop_521_746 {
                        maybe_emit_f4_sys_item_51(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &mut f4_sys_item_51_sent,
                        )
                        .await?;
                        emit_f4_shop_profile_23(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            "mypage_enter",
                        )
                        .await?;
                        sync_f4_owned_inventory_313(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            "mypage_enter",
                        )
                        .await?;
                        if let Some(owner) = driver.authorities().first().cloned() {
                            for (pet_op, pet_body) in
                                build_mypage_pet_sync_packets(&owner, &resources).await?
                            {
                                driver
                                    .lobby_reply(&mut lane, &mut send, pet_op, &pet_body)
                                    .await?;
                            }
                            for (t_op, t_body) in
                                build_mypage_title_sync_packets(&owner, &resources).await?
                            {
                                driver
                                    .lobby_reply(&mut lane, &mut send, t_op, &t_body)
                                    .await?;
                            }
                        }
                        let info_payload = if let Some(owner) = driver.authorities().first() {
                            build_own_mypage_user_info_70_payload(
                                owner,
                                &resources,
                                req.local_index,
                                &req.name,
                            )
                            .await?
                        } else {
                            kr_wire::kr00967::f4_shop_mypage::encode_mypage_user_info_70(
                                req.local_index,
                                &req.name,
                            )?
                        };
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::f4_shop_mypage::MYPAGE_USER_INFO_S2C_OPCODE,
                                &info_payload,
                            )
                            .await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f4_mypage_70_emitted",
                            "bytes": info_payload.len(),
                            "count": f4_mypage_69_count,
                        }));
                        if let Some(live) = &live
                            && let Some(owner) = driver.authorities().first().cloned()
                            && let Some(status) = live.hub.couple_status_for_primary(owner).await?
                        {
                            live_fullgame::primary_write(driver, &mut lane, &mut send, &status)
                                .await?;
                        }
                    }
                    continue;
                }
                if resources.player_full_game_mode
                    && opcode == 201
                    && let Ok(req201) =
                        kr_wire::kr00967::f4_shop_mypage::MyPageProfile201::decode(input.body())
                {
                    driver.inspect().await?;
                    if req201.is_own {
                        emit_local_own291_refresh(driver, &mut lane, &mut send, &resources)
                            .await?;
                    } else {
                        emit_peer_user_profile_response(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &mut f4_sys_item_51_sent,
                            &req201.name,
                            true,
                        )
                        .await?;
                    }
                    continue;
                }
                if resources.player_full_game_mode && matches!(opcode, 574 | 580) {
                    driver.inspect().await?;
                    handle_cash_inventory_locker(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        opcode,
                        input.body(),
                    )
                    .await?;
                    continue;
                }
                if resources.allow_f4_shop_521_746 {
                    use kr_wire::kr00967::f4_shop_mypage::{
                        SHOP_CATEGORIES_S2C_OPCODE,
                        SHOP_PACKAGEMAP_S2C_OPCODE, SHOP_PRODUCT_S2C_OPCODE,
                        SHOP_STOCK_S2C_OPCODE, SHOP_STRINGTABLE_S2C_OPCODE,
                        encode_empty_shop_packagemap_65, encode_empty_shop_product_406,
                        encode_empty_shop_stock_64, encode_empty_shop_stringtable_231,
                        encode_shop_categories_675, encode_shop_packagemap_65,
                        encode_shop_product_406, encode_shop_stock_part_64,
                        encode_shop_stringtable_231,
                    };
                    let body = input.body();
                    let count = resources
                        .shop_probe_counts
                        .lock()
                        .map_err(|_| io::Error::other("native F4 shop probe budget unavailable"))?
                        .observe_with_mode(opcode, body, resources.player_full_game_mode)?;
                    if let Some(count) = count {
                        let cat = resources.shop_ssi1_catalog.as_deref();
                        let event = match opcode {
                            521 => {
                                if let Some(cat) = cat {
                                    let parts = cat.effective_fxstock_parts();
                                    let total_parts = u32::try_from(parts.len())
                                        .map_err(|_| io::Error::other("fxstock parts overflow"))?;
                                    let mut total_bytes = 0usize;
                                    let mut window_bytes = 0usize;
                                    for (idx, part) in parts.iter().enumerate() {
                                        let payload = encode_shop_stock_part_64(
                                            total_parts,
                                            idx as u32,
                                            &part.stream_bytes,
                                        )?;
                                        let frame_len = payload.len() + kr_wire::FRAME_OVERHEAD;
                                        // Pace within kr-prelogin's 128 KiB/s TrafficBudget window.
                                        if window_bytes > 0 && window_bytes + frame_len > 96 * 1024
                                        {
                                            tokio::time::sleep(Duration::from_millis(1050)).await;
                                            window_bytes = 0;
                                        }
                                        driver
                                            .lobby_reply(
                                                &mut lane,
                                                &mut send,
                                                SHOP_STOCK_S2C_OPCODE,
                                                &payload,
                                            )
                                            .await?;
                                        total_bytes = total_bytes.saturating_add(payload.len());
                                        window_bytes = window_bytes.saturating_add(frame_len);
                                    }
                                    serde_json::json!({
                                        "event": "native_tls_f4_shop_521_replied",
                                        "bytes": total_bytes,
                                        "parts": total_parts,
                                        "count": count,
                                    })
                                } else {
                                    let payload = encode_empty_shop_stock_64()?;
                                    driver
                                        .lobby_reply(
                                            &mut lane,
                                            &mut send,
                                            SHOP_STOCK_S2C_OPCODE,
                                            &payload,
                                        )
                                        .await?;
                                    serde_json::json!({
                                        "event": "native_tls_f4_shop_521_replied",
                                        "bytes": payload.len(),
                                        "count": count,
                                    })
                                }
                            }
                            501 | 523 | 581 => {
                                let (reply_opcode, payload, event_name) = match opcode {
                                    501 => (
                                        SHOP_PACKAGEMAP_S2C_OPCODE,
                                        match cat.and_then(|c| c.packagemap.as_ref()) {
                                            Some(s) => encode_shop_packagemap_65(&s.stream_bytes)?,
                                            None => encode_empty_shop_packagemap_65()?,
                                        },
                                        "native_tls_f4_shop_501_replied",
                                    ),
                                    523 => (
                                        SHOP_STRINGTABLE_S2C_OPCODE,
                                        match cat.and_then(|c| c.stringtable.as_ref()) {
                                            Some(s) => encode_shop_stringtable_231(&s.stream_bytes)?,
                                            None => encode_empty_shop_stringtable_231()?,
                                        },
                                        "native_tls_f4_shop_523_replied",
                                    ),
                                    581 => (
                                        SHOP_PRODUCT_S2C_OPCODE,
                                        match cat.and_then(|c| c.product.as_ref()) {
                                            Some(s) => encode_shop_product_406(&s.stream_bytes)?,
                                            None => encode_empty_shop_product_406()?,
                                        },
                                        "native_tls_f4_shop_581_replied",
                                    ),
                                    _ => unreachable!(),
                                };
                                driver
                                    .lobby_reply(&mut lane, &mut send, reply_opcode, &payload)
                                    .await?;
                                if opcode == 523 {
                                    let cat_payload = match cat
                                        .and_then(|c| c.shop_categories_675_wire())
                                    {
                                        Some(wire) => wire.to_vec(),
                                        None => encode_shop_categories_675(
                                            fallback_shop_locale(&resources).shop_categories(),
                                        )?,
                                    };
                                    driver
                                        .lobby_reply(
                                            &mut lane,
                                            &mut send,
                                            SHOP_CATEGORIES_S2C_OPCODE,
                                            &cat_payload,
                                        )
                                        .await?;
                                    serde_json::json!({
                                        "event": event_name,
                                        "bytes": payload.len(),
                                        "categories_bytes": cat_payload.len(),
                                        "count": count,
                                    })
                                } else {
                                    serde_json::json!({
                                        "event": event_name,
                                        "bytes": payload.len(),
                                        "count": count,
                                    })
                                }
                            }
                            744 => serde_json::json!({
                                "event": "native_tls_f4_shop_744_observed",
                                "bytes": body.len(),
                                "count": count,
                            }),
                            745 => serde_json::json!({
                                "event": "native_tls_f4_shop_745_observed",
                                "bytes": body.len(),
                                "count": count,
                            }),
                            505 => {
                                emit_cash_18(
                                    driver,
                                    &mut lane,
                                    &mut send,
                                    &resources,
                                    "shop_cash_505",
                                )
                                .await?;
                                serde_json::json!({
                                    "event": "native_tls_f4_shop_505_observed",
                                    "bytes": body.len(),
                                    "count": count,
                                })
                            }
                            746 => {
                                let payload = match cat.and_then(|c| c.shop_categories_675_wire()) {
                                    Some(wire) => wire.to_vec(),
                                    None => encode_shop_categories_675(
                                        fallback_shop_locale(&resources).shop_categories(),
                                    )?,
                                };
                                driver
                                    .lobby_reply(
                                        &mut lane,
                                        &mut send,
                                        SHOP_CATEGORIES_S2C_OPCODE,
                                        &payload,
                                    )
                                    .await?;
                                serde_json::json!({
                                    "event": "native_tls_f4_shop_746_replied",
                                    "reply_opcode": SHOP_CATEGORIES_S2C_OPCODE,
                                    "bytes": payload.len(),
                                    "count": count,
                                })
                            }
                            506 | 508 | 535 | 749 | 637 | 524 | 526 | 527 | 529 | 583 | 584 | 223
                            | 593 | 68 | 64 | 71 | 215 | 639 | 12 | 65 | 66 => {
                                if matches!(opcode, 506 | 535 | 749 | 524 | 526 | 527 | 583) {
                                    maybe_emit_f4_sys_item_51(
                                        driver,
                                        &mut lane,
                                        &mut send,
                                        &resources,
                                        &mut f4_sys_item_51_sent,
                                    )
                                    .await?;
                                }
                                if let Some(owner) = driver.authorities().first().cloned()
                                    && let Some((replies, ev)) = execute_wave2a_deep_f4_packet(
                                        &owner,
                                        &resources,
                                        opcode,
                                        body,
                                        count,
                                    )
                                    .await?
                                {
                                    for (reply_op, reply_body) in replies {
                                        driver
                                            .lobby_reply(
                                                &mut lane,
                                                &mut send,
                                                reply_op,
                                                &reply_body,
                                            )
                                            .await?;
                                    }
                                    ev
                                } else if opcode == 506 {
                                    handle_f4_shop_506(
                                        driver,
                                        &mut lane,
                                        &mut send,
                                        &resources,
                                        body,
                                        count,
                                    )
                                    .await?
                                } else {
                                    serde_json::json!({
                                        "event": "native_tls_f4_shop_followup_observed",
                                        "opcode": opcode,
                                        "bytes": body.len(),
                                        "count": count,
                                    })
                                }
                            }
                            512 => {
                                handle_f4_equip_512(driver, &resources, body, count).await?
                            }
                            770 => {
                                handle_f4_equip_770(driver, &resources, body, count).await?
                            }
                            574 | 580 => {
                                handle_cash_inventory_locker(
                                    driver,
                                    &mut lane,
                                    &mut send,
                                    &resources,
                                    opcode,
                                    body,
                                )
                                .await?;
                                serde_json::json!({
                                    "event": "native_tls_f4_cash_inventory_replied",
                                    "opcode": opcode,
                                    "bytes": body.len(),
                                    "count": count,
                                })
                            }
                            536 if resources.player_full_game_mode => {
                                if let Ok(target_name) =
                                    kr_wire::kr00967::f4_shop_mypage::decode_peer_status_query536(
                                        body,
                                    )
                                {
                                    emit_peer_avatar_253_for_name(
                                        driver,
                                        &mut lane,
                                        &mut send,
                                        &resources,
                                        &target_name,
                                    )
                                    .await?;
                                }
                                serde_json::json!({
                                    "event": "native_tls_f4_shop_followup_observed",
                                    "opcode": opcode,
                                    "bytes": body.len(),
                                    "count": count,
                                })
                            }
                            776 if resources.player_full_game_mode => {
                                let flags = {
                                    let mut guard = resources.shop_probe_counts.lock().map_err(
                                        |_| io::Error::other("native F4 shop probe budget unavailable"),
                                    )?;
                                    if let Ok((_user_name, parsed_flags)) =
                                        kr_wire::kr00967::f4_shop_mypage::decode_game_options_save_776(
                                            body,
                                        )
                                    {
                                        guard.game_option_flags = parsed_flags;
                                    } else if let Ok(v) = kr_wire::read_uint(body, kr_wire::Width::U32)
                                        && let Ok(parsed_flags) = u32::try_from(v)
                                    {
                                        guard.game_option_flags = parsed_flags;
                                    }
                                    guard.game_option_flags
                                };
                                serde_json::json!({
                                    "event": "native_tls_game_options_776_saved",
                                    "flags": flags,
                                    "bytes": body.len(),
                                    "count": count,
                                })
                            }
                            777 if resources.player_full_game_mode => {
                                let flags = resources
                                    .shop_probe_counts
                                    .lock()
                                    .map_err(|_| {
                                        io::Error::other("native F4 shop probe budget unavailable")
                                    })?
                                    .game_option_flags;
                                let reply =
                                    kr_wire::kr00967::f4_shop_mypage::encode_game_options_746(flags)?;
                                driver.lobby_reply(&mut lane, &mut send, 746, &reply).await?;
                                serde_json::json!({
                                    "event": "native_tls_game_options_746_emitted",
                                    "flags": flags,
                                    "count": count,
                                })
                            }
                            _ => serde_json::json!({
                                "event": "native_tls_f4_shop_followup_observed",
                                "opcode": opcode,
                                "bytes": body.len(),
                                "count": count,
                            }),
                        };
                        let _ = resources.events.try_send(event);
                        continue;
                    }
                }
                if matches!(opcode, 38 | 109 | 201 | 702 | 548 | 69) {
                    if input.payload_len() > 512 {
                        return Err(io::Error::other("native F4 UI request size"));
                    }
                    if !resources.player_full_game_mode && f4_ui_request_count >= 32 {
                        return Err(io::Error::other("native F4 UI request budget"));
                    }
                    f4_ui_request_count = f4_ui_request_count.saturating_add(1);
                    let _ = resources.events.try_send(serde_json::json!({
                        "event": "native_tls_f4_ui_request_observed",
                        "opcode": opcode,
                        "bytes": input.payload_len(),
                    }));
                    continue;
                }
            }
            if opcode == 528 {
                map_requests = map_requests.saturating_add(1);
                if input.payload_len() != 0 || (!resources.player_full_game_mode && map_requests > 16) {
                    return Err(io::Error::other("native map request shape/budget"));
                }
                if resources.player_full_game_mode {
                    let now = Instant::now();
                    if last_lobby_table238_sent.is_some_and(|prev| {
                        now.saturating_duration_since(prev) < Duration::from_secs(5)
                    }) {
                        continue;
                    }
                    last_lobby_table238_sent = Some(now);
                }
                let reply = resources
                    .lobby
                    .lock()
                    .await
                    .as_ref()
                    .ok_or_else(|| io::Error::other("native lobby admission absent"))?
                    .map_table()?;
                driver
                    .lobby_reply(&mut lane, &mut send, reply.opcode, &reply.payload)
                    .await?;
                continue;
            }
            if resources.player_full_game_mode
                && lane.in_lobby()
                && matches!(opcode, 253 | 254)
            {
                driver.inspect().await?;
                handle_map_bookmark_update(
                    driver,
                    &mut lane,
                    &mut send,
                    &resources,
                    &mut session_map_bookmarks,
                    opcode == 253,
                    input.body(),
                )
                .await?;
                continue;
            }
            if resources.player_full_game_mode
                && !resources.emit_f4_profile_23
                && lane.in_lobby()
                && matches!(opcode, 69 | 201 | 536 | 574 | 580)
            {
                driver.inspect().await?;
                match opcode {
                    69 => {
                        if let Ok(req) =
                            kr_wire::kr00967::f4_shop_mypage::MyPageSelect69::decode(input.body())
                            && !req.is_own
                        {
                            emit_peer_user_profile_response(
                                driver,
                                &mut lane,
                                &mut send,
                                &resources,
                                &mut f4_sys_item_51_sent,
                                &req.name,
                                false,
                            )
                            .await?;
                            continue;
                        }
                    }
                    201 => {
                        if let Ok(req201) =
                            kr_wire::kr00967::f4_shop_mypage::MyPageProfile201::decode(input.body())
                        {
                            if req201.is_own {
                                emit_local_own291_refresh(driver, &mut lane, &mut send, &resources)
                                    .await?;
                            } else {
                                emit_peer_user_profile_response(
                                    driver,
                                    &mut lane,
                                    &mut send,
                                    &resources,
                                    &mut f4_sys_item_51_sent,
                                    &req201.name,
                                    true,
                                )
                                .await?;
                            }
                            continue;
                        }
                    }
                    536 => {
                        if let Ok(target_name) =
                            kr_wire::kr00967::f4_shop_mypage::decode_peer_status_query536(
                                input.body(),
                            )
                        {
                            emit_peer_avatar_253_for_name(
                                driver,
                                &mut lane,
                                &mut send,
                                &resources,
                                &target_name,
                            )
                            .await?;
                            continue;
                        }
                    }
                    574 | 580 => {
                        handle_cash_inventory_locker(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            opcode,
                            input.body(),
                        )
                        .await?;
                        continue;
                    }
                    _ => {}
                }
            }
            if resources.player_full_game_mode
                && !resources.allow_f4_shop_521_746
                && lane.in_lobby()
                && matches!(
                    opcode,
                    12 | 64 | 65 | 66 | 68 | 71 | 215 | 223 | 524 | 526 | 527 | 529 | 583 | 584
                        | 593 | 637 | 639
                )
            {
                driver.inspect().await?;
                if let Some(owner) = driver.authorities().first().cloned()
                    && let Some((replies, ev)) =
                        execute_wave2a_deep_f4_packet(&owner, &resources, opcode, input.body(), 1)
                            .await?
                {
                    for (reply_op, reply_body) in replies {
                        driver
                            .lobby_reply(&mut lane, &mut send, reply_op, &reply_body)
                            .await?;
                    }
                    let _ = resources.events.try_send(ev);
                }
                continue;
            }
            if opcode == 67 || (resources.player_full_game_mode && matches!(opcode, 691 | 692)) {
                if lane.in_lobby() && resources.player_full_game_mode {
                    if opcode == 67
                        && kr_wire::read_uint(input.body(), kr_wire::Width::U16).is_err()
                    {
                        return Err(io::Error::other("native lobby refresh 67 shape"));
                    }
                    driver.inspect().await?;
                    if !room.in_room() {
                        let mut lobby = resources.lobby.lock().await;
                        let lobby_ref = lobby
                            .as_mut()
                            .ok_or_else(|| io::Error::other("native lobby admission absent"))?;
                        let catalog = lobby_ref.catalog()?;
                        let lobby_users = lobby_ref.lobby_users()?;
                        drop(lobby);
                        for (opcode, body) in &catalog.packets {
                            driver.lobby_reply(&mut lane, &mut send, *opcode, body).await?;
                        }
                        let refreshed_users = emit_b4_lobby_user_list_69(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &lobby_users,
                        )
                        .await?;
                        room.set_last_lobby_users(refreshed_users);
                        room.admitted(&catalog, driver, &resources)?;
                        if driver.selected_channel_idx() == 1 || matches!(opcode, 691 | 692) {
                            let map495 = kr_wire::kr00967::f2_special::encode_lobby_square_map495(
                                0,
                                "LobbySquare01",
                                "Square",
                                0,
                            )?;
                            driver
                                .lobby_reply(
                                    &mut lane,
                                    &mut send,
                                    kr_wire::kr00967::f2_special::LOBBY_SQUARE_MAP_OPCODE,
                                    &map495,
                                )
                                .await?;
                            let defaults78 = kr_wire::write_uint(0, kr_wire::Width::U32)
                                .map_err(io::Error::other)?;
                            driver.lobby_reply(&mut lane, &mut send, 78, &defaults78).await?;
                        }
                    }
                    continue;
                }
                if opcode == 67 && !input.lobby_ready() {
                    return Err(io::Error::other("native lobby request shape"));
                }
                let mut lobby = resources.lobby.lock().await;
                let lobby_ref = lobby
                    .as_mut()
                    .ok_or_else(|| io::Error::other("native lobby admission absent"))?;
                let catalog = lobby_ref.catalog()?;
                let lobby_users = lobby_ref.lobby_users()?;
                drop(lobby);
                enter_lobby_with_projection(
                    driver,
                    &mut lane,
                    &mut send,
                    &catalog.packets,
                    &resources,
                )
                .await?;
                emit_lucci_135(driver, &mut lane, &mut send, &resources, "lobby_enter").await?;
                if resources.allow_f4_shop_521_746 {
                    emit_cash_18(driver, &mut lane, &mut send, &resources, "lobby_enter").await?;
                }
                emit_f4_profile_23(driver, &mut lane, &mut send, &resources, "lobby_enter")
                    .await?;
                emit_b4_choco_730_ready(driver, &mut lane, &mut send, &resources).await?;
                if resources.player_full_game_mode && resources.allow_f4_shop_521_746 {
                    maybe_emit_f4_sys_item_51(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        &mut f4_sys_item_51_sent,
                    )
                    .await?;
                    sync_f4_owned_inventory_313(
                        driver,
                        &mut lane,
                        &mut send,
                        &resources,
                        "lobby_enter",
                    )
                    .await?;
                    if let Some(owner) = driver.authorities().first().cloned() {
                        for (pet_op, pet_body) in
                            build_mypage_pet_sync_packets(&owner, &resources).await?
                        {
                            driver
                                .lobby_reply(&mut lane, &mut send, pet_op, &pet_body)
                                .await?;
                        }
                        for (t_op, t_body) in
                            build_mypage_title_sync_packets(&owner, &resources).await?
                        {
                            driver
                                .lobby_reply(&mut lane, &mut send, t_op, &t_body)
                                .await?;
                        }
                    }
                }
                if resources.player_full_game_mode {
                    if resources.allow_f4_shop_521_746 {
                        maybe_emit_f4_sys_item_51(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            &mut f4_sys_item_51_sent,
                        )
                        .await?;
                        sync_f4_owned_inventory_313(
                            driver,
                            &mut lane,
                            &mut send,
                            &resources,
                            "lobby_enter",
                        )
                        .await?;
                    }
                    if driver.selected_channel_idx() == 1 || matches!(opcode, 691 | 692) {
                        let map495 = kr_wire::kr00967::f2_special::encode_lobby_square_map495(
                            0,
                            "LobbySquare01",
                            "Square",
                            0,
                        )?;
                        driver
                            .lobby_reply(
                                &mut lane,
                                &mut send,
                                kr_wire::kr00967::f2_special::LOBBY_SQUARE_MAP_OPCODE,
                                &map495,
                            )
                            .await?;
                        let defaults78 = kr_wire::write_uint(0, kr_wire::Width::U32)
                            .map_err(io::Error::other)?;
                        driver.lobby_reply(&mut lane, &mut send, 78, &defaults78).await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_lobby_square_495_sent",
                            "via_opcode": opcode,
                            "stream_id": id,
                        }));
                    }
                    session_map_bookmarks = load_player_map_bookmarks(driver, &resources);
                    if !session_map_bookmarks.is_empty() {
                        let body336 =
                            kr_wire::kr00967::encode_map_bookmarks336(&session_map_bookmarks)?;
                        driver.lobby_reply(&mut lane, &mut send, 336, &body336).await?;
                    }
                    if let Ok(status16) =
                        kr_wire::kr00967::f2_special::encode_channel_status16(5, 2)
                    {
                        driver.lobby_reply(&mut lane, &mut send, 16, &status16).await?;
                    }
                    if let Ok(sync273) = kr_wire::kr00967::f2_special::encode_lobby_quest_sync273()
                    {
                        driver.lobby_reply(&mut lane, &mut send, 273, &sync273).await?;
                    }
                }
                let initial_users = emit_b4_lobby_user_list_69(
                    driver,
                    &mut lane,
                    &mut send,
                    &resources,
                    &lobby_users,
                )
                .await?;
                room.set_last_lobby_users(initial_users);
                room.admitted(&catalog, driver, &resources)?;
                let is_bot_peer = resources
                    .bot_manager
                    .as_ref()
                    .zip(driver.authorities().first())
                    .is_some_and(|(bm, owner)| {
                        bm.is_bot_wire_id(owner.player().wire_id)
                            || bm.is_active_bot_name(&owner.player().display_name)
                    });
                if !is_bot_peer {
                    if primary.is_none()
                        && let Some(live) = &live
                        && live.hub.has_social()
                    {
                        primary = live
                            .hub
                            .register(driver.authorities()[0].clone(), live.claim()?)
                            .await?;
                    }
                    if resources.player_full_game_mode
                        && let Some(live) = &live
                        && let Some(owner) = driver.authorities().first().cloned()
                    {
                        for delivery in live.hub.lobby_enter_f6(owner).await? {
                            live_fullgame::primary_write(driver, &mut lane, &mut send, &delivery)
                                .await?;
                        }
                    }
                }
                let _ = resources
                    .events
                    .try_send(serde_json::json!({"event":"native_local_lobby_ready"}));
                continue;
            }
            if opcode == 5
                && lane.in_lobby()
                && resources.player_full_game_mode
                && matches!(input.payload_len(), 9 | 10)
            {
                let moved_player = driver.authorities().first().map(|a| a.player().player_id);
                primary.take();
                if let (Some(live), Some(pid)) = (&live, moved_player) {
                    live.hub.evict_primary_for_channel_move(pid).await;
                }
                resources.lobby.lock().await.take();
    if let Some(bm) = &resources.bot_manager {
        let bm = bm.clone();
        tokio::spawn(async move {
            bm.sweep_humanless_rooms().await;
        });
    }
                driver.redirect_channel_move(&mut lane, &mut send).await?;
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_channel_move_5_redirected",
                    "stream_id": id,
                    "bytes": input.payload_len(),
                }));
                continue;
            }
            if resources.player_full_game_mode
                && lane.in_lobby()
                && !room.in_room()
                && matches!(opcode, 740 | 98 | 104)
            {
                for auth in driver.authorities() {
                    auth.authorize_activity()
                        .await
                        .map_err(Driver::authority_error)?;
                }
                if opcode == 104 {
                    // `CAutoMatchingWnd` (`CA.exe @ 0x819210`): clicking orange `BẮT ĐẦU` on Tab 0
                    // `BẮT ĐẦU NHANH` (`Quick Start`) while in Lobby sends `C->S 104`.
                    let open_human_room = {
                        let guard = resources.lobby.lock().await;
                        guard
                            .as_ref()
                            .and_then(|lobby| lobby.find_quick_join_room().ok().flatten())
                    };
                    if let Some(((session, room_id), listing91)) = open_human_room {
                        driver.lobby_reply(&mut lane, &mut send, 91, &listing91).await?;
                        let body519 = kr_wire::kr00967::quick_join_target519(session, room_id)?;
                        driver.lobby_reply(&mut lane, &mut send, 519, &body519).await?;
                        continue;
                    }
                    let allow_bots = match (&resources.bot_manager, driver.authorities().first()) {
                        (Some(bm), Some(owner)) => {
                            let p = owner.player();
                            let acct = (p.account_id > 0).then_some(p.account_id);
                            bm.player_allows_matchmaking_bots(acct, &p.display_name)
                        }
                        _ => false,
                    };
                    if allow_bots
                        && let Some(bm) = &resources.bot_manager
                        && let Ok(((session, room_id), _)) = bm
                            .host_match_room_with_bots(
                                "[Quick] Forest07",
                                1,
                                bm.default_difficulty(),
                                1,
                            )
                            .await
                    {
                        let listing_opt = {
                            let guard = resources.lobby.lock().await;
                            guard.as_ref().and_then(|l| l.listing91_snapshot().ok())
                        };
                        if let Some(listing91) = listing_opt {
                            driver.lobby_reply(&mut lane, &mut send, 91, &listing91).await?;
                        }
                        let body519 = kr_wire::kr00967::quick_join_target519(session, room_id)?;
                        driver.lobby_reply(&mut lane, &mut send, 519, &body519).await?;
                        continue;
                    }
                    if let Ok(notice28) = kr_wire::kr00967::room_chat28_literal(
                        "[Ghép trận] Hiện chưa có phòng mở (gõ !bot match on để ghép cùng Bot AI).",
                    ) {
                        driver.lobby_reply(&mut lane, &mut send, 28, &notice28).await?;
                    }
                }
                continue;
            }
            if resources.player_full_game_mode
                && lane.in_lobby()
                && !matches!(opcode, 1 | 6 | 62 | 67 | 81 | 82 | 528)
            {
                for auth in driver.authorities() {
                    auth.authorize_activity()
                        .await
                        .map_err(Driver::authority_error)?;
                }
                let role_kind = if matches!(opcode, 182 | 236) && !input.body().is_empty() {
                    kr_wire::read_uint(&input.body()[..1], kr_wire::Width::U8).ok()
                } else {
                    None
                };
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_soft_guard_ignored",
                    "stream_id": id,
                    "role_kind": role_kind,
                    "opcode": opcode,
                    "bytes": input.payload_len(),
                    "in_room": room.in_room(),
                }));
                continue;
            }
            let claims = if opcode == 6 && live.as_ref().is_some_and(|live| live.hub.has_social()) {
                crate::account_bridge::wire::local_channel_identities(input.body()).ok()
            } else {
                None
            };
            driver
                .packet(
                    &mut lane,
                    input,
                    &mut send,
                    resources.config.session_ttl_seconds,
                    Some(resources.config.session_idle_seconds),
                )
                .await?;
            if let Some(reason) = driver.take_last_login_denied() {
                let _ = resources.events.try_send(serde_json::json!({
                    "event": "native_tls_login_denied_retry",
                    "reason": reason,
                    "stream_id": id,
                }));
            }
            if matches!(opcode, 1 | 6) && !driver.authorities().is_empty() {
                resources.update_live_registration(driver.authorities(), &transport);
            }
            if opcode == 6 {
                if let Some(live) = &live && let Some(claims) = claims {
                    live.set_claim(claims)?;
                }
                if let Some(hub) = &resources.hub {
                    let lobby = hub.register_local(driver.authorities())?;
                    *resources.lobby.lock().await = Some(lobby);
                }
                if let Some(hub) = &resources.authenticated
                    && !driver
                        .authorities()
                        .iter()
                        .all(|owner| hub.connected_local(&owner.relay_authority()))
                {
                    // Only the authenticated channel roster can receive UDP
                    // capabilities, on a separate server TLS stream.
                    let offers = driver.authorities().iter().map(|owner| {
                        hub.offer_local(owner.relay_authority(), Duration::from_secs(30))
                    }).collect::<io::Result<Vec<_>>>()?;
                    tokio::time::timeout(Duration::from_secs(2), async {
                        let mut bytes = zeroize::Zeroizing::new(vec![offers.len() as u8]);
                        for offer in offers {
                            bytes.extend(offer.endpoint.ip().octets());
                            bytes.extend(offer.endpoint.port().to_be_bytes());
                            bytes.extend((offer.certificate_der.len() as u16).to_be_bytes());
                            bytes.extend(offer.certificate_der);
                            bytes.extend(offer.capability.expose());
                        }
                        let mut control = transport.open_uni().await.map_err(io::Error::other)?;
                        control.write_all(&bytes).await.map_err(io::Error::other)?;
                        control.finish().map_err(io::Error::other)?;
                        Ok::<_, io::Error>(())
                    }).await.map_err(|_| io::Error::other("native peer offer delivery deadline"))??;
                }
                let players: Vec<_> = driver
                    .authorities()
                    .iter()
                    .map(|authority| authority.player().wire_id)
                    .collect();
                let connection_id = driver.authorities().first().map(|owner| owner.connection());
                let _ = resources.events.try_send(
                    serde_json::json!({"event":"native_tls_db_channel","connection":connection_id,"players":players}),
                );
            }
        }
    }
    .await
    .map_err(|e| native_failure(e, "native_stage_guard", last.0, last.1));
    if result.is_ok()
        && transport
            .close_reason()
            .as_ref()
            .is_some_and(peer_closed_normally)
    {
        return result;
    }
    if let Some(driver) = resources.owner.lock().await.as_mut() {
        let retired = match driver.retire_disconnected(&lane) {
            Ok(retired) => retired,
            Err(e) if result.is_ok() => {
                return Err(native_failure(e, "account_cleanup", None, None));
            }
            Err(_) => return result,
        };
        if retired && result.is_err() {
            // The health task may observe retirement before it joins this
            // stream. Preserve its original redacted guard in that case.
            let mut event = owner_ended(&result);
            event["event"] = serde_json::json!("native_tls_owned_stream_ended");
            event["stream_id"] = serde_json::json!(id);
            if transport
                .close_reason()
                .as_ref()
                .is_some_and(peer_closed_normally)
            {
                event["classification"] = serde_json::json!("expected_peer_close");
            }
            let _ = resources.events.try_send(event);
        }
        if !retired
            && result
                .as_ref()
                .is_err_and(|error| error.kind() == io::ErrorKind::UnexpectedEof)
        {
            return Ok(());
        }
    }
    result
}
#[cfg(test)]
async fn connection(
    connection: quinn::Connection,
    resources: Arc<Resources>,
    stop: watch::Receiver<bool>,
    unauthenticated: tokio::sync::OwnedSemaphorePermit,
) -> io::Result<()> {
    connection_with_full_game(connection, resources, stop, unauthenticated, None).await
}

async fn connection_with_full_game(
    connection: quinn::Connection,
    resources: Arc<Resources>,
    mut stop: watch::Receiver<bool>,
    unauthenticated: tokio::sync::OwnedSemaphorePermit,
    full_game: Option<Arc<live_fullgame::LiveFullGameHub>>,
) -> io::Result<()> {
    let _close = Close(connection.clone());
    let mut unauthenticated = Some(unauthenticated);
    let guest_name = if resources.config.friends_guest_only {
        Some(prelogin::friends::read_name(&connection).await?)
    } else {
        None
    };
    let mut streams = JoinSet::new();
    let live = full_game.map(|hub| Arc::new(live_fullgame::ConnectionLive::new(hub)));
    let mut number = 0;
    let mut health = tokio::time::interval(Duration::from_millis(250));
    let until = tokio::time::sleep(Duration::from_secs(resources.config.prelogin_seconds));
    tokio::pin!(until);
    let mut outcome=async{loop{
        if *stop.borrow(){return Ok(());}
        tokio::select!{
            _=stop.changed()=>return Ok(()),
            _=connection.closed()=>return Ok(()),
            _=&mut until,if unauthenticated.is_some()=>{
                let has_roster = resources.owner.lock().await.as_ref()
                    .is_some_and(Driver::has_roster);
                if has_roster { unauthenticated.take(); }
                else {
                    connection.close(prelogin::PRELOGIN_EXPIRED.into(), b"prelogin deadline");
                    return Err(io::Error::other("prelogin lifetime bound"));
                }
            },
            _=health.tick()=>{
                let mut owner = resources.owner.lock().await;
                if connection.close_reason().as_ref().is_some_and(peer_closed_normally) {
                    return Ok(());
                }
                if let Some(driver)=owner.as_mut() && driver.has_roster(){
                    unauthenticated.take();
                    driver.inspect().await?;
                }
                if resources.lobby.lock().await.as_ref().is_some_and(|lobby|!lobby.current()){
                    return Err(io::Error::other("native lobby owner retired"));
                }
            },
            stream=connection.accept_bi()=>{
                let (send,recv) = match stream {
                    Err(e) if peer_closed_normally(&e) => return Ok(()),
                    result => result.map_err(io::Error::other)?,
                };
                number+=1;
                if number>prelogin::STREAM_TOTAL||streams.len()>=prelogin::STREAM_LIMIT as usize{return Err(io::Error::other("native stream admission bound"));}
                let id=crate::transport_ids::next()?;let resources=resources.clone();let transport=connection.clone();let guest_name=guest_name.clone();let live=live.clone();streams.spawn(async move{self::stream(send,recv,id,resources,transport,guest_name,live).await});
            },
            result=streams.join_next(),if !streams.is_empty()=>{
                match result{Some(Ok(Ok(())))=>{},Some(Ok(Err(error)))=>return Err(native_failure(error,"native_stream",None,None)),Some(Err(_))=>return Err(io::Error::other("native stream task ended")),None=>{}}
            }
        }
    }}.await.map_err(|e| native_failure(e,"owner_lifecycle",None,None));
    if outcome.is_err()
        && connection
            .close_reason()
            .as_ref()
            .is_some_and(peer_closed_normally)
    {
        mark_expected_peer_close(&mut outcome);
    }
    close_for_session_end(&connection, &outcome);
    connection.close(0u8.into(), b"native owner ended");
    streams.abort_all();
    while streams.join_next().await.is_some() {}
    if let Ok(mut reg) = resources.live_registration.lock() {
        reg.take();
    }
    resources.lobby.lock().await.take();
    if let Some(bm) = &resources.bot_manager {
        let bm = bm.clone();
        tokio::spawn(async move {
            bm.sweep_humanless_rooms().await;
        });
    }
    if let Some(driver) = resources.owner.lock().await.take() {
        if let Some(hub) = &resources.authenticated {
            for owner in driver.authorities() {
                hub.retire_local(&owner.relay_authority());
            }
        }
        let cleanup = driver
            .finish()
            .await
            .map_err(|e| native_failure(e, "account_cleanup", None, None));
        return outcome.and(cleanup);
    }
    outcome
}
/// A spoofed source cannot hold connection permits or spend another IP's
/// admission rate: unvalidated Initials only get a stateless Retry.
fn validated(incoming: quinn::Incoming) -> Option<quinn::Incoming> {
    if incoming.remote_address_validated() {
        return Some(incoming);
    }
    if let Err(error) = incoming.retry() {
        error.into_incoming().refuse();
    }
    None
}
struct AbortOnDrop(tokio::task::JoinHandle<()>);
impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn spawn_wda_http_listener(
    bind_ip: Ipv4Addr,
    english: bool,
    mut stop: watch::Receiver<bool>,
    events: mpsc::Sender<serde_json::Value>,
) -> io::Result<(String, AbortOnDrop)> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let listener = tokio::net::TcpListener::bind(SocketAddrV4::new(bind_ip, 0)).await?;
    let addr = listener.local_addr()?;
    let wda_lst = Arc::new(crate::f6_live_events::build_wda_lst_bytes());
    let capass_ui = Arc::new(crate::f6_live_events::build_capass_uidata_pak_bytes());
    let capass_start = Arc::new(crate::f6_live_events::build_capass_gamestart_pak_bytes());
    let attendance_pak = Arc::new(crate::f6_live_events::build_attendance_king_pak_bytes(
        english,
    ));
    let empty_pak = Arc::new(crate::f6_live_events::build_empty_wda_pak_bytes());
    let sem = Arc::new(Semaphore::new(32));
    let handle = tokio::spawn(async move {
        loop {
            if *stop.borrow() {
                break;
            }
            let accepted = tokio::select! {
                _ = stop.changed() => break,
                res = listener.accept() => res,
            };
            let Ok((mut sock, _)) = accepted else {
                continue;
            };
            let Ok(permit) = sem.clone().try_acquire_owned() else {
                continue;
            };
            let wda_lst = wda_lst.clone();
            let capass_ui = capass_ui.clone();
            let capass_start = capass_start.clone();
            let attendance_pak = attendance_pak.clone();
            let empty_pak = empty_pak.clone();
            let events = events.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let _ = sock.set_nodelay(true);
                let mut req = [0u8; 1024];
                let mut filled = 0usize;
                while filled < req.len() {
                    match tokio::time::timeout(
                        Duration::from_secs(2),
                        sock.read(&mut req[filled..]),
                    )
                    .await
                    {
                        Ok(Ok(0)) | Ok(Err(_)) | Err(_) => break,
                        Ok(Ok(n)) => {
                            filled += n;
                            if req[..filled].windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let line_end = req[..filled]
                    .iter()
                    .position(|&b| b == b'\r' || b == b'\n')
                    .unwrap_or(filled);
                let req_line = String::from_utf8_lossy(&req[..line_end]);
                let raw_path = req_line.split_whitespace().nth(1).unwrap_or("/");
                let path = raw_path
                    .split('?')
                    .next()
                    .unwrap_or("/")
                    .to_ascii_lowercase();
                let body: Option<&[u8]> = match path.as_str() {
                    "/wda.lst" => Some(wda_lst.as_slice()),
                    "/capassuidata.pak" => Some(capass_ui.as_slice()),
                    "/capassgamestart.pak" => Some(capass_start.as_slice()),
                    "/attendanceking.pak" => Some(attendance_pak.as_slice()),
                    other if other.ends_with(".pak") => Some(empty_pak.as_slice()),
                    _ => None,
                };
                let _ = events.try_send(serde_json::json!({
                    "event": "native_tls_wda_http",
                    "path": path,
                    "found": body.is_some(),
                }));
                if let Some(payload) = body {
                    let hdr = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = tokio::time::timeout(Duration::from_secs(2), async {
                        sock.write_all(hdr.as_bytes()).await?;
                        sock.write_all(payload).await?;
                        sock.flush().await?;
                        sock.shutdown().await
                    })
                    .await;
                } else {
                    drop(sock);
                }
            });
        }
    });
    Ok((format!("http://{addr}/"), AbortOnDrop(handle)))
}

pub(crate) async fn serve(
    endpoint: quinn::Endpoint,
    config: Config,
    profile: Arc<Validated>,
    client: Client,
    peers: Vec<Ipv4Addr>,
    mut stop: watch::Receiver<bool>,
    events: mpsc::Sender<serde_json::Value>,
) -> io::Result<()> {
    let _close = EndpointClose(endpoint.clone());
    let mut templates = Templates::from_profile(&profile)?;
    let mut custom_map_table_indices = None;
    if profile
        .accounts
        .as_ref()
        .is_some_and(|a| a.player_full_game_mode)
        && let Some(hub) = profile.bound.as_ref().and_then(|b| b.managed.as_ref())
    {
        let (updated_ready, indices) =
            hub.install_custom_map_table238(templates.ready_payload())?;
        if let Some(ready) = updated_ready {
            templates.set_ready_payload(ready);
        }
        custom_map_table_indices = Some(indices);
    }
    let (hello, wcp) = Templates::startup_frames(&profile);
    let total = Arc::new(Semaphore::new(config.max_connections));
    let unauthenticated = Arc::new(Semaphore::new(config.max_unauthenticated));
    let bot_unauthenticated = Arc::new(Semaphore::new(crate::bot_ai::MAX_BOT_ACCOUNTS));
    let admission = Arc::new(Mutex::new(Admission::default()));
    let mut owners = JoinSet::new();
    let two_lobby = profile.config.diagnostic_two_lobby.as_ref();
    let mut wda_channel_hello = None;
    let mut _wda_task = None;
    let wda_english = two_lobby
        .and_then(|two| two.account_admission.as_ref())
        .is_some_and(crate::account_serving::Config::is_english_shop);
    if profile
        .accounts
        .as_ref()
        .is_some_and(|a| a.player_full_game_mode)
        && (config.bind.ip().is_loopback()
            || config.bind.ip().is_private()
            || std::env::var_os("KR_ENABLE_WDA_HTTP").as_deref() == Some(std::ffi::OsStr::new("1")))
        && std::env::var_os("KR_ENABLE_WDA_HTTP").as_deref() != Some(std::ffi::OsStr::new("0"))
        && hello.len() == 15
        && hello[0] == 0x69
        && let Some(two) = two_lobby
        && let Ok((wda_url, handle)) =
            spawn_wda_http_listener(*config.bind.ip(), wda_english, stop.clone(), events.clone())
                .await
    {
        wda_channel_hello = Some((
            two.channel_port,
            crate::f6_live_events::build_wda_bootstrap_hello(&hello, &wda_url),
        ));
        _wda_task = Some(handle);
    }
    let account_admission = two_lobby.and_then(|two| two.account_admission.as_ref());
    let lobby_chat = match profile.accounts.as_ref() {
        Some(active) => active.lobby_chat().clone(),
        None => Arc::new(match account_admission {
            Some(admission) if admission.patched_949x_names => {
                lobby_chat::Directory::for_database(&admission.database)?
            }
            _ => lobby_chat::Directory::default(),
        }),
    };
    let full_game = match (account_admission, two_lobby) {
        (Some(config), Some(two)) => {
            let hub = live_fullgame::LiveFullGameHub::new(
                config,
                profile.accounts.as_ref(),
                two.channel_port,
            )
            .await?;
            if let (Some(hub), Some(indices)) = (&hub, custom_map_table_indices) {
                hub.set_custom_map_table_indices(indices);
            }
            if let (Some(active), Some(hub)) = (profile.accounts.as_ref(), &hub)
                && let Ok(mut slot) = active.full_game_hub().lock()
            {
                *slot = Some(hub.clone());
            }
            hub
        }
        _ => None,
    };
    let mut _bot_watchdog = None;
    let bot_manager = if let (Some(two), Some(hub)) = (
        two_lobby,
        profile.bound.as_ref().and_then(|b| b.managed.clone()),
    ) {
        let cert_der = if profile.config.bot_mode != crate::bot_ai::BotMode::Off {
            config.certificate.load()?
        } else {
            Vec::new()
        };
        let relay_bind = profile.config.authenticated_relay.as_ref().map(|r| r.bind);
        let db_path = profile
            .accounts
            .as_ref()
            .and_then(|a| a.database().map(PathBuf::from))
            .or_else(|| account_admission.map(|a| a.database.clone()));
        let manager = crate::bot_ai::BotManager::new(crate::bot_ai::BotManagerConfig {
            bot_mode: profile.config.bot_mode,
            initial_bots: profile.config.initial_bots,
            default_difficulty: profile.config.bot_difficulty,
            friends_guest_only: config.friends_guest_only,
            prelogin_bind: SocketAddrV4::new(*config.bind.ip(), endpoint.local_addr()?.port()),
            relay_bind,
            certificate_der: cert_der,
            login_port: two.login_port,
            channel_port: two.channel_port,
            database: db_path,
            hub,
            events: Some(events.clone()),
        })?;
        if manager.bot_mode() != crate::bot_ai::BotMode::Off {
            _bot_watchdog = Some(AbortOnDrop(manager.spawn_watchdog(stop.clone())));
        }
        if let Some(fg) = &full_game {
            fg.attach_bot_manager(manager.clone(), tokio::runtime::Handle::current())
                .await?;
        }
        Some(manager)
    } else {
        None
    };
    let result=async{loop{
        if *stop.borrow(){return Ok(());}
        tokio::select!{
            _=stop.changed()=>return Ok(()),
            _=owners.join_next(),if !owners.is_empty()=>{},
            incoming=endpoint.accept()=>{
                let Some(incoming)=incoming else{return Err(io::Error::other("prelogin TLS endpoint ended"));};
                let remote_addr = incoming.remote_address();
                let peer = remote_addr.ip();
                let is_internal_bot = bot_manager
                    .as_ref()
                    .is_some_and(|bm| bm.is_internal_bot_addr(remote_addr));
                if !is_internal_bot && !matches!(peer,IpAddr::V4(ip) if peers.contains(&ip)){incoming.refuse();continue;}
                let Some(incoming)=validated(incoming) else{continue;};
                let (total_permit, unauth, peer_permit) = if is_internal_bot {
                    let Ok(unauth) = bot_unauthenticated.clone().try_acquire_owned() else { incoming.refuse(); continue; };
                    (None, unauth, None)
                } else {
                    let Ok(total_permit)=total.clone().try_acquire_owned()else{incoming.refuse();continue;};
                    let Ok(unauth)=unauthenticated.clone().try_acquire_owned()else{incoming.refuse();continue;};
                    let Ok(peer_permit)=Admission::admit(&admission,peer,config.max_per_ip,config.admissions_per_ip_per_minute,Instant::now())else{incoming.refuse();continue;};
                    (Some(total_permit), unauth, Some(peer_permit))
                };
                let accounts = profile.accounts.as_ref();
                let account_service = accounts.and_then(|a| a.account_service());
                let bound = profile.bound.as_ref();
                let player_full_game_mode = accounts.is_some_and(|a| a.player_full_game_mode);
                let per_sec_bytes = if player_full_game_mode {
                    1024 * 1024
                } else {
                    64 * 1024
                };
                let resources = Arc::new(Resources {
                    owner: Arc::new(AsyncMutex::new(None)),
                    client: client.clone(),
                    templates: templates.clone(),
                    hello: hello.clone(),
                    wda_channel_hello: wda_channel_hello.clone(),
                    wcp: wcp.clone(),
                    ports: profile.config.ports.clone(),
                    config: config.clone(),
                    bytes: Mutex::new(prelogin::TrafficBudget::new(
                        prelogin::BYTE_LIMIT,
                        per_sec_bytes,
                    )),
                    events: events.clone(),
                    hub: bound.and_then(|bound| bound.managed.clone()),
                    lobby: AsyncMutex::new(None),
                    lobby_chat: lobby_chat.clone(),
                    patched_chat: account_admission.is_some_and(|a| a.patched_949x_names),
                    persist_character: account_admission.is_some_and(|a| a.persist_character),
                    authenticated: bound.and_then(|bound| bound.authenticated.clone()),
                    account_service: account_service.cloned(),
                    emit_lucci_135: accounts.is_some_and(|a| a.emit_lucci_135),
                    emit_f4_profile_23: accounts.is_some_and(|a| a.emit_f4_profile_23()),
                    emit_f4_shop_20_reply: accounts.is_some_and(|a| a.emit_f4_shop_20_reply()),
                    allow_f4_shop_521_746: accounts.is_some_and(|a| a.allow_f4_shop_521_746()),
                    shop_ssi1_catalog: accounts.and_then(|a| a.shop_ssi1_catalog()),
                    shop_probe_counts: Mutex::default(),
                    enable_b4_live_probe: account_service
                        .is_some_and(AccountService::enable_b4_live_probe),
                    b4_probe_counts: Mutex::default(),
                    project_own291_level: accounts.is_some_and(|a| a.project_own291_level),
                    player_full_game_mode,
                    unlock_all_state: accounts
                        .map(|a| a.unlock_all_state().clone())
                        .unwrap_or_else(|| {
                            Arc::new(std::sync::atomic::AtomicBool::new(
                                account_admission.is_some_and(|a| a.unlock_all_catalog),
                            ))
                        }),
                    database: accounts
                        .and_then(|a| a.database().map(PathBuf::from))
                        .or_else(|| account_admission.map(|a| a.database.clone())),
                    bridge: accounts.map(|a| a.bridge()),
                    web_shop_auth: accounts.and_then(|a| a.web_shop.clone()),
                    live_sessions: accounts
                        .map(|a| a.live_sessions().clone())
                        .unwrap_or_default(),
                    live_registration: Mutex::new(None),
                    full_game: full_game.clone(),
                    bot_manager: bot_manager.clone(),
                });
                let stop=stop.clone();let events=events.clone();let full_game=full_game.clone();owners.spawn(async move{
                    let _total=total_permit;let _peer=peer_permit;
                    let result=tokio::time::timeout(Duration::from_secs(3),incoming).await;
                    if let Ok(Ok(tls))=result{
                        let result=connection_with_full_game(tls,resources,stop,unauth,full_game).await;
                        let _=events.try_send(owner_ended(&result));
                    }
                });
            }
        }
    }}.await;
    if let Some(bm) = &bot_manager {
        bm.shutdown_all().await;
    }
    if let Some(fg) = &full_game {
        fg.detach_bot_manager();
    }
    if let Some(active) = profile.accounts.as_ref()
        && let Ok(mut slot) = active.full_game_hub().lock()
    {
        *slot = None;
    }
    drop(_bot_watchdog);
    drop(_wda_task);
    endpoint.close(0u8.into(), b"server stopping");
    if tokio::time::timeout(Duration::from_secs(7), async {
        while owners.join_next().await.is_some() {}
    })
    .await
    .is_err()
    {
        owners.abort_all();
        while owners.join_next().await.is_some() {}
    }
    drop(bot_manager);
    drop(full_game);
    result
}
pub(super) async fn enter_lobby_with_projection(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    catalog: &[(u32, Vec<u8>)],
    resources: &Resources,
) -> io::Result<()> {
    if !resources.project_own291_level {
        return driver.enter_lobby(lane, send, catalog).await;
    }
    let service = resources
        .account_service
        .as_ref()
        .ok_or_else(|| io::Error::other("native own291 level service absent"))?;
    let players: Vec<i64> = driver
        .authorities()
        .iter()
        .map(|auth| auth.player().player_id)
        .collect();
    let mut progression = Vec::with_capacity(players.len());
    let policy = service.settings().policy();
    let unlock_all = resources.is_unlock_all();
    for player_id in players {
        let profile = service
            .profile_get(player_id)
            .await
            .map_err(|error| io::Error::other(format!("native own291 profile: {error:?}")))?;
        let raw_level = kr_wire::kr00967::wire_level_u16(profile.level)?;
        let raw_exp =
            u64::try_from(profile.exp).map_err(|_| io::Error::other("negative profile exp"))?;
        let level = display_level_u16(raw_level, unlock_all);
        let exp_u64 = display_exp_u64(raw_exp, unlock_all);
        progression.push((level, policy.exp_permille_for(exp_u64)));
    }
    driver
        .enter_lobby_with_progression(lane, send, catalog, &progression)
        .await?;
    let levels: Vec<u16> = progression.iter().map(|&(lvl, _)| lvl).collect();
    let exp_permille: Vec<u32> = progression.iter().map(|&(_, pct)| pct).collect();
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_economy_own291_level_projected",
        "levels": levels,
        "exp_permille": exp_permille,
    }));
    Ok(())
}

/// Sandbox wire display balances & max level projected when `unlock_all` is enabled.
/// Real SQLite ledger balances/EXP remain untouched so turning Unlock All off
/// restores each player's earned progression cleanly.
pub(crate) const UNLOCK_ALL_DISPLAY_LUCCI: u32 = 9_999_999;
pub(crate) const UNLOCK_ALL_DISPLAY_CASH: u32 = 999_999;
/// True KR 00967 max level ("만렙" Lv. 585 in `AgainMaxLevelUp` quests; 2,778,700 EXP).
pub(crate) const UNLOCK_ALL_DISPLAY_LEVEL: u16 = 585;
pub(crate) const UNLOCK_ALL_DISPLAY_EXP: u64 = 2_778_700;
use crate::accounts::{STANDARD_BAG_PAGES, bag_pages_for_key};
/// MyPage bag page capacity (`8 * bag_pages` slots in `CA.exe` `0x11CF490`):
/// Unlock All expands capacity without granting any items.
use kr_wire::kr00967::f4_shop_mypage::{MAX_BAG_PAGES as UNLOCK_ALL_BAG_PAGES, bag_page_increment};

#[inline]
pub(crate) fn display_lucci_u32(raw: u32, unlock_all: bool) -> u32 {
    if unlock_all {
        raw.max(UNLOCK_ALL_DISPLAY_LUCCI)
    } else {
        raw
    }
}

#[inline]
pub(crate) fn display_cash_u32(raw: u32, unlock_all: bool) -> u32 {
    if unlock_all {
        raw.max(UNLOCK_ALL_DISPLAY_CASH)
    } else {
        raw
    }
}

#[inline]
pub(crate) fn display_level_u16(raw: u16, unlock_all: bool) -> u16 {
    if unlock_all {
        raw.max(UNLOCK_ALL_DISPLAY_LEVEL)
    } else {
        raw.max(1)
    }
}

#[inline]
pub(crate) fn display_exp_u64(raw: u64, unlock_all: bool) -> u64 {
    if unlock_all {
        raw.max(UNLOCK_ALL_DISPLAY_EXP)
    } else {
        raw
    }
}

#[inline]
pub(crate) fn effective_bag_pages(unlock_all: bool) -> u16 {
    if unlock_all {
        UNLOCK_ALL_BAG_PAGES
    } else {
        STANDARD_BAG_PAGES
    }
}

pub(super) async fn emit_lucci_135(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    stage: &'static str,
) -> io::Result<()> {
    if !resources.emit_lucci_135 {
        return Ok(());
    }
    let service = resources
        .account_service
        .as_ref()
        .ok_or_else(|| io::Error::other("native lucci135 service absent"))?;
    let unlock_all = resources.is_unlock_all();
    let players: Vec<i64> = driver
        .authorities()
        .iter()
        .map(|auth| auth.player().player_id)
        .collect();
    for (local_idx, player_id) in players.into_iter().enumerate() {
        let local_idx =
            u8::try_from(local_idx).map_err(|_| io::Error::other("unsupported lucci135 slot"))?;
        let profile = service
            .profile_get(player_id)
            .await
            .map_err(|error| io::Error::other(format!("native lucci135 profile: {error:?}")))?;
        let raw_lucci = kr_wire::kr00967::wire_lucci_u32(profile.lucci)?;
        let lucci = if unlock_all {
            raw_lucci.max(UNLOCK_ALL_DISPLAY_LUCCI)
        } else {
            raw_lucci
        };
        let body = kr_wire::kr00967::lucci135(local_idx, lucci)?;
        driver.lobby_reply(lane, send, 135, &body).await?;
        let _ = resources.events.try_send(serde_json::json!({
            "event": "native_tls_economy_lucci_135_sent",
            "stage": stage,
            "local_idx": local_idx,
            "player_id": player_id,
            "lucci": lucci,
        }));
    }
    Ok(())
}

pub(super) async fn emit_cash_18(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    stage: &'static str,
) -> io::Result<()> {
    if !resources.emit_lucci_135
        || (!resources.allow_f4_shop_521_746 && !resources.player_full_game_mode)
    {
        return Ok(());
    }
    let Some(service) = resources.account_service.as_ref() else {
        return Ok(());
    };
    let unlock_all = resources.is_unlock_all();
    let players: Vec<i64> = driver
        .authorities()
        .iter()
        .map(|auth| auth.player().player_id)
        .collect();
    for (local_idx, player_id) in players.into_iter().enumerate() {
        let local_idx =
            u8::try_from(local_idx).map_err(|_| io::Error::other("unsupported cash18 slot"))?;
        let cash = service.cash_get(player_id).await.unwrap_or(0);
        let raw_cash = kr_wire::kr00967::wire_cash_u32(cash)?;
        let remain_cash = if unlock_all {
            raw_cash.max(UNLOCK_ALL_DISPLAY_CASH)
        } else {
            raw_cash
        };
        let body = kr_wire::kr00967::cash18(local_idx, remain_cash)?;
        driver
            .lobby_reply(lane, send, kr_wire::kr00967::CASH_SYNC_S2C_OPCODE, &body)
            .await?;
        let _ = resources.events.try_send(serde_json::json!({
            "event": "native_tls_economy_cash_18_sent",
            "opcode": kr_wire::kr00967::CASH_SYNC_S2C_OPCODE,
            "stage": stage,
            "local_idx": local_idx,
            "player_id": player_id,
            "cash": remain_cash,
        }));
    }
    Ok(())
}

pub(super) async fn credit_system_lucci_reward(
    resources: &Resources,
    player_id: i64,
    amount: u64,
    reason: &'static str,
) -> io::Result<()> {
    if amount == 0 {
        return Ok(());
    }
    let Some(db_path) = resources.database.as_ref().cloned() else {
        return Ok(());
    };
    let delta = i64::try_from(amount).unwrap_or(i64::MAX);
    tokio::task::spawn_blocking(move || {
        let key = crate::admin_ops::random_idempotency_key("reward")
            .map_err(|e| io::Error::other(format!("reward key: {e:?}")))?;
        let admin = crate::accounts::Admin {
            actor: "system:game_reward",
            reason,
        };
        crate::admin_ops::with_live_store(&db_path, |store| {
            store.admin_grant_lucci(&admin, player_id, delta, &key, None)
        })
        .map(|_| ())
        .map_err(|e| io::Error::other(format!("reward grant: {e:?}")))
    })
    .await
    .map_err(io::Error::other)?
}

/// Build the minimal S→C 20 payload with every KR 00967 guard and empty `D8CA80` list.
pub fn minimal_f4_shop20_payload(remain_lucci: u32) -> io::Result<Vec<u8>> {
    encode_f4_shop20_payload(remain_lucci, [0; 2], &[])
}

/// Build S→C 20 carrying KR 00967 `fxstock0..3.ini` and `packagemap.ini` stream
/// checksums so the Shop keeps local stock items (`[+0x18]=1`) without wiped cache.
pub fn catalog_ready_f4_shop20_payload(remain_lucci: u32) -> io::Result<Vec<u8>> {
    use kr_wire::kr00967::f4_shop_mypage::{
        KR00967_FXSTOCK_STREAM_CHECKSUMS, KR00967_PACKAGEMAP_STREAM_CHECKSUM,
    };
    catalog_ready_f4_shop20_payload_with(
        remain_lucci,
        0,
        KR00967_PACKAGEMAP_STREAM_CHECKSUM,
        &KR00967_FXSTOCK_STREAM_CHECKSUMS,
    )
}

/// Build S→C 20 carrying caller-provided `stringtable`, `packagemap`, and
/// `fxstock` `[CMemoryStream + 0x14]` checksums.
pub fn catalog_ready_f4_shop20_payload_with(
    remain_lucci: u32,
    stringtable_checksum: u32,
    packagemap_checksum: u32,
    fxstock_checksums: &[u32],
) -> io::Result<Vec<u8>> {
    encode_f4_shop20_payload(
        remain_lucci,
        [stringtable_checksum, packagemap_checksum],
        fxstock_checksums,
    )
}

pub(super) fn fallback_shop_locale(
    resources: &Resources,
) -> kr_wire::kr00967::f4_shop_mypage::ShopFallbackLocale {
    use kr_wire::kr00967::f4_shop_mypage::ShopFallbackLocale;
    if let Ok(raw) = std::env::var("BOOM_SHOP_LANG")
        && let Some(locale) = ShopFallbackLocale::from_tag(&raw)
    {
        return locale;
    }
    if resources.player_full_game_mode {
        ShopFallbackLocale::Vi
    } else {
        ShopFallbackLocale::Ko
    }
}

pub(super) fn encode_f4_shop_exit_258(resources: &Resources) -> io::Result<Vec<u8>> {
    if let Some(cat) = &resources.shop_ssi1_catalog {
        kr_wire::kr00967::f4_shop_mypage::encode_shop_exit_258(
            cat.stringtable_checksum().unwrap_or(0),
            cat.packagemap_checksum()
                .unwrap_or(kr_wire::kr00967::f4_shop_mypage::KR00967_PACKAGEMAP_STREAM_CHECKSUM),
            &cat.fxstock_checksums(),
        )
    } else {
        let loc = fallback_shop_locale(resources);
        kr_wire::kr00967::f4_shop_mypage::encode_shop_exit_258(
            0,
            kr_wire::kr00967::f4_shop_mypage::KR00967_PACKAGEMAP_STREAM_CHECKSUM,
            loc.fxstock_checksums(),
        )
    }
}

fn encode_f4_shop20_payload(
    remain_lucci: u32,
    words: [u32; 2],
    d8ca80_checksums: &[u32],
) -> io::Result<Vec<u8>> {
    use kr_wire::kr00967::f4_shop_mypage::{
        Stage20, Stage20Block844760, Stage20ExtraGroups, Stage20ExtraProfile,
    };
    Stage20 {
        local_index: 0,
        value_a: 0,
        value_b: 0,
        remain_lucci,
        value_d: 0,
        value_e: 0,
        extra_profile: Some(Stage20ExtraProfile {
            tag: 0,
            words: [0; 4],
            name: Vec::new(),
        }),
        sub_ca4ce0: Some((false, 0)),
        sub_8c8270: Some(0),
        block_844760: Some(Stage20Block844760::Absent),
        words,
        byte: 0,
        word: 0,
        name: Vec::new(),
        blob: Vec::new(),
        blobs: Vec::new(),
        extra_groups: Some(Stage20ExtraGroups {
            word: 0,
            groups: Vec::new(),
        }),
    }
    .encode_with_d8ca80(d8ca80_checksums)
    .map_err(io::Error::other)
}

/// Build the minimal S→C 69 response body identified by p352.
pub fn minimal_f4_mypage69_payload() -> io::Result<Vec<u8>> {
    let mut payload = kr_wire::write_uint(0, kr_wire::Width::U16).map_err(io::Error::other)?;
    payload.extend(kr_wire::write_uint(0, kr_wire::Width::U8).map_err(io::Error::other)?);
    payload.extend(kr_wire::write_uint(0, kr_wire::Width::U8).map_err(io::Error::other)?);
    payload.extend(kr_wire::write_uint(0, kr_wire::Width::U8).map_err(io::Error::other)?);
    Ok(payload)
}

/// Validate a bounded C→S 109 request and return its next per-connection count.
pub fn validate_f4_shop20_request(body: &[u8], count: u8) -> io::Result<u8> {
    validate_f4_shop20_request_with_mode(body, count, false)
}

fn validate_f4_shop20_request_with_mode(body: &[u8], count: u8, unlimited: bool) -> io::Result<u8> {
    if !unlimited && count >= 8 {
        return Err(io::Error::other("native F4 shop 20 budget"));
    }
    kr_wire::kr00967::f4_shop_mypage::validate_shop109(body)
        .map_err(|_| io::Error::other("native F4 shop 109 shape"))?;
    if unlimited {
        Ok(count.saturating_add(1))
    } else {
        count
            .checked_add(1)
            .ok_or_else(|| io::Error::other("native F4 shop 20 budget"))
    }
}

/// Validate a bounded C→S 69 request and return its next per-connection count.
pub fn validate_f4_mypage69_request(body: &[u8], count: u8) -> io::Result<u8> {
    validate_f4_mypage69_request_with_mode(body, count, false)
}

fn validate_f4_mypage69_request_with_mode(
    body: &[u8],
    count: u8,
    unlimited: bool,
) -> io::Result<u8> {
    if !unlimited && count >= 8 {
        return Err(io::Error::other("native F4 MyPage 69 budget"));
    }
    kr_wire::kr00967::f4_shop_mypage::MyPageSelect69::decode(body)
        .map_err(|_| io::Error::other("native F4 MyPage 69 shape"))?;
    if unlimited {
        Ok(count.saturating_add(1))
    } else {
        count
            .checked_add(1)
            .ok_or_else(|| io::Error::other("native F4 MyPage 69 budget"))
    }
}

pub(super) async fn current_account_profile_fields(
    driver: &Driver,
    resources: &Resources,
) -> (u16, u32) {
    let Some(service) = resources.account_service.as_ref() else {
        return (1, 0);
    };
    let Some(player_id) = driver
        .authorities()
        .first()
        .map(|authority| authority.player().player_id)
    else {
        return (1, 0);
    };
    let Ok(profile) = service.profile_get(player_id).await else {
        return (1, 0);
    };
    let unlock_all = resources.is_unlock_all();
    let level = display_level_u16(
        u16::try_from(profile.level.max(1)).unwrap_or(u16::MAX),
        unlock_all,
    );
    let raw_lucci = kr_wire::kr00967::wire_lucci_u32(profile.lucci).unwrap_or(0);
    let lucci = display_lucci_u32(raw_lucci, unlock_all);
    (level, lucci)
}

async fn player_bag_pages(resources: &Resources, player: i64) -> u16 {
    if !resources.is_unlock_all()
        && let Some(service) = resources.account_service.as_ref()
    {
        return service
            .bag_pages(player)
            .await
            .unwrap_or(STANDARD_BAG_PAGES);
    }
    effective_bag_pages(resources.is_unlock_all())
}

async fn current_account_local_profile_fields(
    driver: &Driver,
    resources: &Resources,
) -> Vec<(u16, u32, u16)> {
    let authorities = driver.authorities();
    let unlock_all = resources.is_unlock_all();
    let bag_pages = effective_bag_pages(unlock_all);
    let default_level = display_level_u16(1, unlock_all);
    let default_lucci = display_lucci_u32(0, unlock_all);
    if authorities.is_empty() {
        return vec![(default_level, default_lucci, bag_pages)];
    }
    let Some(service) = resources.account_service.as_ref() else {
        return vec![(default_level, default_lucci, bag_pages); authorities.len()];
    };
    let mut rows = Vec::with_capacity(authorities.len());
    for authority in authorities {
        let player_id = authority.player().player_id;
        let (level, lucci) = match service.profile_get(player_id).await {
            Ok(profile) => {
                let raw = kr_wire::kr00967::wire_lucci_u32(profile.lucci).unwrap_or(0);
                (
                    display_level_u16(
                        u16::try_from(profile.level.max(1)).unwrap_or(u16::MAX),
                        unlock_all,
                    ),
                    display_lucci_u32(raw, unlock_all),
                )
            }
            Err(_) => (default_level, default_lucci),
        };
        rows.push((level, lucci, player_bag_pages(resources, player_id).await));
    }
    rows
}

async fn current_account_lucci(driver: &Driver, resources: &Resources) -> u32 {
    current_account_profile_fields(driver, resources).await.1
}

pub(super) async fn emit_f4_profile_23(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    stage: &'static str,
) -> io::Result<()> {
    if !resources.emit_f4_profile_23 {
        return Ok(());
    }
    if resources.allow_f4_shop_521_746 || resources.player_full_game_mode {
        let players = current_account_local_profile_fields(driver, resources).await;
        let (level, lucci, bag_pages) = players.first().copied().unwrap_or((
            1,
            0,
            kr_wire::kr00967::f4_shop_mypage::DEFAULT_PROFILE_23_BAG_PAGES,
        ));
        let body = kr_wire::kr00967::f4_shop_mypage::encode_profile_23_local_players(&players)?;
        driver.lobby_reply(lane, send, 23, &body).await?;
        let _ = resources.events.try_send(serde_json::json!({
            "event": "native_tls_f4_profile_23_written",
            "stage": stage,
            "single_player": players.len() == 1,
            "local_players": players.len(),
            "level": level,
            "lucci": lucci,
            "bag_pages": bag_pages,
        }));
        return Ok(());
    }
    let mut body = kr_wire::write_uint(0, kr_wire::Width::U8).map_err(io::Error::other)?;
    body.extend(kr_wire::write_uint(0, kr_wire::Width::U8).map_err(io::Error::other)?);
    body.extend(kr_wire::write_uint(0, kr_wire::Width::U32).map_err(io::Error::other)?);
    driver.lobby_reply(lane, send, 23, &body).await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_f4_profile_23_written",
        "stage": stage,
    }));
    Ok(())
}

async fn emit_f4_shop_profile_23(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    stage: &'static str,
) -> io::Result<()> {
    if !resources.emit_f4_profile_23 || !resources.allow_f4_shop_521_746 {
        return Ok(());
    }
    let players = current_account_local_profile_fields(driver, resources).await;
    let (level, lucci, bag_pages) = players.first().copied().unwrap_or((
        1,
        0,
        kr_wire::kr00967::f4_shop_mypage::DEFAULT_PROFILE_23_BAG_PAGES,
    ));
    let body = kr_wire::kr00967::f4_shop_mypage::encode_profile_23_local_players(&players)?;
    driver.lobby_reply(lane, send, 23, &body).await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_f4_profile_23_written",
        "stage": stage,
        "single_player": players.len() == 1,
        "local_players": players.len(),
        "level": level,
        "lucci": lucci,
        "bag_pages": bag_pages,
    }));
    Ok(())
}

async fn maybe_emit_f4_sys_item_51(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    sent: &mut bool,
) -> io::Result<()> {
    if !resources.allow_f4_shop_521_746 || *sent {
        return Ok(());
    }
    let fallback_packets;
    let packets: &[Vec<u8>] = match &resources.shop_ssi1_catalog {
        Some(cat) if !cat.sys_item_51_packets().is_empty() => cat.sys_item_51_packets(),
        _ => {
            // Standalone BoomServer (S1) has no local client `fxstock*.ini`,
            // yet Time Shop (`TLShop` `S->C 612`) needs `CSysItem` metadata for
            // its 6 built-in fishing rod/bait items to render icons and prices.
            let default_items = [
                (151_348u32, &b"Icon/Fishing01_Rod"[..], &b"Basic Rod"[..]),
                (
                    151_349u32,
                    &b"Icon/Fishing02_Rod"[..],
                    &b"Apprentice Rod"[..],
                ),
                (151_350u32, &b"Icon/Fishing01_Bait"[..], &b"Orange Bait"[..]),
                (151_351u32, &b"Icon/Fishing02_Bait"[..], &b"Shrimp Bait"[..]),
                (151_352u32, &b"Icon/Fishing03_Bait"[..], &b"Worm Bait"[..]),
                (151_705u32, &b"Icon/Fishing03_Rod"[..], &b"Pro Rod"[..]),
            ]
            .into_iter()
            .map(
                |(item_id, icon, name)| kr_wire::kr00967::f4_shop_mypage::SysItemCatalogRecord {
                    item_id,
                    item_type: 0x46,
                    icon: icon.to_vec(),
                    field_56: 0,
                    field_68: 0,
                    field_80: 0,
                    name: name.to_vec(),
                    rarity_grade: 0,
                    field_128: 0,
                    field_140: 0,
                },
            )
            .collect::<Vec<_>>();
            fallback_packets =
                kr_wire::kr00967::f4_shop_mypage::encode_sys_item_catalog_51_packets(
                    &default_items,
                    1500,
                )?;
            &fallback_packets
        }
    };
    if packets.is_empty() {
        return Ok(());
    }
    let mut total_bytes = 0usize;
    for payload in packets {
        total_bytes += payload.len();
        driver
            .lobby_reply(
                lane,
                send,
                kr_wire::kr00967::f4_shop_mypage::SYS_ITEM_CATALOG_S2C_OPCODE,
                payload,
            )
            .await?;
    }
    *sent = true;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_f4_sys_item_51_emitted",
        "packets": packets.len(),
        "bytes": total_bytes,
    }));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn emit_f4_inventory_313(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    local_idx: u8,
    sys_item_id: u32,
    quantity: u32,
    stage: &'static str,
) -> io::Result<()> {
    use kr_wire::kr00967::inventory::{Inventory313, Inventory313Lookup, InventoryTail};

    let tail = Inventory313Lookup {
        d: 0,
        e: 255, // 0xFF = unequipped bag slot in sub_117E750
        f: 0,
        tail: InventoryTail(Vec::new()),
    }
    .encode()?;
    let payload = Inventory313 {
        a: local_idx,
        b: sys_item_id,
        c: quantity.max(1),
        tail,
    }
    .encode()?;
    driver
        .lobby_reply(lane, send, Inventory313::OPCODE, &payload)
        .await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_f4_inventory_313_emitted",
        "stage": stage,
        "local_idx": local_idx,
        "sys_item_id": sys_item_id,
        "quantity": quantity.max(1),
        "bytes": payload.len(),
    }));
    Ok(())
}

const BOMB_SLOTS: [&str; kr_wire::kr00967::f4_shop_mypage::PERMANENT_BOMB_SLOTS] =
    ["kr-slot-t14-0", "kr-slot-t14-1"];

async fn persist_bomb_change(
    player_id: i64,
    resources: &Resources,
    change: kr_wire::kr00967::f4_shop_mypage::BombChange,
) -> bool {
    let (Some(cat), Some(service), Some(&slot)) = (
        resources.shop_ssi1_catalog.as_deref(),
        resources.account_service.as_ref(),
        BOMB_SLOTS.get(change.slot as usize),
    ) else {
        return false;
    };
    if change.local != 0 || !cat.is_bomb(change.item) {
        return false;
    }
    let Ok(equipped) = service.equipped_list(player_id).await else {
        return false;
    };
    for eq in equipped {
        if cat.native_sys_id(&eq.sku_id) == Some(change.item) {
            return eq.slot == slot
                && (change.equip || service.unequip_slot(player_id, slot).await == Ok(true));
        }
    }
    if !change.equip {
        return false;
    }
    let Ok(items) = service.inventory_list(player_id).await else {
        return false;
    };
    let Some(item) = items
        .iter()
        .find(|i| i.active && cat.native_sys_id(&i.sku_id) == Some(change.item))
    else {
        return false;
    };
    service
        .equip_native_item(player_id, &item.sku_id, slot)
        .await
        .is_ok()
}

struct BagSnapshot {
    payload: Vec<u8>,
    emitted: usize,
    bombs: [u32; BOMB_SLOTS.len()],
}

// 00967 uses an OLE DATE for the permanent flag (year >= 2100,
// 11CB740) and an independent whole-hour countdown (11CB780).
fn inventory_expiry(end: Option<i64>, now: i64) -> ([u8; 8], u32) {
    const PERMANENT: f64 = 73_051.0; // 2100-01-01
    match end {
        None => (PERMANENT.to_le_bytes(), 2_400_000),
        Some(end) => {
            let date = 25_569.0 + end as f64 / 86_400.0;
            let hours = (end.saturating_sub(now).max(0) as u64).div_ceil(3600);
            (date.to_le_bytes(), hours.min(i32::MAX as u64) as u32)
        }
    }
}

async fn build_f4_inventory_224_payload(
    player_id: i64,
    resources: &Resources,
) -> io::Result<Option<BagSnapshot>> {
    use kr_wire::kr00967::inventory::{Inventory224, InventoryItemGroup, ItemRecord11CE930};

    if !resources.allow_f4_shop_521_746 {
        return Ok(None);
    }
    let Some(cat) = resources.shop_ssi1_catalog.as_deref() else {
        return Ok(None);
    };
    let Some(service) = resources.account_service.as_ref() else {
        return Ok(None);
    };
    let Ok(items) = service.inventory_list(player_id).await else {
        return Ok(None);
    };
    let mut bombs = [0; BOMB_SLOTS.len()];
    let equipped_by_sku: std::collections::HashMap<String, u8> = service
        .equipped_list(player_id)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter_map(|eq| {
            // 654 supplies the order; 224 must also set the native DIYBomb marker.
            if let Some(id) = cat.native_sys_id(&eq.sku_id)
                && cat.is_bomb(id)
            {
                if let Some(idx) = BOMB_SLOTS.iter().position(|&s| s == eq.slot)
                    && items.iter().any(|i| i.active && i.sku_id == eq.sku_id)
                {
                    bombs[idx] = id;
                }
                return None;
            }
            if cat
                .native_sys_id(&eq.sku_id)
                .is_some_and(|id| cat.uses_cosmetic_subslot(id))
                && !eq.slot.starts_with("kr-slot-t")
            {
                return None;
            }
            let slot_idx = eq
                .slot
                .strip_prefix("kr-slot-")
                .and_then(|s| s.rsplit('-').next())
                .and_then(|s| s.parse::<u8>().ok())?;
            Some((eq.sku_id, slot_idx))
        })
        .collect();
    let equipped_pet_sys_id = {
        service
            .get_or_init_player_pets(player_id, false)
            .await
            .ok()
            .and_then(|pets| pets.into_iter().find(|p| p.equipped).map(|p| p.pet_sys_id))
    };
    // S→C 224 resets the bag, including when empty. Session entitlements are not ownership.
    let now = crate::account_serving::LoadedShopSsi1Catalog::now_unix_secs();
    let mut records = Vec::with_capacity(items.len());
    for item in items.into_iter().filter(|i| i.active) {
        let sys_item_id = if let Some(item_key) = item
            .sku_id
            .strip_prefix("kr-item-")
            .and_then(|s| s.parse::<u32>().ok())
        {
            cat.sys_item_id(item_key).or(match item_key {
                3_500_003 | 1_600_438 => Some(50_001),
                1_600_439 => Some(50_002),
                1_600_441 => Some(50_004),
                94 => Some(10_008),
                700_135 | 5_100_000 => Some(150_552),
                5_100_001 => Some(150_512),
                3_700_053 | 1_600_451 => Some(76_000),
                1_600_376 => Some(151_320),
                1_600_377 => Some(151_348),
                1_600_281 | 600_001 => Some(600_001),
                1_600_283 | 610_001 => Some(610_001),
                1_600_284 | 610_002 | 1_501_523 => Some(610_002),
                1_600_285 | 610_003 | 1_500_610 => Some(610_003),
                1_600_286 | 610_004 | 1_500_611 => Some(610_004),
                1_600_287 | 610_005 | 1_501_524 => Some(610_005),
                1_600_382 | 151_419 | 1_501_674 | 5_100_071 => Some(151_419),
                _ => None,
            })
        } else if let Some(char_idx) = item
            .sku_id
            .strip_prefix("character.")
            .and_then(|s| s.parse::<u32>().ok())
        {
            cat.bomber_unlock_sys_ids()
                .get(char_idx.saturating_sub(2) as usize)
                .copied()
        } else {
            item.sku_id
                .strip_prefix("kr-sysitem-")
                .and_then(|s| s.parse::<u32>().ok())
        };
        let Some(sys_item_id) = sys_item_id else {
            continue;
        };
        if bag_page_increment(sys_item_id) != 0 {
            continue;
        }
        let qty = u32::try_from(item.quantity.max(1)).unwrap_or(u32::MAX);
        // 0x11862A0 only returns registered items marked 249 to the bag on removal.
        let equip_slot: u8 = if sys_item_id != 0 && bombs.contains(&sys_item_id) {
            249
        } else if cat.uses_cosmetic_subslot(sys_item_id) {
            equipped_by_sku.get(&item.sku_id).copied().unwrap_or(255)
        } else if equipped_pet_sys_id == Some(sys_item_id)
            || equipped_by_sku.contains_key(&item.sku_id)
        {
            0
        } else {
            255
        };
        let (raw8, d) = inventory_expiry(item.expires_at, now);
        records.push(ItemRecord11CE930 {
            a: sys_item_id,
            b: u16::from(equip_slot),
            c: qty,
            text: String::new(),
            raw8,
            d,
            e: 0,
        });
    }
    if resources.is_unlock_all() {
        // 224 also feeds the character picker. Only advertise missing
        // character rights in avatar slots (never 255, the bag). Several
        // stock rows can refer to one character. Keep owned items intact.
        let (raw8, d) = inventory_expiry(None, now);
        let mut seen: std::collections::HashSet<_> = records
            .iter()
            .filter_map(|item| cat.sys_items_by_id.get(&item.a))
            .filter(|rec| rec.item_type == 16)
            .map(|rec| rec.field_56)
            .collect();
        for id in cat.bomber_unlock_sys_ids() {
            let Some(rec) = cat.sys_items_by_id.get(id) else {
                continue;
            };
            if rec.field_56 < 8 || !seen.insert(rec.field_56) {
                continue;
            }
            records.push(ItemRecord11CE930 {
                a: *id,
                b: if rec.field_56 <= 11 {
                    144 + rec.field_56 as u16
                } else {
                    144
                },
                c: 1,
                text: String::new(),
                raw8,
                d,
                e: 0,
            });
        }
    }
    let emitted = records.len();
    let payload = Inventory224 {
        groups: vec![InventoryItemGroup {
            selector: 0,
            items: records,
        }],
    }
    .encode()?;
    Ok(Some(BagSnapshot {
        payload,
        emitted,
        bombs,
    }))
}

async fn sync_f4_owned_inventory_313(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    stage: &'static str,
) -> io::Result<()> {
    use kr_wire::kr00967::inventory::Inventory224;

    let Some(player_id) = driver
        .authorities()
        .first()
        .map(|authority| authority.player().player_id)
    else {
        return Ok(());
    };
    let Some(BagSnapshot {
        payload,
        emitted,
        bombs,
    }) = build_f4_inventory_224_payload(player_id, resources).await?
    else {
        return Ok(());
    };
    driver
        .lobby_reply(lane, send, Inventory224::OPCODE, &payload)
        .await?;
    let slots = kr_wire::kr00967::f4_shop_mypage::bomb_slots_654(0, bombs)?;
    driver
        .lobby_reply(
            lane,
            send,
            kr_wire::kr00967::f4_shop_mypage::BOMB_SLOTS_S2C,
            &slots,
        )
        .await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_f4_inventory_synced",
        "stage": stage,
        "emitted": emitted,
        "bytes": payload.len(),
    }));
    Ok(())
}

pub(super) async fn persist_f4_equip_770_for_player(
    player_id: i64,
    resources: &Resources,
    body: &[u8],
) -> Option<(u32, u32, u8, u8, bool)> {
    if body.len() < 6 {
        return None;
    }
    let cat = resources.shop_ssi1_catalog.as_deref()?;
    let service = resources.account_service.as_ref()?;
    let group_count = usize::from(body[1] ^ 0x5a);
    if group_count == 0 || group_count > 16 {
        return None;
    }
    let mut off = 2usize;
    let mut last_result: Option<(u32, u32, u8, u8, bool)> = None;
    for _ in 0..group_count {
        if off + 2 > body.len() {
            return last_result;
        }
        let group_key = body[off] ^ 0x5a;
        let slot_count = usize::from(body[off + 1] ^ 0x5a);
        off += 2;
        if slot_count > 32 {
            return last_result;
        }
        for _ in 0..slot_count {
            if off + 2 > body.len() {
                return last_result;
            }
            let slot_idx = body[off] ^ 0x5a;
            let item_count = body[off + 1] ^ 0x5a;
            off += 2;
            let slot = if group_key == 0 {
                format!("kr-slot-{slot_idx}")
            } else {
                format!("kr-slot-{group_key}-{slot_idx}")
            };
            if item_count == 0 {
                let removed = service.unequip_slot(player_id, &slot).await.is_ok();
                if group_key != 0 {
                    let _ = service
                        .unequip_slot(player_id, &format!("kr-slot-{slot_idx}"))
                        .await;
                }
                last_result = Some((0, 0, slot_idx, 0, removed));
                continue;
            }
            if usize::from(item_count) > 16
                || off.saturating_add(usize::from(item_count) * 4) > body.len()
            {
                return last_result;
            }
            for item_ord in 0..usize::from(item_count) {
                let sys_item_id = kr_wire::read_uint(&body[off..off + 4], kr_wire::Width::U32)
                    .ok()
                    .and_then(|v| u32::try_from(v).ok())
                    .unwrap_or(0);
                off += 4;
                // 770 groups several cosmetics together; only 512 has their native slots.
                // Both can echo session characters; never auto-buy them on close.
                if cat.is_bomb(sys_item_id)
                    || cat.uses_cosmetic_subslot(sys_item_id)
                    || (resources.is_unlock_all()
                        && cat.bomber_unlock_sys_ids().contains(&sys_item_id))
                {
                    continue;
                }
                let sub_slot = if item_ord == 0 {
                    slot.clone()
                } else {
                    format!("{slot}-{item_ord}")
                };
                let mut candidate_keys = cat.all_item_keys_for_sys_item_id(sys_item_id);
                let extra_keys: &[u32] = match sys_item_id {
                    600_001 => &[1_600_281, 600_001],
                    50_001 => &[3_500_003, 1_600_438],
                    151_348 => &[1_600_377],
                    _ => &[],
                };
                for &ek in extra_keys {
                    if !candidate_keys.contains(&ek) {
                        candidate_keys.push(ek);
                    }
                }
                let mut persisted = false;
                let mut chosen_key = candidate_keys.first().copied().unwrap_or(sys_item_id);
                for cand_key in &candidate_keys {
                    let sku_id = format!("kr-item-{cand_key}");
                    if service
                        .equip_native_item(player_id, &sku_id, &sub_slot)
                        .await
                        .is_ok()
                    {
                        persisted = true;
                        chosen_key = *cand_key;
                        break;
                    }
                }
                if !persisted {
                    let sys_sku = format!("kr-sysitem-{sys_item_id}");
                    if service
                        .equip_native_item(player_id, &sys_sku, &sub_slot)
                        .await
                        .is_ok()
                    {
                        persisted = true;
                        chosen_key = sys_item_id;
                    }
                }
                if !persisted && resources.is_unlock_all() {
                    let idem = format!("unlock770-p{player_id}-k{chosen_key}");
                    let _ = service
                        .purchase_native_lucci_cart(
                            player_id,
                            vec![crate::accounts::NativeCartLine {
                                rental_days: 0,
                                item_key: chosen_key,
                                bundle_quantity: 1,
                                lucci_cost: 0,
                                cash_cost: 0,
                            }],
                            &idem,
                        )
                        .await;
                    let sku_id = format!("kr-item-{chosen_key}");
                    if service
                        .equip_native_item(player_id, &sku_id, &sub_slot)
                        .await
                        .is_ok()
                    {
                        persisted = true;
                    }
                }
                if !candidate_keys.is_empty() || (600_001..=600_094).contains(&sys_item_id) {
                    last_result = Some((sys_item_id, chosen_key, slot_idx, item_count, persisted));
                }
            }
        }
    }
    last_result
}

/// Persist one native KR `CAvatarEquip::Serialize` commit (`C->S 512` / `0x200` @ `0x868683`,
/// `0x1071E01`, `0x11755D2`, `0x1318588` -> `0x1183E60`):
/// `(u8 stage_mode, u8 local_idx, u16 change_count, change_count × (u16 sub_slot, u32 sys_item_id), [u8, u8])`
/// where `sub_slot == 255` (`0x00FF`) means unequip `sys_item_id` and `sub_slot < 255` means equip into `sub_slot`.
pub(super) async fn persist_f4_equip_512_for_player(
    player_id: i64,
    resources: &Resources,
    body: &[u8],
) -> Option<(u32, u32, u8, u8, bool)> {
    persist_f4_changes(player_id, resources, body, None).await
}

async fn persist_f4_changes(
    player_id: i64,
    resources: &Resources,
    body: &[u8],
    profile_switch: Option<&[u32]>,
) -> Option<(u32, u32, u8, u8, bool)> {
    if body.len() < 4 {
        return None;
    }
    let cat = resources.shop_ssi1_catalog.as_deref()?;
    let service = resources.account_service.as_ref()?;
    let _stage_mode = kr_wire::read_uint(&body[0..1], kr_wire::Width::U8).ok()?;
    let _local_idx = kr_wire::read_uint(&body[1..2], kr_wire::Width::U8).ok()?;
    let change_count =
        usize::try_from(kr_wire::read_uint(&body[2..4], kr_wire::Width::U16).ok()?).ok()?;
    if change_count == 0
        || change_count > 64
        || 4usize.saturating_add(change_count * 6) > body.len()
    {
        return None;
    }
    // Require a shared, known cosmetic in both reports of the same close.
    // A stale/unrelated list is not evidence of an intentional removal.
    let correlated = profile_switch.is_some_and(|retained| {
        body[4..4 + change_count * 6]
            .as_chunks::<6>()
            .0
            .iter()
            .any(|change| {
                kr_wire::read_uint(&change[2..], kr_wire::Width::U32).is_ok_and(|id| {
                    let id = id as u32;
                    cat.uses_cosmetic_subslot(id) && retained.contains(&id)
                })
            })
    });
    let mut last_result: Option<(u32, u32, u8, u8, bool)> = None;
    for i in 0..change_count {
        let off = 4 + i * 6;
        let sub_slot =
            u16::try_from(kr_wire::read_uint(&body[off..off + 2], kr_wire::Width::U16).ok()?)
                .ok()?;
        let sys_item_id =
            u32::try_from(kr_wire::read_uint(&body[off + 2..off + 6], kr_wire::Width::U32).ok()?)
                .ok()?;
        // Switching avatars clears gear in the preview. Ignore those removals
        // and temporary rights but keep explicit equips from the same visit.
        if let Some(retained) = profile_switch {
            if !cat.uses_cosmetic_subslot(sys_item_id) {
                continue;
            }
            if sub_slot >= 255 {
                // 512 alone cannot distinguish the preview reset from a
                // deliberate removal made before opening the character picker.
                let decoration = cat
                    .sys_items_by_id
                    .get(&sys_item_id)
                    .is_some_and(|r| matches!(r.item_type, 5 | 6));
                if sub_slot != 255 || !decoration || !correlated || retained.contains(&sys_item_id)
                {
                    continue;
                }
            }
        }
        // The closing 512 reports a generic bomb sub-slot (249), not the DIYBomb index.
        if cat.is_bomb(sys_item_id)
            || (resources.is_unlock_all() && cat.bomber_unlock_sys_ids().contains(&sys_item_id))
        {
            continue;
        }
        let mut candidate_keys = cat.all_item_keys_for_sys_item_id(sys_item_id);
        let extra_keys: &[u32] = match sys_item_id {
            600_001 => &[1_600_281, 600_001],
            50_001 => &[3_500_003, 1_600_438],
            151_348 => &[1_600_377],
            10_008 => &[94],
            150_552 => &[700_135, 5_100_000],
            150_512 => &[5_100_001],
            76_000 => &[3_700_053, 1_600_451],
            151_320 => &[1_600_376],
            _ => &[],
        };
        for &ek in extra_keys {
            if !candidate_keys.contains(&ek) {
                candidate_keys.push(ek);
            }
        }
        let is_pet = cat
            .sys_items_by_id
            .get(&sys_item_id)
            .is_some_and(|r| r.item_type == 59)
            || (600_001..=600_094).contains(&sys_item_id);
        if sub_slot >= 255 {
            let mut persisted = false;
            // 512 can equip the replacement before removing the previous Pet.
            // As for clothes, only clear a slot still occupied by this exact item.
            let mut cand_skus: Vec<String> = candidate_keys
                .iter()
                .map(|k| format!("kr-item-{k}"))
                .collect();
            cand_skus.push(format!("kr-sysitem-{sys_item_id}"));
            if let Ok(eq_list) = service.equipped_list(player_id).await {
                for eq in eq_list {
                    if cand_skus.iter().any(|s| s == &eq.sku_id) {
                        persisted |= service
                            .unequip_slot(player_id, &eq.slot)
                            .await
                            .unwrap_or(false);
                    }
                }
            }
            last_result = Some((sys_item_id, 0, if is_pet { 3 } else { 0 }, 0, persisted));
        } else {
            let item_type = candidate_keys
                .iter()
                .find_map(|&k| lookup_fxstock_meta(cat, k).map(|m| u32::from(m.item_type)))
                .unwrap_or(sys_item_id);
            let slot_name = if is_pet {
                "kr-slot-3".to_string()
            } else {
                format!("kr-slot-t{item_type}-{sub_slot}")
            };
            let mut persisted = false;
            let mut chosen_key = candidate_keys.first().copied().unwrap_or(sys_item_id);
            for cand_key in &candidate_keys {
                let sku_id = format!("kr-item-{cand_key}");
                if service
                    .equip_native_item(player_id, &sku_id, &slot_name)
                    .await
                    .is_ok()
                {
                    persisted = true;
                    chosen_key = *cand_key;
                    break;
                }
            }
            if !persisted {
                let sys_sku = format!("kr-sysitem-{sys_item_id}");
                if service
                    .equip_native_item(player_id, &sys_sku, &slot_name)
                    .await
                    .is_ok()
                {
                    persisted = true;
                    chosen_key = sys_item_id;
                }
            }
            if !persisted && profile_switch.is_none() && resources.is_unlock_all() {
                let idem = format!("unlock512-p{player_id}-k{chosen_key}");
                let _ = service
                    .purchase_native_lucci_cart(
                        player_id,
                        vec![crate::accounts::NativeCartLine {
                            rental_days: 0,
                            item_key: chosen_key,
                            bundle_quantity: 1,
                            lucci_cost: 0,
                            cash_cost: 0,
                        }],
                        &idem,
                    )
                    .await;
                let sku_id = format!("kr-item-{chosen_key}");
                if service
                    .equip_native_item(player_id, &sku_id, &slot_name)
                    .await
                    .is_ok()
                {
                    persisted = true;
                }
            }
            let reported_slot = if is_pet {
                3
            } else {
                u8::try_from(sub_slot).unwrap_or(0)
            };
            last_result = Some((sys_item_id, chosen_key, reported_slot, 1, persisted));
        }
    }
    last_result
}

async fn handle_f4_equip_512(
    driver: &Driver,
    resources: &Resources,
    body: &[u8],
    count: u8,
) -> io::Result<serde_json::Value> {
    if let Some(player_id) = driver
        .authorities()
        .first()
        .map(|authority| authority.player().player_id)
        && let Some((sys_item_id, item_key, slot_idx, equip_flag, persisted)) =
            persist_f4_equip_512_for_player(player_id, resources, body).await
    {
        return Ok(serde_json::json!({
            "event": "native_tls_f4_equip_770_persisted",
            "opcode": 512,
            "count": count,
            "player_id": player_id,
            "sys_item_id": sys_item_id,
            "item_key": item_key,
            "slot_idx": slot_idx,
            "equip_flag": equip_flag,
            "persisted": persisted,
        }));
    }
    Ok(serde_json::json!({
        "event": "native_tls_f4_shop_followup_observed",
        "opcode": 512,
        "bytes": body.len(),
        "count": count,
    }))
}

/// Persist one native KR MyPage equip commit (`C->S 770`, 10-byte payload:
/// 6 XOR-0x5a bytes `[a0, count, a2, slot_idx, a4, equip_flag]` + XOR-0x9553ca96 `u32 sys_item_id`).
async fn handle_f4_equip_770(
    driver: &Driver,
    resources: &Resources,
    body: &[u8],
    count: u8,
) -> io::Result<serde_json::Value> {
    if let Some(player_id) = driver
        .authorities()
        .first()
        .map(|authority| authority.player().player_id)
        && let Some((sys_item_id, item_key, slot_idx, equip_flag, persisted)) =
            persist_f4_equip_770_for_player(player_id, resources, body).await
    {
        return Ok(serde_json::json!({
            "event": "native_tls_f4_equip_770_persisted",
            "count": count,
            "player_id": player_id,
            "sys_item_id": sys_item_id,
            "item_key": item_key,
            "slot_idx": slot_idx,
            "equip_flag": equip_flag,
            "persisted": persisted,
        }));
    }
    Ok(serde_json::json!({
        "event": "native_tls_f4_shop_followup_observed",
        "opcode": 770,
        "bytes": body.len(),
        "count": count,
    }))
}

/// Emit one opt-in F5 CHOCO `S->C 730` (`mode=200, sub=0`, `P_RES_CHOCO_EVENT` `[0, 0]`)
/// on lobby entry when `enable_b4_live_probe` is active.
async fn emit_b4_choco_730_ready(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
) -> io::Result<()> {
    if !resources.enable_b4_live_probe {
        return Ok(());
    }
    let body = [0x5au8, 0x5au8]; // P_RES_CHOCO_EVENT: two u8(0) XOR 0x5a
    driver
        .lobby_object_reply(
            lane,
            send,
            kr_wire::kr00967::f5_choco_commands::CHOCO_PACKET_TYPE,
            0,
            &body,
        )
        .await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_b4_f5_choco_730_emitted",
        "opcode": kr_wire::kr00967::f5_choco_commands::CHOCO_PACKET_TYPE,
        "subtype": 0,
        "bytes": body.len(),
    }));
    Ok(())
}

/// Resolve connected lobby users (names + optional DB level) and emit opt-in
/// `S->C 69` (`CUserMap::OnUserList`, `0x00D2F670`) when `enable_b4_live_probe` is active.
pub(super) async fn emit_b4_lobby_user_list_69(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    lobby_users: &[crate::room_service::LobbyUser],
) -> io::Result<Vec<(Vec<u8>, u16)>> {
    if !resources.enable_b4_live_probe {
        return Ok(Vec::new());
    }
    let mut resolved: Vec<(Vec<u8>, u16)> = Vec::with_capacity(lobby_users.len());
    let mut intros: Vec<(Vec<u8>, u8)> = Vec::with_capacity(lobby_users.len());
    let unlock_all = resources.is_unlock_all();
    for user in lobby_users {
        let mut level = display_level_u16(1, unlock_all);
        let mut intro = (Vec::new(), 0u8);
        if let (Some(pid), Some(service)) = (user.player_id, resources.account_service.as_ref()) {
            if let Ok(profile) = service.profile_get(pid).await
                && let Ok(wire_lv) = kr_wire::kr00967::wire_level_u16(profile.level)
            {
                level = display_level_u16(wire_lv, unlock_all);
            }
            if let Ok(ext) = service.profile_ext_get(pid).await
                && !ext.self_intro.is_empty()
            {
                intro = (ext.self_intro, ext.show_self_intro);
            }
        }
        resolved.push((user.name.clone(), level));
        intros.push(intro);
    }
    let entries: Vec<kr_wire::kr00967::LobbyUserSimpleEntry<'_>> = resolved
        .iter()
        .zip(&intros)
        .map(|((name, level), (self_intro, show_self_intro))| {
            kr_wire::kr00967::LobbyUserSimpleEntry {
                name: name.as_slice(),
                level: *level,
                self_intro: self_intro.as_slice(),
                show_self_intro: *show_self_intro,
            }
        })
        .collect();
    let body = kr_wire::kr00967::lobby_user_list69_with_intro(&entries)?;
    driver.lobby_reply(lane, send, 69, &body).await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_b4_lobby_user_list_69_sent",
        "opcode": 69,
        "users": resolved.len(),
        "bytes": body.len(),
    }));
    Ok(resolved)
}

/// Emit one opt-in F6 `S->C 553` (`Stage553EventCandidate`, `0xE69D80`, 4 bytes)
/// right after `peer153` enters `CGameStage` when `enable_b4_live_probe` is active.
async fn emit_b4_f6_stage_553(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
) -> io::Result<()> {
    use kr_wire::kr00967::f6_events::Stage553EventCandidate;
    if !resources.enable_b4_live_probe {
        return Ok(());
    }
    let body = Stage553EventCandidate {
        flag_a: 0,
        value: 1,
        flag_b: 0,
    }
    .encode()
    .map_err(io::Error::other)?;
    driver
        .lobby_reply(lane, send, u32::from(Stage553EventCandidate::OPCODE), &body)
        .await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_b4_f6_stage_553_emitted",
        "opcode": Stage553EventCandidate::OPCODE,
        "bytes": body.len(),
    }));
    Ok(())
}

const SHOP_BUY_229_LAYOUT: kr_wire::kr00967::f4_shop_mypage::ShopBuy229Layout =
    kr_wire::kr00967::f4_shop_mypage::ShopBuy229Layout {
        item_preview: true,
        entries: false,
        gift_retry: None,
    };

async fn send_shop_buy_229_reject(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
) -> io::Result<()> {
    use kr_wire::kr00967::f4_shop_mypage::{ShopBuy229, ShopBuy229Fields};
    let reject_payload = ShopBuy229 {
        result: 1,
        fields: ShopBuy229Fields::None,
    }
    .encode(SHOP_BUY_229_LAYOUT)?;
    driver
        .lobby_reply(lane, send, ShopBuy229::OPCODE, &reject_payload)
        .await
}

async fn send_shop_buy_229_ok(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    item_key: u32,
    unix_secs: u64,
) -> io::Result<usize> {
    use kr_wire::kr00967::f4_shop_mypage::{ShopBuy229, ShopBuy229Fields, WireSystemTime};
    let t = WireSystemTime::from_unix_secs(unix_secs);
    let words = [
        t.year,
        t.month,
        t.day_of_week,
        t.day,
        t.hour,
        t.minute,
        t.second,
        t.milliseconds,
    ];
    let reply_payload = ShopBuy229 {
        result: 0,
        fields: ShopBuy229Fields::Item {
            preview: Some((true, item_key)),
            words,
            entries: None,
        },
    }
    .encode(SHOP_BUY_229_LAYOUT)?;
    driver
        .lobby_reply(lane, send, ShopBuy229::OPCODE, &reply_payload)
        .await?;
    Ok(reply_payload.len())
}

#[allow(clippy::too_many_arguments)]
async fn commit_native_shop_lucci_buy(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    prefix: &str,
    item_key: u32,
    total_lucci: u64,
    count: u8,
    unix_secs: u64,
) -> io::Result<std::result::Result<Option<crate::accounts::PurchaseReceipt>, &'static str>> {
    let Some(service) = resources.account_service.as_ref() else {
        return Ok(Ok(None));
    };
    let Some(owner) = driver.authorities().first() else {
        return Ok(Ok(None));
    };
    let idem_key = format!(
        "{prefix}-c{}-k{}-n{}-t{unix_secs}",
        owner.connection(),
        item_key,
        count
    );
    match service
        .purchase_native_lucci_item(owner.player().player_id, item_key, total_lucci, &idem_key)
        .await
    {
        Ok(receipt) => Ok(Ok(Some(receipt))),
        Err(err) => {
            send_shop_buy_229_reject(driver, lane, send).await?;
            let reason = if matches!(
                err,
                crate::account_worker::Error::Backend(crate::accounts::Error::InsufficientFunds)
            ) {
                "insufficient_lucci"
            } else {
                "backend_error"
            };
            Ok(Err(reason))
        }
    }
}

async fn handle_f4_shop_506(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    body: &[u8],
    count: u8,
) -> io::Result<serde_json::Value> {
    use kr_wire::kr00967::f4_shop_mypage::ShopBuySingle506;

    let Ok(req) = ShopBuySingle506::decode(body) else {
        return Ok(serde_json::json!({
            "event": "native_tls_f4_shop_506_decode_failed",
            "bytes": body.len(),
            "count": count,
        }));
    };
    if req.currency != 1 {
        send_shop_buy_229_reject(driver, lane, send).await?;
        return Ok(serde_json::json!({
            "event": "native_tls_f4_shop_506_rejected",
            "reason": "unsupported_currency",
            "item_key": req.item_key,
            "currency": req.currency,
            "count": count,
        }));
    }
    let Some(price_lucci) = resources
        .shop_ssi1_catalog
        .as_deref()
        .and_then(|cat| cat.lucci_price(req.item_key))
    else {
        send_shop_buy_229_reject(driver, lane, send).await?;
        return Ok(serde_json::json!({
            "event": "native_tls_f4_shop_506_rejected",
            "reason": "unknown_item_key",
            "item_key": req.item_key,
            "currency": req.currency,
            "count": count,
        }));
    };

    let unix_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1_735_689_600, |duration| duration.as_secs());
    let receipt = match commit_native_shop_lucci_buy(
        driver,
        lane,
        send,
        resources,
        "native506",
        req.item_key,
        u64::from(price_lucci),
        count,
        unix_secs,
    )
    .await?
    {
        Ok(receipt) => receipt,
        Err(reason) => {
            return Ok(serde_json::json!({
                "event": "native_tls_f4_shop_506_rejected",
                "reason": reason,
                "item_key": req.item_key,
                "currency": req.currency,
                "total_lucci": price_lucci,
                "count": count,
            }));
        }
    };

    let reply_bytes = send_shop_buy_229_ok(driver, lane, send, req.item_key, unix_secs).await?;
    if let Some(receipt) = receipt {
        emit_lucci_135(driver, lane, send, resources, "shop_buy_506").await?;
        if resources.allow_f4_shop_521_746 {
            emit_cash_18(driver, lane, send, resources, "shop_buy_506").await?;
        }
        if let Some(sys_item_id) = resources
            .shop_ssi1_catalog
            .as_deref()
            .and_then(|cat| cat.sys_item_id(req.item_key))
        {
            emit_f4_inventory_313(
                driver,
                lane,
                send,
                resources,
                req.local_index,
                sys_item_id,
                1,
                "shop_buy_506",
            )
            .await?;
        }
        Ok(serde_json::json!({
            "event": "native_tls_f4_shop_506_replied",
            "item_key": req.item_key,
            "currency": req.currency,
            "lucci_spent": receipt.lucci_spent,
            "remain_lucci": receipt.profile.lucci,
            "ledger_id": receipt.ledger_id,
            "reply_bytes": reply_bytes,
            "count": count,
        }))
    } else {
        Ok(serde_json::json!({
            "event": "native_tls_f4_shop_506_replied",
            "item_key": req.item_key,
            "currency": req.currency,
            "price_lucci": price_lucci,
            "reply_bytes": reply_bytes,
            "count": count,
        }))
    }
}

static MAP_BOOKMARKS_IO_LOCK: Mutex<()> = Mutex::new(());

fn map_bookmarks_sidecar_path(resources: &Resources) -> Option<PathBuf> {
    let db = resources.database.as_deref()?;
    let mut os = db.as_os_str().to_os_string();
    os.push(".map-bookmarks.json");
    Some(PathBuf::from(os))
}

fn load_player_map_bookmarks(driver: &Driver, resources: &Resources) -> Vec<String> {
    let Some(player_id) = driver
        .authorities()
        .first()
        .map(|auth| auth.player().player_id)
    else {
        return Vec::new();
    };
    let Some(path) = map_bookmarks_sidecar_path(resources) else {
        return Vec::new();
    };
    let _guard = MAP_BOOKMARKS_IO_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let Ok(raw) = fs::read(&path) else {
        return Vec::new();
    };
    if raw.len() > 256 * 1024 {
        return Vec::new();
    }
    let Ok(mut map) = serde_json::from_slice::<std::collections::BTreeMap<i64, Vec<String>>>(&raw)
    else {
        return Vec::new();
    };
    let mut list = map.remove(&player_id).unwrap_or_default();
    list.truncate(50);
    list
}

fn save_player_map_bookmarks(player_id: i64, resources: &Resources, bookmarks: &[String]) {
    let Some(path) = map_bookmarks_sidecar_path(resources) else {
        return;
    };
    let _guard = MAP_BOOKMARKS_IO_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut map: std::collections::BTreeMap<i64, Vec<String>> = fs::read(&path)
        .ok()
        .filter(|raw| raw.len() <= 256 * 1024)
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default();
    if bookmarks.is_empty() {
        map.remove(&player_id);
    } else {
        map.insert(player_id, bookmarks.to_vec());
    }
    let Ok(mut json) = serde_json::to_vec(&map) else {
        return;
    };
    json.push(b'\n');
    let mut tmp_os = path.as_os_str().to_os_string();
    tmp_os.push(".tmp");
    let tmp_path = PathBuf::from(tmp_os);
    let _ = fs::remove_file(&tmp_path);
    if let Ok(mut file) = crate::platform::private_options()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
    {
        if std::io::Write::write_all(&mut file, &json).is_ok() && file.sync_all().is_ok() {
            drop(file);
            let _ = fs::rename(&tmp_path, &path);
        } else {
            drop(file);
            let _ = fs::remove_file(&tmp_path);
        }
    }
}

async fn handle_map_bookmark_update(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    bookmarks: &mut Vec<String>,
    add: bool,
    body: &[u8],
) -> io::Result<()> {
    let Ok(map_name) = kr_wire::kr00967::decode_map_bookmark_name(body) else {
        return Ok(());
    };
    if add {
        if !bookmarks.iter().any(|existing| existing == &map_name) && bookmarks.len() < 50 {
            bookmarks.push(map_name.clone());
        }
    } else {
        bookmarks.retain(|existing| existing != &map_name);
    }
    if let Some(player_id) = driver
        .authorities()
        .first()
        .map(|auth| auth.player().player_id)
    {
        save_player_map_bookmarks(player_id, resources, bookmarks);
    }
    let body336 = kr_wire::kr00967::encode_map_bookmarks336(bookmarks)?;
    driver.lobby_reply(lane, send, 336, &body336).await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_map_bookmarks_336_emitted",
        "action": if add { "add" } else { "remove" },
        "map_name": map_name,
        "count": bookmarks.len(),
    }));
    Ok(())
}

async fn handle_cash_inventory_locker(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    opcode: u32,
    body: &[u8],
) -> io::Result<()> {
    use kr_wire::kr00967::f4_shop_mypage::{
        CASH_INVENTORY_S2C_OPCODE, CashInventory580, encode_cash_inventory_404,
        validate_cash_inventory574,
    };
    if opcode == 574 {
        let _ = validate_cash_inventory574(body);
        return Ok(());
    }
    let sub_cmd = CashInventory580::decode(body).map_or(0, |req| req.sub_cmd);
    let reply = encode_cash_inventory_404(sub_cmd)?;
    driver
        .lobby_reply(lane, send, CASH_INVENTORY_S2C_OPCODE, &reply)
        .await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_cash_inventory_404_emitted",
        "sub_cmd": sub_cmd,
        "bytes": reply.len(),
    }));
    Ok(())
}

async fn emit_local_own291_refresh(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
) -> io::Result<()> {
    let mut payload = Vec::new();
    let mut count = 0usize;
    let unlock_all = resources.is_unlock_all();
    for owner in driver.authorities() {
        let name_wire = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)?;
        let mut level = display_level_u16(1, unlock_all);
        let mut permille = 0u32;
        let mut self_intro = Vec::new();
        let mut show_self_intro = 0u8;
        if let Some(service) = resources.account_service.as_ref() {
            if let Ok(profile) = service.profile_get(owner.player().player_id).await {
                let raw_lv = kr_wire::kr00967::wire_level_u16(profile.level).unwrap_or(1);
                level = display_level_u16(raw_lv, unlock_all);
                if let Ok(raw_exp) = u64::try_from(profile.exp) {
                    let exp_u64 = display_exp_u64(raw_exp, unlock_all);
                    permille = service.settings().policy().exp_permille_for(exp_u64);
                }
            }
            if let Ok(ext) = service.profile_ext_get(owner.player().player_id).await
                && !ext.self_intro.is_empty()
            {
                self_intro = ext.self_intro;
                show_self_intro = ext.show_self_intro;
            }
        }
        payload.extend(kr_wire::kr00967::own291_with_intro(
            &name_wire,
            level,
            permille,
            &self_intro,
            show_self_intro,
        )?);
        count += 1;
    }
    if count == 0 {
        return Ok(());
    }
    driver.lobby_reply(lane, send, 291, &payload).await?;
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_own291_refreshed",
        "players": count,
        "bytes": payload.len(),
    }));
    Ok(())
}

fn lookup_fxstock_meta(
    cat: &crate::account_serving::LoadedShopSsi1Catalog,
    item_key: u32,
) -> Option<kr_wire::kr00967::f4_shop_mypage::FxStockItemMeta> {
    let parts = cat.effective_fxstock_parts();
    for part in parts.iter() {
        if let Ok(metas) = kr_wire::kr00967::f4_shop_mypage::parse_fxstock_metas(&part.stream_bytes)
            && let Some(found) = metas.into_iter().find(|m| m.key == item_key)
        {
            return Some(found);
        }
    }
    None
}

fn lookup_all_lucci_fxstock_metas_by_key_or_sys_id(
    cat: &crate::account_serving::LoadedShopSsi1Catalog,
    key_or_sys_id: u32,
) -> Vec<kr_wire::kr00967::f4_shop_mypage::FxStockItemMeta> {
    let mut out = Vec::new();
    if let Some(direct) = lookup_fxstock_meta(cat, key_or_sys_id)
        && direct.currency == 1
    {
        out.push(direct);
    }
    let parts = cat.effective_fxstock_parts();
    for part in parts.iter() {
        if let Ok(metas) = kr_wire::kr00967::f4_shop_mypage::parse_fxstock_metas(&part.stream_bytes)
        {
            for m in metas {
                if m.item_id == key_or_sys_id
                    && m.currency == 1
                    && m.price > 0
                    && !out.iter().any(|existing| existing.key == m.key)
                {
                    out.push(m);
                }
            }
        }
    }
    out
}

fn lookup_all_item_keys_for_sys_id(
    cat: &crate::account_serving::LoadedShopSsi1Catalog,
    sys_item_id: u32,
) -> Vec<u32> {
    let mut keys = Vec::new();
    let parts = cat.effective_fxstock_parts();
    for part in parts.iter() {
        if let Ok(metas) = kr_wire::kr00967::f4_shop_mypage::parse_fxstock_metas(&part.stream_bytes)
        {
            for m in metas {
                if m.item_id == sys_item_id && !keys.contains(&m.key) {
                    keys.push(m.key);
                }
            }
        }
    }
    keys
}

fn encode_inventory_313_body(local_idx: u8, sys_item_id: u32, qty: u32) -> io::Result<Vec<u8>> {
    use kr_wire::kr00967::inventory::{Inventory313, Inventory313Lookup, InventoryTail};
    let tail = Inventory313Lookup {
        d: 0,
        e: 255,
        f: 0,
        tail: InventoryTail(Vec::new()),
    }
    .encode()?;
    Inventory313 {
        a: local_idx,
        b: sys_item_id,
        c: qty.max(1),
        tail,
    }
    .encode()
}

fn encode_inventory_314_body(
    local_idx: u8,
    sys_item_id: u32,
    added_qty: u32,
) -> io::Result<Vec<u8>> {
    use kr_wire::kr00967::inventory::{Inventory314, InventoryTail};
    Inventory314 {
        a: local_idx,
        b: sys_item_id,
        c: added_qty.max(1),
        d: 0,
        tail: InventoryTail(Vec::new()),
    }
    .encode()
}

fn encode_inventory_316_body(
    local_idx: u8,
    sys_item_id: u32,
    removed_qty: u32,
) -> io::Result<Vec<u8>> {
    use kr_wire::kr00967::inventory::{Inventory316, InventoryTail};
    Inventory316 {
        a: local_idx,
        b: sys_item_id,
        c: removed_qty.max(1),
        tail: InventoryTail(Vec::new()),
    }
    .encode()
}

pub(super) async fn build_mypage_pet_sync_packets(
    owner: &LocalAuthority,
    resources: &Resources,
) -> io::Result<Vec<(u32, Vec<u8>)>> {
    use kr_wire::kr00967::{Pet428Projection, PetInfo, PetList226};

    let Some(service) = resources.account_service.as_ref() else {
        return Ok(Vec::new());
    };
    let Ok(records) = service
        .get_or_init_player_pets(owner.player().player_id, false)
        .await
    else {
        return Ok(Vec::new());
    };
    if records.is_empty() {
        return Ok(Vec::new());
    }
    let owner_wire = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
        .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec());
    let mut wire_pets = Vec::with_capacity(records.len());
    let mut equipped_wire: Option<PetInfo> = None;
    for rec in &records {
        let info = PetInfo::for_mypage_pet(
            rec.pet_type,
            rec.pet_sys_id,
            &owner_wire,
            if rec.custom_name.is_empty() {
                b"Mini Bunny"
            } else {
                &rec.custom_name
            },
            rec.affection,
            rec.upgrade_level,
            rec.is_limitless_unsealed,
            rec.pet_bag_id,
        )?;
        if rec.equipped && equipped_wire.is_none() {
            equipped_wire = Some(info.clone());
        }
        wire_pets.push(info);
    }
    let mut out = Vec::with_capacity(2);
    out.push((
        PetList226::OPCODE,
        PetList226 {
            local_index: 0,
            pets: wire_pets,
        }
        .encode()?,
    ));
    let p428 = match equipped_wire {
        Some(pet) => Pet428Projection {
            room_slot: 0,
            present: 1,
            pet: Some(pet),
        },
        None => Pet428Projection {
            room_slot: 0,
            present: 0,
            pet: None,
        },
    };
    out.push((Pet428Projection::OPCODE, p428.encode()?));
    Ok(out)
}

pub(super) async fn build_mypage_title_sync_packets(
    owner: &LocalAuthority,
    resources: &Resources,
) -> io::Result<Vec<(u32, Vec<u8>)>> {
    use kr_wire::kr00967::f4_shop_mypage::{
        TITLE_DICT_S2C_OPCODE, TITLE_USER_LIST_S2C_OPCODE, TitleDictionaryEntry603,
        TitleUnlockedEntry604, encode_title_dictionary_603, encode_user_titles_604,
    };

    let (w1, w2) = if let Some(service) = resources.account_service.as_ref() {
        let ext = service
            .profile_ext_get(owner.player().player_id)
            .await
            .unwrap_or_default();
        (ext.title_w1, ext.title_w2)
    } else {
        (0, 0)
    };
    let dict = encode_title_dictionary_603(&[
        TitleDictionaryEntry603 {
            title_id: 1_001_000,
            prefix_word: b"Cao thu",
            suffix_word: b"Boom",
            description: b"Thang 50 tran",
        },
        TitleDictionaryEntry603 {
            title_id: 2_017_000,
            prefix_word: b"Dai gia",
            suffix_word: b"Vang",
            description: b"Thu thap Vang",
        },
        TitleDictionaryEntry603 {
            title_id: 3_002_000,
            prefix_word: b"Ngoi sao",
            suffix_word: b"Festa",
            description: b"Su kien Festa",
        },
        TitleDictionaryEntry603 {
            title_id: 4_001_000,
            prefix_word: b"Huyen thoai",
            suffix_word: b"Bong nuoc",
            description: b"Danh hieu dac biet",
        },
    ])?;
    let user_list = encode_user_titles_604(
        &[
            TitleUnlockedEntry604 {
                title_id: 1_001_000,
                progress: 50,
                target: 50,
                status: 2,
                is_new: 0,
            },
            TitleUnlockedEntry604 {
                title_id: 2_017_000,
                progress: 1_000_000,
                target: 1_000_000,
                status: 2,
                is_new: 0,
            },
            TitleUnlockedEntry604 {
                title_id: 3_002_000,
                progress: 10,
                target: 10,
                status: 2,
                is_new: 0,
            },
            TitleUnlockedEntry604 {
                title_id: 4_001_000,
                progress: 1,
                target: 1,
                status: 2,
                is_new: 0,
            },
        ],
        w1,
        w2,
    )?;
    Ok(vec![
        (TITLE_DICT_S2C_OPCODE, dict),
        (TITLE_USER_LIST_S2C_OPCODE, user_list),
    ])
}

pub(super) async fn build_own_mypage_user_info_70_payload(
    owner: &LocalAuthority,
    resources: &Resources,
    local_index: u8,
    wire_name: &[u8],
) -> io::Result<Vec<u8>> {
    use kr_wire::kr00967::f4_shop_mypage::{
        MyPageUserInfo70Profile, encode_mypage_user_info_70,
        encode_mypage_user_info_70_with_profile,
    };

    let Some(service) = resources.account_service.as_ref() else {
        return encode_mypage_user_info_70(local_index, wire_name);
    };
    let player_id = owner.player().player_id;
    let ext = service.profile_ext_get(player_id).await.unwrap_or_default();
    let summary = service
        .peer_profile_by_name(player_id, &owner.player().display_name)
        .await
        .ok()
        .flatten();
    let unlock_all = resources.is_unlock_all();
    if let Some(summary) = summary {
        let raw_exp = u64::try_from(summary.exp.max(0)).unwrap_or(0);
        let exp_u64 = display_exp_u64(raw_exp, unlock_all);
        let next_exp_u64 = service.settings().policy().next_level_exp_for(exp_u64);
        let raw_level = u16::try_from(summary.level.clamp(1, i64::from(u16::MAX))).unwrap_or(1);
        let level_u16 = display_level_u16(raw_level, unlock_all);
        let raw_lucci = kr_wire::kr00967::wire_lucci_u32(summary.lucci).unwrap_or(0);
        let lucci = display_lucci_u32(raw_lucci, unlock_all);
        let guild_name = summary
            .guild_name
            .as_deref()
            .and_then(|g| kr_wire::kr00967::text949x::encode_name(g).ok())
            .unwrap_or_default();
        let partner_name = summary
            .partner_name
            .as_deref()
            .and_then(|p| kr_wire::kr00967::text949x::encode_name(p).ok())
            .unwrap_or_default();
        let couple_message = summary
            .couple_message
            .as_deref()
            .and_then(|m| kr_wire::kr00967::text949x::encode(m).ok())
            .map(|b| kr_wire::kr00967::text949x::clamp_949x_box_bytes(&b, 225, 2, 88))
            .unwrap_or_default();
        let couple_ring_name = summary
            .couple_ring_name
            .as_deref()
            .and_then(|r| kr_wire::kr00967::text949x::encode(r).ok())
            .map(|b| kr_wire::kr00967::text949x::clamp_949x_box_bytes(&b, 140, 1, 24))
            .unwrap_or_default();
        encode_mypage_user_info_70_with_profile(
            local_index,
            wire_name,
            &MyPageUserInfo70Profile {
                wins: summary.wins,
                draws: summary.draws,
                losses: summary.losses,
                level: level_u16.max(1),
                exp: u32::try_from(exp_u64).unwrap_or(u32::MAX),
                next_exp: u32::try_from(next_exp_u64).unwrap_or(u32::MAX),
                self_intro: ext.self_intro,
                show_self_intro: ext.show_self_intro,
                guild_name,
                guild_mark: summary.guild_mark,
                couple_ring_id: summary.couple_ring_id,
                partner_name,
                couple_days: summary.couple_days,
                couple_intro: ext.couple_intro,
                couple_message,
                couple_ring_name,
                lucci,
                title_w1: ext.title_w1,
                title_w2: ext.title_w2,
            },
        )
    } else if unlock_all || ext != crate::accounts::PlayerProfileExt::default() {
        let level_u16 = display_level_u16(1, unlock_all);
        let exp_u64 = display_exp_u64(0, unlock_all);
        let next_exp_u64 = service.settings().policy().next_level_exp_for(exp_u64);
        encode_mypage_user_info_70_with_profile(
            local_index,
            wire_name,
            &MyPageUserInfo70Profile {
                level: level_u16.max(1),
                exp: u32::try_from(exp_u64).unwrap_or(u32::MAX),
                next_exp: u32::try_from(next_exp_u64).unwrap_or(u32::MAX),
                lucci: display_lucci_u32(0, unlock_all),
                self_intro: ext.self_intro,
                show_self_intro: ext.show_self_intro,
                couple_intro: ext.couple_intro,
                title_w1: ext.title_w1,
                title_w2: ext.title_w2,
                ..MyPageUserInfo70Profile::default()
            },
        )
    } else {
        encode_mypage_user_info_70(local_index, wire_name)
    }
}

fn purchase_rejection(error: crate::account_worker::Error, expands: bool) -> &'static str {
    use crate::{account_worker::Error::Backend, accounts::Error};
    match error {
        Backend(Error::InvalidInput) if expands => "bag_limit",
        Backend(Error::InsufficientFunds) => "insufficient_funds",
        _ => "purchase_failed",
    }
}

pub(super) async fn execute_wave2a_deep_f4_packet(
    owner: &LocalAuthority,
    resources: &Resources,
    opcode: u32,
    body: &[u8],
    count: u8,
) -> io::Result<Option<(Vec<(u32, Vec<u8>)>, serde_json::Value)>> {
    use crate::accounts::{
        ModifyUserInfoUpdate, NativeCartLine, NativeCouponOutcome, NativeGiftOutcome,
    };
    use kr_wire::kr00967::{
        Pet428Projection, PetInfo, PetList226,
        f4_shop_mypage::{
            ChannelMovePre65, ChannelMovePreAck63, ChannelMoveReq12, Coupon237, Coupon526,
            Coupon527, DirectGift524, GiftCount230, ItemDelete508, MYPAGE_USER_INFO_S2C_OPCODE,
            ModifyUserInfo68, MonsterRankReply362, MonsterRankReq639, PetBag584, PetBagEquip223,
            PetBagReply333Full, PetCare583, RankList583, RankRequest215, SecondPassword64,
            SecondPasswordReply62, ShopBuy229, ShopBuy229Fields, ShopBuy535, ShopBuySingle506,
            ShopSellBack529, ShopSellResult245, ShopWishBuy749, SlashCommand637, TitleSelect593,
            WireSystemTime,
        },
        inventory::{
            Inventory224, Inventory313, Inventory314, Inventory315, Inventory316, InventoryTail,
        },
    };

    let unix_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1_735_689_600, |d| d.as_secs());
    let player_id = owner.player().player_id;
    let unlock_all = resources.is_unlock_all();

    let reject_229 = |code: u8| -> io::Result<Vec<u8>> {
        ShopBuy229 {
            result: code,
            fields: ShopBuy229Fields::None,
        }
        .encode(SHOP_BUY_229_LAYOUT)
    };
    let ok_229_item = |item_key: u32, is_self_buy: bool| -> io::Result<Vec<u8>> {
        let t = WireSystemTime::from_unix_secs(unix_secs);
        ShopBuy229 {
            result: 0,
            fields: ShopBuy229Fields::Item {
                preview: Some((is_self_buy, item_key)),
                words: [
                    t.year,
                    t.month,
                    t.day_of_week,
                    t.day,
                    t.hour,
                    t.minute,
                    t.second,
                    t.milliseconds,
                ],
                entries: None,
            },
        }
        .encode(SHOP_BUY_229_LAYOUT)
    };

    match opcode {
        506 => {
            let Some(service) = resources.account_service.as_ref() else {
                return Ok(None);
            };
            let Ok(req) = ShopBuySingle506::decode(body) else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_shop_506_decode_failed","bytes":body.len(),"count":count}),
                )));
            };
            if !matches!(req.currency, 0 | 1) {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"unsupported_currency","item_key":req.item_key,"currency":req.currency,"count":count}),
                )));
            }
            let Some(cat) = resources.shop_ssi1_catalog.as_deref() else {
                if resources.player_full_game_mode {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"no_catalog","item_key":req.item_key,"count":count}),
                    )));
                }
                return Ok(None);
            };
            let (lucci_cost, cash_cost) = if unlock_all {
                if !cat.has_stock_key(req.item_key) {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"unknown_item_key","item_key":req.item_key,"count":count}),
                    )));
                }
                (0u64, 0u64)
            } else if req.currency == 1 {
                let Some(p) = cat.lucci_price(req.item_key) else {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"unknown_item_key","item_key":req.item_key,"currency":req.currency,"count":count}),
                    )));
                };
                (u64::from(p), 0u64)
            } else {
                let Some(p) = cat.cash_price(req.item_key) else {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"unknown_item_key","item_key":req.item_key,"currency":req.currency,"count":count}),
                    )));
                };
                (0u64, u64::from(p))
            };
            let expands = bag_pages_for_key(req.item_key) != 0;
            if expands && unlock_all {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":"bag_limit","count":count}),
                )));
            }
            let meta = lookup_fxstock_meta(cat, req.item_key);
            let bundle_qty = meta.as_ref().map_or(1, |m| m.bundle_count);
            let idem = format!(
                "native506-c{}-k{}-n{}-t{}",
                owner.connection(),
                req.item_key,
                count,
                unix_secs
            );
            let lines = vec![NativeCartLine {
                rental_days: meta.as_ref().map_or(0, |m| m.rental_days),
                item_key: req.item_key,
                bundle_quantity: bundle_qty,
                lucci_cost,
                cash_cost,
            }];
            match service
                .purchase_native_lucci_cart(player_id, lines, &idem)
                .await
            {
                Ok(receipt) => {
                    let mut replies = Vec::new();
                    replies.push((ShopBuy229::OPCODE, ok_229_item(req.item_key, true)?));
                    let rem = display_lucci_u32(
                        kr_wire::kr00967::wire_lucci_u32(receipt.profile.lucci)?,
                        unlock_all,
                    );
                    replies.push((135, kr_wire::kr00967::lucci135(0, rem)?));
                    let rem_cash = display_cash_u32(
                        kr_wire::kr00967::wire_cash_u32(receipt.cash_balance)?,
                        unlock_all,
                    );
                    replies.push((
                        kr_wire::kr00967::CASH_SYNC_S2C_OPCODE,
                        kr_wire::kr00967::cash18(0, rem_cash)?,
                    ));
                    if expands {
                        let level = u16::try_from(receipt.profile.level.max(1)).unwrap_or(u16::MAX);
                        replies.push((
                            23,
                            kr_wire::kr00967::f4_shop_mypage::encode_profile_23_single_player(
                                level,
                                rem,
                                player_bag_pages(resources, player_id).await,
                            )?,
                        ));
                    } else if let Some(sys_id) = cat.sys_item_id(req.item_key)
                        && let Some(granted) = receipt.items.first()
                    {
                        if granted.was_new {
                            replies.push((
                                Inventory313::OPCODE,
                                encode_inventory_313_body(req.local_index, sys_id, bundle_qty)?,
                            ));
                        } else {
                            replies.push((
                                Inventory314::OPCODE,
                                encode_inventory_314_body(req.local_index, sys_id, bundle_qty)?,
                            ));
                        }
                    }
                    Ok(Some((
                        replies,
                        serde_json::json!({
                            "event": "native_tls_f4_shop_506_replied",
                            "item_key": req.item_key,
                            "currency": req.currency,
                            "unlock_all": unlock_all,
                            "lucci_spent": lucci_cost,
                            "cash_spent": cash_cost,
                            "remain_lucci": receipt.profile.lucci,
                            "remain_cash": receipt.cash_balance,
                            "count": count,
                        }),
                    )))
                }
                Err(err) => Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_shop_506_rejected","reason":purchase_rejection(err, expands),"item_key":req.item_key,"currency":req.currency,"count":count}),
                ))),
            }
        }
        508 => {
            let Ok(req) = ItemDelete508::decode_kr00967(body) else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({
                        "event": "native_tls_f4_delete_508_decode_failed",
                        "bytes": body.len(),
                        "count": count,
                    }),
                )));
            };
            let mut candidate_skus = vec![format!("kr-sysitem-{}", req.sys_item_id)];
            if let Some(cat) = resources.shop_ssi1_catalog.as_deref() {
                for key in lookup_all_item_keys_for_sys_id(cat, req.sys_item_id) {
                    let sku = format!("kr-item-{key}");
                    if !candidate_skus.contains(&sku) && candidate_skus.len() < 64 {
                        candidate_skus.push(sku);
                    }
                }
            }
            let db_removed = if let Some(service) = resources.account_service.as_ref() {
                service
                    .delete_native_item(player_id, candidate_skus)
                    .await
                    .unwrap_or(0)
            } else {
                0
            };
            let removed_qty = if db_removed > 0 {
                db_removed
            } else if unlock_all {
                999
            } else {
                0
            };
            let mut replies = Vec::new();
            if removed_qty > 0 {
                replies.push((
                    Inventory316::OPCODE,
                    encode_inventory_316_body(0, req.sys_item_id, removed_qty)?,
                ));
            }
            Ok(Some((
                replies,
                serde_json::json!({
                    "event": "native_tls_f4_delete_508_replied",
                    "sys_item_id": req.sys_item_id,
                    "db_removed": db_removed,
                    "removed_qty": removed_qty,
                    "unlock_all": unlock_all,
                    "count": count,
                }),
            )))
        }
        535 | 749 => {
            struct CartReqLine {
                key: u32,
                quantity: u32,
                currency: u8,
                fallback_price: u32,
            }
            let parsed_lines: Vec<CartReqLine> = if opcode == 535 {
                let Ok(buy) = ShopBuy535::decode(body) else {
                    return Ok(Some((
                        Vec::new(),
                        serde_json::json!({"event":"native_tls_f4_shop_535_decode_failed","opcode":opcode,"bytes":body.len(),"count":count}),
                    )));
                };
                buy.records
                    .into_iter()
                    .map(|r| CartReqLine {
                        key: r.key,
                        quantity: r.quantity.max(1),
                        currency: r.currency,
                        fallback_price: r.base_price,
                    })
                    .collect()
            } else {
                let Ok(wish) = ShopWishBuy749::decode(body) else {
                    return Ok(Some((
                        Vec::new(),
                        serde_json::json!({"event":"native_tls_f4_shop_535_decode_failed","opcode":opcode,"bytes":body.len(),"count":count}),
                    )));
                };
                wish.entries
                    .into_iter()
                    .map(|e| CartReqLine {
                        key: e.item.item_key,
                        quantity: 1,
                        currency: e.item.currency,
                        fallback_price: 0,
                    })
                    .collect()
            };
            if parsed_lines.is_empty() {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_shop_535_decode_failed","opcode":opcode,"bytes":body.len(),"count":count}),
                )));
            }
            if parsed_lines.iter().any(|r| !matches!(r.currency, 0 | 1)) {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_shop_535_rejected","opcode":opcode,"reason":"unsupported_currency","count":count}),
                )));
            }
            let mut cart_lines = Vec::with_capacity(parsed_lines.len());
            let mut line_sys_ids = Vec::with_capacity(parsed_lines.len());
            let mut total_lucci = 0u64;
            let mut total_cash = 0u64;
            if let Some(cat) = resources.shop_ssi1_catalog.as_deref() {
                for rec in &parsed_lines {
                    let (lucci_cost, cash_cost) = if unlock_all {
                        if !cat.has_stock_key(rec.key) {
                            return Ok(Some((
                                vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                                serde_json::json!({"event":"native_tls_f4_shop_535_rejected","opcode":opcode,"reason":"unknown_item_key","item_key":rec.key,"count":count}),
                            )));
                        }
                        (0u64, 0u64)
                    } else if rec.currency == 1 {
                        let Some(unit_price) = cat.lucci_price(rec.key) else {
                            return Ok(Some((
                                vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                                serde_json::json!({"event":"native_tls_f4_shop_535_rejected","opcode":opcode,"reason":"unknown_item_key","item_key":rec.key,"count":count}),
                            )));
                        };
                        (u64::from(unit_price), 0u64)
                    } else {
                        let Some(unit_price) = cat.cash_price(rec.key) else {
                            return Ok(Some((
                                vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                                serde_json::json!({"event":"native_tls_f4_shop_535_rejected","opcode":opcode,"reason":"unknown_item_key","item_key":rec.key,"count":count}),
                            )));
                        };
                        (0u64, u64::from(unit_price))
                    };
                    let meta = lookup_fxstock_meta(cat, rec.key);
                    let bundle_qty = meta.as_ref().map_or(1, |m| m.bundle_count);
                    let req_mult = rec.quantity.max(1);
                    total_lucci = total_lucci.saturating_add(lucci_cost);
                    total_cash = total_cash.saturating_add(cash_cost);
                    cart_lines.push(NativeCartLine {
                        rental_days: meta.as_ref().map_or(0, |m| m.rental_days),
                        item_key: rec.key,
                        bundle_quantity: bundle_qty.max(req_mult),
                        lucci_cost,
                        cash_cost,
                    });
                    line_sys_ids.push((cat.sys_item_id(rec.key), bundle_qty.max(req_mult)));
                }
            } else {
                for rec in &parsed_lines {
                    let (lucci_cost, cash_cost) = if unlock_all {
                        (0, 0)
                    } else if rec.currency == 1 {
                        (u64::from(rec.fallback_price), 0)
                    } else {
                        (0, u64::from(rec.fallback_price))
                    };
                    total_lucci = total_lucci.saturating_add(lucci_cost);
                    total_cash = total_cash.saturating_add(cash_cost);
                    cart_lines.push(NativeCartLine {
                        rental_days: 0,
                        item_key: rec.key,
                        bundle_quantity: rec.quantity.max(1),
                        lucci_cost,
                        cash_cost,
                    });
                    line_sys_ids.push((None, rec.quantity.max(1)));
                }
            }

            let mut replies = Vec::new();
            if let Some(service) = resources.account_service.as_ref() {
                let expands = cart_lines
                    .iter()
                    .any(|l| bag_pages_for_key(l.item_key) != 0);
                if expands && unlock_all {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_shop_535_rejected","reason":"bag_limit","count":count}),
                    )));
                }
                let idem = format!(
                    "native{}-c{}-n{}-t{}-r{}",
                    opcode,
                    owner.connection(),
                    count,
                    unix_secs,
                    parsed_lines.len()
                );
                match service
                    .purchase_native_lucci_cart(player_id, cart_lines, &idem)
                    .await
                {
                    Ok(receipt) => {
                        for (granted, (sys_id_opt, added_qty)) in
                            receipt.items.iter().zip(line_sys_ids.iter())
                        {
                            if let Some(sys_id) = *sys_id_opt
                                && bag_page_increment(sys_id) == 0
                            {
                                if granted.was_new {
                                    replies.push((
                                        Inventory313::OPCODE,
                                        encode_inventory_313_body(0, sys_id, *added_qty)?,
                                    ));
                                } else {
                                    replies.push((
                                        Inventory314::OPCODE,
                                        encode_inventory_314_body(0, sys_id, *added_qty)?,
                                    ));
                                }
                            }
                        }
                        let rem = display_lucci_u32(
                            kr_wire::kr00967::wire_lucci_u32(receipt.profile.lucci)?,
                            unlock_all,
                        );
                        replies.push((135, kr_wire::kr00967::lucci135(0, rem)?));
                        let rem_cash = display_cash_u32(
                            kr_wire::kr00967::wire_cash_u32(receipt.cash_balance)?,
                            unlock_all,
                        );
                        replies.push((
                            kr_wire::kr00967::CASH_SYNC_S2C_OPCODE,
                            kr_wire::kr00967::cash18(0, rem_cash)?,
                        ));
                        if expands {
                            let level =
                                u16::try_from(receipt.profile.level.max(1)).unwrap_or(u16::MAX);
                            replies.push((
                                23,
                                kr_wire::kr00967::f4_shop_mypage::encode_profile_23_single_player(
                                    level,
                                    rem,
                                    player_bag_pages(resources, player_id).await,
                                )?,
                            ));
                        }
                        let multi_ok = ShopBuy229 {
                            result: 60,
                            fields: ShopBuy229Fields::MultipleBuy(true),
                        }
                        .encode(SHOP_BUY_229_LAYOUT)?;
                        replies.push((ShopBuy229::OPCODE, multi_ok));
                        return Ok(Some((
                            replies,
                            serde_json::json!({
                                "event": "native_tls_f4_shop_535_replied",
                                "request_opcode": opcode,
                                "records": parsed_lines.len(),
                                "unlock_all": unlock_all,
                                "lucci_spent": total_lucci,
                                "cash_spent": total_cash,
                                "remain_lucci": receipt.profile.lucci,
                                "remain_cash": receipt.cash_balance,
                                "result_code": 60,
                                "count": count,
                            }),
                        )));
                    }
                    Err(err) => {
                        return Ok(Some((
                            vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                            serde_json::json!({
                                "event": "native_tls_f4_shop_535_rejected",
                                "request_opcode": opcode,
                                "reason": purchase_rejection(err, expands),
                                "records": parsed_lines.len(),
                                "total_lucci": total_lucci,
                                "total_cash": total_cash,
                                "count": count,
                            }),
                        )));
                    }
                }
            }
            let multi_ok = ShopBuy229 {
                result: 60,
                fields: ShopBuy229Fields::MultipleBuy(true),
            }
            .encode(SHOP_BUY_229_LAYOUT)?;
            replies.push((ShopBuy229::OPCODE, multi_ok));
            Ok(Some((
                replies,
                serde_json::json!({
                    "event": "native_tls_f4_shop_535_replied",
                    "request_opcode": opcode,
                    "records": parsed_lines.len(),
                    "result_code": 60,
                    "count": count,
                }),
            )))
        }
        637 => {
            let cmd = SlashCommand637::decode(body).ok();
            Ok(Some((
                Vec::new(),
                serde_json::json!({
                    "event": "native_tls_f4_shop_637_absorbed",
                    "valid": cmd.is_some(),
                    "bytes": body.len(),
                }),
            )))
        }
        524 => {
            let Some(service) = resources.account_service.as_ref() else {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"no_service"}),
                )));
            };
            let Ok(gift) = DirectGift524::decode_kr00967(body) else {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_gift_524_decode_failed","bytes":body.len()}),
                )));
            };
            let Some(cat) = resources.shop_ssi1_catalog.as_deref() else {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"no_catalog"}),
                )));
            };
            let (lucci_cost, cash_cost) = if unlock_all {
                if !cat.has_stock_key(gift.item_key) {
                    return Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                        serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"unknown_item_key","item_key":gift.item_key}),
                    )));
                }
                (0u64, 0u64)
            } else if let Some(price_lucci) = cat.lucci_price(gift.item_key) {
                (u64::from(price_lucci), 0u64)
            } else if let Some(price_cash) = cat.cash_price(gift.item_key) {
                (0u64, u64::from(price_cash))
            } else {
                return Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"unknown_item_key","item_key":gift.item_key}),
                )));
            };
            let meta = lookup_fxstock_meta(cat, gift.item_key);
            let bundle_qty = meta.as_ref().map_or(1, |m| m.bundle_count);
            let sys_item_id = cat.sys_item_id(gift.item_key).unwrap_or(0);
            let recipient_utf8 = kr_wire::kr00967::text949x::decode(&gift.recipient)
                .unwrap_or_else(|_| String::from_utf8_lossy(&gift.recipient).into_owned());
            let idem = format!(
                "gift524-c{}-k{}-n{}-t{}",
                owner.connection(),
                gift.item_key,
                count,
                unix_secs
            );
            match service
                .send_native_shop_gift(
                    player_id,
                    &recipient_utf8,
                    gift.item_key,
                    bundle_qty,
                    meta.as_ref().map_or(0, |m| m.rental_days),
                    lucci_cost,
                    cash_cost,
                    gift.message,
                    &idem,
                )
                .await
            {
                Ok(NativeGiftOutcome::Sent(receipt)) => {
                    let mut sender_replies = Vec::new();
                    sender_replies.push((ShopBuy229::OPCODE, ok_229_item(gift.item_key, false)?));
                    let rem = display_lucci_u32(
                        kr_wire::kr00967::wire_lucci_u32(receipt.sender_profile.lucci)?,
                        unlock_all,
                    );
                    sender_replies.push((135, kr_wire::kr00967::lucci135(0, rem)?));
                    let rem_cash = display_cash_u32(
                        kr_wire::kr00967::wire_cash_u32(receipt.sender_cash_balance)?,
                        unlock_all,
                    );
                    sender_replies.push((
                        kr_wire::kr00967::CASH_SYNC_S2C_OPCODE,
                        kr_wire::kr00967::cash18(0, rem_cash)?,
                    ));

                    if sys_item_id != 0 {
                        let mut push_packets = Vec::new();
                        for payload in cat.sys_item_51_packets() {
                            push_packets.push((
                                kr_wire::kr00967::f4_shop_mypage::SYS_ITEM_CATALOG_S2C_OPCODE,
                                payload.clone(),
                            ));
                        }
                        let p313 = encode_inventory_313_body(0, sys_item_id, bundle_qty)?;
                        let p315 = Inventory315 {
                            a: 0,
                            b: 1,
                            c: sys_item_id,
                            d: bundle_qty,
                            e: 0,
                            f: 0,
                            tail: InventoryTail(Vec::new()),
                        }
                        .encode()?;
                        // 0xD6D910 reads u32 local_idx (0) and increments unread gift count by +1!
                        let p230 = GiftCount230 { unread_count: 0 }.encode()?;
                        push_packets.push((Inventory313::OPCODE, p313));
                        push_packets.push((Inventory315::OPCODE, p315));
                        push_packets.push((GiftCount230::OPCODE, p230));
                        let pushed_lobby = resources
                            .lobby_chat
                            .deliver_packets_to_player(
                                &receipt.recipient_display_name,
                                &push_packets,
                            )
                            .unwrap_or(false);
                        if !pushed_lobby && let Some(fg) = resources.full_game.as_ref() {
                            let _ = fg.deliver_packets_to_player(
                                receipt.recipient_player_id,
                                &push_packets,
                            );
                        }
                    }

                    Ok(Some((
                        sender_replies,
                        serde_json::json!({
                            "event": "native_tls_f4_gift_524_sent",
                            "item_key": gift.item_key,
                            "sys_item_id": sys_item_id,
                            "recipient": receipt.recipient_display_name,
                            "unread_gifts": receipt.unread_gift_count,
                            "remain_lucci": receipt.sender_profile.lucci,
                        }),
                    )))
                }
                Ok(NativeGiftOutcome::RecipientNotFound | NativeGiftOutcome::CannotGiftSelf) => {
                    Ok(Some((
                        vec![(ShopBuy229::OPCODE, reject_229(25)?)],
                        serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"invalid_recipient","item_key":gift.item_key}),
                    )))
                }
                Err(_) => Ok(Some((
                    vec![(ShopBuy229::OPCODE, reject_229(1)?)],
                    serde_json::json!({"event":"native_tls_f4_gift_524_rejected","reason":"insufficient_lucci","item_key":gift.item_key}),
                ))),
            }
        }
        526 | 527 => {
            let Some(service) = resources.account_service.as_ref() else {
                let err237 = Coupon237 {
                    result: 1,
                    arg: 0,
                    items: None,
                }
                .encode()?;
                return Ok(Some((
                    vec![(Coupon237::OPCODE, err237)],
                    serde_json::json!({"event":"native_tls_f4_coupon_rejected","reason":"no_service"}),
                )));
            };
            let serial_bytes = if opcode == 527 {
                Coupon527::decode(body).map(|c| c.serial)
            } else {
                Coupon526::decode(body).map(|c| c.code)
            };
            let Ok(serial_bytes) = serial_bytes else {
                let err237 = Coupon237 {
                    result: 1,
                    arg: 0,
                    items: None,
                }
                .encode()?;
                return Ok(Some((
                    vec![(Coupon237::OPCODE, err237)],
                    serde_json::json!({"event":"native_tls_f4_coupon_decode_failed","opcode":opcode}),
                )));
            };
            let serial_str = kr_wire::kr00967::text949x::decode(&serial_bytes)
                .unwrap_or_else(|_| String::from_utf8_lossy(&serial_bytes).into_owned());
            match service
                .redeem_native_event_coupon(player_id, &serial_str)
                .await
            {
                Ok(NativeCouponOutcome::Redeemed(receipt)) => {
                    let mut replies = Vec::new();
                    let cat_opt = resources.shop_ssi1_catalog.as_deref();
                    let mut granted_pet = false;
                    for item in &receipt.items {
                        let resolved_sys_id = if item.sys_item_id != 0 {
                            item.sys_item_id
                        } else if item.shop_item_key != 0 {
                            cat_opt
                                .and_then(|c| c.sys_item_id(item.shop_item_key))
                                .unwrap_or(0)
                        } else if let Some(char_idx) = item
                            .sku_id
                            .strip_prefix("character.")
                            .and_then(|s| s.parse::<u32>().ok())
                        {
                            cat_opt
                                .and_then(|c| {
                                    c.bomber_unlock_sys_ids()
                                        .get(char_idx.saturating_sub(2) as usize)
                                        .copied()
                                })
                                .unwrap_or(0)
                        } else {
                            item.sku_id
                                .strip_prefix("kr-sysitem-")
                                .and_then(|s| s.parse::<u32>().ok())
                                .unwrap_or(0)
                        };
                        if (600_001..=600_094).contains(&resolved_sys_id) {
                            granted_pet = true;
                        }
                        if resolved_sys_id != 0 {
                            if item.was_new {
                                replies.push((
                                    Inventory313::OPCODE,
                                    encode_inventory_313_body(
                                        0,
                                        resolved_sys_id,
                                        item.granted_quantity,
                                    )?,
                                ));
                            } else {
                                replies.push((
                                    Inventory314::OPCODE,
                                    encode_inventory_314_body(
                                        0,
                                        resolved_sys_id,
                                        item.granted_quantity,
                                    )?,
                                ));
                            }
                        }
                    }
                    let rem = display_lucci_u32(
                        kr_wire::kr00967::wire_lucci_u32(receipt.profile.lucci)?,
                        unlock_all,
                    );
                    replies.push((135, kr_wire::kr00967::lucci135(0, rem)?));
                    let rem_cash = display_cash_u32(
                        kr_wire::kr00967::wire_cash_u32(receipt.cash_balance)?,
                        unlock_all,
                    );
                    replies.push((
                        kr_wire::kr00967::CASH_SYNC_S2C_OPCODE,
                        kr_wire::kr00967::cash18(0, rem_cash)?,
                    ));
                    if granted_pet {
                        replies.extend(build_mypage_pet_sync_packets(owner, resources).await?);
                    }
                    let reward_pairs: Vec<(u32, u32)> = receipt
                        .items
                        .iter()
                        .filter_map(|i| {
                            let candidate = if i.shop_item_key != 0 {
                                Some(i.shop_item_key)
                            } else {
                                cat_opt.and_then(|c| c.item_key_for_sys_item_id(i.sys_item_id))
                            };
                            let shop_key = match (candidate, cat_opt) {
                                (Some(k), Some(c)) => c
                                    .sys_item_id(k)
                                    .is_some()
                                    .then_some(k)
                                    .or_else(|| c.item_key_for_sys_item_id(i.sys_item_id)),
                                (Some(k), None) => Some(k),
                                (None, _) => None,
                            }?;
                            // 0x1075AC0 passes pair.1 to CShopMan::GetStockItem(shop_item_key)!
                            Some((0, shop_key))
                        })
                        .collect();
                    let ok237 = Coupon237 {
                        result: 0,
                        arg: 0,
                        items: Some(reward_pairs),
                    }
                    .encode()?;
                    replies.push((Coupon237::OPCODE, ok237));
                    Ok(Some((
                        replies,
                        serde_json::json!({
                            "event": "native_tls_f4_coupon_redeemed",
                            "opcode": opcode,
                            "lucci_granted": receipt.lucci_granted,
                            "cash_granted": receipt.cash_granted,
                            "items": receipt.items.len(),
                            "remain_lucci": receipt.profile.lucci,
                            "remain_cash": receipt.cash_balance,
                        }),
                    )))
                }
                Ok(NativeCouponOutcome::AlreadyUsed) => {
                    let dup237 = Coupon237 {
                        result: 2,
                        arg: 0,
                        items: None,
                    }
                    .encode()?;
                    Ok(Some((
                        vec![(Coupon237::OPCODE, dup237)],
                        serde_json::json!({"event":"native_tls_f4_coupon_rejected","reason":"already_used","opcode":opcode}),
                    )))
                }
                Ok(NativeCouponOutcome::InvalidCode) | Err(_) => {
                    let bad237 = Coupon237 {
                        result: 1,
                        arg: 0,
                        items: None,
                    }
                    .encode()?;
                    Ok(Some((
                        vec![(Coupon237::OPCODE, bad237)],
                        serde_json::json!({"event":"native_tls_f4_coupon_rejected","reason":"invalid_code","opcode":opcode}),
                    )))
                }
            }
        }
        529 => {
            let Ok(req) = ShopSellBack529::decode(body) else {
                return Ok(Some((
                    vec![(
                        ShopSellResult245::OPCODE,
                        ShopSellResult245::error(0, 4).encode()?,
                    )],
                    serde_json::json!({"event":"native_tls_f4_sell_529_decode_failed"}),
                )));
            };
            let Some(service) = resources.account_service.as_ref() else {
                return Ok(Some((
                    vec![(
                        ShopSellResult245::OPCODE,
                        ShopSellResult245::error(0, 4).encode()?,
                    )],
                    serde_json::json!({"event":"native_tls_f4_sell_529_rejected","reason":"no_service"}),
                )));
            };
            let resolved_metas = resources
                .shop_ssi1_catalog
                .as_deref()
                .map(|cat| lookup_all_lucci_fxstock_metas_by_key_or_sys_id(cat, req.shop_item_key))
                .unwrap_or_default();
            let Some(first_meta) = resolved_metas.first().cloned() else {
                return Ok(Some((
                    vec![(
                        ShopSellResult245::OPCODE,
                        ShopSellResult245::error(0, 4).encode()?,
                    )],
                    serde_json::json!({"event":"native_tls_f4_sell_529_rejected","reason":"not_lucci_resellable","key":req.shop_item_key}),
                )));
            };
            if first_meta.currency != 1 || matches!(first_meta.item_type, 13 | 39 | 75 | 76) {
                return Ok(Some((
                    vec![(
                        ShopSellResult245::OPCODE,
                        ShopSellResult245::error(0, 4).encode()?,
                    )],
                    serde_json::json!({"event":"native_tls_f4_sell_529_rejected","reason":"forbidden_category","cat":first_meta.item_type}),
                )));
            }
            let mut sold_ok = None;
            for cand_meta in &resolved_metas {
                if cand_meta.currency != 1 || matches!(cand_meta.item_type, 13 | 39 | 75 | 76) {
                    continue;
                }
                let refund = cand_meta.price / 2;
                let idem = format!(
                    "sell529-c{}-k{}-u{}-n{}-t{}",
                    owner.connection(),
                    cand_meta.key,
                    req.slot_or_uid,
                    count,
                    unix_secs
                );
                if let Ok(receipt) = service
                    .sell_native_lucci_item(
                        player_id,
                        cand_meta.key,
                        u64::from(refund),
                        unlock_all,
                        &idem,
                    )
                    .await
                {
                    sold_ok = Some((cand_meta.clone(), receipt));
                    break;
                }
            }
            match sold_ok {
                Some((meta, receipt)) => {
                    let rem = display_lucci_u32(
                        kr_wire::kr00967::wire_lucci_u32(receipt.profile.lucci)?,
                        unlock_all,
                    );
                    let replies = vec![
                        (
                            ShopSellResult245::OPCODE,
                            ShopSellResult245::ok(
                                0,
                                u64::from(req.slot_or_uid),
                                receipt.refund_lucci,
                                rem,
                            )
                            .encode()?,
                        ),
                        (
                            Inventory316::OPCODE,
                            encode_inventory_316_body(0, meta.item_id, 1)?,
                        ),
                        (135, kr_wire::kr00967::lucci135(0, rem)?),
                    ];
                    Ok(Some((
                        replies,
                        serde_json::json!({
                            "event": "native_tls_f4_sell_529_replied",
                            "item_key": meta.key,
                            "sys_item_id": meta.item_id,
                            "refund_lucci": receipt.refund_lucci,
                            "remain_lucci": rem,
                        }),
                    )))
                }
                None => Ok(Some((
                    vec![(
                        ShopSellResult245::OPCODE,
                        ShopSellResult245::error(0, 4).encode()?,
                    )],
                    serde_json::json!({"event":"native_tls_f4_sell_529_rejected","reason":"not_owned","item_key":first_meta.key}),
                ))),
            }
        }
        583 => {
            let Ok(req) = PetCare583::decode(body) else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_pet_583_decode_failed"}),
                )));
            };
            let Some(service) = resources.account_service.as_ref() else {
                return Ok(None);
            };
            let inferred_mode = match req.arg {
                1..=6 => req.arg,
                _ => match req.material_key {
                    610_001 | 1_443 | 1_600_283 => 1,
                    610_002 | 1_444 | 1_600_284 | 1_501_523 => 2,
                    610_003 | 1_441 | 1_600_285 | 1_500_610 => 3,
                    610_004 | 1_442 | 1_600_286 | 1_500_611 => 4,
                    610_005 | 1_600_287 | 1_501_524 => 5,
                    151_419 | 1_600_382 | 1_501_674 | 5_100_071 => 6,
                    _ => 0,
                },
            };
            let effective_pet_key = if (600_001..=600_094).contains(&req.arg) {
                req.arg
            } else {
                req.pet_key
            };
            let default_mat_sys = match inferred_mode {
                1 => 610_001,
                2 => 610_002,
                3 => 610_003,
                4 => 610_004,
                5 => 610_005,
                6 => 151_419,
                _ => req.material_key,
            };
            let raw_mat_key = if req.material_key != 0 {
                req.material_key
            } else {
                default_mat_sys
            };
            let (mat_shop_key, mat_sys_id) =
                if let Some(cat) = resources.shop_ssi1_catalog.as_deref() {
                    if let Some(sys_id) = cat.sys_item_id(raw_mat_key) {
                        (raw_mat_key, sys_id)
                    } else if let Some(shop_key) = cat.item_key_for_sys_item_id(raw_mat_key) {
                        (shop_key, raw_mat_key)
                    } else {
                        (0, default_mat_sys)
                    }
                } else {
                    (0, default_mat_sys)
                };
            let Ok(receipt) = service
                .apply_pet_care_583(
                    player_id,
                    effective_pet_key,
                    mat_shop_key,
                    mat_sys_id,
                    inferred_mode,
                    unlock_all,
                )
                .await
            else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_pet_583_rejected","mode":inferred_mode,"pet_key":req.pet_key,"material_key":req.material_key,"arg":req.arg}),
                )));
            };
            let owner_wire = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec());
            // Keep the same owned roster and order as the initial MyPage list.
            let mut wire_pets = Vec::with_capacity(receipt.all_pets.len());
            for p in &receipt.all_pets {
                wire_pets.push(PetInfo::for_mypage_pet(
                    p.pet_type,
                    p.pet_sys_id,
                    &owner_wire,
                    if p.custom_name.is_empty() {
                        b"Mini Bunny"
                    } else {
                        &p.custom_name
                    },
                    p.affection,
                    p.upgrade_level,
                    p.is_limitless_unsealed,
                    p.pet_bag_id,
                )?);
            }
            let active_wire = PetInfo::for_mypage_pet(
                receipt.updated_pet.pet_type,
                receipt.updated_pet.pet_sys_id,
                &owner_wire,
                if receipt.updated_pet.custom_name.is_empty() {
                    b"Mini Bunny"
                } else {
                    &receipt.updated_pet.custom_name
                },
                receipt.updated_pet.affection,
                receipt.updated_pet.upgrade_level,
                receipt.updated_pet.is_limitless_unsealed,
                receipt.updated_pet.pet_bag_id,
            )?;
            let replies = vec![
                (
                    Inventory316::OPCODE,
                    encode_inventory_316_body(req.group.min(1), mat_sys_id, 1)?,
                ),
                (
                    PetList226::OPCODE,
                    PetList226 {
                        local_index: req.group.min(1),
                        pets: wire_pets,
                    }
                    .encode()?,
                ),
                (
                    Pet428Projection::OPCODE,
                    Pet428Projection {
                        room_slot: 0,
                        present: 1,
                        pet: Some(active_wire),
                    }
                    .encode()?,
                ),
            ];
            Ok(Some((
                replies,
                serde_json::json!({
                    "event": "native_tls_f4_pet_583_applied",
                    "mode": inferred_mode,
                    "pet_type": receipt.updated_pet.pet_type,
                    "affection": receipt.updated_pet.affection,
                    "upgrade_level": receipt.updated_pet.upgrade_level,
                    "limitless": receipt.updated_pet.is_limitless_unsealed,
                }),
            )))
        }
        584 => {
            // `0x132D020` (`CPetWnd::RefreshEquippedPet`) sends `C->S 584` (`0x248`) when
            // `CAvatarEquip` Slot 3 holds an equipped Pet whose `PetInfo` is not yet cached
            // in `CPetMan`. Sync `PetList226` + `Pet428Projection` without clearing `equipped`.
            let local_idx = PetBag584::decode(body).map_or(0, |p| p.group.min(1));
            let mut replies = Vec::new();
            if let Some(bag) = build_f4_inventory_224_payload(player_id, resources).await? {
                replies.push((Inventory224::OPCODE, bag.payload));
                replies.push((
                    kr_wire::kr00967::f4_shop_mypage::BOMB_SLOTS_S2C,
                    kr_wire::kr00967::f4_shop_mypage::bomb_slots_654(0, bag.bombs)?,
                ));
            }
            replies.extend(build_mypage_pet_sync_packets(owner, resources).await?);
            if replies.is_empty() {
                replies.push((
                    Pet428Projection::OPCODE,
                    Pet428Projection {
                        room_slot: u16::from(local_idx),
                        present: 0,
                        pet: None,
                    }
                    .encode()?,
                ));
            }
            Ok(Some((
                replies,
                serde_json::json!({"event":"native_tls_f4_pet_584_synced","local_idx":local_idx}),
            )))
        }
        223 => {
            let Ok(req) = PetBagEquip223::decode(body) else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_petbag_223_decode_failed"}),
                )));
            };
            if let Some(service) = resources.account_service.as_ref() {
                let _ = service.equip_pet_bag_223(player_id, req.bag_sub_type).await;
            }
            let mut replies = vec![(
                PetBagReply333Full::OPCODE,
                PetBagReply333Full {
                    local_index: 0,
                    bag_sub_type: req.bag_sub_type,
                    slot_idx: req.slot_idx,
                }
                .encode()?,
            )];
            replies.extend(build_mypage_pet_sync_packets(owner, resources).await?);
            Ok(Some((
                replies,
                serde_json::json!({"event":"native_tls_f4_petbag_223_replied","bag_sub_type":req.bag_sub_type}),
            )))
        }
        593 => {
            let Ok(req) = TitleSelect593::decode(body) else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_title_593_decode_failed"}),
                )));
            };
            if let Some(service) = resources.account_service.as_ref() {
                let _ = service.set_player_title_593(player_id, req.a, req.b).await;
            }
            let wire_name = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec());
            let info70 = build_own_mypage_user_info_70_payload(
                owner,
                resources,
                req.profile.min(1),
                &wire_name,
            )
            .await?;
            let mut replies = build_mypage_title_sync_packets(owner, resources).await?;
            replies.push((MYPAGE_USER_INFO_S2C_OPCODE, info70));
            Ok(Some((
                replies,
                serde_json::json!({"event":"native_tls_f4_title_593_persisted","w1":req.a,"w2":req.b}),
            )))
        }
        68 => {
            let Ok(req) = ModifyUserInfo68::decode(body) else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_modify_68_decode_failed","bytes":body.len()}),
                )));
            };
            let Some(service) = resources.account_service.as_ref() else {
                return Ok(Some((
                    Vec::new(),
                    serde_json::json!({"event":"native_tls_f4_modify_68_ignored"}),
                )));
            };
            let email_utf8 = String::from_utf8_lossy(&req.email).into_owned();
            let pwd_changed = req.is_pwd_changed != 0
                && (6..=8).contains(&req.new_password.len())
                && req.new_password.iter().all(u8::is_ascii_graphic);
            let update = ModifyUserInfoUpdate {
                new_password: if pwd_changed {
                    req.new_password.clone()
                } else {
                    Vec::new()
                },
                open_real_name: req.open_real_name,
                self_intro: req.self_intro.clone(),
                show_self_intro: req.show_self_intro,
                email: email_utf8,
                couple_intro: req.couple_intro.clone(),
                is_pwd_changed: pwd_changed,
            };
            let ext = service
                .modify_user_info_68(player_id, update)
                .await
                .unwrap_or_default();
            let wire_name = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec());
            let mut level = display_level_u16(1, unlock_all);
            let mut permille = 0u32;
            if let Ok(profile) = service.profile_get(player_id).await {
                let raw_lv = kr_wire::kr00967::wire_level_u16(profile.level).unwrap_or(1);
                level = display_level_u16(raw_lv, unlock_all);
                if let Ok(raw_exp) = u64::try_from(profile.exp) {
                    let exp_u64 = display_exp_u64(raw_exp, unlock_all);
                    permille = service.settings().policy().exp_permille_for(exp_u64);
                }
            }
            let own291 = kr_wire::kr00967::own291_with_intro(
                &wire_name,
                level,
                permille,
                &ext.self_intro,
                ext.show_self_intro,
            )?;
            Ok(Some((
                vec![(291, own291)],
                serde_json::json!({
                    "event": "native_tls_f4_modify_68_saved",
                    "intro_len": ext.self_intro.len(),
                    "show_self_intro": ext.show_self_intro,
                    "pwd_changed": pwd_changed,
                }),
            )))
        }
        64 => {
            let mode = SecondPassword64::decode(body).map_or(0, |p| p.mode);
            let reply = SecondPasswordReply62 {
                mode,
                result: 0,
                fail_count: 0,
            }
            .encode()?;
            Ok(Some((
                vec![(SecondPasswordReply62::OPCODE, reply)],
                serde_json::json!({"event":"native_tls_f4_second_pwd_64_acked","mode":mode}),
            )))
        }
        71 | 215 | 639 => {
            let (rank_type, req639) = if opcode == 639 {
                match MonsterRankReq639::decode(body) {
                    Ok(r) => (u32::from(r.mode), Some(r)),
                    Err(_) => (0, None),
                }
            } else if opcode == 215 {
                (
                    RankRequest215::decode(body).map_or(0, |r| r.rank_type),
                    None,
                )
            } else {
                (0, None)
            };
            let mut wire_entries = Vec::new();
            if let Some(service) = resources.account_service.as_ref()
                && let Ok(rows) = service.leaderboard_top_583(player_id, rank_type, 20).await
            {
                for (name, score) in rows {
                    let encoded = kr_wire::kr00967::text949x::encode_name(&name)
                        .unwrap_or_else(|_| name.into_bytes());
                    wire_entries.push((encoded, score));
                }
            }
            if wire_entries.is_empty() {
                let encoded = kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                    .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec());
                wire_entries.push((encoded, 1));
            }
            let count_entries = wire_entries.len();
            let reply = RankList583 {
                entries: wire_entries,
            }
            .encode()?;
            let mut replies = vec![(RankList583::OPCODE, reply)];
            if opcode == 639 {
                let target_name = match req639 {
                    Some(r) if !r.target_name.is_empty() => r.target_name,
                    _ => kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                        .unwrap_or_else(|_| owner.player().display_name.as_bytes().to_vec()),
                };
                let modal362 = MonsterRankReply362 {
                    target_name,
                    mode: u8::try_from(rank_type.min(1)).unwrap_or(0),
                    entries: Vec::new(),
                }
                .encode()?;
                replies.push((MonsterRankReply362::OPCODE, modal362));
            }
            Ok(Some((
                replies,
                serde_json::json!({
                    "event": "native_tls_f4_rank_583_emitted",
                    "via_opcode": opcode,
                    "rank_type": rank_type,
                    "entries": count_entries,
                }),
            )))
        }
        12 => {
            let req = ChannelMoveReq12::decode(body).ok();
            let mut replies = Vec::new();
            if let Some(lobby_tmpl) = resources.templates.lobby.as_ref() {
                replies.push((14, lobby_tmpl.channel_list.clone()));
            }
            Ok(Some((
                replies,
                serde_json::json!({
                    "event": "native_tls_channel_move_12_replied",
                    "channel_id": req.map_or(0, |r| r.channel_id),
                }),
            )))
        }
        65 => {
            let _ = ChannelMovePre65::decode(body);
            let ack = ChannelMovePreAck63 { ok: true }.encode()?;
            Ok(Some((
                vec![(ChannelMovePreAck63::OPCODE, ack)],
                serde_json::json!({"event":"native_tls_channel_move_65_acked"}),
            )))
        }
        66 => Ok(Some((
            Vec::new(),
            serde_json::json!({"event":"native_tls_channel_move_66_keepalive"}),
        ))),
        _ => Ok(None),
    }
}

async fn emit_peer_user_profile_response(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    f4_sys_item_51_sent: &mut bool,
    target_wire_name: &[u8],
    via_201: bool,
) -> io::Result<()> {
    use kr_wire::kr00967::f4_shop_mypage::{
        MYPAGE_USER_INFO_S2C_OPCODE, PeerUserInfo70, PeerUserInfo70Ext, encode_peer_user_info_70,
        encode_peer_user_info_70_ext, encode_user_info_70_not_found,
    };

    maybe_emit_f4_sys_item_51(driver, lane, send, resources, f4_sys_item_51_sent).await?;
    let target_utf8 = kr_wire::kr00967::text949x::decode(target_wire_name)
        .unwrap_or_else(|_| String::from_utf8_lossy(target_wire_name).into_owned());
    let caller_id = driver
        .authorities()
        .first()
        .map(|auth| auth.player().player_id)
        .unwrap_or(1);
    let summary = if let Some(service) = resources.account_service.as_ref() {
        service
            .peer_profile_by_name(caller_id, &target_utf8)
            .await
            .ok()
            .flatten()
    } else {
        None
    };
    let mut avatar_sys_items = Vec::new();
    let unlock_all = resources.is_unlock_all();
    let payload = if let Some(summary) = summary {
        let name = kr_wire::kr00967::text949x::encode_name(&summary.display_name)
            .unwrap_or_else(|_| target_wire_name.to_vec());
        let guild_name = summary
            .guild_name
            .as_deref()
            .and_then(|g| kr_wire::kr00967::text949x::encode_name(g).ok())
            .unwrap_or_default();
        let raw_exp = u64::try_from(summary.exp.max(0)).unwrap_or(0);
        let exp_u64 = display_exp_u64(raw_exp, unlock_all);
        let next_exp_u64 = resources.account_service.as_ref().map_or_else(
            || exp_u64.saturating_add(400),
            |svc| svc.settings().policy().next_level_exp_for(exp_u64),
        );
        let raw_level = u16::try_from(summary.level.clamp(1, i64::from(u16::MAX))).unwrap_or(1);
        let level_u16 = display_level_u16(raw_level, unlock_all);
        let raw_lucci = kr_wire::kr00967::wire_lucci_u32(summary.lucci).unwrap_or(0);
        let lucci = display_lucci_u32(raw_lucci, unlock_all);
        let mut equipped_sys_item_ids = Vec::new();
        if let Some(cat) = resources.shop_ssi1_catalog.as_deref() {
            for sku in &summary.equipped_skus {
                if let Some(item_key) = sku
                    .strip_prefix("kr-item-")
                    .and_then(|s| s.parse::<u32>().ok())
                    && let Some(sys_item_id) = cat.sys_item_id(item_key)
                {
                    equipped_sys_item_ids.push(sys_item_id);
                }
            }
        }
        avatar_sys_items.clone_from(&equipped_sys_item_ids);
        let in_lobby_chat = resources.lobby_chat.is_player_online(&summary.display_name);
        let in_square = resources
            .full_game
            .as_ref()
            .is_some_and(|fg| fg.is_player_in_square(summary.player_id));
        let in_social = resources
            .full_game
            .as_ref()
            .is_some_and(|fg| fg.is_player_online(summary.player_id));
        let is_self = driver
            .authorities()
            .iter()
            .any(|a| a.player().player_id == summary.player_id);
        let online_state = if in_lobby_chat || in_square || in_social || is_self {
            10u8
        } else {
            0u8
        };
        let partner_name = summary
            .partner_name
            .as_deref()
            .and_then(|p| kr_wire::kr00967::text949x::encode_name(p).ok())
            .unwrap_or_default();
        let couple_message = summary
            .couple_message
            .as_deref()
            .and_then(|m| kr_wire::kr00967::text949x::encode(m).ok())
            .map(|b| kr_wire::kr00967::text949x::clamp_949x_box_bytes(&b, 225, 2, 88))
            .unwrap_or_default();
        let couple_ring_name = summary
            .couple_ring_name
            .as_deref()
            .and_then(|r| kr_wire::kr00967::text949x::encode(r).ok())
            .map(|b| kr_wire::kr00967::text949x::clamp_949x_box_bytes(&b, 140, 1, 24))
            .unwrap_or_default();
        let channel_name = b"01".to_vec();
        encode_peer_user_info_70_ext(
            &PeerUserInfo70 {
                name,
                wins: summary.wins,
                draws: summary.draws,
                losses: summary.losses,
                guild_role: summary.guild_role,
                guild_name,
                guild_mark: summary.guild_mark,
                level: level_u16.max(1),
                exp: u32::try_from(exp_u64).unwrap_or(u32::MAX),
                next_exp: u32::try_from(next_exp_u64).unwrap_or(u32::MAX),
                equipped_sys_item_ids,
            },
            &PeerUserInfo70Ext {
                self_intro: summary.profile_ext.self_intro,
                show_self_intro: summary.profile_ext.show_self_intro,
                online_state,
                channel_idx: 0,
                square_area_id: u32::from(in_square),
                channel_name,
                room_number: 0xFFFF,
                room_title: Vec::new(),
                in_square,
                couple_ring_id: summary.couple_ring_id,
                partner_name,
                couple_days: summary.couple_days,
                couple_intro: summary.profile_ext.couple_intro,
                couple_message,
                couple_ring_name,
                lucci,
                title_w1: summary.profile_ext.title_w1,
                title_w2: summary.profile_ext.title_w2,
            },
        )?
    } else {
        let online_match = {
            let guard = resources.lobby.lock().await;
            guard
                .as_ref()
                .and_then(|lobby| lobby.lobby_users().ok())
                .and_then(|users| {
                    users
                        .into_iter()
                        .find(|u| u.name.eq_ignore_ascii_case(target_wire_name))
                })
        };
        if let Some(user) = online_match {
            encode_peer_user_info_70(&PeerUserInfo70 {
                name: user.name,
                level: 1,
                exp: 0,
                next_exp: 400,
                ..PeerUserInfo70::default()
            })?
        } else {
            encode_user_info_70_not_found()?
        }
    };
    let found = payload.len() > 4;
    driver
        .lobby_reply(lane, send, MYPAGE_USER_INFO_S2C_OPCODE, &payload)
        .await?;
    if found {
        let av253 = kr_wire::kr00967::f4_shop_mypage::encode_peer_avatar_253(4, &avatar_sys_items)?;
        driver
            .lobby_reply(
                lane,
                send,
                kr_wire::kr00967::f4_shop_mypage::PEER_AVATAR_S2C_OPCODE,
                &av253,
            )
            .await?;
    }
    let _ = resources.events.try_send(serde_json::json!({
        "event": "native_tls_peer_user_info_70_emitted",
        "via_opcode": if via_201 { 201 } else { 69 },
        "found": found,
        "bytes": payload.len(),
    }));
    Ok(())
}

async fn emit_peer_avatar_253_for_name(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    resources: &Resources,
    target_wire_name: &[u8],
) -> io::Result<()> {
    let target_utf8 = kr_wire::kr00967::text949x::decode(target_wire_name)
        .unwrap_or_else(|_| String::from_utf8_lossy(target_wire_name).into_owned());
    let caller_id = driver
        .authorities()
        .first()
        .map(|auth| auth.player().player_id)
        .unwrap_or(1);
    let mut equipped_sys_item_ids = Vec::new();
    if let Some(service) = resources.account_service.as_ref()
        && let Ok(Some(summary)) = service.peer_profile_by_name(caller_id, &target_utf8).await
        && let Some(cat) = resources.shop_ssi1_catalog.as_deref()
    {
        for sku in &summary.equipped_skus {
            if let Some(item_key) = sku
                .strip_prefix("kr-item-")
                .and_then(|s| s.parse::<u32>().ok())
                && let Some(sys_item_id) = cat.sys_item_id(item_key)
            {
                equipped_sys_item_ids.push(sys_item_id);
            }
        }
    }
    let av253 =
        kr_wire::kr00967::f4_shop_mypage::encode_peer_avatar_253(4, &equipped_sys_item_ids)?;
    driver
        .lobby_reply(
            lane,
            send,
            kr_wire::kr00967::f4_shop_mypage::PEER_AVATAR_S2C_OPCODE,
            &av253,
        )
        .await?;
    Ok(())
}

#[cfg(test)]
mod gm_tests;
#[cfg(test)]
mod tests;
