//! Pure F3 PvE relay policy for one round. Host election, HP and clear rules
//! are local server policy. See the B3 protocol notes #870, #881 and #883.
//! The C→S 204 input and the 132/180 outputs below are logical events: the
//! inbound 204 layout and the outbound 132/180 bodies are not established here.

use std::collections::BTreeMap;

use kr_wire::kr00967::f3_pve::MonActionDelegationCandidate;

use crate::f3_pve_runtime::{MAX_MONSTER_HP, MAX_MONSTERS_PER_WAVE, MAX_WAVES};
use crate::room::PlayerId;

pub const MAX_ACTORS: usize = MonActionDelegationCandidate::OWNER_SLOT_COUNT as usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorSlot {
    pub actor_id: PlayerId,
    pub slot: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonHost {
    pub actor: ActorSlot,
    pub generation: u64,
}

impl MonHost {
    pub const OPCODE: u32 = 132;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorLoss {
    Died,
    Left,
}

/// Connected peers in slot order, including the host and any dead peers
/// still in the round. Death removes host eligibility; departure removes delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipients {
    ids: [PlayerId; MAX_ACTORS],
    len: usize,
}

impl Recipients {
    pub fn as_slice(&self) -> &[PlayerId] {
        &self.ids[..self.len]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Broadcast<T> {
    pub recipients: Recipients,
    pub event: T,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HostChange {
    /// None means authority was revoked and no active peer can replace it.
    pub mon_host: Option<MonHost>,
    /// Send the host announcement before redelegating any surviving objects.
    pub delegations: Vec<MonActionDelegationCandidate>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StagePlan {
    /// Nonzero, increasing stage ID supplied by the server for this round.
    pub stage: u8,
    pub wave_count: u16,
    /// Requires a boss spawn in the final wave before this stage may clear.
    pub boss_required: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    AwaitingStage,
    AwaitingWave { stage: u8, wave: u16 },
    Active { stage: u8, wave: u16 },
    Cleared { stage: u8 },
}

/// A server-resolved spawn for 203. HP and boss identity come from the
/// server's definition, since the raw spawn body does not establish them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spawn203 {
    pub object_id: u16,
    pub max_hp: u32,
    pub boss: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonsterState {
    pub hp: u32,
    pub max_hp: u32,
    pub boss: bool,
}

impl MonsterState {
    pub const fn defeated(self) -> bool {
        self.hp == 0
    }
}

/// Normalized 204 request. The adapter supplies actor and context from the
/// authenticated connection and its dispatch context, never from packet claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MonAction204 {
    pub actor_id: PlayerId,
    pub round_epoch: u64,
    pub stage: u8,
    pub host_generation: u64,
    pub object_id: u16,
}

/// One hit resolved by the server's bomb logic. Sequence numbers increase
/// per actor across the round, with a distinct number for each accepted hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BombDamage {
    pub actor_id: PlayerId,
    pub round_epoch: u64,
    pub stage: u8,
    pub sequence: u64,
    pub object_id: u16,
    pub damage: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StageTransition180 {
    pub cleared_stage: u8,
}

impl StageTransition180 {
    pub const OPCODE: u32 = 180;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageOutcome {
    pub remaining_hp: u32,
    /// Only the hit that clears the final wave produces a 180 intent.
    pub transition: Option<Broadcast<StageTransition180>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelayError {
    InvalidRoundEpoch,
    InvalidRoster,
    UnknownActor,
    InactiveActor,
    NoHost,
    NotHost,
    StaleRound,
    StaleHostGeneration,
    InvalidStage,
    InvalidWave,
    InvalidTransition,
    InvalidSpawn,
    DuplicateMonster,
    BossRequired,
    UnknownMonster,
    MonsterDefeated,
    InvalidDamage,
    StaleDamageSequence,
}

#[derive(Clone, Copy)]
struct Member {
    actor_id: PlayerId,
    alive: bool,
    last_damage_sequence: u64,
}

pub struct MonActionRelay {
    round_epoch: u64,
    roster: [Option<Member>; MAX_ACTORS],
    mon_host: Option<MonHost>,
    phase: Phase,
    plan: Option<StagePlan>,
    // Retain defeated objects until stage rollover so 203 cannot reuse an ID
    // within the stage. The wave and spawn limits bound this registry.
    monsters: BTreeMap<u16, MonsterState>,
    living: usize,
}

impl MonActionRelay {
    /// Start from the server's active roster. A new round must use a fresh epoch.
    pub fn new(round_epoch: u64, actors: &[ActorSlot]) -> Result<Self, RelayError> {
        if round_epoch == 0 {
            return Err(RelayError::InvalidRoundEpoch);
        }
        if actors.is_empty() || actors.len() > MAX_ACTORS {
            return Err(RelayError::InvalidRoster);
        }
        let mut roster: [Option<Member>; MAX_ACTORS] = [None; MAX_ACTORS];
        for &ActorSlot { actor_id, slot } in actors {
            let index = usize::from(slot);
            if actor_id == 0
                || index >= MAX_ACTORS
                || roster[index].is_some()
                || roster.iter().flatten().any(|m| m.actor_id == actor_id)
            {
                return Err(RelayError::InvalidRoster);
            }
            roster[index] = Some(Member {
                actor_id,
                alive: true,
                last_damage_sequence: 0,
            });
        }
        Ok(Self {
            round_epoch,
            mon_host: elect_host(&roster, 1),
            roster,
            phase: Phase::AwaitingStage,
            plan: None,
            monsters: BTreeMap::new(),
            living: 0,
        })
    }

    pub fn mon_host(&self) -> Option<MonHost> {
        self.mon_host
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn monster(&self, object_id: u16) -> Option<MonsterState> {
        self.monsters.get(&object_id).copied()
    }

    pub fn recipients(&self) -> Recipients {
        let mut recipients = Recipients {
            ids: [0; MAX_ACTORS],
            len: 0,
        };
        for member in self.roster.iter().flatten() {
            recipients.ids[recipients.len] = member.actor_id;
            recipients.len += 1;
        }
        recipients
    }

    pub fn lose_actor(
        &mut self,
        actor_id: PlayerId,
        loss: ActorLoss,
    ) -> Result<Option<Broadcast<HostChange>>, RelayError> {
        let (slot, mut member) = self.member(actor_id)?;
        self.roster[slot] = match loss {
            ActorLoss::Died if !member.alive => return Err(RelayError::InactiveActor),
            ActorLoss::Died => {
                member.alive = false;
                Some(member)
            }
            ActorLoss::Left => None,
        };
        let Some(old_host) = self.mon_host.filter(|host| host.actor.actor_id == actor_id) else {
            return Ok(None);
        };

        // The roster can only shrink; there can be at most MAX_ACTORS elections.
        self.mon_host = elect_host(&self.roster, old_host.generation + 1);
        let mut delegations = Vec::new();
        if let Some(host) = self.mon_host
            && matches!(self.phase, Phase::Active { .. })
        {
            delegations.reserve_exact(self.living);
            for (&object_id, monster) in &self.monsters {
                if !monster.defeated() {
                    delegations.push(delegation(object_id, host.actor.slot));
                }
            }
        }
        Ok(Some(self.broadcast(HostChange {
            mon_host: self.mon_host,
            delegations,
        })))
    }

    /// Open a server-selected stage either at round start or after 180.
    pub fn begin_stage(&mut self, plan: StagePlan) -> Result<(), RelayError> {
        if self.mon_host.is_none() {
            return Err(RelayError::NoHost);
        }
        match self.phase {
            Phase::AwaitingStage => {}
            Phase::Cleared { stage } if plan.stage > stage => {}
            Phase::Cleared { .. } => return Err(RelayError::InvalidStage),
            _ => return Err(RelayError::InvalidTransition),
        }
        if plan.stage == 0 {
            return Err(RelayError::InvalidStage);
        }
        if !(1..=MAX_WAVES).contains(&plan.wave_count) {
            return Err(RelayError::InvalidWave);
        }
        self.plan = Some(plan);
        self.monsters.clear();
        self.phase = Phase::AwaitingWave {
            stage: plan.stage,
            wave: 1,
        };
        Ok(())
    }

    /// Register a complete wave of 203 spawns atomically. Its 204 delegations
    /// follow the 203s in input order. Partial batches cannot clear a wave.
    pub fn spawn_wave(
        &mut self,
        stage: u8,
        wave: u16,
        spawns: &[Spawn203],
    ) -> Result<Broadcast<Vec<MonActionDelegationCandidate>>, RelayError> {
        let host = self.mon_host.ok_or(RelayError::NoHost)?;
        let Phase::AwaitingWave {
            stage: expected_stage,
            wave: expected_wave,
        } = self.phase
        else {
            return Err(RelayError::InvalidTransition);
        };
        if stage != expected_stage {
            return Err(RelayError::InvalidStage);
        }
        if wave != expected_wave {
            return Err(RelayError::InvalidWave);
        }
        if spawns.is_empty() || spawns.len() > MAX_MONSTERS_PER_WAVE {
            return Err(RelayError::InvalidSpawn);
        }
        let plan = self.plan.ok_or(RelayError::InvalidTransition)?;
        for (index, spawn) in spawns.iter().enumerate() {
            if spawn.object_id == 0 || !(1..=MAX_MONSTER_HP).contains(&spawn.max_hp) {
                return Err(RelayError::InvalidSpawn);
            }
            if self.monsters.contains_key(&spawn.object_id)
                || spawns[..index]
                    .iter()
                    .any(|s| s.object_id == spawn.object_id)
            {
                return Err(RelayError::DuplicateMonster);
            }
        }
        if plan.boss_required && wave == plan.wave_count && !spawns.iter().any(|s| s.boss) {
            return Err(RelayError::BossRequired);
        }
        let mut delegations = Vec::with_capacity(spawns.len());
        for spawn in spawns {
            self.monsters.insert(
                spawn.object_id,
                MonsterState {
                    hp: spawn.max_hp,
                    max_hp: spawn.max_hp,
                    boss: spawn.boss,
                },
            );
            delegations.push(delegation(spawn.object_id, host.actor.slot));
        }
        self.living = spawns.len();
        self.phase = Phase::Active { stage, wave };
        Ok(self.broadcast(delegations))
    }

    pub fn relay_mon_action(
        &self,
        action: MonAction204,
    ) -> Result<Broadcast<MonActionDelegationCandidate>, RelayError> {
        self.member(action.actor_id)?;
        let host = self.mon_host.ok_or(RelayError::NoHost)?;
        if action.actor_id != host.actor.actor_id {
            return Err(RelayError::NotHost);
        }
        if action.host_generation != host.generation {
            return Err(RelayError::StaleHostGeneration);
        }
        self.active_wave(action.round_epoch, action.stage)?;
        self.live_monster(action.object_id)?;
        Ok(self.broadcast(delegation(action.object_id, host.actor.slot)))
    }

    /// Apply server-resolved damage, clamping a lethal hit at zero HP.
    /// All tracked monsters in a wave count toward clear in this policy.
    pub fn apply_bomb_damage(&mut self, hit: BombDamage) -> Result<DamageOutcome, RelayError> {
        let (slot, mut member) = self.member(hit.actor_id)?;
        if !member.alive {
            return Err(RelayError::InactiveActor);
        }
        let wave = self.active_wave(hit.round_epoch, hit.stage)?;
        let plan = self.plan.ok_or(RelayError::InvalidTransition)?;
        if hit.sequence <= member.last_damage_sequence {
            return Err(RelayError::StaleDamageSequence);
        }
        if !(1..=MAX_MONSTER_HP).contains(&hit.damage) {
            return Err(RelayError::InvalidDamage);
        }
        let monster = self
            .monsters
            .get_mut(&hit.object_id)
            .ok_or(RelayError::UnknownMonster)?;
        if monster.defeated() {
            return Err(RelayError::MonsterDefeated);
        }

        monster.hp = monster.hp.saturating_sub(hit.damage);
        let remaining_hp = monster.hp;
        member.last_damage_sequence = hit.sequence;
        self.roster[slot] = Some(member);
        let mut transition = None;
        if remaining_hp == 0 {
            self.living -= 1;
            if self.living == 0 {
                let stage = hit.stage;
                self.phase = if wave == plan.wave_count {
                    transition = Some(self.broadcast(StageTransition180 {
                        cleared_stage: stage,
                    }));
                    Phase::Cleared { stage }
                } else {
                    Phase::AwaitingWave {
                        stage,
                        wave: wave + 1,
                    }
                };
            }
        }
        Ok(DamageOutcome {
            remaining_hp,
            transition,
        })
    }

    fn member(&self, actor_id: PlayerId) -> Result<(usize, Member), RelayError> {
        self.roster
            .iter()
            .enumerate()
            .find_map(|(slot, member)| member.filter(|m| m.actor_id == actor_id).map(|m| (slot, m)))
            .ok_or(RelayError::UnknownActor)
    }

    fn active_wave(&self, round_epoch: u64, stage: u8) -> Result<u16, RelayError> {
        if round_epoch != self.round_epoch {
            return Err(RelayError::StaleRound);
        }
        match self.phase {
            Phase::Active {
                stage: current,
                wave,
            } if current == stage => Ok(wave),
            Phase::Active { .. } => Err(RelayError::InvalidStage),
            _ => Err(RelayError::InvalidTransition),
        }
    }

    fn live_monster(&self, object_id: u16) -> Result<(), RelayError> {
        match self.monster(object_id) {
            None => Err(RelayError::UnknownMonster),
            Some(monster) if monster.defeated() => Err(RelayError::MonsterDefeated),
            Some(_) => Ok(()),
        }
    }

    fn broadcast<T>(&self, event: T) -> Broadcast<T> {
        Broadcast {
            recipients: self.recipients(),
            event,
        }
    }
}

fn elect_host(roster: &[Option<Member>; MAX_ACTORS], generation: u64) -> Option<MonHost> {
    roster.iter().enumerate().find_map(|(slot, member)| {
        member.filter(|m| m.alive).map(|m| MonHost {
            actor: ActorSlot {
                actor_id: m.actor_id,
                slot: slot as u8,
            },
            generation,
        })
    })
}

fn delegation(object_id: u16, owner_slot: u8) -> MonActionDelegationCandidate {
    MonActionDelegationCandidate {
        opcode: MonActionDelegationCandidate::OPCODE,
        object_id,
        owner_slot,
    }
}
