use super::*;

fn full_game_two_player_room() -> (Shared, Session, Session) {
    let shared = registry_foundation_tests::empty(0x63);
    {
        let mut rt = shared.lock().unwrap();
        rt.rules.c2_c3.utilities = true;
        rt.rules.departure = DeparturePolicy::ContinuePlayers;
        rt.model.set_player_round();
        rt.bodies.insert(Template::Listing91, vec![0; 4]);
        rt.bodies.insert(Template::Map117, vec![0x5a]);
        rt.bodies
            .insert(Template::Return180, kr_wire::kr00967::return180(0).unwrap());
        let template = crate::account_bridge::local::native::fixtures::PLAYER;
        let body: Vec<u8> = (0..template.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&template[i..i + 2], 16).unwrap())
            .collect();
        let mut body2 = body.clone();
        body2[1..5].copy_from_slice(&kr_wire::write_uint(2, Width::U32).unwrap());
        rt.players.insert(1, packet(106, body));
        rt.players.insert(2, packet(106, body2));
    }
    let host = Session::open(&shared, 1, 11).unwrap();
    let guest = Session::open(&shared, 2, 22).unwrap();
    {
        let mut rt = shared.lock().unwrap();
        let a = rt.model.enter(1, 11, true).unwrap();
        let b = rt.model.enter(2, 22, false).unwrap();
        rt.model.setup(a).unwrap();
        rt.model.setup(b).unwrap();
        rt.requested.insert(a);
        rt.requested.insert(b);
    }
    (shared, host, guest)
}

fn room_maps(first: u16) -> Arc<crate::map_profile::Catalog> {
    Arc::new(crate::map_profile::Catalog {
        choices: [first, 328]
            .into_iter()
            .map(|code| crate::map_profile::Choice {
                code,
                index: 0,
                spawn_count: 4,
                theme_gt1: 0,
                spawns: Vec::new(),
                bodies: HashMap::from([(Template::Map117, vec![0; 8])]),
                floor: pickups::Catalog::default(),
                terrain: None,
                bomb_cancellation: None,
            })
            .collect(),
        theme_headers: HashMap::new(),
    })
}

#[test]
fn catalog_guest_receives_map_with_roster_before_first_ready() {
    for (mode, map) in [(0, 327), (12, 327), (14, 666), (16, 288)] {
        let (shared, mut host, mut guest) = full_game_two_player_room();
        {
            let mut r = shared.lock().unwrap();
            let guest_key = r.model.members[&2].key;
            r.requested.remove(&guest_key);
            r.model.members.get_mut(&2).unwrap().setup = false;
            r.model.waiting.mode = Some(mode);
            r.model.waiting.ai_battle = mode == 16;
            r.maps = Some(room_maps(map));
            r.title = b"Room".to_vec();
        }
        guest
            .packet(585, &kr_wire::write_uint(0, Width::U32).unwrap())
            .unwrap();
        let own = guest.inbox.try_recv().unwrap();
        let slot = guest.inbox.try_recv().unwrap();
        let peer = guest.inbox.try_recv().unwrap();
        let maps = guest.inbox.try_recv().unwrap();
        let seen = host.inbox.try_recv().unwrap();
        assert_eq!(
            [&own, &slot, &peer, &maps].map(|b| b.packets[0].1.opcode),
            [106, 110, 106, 238]
        );
        assert_eq!(maps.packets[1].1.opcode, 117);
        assert_eq!(seen.packets[0].1.opcode, 106);
        assert!(own.due <= slot.due && slot.due <= peer.due && peer.due <= maps.due);
        assert!(
            maps.due <= Instant::now() && seen.due <= Instant::now(),
            "mode {mode}"
        );
        assert!(!shared.lock().unwrap().model.members[&2].setup);
        guest.finish(&maps).unwrap();
        assert!(shared.lock().unwrap().model.members[&2].setup);
    }
}

#[test]
fn coop_creator_gets_map_filter_with_initial_roster_only() {
    for (mode, immediate) in [(16, true), (14, true), (0, false)] {
        let (shared, mut host, _guest) = full_game_two_player_room();
        {
            let mut r = shared.lock().unwrap();
            r.requested.clear();
            r.model.members.remove(&2);
            r.model.members.get_mut(&1).unwrap().setup = false;
            r.model.waiting.mode = Some(mode);
            r.model.waiting.ai_battle = mode == 16;
            r.maps = Some(room_maps(if mode == 16 { 288 } else { 501 }));
            r.title = b"Coop".to_vec();
        }
        host.packet(585, &kr_wire::write_uint(0, Width::U32).unwrap())
            .unwrap();
        let roster = host.inbox.try_recv().unwrap();
        let slot = host.inbox.try_recv().unwrap();
        let maps = host.inbox.try_recv().unwrap();
        assert_eq!(roster.packets[0].1.opcode, 106);
        assert_eq!(slot.packets[0].1.opcode, 110);
        assert_eq!(maps.packets[0].1.opcode, 238);
        assert_eq!(maps.packets[1].1.opcode, 117);
        assert!(roster.due <= slot.due && slot.due <= maps.due);
        if immediate {
            // Neither native filter should be overwritten by a mode translation.
            assert_eq!(shared.lock().unwrap().wire_room_mode(), Some(mode));
            assert!(!maps.packets.iter().any(|(_, p)| p.opcode == 97));
            assert!(maps.due <= Instant::now());
        } else {
            assert!(slot.due.duration_since(roster.due) >= Duration::from_secs(2));
            assert!(maps.due.duration_since(roster.due) >= Duration::from_secs(4));
        }
        host.finish(&maps).unwrap();
        let mut forest = kr_wire::write_uint(328, Width::U16).unwrap();
        forest.extend(kr_wire::write_uint(0, Width::U32).unwrap());
        host.packet(96, &forest).unwrap();
        assert_eq!(shared.lock().unwrap().selected_map, usize::from(!immediate));
        if mode == 16 {
            let response = host
                .inbox
                .try_recv()
                .expect("AI map denial restores host controls");
            assert!(host.valid(&response));
            assert_eq!(response.packets.len(), 1);
            assert_eq!(response.packets[0].1.opcode, 117);
        }
    }
}

#[test]
fn full_game_waiting_room_duplicate_585_from_shop_does_not_disconnect() {
    let (_shared, mut host, mut guest) = full_game_two_player_room();
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}
    // Entering Shop from Waiting Room (Stage 12 -> Stage 14 -> Stage 12) sends zero585 again.
    let setup585 = kr_wire::write_uint(0, Width::U32).unwrap();
    for _ in 0..3 {
        host.packet(585, &setup585)
            .expect("waiting-room shop 585 must not disconnect client");
        let mut saw_own106 = false;
        let mut saw_peer106 = false;
        let mut saw_map117 = false;
        while let Ok(batch) = host.inbox.try_recv() {
            for (lbl, _) in &batch.packets {
                if lbl == "own106" {
                    saw_own106 = true;
                } else if lbl == "peer106" {
                    saw_peer106 = true;
                } else if lbl == "map117" {
                    saw_map117 = true;
                }
            }
        }
        assert!(
            saw_own106 && saw_peer106 && saw_map117,
            "duplicate 585 from Shop must re-sync waiting room slots & map to caller"
        );
        assert!(
            guest.inbox.try_recv().is_err(),
            "re-sync must only target the returning caller"
        );
    }
}

#[test]
fn full_game_active_battle_exit_202_returns_to_lobby_and_notifies_peer() {
    let (shared, mut host, mut guest) = full_game_two_player_room();
    // Drain waiting setup batches.
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}
    // Guest ready, host starts round -> Phase::Loading -> both ack 99 -> Phase::Armed.
    {
        let mut rt = shared.lock().unwrap();
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
        assert!(matches!(rt.model.phase, Phase::Armed { .. }));
    }
    // Build valid 1-actor C->S 202 exit packet and send mid-battle!
    let mut exit202 = Vec::with_capacity(22);
    exit202.extend(kr_wire::write_uint(0, Width::U8).unwrap());
    exit202.extend(kr_wire::write_uint(1, Width::U8).unwrap());
    exit202.extend([0u8; 20]);
    host.packet(202, &exit202)
        .expect("mid-battle C->S 202 exit must return to lobby cleanly instead of disconnecting");
    let host_batch = host
        .inbox
        .try_recv()
        .expect("departing host receives lobby return batch");
    assert!(
        host_batch.packets.iter().any(|(a, _)| a == "return241"),
        "expected return241 in host batch"
    );
    let guest_batch = guest
        .inbox
        .try_recv()
        .expect("remaining peer receives departure170");
    assert!(
        guest_batch
            .packets
            .iter()
            .any(|(a, _)| a == "departure170-19"),
        "expected departure170-19 for remaining peer"
    );
    assert!(!host.is_active_member());
    assert!(guest.is_active_member());
}

#[test]
fn full_game_result_close_86_keeps_ending_membership_for_return_batches() {
    let (shared, mut host, mut guest) = full_game_two_player_room();
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}
    {
        let mut rt = shared.lock().unwrap();
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
        // Model the result path after rank175: the peer has already left and
        // the remaining member is waiting for return180/refresh cleanup.
        rt.model.abort_play(gkey).unwrap();
        assert!(matches!(rt.model.phase, Phase::Ending { .. }));
    }

    host.packet(86, &[])
        .expect("result-panel return handshake must not retire the room member");
    assert!(host.is_active_member());
    let early_return = host
        .inbox
        .try_recv()
        .expect("early result close must receive an immediate return180");
    assert_eq!(early_return.packets.len(), 1);
    assert_eq!(early_return.packets[0].1.opcode, 180);
    assert!(
        host.inbox.try_recv().is_err(),
        "delayed return180 must be suppressed"
    );
    assert!(guest.inbox.try_recv().is_err());
}

#[test]
fn full_game_authentic_bomb_fuse_and_result_settle_timing() {
    let mut room = Room::with_allocation(2, rules::SlotAllocation::FirstVacant).unwrap();
    room.round_roster = rules::RoundRoster::Players;
    room.full_game_fast_timing = true;
    room.bombs.set_fuse_ms(crate::bombs::DEFAULT_BOMB_FUSE_MS);
    assert_eq!(room.settle_window(), Duration::from_millis(1000));

    let a = room.enter(1, 11, true).unwrap();
    let b = room.enter(2, 22, false).unwrap();
    room.setup(a).unwrap();
    room.setup(b).unwrap();
    room.choose(a, None, Some(0)).unwrap();
    room.choose(b, None, Some(3)).unwrap();
    room.ready(b).unwrap();
    let round = room.begin(a).unwrap();
    room.ack(a, round).unwrap();
    assert!(room.ack(b, round).unwrap());

    let mut raw_118 = Vec::with_capacity(22);
    for (val, width) in [
        (
            u64::from(crate::room::wire_key(round).unwrap()),
            kr_wire::Width::U32,
        ),
        (0, kr_wire::Width::U8),
        (0, kr_wire::Width::U8),
        (1, kr_wire::Width::U32),
        (6, kr_wire::Width::U8),
        (4, kr_wire::Width::U8),
        (1, kr_wire::Width::U8),
        (0, kr_wire::Width::U8),
        (0, kr_wire::Width::U8),
        (0, kr_wire::Width::U8),
        (2, kr_wire::Width::U8),
        (1, kr_wire::Width::U32),
        (0, kr_wire::Width::U8),
    ] {
        raw_118.extend_from_slice(&kr_wire::write_uint(val, width).unwrap());
    }
    let req = crate::bombs::Request::parse_with_remote(&raw_118, false).unwrap();
    let ticket = room
        .bombs
        .place(round, a, 0, &req, &[a, b], 1)
        .unwrap()
        .unwrap();
    let action = kr_wire::kr00967::BombAction119 {
        motion: kr_wire::kr00967::BombMotion162 {
            context: 0,
            slot: 0,
            selector: 6,
            bomb_id: ticket.id,
            source_row: 6,
            source_column: 4,
            target_row: 6,
            target_column: 5,
        },
        opaque_tail: [1000, 3],
    };
    assert!(
        room.bombs
            .move_shoe(round, a, 0, action, Instant::now())
            .is_ok(),
        "shoe kick must remain allowed under BnbEmu-aligned 2600ms full-game fuse"
    );
    room.bombs.finish();

    let at = Instant::now();
    let trap = crate::life::Report {
        subtype: 17,
        slot: 1,
        tick: 99,
        digest: "d17".into(),
        forward: None,
    };
    let death = crate::life::Report {
        subtype: 19,
        slot: 1,
        tick: 100,
        digest: "d19".into(),
        forward: None,
    };
    let surv = crate::life::Report {
        subtype: 21,
        slot: 0,
        tick: 101,
        digest: "s21".into(),
        forward: None,
    };
    room.members
        .get_mut(&2)
        .unwrap()
        .life
        .apply(1, &trap, at, None);
    room.members
        .get_mut(&2)
        .unwrap()
        .life
        .apply(1, &death, at, None);
    room.members
        .get_mut(&1)
        .unwrap()
        .life
        .apply(0, &surv, at + Duration::from_millis(500), None);
    room.last_blast = Some(at + Duration::from_millis(700));
    assert_eq!(
        crate::four_results::outcome(&room, at + Duration::from_millis(999)),
        None
    );
    assert_eq!(
        crate::four_results::outcome(&room, at + Duration::from_millis(1000)),
        Some(crate::four_results::Outcome::Team(0))
    );
}

#[test]
fn full_game_soft_guards_ignore_bad_124_wrong_phase_127_and_unknown_opcode() {
    let (shared, mut host, mut _guest) = full_game_two_player_room();
    while host.inbox.try_recv().is_ok() {}
    // Unknown opcode (e.g. 262) soft-ignored when utilities == true.
    let obs = host
        .packet(262, &[1, 2, 3])
        .expect("unknown opcode must be soft-ignored in full-game mode");
    assert_eq!(
        obs.soft_guard_ignored,
        Some(("unsupported_room_request", 262, 3, None))
    );
    // Wrong-phase 127 (waiting lobby) soft-ignored when utilities == true.
    let obs = host
        .packet(127, &[0; 10])
        .expect("wrong-phase 127 must be soft-ignored in full-game mode");
    assert_eq!(
        obs.soft_guard_ignored,
        Some(("life_report_phase", 127, 10, None))
    );
    // Out-of-grid 124 (row=99, col=99, kind=0) soft-ignored when utilities == true.
    let mut bad124 = Vec::with_capacity(19);
    for (v, w) in [
        (0u64, Width::U8),
        (0, Width::U8),
        (99, Width::U8),
        (99, Width::U8),
        (1, Width::U32),
        (0, Width::U16),
        (1, Width::U32),
        (0, Width::U32),
        (0, Width::U8),
    ] {
        bad124.extend(kr_wire::write_uint(v, w).unwrap());
    }
    let obs = host
        .packet(124, &bad124)
        .expect("out-of-grid 124 must be soft-ignored in full-game mode");
    assert_eq!(
        obs.soft_guard_ignored,
        Some(("pickup124_outside_grid", 124, 19, Some(0)))
    );
    // Strict mode (!utilities) keeps returning Err for unsupported opcode.
    shared.lock().unwrap().rules.c2_c3.utilities = false;
    assert!(host.packet(262, &[1, 2, 3]).is_err());
}

#[test]
fn full_game_soft_guards_unmeasured_life_action127_shape_in_armed_round() {
    let (shared, mut host, _guest) = full_game_two_player_room();
    while host.inbox.try_recv().is_ok() {}
    {
        let mut rt = shared.lock().unwrap();
        rt.rules.life = rules::LifePolicy::TeamReports;
        rt.rules.life_actions = crate::life_actions::Policy::NeedleRescue;
        rt.rules.item_policy = pickups::Policy::ReportDerivedFullGame;
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
    }
    // 22-byte 127/sub0 body with kind=148 (Spring) and body[17]=1 so item_use127 rejects it,
    // reproducing the live Xmas13/Mine22 disconnect caught in qa1227-item-matrix-r2.
    let mut spring_sub0 = Vec::with_capacity(22);
    for (v, w) in [
        (0u64, Width::U8), // subtype 0
        (0, Width::U8),    // slot 0
        (100, Width::U16), // x
        (100, Width::U16), // y
        (1, Width::U32),   // tick
        (1, Width::U32),   // pad/header
        (1, Width::U8),    // flag
        (148, Width::U16), // Spring kind
        (1, Width::U8),    // non-zero byte rejecting item_use127
        (0, Width::U32),   // tail
    ] {
        spring_sub0.extend(kr_wire::write_uint(v, w).unwrap());
    }
    assert_eq!(spring_sub0.len(), 22);
    let obs = host
        .packet(127, &spring_sub0)
        .expect("unmeasured 127/sub0 shape must be soft-guarded in full-game mode");
    assert_eq!(
        obs.soft_guard_ignored,
        Some(("life_action127_shape", 127, 22, Some(148)))
    );
    // Strict mode keeps disconnecting on unmeasured life-action127 shape.
    shared.lock().unwrap().rules.c2_c3.utilities = false;
    assert!(host.packet(127, &spring_sub0).is_err());
}

#[test]
fn full_game_soft_guards_bad_bomb118_size() {
    let (shared, mut host, _guest) = full_game_two_player_room();
    while host.inbox.try_recv().is_ok() {}
    {
        let mut rt = shared.lock().unwrap();
        rt.rules.bomb = rules::BombPolicy::OwnerReports;
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
    }
    let bad118 = [0x01, 0x02, 0x03, 0x04];
    let obs = host
        .packet(118, &bad118)
        .expect("non-22-byte 118 must be soft-guarded in full-game mode");
    assert_eq!(
        obs.soft_guard_ignored,
        Some(("bomb118_parse", 118, 4, None))
    );
    assert_eq!(obs.soft_guard_hex.as_deref(), Some("01020304"));
    // Strict mode keeps returning Err on malformed 118.
    shared.lock().unwrap().rules.c2_c3.utilities = false;
    assert!(host.packet(118, &bad118).is_err());
}

#[test]
fn full_game_soft_guards_malformed_item_and_report_packets_and_budgets() {
    let (shared, mut host, _guest) = full_game_two_player_room();
    while host.inbox.try_recv().is_ok() {}
    {
        let mut rt = shared.lock().unwrap();
        rt.rules.item_policy = pickups::Policy::ReportDerivedFullGame;
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
    }
    for (op, body, expected_reason) in [
        (122u32, &[0x01, 0x02][..], "report122_disabled"),
        (123, &[0x01, 0x02], "opaque123_size"),
        (126, &[0x01, 0x02], "trigger126_shape"),
        (138, &[0x01, 0x02], "dart138_shape"),
        (139, &[0x01, 0x02], "place139_shape"),
        (127, &[0x58, 0x01], "spring127_shape"), // subtype 2 (0x58 ^ 0x5a)
        (127, &[0x59, 0x01], "drill127_shape"),  // subtype 3 (0x59 ^ 0x5a)
        (127, &[0x5f, 0x01], "shield127_shape"), // subtype 5 (0x5f ^ 0x5a)
        (127, &[0x4a, 0x01], "dismount127_shape"), // subtype 16 (0x4a ^ 0x5a)
    ] {
        let obs = host
            .packet(op, body)
            .unwrap_or_else(|e| panic!("op={op} ({expected_reason}) must soft-guard: {e}"));
        assert_eq!(
            obs.soft_guard_ignored.map(|x| x.0),
            Some(expected_reason),
            "op={op}"
        );
        assert!(
            obs.soft_guard_hex.is_some(),
            "op={op} must record bytes_hex"
        );
    }
    // Exhaust opaque123 budget (64) and verify 65th packet is soft-guarded instead of disconnecting.
    for _ in 0..64 {
        let obs = host.packet(123, &[0; 10]).unwrap();
        assert_eq!(obs.soft_guard_ignored, None);
    }
    let obs = host.packet(123, &[0; 10]).unwrap();
    assert_eq!(
        obs.soft_guard_ignored.map(|x| x.0),
        Some("opaque123_budget")
    );
    // Exhaust opaque142 budget (64) and verify 65th packet is soft-guarded instead of disconnecting.
    let mut body142 = Vec::with_capacity(7);
    for (v, w) in [
        (0u64, Width::U8),
        (0, Width::U8),
        (0, Width::U8),
        (0, Width::U32),
    ] {
        body142.extend(kr_wire::write_uint(v, w).unwrap());
    }
    for _ in 0..64 {
        let obs = host.packet(142, &body142).unwrap();
        assert_eq!(obs.soft_guard_ignored, None);
    }
    let obs = host.packet(142, &body142).unwrap();
    assert_eq!(
        obs.soft_guard_ignored.map(|x| x.0),
        Some("opaque142_budget")
    );
    // Strict mode keeps returning Err for malformed 126.
    shared.lock().unwrap().rules.c2_c3.utilities = false;
    assert!(host.packet(126, &[0x01, 0x02]).is_err());
}

#[test]
fn full_game_commit_blast_reveals_hidden_items_even_after_early_142_or_without_142() {
    let (shared, mut host, mut guest) = full_game_two_player_room();
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}
    let round = {
        let mut rt = shared.lock().unwrap();
        rt.rules.bomb = rules::BombPolicy::OwnerReports;
        rt.rules.item_policy = pickups::Policy::ReportDerivedFullGame;
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
        let mut terrain =
            crate::terrain::Terrain::from_custom_map_blocks(15, 13, &[(4, 3)]).unwrap();
        terrain.begin(round);
        rt.model.terrain = Some(terrain);
        let floor = pickups::tests::f1_catalog(3, 4, 70, true);
        rt.model.pickups = pickups::Round::begin(round, &floor).unwrap();
        rt.model.members.get_mut(&1).unwrap().item_stats = Some(crate::characters::Stats {
            capacity: 1,
            maximum_capacity: 6,
            power: 1,
            maximum_power: 7,
            speed: 5,
            maximum_speed: 9,
        });
        round
    };
    let key = crate::room::wire_key(round).unwrap();
    let make_124 = |slot: u8, row: u8, col: u8, idx: u32, kind: u16| {
        let mut b = Vec::with_capacity(19);
        for (v, w) in [
            (0u64, Width::U8),
            (slot as u64, Width::U8),
            (row as u64, Width::U8),
            (col as u64, Width::U8),
            (idx as u64, Width::U32),
            (kind as u64, Width::U16),
            (100u64, Width::U32),
            (key as u64, Width::U32),
            (0u64, Width::U8),
        ] {
            b.extend(kr_wire::write_uint(v, w).unwrap());
        }
        b
    };
    // 1. Before blast, hidden item cannot be claimed.
    assert_eq!(
        host.packet(124, &make_124(0, 3, 4, 0, 70))
            .unwrap()
            .pickup
            .unwrap()
            .reason,
        "hidden_unrevealed"
    );
    // 2. Early 142 before commit_blast returns no_current_committed_clearance.
    let mut early142 = Vec::with_capacity(7);
    early142.extend(kr_wire::write_uint(3, Width::U8).unwrap());
    early142.extend(kr_wire::write_uint(4, Width::U8).unwrap());
    early142.extend(kr_wire::write_uint(0, Width::U8).unwrap());
    early142.extend(kr_wire::write_uint(u32::MAX as u64, Width::U32).unwrap());
    assert_eq!(
        host.packet(142, &early142).unwrap().terrain_notice,
        Some("no_current_committed_clearance")
    );
    // 3. Plant bomb at (3, 3) power=1 and deliver both peers' 158 blasts (NO post-blast 142 sent).
    let host_power = shared
        .lock()
        .unwrap()
        .model
        .members
        .get(&1)
        .and_then(|m| m.item_stats)
        .map_or(1, |s| s.power);
    let mut b118 = Vec::with_capacity(22);
    for (v, w) in [
        (key as u64, Width::U32),
        (0u64, Width::U8),
        (0u64, Width::U8),
        (1u64, Width::U32),
        (3u64, Width::U8),
        (3u64, Width::U8),
        (1u64, Width::U8),
        (0u64, Width::U8),
        (0u64, Width::U8),
        (0u64, Width::U8),
        (host_power as u64, Width::U8),
        (1u64, Width::U32),
        (0u64, Width::U8),
    ] {
        b118.extend(kr_wire::write_uint(v, w).unwrap());
    }
    let bomb_obs = host.packet(118, &b118).unwrap().bomb.unwrap();
    assert!(bomb_obs.accepted, "bomb118 rejected: {}", bomb_obs.reason);
    for sess in [&mut host, &mut guest] {
        let mut batches = Vec::new();
        while let Ok(b) = sess.inbox.try_recv() {
            batches.push(b);
        }
        for b in batches {
            if b.bomb_complete.is_some() {
                sess.finish(&b).unwrap();
            }
        }
    }
    // 4. Hidden Lucci bag is NOW authoritatively revealed and claimable (even without 142!).
    let res = host
        .packet(124, &make_124(0, 3, 4, 0, 70))
        .unwrap()
        .pickup
        .unwrap();
    assert!(
        res.accepted,
        "expected accepted after commit_blast, got {:?}",
        res.reason
    );
    assert!(round > 0);
}

#[test]
fn aqua05_captured_31byte_bomb118_parses_and_emits_46byte_spawn159() {
    let hex = "96ca67ac5a5a96ca53895a585b5a5a5a5b96ca5394585a5458a2b996ca5395";
    let raw: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    assert_eq!(raw.len(), 31);
    assert!(bombs::Request::parse_with_remote(&raw, false).is_err());
    assert!(bombs::Request::parse_with_remote(&raw[..22], true).is_err());
    let req = bombs::Request::parse_with_remote(&raw, true).expect("31-byte flags=2 bomb118");
    assert_eq!(req.cell(), (0, 2));
    assert_eq!(req.power(), 1);
    assert!(!req.remote());
    let out159 = req.spawn159(7).expect("46-byte spawn159");
    assert_eq!(out159.len(), 46);
    assert_eq!(read_uint(&out159[23..24], Width::U8).unwrap(), 2);
    assert_eq!(read_uint(&out159[24..25], Width::U8).unwrap(), 0);
    assert_eq!(read_uint(&out159[25..26], Width::U8).unwrap(), 14);
    assert_eq!(read_uint(&out159[26..27], Width::U8).unwrap(), 2);
    assert_eq!(read_uint(&out159[27..31], Width::U32).unwrap(), 0);
    assert_eq!(read_uint(&out159[31..33], Width::U16).unwrap(), 7);
}

#[test]
fn full_game_duplicate_needle_pickup_does_not_disconnect() {
    let (shared, mut host, _guest) = full_game_two_player_room();
    while host.inbox.try_recv().is_ok() {}
    let round = {
        let mut rt = shared.lock().unwrap();
        rt.rules.life_actions = crate::life_actions::Policy::Needle;
        rt.rules.item_policy = pickups::Policy::ReportDerivedFullGame;
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
        let floor = pickups::tests::f1_catalog(3, 4, 145, false);
        rt.model.pickups = pickups::Round::begin(round, &floor).unwrap();
        // Simulate carried/starter needle already credited on host (same as bots on Cookie07).
        rt.model
            .members
            .get_mut(&1)
            .unwrap()
            .life
            .grant_carried_needle_credit();
        round
    };
    let key = crate::room::wire_key(round).unwrap();
    let mut b124 = Vec::with_capacity(19);
    for (v, w) in [
        (0u64, Width::U8),
        (0u64, Width::U8),
        (3u64, Width::U8),
        (4u64, Width::U8),
        (0u64, Width::U32),
        (145u64, Width::U16),
        (100u64, Width::U32),
        (key as u64, Width::U32),
        (0u64, Width::U8),
    ] {
        b124.extend(kr_wire::write_uint(v, w).unwrap());
    }
    let obs = host
        .packet(124, &b124)
        .expect("duplicate needle pickup must not disconnect in full-game mode");
    assert!(obs.pickup.unwrap().accepted);
    let batch = host.inbox.try_recv().expect("must still emit floor165");
    assert_eq!(batch.packets[0].1.opcode, 165);
    assert!(batch.needle_credit_complete.is_none());
}

#[test]
fn pvp_dart_report122_does_not_hit_f3_guard() {
    let (shared, mut host, _guest) = full_game_two_player_room();
    while host.inbox.try_recv().is_ok() {}
    {
        let mut rt = shared.lock().unwrap();
        // Enable F3 spawn flag globally (like merged full-game pack) on a PvP room!
        rt.model.set_allow_coop_single_team_start(true);
        rt.model.set_emit_f3_spawn_203_204(true);
        rt.rules.item_policy = pickups::Policy::ReportDerivedFullGame;
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
    }
    // Non-F3 122 packet (e.g. Dart hitting a bomb on Patrit14) must soft-guard, NOT disconnect!
    let obs = host
        .packet(122, &[0x01, 0x02, 0x03, 0x04])
        .expect("PvP 122 must never hit strict F3 validator");
    assert_eq!(
        obs.soft_guard_ignored.map(|x| x.0),
        Some("report122_disabled")
    );
    assert!(obs.soft_guard_hex.is_some());
}

#[test]
fn malformed_sprinkler148_is_soft_guarded_in_full_game_mode() {
    let (shared, host, _guest) = full_game_two_player_room();
    {
        let mut rt = shared.lock().unwrap();
        rt.rules.allow_f1e_dynamic_scripts = true;
        rt.rules.c2_c3.utilities = true;
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
    }
    // A stale/partial PangLand report has no valid cell count. It must not
    // disconnect the room while a bubble-heavy round is resolving.
    let malformed = vec![0u8; 15];
    let obs = host
        .packet(148, &malformed)
        .expect("utilities mode must soft-guard malformed sprinkler148");
    assert_eq!(obs.soft_guard_ignored.map(|x| x.0), Some("short_header"));
    assert!(obs.soft_guard_hex.is_some());

    shared.lock().unwrap().rules.c2_c3.utilities = false;
    assert!(host.packet(148, &malformed).is_err());
}

#[test]
fn empty_sprinkler148_header_is_a_valid_noop() {
    let (shared, host, _guest) = full_game_two_player_room();
    {
        let mut rt = shared.lock().unwrap();
        rt.rules.allow_f1e_dynamic_scripts = true;
        rt.rules.c2_c3.utilities = true;
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
    }
    let mut empty = vec![
        0x69, 0x35, 0xac, 0x6a, 0x5b, 0xa5, 0xdb, 0xa4, 0x75, 0x5b, 0x96, 0xca, 0x53, 0x94, 0xa5,
        0x6a,
    ];
    empty[4] = 0x5a; // encoded count = 0
    let obs = host
        .packet(148, &empty)
        .expect("header-only sprinkler report must be accepted as no-op");
    assert_eq!(obs.soft_guard_ignored, None);
    assert_eq!(obs.soft_guard_hex, None);
}

#[test]
fn kr_122_reason0_dart_hit_triggers_early_bomb158_by_cell_fallback() {
    let (shared, mut host, mut guest) = full_game_two_player_room();
    let round = {
        let mut rt = shared.lock().unwrap();
        rt.rules.item_policy = pickups::Policy::ReportDerivedFullGame;
        let gkey = rt.model.members[&2].key;
        let hkey = rt.model.members[&1].key;
        rt.model.choose(gkey, None, Some(1)).unwrap();
        rt.model.ready(gkey).unwrap();
        let round = rt.model.begin(hkey).unwrap();
        rt.model.ack(hkey, round).unwrap();
        assert!(rt.model.ack(gkey, round).unwrap());
        let seed = crate::characters::Catalog::measured(&[0, 1])
            .unwrap()
            .get(0)
            .unwrap();
        rt.model.members.get_mut(&1).unwrap().item_stats =
            Some(crate::characters::Stats { power: 2, ..seed });
        round
    };
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}

    // Place a bomb at (row=1, col=4) with the fixture profile's power=2.
    let key = crate::room::wire_key(round).unwrap();
    let mut b118 = Vec::with_capacity(22);
    for (v, w) in [
        (u64::from(key), Width::U32),
        (0, Width::U8),
        (0, Width::U8),
        (1, Width::U32),
        (1, Width::U8),
        (4, Width::U8),
        (1, Width::U8),
        (0, Width::U8),
        (0, Width::U8),
        (0, Width::U8),
        (2, Width::U8),
        (1, Width::U32),
        (0, Width::U8),
    ] {
        b118.extend(kr_wire::write_uint(v, w).unwrap());
    }
    let placed = host.packet(118, &b118).unwrap().bomb.unwrap();
    assert!(placed.accepted, "placed.reason={}", placed.reason);
    let bomb_id = placed.id.unwrap();
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}

    // Replay exact live KR 00967 CaJJ_Forest07 Dart-hit C->S 122 bytes:
    // property=123 (stale/client id), row=1, col=4, reason=0, slot=0, delay=96 ms.
    let live_hex = "96ca53eea568a56d96ca53955a96ca53f5";
    let body: Vec<u8> = (0..live_hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&live_hex[i..i + 2], 16).unwrap())
        .collect();
    let decoded = wire::bomb_hit122(&body).unwrap();
    assert_eq!(
        (
            decoded.target_object_id,
            decoded.row,
            decoded.column,
            decoded.delay_ms
        ),
        (123, 1, 4, 96)
    );

    let obs = host.packet(122, &body).unwrap();
    let hit = obs.bomb.expect("bomb hit observation");
    assert!(hit.accepted);
    assert_eq!(hit.id, Some(bomb_id));
    assert_eq!(hit.reason, "bomb_hit122_accepted");

    for s in [&mut host, &mut guest] {
        let mut batch = s.inbox.try_recv().unwrap();
        assert_eq!(batch.packets.len(), 1);
        assert_eq!(batch.packets[0].1.opcode, 158);
        assert_eq!(
            batch.packets[0].1.payload,
            bombs::explode158(bomb_id).unwrap()
        );
        assert!(batch.due <= Instant::now() + Duration::from_millis(250));
        assert!(s.prepare_delivery(&mut batch).unwrap());
        s.finish(&batch).unwrap();
    }
}

#[test]
fn shop_return_guard_ignores_auto_random96_and_no_item_selector_does_not_roll_random() {
    let (shared, host, _guest) = full_game_two_player_room();
    {
        let mut rt = shared.lock().unwrap();
        rt.maps = Some(room_maps(159));
        rt.selected_map = 0;
        rt.model.waiting.random_map = false;
    }
    host.note_shop_return();
    // Automatic C->S 96 (0xFFFF, 0) after shop exit must preserve current map.
    let mut auto96 = Vec::new();
    auto96.extend(kr_wire::write_uint(u64::from(u16::MAX), Width::U16).unwrap());
    auto96.extend(kr_wire::write_uint(0, Width::U32).unwrap());
    let obs = host.packet(96, &auto96).unwrap();
    assert!(obs.selected_map_info.is_none());
    assert_eq!(shared.lock().unwrap().selected_map, 0);

    // No-item selector=3 has bit 0x02 set; it must NOT turn on random_map.
    let mut opt97 = Vec::new();
    opt97.extend(kr_wire::write_uint(0, Width::U16).unwrap()); // empty title
    opt97.extend(kr_wire::write_uint(0, Width::U16).unwrap()); // empty password
    opt97.extend(kr_wire::write_uint(3, Width::U8).unwrap()); // no_item_sel = 3
    opt97.extend(kr_wire::write_uint(0, Width::U8).unwrap()); // mode = 0
    let _ = host.packet(97, &opt97);
    assert!(!shared.lock().unwrap().model.waiting.random_map);
}
