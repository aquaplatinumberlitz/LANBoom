//! Bounded room model. Policy, not original KR authority.
//! Wire adapters reference CP028/034/035/229/230; no gameplay is implemented here.
//! Generation arguments fence internal work; raw585/99 lack a measured visit/round token.
//! Passing a current generation cannot prove an old wire ACK was rejected.
mod f2_special;

use crate::rules::SlotAllocation;
pub use f2_special::F2SpecialResult;
pub(crate) use f2_special::is_f2_inround_opcode;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};
// KR 00967 FxMap MonGolem01: object order is significant. The first four
// minigolems have noInfluenceGameEnd; each of the other 18 has one HP.
pub(crate) const GOLEM_COUNT: u16 = 22;
pub(crate) const WARS_HP: u8 = 10;
// KR 00967 F1AEA0: default HUD on the supported maps. FxMap playTime
// alone does not select the conditional five-minute clock.
pub(crate) const MONSTER_CLOCK_MS: u32 = 120_000;

#[derive(Clone, Debug)]
pub(crate) enum MonsterObjective {
    SingleWave { remaining: u32, required: u32 },
    Wars,
    SnowBear { hp: [u8; 21] },
}

impl MonsterObjective {
    pub(crate) fn snow_bear() -> Self {
        // MonSnowBear07 packs three columns in start order: five enemies
        // with three HP each, then two listeners that cannot take damage.
        Self::SnowBear {
            hp: std::array::from_fn(|id| if id % 7 < 5 { 3 } else { 0 }),
        }
    }

    // One HP per object, IDs in FxMap order. Optional objects can still be removed.
    pub(crate) fn single_wave(count: u16, optional_prefix: u16) -> Self {
        assert!(optional_prefix < count && count <= 32);
        let remaining = u32::MAX >> (32 - count);
        Self::SingleWave {
            remaining,
            required: remaining & (u32::MAX << optional_prefix),
        }
    }
}

/// Backend/session player identity. Slot indexes are allocated separately.
pub type PlayerId = u32;

/// CP213 fixed operator layouts; not a client team-selection protocol.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
pub enum EightTeamLayout {
    #[default]
    #[serde(rename = "4v4")]
    Balanced,
    #[serde(rename = "1v7")]
    OneSeven,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Membership {
    pub identity: PlayerId,
    pub connection: u64,
    pub visit: u64,
}
#[derive(Clone, Debug)]
pub struct Member {
    pub key: Membership,
    pub slot: u8,
    pub team: u8,
    pub character: Option<u16>,
    pub(crate) item_stats: Option<crate::characters::Stats>,
    pub(crate) punch: bool,
    pub(crate) shoe: bool,
    pub ready: bool,
    pub setup: bool,
    late_after_abort: u16,
    opaque123: u16,
    opaque167: u16,
    bomb_reports122: u8,
    // Visit budget, deliberately not reset by Start or round completion.
    diagnostic59: u8,
    opaque142: u16,
    pub(crate) loading79: bool,
    pub(crate) life: crate::life::Player,
    pub(crate) accessories: kr_wire::kr00967::SlotAccessoryPacket,
    pub(crate) fanfare: Option<u16>,
    pub(crate) id_deco: u32,
    pub(crate) pending_team: Option<u8>,
    pub(crate) pending_character: Option<u16>,
    pub(crate) pending_ready: bool,
    pub(crate) pet: Option<kr_wire::kr00967::PetInfo>,
    pub(crate) level: u16,
    pub(crate) bot_carried_needle: bool,
    pub(crate) item_timing: crate::item_timing::State,
}
/// Frozen admission/choice rows for one round, independent of live membership.
/// A departed transport never remains a command owner merely to retain a rank row.
#[derive(Clone, Debug)]
pub(crate) struct Participant {
    pub member: Member,
    pub departed: Option<std::time::Instant>,
    // One credit per victim, retained through departures and reset at Start.
    eliminated_by: Option<u8>,
    pending: BTreeSet<Membership>,
}

#[cfg(test)]
mod participant_departure_tests {
    use super::*;
    use std::time::{Duration, Instant};
    #[test]
    fn departures_keep_original_rank_rows_prune_targets_and_fence_next_round() {
        let mut room = Room::with_allocation(8, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        let mut keys = Vec::new();
        for id in [70000, 42, 503, 88] {
            let key = room.enter(id, u64::from(id), keys.is_empty()).unwrap();
            room.setup(key).unwrap();
            room.choose(key, Some(0), None).unwrap();
            room.choose(key, None, Some(if keys.len() < 2 { 0 } else { 3 }))
                .unwrap();
            keys.push(key);
        }
        for key in &keys[1..] {
            room.ready(*key).unwrap();
        }
        let round = room.begin(keys[0]).unwrap();
        for key in &keys {
            room.ack(*key, round).unwrap();
        }
        let now = Instant::now();
        room.depart_player(keys[3], now).unwrap();
        assert!(!room.current(keys[3]));
        assert_eq!(room.phase, Phase::Armed { round });
        assert_eq!(room.participants.len(), 4);
        assert!(room.valid_round_roster());
        assert!(room.departure_deliverable(keys[3], keys[2], round));
        room.depart_player(keys[2], now).unwrap();
        assert!(!room.departure_deliverable(keys[3], keys[2], round));
        assert!(room.depart_player(keys[2], now).is_err());
        let report = crate::life::Report {
            subtype: 21,
            slot: 0,
            tick: 100,
            digest: "survivor-current".into(),
            forward: None,
        };
        room.members.get_mut(&keys[0].identity).unwrap().life.apply(
            0,
            &report,
            now + Duration::from_secs(1),
            None,
        );
        assert_eq!(
            crate::four_results::winner(&room, now + Duration::from_secs(8)),
            None
        );
        for source in &keys[2..] {
            for recipient in &keys[..2] {
                room.departure_delivered(*source, *recipient, round)
                    .unwrap();
            }
        }
        assert!(!room.departure_pending());
        assert!(room.departure_delivered(keys[3], keys[0], round).is_err());
        assert_eq!(
            crate::four_results::winner(&room, now + Duration::from_secs(8)),
            Some(0)
        );
        room.end(round).unwrap();
        for key in &keys[..2] {
            room.refreshed(*key, round).unwrap();
        }
        assert_eq!(room.phase, Phase::Idle);
        assert!(room.begin(keys[0]).is_err()); // One team cannot start a new round.
        room.choose(keys[1], None, Some(3)).unwrap();
        room.ready(keys[1]).unwrap();
        let next = room.begin(keys[0]).unwrap();
        assert!(next > round);
        assert_eq!(room.participants.len(), 2);
        assert!(!room.departure_deliverable(keys[3], keys[0], next));
        assert!(room.departure_delivered(keys[3], keys[0], round).is_err());
        assert!(!room.deliverable(keys[0], Some(round)));
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Loading {
        round: u64,
        roster: Vec<Membership>,
        loaded: BTreeSet<Membership>,
    },
    Armed {
        round: u64,
    },
    Ending {
        round: u64,
        refreshed: BTreeSet<Membership>,
    },
}
/// Waiting-room settings travel with the cloned model so membership changes
/// and recipient queue reservations can commit together.
#[derive(Clone, Default)]
pub(crate) struct WaitingRoom {
    pub mode: Option<u8>,
    pub password: Vec<u8>,
    pub closed: u16,
    pub ai_slot: Option<u8>,
    pub ai_battle: bool,
    pub vote: Option<KickVote>,
    pub random_map: bool,
    pub random_theme_gt1: Option<u8>,
    pub no_items: bool,
    pub listing_changes: Option<tokio::sync::watch::Sender<u64>>,
}

impl std::fmt::Debug for WaitingRoom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WaitingRoom")
            .field("mode", &self.mode)
            .field("closed", &self.closed)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub(crate) struct KickVote {
    pub target: Membership,
    pub electorate: BTreeSet<Membership>,
    pub yes: BTreeSet<Membership>,
    pub answered: BTreeSet<Membership>,
    pub deadline: std::time::Instant,
}

#[derive(Clone, Debug)]
pub(crate) struct ScriptBlast {
    ids: Vec<u16>,
    pending: BTreeSet<Membership>,
}
#[derive(Clone, Debug)]
pub struct Room {
    pub members: BTreeMap<PlayerId, Member>,
    pub host: Option<PlayerId>,
    pub phase: Phase,
    visit: u64,
    round: u64,
    epochs: Option<std::sync::Arc<crate::round_epochs::RoundEpochs>>,
    aborted: Option<(u64, Vec<Membership>)>,
    pub(crate) pickups: crate::pickups::Round,
    pub(crate) bombs: crate::bombs::Ledger,
    pub(crate) script_events: usize,
    script_blasts: BTreeMap<(u64, u32), ScriptBlast>,
    next_script_blast_seq: u32,
    shop_return_guard_until: Option<std::time::Instant>,
    capacity: usize,
    pub(crate) round_roster: crate::rules::RoundRoster,
    allocation: SlotAllocation,
    fixed_teams: Vec<u8>,
    pub(crate) allow_coop_single_team_start: bool,
    solo_mode: Option<u8>,
    pub(crate) custom_map_spawns: Option<usize>,
    pub(crate) custom_map_id: Option<u32>,
    pub(crate) free_multi_team: bool,
    pub(crate) waiting: WaitingRoom,
    pub(crate) stage_maps: std::sync::Arc<[crate::f3_stage_progression::StageClearMap]>,
    pub(crate) stage_clear: Option<crate::f3_stage_progression::StageClearRun>,
    pub(crate) emit_f3_monhost_132: bool,
    pub(crate) emit_f3_spawn_203_204: bool,
    f3_observed_frames: usize,
    f3_spawn_payload_bytes: usize,
    f3_boss_hp: Option<u8>,
    pub(crate) monsters: Option<MonsterObjective>,
    pub(crate) coop_victory: Option<std::time::Instant>,
    enable_f2_special_mode_authority: bool,
    f2_special: Option<f2_special::F2SpecialRound>,
    previous_role_carrier: Option<Membership>,
    captain_round: Option<f2_special::CaptainRound>,
    captain_successor: Option<(Membership, u8)>,
    pub(crate) hidden_catch: Option<crate::hidden_catch::HiddenCatchRoomState>,
    sealed_abort: bool,
    pub(crate) bomb_capacity: Vec<usize>,
    pub(crate) terrain: Option<crate::terrain::Terrain>,
    pub(crate) last_blast: Option<std::time::Instant>,
    pub(crate) armed_at: Option<std::time::Instant>,
    pub(crate) pvp_draw_after: std::time::Duration,
    pub(crate) participants: BTreeMap<Membership, Participant>,
    pub(crate) full_game_fast_timing: bool,
    /// Opt-in `source=emu_choice` active-item temporal locks (shield overlap,
    /// dart cooldown, spring airborne, post-rescue release lock). Kept separate
    /// from existing LANBoom pickup/charge contracts.
    pub(crate) emu_item_timing: bool,
    /// Bounded server-side sync telemetry (`source=emu_choice`, no invented KR op 149).
    pub(crate) sync_audit: crate::battle_telemetry::SyncAuditLog,
    pub(crate) lucci_towers: crate::lucci_towers::LucciTowerRound,
    pub(crate) lucci_round_go_at: Option<std::time::Instant>,
    /// Members that requested the result return before the delayed native
    /// `return180` batch became due.
    outcome_returns_requested: BTreeSet<Membership>,
}
impl Default for Room {
    fn default() -> Self {
        Self {
            members: BTreeMap::new(),
            host: None,
            phase: Phase::Idle,
            visit: 0,
            round: 0,
            epochs: None,
            aborted: None,
            pickups: crate::pickups::Round::default(),
            bombs: crate::bombs::Ledger::default(),
            script_events: 0,
            script_blasts: BTreeMap::new(),
            next_script_blast_seq: 0,
            shop_return_guard_until: None,
            capacity: 2,
            round_roster: crate::rules::RoundRoster::Full,
            allocation: SlotAllocation::LegacyIdentity,
            fixed_teams: vec![0, 1],
            allow_coop_single_team_start: false,
            solo_mode: None,
            custom_map_spawns: None,
            custom_map_id: None,
            free_multi_team: false,
            waiting: WaitingRoom::default(),
            stage_maps: Default::default(),
            stage_clear: None,
            emit_f3_monhost_132: false,
            emit_f3_spawn_203_204: false,
            f3_observed_frames: 0,
            f3_spawn_payload_bytes: 0,
            f3_boss_hp: None,
            monsters: None,
            coop_victory: None,
            enable_f2_special_mode_authority: false,
            f2_special: None,
            previous_role_carrier: None,
            captain_round: None,
            captain_successor: None,
            hidden_catch: None,
            sealed_abort: false,
            bomb_capacity: crate::rules::default_bomb_capacity(2),
            terrain: None,
            last_blast: None,
            armed_at: None,
            pvp_draw_after: crate::four_results::PVP_ROUND_TIMEOUT_DRAW,
            participants: BTreeMap::new(),
            full_game_fast_timing: false,
            emu_item_timing: false,
            sync_audit: crate::battle_telemetry::SyncAuditLog::default(),
            lucci_towers: crate::lucci_towers::LucciTowerRound::default(),
            lucci_round_go_at: None,
            outcome_returns_requested: BTreeSet::new(),
        }
    }
}
impl Room {
    /// Explicit diagnostic profiles measured at CP235/200. Not general admission.
    #[cfg(test)]
    pub(crate) fn with_capacity(capacity: usize) -> io::Result<Self> {
        Self::with_allocation(capacity, SlotAllocation::LegacyIdentity)
    }
    pub(crate) fn with_allocation(capacity: usize, allocation: SlotAllocation) -> io::Result<Self> {
        if !(2..=8).contains(&capacity)
            || (allocation == SlotAllocation::LegacyIdentity && !matches!(capacity, 2 | 4 | 8))
        {
            return Err(io::Error::other("unsupported diagnostic room capacity"));
        }
        Ok(Self {
            capacity,
            allocation,
            fixed_teams: (0..capacity).map(|slot| (slot % 2) as u8).collect(),
            bomb_capacity: crate::rules::default_bomb_capacity(capacity),
            ..Self::default()
        })
    }
    pub(crate) fn set_allocation(&mut self, allocation: SlotAllocation) -> io::Result<()> {
        if !self.members.is_empty() || self.phase != Phase::Idle {
            return Err(io::Error::other("slot allocation requires pristine room"));
        }
        self.allocation = allocation;
        Ok(())
    }
    pub(crate) fn capacity(&self) -> usize {
        self.capacity
    }
    /// Result settle window after the last player death before emitting `S->C 175`.
    /// Full-game mode matches BnbEmu `DEFAULT_ONLINE_GAME_OVER_DELAY_MS` (`1.0s`);
    /// legacy diagnostic tests retain the measured `8s` CP242 baseline.
    pub(crate) fn settle_window(&self) -> std::time::Duration {
        if self.full_game_fast_timing {
            std::time::Duration::from_millis(1000)
        } else {
            std::time::Duration::from_secs(8)
        }
    }
    /// Opt into an eligible solo mode on a pristine player room. Tutorial
    /// additionally requires the caller to supply a verified 1/1 map game type.
    pub fn set_solo_start_mode(&mut self, mode: u8, game_type: Option<u16>) -> io::Result<()> {
        if !self.player_round()
            || self.phase != Phase::Idle
            || !self.members.is_empty()
            || !kr_wire::kr00967::is_solo_start_room_mode(mode)
            || game_type.is_some_and(|ty| matches!(ty, 137 | 158 | 159 | 175 | 243))
            || (mode == 15 && !game_type.is_some_and(kr_wire::kr00967::is_solo_game_type))
        {
            return Err(io::Error::other("invalid solo start policy"));
        }
        self.solo_mode = Some(mode);
        Ok(())
    }

    pub(crate) fn allows_solo_start(&self) -> bool {
        self.solo_mode.is_some()
    }

    pub(crate) fn enable_custom_map_solo_start(&mut self, spawn_count: usize) {
        self.custom_map_spawns = Some(spawn_count);
        if self.player_round() && self.phase == Phase::Idle && self.solo_mode.is_none() {
            self.solo_mode = Some(15);
        }
    }

    pub(crate) fn clear_custom_map_solo_start(&mut self, waiting_mode: Option<u8>) {
        self.custom_map_spawns = None;
        self.custom_map_id = None;
        if waiting_mode.is_none_or(|m| m == 0) && self.solo_mode == Some(15) {
            self.solo_mode = None;
        }
    }

    pub(crate) fn solo_round(&self) -> bool {
        self.allows_solo_start() && self.participants.len() == 1
    }

    // Admission uses the current recipients. The match journal must still
    // settle both original participants when a co-op teammate has left.
    pub(crate) fn single_bomb_recipient(&self) -> bool {
        self.solo_round() || (self.members.len() == 1 && self.coop_single_team_round_active())
    }

    pub(crate) fn reset_for_next_stage(&mut self, round: u64, boss_hp: u8) {
        self.bombs.begin(round);
        self.set_f3_boss_hp(Some(boss_hp));
        self.last_blast = None;
        self.armed_at = Some(std::time::Instant::now());
        self.script_events = 0;
        self.script_blasts.clear();
        self.next_script_blast_seq = 0;
        self.f3_observed_frames = 0;
        self.f3_spawn_payload_bytes = 0;
        for member in self.members.values_mut() {
            member.life.begin();
            member.punch = false;
            member.shoe = false;
            member.item_timing.reset();
        }
    }

    pub(crate) fn ai_sides_ready(&self) -> bool {
        let humans = self.members.values().filter(|m| m.slot < 4).count();
        humans > 0
            && humans * 2 == self.members.len()
            && self
                .members
                .values()
                .all(|m| m.team == if m.slot < 4 { 0 } else { 3 })
    }

    pub(crate) fn allows_side(&self, slot: u8, bot: bool) -> bool {
        !self.waiting.ai_battle || (slot >= 4) == bot
    }

    pub(crate) fn slot_available(&self, slot: u8) -> bool {
        usize::from(slot) < self.capacity
            && self.waiting.closed & (1 << slot) == 0
            && self.waiting.ai_slot != Some(slot)
            && !self.members.values().any(|m| m.slot == slot)
    }

    pub(crate) fn host_utility(&self, key: Membership) -> io::Result<()> {
        if self.phase != Phase::Idle
            || !self.current(key)
            || self.host != Some(key.identity)
            || !self.members[&key.identity].setup
            || self.sealed_abort
        {
            return Err(io::Error::other("room utility requires a loaded idle host"));
        }
        Ok(())
    }

    pub(crate) fn set_slot_enabled(
        &mut self,
        key: Membership,
        slot: u8,
        enabled: bool,
    ) -> io::Result<()> {
        self.host_utility(key)?;
        if usize::from(slot) >= self.capacity
            || self.waiting.ai_slot == Some(slot)
            || self.members.values().any(|m| m.slot == slot)
        {
            return Err(io::Error::other(
                "slot toggle requires an unoccupied room slot",
            ));
        }
        if enabled {
            self.waiting.closed &= !(1 << slot);
        } else {
            self.waiting.closed |= 1 << slot;
        }
        Ok(())
    }

    pub(crate) fn balanced_free_buckets(&self) -> bool {
        let mut buckets = BTreeMap::<_, usize>::new();
        for member in self.members.values() {
            *buckets.entry(member.team).or_default() += 1;
        }
        buckets.len() >= 2 && buckets.values().all(|n| Some(n) == buckets.values().next())
    }

    pub fn set_allow_coop_single_team_start(&mut self, allow: bool) {
        self.allow_coop_single_team_start = allow;
    }
    pub fn set_emit_f3_monhost_132(&mut self, allow: bool) {
        self.emit_f3_monhost_132 = allow;
    }
    pub fn emit_f3_monhost_132(&self) -> bool {
        self.emit_f3_monhost_132
    }
    pub fn validate_emit_f3_monhost_132(&self) -> io::Result<()> {
        if self.emit_f3_monhost_132 && !self.allow_coop_single_team_start {
            return Err(io::Error::other(
                "emit_f3_monhost_132 requires allow_coop_single_team_start",
            ));
        }
        if self.emit_f3_monhost_132 && !self.player_round() {
            return Err(io::Error::other(
                "emit_f3_monhost_132 requires player_round",
            ));
        }
        Ok(())
    }

    pub fn set_emit_f3_spawn_203_204(&mut self, allow: bool) {
        self.emit_f3_spawn_203_204 = allow;
    }
    pub fn emit_f3_spawn_203_204(&self) -> bool {
        self.emit_f3_spawn_203_204
    }
    pub fn validate_emit_f3_spawn_203_204(&self) -> io::Result<()> {
        if self.emit_f3_spawn_203_204 && !self.allow_coop_single_team_start {
            return Err(io::Error::other(
                "emit_f3_spawn_203_204 requires allow_coop_single_team_start",
            ));
        }
        if self.emit_f3_spawn_203_204 && !self.player_round() {
            return Err(io::Error::other(
                "emit_f3_spawn_203_204 requires player_round",
            ));
        }
        Ok(())
    }

    fn record_f3_frame(&mut self) -> Option<usize> {
        const FRAME_BUDGET: usize = 256;
        if self.f3_observed_frames >= FRAME_BUDGET {
            return None;
        }
        self.f3_observed_frames += 1;
        Some(self.f3_observed_frames)
    }

    pub fn observe_f3_monhost_frame(&mut self, key: Membership) -> io::Result<usize> {
        if !self.emit_f3_monhost_132 {
            return Err(io::Error::other("F3 MonHost 132 is disabled"));
        }
        if !self.current(key) || !matches!(self.phase, Phase::Armed { .. }) {
            return Err(io::Error::other("F3 MonHost frame outside armed round"));
        }
        self.record_f3_frame()
            .ok_or_else(|| io::Error::other("F3 MonHost frame budget exhausted"))
    }

    /// Observe opaque probe traffic from any current member without granting authority.
    /// Stop recording at the per-round limits while keeping the session connected.
    pub fn observe_f3_spawn_frame(
        &mut self,
        key: Membership,
        payload_len: usize,
    ) -> io::Result<Option<usize>> {
        const BYTE_BUDGET: usize = 4096;
        if !self.emit_f3_spawn_203_204 {
            return Err(io::Error::other("F3 spawn probe is disabled"));
        }
        if !self.current(key) {
            return Err(io::Error::other("stale F3 spawn probe membership"));
        }
        if !matches!(self.phase, Phase::Armed { .. })
            || payload_len > BYTE_BUDGET - self.f3_spawn_payload_bytes
        {
            return Ok(None);
        }
        let frame = self.record_f3_frame();
        if frame.is_some() {
            self.f3_spawn_payload_bytes += payload_len;
        }
        Ok(frame)
    }

    /// Initialize opt-in co-op boss HP and clear any previous victory timestamp.
    pub(crate) fn set_f3_boss_hp(&mut self, hp: Option<u8>) {
        self.monsters = None;
        self.f3_boss_hp = hp;
        self.coop_victory = None;
    }

    pub(crate) fn monster_timeout(&self, now: std::time::Instant) -> bool {
        // Initial play is queued one second after arm.
        self.monsters.is_some()
            && self.armed_at.is_some_and(|start| {
                now.saturating_duration_since(start)
                    >= std::time::Duration::from_millis(u64::from(MONSTER_CLOCK_MS) + 1000)
            })
    }

    /// Return true only when this report removes an actual map object.
    pub(crate) fn monster_hit(&mut self, id: u16, now: std::time::Instant) -> bool {
        if !self.coop_single_team_round_active()
            || !matches!(self.phase, Phase::Armed { .. })
            || self.coop_victory.is_some()
            || self.monster_timeout(now)
            || self.members.values().all(|m| m.life.death.is_some())
        {
            return false;
        }
        match &mut self.monsters {
            Some(MonsterObjective::SingleWave {
                remaining,
                required,
            }) if id < 32 => {
                let bit = 1 << id;
                if *remaining & bit == 0 {
                    return false;
                }
                *remaining &= !bit;
                if *remaining & *required == 0 {
                    self.coop_victory = Some(now);
                }
                true
            }
            Some(MonsterObjective::SnowBear { hp }) => {
                let Some(life) = hp.get_mut(usize::from(id)).filter(|hp| **hp > 0) else {
                    return false;
                };
                *life -= 1;
                // Removing a starting enemy does not resolve the delayed waves.
                *life == 0
            }
            Some(MonsterObjective::Wars) if id == 0 => self.damage_f3_boss(1, now),
            _ => false,
        }
    }

    /// Remaining HP for a tracked co-op boss.
    pub(crate) fn f3_boss_hp(&self) -> Option<u8> {
        self.f3_boss_hp
    }

    /// Applies bomb/flame damage to the tracked opt-in co-op boss, returning
    /// `true` once when HP reaches zero and arms `coop_victory`.
    pub(crate) fn damage_f3_boss(&mut self, amount: u8, now: std::time::Instant) -> bool {
        if !(self.emit_f3_spawn_203_204
            && self.coop_single_team_round_active()
            && matches!(self.phase, Phase::Armed { .. })
            && self.coop_victory.is_none())
        {
            return false;
        }
        let Some(hp) = self.f3_boss_hp.as_mut() else {
            return false;
        };
        *hp = hp.saturating_sub(amount);
        if *hp == 0 {
            self.coop_victory = Some(now);
            true
        } else {
            false
        }
    }
    pub fn set_player_round(&mut self) {
        self.round_roster = crate::rules::RoundRoster::Players;
    }
    pub fn set_enable_f2_special_mode_authority(&mut self, enabled: bool) {
        self.enable_f2_special_mode_authority = enabled;
        if !enabled {
            self.f2_special = None;
            self.captain_round = None;
            self.captain_successor = None;
        }
    }
    pub fn enable_f2_special_mode_authority(&self) -> bool {
        self.enable_f2_special_mode_authority
    }
    pub fn validate_enable_f2_special_mode_authority(&self) -> io::Result<()> {
        if self.enable_f2_special_mode_authority && !self.player_round() {
            return Err(io::Error::other(
                "enable_f2_special_mode_authority requires player_round",
            ));
        }
        Ok(())
    }
    pub(crate) fn set_admission_capacity(&mut self, capacity: usize) -> io::Result<()> {
        let max_capacity = if self.player_round() {
            8
        } else {
            self.capacity
        };
        if !(2..=max_capacity).contains(&capacity)
            || !self.members.is_empty()
            || self.phase != Phase::Idle
        {
            return Err(io::Error::other(
                "capacity requires pristine room within prototype bound",
            ));
        }
        self.capacity = capacity;
        if capacity <= self.fixed_teams.len() {
            self.fixed_teams.truncate(capacity);
            self.bomb_capacity.truncate(capacity);
        } else {
            self.fixed_teams = (0..capacity).map(|slot| (slot % 2) as u8).collect();
            self.bomb_capacity = crate::rules::default_bomb_capacity(capacity);
        }
        Ok(())
    }

    pub(crate) fn round_size(&self) -> usize {
        if self.round_roster == crate::rules::RoundRoster::Players {
            self.members.len()
        } else {
            self.round_roster.size(self.capacity)
        }
    }
    pub(crate) fn valid_round_roster(&self) -> bool {
        self.members.len() == self.round_size()
            && match self.round_roster {
                crate::rules::RoundRoster::Full => true,
                crate::rules::RoundRoster::Players => {
                    if matches!(self.phase, Phase::Armed { .. } | Phase::Ending { .. }) {
                        !self.members.is_empty()
                            && !self.participants.is_empty()
                            && self.members.values().all(|member| {
                                self.participants.get(&member.key).is_some_and(|p| {
                                    p.departed.is_none()
                                        && p.member.slot == member.slot
                                        && p.member.team == member.team
                                        && p.member.character == member.character
                                })
                            })
                    } else {
                        ((if self.allows_solo_start() { 1 } else { 2 })..=self.capacity)
                            .contains(&self.members.len())
                            && self
                                .members
                                .values()
                                .map(|member| member.team)
                                .collect::<BTreeSet<_>>()
                                .len()
                                >= if self.allow_coop_single_team_start || self.allows_solo_start()
                                {
                                    1
                                } else {
                                    2
                                }
                    }
                }
                crate::rules::RoundRoster::Contiguous(count) => {
                    matches!(count, 2 | 4 | 8)
                        && count <= self.capacity
                        && (0..count).all(|slot| {
                            self.members.values().any(|member| {
                                usize::from(member.slot) == slot
                                    && self.fixed_teams.get(slot) == Some(&member.team)
                            })
                        })
                }
            }
    }
    pub(crate) fn player_round(&self) -> bool {
        self.round_roster == crate::rules::RoundRoster::Players
    }
    pub(crate) fn round_teams(&self) -> &[u8] {
        &self.fixed_teams[..self.round_size()]
    }

    /// Returns whether every participant on `team` is still alive in the
    /// current round. The participant snapshot preserves the original roster,
    /// while `members` carries live death state for humans and bots alike.
    pub(crate) fn team_result_perfect(&self, team: u8) -> bool {
        self.participants
            .values()
            .filter(|participant| participant.member.team == team)
            .all(|participant| {
                participant.departed.is_none()
                    && self
                        .members
                        .get(&participant.member.key.identity)
                        .filter(|member| member.key == participant.member.key)
                        .is_some_and(|member| member.life.death.is_none())
            })
    }

    pub(crate) fn set_round_epochs(
        &mut self,
        epochs: std::sync::Arc<crate::round_epochs::RoundEpochs>,
    ) -> io::Result<()> {
        if !self.members.is_empty() || self.phase != Phase::Idle || self.round != 0 {
            return Err(io::Error::other("round allocator requires pristine room"));
        }
        self.epochs = Some(epochs);
        Ok(())
    }

    pub(crate) fn set_eight_layout(&mut self, layout: EightTeamLayout) -> io::Result<()> {
        if self.capacity != 8 || !self.members.is_empty() || self.phase != Phase::Idle {
            return Err(io::Error::other(
                "eight layout requires empty idle eight-room",
            ));
        }
        self.fixed_teams = match layout {
            EightTeamLayout::Balanced => (0..8).map(|slot| slot % 2).collect(),
            EightTeamLayout::OneSeven => vec![0, 1, 1, 1, 1, 1, 1, 1],
        };
        Ok(())
    }
    pub(crate) fn fixed_teams(&self) -> &[u8] {
        &self.fixed_teams
    }
    pub(crate) fn fixed_teams_match(&self) -> bool {
        self.members
            .values()
            .all(|m| self.fixed_teams.get(usize::from(m.slot)) == Some(&m.team))
    }
    pub(crate) fn balanced_teams(&self) -> bool {
        let zero = self.members.values().filter(|m| m.team == 0).count();
        let other_team = if self.player_round() {
            match self.members.values().find(|m| m.team != 0).map(|m| m.team) {
                Some(team @ (1 | 3 | 5)) => team,
                _ => return false,
            }
        } else {
            1
        };
        let one = self
            .members
            .values()
            .filter(|m| m.team == other_team)
            .count();
        zero > 0 && zero == one && zero + one == self.round_size()
    }
    pub(crate) fn coop_single_team_round_active(&self) -> bool {
        if !self.player_round() || !(self.allow_coop_single_team_start || self.allows_solo_start())
        {
            return false;
        }
        // The initial participants remain the authority after one dies or leaves.
        let mut teams = if self.participants.is_empty() {
            self.members.values().map(|m| m.team).collect::<Vec<_>>()
        } else {
            self.participants.values().map(|p| p.member.team).collect()
        }
        .into_iter();
        let Some(team) = teams.next() else {
            return false;
        };
        if self.allows_solo_start() {
            teams.all(|other| other == team)
        } else {
            team == 0
                && (self.participants.len() >= 2 || self.members.len() >= 2)
                && teams.all(|other| other == 0)
        }
    }

    pub fn current(&self, key: Membership) -> bool {
        self.members
            .get(&key.identity)
            .is_some_and(|m| m.key == key)
    }
    pub fn enter(
        &mut self,
        identity: PlayerId,
        connection: u64,
        create: bool,
    ) -> io::Result<Membership> {
        self.enter_member(identity, connection, create, false, false)
    }
    /// Atomic admission of the already authenticated principals on one native
    /// transport. Their account IDs and room slots remain independent. Ordinary
    /// single-principal admission still rejects borrowing an occupied stream.
    pub fn enter_local_roster(
        &mut self,
        identities: &[PlayerId],
        connection: u64,
        create: bool,
    ) -> io::Result<Vec<Membership>> {
        self.enter_roster_on_side(identities, connection, create, false)
    }

    pub(crate) fn enter_roster_on_side(
        &mut self,
        identities: &[PlayerId],
        connection: u64,
        create: bool,
        bot: bool,
    ) -> io::Result<Vec<Membership>> {
        if !(1..=2).contains(&identities.len())
            || connection == 0
            || identities
                .iter()
                .enumerate()
                .any(|(i, id)| identities[..i].contains(id))
            || self
                .members
                .values()
                .any(|member| member.key.connection == connection)
        {
            return Err(io::Error::other("invalid local room roster"));
        }
        let mut next = self.clone();
        let mut keys = Vec::with_capacity(identities.len());
        for (index, identity) in identities.iter().enumerate() {
            keys.push(next.enter_member(
                *identity,
                connection,
                create && index == 0,
                index != 0,
                bot,
            )?);
        }
        *self = next;
        Ok(keys)
    }
    fn enter_member(
        &mut self,
        identity: PlayerId,
        connection: u64,
        create: bool,
        shared_transport: bool,
        bot: bool,
    ) -> io::Result<Membership> {
        if self.sealed_abort
            || identity == 0
            || self.phase != Phase::Idle
            || self.members.contains_key(&identity)
            || (!shared_transport
                && self
                    .members
                    .values()
                    .any(|m| m.key.connection == connection))
        {
            return Err(io::Error::other(
                "identity/connection already in room or room not idle",
            ));
        }
        if create {
            if (self.allocation == SlotAllocation::LegacyIdentity && identity != 1)
                || self.host.is_some()
                || !self.members.is_empty()
            {
                return Err(io::Error::other("fixed room requires first host create"));
            }
        } else if self.host.is_none() || self.members.len() >= self.capacity {
            return Err(io::Error::other("no fixed room or full"));
        }
        let slot = match self.allocation {
            SlotAllocation::LegacyIdentity => identity
                .checked_sub(1)
                .filter(|slot| (*slot as usize) < self.capacity)
                .map(|slot| slot as u8),
            SlotAllocation::FirstVacant => (0..self.capacity)
                .find(|&slot| self.slot_available(slot as u8) && self.allows_side(slot as u8, bot))
                .map(|slot| slot as u8),
        }
        .ok_or_else(|| io::Error::other("no eligible room slot"))?;
        if !self.slot_available(slot) {
            return Err(io::Error::other("room slot already occupied"));
        }
        let visit = self
            .visit
            .checked_add(1)
            .ok_or_else(|| io::Error::other("visit counter exhausted"))?;
        let key = Membership {
            identity,
            connection,
            visit,
        };
        self.visit = visit;
        self.waiting.vote = None;
        self.members.insert(
            identity,
            Member {
                key,
                slot,
                team: if self.waiting.ai_battle && bot {
                    3
                } else if self.player_round() {
                    if self.hidden_catch.is_some() && slot % 2 == 1 {
                        5
                    } else if self.custom_map_spawns.is_some() && slot % 2 == 1 {
                        3
                    } else {
                        0
                    }
                } else {
                    self.fixed_teams[usize::from(slot)]
                },
                character: self.player_round().then_some(0),
                item_stats: None,
                punch: false,
                shoe: false,
                ready: false,
                setup: false,
                late_after_abort: 0,
                opaque123: 0,
                opaque167: 0,
                bomb_reports122: 0,
                diagnostic59: 0,
                opaque142: 0,
                loading79: false,
                life: crate::life::Player::default(),
                accessories: kr_wire::kr00967::SlotAccessoryPacket::default(),
                fanfare: None,
                id_deco: 0,
                pending_team: None,
                pending_character: None,
                pending_ready: false,
                pet: None,
                level: 0,
                bot_carried_needle: false,
                item_timing: crate::item_timing::State::default(),
            },
        );
        if create {
            self.host = Some(identity);
        }
        Ok(key)
    }
    pub fn deliverable(&self, key: Membership, round: Option<u64>) -> bool {
        self.current(key)
            && match round {
                None => self.phase == Phase::Idle,
                Some(expected) => {
                    matches!(&self.phase,Phase::Loading{round,..}|Phase::Armed{round} if *round==expected)
                }
            }
    }
    /// Local lifecycle generation, including Idle after a completed/aborted round.
    pub(crate) fn round_generation(&self) -> u64 {
        self.round
    }
    pub fn setup(&mut self, key: Membership) -> io::Result<()> {
        if !self.current(key) || self.phase != Phase::Idle {
            return Err(io::Error::other("stale or loading setup"));
        }
        let m = self.members.get_mut(&key.identity).expect("current member");
        if m.setup {
            return Err(io::Error::other("duplicate setup"));
        }
        m.setup = true;
        m.pending_ready = false;
        // Both the final write and a fast Start104 can finish setup.
        // Each choose call accepts exactly one field; publish only the final roster.
        let character = m.pending_character.take();
        let team = m.pending_team.take();
        if let Some(character) = character {
            self.choose(key, Some(character), None)?;
        }
        if let Some(team) = team {
            self.choose(key, None, Some(team))?;
        }
        Ok(())
    }
    pub fn ready(&mut self, key: Membership) -> io::Result<()> {
        if !self.current(key) || self.phase != Phase::Idle || self.host == Some(key.identity) {
            return Err(io::Error::other("stale/loading/host Ready"));
        }
        let m = self.members.get_mut(&key.identity).expect("current member");
        if !m.setup || m.ready {
            return Err(io::Error::other("missing setup or duplicate Ready"));
        }
        m.ready = true;
        Ok(())
    }
    /// Design: any choice invalidates readiness of all guests. Never let a
    /// stale/loading/non-setup membership mutate another player's selection.
    pub(crate) fn restore_character(&mut self, key: Membership, character: u16) -> io::Result<()> {
        if !self.current(key)
            || self.phase != Phase::Idle
            || self.members[&key.identity].setup
            || self.sealed_abort
            || !matches!(character, 0 | 1)
        {
            return Err(io::Error::other(
                "unsupported initial character restoration",
            ));
        }
        self.members
            .get_mut(&key.identity)
            .expect("current owner")
            .character = Some(character);
        Ok(())
    }
    pub(crate) fn choose_map(&mut self, key: Membership) -> io::Result<()> {
        if !self.current(key)
            || self.host != Some(key.identity)
            || self.phase != Phase::Idle
            || self.sealed_abort
        {
            return Err(io::Error::other("map choice requires current idle host"));
        }
        for member in self.members.values_mut() {
            if Some(member.key.identity) != self.host {
                member.ready = false;
                member.pending_ready = false;
            }
        }
        Ok(())
    }
    pub(crate) fn choose(
        &mut self,
        key: Membership,
        character: Option<u16>,
        team: Option<u8>,
    ) -> io::Result<()> {
        if !self.current(key)
            || self.phase != Phase::Idle
            || !self.members[&key.identity].setup
            || self.sealed_abort
            // Character entitlement is checked by room_io against the active
            // Catalog. The room model only enforces the KR wire range so F1
            // pack keys can flow through selection and Start121.
            || character.is_some_and(|value| value > 0x1fff)
            || team.is_some_and(|value| {
                if self.free_multi_team { value > 15 } else { !matches!(value, 0 | 1 | 3 | 5 | 6 | 7) }
            })
            || character.is_some() == team.is_some()
        {
            return Err(io::Error::other("unsupported or stale room choice"));
        }
        let member = self.members.get_mut(&key.identity).expect("current member");
        if let Some(value) = character {
            member.character = Some(value);
        }
        if let Some(value) = team {
            member.team = value;
        }
        // A newly joined AI opponent chooses its character after other humans
        // can already click Ready. It must not undo those choices.
        if self.waiting.ai_battle && member.slot >= 4 {
            return Ok(());
        }
        for member in self.members.values_mut() {
            member.ready = false;
            member.pending_ready = false;
        }
        Ok(())
    }
    pub fn leave(&mut self, key: Membership) -> io::Result<Vec<Member>> {
        if !self.current(key) {
            return Err(io::Error::other("stale membership cleanup"));
        }
        let round = match self.phase {
            Phase::Loading { round, .. } | Phase::Armed { round } | Phase::Ending { round, .. } => {
                Some(round)
            }
            Phase::Idle => None,
        };
        if let Some(round) = round {
            self.aborted = Some((round, self.members.values().map(|m| m.key).collect()));
            for m in self.members.values_mut() {
                m.late_after_abort = 0;
            }
        }
        self.members.remove(&key.identity);
        self.waiting.vote = None;
        self.stage_clear = None;
        if self.host == Some(key.identity) {
            self.host = self
                .members
                .values()
                .min_by_key(|m| m.slot)
                .map(|m| m.key.identity);
        }
        self.bombs.finish();
        self.participants.clear();
        self.outcome_returns_requested.clear();
        self.f2_special = None;
        self.captain_round = None;
        if let Some(terrain) = &mut self.terrain {
            terrain.finish();
        }
        self.pickups.finish();
        self.phase = Phase::Idle;
        for m in self.members.values_mut() {
            m.ready = false;
            m.pending_ready = false;
        }
        Ok(self.members.values().cloned().collect())
    }
    pub fn begin(&mut self, key: Membership) -> io::Result<u64> {
        self.begin_with_local_host(key, None)
    }
    pub(crate) fn begin_with_local_host(
        &mut self,
        key: Membership,
        partner: Option<Membership>,
    ) -> io::Result<u64> {
        self.validate_emit_f3_spawn_203_204()?;
        self.validate_enable_f2_special_mode_authority()?;
        if partner.is_some_and(|p| p == key || p.connection != key.connection || !self.current(p)) {
            return Err(io::Error::other("stale local host roster"));
        }
        if self.sealed_abort
            || !self.current(key)
            || self.host != Some(key.identity)
            || self.phase != Phase::Idle
            || !self.valid_round_roster()
            || !self
                .members
                .values()
                .all(|m| m.setup && (m.key == key || Some(m.key) == partner || m.ready))
        {
            return Err(io::Error::other(
                "Start requires current host and all configured loaded-room ready members",
            ));
        }
        let round = match &self.epochs {
            Some(epochs) => epochs.next()?,
            None => self
                .round
                .checked_add(1)
                .ok_or_else(|| io::Error::other("round counter exhausted"))?,
        };
        let roster = self.members.values().map(|m| m.key).collect();
        for member in self.members.values_mut() {
            member.opaque123 = 0;
            member.opaque167 = 0;
            member.bomb_reports122 = 0;
            member.opaque142 = 0;
            member.loading79 = false;
            member.life.begin();
            member.item_stats = None;
            member.punch = false;
            member.shoe = false;
            member.item_timing.reset();
            member.late_after_abort = 0;
        }
        self.aborted = None;
        self.outcome_returns_requested.clear();
        self.round = round;
        self.last_blast = None;
        self.armed_at = None;
        self.pvp_draw_after = crate::four_results::PVP_ROUND_TIMEOUT_DRAW;
        self.script_events = 0;
        self.script_blasts.clear();
        self.next_script_blast_seq = 0;
        self.f3_observed_frames = 0;
        self.f3_spawn_payload_bytes = 0;
        self.set_f3_boss_hp(None);
        self.participants = if self.player_round() {
            self.members
                .values()
                .map(|member| {
                    (
                        member.key,
                        Participant {
                            member: member.clone(),
                            departed: None,
                            eliminated_by: None,
                            pending: BTreeSet::new(),
                        },
                    )
                })
                .collect()
        } else {
            BTreeMap::new()
        };
        self.bombs.begin(round);
        self.sync_audit.clear();
        self.lucci_towers.finish();
        self.lucci_round_go_at = None;
        if let Some(terrain) = &mut self.terrain {
            terrain.begin(round);
        }
        self.bomb_capacity = crate::rules::default_bomb_capacity(self.capacity);
        self.waiting.vote = None;
        self.stage_clear = None;
        self.phase = Phase::Loading {
            round,
            roster,
            loaded: BTreeSet::new(),
        };
        Ok(round)
    }
    /// CP188/189 chosen forfeit policy: invalidate every pending job immediately,
    /// retain current survivor membership until delayed rank/return/cleanup.
    pub fn abort_play(&mut self, key: Membership) -> io::Result<u64> {
        if !self.current(key) {
            return Err(io::Error::other("stale abort membership"));
        }
        let Phase::Armed { round } = self.phase else {
            return Err(io::Error::other("forfeit requires active Battle"));
        };
        self.leave(key)?;
        if !self.members.is_empty() {
            self.phase = Phase::Ending {
                round,
                refreshed: BTreeSet::new(),
            };
        }
        Ok(round)
    }
    /// Experimental player-round departure. Removal fences commands immediately;
    /// already accepted bomb work belongs to this round and its remaining targets.
    pub(crate) fn depart_player(
        &mut self,
        key: Membership,
        now: std::time::Instant,
    ) -> io::Result<u64> {
        if !self.player_round() || !self.current(key) {
            return Err(io::Error::other("departure requires current player round"));
        }
        let round = match self.phase {
            Phase::Armed { round } | Phase::Ending { round, .. } => round,
            _ => {
                return Err(io::Error::other(
                    "departure requires playing or ending round",
                ));
            }
        };
        let armed = matches!(self.phase, Phase::Armed { .. });
        let member = self.members.remove(&key.identity).expect("current member");
        if self.host == Some(key.identity) {
            self.host = self
                .members
                .values()
                .min_by_key(|m| m.slot)
                .map(|m| m.key.identity);
        }
        let completed_blasts = self.bombs.forget_recipient(key);
        // Remaining recipients already completed their writes. A departed last
        // recipient cannot strand a terrain bomb or block later occupancy.
        if armed && self.terrain.is_some() {
            for ticket in completed_blasts {
                self.commit_blast(ticket.round, ticket.id, now);
            }
        }
        for member in self.members.values_mut() {
            member.life.forget_recipient(key);
        }
        for participant in self.participants.values_mut() {
            participant.pending.remove(&key);
        }
        if self
            .stage_clear
            .as_ref()
            .is_some_and(|stage| stage.pending.is_some())
        {
            self.stage_clear = None;
        }
        let participant = self
            .participants
            .get_mut(&member.key)
            .ok_or_else(|| io::Error::other("missing round participant"))?;
        // Retain life evidence while preserving immutable Start identity/choices.
        participant.member.life = member.life;
        participant.departed = Some(now);
        if armed {
            participant.pending = self.members.values().map(|m| m.key).collect();
        }
        if self.members.is_empty() {
            self.bombs.finish();
            self.pickups.finish();
            if let Some(terrain) = &mut self.terrain {
                terrain.finish();
            }
            self.phase = Phase::Idle;
        } else if let Phase::Ending { refreshed, .. } = &mut self.phase {
            refreshed.remove(&key);
            if refreshed.len() == self.members.len() {
                self.phase = Phase::Idle;
            }
        }
        if self.phase == Phase::Idle {
            self.f2_special = None;
            self.captain_round = None;
        }
        Ok(round)
    }
    pub(crate) fn departure_pending(&self) -> bool {
        self.participants.values().any(|p| !p.pending.is_empty())
    }
    pub(crate) fn departure_deliverable(
        &self,
        source: Membership,
        recipient: Membership,
        round: u64,
    ) -> bool {
        self.deliverable(recipient, Some(round))
            && self.phase == (Phase::Armed { round })
            && self
                .participants
                .get(&source)
                .is_some_and(|p| p.departed.is_some() && p.pending.contains(&recipient))
    }
    pub(crate) fn departure_delivered(
        &mut self,
        source: Membership,
        recipient: Membership,
        round: u64,
    ) -> io::Result<()> {
        if !self.departure_deliverable(source, recipient, round) {
            return Err(io::Error::other("stale departure completion"));
        }
        self.participants
            .get_mut(&source)
            .expect("validated participant")
            .pending
            .remove(&recipient);
        Ok(())
    }
    /// CP205 chosen unranked single-loss policy. No three-player restart/replacement.
    pub(crate) fn abort_four(&mut self, key: Membership) -> io::Result<u64> {
        if self.capacity != 4 || self.members.len() != 4 {
            return Err(io::Error::other(
                "unranked abort requires complete fixed-four room",
            ));
        }
        let round = self.abort_play(key)?;
        self.sealed_abort = true;
        Ok(round)
    }
    /// Eight current-member loss fences the room; no native seven-survivor
    /// return contract is claimed or cloned from the four-player abort path.
    pub(crate) fn fence_eight(&mut self, key: Membership) -> io::Result<()> {
        if self.capacity != 8 || !matches!(self.phase, Phase::Armed { .. } | Phase::Loading { .. })
        {
            return Err(io::Error::other(
                "eight fence requires current loading/Battle",
            ));
        }
        self.fence_active(key)
    }
    /// Fail closed after loss in a measured team round. No survivor restart,
    /// result or recovery packet is invented for an unsupported roster.
    pub(crate) fn fence_active(&mut self, key: Membership) -> io::Result<()> {
        if !matches!(self.phase, Phase::Armed { .. } | Phase::Loading { .. }) {
            return Err(io::Error::other("fence requires current loading/Battle"));
        }
        self.leave(key)?;
        self.sealed_abort = true;
        Ok(())
    }
    pub fn outcome_deliverable(&self, key: Membership, round: u64) -> bool {
        self.current(key)
            && matches!(self.phase, Phase::Ending { round: current, .. } if current == round)
    }
    pub(crate) fn outcome_return_requested(&self, key: Membership) -> bool {
        self.outcome_returns_requested.contains(&key)
    }
    pub(crate) fn request_outcome_return(&mut self, key: Membership) -> io::Result<bool> {
        let Phase::Ending { round, .. } = self.phase else {
            return Err(io::Error::other("outcome return requires ending room"));
        };
        if !self.outcome_deliverable(key, round) {
            return Err(io::Error::other("stale outcome return request"));
        }
        Ok(self.outcome_returns_requested.insert(key))
    }
    /// Display only: an accepted elimination may identify the opponent
    /// touching the bubble. Never infer a kill from the last bomb owner.
    pub(crate) fn record_contact(&mut self, victim: u8, contact: u8) {
        let Some(actor) = self
            .members
            .values()
            .find(|m| m.slot == contact && !m.life.blocked_pickup())
        else {
            return;
        };
        if let Some(target) = self.participants.values_mut().find(|p| {
            p.member.slot == victim && p.departed.is_none() && p.member.team != actor.team
        }) {
            target.eliminated_by.get_or_insert(contact);
        }
    }

    pub(crate) fn rescue_counts(&self) -> [u8; 8] {
        let mut counts = [0u8; 8];
        for (key, participant) in &self.participants {
            let member = self
                .members
                .get(&key.identity)
                .filter(|m| m.key == *key)
                .unwrap_or(&participant.member);
            for (count, saved) in counts.iter_mut().zip(member.life.actions.saved_by) {
                *count = count.saturating_add(saved);
            }
        }
        counts
    }

    pub(crate) fn elimination_contacts(&self) -> Vec<u8> {
        self.participants
            .values()
            .filter_map(|p| p.eliminated_by)
            .collect()
    }

    pub fn end(&mut self, round: u64) -> io::Result<()> {
        if self.phase != (Phase::Armed { round }) {
            return Err(io::Error::other("outcome requires active round"));
        }
        self.phase = Phase::Ending {
            round,
            refreshed: BTreeSet::new(),
        };
        self.bombs.finish();
        self.pickups.finish();
        self.script_blasts.clear();
        self.set_f3_boss_hp(None);
        if let Some(terrain) = &mut self.terrain {
            terrain.finish();
        }
        for member in self.members.values_mut() {
            member.ready = false;
            member.pending_ready = false;
        }
        Ok(())
    }
    pub(crate) fn commit_blast(
        &mut self,
        round: u64,
        id: u16,
        now: std::time::Instant,
    ) -> std::collections::BTreeSet<(u8, u8)> {
        self.commit_blast_wave(round, id, now).cleared
    }
    /// Commit a blast and return the full BFS wave (`processed` bomb IDs + `cleared` boxes)
    /// so full-game mode can immediately broadcast `S->C 158` for chained bombs.
    pub(crate) fn commit_blast_wave(
        &mut self,
        round: u64,
        id: u16,
        now: std::time::Instant,
    ) -> crate::terrain::Blast {
        if self.phase != (Phase::Armed { round }) {
            return crate::terrain::Blast {
                processed: Vec::new(),
                cleared: std::collections::BTreeSet::new(),
                hit_solids: std::collections::BTreeSet::new(),
            };
        }
        self.last_blast = Some(now);
        for member in self.members.values_mut() {
            member.life.blast_committed();
        }
        if let Some(terrain) = &mut self.terrain {
            terrain.blast_committed(round, id)
        } else {
            crate::terrain::Blast {
                processed: Vec::new(),
                cleared: std::collections::BTreeSet::new(),
                hit_solids: std::collections::BTreeSet::new(),
            }
        }
    }
    pub(crate) fn note_shop_return(&mut self, now: std::time::Instant) {
        self.shop_return_guard_until = Some(now + std::time::Duration::from_secs(2));
    }
    pub(crate) fn in_shop_return_guard(&self, now: std::time::Instant) -> bool {
        self.shop_return_guard_until
            .is_some_and(|until| now < until)
    }
    pub(crate) fn register_script_blast(
        &mut self,
        round: u64,
        ids: Vec<u16>,
        pending: BTreeSet<Membership>,
    ) -> Option<u32> {
        if ids.is_empty() || pending.is_empty() || self.phase != (Phase::Armed { round }) {
            return None;
        }
        let seq = self.next_script_blast_seq.checked_add(1)?;
        self.next_script_blast_seq = seq;
        self.script_blasts
            .insert((round, seq), ScriptBlast { ids, pending });
        Some(seq)
    }
    pub(crate) fn finish_script_blast(
        &mut self,
        round: u64,
        seq: u32,
        recipient: Membership,
        now: std::time::Instant,
    ) -> BTreeSet<(u8, u8)> {
        if self.phase != (Phase::Armed { round }) {
            return BTreeSet::new();
        }
        let Some(blast) = self.script_blasts.get_mut(&(round, seq)) else {
            return BTreeSet::new();
        };
        blast.pending.remove(&recipient);
        if !blast.pending.is_empty() {
            return BTreeSet::new();
        }
        let ids = self
            .script_blasts
            .remove(&(round, seq))
            .map(|b| b.ids)
            .unwrap_or_default();
        let mut cleared = BTreeSet::new();
        for id in ids {
            cleared.extend(self.commit_blast(round, id, now));
        }
        cleared
    }
    pub fn refreshed(&mut self, key: Membership, round: u64) -> io::Result<()> {
        if !self.current(key) {
            return Err(io::Error::other("stale outcome recipient"));
        }
        let Phase::Ending {
            round: current,
            refreshed,
        } = &mut self.phase
        else {
            return Err(io::Error::other("no pending outcome"));
        };
        if *current != round || !refreshed.insert(key) {
            return Err(io::Error::other("duplicate/stale outcome completion"));
        }
        self.outcome_returns_requested.remove(&key);
        if refreshed.len() == self.members.len() {
            self.aborted = Some((round, self.members.values().map(|m| m.key).collect()));
            self.f2_special = None;
            self.captain_round = None;
            self.phase = Phase::Idle;
        }
        Ok(())
    }
    /// Opaque actual123/body10 while Armed: bounded reference no-response policy,
    /// not recovered message semantics. No queue, world, inventory or ACK effect.
    /// Exact observed packet79 is budget-only. Its semantics remain unknown;
    /// it cannot authorize activity, mutate gameplay, or complete loading.
    pub(crate) fn observe_loading79(&mut self, key: Membership, selected: u8) -> io::Result<()> {
        if !self.current(key) || !matches!(self.phase, Phase::Loading { .. }) {
            return Err(io::Error::other(
                "opaque79 needs current loading membership",
            ));
        }
        let member = self.members.get_mut(&key.identity).expect("current member");
        if member.character != Some(u16::from(selected)) || member.loading79 {
            return Err(io::Error::other(
                "opaque79 outside measured choice or budget",
            ));
        }
        member.loading79 = true;
        Ok(())
    }
    pub fn observe_opaque123(&mut self, key: Membership) -> io::Result<()> {
        if !self.current(key) || !matches!(self.phase, Phase::Armed { .. }) {
            return Err(io::Error::other("opaque123 current armed member required"));
        }
        let member = self.members.get_mut(&key.identity).expect("current member");
        if member.opaque123 >= 64 {
            return Err(io::Error::other("opaque123 observation budget"));
        }
        member.opaque123 += 1;
        Ok(())
    }
    /// Four bomb-only known142: bounded observation, no reveal or effect.
    pub fn observe_opaque142(&mut self, key: Membership) -> io::Result<()> {
        if !self.current(key) || !matches!(self.phase, Phase::Armed { .. }) {
            return Err(io::Error::other("opaque142 current armed member required"));
        }
        let member = self.members.get_mut(&key.identity).expect("current member");
        if member.opaque142 >= 64 {
            return Err(io::Error::other("opaque142 observation budget"));
        }
        member.opaque142 += 1;
        Ok(())
    }
    /// Measured59 envelope with a visit-lifetime budget; no world effects.
    pub(crate) fn observe_diagnostic59(&mut self, key: Membership) -> io::Result<()> {
        if !self.player_round() || !self.current(key) {
            return Err(io::Error::other(
                "diagnostic59 current player member required",
            ));
        }
        let member = self.members.get_mut(&key.identity).expect("current member");
        if member.diagnostic59 >= 16 {
            return Err(io::Error::other("diagnostic59 visit budget"));
        }
        member.diagnostic59 += 1;
        Ok(())
    }
    /// Bounded observation only: report122 has no serial or epoch and can
    /// never identify, complete, or release a server bomb allocation.
    pub(crate) fn observe_bomb122(&mut self, key: Membership) -> io::Result<()> {
        if !self.current(key) || !matches!(self.phase, Phase::Armed { .. }) {
            return Err(io::Error::other("bomb122 current armed member required"));
        }
        let member = self.members.get_mut(&key.identity).expect("current member");
        if member.bomb_reports122 >= 64 {
            return Err(io::Error::other("bomb122 observation budget"));
        }
        member.bomb_reports122 += 1;
        Ok(())
    }
    /// Known167 sizes, semantics unknown; isolated no-response budget.
    pub fn observe_opaque167(&mut self, key: Membership) -> io::Result<()> {
        if !self.current(key) || !matches!(self.phase, Phase::Armed { .. }) {
            return Err(io::Error::other("opaque167 current armed member required"));
        }
        let member = self.members.get_mut(&key.identity).expect("current member");
        if member.opaque167 >= 64 {
            return Err(io::Error::other("opaque167 observation budget"));
        }
        member.opaque167 += 1;
        Ok(())
    }
    pub fn observe_closed(&mut self, key: Membership) -> io::Result<()> {
        if !self.current(key) || !matches!(self.phase, Phase::Ending { .. }) {
            return Err(io::Error::other("not current closed member"));
        }
        let member = self.members.get_mut(&key.identity).expect("current member");
        if member.late_after_abort >= 64 {
            return Err(io::Error::other("closed report budget"));
        }
        member.late_after_abort += 1;
        Ok(())
    }
    pub fn observe_after_abort(&mut self, key: Membership) -> io::Result<()> {
        if !self.current(key)
            || self.phase != Phase::Idle
            || !self
                .aborted
                .as_ref()
                .is_some_and(|(_, roster)| roster.contains(&key))
        {
            return Err(io::Error::other("no captured aborted-round membership"));
        }
        let member = self
            .members
            .get_mut(&key.identity)
            .expect("current membership");
        if member.late_after_abort >= 64 {
            return Err(io::Error::other("late report after abort budget"));
        }
        member.late_after_abort += 1;
        Ok(())
    }
    pub fn ack(&mut self, key: Membership, round: u64) -> io::Result<bool> {
        if !self.current(key) {
            return Err(io::Error::other("stale loading membership"));
        }
        let Phase::Loading {
            round: current,
            roster,
            loaded,
        } = &mut self.phase
        else {
            return Err(io::Error::other("no active loading barrier"));
        };
        if *current != round || !roster.contains(&key) || loaded.contains(&key) {
            return Err(io::Error::other("wrong round/roster or duplicate ACK"));
        }
        loaded.insert(key);
        let complete = loaded.len() == roster.len();
        if complete {
            self.phase = Phase::Armed { round };
            self.armed_at = Some(std::time::Instant::now());
        }
        Ok(complete)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duel_roster_admits_nonfull_room_but_rejects_sparse_extra_and_wrong_team() {
        let mut room = Room::with_allocation(4, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Contiguous(2);
        let host = room.enter(90, 11, true).unwrap();
        room.setup(host).unwrap();
        assert!(room.begin(host).is_err());
        let guest = room.enter(70000, 22, false).unwrap();
        room.setup(guest).unwrap();
        room.ready(guest).unwrap();
        let mut wrong_team = room.clone();
        wrong_team.members.get_mut(&70000).unwrap().team = 0;
        assert!(wrong_team.begin(host).is_err());
        let mut sparse = room.clone();
        sparse.members.get_mut(&70000).unwrap().slot = 3;
        assert!(sparse.begin(host).is_err());
        let mut extra = room.clone();
        let third = extra.enter(8, 33, false).unwrap();
        extra.setup(third).unwrap();
        extra.ready(third).unwrap();
        assert!(extra.begin(host).is_err());
        let round = room.begin(host).unwrap();
        assert_eq!(room.members.len(), 2);
        assert_eq!(room.capacity(), 4);
        assert!(!room.ack(host, round).unwrap());
        assert!(room.ack(guest, round).unwrap());
    }

    #[test]
    fn shared_epochs_keep_two_room_barriers_results_and_abandoned_candidates_apart() {
        fn pair(
            ids: [u32; 2],
            epochs: std::sync::Arc<crate::round_epochs::RoundEpochs>,
        ) -> (Room, [Membership; 2]) {
            let mut room = Room::with_allocation(2, SlotAllocation::FirstVacant).unwrap();
            room.set_round_epochs(epochs).unwrap();
            let host = room.enter(ids[0], u64::from(ids[0]), true).unwrap();
            let guest = room.enter(ids[1], u64::from(ids[1]), false).unwrap();
            room.setup(host).unwrap();
            room.setup(guest).unwrap();
            (room, [host, guest])
        }
        let epochs = std::sync::Arc::new(crate::round_epochs::RoundEpochs::default());
        let (mut a, am) = pair([70000, 42], epochs.clone());
        let (mut b, bm) = pair([3, 4], epochs);
        assert!(a.begin(am[0]).is_err()); // Not ready: no lease consumed.
        a.ready(am[1]).unwrap();
        b.ready(bm[1]).unwrap();
        let ar = a.begin(am[0]).unwrap();
        let burned = b.clone().begin(bm[0]).unwrap(); // Failed publish cannot reuse a key.
        let br = b.begin(bm[0]).unwrap();
        assert_eq!((ar, burned, br), (1, 2, 3));
        assert_ne!(wire_key(ar).unwrap() as u8, wire_key(br).unwrap() as u8);
        assert!(a.ack(am[0], br).is_err());
        assert!(b.ack(bm[0], ar).is_err());
        assert!(!a.ack(am[0], ar).unwrap());
        assert!(a.ack(am[1], ar).unwrap());
        assert!(!b.ack(bm[0], br).unwrap());
        assert!(matches!(b.phase, Phase::Loading { round, .. } if round == br));
        a.end(ar).unwrap();
        a.refreshed(am[0], ar).unwrap();
        a.refreshed(am[1], ar).unwrap();
        a.ready(am[1]).unwrap();
        let next = a.begin(am[0]).unwrap();
        assert_eq!(next, 4);
        assert!(!a.deliverable(am[0], Some(ar)));
        assert!(a.refreshed(am[0], ar).is_err());
        assert!(b.ack(bm[1], br).unwrap());
        assert_eq!(b.phase, Phase::Armed { round: br });
        assert!(a.ack(am[0], br).is_err());
    }

    #[test]
    fn unrelated_player_ids_allocate_slots_and_fence_reused_memberships() {
        let mut room = Room::with_allocation(2, SlotAllocation::FirstVacant).unwrap();
        assert!(room.enter(0, 1, true).is_err());
        let creator = room.enter(70000, 11, true).unwrap();
        let guest = room.enter(42, 22, false).unwrap();
        assert_eq!(room.host, Some(70000));
        assert_eq!((room.members[&70000].slot, room.members[&42].slot), (0, 1));
        assert!(room.enter(90000, 33, false).is_err());
        assert!(room.enter(70000, 44, false).is_err());
        let visits = room.visit;
        room.leave(creator).unwrap();
        assert_eq!(room.host, Some(42));
        assert!(room.enter(90000, 22, false).is_err());
        assert_eq!(room.visit, visits);
        let replacement = room.enter(70000, 44, false).unwrap();
        assert_eq!(room.members[&70000].slot, 0);
        assert_eq!(room.host, Some(42));
        assert!(replacement.visit > creator.visit);
        assert!(!room.current(creator));
        assert!(room.leave(creator).is_err());
        assert!(room.current(replacement) && room.current(guest));
        room.setup(replacement).unwrap();
        room.setup(guest).unwrap();
        room.ready(replacement).unwrap();
        let round = room.begin(guest).unwrap();
        assert!(!room.deliverable(creator, Some(round)));
        assert!(room.ack(creator, round).is_err());
        assert!(!room.ack(replacement, round).unwrap());
        assert!(room.ack(guest, round).unwrap());
    }
    #[test]
    fn ai_battle_reserves_opposing_slots_and_admits_local_pairs_atomically() {
        let mut room = Room::with_allocation(8, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        room.waiting.ai_battle = true;
        let host = room.enter(10, 1, true).unwrap();
        assert!(!room.ai_sides_ready());
        let bot = room.enter_roster_on_side(&[20], 2, false, true).unwrap()[0];
        assert_eq!((room.members[&20].slot, room.members[&20].team), (4, 3));
        assert!(room.ai_sides_ready());
        room.enter_local_roster(&[30, 31], 3, false).unwrap();
        assert!(room.enter_local_roster(&[40, 41], 4, false).is_err());
        room.enter(40, 4, false).unwrap();
        assert_eq!(room.members[&40].slot, 3);
        assert!(!room.ai_sides_ready());
        for id in 50..53 {
            room.enter_roster_on_side(&[id], id as u64, false, true)
                .unwrap();
        }
        assert!(room.ai_sides_ready());
        assert!(room.enter(60, 5, false).is_err());
        room.leave(host).unwrap();
        assert_eq!(room.host, Some(30));
        assert!(!room.ai_sides_ready());
        room.leave(bot).unwrap();
        assert!(room.ai_sides_ready());
    }

    #[test]
    fn local_roster_admission_is_atomic_and_never_aliases_accounts_or_streams() {
        let mut room = Room::with_allocation(4, SlotAllocation::FirstVacant).unwrap();
        let first = room.enter_local_roster(&[70000, 42], 11, true).unwrap();
        assert_eq!(room.host, Some(70000));
        assert_eq!(
            first
                .iter()
                .map(|key| (key.identity, key.connection))
                .collect::<Vec<_>>(),
            vec![(70000, 11), (42, 11)]
        );
        assert_ne!(first[0].visit, first[1].visit);
        assert_eq!((room.members[&70000].slot, room.members[&42].slot), (0, 1));
        let visit = room.visit;
        assert!(room.enter(99, 11, false).is_err());
        for roster in [&[][..], &[99, 99], &[99, 42], &[99, 0], &[99, 100, 101]] {
            assert!(room.enter_local_roster(roster, 22, false).is_err());
            assert_eq!(room.visit, visit);
            assert_eq!(room.members.len(), 2);
        }
        assert!(room.enter_local_roster(&[99], 11, false).is_err());
        assert!(room.enter_local_roster(&[99], 0, false).is_err());
        let single = room.enter(99, 22, false).unwrap();
        let visit = room.visit;
        assert!(room.enter_local_roster(&[100, 101], 33, false).is_err());
        assert_eq!(room.visit, visit);
        assert_eq!(room.members.len(), 3);
        room.leave(single).unwrap();
        let second = room.enter_local_roster(&[100, 101], 33, false).unwrap();
        assert_eq!((room.members[&100].slot, room.members[&101].slot), (2, 3));
        for key in &first {
            room.leave(*key).unwrap();
        }
        let fresh = room.enter_local_roster(&[70000, 42], 44, false).unwrap();
        for key in first {
            assert!(!room.current(key));
            assert!(room.leave(key).is_err());
        }
        assert!(fresh.iter().chain(&second).all(|key| room.current(*key)));
    }
    #[test]
    fn legacy_allocation_keeps_identity_slots_and_rejects_out_of_range_atomically() {
        let mut room = Room::default();
        assert!(room.enter(42, 11, true).is_err());
        assert!(room.enter(2, 22, true).is_err());
        let host = room.enter(1, 11, true).unwrap();
        let visit = room.visit;
        assert!(room.enter(42, 22, false).is_err());
        assert_eq!(room.visit, visit);
        assert!(room.current(host));
        let guest = room.enter(2, 22, false).unwrap();
        assert_eq!(room.members[&guest.identity].slot, 1);
    }
    fn prepared() -> (Room, Membership, Membership) {
        let mut r = Room::default();
        let a = r.enter(1, 11, true).unwrap();
        let b = r.enter(2, 22, false).unwrap();
        r.setup(a).unwrap();
        r.setup(b).unwrap();
        r.ready(b).unwrap();
        (r, a, b)
    }

    #[test]
    fn choices_follow_current_membership_clear_ready_and_reject_unknown_or_active_input() {
        let (mut room, host, guest) = prepared();
        assert!(room.members[&guest.identity].ready);
        room.choose(host, Some(1), None).unwrap();
        assert_eq!(room.members[&host.identity].character, Some(1));
        assert!(!room.members[&guest.identity].ready);
        room.choose(guest, None, Some(0)).unwrap();
        assert_eq!(room.members[&guest.identity].team, 0);
        let before = room.members[&guest.identity].clone();
        for (character, team) in [(None, Some(2)), (None, None), (Some(0), Some(0))] {
            assert!(room.choose(guest, character, team).is_err());
            assert_eq!(room.members[&guest.identity].character, before.character);
            assert_eq!(room.members[&guest.identity].team, before.team);
        }
        room.leave(guest).unwrap();
        let fresh = room
            .enter(guest.identity, guest.connection + 1, false)
            .unwrap();
        assert!(room.choose(guest, Some(0), None).is_err());
        assert!(room.choose(fresh, Some(0), None).is_err());
        room.setup(fresh).unwrap();
        room.choose(fresh, Some(0), None).unwrap();
        room.ready(fresh).unwrap();
        let round = room.begin(host).unwrap();
        assert!(room.choose(fresh, None, Some(1)).is_err());
        room.ack(host, round).unwrap();
        room.ack(fresh, round).unwrap();
        assert!(room.choose(host, Some(0), None).is_err());
    }
    #[test]
    fn six_vacant_slots_keep_arbitrary_identities_and_round_barrier_bounded() {
        assert!(Room::with_allocation(6, SlotAllocation::LegacyIdentity).is_err());
        let mut room = Room::with_allocation(6, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        let keys: Vec<_> = (0..6)
            .map(|index| {
                let key = room
                    .enter(70000 + 13 * index, 100 + u64::from(index), index == 0)
                    .unwrap();
                room.setup(key).unwrap();
                room.choose(key, Some((index % 2) as u16), None).unwrap();
                room.choose(key, None, Some(if index % 2 == 0 { 0 } else { 3 }))
                    .unwrap();
                key
            })
            .collect();
        assert_eq!(
            room.members
                .values()
                .map(|m| m.slot)
                .collect::<std::collections::BTreeSet<_>>(),
            (0..6).collect()
        );
        assert!(room.enter(90000, 900, false).is_err());
        assert!(room.begin(keys[0]).is_err());
        for key in &keys[1..] {
            room.ready(*key).unwrap();
        }
        let round = room.begin(keys[0]).unwrap();
        assert_eq!(room.bomb_capacity.len(), 6);
        for key in &keys[..5] {
            assert!(!room.ack(*key, round).unwrap());
        }
        assert!(room.ack(keys[5], round).unwrap());
        assert!(room.ack(keys[0], round.wrapping_add(1)).is_err());
    }

    #[test]
    fn four_members_require_all_ready_and_current_ack_and_keep_two_path_separate() {
        assert!(Room::with_capacity(3).is_err());
        assert_eq!(
            Room::with_capacity(8).unwrap().bomb_capacity,
            [1, 2, 1, 1, 2, 1, 1, 1]
        );
        let mut r = Room::with_capacity(4).unwrap();
        let a = r.enter(1, 11, true).unwrap();
        let b = r.enter(2, 22, false).unwrap();
        let c = r.enter(3, 33, false).unwrap();
        for key in [a, b, c] {
            r.setup(key).unwrap();
        }
        r.ready(b).unwrap();
        r.ready(c).unwrap();
        assert!(r.begin(a).is_err());
        let d = r.enter(4, 44, false).unwrap();
        r.setup(d).unwrap();
        assert!(r.begin(a).is_err());
        r.ready(d).unwrap();
        assert!(r.enter(5, 55, false).is_err());
        let round = r.begin(a).unwrap();
        assert_eq!(r.bomb_capacity, [1, 2, 1, 1]);
        assert_eq!(
            r.members
                .values()
                .map(|m| (m.slot, m.team))
                .collect::<Vec<_>>(),
            [(0, 0), (1, 1), (2, 0), (3, 1)]
        );
        for key in [a, b, c] {
            assert!(!r.ack(key, round).unwrap());
        }
        assert!(matches!(r.phase, Phase::Loading { .. }));
        assert!(r.ack(c, round).is_err());
        assert!(r.ack(d, round + 1).is_err());
        assert!(r.ack(d, round).unwrap());
        let survivors = r.leave(b).unwrap();
        assert_eq!(survivors.len(), 3);
        assert_eq!(r.phase, Phase::Idle);
        assert!(!r.deliverable(a, Some(round)));
        let replacement = r.enter(2, 66, false).unwrap();
        assert_ne!(replacement, b);
        assert!(!r.current(b));
        assert!(r.ack(b, round).is_err());
        let mut two = Room::default();
        assert!(two.enter(3, 33, true).is_err());
        assert_eq!(two.capacity(), 2);
        assert_eq!(two.bomb_capacity, [1, 2]);
    }
    #[test]
    fn active_abort_fences_jobs_and_keeps_survivor_until_forfeit_refresh() {
        let (mut r, a, b) = prepared();
        let round = r.begin(a).unwrap();
        r.ack(a, round).unwrap();
        r.ack(b, round).unwrap();
        assert_eq!(r.abort_play(a).unwrap(), round);
        assert_eq!(r.host, Some(2));
        assert!(!r.current(a));
        assert!(r.outcome_deliverable(b, round));
        assert!(!r.deliverable(b, Some(round)));
        assert!(r.abort_play(a).is_err());
        assert!(r.begin(b).is_err());
        r.refreshed(b, round).unwrap();
        assert_eq!(r.phase, Phase::Idle);
        assert!(!r.outcome_deliverable(b, round));
        let rejoin = r.enter(1, 33, false).unwrap();
        r.setup(rejoin).unwrap();
        r.ready(rejoin).unwrap();
        let next = r.begin(b).unwrap();
        assert_eq!(next, round + 1);
        assert!(r.refreshed(b, round).is_err());
    }
    #[test]
    fn outcome_barrier_blocks_start_and_old_completion_cannot_adopt_next_round() {
        let (mut r, a, b) = prepared();
        let round = r.begin(a).unwrap();
        r.ack(a, round).unwrap();
        r.ack(b, round).unwrap();
        r.end(round).unwrap();
        assert!(!r.deliverable(a, Some(round)));
        assert!(r.outcome_deliverable(a, round));
        assert!(r.begin(a).is_err());
        r.refreshed(a, round).unwrap();
        assert!(r.refreshed(a, round).is_err());
        assert!(matches!(r.phase, Phase::Ending { .. }));
        r.refreshed(b, round).unwrap();
        assert_eq!(r.phase, Phase::Idle);
        assert!(!r.outcome_deliverable(a, round));
        r.ready(b).unwrap();
        let next = r.begin(a).unwrap();
        assert_eq!(next, round + 1);
        assert!(r.refreshed(a, round).is_err());
        assert!(matches!(r.phase,Phase::Loading{round:current,..} if current==next));
        r.ack(a, next).unwrap();
        r.ack(b, next).unwrap();
        r.end(next).unwrap();
        r.leave(a).unwrap();
        assert!(!r.outcome_deliverable(b, next));
        assert!(r.refreshed(b, next).is_err());
    }
    #[test]
    fn opaque123_has_current_armed_membership_and_finite_per_round_budget() {
        let (mut r, a, b) = prepared();
        assert!(r.observe_opaque123(a).is_err());
        let round = r.begin(a).unwrap();
        assert!(r.observe_opaque123(a).is_err());
        r.ack(a, round).unwrap();
        r.ack(b, round).unwrap();
        for _ in 0..64 {
            r.observe_opaque123(a).unwrap();
        }
        assert!(r.observe_opaque123(a).is_err());
        for _ in 0..64 {
            r.observe_opaque167(a).unwrap();
        }
        for _ in 0..64 {
            r.observe_opaque142(a).unwrap();
        }
        assert!(r.observe_opaque142(a).is_err());
        assert!(r.observe_opaque167(a).is_err());
        r.leave(a).unwrap();
        assert!(r.observe_opaque123(b).is_err());
        assert!(r.observe_opaque123(a).is_err());
        let a2 = r.enter(1, 12, false).unwrap();
        r.setup(a2).unwrap();
        r.ready(a2).unwrap();
        let next = r.begin(b).unwrap();
        r.ack(a2, next).unwrap();
        r.ack(b, next).unwrap();
        assert!(r.observe_opaque123(a).is_err());
        assert!(r.observe_opaque123(a2).is_ok());
        assert!(r.observe_opaque167(a).is_err());
        assert!(r.observe_opaque167(a2).is_ok());
        assert!(r.observe_opaque142(a).is_err());
        assert!(r.observe_opaque142(a2).is_ok());
        assert_eq!(r.phase, Phase::Armed { round: next });
    }
    #[test]
    fn host_leave_promotes_survivor_and_old_visit_cannot_clear_rejoin() {
        let (mut r, a, b) = prepared();
        let survivors = r.leave(a).unwrap();
        assert_eq!(survivors[0].key, b);
        assert_eq!(r.host, Some(2));
        let a2 = r.enter(1, 11, false).unwrap();
        assert_ne!(a, a2);
        assert!(r.leave(a).is_err());
        assert!(!r.deliverable(a, None));
        assert!(r.deliverable(a2, None));
        assert!(r.current(a2));
        assert!(r.ready(a).is_err());
        r.setup(a2).unwrap();
        r.ready(a2).unwrap();
        assert!(r.begin(a2).is_err());
        assert!(r.begin(b).is_ok());
    }
    #[test]
    fn missing_or_stale_ack_never_opens_barrier() {
        let (mut r, a, b) = prepared();
        let round = r.begin(a).unwrap();
        assert!(!r.ack(a, round).unwrap());
        assert!(matches!(r.phase, Phase::Loading { .. }));
        assert!(r.ack(a, round).is_err());
        r.leave(b).unwrap();
        assert!(r.ack(b, round).is_err());
        let b2 = r.enter(2, 23, false).unwrap();
        r.setup(b2).unwrap();
        r.ready(b2).unwrap();
        let next = r.begin(a).unwrap();
        assert!(next > round);
        assert!(r.ack(b2, round).is_err());
        assert!(!r.ack(a, next).unwrap());
        assert!(r.ack(b2, next).unwrap());
        assert_eq!(r.phase, Phase::Armed { round: next });
    }
    #[test]
    fn admission_and_not_ready_start_do_not_change_counters() {
        let mut r = Room::default();
        assert!(r.enter(2, 22, false).is_err());
        assert_eq!(r.visit, 0);
        let a = r.enter(1, 11, true).unwrap();
        assert!(r.enter(2, 11, false).is_err());
        assert_eq!(r.visit, 1);
        let b = r.enter(2, 22, false).unwrap();
        r.setup(a).unwrap();
        r.setup(b).unwrap();
        assert!(r.begin(a).is_err());
        assert_eq!(r.round, 0);
        r.ready(b).unwrap();
        assert!(r.begin(a).is_ok());
    }
}

#[cfg(test)]
mod abort_tests {
    use super::*;
    #[test]
    fn late_abort_observation_is_bounded_to_captured_survivor_and_never_opens_round() {
        let mut r = Room::default();
        let a = r.enter(1, 11, true).unwrap();
        let b = r.enter(2, 22, false).unwrap();
        r.setup(a).unwrap();
        r.setup(b).unwrap();
        r.ready(b).unwrap();
        let round = r.begin(a).unwrap();
        r.ack(a, round).unwrap();
        r.ack(b, round).unwrap();
        r.leave(a).unwrap();
        assert_eq!(r.phase, Phase::Idle);
        assert!(r.observe_after_abort(a).is_err());
        for _ in 0..64 {
            r.observe_after_abort(b).unwrap();
        }
        assert!(r.observe_after_abort(b).is_err());
        assert_eq!(r.phase, Phase::Idle);
        let a2 = r.enter(1, 12, false).unwrap();
        assert!(r.observe_after_abort(a2).is_err());
        r.setup(a2).unwrap();
        r.ready(a2).unwrap();
        let next = r.begin(b).unwrap();
        assert!(next > round);
        assert!(r.observe_after_abort(b).is_err());
    }
}

/// Existing fixed diagnostic12345+generation policy; not account authentication.
pub(crate) fn wire_key(round: u64) -> io::Result<u32> {
    12345u32
        .checked_add(u32::try_from(round).map_err(|_| io::Error::other("round key exhausted"))?)
        .ok_or_else(|| io::Error::other("round key exhausted"))
}

#[cfg(test)]
mod player_round_tests {
    use super::*;

    #[test]
    fn team_result_perfect_reads_current_death_for_a_teammate_bot_or_player() {
        let mut room = Room::with_allocation(2, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        room.set_allow_coop_single_team_start(true);
        let host = room.enter(1, 11, true).unwrap();
        let teammate = room.enter(2, 22, false).unwrap();
        for key in [host, teammate] {
            room.setup(key).unwrap();
            room.choose(key, Some(0), None).unwrap();
            room.choose(key, None, Some(0)).unwrap();
        }
        room.ready(teammate).unwrap();
        let round = room.begin(host).unwrap();
        room.ack(host, round).unwrap();
        room.ack(teammate, round).unwrap();
        assert!(room.team_result_perfect(0));
        room.members.get_mut(&teammate.identity).unwrap().life.death =
            Some(std::time::Instant::now());
        assert!(!room.team_result_perfect(0));
    }

    #[test]
    fn current_roster_allows_three_then_sparse_two_without_reusing_old_membership_or_round() {
        let mut room = Room::with_allocation(8, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        let mut keys = Vec::new();
        for (id, conn) in [(70000, 11), (42, 22), (900, 33)] {
            let key = room.enter(id, conn, keys.is_empty()).unwrap();
            room.setup(key).unwrap();
            keys.push(key);
        }
        assert!(!room.valid_round_roster()); // One team cannot start a match.
        room.choose(keys[2], None, Some(3)).unwrap();
        room.choose(keys[0], Some(1), None).unwrap();
        assert!(room.valid_round_roster());
        room.ready(keys[1]).unwrap();
        room.ready(keys[2]).unwrap();
        let first = room.begin(keys[0]).unwrap();
        for key in &keys[..2] {
            assert!(!room.ack(*key, first).unwrap());
        }
        assert!(room.ack(keys[2], first).unwrap());
        room.end(first).unwrap();
        for key in &keys {
            room.refreshed(*key, first).unwrap();
        }
        room.leave(keys[1]).unwrap();
        assert!(room.ready(keys[1]).is_err());
        assert_eq!(room.members[&900].slot, 2);
        assert_eq!(room.members[&70000].character, Some(1));
        room.ready(keys[2]).unwrap();
        let second = room.begin(keys[0]).unwrap();
        assert_ne!(first, second);
        assert!(room.ack(keys[0], first).is_err());
        assert!(!room.ack(keys[0], second).unwrap());
        assert!(room.ack(keys[2], second).unwrap());
    }
}

#[cfg(test)]
mod coop_single_team_start_tests {
    use super::*;
    use crate::rules::SlotAllocation;
    use std::time::Instant;

    fn player_room(allow: bool) -> (Room, Membership, Membership) {
        let mut room = Room::with_allocation(2, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        room.set_allow_coop_single_team_start(allow);
        let host = room.enter(101, 11, true).unwrap();
        let guest = room.enter(202, 22, false).unwrap();
        room.setup(host).unwrap();
        room.setup(guest).unwrap();
        room.ready(guest).unwrap();
        (room, host, guest)
    }

    #[test]
    fn single_bomb_recipient_after_either_coop_exit_keeps_multiplayer_journal() {
        for coop in [true, false] {
            let (mut room, host, guest) = player_room(coop);
            if !coop {
                room.choose(guest, None, Some(3)).unwrap();
                if !room.members[&guest.identity].ready {
                    room.ready(guest).unwrap();
                }
            }
            let round = room.begin(host).unwrap();
            room.ack(host, round).unwrap();
            room.ack(guest, round).unwrap();
            assert!(!room.single_bomb_recipient());
            for leaving in [host, guest] {
                let mut remaining = room.clone();
                remaining.depart_player(leaving, Instant::now()).unwrap();
                assert_eq!(remaining.single_bomb_recipient(), coop);
                assert!(!remaining.solo_round());
                assert_eq!(remaining.participants.len(), 2);
            }
        }
    }

    #[test]
    fn golem_objective_counts_each_required_enemy_once_and_resets() {
        let (mut room, host, guest) = player_room(true);
        room.set_emit_f3_spawn_203_204(true);
        let round = room.begin(host).unwrap();
        room.ack(host, round).unwrap();
        room.ack(guest, round).unwrap();
        room.monsters = Some(MonsterObjective::single_wave(GOLEM_COUNT, 4));
        let now = Instant::now();
        let start = room.armed_at.unwrap();
        assert!(!room.monster_timeout(start + std::time::Duration::from_secs(120)));
        assert!(room.monster_timeout(start + std::time::Duration::from_secs(121)));
        assert!(!room.monster_hit(22, now));
        for id in (5..22).rev() {
            assert!(room.monster_hit(id, now));
            assert!(!room.monster_hit(id, now));
        }
        let mut with_bonus = room.clone();
        for id in 0..4 {
            assert!(with_bonus.monster_hit(id, now));
        }
        for r in [&mut with_bonus, &mut room] {
            assert!(r.coop_victory.is_none());
            assert!(r.monster_hit(4, now));
            assert_eq!(r.coop_victory, Some(now));
            assert!(!r.monster_hit(4, now));
            r.reset_for_next_stage(round, 10);
            assert!(r.coop_victory.is_none());
            assert!(r.monsters.is_none());
        }
    }

    #[test]
    fn default_rejects_single_team_player_start() {
        let (mut room, host, _) = player_room(false);
        assert!(!room.valid_round_roster());
        assert!(room.begin(host).is_err());
    }

    #[test]
    fn opt_in_arms_two_team_zero_players_without_an_initial_result() {
        let (mut room, host, guest) = player_room(true);
        assert!(room.valid_round_roster());
        let round = room.begin(host).unwrap();
        assert!(!room.ack(host, round).unwrap());
        assert!(room.ack(guest, round).unwrap());
        assert_eq!(room.phase, Phase::Armed { round });
        assert!(room.coop_single_team_round_active());

        let now = Instant::now();
        for (subtype, tick, at) in [
            (17, 1, now - std::time::Duration::from_secs(1)),
            (19, 2, now),
        ] {
            let report = crate::life::Report {
                subtype,
                slot: 0,
                tick,
                digest: format!("coop-{subtype}:{tick}"),
                forward: None,
            };
            assert!(
                room.members
                    .get_mut(&host.identity)
                    .unwrap()
                    .life
                    .apply(0, &report, at, None)
                    .accepted
            );
        }
        assert!(room.coop_single_team_round_active());

        room.depart_player(guest, now).unwrap();
        assert_eq!(room.phase, Phase::Armed { round });
        assert!(room.coop_single_team_round_active());
    }
}

#[cfg(test)]
mod loading_observation_tests {
    use super::*;
    #[test]
    fn opaque79_never_completes_barrier_and_rejects_wrong_choice_phase_or_duplicate() {
        let mut room = Room::with_allocation(4, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        let a = room.enter(70000, 11, true).unwrap();
        let b = room.enter(42, 22, false).unwrap();
        room.setup(a).unwrap();
        room.setup(b).unwrap();
        room.choose(a, Some(2), None).unwrap();
        room.choose(b, None, Some(3)).unwrap();
        assert!(room.observe_loading79(a, 2).is_err());
        room.ready(b).unwrap();
        let round = room.begin(a).unwrap();
        room.members.get_mut(&b.identity).unwrap().character = Some(3000);
        assert!(room.observe_loading79(b, 184).is_err());
        room.members.get_mut(&b.identity).unwrap().character = Some(3);
        assert!(room.observe_loading79(b, 2).is_err());
        room.observe_loading79(b, 3).unwrap();
        room.observe_loading79(a, 2).unwrap();
        assert!(room.observe_loading79(a, 2).is_err());
        assert!(!room.ack(a, round).unwrap());
        assert!(room.ack(b, round).unwrap());
        assert!(room.observe_loading79(a, 2).is_err());
    }
}

#[cfg(test)]
mod restored_character_tests {
    use super::*;
    #[test]
    fn account_character_restores_before_setup_and_old_visit_cannot_change_new_membership() {
        let mut room = Room::with_allocation(8, SlotAllocation::FirstVacant).unwrap();
        let old = room.enter(70000, 10, true).unwrap();
        room.restore_character(old, 1).unwrap();
        assert_eq!(room.members[&70000].character, Some(1));
        room.setup(old).unwrap();
        assert!(room.restore_character(old, 0).is_err());
        room.leave(old).unwrap();
        let new = room.enter(70000, 11, true).unwrap();
        assert_ne!(new, old);
        assert!(room.restore_character(old, 1).is_err());
        assert!(room.restore_character(new, 4).is_err());
        room.restore_character(new, 0).unwrap();
        assert_eq!(room.members[&70000].character, Some(0));
        assert_eq!(room.members[&70000].slot, 0);
    }
}

#[cfg(test)]
mod map_choice_policy_tests {
    use super::*;
    #[test]
    fn initial_host_map_sync_and_ready_clear_never_authorize_guest_stale_or_active_choice() {
        let mut room = Room::with_allocation(8, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Contiguous(2);
        let host = room.enter(70000, 10, true).unwrap();
        room.choose_map(host).unwrap(); // Native96 is sent before final setup117.
        room.setup(host).unwrap();
        let guest = room.enter(42, 11, false).unwrap();
        room.setup(guest).unwrap();
        room.ready(guest).unwrap();
        assert!(room.choose_map(guest).is_err());
        assert!(room.members[&42].ready);
        room.choose_map(host).unwrap();
        assert!(!room.members[&42].ready);
        room.ready(guest).unwrap();
        let round = room.begin(host).unwrap();
        assert!(room.choose_map(host).is_err());
        room.ack(host, round).unwrap();
        room.ack(guest, round).unwrap();
        assert!(room.choose_map(host).is_err());
        room.leave(host).unwrap();
        assert!(room.choose_map(host).is_err());
    }
}

#[cfg(test)]
mod team97_extended_selection_tests {
    use super::*;
    #[test]
    fn player_round_balanced_teams_accepts_zero_vs_five_and_rejects_six_or_mixed() {
        let mut room = Room::with_allocation(4, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        let host = room.enter(17, 1, true).unwrap();
        let guest = room.enter(19, 2, false).unwrap();
        room.setup(host).unwrap();
        room.setup(guest).unwrap();
        room.choose(guest, None, Some(6)).unwrap();
        assert!(!room.balanced_teams());
        room.choose(guest, None, Some(7)).unwrap();
        assert!(!room.balanced_teams());
        room.choose(guest, None, Some(1)).unwrap();
        assert!(room.balanced_teams());
        room.choose(guest, None, Some(5)).unwrap();
        assert!(room.balanced_teams());
        room.ready(guest).unwrap();
        let round = room.begin(host).unwrap();
        assert!(matches!(room.phase, Phase::Loading { .. }));
        assert!(!room.ack(host, round).unwrap());
        assert!(room.ack(guest, round).unwrap());
        assert_eq!(room.phase, Phase::Armed { round });

        let mut mixed = Room::with_allocation(4, SlotAllocation::FirstVacant).unwrap();
        mixed.round_roster = crate::rules::RoundRoster::Players;
        let a = mixed.enter(1, 1, true).unwrap();
        let b = mixed.enter(2, 2, false).unwrap();
        let c = mixed.enter(3, 3, false).unwrap();
        let d = mixed.enter(4, 4, false).unwrap();
        for k in [a, b, c, d] {
            mixed.setup(k).unwrap();
        }
        mixed.choose(a, None, Some(0)).unwrap();
        mixed.choose(b, None, Some(0)).unwrap();
        mixed.choose(c, None, Some(3)).unwrap();
        mixed.choose(d, None, Some(5)).unwrap();
        assert!(!mixed.balanced_teams());
    }
}
