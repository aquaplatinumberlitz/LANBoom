//! `BotManager`: orchestrates loopback `BotPeer` lifecycles, 3-tier `BotMode` policy,
//! per-player matchmaking bot preferences, balanced team/character assignment,
//! `--initial-bots` auto-fill, and automatic despawn when all humans leave a room.

use super::{
    brain::BotStats,
    peer::{BotAuthMode, BotHostCreateSpec, BotSpawnSpec, JoinedBotInfo, run_bot_peer},
    policy::{
        BotDifficulty, BotLocale, BotMode, BotPreferenceStore, MAX_BOT_ACCOUNTS,
        POPULAR_BOT_CHARACTERS, bot_cosmetics_for_index_and_char, bot_identity_for_locale,
        bot_index_for_any_name, bot_level_for_index, bot_pet_for_index,
    },
};
use crate::{accounts::Store, room_registry::RoomKey, room_service::Hub};
use kr_wire::kr00967::{PetInfo, SlotAccessoryPacket};
use std::{
    collections::{HashMap, HashSet},
    fmt::Write as _,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4},
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use tokio::{
    sync::{Mutex as AsyncMutex, oneshot, watch},
    task::JoinHandle,
    time::{sleep, timeout},
};
use zeroize::Zeroizing;

#[derive(Clone, Debug)]
pub struct BotRoomSnapshot {
    pub key: RoomKey,
    pub in_waiting_room: bool,
    pub host_identity: Option<u32>,
    pub open_slots: usize,
    pub password: Vec<u8>,
    pub team_mode: bool,
    pub coop_single_team: bool,
    pub ai_battle: bool,
    pub player_choices: bool,
    /// `(slot, wire_id, team)` sorted by `slot`.
    pub member_teams: Vec<(u8, u32, u8)>,
    pub admitted_characters: Vec<u16>,
    pub existing_characters: Vec<u16>,
    pub host_display_name: Option<String>,
    pub room_title: String,
}

#[derive(Clone, Debug)]
pub struct BotRoomLoadout {
    pub accessories: SlotAccessoryPacket,
    pub pet: Option<PetInfo>,
    pub level: u16,
    pub carried_needle: bool,
}

#[derive(Clone, Debug)]
pub struct BotRoomMapSnapshot {
    pub width: u8,
    pub height: u8,
    pub kinds: Vec<u8>,
    pub hits: Vec<u8>,
    pub ray_barriers: Vec<u8>,
    pub ray_ports: Vec<u8>,
    pub exploding_boxes: Vec<u8>,
    pub disable_bombs: bool,
    pub spawns: Vec<[u8; 2]>,
    pub stats: BotStats,
    pub needle_supported: bool,
    pub rescue_supported: bool,
    pub shield_supported: bool,
}

impl BotRoomMapSnapshot {
    pub fn fallback() -> Self {
        let (width, height) = crate::terrain::STANDARD_SIZE;
        let len = usize::from(width) * usize::from(height);
        Self {
            width,
            height,
            kinds: vec![0; len],
            hits: vec![0; len],
            ray_barriers: vec![0; len],
            ray_ports: vec![0b1111; len],
            exploding_boxes: vec![0; len],
            disable_bombs: false,
            spawns: vec![
                [0, 0],
                [14, 12],
                [14, 0],
                [0, 12],
                [7, 0],
                [7, 12],
                [0, 6],
                [14, 6],
            ],
            stats: BotStats::default(),
            needle_supported: true,
            rescue_supported: true,
            shield_supported: false,
        }
    }
}

pub(crate) struct BotManagerConfig {
    pub bot_mode: BotMode,
    pub initial_bots: u8,
    pub default_difficulty: BotDifficulty,
    pub friends_guest_only: bool,
    pub prelogin_bind: SocketAddrV4,
    pub relay_bind: Option<SocketAddrV4>,
    pub certificate_der: Vec<u8>,
    pub login_port: u16,
    pub channel_port: u16,
    pub database: Option<PathBuf>,
    pub hub: Arc<Hub>,
    pub events: Option<tokio::sync::mpsc::Sender<serde_json::Value>>,
}

struct BotHandle {
    bot_index: usize,
    display_name: String,
    wire_id: u32,
    leave_tx: watch::Sender<bool>,
    task: JoinHandle<()>,
}

struct RoomBotGroup {
    difficulty_tx: watch::Sender<BotDifficulty>,
    bots: Vec<BotHandle>,
    awaiting_human_join_until: Option<Instant>,
}

#[derive(Clone)]
struct ProvisionedBotAccount {
    login: String,
    display_name: String,
    password: Zeroizing<String>,
}

struct InnerState {
    rooms: HashMap<u16, RoomBotGroup>,
    allocated_indices: HashSet<usize>,
    allocated_names: HashMap<usize, String>,
    bot_wire_ids: HashSet<u32>,
    bot_names_active: HashMap<String, usize>,
    bot_index_loadouts: HashMap<usize, (u16, BotDifficulty)>,
    bot_wire_loadouts: HashMap<u32, (usize, u16, BotDifficulty)>,
    locale: BotLocale,
    locale_manual_override: bool,
    next_cursor: usize,
}

pub struct BotManager {
    bot_mode: BotMode,
    initial_bots: u8,
    default_difficulty: BotDifficulty,
    env_locale_pinned: bool,
    friends_guest_only: bool,
    server_addr: SocketAddrV4,
    relay_addr: Option<SocketAddrV4>,
    login_port: u16,
    channel_port: u16,
    database: Option<PathBuf>,
    hub: Arc<Hub>,
    events: Option<tokio::sync::mpsc::Sender<serde_json::Value>>,
    preferences: BotPreferenceStore,
    endpoint: Option<quinn::Endpoint>,
    endpoint_port: u16,
    state: Mutex<InnerState>,
    provisioned_accounts: AsyncMutex<HashMap<usize, ProvisionedBotAccount>>,
    spawn_gate: AsyncMutex<()>,
    initial_bots_used: AtomicBool,
}

impl BotManager {
    pub(crate) fn new(cfg: BotManagerConfig) -> io::Result<Arc<Self>> {
        let preferences = BotPreferenceStore::open(cfg.database.as_deref())?;
        let (endpoint, endpoint_port) = if cfg.bot_mode != BotMode::Off
            && !cfg.certificate_der.is_empty()
        {
            let ep =
                kr_tunnel::prelogin::endpoint(cfg.certificate_der, kr_tunnel::UdpBackend::Native)?;
            let port = ep.local_addr()?.port();
            (Some(ep), port)
        } else {
            (None, 0)
        };
        let server_ip = if cfg.prelogin_bind.ip().is_unspecified() {
            Ipv4Addr::LOCALHOST
        } else {
            *cfg.prelogin_bind.ip()
        };
        let server_addr = SocketAddrV4::new(server_ip, cfg.prelogin_bind.port());
        let (initial_locale, env_locale_pinned) = BotLocale::from_env();
        Ok(Arc::new(Self {
            bot_mode: cfg.bot_mode,
            initial_bots: cfg.initial_bots.min(7),
            default_difficulty: cfg.default_difficulty,
            env_locale_pinned,
            friends_guest_only: cfg.friends_guest_only,
            server_addr,
            relay_addr: cfg.relay_bind,
            login_port: cfg.login_port,
            channel_port: cfg.channel_port,
            database: cfg.database,
            hub: cfg.hub,
            events: cfg.events,
            preferences,
            endpoint,
            endpoint_port,
            state: Mutex::new(InnerState {
                rooms: HashMap::new(),
                allocated_indices: HashSet::new(),
                allocated_names: HashMap::new(),
                bot_wire_ids: HashSet::new(),
                bot_names_active: HashMap::new(),
                bot_index_loadouts: HashMap::new(),
                bot_wire_loadouts: HashMap::new(),
                locale: initial_locale,
                locale_manual_override: false,
                next_cursor: 0,
            }),
            provisioned_accounts: AsyncMutex::new(HashMap::new()),
            spawn_gate: AsyncMutex::new(()),
            initial_bots_used: AtomicBool::new(false),
        }))
    }

    /// Minimal disabled/policy-only `BotManager` for unit tests without a live QUIC listener.
    #[cfg(test)]
    pub(crate) fn policy_only(
        bot_mode: BotMode,
        default_difficulty: BotDifficulty,
        database: Option<&std::path::Path>,
        hub: Arc<Hub>,
    ) -> io::Result<Arc<Self>> {
        Self::new(BotManagerConfig {
            bot_mode,
            initial_bots: 0,
            default_difficulty,
            friends_guest_only: true,
            prelogin_bind: SocketAddrV4::new(Ipv4Addr::LOCALHOST, 1),
            relay_bind: None,
            certificate_der: Vec::new(),
            login_port: 1,
            channel_port: 2,
            database: database.map(std::path::Path::to_path_buf),
            hub,
            events: None,
        })
    }

    /// Tier 3 server policy mode (`Off` | `RoomOnly` | `Full`).
    pub fn bot_mode(&self) -> BotMode {
        self.bot_mode
    }

    pub fn default_difficulty(&self) -> BotDifficulty {
        self.default_difficulty
    }

    pub fn initial_bots(&self) -> u8 {
        self.initial_bots
    }

    /// Tier 2 per-player matchmaking bot-fill query (used by `p517b` Matchmaking & Tournament).
    pub fn player_allows_matchmaking_bots(
        &self,
        account_id: Option<i64>,
        player_name: &str,
    ) -> bool {
        if !self.bot_mode.allows_matchmaking_bots() {
            return false;
        }
        self.preferences.get(account_id, player_name)
    }

    pub fn set_player_matchmaking_bots(
        &self,
        account_id: Option<i64>,
        player_name: &str,
        allow: bool,
    ) -> io::Result<()> {
        self.preferences.set(account_id, player_name, allow)
    }

    /// True iff `remote` is `BotManager`'s own in-process loopback QUIC client socket.
    pub fn is_internal_bot_addr(&self, remote: SocketAddr) -> bool {
        if self.endpoint_port == 0 || remote.port() != self.endpoint_port {
            return false;
        }
        match remote.ip() {
            IpAddr::V4(ip) => ip.is_loopback() || ip == *self.server_addr.ip(),
            IpAddr::V6(ip) => ip.is_loopback(),
        }
    }

    pub fn is_bot_wire_id(&self, wire_id: u32) -> bool {
        self.state
            .lock()
            .is_ok_and(|s| s.bot_wire_ids.contains(&wire_id))
    }

    pub fn is_active_bot_name(&self, display_name: &str) -> bool {
        self.state
            .lock()
            .is_ok_and(|s| s.bot_names_active.contains_key(display_name))
    }

    pub fn locale(&self) -> BotLocale {
        self.state.lock().map(|s| s.locale).unwrap_or(BotLocale::Vi)
    }

    pub fn set_locale(&self, locale: BotLocale) {
        if let Ok(mut state) = self.state.lock() {
            state.locale = locale;
            state.locale_manual_override = true;
        }
    }

    fn effective_locale_for_room(&self, snapshot: Option<&BotRoomSnapshot>) -> BotLocale {
        let (base_locale, manual_override) = self
            .state
            .lock()
            .map(|s| (s.locale, s.locale_manual_override))
            .unwrap_or((BotLocale::Vi, false));
        if !self.env_locale_pinned
            && !manual_override
            && let Some(snap) = snapshot
        {
            if let Some(host_name) = snap.host_display_name.as_deref()
                && let Some(detected) = BotLocale::detect_from_text(host_name)
            {
                return detected;
            }
            if let Some(detected) = BotLocale::detect_from_text(&snap.room_title) {
                return detected;
            }
        }
        base_locale
    }

    pub fn cosmetics_for_bot_name(&self, display_name: &str) -> Option<SlotAccessoryPacket> {
        let (idx, char_key) = {
            let state = self.state.lock().ok()?;
            if let Some(&idx) = state.bot_names_active.get(display_name) {
                let ch = state
                    .bot_index_loadouts
                    .get(&idx)
                    .map(|&(c, _)| c)
                    .unwrap_or_else(|| POPULAR_BOT_CHARACTERS[idx % POPULAR_BOT_CHARACTERS.len()]);
                (idx, ch)
            } else {
                let idx = bot_index_for_any_name(display_name)?;
                (
                    idx,
                    POPULAR_BOT_CHARACTERS[idx % POPULAR_BOT_CHARACTERS.len()],
                )
            }
        };
        Some(bot_cosmetics_for_index_and_char(idx, char_key))
    }

    /// Resolve full Waiting-Room & Battle VIP loadout (`accessories`, `pet`, `level`,
    /// `carried_needle`) for an active bot during `C->S 81`/`82`/`83` room join.
    pub fn loadout_for_bot_member(
        &self,
        wire_id: u32,
        display_name: &str,
        owner_name_949x: &[u8],
    ) -> Option<BotRoomLoadout> {
        let (idx, char_key, diff) = {
            let state = self.state.lock().ok()?;
            if let Some(&triple) = state.bot_wire_loadouts.get(&wire_id) {
                triple
            } else if let Some(&idx) = state.bot_names_active.get(display_name) {
                let (ch, d) = state.bot_index_loadouts.get(&idx).copied().unwrap_or((
                    POPULAR_BOT_CHARACTERS[idx % POPULAR_BOT_CHARACTERS.len()],
                    self.default_difficulty,
                ));
                (idx, ch, d)
            } else {
                return None;
            }
        };
        Some(BotRoomLoadout {
            accessories: bot_cosmetics_for_index_and_char(idx, char_key),
            pet: bot_pet_for_index(idx, owner_name_949x),
            level: bot_level_for_index(idx, diff),
            carried_needle: diff.profile().use_active_items,
        })
    }

    pub fn active_bot_count_in_room(&self, room_number: u16) -> usize {
        self.prune_finished_handles();
        self.state
            .lock()
            .ok()
            .and_then(|s| s.rooms.get(&room_number).map(|g| g.bots.len()))
            .unwrap_or(0)
    }

    pub fn total_active_bots(&self) -> usize {
        self.prune_finished_handles();
        self.state
            .lock()
            .map(|s| s.rooms.values().map(|g| g.bots.len()).sum())
            .unwrap_or(0)
    }

    fn prune_finished_handles(&self) {
        let Ok(mut state) = self.state.lock() else {
            return;
        };
        let mut freed = Vec::new();
        for group in state.rooms.values_mut() {
            group.bots.retain(|handle| {
                if handle.task.is_finished() {
                    freed.push((handle.bot_index, handle.wire_id));
                    false
                } else {
                    true
                }
            });
        }
        state.rooms.retain(|_, group| !group.bots.is_empty());
        for (idx, wid) in freed {
            state.allocated_indices.remove(&idx);
            if let Some(name) = state.allocated_names.remove(&idx) {
                state.bot_names_active.remove(&name);
            }
            state.bot_index_loadouts.remove(&idx);
            state.bot_wire_ids.remove(&wid);
            state.bot_wire_loadouts.remove(&wid);
        }
    }

    fn reserve_bot_index(&self, locale: BotLocale) -> Option<usize> {
        let mut state = self.state.lock().ok()?;
        for offset in 0..MAX_BOT_ACCOUNTS {
            let candidate = (state.next_cursor + offset) % MAX_BOT_ACCOUNTS;
            if state.allocated_indices.insert(candidate) {
                state.next_cursor = (candidate + 1) % MAX_BOT_ACCOUNTS;
                let name = locale.names()[candidate].to_owned();
                state.allocated_names.insert(candidate, name.clone());
                state.bot_names_active.insert(name, candidate);
                return Some(candidate);
            }
        }
        None
    }

    fn set_pending_bot_loadout(&self, idx: usize, character_key: u16, difficulty: BotDifficulty) {
        if let Ok(mut state) = self.state.lock() {
            state
                .bot_index_loadouts
                .insert(idx, (character_key, difficulty));
        }
    }

    fn release_bot_index(&self, idx: usize, wire_id: Option<u32>) {
        if let Ok(mut state) = self.state.lock() {
            state.allocated_indices.remove(&idx);
            if let Some(name) = state.allocated_names.remove(&idx) {
                state.bot_names_active.remove(&name);
            }
            state.bot_index_loadouts.remove(&idx);
            if let Some(wid) = wire_id {
                state.bot_wire_ids.remove(&wid);
                state.bot_wire_loadouts.remove(&wid);
            }
        }
    }

    async fn auth_for_bot(&self, bot_index: usize, locale: BotLocale) -> io::Result<BotAuthMode> {
        let identity = bot_identity_for_locale(bot_index, locale);
        if self.friends_guest_only {
            return Ok(BotAuthMode::FriendsGuest {
                display_name: identity.display_name.to_owned(),
            });
        }
        let mut guard = self.provisioned_accounts.lock().await;
        if let Some(existing) = guard.get(&bot_index)
            && existing.display_name == identity.display_name
        {
            return Ok(BotAuthMode::RegisteredAccount {
                login: existing.login.clone(),
                display_name: existing.display_name.clone(),
                password: existing.password.clone(),
            });
        }
        let Some(db_path) = self.database.clone() else {
            return Err(io::Error::other(
                "bot account provisioning requires database path",
            ));
        };
        let mut entropy = Zeroizing::new([0u8; 24]);
        getrandom::fill(entropy.as_mut()).map_err(io::Error::other)?;
        let mut pw = Zeroizing::new(String::with_capacity(48));
        for b in entropy.iter() {
            write!(pw, "{b:02x}").expect("hex write");
        }
        let login = identity.login.clone();
        let display = identity.display_name.to_owned();
        let pw_for_db = pw.clone();
        let login_db = login.clone();
        let display_db = display.clone();
        tokio::task::spawn_blocking(move || {
            let mut store = Store::open_existing(&db_path).map_err(io::Error::other)?;
            store
                .ensure_bot_account(&login_db, &display_db, pw_for_db.as_bytes())
                .map_err(io::Error::other)
        })
        .await
        .map_err(io::Error::other)??;

        let provisioned = ProvisionedBotAccount {
            login: login.clone(),
            display_name: display.clone(),
            password: pw.clone(),
        };
        guard.insert(bot_index, provisioned);
        Ok(BotAuthMode::RegisteredAccount {
            login,
            display_name: display,
            password: pw,
        })
    }

    /// Spawn up to `count` AI bots into waiting room `room_number` (clamped to open slots).
    /// Public integration hook for both `/bot add|fill` AND `p517b` Matchmaking/Tournament.
    pub async fn spawn_bots_for_room(
        &self,
        room_number: u16,
        count: usize,
        difficulty: BotDifficulty,
        password: Option<&str>,
    ) -> io::Result<usize> {
        if !self.bot_mode.allows_room_bots() || count == 0 {
            return Ok(0);
        }
        let Some(endpoint) = self.endpoint.clone() else {
            return Err(io::Error::other("bot manager QUIC endpoint not active"));
        };
        let _guard = self.spawn_gate.lock().await;
        self.prune_finished_handles();

        let Some(snapshot) = self.hub.bot_room_snapshot_by_number(room_number)? else {
            return Ok(0);
        };
        if !snapshot.in_waiting_room || snapshot.open_slots == 0 {
            return Ok(0);
        }
        let target_count = count.min(snapshot.open_slots);
        let password_bytes = match password {
            Some(pw) if !pw.is_empty() => kr_wire::kr00967::text949x::encode(pw)?,
            Some(_) => Vec::new(),
            None => snapshot.password.clone(),
        };

        let (difficulty_tx_seed, difficulty_rx_seed) = {
            let mut state = self
                .state
                .lock()
                .map_err(|_| io::Error::other("bot manager state poisoned"))?;
            if let Some(group) = state.rooms.get_mut(&room_number) {
                let _ = group.difficulty_tx.send(difficulty);
                (group.difficulty_tx.clone(), group.difficulty_tx.subscribe())
            } else {
                watch::channel(difficulty)
            }
        };

        let room_locale = self.effective_locale_for_room(Some(&snapshot));
        let mut simulated_teams: Vec<u8> = snapshot
            .member_teams
            .iter()
            .map(|&(_, _, team)| team)
            .collect();
        let mut char_pool: Vec<u16> = POPULAR_BOT_CHARACTERS
            .into_iter()
            .filter(|k| snapshot.admitted_characters.contains(k))
            .collect();
        for &extra in &snapshot.admitted_characters {
            if extra < 4000 && !char_pool.contains(&extra) {
                char_pool.push(extra);
            }
        }
        if char_pool.is_empty() {
            char_pool.push(0);
        }
        let mut used_chars: HashSet<u16> = snapshot.existing_characters.iter().copied().collect();

        struct PendingBotLaunch {
            bot_index: usize,
            display_name: String,
            chosen_char: u16,
            leave_tx: watch::Sender<bool>,
            task: JoinHandle<()>,
            joined_rx: oneshot::Receiver<io::Result<JoinedBotInfo>>,
        }

        // Phase 1: Provision all bot accounts in SQLite BEFORE spawning QUIC peers so
        // external account writes never contend with in-flight QUIC channel handshakes.
        let mut prepared_auths = Vec::with_capacity(target_count);
        for _ in 0..target_count {
            let Some(bot_index) = self.reserve_bot_index(room_locale) else {
                break;
            };
            match self.auth_for_bot(bot_index, room_locale).await {
                Ok(auth) => prepared_auths.push((bot_index, auth)),
                Err(err) => {
                    self.release_bot_index(bot_index, None);
                    for (idx, _) in prepared_auths {
                        self.release_bot_index(idx, None);
                    }
                    return Err(err);
                }
            }
        }

        // Phase 2: Spawn loopback QUIC BotPeers for all provisioned indices.
        let final_total = simulated_teams.len() + prepared_auths.len();
        let mut pending_launches: Vec<PendingBotLaunch> = Vec::with_capacity(prepared_auths.len());
        for (step, (bot_index, auth)) in prepared_auths.into_iter().enumerate() {
            let chosen_team = if snapshot.ai_battle {
                3
            } else {
                choose_balanced_bot_team_for_total(
                    snapshot.coop_single_team,
                    snapshot.team_mode,
                    &simulated_teams,
                    final_total,
                )
            };
            simulated_teams.push(chosen_team);
            let start_pos = (bot_index + step) % char_pool.len();
            let chosen_char = (0..char_pool.len())
                .map(|off| char_pool[(start_pos + off) % char_pool.len()])
                .find(|c| !used_chars.contains(c))
                .unwrap_or(char_pool[start_pos]);
            used_chars.insert(chosen_char);
            self.set_pending_bot_loadout(bot_index, chosen_char, difficulty);
            let display_name = auth.display_name().to_owned();
            let (leave_tx, leave_rx) = watch::channel(false);
            let spec = BotSpawnSpec {
                bot_index,
                endpoint: endpoint.clone(),
                server_addr: self.server_addr,
                relay_addr: self.relay_addr,
                login_port: self.login_port,
                channel_port: self.channel_port,
                auth,
                room_session: snapshot.key.session,
                room_id: snapshot.key.id.0,
                ai_battle: snapshot.ai_battle,
                host_create: None,
                password_bytes: password_bytes.clone(),
                player_choices: snapshot.player_choices,
                initial_character: chosen_char,
                initial_team: chosen_team,
                difficulty_rx: difficulty_rx_seed.clone(),
                leave_rx,
                hub: self.hub.clone(),
            };
            let (joined_tx, joined_rx) = oneshot::channel();
            let task = tokio::spawn(run_bot_peer(spec, joined_tx));
            pending_launches.push(PendingBotLaunch {
                bot_index,
                display_name,
                chosen_char,
                leave_tx,
                task,
                joined_rx,
            });
        }

        let mut spawned_ids = Vec::with_capacity(pending_launches.len());
        for p in pending_launches {
            match p.joined_rx.await {
                Ok(Ok(info)) => {
                    spawned_ids.push(info.wire_id);
                    if let Ok(mut state) = self.state.lock() {
                        state.bot_wire_ids.insert(info.wire_id);
                        state
                            .bot_wire_loadouts
                            .insert(info.wire_id, (p.bot_index, p.chosen_char, difficulty));
                        let group =
                            state
                                .rooms
                                .entry(room_number)
                                .or_insert_with(|| RoomBotGroup {
                                    difficulty_tx: difficulty_tx_seed.clone(),
                                    bots: Vec::new(),
                                    awaiting_human_join_until: None,
                                });
                        group.bots.push(BotHandle {
                            bot_index: p.bot_index,
                            display_name: p.display_name,
                            wire_id: info.wire_id,
                            leave_tx: p.leave_tx,
                            task: p.task,
                        });
                    }
                }
                other => {
                    let reason = match other {
                        Ok(Err(err)) => err.to_string(),
                        Err(_) => "joined channel dropped".to_owned(),
                        Ok(Ok(_)) => unreachable!(),
                    };
                    if let Some(events) = &self.events {
                        let _ = events.try_send(serde_json::json!({
                            "event": "bot_spawn_failed",
                            "room_number": room_number,
                            "bot_index": p.bot_index,
                            "display_name": p.display_name,
                            "reason": reason,
                        }));
                    }
                    let _ = p.leave_tx.send(true);
                    p.task.abort();
                    self.release_bot_index(p.bot_index, None);
                }
            }
        }

        // Wait briefly for all bots in the room to finish re-Readying (`C->S 95`)
        // after the last bot's character/team selection (`92`/`97`) reset readiness.
        if !spawned_ids.is_empty() {
            let all_bot_ids: Vec<u32> = self
                .state
                .lock()
                .ok()
                .and_then(|s| {
                    s.rooms
                        .get(&room_number)
                        .map(|g| g.bots.iter().map(|b| b.wire_id).collect())
                })
                .unwrap_or_else(|| spawned_ids.clone());
            let deadline = Instant::now() + Duration::from_millis(1500);
            while Instant::now() < deadline {
                let any_unready = all_bot_ids
                    .iter()
                    .any(|&wid| self.hub.bot_member_needs_ready(room_number, wid));
                if !any_unready {
                    break;
                }
                sleep(Duration::from_millis(15)).await;
            }
        }

        Ok(spawned_ids.len())
    }

    pub async fn fill_bots_for_room(
        &self,
        room_number: u16,
        difficulty: BotDifficulty,
    ) -> io::Result<usize> {
        self.spawn_bots_for_room(room_number, 7, difficulty, None)
            .await
    }

    pub fn set_room_difficulty(&self, room_number: u16, difficulty: BotDifficulty) -> usize {
        self.prune_finished_handles();
        let Ok(state) = self.state.lock() else {
            return 0;
        };
        let Some(group) = state.rooms.get(&room_number) else {
            return 0;
        };
        let count = group.bots.len();
        if count > 0 {
            let _ = group.difficulty_tx.send(difficulty);
        }
        count
    }

    pub async fn clear_bots_for_room(&self, room_number: u16) -> usize {
        let handles: Vec<BotHandle> = {
            let Ok(mut state) = self.state.lock() else {
                return 0;
            };
            let Some(group) = state.rooms.remove(&room_number) else {
                return 0;
            };
            group.bots
        };
        let count = handles.len();
        for handle in &handles {
            let _ = handle.leave_tx.send(true);
        }
        for mut handle in handles {
            if timeout(Duration::from_millis(1200), &mut handle.task)
                .await
                .is_err()
            {
                handle.task.abort();
                let _ = handle.task.await;
            }
            self.release_bot_index(handle.bot_index, Some(handle.wire_id));
        }
        count
    }

    /// Spawn `--initial-bots 1..7` automatically when the local host creates their
    /// first waiting room in Launcher Private Room, waiting until the host finishes
    /// `C->S 585 -> table238 + map117` setup so initial host `C->S 96` map selection
    /// never races guest setup.
    pub async fn maybe_spawn_initial_bots(&self, room_number: u16) -> io::Result<usize> {
        self.spawn_opening_bots(room_number, false).await
    }

    pub(crate) async fn spawn_opening_bots(
        &self,
        room_number: u16,
        ai_battle: bool,
    ) -> io::Result<usize> {
        if (!ai_battle && self.initial_bots == 0) || !self.bot_mode.allows_room_bots() {
            return Ok(0);
        }
        let host_setup_deadline = Instant::now() + Duration::from_secs(12);
        while !self.hub.bot_room_host_is_setup(room_number) {
            if self.hub.bot_room_snapshot_by_number(room_number)?.is_none()
                || Instant::now() >= host_setup_deadline
            {
                return Ok(0);
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
        if ai_battle {
            let Some(snapshot) = self.hub.bot_room_snapshot_by_number(room_number)? else {
                return Ok(0);
            };
            if !snapshot.ai_battle || snapshot.open_slots == 0 {
                return Ok(0);
            }
            return self
                .spawn_bots_for_room(
                    room_number,
                    snapshot.open_slots,
                    self.default_difficulty,
                    None,
                )
                .await;
        }
        if self.initial_bots_used.swap(true, Ordering::AcqRel) {
            return Ok(0);
        }
        self.spawn_bots_for_room(
            room_number,
            usize::from(self.initial_bots),
            self.default_difficulty,
            None,
        )
        .await
    }

    /// Sweep all rooms with active bots; if any room has zero human players left,
    /// immediately despawn all bots in that room so the room closes cleanly with 0 leaks.
    pub async fn sweep_humanless_rooms(&self) {
        let Ok(_guard) = self.spawn_gate.try_lock() else {
            return;
        };
        self.prune_finished_handles();
        let tracked_rooms: Vec<u16> = {
            let Ok(state) = self.state.lock() else {
                return;
            };
            state.rooms.keys().copied().collect()
        };
        if tracked_rooms.is_empty() {
            return;
        }
        let mut to_clear = Vec::new();
        for room_number in tracked_rooms {
            match self.hub.bot_room_snapshot_by_number(room_number) {
                Ok(Some(snap)) => {
                    let has_human = snap
                        .member_teams
                        .iter()
                        .any(|&(_, wid, _)| !self.is_bot_wire_id(wid));
                    if has_human {
                        if let Ok(mut state) = self.state.lock()
                            && let Some(group) = state.rooms.get_mut(&room_number)
                        {
                            group.awaiting_human_join_until = None;
                            if snap.ai_battle && snap.in_waiting_room {
                                // A human left. Retire surplus opponents from the last slots
                                // without releasing their identities until their peers exit.
                                let humans =
                                    snap.member_teams.partition_point(|&(slot, _, _)| slot < 4);
                                for (_, wid, _) in snap.member_teams.iter().skip(2 * humans) {
                                    if let Some(bot) =
                                        group.bots.iter().find(|bot| bot.wire_id == *wid)
                                    {
                                        let _ = bot.leave_tx.send(true);
                                    }
                                }
                            }
                        }
                    } else {
                        let grace_active = self
                            .state
                            .lock()
                            .ok()
                            .and_then(|s| {
                                s.rooms
                                    .get(&room_number)
                                    .and_then(|g| g.awaiting_human_join_until)
                            })
                            .is_some_and(|deadline| Instant::now() < deadline);
                        if !grace_active {
                            to_clear.push(room_number);
                        }
                    }
                }
                Ok(None) => to_clear.push(room_number),
                Err(_) => {}
            }
        }
        for room_number in to_clear {
            let _ = self.clear_bots_for_room(room_number).await;
        }
    }

    pub fn spawn_watchdog(self: &Arc<Self>, mut stop: watch::Receiver<bool>) -> JoinHandle<()> {
        let manager = self.clone();
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(150));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                if *stop.borrow() {
                    break;
                }
                tokio::select! {
                    _ = stop.changed() => break,
                    _ = ticker.tick() => {
                        manager.sweep_humanless_rooms().await;
                    }
                }
            }
            manager.shutdown_all().await;
        })
    }

    pub async fn shutdown_all(&self) {
        let rooms: Vec<u16> = {
            let Ok(state) = self.state.lock() else {
                return;
            };
            state.rooms.keys().copied().collect()
        };
        for room_number in rooms {
            let _ = self.clear_bots_for_room(room_number).await;
        }
        if let Some(ep) = &self.endpoint {
            ep.close(0u32.into(), b"bot manager shutdown");
        }
    }

    /// Host a brand-new Waiting Room on behalf of Matchmaking / Tournament bot-fill
    /// (`C->S 81` + optional extra guest bots `C->S 82`), returning `((room_session, room_id), bot_names)`.
    pub async fn host_match_room_with_bots(
        &self,
        title: &str,
        bot_count: usize,
        difficulty: BotDifficulty,
        expected_humans: usize,
    ) -> io::Result<((u16, u32), Vec<String>)> {
        if self.bot_mode != BotMode::Full {
            return Err(io::Error::other(
                "matchmaking bot room hosting requires BotMode::Full",
            ));
        }
        let Some(endpoint) = self.endpoint.clone() else {
            return Err(io::Error::other("bot manager QUIC endpoint not active"));
        };
        let room_locale = if !self.env_locale_pinned
            && let Some(detected) = BotLocale::detect_from_text(title)
        {
            detected
        } else {
            self.locale()
        };
        let total_bots = bot_count.clamp(1, 7);
        let min_members_to_start = (expected_humans.max(1) + total_bots).clamp(2, 8);
        let Some(host_bot_idx) = self.reserve_bot_index(room_locale) else {
            return Err(io::Error::other("no free bot accounts for match room"));
        };
        let auth = match self.auth_for_bot(host_bot_idx, room_locale).await {
            Ok(auth) => auth,
            Err(err) => {
                self.release_bot_index(host_bot_idx, None);
                return Err(err);
            }
        };
        let host_bot_name = auth.display_name().to_owned();
        let chosen_char = POPULAR_BOT_CHARACTERS[host_bot_idx % POPULAR_BOT_CHARACTERS.len()];
        self.set_pending_bot_loadout(host_bot_idx, chosen_char, difficulty);
        let (difficulty_tx, difficulty_rx) = watch::channel(difficulty);
        let (leave_tx, leave_rx) = watch::channel(false);
        let spec = BotSpawnSpec {
            bot_index: host_bot_idx,
            endpoint,
            server_addr: self.server_addr,
            relay_addr: self.relay_addr,
            login_port: self.login_port,
            channel_port: self.channel_port,
            auth,
            room_session: 0,
            room_id: 0,
            ai_battle: false,
            host_create: Some(BotHostCreateSpec {
                title: title.to_owned(),
                min_members_to_start,
            }),
            password_bytes: Vec::new(),
            player_choices: true,
            initial_character: chosen_char,
            initial_team: 3,
            difficulty_rx,
            leave_rx,
            hub: self.hub.clone(),
        };
        let (joined_tx, joined_rx) = oneshot::channel();
        let task = tokio::spawn(run_bot_peer(spec, joined_tx));
        let info = match joined_rx.await {
            Ok(Ok(info)) => info,
            _ => {
                let _ = leave_tx.send(true);
                task.abort();
                self.release_bot_index(host_bot_idx, None);
                return Err(io::Error::other("host bot failed to create match room"));
            }
        };
        if let Ok(mut state) = self.state.lock() {
            state.bot_wire_ids.insert(info.wire_id);
            state
                .bot_wire_loadouts
                .insert(info.wire_id, (host_bot_idx, chosen_char, difficulty));
            let group = state
                .rooms
                .entry(info.room_session)
                .or_insert_with(|| RoomBotGroup {
                    difficulty_tx: difficulty_tx.clone(),
                    bots: Vec::new(),
                    awaiting_human_join_until: None,
                });
            group.awaiting_human_join_until = Some(Instant::now() + Duration::from_secs(25));
            group.bots.push(BotHandle {
                bot_index: host_bot_idx,
                display_name: host_bot_name.clone(),
                wire_id: info.wire_id,
                leave_tx,
                task,
            });
        }
        let mut names = vec![host_bot_name];
        if total_bots > 1 {
            let _ = self
                .spawn_bots_for_room(info.room_session, total_bots - 1, difficulty, None)
                .await;
            if let Ok(state) = self.state.lock()
                && let Some(group) = state.rooms.get(&info.room_session)
            {
                names = group.bots.iter().map(|b| b.display_name.clone()).collect();
            }
        }
        Ok(((info.room_session, info.room_id), names))
    }

    pub fn into_match_bot_filler(
        self: Arc<Self>,
        handle: tokio::runtime::Handle,
    ) -> Arc<dyn crate::f6_matchmaking_tournament::MatchBotFiller> {
        Arc::new(BotManagerMatchBotFiller {
            manager: self,
            handle,
        })
    }
}

struct BotManagerMatchBotFiller {
    manager: Arc<BotManager>,
    handle: tokio::runtime::Handle,
}

impl crate::f6_matchmaking_tournament::MatchBotFiller for BotManagerMatchBotFiller {
    fn can_fill_bots(&self, account_id: i64, player_name: &str) -> bool {
        self.manager
            .player_allows_matchmaking_bots((account_id > 0).then_some(account_id), player_name)
    }

    fn spawn_bots_for_match(
        &self,
        req: &crate::f6_matchmaking_tournament::BotFillRequest,
    ) -> io::Result<crate::f6_matchmaking_tournament::BotFillOutcome> {
        use crate::f6_matchmaking_tournament::{
            BotDifficulty as MmDiff, BotFillOutcome, QueueKind,
        };
        let diff = match req.difficulty {
            MmDiff::Easy => BotDifficulty::Easy,
            MmDiff::Normal => BotDifficulty::Normal,
            MmDiff::Hard => BotDifficulty::Hard,
            MmDiff::Pro => BotDifficulty::Pro,
        };
        let prefix = match req.queue_kind {
            QueueKind::NormalQuick671 => "[Quick]",
            QueueKind::RankedCaJjang672 => "[CAJjang]",
            QueueKind::WeeklyLadder674 => "[Ladder]",
            QueueKind::TournamentElim695 => "[Cup]",
        };
        let title = format!("{prefix} {}", req.map_name);
        let (hosted_room, bot_names) =
            self.handle
                .block_on(
                    self.manager
                        .host_match_room_with_bots(&title, req.bot_count, diff, 1),
                )?;
        if let Some(events) = &self.manager.events {
            let _ = events.try_send(serde_json::json!({
                "event": "bot_match_room_hosted",
                "queue_kind": format!("{:?}", req.queue_kind),
                "room_session": hosted_room.0,
                "room_id": hosted_room.1,
                "bot_count": req.bot_count,
            }));
        }
        Ok(BotFillOutcome {
            bot_names,
            hosted_room: Some(hosted_room),
        })
    }
}

/// Assign balanced teams in Team/Manner mode (ensuring equal bucket sizes even for
/// odd player totals such as `1v1v1`, `1v1v1v1v1`, `1x7` so `CA.exe`'s `BalancedManner`
/// start gate `sub_DCAD80` never rejects with code `7`), co-op `0` in single-team
/// co-op modes, or varied opposing color buckets in Free mode.
pub fn choose_balanced_bot_team(
    coop_single_team: bool,
    team_mode: bool,
    existing_teams: &[u8],
) -> u8 {
    choose_balanced_bot_team_for_total(
        coop_single_team,
        team_mode,
        existing_teams,
        existing_teams.len() + 1,
    )
}

pub fn choose_balanced_bot_team_for_total(
    coop_single_team: bool,
    team_mode: bool,
    existing_teams: &[u8],
    final_total: usize,
) -> u8 {
    if coop_single_team {
        return 0;
    }
    const PALETTE: [u8; 8] = [3, 1, 5, 6, 7, 2, 4, 0];
    if team_mode {
        let mut counts: HashMap<u8, usize> = HashMap::new();
        for &t in existing_teams {
            *counts.entry(t).or_insert(0) += 1;
        }
        if counts.is_empty() {
            return 0;
        }
        let distinct = counts.len();
        let min_count = counts.values().copied().min().unwrap_or(0);
        let max_count = counts.values().copied().max().unwrap_or(0);
        if distinct == 1 {
            // Only one team exists so far (e.g. Host on Red 0): always open an opposing team.
            return PALETTE
                .into_iter()
                .find(|t| !counts.contains_key(t))
                .unwrap_or(3);
        }
        if min_count < max_count {
            // Currently unbalanced (e.g. 2v1): always fill a smallest existing bucket first.
            let mut order = vec![0u8];
            order.extend(PALETTE);
            for cand in order {
                if counts.get(&cand).copied() == Some(min_count) {
                    return cand;
                }
            }
        }
        // All existing teams currently have equal size `k == min_count == max_count`.
        // If `k == 1` and adding to existing buckets cannot keep buckets equal for `final_total`
        // (e.g. 1v1 + 1 bot -> 3 players -> 1v1v1; or 1v1v1 + 1 bot -> 4 players -> 1v1v1v1),
        // open a fresh distinct color bucket so `BalancedManner` stays 100% startable!
        let target_total = final_total.max(existing_teams.len() + 1);
        if min_count == 1
            && (distinct >= 3 || !target_total.is_multiple_of(distinct))
            && let Some(fresh) = PALETTE.into_iter().find(|t| !counts.contains_key(t))
        {
            return fresh;
        }
        // Even batch or 2-team-divisible target (e.g. 2v2, 3v3, 4v4): grow Red/Blue evenly.
        let red_count = counts.get(&0).copied().unwrap_or(0);
        let blue_id = existing_teams
            .iter()
            .copied()
            .find(|&t| t != 0)
            .unwrap_or(3);
        let blue_count = counts.get(&blue_id).copied().unwrap_or(0);
        if blue_count <= red_count { blue_id } else { 0 }
    } else {
        // Free mode: pick distinct opposing color buckets first (`3, 1, 5, 6, 7, 2, 4, 0`)
        // so PvP victory (`four_results`) and `Start104` always see >= 2 teams!
        PALETTE
            .into_iter()
            .min_by_key(|&cand| existing_teams.iter().filter(|&&t| t == cand).count())
            .unwrap_or(3)
    }
}
