//! Bounded in-round sync telemetry and design-only map event drop plans.
//!
//! `source=emu_choice` / `kr_static`, `status=candidate`/`design`.
//!
//! KR 00967 static binary checks (`kr-full.exe`):
//! - No EN `op 149` `SyncErrorReport` string exists; [`SyncAuditLog`] captures
//!   the same diagnostic categories server-side without inventing a KR opcode.
//! - Both `Wave/Obj_SpitOutLucci` (`0x15a4e65`, sound asset) and
//!   `.?AVCGOItemBird@@` (`0x180b258`, RTTI class) exist in KR 00967, but their
//!   wire opcodes remain unconfirmed. [`MapEventDropPlan`] stays design-only and
//!   unwired from production packet dispatch.
#![allow(dead_code)]

use std::collections::{BTreeSet, VecDeque};

pub(crate) const MAX_AUDIT_EVENTS: usize = 128;
pub(crate) const MAX_AIRPLANE_TARGETS: usize = 2;

/// Sync anomaly categories aligned with BnbEmu `SyncErrorReportReq`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SyncAuditEvent {
    pub kind: SyncAuditKind,
    pub slot: Option<u8>,
    pub opcode: Option<u32>,
    pub detail: u32,
}

/// Bounded ring buffer keeping the latest `MAX_AUDIT_EVENTS` entries plus total counts.
#[derive(Clone, Debug, Default)]
pub(crate) struct SyncAuditLog {
    events: VecDeque<SyncAuditEvent>,
    total_recorded: u64,
}

impl SyncAuditLog {
    pub(crate) fn record(&mut self, event: SyncAuditEvent) {
        if self.events.len() >= MAX_AUDIT_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
        self.total_recorded = self.total_recorded.saturating_add(1);
    }

    pub(crate) fn len(&self) -> usize {
        self.events.len()
    }

    pub(crate) fn total_recorded(&self) -> u64 {
        self.total_recorded
    }

    pub(crate) fn count_kind(&self, kind: SyncAuditKind) -> usize {
        self.events.iter().filter(|e| e.kind == kind).count()
    }
}

/// Generation-fenced identity for a planned map-event drop (`AirplaneDrop` / `LucciTile`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct EventDropKey {
    pub round: u64,
    pub generation: u64,
    pub item_seq: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PlannedEventDrop {
    pub key: EventDropKey,
    pub kind: u16,
    pub row: u8,
    pub col: u8,
}

/// Grid occupancy view shared by map-event drop validators.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EventBoard<'a> {
    pub width: u8,
    pub height: u8,
    pub kinds: &'a [u8],
    pub occupied: &'a BTreeSet<(u8, u8)>,
}

/// Design-only validator for `CGOItemBird` airplane drops (`<= 2` targets per pass)
/// and `LucciTile` treasure-tile drops (`>= 1` open target cell).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MapEventDropPlan {
    Airplane {
        drops: Vec<PlannedEventDrop>,
    },
    LucciTile {
        source: (u8, u8),
        drop: PlannedEventDrop,
    },
}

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
        assert_eq!(log.len(), MAX_AUDIT_EVENTS);
        assert_eq!(log.total_recorded(), (MAX_AUDIT_EVENTS + 10) as u64);
        assert_eq!(
            log.count_kind(SyncAuditKind::ChainWaveEmitted),
            MAX_AUDIT_EVENTS / 2
        );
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
