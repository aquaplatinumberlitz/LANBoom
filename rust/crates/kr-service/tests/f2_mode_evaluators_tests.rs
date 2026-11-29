use kr_service::f2_mode_evaluators::{
    Evaluation, EvaluationError as Error, InfectionRole, KartState, MAX_SLOTS, Mode, ModeState,
    Participant, PlayerOutcome, PopcadeState, Result175Row, RoundOutcome, RoundPhase, ScoreBy,
    ScoreFinish, ScoreRule, SlotCount, SlotRole, SlotScores, TeamScore, TeamScores, evaluate,
};

const ROSTER: [Participant; 3] = [player(7, 3), player(1, 0), player(4, 3)];
const END_RULE: ScoreRule = ScoreRule {
    finish: ScoreFinish::RoundEnd,
    max_total: 32,
};

const fn player(slot: u8, team: u8) -> Participant {
    Participant { slot, team }
}

const fn count(slot: u8, count: u32) -> SlotCount {
    SlotCount { slot, count }
}

const fn score(team: u8, score: u32) -> TeamScore {
    TeamScore { team, score }
}

const fn role(slot: u8, role: InfectionRole) -> SlotRole {
    SlotRole { slot, role }
}

fn team_scores(scores: &[TeamScore], rule: ScoreRule) -> TeamScores<'_> {
    TeamScores { scores, rule }
}

fn slot_scores(counts: &[SlotCount], by: ScoreBy, rule: ScoreRule) -> SlotScores<'_> {
    SlotScores { counts, by, rule }
}

fn rows(evaluation: &Evaluation) -> Vec<(u8, u8, PlayerOutcome, Option<u32>)> {
    evaluation
        .project_175()
        .expect("decided round")
        .rows()
        .map(
            |&Result175Row {
                 slot,
                 team,
                 outcome,
                 score,
             }| (slot, team, outcome, score),
        )
        .collect()
}

#[test]
fn infection_modes_follow_authoritative_roles_instead_of_room_teams() {
    let mixed = [
        role(4, InfectionRole::Infected),
        role(7, InfectionRole::Human),
        role(1, InfectionRole::Infected),
    ];
    let converted = ROSTER.map(|p| role(p.slot, InfectionRole::Infected));
    let cured = ROSTER.map(|p| role(p.slot, InfectionRole::Human));
    for (mode, mixed, converted, cured) in [
        (
            Mode::Zombie,
            ModeState::Zombie(&mixed),
            ModeState::Zombie(&converted),
            ModeState::Zombie(&cured),
        ),
        (
            Mode::Gumiho,
            ModeState::Gumiho(&mixed),
            ModeState::Gumiho(&converted),
            ModeState::Gumiho(&cured),
        ),
    ] {
        for state in [mixed, cured] {
            let pending = evaluate(&ROSTER, RoundPhase::Playing, state).unwrap();
            assert_eq!(pending.outcome(), RoundOutcome::Playing);
            assert_eq!(pending.project_175(), None);
        }

        let humans = evaluate(&ROSTER, RoundPhase::Ended, mixed).unwrap();
        let projection = humans.project_175().unwrap();
        assert_eq!(projection.mode, mode);
        assert_eq!(
            projection.outcome,
            RoundOutcome::RoleWin(InfectionRole::Human)
        );
        assert_eq!(
            rows(&humans),
            [
                (1, 0, PlayerOutcome::Loss, None),
                (4, 3, PlayerOutcome::Loss, None),
                (7, 3, PlayerOutcome::Win, None),
            ]
        );

        let infected = evaluate(&ROSTER, RoundPhase::Playing, converted).unwrap();
        assert_eq!(
            infected.outcome(),
            RoundOutcome::RoleWin(InfectionRole::Infected)
        );
        assert!(
            rows(&infected)
                .iter()
                .all(|row| row.2 == PlayerOutcome::Win)
        );
    }
}

#[test]
fn paired_team_scores_wait_for_closure_or_an_explicit_target() {
    let scores = [score(3, 9), score(0, 5)];
    let coloring = ModeState::Coloring(team_scores(&scores, END_RULE));
    let underway = evaluate(&ROSTER, RoundPhase::Playing, coloring).unwrap();
    assert_eq!(underway.outcome(), RoundOutcome::Playing);
    assert_eq!(underway.score(7), Some(9));
    assert_eq!(underway.score(6), None);
    assert_eq!(underway.score(u8::MAX), None);
    assert_eq!(underway.project_175(), None);
    let coloring = evaluate(&ROSTER, RoundPhase::Ended, coloring).unwrap();
    assert_eq!(coloring.project_175().unwrap().mode, Mode::Coloring);
    assert_eq!(coloring.outcome(), RoundOutcome::TeamWin(3));
    assert_eq!(
        rows(&coloring),
        [
            (1, 0, PlayerOutcome::Loss, Some(5)),
            (4, 3, PlayerOutcome::Win, Some(9)),
            (7, 3, PlayerOutcome::Win, Some(9)),
        ]
    );

    for (target, expected) in [(10, RoundOutcome::Playing), (9, RoundOutcome::TeamWin(3))] {
        let rule = ScoreRule {
            finish: ScoreFinish::Target(target),
            ..END_RULE
        };
        let result = evaluate(
            &ROSTER,
            RoundPhase::Playing,
            ModeState::CAPong(team_scores(&scores, rule)),
        )
        .unwrap();
        assert_eq!(result.outcome(), expected);
        if let Some(projection) = result.project_175() {
            assert_eq!(projection.mode, Mode::CAPong);
        }
    }
}

#[test]
fn target_overshoot_compares_the_entire_score_snapshot() {
    let rule = ScoreRule {
        finish: ScoreFinish::Target(5),
        ..END_RULE
    };
    for (scores, outcome) in [
        ([score(0, 6), score(3, 7)], RoundOutcome::TeamWin(3)),
        ([score(0, 6), score(3, 6)], RoundOutcome::Draw),
    ] {
        let result = evaluate(
            &ROSTER,
            RoundPhase::Playing,
            ModeState::CAPong(team_scores(&scores, rule)),
        )
        .unwrap();
        assert_eq!(result.outcome(), outcome);
        if outcome == RoundOutcome::Draw {
            assert!(rows(&result).iter().all(|row| row.2 == PlayerOutcome::Draw));
        }
    }
}

#[test]
fn catch_and_wriggle_policies_can_score_by_slot_or_team() {
    let catches = [count(7, 3), count(4, 3), count(1, 5)];
    let by_slot = slot_scores(&catches, ScoreBy::Slot, END_RULE);
    let by_team = slot_scores(
        &catches,
        ScoreBy::Team,
        ScoreRule {
            finish: ScoreFinish::Target(6),
            ..END_RULE
        },
    );
    for (mode, by_slot, by_team) in [
        (
            Mode::Hamster,
            ModeState::Hamster(by_slot),
            ModeState::Hamster(by_team),
        ),
        (
            Mode::Rabbit,
            ModeState::Rabbit(by_slot),
            ModeState::Rabbit(by_team),
        ),
        (
            Mode::Wriggle,
            ModeState::Wriggle(by_slot),
            ModeState::Wriggle(by_team),
        ),
    ] {
        let result = evaluate(&ROSTER, RoundPhase::Ended, by_slot).unwrap();
        assert_eq!(result.project_175().unwrap().mode, mode);
        assert_eq!(result.outcome(), RoundOutcome::SlotWin(1));
        assert_eq!(
            rows(&result),
            [
                (1, 0, PlayerOutcome::Win, Some(5)),
                (4, 3, PlayerOutcome::Loss, Some(3)),
                (7, 3, PlayerOutcome::Loss, Some(3)),
            ]
        );

        let result = evaluate(&ROSTER, RoundPhase::Playing, by_team).unwrap();
        assert_eq!(result.outcome(), RoundOutcome::TeamWin(3));
        assert_eq!(result.score(4), Some(6));
        assert_eq!(result.score(7), Some(6));
    }
}

#[test]
fn equal_nonleading_scores_do_not_turn_a_later_unique_lead_into_a_draw() {
    let roster = [player(0, 31), player(1, 3), player(2, 0), player(3, 1)];
    let scores = [score(0, 3), score(1, 3), score(3, 9), score(31, 1)];
    let result = evaluate(
        &roster,
        RoundPhase::Ended,
        ModeState::Bula(team_scores(&scores, END_RULE)),
    )
    .unwrap();
    assert_eq!(result.outcome(), RoundOutcome::TeamWin(3));
}

#[test]
fn baseball_bula_and_superfighter_use_the_explicit_scores_and_no_default_target() {
    let scores = [score(0, 2), score(3, 0)];
    let scores = team_scores(&scores, END_RULE);
    for (expected, state) in [
        (Mode::Baseball, ModeState::Baseball(scores)),
        (Mode::Bula, ModeState::Bula(scores)),
        (Mode::SuperFighter, ModeState::SuperFighter(scores)),
    ] {
        assert_eq!(
            evaluate(&ROSTER, RoundPhase::Playing, state)
                .unwrap()
                .project_175(),
            None
        );
        let result = evaluate(&ROSTER, RoundPhase::Ended, state).unwrap();
        assert_eq!(result.project_175().unwrap().mode, expected);
        assert_eq!(result.outcome(), RoundOutcome::TeamWin(0));
        assert_eq!(result.score(7), Some(0));
    }
}

#[test]
fn popcade_can_clear_solo_or_fail_the_entire_group() {
    let incomplete = ModeState::Popcade(PopcadeState {
        objectives_completed: 2,
        objectives_required: 3,
    });
    let pending = evaluate(&ROSTER, RoundPhase::Playing, incomplete).unwrap();
    assert_eq!(pending.outcome(), RoundOutcome::Playing);
    assert_eq!(pending.project_175(), None);
    let failed = evaluate(&ROSTER, RoundPhase::Ended, incomplete).unwrap();
    assert_eq!(failed.outcome(), RoundOutcome::CooperativeFail);
    assert_eq!(failed.project_175().unwrap().mode, Mode::Popcade);
    assert!(rows(&failed).iter().all(|row| row.2 == PlayerOutcome::Loss));

    let complete = ModeState::Popcade(PopcadeState {
        objectives_completed: 3,
        objectives_required: 3,
    });
    let result = evaluate(&[player(7, 3)], RoundPhase::Playing, complete).unwrap();
    assert_eq!(result.outcome(), RoundOutcome::CooperativeClear);
    assert_eq!(rows(&result), [(7, 3, PlayerOutcome::Win, Some(3))]);
}

#[test]
fn kart_uses_the_first_finish_group_without_awarding_same_team_members_a_win() {
    let laps = [count(4, 3), count(1, 1), count(7, 3)];
    let first = ModeState::Kart(KartState {
        laps_required: 3,
        laps: &laps,
        first_finishers: &[7],
    });
    let result = evaluate(&ROSTER, RoundPhase::Playing, first).unwrap();
    assert_eq!(result.outcome(), RoundOutcome::SlotWin(7));
    assert_eq!(result.project_175().unwrap().mode, Mode::Kart);
    assert_eq!(
        rows(&result),
        [
            (1, 0, PlayerOutcome::Loss, Some(1)),
            (4, 3, PlayerOutcome::Loss, Some(3)),
            (7, 3, PlayerOutcome::Win, Some(3)),
        ]
    );
    for tied in [[7, 4], [4, 7]] {
        let first = ModeState::Kart(KartState {
            laps_required: 3,
            laps: &laps,
            first_finishers: &tied,
        });
        let result = evaluate(&ROSTER, RoundPhase::Playing, first).unwrap();
        assert_eq!(result.outcome(), RoundOutcome::Draw);
        assert!(rows(&result).iter().all(|row| row.2 == PlayerOutcome::Draw));
    }
}

#[test]
fn kart_without_a_finisher_never_projects_a_175() {
    let race = ModeState::Kart(KartState {
        laps_required: 3,
        laps: &[count(1, 2), count(4, 0), count(7, 1)],
        first_finishers: &[],
    });
    for (phase, outcome) in [
        (RoundPhase::Playing, RoundOutcome::Playing),
        (RoundPhase::Ended, RoundOutcome::Unresolved),
    ] {
        let result = evaluate(&ROSTER, phase, race).unwrap();
        assert_eq!(result.outcome(), outcome);
        assert_eq!(result.project_175(), None);
    }
}

#[test]
fn projection_is_independent_of_roster_and_score_input_order() {
    let roster = std::array::from_fn::<_, MAX_SLOTS, _>(|i| player(i as u8, (i % 2) as u8));
    let mut shuffled = roster;
    shuffled.reverse();
    let original = evaluate(
        &roster,
        RoundPhase::Ended,
        ModeState::Baseball(team_scores(&[score(0, 0), score(1, 0)], END_RULE)),
    )
    .unwrap();
    let reordered = evaluate(
        &shuffled,
        RoundPhase::Ended,
        ModeState::Baseball(team_scores(&[score(1, 0), score(0, 0)], END_RULE)),
    )
    .unwrap();
    assert_eq!(original.project_175(), reordered.project_175());
    assert_eq!(original.outcome(), RoundOutcome::Draw);
    assert!(
        rows(&original)
            .iter()
            .enumerate()
            .all(|(i, row)| usize::from(row.0) == i && row.2 == PlayerOutcome::Draw)
    );
}

#[test]
fn malformed_rosters_fail_before_a_terminal_result() {
    let popcade = ModeState::Popcade(PopcadeState {
        objectives_completed: 1,
        objectives_required: 1,
    });
    for (roster, error) in [
        (&[][..], Error::InvalidRosterSize),
        (&[player(0, 0); MAX_SLOTS + 1], Error::InvalidRosterSize),
        (&[player(8, 0)], Error::InvalidSlot(8)),
        (&[player(0, 32)], Error::InvalidTeam(32)),
        (&[player(1, 0), player(1, 3)], Error::DuplicateSlot(1)),
    ] {
        assert_eq!(evaluate(roster, RoundPhase::Ended, popcade), Err(error));
    }
    assert_eq!(
        evaluate(&[player(0, 0)], RoundPhase::Ended, ModeState::Zombie(&[])),
        Err(Error::InvalidRosterSize)
    );
}

#[test]
fn role_and_score_entries_must_cover_the_roster_exactly_once() {
    let human = InfectionRole::Human;
    for (roles, error) in [
        (&[role(1, human), role(4, human)][..], Error::InvalidCount),
        (
            &[role(1, human), role(4, human), role(2, human)],
            Error::InvalidSlot(2),
        ),
        (
            &[role(1, human), role(4, human), role(4, human)],
            Error::DuplicateSlot(4),
        ),
    ] {
        assert_eq!(
            evaluate(&ROSTER, RoundPhase::Ended, ModeState::Gumiho(roles)),
            Err(error)
        );
    }
    for (counts, error) in [
        (&[count(1, 1), count(4, 1)][..], Error::InvalidCount),
        (
            &[count(1, 1), count(4, 1), count(8, 1)],
            Error::InvalidSlot(8),
        ),
        (
            &[count(1, 1), count(4, 1), count(4, 1)],
            Error::DuplicateSlot(4),
        ),
    ] {
        assert_eq!(
            evaluate(
                &ROSTER,
                RoundPhase::Ended,
                ModeState::Rabbit(slot_scores(counts, ScoreBy::Slot, END_RULE))
            ),
            Err(error)
        );
    }
}

#[test]
fn team_scoring_rejects_unknown_missing_duplicate_and_wrong_number_of_teams() {
    for (scores, error) in [
        (&[score(0, 1)][..], Error::InvalidCount),
        (&[score(0, 1), score(1, 2)], Error::InvalidTeam(1)),
        (&[score(0, 1), score(32, 2)], Error::InvalidTeam(32)),
        (&[score(0, 1), score(0, 2)], Error::DuplicateTeam(0)),
    ] {
        assert_eq!(
            evaluate(
                &ROSTER,
                RoundPhase::Ended,
                ModeState::CAPong(team_scores(scores, END_RULE))
            ),
            Err(error)
        );
    }
    let scores = [score(0, 1), score(3, 2)];
    let mode = ModeState::Coloring(team_scores(&scores, END_RULE));
    for roster in [
        &[player(1, 0), player(4, 0)][..],
        &[player(1, 0), player(4, 3), player(7, 31)],
    ] {
        assert_eq!(
            evaluate(roster, RoundPhase::Ended, mode),
            Err(Error::InvalidTeamCount)
        );
    }
}

#[test]
fn scoring_rejects_overflow_excess_counters_and_impossible_targets() {
    for (scores, rule, error) in [
        (
            [score(0, u32::MAX), score(3, 1)],
            ScoreRule {
                max_total: u32::MAX,
                ..END_RULE
            },
            Error::InvalidCount,
        ),
        ([score(0, 16), score(3, 17)], END_RULE, Error::InvalidCount),
        (
            [score(0, 16), score(3, 16)],
            ScoreRule {
                finish: ScoreFinish::Target(0),
                ..END_RULE
            },
            Error::InvalidScoreRule,
        ),
        (
            [score(0, 16), score(3, 16)],
            ScoreRule {
                finish: ScoreFinish::Target(33),
                ..END_RULE
            },
            Error::InvalidScoreRule,
        ),
    ] {
        assert_eq!(
            evaluate(
                &ROSTER,
                RoundPhase::Ended,
                ModeState::Coloring(team_scores(&scores, rule))
            ),
            Err(error)
        );
    }
    let counts = [count(1, 0), count(4, u32::MAX), count(7, 1)];
    let rule = ScoreRule {
        max_total: u32::MAX,
        ..END_RULE
    };
    assert_eq!(
        evaluate(
            &ROSTER,
            RoundPhase::Ended,
            ModeState::Hamster(slot_scores(&counts, ScoreBy::Team, rule))
        ),
        Err(Error::InvalidCount)
    );
}

#[test]
fn popcade_rejects_zero_targets_and_impossible_progress() {
    for (completed, required, error) in
        [(0, 0, Error::InvalidScoreRule), (4, 3, Error::InvalidCount)]
    {
        assert_eq!(
            evaluate(
                &ROSTER,
                RoundPhase::Ended,
                ModeState::Popcade(PopcadeState {
                    objectives_completed: completed,
                    objectives_required: required
                }),
            ),
            Err(error)
        );
    }
}

#[test]
fn kart_fails_closed_on_inconsistent_or_malformed_finish_groups() {
    let laps = [count(1, 1), count(4, 2), count(7, 3)];
    for (finishers, error) in [
        (&[][..], Error::InvalidFinishGroup),
        (&[4], Error::InvalidFinishGroup),
        (&[7, 7], Error::DuplicateSlot(7)),
        (&[7, 6], Error::InvalidSlot(6)),
        (&[7, 7, 7, 7], Error::InvalidFinishGroup),
    ] {
        assert_eq!(
            evaluate(
                &ROSTER,
                RoundPhase::Ended,
                ModeState::Kart(KartState {
                    laps_required: 3,
                    laps: &laps,
                    first_finishers: finishers
                })
            ),
            Err(error)
        );
    }
    for (limit, counts, error) in [
        (2, &laps[..], Error::InvalidCount),
        (0, &laps[..], Error::InvalidScoreRule),
        (3, &laps[..2], Error::InvalidCount),
    ] {
        assert_eq!(
            evaluate(
                &ROSTER,
                RoundPhase::Ended,
                ModeState::Kart(KartState {
                    laps_required: limit,
                    laps: counts,
                    first_finishers: &[7]
                })
            ),
            Err(error)
        );
    }
}
