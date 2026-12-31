//! Exact 17-byte KR `00967` UDP movement codec and 4-layer human-like tactical AI brain.

use super::policy::{BotDifficulty, DifficultyProfile};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    time::Duration,
};

/// Exact KR `00967` peer movement UDP datagram length (`CP046`/`CP047`).
pub const UDP_MOVE_FRAME_LEN: usize = 17;
/// `12.5 packets/sec` (`80ms` interval), well within `CP377` (`<= 27 pkt/s`).
pub const UDP_MOVE_INTERVAL: Duration = Duration::from_millis(80);
/// BnbEmu-aligned deterministic bomb fuse (`ms`).
pub const DEFAULT_BOMB_FUSE_MS: u64 = crate::bombs::DEFAULT_BOMB_FUSE_MS;
/// Authoritative flame/water damage window used after S2C 158. Keeping the
/// window alive for several AI ticks prevents a bot from visually entering a
/// flame cell between the explosion packet and the next movement update.
pub const FLAME_DAMAGE_WINDOW_MS: u64 = crate::item_timing::FLAME_WINDOW_MS;
/// Bubble-trapped survival window before automatic pop-death (`7000ms`).
pub const BUBBLE_TRAP_DURATION_MS: u64 = crate::item_timing::TRAPPED_TIMEOUT_MS;
/// Delay (`ms`) after round start (`play196`/`153`) during `READY! GO!` countdown
/// where bots stand still like human players.
pub const ROUND_START_FREEZE_MS: u64 = crate::battle_clock::ROUND_START_FREEZE_MS;
/// BnbEmu bubble touch protection lock (`840ms`) before enemy pop or rescue.
pub const MIN_TRAP_BEFORE_ENEMY_POP_MS: u64 = crate::item_timing::BUBBLE_TOUCH_LOCK_MS;
/// Needle rescue invulnerability and release animation lock from BnbEmu.
pub const RESCUE_INVULN_MS: u64 = crate::item_timing::RESCUE_INVULN_MS;
pub const RELEASE_ANIM_LOCK_MS: u64 = crate::item_timing::RELEASE_ANIM_LOCK_MS;
/// Native bubble contact uses body overlap instead of identical tile indices.
const CONTACT_BODY_SIZE_PX: i16 = 40;
const CONTACT_MIN_AREA_PX: i32 = 400;
const ALL_RAY_PORTS: u8 = 0b1111;

pub type Tile = (u8, u8);
pub type BlastFootprint = (Vec<Tile>, Vec<Tile>);
type BombRayEntry = (Vec<Tile>, Vec<usize>);
type BfsQueueEntry = (Tile, u32, Option<Tile>);
type ReachableTiles = BTreeMap<Tile, (u32, Option<Tile>)>;
type TacticalGoal = (i32, Tile, Option<Tile>);
type BombRayEta = (Tile, Vec<Tile>, u8, u64);
type EscapeChoice = (Tile, Tile, usize);
type ScoredEscape = (i32, Tile, Tile, usize);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Facing {
    Left,
    Up,
    Right,
    #[default]
    Down,
}

impl Facing {
    pub const fn anim_state(self, moving: bool) -> u8 {
        match (moving, self) {
            (true, Self::Left) => 0x14,
            (true, Self::Up) => 0x15,
            (true, Self::Right) => 0x16,
            (true, Self::Down) => 0x17,
            (false, Self::Left) => 0x0c,
            (false, Self::Up) => 0x0d,
            (false, Self::Right) => 0x0e,
            (false, Self::Down) => 0x0f,
        }
    }

    pub const fn from_delta(dr: i16, dc: i16) -> Option<Self> {
        if dc < 0 {
            Some(Self::Left)
        } else if dc > 0 {
            Some(Self::Right)
        } else if dr < 0 {
            Some(Self::Up)
        } else if dr > 0 {
            Some(Self::Down)
        } else {
            None
        }
    }
}

pub const fn tile_center_pixels(row: u8, col: u8) -> (i16, i16) {
    (40 * (col as i16), 40 * (row as i16) + 39)
}

pub fn pixels_to_tile(pixel_x: i16, pixel_y: i16, width: u8, height: u8) -> (u8, u8) {
    let max_c = i16::from(width.saturating_sub(1));
    let max_r = i16::from(height.saturating_sub(1));
    let col = ((pixel_x.max(0) + 20) / 40).clamp(0, max_c) as u8;
    let row = (((pixel_y - 39).max(0) + 20) / 40).clamp(0, max_r) as u8;
    (row, col)
}

/// Low-level 17-byte KR `00967` movement frame encoder (`CA.exe@0xE667BE` + `0x14A5860` CRC-8).
pub fn encode_udp_movement_raw(
    bot_slot: u8,
    key_xor: u8,
    move_flag: u8,
    pixel_x: i16,
    pixel_y: i16,
    anim_state: u8,
    tick: u8,
) -> [u8; UDP_MOVE_FRAME_LEN] {
    let xb = pixel_x.to_le_bytes();
    let yb = pixel_y.to_le_bytes();
    let mut frame = [
        0x10, 0x01, bot_slot, 0x00, 0x00, key_xor, 0x00, bot_slot, move_flag, xb[0], xb[1], yb[0],
        yb[1], anim_state, 0x00, tick, 0x00,
    ];
    frame[16] = kr_wire::crc8(0, &frame[..16]);
    frame
}

/// High-level 17-byte KR `00967` movement frame encoder using `round_key` (`S->C 153` offset 15)
/// and `bot_profile_id` (`S->C 4` offset 25 / `S->C 106`).
#[allow(clippy::too_many_arguments)]
pub fn encode_udp_movement(
    bot_slot: u8,
    round_key: u32,
    bot_profile_id: u32,
    moving: bool,
    pixel_x: i16,
    pixel_y: i16,
    facing: Facing,
    tick: u8,
) -> [u8; UDP_MOVE_FRAME_LEN] {
    let key_xor = ((round_key & 0xFF) as u8) ^ ((bot_profile_id & 0xFF) as u8);
    let move_flag = if moving { 0x3a } else { 0x00 };
    encode_udp_movement_raw(
        bot_slot,
        key_xor,
        move_flag,
        pixel_x,
        pixel_y,
        facing.anim_state(moving),
        tick,
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeerUdpState {
    pub slot: u8,
    pub key_xor: u8,
    pub move_flag: u8,
    pub pixel_x: i16,
    pub pixel_y: i16,
    pub row: u8,
    pub col: u8,
    pub anim_state: u8,
    pub tick: u8,
}

/// Parse incoming 17-byte peer movement UDP datagrams (`frame.len() == 17 && frame[1] == 0x01`).
pub fn decode_udp_movement(frame: &[u8]) -> Option<PeerUdpState> {
    if frame.len() != UDP_MOVE_FRAME_LEN || frame[0] != 0x10 || frame[1] != 0x01 {
        return None;
    }
    if kr_wire::crc8(0, &frame[..16]) != frame[16] {
        return None;
    }
    let slot = frame[2];
    let pixel_x = i16::from_le_bytes([frame[9], frame[10]]);
    let pixel_y = i16::from_le_bytes([frame[11], frame[12]]);
    let col = ((pixel_x.max(0) + 20) / 40) as u8;
    let row = (((pixel_y - 39).max(0) + 20) / 40) as u8;
    Some(PeerUdpState {
        slot,
        key_xor: frame[5],
        move_flag: frame[8],
        pixel_x,
        pixel_y,
        row,
        col,
        anim_state: frame[13],
        tick: frame[15],
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Empty,
    Solid,
    SoftBox { hits: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveBomb {
    pub id: u16,
    pub owner: u8,
    pub row: u8,
    pub col: u8,
    pub power: u8,
    pub detonate_at_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FloorItem {
    pub index: u32,
    pub row: u8,
    pub col: u8,
    pub kind: u16,
    pub revealed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerLifeState {
    Alive,
    Trapped { since_ms: u64 },
    Dead,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeerStatus {
    pub slot: u8,
    pub team: u8,
    pub pixel_x: i16,
    pub pixel_y: i16,
    pub row: u8,
    pub col: u8,
    pub prev_tile: Option<(u8, u8)>,
    pub life: PeerLifeState,
    pub last_seen_ms: u64,
}

#[derive(Clone, Debug)]
pub struct BrainWorld {
    pub width: u8,
    pub height: u8,
    pub cells: Vec<CellKind>,
    pub ray_barriers: Vec<u8>,
    pub ray_ports: Vec<u8>,
    pub exploding_boxes: Vec<u8>,
    /// Per-cell open walking sides in KR `[W=bit0, N=bit1, E=bit2, S=bit3]` order.
    /// `0` blocks walking onto the cell (e.g. Camp barbed-wire Line01..04, Coral00/01)
    /// while leaving bomb `ray_ports` untouched.
    pub move_ports: Vec<u8>,
    pub disable_bombs: bool,
    pub bombs: BTreeMap<u16, LiveBomb>,
    pub items: BTreeMap<u32, FloorItem>,
    pub peers: BTreeMap<u8, PeerStatus>,
}

impl BrainWorld {
    pub fn new(width: u8, height: u8) -> Self {
        let len = usize::from(width) * usize::from(height);
        Self {
            width,
            height,
            cells: vec![CellKind::Empty; len],
            ray_barriers: vec![0; len],
            ray_ports: vec![ALL_RAY_PORTS; len],
            exploding_boxes: vec![0; len],
            move_ports: vec![ALL_RAY_PORTS; len],
            disable_bombs: false,
            bombs: BTreeMap::new(),
            items: BTreeMap::new(),
            peers: BTreeMap::new(),
        }
    }

    pub fn from_terrain_arrays(
        width: u8,
        height: u8,
        kinds: &[u8],
        hits: &[u8],
        ray_barriers: &[u8],
        ray_ports: &[u8],
        disable_bombs: bool,
    ) -> Self {
        let len = usize::from(width) * usize::from(height);
        let mut cells = vec![CellKind::Empty; len];
        for i in 0..len.min(kinds.len()) {
            cells[i] = match kinds[i] {
                1 => CellKind::Solid,
                2 => CellKind::SoftBox {
                    hits: hits.get(i).copied().unwrap_or(1).max(1),
                },
                _ => CellKind::Empty,
            };
        }
        let barriers = if ray_barriers.len() == len {
            ray_barriers.to_vec()
        } else {
            vec![0; len]
        };
        let ports = if ray_ports.len() == len {
            ray_ports.to_vec()
        } else {
            vec![ALL_RAY_PORTS; len]
        };
        let mut move_ports = vec![ALL_RAY_PORTS; len];
        if kinds.len() == len {
            let seed_sha = crate::sha256_hex(kinds);
            for &(r, c, mask) in super::obstacles::move_obstacles(&seed_sha) {
                if r < height && c < width {
                    move_ports[usize::from(r) * usize::from(width) + usize::from(c)] = mask;
                }
            }
        }
        Self {
            width,
            height,
            cells,
            ray_barriers: barriers,
            ray_ports: ports,
            exploding_boxes: vec![0; len],
            move_ports,
            disable_bombs,
            bombs: BTreeMap::new(),
            items: BTreeMap::new(),
            peers: BTreeMap::new(),
        }
    }

    pub fn set_exploding_boxes(&mut self, flags: &[u8]) {
        if flags.len() == self.cells.len() {
            self.exploding_boxes = flags.to_vec();
        }
    }

    #[inline]
    pub fn in_bounds(&self, row: i16, col: i16) -> bool {
        row >= 0 && col >= 0 && row < i16::from(self.height) && col < i16::from(self.width)
    }

    #[inline]
    pub fn idx(&self, row: u8, col: u8) -> usize {
        usize::from(row) * usize::from(self.width) + usize::from(col)
    }

    pub fn cell(&self, row: u8, col: u8) -> CellKind {
        if row >= self.height || col >= self.width {
            return CellKind::Solid;
        }
        self.cells[self.idx(row, col)]
    }

    pub fn set_cell(&mut self, row: u8, col: u8, kind: CellKind) {
        if row < self.height && col < self.width {
            let idx = self.idx(row, col);
            self.cells[idx] = kind;
        }
    }

    pub fn has_bomb_at(&self, row: u8, col: u8) -> bool {
        self.bombs.values().any(|b| b.row == row && b.col == col)
    }

    pub fn is_walkable(&self, row: u8, col: u8) -> bool {
        row < self.height
            && col < self.width
            && self.cell(row, col) == CellKind::Empty
            && self.move_ports[self.idx(row, col)] != 0
            && !self.has_bomb_at(row, col)
    }

    pub fn can_step(&self, r: u8, c: u8, nr: u8, nc: u8) -> bool {
        if !self.is_walkable(nr, nc) {
            return false;
        }
        let dir = match (i16::from(nr) - i16::from(r), i16::from(nc) - i16::from(c)) {
            (0, -1) => 0, // W
            (-1, 0) => 1, // N
            (0, 1) => 2,  // E
            (1, 0) => 3,  // S
            _ => return true,
        };
        let out_bit = 1u8 << dir;
        let in_bit = 1u8 << (dir ^ 2);
        (self.move_ports[self.idx(r, c)] & out_bit) != 0
            && (self.move_ports[self.idx(nr, nc)] & in_bit) != 0
    }

    /// Compute unobstructed 4-way blast cells `(row, col)` and hit soft-boxes for one bomb.
    /// Direction order `[W, N, E, S]` matches `terrain.rs` (`ray_ports` bitmask `0..4`).
    pub fn blast_footprint(&self, origin_row: u8, origin_col: u8, power: u8) -> BlastFootprint {
        if origin_row >= self.height || origin_col >= self.width {
            return (Vec::new(), Vec::new());
        }
        let origin = self.idx(origin_row, origin_col);
        let mut affected = vec![(origin_row, origin_col)];
        let mut hit_boxes = Vec::new();
        if self.ray_barriers[origin] != 0 {
            return (affected, hit_boxes);
        }
        for (direction, dr, dc) in [(0, 0i16, -1i16), (1, -1, 0), (2, 0, 1), (3, 1, 0)] {
            let outgoing = 1u8 << direction;
            let incoming = 1u8 << (direction ^ 2);
            let mut prev = origin;
            for dist in 1..=i16::from(power) {
                if self.ray_ports[prev] & outgoing == 0 {
                    break;
                }
                let nr = i16::from(origin_row) + dr * dist;
                let nc = i16::from(origin_col) + dc * dist;
                if !self.in_bounds(nr, nc) {
                    break;
                }
                let r = nr as u8;
                let c = nc as u8;
                let index = self.idx(r, c);
                if self.ray_barriers[index] != 0 || self.ray_ports[index] & incoming == 0 {
                    break;
                }
                match self.cells[index] {
                    CellKind::Solid => break,
                    CellKind::SoftBox { .. } => {
                        hit_boxes.push((r, c));
                        break;
                    }
                    CellKind::Empty => {
                        affected.push((r, c));
                        if self.has_bomb_at(r, c) {
                            break;
                        }
                        prev = index;
                    }
                }
            }
        }
        (affected, hit_boxes)
    }

    /// Compute earliest blast arrival `eta_ms` relative to `now_ms` on every map tile.
    /// When `chain_aware` is `true`, overlapping bomb rays propagate earlier detonation times.
    pub fn compute_danger_grid(
        &self,
        now_ms: u64,
        extra_bomb: Option<(u8, u8, u8, u64)>,
        chain_aware: bool,
    ) -> Vec<Option<u64>> {
        let len = usize::from(self.width) * usize::from(self.height);
        let mut danger = vec![None; len];
        for (_origin, cells, _power, eta) in
            self.compute_bomb_rays_and_etas(now_ms, extra_bomb, None, chain_aware)
        {
            for (r, c) in cells {
                let idx = self.idx(r, c);
                danger[idx] = Some(danger[idx].map_or(eta, |cur: u64| cur.min(eta)));
            }
        }
        danger
    }

    /// Compute `(origin, affected_cells, power, relative_eta_ms)` for every active bomb plus
    /// optional `pending_bomb` (un-echoed own `PlaceBomb118`) and hypothetical `extra_bomb`,
    /// respecting `ray_barriers` / `ray_ports` and optional chain-detonation relaxation.
    pub(super) fn compute_bomb_rays_and_etas(
        &self,
        now_ms: u64,
        extra_bomb: Option<(u8, u8, u8, u64)>,
        pending_bomb: Option<(u8, u8, u8, u64)>,
        chain_aware: bool,
    ) -> Vec<BombRayEta> {
        let mut sim_bombs: Vec<(u8, u8, u8, u64)> = self
            .bombs
            .values()
            .map(|b| {
                (
                    b.row,
                    b.col,
                    b.power,
                    b.detonate_at_ms.saturating_sub(now_ms),
                )
            })
            .collect();
        if let Some((r, c, p, fuse_ms)) = pending_bomb
            && !sim_bombs.iter().any(|&(br, bc, _, _)| br == r && bc == c)
        {
            sim_bombs.push((r, c, p, fuse_ms));
        }
        if let Some((r, c, p, fuse_ms)) = extra_bomb
            && !sim_bombs.iter().any(|&(br, bc, _, _)| br == r && bc == c)
        {
            sim_bombs.push((r, c, p, fuse_ms));
        }
        if sim_bombs.is_empty() {
            return Vec::new();
        }

        // Precompute each simulated bomb's ray cells (stopping at solid walls, soft boxes,
        // and any other simulated bomb).
        let mut bomb_positions: BTreeMap<(u8, u8), usize> = BTreeMap::new();
        for (idx, &(r, c, _, _)) in sim_bombs.iter().enumerate() {
            bomb_positions.insert((r, c), idx);
        }

        let mut rays: Vec<BombRayEntry> = Vec::with_capacity(sim_bombs.len());
        for (b_idx, &(origin_r, origin_c, power, _)) in sim_bombs.iter().enumerate() {
            let mut cells = Vec::new();
            let mut linked = Vec::new();
            if origin_r < self.height && origin_c < self.width {
                cells.push((origin_r, origin_c));
                let origin = self.idx(origin_r, origin_c);
                if self.ray_barriers[origin] == 0 {
                    for (direction, dr, dc) in [(0, 0i16, -1i16), (1, -1, 0), (2, 0, 1), (3, 1, 0)]
                    {
                        let outgoing = 1u8 << direction;
                        let incoming = 1u8 << (direction ^ 2);
                        let mut prev = origin;
                        for dist in 1..=i16::from(power) {
                            if self.ray_ports[prev] & outgoing == 0 {
                                break;
                            }
                            let nr = i16::from(origin_r) + dr * dist;
                            let nc = i16::from(origin_c) + dc * dist;
                            if !self.in_bounds(nr, nc) {
                                break;
                            }
                            let r = nr as u8;
                            let c = nc as u8;
                            let index = self.idx(r, c);
                            if self.ray_barriers[index] != 0
                                || self.ray_ports[index] & incoming == 0
                            {
                                break;
                            }
                            match self.cells[index] {
                                CellKind::Solid | CellKind::SoftBox { .. } => break,
                                CellKind::Empty => {
                                    cells.push((r, c));
                                    if let Some(&other_idx) = bomb_positions.get(&(r, c))
                                        && other_idx != b_idx
                                    {
                                        linked.push(other_idx);
                                        break;
                                    }
                                    prev = index;
                                }
                            }
                        }
                    }
                }
            }
            rays.push((cells, linked));
        }

        let mut etas: Vec<u64> = sim_bombs.iter().map(|b| b.3).collect();
        if chain_aware {
            // Fixed-point relaxation across overlapping bomb rays.
            for _ in 0..etas.len() {
                let mut changed = false;
                for i in 0..etas.len() {
                    let t = etas[i];
                    for &neighbor in &rays[i].1 {
                        if t < etas[neighbor] {
                            etas[neighbor] = t;
                            changed = true;
                        }
                    }
                }
                if !changed {
                    break;
                }
            }
        }

        sim_bombs
            .into_iter()
            .zip(rays)
            .zip(etas)
            .map(|(((r, c, p, _), (cells, _)), eta)| ((r, c), cells, p, eta))
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotLifeState {
    Alive,
    Trapped {
        trapped_at_ms: u64,
        needle_pop_at_ms: u64,
        deadline_ms: u64,
    },
    Dead,
}

/// KR 00967 `ItemAttr` header & BnbEmu `DEFAULT_DEATH_DROP_PERCENT` (60%).
pub const DEATH_DROP_PERCENT: u64 = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotAction {
    PlaceBomb118 {
        row: u8,
        col: u8,
        power: u8,
    },
    ClaimItem124 {
        index: u32,
        row: u8,
        col: u8,
        kind: u16,
    },
    SendTrap17 {
        pixel_x: u16,
        pixel_y: u16,
    },
    SendNeedleEscape {
        pixel_x: u16,
        pixel_y: u16,
    },
    SendRescue18 {
        rescuer_slot: u8,
        pixel_x: u16,
        pixel_y: u16,
    },
    SendDeath19 {
        pixel_x: u16,
        pixel_y: u16,
        /// KR 00967 `127/sub19` death-dropped items `(row, col, index, kind)`.
        drops: Vec<(u8, u8, u32, u16)>,
    },
    UseShield127 {
        pixel_x: u16,
        pixel_y: u16,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct BotStats {
    pub capacity: usize,
    pub max_capacity: usize,
    pub power: u8,
    pub max_power: u8,
    pub speed: u8,
    pub max_speed: u8,
}

impl Default for BotStats {
    fn default() -> Self {
        Self {
            capacity: 1,
            max_capacity: 7,
            power: 1,
            max_power: 7,
            speed: 5,
            max_speed: 8,
        }
    }
}

/// 4-Layer Human-Like Tactical AI Brain for one bot slot in an active round.
pub struct BotBrain {
    pub slot: u8,
    pub team: u8,
    pub difficulty: BotDifficulty,
    pub stats: BotStats,
    pub world: BrainWorld,
    pub life: BotLifeState,
    pub row: u8,
    pub col: u8,
    pub pixel_x: i16,
    pub pixel_y: i16,
    pub facing: Facing,
    pub moving: bool,
    pub target_tile: Option<(u8, u8)>,
    pub has_needle: bool,
    pub shield_charges: u8,
    pub shield_active_until_ms: u64,
    pub invulnerable_until_ms: u64,
    pub release_lock_until_ms: u64,
    pub start_freeze_until_ms: u64,
    pub needle_supported: bool,
    pub rescue_supported: bool,
    pub shield_supported: bool,
    /// When `true` (default in PvP; disabled in Monster mode), bots roll
    /// `DEATH_DROP_PERCENT` (60%) for eaten non-Lucci items on death.
    pub death_drop_enabled: bool,
    eaten_items: Vec<(u32, u16)>,
    active_flames: BTreeMap<Tile, u64>,
    /// Un-echoed own `PlaceBomb118`: `(row, col, power, placed_at_ms, expires_at_ms)`.
    /// Cleared on matching `S->C 159`, explosion, or TTL expiry (`700ms`).
    pending_own_bomb: Option<(u8, u8, u8, u64, u64)>,
    last_decision_ms: Option<u64>,
    last_move_step_ms: Option<u64>,
    last_udp_emit_ms: Option<u64>,
    last_emitted_state: Option<(i16, i16, u8)>,
    udp_tick: u8,
    rng_state: u64,
    claimed_indices: BTreeSet<u32>,
}

impl BotBrain {
    pub fn new(
        slot: u8,
        team: u8,
        difficulty: BotDifficulty,
        spawn_row: u8,
        spawn_col: u8,
        world: BrainWorld,
        seed: u64,
    ) -> Self {
        let (px, py) = tile_center_pixels(spawn_row, spawn_col);
        Self {
            slot,
            team,
            difficulty,
            stats: BotStats::default(),
            world,
            life: BotLifeState::Alive,
            row: spawn_row,
            col: spawn_col,
            pixel_x: px,
            pixel_y: py,
            facing: Facing::Down,
            moving: false,
            target_tile: None,
            has_needle: false,
            shield_charges: 0,
            shield_active_until_ms: 0,
            invulnerable_until_ms: 0,
            release_lock_until_ms: 0,
            start_freeze_until_ms: 0,
            needle_supported: true,
            rescue_supported: true,
            shield_supported: false,
            death_drop_enabled: true,
            eaten_items: Vec::new(),
            active_flames: BTreeMap::new(),
            pending_own_bomb: None,
            last_decision_ms: None,
            last_move_step_ms: None,
            last_udp_emit_ms: None,
            last_emitted_state: None,
            udp_tick: 0,
            rng_state: seed ^ 0x9E37_79B9_7F4A_7C15 ^ (u64::from(slot) << 17),
            claimed_indices: BTreeSet::new(),
        }
    }

    pub fn set_difficulty(&mut self, difficulty: BotDifficulty) {
        self.difficulty = difficulty;
    }

    pub fn set_start_freeze_ms(&mut self, freeze_ms: u64) {
        self.start_freeze_until_ms = freeze_ms;
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng_state;
        if x == 0 {
            x = 0xD1B5_4A32_D192_ED03;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    /// Legal character walk speed in pixels/second (`speed` level `1..=10`).
    pub const fn walk_speed_px_per_sec(&self) -> u32 {
        match self.life {
            BotLifeState::Alive => 100 + 24 * (self.stats.speed as u32),
            BotLifeState::Trapped { .. } => 28,
            BotLifeState::Dead => 0,
        }
    }

    /// Time (`ms`) required for the bot to traverse one 40-pixel tile legally.
    pub const fn ms_per_tile(&self) -> u64 {
        let px_s = self.walk_speed_px_per_sec();
        if px_s == 0 {
            return 10_000;
        }
        40_000_u32.div_ceil(px_s) as u64
    }

    pub fn danger_eta_ms(&self, now_ms: u64, row: u8, col: u8) -> Option<u64> {
        if row >= self.world.height || col >= self.world.width {
            return None;
        }
        let grid = self.world.compute_danger_grid(
            now_ms,
            None,
            self.difficulty.profile().chain_danger_awareness,
        );
        grid[self.world.idx(row, col)]
    }

    pub fn active_own_bombs(&self) -> usize {
        self.world
            .bombs
            .values()
            .filter(|b| b.owner == self.slot)
            .count()
    }

    fn active_pending_bomb(&self, now_ms: u64) -> Option<(u8, u8, u8, u64)> {
        let (r, c, p, placed_ms, expires_ms) = self.pending_own_bomb?;
        if now_ms >= expires_ms || self.world.has_bomb_at(r, c) {
            return None;
        }
        let detonate_ms = placed_ms.saturating_add(DEFAULT_BOMB_FUSE_MS);
        Some((r, c, p, detonate_ms.saturating_sub(now_ms)))
    }

    pub(super) fn active_own_bombs_at(&self, now_ms: u64) -> usize {
        self.active_own_bombs() + usize::from(self.active_pending_bomb(now_ms).is_some())
    }

    fn has_bomb_or_pending_at(&self, now_ms: u64, row: u8, col: u8) -> bool {
        self.world.has_bomb_at(row, col)
            || self
                .active_pending_bomb(now_ms)
                .is_some_and(|(pr, pc, _, _)| pr == row && pc == col)
    }

    fn pixel_offset_ms(&self) -> u64 {
        let (cx, cy) = tile_center_pixels(self.row, self.col);
        let dist_px = (i32::from(self.pixel_x) - i32::from(cx)).abs()
            + (i32::from(self.pixel_y) - i32::from(cy)).abs();
        let px_s = self.walk_speed_px_per_sec().max(1);
        ((u64::try_from(dist_px).unwrap_or(0)) * 1000) / u64::from(px_s)
    }

    fn record_pending_bomb(&mut self, now_ms: u64, row: u8, col: u8, power: u8) {
        const PENDING_BOMB_TTL_MS: u64 = 700;
        self.pending_own_bomb = Some((
            row,
            col,
            power,
            now_ms,
            now_ms.saturating_add(PENDING_BOMB_TTL_MS),
        ));
    }

    pub fn on_bomb_spawned(
        &mut self,
        id: u16,
        owner: u8,
        row: u8,
        col: u8,
        power: u8,
        now_ms: u64,
    ) {
        if owner == self.slot
            && self
                .pending_own_bomb
                .is_some_and(|(pr, pc, _, _, _)| pr == row && pc == col)
        {
            self.pending_own_bomb = None;
        }
        self.world.bombs.insert(
            id,
            LiveBomb {
                id,
                owner,
                row,
                col,
                power,
                detonate_at_ms: now_ms + DEFAULT_BOMB_FUSE_MS,
            },
        );
    }

    /// Update a kicked/punched bomb (`S->C 162`) in the bot's live world so subsequent
    /// danger planning and `S->C 158` blast footprints use the bomb's landing cell.
    pub fn on_bomb_moved162(&mut self, id: u16, target_row: u8, target_col: u8, now_ms: u64) {
        if let Some(bomb) = self.world.bombs.get_mut(&id) {
            bomb.row = target_row;
            bomb.col = target_col;
            bomb.detonate_at_ms = now_ms
                .saturating_add(crate::bombs::LAUNCHED_BOMB_ACTIVATION_DELAY_MS)
                .saturating_add(crate::bombs::DEFAULT_LANDING_FUSE_MS);
        }
    }

    fn hits_bot_body(&self, cells: &BTreeSet<Tile>) -> bool {
        if cells.contains(&(self.row, self.col)) {
            return true;
        }
        // Slight visual-overlap check (±24 px from tile center vs ±20 px midpoint)
        // so a bot visibly straddling a flame cell as it steps out is still trapped.
        cells.iter().any(|&(r, c)| {
            let (cx, cy) = tile_center_pixels(r, c);
            (self.pixel_x - cx).abs() <= 24 && (self.pixel_y - cy).abs() <= 24
        })
    }

    fn apply_flame_damage(&mut self, now_ms: u64) -> Option<BotAction> {
        self.active_flames.retain(|_, expires| *expires > now_ms);
        if self.life != BotLifeState::Alive
            || now_ms < self.invulnerable_until_ms
            || !self.active_flames.contains_key(&(self.row, self.col))
        {
            return None;
        }
        self.enter_trapped(now_ms);
        Some(BotAction::SendTrap17 {
            pixel_x: self.pixel_x.max(0) as u16,
            pixel_y: self.pixel_y.max(0) as u16,
        })
    }

    /// Enter the local bubble state from an authoritative `S->C 170/sub17`.
    ///
    /// A bot can be trapped by a human player's blast, so it is not sufficient
    /// to infer this state only from the bot's own `S->C 158` blast simulation.
    /// Keep the same reaction/expiry timing as locally detected flame damage,
    /// but do not emit a second `C->S 127/sub17` for the already accepted report.
    fn enter_trapped(&mut self, now_ms: u64) {
        if matches!(self.life, BotLifeState::Trapped { .. }) {
            return;
        }
        let (min_d, max_d) = self.difficulty.profile().needle_delay_range_ms;
        let span = (max_d.saturating_sub(min_d)).max(1);
        let needle_delay = min_d + (self.next_rand() % span);
        self.life = BotLifeState::Trapped {
            trapped_at_ms: now_ms,
            needle_pop_at_ms: now_ms + needle_delay,
            deadline_ms: now_ms + BUBBLE_TRAP_DURATION_MS,
        };
        self.target_tile = None;
        self.moving = false;
    }

    /// Handle `S->C 158` bomb detonation: update soft-boxes, reveal hidden items,
    /// and check whether this bot's tile lies inside the unobstructed blast ray!
    pub fn on_bomb_exploded(&mut self, root_id: u16, now_ms: u64) -> Vec<BotAction> {
        let mut actions = Vec::new();
        let Some(first_bomb) = self.world.bombs.remove(&root_id) else {
            return actions;
        };
        let mut queue = VecDeque::from([first_bomb]);
        let mut all_affected = BTreeSet::new();
        let mut all_hit_boxes = BTreeSet::new();
        while let Some(bomb) = queue.pop_front() {
            let (affected, hit_boxes) = self.world.blast_footprint(bomb.row, bomb.col, bomb.power);
            for cell in &affected {
                all_affected.insert(*cell);
            }
            for bx in hit_boxes {
                all_hit_boxes.insert(bx);
            }
            let chained_ids: Vec<u16> = self
                .world
                .bombs
                .values()
                .filter(|other| affected.contains(&(other.row, other.col)))
                .map(|other| other.id)
                .collect();
            for cid in chained_ids {
                if let Some(cb) = self.world.bombs.remove(&cid) {
                    queue.push_back(cb);
                }
            }
        }

        for cell in &all_affected {
            self.active_flames
                .insert(*cell, now_ms.saturating_add(FLAME_DAMAGE_WINDOW_MS));
        }

        let mut secondary = VecDeque::new();
        for (br, bc) in all_hit_boxes {
            if let CellKind::SoftBox { hits } = self.world.cell(br, bc) {
                if hits <= 1 {
                    let bidx = self.world.idx(br, bc);
                    self.world.set_cell(br, bc, CellKind::Empty);
                    for item in self.world.items.values_mut() {
                        if item.row == br && item.col == bc {
                            item.revealed = true;
                        }
                    }
                    if self.world.exploding_boxes.get(bidx).copied().unwrap_or(0) != 0 {
                        secondary.push_back((br, bc));
                    }
                } else {
                    self.world
                        .set_cell(br, bc, CellKind::SoftBox { hits: hits - 1 });
                }
            }
        }
        // Mirror `terrain.rs::blast_committed` secondary 4-neighbor chain for exploding boxes.
        while let Some((sr, sc)) = secondary.pop_front() {
            let origin = self.world.idx(sr, sc);
            for (dir, dr, dc) in [(0usize, 0i16, -1i16), (1, -1, 0), (2, 0, 1), (3, 1, 0)] {
                if self.world.ray_ports[origin] & (1 << dir) == 0 {
                    continue;
                }
                let nr = i16::from(sr) + dr;
                let nc = i16::from(sc) + dc;
                if !self.world.in_bounds(nr, nc) {
                    continue;
                }
                let (nr_u, nc_u) = (nr as u8, nc as u8);
                let nidx = self.world.idx(nr_u, nc_u);
                if self.world.ray_barriers[nidx] != 0
                    || self.world.ray_ports[nidx] & (1 << (dir ^ 2)) == 0
                {
                    continue;
                }
                if let CellKind::SoftBox { hits } = self.world.cell(nr_u, nc_u) {
                    if hits <= 1 {
                        self.world.set_cell(nr_u, nc_u, CellKind::Empty);
                        for item in self.world.items.values_mut() {
                            if item.row == nr_u && item.col == nc_u {
                                item.revealed = true;
                            }
                        }
                        if self.world.exploding_boxes.get(nidx).copied().unwrap_or(0) != 0 {
                            secondary.push_back((nr_u, nc_u));
                        }
                    } else {
                        self.world
                            .set_cell(nr_u, nc_u, CellKind::SoftBox { hits: hits - 1 });
                    }
                }
            }
        }

        if self.life == BotLifeState::Alive && self.hits_bot_body(&all_affected) {
            if now_ms < self.shield_active_until_ms || now_ms < self.invulnerable_until_ms {
                // Active Shield absorbs the blast.
                self.active_flames.remove(&(self.row, self.col));
            } else if self.shield_charges > 0
                && self.shield_supported
                && self.difficulty.profile().use_active_items
            {
                self.shield_charges -= 1;
                self.shield_active_until_ms = now_ms + 1500;
                self.active_flames.remove(&(self.row, self.col));
                actions.push(BotAction::UseShield127 {
                    pixel_x: self.pixel_x.max(0) as u16,
                    pixel_y: self.pixel_y.max(0) as u16,
                });
            } else {
                // Ensure the bot's own cell is marked active when caught via visual-overlap
                // tolerance so `apply_flame_damage` triggers `SendTrap17` immediately.
                self.active_flames
                    .entry((self.row, self.col))
                    .or_insert_with(|| now_ms.saturating_add(FLAME_DAMAGE_WINDOW_MS));
                if let Some(action) = self.apply_flame_damage(now_ms) {
                    actions.push(action);
                }
            }
        }
        actions
    }

    pub fn on_block_move164(&mut self, from_row: u8, from_col: u8, to_row: u8, to_col: u8) {
        let kind = self.world.cell(from_row, from_col);
        if matches!(kind, CellKind::SoftBox { .. }) {
            self.world.set_cell(from_row, from_col, CellKind::Empty);
            self.world.set_cell(to_row, to_col, kind);
        }
    }

    pub fn on_item_picked_up(&mut self, slot: u8, index: u32, kind: u16) {
        self.world.items.remove(&index);
        self.claimed_indices.remove(&index);
        if slot == self.slot {
            if crate::pickups::lucci_value(kind).is_none() {
                self.eaten_items.push((index, kind));
            }
            match kind {
                0 => {
                    self.stats.capacity = (self.stats.capacity + 1).min(self.stats.max_capacity);
                }
                1 => {
                    self.stats.power = (self.stats.power + 1).min(self.stats.max_power);
                }
                2 => {
                    self.stats.speed = (self.stats.speed + 1).min(self.stats.max_speed);
                }
                5 => {
                    self.stats.power = self.stats.max_power;
                }
                145 => {
                    self.has_needle = true;
                }
                151 => {
                    self.shield_charges = self.shield_charges.saturating_add(2).min(6);
                }
                _ => {}
            }
        }
    }

    /// Roll KR 00967 / BnbEmu `DEATH_DROP_PERCENT` (60%) for eaten non-Lucci items
    /// on death, placing drops on distinct open floor cells away from the death
    /// tile, walls/boxes, live items, and active bombs. Always clears `eaten_items`.
    pub(crate) fn plan_death_drops(&mut self) -> Vec<(u8, u8, u32, u16)> {
        let mut eaten = std::mem::take(&mut self.eaten_items);
        if !self.death_drop_enabled || eaten.is_empty() {
            return Vec::new();
        }
        // Fisher-Yates shuffle eaten items.
        for i in (1..eaten.len()).rev() {
            let j = (self.next_rand() as usize) % (i + 1);
            eaten.swap(i, j);
        }
        let selected: Vec<(u32, u16)> = eaten
            .into_iter()
            .filter(|&(index, _)| index < crate::pickups::MAX_CLIENT_ITEM_INDEX)
            .filter(|_| self.next_rand() % 100 < DEATH_DROP_PERCENT)
            .collect();
        if selected.is_empty() {
            return Vec::new();
        }
        let width = self.world.width;
        let height = self.world.height;
        let mut candidates = Vec::new();
        for row in 0..height {
            for col in 0..width {
                if (row, col) == (self.row, self.col) {
                    continue;
                }
                let idx = usize::from(row) * usize::from(width) + usize::from(col);
                if self.world.cells.get(idx) != Some(&CellKind::Empty) {
                    continue;
                }
                if self.world.move_ports.get(idx) == Some(&0) {
                    continue;
                }
                if self
                    .world
                    .items
                    .values()
                    .any(|item| (item.row, item.col) == (row, col))
                {
                    continue;
                }
                if self
                    .world
                    .bombs
                    .values()
                    .any(|bomb| (bomb.row, bomb.col) == (row, col))
                {
                    continue;
                }
                candidates.push((row, col));
            }
        }
        if candidates.is_empty() {
            return Vec::new();
        }
        for i in (1..candidates.len()).rev() {
            let j = (self.next_rand() as usize) % (i + 1);
            candidates.swap(i, j);
        }
        let limit = selected.len().min(candidates.len()).min(u8::MAX as usize);
        (0..limit)
            .map(|i| {
                let (row, col) = candidates[i];
                let (index, kind) = selected[i];
                (row, col, index, kind)
            })
            .collect()
    }

    pub fn on_peer_udp(&mut self, udp: PeerUdpState, now_ms: u64) {
        if udp.slot == self.slot {
            return;
        }
        let (row, col) = pixels_to_tile(
            udp.pixel_x,
            udp.pixel_y,
            self.world.width,
            self.world.height,
        );
        if let Some(peer) = self.world.peers.get_mut(&udp.slot) {
            if (peer.row, peer.col) != (row, col) {
                peer.prev_tile = Some((peer.row, peer.col));
            }
            peer.pixel_x = udp.pixel_x;
            peer.pixel_y = udp.pixel_y;
            peer.row = row;
            peer.col = col;
            peer.last_seen_ms = now_ms;
        } else {
            self.world.peers.insert(
                udp.slot,
                PeerStatus {
                    slot: udp.slot,
                    team: udp.slot,
                    pixel_x: udp.pixel_x,
                    pixel_y: udp.pixel_y,
                    row,
                    col,
                    prev_tile: None,
                    life: PeerLifeState::Alive,
                    last_seen_ms: now_ms,
                },
            );
        }
    }

    pub fn on_peer_life170(
        &mut self,
        subtype: u8,
        slot: u8,
        x: Option<u16>,
        y: Option<u16>,
        now_ms: u64,
    ) {
        if slot == self.slot {
            // `sub17` is the authoritative server notification that this bot
            // is inside a water bubble. This commonly arrives when a human
            // player caused the blast; without recording it, the bot remains
            // `Alive` and can never pop on an enemy body contact.
            if subtype == 17 {
                if let (Some(px), Some(py)) = (x, y) {
                    self.pixel_x = px as i16;
                    self.pixel_y = py as i16;
                    (self.row, self.col) = pixels_to_tile(
                        self.pixel_x,
                        self.pixel_y,
                        self.world.width,
                        self.world.height,
                    );
                }
                self.enter_trapped(now_ms);
                return;
            }
            match subtype {
                1 | 18 | 21 => {
                    if subtype == 1 {
                        self.invulnerable_until_ms = now_ms.saturating_add(RESCUE_INVULN_MS);
                    }
                    if subtype == 1 || subtype == 18 {
                        self.release_lock_until_ms = now_ms.saturating_add(RELEASE_ANIM_LOCK_MS);
                    }
                    if matches!(self.life, BotLifeState::Trapped { .. }) {
                        self.life = BotLifeState::Alive;
                    }
                }
                19 => {
                    self.life = BotLifeState::Dead;
                    self.moving = false;
                    self.target_tile = None;
                }
                _ => {}
            }
            return;
        }
        if let Some(peer) = self.world.peers.get_mut(&slot) {
            if let (Some(px), Some(py)) = (x, y) {
                let (r, c) =
                    pixels_to_tile(px as i16, py as i16, self.world.width, self.world.height);
                peer.pixel_x = px as i16;
                peer.pixel_y = py as i16;
                peer.row = r;
                peer.col = c;
            }
            peer.last_seen_ms = now_ms;
            match subtype {
                17 => peer.life = PeerLifeState::Trapped { since_ms: now_ms },
                1 | 18 | 21 => {
                    if matches!(peer.life, PeerLifeState::Trapped { .. }) {
                        peer.life = PeerLifeState::Alive;
                    }
                }
                19 | 20 => peer.life = PeerLifeState::Dead,
                _ => {}
            }
        }
    }

    /// Fresh map only: no live bombs or pending blasts.
    pub(super) fn has_safe_opening(&self) -> bool {
        let clear = vec![None; self.world.cells.len()];
        self.reachable_safe_tiles(&clear).keys().any(|&(r, c)| {
            self.verify_escape_after_bomb(0, r, c, self.stats.power)
                .is_some()
        })
    }

    /// Layer 1 Never-Self-Trap verification: simulate adding `(bomb_row, bomb_col, power)` to
    /// the full chain-detonation danger grid and verify via time-aware BFS that at least one
    /// completely safe (`danger == None`) tile is reachable before any blast arrives!
    /// Returns `Some(first_step_tile)` if safe, `None` if placing the bomb would self-trap.
    /// Build a continuous-time `safety::HazardModel` from the bot's current world view
    /// (solid cells, barbed-wire move barriers, active flames, pending own bomb, and
    /// chain-relaxed live bombs respecting `ray_barriers` / `ray_ports`).
    fn build_safety_hazard_model(
        &self,
        now_ms: u64,
        extra_bomb: Option<(u8, u8, u8, u64)>,
        chain_aware: bool,
    ) -> (super::safety::HazardModel, u64) {
        let mut model = super::safety::HazardModel::new(self.world.width, self.world.height);
        for r in 0..self.world.height {
            for c in 0..self.world.width {
                let idx = self.world.idx(r, c);
                if self.world.cells[idx] != CellKind::Empty || self.world.move_ports[idx] == 0 {
                    model.set_solid((r, c), true);
                }
            }
        }
        let mut max_end = now_ms;
        for (&cell, &expires_ms) in &self.active_flames {
            if expires_ms > now_ms {
                max_end = max_end.max(expires_ms);
                model.add_hazard(
                    cell,
                    super::safety::HazardInterval {
                        start_ms: now_ms,
                        end_ms: expires_ms,
                    },
                );
            }
        }
        let pending = self.active_pending_bomb(now_ms);
        for (origin, cells, power, rel_eta) in
            self.world
                .compute_bomb_rays_and_etas(now_ms, extra_bomb, pending, chain_aware)
        {
            let detonate_ms = now_ms.saturating_add(rel_eta);
            max_end = max_end.max(detonate_ms.saturating_add(FLAME_DAMAGE_WINDOW_MS));
            model.add_bomb_blast_cells(origin, &cells, power, detonate_ms);
        }
        (model, max_end)
    }

    fn compute_danger_grid_with_flames(
        &self,
        now_ms: u64,
        extra_bomb: Option<(u8, u8, u8, u64)>,
        chain_aware: bool,
    ) -> Vec<Option<u64>> {
        let len = usize::from(self.world.width) * usize::from(self.world.height);
        let mut danger = vec![None; len];
        let pending = self.active_pending_bomb(now_ms);
        for (_origin, cells, _power, eta) in
            self.world
                .compute_bomb_rays_and_etas(now_ms, extra_bomb, pending, chain_aware)
        {
            for (r, c) in cells {
                let idx = self.world.idx(r, c);
                danger[idx] = Some(danger[idx].map_or(eta, |cur: u64| cur.min(eta)));
            }
        }
        for (&(r, c), &expires_ms) in &self.active_flames {
            if expires_ms > now_ms && r < self.world.height && c < self.world.width {
                let idx = self.world.idx(r, c);
                danger[idx] = Some(0);
            }
        }
        danger
    }

    fn has_active_flame(&self, now_ms: u64, tile: Tile) -> bool {
        self.active_flames
            .get(&tile)
            .is_some_and(|&expires_ms| expires_ms > now_ms)
    }

    fn bomb_axes_at(&self, now_ms: u64, extra: Option<(u8, u8)>) -> (BTreeSet<u8>, BTreeSet<u8>) {
        let mut rows = BTreeSet::new();
        let mut cols = BTreeSet::new();
        for b in self.world.bombs.values() {
            rows.insert(b.row);
            cols.insert(b.col);
        }
        if let Some((pr, pc, _, _)) = self.active_pending_bomb(now_ms) {
            rows.insert(pr);
            cols.insert(pc);
        }
        if let Some((er, ec)) = extra {
            rows.insert(er);
            cols.insert(ec);
        }
        (rows, cols)
    }

    fn open_degree_avoiding(
        &self,
        now_ms: u64,
        row: u8,
        col: u8,
        extra_blocked_bomb: Option<(u8, u8)>,
    ) -> usize {
        [(-1i16, 0i16), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .filter(|(dr, dc)| {
                let nr = i16::from(row) + dr;
                let nc = i16::from(col) + dc;
                if !self.world.in_bounds(nr, nc) {
                    return false;
                }
                let (nr_u, nc_u) = (nr as u8, nc as u8);
                extra_blocked_bomb != Some((nr_u, nc_u))
                    && !self.has_bomb_or_pending_at(now_ms, nr_u, nc_u)
                    && self.world.can_step(row, col, nr_u, nc_u)
            })
            .count()
    }

    pub fn verify_escape_after_bomb(
        &self,
        now_ms: u64,
        bomb_row: u8,
        bomb_col: u8,
        power: u8,
    ) -> Option<(u8, u8)> {
        self.verify_escape_after_bomb_scored(now_ms, bomb_row, bomb_col, power)
            .map(|(step, _dest, _deg)| step)
    }

    fn verify_escape_after_bomb_scored(
        &self,
        now_ms: u64,
        bomb_row: u8,
        bomb_col: u8,
        power: u8,
    ) -> Option<EscapeChoice> {
        if self.world.disable_bombs
            || bomb_row >= self.world.height
            || bomb_col >= self.world.width
            || self.world.cell(bomb_row, bomb_col) != CellKind::Empty
            || self.has_bomb_or_pending_at(now_ms, bomb_row, bomb_col)
        {
            return None;
        }
        let danger = self.compute_danger_grid_with_flames(
            now_ms,
            Some((bomb_row, bomb_col, power, DEFAULT_BOMB_FUSE_MS)),
            true,
        );
        // Conservative placement margin: account for off-center pixel offset + tick/network slack.
        let margin_ms = 240u64
            .saturating_add(self.pixel_offset_ms())
            .saturating_add(120);
        self.find_safe_escape_scored(
            now_ms,
            &danger,
            (bomb_row, bomb_col),
            Some((bomb_row, bomb_col)),
            margin_ms,
        )
    }

    fn find_safe_escape_scored(
        &self,
        now_ms: u64,
        danger: &[Option<u64>],
        start: (u8, u8),
        extra_blocked_bomb: Option<(u8, u8)>,
        margin_ms: u64,
    ) -> Option<EscapeChoice> {
        let step_ms = self.ms_per_tile();
        let len = usize::from(self.world.width) * usize::from(self.world.height);
        let mut visited = vec![false; len];
        let mut queue: VecDeque<BfsQueueEntry> = VecDeque::new();
        visited[self.world.idx(start.0, start.1)] = true;
        queue.push_back((start, 0, None));

        let (bomb_rows, bomb_cols) = self.bomb_axes_at(now_ms, extra_blocked_bomb);
        let mut best_dist: Option<u32> = None;
        let mut best: Option<ScoredEscape> = None;

        while let Some(((r, c), dist, first_step)) = queue.pop_front() {
            if let Some(bd) = best_dist
                && dist > bd.saturating_add(2)
            {
                break;
            }
            let idx = self.world.idx(r, c);
            if danger[idx].is_none() {
                if best_dist.is_none() {
                    best_dist = Some(dist);
                }
                let exits = self.open_degree_avoiding(now_ms, r, c, extra_blocked_bomb);
                let off_axis = !bomb_rows.contains(&r) && !bomb_cols.contains(&c);
                let away_from_border =
                    r > 0 && c > 0 && r + 1 < self.world.height && c + 1 < self.world.width;
                let has_safe_item = self.world.items.values().any(|item| {
                    item.revealed
                        && !self.claimed_indices.contains(&item.index)
                        && (item.row, item.col) == (r, c)
                });
                let score = (exits as i32) * 32
                    + if off_axis { 42 } else { 0 }
                    + if away_from_border { 12 } else { 0 }
                    + if has_safe_item { 20 } else { 0 }
                    - (dist as i32) * 14;
                let step = first_step.unwrap_or(start);
                if best.is_none_or(|(bs, _, _, _)| score > bs) {
                    best = Some((score, step, (r, c), exits));
                }
                // Keep exploring through open safe tiles up to `best_dist + 2` for better exits.
            }
            for (dr, dc) in [(-1i16, 0i16), (1, 0), (0, -1), (0, 1)] {
                let nr = i16::from(r) + dr;
                let nc = i16::from(c) + dc;
                if !self.world.in_bounds(nr, nc) {
                    continue;
                }
                let nr_u = nr as u8;
                let nc_u = nc as u8;
                let nidx = self.world.idx(nr_u, nc_u);
                if visited[nidx] {
                    continue;
                }
                if self.world.cell(nr_u, nc_u) != CellKind::Empty
                    || self.has_bomb_or_pending_at(now_ms, nr_u, nc_u)
                    || extra_blocked_bomb == Some((nr_u, nc_u))
                    || self.has_active_flame(now_ms, (nr_u, nc_u))
                {
                    continue;
                }
                // Respect Camp08 barbed-wire move ports.
                let dir = match (dr, dc) {
                    (0, -1) => 0,
                    (-1, 0) => 1,
                    (0, 1) => 2,
                    _ => 3,
                };
                if (self.world.move_ports[idx] & (1u8 << dir)) == 0
                    || (self.world.move_ports[nidx] & (1u8 << (dir ^ 2))) == 0
                {
                    continue;
                }
                let next_dist = dist + 1;
                let leave_next_ms = u64::from(next_dist + 1) * step_ms + margin_ms;
                if let Some(eta) = danger[nidx]
                    && leave_next_ms >= eta
                {
                    continue;
                }
                visited[nidx] = true;
                let step = first_step.or(Some((nr_u, nc_u)));
                queue.push_back(((nr_u, nc_u), next_dist, step));
            }
        }
        best.map(|(_, step, dest, exits)| (step, dest, exits))
    }

    fn allow_move_safe(&self, now_ms: u64, target: Tile, profile: &DifficultyProfile) -> bool {
        if target == (self.row, self.col) {
            return true;
        }
        if self.has_active_flame(now_ms, target)
            || self.has_bomb_or_pending_at(now_ms, target.0, target.1)
        {
            return false;
        }
        let step_ms = self.ms_per_tile();
        let (model, max_end) =
            self.build_safety_hazard_model(now_ms, None, profile.chain_danger_awareness);
        let horizon = max_end.saturating_add(step_ms);
        super::safety::KinematicSafetyShield::allow_move(&model, target, now_ms, step_ms, horizon)
    }

    pub(super) fn can_safely_place_bomb_here(
        &self,
        now_ms: u64,
        profile: &DifficultyProfile,
    ) -> Option<(u8, u8)> {
        if !self.can_place_more_bombs_at(now_ms, profile) {
            return None;
        }
        let (escape_step, _dest, _exits) =
            self.verify_escape_after_bomb_scored(now_ms, self.row, self.col, self.stats.power)?;
        let (simulated, max_end) = self.build_safety_hazard_model(
            now_ms,
            Some((self.row, self.col, self.stats.power, DEFAULT_BOMB_FUSE_MS)),
            true,
        );
        let step_ms = self.ms_per_tile();
        let horizon = max_end.saturating_add(step_ms);
        if !super::safety::KinematicSafetyShield::allow_escape_on_model(
            &simulated,
            (self.row, self.col),
            now_ms,
            step_ms,
            horizon,
        ) {
            return None;
        }
        Some(escape_step)
    }

    /// Time-aware BFS over currently safe walkable tiles (`danger == None` or `eta` safely far).
    /// Returns `(distance_steps, first_step_tile)` for every reachable tile.
    fn reachable_safe_tiles(&self, danger: &[Option<u64>]) -> ReachableTiles {
        let step_ms = self.ms_per_tile();
        let margin_ms = 280u64;
        let mut out = BTreeMap::new();
        let mut queue = VecDeque::new();
        out.insert((self.row, self.col), (0, None));
        queue.push_back(((self.row, self.col), 0u32, None));

        while let Some(((r, c), dist, first_step)) = queue.pop_front() {
            for (dr, dc) in [(-1i16, 0i16), (1, 0), (0, -1), (0, 1)] {
                let nr = i16::from(r) + dr;
                let nc = i16::from(c) + dc;
                if !self.world.in_bounds(nr, nc) {
                    continue;
                }
                let tile = (nr as u8, nc as u8);
                if out.contains_key(&tile) || !self.world.can_step(r, c, tile.0, tile.1) {
                    continue;
                }
                let next_dist = dist + 1;
                let arrival_leave_ms = u64::from(next_dist + 1) * step_ms + margin_ms;
                if let Some(eta) = danger[self.world.idx(tile.0, tile.1)] {
                    // Do not traverse tiles that will explode within 1300ms or before we pass.
                    if eta <= 1300 || arrival_leave_ms >= eta {
                        continue;
                    }
                }
                let step = first_step.or(Some(tile));
                out.insert(tile, (next_dist, step));
                queue.push_back((tile, next_dist, step));
            }
        }
        out
    }

    fn item_desirability(&self, kind: u16) -> i32 {
        match kind {
            145 if !self.has_needle => 210,
            5 if self.stats.power < self.stats.max_power => 190,
            151 if self.shield_charges < 2 => 165,
            2 if self.stats.speed < self.stats.max_speed => 150,
            0 if self.stats.capacity < self.stats.max_capacity => 135,
            1 if self.stats.power < self.stats.max_power => 130,
            3 | 4 => 90,
            40..=66 | 331 => 115,
            67..=72 | 77 => 55,
            _ => 25,
        }
    }

    fn adjacent_soft_boxes(&self, row: u8, col: u8) -> i32 {
        let (_, hit_boxes) = self.world.blast_footprint(row, col, self.stats.power);
        hit_boxes.len() as i32
    }

    fn open_degree(&self, row: u8, col: u8) -> usize {
        [(-1i16, 0i16), (1, 0), (0, -1), (0, 1)]
            .into_iter()
            .filter(|(dr, dc)| {
                let nr = i16::from(row) + dr;
                let nc = i16::from(col) + dc;
                self.world.in_bounds(nr, nc) && self.world.is_walkable(nr as u8, nc as u8)
            })
            .count()
    }

    fn predicted_enemy_tile(&self, peer: &PeerStatus, profile: &DifficultyProfile) -> (u8, u8) {
        if !profile.corridor_trapping {
            return (peer.row, peer.col);
        }
        if let Some((pr, pc)) = peer.prev_tile {
            let dr = (i16::from(peer.row) - i16::from(pr)).clamp(-1, 1);
            let dc = (i16::from(peer.col) - i16::from(pc)).clamp(-1, 1);
            let nr = i16::from(peer.row) + dr;
            let nc = i16::from(peer.col) + dc;
            if self.world.in_bounds(nr, nc) && self.world.is_walkable(nr as u8, nc as u8) {
                return (nr as u8, nc as u8);
            }
        }
        (peer.row, peer.col)
    }

    fn is_teammate(&self, peer: &PeerStatus) -> bool {
        peer.slot != self.slot && peer.team == self.team
    }

    fn is_enemy(&self, peer: &PeerStatus) -> bool {
        peer.slot != self.slot && peer.team != self.team
    }

    fn bodies_contact(&self, peer: &PeerStatus) -> bool {
        let dx = (self.pixel_x - peer.pixel_x).abs();
        let dy = (self.pixel_y - peer.pixel_y).abs();
        if dx >= CONTACT_BODY_SIZE_PX || dy >= CONTACT_BODY_SIZE_PX {
            return false;
        }
        let overlap_w = i32::from(CONTACT_BODY_SIZE_PX - dx);
        let overlap_h = i32::from(CONTACT_BODY_SIZE_PX - dy);
        overlap_w * overlap_h >= CONTACT_MIN_AREA_PX
    }

    fn can_place_more_bombs_at(&self, now_ms: u64, profile: &DifficultyProfile) -> bool {
        if self.world.disable_bombs || self.has_bomb_or_pending_at(now_ms, self.row, self.col) {
            return false;
        }
        let max_allowed = self.stats.capacity.min(profile.max_simultaneous_bombs);
        let active = self.active_own_bombs_at(now_ms);
        if active >= max_allowed {
            return false;
        }
        if active > 0 && !profile.multi_bomb_pressure {
            return false;
        }
        true
    }

    /// Run one tactical AI tick (`decide` + immediate tile actions) at `now_ms`.
    pub fn poll_actions(&mut self, now_ms: u64) -> Vec<BotAction> {
        let mut actions = Vec::new();
        if now_ms < self.start_freeze_until_ms {
            return actions;
        }
        if now_ms < self.release_lock_until_ms {
            return actions;
        }

        if let Some(action) = self.apply_flame_damage(now_ms) {
            return vec![action];
        }
        let profile = self.difficulty.profile();

        match self.life {
            BotLifeState::Dead => return actions,
            BotLifeState::Trapped {
                trapped_at_ms,
                needle_pop_at_ms,
                deadline_ms,
            } => {
                // 1. Living teammate touch-rescue by body overlap.
                if self.rescue_supported
                    && now_ms >= trapped_at_ms.saturating_add(MIN_TRAP_BEFORE_ENEMY_POP_MS)
                {
                    let rescuer = self
                        .world
                        .peers
                        .values()
                        .find(|p| {
                            self.is_teammate(p)
                                && p.life == PeerLifeState::Alive
                                && self.bodies_contact(p)
                        })
                        .map(|p| p.slot);
                    if let Some(rescuer_slot) = rescuer {
                        self.life = BotLifeState::Alive;
                        self.release_lock_until_ms = now_ms.saturating_add(RELEASE_ANIM_LOCK_MS);
                        actions.push(BotAction::SendRescue18 {
                            rescuer_slot,
                            pixel_x: self.pixel_x.max(0) as u16,
                            pixel_y: self.pixel_y.max(0) as u16,
                        });
                        return actions;
                    }
                }
                // 2. Living enemy touch pop-kill by body overlap (after brief bubble animation)!
                let enemy_pop = now_ms
                    >= trapped_at_ms.saturating_add(MIN_TRAP_BEFORE_ENEMY_POP_MS)
                    && self.world.peers.values().any(|p| {
                        self.is_enemy(p) && p.life == PeerLifeState::Alive && self.bodies_contact(p)
                    });
                if enemy_pop || now_ms >= deadline_ms {
                    self.life = BotLifeState::Dead;
                    self.moving = false;
                    self.target_tile = None;
                    let drops = self.plan_death_drops();
                    actions.push(BotAction::SendDeath19 {
                        pixel_x: self.pixel_x.max(0) as u16,
                        pixel_y: self.pixel_y.max(0) as u16,
                        drops,
                    });
                    return actions;
                }
                // 3. Active Needle self-rescue after human-like reaction delay!
                if self.has_needle
                    && self.needle_supported
                    && profile.use_active_items
                    && now_ms >= needle_pop_at_ms
                {
                    self.has_needle = false;
                    self.life = BotLifeState::Alive;
                    self.invulnerable_until_ms = now_ms.saturating_add(RESCUE_INVULN_MS);
                    self.release_lock_until_ms = now_ms.saturating_add(RELEASE_ANIM_LOCK_MS);
                    actions.push(BotAction::SendNeedleEscape {
                        pixel_x: self.pixel_x.max(0) as u16,
                        pixel_y: self.pixel_y.max(0) as u16,
                    });
                    return actions;
                }
                return actions;
            }
            BotLifeState::Alive => {}
        }

        // Immediate item pickup check when standing on a revealed item tile!
        let pickup = self
            .world
            .items
            .values()
            .find(|item| {
                item.revealed
                    && item.row == self.row
                    && item.col == self.col
                    && !self.claimed_indices.contains(&item.index)
            })
            .copied();
        if let Some(item) = pickup {
            self.claimed_indices.insert(item.index);
            actions.push(BotAction::ClaimItem124 {
                index: item.index,
                row: item.row,
                col: item.col,
                kind: item.kind,
            });
        }

        if let Some((_, _, _, _, exp)) = self.pending_own_bomb
            && now_ms >= exp
        {
            self.pending_own_bomb = None;
        }
        let danger =
            self.compute_danger_grid_with_flames(now_ms, None, profile.chain_danger_awareness);
        let current_danger = danger[self.world.idx(self.row, self.col)];

        // Priority #0: Immediate Danger Escape routed through `bot_ai::safety::choose_active_item`!
        if let Some(eta) = current_danger {
            let escape_step = self
                .find_safe_escape_scored(now_ms, &danger, (self.row, self.col), None, 160)
                .map(|(step, _, _)| step);
            let choice = super::safety::choose_active_item(super::safety::ActiveItemContext {
                trapped: false,
                release_locked: false,
                spring_airborne: false,
                incoming_threat_soon: true,
                has_escape_path: escape_step.is_some(),
                bomb_eta_ms: Some(eta),
                has_shield: self.shield_charges > 0
                    && self.shield_supported
                    && profile.use_active_items,
                shield_active: now_ms < self.shield_active_until_ms,
                ..Default::default()
            });
            match choice {
                super::safety::TacticalActiveChoice::EscapeDanger => {
                    if let Some(step) = escape_step
                        && step != (self.row, self.col)
                    {
                        self.set_move_target(step);
                    }
                }
                super::safety::TacticalActiveChoice::UseShield => {
                    self.shield_charges -= 1;
                    self.shield_active_until_ms = now_ms + 1500;
                    actions.push(BotAction::UseShield127 {
                        pixel_x: self.pixel_x.max(0) as u16,
                        pixel_y: self.pixel_y.max(0) as u16,
                    });
                }
                _ => {}
            }
            return actions;
        }

        // Immediate target-tile hazard guard: cancel and replan right away (bypassing
        // `decision_tick_ms` and `hesitation_pct`) if our next tile turned lethal or burning.
        let mut replan_urgent = false;
        if let Some((tr, tc)) = self.target_tile
            && (tr, tc) != (self.row, self.col)
        {
            let target_eta = danger[self.world.idx(tr, tc)];
            let unsafe_eta = target_eta
                .is_some_and(|eta| eta <= 1_300 || self.ms_per_tile().saturating_add(160) >= eta);
            if self.has_active_flame(now_ms, (tr, tc))
                || self.has_bomb_or_pending_at(now_ms, tr, tc)
                || unsafe_eta
                || !self.allow_move_safe(now_ms, (tr, tc), &profile)
            {
                self.target_tile = None;
                self.moving = false;
                replan_urgent = true;
            }
        }

        // Respect difficulty decision_tick_ms cadence when safe and no urgent replan.
        if !replan_urgent
            && let Some(last_ms) = self.last_decision_ms
            && now_ms.saturating_sub(last_ms) < profile.decision_tick_ms
        {
            return actions;
        }
        self.last_decision_ms = Some(now_ms);

        // Layer 4 Humanization: occasional idle hesitation beat on lower difficulties
        // (never hesitate right after dodging an urgent hazard!).
        if !replan_urgent
            && profile.hesitation_pct > 0
            && (self.next_rand() % 100) < u64::from(profile.hesitation_pct)
        {
            self.target_tile = None;
            self.moving = false;
            return actions;
        }

        let reachable = self.reachable_safe_tiles(&danger);

        // Priority #1 (Layer 3): Teammate Bubble Rescue!
        let trapped_teammate = self
            .world
            .peers
            .values()
            .filter(|p| self.is_teammate(p) && matches!(p.life, PeerLifeState::Trapped { .. }))
            .filter_map(|p| reachable.get(&(p.row, p.col)).map(|&(d, step)| (d, step)))
            .min_by_key(|&(d, _)| d);
        if let Some((_, Some(step))) = trapped_teammate {
            self.set_move_target(step);
            return actions;
        }

        // Priority #2 (Layer 3): Enemy Bubble Pop!
        let max_pop_dist = match self.difficulty {
            BotDifficulty::Easy => 5,
            BotDifficulty::Normal => 10,
            BotDifficulty::Hard | BotDifficulty::Pro => 32,
        };
        let trapped_enemy = self
            .world
            .peers
            .values()
            .filter(|p| self.is_enemy(p) && matches!(p.life, PeerLifeState::Trapped { .. }))
            .filter_map(|p| reachable.get(&(p.row, p.col)).map(|&(d, step)| (d, step)))
            .filter(|&(d, _)| d <= max_pop_dist)
            .min_by_key(|&(d, _)| d);
        if let Some((_, Some(step))) = trapped_enemy {
            self.set_move_target(step);
            return actions;
        }

        // Priority #3 (Layer 2): Revealed Floor Item Pickup!
        let best_item = self
            .world
            .items
            .values()
            .filter(|item| item.revealed && !self.claimed_indices.contains(&item.index))
            .filter_map(|item| {
                let &(dist, step) = reachable.get(&(item.row, item.col))?;
                let score = self.item_desirability(item.kind) - (dist as i32) * 14;
                (score > 0).then_some((score, step))
            })
            .max_by_key(|&(score, _)| score);
        if let Some((score, Some(step))) = best_item
            && score >= 45
        {
            self.set_move_target(step);
            return actions;
        }

        // Once every opposing peer in a PvP round is eliminated (`PeerLifeState::Dead`),
        // stop placing new bombs so `room.bombs.pending()` drains and `four_results::outcome`'s
        // 8-second post-blast victory settlement timer completes cleanly without being reset.
        let had_enemy_peers = self.world.peers.values().any(|p| self.is_enemy(p));
        let all_enemies_eliminated = had_enemy_peers
            && self
                .world
                .peers
                .values()
                .all(|p| !self.is_enemy(p) || p.life == PeerLifeState::Dead);
        if all_enemies_eliminated {
            self.target_tile = None;
            self.moving = false;
            return actions;
        }

        // Priority #4 (Layer 3): Combat / Corridor Cut-Off Bombing at Current Tile!
        if self.can_place_more_bombs_at(now_ms, &profile) {
            let (blast_cells, hit_boxes) =
                self.world
                    .blast_footprint(self.row, self.col, self.stats.power);
            let hits_enemy = self.world.peers.values().any(|p| {
                if !self.is_enemy(p) || p.life != PeerLifeState::Alive {
                    return false;
                }
                let pred = self.predicted_enemy_tile(p, &profile);
                if blast_cells.contains(&(p.row, p.col)) {
                    return true;
                }
                if profile.corridor_trapping && blast_cells.contains(&pred) {
                    return self.open_degree(pred.0, pred.1) <= 2
                        || self.difficulty == BotDifficulty::Pro;
                }
                false
            });
            let farms_good_cluster = !hit_boxes.is_empty()
                && (hit_boxes.len() >= 2
                    || !self.world.peers.values().any(|p| {
                        self.is_enemy(p)
                            && p.life == PeerLifeState::Alive
                            && reachable.contains_key(&(p.row, p.col))
                    }));

            if (hits_enemy || farms_good_cluster)
                && let Some(escape_step) = self.can_safely_place_bomb_here(now_ms, &profile)
            {
                self.record_pending_bomb(now_ms, self.row, self.col, self.stats.power);
                actions.push(BotAction::PlaceBomb118 {
                    row: self.row,
                    col: self.col,
                    power: self.stats.power,
                });
                if escape_step != (self.row, self.col) {
                    self.set_move_target(escape_step);
                }
                return actions;
            }
        }

        // Priority #5 (Layer 2 + Layer 3): Navigate to Best Tactical Attack or Box-Farming Tile!
        let living_enemies: Vec<PeerStatus> = self
            .world
            .peers
            .values()
            .copied()
            .filter(|p| self.is_enemy(p) && p.life == PeerLifeState::Alive)
            .collect();

        let mut best_goal: Option<TacticalGoal> = None;
        for (&(tr, tc), &(dist, first_step)) in &reachable {
            if danger[self.world.idx(tr, tc)].is_some() {
                continue;
            }
            let boxes = self.adjacent_soft_boxes(tr, tc);
            let mut score = boxes * 42 - (dist as i32) * 9;
            let mut threatens_enemy = false;
            for enemy in &living_enemies {
                let pred = self.predicted_enemy_tile(enemy, &profile);
                let manhattan = (i32::from(tr) - i32::from(pred.0)).abs()
                    + (i32::from(tc) - i32::from(pred.1)).abs();
                if manhattan <= i32::from(self.stats.power)
                    && (tr == pred.0 || tc == pred.1)
                    && manhattan > 0
                {
                    threatens_enemy = true;
                    score += 75;
                    if profile.corridor_trapping && self.open_degree(pred.0, pred.1) <= 2 {
                        score += 65;
                    }
                    if profile.corridor_trapping && self.open_degree(tr, tc) >= 2 {
                        score += 18;
                    }
                } else {
                    score += (24 - manhattan).max(0) * 3;
                }
            }
            if boxes == 0 && !threatens_enemy {
                continue;
            }
            if score > 0 && (boxes > 0 || !living_enemies.is_empty()) {
                // In a short corridor the highest scoring box cluster may leave no
                // escape or trap us inside a 1-exit pocket. Check escape quality!
                let mut adjusted = score;
                if boxes > 0 {
                    let Some((_, _, escape_exits)) =
                        self.verify_escape_after_bomb_scored(now_ms, tr, tc, self.stats.power)
                    else {
                        continue;
                    };
                    if escape_exits <= 1 {
                        adjusted = (adjusted - 55).max(1);
                    }
                }
                if adjusted > 0 && best_goal.is_none_or(|(best_s, _, _)| adjusted > best_s) {
                    best_goal = Some((adjusted, (tr, tc), first_step));
                }
            }
        }

        // On open ground the travel penalty can outweigh every distant attack tile.
        // Pursue instead of standing still only when there is nothing here to farm.
        if best_goal.is_none_or(|(_, _, step)| step.is_none())
            && self.adjacent_soft_boxes(self.row, self.col) == 0
            && let Some(&(distance, Some(step))) = living_enemies
                .iter()
                .filter_map(|p| {
                    let path = reachable.get(&(p.row, p.col))?;
                    danger[self.world.idx(p.row, p.col)]
                        .is_none()
                        .then_some(path)
                })
                .min_by_key(|(distance, _)| *distance)
            && distance > 1
            && self.allow_move_safe(now_ms, step, &profile)
        {
            self.set_move_target(step);
            return actions;
        }

        if let Some((_, goal_tile, step)) = best_goal {
            if goal_tile == (self.row, self.col) {
                if self.adjacent_soft_boxes(self.row, self.col) > 0
                    && let Some(escape_step) = self.can_safely_place_bomb_here(now_ms, &profile)
                {
                    self.record_pending_bomb(now_ms, self.row, self.col, self.stats.power);
                    actions.push(BotAction::PlaceBomb118 {
                        row: self.row,
                        col: self.col,
                        power: self.stats.power,
                    });
                    if escape_step != (self.row, self.col) {
                        self.set_move_target(escape_step);
                    }
                }
            } else if let Some(next_tile) = step
                && self.allow_move_safe(now_ms, next_tile, &profile)
            {
                self.set_move_target(next_tile);
            }
        } else {
            self.target_tile = None;
            self.moving = false;
        }

        actions
    }

    fn set_move_target(&mut self, next_tile: (u8, u8)) {
        if next_tile == (self.row, self.col) {
            self.target_tile = None;
            self.moving = false;
            return;
        }
        let dr = i16::from(next_tile.0) - i16::from(self.row);
        let dc = i16::from(next_tile.1) - i16::from(self.col);
        if let Some(facing) = Facing::from_delta(dr, dc) {
            self.facing = facing;
        }
        self.target_tile = Some(next_tile);
        self.moving = true;
    }

    /// Advance smooth pixel-by-pixel interpolation and emit an exact 17-byte UDP datagram
    /// at most once per `80ms` (`12.5 pkt/s`, strictly inside `CP377 <= 27 pkt/s`).
    pub fn step_udp_movement(
        &mut self,
        now_ms: u64,
        round_key: u32,
        bot_profile_id: u32,
    ) -> Option<[u8; UDP_MOVE_FRAME_LEN]> {
        if matches!(self.life, BotLifeState::Dead | BotLifeState::Trapped { .. }) {
            // While trapped in a bubble, never emit idle/walk UDP frames (0x0c..0x17);
            // they clobber CA.exe's Bomb/Bubble lock-in animation on peers.
            self.last_move_step_ms = Some(now_ms);
            return None;
        }
        if now_ms > 0 && now_ms < self.start_freeze_until_ms {
            self.last_move_step_ms = Some(now_ms);
            return None;
        }
        if now_ms < self.release_lock_until_ms {
            self.last_move_step_ms = Some(now_ms);
            return None;
        }
        let dt_ms = self
            .last_move_step_ms
            .map_or(80, |prev| now_ms.saturating_sub(prev).min(160));
        self.last_move_step_ms = Some(now_ms);

        if let Some((tr, tc)) = self.target_tile {
            let entering_new_flame =
                (tr, tc) != (self.row, self.col) && self.has_active_flame(now_ms, (tr, tc));
            // The tactical planner normally refreshes every 90..360 ms, while movement
            // frames are emitted every 80 ms.  A bomb can therefore become dangerous
            // between two planner ticks.  Re-run the continuous-time safety shield here
            // before advancing even one pixel; this closes the race where a bot walks
            // into a water ray during that small gap.
            let target_safe = (tr, tc) == (self.row, self.col)
                || self.allow_move_safe(now_ms, (tr, tc), &self.difficulty.profile());
            if entering_new_flame
                || !target_safe
                || (!self.world.is_walkable(tr, tc) && (tr, tc) != (self.row, self.col))
            {
                // Snap back to current tile center if an obstacle/bomb/flame appeared ahead.
                let (cx, cy) = tile_center_pixels(self.row, self.col);
                self.pixel_x = cx;
                self.pixel_y = cy;
                self.target_tile = None;
                self.moving = false;
            } else {
                let (tx, ty) = tile_center_pixels(tr, tc);
                let step_px =
                    ((u64::from(self.walk_speed_px_per_sec()) * dt_ms) / 1000).max(1) as i16;
                let dx = tx - self.pixel_x;
                let dy = ty - self.pixel_y;
                if let Some(facing) = Facing::from_delta(dy.signum(), dx.signum()) {
                    self.facing = facing;
                }
                // Move strictly orthogonally (align perpendicular axis first so we never clip walls).
                let mut rem = step_px;
                if dx != 0 && dy != 0 {
                    if matches!(self.facing, Facing::Left | Facing::Right) {
                        let take = dy.abs().min(rem);
                        self.pixel_y += dy.signum() * take;
                        rem -= take;
                    } else {
                        let take = dx.abs().min(rem);
                        self.pixel_x += dx.signum() * take;
                        rem -= take;
                    }
                }
                if rem > 0 {
                    let dx2 = tx - self.pixel_x;
                    let dy2 = ty - self.pixel_y;
                    if dx2 != 0 {
                        self.pixel_x += dx2.signum() * dx2.abs().min(rem);
                    } else if dy2 != 0 {
                        self.pixel_y += dy2.signum() * dy2.abs().min(rem);
                    }
                }
                let (nr, nc) = pixels_to_tile(
                    self.pixel_x,
                    self.pixel_y,
                    self.world.width,
                    self.world.height,
                );
                self.row = nr;
                self.col = nc;
                if self.pixel_x == tx && self.pixel_y == ty {
                    self.row = tr;
                    self.col = tc;
                    self.target_tile = None;
                    self.moving = false;
                } else {
                    self.moving = true;
                }
            }
        } else {
            self.moving = false;
        }

        let min_interval_ms = UDP_MOVE_INTERVAL.as_millis() as u64;
        if let Some(last_emit) = self.last_udp_emit_ms
            && now_ms.saturating_sub(last_emit) < min_interval_ms
        {
            return None;
        }
        let anim = self.facing.anim_state(self.moving);
        let cur_state = (self.pixel_x, self.pixel_y, anim);
        let keepalive_due = self
            .last_udp_emit_ms
            .is_none_or(|last| now_ms.saturating_sub(last) >= 800);
        if !self.moving && self.last_emitted_state == Some(cur_state) && !keepalive_due {
            return None;
        }

        self.last_udp_emit_ms = Some(now_ms);
        self.last_emitted_state = Some(cur_state);
        self.udp_tick = self.udp_tick.wrapping_add(1);
        Some(encode_udp_movement(
            self.slot,
            round_key,
            bot_profile_id,
            self.moving,
            self.pixel_x,
            self.pixel_y,
            self.facing,
            self.udp_tick,
        ))
    }
}
