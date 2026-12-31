//! Room-owned B2 special-mode & Captain (`room_mode == 12`) live authority.
//!
//! Preserves all existing operator probe contracts while adding live S->C
//! state-sync frames (`212`, `351`, `353`, `357`, `659`, `186`, `207`, `208`, `369`),
//! Coloring bomb-blast tile painting, live objective/timeout settlement, and
//! Captain Mode (`CGOCaptainBomber` `C->S 219` + `S->C 204/205` + instant win).
use super::{Membership, Phase, Room};
use crate::{
    f2_inround_bridge::{Event, F2InRoundBridge, SpecialMode},
    f2_result175_settlement::{
        F2ResultSettlementCoordinator, ParticipantScore, Result175Input, Return180Input,
        ReturnBranch, SettlementMode,
    },
};
use kr_wire::kr00967::{
    RoomTeamSelector,
    f2_inround::{
        CapongCommand231, CapongSync353, CatchTick159, ColoringCommand229, ColoringSync351,
        ComponentEvent186, GumihoCommand236, GumihoSync357, RoleCommand, RoleSync,
        SuperFighterReport256, SuperFighterSync659, ZombieCommand182, ZombieSync212,
    },
    f2_result175,
    f2_special::{
        BulaAction, CaptainEvent219, encode_bula_owner207, encode_bula_score208,
        encode_catch_tail369, encode_coloring_paint351_sub4, encode_coloring_scores351_sub5,
        encode_entity_hp205, encode_entity_state204,
    },
};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::time::{Duration, Instant};

const REPORT_LIMIT: usize = 4096;
const REPORT_BYTES: usize = 4096;
const LIVE_ROUND_DURATION: Duration = Duration::from_secs(90);
const CAPONG_TARGET_SCORE: u32 = 3;
const BULA_TARGET_SCORE: u32 = 5;
const COMPONENT_TARGET_SCORE: u32 = 20;
const CAPTAIN_INITIAL_HP: u32 = 3;

pub type OutgoingPacket = (&'static str, u32, Vec<u8>);

#[derive(Clone, Debug)]
pub(super) struct F2SpecialRound {
    bridge: F2InRoundBridge,
    settlement: F2ResultSettlementCoordinator,
    reports: usize,
    ending_deaths: [u16; 8],
    started_at: Option<Instant>,
    infected_slots: BTreeSet<u8>,
    zombie_team: u8,
    tile_owners: BTreeMap<(u16, u16), u8>,
    capong_scores: (u32, u32),
    bula_scores: (u32, u32),
    component_scores: (u32, u32),
}

#[derive(Clone, Debug)]
pub(super) struct CaptainRound {
    pub captain_by_team: BTreeMap<u8, u8>,
    pub hp_by_slot: BTreeMap<u8, u32>,
}

#[derive(Debug)]
pub struct F2SpecialResult {
    pub rank175: Vec<u8>,
    pub return180: Vec<u8>,
}

pub(crate) struct F2Decision {
    pub round: u64,
    pub sequence: u64,
    pub winner: Option<u8>,
    pub timed_out: bool,
}

impl Room {
    pub fn arm_f2_special_mode(&mut self, round: u64, mode: SpecialMode) -> io::Result<()> {
        self.validate_enable_f2_special_mode_authority()?;
        if matches!(mode, SpecialMode::Baseball | SpecialMode::Kart) {
            return Err(io::Error::other(
                "F2 Baseball/Kart runtime authority is not captured",
            ));
        }
        if !self.enable_f2_special_mode_authority()
            || self.phase != (Phase::Armed { round })
            || !self.valid_round_roster()
            || self.f2_special.is_some()
        {
            return Err(io::Error::other(
                "F2 special mode requires an opted-in armed round",
            ));
        }
        let mut bridge = F2InRoundBridge::new(mode);
        bridge
            .begin_round(round)
            .map_err(|error| io::Error::other(format!("F2 special bridge: {error:?}")))?;
        let settlement_mode = match mode {
            SpecialMode::Zombie => SettlementMode::Zombie,
            SpecialMode::Coloring => SettlementMode::Coloring,
            SpecialMode::Capong => SettlementMode::Capong,
            _ => SettlementMode::Special,
        };
        let zombie_team = self
            .members
            .values()
            .max_by_key(|m| m.slot)
            .map_or(1, |m| m.team);
        self.f2_special = Some(F2SpecialRound {
            bridge,
            settlement: F2ResultSettlementCoordinator::opt_in(settlement_mode),
            reports: 0,
            ending_deaths: [0; 8],
            started_at: None,
            infected_slots: BTreeSet::new(),
            zombie_team,
            tile_owners: BTreeMap::new(),
            capong_scores: (0, 0),
            bula_scores: (0, 0),
            component_scores: (0, 0),
        });
        Ok(())
    }

    /// KR may repeat its own death on every frame while the role result is
    /// displayed. Keep these separate from the general late-report budget.
    pub(crate) fn observe_role_death_tail(
        &mut self,
        key: super::Membership,
        slot: u8,
    ) -> io::Result<bool> {
        if !matches!(self.phase, Phase::Ending { .. }) || !self.current(key) {
            return Ok(false);
        }
        let member = &self.members[&key.identity];
        let Some(session) = self.f2_special.as_mut() else {
            return Ok(false);
        };
        if member.slot != slot
            || member.life.death.is_none()
            || session.started_at.is_none()
            || !matches!(
                session.bridge.mode(),
                SpecialMode::Zombie | SpecialMode::Gumiho
            )
        {
            return Ok(false);
        }
        let count = &mut session.ending_deaths[usize::from(slot)];
        if *count >= 512 {
            return Err(io::Error::other("role death tail budget"));
        }
        *count += 1;
        Ok(true)
    }

    /// Arms the live round clock and returns initial S->C seed packets (`212`, `351`, `353`, `357`, `659`, `208`).
    pub(crate) fn arm_f2_special_live_packets(
        &mut self,
        round: u64,
        now: Instant,
    ) -> io::Result<Vec<OutgoingPacket>> {
        if self.phase != (Phase::Armed { round }) {
            return Ok(Vec::new());
        }
        let Some(session) = self.f2_special.as_mut() else {
            return Ok(Vec::new());
        };
        if session.started_at.is_some() {
            return Err(io::Error::other("special round already started"));
        }
        // LAN policy: draw once, excluding the last carrier when another
        // player can take the role. In a rematch between two players they swap.
        let seed_member = if matches!(
            session.bridge.mode(),
            SpecialMode::Zombie | SpecialMode::Gumiho
        ) {
            let candidates: Vec<_> = self
                .members
                .values()
                .filter(|m| self.members.len() == 1 || Some(m.key) != self.previous_role_carrier)
                .collect();
            let draw = getrandom::u64().map_err(io::Error::other)?;
            let index = (u128::from(draw) * candidates.len() as u128) >> 64;
            let member = candidates
                .get(index as usize)
                .ok_or_else(|| io::Error::other("missing role roster"))?;
            self.previous_role_carrier = Some(member.key);
            Some((member.slot, member.team))
        } else {
            None
        };
        session.started_at = Some(now);
        let mut out = Vec::new();
        match session.bridge.mode() {
            SpecialMode::Zombie => {
                if let Some((slot, team)) = seed_member {
                    session.infected_slots.insert(slot);
                    session.zombie_team = team;
                    out.push((
                        "zombie212-seed",
                        ZombieSync212::OPCODE,
                        ZombieSync212::State2 { slot }
                            .encode()
                            .map_err(io::Error::other)?,
                    ));
                }
            }
            SpecialMode::Gumiho => {
                if let Some((slot, team)) = seed_member {
                    session.infected_slots.insert(slot);
                    session.zombie_team = team;
                    out.push((
                        "gumiho357-seed",
                        GumihoSync357::OPCODE,
                        GumihoSync357::State2 {
                            slot,
                            secondary: None,
                        }
                        .encode()
                        .map_err(io::Error::other)?,
                    ));
                }
            }
            SpecialMode::Coloring => {
                out.push((
                    "coloring351-init",
                    ColoringSync351::OPCODE,
                    encode_coloring_scores351_sub5(0, 0)?,
                ));
            }
            SpecialMode::Capong => {
                out.push((
                    "capong353-init",
                    CapongSync353::OPCODE,
                    CapongSync353::Scores([0, 0])
                        .encode()
                        .map_err(io::Error::other)?,
                ));
            }
            SpecialMode::SuperFighter | SpecialMode::Cahero => {
                out.push((
                    "superfighter659-init",
                    SuperFighterSync659::OPCODE,
                    SuperFighterSync659::Command2 { entity: 1 }
                        .encode()
                        .map_err(io::Error::other)?,
                ));
            }
            SpecialMode::Bula => {
                out.push(("bula208-init", 208, encode_bula_score208(0, 0)?));
            }
            _ => {}
        }
        Ok(out)
    }

    pub fn f2_special_mode(&self) -> Option<SpecialMode> {
        self.f2_special
            .as_ref()
            .map(|session| session.bridge.mode())
    }

    pub(crate) fn f2_special_next_sequence(&self) -> Option<u64> {
        self.f2_special
            .as_ref()
            .map(|session| session.bridge.next_sequence())
    }

    pub(crate) fn handles_f2_inround(&self, opcode: u32) -> bool {
        if !matches!(self.phase, Phase::Armed { .. }) {
            return false;
        }
        if opcode == CaptainEvent219::OPCODE && self.captain_round.is_some() {
            return true;
        }
        self.enable_f2_special_mode_authority()
            && self.f2_special_mode().is_some_and(|mode| {
                matches!(
                    (mode, opcode),
                    (SpecialMode::Zombie, ZombieCommand182::OPCODE)
                        | (SpecialMode::Coloring, ColoringCommand229::OPCODE)
                        | (SpecialMode::Capong, CapongCommand231::OPCODE)
                        | (SpecialMode::Gumiho, GumihoCommand236::OPCODE)
                        | (
                            SpecialMode::Hamster
                                | SpecialMode::Rabbit
                                | SpecialMode::RescueEt
                                | SpecialMode::Clover
                                | SpecialMode::SnowyFields
                                | SpecialMode::PopcadeA
                                | SpecialMode::PopcadeB
                                | SpecialMode::PopcadeC
                                | SpecialMode::Wriggle
                                | SpecialMode::Zzolman
                                | SpecialMode::Bula,
                            CatchTick159::OPCODE
                        )
                        | (
                            SpecialMode::Bula,
                            BulaAction::CAPTURE_OPCODE | BulaAction::HIT_OPCODE
                        )
                        | (
                            SpecialMode::SuperFighter | SpecialMode::Cahero,
                            SuperFighterReport256::OPCODE
                        )
                )
            })
    }

    pub fn observe_f2_inround(
        &mut self,
        member: Membership,
        opcode: u32,
        body: &[u8],
    ) -> io::Result<()> {
        let _ = self.observe_f2_inround_live(member, opcode, body)?;
        Ok(())
    }

    pub(crate) fn observe_f2_inround_live(
        &mut self,
        member: Membership,
        opcode: u32,
        body: &[u8],
    ) -> io::Result<(Vec<OutgoingPacket>, Option<u8>)> {
        if opcode == CaptainEvent219::OPCODE && self.captain_round.is_some() {
            return self.observe_captain_219(member, body);
        }
        if !self.current(member) || !self.handles_f2_inround(opcode) || body.len() > REPORT_BYTES {
            return Err(io::Error::other(
                "F2 special report outside current round or bounds",
            ));
        }
        let Phase::Armed { round } = self.phase else {
            return Err(io::Error::other("F2 special report outside armed round"));
        };
        let actor_member = self
            .members
            .values()
            .find(|peer| peer.key == member)
            .cloned()
            .ok_or_else(|| io::Error::other("missing current F2 actor"))?;
        let all_slots_teams: Vec<(u8, u8)> =
            self.members.values().map(|m| (m.slot, m.team)).collect();

        let session = self.f2_special.as_mut().expect("routed F2 session");
        if session.reports >= REPORT_LIMIT {
            return Ok((Vec::new(), None));
        }

        let mut replies = Vec::new();
        let mut winner = None;
        let reported_slot = match opcode {
            ZombieCommand182::OPCODE | GumihoCommand236::OPCODE => {
                let zombie = opcode == ZombieCommand182::OPCODE;
                let cmd = if zombie {
                    ZombieCommand182::decode(body)
                        .map_err(|_| io::Error::other("invalid ZombieCommand182"))?
                        .0
                } else {
                    GumihoCommand236::decode(body)
                        .map_err(|_| io::Error::other("invalid GumihoCommand236"))?
                        .0
                };
                let slot = role_slot(&cmd);
                // KR FB2B70 / 65D540: an uninfected local actor reports
                // (self, overlapping carrier). Initialization, drop lists and
                // status ticks are not new contacts, even if they name a slot.
                if let RoleCommand::Kind0 {
                    a: target,
                    b: carrier,
                } = cmd
                    && target != carrier
                    && self.members.values().any(|peer| {
                        peer.slot == target
                            && peer.key.connection == member.connection
                            && peer.life.death.is_none()
                    })
                    && self
                        .members
                        .values()
                        .any(|peer| peer.slot == carrier && peer.life.death.is_none())
                    && session.infected_slots.contains(&carrier)
                    && session.infected_slots.insert(target)
                {
                    let sync = RoleSync::State1 {
                        slot_a: target,
                        slot_b: carrier,
                    };
                    replies.push(if zombie {
                        (
                            "zombie212",
                            ZombieSync212::OPCODE,
                            ZombieSync212::Shared(sync)
                                .encode()
                                .map_err(io::Error::other)?,
                        )
                    } else {
                        (
                            "gumiho357",
                            GumihoSync357::OPCODE,
                            GumihoSync357::Shared(sync)
                                .encode()
                                .map_err(io::Error::other)?,
                        )
                    });
                    if all_slots_teams.len() >= 2
                        && all_slots_teams
                            .iter()
                            .all(|&(s, _)| session.infected_slots.contains(&s))
                    {
                        winner = Some(session.zombie_team);
                    }
                }
                slot
            }
            ColoringCommand229::OPCODE => {
                let cmd = ColoringCommand229::decode(body)
                    .map_err(|_| io::Error::other("invalid ColoringCommand229"))?;
                let (cx, cy, team_bucket) = match cmd {
                    ColoringCommand229::Position { x, y, .. } => {
                        (x.min(14), y.min(12), actor_member.team)
                    }
                    ColoringCommand229::Values(values) => {
                        let bucket = if values[2] <= 7 {
                            values[2] as u8
                        } else {
                            actor_member.team
                        };
                        (
                            (values[0] as u16).min(14),
                            (values[1] as u16).min(12),
                            bucket,
                        )
                    }
                };
                let normalized_team = if team_bucket == 0 { 0u8 } else { 1u8 };
                session.tile_owners.insert((cx, cy), normalized_team);
                let (red, blue) = count_coloring_tiles(&session.tile_owners);
                replies.push((
                    "coloring351-tile",
                    ColoringSync351::OPCODE,
                    encode_coloring_paint351_sub4(
                        u32::from(actor_member.slot),
                        u32::from(normalized_team),
                        &[(cx, cy)],
                    )?,
                ));
                replies.push((
                    "coloring351-counts",
                    ColoringSync351::OPCODE,
                    encode_coloring_scores351_sub5(red, blue)?,
                ));
                None
            }
            CapongCommand231::OPCODE => {
                let cmd = CapongCommand231::decode(body)
                    .map_err(|_| io::Error::other("invalid CapongCommand231"))?;
                match cmd {
                    CapongCommand231::Position { value, x, y } => {
                        replies.push((
                            "capong353-pos",
                            CapongSync353::OPCODE,
                            CapongSync353::ObjectPosition {
                                object_index: value,
                                coord_a: u32::from(x),
                                coord_b: u32::from(y),
                                flag: 1,
                            }
                            .encode()
                            .map_err(io::Error::other)?,
                        ));
                        if x <= 48 {
                            session.capong_scores.1 = session.capong_scores.1.saturating_add(1);
                        } else if x >= 552 {
                            session.capong_scores.0 = session.capong_scores.0.saturating_add(1);
                        }
                        replies.push((
                            "capong353-scores",
                            CapongSync353::OPCODE,
                            CapongSync353::Scores([
                                session.capong_scores.0,
                                session.capong_scores.1,
                            ])
                            .encode()
                            .map_err(io::Error::other)?,
                        ));
                    }
                    CapongCommand231::ObjectPosition { a, x, y, flag, .. } => {
                        replies.push((
                            "capong353-obj",
                            CapongSync353::OPCODE,
                            CapongSync353::ObjectPosition {
                                object_index: a,
                                coord_a: u32::from(x),
                                coord_b: u32::from(y),
                                flag,
                            }
                            .encode()
                            .map_err(io::Error::other)?,
                        ));
                        if flag == 1 || x >= 552 {
                            session.capong_scores.0 = session.capong_scores.0.saturating_add(1);
                        } else if x <= 48 {
                            session.capong_scores.1 = session.capong_scores.1.saturating_add(1);
                        }
                        replies.push((
                            "capong353-scores",
                            CapongSync353::OPCODE,
                            CapongSync353::Scores([
                                session.capong_scores.0,
                                session.capong_scores.1,
                            ])
                            .encode()
                            .map_err(io::Error::other)?,
                        ));
                    }
                }
                if session.capong_scores.0 >= CAPONG_TARGET_SCORE {
                    winner = pick_team_or_fallback(&all_slots_teams, 0);
                } else if session.capong_scores.1 >= CAPONG_TARGET_SCORE {
                    winner = pick_team_or_fallback(&all_slots_teams, 1);
                }
                None
            }
            CatchTick159::OPCODE => {
                let tick = CatchTick159::decode(body)
                    .map_err(|_| io::Error::other("invalid CatchTick159"))?;
                if session.bridge.mode() == SpecialMode::Bula {
                    if actor_member.team == 0 {
                        session.bula_scores.0 = session.bula_scores.0.saturating_add(1);
                    } else {
                        session.bula_scores.1 = session.bula_scores.1.saturating_add(1);
                    }
                    replies.push(("bula207", 207, encode_bula_owner207(actor_member.slot, 1)?));
                    replies.push((
                        "bula208",
                        208,
                        encode_bula_score208(session.bula_scores.0, session.bula_scores.1)?,
                    ));
                    if session.bula_scores.0 >= BULA_TARGET_SCORE {
                        winner = pick_team_or_fallback(&all_slots_teams, 0);
                    } else if session.bula_scores.1 >= BULA_TARGET_SCORE {
                        winner = pick_team_or_fallback(&all_slots_teams, 1);
                    }
                } else {
                    replies.push((
                        "event186",
                        ComponentEvent186::OPCODE,
                        ComponentEvent186 {
                            field_a: 1,
                            field_b: tick.slot,
                            value: 1,
                        }
                        .encode()
                        .map_err(io::Error::other)?,
                    ));
                    if session.bridge.mode() == SpecialMode::RescueEt {
                        replies.push((
                            "catchtail369",
                            369,
                            encode_catch_tail369(actor_member.slot, tick.slot)?,
                        ));
                    } else if matches!(
                        session.bridge.mode(),
                        SpecialMode::Rabbit | SpecialMode::Hamster | SpecialMode::Wriggle
                    ) {
                        if actor_member.team == 0 {
                            session.component_scores.0 =
                                session.component_scores.0.saturating_add(1);
                        } else {
                            session.component_scores.1 =
                                session.component_scores.1.saturating_add(1);
                        }
                        if matches!(
                            session.bridge.mode(),
                            SpecialMode::Rabbit | SpecialMode::Hamster
                        ) {
                            if session.component_scores.0 >= COMPONENT_TARGET_SCORE {
                                winner = pick_team_or_fallback(&all_slots_teams, 0);
                            } else if session.component_scores.1 >= COMPONENT_TARGET_SCORE {
                                winner = pick_team_or_fallback(&all_slots_teams, 1);
                            }
                        }
                    }
                }
                Some(tick.slot)
            }
            BulaAction::CAPTURE_OPCODE | BulaAction::HIT_OPCODE => {
                let act = BulaAction::decode_permissive(body)?;
                if opcode == BulaAction::CAPTURE_OPCODE {
                    if actor_member.team == 0 {
                        session.bula_scores.0 = session.bula_scores.0.saturating_add(1);
                    } else {
                        session.bula_scores.1 = session.bula_scores.1.saturating_add(1);
                    }
                }
                replies.push((
                    "bula207",
                    207,
                    encode_bula_owner207(
                        actor_member.slot,
                        u8::from(opcode == BulaAction::CAPTURE_OPCODE),
                    )?,
                ));
                replies.push((
                    "bula208",
                    208,
                    encode_bula_score208(session.bula_scores.0, session.bula_scores.1)?,
                ));
                if session.bula_scores.0 >= BULA_TARGET_SCORE {
                    winner = pick_team_or_fallback(&all_slots_teams, 0);
                } else if session.bula_scores.1 >= BULA_TARGET_SCORE {
                    winner = pick_team_or_fallback(&all_slots_teams, 1);
                }
                let _ = act;
                None
            }
            SuperFighterReport256::OPCODE => {
                SuperFighterReport256::decode(body)
                    .map_err(|_| io::Error::other("invalid SuperFighterReport256"))?;
                replies.push((
                    "superfighter659",
                    SuperFighterSync659::OPCODE,
                    SuperFighterSync659::Command2 { entity: 2 }
                        .encode()
                        .map_err(io::Error::other)?,
                ));
                None
            }
            _ => unreachable!("routed F2 opcode"),
        };

        if let Some(slot) = reported_slot
            && !self
                .members
                .values()
                .any(|peer| peer.slot == slot && peer.key.connection == member.connection)
        {
            return Err(io::Error::other("F2 special report slot owner mismatch"));
        }

        let seq = session.bridge.next_sequence();
        session
            .bridge
            .dispatch(
                round,
                seq,
                Event::Tick {
                    now_ms: (session.reports as u64 + 1) * 1_000,
                },
            )
            .map_err(|error| io::Error::other(format!("F2 special bridge: {error:?}")))?;
        session.reports += 1;
        Ok((replies, winner))
    }

    /// Paints the cross of tiles around a placed/exploding bomb on `Coloring` maps
    /// and returns live `S->C 351` (`TileOwner` + `Counts`) updates!
    pub(crate) fn paint_f2_coloring_blast(
        &mut self,
        round: u64,
        team: u8,
        row: u8,
        col: u8,
        power: u8,
    ) -> io::Result<Vec<OutgoingPacket>> {
        if self.phase != (Phase::Armed { round }) {
            return Ok(Vec::new());
        }
        let Some(session) = self.f2_special.as_mut() else {
            return Ok(Vec::new());
        };
        if session.bridge.mode() != SpecialMode::Coloring {
            return Ok(Vec::new());
        }
        let normalized_team = if team == 0 { 0u8 } else { 1u8 };
        let mut cells = vec![(u16::from(col.min(14)), u16::from(row.min(12)))];
        let capped_power = power.clamp(1, 5);
        for step in 1..=capped_power {
            if let Some(left) = col.checked_sub(step) {
                cells.push((u16::from(left), u16::from(row.min(12))));
            }
            if usize::from(col) + usize::from(step) < 15 {
                cells.push((u16::from(col + step), u16::from(row.min(12))));
            }
            if let Some(up) = row.checked_sub(step) {
                cells.push((u16::from(col.min(14)), u16::from(up)));
            }
            if usize::from(row) + usize::from(step) < 13 {
                cells.push((u16::from(col.min(14)), u16::from(row + step)));
            }
        }
        for &(cx, cy) in &cells {
            session.tile_owners.insert((cx, cy), normalized_team);
        }
        let actor_slot = self
            .members
            .values()
            .find(|m| m.team == team)
            .map_or(0, |m| u32::from(m.slot));
        let (red, blue) = count_coloring_tiles(&session.tile_owners);
        let out = vec![
            (
                "coloring351-blast-tiles",
                ColoringSync351::OPCODE,
                encode_coloring_paint351_sub4(actor_slot, u32::from(normalized_team), &cells)?,
            ),
            (
                "coloring351-blast-counts",
                ColoringSync351::OPCODE,
                encode_coloring_scores351_sub5(red, blue)?,
            ),
        ];
        Ok(out)
    }

    /// Checks whether a live B2 round has reached its timer deadline (or full
    /// opponent-team elimination). Preserve which condition settled the round.
    pub(crate) fn poll_f2_special_timeout(&self, now: Instant) -> Option<F2Decision> {
        let Phase::Armed { round } = self.phase else {
            return None;
        };
        let session = self.f2_special.as_ref()?;
        let started_at = session.started_at?;
        let any_died = self.members.values().any(|m| m.life.death.is_some());
        let alive_teams: BTreeSet<u8> = self
            .members
            .values()
            .filter(|m| m.life.death.is_none())
            .map(|m| m.team)
            .collect();
        // Coloring is a respawn mode: a player hit by a bomb must NOT end the
        // round early before the timer expires (GE-MODE-036).
        let eliminated = if session.bridge.mode() == SpecialMode::Coloring {
            false
        } else {
            any_died && self.members.len() >= 2 && alive_teams.len() <= 1
        };
        if !eliminated && now.duration_since(started_at) < LIVE_ROUND_DURATION {
            return None;
        }
        let all_slots_teams: Vec<(u8, u8)> =
            self.members.values().map(|m| (m.slot, m.team)).collect();
        if all_slots_teams.is_empty() {
            return None;
        }
        let non_zero_team = all_slots_teams.iter().map(|&(_, t)| t).find(|&t| t != 0);
        let compare_pair = |a: u32, b: u32| -> Option<u8> {
            if a > b {
                pick_team_or_fallback(&all_slots_teams, 0)
            } else if b > a {
                non_zero_team.or_else(|| pick_team_or_fallback(&all_slots_teams, 1))
            } else {
                None
            }
        };
        let winner = match session.bridge.mode() {
            SpecialMode::Coloring => {
                let (red, blue) = count_coloring_tiles(&session.tile_owners);
                compare_pair(red, blue)
            }
            SpecialMode::Zombie | SpecialMode::Gumiho => {
                // Only living humans count. A dead slot cannot take the
                // surviving team's win just because it sorts first.
                let preferred = self
                    .members
                    .values()
                    .find(|m| m.life.death.is_none() && !session.infected_slots.contains(&m.slot))
                    .map_or(session.zombie_team, |m| m.team);
                pick_team_or_fallback(&all_slots_teams, preferred)
            }
            SpecialMode::Capong => compare_pair(session.capong_scores.0, session.capong_scores.1),
            SpecialMode::Bula => compare_pair(session.bula_scores.0, session.bula_scores.1),
            SpecialMode::Rabbit | SpecialMode::Hamster | SpecialMode::Wriggle => {
                compare_pair(session.component_scores.0, session.component_scores.1)
            }
            _ => Some(all_slots_teams[0].1),
        };
        Some(F2Decision {
            round,
            sequence: session.bridge.next_sequence(),
            winner,
            timed_out: !eliminated,
        })
    }

    /// Apply an explicitly authorized or live-earned winner (`None` for draw).
    pub fn settle_f2_special_mode(
        &mut self,
        round: u64,
        sequence: u64,
        winner: Option<u8>,
        selector: RoomTeamSelector,
    ) -> io::Result<F2SpecialResult> {
        self.validate_enable_f2_special_mode_authority()?;
        if self.phase != (Phase::Armed { round })
            || !self.valid_round_roster()
            || self.members.len() != self.participants.len()
        {
            return Err(io::Error::other(
                "F2 special result requires the full armed roster",
            ));
        }
        let session = self
            .f2_special
            .as_mut()
            .ok_or_else(|| io::Error::other("F2 special mode is not armed"))?;
        if let Some(winner_team) = winner
            && !self
                .members
                .values()
                .any(|member| member.team == winner_team)
        {
            return Err(io::Error::other(
                "F2 special winner team is not in the roster",
            ));
        }
        let (color_red, color_blue) = count_coloring_tiles(&session.tile_owners);
        let input = Result175Input {
            // Generic logical category. No special-mode category is encoded.
            category: 4,
            initial_outcome: 0,
            game_type: 0,
            result_count: 0,
            special_outcome_rule: false,
            bonus_feature_disabled: false,
            bonus_context: 0,
            participants: self
                .members
                .values()
                .map(|member| {
                    let live_score = match session.bridge.mode() {
                        SpecialMode::Coloring => {
                            if member.team == 0 {
                                color_red
                            } else {
                                color_blue
                            }
                        }
                        SpecialMode::Capong => {
                            if member.team == 0 {
                                session.capong_scores.0
                            } else {
                                session.capong_scores.1
                            }
                        }
                        SpecialMode::Bula => {
                            if member.team == 0 {
                                session.bula_scores.0
                            } else {
                                session.bula_scores.1
                            }
                        }
                        SpecialMode::Rabbit | SpecialMode::Hamster | SpecialMode::Wriggle => {
                            if member.team == 0 {
                                session.component_scores.0
                            } else {
                                session.component_scores.1
                            }
                        }
                        _ => session.bridge.score(member.team),
                    };
                    ParticipantScore {
                        slot: member.slot,
                        team: u8::from(member.team != 0),
                        score: live_score.max(session.bridge.score(member.team)),
                        active: true,
                    }
                })
                .collect(),
            mission_clear: None,
        };
        let settlement = session
            .settlement
            .settle_175(&input)
            .map_err(|error| io::Error::other(format!("F2 special settlement: {error:?}")))?;
        let winner_norm = winner.map(|w| u8::from(w != 0));
        let outcome = match winner_norm {
            None => 1,
            Some(wn) if wn == input.participants[0].team => 2,
            Some(_) => 0,
        };
        let mut result = f2_result175::Result175::new(
            input.category,
            outcome,
            settlement.bonus,
            input
                .participants
                .iter()
                .map(|participant| {
                    let rank = match winner_norm {
                        None => 1u16,
                        Some(wn) if participant.team == wn => 1u16,
                        Some(_) => 2u16,
                    };
                    f2_result175::ResultParticipant175::new(
                        participant.slot,
                        0,
                        participant.score,
                        rank,
                        settlement
                            .mvp
                            .is_some_and(|mvp| mvp.slot == participant.slot),
                        false,
                        [0; 4],
                    )
                })
                .collect(),
        )
        .map_err(io::Error::other)?;
        result.mvp_slot = settlement.mvp.map(|mvp| mvp.slot);
        result.team_scores = match settlement.score {
            crate::f2_result175_settlement::ScoreProjection::Teams { scores, .. } => Some(scores),
            _ => None,
        };
        let rank175 = result.encode().map_err(io::Error::other)?;
        let returning = session.settlement.settle_180(Return180Input {
            special_dispatch: false,
            has_mode: false,
            mode: None,
        });
        let ReturnBranch::StandardRoomReturn { mode: None } = returning
            .map_err(|error| io::Error::other(format!("F2 special settlement: {error:?}")))?
        else {
            return Err(io::Error::other("unsupported F2 special return branch"));
        };
        let return180 = kr_wire::kr00967::return180(selector as u8)?;
        session
            .bridge
            .dispatch(round, sequence, Event::End { winner })
            .map_err(|error| io::Error::other(format!("F2 special bridge: {error:?}")))?;
        self.end(round)?;
        Ok(F2SpecialResult { rank175, return180 })
    }

    // =====================================================================
    // Captain Mode (`room_mode == 12`, `CGOCaptainBomber` `C->S 219`)
    // =====================================================================

    pub(crate) fn captain_slots_for_current_roster(&self) -> BTreeMap<u8, u8> {
        let mut by_team = BTreeMap::new();
        let mut ordered: Vec<_> = self.members.values().collect();
        ordered.sort_by_key(|m| m.slot);
        for member in ordered {
            by_team.entry(member.team).or_insert(member.slot);
        }
        by_team
    }

    /// Waiting-room captain slot per team matching `arm_captain_mode`, used to set
    /// `S->C 106 body[7]` and `S->C 110 body[5]` (`Character/CaptainFlag`).
    pub(crate) fn waiting_captain_slots(&self) -> BTreeMap<u8, u8> {
        let mut captain_by_team = self.captain_slots_for_current_roster();
        if let Some((key, team)) = self.captain_successor
            && let Some(member) = self.members.get(&key.identity)
            && member.key == key
            && member.team == team
        {
            captain_by_team.insert(team, member.slot);
        }
        captain_by_team
    }

    pub(crate) fn clear_captain_successor(&mut self) {
        self.captain_successor = None;
    }

    // A contact hint may affect the next round's role only. It cannot
    // decide the outcome or change payments for the current round.
    pub(crate) fn nominate_captain(&mut self, winner: u8, contact: Option<u8>) {
        self.captain_successor = self
            .members
            .values()
            .find(|m| Some(m.slot) == contact && m.team == winner && !m.life.blocked_pickup())
            .map(|m| (m.key, winner));
    }

    pub(crate) fn arm_captain_mode(&mut self, round: u64) -> io::Result<Vec<OutgoingPacket>> {
        if self.phase != (Phase::Armed { round }) {
            return Ok(Vec::new());
        }
        let mut captain_by_team = self.captain_slots_for_current_roster();
        // A seat may have been reused or its occupant changed teams.
        if let Some((key, team)) = self.captain_successor.take()
            && let Some(member) = self.members.get(&key.identity)
            && member.key == key
            && member.team == team
        {
            captain_by_team.insert(team, member.slot);
        }
        let mut hp_by_slot = BTreeMap::new();
        let mut packets = Vec::new();
        for &slot in captain_by_team.values() {
            hp_by_slot.insert(slot, CAPTAIN_INITIAL_HP);
            packets.push((
                "captain204-init",
                204,
                encode_entity_state204(u16::from(slot), 1)?,
            ));
            packets.push((
                "captain205-init",
                205,
                encode_entity_hp205(u16::from(slot), CAPTAIN_INITIAL_HP, CAPTAIN_INITIAL_HP)?,
            ));
        }
        self.captain_round = Some(CaptainRound {
            captain_by_team,
            hp_by_slot,
        });
        Ok(packets)
    }

    // In a three-way round the defeated team can still have connected,
    // locally alive members. The assigned role stays fixed through departure.
    pub(crate) fn captain_team_eliminated(&self, team: u8) -> bool {
        let Some(cap) = &self.captain_round else {
            return false;
        };
        let Some(slot) = cap.captain_by_team.get(&team) else {
            return false;
        };
        cap.hp_by_slot.get(slot) == Some(&0)
            || !self
                .members
                .values()
                .any(|m| m.team == team && m.slot == *slot && m.life.death.is_none())
    }

    // A colour wins only when its assigned captain is the sole survivor.
    // A remaining teammate, the host and the killer do not inherit that role.
    pub(crate) fn winner_on_captain_death(&self, eliminated: u8) -> Option<u8> {
        let cap = self.captain_round.as_ref()?;
        if !cap.hp_by_slot.contains_key(&eliminated) {
            return None;
        }
        let mut alive = self.members.values().filter(|m| {
            m.slot != eliminated
                && cap.captain_by_team.get(&m.team) == Some(&m.slot)
                && m.life.death.is_none()
                && cap.hp_by_slot.get(&m.slot).is_some_and(|&hp| hp > 0)
        });
        let winner = alive.next()?.team;
        alive.next().is_none().then_some(winner)
    }

    pub(crate) fn winner_on_captain_departure(&self) -> Option<u8> {
        let roles = &self.captain_round.as_ref()?.captain_by_team;
        let departed = self
            .participants
            .values()
            .find(|p| p.departed.is_some() && roles.get(&p.member.team) == Some(&p.member.slot))?;
        self.winner_on_captain_death(departed.member.slot)
    }

    pub(crate) fn observe_captain_219(
        &mut self,
        member: Membership,
        body: &[u8],
    ) -> io::Result<(Vec<OutgoingPacket>, Option<u8>)> {
        if !self.current(member) {
            return Err(io::Error::other("CaptainEvent219 outside current roster"));
        }
        let evt = CaptainEvent219::decode(body)?;
        let Some(cap) = self.captain_round.as_mut() else {
            return Ok((Vec::new(), None));
        };
        let mut out = Vec::new();
        let mut winner = None;
        match evt {
            CaptainEvent219::Hit {
                victim_slot,
                hp_remain,
                ..
            } => {
                let slot = (victim_slot.min(255)) as u8;
                let hp = hp_remain.min(CAPTAIN_INITIAL_HP);
                if let std::collections::btree_map::Entry::Occupied(mut entry) =
                    cap.hp_by_slot.entry(slot)
                {
                    if *entry.get() == 0 {
                        return Ok((out, None));
                    }
                    entry.insert(hp);
                    out.push((
                        "captain205-hit",
                        205,
                        encode_entity_hp205(u16::from(slot), hp, CAPTAIN_INITIAL_HP)?,
                    ));
                    if hp == 0 {
                        out.push((
                            "captain204-dead",
                            204,
                            encode_entity_state204(u16::from(slot), 2)?,
                        ));
                        winner = self.winner_on_captain_death(slot);
                    }
                }
            }
            CaptainEvent219::Kill { victim_slot, .. } => {
                let vslot = (victim_slot.min(255)) as u8;
                out.push((
                    "captain204-kill",
                    204,
                    encode_entity_state204(u16::from(vslot), 2)?,
                ));
                if let Some(hp) = cap.hp_by_slot.get_mut(&vslot) {
                    *hp = 0;
                    winner = self.winner_on_captain_death(vslot);
                }
            }
        }
        if let (
            Some(team),
            CaptainEvent219::Kill {
                killer_slot,
                victim_slot,
                ..
            },
        ) = (winner, evt)
        {
            if let (Ok(victim), Ok(killer)) = (u8::try_from(victim_slot), u8::try_from(killer_slot))
            {
                self.record_contact(victim, killer);
            }
            self.nominate_captain(team, u8::try_from(killer_slot).ok());
        }
        Ok((out, winner))
    }
}

fn count_coloring_tiles(tiles: &BTreeMap<(u16, u16), u8>) -> (u32, u32) {
    let mut red = 0u32;
    let mut blue = 0u32;
    for &owner in tiles.values() {
        if owner == 0 {
            red += 1;
        } else {
            blue += 1;
        }
    }
    (red, blue)
}

fn pick_team_or_fallback(slots_teams: &[(u8, u8)], preferred: u8) -> Option<u8> {
    slots_teams
        .iter()
        .map(|&(_, t)| t)
        .find(|&t| t == preferred)
        .or_else(|| slots_teams.first().map(|&(_, t)| t))
}

fn role_slot(command: &RoleCommand) -> Option<u8> {
    match command {
        RoleCommand::Kind0 { a, .. } => Some(*a),
        RoleCommand::Kind2 { slot, .. }
        | RoleCommand::Kind3 { slot, .. }
        | RoleCommand::Kind4 { slot, .. }
        | RoleCommand::Kind5 { slot } => Some(*slot),
    }
}

pub(crate) fn is_f2_inround_opcode(opcode: u32) -> bool {
    matches!(
        opcode,
        CatchTick159::OPCODE
            | BulaAction::CAPTURE_OPCODE
            | BulaAction::HIT_OPCODE
            | ZombieCommand182::OPCODE
            | CaptainEvent219::OPCODE
            | ColoringCommand229::OPCODE
            | CapongCommand231::OPCODE
            | GumihoCommand236::OPCODE
            | SuperFighterReport256::OPCODE
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::room::{Membership, Room};
    use crate::rules::SlotAllocation;

    fn seeded_two_team_room() -> (Room, u64, Membership, Membership) {
        let mut room = Room::with_allocation(8, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        room.set_enable_f2_special_mode_authority(true);
        let a = room.enter(1, 10, true).unwrap();
        room.setup(a).unwrap();
        room.choose(a, Some(0), None).unwrap();
        room.choose(a, None, Some(0)).unwrap();
        let b = room.enter(2, 20, false).unwrap();
        room.setup(b).unwrap();
        room.choose(b, Some(0), None).unwrap();
        room.choose(b, None, Some(3)).unwrap();
        room.ready(b).unwrap();
        let round = room.begin(a).unwrap();
        room.ack(a, round).unwrap();
        assert!(room.ack(b, round).unwrap());
        room.previous_role_carrier = Some(a);
        (room, round, a, b)
    }

    #[test]
    fn baseball_and_kart_fail_closed_before_capong_packets() {
        for mode in [SpecialMode::Baseball, SpecialMode::Kart] {
            let (mut room, round, _, _) = seeded_two_team_room();
            let error = room.arm_f2_special_mode(round, mode).unwrap_err();
            assert_eq!(
                error.to_string(),
                "F2 Baseball/Kart runtime authority is not captured"
            );
            assert_eq!(room.f2_special_mode(), None);
        }
    }

    #[test]
    fn role_death_tail_is_bounded_and_scoped_to_the_eliminated_member() {
        for mode in [SpecialMode::Gumiho, SpecialMode::Zombie] {
            let (mut room, round, a, b) = seeded_two_team_room();
            room.arm_f2_special_mode(round, mode).unwrap();
            let now = Instant::now();
            room.arm_f2_special_live_packets(round, now).unwrap();
            room.members.get_mut(&a.identity).unwrap().life.death = Some(now);
            assert!(!room.observe_role_death_tail(a, 0).unwrap());
            room.end(round).unwrap();
            assert!(!room.observe_role_death_tail(a, 1).unwrap());
            assert!(!room.observe_role_death_tail(b, 1).unwrap());
            for _ in 0..512 {
                assert!(room.observe_role_death_tail(a, 0).unwrap());
            }
            assert!(room.observe_role_death_tail(a, 0).is_err());
            room.observe_closed(a).unwrap();
            assert_eq!(room.members[&a.identity].life.death, Some(now));
            assert!(room.members[&b.identity].life.death.is_none());
            room.refreshed(a, round).unwrap();
            room.refreshed(b, round).unwrap();
            assert!(!room.observe_role_death_tail(a, 0).unwrap());
        }
    }

    #[test]
    fn role_round_elimination_prefers_only_survivor_and_timeout_prefers_human() {
        for mode in [SpecialMode::Gumiho, SpecialMode::Zombie] {
            let (mut room, round, _, _) = seeded_two_team_room();
            room.arm_f2_special_mode(round, mode).unwrap();
            let now = Instant::now();
            room.arm_f2_special_live_packets(round, now).unwrap();
            for (dead, winning_team) in [(0, 3), (1, 0)] {
                let mut variant = room.clone();
                variant
                    .members
                    .values_mut()
                    .find(|m| m.slot == dead)
                    .unwrap()
                    .life
                    .death = Some(now);
                let decision = variant.poll_f2_special_timeout(now).unwrap();
                assert!(!decision.timed_out);
                assert_eq!(
                    decision.winner,
                    Some(winning_team),
                    "{mode:?}: eliminated slot {dead}"
                );
            }
            assert!(
                room.poll_f2_special_timeout(now + Duration::from_secs(89))
                    .is_none()
            );
            let decision = room
                .poll_f2_special_timeout(now + Duration::from_secs(90))
                .unwrap();
            assert!(decision.timed_out);
            assert_eq!(decision.winner, Some(0));
        }
    }

    #[test]
    fn role_contact_requires_local_human_and_live_carrier_once() {
        for mode in [SpecialMode::Zombie, SpecialMode::Gumiho] {
            let (mut room, round, human, seed) = seeded_two_team_room();
            room.arm_f2_special_mode(round, mode).unwrap();
            let now = Instant::now();
            room.arm_f2_special_live_packets(round, now).unwrap();
            let send = |room: &mut Room, actor, cmd| {
                let (op, payload) = if mode == SpecialMode::Zombie {
                    (182, ZombieCommand182(cmd).encode().unwrap())
                } else {
                    (236, GumihoCommand236(cmd).encode().unwrap())
                };
                room.observe_f2_inround_live(actor, op, &payload)
            };
            let hit = RoleCommand::Kind0 { a: 0, b: 1 };
            for cmd in [
                RoleCommand::Kind0 { a: 0, b: 0 },
                RoleCommand::Kind0 { a: 0, b: 7 },
                RoleCommand::Kind3 {
                    slot: 0,
                    table_a: 0,
                    table_b: 1,
                },
                RoleCommand::Kind4 {
                    slot: 0,
                    entries: vec![],
                },
                RoleCommand::Kind5 { slot: 0 },
            ] {
                assert_eq!(send(&mut room, human, cmd).unwrap(), (vec![], None));
            }
            assert!(send(&mut room, seed, hit.clone()).is_err());
            let mut dead = room.clone();
            dead.members.get_mut(&seed.identity).unwrap().life.death = Some(now);
            assert_eq!(send(&mut dead, human, hit.clone()).unwrap(), (vec![], None));
            let (sync, winner) = send(&mut room, human, hit.clone()).unwrap();
            assert_eq!(winner, Some(3));
            assert_eq!(sync.len(), 1);
            assert_eq!(send(&mut room, human, hit).unwrap(), (vec![], None));
        }
    }

    #[test]
    fn role_table_reports_do_not_infect_or_end_a_round() {
        for mode in [SpecialMode::Zombie, SpecialMode::Gumiho] {
            let (mut room, round, human, seed) = seeded_two_team_room();
            room.arm_f2_special_mode(round, mode).unwrap();
            let now = Instant::now();
            room.arm_f2_special_live_packets(round, now).unwrap();
            for (actor, slot) in [(human, 0), (seed, 1), (human, 0)] {
                let cmd = RoleCommand::Kind2 {
                    slot,
                    table_a: 3,
                    table_b: 4,
                };
                let (opcode, body) = if mode == SpecialMode::Zombie {
                    (182, ZombieCommand182(cmd).encode().unwrap())
                } else {
                    (236, GumihoCommand236(cmd).encode().unwrap())
                };
                let (updates, winner) = room.observe_f2_inround_live(actor, opcode, &body).unwrap();
                assert_eq!(winner, None, "{mode:?}: slot {slot}");
                assert!(updates.is_empty(), "{mode:?}: unexpected role change");
            }
            assert!(
                room.poll_f2_special_timeout(now + Duration::from_secs(10))
                    .is_none()
            );
            assert_eq!(
                room.f2_special.as_ref().unwrap().infected_slots,
                BTreeSet::from([1])
            );
        }
    }

    #[test]
    fn contact_credit_is_per_opponent_and_per_round() {
        let (mut room, round, a, b) = seeded_two_team_room();
        room.record_contact(0, 0);
        room.record_contact(0, 4);
        room.members.get_mut(&b.identity).unwrap().life.death = Some(Instant::now());
        room.record_contact(0, 1);
        assert!(room.elimination_contacts().is_empty());
        room.members.get_mut(&b.identity).unwrap().life.death = None;
        room.record_contact(0, 1);
        room.record_contact(0, 1);
        assert_eq!(room.elimination_contacts(), [1]);
        room.end(round).unwrap();
        for key in [a, b] {
            room.refreshed(key, round).unwrap();
        }
        room.ready(b).unwrap();
        room.begin(a).unwrap();
        assert!(room.elimination_contacts().is_empty());
    }

    #[test]
    fn captain_contact_transfers_only_to_the_same_winning_member_for_one_rematch() {
        let (mut room, round, a, b) = seeded_two_team_room();
        room.end(round).unwrap();
        for key in [a, b] {
            room.refreshed(key, round).unwrap();
        }
        let c = room.enter(3, 30, false).unwrap();
        let d = room.enter(4, 40, false).unwrap();
        for (key, team) in [(c, 3), (d, 0)] {
            room.setup(key).unwrap();
            room.choose(key, Some(0), None).unwrap();
            room.choose(key, None, Some(team)).unwrap();
        }
        let play = |room: &mut Room, last| {
            for key in [b, c, last] {
                room.ready(key).unwrap();
            }
            let round = room.begin(a).unwrap();
            for key in [a, b, c, last] {
                room.ack(key, round).unwrap();
            }
            room.arm_captain_mode(round).unwrap();
            round
        };
        let finish = |room: &mut Room, round| {
            room.end(round).unwrap();
            for key in [a, b, c, d] {
                room.refreshed(key, round).unwrap();
            }
        };
        let round = play(&mut room, d);
        assert_eq!(room.winner_on_captain_death(3), None);
        let mut eliminated = room.clone();
        let (&dead_team, &dead_slot) = eliminated
            .captain_slots_for_current_roster()
            .iter()
            .next()
            .unwrap();
        let dead_identity = eliminated
            .members
            .values()
            .find(|member| member.slot == dead_slot)
            .unwrap()
            .key
            .identity;
        eliminated
            .members
            .get_mut(&dead_identity)
            .unwrap()
            .life
            .death = Some(Instant::now());
        assert!(eliminated.captain_team_eliminated(dead_team));
        assert!(
            eliminated
                .captain_slots_for_current_roster()
                .iter()
                .filter(|(team, _)| **team != dead_team)
                .all(|(team, _)| !eliminated.captain_team_eliminated(*team))
        );
        let team = room.winner_on_captain_death(1).unwrap();
        for invalid in [None, Some(1), Some(2), Some(7)] {
            room.nominate_captain(team, invalid);
            assert_eq!(room.captain_successor, None);
        }
        let mut dead = room.clone();
        dead.members.get_mut(&d.identity).unwrap().life.death = Some(Instant::now());
        dead.nominate_captain(team, Some(3));
        assert_eq!(dead.captain_successor, None);
        room.nominate_captain(team, Some(3));
        finish(&mut room, round);

        let mut changed = room.clone();
        changed.choose(d, None, Some(3)).unwrap();
        changed.choose(c, None, Some(0)).unwrap();
        play(&mut changed, d);
        assert_eq!(changed.winner_on_captain_death(3), None);

        let mut rejoined = room.clone();
        rejoined.leave(d).unwrap();
        let again = rejoined.enter(d.identity, 41, false).unwrap();
        rejoined.setup(again).unwrap();
        rejoined.choose(again, Some(0), None).unwrap();
        rejoined.choose(again, None, Some(0)).unwrap();
        play(&mut rejoined, again);
        assert_eq!(rejoined.winner_on_captain_death(3), None);

        let round = play(&mut room, d);
        assert_eq!(room.winner_on_captain_death(0), None);
        assert_eq!(room.winner_on_captain_death(3), Some(3));
        finish(&mut room, round);
        play(&mut room, d);
        assert_eq!(room.winner_on_captain_death(0), Some(3));
    }

    #[test]
    fn captain_four_colors_wait_for_one_surviving_leader_across_exit_paths() {
        let mut room = Room::with_allocation(8, SlotAllocation::FirstVacant).unwrap();
        room.round_roster = crate::rules::RoundRoster::Players;
        room.free_multi_team = true;
        room.set_enable_f2_special_mode_authority(true);
        let mut keys = Vec::new();
        for (id, team) in [(1, 5), (2, 0), (3, 1), (4, 3)] {
            let key = room.enter(id, u64::from(id) * 10, id == 1).unwrap();
            room.setup(key).unwrap();
            room.choose(key, Some(0), None).unwrap();
            room.choose(key, None, Some(team)).unwrap();
            keys.push(key);
        }
        for &key in &keys[1..] {
            room.ready(key).unwrap();
        }
        let round = room.begin(keys[0]).unwrap();
        for &key in &keys {
            room.ack(key, round).unwrap();
        }
        assert_eq!(room.arm_captain_mode(round).unwrap().len(), 8);
        for path in ["life", "kill", "hit", "departure"] {
            let mut game = room.clone();
            for slot in [1u8, 0, 2] {
                let key = keys[usize::from(slot)];
                let winner = match path {
                    "life" => {
                        game.members.get_mut(&key.identity).unwrap().life.death =
                            Some(Instant::now());
                        game.winner_on_captain_death(slot)
                    }
                    "departure" => {
                        game.depart_player(key, Instant::now()).unwrap();
                        for &target in &keys {
                            if game.current(target) {
                                game.departure_delivered(key, target, round).unwrap();
                            }
                        }
                        game.winner_on_captain_departure()
                    }
                    _ => {
                        let event = if path == "hit" {
                            CaptainEvent219::Hit {
                                sub: 0,
                                victim_slot: slot.into(),
                                attacker_slot: 3,
                                hp_remain: 0,
                                tick: 100,
                            }
                        } else {
                            CaptainEvent219::Kill {
                                sub: 1,
                                victim_slot: slot.into(),
                                killer_slot: 3,
                                tick: 100,
                            }
                        };
                        game.observe_captain_219(keys[3], &event.encode().unwrap())
                            .unwrap()
                            .1
                    }
                };
                assert_eq!(winner, (slot == 2).then_some(3), "{path}: lost slot {slot}");
            }
        }
    }

    #[test]
    fn captain_mode_assigns_captains_and_settles_instant_win_on_219_kill() {
        let (mut room, round, a, b) = seeded_two_team_room();
        let seed = room.arm_captain_mode(round).unwrap();
        assert_eq!(seed.len(), 4);
        assert!(seed.iter().any(|(_, op, _)| *op == 204));
        assert!(seed.iter().any(|(_, op, _)| *op == 205));

        let hit = CaptainEvent219::Hit {
            sub: 0,
            victim_slot: 1,
            attacker_slot: 0,
            hp_remain: 50,
            tick: 100,
        }
        .encode()
        .unwrap();
        let (pkts, winner) = room.observe_captain_219(a, &hit).unwrap();
        assert_eq!(winner, None);
        assert_eq!(pkts.len(), 1);
        assert_eq!(pkts[0].1, 205);

        let kill = CaptainEvent219::Kill {
            sub: 1,
            victim_slot: 1,
            killer_slot: 0,
            tick: 120,
        }
        .encode()
        .unwrap();
        let (pkts, winner) = room.observe_captain_219(b, &kill).unwrap();
        assert_eq!(winner, Some(0));
        assert!(pkts.iter().any(|(_, op, _)| *op == 204));
    }

    #[test]
    fn coloring_blast_paints_cross_and_settles_leader_on_timeout() {
        let (mut room, round, _a, _b) = seeded_two_team_room();
        room.arm_f2_special_mode(round, SpecialMode::Coloring)
            .unwrap();
        let now = Instant::now();
        let seed = room.arm_f2_special_live_packets(round, now).unwrap();
        assert_eq!(seed.len(), 1);
        assert_eq!(seed[0].1, ColoringSync351::OPCODE);

        let painted = room.paint_f2_coloring_blast(round, 0, 6, 7, 2).unwrap();
        assert_eq!(painted.len(), 2);
        assert!(
            painted
                .iter()
                .all(|(_, op, _)| *op == ColoringSync351::OPCODE)
        );
        let decision = room
            .poll_f2_special_timeout(now + Duration::from_secs(121))
            .unwrap();
        assert!(decision.timed_out);
        let (r_id, seq, win) = (decision.round, decision.sequence, decision.winner);
        assert_eq!(win, Some(0));
        // Verify multi-swatch team IDs (e.g. Green swatch team == 3) never panic team_scores
        if let Some(m) = room.members.values_mut().find(|m| m.slot == 1) {
            m.team = 3;
        }
        let settled = room
            .settle_f2_special_mode(r_id, seq, win, RoomTeamSelector::Free)
            .unwrap();
        assert!(!settled.rank175.is_empty());
        let decoded = f2_result175::Result175::decode(&settled.rank175).unwrap();
        assert_eq!(decoded.participants[0].rank, 1);
        assert_eq!(decoded.participants[1].rank, 2);
        assert!(decoded.participants[0].score > 0);
    }

    #[test]
    fn coloring_death_does_not_end_round_and_tie_returns_draw() {
        let (mut room, round, a, _b) = seeded_two_team_room();
        room.arm_f2_special_mode(round, SpecialMode::Coloring)
            .unwrap();
        let now = Instant::now();
        room.arm_f2_special_live_packets(round, now).unwrap();
        // Respawn mode: one player dying must NOT end Coloring early.
        room.members.get_mut(&a.identity).unwrap().life.death = Some(now);
        assert!(
            room.poll_f2_special_timeout(now + Duration::from_secs(10))
                .is_none()
        );
        // Zero-vs-zero tie at timeout must produce Draw (winner = None).
        let decision = room
            .poll_f2_special_timeout(now + Duration::from_secs(90))
            .unwrap();
        assert!(decision.timed_out);
        assert_eq!(decision.winner, None);
        let settled = room
            .settle_f2_special_mode(
                decision.round,
                decision.sequence,
                None,
                RoomTeamSelector::Free,
            )
            .unwrap();
        let decoded = f2_result175::Result175::decode(&settled.rank175).unwrap();
        assert_eq!(decoded.outcome.code(), 1);
        assert!(decoded.participants.iter().all(|p| p.rank == 1));
    }

    #[test]
    fn rabbit_hamster_wriggle_track_scores_and_settle_leader_or_draw() {
        for mode in [
            SpecialMode::Rabbit,
            SpecialMode::Hamster,
            SpecialMode::Wriggle,
        ] {
            let (mut room, round, _a, b) = seeded_two_team_room();
            room.arm_f2_special_mode(round, mode).unwrap();
            let now = Instant::now();
            room.arm_f2_special_live_packets(round, now).unwrap();
            // Zero-vs-zero tie returns None instead of slot 0 team.
            let tie = room
                .poll_f2_special_timeout(now + Duration::from_secs(90))
                .unwrap();
            assert_eq!(tie.winner, None, "{mode:?} tie");
            let body = CatchTick159 { slot: 1 }.encode().unwrap();
            let (_pkts, early) = room
                .observe_f2_inround_live(b, CatchTick159::OPCODE, &body)
                .unwrap();
            assert_eq!(early, None);
            let lead = room
                .poll_f2_special_timeout(now + Duration::from_secs(90))
                .unwrap();
            assert_eq!(lead.winner, Some(3), "{mode:?} leader");
        }
    }
}
