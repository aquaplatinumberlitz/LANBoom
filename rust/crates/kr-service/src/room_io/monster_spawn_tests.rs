use super::*;

#[test]
fn coop_single_team_start_requires_a_player_round_profile() {
    let prototype = registry_foundation_tests::empty(0x63);
    prototype
        .lock()
        .unwrap()
        .model
        .set_allow_coop_single_team_start(true);
    let key = crate::room_registry::RoomKey {
        session: 1,
        id: crate::room_registry::RoomId(1),
        generation: 1,
    };
    let error = fork(
        &prototype,
        key,
        Arc::new(crate::round_epochs::RoundEpochs::default()),
        None,
        false,
        None,
    )
    .err()
    .expect("single-team opt-in must fail closed without player_round");
    assert_eq!(
        error.to_string(),
        "allow_coop_single_team_start requires player_round"
    );
}

#[test]
fn f3_spawn_config_defaults_off_and_requires_a_player_round_profile() {
    let cfg: Config =
        serde_json::from_value(serde_json::json!({"title": "Probe", "packets": {}})).unwrap();
    assert!(!cfg.emit_f3_spawn_203_204);
    let cfg: Config = serde_json::from_value(serde_json::json!({
        "title": "Probe",
        "packets": {},
        "emit_f3_spawn_203_204": true,
    }))
    .unwrap();
    let error = load(&cfg, &HashMap::new(), false).err().unwrap();
    assert_eq!(
        error.to_string(),
        "emit_f3_spawn_203_204 requires allow_coop_single_team_start",
    );

    let prototype = registry_foundation_tests::empty(0x63);
    {
        let mut runtime = prototype.lock().unwrap();
        runtime.model.set_allow_coop_single_team_start(true);
        runtime.model.set_emit_f3_spawn_203_204(true);
    }
    let key = crate::room_registry::RoomKey {
        session: 1,
        id: crate::room_registry::RoomId(1),
        generation: 1,
    };
    let error = fork(
        &prototype,
        key,
        Arc::new(crate::round_epochs::RoundEpochs::default()),
        None,
        false,
        None,
    )
    .err()
    .unwrap();
    assert_eq!(
        error.to_string(),
        "emit_f3_spawn_203_204 requires player_round",
    );
}

fn loaded_pair(mode: u8, code: u16, name: &[u8]) -> (Shared, Session, Session) {
    let shared = registry_foundation_tests::empty(0x63);
    {
        let mut runtime = shared.lock().unwrap();
        runtime.model.set_player_round();
        runtime.model.set_allow_coop_single_team_start(mode == 14);
        runtime.model.set_emit_f3_spawn_203_204(mode == 14);
        runtime.model.waiting.mode = Some(mode);
        let start = registry_foundation_tests::synthetic_map_start(code, name, 0, mode);
        runtime.bodies.insert(Template::Start121, start);
        runtime.bodies.extend([
            (Template::Go197, vec![0; 14]),
            (Template::Play196, vec![0; 7]),
            (Template::Peer153, vec![0; 35]),
        ]);
    }
    let peer = Some(std::net::Ipv4Addr::LOCALHOST);
    let mut host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
    let mut guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
    {
        let mut r = shared.lock().unwrap();
        let a = r.model.enter(1, 11, true).unwrap();
        let b = r.model.enter(2, 22, false).unwrap();
        if mode != 14 {
            r.model.members.get_mut(&a.identity).unwrap().team = 5;
            r.model.members.get_mut(&b.identity).unwrap().team = 0;
        }
        r.model.setup(a).unwrap();
        r.model.setup(b).unwrap();
        r.model.ready(b).unwrap();
        r.model.begin(a).unwrap();
    }
    let mut loading = [0; 23];
    loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
    host.packet(99, &loading).unwrap();
    assert!(host.inbox.try_recv().is_err() && guest.inbox.try_recv().is_err());
    loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
    guest.packet(99, &loading).unwrap();

    (shared, host, guest)
}

#[test]
fn pvp_timeout_and_clock198_match_three_minute_rule() {
    use crate::four_results::{Outcome, PVP_ROUND_CLOCK_MS, outcome};
    for (mode, code, name, deadline) in [
        (0, 328, b"Forest07".as_slice(), 181),
        (12, 328, b"Forest07", 181),
        (0, 329, b"Forest12", 181),
        (12, 329, b"Forest12", 181),
        (12, 330, b"Forest14", 181),
        (0, 330, b"Forest14", 181),
        (0, 327, b"Forest02", 181),
        (12, 327, b"Forest02", 181),
        (0, 328, b"OtherMap", 181),
    ] {
        let (shared, _host, mut guest) = loaded_pair(mode, code, name);
        let mut saw_clock = false;
        while let Ok(batch) = guest.inbox.try_recv() {
            for (label, pkt) in batch.packets {
                if label == "pvp-clock198" && pkt.opcode == 198 {
                    assert_eq!(
                        pkt.payload,
                        wire::f3_pve::stage_clear198(0, PVP_ROUND_CLOCK_MS, 30_000, 0).unwrap(),
                        "mode {mode}, map {code}"
                    );
                    saw_clock = true;
                }
            }
        }
        assert!(
            saw_clock,
            "missing pvp-clock198 for mode {mode}, map {code}"
        );
        let mut r = shared.lock().unwrap();
        let at = r.model.armed_at.unwrap();
        assert_eq!(
            outcome(&r.model, at + Duration::from_secs(deadline - 1)),
            None
        );
        assert_eq!(
            outcome(&r.model, at + Duration::from_secs(deadline)),
            Some(Outcome::TimedDraw),
            "mode {mode}, map {code}, deadline {deadline}"
        );
        r.channels.clear();
    }
}

#[test]
fn f3_direct_monster_clock_reaches_both_seats_without_stage_restore() {
    for (code, name, objects) in [
        (666, b"MonSnowBear07".as_slice(), 21),
        (774, b"MonWarsBBR", 1),
        (536, b"MonPen01", 10),
        (623, b"MonSeal01", 8),
        (737, b"MonTurtle01", 28),
        (501, b"MonGolem01", 22), // Four optional objects and 18 required enemies.
    ] {
        let (shared, mut host, mut guest) = loaded_pair(14, code, name);
        for seat in [&mut host, &mut guest] {
            let clock = seat.inbox.try_recv().unwrap();
            assert_eq!(clock.packets.len(), 1);
            assert_eq!(clock.packets[0].1.opcode, 198, "map {code}");
            assert_eq!(
                clock.packets[0].1.payload,
                wire::f3_pve::stage_clear198(0, 120_000, 30_000, 0).unwrap()
            );
            let batch = seat.inbox.try_recv().unwrap();
            assert_eq!(
                batch
                    .packets
                    .iter()
                    .filter(|(_, p)| p.opcode == 204)
                    .count(),
                objects
            );
        }
        shared.lock().unwrap().channels.clear();
    }
}

#[test]
fn f3_round_armed_batch_keeps_spawn_and_monhost_emissions_independent() {
    let mut raw = [0u8; 28];
    raw[0..2].copy_from_slice(&4_i16.to_le_bytes());
    raw[2..4].copy_from_slice(&4_i16.to_le_bytes());
    raw[20..24].copy_from_slice(&201_u32.to_le_bytes());
    let expected_spawn = wire::f3_monaction::SpawnMonsterCandidate::new(0, 1, 0, 4, raw)
        .encode()
        .unwrap();
    let expected_delegation = wire::f3_monaction::MonActionDelegationCandidate::new(204, 1, 0)
        .unwrap()
        .encode()
        .unwrap();

    for (spawn, monhost, expected_opcodes) in [
        (false, false, &[153][..]),
        (false, true, &[153, 132]),
        (true, false, &[153, 203, 204]),
        (true, true, &[153, 203, 204, 132]),
    ] {
        let shared = registry_foundation_tests::empty(0x63);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.model.set_player_round();
            runtime.model.set_allow_coop_single_team_start(true);
            runtime.model.set_emit_f3_spawn_203_204(spawn);
            runtime.model.set_emit_f3_monhost_132(monhost);
            runtime.bodies.extend([
                (Template::Go197, vec![0; 14]),
                (Template::Play196, vec![0; 7]),
                (Template::Peer153, vec![0; 35]),
            ]);
        }
        let peer = Some(std::net::Ipv4Addr::LOCALHOST);
        let mut host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
        let mut guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
        {
            let mut r = shared.lock().unwrap();
            let a = r.model.enter(1, 11, true).unwrap();
            let b = r.model.enter(2, 22, false).unwrap();
            r.model.setup(a).unwrap();
            r.model.setup(b).unwrap();
            r.model.ready(b).unwrap();
            r.model.begin(a).unwrap();
        }
        let mut loading = [0; 23];
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
        host.packet(99, &loading).unwrap();
        assert!(host.inbox.try_recv().is_err() && guest.inbox.try_recv().is_err());
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
        guest.packet(99, &loading).unwrap();

        for session in [&mut host, &mut guest] {
            let start_batch = session.inbox.try_recv().unwrap();
            assert!(
                start_batch
                    .packets
                    .iter()
                    .map(|(_, reply)| reply.opcode)
                    .eq([198, 196])
            );
            let batch = session.inbox.try_recv().unwrap();
            assert!(
                batch
                    .packets
                    .iter()
                    .map(|(_, reply)| reply.opcode)
                    .eq(expected_opcodes.iter().copied())
            );
            for (_, reply) in batch.packets {
                let expected: &[u8] = match reply.opcode {
                    203 => &expected_spawn,
                    204 => &expected_delegation,
                    _ => continue,
                };
                let encoded = wire::encode(reply.opcode, &reply.payload, 31).unwrap();
                let packet = decode(&encoded, 31).unwrap();
                assert_eq!(packet.opcode, reply.opcode);
                assert_eq!(packet.payload, expected);
            }
        }
        if spawn {
            for (index, opcode) in [132, 180, 203, 204, 205, 306].into_iter().enumerate() {
                assert!(Session::handles(opcode));
                let observation = guest.packet(opcode, &[0x5a]).unwrap();
                assert_eq!(
                    observation.f3_monhost,
                    Some(F3MonhostObservation {
                        opcode,
                        payload_len: 1,
                        frame: index + 1,
                    }),
                );
            }
            let excess = guest.packet(306, &[0; 4096]).unwrap();
            assert!(excess.f3_monhost.is_none() && guest.channel_current());
        } else {
            assert!(guest.packet(203, &[0x5a]).is_err());
            assert_eq!(
                host.packet(132, &f3_monhost_132().unwrap().payload).is_ok(),
                monhost
            );
        }
        shared.lock().unwrap().channels.clear();
    }
}

#[test]
fn f3_spawn_selector_and_key_selects_minigolem_and_zzolman_per_map() {
    assert_eq!(
        f3_spawn_selector_and_key(Some((501, b"MonGolem01"))),
        (26, 1)
    );
    assert_eq!(
        f3_spawn_selector_and_key(Some((774, b"MonWarsBBR"))),
        (3, 1)
    );
    assert_eq!(
        f3_spawn_pos_and_boss_hp(Some((774, b"MonWarsBBR"))),
        ((6, 6), Some(crate::room::WARS_HP))
    );
    assert_eq!(
        f3_spawn_pos_and_boss_hp(Some((501, b"MonGolem01"))),
        ((4, 4), None)
    );
    assert_eq!(
        f3_spawn_selector_and_key(Some((910, b"PopcadeB01"))),
        (33, 201)
    );
    assert_eq!(
        f3_spawn_selector_and_key(Some((1146, b"Zzolman01"))),
        (33, 201)
    );
    assert_eq!(f3_spawn_selector_and_key(None), (4, 201));
    assert_eq!(f3_spawn_pos_and_boss_hp(None), ((4, 4), None));

    for (selector, key, pos_x, pos_y) in [(26, 1_u32, 4, 4), (3, 1_u32, 6, 6), (33, 201_u32, 4, 4)]
    {
        let [spawn_reply, delegation_reply] =
            f3_spawn_203_204_at(selector, key, pos_x, pos_y).unwrap();
        assert_eq!(spawn_reply.opcode, 203);
        assert_eq!(delegation_reply.opcode, 204);
        let decoded =
            wire::f3_monaction::SpawnMonsterCandidate::decode(&spawn_reply.payload).unwrap();
        assert_eq!(decoded.class_selector, selector);
        assert_eq!(decoded.basic_mon_position_override(), Some((pos_x, pos_y)));
        assert_eq!(decoded.raw[20..24], key.to_le_bytes());
    }
}

#[test]
fn f3_spawn_relays_valid_host_132_to_guest_without_echoing_host() {
    let hex_bytes = |hex: &str| -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    };
    let shared = registry_foundation_tests::empty(0x63);
    {
        let mut runtime = shared.lock().unwrap();
        runtime.model.set_player_round();
        runtime.model.set_allow_coop_single_team_start(true);
        runtime.model.set_emit_f3_spawn_203_204(true);
        runtime.bodies.extend([
            (Template::Go197, vec![0; 14]),
            (Template::Play196, vec![0; 7]),
            (Template::Peer153, vec![0; 35]),
        ]);
    }
    let peer = Some(std::net::Ipv4Addr::LOCALHOST);
    let mut host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
    let mut guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
    {
        let mut r = shared.lock().unwrap();
        let a = r.model.enter(1, 11, true).unwrap();
        let b = r.model.enter(2, 22, false).unwrap();
        r.model.setup(a).unwrap();
        r.model.setup(b).unwrap();
        r.model.ready(b).unwrap();
        r.model.begin(a).unwrap();
    }
    let mut loading = [0; 23];
    loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
    host.packet(99, &loading).unwrap();
    loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
    guest.packet(99, &loading).unwrap();
    for session in [&mut host, &mut guest] {
        for _ in 0..2 {
            session.inbox.try_recv().unwrap();
        }
    }

    let kind0 = hex_bytes("96ca62aca568a569a57af1a43cf8fbaf3ffaf3ae62a5fabf32f3951d6b");
    let kind1 = hex_bytes("96ca62aca568a56853");
    for expected in [&kind0, &kind1] {
        let obs = host.packet(132, expected).unwrap();
        assert!(obs.f3_monhost.is_some());
        assert!(host.inbox.try_recv().is_err());
        let batch = guest.inbox.try_recv().unwrap();
        assert_eq!(batch.packets.len(), 1);
        assert_eq!(batch.packets[0].1.opcode, 132);
        assert_eq!(batch.packets[0].1.payload, *expected);
    }
    shared.lock().unwrap().channels.clear();
}

#[test]
fn f3_spawn_accepts_live_r11_report122_without_bomb_cancellation() {
    let report122: Vec<u8> = "6935ac6aa565a56896ca5391a596ca5395"
        .as_bytes()
        .chunks(2)
        .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
        .collect();
    let make_room = |emit_spawn: bool| {
        let shared = registry_foundation_tests::empty(0x64);
        {
            let mut runtime = shared.lock().unwrap();
            runtime.model.set_player_round();
            runtime.model.set_allow_coop_single_team_start(true);
            runtime.model.set_emit_f3_spawn_203_204(emit_spawn);
            runtime.bodies.extend([
                (Template::Go197, vec![0; 14]),
                (Template::Play196, vec![0; 7]),
                (Template::Peer153, vec![0; 35]),
            ]);
        }
        let peer = Some(std::net::Ipv4Addr::LOCALHOST);
        let host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
        let guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
        {
            let mut r = shared.lock().unwrap();
            let a = r.model.enter(1, 11, true).unwrap();
            let b = r.model.enter(2, 22, false).unwrap();
            r.model.setup(a).unwrap();
            r.model.setup(b).unwrap();
            r.model.ready(b).unwrap();
            r.model.begin(a).unwrap();
        }
        let mut loading = [0; 23];
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
        host.packet(99, &loading).unwrap();
        loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
        guest.packet(99, &loading).unwrap();
        (shared, host, guest)
    };

    let (shared_off, host_off, _guest_off) = make_room(false);
    let Err(err_off) = host_off.packet(122, &report122) else {
        panic!("expected 122 to fail when spawn probe is disabled");
    };
    assert_eq!(err_off.to_string(), "map report122 disabled");
    shared_off.lock().unwrap().channels.clear();

    let (shared_on, host_on, _guest_on) = make_room(true);
    assert!(host_on.packet(122, &report122).is_ok());
    shared_on.lock().unwrap().channels.clear();
}

#[test]
fn coop_single_team_tick_stays_ok_after_death_and_departure() {
    use crate::life::Report;
    let shared = registry_foundation_tests::empty(0x65);
    {
        let mut runtime = shared.lock().unwrap();
        runtime.rules.result = ResultPolicy::Players;
        runtime.model.set_player_round();
        runtime.model.set_allow_coop_single_team_start(true);
        runtime.bodies.extend([
            (Template::Go197, vec![0; 14]),
            (Template::Play196, vec![0; 7]),
            (Template::Peer153, vec![0; 35]),
        ]);
    }
    let peer = Some(std::net::Ipv4Addr::LOCALHOST);
    let host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
    let guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
    let (a, b) = {
        let mut r = shared.lock().unwrap();
        let a = r.model.enter(1, 11, true).unwrap();
        let b = r.model.enter(2, 22, false).unwrap();
        r.model.setup(a).unwrap();
        r.model.setup(b).unwrap();
        r.model.ready(b).unwrap();
        r.model.begin(a).unwrap();
        (a, b)
    };
    let mut loading = [0; 23];
    loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
    host.packet(99, &loading).unwrap();
    loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
    guest.packet(99, &loading).unwrap();
    {
        let mut r = shared.lock().unwrap();
        let dead_at = Instant::now() - Duration::from_secs(10);
        for (subtype, tick, at) in [(17, 1, dead_at - Duration::from_secs(1)), (19, 2, dead_at)] {
            let report = Report {
                subtype,
                slot: 0,
                tick,
                digest: format!("{subtype}:{tick}"),
                forward: None,
            };
            assert!(
                r.model
                    .members
                    .get_mut(&a.identity)
                    .unwrap()
                    .life
                    .apply(0, &report, at, None)
                    .accepted
            );
        }
        r.model.depart_player(b, dead_at).unwrap();
        assert!(matches!(r.model.phase, Phase::Armed { .. }));
    }
    host.tick().unwrap();
    shared.lock().unwrap().channels.clear();
}

#[test]
fn coop_single_team_all_dead_emits_rank175_and_return180() {
    use crate::life::Report;
    let shared = registry_foundation_tests::empty(0x66);
    {
        let mut runtime = shared.lock().unwrap();
        runtime.rules.result = ResultPolicy::Players;
        runtime.model.set_player_round();
        runtime.model.set_allow_coop_single_team_start(true);
        runtime.bodies.extend([
            (Template::Go197, vec![0; 14]),
            (Template::Play196, vec![0; 7]),
            (Template::Peer153, vec![0; 35]),
        ]);
        for (slot, id) in [(0u8, 1u64), (1, 2)] {
            let mut payload = vec![0; 204];
            payload[1..5].copy_from_slice(&kr_wire::write_uint(id, Width::U32).unwrap());
            runtime
                .players
                .insert(slot as u32 + 1, packet(106, payload));
        }
    }
    let peer = Some(std::net::Ipv4Addr::LOCALHOST);
    let mut host = Session::open_with_peer(&shared, 1, 11, peer).unwrap();
    let mut guest = Session::open_with_peer(&shared, 2, 22, peer).unwrap();
    let (a, b) = {
        let mut r = shared.lock().unwrap();
        let a = r.model.enter(1, 11, true).unwrap();
        let b = r.model.enter(2, 22, false).unwrap();
        r.model.setup(a).unwrap();
        r.model.setup(b).unwrap();
        r.model.ready(b).unwrap();
        r.model.begin(a).unwrap();
        (a, b)
    };
    let mut loading = [0; 23];
    loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
    host.packet(99, &loading).unwrap();
    loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
    guest.packet(99, &loading).unwrap();
    // Drain loading batches before testing co-op death outcomes.
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}
    {
        let mut r = shared.lock().unwrap();
        let dead_at = Instant::now() - Duration::from_secs(10);
        for (subtype, tick, at) in [(17, 1, dead_at - Duration::from_secs(1)), (19, 2, dead_at)] {
            let report = Report {
                subtype,
                slot: 0,
                tick,
                digest: format!("a:{subtype}:{tick}"),
                forward: None,
            };
            assert!(
                r.model
                    .members
                    .get_mut(&a.identity)
                    .unwrap()
                    .life
                    .apply(0, &report, at, None)
                    .accepted
            );
        }
    }
    // Only one co-op player dead: round stays armed and emits no 175.
    host.tick().unwrap();
    assert!(matches!(
        shared.lock().unwrap().model.phase,
        Phase::Armed { .. }
    ));
    assert!(host.inbox.try_recv().is_err());
    assert!(guest.inbox.try_recv().is_err());

    // Kill the second co-op player as well: tick must emit 175 + 180 + 110.
    {
        let mut r = shared.lock().unwrap();
        let dead_at = Instant::now() - Duration::from_secs(10);
        for (subtype, tick, at) in [(17, 3, dead_at - Duration::from_secs(1)), (19, 4, dead_at)] {
            let report = Report {
                subtype,
                slot: 1,
                tick,
                digest: format!("b:{subtype}:{tick}"),
                forward: None,
            };
            assert!(
                r.model
                    .members
                    .get_mut(&b.identity)
                    .unwrap()
                    .life
                    .apply(1, &report, at, None)
                    .accepted
            );
        }
    }
    host.tick().unwrap();
    assert!(matches!(
        shared.lock().unwrap().model.phase,
        Phase::Ending { .. }
    ));
    let mut ops = Vec::new();
    while let Ok(batch) = host.inbox.try_recv() {
        ops.extend(batch.packets.iter().map(|(_, p)| p.opcode));
    }
    assert!(ops.contains(&175), "expected 175 in {ops:?}");
    assert!(ops.contains(&180), "expected 180 in {ops:?}");
    assert!(ops.contains(&110), "expected 110 in {ops:?}");
    shared.lock().unwrap().channels.clear();
}
