use super::*;

#[test]
fn monster_departure_transfers_only_live_objects_without_resetting_damage() {
    let shared = registry_foundation_tests::empty(0x68);
    let mut runtime = shared.lock().unwrap();
    let room = &mut runtime.model;
    room.set_player_round();
    room.set_allow_coop_single_team_start(true);
    room.set_emit_f3_spawn_203_204(true);
    let a = room.enter(1, 11, true).unwrap();
    let b = room.enter(2, 22, false).unwrap();
    room.setup(a).unwrap();
    room.setup(b).unwrap();
    room.ready(b).unwrap();
    let round = room.begin(a).unwrap();
    room.ack(a, round).unwrap();
    room.ack(b, round).unwrap();
    let now = Instant::now();
    for (code, map, count, hits) in [
        (774, b"MonWarsBBR".as_slice(), 1u16, 1),
        (501, b"MonGolem01", 22, 1),
        (666, b"MonSnowBear07", 21, 3),
    ] {
        let mut active = runtime.model.clone();
        map_monsters(&mut active, Some((code, map)), 0)
            .unwrap()
            .unwrap();
        for _ in 0..hits {
            active.monster_hit(0, now);
        }
        for leaving in [a, b] {
            let mut next = active.clone();
            next.depart_player(leaving, now).unwrap();
            let batches = runtime.continuing_departure(leaving, &next, round).unwrap();
            assert_eq!(batches.len(), 1);
            let packets = &batches[0].1.packets;
            assert_eq!(packets[0].1.opcode, 170);
            if leaving == b {
                assert_eq!(packets.len(), 1);
                continue;
            }
            let first = u16::from(code != 774);
            assert_eq!(packets.len(), usize::from(count - first) + 1);
            for ((_, packet), id) in packets[1..].iter().zip(first..count) {
                assert_eq!(packet.opcode, 204);
                assert_eq!(packet.payload, f3_delegate_only_204(id, 1).unwrap().payload);
            }
            if code == 774 {
                assert_eq!(next.f3_boss_hp(), Some(crate::room::WARS_HP - 1));
            }
            next.coop_victory = Some(now);
            assert!(monsters::transfer_packets(&next).unwrap().is_empty());
        }
    }
}

#[test]
fn monster_active_roster_and_required_objects() {
    for (code, map, count, first_required) in [
        (536, b"MonPen01".as_slice(), 10, 0),
        (623, b"MonSeal01", 8, 0),
        (737, b"MonTurtle01", 28, 4),
        (666, b"MonSnowBear07", 21, 21),
    ] {
        let mut room = Room::with_allocation(2, crate::rules::SlotAllocation::FirstVacant).unwrap();
        room.set_player_round();
        room.set_allow_coop_single_team_start(true);
        room.set_emit_f3_spawn_203_204(true);
        let host = room.enter(1, 11, true).unwrap();
        let guest = room.enter(2, 22, false).unwrap();
        room.setup(host).unwrap();
        room.setup(guest).unwrap();
        room.ready(guest).unwrap();
        let round = room.begin(host).unwrap();
        room.ack(host, round).unwrap();
        room.ack(guest, round).unwrap();
        let replies = map_monsters(&mut room, Some((code, map)), 1)
            .unwrap()
            .unwrap();
        assert_eq!(replies.len(), usize::from(count));
        for id in 0..count {
            let actual = &replies[usize::from(id)];
            assert_eq!(actual.opcode, 204);
            assert_eq!(actual.payload, f3_delegate_only_204(id, 1).unwrap().payload);
        }
        let now = Instant::now();
        // A live team must lose at the HUD deadline, even if the
        // enemies need multiple hits and no removal was reported.
        let armed = room.armed_at.unwrap();
        let outcome = |seconds| {
            crate::four_results::outcome(&room, armed + std::time::Duration::from_secs(seconds))
        };
        assert_eq!(outcome(120), None);
        assert_eq!(
            outcome(121),
            Some(crate::four_results::Outcome::CoopTimeout),
            "map {code}"
        );
        assert!(!room.monster_hit(count, now));
        if code == 666 {
            // Interleave hits in all three lanes; listeners never take damage.
            for hit in 1..=4 {
                for id in 0..count {
                    let enemy = id % 7 < 5;
                    assert_eq!(
                        room.monster_hit(id, now),
                        enemy && hit == 3,
                        "id {id}, hit {hit}"
                    );
                }
            }
            // Clearing the starting rows does not clear delayed enemies.
            assert!(room.coop_victory.is_none());
            map_monsters(&mut room, Some((code, map)), 1).unwrap();
            assert!(!room.monster_hit(9, now));
            assert!(!room.monster_hit(9, now));
            assert!(room.monster_hit(9, now));
            continue;
        }
        for id in (first_required..count).rev() {
            assert!(room.coop_victory.is_none());
            assert!(room.monster_hit(id, now));
            assert!(!room.monster_hit(id, now));
        }
        assert_eq!(room.coop_victory, Some(now));
        room.reset_for_next_stage(round, 10);
        assert!(room.monsters.is_none());
        assert!(room.coop_victory.is_none());
    }
}

#[test]
fn coop_boss_kill_130_emits_remove205_rank175_victory_and_return180() {
    let shared = registry_foundation_tests::empty(0x68);
    {
        let mut runtime = shared.lock().unwrap();
        runtime.rules.result = ResultPolicy::Players;
        runtime.model.set_player_round();
        runtime.model.set_allow_coop_single_team_start(true);
        runtime.model.set_emit_f3_spawn_203_204(true);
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
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}

    // A live map accepts only the host's observed hit form. Exhausting
    // the diagnostic budget must not discard non-lethal hits.
    let hit = |id, state| {
        wire::f3_pve::MonStateReport129 {
            stage: 0,
            object_id: id,
            state_a: state,
            state_b: 0,
            tail: 0,
            tile_x: 7,
            tile_y: 5,
            owner_slot: 0,
        }
        .encode()
        .unwrap()
    };
    let original = shared.lock().unwrap().model.clone();
    {
        let mut r = shared.lock().unwrap();
        let delegates = map_monsters(&mut r.model, Some((774, b"MonWarsBBR")), 0)
            .unwrap()
            .unwrap();
        assert_eq!(delegates.len(), 1);
        let key = r.model.members[&1].key;
        r.model.observe_f3_spawn_frame(key, 4096).unwrap();
    }
    guest.packet(129, &hit(0, 1)).unwrap();
    host.packet(129, &hit(1, 1)).unwrap();
    host.packet(129, &hit(0, 0)).unwrap();
    assert!(host.inbox.try_recv().is_err());
    assert!(guest.inbox.try_recv().is_err());
    for hp in (1..10).rev() {
        host.packet(129, &hit(0, 1)).unwrap();
        assert_eq!(shared.lock().unwrap().model.f3_boss_hp(), Some(hp));
        for inbox in [&mut host.inbox, &mut guest.inbox] {
            let batch = inbox.try_recv().unwrap();
            assert_eq!(batch.packets.len(), 1);
            let reply = &batch.packets[0].1;
            assert_eq!(reply.opcode, 176);
            let body = &reply.payload;
            assert_eq!(read_uint(&body[..2], Width::U16).unwrap(), 14);
            assert_eq!(read_uint(&body[2..4], Width::U16).unwrap(), 0);
            assert_eq!(read_uint(&body[4..5], Width::U8).unwrap(), 2);
            assert_eq!(read_uint(&body[5..9], Width::U32).unwrap(), u64::from(hp));
            assert_eq!(read_uint(&body[9..13], Width::U32).unwrap(), 1);
            assert_eq!(read_uint(&body[13..], Width::U8).unwrap(), 0);
            assert!(inbox.try_recv().is_err());
        }
    }
    {
        use crate::four_results::{Outcome, outcome};
        let mut r = shared.lock().unwrap();
        let start = r.model.armed_at.unwrap();
        let deadline = start + Duration::from_secs(121);
        let before = deadline - Duration::from_millis(1);
        assert_eq!(outcome(&r.model, before), None);
        assert!(!r.model.monster_hit(0, deadline));
        assert_eq!(outcome(&r.model, deadline), Some(Outcome::CoopTimeout));
        assert!(r.model.monster_hit(0, before));
        assert_eq!(outcome(&r.model, deadline), None);
        assert_eq!(
            outcome(&r.model, deadline + Duration::from_secs(2)),
            Some(Outcome::CoopVictory)
        );
        r.model = original;
    }

    shared.lock().unwrap().model.set_f3_boss_hp(Some(6));
    let dmg130 = wire::f3_pve::MonDamageReport130::new(0, 0, 4, 0)
        .encode()
        .unwrap();
    let obs130 = host.packet(130, &dmg130).unwrap();
    assert!(obs130.f3_monhost.is_some());
    assert_eq!(shared.lock().unwrap().model.f3_boss_hp(), Some(5));
    assert!(host.inbox.try_recv().is_err());
    assert!(guest.inbox.try_recv().is_err());

    let hit129 = wire::f3_pve::MonStateReport129 {
        stage: 0,
        object_id: 0,
        state_a: 0,
        state_b: 0,
        tail: 0,
        tile_x: 6,
        tile_y: 6,
        owner_slot: 0,
    }
    .encode()
    .unwrap();
    for hit in 1..=4 {
        let obs = host.packet(129, &hit129).unwrap();
        assert!(obs.f3_monhost.is_some());
        assert_eq!(shared.lock().unwrap().model.f3_boss_hp(), Some(5 - hit));
        assert!(host.inbox.try_recv().is_err());
        assert!(guest.inbox.try_recv().is_err());
    }
    host.packet(129, &hit129).unwrap();
    {
        let r = shared.lock().unwrap();
        assert_eq!(r.model.f3_boss_hp(), Some(0));
        assert!(r.model.coop_victory.is_some());
    }
    let mut host_ops = Vec::new();
    while let Ok(batch) = host.inbox.try_recv() {
        host_ops.extend(batch.packets);
    }
    let mut guest_ops = Vec::new();
    while let Ok(batch) = guest.inbox.try_recv() {
        guest_ops.extend(batch.packets);
    }
    let expected_205 = wire::f3_pve::RemoveSyncObject205::new(0, 0, 0)
        .encode()
        .unwrap();
    assert!(
        host_ops
            .iter()
            .any(|(l, p)| l == "boss_defeat205" && p.opcode == 205 && p.payload == expected_205)
    );
    assert!(
        guest_ops
            .iter()
            .any(|(l, p)| l == "boss_defeat205" && p.opcode == 205 && p.payload == expected_205)
    );

    // Within 2s grace, tick stays Armed without emitting 175.
    host.tick().unwrap();
    assert!(matches!(
        shared.lock().unwrap().model.phase,
        Phase::Armed { .. }
    ));
    assert!(host.inbox.try_recv().is_err());

    // After 2s grace, tick emits rank175_coop_victory_players (rank 1) + 180 + 110.
    shared.lock().unwrap().model.coop_victory = Some(Instant::now() - Duration::from_secs(3));
    host.tick().unwrap();
    assert!(matches!(
        shared.lock().unwrap().model.phase,
        Phase::Ending { .. }
    ));
    let expected_rank175 = wire::rank175_coop_victory_players(&[(0, 0), (1, 0)], true).unwrap();
    let mut end_packets = Vec::new();
    while let Ok(batch) = host.inbox.try_recv() {
        end_packets.extend(batch.packets);
    }
    let rank175 = end_packets
        .iter()
        .find(|(_, p)| p.opcode == 175)
        .map(|(_, p)| p.payload.clone())
        .expect("expected S->C 175");
    assert_eq!(rank175, expected_rank175);
    assert!(end_packets.iter().any(|(_, p)| p.opcode == 180));
    assert!(end_packets.iter().any(|(_, p)| p.opcode == 110));
    shared.lock().unwrap().channels.clear();
}

#[test]
fn coop_single_team_accepts_direct_monster_death_19_without_trap() {
    let shared = registry_foundation_tests::empty(0x67);
    {
        let mut runtime = shared.lock().unwrap();
        runtime.rules.result = ResultPolicy::Players;
        runtime.rules.life = crate::rules::LifePolicy::TeamReports;
        runtime.rules.allow_f1e_dynamic_scripts = false;
        runtime.model.set_player_round();
        runtime.model.set_allow_coop_single_team_start(true);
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
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}

    // Build a direct monster-contact death (C->S 127 subtype=19, no prior trap=17).
    let mut body = Vec::new();
    for (val, width) in [
        (19u64, Width::U8),
        (0, Width::U8),
        (120, Width::U16),
        (159, Width::U16),
        (500, Width::U32),
        (0, Width::U32),
        (11, Width::U32),
    ] {
        body.extend(kr_wire::write_uint(val, width).unwrap());
    }
    let mut blob = vec![0u8; 11];
    blob[0] = 24;
    blob[1..5].copy_from_slice(&6u32.to_le_bytes());
    body.extend(kr_wire::kr00967::encode_bytes(&blob).unwrap());

    host.packet(127, &body).unwrap();
    assert!(
        shared.lock().unwrap().model.members[&1]
            .life
            .death
            .is_some()
    );
    let mut guest_ops = Vec::new();
    while let Ok(batch) = guest.inbox.try_recv() {
        guest_ops.extend(batch.packets.iter().map(|(_, p)| p.opcode));
    }
    assert!(
        guest_ops.contains(&170),
        "expected forwarded S->C 170 in {guest_ops:?}"
    );
    shared.lock().unwrap().channels.clear();
}

#[test]
fn stage_clear_advances_with_visible_roster_stage2_clock198_bomb_reset_and_death_175() {
    let shared = registry_foundation_tests::empty(0x69);
    {
        let mut runtime = shared.lock().unwrap();
        runtime.rules.result = ResultPolicy::Players;
        runtime.rules.life = crate::rules::LifePolicy::TeamReports;
        runtime.model.set_player_round();
        runtime.model.set_allow_coop_single_team_start(true);
        runtime.model.set_emit_f3_spawn_203_204(true);
        runtime.f2_modes = Some(F2Modes {
            policy: None,
            installed: None,
            diagnostic_coop_room_mode: Some(14),
        });
        let empty_floor = wire::empty_floor582().unwrap();
        runtime.maps = Some(Arc::new(crate::map_profile::Catalog {
            choices: vec![
                crate::map_profile::Choice {
                    code: 774,
                    index: 0,
                    spawn_count: 8,
                    theme_gt1: 0,
                    spawns: Vec::new(),
                    bodies: HashMap::from([(Template::Floor582, empty_floor.clone())]),
                    floor: Default::default(),
                    terrain: None,
                    bomb_cancellation: None,
                },
                crate::map_profile::Choice {
                    code: 501,
                    index: 1,
                    spawn_count: 8,
                    theme_gt1: 0,
                    spawns: Vec::new(),
                    bodies: HashMap::from([(Template::Floor582, empty_floor)]),
                    floor: Default::default(),
                    terrain: None,
                    bomb_cancellation: None,
                },
            ],
            theme_headers: HashMap::new(),
        }));
        runtime.model.stage_maps = vec![
            crate::f3_stage_progression::StageClearMap {
                map_code: 774,
                boss_object_id: 0,
                boss_hp: 2,
            },
            crate::f3_stage_progression::StageClearMap {
                map_code: 501,
                boss_object_id: 0,
                boss_hp: 2,
            },
        ]
        .into();
        runtime.bodies.extend([
            (Template::Go197, vec![0; 14]),
            (
                Template::Play196,
                wire::f3_pve::stage_clear196(12345, 774).unwrap(),
            ),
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
    let round = {
        let mut r = shared.lock().unwrap();
        let a = r.model.enter(1, 11, true).unwrap();
        let b = r.model.enter(2, 22, false).unwrap();
        r.model.setup(a).unwrap();
        r.model.setup(b).unwrap();
        r.model.choose(a, Some(7), None).unwrap();
        r.model.choose(b, Some(11), None).unwrap();
        r.model.ready(b).unwrap();
        let round = r.model.begin(a).unwrap();
        r.model.stage_clear = Some(StageClearRun {
            round,
            index: 0,
            pending: None,
        });
        round
    };
    let mut loading = [0; 23];
    loading[8..10].copy_from_slice(&kr_wire::write_uint(9001, Width::U16).unwrap());
    host.packet(99, &loading).unwrap();
    loading[8..10].copy_from_slice(&kr_wire::write_uint(9002, Width::U16).unwrap());
    guest.packet(99, &loading).unwrap();
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}

    let key = crate::room::wire_key(round).unwrap();
    let mut bomb_body = Vec::new();
    for (value, width) in [
        (u64::from(key), Width::U32),
        (0, Width::U8),
        (0, Width::U8),
        (0, Width::U32),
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
    assert!(host.packet(118, &bomb_body).unwrap().bomb.unwrap().accepted);
    // Simultaneous placement on the same cell: only the losing
    // client must discard its prediction. A replay of the winner's
    // accepted serial must never cancel the live object.
    shared.lock().unwrap().rules.c2_c3.utilities = true;
    let mut other = bomb_body.clone();
    other[5] = kr_wire::write_uint(1, Width::U8).unwrap()[0];
    other[6..10].copy_from_slice(&kr_wire::write_uint(42, Width::U32).unwrap());
    assert_eq!(
        guest.packet(118, &other).unwrap().bomb.unwrap().reason,
        "occupied_cell"
    );
    assert_eq!(
        host.packet(118, &bomb_body).unwrap().bomb.unwrap().reason,
        "duplicate_serial"
    );
    let mut outputs = [vec![], vec![]];
    for (index, session) in [&mut host, &mut guest].into_iter().enumerate() {
        while let Ok(batch) = session.inbox.try_recv() {
            for (_, reply) in &batch.packets {
                outputs[index].push(reply.opcode);
                if reply.opcode == 160 {
                    assert_eq!(reply.payload.len(), 8);
                    assert_eq!(
                        kr_wire::read_uint(&reply.payload[1..3], Width::U16).unwrap(),
                        1
                    );
                    assert_eq!(
                        kr_wire::read_uint(&reply.payload[3..7], Width::U32).unwrap(),
                        42
                    );
                }
            }
            session.finish(&batch).unwrap();
        }
    }
    assert_eq!(outputs, [vec![159, 158], vec![159, 158, 160]]);

    // Defeat Stage 1 boss (boss_hp = 2) -> advance_stage_clear emits 600 + 196.
    // A load rebuilds the original actors. Only replay departures for absent
    // slots, on the surviving connection, after stage initialization.
    {
        let runtime = shared.lock().unwrap();
        for slot in [0, 1] {
            let mut next = runtime.model.clone();
            let departed = next.members.values().find(|m| m.slot == slot).unwrap().key;
            next.depart_player(departed, Instant::now()).unwrap();
            let destination = next.stage_maps[1];
            let mut effects = Vec::new();
            runtime
                .finish_stage_clear(&mut next, round, destination, &mut effects)
                .unwrap();
            assert_eq!(effects.len(), 3);
            assert!(effects.iter().all(|(id, _)| Some(*id) == next.host));
            let notices: Vec<_> = effects
                .iter()
                .flat_map(|(_, batch)| &batch.packets)
                .filter(|(_, packet)| packet.opcode == 170)
                .collect();
            assert_eq!(notices.len(), 1);
            assert_eq!(notices[0].1.payload, wire::departure170(slot).unwrap());
            assert_eq!(effects[2].1.packets.last().unwrap().1.opcode, 170);
        }
    }
    let hit129 = wire::f3_pve::MonStateReport129 {
        stage: 0,
        object_id: 0,
        state_a: 0,
        state_b: 0,
        tail: 0,
        tile_x: 6,
        tile_y: 6,
        owner_slot: 0,
    }
    .encode()
    .unwrap();
    host.packet(129, &hit129).unwrap();
    host.packet(129, &hit129).unwrap();
    while host.inbox.try_recv().is_ok() {}
    while guest.inbox.try_recv().is_ok() {}
    shared.lock().unwrap().model.coop_victory = Some(Instant::now() - Duration::from_secs(3));
    host.tick().unwrap();

    let host_stage_batch = host.inbox.try_recv().unwrap();
    let guest_stage_batch = guest.inbox.try_recv().unwrap();
    let expected_600 = wire::f3_pve::stage_clear600(
        14,
        key,
        501,
        &[
            wire::f3_pve::StageClearRow {
                slot: 0,
                visibility: 0,
                spawn: 0,
                position: 7,
                team: 0,
                option_a: 0,
                option_b: 0,
                words: [u32::MAX, 0, 0],
            },
            wire::f3_pve::StageClearRow {
                slot: 1,
                visibility: 0,
                spawn: 1,
                position: 11,
                team: 0,
                option_a: 0,
                option_b: 0,
                words: [u32::MAX, 0, 0],
            },
        ],
    )
    .unwrap();
    assert_eq!(host_stage_batch.packets[0].1.opcode, 600);
    assert_eq!(host_stage_batch.packets[0].1.payload, expected_600);
    assert_eq!(host_stage_batch.packets[1].1.opcode, 196);
    assert_eq!(
        host_stage_batch.packets[1].1.payload,
        wire::f3_pve::stage_clear196(key, 501).unwrap()
    );

    host.finish(&host_stage_batch).unwrap();
    guest.finish(&guest_stage_batch).unwrap();
    let ack147 = kr_wire::write_uint(1, Width::U8).unwrap();
    host.packet(147, &ack147).unwrap();
    assert!(host.inbox.try_recv().is_err());
    guest.packet(147, &ack147).unwrap();

    let mut stage2_batches = Vec::new();
    while let Ok(batch) = host.inbox.try_recv() {
        stage2_batches.push(batch);
    }
    assert_eq!(stage2_batches.len(), 3);
    let due0 = stage2_batches[0].due;
    assert_eq!(
        stage2_batches[0]
            .packets
            .iter()
            .map(|(l, p)| (l.as_str(), p.opcode))
            .collect::<Vec<_>>(),
        vec![("stage-floor582", 582)]
    );
    assert_eq!(
        stage2_batches[1]
            .packets
            .iter()
            .map(|(l, p)| (l.as_str(), p.opcode))
            .collect::<Vec<_>>(),
        vec![("stage-clock198", 198)]
    );
    assert_eq!(
        stage2_batches[1].packets[0].1.payload,
        wire::f3_pve::stage_clear198(0, 120_000, 30_000, 0).unwrap()
    );
    assert!(stage2_batches[1].due.duration_since(due0) >= Duration::from_millis(900));
    assert_eq!(stage2_batches[2].packets[0].1.opcode, 204);
    assert!(
        stage2_batches
            .iter()
            .flat_map(|b| &b.packets)
            .all(|(_, p)| p.opcode != 170)
    );
    assert!(stage2_batches[2].due.duration_since(due0) >= Duration::from_millis(1900));
    while guest.inbox.try_recv().is_ok() {}

    // Stage 2 bomb serial 0 is accepted after reset_for_next_stage calls bombs.begin(round).
    assert!(host.packet(118, &bomb_body).unwrap().bomb.unwrap().accepted);
    while let Ok(batch) = host.inbox.try_recv() {
        host.finish(&batch).unwrap();
    }
    while let Ok(batch) = guest.inbox.try_recv() {
        guest.finish(&batch).unwrap();
    }

    // Both players report direct Stage 2 death -> 170, then 175 + 180 + 110 after grace.
    let make_death19 = |slot: u64| {
        let mut body = Vec::new();
        for (val, width) in [
            (19u64, Width::U8),
            (slot, Width::U8),
            (120, Width::U16),
            (159, Width::U16),
            (500, Width::U32),
            (0, Width::U32),
            (11, Width::U32),
        ] {
            body.extend(kr_wire::write_uint(val, width).unwrap());
        }
        let mut blob = vec![0u8; 11];
        blob[0] = 24;
        blob[1..5].copy_from_slice(&6u32.to_le_bytes());
        body.extend(kr_wire::kr00967::encode_bytes(&blob).unwrap());
        body
    };
    host.packet(127, &make_death19(0)).unwrap();
    guest.packet(127, &make_death19(1)).unwrap();
    while let Ok(batch) = host.inbox.try_recv() {
        host.finish(&batch).unwrap();
    }
    while let Ok(batch) = guest.inbox.try_recv() {
        guest.finish(&batch).unwrap();
    }
    {
        let mut r = shared.lock().unwrap();
        let old = Instant::now() - Duration::from_secs(10);
        r.model.last_blast = None;
        for member in r.model.members.values_mut() {
            member.life.death = Some(old);
        }
    }
    host.tick().unwrap();
    let mut end_ops = Vec::new();
    while let Ok(batch) = host.inbox.try_recv() {
        end_ops.extend(batch.packets.into_iter().map(|(_, p)| p.opcode));
    }
    assert!(end_ops.contains(&175), "expected S->C 175 in {end_ops:?}");
    assert!(end_ops.contains(&180), "expected S->C 180 in {end_ops:?}");
    assert!(end_ops.contains(&110), "expected S->C 110 in {end_ops:?}");
    shared.lock().unwrap().channels.clear();
}

#[test]
fn monster_mode_random_map_never_picks_pvp_maps() {
    let shared = registry_foundation_tests::empty(0x69);
    let mut runtime = shared.lock().unwrap();
    let empty_floor = wire::empty_floor582().unwrap();
    let specs: &[(u16, &[u8], u8)] = &[
        (176, b"CaJJ_Wriggle06", 0xf2),
        (328, b"Forest07", 0xa0),
        (774, b"MonWarsBBR", 0x6c),
        (501, b"MonGolem01", 0x6c),
        (94, b"CAhero01", 0x68),
    ];
    let choices = specs
        .iter()
        .enumerate()
        .map(|(i, &(code, name, gt1))| crate::map_profile::Choice {
            code,
            index: i as u32,
            spawn_count: 8,
            theme_gt1: gt1,
            spawns: Vec::new(),
            bodies: HashMap::from([
                (Template::Floor582, empty_floor.clone()),
                (
                    Template::Start121,
                    registry_foundation_tests::synthetic_map_start(code, name, i as u32, 0),
                ),
            ]),
            floor: Default::default(),
            terrain: None,
            bomb_cancellation: None,
        })
        .collect();
    runtime.maps = Some(Arc::new(crate::map_profile::Catalog {
        choices,
        theme_headers: HashMap::from([(100, 0x6c)]),
    }));
    runtime.selected_map = 2; // MonWarsBBR
    for _ in 0..32 {
        let picked = runtime
            .random_waiting_map_for_mode(1, None, Some(14))
            .unwrap();
        assert!(
            matches!(picked, 2..=4),
            "mode=14 general random picked non-monster index {picked}"
        );
        let themed = runtime
            .random_waiting_map_for_mode(1, Some(0x6c), Some(14))
            .unwrap();
        assert_eq!(
            themed, 3,
            "theme 0x6c with MonWarsBBR selected must pick MonGolem01"
        );
        let fallback_pvp_theme = runtime
            .random_waiting_map_for_mode(1, Some(0xa0), Some(14))
            .unwrap();
        assert!(
            matches!(fallback_pvp_theme, 2..=4),
            "mode=14 with PvP theme fell back to non-monster index {fallback_pvp_theme}"
        );
    }
    let pvp = runtime
        .random_waiting_map_for_mode(1, Some(0xf2), Some(0))
        .unwrap();
    assert_eq!(pvp, 0, "mode=0 theme 0xf2 must pick CaJJ_Wriggle06");
}
