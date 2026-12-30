//! Bounded fixture allocator. CP028/037/044/171/174/188–189 reference policies.
//! No general KR authority, chain, terrain, life, inventory, or result semantics.
use crate::room::{Membership, wire_key};
use kr_wire::{Width, read_uint};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    sync::Arc,
    time::{Duration, Instant},
};

/// BnbEmu's deterministic equivalent of the KR fuse: 2.6 s. The original
/// FxServer nominal value is 2.8 s, but its 400 ms loop makes the observed
/// average about 2.6 s.
pub(crate) const DEFAULT_BOMB_FUSE_MS: u64 = 2_600;
/// Maximum delay accepted for C2S 108 dart/object-hit reports.
pub(crate) const DART_DETONATION_MAX_DELAY_MS: u16 = 500;
/// Minimum launched-bomb activation delay from BnbEmu.
pub(crate) const LAUNCHED_BOMB_ACTIVATION_DELAY_MS: u64 = 600;
/// Fuse after a moving bomb reaches its landing cell.
pub(crate) const DEFAULT_LANDING_FUSE_MS: u64 = 2_000;
/// Bomb kick/tank-shot start queue delay (`source=emu_choice`, `status=candidate`, 3 frames * 30 ms).
#[allow(dead_code)]
pub(crate) const BOMB_KICK_DELAY_MS: u64 = 90;
/// Pushable-box hold threshold before starting a push (`source=emu_choice`, `status=candidate`).
#[allow(dead_code)]
pub(crate) const BOX_PUSH_HOLD_MS: u64 = 180;
/// Point-blank kick against a pin pillar delay (`source=emu_choice`, `status=candidate`).
#[allow(dead_code)]
pub(crate) const PIN_PILLAR_POINT_BLANK_KICK_MS: u64 = 300;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Request {
    key: u32,
    owner: u8,
    serial: u32,
    row: u8,
    column: u8,
    power: u8,
    remote: bool,
    flags: u8,
    extra: Option<(u8, u8, u8, u32)>,
}
impl Request {
    pub(crate) fn cell(&self) -> (u16, u16) {
        (u16::from(self.row), u16::from(self.column))
    }
    pub(crate) fn owner_slot(&self) -> u8 {
        self.owner
    }
    pub fn power(&self) -> u8 {
        self.power
    }
    pub(crate) fn remote(&self) -> bool {
        self.remote
    }
    /// Parses C2S 118 (`0xE2DF80`):
    /// - 22 bytes when `(flags & 0x03) == 0` (`flags == 0` normal, `flags == 4` RemoteBomb when `allow_remote`).
    /// - 31 bytes when `(flags & 0x03) != 0` (`0xE2C1F0`, e.g. Shark/special bomb `flags=1|2`),
    ///   carrying `extra_a: u8, extra_b: u8, extra_c: u8, extra_u16: u16, extra_d: u32`.
    pub fn parse_with_remote(body: &[u8], allow_remote: bool) -> io::Result<Self> {
        let widths = [
            Width::U32,
            Width::U8,
            Width::U8,
            Width::U32,
            Width::U8,
            Width::U8,
            Width::U8,
            Width::U8,
            Width::U8,
            Width::U8,
            Width::U8,
            Width::U32,
            Width::U8,
        ];
        let lens = [4, 1, 1, 4, 1, 1, 1, 1, 1, 1, 1, 4, 1];
        if !matches!(body.len(), 22 | 31) {
            return Err(io::Error::other("bomb118 size"));
        }
        let mut at = 0;
        let mut v = Vec::new();
        for (w, n) in widths.into_iter().zip(lens) {
            v.push(read_uint(&body[at..at + n], w).map_err(io::Error::other)?);
            at += n;
        }
        let flags = v[12] as u8;
        let has_extra = (flags & 0x03) != 0;
        if (flags & !0x07) != 0 || has_extra != (body.len() == 31) {
            return Err(io::Error::other("unsupported basic bomb118 variant"));
        }
        let remote = (flags & 0x04) != 0;
        if (remote || has_extra) && !allow_remote {
            return Err(io::Error::other("unsupported basic bomb118 variant"));
        }
        let valid_kind = v[6] == 1 || (remote && v[6] == 2);
        if [v[1], v[7], v[8], v[9], v[11]] != [0, 0, 0, 0, 1] || !valid_kind {
            return Err(io::Error::other("unsupported basic bomb118 variant"));
        }
        let extra = if has_extra {
            let extra_a = read_uint(&body[22..23], Width::U8).map_err(io::Error::other)? as u8;
            let extra_b = read_uint(&body[23..24], Width::U8).map_err(io::Error::other)? as u8;
            let extra_c = read_uint(&body[24..25], Width::U8).map_err(io::Error::other)? as u8;
            // body[25..27] is client-only u16 (record+0x2c), not forwarded by S->C 159 (0xE5E8F0).
            let _extra_u16 = read_uint(&body[25..27], Width::U16).map_err(io::Error::other)?;
            let extra_d = read_uint(&body[27..31], Width::U32).map_err(io::Error::other)? as u32;
            Some((extra_a, extra_b, extra_c, extra_d))
        } else {
            None
        };
        Ok(Self {
            key: v[0] as u32,
            owner: v[2] as u8,
            serial: v[3] as u32,
            row: v[4] as u8,
            column: v[5] as u8,
            power: v[10] as u8,
            remote,
            flags,
            extra,
        })
    }
    pub fn terrain_bomb(&self, id: u16) -> crate::terrain::Bomb {
        crate::terrain::Bomb {
            id,
            owner: self.owner,
            row: self.row,
            column: self.column,
            power: self.power,
        }
    }
    pub(crate) fn cancel160(&self) -> io::Result<Vec<u8>> {
        kr_wire::kr00967::cancel_bomb160(self.owner, self.serial)
    }
    pub fn spawn159(&self, id: u16) -> io::Result<Vec<u8>> {
        kr_wire::kr00967::spawn159_with_extra(
            self.owner,
            self.serial,
            self.row,
            self.column,
            self.power,
            id,
            self.flags,
            self.extra,
        )
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Ticket {
    scope: Arc<()>,
    pub round: u64,
    allocation: u64,
    pub id: u16,
    pub owner: Membership,
    revision: u32,
}
#[derive(Clone, Copy)]
pub(crate) struct Limits {
    pub capacity: usize,
    pub maximum_power: u8,
}
#[derive(Clone, Debug)]
struct Active {
    ticket: Ticket,
    request: Request,
    pending: BTreeSet<Membership>,
    deadline: Instant,
    motion: Option<kr_wire::kr00967::BombMotion162>,
    preparing: BTreeSet<Membership>,
    detonated: bool,
}
/// Bounded straight corridor for a previously validated axial action.
/// Source/target are included until every retirement receipt completes.
pub(crate) fn motion_cells(m: kr_wire::kr00967::BombMotion162) -> Vec<(u8, u8)> {
    if m.source_row == m.target_row {
        (m.source_column.min(m.target_column)..=m.source_column.max(m.target_column))
            .map(|column| (m.source_row, column))
            .collect()
    } else if m.source_column == m.target_column {
        (m.source_row.min(m.target_row)..=m.source_row.max(m.target_row))
            .map(|row| (row, m.source_column))
            .collect()
    } else {
        Vec::new()
    }
}
impl Active {
    fn reserves(&self, cell: (u8, u8)) -> bool {
        (self.request.row, self.request.column) == cell
            || self.motion.is_some_and(|m| {
                (matches!(m.selector, 0 | 2) && m.source_row == cell.0)
                    || (matches!(m.selector, 1 | 3) && m.source_column == cell.1)
                    || (m.selector >= 4 && motion_cells(m).contains(&cell))
            })
    }
}
#[derive(Clone, Debug)]
pub(crate) struct Ledger {
    scope: Arc<()>,
    generation: Option<u64>,
    grid: (u8, u8),
    next_wire: u32,
    next_allocation: u64,
    active: BTreeMap<u16, Active>,
    serials: BTreeMap<(Membership, u32), (Request, Option<u16>)>,
    fuse_ms: u64,
}
impl Default for Ledger {
    fn default() -> Self {
        Self {
            scope: Arc::new(()),
            generation: None,
            grid: crate::terrain::STANDARD_SIZE,
            next_wire: 1,
            next_allocation: 0,
            active: BTreeMap::new(),
            serials: BTreeMap::new(),
            fuse_ms: DEFAULT_BOMB_FUSE_MS,
        }
    }
}
pub(crate) enum Placement {
    Allocated(Ticket),
    Cancelled,
}
pub(crate) struct Admission {
    pub limits: Limits,
    pub cancel_on_map: bool,
    pub captain_team_eliminated: bool,
    pub solo: bool,
}
impl Ledger {
    pub fn begin(&mut self, round: u64) {
        self.generation = Some(round);
        self.grid = crate::terrain::STANDARD_SIZE;
        self.active.clear();
        self.serials.clear();
    }
    pub(crate) fn set_grid(&mut self, grid: (u8, u8)) {
        self.grid = grid;
    }
    pub(crate) fn set_fuse_ms(&mut self, fuse_ms: u64) {
        self.fuse_ms = fuse_ms.max(500);
    }
    /// Allocates the next non-reused bomb wire ID for an active script sprinkler spawn
    /// without touching player bomb capacity or client placement serials.
    pub(crate) fn allocate_script_id(&mut self, round: u64) -> io::Result<u16> {
        if self.generation != Some(round) {
            return Err(io::Error::other("inactive round script bomb allocation"));
        }
        let id = u16::try_from(self.next_wire)
            .map_err(|_| io::Error::other("diagnostic bomb ID space exhausted"))?;
        if id == 0 {
            return Err(io::Error::other("diagnostic bomb ID zero"));
        }
        self.next_wire += 1;
        Ok(id)
    }
    pub fn finish(&mut self) {
        self.generation = None;
        self.active.clear();
        self.serials.clear();
    }
    pub(crate) fn forget_recipient(&mut self, key: Membership) -> Vec<Ticket> {
        let mut completed = Vec::new();
        for active in self.active.values_mut() {
            active.pending.remove(&key);
            if active.pending.is_empty() {
                completed.push(active.ticket.clone());
            }
        }
        self.active.retain(|_, active| !active.pending.is_empty());
        completed
    }
    /// Operates on the candidate room clone; reserve ALL spawn+deadline queues
    /// before publishing this allocation/serial/reservation to the real owner.
    #[cfg(test)]
    pub fn place(
        &mut self,
        round: u64,
        owner: Membership,
        slot: u8,
        request: &Request,
        roster: &[Membership],
        capacity: usize,
    ) -> io::Result<std::result::Result<Ticket, &'static str>> {
        self.place_measured(
            round,
            owner,
            slot,
            request,
            roster,
            Limits {
                capacity,
                maximum_power: 2,
            },
        )
    }
    #[cfg(test)]
    pub(crate) fn place_measured(
        &mut self,
        round: u64,
        owner: Membership,
        slot: u8,
        request: &Request,
        roster: &[Membership],
        limits: Limits,
    ) -> io::Result<std::result::Result<Ticket, &'static str>> {
        match self.admit(
            round,
            owner,
            slot,
            request,
            roster,
            Admission {
                limits,
                cancel_on_map: false,
                captain_team_eliminated: false,
                solo: false,
            },
        )? {
            Ok(Placement::Allocated(ticket)) => Ok(Ok(ticket)),
            Ok(Placement::Cancelled) => {
                Err(io::Error::other("unexpected ordinary bomb cancellation"))
            }
            Err(reason) => Ok(Err(reason)),
        }
    }
    /// Runs on the candidate room clone. Cancelled requests consume their
    /// serial but allocate no wire ID, quota, recipient set, or deadline.
    pub(crate) fn admit(
        &mut self,
        round: u64,
        owner: Membership,
        slot: u8,
        request: &Request,
        roster: &[Membership],
        admission: Admission,
    ) -> io::Result<std::result::Result<Placement, &'static str>> {
        let limits = admission.limits;
        if !(1..=10).contains(&limits.capacity) || !(1..=10).contains(&limits.maximum_power) {
            return Err(io::Error::other("unsupported measured bomb limits"));
        }
        let reject = if self.generation != Some(round) {
            Some("inactive_round")
        } else if request.key != wire_key(round)? {
            Some("round_key_mismatch")
        } else if request.owner != slot || !roster.contains(&owner) {
            Some("owner_mismatch")
        } else if request.row >= self.grid.1
            || request.column >= self.grid.0
            || !(1..=limits.maximum_power).contains(&request.power)
        {
            Some("unsupported_cell_or_power")
        } else if self.serials.contains_key(&(owner, request.serial)) {
            Some(if self.serials[&(owner, request.serial)].0 == *request {
                "duplicate_serial"
            } else {
                "conflicting_serial"
            })
        } else if admission.captain_team_eliminated {
            Some("captain_team_eliminated")
        } else if admission.cancel_on_map
            && self
                .serials
                .iter()
                .filter(|((member, _), (_, id))| *member == owner && id.is_none())
                .count()
                >= 64
        {
            Some("map_cancellation_budget")
        } else if self
            .active
            .values()
            .filter(|a| a.ticket.owner == owner)
            .count()
            >= limits.capacity
        {
            Some("owner_capacity_reserved")
        } else if self.active.values().any(|a| {
            a.motion.is_some_and(|m| m.selector <= 7) && a.reserves((request.row, request.column))
        }) {
            Some("motion_path_reserved")
        } else if self
            .active
            .values()
            .any(|a| (a.request.row, a.request.column) == (request.row, request.column))
        {
            Some("occupied_cell")
        } else {
            None
        };
        if let Some(reason) = reject {
            return Ok(Err(reason));
        }
        let recipients: BTreeSet<_> = roster.iter().copied().collect();
        let min_recipients = if admission.solo { 1 } else { 2 };
        if !(min_recipients..=8).contains(&recipients.len()) || recipients.len() != roster.len() {
            return Ok(Err("unsupported_roster"));
        }
        if admission.cancel_on_map {
            self.serials
                .insert((owner, request.serial), (request.clone(), None));
            return Ok(Ok(Placement::Cancelled));
        }
        let id = u16::try_from(self.next_wire)
            .map_err(|_| io::Error::other("diagnostic bomb ID space exhausted"))?;
        if id == 0 {
            return Err(io::Error::other("diagnostic bomb ID zero"));
        }
        let allocation = self
            .next_allocation
            .checked_add(1)
            .ok_or_else(|| io::Error::other("bomb allocation exhausted"))?;
        let ticket = Ticket {
            scope: self.scope.clone(),
            round,
            allocation,
            id,
            owner,
            revision: 0,
        };
        self.next_wire += 1;
        self.next_allocation = allocation;
        self.serials
            .insert((owner, request.serial), (request.clone(), Some(id)));
        self.active.insert(
            id,
            Active {
                ticket: ticket.clone(),
                request: request.clone(),
                pending: recipients,
                deadline: Instant::now()
                    + if request.remote {
                        Duration::from_secs(60)
                    } else {
                        Duration::from_millis(self.fuse_ms)
                    },
                motion: None,
                preparing: BTreeSet::new(),
                detonated: false,
            },
        );
        Ok(Ok(Placement::Allocated(ticket)))
    }
    /// Scoped owner-only Punch policy, not original KR authority.
    /// The G1 matrix covers all four axial selectors and wrapped endpoints.
    /// Reserve its whole row/column because endpoint delta is not the flight path.
    /// Wire119 has no epoch: current non-reused ID and Membership fence it.
    pub(crate) fn move_punch(
        &mut self,
        round: u64,
        actor: Membership,
        slot: u8,
        request: kr_wire::kr00967::BombAction119,
        now: Instant,
    ) -> Result<Ticket, &'static str> {
        self.move_action(round, actor, slot, request, now, false)
    }
    /// G1 measured all four directions and variable straight corridors.
    pub(crate) fn move_shoe(
        &mut self,
        round: u64,
        actor: Membership,
        slot: u8,
        request: kr_wire::kr00967::BombAction119,
        now: Instant,
    ) -> Result<Ticket, &'static str> {
        self.move_action(round, actor, slot, request, now, true)
    }
    fn move_action(
        &mut self,
        round: u64,
        actor: Membership,
        slot: u8,
        request: kr_wire::kr00967::BombAction119,
        now: Instant,
        shoe: bool,
    ) -> Result<Ticket, &'static str> {
        let motion = request.motion;
        if self.generation != Some(round) {
            return Err("inactive_round");
        }
        if motion.context != 0 || motion.slot != slot {
            return Err("action_actor_mismatch");
        }
        // B38A80 scans and wraps before selecting an endpoint. A fixed delta
        // cannot represent its report. This report-derived DESIGN admits bounded
        // axial endpoints; the room also requires a free terrain destination.
        // It reserves the entire possible axis until retirement, never claiming
        // that endpoint distance describes the native flight or server physics.
        let horizontal = !shoe && matches!(motion.selector, 0 | 2);
        let vertical = !shoe && matches!(motion.selector, 1 | 3);
        let geometry = if shoe {
            // Measured native contact: 4 left, 5 up, 6 right, 7 down.
            // Shoe has a straight corridor; unlike Punch it does not wrap.
            match motion.selector {
                4 => {
                    motion.source_row == motion.target_row
                        && motion.target_column < motion.source_column
                }
                5 => {
                    motion.source_column == motion.target_column
                        && motion.target_row < motion.source_row
                }
                6 => {
                    motion.source_row == motion.target_row
                        && motion.target_column > motion.source_column
                }
                7 => {
                    motion.source_column == motion.target_column
                        && motion.target_row > motion.source_row
                }
                _ => false,
            }
        } else {
            (horizontal && motion.source_row == motion.target_row)
                || (vertical && motion.source_column == motion.target_column)
        };
        if !geometry
            || motion.source_row >= self.grid.1
            || motion.target_row >= self.grid.1
            || motion.source_column >= self.grid.0
            || motion.target_column >= self.grid.0
        {
            return Err("unmeasured_motion_geometry");
        }
        if self.active.values().any(|other| {
            other.ticket.id != motion.bomb_id
                && if horizontal {
                    // No path claim from an endpoint delta: reject even a bomb
                    // beyond the target while reserving the full possible row.
                    (0..self.grid.0).any(|column| other.reserves((motion.source_row, column)))
                } else if vertical {
                    (0..self.grid.1).any(|row| other.reserves((row, motion.source_column)))
                } else if shoe {
                    motion_cells(motion)
                        .into_iter()
                        .any(|cell| other.reserves(cell))
                } else {
                    other.motion.is_some_and(|m| m.selector <= 7)
                        && (other.reserves((motion.source_row, motion.source_column))
                            || other.reserves((motion.target_row, motion.target_column)))
                }
        }) {
            return Err("motion_path_occupied");
        }
        let active = self
            .active
            .get_mut(&motion.bomb_id)
            .ok_or("inactive_bomb")?;
        if active.ticket.owner != actor {
            return Err("foreign_bomb");
        }
        if active.motion.is_some() {
            return Err("bomb_already_moved");
        }
        let motion_cutoff = if self.fuse_ms < 4000 {
            Duration::from_millis(400)
        } else {
            Duration::from_secs(3)
        };
        if !active.preparing.is_empty()
            || active.detonated
            || active.deadline.saturating_duration_since(now) < motion_cutoff
        {
            return Err("motion_deadline_closed");
        }
        if (active.request.row, active.request.column) != (motion.source_row, motion.source_column)
        {
            return Err("motion_source_mismatch");
        }
        active.request.row = motion.target_row;
        active.request.column = motion.target_column;
        active.motion = Some(motion);
        // Invalidate the original placement deadline. A moving bomb gets a
        // fresh activation/landing schedule owned by the returned revision.
        active.ticket.revision = active.ticket.revision.wrapping_add(1);
        Ok(active.ticket.clone())
    }
    /// Validates a C2S 122 reason=2 RemoteBomb detonation request once per placed remote bomb.
    pub(crate) fn trigger_remote_detonation(
        &mut self,
        round: u64,
        owner: Membership,
        slot: u8,
        report: kr_wire::kr00967::RemoteDetonation122,
    ) -> Result<Ticket, &'static str> {
        if self.generation != Some(round) {
            return Err("inactive_round");
        }
        let Ok(id) = u16::try_from(report.bomb_id) else {
            return Err("inactive_bomb");
        };
        let active = self.active.get_mut(&id).ok_or("inactive_bomb")?;
        if !active.request.remote {
            return Err("not_remote_bomb");
        }
        if active.detonated {
            return Err("remote_bomb_already_detonated");
        }
        if active.ticket.owner != owner || active.request.owner != slot {
            return Err("foreign_bomb");
        }
        if (
            u16::from(active.request.row),
            u16::from(active.request.column),
        ) != (report.row, report.column)
        {
            return Err("remote_cell_mismatch");
        }
        active.detonated = true;
        Ok(active.ticket.clone())
    }

    /// Mark a secondary bomb caught in a root blast's BFS wave as detonated
    /// so the server can immediately emit `S->C 158` for it (matching BnbEmu
    /// `drainChainDetonationQueue`). Returns `None` if already detonated or if
    /// its own timer batch has already started sending.
    pub(crate) fn trigger_chain_detonation(&mut self, round: u64, id: u16) -> Option<Ticket> {
        if self.generation != Some(round) {
            return None;
        }
        let active = self.active.get_mut(&id)?;
        if active.detonated || !active.preparing.is_empty() {
            return None;
        }
        active.detonated = true;
        Some(active.ticket.clone())
    }

    /// Returns the ID of an active, non-detonated bomb at `(row, col)` in `round`.
    pub(crate) fn active_bomb_at(&self, round: u64, row: u8, column: u8) -> Option<u16> {
        if self.generation != Some(round) || row >= self.grid.1 || column >= self.grid.0 {
            return None;
        }
        self.active.iter().find_map(|(id, active)| {
            (!active.detonated && active.request.row == row && active.request.column == column)
                .then_some(*id)
        })
    }

    /// Returns the grid cells occupied by active, non-detonated bombs in `round`.
    pub(crate) fn active_cells(&self, round: u64) -> std::collections::BTreeSet<(u8, u8)> {
        if self.generation != Some(round) {
            return std::collections::BTreeSet::new();
        }
        self.active
            .values()
            .filter(|active| !active.detonated)
            .map(|active| (active.request.row, active.request.column))
            .collect()
    }

    /// Accept a C2S 108 object-hit report. The object ID is authoritative when
    /// present; 0xffff and stale IDs fall back to the reported grid cell, as
    /// the native client can report a hit before S2C 159 has filled the ID.
    pub(crate) fn trigger_hit(
        &mut self,
        round: u64,
        target_id: u16,
        row: u8,
        column: u8,
    ) -> Result<Ticket, &'static str> {
        if self.generation != Some(round) || row >= self.grid.1 || column >= self.grid.0 {
            return Err("inactive_bomb");
        }
        let id = (target_id != u16::MAX)
            .then_some(target_id)
            .filter(|id| self.active.contains_key(id))
            .or_else(|| {
                self.active.iter().find_map(|(id, active)| {
                    ((active.request.row, active.request.column) == (row, column)).then_some(*id)
                })
            })
            .ok_or("inactive_bomb")?;
        let active = self.active.get_mut(&id).expect("selected active bomb");
        if active.detonated {
            return Err("bomb_already_detonated");
        }
        active.detonated = true;
        Ok(active.ticket.clone())
    }
    /// Close action admission before the first recipient starts its blast write.
    /// The stored deadline, owner, quota and allocation remain unchanged.
    pub(crate) fn prepare_blast(
        &mut self,
        ticket: &Ticket,
        recipient: Membership,
    ) -> io::Result<bool> {
        if !self.deliverable(ticket, recipient) {
            return Err(io::Error::other("stale bomb preparation"));
        }
        let active = self.active.get_mut(&ticket.id).expect("current ticket");
        if !active.preparing.insert(recipient) {
            return Err(io::Error::other("duplicate bomb preparation"));
        }
        Ok(active.motion.is_some())
    }
    pub fn deliverable(&self, ticket: &Ticket, recipient: Membership) -> bool {
        Arc::ptr_eq(&self.scope, &ticket.scope)
            && self.generation == Some(ticket.round)
            && self.active.get(&ticket.id).is_some_and(|a| {
                a.ticket.allocation == ticket.allocation
                    && a.ticket.owner == ticket.owner
                    && a.ticket.revision == ticket.revision
                    && a.pending.contains(&recipient)
            })
    }
    /// Each actual TCP recipient consumes its own deadline once. Release the
    /// reservation only after ALL roster writes succeed; not a native-execution ACK.
    pub fn pending(&self) -> bool {
        !self.active.is_empty()
    }
    pub fn active(&self, ticket: &Ticket) -> bool {
        Arc::ptr_eq(&self.scope, &ticket.scope)
            && self.generation == Some(ticket.round)
            && self.active.get(&ticket.id).is_some_and(|a| {
                a.ticket.allocation == ticket.allocation
                    && a.ticket.owner == ticket.owner
                    && a.ticket.revision == ticket.revision
            })
    }
    pub fn delivered(&mut self, ticket: &Ticket, recipient: Membership) -> bool {
        if !self.deliverable(ticket, recipient) {
            return false;
        }
        let active = self.active.get_mut(&ticket.id).expect("current ticket");
        active.pending.remove(&recipient);
        if active.pending.is_empty() {
            self.active.remove(&ticket.id);
        }
        true
    }
}
pub(crate) use kr_wire::kr00967::explode158;
#[cfg(test)]
mod tests {
    use super::*;
    fn member(id: u32, conn: u64) -> Membership {
        Membership {
            identity: id,
            connection: conn,
            visit: 1,
        }
    }
    fn request(serial: u32) -> Request {
        Request {
            key: 12346,
            owner: 0,
            serial,
            row: 3,
            column: 3,
            power: 1,
            remote: false,
            flags: 0,
            extra: None,
        }
    }
    #[test]
    fn ledger_uses_big_battle_bounds_only_for_the_selected_round() {
        let a = member(1, 11);
        let b = member(2, 22);
        let roster = [a, b];
        let mut ledger = Ledger::default();
        let mut request = Request {
            row: 16,
            column: 18,
            ..request(1)
        };
        ledger.begin(1);
        assert_eq!(
            ledger
                .place(1, a, 0, &request, &roster, 1)
                .unwrap()
                .unwrap_err(),
            "unsupported_cell_or_power"
        );
        ledger.set_grid(crate::terrain::BIG_BATTLE_SIZE);
        for (row, column) in [(17, 18), (16, 19)] {
            let outside = Request {
                row,
                column,
                ..request
            };
            assert_eq!(
                ledger
                    .place(1, a, 0, &outside, &roster, 1)
                    .unwrap()
                    .unwrap_err(),
                "unsupported_cell_or_power"
            );
        }
        assert_eq!(
            ledger
                .place(1, a, 0, &request, &roster, 1)
                .unwrap()
                .unwrap()
                .id,
            1
        );
        ledger.begin(2);
        request.key = wire_key(2).unwrap();
        assert_eq!(
            ledger
                .place(2, a, 0, &request, &roster, 1)
                .unwrap()
                .unwrap_err(),
            "unsupported_cell_or_power"
        );
    }
    #[test]
    fn shoe_rejects_reversed_direction_without_consuming_the_native_action() {
        use kr_wire::kr00967::{BombAction119, BombMotion162};
        let a = member(70000, 11);
        let b = member(80000, 22);
        // Endpoints are taken from the native Shoe matrix, not synthesized goldens.
        for (selector, row, col, target_row, target_col) in [
            (4, 6, 4, 6, 3),
            (5, 8, 4, 2, 4),
            (6, 6, 4, 6, 5),
            (7, 6, 3, 9, 3),
        ] {
            let mut ledger = Ledger::default();
            ledger.begin(1);
            let own = Request {
                row,
                column: col,
                ..request(0)
            };
            let ticket = ledger.place(1, a, 0, &own, &[a, b], 1).unwrap().unwrap();
            let action = BombAction119 {
                motion: BombMotion162 {
                    context: 0,
                    slot: 0,
                    selector,
                    bomb_id: ticket.id,
                    source_row: row,
                    source_column: col,
                    target_row,
                    target_column: target_col,
                },
                opaque_tail: [1000, 3],
            };
            let mut reversed = action;
            reversed.motion.selector = match selector {
                4 => 6,
                5 => 7,
                6 => 4,
                7 => 5,
                _ => unreachable!(),
            };
            assert_eq!(
                ledger
                    .move_shoe(1, a, 0, reversed, Instant::now())
                    .unwrap_err(),
                "unmeasured_motion_geometry"
            );
            assert_eq!(ledger.active[&ticket.id].request, own);
            assert!(ledger.active[&ticket.id].motion.is_none());
            assert!(ledger.move_shoe(1, a, 0, action, Instant::now()).is_ok());
            assert_eq!(ledger.active.len(), 1);
            assert_eq!(ledger.active[&ticket.id].motion, Some(action.motion));
        }
    }

    #[test]
    fn shoe_corridor_blocks_peer_placement_and_crossing_punch_until_all_receipts() {
        use kr_wire::kr00967::{BombAction119, BombMotion162};
        let a = member(70000, 11);
        let b = member(80000, 22);
        let roster = [a, b];
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let own = Request {
            row: 6,
            ..request(0)
        };
        let peer = Request {
            owner: 1,
            row: 7,
            ..request(0)
        };
        let first = ledger.place(1, a, 0, &own, &roster, 2).unwrap().unwrap();
        let second = ledger.place(1, b, 1, &peer, &roster, 2).unwrap().unwrap();
        let action = BombAction119 {
            motion: BombMotion162 {
                context: 0,
                slot: 0,
                selector: 5,
                bomb_id: first.id,
                source_row: 6,
                source_column: 3,
                target_row: 3,
                target_column: 3,
            },
            opaque_tail: [1000, 3],
        };
        let deadline = ledger.active[&first.id].deadline;
        assert_eq!(
            ledger
                .move_shoe(1, a, 0, action, deadline - Duration::from_millis(200))
                .unwrap_err(),
            "motion_deadline_closed"
        );
        let moved = ledger
            .move_shoe(1, a, 0, action, deadline - Duration::from_millis(500))
            .unwrap();
        let crossing = BombAction119 {
            motion: BombMotion162 {
                context: 0,
                slot: 1,
                selector: 3,
                bomb_id: second.id,
                source_row: 7,
                source_column: 3,
                target_row: 6,
                target_column: 3,
            },
            opaque_tail: [1715, 1],
        };
        assert_eq!(
            ledger
                .move_punch(1, b, 1, crossing, Instant::now())
                .unwrap_err(),
            "motion_path_occupied"
        );
        let placement = Request {
            row: 4,
            serial: 1,
            ..peer
        };
        assert_eq!(
            ledger
                .place(1, b, 1, &placement, &roster, 2)
                .unwrap()
                .unwrap_err(),
            "motion_path_reserved"
        );
        assert!(ledger.delivered(&moved, a));
        assert_eq!(
            ledger
                .place(1, b, 1, &placement, &roster, 2)
                .unwrap()
                .unwrap_err(),
            "motion_path_reserved"
        );
        assert!(ledger.delivered(&moved, b));
        assert!(
            ledger
                .place(1, b, 1, &placement, &roster, 2)
                .unwrap()
                .is_ok()
        );
        // A new round clears every old corridor, but old wire IDs stay retired.
        ledger.begin(2);
        assert_eq!(
            ledger
                .move_shoe(2, a, 0, action, Instant::now())
                .unwrap_err(),
            "inactive_bomb"
        );
    }
    #[test]
    fn vertical_punch_quarantines_the_entire_column_through_all_retirement_receipts() {
        use kr_wire::kr00967::{BombAction119, BombMotion162};
        let a = member(70000, 11);
        let b = member(80000, 22);
        let roster = [a, b];
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let first = ledger
            .place(
                1,
                a,
                0,
                &Request {
                    row: 6,
                    ..request(0)
                },
                &roster,
                2,
            )
            .unwrap()
            .unwrap();
        let peer_request = Request {
            row: 9,
            owner: 1,
            ..request(0)
        };
        let second = ledger
            .place(1, b, 1, &peer_request, &roster, 2)
            .unwrap()
            .unwrap();
        let action = BombAction119 {
            motion: BombMotion162 {
                context: 0,
                slot: 0,
                selector: 3,
                bomb_id: first.id,
                source_row: 6,
                source_column: 3,
                target_row: 5,
                target_column: 3,
            },
            opaque_tail: [1715, 1],
        };
        assert_eq!(
            ledger
                .move_punch(1, a, 0, action, Instant::now())
                .unwrap_err(),
            "motion_path_occupied"
        );
        assert!(ledger.delivered(&second, a));
        assert!(ledger.delivered(&second, b));
        let moved = ledger.move_punch(1, a, 0, action, Instant::now()).unwrap();
        let next = Request {
            serial: 1,
            ..peer_request
        };
        assert_eq!(
            ledger
                .place(1, b, 1, &next, &roster, 2)
                .unwrap()
                .unwrap_err(),
            "motion_path_reserved"
        );
        assert!(ledger.delivered(&moved, a));
        assert_eq!(
            ledger
                .place(1, b, 1, &next, &roster, 2)
                .unwrap()
                .unwrap_err(),
            "motion_path_reserved"
        );
        assert!(ledger.delivered(&moved, b));
        assert!(ledger.place(1, b, 1, &next, &roster, 2).unwrap().is_ok());
    }
    #[test]
    fn horizontal_punch_reserves_entire_row_and_releases_after_all_receipts() {
        use kr_wire::kr00967::{BombAction119, BombMotion162};
        let a = member(70000, 11);
        let b = member(80000, 22);
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let source = Request {
            row: 6,
            ..request(0)
        };
        let moved = ledger.place(1, a, 0, &source, &[a, b], 2).unwrap().unwrap();
        let action = BombAction119 {
            motion: BombMotion162 {
                context: 0,
                slot: 0,
                selector: 0,
                bomb_id: moved.id,
                source_row: 6,
                source_column: 3,
                target_row: 6,
                target_column: 5,
            },
            opaque_tail: [1790, 1],
        };
        for (selector, sr, sc, tr, tc) in [
            (0, 6, 3, 7, 5),
            (0, 6, 14, 6, 16),
            (0, 6, 255, 6, 1),
            (0, 13, 3, 13, 5),
        ] {
            let mut bad = action;
            bad.motion.selector = selector;
            bad.motion.source_row = sr;
            bad.motion.source_column = sc;
            bad.motion.target_row = tr;
            bad.motion.target_column = tc;
            assert_eq!(
                ledger.move_punch(1, a, 0, bad, Instant::now()).unwrap_err(),
                "unmeasured_motion_geometry"
            );
        }
        // Even a distant ordinary bomb on the same row blocks admission: the
        // measured endpoint does not prove a local two-cell airborne corridor.
        let distant = Request {
            owner: 1,
            row: 6,
            column: 11,
            ..request(0)
        };
        let other = ledger
            .place(1, b, 1, &distant, &[a, b], 2)
            .unwrap()
            .unwrap();
        assert_eq!(
            ledger
                .move_punch(1, a, 0, action, Instant::now())
                .unwrap_err(),
            "motion_path_occupied"
        );
        assert!(ledger.delivered(&other, a));
        assert!(ledger.delivered(&other, b));
        let moved = ledger.move_punch(1, a, 0, action, Instant::now()).unwrap();
        for column in [0, 3, 4, 5, 11, 14] {
            let next = Request {
                serial: 1,
                column,
                ..distant.clone()
            };
            assert_eq!(
                ledger
                    .place(1, b, 1, &next, &[a, b], 2)
                    .unwrap()
                    .unwrap_err(),
                "motion_path_reserved"
            );
        }
        let vertical = ledger
            .place(
                1,
                b,
                1,
                &Request {
                    row: 7,
                    column: 11,
                    serial: 1,
                    ..distant.clone()
                },
                &[a, b],
                2,
            )
            .unwrap()
            .unwrap();
        let crosses = BombAction119 {
            motion: BombMotion162 {
                context: 0,
                slot: 1,
                selector: 3,
                bomb_id: vertical.id,
                source_row: 7,
                source_column: 11,
                target_row: 6,
                target_column: 11,
            },
            opaque_tail: [1000, 1],
        };
        assert_eq!(
            ledger
                .move_punch(1, b, 1, crosses, Instant::now())
                .unwrap_err(),
            "motion_path_occupied"
        );
        let shoe = BombAction119 {
            motion: BombMotion162 {
                selector: 5,
                target_row: 4,
                ..crosses.motion
            },
            opaque_tail: [1000, 3],
        };
        assert_eq!(
            ledger.move_shoe(1, b, 1, shoe, Instant::now()).unwrap_err(),
            "motion_path_occupied"
        );
        assert!(ledger.delivered(&moved, a));
        assert_eq!(
            ledger
                .move_punch(1, b, 1, crosses, Instant::now())
                .unwrap_err(),
            "motion_path_occupied"
        );
        assert!(ledger.delivered(&moved, b));
        ledger.move_punch(1, b, 1, crosses, Instant::now()).unwrap();
    }
    #[test]
    fn selector2_punch_reserves_entire_row_and_releases_after_all_receipts() {
        use kr_wire::kr00967::{BombAction119, BombMotion162};
        let a = member(70000, 11);
        let b = member(80000, 22);
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let source = Request {
            row: 6,
            column: 4,
            ..request(0)
        };
        let moved = ledger.place(1, a, 0, &source, &[a, b], 2).unwrap().unwrap();
        let action = BombAction119 {
            motion: BombMotion162 {
                context: 0,
                slot: 0,
                selector: 2,
                bomb_id: moved.id,
                source_row: 6,
                source_column: 4,
                target_row: 6,
                target_column: 3,
            },
            opaque_tail: [2045, 1],
        };
        for (selector, sr, sc, tr, tc) in [
            (0, 6, 3, 7, 5),
            (2, 6, 0, 6, 255),
            (2, 6, 4, 7, 3),
            (0, 6, 14, 6, 16),
            (0, 6, 255, 6, 1),
            (0, 13, 3, 13, 5),
        ] {
            let mut bad = action;
            bad.motion.selector = selector;
            bad.motion.source_row = sr;
            bad.motion.source_column = sc;
            bad.motion.target_row = tr;
            bad.motion.target_column = tc;
            assert_eq!(
                ledger.move_punch(1, a, 0, bad, Instant::now()).unwrap_err(),
                "unmeasured_motion_geometry"
            );
        }
        // Even a distant ordinary bomb on the same row blocks admission: the
        // measured endpoint does not prove a local two-cell airborne corridor.
        let distant = Request {
            owner: 1,
            row: 6,
            column: 11,
            ..request(0)
        };
        let other = ledger
            .place(1, b, 1, &distant, &[a, b], 2)
            .unwrap()
            .unwrap();
        assert_eq!(
            ledger
                .move_punch(1, a, 0, action, Instant::now())
                .unwrap_err(),
            "motion_path_occupied"
        );
        assert!(ledger.delivered(&other, a));
        assert!(ledger.delivered(&other, b));
        let moved = ledger.move_punch(1, a, 0, action, Instant::now()).unwrap();
        for column in [0, 3, 4, 5, 11, 14] {
            let next = Request {
                serial: 1,
                column,
                ..distant.clone()
            };
            assert_eq!(
                ledger
                    .place(1, b, 1, &next, &[a, b], 2)
                    .unwrap()
                    .unwrap_err(),
                "motion_path_reserved"
            );
        }
        let vertical = ledger
            .place(
                1,
                b,
                1,
                &Request {
                    row: 7,
                    column: 11,
                    serial: 1,
                    ..distant.clone()
                },
                &[a, b],
                2,
            )
            .unwrap()
            .unwrap();
        let crosses = BombAction119 {
            motion: BombMotion162 {
                context: 0,
                slot: 1,
                selector: 3,
                bomb_id: vertical.id,
                source_row: 7,
                source_column: 11,
                target_row: 6,
                target_column: 11,
            },
            opaque_tail: [1000, 1],
        };
        assert_eq!(
            ledger
                .move_punch(1, b, 1, crosses, Instant::now())
                .unwrap_err(),
            "motion_path_occupied"
        );
        let shoe = BombAction119 {
            motion: BombMotion162 {
                selector: 5,
                target_row: 4,
                ..crosses.motion
            },
            opaque_tail: [1000, 3],
        };
        assert_eq!(
            ledger.move_shoe(1, b, 1, shoe, Instant::now()).unwrap_err(),
            "motion_path_occupied"
        );
        assert!(ledger.delivered(&moved, a));
        assert_eq!(
            ledger
                .move_punch(1, b, 1, crosses, Instant::now())
                .unwrap_err(),
            "motion_path_occupied"
        );
        assert!(ledger.delivered(&moved, b));
        ledger.move_punch(1, b, 1, crosses, Instant::now()).unwrap();
    }
    #[test]
    fn downward_punch_keeps_vacated_source_reserved_for_new_shoe_and_rejects_outside_map() {
        use kr_wire::kr00967::{BombAction119, BombMotion162};
        let a = member(70000, 11);
        let b = member(80000, 22);
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let ticket = ledger
            .place(
                1,
                a,
                0,
                &Request {
                    row: 6,
                    ..request(0)
                },
                &[a, b],
                2,
            )
            .unwrap()
            .unwrap();
        let action = BombAction119 {
            motion: BombMotion162 {
                context: 0,
                slot: 0,
                selector: 1,
                bomb_id: ticket.id,
                source_row: 6,
                source_column: 3,
                target_row: 7,
                target_column: 3,
            },
            opaque_tail: [1715, 1],
        };
        for (selector, source, target) in
            [(1, 12, 13), (1, 255, 0), (4, 6, 8), (0, 6, 7), (2, 6, 7)]
        {
            let mut invalid = action;
            invalid.motion.selector = selector;
            invalid.motion.source_row = source;
            invalid.motion.target_row = target;
            assert_eq!(
                ledger
                    .move_punch(1, a, 0, invalid, Instant::now())
                    .unwrap_err(),
                "unmeasured_motion_geometry"
            );
        }
        let moved = ledger.move_punch(1, a, 0, action, Instant::now()).unwrap();
        // Entire-column quarantine includes the vacated source and every
        // possible wrapped cell. A peer cannot allocate a Shoe bomb there.
        let peer = Request {
            row: 6,
            owner: 1,
            ..request(0)
        };
        assert_eq!(
            ledger
                .place(1, b, 1, &peer, &[a, b], 2)
                .unwrap()
                .unwrap_err(),
            "motion_path_reserved"
        );
        assert!(ledger.delivered(&moved, a));
        assert_eq!(
            ledger
                .place(1, b, 1, &peer, &[a, b], 2)
                .unwrap()
                .unwrap_err(),
            "motion_path_reserved"
        );
        assert!(ledger.delivered(&moved, b));
        let second = ledger.place(1, b, 1, &peer, &[a, b], 2).unwrap().unwrap();
        let shoe = BombAction119 {
            motion: BombMotion162 {
                context: 0,
                slot: 1,
                selector: 5,
                bomb_id: second.id,
                source_row: 6,
                source_column: 3,
                target_row: 3,
                target_column: 3,
            },
            opaque_tail: [1000, 3],
        };
        assert!(ledger.move_shoe(1, b, 1, shoe, Instant::now()).is_ok());
    }
    #[test]
    fn punch_admission_closes_before_deadline_or_first_blast_write_and_never_reuses_ids() {
        use kr_wire::kr00967::{BombAction119, BombMotion162};
        let a = member(70000, 11);
        let b = member(80000, 22);
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let mut original = request(1);
        original.row = 6;
        let ticket = ledger
            .place(1, a, 0, &original, &[a, b], 1)
            .unwrap()
            .unwrap();
        let action = BombAction119 {
            motion: BombMotion162 {
                context: 0,
                slot: 0,
                selector: 3,
                bomb_id: ticket.id,
                source_row: 6,
                source_column: 3,
                target_row: 5,
                target_column: 3,
            },
            opaque_tail: [1715, 1],
        };
        let deadline = ledger.active[&ticket.id].deadline;
        assert!(matches!(
            ledger.move_punch(1, a, 0, action, deadline - Duration::from_millis(200)),
            Err("motion_deadline_closed")
        ));
        assert_eq!(ledger.active[&ticket.id].request, original);
        assert!(!ledger.prepare_blast(&ticket, b).unwrap());
        assert!(ledger.prepare_blast(&ticket, b).is_err());
        assert!(matches!(
            ledger.move_punch(1, a, 0, action, deadline - Duration::from_millis(500)),
            Err("motion_deadline_closed")
        ));
        ledger.begin(2);
        assert!(matches!(
            ledger.move_punch(2, a, 0, action, Instant::now()),
            Err("inactive_bomb")
        ));
        original.key += 1;
        let fresh = ledger
            .place(2, a, 0, &original, &[a, b], 1)
            .unwrap()
            .unwrap();
        assert!(fresh.id > ticket.id);
        let mut fresh_action = action;
        fresh_action.motion.bomb_id = fresh.id;
        let replacement = Membership {
            connection: 12,
            visit: 2,
            ..a
        };
        assert!(matches!(
            ledger.move_punch(2, replacement, 0, fresh_action, Instant::now()),
            Err("foreign_bomb")
        ));
        let fresh_deadline = ledger.active[&fresh.id].deadline;
        assert!(
            ledger
                .move_punch(2, a, 0, fresh_action, Instant::now())
                .is_ok()
        );
        assert_eq!(ledger.active[&fresh.id].deadline, fresh_deadline);
        assert_eq!(ledger.active[&fresh.id].ticket.owner, a);
        assert_eq!(ledger.active[&fresh.id].request.power, original.power);
        assert_eq!(ledger.serials[&(a, original.serial)].0, original);
    }
    #[test]
    fn cancelled_serial_is_bounded_without_wire_id_or_quota_and_fenced_by_round_and_visit() {
        let a = member(1, 11);
        let b = member(2, 22);
        let roster = [a, b];
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let cancel = || Admission {
            limits: Limits {
                capacity: 1,
                maximum_power: 2,
            },
            cancel_on_map: true,
            captain_team_eliminated: false,
            solo: false,
        };
        for serial in 1..=64 {
            let mut req = request(1);
            req.serial = serial;
            assert!(matches!(
                ledger.admit(1, a, 0, &req, &roster, cancel()).unwrap(),
                Ok(Placement::Cancelled)
            ));
        }
        assert!(!ledger.pending());
        assert_eq!(ledger.next_wire, 1);
        let mut req = request(1);
        req.serial = 65;
        assert!(matches!(
            ledger.admit(1, a, 0, &req, &roster, cancel()).unwrap(),
            Err("map_cancellation_budget")
        ));
        req.serial = 1;
        assert!(matches!(
            ledger.admit(1, a, 0, &req, &roster, cancel()).unwrap(),
            Err("duplicate_serial")
        ));
        req.column += 1;
        assert!(matches!(
            ledger.admit(1, a, 0, &req, &roster, cancel()).unwrap(),
            Err("conflicting_serial")
        ));
        req.serial = 65;
        let ticket = ledger.place(1, a, 0, &req, &roster, 1).unwrap().unwrap();
        assert_eq!(ticket.id, 1);
        assert!(ledger.deliverable(&ticket, b));
        ledger.finish();
        ledger.begin(2);
        assert!(!ledger.deliverable(&ticket, b));
        assert!(matches!(
            ledger.admit(2, a, 0, &req, &roster, cancel()).unwrap(),
            Err("round_key_mismatch")
        ));
        let new_visit = Membership {
            visit: a.visit + 1,
            ..a
        };
        let mut current = request(1);
        current.key = wire_key(2).unwrap();
        assert!(matches!(
            ledger
                .admit(2, a, 0, &current, &[new_visit, b], cancel())
                .unwrap(),
            Err("owner_mismatch")
        ));
        assert!(matches!(
            ledger
                .admit(2, new_visit, 0, &current, &[new_visit, b], cancel())
                .unwrap(),
            Ok(Placement::Cancelled)
        ));
    }

    #[test]
    fn eight_completion_requires_all_distinct_current_recipients_and_fences_old_ticket() {
        let roster: [Membership; 8] = std::array::from_fn(|i| member(i as u32 + 1, i as u64 + 11));
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let t = ledger
            .place(1, roster[0], 0, &request(1), &roster, 1)
            .unwrap()
            .unwrap();
        for recipient in &roster[..7] {
            assert!(ledger.delivered(&t, *recipient));
            assert!(!ledger.delivered(&t, *recipient));
            assert!(ledger.pending());
        }
        let mut wrong = roster[7];
        wrong.visit += 1;
        assert!(!ledger.delivered(&t, wrong));
        assert!(ledger.pending());
        assert!(ledger.delivered(&t, roster[7]));
        assert!(!ledger.pending());
        ledger.finish();
        ledger.begin(2);
        assert!(!ledger.delivered(&t, roster[7]));
    }
    #[test]
    fn duplicate_conflict_owner_key_capacity_and_two_recipient_completion() {
        let (a, b) = (member(1, 11), member(2, 22));
        let roster = [a, b];
        let mut l = Ledger::default();
        l.begin(1);
        let mut bad = request(1);
        bad.key -= 1;
        assert!(matches!(
            l.place(1, a, 0, &bad, &roster, 1).unwrap(),
            Err("round_key_mismatch")
        ));
        assert!(matches!(
            l.place(1, a, 1, &request(1), &roster, 1).unwrap(),
            Err("owner_mismatch")
        ));
        let t = l.place(1, a, 0, &request(1), &roster, 1).unwrap().unwrap();
        assert_eq!(t.id, 1);
        assert!(matches!(
            l.place(1, a, 0, &request(1), &roster, 1).unwrap(),
            Err("duplicate_serial")
        ));
        let mut changed = request(1);
        changed.column = 4;
        assert!(matches!(
            l.place(1, a, 0, &changed, &roster, 1).unwrap(),
            Err("conflicting_serial")
        ));
        changed.serial = 2;
        assert!(matches!(
            l.place(1, a, 0, &changed, &roster, 1).unwrap(),
            Err("owner_capacity_reserved")
        ));
        assert!(l.delivered(&t, a));
        assert!(!l.delivered(&t, a));
        assert!(l.deliverable(&t, b));
        assert!(matches!(
            l.place(1, a, 0, &changed, &roster, 1).unwrap(),
            Err("owner_capacity_reserved")
        ));
        assert!(l.delivered(&t, b));
        assert!(!l.deliverable(&t, b));
        let next = l.place(1, a, 0, &changed, &roster, 1).unwrap().unwrap();
        assert_eq!(next.id, 2);
        assert_eq!(request(1).spawn159(t.id).unwrap().len(), 39);
        assert_eq!(explode158(t.id).unwrap().len(), 13);
    }
    #[test]
    fn closed_round_foreign_owner_and_old_deadline_cannot_adopt_new_allocation() {
        let (a, b) = (member(1, 11), member(2, 22));
        let roster = [a, b];
        let mut l = Ledger::default();
        l.begin(1);
        let old = l.place(1, a, 0, &request(1), &roster, 1).unwrap().unwrap();
        let mut other = Ledger::default();
        other.begin(1);
        let foreign = other
            .place(1, a, 0, &request(1), &roster, 1)
            .unwrap()
            .unwrap();
        assert_eq!(old.id, foreign.id);
        assert!(!other.deliverable(&old, a));
        l.finish();
        assert!(!l.deliverable(&old, a));
        l.begin(2);
        let mut current = request(1);
        current.key += 1;
        assert!(matches!(
            l.place(2, a, 0, &request(1), &roster, 1).unwrap(),
            Err("round_key_mismatch")
        ));
        let next = l.place(2, a, 0, &current, &roster, 1).unwrap().unwrap();
        assert_eq!(next.id, 2);
        assert!(!l.deliverable(&old, a));
        assert!(!l.delivered(&old, a));
        assert!(l.deliverable(&next, a));
        let reused = Membership {
            connection: 12,
            visit: 2,
            ..a
        };
        assert!(!l.deliverable(&next, reused));
    }
    #[test]
    fn four_owner_capacity_serial_and_all_recipient_completion_are_independent() {
        let roster = [member(1, 11), member(2, 22), member(3, 33), member(4, 44)];
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let mut tickets = Vec::new();
        for (slot, owner) in roster.into_iter().enumerate() {
            let mut req = request(7);
            req.owner = slot as u8;
            req.column = 2 + slot as u8;
            let capacity = [1, 2, 1, 1][slot];
            let ticket = ledger
                .place(1, owner, slot as u8, &req, &roster, capacity)
                .unwrap()
                .unwrap();
            assert_eq!(ticket.id, 1 + slot as u16);
            assert!(matches!(
                ledger
                    .place(1, owner, slot as u8, &req, &roster, capacity)
                    .unwrap(),
                Err("duplicate_serial")
            ));
            tickets.push((ticket, req));
        }
        let mut d_next = tickets[3].1.clone();
        d_next.serial += 1;
        d_next.row += 1;
        assert!(matches!(
            ledger.place(1, roster[3], 3, &d_next, &roster, 1).unwrap(),
            Err("owner_capacity_reserved")
        ));
        let mut b_next = tickets[1].1.clone();
        b_next.serial += 1;
        b_next.row += 1;
        let b_extra = ledger
            .place(1, roster[1], 1, &b_next, &roster, 2)
            .unwrap()
            .unwrap();
        assert_eq!(b_extra.id, 5);
        let d = &tickets[3].0;
        for recipient in &roster[..3] {
            assert!(ledger.delivered(d, *recipient));
            assert!(!ledger.delivered(d, *recipient));
        }
        assert!(ledger.active(d));
        assert!(matches!(
            ledger.place(1, roster[3], 3, &d_next, &roster, 1).unwrap(),
            Err("owner_capacity_reserved")
        ));
        let replacement = Membership {
            connection: 45,
            visit: 2,
            ..roster[3]
        };
        assert!(!ledger.delivered(d, replacement));
        assert!(ledger.delivered(d, roster[3]));
        assert!(!ledger.active(d));
        let next = ledger
            .place(1, roster[3], 3, &d_next, &roster, 1)
            .unwrap()
            .unwrap();
        assert_eq!(next.id, 6);
        for (ticket, _) in &tickets[..3] {
            assert!(ledger.active(ticket));
        }
        ledger.finish();
        for recipient in roster {
            assert!(!ledger.deliverable(&next, recipient));
            assert!(!ledger.delivered(&b_extra, recipient));
        }
        ledger.begin(2);
        d_next.key += 1;
        let new = ledger
            .place(2, roster[3], 3, &d_next, &roster, 1)
            .unwrap()
            .unwrap();
        assert_eq!(new.id, 7);
        assert!(!ledger.delivered(&next, roster[3]));
        assert!(ledger.deliverable(&new, roster[3]));
    }
    #[test]
    fn solo_admission_accepts_one_member_roster_while_default_rejects_it() {
        let a = member(1, 11);
        let roster = [a];
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let limits = Limits {
            capacity: 1,
            maximum_power: 2,
        };
        assert!(matches!(
            ledger
                .place_measured(1, a, 0, &request(1), &roster, limits)
                .unwrap(),
            Err("unsupported_roster")
        ));
        let ticket = match ledger
            .admit(
                1,
                a,
                0,
                &request(1),
                &roster,
                Admission {
                    limits,
                    cancel_on_map: false,
                    captain_team_eliminated: false,
                    solo: true,
                },
            )
            .unwrap()
            .unwrap()
        {
            Placement::Allocated(ticket) => ticket,
            Placement::Cancelled => panic!("unexpected cancellation"),
        };
        assert!(ledger.deliverable(&ticket, a));
        assert!(ledger.delivered(&ticket, a));
        assert!(!ledger.pending());
    }

    #[test]
    fn object_hit_prefers_id_falls_back_to_cell_and_deduplicates() {
        let a = member(1, 11);
        let b = member(2, 22);
        let roster = [a, b];
        let mut ledger = Ledger::default();
        ledger.begin(1);
        let ticket = ledger
            .place(1, a, 0, &request(1), &roster, 1)
            .unwrap()
            .unwrap();
        assert_eq!(ticket.id, 1);
        assert_eq!(ledger.trigger_hit(1, u16::MAX, 3, 3).unwrap().id, ticket.id);
        assert!(matches!(
            ledger.trigger_hit(1, ticket.id, 3, 3),
            Err("bomb_already_detonated")
        ));
    }
}
