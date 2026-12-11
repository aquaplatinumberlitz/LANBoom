//! Live matchmaking queue engine for Normal Quick-Start (`C->S 671`),
//! Ranked `CA Jjang` 1v1 (`C->S 672`), and Weekly Ladder (`C->S 674`).
//!
//! Enforces strict human-first pairing and dual-level bot gating:
//! a player with `MatchBotFiller::can_fill_bots(..) == false` (Server `BotMode != Full`
//! or `/bot match off`) is NEVER matched against AI bots.

#![deny(unsafe_code)]

use crate::f5_choco_router::C4Delivery;
use kr_wire::kr00967::{
    matching_tournament::{
        MatchCancelOrPenalty715, MatchQueueFlag716, MatchQueueRuleCfg, MatchSessionBind685,
        MatchSystemTime16, MatchWaitingDlg680, MatchWaitingState680,
        OPCODE_CAJJANG_MATCH_ACCEPT_691, OPCODE_CAJJANG_MATCH_FAILED_692,
        OPCODE_NORMAL_MATCH_ACCEPT_688, OPCODE_NORMAL_MATCH_FAILED_689,
        OPCODE_WEEKLY_LADDER_MATCH_ACCEPT_723, encode_empty_match_signal,
    },
    quick_join_target519, text949x,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
};

use super::{
    BotDifficulty, BotFillOutcome, BotFillRequest, LADDER_MAP_GROUP, MatchActor, MatchBotFiller,
    QueueKind,
};

const BOT_NAME_POOL: [&str; 8] = [
    "Bot_Dao",
    "Bot_Bazzi",
    "Bot_Marid",
    "Bot_Kephi",
    "Bot_Ethi",
    "Bot_Mos",
    "Bot_Uni",
    "Bot_Dizni",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QueueConfig {
    /// Human-vs-human search window before bot fill when >= 2 humans are online.
    pub human_pair_window_ms: u64,
    /// Fast bot-fill window when <= 1 human is online on the server.
    pub solo_bot_fill_ms: u64,
    /// Maximum time to wait for `sub = 3` ready-check acceptance.
    pub accept_timeout_ms: u64,
}

impl Default for QueueConfig {
    fn default() -> Self {
        Self {
            human_pair_window_ms: 8_000,
            solo_bot_fill_ms: 1_500,
            accept_timeout_ms: 20_000,
        }
    }
}

#[derive(Clone, Debug)]
pub struct QueueEntry {
    pub actor: MatchActor,
    pub queue_kind: QueueKind,
    pub mode_kind: u8,
    pub sub_mode: u32,
    pub local_sns: Vec<u32>,
    pub banned_maps: Vec<u32>,
    pub elo: u32,
    pub enqueued_ms: u64,
}

impl QueueEntry {
    pub fn total_players_needed(&self) -> usize {
        match self.queue_kind {
            QueueKind::NormalQuick671 if self.sub_mode >= 1 => 4,
            _ => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MatchOpponent {
    Human,
    Bots {
        difficulty: BotDifficulty,
        outcome: BotFillOutcome,
    },
}

#[derive(Clone, Debug)]
pub struct ActiveMatch {
    pub match_id: u64,
    pub queue_kind: QueueKind,
    pub map_name: String,
    pub map_id: u32,
    pub humans: Vec<(MatchActor, u32)>,
    pub accepted_players: BTreeSet<i64>,
    pub opponent: MatchOpponent,
    pub created_ms: u64,
    pub launched: bool,
    pub settled: bool,
}

impl ActiveMatch {
    pub fn is_bot_filled(&self) -> bool {
        matches!(self.opponent, MatchOpponent::Bots { .. })
    }
}

pub struct QueueManager {
    pub config: QueueConfig,
    next_match_id: u64,
    waiting: Vec<QueueEntry>,
    active_matches: BTreeMap<u64, ActiveMatch>,
}

impl Default for QueueManager {
    fn default() -> Self {
        Self::new(QueueConfig::default())
    }
}

fn wire_name(name: &str) -> Vec<u8> {
    text949x::encode_name(name).unwrap_or_else(|_| {
        name.bytes()
            .filter(|&b| b != 0 && b >= 0x20)
            .take(24)
            .collect()
    })
}

fn accept_prompt_opcode(kind: QueueKind) -> u32 {
    match kind {
        QueueKind::NormalQuick671 | QueueKind::TournamentElim695 => OPCODE_NORMAL_MATCH_ACCEPT_688,
        QueueKind::RankedCaJjang672 => OPCODE_CAJJANG_MATCH_ACCEPT_691,
        QueueKind::WeeklyLadder674 => OPCODE_WEEKLY_LADDER_MATCH_ACCEPT_723,
    }
}

fn failed_prompt_opcode(kind: QueueKind) -> u32 {
    match kind {
        QueueKind::RankedCaJjang672 => OPCODE_CAJJANG_MATCH_FAILED_692,
        _ => OPCODE_NORMAL_MATCH_FAILED_689,
    }
}

fn waiting_dlg_packet(
    player_id: i64,
    kind: QueueKind,
    sub_mode: u32,
    wait_state: u32,
    elapsed_secs: u32,
    names: &[String],
) -> io::Result<C4Delivery> {
    let st = MatchSystemTime16::ymd_hms(2026, 12, 7, 12, 0, 0);
    let match_type = match kind {
        QueueKind::NormalQuick671 => 1,
        QueueKind::RankedCaJjang672 => 2,
        QueueKind::WeeklyLadder674 => 3,
        QueueKind::TournamentElim695 => 4,
    };
    let dlg = MatchWaitingDlg680::Active(Box::new(MatchWaitingState680 {
        rule: MatchQueueRuleCfg {
            match_type,
            sub_mode,
            team_size: 1,
            ..MatchQueueRuleCfg::default()
        },
        queue_id: match_type,
        wait_state,
        est_wait_secs: 5,
        elapsed_secs,
        times: [st; 4],
        entries: names.iter().map(|n| (st, wire_name(n))).collect(),
    }));
    Ok(C4Delivery::packet(
        player_id,
        MatchWaitingDlg680::OPCODE,
        dlg.encode()?,
    ))
}

impl QueueManager {
    pub fn new(config: QueueConfig) -> Self {
        Self {
            config,
            next_match_id: 1_000,
            waiting: Vec::new(),
            active_matches: BTreeMap::new(),
        }
    }

    pub fn waiting_len(&self) -> usize {
        self.waiting.len()
    }

    pub fn is_waiting(&self, player_id: i64) -> bool {
        self.waiting.iter().any(|e| e.actor.player_id == player_id)
    }

    pub fn active_match(&self, match_id: u64) -> Option<&ActiveMatch> {
        self.active_matches.get(&match_id)
    }

    pub fn active_match_for_player(&self, player_id: i64) -> Option<&ActiveMatch> {
        self.active_matches
            .values()
            .rev()
            .find(|m| !m.settled && m.humans.iter().any(|(a, _)| a.player_id == player_id))
    }

    pub fn mark_settled(&mut self, match_id: u64) -> Option<ActiveMatch> {
        let m = self.active_matches.get_mut(&match_id)?;
        if m.settled {
            return None;
        }
        m.settled = true;
        Some(m.clone())
    }

    fn alloc_match_id(&mut self) -> u64 {
        let id = self.next_match_id;
        self.next_match_id = self.next_match_id.saturating_add(1);
        id
    }

    fn select_map(match_id: u64, banned_a: &[u32], banned_b: &[u32]) -> (String, u32) {
        let allowed: Vec<(&str, u32)> = LADDER_MAP_GROUP
            .iter()
            .copied()
            .filter(|&(_, id)| !banned_a.contains(&id) && !banned_b.contains(&id))
            .collect();
        let pool = if allowed.is_empty() {
            LADDER_MAP_GROUP.as_slice()
        } else {
            allowed.as_slice()
        };
        let (name, id) = pool[(match_id as usize) % pool.len()];
        (name.to_string(), id)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn enqueue(
        &mut self,
        actor: MatchActor,
        queue_kind: QueueKind,
        mode_kind: u8,
        sub_mode: u32,
        local_sns: Vec<u32>,
        banned_maps: Vec<u32>,
        elo: u32,
        now_ms: u64,
    ) -> io::Result<Vec<C4Delivery>> {
        // Cleanly replace any prior waiting entry for the same player.
        self.waiting
            .retain(|e| e.actor.player_id != actor.player_id);

        // Human-first check: pair immediately if a compatible human is already waiting!
        if let Some(idx) = self.find_compatible_human(queue_kind, sub_mode, elo, 0) {
            let partner = self.waiting.remove(idx);
            let entry = QueueEntry {
                actor,
                queue_kind,
                mode_kind,
                sub_mode,
                local_sns,
                banned_maps,
                elo,
                enqueued_ms: now_ms,
            };
            return self.form_human_pair(partner, entry, now_ms);
        }

        let player_id = actor.player_id;
        let display_name = actor.display_name.clone();
        self.waiting.push(QueueEntry {
            actor,
            queue_kind,
            mode_kind,
            sub_mode,
            local_sns,
            banned_maps,
            elo,
            enqueued_ms: now_ms,
        });

        Ok(vec![
            C4Delivery::packet(
                player_id,
                MatchQueueFlag716::OPCODE,
                MatchQueueFlag716 { queue_flag: 1 }.encode()?,
            ),
            waiting_dlg_packet(
                player_id,
                queue_kind,
                sub_mode,
                MatchWaitingDlg680::WAIT_SEARCHING,
                0,
                &[display_name],
            )?,
        ])
    }

    fn find_compatible_human(
        &self,
        queue_kind: QueueKind,
        sub_mode: u32,
        elo: u32,
        wait_ms: u64,
    ) -> Option<usize> {
        let max_gap: u32 = if wait_ms >= 8_000 {
            u32::MAX
        } else if wait_ms >= 4_000 {
            450
        } else {
            250
        };
        self.waiting
            .iter()
            .enumerate()
            .filter(|(_, other)| {
                other.queue_kind == queue_kind
                    && (queue_kind != QueueKind::NormalQuick671 || other.sub_mode == sub_mode)
                    && other.elo.abs_diff(elo) <= max_gap
            })
            .min_by_key(|(_, other)| other.elo.abs_diff(elo))
            .map(|(idx, _)| idx)
    }

    fn form_human_pair(
        &mut self,
        first: QueueEntry,
        second: QueueEntry,
        now_ms: u64,
    ) -> io::Result<Vec<C4Delivery>> {
        let match_id = self.alloc_match_id();
        let queue_kind = first.queue_kind;
        let sub_mode = first.sub_mode;
        let (map_name, map_id) =
            Self::select_map(match_id, &first.banned_maps, &second.banned_maps);
        let names = vec![
            first.actor.display_name.clone(),
            second.actor.display_name.clone(),
        ];
        let humans = vec![(first.actor, first.elo), (second.actor, second.elo)];

        let mut out = Vec::with_capacity(8);
        for (human, _) in &humans {
            out.push(C4Delivery::packet(
                human.player_id,
                MatchQueueFlag716::OPCODE,
                MatchQueueFlag716 { queue_flag: 1 }.encode()?,
            ));
            out.push(C4Delivery::packet(
                human.player_id,
                MatchSessionBind685::OPCODE,
                MatchSessionBind685 {
                    is_match_room: true,
                    match_state: 2,
                    match_id,
                }
                .encode()?,
            ));
            out.push(waiting_dlg_packet(
                human.player_id,
                queue_kind,
                sub_mode,
                MatchWaitingDlg680::WAIT_FOUND_COUNTDOWN,
                0,
                &names,
            )?);
            out.push(C4Delivery::packet(
                human.player_id,
                accept_prompt_opcode(queue_kind),
                encode_empty_match_signal(),
            ));
        }

        self.active_matches.insert(
            match_id,
            ActiveMatch {
                match_id,
                queue_kind,
                map_name,
                map_id,
                humans,
                accepted_players: BTreeSet::new(),
                opponent: MatchOpponent::Human,
                created_ms: now_ms,
                launched: false,
                settled: false,
            },
        );
        Ok(out)
    }

    /// Periodic tick: pairs waiting humans as ELO windows widen, fills eligible
    /// timed-out searchers with ELO-calibrated AI bots ONLY when
    /// `bot_filler.can_fill_bots(account_id, &display_name)` returns `true`, and
    /// expires stale unaccepted matches.
    pub fn poll_timeouts(
        &mut self,
        bot_filler: &dyn MatchBotFiller,
        online_humans: usize,
        now_ms: u64,
    ) -> io::Result<Vec<C4Delivery>> {
        let mut out = Vec::new();

        // 1. Human-vs-human widening pass.
        loop {
            let mut paired: Option<(usize, usize)> = None;
            for i in 0..self.waiting.len() {
                let wait_i = now_ms.saturating_sub(self.waiting[i].enqueued_ms);
                for j in (i + 1)..self.waiting.len() {
                    if self.waiting[i].queue_kind != self.waiting[j].queue_kind {
                        continue;
                    }
                    if self.waiting[i].queue_kind == QueueKind::NormalQuick671
                        && self.waiting[i].sub_mode != self.waiting[j].sub_mode
                    {
                        continue;
                    }
                    let wait_max = wait_i.max(now_ms.saturating_sub(self.waiting[j].enqueued_ms));
                    let max_gap: u32 = if wait_max >= 8_000 {
                        u32::MAX
                    } else if wait_max >= 4_000 {
                        450
                    } else {
                        250
                    };
                    if self.waiting[i].elo.abs_diff(self.waiting[j].elo) <= max_gap {
                        paired = Some((i, j));
                        break;
                    }
                }
                if paired.is_some() {
                    break;
                }
            }
            let Some((i, j)) = paired else {
                break;
            };
            let second = self.waiting.remove(j);
            let first = self.waiting.remove(i);
            out.extend(self.form_human_pair(first, second, now_ms)?);
        }

        // 2. Bot-fill pass (strictly respects `bot_filler.can_fill_bots`).
        let fill_window = if online_humans <= 1 {
            self.config.solo_bot_fill_ms
        } else {
            self.config.human_pair_window_ms
        };

        const MAX_NO_BOT_SEARCH_MS: u64 = 45_000;
        let mut idx = 0usize;
        while idx < self.waiting.len() {
            let elapsed = now_ms.saturating_sub(self.waiting[idx].enqueued_ms);
            let can_fill = bot_filler.can_fill_bots(
                self.waiting[idx].actor.account_id,
                &self.waiting[idx].actor.display_name,
            );
            if !can_fill {
                if elapsed >= MAX_NO_BOT_SEARCH_MS {
                    let entry = self.waiting.remove(idx);
                    let player_id = entry.actor.player_id;
                    let queue_kind = entry.queue_kind;
                    out.push(C4Delivery::packet(
                        player_id,
                        failed_prompt_opcode(queue_kind),
                        encode_empty_match_signal(),
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        MatchWaitingDlg680::OPCODE,
                        MatchWaitingDlg680::Closed.encode()?,
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        MatchCancelOrPenalty715::OPCODE,
                        MatchCancelOrPenalty715::silent_reset().encode()?,
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        MatchQueueFlag716::OPCODE,
                        MatchQueueFlag716 { queue_flag: 0 }.encode()?,
                    ));
                    continue;
                }
                idx += 1;
                continue;
            }
            if elapsed < fill_window {
                idx += 1;
                continue;
            }

            let entry = self.waiting.remove(idx);
            let match_id = self.alloc_match_id();
            let (map_name, map_id) = Self::select_map(match_id, &entry.banned_maps, &[]);
            let difficulty = BotDifficulty::from_elo(entry.elo);
            let bot_count = entry.total_players_needed().saturating_sub(1).max(1);
            let suggested_bot_names: Vec<String> = (0..bot_count)
                .map(|b| BOT_NAME_POOL[((match_id as usize) + b) % BOT_NAME_POOL.len()].to_string())
                .collect();

            let fill_req = BotFillRequest {
                queue_kind: entry.queue_kind,
                match_id,
                human_account_id: entry.actor.account_id,
                human_player_id: entry.actor.player_id,
                human_name: entry.actor.display_name.clone(),
                human_elo: entry.elo,
                bot_count,
                difficulty,
                map_name: map_name.clone(),
                map_id,
                suggested_bot_names: suggested_bot_names.clone(),
            };
            let outcome = match bot_filler.spawn_bots_for_match(&fill_req) {
                Ok(outcome) => outcome,
                Err(_) => {
                    // Never leave the player trapped in `Dig_Matching` when bot spawn fails.
                    let player_id = entry.actor.player_id;
                    let queue_kind = entry.queue_kind;
                    out.push(C4Delivery::packet(
                        player_id,
                        failed_prompt_opcode(queue_kind),
                        encode_empty_match_signal(),
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        MatchWaitingDlg680::OPCODE,
                        MatchWaitingDlg680::Closed.encode()?,
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        MatchCancelOrPenalty715::OPCODE,
                        MatchCancelOrPenalty715::silent_reset().encode()?,
                    ));
                    out.push(C4Delivery::packet(
                        player_id,
                        MatchQueueFlag716::OPCODE,
                        MatchQueueFlag716 { queue_flag: 0 }.encode()?,
                    ));
                    continue;
                }
            };
            let mut names = vec![entry.actor.display_name.clone()];
            if outcome.bot_names.is_empty() {
                names.extend(suggested_bot_names);
            } else {
                names.extend(outcome.bot_names.iter().cloned());
            }

            let player_id = entry.actor.player_id;
            let queue_kind = entry.queue_kind;
            let sub_mode = entry.sub_mode;
            out.push(C4Delivery::packet(
                player_id,
                MatchSessionBind685::OPCODE,
                MatchSessionBind685 {
                    is_match_room: true,
                    match_state: 2,
                    match_id,
                }
                .encode()?,
            ));
            out.push(waiting_dlg_packet(
                player_id,
                queue_kind,
                sub_mode,
                MatchWaitingDlg680::WAIT_FOUND_COUNTDOWN,
                (elapsed / 1000) as u32,
                &names,
            )?);
            out.push(C4Delivery::packet(
                player_id,
                accept_prompt_opcode(queue_kind),
                encode_empty_match_signal(),
            ));

            self.active_matches.insert(
                match_id,
                ActiveMatch {
                    match_id,
                    queue_kind,
                    map_name,
                    map_id,
                    humans: vec![(entry.actor, entry.elo)],
                    accepted_players: BTreeSet::new(),
                    opponent: MatchOpponent::Bots {
                        difficulty,
                        outcome,
                    },
                    created_ms: now_ms,
                    launched: false,
                    settled: false,
                },
            );
        }

        // 3. Auto-launch live KR-00967 CA.exe matches after the 5s Dig_Matching countdown
        //    when neither client sends C->S 671/672/674 sub=3 Accept (KR-00967 Dig_Matching
        //    has no user-clickable Accept button; 0x00a20960 only fires on re-entry; DEF-7F-03).
        let auto_launch_ids: Vec<u64> = self
            .active_matches
            .iter()
            .filter(|(_, m)| {
                !m.launched
                    && m.accepted_players.is_empty()
                    && now_ms.saturating_sub(m.created_ms) >= 5_000
            })
            .map(|(&id, _)| id)
            .collect();
        for id in auto_launch_ids {
            if let Some(m) = self.active_matches.get_mut(&id) {
                m.launched = true;
                let hosted_tuple = match &m.opponent {
                    MatchOpponent::Bots { outcome, .. } => outcome.hosted_room,
                    MatchOpponent::Human => None,
                };
                for (human, _) in &m.humans {
                    out.push(C4Delivery::packet(
                        human.player_id,
                        MatchWaitingDlg680::OPCODE,
                        MatchWaitingDlg680::Closed.encode()?,
                    ));
                    // S->C 715 (silent_reset, reason=0) triggers 0x00a2089b -> CloseModal(2)
                    // in Dig_Matching with zero penalty popup (0x00a23435 skips msgbox when != 2).
                    out.push(C4Delivery::packet(
                        human.player_id,
                        MatchCancelOrPenalty715::OPCODE,
                        MatchCancelOrPenalty715::silent_reset().encode()?,
                    ));
                    out.push(C4Delivery::packet(
                        human.player_id,
                        MatchQueueFlag716::OPCODE,
                        MatchQueueFlag716 { queue_flag: 0 }.encode()?,
                    ));
                    out.push(C4Delivery::packet(
                        human.player_id,
                        MatchSessionBind685::OPCODE,
                        MatchSessionBind685 {
                            is_match_room: true,
                            match_state: 3,
                            match_id: id,
                        }
                        .encode()?,
                    ));
                    if let Some((session, room_id)) = hosted_tuple
                        && session > 0
                        && room_id > 0
                        && let Ok(target519) = quick_join_target519(session, room_id)
                    {
                        out.push(C4Delivery::packet(human.player_id, 519, target519));
                    }
                }
            }
        }

        // 4. Expire stale partially-accepted pending matches cleanly.
        let expired_ids: Vec<u64> = self
            .active_matches
            .iter()
            .filter(|(_, m)| {
                !m.launched && now_ms.saturating_sub(m.created_ms) > self.config.accept_timeout_ms
            })
            .map(|(&id, _)| id)
            .collect();
        for id in expired_ids {
            if let Some(m) = self.active_matches.remove(&id) {
                for (human, _) in &m.humans {
                    out.push(C4Delivery::packet(
                        human.player_id,
                        failed_prompt_opcode(m.queue_kind),
                        encode_empty_match_signal(),
                    ));
                    out.push(C4Delivery::packet(
                        human.player_id,
                        MatchWaitingDlg680::OPCODE,
                        MatchWaitingDlg680::Closed.encode()?,
                    ));
                    out.push(C4Delivery::packet(
                        human.player_id,
                        MatchCancelOrPenalty715::OPCODE,
                        MatchCancelOrPenalty715::silent_reset().encode()?,
                    ));
                    out.push(C4Delivery::packet(
                        human.player_id,
                        MatchQueueFlag716::OPCODE,
                        MatchQueueFlag716 { queue_flag: 0 }.encode()?,
                    ));
                }
            }
        }

        Ok(out)
    }

    pub fn cancel(&mut self, player_id: i64) -> io::Result<Vec<C4Delivery>> {
        self.waiting.retain(|e| e.actor.player_id != player_id);

        let mut out = Vec::with_capacity(6);
        // If cancelling during a pending ready-check, abort the pending match cleanly.
        let pending_id = self
            .active_matches
            .iter()
            .find(|(_, m)| !m.launched && m.humans.iter().any(|(a, _)| a.player_id == player_id))
            .map(|(&id, _)| id);
        if let Some(id) = pending_id
            && let Some(m) = self.active_matches.remove(&id)
        {
            for (other, _) in m.humans.iter().filter(|(a, _)| a.player_id != player_id) {
                out.push(C4Delivery::packet(
                    other.player_id,
                    failed_prompt_opcode(m.queue_kind),
                    encode_empty_match_signal(),
                ));
                out.push(C4Delivery::packet(
                    other.player_id,
                    MatchWaitingDlg680::OPCODE,
                    MatchWaitingDlg680::Closed.encode()?,
                ));
                out.push(C4Delivery::packet(
                    other.player_id,
                    MatchCancelOrPenalty715::OPCODE,
                    MatchCancelOrPenalty715::silent_reset().encode()?,
                ));
                out.push(C4Delivery::packet(
                    other.player_id,
                    MatchQueueFlag716::OPCODE,
                    MatchQueueFlag716 { queue_flag: 0 }.encode()?,
                ));
            }
        }

        out.push(C4Delivery::packet(
            player_id,
            MatchWaitingDlg680::OPCODE,
            MatchWaitingDlg680::Closed.encode()?,
        ));
        out.push(C4Delivery::packet(
            player_id,
            MatchCancelOrPenalty715::OPCODE,
            MatchCancelOrPenalty715::silent_reset().encode()?,
        ));
        out.push(C4Delivery::packet(
            player_id,
            MatchQueueFlag716::OPCODE,
            MatchQueueFlag716 { queue_flag: 0 }.encode()?,
        ));
        Ok(out)
    }

    pub fn accept(
        &mut self,
        player_id: i64,
        match_id: u64,
        quick_join_room: Option<((u16, u32), Vec<u8>)>,
    ) -> io::Result<Vec<C4Delivery>> {
        let Some(m) = self.active_matches.get_mut(&match_id) else {
            // Gracefully close stale `Dig_Matching` if match expired.
            return Ok(vec![
                C4Delivery::packet(
                    player_id,
                    MatchWaitingDlg680::OPCODE,
                    MatchWaitingDlg680::Closed.encode()?,
                ),
                C4Delivery::packet(
                    player_id,
                    MatchCancelOrPenalty715::OPCODE,
                    MatchCancelOrPenalty715::silent_reset().encode()?,
                ),
            ]);
        };
        if !m.humans.iter().any(|(a, _)| a.player_id == player_id) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "player not part of match_id",
            ));
        }
        m.accepted_players.insert(player_id);
        if m.accepted_players.len() < m.humans.len() || m.launched {
            return Ok(Vec::new());
        }

        m.launched = true;
        let hosted_tuple = match &m.opponent {
            MatchOpponent::Bots { outcome, .. } => outcome.hosted_room,
            MatchOpponent::Human => None,
        };
        let room_target = match (hosted_tuple, quick_join_room) {
            (Some(tuple), Some((_, listing91))) => Some((tuple, Some(listing91))),
            (Some(tuple), None) => Some((tuple, None)),
            (None, Some((tuple, listing91))) => Some((tuple, Some(listing91))),
            (None, None) => None,
        };

        let mut out = Vec::with_capacity(m.humans.len() * 5);
        for (human, _) in &m.humans {
            out.push(C4Delivery::packet(
                human.player_id,
                MatchWaitingDlg680::OPCODE,
                MatchWaitingDlg680::Closed.encode()?,
            ));
            out.push(C4Delivery::packet(
                human.player_id,
                MatchQueueFlag716::OPCODE,
                MatchQueueFlag716 { queue_flag: 0 }.encode()?,
            ));
            out.push(C4Delivery::packet(
                human.player_id,
                MatchSessionBind685::OPCODE,
                MatchSessionBind685 {
                    is_match_room: true,
                    match_state: 3,
                    match_id,
                }
                .encode()?,
            ));
            if let Some(((session, room_id), ref listing_opt)) = room_target
                && session > 0
                && room_id > 0
                && let Ok(target519) = quick_join_target519(session, room_id)
            {
                if let Some(listing91) = listing_opt {
                    out.push(C4Delivery::packet(human.player_id, 91, listing91.clone()));
                }
                out.push(C4Delivery::packet(human.player_id, 519, target519));
            }
        }
        Ok(out)
    }
}
