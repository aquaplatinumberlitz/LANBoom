//! Unit & integration tests for `f6_matchmaking_tournament`:
//! - `C->S 671, 672, 673, 674, 675, 695, 736` live dispatch & `S->C` decoding
//! - Human-first matchmaking pairing vs timeout ELO-calibrated AI bot fill
//! - Dual-level `MatchBotFiller::can_fill_bots` gating (`BotMode == Off` AND `/bot match off`)
//! - ELO `K = 32` updates, CA Jjang grade promotion, idempotent tier reward claims + `accounts::Store` Lucci grant
//! - Weekly Ladder `OBJECT_PACKET_MODE = 200` `722/725/726/727/728` replies & `LadderMapGroup`
//! - 8-Slot Single-Elimination Tournament (`GIẢI ĐẤU`: `Tứ kết -> Bán kết -> Chung kết -> Champion`)

#![deny(unsafe_code)]

use super::{
    BotDifficulty, ConfigurableMatchBotFiller, F6MatchmakingTournamentEngine, LADDER_MAP_GROUP,
    MatchActor, QueueKind,
    queue::QueueConfig,
    store::{CAJJANG_GRADES, compute_elo_delta, grade_for_elo, sidecar_ranked_db_path},
};
use crate::accounts::{Admin, Store};
use kr_wire::kr00967::{
    OBJECT_PACKET_MODE, decode_lucci135,
    matching_tournament::{
        AutoMatchBootstrapReq736, CaJjangClaimable702, CaJjangMatchReq672, CaJjangRankReply693,
        CaJjangRankReq673, CaJjangRewardClaim697, MatchSessionBind685, MatchWaitingDlg680,
        NormalMatchReq671, OPCODE_CAJJANG_MATCH_ACCEPT_691, OPCODE_WEEKLY_LADDER_MATCH_ACCEPT_723,
        TournamentChampions707, TournamentElimReq695, TournamentMatchTable527,
        TournamentSchedule706, WeeklyLadderDetail726, WeeklyLadderInfo722, WeeklyLadderMatchReq674,
        WeeklyLadderRank725, WeeklyLadderRankReq675,
    },
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_db_path(label: &str) -> PathBuf {
    let n = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("kr-p517b-{label}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
            .expect("chmod 0700 temp dir");
    }
    dir.join("ranked.sqlite")
}

fn actor(id: i64, name: &str, level: u16) -> MatchActor {
    MatchActor {
        account_id: id * 10,
        player_id: id,
        wire_id: id as u32,
        display_name: name.to_string(),
        level,
    }
}

#[test]
fn elo_k32_grade_thresholds_and_bot_difficulty_mapping_are_exact() {
    // Equal rating 1000 vs 1000: win = +16, loss = -16, draw = 0.
    assert_eq!(compute_elo_delta(1000, 1000, 1.0), 16);
    assert_eq!(compute_elo_delta(1000, 1000, 0.0), -16);
    assert_eq!(compute_elo_delta(1000, 1000, 0.5), 0);

    // Underdog 1000 beating 1400 gains > 28 ELO; favorite 1400 beating 1000 gains < 4 ELO.
    assert!(compute_elo_delta(1000, 1400, 1.0) >= 28);
    assert!(compute_elo_delta(1400, 1000, 1.0) <= 4);

    assert_eq!(grade_for_elo(1000), 1);
    assert_eq!(grade_for_elo(1050), 2);
    assert_eq!(grade_for_elo(1200), 3);
    assert_eq!(grade_for_elo(1350), 4);
    assert_eq!(grade_for_elo(1500), 5);
    assert_eq!(grade_for_elo(1700), 6);
    assert_eq!(CAJJANG_GRADES.len(), 6);

    assert_eq!(BotDifficulty::from_elo(990), BotDifficulty::Easy);
    assert_eq!(BotDifficulty::from_elo(1050), BotDifficulty::Normal);
    assert_eq!(BotDifficulty::from_elo(1320), BotDifficulty::Hard);
    assert_eq!(BotDifficulty::from_elo(1600), BotDifficulty::Pro);
}

#[test]
fn human_first_pairing_and_dual_level_bot_opt_out_guardrails() {
    let db = temp_db_path("queue-guardrails");
    let filler = Arc::new(ConfigurableMatchBotFiller::new(false)); // Server BotMode = Off!
    filler.set_hosted_room_override(Some((2, 202)));

    let mut engine = F6MatchmakingTournamentEngine::open_standalone(
        &db,
        QueueConfig {
            human_pair_window_ms: 8_000,
            solo_bot_fill_ms: 1_500,
            accept_timeout_ms: 20_000,
        },
        filler.clone(),
    )
    .expect("engine");

    let alice = actor(1, "Alice", 20);
    let bob = actor(2, "Bob", 22);

    // 1. Bootstrap `C->S 736` and Normal Quick-Start Detail/Queue (`C->S 671`) roundtrip cleanly.
    let boot = engine
        .dispatch_packet_at(
            &alice,
            AutoMatchBootstrapReq736::OPCODE,
            2,
            0xFFFF_FFFF,
            &[],
            None,
            0,
            1_765_000_000,
        )
        .expect("736");
    assert!(boot.iter().any(|d| d.opcode == 736));
    assert!(boot.iter().any(|d| d.opcode == 679));

    let detail_671 = engine
        .dispatch_packet_at(
            &alice,
            NormalMatchReq671::OPCODE,
            2,
            0xFFFF_FFFF,
            &NormalMatchReq671::QueryDetail.encode().unwrap(),
            None,
            10,
            1_765_000_000,
        )
        .expect("671 detail");
    assert!(detail_671.iter().any(|d| d.opcode == 687));
    let q671 = engine
        .dispatch_packet_at(
            &alice,
            NormalMatchReq671::OPCODE,
            2,
            0xFFFF_FFFF,
            &NormalMatchReq671::Start {
                mode_kind: 1,
                sub_mode: 0,
                local_sns: vec![1],
            }
            .encode()
            .unwrap(),
            None,
            20,
            1_765_000_000,
        )
        .expect("671 start");
    assert!(q671.iter().any(|d| d.opcode == 680));
    let c671 = engine
        .dispatch_packet_at(
            &alice,
            NormalMatchReq671::OPCODE,
            2,
            0xFFFF_FFFF,
            &NormalMatchReq671::Cancel.encode().unwrap(),
            None,
            30,
            1_765_000_000,
        )
        .expect("671 cancel");
    assert!(c671.iter().any(|d| d.opcode == 715));

    // 2. Alice queues for CA Jjang (`C->S 672 sub=1`) while Server `BotMode == Off`.
    let start_672 = CaJjangMatchReq672::Start {
        local_sns: vec![1],
        banned_maps: Some(vec![8]),
    }
    .encode()
    .unwrap();
    let start_replies = engine
        .dispatch_packet_at(
            &alice,
            672,
            2,
            0xFFFF_FFFF,
            &start_672,
            None,
            100,
            1_765_000_000,
        )
        .expect("672 start");
    let dlg680 = start_replies
        .iter()
        .find(|d| d.opcode == 680)
        .expect("S->C 680");
    assert!(matches!(
        MatchWaitingDlg680::decode(&dlg680.body).unwrap(),
        MatchWaitingDlg680::Active(s) if s.wait_state == MatchWaitingDlg680::WAIT_SEARCHING
    ));

    // Even after 15 seconds with `online_humans = 1`, `BotMode == Off` MUST NOT spawn bots!
    let tick_off = engine.poll_timeouts_at(1, 15_000).expect("poll off");
    assert!(tick_off.is_empty());
    assert!(engine.queue.is_waiting(alice.player_id));
    assert!(filler.spawned_requests().is_empty());

    // 3. Turn Server `BotMode = Full`, BUT Alice runs `/bot match off`!
    filler.set_server_full_bot_mode(true);
    filler.set_player_allow_matchmaking_bots(alice.account_id, false);
    let tick_opt_out = engine.poll_timeouts_at(1, 20_000).expect("poll opt-out");
    assert!(tick_opt_out.is_empty());
    assert!(engine.queue.is_waiting(alice.player_id));
    assert!(filler.spawned_requests().is_empty());

    // 4. Bob (another real human!) enters CA Jjang queue -> Alice (human-only) & Bob pair IMMEDIATELY!
    let pair_replies = engine
        .dispatch_packet_at(
            &bob,
            672,
            2,
            0xFFFF_FFFF,
            &start_672,
            None,
            20_100,
            1_765_000_020,
        )
        .expect("human pair");
    assert_eq!(engine.queue.waiting_len(), 0);
    // Both Alice (recipient 1) and Bob (recipient 2) receive `S->C 685` + `S->C 691`!
    let bind_alice = pair_replies
        .iter()
        .find(|d| d.recipient == alice.player_id && d.opcode == 685)
        .expect("Alice 685");
    let bind_bob = pair_replies
        .iter()
        .find(|d| d.recipient == bob.player_id && d.opcode == 685)
        .expect("Bob 685");
    let match_id = MatchSessionBind685::decode(&bind_alice.body)
        .unwrap()
        .match_id;
    assert_eq!(
        MatchSessionBind685::decode(&bind_bob.body)
            .unwrap()
            .match_id,
        match_id
    );
    assert!(
        pair_replies
            .iter()
            .any(|d| d.recipient == alice.player_id && d.opcode == OPCODE_CAJJANG_MATCH_ACCEPT_691)
    );

    // Both accept (`sub = 3`) -> `S->C 680(Closed)` + `S->C 519` room target emitted!
    let accept = CaJjangMatchReq672::Accept { match_id }.encode().unwrap();
    let r1 = engine
        .dispatch_packet_at(
            &alice,
            672,
            2,
            0xFFFF_FFFF,
            &accept,
            Some(((3, 303), vec![0x5a, 0x5a])),
            20_500,
            1_765_000_021,
        )
        .unwrap();
    assert!(r1.is_empty()); // waiting for Bob's accept
    let r2 = engine
        .dispatch_packet_at(
            &bob,
            672,
            2,
            0xFFFF_FFFF,
            &accept,
            Some(((3, 303), vec![0x5a, 0x5a])),
            20_600,
            1_765_000_021,
        )
        .unwrap();
    assert!(r2.iter().any(|d| d.opcode == 680
        && MatchWaitingDlg680::decode(&d.body).unwrap() == MatchWaitingDlg680::Closed));
    assert!(r2.iter().any(|d| d.opcode == 519));

    // Settle match with Alice winning -> Alice ELO rises to 1016, Bob drops to 984!
    let settle_pkts = engine
        .settle_queued_match(match_id, Some(alice.player_id), 1_765_000_100)
        .unwrap();
    assert!(settle_pkts.iter().any(|d| d.opcode == 678));
    assert_eq!(
        engine
            .store
            .get_player(alice.player_id)
            .unwrap()
            .unwrap()
            .elo,
        1016
    );
    assert_eq!(
        engine.store.get_player(bob.player_id).unwrap().unwrap().elo,
        984
    );

    // 5. Now Charlie (`ELO = 1360` -> `BotDifficulty::Hard`) queues solo on Weekly Ladder (`674` Object Mode)
    // with `BotMode == Full` and `/bot match on` -> timeout spawns a `Hard` bot and respects unbanned maps!
    let charlie = actor(3, "Charlie", 35);
    engine
        .store
        .ensure_player(
            charlie.player_id,
            charlie.account_id,
            &charlie.display_name,
            charlie.level,
            1_765_000_100,
        )
        .unwrap();
    // Boost Charlie's weekly score to 1360 (`Hard` tier).
    for mid in 1..=16u64 {
        engine
            .store
            .settle_player_match(
                mid,
                QueueKind::WeeklyLadder674,
                charlie.player_id,
                "Opponent",
                1350,
                1,
                1_765_000_100 + mid as i64,
            )
            .unwrap();
    }
    let (m674, s674, b674) = WeeklyLadderMatchReq674::Start { local_sns: vec![3] }
        .encode_parts()
        .unwrap();
    engine
        .dispatch_packet_at(
            &charlie,
            674,
            m674,
            s674,
            &b674,
            None,
            30_000,
            1_765_000_200,
        )
        .unwrap();
    let bot_match_pkts = engine.poll_timeouts_at(1, 32_000).unwrap();
    assert!(
        bot_match_pkts
            .iter()
            .any(|d| d.opcode == OPCODE_WEEKLY_LADDER_MATCH_ACCEPT_723)
    );
    let spawned = filler.spawned_requests();
    assert_eq!(spawned.len(), 1);
    assert_eq!(spawned[0].difficulty, BotDifficulty::Hard);
    assert!(
        LADDER_MAP_GROUP
            .iter()
            .any(|&(name, id)| name == spawned[0].map_name && id == spawned[0].map_id)
    );

    // Cancel (`674` 0-byte header-subtype=2 form) closes `Dig_Matching` cleanly.
    let (cm, cs, cb) = WeeklyLadderMatchReq674::Cancel {
        via_header_subtype: true,
    }
    .encode_parts()
    .unwrap();
    let cancel_pkts = engine
        .dispatch_packet_at(&charlie, 674, cm, cs, &cb, None, 32_500, 1_765_000_205)
        .unwrap();
    assert!(cancel_pkts.iter().any(|d| d.opcode == 680
        && MatchWaitingDlg680::decode(&d.body).unwrap() == MatchWaitingDlg680::Closed));
    assert!(cancel_pkts.iter().any(|d| d.opcode == 715));

    let _ = std::fs::remove_dir_all(db.parent().unwrap());
}

#[test]
fn sidecar_sqlite_preserves_accounts_store_schema_and_grants_idempotent_rewards_and_rankings() {
    let _serial = crate::accounts::TEST_SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = temp_db_path("accounts-sidecar")
        .parent()
        .unwrap()
        .to_path_buf();
    let accounts_db = dir.join("accounts.sqlite");

    let admin = Admin {
        actor: "test-admin",
        reason: "p517b-test",
    };
    let mut acc_store = Store::open(&accounts_db).expect("open accounts store");
    let _ = acc_store.begin_instance(&admin, 1_765_000_000).unwrap();
    let p1 = acc_store
        .create_account(
            &admin,
            "rankhero",
            "RankHero",
            b"correct-horse-battery",
            1_765_000_001,
        )
        .expect("create account");
    drop(acc_store);

    let filler = Arc::new(ConfigurableMatchBotFiller::new(true));
    let mut engine = F6MatchmakingTournamentEngine::open_for_accounts_db(&accounts_db, filler)
        .expect("open sidecar engine");
    assert!(sidecar_ranked_db_path(&accounts_db).exists());

    // Crucial invariant: `accounts::Store::open_existing` MUST STILL PASS `validate_schema`!
    let reopened = Store::open_existing(&accounts_db).expect("Store::open_existing intact");
    let before_lucci = reopened.get_profile(p1.player_id).unwrap().lucci;

    let hero = MatchActor {
        account_id: p1.account_id,
        player_id: p1.player_id,
        wire_id: p1.wire_id,
        display_name: p1.display_name.clone(),
        level: 15,
    };

    // Promote `RankHero` above Grade 2 (`ELO >= 1050`) via ranked wins.
    engine
        .store
        .ensure_player(
            hero.player_id,
            hero.account_id,
            &hero.display_name,
            hero.level,
            1_765_000_010,
        )
        .unwrap();
    for m in 1..=5u64 {
        engine
            .store
            .settle_player_match(
                m,
                QueueKind::RankedCaJjang672,
                hero.player_id,
                "Rival",
                1100,
                1,
                1_765_000_010 + m as i64,
            )
            .unwrap();
    }
    let prof = engine.store.get_player(hero.player_id).unwrap().unwrap();
    assert!(prof.elo >= 1050);
    assert_eq!(prof.ca_jjang_grade, 2);

    // Query CA Jjang Detail (`672 sub=4`) -> `S->C 702` advertises tiers `[1, 2]`.
    let detail_pkts = engine
        .dispatch_packet_at(
            &hero,
            672,
            2,
            0xFFFF_FFFF,
            &CaJjangMatchReq672::QueryDetail.encode().unwrap(),
            None,
            1_000,
            1_765_000_050,
        )
        .unwrap();
    let p702 = detail_pkts.iter().find(|d| d.opcode == 702).unwrap();
    assert_eq!(
        CaJjangClaimable702::decode(&p702.body)
            .unwrap()
            .claimable_ids,
        vec![1, 2]
    );

    // Claim index `0` (Tier 1 = 1000 Lucci) -> grants 1000 Lucci + emits `S->C 697(ok=true)` + `S->C 135`.
    let claim0 = CaJjangMatchReq672::ClaimReward { reward_index: 0 }
        .encode()
        .unwrap();
    let claim_pkts = engine
        .dispatch_packet_at(
            &hero,
            672,
            2,
            0xFFFF_FFFF,
            &claim0,
            None,
            1_100,
            1_765_000_051,
        )
        .unwrap();
    let ack697 =
        CaJjangRewardClaim697::decode(&claim_pkts.iter().find(|d| d.opcode == 697).unwrap().body)
            .unwrap();
    assert!(ack697.ok);
    assert_eq!(ack697.reward_id, 1);
    let p135 = claim_pkts.iter().find(|d| d.opcode == 135).expect("135");
    assert_eq!(
        u64::from(decode_lucci135(&p135.body).unwrap().1),
        (before_lucci + 1_000) as u64
    );

    // Re-claiming Tier 1 explicitly (`reward_index = 1` when only `[2]` remains claimable) fails closed (`ok = false`), no double Lucci!
    let dup_claim = CaJjangMatchReq672::ClaimReward { reward_index: 5 }
        .encode()
        .unwrap();
    let dup_pkts = engine
        .dispatch_packet_at(
            &hero,
            672,
            2,
            0xFFFF_FFFF,
            &dup_claim,
            None,
            1_200,
            1_765_000_052,
        )
        .unwrap();
    let dup697 =
        CaJjangRewardClaim697::decode(&dup_pkts.iter().find(|d| d.opcode == 697).unwrap().body)
            .unwrap();
    assert!(!dup697.ok);
    assert_eq!(
        reopened.get_profile(p1.player_id).unwrap().lucci,
        before_lucci + 1_000
    );

    // `C->S 673` CA Jjang leaderboard & `C->S 675` Weekly Ladder Object-Mode leaderboard both decode cleanly!
    let r673 = engine
        .dispatch_packet_at(
            &hero,
            673,
            2,
            0xFFFF_FFFF,
            &CaJjangRankReq673::ListPage { page_or_tab: 0 }
                .encode()
                .unwrap(),
            None,
            1_300,
            1_765_000_060,
        )
        .unwrap();
    assert!(r673.iter().any(|d| d.opcode == 693 && matches!(
        CaJjangRankReply693::decode(&d.body).unwrap(),
        CaJjangRankReply693::Leaderboard1103 { rows, .. } if rows.iter().any(|r| r.name == b"RankHero")
    )));

    let (m675, s675, b675) = WeeklyLadderRankReq675::ListPage { page_or_group: 0 }
        .encode_object()
        .unwrap();
    let r675 = engine
        .dispatch_packet_at(&hero, 675, m675, s675, &b675, None, 1_400, 1_765_000_061)
        .unwrap();
    let d722 = r675.iter().find(|d| d.opcode == 722).expect("722");
    assert_eq!(d722.object_subtype, Some(0));
    WeeklyLadderInfo722::decode(OBJECT_PACKET_MODE, 0, &d722.body).unwrap();
    assert!(r675.iter().any(|d| d.opcode == 726
        && d.object_subtype == Some(0x454)
        && matches!(
            WeeklyLadderDetail726::decode(OBJECT_PACKET_MODE, 0x454, &d.body).unwrap(),
            WeeklyLadderDetail726::MapGroup1108 { map_ids, .. } if map_ids.len() == 6
        )));
    assert!(r675.iter().any(|d| d.opcode == 725
        && d.object_subtype == Some(0x451)
        && matches!(
            WeeklyLadderRank725::decode(OBJECT_PACKET_MODE, 0x451, &d.body).unwrap(),
            WeeklyLadderRank725::Leaderboard1105 { rows, .. } if !rows.is_empty()
        )));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn elimination_tournament_695_advances_qf_sf_final_champion_and_respects_human_only_mode() {
    let db = temp_db_path("tournament-elim");
    let filler = Arc::new(ConfigurableMatchBotFiller::new(false)); // Start in Human-Only mode!
    let mut engine =
        F6MatchmakingTournamentEngine::open_standalone(&db, QueueConfig::default(), filler.clone())
            .unwrap();

    let p1 = actor(10, "Champ", 30);
    let open_req = TournamentElimReq695 {
        tournament_id: TournamentElimReq695::GLOBAL_OPEN_ID,
    }
    .encode()
    .unwrap();

    // 1. Human-only mode (`BotMode == Off`): bracket has ONLY 1 contender (no AI bots seeded!).
    let pkts_human_only = engine
        .dispatch_packet_at(&p1, 695, 2, 0xFFFF_FFFF, &open_req, None, 0, 1_765_000_000)
        .unwrap();
    let t527_ho = TournamentMatchTable527::decode(
        &pkts_human_only
            .iter()
            .find(|d| d.opcode == 527)
            .unwrap()
            .body,
    )
    .unwrap();
    assert_eq!(t527_ho.table_type, TournamentMatchTable527::TABLE_TYPE_ELIM);
    assert_eq!(t527_ho.tournament_state, 0);
    assert_eq!(t527_ho.entries.len(), 1);
    assert!(filler.spawned_requests().is_empty());

    // 2. Enable `BotMode == Full`: new player `Hero` opens `695` -> 8-slot bracket seeded (1 human + 7 bots),
    // Quarterfinal (`round_stage = 0`, `Normal`), Semifinal (`1`, `Hard`), Final (`2`, `Pro`), Champion (`3`)!
    filler.set_server_full_bot_mode(true);
    filler.set_hosted_room_override(Some((7, 7007)));
    let hero = actor(20, "Hero", 40);
    let pkts_qf = engine
        .dispatch_packet_at(
            &hero,
            695,
            2,
            0xFFFF_FFFF,
            &open_req,
            None,
            100,
            1_765_000_010,
        )
        .unwrap();
    TournamentSchedule706::decode(&pkts_qf.iter().find(|d| d.opcode == 706).unwrap().body).unwrap();
    let t527_qf =
        TournamentMatchTable527::decode(&pkts_qf.iter().find(|d| d.opcode == 527).unwrap().body)
            .unwrap();
    assert_eq!(t527_qf.entries.len(), 8);
    assert_eq!(t527_qf.round_stage, 0);
    assert_eq!(t527_qf.tournament_state, 1);
    assert!(pkts_qf.iter().any(|d| {
        d.recipient == hero.player_id
            && d.opcode == 519
            && d.body == kr_wire::kr00967::quick_join_target519(7, 7007).unwrap()
    }));
    let tid = t527_qf.tournament_id;

    // Quarterfinal win -> Semifinal (`round_stage = 1`, `BotDifficulty::Hard`)
    let (b_sf, _) = engine
        .tournaments
        .advance_round_for_winner(
            &mut engine.store,
            filler.as_ref(),
            tid,
            hero.player_id,
            1_765_000_020,
        )
        .unwrap();
    assert_eq!(b_sf.round_stage, 1);
    assert_eq!(b_sf.contenders.iter().filter(|c| !c.eliminated).count(), 4);

    // Semifinal win -> Final (`round_stage = 2`, `BotDifficulty::Pro`)
    let (b_fin, _) = engine
        .tournaments
        .advance_round_for_winner(
            &mut engine.store,
            filler.as_ref(),
            tid,
            hero.player_id,
            1_765_000_030,
        )
        .unwrap();
    assert_eq!(b_fin.round_stage, 2);
    assert_eq!(b_fin.contenders.iter().filter(|c| !c.eliminated).count(), 2);

    // Final win -> Champion crowned (`round_stage = 3, state = 2`), `S->C 707` emitted, `tournament_cups == 1`!
    let (b_champ, champ_pkts) = engine
        .tournaments
        .advance_round_for_winner(
            &mut engine.store,
            filler.as_ref(),
            tid,
            hero.player_id,
            1_765_000_040,
        )
        .unwrap();
    assert_eq!(b_champ.round_stage, 3);
    assert_eq!(b_champ.state, 2);
    assert_eq!(b_champ.champion_name.as_deref(), Some("Hero"));
    let c707 =
        TournamentChampions707::decode(&champ_pkts.iter().find(|d| d.opcode == 707).unwrap().body)
            .unwrap();
    assert_eq!(c707.champion_names, vec![b"Hero".to_vec()]);
    assert_eq!(
        engine
            .store
            .get_player(hero.player_id)
            .unwrap()
            .unwrap()
            .tournament_cups,
        1
    );

    // Verify bot difficulty scaled `Normal -> Hard -> Pro` across the 3 rounds!
    let diffs: Vec<BotDifficulty> = filler
        .spawned_requests()
        .into_iter()
        .map(|r| r.difficulty)
        .collect();
    assert_eq!(
        diffs,
        vec![
            BotDifficulty::Normal,
            BotDifficulty::Hard,
            BotDifficulty::Pro
        ]
    );

    let _ = std::fs::remove_dir_all(db.parent().unwrap());
}

#[test]
fn elimination_tournament_loss_retire_human_and_persist_next_bracket_round() {
    let db = temp_db_path("tournament-loss");
    let filler = Arc::new(ConfigurableMatchBotFiller::new(true));
    filler.set_hosted_room_override(Some((7, 7007)));
    let mut engine =
        F6MatchmakingTournamentEngine::open_standalone(&db, QueueConfig::default(), filler)
            .unwrap();
    let hero = actor(30, "LossHero", 40);
    let req = TournamentElimReq695 {
        tournament_id: TournamentElimReq695::GLOBAL_OPEN_ID,
    }
    .encode()
    .unwrap();
    let opened = engine
        .dispatch_packet_at(&hero, 695, 2, 0xFFFF_FFFF, &req, None, 0, 1_765_000_000)
        .unwrap();
    let table =
        TournamentMatchTable527::decode(&opened.iter().find(|d| d.opcode == 527).unwrap().body)
            .unwrap();
    let tid = table.tournament_id;

    let (bracket, packets) = engine
        .tournaments
        .record_loss_for_player(&mut engine.store, tid, hero.player_id, 1_765_000_010)
        .unwrap();
    assert_eq!(bracket.round_stage, 1);
    assert_eq!(bracket.state, 1);
    assert!(
        bracket
            .contenders
            .iter()
            .find(|c| c.player_id == Some(hero.player_id))
            .is_some_and(|c| c.eliminated)
    );
    assert!(packets.iter().any(|d| d.opcode == 527));
    assert!(packets.iter().any(|d| d.opcode == 706));
    assert!(!packets.iter().any(|d| d.opcode == 135));
    let saved = engine.store.load_tournament(tid).unwrap().unwrap();
    assert_eq!(saved.round_stage, 1);
    assert_eq!(saved.state, 1);

    let _ = std::fs::remove_dir_all(db.parent().unwrap());
}

#[test]
fn tournament_bot_queue_settlement_advances_the_bracket() {
    let db = temp_db_path("tournament-queue-settlement");
    let filler = Arc::new(ConfigurableMatchBotFiller::new(true));
    filler.set_hosted_room_override(Some((7, 7007)));
    let mut engine =
        F6MatchmakingTournamentEngine::open_standalone(&db, QueueConfig::default(), filler)
            .expect("engine");
    let hero = actor(40, "QueueHero", 40);
    let req = TournamentElimReq695 {
        tournament_id: TournamentElimReq695::GLOBAL_OPEN_ID,
    }
    .encode()
    .unwrap();
    let opened = engine
        .dispatch_packet_at(&hero, 695, 2, 0xFFFF_FFFF, &req, None, 0, 1_765_000_000)
        .unwrap();
    let table =
        TournamentMatchTable527::decode(&opened.iter().find(|d| d.opcode == 527).unwrap().body)
            .unwrap();
    let tournament_id = table.tournament_id;

    // Mirror the live bot room: the tournament opponent is launched through
    // QueueKind::TournamentElim695 and settles on the room's 175 outcome.
    engine
        .queue
        .enqueue(
            hero.clone(),
            QueueKind::TournamentElim695,
            2,
            0,
            vec![1],
            Vec::new(),
            1000,
            0,
        )
        .unwrap();
    engine.poll_timeouts_at(1, 2_000).unwrap();
    engine.poll_timeouts_at(1, 7_000).unwrap();
    // QueueManager allocates standalone test matches from 1000.
    let active = engine
        .queue
        .active_match(1000)
        .expect("tournament bot match");
    assert!(active.launched);

    let packets = engine
        .settle_active_player_outcome(hero.player_id, true, 1_765_000_010)
        .unwrap();
    assert!(
        packets
            .iter()
            .any(|d| d.recipient == hero.player_id && d.opcode == 527)
    );
    let saved = engine
        .store
        .load_tournament(tournament_id)
        .unwrap()
        .unwrap();
    assert_eq!(saved.round_stage, 1);
    let slots: String = saved.slots_json;
    assert!(slots.contains("QueueHero"));
    assert!(slots.contains("\"round_wins\":1"));

    let _ = std::fs::remove_dir_all(db.parent().unwrap());
}

#[tokio::test]
async fn async_runtime_worker_dispatches_sets_bot_filler_and_settles_cleanly() {
    use super::{F6MatchmakingTournamentRuntime, NoopMatchBotFiller};

    let dir = temp_db_path("async-runtime")
        .parent()
        .unwrap()
        .to_path_buf();
    let accounts_db = dir.join("accounts.sqlite");

    let rt = F6MatchmakingTournamentRuntime::open(accounts_db, Arc::new(NoopMatchBotFiller))
        .await
        .expect("open runtime");
    let filler = Arc::new(ConfigurableMatchBotFiller::new(true));
    rt.set_bot_filler(filler).await.expect("set filler");

    let p = actor(99, "AsyncHero", 25);
    let pkts = rt
        .dispatch(p, 736, 2, 0xFFFF_FFFF, Vec::new(), None, 1_765_000_000)
        .await
        .expect("dispatch 736");
    assert!(pkts.iter().any(|d| d.opcode == 736));
    assert!(rt.poll_tick(1).await.expect("poll").is_empty());
    assert!(
        rt.settle_match(999_999, None, 1_765_000_001)
            .await
            .expect("settle")
            .is_empty()
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ranked_cajjang_auto_launches_after_5s_and_settles_without_promo_modal() {
    use kr_wire::kr00967::matching_tournament::{CaJjangPlayerGrade678, MatchCancelOrPenalty715};

    let db = temp_db_path("cajjang-autolaunch-def7f03");
    let filler = Arc::new(ConfigurableMatchBotFiller::new(false));
    let mut engine =
        F6MatchmakingTournamentEngine::open_standalone(&db, QueueConfig::default(), filler)
            .expect("open engine");
    let a = actor(1, "CookieA", 55);
    let b = actor(2, "CookieB", 55);

    let start_672 = CaJjangMatchReq672::Start {
        local_sns: vec![1],
        banned_maps: None,
    }
    .encode()
    .unwrap();
    engine
        .dispatch_packet_at(
            &a,
            672,
            2,
            0xFFFF_FFFF,
            &start_672,
            None,
            1_000,
            1_765_000_000,
        )
        .unwrap();
    let pair_pkts = engine
        .dispatch_packet_at(
            &b,
            672,
            2,
            0xFFFF_FFFF,
            &start_672,
            None,
            1_200,
            1_765_000_001,
        )
        .unwrap();
    assert!(pair_pkts.iter().any(|d| d.opcode == 680));

    // Before 5s elapsed: still waiting in Dig_Matching countdown.
    assert!(engine.poll_timeouts_at(2, 5_000).unwrap().is_empty());

    // At >= 5s elapsed without C->S 672 sub=3 Accept: auto-launch emits 680 Closed + 715 silent_reset + 716(0) + 685 state=3 (DEF-7F-03).
    let launch_pkts = engine.poll_timeouts_at(2, 6_500).unwrap();
    let mut match_id = None;
    for pid in [a.player_id, b.player_id] {
        assert!(launch_pkts.iter().any(|d| {
            d.recipient == pid
                && d.opcode == MatchWaitingDlg680::OPCODE
                && MatchWaitingDlg680::decode(&d.body).unwrap() == MatchWaitingDlg680::Closed
        }));
        assert!(
            launch_pkts
                .iter()
                .any(|d| d.recipient == pid && d.opcode == MatchCancelOrPenalty715::OPCODE)
        );
        assert!(
            launch_pkts
                .iter()
                .any(|d| d.recipient == pid && d.opcode == 716)
        );
        let bind = launch_pkts
            .iter()
            .find(|d| d.recipient == pid && d.opcode == MatchSessionBind685::OPCODE)
            .expect("685 bind emitted");
        let parsed = MatchSessionBind685::decode(&bind.body).unwrap();
        assert!(parsed.is_match_room);
        assert_eq!(parsed.match_state, 3);
        match_id = Some(parsed.match_id);
    }

    // Settlement updates Elo/RP and keeps S->C 678 show_promo_modal=false (DEF-7F-04).
    let settle_pkts = engine
        .settle_queued_match(match_id.unwrap(), Some(a.player_id), 1_765_000_030)
        .unwrap();
    let outcomes: Vec<_> = settle_pkts
        .iter()
        .filter(|d| d.opcode == CaJjangPlayerGrade678::OPCODE)
        .map(|d| CaJjangPlayerGrade678::decode(&d.body).unwrap())
        .collect();
    assert_eq!(outcomes.len(), 2);
    assert!(outcomes.iter().all(|o| !o.show_promo_modal));

    let _ = std::fs::remove_dir_all(db.parent().unwrap());
}
