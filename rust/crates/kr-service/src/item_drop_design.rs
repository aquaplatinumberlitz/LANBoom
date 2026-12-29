//! Archival/design-only item-drop and generation-fenced sequence ledger.
//!
//! `source=kr_static` / `emu_choice`, `status=superseded_by_runtime` (kept for tests).
//!
//! KR 00967 static + live Wine evidence (`qa1230-death-drop-capture-r8`):
//! - `S->C 173` is `place_item173` (Group 11 Bond/Trap/Pin placement, proven in
//!   `qa1229-trap225-full-lifecycle-r1e`), NOT EN `DropItemWithArc`.
//! - Player-death item drops in KR 00967 travel inside **`S->C 170/sub19`**
//!   (`0x00E85DE2 -> 0x00E86910 -> 0x00EA5E60`), decoded by `0x01403E90` as
//!   `(row: u8, col: u8, item_index: u32, item_kind: u16)` reusing the original
//!   `Floor582` `item_index`.
//! - Live reclaim is now enabled in `pickups::Round::{dropped, decode_death_drops_170,
//!   register_death_drops}` and `room_io/session_packets.rs` since commit `f365dca9`.
//! - `DesignLedger` remains unwired and retained only for sequence-reuse property
//!   tests and any future bot-side death-drop generator.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};

/// Generation-fenced identity for a dynamic dropped item.
/// Never deduplicate dynamic items by `item_seq` alone across rounds/generations.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct DropKey {
    pub round: u64,
    pub generation: u64,
    pub item_seq: u16,
}

/// Snapshot of a grid cell occupancy query used to pick valid drop targets.
#[derive(Clone, Debug)]
pub(crate) struct DropBoard<'a> {
    pub width: u8,
    pub height: u8,
    pub kinds: &'a [u8],
    pub occupied_items: &'a BTreeSet<(u8, u8)>,
    pub active_bombs: &'a BTreeSet<(u8, u8)>,
    pub placed_obstacles: &'a BTreeSet<(u8, u8)>,
}

impl DropBoard<'_> {
    pub(crate) fn is_valid_drop_cell(&self, row: u8, col: u8) -> bool {
        if row >= self.height || col >= self.width {
            return false;
        }
        let idx = usize::from(row) * usize::from(self.width) + usize::from(col);
        self.kinds.get(idx) == Some(&0)
            && !self.occupied_items.contains(&(row, col))
            && !self.active_bombs.contains(&(row, col))
            && !self.placed_obstacles.contains(&(row, col))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PlannedDrop {
    pub key: DropKey,
    pub kind: u16,
    pub row: u8,
    pub col: u8,
}

/// Per-round design ledger tracking eaten items and generation-fenced drops.
#[derive(Clone, Debug, Default)]
pub(crate) struct DesignLedger {
    round: u64,
    generation: u64,
    next_seq: u16,
    eaten_by_slot: BTreeMap<u8, Vec<u16>>,
    active_drops: BTreeMap<DropKey, PlannedDrop>,
    claimed: BTreeSet<DropKey>,
}

impl DesignLedger {
    pub(crate) fn begin_round(&mut self, round: u64, generation: u64) {
        self.round = round;
        self.generation = generation;
        self.next_seq = 1;
        self.eaten_by_slot.clear();
        self.active_drops.clear();
        self.claimed.clear();
    }

    pub(crate) fn record_pickup(&mut self, slot: u8, kind: u16) {
        self.eaten_by_slot.entry(slot).or_default().push(kind);
    }

    /// Plan valid drop positions on death without overlapping walls, boxes,
    /// existing items, active bombs, or placed obstacles.
    pub(crate) fn plan_death_drops(
        &mut self,
        slot: u8,
        center: (u8, u8),
        board: &DropBoard<'_>,
    ) -> Vec<PlannedDrop> {
        let eaten = self.eaten_by_slot.remove(&slot).unwrap_or_default();
        if eaten.is_empty() {
            return Vec::new();
        }
        let mut reserved = board.occupied_items.clone();
        let mut candidates = Vec::new();
        for row in 0..board.height {
            for col in 0..board.width {
                if board.is_valid_drop_cell(row, col) {
                    let dist = row.abs_diff(center.0) as u16 + col.abs_diff(center.1) as u16;
                    candidates.push((dist, row, col));
                }
            }
        }
        candidates.sort_unstable();

        let mut planned = Vec::new();
        for kind in eaten {
            let Some((_, row, col)) = candidates
                .iter()
                .copied()
                .find(|&(_, r, c)| !reserved.contains(&(r, c)))
            else {
                break;
            };
            let key = DropKey {
                round: self.round,
                generation: self.generation,
                item_seq: self.next_seq,
            };
            self.next_seq = self.next_seq.wrapping_add(1).max(1);
            reserved.insert((row, col));
            let drop = PlannedDrop {
                key,
                kind,
                row,
                col,
            };
            self.active_drops.insert(key, drop.clone());
            planned.push(drop);
        }
        planned
    }

    /// Claim requires an exact `DropKey` (round + generation + item_seq).
    /// A reused `item_seq` from an earlier round/generation cannot match.
    pub(crate) fn claim(&mut self, key: DropKey) -> Result<PlannedDrop, &'static str> {
        if key.round != self.round || key.generation != self.generation {
            return Err("stale_generation");
        }
        if self.claimed.contains(&key) {
            return Err("already_claimed");
        }
        let drop = self.active_drops.remove(&key).ok_or("unknown_drop")?;
        self.claimed.insert(key);
        Ok(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn death_drop_skips_walls_items_bombs_and_obstacles() {
        let mut kinds = vec![0u8; 5 * 5];
        // Center (2, 2) blocked by bomb; neighbors (2, 1) wall, (2, 3) box, (1, 2) item, (3, 2) obstacle.
        kinds[2 * 5 + 1] = 1;
        kinds[2 * 5 + 3] = 2;
        let items = BTreeSet::from([(1, 2)]);
        let bombs = BTreeSet::from([(2, 2)]);
        let obstacles = BTreeSet::from([(3, 2)]);
        let board = DropBoard {
            width: 5,
            height: 5,
            kinds: &kinds,
            occupied_items: &items,
            active_bombs: &bombs,
            placed_obstacles: &obstacles,
        };

        let mut ledger = DesignLedger::default();
        ledger.begin_round(1, 1);
        ledger.record_pickup(0, 0);
        ledger.record_pickup(0, 1);
        let drops = ledger.plan_death_drops(0, (2, 2), &board);
        assert_eq!(drops.len(), 2);
        let cells: BTreeSet<_> = drops.iter().map(|d| (d.row, d.col)).collect();
        assert_eq!(cells.len(), 2);
        for d in &drops {
            assert!(board.is_valid_drop_cell(d.row, d.col));
            assert!(!items.contains(&(d.row, d.col)));
            assert!(!bombs.contains(&(d.row, d.col)));
            assert!(!obstacles.contains(&(d.row, d.col)));
        }
    }

    #[test]
    fn drop_sequence_requires_generation_fence_not_seq_alone() {
        let kinds = vec![0u8; 3 * 3];
        let empty = BTreeSet::new();
        let board = DropBoard {
            width: 3,
            height: 3,
            kinds: &kinds,
            occupied_items: &empty,
            active_bombs: &empty,
            placed_obstacles: &empty,
        };

        let mut ledger = DesignLedger::default();
        ledger.begin_round(1, 10);
        ledger.record_pickup(0, 2);
        let r1_drop = ledger.plan_death_drops(0, (1, 1), &board).remove(0);
        assert_eq!(r1_drop.key.item_seq, 1);

        // Next round reuses item_seq == 1 with a new generation.
        ledger.begin_round(2, 11);
        ledger.record_pickup(0, 3);
        let r2_drop = ledger.plan_death_drops(0, (1, 1), &board).remove(0);
        assert_eq!(r2_drop.key.item_seq, 1);
        assert_ne!(r1_drop.key, r2_drop.key);

        // Old round key with the same item_seq is rejected.
        assert_eq!(ledger.claim(r1_drop.key), Err("stale_generation"));
        // Current round key succeeds once, then rejects duplicate.
        assert_eq!(ledger.claim(r2_drop.key).unwrap().kind, 3);
        assert_eq!(ledger.claim(r2_drop.key), Err("already_claimed"));
    }
}
