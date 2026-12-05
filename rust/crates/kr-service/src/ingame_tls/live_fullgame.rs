//! Opt-in native lobby adapters. The transport owns the identity, phase,
//! sequence and budgets; the feature implementations own their packet bodies.
use super::{Driver, Ipv4Addr, Lane, Resources, native};
use crate::{
    account_bridge::{local::LocalAuthority, wire::ChannelIdentity},
    account_serving::{Active, Config},
    accounts::Store,
    choco_chat::{ChocoChatPresence, ChocoChatSession, F5PlazaZone},
    custom_map_store::{CustomMapPublication, CustomMapStore, ValidatedCustomMap},
    f4_extended_policy::PrimarySession,
    f4_security_kits::F4SecurityKitsRuntime,
    f4_shop_mypage_state::{DeepF4Runtime, DeepF4Session, ShopMyPageState},
    f5_choco_bridge::F5ChocoBridge,
    f5_choco_router::{C4Delivery, C4Route, PlazaConfig, PlazaProjection},
    f6_event_dispatcher::{F6EventDispatcher, F6SeasonalSession},
    f6_policy::F6EventPolicy,
    f7_custom_map_sync::{
        CustomMapActor, CustomMapObjectDispatcher, CustomMapObjectPolicy, CustomMapSyncError,
    },
};
use kr_wire::kr00967::{self as wire, custom_map::CustomMapPublish};
use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{mpsc, oneshot};

const FEATURE_BODY: usize = 4096;
const MAP_BODY: usize = 65_536;
const CONNECTION_FRAMES: usize = 4096;
const DELIVERY_LIMIT: usize = 128;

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
    has_plaza: bool,
    has_megaphone: bool,
    unlock_all_catalog: bool,
    social: Option<Mutex<Social>>,
    f4: Option<DeepF4Service>,
    f6: Option<SeasonalRuntime>,
    maps: Option<Mutex<CustomMapLobby>>,
}

impl LiveFullGameHub {
    pub(super) async fn new(
        config: &Config,
        accounts: Option<&Active>,
        channel_port: u16,
    ) -> io::Result<Option<Arc<Self>>> {
        if config.f4_extended_policy.is_none()
            && config.f5_social_policy.is_none()
            && config.f6_events_policy.is_none()
            && config.f7_custom_map_policy.is_none()
        {
            return Ok(None);
        }
        let mut social = None;
        let mut has_plaza = false;
        let mut has_megaphone = false;
        if config.f5_social_policy.is_some() {
            let policy = config.f5_social_policy()?;
            let square = policy.plaza_zones.contains_key(&F5PlazaZone::Square);
            has_megaphone = policy.megaphone.is_some();
            let mut bridge = F5ChocoBridge::new(policy, false).map_err(|_| denied())?;
            bridge.set_unlock_all(config.unlock_all_catalog);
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
        let f6 = if config.f6_events_policy.is_some() {
            Some(SeasonalRuntime::open(config.database.clone(), config.f6_event_policy()?).await?)
        } else {
            None
        };
        let maps = if config.f7_custom_map_policy.is_some() {
            config
                .open_custom_map_store(config.f7_custom_map_policy()?)?
                .map(|store| Mutex::new(CustomMapLobby(store)))
        } else {
            None
        };
        Ok(Some(Arc::new(Self {
            database: config.database.clone(),
            has_plaza,
            has_megaphone,
            unlock_all_catalog: config.unlock_all_catalog,
            social,
            f4,
            f6,
            maps,
        })))
    }

    pub(super) fn has_social(&self) -> bool {
        self.social.is_some()
    }

    pub(super) fn unlock_all_catalog(&self) -> bool {
        self.unlock_all_catalog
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

    /// Push ordered `(opcode, body)` frames to an online `player_id` via `Social::deliver`
    /// (automatically routing to Square if the player is in Plaza, else Primary).
    pub(super) fn deliver_packets_to_player(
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

    pub(super) async fn is_player_paired(self: &Arc<Self>, player_id: i64) -> bool {
        self.blocking(move |hub| {
            let mut store = hub.store()?;
            Ok(store
                .social_couple_for_player(player_id, utc()?)
                .ok()
                .flatten()
                .is_some())
        })
        .await
        .unwrap_or(false)
    }

    pub(super) fn is_plaza_chat_shortcut(&self, body: &[u8]) -> bool {
        self.has_plaza && is_plaza_chat_command(body)
    }

    pub(super) fn family(&self, opcode: u32) -> Option<Family> {
        Some(match opcode {
            665 | 707 | 719 | 720 if self.f4.is_some() => Family::F4,
            80 | 567 | 611 | 612 | 613 | 614 | 615 | 616 | 617 | 618 | 619 | 620 | 621 | 622
            | 623 | 624 | 625 | 626 | 628 | 629 | 630 | 631 | 632 | 633 | 640 | 763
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
            668 | 667 | 576 | 607 | 608 | 664 | 549 | 216 if self.f6.is_some() => Family::F6,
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
        let route_hub = Arc::downgrade(self);
        self.blocking(move |hub| {
            let mut social = hub.social()?;
            let mut store = hub.store()?;
            let player = owner.player().player_id;
            if social.primary.contains_key(&player) {
                return Err(denied());
            }
            let token = Arc::new(owner.item_use_token().map_err(Driver::authority_error)?);
            let now = utc()?;
            let session = social
                .bridge
                .register_session(&mut store, player, token, ChocoChatPresence::default(), now)
                .map_err(|_| denied())?;
            let (sender, receiver) = mailbox();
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
            return self
                .f6
                .as_ref()
                .ok_or_else(denied)?
                .dispatch(owner, input)
                .await;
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
                        let reply = hub
                            .maps
                            .as_ref()
                            .ok_or_else(denied)?
                            .lock()
                            .map_err(|_| denied())?
                            .dispatch(player, &input)?;
                        Ok((vec![reply], None))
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
                                if leave.selector > 1 || leave.local_key != echo {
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
                &[],
                utc()?,
            )?;
            social.deliver([packet]);
            Ok(Vec::new())
        })
        .await
    }

    fn enter_plaza_with_body(
        store: &mut Store,
        social: &mut Social,
        player: &crate::accounts::Player,
        session: ChocoChatSession,
        echo: u32,
        body: &[u8],
        now: i64,
    ) -> io::Result<C4Delivery> {
        if social.in_plaza(player.player_id) {
            return Err(denied());
        }
        let equipped = store
            .list_equipped(player.player_id)
            .map_err(|_| denied())?;
        let sku = || equipped.iter().map(|eq| eq.sku_id.as_str());
        let name = wire::text949x::encode_name(&player.display_name)?;
        let level = store
            .get_profile(player.player_id)
            .ok()
            .and_then(|profile| wire::wire_level_u16(profile.level).ok())
            .unwrap_or(1);
        let pet = wire::PetInfo::from_equipped_skus(sku(), &name);
        let lane_offset = u16::try_from(player.wire_id % 2).unwrap_or(0) * 40;
        let projection = PlazaProjection {
            profile: wire::PlazaBlob::from_user_simple_info(&name, level)?,
            character: 0,
            character_variant: 0,
            x: 960 + lane_offset,
            y: 940,
            lookup_key: u64::from(player.wire_id),
            local_key: echo,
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
            let (sender, receiver) = mailbox();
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
                .list_equipped(player.player_id)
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
    sender: Option<mpsc::UnboundedSender<C4Delivery>>,
    pending: Arc<AtomicUsize>,
}
struct Receiver {
    rx: mpsc::UnboundedReceiver<C4Delivery>,
    pending: Arc<AtomicUsize>,
}
fn mailbox() -> (Mailbox, Receiver) {
    let (sender, rx) = mpsc::unbounded_channel();
    let pending = Arc::new(AtomicUsize::new(0));
    (
        Mailbox {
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
        let owner = {
            let mut driver = resources.owner.lock().await;
            let driver = driver.as_mut().ok_or_else(denied)?;
            driver.inspect().await?;
            let claims = crate::account_bridge::wire::local_channel_identities(first.body())
                .map_err(|_| denied())?;
            let issued = self.claims.lock().map_err(|_| denied())?;
            if !issued.starts_with(&claims) {
                return Err(denied());
            }
            driver.authorities().first().ok_or_else(denied)?.clone()
        };
        owner
            .authorize_activity()
            .await
            .map_err(Driver::authority_error)?;
        let mut bound = self.hub.bind_square(id, owner.clone()).await?;
        let mut outgoing = 43;
        let mut load_requested = false;
        let mut square_sys_item_51_sent = false;
        let result = async {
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
                    647 | 648 | 650 | 652 | 653 | 654 | 655 | 664 | 18 | 690 => {
                        let opcode = input.opcode;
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
                            if let Some((inv224, _)) =
                                super::build_f4_inventory_224_payload(player_id, resources).await?
                            {
                                square_write(
                                    &owner,
                                    send,
                                    &mut outgoing,
                                    &C4Delivery::square(
                                        player_id,
                                        wire::inventory::Inventory224::OPCODE,
                                        inv224,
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
                                    super::catalog_ready_f4_shop20_payload(remain_lucci)?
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
                    770 => {
                        owner.authorize_activity().await.map_err(Driver::authority_error)?;
                        let _ = super::persist_f4_equip_770_for_player(
                            owner.player().player_id,
                            resources,
                            input.body(),
                        )
                        .await;
                        self.hub
                            .refresh_plaza_cosmetics(owner.clone(), id)
                            .await?;
                    }
                    506 | 535 | 749 | 637 | 524 | 526 | 527 | 529 | 583 | 584 | 223 | 593 | 68 | 64
                    | 215 | 639 | 12 | 65 | 66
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
    let Some(service) = resources.account_service.as_ref() else {
        return (1, 0);
    };
    let Ok(profile) = service.profile_get(owner.player().player_id).await else {
        return (1, 0);
    };
    let level = u16::try_from(profile.level.max(1)).unwrap_or(u16::MAX);
    let lucci = wire::wire_lucci_u32(profile.lucci).unwrap_or(0);
    (level, lucci)
}

async fn square_account_lucci(owner: &LocalAuthority, resources: &Resources) -> u32 {
    square_account_profile(owner, resources).await.1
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
    let body = wire::f4_shop_mypage::encode_profile_23_single_player(
        level,
        lucci,
        wire::f4_shop_mypage::DEFAULT_PROFILE_23_BAG_PAGES,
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
        DEFAULT_KR00967_SHOP_CATEGORIES, SHOP_CATEGORIES_S2C_OPCODE, SHOP_PACKAGEMAP_S2C_OPCODE,
        SHOP_PRODUCT_S2C_OPCODE, SHOP_STOCK_S2C_OPCODE, SHOP_STRINGTABLE_S2C_OPCODE,
        encode_empty_shop_packagemap_65, encode_empty_shop_product_406, encode_empty_shop_stock_64,
        encode_empty_shop_stringtable_231, encode_shop_categories_675, encode_shop_packagemap_65,
        encode_shop_product_406, encode_shop_stock_part_64, encode_shop_stringtable_231,
    };

    let player_id = owner.player().player_id;
    let cat = resources.shop_ssi1_catalog.as_deref();
    match opcode {
        521 => {
            if let Some(cat) = cat {
                let total_parts = u32::try_from(cat.fxstock_parts.len())
                    .map_err(|_| io::Error::other("fxstock parts overflow"))?;
                let mut window_bytes = 0usize;
                for (idx, part) in cat.fxstock_parts.iter().enumerate() {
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
                None => encode_shop_categories_675(DEFAULT_KR00967_SHOP_CATEGORIES)?,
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
            let payload = match cat.and_then(|c| c.shop_categories_675_wire()) {
                Some(wire) => wire.to_vec(),
                None => encode_shop_categories_675(DEFAULT_KR00967_SHOP_CATEGORIES)?,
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

struct SeasonalRequest {
    owner: LocalAuthority,
    input: native::Input,
    reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
}

struct SeasonalRuntime(mpsc::Sender<SeasonalRequest>);
impl SeasonalRuntime {
    async fn open(database: PathBuf, policy: F6EventPolicy) -> io::Result<Self> {
        let (sender, mut queue) = mpsc::channel::<SeasonalRequest>(16);
        let (ready, started) = oneshot::channel();
        std::thread::Builder::new()
            .name("kr-native-seasonal".into())
            .spawn(move || {
                let store = Store::open_existing(&database);
                let dispatcher = store
                    .as_ref()
                    .map_err(|_| denied())
                    .and_then(|store| F6EventDispatcher::new(store, policy).map_err(|_| denied()));
                let mut dispatcher = match dispatcher {
                    Ok(dispatcher) => dispatcher,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return;
                    }
                };
                if ready.send(Ok(())).is_err() {
                    return;
                }
                while let Some(req) = queue.blocking_recv() {
                    let _ = req
                        .reply
                        .send(Self::process(&mut dispatcher, req.owner, req.input));
                }
            })?;
        started.await.map_err(|_| denied())??;
        Ok(Self(sender))
    }

    async fn dispatch(
        &self,
        owner: LocalAuthority,
        input: native::Input,
    ) -> io::Result<Vec<C4Delivery>> {
        let (reply, result) = oneshot::channel();
        self.0
            .try_send(SeasonalRequest {
                owner,
                input,
                reply,
            })
            .map_err(|_| denied())?;
        result.await.map_err(|_| denied())?
    }

    fn process(
        dispatcher: &mut F6EventDispatcher<'_>,
        owner: LocalAuthority,
        input: native::Input,
    ) -> io::Result<Vec<C4Delivery>> {
        if !owner.current() {
            return Err(denied());
        }
        let player_id = owner.player().player_id;
        let result = dispatcher
            .dispatch_seasonal(
                F6SeasonalSession {
                    player_id,
                    profile: 0,
                    now_utc: utc()?,
                },
                input.opcode,
                input.body(),
                // The configured policy authorizes the UI window. It does not
                // supply seasonal UI records or reward claims.
                |_| Ok(Default::default()),
            )
            .map_err(|_| denied())?;
        Ok(result
            .packets
            .into_iter()
            .map(|packet| C4Delivery::packet(player_id, packet.opcode, packet.body))
            .collect())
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

struct CustomMapLobby(CustomMapStore);
impl CustomMapLobby {
    fn dispatch(
        &mut self,
        player: &crate::accounts::Player,
        input: &native::Input,
    ) -> io::Result<C4Delivery> {
        let mut dispatcher = CustomMapObjectDispatcher {
            store: &mut self.0,
            policy: &NormalizedPublication(wire::text949x::encode_name(&player.display_name)?),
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
        Ok(C4Delivery {
            object_subtype: Some(reply.subtype),
            ..C4Delivery::packet(player.player_id, reply.opcode, reply.body)
        })
    }
}

/// This listener accepts the service's normalized JSON map format. The
/// store validates the full grid and palette before persisting the blob.
/// The original client's opaque editor stream has no validated parser.
struct NormalizedPublication(Vec<u8>);
impl CustomMapObjectPolicy for NormalizedPublication {
    fn validate_publish(
        &self,
        _actor: CustomMapActor,
        editor: bool,
        publish: &CustomMapPublish,
    ) -> Result<ValidatedCustomMap, CustomMapSyncError> {
        if !editor && publish.slot > 1 {
            return Err(CustomMapSyncError::Wire);
        }
        Ok(ValidatedCustomMap {
            normalized: publish.map.0.clone(),
            details: CustomMapPublication {
                name: publish.name.clone(),
                creator: self.0.clone(),
                summary: Vec::new(),
                thumbnail_key: Vec::new(),
                slot: publish.slot,
                is_kind_1: !editor,
                publish_status: 0,
                publish_words: [0; 2],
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
            | (512, 6)
            | (512, 10)
            | (771, 4)
            | (679, 2)
            | (680, 4)
            | (681, 5)
            | (691, 1)
            | (692, 1)
    ) || (matches!(opcode, 544 | 683) && len <= 256)
}

#[cfg(test)]
mod tests {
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
}
