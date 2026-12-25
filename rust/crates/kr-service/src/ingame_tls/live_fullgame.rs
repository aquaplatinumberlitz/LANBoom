//! Opt-in native lobby adapters. The transport owns the identity, phase,
//! sequence and budgets; the feature implementations own their packet bodies.
use super::{Driver, Ipv4Addr, Lane, Resources, native};
use crate::{
    account_bridge::{local::LocalAuthority, wire::ChannelIdentity},
    account_serving::{Active, Config},
    accounts::Store,
    choco_chat::{ChocoChatPresence, ChocoChatSession, F5PlazaZone},
    custom_map_store::{
        CustomMapPolicy, CustomMapPublication, CustomMapStore, NativeMapRecord, ValidatedCustomMap,
    },
    f4_extended_policy::PrimarySession,
    f4_security_kits::F4SecurityKitsRuntime,
    f4_shop_mypage_state::{DeepF4Runtime, DeepF4Session, ShopMyPageState},
    f5_choco_bridge::F5ChocoBridge,
    f5_choco_router::{C4Delivery, C4Route, PlazaConfig, PlazaProjection},
    f6_event_dispatcher::{F6EventDispatcher, F6SeasonalSession},
    f6_live_events::F6LiveEventsEngine,
    f6_matchmaking_tournament::{
        F6MatchmakingTournamentEngine, F6MatchmakingTournamentRuntime, MatchActor, MatchBotFiller,
        NoopMatchBotFiller,
    },
    f6_policy::F6EventPolicy,
    f7_custom_map_sync::{
        CustomMapActor, CustomMapObjectDispatcher, CustomMapObjectPolicy, CustomMapSyncError,
    },
};
use kr_wire::kr00967::{
    self as wire,
    custom_map::{
        CustomMapHashSlot, CustomMapPublish, CustomMapReply, CustomMapRequest, NativeCustomMap,
        NativeSpawnGroup,
    },
};
use kr_wire::{Width, read_uint};
use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{mpsc, oneshot};

/// Decode the obfuscated scalar body used by S→C 519 for diagnostics.
/// `quick_join_target519` is not a little-endian tuple: KR wire integers are
/// encoded with the per-width masks in `kr_wire::write_uint`.
fn decode_target519(body: &[u8]) -> (u16, u32) {
    if body.len() != 6 {
        return (0, 0);
    }
    let Ok(session) = read_uint(&body[..2], Width::U16) else {
        return (0, 0);
    };
    let Ok(room_id) = read_uint(&body[2..], Width::U32) else {
        return (0, 0);
    };
    (session as u16, room_id as u32)
}

const FEATURE_BODY: usize = 4096;
const MAP_BODY: usize = 65_536;
const CONNECTION_FRAMES: usize = 4096;
const DELIVERY_LIMIT: usize = 1024;

fn denied() -> io::Error {
    io::Error::other("native full-game request denied")
}

fn utc() -> io::Result<i64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .ok_or_else(denied)
}

pub(super) struct CustomMapRoomResolution {
    pub wire_id: u32,
    pub code: u16,
    pub table_index: u32,
    pub width: u16,
    pub height: u16,
    pub spawn_count: usize,
    pub block_cells: Vec<(u8, u8)>,
    pub load_delivery: C4Delivery,
}
#[derive(Clone, Copy)]
pub(super) enum Family {
    F4,
    Guild,
    Couple,
    Megaphone,
    Plaza,
    F6,
    F7,
}

pub(crate) struct LiveFullGameHub {
    database: PathBuf,
    player_full_game_mode: bool,
    has_plaza: bool,
    has_megaphone: bool,
    unlock_all_state: Arc<AtomicBool>,
    social: Option<Mutex<Social>>,
    f4: Option<DeepF4Service>,
    f6: Option<SeasonalRuntime>,
    exchange: Mutex<crate::f6_exchange::F6ExchangeEngine>,
    matchmaking: Option<F6MatchmakingTournamentRuntime>,
    bot_manager: Mutex<Option<Arc<crate::bot_ai::BotManager>>>,
    maps: Option<Mutex<CustomMapLobby>>,
    events: mpsc::Sender<serde_json::Value>,
}

impl LiveFullGameHub {
    pub(super) async fn new(
        config: &Config,
        accounts: Option<&Active>,
        channel_port: u16,
        events: mpsc::Sender<serde_json::Value>,
    ) -> io::Result<Option<Arc<Self>>> {
        if !config.player_full_game_mode
            && config.f4_extended_policy.is_none()
            && config.f5_social_policy.is_none()
            && config.f6_events_policy.is_none()
            && config.f7_custom_map_policy.is_none()
        {
            return Ok(None);
        }
        let mut social = None;
        let mut has_plaza = false;
        let mut has_megaphone = false;
        let unlock_all_state = accounts
            .map(|a| a.unlock_all_state().clone())
            .unwrap_or_else(|| Arc::new(AtomicBool::new(config.unlock_all_catalog)));
        let initial_unlock_all = unlock_all_state.load(Ordering::Relaxed);
        if config.f5_social_policy.is_some() {
            let policy = config.f5_social_policy()?;
            let square = policy.plaza_zones.contains_key(&F5PlazaZone::Square);
            has_megaphone = policy.megaphone.is_some();
            let mut bridge = F5ChocoBridge::new(policy, true).map_err(|_| denied())?;
            bridge.set_unlock_all(initial_unlock_all);
            if square {
                if channel_port == 0 {
                    return Err(denied());
                }
                bridge
                    .configure_plaza(PlazaConfig {
                        endpoint: wire::PlazaEndpoint {
                            selector: 1,
                            aux: 0,
                            // The client converts the decoded address with htonl before connect.
                            ip_u32: u32::from(Ipv4Addr::LOCALHOST),
                            port_u16: channel_port,
                        },
                        map: wire::PlazaMap {
                            map: "LobbySquare01".into(),
                            theme: "Square".into(),
                            aux: 0,
                        },
                    })
                    .map_err(|_| denied())?;
                has_plaza = true;
            }
            social = Some(Mutex::new(Social {
                bridge,
                primary: HashMap::new(),
                square: HashMap::new(),
                plaza_visits: HashMap::new(),
            }));
        }
        let f4 = if config.f4_extended_policy.is_some() {
            Some(DeepF4Service {
                security: accounts.ok_or_else(denied)?.f4_security_kits().clone(),
            })
        } else {
            None
        };
        let is_english = config.is_english_shop();
        let f6 = if config.f6_events_policy.is_some() {
            let policy = config.f6_event_policy()?;
            let policy = if config.player_full_game_mode
                && policy.audit_summary().enabled_core_count == 0
                && policy.audit_summary().enabled_extended_count == 0
            {
                F6EventPolicy::full_game_default()
            } else {
                policy
            };
            Some(
                SeasonalRuntime::open(
                    config.database.clone(),
                    policy,
                    config.player_full_game_mode,
                    is_english,
                )
                .await?,
            )
        } else if config.player_full_game_mode {
            Some(
                SeasonalRuntime::open(
                    config.database.clone(),
                    F6EventPolicy::full_game_default(),
                    true,
                    is_english,
                )
                .await?,
            )
        } else {
            None
        };
        let matchmaking = if config.player_full_game_mode || config.f6_events_policy.is_some() {
            Some(
                F6MatchmakingTournamentRuntime::open(
                    config.database.clone(),
                    Arc::new(NoopMatchBotFiller),
                )
                .await?,
            )
        } else {
            None
        };
        let maps = if config.f7_custom_map_policy.is_some() {
            let mut policy = config.f7_custom_map_policy()?;
            if config.player_full_game_mode && !policy.enabled {
                policy.enabled = true;
            }
            config
                .open_custom_map_store(policy)?
                .map(|store| Mutex::new(CustomMapLobby::new_with_lang(store, is_english)))
        } else if config.player_full_game_mode {
            config
                .open_custom_map_store(CustomMapPolicy {
                    enabled: true,
                    ..CustomMapPolicy::default()
                })?
                .map(|store| Mutex::new(CustomMapLobby::new_with_lang(store, is_english)))
        } else {
            None
        };
        let hub = Arc::new(Self {
            database: config.database.clone(),
            player_full_game_mode: config.player_full_game_mode,
            has_plaza,
            has_megaphone,
            unlock_all_state,
            social,
            f4,
            f6,
            exchange: Mutex::new(crate::f6_exchange::F6ExchangeEngine::new()),
            matchmaking,
            bot_manager: Mutex::new(None),
            maps,
            events,
        });
        if hub.matchmaking.is_some() {
            let weak = Arc::downgrade(&hub);
            tokio::spawn(async move {
                let mut ticker = tokio::time::interval(Duration::from_millis(500));
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                loop {
                    ticker.tick().await;
                    let Some(live) = weak.upgrade() else {
                        break;
                    };
                    let Some(mm) = live.matchmaking.as_ref() else {
                        break;
                    };
                    let online = live.online_player_count();
                    if let Ok(deliveries) = mm.poll_tick(online).await
                        && !deliveries.is_empty()
                    {
                        live.deliver_c4_packets(deliveries);
                    }
                }
            });
        }
        Ok(Some(hub))
    }

    pub(super) fn has_social(&self) -> bool {
        self.social.is_some()
    }

    pub(crate) fn set_unlock_all(&self, enabled: bool) {
        self.unlock_all_state.store(enabled, Ordering::SeqCst);
        if let Ok(mut social) = self.social() {
            social.bridge.set_unlock_all(enabled);
        }
    }

    /// True if `player_id` currently has a live primary session registered in `Social`.
    pub(super) fn is_player_online(&self, player_id: i64) -> bool {
        self.social()
            .map(|social| social.primary.contains_key(&player_id))
            .unwrap_or(false)
    }

    /// True if `player_id` currently has an active Plaza Square sub-stream.
    pub(super) fn is_player_in_square(&self, player_id: i64) -> bool {
        self.social()
            .map(|social| social.in_plaza(player_id) || social.square.contains_key(&player_id))
            .unwrap_or(false)
    }

    /// Push ordered `C4Delivery` frames (preserving `object_subtype`) via `Social::deliver`.
    pub(crate) fn deliver_c4_packets(
        &self,
        packets: impl IntoIterator<Item = C4Delivery>,
    ) -> usize {
        let Ok(mut social) = self.social() else {
            return 0;
        };
        let filtered: Vec<C4Delivery> = packets
            .into_iter()
            .filter(|p| {
                let accepted = social.primary.contains_key(&p.recipient)
                    || social.square.contains_key(&p.recipient);
                if accepted && p.opcode == 519 {
                    let (room_session, room_id) = decode_target519(&p.body);
                    let _ = self.events.try_send(serde_json::json!({
                        "event": "native_tls_f6_target519_delivery",
                        "source": "poll_tick",
                        "opcode": 519,
                        "recipient": p.recipient,
                        "room_session": room_session,
                        "room_id": room_id,
                        "body_len": p.body.len(),
                    }));
                }
                accepted
            })
            .collect();
        let count = filtered.len();
        social.deliver(filtered);
        count
    }

    /// F6-10B Exchange (`CExchangeStage`): seat entry on `setup585`.
    pub(super) fn exchange_enter_room(
        &self,
        player_id: i64,
        display_name: String,
        room_id: u32,
        slot: u8,
    ) -> io::Result<Vec<C4Delivery>> {
        let all = self.exchange.lock().map_err(|_| denied())?.enter_room(
            room_id,
            player_id,
            display_name,
            slot,
        )?;
        let (direct, remote): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|d| d.recipient == player_id);
        if !remote.is_empty() {
            self.deliver_c4_packets(remote);
        }
        Ok(direct)
    }

    /// F6-10B Exchange (`CExchangeStage`): seat departure on leave/disconnect.
    pub(super) fn exchange_leave_room(&self, player_id: i64, room_id: u32) {
        if let Ok(mut ex) = self.exchange.lock()
            && let Ok(all) = ex.leave_room(room_id, player_id)
        {
            let remote: Vec<_> = all
                .into_iter()
                .filter(|d| d.recipient != player_id)
                .collect();
            if !remote.is_empty() {
                self.deliver_c4_packets(remote);
            }
        }
    }

    /// F6-10B Exchange (`CExchangeStage`): handle `C->S 111` (lock/unlock/execute) with live `S->C 224` bag sync.
    pub(super) async fn exchange_handle_111(
        self: &Arc<Self>,
        owner: LocalAuthority,
        room_id: u32,
        body: Vec<u8>,
        resources: &Resources,
    ) -> io::Result<Vec<C4Delivery>> {
        let player_id = owner.player().player_id;
        let (all, traded_players) = self
            .blocking(move |hub| {
                let mut store = hub.store()?;
                let now = utc()?;
                let mut ex = hub.exchange.lock().map_err(|_| denied())?;
                ex.handle_111(&mut store, room_id, player_id, &body, now)
            })
            .await?;
        let (mut direct, mut remote): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|d| d.recipient == player_id);
        for traded_pid in traded_players {
            if let Some(bag) = super::build_f4_inventory_224_payload(traded_pid, resources).await? {
                let pkt = C4Delivery::packet(
                    traded_pid,
                    wire::inventory::Inventory224::OPCODE,
                    bag.payload,
                );
                if traded_pid == player_id {
                    direct.push(pkt);
                } else {
                    remote.push(pkt);
                }
            }
        }
        if !remote.is_empty() {
            self.deliver_c4_packets(remote);
        }
        Ok(direct)
    }

    pub(crate) fn online_player_count(&self) -> usize {
        let active_bots = self
            .bot_manager
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|bm| bm.total_active_bots()))
            .unwrap_or(0);
        self.online_human_count(active_bots)
    }

    pub(crate) fn online_human_count(&self, active_bots: usize) -> usize {
        self.social()
            .map(|s| s.primary.len().saturating_sub(active_bots))
            .unwrap_or(1)
            .max(1)
    }

    /// Attach `BotManager` for both online human counting and matchmaking/tournament bot filling.
    pub(crate) async fn attach_bot_manager(
        &self,
        manager: Arc<crate::bot_ai::BotManager>,
        handle: tokio::runtime::Handle,
    ) -> io::Result<()> {
        if let Ok(mut guard) = self.bot_manager.lock() {
            *guard = Some(manager.clone());
        }
        self.set_matchmaking_bot_filler(manager.into_match_bot_filler(handle))
            .await
    }

    /// Detach `BotManager` during service shutdown so its cloned event logger sender drops cleanly.
    pub(crate) fn detach_bot_manager(&self) {
        if let Ok(mut guard) = self.bot_manager.lock() {
            *guard = None;
        }
    }

    /// Plug in `BotManager` (or custom `MatchBotFiller`) for matchmaking/tournament bot filling.
    pub(crate) async fn set_matchmaking_bot_filler(
        &self,
        filler: Arc<dyn MatchBotFiller>,
    ) -> io::Result<()> {
        let Some(mm) = self.matchmaking.as_ref() else {
            return Ok(());
        };
        mm.set_bot_filler(filler).await
    }

    /// Settle a completed ranked / weekly-ladder match and push updated rating frames.
    #[allow(dead_code)]
    pub(crate) async fn settle_ranked_match(
        &self,
        match_id: u64,
        winner_player_id: Option<i64>,
    ) -> io::Result<()> {
        let Some(mm) = self.matchmaking.as_ref() else {
            return Ok(());
        };
        let deliveries = mm.settle_match(match_id, winner_player_id, utc()?).await?;
        self.deliver_c4_packets(deliveries);
        Ok(())
    }

    /// Settle any active queued matchmaking or tournament round for `player_id` on `S->C 175`,
    /// and grant `+1` F6-11 CAMarble dice + `+1` Bingo draw.
    pub(crate) async fn settle_player_match_outcome(
        &self,
        player_id: i64,
        won: bool,
        festa_duration: Option<u32>,
    ) -> io::Result<()> {
        if let Some(mm) = self.matchmaking.as_ref()
            && let Ok(now) = utc()
            && let Ok(deliveries) = mm.settle_player_outcome(player_id, won, now).await
            && !deliveries.is_empty()
        {
            self.deliver_c4_packets(deliveries);
        }
        if let Some(f6) = self.f6.as_ref()
            && let Ok(deliveries) = f6
                .match_completed(player_id, festa_duration.map(|seconds| (won, seconds)))
                .await
            && !deliveries.is_empty()
        {
            self.deliver_c4_packets(deliveries);
        }
        Ok(())
    }

    /// F6-11B: Emit `S->C 273` carrying only `"CAMarble2.luc"` once `CLobbyStage` (Stage 11)
    /// is active (triggered on Lobby `C->S 585`) so `sub_BE9EA0` creates & shows button `6037`.
    pub(super) async fn camarble_stage11_sync_273(
        &self,
        owner: LocalAuthority,
    ) -> io::Result<Vec<C4Delivery>> {
        let Some(f6) = self.f6.as_ref() else {
            return Ok(Vec::new());
        };
        f6.camarble_sync_273(owner).await
    }

    /// F6-11A: Create and return a post-match 3-card `LuckyCard` offer (`S->C 584`).
    pub(super) async fn emit_lucky_card_offer_584(
        &self,
        owner: LocalAuthority,
        round_tag: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let Some(f6) = self.f6.as_ref() else {
            return Ok(Vec::new());
        };
        f6.lucky_card_offer(owner, round_tag).await
    }

    /// F6-11C: Execute `/bingo` chat command -> atomic 5x5 draw + native `S->C 32 case 16` popup.
    pub(super) async fn try_execute_f6_bingo_chat_command(
        &self,
        owner: LocalAuthority,
        body18: &[u8],
        resources: &Resources,
    ) -> io::Result<Option<Vec<C4Delivery>>> {
        let Some(f6) = self.f6.as_ref() else {
            return Ok(None);
        };
        let Ok(text) = wire::room_chat18(body18) else {
            return Ok(None);
        };
        let cmd = text.trim().trim_start_matches(['!', '/', '.', '@']);
        if !cmd.eq_ignore_ascii_case("bingo") && !cmd.eq_ignore_ascii_case("drawbingo") {
            return Ok(None);
        }
        owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        let player_id = owner.player().player_id;
        let mut deliveries = f6.bingo_draw(owner).await?;
        if let Some(bag) = super::build_f4_inventory_224_payload(player_id, resources).await? {
            deliveries.push(C4Delivery::packet(
                player_id,
                wire::inventory::Inventory224::OPCODE,
                bag.payload,
            ));
        }
        Ok(Some(deliveries))
    }

    /// Push ordered `(opcode, body)` frames to an online `player_id` via `Social::deliver`
    /// (automatically routing to Square if the player is in Plaza, else Primary).
    pub(crate) fn deliver_packets_to_player(
        &self,
        player_id: i64,
        packets: &[(u32, Vec<u8>)],
    ) -> bool {
        let Ok(mut social) = self.social() else {
            return false;
        };
        if !social.primary.contains_key(&player_id) && !social.square.contains_key(&player_id) {
            return false;
        }
        social.deliver(
            packets
                .iter()
                .map(|(opcode, body)| C4Delivery::packet(player_id, *opcode, body.clone())),
        );
        true
    }

    pub(super) async fn evict_primary_for_channel_move(self: &Arc<Self>, player_id: i64) {
        if self.social.is_none() {
            return;
        }
        let _ = self
            .blocking(move |hub| {
                let mut social = hub.social()?;
                if let Some((session, _)) = social.primary.remove(&player_id) {
                    social.square.remove(&player_id);
                    social.plaza_visits.remove(&player_id);
                    if let Ok(packets) = social.bridge.disconnect_session(session) {
                        social.deliver(packets);
                    }
                }
                Ok(())
            })
            .await;
    }

    pub(super) fn is_plaza_chat_shortcut(&self, body: &[u8]) -> bool {
        self.has_plaza && is_plaza_chat_command(body)
    }

    pub(super) fn f6_chat_shortcut_input(&self, body: &[u8]) -> Option<io::Result<native::Input>> {
        self.f6.as_ref()?;
        let text = wire::room_chat18(body).ok()?;
        let cmd = text.trim().trim_start_matches(['!', '/', '.', '@']);
        let (opcode, encoded) = if cmd.eq_ignore_ascii_case("attendance")
            || cmd.eq_ignore_ascii_case("diemdanh")
            || cmd.eq_ignore_ascii_case("mission")
        {
            (
                759,
                wire::f6_events::DailyMissionRequest759::Open { user_idx: 0 }.encode(),
            )
        } else if cmd.eq_ignore_ascii_case("stamp") {
            (
                759,
                wire::f6_events::DailyMissionRequest759::Claim {
                    user_idx: 0,
                    mission_id: 1,
                }
                .encode(),
            )
        } else if cmd.eq_ignore_ascii_case("tlshop") {
            (
                594,
                wire::f6_events::TlShopFrame {
                    tag: 0,
                    inner: vec![0],
                }
                .encode(),
            )
        } else if cmd.eq_ignore_ascii_case("capass") {
            let enc = wire::custom_map::encode_smart_stream_18_raw(&[0]).and_then(|payload| {
                wire::f6_events::SeasonalBuffer { tag: 0, payload }
                    .encode(wire::f6_events::SeasonalBufferRoute::CAPassRequest)
            });
            (668, enc)
        } else if cmd.eq_ignore_ascii_case("magicmarket") {
            let enc = wire::custom_map::encode_smart_stream_18_raw(&[0]).and_then(|payload| {
                wire::f6_events::SeasonalBuffer { tag: 0, payload }
                    .encode(wire::f6_events::SeasonalBufferRoute::MagicMarketRequest)
            });
            (667, enc)
        } else if cmd.eq_ignore_ascii_case("tournament")
            || cmd.eq_ignore_ascii_case("cup")
            || cmd.eq_ignore_ascii_case("giaidau")
        {
            (
                695,
                wire::matching_tournament::TournamentElimReq695 {
                    tournament_id: wire::matching_tournament::TournamentElimReq695::GLOBAL_OPEN_ID,
                }
                .encode(),
            )
        } else {
            return None;
        };
        Some(encoded.and_then(|p| native::Input::new(opcode, zeroize::Zeroizing::new(p))))
    }

    pub(super) async fn lobby_enter_f6(
        &self,
        owner: LocalAuthority,
    ) -> io::Result<Vec<C4Delivery>> {
        let mut out = if let Some(f6) = self.f6.as_ref() {
            f6.lobby_enter(owner.clone()).await?
        } else {
            Vec::new()
        };
        if let Some(mm) = self.matchmaking.as_ref() {
            let p = owner.player();
            let actor = MatchActor {
                account_id: p.account_id,
                player_id: p.player_id,
                wire_id: p.wire_id,
                display_name: p.display_name.clone(),
                level: 1,
            };
            if let Ok(body) = wire::matching_tournament::CaJjangMatchReq672::QueryDetail.encode()
                && let Ok(now) = utc()
                && let Ok(mm_pkts) = mm.dispatch(actor, 672, 2, 0, body, None, now).await
            {
                out.extend(mm_pkts);
            }
        }
        Ok(out)
    }

    pub(super) fn set_custom_map_table_indices(&self, indices: [(u16, u32); 5]) {
        if let Some(maps) = self.maps.as_ref()
            && let Ok(mut lobby) = maps.lock()
        {
            lobby.table_indices = Some(indices);
        }
    }

    pub(super) fn custom_map_for_guest(&self, player_id: i64, key: u32) -> io::Result<C4Delivery> {
        let lobby = self
            .maps
            .as_ref()
            .ok_or_else(denied)?
            .lock()
            .map_err(|_| denied())?;
        let record = lobby.store.load_native(key).map_err(|_| denied())?;
        lobby.room_load_delivery(player_id, &record)
    }

    pub(super) fn resolve_custom_map_for_room(
        &self,
        player_id: i64,
        code_hint: Option<u16>,
        table_index_hint: Option<u32>,
    ) -> io::Result<CustomMapRoomResolution> {
        let mut lobby = self
            .maps
            .as_ref()
            .ok_or_else(denied)?
            .lock()
            .map_err(|_| denied())?;
        lobby.resolve_for_room(player_id, code_hint, table_index_hint)
    }

    pub(super) fn family(&self, opcode: u32) -> Option<Family> {
        Some(match opcode {
            665 | 707 | 719 | 720 if self.f4.is_some() => Family::F4,
            53 | 80 | 567 | 611 | 612 | 613 | 614 | 615 | 616 | 617 | 618 | 619 | 620 | 621
            | 622 | 623 | 624 | 625 | 626 | 628 | 629 | 630 | 631 | 632 | 633 | 640 | 763
                if self.social.is_some() =>
            {
                Family::Guild
            }
            537 | 539 | 540 | 550 | 551 | 552 | 553 | 554 | 556 | 557 | 558 | 559 | 560 | 561
            | 670
                if self.social.is_some() =>
            {
                Family::Couple
            }
            76 | 259 if self.has_megaphone => Family::Megaphone,
            689 | 690 if self.social.is_some() => Family::Plaza,
            opcode
                if (F6LiveEventsEngine::recognizes(opcode) && self.f6.is_some())
                    || (F6MatchmakingTournamentEngine::recognizes(opcode)
                        && self.matchmaking.is_some()) =>
            {
                Family::F6
            }
            268 if self.maps.is_some() => Family::F7,
            _ => return None,
        })
    }

    pub(super) fn family_for_input(&self, input: &native::Input) -> Option<Family> {
        if input.opcode == 519
            && self.social.is_some()
            && wire::CouplePostBreakup519::decode(input.body()).is_ok_and(|p| p.kind == 7)
        {
            return Some(Family::Couple);
        }
        if input.opcode == 763
            && self.has_megaphone
            && input.mode() == wire::OBJECT_PACKET_MODE
            && matches!(input.subtype(), 2 | 3 | 4 | 6 | 7)
        {
            return Some(Family::Megaphone);
        }
        if input.opcode == wire::custom_map::C2S_CUSTOM_MAP_OPCODE
            && self.f6.is_some()
            && input.mode() == wire::OBJECT_PACKET_MODE
            && matches!(
                input.subtype(),
                wire::custom_map::C2S_SUB_LOAD_FESTA
                    | wire::custom_map::C2S_SUB_FESTA_CHANGE_VOTE
                    | wire::custom_map::C2S_SUB_FESTA_VOTE
            )
        {
            return Some(Family::F6);
        }
        self.family(input.opcode)
    }

    pub(super) fn body_limit(&self, opcode: u32) -> Option<usize> {
        if opcode == 519 && self.social.is_some() {
            return Some(FEATURE_BODY);
        }
        Some(match self.family(opcode)? {
            Family::F7 => MAP_BODY,
            _ => FEATURE_BODY,
        })
    }

    async fn blocking<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&Self) -> io::Result<T> + Send + 'static,
    ) -> io::Result<T> {
        let hub = self.clone();
        tokio::task::spawn_blocking(move || work(&hub))
            .await
            .map_err(|_| denied())?
    }

    fn store(&self) -> io::Result<Store> {
        Store::open_existing(&self.database).map_err(|_| denied())
    }

    fn social(&self) -> io::Result<std::sync::MutexGuard<'_, Social>> {
        self.social
            .as_ref()
            .ok_or_else(denied)?
            .lock()
            .map_err(|_| denied())
    }

    pub(super) async fn register(
        self: &Arc<Self>,
        owner: LocalAuthority,
        claim: Option<ChannelIdentity>,
    ) -> io::Result<Option<Primary>> {
        if self.social.is_none() {
            return Ok(None);
        }
        let claim = claim.ok_or_else(denied)?;
        owner.inspect().await.map_err(Driver::authority_error)?;
        let route_hub = Arc::downgrade(self);
        self.blocking(move |hub| {
            let mut social = hub.social()?;
            let mut store = hub.store()?;
            let player = owner.player().player_id;
            let conn_id = owner.connection();
            if let Some(&(old_session, ref old_box)) = social.primary.get(&player) {
                if old_box.connection == conn_id {
                    return Err(denied());
                }
                social.primary.remove(&player);
                social.square.remove(&player);
                social.plaza_visits.remove(&player);
                if let Ok(packets) = social.bridge.disconnect_session(old_session) {
                    social.deliver(packets);
                }
            }
            let token = Arc::new(owner.item_use_token().map_err(Driver::authority_error)?);
            let now = utc()?;
            let session = social
                .bridge
                .register_session(&mut store, player, token, ChocoChatPresence::default(), now)
                .map_err(|_| denied())?;
            let (sender, receiver) = mailbox(conn_id);
            social.primary.insert(player, (session, sender));
            if store
                .social_couple_for_player(player, now)
                .ok()
                .flatten()
                .is_some()
                && let Ok(status) = social.bridge.couple_status(&mut store, session, now)
            {
                social.deliver(vec![status]);
            }
            Ok(Some(Primary {
                route: Route {
                    hub: route_hub,
                    session,
                    kind: C4Route::Primary,
                    stream: owner.connection(),
                },
                receiver,
                claim,
                exit_notice: false,
                return_ack: false,
            }))
        })
        .await
    }

    pub(super) async fn dispatch(
        self: &Arc<Self>,
        family: Family,
        owner: LocalAuthority,
        primary: Option<&Primary>,
        input: native::Input,
        resources: &Resources,
    ) -> io::Result<Vec<C4Delivery>> {
        // The caller has inspected the whole roster. The activity check
        // renews only the authorized actor, never a packet-supplied identity.
        owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        if matches!(family, Family::F6) {
            if F6MatchmakingTournamentEngine::recognizes(input.opcode) {
                let mm = self.matchmaking.as_ref().ok_or_else(denied)?;
                let p = owner.player();
                let level = if let Some(svc) = resources.account_service.as_ref()
                    && let Ok(prof) = svc.profile_get(p.player_id).await
                {
                    u16::try_from(prof.level.clamp(1, 999)).unwrap_or(1)
                } else {
                    1
                };
                let quick_join_room = if matches!(input.opcode, 671 | 672 | 674) {
                    let guard = resources.lobby.lock().await;
                    if let Some(lobby) = guard.as_ref() {
                        match lobby.find_quick_join_room() {
                            Ok(Some(found)) => Some(found),
                            _ => lobby.listing91_snapshot().ok().map(|l| ((0, 0), l)),
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                let actor = MatchActor {
                    account_id: p.account_id,
                    player_id: p.player_id,
                    wire_id: p.wire_id,
                    display_name: p.display_name.clone(),
                    level,
                };
                let all = mm
                    .dispatch(
                        actor,
                        input.opcode,
                        input.mode(),
                        input.subtype(),
                        input.body().to_vec(),
                        quick_join_room,
                        utc()?,
                    )
                    .await?;
                let caller_id = p.player_id;
                let (mut direct, remote): (Vec<_>, Vec<_>) =
                    all.into_iter().partition(|d| d.recipient == caller_id);
                // Keep the exact F6 delivery tuple in the local runtime ledger. This is
                // diagnostic-only and does not change packet ordering or payloads.
                for delivery in &direct {
                    if delivery.opcode == 519 {
                        let (room_session, room_id) = decode_target519(&delivery.body);
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_f6_target519_delivery",
                            "opcode": 519,
                            "room_session": room_session,
                            "room_id": room_id,
                            "body_len": delivery.body.len(),
                        }));
                    }
                }
                if direct.iter().any(|d| d.opcode == 519) && !direct.iter().any(|d| d.opcode == 91)
                {
                    let guard = resources.lobby.lock().await;
                    if let Some(lobby) = guard.as_ref()
                        && let Ok(listing91) = lobby.listing91_snapshot()
                        && let Some(pos) = direct.iter().position(|d| d.opcode == 519)
                    {
                        direct.insert(pos, C4Delivery::packet(caller_id, 91, listing91));
                    }
                }
                if !remote.is_empty() {
                    self.deliver_c4_packets(remote);
                }
                return Ok(direct);
            }
            let player_id = owner.player().player_id;
            let req_opcode = input.opcode;
            let all_deliveries = self
                .f6
                .as_ref()
                .ok_or_else(denied)?
                .dispatch(owner, input)
                .await?;
            let (mut deliveries, remote): (Vec<_>, Vec<_>) = all_deliveries
                .into_iter()
                .partition(|d| d.recipient == player_id);
            if !remote.is_empty() {
                self.deliver_c4_packets(remote);
            }
            // Sync live CInvenMgr (`S->C 224`) immediately before MagicMarket (`667->672`)
            // mutation replies so in-session inventory & powder counts reflect the atomic
            // SQLite transaction without waiting for relogin.
            // Do NOT send `S->C 224` during `TLShop` (`594`): `CTLShopDlg::OnTag1` (`0x8ec066`)
            // updates `CInvenMgr` natively and holds live pointers into `CInvenMgr`.
            let should_sync_bag = (req_opcode == 667
                && deliveries.iter().any(|d| d.opcode == 672)
                && deliveries.len() == 1)
                || (req_opcode == 759 && deliveries.len() == 1 && deliveries[0].opcode == 712);
            if should_sync_bag
                && let Some(bag) =
                    super::build_f4_inventory_224_payload(player_id, resources).await?
            {
                deliveries.insert(
                    0,
                    C4Delivery::packet(
                        player_id,
                        wire::inventory::Inventory224::OPCODE,
                        bag.payload,
                    ),
                );
            }
            // For `SelectionBox` (`C->S 773 -> S->C 745 ok=1`), `TimeStop`
            // (`C->S 722 -> S->C 317 ok=1`), and `CAPass` (`C->S 668` claim/buy -> `S->C 661 tag 8/9`),
            // emit `S->C 224` AFTER the reply so dialogs update cleanly and `CMyPage`/Coin Shop
            // immediately reflect granted items and spent Pass Coins without relogin.
            let post_reply_bag_sync = (req_opcode == 773
                && deliveries.iter().any(|d| {
                    d.opcode == 745
                        && d.body.len() == 5
                        && kr_wire::read_uint(&d.body[..1], kr_wire::Width::U8).ok() == Some(1)
                }))
                || (req_opcode == 722
                    && deliveries.iter().any(|d| {
                        d.opcode == 317
                            && !d.body.is_empty()
                            && kr_wire::read_uint(&d.body[..1], kr_wire::Width::U8).ok() == Some(1)
                    }))
                || (req_opcode == 668
                    && deliveries.len() <= 3
                    && deliveries.iter().any(|d| d.opcode == 661))
                || (req_opcode == wire::custom_map::C2S_CUSTOM_MAP_OPCODE
                    && deliveries.iter().any(|d| {
                        d.opcode == wire::custom_map::S2C_CUSTOM_MAP_OPCODE
                            && d.object_subtype == Some(wire::custom_map::S2C_SUB_FESTA_VOTE)
                    }))
                || matches!(req_opcode, 216 | 733);
            if post_reply_bag_sync
                && let Some(bag) =
                    super::build_f4_inventory_224_payload(player_id, resources).await?
            {
                deliveries.push(C4Delivery::packet(
                    player_id,
                    wire::inventory::Inventory224::OPCODE,
                    bag.payload,
                ));
            }
            return Ok(deliveries);
        }
        let session = primary.map(|primary| (primary.route.session, primary.claim.echo));
        let (direct, notice28) = self
            .blocking(move |hub| {
                if !owner.current() {
                    return Err(denied());
                }
                let player = owner.player();
                match family {
                    Family::F6 => unreachable!(),
                    Family::F4 => Ok((
                        hub.f4
                            .as_ref()
                            .ok_or_else(denied)?
                            .dispatch(&owner, &input)?,
                        None,
                    )),
                    Family::F7 => {
                        let replies = hub
                            .maps
                            .as_ref()
                            .ok_or_else(denied)?
                            .lock()
                            .map_err(|_| denied())?
                            .dispatch(player, &input)?;
                        Ok((replies, None))
                    }
                    Family::Guild | Family::Couple | Family::Megaphone | Family::Plaza => {
                        let (session, echo) = session.ok_or_else(denied)?;
                        let mut social = hub.social()?;
                        let mut store = hub.store()?;
                        let now = utc()?;
                        let (deliveries, notice28) = match family {
                            Family::Megaphone => social
                                .bridge
                                .dispatch_megaphone(
                                    &mut store,
                                    session,
                                    input.opcode,
                                    input.mode(),
                                    input.subtype(),
                                    input.body(),
                                    now,
                                )
                                .map_err(|_| denied())?,
                            Family::Guild if input.opcode == 53 => (
                                social
                                    .bridge
                                    .dispatch_classic_guild_chat_53(
                                        &mut store,
                                        session,
                                        input.body(),
                                        now,
                                    )
                                    .map_err(|_| denied())?,
                                None,
                            ),
                            Family::Guild if input.opcode == 763 => (
                                social
                                    .bridge
                                    .dispatch_guild_chat_object(
                                        &mut store,
                                        session,
                                        input.mode(),
                                        input.subtype(),
                                        input.body(),
                                        now,
                                    )
                                    .map_err(|_| denied())?,
                                None,
                            ),
                            Family::Guild => (
                                social
                                    .bridge
                                    .dispatch_guild(
                                        &mut store,
                                        session,
                                        input.opcode,
                                        input.body(),
                                        now,
                                    )
                                    .map_err(|_| denied())?,
                                None,
                            ),
                            Family::Couple => (
                                social
                                    .bridge
                                    .dispatch_couple(
                                        &mut store,
                                        session,
                                        input.opcode,
                                        input.body(),
                                        now,
                                    )
                                    .map_err(|_| denied())?,
                                None,
                            ),
                            Family::Plaza if input.opcode == wire::PlazaLeave::OPCODE => {
                                let leave = wire::PlazaLeave::decode(input.body())?;
                                let live_guild_key = hub.player_full_game_mode.then(|| {
                                    Self::current_guild_key_in_store(
                                        &mut store,
                                        player.player_id,
                                        now,
                                    )
                                });
                                if leave.selector > 1
                                    || (leave.local_key != echo
                                        && Some(leave.local_key) != live_guild_key)
                                {
                                    return Err(denied());
                                }
                                if social.plaza_visits.get(&player.player_id)
                                    == Some(&PlazaVisit::Returned)
                                {
                                    // The native client can send 690 on Primary
                                    // after FIN has already retired Square.
                                    return Ok((Vec::new(), None));
                                }
                                let deliveries = social
                                    .bridge
                                    .dispatch_plaza(
                                        &mut store,
                                        session,
                                        input.opcode,
                                        input.body(),
                                        now,
                                    )
                                    .map_err(|_| denied())?;
                                social.return_to_lobby(player.player_id);
                                (deliveries, None)
                            }
                            Family::Plaza => {
                                let packet = LiveFullGameHub::enter_plaza_with_body(
                                    &mut store,
                                    &mut social,
                                    player,
                                    session,
                                    echo,
                                    hub.player_full_game_mode,
                                    hub.unlock_all_state.load(Ordering::Relaxed),
                                    input.body(),
                                    now,
                                )?;
                                (vec![packet], None)
                            }
                            _ => unreachable!(),
                        };
                        social.deliver(deliveries);
                        Ok((Vec::new(), notice28))
                    }
                }
            })
            .await?;
        if let Some(notice28) = notice28 {
            let _ = resources.lobby_chat.broadcast_system_notice(&notice28);
            if let Some(hub) = resources.hub.as_ref() {
                let _ = hub.broadcast_system_notice(&notice28, None);
            }
            let _ = self.broadcast_plaza_notice(&notice28).await;
        }
        Ok(direct)
    }

    pub(super) async fn enter_plaza_shortcut(
        self: &Arc<Self>,
        owner: LocalAuthority,
        primary: Option<&Primary>,
    ) -> io::Result<Vec<C4Delivery>> {
        owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        let (session, echo) = primary
            .map(|primary| (primary.route.session, primary.claim.echo))
            .ok_or_else(denied)?;
        self.blocking(move |hub| {
            if !owner.current() || !hub.has_plaza {
                return Err(denied());
            }
            let player = owner.player();
            let mut social = hub.social()?;
            let mut store = hub.store()?;
            let packet = LiveFullGameHub::enter_plaza_with_body(
                &mut store,
                &mut social,
                player,
                session,
                echo,
                hub.player_full_game_mode,
                hub.unlock_all_state.load(Ordering::Relaxed),
                &[],
                utc()?,
            )?;
            social.deliver([packet]);
            Ok(Vec::new())
        })
        .await
    }

    fn current_guild_key_in_store(store: &mut Store, player_id: i64, now: i64) -> u32 {
        store
            .guild_for_player(player_id, now)
            .ok()
            .flatten()
            .and_then(|(g, _)| u32::try_from(g.id).ok())
            .unwrap_or(0)
    }

    #[allow(clippy::too_many_arguments)]
    fn enter_plaza_with_body(
        store: &mut Store,
        social: &mut Social,
        player: &crate::accounts::Player,
        session: ChocoChatSession,
        echo: u32,
        use_live_guild_echo: bool,
        unlock_all: bool,
        body: &[u8],
        now: i64,
    ) -> io::Result<C4Delivery> {
        if social.in_plaza(player.player_id) {
            return Err(denied());
        }
        let effective_echo = if use_live_guild_echo {
            Self::current_guild_key_in_store(store, player.player_id, now)
        } else {
            echo
        };
        let equipped = store
            .list_equipped_at(player.player_id, now)
            .map_err(|_| denied())?;
        let sku = || equipped.iter().map(|eq| eq.sku_id.as_str());
        let name = wire::text949x::encode_name(&player.display_name)?;
        let raw_level = store
            .get_profile(player.player_id)
            .ok()
            .and_then(|profile| wire::wire_level_u16(profile.level).ok())
            .unwrap_or(1);
        let level = super::display_level_u16(raw_level, unlock_all);
        let pet = wire::PetInfo::from_equipped_skus(sku(), &name);
        let lane_offset = u16::try_from(player.wire_id % 2).unwrap_or(0) * 40;
        let projection = PlazaProjection {
            profile: wire::PlazaBlob::from_user_simple_info(&name, level)?,
            character: 0,
            character_variant: 0,
            x: 960 + lane_offset,
            y: 940,
            lookup_key: u64::from(player.wire_id),
            local_key: effective_echo,
            accessories: wire::SlotAccessoryPacket::from_equipped_skus(sku()),
            pet_gate: true,
            pet_extra_gate: false,
            pet,
        };
        let packet = social
            .bridge
            .enter_plaza(store, session, projection, body, now)
            .map_err(|_| denied())?;
        if matches!(
            wire::PlazaConnect::decode(&packet.body),
            Ok(wire::PlazaConnect::Endpoint(_))
        ) {
            social
                .plaza_visits
                .insert(player.player_id, PlazaVisit::Present);
        }
        Ok(packet)
    }

    pub(crate) async fn broadcast_plaza_notice(
        self: &Arc<Self>,
        body28: &[u8],
    ) -> io::Result<usize> {
        if !self.has_social() {
            return Ok(0);
        }
        let payload = body28.to_vec();
        self.blocking(move |hub| {
            let mut social = hub.social()?;
            let recipients: Vec<i64> = social.square.keys().copied().collect();
            let count = recipients.len();
            social.deliver(recipients.into_iter().map(|player_id| C4Delivery {
                route: C4Route::Square,
                ..C4Delivery::packet(player_id, 28, payload.clone())
            }));
            Ok(count)
        })
        .await
    }

    pub(super) async fn check_room_selection(self: &Arc<Self>, player: i64) -> io::Result<()> {
        if self.has_social() {
            self.blocking(move |hub| {
                if hub.social()?.in_plaza(player) {
                    return Err(denied());
                }
                Ok(())
            })
            .await?;
        }
        Ok(())
    }

    async fn bind_square(
        self: &Arc<Self>,
        id: u64,
        owner: LocalAuthority,
    ) -> io::Result<BoundSquare> {
        let route_hub = Arc::downgrade(self);
        self.blocking(move |hub| {
            let mut social = hub.social()?;
            let player = owner.player().player_id;
            let primary = social.primary.get(&player).ok_or_else(denied)?;
            let session = primary.0;
            if !owner.current() || social.square.contains_key(&player) {
                return Err(denied());
            }
            let mut store = hub.store()?;
            let stage = social
                .bridge
                .plaza_stage_ready(&mut store, session, utc()?)
                .map_err(|_| denied())?;
            let (sender, receiver) = mailbox(owner.connection());
            social.square.insert(player, (id, sender));
            let route = Route {
                hub: route_hub,
                session,
                kind: C4Route::Square,
                stream: id,
            };
            Ok(BoundSquare {
                route,
                receiver,
                stage,
            })
        })
        .await
    }

    fn is_plaza_staged(&self, player_id: i64) -> bool {
        self.social()
            .map(|social| social.bridge.plaza_is_staged(player_id))
            .unwrap_or(false)
    }

    async fn enter_plaza_shop(
        self: &Arc<Self>,
        owner: LocalAuthority,
        stream: u64,
    ) -> io::Result<()> {
        owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        self.blocking(move |hub| {
            let mut social = hub.social()?;
            let player = owner.player().player_id;
            if !owner.current()
                || !social
                    .square
                    .get(&player)
                    .is_some_and(|route| route.0 == stream)
            {
                return Err(denied());
            }
            let session = social.primary.get(&player).ok_or_else(denied)?.0;
            let mut store = hub.store()?;
            let deliveries = social
                .bridge
                .enter_plaza_shop(&mut store, session, utc()?)
                .map_err(|_| denied())?;
            social.deliver(deliveries);
            Ok(())
        })
        .await
    }

    pub(super) async fn couple_status_for_primary(
        self: &Arc<Self>,
        owner: LocalAuthority,
    ) -> io::Result<Option<C4Delivery>> {
        self.blocking(move |hub| {
            let mut social = hub.social()?;
            let player = owner.player().player_id;
            if !owner.current() {
                return Ok(None);
            }
            let Some(&(session, _)) = social.primary.get(&player) else {
                return Ok(None);
            };
            let mut store = hub.store()?;
            let now = utc()?;
            if store
                .social_couple_for_player(player, now)
                .ok()
                .flatten()
                .is_none()
            {
                return Ok(None);
            }
            Ok(social.bridge.couple_status(&mut store, session, now).ok())
        })
        .await
    }

    async fn couple_status_for_square(
        self: &Arc<Self>,
        owner: LocalAuthority,
        stream: u64,
    ) -> io::Result<Option<C4Delivery>> {
        self.blocking(move |hub| {
            let mut social = hub.social()?;
            let player = owner.player().player_id;
            if !owner.current()
                || !social
                    .square
                    .get(&player)
                    .is_some_and(|route| route.0 == stream)
            {
                return Ok(None);
            }
            let session = social.primary.get(&player).ok_or_else(denied)?.0;
            let mut store = hub.store()?;
            Ok(social
                .bridge
                .couple_status(&mut store, session, utc()?)
                .ok()
                .map(|mut d| {
                    d.route = C4Route::Square;
                    d
                }))
        })
        .await
    }

    async fn refresh_plaza_cosmetics(
        self: &Arc<Self>,
        owner: LocalAuthority,
        stream: u64,
    ) -> io::Result<()> {
        self.blocking(move |hub| {
            let mut social = hub.social()?;
            let player = owner.player();
            if !owner.current()
                || !social
                    .square
                    .get(&player.player_id)
                    .is_some_and(|route| route.0 == stream)
            {
                return Ok(());
            }
            let session = social.primary.get(&player.player_id).ok_or_else(denied)?.0;
            let mut store = hub.store()?;
            let equipped = store
                .list_equipped_at(player.player_id, utc()?)
                .map_err(|_| denied())?;
            let sku = || equipped.iter().map(|eq| eq.sku_id.as_str());
            let name = wire::text949x::encode_name(&player.display_name)?;
            let accessories = wire::SlotAccessoryPacket::from_equipped_skus(sku());
            let pet = wire::PetInfo::from_equipped_skus(sku(), &name);
            if let Ok(deliveries) =
                social
                    .bridge
                    .update_plaza_cosmetics(&mut store, session, accessories, pet, utc()?)
            {
                social.deliver(deliveries);
            }
            Ok(())
        })
        .await
    }

    pub(super) async fn try_execute_social_chat_command(
        self: &Arc<Self>,
        owner: LocalAuthority,
        body18: &[u8],
        resources: &Resources,
    ) -> io::Result<bool> {
        if self.social.is_none() {
            return Ok(false);
        }
        let Ok(text) = wire::room_chat18(body18) else {
            return Ok(false);
        };
        if !F5ChocoBridge::is_social_chat_text(&text) {
            return Ok(false);
        }
        owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        let actor_id = owner.player().player_id;
        let op_and_count = self
            .blocking(move |hub| {
                if !owner.current() {
                    return Err(denied());
                }
                let mut social = hub.social()?;
                let Some(&(session, _)) = social.primary.get(&actor_id) else {
                    return Ok(None);
                };
                let mut store = hub.store()?;
                let (op, deliveries) = social
                    .bridge
                    .execute_social_chat_command(&mut store, session, &text, utc()?)
                    .map_err(|_| denied())?;
                let count = deliveries.len();
                social.deliver(deliveries);
                Ok(Some((op, count)))
            })
            .await?;
        if let Some((op, count)) = op_and_count {
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_social_command_executed",
                "op": op,
                "actor_id": actor_id,
                "deliveries": count,
            }));
            return Ok(true);
        }
        Ok(false)
    }

    async fn dispatch_social_on_square(
        self: &Arc<Self>,
        family: Family,
        owner: LocalAuthority,
        stream: u64,
        input: native::Input,
        resources: &Resources,
    ) -> io::Result<()> {
        owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        let notice28 = self
            .blocking(move |hub| {
                let mut social = hub.social()?;
                let player = owner.player().player_id;
                if !owner.current()
                    || !social
                        .square
                        .get(&player)
                        .is_some_and(|route| route.0 == stream)
                {
                    return Err(denied());
                }
                let session = social.primary.get(&player).ok_or_else(denied)?.0;
                let mut store = hub.store()?;
                let now = utc()?;
                let (deliveries, notice28) = match family {
                    Family::Megaphone => social
                        .bridge
                        .dispatch_megaphone(
                            &mut store,
                            session,
                            input.opcode,
                            input.mode(),
                            input.subtype(),
                            input.body(),
                            now,
                        )
                        .map_err(|_| denied())?,
                    Family::Guild if input.opcode == 53 => (
                        social
                            .bridge
                            .dispatch_classic_guild_chat_53(&mut store, session, input.body(), now)
                            .map_err(|_| denied())?,
                        None,
                    ),
                    Family::Guild if input.opcode == 763 => (
                        social
                            .bridge
                            .dispatch_guild_chat_object(
                                &mut store,
                                session,
                                input.mode(),
                                input.subtype(),
                                input.body(),
                                now,
                            )
                            .map_err(|_| denied())?,
                        None,
                    ),
                    Family::Guild => (
                        social
                            .bridge
                            .dispatch_guild(&mut store, session, input.opcode, input.body(), now)
                            .map_err(|_| denied())?,
                        None,
                    ),
                    Family::Couple => (
                        social
                            .bridge
                            .dispatch_couple(&mut store, session, input.opcode, input.body(), now)
                            .map_err(|_| denied())?,
                        None,
                    ),
                    _ => return Err(denied()),
                };
                social.deliver(deliveries);
                Ok(notice28)
            })
            .await?;
        if let Some(notice28) = notice28 {
            let _ = resources.lobby_chat.broadcast_system_notice(&notice28);
            if let Some(hub) = resources.hub.as_ref() {
                let _ = hub.broadcast_system_notice(&notice28, None);
            }
            let _ = self.broadcast_plaza_notice(&notice28).await;
        }
        Ok(())
    }

    async fn square_input(
        self: &Arc<Self>,
        owner: LocalAuthority,
        stream: u64,
        input: native::Input,
    ) -> io::Result<()> {
        owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        self.blocking(move |hub| {
            let mut social = hub.social()?;
            let player = owner.player().player_id;
            if !owner.current()
                || !social
                    .square
                    .get(&player)
                    .is_some_and(|route| route.0 == stream)
            {
                return Err(denied());
            }
            let (session, _) = social.primary.get(&player).ok_or_else(denied)?;
            let session = *session;
            let mut store = hub.store()?;
            let deliveries = social
                .bridge
                .dispatch_plaza(&mut store, session, input.opcode, input.body(), utc()?)
                .map_err(|_| denied())?;
            if input.opcode == wire::PlazaLeave::OPCODE {
                // Release the route before publishing the lobby stage, so a
                // client can immediately start another visit.
                social.return_to_lobby(player);
            }
            social.deliver(deliveries);
            Ok(())
        })
        .await
    }
}

struct Social {
    // The bridge owns the PlazaHub, GuildSessions and CoupleSessions.
    bridge: F5ChocoBridge,
    primary: HashMap<i64, (ChocoChatSession, Mailbox)>,
    square: HashMap<i64, (u64, Mailbox)>,
    plaza_visits: HashMap<i64, PlazaVisit>,
}
#[derive(PartialEq, Eq)]
enum PlazaVisit {
    Present,
    Returned,
}
impl Social {
    fn in_plaza(&self, player: i64) -> bool {
        self.plaza_visits.get(&player) == Some(&PlazaVisit::Present)
    }

    fn return_to_lobby(&mut self, player: i64) {
        self.square.remove(&player);
        self.plaza_visits.insert(player, PlazaVisit::Returned);
    }

    fn deliver(&mut self, packets: impl IntoIterator<Item = C4Delivery>) {
        for mut packet in packets {
            if matches!(packet.route, C4Route::Primary)
                && packet.opcode != wire::PlazaStage::OPCODE
                && self.square.contains_key(&packet.recipient)
            {
                packet.route = C4Route::Square;
            }
            let mailbox = match packet.route {
                C4Route::Primary => self
                    .primary
                    .get_mut(&packet.recipient)
                    .map(|route| &mut route.1),
                C4Route::Square => self
                    .square
                    .get_mut(&packet.recipient)
                    .map(|route| &mut route.1),
            };
            if let Some(mailbox) = mailbox {
                mailbox.push(packet);
            }
        }
    }

    fn retire(&mut self, route: &Route) {
        let player = route.session.player_id();
        if !self
            .primary
            .get(&player)
            .is_some_and(|entry| entry.0 == route.session)
        {
            return;
        }
        match route.kind {
            C4Route::Primary => {
                self.primary.remove(&player);
                self.square.remove(&player);
                self.plaza_visits.remove(&player);
                if let Ok(packets) = self.bridge.disconnect_session(route.session) {
                    self.deliver(packets);
                }
            }
            C4Route::Square => {
                if !self
                    .square
                    .get(&player)
                    .is_some_and(|entry| entry.0 == route.stream)
                {
                    return;
                }
                self.return_to_lobby(player);
                if let Ok(packets) = self.bridge.disconnect_plaza(route.session) {
                    self.deliver(packets);
                }
                if let Ok(body) = wire::PlazaStage::Lobby.encode() {
                    self.deliver([C4Delivery::packet(player, wire::PlazaStage::OPCODE, body)]);
                }
            }
        }
    }
}

// The queue has one producer under the social lock and one consumer. Closing
// a saturated route avoids an unbounded backlog or silently missing deltas.
struct Mailbox {
    connection: u64,
    sender: Option<mpsc::UnboundedSender<C4Delivery>>,
    pending: Arc<AtomicUsize>,
}
struct Receiver {
    rx: mpsc::UnboundedReceiver<C4Delivery>,
    pending: Arc<AtomicUsize>,
}
fn mailbox(connection: u64) -> (Mailbox, Receiver) {
    let (sender, rx) = mpsc::unbounded_channel();
    let pending = Arc::new(AtomicUsize::new(0));
    (
        Mailbox {
            connection,
            sender: Some(sender),
            pending: pending.clone(),
        },
        Receiver { rx, pending },
    )
}
impl Mailbox {
    fn push(&mut self, packet: C4Delivery) {
        if let Some(sender) = self.sender.as_ref() {
            if self.pending.load(Ordering::Relaxed) >= DELIVERY_LIMIT {
                self.sender = None;
            } else {
                self.pending.fetch_add(1, Ordering::Relaxed);
                if sender.send(packet).is_err() {
                    self.pending.fetch_sub(1, Ordering::Relaxed);
                    self.sender = None;
                }
            }
        }
    }
}
impl Receiver {
    async fn recv(&mut self) -> Option<C4Delivery> {
        let packet = self.rx.recv().await?;
        self.pending.fetch_sub(1, Ordering::Relaxed);
        Some(packet)
    }
}

struct Route {
    hub: std::sync::Weak<LiveFullGameHub>,
    session: ChocoChatSession,
    kind: C4Route,
    stream: u64,
}
impl Route {
    fn retire(mut self) {
        if let Some(hub) = std::mem::take(&mut self.hub).upgrade()
            && let Ok(mut social) = hub.social()
        {
            social.retire(&self);
        }
    }
}
impl Drop for Route {
    fn drop(&mut self) {
        if self.hub.strong_count() == 0 {
            return;
        }
        let route = Self {
            hub: std::mem::take(&mut self.hub),
            session: self.session,
            kind: self.kind,
            stream: self.stream,
        };
        // Also run after cancellation (owner shutdown aborts stream tasks).
        // Cleanup checks the exact registration before removing any route.
        tokio::task::spawn_blocking(move || route.retire());
    }
}

pub(super) struct Primary {
    route: Route,
    receiver: Receiver,
    claim: ChannelIdentity,
    exit_notice: bool,
    return_ack: bool,
}
impl Primary {
    pub(super) async fn close(mut self) {
        if self.route.hub.strong_count() == 0 {
            return;
        }
        let route = Route {
            hub: std::mem::take(&mut self.route.hub),
            session: self.route.session,
            kind: self.route.kind,
            stream: self.route.stream,
        };
        let _ = tokio::task::spawn_blocking(move || route.retire()).await;
    }

    pub(super) async fn recv(&mut self) -> io::Result<C4Delivery> {
        self.receiver.recv().await.ok_or_else(denied)
    }

    pub(super) fn sent(&mut self, delivery: &C4Delivery) {
        if delivery.opcode == wire::PlazaConnect::OPCODE {
            self.exit_notice = matches!(
                wire::PlazaConnect::decode(&delivery.body),
                Ok(wire::PlazaConnect::Endpoint(_))
            );
        }
        self.return_ack |= delivery.opcode == wire::PlazaStage::OPCODE;
    }

    pub(super) fn acknowledge_exit_notice(&mut self, body: &[u8]) -> bool {
        // The native return helper sends 79(1, 5) on Primary before 690.
        body.len() == 2
            && kr_wire::read_uint(&body[..1], kr_wire::Width::U8).ok() == Some(1)
            && kr_wire::read_uint(&body[1..], kr_wire::Width::U8).ok() == Some(5)
            && std::mem::take(&mut self.exit_notice)
    }

    pub(super) fn acknowledge_return(&mut self, body: &[u8]) -> bool {
        if !body.is_empty() || !std::mem::take(&mut self.return_ack) {
            return false;
        }
        self.exit_notice = false;
        true
    }
}

struct BoundSquare {
    route: Route,
    receiver: Receiver,
    stage: C4Delivery,
}

pub(super) struct ConnectionLive {
    pub(super) hub: Arc<LiveFullGameHub>,
    frames: AtomicUsize,
    claims: Mutex<Vec<ChannelIdentity>>,
}
impl ConnectionLive {
    pub(super) fn new(hub: Arc<LiveFullGameHub>) -> Self {
        Self {
            hub,
            frames: AtomicUsize::new(0),
            claims: Mutex::new(Vec::new()),
        }
    }

    pub(super) fn take_frame_with_mode(&self, unlimited: bool) -> io::Result<()> {
        if unlimited {
            self.frames.fetch_add(1, Ordering::Relaxed);
            return Ok(());
        }
        self.frames
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
                (count < CONNECTION_FRAMES).then_some(count + 1)
            })
            .map(|_| ())
            .map_err(|_| io::Error::other("native full-game frame budget"))
    }

    pub(super) fn set_claim(&self, claims: Vec<ChannelIdentity>) -> io::Result<()> {
        *self.claims.lock().map_err(|_| denied())? = claims;
        Ok(())
    }

    pub(super) fn claim(&self) -> io::Result<Option<ChannelIdentity>> {
        Ok(self
            .claims
            .lock()
            .map_err(|_| denied())?
            .first()
            .map(|claim| ChannelIdentity {
                wire_id: claim.wire_id,
                name: claim.name.clone(),
                echo: claim.echo,
            }))
    }

    pub(super) async fn square(
        &self,
        resources: &Resources,
        id: u64,
        first: native::Input,
        mut sequence: u32,
        send: &mut quinn::SendStream,
        recv: &mut quinn::RecvStream,
    ) -> io::Result<()> {
        self.take_frame_with_mode(resources.player_full_game_mode)?;
        super::charge_bytes(resources, &first, true)?;
        let (owner, live_guild_echo_checks) = {
            let mut driver = resources.owner.lock().await;
            let driver = driver.as_mut().ok_or_else(denied)?;
            driver.inspect().await?;
            let claims = crate::account_bridge::wire::local_channel_identities(first.body())
                .map_err(|_| denied())?;
            let issued = self.claims.lock().map_err(|_| denied())?;
            if claims.is_empty()
                || claims.len() > issued.len()
                || claims.len() > driver.authorities().len()
            {
                return Err(denied());
            }
            let mut checks = Vec::new();
            for ((claim, iss), auth) in claims
                .iter()
                .zip(issued.iter())
                .zip(driver.authorities().iter())
            {
                if claim.wire_id != iss.wire_id || claim.name != iss.name {
                    return Err(denied());
                }
                if claim.echo != iss.echo {
                    if !resources.player_full_game_mode {
                        return Err(denied());
                    }
                    checks.push((auth.player().player_id, claim.echo));
                }
            }
            (
                driver.authorities().first().ok_or_else(denied)?.clone(),
                checks,
            )
        };
        if !live_guild_echo_checks.is_empty() {
            let hub = self.hub.clone();
            tokio::task::spawn_blocking(move || -> io::Result<()> {
                let mut store = hub.store()?;
                let now = utc()?;
                for (pid, claimed_echo) in live_guild_echo_checks {
                    if LiveFullGameHub::current_guild_key_in_store(&mut store, pid, now)
                        != claimed_echo
                    {
                        return Err(denied());
                    }
                }
                Ok(())
            })
            .await
            .map_err(|_| denied())??;
        }
        owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        let mut bound = self.hub.bind_square(id, owner.clone()).await?;
        let mut outgoing = 43;
        let mut load_requested = false;
        let mut square_sys_item_51_sent = false;
        let mut fishing = crate::plaza_fishing::PlazaFishingState::default();
        let mut fish_clock = tokio::time::interval(Duration::from_millis(250));
        let result = async {
            if resources.player_full_game_mode && resources.allow_f4_shop_521_746 {
                let player_id = owner.player().player_id;
                emit_square_sys_item_51(
                    &owner,
                    send,
                    &mut outgoing,
                    resources,
                    &mut square_sys_item_51_sent,
                )
                .await?;
                if let Some(bag) =
                    super::build_f4_inventory_224_payload(player_id, resources).await?
                {
                    square_write(
                        &owner,
                        send,
                        &mut outgoing,
                        &C4Delivery::square(
                            player_id,
                            wire::inventory::Inventory224::OPCODE,
                            bag.payload,
                        ),
                    )
                    .await?;
                }
            }
            square_write(&owner, send, &mut outgoing, &bound.stage).await?;
            // The common 78 consumer enables the Square stage's Back button.
            // This service has no entries for the table read by that packet.
            let square_defaults = C4Delivery::square(
                owner.player().player_id,
                78,
                kr_wire::write_uint(0, kr_wire::Width::U32).map_err(io::Error::other)?,
            );
            square_write(&owner, send, &mut outgoing, &square_defaults).await?;
            let _ = resources.events.try_send(serde_json::json!({
                "event": "native_tls_c4_square_staged",
                "stream_id": id,
            }));
            loop {
                let read = native::read_with_payload_limit(recv, &mut sequence, |_| Some(FEATURE_BODY));
                tokio::pin!(read);
                let input = loop {
                    tokio::select! {
                        input = &mut read => match input {
                            Err(error) if matches!(error.kind(), io::ErrorKind::UnexpectedEof | io::ErrorKind::ConnectionReset | io::ErrorKind::NotConnected) => return Ok(()),
                            result => break result?,
                        },
                        packet = bound.receiver.recv() => {
                            let Some(packet) = packet else { return Ok(()); };
                            square_write(&owner, send, &mut outgoing, &packet).await?;
                        },
                        _ = fish_clock.tick(), if fishing.is_active() => {
                            let player_id = owner.player().player_id;
                            for (op, body) in fishing.poll_timer(std::time::Instant::now())? {
                                square_write(
                                    &owner,
                                    send,
                                    &mut outgoing,
                                    &C4Delivery::square(player_id, op, body.clone()),
                                )
                                .await?;
                                if op == kr_wire::kr00967::f2_special::FISHING_EVT_OPCODE
                                    && body.len() == 5
                                    && kr_wire::read_uint(&body[..4], kr_wire::Width::U32)
                                        .ok()
                                        == Some(7)
                                {
                                    let _ = resources.events.try_send(serde_json::json!({
                                        "event": "native_tls_c4_square_fishing_bite_651",
                                        "stream_id": id,
                                    }));
                                }
                            }
                        }
                    }
                };
                self.take_frame_with_mode(resources.player_full_game_mode)?;
                super::charge_bytes(resources, &input, true)?;
                match input.opcode {
                    649 if input.body().is_empty()
                        && (!load_requested
                            || self.hub.is_plaza_staged(owner.player().player_id)) =>
                    {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                    }
                    44 if super::room::f2_special::consume_lua_trigger_44(
                        input.body(),
                        resources,
                    )
                    .is_ok() =>
                    {
                        owner
                            .inspect()
                            .await
                            .map_err(Driver::authority_error)?;
                    }
                    664 if resources.player_full_game_mode
                        && (input.body().len() >= 21 || fishing.is_active()) =>
                    {
                        owner
                            .authorize_activity()
                            .await
                            .map_err(Driver::authority_error)?;
                        let player_id = owner.player().player_id;
                        let outcome =
                            fishing.on_request_664(input.body(), std::time::Instant::now())?;
                        for (op, body) in &outcome.replies {
                            square_write(
                                &owner,
                                send,
                                &mut outgoing,
                                &C4Delivery::square(player_id, *op, body.clone()),
                            )
                            .await?;
                        }
                        if outcome.fish_caught {
                            super::credit_system_lucci_reward(
                                resources,
                                player_id,
                                outcome.lucci_earned,
                                "plaza_fishing_catch",
                            )
                            .await?;
                            if let Some(service) = resources.account_service.as_ref()
                                && let Ok(profile) = service.profile_get(player_id).await
                                && let Ok(raw_lucci) = wire::wire_lucci_u32(profile.lucci)
                                && let Ok(body135) = wire::lucci135(
                                    0,
                                    super::display_lucci_u32(raw_lucci, resources.is_unlock_all()),
                                )
                            {
                                square_write(
                                    &owner,
                                    send,
                                    &mut outgoing,
                                    &C4Delivery::square(player_id, 135, body135),
                                )
                                .await?;
                            }
                        }
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_c4_square_fishing_664",
                            "stream_id": id,
                            "fish_caught": outcome.fish_caught,
                            "lucci_earned": outcome.lucci_earned,
                        }));
                    }
                    647 | 648 | 650 | 652 | 653 | 654 | 655 | 664 | 18 | 690 => {
                        let opcode = input.opcode;
                        if opcode == 18
                            && self
                                .hub
                                .try_execute_social_chat_command(
                                    owner.clone(),
                                    input.body(),
                                    resources,
                                )
                                .await?
                        {
                            continue;
                        }
                        if opcode == 18
                            && let Some(gm_text) = super::gm::try_decode_gm_command(input.body())?
                        {
                            owner
                                .authorize_activity()
                                .await
                                .map_err(Driver::authority_error)?;
                            let reply_28 = super::gm::execute_gm_command(
                                resources.gm_env(),
                                owner.player(),
                                None,
                                &gm_text,
                            )
                            .await?;
                            let private_notice =
                                C4Delivery::square(owner.player().player_id, 28, reply_28);
                            square_write(&owner, send, &mut outgoing, &private_notice).await?;
                            continue;
                        }
                        let leave = opcode == 690;
                        load_requested |= opcode == 647;
                        if let Err(error) = self.hub.square_input(owner.clone(), id, input).await {
                            if resources.player_full_game_mode && !leave {
                                owner.inspect().await.map_err(Driver::authority_error)?;
                                let _ = resources.events.try_send(serde_json::json!({
                                    "event": "native_tls_c4_square_soft_rejected",
                                    "stream_id": id,
                                    "opcode": opcode,
                                    "reason": error.to_string(),
                                }));
                                continue;
                            }
                            return Err(error);
                        }
                        if opcode == 648 {
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_c4_square_loaded",
                                "stream_id": id,
                            }));
                        }
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_c4_square_input",
                            "stream_id": id,
                            "opcode": opcode,
                        }));
                        if leave {
                            return Ok(());
                        }
                    }
                    548 if input.body().len() <= 4 => {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                    }
                    585 if wire::zero585_setup(input.body()).unwrap_or(false) => {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                    }
                    69 => {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                        let req = wire::f4_shop_mypage::MyPageSelect69::decode(input.body())
                            .map_err(|_| denied())?;
                        let player_id = owner.player().player_id;
                        let mypage69 = super::minimal_f4_mypage69_payload()?;
                        square_write(
                            &owner,
                            send,
                            &mut outgoing,
                            &C4Delivery::square(player_id, 69, mypage69),
                        )
                        .await?;
                        if resources.allow_f4_shop_521_746 {
                            emit_square_sys_item_51(
                                &owner,
                                send,
                                &mut outgoing,
                                resources,
                                &mut square_sys_item_51_sent,
                            )
                            .await?;
                            emit_square_profile_23(&owner, send, &mut outgoing, resources).await?;
                            if let Some(bag) =
                                super::build_f4_inventory_224_payload(player_id, resources).await?
                            {
                                square_write(
                                    &owner,
                                    send,
                                    &mut outgoing,
                                    &C4Delivery::square(
                                        player_id,
                                        wire::inventory::Inventory224::OPCODE,
                                        bag.payload,
                                    ),
                                )
                                .await?;
                            }
                            for (pet_op, pet_body) in
                                super::build_mypage_pet_sync_packets(&owner, resources).await?
                            {
                                square_write(
                                    &owner,
                                    send,
                                    &mut outgoing,
                                    &C4Delivery::square(player_id, pet_op, pet_body),
                                )
                                .await?;
                            }
                            for (t_op, t_body) in
                                super::build_mypage_title_sync_packets(&owner, resources).await?
                            {
                                square_write(
                                    &owner,
                                    send,
                                    &mut outgoing,
                                    &C4Delivery::square(player_id, t_op, t_body),
                                )
                                .await?;
                            }
                        }
                        let info70 = super::build_own_mypage_user_info_70_payload(
                            &owner,
                            resources,
                            req.local_index,
                            &req.name,
                        )
                        .await?;
                        square_write(
                            &owner,
                            send,
                            &mut outgoing,
                            &C4Delivery::square(
                                player_id,
                                wire::f4_shop_mypage::MYPAGE_USER_INFO_S2C_OPCODE,
                                info70,
                            ),
                        )
                        .await?;
                        if let Some(status) =
                            self.hub.couple_status_for_square(owner.clone(), id).await?
                        {
                            square_write(&owner, send, &mut outgoing, &status).await?;
                        }
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_c4_square_mypage_opened",
                            "stream_id": id,
                        }));
                    }
                    573 if input.payload_len() == 1 => {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                        let ack = kr_wire::write_uint(1, kr_wire::Width::U8)
                            .map_err(io::Error::other)?;
                        square_write(
                            &owner,
                            send,
                            &mut outgoing,
                            &C4Delivery::square(owner.player().player_id, 297, ack),
                        )
                        .await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_c4_square_shop_573_ack",
                            "stream_id": id,
                        }));
                    }
                    38 if input.body().len() <= 8 => {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                    }
                    86 if input.body().is_empty()
                        && self.hub.is_plaza_staged(owner.player().player_id) =>
                    {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                        let player_id = owner.player().player_id;
                        let exit_ack = super::encode_f4_shop_exit_258(resources)?;
                        square_write(
                            &owner,
                            send,
                            &mut outgoing,
                            &C4Delivery::square(
                                player_id,
                                wire::f4_shop_mypage::SHOP_EXIT_ACK_S2C_OPCODE,
                                exit_ack,
                            ),
                        )
                        .await?;
                        let stage_20 = wire::PlazaStage::Square.encode()?;
                        square_write(
                            &owner,
                            send,
                            &mut outgoing,
                            &C4Delivery::square(player_id, wire::PlazaStage::OPCODE, stage_20),
                        )
                        .await?;
                        let square_defaults = C4Delivery::square(
                            player_id,
                            78,
                            kr_wire::write_uint(0, kr_wire::Width::U32).map_err(io::Error::other)?,
                        );
                        square_write(&owner, send, &mut outgoing, &square_defaults).await?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_c4_square_shop_stage_86",
                            "stream_id": id,
                        }));
                    }
                    109 => {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                        let player_id = owner.player().player_id;
                        if wire::f4_shop_mypage::decode_shop109_flag(input.body())
                            .is_ok_and(|flag| flag == 0)
                        {
                            let exit_ack = super::encode_f4_shop_exit_258(resources)?;
                            square_write(
                                &owner,
                                send,
                                &mut outgoing,
                                &C4Delivery::square(
                                    player_id,
                                    wire::f4_shop_mypage::SHOP_EXIT_ACK_S2C_OPCODE,
                                    exit_ack,
                                ),
                            )
                            .await?;
                            let stage_20 = wire::PlazaStage::Square.encode()?;
                            square_write(
                                &owner,
                                send,
                                &mut outgoing,
                                &C4Delivery::square(
                                    player_id,
                                    wire::PlazaStage::OPCODE,
                                    stage_20,
                                ),
                            )
                            .await?;
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_c4_square_shop_returned",
                                "stream_id": id,
                            }));
                        } else {
                            wire::f4_shop_mypage::validate_shop109(input.body())
                                .map_err(|_| denied())?;
                            self.hub.enter_plaza_shop(owner.clone(), id).await?;
                            if resources.allow_f4_shop_521_746 {
                                emit_square_sys_item_51(
                                    &owner,
                                    send,
                                    &mut outgoing,
                                    resources,
                                    &mut square_sys_item_51_sent,
                                )
                                .await?;
                                emit_square_profile_23(&owner, send, &mut outgoing, resources)
                                    .await?;
                                let unix_secs = SystemTime::now()
                                    .duration_since(UNIX_EPOCH)
                                    .map_or(1_735_689_600, |d| d.as_secs());
                                let time_payload = wire::f4_shop_mypage::encode_server_time_564(
                                    wire::f4_shop_mypage::WireSystemTime::from_unix_secs(unix_secs),
                                )?;
                                square_write(
                                    &owner,
                                    send,
                                    &mut outgoing,
                                    &C4Delivery::square(
                                        player_id,
                                        wire::f4_shop_mypage::SHOP_SERVER_TIME_S2C_OPCODE,
                                        time_payload,
                                    ),
                                )
                                .await?;
                            }
                            let remain_lucci = square_account_lucci(&owner, resources).await;
                            let shop20 = if resources.allow_f4_shop_521_746 {
                                if let Some(cat) = &resources.shop_ssi1_catalog {
                                    super::catalog_ready_f4_shop20_payload_with(
                                        remain_lucci,
                                        cat.stringtable_checksum().unwrap_or(0),
                                        cat.packagemap_checksum().unwrap_or(
                                            wire::f4_shop_mypage::KR00967_PACKAGEMAP_STREAM_CHECKSUM,
                                        ),
                                        &cat.fxstock_checksums(),
                                    )?
                                } else {
                                    let loc = super::fallback_shop_locale(resources);
                                    super::catalog_ready_f4_shop20_payload_with(
                                        remain_lucci,
                                        0,
                                        wire::f4_shop_mypage::KR00967_PACKAGEMAP_STREAM_CHECKSUM,
                                        loc.fxstock_checksums(),
                                    )?
                                }
                            } else {
                                super::minimal_f4_shop20_payload(remain_lucci)?
                            };
                            square_write(
                                &owner,
                                send,
                                &mut outgoing,
                                &C4Delivery::square(
                                    player_id,
                                    wire::f4_shop_mypage::Stage20::OPCODE,
                                    shop20,
                                ),
                            )
                            .await?;
                            if resources.allow_f4_shop_521_746 {
                                let remain_cash = square_account_cash(&owner, resources).await;
                                let cash_body = wire::cash18(0, remain_cash)?;
                                square_write(
                                    &owner,
                                    send,
                                    &mut outgoing,
                                    &C4Delivery::square(player_id, wire::CASH_SYNC_S2C_OPCODE, cash_body),
                                )
                                .await?;
                            }
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_c4_square_shop_20_emitted",
                                "stream_id": id,
                            }));
                        }
                    }
                    521 | 501 | 523 | 581 | 505 | 746 if resources.allow_f4_shop_521_746 => {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                        handle_square_shop_catalog(
                            &owner,
                            send,
                            &mut outgoing,
                            resources,
                            input.opcode,
                        )
                        .await?;
                    }
                    512 => {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                        let player_id = owner.player().player_id;
                        if let Some((sys_item_id, item_key, slot_idx, equip_flag, persisted)) =
                            super::persist_f4_equip_512_for_player(
                                player_id,
                                resources,
                                input.body(),
                            )
                            .await
                        {
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_f4_equip_770_persisted",
                                "opcode": 512,
                                "player_id": player_id,
                                "sys_item_id": sys_item_id,
                                "item_key": item_key,
                                "slot_idx": slot_idx,
                                "equip_flag": equip_flag,
                                "persisted": persisted,
                            }));
                            self.hub
                                .refresh_plaza_cosmetics(owner.clone(), id)
                                .await?;
                        }
                    }
                    770 => {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                        let player_id = owner.player().player_id;
                        if let Some((sys_item_id, item_key, slot_idx, equip_flag, persisted)) =
                            super::persist_f4_equip_770_for_player(
                                player_id,
                                resources,
                                input.body(),
                            )
                            .await
                        {
                            let _ = resources.events.try_send(serde_json::json!({
                                "event": "native_tls_f4_equip_770_persisted",
                                "player_id": player_id,
                                "sys_item_id": sys_item_id,
                                "item_key": item_key,
                                "slot_idx": slot_idx,
                                "equip_flag": equip_flag,
                                "persisted": persisted,
                            }));
                        }
                        self.hub
                            .refresh_plaza_cosmetics(owner.clone(), id)
                            .await?;
                    }
                    506 | 508 | 535 | 749 | 637 | 524 | 526 | 527 | 529 | 583 | 584 | 223 | 593
                    | 68 | 64 | 215 | 639 | 12 | 65 | 66
                        if resources.allow_f4_shop_521_746 || resources.player_full_game_mode =>
                    {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                        if !square_sys_item_51_sent
                            && matches!(input.opcode, 506 | 535 | 749 | 524 | 526 | 527 | 583)
                        {
                            emit_square_sys_item_51(
                                &owner,
                                send,
                                &mut outgoing,
                                resources,
                                &mut square_sys_item_51_sent,
                            )
                            .await?;
                        }
                        if let Some((replies, event)) = super::execute_wave2a_deep_f4_packet(
                            &owner,
                            resources,
                            input.opcode,
                            input.body(),
                            1,
                        )
                        .await?
                        {
                            let player_id = owner.player().player_id;
                            for (reply_op, reply_body) in replies {
                                square_write(
                                    &owner,
                                    send,
                                    &mut outgoing,
                                    &C4Delivery::square(player_id, reply_op, reply_body),
                                )
                                .await?;
                            }
                            let _ = resources.events.try_send(event);
                        }
                    }
                    _ if matches!(
                        self.hub.family_for_input(&input),
                        Some(Family::Guild | Family::Couple | Family::Megaphone)
                    ) =>
                    {
                        let fam = self.hub.family_for_input(&input).expect("matched family");
                        match self
                            .hub
                            .dispatch_social_on_square(fam, owner.clone(), id, input, resources)
                            .await
                        {
                            Ok(()) => {}
                            Err(_) if resources.player_full_game_mode => {}
                            Err(err) => return Err(err),
                        }
                    }
                    _ if is_square_aux_packet(input.opcode, input.body().len()) => {
                        owner.inspect().await.map_err(Driver::authority_error)?;
                    }
                    _ if resources.player_full_game_mode => {
                        owner.inspect().await.map_err(Driver::authority_error)?;
                        let _ = resources.events.try_send(serde_json::json!({
                            "event": "native_tls_c4_square_soft_ignored",
                            "stream_id": id,
                            "opcode": input.opcode,
                            "bytes": input.body().len(),
                        }));
                    }
                    _ => return Err(denied()),
                }
            }
        }.await;
        // Release before returning, including FIN, a reset, or a bad square
        // packet. The drop guard also covers cancellation by owner shutdown.
        let _ = tokio::task::spawn_blocking(move || bound.route.retire()).await;
        let _ = send.finish();
        result
    }
}

async fn square_write(
    owner: &LocalAuthority,
    send: &mut quinn::SendStream,
    sequence: &mut u32,
    packet: &C4Delivery,
) -> io::Result<()> {
    owner.inspect().await.map_err(Driver::authority_error)?;
    let bytes = packet.encode(*sequence).map_err(io::Error::other)?;
    tokio::time::timeout(Duration::from_secs(2), send.write_all(&bytes))
        .await
        .map_err(|_| denied())?
        .map_err(io::Error::other)?;
    *sequence = sequence.wrapping_add(3);
    Ok(())
}

async fn square_account_profile(owner: &LocalAuthority, resources: &Resources) -> (u16, u32) {
    let unlock_all = resources.is_unlock_all();
    let default_pair = (
        super::display_level_u16(1, unlock_all),
        super::display_lucci_u32(0, unlock_all),
    );
    let Some(service) = resources.account_service.as_ref() else {
        return default_pair;
    };
    let Ok(profile) = service.profile_get(owner.player().player_id).await else {
        return default_pair;
    };
    let raw_level = u16::try_from(profile.level.max(1)).unwrap_or(u16::MAX);
    let raw_lucci = wire::wire_lucci_u32(profile.lucci).unwrap_or(0);
    (
        super::display_level_u16(raw_level, unlock_all),
        super::display_lucci_u32(raw_lucci, unlock_all),
    )
}

async fn square_account_lucci(owner: &LocalAuthority, resources: &Resources) -> u32 {
    square_account_profile(owner, resources).await.1
}

async fn square_account_cash(owner: &LocalAuthority, resources: &Resources) -> u32 {
    let unlock_all = resources.is_unlock_all();
    let Some(service) = resources.account_service.as_ref() else {
        return super::display_cash_u32(0, unlock_all);
    };
    let cash = service
        .cash_get(owner.player().player_id)
        .await
        .unwrap_or(0);
    super::display_cash_u32(wire::wire_cash_u32(cash).unwrap_or(0), unlock_all)
}

async fn emit_square_sys_item_51(
    owner: &LocalAuthority,
    send: &mut quinn::SendStream,
    sequence: &mut u32,
    resources: &Resources,
    sent: &mut bool,
) -> io::Result<()> {
    if !resources.allow_f4_shop_521_746 || *sent {
        return Ok(());
    }
    let Some(cat) = &resources.shop_ssi1_catalog else {
        return Ok(());
    };
    let player_id = owner.player().player_id;
    for payload in cat.sys_item_51_packets() {
        square_write(
            owner,
            send,
            sequence,
            &C4Delivery::square(
                player_id,
                wire::f4_shop_mypage::SYS_ITEM_CATALOG_S2C_OPCODE,
                payload.clone(),
            ),
        )
        .await?;
    }
    *sent = true;
    Ok(())
}

async fn emit_square_profile_23(
    owner: &LocalAuthority,
    send: &mut quinn::SendStream,
    sequence: &mut u32,
    resources: &Resources,
) -> io::Result<()> {
    if !resources.emit_f4_profile_23 || !resources.allow_f4_shop_521_746 {
        return Ok(());
    }
    let (level, lucci) = square_account_profile(owner, resources).await;
    let (bag_pages, ext_slots) =
        super::player_bag_capacity(resources, owner.player().player_id).await;
    let body = wire::f4_shop_mypage::encode_profile_23_single_player(
        level, lucci, bag_pages, ext_slots,
    )?;
    square_write(
        owner,
        send,
        sequence,
        &C4Delivery::square(owner.player().player_id, 23, body),
    )
    .await
}

async fn handle_square_shop_catalog(
    owner: &LocalAuthority,
    send: &mut quinn::SendStream,
    sequence: &mut u32,
    resources: &Resources,
    opcode: u32,
) -> io::Result<()> {
    use wire::f4_shop_mypage::{
        SHOP_CATEGORIES_S2C_OPCODE, SHOP_PACKAGEMAP_S2C_OPCODE, SHOP_PRODUCT_S2C_OPCODE,
        SHOP_STOCK_S2C_OPCODE, SHOP_STRINGTABLE_S2C_OPCODE, encode_empty_shop_packagemap_65,
        encode_empty_shop_product_406, encode_empty_shop_stock_64,
        encode_empty_shop_stringtable_231, encode_shop_categories_675, encode_shop_packagemap_65,
        encode_shop_product_406, encode_shop_stock_part_64, encode_shop_stringtable_231,
    };

    let player_id = owner.player().player_id;
    let cat = resources.shop_ssi1_catalog.as_deref();
    match opcode {
        521 => {
            if let Some(cat) = cat {
                let parts = cat.effective_fxstock_parts();
                let total_parts = u32::try_from(parts.len())
                    .map_err(|_| io::Error::other("fxstock parts overflow"))?;
                let mut window_bytes = 0usize;
                for (idx, part) in parts.iter().enumerate() {
                    let payload =
                        encode_shop_stock_part_64(total_parts, idx as u32, &part.stream_bytes)?;
                    let frame_len = payload.len() + kr_wire::FRAME_OVERHEAD;
                    if window_bytes > 0 && window_bytes + frame_len > 96 * 1024 {
                        tokio::time::sleep(Duration::from_millis(1050)).await;
                        window_bytes = 0;
                    }
                    square_write(
                        owner,
                        send,
                        sequence,
                        &C4Delivery::square(player_id, SHOP_STOCK_S2C_OPCODE, payload),
                    )
                    .await?;
                    window_bytes = window_bytes.saturating_add(frame_len);
                }
            } else {
                let payload = encode_empty_shop_stock_64()?;
                square_write(
                    owner,
                    send,
                    sequence,
                    &C4Delivery::square(player_id, SHOP_STOCK_S2C_OPCODE, payload),
                )
                .await?;
            }
        }
        501 => {
            let payload = match cat.and_then(|c| c.packagemap.as_ref()) {
                Some(raw) => encode_shop_packagemap_65(&raw.stream_bytes)?,
                None => encode_empty_shop_packagemap_65()?,
            };
            square_write(
                owner,
                send,
                sequence,
                &C4Delivery::square(player_id, SHOP_PACKAGEMAP_S2C_OPCODE, payload),
            )
            .await?;
        }
        523 => {
            let payload = match cat.and_then(|c| c.stringtable.as_ref()) {
                Some(raw) => encode_shop_stringtable_231(&raw.stream_bytes)?,
                None => encode_empty_shop_stringtable_231()?,
            };
            square_write(
                owner,
                send,
                sequence,
                &C4Delivery::square(player_id, SHOP_STRINGTABLE_S2C_OPCODE, payload),
            )
            .await?;
            let cat_payload = match cat.and_then(|c| c.shop_categories_675_wire()) {
                Some(wire) => wire.to_vec(),
                None => encode_shop_categories_675(
                    super::fallback_shop_locale(resources).shop_categories(),
                )?,
            };
            square_write(
                owner,
                send,
                sequence,
                &C4Delivery::square(player_id, SHOP_CATEGORIES_S2C_OPCODE, cat_payload),
            )
            .await?;
        }
        581 => {
            let payload = match cat.and_then(|c| c.product.as_ref()) {
                Some(raw) => encode_shop_product_406(&raw.stream_bytes)?,
                None => encode_empty_shop_product_406()?,
            };
            square_write(
                owner,
                send,
                sequence,
                &C4Delivery::square(player_id, SHOP_PRODUCT_S2C_OPCODE, payload),
            )
            .await?;
        }
        505 | 746 => {
            if opcode == 505 {
                let remain_cash = square_account_cash(owner, resources).await;
                let cash_body = wire::cash18(0, remain_cash)?;
                square_write(
                    owner,
                    send,
                    sequence,
                    &C4Delivery::square(player_id, wire::CASH_SYNC_S2C_OPCODE, cash_body),
                )
                .await?;
            }
            let payload = match cat.and_then(|c| c.shop_categories_675_wire()) {
                Some(wire) => wire.to_vec(),
                None => encode_shop_categories_675(
                    super::fallback_shop_locale(resources).shop_categories(),
                )?,
            };
            square_write(
                owner,
                send,
                sequence,
                &C4Delivery::square(player_id, SHOP_CATEGORIES_S2C_OPCODE, payload),
            )
            .await?;
        }
        _ => {}
    }
    Ok(())
}

pub(super) async fn primary_write(
    driver: &mut Driver,
    lane: &mut Lane,
    send: &mut quinn::SendStream,
    packet: &C4Delivery,
) -> io::Result<()> {
    match packet.object_subtype {
        Some(sub) => {
            driver
                .lobby_object_reply(lane, send, packet.opcode, sub, &packet.body)
                .await
        }
        None => {
            driver
                .lobby_reply(lane, send, packet.opcode, &packet.body)
                .await
        }
    }
}

enum SeasonalCommand {
    LobbyEnter {
        owner: LocalAuthority,
        reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
    },
    Packet {
        owner: LocalAuthority,
        input: native::Input,
        reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
    },
    BingoDraw {
        owner: LocalAuthority,
        reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
    },
    LuckyCardOffer {
        owner: LocalAuthority,
        round_tag: i64,
        reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
    },
    MatchCompleted {
        player_id: i64,
        festa_result: Option<(bool, u32)>,
        reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
    },
    CaMarbleSync273 {
        owner: LocalAuthority,
        reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
    },
}

struct SeasonalRuntime(mpsc::Sender<SeasonalCommand>);
impl SeasonalRuntime {
    async fn open(
        database: PathBuf,
        policy: F6EventPolicy,
        full_game_mode: bool,
        english: bool,
    ) -> io::Result<Self> {
        let (sender, mut queue) = mpsc::channel::<SeasonalCommand>(32);
        let (ready, started) = oneshot::channel();
        std::thread::Builder::new()
            .name("kr-native-seasonal".into())
            .spawn(move || {
                let mut store = match Store::open_existing(&database) {
                    Ok(store) => store,
                    Err(_) => {
                        let _ = ready.send(Err(denied()));
                        return;
                    }
                };
                let policy_check = F6EventDispatcher::new(&store, policy).map(|_| ());
                if policy_check.is_err() {
                    let _ = ready.send(Err(denied()));
                    return;
                }
                let mut engine = F6LiveEventsEngine::with_english(english);
                if ready.send(Ok(())).is_err() {
                    return;
                }
                while let Some(cmd) = queue.blocking_recv() {
                    match cmd {
                        SeasonalCommand::LobbyEnter { owner, reply } => {
                            let res = if !owner.current() {
                                Err(denied())
                            } else if full_game_mode {
                                utc().and_then(|now| {
                                    engine.lobby_enter_packets_with_store(
                                        &mut store,
                                        owner.player().player_id,
                                        now,
                                    )
                                })
                            } else {
                                Ok(Vec::new())
                            };
                            let _ = reply.send(res);
                        }
                        SeasonalCommand::Packet {
                            owner,
                            input,
                            reply,
                        } => {
                            let res = Self::process(&mut store, &mut engine, owner, input);
                            let _ = reply.send(res);
                        }
                        SeasonalCommand::BingoDraw { owner, reply } => {
                            let res = if !owner.current() {
                                Err(denied())
                            } else if !engine.features.bingo {
                                Ok(Vec::new())
                            } else {
                                utc().and_then(|now| {
                                    engine.minigames.handle_bingo_draw(
                                        &mut store,
                                        owner.player().player_id,
                                        now,
                                    )
                                })
                            };
                            let _ = reply.send(res);
                        }
                        SeasonalCommand::LuckyCardOffer {
                            owner,
                            round_tag,
                            reply,
                        } => {
                            let res = if !owner.current() {
                                Err(denied())
                            } else if !engine.features.luckycard {
                                Ok(Vec::new())
                            } else {
                                utc().and_then(|now| {
                                    engine
                                        .minigames
                                        .create_lucky_card_offer(
                                            &mut store,
                                            owner.player().player_id,
                                            round_tag,
                                            now,
                                        )
                                        .map(|d| vec![d])
                                })
                            };
                            let _ = reply.send(res);
                        }
                        SeasonalCommand::MatchCompleted {
                            player_id,
                            festa_result,
                            reply,
                        } => {
                            let res = utc().and_then(|now| {
                                let mut out = engine
                                    .minigames
                                    .on_match_completed(&mut store, player_id, now)?;
                                if let Some((won, seconds)) = festa_result
                                    && engine.features.ccfesta
                                {
                                    out.extend(engine.ccfesta.on_festa_match_finished(
                                        &mut store, player_id, won, seconds, now,
                                    )?);
                                }
                                Ok(out)
                            });
                            let _ = reply.send(res);
                        }
                        SeasonalCommand::CaMarbleSync273 { owner, reply } => {
                            let res = if !owner.current() {
                                Err(denied())
                            } else {
                                utc().and_then(|now| {
                                    let pid = owner.player().player_id;
                                    let mut pkts = vec![
                                        F6LiveEventsEngine::quest_table_277_packet_with_flags(
                                            pid,
                                            &engine.features,
                                        )?,
                                    ];
                                    if engine.features.camarble {
                                        pkts.push(
                                            engine
                                                .minigames
                                                .camarble_lobby_sync_273(&mut store, pid, now)?,
                                        );
                                    }
                                    pkts.push(
                                        F6LiveEventsEngine::global_ui_buttons_719_packet_with_flags(
                                            pid,
                                            &engine.features,
                                        )?,
                                    );
                                    Ok(pkts)
                                })
                            };
                            let _ = reply.send(res);
                        }
                    }
                }
            })?;
        started.await.map_err(|_| denied())??;
        Ok(Self(sender))
    }

    async fn lobby_enter(&self, owner: LocalAuthority) -> io::Result<Vec<C4Delivery>> {
        let (reply, result) = oneshot::channel();
        self.0
            .try_send(SeasonalCommand::LobbyEnter { owner, reply })
            .map_err(|_| denied())?;
        result.await.map_err(|_| denied())?
    }

    async fn dispatch(
        &self,
        owner: LocalAuthority,
        input: native::Input,
    ) -> io::Result<Vec<C4Delivery>> {
        let (reply, result) = oneshot::channel();
        self.0
            .try_send(SeasonalCommand::Packet {
                owner,
                input,
                reply,
            })
            .map_err(|_| denied())?;
        result.await.map_err(|_| denied())?
    }

    async fn bingo_draw(&self, owner: LocalAuthority) -> io::Result<Vec<C4Delivery>> {
        let (reply, result) = oneshot::channel();
        self.0
            .try_send(SeasonalCommand::BingoDraw { owner, reply })
            .map_err(|_| denied())?;
        result.await.map_err(|_| denied())?
    }

    async fn lucky_card_offer(
        &self,
        owner: LocalAuthority,
        round_tag: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let (reply, result) = oneshot::channel();
        self.0
            .try_send(SeasonalCommand::LuckyCardOffer {
                owner,
                round_tag,
                reply,
            })
            .map_err(|_| denied())?;
        result.await.map_err(|_| denied())?
    }

    async fn match_completed(
        &self,
        player_id: i64,
        festa_result: Option<(bool, u32)>,
    ) -> io::Result<Vec<C4Delivery>> {
        let (reply, result) = oneshot::channel();
        self.0
            .try_send(SeasonalCommand::MatchCompleted {
                player_id,
                festa_result,
                reply,
            })
            .map_err(|_| denied())?;
        result.await.map_err(|_| denied())?
    }

    async fn camarble_sync_273(&self, owner: LocalAuthority) -> io::Result<Vec<C4Delivery>> {
        let (reply, result) = oneshot::channel();
        self.0
            .try_send(SeasonalCommand::CaMarbleSync273 { owner, reply })
            .map_err(|_| denied())?;
        result.await.map_err(|_| denied())?
    }

    fn process(
        store: &mut Store,
        engine: &mut F6LiveEventsEngine,
        owner: LocalAuthority,
        input: native::Input,
    ) -> io::Result<Vec<C4Delivery>> {
        if !owner.current() {
            return Err(denied());
        }
        let now = utc()?;
        let _ = F6SeasonalSession {
            player_id: owner.player().player_id,
            profile: 0,
            now_utc: now,
        };
        if input.opcode == wire::custom_map::C2S_CUSTOM_MAP_OPCODE
            && input.mode() == wire::OBJECT_PACKET_MODE
        {
            if !engine.features.ccfesta {
                return Ok(Vec::new());
            }
            let pid = owner.player().player_id;
            return match input.subtype() {
                wire::custom_map::C2S_SUB_LOAD_FESTA => {
                    engine.ccfesta.handle_load_festa(store, pid, now)
                }
                wire::custom_map::C2S_SUB_FESTA_VOTE => {
                    engine.ccfesta.handle_vote(store, pid, input.body(), now)
                }
                wire::custom_map::C2S_SUB_FESTA_CHANGE_VOTE => {
                    engine
                        .ccfesta
                        .handle_change_vote(store, pid, input.body(), now)
                }
                _ => Ok(Vec::new()),
            }
            .map_err(|_| denied());
        }
        engine
            .dispatch(
                store,
                owner.player().player_id,
                input.opcode,
                input.body(),
                now,
            )
            .map_err(|_| denied())
    }
}

struct DeepF4Service {
    security: Arc<F4SecurityKitsRuntime>,
}
impl DeepF4Service {
    fn dispatch(
        &self,
        owner: &LocalAuthority,
        input: &native::Input,
    ) -> io::Result<Vec<C4Delivery>> {
        // The shipped account policy has no trusted binding for the deep
        // request's native offer/collection IDs. Never create offers from
        // request bytes or grant items against a shadow wallet.
        let player = owner.player();
        let mut state = ShopMyPageState::new(
            0,
            wire::text949x::encode_name(&player.display_name)?,
            0,
            [],
            Default::default(),
        )
        .map_err(|_| denied())?;
        state.mark_profile_ready().map_err(|_| denied())?;
        DeepF4Runtime::default()
            .dispatch(
                &self.security,
                DeepF4Session {
                    primary: PrimarySession {
                        account: u64::try_from(player.account_id).map_err(|_| denied())?,
                        session: owner.connection(),
                    },
                    owner: &mut state,
                    room_slot: None,
                    level: 0,
                },
                None,
                input.opcode,
                input.body(),
            )
            .map_err(|_| denied())?;
        Ok(Vec::new())
    }
}

struct CustomMapLobby {
    store: CustomMapStore,
    last_loaded: HashMap<i64, NativeMapRecord>,
    // `P_REQ_LOAD` carries a caller-owned query which KR echoes in `P_RES_LOAD`.
    // Preserve it for the later room handoff instead of manufacturing an empty
    // query that the client cannot associate with its pending map load.
    last_load_query: HashMap<i64, Vec<u8>>,
    table_indices: Option<[(u16, u32); 5]>,
    ccfesta_enabled: bool,
}
impl CustomMapLobby {
    #[cfg(test)]
    fn new(store: CustomMapStore) -> Self {
        Self::new_with_lang(store, false)
    }

    fn new_with_lang(store: CustomMapStore, english: bool) -> Self {
        let ccfesta_enabled = crate::f6_live_events::F6FeatureFlags::from_env().ccfesta;
        if ccfesta_enabled {
            let now_u64 = utc().ok().and_then(|t| u64::try_from(t).ok()).unwrap_or(1);
            crate::f6_ccfesta::F6CCFestaEngine::with_english(english)
                .ensure_curated_maps(&store, now_u64);
        }
        Self {
            store,
            last_loaded: HashMap::new(),
            last_load_query: HashMap::new(),
            table_indices: None,
            ccfesta_enabled,
        }
    }

    fn dispatch(
        &mut self,
        player: &crate::accounts::Player,
        input: &native::Input,
    ) -> io::Result<Vec<C4Delivery>> {
        let parsed_req = CustomMapRequest::decode(input.mode(), input.subtype(), input.body()).ok();
        if let Some(CustomMapRequest::Load { load }) = &parsed_req {
            if load.query.len() > 256 || load.query.contains(&0) {
                return Err(denied());
            }
            let record = self.store.load_native(load.key).map_err(|_| denied())?;
            self.last_loaded.insert(player.player_id, record.clone());
            self.last_load_query
                .insert(player.player_id, load.query.clone());
            let mut payload = record.load_reply(load.query.clone());
            // `0x005A596A` stores `CustomMapLoad.is_kind_1` into `[CCustomMapMgr + 0x588]` (`is_festa_map`):
            // - Curated official CCFesta arenas (`900_001..=900_003`) set `is_kind_1 = true` so `CA.exe`
            //   switches Waiting Room to `Prepare/CAStage_CCFesta` with live Festa Grade/Points UI!
            // - Ordinary player-published CustomMaps keep `is_kind_1 = false` (`MAP SÁNG TẠO`).
            payload.is_kind_1 =
                self.ccfesta_enabled && crate::f6_ccfesta::is_curated_festa_map_id(load.key);
            let load_reply = CustomMapReply::Load { load: payload };
            let body = load_reply.encode().map_err(|_| denied())?;
            return Ok(vec![C4Delivery {
                object_subtype: Some(load_reply.subtype()),
                ..C4Delivery::packet(player.player_id, CustomMapReply::OPCODE, body)
            }]);
        }
        let mut dispatcher = CustomMapObjectDispatcher {
            store: &mut self.store,
            policy: &HybridCustomMapPublication(wire::text949x::encode_name(&player.display_name)?),
        };
        let reply = dispatcher
            .dispatch(
                CustomMapActor {
                    account_id: u64::try_from(player.account_id).map_err(|_| denied())?,
                    now_utc: u64::try_from(utc()?).map_err(|_| denied())?,
                },
                input.mode(),
                input.subtype(),
                input.body(),
            )
            .map_err(|_| denied())?;

        match &parsed_req {
            Some(CustomMapRequest::Load { load }) => {
                if let Ok(record) = self.store.load_native(load.key) {
                    self.last_loaded.insert(player.player_id, record);
                }
            }
            Some(CustomMapRequest::PublishSlot { .. } | CustomMapRequest::PublishEditor { .. }) => {
                if let Ok(CustomMapReply::Publish { entry, .. }) =
                    CustomMapReply::decode(wire::OBJECT_PACKET_MODE, reply.subtype, &reply.body)
                    && let Ok(record) = self.store.load_native(entry.id)
                {
                    self.last_loaded.insert(player.player_id, record);
                }
            }
            _ => {}
        }

        let mut out = if std::env::var_os("KR_HEADLESS_NO_CEF").is_some()
            && matches!(
                parsed_req,
                Some(
                    CustomMapRequest::NewMaps { .. }
                        | CustomMapRequest::BestMaps { .. }
                        | CustomMapRequest::Festa {},
                )
            ) {
            // Headless Xvfb inside `unshare --user` cannot spawn `libcef` HTTP thumbnail
            // child widgets (`0x005B7210 -> 0x00806B50`); `Tab_MyPC` (`sub 19`/`sub 30`)
            // and `Load` (`sub 24`) render & play published maps natively without `libcef`.
            let empty_reply = match &parsed_req {
                Some(CustomMapRequest::NewMaps { page, sort }) => CustomMapReply::NewMaps {
                    page: wire::custom_map::CustomMapPage {
                        page: *page,
                        sort: *sort,
                        has_prev: false,
                        has_next: false,
                        entries: wire::custom_map::CustomMapRows(Vec::new()),
                    },
                },
                Some(CustomMapRequest::BestMaps { page, sort }) => CustomMapReply::BestMaps {
                    page: wire::custom_map::CustomMapPage {
                        page: *page,
                        sort: *sort,
                        has_prev: false,
                        has_next: false,
                        entries: wire::custom_map::CustomMapRows(Vec::new()),
                    },
                },
                Some(CustomMapRequest::Festa {}) => CustomMapReply::Festa {
                    entries: wire::custom_map::CustomMapRows(Vec::new()),
                    indexes: wire::custom_map::CustomMapRows(Vec::new()),
                },
                _ => unreachable!(),
            };
            let empty_body = empty_reply.encode().map_err(|_| denied())?;
            vec![C4Delivery {
                object_subtype: Some(empty_reply.subtype()),
                ..C4Delivery::packet(player.player_id, CustomMapReply::OPCODE, empty_body)
            }]
        } else {
            vec![C4Delivery {
                object_subtype: Some(reply.subtype),
                ..C4Delivery::packet(player.player_id, reply.opcode, reply.body)
            }]
        };
        // When `nexon_sn > 0` (`CUserMgr::HasNexonSN(0) != 0`), `0x005A5B30` (`sub 27` `NewMaps`)
        // and `0x005A5D60` (`sub 28` `BestMaps`) defer dismissing the `0x0E` wait modal until
        // `S->C 666 sub 26` (`GoodList` @ `0x005A5C20 -> 0x005AF3E0(0x0E)`) arrives!
        if matches!(
            parsed_req,
            Some(CustomMapRequest::NewMaps { .. } | CustomMapRequest::BestMaps { .. })
        ) {
            let good = CustomMapReply::GoodList {
                id: 0,
                query: Vec::new(),
                entries: wire::custom_map::CustomMapRows(Vec::new()),
            };
            let good_body = good.encode().map_err(|_| denied())?;
            out.push(C4Delivery {
                object_subtype: Some(good.subtype()),
                ..C4Delivery::packet(player.player_id, CustomMapReply::OPCODE, good_body)
            });
        }
        Ok(out)
    }

    fn room_load_delivery(
        &self,
        player_id: i64,
        record: &NativeMapRecord,
    ) -> io::Result<C4Delivery> {
        let festa =
            self.ccfesta_enabled && crate::f6_ccfesta::is_curated_festa_map_id(record.wire_id());
        // Only replay a player's query for the map they actually loaded.
        let query = if festa {
            Vec::new()
        } else {
            self.last_loaded
                .get(&player_id)
                .filter(|last| last.wire_id() == record.wire_id())
                .and_then(|_| self.last_load_query.get(&player_id))
                .filter(|query| !query.is_empty())
                .cloned()
                .or_else(|| {
                    NativeCustomMap::decode_stream(record.blob())
                        .ok()
                        .map(|map| map.map_name)
                })
                .unwrap_or_default()
        };
        let mut load = record.load_reply(query);
        load.is_kind_1 = festa;
        let load_reply = CustomMapReply::Load { load };
        let load_body = load_reply.encode().map_err(|_| denied())?;
        Ok(C4Delivery {
            object_subtype: Some(load_reply.subtype()),
            ..C4Delivery::packet(player_id, CustomMapReply::OPCODE, load_body)
        })
    }

    fn resolve_for_room(
        &mut self,
        player_id: i64,
        code_hint: Option<u16>,
        table_index_hint: Option<u32>,
    ) -> io::Result<CustomMapRoomResolution> {
        let record = if let Some(rec) = self.last_loaded.get(&player_id) {
            rec.clone()
        } else {
            let list = self.store.native_list().map_err(|_| denied())?;
            let first = list.first().ok_or_else(denied)?;
            self.store
                .load_native(first.entry.id)
                .map_err(|_| denied())?
        };
        let (width, height) = (record.metadata.width, record.metadata.height);
        let (code, _) =
            wire::custom_map::custom_map_spec_by_dimensions(width, height).ok_or_else(denied)?;
        if let Some(hint) = code_hint
            && hint != code
        {
            return Err(denied());
        }
        let table_index = self
            .table_indices
            .as_ref()
            .and_then(|arr| arr.iter().find(|&&(c, _)| c == code).map(|&(_, idx)| idx))
            .or(table_index_hint)
            .unwrap_or(0);
        let block_cells = if record.blob().first() == Some(&0x18) {
            NativeCustomMap::decode_stream(record.blob())
                .map(|m| m.block_cells())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let load_delivery = self.room_load_delivery(player_id, &record)?;
        Ok(CustomMapRoomResolution {
            wire_id: record.wire_id(),
            code,
            table_index,
            width,
            height,
            spawn_count: record.metadata.spawn_count.max(2),
            block_cells,
            load_delivery,
        })
    }
}

/// Accepts BOTH legacy normalized JSON (`kre-f7-normalized-map-v1`) AND
/// `CA.exe`'s native `0x18` binary `CCustomMap` stream (`0x004E3B70` / `0x004E4710`).
struct HybridCustomMapPublication(Vec<u8>);
impl CustomMapObjectPolicy for HybridCustomMapPublication {
    fn check_hash(
        &self,
        _actor: CustomMapActor,
        _arg: u64,
        _query: &[u8],
        hashes: [u32; 2],
        slots: [CustomMapHashSlot; 2],
    ) -> Result<[CustomMapHashSlot; 2], CustomMapSyncError> {
        Ok([0, 1].map(|idx| {
            let mut s = slots[idx].clone();
            // `0x005A5639 -> 0x005AF370` & `0x005B0D48..0x005B0DB0` & `0x005A448C`:
            // `1` = Empty (`+ TẠO BẢN ĐỒ MỚI`), `2` = Published (`CHƠI`),
            // `3` = Local draft ready to upload (`TẢI LÊN` / `Btn_Upload`)!
            s.slot = if s.key != 0 {
                2
            } else if hashes[idx] != 0 {
                3
            } else {
                1
            };
            s
        }))
    }

    fn report(&self, _actor: CustomMapActor, _text: &[u8]) -> Result<(), CustomMapSyncError> {
        Ok(())
    }

    fn validate_publish(
        &self,
        _actor: CustomMapActor,
        _editor: bool,
        publish: &CustomMapPublish,
    ) -> Result<ValidatedCustomMap, CustomMapSyncError> {
        if publish.slot > 9 {
            return Err(CustomMapSyncError::Wire);
        }
        let (normalized, fallback_name, summary) = if publish.map.0.first() == Some(&0x18) {
            let mut native = NativeCustomMap::decode_stream(&publish.map.0)
                .map_err(|_| CustomMapSyncError::Wire)?;
            // If an editor draft has < 2 explicit spawn points, synthesize opposite
            // corner spawns so solo/2P match launch always has valid spawns.
            if native.unique_spawns().len() < 2 {
                let last = native.width * native.height - 1;
                native.spawn_groups = vec![NativeSpawnGroup {
                    group_key: 0,
                    points: vec![(0, 0), (last, 1)],
                }];
            }
            let norm = native
                .to_normalized_json()
                .map_err(|_| CustomMapSyncError::Wire)?;
            (norm, native.map_name, native.map_desc)
        } else {
            (publish.map.0.clone(), Vec::new(), Vec::new())
        };
        let name = if publish.name.is_empty() {
            if fallback_name.is_empty() {
                b"CustomMap".to_vec()
            } else {
                fallback_name
            }
        } else {
            publish.name.clone()
        };
        // `0x005A5780` calls `0x005B06A0(status)` (`0..=1` slot index), and
        // `0x005A5802` checks `a == 0xFFFF_FFFF` (`u32::MAX`) for new upload!
        let extra_a = if publish.key == 0 {
            u32::MAX
        } else {
            publish.key
        };
        Ok(ValidatedCustomMap {
            normalized,
            details: CustomMapPublication {
                name,
                creator: self.0.clone(),
                summary,
                thumbnail_key: Vec::new(),
                slot: publish.slot.min(9),
                is_kind_1: true,
                publish_status: publish.slot.min(1),
                publish_words: [extra_a, 0],
                load_words: [0; 2],
                load_text: Vec::new(),
                pc_arg: 0,
            },
        })
    }
}

fn is_plaza_chat_command(body: &[u8]) -> bool {
    wire::room_chat18(body).is_ok_and(|text| {
        let cmd = text.trim();
        cmd.eq_ignore_ascii_case("!square")
            || cmd.eq_ignore_ascii_case("!plaza")
            || cmd.eq_ignore_ascii_case("/square")
            || cmd.eq_ignore_ascii_case("/plaza")
    })
}

fn is_square_aux_packet(opcode: u32, len: usize) -> bool {
    matches!(
        (opcode, len),
        (60, 20)
            | (9, 8)
            | (15, 31)
            | (89, 0)
            | (744, 4)
            | (745, 0)
            | (40, 1)
            | (549, 3)
            | (567, 0)
            | (742, 0)
            | (741, 0)
            | (715, 0)
            | (528, 0)
            | (638, 0)
            | (641, 0)
            | (656, 4)
            | (658, 8)
            // C2S 67 (Width::U16, 2 bytes) follows 647 and precedes 648
            // on the Plaza sub-stream when the S2C 69 probe is enabled.
            | (67, 2)
            | (79, 2)
            | (114, 2)
            | (771, 4)
            | (679, 2)
            | (680, 4)
            | (681, 5)
            | (691, 1)
            | (692, 1)
    ) || (opcode == 512 && (4..=400).contains(&len))
        || (matches!(opcode, 544 | 683) && len <= 256)
}

#[cfg(test)]
mod tests {
    use super::decode_target519;
    use super::{is_plaza_chat_command, is_square_aux_packet};
    use kr_wire::{Width, kr00967 as wire, write_uint};

    fn room_chat_body(text: &[u8]) -> Vec<u8> {
        let mut body = write_uint(text.len() as u64, Width::U16).unwrap();
        body.extend(wire::encode_bytes(text).unwrap());
        body
    }

    #[test]
    fn plaza_chat_shortcut_accepts_bang_and_slash_commands() {
        for cmd in [b"!square".as_slice(), b" !Plaza ", b"/square", b"/plaza"] {
            assert!(is_plaza_chat_command(&room_chat_body(cmd)));
        }
        assert!(!is_plaza_chat_command(&room_chat_body(b"lobbyhi")));
        assert!(!is_plaza_chat_command(&[]));
    }

    #[test]
    fn square_aux_filter_accepts_keepalive_and_rejects_unknown() {
        assert!(is_square_aux_packet(715, 0));
        assert!(is_square_aux_packet(15, 31));
        assert!(is_square_aux_packet(656, 4));
        assert!(is_square_aux_packet(683, 12));
        assert!(is_square_aux_packet(67, 2));
        assert!(!is_square_aux_packet(67, 0));
        assert!(!is_square_aux_packet(67, 3));
        assert!(!is_square_aux_packet(715, 1));
        assert!(!is_square_aux_packet(683, 257));
        assert!(!is_square_aux_packet(9999, 0));
    }

    #[test]
    fn hybrid_custom_map_lobby_accepts_native_buf32_slot_reupload_and_room_resolution() {
        use super::{CustomMapLobby, HybridCustomMapPublication};
        use crate::{
            custom_map_store::{CustomMapPolicy, CustomMapStore},
            f7_custom_map_sync::{CustomMapActor, CustomMapObjectDispatcher},
        };
        use kr_wire::kr00967::{
            OBJECT_PACKET_MODE,
            custom_map::{
                CustomMapBlob, CustomMapLoad, CustomMapPublish, CustomMapReply, CustomMapRequest,
                CustomMapSlots, MAX_CUSTOM_MAP_BYTES, NativeCustomMap, NativeSpawnGroup,
            },
        };
        use std::collections::BTreeMap;

        let dir = std::env::temp_dir().join(format!("kr-wave3a-hybrid-map-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = CustomMapStore::with_palette(
            &dir,
            CustomMapPolicy {
                enabled: true,
                max_maps_per_owner: 2,
                max_payload_bytes: MAX_CUSTOM_MAP_BYTES,
            },
            BTreeMap::from([(0, true)]),
        )
        .expect("store");
        let mut lobby = CustomMapLobby::new(store);
        lobby.table_indices = Some([(228, 500), (229, 501), (230, 502), (231, 503), (232, 504)]);

        let native_21 = NativeCustomMap {
            version: 2,
            map_name: b"Map21x21".to_vec(),
            map_desc: b"Custom 21x21".to_vec(),
            dim_a: 1,
            dim_b: 1,
            grid_code: 0x0015_0015,
            width: 21,
            height: 21,
            palette: vec![1, 2],
            tile_layers: [Vec::new(), vec![(22, 5), (23, 6)], Vec::new()],
            spawn_groups: vec![NativeSpawnGroup {
                group_key: 0,
                points: vec![(0, 0), (440, 1)],
            }],
            rule_obj_count: 0,
            v2_cells: Vec::new(),
            raw_rule_and_v2_tail: Vec::new(),
        };
        let stream_21 = native_21.encode_stream().expect("encode stream");

        let policy = HybridCustomMapPublication(b"Tester".to_vec());
        let actor = CustomMapActor {
            account_id: 77,
            now_utc: 1_798_761_600,
        };

        // Upload #1 into slot 0 -> `PublishAck` has `status == 0` and `a == u32::MAX`.
        let pub_req_1 = CustomMapRequest::PublishEditor {
            publish: CustomMapPublish {
                arg: 0,
                slot: 0,
                key: 0,
                name: b"Map21x21".to_vec(),
                map: CustomMapBlob(stream_21.clone()),
            },
        }
        .encode()
        .unwrap();
        let pkt1 = CustomMapObjectDispatcher {
            store: &mut lobby.store,
            policy: &policy,
        }
        .dispatch(actor, OBJECT_PACKET_MODE, 3, &pub_req_1)
        .expect("publish 1");
        let CustomMapReply::Publish {
            status,
            entry,
            a,
            b,
            ..
        } = CustomMapReply::decode(OBJECT_PACKET_MODE, pkt1.subtype, &pkt1.body).unwrap()
        else {
            panic!("expected Publish reply");
        };
        assert_eq!(status, 0);
        assert_eq!(a, u32::MAX);
        assert_eq!(b, 0);

        // Re-uploading slot 0 replaces the existing slot 0 record cleanly even with `max_maps_per_owner = 2`.
        let pkt2 = CustomMapObjectDispatcher {
            store: &mut lobby.store,
            policy: &policy,
        }
        .dispatch(actor, OBJECT_PACKET_MODE, 2, &pub_req_1)
        .expect("re-publish slot 0");
        let CustomMapReply::Publish { entry: entry2, .. } =
            CustomMapReply::decode(OBJECT_PACKET_MODE, pkt2.subtype, &pkt2.body).unwrap()
        else {
            panic!("expected Publish reply");
        };
        assert_ne!(entry.id, entry2.id);

        // `MyPc` (`sub 13 -> 30`) returns the active slot 0 key.
        let mypc_req = CustomMapRequest::MyPc {
            query: b"mypc".to_vec(),
            arg: 0,
            slots: CustomMapSlots(vec![0, 1]),
        }
        .encode()
        .unwrap();
        let mypc_pkt = CustomMapObjectDispatcher {
            store: &mut lobby.store,
            policy: &policy,
        }
        .dispatch(actor, OBJECT_PACKET_MODE, 13, &mypc_req)
        .expect("mypc");
        let CustomMapReply::MyPc { slots, .. } =
            CustomMapReply::decode(OBJECT_PACKET_MODE, mypc_pkt.subtype, &mypc_pkt.body).unwrap()
        else {
            panic!("expected MyPc reply");
        };
        assert_eq!(slots.0.len(), 1);
        assert_eq!(slots.0[0].key, entry2.id);

        // `Load` (`sub 6 -> 24` with `is_kind_1 = true`) echoes the verbatim `0x18` binary `buf32`.
        let load_req = CustomMapRequest::Load {
            load: CustomMapLoad {
                query: b"play".to_vec(),
                is_kind_1: true,
                key: entry2.id,
            },
        }
        .encode()
        .unwrap();
        let load_pkt = CustomMapObjectDispatcher {
            store: &mut lobby.store,
            policy: &policy,
        }
        .dispatch(actor, OBJECT_PACKET_MODE, 6, &load_req)
        .expect("load");
        let CustomMapReply::Load { load } =
            CustomMapReply::decode(OBJECT_PACKET_MODE, load_pkt.subtype, &load_pkt.body).unwrap()
        else {
            panic!("expected Load reply");
        };
        assert_eq!(load.map.0, stream_21);
        lobby
            .last_loaded
            .insert(1, lobby.store.load_native(entry2.id).unwrap());
        lobby.last_load_query.insert(1, b"play".to_vec());

        let resolved = lobby.resolve_for_room(1, Some(230), None).expect("resolve");
        assert_eq!(resolved.code, 230);
        assert_eq!(resolved.table_index, 502);
        assert_eq!((resolved.width, resolved.height), (21, 21));
        assert_eq!(resolved.block_cells, vec![(1, 1), (2, 1)]);
        let CustomMapReply::Load { load } = CustomMapReply::decode(
            OBJECT_PACKET_MODE,
            resolved.load_delivery.object_subtype.expect("load subtype"),
            &resolved.load_delivery.body,
        )
        .expect("room load reply") else {
            panic!("expected room load reply");
        };
        assert_eq!(load.query, b"play");

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn f6_matchmaking_tournament_opcodes_are_disjoint_from_seasonal_f6_events() {
        use crate::{
            f6_live_events::F6LiveEventsEngine,
            f6_matchmaking_tournament::F6MatchmakingTournamentEngine,
        };

        for op in [671u32, 672, 673, 674, 675, 695, 736] {
            assert!(
                F6MatchmakingTournamentEngine::recognizes(op),
                "expected {op} recognized by matchmaking engine"
            );
            assert!(
                !F6LiveEventsEngine::recognizes(op),
                "unexpected overlap on {op} with F6LiveEventsEngine"
            );
        }
    }

    #[test]
    fn diagnostic_target519_decoder_matches_obfuscated_wire_scalars() {
        let body = kr_wire::kr00967::quick_join_target519(1, 1).unwrap();
        assert_eq!(decode_target519(&body), (1, 1));
        assert_eq!(decode_target519(&[0; 5]), (0, 0));
    }
}
