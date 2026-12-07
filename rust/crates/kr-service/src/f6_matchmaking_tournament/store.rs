//! SQLite persistence for Ranked (`CA Jjang`) ELO ratings, Weekly Ladder scores,
//! match history, idempotent tier reward claims, and Elimination Tournament cups.
//!
//! Uses a dedicated sidecar SQLite database (`<accounts_db>.f6_ranked.sqlite`)
//! when attached to `accounts::Store` so `accounts::Store::validate_schema`'s
//! strict `sqlite_master` migration check remains untouched.

#![deny(unsafe_code)]

use crate::accounts::{Admin, Store};
use kr_wire::kr00967::wire_lucci_u32;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use super::QueueKind;

pub const DEFAULT_INITIAL_ELO: u32 = 1000;
pub const ELO_K_FACTOR: f64 = 32.0;
pub const TOURNAMENT_CHAMPION_LUCCI: u32 = 15_000;

/// CA Jjang 6-grade thresholds and one-time tier promotion Lucci rewards:
/// `(grade 1..=6, min_elo, max_elo, reward_lucci, title_bytes)`.
pub const CAJJANG_GRADES: [(u8, u32, u32, u32, &[u8]); 6] = [
    (1, 0, 1049, 1_000, b"Bronze CA"),
    (2, 1050, 1199, 2_500, b"Silver CA"),
    (3, 1200, 1349, 5_000, b"Gold CA"),
    (4, 1350, 1499, 10_000, b"Platinum CA"),
    (5, 1500, 1699, 20_000, b"Diamond CA"),
    (6, 1700, 9999, 50_000, b"CA Jjang"),
];

pub fn grade_for_elo(elo: u32) -> u8 {
    for &(grade, min_elo, max_elo, _, _) in &CAJJANG_GRADES {
        if elo >= min_elo && elo <= max_elo {
            return grade;
        }
    }
    6
}

pub fn tier_title_for_grade(grade: u8) -> &'static [u8] {
    CAJJANG_GRADES
        .iter()
        .find(|&&(g, _, _, _, _)| g == grade)
        .map(|&(_, _, _, _, title)| title)
        .unwrap_or(b"Bronze CA")
}

pub fn tier_reward_lucci(grade: u8) -> u32 {
    CAJJANG_GRADES
        .iter()
        .find(|&&(g, _, _, _, _)| g == grade)
        .map(|&(_, _, _, lucci, _)| lucci)
        .unwrap_or(0)
}

/// Standard ELO rating delta (`K = 32`). `score` is `1.0` for win, `0.5` for draw, `0.0` for loss.
pub fn compute_elo_delta(player_elo: u32, opponent_elo: u32, score: f64) -> i32 {
    let diff = (f64::from(opponent_elo) - f64::from(player_elo)) / 400.0;
    let expected = 1.0 / (1.0 + 10.0_f64.powf(diff));
    (ELO_K_FACTOR * (score - expected)).round() as i32
}

pub fn apply_elo_delta(player_elo: u32, delta: i32) -> u32 {
    (i64::from(player_elo) + i64::from(delta)).clamp(100, 9999) as u32
}

/// Derives the sidecar SQLite file path alongside an `accounts::Store` database.
pub fn sidecar_ranked_db_path(accounts_db: &Path) -> PathBuf {
    let mut os = accounts_db.as_os_str().to_os_string();
    os.push(".f6_ranked.sqlite");
    PathBuf::from(os)
}

fn db_err(err: rusqlite::Error) -> io::Error {
    io::Error::other(format!("f6 ranked sqlite: {err}"))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerRankedProfile {
    pub player_id: i64,
    pub account_id: i64,
    pub display_name: String,
    pub level: u16,
    pub elo: u32,
    pub best_elo: u32,
    pub ca_jjang_grade: u8,
    pub wins: u32,
    pub losses: u32,
    pub draws: u32,
    pub streak: i32,
    pub weekly_ladder_score: u32,
    pub weekly_wins: u32,
    pub weekly_losses: u32,
    pub tournament_cups: u32,
    pub claimed_tier_mask: u32,
    pub updated_at: i64,
}

impl PlayerRankedProfile {
    pub fn claimed_tier_ids(&self) -> Vec<u32> {
        (1u32..=6)
            .filter(|&g| (self.claimed_tier_mask & (1u32 << (g - 1))) != 0)
            .collect()
    }

    pub fn claimable_tier_ids(&self) -> Vec<u32> {
        (1u32..=u32::from(self.ca_jjang_grade.clamp(1, 6)))
            .filter(|&g| (self.claimed_tier_mask & (1u32 << (g - 1))) == 0)
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankedHistoryEntry {
    pub opponent_name: String,
    /// `1` = win, `0` = loss, `2` = draw
    pub outcome: u32,
    pub delta_elo: i32,
    pub elo_after: u32,
    pub played_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredTournamentRecord {
    pub tournament_id: u16,
    pub round_stage: u8,
    pub state: u8,
    pub human_only: bool,
    pub slots_json: String,
    pub champion_name: Option<String>,
    pub rewarded: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TierClaimResult {
    Claimed {
        tier_id: u32,
        lucci_granted: u32,
        wallet_lucci: Option<u32>,
    },
    InvalidOrAlreadyClaimed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchSettlementSummary {
    pub profile: PlayerRankedProfile,
    pub delta_elo: i32,
    pub promoted_grade: bool,
}

pub struct RankedTournamentStore {
    conn: Connection,
    accounts_db: Option<PathBuf>,
}

impl RankedTournamentStore {
    /// Open sidecar ranked SQLite store paired with an `accounts::Store` database.
    pub fn open_for_accounts_db(accounts_db: &Path) -> io::Result<Self> {
        let ranked_path = sidecar_ranked_db_path(accounts_db);
        let mut store = Self::open_internal(&ranked_path, Some(accounts_db.to_path_buf()))?;
        let _ = store.sync_known_accounts();
        Ok(store)
    }

    /// Open standalone ranked SQLite store (for isolated unit tests without `accounts::Store`).
    pub fn open_standalone(ranked_db: &Path) -> io::Result<Self> {
        Self::open_internal(ranked_db, None)
    }

    fn open_internal(ranked_db: &Path, accounts_db: Option<PathBuf>) -> io::Result<Self> {
        if let Some(parent) = ranked_db.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(ranked_db).map_err(db_err)?;
        conn.busy_timeout(Duration::from_secs(5)).map_err(db_err)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS f6_ranked_ratings (
                 player_id INTEGER PRIMARY KEY,
                 account_id INTEGER NOT NULL,
                 display_name TEXT NOT NULL,
                 level INTEGER NOT NULL DEFAULT 1,
                 elo INTEGER NOT NULL DEFAULT 1000,
                 best_elo INTEGER NOT NULL DEFAULT 1000,
                 ca_jjang_grade INTEGER NOT NULL DEFAULT 1,
                 wins INTEGER NOT NULL DEFAULT 0,
                 losses INTEGER NOT NULL DEFAULT 0,
                 draws INTEGER NOT NULL DEFAULT 0,
                 streak INTEGER NOT NULL DEFAULT 0,
                 weekly_ladder_score INTEGER NOT NULL DEFAULT 1000,
                 weekly_wins INTEGER NOT NULL DEFAULT 0,
                 weekly_losses INTEGER NOT NULL DEFAULT 0,
                 tournament_cups INTEGER NOT NULL DEFAULT 0,
                 claimed_tier_mask INTEGER NOT NULL DEFAULT 0,
                 updated_at INTEGER NOT NULL DEFAULT 0
             ) STRICT;
             CREATE INDEX IF NOT EXISTS idx_f6_ranked_elo
                 ON f6_ranked_ratings(elo DESC, wins DESC, player_id ASC);
             CREATE INDEX IF NOT EXISTS idx_f6_weekly_score
                 ON f6_ranked_ratings(weekly_ladder_score DESC, weekly_wins DESC, player_id ASC);
             CREATE TABLE IF NOT EXISTS f6_ranked_history (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 match_id INTEGER NOT NULL,
                 queue_kind TEXT NOT NULL,
                 player_id INTEGER NOT NULL,
                 opponent_name TEXT NOT NULL,
                 outcome INTEGER NOT NULL,
                 delta_elo INTEGER NOT NULL,
                 elo_after INTEGER NOT NULL,
                 played_at INTEGER NOT NULL
             ) STRICT;
             CREATE INDEX IF NOT EXISTS idx_f6_history_player
                 ON f6_ranked_history(player_id, id DESC);
             CREATE TABLE IF NOT EXISTS f6_tournament_records (
                 tournament_id INTEGER PRIMARY KEY,
                 round_stage INTEGER NOT NULL,
                 state INTEGER NOT NULL,
                 human_only INTEGER NOT NULL DEFAULT 0,
                 slots_json TEXT NOT NULL,
                 champion_name TEXT,
                 rewarded INTEGER NOT NULL DEFAULT 0,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             ) STRICT;",
        )
        .map_err(db_err)?;
        Ok(Self { conn, accounts_db })
    }

    /// Read-only sync of `players` and `player_profiles` from `accounts_db` so existing
    /// accounts appear in leaderboards with accurate display names and levels.
    pub fn sync_known_accounts(&mut self) -> io::Result<usize> {
        let Some(accounts_path) = self.accounts_db.as_ref() else {
            return Ok(0);
        };
        if !accounts_path.exists() {
            return Ok(0);
        }
        let ro = match Connection::open_with_flags(
            accounts_path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        ) {
            Ok(c) => c,
            Err(_) => return Ok(0),
        };
        let _ = ro.busy_timeout(Duration::from_secs(2));
        let mut stmt = match ro.prepare(
            "SELECT p.id, p.account_id, p.display_name,
                    COALESCE((SELECT pp.level FROM player_profiles pp WHERE pp.player_id = p.id), 1),
                    COALESCE((SELECT SUM(mp.outcome = 'win') FROM match_players mp WHERE mp.player_id = p.id), 0),
                    COALESCE((SELECT SUM(mp.outcome = 'loss') FROM match_players mp WHERE mp.player_id = p.id), 0)
             FROM players p
             ORDER BY p.id ASC
             LIMIT 500",
        ) {
            Ok(s) => s,
            Err(_) => return Ok(0),
        };
        let rows: Vec<(i64, i64, String, i64, i64, i64)> = match stmt.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        }) {
            Ok(mapped) => mapped.filter_map(Result::ok).collect(),
            Err(_) => return Ok(0),
        };
        let mut synced = 0usize;
        for (pid, aid, name, lv, base_wins, base_losses) in rows {
            let level = u16::try_from(lv.clamp(1, 999)).unwrap_or(1);
            self.conn
                .execute(
                    "INSERT INTO f6_ranked_ratings(
                        player_id, account_id, display_name, level, elo, best_elo,
                        ca_jjang_grade, wins, losses
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?5, 1, ?6, ?7)
                     ON CONFLICT(player_id) DO UPDATE SET
                        display_name = excluded.display_name,
                        level = excluded.level,
                        wins = MAX(f6_ranked_ratings.wins, excluded.wins),
                        losses = MAX(f6_ranked_ratings.losses, excluded.losses)",
                    params![
                        pid,
                        aid,
                        name,
                        i64::from(level),
                        i64::from(DEFAULT_INITIAL_ELO),
                        base_wins.max(0),
                        base_losses.max(0),
                    ],
                )
                .map_err(db_err)?;
            synced += 1;
        }
        Ok(synced)
    }

    pub fn ensure_player(
        &mut self,
        player_id: i64,
        account_id: i64,
        display_name: &str,
        level: u16,
        now_utc: i64,
    ) -> io::Result<PlayerRankedProfile> {
        let lv = i64::from(level.max(1));
        self.conn
            .execute(
                "INSERT INTO f6_ranked_ratings(
                    player_id, account_id, display_name, level, elo, best_elo,
                    ca_jjang_grade, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?5, 1, ?6)
                 ON CONFLICT(player_id) DO UPDATE SET
                    account_id = excluded.account_id,
                    display_name = excluded.display_name,
                    level = MAX(f6_ranked_ratings.level, excluded.level)",
                params![
                    player_id,
                    account_id,
                    display_name,
                    lv,
                    i64::from(DEFAULT_INITIAL_ELO),
                    now_utc
                ],
            )
            .map_err(db_err)?;
        self.get_player(player_id)?
            .ok_or_else(|| io::Error::other("f6 ranked profile missing after upsert"))
    }

    pub fn get_player(&self, player_id: i64) -> io::Result<Option<PlayerRankedProfile>> {
        self.conn
            .query_row(
                "SELECT player_id, account_id, display_name, level, elo, best_elo,
                        ca_jjang_grade, wins, losses, draws, streak,
                        weekly_ladder_score, weekly_wins, weekly_losses,
                        tournament_cups, claimed_tier_mask, updated_at
                 FROM f6_ranked_ratings
                 WHERE player_id = ?1",
                [player_id],
                Self::map_profile_row,
            )
            .optional()
            .map_err(db_err)
    }

    pub fn find_player_by_name(&self, name: &str) -> io::Result<Option<PlayerRankedProfile>> {
        self.conn
            .query_row(
                "SELECT player_id, account_id, display_name, level, elo, best_elo,
                        ca_jjang_grade, wins, losses, draws, streak,
                        weekly_ladder_score, weekly_wins, weekly_losses,
                        tournament_cups, claimed_tier_mask, updated_at
                 FROM f6_ranked_ratings
                 WHERE lower(display_name) = lower(?1)
                 ORDER BY elo DESC, player_id ASC
                 LIMIT 1",
                [name],
                Self::map_profile_row,
            )
            .optional()
            .map_err(db_err)
    }

    fn map_profile_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PlayerRankedProfile> {
        Ok(PlayerRankedProfile {
            player_id: r.get(0)?,
            account_id: r.get(1)?,
            display_name: r.get(2)?,
            level: u16::try_from(r.get::<_, i64>(3)?.clamp(1, 999)).unwrap_or(1),
            elo: u32::try_from(r.get::<_, i64>(4)?.clamp(100, 9999)).unwrap_or(1000),
            best_elo: u32::try_from(r.get::<_, i64>(5)?.clamp(100, 9999)).unwrap_or(1000),
            ca_jjang_grade: u8::try_from(r.get::<_, i64>(6)?.clamp(1, 6)).unwrap_or(1),
            wins: u32::try_from(r.get::<_, i64>(7)?.max(0)).unwrap_or(0),
            losses: u32::try_from(r.get::<_, i64>(8)?.max(0)).unwrap_or(0),
            draws: u32::try_from(r.get::<_, i64>(9)?.max(0)).unwrap_or(0),
            streak: i32::try_from(r.get::<_, i64>(10)?.clamp(-9999, 9999)).unwrap_or(0),
            weekly_ladder_score: u32::try_from(r.get::<_, i64>(11)?.clamp(0, 99_999))
                .unwrap_or(1000),
            weekly_wins: u32::try_from(r.get::<_, i64>(12)?.max(0)).unwrap_or(0),
            weekly_losses: u32::try_from(r.get::<_, i64>(13)?.max(0)).unwrap_or(0),
            tournament_cups: u32::try_from(r.get::<_, i64>(14)?.max(0)).unwrap_or(0),
            claimed_tier_mask: u32::try_from(r.get::<_, i64>(15)?.max(0)).unwrap_or(0),
            updated_at: r.get(16)?,
        })
    }

    /// Settles a 1v1 or match outcome (`outcome`: `1` = win, `0` = loss, `2` = draw)
    /// against `opponent_elo` / `opponent_name` and persists rating + match history.
    #[allow(clippy::too_many_arguments)]
    pub fn settle_player_match(
        &mut self,
        match_id: u64,
        queue_kind: QueueKind,
        player_id: i64,
        opponent_name: &str,
        opponent_elo: u32,
        outcome: u32,
        now_utc: i64,
    ) -> io::Result<MatchSettlementSummary> {
        let current = self
            .get_player(player_id)?
            .ok_or_else(|| io::Error::other("unknown player in settle_player_match"))?;
        let score = match outcome {
            1 => 1.0,
            2 => 0.5,
            _ => 0.0,
        };
        let delta_elo = match queue_kind {
            QueueKind::NormalQuick671 => 0,
            QueueKind::RankedCaJjang672
            | QueueKind::WeeklyLadder674
            | QueueKind::TournamentElim695 => compute_elo_delta(current.elo, opponent_elo, score),
        };
        let new_elo = apply_elo_delta(current.elo, delta_elo);
        let new_best = current.best_elo.max(new_elo);
        let new_grade = current.ca_jjang_grade.max(grade_for_elo(new_elo));
        let promoted_grade = new_grade > current.ca_jjang_grade;

        let (wins, losses, draws, streak) = match outcome {
            1 => (
                current.wins.saturating_add(1),
                current.losses,
                current.draws,
                if current.streak >= 0 {
                    current.streak.saturating_add(1)
                } else {
                    1
                },
            ),
            2 => (
                current.wins,
                current.losses,
                current.draws.saturating_add(1),
                0,
            ),
            _ => (
                current.wins,
                current.losses.saturating_add(1),
                current.draws,
                if current.streak <= 0 {
                    current.streak.saturating_sub(1)
                } else {
                    -1
                },
            ),
        };

        let (weekly_score, weekly_wins, weekly_losses) = if queue_kind == QueueKind::WeeklyLadder674
        {
            let ladder_delta: i32 = match outcome {
                1 => 25,
                2 => 5,
                _ => -15,
            };
            let next_score = (i64::from(current.weekly_ladder_score) + i64::from(ladder_delta))
                .clamp(100, 99_999) as u32;
            (
                next_score,
                current.weekly_wins + u32::from(outcome == 1),
                current.weekly_losses + u32::from(outcome == 0),
            )
        } else {
            (
                current.weekly_ladder_score,
                current.weekly_wins,
                current.weekly_losses,
            )
        };

        self.conn
            .execute(
                "UPDATE f6_ranked_ratings
                 SET elo = ?1,
                     best_elo = ?2,
                     ca_jjang_grade = ?3,
                     wins = ?4,
                     losses = ?5,
                     draws = ?6,
                     streak = ?7,
                     weekly_ladder_score = ?8,
                     weekly_wins = ?9,
                     weekly_losses = ?10,
                     updated_at = ?11
                 WHERE player_id = ?12",
                params![
                    i64::from(new_elo),
                    i64::from(new_best),
                    i64::from(new_grade),
                    i64::from(wins),
                    i64::from(losses),
                    i64::from(draws),
                    i64::from(streak),
                    i64::from(weekly_score),
                    i64::from(weekly_wins),
                    i64::from(weekly_losses),
                    now_utc,
                    player_id,
                ],
            )
            .map_err(db_err)?;

        self.conn
            .execute(
                "INSERT INTO f6_ranked_history(
                    match_id, queue_kind, player_id, opponent_name,
                    outcome, delta_elo, elo_after, played_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    match_id as i64,
                    queue_kind.as_str(),
                    player_id,
                    opponent_name,
                    i64::from(outcome),
                    i64::from(delta_elo),
                    i64::from(new_elo),
                    now_utc,
                ],
            )
            .map_err(db_err)?;

        let profile = self
            .get_player(player_id)?
            .ok_or_else(|| io::Error::other("missing player after settle"))?;
        Ok(MatchSettlementSummary {
            profile,
            delta_elo,
            promoted_grade,
        })
    }

    /// Idempotently claims a CA Jjang tier reward (`C->S 672 sub=6`).
    /// `reward_index` is resolved against `profile.claimable_tier_ids()` first
    /// (`CA.exe 0x009EFA40` 0-based index into `S->C 702` vector), or as a direct
    /// 1-based tier ID (`1..=6`) if `reward_index >= 1`.
    pub fn claim_tier_reward(
        &mut self,
        player_id: i64,
        reward_index: u32,
        now_utc: i64,
    ) -> io::Result<TierClaimResult> {
        let Some(profile) = self.get_player(player_id)? else {
            return Ok(TierClaimResult::InvalidOrAlreadyClaimed);
        };
        let claimable = profile.claimable_tier_ids();
        let tier_id = if let Some(&id) = claimable.get(reward_index as usize) {
            id
        } else if (1..=6).contains(&reward_index) && claimable.contains(&reward_index) {
            reward_index
        } else {
            return Ok(TierClaimResult::InvalidOrAlreadyClaimed);
        };

        let bit = 1u32 << (tier_id - 1);
        let new_mask = profile.claimed_tier_mask | bit;
        let changed = self
            .conn
            .execute(
                "UPDATE f6_ranked_ratings
                 SET claimed_tier_mask = ?1, updated_at = ?2
                 WHERE player_id = ?3 AND (claimed_tier_mask & ?4) = 0",
                params![i64::from(new_mask), now_utc, player_id, i64::from(bit)],
            )
            .map_err(db_err)?;
        if changed == 0 {
            return Ok(TierClaimResult::InvalidOrAlreadyClaimed);
        }
        let lucci = tier_reward_lucci(tier_id as u8);
        let key = format!("f6-cajjang-tier-{player_id}-{tier_id}");
        let wallet_lucci =
            self.grant_lucci_to_account(player_id, i64::from(lucci), "cajjang_tier_reward", &key)?;
        Ok(TierClaimResult::Claimed {
            tier_id,
            lucci_granted: lucci,
            wallet_lucci,
        })
    }

    pub fn grant_lucci_to_account(
        &self,
        player_id: i64,
        amount: i64,
        reason: &'static str,
        idempotency_key: &str,
    ) -> io::Result<Option<u32>> {
        if amount <= 0 {
            return Ok(None);
        }
        let Some(accounts_path) = self.accounts_db.as_ref() else {
            return Ok(None);
        };
        if !accounts_path.exists() {
            return Ok(None);
        }
        let admin = Admin {
            actor: "system:f6_ranked",
            reason,
        };
        let store = Store::open_existing(accounts_path)
            .map_err(|e| io::Error::other(format!("open accounts store: {e:?}")))?;
        let receipt = store
            .admin_grant_lucci(&admin, player_id, amount, idempotency_key, None)
            .map_err(|e| io::Error::other(format!("grant lucci: {e:?}")))?;
        Ok(wire_lucci_u32(receipt.profile.lucci).ok())
    }

    pub fn total_players(&self) -> io::Result<u32> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM f6_ranked_ratings", [], |r| r.get(0))
            .map_err(db_err)?;
        Ok(u32::try_from(count.max(0)).unwrap_or(0))
    }

    /// 1-based CA Jjang ELO rank for `player_id`.
    pub fn cajjang_rank_of(&self, player_id: i64) -> io::Result<u32> {
        let Some(me) = self.get_player(player_id)? else {
            return Ok(1);
        };
        let ahead: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM f6_ranked_ratings
                 WHERE elo > ?1
                    OR (elo = ?1 AND wins > ?2)
                    OR (elo = ?1 AND wins = ?2 AND player_id < ?3)",
                params![i64::from(me.elo), i64::from(me.wins), player_id],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        Ok(u32::try_from(ahead.max(0) + 1).unwrap_or(1))
    }

    /// 1-based Weekly Ladder rank for `player_id`.
    pub fn weekly_rank_of(&self, player_id: i64) -> io::Result<u32> {
        let Some(me) = self.get_player(player_id)? else {
            return Ok(1);
        };
        let ahead: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM f6_ranked_ratings
                 WHERE weekly_ladder_score > ?1
                    OR (weekly_ladder_score = ?1 AND weekly_wins > ?2)
                    OR (weekly_ladder_score = ?1 AND weekly_wins = ?2 AND player_id < ?3)",
                params![
                    i64::from(me.weekly_ladder_score),
                    i64::from(me.weekly_wins),
                    player_id
                ],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        Ok(u32::try_from(ahead.max(0) + 1).unwrap_or(1))
    }

    pub fn top_cajjang_page(
        &self,
        page: u32,
        page_size: usize,
    ) -> io::Result<Vec<(u32, PlayerRankedProfile)>> {
        let size = page_size.clamp(1, 50);
        let offset = (page as usize).saturating_mul(size);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT player_id, account_id, display_name, level, elo, best_elo,
                        ca_jjang_grade, wins, losses, draws, streak,
                        weekly_ladder_score, weekly_wins, weekly_losses,
                        tournament_cups, claimed_tier_mask, updated_at
                 FROM f6_ranked_ratings
                 ORDER BY elo DESC, wins DESC, player_id ASC
                 LIMIT ?1 OFFSET ?2",
            )
            .map_err(db_err)?;
        let profiles: Vec<PlayerRankedProfile> = stmt
            .query_map(params![size as i64, offset as i64], Self::map_profile_row)
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(profiles
            .into_iter()
            .enumerate()
            .map(|(idx, p)| ((offset + idx + 1) as u32, p))
            .collect())
    }

    pub fn top_weekly_ladder_page(
        &self,
        page: u32,
        page_size: usize,
    ) -> io::Result<Vec<(u32, PlayerRankedProfile)>> {
        let size = page_size.clamp(1, 50);
        let offset = (page as usize).saturating_mul(size);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT player_id, account_id, display_name, level, elo, best_elo,
                        ca_jjang_grade, wins, losses, draws, streak,
                        weekly_ladder_score, weekly_wins, weekly_losses,
                        tournament_cups, claimed_tier_mask, updated_at
                 FROM f6_ranked_ratings
                 ORDER BY weekly_ladder_score DESC, weekly_wins DESC, player_id ASC
                 LIMIT ?1 OFFSET ?2",
            )
            .map_err(db_err)?;
        let profiles: Vec<PlayerRankedProfile> = stmt
            .query_map(params![size as i64, offset as i64], Self::map_profile_row)
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(profiles
            .into_iter()
            .enumerate()
            .map(|(idx, p)| ((offset + idx + 1) as u32, p))
            .collect())
    }

    pub fn recent_history(
        &self,
        player_id: i64,
        limit: usize,
    ) -> io::Result<Vec<RankedHistoryEntry>> {
        let cap = limit.clamp(1, 50) as i64;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT opponent_name, outcome, delta_elo, elo_after, played_at
                 FROM f6_ranked_history
                 WHERE player_id = ?1
                 ORDER BY id DESC
                 LIMIT ?2",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![player_id, cap], |r| {
                Ok(RankedHistoryEntry {
                    opponent_name: r.get(0)?,
                    outcome: u32::try_from(r.get::<_, i64>(1)?.max(0)).unwrap_or(0),
                    delta_elo: i32::try_from(r.get::<_, i64>(2)?.clamp(-1000, 1000)).unwrap_or(0),
                    elo_after: u32::try_from(r.get::<_, i64>(3)?.clamp(100, 9999)).unwrap_or(1000),
                    played_at: r.get(4)?,
                })
            })
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(rows)
    }

    pub fn load_tournament(
        &self,
        tournament_id: u16,
    ) -> io::Result<Option<StoredTournamentRecord>> {
        self.conn
            .query_row(
                "SELECT tournament_id, round_stage, state, human_only,
                        slots_json, champion_name, rewarded
                 FROM f6_tournament_records
                 WHERE tournament_id = ?1",
                [i64::from(tournament_id)],
                |r| {
                    Ok(StoredTournamentRecord {
                        tournament_id: u16::try_from(r.get::<_, i64>(0)?).unwrap_or(1),
                        round_stage: u8::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                        state: u8::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
                        human_only: r.get::<_, i64>(3)? != 0,
                        slots_json: r.get(4)?,
                        champion_name: r.get(5)?,
                        rewarded: r.get::<_, i64>(6)? != 0,
                    })
                },
            )
            .optional()
            .map_err(db_err)
    }

    pub fn latest_active_tournament(&self) -> io::Result<Option<StoredTournamentRecord>> {
        self.conn
            .query_row(
                "SELECT tournament_id, round_stage, state, human_only,
                        slots_json, champion_name, rewarded
                 FROM f6_tournament_records
                 ORDER BY tournament_id DESC
                 LIMIT 1",
                [],
                |r| {
                    Ok(StoredTournamentRecord {
                        tournament_id: u16::try_from(r.get::<_, i64>(0)?).unwrap_or(1),
                        round_stage: u8::try_from(r.get::<_, i64>(1)?).unwrap_or(0),
                        state: u8::try_from(r.get::<_, i64>(2)?).unwrap_or(0),
                        human_only: r.get::<_, i64>(3)? != 0,
                        slots_json: r.get(4)?,
                        champion_name: r.get(5)?,
                        rewarded: r.get::<_, i64>(6)? != 0,
                    })
                },
            )
            .optional()
            .map_err(db_err)
    }

    pub fn save_tournament(
        &mut self,
        rec: &StoredTournamentRecord,
        now_utc: i64,
    ) -> io::Result<()> {
        self.conn
            .execute(
                "INSERT INTO f6_tournament_records(
                    tournament_id, round_stage, state, human_only,
                    slots_json, champion_name, rewarded, created_at, updated_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)
                 ON CONFLICT(tournament_id) DO UPDATE SET
                    round_stage = excluded.round_stage,
                    state = excluded.state,
                    human_only = excluded.human_only,
                    slots_json = excluded.slots_json,
                    champion_name = excluded.champion_name,
                    rewarded = excluded.rewarded,
                    updated_at = excluded.updated_at",
                params![
                    i64::from(rec.tournament_id),
                    i64::from(rec.round_stage),
                    i64::from(rec.state),
                    i64::from(u8::from(rec.human_only)),
                    rec.slots_json,
                    rec.champion_name,
                    i64::from(u8::from(rec.rewarded)),
                    now_utc,
                ],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub fn award_tournament_champion(
        &mut self,
        tournament_id: u16,
        winner_player_id: Option<i64>,
        champion_name: &str,
        now_utc: i64,
    ) -> io::Result<Option<u32>> {
        let changed = self
            .conn
            .execute(
                "UPDATE f6_tournament_records
                 SET champion_name = ?1, rewarded = 1, round_stage = 3, state = 2, updated_at = ?2
                 WHERE tournament_id = ?3 AND rewarded = 0",
                params![champion_name, now_utc, i64::from(tournament_id)],
            )
            .map_err(db_err)?;
        if changed == 0 {
            return Ok(None);
        }
        let Some(pid) = winner_player_id else {
            return Ok(None);
        };
        self.conn
            .execute(
                "UPDATE f6_ranked_ratings
                 SET tournament_cups = tournament_cups + 1, updated_at = ?1
                 WHERE player_id = ?2",
                params![now_utc, pid],
            )
            .map_err(db_err)?;
        let key = format!("f6-tourney-champ-{tournament_id}-{pid}");
        self.grant_lucci_to_account(
            pid,
            i64::from(TOURNAMENT_CHAMPION_LUCCI),
            "tournament_champion_prize",
            &key,
        )
    }

    pub fn recent_champions(&self, limit: usize) -> io::Result<Vec<String>> {
        let cap = limit.clamp(1, 20) as i64;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT champion_name FROM f6_tournament_records
                 WHERE champion_name IS NOT NULL
                 ORDER BY tournament_id DESC
                 LIMIT ?1",
            )
            .map_err(db_err)?;
        let names = stmt
            .query_map([cap], |r| r.get::<_, String>(0))
            .map_err(db_err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(names)
    }
}
