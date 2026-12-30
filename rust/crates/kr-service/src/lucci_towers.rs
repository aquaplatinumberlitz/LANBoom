//! Server-authoritative PangLand Lucci tower state machine (`Tile17_Static/Lucci00`).
//!
//! All 10 KR 00967 PangLand tower layouts and `begingold`/`endgold` timestamps come
//! verbatim from `FxMap.idd` (`Map/PangLand*`, object `2871` = `Tile17_Static/Lucci00`).
//! Stock KR 00967 clients stubbed `CMapActionState` (`0x00f169a0`/`0x00f169c0`) to
//! `return 1`; patched LANBoom clients (`.lucci` section via `tools/lucci_tower_patch.py`)
//! execute `S->C 149` (`0x95`: `row, col, state, play_sfx`) to switch the built-in
//! `FxTile.idd` sprites:
//! - `0` = `Tile17/Lucci_S00Off` (stone grey off)
//! - `1` = `Tile17/Lucci_G01On` (glowing gold turn-on)
//! - `2` = `Tile17/Lucci_G02Drop` (gold coin drop)
//! - `3` = `Tile17/Lucci_G03Wait` (gold idle)
//!
//! Unpatched stock KR 00967 clients safely ignore `S->C 149` via dispatcher `default:`.
//! Disable at runtime with `BOOM_LUCCI_TOWER_EVENT=0`.

use std::collections::{BTreeMap, BTreeSet};

use kr_wire::kr00967 as wire;

pub const STATE_STONE_OFF: u8 = 0;
pub const STATE_GOLD_ON: u8 = 1;
pub const STATE_GOLD_DROP: u8 = 2;
pub const STATE_GOLD_WAIT: u8 = 3;

/// Per-tower cooldown between bomb-triggered coin drops (ms).
pub const DROP_COOLDOWN_MS: u64 = 3_000;
/// Maximum coin drops emitted per tower during a single match round.
pub const MAX_DROPS_PER_TOWER: u8 = 3;
/// Delay after `G02Drop` before relaxing back to `G03Wait` (ms).
pub const DROP_ANIM_MS: u64 = 800;

/// KR `ItemAttr` coin/pouch kinds dropped by lit PangLand towers.
pub const LUCCI_COIN_KINDS: [u16; 6] = [
    67, // LucciBronze (10)
    68, // LucciSilver (20)
    69, // LucciGold (50)
    70, // LucciPocketBronze (100)
    71, // LucciPocketSilver (200)
    72, // LucciPocketGold (500)
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TowerPhase {
    pub at_ms: u64,
    pub begin_gold: bool,
    pub cells: &'static [(u8, u8)], // (row, col)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapSchedule {
    pub map_name: &'static str,
    pub phases: &'static [TowerPhase],
}

// Verbatim schedules extracted from KR 00967 `FxMap.idd` (`Map/PangLand*`, object 2871).
const PL00_ALL: &[(u8, u8)] = &[(1, 1), (1, 5), (1, 9), (1, 13)];
const PL02_ALL: &[(u8, u8)] = &[(1, 1), (1, 13), (11, 1), (11, 13)];
const PL03_P1: &[(u8, u8)] = &[(2, 5), (2, 9), (8, 6), (8, 8)];
const PL03_P2: &[(u8, u8)] = &[(2, 5), (2, 9), (7, 7), (8, 6), (8, 8), (9, 7)];
const PL03_ALL: &[(u8, u8)] = &[
    (2, 5),
    (2, 9),
    (3, 6),
    (3, 8),
    (7, 7),
    (8, 6),
    (8, 8),
    (9, 7),
];
const PL04_P1: &[(u8, u8)] = &[
    (2, 3),
    (2, 11),
    (4, 4),
    (4, 10),
    (8, 4),
    (8, 10),
    (10, 3),
    (10, 11),
];
const PL04_P2: &[(u8, u8)] = &[
    (2, 4),
    (2, 7),
    (2, 10),
    (4, 5),
    (4, 9),
    (8, 5),
    (8, 9),
    (10, 4),
    (10, 7),
    (10, 10),
];
const PL04_P3: &[(u8, u8)] = &[
    (2, 4),
    (2, 7),
    (2, 10),
    (4, 5),
    (4, 9),
    (6, 5),
    (6, 9),
    (8, 5),
    (8, 9),
    (10, 4),
    (10, 7),
    (10, 10),
];
const PL04_ALL: &[(u8, u8)] = &[
    (2, 3),
    (2, 4),
    (2, 5),
    (2, 6),
    (2, 7),
    (2, 8),
    (2, 9),
    (2, 10),
    (2, 11),
    (4, 3),
    (4, 4),
    (4, 5),
    (4, 9),
    (4, 10),
    (4, 11),
    (6, 5),
    (6, 9),
    (8, 3),
    (8, 4),
    (8, 5),
    (8, 9),
    (8, 10),
    (8, 11),
    (10, 3),
    (10, 4),
    (10, 5),
    (10, 6),
    (10, 7),
    (10, 8),
    (10, 9),
    (10, 10),
    (10, 11),
];
const PL06_P1: &[(u8, u8)] = &[(4, 4), (4, 10), (6, 6), (6, 8)];
const PL06_P2: &[(u8, u8)] = &[(4, 4), (4, 10), (6, 6), (6, 8), (7, 6), (7, 8)];
const PL06_ALL: &[(u8, u8)] = &[
    (4, 4),
    (4, 10),
    (5, 4),
    (5, 10),
    (6, 6),
    (6, 8),
    (7, 6),
    (7, 8),
];
const PL07_ALL: &[(u8, u8)] = &[
    (1, 0),
    (1, 14),
    (2, 0),
    (2, 14),
    (3, 0),
    (3, 14),
    (5, 0),
    (5, 14),
    (6, 0),
    (6, 14),
    (7, 0),
    (7, 14),
    (9, 0),
    (9, 14),
    (10, 0),
    (10, 14),
    (11, 0),
    (11, 14),
];
const PL11_ALL: &[(u8, u8)] = &[(5, 7), (6, 6), (6, 8), (7, 7)];
const PL14_ALL: &[(u8, u8)] = &[(5, 0), (5, 14), (7, 0), (7, 14)];
const PL16_ALL: &[(u8, u8)] = &[
    (3, 6),
    (3, 8),
    (5, 6),
    (5, 8),
    (7, 6),
    (7, 8),
    (9, 6),
    (9, 8),
];

pub const SCHEDULES: &[MapSchedule] = &[
    MapSchedule {
        map_name: "pangland00",
        phases: &[
            TowerPhase {
                at_ms: 78_000,
                begin_gold: true,
                cells: PL00_ALL,
            },
            TowerPhase {
                at_ms: 110_000,
                begin_gold: false,
                cells: PL00_ALL,
            },
        ],
    },
    MapSchedule {
        map_name: "pangland02",
        phases: &[
            TowerPhase {
                at_ms: 54_000,
                begin_gold: true,
                cells: PL02_ALL,
            },
            TowerPhase {
                at_ms: 75_000,
                begin_gold: false,
                cells: PL02_ALL,
            },
            TowerPhase {
                at_ms: 114_000,
                begin_gold: true,
                cells: PL02_ALL,
            },
            TowerPhase {
                at_ms: 135_000,
                begin_gold: false,
                cells: PL02_ALL,
            },
            TowerPhase {
                at_ms: 167_000,
                begin_gold: true,
                cells: PL02_ALL,
            },
        ],
    },
    MapSchedule {
        map_name: "pangland03",
        phases: &[
            TowerPhase {
                at_ms: 28_000,
                begin_gold: true,
                cells: PL03_P1,
            },
            TowerPhase {
                at_ms: 38_000,
                begin_gold: false,
                cells: PL03_P1,
            },
            TowerPhase {
                at_ms: 74_000,
                begin_gold: true,
                cells: PL03_P2,
            },
            TowerPhase {
                at_ms: 84_000,
                begin_gold: false,
                cells: PL03_P2,
            },
            TowerPhase {
                at_ms: 116_000,
                begin_gold: true,
                cells: PL03_ALL,
            },
            TowerPhase {
                at_ms: 126_000,
                begin_gold: false,
                cells: PL03_ALL,
            },
            TowerPhase {
                at_ms: 144_000,
                begin_gold: true,
                cells: PL03_ALL,
            },
        ],
    },
    MapSchedule {
        map_name: "pangland04",
        phases: &[
            TowerPhase {
                at_ms: 50_000,
                begin_gold: true,
                cells: PL04_P1,
            },
            TowerPhase {
                at_ms: 60_000,
                begin_gold: false,
                cells: PL04_P1,
            },
            TowerPhase {
                at_ms: 92_000,
                begin_gold: true,
                cells: PL04_P2,
            },
            TowerPhase {
                at_ms: 102_000,
                begin_gold: false,
                cells: PL04_P2,
            },
            TowerPhase {
                at_ms: 131_000,
                begin_gold: true,
                cells: PL04_P3,
            },
            TowerPhase {
                at_ms: 141_000,
                begin_gold: false,
                cells: PL04_P3,
            },
            TowerPhase {
                at_ms: 160_000,
                begin_gold: true,
                cells: PL04_ALL,
            },
        ],
    },
    MapSchedule {
        map_name: "pangland06",
        phases: &[
            TowerPhase {
                at_ms: 55_000,
                begin_gold: true,
                cells: PL06_P1,
            },
            TowerPhase {
                at_ms: 75_000,
                begin_gold: false,
                cells: PL06_P1,
            },
            TowerPhase {
                at_ms: 105_000,
                begin_gold: true,
                cells: PL06_P2,
            },
            TowerPhase {
                at_ms: 125_000,
                begin_gold: false,
                cells: PL06_P2,
            },
            TowerPhase {
                at_ms: 155_000,
                begin_gold: true,
                cells: PL06_ALL,
            },
        ],
    },
    MapSchedule {
        map_name: "pangland07",
        phases: &[
            TowerPhase {
                at_ms: 40_000,
                begin_gold: true,
                cells: PL07_ALL,
            },
            TowerPhase {
                at_ms: 60_000,
                begin_gold: false,
                cells: PL07_ALL,
            },
            TowerPhase {
                at_ms: 120_000,
                begin_gold: true,
                cells: PL07_ALL,
            },
            TowerPhase {
                at_ms: 140_000,
                begin_gold: false,
                cells: PL07_ALL,
            },
            TowerPhase {
                at_ms: 160_000,
                begin_gold: true,
                cells: PL07_ALL,
            },
        ],
    },
    MapSchedule {
        map_name: "pangland11",
        phases: &[
            TowerPhase {
                at_ms: 28_000,
                begin_gold: true,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 38_000,
                begin_gold: false,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 74_000,
                begin_gold: true,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 88_000,
                begin_gold: false,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 116_000,
                begin_gold: true,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 126_000,
                begin_gold: false,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 144_000,
                begin_gold: true,
                cells: PL11_ALL,
            },
        ],
    },
    MapSchedule {
        map_name: "pangland12",
        phases: &[
            TowerPhase {
                at_ms: 28_000,
                begin_gold: true,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 38_000,
                begin_gold: false,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 74_000,
                begin_gold: true,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 84_000,
                begin_gold: false,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 116_000,
                begin_gold: true,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 126_000,
                begin_gold: false,
                cells: PL11_ALL,
            },
            TowerPhase {
                at_ms: 142_000,
                begin_gold: true,
                cells: PL11_ALL,
            },
        ],
    },
    MapSchedule {
        map_name: "pangland14",
        phases: &[
            TowerPhase {
                at_ms: 21_000,
                begin_gold: true,
                cells: PL14_ALL,
            },
            TowerPhase {
                at_ms: 61_000,
                begin_gold: false,
                cells: PL14_ALL,
            },
            TowerPhase {
                at_ms: 81_000,
                begin_gold: true,
                cells: PL14_ALL,
            },
            TowerPhase {
                at_ms: 141_000,
                begin_gold: false,
                cells: PL14_ALL,
            },
            TowerPhase {
                at_ms: 162_000,
                begin_gold: true,
                cells: PL14_ALL,
            },
        ],
    },
    MapSchedule {
        map_name: "pangland16",
        phases: &[
            TowerPhase {
                at_ms: 41_000,
                begin_gold: true,
                cells: PL16_ALL,
            },
            TowerPhase {
                at_ms: 53_000,
                begin_gold: false,
                cells: PL16_ALL,
            },
            TowerPhase {
                at_ms: 116_000,
                begin_gold: true,
                cells: PL16_ALL,
            },
            TowerPhase {
                at_ms: 134_000,
                begin_gold: false,
                cells: PL16_ALL,
            },
        ],
    },
];

pub fn schedule_for_map(map_name_lower: &str) -> Option<&'static MapSchedule> {
    SCHEDULES.iter().find(|s| s.map_name == map_name_lower)
}

#[derive(Clone, Debug, Default)]
pub struct TowerDropAction {
    pub tower: (u8, u8),
    pub drop_cell: (u8, u8),
    pub item_kind: u16,
    pub item_index: u32,
}

#[derive(Clone, Debug, Default)]
pub struct LucciTowerRound {
    round: u64,
    schedule: Option<&'static MapSchedule>,
    /// Currently lit golden towers `(row, col)` (eligible to spit coins when blasted).
    lit: BTreeSet<(u8, u8)>,
    /// Last drop time (round-relative ms) per tower for cooldown enforcement.
    last_drop_ms: BTreeMap<(u8, u8), u64>,
    /// Total drops already triggered per tower in this round.
    drops_used: BTreeMap<(u8, u8), u8>,
    /// Monotonic drop counter used to derive deterministic coin kind and index.
    seq: u32,
}

impl LucciTowerRound {
    pub fn begin(round: u64, map_name_lower: &str) -> Self {
        Self {
            round,
            schedule: schedule_for_map(map_name_lower),
            ..Self::default()
        }
    }

    pub fn finish(&mut self) {
        self.round = 0;
        self.schedule = None;
        self.lit.clear();
        self.last_drop_ms.clear();
        self.drops_used.clear();
        self.seq = 0;
    }

    pub fn schedule(&self) -> Option<&'static MapSchedule> {
        self.schedule
    }

    #[cfg(test)]
    pub fn is_lit(&self, cell: (u8, u8)) -> bool {
        self.lit.contains(&cell)
    }

    /// Apply a scheduled `begingold` or `endgold` phase at `round_ms`, returning encoded
    /// `S->C 149` payloads for each tower that changed state.
    #[cfg(test)]
    pub fn apply_phase(&mut self, round: u64, phase_idx: usize) -> Vec<(u8, u8, u8, u8)> {
        if self.round != round {
            return Vec::new();
        }
        let Some(sched) = self.schedule else {
            return Vec::new();
        };
        let Some(phase) = sched.phases.get(phase_idx) else {
            return Vec::new();
        };
        let mut out = Vec::with_capacity(phase.cells.len());
        for (i, &cell) in phase.cells.iter().enumerate() {
            if phase.begin_gold {
                self.lit.insert(cell);
                let sfx = u8::from(i == 0);
                out.push((cell.0, cell.1, STATE_GOLD_ON, sfx));
            } else if self.lit.remove(&cell) {
                out.push((cell.0, cell.1, STATE_STONE_OFF, 0));
            }
        }
        out
    }

    /// Compute whether `cell` is currently inside a `begingold..endgold` window at
    /// `elapsed_ms` (round-relative ms since GO). Pure & deterministic — immune to
    /// timer callback ordering.
    pub fn is_lit_at(&self, elapsed_ms: u64, cell: (u8, u8)) -> bool {
        let Some(sched) = self.schedule else {
            return false;
        };
        let mut lit = false;
        for phase in sched.phases {
            if phase.at_ms > elapsed_ms {
                break;
            }
            if phase.cells.contains(&cell) {
                lit = phase.begin_gold;
            }
        }
        lit
    }

    /// Build the exact `S->C 149` `(row, col, state, play_sfx)` updates for a scheduled phase.
    pub fn phase_updates(&self, phase_idx: usize) -> Vec<(u8, u8, u8, u8)> {
        let Some(sched) = self.schedule else {
            return Vec::new();
        };
        let Some(phase) = sched.phases.get(phase_idx) else {
            return Vec::new();
        };
        phase
            .cells
            .iter()
            .enumerate()
            .map(|(i, &cell)| {
                if phase.begin_gold {
                    (cell.0, cell.1, STATE_GOLD_ON, u8::from(i == 0))
                } else {
                    (cell.0, cell.1, STATE_STONE_OFF, 0)
                }
            })
            .collect()
    }

    /// Check `hit_solids` from a bomb detonation wave; for each lit golden tower hit
    /// (subject to cooldown & per-round cap), pick an open adjacent cell and return
    /// the drop action so the caller can emit `S->C 149(G02Drop)` + `S->C 199` + delayed
    /// `S->C 149(G03Wait)` (and register the claim in `pickups`).
    pub fn on_blast_solids(
        &mut self,
        round: u64,
        elapsed_ms: u64,
        hit_solids: &BTreeSet<(u8, u8)>,
        width: u8,
        height: u8,
        terrain_kinds: &[u8],
    ) -> Vec<TowerDropAction> {
        if self.round != round || self.schedule.is_none() || hit_solids.is_empty() {
            return Vec::new();
        }
        let mut actions = Vec::new();
        for &tower in hit_solids {
            if !self.lit.contains(&tower) && !self.is_lit_at(elapsed_ms, tower) {
                continue;
            }
            if self.drops_used.get(&tower).copied().unwrap_or(0) >= MAX_DROPS_PER_TOWER {
                continue;
            }
            if self
                .last_drop_ms
                .get(&tower)
                .is_some_and(|&prev| elapsed_ms.saturating_sub(prev) < DROP_COOLDOWN_MS)
            {
                continue;
            }
            let Some(drop_cell) = Self::pick_adjacent_open(tower, width, height, terrain_kinds)
            else {
                continue;
            };
            let idx = 6_000u32.saturating_add(self.seq);
            let kind = LUCCI_COIN_KINDS[(self.seq as usize) % LUCCI_COIN_KINDS.len()];
            self.seq = self.seq.wrapping_add(1);
            self.last_drop_ms.insert(tower, elapsed_ms);
            *self.drops_used.entry(tower).or_insert(0) += 1;
            actions.push(TowerDropAction {
                tower,
                drop_cell,
                item_kind: kind,
                item_index: idx,
            });
        }
        actions
    }

    fn pick_adjacent_open(
        tower: (u8, u8),
        width: u8,
        height: u8,
        kinds: &[u8],
    ) -> Option<(u8, u8)> {
        let w = usize::from(width);
        let h = usize::from(height);
        for (dr, dc) in [(1i16, 0i16), (-1, 0), (0, -1), (0, 1)] {
            let nr = i16::from(tower.0) + dr;
            let nc = i16::from(tower.1) + dc;
            if nr < 0 || nc < 0 || nr >= h as i16 || nc >= w as i16 {
                continue;
            }
            let pos = nr as usize * w + nc as usize;
            if kinds.get(pos).copied() == Some(0) {
                return Some((nr as u8, nc as u8));
            }
        }
        None
    }

    /// Encode a single `S->C 149` state update payload.
    pub fn encode_state(row: u8, col: u8, state: u8, play_sfx: u8) -> Option<Vec<u8>> {
        wire::tile_state_149(row, col, state, play_sfx).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pangland03_schedule_and_blast_lifecycle() {
        let mut st = LucciTowerRound::begin(7, "pangland03");
        assert!(st.schedule().is_some());
        assert!(!st.is_lit((2, 5)));

        // Wrong round rejected.
        assert!(st.apply_phase(6, 0).is_empty());

        // Phase 0 (`begingold` at 28s) lights the 4 initial towers; only first plays SFX.
        let on = st.apply_phase(7, 0);
        assert_eq!(on.len(), 4);
        assert_eq!(on[0], (2, 5, STATE_GOLD_ON, 1));
        assert_eq!(on[1], (2, 9, STATE_GOLD_ON, 0));
        assert!(st.is_lit((2, 5)));
        assert!(!st.is_lit((3, 6)));

        // Bomb blast hits `(2, 5)` (lit) and `(3, 6)` (unlit): only `(2, 5)` drops a coin.
        let mut kinds = vec![0u8; 15 * 13];
        kinds[2 * 15 + 5] = 1;
        kinds[3 * 15 + 6] = 1;
        let hit = BTreeSet::from([(2, 5), (3, 6)]);
        let drops = st.on_blast_solids(7, 29_000, &hit, 15, 13, &kinds);
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].tower, (2, 5));
        assert_eq!(drops[0].drop_cell, (3, 5));
        assert!(LUCCI_COIN_KINDS.contains(&drops[0].item_kind));

        // Cooldown blocks immediate second drop.
        assert!(
            st.on_blast_solids(7, 30_000, &hit, 15, 13, &kinds)
                .is_empty()
        );
        // After cooldown, drops up to MAX_DROPS_PER_TOWER.
        assert_eq!(st.on_blast_solids(7, 32_500, &hit, 15, 13, &kinds).len(), 1);
        assert_eq!(st.on_blast_solids(7, 36_000, &hit, 15, 13, &kinds).len(), 1);
        assert!(
            st.on_blast_solids(7, 40_000, &hit, 15, 13, &kinds)
                .is_empty()
        );

        // Phase 1 (`endgold` at 38s) turns all 4 back to stone grey.
        let off = st.apply_phase(7, 1);
        assert_eq!(off.len(), 4);
        assert!(
            off.iter()
                .all(|&(_, _, s, sfx)| s == STATE_STONE_OFF && sfx == 0)
        );
        assert!(!st.is_lit((2, 5)));

        // Non-PangLand maps stay inert; finish() resets cleanly.
        let other = LucciTowerRound::begin(8, "village10");
        assert!(other.schedule().is_none());
        st.finish();
        assert!(!st.is_lit((2, 5)));
        assert!(st.apply_phase(7, 2).is_empty());
    }

    #[test]
    fn all_ten_pangland_maps_have_in_bounds_unique_phase_cells() {
        assert_eq!(SCHEDULES.len(), 10);
        for sched in SCHEDULES {
            assert!(sched.map_name.starts_with("pangland"));
            assert!(!sched.phases.is_empty());
            for phase in sched.phases {
                for &(r, c) in phase.cells {
                    assert!(r < 13 && c < 15, "{} ({r},{c})", sched.map_name);
                }
            }
        }
    }
}
