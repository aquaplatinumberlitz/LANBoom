//! 8-Slot Single-Elimination Tournament Bracket (`GIẢI ĐẤU` — `Tứ kết -> Bán kết -> Chung kết`,
//! `CSpecialTournamentMatchTableElim @ 0x00C38140` opened by `C->S 695` -> `S->C 527, 706, 707`).
//!
//! Strictly respects `MatchBotFiller::can_fill_bots`:
//! - When `true` (`BotMode == Full` and `/bot match on`): seeds remaining slots of the 8-player
//!   bracket with named AI contenders, simulates purely Bot-vs-Bot branches off-screen, and
//!   scales round opponent difficulty (`Quarterfinal -> Normal`, `Semifinal -> Hard`, `Final -> Pro`).
//! - When `false` (`BotMode != Full` or `/bot match off`): creates/joins a purely human bracket
//!   that waits for real human registrants and never seeds AI bots.

#![deny(unsafe_code)]

use crate::f5_choco_router::C4Delivery;
use kr_wire::kr00967::{
    lucci135,
    matching_tournament::{
        TournamentChampions707, TournamentElimEntry527, TournamentElimReq695,
        TournamentMatchTable527, TournamentSchedule706, TournamentUserSimpleProfile,
    },
    text949x,
};
use serde::{Deserialize, Serialize};
use std::io;

use super::{
    BotDifficulty, BotFillRequest, LADDER_MAP_GROUP, MatchActor, MatchBotFiller, QueueKind,
    store::{RankedTournamentStore, StoredTournamentRecord, grade_for_elo},
};

const TOURNAMENT_BOT_SEEDS: [(&str, u8, u16, u32); 8] = [
    ("Bot_Dao", 1, 25, 1180),
    ("Bot_Bazzi", 2, 22, 1150),
    ("Bot_Marid", 3, 30, 1280),
    ("Bot_Kephi", 4, 28, 1240),
    ("Bot_Ethi", 5, 35, 1380),
    ("Bot_Mos", 6, 33, 1340),
    ("Bot_Uni", 7, 40, 1520),
    ("Bot_Dizni", 8, 45, 1600),
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct BracketContender {
    pub seed_slot: u32,
    pub player_id: Option<i64>,
    pub account_id: Option<i64>,
    pub display_name: String,
    pub char_id: u8,
    pub level: u16,
    pub elo: u32,
    pub wins: u32,
    pub round_wins: u32,
    pub eliminated: bool,
    pub is_bot: bool,
}

#[derive(Clone, Debug)]
pub struct EliminationBracket {
    pub tournament_id: u16,
    /// `0` = Quarterfinal (`Tứ kết`), `1` = Semifinal (`Bán kết`),
    /// `2` = Final (`Chung kết`), `3` = Completed (`Champion`).
    pub round_stage: u8,
    /// `0` = Seeding/Waiting for 8 humans, `1` = In Progress, `2` = Finished.
    pub state: u8,
    pub human_only: bool,
    pub contenders: Vec<BracketContender>,
    pub champion_name: Option<String>,
    pub rewarded: bool,
}

impl EliminationBracket {
    pub fn current_round_difficulty(&self) -> BotDifficulty {
        BotDifficulty::for_tournament_round(self.round_stage)
    }

    pub fn find_active_opponent_for(&self, player_id: i64) -> Option<&BracketContender> {
        if self.state != 1 || self.round_stage >= 3 || self.contenders.len() < 2 {
            return None;
        }
        // Active survivors in seed order pair `(0,1), (2,3), ...` in each round!
        let survivors: Vec<&BracketContender> =
            self.contenders.iter().filter(|c| !c.eliminated).collect();
        for pair in survivors.chunks(2) {
            if pair.len() == 2 {
                if pair[0].player_id == Some(player_id) {
                    return Some(pair[1]);
                }
                if pair[1].player_id == Some(player_id) {
                    return Some(pair[0]);
                }
            }
        }
        None
    }

    fn to_stored(&self) -> io::Result<StoredTournamentRecord> {
        let slots_json = serde_json::to_string(&self.contenders)
            .map_err(|e| io::Error::other(format!("serialize bracket: {e}")))?;
        Ok(StoredTournamentRecord {
            tournament_id: self.tournament_id,
            round_stage: self.round_stage,
            state: self.state,
            human_only: self.human_only,
            slots_json,
            champion_name: self.champion_name.clone(),
            rewarded: self.rewarded,
        })
    }

    pub(crate) fn from_stored_record(rec: StoredTournamentRecord) -> io::Result<Self> {
        Self::from_stored(rec)
    }

    fn from_stored(rec: StoredTournamentRecord) -> io::Result<Self> {
        let contenders: Vec<BracketContender> = serde_json::from_str(&rec.slots_json)
            .map_err(|e| io::Error::other(format!("deserialize bracket: {e}")))?;
        Ok(Self {
            tournament_id: rec.tournament_id,
            round_stage: rec.round_stage,
            state: rec.state,
            human_only: rec.human_only,
            contenders,
            champion_name: rec.champion_name,
            rewarded: rec.rewarded,
        })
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

#[derive(Default)]
pub struct TournamentManager {
    next_tournament_id: u16,
}

impl TournamentManager {
    pub fn new() -> Self {
        Self {
            next_tournament_id: 1,
        }
    }

    fn allocate_id(&mut self, store: &RankedTournamentStore) -> io::Result<u16> {
        let latest = store
            .latest_active_tournament()?
            .map(|r| r.tournament_id)
            .unwrap_or(0);
        let next = latest
            .max(self.next_tournament_id.saturating_sub(1))
            .saturating_add(1);
        self.next_tournament_id = next.saturating_add(1);
        Ok(next.max(1))
    }

    /// Opens or joins an 8-player single-elimination tournament (`C->S 695`) and
    /// returns `S->C 706`, `S->C 527` (`CSpecialTournamentMatchTableElim`), and
    /// `S->C 707` (when recent champions exist).
    pub fn open_or_register_695(
        &mut self,
        store: &mut RankedTournamentStore,
        bot_filler: &dyn MatchBotFiller,
        actor: &MatchActor,
        req: TournamentElimReq695,
        now_utc: i64,
    ) -> io::Result<(EliminationBracket, Vec<C4Delivery>)> {
        let profile = store.ensure_player(
            actor.player_id,
            actor.account_id,
            &actor.display_name,
            actor.level,
            now_utc,
        )?;
        let can_fill_bots = bot_filler.can_fill_bots(actor.account_id, &actor.display_name);

        let existing = if req.tournament_id != TournamentElimReq695::GLOBAL_OPEN_ID {
            store
                .load_tournament(req.tournament_id)?
                .map(EliminationBracket::from_stored)
                .transpose()?
        } else {
            store
                .latest_active_tournament()?
                .map(EliminationBracket::from_stored)
                .transpose()?
                .filter(|b| {
                    // Reuse an active bracket if the player is already in it, OR if it is
                    // a compatible human-only waiting bracket with open slots.
                    b.contenders
                        .iter()
                        .any(|c| c.player_id == Some(actor.player_id))
                        || (b.state == 0
                            && b.human_only == !can_fill_bots
                            && b.contenders.len() < 8)
                })
        };

        let mut bracket = match existing {
            Some(mut b) => {
                let already_in = b
                    .contenders
                    .iter()
                    .any(|c| c.player_id == Some(actor.player_id));
                if !already_in && b.state == 0 && b.contenders.len() < 8 {
                    let slot = b.contenders.len() as u32;
                    b.contenders.push(BracketContender {
                        seed_slot: slot,
                        player_id: Some(actor.player_id),
                        account_id: Some(actor.account_id),
                        display_name: actor.display_name.clone(),
                        char_id: 0,
                        level: profile.level,
                        elo: profile.elo,
                        wins: profile.wins,
                        round_wins: 0,
                        eliminated: false,
                        is_bot: false,
                    });
                    if b.contenders.len() == 8 {
                        b.state = 1;
                    }
                    store.save_tournament(&b.to_stored()?, now_utc)?;
                }
                b
            }
            None => {
                let tournament_id = self.allocate_id(store)?;
                let mut contenders = Vec::with_capacity(8);
                contenders.push(BracketContender {
                    seed_slot: 0,
                    player_id: Some(actor.player_id),
                    account_id: Some(actor.account_id),
                    display_name: actor.display_name.clone(),
                    char_id: 0,
                    level: profile.level,
                    elo: profile.elo,
                    wins: profile.wins,
                    round_wins: 0,
                    eliminated: false,
                    is_bot: false,
                });

                let state = if can_fill_bots {
                    for slot in 1..8u32 {
                        let (bot_name, char_id, lv, bot_elo) =
                            TOURNAMENT_BOT_SEEDS[(slot as usize) % TOURNAMENT_BOT_SEEDS.len()];
                        contenders.push(BracketContender {
                            seed_slot: slot,
                            player_id: None,
                            account_id: None,
                            display_name: bot_name.to_string(),
                            char_id,
                            level: lv,
                            elo: bot_elo,
                            wins: u32::from(lv) / 2,
                            round_wins: 0,
                            eliminated: false,
                            is_bot: true,
                        });
                    }
                    1
                } else {
                    0
                };

                let b = EliminationBracket {
                    tournament_id,
                    round_stage: 0,
                    state,
                    human_only: !can_fill_bots,
                    contenders,
                    champion_name: None,
                    rewarded: false,
                };
                store.save_tournament(&b.to_stored()?, now_utc)?;
                b
            }
        };

        // Refresh human stats in bracket snapshot before encoding `S->C 527`.
        for c in &mut bracket.contenders {
            if c.player_id == Some(actor.player_id) {
                c.elo = profile.elo;
                c.wins = profile.wins;
                c.level = profile.level;
            }
        }

        // If bracket is active and player faces a bot in the current round, notify `bot_filler`!
        let mut hosted_room = None;
        if bracket.state == 1
            && can_fill_bots
            && let Some(opp) = bracket.find_active_opponent_for(actor.player_id)
            && opp.is_bot
        {
            let difficulty = bracket.current_round_difficulty();
            let (map_name, map_id) =
                LADDER_MAP_GROUP[(bracket.round_stage as usize) % LADDER_MAP_GROUP.len()];
            let fill_req = BotFillRequest {
                queue_kind: QueueKind::TournamentElim695,
                match_id: u64::from(bracket.tournament_id) * 10 + u64::from(bracket.round_stage),
                human_account_id: actor.account_id,
                human_player_id: actor.player_id,
                human_name: actor.display_name.clone(),
                human_elo: profile.elo,
                bot_count: 1,
                difficulty,
                map_name: map_name.to_string(),
                map_id,
                suggested_bot_names: vec![opp.display_name.clone()],
            };
            hosted_room = bot_filler
                .spawn_bots_for_match(&fill_req)
                .ok()
                .and_then(|o| o.hosted_room);
        }

        let mut packets = self.encode_bracket_packets(store, actor.player_id, &bracket, now_utc)?;
        // Opening the active bracket (`0xFFFF`) is also a live tournament
        // entry.  Once the bracket is seeded, the client must receive the
        // room target for its current bot opponent; waiting for a second
        // explicit `695` request leaves it stuck on the bracket screen.
        if let Some((session, room_id)) = hosted_room
            && session > 0
            && room_id > 0
            && let Ok(target519) = kr_wire::kr00967::quick_join_target519(session, room_id)
        {
            packets.push(C4Delivery::packet(actor.player_id, 519, target519));
        }
        Ok((bracket, packets))
    }

    /// Advances an active tournament round after `winner_player_id` wins their match:
    /// - Eliminates the defeated opponent in the winner's pairing.
    /// - Deterministically simulates purely Bot-vs-Bot pairings in the same round.
    /// - Advances `round_stage` (`0 -> 1 -> 2 -> 3`).
    /// - On Final victory (`2 -> 3`), awards `tournament_cups += 1` + Champion Lucci idempotently,
    ///   and emits `S->C 527`, `S->C 707`, and `S->C 135`.
    pub fn advance_round_for_winner(
        &mut self,
        store: &mut RankedTournamentStore,
        bot_filler: &dyn MatchBotFiller,
        tournament_id: u16,
        winner_player_id: i64,
        now_utc: i64,
    ) -> io::Result<(EliminationBracket, Vec<C4Delivery>)> {
        let stored = store
            .load_tournament(tournament_id)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "tournament not found"))?;
        let mut bracket = EliminationBracket::from_stored(stored)?;
        if bracket.state != 1 || bracket.round_stage >= 3 {
            let packets =
                self.encode_bracket_packets(store, winner_player_id, &bracket, now_utc)?;
            return Ok((bracket, packets));
        }

        let survivor_indices: Vec<usize> = bracket
            .contenders
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.eliminated)
            .map(|(idx, _)| idx)
            .collect();

        let mut found_winner = false;
        for pair in survivor_indices.chunks(2) {
            if pair.len() < 2 {
                continue;
            }
            let (a, b) = (pair[0], pair[1]);
            if bracket.contenders[a].player_id == Some(winner_player_id) {
                bracket.contenders[a].round_wins += 1;
                bracket.contenders[b].eliminated = true;
                found_winner = true;
            } else if bracket.contenders[b].player_id == Some(winner_player_id) {
                bracket.contenders[b].round_wins += 1;
                bracket.contenders[a].eliminated = true;
                found_winner = true;
            } else if bracket.contenders[a].is_bot && bracket.contenders[b].is_bot {
                // Deterministically advance higher-ELO bot (tie-breaker: lower seed + tournament_id parity).
                let a_wins = if bracket.contenders[a].elo != bracket.contenders[b].elo {
                    bracket.contenders[a].elo > bracket.contenders[b].elo
                } else {
                    (u32::from(tournament_id) + bracket.contenders[a].seed_slot) % 2 == 0
                };
                if a_wins {
                    bracket.contenders[a].round_wins += 1;
                    bracket.contenders[b].eliminated = true;
                } else {
                    bracket.contenders[b].round_wins += 1;
                    bracket.contenders[a].eliminated = true;
                }
            }
        }

        if !found_winner {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "winner_player_id is not an active contender in this round",
            ));
        }

        let remaining: Vec<usize> = bracket
            .contenders
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.eliminated)
            .map(|(idx, _)| idx)
            .collect();

        let mut wallet_lucci = None;
        if remaining.len() <= 1 || bracket.round_stage >= 2 {
            bracket.round_stage = 3;
            bracket.state = 2;
            if let Some(&champ_idx) = remaining.first() {
                let champ_name = bracket.contenders[champ_idx].display_name.clone();
                let champ_pid = bracket.contenders[champ_idx].player_id;
                bracket.champion_name = Some(champ_name.clone());
                store.save_tournament(&bracket.to_stored()?, now_utc)?;
                wallet_lucci = store.award_tournament_champion(
                    tournament_id,
                    champ_pid,
                    &champ_name,
                    now_utc,
                )?;
                bracket.rewarded = true;
            } else {
                store.save_tournament(&bracket.to_stored()?, now_utc)?;
            }
        } else {
            bracket.round_stage = bracket.round_stage.saturating_add(1);
            store.save_tournament(&bracket.to_stored()?, now_utc)?;

            // Spawn the next round's scaled AI bot opponent (`Semifinal -> Hard`, `Final -> Pro`)!
            if let Some(winner_c) = bracket
                .contenders
                .iter()
                .find(|c| c.player_id == Some(winner_player_id))
                .cloned()
                && let Some(aid) = winner_c.account_id
                && bot_filler.can_fill_bots(aid, &winner_c.display_name)
                && let Some(next_opp) = bracket.find_active_opponent_for(winner_player_id)
                && next_opp.is_bot
            {
                let difficulty = bracket.current_round_difficulty();
                let (map_name, map_id) =
                    LADDER_MAP_GROUP[(bracket.round_stage as usize) % LADDER_MAP_GROUP.len()];
                let fill_req = BotFillRequest {
                    queue_kind: QueueKind::TournamentElim695,
                    match_id: u64::from(bracket.tournament_id) * 10
                        + u64::from(bracket.round_stage),
                    human_account_id: aid,
                    human_player_id: winner_player_id,
                    human_name: winner_c.display_name,
                    human_elo: winner_c.elo,
                    bot_count: 1,
                    difficulty,
                    map_name: map_name.to_string(),
                    map_id,
                    suggested_bot_names: vec![next_opp.display_name.clone()],
                };
                let _ = bot_filler.spawn_bots_for_match(&fill_req);
            }
        }

        let mut packets =
            self.encode_bracket_packets(store, winner_player_id, &bracket, now_utc)?;
        if let Some(lucci) = wallet_lucci
            && let Ok(body135) = lucci135(0, lucci)
        {
            packets.push(C4Delivery::packet(winner_player_id, 135, body135));
        }
        Ok((bracket, packets))
    }

    /// Records a human loss in an active tournament elimination round.
    ///
    /// Tournament bot rooms are hosted outside the ordinary matchmaking queue,
    /// so the generic settlement path must explicitly retire the human from the
    /// bracket.  Bot-only pairings are advanced deterministically and the
    /// updated bracket is returned to the losing client; no champion reward is
    /// granted on this path.
    pub fn record_loss_for_player(
        &mut self,
        store: &mut RankedTournamentStore,
        tournament_id: u16,
        player_id: i64,
        now_utc: i64,
    ) -> io::Result<(EliminationBracket, Vec<C4Delivery>)> {
        let stored = store
            .load_tournament(tournament_id)?
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "tournament not found"))?;
        let mut bracket = EliminationBracket::from_stored(stored)?;
        if bracket.state != 1 || bracket.round_stage >= 3 {
            let packets = self.encode_bracket_packets(store, player_id, &bracket, now_utc)?;
            return Ok((bracket, packets));
        }

        let Some(human) = bracket
            .contenders
            .iter_mut()
            .find(|c| c.player_id == Some(player_id) && !c.eliminated)
        else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "player is not an active tournament contender",
            ));
        };
        human.eliminated = true;

        let survivor_indices: Vec<usize> = bracket
            .contenders
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.eliminated)
            .map(|(idx, _)| idx)
            .collect();
        for pair in survivor_indices.chunks(2) {
            if pair.len() < 2
                || !bracket.contenders[pair[0]].is_bot
                || !bracket.contenders[pair[1]].is_bot
            {
                continue;
            }
            let (a, b) = (pair[0], pair[1]);
            let a_wins = if bracket.contenders[a].elo != bracket.contenders[b].elo {
                bracket.contenders[a].elo > bracket.contenders[b].elo
            } else {
                (u32::from(tournament_id) + bracket.contenders[a].seed_slot) % 2 == 0
            };
            let (winner, loser) = if a_wins { (a, b) } else { (b, a) };
            bracket.contenders[winner].round_wins += 1;
            bracket.contenders[loser].eliminated = true;
        }

        let remaining: Vec<_> = bracket
            .contenders
            .iter()
            .filter(|c| !c.eliminated)
            .collect();
        if remaining.len() <= 1 || bracket.round_stage >= 2 {
            bracket.round_stage = 3;
            bracket.state = 2;
            bracket.champion_name = remaining.first().map(|c| c.display_name.clone());
        } else {
            bracket.round_stage = bracket.round_stage.saturating_add(1);
        }
        store.save_tournament(&bracket.to_stored()?, now_utc)?;
        let packets = self.encode_bracket_packets(store, player_id, &bracket, now_utc)?;
        Ok((bracket, packets))
    }

    pub fn encode_bracket_packets(
        &self,
        store: &RankedTournamentStore,
        recipient_player_id: i64,
        bracket: &EliminationBracket,
        now_utc: i64,
    ) -> io::Result<Vec<C4Delivery>> {
        let start_unix = u64::try_from(now_utc.max(1_700_000_000)).unwrap_or(1_700_000_000);
        let sched706 = TournamentSchedule706 {
            start_unix: start_unix.saturating_sub(600),
            end_unix: start_unix.saturating_add(86_400),
            state_flag: bracket.state.max(1),
        };
        let entries: Vec<TournamentElimEntry527> = bracket
            .contenders
            .iter()
            .map(|c| {
                let grade = grade_for_elo(c.elo);
                TournamentElimEntry527 {
                    profile: TournamentUserSimpleProfile::simple(
                        wire_name(&c.display_name),
                        c.level,
                        c.elo,
                        grade,
                        c.wins + c.round_wins,
                    ),
                    seed_slot: c.seed_slot,
                    match_state_or_wins: c.round_wins,
                }
            })
            .collect();
        let table527 = TournamentMatchTable527 {
            table_type: TournamentMatchTable527::TABLE_TYPE_ELIM,
            round_stage: bracket.round_stage,
            tournament_state: bracket.state,
            tournament_id: bracket.tournament_id,
            entries,
        };

        let mut out = vec![
            C4Delivery::packet(
                recipient_player_id,
                TournamentSchedule706::OPCODE,
                sched706.encode()?,
            ),
            C4Delivery::packet(
                recipient_player_id,
                TournamentMatchTable527::OPCODE,
                table527.encode()?,
            ),
        ];

        let mut champs = store.recent_champions(5)?;
        if let Some(ref c) = bracket.champion_name
            && !champs.contains(c)
        {
            champs.insert(0, c.clone());
        }
        if !champs.is_empty() {
            out.push(C4Delivery::packet(
                recipient_player_id,
                TournamentChampions707::OPCODE,
                TournamentChampions707 {
                    champion_names: champs.iter().map(|n| wire_name(n)).collect(),
                }
                .encode()?,
            ));
        }

        Ok(out)
    }
}
