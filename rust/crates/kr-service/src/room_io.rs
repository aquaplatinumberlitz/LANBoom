//! Fixed-room adapters with bounded recipient queues and membership fences.
mod match_items;

use super::{ActorProfile, LobbyPacketPin, Reply};
use crate::bombs;
use crate::room_packets::{Template, normalize_legacy, packet};
use crate::{
    f2_inround_bridge::SpecialMode,
    f3_stage_progression::{StageClearBarrier, StageClearRun},
    hidden_catch::{HiddenCatchRoomState, is_hidden_catch_opcode, is_hidden_catch_start_trigger},
    pickups,
    room::{KickVote, Member, Membership, Phase, PlayerId, Room, is_f2_inround_opcode},
    room_modes, room_wire,
    rules::{self, DeparturePolicy, ResultPolicy, RoomRules, TeamPolicy},
};
use kr_wire::kr00967 as wire;
use kr_wire::{Width, decode, read_uint};
pub(crate) use match_items::install_match_items;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    io,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::sync::mpsc;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default)]
    pub(crate) item_policy: pickups::Policy,
    #[serde(default)]
    pub(crate) life_actions: crate::life_actions::Policy,
    #[serde(default)]
    pub(crate) endpoint_policy: rules::EndpointPolicy,
    #[serde(default)]
    pub(crate) allow_class_c_characters: bool,
    #[serde(default)]
    pub(crate) allow_f1e_dynamic_scripts: bool,
    #[serde(default)]
    pub(crate) c2_c3: rules::C2C3Rules,
    #[serde(default)]
    pub(crate) stage_clear_maps: Vec<crate::f3_stage_progression::StageClearMap>,
    pub title: String,
    #[serde(default)]
    pub map_profile: Option<crate::FixturePin>,
    #[serde(default)]
    pub(crate) map_choices: Vec<crate::map_profile::ChoiceConfig>,
    /// Internal map group allowlist and Free/Manner overrides. Only the
    /// separate F2 runtime override admits operator commands.
    #[serde(default)]
    pub(crate) f2_modes: Option<room_modes::Config>,
    pub packets: HashMap<String, LobbyPacketPin>,
    #[serde(default)]
    pub(crate) slot_allocation: rules::SlotAllocation,
    #[serde(default)]
    pub terrain: Option<crate::terrain::Config>,
    #[serde(default)]
    pub battle: Option<BattleConfig>,
    /// Opt-in measured CP201 capacity1/2/1/1, power1, design fuse6 seconds.
    #[serde(default)]
    pub four_owner_bombs: bool,
    #[serde(default)]
    pub four_life_reports: bool,
    #[serde(default)]
    pub four_results: bool,
    #[serde(default)]
    pub four_abort_room: bool,
    /// CP208–210 explicit fixed8 baseline; not four abort/items/terrain.
    #[serde(default)]
    pub eight_battle: bool,
    /// Explicit CP213 fixed operator teams, only with eight_battle.
    #[serde(default)]
    pub eight_team_layout: Option<crate::room::EightTeamLayout>,
    /// Opt-in ninth diagnostic lobby actor for the full-room negative consumer.
    #[serde(default)]
    pub ninth_admission_probe: bool,
    /// Optional diagnostic co-op room mode projected into 86/87/121 replies.
    #[serde(default)]
    pub(crate) diagnostic_coop_room_mode: Option<u8>,
    /// Opt-in player-round start with all players on Team 0.
    #[serde(default)]
    pub allow_coop_single_team_start: bool,
    /// Opt-in F3 MonHost authority emission and bounded MonAction observations.
    #[serde(default)]
    pub emit_f3_monhost_132: bool,
    /// Opt-in r8 F3 spawn and delegation probe.
    #[serde(default)]
    pub(crate) emit_f3_spawn_203_204: bool,
    /// Opt in to the player-round F2 probe on supported map profiles.
    #[serde(default)]
    pub enable_f2_special_mode_authority: bool,
}
impl Config {
    fn load_room_modes(&self) -> io::Result<Option<F2Modes>> {
        let policy = self
            .f2_modes
            .as_ref()
            .map(room_modes::Policy::load)
            .transpose()?
            .flatten();
        if policy.is_none() && self.diagnostic_coop_room_mode.is_none() {
            return Ok(None);
        }
        Ok(Some(F2Modes {
            policy: policy.map(Arc::new),
            installed: None,
            diagnostic_coop_room_mode: self.diagnostic_coop_room_mode,
        }))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BattleConfig {
    pub mode: String,
    pub packets: HashMap<String, LobbyPacketPin>,
}
/// Operator-selected measured roster profile; no character/team UI protocol.
#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ManagedRoundMode {
    #[default]
    Duel,
    Teams,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManagedRoundConfig {
    #[serde(default)]
    pub mode: ManagedRoundMode,
    #[serde(default = "duel_teams")]
    pub teams: Vec<u8>,
    #[serde(default)]
    pub battle: Option<BattleConfig>,
    pub initial_bomb_capacity: Vec<usize>,
}
fn duel_teams() -> Vec<u8> {
    vec![0, 1]
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerRoundConfig {
    pub characters: Vec<u16>,
    #[serde(default)]
    pub(crate) pack_stats: Option<std::collections::BTreeMap<u16, crate::characters::Stats>>,
}
pub(crate) struct ManagedRound {
    characters: Option<crate::characters::Catalog>,
    bodies: HashMap<Template, Vec<u8>>,
    initial_bomb_capacity: Vec<usize>,
    rules: RoomRules,
    limits: rules::ReportLimits,
}
pub(crate) fn load_managed_round(
    cfg: &ManagedRoundConfig,
    prototype: &Shared,
) -> io::Result<Arc<ManagedRound>> {
    let (start, rules, limits) = {
        let source = prototype
            .lock()
            .map_err(|_| err("room prototype unavailable"))?;
        if source.rules.endpoint != rules::EndpointPolicy::LegacyDirect
            || source.model.terrain.is_some()
        {
            return Err(err(
                "managed rounds require direct UDP and no terrain profile",
            ));
        }
        let count = cfg.teams.len();
        if count > source.model.capacity()
            || cfg.teams != source.model.fixed_teams()[..count]
            || cfg.initial_bomb_capacity != rules::default_bomb_capacity(count)
        {
            return Err(err("unsupported managed roster/team/slot limits"));
        }
        let (result, departure, bomb, life, teams) = match cfg.mode {
            ManagedRoundMode::Duel if count == 2 && cfg.battle.is_some() => (
                ResultPolicy::Duel,
                DeparturePolicy::Forfeit,
                rules::BombPolicy::Basic,
                rules::LifePolicy::DuelReports,
                TeamPolicy::Any,
            ),
            ManagedRoundMode::Teams if matches!(count, 4 | 8) && cfg.battle.is_none() => (
                ResultPolicy::Teams,
                DeparturePolicy::FenceActive,
                rules::BombPolicy::OwnerReports,
                rules::LifePolicy::TeamReports,
                TeamPolicy::BalancedManner,
            ),
            _ => {
                return Err(err(
                    "unsupported managed round mode/count/battle combination",
                ));
            }
        };
        let rules = RoomRules {
            roster: rules::RoundRoster::Contiguous(count),
            result,
            departure,
            bomb,
            life,
            teams,
            slot_allocation: rules::SlotAllocation::FirstVacant,
            endpoint: rules::EndpointPolicy::LegacyDirect,
            ninth_admission_probe: false,
            life_actions: crate::life_actions::Policy::Disabled,
            item_policy: pickups::Policy::Disabled,
            player_choices: false,
            allow_class_c_characters: false,
            allow_f1e_dynamic_scripts: false,
            c2_c3: source.rules.c2_c3,
            map_bomb_cancellation: false,
        };
        (
            wire::start121_roster(source.body(Template::Start121), &cfg.teams)?,
            rules,
            rules::ReportLimits::measured(count)?,
        )
    }; // All disk reads/fixture decode happen after releasing the prototype lock.
    let mut bodies = HashMap::from([(Template::Start121, start)]);
    if let Some(battle) = &cfg.battle {
        if battle.mode != "post_blast_untrapped_drained" || battle.packets.len() != 4 {
            return Err(err("unsupported managed Battle profile"));
        }
        for (alias, key, size) in [
            ("rank", Template::SlotOneWins175, 302),
            ("rank_Awin", Template::SlotZeroWins175, 302),
            ("rank_all_dead", Template::AllDead175, 302),
            ("return", Template::Return180, 3),
        ] {
            let pin = battle
                .packets
                .get(alias)
                .ok_or_else(|| err("missing managed Battle fixture"))?;
            let raw = pin.fixture.load()?;
            let decoded = decode(
                &raw,
                pin.sequence
                    .ok_or_else(|| err("missing managed fixture sequence"))?,
            )
            .map_err(io::Error::other)?;
            if pin.opcode != key.opcode()
                || decoded.opcode != key.opcode()
                || decoded.payload.len() != size
                || !wire::header_matches(&raw[..37])
            {
                return Err(err(
                    "unsupported managed Battle fixture opcode/shape/header",
                ));
            }
            if key == Template::Return180 {
                wire::selector_reply(&decoded.payload, 180, 0)?;
            }
            bodies.insert(key, decoded.payload);
        }
    }
    Ok(Arc::new(ManagedRound {
        characters: None,
        bodies,
        initial_bomb_capacity: cfg.initial_bomb_capacity.clone(),
        rules,
        limits,
    }))
}

/// Player round with measured built-in profiles or the scoped F1 pack catalog.
/// Native arbitrary roster and active-departure acceptance remains separate.
pub(crate) fn load_player_round(
    cfg: &PlayerRoundConfig,
    prototype: &Shared,
) -> io::Result<Arc<ManagedRound>> {
    let source = prototype
        .lock()
        .map_err(|_| err("room prototype unavailable"))?;
    let allow_class_c_characters = source.rules.allow_class_c_characters;
    let characters = crate::characters::Catalog::player_round(
        &cfg.characters,
        cfg.pack_stats.as_ref(),
        allow_class_c_characters,
    )?;
    if !matches!(
        source.rules.endpoint,
        rules::EndpointPolicy::LegacyDirect | rules::EndpointPolicy::AuthenticatedRelay
    ) || (source.model.terrain.is_some() && !source.rules.item_policy.enabled())
    {
        return Err(err(
            "player rounds require direct UDP and no terrain profile",
        ));
    }
    if characters.maximum_power() > 10
        && (source.model.terrain.is_some()
            || source
                .maps
                .as_ref()
                .is_some_and(|maps| maps.choices.iter().any(|choice| choice.terrain.is_some())))
    {
        return Err(err("power 11 exceeds the measured terrain scope"));
    }
    // Keep the measured source map/outer branch. Rows will be generated from
    // current choices rather than selected by slot in the retained fixture.
    let start = wire::start121_duel(source.body(Template::Start121))?;
    Ok(Arc::new(ManagedRound {
        characters: Some(characters),
        bodies: HashMap::from([(Template::Start121, start)]),
        initial_bomb_capacity: Vec::new(),
        rules: RoomRules {
            roster: rules::RoundRoster::Players,
            result: ResultPolicy::Players,
            // Experimental native consumer; enabled only by player_round.
            departure: DeparturePolicy::ContinuePlayers,
            bomb: rules::BombPolicy::OwnerReports,
            life: rules::LifePolicy::TeamReports,
            teams: if source.rules.c2_c3.free_multi_team {
                TeamPolicy::FreeMultiTeam
            } else {
                TeamPolicy::BalancedManner
            },
            c2_c3: source.rules.c2_c3,
            slot_allocation: rules::SlotAllocation::FirstVacant,
            endpoint: source.rules.endpoint,
            player_choices: true,
            allow_class_c_characters,
            allow_f1e_dynamic_scripts: source.rules.allow_f1e_dynamic_scripts,
            ninth_admission_probe: false,
            life_actions: source.rules.life_actions,
            item_policy: source.rules.item_policy,
            map_bomb_cancellation: source.rules.map_bomb_cancellation,
        },
        limits: rules::ReportLimits {
            power: Vec::new(),
            opaque167: rules::ReportLimits::PLAYER_OPAQUE167,
        },
    }))
}

pub type Shared = Arc<Mutex<Runtime>>;
pub(crate) fn install_journal(
    shared: &Shared,
    owner: crate::match_journal::Owner,
) -> io::Result<()> {
    let mut runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    if runtime.journal.is_some()
        || !runtime.channels.is_empty()
        || runtime.rules.result != ResultPolicy::Players
        || runtime.public_key.is_none()
    {
        return Err(err("journal requires pristine managed player room"));
    }
    runtime.journal = Some(owner);
    Ok(())
}
pub(crate) fn health(shared: &Shared) -> io::Result<(&'static str, Option<u64>)> {
    let runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    Ok(match runtime.model.phase {
        Phase::Idle => ("idle", None),
        Phase::Loading { round, .. } => ("loading", Some(round)),
        Phase::Armed { round } => ("active", Some(round)),
        Phase::Ending { round, .. } => ("ending", Some(round)),
    })
}
pub(crate) fn admin_room_snapshot(
    shared: &Shared,
) -> io::Result<(usize, &'static str, Option<u64>, String)> {
    let runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    let (phase, round) = match runtime.model.phase {
        Phase::Idle => ("idle", None),
        Phase::Loading { round, .. } => ("loading", Some(round)),
        Phase::Armed { round } => ("active", Some(round)),
        Phase::Ending { round, .. } => ("ending", Some(round)),
    };
    let title = wire::text949x::decode(&runtime.title)
        .unwrap_or_else(|_| String::from_utf8_lossy(&runtime.title).into_owned());
    Ok((runtime.model.members.len(), phase, round, title))
}

pub(crate) fn bot_room_snapshot(
    key: crate::room_registry::RoomKey,
    shared: &Shared,
) -> io::Result<crate::bot_ai::BotRoomSnapshot> {
    let runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    let max_add = runtime
        .admission_capacity()
        .saturating_sub(runtime.model.members.len());
    let available_slots = (0..runtime.model.capacity())
        .filter(|&slot| runtime.model.slot_available(slot as u8))
        .count();
    let open_slots = max_add.min(available_slots);
    let mut member_teams: Vec<(u8, u32, u8)> = runtime
        .model
        .members
        .values()
        .map(|m| (m.slot, m.key.identity, m.team))
        .collect();
    member_teams.sort_by_key(|&(slot, _, _)| slot);
    let admitted_characters = runtime
        .managed_round
        .as_ref()
        .and_then(|mr| mr.characters.as_ref())
        .map(|catalog| catalog.keys())
        .unwrap_or_else(|| vec![0, 1]);
    let existing_characters: Vec<u16> = runtime
        .model
        .members
        .values()
        .filter_map(|m| m.character)
        .collect();
    let host_display_name = runtime
        .model
        .host
        .and_then(|hid| runtime.channels.get(&hid))
        .and_then(|ch| ch.relay_authority.as_ref())
        .map(|auth| auth.player().display_name.clone());
    let room_title = wire::text949x::decode(&runtime.title)
        .unwrap_or_else(|_| String::from_utf8_lossy(&runtime.title).into_owned());
    Ok(crate::bot_ai::BotRoomSnapshot {
        key,
        in_waiting_room: runtime.model.phase == Phase::Idle,
        host_identity: runtime.model.host,
        open_slots,
        password: runtime.model.waiting.password.clone(),
        team_mode: runtime.selector == wire::RoomTeamSelector::Manner,
        coop_single_team: runtime
            .wire_room_mode()
            .is_some_and(wire::is_coop_diagnostic_room_mode),
        player_choices: runtime.rules.player_choices,
        member_teams,
        admitted_characters,
        existing_characters,
        host_display_name,
        room_title,
    })
}

pub(crate) fn bot_member_is_setup(shared: &Shared, wire_id: u32) -> bool {
    let Ok(runtime) = shared.lock() else {
        return false;
    };
    runtime.model.members.get(&wire_id).is_some_and(|m| m.setup)
}

pub(crate) fn bot_room_host_is_setup(shared: &Shared) -> bool {
    let Ok(runtime) = shared.lock() else {
        return false;
    };
    runtime
        .model
        .host
        .and_then(|host_id| runtime.model.members.get(&host_id))
        .is_some_and(|m| m.setup)
}

pub(crate) fn bot_member_needs_ready(shared: &Shared, wire_id: u32) -> bool {
    let Ok(runtime) = shared.lock() else {
        return false;
    };
    runtime.model.phase == Phase::Idle
        && runtime.model.host != Some(wire_id)
        && runtime
            .model
            .members
            .get(&wire_id)
            .is_some_and(|m| m.setup && !m.ready)
}

pub(crate) fn bot_host_ready_to_autostart(
    shared: &Shared,
    host_wire_id: u32,
    min_members: usize,
) -> bool {
    let Ok(runtime) = shared.lock() else {
        return false;
    };
    runtime.model.phase == Phase::Idle
        && runtime.model.host == Some(host_wire_id)
        && runtime.model.members.len() >= min_members.max(2)
        && runtime
            .model
            .members
            .values()
            .all(|m| m.setup && (runtime.model.host == Some(m.key.identity) || m.ready))
}

pub(crate) fn bot_round_map_snapshot(
    shared: &Shared,
    character_key: u16,
) -> io::Result<crate::bot_ai::BotRoomMapSnapshot> {
    let runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    let (width, height, kinds, hits, ray_barriers, ray_ports, disable_bombs) =
        if let Some(terrain) = runtime.model.terrain.as_ref() {
            terrain.bot_seed_snapshot()
        } else {
            let (w, h) = crate::terrain::STANDARD_SIZE;
            let len = usize::from(w) * usize::from(h);
            (
                w,
                h,
                vec![0; len],
                vec![0; len],
                vec![0; len],
                vec![0b1111; len],
                false,
            )
        };
    let spawns = runtime
        .maps
        .as_ref()
        .and_then(|m| m.choices.get(runtime.selected_map))
        .map(|choice| choice.spawns.clone())
        .unwrap_or_else(|| {
            let max_x = width.saturating_sub(1);
            let max_y = height.saturating_sub(1);
            vec![
                [0, 0],
                [max_x, max_y],
                [max_x, 0],
                [0, max_y],
                [max_x / 2, 0],
                [max_x / 2, max_y],
                [0, max_y / 2],
                [max_x, max_y / 2],
            ]
        });
    let stats = runtime
        .managed_round
        .as_ref()
        .and_then(|mr| mr.characters.as_ref())
        .and_then(|catalog| catalog.get(character_key).ok())
        .map(|s| crate::bot_ai::brain::BotStats {
            capacity: s.capacity,
            max_capacity: s.maximum_capacity,
            power: s.power,
            max_power: s.maximum_power,
            speed: s.speed,
            max_speed: s.maximum_speed,
        })
        .unwrap_or_default();
    Ok(crate::bot_ai::BotRoomMapSnapshot {
        width,
        height,
        kinds,
        hits,
        ray_barriers,
        ray_ports,
        disable_bombs,
        spawns,
        stats,
        needle_supported: runtime.rules.life_actions.needle(),
        rescue_supported: runtime.rules.life_actions.rescue(),
        shield_supported: runtime.rules.item_policy.f1b_remote_sensor(),
    })
}
pub(crate) fn broadcast_system_notice(
    shared: &Shared,
    body: &[u8],
    skip_connection: Option<u64>,
) -> io::Result<usize> {
    let r = shared.lock().map_err(|_| err("room unavailable"))?;
    let reply = packet(28, body.to_vec());
    let mut sent = 0usize;
    for recipient in
        Runtime::transport_representatives(r.model.members.values().filter(|member| member.setup))
    {
        if skip_connection == Some(recipient.key.connection) {
            continue;
        }
        if let Some(channel) = r
            .channels
            .get(&recipient.key.identity)
            .filter(|c| c.connection == recipient.key.connection)
            && let Ok(permit) = channel.sender.clone().try_reserve_owned()
        {
            let mut batch = Runtime::member_batch(
                recipient.key,
                None,
                0,
                vec![("gm-notice28".into(), reply.clone())],
            );
            batch.origin = Some((r.scope.clone(), recipient.key.identity, channel.connection));
            batch.guard = Guard::Channel;
            permit.send(batch);
            sent += 1;
        }
    }
    Ok(sent)
}
pub(crate) fn cancel_journal(shared: &Shared) -> io::Result<()> {
    let mut runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    if let Some(journal) = &mut runtime.journal {
        journal.cancel(crate::accounts::MatchEndReason::ServerShutdown)?;
    }
    Ok(())
}
pub(crate) fn operator_close(shared: &Shared) -> io::Result<Option<crate::match_journal::Ticket>> {
    let mut runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    let ticket = if let Some(journal) = &mut runtime.journal {
        journal.cancel(crate::accounts::MatchEndReason::AdminClosed)?;
        journal.ticket()
    } else {
        None
    };
    if let Some(relay) = &mut runtime.relay {
        relay.invalidate();
    }
    if let Some(relay) = &mut runtime.authenticated {
        relay.invalidate();
    }
    // Dropping the senders also invalidates queued room batches on transports
    // with an outstanding Session; no further packet owns this old room.
    runtime.channels.clear();
    Ok(ticket)
}
pub(crate) fn install_authenticated(
    shared: &Shared,
    owner: crate::authenticated_room_relay::Owner,
) -> io::Result<()> {
    let mut runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    if runtime.rules.endpoint != rules::EndpointPolicy::AuthenticatedRelay
        || !runtime.channels.is_empty()
        || runtime.authenticated.is_some()
        || runtime.relay.is_some()
    {
        return Err(err("authenticated relay requires an empty opt-in room"));
    }
    runtime.authenticated = Some(owner);
    Ok(())
}
pub(crate) fn install_relay(shared: &Shared, owner: crate::room_relay::Owner) -> io::Result<()> {
    let mut runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    if runtime.rules.endpoint != rules::EndpointPolicy::Relay
        || !runtime.channels.is_empty()
        || runtime.relay.is_some()
    {
        return Err(err("relay install requires an empty opt-in room"));
    }
    runtime.relay = Some(owner);
    Ok(())
}
struct Channel {
    connection: u64,
    sender: mpsc::Sender<Batch>,
    endpoint: u32,
    relay_authority: Option<crate::account_bridge::RelayAuthority>,
}
#[derive(Clone)]
pub enum Guard {
    Channel,
    StageClear {
        member: Membership,
        round: u64,
        index: usize,
    },
    RoomChat {
        recipient: Membership,
        source: Membership,
        round: u64,
        in_battle: bool,
    },
    Departure {
        recipient: Membership,
        source: Membership,
        round: u64,
    },
    Bomb {
        member: Membership,
        ticket: bombs::Ticket,
    },
    ScriptBomb {
        member: Membership,
        round: u64,
    },
    Member(Membership, Option<u64>),
    Outcome(Membership, u64),
    Life {
        recipient: Membership,
        source: Membership,
        round: u64,
        clear21: Option<(String, Instant)>,
    },
    Lobby {
        identity: u32,
        connection: u64,
        visit: u64,
    },
}
pub struct Batch {
    needle_credit_complete: Option<(Membership, u64, String, Membership)>,
    action_complete: Option<(Membership, u64, String, Membership)>,
    map_revision: Option<u64>,
    pub(crate) journal: Option<crate::match_journal::Ticket>,
    origin: Option<(Arc<()>, u32, u64)>,
    pub guard: Guard,
    pub due: Instant,
    pub packets: Vec<(String, Reply)>,
    pub setup: Option<Membership>,
    setup_partner: Option<Membership>,
    pub subject: Option<Membership>,
    pub bomb_complete: Option<(bombs::Ticket, Membership)>,
    bomb_partner: Option<Membership>,
    pub life_complete: Option<(Membership, u64, String, Membership)>,
    pub outcome_complete: Option<(Membership, u64)>,
    outcome_partner: Option<Membership>,
    pub abort_return_complete: Option<(Membership, u64)>,
    pub departure_complete: Option<(Membership, Membership, u64)>,
}
pub(crate) struct CustomMapRoomSelection<'a> {
    pub code: u16,
    pub table_index: u32,
    pub width: u16,
    pub height: u16,
    pub spawn_count: usize,
    pub block_cells: &'a [(u8, u8)],
    pub broadcast_117: bool,
}

pub struct Runtime {
    maps: Option<Arc<crate::map_profile::Catalog>>,
    f2_modes: Option<F2Modes>,
    selected_map: usize,
    map_revision: u64,
    journal: Option<crate::match_journal::Owner>,
    match_items: Option<crate::account_serving::MatchItems>,
    public_key: Option<crate::room_registry::RoomKey>,
    managed_round: Option<Arc<ManagedRound>>,
    #[cfg(not(test))]
    allow_coop_single_team_start: bool,
    #[cfg(not(test))]
    emit_f3_monhost_132: bool,
    #[cfg(not(test))]
    emit_f3_spawn_203_204: bool,
    relay: Option<crate::room_relay::Owner>,
    authenticated: Option<crate::authenticated_room_relay::Owner>,
    scope: Arc<()>,
    model: Room,
    players: HashMap<PlayerId, Reply>,
    bodies: HashMap<Template, Vec<u8>>,
    channels: HashMap<u32, Channel>,
    last_visits: HashMap<u32, u64>,
    requested: HashSet<Membership>,
    rostered: HashSet<(Membership, Membership)>,
    title: Vec<u8>,
    selector: wire::RoomTeamSelector,
    ready: Reply,
    ips: HashMap<u32, u32>,
    ports: HashMap<Membership, u16>,
    floor_catalog: pickups::Catalog,
    rules: RoomRules,
    abort: Option<FourAbort>,
}

struct F2Modes {
    policy: Option<Arc<room_modes::Policy>>,
    installed: Option<room_modes::adapter::RoomMode>,
    diagnostic_coop_room_mode: Option<u8>,
}
/// Single-loss CP205 diagnostic lifecycle; preserved through final cleanup.
/// A second loss during recovery fails closed, rather than claiming recovery.
type AbortTransition = (Room, FourAbort, Vec<(u32, Batch)>);

struct FourAbort {
    round: u64,
    departed: Member,
    returned: HashSet<Membership>,
    setups: HashSet<Membership>,
    refresh_queued: bool,
    completed: bool,
}
#[derive(serde::Serialize)]
pub struct BombObservation {
    pub accepted: bool,
    pub id: Option<u16>,
    pub reason: &'static str,
}
#[derive(serde::Serialize)]
pub(crate) struct CharacterStatsObservation {
    round: u64,
    slot: u8,
    character: u16,
    stats: crate::characters::Stats,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct F3MonhostObservation {
    pub opcode: u32,
    pub payload_len: usize,
    pub frame: usize,
}
#[derive(Default)]
pub struct Observation {
    pub(crate) character_stats: Vec<CharacterStatsObservation>,
    pub dropped_after_abort: bool,
    pub start_rejection: Option<&'static str>,
    pub map_rejection: Option<&'static str>,
    pub character_rejection: Option<&'static str>,
    pub admission_rejection: Option<&'static str>,
    pub pickup: Option<pickups::Decision>,
    pub bomb: Option<BombObservation>,
    pub terrain_notice: Option<&'static str>,
    pub life: Option<crate::life::Decision>,
    #[allow(dead_code)]
    pub f3_monhost: Option<F3MonhostObservation>,
    pub(crate) hc_lucci_reward: u64,
    pub(crate) selected_map_info: Option<(u16, String)>,
}
pub struct Session {
    shared: Shared,
    pub inbox: mpsc::Receiver<Batch>,
    identity: u32,
    connection: u64,
    last_table238_sent: std::sync::Mutex<Option<Instant>>,
}
fn err(s: &str) -> io::Error {
    io::Error::other(s.to_owned())
}
const F3_MONHOST_MAX_PAYLOAD: usize = 4096;

fn is_f3_probe_opcode(opcode: u32) -> bool {
    matches!(opcode, 129 | 130 | 132 | 180 | 186..=188 | 199 | 203..=205 | 306)
}

fn f3_monhost_132() -> io::Result<Reply> {
    use kr_wire::kr00967::f3_pve::{MonActionStep132Candidate, MonActionStep132Payload};

    let body = MonActionStep132Candidate {
        session_or_owner: 0,
        object_id: 1,
        payload: MonActionStep132Payload::Kind1(0),
    }
    .encode()
    .map_err(io::Error::other)?;
    Ok(packet(132, body))
}

fn is_f3_pve_map(map: Option<(u16, &[u8])>) -> bool {
    let Some((_, name)) = map else {
        return false;
    };
    name.starts_with(b"Mon")
        || name.starts_with(b"Fm_Mon")
        || name.starts_with(b"Fm_AIBtl")
        || matches!(name, b"PopcadeB01" | b"PopcadeC01" | b"Zzolman01")
}

fn f3_spawn_selector_and_key(map: Option<(u16, &[u8])>) -> (i16, u32) {
    match map {
        // p373: 0x1165A10 selector 26 = minigolem (0xF389A0); MonGolem01 class=1 in FxMap.
        Some((501, b"MonGolem01")) => (26, 1),
        // p457: 0x4355D0/0x1165A10 selector 3 = bossmon1; MonWarsBBR class=1 in FxMap.
        Some((774, b"MonWarsBBR")) => (3, 1),
        // p373: 0x1165A10 selector 33 = zzolman (0xF40D30); PopcadeB01/Zzolman01 class=201.
        Some((910, b"PopcadeB01")) | Some((1146, b"Zzolman01")) => (33, 201),
        // Default CGONpcBasicMon fallback for synthetic unit tests / unpinned maps.
        _ => (4, 201),
    }
}

fn f3_spawn_pos_and_boss_hp(map: Option<(u16, &[u8])>) -> ((i16, i16), Option<u8>) {
    match map {
        Some((774, b"MonWarsBBR")) => ((6, 6), Some(crate::room::WARS_HP)),

        Some((_, name)) if name.starts_with(b"Fm_AIBtl") => ((4, 4), Some(2)),
        _ => ((4, 4), None),
    }
}

// These objects already exist on the client. Assign AI to the host, never
// spawn an extra object on top of the map (also applies after StageClear).
fn map_monsters(
    room: &mut Room,
    map: Option<(u16, &[u8])>,
    host: u8,
) -> io::Result<Option<Vec<Reply>>> {
    use crate::room::{GOLEM_COUNT, MonsterObjective, WARS_HP};
    if !room.coop_single_team_round_active() {
        return Ok(None);
    }
    let count = match map {
        Some((501, b"MonGolem01")) => {
            room.set_f3_boss_hp(None);
            room.monsters = Some(MonsterObjective::Golems { defeated: 0 });
            GOLEM_COUNT
        }
        Some((774, b"MonWarsBBR")) => {
            room.set_f3_boss_hp(Some(WARS_HP));
            room.monsters = Some(MonsterObjective::Wars);
            1
        }
        _ => return Ok(None),
    };
    (0..count)
        .map(|id| f3_delegate_only_204(id, host))
        .collect::<io::Result<Vec<_>>>()
        .map(Some)
}

fn f3_delegate_only_204(object_id: u16, owner_slot: u8) -> io::Result<Reply> {
    use wire::f3_monaction::MonActionDelegationCandidate;

    let body = MonActionDelegationCandidate::encode_for_object_id(object_id, owner_slot)
        .map_err(io::Error::other)?;
    Ok(packet(MonActionDelegationCandidate::OPCODE, body))
}

fn f3_spawn_203_204_at(
    class_selector: i16,
    def_key: u32,
    pos_x: i16,
    pos_y: i16,
) -> io::Result<[Reply; 2]> {
    use wire::f3_monaction::{MonActionDelegationCandidate, SpawnMonsterCandidate};

    let mut raw = [0u8; 28];
    raw[0..2].copy_from_slice(&pos_x.to_le_bytes());
    raw[2..4].copy_from_slice(&pos_y.to_le_bytes());
    raw[20..24].copy_from_slice(&def_key.to_le_bytes());

    let spawn = SpawnMonsterCandidate::new(0, 1, 0, class_selector, raw);
    let delegation = MonActionDelegationCandidate::new(MonActionDelegationCandidate::OPCODE, 1, 0)
        .map_err(io::Error::other)?;
    Ok([
        packet(
            SpawnMonsterCandidate::OPCODE,
            spawn.encode().map_err(io::Error::other)?,
        ),
        packet(
            delegation.opcode,
            delegation.encode().map_err(io::Error::other)?,
        ),
    ])
}

fn legacy_player_alias(id: u32) -> io::Result<&'static str> {
    match id {
        1 => Ok("player_A"),
        2 => Ok("player_B"),
        3 => Ok("player_C"),
        4 => Ok("player_D"),
        5 => Ok("player_E"),
        6 => Ok("player_F"),
        7 => Ok("player_G"),
        8 => Ok("player_H"),
        _ => Err(err("unsupported diagnostic player identity")),
    }
}
pub fn load(
    cfg: &Config,
    actors: &HashMap<PlayerId, ActorProfile>,
    managed_template: bool,
) -> io::Result<Shared> {
    cfg.c2_c3.validate()?;
    if cfg
        .diagnostic_coop_room_mode
        .is_some_and(|mode| !wire::is_coop_diagnostic_room_mode(mode))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unsupported diagnostic coop room mode",
        ));
    }
    if cfg.emit_f3_monhost_132 && !cfg.allow_coop_single_team_start {
        return Err(err(
            "emit_f3_monhost_132 requires allow_coop_single_team_start",
        ));
    }
    if cfg.emit_f3_spawn_203_204 && !cfg.allow_coop_single_team_start {
        return Err(err(
            "emit_f3_spawn_203_204 requires allow_coop_single_team_start",
        ));
    }
    let f2_modes = cfg.load_room_modes()?;
    if cfg.title.is_empty()
        || cfg.title.len() > 32
        || !cfg.title.bytes().all(|b| (32..=126).contains(&b))
    {
        return Err(err("fixed room title must be bounded ASCII"));
    }
    let actor_count = actors.len();
    let (rules, count) = RoomRules::from_config(cfg, actor_count)?;
    if !(2..=8).contains(&count)
        || actors
            .values()
            .any(|a| a.identity == 0 || a.identity as usize > actor_count)
    {
        return Err(err("unsupported diagnostic roster"));
    }
    // Four profile first covers startup/room/loading. Reject unported terrain and
    // result policies before binding rather than silently selecting two-player ranks.
    if matches!(count, 4 | 8)
        && (cfg.battle.is_some() || (cfg.terrain.is_some() && !rules.item_policy.enabled()))
    {
        return Err(err("four-player Battle/terrain policy not ported"));
    }
    let map_profile = cfg
        .map_profile
        .as_ref()
        .map(crate::map_profile::Profile::load)
        .transpose()?;
    let legacy_size = |size| if map_profile.is_some() { 0 } else { size };
    let mut expected = vec![
        ("create", 86, 11),
        ("join", 87, 7),
        ("listing", 91, 0),
        ("table", 238, legacy_size(72)),
        ("map", 117, 8),
        ("floor", 582, legacy_size(46)),
        ("start", 121, legacy_size(129 + 26 * (count - 2))),
        ("go", 197, 14),
        ("play", 196, 7),
        ("peer", 153, 61 + 18 * count),
    ];
    for actor in actors.values() {
        if cfg.ninth_admission_probe && actor.identity == 9 {
            continue;
        }
        expected.push((
            legacy_player_alias(actor.identity)?,
            106,
            190 + 2 * actor.name.len(),
        ));
    }
    if cfg.packets.len() != expected.len() {
        return Err(err("fixed room packet set mismatch"));
    }
    let mut packets = HashMap::new();
    for (alias, opcode, size) in expected {
        let pin = cfg
            .packets
            .get(alias)
            .ok_or_else(|| err("missing room packet"))?;
        let raw = pin.fixture.load()?;
        let packet = decode(
            &raw,
            pin.sequence
                .ok_or_else(|| err("room requires captured frame sequence"))?,
        )
        .map_err(io::Error::other)?;
        if pin.opcode != opcode
            || packet.opcode != opcode
            || (size != 0 && packet.payload.len() != size)
        {
            return Err(err("room opcode/size mismatch"));
        }
        if opcode != 106 && !wire::header_matches(&raw[..37]) {
            return Err(err("unsupported room header profile"));
        }
        packets.insert(
            alias.to_owned(),
            Reply {
                header: raw[..37].try_into().expect("decoded header"),
                opcode,
                payload: packet.payload,
            },
        );
    }
    if let Some(profile) = &map_profile
        && cfg.map_choices.is_empty()
    {
        profile.validate(count, &packets, actors)?;
    }
    let maps = if cfg.map_choices.is_empty() {
        None
    } else {
        if map_profile.is_none()
            || (cfg.terrain.is_some() && cfg.terrain != cfg.map_choices[0].terrain)
            || cfg.map_profile.as_ref().is_none_or(|pin| {
                pin.sha256 != cfg.map_choices[0].map_profile.sha256
                    || pin.bytes != cfg.map_choices[0].map_profile.bytes
            })
        {
            return Err(err(
                "map choices require matching pack profile and initial terrain",
            ));
        }
        Some(Arc::new(crate::map_profile::Catalog::load(
            &cfg.map_choices,
            count,
            &packets,
            actors,
            cfg.life_actions.needle(),
            cfg.item_policy,
            managed_template,
        )?))
    };
    if packets["listing"].payload.len() < 16
        || read_uint(&packets["listing"].payload[..2], Width::U16).map_err(io::Error::other)? != 1
    {
        return Err(err("expected measured single room listing"));
    }
    if wire::listing91_title(&packets["listing"].payload)? != cfg.title.as_bytes() {
        return Err(err("fixed listing title mismatch"));
    }
    // Normalize the old per-player fixture interface once. Runtime projections
    // come from one template; a changed opaque field must fail before bind.
    let template_reply = packets[legacy_player_alias(1)?].clone();
    let template = crate::player_template::PlayerTemplate::parse(&template_reply.payload)?;
    if !wire::header_matches(&template_reply.header) {
        return Err(err("unsupported room header profile"));
    }
    let mut players = HashMap::new();
    for actor in actors.values() {
        if cfg.ninth_admission_probe && actor.identity == 9 {
            continue;
        }
        let captured = &packets[legacy_player_alias(actor.identity)?];
        let mut body = template.project(actor.identity, &actor.name)?;
        let slot = (actor.identity - 1) as u8;
        body = wire::player106_state(&body, slot, slot % 2, false, actor.identity == 1)?;
        let mut template_header = template_reply.header;
        let mut captured_header = captured.header;
        // The codec recomputes length for the shorter measured name5 profile.
        template_header[13..17].fill(0);
        captured_header[13..17].fill(0);
        if body != captured.payload || template_header != captured_header {
            return Err(err("room player common-template mismatch"));
        }
        players.insert(
            actor.identity,
            Reply {
                header: template_reply.header,
                opcode: 106,
                payload: body,
            },
        );
    }
    let mut ready = actors
        .values()
        .next()
        .ok_or_else(|| err("missing actors"))?
        .packets["ready"]
        .clone();
    if !wire::header_matches(&ready.header) {
        return Err(err("unsupported room header profile"));
    }
    ready.header = wire::HEADER;
    let packets_floor_body = packets["floor"].payload.clone();
    let terrain = cfg
        .terrain
        .as_ref()
        .map(|spec| {
            let map = cfg.packets["map"].fixture.load()?;
            let start = cfg.packets["start"].fixture.load()?;
            if rules.item_policy.enabled() {
                spec.validate_measured(&map, &start, 9)
            } else {
                spec.validate(&map, &start)
            }
        })
        .transpose()?;
    if let Some(battle) = &cfg.battle {
        if battle.mode != "post_blast_untrapped_drained" || battle.packets.len() != 4 {
            return Err(err("unsupported Battle profile"));
        }
        for (alias, op, size) in [
            ("rank", 175, 302),
            ("rank_Awin", 175, 302),
            ("rank_all_dead", 175, 302),
            ("return", 180, 3),
        ] {
            let pin = battle
                .packets
                .get(alias)
                .ok_or_else(|| err("missing Battle fixture"))?;
            let raw = pin.fixture.load()?;
            let packet = decode(
                &raw,
                pin.sequence
                    .ok_or_else(|| err("missing Battle fixture sequence"))?,
            )
            .map_err(io::Error::other)?;
            if pin.opcode != op || packet.opcode != op || packet.payload.len() != size {
                return Err(err("unsupported Battle fixture opcode/size"));
            }
            if !wire::header_matches(&raw[..37]) {
                return Err(err("unsupported room header profile"));
            }
            if op == 180 {
                wire::selector_reply(&packet.payload, 180, 0)?;
            }
            packets.insert(
                alias.into(),
                Reply {
                    header: raw[..37].try_into().expect("decoded header"),
                    opcode: op,
                    payload: packet.payload,
                },
            );
        }
    }
    let floor_terrain = match &maps {
        Some(catalog) => catalog.choices[0].terrain.as_ref(),
        None => terrain.as_ref(),
    };
    let floor_grid = floor_terrain.map_or(crate::terrain::STANDARD_SIZE, |t| t.grid_size());
    let floor_catalog = pickups::Catalog::from_floor_for_grid(&packets_floor_body, floor_grid)?;
    floor_catalog.validate_needle(rules.life_actions.needle())?;
    floor_catalog.validate_stat_policy(rules.item_policy)?;
    let mut model = Room::with_allocation(count, rules.slot_allocation)?;
    model.full_game_fast_timing = rules.c2_c3.utilities;
    model
        .bombs
        .set_fuse_ms(if rules.c2_c3.utilities { 2900 } else { 6000 });
    if let Some(layout) = cfg.eight_team_layout {
        model.set_eight_layout(layout)?;
    }
    if cfg.eight_battle {
        let start = packets.get_mut("start").expect("validated start");
        start.payload = wire::start121_teams(&start.payload, model.fixed_teams())?;
    }
    model.terrain = match &maps {
        Some(catalog) => catalog.choices[0].terrain.clone(),
        None => terrain,
    };
    if !cfg.stage_clear_maps.is_empty() {
        let catalog = maps
            .as_ref()
            .ok_or_else(|| err("StageClear requires a map catalog"))?;
        let mut seen = HashSet::new();
        if !cfg.emit_f3_spawn_203_204
            || !cfg.c2_c3.solo_start
            || !(2..=16).contains(&cfg.stage_clear_maps.len())
            || cfg.stage_clear_maps.iter().any(|stage| {
                stage.boss_hp == 0
                    || !seen.insert(stage.map_code)
                    || !catalog
                        .choices
                        .iter()
                        .any(|choice| choice.code == stage.map_code)
            })
        {
            return Err(err("invalid StageClear map sequence or boss authority"));
        }
        model.stage_maps = cfg.stage_clear_maps.clone().into();
    } else if cfg.emit_f3_spawn_203_204
        && cfg.c2_c3.solo_start
        && cfg.enable_f2_special_mode_authority
        && let Some(catalog) = maps.as_ref()
        && catalog.choices.len() >= 32
        && catalog.choices.iter().any(|c| c.code == 774)
        && catalog.choices.iter().any(|c| c.code == 501)
    {
        model.stage_maps = vec![
            crate::f3_stage_progression::StageClearMap {
                map_code: 774,
                boss_object_id: 0,
                boss_hp: crate::room::WARS_HP,
            },
            crate::f3_stage_progression::StageClearMap {
                map_code: 501,
                boss_object_id: 0,
                boss_hp: 1, // Per object; MonGolem01 uses its map roster.
            },
        ]
        .into();
    }
    model.set_allow_coop_single_team_start(cfg.allow_coop_single_team_start);
    model.set_emit_f3_monhost_132(cfg.emit_f3_monhost_132);
    model.set_emit_f3_spawn_203_204(cfg.emit_f3_spawn_203_204);
    model.set_enable_f2_special_mode_authority(cfg.enable_f2_special_mode_authority);
    Ok(Arc::new(Mutex::new(Runtime {
        maps,
        f2_modes,
        selected_map: 0,
        map_revision: 0,
        journal: None,
        match_items: None,
        public_key: None,
        managed_round: None,
        #[cfg(not(test))]
        allow_coop_single_team_start: cfg.allow_coop_single_team_start,
        #[cfg(not(test))]
        emit_f3_monhost_132: cfg.emit_f3_monhost_132,
        #[cfg(not(test))]
        emit_f3_spawn_203_204: cfg.emit_f3_spawn_203_204,
        relay: None,
        authenticated: None,
        scope: Arc::new(()),
        model,
        players,
        bodies: normalize_legacy(&packets),
        channels: HashMap::new(),
        last_visits: HashMap::new(),
        requested: HashSet::new(),
        rostered: HashSet::new(),
        title: cfg.title.as_bytes().to_vec(),
        selector: wire::RoomTeamSelector::Free,
        ready,
        ips: actors
            .values()
            .map(|a| (a.identity, u32::from(a.configured_peer)))
            .collect(),
        ports: HashMap::new(),
        floor_catalog,
        rules,
        abort: None,
    })))
}
/// Clone immutable, prevalidated inputs only. The prototype never serves a channel.
/// Managed selection currently exposes room setup, not dynamic Battle acceptance.
pub(crate) fn fork(
    prototype: &Shared,
    key: crate::room_registry::RoomKey,
    epochs: Arc<crate::round_epochs::RoundEpochs>,
    managed_round: Option<Arc<ManagedRound>>,
    player_choices: bool,
    capacity: Option<usize>,
) -> io::Result<Shared> {
    let source = prototype
        .lock()
        .map_err(|_| err("room prototype unavailable"))?;
    if !source.channels.is_empty()
        || !source.model.members.is_empty()
        || source.relay.is_some()
        || source.authenticated.is_some()
    {
        return Err(err("room prototype is not pristine"));
    }
    let mut model = source.model.clone();
    model.set_allocation(rules::SlotAllocation::FirstVacant)?;
    let mut rules = source.rules;
    rules.slot_allocation = rules::SlotAllocation::FirstVacant;
    if let Some(profile) = &managed_round {
        rules = profile.rules;
        model.round_roster = rules.roster;
    }
    if let Some(capacity) = capacity {
        model.set_admission_capacity(capacity)?;
    }
    model.set_round_epochs(epochs)?;
    rules.player_choices = player_choices;
    model.free_multi_team = rules.teams == TeamPolicy::FreeMultiTeam;
    model.full_game_fast_timing = rules.c2_c3.utilities;
    model
        .bombs
        .set_fuse_ms(if rules.c2_c3.utilities { 2900 } else { 6000 });
    model.validate_emit_f3_spawn_203_204()?;
    if model.allow_coop_single_team_start
        && !managed_round
            .as_ref()
            .is_some_and(|round| round.rules.roster == rules::RoundRoster::Players)
    {
        return Err(err("allow_coop_single_team_start requires player_round"));
    }
    if model.emit_f3_monhost_132
        && !managed_round
            .as_ref()
            .is_some_and(|round| round.rules.roster == rules::RoundRoster::Players)
    {
        return Err(err("emit_f3_monhost_132 requires player_round"));
    }
    model.validate_enable_f2_special_mode_authority()?;
    Ok(Arc::new(Mutex::new(Runtime {
        maps: source.maps.clone(),
        f2_modes: source.f2_modes.as_ref().map(|f2| F2Modes {
            policy: f2.policy.clone(),
            installed: None,
            diagnostic_coop_room_mode: f2.diagnostic_coop_room_mode,
        }),
        selected_map: 0,
        map_revision: 0,
        journal: None,
        match_items: None,
        public_key: Some(key),
        managed_round,
        #[cfg(not(test))]
        allow_coop_single_team_start: model.allow_coop_single_team_start,
        #[cfg(not(test))]
        emit_f3_monhost_132: model.emit_f3_monhost_132,
        #[cfg(not(test))]
        emit_f3_spawn_203_204: model.emit_f3_spawn_203_204(),
        relay: None,
        authenticated: None,
        scope: Arc::new(()),
        model,
        players: source.players.clone(),
        bodies: source.bodies.clone(),
        channels: HashMap::new(),
        last_visits: HashMap::new(),
        requested: HashSet::new(),
        rostered: HashSet::new(),
        title: source.title.clone(),
        selector: source.selector,
        ready: source.ready.clone(),
        ips: source.ips.clone(),
        ports: HashMap::new(),
        floor_catalog: source.floor_catalog.clone(),
        rules,
        abort: None,
    })))
}
pub(crate) fn validate_admission_capacity(
    prototype: &Shared,
    capacity: Option<usize>,
    round_size: Option<usize>,
    player_round: bool,
) -> io::Result<()> {
    let source = prototype.lock().map_err(|_| err("room unavailable"))?;
    let max_bound = if player_round {
        8
    } else {
        source.model.capacity()
    };
    let capacity = capacity.unwrap_or(source.model.capacity());
    if !(2..=max_bound).contains(&capacity) || round_size.is_some_and(|count| count > capacity) {
        return Err(err(
            "managed admission capacity outside measured prototype/round bounds",
        ));
    }
    Ok(())
}
pub(crate) fn preflight_create_mode(
    prototype: &Shared,
    team: wire::RoomTeamSelector,
) -> io::Result<Option<room_modes::adapter::RoomMode>> {
    let source = prototype
        .lock()
        .map_err(|_| err("room prototype unavailable"))?;
    source.check_create_mode(team)?;
    source
        .f2_modes
        .as_ref()
        .and_then(|f2| f2.policy.as_ref())
        .map(|policy| policy.room_mode(team))
        .transpose()
        .map(Option::flatten)
}

pub(crate) fn install_f2_mode(
    shared: &Shared,
    mode: room_modes::adapter::RoomMode,
) -> io::Result<()> {
    let mut room = shared.lock().map_err(|_| err("room unavailable"))?;
    if room.public_key.is_none()
        || room.managed_round.is_none()
        || !room.channels.is_empty()
        || room.journal.is_some()
    {
        return Err(err("F2 runtime requires a pristine managed gameplay room"));
    }
    let f2 = room
        .f2_modes
        .as_mut()
        .filter(|f2| f2.installed.is_none())
        .ok_or_else(|| err("F2 runtime requires an uninstalled room policy"))?;
    f2.installed = Some(mode);
    Ok(())
}

pub(crate) fn operator_f2(
    shared: &Shared,
    command: room_modes::adapter::Command,
) -> io::Result<room_modes::adapter::RoundView> {
    let mut room = shared.lock().map_err(|_| err("room unavailable"))?;
    if room.model.f2_special_mode().is_some() {
        let room_modes::adapter::Command::Apply {
            round,
            sequence,
            event:
                room_modes::adapter::Event::Objective {
                    winner: Some(winner),
                },
        } = command
        else {
            return Err(err(
                "F2 special probe requires an explicit operator winning team",
            ));
        };
        room.validate_f2_command_roster(round)?;
        let mut next = room.model.clone();
        let result = next.settle_f2_special_mode(round, sequence, winner, room.selector)?;
        let effects = room.outcome_batches(
            &next,
            round,
            packet(wire::f2_result175::RESULT175_OPCODE, result.rank175),
            packet(wire::f2_result175::RETURN180_OPCODE, result.return180),
        )?;
        let view =
            room_modes::adapter::RoundView::special_probe(round, winner, next.members.values());
        room.publish_outcome(
            next,
            effects,
            Some(crate::four_results::Outcome::Team(winner)),
        )?;
        return Ok(view);
    }
    let mut staged = room
        .f2_modes
        .as_ref()
        .and_then(|f2| f2.installed.clone())
        .ok_or_else(|| err("F2 runtime disabled for room"))?;
    let round = command.round();
    room.validate_f2_command_roster(round)?;
    let (view, replies) = staged.apply(command, room.model.members.values())?;
    let reserved = if replies.is_empty() {
        Vec::new()
    } else {
        let effects = Runtime::transport_representatives(room.model.members.values())
            .into_iter()
            .map(|peer| {
                (
                    peer.key.identity,
                    Runtime::member_batch(peer.key, Some(round), 0, replies.clone()),
                )
            });
        room.reserve_batches(effects)?
    };
    room.f2_modes
        .as_mut()
        .expect("installed F2 policy")
        .installed = Some(staged);
    for (permit, batch) in reserved {
        permit.send(batch);
    }
    Ok(view)
}
pub(crate) fn has_c2_utilities(shared: &Shared) -> bool {
    shared.lock().is_ok_and(|r| r.rules.c2_c3.utilities)
}
pub(crate) fn create_policy(shared: &Shared, request: &wire::Create81) -> io::Result<Option<u8>> {
    shared
        .lock()
        .map_err(|_| err("room unavailable"))?
        .requested_room_mode(request)
}

pub(crate) fn configure_selected_room(
    shared: &Shared,
    selected: Option<u8>,
    changes: tokio::sync::watch::Sender<u64>,
) -> io::Result<()> {
    let mut room = shared.lock().map_err(|_| err("room unavailable"))?;
    if room.rules.c2_c3.utilities {
        room.model.waiting.listing_changes = Some(changes);
    }
    let effective_solo_mode = match selected.or_else(|| room.configured_room_mode()) {
        Some(15) if room.maps.is_some() => Some(22),
        other => other,
    };
    if room.rules.c2_c3.solo_start
        && let Some(mode) = effective_solo_mode
        && room.rules.c2_c3.solo_for(mode)
    {
        let game_type = (mode == 15)
            .then_some(room.rules.c2_c3.tutorial_game_type)
            .flatten();
        room.model.set_solo_start_mode(mode, game_type)?;
    }
    room.model.waiting.mode = selected;
    if let Some(mode) = selected
        && wire::hidden_catch::is_hidden_catch_room_mode(mode)
    {
        room.model.hidden_catch = Some(HiddenCatchRoomState::new(mode, 1, 0));
        room.model.set_allow_coop_single_team_start(true);
        #[cfg(not(test))]
        {
            room.allow_coop_single_team_start = true;
        }
        let start_tpl = room
            .maps
            .as_ref()
            .and_then(|m| m.choices.first()?.bodies.get(&Template::Start121))
            .or_else(|| {
                room.managed_round
                    .as_ref()
                    .and_then(|p| p.bodies.get(&Template::Start121))
            })
            .or_else(|| room.bodies.get(&Template::Start121))
            .cloned();
        let play_tpl = room
            .maps
            .as_ref()
            .and_then(|m| m.choices.first()?.bodies.get(&Template::Play196))
            .or_else(|| room.bodies.get(&Template::Play196))
            .cloned();
        if let (Some(st), Some(pt)) = (start_tpl, play_tpl)
            && let (Ok(m117), Ok(s121), Ok(p196), Ok(f582)) = (
                wire::custom_map::encode_custom_map_117(399, 0),
                wire::custom_map::project_custom_map_start121(&st, 399, b"HiddenCatchTest00", 0),
                wire::custom_map::project_custom_map_play196(&pt, 399),
                wire::empty_floor582(),
            )
        {
            room.bodies.insert(Template::Map117, m117);
            room.bodies.insert(Template::Start121, s121);
            room.bodies.insert(Template::Play196, p196);
            room.bodies.insert(Template::Floor582, f582);
            room.selected_map = usize::MAX;
            room.model.terrain = None;
        }
    }
    if selected == Some(33) {
        room.model.set_allow_coop_single_team_start(true);
        #[cfg(not(test))]
        {
            room.allow_coop_single_team_start = true;
        }
    }
    if matches!(
        selected.or_else(|| room.configured_room_mode()),
        Some(16 | 32 | 33)
    ) && room.rules.c2_c3.solo_start
        && room.rules.c2_c3.ai_value.is_some()
        && !(matches!(selected, Some(16 | 33)) && room.maps.is_some())
    {
        room.model.waiting.ai_slot = Some((room.model.capacity() - 1) as u8);
    }
    Ok(())
}

pub(crate) fn join_access(shared: &Shared, body: &[u8]) -> io::Result<(wire::JoinSelection, bool)> {
    let room = shared.lock().map_err(|_| err("room unavailable"))?;
    room.join_access(body)
}

pub(crate) fn full_idle(shared: &Shared) -> io::Result<bool> {
    full_idle_roster(shared, 1)
}
pub(crate) fn full_idle_roster(shared: &Shared, local_count: usize) -> io::Result<bool> {
    let runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    Ok(runtime.model.phase == Phase::Idle && !runtime.has_vacancy(local_count))
}
pub(crate) type CustomMapReadyAndIndices =
    (Option<Vec<u8>>, wire::custom_map::CustomMapTableIndices);

pub(crate) fn install_custom_map_table238(
    shared: &Shared,
    ready241_body: Option<&[u8]>,
) -> io::Result<CustomMapReadyAndIndices> {
    let mut runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    let current = runtime.body(Template::Table238).to_vec();
    let (updated_table, updated_ready, indices) =
        wire::custom_map::append_custom_map_table238(&current, ready241_body)?;
    runtime.bodies.insert(Template::Table238, updated_table);
    // Keep prototype `return241` (`runtime.ready`) in sync with the updated `Table238` CRC!
    // Otherwise leaving any room emits stale `return241`, overwriting CA.exe's expected
    // `cMapTable` CRC at `0x00d6e7c9 -> 0x00dfe850` and triggering an infinite 40 Hz
    // `C->S 528 <-> S->C 238` loop on the very next room entry (DEF-7F-05).
    if let Some(ref ready_body) = updated_ready {
        runtime.ready.payload = ready_body.clone();
    }
    Ok((updated_ready, indices))
}

pub(crate) fn map_table_source(shared: &Shared) -> io::Result<Reply> {
    let runtime = shared
        .lock()
        .map_err(|_| err("room prototype unavailable"))?;
    if !runtime.channels.is_empty() || !runtime.model.members.is_empty() {
        return Err(err("map table needs pristine prototype"));
    }
    Ok(runtime.reply(Template::Table238, None))
}
pub(crate) fn account_template_source(shared: &Shared) -> io::Result<Vec<u8>> {
    let runtime = shared
        .lock()
        .map_err(|_| err("room prototype unavailable"))?;
    if !runtime.channels.is_empty() || !runtime.model.members.is_empty() {
        return Err(err("account template needs pristine prototype"));
    }
    runtime
        .players
        .iter()
        .min_by_key(|(id, _)| *id)
        .map(|(_, reply)| reply.payload.clone())
        .ok_or_else(|| err("missing player template"))
}
pub(crate) fn detach(shared: &Shared, identity: u32, connection: u64) -> io::Result<()> {
    shared
        .lock()
        .map_err(|_| err("room unavailable"))?
        .detach(identity, connection);
    Ok(())
}
pub(crate) fn removable(shared: &Shared) -> bool {
    shared.lock().is_ok_and(|r| {
        r.channels.is_empty()
            && r.model.members.is_empty()
            && r.model.phase == Phase::Idle
            && r.abort.is_none()
    })
}
pub(crate) fn listing_row(shared: &Shared) -> io::Result<wire::ListingRow> {
    let runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    let mut rows = wire::listing91_parse_rows(runtime.body(Template::Listing91))?;
    if rows.len() != 1 {
        return Err(err("expected one room template row"));
    }
    let mut row = rows.remove(0);
    row.title = runtime.title.clone();
    if runtime.public_key.is_some() {
        row.set_population(runtime.model.members.len(), runtime.admission_capacity())?;
        row.set_passworded(!runtime.model.waiting.password.is_empty());
    }
    Ok(row)
}
pub(crate) fn quick_join_candidate(shared: &Shared, local_count: usize) -> bool {
    shared.lock().is_ok_and(|runtime| {
        runtime.model.phase == Phase::Idle
            && !runtime.model.members.is_empty()
            && runtime.model.waiting.password.is_empty()
            && runtime.has_vacancy(local_count)
    })
}
impl Runtime {
    fn validate_f2_command_roster(&self, round: u64) -> io::Result<()> {
        if self.model.phase != (Phase::Armed { round })
            || !self.model.valid_round_roster()
            || self.model.members.values().any(|m| {
                self.channels.get(&m.key.identity).is_none_or(|channel| {
                    channel.connection != m.key.connection
                        || channel
                            .relay_authority
                            .as_ref()
                            .is_some_and(|owner| !owner.owns(m.key.identity, m.key.connection))
                })
            })
        {
            return Err(err(
                "F2 runtime requires the current armed round and roster",
            ));
        }
        Ok(())
    }

    fn allow_coop_single_team_start(&self) -> bool {
        #[cfg(not(test))]
        {
            self.allow_coop_single_team_start
        }
        #[cfg(test)]
        {
            self.model.allow_coop_single_team_start
        }
    }

    fn emit_f3_monhost_132(&self) -> bool {
        #[cfg(not(test))]
        {
            self.emit_f3_monhost_132
        }
        #[cfg(test)]
        {
            self.model.emit_f3_monhost_132
        }
    }

    fn emit_f3_spawn_203_204(&self) -> bool {
        #[cfg(not(test))]
        {
            self.emit_f3_spawn_203_204
        }
        #[cfg(test)]
        {
            self.model.emit_f3_spawn_203_204()
        }
    }

    fn configured_room_mode(&self) -> Option<u8> {
        self.f2_modes
            .as_ref()
            .and_then(|f2| f2.diagnostic_coop_room_mode)
    }

    fn room_mode(&self) -> Option<u8> {
        self.model
            .waiting
            .mode
            .or_else(|| self.configured_room_mode())
    }

    /// Client-projected room mode for `S->C 86/87/121`:
    /// - `15` when a Custom Map (`custom_map_spawns.is_some()`) is selected projects `0` (Normal PvP)
    ///   so `CA.exe` enables Teams A/B/C/D for 2P–8P Custom Map PvP battles instead of locking the
    ///   room in `S02` Solo Practice mode (`22`) with disabled team buttons.
    /// - `15` (`LUYỆN TẬP` Practice) in non-custom selectable catalog rooms projects `22` (`(1, 1)`
    ///   threshold with normal PvP map filter so Solo 1P can practice on `Forest07` / normal maps).
    /// - `16` (`HỢP SỨC` GUI button) in selectable catalog rooms projects `14` (`filter_mode = 3`
    ///   Monster Co-op so `CHỌN BẢN ĐỒ` lists Monster Co-op maps and `MonGolem01` starts cleanly).
    fn wire_room_mode(&self) -> Option<u8> {
        match self.room_mode() {
            Some(15) if self.model.custom_map_spawns.is_some() => Some(0),
            Some(15) if self.maps.is_some() => Some(22),
            Some(16) if self.maps.is_some() => Some(14),
            other => other,
        }
    }

    fn requested_room_mode(&self, request: &wire::Create81) -> io::Result<Option<u8>> {
        if !request.password.is_empty() && !self.rules.c2_c3.utilities {
            return Err(err("passworded create81 requires room utilities"));
        }
        if !self.rules.c2_c3.selected_mode {
            return Ok(None);
        }
        match request.room_mode {
            0 => Ok(Some(0)),
            6 | 8 | 10 | 11 | 12 | 13 | 14 | 15 | 16 | 17 | 18 | 19 | 20 | 21 | 22 | 25 | 27
            | 28 | 29 | 31 | 32 | 33 | 36 | 39 | 43 => Ok(Some(request.room_mode as u8)),
            _ => Err(err("unsupported selected room mode")),
        }
    }

    fn join_access(&self, body: &[u8]) -> io::Result<(wire::JoinSelection, bool)> {
        if self.rules.c2_c3.utilities {
            let (selection, password) = wire::join82_with_password(body)?;
            Ok((selection, password == self.model.waiting.password))
        } else {
            Ok((wire::join82_selection(body)?, true))
        }
    }

    fn has_vacancy(&self, additional: usize) -> bool {
        self.model.members.len().saturating_add(additional) <= self.admission_capacity()
            && (0..self.model.capacity())
                .filter(|&slot| self.model.slot_available(slot as u8))
                .take(additional)
                .count()
                == additional
    }

    fn native_role_start(&self, solo: bool) -> io::Result<bool> {
        Ok(self.maps.is_some()
            && !solo
            && self.wire_room_mode().unwrap_or(0) == 0
            && matches!(
                self.f2_special_mode_for_map()?,
                Some(SpecialMode::Zombie | SpecialMode::Gumiho)
            ))
    }

    fn f2_special_mode_for_map(&self) -> io::Result<Option<SpecialMode>> {
        if !self.model.enable_f2_special_mode_authority() {
            return Ok(None);
        }
        let (code, name) = wire::start121_map(self.body(Template::Start121))?;
        // Exact KR pack code/name pairs from the probe map profile allowlist.
        // This opts into a probe by map; it does not infer numeric room modes.
        Ok(match (code, name.as_slice()) {
            (21, b"Baseball03") => Some(SpecialMode::Baseball),
            (87, b"Bula00") => Some(SpecialMode::Bula),
            (94, b"CAhero01") => Some(SpecialMode::Cahero),
            (192, b"CAPong01") => Some(SpecialMode::Capong),
            (204, b"Clover01") => Some(SpecialMode::Clover),
            (213, b"Coloring01") => Some(SpecialMode::Coloring),
            (344, b"Gumiho01") => Some(SpecialMode::Gumiho),
            (355, b"Hamster01") => Some(SpecialMode::Hamster),
            (910, b"PopcadeB01") => Some(SpecialMode::PopcadeB),
            (915, b"PopcadeC01") => Some(SpecialMode::PopcadeC),
            (920, b"Rabbit01") => Some(SpecialMode::Rabbit),
            (926, b"RescueET01") => Some(SpecialMode::RescueEt),
            (1045, b"SnowyFields01") | (1051, b"SnowyFields07") => Some(SpecialMode::SnowyFields),
            (1075, b"SuperFighter16") => Some(SpecialMode::SuperFighter),
            (1115, b"Wriggle01") => Some(SpecialMode::Wriggle),
            (1143, b"Zombie04") => Some(SpecialMode::Zombie),
            (1146, b"Zzolman01") => Some(SpecialMode::Zzolman),
            (_, n) if n.starts_with(b"Kart") => Some(SpecialMode::Kart),
            (_, n) if n.starts_with(b"PopcadeA") => Some(SpecialMode::PopcadeA),
            _ => None,
        })
    }

    fn has_f2_runtime(&self) -> bool {
        self.f2_modes
            .as_ref()
            .is_some_and(|f2| f2.installed.is_some())
    }

    fn f2_armed(&self) -> bool {
        self.has_f2_runtime() && matches!(self.model.phase, Phase::Armed { .. })
    }

    fn f2_fences_packet(&self, opcode: u32) -> bool {
        self.has_f2_runtime()
            && match self.model.phase {
                Phase::Loading { .. } => !matches!(opcode, 79 | 99),
                Phase::Armed { .. } => true,
                _ => false,
            }
    }

    fn transport_representatives<'a>(members: impl Iterator<Item = &'a Member>) -> Vec<&'a Member> {
        let mut representatives = std::collections::BTreeMap::new();
        for member in members {
            let entry = representatives
                .entry(member.key.connection)
                .or_insert(member);
            if member.key.visit < entry.key.visit {
                *entry = member;
            }
        }
        representatives.into_values().collect()
    }

    fn local_members(&self, primary: Membership) -> io::Result<Vec<Member>> {
        let mut members: Vec<_> = self
            .model
            .members
            .values()
            .filter(|member| member.key.connection == primary.connection)
            .cloned()
            .collect();
        members.sort_by_key(|member| member.key.visit);
        if members.len() != 2
            || members[0].key != primary
            || members.iter().any(|member| {
                self.channels
                    .get(&member.key.identity)
                    .is_none_or(|channel| {
                        channel.connection != primary.connection
                            || channel.relay_authority.as_ref().is_none_or(|owner| {
                                !owner.owns(member.key.identity, primary.connection)
                            })
                    })
            })
        {
            return Err(err("local room roster retired"));
        }
        Ok(members)
    }
    fn admission_capacity(&self) -> usize {
        if let Some(spawns) = self.model.custom_map_spawns {
            return self
                .model
                .capacity()
                .min(spawns)
                .min(self.model.capacity() - usize::from(self.model.waiting.ai_slot.is_some()));
        }
        self.maps
            .as_ref()
            .and_then(|maps| maps.choices.get(self.selected_map))
            .map_or(self.model.capacity(), |choice| {
                self.model.capacity().min(choice.spawn_count)
            })
            .min(self.model.capacity() - usize::from(self.model.waiting.ai_slot.is_some()))
    }

    fn bomb_cancellation_cells(&self) -> Option<&rules::BombCancellationCells> {
        if !self.rules.map_bomb_cancellation || self.selected_map == usize::MAX {
            return None;
        }
        self.maps.as_ref()?.choices[self.selected_map]
            .bomb_cancellation
            .as_ref()
    }

    fn player_spawns(&self, model: &Room) -> io::Result<HashMap<u8, u8>> {
        let limit = self.admission_capacity();
        if model.members.len() > limit {
            return Err(err("current roster exceeds selected map spawn count"));
        }
        let mut slots: Vec<_> = model.members.values().map(|member| member.slot).collect();
        slots.sort_unstable();
        let compact = slots.iter().any(|slot| usize::from(*slot) >= limit);
        Ok(slots
            .into_iter()
            .enumerate()
            .map(|(ordinal, slot)| (slot, if compact { ordinal as u8 } else { slot }))
            .collect())
    }

    fn member(&self, id: u32, connection: u64) -> io::Result<Member> {
        self.model
            .members
            .get(&id)
            .filter(|m| m.key.connection == connection)
            .cloned()
            .ok_or_else(|| err("missing/current room membership"))
    }
    fn body_opt(&self, key: Template) -> Option<&[u8]> {
        if self.selected_map == usize::MAX {
            return self
                .bodies
                .get(&key)
                .or_else(|| {
                    self.managed_round
                        .as_ref()
                        .and_then(|profile| profile.bodies.get(&key))
                })
                .or_else(|| {
                    self.maps
                        .as_ref()
                        .and_then(|maps| maps.choices.first()?.bodies.get(&key))
                })
                .map(Vec::as_slice);
        }
        self.maps
            .as_ref()
            .and_then(|maps| maps.choices[self.selected_map].bodies.get(&key))
            .or_else(|| {
                self.managed_round
                    .as_ref()
                    .and_then(|profile| profile.bodies.get(&key))
            })
            .or_else(|| self.bodies.get(&key))
            .map(Vec::as_slice)
    }
    fn body(&self, key: Template) -> &[u8] {
        self.body_opt(key).expect("validated room template")
    }
    fn check_create_mode(&self, team: wire::RoomTeamSelector) -> io::Result<()> {
        if self.f2_modes.as_ref().is_some_and(|f2| {
            f2.policy
                .as_ref()
                .is_some_and(|policy| policy.has_create_override(team))
        }) {
            // A candidate map can refine the rejection, never admit an F2 room.
            self.check_start_dispatch(team).map_err(err)?;
        }
        Ok(())
    }
    fn check_start_dispatch(&self, team: wire::RoomTeamSelector) -> Result<(), &'static str> {
        if self.selected_map == usize::MAX {
            return Ok(());
        }
        let Some(f2) = &self.f2_modes else {
            return Ok(());
        };
        let Some(policy) = f2.policy.as_ref() else {
            return Ok(());
        };
        if f2.installed.is_none() && !policy.checks_native_start() {
            return Ok(());
        }
        let map = self
            .body_opt(Template::Start121)
            .ok_or("start_map_context_unmeasured")?;
        let map = wire::start121_map_context(map).map_err(|_| "start_map_context_unmeasured")?;
        let selected = self
            .body_opt(Template::Map117)
            .ok_or("map_selection_context_unmeasured")?;
        let selected =
            wire::map117_selection(selected).map_err(|_| "map_selection_context_unmeasured")?;
        policy.check_start(team, &map, selected)
    }
    fn reply(&self, key: Template, body: Option<Vec<u8>>) -> Reply {
        let mut payload = body.unwrap_or_else(|| self.body(key).to_vec());
        if key == Template::Map117
            && matches!(self.room_mode(), Some(28 | 29 | 31))
            && payload.len() == 8
            && let Ok(zero_idx) = kr_wire::write_uint(0, Width::U32)
        {
            payload[4..8].copy_from_slice(&zero_idx);
        }
        packet(key.opcode(), payload)
    }
    fn player(&self, m: &Member, host: Option<PlayerId>) -> io::Result<Reply> {
        let owner = self
            .channels
            .get(&m.key.identity)
            .filter(|channel| channel.connection == m.key.connection)
            .and_then(|channel| channel.relay_authority.as_ref())
            .filter(|authority| authority.owns(m.key.identity, m.key.connection));
        let reply = self
            .players
            .get(&m.key.identity)
            .or_else(|| owner.and_then(|_| self.players.values().next()))
            .ok_or_else(|| err("missing current player projection"))?
            .clone();
        let body = if let Some(authority) = owner {
            let tpl = crate::player_template::PlayerTemplate::parse(&reply.payload)?;
            let name_949x =
                kr_wire::kr00967::text949x::encode_name(&authority.player().display_name)?;
            if tpl.supports_cosmetics() {
                tpl.project_account_with_cosmetics_and_level(
                    m.key.identity,
                    &name_949x,
                    &m.accessories,
                    m.pet.as_ref(),
                    m.level,
                )?
            } else {
                tpl.project_account(m.key.identity, &name_949x)?
            }
        } else {
            reply.payload
        };
        Ok(packet(
            106,
            room_wire::player(&body, m, host == Some(m.key.identity))?,
        ))
    }
    fn slot(&self, m: &Member, host: Option<PlayerId>) -> io::Result<Reply> {
        let mut reply = self.player(m, host)?;
        reply.opcode = 110;
        reply.payload = room_wire::slot(&reply.payload, m, host == Some(m.key.identity))?;
        Ok(reply)
    }
    fn member_batch(
        key: Membership,
        round: Option<u64>,
        delay: u64,
        packets: Vec<(String, Reply)>,
    ) -> Batch {
        Batch {
            needle_credit_complete: None,
            action_complete: None,
            map_revision: None,
            journal: None,
            origin: None,
            guard: Guard::Member(key, round),
            due: Instant::now() + Duration::from_millis(delay),
            packets,
            setup: None,
            setup_partner: None,
            subject: None,
            bomb_complete: None,
            bomb_partner: None,
            life_complete: None,
            outcome_complete: None,
            outcome_partner: None,
            abort_return_complete: None,
            departure_complete: None,
        }
    }
    fn lobby_batch(
        &self,
        id: u32,
        connection: u64,
        delay: u64,
        packets: Vec<(String, Reply)>,
    ) -> Batch {
        Batch {
            needle_credit_complete: None,
            action_complete: None,
            map_revision: None,
            journal: None,
            origin: None,
            guard: Guard::Lobby {
                identity: id,
                connection,
                visit: *self.last_visits.get(&id).unwrap_or(&0),
            },
            due: Instant::now() + Duration::from_millis(delay),
            packets,
            setup: None,
            setup_partner: None,
            subject: None,
            bomb_complete: None,
            bomb_partner: None,
            life_complete: None,
            outcome_complete: None,
            outcome_partner: None,
            abort_return_complete: None,
            departure_complete: None,
        }
    }
    fn journal_start(&self, next: &Room) -> io::Result<Option<crate::accounts::MatchStart>> {
        if self.journal.is_none() || self.model.phase != Phase::Idle || next.solo_round() {
            return Ok(None);
        }
        let Phase::Loading { round, .. } = next.phase else {
            return Ok(None);
        };
        let room = self
            .public_key
            .ok_or_else(|| err("journal requires room key"))?;
        let (map_code, name) = wire::start121_map(self.body(Template::Start121))?;
        let players = next
            .participants
            .values()
            .map(|p| {
                let member = &p.member;
                let authority = self
                    .channels
                    .get(&member.key.identity)
                    .filter(|c| c.connection == member.key.connection)
                    .and_then(|c| c.relay_authority.as_ref())
                    .filter(|a| a.owns(member.key.identity, member.key.connection))
                    .ok_or_else(|| err("journal participant is not current account owner"))?;
                let player = authority.player();
                Ok(crate::accounts::MatchParticipant {
                    account_id: player.account_id,
                    player_id: player.player_id,
                    slot: member.slot,
                    character_key: member
                        .character
                        .ok_or_else(|| err("journal missing chosen character"))?,
                    team: member.team,
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        Ok(Some(crate::accounts::MatchStart {
            key: crate::accounts::MatchKey {
                boot_epoch: self.journal.as_ref().expect("journal").epoch(),
                room_session: room.session,
                room_id: room.id.0,
                room_generation: room.generation.try_into().map_err(io::Error::other)?,
                round: round.try_into().map_err(io::Error::other)?,
            },
            map_code,
            map_name: String::from_utf8(name).map_err(io::Error::other)?,
            started_at: crate::match_journal::utc()?,
            players,
        }))
    }
    fn journal_departed(&mut self, key: Membership, exit: crate::accounts::MatchExit) {
        if let Some(slot) = self.model.participants.get(&key).map(|p| p.member.slot)
            && let Some(journal) = &mut self.journal
        {
            journal.departed(slot, exit);
        }
    }
    // Reserve every recipient queue entry before publishing any state or batch.
    // Physical TCP delivery can still fail; barrier/recipient fences remain required.
    fn reserve_batches(
        &self,
        effects: impl IntoIterator<Item = (u32, Batch)>,
    ) -> io::Result<Vec<(mpsc::OwnedPermit<Batch>, Batch)>> {
        let mut reserved = Vec::new();
        for (id, mut batch) in effects {
            let channel = self
                .channels
                .get(&id)
                .ok_or_else(|| err("missing recipient channel"))?;
            let permit = channel
                .sender
                .clone()
                .try_reserve_owned()
                .map_err(|_| err("room recipient queue unavailable"))?;
            batch.origin = Some((self.scope.clone(), id, channel.connection));
            reserved.push((permit, batch));
        }
        Ok(reserved)
    }

    fn publish(&mut self, next: Room, effects: Vec<(u32, Batch)>) -> io::Result<()> {
        self.publish_outcome(next, effects, None)
    }

    fn outcome_batches(
        &self,
        next: &Room,
        round: u64,
        rank: Reply,
        returning: Reply,
    ) -> io::Result<Vec<(u32, Batch)>> {
        let mut effects = Vec::new();
        // Native return snapshots were observed in room slot order. Account
        // IDs can be allocated in a different order than room admission.
        let mut slots: Vec<_> = next.members.values().collect();
        slots.sort_unstable_by_key(|member| member.slot);
        let mut refresh = Vec::new();
        if next.player_round() {
            for participant in next.participants.values().filter(|p| p.departed.is_some()) {
                refresh.push((
                    "departure107".into(),
                    packet(107, room_wire::removal(&participant.member)?),
                ));
            }
        }
        for (i, member) in slots.into_iter().enumerate() {
            refresh.push((format!("refresh110-{i}"), self.slot(member, next.host)?));
        }
        if let Some(hc) = next.hidden_catch.as_ref() {
            for (lbl, op, body) in hc.waiting_sync_packets()? {
                refresh.push((lbl.into(), packet(op, body)));
            }
        }
        for peer in Runtime::transport_representatives(next.members.values()) {
            for (delay, packets, complete) in [
                (0, vec![("rank175".into(), rank.clone())], false),
                (5000, vec![("return180".into(), returning.clone())], false),
                (8000, refresh.clone(), true),
            ] {
                let mut batch = Runtime::member_batch(peer.key, Some(round), delay, packets);
                batch.guard = Guard::Outcome(peer.key, round);
                if complete {
                    batch.outcome_complete = Some((peer.key, round));
                    batch.outcome_partner = next
                        .members
                        .values()
                        .find(|m| m.key != peer.key && m.key.connection == peer.key.connection)
                        .map(|m| m.key);
                }
                effects.push((peer.key.identity, batch));
            }
        }
        Ok(effects)
    }

    fn publish_outcome(
        &mut self,
        next: Room,
        effects: Vec<(u32, Batch)>,
        explicit_result: Option<crate::four_results::Outcome>,
    ) -> io::Result<()> {
        let reserved = self.reserve_batches(effects)?;
        // There is no remote endpoint or two-participant journal entry for
        // an opted-in one-player round.
        if !next.solo_round() {
            if let Some(relay) = &mut self.relay {
                relay.transition(&next)?;
            }
            if let Some(authenticated) = &mut self.authenticated {
                authenticated.transition(&next)?;
            }
        }
        let begun = self.journal_start(&next)?;
        let ending = self.journal.is_some()
            && !self.model.solo_round()
            && matches!(self.model.phase, Phase::Armed { .. })
            && matches!(next.phase, Phase::Ending { .. });
        let outcome = if ending {
            Some(
                explicit_result
                    .or_else(|| crate::four_results::outcome(&self.model, Instant::now()))
                    .ok_or_else(|| err("journal missing current outcome"))?,
            )
        } else {
            None
        };
        let aborting = self.journal.is_some()
            && (next.members.is_empty()
                || (matches!(
                    self.model.phase,
                    Phase::Loading { .. } | Phase::Armed { .. }
                ) && next.phase == Phase::Idle));
        if let Some(journal) = &mut self.journal {
            if let Some(start) = begun {
                journal.begin(start)?;
            }
            if let Some(result) = outcome {
                match result {
                    crate::four_results::Outcome::Team(team) => journal.finish(team)?,
                    crate::four_results::Outcome::TimedWin(team) => journal.timed_win(team)?,
                    crate::four_results::Outcome::AllDead
                        if self.model.monsters.is_some()
                            && self.model.coop_single_team_round_active() =>
                    {
                        journal.coop_defeat(false)?
                    }
                    crate::four_results::Outcome::AllDead => journal.all_dead()?,
                    crate::four_results::Outcome::CoopTimeout => journal.coop_defeat(true)?,
                    crate::four_results::Outcome::CoopVictory => {
                        let coop_team = self
                            .model
                            .participants
                            .values()
                            .next()
                            .map_or(0, |p| p.member.team);
                        journal.finish(coop_team)?
                    }
                }
            } else if aborting {
                journal.cancel(if next.members.is_empty() {
                    crate::accounts::MatchEndReason::NoPlayers
                } else {
                    crate::accounts::MatchEndReason::LoadingAborted
                })?;
            }
        }
        self.model = next;
        for (permit, mut batch) in reserved {
            batch.journal = self.journal.as_ref().and_then(|j| j.ticket());
            permit.send(batch);
        }
        Ok(())
    }
    fn departure(&self, key: Membership, next: &Room) -> io::Result<Vec<(u32, Batch)>> {
        let departed = self
            .model
            .members
            .get(&key.identity)
            .ok_or_else(|| err("missing departure"))?;
        let remove = packet(107, room_wire::removal(departed)?);
        let mut effects = Vec::new();
        for peer in Self::transport_representatives(next.members.values()) {
            let mut packets = vec![("remove107".into(), remove.clone())];
            for member in next
                .members
                .values()
                .filter(|m| m.key.connection == peer.key.connection)
            {
                packets.push(("survivor110".into(), self.slot(member, next.host)?));
            }
            effects.push((
                peer.key.identity,
                Self::member_batch(peer.key, None, 0, packets),
            ));
        }
        Ok(effects)
    }
    fn choice_effects(
        &self,
        next: &Room,
        key: Membership,
        effects: &mut Vec<(u32, Batch)>,
    ) -> io::Result<()> {
        // Reserve all recipient queues before publishing any choice or
        // Ready clear. Each batch carries the current subject fence.
        for peer in
            Runtime::transport_representatives(next.members.values().filter(|peer| peer.setup))
        {
            let slots = next
                .members
                .values()
                .filter(|subject| subject.setup)
                .map(|subject| {
                    Ok((
                        format!("choice110-{}", subject.slot),
                        self.slot(subject, next.host)?,
                    ))
                })
                .collect::<io::Result<Vec<_>>>()?;
            let mut batch = Runtime::member_batch(peer.key, None, 0, slots);
            batch.subject = Some(key);
            effects.push((peer.key.identity, batch));
        }
        Ok(())
    }
    fn waiting_effects(&self, next: &Room, label: &str, reply: Reply) -> Vec<(u32, Batch)> {
        Self::transport_representatives(
            next.members
                .values()
                .filter(|m| m.setup || self.requested.contains(&m.key)),
        )
        .into_iter()
        .map(|peer| {
            (
                peer.key.identity,
                Self::member_batch(peer.key, None, 0, vec![(label.into(), reply.clone())]),
            )
        })
        .collect()
    }

    fn kick_guest(&self, next: &mut Room, target: Membership) -> io::Result<Vec<(u32, Batch)>> {
        if next.phase != Phase::Idle || !next.current(target) || next.host == Some(target.identity)
        {
            return Err(err("kick target must be a current idle guest"));
        }
        let member = &next.members[&target.identity];
        if next
            .members
            .values()
            .any(|peer| peer.key != target && peer.key.connection == target.connection)
        {
            return Err(err("kick of a shared transport is unsupported"));
        }
        let remove = packet(107, wire::kicked107(member.slot, target.identity)?);
        next.leave(target)?;
        let mut effects = self.waiting_effects(next, "kick107", remove.clone());
        effects.push((
            target.identity,
            self.lobby_batch(
                target.identity,
                target.connection,
                0,
                vec![
                    ("kick107".into(), remove),
                    ("return241".into(), self.ready.clone()),
                    ("return91".into(), self.reply(Template::Listing91, None)),
                ],
            ),
        ));
        for peer in Self::transport_representatives(next.members.values().filter(|m| m.setup)) {
            let slots = next
                .members
                .values()
                .filter(|m| m.setup)
                .map(|m| Ok(("kick-ready110".into(), self.slot(m, next.host)?)))
                .collect::<io::Result<Vec<_>>>()?;
            effects.push((
                peer.key.identity,
                Self::member_batch(peer.key, None, 0, slots),
            ));
        }
        Ok(effects)
    }

    fn waiting_projections(&self, member: &Member) -> io::Result<Vec<(String, Reply)>> {
        let mut packets = Vec::new();
        if self.wire_room_mode() != self.room_mode()
            && let Some(mode) = self.wire_room_mode()
            && !self.title.is_empty()
        {
            // When the client's DlgCreateRoom selected mode (e.g. 16 HỢP SỨC or 15 Practice)
            // differs from wire_room_mode (14 Monster Co-op / 22 Solo PvP), CPrepareStage::OnEnter
            // skips SetFilterMode on the creator (0x006E4821: CreatedByMe == 1). Emitting S->C 97
            // right after Map117 runs OnRoomOptions97 (0x006F1974 -> 0x006F19E0 -> 0x00E00380)
            // unconditionally so cMapTable::filter_mode matches wire_room_mode on the host too.
            let opts = wire::RoomOptions90 {
                title: self.title.clone(),
                password: self.model.waiting.password.clone(),
                options: Some((self.selector as u8, mode)),
            };
            packets.push(("options97".into(), packet(97, opts.encode()?)));
        }
        for slot in 0..self.model.capacity() as u8 {
            if self.model.waiting.closed & (1 << slot) != 0 {
                let toggle = wire::SlotToggle {
                    slot,
                    enabled: false,
                };
                packets.push(("closed115".into(), packet(115, toggle.encode()?)));
            }
        }
        if let (Some(slot), Some(value)) = (self.model.waiting.ai_slot, self.rules.c2_c3.ai_value) {
            packets.push((
                "ai111".into(),
                packet(111, wire::ai_slot111(slot, true, member.slot, value)?),
            ));
        }
        if let Some(hc) = &self.model.hidden_catch {
            for (label, opcode, payload) in hc.waiting_sync_packets()? {
                packets.push((label.into(), packet(opcode, payload)));
            }
        }
        Ok(packets)
    }

    fn select_waiting_map(
        &self,
        next: &mut Room,
        host: Membership,
        chosen: usize,
        effects: &mut Vec<(u32, Batch)>,
    ) -> io::Result<(usize, u64)> {
        next.choose_map(host)?;
        let choice = &self.maps.as_ref().expect("catalog").choices[chosen];
        next.terrain = choice.terrain.clone();
        next.pickups.finish();
        next.last_blast = None;
        let mut map_body = choice.bodies[&Template::Map117].clone();
        if matches!(next.waiting.mode, Some(28 | 29 | 31))
            && map_body.len() == 8
            && let Ok(zero_idx) = kr_wire::write_uint(0, Width::U32)
        {
            map_body[4..8].copy_from_slice(&zero_idx);
        }
        let map = packet(117, map_body);
        let revision = self
            .map_revision
            .checked_add(1)
            .ok_or_else(|| err("map revision exhausted"))?;
        for peer in next
            .members
            .values()
            .filter(|m| m.setup || self.requested.contains(&m.key))
        {
            let mut packets = vec![("selected117".into(), map.clone())];
            for subject in next.members.values().filter(|m| m.setup) {
                packets.push((
                    format!("map-ready110-{}", subject.slot),
                    self.slot(subject, next.host)?,
                ));
            }
            let mut batch = Self::member_batch(peer.key, None, 0, packets);
            batch.map_revision = Some(revision);
            effects.push((peer.key.identity, batch));
        }
        Ok((chosen, revision))
    }

    fn begin_pickups(&self, round: u64, catalog: &pickups::Catalog) -> io::Result<pickups::Round> {
        if self.model.waiting.no_items {
            pickups::Round::begin(round, &pickups::Catalog::default())
        } else {
            pickups::Round::begin(round, catalog)
        }
    }

    fn round_floor_reply(&self) -> io::Result<Reply> {
        if self.model.waiting.no_items {
            Ok(packet(582, wire::empty_floor582()?))
        } else {
            Ok(self.reply(Template::Floor582, None))
        }
    }

    fn stage_map_choice(&self, code: u16) -> io::Result<&crate::map_profile::Choice> {
        self.maps
            .as_ref()
            .and_then(|maps| maps.choices.iter().find(|choice| choice.code == code))
            .ok_or_else(|| err("missing StageClear map choice"))
    }

    fn advance_stage_clear(&mut self, round: u64, now: Instant) -> io::Result<()> {
        let mut next = self.model.clone();
        let stage = next
            .stage_clear
            .as_mut()
            .ok_or_else(|| err("missing current StageClear sequence"))?;
        if stage.round != round || stage.pending.is_some() {
            return Err(err("stale StageClear transition"));
        }
        let index = stage.index + 1;
        let destination = next.stage_maps[index];
        let map = self.stage_map_choice(destination.map_code)?;
        let mode = self
            .wire_room_mode()
            .or_else(|| self.room_mode())
            .ok_or_else(|| err("missing StageClear room mode"))?;
        let mut peers: Vec<_> = next.members.values().collect();
        peers.sort_by_key(|m| m.slot);
        if peers.len() > map.spawn_count {
            return Err(err("StageClear destination has insufficient spawns"));
        }
        let rows = peers
            .iter()
            .enumerate()
            .map(|(spawn, m)| wire::f3_pve::StageClearRow {
                slot: m.slot,
                visibility: 0,
                spawn: spawn as u8,
                position: m.character.unwrap_or(0),
                team: m.team,
                option_a: 0,
                option_b: 0,
                words: [u32::MAX, 0, 0],
            })
            .collect::<Vec<_>>();
        let token = crate::room::wire_key(round)?;
        let batch = vec![
            (
                "stage600".into(),
                packet(
                    600,
                    wire::f3_pve::stage_clear600(mode, token, destination.map_code, &rows)?,
                ),
            ),
            (
                "stage196".into(),
                packet(
                    196,
                    wire::f3_pve::stage_clear196(token, destination.map_code)?,
                ),
            ),
        ];
        let effects = peers
            .iter()
            .map(|peer| {
                let mut effect = Self::member_batch(peer.key, Some(round), 0, batch.clone());
                effect.guard = Guard::StageClear {
                    member: peer.key,
                    round,
                    index,
                };
                (peer.key.identity, effect)
            })
            .collect();
        stage.index = index;
        stage.pending = Some(StageClearBarrier::new(peers.iter().map(|m| m.key), now));
        self.publish(next, effects)
    }

    fn finish_stage_clear(
        &self,
        next: &mut Room,
        host_round: u64,
        destination: crate::f3_stage_progression::StageClearMap,
        effects: &mut Vec<(u32, Batch)>,
    ) -> io::Result<()> {
        let map = self.stage_map_choice(destination.map_code)?;
        next.reset_for_next_stage(host_round, destination.boss_hp);
        next.terrain = map.terrain.clone();
        if let Some(terrain) = &mut next.terrain {
            terrain.begin(host_round);
            next.bombs.set_grid(terrain.grid_size());
        }
        next.pickups = self.begin_pickups(host_round, &map.floor)?;
        let host_slot = next
            .host
            .and_then(|host| next.members.get(&host))
            .ok_or_else(|| err("missing StageClear host"))?
            .slot;
        let floor = if next.waiting.no_items {
            wire::empty_floor582()?
        } else {
            map.bodies[&Template::Floor582].clone()
        };
        let token = crate::room::wire_key(host_round)?;
        let stage_pre = vec![
            ("stage-floor582".into(), packet(582, floor)),
            ("stage-go197".into(), self.reply(Template::Go197, None)),
        ];
        let stage_play = vec![
            (
                "stage-play196".into(),
                packet(
                    196,
                    wire::f3_pve::stage_clear196(token, destination.map_code)?,
                ),
            ),
            (
                "stage-clock198".into(),
                packet(
                    198,
                    wire::f3_pve::stage_clear198(0, crate::room::MONSTER_CLOCK_MS, 30_000, 0)?,
                ),
            ),
        ];
        let map_pair = map
            .bodies
            .get(&Template::Start121)
            .and_then(|b| wire::start121_map(b).ok());
        let map_ref = map_pair.as_ref().map(|(c, n)| (*c, n.as_slice()));
        let mut stage_post = if let Some(packets) = map_monsters(next, map_ref, host_slot)? {
            packets
                .into_iter()
                .map(|p| ("stage-monhost204".into(), p))
                .collect()
        } else if self.emit_f3_spawn_203_204()
            && self.maps.as_ref().is_some_and(|m| m.choices.len() >= 32)
            && destination.map_code != 774
        {
            let (selector, def_key) = f3_spawn_selector_and_key(map_ref);
            let ((pos_x, pos_y), _) = f3_spawn_pos_and_boss_hp(map_ref);
            let [spawn, delegation] = f3_spawn_203_204_at(selector, def_key, pos_x, pos_y)?;
            vec![
                ("stage-spawn203".into(), spawn),
                ("stage-monhost204".into(), delegation),
            ]
        } else {
            vec![(
                "stage-monhost204".into(),
                f3_delegate_only_204(destination.boss_object_id, host_slot)?,
            )]
        };
        if self.emit_f3_monhost_132() {
            stage_post.push(("stage-monhost132".into(), f3_monhost_132()?));
        }
        for peer in Self::transport_representatives(next.members.values()) {
            effects.push((
                peer.key.identity,
                Self::member_batch(peer.key, Some(host_round), 0, stage_pre.clone()),
            ));
            effects.push((
                peer.key.identity,
                Self::member_batch(peer.key, Some(host_round), 1000, stage_play.clone()),
            ));
            effects.push((
                peer.key.identity,
                Self::member_batch(peer.key, Some(host_round), 2000, stage_post.clone()),
            ));
        }
        Ok(())
    }

    fn random_waiting_map(&self, players: usize) -> io::Result<usize> {
        let catalog = self
            .maps
            .as_ref()
            .ok_or_else(|| err("Random Map requires a map catalog"))?;
        let all_eligible = catalog
            .choices
            .iter()
            .enumerate()
            .filter(|(_, choice)| choice.spawn_count >= players)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let mut choices = if catalog.choices.len() > 16 {
            let pvp_only = all_eligible
                .iter()
                .copied()
                .filter(|&index| {
                    let choice = &catalog.choices[index];
                    let Some((_, name)) = choice
                        .bodies
                        .get(&Template::Start121)
                        .and_then(|b| wire::start121_map(b).ok())
                    else {
                        return false;
                    };
                    let n = name.as_slice();
                    !is_f3_pve_map(Some((choice.code, n)))
                        && !n.starts_with(b"Hidden")
                        && !n.starts_with(b"Hdn_")
                        && !n.starts_with(b"Fm_")
                        && !n.starts_with(b"RPG")
                        && !n.starts_with(b"Bonus")
                        && !n.starts_with(b"Ex")
                        && !n.starts_with(b"DarkKnight")
                        && !n.starts_with(b"WhiteAngel")
                        && !n.starts_with(b"DragonPalace")
                        && !n.starts_with(b"Alche_")
                        && !n.starts_with(b"Holloween")
                        && !n.starts_with(b"WS_")
                        && !n.starts_with(b"Tutorial")
                        && !n.starts_with(b"Practice")
                        && !n.starts_with(b"SuperFighter")
                        && !n.starts_with(b"CAhero")
                })
                .collect::<Vec<_>>();
            if pvp_only.is_empty() {
                all_eligible
            } else {
                pvp_only
            }
        } else {
            all_eligible
        };
        if choices.len() > 1 {
            choices.retain(|&index| index != self.selected_map);
        }
        if choices.is_empty() {
            return Err(err("no eligible Random Map choice"));
        }
        let random = getrandom::u64().map_err(io::Error::other)?;
        Ok(choices[(random % choices.len() as u64) as usize])
    }

    fn forfeit_departure(
        &self,
        key: Membership,
        next: &Room,
        round: u64,
    ) -> io::Result<Vec<(u32, Batch)>> {
        let departed = self
            .model
            .members
            .get(&key.identity)
            .ok_or_else(|| err("missing forfeit departure"))?;
        let removal = packet(107, room_wire::removal(departed)?);
        let alias = if departed.slot == 0 {
            Template::SlotOneWins175
        } else {
            Template::SlotZeroWins175
        };
        let returning = self.reply(
            Template::Return180,
            Some(wire::selector_reply(
                self.body(Template::Return180),
                180,
                self.selector as u8,
            )?),
        );
        let mut effects = Vec::new();
        for peer in next.members.values() {
            // The existing Python recipe waits12s after EOF, then5s rank and3s
            // return. No fabricated19/death report and no reply to the closed peer.
            for (delay, packets, complete) in [
                (
                    12000,
                    vec![("forfeit175".into(), self.reply(alias, None))],
                    false,
                ),
                (17000, vec![("forfeit180".into(), returning.clone())], false),
                (
                    20000,
                    vec![
                        ("forfeit107".into(), removal.clone()),
                        ("forfeit110".into(), self.slot(peer, next.host)?),
                    ],
                    true,
                ),
            ] {
                let mut batch = Self::member_batch(peer.key, Some(round), delay, packets);
                batch.guard = Guard::Outcome(peer.key, round);
                if complete {
                    batch.outcome_complete = Some((peer.key, round));
                }
                effects.push((peer.key.identity, batch));
            }
        }
        Ok(effects)
    }
    fn abort_refresh(&mut self) -> io::Result<()> {
        let Some(job) = self.abort.as_ref() else {
            return Ok(());
        };
        if job.completed
            || job.refresh_queued
            || self.model.members.len() != 3
            || !self
                .model
                .members
                .values()
                .all(|m| job.returned.contains(&m.key) && job.setups.contains(&m.key))
        {
            return Ok(());
        }
        let round = job.round;
        let remove = packet(107, room_wire::removal(&job.departed)?);
        let mut packets = vec![("abort107".into(), remove)];
        for peer in self.model.members.values() {
            packets.push((
                format!("abort110-{}", peer.slot),
                self.slot(peer, self.model.host)?,
            ));
        }
        let mut effects = Vec::new();
        for peer in self.model.members.values() {
            let mut batch = Self::member_batch(peer.key, Some(round), 0, packets.clone());
            batch.guard = Guard::Outcome(peer.key, round);
            batch.outcome_complete = Some((peer.key, round));
            effects.push((peer.key.identity, batch));
        }
        self.publish(self.model.clone(), effects)?;
        self.abort.as_mut().expect("abort job").refresh_queued = true;
        Ok(())
    }
    fn detach(&mut self, id: u32, connection: u64) {
        if self
            .channels
            .get(&id)
            .is_none_or(|c| c.connection != connection)
        {
            // A failed departure publication can retire all recipient channels
            // before their owning tasks drop. Exact old membership keys still
            // need removal; they must not leave a ghost room indefinitely.
            if !self.channels.contains_key(&id)
                && let Ok(member) = self.member(id, connection)
            {
                self.journal_departed(member.key, crate::accounts::MatchExit::Disconnected);
                let _ = self.model.leave(member.key);
                self.requested.remove(&member.key);
                self.rostered.retain(|(recipient, subject)| {
                    *recipient != member.key && *subject != member.key
                });
                self.ports.remove(&member.key);
            }
            return;
        }
        if let Some(relay) = &mut self.relay {
            relay.invalidate();
        }
        if let Ok(m) = self.member(id, connection) {
            if self.f2_fences_packet(86) {
                // No F2 departure or return contract. Revoke all queued work
                // without passing through normal battle forfeit or rewards.
                let _ = self.model.fence_active(m.key);
                if let Some(authenticated) = &mut self.authenticated {
                    authenticated.invalidate();
                }
                self.requested.remove(&m.key);
                self.rostered
                    .retain(|(recipient, subject)| *recipient != m.key && *subject != m.key);
                self.ports.remove(&m.key);
                self.channels.clear();
                return;
            }
            self.journal_departed(m.key, crate::accounts::MatchExit::Disconnected);
            let mut next = self.model.clone();
            if self.rules.departure == DeparturePolicy::ContinuePlayers
                && matches!(next.phase, Phase::Ending { .. })
            {
                // No native partial-rank/return recovery contract yet. Revoke
                // every queued owner instead of exposing an idle ghost roster.
                let _ = next.leave(m.key);
                if let Some(authenticated) = &mut self.authenticated {
                    authenticated.invalidate();
                }
                self.model = next;
                if let Some(journal) = &mut self.journal {
                    let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                }
                self.channels.clear();
                return;
            }
            if self.abort.as_ref().is_some_and(|job| !job.completed) {
                // Invalidate all queued recovery on a second loss. Preserve the
                // first job for provenance; do not claim multi-loss room recovery.
                let _ = next.leave(m.key);
                if let Some(authenticated) = &mut self.authenticated {
                    authenticated.invalidate();
                }
                self.model = next;
                if let Some(journal) = &mut self.journal {
                    let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                }
                self.channels.clear();
                return;
            }
            if self.rules.departure == DeparturePolicy::UnrankedReturn
                && matches!(next.phase, Phase::Armed { .. })
            {
                let result = (|| -> io::Result<AbortTransition> {
                    let round = next.abort_four(m.key)?;
                    let returning =
                        packet(180, crate::four_results::return_body(self.selector as u8)?);
                    let mut effects = Vec::new();
                    for peer in next.members.values() {
                        let mut batch = Self::member_batch(
                            peer.key,
                            Some(round),
                            0,
                            vec![("abort180".into(), returning.clone())],
                        );
                        batch.guard = Guard::Outcome(peer.key, round);
                        batch.abort_return_complete = Some((peer.key, round));
                        effects.push((peer.key.identity, batch));
                    }
                    let job = FourAbort {
                        round,
                        departed: m.clone(),
                        returned: HashSet::new(),
                        setups: HashSet::new(),
                        refresh_queued: false,
                        completed: false,
                    };
                    Ok((next.clone(), job, effects))
                })();
                match result {
                    Ok((next, job, effects)) => {
                        if self.publish(next.clone(), effects).is_err() {
                            if let Some(authenticated) = &mut self.authenticated {
                                authenticated.invalidate();
                            }
                            self.model = next;
                            if let Some(journal) = &mut self.journal {
                                let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                            }
                            self.channels.clear();
                        }
                        self.abort = Some(job);
                    }
                    Err(_) => {
                        if let Some(journal) = &mut self.journal {
                            let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                        }
                        self.channels.clear();
                    }
                }
                self.requested.remove(&m.key);
                self.rostered
                    .retain(|(recipient, subject)| *recipient != m.key && *subject != m.key);
                self.ports.remove(&m.key);
                self.channels.remove(&id);
                return;
            }
            if self.rules.departure == DeparturePolicy::ContinuePlayers
                && matches!(next.phase, Phase::Armed { .. })
            {
                let result = next
                    .depart_player(m.key, Instant::now())
                    .and_then(|round| self.continuing_departure(m.key, &next, round))
                    .and_then(|effects| self.publish(next.clone(), effects));
                if result.is_err() {
                    if let Some(authenticated) = &mut self.authenticated {
                        authenticated.invalidate();
                    }
                    self.model = next;
                    if let Some(journal) = &mut self.journal {
                        let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                    }
                    self.channels.clear();
                }
                self.requested.remove(&m.key);
                self.rostered
                    .retain(|(recipient, subject)| *recipient != m.key && *subject != m.key);
                self.ports.remove(&m.key);
                self.channels.remove(&id);
                return;
            }
            if matches!(
                self.rules.departure,
                DeparturePolicy::FenceActive | DeparturePolicy::ContinuePlayers
            ) && matches!(next.phase, Phase::Loading { .. } | Phase::Armed { .. })
            {
                if (if self.managed_round.is_some() {
                    next.fence_active(m.key)
                } else {
                    next.fence_eight(m.key)
                })
                .is_ok()
                {
                    let result = self
                        .departure(m.key, &next)
                        .and_then(|effects| self.publish(next.clone(), effects));
                    if result.is_err() {
                        if let Some(authenticated) = &mut self.authenticated {
                            authenticated.invalidate();
                        }
                        self.model = next;
                        if let Some(journal) = &mut self.journal {
                            let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                        }
                        self.channels.clear();
                    }
                } else {
                    if let Some(journal) = &mut self.journal {
                        let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                    }
                    self.channels.clear();
                }
                self.requested.remove(&m.key);
                self.rostered
                    .retain(|(recipient, subject)| *recipient != m.key && *subject != m.key);
                self.ports.remove(&m.key);
                self.channels.remove(&id);
                return;
            }
            let closing_active = self.rules.departure == DeparturePolicy::Forfeit
                && matches!(next.phase, Phase::Armed { .. });
            let transition = if closing_active {
                next.abort_play(m.key).map(Some)
            } else {
                next.leave(m.key).map(|_| None)
            };
            if let Ok(forfeit_round) = transition {
                let effects = if let Some(round) = forfeit_round {
                    self.forfeit_departure(m.key, &next, round)
                } else {
                    self.departure(m.key, &next)
                };
                match effects.and_then(|effects| self.publish(next.clone(), effects)) {
                    Ok(()) => {}
                    Err(_) => {
                        if let Some(authenticated) = &mut self.authenticated {
                            authenticated.invalidate();
                        }
                        self.model = next;
                        if let Some(journal) = &mut self.journal {
                            let _ = journal.cancel(crate::accounts::MatchEndReason::NoPlayers);
                        }
                        self.channels.clear();
                    }
                }
                self.requested.remove(&m.key);
                self.rostered
                    .retain(|(recipient, subject)| *recipient != m.key && *subject != m.key);
                self.ports.remove(&m.key);
            }
        }
        self.channels.remove(&id);
    }
    fn continuing_departure(
        &self,
        source: Membership,
        next: &Room,
        round: u64,
    ) -> io::Result<Vec<(u32, Batch)>> {
        if next.phase != (Phase::Armed { round }) {
            return Ok(Vec::new());
        }
        let participant = next
            .participants
            .get(&source)
            .ok_or_else(|| err("missing departed round row"))?;
        // Forfeit places only the dead departed actor at the neutral origin;
        // it never depends on receiving a gameplay report before the loss.
        let notice = packet(170, wire::departure170(participant.member.slot)?);
        Ok(next
            .members
            .values()
            .map(|member| {
                let mut batch = Self::member_batch(
                    member.key,
                    Some(round),
                    0,
                    vec![("departure170-19".into(), notice.clone())],
                );
                batch.guard = Guard::Departure {
                    recipient: member.key,
                    source,
                    round,
                };
                batch.departure_complete = Some((source, member.key, round));
                (member.key.identity, batch)
            })
            .collect())
    }
}
impl Session {
    pub(crate) fn public_room_key(&self) -> Option<crate::room_registry::RoomKey> {
        self.shared.lock().ok()?.public_key
    }

    pub(crate) fn room_password(&self) -> io::Result<Vec<u8>> {
        Ok(self
            .shared
            .lock()
            .map_err(|_| err("room unavailable"))?
            .model
            .waiting
            .password
            .clone())
    }

    pub(crate) async fn wait_journal(&self) -> io::Result<()> {
        let ticket = {
            self.shared
                .lock()
                .map_err(|_| err("room unavailable"))?
                .journal
                .as_ref()
                .and_then(|j| j.ticket())
        };
        if let Some(ticket) = ticket {
            ticket.wait().await?;
        }
        Ok(())
    }
    /// Companion control is independent of native loading. Do not publish 153
    /// before every authenticated peer has bound its current loopback snapshot.
    /// No room lock crosses the wait; packet() rechecks membership afterwards.
    pub(crate) async fn wait_peer_ready(&self) -> io::Result<()> {
        let round = {
            let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            r.member(self.identity, self.connection)?;
            if r.authenticated.is_none() || r.model.solo_round() {
                return Ok(());
            }
            match r.model.phase {
                Phase::Loading { round, .. } => round,
                _ => return Ok(()),
            }
        };
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                {
                    let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
                    r.member(self.identity, self.connection)?;
                    if !matches!(r.model.phase, Phase::Loading { round: current, .. } if current == round) {
                        return Err(err("loading changed during peer readiness"));
                    }
                    if r.authenticated.as_ref().is_some_and(|owner| owner.ready()) {
                        return Ok(());
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        }).await.map_err(|_| err("authenticated peer readiness deadline"))?
    }
    /// Inspect every account without a room lock or idle renewal. A late DB
    /// completion cannot authorize a different room/round/channel generation.
    pub(crate) async fn pump_relay(&self) -> io::Result<crate::udp_relay::PumpStats> {
        if self
            .shared
            .lock()
            .map_err(|_| err("room unavailable"))?
            .authenticated
            .is_some()
        {
            return self.pump_authenticated().await;
        }
        let authorization = {
            let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if r.channels
                .get(&self.identity)
                .is_none_or(|c| c.connection != self.connection)
            {
                return Err(err("stale relay channel"));
            }
            r.relay
                .as_ref()
                .and_then(|relay| relay.authorization(&r.model))
        };
        let Some((scope, authorities)) = authorization else {
            return Ok(crate::udp_relay::PumpStats::default());
        };
        for authority in authorities {
            if authority.check_idle().await.is_err() {
                let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
                if let Some(relay) = &mut r.relay {
                    relay.invalidate_scope(scope);
                }
                return Ok(crate::udp_relay::PumpStats::default());
            }
        }
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.channels
            .get(&self.identity)
            .is_none_or(|c| c.connection != self.connection)
        {
            return Ok(crate::udp_relay::PumpStats::default());
        }
        let model = r.model.clone();
        r.relay
            .as_mut()
            .map_or(Ok(crate::udp_relay::PumpStats::default()), |relay| {
                relay.pump(scope, &model)
            })
    }
    async fn pump_authenticated(&self) -> io::Result<crate::udp_relay::PumpStats> {
        let authorization = {
            let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if r.channels
                .get(&self.identity)
                .is_none_or(|c| c.connection != self.connection)
            {
                return Err(err("stale authenticated relay channel"));
            }
            r.authenticated
                .as_ref()
                .and_then(|owner| owner.authorization(&r.model))
        };
        let Some((scope, authorities)) = authorization else {
            return Ok(crate::udp_relay::PumpStats::default());
        };
        for authority in authorities {
            // check_idle invalidates only the denied generation. Survivors are
            // retained after the await; a denied peer cannot authorize sends.
            let _ = authority.check_idle().await;
        }
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.channels
            .get(&self.identity)
            .is_none_or(|c| c.connection != self.connection)
        {
            return Ok(crate::udp_relay::PumpStats::default());
        }
        let model = r.model.clone();
        r.authenticated
            .as_mut()
            .map_or(Ok(crate::udp_relay::PumpStats::default()), |owner| {
                owner.pump(scope, &model)
            })
    }
    pub fn open(shared: &Shared, identity: u32, connection: u64) -> io::Result<Self> {
        Self::open_with_peer(shared, identity, connection, None)
    }
    pub fn open_with_peer(
        shared: &Shared,
        identity: u32,
        connection: u64,
        peer: Option<std::net::Ipv4Addr>,
    ) -> io::Result<Self> {
        Self::open_with_authority(shared, identity, connection, peer, None)
    }
    pub(crate) fn open_with_authority(
        shared: &Shared,
        identity: u32,
        connection: u64,
        peer: Option<std::net::Ipv4Addr>,
        relay_authority: Option<crate::account_bridge::RelayAuthority>,
    ) -> io::Result<Self> {
        let mut runtime = shared.lock().map_err(|_| err("room unavailable"))?;
        runtime.model.validate_emit_f3_spawn_203_204()?;
        if runtime.channels.contains_key(&identity) {
            return Err(err("duplicate room channel"));
        }
        let (sender, inbox) = mpsc::channel(rules::recipient_queue_for(
            runtime.model.capacity(),
            runtime.rules.allow_f1e_dynamic_scripts
                || runtime.model.enable_f2_special_mode_authority()
                || runtime.model.hidden_catch.is_some()
                || runtime.room_mode() == Some(12),
        ));
        let endpoint = peer
            .map(u32::from)
            .or_else(|| runtime.ips.get(&identity).copied())
            .unwrap_or(0);
        runtime.channels.insert(
            identity,
            Channel {
                connection,
                sender,
                endpoint,
                relay_authority,
            },
        );
        if runtime.public_key.is_none() && runtime.model.host.is_some() {
            let batch = runtime.lobby_batch(
                identity,
                connection,
                0,
                vec![("listing91".into(), runtime.reply(Template::Listing91, None))],
            );
            let unchanged = runtime.model.clone();
            if runtime.publish(unchanged, vec![(identity, batch)]).is_err() {
                runtime.channels.remove(&identity);
                return Err(err("initial listing queue unavailable"));
            }
        }
        Ok(Self {
            shared: shared.clone(),
            inbox,
            identity,
            connection,
            last_table238_sent: std::sync::Mutex::new(None),
        })
    }
    pub(crate) fn channel_current(&self) -> bool {
        self.shared.lock().is_ok_and(|runtime| {
            runtime
                .channels
                .get(&self.identity)
                .is_some_and(|channel| channel.connection == self.connection)
        })
    }
    pub(crate) fn allows_f1e_dynamic_scripts(&self) -> bool {
        self.shared.lock().is_ok_and(|runtime| {
            runtime.rules.allow_f1e_dynamic_scripts
                || runtime.model.enable_f2_special_mode_authority()
                || runtime.model.hidden_catch.is_some()
                || runtime.room_mode() == Some(12)
        })
    }
    /// Ancillary lobby observations must not be accepted during room/Battle.
    pub fn in_lobby(&self) -> bool {
        self.shared.lock().is_ok_and(|runtime| {
            runtime
                .channels
                .get(&self.identity)
                .is_some_and(|channel| channel.connection == self.connection)
                && !runtime.model.members.contains_key(&self.identity)
        })
    }
    pub(crate) fn in_waiting_room(&self) -> bool {
        self.shared.lock().is_ok_and(|runtime| {
            runtime
                .channels
                .get(&self.identity)
                .is_some_and(|channel| channel.connection == self.connection)
                && runtime.model.members.contains_key(&self.identity)
                && runtime.model.phase == Phase::Idle
        })
    }
    pub fn tick(&self) -> io::Result<()> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.f2_armed() {
            return Ok(());
        }
        if r.model.f2_special_mode().is_some() {
            if let Some(decision) = r.model.poll_f2_special_timeout(Instant::now())
                && r.validate_f2_command_roster(decision.round).is_ok()
            {
                let (round, sequence, winner) =
                    (decision.round, decision.sequence, decision.winner);
                let mut next = r.model.clone();
                let result = next.settle_f2_special_mode(round, sequence, winner, r.selector)?;
                let rank175_body = if r.maps.is_some() {
                    let roster = next
                        .participants
                        .values()
                        .map(|p| (p.member.slot, p.member.team))
                        .collect::<Vec<_>>();
                    wire::rank175_players(&roster, winner)?
                } else {
                    result.rank175
                };
                let effects = r.outcome_batches(
                    &next,
                    round,
                    packet(wire::f2_result175::RESULT175_OPCODE, rank175_body),
                    packet(wire::f2_result175::RETURN180_OPCODE, result.return180),
                )?;
                r.publish_outcome(
                    next,
                    effects,
                    Some(if decision.timed_out {
                        crate::four_results::Outcome::TimedWin(winner)
                    } else {
                        crate::four_results::Outcome::Team(winner)
                    }),
                )?;
            }
            return Ok(());
        }
        if let Phase::Armed { round } = r.model.phase
            && r.model.hidden_catch.is_some()
        {
            let roster = r
                .model
                .members
                .values()
                .map(|m| (m.slot, m.team))
                .collect::<Vec<_>>();
            let selector = r.selector;
            if let Some((hc_packets, winner_slot)) = r
                .model
                .hidden_catch
                .as_mut()
                .expect("hc")
                .poll_timeout(&roster, selector, Instant::now())?
            {
                let win_team = roster
                    .iter()
                    .find_map(|&(s, t)| (s == winner_slot).then_some(t))
                    .unwrap_or(0);
                let mut next = r.model.clone();
                next.end(round)?;
                let rank_payload = hc_packets
                    .iter()
                    .find_map(|&(_, op, ref b)| {
                        (op == wire::f2_result175::RESULT175_OPCODE).then(|| b.clone())
                    })
                    .unwrap_or_default();
                let returning = packet(
                    wire::f2_result175::RETURN180_OPCODE,
                    wire::return180(selector as u8)?,
                );
                let mut effects =
                    r.outcome_batches(&next, round, packet(175, rank_payload), returning)?;
                let pre_packets: Vec<(String, Reply)> = hc_packets
                    .into_iter()
                    .filter(|&(_, op, _)| op != wire::f2_result175::RESULT175_OPCODE)
                    .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                    .collect();
                if !pre_packets.is_empty() {
                    for peer in Runtime::transport_representatives(next.members.values()) {
                        let mut pre_batch =
                            Runtime::member_batch(peer.key, Some(round), 0, pre_packets.clone());
                        pre_batch.guard = Guard::Outcome(peer.key, round);
                        effects.insert(0, (peer.key.identity, pre_batch));
                    }
                }
                r.publish_outcome(
                    next,
                    effects,
                    Some(crate::four_results::Outcome::Team(win_team)),
                )?;
            }
            return Ok(());
        }
        if r.journal
            .as_ref()
            .map(|j| j.ready())
            .transpose()?
            .is_some_and(|ready| !ready)
        {
            return Ok(());
        }
        if r.abort.is_some() {
            return r.abort_refresh();
        }
        if let Some(barrier) = r
            .model
            .stage_clear
            .as_ref()
            .and_then(|stage| stage.pending.as_ref())
        {
            return if barrier.expired(Instant::now()) {
                Err(err("StageClear ACK deadline"))
            } else {
                Ok(())
            };
        }
        if r.rules.result == ResultPolicy::Disabled {
            return Ok(());
        }
        let Phase::Armed { round } = r.model.phase else {
            return Ok(());
        };
        if !r.model.valid_round_roster() {
            return Ok(());
        }
        if r.model.coop_single_team_round_active() && !r.rules.team_results() {
            return Ok(());
        }
        let now = Instant::now();
        let rank = if r.rules.team_results() {
            let Some(outcome) = crate::four_results::outcome(&r.model, now) else {
                return Ok(());
            };
            if outcome == crate::four_results::Outcome::CoopVictory
                && r.model
                    .stage_clear
                    .as_ref()
                    .is_some_and(|stage| stage.index + 1 < r.model.stage_maps.len())
            {
                return r.advance_stage_clear(round, now);
            }
            let body = if r.rules.result == ResultPolicy::Players {
                let roster = r
                    .model
                    .participants
                    .values()
                    .map(|p| (p.member.slot, p.member.team))
                    .collect::<Vec<_>>();
                match outcome {
                    crate::four_results::Outcome::Team(team)
                    | crate::four_results::Outcome::TimedWin(team) => {
                        wire::rank175_players(&roster, team)?
                    }
                    crate::four_results::Outcome::AllDead
                    | crate::four_results::Outcome::CoopTimeout => {
                        if r.model.coop_single_team_round_active() {
                            wire::f3_pve::rank175_coop_all_dead_players(&roster)?
                        } else {
                            wire::rank175_all_dead_players(&roster)?
                        }
                    }
                    crate::four_results::Outcome::CoopVictory => {
                        wire::f3_pve::rank175_coop_victory_players(&roster)?
                    }
                }
            } else if let crate::four_results::Outcome::Team(team)
            | crate::four_results::Outcome::TimedWin(team) = outcome
            {
                crate::four_results::rank_body(r.model.round_teams(), team)?
            } else {
                return Err(err("all-dead outside managed player result policy"));
            };
            packet(175, body)
        } else {
            let members: Vec<_> = r.model.members.values().collect();
            let dead: Vec<_> = members
                .iter()
                .filter_map(|m| m.life.death.map(|at| (m.slot, at)))
                .collect();
            let settle_window = r.model.settle_window();
            let alias = if dead.len() == 2 {
                if dead
                    .iter()
                    .any(|(_, at)| now.duration_since(*at) < settle_window)
                {
                    return Ok(());
                }
                Template::AllDead175
            } else if let Some(&(slot, at)) = dead.first() {
                if now.duration_since(at) < settle_window
                    || r.model.bombs.pending()
                    || !members.iter().any(|m| {
                        m.slot != slot
                            && m.life.survivor.is_some_and(|s| {
                                s > at && m.life.current_survivor(s, r.model.last_blast)
                            })
                    })
                {
                    return Ok(());
                }
                if slot == 0 {
                    Template::SlotOneWins175
                } else {
                    Template::SlotZeroWins175
                }
            } else {
                return Ok(());
            };
            r.reply(alias, None)
        };
        let mut next = r.model.clone();
        next.end(round)?;
        if next.stage_clear.take().is_some() {
            next.terrain = r.maps.as_ref().expect("StageClear catalog").choices[r.selected_map]
                .terrain
                .clone();
        }
        // 180 keeps the known selector byte and the existing mode in the room
        // context. The other two bytes are flags, not a room-mode carrier.
        let returning = if r.rules.team_results() {
            packet(180, crate::four_results::return_body(r.selector as u8)?)
        } else {
            r.reply(
                Template::Return180,
                Some(wire::selector_reply(
                    r.body(Template::Return180),
                    180,
                    r.selector as u8,
                )?),
            )
        };
        let effects = r.outcome_batches(&next, round, rank, returning)?;
        r.publish(next, effects)
    }
    pub fn handles(opcode: u32) -> bool {
        matches!(
            opcode,
            44 | 59
                | 79
                | 81
                | 82
                | 585
                | 86
                | 95
                | 92
                | 97
                | 104
                | 99
                | 528
                | 127
                | 96
                | 266
                | 190
                | 124
                | 123
                | 118
                | 119
                | 122
                | 126
                | 138
                | 139
                | 142
                | 148
                | 167
                | 172
                | 202
                | 228
        ) || is_f3_probe_opcode(opcode)
    }
    pub(crate) fn handles_room_packet(&self, opcode: u32) -> bool {
        Self::handles(opcode)
            || (matches!(opcode, 90 | 101 | 102 | 103 | 105 | 147)
                && self.shared.lock().is_ok_and(|r| {
                    if opcode == 147 {
                        r.model.stage_clear.is_some()
                    } else {
                        r.rules.c2_c3.utilities
                    }
                }))
            || (is_f2_inround_opcode(opcode)
                && self
                    .shared
                    .lock()
                    .is_ok_and(|r| r.model.handles_f2_inround(opcode)))
            || (is_hidden_catch_opcode(opcode)
                && self
                    .shared
                    .lock()
                    .is_ok_and(|r| r.model.hidden_catch.is_some()))
    }
    pub fn valid(&self, batch: &Batch) -> bool {
        let Ok(r) = self.shared.lock() else {
            return false;
        };
        if let Some((source, round, ref digest, _)) = batch.action_complete
            && (!r.model.current(source)
                || r.model.phase != (Phase::Armed { round })
                || !r.model.members[&source.identity]
                    .life
                    .clear_deliverable(digest))
        {
            return false;
        }
        if batch
            .map_revision
            .is_some_and(|revision| revision != r.map_revision)
        {
            return false;
        }
        if !batch
            .origin
            .as_ref()
            .is_some_and(|(scope, identity, connection)| {
                Arc::ptr_eq(scope, &r.scope)
                    && *identity == self.identity
                    && *connection == self.connection
            })
        {
            return false;
        }
        if r.channels
            .get(&self.identity)
            .is_none_or(|c| c.connection != self.connection)
        {
            return false;
        }
        if batch.subject.is_some_and(|key| !r.model.current(key)) {
            return false;
        }
        if batch.setup_partner.is_some_and(|key| !r.model.current(key)) {
            return false;
        }
        match batch.guard {
            Guard::Channel => true,
            Guard::StageClear {
                member,
                round,
                index,
            } => {
                r.model.deliverable(member, Some(round))
                    && r.model.stage_clear.as_ref().is_some_and(|stage| {
                        stage.round == round && stage.index == index && stage.pending.is_some()
                    })
            }
            Guard::RoomChat {
                recipient,
                source,
                round,
                in_battle,
            } => {
                ((in_battle && r.model.phase != Phase::Idle)
                    || (!in_battle && r.model.phase == Phase::Idle))
                    && r.model.round_generation() == round
                    && r.model.current(recipient)
                    && r.model.current(source)
                    && [recipient, source].iter().all(|key| {
                        r.channels.get(&key.identity).is_some_and(|channel| {
                            channel.connection == key.connection
                                && channel.relay_authority.as_ref().is_some_and(|authority| {
                                    authority.owns(key.identity, key.connection)
                                })
                        })
                    })
            }
            Guard::Departure {
                recipient,
                source,
                round,
            } => r.model.departure_deliverable(source, recipient, round),
            Guard::Bomb { member, ref ticket } => {
                r.model.deliverable(member, Some(ticket.round))
                    && r.model.bombs.deliverable(ticket, member)
            }
            Guard::ScriptBomb { member, round } => {
                r.model.current(member) && r.model.phase == Phase::Armed { round }
            }
            Guard::Member(key, round) => r.model.deliverable(key, round),
            Guard::Outcome(key, round) => r.model.outcome_deliverable(key, round),
            Guard::Life {
                recipient,
                source,
                round,
                ref clear21,
            } => {
                r.model.deliverable(recipient, Some(round))
                    && r.model.current(source)
                    && matches!(r.model.phase,Phase::Armed { round:current } if current==round)
                    && clear21.as_ref().is_none_or(|(digest, at)| {
                        r.model.members[&source.identity].life.forward21_valid(
                            digest,
                            *at,
                            r.model.last_blast,
                        )
                    })
            }
            Guard::Lobby {
                identity,
                connection,
                visit,
            } => {
                identity == self.identity
                    && connection == self.connection
                    && !r.model.members.contains_key(&identity)
                    && *r.last_visits.get(&identity).unwrap_or(&0) == visit
            }
        }
    }
    pub fn project(&self, reply: &Reply) -> io::Result<Option<Reply>> {
        let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        match reply.opcode {
            106 => {
                let id =
                    read_uint(&reply.payload[1..5], Width::U32).map_err(io::Error::other)? as u32;
                match r.model.members.get(&id) {
                    Some(m) => Ok(Some(r.player(m, r.model.host)?)),
                    None => Ok(None),
                }
            }
            110 => {
                let slot =
                    read_uint(&reply.payload[..1], Width::U8).map_err(io::Error::other)? as u8;
                match r.model.members.values().find(|m| m.slot == slot) {
                    Some(m) => Ok(Some(r.slot(m, r.model.host)?)),
                    None => Ok(None),
                }
            }
            117 => Ok(Some(r.reply(Template::Map117, None))),
            _ => Ok(Some(reply.clone())),
        }
    }
    /// Prepare under the room owner before any158 socket write. A moved bomb
    /// receives the measured short158 before its existing explosion deadline.
    pub fn prepare_delivery(&self, batch: &mut Batch) -> io::Result<bool> {
        if !self.valid(batch) {
            return Ok(false);
        }
        if let Some((ticket, recipient)) = &batch.bomb_complete {
            if batch.packets.len() != 1 || batch.packets[0].1.opcode != 158 {
                return Err(err("invalid bomb deadline batch"));
            }
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if !runtime.model.deliverable(*recipient, Some(ticket.round))
                || !runtime.model.bombs.deliverable(ticket, *recipient)
            {
                return Ok(false);
            }
            let rebind = runtime.model.bombs.prepare_blast(ticket, *recipient)?;
            if let Some(partner) = batch.bomb_partner
                && (!runtime.model.deliverable(partner, Some(ticket.round))
                    || !runtime.model.bombs.deliverable(ticket, partner)
                    || runtime.model.bombs.prepare_blast(ticket, partner)? != rebind)
            {
                return Err(err("invalid shared-client blast delivery"));
            }
            if rebind {
                batch.packets.insert(
                    0,
                    (
                        "bomb_rebind158".into(),
                        packet(158, wire::rebind158(ticket.id)?),
                    ),
                );
            }
        }
        Ok(true)
    }
    pub fn finish(&self, batch: &Batch) -> io::Result<()> {
        if let Guard::StageClear {
            member,
            round,
            index,
        } = batch.guard
        {
            let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if r.model.current(member)
                && let Some(stage) = r
                    .model
                    .stage_clear
                    .as_mut()
                    .filter(|stage| stage.round == round && stage.index == index)
                && let Some(barrier) = stage.pending.as_mut()
            {
                barrier.delivered(member);
            }
        }
        if let Some((source, round, ref digest, recipient)) = batch.needle_credit_complete {
            let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if r.model.current(source) && r.model.phase == (Phase::Armed { round }) {
                r.model
                    .members
                    .get_mut(&source.identity)
                    .expect("current source")
                    .life
                    .needle_credit_delivered(digest, recipient);
            }
        }
        if let Some((source, round, ref digest, recipient)) = batch.action_complete {
            let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if r.model.current(source) && r.model.phase == (Phase::Armed { round }) {
                r.model
                    .members
                    .get_mut(&source.identity)
                    .expect("current source")
                    .life
                    .action_delivered(digest, recipient);
            }
        }

        if let Some((source, recipient, round)) = batch.departure_complete {
            self.shared
                .lock()
                .map_err(|_| err("room unavailable"))?
                .model
                .departure_delivered(source, recipient, round)?;
        }
        if let Some((source, round, digest, recipient)) = &batch.life_complete {
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if runtime.model.current(*source)
                && runtime.model.current(*recipient)
                && runtime.model.phase == (Phase::Armed { round: *round })
            {
                runtime
                    .model
                    .members
                    .get_mut(&source.identity)
                    .expect("current source")
                    .life
                    .report_delivered(digest, *recipient);
            }
        }
        if let Some((recipient, round)) = batch.abort_return_complete {
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if !runtime.model.outcome_deliverable(recipient, round) {
                return Err(err("stale abort return completion"));
            }
            let job = runtime
                .abort
                .as_mut()
                .filter(|j| j.round == round && !j.completed)
                .ok_or_else(|| err("missing abort return job"))?;
            if !job.returned.insert(recipient) {
                return Err(err("duplicate abort return completion"));
            }
        }
        if let Some((recipient, round)) = batch.outcome_complete {
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            let mut next = runtime.model.clone();
            next.refreshed(recipient, round)?;
            if let Some(partner) = batch.outcome_partner {
                next.refreshed(partner, round)?;
            }
            runtime.model = next;
            if runtime.model.phase == Phase::Idle
                && let Some(job) = runtime.abort.as_mut()
            {
                job.completed = true;
            }
        }
        if let Some((ticket, recipient)) = &batch.bomb_complete {
            let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
            if !runtime.model.bombs.delivered(ticket, *recipient)
                || batch
                    .bomb_partner
                    .is_some_and(|p| !runtime.model.bombs.delivered(ticket, p))
            {
                return Err(err("stale bomb delivery completion"));
            }
            if !runtime.model.bombs.active(ticket) {
                runtime
                    .model
                    .commit_blast(ticket.round, ticket.id, Instant::now());
            }
        }

        if let Some(key) = batch.setup {
            let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            let mut next = r.model.clone();
            let mut changed = None;
            for member in [Some(key), batch.setup_partner].into_iter().flatten() {
                if r.rules.c2_c3.utilities
                    && next.current(member)
                    && next.members[&member.identity].setup
                {
                    continue;
                }
                if next
                    .members
                    .get(&member.identity)
                    .is_some_and(|m| m.pending_team.is_some())
                {
                    changed = Some(member);
                }
                next.setup(member)?;
            }
            if let Some(subject) = changed {
                let mut effects = Vec::new();
                r.choice_effects(&next, subject, &mut effects)?;
                r.publish(next, effects)?;
            } else {
                r.model = next;
            }
        }
        Ok(())
    }
    fn validate_character(runtime: &Runtime, member: Membership, character: u16) -> io::Result<()> {
        if !runtime.rules.player_choices {
            return Err(err("character choice disabled"));
        }
        let catalog = runtime
            .managed_round
            .as_ref()
            .and_then(|p| p.characters.as_ref())
            .ok_or_else(|| err("character persistence needs measured catalog"))?;
        catalog.get(character)?;
        if !runtime.model.current(member) {
            return Err(err("stale character membership"));
        }
        Ok(())
    }
    pub(crate) fn restore_character(&self, character: u16) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        Self::validate_character(&runtime, member.key, 0)?;
        let effective = match Self::validate_character(&runtime, member.key, character) {
            Ok(()) => character,
            Err(_) if runtime.rules.c2_c3.utilities => 0,
            Err(e) => return Err(e),
        };
        if effective == 0 || effective == 1 {
            runtime.model.restore_character(member.key, effective)
        } else if runtime.rules.c2_c3.utilities
            || (runtime.rules.allow_class_c_characters && crate::characters::is_class_c(effective))
        {
            // Use the baseline restore fence to validate pre-setup ownership
            // and phase before installing any catalog-admitted character key.
            runtime.model.restore_character(member.key, 0)?;
            runtime
                .model
                .members
                .get_mut(&self.identity)
                .expect("current member")
                .character = Some(effective);
            Ok(())
        } else {
            runtime.model.restore_character(member.key, effective)
        }
    }
    pub(crate) fn set_accessories(
        &self,
        accessories: kr_wire::kr00967::SlotAccessoryPacket,
        fanfare: Option<u16>,
    ) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        if !runtime.model.current(member.key) || !matches!(runtime.model.phase, Phase::Idle) {
            return Err(err("accessories require idle room membership"));
        }
        let current = runtime
            .model
            .members
            .get_mut(&self.identity)
            .expect("current member");
        current.accessories = accessories;
        current.fanfare = fanfare;
        Ok(())
    }
    pub(crate) fn set_pet(&self, pet: Option<kr_wire::kr00967::PetInfo>) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        if !runtime.model.current(member.key) || !matches!(runtime.model.phase, Phase::Idle) {
            return Err(err("pet requires idle room membership"));
        }
        runtime
            .model
            .members
            .get_mut(&self.identity)
            .expect("current member")
            .pet = pet;
        Ok(())
    }
    pub(crate) fn set_level(&self, level: u16) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        if !runtime.model.current(member.key) || !matches!(runtime.model.phase, Phase::Idle) {
            return Err(err("level requires idle room membership"));
        }
        runtime
            .model
            .members
            .get_mut(&self.identity)
            .expect("current member")
            .level = level;
        Ok(())
    }
    pub(crate) fn set_bot_carried_needle(&self, enabled: bool) -> io::Result<()> {
        let mut runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = runtime.member(self.identity, self.connection)?;
        if !runtime.model.current(member.key) || !matches!(runtime.model.phase, Phase::Idle) {
            return Err(err("bot carried needle requires idle room membership"));
        }
        runtime
            .model
            .members
            .get_mut(&self.identity)
            .expect("current member")
            .bot_carried_needle = enabled;
        Ok(())
    }

    pub(crate) fn select_custom_map(&self, sel: CustomMapRoomSelection<'_>) -> io::Result<()> {
        let CustomMapRoomSelection {
            code,
            table_index,
            width,
            height,
            spawn_count,
            block_cells,
            broadcast_117,
        } = sel;
        let (_, _, map_name) = wire::custom_map::custom_map_spec_by_code(code)
            .ok_or_else(|| err("invalid custom map code"))?;
        if (width, height)
            != wire::custom_map::custom_map_spec_by_code(code)
                .map(|(w, h, _)| (w, h))
                .unwrap_or_default()
        {
            return Err(err("custom map dimensions mismatch"));
        }
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let member = r.member(self.identity, self.connection)?;
        if !matches!(r.model.phase, Phase::Idle) || r.model.host != Some(member.key.identity) {
            return Err(err("custom map selection requires idle room host"));
        }
        if r.model.members.len() > spawn_count {
            return Err(err("roster exceeds custom map spawns"));
        }
        let w_u8 = u8::try_from(width).map_err(|_| err("custom map width"))?;
        let h_u8 = u8::try_from(height).map_err(|_| err("custom map height"))?;
        let terrain = crate::terrain::Terrain::from_custom_map_blocks(w_u8, h_u8, block_cells)?;
        let (floor, floor_body) =
            pickups::Catalog::from_custom_map_blocks(w_u8, h_u8, block_cells)?;
        let start_template = r
            .maps
            .as_ref()
            .and_then(|m| m.choices[0].bodies.get(&Template::Start121))
            .or_else(|| {
                r.managed_round
                    .as_ref()
                    .and_then(|p| p.bodies.get(&Template::Start121))
            })
            .or_else(|| r.bodies.get(&Template::Start121))
            .ok_or_else(|| err("missing Start121 template"))?
            .clone();
        let play_template = r
            .maps
            .as_ref()
            .and_then(|m| m.choices[0].bodies.get(&Template::Play196))
            .or_else(|| r.bodies.get(&Template::Play196))
            .ok_or_else(|| err("missing Play196 template"))?
            .clone();
        let map117_body = wire::custom_map::encode_custom_map_117(code, table_index)?;
        let start121_body = wire::custom_map::project_custom_map_start121(
            &start_template,
            code,
            map_name.as_bytes(),
            table_index,
        )?;
        let play196_body = wire::custom_map::project_custom_map_play196(&play_template, code)?;

        let mut next = r.model.clone();
        next.choose_map(member.key)?;
        next.enable_custom_map_solo_start(spawn_count);
        next.terrain = Some(terrain);
        next.pickups.finish();
        next.last_blast = None;
        next.waiting.random_map = false;

        let revision = r
            .map_revision
            .checked_add(1)
            .ok_or_else(|| err("map revision exhausted"))?;
        let mut effects = Vec::new();
        if broadcast_117 {
            let map_pkt = packet(117, map117_body.clone());
            for peer in next
                .members
                .values()
                .filter(|m| m.key == member.key || m.setup || r.requested.contains(&m.key))
            {
                let mut packets = vec![("selected117".into(), map_pkt.clone())];
                for subject in next.members.values().filter(|m| m.setup) {
                    packets.push((
                        format!("map-ready110-{}", subject.slot),
                        r.slot(subject, next.host)?,
                    ));
                }
                let mut batch = Runtime::member_batch(peer.key, None, 0, packets);
                batch.map_revision = Some(revision);
                effects.push((peer.key.identity, batch));
            }
        }
        r.bodies.insert(Template::Map117, map117_body);
        r.bodies.insert(Template::Start121, start121_body);
        r.bodies.insert(Template::Play196, play196_body);
        r.bodies.insert(Template::Floor582, floor_body);
        r.selected_map = usize::MAX;
        r.map_revision = revision;
        r.floor_catalog = floor;
        r.publish(next, effects)
    }

    pub(crate) fn set_initial_no_items(&self, enabled: bool) -> io::Result<()> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.rules.c2_c3.utilities && r.model.phase == Phase::Idle {
            r.model.waiting.no_items = enabled;
        }
        Ok(())
    }

    pub(crate) fn host_set_no_items(&self, explicit: Option<bool>) -> io::Result<bool> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if !r.rules.c2_c3.utilities {
            return Err(err("No-Item toggle requires C2 room utilities"));
        }
        let host = r.member(self.identity, self.connection)?;
        let mut next = r.model.clone();
        next.host_utility(host.key)?;
        let target = explicit.unwrap_or(!next.waiting.no_items);
        let mut effects = Vec::new();
        if next.waiting.no_items != target {
            next.waiting.no_items = target;
            next.choose_map(host.key)?;
            for subject in next.members.values().filter(|m| m.setup) {
                effects.extend(r.waiting_effects(
                    &next,
                    "options-ready110",
                    r.slot(subject, next.host)?,
                ));
            }
        }
        r.publish(next, effects)?;
        Ok(target)
    }

    pub(crate) fn host_select_map_by_name(&self, query: &str) -> io::Result<(u16, String, bool)> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if !r.rules.c2_c3.utilities {
            return Err(err("map command requires C2 room utilities"));
        }
        let host = r.member(self.identity, self.connection)?;
        let mut next = r.model.clone();
        next.host_utility(host.key)?;
        let trimmed = query.trim();
        let (chosen, is_random) = if trimmed.eq_ignore_ascii_case("random") {
            (r.random_waiting_map(next.members.len())?, true)
        } else {
            let catalog = r
                .maps
                .as_ref()
                .ok_or_else(|| err("map command requires a map catalog"))?;
            let maybe_code = trimmed.parse::<u16>().ok();
            let found = catalog
                .choices
                .iter()
                .enumerate()
                .find(|(_, choice)| {
                    if maybe_code == Some(choice.code) {
                        return true;
                    }
                    choice
                        .bodies
                        .get(&Template::Start121)
                        .and_then(|b| wire::start121_map_context(b).ok())
                        .is_some_and(|ctx| {
                            String::from_utf8_lossy(&ctx.name).eq_ignore_ascii_case(trimmed)
                        })
                })
                .map(|(idx, _)| idx)
                .ok_or_else(|| err("unknown map name or code"))?;
            if next.members.len() > catalog.choices[found].spawn_count {
                return Err(err("roster exceeds selected map spawns"));
            }
            (found, false)
        };
        let mut effects = Vec::new();
        let (selected_idx, revision) =
            r.select_waiting_map(&mut next, host.key, chosen, &mut effects)?;
        next.waiting.random_map = is_random;
        let (code, name, floor) = {
            let choice = &r.maps.as_ref().expect("catalog").choices[selected_idx];
            let name = choice
                .bodies
                .get(&Template::Start121)
                .and_then(|b| wire::start121_map_context(b).ok())
                .map(|ctx| String::from_utf8_lossy(&ctx.name).into_owned())
                .unwrap_or_else(|| format!("Map{}", choice.code));
            (choice.code, name, choice.floor.clone())
        };
        r.publish(next, effects)?;
        let waiting_mode = r.model.waiting.mode;
        r.model.clear_custom_map_solo_start(waiting_mode);
        r.selected_map = selected_idx;
        r.map_revision = revision;
        r.floor_catalog = floor;
        Ok((code, name, is_random))
    }
    fn is_class_c_auto_reset(
        rules: &rules::RoomRules,
        phase: &Phase,
        member: &crate::room::Member,
        character: u16,
    ) -> bool {
        rules.allow_class_c_characters
            && matches!(*phase, Phase::Idle | Phase::Ending { .. })
            && member.character.is_some_and(crate::characters::is_class_c)
            && character == 0
    }
    pub(crate) fn prepare_character(&self, body: &[u8]) -> io::Result<Option<(Membership, u16)>> {
        let runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if runtime.f2_fences_packet(92) {
            return Ok(None);
        }
        let member = runtime.member(self.identity, self.connection)?;
        let character = wire::character92(body)?;
        if !runtime.rules.player_choices {
            return Err(err("character choice disabled"));
        }
        if Self::is_class_c_auto_reset(&runtime.rules, &runtime.model.phase, &member, character) {
            return Ok(None);
        }
        // Validate phase/setup/current membership before a soft rejection. This
        // preview never clears Ready in the published room or touches the DB.
        let mut preview = runtime.model.clone();
        preview.choose(member.key, member.character, None)?;
        let catalog = runtime
            .managed_round
            .as_ref()
            .and_then(|p| p.characters.as_ref())
            .ok_or_else(|| err("character persistence needs measured catalog"))?;
        if catalog.get(character).is_err() {
            return Ok(None);
        }
        Self::validate_character(&runtime, member.key, character)?;
        Ok(Some((member.key, character)))
    }
    pub(crate) fn persisted_character(
        &self,
        member: Membership,
        body: &[u8],
    ) -> io::Result<Observation> {
        self.packet_owned(92, body, Some(member), None)
    }
    pub fn packet(&self, opcode: u32, body: &[u8]) -> io::Result<Observation> {
        self.packet_owned(opcode, body, None, None)
    }
    pub(crate) fn is_active_member(&self) -> bool {
        self.shared
            .lock()
            .is_ok_and(|r| r.member(self.identity, self.connection).is_ok())
    }
    pub(crate) fn owns_slot(&self, slot: u8) -> io::Result<bool> {
        let runtime = self.shared.lock().map_err(|_| err("room unavailable"))?;
        Ok(runtime.member(self.identity, self.connection)?.slot == slot)
    }
    pub(crate) fn select_local_roster(
        &self,
        opcode: u32,
        body: &[u8],
        roster: &[u32],
    ) -> io::Result<Observation> {
        if !matches!(opcode, 81 | 82)
            || !(1..=2).contains(&roster.len())
            || roster.first() != Some(&self.identity)
        {
            return Err(err("invalid local room selection"));
        }
        self.packet_owned(opcode, body, None, Some(roster))
    }
    /// Room-wide native commands on the waiting-room transport. The two
    /// accounts are checked and mutated together before any batch is visible.
    pub(crate) fn local_waiting_room(&self, opcode: u32, body: &[u8]) -> io::Result<()> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        let primary = r.member(self.identity, self.connection)?.key;
        let members = r.local_members(primary)?;
        if opcode == 585 && members.iter().all(|m| r.requested.contains(&m.key)) {
            drop(r);
            return self.packet(585, body).map(|_| ());
        }
        if r.model.phase != Phase::Idle {
            return Err(err("local waiting room command outside idle phase"));
        }
        match opcode {
            585 if wire::zero585_setup(body)?
                && members.iter().all(|m| !r.requested.contains(&m.key)) =>
            {
                let mut effects = Vec::new();
                let mut pairs = Vec::new();
                let mut roster: Vec<_> = r.model.members.values().collect();
                roster.sort_by_key(|m| m.slot);
                for member in roster {
                    let mut batch = Runtime::member_batch(
                        primary,
                        None,
                        0,
                        vec![
                            ("local106".into(), r.player(member, r.model.host)?),
                            ("local110".into(), r.slot(member, r.model.host)?),
                        ],
                    );
                    batch.subject = Some(member.key);
                    effects.push((primary.identity, batch));
                    if member.key != primary {
                        pairs.push((primary, member.key));
                    }
                }
                for peer in Runtime::transport_representatives(r.model.members.values()) {
                    if peer.key.connection == primary.connection || !r.requested.contains(&peer.key)
                    {
                        continue;
                    }
                    for member in &members {
                        let mut batch = Runtime::member_batch(
                            peer.key,
                            None,
                            0,
                            vec![("peer106".into(), r.player(member, r.model.host)?)],
                        );
                        batch.subject = Some(member.key);
                        effects.push((peer.key.identity, batch));
                        pairs.push((peer.key, member.key));
                    }
                }
                let mut final_batch = Runtime::member_batch(
                    primary,
                    None,
                    0,
                    vec![
                        ("table238".into(), r.reply(Template::Table238, None)),
                        ("map117".into(), r.reply(Template::Map117, None)),
                    ],
                );
                final_batch.setup = Some(primary);
                final_batch.setup_partner = Some(members[1].key);
                effects.push((primary.identity, final_batch));
                let model = r.model.clone();
                r.publish(model, effects)?;
                r.requested.extend(members.iter().map(|member| member.key));
                r.rostered.extend(pairs);
            }
            86 if body.is_empty() => {
                let mut next = r.model.clone();
                for member in &members {
                    next.leave(member.key)?;
                }
                let mut effects = Vec::new();
                for peer in Runtime::transport_representatives(next.members.values()) {
                    let mut packets = Vec::new();
                    for member in &members {
                        packets
                            .push(("remove107".into(), packet(107, room_wire::removal(member)?)));
                    }
                    for member in next
                        .members
                        .values()
                        .filter(|m| m.key.connection == peer.key.connection)
                    {
                        packets.push(("survivor110".into(), r.slot(member, next.host)?));
                    }
                    effects.push((
                        peer.key.identity,
                        Runtime::member_batch(peer.key, None, 0, packets),
                    ));
                }
                effects.push((
                    primary.identity,
                    r.lobby_batch(
                        primary.identity,
                        self.connection,
                        1000,
                        vec![("return241".into(), r.ready.clone())],
                    ),
                ));
                r.publish(next, effects)?;
                for member in &members {
                    r.requested.remove(&member.key);
                    r.rostered.retain(|(recipient, subject)| {
                        *recipient != member.key && *subject != member.key
                    });
                }
            }
            _ => return Err(err("unsupported local waiting-room request")),
        }
        Ok(())
    }
    /// Opt-in patched949x room-waiting chat. Caller authorizes account and rate;
    /// sender identity comes only from its current DB-backed channel owner.
    pub(crate) fn room_chat(&self, body: &[u8]) -> io::Result<()> {
        self.room_chat_with_mode(body, false)
    }
    pub(crate) fn room_chat_with_mode(&self, body: &[u8], allow_in_battle: bool) -> io::Result<()> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.public_key.is_none() || (!allow_in_battle && r.model.phase != Phase::Idle) {
            return Err(err("room chat requires managed waiting room"));
        }
        let in_battle = r.model.phase != Phase::Idle;
        let source = r.member(self.identity, self.connection)?;
        if !source.setup {
            return Err(err("room chat before setup"));
        }
        let authority = r
            .channels
            .get(&self.identity)
            .filter(|channel| channel.connection == self.connection)
            .and_then(|channel| channel.relay_authority.as_ref())
            .filter(|authority| authority.owns(self.identity, self.connection))
            .ok_or_else(|| err("room chat has no current account owner"))?;
        let reply = packet(
            28,
            wire::chat28_from18(&authority.player().display_name, body)?,
        );
        let mut effects = Vec::new();
        for recipient in Runtime::transport_representatives(
            r.model.members.values().filter(|member| member.setup),
        ) {
            let mut batch = Runtime::member_batch(
                recipient.key,
                None,
                0,
                vec![("room-chat28".into(), reply.clone())],
            );
            batch.guard = Guard::RoomChat {
                recipient: recipient.key,
                source: source.key,
                round: r.model.round_generation(),
                in_battle,
            };
            effects.push((recipient.key.identity, batch));
        }
        let next = r.model.clone();
        r.publish(next, effects)
    }
    /// Source revocation/expiry is checked at the recipient's write boundary.
    /// No room lock crosses the database wait. The ordinary serving loop also
    /// reauthorizes the recipient and rechecks the complete membership guard.
    pub(crate) async fn authorize_batch_source(&self, batch: &Batch) -> io::Result<bool> {
        let Guard::RoomChat { source, .. } = batch.guard else {
            return Ok(true);
        };
        if !self.valid(batch) {
            return Ok(false);
        }
        let authority = {
            let r = self.shared.lock().map_err(|_| err("room unavailable"))?;
            r.channels
                .get(&source.identity)
                .and_then(|channel| channel.relay_authority.clone())
                .ok_or_else(|| err("chat source channel unavailable"))?
        };
        Ok(authority.check_idle().await.is_ok() && self.valid(batch))
    }
    fn packet_owned(
        &self,
        opcode: u32,
        body: &[u8],
        expected: Option<Membership>,
        selection_roster: Option<&[u32]>,
    ) -> io::Result<Observation> {
        let mut r = self.shared.lock().map_err(|_| err("room unavailable"))?;
        if r.channels
            .get(&self.identity)
            .is_none_or(|c| c.connection != self.connection)
        {
            return Err(err("stale room channel"));
        }
        if r.public_key.is_some()
            && r.managed_round.is_none()
            && !matches!(opcode, 81 | 82 | 585 | 86 | 528 | 96 | 266 | 205)
            && !(r.rules.player_choices && matches!(opcode, 92 | 95 | 97))
            && !(r.rules.c2_c3.utilities && matches!(opcode, 90 | 101 | 102 | 103 | 105 | 118))
        {
            return Err(err("managed room selection does not yet serve gameplay"));
        }
        let observe_f3_spawn = r.emit_f3_spawn_203_204() && is_f3_probe_opcode(opcode);
        if r.f2_fences_packet(opcode)
            && Self::handles(opcode)
            && !observe_f3_spawn
            && !matches!(opcode, 203 | 205 | 306)
        {
            if matches!(opcode, 81 | 82) {
                return Err(err("F2 runtime freezes admission during a round"));
            }
            r.member(self.identity, self.connection)?;
            // The carrier loaded through the normal KR barrier. Its client
            // reports grant no F2 event or legacy result authority.
            return Ok(Observation::default());
        }
        if expected.is_some_and(|key| {
            !r.model.current(key)
                || key.identity != self.identity
                || key.connection != self.connection
        }) {
            return Err(err("stale persisted character completion"));
        }
        if opcode == 44 {
            // Polite CA Hero / Lua quest trigger guard (`13B` `C->S 44`): consume with 0 disconnects.
            if wire::f2_special::LuaQuestTrigger44::decode(body).is_ok() || body.len() <= 64 {
                return Ok(Observation::default());
            }
            return Err(err("unsupported Lua trigger 44 envelope"));
        }
        if r.model.hidden_catch.is_some()
            && is_hidden_catch_opcode(opcode)
            && !is_hidden_catch_start_trigger(r.room_mode(), opcode)
        {
            let member = r.member(self.identity, self.connection)?;
            let selector = r.selector;
            match opcode {
                wire::hidden_catch::HC_C2S_READY_240 => {
                    let mut next = r.model.clone();
                    next.hidden_catch
                        .as_mut()
                        .expect("hc")
                        .record_ready_240(member.slot);
                    let mut effects = Vec::new();
                    if let Phase::Armed { round } = next.phase {
                        let roster = next
                            .members
                            .values()
                            .map(|m| (m.slot, m.team))
                            .collect::<Vec<_>>();
                        let hc_pkts = next
                            .hidden_catch
                            .as_mut()
                            .expect("hc")
                            .try_start_round(&roster, Instant::now())?;
                        let hc_replies: Vec<(String, Reply)> = hc_pkts
                            .into_iter()
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        if !hc_replies.is_empty() {
                            for peer in Runtime::transport_representatives(next.members.values()) {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        400,
                                        hc_replies.clone(),
                                    ),
                                ));
                            }
                        }
                    }
                    r.publish(next, effects)?;
                    return Ok(Observation::default());
                }
                wire::hidden_catch::HC_C2S_SPACE_CLICK_237
                | wire::hidden_catch::HC_C2S_ITEM_USE_245 => {
                    let Phase::Armed { round } = r.model.phase else {
                        return Ok(Observation::default());
                    };
                    let hc_pkts = r
                        .model
                        .hidden_catch
                        .as_mut()
                        .expect("hc")
                        .on_stamp_trigger_127(member.slot)?;
                    if !hc_pkts.is_empty() {
                        let replies: Vec<(String, Reply)> = hc_pkts
                            .into_iter()
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        let effects = vec![(
                            member.key.identity,
                            Runtime::member_batch(member.key, Some(round), 0, replies),
                        )];
                        let next = r.model.clone();
                        r.publish(next, effects)?;
                    }
                    return Ok(Observation::default());
                }
                wire::hidden_catch::HC_C2S_CLICK_238 => {
                    let Phase::Armed { round } = r.model.phase else {
                        return Ok(Observation::default());
                    };
                    let roster = r
                        .model
                        .members
                        .values()
                        .map(|m| (m.slot, m.team))
                        .collect::<Vec<_>>();
                    let (hc_packets, settled_winner) =
                        r.model.hidden_catch.as_mut().expect("hc").on_click_238(
                            member.slot,
                            body,
                            &roster,
                            selector,
                            Instant::now(),
                        )?;
                    if let Some(winner_slot) = settled_winner {
                        let win_team = roster
                            .iter()
                            .find_map(|&(s, t)| (s == winner_slot).then_some(t))
                            .unwrap_or(0);
                        let mut next = r.model.clone();
                        next.end(round)?;
                        let rank_payload = hc_packets
                            .iter()
                            .find_map(|&(_, op, ref b)| {
                                (op == wire::f2_result175::RESULT175_OPCODE).then(|| b.clone())
                            })
                            .unwrap_or_default();
                        let returning = packet(
                            wire::f2_result175::RETURN180_OPCODE,
                            wire::return180(selector as u8)?,
                        );
                        let mut effects =
                            r.outcome_batches(&next, round, packet(175, rank_payload), returning)?;
                        let pre_packets: Vec<(String, Reply)> = hc_packets
                            .into_iter()
                            .filter(|&(_, op, _)| op != wire::f2_result175::RESULT175_OPCODE)
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        if !pre_packets.is_empty() {
                            for peer in Runtime::transport_representatives(next.members.values()) {
                                let mut pre_batch = Runtime::member_batch(
                                    peer.key,
                                    Some(round),
                                    0,
                                    pre_packets.clone(),
                                );
                                pre_batch.guard = Guard::Outcome(peer.key, round);
                                effects.insert(0, (peer.key.identity, pre_batch));
                            }
                        }
                        r.publish_outcome(
                            next,
                            effects,
                            Some(crate::four_results::Outcome::Team(win_team)),
                        )?;
                        let reward = if member.slot == winner_slot {
                            crate::hidden_catch::HC_WIN_LUCCI_REWARD
                        } else {
                            0
                        };
                        return Ok(Observation {
                            hc_lucci_reward: reward,
                            ..Observation::default()
                        });
                    }
                    if !hc_packets.is_empty() {
                        let replies: Vec<(String, Reply)> = hc_packets
                            .into_iter()
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        let effects = Runtime::transport_representatives(r.model.members.values())
                            .into_iter()
                            .map(|peer| {
                                (
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        0,
                                        replies.clone(),
                                    ),
                                )
                            })
                            .collect();
                        let next = r.model.clone();
                        r.publish(next, effects)?;
                    }
                    return Ok(Observation::default());
                }
                wire::hidden_catch::HC_C2S_HINT_231 => {
                    let Phase::Armed { round } = r.model.phase else {
                        return Ok(Observation::default());
                    };
                    let hc_packets = r
                        .model
                        .hidden_catch
                        .as_mut()
                        .expect("hc")
                        .on_hint_231(member.slot, body)?;
                    if !hc_packets.is_empty() {
                        let replies: Vec<(String, Reply)> = hc_packets
                            .into_iter()
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        let effects = Runtime::transport_representatives(r.model.members.values())
                            .into_iter()
                            .map(|peer| {
                                (
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        0,
                                        replies.clone(),
                                    ),
                                )
                            })
                            .collect();
                        let next = r.model.clone();
                        r.publish(next, effects)?;
                    }
                    return Ok(Observation::default());
                }
                wire::hidden_catch::HC_C2S_RETURN_ROOM_248 => {
                    let mut next = r.model.clone();
                    let hc_packets = next
                        .hidden_catch
                        .as_mut()
                        .expect("hc")
                        .on_return_room_248(body, selector)?;
                    if let Phase::Ending { round, .. } = next.phase {
                        let keys: Vec<_> = next.members.values().map(|m| m.key).collect();
                        for k in keys {
                            let _ = next.refreshed(k, round);
                        }
                    }
                    let mut replies: Vec<(String, Reply)> = hc_packets
                        .into_iter()
                        .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                        .collect();
                    let mut slots: Vec<_> = next.members.values().collect();
                    slots.sort_unstable_by_key(|m| m.slot);
                    for (i, m) in slots.into_iter().enumerate() {
                        replies.push((format!("refresh110-{i}"), r.slot(m, next.host)?));
                    }
                    let effects = Runtime::transport_representatives(next.members.values())
                        .into_iter()
                        .map(|peer| {
                            (
                                peer.key.identity,
                                Runtime::member_batch(peer.key, None, 0, replies.clone()),
                            )
                        })
                        .collect();
                    r.publish(next, effects)?;
                    return Ok(Observation::default());
                }
                _ => {
                    let hc_packets = r
                        .model
                        .hidden_catch
                        .as_mut()
                        .expect("hc")
                        .on_waiting_packet(opcode, body)?;
                    if !hc_packets.is_empty() {
                        let replies: Vec<(String, Reply)> = hc_packets
                            .into_iter()
                            .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                            .collect();
                        let effects = Runtime::transport_representatives(r.model.members.values())
                            .into_iter()
                            .map(|peer| {
                                (
                                    peer.key.identity,
                                    Runtime::member_batch(peer.key, None, 0, replies.clone()),
                                )
                            })
                            .collect();
                        let next = r.model.clone();
                        r.publish(next, effects)?;
                    }
                    return Ok(Observation::default());
                }
            }
        }
        if r.model.handles_f2_inround(opcode) {
            let member = r.member(self.identity, self.connection)?;
            let Phase::Armed { round } = r.model.phase else {
                return Ok(Observation::default());
            };
            let mut next = r.model.clone();
            let (live_packets, live_winner) =
                next.observe_f2_inround_live(member.key, opcode, body)?;
            let mut live_effects = Vec::new();
            if !live_packets.is_empty() {
                let replies: Vec<(String, Reply)> = live_packets
                    .into_iter()
                    .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                    .collect();
                for peer in Runtime::transport_representatives(next.members.values()) {
                    live_effects.push((
                        peer.key.identity,
                        Runtime::member_batch(peer.key, Some(round), 0, replies.clone()),
                    ));
                }
            }
            // Only auto-settle live rooms (`maps.is_some()` or Captain `219`) so non-catalog
            // operator F2 unit probes continue to wait for explicit `operator_f2` commands!
            let allow_auto_settle =
                r.maps.is_some() || opcode == wire::f2_special::CaptainEvent219::OPCODE;
            if allow_auto_settle && let Some(winner) = live_winner {
                if next.f2_special_mode().is_some()
                    && let Some(seq) = next.f2_special_next_sequence()
                {
                    let result = next.settle_f2_special_mode(round, seq, winner, r.selector)?;
                    let rank175_body = if r.maps.is_some() {
                        let roster = next
                            .participants
                            .values()
                            .map(|p| (p.member.slot, p.member.team))
                            .collect::<Vec<_>>();
                        wire::rank175_players(&roster, winner)?
                    } else {
                        result.rank175
                    };
                    let mut effects = live_effects;
                    // Settlement already changed Armed -> Ending. Deliver the
                    // final role change under the same round guard as rank175.
                    if matches!(opcode, 182 | 236) {
                        for (_, batch) in &mut effects {
                            if let Guard::Member(key, Some(_)) = batch.guard {
                                batch.guard = Guard::Outcome(key, round);
                            }
                        }
                    }
                    effects.extend(r.outcome_batches(
                        &next,
                        round,
                        packet(wire::f2_result175::RESULT175_OPCODE, rank175_body),
                        packet(wire::f2_result175::RETURN180_OPCODE, result.return180),
                    )?);
                    r.publish_outcome(
                        next,
                        effects,
                        Some(crate::four_results::Outcome::Team(winner)),
                    )?;
                    return Ok(Observation::default());
                }
                if opcode == wire::f2_special::CaptainEvent219::OPCODE {
                    let roster = next
                        .participants
                        .values()
                        .map(|p| (p.member.slot, p.member.team))
                        .collect::<Vec<_>>();
                    let rank = packet(175, wire::rank175_players(&roster, winner)?);
                    let returning =
                        packet(180, crate::four_results::return_body(r.selector as u8)?);
                    next.end(round)?;
                    let mut effects = live_effects;
                    effects.extend(r.outcome_batches(&next, round, rank, returning)?);
                    r.publish_outcome(
                        next,
                        effects,
                        Some(crate::four_results::Outcome::Team(winner)),
                    )?;
                    return Ok(Observation::default());
                }
            }
            r.publish(next, live_effects)?;
            return Ok(Observation::default());
        }
        if r.model
            .stage_clear
            .as_ref()
            .is_some_and(|stage| stage.pending.is_some())
            && !matches!(opcode, 147 | 86)
        {
            r.member(self.identity, self.connection)?;
            return Ok(Observation::default());
        }
        let mut next = r.model.clone();
        let mut effects = Vec::new();
        let mut new_keys = Vec::new();
        let mut map_choice = None;
        let mut character_rejection = None;
        let mut requested = None;
        let mut remove_requested = Vec::new();
        let mut loaded_endpoints = Vec::new();
        let mut roster_pairs = Vec::new();
        let mut room_choice = None;
        let mut listing_changed = false;
        let mut dropped_after_abort = false;
        let mut pickup = None;
        let mut character_stats = Vec::new();
        let mut bomb = None;
        let mut terrain_notice = None;
        let mut life = None;
        let mut f3_monhost = None;
        match opcode {
            79 => {
                // Single-local-player observation after Start121.
                let member = r.member(self.identity, self.connection)?;
                let [0x5b, selected] = body else {
                    return Err(err("unsupported observed79 profile/body"));
                };
                let catalog = r
                    .managed_round
                    .as_ref()
                    .and_then(|p| p.characters.as_ref())
                    .ok_or_else(|| err("unsupported observed79 profile/body"))?;
                let selected = read_uint(&[*selected], Width::U8).map_err(io::Error::other)? as u8;
                if (r.rules.allow_class_c_characters
                    && member.character.is_some_and(|key| {
                        catalog.get(key).is_ok()
                            && crate::characters::class_c_loading79_matches(key, selected)
                    }))
                    || member.character.is_some_and(|key| {
                        matches!(key, 3000..=3004)
                            && catalog.get(key).is_ok()
                            && (selected == key.to_le_bytes()[0] || selected == 5 || selected == 0)
                    })
                    || (r.room_mode() == Some(12)
                        && member.character.is_some_and(|key| {
                            catalog.get(key).is_ok()
                                && (u16::from(selected) == key
                                    || selected == 0
                                    || selected
                                        == (wire::f2_special::captain_character_for_base(key)
                                            & 0xFF)
                                            as u8)
                        }))
                {
                    if selected == 0
                        && next.round_generation() > 0
                        && matches!(next.phase, Phase::Idle | Phase::Ending { .. })
                    {
                        // Ignore post-return Class C 79=(1,0) fallback emitted after round end.
                    } else {
                        // Adapt the staged member to the existing exact-match
                        // guard. Publish only its observation bit; the u16 choice
                        // stays intact even when the client reports its fallback.
                        let staged = next
                            .members
                            .get_mut(&self.identity)
                            .expect("current member");
                        staged.character = Some(u16::from(selected));
                        let observation = next.observe_loading79(member.key, selected);
                        next.members
                            .get_mut(&self.identity)
                            .expect("current member")
                            .character = member.character;
                        observation?;
                    }
                } else {
                    next.observe_loading79(member.key, selected)?;
                }
            }
            528 => {
                if !body.is_empty() {
                    return Err(err("cache528 must be empty"));
                }
                if r.rules.c2_c3.utilities {
                    let now = Instant::now();
                    if let Ok(mut guard) = self.last_table238_sent.lock() {
                        if guard.is_some_and(|prev| {
                            now.saturating_duration_since(prev) < Duration::from_secs(5)
                        }) {
                            return Ok(Observation::default());
                        }
                        *guard = Some(now);
                    }
                }
                let mut batch = r.lobby_batch(
                    self.identity,
                    self.connection,
                    0,
                    vec![("table238".into(), r.reply(Template::Table238, None))],
                );
                batch.guard = Guard::Channel;
                effects.push((self.identity, batch));
            }
            81 | 82 => {
                let (title, selector) = if opcode == 81 {
                    let (request, raw_selector) = if r.rules.c2_c3.utilities {
                        wire::create81_with_c2_utilities(body)?
                    } else {
                        let req = wire::create81(body)?;
                        let sel = req.team_selector as u8;
                        (req, sel)
                    };
                    r.check_create_mode(request.team_selector)?;
                    let mode = r.requested_room_mode(&request)?;
                    if r.public_key.is_some() && next.waiting.mode != mode {
                        return Err(err("selected room mode changed during creation"));
                    }
                    next.waiting.mode = mode;
                    next.waiting.password = request.password;
                    if r.rules.c2_c3.utilities && !matches!(mode, Some(28 | 29 | 31)) {
                        let random_sel = r.rules.c2_c3.random_map_selector.or(Some(2));
                        let no_item_sel = r.rules.c2_c3.no_item_selector.or(Some(3));
                        if Some(raw_selector) == random_sel {
                            next.waiting.random_map = true;
                        }
                        if Some(raw_selector) == no_item_sel {
                            next.waiting.no_items = true;
                        }
                    }
                    if let Some(m) = mode
                        && wire::hidden_catch::is_hidden_catch_room_mode(m)
                    {
                        let (diff, theme) = wire::hidden_catch::create81_hidden_catch_params(body)?;
                        next.hidden_catch = Some(HiddenCatchRoomState::new(m, diff, theme));
                        next.set_allow_coop_single_team_start(true);
                    }
                    if mode == Some(33) {
                        next.set_allow_coop_single_team_start(true);
                    }
                    if let Some(catalog) = r.maps.as_ref()
                        && let Some(chosen) = match mode {
                            Some(14) => catalog.choices.iter().position(|c| c.code == 774),
                            Some(15) => catalog
                                .choices
                                .iter()
                                .position(|c| c.code == 307)
                                .or_else(|| catalog.choices.iter().position(|c| c.code == 1126)),
                            Some(16) => catalog.choices.iter().position(|c| c.code == 501),
                            Some(33) => catalog
                                .choices
                                .iter()
                                .position(|c| c.code == 288)
                                .or_else(|| catalog.choices.iter().position(|c| c.code == 501)),
                            Some(28 | 29 | 31) => catalog
                                .choices
                                .iter()
                                .position(|c| c.code == 399)
                                .or_else(|| catalog.choices.iter().position(|c| c.code == 384)),
                            _ if next.waiting.random_map => r.random_waiting_map(1).ok(),
                            _ => None,
                        }
                    {
                        next.terrain = catalog.choices[chosen].terrain.clone();
                        if matches!(mode, Some(28 | 29 | 31)) {
                            next.waiting.random_map = false;
                        }
                        map_choice = Some((chosen, r.map_revision.saturating_add(1)));
                    }
                    let effective_title = if request.title.is_empty() {
                        b"Practice".to_vec()
                    } else {
                        request.title
                    };
                    (effective_title, request.team_selector)
                } else {
                    if r.public_key.is_some() || r.rules.c2_c3.utilities {
                        let (selection, allowed) = r.join_access(body)?;
                        let (session, id) =
                            r.public_key.map_or((1, 1), |key| (key.session, key.id.0));
                        if selection.session != session || selection.room_id != id {
                            return Err(err("room selection context mismatch"));
                        }
                        if !allowed {
                            return Err(io::Error::new(
                                io::ErrorKind::PermissionDenied,
                                "room admission denied",
                            ));
                        }
                    } else {
                        wire::join82_context(body)?;
                    }
                    (r.title.clone(), r.selector)
                };
                if r.rules.ninth_admission_probe && self.identity == 9 {
                    // CP227 generic2 is native-confirmed, capacity is our design reason.
                    // This probe never acquires a room slot/visit/round. Vacancy and
                    // replacement admission remain outside this fixed diagnostic profile.
                    if opcode != 82 || next.members.len() != 8 || next.phase != Phase::Idle {
                        return Err(err("ninth probe requires full idle eight-room"));
                    }
                    let body = kr_wire::write_uint(2, Width::U8).map_err(io::Error::other)?;
                    let batch = r.lobby_batch(
                        self.identity,
                        self.connection,
                        0,
                        vec![("full87".into(), r.reply(Template::Join87, Some(body)))],
                    );
                    r.publish(next, vec![(self.identity, batch)])?;
                    return Ok(Observation {
                        admission_rejection: Some("diagnostic_eight_room_full"),
                        ..Observation::default()
                    });
                }
                let roster = selection_roster.unwrap_or(std::slice::from_ref(&self.identity));
                if !r.has_vacancy(roster.len()) {
                    return Err(err("selected map admission capacity exhausted"));
                }
                let key = if selection_roster.is_some() {
                    for identity in roster {
                        if r.channels.get(identity).is_none_or(|channel| {
                            channel.connection != self.connection
                                || channel
                                    .relay_authority
                                    .as_ref()
                                    .is_none_or(|owner| !owner.owns(*identity, self.connection))
                        }) {
                            return Err(err("local room roster has no current account owner"));
                        }
                    }
                    new_keys = next.enter_local_roster(roster, self.connection, opcode == 81)?;
                    new_keys[0]
                } else {
                    let key = next.enter(self.identity, self.connection, opcode == 81)?;
                    new_keys.push(key);
                    key
                };
                let m = next.members[&self.identity].clone();
                let reply = if opcode == 81 {
                    r.reply(
                        Template::Create86,
                        Some(wire::selector_reply(
                            r.body(Template::Create86),
                            86,
                            selector as u8,
                        )?),
                    )
                } else {
                    r.reply(
                        Template::Join87,
                        Some(wire::selector_reply(
                            &room_wire::join(r.body(Template::Join87), &m)?,
                            87,
                            selector as u8,
                        )?),
                    )
                };
                let reply = if let Some(public) = r.public_key {
                    let payload = if opcode == 81 {
                        wire::create86_session(&reply.payload, public.session)?
                    } else {
                        wire::join87_session(&reply.payload, m.slot, public.session)?
                    };
                    Reply { payload, ..reply }
                } else {
                    reply
                };
                let projected_mode = match next.waiting.mode.or_else(|| r.configured_room_mode()) {
                    Some(15) if r.maps.is_some() => Some(22),
                    Some(16) if r.maps.is_some() => Some(14),
                    other => other,
                };
                let reply = if let Some(mode) = projected_mode {
                    let mut payload = if opcode == 81 {
                        wire::create86_room_mode(&reply.payload, mode)?
                    } else {
                        wire::join87_room_mode(&reply.payload, mode)?
                    };
                    if let Some(hc) = &next.hidden_catch
                        && wire::hidden_catch::is_hidden_catch_room_mode(mode)
                    {
                        payload = if opcode == 81 {
                            wire::hidden_catch::create86_hidden_catch(&payload, hc.meta)?
                        } else {
                            wire::hidden_catch::join87_hidden_catch(&payload, hc.meta)?
                        };
                    }
                    Reply { payload, ..reply }
                } else {
                    reply
                };
                effects.push((
                    self.identity,
                    Runtime::member_batch(
                        key,
                        None,
                        0,
                        vec![(
                            if opcode == 81 { "create86" } else { "join87" }.into(),
                            reply,
                        )],
                    ),
                ));
                if opcode == 81 {
                    for (&id, c) in &r.channels {
                        if id != self.identity && !next.members.contains_key(&id) {
                            effects.push((
                                id,
                                r.lobby_batch(
                                    id,
                                    c.connection,
                                    0,
                                    vec![(
                                        "listing91".into(),
                                        r.reply(
                                            Template::Listing91,
                                            Some(wire::listing91_replace_title(
                                                r.body(Template::Listing91),
                                                &title,
                                            )?),
                                        ),
                                    )],
                                ),
                            ));
                        }
                    }
                }
                room_choice = Some((
                    (title.clone(), selector),
                    wire::listing91_replace_title(r.body(Template::Listing91), &title)?,
                ));
            }
            585 => {
                if !wire::zero585_setup(body)? {
                    return Err(err("unsupported setup585"));
                }
                let m = r.member(self.identity, self.connection)?;
                if let Some(job) = r.abort.as_ref().filter(|j| !j.completed) {
                    if !job.returned.contains(&m.key) {
                        return Err(err("abort setup585 before completed return180"));
                    }
                    next.observe_closed(m.key)?; // bounded duplicate/tail budget
                    r.publish(next, vec![])?;
                    r.abort.as_mut().expect("abort job").setups.insert(m.key);
                    return Ok(Observation {
                        dropped_after_abort: true,
                        ..Observation::default()
                    });
                }
                if r.requested.contains(&m.key) {
                    // Native180 sends585 again. The retained Python profile ignores
                    // this tail;110 refresh owns the return. Raw585 has no epoch.
                    // In full-game mode, opening Shop/MyPage directly from the
                    // waiting room (Stage 12 -> Stage 14 -> Stage 12) tears down
                    // Stage 12 UI and emits a fresh zero585 while still seated in
                    // Phase::Idle: re-emit the waiting-room snapshot to the caller
                    // so all slots, avatar, pets, and map redraw cleanly.
                    if matches!(next.phase, Phase::Ending { .. }) {
                        next.observe_closed(m.key)?;
                        r.publish(next, vec![])?;
                        return Ok(Observation {
                            dropped_after_abort: true,
                            ..Observation::default()
                        });
                    } else if next.phase == Phase::Idle {
                        if r.rules.c2_c3.utilities {
                            let _ = next.observe_after_abort(m.key);
                            let mut resync_effects = Vec::new();
                            let mut own_packets = vec![("own106".into(), r.player(&m, next.host)?)];
                            if let Some(pet) = m.pet.as_ref() {
                                own_packets.push((
                                    "own428".into(),
                                    packet(
                                        wire::Pet428Projection::OPCODE,
                                        wire::Pet428Projection {
                                            room_slot: u16::from(m.slot),
                                            present: 1,
                                            pet: Some(pet.clone()),
                                        }
                                        .encode()?,
                                    ),
                                ));
                            }
                            resync_effects.push((
                                self.identity,
                                Runtime::member_batch(m.key, None, 0, own_packets),
                            ));
                            resync_effects.push((
                                self.identity,
                                Runtime::member_batch(
                                    m.key,
                                    None,
                                    0,
                                    vec![("own110".into(), r.slot(&m, next.host)?)],
                                ),
                            ));
                            let mut peers: Vec<_> =
                                next.members.values().filter(|p| p.key != m.key).collect();
                            peers.sort_by_key(|p| p.slot);
                            for peer in peers {
                                let mut peer_packets =
                                    vec![("peer106".into(), r.player(peer, next.host)?)];
                                if let Some(pet) = peer.pet.as_ref() {
                                    peer_packets.push((
                                        "peer428".into(),
                                        packet(
                                            wire::Pet428Projection::OPCODE,
                                            wire::Pet428Projection {
                                                room_slot: u16::from(peer.slot),
                                                present: 1,
                                                pet: Some(pet.clone()),
                                            }
                                            .encode()?,
                                        ),
                                    ));
                                }
                                peer_packets.push(("peer110".into(), r.slot(peer, next.host)?));
                                let mut batch = Runtime::member_batch(m.key, None, 0, peer_packets);
                                batch.subject = Some(peer.key);
                                resync_effects.push((self.identity, batch));
                            }
                            let mut final_batch = Runtime::member_batch(
                                m.key,
                                None,
                                0,
                                vec![
                                    ("table238".into(), r.reply(Template::Table238, None)),
                                    ("map117".into(), r.reply(Template::Map117, None)),
                                ],
                            );
                            final_batch.packets.extend(r.waiting_projections(&m)?);
                            resync_effects.push((self.identity, final_batch));
                            r.publish(next, resync_effects)?;
                            return Ok(Observation::default());
                        } else {
                            next.observe_after_abort(m.key)?;
                            r.publish(next, vec![])?;
                            return Ok(Observation {
                                dropped_after_abort: true,
                                ..Observation::default()
                            });
                        }
                    } else {
                        return Err(err("duplicate setup585"));
                    }
                }
                fn append_pet_428(
                    packets: &mut Vec<(String, Reply)>,
                    label: &str,
                    slot: u8,
                    pet: Option<&wire::PetInfo>,
                ) -> io::Result<()> {
                    if let Some(pet) = pet {
                        packets.push((
                            label.into(),
                            packet(
                                wire::Pet428Projection::OPCODE,
                                wire::Pet428Projection {
                                    room_slot: u16::from(slot),
                                    present: 1,
                                    pet: Some(pet.clone()),
                                }
                                .encode()?,
                            ),
                        ));
                    }
                    Ok(())
                }
                let mut own_packets = vec![("own106".into(), r.player(&m, next.host)?)];
                append_pet_428(&mut own_packets, "own428", m.slot, m.pet.as_ref())?;
                effects.push((
                    self.identity,
                    Runtime::member_batch(m.key, None, 0, own_packets),
                ));
                effects.push((
                    self.identity,
                    Runtime::member_batch(
                        m.key,
                        None,
                        2000,
                        vec![("own110".into(), r.slot(&m, next.host)?)],
                    ),
                ));
                for peer in next.members.values() {
                    if peer.key != m.key && !r.rostered.contains(&(m.key, peer.key)) {
                        let mut peer_packets = vec![("peer106".into(), r.player(peer, next.host)?)];
                        append_pet_428(&mut peer_packets, "peer428", peer.slot, peer.pet.as_ref())?;
                        let mut batch = Runtime::member_batch(m.key, None, 3000, peer_packets);
                        batch.subject = Some(peer.key);
                        effects.push((self.identity, batch));
                        roster_pairs.push((m.key, peer.key));
                    }
                }
                for peer in Runtime::transport_representatives(next.members.values()) {
                    if peer.key != m.key
                        && r.requested.contains(&peer.key)
                        && !r.rostered.contains(&(peer.key, m.key))
                    {
                        let mut peer_packets = vec![("peer106".into(), r.player(&m, next.host)?)];
                        append_pet_428(&mut peer_packets, "peer428", m.slot, m.pet.as_ref())?;
                        let mut batch = Runtime::member_batch(peer.key, None, 3000, peer_packets);
                        batch.subject = Some(m.key);
                        roster_pairs.push((peer.key, m.key));
                        effects.push((peer.key.identity, batch));
                    }
                }
                let mut final_batch = Runtime::member_batch(
                    m.key,
                    None,
                    4000,
                    vec![
                        ("table238".into(), r.reply(Template::Table238, None)),
                        ("map117".into(), r.reply(Template::Map117, None)),
                    ],
                );
                final_batch.packets.extend(r.waiting_projections(&m)?);
                final_batch.setup = Some(m.key);
                effects.push((self.identity, final_batch));
                requested = Some(m.key);
            }
            86 => {
                if !body.is_empty() {
                    return Err(err("leave86 must be empty"));
                }
                let m = r.member(self.identity, self.connection)?;
                if !r.rules.c2_c3.utilities
                    && r.rules.departure == DeparturePolicy::ContinuePlayers
                    && matches!(next.phase, Phase::Loading { .. } | Phase::Ending { .. })
                {
                    return Err(err("player leave outside measured idle/playing phase"));
                }
                if r.rules.departure == DeparturePolicy::ContinuePlayers
                    && matches!(next.phase, Phase::Armed { .. } | Phase::Ending { .. })
                {
                    let round = next.depart_player(m.key, Instant::now())?;
                    effects.extend(r.continuing_departure(m.key, &next, round)?);
                } else {
                    next.leave(m.key)?;
                    effects.extend(r.departure(m.key, &next)?);
                }
                effects.push((
                    self.identity,
                    r.lobby_batch(
                        self.identity,
                        self.connection,
                        1000,
                        vec![
                            ("return241".into(), r.ready.clone()),
                            ("return91".into(), r.reply(Template::Listing91, None)),
                        ],
                    ),
                ));
                remove_requested.push(m.key);
            }
            101 if r.rules.c2_c3.utilities => {
                let host = r.member(self.identity, self.connection)?;
                let toggle = wire::SlotToggle::decode(body)?;
                if let Err(error) = next.set_slot_enabled(host.key, toggle.slot, toggle.enabled) {
                    if next.player_round() {
                        return Ok(Observation::default());
                    }
                    return Err(error);
                }
                effects.extend(r.waiting_effects(&next, "slot115", packet(115, toggle.encode()?)));
                listing_changed = true;
            }
            102 if r.rules.c2_c3.utilities => {
                let requester = r.member(self.identity, self.connection)?;
                let (identity, slot) = wire::kick102(body)?;
                if next.phase != Phase::Idle || !requester.setup || requester.slot != slot {
                    return Err(err("stale waiting room kick request"));
                }
                let Some(target) = next
                    .members
                    .get(&identity)
                    .filter(|peer| {
                        peer.setup
                            && peer.key.connection != requester.key.connection
                            && Some(identity) != next.host
                            && !next.members.values().any(|other| {
                                other.key != peer.key && other.key.connection == peer.key.connection
                            })
                    })
                    .map(|peer| peer.key)
                else {
                    if next.player_round() {
                        return Ok(Observation::default());
                    }
                    return Err(err("invalid kick target"));
                };
                if next.host == Some(self.identity) {
                    effects.extend(r.kick_guest(&mut next, target)?);
                    remove_requested.push(target);
                    listing_changed = true;
                } else {
                    // Server policy: a non-host kick request opens a vote among
                    // the other loaded transports. Prompt key is the target ID
                    // the client uses for its roster lookup.
                    let now = Instant::now();
                    if next
                        .waiting
                        .vote
                        .as_ref()
                        .is_some_and(|vote| vote.deadline > now)
                    {
                        return Err(err("vote kick already pending"));
                    }
                    let electorate = Runtime::transport_representatives(
                        next.members.values().filter(|m| m.setup && m.key != target),
                    )
                    .into_iter()
                    .map(|m| m.key)
                    .collect::<std::collections::BTreeSet<_>>();
                    if electorate.len() < 2 || !electorate.contains(&requester.key) {
                        return Err(err("vote kick requires two eligible voters"));
                    }
                    let prompt = packet(118, wire::vote_kick118(identity)?);
                    for &voter in &electorate {
                        effects.push((
                            voter.identity,
                            Runtime::member_batch(
                                voter,
                                None,
                                0,
                                vec![("vote118".into(), prompt.clone())],
                            ),
                        ));
                    }
                    next.waiting.vote = Some(KickVote {
                        target,
                        electorate,
                        yes: Default::default(),
                        answered: Default::default(),
                        deadline: now + Duration::from_secs(15),
                    });
                }
            }
            103 if r.rules.c2_c3.utilities => {
                let member = r.member(self.identity, self.connection)?;
                let (question, yes) = wire::vote_kick103(body)?;
                let Some(vote) = next.waiting.vote.as_mut().filter(|vote| {
                    next.phase == Phase::Idle
                        && vote.deadline > Instant::now()
                        && vote.target.identity == question
                        && vote.electorate.contains(&member.key)
                }) else {
                    return Ok(Observation::default());
                };
                if !vote.answered.insert(member.key) {
                    return Ok(Observation::default());
                }
                if yes {
                    vote.yes.insert(member.key);
                }
                if vote.yes.len() > vote.electorate.len() / 2 {
                    let target = vote.target;
                    effects.extend(r.kick_guest(&mut next, target)?);
                    remove_requested.push(target);
                    listing_changed = true;
                } else if vote.yes.len() + vote.electorate.len() - vote.answered.len()
                    <= vote.electorate.len() / 2
                {
                    next.waiting.vote = None;
                }
            }
            105 if r.rules.c2_c3.utilities => {
                let host = r.member(self.identity, self.connection)?;
                next.host_utility(host.key)?;
                let title = match wire::room_title105(body) {
                    Ok(t) => t,
                    Err(_) if next.player_round() => return Ok(Observation::default()),
                    Err(e) => return Err(e),
                };
                let listing = wire::listing91_replace_title(r.body(Template::Listing91), &title)?;
                effects.extend(r.waiting_effects(
                    &next,
                    "title122",
                    packet(122, wire::room_title122(&title)?),
                ));
                room_choice = Some(((title, r.selector), listing));
                listing_changed = true;
            }
            90 if r.rules.c2_c3.utilities => {
                let host = r.member(self.identity, self.connection)?;
                next.host_utility(host.key)?;
                let mut options = match wire::RoomOptions90::decode_allow_empty_title(body) {
                    Ok(opts) => opts,
                    Err(_) if next.player_round() => return Ok(Observation::default()),
                    Err(e) => return Err(e),
                };
                if options.title.is_empty() {
                    options.title = r.title.clone();
                }
                let mut team = r.selector;
                if let Some((selector, mode)) = options.options {
                    let policy = r.rules.c2_c3;
                    let random_sel = policy.random_map_selector.or(Some(2));
                    let no_item_sel = policy.no_item_selector.or(Some(3));
                    if mode != r.room_mode().unwrap_or(0) && Some(mode) != r.wire_room_mode() {
                        if next.player_round() && policy.selected_mode {
                            if matches!(
                                mode,
                                0 | 6
                                    | 8
                                    | 10
                                    | 11
                                    | 12
                                    | 13
                                    | 17
                                    | 18
                                    | 19
                                    | 20
                                    | 21
                                    | 22
                                    | 25
                                    | 27
                                    | 32
                                    | 36
                                    | 39
                                    | 43
                            ) {
                                next.waiting.mode = Some(mode);
                                if r.rules.c2_c3.solo_start {
                                    let effective = if mode == 15 && r.maps.is_some() {
                                        22
                                    } else {
                                        mode
                                    };
                                    if r.rules.c2_c3.solo_for(effective) {
                                        let gt = (effective == 15)
                                            .then_some(r.rules.c2_c3.tutorial_game_type)
                                            .flatten();
                                        let _ = next.set_solo_start_mode(effective, gt);
                                    }
                                }
                            } else {
                                return Ok(Observation::default());
                            }
                        } else if policy.selected_mode
                            && matches!(mode, 0 | 10 | 11 | 12 | 13)
                            && matches!(r.room_mode().unwrap_or(0), 0 | 10 | 11 | 12 | 13)
                        {
                            next.waiting.mode = Some(mode);
                        } else {
                            return Err(err("room options cannot change the configured room mode"));
                        }
                    }
                    next.waiting.random_map = Some(selector) == random_sel
                        || (next.player_round() && (selector & 0x02) != 0);
                    next.waiting.no_items = Some(selector) == no_item_sel;
                    team = match selector {
                        0 => wire::RoomTeamSelector::Free,
                        1 => wire::RoomTeamSelector::Manner,
                        _ if next.waiting.random_map || next.waiting.no_items => r.selector,
                        _ if next.player_round() => {
                            if (selector & 1) != 0 {
                                wire::RoomTeamSelector::Manner
                            } else {
                                wire::RoomTeamSelector::Free
                            }
                        }
                        _ => return Err(err("unsupported room option selector")),
                    };
                    if team != r.selector || next.waiting.no_items != r.model.waiting.no_items {
                        next.choose_map(host.key)?;
                    }
                    if next.waiting.random_map {
                        let index = r.random_waiting_map(next.members.len())?;
                        map_choice =
                            Some(r.select_waiting_map(&mut next, host.key, index, &mut effects)?);
                    } else if team != r.selector
                        || next.waiting.no_items != r.model.waiting.no_items
                    {
                        for subject in next.members.values().filter(|m| m.setup) {
                            effects.extend(r.waiting_effects(
                                &next,
                                "options-ready110",
                                r.slot(subject, next.host)?,
                            ));
                        }
                    }
                }
                effects.extend(r.waiting_effects(
                    &next,
                    "options97",
                    packet(97, options.encode()?),
                ));
                if next.waiting.password != options.password {
                    next.waiting.password = options.password;
                    effects.push((
                        self.identity,
                        Runtime::member_batch(
                            host.key,
                            None,
                            0,
                            vec![("password260".into(), packet(260, wire::password260(true)?))],
                        ),
                    ));
                }
                let listing =
                    wire::listing91_replace_title(r.body(Template::Listing91), &options.title)?;
                room_choice = Some(((options.title, team), listing));
                listing_changed = true;
            }
            92 | 97 => {
                if !r.rules.player_choices {
                    return Err(err("player choices disabled"));
                }
                let member = r.member(self.identity, self.connection)?;
                let (character, team) = if opcode == 92 {
                    (Some(wire::character92(body)?), None)
                } else {
                    let team = if next.free_multi_team {
                        wire::local_team97_extended(body, 1)?.1
                    } else if next.player_round() {
                        match wire::local_team97_extended(body, 1)?.1 {
                            t @ (0 | 1 | 3 | 5 | 6 | 7) => t,
                            2 => 1,
                            4 => 3,
                            _ => wire::team97(body)?,
                        }
                    } else {
                        wire::team97(body)?
                    };
                    (None, Some(team))
                };
                // Room controls can be clickable before the final setup write.
                // Keep just the last validated team on this membership, without
                // allowing early Ready or overriding an in-flight 110.
                if let Some(team) = team
                    && r.rules.c2_c3.utilities
                    && next.phase == Phase::Idle
                    && !member.setup
                    && r.requested.contains(&member.key)
                {
                    r.model
                        .members
                        .get_mut(&member.key.identity)
                        .expect("current member")
                        .pending_team = Some(team);
                    return Ok(Observation::default());
                }
                if let Some(key) = character
                    && Self::is_class_c_auto_reset(&r.rules, &next.phase, &member, key)
                {
                    character_rejection = Some("class_c_reset_ignored");
                } else {
                    let unsupported = character.is_some_and(|key| {
                        r.managed_round
                            .as_ref()
                            .and_then(|p| p.characters.as_ref())
                            .map_or(!matches!(key, 0 | 1), |catalog| catalog.get(key).is_err())
                    });
                    if unsupported {
                        let mut preview = next.clone();
                        preview.choose(member.key, member.character, None)?;
                        // Reuse measured 110 to restore the authoritative selection.
                        // No invented error packet, DB write, peer update or Ready clear.
                        effects.push((
                            member.key.identity,
                            Runtime::member_batch(
                                member.key,
                                None,
                                0,
                                vec![("character-rejected110".into(), r.slot(&member, next.host)?)],
                            ),
                        ));
                        character_rejection = Some("unmeasured_character");
                    } else {
                        if let Some(character) = character
                            && let Some(catalog) =
                                r.managed_round.as_ref().and_then(|p| p.characters.as_ref())
                        {
                            catalog.get(character)?;
                        }
                        next.choose(member.key, character, team)?;
                        r.choice_effects(&next, member.key, &mut effects)?;
                    }
                }
            }
            95 => {
                let m = r.member(self.identity, self.connection)?;
                if body.len() < 9 {
                    return Err(err("Ready95 envelope"));
                }
                let n = read_uint(&body[..4], Width::U32).map_err(io::Error::other)? as usize;
                let ready_flag = read_uint(&body[body.len() - 5..body.len() - 4], Width::U8)
                    .map_err(io::Error::other)?;
                let valid_flag = if r.rules.c2_c3.utilities {
                    matches!(ready_flag, 0 | 1)
                } else {
                    ready_flag == 1
                };
                if !(6..=8192).contains(&n)
                    || body.len() != n + 9
                    || !valid_flag
                    || read_uint(&body[body.len() - 4..], Width::U32).map_err(io::Error::other)?
                        != 0
                {
                    return Err(err("Ready95 shape"));
                }
                if ready_flag == 0 {
                    if let Some(member) = next.members.get_mut(&self.identity) {
                        member.ready = false;
                    }
                } else {
                    next.ready(m.key)?;
                }
                let member = next.members[&self.identity].clone();
                for peer in Runtime::transport_representatives(next.members.values()) {
                    effects.push((
                        peer.key.identity,
                        Runtime::member_batch(
                            peer.key,
                            None,
                            0,
                            vec![("ready110".into(), r.slot(&member, next.host)?)],
                        ),
                    ));
                }
            }
            104 | 244 | 246 | 249
                if opcode == 104 || is_hidden_catch_start_trigger(r.room_mode(), opcode) =>
            {
                let m = r.member(self.identity, self.connection)?;
                if opcode == 104 && !(20..=8192).contains(&body.len()) {
                    return Err(err("unsupported Start104 envelope"));
                }
                if opcode != 104 && body.len() > 256 {
                    return Err(err("unsupported HiddenCatch start envelope"));
                }
                if let Err(reason) = r.check_start_dispatch(r.selector) {
                    return Ok(Observation {
                        start_rejection: Some(reason),
                        ..Observation::default()
                    });
                }
                let transport_count =
                    Runtime::transport_representatives(next.members.values()).len();
                let local_partner = if transport_count == next.members.len() {
                    None
                } else if transport_count == 1
                    && next.player_round()
                    && r.rules.endpoint == rules::EndpointPolicy::AuthenticatedRelay
                {
                    Some(r.local_members(m.key)?[1].key)
                } else {
                    return Ok(Observation {
                        start_rejection: Some("mixed_local_remote_round_unmeasured"),
                        ..Observation::default()
                    });
                };
                if r.rules.c2_c3.utilities {
                    // If `C->S 104` arrives immediately after `C->S 585` (e.g. `Chơi 1 mình`
                    // auto-start or fast host click) before the queued `final_batch.setup`
                    // has flushed, commit setup for any requested member so start succeeds
                    // cleanly instead of disconnecting the player.
                    let pending_setup: Vec<Membership> = next
                        .members
                        .values()
                        .filter(|mem| !mem.setup && r.requested.contains(&mem.key))
                        .map(|mem| mem.key)
                        .collect();
                    for key in pending_setup {
                        let _ = next.setup(key);
                    }
                }
                let solo = next.allows_solo_start() && next.members.len() == 1;
                if r.rules.c2_c3.utilities {
                    if next.members.len() == 1 && !solo {
                        return Ok(Observation {
                            start_rejection: Some("solo_not_allowed"),
                            ..Observation::default()
                        });
                    }
                    if next.phase != Phase::Idle
                        || next.host != Some(m.key.identity)
                        || !next.members.values().all(|mem| {
                            mem.setup
                                && (Some(mem.key.identity) == next.host
                                    || local_partner.is_some_and(|p| p == mem.key)
                                    || mem.ready)
                        })
                    {
                        return Ok(Observation {
                            start_rejection: Some("start_precondition_not_ready"),
                            ..Observation::default()
                        });
                    }
                }
                if r.selector == wire::RoomTeamSelector::Manner
                    && !solo
                    && next.custom_map_spawns.is_none()
                    && match r.rules.teams {
                        TeamPolicy::Any => false,
                        TeamPolicy::BalancedManner => {
                            !(r.allow_coop_single_team_start() || next.allow_coop_single_team_start)
                                && !next.balanced_teams()
                        }
                        TeamPolicy::FreeMultiTeam => {
                            !((r.allow_coop_single_team_start()
                                || next.allow_coop_single_team_start)
                                && next.members.values().all(|m| m.team == 0))
                                && !next.balanced_free_buckets()
                        }
                    }
                {
                    return Ok(Observation {
                        start_rejection: Some("manner_fixed_teams_unbalanced"),
                        ..Observation::default()
                    });
                }
                let player_start = if let Some(catalog) =
                    r.managed_round.as_ref().and_then(|p| p.characters.as_ref())
                {
                    if next.members.len() > r.admission_capacity() {
                        return Ok(Observation {
                            start_rejection: Some("roster_exceeds_map_spawns"),
                            ..Observation::default()
                        });
                    }
                    let spawns = r.player_spawns(&next)?;
                    let captain_slots = (r.room_mode() == Some(12))
                        .then(|| next.captain_slots_for_current_roster());
                    let players =
                        next.members
                            .values()
                            .map(|member| {
                                let base_character = member
                                    .character
                                    .ok_or_else(|| err("missing chosen character"))?;
                                catalog.get(base_character)?;
                                let character = if captain_slots.as_ref().is_some_and(|caps| {
                                    caps.get(&member.team) == Some(&member.slot)
                                }) {
                                    wire::f2_special::captain_character_for_base(base_character)
                                } else {
                                    base_character
                                };
                                Ok(wire::StartPlayer {
                                    slot: member.slot,
                                    spawn: spawns[&member.slot],
                                    character,
                                    team: member.team,
                                })
                            })
                            .collect::<io::Result<Vec<_>>>()?;
                    let template = r.body(Template::Start121);
                    let map_is_superfighter = wire::start121_map(template)
                        .is_ok_and(|(_, name)| name.starts_with(b"SuperFighter"));
                    let projected;
                    let start_mode = if map_is_superfighter
                        && !r
                            .wire_room_mode()
                            .is_some_and(wire::is_superfighter_start121_mode)
                    {
                        Some(18)
                    } else if solo {
                        let solo_mode = match r.wire_room_mode() {
                            Some(0) if r.model.custom_map_spawns.is_some() => Some(22),
                            other => other,
                        };
                        Some(solo_mode.ok_or_else(|| err("missing solo room mode"))?)
                    } else {
                        r.wire_room_mode().filter(|&m| m != 0)
                    };
                    let template = if let Some(mode) = start_mode {
                        projected = wire::start121_room_mode(template, mode)?;
                        &projected
                    } else {
                        template
                    };
                    Some(wire::start121_players(template, &players)?)
                } else {
                    None
                };
                let round = if local_partner.is_some() {
                    next.begin_with_local_host(m.key, local_partner)?
                } else {
                    next.begin(m.key)?
                };
                if let Some(hc) = next.hidden_catch.as_mut() {
                    hc.begin_match(round);
                }
                if let Some(first) = next.stage_maps.first()
                    && matches!(r.room_mode(), Some(14 | 16 | 22))
                    && wire::start121_map(r.body(Template::Start121))?.0 == first.map_code
                {
                    if transport_count != next.members.len()
                        || !next.coop_single_team_round_active()
                        || next.stage_maps.iter().any(|entry| {
                            r.stage_map_choice(entry.map_code)
                                .map_or(true, |choice| choice.spawn_count < next.members.len())
                        })
                    {
                        return Ok(Observation {
                            start_rejection: Some("invalid_stage_clear_roster"),
                            ..Observation::default()
                        });
                    }
                    next.stage_clear = Some(StageClearRun {
                        round,
                        index: 0,
                        pending: None,
                    });
                }
                if let Some(terrain) = &next.terrain {
                    next.bombs.set_grid(terrain.grid_size());
                }
                next.pickups = r.begin_pickups(round, &r.floor_catalog)?;
                if let Some(profile) = &r.managed_round {
                    for member in next.members.values() {
                        next.bomb_capacity[usize::from(member.slot)] =
                            if let Some(catalog) = &profile.characters {
                                catalog
                                    .get(
                                        member
                                            .character
                                            .ok_or_else(|| err("missing chosen character"))?,
                                    )?
                                    .capacity
                            } else {
                                profile.initial_bomb_capacity[usize::from(member.slot)]
                            };
                    }
                }
                if r.rules.item_policy.enabled() {
                    let catalog = r
                        .managed_round
                        .as_ref()
                        .and_then(|profile| profile.characters.as_ref())
                        .ok_or_else(|| err("basic items require measured player characters"))?;
                    for member in next.members.values_mut() {
                        let character = member
                            .character
                            .ok_or_else(|| err("missing chosen character"))?;
                        let stats = catalog.get(character)?;
                        member.item_stats = Some(stats);
                        character_stats.push(CharacterStatsObservation {
                            round,
                            slot: member.slot,
                            character,
                            stats,
                        });
                    }
                }
                if r.rules.life_actions.needle() {
                    for member in next.members.values_mut() {
                        if member.bot_carried_needle {
                            member.life.grant_carried_needle_credit();
                        }
                    }
                }
                if !solo
                    && matches!(
                        r.rules.endpoint,
                        rules::EndpointPolicy::Relay | rules::EndpointPolicy::AuthenticatedRelay
                    )
                {
                    let rows = next
                        .members
                        .values()
                        .map(|member| {
                            let channel = r
                                .channels
                                .get(&member.key.identity)
                                .filter(|c| c.connection == member.key.connection)
                                .ok_or_else(|| err("missing relay channel owner"))?;
                            let authority = channel
                                .relay_authority
                                .clone()
                                .ok_or_else(|| err("relay requires account-owned channels"))?;
                            Ok((
                                member.slot,
                                member.key,
                                std::net::Ipv4Addr::from(channel.endpoint),
                                authority,
                            ))
                        })
                        .collect::<io::Result<Vec<_>>>()?;
                    if r.rules.endpoint == rules::EndpointPolicy::AuthenticatedRelay {
                        r.authenticated
                            .as_mut()
                            .ok_or_else(|| err("missing authenticated relay"))?
                            .prepare(&next, rows)?;
                    } else {
                        let relay = r.relay.as_mut().ok_or_else(|| err("missing relay pool"))?;
                        let reservation = relay.prepare(&next, rows)?;
                        relay.install(reservation);
                    }
                }
                let effective_wire_mode = {
                    let map_is_sf = wire::start121_map(r.body(Template::Start121))
                        .is_ok_and(|(_, name)| name.starts_with(b"SuperFighter"));
                    if map_is_sf
                        && r.maps.is_some()
                        && !r
                            .wire_room_mode()
                            .is_some_and(wire::is_superfighter_start121_mode)
                    {
                        Some(18)
                    } else if solo
                        && r.wire_room_mode() == Some(0)
                        && r.model.custom_map_spawns.is_some()
                    {
                        Some(22)
                    } else {
                        r.wire_room_mode()
                    }
                };
                let mut start_payload = if let Some(mode) = effective_wire_mode {
                    let source = player_start
                        .as_deref()
                        .unwrap_or_else(|| r.body(Template::Start121));
                    Some(wire::start121_room_mode(source, mode)?)
                } else {
                    player_start
                };
                // MonWarsBBR also needs the map component: 176 dispatches
                // the boss hit to StageClear (14), not the generic variant.
                let wars = r.emit_f3_spawn_203_204()
                    && r.wire_room_mode() == Some(14)
                    && r.body_opt(Template::Start121)
                        .and_then(|body| wire::start121_map(body).ok())
                        .is_some_and(|(code, name)| code == 774 && name == b"MonWarsBBR");
                if wars || r.native_role_start(solo)? {
                    let source = start_payload
                        .as_deref()
                        .unwrap_or_else(|| r.body(Template::Start121));
                    start_payload = Some(wire::start121_map_component(source)?);
                }
                let slot_pets = if next.hidden_catch.is_some() {
                    Vec::new()
                } else {
                    next.members
                        .values()
                        .filter_map(|member| member.pet.as_ref().map(|pet| (member.slot, pet)))
                        .collect::<Vec<_>>()
                };
                if !slot_pets.is_empty() {
                    let source = start_payload
                        .as_deref()
                        .unwrap_or_else(|| r.body(Template::Start121));
                    if wire::start121_supports_pets(source) {
                        start_payload = Some(wire::start121_pets(source, &slot_pets)?);
                    }
                }
                for peer in Runtime::transport_representatives(next.members.values()) {
                    let mut start_packets = vec![("floor582".into(), r.round_floor_reply()?)];
                    if let Some(hc) = next.hidden_catch.as_ref() {
                        let puzzles_body = wire::hidden_catch::encode_puzzle_list_615(&hc.puzzles)?;
                        start_packets.push((
                            "hc615-puzzles".into(),
                            packet(
                                wire::hidden_catch::HC_S2C_PUZZLE_LIST_615,
                                puzzles_body.clone(),
                            ),
                        ));
                        start_packets.push((
                            "hc616-puzzles".into(),
                            packet(wire::hidden_catch::HC_S2C_MATCH_PUZZLES_616, puzzles_body),
                        ));
                    }
                    start_packets.push((
                        "start121".into(),
                        r.reply(Template::Start121, start_payload.clone()),
                    ));
                    effects.push((
                        peer.key.identity,
                        Runtime::member_batch(peer.key, Some(round), 0, start_packets),
                    ));
                }
            }
            147 if next.stage_clear.is_some() => {
                wire::f3_pve::stage_clear_ack147(body)?;
                let member = r.member(self.identity, self.connection)?;
                let stage = next.stage_clear.as_mut().expect("active stage");
                let Some(barrier) = stage.pending.as_mut() else {
                    return Ok(Observation::default());
                };
                if !matches!(next.phase, Phase::Armed { round } if round == stage.round) {
                    return Err(err("StageClear outside current round"));
                }
                match barrier.acknowledge(member.key, Instant::now()) {
                    Ok(true) => {
                        let round = stage.round;
                        let destination = next.stage_maps[stage.index];
                        stage.pending = None;
                        r.finish_stage_clear(&mut next, round, destination, &mut effects)?;
                    }
                    Ok(false) => {}
                    Err(_) => return Ok(Observation::default()),
                }
            }
            99 => {
                let m = r.member(self.identity, self.connection)?;
                let local = if Runtime::transport_representatives(next.members.values()).len() == 1
                    && next.members.len() > 1
                {
                    r.local_members(m.key)?
                        .into_iter()
                        .map(|p| p.key)
                        .collect::<Vec<_>>()
                } else {
                    vec![m.key]
                };
                let port = wire::loading99_port(body, local.len())?;
                if next.phase == Phase::Idle {
                    next.observe_after_abort(m.key)?;
                    dropped_after_abort = true;
                } else {
                    let Phase::Loading { round, .. } = next.phase else {
                        return Err(err("no loading barrier"));
                    };
                    let mut complete = false;
                    for &member in &local {
                        complete = next.ack(member, round)?;
                        loaded_endpoints.push((member, port));
                    }
                    if complete {
                        let mut f2_live_seed_packets: Vec<(String, Reply)> = Vec::new();
                        if let Some(mode) = r.f2_special_mode_for_map()? {
                            if r.has_f2_runtime() {
                                return Err(err(
                                    "F2 special probe conflicts with installed F2 runtime",
                                ));
                            }
                            next.arm_f2_special_mode(round, mode)?;
                            if r.maps.is_some() {
                                for (lbl, op, b) in
                                    next.arm_f2_special_live_packets(round, Instant::now())?
                                {
                                    f2_live_seed_packets.push((lbl.into(), packet(op, b)));
                                }
                            }
                        }
                        if r.room_mode() == Some(12) {
                            for (lbl, op, b) in next.arm_captain_mode(round)? {
                                f2_live_seed_packets.push((lbl.into(), packet(op, b)));
                            }
                        }
                        let mut endpoint_rows = Vec::with_capacity(next.round_size());
                        for peer in next.members.values() {
                            let p = if local.contains(&peer.key) {
                                port
                            } else {
                                *r.ports
                                    .get(&peer.key)
                                    .ok_or_else(|| err("missing current loading endpoint"))?
                            };
                            let channel = r
                                .channels
                                .get(&peer.key.identity)
                                .filter(|channel| channel.connection == peer.key.connection)
                                .ok_or_else(|| err("missing current endpoint channel"))?;
                            endpoint_rows.push((peer.key, peer.slot, channel.endpoint, p));
                        }
                        let solo = next.solo_round();
                        let plan = if solo {
                            None
                        } else if next.player_round() {
                            Some(crate::peer_routes::LegacyDirectPlan::from_players(
                                round,
                                next.capacity(),
                                endpoint_rows.iter().copied(),
                            )?)
                        } else {
                            Some(crate::peer_routes::LegacyDirectPlan::new(
                                round,
                                next.round_size(),
                                endpoint_rows.iter().copied(),
                            )?)
                        };
                        let key = crate::room::wire_key(round)?;
                        let monhost = r.emit_f3_monhost_132().then(f3_monhost_132).transpose()?;
                        let host_slot = next
                            .host
                            .and_then(|host| next.members.get(&host))
                            .map_or(m.slot, |host| host.slot);
                        let map = r
                            .body_opt(Template::Start121)
                            .and_then(|body| wire::start121_map(body).ok());
                        let map_ref = map.as_ref().map(|(c, n)| (*c, n.as_slice()));
                        let f3_start_packets = if r.emit_f3_spawn_203_204()
                            && let Some(packets) = map_monsters(&mut next, map_ref, host_slot)?
                        {
                            packets.into_iter().map(|p| ("monhost204", p)).collect()
                        } else if next.stage_clear.is_some() {
                            let first = next.stage_maps[0];
                            next.set_f3_boss_hp(Some(first.boss_hp));
                            vec![(
                                "monhost204",
                                f3_delegate_only_204(first.boss_object_id, host_slot)?,
                            )]
                        } else if r.emit_f3_spawn_203_204() {
                            let should_spawn = r.maps.is_none()
                                || matches!(r.room_mode(), Some(14 | 16 | 19 | 22 | 32 | 33))
                                || is_f3_pve_map(map_ref);
                            if !should_spawn {
                                Vec::new()
                            } else {
                                let (selector, def_key) = f3_spawn_selector_and_key(map_ref);
                                let ((pos_x, pos_y), boss_hp) = f3_spawn_pos_and_boss_hp(map_ref);
                                if next.coop_single_team_round_active() {
                                    next.set_f3_boss_hp(boss_hp);
                                }
                                if map_ref == Some((774, b"MonWarsBBR")) {
                                    vec![("monhost204", f3_delegate_only_204(0, host_slot)?)]
                                } else {
                                    let [spawn, delegation] =
                                        f3_spawn_203_204_at(selector, def_key, pos_x, pos_y)?;
                                    vec![("spawn203", spawn), ("monhost204", delegation)]
                                }
                            }
                        } else {
                            Vec::new()
                        };
                        let roster = next
                            .members
                            .values()
                            .map(|m| (m.slot, m.team))
                            .collect::<Vec<_>>();
                        let hc_start_replies: Vec<(String, Reply)> =
                            if let Some(hc) = &mut next.hidden_catch {
                                hc.try_start_round(&roster, Instant::now())?
                                    .into_iter()
                                    .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                                    .collect()
                            } else {
                                Vec::new()
                            };
                        // 197 -> 196/0 restores the saved stage (KR E78620 phase 3).
                        // On a direct role start there is no saved list. Start
                        // the clock in place so 212/357 reach the active component.
                        let clock = if r.native_role_start(solo)? {
                            Some(("role-clock198", 90_000))
                        } else if matches!(next.monsters, Some(crate::room::MonsterObjective::Wars))
                        {
                            Some(("monster-clock198", crate::room::MONSTER_CLOCK_MS))
                        } else {
                            None
                        };
                        for peer in Runtime::transport_representatives(next.members.values()) {
                            if let Some((label, limit_ms)) = clock {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        1000,
                                        vec![(
                                            label.into(),
                                            packet(
                                                198,
                                                wire::f3_pve::stage_clear198(
                                                    0, limit_ms, 30_000, 0,
                                                )?,
                                            ),
                                        )],
                                    ),
                                ));
                            } else {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        0,
                                        vec![("go197".into(), r.reply(Template::Go197, None))],
                                    ),
                                ));
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        if next.hidden_catch.is_some() {
                                            400
                                        } else {
                                            1000
                                        },
                                        vec![(
                                            "play196".into(),
                                            if next.hidden_catch.is_some() {
                                                packet(
                                                    196,
                                                    wire::hidden_catch::encode_hc_play196()?,
                                                )
                                            } else {
                                                r.reply(Template::Play196, None)
                                            },
                                        )],
                                    ),
                                ));
                            }
                            if !hc_start_replies.is_empty() {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        600,
                                        hc_start_replies.clone(),
                                    ),
                                ));
                            }
                            let mut packets = vec![(
                                "peer153".into(),
                                r.reply(
                                    Template::Peer153,
                                    Some(if solo {
                                        let (_, slot, ip, port) = endpoint_rows[0];
                                        wire::peer153_players(
                                            r.body(Template::Peer153),
                                            key,
                                            slot,
                                            &[(slot, ip, port)],
                                        )?
                                    } else if local.len() == 2 {
                                        let rows = plan
                                            .as_ref()
                                            .expect("non-solo plan")
                                            .for_player(round, peer.key)?;
                                        let own: Vec<_> = rows.iter().map(|row| row.0).collect();
                                        wire::peer153_for_local_slots(
                                            r.body(Template::Peer153),
                                            key,
                                            &own,
                                            &rows,
                                        )?
                                    } else if next.player_round() {
                                        wire::peer153_players(
                                            r.body(Template::Peer153),
                                            key,
                                            peer.slot,
                                            &if let Some(owner) = &r.authenticated {
                                                owner.decorate(
                                                    peer.key,
                                                    plan.as_ref()
                                                        .expect("non-solo plan")
                                                        .for_player(round, peer.key)?,
                                                )?
                                            } else {
                                                plan.as_ref()
                                                    .expect("non-solo plan")
                                                    .for_player(round, peer.key)?
                                            },
                                        )?
                                    } else {
                                        wire::peer153(
                                            r.body(Template::Peer153),
                                            key,
                                            peer.slot,
                                            &if r.rules.endpoint == rules::EndpointPolicy::Relay {
                                                r.relay
                                                    .as_ref()
                                                    .ok_or_else(|| {
                                                        err("missing relay reservation")
                                                    })?
                                                    .endpoints(peer.key)?
                                            } else {
                                                plan.as_ref()
                                                    .expect("non-solo plan")
                                                    .for_recipient(round, peer.key)?
                                                    .to_vec()
                                            },
                                        )?
                                    }),
                                ),
                            )];
                            for (label, reply) in &f3_start_packets {
                                packets.push(((*label).into(), reply.clone()));
                            }
                            if let Some(reply) = &monhost {
                                packets.push(("monhost132".into(), reply.clone()));
                            }
                            for (label, reply) in &f2_live_seed_packets {
                                packets.push((label.clone(), reply.clone()));
                            }
                            effects.push((
                                peer.key.identity,
                                Runtime::member_batch(peer.key, Some(round), 2000, packets),
                            ));
                        }
                    }
                }
            }
            205 if body.len() == 9 => {
                let member = r.member(self.identity, self.connection)?;
                let mut say = wire::PetSay205::decode(body)?;
                let Some(pet) = member.pet.as_ref() else {
                    return Ok(Observation::default());
                };
                if pet.id != u32::from(say.pet_type) {
                    return Ok(Observation::default());
                }
                say.slot = u16::from(member.slot);
                let payload = say.encode()?;
                match (&next.phase, say.in_battle) {
                    (Phase::Idle, 0) => {
                        for peer in Runtime::transport_representatives(next.members.values()) {
                            if peer.setup && peer.key.identity != member.key.identity {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        None,
                                        0,
                                        vec![(
                                            "pet_say425".into(),
                                            packet(wire::PetSay205::S2C_OPCODE, payload.clone()),
                                        )],
                                    ),
                                ));
                            }
                        }
                    }
                    (Phase::Armed { round }, 1) => {
                        for peer in Runtime::transport_representatives(next.members.values()) {
                            if peer.key.identity != member.key.identity {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(*round),
                                        0,
                                        vec![(
                                            "pet_say425".into(),
                                            packet(wire::PetSay205::S2C_OPCODE, payload.clone()),
                                        )],
                                    ),
                                ));
                            }
                        }
                    }
                    _ => return Ok(Observation::default()),
                }
                if effects.is_empty() {
                    return Ok(Observation::default());
                }
            }
            opcode if is_f3_probe_opcode(opcode) => {
                let member = r.member(self.identity, self.connection)?;
                if observe_f3_spawn {
                    let maybe_frame = next.observe_f3_spawn_frame(member.key, body.len())?;
                    let armed_round = match next.phase {
                        Phase::Armed { round } => Some(round),
                        _ => None,
                    };
                    let relay_label =
                        if next.host == Some(member.key.identity) && armed_round.is_some() {
                            match opcode {
                                132 if wire::f3_pve::MonActionStep132Candidate::decode(body)
                                    .is_ok() =>
                                {
                                    Some("mon132_relay")
                                }
                                180 if wire::f3_pve::MonActionStep180Candidate::decode(body)
                                    .is_ok() =>
                                {
                                    Some("mon180_relay")
                                }
                                187 if wire::f3_pve::MonAction187::decode(body).is_ok() => {
                                    Some("mon187_relay")
                                }
                                188 if wire::f3_pve::MonAction188::decode(body).is_ok() => {
                                    Some("mon188_relay")
                                }
                                _ => None,
                            }
                        } else {
                            None
                        };
                    if let (Some(label), Some(round)) = (relay_label, armed_round) {
                        for peer in Runtime::transport_representatives(next.members.values()) {
                            if peer.key.identity != member.key.identity {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        0,
                                        vec![(label.into(), packet(opcode, body.to_vec()))],
                                    ),
                                ));
                            }
                        }
                    }
                    let map_owned = next.monsters.is_some();
                    let boss_hit_object = if armed_round.is_some()
                        && next.coop_single_team_round_active()
                        && ((!map_owned && next.stage_clear.is_none())
                            || next.host == Some(member.key.identity))
                    {
                        match opcode {
                            129 => wire::f3_pve::MonStateReport129::decode(body)
                                .ok()
                                .filter(|r| !map_owned || (r.state_a, r.state_b) == (1, 0))
                                .map(|r| r.object_id),
                            130 if !map_owned => wire::f3_pve::MonDamageReport130::decode(body)
                                .ok()
                                .map(|r| r.object_id),
                            _ => None,
                        }
                    } else {
                        None
                    };
                    if let (Some(round), Some(object_id)) = (armed_round, boss_hit_object) {
                        let before = next.f3_boss_hp();
                        let removed = if map_owned {
                            next.monster_hit(object_id, Instant::now())
                        } else {
                            next.stage_clear.as_ref().is_none_or(|stage| {
                                next.stage_maps[stage.index].boss_object_id == object_id
                            }) && next.damage_f3_boss(1, Instant::now())
                        };
                        let update = if removed {
                            let body = wire::f3_pve::RemoveSyncObject205::new(object_id, 0, 0)
                                .encode()
                                .map_err(io::Error::other)?;
                            Some((
                                "boss_defeat205",
                                packet(wire::f3_pve::RemoveSyncObject205::OPCODE, body),
                            ))
                        } else if matches!(next.monsters, Some(crate::room::MonsterObjective::Wars))
                            && let (Some(old), Some(hp)) = (before, next.f3_boss_hp())
                            && hp < old
                        {
                            let body = wire::f3_pve::wars_hit176(hp).map_err(io::Error::other)?;
                            Some(("wars_hit176", packet(176, body)))
                        } else {
                            None
                        };
                        if let Some((label, reply)) = update {
                            for peer in Runtime::transport_representatives(next.members.values()) {
                                effects.push((
                                    peer.key.identity,
                                    Runtime::member_batch(
                                        peer.key,
                                        Some(round),
                                        0,
                                        vec![(label.into(), reply.clone())],
                                    ),
                                ));
                            }
                        }
                    }
                    if let Some(frame) = maybe_frame {
                        f3_monhost = Some(F3MonhostObservation {
                            opcode,
                            payload_len: body.len(),
                            frame,
                        });
                    // Non-lethal damage must persist even after the diagnostic frame budget.
                    } else if effects.is_empty() && boss_hit_object.is_none() {
                        return Ok(Observation::default());
                    }
                } else {
                    if !r.emit_f3_monhost_132() || !matches!(opcode, 132 | 180 | 204) {
                        return Err(err("native_stage_guard"));
                    }
                    if next.host != Some(member.key.identity) {
                        return Err(err("F3 MonHost frame owner mismatch"));
                    }
                    if body.is_empty() || body.len() > F3_MONHOST_MAX_PAYLOAD {
                        return Err(err("F3 MonHost payload bound"));
                    }
                    match opcode {
                        132 => {
                            wire::f3_pve::MonActionStep132Candidate::decode(body)
                                .map_err(io::Error::other)?;
                        }
                        180 => {
                            wire::f3_pve::MonActionStep180Candidate::decode(body)
                                .map_err(io::Error::other)?;
                        }
                        204 => {
                            wire::f3_pve::MonActionDelegationCandidate::decode(body)
                                .map_err(io::Error::other)?;
                        }
                        _ => unreachable!("F3 MonHost opcode arm is bounded"),
                    }
                    let frame = next.observe_f3_monhost_frame(member.key)?;
                    f3_monhost = Some(F3MonhostObservation {
                        opcode,
                        payload_len: body.len(),
                        frame,
                    });
                }
            }
            190 => {
                let m = r.member(self.identity, self.connection)?;
                if !body.is_empty() {
                    return Err(err("known190 observation shape"));
                }
                if next.phase == Phase::Idle {
                    next.observe_after_abort(m.key)?;
                    dropped_after_abort = true;
                } else if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(m.key)?;
                    dropped_after_abort = true;
                } else if !matches!(next.phase, Phase::Armed { .. }) {
                    return Err(err("known190 observation phase"));
                }
            }
            172 => {
                let m = r.member(self.identity, self.connection)?;
                if !(8..=4096).contains(&body.len()) {
                    return Err(err("known172 observation shape"));
                }
                let sub = read_uint(&body[..2], Width::U16).map_err(io::Error::other)?;
                let valid = match sub {
                    0 => body.len() == 8,
                    1 => body.len() >= 10 && (body.len() - 10).is_multiple_of(4),
                    2 | 3 => body.len() == 12,
                    _ => false,
                };
                if !valid {
                    return Err(err("known172 observation shape"));
                }
                if next.phase == Phase::Idle {
                    next.observe_after_abort(m.key)?;
                    dropped_after_abort = true;
                } else if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(m.key)?;
                    dropped_after_abort = true;
                } else if !matches!(next.phase, Phase::Armed { .. }) {
                    return Err(err("known172 observation phase"));
                }
            }
            96 if r.maps.is_some() => {
                let member = r.member(self.identity, self.connection)?;
                if body.len() != 6 {
                    return Err(err("map choice96 shape"));
                }
                if r.rules.c2_c3.utilities && matches!(next.phase, Phase::Ending { .. }) {
                    // When the host returns to CWaitingRoomStage slightly ahead of a peer,
                    // CA.exe may emit an automatic map-table fallback C->S 96 while the room
                    // is still finishing Phase::Ending return180. Consume softly without teardown.
                    return Ok(Observation::default());
                }
                if r.selected_map == usize::MAX
                    && (next.hidden_catch.is_some() || matches!(r.room_mode(), Some(28 | 29 | 31)))
                {
                    return Ok(Observation::default());
                }
                let code = read_uint(&body[..2], Width::U16).map_err(io::Error::other)? as u16;
                let index = read_uint(&body[2..], Width::U32).map_err(io::Error::other)? as u32;
                let catalog = r.maps.as_ref().expect("catalog");
                let chosen = match catalog.select(code, index) {
                    Ok(chosen) => chosen,
                    Err(error) => {
                        if next.hidden_catch.is_some()
                            || matches!(r.room_mode(), Some(28 | 29 | 31))
                        {
                            let Some(hc_idx) = catalog
                                .choices
                                .iter()
                                .position(|c| c.code == 399)
                                .or_else(|| catalog.choices.iter().position(|c| c.code == 384))
                            else {
                                return Ok(Observation::default());
                            };
                            hc_idx
                        } else {
                            return Err(error);
                        }
                    }
                };
                if !member.setup && matches!(r.room_mode(), Some(14 | 16 | 33)) && chosen == 0 {
                    return Ok(Observation::default());
                }
                if next.members.len() > catalog.choices[chosen].spawn_count {
                    return Ok(Observation {
                        map_rejection: Some("roster_exceeds_map_spawns"),
                        ..Observation::default()
                    });
                }
                map_choice =
                    Some(r.select_waiting_map(&mut next, member.key, chosen, &mut effects)?);
                next.waiting.random_map = false;
            }
            96 | 266 => {
                r.member(self.identity, self.connection)?;
                if (opcode == 96 && body.len() != 6) || (opcode == 266 && body.len() != 12) {
                    return Err(err("known room ancillary shape mismatch"));
                }
                // CP019/020 known map-selection/setup traffic; Python leaves
                // these shapes unanswered. No new authority/side effect.
            }
            202 => {
                let member = r.member(self.identity, self.connection)?;
                // C2S202 after rank has one opaque five-word row per
                // authenticated local actor. In full-game mode, pressing Exit
                // mid-battle also emits C2S202 before leaving to the lobby.
                let count = next
                    .members
                    .values()
                    .filter(|peer| peer.key.connection == member.key.connection)
                    .count();
                if !matches!(count, 1 | 2)
                    || body.len() != 2 + 20 * count
                    || read_uint(&body[..1], Width::U8).map_err(io::Error::other)? != 0
                    || read_uint(&body[1..2], Width::U8).map_err(io::Error::other)? != count as u64
                {
                    return Err(err("unsupported closed-result202 envelope"));
                }
                if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(member.key)?;
                    dropped_after_abort = true;
                } else if next.phase == Phase::Idle {
                    if r.rules.c2_c3.utilities {
                        let _ = next.observe_after_abort(member.key);
                    } else {
                        next.observe_after_abort(member.key)?;
                    }
                    dropped_after_abort = true;
                } else if r.rules.c2_c3.utilities
                    && matches!(next.phase, Phase::Armed { .. } | Phase::Loading { .. })
                {
                    let mut local_keys: Vec<_> = next
                        .members
                        .values()
                        .filter(|peer| peer.key.connection == member.key.connection)
                        .map(|peer| (peer.slot, peer.key))
                        .collect();
                    local_keys.sort_by_key(|(slot, _)| *slot);
                    for (_, key) in local_keys {
                        if r.rules.departure == DeparturePolicy::ContinuePlayers
                            && matches!(next.phase, Phase::Armed { .. })
                        {
                            let round = next.depart_player(key, Instant::now())?;
                            effects.extend(r.continuing_departure(key, &next, round)?);
                        } else {
                            next.leave(key)?;
                            effects.extend(r.departure(key, &next)?);
                        }
                        remove_requested.push(key);
                    }
                    effects.push((
                        self.identity,
                        r.lobby_batch(
                            self.identity,
                            self.connection,
                            0,
                            vec![
                                ("return241".into(), r.ready.clone()),
                                ("return91".into(), r.reply(Template::Listing91, None)),
                            ],
                        ),
                    ));
                    listing_changed = true;
                } else {
                    return Err(err("active battle exit202 not ported"));
                }
            }
            59 if r.managed_round.is_some() => {
                let member = r.member(self.identity, self.connection)?;
                crate::diagnostic59::measured(body)?;
                // Company observation policy only; no reply, authority, activity
                // or transition follows from the client's buffered records.
                next.observe_diagnostic59(member.key)?;
            }
            167 => {
                let member = r.member(self.identity, self.connection)?;
                if next.hidden_catch.is_some() {
                    r.publish(next, effects)?;
                    return Ok(Observation::default());
                }
                let measured = if let Some(profile) = &r.managed_round {
                    profile.limits.opaque167.contains(&body.len())
                        // Exact 8-byte envelope also occurs after needle165 in
                        // both CP037 and the current native capture. Semantics
                        // stay opaque: bounded observation, no ACK or mutation.
                        || (r.rules.life_actions.needle() && body.len() == 8)
                        // KR 1191DD0/B7A590/B7A650 (o8): Tank/Shark effect cleanup sends
                        // 4B C->S 167 ([u16 slot, u16 3|4]). Semantics stay bounded observation.
                        || (r.rules.item_policy.f1d_all_ships() && body.len() == 4)
                        // Full-game multi-event maps (e.g. PangLand16 sprinklers / multi-deaths)
                        // batch variable-length opaque167 records up to 512B.
                        || (r.rules.c2_c3.utilities && (4..=512).contains(&body.len()))
                } else if next.capacity() == 8 {
                    r.rules.owner_bombs() && [4, 22, 42].contains(&body.len())
                } else {
                    [4, 16, 32].contains(&body.len())
                        || (next.capacity() == 4 && r.rules.owner_bombs() && body.len() == 22)
                };
                if !measured {
                    return Err(err("opaque167 measured sizes"));
                }
                if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(member.key)?;
                    dropped_after_abort = true;
                } else if next.phase == Phase::Idle {
                    next.observe_after_abort(member.key)?;
                    dropped_after_abort = true;
                } else if r.rules.c2_c3.utilities {
                    let _ = next.observe_opaque167(member.key);
                } else {
                    next.observe_opaque167(member.key)?;
                }
            }
            123 => {
                let m = r.member(self.identity, self.connection)?;
                if body.len() != 10 {
                    return Err(err("opaque123 measured size"));
                }
                if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(m.key)?;
                    dropped_after_abort = true;
                } else if next.phase == Phase::Idle {
                    next.observe_after_abort(m.key)?;
                    dropped_after_abort = true;
                } else {
                    next.observe_opaque123(m.key)?;
                }
            }
            122 => {
                let member = r.member(self.identity, self.connection)?;
                if r.rules.item_policy.f1b_remote_drill()
                    && let Ok(report) = wire::remote_detonation122(body)
                {
                    if matches!(next.phase, Phase::Ending { .. }) {
                        next.observe_closed(member.key)?;
                        dropped_after_abort = true;
                    } else if next.phase == Phase::Idle {
                        next.observe_after_abort(member.key)?;
                        dropped_after_abort = true;
                    } else if let Phase::Armed { round } = next.phase {
                        match next.bombs.trigger_remote_detonation(
                            round,
                            member.key,
                            member.slot,
                            report,
                        ) {
                            Ok(ticket) => {
                                let blast = packet(158, bombs::explode158(ticket.id)?);
                                for peer in
                                    Runtime::transport_representatives(next.members.values())
                                {
                                    let mut due = Runtime::member_batch(
                                        peer.key,
                                        Some(ticket.round),
                                        u64::from(report.delay),
                                        vec![("bomb158".into(), blast.clone())],
                                    );
                                    due.guard = Guard::Bomb {
                                        member: peer.key,
                                        ticket: ticket.clone(),
                                    };
                                    due.subject = (!next.player_round()).then_some(member.key);
                                    due.bomb_complete = Some((ticket.clone(), peer.key));
                                    due.bomb_partner = next
                                        .members
                                        .values()
                                        .find(|m| {
                                            m.key != peer.key
                                                && m.key.connection == peer.key.connection
                                        })
                                        .map(|m| m.key);
                                    effects.push((peer.key.identity, due));
                                }
                                bomb = Some(BombObservation {
                                    accepted: true,
                                    id: Some(ticket.id),
                                    reason: "remote_detonation_accepted",
                                });
                            }
                            Err(reason) => {
                                bomb = Some(BombObservation {
                                    accepted: false,
                                    id: None,
                                    reason,
                                });
                            }
                        }
                    } else {
                        bomb = Some(BombObservation {
                            accepted: false,
                            id: None,
                            reason: "inactive_round",
                        });
                    }
                } else {
                    if let Some(cells) = r.bomb_cancellation_cells() {
                        cells.measured_report(body)?;
                    } else if r.emit_f3_spawn_203_204() {
                        let report = wire::bomb_report122(body)?;
                        let (width, height) = next
                            .terrain
                            .as_ref()
                            .map_or(crate::terrain::STANDARD_SIZE, |terrain| terrain.grid_size());
                        if report.property != u32::MAX
                            || report.reason != 4
                            || report.auxiliary != u8::MAX
                            || report.trailing != 0
                            || report.row >= u16::from(height)
                            || report.column >= u16::from(width)
                        {
                            return Err(err("unsupported f3 bomb report122 variant"));
                        }
                    } else {
                        return Err(err("map report122 disabled"));
                    }
                    // No claimed bomb ID, serial or epoch is available in this
                    // measured variant. Observation cannot affect any allocation.
                    if matches!(next.phase, Phase::Ending { .. }) {
                        next.observe_closed(member.key)?;
                        dropped_after_abort = true;
                    } else if next.phase == Phase::Idle {
                        next.observe_after_abort(member.key)?;
                        dropped_after_abort = true;
                    } else {
                        next.observe_bomb122(member.key)?;
                    }
                }
            }
            118 => {
                let map_allows_bombs = rules::RoomRules::map_allows_bombs(next.terrain.as_ref());
                if map_allows_bombs && r.rules.bomb == rules::BombPolicy::Disabled {
                    return Err(err("four-player gameplay not ported"));
                }
                let member = r.member(self.identity, self.connection)?;
                let request = bombs::Request::parse_with_remote(
                    body,
                    r.rules.item_policy.f1b_remote_drill(),
                )?;
                if !map_allows_bombs {
                    return Ok(Observation {
                        bomb: Some(BombObservation {
                            accepted: false,
                            id: None,
                            reason: "map_bombs_disabled",
                        }),
                        ..Observation::default()
                    });
                }
                let wrong_profile_power = if r.rules.item_policy.enabled() {
                    next.members[&self.identity]
                        .item_stats
                        .is_none_or(|stats| stats.power != request.power())
                } else if let Some(profile) = &r.managed_round {
                    if let Some(catalog) = &profile.characters {
                        catalog
                            .get(
                                member
                                    .character
                                    .ok_or_else(|| err("missing chosen character"))?,
                            )?
                            .power
                            != request.power()
                    } else {
                        profile.limits.power.get(usize::from(member.slot)) != Some(&request.power())
                    }
                } else {
                    false
                };
                let result = if wrong_profile_power {
                    Err("unsupported_profile_power")
                } else if r.managed_round.is_none()
                    && ((next.capacity() == 4 && request.power() != 1)
                        || (next.capacity() == 8
                            && request.power()
                                != [1, 1, 1, 1, 1, 1, 2, 2][usize::from(member.slot)]))
                {
                    Err("unsupported_four_power")
                } else if matches!(next.phase, Phase::Armed { .. })
                    && next.members[&self.identity].life.death.is_some()
                {
                    Err("dead_owner")
                } else if let Phase::Armed { round } = next.phase {
                    let roster: Vec<_> = next.members.values().map(|m| m.key).collect();
                    let capacity = next.bomb_capacity[usize::from(member.slot)];
                    let cancel_on_map = r.bomb_cancellation_cells().is_some_and(|cells| {
                        let (row, column) = request.cell();
                        cells.contains(row, column)
                    });
                    if request.remote()
                        && (next.members[&self.identity].life.blocked_pickup()
                            || !next.pickups.has_action_charge(
                                round,
                                member.key,
                                wire::REMOTE_BOMB_KIND,
                            ))
                    {
                        Err("remote_bomb_ineligible")
                    } else if r.rules.item_policy.enabled() {
                        let stats = member
                            .item_stats
                            .ok_or_else(|| err("missing current item stats"))?;
                        next.bombs.admit(
                            round,
                            member.key,
                            member.slot,
                            &request,
                            &roster,
                            bombs::Admission {
                                limits: bombs::Limits {
                                    capacity,
                                    maximum_power: stats.maximum_power,
                                },
                                cancel_on_map,
                                solo: next.solo_round(),
                            },
                        )?
                    } else {
                        next.bombs.admit(
                            round,
                            member.key,
                            member.slot,
                            &request,
                            &roster,
                            bombs::Admission {
                                limits: bombs::Limits {
                                    capacity,
                                    maximum_power: 2,
                                },
                                cancel_on_map,
                                solo: next.solo_round(),
                            },
                        )?
                    }
                } else {
                    Err("inactive_round")
                };
                match result {
                    Err(reason) => {
                        // KR predicts locally before 159. A rejected placement can
                        // otherwise occupy the owner's slot until the round ends.
                        // Never undo an accepted serial on a duplicate or stale request.
                        if let Phase::Armed { round } = next.phase
                            && r.rules.c2_c3.utilities
                            && !request.remote()
                            && matches!(
                                reason,
                                "occupied_cell"
                                    | "owner_capacity_reserved"
                                    | "motion_path_reserved"
                            )
                        {
                            effects.push((
                                member.key.identity,
                                Runtime::member_batch(
                                    member.key,
                                    Some(round),
                                    0,
                                    vec![("cancel160".into(), packet(160, request.cancel160()?))],
                                ),
                            ));
                        }
                        bomb = Some(BombObservation {
                            accepted: false,
                            id: None,
                            reason,
                        })
                    }
                    Ok(bombs::Placement::Cancelled) => {
                        bomb = Some(BombObservation {
                            accepted: false,
                            id: None,
                            reason: "map_cell_cancelled",
                        });
                    }
                    Ok(bombs::Placement::Allocated(ticket)) => {
                        if let Some(terrain) = &mut next.terrain
                            && terrain.place(request.terrain_bomb(ticket.id)).is_err()
                        {
                            // Discard every candidate allocation/serial/reservation.
                            return Ok(Observation {
                                bomb: Some(BombObservation {
                                    accepted: false,
                                    id: None,
                                    reason: "terrain_placement",
                                }),
                                ..Observation::default()
                            });
                        }
                        if request.remote()
                            && !next.pickups.take_action_charge(
                                ticket.round,
                                member.key,
                                wire::REMOTE_BOMB_KIND,
                            )
                        {
                            return Err(err("remote bomb charge disappeared"));
                        }
                        let spawn = packet(159, request.spawn159(ticket.id)?);
                        let blast = (!request.remote())
                            .then(|| bombs::explode158(ticket.id).map(|b| packet(158, b)))
                            .transpose()?;
                        let (b_row, b_col) = request.cell();
                        let coloring_replies: Vec<(String, Reply)> =
                            if next.f2_special_mode() == Some(SpecialMode::Coloring) {
                                next.paint_f2_coloring_blast(
                                    ticket.round,
                                    member.team,
                                    (b_row.min(12)) as u8,
                                    (b_col.min(14)) as u8,
                                    request.power(),
                                )?
                                .into_iter()
                                .map(|(lbl, op, b)| (lbl.into(), packet(op, b)))
                                .collect()
                            } else {
                                Vec::new()
                            };
                        let ai_s2_defeat205: Option<Reply> = if r.room_mode() == Some(33)
                            && next.monsters.is_none()
                            && b_row.abs_diff(4) + b_col.abs_diff(4) <= 6
                            && next.coop_single_team_round_active()
                            && next.damage_f3_boss(1, Instant::now())
                        {
                            Some(packet(
                                wire::f3_pve::RemoveSyncObject205::OPCODE,
                                wire::f3_pve::RemoveSyncObject205::new(1, 0, 0)
                                    .encode()
                                    .map_err(io::Error::other)?,
                            ))
                        } else {
                            None
                        };
                        for peer in Runtime::transport_representatives(next.members.values()) {
                            let mut immediate_pkts = vec![("bomb159".into(), spawn.clone())];
                            immediate_pkts.extend(coloring_replies.clone());
                            if let Some(ref remove205) = ai_s2_defeat205 {
                                immediate_pkts.push(("boss_defeat205".into(), remove205.clone()));
                            }
                            let mut immediate = Runtime::member_batch(
                                peer.key,
                                Some(ticket.round),
                                0,
                                immediate_pkts,
                            );
                            immediate.subject = (!next.player_round()).then_some(member.key);
                            effects.push((peer.key.identity, immediate));
                            if let Some(blast) = &blast {
                                let fuse_ms = if r.rules.c2_c3.utilities { 2900 } else { 6000 };
                                let mut due = Runtime::member_batch(
                                    peer.key,
                                    Some(ticket.round),
                                    fuse_ms,
                                    vec![("bomb158".into(), blast.clone())],
                                );
                                due.guard = Guard::Bomb {
                                    member: peer.key,
                                    ticket: ticket.clone(),
                                };
                                due.subject = (!next.player_round()).then_some(member.key);
                                due.bomb_complete = Some((ticket.clone(), peer.key));
                                due.bomb_partner = next
                                    .members
                                    .values()
                                    .find(|m| {
                                        m.key != peer.key && m.key.connection == peer.key.connection
                                    })
                                    .map(|m| m.key);
                                effects.push((peer.key.identity, due));
                            }
                        }
                        bomb = Some(BombObservation {
                            accepted: true,
                            id: Some(ticket.id),
                            reason: "accepted",
                        });
                    }
                }
            }
            119 => {
                let member = r.member(self.identity, self.connection)?;
                let request = wire::BombAction119::decode(body)?;
                let motion = request.motion;
                let shoe = motion.selector > 3;
                let result = if if shoe {
                    !r.rules.item_policy.shoe()
                } else {
                    !r.rules.item_policy.punch()
                } {
                    Err("motion_disabled")
                } else if shoe && !member.shoe {
                    Err("missing_shoe")
                } else if !shoe && !member.punch {
                    Err("missing_punch")
                } else if member.life.blocked_pickup() {
                    Err("report_ineligible")
                } else if let Phase::Armed { round } = next.phase {
                    if shoe {
                        next.bombs.move_shoe(
                            round,
                            member.key,
                            member.slot,
                            request,
                            Instant::now(),
                        )
                    } else {
                        next.bombs.move_punch(
                            round,
                            member.key,
                            member.slot,
                            request,
                            Instant::now(),
                        )
                    }
                } else {
                    Err("inactive_round")
                };
                match result {
                    Err(reason) => {
                        bomb = Some(BombObservation {
                            accepted: false,
                            id: None,
                            reason,
                        })
                    }
                    Ok(ticket) => {
                        let target = (motion.target_row, motion.target_column);
                        let forbidden = r.bomb_cancellation_cells().is_some_and(|cells| {
                            if shoe {
                                bombs::motion_cells(motion)
                                    .into_iter()
                                    .any(|(row, column)| {
                                        cells.contains(u16::from(row), u16::from(column))
                                    })
                            } else if matches!(motion.selector, 0 | 2) {
                                // Horizontal Punch reserves every possible column
                                // while its wrapped native path remains unmeasured.
                                (0..15).any(|column| cells.contains(u16::from(target.0), column))
                            } else {
                                // Vertical Punch can wrap too: quarantine the
                                // entire column, including cancellation cells.
                                (0..13).any(|row| cells.contains(row, u16::from(target.1)))
                            }
                        });
                        if forbidden
                            || next.terrain.as_mut().is_none_or(|terrain| {
                                let source = (motion.source_row, motion.source_column);
                                if shoe {
                                    terrain.move_shoe(ticket.round, ticket.id, source, target)
                                } else {
                                    terrain.move_bomb(ticket.round, ticket.id, source, target)
                                }
                                .is_err()
                            })
                        {
                            // Discard the candidate ledger change together with terrain.
                            return Ok(Observation {
                                bomb: Some(BombObservation {
                                    accepted: false,
                                    id: None,
                                    reason: "motion_terrain",
                                }),
                                ..Observation::default()
                            });
                        }
                        let reply = packet(162, motion.encode()?);
                        for peer in next.members.values() {
                            let mut batch = Runtime::member_batch(
                                peer.key,
                                Some(ticket.round),
                                0,
                                vec![("bomb162".into(), reply.clone())],
                            );
                            // In player rounds an admitted bomb remains in the
                            // current allocation after its actor departs, just as
                            // spawn159/deadline158 do. Dropping only motion162
                            // would leave the peer at the old terrain root.
                            batch.subject = (!next.player_round()).then_some(member.key);
                            // Even if the actor remains, a retired allocation cannot
                            // deliver an old motion to a recipient or later round.
                            batch.guard = Guard::Bomb {
                                member: peer.key,
                                ticket: ticket.clone(),
                            };
                            effects.push((peer.key.identity, batch));
                        }
                        bomb = Some(BombObservation {
                            accepted: true,
                            id: Some(ticket.id),
                            reason: "accepted_motion",
                        });
                    }
                }
            }
            142 => {
                if r.rules.bomb == rules::BombPolicy::Disabled {
                    return Err(err("four-player gameplay not ported"));
                }
                let member = r.member(self.identity, self.connection)?;
                if body.len() != 7 {
                    return Err(err("known142 size"));
                }
                let row = read_uint(&body[..1], Width::U8).map_err(io::Error::other)? as u8;
                let col = read_uint(&body[1..2], Width::U8).map_err(io::Error::other)? as u8;
                let (width, height) = next
                    .terrain
                    .as_ref()
                    .map_or(crate::terrain::STANDARD_SIZE, |t| t.grid_size());
                let outside_grid = row >= height || col >= width;
                let slot = read_uint(&body[2..3], Width::U8).map_err(io::Error::other)?;
                let aux = read_uint(&body[3..], Width::U32).map_err(io::Error::other)?;
                terrain_notice = Some(if r.rules.item_policy.enabled() {
                    if slot != u64::from(member.slot) || outside_grid {
                        return Err(err("unsupported current item142 report"));
                    }
                    if let Phase::Armed { round } = next.phase {
                        if aux != u64::from(u32::MAX) {
                            // Village10 actual reports use aux=0 for a configured
                            // hidden item. Its meaning remains opaque: do not
                            // derive an item, index or eligibility from it.
                            // Bound observations, then use the same current-cell
                            // clearance policy as the sentinel reports below.
                            next.observe_opaque142(member.key)?;
                        }
                        if !next.pickups.hidden_cell(row, col) {
                            "unknown_hidden_cell"
                        } else if next
                            .terrain
                            .as_ref()
                            .and_then(|t| t.clearance(round, row, col))
                            .is_none()
                        {
                            "no_current_committed_clearance"
                        } else if next.pickups.reveal(round, row, col) {
                            "revealed_current_hidden_cell"
                        } else {
                            "already_revealed"
                        }
                    } else {
                        "inactive_round"
                    }
                } else if matches!(next.capacity(), 4 | 8) {
                    // CP201/209 actual142 follows explosions, including aux37 and -1.
                    // Observe the measured shape only. No reveal/eligibility/item effect.
                    if slot != u64::from(member.slot)
                        || outside_grid
                        // Managed profiles treat aux as an opaque u32. Native
                        // values vary between identical round inputs; accepting
                        // the shape grants no reveal, item, world or ACK effect.
                        // Legacy profiles retain their original allowlists.
                        || (r.managed_round.is_none()
                            && !(if next.capacity() == 8 {
                                [33, 37, 39, 47, u64::from(u32::MAX)].contains(&aux)
                            } else {
                                [37, u64::from(u32::MAX)].contains(&aux)
                            }))
                    {
                        return Err(err("unsupported four bomb-only142 report"));
                    }
                    next.observe_opaque142(member.key)?;
                    "four_bomb_only_observed_no_reveal"
                } else if let Phase::Armed { round } = next.phase {
                    if slot != u64::from(member.slot) || outside_grid || aux != u64::from(u32::MAX)
                    {
                        "unsupported_report"
                    } else if !next.pickups.hidden_cell(row, col) {
                        "unknown_hidden_cell"
                    } else if next
                        .terrain
                        .as_ref()
                        .and_then(|t| t.clearance(round, row, col))
                        .is_none()
                    {
                        "no_current_committed_clearance"
                    } else if next.pickups.reveal(round, row, col) {
                        "revealed_current_hidden_cell"
                    } else {
                        "already_revealed"
                    }
                } else {
                    "inactive_round"
                });
            }
            228 => {
                if !r.rules.allow_f1e_dynamic_scripts {
                    return Err(err("f1e dynamic scripts disabled"));
                }
                let member = r.member(self.identity, self.connection)?;
                let payload = wire::space_change_tile350(body)?;
                if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(member.key)?;
                    dropped_after_abort = true;
                } else if next.phase == Phase::Idle {
                    next.observe_after_abort(member.key)?;
                    dropped_after_abort = true;
                } else if let Phase::Armed { round } = next.phase
                    && next.host == Some(member.key.identity)
                    && next.script_events < 2048
                {
                    next.script_events += 1;
                    let reply = packet(350, payload);
                    for peer in Runtime::transport_representatives(next.members.values()) {
                        let mut batch = Runtime::member_batch(
                            peer.key,
                            Some(round),
                            0,
                            vec![("space350".into(), reply.clone())],
                        );
                        batch.subject = Some(member.key);
                        effects.push((peer.key.identity, batch));
                    }
                }
            }
            148 => {
                if !r.rules.allow_f1e_dynamic_scripts && !r.model.enable_f2_special_mode_authority()
                {
                    return Err(err("f1e dynamic scripts disabled"));
                }
                let member = r.member(self.identity, self.connection)?;
                let report = wire::sprinkler148(body)?;
                if matches!(next.phase, Phase::Ending { .. }) {
                    next.observe_closed(member.key)?;
                    dropped_after_abort = true;
                } else if next.phase == Phase::Idle {
                    next.observe_after_abort(member.key)?;
                    dropped_after_abort = true;
                } else if let Phase::Armed { round } = next.phase
                    && next.host == Some(member.key.identity)
                    && next.script_events.saturating_add(report.cells.len()) <= 2048
                {
                    let mut spawns = Vec::with_capacity(report.cells.len());
                    let mut blasts = Vec::with_capacity(report.cells.len());
                    for (row, col) in report.cells {
                        let id = next.bombs.allocate_script_id(round)?;
                        next.script_events += 1;
                        let spawn = packet(
                            159,
                            wire::sprinkler_spawn159(
                                report.script_source,
                                u32::from(report.x),
                                u32::from(report.y),
                                row,
                                col,
                                report.power,
                                report.damage,
                                id,
                            )?,
                        );
                        let blast = packet(158, bombs::explode158(id)?);
                        spawns.push(("sprinkler159".into(), spawn));
                        blasts.push(("sprinkler158".into(), blast));
                    }
                    for peer in Runtime::transport_representatives(next.members.values()) {
                        let mut immediate =
                            Runtime::member_batch(peer.key, Some(round), 0, spawns.clone());
                        immediate.subject = Some(member.key);
                        effects.push((peer.key.identity, immediate));
                        let mut due =
                            Runtime::member_batch(peer.key, Some(round), 2200, blasts.clone());
                        due.guard = Guard::ScriptBomb {
                            member: peer.key,
                            round,
                        };
                        due.subject = Some(member.key);
                        effects.push((peer.key.identity, due));
                    }
                }
            }
            124 => {
                let member = r.member(self.identity, self.connection)?;
                let request = pickups::Request::parse(body)?;
                let grid = next
                    .terrain
                    .as_ref()
                    .map_or(crate::terrain::STANDARD_SIZE, |t| t.grid_size());
                if !request.within_grid(grid) {
                    return Err(err("pickup124 outside current grid"));
                }
                let needle = r.rules.life_actions.needle() && request.kind() == 145;
                let extended = pickups::f1b_pickup_amount(request.kind())
                    .or_else(|| pickups::f1b_aux_pickup_amount(request.kind()))
                    .or_else(|| pickups::f1b_remote_sensor_pickup_amount(request.kind()))
                    .or_else(|| pickups::f1b_remote_drill_pickup_amount(request.kind()));
                let allowed = r.rules.item_policy.allows(request.kind());
                if !needle
                    && !allowed
                    && (extended.is_some() || r.managed_round.is_some() || next.capacity() != 2)
                {
                    return Err(err("pickup outside measured profile"));
                }
                let decision = if next.members[&self.identity].life.blocked_pickup() {
                    request.decision("report_ineligible")
                } else if let Phase::Armed { round } = next.phase {
                    next.pickups.claim(round, member.slot, &request)
                } else {
                    request.decision("inactive_round")
                };
                if decision.accepted {
                    if allowed && pickups::is_any_vehicle_kind(request.kind()) {
                        next.pickups.mount_vehicle(member.key, request.kind());
                    } else if let Some(amount) = extended {
                        next.pickups.credit(member.key, &request, amount);
                    } else if allowed {
                        let member = next
                            .members
                            .get_mut(&self.identity)
                            .expect("current source");
                        let stats = member
                            .item_stats
                            .as_mut()
                            .ok_or_else(|| err("missing current item stats"))?;
                        if request.kind() == 4 {
                            member.punch = true;
                        } else if request.kind() == 3 {
                            member.shoe = true;
                        } else {
                            stats.basic_pickup(request.kind())?;
                        }
                        next.bomb_capacity[usize::from(member.slot)] = stats.capacity;
                        if matches!(request.kind(), 0 | 1 | 2 | 5)
                            && let Phase::Armed { round } = next.phase
                        {
                            character_stats.push(CharacterStatsObservation {
                                round,
                                slot: member.slot,
                                character: member
                                    .character
                                    .ok_or_else(|| err("missing chosen character"))?,
                                stats: *stats,
                            });
                        }
                    } else if request.kind() == 0 {
                        let slot = usize::from(member.slot);
                        let maximum = [10, 7][slot];
                        next.bomb_capacity[slot] = (next.bomb_capacity[slot] + 1).min(maximum);
                    }
                    let Phase::Armed { round } = next.phase else {
                        unreachable!("accepted only in armed round")
                    };
                    let credit_digest = crate::sha256_hex(body);
                    if needle {
                        let targets: Vec<_> = next.members.values().map(|m| m.key).collect();
                        let solo = next.solo_round();
                        next.members
                            .get_mut(&self.identity)
                            .expect("current source")
                            .life
                            .stage_needle_credit_for_round(credit_digest.clone(), &targets, solo)?;
                    }
                    let reply = packet(165, request.confirmation()?);
                    for peer in next.members.values() {
                        let mut batch = Runtime::member_batch(
                            peer.key,
                            Some(round),
                            0,
                            vec![("floor165".into(), reply.clone())],
                        );
                        batch.subject = Some(member.key);
                        if needle {
                            batch.needle_credit_complete =
                                Some((member.key, round, credit_digest.clone(), peer.key));
                        }

                        effects.push((peer.key.identity, batch));
                    }
                }
                pickup = Some(decision);
            }
            126 => {
                let m = r.member(self.identity, self.connection)?;
                if !r.rules.item_policy.f1b_aux() {
                    return Err(err("unsupported trigger126 without F1-b aux policy"));
                }
                let trig = wire::trigger_item126(body)?;
                if trig.slot == m.slot
                    && let Phase::Armed { round } = next.phase
                {
                    let result = next.pickups.trigger_cell(round, trig.row, trig.col);
                    let reply = packet(
                        168,
                        wire::trigger_item168(
                            result,
                            trig.world_index,
                            m.slot,
                            trig.row,
                            trig.col,
                        )?,
                    );
                    for recipient in next.members.values() {
                        let mut batch = Runtime::member_batch(
                            recipient.key,
                            Some(round),
                            0,
                            vec![("trigger-item168".into(), reply.clone())],
                        );
                        batch.subject = Some(m.key);
                        effects.push((recipient.key.identity, batch));
                    }
                }
            }
            138 => {
                let m = r.member(self.identity, self.connection)?;
                if !r.rules.item_policy.f1b_aux() {
                    return Err(err("unsupported dart138 without F1-b aux policy"));
                }
                let dart = wire::dart138(body)?;
                if let Phase::Armed { round } = next.phase
                    && !next.members[&self.identity].life.blocked_pickup()
                    && next
                        .pickups
                        .take_action_charge(round, m.key, wire::DART_KIND)
                {
                    let reply = packet(172, wire::dart172(dart)?);
                    for peer in next.members.values().filter(|peer| peer.key != m.key) {
                        let mut batch = Runtime::member_batch(
                            peer.key,
                            Some(round),
                            0,
                            vec![("dart172".into(), reply.clone())],
                        );
                        batch.subject = Some(m.key);
                        effects.push((peer.key.identity, batch));
                    }
                }
            }
            139 => {
                let m = r.member(self.identity, self.connection)?;
                if !r.rules.item_policy.f1b_aux() {
                    return Err(err("unsupported place139 without F1-b aux policy"));
                }
                let place = wire::place_item139(body)?;
                if place.slot == m.slot
                    && let Phase::Armed { round } = next.phase
                    && !next.members[&self.identity].life.blocked_pickup()
                    && let Some(kind) =
                        next.pickups
                            .take_group11_charge(round, m.key, place.selector())
                {
                    if next
                        .pickups
                        .place_cell(round, place.row, place.col, place.kind_flags)
                        .is_ok()
                    {
                        let reply = packet(
                            173,
                            wire::place_item173(place.kind_flags, place.row, place.col)?,
                        );
                        for peer in next.members.values().filter(|peer| peer.key != m.key) {
                            let mut batch = Runtime::member_batch(
                                peer.key,
                                Some(round),
                                0,
                                vec![("place-item173".into(), reply.clone())],
                            );
                            batch.subject = Some(m.key);
                            effects.push((peer.key.identity, batch));
                        }
                    } else {
                        next.pickups.refund_action_charge(m.key, kind);
                    }
                }
            }
            127 => {
                let m = r.member(self.identity, self.connection)?;
                if !(1..=4096).contains(&body.len()) {
                    return Err(err("report observation size"));
                }
                let subtype = read_uint(&body[..1], Width::U8).map_err(io::Error::other)? as u8;
                if next.hidden_catch.is_some() {
                    r.publish(next, effects)?;
                    return Ok(Observation::default());
                }
                if r.rules.item_policy.f1d_vehicles() && subtype == wire::VEHICLE_DISMOUNT_SUBTYPE {
                    let report = wire::vehicle_dismount127(body)?;
                    // emu_choice: p97b also saw a dismount shortly after 175.
                    // Consume valid unmounted or closed-round reports without a reply.
                    let (reason, forward) = if report.slot != m.slot {
                        ("slot_mismatch", false)
                    } else if let Phase::Armed { round } = next.phase
                        && next.pickups.dismount_vehicle(m.key).is_some()
                    {
                        let reply =
                            packet(170, wire::vehicle_dismount170(m.slot, report.x, report.y)?);
                        for peer in next.members.values().filter(|peer| peer.key != m.key) {
                            let mut batch = Runtime::member_batch(
                                peer.key,
                                Some(round),
                                0,
                                vec![("vehicle-dismount170".into(), reply.clone())],
                            );
                            batch.subject = Some(m.key);
                            effects.push((peer.key.identity, batch));
                        }
                        ("accepted", !effects.is_empty())
                    } else {
                        ("accepted", false)
                    };
                    life = Some(crate::life::Decision {
                        accepted: reason == "accepted",
                        reason,
                        subtype,
                        slot: report.slot,
                        tick: report.tick,
                        forward,
                    });
                } else if r.rules.item_policy.f1b_aux() && subtype == wire::SPRING_SUBTYPE {
                    let report = wire::spring127(body)?;
                    let (reason, forward) = if report.slot != m.slot {
                        ("slot_mismatch", false)
                    } else if let Phase::Armed { round } = next.phase
                        && !next.members[&self.identity].life.blocked_pickup()
                        && next
                            .pickups
                            .take_action_charge(round, m.key, wire::SPRING_KIND)
                    {
                        let reply = packet(
                            170,
                            wire::spring170(
                                m.slot,
                                report.x,
                                report.y,
                                report.row,
                                report.col,
                                report.packed_step,
                            )?,
                        );
                        for peer in next.members.values().filter(|peer| peer.key != m.key) {
                            let mut batch = Runtime::member_batch(
                                peer.key,
                                Some(round),
                                0,
                                vec![("spring170".into(), reply.clone())],
                            );
                            batch.subject = Some(m.key);
                            effects.push((peer.key.identity, batch));
                        }
                        ("accepted", !effects.is_empty())
                    } else {
                        ("spring_ineligible", false)
                    };
                    life = Some(crate::life::Decision {
                        accepted: reason == "accepted",
                        reason,
                        subtype,
                        slot: report.slot,
                        tick: report.tick,
                        forward,
                    });
                } else if r.rules.item_policy.f1b_remote_drill() && subtype == wire::DRILL_SUBTYPE {
                    let report = wire::drill127(body)?;
                    let (reason, forward) = if report.slot != m.slot {
                        ("slot_mismatch", false)
                    } else if let Phase::Armed { round } = next.phase
                        && report.dir <= 3
                        && !next.members[&self.identity].life.blocked_pickup()
                        && next
                            .pickups
                            .has_action_charge(round, m.key, wire::DRILL_KIND)
                        && next
                            .terrain
                            .as_mut()
                            .is_some_and(|t| t.clear_box(round, report.row, report.col))
                    {
                        let _ = next
                            .pickups
                            .take_action_charge(round, m.key, wire::DRILL_KIND);
                        let reply = packet(170, wire::drill170(report)?);
                        for peer in next.members.values().filter(|peer| peer.key != m.key) {
                            let mut batch = Runtime::member_batch(
                                peer.key,
                                Some(round),
                                0,
                                vec![("drill170".into(), reply.clone())],
                            );
                            batch.subject = Some(m.key);
                            effects.push((peer.key.identity, batch));
                        }
                        ("accepted", !effects.is_empty())
                    } else {
                        ("drill_ineligible", false)
                    };
                    life = Some(crate::life::Decision {
                        accepted: reason == "accepted",
                        reason,
                        subtype,
                        slot: report.slot,
                        tick: report.tick,
                        forward,
                    });
                } else if r.rules.item_policy.f1b_aux() && subtype == wire::SHIELD_SUBTYPE {
                    let report = wire::shield127(body)?;
                    // Shield floor exists only under remote-sensor; it then needs a charge.
                    let uncharged = !r.rules.item_policy.f1b_remote_sensor();
                    let (reason, forward) = if report.slot != m.slot {
                        ("slot_mismatch", false)
                    } else if let Phase::Armed { round } = next.phase
                        && !next.members[&self.identity].life.blocked_pickup()
                        && (uncharged
                            || next
                                .pickups
                                .take_action_charge(round, m.key, wire::SHIELD_KIND))
                    {
                        let reply = packet(170, wire::shield170(m.slot, report.x, report.y)?);
                        for peer in next.members.values().filter(|peer| peer.key != m.key) {
                            let mut batch = Runtime::member_batch(
                                peer.key,
                                Some(round),
                                0,
                                vec![("shield170".into(), reply.clone())],
                            );
                            batch.subject = Some(m.key);
                            effects.push((peer.key.identity, batch));
                        }
                        ("accepted", !effects.is_empty())
                    } else {
                        ("shield_ineligible", false)
                    };
                    life = Some(crate::life::Decision {
                        accepted: reason == "accepted",
                        reason,
                        subtype,
                        slot: report.slot,
                        tick: report.tick,
                        forward,
                    });
                } else if subtype == 0
                    && let Some(item_kind) = r
                        .rules
                        .item_policy
                        .f1b_extended()
                        .then(|| wire::item_use127(body).ok().map(|u| u.kind))
                        .flatten()
                        .filter(|k| r.rules.item_policy.charges_item_use(*k))
                {
                    let report = crate::life::Report::parse(body)?;
                    let reason = if let Phase::Armed { round } = next.phase {
                        let player = &mut next
                            .members
                            .get_mut(&self.identity)
                            .expect("current member")
                            .life;
                        if let Some(reason) = player.check_report(m.slot, &report) {
                            reason
                        } else if player.blocked_pickup() {
                            "scanner_actor_ineligible"
                        } else if let Err(reason) =
                            next.pickups
                                .consume_item(round, m.key, item_kind as u16, report.tick)
                        {
                            reason
                        } else {
                            player.record_report(&report);
                            "accepted"
                        }
                    } else {
                        "inactive_round"
                    };
                    life = Some(report.decision(reason, false));
                } else if next.phase == Phase::Idle {
                    next.observe_after_abort(m.key)?;
                    dropped_after_abort = true;
                } else if matches!(next.phase, Phase::Ending { .. }) {
                    // Closed-round transport observation only; no cursor, world or result mutation.
                    let repeated = if subtype == 19
                        && let Ok(report) = wire::report127(body)
                    {
                        next.observe_role_death_tail(m.key, report.slot)?
                    } else {
                        false
                    };
                    if !repeated {
                        next.observe_closed(m.key)?;
                    }
                    dropped_after_abort = true;
                } else if let Phase::Armed { round } = next.phase {
                    if r.rules.life.reports_enabled() {
                        // The wire parser validates the whole report and builds
                        // the peer's 170 layout before life or cursor mutation.
                        let report = crate::life::Report::parse(body)?;
                        let now = Instant::now();
                        let last_blast = next.last_blast;
                        let action_enabled = (matches!(report.subtype, 0 | 1)
                            && r.rules.life_actions.needle())
                            || (report.subtype == 18 && r.rules.life_actions.rescue());
                        let mut action_forward = None;
                        let decision = if action_enabled {
                            let action = crate::life_actions::Action::parse(&report, body)?;
                            let solo = next.solo_round();
                            if solo {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current source")
                                    .life
                                    .solo_needle_action(
                                        m.slot,
                                        &report,
                                        action,
                                        r.rules.life_actions,
                                    )
                            } else {
                                let eligible =
                                    if let crate::life_actions::Action::Rescue(aux, _) = &action {
                                        next.members.values().any(|peer| {
                                            peer.key != m.key
                                                && peer.slot == *aux
                                                && peer.team == m.team
                                                && !peer.life.blocked_pickup()
                                        })
                                    } else {
                                        false
                                    };
                                let targets: Vec<_> = next
                                    .members
                                    .values()
                                    .filter(|p| p.key != m.key)
                                    .map(|p| p.key)
                                    .collect();
                                let (decision, forward) = next
                                    .members
                                    .get_mut(&self.identity)
                                    .expect("current source")
                                    .life
                                    .action(
                                        m.slot,
                                        &report,
                                        action,
                                        r.rules.life_actions,
                                        eligible,
                                        &targets,
                                    );
                                action_forward = forward;
                                decision
                            }
                        } else {
                            if r.rules.life_enabled() && !matches!(report.subtype, 17 | 19 | 21) {
                                report.decision("unsupported_four_report_subtype", false)
                            } else if r.rules.life_enabled()
                                && next.members[&self.identity].life.death.is_some()
                            {
                                report.decision("report_after_accepted_death", false)
                            } else {
                                let allow_direct_death = r.rules.allow_f1e_dynamic_scripts
                                    || next.coop_single_team_round_active();
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current member")
                                    .life
                                    .apply_with_direct_death(
                                        m.slot,
                                        &report,
                                        now,
                                        last_blast,
                                        allow_direct_death,
                                    )
                            }
                        };
                        if decision.forward {
                            let recipients: Vec<_> = next
                                .members
                                .values()
                                .filter(|p| p.key != m.key)
                                .map(|p| p.key)
                                .collect();
                            if recipients.len() + 1 != next.round_size() {
                                return Err(err("incomplete life recipient roster"));
                            }
                            if recipients.is_empty() {
                                if report.subtype == 21 && action_forward.is_none() {
                                    next.members
                                        .get_mut(&self.identity)
                                        .expect("current source")
                                        .life
                                        .complete_solo_forward21(&report.digest)?;
                                }
                            } else if action_forward.is_some() {
                                // Action owns its distinct completion barrier in Player.
                            } else if report.subtype == 21 {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current source")
                                    .life
                                    .forward21_targets(&report.digest, &recipients)?;
                            } else {
                                next.members
                                    .get_mut(&self.identity)
                                    .expect("current source")
                                    .life
                                    .forward_report_targets(&report.digest, &recipients)?;
                            }
                            for recipient in recipients {
                                let mut batch = Runtime::member_batch(
                                    recipient,
                                    Some(round),
                                    0,
                                    vec![(
                                        format!("life170-{}", report.subtype),
                                        packet(
                                            170,
                                            action_forward
                                                .clone()
                                                .or_else(|| report.forward.clone())
                                                .ok_or_else(|| {
                                                    err("missing validated life170 body")
                                                })?,
                                        ),
                                    )],
                                );
                                batch.subject = Some(m.key);
                                batch.guard = Guard::Life {
                                    recipient,
                                    source: m.key,
                                    round,
                                    clear21: (report.subtype == 21)
                                        .then(|| (report.digest.clone(), now)),
                                };
                                if action_forward.is_some() {
                                    batch.action_complete =
                                        Some((m.key, round, report.digest.clone(), recipient));
                                } else {
                                    batch.life_complete =
                                        Some((m.key, round, report.digest.clone(), recipient));
                                }
                                effects.push((recipient.identity, batch));
                            }
                        }
                        life = Some(decision);
                        if next.members[&self.identity].life.death.is_some()
                            && let Some(winner) = next.winner_on_captain_death(m.slot)
                        {
                            let roster = next
                                .participants
                                .values()
                                .map(|p| (p.member.slot, p.member.team))
                                .collect::<Vec<_>>();
                            let rank = packet(175, wire::rank175_players(&roster, winner)?);
                            let returning =
                                packet(180, crate::four_results::return_body(r.selector as u8)?);
                            next.end(round)?;
                            effects.extend(r.outcome_batches(&next, round, rank, returning)?);
                            r.publish_outcome(
                                next,
                                effects,
                                Some(crate::four_results::Outcome::Team(winner)),
                            )?;
                            return Ok(Observation {
                                life,
                                ..Observation::default()
                            });
                        }
                    }
                } else {
                    return Err(err("report observation phase"));
                }
            }
            _ => return Err(err("unsupported room request")),
        }
        for &key in &remove_requested {
            r.journal_departed(key, crate::accounts::MatchExit::Left);
        }
        if let Err(error) = r.publish(next, effects) {
            if let Some(owner) = &mut r.authenticated {
                owner.invalidate();
            }
            return Err(error);
        }
        let mut selected_map_info = None;
        if let Some((chosen, revision)) = map_choice {
            let waiting_mode = r.model.waiting.mode;
            r.model.clear_custom_map_solo_start(waiting_mode);
            r.selected_map = chosen;
            r.map_revision = revision;
            let (floor, map_info) = {
                let choice = &r.maps.as_ref().expect("catalog").choices[chosen];
                let info = choice
                    .bodies
                    .get(&Template::Start121)
                    .and_then(|start_body| wire::start121_map_context(start_body).ok())
                    .map(|ctx| (choice.code, String::from_utf8_lossy(&ctx.name).into_owned()));
                (choice.floor.clone(), info)
            };
            r.floor_catalog = floor;
            selected_map_info = map_info;
        }
        for key in new_keys {
            r.last_visits.insert(key.identity, key.visit);
        }
        if let Some(key) = requested {
            r.requested.insert(key);
        }
        for &key in &remove_requested {
            r.requested.remove(&key);
            r.ports.remove(&key);
        }
        if let Some(((title, selector), listing)) = room_choice {
            r.bodies.insert(Template::Listing91, listing);
            r.title = title;
            r.selector = selector;
        }
        if listing_changed && let Some(changes) = &r.model.waiting.listing_changes {
            changes.send_modify(|value| *value = value.wrapping_add(1));
        }
        for pair in roster_pairs {
            r.rostered.insert(pair);
        }
        for &key in &remove_requested {
            r.rostered
                .retain(|(recipient, subject)| *recipient != key && *subject != key);
        }
        for (key, port) in loaded_endpoints {
            r.ports.insert(key, port);
        }
        Ok(Observation {
            start_rejection: None,
            map_rejection: None,
            admission_rejection: None,
            dropped_after_abort,
            character_rejection,
            character_stats,
            pickup,
            bomb,
            terrain_notice,
            life,
            f3_monhost,
            hc_lucci_reward: 0,
            selected_map_info,
        })
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        if let Ok(mut r) = self.shared.lock() {
            r.detach(self.identity, self.connection);
        }
    }
}

#[cfg(test)]
fn synthetic_players(packets: &HashMap<String, Reply>) -> HashMap<PlayerId, Reply> {
    packets
        .values()
        .filter(|packet| packet.opcode == 106)
        .map(|packet| {
            (
                read_uint(&packet.payload[1..5], Width::U32).unwrap() as PlayerId,
                packet.clone(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coop_single_team_start_requires_a_player_round_profile() {
        let prototype = registry_foundation_tests::empty(0x63);
        prototype
            .lock()
            .unwrap()
            .model
            .set_allow_coop_single_team_start(true);
        let key = crate::room_registry::RoomKey {
            session: 1,
            id: crate::room_registry::RoomId(1),
            generation: 1,
        };
        let error = fork(
            &prototype,
            key,
            Arc::new(crate::round_epochs::RoundEpochs::default()),
            None,
            false,
            None,
        )
        .err()
        .expect("single-team opt-in must fail closed without player_round");
        assert_eq!(
            error.to_string(),
            "allow_coop_single_team_start requires player_round"
        );
    }

    #[test]
    fn f3_spawn_config_defaults_off_and_requires_a_player_round_profile() {
        let cfg: Config =
            serde_json::from_value(serde_json::json!({"title": "Probe", "packets": {}})).unwrap();
        assert!(!cfg.emit_f3_spawn_203_204);
        let cfg: Config = serde_json::from_value(serde_json::json!({
            "title": "Probe",
            "packets": {},
            "emit_f3_spawn_203_204": true,
        }))
        .unwrap();
        let error = load(&cfg, &HashMap::new(), false).err().unwrap();
        assert_eq!(
            error.to_string(),
            "emit_f3_spawn_203_204 requires allow_coop_single_team_start",
        );

        let prototype = registry_foundation_tests::empty(0x63);
        {
            let mut runtime = prototype.lock().unwrap();
            runtime.model.set_allow_coop_single_team_start(true);
            runtime.model.set_emit_f3_spawn_203_204(true);
        }
        let key = crate::room_registry::RoomKey {
            session: 1,
            id: crate::room_registry::RoomId(1),
            generation: 1,
        };
        let error = fork(
            &prototype,
            key,
            Arc::new(crate::round_epochs::RoundEpochs::default()),
            None,
            false,
            None,
        )
        .err()
        .unwrap();
        assert_eq!(
            error.to_string(),
            "emit_f3_spawn_203_204 requires player_round",
        );
    }

    #[test]
    fn f3_round_armed_batch_keeps_spawn_and_monhost_emissions_independent() {
        let mut raw = [0u8; 28];
        raw[0..2].copy_from_slice(&4_i16.to_le_bytes());
        raw[2..4].copy_from_slice(&4_i16.to_le_bytes());
        raw[20..24].copy_from_slice(&201_u32.to_le_bytes());
        let expected_spawn = wire::f3_monaction::SpawnMonsterCandidate::new(0, 1, 0, 4, raw)
            .encode()
            .unwrap();
        let expected_delegation = wire::f3_monaction::MonActionDelegationCandidate::new(204, 1, 0)
            .unwrap()
            .encode()
            .unwrap();

        for (spawn, monhost, expected_opcodes) in [
            (false, false, &[153][..]),
            (false, true, &[153, 132]),
            (true, false, &[153, 203, 204]),
            (true, true, &[153, 203, 204, 132]),
        ] {
            let shared = registry_foundation_tests::empty(0x63);
            {
                let mut runtime = shared.lock().unwrap();
                runtime.model.set_player_round();
                runtime.model.set_allow_coop_single_team_start(true);
                runtime.model.set_emit_f3_spawn_203_204(spawn);
                runtime.model.set_emit_f3_monhost_132(monhost);
                runtime.bodies.extend([
                    (Template::Go197, vec![0; 14]),
                    (Template::Play196, vec![0; 7]),
                    (Template::Peer153, vec![0; 35]),
                ]);
            }
            let peer = Some(std::net::Ipv4Addr::LOCALHOST);
            let mut host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
            let mut guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
            {
                let mut r = shared.lock().unwrap();
                let a = r.model.enter(1, 11, true).unwrap();
                let b = r.model.enter(2, 22, false).unwrap();
                r.model.setup(a).unwrap();
                r.model.setup(b).unwrap();
                r.model.ready(b).unwrap();
                r.model.begin(a).unwrap();
            }
            let mut loading = [0; 23];
            loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
            host.packet(99, &loading).unwrap();
            assert!(host.inbox.try_recv().is_err() && guest.inbox.try_recv().is_err());
            loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
            guest.packet(99, &loading).unwrap();

            for session in [&mut host, &mut guest] {
                for opcode in [197, 196] {
                    let batch = session.inbox.try_recv().unwrap();
                    assert_eq!(batch.packets[0].1.opcode, opcode);
                }
                let batch = session.inbox.try_recv().unwrap();
                assert!(
                    batch
                        .packets
                        .iter()
                        .map(|(_, reply)| reply.opcode)
                        .eq(expected_opcodes.iter().copied())
                );
                for (_, reply) in batch.packets {
                    let expected: &[u8] = match reply.opcode {
                        203 => &expected_spawn,
                        204 => &expected_delegation,
                        _ => continue,
                    };
                    let encoded = wire::encode(reply.opcode, &reply.payload, 31).unwrap();
                    let packet = decode(&encoded, 31).unwrap();
                    assert_eq!(packet.opcode, reply.opcode);
                    assert_eq!(packet.payload, expected);
                }
            }
            if spawn {
                for (index, opcode) in [132, 180, 203, 204, 205, 306].into_iter().enumerate() {
                    assert!(Session::handles(opcode));
                    let observation = guest.packet(opcode, &[0x5a]).unwrap();
                    assert_eq!(
                        observation.f3_monhost,
                        Some(F3MonhostObservation {
                            opcode,
                            payload_len: 1,
                            frame: index + 1,
                        }),
                    );
                }
                let excess = guest.packet(306, &[0; 4096]).unwrap();
                assert!(excess.f3_monhost.is_none() && guest.channel_current());
            } else {
                assert!(guest.packet(203, &[0x5a]).is_err());
                assert_eq!(
                    host.packet(132, &f3_monhost_132().unwrap().payload).is_ok(),
                    monhost
                );
            }
            shared.lock().unwrap().channels.clear();
        }
    }

    #[test]
    fn f3_spawn_selector_and_key_selects_minigolem_and_zzolman_per_map() {
        assert_eq!(
            f3_spawn_selector_and_key(Some((501, b"MonGolem01"))),
            (26, 1)
        );
        assert_eq!(
            f3_spawn_selector_and_key(Some((774, b"MonWarsBBR"))),
            (3, 1)
        );
        assert_eq!(
            f3_spawn_pos_and_boss_hp(Some((774, b"MonWarsBBR"))),
            ((6, 6), Some(crate::room::WARS_HP))
        );
        assert_eq!(
            f3_spawn_pos_and_boss_hp(Some((501, b"MonGolem01"))),
            ((4, 4), None)
        );
        assert_eq!(
            f3_spawn_selector_and_key(Some((910, b"PopcadeB01"))),
            (33, 201)
        );
        assert_eq!(
            f3_spawn_selector_and_key(Some((1146, b"Zzolman01"))),
            (33, 201)
        );
        assert_eq!(f3_spawn_selector_and_key(None), (4, 201));
        assert_eq!(f3_spawn_pos_and_boss_hp(None), ((4, 4), None));

        for (selector, key, pos_x, pos_y) in
            [(26, 1_u32, 4, 4), (3, 1_u32, 6, 6), (33, 201_u32, 4, 4)]
        {
            let [spawn_reply, delegation_reply] =
                f3_spawn_203_204_at(selector, key, pos_x, pos_y).unwrap();
            assert_eq!(spawn_reply.opcode, 203);
            assert_eq!(delegation_reply.opcode, 204);
            let decoded =
                wire::f3_monaction::SpawnMonsterCandidate::decode(&spawn_reply.payload).unwrap();
            assert_eq!(decoded.class_selector, selector);
            assert_eq!(decoded.basic_mon_position_override(), Some((pos_x, pos_y)));
            assert_eq!(decoded.raw[20..24], key.to_le_bytes());
        }
    }

    #[test]
    fn f3_spawn_relays_valid_host_132_to_guest_without_echoing_host() {
        let hex_bytes = |hex: &str| -> Vec<u8> {
            (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect()
        };
        let shared = registry_foundation_tests::empty(0x63);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.model.set_player_round();
            runtime.model.set_allow_coop_single_team_start(true);
            runtime.model.set_emit_f3_spawn_203_204(true);
            runtime.bodies.extend([
                (Template::Go197, vec![0; 14]),
                (Template::Play196, vec![0; 7]),
                (Template::Peer153, vec![0; 35]),
            ]);
        }
        let peer = Some(std::net::Ipv4Addr::LOCALHOST);
        let mut host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
        let mut guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
        {
            let mut r = shared.lock().unwrap();
            let a = r.model.enter(1, 11, true).unwrap();
            let b = r.model.enter(2, 22, false).unwrap();
            r.model.setup(a).unwrap();
            r.model.setup(b).unwrap();
            r.model.ready(b).unwrap();
            r.model.begin(a).unwrap();
        }
        let mut loading = [0; 23];
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
        host.packet(99, &loading).unwrap();
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
        guest.packet(99, &loading).unwrap();
        for session in [&mut host, &mut guest] {
            for _ in 0..3 {
                session.inbox.try_recv().unwrap();
            }
        }

        let kind0 = hex_bytes("96ca62aca568a569a57af1a43cf8fbaf3ffaf3ae62a5fabf32f3951d6b");
        let kind1 = hex_bytes("96ca62aca568a56853");
        for expected in [&kind0, &kind1] {
            let obs = host.packet(132, expected).unwrap();
            assert!(obs.f3_monhost.is_some());
            assert!(host.inbox.try_recv().is_err());
            let batch = guest.inbox.try_recv().unwrap();
            assert_eq!(batch.packets.len(), 1);
            assert_eq!(batch.packets[0].1.opcode, 132);
            assert_eq!(batch.packets[0].1.payload, *expected);
        }
        shared.lock().unwrap().channels.clear();
    }

    #[test]
    fn f3_spawn_accepts_live_r11_report122_without_bomb_cancellation() {
        let report122: Vec<u8> = "6935ac6aa565a56896ca5391a596ca5395"
            .as_bytes()
            .chunks(2)
            .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
            .collect();
        let make_room = |emit_spawn: bool| {
            let shared = registry_foundation_tests::empty(0x64);
            {
                let mut runtime = shared.lock().unwrap();
                runtime.model.set_player_round();
                runtime.model.set_allow_coop_single_team_start(true);
                runtime.model.set_emit_f3_spawn_203_204(emit_spawn);
                runtime.bodies.extend([
                    (Template::Go197, vec![0; 14]),
                    (Template::Play196, vec![0; 7]),
                    (Template::Peer153, vec![0; 35]),
                ]);
            }
            let peer = Some(std::net::Ipv4Addr::LOCALHOST);
            let host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
            let guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
            {
                let mut r = shared.lock().unwrap();
                let a = r.model.enter(1, 11, true).unwrap();
                let b = r.model.enter(2, 22, false).unwrap();
                r.model.setup(a).unwrap();
                r.model.setup(b).unwrap();
                r.model.ready(b).unwrap();
                r.model.begin(a).unwrap();
            }
            let mut loading = [0; 23];
            loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
            host.packet(99, &loading).unwrap();
            loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
            guest.packet(99, &loading).unwrap();
            (shared, host, guest)
        };

        let (shared_off, host_off, _guest_off) = make_room(false);
        let Err(err_off) = host_off.packet(122, &report122) else {
            panic!("expected 122 to fail when spawn probe is disabled");
        };
        assert_eq!(err_off.to_string(), "map report122 disabled");
        shared_off.lock().unwrap().channels.clear();

        let (shared_on, host_on, _guest_on) = make_room(true);
        assert!(host_on.packet(122, &report122).is_ok());
        shared_on.lock().unwrap().channels.clear();
    }

    #[test]
    fn coop_single_team_tick_stays_ok_after_death_and_departure() {
        use crate::life::Report;
        let shared = registry_foundation_tests::empty(0x65);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.rules.result = ResultPolicy::Players;
            runtime.model.set_player_round();
            runtime.model.set_allow_coop_single_team_start(true);
            runtime.bodies.extend([
                (Template::Go197, vec![0; 14]),
                (Template::Play196, vec![0; 7]),
                (Template::Peer153, vec![0; 35]),
            ]);
        }
        let peer = Some(std::net::Ipv4Addr::LOCALHOST);
        let host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
        let guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
        let (a, b) = {
            let mut r = shared.lock().unwrap();
            let a = r.model.enter(1, 11, true).unwrap();
            let b = r.model.enter(2, 22, false).unwrap();
            r.model.setup(a).unwrap();
            r.model.setup(b).unwrap();
            r.model.ready(b).unwrap();
            r.model.begin(a).unwrap();
            (a, b)
        };
        let mut loading = [0; 23];
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
        host.packet(99, &loading).unwrap();
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
        guest.packet(99, &loading).unwrap();
        {
            let mut r = shared.lock().unwrap();
            let dead_at = Instant::now() - Duration::from_secs(10);
            for (subtype, tick, at) in [(17, 1, dead_at - Duration::from_secs(1)), (19, 2, dead_at)]
            {
                let report = Report {
                    subtype,
                    slot: 0,
                    tick,
                    digest: format!("{subtype}:{tick}"),
                    forward: None,
                };
                assert!(
                    r.model
                        .members
                        .get_mut(&a.identity)
                        .unwrap()
                        .life
                        .apply(0, &report, at, None)
                        .accepted
                );
            }
            r.model.depart_player(b, dead_at).unwrap();
            assert!(matches!(r.model.phase, Phase::Armed { .. }));
        }
        host.tick().unwrap();
        shared.lock().unwrap().channels.clear();
    }

    #[test]
    fn coop_single_team_all_dead_emits_rank175_and_return180() {
        use crate::life::Report;
        let shared = registry_foundation_tests::empty(0x66);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.rules.result = ResultPolicy::Players;
            runtime.model.set_player_round();
            runtime.model.set_allow_coop_single_team_start(true);
            runtime.bodies.extend([
                (Template::Go197, vec![0; 14]),
                (Template::Play196, vec![0; 7]),
                (Template::Peer153, vec![0; 35]),
            ]);
            for (slot, id) in [(0u8, 1u64), (1, 2)] {
                let mut payload = vec![0; 204];
                payload[1..5].copy_from_slice(&kr_wire::write_uint(id, Width::U32).unwrap());
                runtime
                    .players
                    .insert(slot as u32 + 1, packet(106, payload));
            }
        }
        let peer = Some(std::net::Ipv4Addr::LOCALHOST);
        let mut host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
        let mut guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
        let (a, b) = {
            let mut r = shared.lock().unwrap();
            let a = r.model.enter(1, 11, true).unwrap();
            let b = r.model.enter(2, 22, false).unwrap();
            r.model.setup(a).unwrap();
            r.model.setup(b).unwrap();
            r.model.ready(b).unwrap();
            r.model.begin(a).unwrap();
            (a, b)
        };
        let mut loading = [0; 23];
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
        host.packet(99, &loading).unwrap();
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
        guest.packet(99, &loading).unwrap();
        // Drain loading batches before testing co-op death outcomes.
        while host.inbox.try_recv().is_ok() {}
        while guest.inbox.try_recv().is_ok() {}
        {
            let mut r = shared.lock().unwrap();
            let dead_at = Instant::now() - Duration::from_secs(10);
            for (subtype, tick, at) in [(17, 1, dead_at - Duration::from_secs(1)), (19, 2, dead_at)]
            {
                let report = Report {
                    subtype,
                    slot: 0,
                    tick,
                    digest: format!("a:{subtype}:{tick}"),
                    forward: None,
                };
                assert!(
                    r.model
                        .members
                        .get_mut(&a.identity)
                        .unwrap()
                        .life
                        .apply(0, &report, at, None)
                        .accepted
                );
            }
        }
        // Only one co-op player dead: round stays armed and emits no 175.
        host.tick().unwrap();
        assert!(matches!(
            shared.lock().unwrap().model.phase,
            Phase::Armed { .. }
        ));
        assert!(host.inbox.try_recv().is_err());
        assert!(guest.inbox.try_recv().is_err());

        // Kill the second co-op player as well: tick must emit 175 + 180 + 110.
        {
            let mut r = shared.lock().unwrap();
            let dead_at = Instant::now() - Duration::from_secs(10);
            for (subtype, tick, at) in [(17, 3, dead_at - Duration::from_secs(1)), (19, 4, dead_at)]
            {
                let report = Report {
                    subtype,
                    slot: 1,
                    tick,
                    digest: format!("b:{subtype}:{tick}"),
                    forward: None,
                };
                assert!(
                    r.model
                        .members
                        .get_mut(&b.identity)
                        .unwrap()
                        .life
                        .apply(1, &report, at, None)
                        .accepted
                );
            }
        }
        host.tick().unwrap();
        assert!(matches!(
            shared.lock().unwrap().model.phase,
            Phase::Ending { .. }
        ));
        let mut ops = Vec::new();
        while let Ok(batch) = host.inbox.try_recv() {
            ops.extend(batch.packets.iter().map(|(_, p)| p.opcode));
        }
        assert!(ops.contains(&175), "expected 175 in {ops:?}");
        assert!(ops.contains(&180), "expected 180 in {ops:?}");
        assert!(ops.contains(&110), "expected 110 in {ops:?}");
        shared.lock().unwrap().channels.clear();
    }

    #[test]
    fn coop_boss_kill_130_emits_remove205_rank175_victory_and_return180() {
        let shared = registry_foundation_tests::empty(0x68);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.rules.result = ResultPolicy::Players;
            runtime.model.set_player_round();
            runtime.model.set_allow_coop_single_team_start(true);
            runtime.model.set_emit_f3_spawn_203_204(true);
            runtime.bodies.extend([
                (Template::Go197, vec![0; 14]),
                (Template::Play196, vec![0; 7]),
                (Template::Peer153, vec![0; 35]),
            ]);
            for (slot, id) in [(0u8, 1u64), (1, 2)] {
                let mut payload = vec![0; 204];
                payload[1..5].copy_from_slice(&kr_wire::write_uint(id, Width::U32).unwrap());
                runtime
                    .players
                    .insert(slot as u32 + 1, packet(106, payload));
            }
        }
        let peer = Some(std::net::Ipv4Addr::LOCALHOST);
        let mut host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
        let mut guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
        {
            let mut r = shared.lock().unwrap();
            let a = r.model.enter(1, 11, true).unwrap();
            let b = r.model.enter(2, 22, false).unwrap();
            r.model.setup(a).unwrap();
            r.model.setup(b).unwrap();
            r.model.ready(b).unwrap();
            r.model.begin(a).unwrap();
        }
        let mut loading = [0; 23];
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
        host.packet(99, &loading).unwrap();
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
        guest.packet(99, &loading).unwrap();
        while host.inbox.try_recv().is_ok() {}
        while guest.inbox.try_recv().is_ok() {}

        // A live map accepts only the host's observed hit form. Exhausting
        // the diagnostic budget must not discard non-lethal hits.
        let hit = |id, state| {
            wire::f3_pve::MonStateReport129 {
                stage: 0,
                object_id: id,
                state_a: state,
                state_b: 0,
                tail: 0,
                tile_x: 7,
                tile_y: 5,
                owner_slot: 0,
            }
            .encode()
            .unwrap()
        };
        let original = shared.lock().unwrap().model.clone();
        {
            let mut r = shared.lock().unwrap();
            let delegates = map_monsters(&mut r.model, Some((774, b"MonWarsBBR")), 0)
                .unwrap()
                .unwrap();
            assert_eq!(delegates.len(), 1);
            let key = r.model.members[&1].key;
            r.model.observe_f3_spawn_frame(key, 4096).unwrap();
        }
        guest.packet(129, &hit(0, 1)).unwrap();
        host.packet(129, &hit(1, 1)).unwrap();
        host.packet(129, &hit(0, 0)).unwrap();
        assert!(host.inbox.try_recv().is_err());
        assert!(guest.inbox.try_recv().is_err());
        for hp in (1..10).rev() {
            host.packet(129, &hit(0, 1)).unwrap();
            assert_eq!(shared.lock().unwrap().model.f3_boss_hp(), Some(hp));
            for inbox in [&mut host.inbox, &mut guest.inbox] {
                let batch = inbox.try_recv().unwrap();
                assert_eq!(batch.packets.len(), 1);
                let reply = &batch.packets[0].1;
                assert_eq!(reply.opcode, 176);
                let body = &reply.payload;
                assert_eq!(read_uint(&body[..2], Width::U16).unwrap(), 14);
                assert_eq!(read_uint(&body[2..4], Width::U16).unwrap(), 0);
                assert_eq!(read_uint(&body[4..5], Width::U8).unwrap(), 2);
                assert_eq!(read_uint(&body[5..9], Width::U32).unwrap(), u64::from(hp));
                assert_eq!(read_uint(&body[9..13], Width::U32).unwrap(), 1);
                assert_eq!(read_uint(&body[13..], Width::U8).unwrap(), 0);
                assert!(inbox.try_recv().is_err());
            }
        }
        {
            use crate::four_results::{Outcome, outcome};
            let mut r = shared.lock().unwrap();
            let start = r.model.armed_at.unwrap();
            let deadline = start + Duration::from_secs(121);
            let before = deadline - Duration::from_millis(1);
            assert_eq!(outcome(&r.model, before), None);
            assert!(!r.model.monster_hit(0, deadline));
            assert_eq!(outcome(&r.model, deadline), Some(Outcome::CoopTimeout));
            assert!(r.model.monster_hit(0, before));
            assert_eq!(outcome(&r.model, deadline), None);
            assert_eq!(
                outcome(&r.model, deadline + Duration::from_secs(2)),
                Some(Outcome::CoopVictory)
            );
            r.model = original;
        }

        shared.lock().unwrap().model.set_f3_boss_hp(Some(6));
        let dmg130 = wire::f3_pve::MonDamageReport130::new(0, 0, 4, 0)
            .encode()
            .unwrap();
        let obs130 = host.packet(130, &dmg130).unwrap();
        assert!(obs130.f3_monhost.is_some());
        assert_eq!(shared.lock().unwrap().model.f3_boss_hp(), Some(5));
        assert!(host.inbox.try_recv().is_err());
        assert!(guest.inbox.try_recv().is_err());

        let hit129 = wire::f3_pve::MonStateReport129 {
            stage: 0,
            object_id: 0,
            state_a: 0,
            state_b: 0,
            tail: 0,
            tile_x: 6,
            tile_y: 6,
            owner_slot: 0,
        }
        .encode()
        .unwrap();
        for hit in 1..=4 {
            let obs = host.packet(129, &hit129).unwrap();
            assert!(obs.f3_monhost.is_some());
            assert_eq!(shared.lock().unwrap().model.f3_boss_hp(), Some(5 - hit));
            assert!(host.inbox.try_recv().is_err());
            assert!(guest.inbox.try_recv().is_err());
        }
        host.packet(129, &hit129).unwrap();
        {
            let r = shared.lock().unwrap();
            assert_eq!(r.model.f3_boss_hp(), Some(0));
            assert!(r.model.coop_victory.is_some());
        }
        let mut host_ops = Vec::new();
        while let Ok(batch) = host.inbox.try_recv() {
            host_ops.extend(batch.packets);
        }
        let mut guest_ops = Vec::new();
        while let Ok(batch) = guest.inbox.try_recv() {
            guest_ops.extend(batch.packets);
        }
        let expected_205 = wire::f3_pve::RemoveSyncObject205::new(0, 0, 0)
            .encode()
            .unwrap();
        assert!(
            host_ops.iter().any(|(l, p)| l == "boss_defeat205"
                && p.opcode == 205
                && p.payload == expected_205)
        );
        assert!(
            guest_ops.iter().any(|(l, p)| l == "boss_defeat205"
                && p.opcode == 205
                && p.payload == expected_205)
        );

        // Within 2s grace, tick stays Armed without emitting 175.
        host.tick().unwrap();
        assert!(matches!(
            shared.lock().unwrap().model.phase,
            Phase::Armed { .. }
        ));
        assert!(host.inbox.try_recv().is_err());

        // After 2s grace, tick emits rank175_coop_victory_players (rank 1) + 180 + 110.
        shared.lock().unwrap().model.coop_victory = Some(Instant::now() - Duration::from_secs(3));
        host.tick().unwrap();
        assert!(matches!(
            shared.lock().unwrap().model.phase,
            Phase::Ending { .. }
        ));
        let expected_rank175 = wire::rank175_coop_victory_players(&[(0, 0), (1, 0)]).unwrap();
        let mut end_packets = Vec::new();
        while let Ok(batch) = host.inbox.try_recv() {
            end_packets.extend(batch.packets);
        }
        let rank175 = end_packets
            .iter()
            .find(|(_, p)| p.opcode == 175)
            .map(|(_, p)| p.payload.clone())
            .expect("expected S->C 175");
        assert_eq!(rank175, expected_rank175);
        assert!(end_packets.iter().any(|(_, p)| p.opcode == 180));
        assert!(end_packets.iter().any(|(_, p)| p.opcode == 110));
        shared.lock().unwrap().channels.clear();
    }

    #[test]
    fn coop_single_team_accepts_direct_monster_death_19_without_trap() {
        let shared = registry_foundation_tests::empty(0x67);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.rules.result = ResultPolicy::Players;
            runtime.rules.life = crate::rules::LifePolicy::TeamReports;
            runtime.rules.allow_f1e_dynamic_scripts = false;
            runtime.model.set_player_round();
            runtime.model.set_allow_coop_single_team_start(true);
            runtime.bodies.extend([
                (Template::Go197, vec![0; 14]),
                (Template::Play196, vec![0; 7]),
                (Template::Peer153, vec![0; 35]),
            ]);
        }
        let peer = Some(std::net::Ipv4Addr::LOCALHOST);
        let mut host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
        let mut guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
        {
            let mut r = shared.lock().unwrap();
            let a = r.model.enter(1, 11, true).unwrap();
            let b = r.model.enter(2, 22, false).unwrap();
            r.model.setup(a).unwrap();
            r.model.setup(b).unwrap();
            r.model.ready(b).unwrap();
            r.model.begin(a).unwrap();
        }
        let mut loading = [0; 23];
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
        host.packet(99, &loading).unwrap();
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
        guest.packet(99, &loading).unwrap();
        while host.inbox.try_recv().is_ok() {}
        while guest.inbox.try_recv().is_ok() {}

        // Build a direct monster-contact death (C->S 127 subtype=19, no prior trap=17).
        let mut body = Vec::new();
        for (val, width) in [
            (19u64, Width::U8),
            (0, Width::U8),
            (120, Width::U16),
            (159, Width::U16),
            (500, Width::U32),
            (0, Width::U32),
            (11, Width::U32),
        ] {
            body.extend(kr_wire::write_uint(val, width).unwrap());
        }
        let mut blob = vec![0u8; 11];
        blob[0] = 24;
        blob[1..5].copy_from_slice(&6u32.to_le_bytes());
        body.extend(kr_wire::kr00967::encode_bytes(&blob).unwrap());

        host.packet(127, &body).unwrap();
        assert!(
            shared.lock().unwrap().model.members[&1]
                .life
                .death
                .is_some()
        );
        let mut guest_ops = Vec::new();
        while let Ok(batch) = guest.inbox.try_recv() {
            guest_ops.extend(batch.packets.iter().map(|(_, p)| p.opcode));
        }
        assert!(
            guest_ops.contains(&170),
            "expected forwarded S->C 170 in {guest_ops:?}"
        );
        shared.lock().unwrap().channels.clear();
    }

    #[test]
    fn stage_clear_advances_with_visible_roster_stage2_play196_bomb_reset_and_death_175() {
        let shared = registry_foundation_tests::empty(0x69);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.rules.result = ResultPolicy::Players;
            runtime.rules.life = crate::rules::LifePolicy::TeamReports;
            runtime.model.set_player_round();
            runtime.model.set_allow_coop_single_team_start(true);
            runtime.model.set_emit_f3_spawn_203_204(true);
            runtime.f2_modes = Some(F2Modes {
                policy: None,
                installed: None,
                diagnostic_coop_room_mode: Some(14),
            });
            let empty_floor = wire::empty_floor582().unwrap();
            runtime.maps = Some(Arc::new(crate::map_profile::Catalog {
                choices: vec![
                    crate::map_profile::Choice {
                        code: 774,
                        index: 0,
                        spawn_count: 8,
                        spawns: Vec::new(),
                        bodies: HashMap::from([(Template::Floor582, empty_floor.clone())]),
                        floor: Default::default(),
                        terrain: None,
                        bomb_cancellation: None,
                    },
                    crate::map_profile::Choice {
                        code: 501,
                        index: 1,
                        spawn_count: 8,
                        spawns: Vec::new(),
                        bodies: HashMap::from([(Template::Floor582, empty_floor)]),
                        floor: Default::default(),
                        terrain: None,
                        bomb_cancellation: None,
                    },
                ],
            }));
            runtime.model.stage_maps = vec![
                crate::f3_stage_progression::StageClearMap {
                    map_code: 774,
                    boss_object_id: 0,
                    boss_hp: 2,
                },
                crate::f3_stage_progression::StageClearMap {
                    map_code: 501,
                    boss_object_id: 0,
                    boss_hp: 2,
                },
            ]
            .into();
            runtime.bodies.extend([
                (Template::Go197, vec![0; 14]),
                (
                    Template::Play196,
                    wire::f3_pve::stage_clear196(12345, 774).unwrap(),
                ),
                (Template::Peer153, vec![0; 35]),
            ]);
            for (slot, id) in [(0u8, 1u64), (1, 2)] {
                let mut payload = vec![0; 204];
                payload[1..5].copy_from_slice(&kr_wire::write_uint(id, Width::U32).unwrap());
                runtime
                    .players
                    .insert(slot as u32 + 1, packet(106, payload));
            }
        }
        let peer = Some(std::net::Ipv4Addr::LOCALHOST);
        let mut host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
        let mut guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
        let round = {
            let mut r = shared.lock().unwrap();
            let a = r.model.enter(1, 11, true).unwrap();
            let b = r.model.enter(2, 22, false).unwrap();
            r.model.setup(a).unwrap();
            r.model.setup(b).unwrap();
            r.model.choose(a, Some(7), None).unwrap();
            r.model.choose(b, Some(11), None).unwrap();
            r.model.ready(b).unwrap();
            let round = r.model.begin(a).unwrap();
            r.model.stage_clear = Some(StageClearRun {
                round,
                index: 0,
                pending: None,
            });
            round
        };
        let mut loading = [0; 23];
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
        host.packet(99, &loading).unwrap();
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
        guest.packet(99, &loading).unwrap();
        while host.inbox.try_recv().is_ok() {}
        while guest.inbox.try_recv().is_ok() {}

        let key = crate::room::wire_key(round).unwrap();
        let mut bomb_body = Vec::new();
        for (value, width) in [
            (u64::from(key), Width::U32),
            (0, Width::U8),
            (0, Width::U8),
            (0, Width::U32),
            (3, Width::U8),
            (3, Width::U8),
            (1, Width::U8),
            (0, Width::U8),
            (0, Width::U8),
            (0, Width::U8),
            (1, Width::U8),
            (1, Width::U32),
            (0, Width::U8),
        ] {
            bomb_body.extend(kr_wire::write_uint(value, width).unwrap());
        }
        assert!(host.packet(118, &bomb_body).unwrap().bomb.unwrap().accepted);
        // Simultaneous placement on the same cell: only the losing
        // client must discard its prediction. A replay of the winner's
        // accepted serial must never cancel the live object.
        shared.lock().unwrap().rules.c2_c3.utilities = true;
        let mut other = bomb_body.clone();
        other[5] = kr_wire::write_uint(1, Width::U8).unwrap()[0];
        other[6..10].copy_from_slice(&kr_wire::write_uint(42, Width::U32).unwrap());
        assert_eq!(
            guest.packet(118, &other).unwrap().bomb.unwrap().reason,
            "occupied_cell"
        );
        assert_eq!(
            host.packet(118, &bomb_body).unwrap().bomb.unwrap().reason,
            "duplicate_serial"
        );
        let mut outputs = [vec![], vec![]];
        for (index, session) in [&mut host, &mut guest].into_iter().enumerate() {
            while let Ok(batch) = session.inbox.try_recv() {
                for (_, reply) in &batch.packets {
                    outputs[index].push(reply.opcode);
                    if reply.opcode == 160 {
                        assert_eq!(reply.payload.len(), 8);
                        assert_eq!(
                            kr_wire::read_uint(&reply.payload[1..3], Width::U16).unwrap(),
                            1
                        );
                        assert_eq!(
                            kr_wire::read_uint(&reply.payload[3..7], Width::U32).unwrap(),
                            42
                        );
                    }
                }
                session.finish(&batch).unwrap();
            }
        }
        assert_eq!(outputs, [vec![159, 158], vec![159, 158, 160]]);

        // Defeat Stage 1 boss (boss_hp = 2) -> advance_stage_clear emits 600 + 196.
        let hit129 = wire::f3_pve::MonStateReport129 {
            stage: 0,
            object_id: 0,
            state_a: 0,
            state_b: 0,
            tail: 0,
            tile_x: 6,
            tile_y: 6,
            owner_slot: 0,
        }
        .encode()
        .unwrap();
        host.packet(129, &hit129).unwrap();
        host.packet(129, &hit129).unwrap();
        while host.inbox.try_recv().is_ok() {}
        while guest.inbox.try_recv().is_ok() {}
        shared.lock().unwrap().model.coop_victory = Some(Instant::now() - Duration::from_secs(3));
        host.tick().unwrap();

        let host_stage_batch = host.inbox.try_recv().unwrap();
        let guest_stage_batch = guest.inbox.try_recv().unwrap();
        let expected_600 = wire::f3_pve::stage_clear600(
            14,
            key,
            501,
            &[
                wire::f3_pve::StageClearRow {
                    slot: 0,
                    visibility: 0,
                    spawn: 0,
                    position: 7,
                    team: 0,
                    option_a: 0,
                    option_b: 0,
                    words: [u32::MAX, 0, 0],
                },
                wire::f3_pve::StageClearRow {
                    slot: 1,
                    visibility: 0,
                    spawn: 1,
                    position: 11,
                    team: 0,
                    option_a: 0,
                    option_b: 0,
                    words: [u32::MAX, 0, 0],
                },
            ],
        )
        .unwrap();
        assert_eq!(host_stage_batch.packets[0].1.opcode, 600);
        assert_eq!(host_stage_batch.packets[0].1.payload, expected_600);
        assert_eq!(host_stage_batch.packets[1].1.opcode, 196);
        assert_eq!(
            host_stage_batch.packets[1].1.payload,
            wire::f3_pve::stage_clear196(key, 501).unwrap()
        );

        host.finish(&host_stage_batch).unwrap();
        guest.finish(&guest_stage_batch).unwrap();
        let ack147 = kr_wire::write_uint(1, Width::U8).unwrap();
        host.packet(147, &ack147).unwrap();
        assert!(host.inbox.try_recv().is_err());
        guest.packet(147, &ack147).unwrap();

        let mut stage2_batches = Vec::new();
        while let Ok(batch) = host.inbox.try_recv() {
            stage2_batches.push(batch);
        }
        assert_eq!(stage2_batches.len(), 3);
        let due0 = stage2_batches[0].due;
        assert_eq!(
            stage2_batches[0]
                .packets
                .iter()
                .map(|(l, p)| (l.as_str(), p.opcode))
                .collect::<Vec<_>>(),
            vec![("stage-floor582", 582), ("stage-go197", 197)]
        );
        assert_eq!(
            stage2_batches[1]
                .packets
                .iter()
                .map(|(l, p)| (l.as_str(), p.opcode))
                .collect::<Vec<_>>(),
            vec![("stage-play196", 196), ("stage-clock198", 198)]
        );
        assert_eq!(
            stage2_batches[1].packets[0].1.payload,
            wire::f3_pve::stage_clear196(key, 501).unwrap()
        );
        assert_eq!(
            stage2_batches[1].packets[1].1.payload,
            wire::f3_pve::stage_clear198(0, 120_000, 30_000, 0).unwrap()
        );
        assert!(stage2_batches[1].due.duration_since(due0) >= Duration::from_millis(900));
        assert_eq!(stage2_batches[2].packets[0].1.opcode, 204);
        assert!(stage2_batches[2].due.duration_since(due0) >= Duration::from_millis(1900));
        while guest.inbox.try_recv().is_ok() {}

        // Stage 2 bomb serial 0 is accepted after reset_for_next_stage calls bombs.begin(round).
        assert!(host.packet(118, &bomb_body).unwrap().bomb.unwrap().accepted);
        while let Ok(batch) = host.inbox.try_recv() {
            host.finish(&batch).unwrap();
        }
        while let Ok(batch) = guest.inbox.try_recv() {
            guest.finish(&batch).unwrap();
        }

        // Both players report direct Stage 2 death -> 170, then 175 + 180 + 110 after grace.
        let make_death19 = |slot: u64| {
            let mut body = Vec::new();
            for (val, width) in [
                (19u64, Width::U8),
                (slot, Width::U8),
                (120, Width::U16),
                (159, Width::U16),
                (500, Width::U32),
                (0, Width::U32),
                (11, Width::U32),
            ] {
                body.extend(kr_wire::write_uint(val, width).unwrap());
            }
            let mut blob = vec![0u8; 11];
            blob[0] = 24;
            blob[1..5].copy_from_slice(&6u32.to_le_bytes());
            body.extend(kr_wire::kr00967::encode_bytes(&blob).unwrap());
            body
        };
        host.packet(127, &make_death19(0)).unwrap();
        guest.packet(127, &make_death19(1)).unwrap();
        while let Ok(batch) = host.inbox.try_recv() {
            host.finish(&batch).unwrap();
        }
        while let Ok(batch) = guest.inbox.try_recv() {
            guest.finish(&batch).unwrap();
        }
        {
            let mut r = shared.lock().unwrap();
            let old = Instant::now() - Duration::from_secs(10);
            r.model.last_blast = None;
            for member in r.model.members.values_mut() {
                member.life.death = Some(old);
            }
        }
        host.tick().unwrap();
        let mut end_ops = Vec::new();
        while let Ok(batch) = host.inbox.try_recv() {
            end_ops.extend(batch.packets.into_iter().map(|(_, p)| p.opcode));
        }
        assert!(end_ops.contains(&175), "expected S->C 175 in {end_ops:?}");
        assert!(end_ops.contains(&180), "expected S->C 180 in {end_ops:?}");
        assert!(end_ops.contains(&110), "expected S->C 110 in {end_ops:?}");
        shared.lock().unwrap().channels.clear();
    }

    #[test]
    fn outcome_queue_failure_is_atomic_and_old_refresh_cannot_open_new_round() {
        use crate::life::Report;
        use kr_wire::write_uint;
        let packet = |op, payload| Reply {
            header: [0; 37],
            opcode: op,
            payload,
        };
        let mut packets = HashMap::new();
        for (alias, id) in [("player_A", 1u64), ("player_B", 2)] {
            let mut payload = vec![0; 204];
            payload[1..5].copy_from_slice(&write_uint(id, Width::U32).unwrap());
            packets.insert(alias.into(), packet(106, payload));
        }
        for alias in ["rank", "rank_Awin", "rank_all_dead"] {
            packets.insert(alias.into(), packet(175, vec![0; 302]));
        }
        packets.insert(
            "return".into(),
            packet(180, write_uint(0, Width::U8).unwrap().repeat(3)),
        );
        let mut model = Room::default();
        let a = model.enter(1, 11, true).unwrap();
        let b = model.enter(2, 22, false).unwrap();
        model.setup(a).unwrap();
        model.setup(b).unwrap();
        model.ready(b).unwrap();
        let round = model.begin(a).unwrap();
        model.ack(a, round).unwrap();
        model.ack(b, round).unwrap();
        let dead_at = Instant::now() - Duration::from_secs(10);
        for (subtype, tick, now) in [(17, 1, dead_at - Duration::from_secs(1)), (19, 2, dead_at)] {
            let report = Report {
                subtype,
                slot: 0,
                tick,
                digest: format!("{subtype}:{tick}"),
                forward: None,
            };
            assert!(
                model
                    .members
                    .get_mut(&1)
                    .unwrap()
                    .life
                    .apply(0, &report, now, None)
                    .accepted
            );
        }
        let report = Report {
            subtype: 21,
            slot: 1,
            tick: 1,
            digest: "survivor".into(),
            forward: None,
        };
        model
            .members
            .get_mut(&2)
            .unwrap()
            .life
            .apply(1, &report, Instant::now(), None);
        let (ta, ra) = mpsc::channel(8);
        let (tb, mut rb) = mpsc::channel(2);
        let shared = Arc::new(Mutex::new(Runtime {
            f2_modes: None,
            maps: None,
            selected_map: 0,
            map_revision: 0,
            journal: None,
            match_items: None,
            public_key: None,
            managed_round: None,
            #[cfg(not(test))]
            allow_coop_single_team_start: false,
            #[cfg(not(test))]
            emit_f3_spawn_203_204: false,
            relay: None,
            authenticated: None,
            scope: Arc::new(()),
            model,
            players: synthetic_players(&packets),
            bodies: normalize_legacy(&packets),
            channels: HashMap::from([
                (
                    1,
                    Channel {
                        relay_authority: None,
                        endpoint: 0,
                        connection: 11,
                        sender: ta,
                    },
                ),
                (
                    2,
                    Channel {
                        relay_authority: None,
                        endpoint: 0,
                        connection: 22,
                        sender: tb,
                    },
                ),
            ]),
            last_visits: HashMap::new(),
            requested: HashSet::new(),
            rostered: HashSet::new(),
            title: b"RustRoom".to_vec(),
            selector: wire::RoomTeamSelector::Manner,
            ready: packet(241, vec![]),
            ips: HashMap::new(),
            ports: HashMap::new(),
            floor_catalog: pickups::Catalog::default(),
            rules: RoomRules::default(),
            abort: None,
        }));
        let mut session = Session {
            shared: shared.clone(),
            inbox: ra,
            identity: 1,
            connection: 11,
            last_table238_sent: std::sync::Mutex::new(None),
        };
        // Fixtures provide bytes, not authority to enable outcomes. Even with
        // a mature result and rank packets loaded, Disabled must stay Armed.
        session.tick().unwrap();
        assert_eq!(shared.lock().unwrap().model.phase, Phase::Armed { round });
        assert!(session.inbox.try_recv().is_err());
        assert!(rb.try_recv().is_err());
        shared.lock().unwrap().rules = RoomRules {
            result: ResultPolicy::Duel,
            departure: DeparturePolicy::Forfeit,
            life: rules::LifePolicy::DuelReports,
            ..RoomRules::default()
        };
        assert!(session.tick().is_err());
        assert_eq!(shared.lock().unwrap().model.phase, Phase::Armed { round });
        assert!(session.inbox.try_recv().is_err());
        assert!(rb.try_recv().is_err());
        // Replace only the failed test transport with enough capacity; the
        // same mature outcome must be deliverable once, without lost state.
        let (tb, rb) = mpsc::channel(8);
        shared.lock().unwrap().channels.insert(
            2,
            Channel {
                relay_authority: None,
                endpoint: 0,
                connection: 22,
                sender: tb,
            },
        );
        let mut other = Session {
            shared: shared.clone(),
            inbox: rb,
            identity: 2,
            connection: 22,
            last_table238_sent: std::sync::Mutex::new(None),
        };
        session.tick().unwrap();
        assert!(
            matches!(shared.lock().unwrap().model.phase,Phase::Ending{round:current,..}if current==round)
        );
        session.tick().unwrap();
        let mut a_batches = Vec::new();
        let mut b_batches = Vec::new();
        for _ in 0..3 {
            a_batches.push(session.inbox.try_recv().unwrap());
            b_batches.push(other.inbox.try_recv().unwrap());
        }
        assert!(session.inbox.try_recv().is_err());
        assert!(other.inbox.try_recv().is_err());
        assert_eq!(
            a_batches
                .iter()
                .map(|b| b.packets[0].1.opcode)
                .collect::<Vec<_>>(),
            [175, 180, 110]
        );
        assert_eq!(
            read_uint(&a_batches[1].packets[0].1.payload[1..2], Width::U8).unwrap(),
            1
        );
        assert!(session.valid(&a_batches[2]));
        session.finish(&a_batches[2]).unwrap();
        assert!(session.valid(&a_batches[2]));
        other.finish(&b_batches[2]).unwrap();
        assert_eq!(shared.lock().unwrap().model.phase, Phase::Idle);
        assert!(!session.valid(&a_batches[2]));
        {
            let mut r = shared.lock().unwrap();
            r.model.ready(b).unwrap();
            let next = r.model.begin(a).unwrap();
            assert_eq!(next, round + 1);
        }
        assert!(session.finish(&a_batches[2]).is_err());
        assert!(!session.valid(&a_batches[0]));
        // Test transport has no normal departure fixture. Avoid unrelated Drop
        // effects obscuring the original outcome assertions.
        shared.lock().unwrap().channels.clear();
    }
    #[test]
    fn recipient_queue_failure_publishes_neither_membership_nor_partial_batch() {
        let reply = Reply {
            header: [0; 37],
            opcode: 107,
            payload: vec![],
        };
        let (ta, mut ra) = mpsc::channel(2);
        let (tb, mut rb) = mpsc::channel(2);
        let mut runtime = Runtime {
            f2_modes: None,
            maps: None,
            selected_map: 0,
            map_revision: 0,
            journal: None,
            match_items: None,
            public_key: None,
            managed_round: None,
            #[cfg(not(test))]
            allow_coop_single_team_start: false,
            #[cfg(not(test))]
            emit_f3_spawn_203_204: false,
            relay: None,
            authenticated: None,
            scope: Arc::new(()),
            model: Room::default(),
            players: HashMap::new(),
            bodies: HashMap::new(),
            channels: HashMap::from([
                (
                    1,
                    Channel {
                        relay_authority: None,
                        endpoint: 0,
                        connection: 11,
                        sender: ta,
                    },
                ),
                (
                    2,
                    Channel {
                        relay_authority: None,
                        endpoint: 0,
                        connection: 22,
                        sender: tb.clone(),
                    },
                ),
            ]),
            last_visits: HashMap::new(),
            requested: HashSet::new(),
            rostered: HashSet::new(),
            title: b"RustRoom".to_vec(),
            selector: wire::RoomTeamSelector::Free,
            ready: reply.clone(),
            ips: HashMap::new(),
            ports: HashMap::new(),
            floor_catalog: pickups::Catalog::default(),
            rules: RoomRules::default(),
            abort: None,
        };
        let mut next = runtime.model.clone();
        let key = next.enter(1, 11, true).unwrap();
        let batch = || Runtime::member_batch(key, None, 0, vec![("test".into(), reply.clone())]);
        for _ in 0..2 {
            tb.try_send(batch())
                .unwrap_or_else(|_| panic!("fill bounded queue"));
        }
        assert!(
            runtime
                .publish(next.clone(), vec![(1, batch()), (2, batch())])
                .is_err()
        );
        assert!(runtime.model.members.is_empty());
        assert!(ra.try_recv().is_err());
        assert!(rb.try_recv().is_ok());
        assert!(rb.try_recv().is_ok());
        assert!(
            runtime
                .publish(next, vec![(1, batch()), (2, batch())])
                .is_ok()
        );
        assert!(runtime.model.current(key));
        assert!(ra.try_recv().is_ok());
        assert!(rb.try_recv().is_ok());

        // A successfully parsed claim must NOT be consumed when B's bounded
        // queue cannot be reserved. Retry then reaches BOTH recipients once.
        let mut active = runtime.model.clone();
        let peer = active.enter(2, 22, false).unwrap();
        active.setup(key).unwrap();
        active.setup(peer).unwrap();
        active.ready(peer).unwrap();
        let round = active.begin(key).unwrap();
        active.ack(key, round).unwrap();
        active.ack(peer, round).unwrap();
        active.pickups = pickups::Round::begin(round, &pickups::tests::catalog()).unwrap();
        runtime.model = active;
        runtime
            .bodies
            .insert(Template::Start121, reply.payload.clone());
        for _ in 0..2 {
            tb.try_send(Runtime::member_batch(peer, Some(round), 0, vec![]))
                .unwrap_or_else(|_| panic!("fill B"));
        }
        let shared = Arc::new(Mutex::new(runtime));
        let session = Session {
            shared: shared.clone(),
            inbox: ra,
            identity: 1,
            connection: 11,
            last_table238_sent: std::sync::Mutex::new(None),
        };
        let mut body = Vec::new();
        for (value, width) in [
            (0, kr_wire::Width::U8),
            (0, kr_wire::Width::U8),
            (4, kr_wire::Width::U8),
            (3, kr_wire::Width::U8),
            (17, kr_wire::Width::U32),
            (2, kr_wire::Width::U16),
            (23, kr_wire::Width::U32),
            (12346, kr_wire::Width::U32),
            (0, kr_wire::Width::U8),
        ] {
            body.extend(kr_wire::write_uint(value, width).unwrap());
        }
        assert!(session.packet(124, &body).is_err());
        assert!(rb.try_recv().is_ok());
        assert!(rb.try_recv().is_ok());
        let mut session = session;
        assert!(session.inbox.try_recv().is_err());
        assert!(session.packet(124, &body).unwrap().pickup.unwrap().accepted);
        let a = session.inbox.try_recv().unwrap();
        let b = rb.try_recv().unwrap();
        assert_eq!(a.packets[0].1.opcode, 165);
        assert_eq!(a.packets[0].1.payload, b.packets[0].1.payload);
        assert!(!session.packet(124, &body).unwrap().pickup.unwrap().accepted);
        assert!(session.inbox.try_recv().is_err());
        assert!(rb.try_recv().is_err());
        // Spawn and due158 each need one reserved slot per recipient. A failed
        // publication must leave ID1/serial1/capacity available for a real retry.
        shared.lock().unwrap().model.terrain = Some(crate::terrain::tests::map());
        shared
            .lock()
            .unwrap()
            .model
            .terrain
            .as_mut()
            .unwrap()
            .begin(round);
        let mut bomb_body = Vec::new();
        for (value, width) in [
            (12346, Width::U32),
            (0, Width::U8),
            (0, Width::U8),
            (1, Width::U32),
            (3, Width::U8),
            (3, Width::U8),
            (1, Width::U8),
            (0, Width::U8),
            (0, Width::U8),
            (0, Width::U8),
            (1, Width::U8),
            (1, Width::U32),
            (0, Width::U8),
        ] {
            bomb_body.extend(kr_wire::write_uint(value, width).unwrap());
        }
        for _ in 0..2 {
            tb.try_send(Runtime::member_batch(peer, Some(round), 0, vec![]))
                .unwrap_or_else(|_| panic!("fill B"));
        }
        bomb_body[11] = kr_wire::write_uint(4, Width::U8).unwrap()[0];
        assert!(session.packet(118, &bomb_body).is_err());
        assert!(session.inbox.try_recv().is_err());
        for _ in 0..2 {
            assert!(rb.try_recv().is_ok());
        }
        let accepted = session.packet(118, &bomb_body).unwrap().bomb.unwrap();
        assert!(accepted.accepted);
        assert_eq!(accepted.id, Some(1));
        let spawn_a = session.inbox.try_recv().unwrap();
        let due_a = session.inbox.try_recv().unwrap();
        let spawn_b = rb.try_recv().unwrap();
        let due_b = rb.try_recv().unwrap();
        assert_eq!(spawn_a.packets[0].1.opcode, 159);
        assert_eq!(spawn_a.packets[0].1.payload, spawn_b.packets[0].1.payload);
        assert_eq!(due_a.packets[0].1.opcode, 158);
        assert_eq!(due_a.packets[0].1.payload, due_b.packets[0].1.payload);
        assert!(due_a.due.duration_since(spawn_a.due) >= Duration::from_secs(6));
        assert!(session.valid(&due_a));
        let (ticket, recipient) = due_b.bomb_complete.as_ref().unwrap();
        shared
            .lock()
            .unwrap()
            .model
            .bombs
            .delivered(ticket, *recipient);
        assert!(session.valid(&due_a));
        assert_eq!(
            shared
                .lock()
                .unwrap()
                .model
                .terrain
                .as_ref()
                .unwrap()
                .clearance(round, 3, 5),
            None
        );
        session.finish(&due_a).unwrap();
        assert_eq!(
            shared
                .lock()
                .unwrap()
                .model
                .terrain
                .as_ref()
                .unwrap()
                .clearance(round, 3, 5),
            Some(1)
        );
        assert!(!session.valid(&due_a));
        // Counter does not reuse the old wire ID; leave invalidates every due job.
        bomb_body[6..10].copy_from_slice(&kr_wire::write_uint(2, Width::U32).unwrap());
        assert_eq!(
            session.packet(118, &bomb_body).unwrap().bomb.unwrap().id,
            Some(2)
        );
        session.inbox.try_recv().unwrap();
        let old_due = session.inbox.try_recv().unwrap();
        shared.lock().unwrap().model.leave(key).unwrap();
        assert!(!session.valid(&old_due));
        // This queue-only fixture has no native departure templates.
        shared.lock().unwrap().channels.clear();
    }
}

#[cfg(test)]
mod four_abort_tests {
    use super::*;
    fn runtime() -> (Shared, Vec<Session>, [Membership; 4], u64) {
        let mut model = Room::with_capacity(4).unwrap();
        let keys = std::array::from_fn(|i| {
            let k = model.enter(i as u32 + 1, i as u64 + 11, i == 0).unwrap();
            model.setup(k).unwrap();
            if i > 0 {
                model.ready(k).unwrap();
            }
            k
        });
        let round = model.begin(keys[0]).unwrap();
        for key in keys {
            model.ack(key, round).unwrap();
        }
        let mut channels = HashMap::new();
        let mut inboxes = Vec::new();
        let mut packets = HashMap::new();
        let packet = |opcode, payload| Reply {
            header: [0; 37],
            opcode,
            payload,
        };
        packets.insert("start".into(), packet(121, vec![]));
        for (i, key) in keys.iter().enumerate() {
            let mut body = vec![0; 204];
            body[1..5]
                .copy_from_slice(&kr_wire::write_uint(key.identity as u64, Width::U32).unwrap());
            body[12..16].copy_from_slice(&kr_wire::write_uint(0, Width::U32).unwrap());
            packets.insert(
                legacy_player_alias(key.identity).unwrap().into(),
                packet(106, body),
            );
            let (sender, inbox) = mpsc::channel(8);
            channels.insert(
                key.identity,
                Channel {
                    relay_authority: None,
                    endpoint: 0,
                    connection: key.connection,
                    sender,
                },
            );
            inboxes.push((i, inbox));
        }
        let shared = Arc::new(Mutex::new(Runtime {
            f2_modes: None,
            maps: None,
            selected_map: 0,
            map_revision: 0,
            journal: None,
            match_items: None,
            public_key: None,
            managed_round: None,
            #[cfg(not(test))]
            allow_coop_single_team_start: false,
            #[cfg(not(test))]
            emit_f3_spawn_203_204: false,
            relay: None,
            authenticated: None,
            scope: Arc::new(()),
            model,
            players: synthetic_players(&packets),
            bodies: normalize_legacy(&packets),
            channels,
            last_visits: HashMap::new(),
            requested: keys.into_iter().collect(),
            rostered: HashSet::new(),
            title: b"AbortRoom".to_vec(),
            selector: wire::RoomTeamSelector::Manner,
            ready: packet(241, vec![]),
            ips: HashMap::new(),
            ports: HashMap::new(),
            floor_catalog: pickups::Catalog::default(),
            rules: RoomRules {
                bomb: rules::BombPolicy::OwnerReports,
                life: rules::LifePolicy::TeamReports,
                result: ResultPolicy::Teams,
                departure: DeparturePolicy::UnrankedReturn,
                ..RoomRules::default()
            },
            abort: None,
        }));
        let sessions = inboxes
            .into_iter()
            .map(|(i, inbox)| Session {
                shared: shared.clone(),
                inbox,
                identity: keys[i].identity,
                connection: keys[i].connection,
                last_table238_sent: std::sync::Mutex::new(None),
            })
            .collect();
        (shared, sessions, keys, round)
    }
    fn zero() -> Vec<u8> {
        kr_wire::write_uint(0, Width::U32).unwrap()
    }
    #[test]
    fn unranked_recovery_requires_three_post_write_setups_then_all_refresh_completions() {
        let (shared, mut sessions, keys, round) = runtime();
        let queued = Runtime::member_batch(keys[1], Some(round), 6000, vec![]);
        {
            let mut runtime = shared.lock().unwrap();
            let next = runtime.model.clone();
            runtime
                .publish(next, vec![(keys[1].identity, queued)])
                .unwrap();
        }
        let old = sessions[1].inbox.try_recv().unwrap();
        assert!(sessions[1].valid(&old));
        shared.lock().unwrap().detach(1, keys[0].connection);
        assert!(!sessions[1].valid(&old));
        let mut returns = Vec::new();
        for s in &mut sessions[1..] {
            let b = s.inbox.try_recv().unwrap();
            assert_eq!(
                b.packets.iter().map(|p| p.1.opcode).collect::<Vec<_>>(),
                vec![180]
            );
            assert!(s.valid(&b));
            assert!(s.packet(585, &zero()).is_err()); // cannot set up before actual write
            s.finish(&b).unwrap();
            assert!(s.finish(&b).is_err());
            returns.push(b);
        }
        for s in &sessions[1..3] {
            s.packet(585, &zero()).unwrap();
        }
        sessions[1].packet(585, &zero()).unwrap();
        sessions[1].tick().unwrap();
        for s in &mut sessions[1..] {
            assert!(s.inbox.try_recv().is_err());
        }
        sessions[3].packet(585, &zero()).unwrap();
        sessions[1].tick().unwrap();
        let mut refresh = Vec::new();
        for s in &mut sessions[1..] {
            let b = s.inbox.try_recv().unwrap();
            assert_eq!(
                b.packets.iter().map(|p| p.1.opcode).collect::<Vec<_>>(),
                vec![107, 110, 110, 110]
            );
            assert!(s.valid(&b));
            refresh.push(b);
        }
        sessions[1].tick().unwrap();
        for s in &mut sessions[1..] {
            assert!(s.inbox.try_recv().is_err());
        }
        for (s, b) in sessions[1..3].iter().zip(&refresh[..2]) {
            s.finish(b).unwrap();
        }
        assert!(matches!(
            shared.lock().unwrap().model.phase,
            Phase::Ending { .. }
        ));
        sessions[3].finish(&refresh[2]).unwrap();
        let mut r = shared.lock().unwrap();
        assert_eq!(r.model.phase, Phase::Idle);
        assert_eq!(r.model.host, Some(2));
        assert!(r.abort.as_ref().unwrap().completed);
        assert!(r.model.enter(1, 900, false).is_err()); // sealed, no replacement/restart
        assert!(r.model.begin(keys[1]).is_err());
        assert!(!r.model.deliverable(keys[1], Some(round)));
        r.channels.clear();
        drop(r);
        assert!(!sessions[1].valid(&returns[0]));
    }
    #[test]
    fn abort_refresh_queue_failure_does_not_partially_publish_or_consume_barrier() {
        let (shared, mut sessions, keys, _) = runtime();
        shared.lock().unwrap().detach(4, keys[3].connection);
        for s in &mut sessions[..3] {
            let b = s.inbox.try_recv().unwrap();
            s.finish(&b).unwrap();
            s.packet(585, &zero()).unwrap();
        }
        // Fill exactly one recipient; other two must receive no partial cleanup.
        let mut r = shared.lock().unwrap();
        for _ in 0..8 {
            let b = Runtime::member_batch(keys[2], None, 0, vec![]);
            r.channels[&3]
                .sender
                .try_send(b)
                .unwrap_or_else(|_| panic!("fill queue"));
        }
        assert!(r.abort_refresh().is_err());
        assert!(!r.abort.as_ref().unwrap().refresh_queued);
        drop(r);
        assert!(sessions[0].inbox.try_recv().is_err());
        assert!(sessions[1].inbox.try_recv().is_err());
        for _ in 0..8 {
            sessions[2].inbox.try_recv().unwrap();
        }
        sessions[0].tick().unwrap();
        for s in &mut sessions[..3] {
            assert_eq!(s.inbox.try_recv().unwrap().packets.len(), 4);
        }
        shared.lock().unwrap().channels.clear();
    }
    #[test]
    fn second_loss_during_unranked_recovery_invalidates_all_pending_work() {
        let (shared, mut sessions, keys, _) = runtime();
        shared.lock().unwrap().detach(4, keys[3].connection);
        let pending = sessions[0].inbox.try_recv().unwrap();
        assert!(sessions[0].valid(&pending));
        shared.lock().unwrap().detach(2, keys[1].connection);
        assert!(!sessions[0].valid(&pending));
        let r = shared.lock().unwrap();
        assert!(r.channels.is_empty());
        assert_eq!(r.abort.as_ref().unwrap().departed.key, keys[3]);
        assert!(!r.abort.as_ref().unwrap().completed);
    }
}

#[cfg(test)]
mod eight_baseline_tests {
    use super::*;
    use crate::life::Report;
    fn armed() -> (Room, [Membership; 8], u64) {
        let mut room = Room::with_capacity(8).unwrap();
        let keys = std::array::from_fn(|i| {
            let k = room.enter(i as u32 + 1, i as u64 + 31, i == 0).unwrap();
            room.setup(k).unwrap();
            if i > 0 {
                room.ready(k).unwrap();
            }
            k
        });
        let round = room.begin(keys[0]).unwrap();
        for k in keys {
            room.ack(k, round).unwrap();
        }
        (room, keys, round)
    }
    fn report(slot: u8, subtype: u8, tick: u32) -> Report {
        Report {
            slot,
            subtype,
            tick,
            digest: format!("{slot}:{subtype}:{tick}"),
            forward: None,
        }
    }
    #[test]
    fn eight_native_accepted_cp210_rank_hashes_are_wire_regression_only() {
        for (team, hash) in [
            (
                0,
                "3ce601dd5323d5a0f5fae33c932da1f92f4129c2d33b3a681260eb961f1a33a5",
            ),
            (
                1,
                "5efff3e6576d7241a58b889e27b1f085e66c9313ecfd6a74ade4c630469551bf",
            ),
        ] {
            let body = crate::four_results::rank_body(&[0, 1, 0, 1, 0, 1, 0, 1], team).unwrap();
            assert_eq!(body.len(), 1082);
            assert_eq!(crate::sha256_hex(&body), hash);
        }
        assert!(crate::four_results::rank_body(&[0; 7], 0).is_err());
    }
    #[test]
    fn eight_waits_all_seven_distinct_life_writes_then_current_witness_and_fences_loss() {
        let (mut room, keys, round) = armed();
        let at = Instant::now();
        for slot in [0, 2, 4, 6] {
            let life = &mut room.members.get_mut(&(slot as u32 + 1)).unwrap().life;
            assert!(life.apply(slot, &report(slot, 17, 1), at, None).accepted);
            assert!(life.apply(slot, &report(slot, 19, 2), at, None).accepted);
        }
        let witness = &mut room.members.get_mut(&2).unwrap().life;
        assert!(
            witness
                .apply(1, &report(1, 21, 1), at + Duration::from_secs(1), None)
                .accepted
        );
        let targets = keys[1..].to_vec();
        room.members
            .get_mut(&1)
            .unwrap()
            .life
            .forward_report_targets("death", &targets)
            .unwrap();
        for target in &targets[..6] {
            room.members
                .get_mut(&1)
                .unwrap()
                .life
                .report_delivered("death", *target);
            assert_eq!(
                crate::four_results::winner(&room, at + Duration::from_secs(8)),
                None
            );
        }
        room.members
            .get_mut(&1)
            .unwrap()
            .life
            .report_delivered("death", targets[5]);
        assert_eq!(
            crate::four_results::winner(&room, at + Duration::from_secs(8)),
            None
        );
        room.members
            .get_mut(&1)
            .unwrap()
            .life
            .report_delivered("death", targets[6]);
        assert_eq!(
            crate::four_results::winner(&room, at + Duration::from_secs(8)),
            Some(1)
        );
        room.fence_eight(keys[7]).unwrap();
        assert!(!room.deliverable(keys[0], Some(round)));
        assert!(room.enter(8, 999, false).is_err());
        assert_eq!(room.host, Some(1));
    }
    #[test]
    fn eight_barrier_needs_eighth_ack_and_measured_bomb_capacities() {
        let mut room = Room::with_capacity(8).unwrap();
        let keys: [Membership; 8] = std::array::from_fn(|i| {
            let k = room.enter(i as u32 + 1, i as u64 + 41, i == 0).unwrap();
            room.setup(k).unwrap();
            if i > 0 {
                room.ready(k).unwrap();
            }
            k
        });
        assert!(room.enter(9, 77, false).is_err());
        let round = room.begin(keys[0]).unwrap();
        for k in &keys[..7] {
            assert!(!room.ack(*k, round).unwrap());
        }
        assert!(room.ack(keys[7], round).unwrap());
        assert_eq!(room.bomb_capacity, [1, 2, 1, 1, 2, 1, 1, 1]);
        let endpoints: Vec<_> = (0..8).map(|i| (0x0a4d0002 + i, 32001 + i as u16)).collect();
        assert_eq!(
            wire::peer153(&[0; 61], 12346, 7, &endpoints).unwrap().len(),
            205
        );
    }
}

#[cfg(test)]
mod ninth_probe_tests {
    use super::*;
    fn full() -> Session {
        let mut model = Room::with_capacity(8).unwrap();
        for i in 1..=8 {
            let key = model.enter(i, u64::from(i) + 10, i == 1).unwrap();
            model.setup(key).unwrap();
            if i > 1 {
                model.ready(key).unwrap();
            }
        }
        let (sender, inbox) = mpsc::channel(2);
        let shared = Arc::new(Mutex::new(Runtime {
            f2_modes: None,
            maps: None,
            selected_map: 0,
            map_revision: 0,
            journal: None,
            match_items: None,
            public_key: None,
            managed_round: None,
            #[cfg(not(test))]
            allow_coop_single_team_start: false,
            #[cfg(not(test))]
            emit_f3_spawn_203_204: false,
            relay: None,
            authenticated: None,
            scope: Arc::new(()),
            model,
            players: HashMap::new(),
            bodies: HashMap::from([(Template::Join87, vec![0; 7])]),
            channels: HashMap::from([(
                9,
                Channel {
                    relay_authority: None,
                    endpoint: 0,
                    connection: 99,
                    sender,
                },
            )]),
            last_visits: HashMap::new(),
            requested: HashSet::new(),
            rostered: HashSet::new(),
            title: b"RustRoom".to_vec(),
            selector: wire::RoomTeamSelector::Manner,
            ready: Reply {
                header: [0; 37],
                opcode: 241,
                payload: vec![],
            },
            ips: HashMap::new(),
            ports: HashMap::new(),
            floor_catalog: pickups::Catalog::default(),
            rules: RoomRules {
                bomb: rules::BombPolicy::OwnerReports,
                life: rules::LifePolicy::TeamReports,
                result: ResultPolicy::Teams,
                departure: DeparturePolicy::FenceActive,
                teams: TeamPolicy::BalancedManner,
                roster: rules::RoundRoster::Full,
                ninth_admission_probe: true,
                c2_c3: Default::default(),
                map_bomb_cancellation: false,
                life_actions: crate::life_actions::Policy::Disabled,
                item_policy: pickups::Policy::Disabled,
                player_choices: false,
                allow_class_c_characters: false,
                allow_f1e_dynamic_scripts: false,
                slot_allocation: rules::SlotAllocation::LegacyIdentity,
                endpoint: rules::EndpointPolicy::LegacyDirect,
            },
            abort: None,
        }));
        Session {
            shared,
            inbox,
            identity: 9,
            connection: 99,
            last_table238_sent: std::sync::Mutex::new(None),
        }
    }
    fn join() -> Vec<u8> {
        [
            (1, Width::U16),
            (1, Width::U32),
            (0, Width::U16),
            (1, Width::U8),
            (5, Width::U16),
        ]
        .into_iter()
        .flat_map(|(value, width)| kr_wire::write_uint(value, width).unwrap())
        .collect()
    }
    #[test]
    fn full_probe_error_has_no_membership_slot_round_or_other_recipient_effects() {
        let mut session = full();
        let original: Vec<_> = session
            .shared
            .lock()
            .unwrap()
            .model
            .members
            .values()
            .map(|m| (m.key, m.slot, m.team, m.ready, m.setup))
            .collect();
        for _ in 0..2 {
            let observation = session.packet(82, &join()).unwrap();
            assert_eq!(
                observation.admission_rejection,
                Some("diagnostic_eight_room_full")
            );
            let batch = session.inbox.try_recv().unwrap();
            assert!(session.valid(&batch));
            assert!(matches!(batch.guard, Guard::Lobby { identity: 9, .. }));
            assert_eq!(batch.packets.len(), 1);
            assert_eq!(batch.packets[0].1.opcode, 87);
            assert_eq!(
                read_uint(&batch.packets[0].1.payload, Width::U8).unwrap(),
                2
            );
            let r = session.shared.lock().unwrap();
            assert_eq!(r.model.phase, Phase::Idle);
            assert!(!r.model.members.contains_key(&9));
            assert!(!r.last_visits.contains_key(&9));
            assert!(!r.requested.iter().any(|m| m.identity == 9));
            assert_eq!(
                r.model
                    .members
                    .values()
                    .map(|m| (m.key, m.slot, m.team, m.ready, m.setup))
                    .collect::<Vec<_>>(),
                original
            );
        }
        // The negative path must not consume the next round generation.
        let mut r = session.shared.lock().unwrap();
        let host = r.model.members[&1].key;
        assert_eq!(r.model.begin(host).unwrap(), 1);
    }
    #[test]
    fn queue_failure_and_wrong_context_cannot_mutate_the_full_room() {
        let session = full();
        assert!(session.packet(82, &[]).is_err());
        session.packet(82, &join()).unwrap();
        session.packet(82, &join()).unwrap();
        assert!(session.packet(82, &join()).is_err());
        let r = session.shared.lock().unwrap();
        assert_eq!(r.model.phase, Phase::Idle);
        assert_eq!(r.model.members.len(), 8);
        assert!(!r.model.members.contains_key(&9));
        assert!(!r.last_visits.contains_key(&9));
    }
    #[test]
    fn selection_revision_fences_queued_map_even_when_selected_index_returns_to_old_value() {
        let fixture = full();
        let shared = fixture.shared.clone();
        let (sender, inbox) = mpsc::channel(4);
        let key = {
            let mut r = shared.lock().unwrap();
            let key = r.model.members[&1].key;
            r.channels.insert(
                1,
                Channel {
                    connection: key.connection,
                    sender,
                    endpoint: 0,
                    relay_authority: None,
                },
            );
            r.map_revision = 1;
            key
        };
        let session = Session {
            shared: shared.clone(),
            inbox,
            identity: 1,
            connection: key.connection,
            last_table238_sent: std::sync::Mutex::new(None),
        };
        let mut old = Runtime::member_batch(key, None, 0, vec![]);
        old.origin = Some((shared.lock().unwrap().scope.clone(), 1, key.connection));
        old.map_revision = Some(1);
        assert!(session.valid(&old));
        {
            let mut r = shared.lock().unwrap();
            r.map_revision = 2;
            r.selected_map = 1;
        }
        assert!(!session.valid(&old));
        {
            let mut r = shared.lock().unwrap();
            r.map_revision = 3;
            r.selected_map = 0;
        }
        assert!(!session.valid(&old)); // Equal map index is not equal selection generation.
        old.map_revision = Some(3);
        assert!(session.valid(&old));
        shared.lock().unwrap().model.leave(key).unwrap();
        assert!(!session.valid(&old));
    }
}

#[cfg(test)]
pub(crate) mod registry_foundation_tests {
    use super::*;
    use crate::room_registry::{Registry, RoomId, RoomKey};
    pub(crate) fn empty(marker: u8) -> Shared {
        Arc::new(Mutex::new(Runtime {
            f2_modes: None,
            maps: None,
            selected_map: 0,
            map_revision: 0,
            journal: None,
            match_items: None,
            public_key: None,
            managed_round: None,
            #[cfg(not(test))]
            allow_coop_single_team_start: false,
            #[cfg(not(test))]
            emit_f3_spawn_203_204: false,
            relay: None,
            authenticated: None,
            scope: Arc::new(()),
            model: Room::default(),
            players: HashMap::new(),
            bodies: HashMap::from([(Template::Table238, vec![marker])]),
            channels: HashMap::new(),
            last_visits: HashMap::new(),
            requested: HashSet::new(),
            rostered: HashSet::new(),
            title: b"ProbeRoom".to_vec(),
            selector: wire::RoomTeamSelector::Free,
            ready: packet(241, vec![]),
            ips: HashMap::new(),
            ports: HashMap::new(),
            floor_catalog: pickups::Catalog::default(),
            rules: RoomRules::default(),
            abort: None,
        }))
    }
    /// Selection/return regression fixture only; no native gameplay oracle.
    pub(crate) fn selection_prototype() -> Shared {
        let shared = empty(0x77);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.bodies.insert(
                Template::Listing91,
                wire::listing91_from_rows(&[wire::ListingRow {
                    session: 1,
                    room_id: 1,
                    title: b"Template".to_vec(),
                    opaque: [0; 22],
                }])
                .unwrap(),
            );
            // Existing measured success envelopes; opaque bytes remain zero.
            runtime.bodies.insert(
                Template::Create86,
                vec![
                    0x5a, 0xa5, 0x68, 0x96, 0xca, 0x53, 0x95, 0x5a, 0x5a, 0x5a, 0x5a,
                ],
            );
            runtime.bodies.insert(
                Template::Join87,
                vec![0x5a, 0x5a, 0xa5, 0x68, 0x5a, 0x5a, 0x5a],
            );
        }
        shared
    }
    pub(crate) fn local_setup_prototype() -> Shared {
        let shared = selection_prototype();
        let mut runtime = shared.lock().unwrap();
        let template = crate::account_bridge::local::native::fixtures::PLAYER;
        let body = (0..template.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&template[i..i + 2], 16).unwrap())
            .collect();
        runtime.players.insert(1, packet(106, body));
        runtime.bodies.insert(Template::Map117, vec![0x5a]);
        drop(runtime);
        shared
    }
    fn synthetic_start() -> Vec<u8> {
        synthetic_start_for(b"ExVillage01", 0, 0)
    }
    fn synthetic_start_for(name: &[u8], index: u32, roomtype: u8) -> Vec<u8> {
        let name_end = 32 + name.len();
        let rows = name_end + 11;
        let mut stream = vec![0; rows + 26 * 8];
        stream[0] = 24;
        let size = stream.len();
        stream[1..5].copy_from_slice(&((size - 5) as u32).to_le_bytes());
        stream[28..32].copy_from_slice(&(name.len() as u32).to_le_bytes());
        stream[32..name_end].copy_from_slice(name);
        stream[name_end..name_end + 4].copy_from_slice(&index.to_le_bytes());
        stream[name_end + 4] = roomtype;
        stream[rows - 5] = 8;
        for slot in 0..8 {
            let at = rows + 26 * slot;
            stream[at] = slot as u8;
            stream[at + 2] = slot as u8;
            stream[at + 3..at + 5].copy_from_slice(&(slot as u16).to_le_bytes());
            stream[at + 5] = (slot % 2) as u8;
            stream[at + 8] = 255;
            stream[at + 13..at + 17].fill(255);
        }
        let mut start = kr_wire::write_uint(0, Width::U8).unwrap();
        start.extend(kr_wire::write_uint(size as u64, Width::U32).unwrap());
        start.extend(wire::encode_bytes(&stream).unwrap());
        start.extend([0; 18]);
        start
    }
    pub(crate) fn f2_prototype(config: serde_json::Value, index: u32, roomtype: u8) -> Shared {
        let shared = selection_prototype();
        let mut r = shared.lock().unwrap();
        let cfg: Config = serde_json::from_value(serde_json::json!({
            "title": "Template", "packets": {}, "f2_modes": config
        }))
        .unwrap();
        r.f2_modes = cfg.load_room_modes().unwrap();
        let mut map = kr_wire::write_uint(0, Width::U16).unwrap();
        map.extend(kr_wire::write_uint(0, Width::U16).unwrap());
        map.extend(kr_wire::write_uint(3, Width::U32).unwrap());
        r.bodies.insert(Template::Map117, map);
        let start =
            wire::start121_duel(&synthetic_start_for(b"Factory07", index, roomtype)).unwrap();
        r.bodies.insert(Template::Start121, start);
        r.bodies.insert(Template::Floor582, vec![0x5a]);
        drop(r);
        shared
    }
    pub(crate) fn f2_runtime_prototype(config: serde_json::Value) -> Shared {
        let shared = f2_prototype(config, 3, 0);
        let mut r = shared.lock().unwrap();
        r.model = Room::with_capacity(4).unwrap();
        r.bodies
            .insert(Template::Start121, synthetic_start_for(b"Factory07", 3, 0));
        for (key, body) in [
            (Template::Go197, vec![0; 14]),
            (Template::Play196, vec![0; 7]),
            (Template::Peer153, vec![0; 35]),
        ] {
            r.bodies.insert(key, body);
        }
        drop(r);
        shared
    }
    pub(crate) fn ready_roster(shared: &Shared) {
        let mut r = shared.lock().unwrap();
        let keys: Vec<_> = r.model.members.values().map(|m| m.key).collect();
        for key in keys {
            r.model.setup(key).unwrap();
            if r.model.host != Some(key.identity) {
                r.model.ready(key).unwrap();
            }
        }
    }
    pub(crate) fn fill_recipient_queue(shared: &Shared, slot: u8) -> usize {
        let r = shared.lock().unwrap();
        let m = r.model.members.values().find(|m| m.slot == slot).unwrap();
        let sender = &r.channels[&m.key.identity].sender;
        let capacity = sender.capacity();
        for _ in 0..capacity {
            sender
                .try_send(Runtime::member_batch(m.key, None, 0, vec![]))
                .unwrap();
        }
        capacity
    }
    #[test]
    fn room_start_dispatch_checks_the_selected_tuple_and_roomtype_before_any_publication() {
        use serde_json::json;
        let visibility = json!({"visible_map_groups": ["LadderMapGroup"]});
        for (cfg, index, roomtype, rejection) in [
            (visibility.clone(), 3, 0, None),
            (
                visibility.clone(),
                4,
                0,
                Some("start_map_selection_mismatch"),
            ),
            (visibility, 3, 1, Some("start_roomtype_unmeasured")),
            (
                json!({"visible_map_groups": ["LadderMapGroup"], "create_overrides": {"free": "ladder"}}),
                3,
                0,
                Some("f2_start_dispatch_unmeasured"),
            ),
            (serde_json::Value::Null, 3, 0, None),
        ] {
            let shared = f2_prototype(cfg, index, roomtype);
            let mut a = Session::open(&shared, 1, 11).unwrap();
            let mut b = Session::open(&shared, 2, 22).unwrap();
            let start = {
                // Seed the roster directly to test the Start guard even if
                // an F2 preset slips past the separate create guard.
                let mut r = shared.lock().unwrap();
                let host = r.model.enter(1, 11, true).unwrap();
                let guest = r.model.enter(2, 22, false).unwrap();
                r.model.setup(host).unwrap();
                r.model.setup(guest).unwrap();
                r.model.ready(guest).unwrap();
                r.body(Template::Start121).to_vec()
            };
            assert_eq!(a.packet(104, &[0; 20]).unwrap().start_rejection, rejection);
            let r = shared.lock().unwrap();
            if rejection.is_some() {
                assert_eq!(r.model.phase, Phase::Idle);
                assert_eq!(r.model.round_generation(), 0);
                assert!(r.model.members[&2].ready);
                assert!(a.inbox.try_recv().is_err() && b.inbox.try_recv().is_err());
            } else {
                assert!(matches!(r.model.phase, Phase::Loading { .. }));
                for inbox in [&mut a.inbox, &mut b.inbox] {
                    let batch = inbox.try_recv().unwrap();
                    assert_eq!(batch.packets[1].1.opcode, 121);
                    assert_eq!(batch.packets[1].1.payload, start);
                }
            }
        }
    }
    /// Synthetic packet fixture for exercising the real TLS/SQLite round
    /// adapter. It is not a native room or gameplay oracle.
    pub(crate) fn player_round_prototype() -> Shared {
        let shared = local_setup_prototype();
        {
            let mut runtime = shared.lock().unwrap();
            runtime.rules.endpoint = rules::EndpointPolicy::AuthenticatedRelay;
            runtime.bodies.insert(Template::Start121, synthetic_start());
            for (key, body) in [
                (Template::Floor582, vec![0x5a]),
                (Template::Go197, vec![0; 14]),
                (Template::Play196, vec![0; 7]),
                (Template::Peer153, vec![0; 35]),
            ] {
                runtime.bodies.insert(key, body);
            }
        }
        shared
    }
    pub(crate) fn player_round_prototype_8() -> Shared {
        let shared = player_round_prototype();
        {
            let mut r = shared.lock().unwrap();
            r.model = Room::with_allocation(8, rules::SlotAllocation::FirstVacant).unwrap();
            r.rules.c2_c3.utilities = true;
        }
        shared
    }
    #[test]
    fn retired_recipient_channels_still_cleanup_exact_members_without_removing_replacements() {
        let shared = empty(0x77);
        let a = Session::open(&shared, 1, 11).unwrap();
        let b = Session::open(&shared, 2, 22).unwrap();
        {
            let mut runtime = shared.lock().unwrap();
            runtime.model.enter(1, 11, true).unwrap();
            runtime.model.enter(2, 22, false).unwrap();
            // Existing fail-closed publication paths retire recipient channels.
            runtime.channels.clear();
            runtime.detach(1, 99);
            assert_eq!(runtime.model.members.len(), 2);
        }
        assert!(!a.channel_current() && !b.channel_current());
        drop(a);
        drop(b);
        assert!(removable(&shared));
        let replacement = Session::open(&shared, 1, 33).unwrap();
        let key = shared.lock().unwrap().model.enter(1, 33, true).unwrap();
        shared.lock().unwrap().detach(1, 11);
        assert!(replacement.channel_current());
        assert!(shared.lock().unwrap().model.current(key));
        drop(replacement);
        assert!(removable(&shared));
    }
    #[test]
    fn managed_team_config_rejects_unmeasured_modes_limits_and_teams_before_serving() {
        let prototype = empty(0x77);
        let start = synthetic_start();
        {
            let mut source = prototype.lock().unwrap();
            source.model = Room::with_allocation(8, rules::SlotAllocation::FirstVacant).unwrap();
            source.bodies.insert(Template::Start121, start);
        }
        let mut cfg = ManagedRoundConfig {
            mode: ManagedRoundMode::Teams,
            teams: vec![0, 1, 0, 1],
            battle: None,
            initial_bomb_capacity: vec![1, 2, 1, 1],
        };
        let accepted = load_managed_round(&cfg, &prototype).unwrap();
        assert_eq!(accepted.rules.roster, rules::RoundRoster::Contiguous(4));
        assert_eq!(accepted.rules.departure, DeparturePolicy::FenceActive);
        assert_eq!(accepted.initial_bomb_capacity, [1, 2, 1, 1]);
        cfg.initial_bomb_capacity[1] = 1;
        assert!(load_managed_round(&cfg, &prototype).is_err());
        cfg.initial_bomb_capacity[1] = 2;
        cfg.teams[1] = 0;
        assert!(load_managed_round(&cfg, &prototype).is_err());
        cfg.teams[1] = 1;
        cfg.mode = ManagedRoundMode::Duel;
        assert!(load_managed_round(&cfg, &prototype).is_err());
        cfg.mode = ManagedRoundMode::Teams;
        cfg.battle = Some(BattleConfig {
            mode: "post_blast_untrapped_drained".into(),
            packets: HashMap::new(),
        });
        assert!(load_managed_round(&cfg, &prototype).is_err());
        cfg.battle = None;
        for count in [0, 1, 3, 5, 9] {
            cfg.teams = (0..count).map(|slot| (slot % 2) as u8).collect();
            cfg.initial_bomb_capacity = rules::default_bomb_capacity(count);
            assert!(load_managed_round(&cfg, &prototype).is_err());
        }
        assert!(prototype.lock().unwrap().model.members.is_empty());
        assert_eq!(prototype.lock().unwrap().model.phase, Phase::Idle);
    }
    #[test]
    fn registry_routes_actual_session_queues_without_cross_room_recipients() {
        let mut rooms = Registry::default();
        let alpha = rooms.insert(1, RoomId(101), empty(0xa1)).unwrap();
        let beta = rooms.insert(2, RoomId(202), empty(0xb2)).unwrap();
        let selected = rooms.selection(1, RoomId(101)).unwrap();
        let mut a = Session::open(rooms.get(selected).unwrap(), 1, 11).unwrap();
        let mut b = Session::open(rooms.get(beta).unwrap(), 2, 22).unwrap();
        a.packet(528, &[]).unwrap();
        let first = a.inbox.try_recv().unwrap();
        assert!(a.valid(&first));
        assert_eq!(first.packets[0].1.opcode, 238);
        assert_eq!(first.packets[0].1.payload, vec![0xa1]);
        assert!(b.inbox.try_recv().is_err());
        b.packet(528, &[]).unwrap();
        let second = b.inbox.try_recv().unwrap();
        assert!(b.valid(&second));
        assert_eq!(second.packets[0].1.payload, vec![0xb2]);
        assert!(a.inbox.try_recv().is_err());
        assert!(rooms.selection(1, RoomId(202)).is_err());
        assert!(
            rooms
                .get(RoomKey {
                    generation: beta.generation + 1,
                    ..beta
                })
                .is_err()
        );
        assert!(a.inbox.try_recv().is_err() && b.inbox.try_recv().is_err());
        drop(a);
        assert!(
            rooms
                .get(alpha)
                .unwrap()
                .lock()
                .unwrap()
                .channels
                .is_empty()
        );
        assert_eq!(rooms.get(beta).unwrap().lock().unwrap().channels.len(), 1);
        b.packet(528, &[]).unwrap();
        assert_eq!(b.inbox.try_recv().unwrap().packets[0].1.payload, vec![0xb2]);
    }
    #[test]
    fn native_duel_burst167_is_bounded_observation_without_ack_or_world_effect() {
        let shared = empty(0x71);
        let mut session = Session::open(&shared, 70000, 11).unwrap();
        let peer = Session::open(&shared, 42, 22).unwrap();
        let round = {
            let mut runtime = shared.lock().unwrap();
            runtime.public_key = Some(RoomKey {
                session: 1,
                id: RoomId(7),
                generation: 1,
            });
            runtime.managed_round = Some(Arc::new(ManagedRound {
                characters: None,
                bodies: HashMap::new(),
                initial_bomb_capacity: vec![1, 2],
                rules: RoomRules::default(),
                limits: rules::ReportLimits::measured(2).unwrap(),
            }));
            runtime.rules.roster = rules::RoundRoster::Contiguous(2);
            runtime.model = Room::with_allocation(4, rules::SlotAllocation::FirstVacant).unwrap();
            runtime.model.round_roster = rules::RoundRoster::Contiguous(2);
            let a = runtime.model.enter(70000, 11, true).unwrap();
            let b = runtime.model.enter(42, 22, false).unwrap();
            runtime.model.setup(a).unwrap();
            runtime.model.setup(b).unwrap();
            runtime.model.ready(b).unwrap();
            let round = runtime.model.begin(a).unwrap();
            runtime.model.ack(a, round).unwrap();
            runtime.model.ack(b, round).unwrap();
            round
        };
        assert!(session.packet(167, &[0; 21]).is_err());
        for index in 0..64 {
            let body = vec![0; [12, 22, 42][index % 3]];
            session.packet(167, &body).unwrap();
        }
        assert!(session.packet(167, &[0; 42]).is_err());
        assert_eq!(shared.lock().unwrap().model.phase, Phase::Armed { round });
        assert!(!shared.lock().unwrap().model.bombs.pending());
        assert!(session.inbox.try_recv().is_err());
        assert!(peer.inbox.is_empty());
        // Avoid exercising unrelated departure fixture construction on drop.
        shared.lock().unwrap().channels.clear();
    }
    #[test]
    fn full_actual_recipient_queue_in_one_room_does_not_charge_other_room_queue() {
        let mut rooms = Registry::default();
        let alpha = rooms.insert(1, RoomId(101), empty(0xa1)).unwrap();
        let beta = rooms.insert(2, RoomId(202), empty(0xb2)).unwrap();
        let mut a = Session::open(rooms.get(alpha).unwrap(), 1, 11).unwrap();
        let mut b = Session::open(rooms.get(beta).unwrap(), 2, 22).unwrap();
        let capacity = rules::recipient_queue(2);
        for _ in 0..capacity {
            a.packet(528, &[]).unwrap();
        }
        assert!(a.packet(528, &[]).is_err());
        assert_eq!(a.inbox.len(), capacity);
        assert!(b.inbox.try_recv().is_err());
        b.packet(528, &[]).unwrap();
        assert_eq!(b.inbox.try_recv().unwrap().packets[0].1.payload, vec![0xb2]);
        for _ in 0..capacity {
            assert_eq!(a.inbox.try_recv().unwrap().packets[0].1.payload, vec![0xa1]);
        }
        assert!(a.inbox.try_recv().is_err());
        a.packet(528, &[]).unwrap();
        assert_eq!(a.inbox.try_recv().unwrap().packets[0].1.payload, vec![0xa1]);
    }
    #[test]
    fn registry_retirement_rejects_live_channel_and_keeps_queued_recipient_valid() {
        let mut rooms = Registry::default();
        let alpha = rooms.insert(1, RoomId(101), empty(0xa1)).unwrap();
        let beta = rooms.insert(2, RoomId(202), empty(0xb2)).unwrap();
        let mut a = Session::open(rooms.get(alpha).unwrap(), 1, 11).unwrap();
        let mut b = Session::open(rooms.get(beta).unwrap(), 2, 22).unwrap();
        a.packet(528, &[]).unwrap();
        let can_retire = |shared: &Shared| {
            let room = shared.lock().unwrap();
            room.channels.is_empty()
                && room.model.members.is_empty()
                && room.model.phase == Phase::Idle
                && !room.model.bombs.pending()
        };
        assert!(rooms.remove_if(alpha, can_retire).is_err());
        let queued = a.inbox.try_recv().unwrap();
        assert!(a.valid(&queued));
        assert_eq!(queued.packets[0].1.payload, vec![0xa1]);
        assert_eq!(rooms.selection(1, RoomId(101)).unwrap(), alpha);
        drop(a);
        let retired = rooms.remove_if(alpha, can_retire).unwrap();
        assert!(retired.lock().unwrap().channels.is_empty());
        assert!(rooms.get(alpha).is_err());
        assert!(rooms.selection(1, RoomId(101)).is_err());
        assert!(rooms.insert(1, RoomId(101), empty(0xa3)).is_err());
        let replacement = rooms.insert(1, RoomId(303), empty(0xa3)).unwrap();
        assert!(replacement.generation > alpha.generation);
        assert!(rooms.get(alpha).is_err());
        let mut replacement_session =
            Session::open(rooms.get(replacement).unwrap(), 1, 33).unwrap();
        replacement_session.packet(528, &[]).unwrap();
        assert_eq!(
            replacement_session.inbox.try_recv().unwrap().packets[0]
                .1
                .payload,
            vec![0xa3]
        );
        assert!(!replacement_session.valid(&queued));
        assert!(b.inbox.try_recv().is_err());
        b.packet(528, &[]).unwrap();
        assert_eq!(b.inbox.try_recv().unwrap().packets[0].1.payload, vec![0xb2]);
    }
    #[test]
    fn registry_listing_uses_current_room_titles_and_keys_with_no_cross_room_state() {
        let mut rooms = Registry::default();
        let alpha = empty(0xa1);
        let beta = empty(0xb2);
        let template = wire::listing91_from_rows(&[wire::ListingRow {
            session: 1,
            room_id: 1,
            title: b"Template".to_vec(),
            opaque: [0x17; 22],
        }])
        .unwrap();
        for shared in [&alpha, &beta] {
            shared
                .lock()
                .unwrap()
                .bodies
                .insert(Template::Listing91, template.clone());
        }
        alpha.lock().unwrap().title = b"RoomAlpha".to_vec();
        beta.lock().unwrap().title = b"RoomBeta".to_vec();
        let a = rooms.insert(1, RoomId(101), alpha.clone()).unwrap();
        let b = rooms.insert(2, RoomId(202), beta.clone()).unwrap();
        let rows = wire::listing91_parse_rows(&rooms.listing91().unwrap()).unwrap();
        assert_eq!(
            (rows[0].session, rows[0].room_id, rows[0].title.as_slice()),
            (1, 101, b"RoomAlpha".as_slice())
        );
        assert_eq!(
            (rows[1].session, rows[1].room_id, rows[1].title.as_slice()),
            (2, 202, b"RoomBeta".as_slice())
        );
        assert_eq!(rows[0].opaque, [0x17; 22]);
        assert_eq!(rows[1].opaque, [0x17; 22]);
        beta.lock().unwrap().title = b"RoomGamma".to_vec();
        let updated = wire::listing91_parse_rows(&rooms.listing91().unwrap()).unwrap();
        assert_eq!(updated[0], rows[0]);
        assert_eq!(updated[1].title, b"RoomGamma");
        rooms
            .remove_if(b, |shared| shared.lock().unwrap().channels.is_empty())
            .unwrap();
        let remaining = wire::listing91_parse_rows(&rooms.listing91().unwrap()).unwrap();
        assert_eq!(remaining, vec![rows[0].clone()]);
        assert_eq!(rooms.selection(1, RoomId(101)).unwrap(), a);
        rooms
            .remove_if(a, |shared| shared.lock().unwrap().channels.is_empty())
            .unwrap();
        assert!(
            wire::listing91_parse_rows(&rooms.listing91().unwrap())
                .unwrap()
                .is_empty()
        );
    }
    #[test]
    fn managed_forks_have_fresh_scopes_visits_and_vacant_slots() {
        let prototype = empty(0x77);
        let a_key = RoomKey {
            session: 1,
            id: RoomId(1),
            generation: 1,
        };
        let b_key = RoomKey {
            session: 2,
            id: RoomId(2),
            generation: 2,
        };
        let epochs = Arc::new(crate::round_epochs::RoundEpochs::default());
        let a = fork(&prototype, a_key, epochs.clone(), None, false, None).unwrap();
        let b = fork(&prototype, b_key, epochs.clone(), None, false, None).unwrap();
        let mut old = Session::open(&a, 3, 33).unwrap();
        old.packet(528, &[]).unwrap();
        let batch = old.inbox.try_recv().unwrap();
        assert!(old.valid(&batch));
        assert!(!removable(&a));
        assert!(fork(&a, b_key, epochs, None, false, None).is_err());
        let new = Session::open(&b, 3, 33).unwrap();
        assert!(!new.valid(&batch));
        assert!(new.packet(104, &[0; 20]).is_err());
        {
            let mut r = b.lock().unwrap();
            let member = r.model.enter(3, 33, true).unwrap();
            assert_eq!(r.model.members[&3].slot, 0);
            assert!(r.model.current(member));
        }
        assert!(new.packet(96, &[0; 6]).is_ok());
        assert!(new.packet(266, &[0; 12]).is_ok());
        assert!(new.packet(96, &[0; 5]).is_err());
        assert!(new.packet(266, &[0; 13]).is_err());
        assert!(new.packet(104, &[0; 20]).is_err());
        drop(new);
        assert!(removable(&b));
        drop(old);
        assert!(removable(&a));
        assert!(removable(&prototype));
        assert!(!Arc::ptr_eq(
            &a.lock().unwrap().scope,
            &b.lock().unwrap().scope
        ));
    }
    #[test]
    fn class_c_auto_reset_allows_ending_phase_and_guards_armed_or_disabled() {
        let mut room = crate::room::Room::default();
        let member_key = room.enter(1, 10, true).unwrap();
        room.members.get_mut(&1).unwrap().character = Some(4000);
        let _ = member_key;
        let member = &room.members[&1];
        let allowed_rules = rules::RoomRules {
            allow_class_c_characters: true,
            ..Default::default()
        };
        let disabled_rules = rules::RoomRules::default();
        let ending = Phase::Ending {
            round: 1,
            refreshed: std::collections::BTreeSet::new(),
        };
        let armed = Phase::Armed { round: 1 };
        assert!(Session::is_class_c_auto_reset(
            &allowed_rules,
            &Phase::Idle,
            member,
            0
        ));
        assert!(Session::is_class_c_auto_reset(
            &allowed_rules,
            &ending,
            member,
            0
        ));
        assert!(!Session::is_class_c_auto_reset(
            &allowed_rules,
            &armed,
            member,
            0
        ));
        assert!(!Session::is_class_c_auto_reset(
            &disabled_rules,
            &ending,
            member,
            0
        ));
    }
}

#[cfg(test)]
#[path = "room_io_life_tests.rs"]
mod life_action_integration_tests;

#[cfg(test)]
#[path = "room_io_f1b_extended_tests.rs"]
mod f1b_extended_integration_tests;

#[cfg(test)]
#[path = "room_io_f1b_aux_tests.rs"]
mod room_io_f1b_aux_tests;
#[cfg(test)]
#[path = "room_io_f1b_remote_tests.rs"]
mod room_io_f1b_remote_tests;

#[cfg(test)]
#[path = "room_io_f1b_remote_drill_tests.rs"]
mod room_io_f1b_remote_drill_tests;

#[cfg(test)]
#[path = "room_io_f1e_tests.rs"]
mod room_io_f1e_tests;

#[cfg(test)]
#[path = "room_io_f1e_scripts_tests.rs"]
mod room_io_f1e_scripts_tests;

#[cfg(test)]
#[path = "room_io_f1d_vehicles_tests.rs"]
mod room_io_f1d_vehicles_tests;

#[cfg(test)]
#[path = "room_io_f1c_classc_tests.rs"]
mod room_io_f1c_classc_tests;

#[cfg(test)]
#[path = "room_io_item_tests.rs"]
mod item_policy_integration_tests;

#[cfg(test)]
#[path = "room_io_chat_tests.rs"]
mod chat_integration_tests;

#[cfg(test)]
mod p532_crash_hunter_tests {
    use super::*;

    fn full_game_two_player_room() -> (Shared, Session, Session) {
        let shared = registry_foundation_tests::empty(0x63);
        {
            let mut rt = shared.lock().unwrap();
            rt.rules.c2_c3.utilities = true;
            rt.rules.departure = DeparturePolicy::ContinuePlayers;
            rt.model.set_player_round();
            rt.bodies.insert(Template::Listing91, vec![0; 4]);
            rt.bodies.insert(Template::Map117, vec![0x5a]);
            let template = crate::account_bridge::local::native::fixtures::PLAYER;
            let body: Vec<u8> = (0..template.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&template[i..i + 2], 16).unwrap())
                .collect();
            let mut body2 = body.clone();
            body2[1..5].copy_from_slice(&kr_wire::write_uint(2, Width::U32).unwrap());
            rt.players.insert(1, packet(106, body));
            rt.players.insert(2, packet(106, body2));
        }
        let host = Session::open(&shared, 1, 11).unwrap();
        let guest = Session::open(&shared, 2, 22).unwrap();
        {
            let mut rt = shared.lock().unwrap();
            let a = rt.model.enter(1, 11, true).unwrap();
            let b = rt.model.enter(2, 22, false).unwrap();
            rt.model.setup(a).unwrap();
            rt.model.setup(b).unwrap();
            rt.requested.insert(a);
            rt.requested.insert(b);
        }
        (shared, host, guest)
    }

    #[test]
    fn full_game_waiting_room_duplicate_585_from_shop_does_not_disconnect() {
        let (_shared, mut host, mut guest) = full_game_two_player_room();
        while host.inbox.try_recv().is_ok() {}
        while guest.inbox.try_recv().is_ok() {}
        // Entering Shop from Waiting Room (Stage 12 -> Stage 14 -> Stage 12) sends zero585 again.
        let setup585 = kr_wire::write_uint(0, Width::U32).unwrap();
        for _ in 0..3 {
            host.packet(585, &setup585)
                .expect("waiting-room shop 585 must not disconnect client");
            let mut saw_own106 = false;
            let mut saw_peer106 = false;
            let mut saw_map117 = false;
            while let Ok(batch) = host.inbox.try_recv() {
                for (lbl, _) in &batch.packets {
                    if lbl == "own106" {
                        saw_own106 = true;
                    } else if lbl == "peer106" {
                        saw_peer106 = true;
                    } else if lbl == "map117" {
                        saw_map117 = true;
                    }
                }
            }
            assert!(
                saw_own106 && saw_peer106 && saw_map117,
                "duplicate 585 from Shop must re-sync waiting room slots & map to caller"
            );
            assert!(
                guest.inbox.try_recv().is_err(),
                "re-sync must only target the returning caller"
            );
        }
    }

    #[test]
    fn full_game_active_battle_exit_202_returns_to_lobby_and_notifies_peer() {
        let (shared, mut host, mut guest) = full_game_two_player_room();
        // Drain waiting setup batches.
        while host.inbox.try_recv().is_ok() {}
        while guest.inbox.try_recv().is_ok() {}
        // Guest ready, host starts round -> Phase::Loading -> both ack 99 -> Phase::Armed.
        {
            let mut rt = shared.lock().unwrap();
            let gkey = rt.model.members[&2].key;
            let hkey = rt.model.members[&1].key;
            rt.model.choose(gkey, None, Some(1)).unwrap();
            rt.model.ready(gkey).unwrap();
            let round = rt.model.begin(hkey).unwrap();
            rt.model.ack(hkey, round).unwrap();
            assert!(rt.model.ack(gkey, round).unwrap());
            assert!(matches!(rt.model.phase, Phase::Armed { .. }));
        }
        // Build valid 1-actor C->S 202 exit packet and send mid-battle!
        let mut exit202 = Vec::with_capacity(22);
        exit202.extend(kr_wire::write_uint(0, Width::U8).unwrap());
        exit202.extend(kr_wire::write_uint(1, Width::U8).unwrap());
        exit202.extend([0u8; 20]);
        host.packet(202, &exit202).expect(
            "mid-battle C->S 202 exit must return to lobby cleanly instead of disconnecting",
        );
        let host_batch = host
            .inbox
            .try_recv()
            .expect("departing host receives lobby return batch");
        assert!(
            host_batch.packets.iter().any(|(a, _)| a == "return241"),
            "expected return241 in host batch"
        );
        let guest_batch = guest
            .inbox
            .try_recv()
            .expect("remaining peer receives departure170");
        assert!(
            guest_batch
                .packets
                .iter()
                .any(|(a, _)| a == "departure170-19"),
            "expected departure170-19 for remaining peer"
        );
        assert!(!host.is_active_member());
        assert!(guest.is_active_member());
    }

    #[test]
    fn full_game_authentic_bomb_fuse_and_result_settle_timing() {
        let mut room = Room::with_allocation(2, rules::SlotAllocation::FirstVacant).unwrap();
        room.round_roster = rules::RoundRoster::Players;
        room.full_game_fast_timing = true;
        room.bombs.set_fuse_ms(2900);
        assert_eq!(room.settle_window(), Duration::from_millis(2500));

        let a = room.enter(1, 11, true).unwrap();
        let b = room.enter(2, 22, false).unwrap();
        room.setup(a).unwrap();
        room.setup(b).unwrap();
        room.choose(a, None, Some(0)).unwrap();
        room.choose(b, None, Some(3)).unwrap();
        room.ready(b).unwrap();
        let round = room.begin(a).unwrap();
        room.ack(a, round).unwrap();
        assert!(room.ack(b, round).unwrap());

        let mut raw_118 = Vec::with_capacity(22);
        for (val, width) in [
            (
                u64::from(crate::room::wire_key(round).unwrap()),
                kr_wire::Width::U32,
            ),
            (0, kr_wire::Width::U8),
            (0, kr_wire::Width::U8),
            (1, kr_wire::Width::U32),
            (6, kr_wire::Width::U8),
            (4, kr_wire::Width::U8),
            (1, kr_wire::Width::U8),
            (0, kr_wire::Width::U8),
            (0, kr_wire::Width::U8),
            (0, kr_wire::Width::U8),
            (2, kr_wire::Width::U8),
            (1, kr_wire::Width::U32),
            (0, kr_wire::Width::U8),
        ] {
            raw_118.extend_from_slice(&kr_wire::write_uint(val, width).unwrap());
        }
        let req = crate::bombs::Request::parse_with_remote(&raw_118, false).unwrap();
        let ticket = room
            .bombs
            .place(round, a, 0, &req, &[a, b], 1)
            .unwrap()
            .unwrap();
        let action = kr_wire::kr00967::BombAction119 {
            motion: kr_wire::kr00967::BombMotion162 {
                context: 0,
                slot: 0,
                selector: 6,
                bomb_id: ticket.id,
                source_row: 6,
                source_column: 4,
                target_row: 6,
                target_column: 5,
            },
            opaque_tail: [1000, 3],
        };
        assert!(
            room.bombs
                .move_shoe(round, a, 0, action, Instant::now())
                .is_ok(),
            "shoe kick must remain allowed under authentic 2900ms full-game fuse"
        );
        room.bombs.finish();

        let at = Instant::now();
        let trap = crate::life::Report {
            subtype: 17,
            slot: 1,
            tick: 99,
            digest: "d17".into(),
            forward: None,
        };
        let death = crate::life::Report {
            subtype: 19,
            slot: 1,
            tick: 100,
            digest: "d19".into(),
            forward: None,
        };
        let surv = crate::life::Report {
            subtype: 21,
            slot: 0,
            tick: 101,
            digest: "s21".into(),
            forward: None,
        };
        room.members
            .get_mut(&2)
            .unwrap()
            .life
            .apply(1, &trap, at, None);
        room.members
            .get_mut(&2)
            .unwrap()
            .life
            .apply(1, &death, at, None);
        room.members.get_mut(&1).unwrap().life.apply(
            0,
            &surv,
            at + Duration::from_millis(500),
            None,
        );
        assert_eq!(
            crate::four_results::outcome(&room, at + Duration::from_millis(2499)),
            None
        );
        assert_eq!(
            crate::four_results::outcome(&room, at + Duration::from_millis(2500)),
            Some(crate::four_results::Outcome::Team(0))
        );
    }
}
