//! Live Matchmaking (`C->S 671, 672, 674, 736`), Ranked `CA Jjang` & Weekly
//! Ladder Leaderboards (`C->S 673, 675`), and 8-Slot Single-Elimination
//! Tournaments (`GIẢI ĐẤU` `C->S 695` -> `S->C 527, 706, 707`).

#![deny(unsafe_code)]

pub mod ladder;
pub mod queue;
pub mod store;
pub mod tournament;

#[cfg(test)]
mod tests;

use crate::f5_choco_router::C4Delivery;
use kr_wire::kr00967::{
    lucci135,
    matching_tournament::{
        AutoMatchBootstrapReq736, CaJjangClaimable702, CaJjangMatchReq672, CaJjangPlayerGrade678,
        CaJjangRankReq673, CaJjangStatus701, NormalMatchReq671, TournamentElimReq695,
        WeeklyLadderMatchReq674, WeeklyLadderRankReq675,
    },
};
use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::{mpsc, oneshot};

use self::{
    queue::{MatchOpponent, QueueConfig, QueueManager},
    store::{RankedTournamentStore, tier_title_for_grade},
    tournament::TournamentManager,
};

/// Official 6 competitive `LadderMapGroup` maps (`S->C 726 subtype 0x454`).
pub const LADDER_MAP_GROUP: [(&str, u32); 6] = [
    ("Camp08", 8),
    ("Factory07", 107),
    ("Forest07", 207),
    ("Village10", 310),
    ("Tomb12", 412),
    ("Patrit14", 514),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueueKind {
    NormalQuick671,
    RankedCaJjang672,
    WeeklyLadder674,
    TournamentElim695,
}

impl QueueKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NormalQuick671 => "normal_671",
            Self::RankedCaJjang672 => "cajjang_672",
            Self::WeeklyLadder674 => "weekly_ladder_674",
            Self::TournamentElim695 => "tournament_elim_695",
        }
    }
}

/// AI Bot skill tier calibrated to player ELO or Tournament round stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BotDifficulty {
    /// `Tập sự` (`ELO < 1050`)
    Easy,
    /// `Thường` (`1050..1300`, Tournament Quarterfinal `Tứ kết`)
    Normal,
    /// `Khó` (`1300..1550`, Tournament Semifinal `Bán kết`)
    Hard,
    /// `Cao thủ` (`>= 1550`, Tournament Final `Chung kết`)
    Pro,
}

impl BotDifficulty {
    pub const fn from_elo(elo: u32) -> Self {
        if elo < 1050 {
            Self::Easy
        } else if elo < 1300 {
            Self::Normal
        } else if elo < 1550 {
            Self::Hard
        } else {
            Self::Pro
        }
    }

    pub const fn for_tournament_round(round_stage: u8) -> Self {
        match round_stage {
            0 => Self::Normal,
            1 => Self::Hard,
            _ => Self::Pro,
        }
    }

    pub const fn synthetic_elo(self) -> u32 {
        match self {
            Self::Easy => 980,
            Self::Normal => 1150,
            Self::Hard => 1380,
            Self::Pro => 1620,
        }
    }

    pub const fn label_vi(self) -> &'static str {
        match self {
            Self::Easy => "Tập sự",
            Self::Normal => "Thường",
            Self::Hard => "Khó",
            Self::Pro => "Cao thủ",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BotFillRequest {
    pub queue_kind: QueueKind,
    pub match_id: u64,
    pub human_account_id: i64,
    pub human_player_id: i64,
    pub human_name: String,
    pub human_elo: u32,
    pub bot_count: usize,
    pub difficulty: BotDifficulty,
    pub map_name: String,
    pub map_id: u32,
    pub suggested_bot_names: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BotFillOutcome {
    pub bot_names: Vec<String>,
    /// Optional `(session, room_id)` room tuple hosted by the spawned AI bot
    /// so `CA.exe` can auto-join via `S->C 91` + `S->C 519`.
    pub hosted_room: Option<(u16, u32)>,
}

/// Clean disjoint integration trait for `p517a`'s `BotManager`.
///
/// Implementations MUST return `false` from `can_fill_bots` whenever:
/// 1. Server `BotMode != Full` (e.g. `Off` or `RoomOnly`), OR
/// 2. The player opted out via `/bot match off` (`allow_matchmaking_bots == false`).
pub trait MatchBotFiller: Send + Sync {
    fn can_fill_bots(&self, account_id: i64, player_name: &str) -> bool;

    fn spawn_bots_for_match(&self, req: &BotFillRequest) -> io::Result<BotFillOutcome>;
}

/// Default fail-safe filler when no `BotManager` is wired (`BotMode = Off` -> human-only).
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopMatchBotFiller;

impl MatchBotFiller for NoopMatchBotFiller {
    fn can_fill_bots(&self, _account_id: i64, _player_name: &str) -> bool {
        false
    }

    fn spawn_bots_for_match(&self, _req: &BotFillRequest) -> io::Result<BotFillOutcome> {
        Ok(BotFillOutcome::default())
    }
}

#[derive(Default)]
struct ConfigurableFillerState {
    server_full_bot_mode: bool,
    per_account_allow: HashMap<i64, bool>,
    hosted_room_override: Option<(u16, u32)>,
    spawned_log: Vec<BotFillRequest>,
}

/// Thread-safe policy & test `MatchBotFiller` tracking server `BotMode == Full`
/// and per-account `/bot match on|off` preferences.
pub struct ConfigurableMatchBotFiller {
    state: Mutex<ConfigurableFillerState>,
}

impl ConfigurableMatchBotFiller {
    pub fn new(server_full_bot_mode: bool) -> Self {
        Self {
            state: Mutex::new(ConfigurableFillerState {
                server_full_bot_mode,
                per_account_allow: HashMap::new(),
                hosted_room_override: None,
                spawned_log: Vec::new(),
            }),
        }
    }

    pub fn set_server_full_bot_mode(&self, enabled: bool) {
        if let Ok(mut guard) = self.state.lock() {
            guard.server_full_bot_mode = enabled;
        }
    }

    pub fn set_player_allow_matchmaking_bots(&self, account_id: i64, allow: bool) {
        if let Ok(mut guard) = self.state.lock() {
            guard.per_account_allow.insert(account_id, allow);
        }
    }

    pub fn set_hosted_room_override(&self, room: Option<(u16, u32)>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.hosted_room_override = room;
        }
    }

    pub fn spawned_requests(&self) -> Vec<BotFillRequest> {
        self.state
            .lock()
            .map(|g| g.spawned_log.clone())
            .unwrap_or_default()
    }
}

impl MatchBotFiller for ConfigurableMatchBotFiller {
    fn can_fill_bots(&self, account_id: i64, _player_name: &str) -> bool {
        let Ok(guard) = self.state.lock() else {
            return false;
        };
        if !guard.server_full_bot_mode {
            return false;
        }
        guard
            .per_account_allow
            .get(&account_id)
            .copied()
            .unwrap_or(true)
    }

    fn spawn_bots_for_match(&self, req: &BotFillRequest) -> io::Result<BotFillOutcome> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| io::Error::other("bot filler mutex poisoned"))?;
        guard.spawned_log.push(req.clone());
        Ok(BotFillOutcome {
            bot_names: req.suggested_bot_names.clone(),
            hosted_room: guard.hosted_room_override,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchActor {
    pub account_id: i64,
    pub player_id: i64,
    pub wire_id: u32,
    pub display_name: String,
    pub level: u16,
}

/// Core synchronous state combining `RankedTournamentStore`, `QueueManager`,
/// `TournamentManager`, and pluggable `Arc<dyn MatchBotFiller>`.
pub struct F6MatchmakingTournamentEngine {
    pub store: RankedTournamentStore,
    pub queue: QueueManager,
    pub tournaments: TournamentManager,
    bot_filler: Arc<dyn MatchBotFiller>,
    epoch: Instant,
}

impl F6MatchmakingTournamentEngine {
    pub const fn recognizes(opcode: u32) -> bool {
        matches!(opcode, 671..=675 | 695 | 736)
    }

    pub fn open_for_accounts_db(
        accounts_db: &std::path::Path,
        bot_filler: Arc<dyn MatchBotFiller>,
    ) -> io::Result<Self> {
        Ok(Self {
            store: RankedTournamentStore::open_for_accounts_db(accounts_db)?,
            queue: QueueManager::default(),
            tournaments: TournamentManager::new(),
            bot_filler,
            epoch: Instant::now(),
        })
    }

    pub fn open_standalone(
        ranked_db: &std::path::Path,
        queue_cfg: QueueConfig,
        bot_filler: Arc<dyn MatchBotFiller>,
    ) -> io::Result<Self> {
        Ok(Self {
            store: RankedTournamentStore::open_standalone(ranked_db)?,
            queue: QueueManager::new(queue_cfg),
            tournaments: TournamentManager::new(),
            bot_filler,
            epoch: Instant::now(),
        })
    }

    pub fn set_bot_filler(&mut self, filler: Arc<dyn MatchBotFiller>) {
        self.bot_filler = filler;
    }

    pub fn bot_filler(&self) -> &Arc<dyn MatchBotFiller> {
        &self.bot_filler
    }

    pub fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.epoch.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_packet_at(
        &mut self,
        actor: &MatchActor,
        opcode: u32,
        mode: u32,
        subtype: u32,
        body: &[u8],
        quick_join_room: Option<((u16, u32), Vec<u8>)>,
        now_ms: u64,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        match opcode {
            AutoMatchBootstrapReq736::OPCODE => {
                let _ = AutoMatchBootstrapReq736::decode(body)?;
                ladder::build_bootstrap_736_replies(actor.player_id)
            }
            NormalMatchReq671::OPCODE => match NormalMatchReq671::decode(body)? {
                NormalMatchReq671::Start {
                    mode_kind,
                    sub_mode,
                    local_sns,
                } => {
                    let p = self.store.ensure_player(
                        actor.player_id,
                        actor.account_id,
                        &actor.display_name,
                        actor.level,
                        now_utc,
                    )?;
                    self.queue.enqueue(
                        actor.clone(),
                        QueueKind::NormalQuick671,
                        mode_kind,
                        sub_mode,
                        local_sns,
                        Vec::new(),
                        p.elo,
                        now_ms,
                    )
                }
                NormalMatchReq671::Cancel => self.queue.cancel(actor.player_id),
                NormalMatchReq671::Accept { match_id } => {
                    self.queue
                        .accept(actor.player_id, match_id, quick_join_room)
                }
                NormalMatchReq671::QueryDetail => {
                    ladder::build_normal_detail_671_replies(actor.player_id)
                }
            },
            CaJjangMatchReq672::OPCODE => match CaJjangMatchReq672::decode(body)? {
                CaJjangMatchReq672::Start {
                    local_sns,
                    banned_maps,
                } => {
                    let p = self.store.ensure_player(
                        actor.player_id,
                        actor.account_id,
                        &actor.display_name,
                        actor.level,
                        now_utc,
                    )?;
                    self.queue.enqueue(
                        actor.clone(),
                        QueueKind::RankedCaJjang672,
                        0,
                        0,
                        local_sns,
                        banned_maps.unwrap_or_default(),
                        p.elo,
                        now_ms,
                    )
                }
                CaJjangMatchReq672::Cancel => self.queue.cancel(actor.player_id),
                CaJjangMatchReq672::Accept { match_id } => {
                    self.queue
                        .accept(actor.player_id, match_id, quick_join_room)
                }
                CaJjangMatchReq672::QueryDetail => {
                    ladder::build_cajjang_detail_672_replies(&mut self.store, actor, now_utc)
                }
                CaJjangMatchReq672::ClaimReward { reward_index } => {
                    ladder::handle_cajjang_claim_672(&mut self.store, actor, reward_index, now_utc)
                }
            },
            CaJjangRankReq673::OPCODE => {
                let req = CaJjangRankReq673::decode(body)?;
                ladder::handle_cajjang_rank_673(&mut self.store, actor, &req, now_utc)
            }
            WeeklyLadderMatchReq674::OPCODE => {
                match WeeklyLadderMatchReq674::decode(mode, subtype, body)? {
                    WeeklyLadderMatchReq674::Start { local_sns } => {
                        let p = self.store.ensure_player(
                            actor.player_id,
                            actor.account_id,
                            &actor.display_name,
                            actor.level,
                            now_utc,
                        )?;
                        self.queue.enqueue(
                            actor.clone(),
                            QueueKind::WeeklyLadder674,
                            0,
                            0,
                            local_sns,
                            Vec::new(),
                            p.weekly_ladder_score,
                            now_ms,
                        )
                    }
                    WeeklyLadderMatchReq674::Cancel { .. } => self.queue.cancel(actor.player_id),
                    WeeklyLadderMatchReq674::Accept { match_id } => {
                        self.queue
                            .accept(actor.player_id, match_id, quick_join_room)
                    }
                }
            }
            WeeklyLadderRankReq675::OPCODE => {
                let req = WeeklyLadderRankReq675::decode(mode, subtype, body)?;
                ladder::handle_weekly_ladder_rank_675(&mut self.store, actor, &req, now_utc)
            }
            TournamentElimReq695::OPCODE => {
                let req = TournamentElimReq695::decode(body)?;
                let (_bracket, packets) = self.tournaments.open_or_register_695(
                    &mut self.store,
                    self.bot_filler.as_ref(),
                    actor,
                    req,
                    now_utc,
                )?;
                Ok(packets)
            }
            _ => Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsupported matchmaking/tournament opcode",
            )),
        }
    }

    pub fn poll_timeouts_at(
        &mut self,
        online_humans: usize,
        now_ms: u64,
    ) -> io::Result<Vec<C4Delivery>> {
        self.queue
            .poll_timeouts(self.bot_filler.as_ref(), online_humans, now_ms)
    }

    /// Settles an active queued match (`winner_player_id == None` means draw),
    /// updates SQLite ELO/grade/Weekly Ladder score & history, grants match Lucci,
    /// and returns updated `S->C 678 / 701 / 702 / 135` deliveries.
    pub fn settle_queued_match(
        &mut self,
        match_id: u64,
        winner_player_id: Option<i64>,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let Some(m) = self.queue.mark_settled(match_id) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        match &m.opponent {
            MatchOpponent::Human if m.humans.len() == 2 => {
                let (a, elo_a) = &m.humans[0];
                let (b, elo_b) = &m.humans[1];
                let (out_a, out_b) = match winner_player_id {
                    Some(id) if id == a.player_id => (1, 0),
                    Some(id) if id == b.player_id => (0, 1),
                    _ => (2, 2),
                };
                let sum_a = self.store.settle_player_match(
                    match_id,
                    m.queue_kind,
                    a.player_id,
                    &b.display_name,
                    *elo_b,
                    out_a,
                    now_utc,
                )?;
                let sum_b = self.store.settle_player_match(
                    match_id,
                    m.queue_kind,
                    b.player_id,
                    &a.display_name,
                    *elo_a,
                    out_b,
                    now_utc,
                )?;
                out.extend(self.post_settlement_packets(match_id, a.player_id, out_a, &sum_a)?);
                out.extend(self.post_settlement_packets(match_id, b.player_id, out_b, &sum_b)?);
            }
            MatchOpponent::Bots {
                difficulty,
                outcome,
            } => {
                if let Some((human, _)) = m.humans.first() {
                    let bot_name = outcome
                        .bot_names
                        .first()
                        .map(String::as_str)
                        .unwrap_or("Bot_Dao");
                    let match_outcome = match winner_player_id {
                        Some(id) if id == human.player_id => 1,
                        None => 2,
                        _ => 0,
                    };
                    let sum = self.store.settle_player_match(
                        match_id,
                        m.queue_kind,
                        human.player_id,
                        bot_name,
                        difficulty.synthetic_elo(),
                        match_outcome,
                        now_utc,
                    )?;
                    out.extend(self.post_settlement_packets(
                        match_id,
                        human.player_id,
                        match_outcome,
                        &sum,
                    )?);
                }
            }
            _ => {}
        }
        Ok(out)
    }

    /// Settles an active launched queued match OR active tournament elimination round
    /// for `player_id` when a room battle (`S->C 175`) finishes.
    pub fn settle_active_player_outcome(
        &mut self,
        player_id: i64,
        won: bool,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        if let Some(match_id) = self
            .queue
            .active_match_for_player(player_id)
            .filter(|m| m.launched && !m.settled)
            .map(|m| m.match_id)
        {
            let tournament_match = self
                .queue
                .active_match(match_id)
                .is_some_and(|m| m.queue_kind == QueueKind::TournamentElim695);
            let winner = if won {
                Some(player_id)
            } else {
                self.queue
                    .active_match(match_id)
                    .and_then(|m| {
                        m.humans
                            .iter()
                            .find(|(a, _)| a.player_id != player_id)
                            .map(|(a, _)| a.player_id)
                    })
                    .or(Some(-1))
            };
            let mut deliveries = self.settle_queued_match(match_id, winner, now_utc)?;
            // Tournament bot rooms are represented by the ordinary live queue
            // while the battle is running.  Persisting only the match reward
            // leaves the bracket at round 0 and loses the champion path.  Once
            // the queue settlement is committed, advance or retire the active
            // tournament contender using the same player outcome oracle.
            if tournament_match
                && let Some(rec) = self.store.latest_active_tournament()?
                && rec.state == 1
                && let Ok(bracket) = tournament::EliminationBracket::from_stored_record(rec)
                && bracket.find_active_opponent_for(player_id).is_some()
            {
                let packets = if won {
                    self.tournaments
                        .advance_round_for_winner(
                            &mut self.store,
                            self.bot_filler.as_ref(),
                            bracket.tournament_id,
                            player_id,
                            now_utc,
                        )?
                        .1
                } else {
                    self.tournaments
                        .record_loss_for_player(
                            &mut self.store,
                            bracket.tournament_id,
                            player_id,
                            now_utc,
                        )?
                        .1
                };
                deliveries.extend(packets);
            }
            return Ok(deliveries);
        }
        if won
            && let Some(rec) = self.store.latest_active_tournament()?
            && rec.state == 1
            && let Ok(bracket) = tournament::EliminationBracket::from_stored_record(rec)
            && bracket.find_active_opponent_for(player_id).is_some()
        {
            let (_updated, pkts) = self.tournaments.advance_round_for_winner(
                &mut self.store,
                self.bot_filler.as_ref(),
                bracket.tournament_id,
                player_id,
                now_utc,
            )?;
            return Ok(pkts);
        }
        if !won
            && let Some(rec) = self.store.latest_active_tournament()?
            && rec.state == 1
            && let Ok(bracket) = tournament::EliminationBracket::from_stored_record(rec)
            && bracket.find_active_opponent_for(player_id).is_some()
        {
            let (_updated, pkts) = self.tournaments.record_loss_for_player(
                &mut self.store,
                bracket.tournament_id,
                player_id,
                now_utc,
            )?;
            return Ok(pkts);
        }
        Ok(Vec::new())
    }

    fn post_settlement_packets(
        &self,
        match_id: u64,
        player_id: i64,
        outcome: u32,
        sum: &store::MatchSettlementSummary,
    ) -> io::Result<Vec<C4Delivery>> {
        let p = &sum.profile;
        let mut out = vec![
            C4Delivery::packet(
                player_id,
                CaJjangPlayerGrade678::OPCODE,
                CaJjangPlayerGrade678 {
                    slot_idx: 0,
                    grade: p.ca_jjang_grade,
                    elo_rating: p.elo,
                    wins_or_points: p.wins,
                    tier_title: tier_title_for_grade(p.ca_jjang_grade).to_vec(),
                    season_desc: b"Season 1".to_vec(),
                    // Keep `false` on post-settlement push (matching ladder.rs:192): sending `true`
                    // while the player is transitioning out of a room opens CA.exe's 0x008C8950
                    // promo modal + C->S 567 and crashes CA.exe at 0x006BC0CC on lobby entry (DEF-7F-04).
                    show_promo_modal: false,
                }
                .encode()?,
            ),
            C4Delivery::packet(
                player_id,
                CaJjangStatus701::OPCODE,
                CaJjangStatus701 {
                    active: true,
                    playable: true,
                    rating_or_tier: p.elo,
                    claimed_ids: p.claimed_tier_ids(),
                    extra_flag: true,
                }
                .encode()?,
            ),
            C4Delivery::packet(
                player_id,
                CaJjangClaimable702::OPCODE,
                CaJjangClaimable702 {
                    claimable_ids: p.claimable_tier_ids(),
                }
                .encode()?,
            ),
        ];

        let match_lucci: i64 = if outcome == 1 { 500 } else { 150 };
        let key = format!("f6-match-settle-{match_id}-{player_id}");
        if let Some(wallet_lucci) = self.store.grant_lucci_to_account(
            player_id,
            match_lucci,
            "ranked_match_settle",
            &key,
        )? && let Ok(body135) = lucci135(0, wallet_lucci)
        {
            out.push(C4Delivery::packet(player_id, 135, body135));
        }
        Ok(out)
    }
}

enum RuntimeCmd {
    SetBotFiller {
        filler: Arc<dyn MatchBotFiller>,
        reply: oneshot::Sender<()>,
    },
    Dispatch {
        actor: MatchActor,
        opcode: u32,
        mode: u32,
        subtype: u32,
        body: Vec<u8>,
        quick_join_room: Option<((u16, u32), Vec<u8>)>,
        now_utc: i64,
        reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
    },
    PollTick {
        online_humans: usize,
        reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
    },
    SettleMatch {
        match_id: u64,
        winner_player_id: Option<i64>,
        now_utc: i64,
        reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
    },
    SettlePlayerOutcome {
        player_id: i64,
        won: bool,
        now_utc: i64,
        reply: oneshot::Sender<io::Result<Vec<C4Delivery>>>,
    },
}

/// Async runtime handle backed by a dedicated bounded OS worker thread
/// (keeping SQLite I/O completely off Tokio transport tasks).
#[derive(Clone)]
pub struct F6MatchmakingTournamentRuntime {
    tx: mpsc::Sender<RuntimeCmd>,
}

impl F6MatchmakingTournamentRuntime {
    pub async fn open(
        accounts_db: PathBuf,
        bot_filler: Arc<dyn MatchBotFiller>,
    ) -> io::Result<Self> {
        let (tx, mut rx) = mpsc::channel::<RuntimeCmd>(64);
        let (ready_tx, ready_rx) = oneshot::channel();
        std::thread::Builder::new()
            .name("kr-f6-matchmaking".into())
            .spawn(move || {
                let mut engine = match F6MatchmakingTournamentEngine::open_for_accounts_db(
                    &accounts_db,
                    bot_filler,
                ) {
                    Ok(eng) => eng,
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                };
                if ready_tx.send(Ok(())).is_err() {
                    return;
                }
                while let Some(cmd) = rx.blocking_recv() {
                    match cmd {
                        RuntimeCmd::SetBotFiller { filler, reply } => {
                            engine.set_bot_filler(filler);
                            let _ = reply.send(());
                        }
                        RuntimeCmd::Dispatch {
                            actor,
                            opcode,
                            mode,
                            subtype,
                            body,
                            quick_join_room,
                            now_utc,
                            reply,
                        } => {
                            let now_ms = engine.elapsed_ms();
                            let res = engine.dispatch_packet_at(
                                &actor,
                                opcode,
                                mode,
                                subtype,
                                &body,
                                quick_join_room,
                                now_ms,
                                now_utc,
                            );
                            let _ = reply.send(res);
                        }
                        RuntimeCmd::PollTick {
                            online_humans,
                            reply,
                        } => {
                            let now_ms = engine.elapsed_ms();
                            let res = engine.poll_timeouts_at(online_humans, now_ms);
                            let _ = reply.send(res);
                        }
                        RuntimeCmd::SettleMatch {
                            match_id,
                            winner_player_id,
                            now_utc,
                            reply,
                        } => {
                            let res =
                                engine.settle_queued_match(match_id, winner_player_id, now_utc);
                            let _ = reply.send(res);
                        }
                        RuntimeCmd::SettlePlayerOutcome {
                            player_id,
                            won,
                            now_utc,
                            reply,
                        } => {
                            let res = engine.settle_active_player_outcome(player_id, won, now_utc);
                            let _ = reply.send(res);
                        }
                    }
                }
            })?;
        ready_rx
            .await
            .map_err(|_| io::Error::other("f6 matchmaking worker failed to start"))??;
        Ok(Self { tx })
    }

    pub async fn set_bot_filler(&self, filler: Arc<dyn MatchBotFiller>) -> io::Result<()> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(RuntimeCmd::SetBotFiller { filler, reply })
            .await
            .map_err(|_| io::Error::other("f6 matchmaking runtime closed"))?;
        rx.await
            .map_err(|_| io::Error::other("f6 matchmaking runtime dropped"))
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn dispatch(
        &self,
        actor: MatchActor,
        opcode: u32,
        mode: u32,
        subtype: u32,
        body: Vec<u8>,
        quick_join_room: Option<((u16, u32), Vec<u8>)>,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(RuntimeCmd::Dispatch {
                actor,
                opcode,
                mode,
                subtype,
                body,
                quick_join_room,
                now_utc,
                reply,
            })
            .await
            .map_err(|_| io::Error::other("f6 matchmaking runtime closed"))?;
        rx.await
            .map_err(|_| io::Error::other("f6 matchmaking runtime dropped"))?
    }

    pub async fn poll_tick(&self, online_humans: usize) -> io::Result<Vec<C4Delivery>> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(RuntimeCmd::PollTick {
                online_humans,
                reply,
            })
            .await
            .map_err(|_| io::Error::other("f6 matchmaking runtime closed"))?;
        rx.await
            .map_err(|_| io::Error::other("f6 matchmaking runtime dropped"))?
    }

    pub async fn settle_match(
        &self,
        match_id: u64,
        winner_player_id: Option<i64>,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(RuntimeCmd::SettleMatch {
                match_id,
                winner_player_id,
                now_utc,
                reply,
            })
            .await
            .map_err(|_| io::Error::other("f6 matchmaking runtime closed"))?;
        rx.await
            .map_err(|_| io::Error::other("f6 matchmaking runtime dropped"))?
    }

    pub async fn settle_player_outcome(
        &self,
        player_id: i64,
        won: bool,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(RuntimeCmd::SettlePlayerOutcome {
                player_id,
                won,
                now_utc,
                reply,
            })
            .await
            .map_err(|_| io::Error::other("f6 matchmaking runtime closed"))?;
        rx.await
            .map_err(|_| io::Error::other("f6 matchmaking runtime dropped"))?
    }
}
