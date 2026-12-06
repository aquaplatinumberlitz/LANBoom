//! Opt-in B2 in-round event dispatch for the measured KR00967 special-mode
//! component layouts.  This adapter owns no lobby admission and never treats
//! a client packet as authority: callers provide the ordered event stream.
#![deny(unsafe_code)]

use crate::room_modes::runtime::{Action, Applied, Player, Runtime, Setup};
use std::collections::{BTreeMap, BTreeSet};

const MAX_TICK_STEP_MS: u64 = 60_000;
const MAX_COORD: u16 = 1_023;
const MAX_SCORE_DELTA: i32 = 1_000;
const MAX_OBJECT: u32 = 4_096;
const MAX_PAYLOAD: usize = 32;

/// B2 families with an explicit opt-in dispatch route.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Ord, PartialOrd)]
pub enum SpecialMode {
    Zombie,
    RescueEt,
    Cahero,
    Coloring,
    Capong,
    Clover,
    SnowyFields,
    Gumiho,
    Hamster,
    Rabbit,
    SuperFighter,
    Bula,
    Baseball,
    Kart,
    PopcadeA,
    PopcadeB,
    PopcadeC,
    Wriggle,
    Zzolman,
}

impl SpecialMode {
    /// Parse the exact catalog spelling.  Aliases are deliberately not
    /// accepted because distinct KR mode IDs are not interchangeable.
    pub fn parse(name: &str) -> Result<Self, BridgeError> {
        match name {
            "Zombie" => Ok(Self::Zombie),
            "RescueET" => Ok(Self::RescueEt),
            "CAhero" => Ok(Self::Cahero),
            "Coloring" => Ok(Self::Coloring),
            "CAPong" => Ok(Self::Capong),
            "Clover" => Ok(Self::Clover),
            "SnowyFields" => Ok(Self::SnowyFields),
            "Gumiho" => Ok(Self::Gumiho),
            "Hamster" => Ok(Self::Hamster),
            "Rabbit" => Ok(Self::Rabbit),
            "SuperFighter" => Ok(Self::SuperFighter),
            "Bula" => Ok(Self::Bula),
            "Baseball" => Ok(Self::Baseball),
            "Kart" => Ok(Self::Kart),
            "PopcadeA" => Ok(Self::PopcadeA),
            "PopcadeB" => Ok(Self::PopcadeB),
            "PopcadeC" => Ok(Self::PopcadeC),
            "Wriggle" => Ok(Self::Wriggle),
            "Zzolman" => Ok(Self::Zzolman),
            _ => Err(BridgeError::InvalidMode),
        }
    }

    pub const fn wire_opcode(self) -> u16 {
        match self {
            Self::Zombie => 212,
            Self::RescueEt | Self::Gumiho => 357,
            Self::Cahero | Self::SuperFighter => 659,
            Self::Coloring => 351,
            Self::Capong | Self::Baseball | Self::Kart => 353,
            Self::Clover | Self::Hamster | Self::Rabbit => 182,
            Self::SnowyFields => 229,
            Self::Bula => 208,
            Self::PopcadeA | Self::PopcadeB | Self::PopcadeC | Self::Wriggle | Self::Zzolman => 186,
        }
    }

    fn accepts(self, event: EventKind) -> bool {
        match self {
            Self::Zombie | Self::Gumiho => matches!(
                event,
                EventKind::Tick
                    | EventKind::Infection
                    | EventKind::Rescue
                    | EventKind::ScoreDelta
                    | EventKind::End
            ),
            Self::RescueEt | Self::Bula => matches!(
                event,
                EventKind::Tick | EventKind::Rescue | EventKind::ScoreDelta | EventKind::End
            ),
            Self::Cahero => {
                matches!(
                    event,
                    EventKind::Tick | EventKind::ScoreDelta | EventKind::End
                )
            }
            Self::Coloring => matches!(
                event,
                EventKind::Tick | EventKind::TileOwnership | EventKind::ScoreDelta | EventKind::End
            ),
            Self::Capong | Self::Baseball | Self::Kart => matches!(
                event,
                EventKind::Tick | EventKind::Ball | EventKind::ScoreDelta | EventKind::End
            ),
            Self::Clover
            | Self::SnowyFields
            | Self::Hamster
            | Self::Rabbit
            | Self::SuperFighter
            | Self::PopcadeA
            | Self::PopcadeB
            | Self::PopcadeC
            | Self::Wriggle
            | Self::Zzolman => {
                matches!(
                    event,
                    EventKind::Tick | EventKind::ScoreDelta | EventKind::End
                )
            }
        }
    }
}

/// Ordered, server-authoritative transitions accepted by the bridge.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Tick {
        now_ms: u64,
    },
    Infection {
        actor: u8,
        target: u8,
    },
    Rescue {
        rescuer: u8,
        target: u8,
    },
    Ball {
        object: u32,
        x: u16,
        y: u16,
        team: u8,
    },
    TileOwnership {
        x: u16,
        y: u16,
        owner: u8,
    },
    ScoreDelta {
        team: u8,
        delta: i32,
    },
    End {
        winner: Option<u8>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EventKind {
    Tick,
    Infection,
    Rescue,
    Ball,
    TileOwnership,
    ScoreDelta,
    End,
}

impl Event {
    const fn kind(self) -> EventKind {
        match self {
            Self::Tick { .. } => EventKind::Tick,
            Self::Infection { .. } => EventKind::Infection,
            Self::Rescue { .. } => EventKind::Rescue,
            Self::Ball { .. } => EventKind::Ball,
            Self::TileOwnership { .. } => EventKind::TileOwnership,
            Self::ScoreDelta { .. } => EventKind::ScoreDelta,
            Self::End { .. } => EventKind::End,
        }
    }
}

/// A deterministic #884 state-sync frame.  `payload` is the primitive field
/// sequence documented for the selected component; it is never client data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StateSyncFrame {
    pub opcode: u16,
    pub subtype: u16,
    pub payload: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BridgeError {
    InvalidMode,
    NoRound,
    WrongRound,
    SequenceGap,
    Finished,
    UnsupportedEvent,
    InvalidPayload(&'static str),
    TickTooFar,
    RuntimeRejected,
}

#[derive(Clone, Default)]
struct State {
    now_ms: u64,
    infected: BTreeSet<u8>,
    tiles: BTreeMap<(u16, u16), u8>,
    scores: BTreeMap<u8, u32>,
    ball: Option<(u32, u16, u16, u8)>,
    ended: Option<Option<u8>>,
}

/// B2 dispatcher.  Construct with [`Self::new`] for a purely deterministic
/// wire/state adapter, or attach a `room_modes::runtime::Runtime` with
/// [`Self::with_runtime`] to apply compatible transitions atomically.
#[derive(Clone)]
pub struct F2InRoundBridge {
    mode: SpecialMode,
    runtime: Option<Runtime>,
    round_id: Option<u64>,
    last_sequence: u64,
    runtime_sequence: u64,
    state: State,
}

impl std::fmt::Debug for F2InRoundBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("F2InRoundBridge")
            .field("mode", &self.mode)
            .field("round_id", &self.round_id)
            .finish_non_exhaustive()
    }
}

impl F2InRoundBridge {
    pub fn new(mode: SpecialMode) -> Self {
        Self {
            mode,
            runtime: None,
            round_id: None,
            last_sequence: 0,
            runtime_sequence: 0,
            state: State::default(),
        }
    }

    #[allow(dead_code)]
    pub(crate) fn with_runtime(mode: SpecialMode, runtime: Runtime) -> Self {
        Self {
            mode,
            runtime: Some(runtime),
            round_id: None,
            last_sequence: 0,
            runtime_sequence: 0,
            state: State::default(),
        }
    }

    pub const fn mode(&self) -> SpecialMode {
        self.mode
    }

    /// Begin a round when the runtime is managed by the caller.
    pub fn begin_round(&mut self, id: u64) -> Result<(), BridgeError> {
        if id == 0 || self.round_id.is_some_and(|current| id <= current) {
            return Err(BridgeError::WrongRound);
        }
        self.round_id = Some(id);
        self.last_sequence = 0;
        self.runtime_sequence = 0;
        self.state = State::default();
        Ok(())
    }

    pub fn start_round(&mut self, id: u64) -> Result<(), BridgeError> {
        self.begin_round(id)
    }

    /// Install the same round in the wrapped room-mode runtime and bridge.
    #[allow(dead_code)]
    pub(crate) fn start_runtime_round(
        &mut self,
        id: u64,
        players: &[Player],
        setup: Setup,
    ) -> Result<(), BridgeError> {
        if id == 0 || self.round_id.is_some_and(|current| id <= current) {
            return Err(BridgeError::WrongRound);
        }
        let runtime = self.runtime.as_mut().ok_or(BridgeError::NoRound)?;
        runtime
            .start_round(id, players, setup)
            .map_err(|_| BridgeError::RuntimeRejected)?;
        self.begin_round(id)
    }

    pub fn dispatch(
        &mut self,
        round_id: u64,
        sequence: u64,
        event: Event,
    ) -> Result<Vec<StateSyncFrame>, BridgeError> {
        if self.round_id != Some(round_id) {
            return Err(if self.round_id.is_some() {
                BridgeError::WrongRound
            } else {
                BridgeError::NoRound
            });
        }
        if sequence == 0 || sequence != self.last_sequence.saturating_add(1) {
            return Err(BridgeError::SequenceGap);
        }
        if self.state.ended.is_some() {
            return Err(BridgeError::Finished);
        }
        self.validate(event)?;
        let runtime_applied = self.apply_runtime(round_id, event)?;
        if runtime_applied == Some(Applied::Replay) {
            return Ok(Vec::new());
        }
        self.commit(event);
        self.last_sequence = sequence;
        let mut frames = vec![self.frame(event)];
        if let Some(runtime) = self.runtime.as_ref()
            && let Some(outcome) = runtime.outcome()
            && !matches!(outcome, crate::room_modes::runtime::Outcome::Playing)
            && self.state.ended.is_none()
        {
            self.state.ended = Some(match outcome {
                crate::room_modes::runtime::Outcome::Winner(team) => Some(team),
                crate::room_modes::runtime::Outcome::Unresolved => None,
                crate::room_modes::runtime::Outcome::Playing => None,
            });
            frames.push(self.end_frame(self.state.ended.flatten()));
        }
        Ok(frames)
    }

    pub const fn next_sequence(&self) -> u64 {
        self.last_sequence.saturating_add(1)
    }

    pub fn score(&self, team: u8) -> u32 {
        self.state.scores.get(&team).copied().unwrap_or(0)
    }

    pub fn tile_owner(&self, x: u16, y: u16) -> Option<u8> {
        self.state.tiles.get(&(x, y)).copied()
    }

    pub fn ball(&self) -> Option<(u32, u16, u16, u8)> {
        self.state.ball
    }

    fn validate(&self, event: Event) -> Result<(), BridgeError> {
        if !self.mode.accepts(event.kind()) {
            return Err(BridgeError::UnsupportedEvent);
        }
        match event {
            Event::Tick { now_ms } => {
                if now_ms < self.state.now_ms {
                    return Err(BridgeError::InvalidPayload("clock_reversed"));
                }
                if now_ms - self.state.now_ms > MAX_TICK_STEP_MS {
                    return Err(BridgeError::TickTooFar);
                }
            }
            Event::Infection { actor, target } => {
                if actor == target || self.state.infected.contains(&target) {
                    return Err(BridgeError::InvalidPayload("infection"));
                }
            }
            Event::Rescue { rescuer, target } => {
                if rescuer == target || !self.state.infected.contains(&target) {
                    return Err(BridgeError::InvalidPayload("rescue"));
                }
            }
            Event::Ball { object, x, y, .. } => {
                if object >= MAX_OBJECT || x > MAX_COORD || y > MAX_COORD {
                    return Err(BridgeError::InvalidPayload("ball"));
                }
            }
            Event::TileOwnership { x, y, .. } if x > MAX_COORD || y > MAX_COORD => {
                return Err(BridgeError::InvalidPayload("tile"));
            }
            Event::TileOwnership { .. } => {}
            Event::ScoreDelta { delta, .. } if delta.unsigned_abs() > MAX_SCORE_DELTA as u32 => {
                return Err(BridgeError::InvalidPayload("score_delta"));
            }
            Event::ScoreDelta { team, delta } if delta < 0 => {
                if self.score(team) < delta.unsigned_abs() {
                    return Err(BridgeError::InvalidPayload("score_underflow"));
                }
            }
            Event::ScoreDelta { .. } => {}
            Event::End { .. } => {}
        }
        Ok(())
    }

    fn apply_runtime(
        &mut self,
        round_id: u64,
        event: Event,
    ) -> Result<Option<Applied>, BridgeError> {
        let Some(runtime) = self.runtime.as_mut() else {
            return Ok(None);
        };
        let runtime_sequence = self.runtime_sequence.saturating_add(1);
        let applied = match event {
            Event::Tick { now_ms } => {
                runtime.apply(round_id, runtime_sequence, Action::AdvanceTo(now_ms))
            }
            Event::Infection { target, .. } => {
                let slots = [target];
                runtime.apply(round_id, runtime_sequence, Action::Defeat(&slots))
            }
            Event::Rescue { target, .. } => {
                runtime.apply(round_id, runtime_sequence, Action::Respawn(target))
            }
            Event::End { winner } => {
                runtime.apply(round_id, runtime_sequence, Action::Objective(winner))
            }
            Event::Ball { .. } | Event::TileOwnership { .. } | Event::ScoreDelta { .. } => {
                return Ok(None);
            }
        }
        .map_err(|_| BridgeError::RuntimeRejected)?;
        if applied == Applied::Applied {
            self.runtime_sequence = runtime_sequence;
        }
        Ok(Some(applied))
    }

    fn commit(&mut self, event: Event) {
        match event {
            Event::Tick { now_ms } => self.state.now_ms = now_ms,
            Event::Infection { target, .. } => {
                self.state.infected.insert(target);
            }
            Event::Rescue { target, .. } => {
                self.state.infected.remove(&target);
            }
            Event::Ball { object, x, y, team } => self.state.ball = Some((object, x, y, team)),
            Event::TileOwnership { x, y, owner } => {
                self.state.tiles.insert((x, y), owner);
            }
            Event::ScoreDelta { team, delta } => {
                let score = self.state.scores.entry(team).or_default();
                if delta >= 0 {
                    *score = score.saturating_add(delta as u32);
                } else {
                    *score = score.saturating_sub(delta.unsigned_abs());
                }
            }
            Event::End { winner } => self.state.ended = Some(winner),
        }
    }

    fn frame(&self, event: Event) -> StateSyncFrame {
        let (subtype, payload) = match event {
            Event::Tick { now_ms } => (0, now_ms.to_le_bytes().to_vec()),
            Event::Infection { actor, target } => (1, vec![actor, target]),
            Event::Rescue { rescuer, target } => (2, vec![rescuer, target]),
            Event::Ball { object, x, y, team } => {
                let mut payload = Vec::with_capacity(11);
                payload.extend_from_slice(&object.to_le_bytes());
                payload.extend_from_slice(&x.to_le_bytes());
                payload.extend_from_slice(&y.to_le_bytes());
                payload.push(team);
                (3, payload)
            }
            Event::TileOwnership { x, y, owner } => {
                let mut payload = Vec::with_capacity(5);
                payload.extend_from_slice(&x.to_le_bytes());
                payload.extend_from_slice(&y.to_le_bytes());
                payload.push(owner);
                (4, payload)
            }
            Event::ScoreDelta { team, delta } => {
                let mut payload = Vec::with_capacity(5);
                payload.push(team);
                payload.extend_from_slice(&delta.to_le_bytes());
                (5, payload)
            }
            Event::End { winner } => (6, vec![winner.unwrap_or(u8::MAX)]),
        };
        debug_assert!(payload.len() <= MAX_PAYLOAD);
        StateSyncFrame {
            opcode: self.mode.wire_opcode(),
            subtype,
            payload,
        }
    }

    fn end_frame(&self, winner: Option<u8>) -> StateSyncFrame {
        StateSyncFrame {
            opcode: self.mode.wire_opcode(),
            subtype: 6,
            payload: vec![winner.unwrap_or(u8::MAX)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bridge(mode: SpecialMode) -> F2InRoundBridge {
        let mut bridge = F2InRoundBridge::new(mode);
        bridge.begin_round(7).expect("round");
        bridge
    }

    #[test]
    fn validates_all_special_mode_names_and_rejects_aliases() {
        for name in [
            "Zombie",
            "RescueET",
            "CAhero",
            "Coloring",
            "CAPong",
            "Clover",
            "SnowyFields",
        ] {
            assert!(SpecialMode::parse(name).is_ok(), "{name}");
        }
        assert_eq!(SpecialMode::parse("zombie"), Err(BridgeError::InvalidMode));
        assert_eq!(SpecialMode::parse("Unknown"), Err(BridgeError::InvalidMode));
    }

    #[test]
    fn zombie_infection_rescue_tick_and_end_are_ordered() {
        let mut bridge = bridge(SpecialMode::Zombie);
        assert_eq!(
            bridge
                .dispatch(7, 1, Event::Tick { now_ms: 10 })
                .expect("tick")
                .len(),
            1
        );
        bridge
            .dispatch(
                7,
                2,
                Event::Infection {
                    actor: 1,
                    target: 2,
                },
            )
            .expect("infection");
        bridge
            .dispatch(
                7,
                3,
                Event::Rescue {
                    rescuer: 1,
                    target: 2,
                },
            )
            .expect("rescue");
        let frames = bridge
            .dispatch(7, 4, Event::End { winner: Some(1) })
            .expect("end");
        assert_eq!(frames[0].subtype, 6);
        assert_eq!(frames[0].payload, vec![1]);
    }

    #[test]
    fn rescue_et_rejects_infection_and_accepts_rescue_after_no_runtime() {
        let mut bridge = bridge(SpecialMode::RescueEt);
        assert_eq!(
            bridge.dispatch(
                7,
                1,
                Event::Infection {
                    actor: 1,
                    target: 2
                }
            ),
            Err(BridgeError::UnsupportedEvent)
        );
        assert_eq!(
            bridge.dispatch(
                7,
                1,
                Event::Rescue {
                    rescuer: 1,
                    target: 2
                }
            ),
            Err(BridgeError::InvalidPayload("rescue"))
        );
    }

    #[test]
    fn cahero_clover_and_snowy_fields_accept_bounded_scores() {
        for mode in [
            SpecialMode::Cahero,
            SpecialMode::Clover,
            SpecialMode::SnowyFields,
        ] {
            let mut bridge = bridge(mode);
            let frame = bridge
                .dispatch(7, 1, Event::ScoreDelta { team: 0, delta: 3 })
                .expect("score");
            assert_eq!(frame[0].opcode, mode.wire_opcode());
            assert_eq!(bridge.score(0), 3);
        }
    }

    #[test]
    fn coloring_tile_ownership_and_capong_ball_are_bounded() {
        let mut coloring = bridge(SpecialMode::Coloring);
        coloring
            .dispatch(
                7,
                1,
                Event::TileOwnership {
                    x: 2,
                    y: 3,
                    owner: 1,
                },
            )
            .expect("tile");
        assert_eq!(coloring.tile_owner(2, 3), Some(1));
        assert_eq!(
            coloring.dispatch(
                7,
                2,
                Event::TileOwnership {
                    x: MAX_COORD + 1,
                    y: 0,
                    owner: 1
                }
            ),
            Err(BridgeError::InvalidPayload("tile"))
        );

        let mut capong = bridge(SpecialMode::Capong);
        capong
            .dispatch(
                7,
                1,
                Event::Ball {
                    object: 3,
                    x: 20,
                    y: 21,
                    team: 0,
                },
            )
            .expect("ball");
        assert_eq!(
            capong.dispatch(
                7,
                2,
                Event::Ball {
                    object: MAX_OBJECT,
                    x: 0,
                    y: 0,
                    team: 0
                }
            ),
            Err(BridgeError::InvalidPayload("ball"))
        );
    }

    #[test]
    fn invalid_sequence_tick_and_score_fail_closed_without_mutation() {
        let mut bridge = bridge(SpecialMode::Zombie);
        assert_eq!(
            bridge.dispatch(7, 2, Event::Tick { now_ms: 1 }),
            Err(BridgeError::SequenceGap)
        );
        assert_eq!(bridge.score(0), 0);
        assert_eq!(
            bridge.dispatch(
                7,
                1,
                Event::Tick {
                    now_ms: MAX_TICK_STEP_MS + 1
                }
            ),
            Err(BridgeError::TickTooFar)
        );
        assert_eq!(bridge.score(0), 0);
        bridge
            .dispatch(7, 1, Event::ScoreDelta { team: 0, delta: 4 })
            .expect("score");
        assert_eq!(
            bridge.dispatch(7, 2, Event::ScoreDelta { team: 0, delta: -5 }),
            Err(BridgeError::InvalidPayload("score_underflow"))
        );
        assert_eq!(bridge.score(0), 4);
    }
}
