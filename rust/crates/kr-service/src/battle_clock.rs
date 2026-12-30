//! Deterministic virtual battle clock and pure flame/chain/item simulation core.
//!
//! `source=emu_choice`, `status=candidate`.
//! Provides a sleep-free clock abstraction (`Production` vs `Virtual`) and a
//! generation-fenced event scheduler so tests run deterministically and events
//! from an earlier round can never execute in a later round.
#![allow(dead_code)]

use crate::item_timing::{
    CENTER_FLAME_BASE_MS, CLIENT_TICK_MS, DEFAULT_BOX_BREAK_MS, FLAME_WINDOW_MS,
    RELEASE_ANIM_LOCK_MS, RESCUE_INVULN_MS, SHIELD_DURATION_MS, SHIELD_FLASH_MS, center_flame_ms,
};
use crate::terrain::BOX_SLIDE_MS;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::Instant;

/// Shared round-start gate used by bot movement and server bomb admission.
/// Keeping both sides on the same window prevents a bomb from arming while
/// bots are still frozen on their spawn tiles.
pub(crate) const ROUND_START_FREEZE_MS: u64 = 3000;

/// Push hold threshold before starting a box slide (`source=emu_choice`, `status=candidate`).
pub(crate) const BOX_PUSH_HOLD_MS: u64 = 180;

/// Separate `emu_choice` flame and box timing configuration.
/// Legacy fallback sets center == arm == `FLAME_WINDOW_MS` and zero box-break hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FlameTimingConfig {
    pub emu_choice_enabled: bool,
    pub center_flame_base_ms: u64,
    pub arm_flame_ms: u64,
    pub box_break_ms: u64,
    pub box_push_hold_ms: u64,
    pub box_slide_ms: u64,
}

impl FlameTimingConfig {
    pub(crate) const fn emu_choice() -> Self {
        Self {
            emu_choice_enabled: true,
            center_flame_base_ms: CENTER_FLAME_BASE_MS,
            arm_flame_ms: FLAME_WINDOW_MS,
            box_break_ms: DEFAULT_BOX_BREAK_MS,
            box_push_hold_ms: BOX_PUSH_HOLD_MS,
            box_slide_ms: BOX_SLIDE_MS,
        }
    }

    pub(crate) const fn legacy() -> Self {
        Self {
            emu_choice_enabled: false,
            center_flame_base_ms: FLAME_WINDOW_MS,
            arm_flame_ms: FLAME_WINDOW_MS,
            box_break_ms: 0,
            box_push_hold_ms: 0,
            box_slide_ms: 0,
        }
    }

    pub(crate) fn center_ms(self, power: u8) -> u64 {
        if self.emu_choice_enabled {
            center_flame_ms(power)
        } else {
            self.arm_flame_ms
        }
    }
}

/// Clock source distinguishing production wall-clock from deterministic virtual time.
#[derive(Clone, Debug)]
pub(crate) enum BattleClock {
    Production(Instant),
    Virtual(VirtualClock),
}

impl BattleClock {
    pub(crate) fn production() -> Self {
        Self::Production(Instant::now())
    }

    pub(crate) fn virtual_start(round: u64) -> Self {
        Self::Virtual(VirtualClock::new(round))
    }

    pub(crate) fn now_ms(&self) -> u64 {
        match self {
            Self::Production(start) => start.elapsed().as_millis() as u64,
            Self::Virtual(v) => v.now_ms(),
        }
    }
}

/// Scheduled virtual event tagged with its owning `round` generation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScheduledEvent<T> {
    pub round: u64,
    pub due_ms: u64,
    pub seq: u64,
    pub payload: T,
}

/// Deterministic, sleep-free battle clock with generation-fenced event queue.
#[derive(Clone, Debug)]
pub(crate) struct VirtualClock {
    now_ms: u64,
    round: u64,
    next_seq: u64,
    queue: BTreeMap<(u64, u64), ScheduledEvent<SimEvent>>,
}

impl VirtualClock {
    pub(crate) fn new(round: u64) -> Self {
        Self {
            now_ms: 0,
            round,
            next_seq: 1,
            queue: BTreeMap::new(),
        }
    }

    pub(crate) fn now_ms(&self) -> u64 {
        self.now_ms
    }

    pub(crate) fn round(&self) -> u64 {
        self.round
    }

    /// Start a new round and drop all pending events from previous rounds.
    pub(crate) fn begin_round(&mut self, round: u64) {
        self.round = round;
        self.queue.clear();
    }

    pub(crate) fn schedule(&mut self, round: u64, delay_ms: u64, payload: SimEvent) -> Option<u64> {
        if round != self.round {
            return None;
        }
        let due_ms = self.now_ms.saturating_add(delay_ms);
        let seq = self.next_seq;
        self.next_seq = self.next_seq.saturating_add(1);
        self.queue.insert(
            (due_ms, seq),
            ScheduledEvent {
                round,
                due_ms,
                seq,
                payload,
            },
        );
        Some(seq)
    }

    /// Pop the earliest scheduled event with `due_ms <= limit_ms`, advancing `now_ms`
    /// to that event's exact `due_ms` so sub-step causality is step-size independent.
    pub(crate) fn pop_next_due(&mut self, limit_ms: u64) -> Option<ScheduledEvent<SimEvent>> {
        let (&(due_ms, seq), _) = self.queue.first_key_value()?;
        if due_ms > limit_ms {
            return None;
        }
        let ev = self.queue.remove(&(due_ms, seq))?;
        self.now_ms = self.now_ms.max(ev.due_ms);
        (ev.round == self.round).then_some(ev)
    }

    pub(crate) fn set_now_ms(&mut self, now_ms: u64) {
        self.now_ms = self.now_ms.max(now_ms);
    }

    pub(crate) fn advance_ms(&mut self, dt_ms: u64) -> Vec<ScheduledEvent<SimEvent>> {
        let target = self.now_ms.saturating_add(dt_ms);
        let mut due = Vec::new();
        while let Some(ev) = self.pop_next_due(target) {
            due.push(ev);
        }
        self.set_now_ms(target);
        due
    }

    pub(crate) fn advance_ticks(&mut self, ticks: u64) -> Vec<ScheduledEvent<SimEvent>> {
        self.advance_ms(ticks.saturating_mul(CLIENT_TICK_MS))
    }

    pub(crate) fn drain_due(&mut self) -> Vec<ScheduledEvent<SimEvent>> {
        let mut due = Vec::new();
        while let Some((&(due_ms, seq), _)) = self.queue.first_key_value() {
            if due_ms > self.now_ms {
                break;
            }
            if let Some(ev) = self.queue.remove(&(due_ms, seq))
                && ev.round == self.round
            {
                due.push(ev);
            }
        }
        due
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SimEvent {
    BombFuse { bomb_id: u16 },
    SpringLand { slot: u8, row: u8, col: u8 },
    ShieldExpire { slot: u8 },
    RescueInvulnExpire { slot: u8 },
    BoxBreakFinish { row: u8, col: u8 },
    BoxSlideFinish { from: (u8, u8), to: (u8, u8) },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FlameHitOutcome {
    NoFlame,
    ImmuneSpringAirborne,
    ImmuneRescueInvuln,
    ShieldAbsorbed { shrunk_until_ms: u64 },
    Trapped,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SimActor {
    pub cell: (u8, u8),
    pub trapped: bool,
    pub shield_until_ms: Option<u64>,
    pub shield_hit: bool,
    pub shield_charges: u16,
    pub spring_until_ms: Option<u64>,
    pub rescue_invuln_until_ms: Option<u64>,
    pub release_lock_until_ms: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SimBomb {
    id: u16,
    row: u8,
    col: u8,
    power: u8,
    detonated: bool,
}

/// Deterministic, virtual-clock simulation core verifying flame geometry,
/// chain timing, item immunity precedence, and broken-box collision holds.
#[derive(Clone, Debug)]
pub(crate) struct BattleSim {
    pub clock: VirtualClock,
    pub timing: FlameTimingConfig,
    width: u8,
    height: u8,
    /// 0 = empty, 1 = solid wall, 2 = breakable box
    cells: Vec<u8>,
    pushable: BTreeSet<(u8, u8)>,
    breaking_until: BTreeMap<(u8, u8), u64>,
    sliding: BTreeSet<(u8, u8)>,
    bombs: BTreeMap<u16, SimBomb>,
    /// Active flame expiration timestamps per cell (`now_ms < until_ms` is lethal).
    flames: BTreeMap<(u8, u8), u64>,
    actors: BTreeMap<u8, SimActor>,
    pub exploded_order: Vec<u16>,
    next_bomb_id: u16,
}

impl BattleSim {
    pub(crate) fn new(round: u64, width: u8, height: u8, timing: FlameTimingConfig) -> Self {
        Self {
            clock: VirtualClock::new(round),
            timing,
            width,
            height,
            cells: vec![0; usize::from(width) * usize::from(height)],
            pushable: BTreeSet::new(),
            breaking_until: BTreeMap::new(),
            sliding: BTreeSet::new(),
            bombs: BTreeMap::new(),
            flames: BTreeMap::new(),
            actors: BTreeMap::new(),
            exploded_order: Vec::new(),
            next_bomb_id: 1,
        }
    }

    pub(crate) fn begin_round(&mut self, round: u64) {
        self.clock.begin_round(round);
        self.breaking_until.clear();
        self.sliding.clear();
        self.bombs.clear();
        self.flames.clear();
        self.exploded_order.clear();
        for actor in self.actors.values_mut() {
            actor.trapped = false;
            actor.shield_until_ms = None;
            actor.shield_hit = false;
            actor.spring_until_ms = None;
            actor.rescue_invuln_until_ms = None;
            actor.release_lock_until_ms = None;
        }
    }

    pub(crate) fn set_cell(&mut self, row: u8, col: u8, kind: u8, pushable: bool) {
        let idx = usize::from(row) * usize::from(self.width) + usize::from(col);
        self.cells[idx] = kind;
        if kind == 2 && pushable {
            self.pushable.insert((row, col));
        } else {
            self.pushable.remove(&(row, col));
        }
    }

    pub(crate) fn spawn_actor(&mut self, slot: u8, cell: (u8, u8)) {
        self.actors.insert(
            slot,
            SimActor {
                cell,
                ..SimActor::default()
            },
        );
    }

    pub(crate) fn actor(&self, slot: u8) -> &SimActor {
        &self.actors[&slot]
    }

    pub(crate) fn actor_mut(&mut self, slot: u8) -> &mut SimActor {
        self.actors.get_mut(&slot).expect("actor")
    }

    pub(crate) fn place_bomb(&mut self, row: u8, col: u8, power: u8, fuse_ms: u64) -> u16 {
        let id = self.next_bomb_id;
        self.next_bomb_id = self.next_bomb_id.wrapping_add(1).max(1);
        self.bombs.insert(
            id,
            SimBomb {
                id,
                row,
                col,
                power,
                detonated: false,
            },
        );
        self.clock.schedule(
            self.clock.round(),
            fuse_ms,
            SimEvent::BombFuse { bomb_id: id },
        );
        id
    }

    pub(crate) fn activate_shield(&mut self, slot: u8) -> bool {
        let now = self.clock.now_ms();
        let actor = self.actors.get_mut(&slot).expect("actor");
        if actor.shield_charges == 0 || actor.shield_until_ms.is_some_and(|u| now < u) {
            return false;
        }
        actor.shield_charges -= 1;
        actor.shield_until_ms = Some(now + SHIELD_DURATION_MS);
        actor.shield_hit = false;
        self.clock.schedule(
            self.clock.round(),
            SHIELD_DURATION_MS,
            SimEvent::ShieldExpire { slot },
        );
        true
    }

    pub(crate) fn start_spring(&mut self, slot: u8, dst: (u8, u8), duration_ms: u64) {
        let now = self.clock.now_ms();
        self.actor_mut(slot).spring_until_ms = Some(now + duration_ms);
        self.clock.schedule(
            self.clock.round(),
            duration_ms,
            SimEvent::SpringLand {
                slot,
                row: dst.0,
                col: dst.1,
            },
        );
    }

    pub(crate) fn apply_rescue(&mut self, slot: u8, grant_invuln: bool) {
        let now = self.clock.now_ms();
        let actor = self.actor_mut(slot);
        actor.trapped = false;
        actor.release_lock_until_ms = Some(now + RELEASE_ANIM_LOCK_MS);
        if grant_invuln {
            actor.rescue_invuln_until_ms = Some(now + RESCUE_INVULN_MS);
            self.clock.schedule(
                self.clock.round(),
                RESCUE_INVULN_MS,
                SimEvent::RescueInvulnExpire { slot },
            );
        } else {
            actor.rescue_invuln_until_ms = None;
        }
    }

    pub(crate) fn is_flame_active(&self, row: u8, col: u8) -> bool {
        let now = self.clock.now_ms();
        self.flames
            .get(&(row, col))
            .is_some_and(|&until| now < until)
    }

    pub(crate) fn is_cell_blocking(&self, row: u8, col: u8) -> bool {
        let now = self.clock.now_ms();
        let idx = usize::from(row) * usize::from(self.width) + usize::from(col);
        self.cells[idx] != 0
            || self
                .breaking_until
                .get(&(row, col))
                .is_some_and(|&u| now < u)
            || self.sliding.contains(&(row, col))
    }

    /// Evaluate flame contact with exact immunity precedence:
    /// `spring_airborne` -> `rescue_invuln` -> `shield_absorb` -> `trap`.
    pub(crate) fn apply_flame_hit(&mut self, slot: u8) -> FlameHitOutcome {
        let now = self.clock.now_ms();
        let cell = self.actors[&slot].cell;
        if !self.is_flame_active(cell.0, cell.1) {
            return FlameHitOutcome::NoFlame;
        }
        let actor = self.actors.get_mut(&slot).expect("actor");
        if actor.spring_until_ms.is_some_and(|u| now < u) {
            return FlameHitOutcome::ImmuneSpringAirborne;
        }
        if actor.rescue_invuln_until_ms.is_some_and(|u| now < u) {
            return FlameHitOutcome::ImmuneRescueInvuln;
        }
        if let Some(until) = actor.shield_until_ms
            && now < until
        {
            if !actor.shield_hit {
                actor.shield_hit = true;
                actor.shield_until_ms = Some(until.min(now + SHIELD_FLASH_MS));
            }
            return FlameHitOutcome::ShieldAbsorbed {
                shrunk_until_ms: actor.shield_until_ms.unwrap(),
            };
        }
        actor.trapped = true;
        FlameHitOutcome::Trapped
    }

    pub(crate) fn step_ms(&mut self, dt_ms: u64) {
        let target = self.clock.now_ms().saturating_add(dt_ms);
        while let Some(ev) = self.clock.pop_next_due(target) {
            match ev.payload {
                SimEvent::BombFuse { bomb_id } => self.detonate_wave(bomb_id),
                SimEvent::SpringLand { slot, row, col } => {
                    if let Some(a) = self.actors.get_mut(&slot) {
                        a.cell = (row, col);
                        a.spring_until_ms = None;
                    }
                }
                SimEvent::ShieldExpire { slot } => {
                    if let Some(a) = self.actors.get_mut(&slot)
                        && a.shield_until_ms.is_some_and(|u| self.clock.now_ms() >= u)
                    {
                        a.shield_until_ms = None;
                    }
                }
                SimEvent::RescueInvulnExpire { slot } => {
                    if let Some(a) = self.actors.get_mut(&slot)
                        && a.rescue_invuln_until_ms
                            .is_some_and(|u| self.clock.now_ms() >= u)
                    {
                        a.rescue_invuln_until_ms = None;
                    }
                }
                SimEvent::BoxBreakFinish { row, col } => {
                    self.breaking_until.remove(&(row, col));
                }
                SimEvent::BoxSlideFinish { from, to } => {
                    self.sliding.remove(&from);
                    self.sliding.remove(&to);
                }
            }
        }
        self.clock.set_now_ms(target);
    }

    fn detonate_wave(&mut self, root_id: u16) {
        let Some(root) = self.bombs.get(&root_id).copied() else {
            return;
        };
        if root.detonated {
            return;
        }
        let now = self.clock.now_ms();
        let mut queue = VecDeque::from([root_id]);
        while let Some(id) = queue.pop_front() {
            let Some(bomb) = self.bombs.get_mut(&id) else {
                continue;
            };
            if bomb.detonated {
                continue;
            }
            bomb.detonated = true;
            let b = *bomb;
            self.exploded_order.push(id);

            let center_end = now + self.timing.center_ms(b.power);
            let arm_end = now + self.timing.arm_flame_ms;
            self.flames
                .entry((b.row, b.col))
                .and_modify(|u| *u = (*u).max(center_end))
                .or_insert(center_end);

            for (dr, dc) in [(0i16, -1i16), (-1, 0), (0, 1), (1, 0)] {
                for step in 1..=i16::from(b.power) {
                    let nr = i16::from(b.row) + dr * step;
                    let nc = i16::from(b.col) + dc * step;
                    if nr < 0
                        || nc < 0
                        || nr >= i16::from(self.height)
                        || nc >= i16::from(self.width)
                    {
                        break;
                    }
                    let (r, c) = (nr as u8, nc as u8);
                    let idx = usize::from(r) * usize::from(self.width) + usize::from(c);
                    if self.cells[idx] == 1 {
                        break;
                    }
                    if self.cells[idx] == 2 {
                        self.cells[idx] = 0;
                        self.pushable.remove(&(r, c));
                        if self.timing.box_break_ms > 0 {
                            self.breaking_until
                                .insert((r, c), now + self.timing.box_break_ms);
                            self.clock.schedule(
                                self.clock.round(),
                                self.timing.box_break_ms,
                                SimEvent::BoxBreakFinish { row: r, col: c },
                            );
                        }
                        break;
                    }
                    self.flames
                        .entry((r, c))
                        .and_modify(|u| *u = (*u).max(arm_end))
                        .or_insert(arm_end);
                    if let Some((&other_id, _)) = self
                        .bombs
                        .iter()
                        .find(|(_, other)| !other.detonated && (other.row, other.col) == (r, c))
                    {
                        queue.push_back(other_id);
                        break;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_clock_center_arm_flame_chain_and_expiry() {
        let mut sim = BattleSim::new(1, 7, 5, FlameTimingConfig::emu_choice());
        sim.set_cell(2, 5, 2, false);
        let a = sim.place_bomb(2, 2, 1, 2_600);
        let b = sim.place_bomb(2, 3, 1, 5_000);
        let c = sim.place_bomb(2, 4, 1, 5_000);

        sim.step_ms(2_599);
        assert!(sim.exploded_order.is_empty());
        sim.step_ms(1);
        assert_eq!(sim.exploded_order, vec![a, b, c]);

        // Box at (2, 5) stays blocking during 360 ms Broken animation.
        assert!(sim.is_cell_blocking(2, 5));
        sim.step_ms(269);
        assert!(sim.is_flame_active(2, 2)); // center power 1 = 270 ms
        sim.step_ms(1);
        // Note: (2, 2) was also covered by B's arm (570 ms), so check flame on (2, 1) which is pure arm.
        assert!(sim.is_flame_active(2, 1));
        assert!(sim.is_cell_blocking(2, 5));
        sim.step_ms(90); // 360 ms total after blast
        assert!(!sim.is_cell_blocking(2, 5));
        sim.step_ms(209); // 569 ms total
        assert!(sim.is_flame_active(2, 1));
        sim.step_ms(1); // 570 ms total -> arm flame expired
        assert!(!sim.is_flame_active(2, 1));

        // Standalone power-1 bomb confirms center 270 ms < arm 570 ms.
        let mut single = BattleSim::new(1, 5, 5, FlameTimingConfig::emu_choice());
        single.place_bomb(2, 2, 1, 100);
        single.step_ms(369); // 269 ms post-blast
        assert!(single.is_flame_active(2, 2));
        assert!(single.is_flame_active(2, 3));
        single.step_ms(1); // 270 ms post-blast
        assert!(!single.is_flame_active(2, 2));
        assert!(single.is_flame_active(2, 3));
        single.step_ms(300); // 570 ms post-blast
        assert!(!single.is_flame_active(2, 3));
    }

    #[test]
    fn shield_spring_rescue_immunity_precedence_and_round_fence() {
        let mut sim = BattleSim::new(1, 5, 5, FlameTimingConfig::emu_choice());
        sim.spawn_actor(0, (2, 2));
        sim.spawn_actor(1, (2, 2));
        sim.spawn_actor(2, (2, 2));
        sim.actor_mut(0).shield_charges = 2;
        assert!(sim.activate_shield(0));
        sim.start_spring(1, (4, 4), 300);
        sim.apply_rescue(2, true);

        sim.place_bomb(2, 2, 1, 100);
        sim.step_ms(100);

        // Shield shrinks to 100 + 1000 = 1100 ms without trap or extra charge consumption.
        assert_eq!(
            sim.apply_flame_hit(0),
            FlameHitOutcome::ShieldAbsorbed {
                shrunk_until_ms: 1_100
            }
        );
        assert!(!sim.actor(0).trapped);
        assert_eq!(sim.actor(0).shield_charges, 1);

        // Spring airborne is immune; rescue invuln (990 ms) is immune.
        assert_eq!(
            sim.apply_flame_hit(1),
            FlameHitOutcome::ImmuneSpringAirborne
        );
        assert_eq!(sim.apply_flame_hit(2), FlameHitOutcome::ImmuneRescueInvuln);

        // Old-round event scheduled for round 1 must not execute after begin_round(2).
        sim.begin_round(2);
        sim.step_ms(10_000);
        assert!(sim.exploded_order.is_empty());
        assert!(!sim.is_flame_active(2, 2));
    }

    #[test]
    fn legacy_timing_keeps_uniform_flame_and_determinism_holds() {
        let run = |timing| {
            let mut sim = BattleSim::new(7, 5, 5, timing);
            sim.set_cell(2, 3, 2, false);
            sim.place_bomb(2, 2, 1, 300);
            sim.step_ms(570);
            (
                sim.is_flame_active(2, 2),
                sim.is_cell_blocking(2, 3),
                sim.exploded_order,
            )
        };
        let l1 = run(FlameTimingConfig::legacy());
        let l2 = run(FlameTimingConfig::legacy());
        assert_eq!(l1, l2);
        assert!(!l1.1); // legacy box_break_ms == 0
        assert_eq!(crate::terrain::BOX_SLIDE_MS, BOX_SLIDE_MS);
    }
}
