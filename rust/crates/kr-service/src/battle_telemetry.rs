//! Bounded in-round sync telemetry and design-only map event drop plans.
//!
//! `source=emu_choice` / `kr_static`, `status=candidate`/`design`.
//!
//! KR 00967 static binary checks (`kr-full.exe`):
//! - No EN `op 149` `SyncErrorReport` string exists; [`SyncAuditLog`] captures
//!   the same diagnostic categories server-side (bounded 128-entry ring buffer
//!   plus exact cumulative `counts_by_kind` totals) without inventing a KR opcode.
//! - `CGOItemBird` (`.?AVCGOItemBird@@`, RTTI `0x19c544c`, ctor `0x00b8d560`,
//!   factory `0x00e15ed0`) is invoked from three `S->C` handlers in dispatcher
//!   `0x00e5d3a0` (feature-flag kill-switch `0x456ad0` always returns `0`):
//!   - `S->C 199` (`0xC7` -> `0x00e72ec0`): single pass, `flag=0` — **enabled**
//!     via Namu schedule (`39ffd360`, Wine `qa1230-airplane-probe-r3`/`r4`).
//!   - `S->C 355` (`0x163` -> `0x00e73080`): multi-pass staggered `500ms`,
//!     `flag=1`, plays `Wave/PPL_006` — **Wine proven** (`qa1230-airplane-355-r1`).
//!   - `S->C 662` (`0x296` -> `0x00e6a5d0`): `count in 1..=2`, `bird_type==5`
//!     spawns `Effect/CAPassFogEffect` — **Wine proven** (`qa1230-airplane-662-r1`).
//! - `Wave/Obj_SpitOutLucci` (`0x175f060`, sound ID `0x94`) is played inside
//!   `CGOTileStaticLucci` (`0x00f158c0..0x00f15aa9`) right after emitting
//!   `C->S 149 (0x95)` (`u16 kind, u32 x, u32 y, u8 row, u8 col`). No `S->C 149`
//!   handler exists in `0x00e5d3a0`.
//! - **Closed as `status=dead_in_stock_kr`:** ctor `0x00f15690` has 0 absolute
//!   pointers, 0 rel32 calls/jumps, 0 vtable `0x17703e0` refs outside
//!   ctor/dtor (all 8 callers of base ctor `0x00ba1280` audited), and
//!   `CMapActionState` (`0x00f169a0`/`0x00f169c0`) are no-op stubs. Wine
//!   `qa1230-pangland03-2p-r9` survived `65.9s` (`TIMER 01:49`, past `02:00`)
//!   with water blasts hitting all 8 stone towers: towers remained grey and
//!   `C->S 149 = 0`, `errs = 0` (consistent with `pang-lucci-hit4`).
//! - [`MapEventDropPlan::LucciTile`] stays unwired unless a future custom
//!   `emu_choice` feature opts into simulating Lucci towers via `S->C 199`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(crate) const MAX_AUDIT_EVENTS: usize = 128;
#[allow(dead_code)]
pub(crate) const MAX_AIRPLANE_TARGETS: usize = 2;

/// Sync anomaly categories aligned with BnbEmu `SyncErrorReportReq`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[allow(dead_code)]
pub(crate) enum SyncAuditKind {
    BombPoolFull,
    BombTokenMismatch,
    BoxPushRejected,
    PickupRejected,
    ObstacleMissing,
    SlotMappingMismatch,
    ChainWaveEmitted,
    UnknownOpcode,
}

impl SyncAuditKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::BombPoolFull => "bomb_pool_full",
            Self::BombTokenMismatch => "bomb_token_mismatch",
            Self::BoxPushRejected => "box_push_rejected",
            Self::PickupRejected => "pickup_rejected",
            Self::ObstacleMissing => "obstacle_missing",
            Self::SlotMappingMismatch => "slot_mapping_mismatch",
            Self::ChainWaveEmitted => "chain_wave_emitted",
            Self::UnknownOpcode => "unknown_opcode",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SyncAuditEvent {
    pub kind: SyncAuditKind,
    pub slot: Option<u8>,
    pub opcode: Option<u32>,
    pub detail: u32,
}

/// Bounded ring buffer keeping the latest `MAX_AUDIT_EVENTS` entries plus exact
/// cumulative per-kind totals that survive ring-buffer eviction.
#[derive(Clone, Debug, Default)]
pub(crate) struct SyncAuditLog {
    events: VecDeque<SyncAuditEvent>,
    counts_by_kind: BTreeMap<SyncAuditKind, u64>,
    total_recorded: u64,
}

impl SyncAuditLog {
    pub(crate) fn record(&mut self, event: SyncAuditEvent) {
        if self.events.len() >= MAX_AUDIT_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
        *self.counts_by_kind.entry(event.kind).or_insert(0) += 1;
        self.total_recorded = self.total_recorded.saturating_add(1);
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.events.len()
    }

    #[cfg(test)]
    pub(crate) fn total_recorded(&self) -> u64 {
        self.total_recorded
    }

    /// Exact cumulative count for `kind` since the last `clear()`, independent of ring eviction.
    #[cfg(test)]
    pub(crate) fn total_for(&self, kind: SyncAuditKind) -> u64 {
        self.counts_by_kind.get(&kind).copied().unwrap_or(0)
    }

    /// Reset buffered events and per-kind totals at round start.
    pub(crate) fn clear(&mut self) {
        self.events.clear();
        self.counts_by_kind.clear();
        self.total_recorded = 0;
    }

    /// Build a compact JSON summary for round-end telemetry logs (omitted when empty).
    pub(crate) fn summary_json(&self) -> Option<serde_json::Value> {
        if self.total_recorded == 0 {
            return None;
        }
        let mut counts = serde_json::Map::with_capacity(self.counts_by_kind.len());
        for (&kind, &count) in &self.counts_by_kind {
            counts.insert(kind.as_str().to_string(), serde_json::json!(count));
        }
        Some(serde_json::json!({
            "total": self.total_recorded,
            "retained": self.events.len(),
            "counts": counts,
        }))
    }
}

/// Generation-fenced identity for a planned map-event drop (`AirplaneDrop` / `LucciTile`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[allow(dead_code)]
pub(crate) struct EventDropKey {
    pub round: u64,
    pub generation: u64,
    pub item_seq: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct PlannedEventDrop {
    pub key: EventDropKey,
    pub kind: u16,
    pub row: u8,
    pub col: u8,
}

/// Grid occupancy view shared by map-event drop validators.
#[derive(Clone, Copy, Debug)]
#[allow(dead_code)]
pub(crate) struct EventBoard<'a> {
    pub width: u8,
    pub height: u8,
    pub kinds: &'a [u8],
    pub occupied: &'a BTreeSet<(u8, u8)>,
}

/// Design-only validator for `CGOItemBird` airplane drops (`<= 2` targets per pass)
/// and `LucciTile` treasure-tile drops (`>= 1` open target cell).
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum MapEventDropPlan {
    Airplane {
        drops: Vec<PlannedEventDrop>,
    },
    LucciTile {
        source: (u8, u8),
        drop: PlannedEventDrop,
    },
}

#[allow(dead_code)]
impl MapEventDropPlan {
    pub(crate) fn validate_airplane(
        board: EventBoard<'_>,
        round: u64,
        generation: u64,
        first_seq: u16,
        targets: &[(u16, u8, u8)],
    ) -> Result<Self, &'static str> {
        if targets.is_empty() || targets.len() > MAX_AIRPLANE_TARGETS {
            return Err("invalid_airplane_target_count");
        }
        let mut seen = BTreeSet::new();
        let mut drops = Vec::with_capacity(targets.len());
        for (idx, &(kind, row, col)) in targets.iter().enumerate() {
            if !cell_open(board, row, col) || !seen.insert((row, col)) {
                return Err("blocked_or_duplicate_target");
            }
            drops.push(PlannedEventDrop {
                key: EventDropKey {
                    round,
                    generation,
                    item_seq: first_seq.wrapping_add(idx as u16).max(1),
                },
                kind,
                row,
                col,
            });
        }
        Ok(Self::Airplane { drops })
    }

    pub(crate) fn validate_lucci_tile(
        board: EventBoard<'_>,
        source: (u8, u8),
        key: EventDropKey,
        lucci_kind: u16,
        target: (u8, u8),
    ) -> Result<Self, &'static str> {
        if !matches!(lucci_kind, 67..=72 | 77) {
            return Err("non_lucci_kind");
        }
        if !cell_open(board, target.0, target.1) {
            return Err("blocked_target");
        }
        if target.0.abs_diff(source.0) > 2 || target.1.abs_diff(source.1) > 2 {
            return Err("target_outside_5x5_window");
        }
        Ok(Self::LucciTile {
            source,
            drop: PlannedEventDrop {
                key,
                kind: lucci_kind,
                row: target.0,
                col: target.1,
            },
        })
    }
}

#[allow(dead_code)]
fn cell_open(board: EventBoard<'_>, row: u8, col: u8) -> bool {
    if row >= board.height || col >= board.width {
        return false;
    }
    let idx = usize::from(row) * usize::from(board.width) + usize::from(col);
    board.kinds.get(idx) == Some(&0) && !board.occupied.contains(&(row, col))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_audit_log_is_bounded_and_tracks_totals() {
        let mut log = SyncAuditLog::default();
        assert!(log.summary_json().is_none());
        for i in 0..(MAX_AUDIT_EVENTS + 10) {
            log.record(SyncAuditEvent {
                kind: if i % 2 == 0 {
                    SyncAuditKind::ChainWaveEmitted
                } else {
                    SyncAuditKind::PickupRejected
                },
                slot: Some(0),
                opcode: Some(158),
                detail: i as u32,
            });
        }
        // Ring buffer caps at 128, while cumulative per-kind totals stay exact.
        assert_eq!(log.len(), MAX_AUDIT_EVENTS);
        assert_eq!(log.total_recorded(), (MAX_AUDIT_EVENTS + 10) as u64);
        assert_eq!(
            log.total_for(SyncAuditKind::ChainWaveEmitted),
            ((MAX_AUDIT_EVENTS + 10) / 2) as u64
        );
        assert_eq!(
            log.total_for(SyncAuditKind::PickupRejected),
            ((MAX_AUDIT_EVENTS + 10) / 2) as u64
        );
        let summary = log.summary_json().expect("summary");
        assert_eq!(summary["total"], (MAX_AUDIT_EVENTS + 10) as u64);
        assert_eq!(summary["retained"], MAX_AUDIT_EVENTS as u64);
        assert_eq!(
            summary["counts"]["chain_wave_emitted"],
            ((MAX_AUDIT_EVENTS + 10) / 2) as u64
        );
        log.clear();
        assert_eq!(log.len(), 0);
        assert_eq!(log.total_recorded(), 0);
        assert_eq!(log.total_for(SyncAuditKind::ChainWaveEmitted), 0);
        assert!(log.summary_json().is_none());
    }

    #[test]
    fn airplane_and_lucci_tile_plans_validate_bounds_and_kinds() {
        let mut kinds = vec![0u8; 7 * 7];
        kinds[2 * 7 + 2] = 1; // wall
        let occupied = BTreeSet::from([(3, 3)]);
        let board = EventBoard {
            width: 7,
            height: 7,
            kinds: &kinds,
            occupied: &occupied,
        };

        assert!(
            MapEventDropPlan::validate_airplane(board, 1, 1, 10, &[(0, 1, 1), (1, 1, 2)]).is_ok()
        );
        assert_eq!(
            MapEventDropPlan::validate_airplane(
                board,
                1,
                1,
                10,
                &[(0, 1, 1), (1, 1, 2), (2, 1, 3)]
            )
            .unwrap_err(),
            "invalid_airplane_target_count"
        );
        assert_eq!(
            MapEventDropPlan::validate_airplane(board, 1, 1, 10, &[(0, 2, 2)]).unwrap_err(),
            "blocked_or_duplicate_target"
        );

        let key = EventDropKey {
            round: 1,
            generation: 1,
            item_seq: 5,
        };
        assert!(MapEventDropPlan::validate_lucci_tile(board, (2, 2), key, 69, (2, 4)).is_ok());
        assert_eq!(
            MapEventDropPlan::validate_lucci_tile(board, (2, 2), key, 0, (2, 4)).unwrap_err(),
            "non_lucci_kind"
        );
        assert_eq!(
            MapEventDropPlan::validate_lucci_tile(board, (2, 2), key, 69, (6, 6)).unwrap_err(),
            "target_outside_5x5_window"
        );
    }
}
