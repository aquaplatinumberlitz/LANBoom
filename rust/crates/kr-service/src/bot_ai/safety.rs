//! Continuous-time hazard model, bounded SIPP navigator, kinematic safety shield,
//! and tactical action planners adapted from BnbEmu's bot AI architecture.
//!
//! `source=emu_choice`, `status=candidate`.
//! Reuses LANBoom's `item_timing` constants (center vs arm flame duration and
//! broken-box collision delay) without introducing any EN wire semantics.
#![allow(dead_code)]

use crate::item_timing::{DEFAULT_BOX_BREAK_MS, FLAME_WINDOW_MS, center_flame_ms};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

pub type Cell = (u8, u8);

/// Inclusive-exclusive lethal time window `[start_ms, end_ms)` on a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HazardInterval {
    pub start_ms: u64,
    pub end_ms: u64,
}

impl HazardInterval {
    pub fn contains(self, t_ms: u64) -> bool {
        t_ms >= self.start_ms && t_ms < self.end_ms
    }

    pub fn overlaps(self, other: Self) -> bool {
        self.start_ms < other.end_ms && other.start_ms < self.end_ms
    }
}

/// Safe time window `[start_ms, end_ms)` on a cell (where `end_ms == u64::MAX` means unbounded).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SafeInterval {
    pub start_ms: u64,
    pub end_ms: u64,
}

/// Continuous-time (1 ms resolution) hazard and broken-box collision model.
#[derive(Clone, Debug)]
pub struct HazardModel {
    pub width: u8,
    pub height: u8,
    pub solid: Vec<bool>,
    hazards: BTreeMap<Cell, Vec<HazardInterval>>,
    broken_until: BTreeMap<Cell, u64>,
}

impl HazardModel {
    pub fn new(width: u8, height: u8) -> Self {
        Self {
            width,
            height,
            solid: vec![false; usize::from(width) * usize::from(height)],
            hazards: BTreeMap::new(),
            broken_until: BTreeMap::new(),
        }
    }

    pub fn in_bounds(&self, cell: Cell) -> bool {
        cell.0 < self.height && cell.1 < self.width
    }

    pub fn set_solid(&mut self, cell: Cell, is_solid: bool) {
        if self.in_bounds(cell) {
            let idx = usize::from(cell.0) * usize::from(self.width) + usize::from(cell.1);
            self.solid[idx] = is_solid;
        }
    }

    pub fn is_blocked(&self, cell: Cell, t_ms: u64) -> bool {
        if !self.in_bounds(cell) {
            return true;
        }
        let idx = usize::from(cell.0) * usize::from(self.width) + usize::from(cell.1);
        if self.solid[idx] {
            return true;
        }
        self.broken_until
            .get(&cell)
            .is_some_and(|&until| t_ms < until)
    }

    /// Record a destroyed box remaining non-walkable during its `Broken` animation.
    pub fn add_broken_box(&mut self, cell: Cell, broken_at_ms: u64, duration_ms: Option<u64>) {
        if self.in_bounds(cell) {
            self.broken_until.insert(
                cell,
                broken_at_ms.saturating_add(duration_ms.unwrap_or(DEFAULT_BOX_BREAK_MS)),
            );
        }
    }

    pub fn add_hazard(&mut self, cell: Cell, interval: HazardInterval) {
        if !self.in_bounds(cell) || interval.start_ms >= interval.end_ms {
            return;
        }
        let list = self.hazards.entry(cell).or_default();
        list.push(interval);
        list.sort_unstable_by_key(|h| (h.start_ms, h.end_ms));
        // Merge overlapping/adjacent windows so safe-interval lookup stays compact.
        let mut merged: Vec<HazardInterval> = Vec::with_capacity(list.len());
        for h in list.drain(..) {
            if let Some(last) = merged.last_mut()
                && h.start_ms <= last.end_ms
            {
                last.end_ms = last.end_ms.max(h.end_ms);
                continue;
            }
            merged.push(h);
        }
        *list = merged;
    }

    /// Project a bomb explosion using BnbEmu's center-vs-arm flame durations
    /// (`center_flame_ms(power)` on origin, `FLAME_WINDOW_MS` on arms).
    pub fn add_bomb_blast(&mut self, origin: Cell, power: u8, detonate_at_ms: u64) {
        let center_end = detonate_at_ms.saturating_add(center_flame_ms(power));
        let arm_end = detonate_at_ms.saturating_add(FLAME_WINDOW_MS);
        self.add_hazard(
            origin,
            HazardInterval {
                start_ms: detonate_at_ms,
                end_ms: center_end,
            },
        );
        for (dr, dc) in [(0i16, -1i16), (-1, 0), (0, 1), (1, 0)] {
            for step in 1..=i16::from(power) {
                let nr = i16::from(origin.0) + dr * step;
                let nc = i16::from(origin.1) + dc * step;
                if nr < 0 || nc < 0 || nr >= i16::from(self.height) || nc >= i16::from(self.width) {
                    break;
                }
                let cell = (nr as u8, nc as u8);
                let idx = usize::from(cell.0) * usize::from(self.width) + usize::from(cell.1);
                if self.solid[idx] {
                    break;
                }
                self.add_hazard(
                    cell,
                    HazardInterval {
                        start_ms: detonate_at_ms,
                        end_ms: arm_end,
                    },
                );
            }
        }
    }

    /// Project a precomputed blast footprint (respecting `ray_barriers` / `ray_ports`
    /// and chain-relaxed `detonate_at_ms`) using center-vs-arm flame durations.
    pub fn add_bomb_blast_cells(
        &mut self,
        origin: Cell,
        cells: &[Cell],
        power: u8,
        detonate_at_ms: u64,
    ) {
        let center_end = detonate_at_ms.saturating_add(center_flame_ms(power));
        let arm_end = detonate_at_ms.saturating_add(FLAME_WINDOW_MS);
        for &cell in cells {
            let end_ms = if cell == origin { center_end } else { arm_end };
            self.add_hazard(
                cell,
                HazardInterval {
                    start_ms: detonate_at_ms,
                    end_ms,
                },
            );
        }
    }

    pub fn is_safe_at(&self, cell: Cell, t_ms: u64) -> bool {
        if self.is_blocked(cell, t_ms) {
            return false;
        }
        self.hazards
            .get(&cell)
            .is_none_or(|list| !list.iter().any(|h| h.contains(t_ms)))
    }

    /// Compute the sorted complement safe intervals for `cell` starting at `from_ms`.
    pub fn safe_intervals(&self, cell: Cell, from_ms: u64) -> Vec<SafeInterval> {
        let idx = usize::from(cell.0) * usize::from(self.width) + usize::from(cell.1);
        if !self.in_bounds(cell) || self.solid[idx] {
            return Vec::new();
        }
        let blocked_until = self.broken_until.get(&cell).copied().unwrap_or(0);
        let mut cursor = from_ms.max(blocked_until);
        let mut out = Vec::new();
        if let Some(list) = self.hazards.get(&cell) {
            for h in list {
                if h.end_ms <= cursor {
                    continue;
                }
                if h.start_ms > cursor {
                    out.push(SafeInterval {
                        start_ms: cursor,
                        end_ms: h.start_ms,
                    });
                }
                cursor = cursor.max(h.end_ms);
            }
        }
        out.push(SafeInterval {
            start_ms: cursor,
            end_ms: u64::MAX,
        });
        out
    }

    /// Find the first interval index on `cell` containing `t_ms`.
    fn interval_index(&self, cell: Cell, t_ms: u64) -> Option<usize> {
        self.safe_intervals(cell, 0)
            .into_iter()
            .position(|s| t_ms >= s.start_ms && t_ms < s.end_ms)
    }
}

/// Safe-Interval Path Planner (`SIPP`) over `(cell, safe_interval_idx)`.
/// Returns a sequence of cells ending at a permanently safe tile (safe through `horizon_ms`).
pub fn find_safe_escape(
    model: &HazardModel,
    start: Cell,
    start_ms: u64,
    step_ms: u64,
    horizon_ms: u64,
) -> Option<Vec<Cell>> {
    let step = step_ms.max(1);
    let intervals0 = model.safe_intervals(start, 0);
    let start_idx = intervals0
        .iter()
        .position(|s| start_ms >= s.start_ms && start_ms < s.end_ms)?;

    let mut best: BTreeMap<(Cell, usize), u64> = BTreeMap::new();
    let mut parent: BTreeMap<(Cell, usize), (Cell, usize)> = BTreeMap::new();
    let mut heap: BinaryHeap<Reverse<(u64, Cell, usize)>> = BinaryHeap::new();
    best.insert((start, start_idx), start_ms);
    heap.push(Reverse((start_ms, start, start_idx)));

    while let Some(Reverse((t_ms, cell, si))) = heap.pop() {
        if best.get(&(cell, si)).copied() != Some(t_ms) {
            continue;
        }
        let cur_intervals = model.safe_intervals(cell, 0);
        let Some(&cur) = cur_intervals.get(si) else {
            continue;
        };
        if cur.end_ms >= horizon_ms {
            let mut path = vec![cell];
            let mut state = (cell, si);
            while let Some(&prev) = parent.get(&state) {
                path.push(prev.0);
                state = prev;
            }
            path.reverse();
            return Some(path);
        }
        let earliest_move = t_ms.saturating_add(step);
        for (dr, dc) in [(0i16, -1i16), (-1, 0), (0, 1), (1, 0)] {
            let nr = i16::from(cell.0) + dr;
            let nc = i16::from(cell.1) + dc;
            if nr < 0 || nc < 0 || nr >= i16::from(model.height) || nc >= i16::from(model.width) {
                continue;
            }
            let next = (nr as u8, nc as u8);
            let next_intervals = model.safe_intervals(next, 0);
            for (ni, &ns) in next_intervals.iter().enumerate() {
                // Must leave `cell` while still inside `cur`, and arrive inside `ns`.
                let arrive = earliest_move.max(ns.start_ms);
                if arrive >= ns.end_ms {
                    continue;
                }
                let depart = arrive.saturating_sub(step);
                if depart >= cur.end_ms {
                    continue;
                }
                if arrive > horizon_ms {
                    continue;
                }
                if best.get(&(next, ni)).is_none_or(|&prev| arrive < prev) {
                    best.insert((next, ni), arrive);
                    parent.insert((next, ni), (cell, si));
                    heap.push(Reverse((arrive, next, ni)));
                }
            }
        }
    }
    None
}

/// Final zero-trust kinematic safety veto before emitting a bot move or bomb action.
pub struct KinematicSafetyShield;

impl KinematicSafetyShield {
    /// Rejects stepping into a cell that is blocked or lethal on arrival or lacks an escape.
    pub fn allow_move(
        model: &HazardModel,
        target: Cell,
        now_ms: u64,
        step_ms: u64,
        horizon_ms: u64,
    ) -> bool {
        let arrive_ms = now_ms.saturating_add(step_ms.max(1));
        model.is_safe_at(target, arrive_ms)
            && find_safe_escape(model, target, arrive_ms, step_ms, horizon_ms).is_some()
    }

    /// Rejects placing a bomb at `origin` unless a guaranteed SIPP escape path exists afterwards.
    pub fn allow_place_bomb(
        model: &HazardModel,
        origin: Cell,
        power: u8,
        now_ms: u64,
        fuse_ms: u64,
        step_ms: u64,
    ) -> bool {
        let mut simulated = model.clone();
        let detonate = now_ms.saturating_add(fuse_ms);
        simulated.add_bomb_blast(origin, power, detonate);
        let horizon = detonate.saturating_add(FLAME_WINDOW_MS + step_ms);
        find_safe_escape(&simulated, origin, now_ms, step_ms, horizon).is_some()
    }

    /// Rejects placing a bomb when `simulated` already contains the candidate bomb's
    /// chain-relaxed blast intervals and `ray_barriers` / `ray_ports` footprint.
    pub fn allow_escape_on_model(
        simulated: &HazardModel,
        origin: Cell,
        now_ms: u64,
        step_ms: u64,
        horizon_ms: u64,
    ) -> bool {
        find_safe_escape(simulated, origin, now_ms, step_ms, horizon_ms).is_some()
    }
}

/// Tactical active-item and survival priority adapted from BnbEmu heuristics
/// (`source=emu_choice`, `status=candidate`; does not grant free items or alter wire protocol).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TacticalActiveChoice {
    UseNeedle,
    RescueTeammate,
    EscapeDanger,
    UseShield,
    UseDart,
    UseSpring,
    FarmItem,
    None,
}

/// Default bomb ETA threshold (ms) below which Shield may be used if no escape path exists.
pub const DEFAULT_SHIELD_ETA_MS: u64 = 1_500;

#[derive(Clone, Copy, Debug, Default)]
pub struct ActiveItemContext {
    pub trapped: bool,
    pub release_locked: bool,
    pub spring_airborne: bool,
    pub has_needle: bool,
    pub has_teammate_trapped_adjacent: bool,
    pub teammate_same_team: bool,
    pub incoming_threat_soon: bool,
    pub has_escape_path: bool,
    pub bomb_eta_ms: Option<u64>,
    pub has_shield: bool,
    pub shield_active: bool,
    pub has_dart: bool,
    pub bomb_in_line_of_fire: bool,
    pub has_spring: bool,
    pub valid_obstacle_jump: bool,
    pub item_pickup_reachable: bool,
}

pub fn choose_active_item(ctx: ActiveItemContext) -> TacticalActiveChoice {
    // Never spend items during post-rescue release lock or while airborne on a Spring.
    if ctx.release_locked || ctx.spring_airborne {
        return TacticalActiveChoice::None;
    }
    // While trapped, only a self-Needle is legal.
    if ctx.trapped {
        return if ctx.has_needle {
            TacticalActiveChoice::UseNeedle
        } else {
            TacticalActiveChoice::None
        };
    }
    // Rescue a same-team trapped teammate before popping/farming or offensive items.
    if ctx.has_teammate_trapped_adjacent && ctx.teammate_same_team {
        return TacticalActiveChoice::RescueTeammate;
    }
    // Escape danger before farming items; use Shield only with no escape path and low bomb ETA.
    if ctx.incoming_threat_soon {
        if ctx.has_escape_path {
            return TacticalActiveChoice::EscapeDanger;
        }
        let low_eta = ctx
            .bomb_eta_ms
            .is_some_and(|eta| eta <= DEFAULT_SHIELD_ETA_MS);
        if ctx.has_shield && !ctx.shield_active && low_eta {
            return TacticalActiveChoice::UseShield;
        }
    }
    // Dart only when the ray hits a valid target; Spring only for a valid obstacle jump.
    if ctx.has_dart && ctx.bomb_in_line_of_fire {
        return TacticalActiveChoice::UseDart;
    }
    if ctx.has_spring && ctx.valid_obstacle_jump {
        return TacticalActiveChoice::UseSpring;
    }
    if ctx.item_pickup_reachable && !ctx.incoming_threat_soon {
        return TacticalActiveChoice::FarmItem;
    }
    TacticalActiveChoice::None
}

/// Allow kicking an adjacent bomb only if it does not endanger allies or trap the actor.
pub fn should_kick_bomb(
    model: &HazardModel,
    landing_cell: Cell,
    power: u8,
    remaining_fuse_ms: u64,
    now_ms: u64,
    allies: &BTreeSet<Cell>,
) -> bool {
    if remaining_fuse_ms < 400 || model.is_blocked(landing_cell, now_ms) {
        return false;
    }
    let mut sim = model.clone();
    sim.add_bomb_blast(
        landing_cell,
        power,
        now_ms.saturating_add(remaining_fuse_ms),
    );
    !allies
        .iter()
        .any(|&ally| !sim.is_safe_at(ally, now_ms.saturating_add(remaining_fuse_ms)))
}

/// Allow pushing a box when destination is open and safe on arrival.
pub fn should_push_box(model: &HazardModel, dst: Cell, now_ms: u64, hold_ms: u64) -> bool {
    let arrive = now_ms.saturating_add(hold_ms);
    !model.is_blocked(dst, arrive) && model.is_safe_at(dst, arrive)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hazard_model_distinguishes_center_arm_flame_and_broken_box() {
        let mut model = HazardModel::new(5, 5);
        model.set_solid((2, 4), true);
        model.add_bomb_blast((2, 2), 1, 1_000);
        // Origin (center): 270 ms at power 1 -> safe again at 1270 ms.
        assert!(!model.is_safe_at((2, 2), 1_269));
        assert!(model.is_safe_at((2, 2), 1_270));
        // Arm cell (2, 3): 570 ms -> still lethal at 1569 ms, safe at 1570 ms.
        assert!(!model.is_safe_at((2, 3), 1_569));
        assert!(model.is_safe_at((2, 3), 1_570));
        // Solid wall stops flame propagation.
        assert!(model.interval_index((2, 4), 1_000).is_none());

        // Broken box stays unwalkable during animation (360 ms).
        model.add_broken_box((0, 0), 2_000, None);
        assert!(model.is_blocked((0, 0), 2_359));
        assert!(!model.is_blocked((0, 0), 2_360));
    }

    #[test]
    fn sipp_navigator_and_safety_shield_prevent_self_trap() {
        // Safe escape around a bomb placed at (1, 1).
        let mut open = HazardModel::new(5, 5);
        assert!(KinematicSafetyShield::allow_place_bomb(
            &open,
            (1, 1),
            2,
            0,
            2_600,
            200
        ));

        // Boxed-in dead end (only (0, 0) and (0, 1) open, power 2 covers both).
        let mut dead_end = HazardModel::new(3, 3);
        for r in 0..3 {
            for c in 0..3 {
                if !((r == 0 && c == 0) || (r == 0 && c == 1)) {
                    dead_end.set_solid((r, c), true);
                }
            }
        }
        assert!(!KinematicSafetyShield::allow_place_bomb(
            &dead_end,
            (0, 0),
            2,
            0,
            2_600,
            200
        ));

        // Move shield blocks stepping directly into an active flame.
        open.add_bomb_blast((2, 2), 1, 100);
        assert!(!KinematicSafetyShield::allow_move(
            &open,
            (2, 3),
            50,
            200,
            2_000
        ));
        assert!(KinematicSafetyShield::allow_move(
            &open,
            (4, 4),
            50,
            200,
            2_000
        ));
    }

    #[test]
    fn tactical_planners_prioritize_survival_and_ally_safety() {
        // Release lock / airborne block all item choices even when trapped or threatened.
        assert_eq!(
            choose_active_item(ActiveItemContext {
                release_locked: true,
                trapped: true,
                has_needle: true,
                has_shield: true,
                incoming_threat_soon: true,
                bomb_eta_ms: Some(300),
                ..Default::default()
            }),
            TacticalActiveChoice::None
        );
        assert_eq!(
            choose_active_item(ActiveItemContext {
                spring_airborne: true,
                has_dart: true,
                bomb_in_line_of_fire: true,
                has_shield: true,
                incoming_threat_soon: true,
                bomb_eta_ms: Some(300),
                ..Default::default()
            }),
            TacticalActiveChoice::None
        );
        // Trapped without needle cannot use Shield/Dart/Spring/Rescue.
        assert_eq!(
            choose_active_item(ActiveItemContext {
                trapped: true,
                has_teammate_trapped_adjacent: true,
                teammate_same_team: true,
                has_shield: true,
                incoming_threat_soon: true,
                bomb_eta_ms: Some(300),
                has_dart: true,
                bomb_in_line_of_fire: true,
                ..Default::default()
            }),
            TacticalActiveChoice::None
        );
        // Trapped with needle uses Needle.
        assert_eq!(
            choose_active_item(ActiveItemContext {
                trapped: true,
                has_needle: true,
                incoming_threat_soon: true,
                has_shield: true,
                bomb_eta_ms: Some(300),
                ..Default::default()
            }),
            TacticalActiveChoice::UseNeedle
        );
        // Rescue same-team teammate before escaping/farming/dart; ignore enemy trapped adjacent.
        assert_eq!(
            choose_active_item(ActiveItemContext {
                has_teammate_trapped_adjacent: true,
                teammate_same_team: true,
                incoming_threat_soon: true,
                has_escape_path: true,
                item_pickup_reachable: true,
                has_dart: true,
                bomb_in_line_of_fire: true,
                ..Default::default()
            }),
            TacticalActiveChoice::RescueTeammate
        );
        assert_eq!(
            choose_active_item(ActiveItemContext {
                has_teammate_trapped_adjacent: true,
                teammate_same_team: false,
                item_pickup_reachable: true,
                ..Default::default()
            }),
            TacticalActiveChoice::FarmItem
        );
        // Escape danger takes precedence over farming and over unnecessary Shield.
        assert_eq!(
            choose_active_item(ActiveItemContext {
                incoming_threat_soon: true,
                has_escape_path: true,
                bomb_eta_ms: Some(500),
                has_shield: true,
                item_pickup_reachable: true,
                ..Default::default()
            }),
            TacticalActiveChoice::EscapeDanger
        );
        // Shield only when no escape AND bomb ETA <= threshold.
        assert_eq!(
            choose_active_item(ActiveItemContext {
                incoming_threat_soon: true,
                has_escape_path: false,
                bomb_eta_ms: Some(2_500),
                has_shield: true,
                has_dart: true,
                bomb_in_line_of_fire: true,
                ..Default::default()
            }),
            TacticalActiveChoice::UseDart
        );
        assert_eq!(
            choose_active_item(ActiveItemContext {
                incoming_threat_soon: true,
                has_escape_path: false,
                bomb_eta_ms: Some(900),
                has_shield: true,
                has_dart: true,
                bomb_in_line_of_fire: true,
                ..Default::default()
            }),
            TacticalActiveChoice::UseShield
        );
        // Dart requires valid ray target; Spring requires valid obstacle jump.
        assert_eq!(
            choose_active_item(ActiveItemContext {
                has_dart: true,
                bomb_in_line_of_fire: false,
                has_spring: true,
                valid_obstacle_jump: true,
                ..Default::default()
            }),
            TacticalActiveChoice::UseSpring
        );
        assert_eq!(
            choose_active_item(ActiveItemContext {
                has_spring: true,
                valid_obstacle_jump: false,
                ..Default::default()
            }),
            TacticalActiveChoice::None
        );

        let model = HazardModel::new(5, 5);
        let allies = BTreeSet::from([(2, 2)]);
        assert!(!should_kick_bomb(&model, (2, 1), 2, 1_000, 0, &allies));
        assert!(should_kick_bomb(&model, (4, 4), 1, 1_000, 0, &allies));
        assert!(!should_kick_bomb(&model, (4, 4), 1, 200, 0, &allies));
        assert!(should_push_box(&model, (0, 1), 0, 180));
    }
}
