//! Detail view, season schedule, tier reward claim, and live leaderboard
//! reply builders for `C->S 736`, `671 sub=4`, `672 sub=4/6`, `673`, and `675`.

#![deny(unsafe_code)]

use crate::f5_choco_router::C4Delivery;
use kr_wire::kr00967::{
    lucci135,
    matching_tournament::{
        AutoMatchModeToggle736, CaJjangAvailable696, CaJjangBannerRow, CaJjangClaimable702,
        CaJjangHistoryRow, CaJjangPlayerDetailStream694, CaJjangPlayerGrade678,
        CaJjangRankReply693, CaJjangRankReq673, CaJjangRewardAck700, CaJjangRewardBtnState698,
        CaJjangRewardClaim697, CaJjangSchedule695, CaJjangSeasonConfig690, CaJjangStatus701,
        MatchFlag747, MatchModeAvailability679, MatchModeDescRow, MatchNormalConfig687,
        MatchReadyFlag684, MatchRestrictedItems676, MatchSystemTime16, MatchTimestamp16,
        MatchTopRankers677, RankLeaderboardRow, WeeklyLadderAvailable728, WeeklyLadderDetail726,
        WeeklyLadderInfo722, WeeklyLadderRank725, WeeklyLadderRankReq675, WeeklyLadderRecordStats,
        WeeklyLadderSchedule727,
    },
    text949x,
};
use std::io;

use super::{
    LADDER_MAP_GROUP, MatchActor,
    store::{
        CAJJANG_GRADES, PlayerRankedProfile, RankedTournamentStore, TierClaimResult,
        tier_title_for_grade,
    },
};

const SEASON_ID: u32 = 1;
const LUCCI_REWARD_SYS_ITEM_ID: u32 = 151_350;

fn encode_wire_name(name: &str) -> Vec<u8> {
    text949x::encode_name(name).unwrap_or_else(|_| {
        name.bytes()
            .filter(|&b| b != 0 && b >= 0x20)
            .take(24)
            .collect()
    })
}

fn season_window() -> (MatchSystemTime16, MatchSystemTime16) {
    (
        MatchSystemTime16::ymd_hms(2025, 1, 1, 0, 0, 0),
        MatchSystemTime16::ymd_hms(2030, 12, 31, 23, 59, 59),
    )
}

fn object_delivery(player_id: i64, opcode: u32, subtype: u32, body: Vec<u8>) -> C4Delivery {
    C4Delivery {
        object_subtype: Some(subtype),
        ..C4Delivery::packet(player_id, opcode, body)
    }
}

/// `C->S 736` (`CAutoMatchingWnd` open bootstrap): enables Normal, CA Jjang,
/// Weekly Ladder, and Event matching tabs cleanly without error popups.
pub fn build_bootstrap_736_replies(player_id: i64) -> io::Result<Vec<C4Delivery>> {
    let mut out = Vec::with_capacity(7);
    for mode_idx in 0..4u8 {
        out.push(C4Delivery::packet(
            player_id,
            AutoMatchModeToggle736::OPCODE,
            AutoMatchModeToggle736 {
                mode_idx,
                enabled: true,
            }
            .encode()?,
        ));
    }
    out.push(C4Delivery::packet(
        player_id,
        MatchModeAvailability679::OPCODE,
        MatchModeAvailability679 {
            flags: [1, 1, 1, 1],
        }
        .encode()?,
    ));
    out.push(C4Delivery::packet(
        player_id,
        MatchReadyFlag684::OPCODE,
        MatchReadyFlag684.encode(),
    ));
    out.push(C4Delivery::packet(
        player_id,
        MatchFlag747::OPCODE,
        MatchFlag747 { enabled: true }.encode()?,
    ));
    Ok(out)
}

/// `C->S 671 sub=4` (`CMatchNormalDetailView` open).
pub fn build_normal_detail_671_replies(player_id: i64) -> io::Result<Vec<C4Delivery>> {
    let cfg = MatchNormalConfig687 {
        modes: vec![
            MatchModeDescRow {
                words: [1, 0, 1, 1, 999, 1, 2, 1],
                label: b"1v1 Quick Match".to_vec(),
                tail_word: 0,
            },
            MatchModeDescRow {
                words: [1, 1, 2, 1, 999, 1, 4, 1],
                label: b"2v2 Team Match".to_vec(),
                tail_word: 0,
            },
        ],
    };
    Ok(vec![
        C4Delivery::packet(player_id, MatchNormalConfig687::OPCODE, cfg.encode()?),
        C4Delivery::packet(
            player_id,
            MatchRestrictedItems676::OPCODE,
            MatchRestrictedItems676::default().encode()?,
        ),
        C4Delivery::packet(
            player_id,
            MatchModeAvailability679::OPCODE,
            MatchModeAvailability679 {
                flags: [1, 1, 1, 1],
            }
            .encode()?,
        ),
        C4Delivery::packet(
            player_id,
            MatchReadyFlag684::OPCODE,
            MatchReadyFlag684.encode(),
        ),
    ])
}

/// `C->S 672 sub=4` (`CMatchCAJJangDetailView` open).
pub fn build_cajjang_detail_672_replies(
    store: &mut RankedTournamentStore,
    actor: &MatchActor,
    now_utc: i64,
) -> io::Result<Vec<C4Delivery>> {
    let profile = store.ensure_player(
        actor.player_id,
        actor.account_id,
        &actor.display_name,
        actor.level,
        now_utc,
    )?;
    let (start, end) = season_window();
    let cfg690 = CaJjangSeasonConfig690 {
        season_id: SEASON_ID,
        modes: vec![MatchModeDescRow {
            words: [2, 0, 1, 1, 999, 1, 2, 1],
            label: b"CA Jjang 1v1".to_vec(),
            tail_word: 0,
        }],
        grade_thresholds: CAJJANG_GRADES
            .iter()
            .map(|&(g, min_elo, max_elo, _, _)| [u32::from(g), min_elo, max_elo])
            .collect(),
        tier_rewards: CAJJANG_GRADES
            .iter()
            .map(|&(g, _, _, lucci, _)| [u32::from(g), LUCCI_REWARD_SYS_ITEM_ID, lucci])
            .collect(),
        season_banners: vec![CaJjangBannerRow {
            words: [SEASON_ID, 1, 0, 0],
            title: b"CA Jjang Season 1".to_vec(),
            desc: b"1v1 ELO Ranked Ladder".to_vec(),
        }],
    };
    let schedule695 = CaJjangSchedule695 {
        open: false,
        start,
        end,
        active: true,
    };
    let status701 = CaJjangStatus701 {
        active: true,
        playable: true,
        rating_or_tier: profile.elo,
        claimed_ids: profile.claimed_tier_ids(),
        extra_flag: true,
    };
    let claimable702 = CaJjangClaimable702 {
        claimable_ids: profile.claimable_tier_ids(),
    };
    let grade678 = CaJjangPlayerGrade678 {
        slot_idx: 0,
        grade: profile.ca_jjang_grade,
        elo_rating: profile.elo,
        wins_or_points: profile.wins,
        tier_title: tier_title_for_grade(profile.ca_jjang_grade).to_vec(),
        season_desc: b"Season 1".to_vec(),
        // Keep `false` on detail query so `0x008C8950` modal + `C->S 567/751` do not pop unprompted.
        show_promo_modal: false,
    };

    Ok(vec![
        C4Delivery::packet(
            actor.player_id,
            CaJjangSeasonConfig690::OPCODE,
            cfg690.encode()?,
        ),
        C4Delivery::packet(
            actor.player_id,
            CaJjangSchedule695::OPCODE,
            schedule695.encode()?,
        ),
        C4Delivery::packet(
            actor.player_id,
            CaJjangAvailable696::OPCODE,
            CaJjangAvailable696 { available: true }.encode()?,
        ),
        C4Delivery::packet(
            actor.player_id,
            CaJjangStatus701::OPCODE,
            status701.encode()?,
        ),
        C4Delivery::packet(
            actor.player_id,
            CaJjangClaimable702::OPCODE,
            claimable702.encode()?,
        ),
        C4Delivery::packet(
            actor.player_id,
            CaJjangPlayerGrade678::OPCODE,
            grade678.encode()?,
        ),
        C4Delivery::packet(
            actor.player_id,
            MatchRestrictedItems676::OPCODE,
            MatchRestrictedItems676::default().encode()?,
        ),
    ])
}

/// `C->S 672 sub=6` (`CMatchCAJJangDetailView` claim tier reward).
pub fn handle_cajjang_claim_672(
    store: &mut RankedTournamentStore,
    actor: &MatchActor,
    reward_index: u32,
    now_utc: i64,
) -> io::Result<Vec<C4Delivery>> {
    let _ = store.ensure_player(
        actor.player_id,
        actor.account_id,
        &actor.display_name,
        actor.level,
        now_utc,
    )?;
    let outcome = store.claim_tier_reward(actor.player_id, reward_index, now_utc)?;
    let profile = store
        .get_player(actor.player_id)?
        .ok_or_else(|| io::Error::other("missing ranked profile"))?;

    let mut out = Vec::with_capacity(6);
    match outcome {
        TierClaimResult::Claimed {
            tier_id,
            wallet_lucci,
            ..
        } => {
            out.push(C4Delivery::packet(
                actor.player_id,
                CaJjangRewardClaim697::OPCODE,
                CaJjangRewardClaim697 {
                    ok: true,
                    reward_id: tier_id,
                }
                .encode()?,
            ));
            out.push(C4Delivery::packet(
                actor.player_id,
                CaJjangRewardBtnState698::OPCODE,
                CaJjangRewardBtnState698 {
                    reward_index,
                    enabled: false,
                }
                .encode()?,
            ));
            out.push(C4Delivery::packet(
                actor.player_id,
                CaJjangRewardAck700::OPCODE,
                CaJjangRewardAck700 {
                    reset: false,
                    reward_id: tier_id,
                    extra_flag: true,
                }
                .encode()?,
            ));
            if let Some(lucci) = wallet_lucci
                && let Ok(body135) = lucci135(0, lucci)
            {
                out.push(C4Delivery::packet(actor.player_id, 135, body135));
            }
        }
        TierClaimResult::InvalidOrAlreadyClaimed => {
            out.push(C4Delivery::packet(
                actor.player_id,
                CaJjangRewardClaim697::OPCODE,
                CaJjangRewardClaim697 {
                    ok: false,
                    reward_id: reward_index,
                }
                .encode()?,
            ));
        }
    }

    out.push(C4Delivery::packet(
        actor.player_id,
        CaJjangStatus701::OPCODE,
        CaJjangStatus701 {
            active: true,
            playable: true,
            rating_or_tier: profile.elo,
            claimed_ids: profile.claimed_tier_ids(),
            extra_flag: true,
        }
        .encode()?,
    ));
    out.push(C4Delivery::packet(
        actor.player_id,
        CaJjangClaimable702::OPCODE,
        CaJjangClaimable702 {
            claimable_ids: profile.claimable_tier_ids(),
        }
        .encode()?,
    ));
    Ok(out)
}

fn build_detail_stream_694(
    store: &RankedTournamentStore,
    profile: &PlayerRankedProfile,
    rank: u32,
) -> io::Result<CaJjangPlayerDetailStream694> {
    let hist = store.recent_history(profile.player_id, 20)?;
    let streak_pos = u32::try_from(profile.streak.max(0)).unwrap_or(0);
    Ok(CaJjangPlayerDetailStream694 {
        header_words: [
            rank,
            profile.elo,
            profile.wins,
            profile.losses,
            profile.draws,
            streak_pos,
            profile.best_elo,
        ],
        grade_u16: u16::from(profile.ca_jjang_grade),
        tier_u8: profile.ca_jjang_grade,
        updated_at: MatchTimestamp16::ymd_hms(2026, 12, 7, 12, 0, 0),
        tail_words: [SEASON_ID, profile.tournament_cups, 0],
        history: hist
            .into_iter()
            .map(|h| CaJjangHistoryRow {
                opponent_name: encode_wire_name(&h.opponent_name),
                outcome: h.outcome,
                delta_elo: h.delta_elo,
            })
            .collect(),
    })
}

/// `C->S 673` (`CCAJJangRankDlg` leaderboard & player search).
pub fn handle_cajjang_rank_673(
    store: &mut RankedTournamentStore,
    actor: &MatchActor,
    req: &CaJjangRankReq673,
    now_utc: i64,
) -> io::Result<Vec<C4Delivery>> {
    let _ = store.sync_known_accounts();
    let me = store.ensure_player(
        actor.player_id,
        actor.account_id,
        &actor.display_name,
        actor.level,
        now_utc,
    )?;
    let (start, end) = season_window();
    let total = store.total_players()?.max(1);
    let my_rank = store.cajjang_rank_of(actor.player_id)?;

    let mut out = vec![
        C4Delivery::packet(
            actor.player_id,
            CaJjangSchedule695::OPCODE,
            CaJjangSchedule695 {
                open: false,
                start,
                end,
                active: true,
            }
            .encode()?,
        ),
        C4Delivery::packet(
            actor.player_id,
            CaJjangAvailable696::OPCODE,
            CaJjangAvailable696 { available: true }.encode()?,
        ),
        C4Delivery::packet(
            actor.player_id,
            CaJjangRankReply693::OPCODE,
            CaJjangRankReply693::Summary1101 {
                season_no: SEASON_ID,
                total_players: total,
                my_rank,
            }
            .encode()?,
        ),
    ];

    match req {
        CaJjangRankReq673::ListPage { page_or_tab } => {
            let page = (*page_or_tab).min(50);
            let page_rows = store.top_cajjang_page(page, 20)?;
            let top_names: Vec<Vec<u8>> = page_rows
                .iter()
                .take(5)
                .map(|(_, p)| encode_wire_name(&p.display_name))
                .collect();
            let rows: Vec<RankLeaderboardRow> = page_rows
                .into_iter()
                .map(|(rank, p)| RankLeaderboardRow {
                    name: encode_wire_name(&p.display_name),
                    rank,
                    rating_or_score: p.elo,
                    wins: p.wins,
                })
                .collect();
            out.push(C4Delivery::packet(
                actor.player_id,
                CaJjangRankReply693::OPCODE,
                CaJjangRankReply693::Leaderboard1103 { total, page, rows }.encode()?,
            ));
            let detail = build_detail_stream_694(store, &me, my_rank)?;
            out.push(C4Delivery::packet(
                actor.player_id,
                CaJjangRankReply693::OPCODE,
                CaJjangRankReply693::PlayerDetail1102 {
                    slot_or_idx: 0,
                    detail,
                }
                .encode()?,
            ));
            out.push(C4Delivery::packet(
                actor.player_id,
                MatchTopRankers677::OPCODE,
                MatchTopRankers677 { names: top_names }.encode()?,
            ));
        }
        CaJjangRankReq673::SearchPlayer { target_name, .. } => {
            let query = String::from_utf8_lossy(target_name).trim().to_string();
            let target = store.find_player_by_name(&query)?.unwrap_or(me);
            let target_rank = store.cajjang_rank_of(target.player_id)?;
            let detail = build_detail_stream_694(store, &target, target_rank)?;
            out.push(C4Delivery::packet(
                actor.player_id,
                CaJjangPlayerDetailStream694::OPCODE,
                detail.clone().encode()?,
            ));
            out.push(C4Delivery::packet(
                actor.player_id,
                CaJjangRankReply693::OPCODE,
                CaJjangRankReply693::PlayerDetail1102 {
                    slot_or_idx: 0,
                    detail,
                }
                .encode()?,
            ));
        }
    }
    Ok(out)
}

fn build_weekly_stats(profile: &PlayerRankedProfile, rank: u32) -> WeeklyLadderRecordStats {
    let streak_pos = u32::try_from(profile.streak.max(0)).unwrap_or(0);
    WeeklyLadderRecordStats {
        words: [
            rank,
            profile.weekly_ladder_score,
            profile.weekly_wins,
            profile.weekly_losses,
            profile.draws,
            streak_pos,
        ],
        updated_at: MatchTimestamp16::ymd_hms(2026, 12, 7, 12, 0, 0),
        extra: profile.ca_jjang_grade.into(),
    }
}

/// `C->S 675` (`CWeeklyLadderRankDlg` — all replies use `OBJECT_PACKET_MODE = 200`).
pub fn handle_weekly_ladder_rank_675(
    store: &mut RankedTournamentStore,
    actor: &MatchActor,
    req: &WeeklyLadderRankReq675,
    now_utc: i64,
) -> io::Result<Vec<C4Delivery>> {
    let _ = store.sync_known_accounts();
    let me = store.ensure_player(
        actor.player_id,
        actor.account_id,
        &actor.display_name,
        actor.level,
        now_utc,
    )?;
    let (start, end) = season_window();
    let total = store.total_players()?.max(1);
    let my_rank = store.weekly_rank_of(actor.player_id)?;

    let info722 = WeeklyLadderInfo722 {
        start,
        end,
        title: b"Weekly Ladder Season 1".to_vec(),
        subtitle: b"Official 6-Map Competitive Pool".to_vec(),
        reward_desc: b"Top Ranker Lucci & Ladder Trophy".to_vec(),
        season_id: SEASON_ID,
        map_group_id: 1,
    };
    let sched727 = WeeklyLadderSchedule727 {
        open: true,
        next_open: start,
    };
    let avail728 = WeeklyLadderAvailable728 { available: true };
    let map_group = WeeklyLadderDetail726::MapGroup1108 {
        group_name: b"LadderMapGroup".to_vec(),
        map_ids: LADDER_MAP_GROUP.iter().map(|&(_, id)| id).collect(),
    };
    let status726 = WeeklyLadderDetail726::Status1107 { status: 1 };
    let summary725 = WeeklyLadderRank725::Summary1103 {
        season_no: SEASON_ID,
        total_players: total,
        my_rank,
    };
    let my_stats725 = WeeklyLadderRank725::MyStats1104(build_weekly_stats(&me, my_rank));

    let mut out = vec![
        object_delivery(
            actor.player_id,
            WeeklyLadderInfo722::OPCODE,
            WeeklyLadderInfo722::SUBTYPE,
            info722.encode()?,
        ),
        object_delivery(
            actor.player_id,
            WeeklyLadderSchedule727::OPCODE,
            WeeklyLadderSchedule727::SUBTYPE,
            sched727.encode()?,
        ),
        object_delivery(
            actor.player_id,
            WeeklyLadderAvailable728::OPCODE,
            WeeklyLadderAvailable728::SUBTYPE,
            avail728.encode()?,
        ),
        object_delivery(
            actor.player_id,
            WeeklyLadderDetail726::OPCODE,
            map_group.subtype(),
            map_group.encode()?,
        ),
        object_delivery(
            actor.player_id,
            WeeklyLadderDetail726::OPCODE,
            status726.subtype(),
            status726.encode()?,
        ),
        object_delivery(
            actor.player_id,
            WeeklyLadderRank725::OPCODE,
            summary725.subtype(),
            summary725.encode()?,
        ),
        object_delivery(
            actor.player_id,
            WeeklyLadderRank725::OPCODE,
            my_stats725.subtype(),
            my_stats725.encode()?,
        ),
    ];

    match req {
        WeeklyLadderRankReq675::ListPage { page_or_group } => {
            let page = (*page_or_group).min(50);
            let page_rows = store.top_weekly_ladder_page(page, 20)?;
            let top_names: Vec<Vec<u8>> = page_rows
                .iter()
                .take(5)
                .map(|(_, p)| encode_wire_name(&p.display_name))
                .collect();
            let rows: Vec<RankLeaderboardRow> = page_rows
                .into_iter()
                .map(|(rank, p)| RankLeaderboardRow {
                    name: encode_wire_name(&p.display_name),
                    rank,
                    rating_or_score: p.weekly_ladder_score,
                    wins: p.weekly_wins,
                })
                .collect();
            let lb725 = WeeklyLadderRank725::Leaderboard1105 { total, page, rows };
            out.push(object_delivery(
                actor.player_id,
                WeeklyLadderRank725::OPCODE,
                lb725.subtype(),
                lb725.encode()?,
            ));
            out.push(C4Delivery::packet(
                actor.player_id,
                MatchTopRankers677::OPCODE,
                MatchTopRankers677 { names: top_names }.encode()?,
            ));
        }
        WeeklyLadderRankReq675::SearchPlayer { target_name, .. } => {
            let query = String::from_utf8_lossy(target_name).trim().to_string();
            let target = store.find_player_by_name(&query)?.unwrap_or(me);
            let target_rank = store.weekly_rank_of(target.player_id)?;
            let detail726 =
                WeeklyLadderDetail726::TargetStats1106(build_weekly_stats(&target, target_rank));
            out.push(object_delivery(
                actor.player_id,
                WeeklyLadderDetail726::OPCODE,
                detail726.subtype(),
                detail726.encode()?,
            ));
        }
    }
    Ok(out)
}
