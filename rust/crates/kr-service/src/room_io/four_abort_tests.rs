use super::*;
fn runtime() -> (Shared, Vec<Session>, [Membership; 4], u64) {
    let mut model = Room::with_capacity(4).unwrap();
    let keys = std::array::from_fn(|i| {
        let k = model.enter(i as u32 + 1, i as u64 + 11, i == 0).unwrap();
        model.setup(k).unwrap();
        if i > 0 {
            model.ready(k).unwrap();
        }
        k
    });
    let round = model.begin(keys[0]).unwrap();
    for key in keys {
        model.ack(key, round).unwrap();
    }
    let mut channels = HashMap::new();
    let mut inboxes = Vec::new();
    let mut packets = HashMap::new();
    let packet = |opcode, payload| Reply {
        header: [0; 37],
        opcode,
        payload,
    };
    packets.insert("start".into(), packet(121, vec![]));
    for (i, key) in keys.iter().enumerate() {
        let mut body = vec![0; 204];
        body[1..5].copy_from_slice(&kr_wire::write_uint(key.identity as u64, Width::U32).unwrap());
        body[12..16].copy_from_slice(&kr_wire::write_uint(0, Width::U32).unwrap());
        packets.insert(
            legacy_player_alias(key.identity).unwrap().into(),
            packet(106, body),
        );
        let (sender, inbox) = mpsc::channel(8);
        channels.insert(
            key.identity,
            Channel {
                relay_authority: None,
                endpoint: 0,
                connection: key.connection,
                sender,
            },
        );
        inboxes.push((i, inbox));
    }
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
        channels,
        last_visits: HashMap::new(),
        requested: keys.into_iter().collect(),
        rostered: HashSet::new(),
        title: b"AbortRoom".to_vec(),
        selector: wire::RoomTeamSelector::Manner,
        ready: packet(241, vec![]),
        ips: HashMap::new(),
        ports: HashMap::new(),
        floor_catalog: pickups::Catalog::default(),
        item_layout: pickups::ItemLayout::KrCompat,
        item_seed: 0,
        rules: RoomRules {
            bomb: rules::BombPolicy::OwnerReports,
            life: rules::LifePolicy::TeamReports,
            result: ResultPolicy::Teams,
            departure: DeparturePolicy::UnrankedReturn,
            ..RoomRules::default()
        },
        abort: None,
    }));
    let sessions = inboxes
        .into_iter()
        .map(|(i, inbox)| Session {
            shared: shared.clone(),
            inbox,
            identity: keys[i].identity,
            connection: keys[i].connection,
            last_table238_sent: std::sync::Mutex::new(None),
        })
        .collect();
    (shared, sessions, keys, round)
}
fn zero() -> Vec<u8> {
    kr_wire::write_uint(0, Width::U32).unwrap()
}
#[test]
fn unranked_recovery_requires_three_post_write_setups_then_all_refresh_completions() {
    let (shared, mut sessions, keys, round) = runtime();
    let queued = Runtime::member_batch(keys[1], Some(round), 6000, vec![]);
    {
        let mut runtime = shared.lock().unwrap();
        let next = runtime.model.clone();
        runtime
            .publish(next, vec![(keys[1].identity, queued)])
            .unwrap();
    }
    let old = sessions[1].inbox.try_recv().unwrap();
    assert!(sessions[1].valid(&old));
    shared.lock().unwrap().detach(1, keys[0].connection);
    assert!(!sessions[1].valid(&old));
    let mut returns = Vec::new();
    for s in &mut sessions[1..] {
        let b = s.inbox.try_recv().unwrap();
        assert_eq!(
            b.packets.iter().map(|p| p.1.opcode).collect::<Vec<_>>(),
            vec![180]
        );
        assert!(s.valid(&b));
        assert!(s.packet(585, &zero()).is_err()); // cannot set up before actual write
        s.finish(&b).unwrap();
        assert!(s.finish(&b).is_err());
        returns.push(b);
    }
    for s in &sessions[1..3] {
        s.packet(585, &zero()).unwrap();
    }
    sessions[1].packet(585, &zero()).unwrap();
    sessions[1].tick().unwrap();
    for s in &mut sessions[1..] {
        assert!(s.inbox.try_recv().is_err());
    }
    sessions[3].packet(585, &zero()).unwrap();
    sessions[1].tick().unwrap();
    let mut refresh = Vec::new();
    for s in &mut sessions[1..] {
        let b = s.inbox.try_recv().unwrap();
        assert_eq!(
            b.packets.iter().map(|p| p.1.opcode).collect::<Vec<_>>(),
            vec![107, 110, 110, 110]
        );
        assert!(s.valid(&b));
        refresh.push(b);
    }
    sessions[1].tick().unwrap();
    for s in &mut sessions[1..] {
        assert!(s.inbox.try_recv().is_err());
    }
    for (s, b) in sessions[1..3].iter().zip(&refresh[..2]) {
        s.finish(b).unwrap();
    }
    assert!(matches!(
        shared.lock().unwrap().model.phase,
        Phase::Ending { .. }
    ));
    sessions[3].finish(&refresh[2]).unwrap();
    let mut r = shared.lock().unwrap();
    assert_eq!(r.model.phase, Phase::Idle);
    assert_eq!(r.model.host, Some(2));
    assert!(r.abort.as_ref().unwrap().completed);
    assert!(r.model.enter(1, 900, false).is_err()); // sealed, no replacement/restart
    assert!(r.model.begin(keys[1]).is_err());
    assert!(!r.model.deliverable(keys[1], Some(round)));
    r.channels.clear();
    drop(r);
    assert!(!sessions[1].valid(&returns[0]));
}
#[test]
fn abort_refresh_queue_failure_does_not_partially_publish_or_consume_barrier() {
    let (shared, mut sessions, keys, _) = runtime();
    shared.lock().unwrap().detach(4, keys[3].connection);
    for s in &mut sessions[..3] {
        let b = s.inbox.try_recv().unwrap();
        s.finish(&b).unwrap();
        s.packet(585, &zero()).unwrap();
    }
    // Fill exactly one recipient; other two must receive no partial cleanup.
    let mut r = shared.lock().unwrap();
    for _ in 0..8 {
        let b = Runtime::member_batch(keys[2], None, 0, vec![]);
        r.channels[&3]
            .sender
            .try_send(b)
            .unwrap_or_else(|_| panic!("fill queue"));
    }
    assert!(r.abort_refresh().is_err());
    assert!(!r.abort.as_ref().unwrap().refresh_queued);
    drop(r);
    assert!(sessions[0].inbox.try_recv().is_err());
    assert!(sessions[1].inbox.try_recv().is_err());
    for _ in 0..8 {
        sessions[2].inbox.try_recv().unwrap();
    }
    sessions[0].tick().unwrap();
    for s in &mut sessions[..3] {
        assert_eq!(s.inbox.try_recv().unwrap().packets.len(), 4);
    }
    shared.lock().unwrap().channels.clear();
}
#[test]
fn second_loss_during_unranked_recovery_invalidates_all_pending_work() {
    let (shared, mut sessions, keys, _) = runtime();
    shared.lock().unwrap().detach(4, keys[3].connection);
    let pending = sessions[0].inbox.try_recv().unwrap();
    assert!(sessions[0].valid(&pending));
    shared.lock().unwrap().detach(2, keys[1].connection);
    assert!(!sessions[0].valid(&pending));
    let r = shared.lock().unwrap();
    assert!(r.channels.is_empty());
    assert_eq!(r.abort.as_ref().unwrap().departed.key, keys[3]);
    assert!(!r.abort.as_ref().unwrap().completed);
}
