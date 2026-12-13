//! Account-owned selection service. Synchronous lock order: hub -> room -> pool.
//! Network/DB awaits stay with the connection; watch notifications coalesce.
use crate::{
    account_bridge::RelayAuthority,
    room_io,
    room_modes::adapter,
    room_registry::{Registry, RoomId, RoomKey},
    room_relay,
};
use kr_wire::kr00967 as wire;
use std::{
    collections::{BTreeSet, HashMap},
    io,
    net::Ipv4Addr,
    sync::{Arc, Mutex, OnceLock},
};
use tokio::sync::watch;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub max_rooms: usize,
    #[serde(default)]
    pub round_profile: Option<room_io::ManagedRoundConfig>,
    #[serde(default)]
    pub player_choices: bool,
    #[serde(default)]
    pub capacity: Option<usize>,
    #[serde(default)]
    pub player_round: Option<room_io::PlayerRoundConfig>,
}
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AdminRoomDetail {
    pub instance: String,
    pub epoch: i64,
    pub room_id: u32,
    pub session: u16,
    pub generation: u64,
    pub player_count: usize,
    pub phase: String,
    pub round: Option<u64>,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LobbyUser {
    pub identity: u32,
    pub player_id: Option<i64>,
    pub name: Vec<u8>,
}

struct Owner {
    connection: u64,
    selected: Option<RoomKey>,
    bot_target: Option<RoomKey>,
    display_name: Option<Vec<u8>>,
    player_id: Option<i64>,
}
struct State {
    rooms: Registry<room_io::Shared>,
    owners: HashMap<u32, Owner>,
    next: u16,
}
pub(crate) struct Hub {
    journal: Mutex<Option<crate::match_journal::Factory>>,
    match_items: OnceLock<crate::account_serving::MatchItems>,
    state: Mutex<State>,
    prototype: room_io::Shared,
    max_rooms: usize,
    changes: watch::Sender<u64>,
    relay: Option<room_relay::Factory>,
    authenticated: Option<Arc<crate::authenticated_peer::Hub>>,
    epochs: Arc<crate::round_epochs::RoundEpochs>,
    round_profile: Option<Arc<room_io::ManagedRound>>,
    player_choices: bool,
    capacity: Option<usize>,
}
pub(crate) struct Channel {
    hub: Arc<Hub>,
    identity: u32,
    connection: u64,
    pub changes: watch::Receiver<u64>,
}
/// One native transport can own two independent accounts. Admission must
/// validate the complete roster before publishing any lobby owner.
pub(crate) struct LocalLobby {
    channels: Vec<Channel>,
    authorities: Vec<RelayAuthority>,
}
pub(crate) type QuickJoinMatch = ((u16, u32), Vec<u8>);

impl LocalLobby {
    pub(crate) fn select_roster(
        &self,
        opcode: u32,
        body: &[u8],
        peer: Ipv4Addr,
    ) -> io::Result<LocalSelection> {
        if !self.current() {
            return Err(err("local lobby owner retired"));
        }
        let hub = &self.channels[0].hub;
        let mut state = hub
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        for channel in &self.channels {
            if channel.owner(&state)?.selected.is_some() {
                return Err(err("local account already selected a room"));
            }
        }
        let synth_join82: Option<Vec<u8>> = if opcode == 83 && body.len() == 8 {
            let mut probe =
                kr_wire::write_uint(1, kr_wire::Width::U16).map_err(io::Error::other)?;
            probe.extend(kr_wire::write_uint(1, kr_wire::Width::U32).map_err(io::Error::other)?);
            probe.extend(kr_wire::write_uint(0, kr_wire::Width::U16).map_err(io::Error::other)?);
            probe.extend(
                kr_wire::write_uint(self.channels.len() as u64, kr_wire::Width::U8)
                    .map_err(io::Error::other)?,
            );
            for _ in 0..self.channels.len() {
                probe.extend(
                    kr_wire::write_uint(0x1fff, kr_wire::Width::U16).map_err(io::Error::other)?,
                );
            }
            let Some(found) = state.rooms.entries().find_map(|entry| {
                let full =
                    room_io::full_idle_roster(&entry.value, self.channels.len()).unwrap_or(true);
                let open = room_io::join_access(&entry.value, &probe)
                    .map(|(_, ok)| ok)
                    .unwrap_or(false);
                (!full && open).then_some(entry.key)
            }) else {
                return Ok(LocalSelection::Full);
            };
            let mut joined = kr_wire::write_uint(u64::from(found.session), kr_wire::Width::U16)
                .map_err(io::Error::other)?;
            joined.extend(
                kr_wire::write_uint(u64::from(found.id.0), kr_wire::Width::U32)
                    .map_err(io::Error::other)?,
            );
            joined.extend_from_slice(&probe[6..]);
            Some(joined)
        } else {
            None
        };
        let (opcode, body) = match synth_join82.as_deref() {
            Some(b) => (82, b),
            None => (opcode, body),
        };
        let bot_target = self.channels[0].owner(&state)?.bot_target;
        if let Some(target) = bot_target
            && opcode == 82
            && !state
                .rooms
                .get(target)
                .is_ok_and(room_io::bot_room_host_is_setup)
        {
            // The host may have left while the opponent entered the lobby.
            return Ok(LocalSelection::Full);
        }
        let key = hub.selection_key(&mut state, opcode, body)?;
        let bot = opcode == 82 && self.channels.len() == 1 && bot_target == Some(key);
        if (opcode == 82 && !room_io::join_access(state.rooms.get(key)?, body)?.1)
            || room_io::full_idle_side(state.rooms.get(key)?, self.channels.len(), bot)?
        {
            if opcode == 81 {
                let _ = state.rooms.remove_if(key, room_io::removable);
            }
            return Ok(LocalSelection::Full);
        }
        let attempt = (|| {
            let sessions = self
                .channels
                .iter()
                .zip(&self.authorities)
                .map(|(channel, authority)| {
                    room_io::Session::open_with_authority(
                        state.rooms.get(key)?,
                        channel.identity,
                        channel.connection,
                        Some(peer),
                        Some(authority.clone()),
                    )
                })
                .collect::<io::Result<Vec<_>>>()?;
            let identities: Vec<_> = self
                .channels
                .iter()
                .map(|channel| channel.identity)
                .collect();
            sessions[0].select_local_roster(opcode, body, &identities, bot)?;
            Ok(sessions)
        })();
        match attempt {
            Ok(sessions) => {
                for channel in &self.channels {
                    state
                        .owners
                        .get_mut(&channel.identity)
                        .expect("current local account")
                        .selected = Some(key);
                }
                hub.changed();
                Ok(LocalSelection::Joined(sessions))
            }
            Err(error) => {
                if opcode == 81 {
                    let _ = state.rooms.remove_if(key, room_io::removable);
                }
                Err(error)
            }
        }
    }
    pub(crate) fn returned(&self) -> io::Result<()> {
        if !self.current() {
            return Err(err("local lobby owner retired"));
        }
        self.release_rooms()
    }
    fn release_rooms(&self) -> io::Result<()> {
        let hub = &self.channels[0].hub;
        let mut state = hub
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        let mut keys = Vec::new();
        for channel in &self.channels {
            if let Some(key) = channel.owner(&state)?.selected {
                keys.push(key);
            }
        }
        for channel in &self.channels {
            if let Some(key) = channel.owner(&state)?.selected {
                if let Ok(shared) = state.rooms.get(key) {
                    room_io::detach(shared, channel.identity, channel.connection)?;
                }
                state
                    .owners
                    .get_mut(&channel.identity)
                    .expect("current local owner")
                    .selected = None;
            }
        }
        // A room shared by both principals is retired only after both owned
        // selections have been cleared under the same hub lock.
        for key in keys {
            if state.rooms.get(key).is_ok_and(room_io::removable) {
                state.rooms.remove(key)?;
            }
        }
        hub.changed();
        Ok(())
    }
    pub(crate) fn map_table(&self) -> io::Result<crate::Reply> {
        if !self.current() {
            return Err(err("local lobby owner retired"));
        }
        self.channels[0].map_table()
    }
    pub(crate) fn catalog(&mut self) -> io::Result<Catalog> {
        self.catalog_since(&BTreeSet::new())
    }
    pub(crate) fn lobby_users(&self) -> io::Result<Vec<LobbyUser>> {
        if !self.current() {
            return Err(err("local lobby owner retired"));
        }
        self.channels[0].hub.lobby_users()
    }
    pub(crate) fn find_quick_join_room(&self) -> io::Result<Option<QuickJoinMatch>> {
        if !self.current() {
            return Err(err("local lobby owner retired"));
        }
        let hub = &self.channels[0].hub;
        let state = hub
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        for channel in &self.channels {
            if channel.owner(&state)?.selected.is_some() {
                return Err(err("local account already selected a room"));
            }
        }
        let local_count = self.channels.len();
        let found = state
            .rooms
            .entries()
            .find(|entry| room_io::quick_join_candidate(&entry.value, local_count))
            .map(|entry| (entry.key.session, entry.key.id.0));
        match found {
            Some(tuple) => Ok(Some((tuple, state.rooms.listing91()?))),
            None => Ok(None),
        }
    }
    pub(crate) fn listing91_snapshot(&self) -> io::Result<Vec<u8>> {
        if !self.current() {
            return Err(err("local lobby owner retired"));
        }
        let state = self.channels[0]
            .hub
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        state.rooms.listing91()
    }
    pub(crate) fn changed(&self) -> io::Result<bool> {
        self.channels[0]
            .changes
            .has_changed()
            .map_err(|_| err("local lobby catalog closed"))
    }
    pub(crate) fn catalog_since(&mut self, known: &BTreeSet<(u16, u32)>) -> io::Result<Catalog> {
        if !self.current() {
            return Err(err("local lobby owner retired"));
        }
        self.channels[0].catalog(known)
    }
    pub(crate) fn current(&self) -> bool {
        self.authorities.iter().all(RelayAuthority::current)
            && self.channels.iter().all(|channel| {
                channel
                    .hub
                    .state
                    .lock()
                    .is_ok_and(|state| channel.owner(&state).is_ok())
            })
    }
}
impl Drop for LocalLobby {
    fn drop(&mut self) {
        // Revocation removes authority before cleanup; exact connection keys
        // still own their old membership and lobby registry slots for removal.
        let _ = self.release_rooms();
        let hub = &self.channels[0].hub;
        if let Ok(mut state) = hub.state.lock() {
            for channel in &self.channels {
                if channel.owner(&state).is_ok() {
                    state.owners.remove(&channel.identity);
                }
            }
        }
    }
}
pub(crate) struct Catalog {
    pub tuples: BTreeSet<(u16, u32)>,
    pub packets: Vec<(u32, Vec<u8>)>,
}
pub(crate) enum Selection {
    Joined(room_io::Session),
    Full,
}
pub(crate) enum LocalSelection {
    Joined(Vec<room_io::Session>),
    Full,
}
fn err(s: &str) -> io::Error {
    io::Error::other(s.to_owned())
}
impl Hub {
    fn selection_key(&self, s: &mut State, opcode: u32, body: &[u8]) -> io::Result<RoomKey> {
        let create = opcode == 81;
        let key = if create {
            let request = if room_io::has_c2_utilities(&self.prototype) {
                wire::create81_with_c2_utilities(body)?.0
            } else {
                wire::create81(body)?
            };
            let selected = room_io::create_policy(&self.prototype, &request)?;
            // Resolve the operator preset before reserving a public tuple.
            let f2 = room_io::preflight_create_mode(&self.prototype, request.team_selector)?;
            if f2.is_some() && selected.is_some_and(|mode| mode != 0) {
                return Err(err("selected room mode conflicts with operator F2 runtime"));
            }
            if f2.is_some() && self.round_profile.is_none() {
                return Err(err("F2 runtime requires a managed gameplay profile"));
            }
            if s.rooms.entries().count() >= self.max_rooms || s.next == 0 {
                return Err(err("room allocation exhausted"));
            }
            let session = s.next;
            s.next = session.checked_add(1).unwrap_or(0);
            s.rooms
                .insert_with(session, RoomId(u32::from(session)), |key| {
                    let shared = room_io::fork(
                        &self.prototype,
                        key,
                        self.epochs.clone(),
                        self.round_profile.clone(),
                        self.player_choices,
                        self.capacity,
                    )?;
                    room_io::configure_selected_room(&shared, selected, self.changes.clone())?;
                    if let Some(mode) = f2 {
                        room_io::install_f2_mode(&shared, mode)?;
                    } else {
                        if let Some(factory) = &*self
                            .journal
                            .lock()
                            .map_err(|_| err("journal factory unavailable"))?
                        {
                            room_io::install_journal(&shared, factory.owner())?;
                        }
                        if let Some(items) = self.match_items.get() {
                            room_io::install_match_items(&shared, items.clone())?;
                        }
                    }
                    if let Some(factory) = &self.relay {
                        room_io::install_relay(&shared, factory.owner(key))?;
                    }
                    if let Some(hub) = &self.authenticated {
                        room_io::install_authenticated(
                            &shared,
                            crate::authenticated_room_relay::Owner::new(hub.clone(), key),
                        )?;
                    }
                    Ok(shared)
                })?
        } else if opcode == 82 {
            // Parse the candidate shape to find the room. The room policy
            // revalidates the branch and credentials before admission.
            let (choice, _) = wire::join82_with_password(body)?;
            s.rooms.selection(choice.session, RoomId(choice.room_id))?
        } else {
            return Err(err("invalid selection opcode"));
        };
        Ok(key)
    }
    pub(crate) fn register_local(
        self: &Arc<Self>,
        roster: &[crate::account_bridge::local::LocalAuthority],
    ) -> io::Result<LocalLobby> {
        if !(1..=2).contains(&roster.len()) {
            return Err(err("invalid local lobby roster"));
        }
        let connection = roster[0].connection();
        let authorities: Vec<_> = roster.iter().map(|owner| owner.relay_authority()).collect();
        let mut identities = std::collections::HashSet::new();
        if connection == 0
            || roster.iter().any(|owner| {
                owner.connection() != connection
                    || !owner.current()
                    || !identities.insert(owner.player().wire_id)
            })
        {
            return Err(err("local lobby roster has no common current transport"));
        }
        let mut encoded_names = Vec::with_capacity(roster.len());
        for owner in roster {
            encoded_names.push(kr_wire::kr00967::text949x::encode_name(
                &owner.player().display_name,
            )?);
        }
        let mut state = self
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        if identities
            .iter()
            .any(|identity| state.owners.contains_key(identity))
        {
            return Err(err("duplicate account lobby channel"));
        }
        // No await or fallible operation after the first insertion.
        let mut channels = Vec::with_capacity(roster.len());
        for (owner, name_949x) in roster.iter().zip(encoded_names) {
            let identity = owner.player().wire_id;
            let display_name = Some(name_949x);
            let player_id = Some(owner.player().player_id);
            state.owners.insert(
                identity,
                Owner {
                    connection,
                    selected: None,
                    bot_target: None,
                    display_name,
                    player_id,
                },
            );
            channels.push(Channel {
                hub: self.clone(),
                identity,
                connection,
                changes: self.changes.subscribe(),
            });
        }
        Ok(LocalLobby {
            channels,
            authorities,
        })
    }
    pub(crate) fn new(
        cfg: &Config,
        prototype: room_io::Shared,
        relay: Option<room_relay::Factory>,
        authenticated: Option<Arc<crate::authenticated_peer::Hub>>,
    ) -> io::Result<Arc<Self>> {
        if !(2..=64).contains(&cfg.max_rooms) {
            return Err(err("managed room bound must be 2..64"));
        }
        if cfg.player_choices && cfg.round_profile.is_some() {
            return Err(err(
                "room choices require selection-only profile until Start/stat acceptance",
            ));
        }
        if cfg.player_round.is_some() && (cfg.round_profile.is_some() || !cfg.player_choices) {
            return Err(err(
                "player round requires choices and no legacy round profile",
            ));
        }
        room_io::validate_admission_capacity(
            &prototype,
            cfg.capacity,
            cfg.round_profile
                .as_ref()
                .map(|profile| profile.teams.len()),
            cfg.player_round.is_some(),
        )?;
        let round_profile = cfg
            .round_profile
            .as_ref()
            .map(|cfg| room_io::load_managed_round(cfg, &prototype))
            .transpose()?;
        let round_profile = if let Some(players) = &cfg.player_round {
            Some(room_io::load_player_round(players, &prototype)?)
        } else {
            round_profile
        };
        let (changes, _) = watch::channel(0);
        let epochs = Arc::new(if authenticated.is_some() {
            crate::round_epochs::RoundEpochs::authenticated()
        } else {
            crate::round_epochs::RoundEpochs::default()
        });
        Ok(Arc::new(Self {
            match_items: OnceLock::new(),
            journal: Mutex::new(None),
            state: Mutex::new(State {
                rooms: Registry::default(),
                owners: HashMap::new(),
                next: 1,
            }),
            prototype,
            max_rooms: cfg.max_rooms,
            changes,
            relay,
            authenticated,
            epochs,
            round_profile,
            player_choices: cfg.player_choices,
            capacity: cfg.capacity,
        }))
    }
    pub(crate) fn install_custom_map_table238(
        &self,
        ready241_body: Option<&[u8]>,
    ) -> io::Result<room_io::CustomMapReadyAndIndices> {
        room_io::install_custom_map_table238(&self.prototype, ready241_body)
    }

    pub(crate) fn install_journal(&self, factory: crate::match_journal::Factory) -> io::Result<()> {
        let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
        let mut journal = self
            .journal
            .lock()
            .map_err(|_| err("journal factory unavailable"))?;
        if !state.owners.is_empty() || state.rooms.entries().next().is_some() || journal.is_some() {
            return Err(err("journal install requires pristine hub"));
        }
        *journal = Some(factory);
        Ok(())
    }
    pub(crate) fn install_match_items(
        &self,
        items: crate::account_serving::MatchItems,
    ) -> io::Result<()> {
        let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
        if !state.owners.is_empty() || state.rooms.entries().next().is_some() {
            return Err(err("match item install requires pristine hub"));
        }
        self.match_items
            .set(items)
            .map_err(|_| err("match items already installed"))
    }
    pub(crate) fn cancel_journals(&self) -> io::Result<()> {
        let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
        for entry in state.rooms.entries() {
            room_io::cancel_journal(&entry.value)?;
        }
        Ok(())
    }
    pub(crate) fn health(&self) -> io::Result<crate::monitoring::Lobby> {
        let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
        let rooms = state
            .rooms
            .entries()
            .map(|entry| {
                let (phase, round) = room_io::health(&entry.value)?;
                Ok(crate::monitoring::Room {
                    room_id: entry.key.id.0,
                    room_session: entry.key.session,
                    generation: entry.key.generation,
                    phase,
                    round,
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        let (mut active_rounds, mut loading_rounds) = (0, 0);
        for room in &rooms {
            active_rounds += usize::from(room.phase == "active");
            loading_rounds += usize::from(room.phase == "loading");
        }
        Ok(crate::monitoring::Lobby {
            online_players: state.owners.len(),
            room_count: rooms.len(),
            rooms,
            active_rounds,
            loading_rounds,
        })
    }
    pub(crate) fn operator_rooms(&self) -> io::Result<Vec<RoomKey>> {
        let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
        Ok(state.rooms.entries().map(|entry| entry.key).collect())
    }
    // BotPeer calls this after lobby admission, before joining. The marker
    // belongs to this connection and exact room, never to a displayed name.
    pub(crate) fn mark_bot_target(&self, identity: u32, session: u16, id: u32) -> io::Result<()> {
        let mut state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
        let key = state.rooms.selection(session, RoomId(id))?;
        let owner = state
            .owners
            .get_mut(&identity)
            .ok_or_else(|| err("missing bot lobby owner"))?;
        owner.bot_target = Some(key);
        Ok(())
    }

    pub(crate) fn bot_room_snapshot_by_number(
        &self,
        room_number: u16,
    ) -> io::Result<Option<crate::bot_ai::BotRoomSnapshot>> {
        let (key, shared) = {
            let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
            let Some(entry) = state
                .rooms
                .entries()
                .find(|entry| entry.key.session == room_number)
            else {
                return Ok(None);
            };
            (entry.key, entry.value.clone())
        };
        room_io::bot_room_snapshot(key, &shared).map(Some)
    }
    #[cfg(test)]
    pub(crate) fn bot_all_room_snapshots(&self) -> io::Result<Vec<crate::bot_ai::BotRoomSnapshot>> {
        let entries: Vec<(RoomKey, room_io::Shared)> = {
            let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
            state
                .rooms
                .entries()
                .map(|entry| (entry.key, entry.value.clone()))
                .collect()
        };
        let mut out = Vec::with_capacity(entries.len());
        for (key, shared) in entries {
            if let Ok(snap) = room_io::bot_room_snapshot(key, &shared) {
                out.push(snap);
            }
        }
        Ok(out)
    }
    pub(crate) fn bot_round_map_snapshot(
        &self,
        room_number: u16,
        character_key: u16,
    ) -> io::Result<Option<crate::bot_ai::BotRoomMapSnapshot>> {
        let shared = {
            let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
            let Some(entry) = state
                .rooms
                .entries()
                .find(|entry| entry.key.session == room_number)
            else {
                return Ok(None);
            };
            entry.value.clone()
        };
        room_io::bot_round_map_snapshot(&shared, character_key).map(Some)
    }
    pub(crate) fn bot_member_is_setup(&self, room_number: u16, wire_id: u32) -> bool {
        let shared = {
            let Ok(state) = self.state.lock() else {
                return false;
            };
            let Some(entry) = state
                .rooms
                .entries()
                .find(|entry| entry.key.session == room_number)
            else {
                return false;
            };
            entry.value.clone()
        };
        room_io::bot_member_is_setup(&shared, wire_id)
    }
    pub(crate) fn bot_room_host_is_setup(&self, room_number: u16) -> bool {
        let shared = {
            let Ok(state) = self.state.lock() else {
                return false;
            };
            let Some(entry) = state
                .rooms
                .entries()
                .find(|entry| entry.key.session == room_number)
            else {
                return false;
            };
            entry.value.clone()
        };
        room_io::bot_room_host_is_setup(&shared)
    }
    pub(crate) fn bot_member_needs_ready(&self, room_number: u16, wire_id: u32) -> bool {
        let shared = {
            let Ok(state) = self.state.lock() else {
                return false;
            };
            let Some(entry) = state
                .rooms
                .entries()
                .find(|entry| entry.key.session == room_number)
            else {
                return false;
            };
            entry.value.clone()
        };
        room_io::bot_member_needs_ready(&shared, wire_id)
    }
    pub(crate) fn bot_host_ready_to_autostart(
        &self,
        room_number: u16,
        host_wire_id: u32,
        min_members: usize,
    ) -> bool {
        let shared = {
            let Ok(state) = self.state.lock() else {
                return false;
            };
            let Some(entry) = state
                .rooms
                .entries()
                .find(|entry| entry.key.session == room_number)
            else {
                return false;
            };
            entry.value.clone()
        };
        room_io::bot_host_ready_to_autostart(&shared, host_wire_id, min_members)
    }
    pub(crate) fn admin_room_details(
        &self,
        instance: &str,
        epoch: i64,
    ) -> io::Result<Vec<AdminRoomDetail>> {
        let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
        state
            .rooms
            .entries()
            .map(|entry| {
                let (player_count, phase, round, title) =
                    room_io::admin_room_snapshot(&entry.value)?;
                Ok(AdminRoomDetail {
                    instance: instance.to_owned(),
                    epoch,
                    room_id: entry.key.id.0,
                    session: entry.key.session,
                    generation: entry.key.generation,
                    player_count,
                    phase: phase.to_owned(),
                    round,
                    title,
                })
            })
            .collect()
    }
    pub(crate) fn broadcast_system_notice(
        &self,
        body: &[u8],
        skip_connection: Option<u64>,
    ) -> io::Result<usize> {
        let rooms: Vec<room_io::Shared> = {
            let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
            state
                .rooms
                .entries()
                .map(|entry| entry.value.clone())
                .collect()
        };
        let mut total = 0usize;
        for room in rooms {
            if let Ok(sent) = room_io::broadcast_system_notice(&room, body, skip_connection) {
                total = total.saturating_add(sent);
            }
        }
        Ok(total)
    }
    pub(crate) fn operator_f2(
        &self,
        key: RoomKey,
        command: adapter::Command,
    ) -> io::Result<adapter::RoundView> {
        let state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
        room_io::operator_f2(state.rooms.get(key)?, command)
    }
    #[cfg(test)]
    pub(crate) fn select_fixture(
        &self,
        opcode: u32,
        body: &[u8],
        identity: u32,
    ) -> io::Result<(RoomKey, room_io::Shared, room_io::Session)> {
        let mut state = self.state.lock().unwrap();
        let key = self.selection_key(&mut state, opcode, body)?;
        let shared = state.rooms.get(key)?.clone();
        let session = room_io::Session::open_with_peer(
            &shared,
            identity,
            u64::from(identity),
            Some(Ipv4Addr::LOCALHOST),
        )?;
        session.packet(opcode, body)?;
        Ok((key, shared, session))
    }
    pub(crate) fn operator_close(
        &self,
        key: RoomKey,
    ) -> io::Result<Option<Option<crate::match_journal::Ticket>>> {
        let mut state = self.state.lock().map_err(|_| err("room hub unavailable"))?;
        let Ok(room) = state.rooms.get(key) else {
            return Ok(None);
        };
        let ticket = room_io::operator_close(room)?;
        state.rooms.remove(key)?;
        state.owners.retain(|_, owner| owner.selected != Some(key));
        self.changed();
        Ok(Some(ticket))
    }
    pub(crate) fn register(
        self: &Arc<Self>,
        identity: u32,
        connection: u64,
    ) -> io::Result<Channel> {
        let mut s = self
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        if s.owners.contains_key(&identity) {
            return Err(err("duplicate account lobby channel"));
        }
        s.owners.insert(
            identity,
            Owner {
                connection,
                selected: None,
                bot_target: None,
                display_name: None,
                player_id: None,
            },
        );
        Ok(Channel {
            hub: self.clone(),
            identity,
            connection,
            changes: self.changes.subscribe(),
        })
    }
    pub(crate) fn lobby_users(&self) -> io::Result<Vec<LobbyUser>> {
        let state = self
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        let mut users: Vec<LobbyUser> = state
            .owners
            .iter()
            .filter_map(|(&identity, owner)| {
                owner.display_name.as_ref().map(|name| LobbyUser {
                    identity,
                    player_id: owner.player_id,
                    name: name.clone(),
                })
            })
            .collect();
        users.sort_unstable_by_key(|user| user.identity);
        users.truncate(11);
        Ok(users)
    }
    fn changed(&self) {
        self.changes.send_modify(|n| *n = n.wrapping_add(1));
    }
}
impl Channel {
    fn owner<'a>(&self, s: &'a State) -> io::Result<&'a Owner> {
        s.owners
            .get(&self.identity)
            .filter(|o| o.connection == self.connection)
            .ok_or_else(|| err("stale account lobby owner"))
    }
    pub(crate) fn select(
        &self,
        opcode: u32,
        body: &[u8],
        peer: Ipv4Addr,
        authority: RelayAuthority,
        character: Option<u16>,
    ) -> io::Result<Selection> {
        let mut s = self
            .hub
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        if !authority.owns(self.identity, self.connection) {
            return Err(err("selection has no current account transport owner"));
        }
        if self.owner(&s)?.selected.is_some() {
            return Err(err("account already selected a room"));
        }
        let create = opcode == 81;
        let key = self.hub.selection_key(&mut s, opcode, body)?;
        // Hub -> room lock order serializes this check with every selection.
        // No channel, membership, visit, tuple or round is allocated on failure.
        if !create
            && (!room_io::join_access(s.rooms.get(key)?, body)?.1
                || room_io::full_idle(s.rooms.get(key)?)?)
        {
            return Ok(Selection::Full);
        }
        let attempt = (|| {
            let session = room_io::Session::open_with_authority(
                s.rooms.get(key)?,
                self.identity,
                self.connection,
                Some(peer),
                Some(authority),
            )?;
            session.packet(opcode, body)?;
            if let Some(character) = character {
                session.restore_character(character)?;
            }
            Ok(session)
        })();
        match attempt {
            Ok(session) => {
                s.owners
                    .get_mut(&self.identity)
                    .expect("current owner")
                    .selected = Some(key);
                self.hub.changed();
                Ok(Selection::Joined(session))
            }
            Err(error) => {
                if create {
                    let _ = s.rooms.remove_if(key, room_io::removable);
                }
                Err(error)
            }
        }
    }
    pub(crate) fn map_table(&self) -> io::Result<crate::Reply> {
        let state = self
            .hub
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        if self.owner(&state)?.selected.is_some() {
            return Err(err("map cache request requires lobby owner"));
        }
        room_io::map_table_source(&self.hub.prototype)
    }
    pub(crate) fn catalog(&mut self, known: &BTreeSet<(u16, u32)>) -> io::Result<Catalog> {
        self.changes.borrow_and_update();
        let s = self
            .hub
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        self.owner(&s)?;
        let tuples: BTreeSet<_> = s
            .rooms
            .entries()
            .map(|e| (e.key.session, e.key.id.0))
            .collect();
        let mut packets = Vec::new();
        for &(session, room_id) in known.difference(&tuples) {
            packets.push((
                90,
                wire::removal90_one(wire::JoinSelection { session, room_id })?,
            ));
        }
        packets.push((91, s.rooms.listing91()?));
        Ok(Catalog { tuples, packets })
    }
    /// Only after the native return241 batch completes. Caller drops its Session
    /// and clears pending work before permitting another selection.
    pub(crate) fn returned(&self) -> io::Result<()> {
        let mut s = self
            .hub
            .state
            .lock()
            .map_err(|_| err("room service unavailable"))?;
        let key = self.owner(&s)?.selected;
        if let Some(key) = key {
            let shared = s.rooms.get(key)?;
            room_io::detach(shared, self.identity, self.connection)?;
            s.owners
                .get_mut(&self.identity)
                .expect("current owner")
                .selected = None;
            if s.rooms.get(key).is_ok_and(room_io::removable) {
                s.rooms.remove(key)?;
            }
            self.hub.changed();
        }
        Ok(())
    }
}
impl Drop for Channel {
    fn drop(&mut self) {
        if self.returned().is_ok()
            && let Ok(mut s) = self.hub.state.lock()
            && self.owner(&s).is_ok()
        {
            s.owners.remove(&self.identity);
        }
    }
}

#[cfg(test)]
mod local_tests {
    use super::*;
    use crate::account_bridge::tests::{Temp, admin, now, rt, worker};
    use crate::account_bridge::{
        local::LocalSession,
        local::tests::{channel, login},
    };
    use crate::accounts::TEST_SERIAL;

    #[test]
    fn room_create_rejects_f2_presets_before_allocation_and_keeps_manner_echo() {
        use kr_wire::{Width, write_uint};
        use serde_json::json;

        let cfg: Config = serde_json::from_value(json!({"max_rooms": 2})).unwrap();
        let prototype = room_io::registry_foundation_tests::f2_prototype(
            json!({"visible_map_groups": ["LadderMapGroup"], "create_overrides": {"free": "ladder"}}),
            3,
            0,
        );
        let hub = Hub::new(&cfg, prototype, None, None).unwrap();
        let mut create = write_uint(1, Width::U16).unwrap();
        create.extend(wire::encode_bytes(b"A").unwrap());
        create.extend(write_uint(0, Width::U16).unwrap());
        for _ in 0..12 {
            create.extend(write_uint(0, Width::U32).unwrap());
        }
        for _ in 0..4 {
            create.extend(write_uint(0, Width::U8).unwrap());
        }
        let changes = hub.changes.subscribe();
        let mut state = hub.state.lock().unwrap();
        assert_eq!(
            hub.selection_key(&mut state, 81, &create)
                .unwrap_err()
                .to_string(),
            "f2_start_dispatch_unmeasured"
        );
        assert!(state.rooms.entries().next().is_none());
        assert!(!changes.has_changed().unwrap());

        create[9..13].copy_from_slice(&write_uint(1, Width::U32).unwrap());
        let key = hub.selection_key(&mut state, 81, &create).unwrap();
        assert_eq!((key.session, key.id.0, key.generation), (1, 1, 1));
        let room = state.rooms.get(key).unwrap();
        let mut host = room_io::Session::open(room, 1, 11).unwrap();
        host.packet(81, &create).unwrap();
        let batch = host.inbox.try_recv().unwrap();
        assert_eq!(batch.packets[0].1.opcode, 86);
        assert_eq!(
            batch.packets[0].1.payload,
            [
                0x5a, 0xa5, 0x68, 0x96, 0xca, 0x53, 0x95, 0x5b, 0x5a, 0x5a, 0x5a
            ]
        );

        let join: Vec<_> = [
            (1, Width::U16),
            (1, Width::U32),
            (0, Width::U16),
            (1, Width::U8),
            (5, Width::U16),
        ]
        .into_iter()
        .flat_map(|(v, w)| write_uint(v, w).unwrap())
        .collect();
        assert_eq!(hub.selection_key(&mut state, 82, &join).unwrap(), key);
        let mut guest = room_io::Session::open(state.rooms.get(key).unwrap(), 2, 22).unwrap();
        guest.packet(82, &join).unwrap();
        let batch = guest.inbox.try_recv().unwrap();
        assert_eq!(batch.packets[0].1.opcode, 87);
        assert_eq!(
            batch.packets[0].1.payload,
            [0x5a, 0x5b, 0xa5, 0x68, 0x5a, 0x5b, 0x5a]
        );
    }

    #[test]
    fn both_local_accounts_select_atomically_and_a_full_room_never_admits_half_a_pair() {
        use kr_wire::{Width, write_uint};
        let _serial = TEST_SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (temp, a, b) = Temp::new();
        let c = crate::account_bridge::tests::create_account(&mut temp.store(), "Charlie", "Third")
            .unwrap();
        let d = crate::account_bridge::tests::create_account(&mut temp.store(), "Delta", "Fourth")
            .unwrap();
        rt().block_on(async {
            let worker = worker(&temp).await;
            let hub = Hub::new(&Config { max_rooms: 8, round_profile: None, player_choices: false, capacity: None, player_round: None },
                crate::room_io::registry_foundation_tests::selection_prototype(), None, None).unwrap();
            let mut first = LocalSession::new(worker.client(), 11).unwrap();
            let rows = first.login(&login(&["Alice", "Bob"]), 60, None).await.unwrap();
            first.redirected(11).unwrap();
            let handles = first.channel(&channel(&rows), 22).await.unwrap();
            let lobby = hub.register_local(&handles).unwrap();
            // Actual modified KR two-local create81 from isolated Windows r2;
            // this is an input fixture, not proof of native room rendering.
            let raw = "a5796d7ca955561ee3b52b059446e81ae952a56996ca539596ca539496ca539096ca539096ca539596ca539596ca53956935ac6a96ca539596ca539596ca539596ca53955a5a5a5a";
            let create: Vec<u8> = (0..raw.len()).step_by(2).map(|i| u8::from_str_radix(&raw[i..i+2], 16).unwrap()).collect();
            let LocalSelection::Joined(mut sessions) = lobby.select_roster(81, &create, Ipv4Addr::LOCALHOST).unwrap() else { panic!("pair denied"); };
            assert_eq!(sessions.len(), 2);
            assert!(sessions.iter().all(room_io::Session::channel_current));
            assert!(sessions.iter().all(|session| !session.in_lobby()));
            let reply = sessions[0].inbox.try_recv().unwrap();
            assert_eq!(reply.packets[0].1.opcode, 86);
            assert!(sessions[0].valid(&reply));
            assert!(!sessions[1].valid(&reply));
            assert!(sessions[1].inbox.try_recv().is_err());
            let key = {
                let state = hub.state.lock().unwrap();
                let key = state.owners[&a.wire_id].selected.unwrap();
                assert_eq!(state.owners[&b.wire_id].selected, Some(key));
                key
            };
            assert!(lobby.select_roster(81, &create, Ipv4Addr::LOCALHOST).is_err());
            let mut other = LocalSession::new(worker.client(), 33).unwrap();
            let rows = other.login(&login(&["Charlie", "Delta"]), 60, None).await.unwrap();
            other.redirected(33).unwrap();
            let handles = other.channel(&channel(&rows), 44).await.unwrap();
            let other_lobby = hub.register_local(&handles).unwrap();
            let join: Vec<_> = [(u64::from(key.session), Width::U16), (u64::from(key.id.0), Width::U32), (0, Width::U16), (1, Width::U8), (5, Width::U16)]
                .into_iter().flat_map(|(value,width)| write_uint(value,width).unwrap()).collect();
            assert!(matches!(other_lobby.select_roster(82, &join, Ipv4Addr::LOCALHOST).unwrap(), LocalSelection::Full));
            {
                let state = hub.state.lock().unwrap();
                assert!(state.owners[&c.wire_id].selected.is_none());
                assert!(state.owners[&d.wire_id].selected.is_none());
                assert_eq!(state.rooms.entries().count(), 1);
            }
            drop(sessions);
            lobby.returned().unwrap();
            assert_eq!(hub.state.lock().unwrap().rooms.entries().count(), 0);
            assert!(lobby.current() && other_lobby.current());
            let LocalSelection::Joined(stale_sessions) = lobby.select_roster(81, &create, Ipv4Addr::LOCALHOST).unwrap() else { panic!("pair denied after return"); };
            temp.store().revoke(&admin(), b.account_id, now()).unwrap();
            assert!(first.inspect().await.is_err());
            assert!(!lobby.current());
            drop(lobby);
            assert!(stale_sessions.iter().all(|session| !session.channel_current()));
            assert_eq!(hub.state.lock().unwrap().rooms.entries().count(), 0);
            drop(stale_sessions);
            assert!(other_lobby.current());
            drop(other_lobby);
            assert!(hub.state.lock().unwrap().owners.is_empty());
            first.finish().await.unwrap();
            other.finish().await.unwrap();
            worker.shutdown().await.unwrap();
        });
    }
    #[test]
    fn local_lobby_admission_is_atomic_and_retired_handles_cannot_reclaim_reused_connections() {
        let _serial = TEST_SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (temp, a, b) = Temp::new();
        rt().block_on(async {
            let worker = worker(&temp).await;
            let hub = Hub::new(
                &Config {
                    max_rooms: 8,
                    round_profile: None,
                    player_choices: false,
                    capacity: None,
                    player_round: None,
                },
                crate::room_io::registry_foundation_tests::empty(0x77),
                None,
                None,
            )
            .unwrap();
            let mut owner = LocalSession::new(worker.client(), 11).unwrap();
            let rows = owner
                .login(&login(&["Alice", "Bob"]), 60, None)
                .await
                .unwrap();
            owner.redirected(11).unwrap();
            let handles = owner.channel(&channel(&rows), 22).await.unwrap();
            let conflict = hub.register(b.wire_id, 99).unwrap();
            assert!(hub.register_local(&handles).is_err());
            assert!(!hub.state.lock().unwrap().owners.contains_key(&a.wire_id));
            assert_eq!(hub.state.lock().unwrap().owners.len(), 1);
            drop(conflict);
            let lobby = hub.register_local(&handles).unwrap();
            assert!(lobby.current());
            assert_eq!(hub.state.lock().unwrap().owners.len(), 2);
            assert!(lobby.select_roster(81, &[], Ipv4Addr::LOCALHOST).is_err());
            assert!(
                hub.state
                    .lock()
                    .unwrap()
                    .owners
                    .values()
                    .all(|owner| owner.selected.is_none())
            );
            assert_eq!(hub.state.lock().unwrap().rooms.entries().count(), 0);
            let generation = handles[0].relay_authority().generation();
            temp.store().revoke(&admin(), b.account_id, now()).unwrap();
            assert!(handles[0].inspect().await.is_err());
            assert!(!lobby.current());
            owner.finish().await.unwrap();
            drop(lobby);
            assert!(hub.state.lock().unwrap().owners.is_empty());
            let mut next = LocalSession::new(worker.client(), 11).unwrap();
            let rows = next
                .login(&login(&["Alice", "Bob"]), 60, None)
                .await
                .unwrap();
            next.redirected(11).unwrap();
            let fresh = next.channel(&channel(&rows), 22).await.unwrap();
            assert_ne!(generation, fresh[0].relay_authority().generation());
            assert!(hub.register_local(&handles).is_err());
            assert!(hub.state.lock().unwrap().owners.is_empty());
            let fresh_lobby = hub.register_local(&fresh).unwrap();
            assert!(fresh_lobby.current());
            assert!(handles.iter().all(|old| !old.relay_authority().current()));
            drop(fresh_lobby);
            next.finish().await.unwrap();
            worker.shutdown().await.unwrap();
        });
    }

    #[test]
    fn all_bot_and_vietnamese_display_names_encode_valid_949x_for_lobby_user_list69() {
        for chunk in crate::bot_ai::BOT_DISPLAY_NAMES.chunks(11) {
            let encoded: Vec<Vec<u8>> = chunk
                .iter()
                .map(|name| kr_wire::kr00967::text949x::encode_name(name).expect(name))
                .collect();
            let entries: Vec<kr_wire::kr00967::LobbyUserSimpleEntry<'_>> = encoded
                .iter()
                .map(|name| kr_wire::kr00967::LobbyUserSimpleEntry {
                    name: name.as_slice(),
                    level: 1,
                    self_intro: b"",
                    show_self_intro: 0,
                })
                .collect();
            let body = kr_wire::kr00967::lobby_user_list69_with_intro(&entries)
                .expect("S->C 69 must encode all 64 Vietnamese bot names cleanly");
            assert!(!body.is_empty());
        }
        for sample in ["CuaĐỏ", "GióLốc", "Đạt01", "Quốc99", "Phương"] {
            let wire_name = kr_wire::kr00967::text949x::encode_name(sample).expect(sample);
            assert!(kr_wire::kr00967::user_simple_info_blob(&wire_name, 5).is_ok());
        }
    }
}
