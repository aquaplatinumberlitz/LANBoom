#![deny(unsafe_code)]

//! Opt-in, fail-closed settlement projection for the KR00967 result paths.
//!
//! The native reader has confirmed category routing and the `180` dispatch
//! split, but it has not established mode-family scoring or mission authority.
//! This module therefore only projects fields supplied by the caller and never
//! invents a winner, mission result, or mode mapping.

use std::collections::BTreeSet;

/// Mode family selected by the caller's already-validated room policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettlementMode {
    Standard,
    Zombie,
    Coloring,
    Popcade,
    MonPve,
    Baseball,
    Kart,
    Bula,
    Capong,
    CoOp,
    Stage,
    Special,
}

/// The result code stored by the native `175` reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultOutcome {
    Loss,
    Win,
    Draw,
    AllDead,
}

impl ResultOutcome {
    fn from_code(code: i32) -> Result<Self, SettlementError> {
        match code {
            0 => Ok(Self::Loss),
            2 => Ok(Self::Win),
            3 => Ok(Self::Draw),
            4 => Ok(Self::AllDead),
            other => Err(SettlementError::UnknownOutcome(other)),
        }
    }
}

/// Score data for one active participant in the result context.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParticipantScore {
    pub slot: u8,
    pub team: u8,
    pub score: u32,
    pub active: bool,
}

/// Input projection for `S->C 175`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Result175Input {
    /// Native category at result-context `+8`.
    pub category: u8,
    /// Initial result-context `+156`, unless the special outcome rule is set.
    pub initial_outcome: i32,
    /// Native game type at result-context `+143`.
    pub game_type: u32,
    /// Native result count at result-context `+148`.
    pub result_count: u32,
    /// Enables the measured `sub_13E3C20(4)` outcome rewrite.
    pub special_outcome_rule: bool,
    /// Indicates that the `sub_60F8D0` feature is disabled.
    pub bonus_feature_disabled: bool,
    /// Result-context `+20`; when non-zero native code stores this value / 30.
    pub bonus_context: u32,
    pub participants: Vec<ParticipantScore>,
    /// Server/runtime authority is not inferred. `None` means unknown.
    pub mission_clear: Option<bool>,
}

/// A deterministic score projection matching the confirmed category routes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScoreProjection {
    /// Categories 4 and 6 use a two-team score component.
    Teams { category: u8, scores: [u32; 2] },
    /// Generic categories use participant score callbacks.
    Participants(Vec<ParticipantScore>),
    /// Category 1 has no team-score switch action in the native reader.
    Suppressed { category: u8 },
}

/// Banner family selected without asserting an unmeasured native label.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultBanner {
    Standard,
    Team,
    Coloring,
    Popcade,
    Mission { clear: Option<bool> },
    Baseball,
    Kart,
    Bula,
    Capong,
    Special,
}

/// The deterministic MVP projection. Native MVP authority remains unknown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mvp {
    pub slot: u8,
    pub score: u32,
}

/// Computed fields for one `175` result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Result175Settlement {
    pub outcome: ResultOutcome,
    pub bonus: u32,
    pub score: ScoreProjection,
    pub banner: ResultBanner,
    pub mvp: Option<Mvp>,
    pub mission_clear: Option<bool>,
}

/// Input control bytes for `S->C 180`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Return180Input {
    /// Non-zero selects the special handler before the normal vtable path.
    pub special_dispatch: bool,
    /// Normal packet byte `+2`; `+3` is read only when this is true.
    pub has_mode: bool,
    pub mode: Option<u32>,
}

/// Confirmed return-branch projection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReturnBranch {
    StandardRoomReturn { mode: Option<u32> },
    CoOpStageTransition,
    SpecialModeBanner(ResultBanner),
}

/// Errors are deliberately narrow: unsupported or incomplete native inputs do
/// not produce a guessed result packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettlementError {
    Disabled,
    UnknownCategory(u8),
    UnknownOutcome(i32),
    DuplicateSlot(u8),
    InvalidTeam(u8),
    InvalidModeField,
}

/// An opt-in coordinator for the mode-specific `175` and `180` projections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct F2ResultSettlementCoordinator {
    mode: SettlementMode,
    enabled: bool,
}

impl F2ResultSettlementCoordinator {
    /// Construct an enabled coordinator for an explicit mode policy.
    pub const fn new(mode: SettlementMode) -> Self {
        Self {
            mode,
            enabled: true,
        }
    }

    /// Explicit opt-in spelling for callers that keep policy construction
    /// separate from transport setup.
    pub const fn opt_in(mode: SettlementMode) -> Self {
        Self::new(mode)
    }

    /// Construct a coordinator that cannot emit either projection.
    pub const fn disabled(mode: SettlementMode) -> Self {
        Self {
            mode,
            enabled: false,
        }
    }

    pub const fn mode(self) -> SettlementMode {
        self.mode
    }

    pub const fn is_enabled(self) -> bool {
        self.enabled
    }

    /// Compute the result/banner/MVP projection for `S->C 175`.
    pub fn settle_175(
        &self,
        input: &Result175Input,
    ) -> Result<Result175Settlement, SettlementError> {
        if !self.enabled {
            return Err(SettlementError::Disabled);
        }
        validate_participants(&input.participants)?;
        let category = validate_category(input.category)?;
        let outcome_code = if input.special_outcome_rule {
            if matches!(input.game_type, 14 | 17) {
                if input.result_count < 1 { 2 } else { 0 }
            } else if input.result_count < 1 {
                3
            } else {
                0
            }
        } else {
            input.initial_outcome
        };
        let outcome = ResultOutcome::from_code(outcome_code)?;
        let bonus = if input.bonus_context != 0 {
            input.bonus_context / 30
        } else if input.bonus_feature_disabled
            && input.game_type == 16
            && !matches!(outcome, ResultOutcome::Draw | ResultOutcome::AllDead)
        {
            55
        } else {
            0
        };
        let score = match category {
            4 | 6 => ScoreProjection::Teams {
                category,
                scores: team_scores(&input.participants),
            },
            1 => ScoreProjection::Suppressed { category },
            _ => ScoreProjection::Participants(active_scores(&input.participants)),
        };
        let mvp = input
            .participants
            .iter()
            .filter(|entry| entry.active)
            .max_by_key(|entry| (entry.score, u8::MAX - entry.slot))
            .map(|entry| Mvp {
                slot: entry.slot,
                score: entry.score,
            });
        let banner = self.banner(input.mission_clear);
        Ok(Result175Settlement {
            outcome,
            bonus,
            score,
            banner,
            mvp,
            mission_clear: input.mission_clear,
        })
    }

    /// Alias with the wire number in the method name for transport adapters.
    pub fn settle_result175(
        &self,
        input: &Result175Input,
    ) -> Result<Result175Settlement, SettlementError> {
        self.settle_175(input)
    }

    /// Route the `S->C 180` control body without applying an unflagged mode.
    pub fn settle_180(&self, input: Return180Input) -> Result<ReturnBranch, SettlementError> {
        if !self.enabled {
            return Err(SettlementError::Disabled);
        }
        if input.special_dispatch {
            return Ok(match self.mode {
                SettlementMode::CoOp | SettlementMode::Stage => ReturnBranch::CoOpStageTransition,
                SettlementMode::Special
                | SettlementMode::Coloring
                | SettlementMode::Popcade
                | SettlementMode::Zombie
                | SettlementMode::Baseball
                | SettlementMode::Kart
                | SettlementMode::Bula
                | SettlementMode::Capong
                | SettlementMode::MonPve => ReturnBranch::SpecialModeBanner(self.banner(None)),
                SettlementMode::Standard => ReturnBranch::StandardRoomReturn { mode: None },
            });
        }
        if input.has_mode && input.mode.is_none() {
            return Err(SettlementError::InvalidModeField);
        }
        Ok(ReturnBranch::StandardRoomReturn {
            mode: if input.has_mode { input.mode } else { None },
        })
    }

    /// Alias with the wire number in the method name for transport adapters.
    pub fn route_return180(&self, input: Return180Input) -> Result<ReturnBranch, SettlementError> {
        self.settle_180(input)
    }

    fn banner(&self, mission_clear: Option<bool>) -> ResultBanner {
        match self.mode {
            SettlementMode::Standard => ResultBanner::Standard,
            SettlementMode::Zombie => ResultBanner::Team,
            SettlementMode::Coloring => ResultBanner::Coloring,
            SettlementMode::Popcade => ResultBanner::Popcade,
            SettlementMode::MonPve | SettlementMode::CoOp | SettlementMode::Stage => {
                ResultBanner::Mission {
                    clear: mission_clear,
                }
            }
            SettlementMode::Baseball => ResultBanner::Baseball,
            SettlementMode::Kart => ResultBanner::Kart,
            SettlementMode::Bula => ResultBanner::Bula,
            SettlementMode::Capong => ResultBanner::Capong,
            SettlementMode::Special => ResultBanner::Special,
        }
    }
}

fn validate_category(category: u8) -> Result<u8, SettlementError> {
    if category <= 6 {
        Ok(category)
    } else {
        Err(SettlementError::UnknownCategory(category))
    }
}

fn validate_participants(entries: &[ParticipantScore]) -> Result<(), SettlementError> {
    let mut slots = BTreeSet::new();
    for entry in entries {
        if entry.team > 1 {
            return Err(SettlementError::InvalidTeam(entry.team));
        }
        if !slots.insert(entry.slot) {
            return Err(SettlementError::DuplicateSlot(entry.slot));
        }
    }
    Ok(())
}

fn active_scores(entries: &[ParticipantScore]) -> Vec<ParticipantScore> {
    let mut scores: Vec<_> = entries
        .iter()
        .copied()
        .filter(|entry| entry.active)
        .collect();
    scores.sort_unstable_by_key(|entry| entry.slot);
    scores
}

fn team_scores(entries: &[ParticipantScore]) -> [u32; 2] {
    let mut scores = [0_u32; 2];
    for entry in entries.iter().filter(|entry| entry.active) {
        scores[entry.team as usize] = scores[entry.team as usize].saturating_add(entry.score);
    }
    scores
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(category: u8) -> Result175Input {
        Result175Input {
            category,
            initial_outcome: 2,
            game_type: 0,
            result_count: 1,
            special_outcome_rule: false,
            bonus_feature_disabled: false,
            bonus_context: 0,
            participants: vec![
                ParticipantScore {
                    slot: 1,
                    team: 1,
                    score: 20,
                    active: true,
                },
                ParticipantScore {
                    slot: 0,
                    team: 0,
                    score: 20,
                    active: true,
                },
                ParticipantScore {
                    slot: 2,
                    team: 0,
                    score: 99,
                    active: false,
                },
            ],
            mission_clear: None,
        }
    }

    #[test]
    fn disabled_is_fail_closed_for_both_packets() {
        let coordinator = F2ResultSettlementCoordinator::disabled(SettlementMode::Standard);
        assert_eq!(
            coordinator.settle_175(&input(0)),
            Err(SettlementError::Disabled)
        );
        assert_eq!(
            coordinator.settle_180(Return180Input {
                special_dispatch: false,
                has_mode: false,
                mode: None,
            }),
            Err(SettlementError::Disabled)
        );
    }

    #[test]
    fn category_four_and_six_use_team_scores_and_category_one_is_suppressed() {
        let coordinator = F2ResultSettlementCoordinator::new(SettlementMode::Standard);
        assert_eq!(
            coordinator.settle_175(&input(4)).unwrap().score,
            ScoreProjection::Teams {
                category: 4,
                scores: [20, 20]
            }
        );
        assert_eq!(
            coordinator.settle_175(&input(6)).unwrap().score,
            ScoreProjection::Teams {
                category: 6,
                scores: [20, 20]
            }
        );
        assert_eq!(
            coordinator.settle_175(&input(1)).unwrap().score,
            ScoreProjection::Suppressed { category: 1 }
        );
    }

    #[test]
    fn special_outcome_and_bonus_rules_match_confirmed_reader_conditions() {
        let coordinator = F2ResultSettlementCoordinator::new(SettlementMode::Standard);
        let mut value = input(0);
        value.special_outcome_rule = true;
        value.game_type = 14;
        value.result_count = 0;
        value.bonus_feature_disabled = true;
        value.game_type = 16;
        // Type 16 follows the non-14/17 branch and therefore produces draw.
        assert_eq!(
            coordinator.settle_175(&value).unwrap().outcome,
            ResultOutcome::Draw
        );
        value.special_outcome_rule = false;
        value.initial_outcome = 2;
        assert_eq!(coordinator.settle_175(&value).unwrap().bonus, 55);
        value.bonus_context = 90;
        assert_eq!(coordinator.settle_175(&value).unwrap().bonus, 3);
    }

    #[test]
    fn mvp_is_highest_active_score_with_lowest_slot_tie_break() {
        let coordinator = F2ResultSettlementCoordinator::new(SettlementMode::Standard);
        let result = coordinator.settle_175(&input(0)).unwrap();
        assert_eq!(result.mvp, Some(Mvp { slot: 0, score: 20 }));
    }

    #[test]
    fn mode_banners_preserve_unknown_mission_authority() {
        let coordinator = F2ResultSettlementCoordinator::new(SettlementMode::MonPve);
        let result = coordinator.settle_175(&input(0)).unwrap();
        assert_eq!(result.mission_clear, None);
        assert_eq!(result.banner, ResultBanner::Mission { clear: None });
        let mut clear = input(0);
        clear.mission_clear = Some(true);
        assert_eq!(
            coordinator.settle_175(&clear).unwrap().banner,
            ResultBanner::Mission { clear: Some(true) }
        );
    }

    #[test]
    fn return_normal_mode_flag_controls_mode_read_and_special_routes() {
        let standard = F2ResultSettlementCoordinator::new(SettlementMode::Standard);
        assert_eq!(
            standard
                .settle_180(Return180Input {
                    special_dispatch: false,
                    has_mode: false,
                    mode: Some(42),
                })
                .unwrap(),
            ReturnBranch::StandardRoomReturn { mode: None }
        );
        assert_eq!(
            standard
                .settle_180(Return180Input {
                    special_dispatch: false,
                    has_mode: true,
                    mode: Some(42),
                })
                .unwrap(),
            ReturnBranch::StandardRoomReturn { mode: Some(42) }
        );
        assert_eq!(
            standard.settle_180(Return180Input {
                special_dispatch: false,
                has_mode: true,
                mode: None,
            }),
            Err(SettlementError::InvalidModeField)
        );
        let coop = F2ResultSettlementCoordinator::new(SettlementMode::CoOp);
        assert_eq!(
            coop.settle_180(Return180Input {
                special_dispatch: true,
                has_mode: false,
                mode: None,
            })
            .unwrap(),
            ReturnBranch::CoOpStageTransition
        );
    }

    #[test]
    fn malformed_category_or_roster_fails_closed() {
        let coordinator = F2ResultSettlementCoordinator::new(SettlementMode::Standard);
        assert_eq!(
            coordinator.settle_175(&input(7)),
            Err(SettlementError::UnknownCategory(7))
        );
        let mut duplicate = input(0);
        duplicate.participants[1].slot = duplicate.participants[0].slot;
        assert_eq!(
            coordinator.settle_175(&duplicate),
            Err(SettlementError::DuplicateSlot(1))
        );
        let mut invalid_team = input(0);
        invalid_team.participants[0].team = 2;
        assert_eq!(
            coordinator.settle_175(&invalid_team),
            Err(SettlementError::InvalidTeam(2))
        );
    }
}
