//! Room-owned F2 probe state. Native reports only supply bounded observations.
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
        CapongCommand231, CatchTick159, ColoringCommand229, GumihoCommand236, RoleCommand,
        SuperFighterReport256, ZombieCommand182,
    },
    f2_result175,
};
use std::io;

const REPORT_LIMIT: usize = 2048;
const REPORT_BYTES: usize = 4096;

#[derive(Clone, Debug)]
pub(super) struct F2SpecialRound {
    bridge: F2InRoundBridge,
    settlement: F2ResultSettlementCoordinator,
    reports: usize,
}

#[derive(Debug)]
pub struct F2SpecialResult {
    pub rank175: Vec<u8>,
    pub return180: Vec<u8>,
}

impl Room {
    pub fn arm_f2_special_mode(&mut self, round: u64, mode: SpecialMode) -> io::Result<()> {
        self.validate_enable_f2_special_mode_authority()?;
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
        let mode = match mode {
            SpecialMode::Zombie => SettlementMode::Zombie,
            SpecialMode::Coloring => SettlementMode::Coloring,
            SpecialMode::Capong => SettlementMode::Capong,
            _ => SettlementMode::Special,
        };
        self.f2_special = Some(F2SpecialRound {
            bridge,
            settlement: F2ResultSettlementCoordinator::opt_in(mode),
            reports: 0,
        });
        Ok(())
    }

    pub fn f2_special_mode(&self) -> Option<SpecialMode> {
        self.f2_special
            .as_ref()
            .map(|session| session.bridge.mode())
    }

    pub(crate) fn handles_f2_inround(&self, opcode: u32) -> bool {
        self.enable_f2_special_mode_authority()
            && matches!(self.phase, Phase::Armed { .. })
            && self.f2_special_mode().is_some_and(|mode| {
                matches!(
                    (mode, opcode),
                    (SpecialMode::Zombie, ZombieCommand182::OPCODE)
                        | (SpecialMode::Coloring, ColoringCommand229::OPCODE)
                        | (SpecialMode::Capong, CapongCommand231::OPCODE)
                        | (SpecialMode::Gumiho, GumihoCommand236::OPCODE)
                        | (
                            SpecialMode::Hamster | SpecialMode::Rabbit,
                            CatchTick159::OPCODE
                        )
                        | (SpecialMode::SuperFighter, SuperFighterReport256::OPCODE)
                )
            })
    }

    pub(crate) fn observe_f2_inround(
        &mut self,
        member: Membership,
        opcode: u32,
        body: &[u8],
    ) -> io::Result<()> {
        if !self.current(member) || !self.handles_f2_inround(opcode) || body.len() > REPORT_BYTES {
            return Err(io::Error::other(
                "F2 special report outside current round or bounds",
            ));
        }
        let Phase::Armed { round } = self.phase else {
            return Err(io::Error::other("F2 special report outside armed round"));
        };
        let session = self.f2_special.as_mut().expect("routed F2 session");
        if session.reports >= REPORT_LIMIT {
            return Ok(());
        }
        let slot = match opcode {
            ZombieCommand182::OPCODE => role_slot(ZombieCommand182::decode(body)?.0),
            GumihoCommand236::OPCODE => role_slot(GumihoCommand236::decode(body)?.0),
            CatchTick159::OPCODE => Some(CatchTick159::decode(body)?.slot),
            ColoringCommand229::OPCODE => {
                ColoringCommand229::decode(body)?;
                None
            }
            CapongCommand231::OPCODE => {
                CapongCommand231::decode(body)?;
                None
            }
            SuperFighterReport256::OPCODE => {
                SuperFighterReport256::decode(body)?;
                None
            }
            _ => unreachable!("routed F2 opcode"),
        };
        if let Some(slot) = slot
            && !self
                .members
                .values()
                .any(|peer| peer.slot == slot && peer.key.connection == member.connection)
        {
            return Err(io::Error::other("F2 special report slot owner mismatch"));
        }
        session
            .bridge
            .dispatch(
                round,
                (session.reports + 1) as u64,
                Event::Tick {
                    now_ms: (session.reports as u64 + 1) * 1_000,
                },
            )
            .map_err(|error| io::Error::other(format!("F2 special bridge: {error:?}")))?;
        session.reports += 1;
        Ok(())
    }

    /// Apply an explicitly authorized probe winner. The native reports do not
    /// supply a winner or a score. Project only win/loss ranks on the known
    /// player result carrier; the special result context has no pinned layout.
    pub fn settle_f2_special_mode(
        &mut self,
        round: u64,
        sequence: u64,
        winner: u8,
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
        if !self.members.values().any(|member| member.team == winner) {
            return Err(io::Error::other(
                "F2 special winner team is not in the roster",
            ));
        }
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
                .map(|member| ParticipantScore {
                    slot: member.slot,
                    team: member.team,
                    score: session.bridge.score(member.team),
                    active: true,
                })
                .collect(),
            mission_clear: None,
        };
        let settlement = session
            .settlement
            .settle_175(&input)
            .map_err(|error| io::Error::other(format!("F2 special settlement: {error:?}")))?;
        let outcome = if winner == input.participants[0].team {
            2
        } else {
            0
        };
        let mut result = f2_result175::Result175::new(
            input.category,
            outcome,
            settlement.bonus,
            input
                .participants
                .iter()
                .map(|participant| {
                    f2_result175::ResultParticipant175::new(
                        participant.slot,
                        0,
                        participant.score,
                        0,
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
        // Finish only after the entire candidate projection validates. Never
        // send the bridge's normalized event payload as a native component body.
        session
            .bridge
            .dispatch(
                round,
                sequence,
                Event::End {
                    winner: Some(winner),
                },
            )
            .map_err(|error| io::Error::other(format!("F2 special bridge: {error:?}")))?;
        self.end(round)?;
        Ok(F2SpecialResult { rank175, return180 })
    }
}

fn role_slot(command: RoleCommand) -> Option<u8> {
    match command {
        RoleCommand::Kind0 { .. } => None,
        RoleCommand::Kind2 { slot, .. }
        | RoleCommand::Kind3 { slot, .. }
        | RoleCommand::Kind4 { slot, .. }
        | RoleCommand::Kind5 { slot } => Some(slot),
    }
}

pub(crate) fn is_f2_inround_opcode(opcode: u32) -> bool {
    matches!(
        opcode,
        CatchTick159::OPCODE
            | ZombieCommand182::OPCODE
            | ColoringCommand229::OPCODE
            | CapongCommand231::OPCODE
            | GumihoCommand236::OPCODE
            | SuperFighterReport256::OPCODE
    )
}
