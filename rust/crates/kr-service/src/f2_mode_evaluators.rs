//! Pure F2 snapshot policies for the emulator. The KR 00967 notes (#852, #868,
//! #884) establish client readers and state, but leave win rules and authority
//! unknown. These policies are design only, with no shipped thresholds or
//! interpretation of client reports. The caller supplies normalized, validated
//! gameplay state and decides when to lock it for the round.
//!
//! The logical 175 projection has no opcode bytes, category IDs, rewards, or
//! inferred banner fields. #875 does not establish their special-mode mapping.

use std::cmp::Ordering;

/// Matches the current service result roster bound.
pub const MAX_SLOTS: usize = 8;
const MAX_TEAM_ID: u8 = 31;
const TEAM_COUNT: usize = MAX_TEAM_ID as usize + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Zombie,
    Coloring,
    Hamster,
    Rabbit,
    Wriggle,
    Popcade,
    Gumiho,
    SuperFighter,
    CAPong,
    Baseball,
    Kart,
    Bula,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Participant {
    pub slot: u8,
    pub team: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundPhase {
    Playing,
    /// The caller closed the round. This evaluator never measures elapsed time.
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScoreFinish {
    RoundEnd,
    /// Reaching or passing this score ends the round. Compare the entire
    /// snapshot, since more than one side can cross the target in one batch.
    Target(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScoreRule {
    pub finish: ScoreFinish,
    /// Upper bound on the sum of the input counters, supplied by the ruleset.
    /// For Coloring this can be the number of paintable tiles.
    pub max_total: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotCount {
    pub slot: u8,
    pub count: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamScore {
    pub team: u8,
    pub score: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScoreBy {
    Slot,
    Team,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotScores<'a> {
    /// Exactly one counter per roster slot, including zeroes.
    pub counts: &'a [SlotCount],
    pub by: ScoreBy,
    pub rule: ScoreRule,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamScores<'a> {
    /// Exactly one counter per represented team, including zeroes.
    pub scores: &'a [TeamScore],
    pub rule: ScoreRule,
}

/// A normalized gameplay role supplied by the caller, unrelated to wire
/// state numbers or the participant's room team.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InfectionRole {
    Human,
    Infected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotRole {
    pub slot: u8,
    pub role: InfectionRole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PopcadeState {
    pub objectives_completed: u32,
    pub objectives_required: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KartState<'a> {
    pub laps_required: u32,
    /// Exactly one completed lap count per roster slot.
    pub laps: &'a [SlotCount],
    /// The first finish group, established by the caller's race authority.
    /// Every listed slot must have completed the required laps. A group with
    /// multiple slots is a draw; the input order never breaks ties.
    pub first_finishers: &'a [u8],
}

/// Chooses an emulator policy and supplies its entire input. In the infection
/// policy, full conversion wins immediately; any remaining humans win at round
/// end. In the score policies, equal highest scores at settlement are a draw.
/// Popcade clears at the objective target and fails if the round closes early.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeState<'a> {
    Zombie(&'a [SlotRole]),
    Coloring(TeamScores<'a>),
    Hamster(SlotScores<'a>),
    Rabbit(SlotScores<'a>),
    Wriggle(SlotScores<'a>),
    Popcade(PopcadeState),
    Gumiho(&'a [SlotRole]),
    /// Scores are completed rounds won, supplied by the combat authority.
    SuperFighter(TeamScores<'a>),
    CAPong(TeamScores<'a>),
    Baseball(TeamScores<'a>),
    Kart(KartState<'a>),
    Bula(TeamScores<'a>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EvaluationError {
    InvalidRosterSize,
    InvalidSlot(u8),
    DuplicateSlot(u8),
    InvalidTeam(u8),
    DuplicateTeam(u8),
    InvalidTeamCount,
    InvalidCount,
    InvalidScoreRule,
    InvalidFinishGroup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundOutcome {
    Playing,
    /// The round ended without enough information to decide a result.
    Unresolved,
    TeamWin(u8),
    SlotWin(u8),
    RoleWin(InfectionRole),
    CooperativeClear,
    CooperativeFail,
    Draw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerOutcome {
    Win,
    Loss,
    Draw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Result175Row {
    pub slot: u8,
    pub team: u8,
    pub outcome: PlayerOutcome,
    /// Normalized scoring counter, if this policy has one. In a team score
    /// policy all members of a team see its total.
    pub score: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Result175Projection {
    pub mode: Mode,
    pub outcome: RoundOutcome,
    rows: [Option<Result175Row>; MAX_SLOTS],
}

impl Result175Projection {
    /// Only roster slots are present, in ascending slot order.
    pub fn rows(&self) -> impl Iterator<Item = &Result175Row> {
        self.rows.iter().flatten()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evaluation {
    mode: Mode,
    teams: [Option<u8>; MAX_SLOTS],
    scores: SlotTotals,
    outcome: RoundOutcome,
    winners: u8,
}

impl Evaluation {
    pub fn outcome(&self) -> RoundOutcome {
        self.outcome
    }

    pub fn score(&self, slot: u8) -> Option<u32> {
        self.scores.get(usize::from(slot)).copied().flatten()
    }

    /// Projects only decided outcomes, including an explicit draw or co-op
    /// failure. This does not authorize emitting a native F2 result packet.
    pub fn project_175(&self) -> Option<Result175Projection> {
        if matches!(
            self.outcome,
            RoundOutcome::Playing | RoundOutcome::Unresolved
        ) {
            return None;
        }
        let rows = std::array::from_fn(|i| {
            self.teams[i].map(|team| Result175Row {
                slot: i as u8,
                team,
                outcome: if self.outcome == RoundOutcome::Draw {
                    PlayerOutcome::Draw
                } else if self.winners & (1 << i) != 0 {
                    PlayerOutcome::Win
                } else {
                    PlayerOutcome::Loss
                },
                score: self.scores[i],
            })
        });
        Some(Result175Projection {
            mode: self.mode,
            outcome: self.outcome,
            rows,
        })
    }
}

type SlotTotals = [Option<u32>; MAX_SLOTS];
type TeamTotals = [Option<u32>; TEAM_COUNT];

struct Roster {
    teams: [Option<u8>; MAX_SLOTS],
    team_mask: u32,
    len: usize,
}

impl Roster {
    fn new(players: &[Participant], min: usize) -> Result<Self, EvaluationError> {
        if !(min..=MAX_SLOTS).contains(&players.len()) {
            return Err(EvaluationError::InvalidRosterSize);
        }
        let mut teams = [None; MAX_SLOTS];
        let mut team_mask = 0;
        for &Participant { slot, team } in players {
            if team > MAX_TEAM_ID {
                return Err(EvaluationError::InvalidTeam(team));
            }
            insert_slot(&mut teams, slot, team)?;
            team_mask |= 1 << team;
        }
        Ok(Self {
            teams,
            team_mask,
            len: players.len(),
        })
    }

    fn members(&self) -> impl Iterator<Item = (usize, u8)> + '_ {
        self.teams
            .iter()
            .enumerate()
            .filter_map(|(slot, &team)| Some((slot, team?)))
    }

    fn slot_values<T, V>(
        &self,
        entries: &[T],
        read: impl Fn(&T) -> (u8, V),
    ) -> Result<[Option<V>; MAX_SLOTS], EvaluationError> {
        if entries.len() != self.len {
            return Err(EvaluationError::InvalidCount);
        }
        let mut values = std::array::from_fn(|_| None);
        for entry in entries {
            let (slot, value) = read(entry);
            self.require_slot(slot)?;
            insert_slot(&mut values, slot, value)?;
        }
        Ok(values)
    }

    fn require_slot(&self, slot: u8) -> Result<(), EvaluationError> {
        match self.teams.get(usize::from(slot)) {
            Some(Some(_)) => Ok(()),
            _ => Err(EvaluationError::InvalidSlot(slot)),
        }
    }

    fn require_teams(&self, exactly_two: bool) -> Result<usize, EvaluationError> {
        let count = self.team_mask.count_ones() as usize;
        if count < 2 || (exactly_two && count != 2) {
            return Err(EvaluationError::InvalidTeamCount);
        }
        Ok(count)
    }

    fn verdict(&self, outcome: RoundOutcome, scores: SlotTotals) -> Verdict {
        let mut winners = 0;
        for (slot, team) in self.members() {
            if match outcome {
                RoundOutcome::TeamWin(winner) => team == winner,
                RoundOutcome::SlotWin(winner) => slot == usize::from(winner),
                RoundOutcome::CooperativeClear => true,
                _ => false,
            } {
                winners |= 1 << slot;
            }
        }
        Verdict {
            outcome,
            scores,
            winners,
        }
    }
}

fn insert_slot<T>(
    slots: &mut [Option<T>; MAX_SLOTS],
    slot: u8,
    value: T,
) -> Result<(), EvaluationError> {
    let entry = slots
        .get_mut(usize::from(slot))
        .ok_or(EvaluationError::InvalidSlot(slot))?;
    if entry.is_some() {
        return Err(EvaluationError::DuplicateSlot(slot));
    }
    *entry = Some(value);
    Ok(())
}

struct Verdict {
    outcome: RoundOutcome,
    scores: SlotTotals,
    winners: u8,
}

impl ModeState<'_> {
    pub fn mode(&self) -> Mode {
        match self {
            Self::Zombie(_) => Mode::Zombie,
            Self::Coloring(_) => Mode::Coloring,
            Self::Hamster(_) => Mode::Hamster,
            Self::Rabbit(_) => Mode::Rabbit,
            Self::Wriggle(_) => Mode::Wriggle,
            Self::Popcade(_) => Mode::Popcade,
            Self::Gumiho(_) => Mode::Gumiho,
            Self::SuperFighter(_) => Mode::SuperFighter,
            Self::CAPong(_) => Mode::CAPong,
            Self::Baseball(_) => Mode::Baseball,
            Self::Kart(_) => Mode::Kart,
            Self::Bula(_) => Mode::Bula,
        }
    }
}

/// Evaluates a single server-owned snapshot. This function does not retain
/// state, validate event history, or grant authority to anyone supplying input.
pub fn evaluate(
    players: &[Participant],
    phase: RoundPhase,
    state: ModeState<'_>,
) -> Result<Evaluation, EvaluationError> {
    let mode = state.mode();
    let roster = Roster::new(players, if mode == Mode::Popcade { 1 } else { 2 })?;
    let Verdict {
        outcome,
        scores,
        winners,
    } = match state {
        ModeState::Zombie(roles) | ModeState::Gumiho(roles) => infection(&roster, phase, roles)?,
        ModeState::Coloring(scores) | ModeState::CAPong(scores) => {
            team_scoring(&roster, phase, scores, true)?
        }
        ModeState::Hamster(scores) | ModeState::Rabbit(scores) | ModeState::Wriggle(scores) => {
            slot_scoring(&roster, phase, scores)?
        }
        ModeState::Popcade(progress) => popcade(&roster, phase, progress)?,
        ModeState::SuperFighter(scores) | ModeState::Baseball(scores) | ModeState::Bula(scores) => {
            team_scoring(&roster, phase, scores, false)?
        }
        ModeState::Kart(progress) => kart(&roster, phase, progress)?,
    };
    Ok(Evaluation {
        mode,
        teams: roster.teams,
        scores,
        outcome,
        winners,
    })
}

fn infection(
    roster: &Roster,
    phase: RoundPhase,
    roles: &[SlotRole],
) -> Result<Verdict, EvaluationError> {
    let roles = roster.slot_values(roles, |role| (role.slot, role.role))?;
    let humans = roles
        .into_iter()
        .enumerate()
        .filter(|(_, role)| *role == Some(InfectionRole::Human))
        .fold(0, |mask, (slot, _)| mask | (1 << slot));
    let (outcome, winners) = if humans == 0 {
        (
            RoundOutcome::RoleWin(InfectionRole::Infected),
            roster
                .members()
                .fold(0, |mask, (slot, _)| mask | (1 << slot)),
        )
    } else if phase == RoundPhase::Ended {
        (RoundOutcome::RoleWin(InfectionRole::Human), humans)
    } else {
        (RoundOutcome::Playing, 0)
    };
    Ok(Verdict {
        outcome,
        scores: [None; MAX_SLOTS],
        winners,
    })
}

impl ScoreRule {
    fn validate(self, mut scores: impl Iterator<Item = u32>) -> Result<(), EvaluationError> {
        if self.max_total == 0
            || matches!(self.finish, ScoreFinish::Target(n) if n == 0 || n > self.max_total)
        {
            return Err(EvaluationError::InvalidScoreRule);
        }
        let total = scores.try_fold(0u32, u32::checked_add);
        if !total.is_some_and(|n| n <= self.max_total) {
            return Err(EvaluationError::InvalidCount);
        }
        Ok(())
    }

    fn outcome<const N: usize>(
        self,
        scores: &[Option<u32>; N],
        phase: RoundPhase,
        winner: impl FnOnce(u8) -> RoundOutcome,
    ) -> RoundOutcome {
        let mut entries = scores
            .iter()
            .enumerate()
            .filter_map(|(id, &score)| Some((id as u8, score?)));
        let Some((mut id, mut high)) = entries.next() else {
            return RoundOutcome::Unresolved;
        };
        let mut tied = false;
        for (other, score) in entries {
            match score.cmp(&high) {
                Ordering::Greater => {
                    (id, high) = (other, score);
                    tied = false;
                }
                Ordering::Equal => tied = true,
                Ordering::Less => {}
            }
        }
        if phase == RoundPhase::Playing
            && !matches!(self.finish, ScoreFinish::Target(n) if high >= n)
        {
            RoundOutcome::Playing
        } else if tied {
            RoundOutcome::Draw
        } else {
            winner(id)
        }
    }
}

fn slot_scoring(
    roster: &Roster,
    phase: RoundPhase,
    state: SlotScores<'_>,
) -> Result<Verdict, EvaluationError> {
    let counts = roster.slot_values(state.counts, |count| (count.slot, count.count))?;
    state.rule.validate(counts.into_iter().flatten())?;
    if state.by == ScoreBy::Slot {
        let outcome = state.rule.outcome(&counts, phase, RoundOutcome::SlotWin);
        return Ok(roster.verdict(outcome, counts));
    }
    roster.require_teams(false)?;
    let mut totals: TeamTotals = [None; TEAM_COUNT];
    for (slot, team) in roster.members() {
        let total = totals[usize::from(team)].get_or_insert(0);
        // The nonnegative sum across all slots has already been bounded.
        *total += counts[slot].unwrap_or(0);
    }
    Ok(team_verdict(roster, phase, state.rule, &totals))
}

fn team_scoring(
    roster: &Roster,
    phase: RoundPhase,
    state: TeamScores<'_>,
    exactly_two: bool,
) -> Result<Verdict, EvaluationError> {
    if state.scores.len() != roster.require_teams(exactly_two)? {
        return Err(EvaluationError::InvalidCount);
    }
    let mut totals = [None; TEAM_COUNT];
    for &TeamScore { team, score } in state.scores {
        if team > MAX_TEAM_ID || roster.team_mask & (1 << team) == 0 {
            return Err(EvaluationError::InvalidTeam(team));
        }
        let entry = &mut totals[usize::from(team)];
        if entry.is_some() {
            return Err(EvaluationError::DuplicateTeam(team));
        }
        *entry = Some(score);
    }
    state.rule.validate(totals.into_iter().flatten())?;
    Ok(team_verdict(roster, phase, state.rule, &totals))
}

fn team_verdict(
    roster: &Roster,
    phase: RoundPhase,
    rule: ScoreRule,
    scores: &TeamTotals,
) -> Verdict {
    let outcome = rule.outcome(scores, phase, RoundOutcome::TeamWin);
    let by_slot = roster
        .teams
        .map(|team| team.and_then(|id| scores[usize::from(id)]));
    roster.verdict(outcome, by_slot)
}

fn popcade(
    roster: &Roster,
    phase: RoundPhase,
    state: PopcadeState,
) -> Result<Verdict, EvaluationError> {
    if state.objectives_required == 0 {
        return Err(EvaluationError::InvalidScoreRule);
    }
    if state.objectives_completed > state.objectives_required {
        return Err(EvaluationError::InvalidCount);
    }
    let outcome = if state.objectives_completed == state.objectives_required {
        RoundOutcome::CooperativeClear
    } else if phase == RoundPhase::Ended {
        RoundOutcome::CooperativeFail
    } else {
        RoundOutcome::Playing
    };
    let scores = roster
        .teams
        .map(|team| team.map(|_| state.objectives_completed));
    Ok(roster.verdict(outcome, scores))
}

fn kart(
    roster: &Roster,
    phase: RoundPhase,
    state: KartState<'_>,
) -> Result<Verdict, EvaluationError> {
    if state.laps_required == 0 {
        return Err(EvaluationError::InvalidScoreRule);
    }
    let laps = roster.slot_values(state.laps, |count| (count.slot, count.count))?;
    if laps
        .into_iter()
        .flatten()
        .any(|count| count > state.laps_required)
    {
        return Err(EvaluationError::InvalidCount);
    }
    if state.first_finishers.len() > roster.len {
        return Err(EvaluationError::InvalidFinishGroup);
    }
    let mut seen = [None; MAX_SLOTS];
    for &slot in state.first_finishers {
        roster.require_slot(slot)?;
        insert_slot(&mut seen, slot, ())?;
        if laps[usize::from(slot)] != Some(state.laps_required) {
            return Err(EvaluationError::InvalidFinishGroup);
        }
    }
    let outcome = match state.first_finishers {
        [] if laps.contains(&Some(state.laps_required)) => {
            return Err(EvaluationError::InvalidFinishGroup);
        }
        [] if phase == RoundPhase::Ended => RoundOutcome::Unresolved,
        [] => RoundOutcome::Playing,
        [slot] => RoundOutcome::SlotWin(*slot),
        _ => RoundOutcome::Draw,
    };
    Ok(roster.verdict(outcome, laps))
}
