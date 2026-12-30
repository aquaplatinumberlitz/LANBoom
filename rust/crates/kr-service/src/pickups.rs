//! Floor-only fixture policy, CP030/031/049/055/063. Not native world authority.
//! List2 stays unavailable. Extended counts are per round; no account rewards.
use crate::room::Membership;
use crate::terrain::{BIG_BATTLE_SIZE, STANDARD_SIZE};
use kr_wire::kr00967::{
    BANANA1_KIND, BANANA8_KIND, BOND_KIND, COOKIE_ROLLER_KIND, DART_KIND, DRILL_KIND, FUEL_KIND,
    HOLLOW_BOMB_KIND, ItemUseKind, NITRO_KIND, OXYGEN_KIND, PIN_KIND, POTION_KIND,
    REMOTE_BOMB_KIND, SCANNER_KIND, SENSOR_KIND, SHIELD_KIND, SPRING_KIND, TRAP_KIND,
};
#[cfg(test)]
use kr_wire::write_uint;
use kr_wire::{Width, read_uint};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

/// Server-owned item layout policy. `KrCompat` preserves the measured floor
/// catalog; `KrSeeded` deterministically permutes only hidden item kinds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ItemLayout {
    #[default]
    KrCompat,
    KrSeeded,
}

impl ItemLayout {
    pub(crate) fn seeded(self) -> bool {
        matches!(self, Self::KrSeeded)
    }
}

/// Explicit report-derived basic-item policy for owned player rounds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Policy {
    #[default]
    Disabled,
    ReportDerivedBasic,
    /// Candidate Punch selector3 slice; requires its native acceptance before use.
    ReportDerivedPunch,
    /// Candidate Shoe selector5/up-three slice plus the measured Punch slice.
    ReportDerivedShoePunch,
    /// p93 pickup kinds and report-derived Scanner consumption (emu_choice).
    ReportDerivedF1bExtended,
    /// F1-b plus p100b/o8 Ctrl & group 11 active items (emu_choice).
    ReportDerivedF1bAux,
    /// F1-b aux plus o8 static Sensor 152 and charged Shield 151 (emu_choice, no Wine run).
    ReportDerivedF1bRemoteSensor,
    /// F1-b remote-sensor plus RemoteBomb 150 (118 flag 0x04 / 122 reason 2) and Drill 149.
    ReportDerivedF1bRemoteDrill,
    /// F1-b plus p97b visible vehicle pickups and dismount reports (emu_choice).
    ReportDerivedF1dVehicles,
    /// F1-d vehicles plus static-derived 22 extra Ship/* rows (45..=66, 331, emu_choice).
    ReportDerivedF1dAllShips,
    /// Union of F1-b remote-drill and F1-d all-ships for multi-map full-game catalogs.
    ReportDerivedFullGame,
}
impl Policy {
    pub(crate) fn enabled(self) -> bool {
        self != Self::Disabled
    }
    pub(crate) fn allows(self, kind: u16) -> bool {
        self.enabled()
            && (matches!(kind, 0..=2 | 5)
                || (self.punch() && kind == 4)
                || (self.shoe() && kind == 3)
                || (self.f1b_extended() && f1b_pickup_amount(kind).is_some())
                || (self.f1b_aux() && f1b_aux_pickup_amount(kind).is_some())
                || (self.f1b_remote_sensor() && f1b_remote_sensor_pickup_amount(kind).is_some())
                || (self.f1b_remote_drill() && f1b_remote_drill_pickup_amount(kind).is_some())
                || (self.f1b_extra_active() && f1b_extra_active_pickup_amount(kind).is_some())
                || (self.f1d_vehicles() && is_vehicle_kind(kind))
                || (self.f1d_all_ships() && is_extra_ship_kind(kind)))
    }
    pub(crate) fn punch(self) -> bool {
        self == Self::ReportDerivedPunch || self.shoe()
    }
    pub(crate) fn shoe(self) -> bool {
        self == Self::ReportDerivedShoePunch || self.f1b_extended()
    }
    pub(crate) fn f1b_extended(self) -> bool {
        self == Self::ReportDerivedF1bExtended || self.f1b_aux() || self.f1d_vehicles()
    }
    pub(crate) fn f1b_aux(self) -> bool {
        self == Self::ReportDerivedF1bAux || self.f1b_remote_sensor()
    }
    pub(crate) fn f1b_remote_sensor(self) -> bool {
        self == Self::ReportDerivedF1bRemoteSensor || self.f1b_remote_drill()
    }
    pub(crate) fn f1b_remote_drill(self) -> bool {
        matches!(
            self,
            Self::ReportDerivedF1bRemoteDrill | Self::ReportDerivedFullGame
        )
    }
    pub(crate) fn f1b_extra_active(self) -> bool {
        self == Self::ReportDerivedFullGame
    }
    /// Which decoded 127/sub0 kinds this policy charges against round inventory.
    /// Needle stays with the life-action path; every other kind needs its own opt-in.
    pub(crate) fn charges_item_use(self, kind: ItemUseKind) -> bool {
        use ItemUseKind::*;
        match kind {
            Scanner => self.f1b_extended(),
            Dart | Spring | Bond | Trap | Pin | Banana1 | Banana2 | Banana3 | Banana8 => {
                self.f1b_aux()
            }
            Shield | Sensor => self.f1b_remote_sensor(),
            Drill | RemoteBomb => self.f1b_remote_drill(),
            Oxygen | Potion | Nitro | Fuel | HollowBomb | CookieRoller => self.f1b_extra_active(),
            Needle => false,
        }
    }
    pub(crate) fn f1d_vehicles(self) -> bool {
        self == Self::ReportDerivedF1dVehicles || self.f1d_all_ships()
    }
    pub(crate) fn f1d_all_ships(self) -> bool {
        matches!(
            self,
            Self::ReportDerivedF1dAllShips | Self::ReportDerivedFullGame
        )
    }
}

pub(crate) const MON_S2_TANK_KIND: u16 = 53;
pub(crate) const MON_S2_UPGRADE_TANK_KIND: u16 = 54;

pub(crate) fn is_vehicle_kind(kind: u16) -> bool {
    matches!(kind, 40..=44)
}

pub(crate) fn is_extra_ship_kind(kind: u16) -> bool {
    matches!(kind, 45..=66 | 331)
}

pub(crate) fn is_any_vehicle_kind(kind: u16) -> bool {
    is_vehicle_kind(kind) || is_extra_ship_kind(kind)
}

/// KR 00967 `CA.exe` item-table capacity (`0x3e8 = 1000`): `0x01190980` and
/// `0x011904e0` guard `0 <= index < 1000`, while `0x01190470` writes
/// `[esi + index * 0x14 + 0x38]` unchecked. Dynamic airplane drops (`>= 5000`)
/// must never be relayed in `S->C 170/sub19`.
pub(crate) const MAX_CLIENT_ITEM_INDEX: u32 = 1_000;

/// Exact KR `FxContents/Attr/ItemAttr` Lucci values for coin and bag pickups.
pub(crate) fn lucci_value(kind: u16) -> Option<u32> {
    Some(match kind {
        67 => 10,  // LucciBronze
        68 => 20,  // LucciSilver
        69 => 50,  // LucciGold
        70 => 100, // LucciPocketBronze
        71 => 200, // LucciPocketSilver
        72 => 500, // LucciPocketGold
        77 => 500, // LucciPocketGoldEx
        _ => return None,
    })
}

pub(crate) fn f1b_pickup_amount(kind: u16) -> Option<u16> {
    Some(match kind {
        // Count each Lucci pickup once; actual currency value is tracked via `lucci_value`.
        67..=72 | 77 | SCANNER_KIND => 1,
        DART_KIND | BOND_KIND => 3,
        TRAP_KIND => 2,
        _ => return None,
    })
}

pub(crate) fn f1b_aux_pickup_amount(kind: u16) -> Option<u16> {
    Some(match kind {
        SPRING_KIND | PIN_KIND | 229 => 3,
        BANANA1_KIND => 1,
        228 => 2,
        BANANA8_KIND => 8,
        _ => return None,
    })
}

/// o8 `cluster_item` rows with a confirmed Ctrl case; amount is ItemAttr `+160`.
/// Variant rows (G/C/SP/FD/Winning) have no F1 floor reference and stay rejected.
pub(crate) fn f1b_remote_sensor_pickup_amount(kind: u16) -> Option<u16> {
    Some(match kind {
        SHIELD_KIND => 2,
        SENSOR_KIND => 6,
        _ => return None,
    })
}

/// Group 27/28 Drill 149 & RemoteBomb 150 rows; amount is ItemAttr `+160` (`3`).
pub(crate) fn f1b_remote_drill_pickup_amount(kind: u16) -> Option<u16> {
    Some(match kind {
        DRILL_KIND | REMOTE_BOMB_KIND => 3,
        _ => return None,
    })
}

/// Remaining active item charges from KR `item_kinds.json` `f160`:
/// Oxygen(144)=1, Potion(147)=3, Nitro(153)=3, Fuel(154)=1, HollowBomb(155)=3, CookieRoller(157)=1.
pub(crate) fn f1b_extra_active_pickup_amount(kind: u16) -> Option<u16> {
    Some(match kind {
        OXYGEN_KIND | FUEL_KIND | COOKIE_ROLLER_KIND => 1,
        POTION_KIND | NITRO_KIND | HOLLOW_BOMB_KIND => 3,
        _ => return None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item {
    pub index: u32,
    pub row: u8,
    pub column: u8,
    pub kind: u16,
}
impl Item {
    fn within_grid(&self, (width, height): (u8, u8)) -> bool {
        self.row < height && self.column < width
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Catalog {
    grid: (u8, u8),
    floor: BTreeMap<u32, Item>,
    hidden: BTreeMap<u32, Item>,
}
impl Default for Catalog {
    fn default() -> Self {
        Self {
            grid: STANDARD_SIZE,
            floor: BTreeMap::new(),
            hidden: BTreeMap::new(),
        }
    }
}
impl Catalog {
    /// Build a deterministic per-round variant without changing fixed cells,
    /// hidden coordinates, indices, or the item histogram. This is deliberately
    /// narrower than a weighted BnbEmu draw until the original KR pool weights
    /// are measured.
    pub(crate) fn seeded_variant(&self, seed: u64) -> Self {
        let mut variant = self.clone();
        let mut kinds: Vec<u16> = variant.hidden.values().map(|item| item.kind).collect();
        let mut state = seed;
        for index in (1..kinds.len()).rev() {
            state = splitmix64(state);
            let swap = (state as usize) % (index + 1);
            kinds.swap(index, swap);
        }
        for (item, kind) in variant.hidden.values_mut().zip(kinds) {
            item.kind = kind;
        }
        variant
    }

    /// Deterministic weighted hidden-item variant using **KR 00967** `fx.idx` /
    /// `ItemAttr` weights (never BnbEmu weights). Keeps visible floor cells,
    /// hidden coordinates, and item indices fixed; skips zero-weight entries.
    #[allow(dead_code)]
    pub(crate) fn seeded_weighted_variant(&self, seed: u64, weights: &[(u16, u32)]) -> Self {
        let mut variant = self.clone();
        let pool: Vec<(u16, u32)> = weights
            .iter()
            .copied()
            .filter(|&(_, weight)| weight > 0)
            .collect();
        let total: u64 = pool.iter().map(|&(_, weight)| u64::from(weight)).sum();
        if total == 0 {
            return variant;
        }
        let mut state = seed;
        for item in variant.hidden.values_mut() {
            state = splitmix64(state);
            let mut pick = state % total;
            for &(kind, weight) in &pool {
                let w = u64::from(weight);
                if pick < w {
                    item.kind = kind;
                    break;
                }
                pick -= w;
            }
        }
        variant
    }

    /// Encode the catalog back to the measured floor582 envelope so the client
    /// renders the same server-authoritative kinds used for claims.
    pub(crate) fn to_floor_body(&self) -> io::Result<Vec<u8>> {
        let mut inner = Vec::new();
        for items in [&self.floor, &self.hidden] {
            let count = u16::try_from(items.len())
                .map_err(|_| io::Error::other("floor catalog item count overflow"))?;
            inner.extend_from_slice(&count.to_le_bytes());
            for item in items.values() {
                inner.extend_from_slice(&item.index.to_le_bytes());
                inner.extend([item.row, item.column]);
                inner.extend_from_slice(&u32::from(item.kind).to_le_bytes());
            }
        }
        inner.extend_from_slice(&0u16.to_le_bytes());
        let stream = kr_wire::kr00967::custom_map::encode_smart_stream_18_raw(&inner)?;
        let mut body =
            kr_wire::write_uint(stream.len() as u64, Width::U32).map_err(io::Error::other)?;
        body.extend(kr_wire::kr00967::encode_bytes(&stream)?);
        Ok(body)
    }

    /// Reject floor kinds that require an opt-in policy before serving them.
    pub(crate) fn validate_stat_policy(&self, policy: Policy) -> io::Result<()> {
        if !policy.allows(5)
            && self
                .floor
                .values()
                .chain(self.hidden.values())
                .any(|item| item.kind == 5)
        {
            return Err(io::Error::other(
                "MaxPower floor requires measured character-item policy",
            ));
        }
        if !policy.punch()
            && self
                .floor
                .values()
                .chain(self.hidden.values())
                .any(|item| item.kind == 4)
        {
            return Err(io::Error::other(
                "Punch floor requires measured Punch policy",
            ));
        }
        if !policy.shoe()
            && self
                .floor
                .values()
                .chain(self.hidden.values())
                .any(|item| item.kind == 3)
        {
            return Err(io::Error::other("Shoe floor requires measured Shoe policy"));
        }
        if !policy.f1b_extended()
            && self
                .floor
                .values()
                .chain(self.hidden.values())
                .any(|item| f1b_pickup_amount(item.kind).is_some())
        {
            return Err(io::Error::other("extended item floor requires F1-b opt-in"));
        }
        if !policy.f1b_aux()
            && self
                .floor
                .values()
                .chain(self.hidden.values())
                .any(|item| f1b_aux_pickup_amount(item.kind).is_some())
        {
            return Err(io::Error::other("aux item floor requires F1-b aux opt-in"));
        }
        if !policy.f1b_remote_sensor()
            && self
                .floor
                .values()
                .chain(self.hidden.values())
                .any(|item| f1b_remote_sensor_pickup_amount(item.kind).is_some())
        {
            return Err(io::Error::other(
                "Sensor/Shield floor requires F1-b remote-sensor opt-in",
            ));
        }
        if !policy.f1b_remote_drill()
            && self
                .floor
                .values()
                .chain(self.hidden.values())
                .any(|item| f1b_remote_drill_pickup_amount(item.kind).is_some())
        {
            return Err(io::Error::other(
                "RemoteBomb/Drill floor requires F1-b remote-drill opt-in",
            ));
        }
        if !policy.f1b_extra_active()
            && self
                .floor
                .values()
                .chain(self.hidden.values())
                .any(|item| f1b_extra_active_pickup_amount(item.kind).is_some())
        {
            return Err(io::Error::other(
                "extra active item floor requires full-game item policy",
            ));
        }
        if !policy.f1d_vehicles() && self.floor.values().any(|item| is_vehicle_kind(item.kind)) {
            return Err(io::Error::other("vehicle floor requires F1-d opt-in"));
        }
        if !policy.f1d_all_ships()
            && self
                .floor
                .values()
                .chain(self.hidden.values())
                .any(|item| is_extra_ship_kind(item.kind))
        {
            return Err(io::Error::other(
                "extra ship floor requires F1-d all-ships opt-in",
            ));
        }
        Ok(())
    }
    pub(crate) fn validate_needle(&self, enabled: bool) -> io::Result<()> {
        let count = self
            .floor
            .values()
            .chain(self.hidden.values())
            .filter(|i| i.kind == 145)
            .count();
        if count > 1 || (count > 0 && !enabled) {
            return Err(io::Error::other(
                "needle floor requires enabled one-per-round policy",
            ));
        }
        Ok(())
    }
    pub(crate) fn visible_basic_items(&self) -> impl Iterator<Item = (u32, u8, u8, u16)> + '_ {
        self.visible_items().filter(|item| item.3 <= 2)
    }
    pub(crate) fn visible_items(&self) -> impl Iterator<Item = (u32, u8, u8, u16)> + '_ {
        self.floor
            .values()
            .map(|item| (item.index, item.row, item.column, item.kind))
    }
    pub(crate) fn hidden_items(&self) -> impl Iterator<Item = (u32, u8, u8, u16)> + '_ {
        self.hidden
            .values()
            .map(|item| (item.index, item.row, item.column, item.kind))
    }
    /// Decode only the measured raw (tag0) serialized582 branch.
    pub fn from_floor(body: &[u8]) -> io::Result<Self> {
        Self::from_floor_for_grid(body, crate::terrain::STANDARD_SIZE)
    }

    pub(crate) fn from_custom_map_blocks(
        width: u8,
        height: u8,
        block_cells: &[(u8, u8)],
    ) -> io::Result<(Self, Vec<u8>)> {
        let grid = (width, height);
        let mut hidden = BTreeMap::new();
        let mut inner = Vec::with_capacity(6 + 16 * 10);
        inner.extend_from_slice(&0u16.to_le_bytes()); // group 0: 0 open floor items
        let count = block_cells.len().min(16);
        inner.extend_from_slice(&(count as u16).to_le_bytes()); // group 1: hidden in blocks
        for (idx, &(column, row)) in block_cells.iter().take(count).enumerate() {
            let index = (idx + 1) as u32;
            let kind = (idx % 3) as u16; // 0=Bomb, 1=Fire, 2=Roller
            let item = Item {
                index,
                row,
                column,
                kind,
            };
            if !item.within_grid(grid) {
                return Err(io::Error::other("custom map pickup out of bounds"));
            }
            inner.extend_from_slice(&index.to_le_bytes());
            inner.push(row);
            inner.push(column);
            inner.extend_from_slice(&u32::from(kind).to_le_bytes());
            hidden.insert(index, item);
        }
        inner.extend_from_slice(&0u16.to_le_bytes()); // group 2: 0
        let stream = kr_wire::kr00967::custom_map::encode_smart_stream_18_raw(&inner)?;
        let mut body =
            kr_wire::write_uint(stream.len() as u64, Width::U32).map_err(io::Error::other)?;
        body.extend(kr_wire::kr00967::encode_bytes(&stream)?);
        Ok((
            Self {
                grid,
                floor: BTreeMap::new(),
                hidden,
            },
            body,
        ))
    }

    pub(crate) fn from_floor_for_grid(body: &[u8], grid: (u8, u8)) -> io::Result<Self> {
        let err = || io::Error::other("unsupported measured floor582 catalog");
        if !matches!(grid, STANDARD_SIZE | BIG_BATTLE_SIZE) || !(16..=4096).contains(&body.len()) {
            return Err(err());
        }
        let size = read_uint(&body[..4], Width::U32).map_err(io::Error::other)? as usize;
        if size != body.len() - 4 {
            return Err(err());
        }
        let stream = crate::lobby::decode_bytes(&body[4..])?;
        if stream.len() < 12
            || stream[0] != 0x18
            || stream[5] != 0
            || u32::from_le_bytes(stream[1..5].try_into().expect("bounded")) as usize
                != stream.len() - 5
        {
            return Err(err());
        }
        let mut at = 6;
        let mut result = Self {
            grid,
            ..Self::default()
        };
        let mut indices = BTreeSet::new();
        for group in 0..3 {
            let count = stream.get(at..at + 2).ok_or_else(err)?;
            let count = u16::from_le_bytes(count.try_into().expect("bounded")) as usize;
            at += 2;
            if count > 64 || (group == 2 && count != 0) {
                return Err(err());
            }
            for _ in 0..count {
                let row = stream.get(at..at + 10).ok_or_else(err)?;
                at += 10;
                let index = u32::from_le_bytes(row[..4].try_into().expect("bounded"));
                let kind =
                    u16::try_from(u32::from_le_bytes(row[6..10].try_into().expect("bounded")))
                        .map_err(|_| err())?;
                let item = Item {
                    index,
                    row: row[4],
                    column: row[5],
                    kind,
                };
                if !item.within_grid(grid)
                    || !(crate::item_scope::kept_kind(u32::from(kind))
                        || f1b_pickup_amount(kind).is_some()
                        || f1b_aux_pickup_amount(kind).is_some()
                        || f1b_remote_sensor_pickup_amount(kind).is_some()
                        || f1b_remote_drill_pickup_amount(kind).is_some()
                        || f1b_extra_active_pickup_amount(kind).is_some()
                        || (group == 0 && is_any_vehicle_kind(kind)))
                    || !indices.insert(index)
                    || indices.len() > 64
                {
                    return Err(err());
                }
                if group == 0 {
                    result.floor.insert(index, item);
                } else {
                    result.hidden.insert(index, item);
                }
            }
        }
        if at != stream.len() {
            return Err(err());
        }
        Ok(result)
    }
}

fn splitmix64(state: u64) -> u64 {
    let mut z = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
#[derive(Clone, Debug)]
pub(crate) struct Request {
    context: u8,
    slot: u8,
    item: Item,
    // A latched client logical counter, not a server timestamp or serial.
    client_tick: u32,
    key: u32,
}
impl Request {
    pub fn parse(body: &[u8]) -> io::Result<Self> {
        if body.len() != 19 {
            return Err(io::Error::other("pickup124 size"));
        }
        let widths = [
            Width::U8,
            Width::U8,
            Width::U8,
            Width::U8,
            Width::U32,
            Width::U16,
            Width::U32,
            Width::U32,
            Width::U8,
        ];
        let lengths = [1, 1, 1, 1, 4, 2, 4, 4, 1];
        let mut at = 0;
        let mut v = Vec::new();
        for (w, n) in widths.into_iter().zip(lengths) {
            v.push(read_uint(&body[at..at + n], w).map_err(io::Error::other)?);
            at += n;
        }
        if v[8] != 0 {
            return Err(io::Error::other("unsupported pickup124 flag"));
        }
        Ok(Self {
            context: v[0] as u8,
            slot: v[1] as u8,
            item: Item {
                index: v[4] as u32,
                row: v[2] as u8,
                column: v[3] as u8,
                kind: v[5] as u16,
            },
            client_tick: v[6] as u32,
            key: v[7] as u32,
        })
    }
    pub fn kind(&self) -> u16 {
        self.item.kind
    }
    pub fn row(&self) -> u8 {
        self.item.row
    }
    pub fn column(&self) -> u8 {
        self.item.column
    }
    pub(crate) fn within_grid(&self, grid: (u8, u8)) -> bool {
        self.item.within_grid(grid)
    }
    pub fn confirmation(&self) -> io::Result<Vec<u8>> {
        if let Some(amount) = lucci_value(self.item.kind) {
            return kr_wire::kr00967::pickup165_lucci(
                self.context,
                self.slot,
                self.item.row,
                self.item.column,
                self.item.index,
                self.item.kind,
                amount,
            );
        }
        kr_wire::kr00967::pickup165(
            self.context,
            self.slot,
            self.item.row,
            self.item.column,
            self.item.index,
            self.item.kind,
        )
    }
    pub fn decision(&self, reason: &'static str) -> Decision {
        Decision {
            accepted: matches!(
                reason,
                "accepted_floor" | "accepted_death_drop" | "accepted_airplane_drop"
            ),
            reason,
            index: self.item.index,
            slot: self.slot,
            client_tick: self.client_tick,
            row: self.item.row,
            column: self.item.column,
            has_clearance: None,
        }
    }
}
#[derive(Debug, Serialize)]
pub(crate) struct Decision {
    pub accepted: bool,
    pub(crate) reason: &'static str,
    pub(crate) index: u32,
    pub(crate) slot: u8,
    pub(crate) client_tick: u32,
    pub(crate) row: u8,
    pub(crate) column: u8,
    pub(crate) has_clearance: Option<bool>,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct Round {
    generation: Option<u64>,
    key: u32,
    catalog: Catalog,
    consumed: BTreeSet<u32>,
    /// Active death-dropped items forwarded via KR 00967 `S->C 170/sub19`
    /// (`qa1230-death-drop-capture-r8` proved `CA.exe` reuses the original
    /// `Floor582` `item_index` with its new `(row, col)` drop cell).
    /// Cleared on `begin()`/`finish()` so drops remain strictly generation-fenced.
    dropped: BTreeMap<u32, Item>,
    /// Active airplane-dropped items (`S->C 199`/`662` `CGOItemBird`).
    /// Strictly separated from static `Floor582` items and cleared every round.
    air_dropped: BTreeMap<u32, Item>,
    revealed_cells: BTreeSet<(u8, u8)>,
    inventory: BTreeMap<(Membership, u16), InventoryCredit>,
    action_charges: BTreeMap<(Membership, u16), u16>,
    placed_cells: BTreeMap<(u8, u8), u8>,
    mounted_vehicles: BTreeMap<Membership, u16>,
    lucci_by_slot: BTreeMap<u8, u32>,
}
#[derive(Clone, Debug, Default)]
struct InventoryCredit {
    count: u16,
    last_pickup_tick: u32,
}
impl Round {
    pub fn begin(generation: u64, catalog: &Catalog) -> io::Result<Self> {
        Ok(Self {
            generation: Some(generation),
            key: crate::room::wire_key(generation)?,
            catalog: catalog.clone(),
            ..Self::default()
        })
    }
    pub fn finish(&mut self) {
        self.generation = None;
        self.catalog = Catalog::default();
        self.consumed.clear();
        self.dropped.clear();
        self.air_dropped.clear();
        self.revealed_cells.clear();
        self.inventory.clear();
        self.action_charges.clear();
        self.placed_cells.clear();
        self.mounted_vehicles.clear();
        self.lucci_by_slot.clear();
    }
    /// Decode `(row, col, index, kind)` entries from a validated KR 00967 `S->C 170/sub19`
    /// peer payload (`[..6]` hdr, `[6..10]` len, `[10..]` encoded stream `[24, len, 0, contact_u32, count_u8, count*(r, c, idx_u32, kind_u16)]`).
    pub(crate) fn decode_death_drops_170(forward: &[u8]) -> Vec<(u8, u8, u32, u16)> {
        if forward.len() < 14 {
            return Vec::new();
        }
        let Ok(stream) = kr_wire::kr00967::decode_bytes(&forward[10..]) else {
            return Vec::new();
        };
        if stream.len() < 11 || stream[0] != 24 || stream[5] != 0 {
            return Vec::new();
        }
        let count = usize::from(stream[10]);
        let tail = &stream[11..];
        if tail.len() != count * 8 {
            return Vec::new();
        }
        tail.as_chunks::<8>()
            .0
            .iter()
            .map(|e| {
                (
                    e[0],
                    e[1],
                    u32::from_le_bytes([e[2], e[3], e[4], e[5]]),
                    u16::from_le_bytes([e[6], e[7]]),
                )
            })
            .collect()
    }
    /// Allocate a fresh dynamic item index guaranteed not to collide with static
    /// floor/hidden catalog indices or previously tracked dynamic drops.
    pub(crate) fn next_dynamic_index(&self, start_min: u32) -> u32 {
        let mut next = start_min.max(5_000);
        for k in self
            .catalog
            .floor
            .keys()
            .chain(self.catalog.hidden.keys())
            .chain(self.consumed.iter())
            .chain(self.dropped.keys())
            .chain(self.air_dropped.keys())
        {
            next = next.max(k.saturating_add(1));
        }
        next
    }
    /// True if any unconsumed floor, hidden, death-dropped, or airplane-dropped item
    /// currently occupies `(row, column)`.
    pub(crate) fn is_cell_occupied(&self, row: u8, column: u8) -> bool {
        self.catalog.floor.iter().any(|(idx, item)| {
            !self.consumed.contains(idx) && (item.row, item.column) == (row, column)
        }) || self
            .catalog
            .hidden
            .values()
            .any(|item| (item.row, item.column) == (row, column))
            || self
                .dropped
                .values()
                .any(|item| (item.row, item.column) == (row, column))
            || self
                .air_dropped
                .values()
                .any(|item| (item.row, item.column) == (row, column))
    }
    /// Register dynamic airplane-dropped items (`S->C 199`/`662`) for one-shot
    /// claim via `C->S 124`. Rejects colliding indices or out-of-bounds cells.
    pub(crate) fn register_airplane_drops(
        &mut self,
        generation: u64,
        drops: impl IntoIterator<Item = (u8, u8, u32, u16)>,
    ) {
        if self.generation != Some(generation) {
            return;
        }
        let (width, height) = self.catalog.grid;
        for (row, column, index, kind) in drops {
            if row >= height
                || column >= width
                || self.catalog.floor.contains_key(&index)
                || self.catalog.hidden.contains_key(&index)
                || self.consumed.contains(&index)
                || self.dropped.contains_key(&index)
                || self.air_dropped.contains_key(&index)
            {
                continue;
            }
            self.air_dropped.insert(
                index,
                Item {
                    index,
                    row,
                    column,
                    kind,
                },
            );
        }
    }
    /// Register KR 00967 death-dropped items from `S->C 170/sub19` for one-shot
    /// re-claim via `C->S 124`. Only admits `index` values already consumed in
    /// the current round whose `kind` matches the floor/hidden catalog, preventing
    /// spoofed or duplicated drops.
    #[cfg(test)]
    pub(crate) fn register_death_drops(
        &mut self,
        generation: u64,
        drops: impl IntoIterator<Item = (u8, u8, u32, u16)>,
    ) {
        let no_bombs = BTreeSet::new();
        self.register_death_drops_checked(generation, false, None, &no_bombs, None, drops);
    }
    /// Strict death-drop registration matching BnbEmu / KR 00967 rules:
    /// - disabled in Monster mode (`is_monster_mode == true`);
    /// - rejects `index >= MAX_CLIENT_ITEM_INDEX` (`CA.exe` `0x01190470` lacks bounds
    ///   checks while `0x01190980`/`0x011904e0` require `< 0x3e8`);
    /// - rejects out-of-bounds, `death_cell`, walls/boxes (`terrain_kinds != 0`),
    ///   cells occupied by any floor/hidden/dropped/airplane item (also deduplicating
    ///   coordinates within the same batch), active bombs, and placed obstacles;
    /// - still admits only `index` values already consumed in `generation` whose
    ///   `kind` matches the original floor/hidden catalog.
    pub(crate) fn register_death_drops_checked(
        &mut self,
        generation: u64,
        is_monster_mode: bool,
        terrain_kinds: Option<&[u8]>,
        active_bombs: &BTreeSet<(u8, u8)>,
        death_cell: Option<(u8, u8)>,
        drops: impl IntoIterator<Item = (u8, u8, u32, u16)>,
    ) {
        if self.generation != Some(generation) || is_monster_mode {
            return;
        }
        let (width, height) = self.catalog.grid;
        for (row, column, index, kind) in drops {
            if index >= MAX_CLIENT_ITEM_INDEX {
                continue;
            }
            if row >= height || column >= width {
                continue;
            }
            if death_cell == Some((row, column)) {
                continue;
            }
            if !self.consumed.contains(&index) || self.dropped.contains_key(&index) {
                continue;
            }
            if let Some(kinds) = terrain_kinds {
                let cell_idx = usize::from(row) * usize::from(width) + usize::from(column);
                if kinds.get(cell_idx) != Some(&0) {
                    continue;
                }
            }
            if self.is_cell_occupied(row, column)
                || active_bombs.contains(&(row, column))
                || self.placed_cells.contains_key(&(row, column))
            {
                continue;
            }
            let expected_kind = self
                .catalog
                .floor
                .get(&index)
                .or_else(|| self.catalog.hidden.get(&index))
                .map(|item| item.kind);
            if expected_kind != Some(kind) {
                continue;
            }
            self.dropped.insert(
                index,
                Item {
                    index,
                    row,
                    column,
                    kind,
                },
            );
        }
    }
    /// p97b/o8: Keep the active mount across claims, except KR 1370710 (`MonS2Tank 53 -> 54`).
    pub(crate) fn mount_vehicle(&mut self, member: Membership, kind: u16) {
        debug_assert!(is_any_vehicle_kind(kind));
        match self.mounted_vehicles.get_mut(&member) {
            None => {
                self.mounted_vehicles.insert(member, kind);
            }
            Some(current) if *current == MON_S2_TANK_KIND && kind == MON_S2_UPGRADE_TANK_KIND => {
                *current = kind;
            }
            Some(_) => {}
        }
    }
    pub(crate) fn dismount_vehicle(&mut self, member: Membership) -> Option<u16> {
        self.mounted_vehicles.remove(&member)
    }
    #[cfg(test)]
    pub(crate) fn mounted_vehicle(&self, member: Membership) -> Option<u16> {
        self.mounted_vehicles.get(&member).copied()
    }
    /// The room calls this only for accepted first claims, in the same candidate
    /// state published after reservation of every pickup confirmation queue.
    pub(crate) fn credit(&mut self, member: Membership, request: &Request, amount: u16) {
        let credit = self.inventory.entry((member, request.kind())).or_default();
        // At most 64 catalog entries, at most 8 uses per entry.
        credit.count += amount;
        credit.last_pickup_tick = request.client_tick;
        *self
            .action_charges
            .entry((member, request.kind()))
            .or_default() += amount;
        if let Some(value) = lucci_value(request.kind()) {
            let total = self.lucci_by_slot.entry(request.slot).or_default();
            *total = total.saturating_add(value).min(999_999);
        }
    }
    pub(crate) fn lucci_by_slot(&self) -> &BTreeMap<u8, u32> {
        &self.lucci_by_slot
    }
    pub(crate) fn consume_item(
        &mut self,
        round: u64,
        member: Membership,
        kind: u16,
        tick: u32,
    ) -> Result<(), &'static str> {
        if self.generation != Some(round) {
            return Err("inactive_round");
        }
        let credit = self
            .inventory
            .get_mut(&(member, kind))
            .filter(|credit| credit.count > 0)
            .ok_or("scanner_no_charge")?;
        // sub0 carries no proven epoch. Fence reports at/before the current
        // round's accepted pickup tick, using the same serial ordering as life.
        let delta = tick.wrapping_sub(credit.last_pickup_tick);
        if delta == 0 || delta >= 0x8000_0000 {
            return Err("scanner_tick_not_after_pickup");
        }
        credit.count -= 1;
        Ok(())
    }
    pub(crate) fn has_action_charge(&self, round: u64, member: Membership, kind: u16) -> bool {
        self.generation == Some(round)
            && self
                .action_charges
                .get(&(member, kind))
                .is_some_and(|&left| left > 0)
    }
    pub(crate) fn take_action_charge(&mut self, round: u64, member: Membership, kind: u16) -> bool {
        self.take_action_charges(round, member, kind, 1)
    }
    /// Atomically deduct `amount` (>= 1) action charges for `kind` in `round`.
    pub(crate) fn take_action_charges(
        &mut self,
        round: u64,
        member: Membership,
        kind: u16,
        amount: u16,
    ) -> bool {
        if self.generation != Some(round) || amount == 0 {
            return false;
        }
        let Some(left) = self.action_charges.get_mut(&(member, kind)) else {
            return false;
        };
        if *left < amount {
            return false;
        }
        *left -= amount;
        true
    }
    pub(crate) fn take_group11_charge(
        &mut self,
        round: u64,
        member: Membership,
        selector: u8,
    ) -> Option<u16> {
        if self.generation != Some(round) {
            return None;
        }
        match selector {
            1 => self
                .take_action_charge(round, member, BOND_KIND)
                .then_some(BOND_KIND),
            2 => self
                .take_action_charge(round, member, TRAP_KIND)
                .then_some(TRAP_KIND),
            3 => (BANANA1_KIND..=BANANA8_KIND)
                .find(|&kind| self.take_action_charge(round, member, kind)),
            4 => self
                .take_action_charge(round, member, PIN_KIND)
                .then_some(PIN_KIND),
            _ => None,
        }
    }
    pub(crate) fn refund_action_charge(&mut self, member: Membership, kind: u16) {
        *self.action_charges.entry((member, kind)).or_default() += 1;
    }
    pub(crate) fn place_cell(
        &mut self,
        round: u64,
        row: u8,
        col: u8,
        kind_flags: u8,
    ) -> Result<(), &'static str> {
        if self.generation != Some(round) {
            return Err("inactive_round");
        }
        if row >= 13 || col >= 15 {
            return Err("cell_out_of_bounds");
        }
        if self.placed_cells.contains_key(&(row, col)) {
            return Err("cell_already_occupied");
        }
        self.placed_cells.insert((row, col), kind_flags);
        Ok(())
    }
    pub(crate) fn trigger_cell(&mut self, round: u64, row: u8, col: u8) -> u8 {
        if self.generation != Some(round) || row >= 13 || col >= 15 {
            return 0;
        }
        let Some(&kind_flags) = self.placed_cells.get(&(row, col)) else {
            return 0;
        };
        let selector = kind_flags & 0x0f;
        if matches!(selector, 1 | 2 | 3 | 7) {
            self.placed_cells.remove(&(row, col));
            1
        } else if selector == 4 {
            1
        } else {
            0
        }
    }
    #[cfg(test)]
    pub(crate) fn placed_cell(&self, row: u8, col: u8) -> Option<u8> {
        self.placed_cells.get(&(row, col)).copied()
    }
    #[cfg(test)]
    pub(crate) fn inventory_count(&self, member: Membership, kind: u16) -> u16 {
        self.inventory
            .get(&(member, kind))
            .map_or(0, |credit| credit.count)
    }
    /// Mutate only the candidate model. Caller reserves ALL recipient queues
    /// before publishing this consumed set, under the same room owner lock.
    pub fn reveal(&mut self, generation: u64, row: u8, column: u8) -> bool {
        let (width, height) = self.catalog.grid;
        if self.generation != Some(generation) || row >= height || column >= width {
            return false;
        }
        let ids: Vec<_> = self
            .catalog
            .hidden
            .values()
            .filter(|item| (item.row, item.column) == (row, column))
            .map(|item| item.index)
            .collect();
        if ids.is_empty() {
            return false;
        }
        self.revealed_cells.insert((row, column));
        for id in ids {
            let item = self.catalog.hidden.remove(&id).expect("matchedhidden");
            self.catalog.floor.insert(id, item);
        }
        true
    }
    pub fn hidden_cell(&self, row: u8, column: u8) -> bool {
        self.revealed_cells.contains(&(row, column))
            || self
                .catalog
                .hidden
                .values()
                .any(|item| (item.row, item.column) == (row, column))
    }
    pub fn claim(&mut self, generation: u64, bound_slot: u8, request: &Request) -> Decision {
        let reason = if self.generation != Some(generation) {
            "inactive_round"
        } else if request.key != self.key {
            "round_key_mismatch"
        } else if request.slot != bound_slot {
            "slot_mismatch"
        } else if request.context != 0 {
            "context_mismatch"
        } else if self.air_dropped.get(&request.item.index) == Some(&request.item)
            && request.within_grid(self.catalog.grid)
        {
            self.air_dropped.remove(&request.item.index);
            self.consumed.insert(request.item.index);
            "accepted_airplane_drop"
        } else if self.dropped.get(&request.item.index) == Some(&request.item)
            && request.within_grid(self.catalog.grid)
        {
            self.dropped.remove(&request.item.index);
            "accepted_death_drop"
        } else if self.catalog.hidden.contains_key(&request.item.index) {
            "hidden_unrevealed"
        } else if !request.within_grid(self.catalog.grid)
            || self.catalog.floor.get(&request.item.index) != Some(&request.item)
        {
            "catalog_mismatch"
        } else if self.consumed.contains(&request.item.index) {
            "already_consumed"
        } else {
            self.consumed.insert(request.item.index);
            "accepted_floor"
        };
        request.decision(reason)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn f1_catalog(row: u8, column: u8, kind: u16, hidden: bool) -> Catalog {
        let item = BTreeMap::from([(
            0,
            Item {
                index: 0,
                row,
                column,
                kind,
            },
        )]);
        if hidden {
            Catalog {
                hidden: item,
                ..Catalog::default()
            }
        } else {
            Catalog {
                floor: item,
                ..Catalog::default()
            }
        }
    }
    pub(crate) fn punch_catalog() -> Catalog {
        Catalog {
            floor: BTreeMap::from([(
                18,
                Item {
                    index: 18,
                    row: 5,
                    column: 3,
                    kind: 4,
                },
            )]),
            ..Catalog::default()
        }
    }
    #[test]
    fn punch_catalog_requires_explicit_policy_and_does_not_enable_shoe() {
        let catalog = punch_catalog();
        assert!(catalog.validate_stat_policy(Policy::Disabled).is_err());
        assert!(
            catalog
                .validate_stat_policy(Policy::ReportDerivedBasic)
                .is_err()
        );
        assert!(
            catalog
                .validate_stat_policy(Policy::ReportDerivedPunch)
                .is_ok()
        );
        assert!(Policy::ReportDerivedPunch.allows(4));
        assert!(!Policy::ReportDerivedPunch.allows(3));
    }
    pub(crate) fn shoe_catalog() -> Catalog {
        Catalog {
            floor: BTreeMap::from([(
                17,
                Item {
                    index: 17,
                    row: 4,
                    column: 3,
                    kind: 3,
                },
            )]),
            ..Catalog::default()
        }
    }
    #[test]
    fn shoe_floor_and_hidden_require_opt_in_without_changing_existing_policies() {
        let mut catalog = shoe_catalog();
        for hidden in [false, true] {
            if hidden {
                catalog.hidden = std::mem::take(&mut catalog.floor);
            }
            for policy in [
                Policy::Disabled,
                Policy::ReportDerivedBasic,
                Policy::ReportDerivedPunch,
            ] {
                assert!(!policy.allows(3));
                assert!(catalog.validate_stat_policy(policy).is_err());
            }
            assert!(Policy::ReportDerivedShoePunch.allows(3));
            assert!(Policy::ReportDerivedShoePunch.allows(4));
            assert!(
                catalog
                    .validate_stat_policy(Policy::ReportDerivedShoePunch)
                    .is_ok()
            );
        }
    }
    pub(crate) fn catalog() -> Catalog {
        Catalog {
            grid: STANDARD_SIZE,
            floor: BTreeMap::from([(
                17,
                Item {
                    index: 17,
                    row: 4,
                    column: 3,
                    kind: 2,
                },
            )]),
            hidden: BTreeMap::from([(
                27,
                Item {
                    index: 27,
                    row: 2,
                    column: 3,
                    kind: 0,
                },
            )]),
        }
    }

    #[test]
    fn seeded_layout_is_deterministic_and_preserves_hidden_shape_and_histogram() {
        let mut source = catalog();
        source.hidden = [
            (27, (2, 3, 0)),
            (28, (3, 4, 1)),
            (29, (5, 6, 2)),
            (30, (7, 8, 0)),
        ]
        .into_iter()
        .map(|(index, (row, column, kind))| {
            (
                index,
                Item {
                    index,
                    row,
                    column,
                    kind,
                },
            )
        })
        .collect();
        let first = source.seeded_variant(7);
        assert_eq!(first, source.seeded_variant(7));
        assert_ne!(first, source.seeded_variant(8));
        let histogram = |catalog: &Catalog| {
            catalog
                .hidden
                .values()
                .fold(BTreeMap::new(), |mut counts, item| {
                    *counts.entry(item.kind).or_insert(0usize) += 1;
                    counts
                })
        };
        assert_eq!(histogram(&source), histogram(&first));
        for (index, item) in &source.hidden {
            let resolved = &first.hidden[index];
            assert_eq!(
                (item.index, item.row, item.column),
                (resolved.index, resolved.row, resolved.column)
            );
        }
        let encoded = first.to_floor_body().unwrap();
        assert_eq!(Catalog::from_floor(&encoded).unwrap(), first);
    }
    fn request() -> Request {
        Request {
            context: 0,
            slot: 0,
            item: Item {
                index: 17,
                row: 4,
                column: 3,
                kind: 2,
            },
            client_tick: 23,
            key: 12346,
        }
    }
    #[test]
    fn reveal_moves_only_current_matching_hidden_cell_and_reset_clears_it() {
        let mut round = Round::begin(1, &catalog()).unwrap();
        let mut hidden = request();
        hidden.item = Item {
            index: 27,
            row: 2,
            column: 3,
            kind: 0,
        };
        assert_eq!(round.claim(1, 0, &hidden).reason, "hidden_unrevealed");
        assert!(!round.reveal(2, 2, 3));
        assert!(!round.reveal(1, 3, 3));
        assert!(round.reveal(1, 2, 3));
        assert!(round.hidden_cell(2, 3));
        assert!(!round.reveal(1, 2, 3));
        assert!(round.claim(1, 0, &hidden).accepted);
        assert!(!round.claim(1, 0, &hidden).accepted);
        let mut reset = Round::begin(2, &catalog()).unwrap();
        hidden.key += 1;
        assert_eq!(reset.claim(2, 0, &hidden).reason, "hidden_unrevealed");
        reset.finish();
        assert!(!reset.reveal(2, 2, 3));
    }
    #[test]
    fn wrong_claims_never_reserve_index_and_only_one_bound_winner() {
        let mut round = Round::begin(1, &catalog()).unwrap();
        let good = request();
        let mut bad = good.clone();
        bad.key -= 1;
        assert_eq!(round.claim(1, 0, &bad).reason, "round_key_mismatch");
        assert_eq!(round.claim(1, 1, &good).reason, "slot_mismatch");
        let mut bad = good.clone();
        bad.context = 1;
        assert_eq!(round.claim(1, 0, &bad).reason, "context_mismatch");
        for bad_item in [
            Item {
                index: 17,
                row: 3,
                column: 3,
                kind: 2,
            },
            Item {
                index: 17,
                row: 4,
                column: 4,
                kind: 2,
            },
            Item {
                index: 17,
                row: 4,
                column: 3,
                kind: 1,
            },
            Item {
                index: 999,
                row: 4,
                column: 3,
                kind: 2,
            },
            Item {
                index: 27,
                row: 2,
                column: 3,
                kind: 0,
            },
        ] {
            let mut bad = good.clone();
            bad.item = bad_item;
            assert!(!round.claim(1, 0, &bad).accepted);
        }
        assert!(round.claim(1, 0, &good).accepted);
        let mut other = good.clone();
        other.slot = 1;
        assert_eq!(round.claim(1, 1, &other).reason, "already_consumed");
        assert_eq!(round.claim(1, 0, &good).reason, "already_consumed");
    }
    #[test]
    fn finish_and_new_generation_do_not_reuse_old_claim_or_key() {
        let mut round = Round::begin(1, &catalog()).unwrap();
        let good = request();
        assert!(round.claim(1, 0, &good).accepted);
        round.finish();
        assert_eq!(round.claim(1, 0, &good).reason, "inactive_round");
        let mut round = Round::begin(2, &catalog()).unwrap();
        assert_eq!(round.claim(1, 0, &good).reason, "inactive_round");
        assert_eq!(round.claim(2, 0, &good).reason, "round_key_mismatch");
        let mut current = good.clone();
        current.key += 1;
        current.client_tick = 0;
        assert!(round.claim(2, 0, &current).accepted);
    }
    #[test]
    fn raw_floor_catalog_rejects_bad_envelope_duplicates_hidden_and_trailing_bytes() {
        fn packet(groups: [Vec<(u32, u8, u8, u32)>; 3]) -> Vec<u8> {
            let mut inner = Vec::new();
            for g in groups {
                inner.extend((g.len() as u16).to_le_bytes());
                for (i, r, c, k) in g {
                    inner.extend(i.to_le_bytes());
                    inner.extend([r, c]);
                    inner.extend(k.to_le_bytes());
                }
            }
            let mut stream = vec![0x18];
            stream.extend(((inner.len() + 1) as u32).to_le_bytes());
            stream.push(0);
            stream.extend(inner);
            let mut b = write_uint(stream.len() as u64, Width::U32).unwrap();
            let mut at = 0;
            while at < stream.len() {
                let (n, w) = if stream.len() - at >= 4 {
                    (4, Width::U32)
                } else if stream.len() - at >= 2 {
                    (2, Width::U16)
                } else {
                    (1, Width::U8)
                };
                let mut raw = [0u8; 8];
                raw[..n].copy_from_slice(&stream[at..at + n]);
                let v = u64::from_le_bytes(raw);
                b.extend(write_uint(v, w).unwrap());
                at += n;
            }
            b
        }
        let p = packet([vec![(17, 4, 3, 2)], vec![(27, 2, 3, 0)], vec![]]);
        let cat = Catalog::from_floor(&p).unwrap();
        assert_eq!(cat.floor.len(), 1);
        assert_eq!(cat.hidden.len(), 1);
        assert!(!cat.floor.contains_key(&27));
        for groups in [
            [vec![(17, 4, 3, 5)], vec![], vec![]],
            [vec![], vec![(17, 4, 3, 5)], vec![]],
        ] {
            let maxpower = Catalog::from_floor(&packet(groups)).unwrap();
            assert!(maxpower.validate_stat_policy(Policy::Disabled).is_err());
            assert!(
                maxpower
                    .validate_stat_policy(Policy::ReportDerivedBasic)
                    .is_ok()
            );
        }
        for groups in [
            [vec![(17, 4, 3, 3)], vec![], vec![]],
            [vec![], vec![(17, 4, 3, 3)], vec![]],
        ] {
            let shoe = Catalog::from_floor(&packet(groups)).unwrap();
            assert!(
                shoe.validate_stat_policy(Policy::ReportDerivedBasic)
                    .is_err()
            );
            assert!(
                shoe.validate_stat_policy(Policy::ReportDerivedPunch)
                    .is_err()
            );
            assert!(
                shoe.validate_stat_policy(Policy::ReportDerivedShoePunch)
                    .is_ok()
            );
        }
        for p in [
            packet([vec![(17, 4, 3, 2), (17, 4, 4, 2)], vec![], vec![]]),
            packet([vec![(17, 13, 3, 2)], vec![], vec![]]),
            packet([vec![(17, 4, 3, 999)], vec![], vec![]]),
            packet([vec![(17, 4, 3, 6)], vec![], vec![]]),
            packet([vec![], vec![], vec![(17, 4, 3, 2)]]),
        ] {
            assert!(Catalog::from_floor(&p).is_err());
        }
        let mut truncated = p.clone();
        truncated.pop();
        assert!(Catalog::from_floor(&truncated).is_err());
        let mut trailing = p;
        trailing.push(0);
        assert!(Catalog::from_floor(&trailing).is_err());
        assert!(Request::parse(&[0; 18]).is_err());
        assert!(Request::parse(&[0; 19]).is_err());

        let full = Policy::ReportDerivedFullGame;
        for kind in [
            0, 3, 4, 5, 40, 44, 45, 53, 54, 66, 149, 150, 151, 152, 230, 331,
        ] {
            assert!(
                full.allows(kind),
                "expected ReportDerivedFullGame to allow {kind}"
            );
        }
        assert!(full.charges_item_use(ItemUseKind::RemoteBomb));
        assert!(full.charges_item_use(ItemUseKind::Drill));
        assert!(full.charges_item_use(ItemUseKind::Sensor));
        assert!(full.charges_item_use(ItemUseKind::Shield));
        assert!(full.charges_item_use(ItemUseKind::Scanner));
        assert!(full.charges_item_use(ItemUseKind::Oxygen));
        assert!(full.charges_item_use(ItemUseKind::Potion));
        assert!(full.charges_item_use(ItemUseKind::Nitro));
        assert!(full.charges_item_use(ItemUseKind::Fuel));
        assert!(full.charges_item_use(ItemUseKind::HollowBomb));
        assert!(full.charges_item_use(ItemUseKind::CookieRoller));
        assert!(!full.charges_item_use(ItemUseKind::Needle));
    }

    #[test]
    fn lucci_pickups_accumulate_item_attr_values_per_slot_and_reset_on_finish() {
        assert_eq!(lucci_value(67), Some(10));
        assert_eq!(lucci_value(68), Some(20));
        assert_eq!(lucci_value(69), Some(50));
        assert_eq!(lucci_value(70), Some(100));
        assert_eq!(lucci_value(71), Some(200));
        assert_eq!(lucci_value(72), Some(500));
        assert_eq!(lucci_value(77), Some(500));
        assert_eq!(lucci_value(SCANNER_KIND), None);

        let mut round = Round::begin(1, &catalog()).unwrap();
        let member = Membership {
            identity: 1,
            connection: 1,
            visit: 1,
        };
        for kind in [67u16, 70, 72, 146] {
            let mut req = request();
            req.slot = 2;
            req.item.kind = kind;
            round.credit(member, &req, 1);
        }
        assert_eq!(round.lucci_by_slot().get(&2), Some(&610));
        round.finish();
        assert!(round.lucci_by_slot().is_empty());
    }

    #[test]
    fn full_game_policy_covers_all_32_map_floor_kinds_and_active_items() {
        let full = Policy::ReportDerivedFullGame;
        // Exact union of all `kind` values in `floor.fixed` / `floor.hidden` across all 373 `*.rules.json` maps.
        let map_kinds: &[u16] = &[
            0, 1, 2, 3, 4, 5, // basic stats
            41, 42, 51, 52, 55, // vehicles & extra ships
            67, 68, 69, 70, 71, 72, // lucci coins & bags
            143, 145, 146, 148, 149, 150, 151, 152, // active items & needle
            224, 225, 226, 227, 228, 229, 230, // group 11 placeables
        ];
        for &kind in map_kinds {
            if kind == 145 {
                continue; // Needle uses life_actions policy
            }
            assert!(
                full.allows(kind),
                "ReportDerivedFullGame must allow map floor kind {kind}"
            );
            let has_amount = matches!(kind, 0..=5)
                || is_any_vehicle_kind(kind)
                || f1b_pickup_amount(kind).is_some()
                || f1b_aux_pickup_amount(kind).is_some()
                || f1b_remote_sensor_pickup_amount(kind).is_some()
                || f1b_remote_drill_pickup_amount(kind).is_some()
                || f1b_extra_active_pickup_amount(kind).is_some();
            assert!(
                has_amount,
                "kind {kind} missing pickup amount/handler bucket"
            );
        }
        // Every non-needle ItemUseKind must be chargeable under ReportDerivedFullGame.
        for use_kind in [
            ItemUseKind::Dart,
            ItemUseKind::Oxygen,
            ItemUseKind::Scanner,
            ItemUseKind::Potion,
            ItemUseKind::Spring,
            ItemUseKind::Drill,
            ItemUseKind::RemoteBomb,
            ItemUseKind::Shield,
            ItemUseKind::Sensor,
            ItemUseKind::Nitro,
            ItemUseKind::Fuel,
            ItemUseKind::HollowBomb,
            ItemUseKind::CookieRoller,
            ItemUseKind::Bond,
            ItemUseKind::Trap,
            ItemUseKind::Pin,
            ItemUseKind::Banana1,
            ItemUseKind::Banana2,
            ItemUseKind::Banana3,
            ItemUseKind::Banana8,
        ] {
            assert!(
                full.charges_item_use(use_kind),
                "ReportDerivedFullGame must charge {use_kind:?}"
            );
        }
    }

    #[test]
    fn trap_group11_charge_decrements_refunds_on_occupied_cell_and_resets() {
        let holder = Membership {
            identity: 1,
            connection: 1,
            visit: 1,
        };
        let mut round = Round::begin(1, &catalog()).unwrap();
        let mut req = request();
        req.item.kind = TRAP_KIND;
        // Pickup grants 2 Trap charges (matches f1b_pickup_amount(TRAP_KIND) == 2).
        let amount = f1b_pickup_amount(TRAP_KIND).unwrap();
        assert_eq!(amount, 2);
        round.credit(holder, &req, amount);
        assert_eq!(
            round.action_charges.get(&(holder, TRAP_KIND)).copied(),
            Some(2)
        );
        // Charge #1 succeeds and places (11, 1).
        assert_eq!(round.take_group11_charge(1, holder, 2), Some(TRAP_KIND));
        assert!(round.place_cell(1, 11, 1, 0x22).is_ok());
        assert_eq!(
            round.action_charges.get(&(holder, TRAP_KIND)).copied(),
            Some(1)
        );
        // Duplicate placement onto occupied (11, 1) fails and refunds back to 1.
        assert_eq!(round.take_group11_charge(1, holder, 2), Some(TRAP_KIND));
        assert!(round.place_cell(1, 11, 1, 0x22).is_err());
        round.refund_action_charge(holder, TRAP_KIND);
        assert_eq!(
            round.action_charges.get(&(holder, TRAP_KIND)).copied(),
            Some(1)
        );
        // Charge #2 onto adjacent empty (11, 0) exhausts to 0.
        assert_eq!(round.take_group11_charge(1, holder, 2), Some(TRAP_KIND));
        assert!(round.place_cell(1, 11, 0, 0x22).is_ok());
        assert_eq!(
            round.action_charges.get(&(holder, TRAP_KIND)).copied(),
            Some(0)
        );
        // 3rd placement attempt is rejected.
        assert_eq!(round.take_group11_charge(1, holder, 2), None);
        // Finish / next round clears charges and placed cells.
        round.finish();
        assert!(round.action_charges.is_empty());
        assert!(round.placed_cells.is_empty());
        let next = Round::begin(2, &catalog()).unwrap();
        assert!(next.action_charges.is_empty());
        assert!(next.placed_cells.is_empty());
        assert_eq!(next.placed_cell(11, 1), None);
        assert_eq!(next.placed_cell(11, 0), None);
    }
}
