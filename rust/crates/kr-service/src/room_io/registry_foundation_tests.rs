use super::*;
use crate::room_registry::{Registry, RoomId, RoomKey};
pub(crate) fn empty(marker: u8) -> Shared {
    Arc::new(Mutex::new(Runtime {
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
        bodies: HashMap::from([(Template::Table238, vec![marker])]),
        channels: HashMap::new(),
        last_visits: HashMap::new(),
        requested: HashSet::new(),
        rostered: HashSet::new(),
        title: b"ProbeRoom".to_vec(),
        selector: wire::RoomTeamSelector::Free,
        ready: packet(241, vec![]),
        ips: HashMap::new(),
        ports: HashMap::new(),
        floor_catalog: pickups::Catalog::default(),
        item_layout: pickups::ItemLayout::KrCompat,
        item_seed: 0,
        rules: RoomRules::default(),
        abort: None,
    }))
}
/// Selection/return regression fixture only; no native gameplay oracle.
pub(crate) fn selection_prototype() -> Shared {
    let shared = empty(0x77);
    {
        let mut runtime = shared.lock().unwrap();
        runtime.bodies.insert(
            Template::Listing91,
            wire::listing91_from_rows(&[wire::ListingRow {
                session: 1,
                room_id: 1,
                title: b"Template".to_vec(),
                opaque: [0; 22],
            }])
            .unwrap(),
        );
        // Existing measured success envelopes; opaque bytes remain zero.
        runtime.bodies.insert(
            Template::Create86,
            vec![
                0x5a, 0xa5, 0x68, 0x96, 0xca, 0x53, 0x95, 0x5a, 0x5a, 0x5a, 0x5a,
            ],
        );
        runtime.bodies.insert(
            Template::Join87,
            vec![0x5a, 0x5a, 0xa5, 0x68, 0x5a, 0x5a, 0x5a],
        );
    }
    shared
}
pub(crate) fn local_setup_prototype() -> Shared {
    let shared = selection_prototype();
    let mut runtime = shared.lock().unwrap();
    let template = crate::account_bridge::local::native::fixtures::PLAYER;
    let body = (0..template.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&template[i..i + 2], 16).unwrap())
        .collect();
    runtime.players.insert(1, packet(106, body));
    runtime.bodies.insert(Template::Map117, vec![0x5a]);
    drop(runtime);
    shared
}
fn synthetic_start() -> Vec<u8> {
    synthetic_start_for(b"ExVillage01", 0, 0)
}
fn synthetic_start_for(name: &[u8], index: u32, roomtype: u8) -> Vec<u8> {
    synthetic_map_start(0, name, index, roomtype)
}
pub(super) fn synthetic_map_start(code: u16, name: &[u8], index: u32, roomtype: u8) -> Vec<u8> {
    let name_end = 32 + name.len();
    let rows = name_end + 11;
    let mut stream = vec![0; rows + 26 * 8];
    stream[0] = 24;
    let size = stream.len();
    stream[1..5].copy_from_slice(&((size - 5) as u32).to_le_bytes());
    stream[26..28].copy_from_slice(&code.to_le_bytes());
    stream[28..32].copy_from_slice(&(name.len() as u32).to_le_bytes());
    stream[32..name_end].copy_from_slice(name);
    stream[name_end..name_end + 4].copy_from_slice(&index.to_le_bytes());
    stream[name_end + 4] = roomtype;
    stream[rows - 5] = 8;
    for slot in 0..8 {
        let at = rows + 26 * slot;
        stream[at] = slot as u8;
        stream[at + 2] = slot as u8;
        stream[at + 3..at + 5].copy_from_slice(&(slot as u16).to_le_bytes());
        stream[at + 5] = (slot % 2) as u8;
        stream[at + 8] = 255;
        stream[at + 13..at + 17].fill(255);
    }
    let mut start = kr_wire::write_uint(0, Width::U8).unwrap();
    start.extend(kr_wire::write_uint(size as u64, Width::U32).unwrap());
    start.extend(wire::encode_bytes(&stream).unwrap());
    start.extend([0; 18]);
    start
}
pub(crate) fn f2_prototype(config: serde_json::Value, index: u32, roomtype: u8) -> Shared {
    let shared = selection_prototype();
    let mut r = shared.lock().unwrap();
    let cfg: Config = serde_json::from_value(serde_json::json!({
        "title": "Template", "packets": {}, "f2_modes": config
    }))
    .unwrap();
    r.f2_modes = cfg.load_room_modes().unwrap();
    let mut map = kr_wire::write_uint(0, Width::U16).unwrap();
    map.extend(kr_wire::write_uint(0, Width::U16).unwrap());
    map.extend(kr_wire::write_uint(3, Width::U32).unwrap());
    r.bodies.insert(Template::Map117, map);
    let start = wire::start121_duel(&synthetic_start_for(b"Factory07", index, roomtype)).unwrap();
    r.bodies.insert(Template::Start121, start);
    r.bodies.insert(Template::Floor582, vec![0x5a]);
    drop(r);
    shared
}
pub(crate) fn f2_runtime_prototype(config: serde_json::Value) -> Shared {
    let shared = f2_prototype(config, 3, 0);
    let mut r = shared.lock().unwrap();
    r.model = Room::with_capacity(4).unwrap();
    r.bodies
        .insert(Template::Start121, synthetic_start_for(b"Factory07", 3, 0));
    for (key, body) in [
        (Template::Go197, vec![0; 14]),
        (Template::Play196, vec![0; 7]),
        (Template::Peer153, vec![0; 35]),
    ] {
        r.bodies.insert(key, body);
    }
    drop(r);
    shared
}
pub(crate) fn ready_roster(shared: &Shared) {
    let mut r = shared.lock().unwrap();
    let keys: Vec<_> = r.model.members.values().map(|m| m.key).collect();
    for key in keys {
        r.model.setup(key).unwrap();
        if r.model.host != Some(key.identity) {
            r.model.ready(key).unwrap();
        }
    }
}
pub(crate) fn fill_recipient_queue(shared: &Shared, slot: u8) -> usize {
    let r = shared.lock().unwrap();
    let m = r.model.members.values().find(|m| m.slot == slot).unwrap();
    let sender = &r.channels[&m.key.identity].sender;
    let capacity = sender.capacity();
    for _ in 0..capacity {
        sender
            .try_send(Runtime::member_batch(m.key, None, 0, vec![]))
            .unwrap();
    }
    capacity
}
#[test]
fn room_start_dispatch_checks_the_selected_tuple_and_roomtype_before_any_publication() {
    use serde_json::json;
    let visibility = json!({"visible_map_groups": ["LadderMapGroup"]});
    for (cfg, index, roomtype, rejection) in [
        (visibility.clone(), 3, 0, None),
        (
            visibility.clone(),
            4,
            0,
            Some("start_map_selection_mismatch"),
        ),
        (visibility, 3, 1, Some("start_roomtype_unmeasured")),
        (
            json!({"visible_map_groups": ["LadderMapGroup"], "create_overrides": {"free": "ladder"}}),
            3,
            0,
            Some("f2_start_dispatch_unmeasured"),
        ),
        (serde_json::Value::Null, 3, 0, None),
    ] {
        let shared = f2_prototype(cfg, index, roomtype);
        let mut a = Session::open(&shared, 1, 11).unwrap();
        let mut b = Session::open(&shared, 2, 22).unwrap();
        let start = {
            // Seed the roster directly to test the Start guard even if
            // an F2 preset slips past the separate create guard.
            let mut r = shared.lock().unwrap();
            let host = r.model.enter(1, 11, true).unwrap();
            let guest = r.model.enter(2, 22, false).unwrap();
            r.model.setup(host).unwrap();
            r.model.setup(guest).unwrap();
            r.model.ready(guest).unwrap();
            r.body(Template::Start121).to_vec()
        };
        assert_eq!(a.packet(104, &[0; 20]).unwrap().start_rejection, rejection);
        let r = shared.lock().unwrap();
        if rejection.is_some() {
            assert_eq!(r.model.phase, Phase::Idle);
            assert_eq!(r.model.round_generation(), 0);
            assert!(r.model.members[&2].ready);
            assert!(a.inbox.try_recv().is_err() && b.inbox.try_recv().is_err());
        } else {
            assert!(matches!(r.model.phase, Phase::Loading { .. }));
            for inbox in [&mut a.inbox, &mut b.inbox] {
                let batch = inbox.try_recv().unwrap();
                assert_eq!(batch.packets[1].1.opcode, 121);
                let expected = wire::start121_map_component(&start).unwrap();
                assert_eq!(batch.packets[1].1.payload, expected);
            }
        }
    }
}
/// Synthetic packet fixture for exercising the real TLS/SQLite round
/// adapter. It is not a native room or gameplay oracle.
pub(crate) fn player_round_prototype() -> Shared {
    let shared = local_setup_prototype();
    {
        let mut runtime = shared.lock().unwrap();
        runtime.rules.endpoint = rules::EndpointPolicy::AuthenticatedRelay;
        runtime.bodies.insert(Template::Start121, synthetic_start());
        for (key, body) in [
            (Template::Floor582, vec![0x5a]),
            (Template::Go197, vec![0; 14]),
            (Template::Play196, vec![0; 7]),
            (Template::Peer153, vec![0; 35]),
        ] {
            runtime.bodies.insert(key, body);
        }
    }
    shared
}
pub(crate) fn player_round_prototype_8() -> Shared {
    let shared = player_round_prototype();
    {
        let mut r = shared.lock().unwrap();
        r.model = Room::with_allocation(8, rules::SlotAllocation::FirstVacant).unwrap();
        r.rules.c2_c3.utilities = true;
    }
    shared
}
#[test]
fn retired_recipient_channels_still_cleanup_exact_members_without_removing_replacements() {
    let shared = empty(0x77);
    let a = Session::open(&shared, 1, 11).unwrap();
    let b = Session::open(&shared, 2, 22).unwrap();
    {
        let mut runtime = shared.lock().unwrap();
        runtime.model.enter(1, 11, true).unwrap();
        runtime.model.enter(2, 22, false).unwrap();
        // Existing fail-closed publication paths retire recipient channels.
        runtime.channels.clear();
        runtime.detach(1, 99);
        assert_eq!(runtime.model.members.len(), 2);
    }
    assert!(!a.channel_current() && !b.channel_current());
    drop(a);
    drop(b);
    assert!(removable(&shared));
    let replacement = Session::open(&shared, 1, 33).unwrap();
    let key = shared.lock().unwrap().model.enter(1, 33, true).unwrap();
    shared.lock().unwrap().detach(1, 11);
    assert!(replacement.channel_current());
    assert!(shared.lock().unwrap().model.current(key));
    drop(replacement);
    assert!(removable(&shared));
}
#[test]
fn managed_team_config_rejects_unmeasured_modes_limits_and_teams_before_serving() {
    let prototype = empty(0x77);
    let start = synthetic_start();
    {
        let mut source = prototype.lock().unwrap();
        source.model = Room::with_allocation(8, rules::SlotAllocation::FirstVacant).unwrap();
        source.bodies.insert(Template::Start121, start);
    }
    let mut cfg = ManagedRoundConfig {
        mode: ManagedRoundMode::Teams,
        teams: vec![0, 1, 0, 1],
        battle: None,
        initial_bomb_capacity: vec![1, 2, 1, 1],
    };
    let accepted = load_managed_round(&cfg, &prototype).unwrap();
    assert_eq!(accepted.rules.roster, rules::RoundRoster::Contiguous(4));
    assert_eq!(accepted.rules.departure, DeparturePolicy::FenceActive);
    assert_eq!(accepted.initial_bomb_capacity, [1, 2, 1, 1]);
    cfg.initial_bomb_capacity[1] = 1;
    assert!(load_managed_round(&cfg, &prototype).is_err());
    cfg.initial_bomb_capacity[1] = 2;
    cfg.teams[1] = 0;
    assert!(load_managed_round(&cfg, &prototype).is_err());
    cfg.teams[1] = 1;
    cfg.mode = ManagedRoundMode::Duel;
    assert!(load_managed_round(&cfg, &prototype).is_err());
    cfg.mode = ManagedRoundMode::Teams;
    cfg.battle = Some(BattleConfig {
        mode: "post_blast_untrapped_drained".into(),
        packets: HashMap::new(),
    });
    assert!(load_managed_round(&cfg, &prototype).is_err());
    cfg.battle = None;
    for count in [0, 1, 3, 5, 9] {
        cfg.teams = (0..count).map(|slot| (slot % 2) as u8).collect();
        cfg.initial_bomb_capacity = rules::default_bomb_capacity(count);
        assert!(load_managed_round(&cfg, &prototype).is_err());
    }
    assert!(prototype.lock().unwrap().model.members.is_empty());
    assert_eq!(prototype.lock().unwrap().model.phase, Phase::Idle);
}
#[test]
fn registry_routes_actual_session_queues_without_cross_room_recipients() {
    let mut rooms = Registry::default();
    let alpha = rooms.insert(1, RoomId(101), empty(0xa1)).unwrap();
    let beta = rooms.insert(2, RoomId(202), empty(0xb2)).unwrap();
    let selected = rooms.selection(1, RoomId(101)).unwrap();
    let mut a = Session::open(rooms.get(selected).unwrap(), 1, 11).unwrap();
    let mut b = Session::open(rooms.get(beta).unwrap(), 2, 22).unwrap();
    a.packet(528, &[]).unwrap();
    let first = a.inbox.try_recv().unwrap();
    assert!(a.valid(&first));
    assert_eq!(first.packets[0].1.opcode, 238);
    assert_eq!(first.packets[0].1.payload, vec![0xa1]);
    assert!(b.inbox.try_recv().is_err());
    b.packet(528, &[]).unwrap();
    let second = b.inbox.try_recv().unwrap();
    assert!(b.valid(&second));
    assert_eq!(second.packets[0].1.payload, vec![0xb2]);
    assert!(a.inbox.try_recv().is_err());
    assert!(rooms.selection(1, RoomId(202)).is_err());
    assert!(
        rooms
            .get(RoomKey {
                generation: beta.generation + 1,
                ..beta
            })
            .is_err()
    );
    assert!(a.inbox.try_recv().is_err() && b.inbox.try_recv().is_err());
    drop(a);
    assert!(
        rooms
            .get(alpha)
            .unwrap()
            .lock()
            .unwrap()
            .channels
            .is_empty()
    );
    assert_eq!(rooms.get(beta).unwrap().lock().unwrap().channels.len(), 1);
    b.packet(528, &[]).unwrap();
    assert_eq!(b.inbox.try_recv().unwrap().packets[0].1.payload, vec![0xb2]);
}
#[test]
fn native_duel_burst167_is_bounded_observation_without_ack_or_world_effect() {
    let shared = empty(0x71);
    let mut session = Session::open(&shared, 70000, 11).unwrap();
    let peer = Session::open(&shared, 42, 22).unwrap();
    let round = {
        let mut runtime = shared.lock().unwrap();
        runtime.public_key = Some(RoomKey {
            session: 1,
            id: RoomId(7),
            generation: 1,
        });
        runtime.managed_round = Some(Arc::new(ManagedRound {
            characters: None,
            bodies: HashMap::new(),
            initial_bomb_capacity: vec![1, 2],
            rules: RoomRules::default(),
            limits: rules::ReportLimits::measured(2).unwrap(),
        }));
        runtime.rules.roster = rules::RoundRoster::Contiguous(2);
        runtime.model = Room::with_allocation(4, rules::SlotAllocation::FirstVacant).unwrap();
        runtime.model.round_roster = rules::RoundRoster::Contiguous(2);
        let a = runtime.model.enter(70000, 11, true).unwrap();
        let b = runtime.model.enter(42, 22, false).unwrap();
        runtime.model.setup(a).unwrap();
        runtime.model.setup(b).unwrap();
        runtime.model.ready(b).unwrap();
        let round = runtime.model.begin(a).unwrap();
        runtime.model.ack(a, round).unwrap();
        runtime.model.ack(b, round).unwrap();
        round
    };
    assert!(session.packet(167, &[0; 21]).is_err());
    for index in 0..64 {
        let body = vec![0; [12, 22, 42][index % 3]];
        session.packet(167, &body).unwrap();
    }
    assert!(session.packet(167, &[0; 42]).is_err());
    assert_eq!(shared.lock().unwrap().model.phase, Phase::Armed { round });
    assert!(!shared.lock().unwrap().model.bombs.pending());
    assert!(session.inbox.try_recv().is_err());
    assert!(peer.inbox.is_empty());
    // Avoid exercising unrelated departure fixture construction on drop.
    shared.lock().unwrap().channels.clear();
}
#[test]
fn full_actual_recipient_queue_in_one_room_does_not_charge_other_room_queue() {
    let mut rooms = Registry::default();
    let alpha = rooms.insert(1, RoomId(101), empty(0xa1)).unwrap();
    let beta = rooms.insert(2, RoomId(202), empty(0xb2)).unwrap();
    let mut a = Session::open(rooms.get(alpha).unwrap(), 1, 11).unwrap();
    let mut b = Session::open(rooms.get(beta).unwrap(), 2, 22).unwrap();
    let capacity = rules::recipient_queue(2);
    for _ in 0..capacity {
        a.packet(528, &[]).unwrap();
    }
    assert!(a.packet(528, &[]).is_err());
    assert_eq!(a.inbox.len(), capacity);
    assert!(b.inbox.try_recv().is_err());
    b.packet(528, &[]).unwrap();
    assert_eq!(b.inbox.try_recv().unwrap().packets[0].1.payload, vec![0xb2]);
    for _ in 0..capacity {
        assert_eq!(a.inbox.try_recv().unwrap().packets[0].1.payload, vec![0xa1]);
    }
    assert!(a.inbox.try_recv().is_err());
    a.packet(528, &[]).unwrap();
    assert_eq!(a.inbox.try_recv().unwrap().packets[0].1.payload, vec![0xa1]);
}
#[test]
fn registry_retirement_rejects_live_channel_and_keeps_queued_recipient_valid() {
    let mut rooms = Registry::default();
    let alpha = rooms.insert(1, RoomId(101), empty(0xa1)).unwrap();
    let beta = rooms.insert(2, RoomId(202), empty(0xb2)).unwrap();
    let mut a = Session::open(rooms.get(alpha).unwrap(), 1, 11).unwrap();
    let mut b = Session::open(rooms.get(beta).unwrap(), 2, 22).unwrap();
    a.packet(528, &[]).unwrap();
    let can_retire = |shared: &Shared| {
        let room = shared.lock().unwrap();
        room.channels.is_empty()
            && room.model.members.is_empty()
            && room.model.phase == Phase::Idle
            && !room.model.bombs.pending()
    };
    assert!(rooms.remove_if(alpha, can_retire).is_err());
    let queued = a.inbox.try_recv().unwrap();
    assert!(a.valid(&queued));
    assert_eq!(queued.packets[0].1.payload, vec![0xa1]);
    assert_eq!(rooms.selection(1, RoomId(101)).unwrap(), alpha);
    drop(a);
    let retired = rooms.remove_if(alpha, can_retire).unwrap();
    assert!(retired.lock().unwrap().channels.is_empty());
    assert!(rooms.get(alpha).is_err());
    assert!(rooms.selection(1, RoomId(101)).is_err());
    assert!(rooms.insert(1, RoomId(101), empty(0xa3)).is_err());
    let replacement = rooms.insert(1, RoomId(303), empty(0xa3)).unwrap();
    assert!(replacement.generation > alpha.generation);
    assert!(rooms.get(alpha).is_err());
    let mut replacement_session = Session::open(rooms.get(replacement).unwrap(), 1, 33).unwrap();
    replacement_session.packet(528, &[]).unwrap();
    assert_eq!(
        replacement_session.inbox.try_recv().unwrap().packets[0]
            .1
            .payload,
        vec![0xa3]
    );
    assert!(!replacement_session.valid(&queued));
    assert!(b.inbox.try_recv().is_err());
    b.packet(528, &[]).unwrap();
    assert_eq!(b.inbox.try_recv().unwrap().packets[0].1.payload, vec![0xb2]);
}
#[test]
fn registry_listing_uses_current_room_titles_and_keys_with_no_cross_room_state() {
    let mut rooms = Registry::default();
    let alpha = empty(0xa1);
    let beta = empty(0xb2);
    let template = wire::listing91_from_rows(&[wire::ListingRow {
        session: 1,
        room_id: 1,
        title: b"Template".to_vec(),
        opaque: [0x17; 22],
    }])
    .unwrap();
    for shared in [&alpha, &beta] {
        shared
            .lock()
            .unwrap()
            .bodies
            .insert(Template::Listing91, template.clone());
    }
    alpha.lock().unwrap().title = b"RoomAlpha".to_vec();
    beta.lock().unwrap().title = b"RoomBeta".to_vec();
    let a = rooms.insert(1, RoomId(101), alpha.clone()).unwrap();
    let b = rooms.insert(2, RoomId(202), beta.clone()).unwrap();
    let rows = wire::listing91_parse_rows(&rooms.listing91().unwrap()).unwrap();
    assert_eq!(
        (rows[0].session, rows[0].room_id, rows[0].title.as_slice()),
        (1, 101, b"RoomAlpha".as_slice())
    );
    assert_eq!(
        (rows[1].session, rows[1].room_id, rows[1].title.as_slice()),
        (2, 202, b"RoomBeta".as_slice())
    );
    assert_eq!(rows[0].opaque, [0x17; 22]);
    assert_eq!(rows[1].opaque, [0x17; 22]);
    beta.lock().unwrap().title = b"RoomGamma".to_vec();
    let updated = wire::listing91_parse_rows(&rooms.listing91().unwrap()).unwrap();
    assert_eq!(updated[0], rows[0]);
    assert_eq!(updated[1].title, b"RoomGamma");
    rooms
        .remove_if(b, |shared| shared.lock().unwrap().channels.is_empty())
        .unwrap();
    let remaining = wire::listing91_parse_rows(&rooms.listing91().unwrap()).unwrap();
    assert_eq!(remaining, vec![rows[0].clone()]);
    assert_eq!(rooms.selection(1, RoomId(101)).unwrap(), a);
    rooms
        .remove_if(a, |shared| shared.lock().unwrap().channels.is_empty())
        .unwrap();
    assert!(
        wire::listing91_parse_rows(&rooms.listing91().unwrap())
            .unwrap()
            .is_empty()
    );
}
#[test]
fn managed_forks_have_fresh_scopes_visits_and_vacant_slots() {
    let prototype = empty(0x77);
    let a_key = RoomKey {
        session: 1,
        id: RoomId(1),
        generation: 1,
    };
    let b_key = RoomKey {
        session: 2,
        id: RoomId(2),
        generation: 2,
    };
    let epochs = Arc::new(crate::round_epochs::RoundEpochs::default());
    let a = fork(&prototype, a_key, epochs.clone(), None, false, None).unwrap();
    let b = fork(&prototype, b_key, epochs.clone(), None, false, None).unwrap();
    let mut old = Session::open(&a, 3, 33).unwrap();
    old.packet(528, &[]).unwrap();
    let batch = old.inbox.try_recv().unwrap();
    assert!(old.valid(&batch));
    assert!(!removable(&a));
    assert!(fork(&a, b_key, epochs, None, false, None).is_err());
    let new = Session::open(&b, 3, 33).unwrap();
    assert!(!new.valid(&batch));
    assert!(new.packet(104, &[0; 20]).is_err());
    {
        let mut r = b.lock().unwrap();
        let member = r.model.enter(3, 33, true).unwrap();
        assert_eq!(r.model.members[&3].slot, 0);
        assert!(r.model.current(member));
    }
    assert!(new.packet(96, &[0; 6]).is_ok());
    assert!(new.packet(266, &[0; 12]).is_ok());
    assert!(new.packet(96, &[0; 5]).is_err());
    assert!(new.packet(266, &[0; 13]).is_err());
    assert!(new.packet(104, &[0; 20]).is_err());
    drop(new);
    assert!(removable(&b));
    drop(old);
    assert!(removable(&a));
    assert!(removable(&prototype));
    assert!(!Arc::ptr_eq(
        &a.lock().unwrap().scope,
        &b.lock().unwrap().scope
    ));
}
#[test]
fn class_c_auto_reset_allows_ending_phase_and_guards_armed_or_disabled() {
    let mut room = crate::room::Room::default();
    let member_key = room.enter(1, 10, true).unwrap();
    room.members.get_mut(&1).unwrap().character = Some(4000);
    let _ = member_key;
    let member = &room.members[&1];
    let allowed_rules = rules::RoomRules {
        allow_class_c_characters: true,
        ..Default::default()
    };
    let disabled_rules = rules::RoomRules::default();
    let ending = Phase::Ending {
        round: 1,
        refreshed: std::collections::BTreeSet::new(),
    };
    let armed = Phase::Armed { round: 1 };
    assert!(Session::is_class_c_auto_reset(
        &allowed_rules,
        &Phase::Idle,
        member,
        0
    ));
    assert!(Session::is_class_c_auto_reset(
        &allowed_rules,
        &ending,
        member,
        0
    ));
    assert!(!Session::is_class_c_auto_reset(
        &allowed_rules,
        &armed,
        member,
        0
    ));
    assert!(!Session::is_class_c_auto_reset(
        &disabled_rules,
        &ending,
        member,
        0
    ));
}
