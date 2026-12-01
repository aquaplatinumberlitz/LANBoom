//! Deterministic, opt-in PvE stage progression for the KR 00967 B3 slice.
//!
//! The inspected client data identifies monster definitions, boss life and
//! anger fields, and script-triggered transitions.  It does not prove server
//! damage, clear, or reward authority.  This module therefore accepts a
//! caller-owned monster table and exposes only validation and projection
//! inputs; it never decodes a wire packet or grants a reward.
#![deny(unsafe_code)]

use std::cmp::min;

pub const MAX_STAGE_COUNT: usize = 64;
pub const MAX_WAVE_COUNT: usize = 64;
pub const MAX_MONSTERS_PER_WAVE: usize = 128;
pub const MAX_MONSTER_HP: u32 = 10_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonsterKind {
    Basic,
    Boss,
    Controller,
}

/// A phase threshold is expressed as remaining HP.  Lower HP means a later
/// phase, matching the client gauge's current/max/anger reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BossProfile {
    pub enrage_hp: u32,
    pub critical_hp: u32,
    /// Remaining-HP thresholds associated with bomb hits.  They are labels
    /// for result projection; they do not grant client-side authority.
    pub bomb_hit_thresholds: Vec<u32>,
}

impl BossProfile {
    pub fn new(enrage_hp: u32, critical_hp: u32) -> Self {
        Self {
            enrage_hp,
            critical_hp,
            bomb_hit_thresholds: Vec::new(),
        }
    }

    pub fn with_bomb_hit_thresholds(mut self, thresholds: Vec<u32>) -> Self {
        self.bomb_hit_thresholds = thresholds;
        self
    }

    fn validate(&self, max_hp: u32) -> Result<(), ProgressionError> {
        if self.enrage_hp > max_hp
            || self.critical_hp > self.enrage_hp
            || self
                .bomb_hit_thresholds
                .iter()
                .any(|threshold| *threshold > max_hp)
        {
            return Err(ProgressionError::InvalidDefinition);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BossPhase {
    Normal,
    Enraged,
    Critical,
    Defeated,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonsterDefinition {
    pub id: u32,
    pub class_id: u32,
    pub kind: MonsterKind,
    pub max_hp: u32,
    pub from_start: bool,
    pub listen_class: Option<u32>,
    pub no_influence_game_end: bool,
    pub boss: Option<BossProfile>,
}

impl MonsterDefinition {
    pub fn new(id: u32, class_id: u32, kind: MonsterKind, max_hp: u32) -> Self {
        Self {
            id,
            class_id,
            kind,
            max_hp,
            from_start: false,
            listen_class: None,
            no_influence_game_end: kind == MonsterKind::Controller,
            boss: None,
        }
    }

    pub fn boss(id: u32, class_id: u32, max_hp: u32, enrage_hp: u32, critical_hp: u32) -> Self {
        Self {
            id,
            class_id,
            kind: MonsterKind::Boss,
            max_hp,
            from_start: false,
            listen_class: None,
            no_influence_game_end: false,
            boss: Some(BossProfile::new(enrage_hp, critical_hp)),
        }
    }

    pub fn with_from_start(mut self, from_start: bool) -> Self {
        self.from_start = from_start;
        self
    }

    pub fn with_listen_class(mut self, listen_class: u32) -> Self {
        self.listen_class = Some(listen_class);
        self
    }

    pub fn with_no_influence_game_end(mut self, no_influence_game_end: bool) -> Self {
        self.no_influence_game_end = no_influence_game_end;
        self
    }

    pub fn with_boss_profile(mut self, profile: BossProfile) -> Self {
        self.kind = MonsterKind::Boss;
        self.boss = Some(profile);
        self
    }

    fn validate(&self) -> Result<(), ProgressionError> {
        if self.id == 0 || self.class_id == 0 || self.max_hp == 0 || self.max_hp > MAX_MONSTER_HP {
            return Err(ProgressionError::InvalidDefinition);
        }
        if self.kind == MonsterKind::Boss && self.boss.is_none() {
            return Err(ProgressionError::InvalidDefinition);
        }
        if let Some(profile) = &self.boss {
            profile.validate(self.max_hp)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WaveDefinition {
    pub id: u16,
    pub monsters: Vec<MonsterDefinition>,
}

impl WaveDefinition {
    pub fn new(id: u16, monsters: Vec<MonsterDefinition>) -> Self {
        Self { id, monsters }
    }

    fn validate(&self) -> Result<(), ProgressionError> {
        if self.id == 0 || self.monsters.is_empty() || self.monsters.len() > MAX_MONSTERS_PER_WAVE {
            return Err(ProgressionError::InvalidDefinition);
        }
        for (index, monster) in self.monsters.iter().enumerate() {
            monster.validate()?;
            if self.monsters[..index]
                .iter()
                .any(|previous| previous.id == monster.id)
            {
                return Err(ProgressionError::DuplicateMonster);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageDefinition {
    pub id: u16,
    pub waves: Vec<WaveDefinition>,
}

impl StageDefinition {
    pub fn new(id: u16, waves: Vec<WaveDefinition>) -> Self {
        Self { id, waves }
    }

    fn validate(&self) -> Result<(), ProgressionError> {
        if self.id == 0 || self.waves.is_empty() || self.waves.len() > MAX_WAVE_COUNT {
            return Err(ProgressionError::InvalidDefinition);
        }
        for (index, wave) in self.waves.iter().enumerate() {
            wave.validate()?;
            if self.waves[..index]
                .iter()
                .any(|previous| previous.id == wave.id)
            {
                return Err(ProgressionError::DuplicateWave);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonsterTable {
    pub stages: Vec<StageDefinition>,
}

impl MonsterTable {
    pub fn new(stages: Vec<StageDefinition>) -> Result<Self, ProgressionError> {
        if stages.is_empty() || stages.len() > MAX_STAGE_COUNT {
            return Err(ProgressionError::InvalidDefinition);
        }
        for (index, stage) in stages.iter().enumerate() {
            stage.validate()?;
            if stages[..index]
                .iter()
                .any(|previous| previous.id == stage.id)
            {
                return Err(ProgressionError::DuplicateStage);
            }
        }
        Ok(Self { stages })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProgressionConfig {
    pub enabled: bool,
}

impl ProgressionConfig {
    pub const fn opt_in() -> Self {
        Self { enabled: true }
    }

    pub const fn disabled() -> Self {
        Self { enabled: false }
    }
}

impl Default for ProgressionConfig {
    fn default() -> Self {
        Self::disabled()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressionError {
    Disabled,
    InvalidDefinition,
    DuplicateStage,
    DuplicateWave,
    DuplicateMonster,
    InvalidActor,
    InvalidTransition,
    UnknownMonster,
    InvalidDamage,
    InvalidSequence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProgressionState {
    Ready { stage: u16, wave: u16 },
    Active { stage: u16, wave: u16 },
    WaveCleared { stage: u16, wave: u16 },
    StageCleared { stage: u16 },
    Victory,
    Wiped { stage: u16 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BombHit {
    pub actor_id: u32,
    pub attack_sequence: u64,
    pub monster_id: u32,
    pub damage: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HitResult {
    pub monster_id: u32,
    pub damage_requested: u32,
    pub damage_applied: u32,
    pub overkill: u32,
    pub hp_remaining: u32,
    pub phase_before: BossPhase,
    pub phase_after: BossPhase,
    pub phase_changed: bool,
    pub bomb_thresholds_crossed: u16,
    pub wave_cleared: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdvanceResult {
    NextWave { stage: u16, wave: u16 },
    NextStage { stage: u16, wave: u16 },
    Victory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerminalOutcome {
    Victory,
    Wipe,
}

/// Inputs for the result service.  The progression engine never assigns an
/// item, experience, or currency value because the reviewed KR evidence does
/// not establish reward authority or payload semantics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResultProjectionInput {
    pub outcome: TerminalOutcome,
    pub stage_id: u16,
    pub waves_cleared: u16,
    pub defeated: u32,
    pub total_damage: u64,
    pub boss_defeated: bool,
}

pub type RewardProjectionInput = ResultProjectionInput;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ActiveMonster {
    id: u32,
    hp: u32,
    no_influence_game_end: bool,
    boss: Option<BossProfileRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BossProfileRef {
    enrage_hp: u32,
    critical_hp: u32,
}

impl BossProfileRef {
    fn phase(self, hp: u32) -> BossPhase {
        if hp == 0 {
            BossPhase::Defeated
        } else if hp <= self.critical_hp {
            BossPhase::Critical
        } else if hp <= self.enrage_hp {
            BossPhase::Enraged
        } else {
            BossPhase::Normal
        }
    }
}

pub struct StageProgression {
    table: MonsterTable,
    state: ProgressionState,
    stage_index: usize,
    wave_index: usize,
    actor_id: u32,
    last_sequence: u64,
    active: Vec<ActiveMonster>,
    waves_cleared: u16,
    defeated: u32,
    total_damage: u64,
    boss_defeated: bool,
    last_result: Option<ResultProjectionInput>,
}

impl StageProgression {
    pub fn new(table: MonsterTable, config: ProgressionConfig) -> Result<Self, ProgressionError> {
        if !config.enabled {
            return Err(ProgressionError::Disabled);
        }
        let (first_stage_id, first_wave_id) = {
            let first_stage = table
                .stages
                .first()
                .ok_or(ProgressionError::InvalidDefinition)?;
            let first_wave = first_stage
                .waves
                .first()
                .ok_or(ProgressionError::InvalidDefinition)?;
            (first_stage.id, first_wave.id)
        };
        Ok(Self {
            table,
            state: ProgressionState::Ready {
                stage: first_stage_id,
                wave: first_wave_id,
            },
            stage_index: 0,
            wave_index: 0,
            actor_id: 0,
            last_sequence: 0,
            active: Vec::new(),
            waves_cleared: 0,
            defeated: 0,
            total_damage: 0,
            boss_defeated: false,
            last_result: None,
        })
    }

    pub fn opt_in(table: MonsterTable) -> Result<Self, ProgressionError> {
        Self::new(table, ProgressionConfig::opt_in())
    }

    pub fn state(&self) -> ProgressionState {
        self.state
    }

    pub fn actor_id(&self) -> Option<u32> {
        (self.actor_id != 0).then_some(self.actor_id)
    }

    pub fn current_stage(&self) -> u16 {
        self.table.stages[self.stage_index].id
    }

    pub fn current_wave(&self) -> u16 {
        self.table.stages[self.stage_index].waves[self.wave_index].id
    }

    pub fn monster_hp(&self, monster_id: u32) -> Option<u32> {
        self.active
            .iter()
            .find(|monster| monster.id == monster_id)
            .map(|monster| monster.hp)
    }

    pub fn last_result(&self) -> Option<ResultProjectionInput> {
        self.last_result
    }

    pub fn start(&mut self, actor_id: u32) -> Result<(), ProgressionError> {
        if actor_id == 0 {
            return Err(ProgressionError::InvalidActor);
        }
        if !matches!(self.state, ProgressionState::Ready { .. }) || self.actor_id != 0 {
            return Err(ProgressionError::InvalidTransition);
        }
        self.actor_id = actor_id;
        self.activate_wave();
        Ok(())
    }

    fn activate_wave(&mut self) {
        let wave = &self.table.stages[self.stage_index].waves[self.wave_index];
        self.active = wave
            .monsters
            .iter()
            .map(|monster| ActiveMonster {
                id: monster.id,
                hp: monster.max_hp,
                no_influence_game_end: monster.no_influence_game_end,
                boss: monster.boss.as_ref().map(|profile| BossProfileRef {
                    enrage_hp: profile.enrage_hp,
                    critical_hp: profile.critical_hp,
                }),
            })
            .collect();
        let stage = self.table.stages[self.stage_index].id;
        self.state = if self
            .active
            .iter()
            .all(|monster| monster.no_influence_game_end)
        {
            ProgressionState::WaveCleared {
                stage,
                wave: wave.id,
            }
        } else {
            ProgressionState::Active {
                stage,
                wave: wave.id,
            }
        };
    }

    pub fn apply_bomb_hit(&mut self, hit: BombHit) -> Result<HitResult, ProgressionError> {
        if !matches!(self.state, ProgressionState::Active { .. }) || self.actor_id == 0 {
            return Err(ProgressionError::InvalidTransition);
        }
        if hit.actor_id != self.actor_id {
            return Err(ProgressionError::InvalidActor);
        }
        if hit.attack_sequence <= self.last_sequence {
            return Err(ProgressionError::InvalidSequence);
        }
        if hit.damage == 0 {
            return Err(ProgressionError::InvalidDamage);
        }
        let monster_index = self
            .active
            .iter()
            .position(|monster| monster.id == hit.monster_id)
            .ok_or(ProgressionError::UnknownMonster)?;
        if self.active[monster_index].hp == 0 {
            return Err(ProgressionError::InvalidDamage);
        }
        self.last_sequence = hit.attack_sequence;
        let hp_before = self.active[monster_index].hp;
        let applied = min(hit.damage, hp_before);
        self.active[monster_index].hp -= applied;
        self.total_damage = self.total_damage.saturating_add(u64::from(applied));
        let boss = self.active[monster_index].boss;
        let hp_after = self.active[monster_index].hp;
        let phase_before = boss.map_or(BossPhase::Normal, |profile| profile.phase(hp_before));
        let phase_after = boss.map_or(BossPhase::Normal, |profile| profile.phase(hp_after));
        if hp_after == 0 {
            self.defeated = self.defeated.saturating_add(1);
            if boss.is_some() {
                self.boss_defeated = true;
            }
        }
        let bomb_thresholds_crossed =
            self.crossed_bomb_thresholds(hit.monster_id, hp_before, hp_after);
        let wave_cleared = self
            .active
            .iter()
            .all(|entry| entry.no_influence_game_end || entry.hp == 0);
        if wave_cleared {
            self.waves_cleared = self.waves_cleared.saturating_add(1);
            let stage = self.table.stages[self.stage_index].id;
            let wave = self.table.stages[self.stage_index].waves[self.wave_index].id;
            self.state = ProgressionState::WaveCleared { stage, wave };
        }
        Ok(HitResult {
            monster_id: hit.monster_id,
            damage_requested: hit.damage,
            damage_applied: applied,
            overkill: hit.damage.saturating_sub(applied),
            hp_remaining: hp_after,
            phase_before,
            phase_after,
            phase_changed: phase_before != phase_after,
            bomb_thresholds_crossed,
            wave_cleared,
        })
    }

    fn crossed_bomb_thresholds(&self, monster_id: u32, before: u32, after: u32) -> u16 {
        let definition = self.table.stages[self.stage_index].waves[self.wave_index]
            .monsters
            .iter()
            .find(|monster| monster.id == monster_id);
        definition
            .and_then(|monster| monster.boss.as_ref())
            .map(|profile| {
                profile
                    .bomb_hit_thresholds
                    .iter()
                    .filter(|threshold| before > **threshold && after <= **threshold)
                    .count()
                    .min(usize::from(u16::MAX)) as u16
            })
            .unwrap_or(0)
    }

    pub fn advance(&mut self) -> Result<AdvanceResult, ProgressionError> {
        let stage = match self.state {
            ProgressionState::WaveCleared { stage, .. } => stage,
            _ => return Err(ProgressionError::InvalidTransition),
        };
        let wave_count = self.table.stages[self.stage_index].waves.len();
        if self.wave_index + 1 < wave_count {
            self.wave_index += 1;
            let next_wave = self.table.stages[self.stage_index].waves[self.wave_index].id;
            self.activate_wave();
            return Ok(AdvanceResult::NextWave {
                stage,
                wave: next_wave,
            });
        }
        self.state = ProgressionState::StageCleared { stage };
        if self.stage_index + 1 < self.table.stages.len() {
            self.stage_index += 1;
            self.wave_index = 0;
            self.activate_wave();
            return Ok(AdvanceResult::NextStage {
                stage: self.table.stages[self.stage_index].id,
                wave: self.table.stages[self.stage_index].waves[0].id,
            });
        }
        self.state = ProgressionState::Victory;
        let projection = self.projection(TerminalOutcome::Victory, stage);
        self.last_result = Some(projection);
        Ok(AdvanceResult::Victory)
    }

    pub fn wipe(&mut self) -> Result<ResultProjectionInput, ProgressionError> {
        let stage = match self.state {
            ProgressionState::Ready { stage, .. }
            | ProgressionState::Active { stage, .. }
            | ProgressionState::WaveCleared { stage, .. }
            | ProgressionState::StageCleared { stage } => stage,
            _ => return Err(ProgressionError::InvalidTransition),
        };
        self.state = ProgressionState::Wiped { stage };
        let projection = self.projection(TerminalOutcome::Wipe, stage);
        self.last_result = Some(projection);
        Ok(projection)
    }

    pub fn fail(&mut self) -> Result<ResultProjectionInput, ProgressionError> {
        self.wipe()
    }

    pub fn result_projection_input(&self) -> Option<ResultProjectionInput> {
        self.last_result
    }

    pub fn reward_projection_input(&self) -> Option<RewardProjectionInput> {
        self.last_result
    }

    fn projection(&self, outcome: TerminalOutcome, stage_id: u16) -> ResultProjectionInput {
        ResultProjectionInput {
            outcome,
            stage_id,
            waves_cleared: self.waves_cleared,
            defeated: self.defeated,
            total_damage: self.total_damage,
            boss_defeated: self.boss_defeated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regular(id: u32, hp: u32) -> MonsterDefinition {
        MonsterDefinition::new(id, id, MonsterKind::Basic, hp)
    }

    fn two_stage_table() -> MonsterTable {
        MonsterTable::new(vec![
            StageDefinition::new(
                1,
                vec![
                    WaveDefinition::new(1, vec![regular(1, 10), regular(2, 5)]),
                    WaveDefinition::new(2, vec![regular(3, 4)]),
                ],
            ),
            StageDefinition::new(2, vec![WaveDefinition::new(1, vec![regular(4, 3)])]),
        ])
        .expect("fixture table is valid")
    }

    #[test]
    fn disabled_engine_fails_closed() {
        let table = two_stage_table();
        assert!(matches!(
            StageProgression::new(table, ProgressionConfig::disabled()),
            Err(ProgressionError::Disabled)
        ));
    }

    #[test]
    fn multi_wave_and_multi_stage_clear() {
        let mut engine = StageProgression::opt_in(two_stage_table()).expect("engine");
        engine.start(7).expect("start");
        let first = engine
            .apply_bomb_hit(BombHit {
                actor_id: 7,
                attack_sequence: 1,
                monster_id: 1,
                damage: 10,
            })
            .expect("first hit");
        assert!(!first.wave_cleared);
        engine
            .apply_bomb_hit(BombHit {
                actor_id: 7,
                attack_sequence: 2,
                monster_id: 2,
                damage: 5,
            })
            .expect("second hit");
        assert_eq!(
            engine.advance().expect("wave advance"),
            AdvanceResult::NextWave { stage: 1, wave: 2 }
        );
        engine
            .apply_bomb_hit(BombHit {
                actor_id: 7,
                attack_sequence: 3,
                monster_id: 3,
                damage: 4,
            })
            .expect("third hit");
        assert_eq!(
            engine.advance().expect("stage advance"),
            AdvanceResult::NextStage { stage: 2, wave: 1 }
        );
        engine
            .apply_bomb_hit(BombHit {
                actor_id: 7,
                attack_sequence: 4,
                monster_id: 4,
                damage: 3,
            })
            .expect("final hit");
        assert_eq!(engine.advance().expect("victory"), AdvanceResult::Victory);
        assert_eq!(engine.state(), ProgressionState::Victory);
        assert_eq!(engine.last_result().expect("projection").defeated, 4);
    }

    #[test]
    fn boss_phase_and_bomb_thresholds_are_deterministic() {
        let boss = MonsterDefinition::boss(9, 1000, 450, 150, 50).with_boss_profile(
            BossProfile::new(150, 50).with_bomb_hit_thresholds(vec![300, 150, 50]),
        );
        let table = MonsterTable::new(vec![StageDefinition::new(
            1,
            vec![WaveDefinition::new(1, vec![boss])],
        )])
        .expect("boss table");
        let mut engine = StageProgression::opt_in(table).expect("engine");
        engine.start(1).expect("start");
        let enraged = engine
            .apply_bomb_hit(BombHit {
                actor_id: 1,
                attack_sequence: 1,
                monster_id: 9,
                damage: 300,
            })
            .expect("enrage hit");
        assert_eq!(enraged.phase_after, BossPhase::Enraged);
        assert_eq!(enraged.bomb_thresholds_crossed, 2);
        let critical = engine
            .apply_bomb_hit(BombHit {
                actor_id: 1,
                attack_sequence: 2,
                monster_id: 9,
                damage: 100,
            })
            .expect("critical hit");
        assert_eq!(critical.phase_after, BossPhase::Critical);
        assert_eq!(critical.bomb_thresholds_crossed, 1);
    }

    #[test]
    fn overkill_clamps_and_invalid_actor_or_damage_is_rejected() {
        let table = MonsterTable::new(vec![StageDefinition::new(
            1,
            vec![WaveDefinition::new(1, vec![regular(1, 5)])],
        )])
        .expect("table");
        let mut engine = StageProgression::opt_in(table).expect("engine");
        engine.start(4).expect("start");
        assert_eq!(
            engine.apply_bomb_hit(BombHit {
                actor_id: 5,
                attack_sequence: 1,
                monster_id: 1,
                damage: 1,
            }),
            Err(ProgressionError::InvalidActor)
        );
        assert_eq!(
            engine.apply_bomb_hit(BombHit {
                actor_id: 4,
                attack_sequence: 1,
                monster_id: 1,
                damage: 0,
            }),
            Err(ProgressionError::InvalidDamage)
        );
        let result = engine
            .apply_bomb_hit(BombHit {
                actor_id: 4,
                attack_sequence: 1,
                monster_id: 1,
                damage: 99,
            })
            .expect("overkill");
        assert_eq!(result.damage_applied, 5);
        assert_eq!(result.overkill, 94);
        assert_eq!(result.hp_remaining, 0);
    }

    #[test]
    fn wipe_is_terminal_and_projects_failure() {
        let table = MonsterTable::new(vec![StageDefinition::new(
            3,
            vec![WaveDefinition::new(7, vec![regular(1, 8)])],
        )])
        .expect("table");
        let mut engine = StageProgression::opt_in(table).expect("engine");
        engine.start(2).expect("start");
        let result = engine.wipe().expect("wipe");
        assert_eq!(result.outcome, TerminalOutcome::Wipe);
        assert_eq!(result.stage_id, 3);
        assert_eq!(engine.state(), ProgressionState::Wiped { stage: 3 });
        assert_eq!(engine.advance(), Err(ProgressionError::InvalidTransition));
    }
}

/// Explicit map/authority inputs for the room adapter. A map ID alone does not
/// identify a boss or prove a StageClear sequence.
#[derive(Clone, Copy, Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StageClearMap {
    pub map_code: u16,
    pub boss_object_id: u16,
    pub boss_hp: u8,
}

#[derive(Clone, Debug)]
pub(crate) struct StageClearRun {
    pub round: u64,
    pub index: usize,
    pub pending: Option<StageClearBarrier>,
}

#[derive(Clone, Debug)]
pub(crate) struct StageClearBarrier {
    waiting: std::collections::BTreeSet<crate::room::Membership>,
    delivered: std::collections::BTreeSet<crate::room::Membership>,
    deadline: std::time::Instant,
}

impl StageClearBarrier {
    pub(crate) fn new(
        roster: impl IntoIterator<Item = crate::room::Membership>,
        now: std::time::Instant,
    ) -> Self {
        Self {
            waiting: roster.into_iter().collect(),
            delivered: Default::default(),
            deadline: now + std::time::Duration::from_secs(15),
        }
    }

    pub(crate) fn expired(&self, now: std::time::Instant) -> bool {
        now >= self.deadline
    }

    pub(crate) fn delivered(&mut self, member: crate::room::Membership) {
        if self.waiting.contains(&member) {
            self.delivered.insert(member);
        }
    }

    pub(crate) fn acknowledge(
        &mut self,
        member: crate::room::Membership,
        now: std::time::Instant,
    ) -> Result<bool, ProgressionError> {
        if self.expired(now) || !self.delivered.remove(&member) || !self.waiting.remove(&member) {
            return Err(ProgressionError::InvalidTransition);
        }
        Ok(self.waiting.is_empty())
    }
}
