//! Fixed-room adapters with bounded recipient queues and membership fences.
mod bomb_actions;
mod departures;
mod match_items;
#[cfg(test)]
mod monster_spawn_tests;
mod monsters;
mod player_choices;
mod runtime;
#[cfg(test)]
pub(super) use runtime::special_mode_for_map_name;
mod session_lifecycle;
mod session_packets;
mod setup;
#[cfg(test)]
mod stage_clear_tests;

use monsters::{F3_MONHOST_MAX_PAYLOAD, f3_monhost_132, is_f3_probe_opcode, is_f3_pve_map};
#[cfg(test)]
use monsters::{
    f3_delegate_only_204, f3_spawn_203_204_at, f3_spawn_pos_and_boss_hp, f3_spawn_selector_and_key,
    map_monsters,
};

use super::{ActorProfile, LobbyPacketPin, Reply};
use crate::bombs;
use crate::room_packets::{Template, normalize_legacy, packet};
use crate::{
    f2_inround_bridge::SpecialMode,
    f3_stage_progression::StageClearRun,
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
    /// `kr_compat` preserves the measured KR catalog. `kr_seeded` permutes
    /// hidden kinds deterministically per round while the server remains the
    /// authority for the resolved floor.
    #[serde(default)]
    pub(crate) item_layout: pickups::ItemLayout,
    /// Optional operator-controlled base for deterministic seeded layouts.
    /// The round number and selected-map revision are mixed in at runtime.
    #[serde(default)]
    pub(crate) item_seed: u64,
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
    /// Opt-in measured CP201 capacity1/2/1/1, power1, BnbEmu-aligned 2.6 s fuse.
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
        .filter(|&slot| {
            runtime.model.slot_available(slot as u8) && runtime.model.allows_side(slot as u8, true)
        })
        .count();
    let mut open_slots = max_add.min(available_slots);
    let mut member_teams: Vec<(u8, u32, u8)> = runtime
        .model
        .members
        .values()
        .map(|m| (m.slot, m.key.identity, m.team))
        .collect();
    member_teams.sort_by_key(|&(slot, _, _)| slot);
    if runtime.model.waiting.ai_battle {
        let humans = member_teams.partition_point(|&(slot, _, _)| slot < 4);
        open_slots = open_slots.min(humans.saturating_sub(member_teams.len() - humans));
    }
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
        ai_battle: runtime.model.waiting.ai_battle,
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
    let exploding_boxes = runtime.model.terrain.as_ref().map_or_else(
        || vec![0; usize::from(width) * usize::from(height)],
        |t| t.bot_exploding_boxes(),
    );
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
        exploding_boxes,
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
    OutcomeReturn(Membership, u64),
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
    pub script_blast_complete: Option<(u64, u32, Membership)>,
    script_blast_partner: Option<Membership>,
    pub life_complete: Option<(Membership, u64, String, Membership)>,
    pub outcome_complete: Option<(Membership, u64)>,
    outcome_partner: Option<Membership>,
    pub abort_return_complete: Option<(Membership, u64)>,
    pub departure_complete: Option<(Membership, Membership, u64)>,
}
pub(crate) struct CustomMapRoomSelection<'a> {
    pub wire_id: u32,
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
    item_layout: pickups::ItemLayout,
    item_seed: u64,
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
    pub(crate) selected_map_is_random: bool,
    pub(crate) soft_guard_ignored: Option<(&'static str, u32, usize, Option<u16>)>,
    pub(crate) soft_guard_hex: Option<String>,
    pub(crate) soft_guard_detail: Option<String>,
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
    model.emu_item_timing = rules.c2_c3.utilities;
    model.bombs.set_fuse_ms(bombs::DEFAULT_BOMB_FUSE_MS);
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
        item_layout: cfg.item_layout,
        item_seed: cfg.item_seed,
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
    model.emu_item_timing = rules.c2_c3.utilities;
    model.bombs.set_fuse_ms(bombs::DEFAULT_BOMB_FUSE_MS);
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
        item_layout: source.item_layout,
        item_seed: source.item_seed,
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
        let result = next.settle_f2_special_mode(round, sequence, Some(winner), room.selector)?;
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
    room.model.waiting.ai_battle = selected == Some(16) && room.maps.is_some();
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
    full_idle_side(shared, local_count, false)
}
pub(crate) fn full_idle_side(shared: &Shared, local_count: usize, bot: bool) -> io::Result<bool> {
    let runtime = shared.lock().map_err(|_| err("room unavailable"))?;
    Ok(runtime.model.phase == Phase::Idle && !runtime.has_vacancy_on_side(local_count, bot))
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
mod tests;

#[cfg(test)]
mod four_abort_tests;

#[cfg(test)]
mod eight_baseline_tests;

#[cfg(test)]
mod ninth_probe_tests;

#[cfg(test)]
pub(crate) mod registry_foundation_tests;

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
#[path = "room_io_item_timing_tests.rs"]
mod item_timing_integration_tests;

#[cfg(test)]
mod p532_crash_hunter_tests;
