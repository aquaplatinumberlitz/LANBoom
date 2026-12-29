use super::*;
fn full() -> Session {
    let mut model = Room::with_capacity(8).unwrap();
    for i in 1..=8 {
        let key = model.enter(i, u64::from(i) + 10, i == 1).unwrap();
        model.setup(key).unwrap();
        if i > 1 {
            model.ready(key).unwrap();
        }
    }
    let (sender, inbox) = mpsc::channel(2);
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
        players: HashMap::new(),
        bodies: HashMap::from([(Template::Join87, vec![0; 7])]),
        channels: HashMap::from([(
            9,
            Channel {
                relay_authority: None,
                endpoint: 0,
                connection: 99,
                sender,
            },
        )]),
        last_visits: HashMap::new(),
        requested: HashSet::new(),
        rostered: HashSet::new(),
        title: b"RustRoom".to_vec(),
        selector: wire::RoomTeamSelector::Manner,
        ready: Reply {
            header: [0; 37],
            opcode: 241,
            payload: vec![],
        },
        ips: HashMap::new(),
        ports: HashMap::new(),
        floor_catalog: pickups::Catalog::default(),
        item_layout: pickups::ItemLayout::KrCompat,
        item_seed: 0,
        rules: RoomRules {
            bomb: rules::BombPolicy::OwnerReports,
            life: rules::LifePolicy::TeamReports,
            result: ResultPolicy::Teams,
            departure: DeparturePolicy::FenceActive,
            teams: TeamPolicy::BalancedManner,
            roster: rules::RoundRoster::Full,
            ninth_admission_probe: true,
            c2_c3: Default::default(),
            map_bomb_cancellation: false,
            life_actions: crate::life_actions::Policy::Disabled,
            item_policy: pickups::Policy::Disabled,
            player_choices: false,
            allow_class_c_characters: false,
            allow_f1e_dynamic_scripts: false,
            slot_allocation: rules::SlotAllocation::LegacyIdentity,
            endpoint: rules::EndpointPolicy::LegacyDirect,
        },
        abort: None,
    }));
    Session {
        shared,
        inbox,
        identity: 9,
        connection: 99,
        last_table238_sent: std::sync::Mutex::new(None),
    }
}
fn join() -> Vec<u8> {
    [
        (1, Width::U16),
        (1, Width::U32),
        (0, Width::U16),
        (1, Width::U8),
        (5, Width::U16),
    ]
    .into_iter()
    .flat_map(|(value, width)| kr_wire::write_uint(value, width).unwrap())
    .collect()
}
#[test]
fn full_probe_error_has_no_membership_slot_round_or_other_recipient_effects() {
    let mut session = full();
    let original: Vec<_> = session
        .shared
        .lock()
        .unwrap()
        .model
        .members
        .values()
        .map(|m| (m.key, m.slot, m.team, m.ready, m.setup))
        .collect();
    for _ in 0..2 {
        let observation = session.packet(82, &join()).unwrap();
        assert_eq!(
            observation.admission_rejection,
            Some("diagnostic_eight_room_full")
        );
        let batch = session.inbox.try_recv().unwrap();
        assert!(session.valid(&batch));
        assert!(matches!(batch.guard, Guard::Lobby { identity: 9, .. }));
        assert_eq!(batch.packets.len(), 1);
        assert_eq!(batch.packets[0].1.opcode, 87);
        assert_eq!(
            read_uint(&batch.packets[0].1.payload, Width::U8).unwrap(),
            2
        );
        let r = session.shared.lock().unwrap();
        assert_eq!(r.model.phase, Phase::Idle);
        assert!(!r.model.members.contains_key(&9));
        assert!(!r.last_visits.contains_key(&9));
        assert!(!r.requested.iter().any(|m| m.identity == 9));
        assert_eq!(
            r.model
                .members
                .values()
                .map(|m| (m.key, m.slot, m.team, m.ready, m.setup))
                .collect::<Vec<_>>(),
            original
        );
    }
    // The negative path must not consume the next round generation.
    let mut r = session.shared.lock().unwrap();
    let host = r.model.members[&1].key;
    assert_eq!(r.model.begin(host).unwrap(), 1);
}
#[test]
fn queue_failure_and_wrong_context_cannot_mutate_the_full_room() {
    let session = full();
    assert!(session.packet(82, &[]).is_err());
    session.packet(82, &join()).unwrap();
    session.packet(82, &join()).unwrap();
    assert!(session.packet(82, &join()).is_err());
    let r = session.shared.lock().unwrap();
    assert_eq!(r.model.phase, Phase::Idle);
    assert_eq!(r.model.members.len(), 8);
    assert!(!r.model.members.contains_key(&9));
    assert!(!r.last_visits.contains_key(&9));
}
#[test]
fn selection_revision_fences_queued_map_even_when_selected_index_returns_to_old_value() {
    let fixture = full();
    let shared = fixture.shared.clone();
    let (sender, inbox) = mpsc::channel(4);
    let key = {
        let mut r = shared.lock().unwrap();
        let key = r.model.members[&1].key;
        r.channels.insert(
            1,
            Channel {
                connection: key.connection,
                sender,
                endpoint: 0,
                relay_authority: None,
            },
        );
        r.map_revision = 1;
        key
    };
    let session = Session {
        shared: shared.clone(),
        inbox,
        identity: 1,
        connection: key.connection,
        last_table238_sent: std::sync::Mutex::new(None),
    };
    let mut old = Runtime::member_batch(key, None, 0, vec![]);
    old.origin = Some((shared.lock().unwrap().scope.clone(), 1, key.connection));
    old.map_revision = Some(1);
    assert!(session.valid(&old));
    {
        let mut r = shared.lock().unwrap();
        r.map_revision = 2;
        r.selected_map = 1;
    }
    assert!(!session.valid(&old));
    {
        let mut r = shared.lock().unwrap();
        r.map_revision = 3;
        r.selected_map = 0;
    }
    assert!(!session.valid(&old)); // Equal map index is not equal selection generation.
    old.map_revision = Some(3);
    assert!(session.valid(&old));
    shared.lock().unwrap().model.leave(key).unwrap();
    assert!(!session.valid(&old));
}
