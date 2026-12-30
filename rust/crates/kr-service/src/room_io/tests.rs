use super::*;

#[test]
fn f2_map_family_matching_covers_shipped_variants_without_overmatching() {
    let cases = [
        ("Coloring01", SpecialMode::Coloring),
        ("Fm_Coloring03", SpecialMode::Coloring),
        ("CaJJ_CAPong01", SpecialMode::Capong),
        ("Fm_CAPong03", SpecialMode::Capong),
        ("CaJJ_Clover05", SpecialMode::Clover),
        ("Fm_RescueET03", SpecialMode::RescueEt),
        ("ExBula02", SpecialMode::Bula),
        ("CaJJ_Wriggle07", SpecialMode::Wriggle),
        ("Fm_Wriggle02", SpecialMode::Wriggle),
        ("RetroWriggleN05", SpecialMode::Wriggle),
        ("Zombie06", SpecialMode::Zombie),
        ("Baseball10", SpecialMode::Baseball),
    ];
    for (name, expected) in cases {
        assert_eq!(
            special_mode_for_map_name(name.as_bytes()),
            Some(expected),
            "{name}"
        );
    }
    assert_eq!(special_mode_for_map_name(b"Forest07"), None);
    assert_eq!(special_mode_for_map_name(b"Fm_AIBtlForest24"), None);
}

#[test]
fn f2_map_family_matching_covers_every_catalogued_family_map() {
    // Keep the matcher tied to the checked-in KR 00967 catalog rather than a
    // handful of hand-picked numbered samples.  This catches regressions when
    // a new map is added to the pack or when a family is renamed with a
    // numbered suffix.  The catalog is static evidence for dispatch only; it
    // does not turn this assertion into a runtime gameplay verdict.
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let catalog = root.join("../../../docs/evidence/content/f2-mode-catalog.json");
    let data: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&catalog).expect("f2 mode catalog must be present"))
            .expect("f2 mode catalog must be valid JSON");
    let families = data["families"]
        .as_array()
        .expect("f2 mode catalog families must be an array");
    let mut checked = 0usize;
    for family in families {
        let maps = family["maps"]
            .as_array()
            .expect("f2 mode family maps must be an array");
        for map in maps {
            let name = map["name"].as_str().expect("catalog map name");
            assert!(
                special_mode_for_map_name(name.as_bytes()).is_some(),
                "catalogued F2 map was not dispatched: {name}"
            );
            checked += 1;
        }
    }
    assert!(checked >= 100, "catalog unexpectedly small: {checked} maps");

    for name in [
        "Fm_Coloring03",
        "CaJJ_CAPong01",
        "Fm_CAPong03",
        "CaJJ_Clover05",
        "Fm_RescueET03",
        "ExBula02",
        "CaJJ_Wriggle07",
        "Fm_Wriggle02",
        "RetroWriggleN05",
    ] {
        assert!(
            special_mode_for_map_name(name.as_bytes()).is_some(),
            "variant F2 map was not dispatched: {name}"
        );
    }
}

#[test]
fn outcome_queue_failure_is_atomic_and_old_refresh_cannot_open_new_round() {
    use crate::life::Report;
    use kr_wire::write_uint;
    let packet = |op, payload| Reply {
        header: [0; 37],
        opcode: op,
        payload,
    };
    let mut packets = HashMap::new();
    for (alias, id) in [("player_A", 1u64), ("player_B", 2)] {
        let mut payload = vec![0; 204];
        payload[1..5].copy_from_slice(&write_uint(id, Width::U32).unwrap());
        packets.insert(alias.into(), packet(106, payload));
    }
    for alias in ["rank", "rank_Awin", "rank_all_dead"] {
        packets.insert(alias.into(), packet(175, vec![0; 302]));
    }
    packets.insert(
        "return".into(),
        packet(180, write_uint(0, Width::U8).unwrap().repeat(3)),
    );
    let mut model = Room::default();
    let a = model.enter(1, 11, true).unwrap();
    let b = model.enter(2, 22, false).unwrap();
    model.setup(a).unwrap();
    model.setup(b).unwrap();
    model.ready(b).unwrap();
    let round = model.begin(a).unwrap();
    model.ack(a, round).unwrap();
    model.ack(b, round).unwrap();
    let dead_at = Instant::now() - Duration::from_secs(10);
    for (subtype, tick, now) in [(17, 1, dead_at - Duration::from_secs(1)), (19, 2, dead_at)] {
        let report = Report {
            subtype,
            slot: 0,
            tick,
            digest: format!("{subtype}:{tick}"),
            forward: None,
        };
        assert!(
            model
                .members
                .get_mut(&1)
                .unwrap()
                .life
                .apply(0, &report, now, None)
                .accepted
        );
    }
    let report = Report {
        subtype: 21,
        slot: 1,
        tick: 1,
        digest: "survivor".into(),
        forward: None,
    };
    model
        .members
        .get_mut(&2)
        .unwrap()
        .life
        .apply(1, &report, Instant::now(), None);
    let (ta, ra) = mpsc::channel(8);
    let (tb, mut rb) = mpsc::channel(2);
    let shared = Arc::new(Mutex::new(Runtime {
        f2_modes: None,
        maps: None,
        selected_map: 0,
        map_revision: 0,
        journal: None,
        match_items: None,
        public_key: None,
        managed_round: None,
        #[cfg(not(test))]
        allow_coop_single_team_start: false,
        #[cfg(not(test))]
        emit_f3_spawn_203_204: false,
        relay: None,
        authenticated: None,
        scope: Arc::new(()),
        model,
        players: synthetic_players(&packets),
        bodies: normalize_legacy(&packets),
        channels: HashMap::from([
            (
                1,
                Channel {
                    relay_authority: None,
                    endpoint: 0,
                    connection: 11,
                    sender: ta,
                },
            ),
            (
                2,
                Channel {
                    relay_authority: None,
                    endpoint: 0,
                    connection: 22,
                    sender: tb,
                },
            ),
        ]),
        last_visits: HashMap::new(),
        requested: HashSet::new(),
        rostered: HashSet::new(),
        title: b"RustRoom".to_vec(),
        selector: wire::RoomTeamSelector::Manner,
        ready: packet(241, vec![]),
        ips: HashMap::new(),
        ports: HashMap::new(),
        floor_catalog: pickups::Catalog::default(),
        item_layout: pickups::ItemLayout::KrCompat,
        item_seed: 0,
        rules: RoomRules::default(),
        abort: None,
    }));
    let mut session = Session {
        shared: shared.clone(),
        inbox: ra,
        identity: 1,
        connection: 11,
        last_table238_sent: std::sync::Mutex::new(None),
    };
    // Fixtures provide bytes, not authority to enable outcomes. Even with
    // a mature result and rank packets loaded, Disabled must stay Armed.
    session.tick().unwrap();
    assert_eq!(shared.lock().unwrap().model.phase, Phase::Armed { round });
    assert!(session.inbox.try_recv().is_err());
    assert!(rb.try_recv().is_err());
    shared.lock().unwrap().rules = RoomRules {
        result: ResultPolicy::Duel,
        departure: DeparturePolicy::Forfeit,
        life: rules::LifePolicy::DuelReports,
        ..RoomRules::default()
    };
    assert!(session.tick().is_err());
    assert_eq!(shared.lock().unwrap().model.phase, Phase::Armed { round });
    assert!(session.inbox.try_recv().is_err());
    assert!(rb.try_recv().is_err());
    // Replace only the failed test transport with enough capacity; the
    // same mature outcome must be deliverable once, without lost state.
    let (tb, rb) = mpsc::channel(8);
    shared.lock().unwrap().channels.insert(
        2,
        Channel {
            relay_authority: None,
            endpoint: 0,
            connection: 22,
            sender: tb,
        },
    );
    let mut other = Session {
        shared: shared.clone(),
        inbox: rb,
        identity: 2,
        connection: 22,
        last_table238_sent: std::sync::Mutex::new(None),
    };
    session.tick().unwrap();
    assert!(
        matches!(shared.lock().unwrap().model.phase,Phase::Ending{round:current,..}if current==round)
    );
    session.tick().unwrap();
    let mut a_batches = Vec::new();
    let mut b_batches = Vec::new();
    for _ in 0..3 {
        a_batches.push(session.inbox.try_recv().unwrap());
        b_batches.push(other.inbox.try_recv().unwrap());
    }
    assert!(session.inbox.try_recv().is_err());
    assert!(other.inbox.try_recv().is_err());
    assert_eq!(
        a_batches
            .iter()
            .map(|b| b.packets[0].1.opcode)
            .collect::<Vec<_>>(),
        [175, 180, 110]
    );
    assert_eq!(
        read_uint(&a_batches[1].packets[0].1.payload[1..2], Width::U8).unwrap(),
        1
    );
    assert!(session.valid(&a_batches[2]));
    session.finish(&a_batches[2]).unwrap();
    assert!(session.valid(&a_batches[2]));
    other.finish(&b_batches[2]).unwrap();
    assert_eq!(shared.lock().unwrap().model.phase, Phase::Idle);
    assert!(!session.valid(&a_batches[2]));
    {
        let mut r = shared.lock().unwrap();
        r.model.ready(b).unwrap();
        let next = r.model.begin(a).unwrap();
        assert_eq!(next, round + 1);
    }
    assert!(session.finish(&a_batches[2]).is_err());
    assert!(!session.valid(&a_batches[0]));
    // Test transport has no normal departure fixture. Avoid unrelated Drop
    // effects obscuring the original outcome assertions.
    shared.lock().unwrap().channels.clear();
}
#[test]
fn recipient_queue_failure_publishes_neither_membership_nor_partial_batch() {
    let reply = Reply {
        header: [0; 37],
        opcode: 107,
        payload: vec![],
    };
    let (ta, mut ra) = mpsc::channel(2);
    let (tb, mut rb) = mpsc::channel(2);
    let mut runtime = Runtime {
        f2_modes: None,
        maps: None,
        selected_map: 0,
        map_revision: 0,
        journal: None,
        match_items: None,
        public_key: None,
        managed_round: None,
        #[cfg(not(test))]
        allow_coop_single_team_start: false,
        #[cfg(not(test))]
        emit_f3_spawn_203_204: false,
        relay: None,
        authenticated: None,
        scope: Arc::new(()),
        model: Room::default(),
        players: HashMap::new(),
        bodies: HashMap::new(),
        channels: HashMap::from([
            (
                1,
                Channel {
                    relay_authority: None,
                    endpoint: 0,
                    connection: 11,
                    sender: ta,
                },
            ),
            (
                2,
                Channel {
                    relay_authority: None,
                    endpoint: 0,
                    connection: 22,
                    sender: tb.clone(),
                },
            ),
        ]),
        last_visits: HashMap::new(),
        requested: HashSet::new(),
        rostered: HashSet::new(),
        title: b"RustRoom".to_vec(),
        selector: wire::RoomTeamSelector::Free,
        ready: reply.clone(),
        ips: HashMap::new(),
        ports: HashMap::new(),
        floor_catalog: pickups::Catalog::default(),
        item_layout: pickups::ItemLayout::KrCompat,
        item_seed: 0,
        rules: RoomRules::default(),
        abort: None,
    };
    let mut next = runtime.model.clone();
    let key = next.enter(1, 11, true).unwrap();
    let batch = || Runtime::member_batch(key, None, 0, vec![("test".into(), reply.clone())]);
    for _ in 0..2 {
        tb.try_send(batch())
            .unwrap_or_else(|_| panic!("fill bounded queue"));
    }
    assert!(
        runtime
            .publish(next.clone(), vec![(1, batch()), (2, batch())])
            .is_err()
    );
    assert!(runtime.model.members.is_empty());
    assert!(ra.try_recv().is_err());
    assert!(rb.try_recv().is_ok());
    assert!(rb.try_recv().is_ok());
    assert!(
        runtime
            .publish(next, vec![(1, batch()), (2, batch())])
            .is_ok()
    );
    assert!(runtime.model.current(key));
    assert!(ra.try_recv().is_ok());
    assert!(rb.try_recv().is_ok());

    // A successfully parsed claim must NOT be consumed when B's bounded
    // queue cannot be reserved. Retry then reaches BOTH recipients once.
    let mut active = runtime.model.clone();
    let peer = active.enter(2, 22, false).unwrap();
    active.setup(key).unwrap();
    active.setup(peer).unwrap();
    active.ready(peer).unwrap();
    let round = active.begin(key).unwrap();
    active.ack(key, round).unwrap();
    active.ack(peer, round).unwrap();
    active.full_game_fast_timing = true;
    active.pickups = pickups::Round::begin(round, &pickups::tests::catalog()).unwrap();
    runtime.model = active;
    runtime.rules.c2_c3.utilities = true;
    runtime
        .bodies
        .insert(Template::Start121, reply.payload.clone());
    for _ in 0..2 {
        tb.try_send(Runtime::member_batch(peer, Some(round), 0, vec![]))
            .unwrap_or_else(|_| panic!("fill B"));
    }
    let shared = Arc::new(Mutex::new(runtime));
    let session = Session {
        shared: shared.clone(),
        inbox: ra,
        identity: 1,
        connection: 11,
        last_table238_sent: std::sync::Mutex::new(None),
    };
    let mut body = Vec::new();
    for (value, width) in [
        (0, kr_wire::Width::U8),
        (0, kr_wire::Width::U8),
        (4, kr_wire::Width::U8),
        (3, kr_wire::Width::U8),
        (17, kr_wire::Width::U32),
        (2, kr_wire::Width::U16),
        (23, kr_wire::Width::U32),
        (12346, kr_wire::Width::U32),
        (0, kr_wire::Width::U8),
    ] {
        body.extend(kr_wire::write_uint(value, width).unwrap());
    }
    assert!(session.packet(124, &body).is_err());
    assert!(rb.try_recv().is_ok());
    assert!(rb.try_recv().is_ok());
    let mut session = session;
    assert!(session.inbox.try_recv().is_err());
    assert!(session.packet(124, &body).unwrap().pickup.unwrap().accepted);
    let a = session.inbox.try_recv().unwrap();
    let b = rb.try_recv().unwrap();
    assert_eq!(a.packets[0].1.opcode, 165);
    assert_eq!(a.packets[0].1.payload, b.packets[0].1.payload);
    assert!(!session.packet(124, &body).unwrap().pickup.unwrap().accepted);
    assert!(session.inbox.try_recv().is_err());
    assert!(rb.try_recv().is_err());
    // Spawn and due158 each need one reserved slot per recipient. A failed
    // publication must leave ID1/serial1/capacity available for a real retry.
    shared.lock().unwrap().model.terrain = Some(crate::terrain::tests::map());
    shared
        .lock()
        .unwrap()
        .model
        .terrain
        .as_mut()
        .unwrap()
        .begin(round);
    let mut bomb_body = Vec::new();
    for (value, width) in [
        (12346, Width::U32),
        (0, Width::U8),
        (0, Width::U8),
        (1, Width::U32),
        (3, Width::U8),
        (3, Width::U8),
        (1, Width::U8),
        (0, Width::U8),
        (0, Width::U8),
        (0, Width::U8),
        (1, Width::U8),
        (1, Width::U32),
        (0, Width::U8),
    ] {
        bomb_body.extend(kr_wire::write_uint(value, width).unwrap());
    }
    let pre_go = session.packet(118, &bomb_body).unwrap().bomb.unwrap();
    assert!(!pre_go.accepted);
    assert_eq!(pre_go.reason, "round_start_freeze");
    assert_eq!(session.inbox.try_recv().unwrap().packets[0].1.opcode, 160);
    shared.lock().unwrap().model.armed_at =
        Some(Instant::now() - Duration::from_millis(crate::battle_clock::ROUND_START_FREEZE_MS));
    for _ in 0..2 {
        tb.try_send(Runtime::member_batch(peer, Some(round), 0, vec![]))
            .unwrap_or_else(|_| panic!("fill B"));
    }
    bomb_body[11] = kr_wire::write_uint(4, Width::U8).unwrap()[0];
    assert!(session.packet(118, &bomb_body).is_err());
    assert!(session.inbox.try_recv().is_err());
    for _ in 0..2 {
        assert!(rb.try_recv().is_ok());
    }
    let accepted = session.packet(118, &bomb_body).unwrap().bomb.unwrap();
    assert!(accepted.accepted);
    assert_eq!(accepted.id, Some(1));
    let spawn_a = session.inbox.try_recv().unwrap();
    let due_a = session.inbox.try_recv().unwrap();
    let spawn_b = rb.try_recv().unwrap();
    let due_b = rb.try_recv().unwrap();
    assert_eq!(spawn_a.packets[0].1.opcode, 159);
    assert_eq!(spawn_a.packets[0].1.payload, spawn_b.packets[0].1.payload);
    assert_eq!(due_a.packets[0].1.opcode, 158);
    assert_eq!(due_a.packets[0].1.payload, due_b.packets[0].1.payload);
    assert!(
        due_a.due.duration_since(spawn_a.due)
            >= Duration::from_millis(crate::bombs::DEFAULT_BOMB_FUSE_MS)
    );
    assert!(session.valid(&due_a));
    let (ticket, recipient) = due_b.bomb_complete.as_ref().unwrap();
    shared
        .lock()
        .unwrap()
        .model
        .bombs
        .delivered(ticket, *recipient);
    assert!(session.valid(&due_a));
    assert_eq!(
        shared
            .lock()
            .unwrap()
            .model
            .terrain
            .as_ref()
            .unwrap()
            .clearance(round, 3, 5),
        None
    );
    session.finish(&due_a).unwrap();
    assert_eq!(
        shared
            .lock()
            .unwrap()
            .model
            .terrain
            .as_ref()
            .unwrap()
            .clearance(round, 3, 5),
        Some(1)
    );
    assert!(!session.valid(&due_a));
    // Counter does not reuse the old wire ID; leave invalidates every due job.
    bomb_body[6..10].copy_from_slice(&kr_wire::write_uint(2, Width::U32).unwrap());
    assert_eq!(
        session.packet(118, &bomb_body).unwrap().bomb.unwrap().id,
        Some(2)
    );
    session.inbox.try_recv().unwrap();
    let old_due = session.inbox.try_recv().unwrap();
    shared.lock().unwrap().model.leave(key).unwrap();
    assert!(!session.valid(&old_due));
    // This queue-only fixture has no native departure templates.
    shared.lock().unwrap().channels.clear();
}
