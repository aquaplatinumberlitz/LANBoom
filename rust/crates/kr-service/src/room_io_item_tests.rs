//! Synthetic integration of current-roster basic-item policy; not native acceptance.
use super::*;
use crate::rules::{LifePolicy, RoundRoster, SlotAllocation};
use kr_wire::write_uint;
use std::collections::BTreeMap;
fn bytes(s: &str) -> Vec<u8> {
    s.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|x| u8::from_str_radix(std::str::from_utf8(x).unwrap(), 16).unwrap())
        .collect()
}
// Exact CP239 catalog body from the retained independently captured profile.
const FLOOR: &str =
    "96ca53bf96ca768d96cb539596ca538496c8509196c8539596ca538e96ca509796d6539594c9539596ca5394a569";
struct Case {
    shared: Shared,
    sessions: Vec<Session>,
    keys: Vec<Membership>,
    round: u64,
}
impl Drop for Case {
    fn drop(&mut self) {
        self.shared.lock().unwrap().channels.clear();
    }
}
fn case(count: usize) -> Case {
    let catalog = pickups::Catalog::from_floor(&bytes(FLOOR)).unwrap();
    let mut model = Room::with_allocation(8, SlotAllocation::FirstVacant).unwrap();
    model.round_roster = RoundRoster::Players;
    let mut keys = Vec::new();
    let mut receivers = Vec::new();
    let mut channels = HashMap::new();
    for index in 0..count {
        let identity = 70000 + index as u32 * 13;
        let connection = 100 + index as u64;
        let key = model.enter(identity, connection, index == 0).unwrap();
        model.setup(key).unwrap();
        model.choose(key, Some(0), None).unwrap();
        model
            .choose(key, None, Some(if index % 2 == 0 { 0 } else { 3 }))
            .unwrap();
        keys.push(key);
        let (sender, inbox) = mpsc::channel(8);
        receivers.push(inbox);
        channels.insert(
            identity,
            Channel {
                connection,
                sender,
                endpoint: 0,
                relay_authority: None,
            },
        );
    }
    let terrain = crate::terrain::tests::basic_items_map();
    model.terrain = Some(terrain);
    for key in &keys[1..] {
        model.ready(*key).unwrap();
    }
    let round = model.begin(keys[0]).unwrap();
    for key in &keys {
        model.ack(*key, round).unwrap();
    }
    let characters = crate::characters::Catalog::measured(&[0, 1]).unwrap();
    for member in model.members.values_mut() {
        member.item_stats = Some(characters.get(0).unwrap());
        model.bomb_capacity[usize::from(member.slot)] = 1;
    }
    model.pickups = pickups::Round::begin(round, &catalog).unwrap();
    let rules = RoomRules {
        item_policy: pickups::Policy::ReportDerivedBasic,
        life: LifePolicy::TeamReports,
        roster: RoundRoster::Players,
        ..RoomRules::default()
    };
    let shared = Arc::new(Mutex::new(Runtime {
        f2_modes: None,
        maps: None,
        selected_map: 0,
        map_revision: 0,
        journal: None,
        match_items: None,
        public_key: None,
        managed_round: Some(Arc::new(ManagedRound {
            characters: Some(characters),
            bodies: HashMap::new(),
            initial_bomb_capacity: Vec::new(),
            rules,
            limits: rules::ReportLimits {
                power: Vec::new(),
                opaque167: rules::ReportLimits::PLAYER_OPAQUE167,
            },
        })),
        relay: None,
        authenticated: None,
        scope: Arc::new(()),
        model,
        players: HashMap::new(),
        bodies: HashMap::new(),
        channels,
        last_visits: HashMap::new(),
        requested: HashSet::new(),
        rostered: HashSet::new(),
        title: b"Test".to_vec(),
        selector: wire::RoomTeamSelector::Free,
        ready: packet(241, vec![]),
        ips: HashMap::new(),
        ports: HashMap::new(),
        floor_catalog: catalog,
        item_layout: pickups::ItemLayout::KrCompat,
        item_seed: 0,
        rules,
        abort: None,
    }));
    let sessions = receivers
        .into_iter()
        .zip(&keys)
        .map(|(inbox, key)| Session {
            shared: shared.clone(),
            inbox,
            identity: key.identity,
            connection: key.connection,
            last_table238_sent: std::sync::Mutex::new(None),
        })
        .collect();
    Case {
        shared,
        sessions,
        keys,
        round,
    }
}
fn spawn_choices(c: &mut Case, counts: &[usize]) {
    let mut r = c.shared.lock().unwrap();
    let choices = counts
        .iter()
        .enumerate()
        .map(|(index, &spawn_count)| crate::map_profile::Choice {
            code: 800 + index as u16,
            index: index as u32,
            spawn_count,
            theme_gt1: 0,
            spawns: Vec::new(),
            bodies: HashMap::from([(
                Template::Map117,
                encoded(&[
                    (0, Width::U16),
                    (800 + index as u64, Width::U16),
                    (index as u64, Width::U32),
                ]),
            )]),
            floor: pickups::Catalog::default(),
            terrain: None,
            bomb_cancellation: None,
        })
        .collect();
    r.maps = Some(Arc::new(crate::map_profile::Catalog {
        choices,
        theme_headers: HashMap::new(),
    }));
}

#[test]
fn ready_during_setup_is_published_only_after_final_write() {
    let mut c = case(2);
    let guest = c.keys[1];
    {
        let mut r = c.shared.lock().unwrap();
        r.model.phase = Phase::Idle;
        r.rules.c2_c3.utilities = true;
        let m = r.model.members.get_mut(&guest.identity).unwrap();
        m.setup = false;
        m.ready = false;
        let mut template = vec![0; 204];
        template[1..5].copy_from_slice(&encoded(&[(u64::from(guest.identity), Width::U32)]));
        template[12..16].copy_from_slice(&encoded(&[(0, Width::U32)]));
        r.players.insert(guest.identity, packet(106, template));
    }
    let ready = |flag| {
        let mut body = encoded(&[(6, Width::U32)]);
        body.extend([0; 6]);
        body.extend(encoded(&[(flag, Width::U8), (0, Width::U32)]));
        c.sessions[1].packet(95, &body)
    };
    assert!(ready(1).is_err());
    c.shared.lock().unwrap().requested.insert(guest);
    assert!(ready(2).is_err());
    ready(1).unwrap();
    ready(0).unwrap();
    assert!(!c.shared.lock().unwrap().model.members[&guest.identity].pending_ready);
    ready(1).unwrap();
    {
        let mut r = c.shared.lock().unwrap();
        let mut fast_start = r.model.clone();
        fast_start.setup(guest).unwrap();
        assert!(!fast_start.members[&guest.identity].ready);
        r.model.choose_map(c.keys[0]).unwrap();
        assert!(!r.model.members[&guest.identity].pending_ready);
    }
    ready(1).unwrap();
    assert!(!c.shared.lock().unwrap().model.members[&guest.identity].ready);
    assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    let mut setup = Runtime::member_batch(guest, None, 0, vec![]);
    setup.setup = Some(guest);
    c.sessions[1].finish(&setup).unwrap();
    c.sessions[1].finish(&setup).unwrap();
    assert!(c.shared.lock().unwrap().model.members[&guest.identity].ready);
    for s in &mut c.sessions {
        let batch = s.inbox.try_recv().unwrap();
        assert_eq!(batch.subject, Some(guest));
        assert_eq!(batch.packets[0].0, "ready110");
        assert!(s.inbox.try_recv().is_err());
    }
}

#[test]
fn ready95_during_ending_is_soft_consumed_without_disconnect() {
    let mut c = case(2);
    let guest = c.keys[1];
    {
        let mut r = c.shared.lock().unwrap();
        r.rules.player_choices = true;
        r.rules.c2_c3.utilities = true;
        let mut template = vec![0; 204];
        template[1..5].copy_from_slice(&encoded(&[(u64::from(guest.identity), Width::U32)]));
        template[12..16].copy_from_slice(&encoded(&[(0, Width::U32)]));
        r.players.insert(guest.identity, packet(106, template));
        r.model.phase = Phase::Armed { round: c.round };
        r.model.end(c.round).unwrap();
    }
    let ready_body = |flag| {
        let mut body = encoded(&[(6, Width::U32)]);
        body.extend([0; 6]);
        body.extend(encoded(&[(flag, Width::U8), (0, Width::U32)]));
        body
    };
    assert!(c.sessions[1].packet(95, &ready_body(2)).is_err());
    c.sessions[1].packet(95, &ready_body(1)).unwrap();
    c.sessions[1].packet(95, &ready_body(0)).unwrap();
    assert!(!c.shared.lock().unwrap().model.members[&guest.identity].ready);
    assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    {
        let mut r = c.shared.lock().unwrap();
        for key in &c.keys {
            r.model.refreshed(*key, c.round).unwrap();
        }
    }
    c.sessions[1].packet(95, &ready_body(1)).unwrap();
    assert!(c.shared.lock().unwrap().model.members[&guest.identity].ready);
    for s in &mut c.sessions {
        let batch = s.inbox.try_recv().unwrap();
        assert_eq!(batch.packets[0].0, "ready110");
    }
}

#[test]
fn early_team_waits_for_setup_and_broadcasts_only_the_last_valid_choice() {
    let mut c = case(2);
    let host = c.keys[0];
    {
        let mut r = c.shared.lock().unwrap();
        r.model.phase = Phase::Idle;
        r.rules.player_choices = true;
        r.rules.c2_c3.utilities = true;
        r.model.members.get_mut(&host.identity).unwrap().setup = false;
        r.model.members.get_mut(&c.keys[1].identity).unwrap().ready = true;
        for key in &c.keys {
            let mut template = vec![0; 204];
            template[1..5].copy_from_slice(&encoded(&[(u64::from(key.identity), Width::U32)]));
            template[12..16].copy_from_slice(&encoded(&[(0, Width::U32)]));
            r.players.insert(key.identity, packet(106, template));
        }
    }
    let choose = |team| c.sessions[0].packet(97, &encoded(&[(team, Width::U8)]));
    assert!(choose(1).is_err()); // no 585 yet
    c.shared.lock().unwrap().requested.insert(host);
    choose(1).unwrap();
    choose(5).unwrap();
    assert!(choose(0x15).is_err()); // wrong local slot
    assert!(c.sessions[0].packet(97, &[]).is_err());
    {
        let r = c.shared.lock().unwrap();
        assert!(!r.model.members[&host.identity].setup);
        assert_eq!(r.model.members[&host.identity].team, 0);
        assert!(r.model.members[&c.keys[1].identity].ready);
    }
    assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    let mut setup = Runtime::member_batch(host, None, 0, vec![]);
    setup.setup = Some(host);
    c.sessions[0].finish(&setup).unwrap();
    c.sessions[0].finish(&setup).unwrap();
    for session in &mut c.sessions {
        let update = session.inbox.try_recv().unwrap();
        assert_eq!(update.subject, Some(host));
        assert_eq!(update.packets.len(), 2);
        assert!(update.packets.iter().all(|(_, reply)| reply.opcode == 110));
        assert!(session.inbox.try_recv().is_err());
    }
    let r = c.shared.lock().unwrap();
    assert_eq!(r.model.members[&host.identity].team, 5);
    assert!(
        r.model
            .members
            .values()
            .all(|m| m.setup && !m.ready && m.pending_team.is_none())
    );
}

#[test]
fn early_character_waits_for_roster_and_preserves_team_and_session_fences() {
    let mut c = case(2);
    let host = c.keys[0];
    let body = |id| encoded(&[(0, Width::U8), (id, Width::U16)]);
    {
        let mut r = c.shared.lock().unwrap();
        r.model.phase = Phase::Idle;
        r.rules.player_choices = true;
        r.rules.c2_c3.utilities = true;
        r.model.members.get_mut(&host.identity).unwrap().setup = false;
        r.model.members.get_mut(&c.keys[1].identity).unwrap().ready = true;
        for key in &c.keys {
            let mut template = vec![0; 204];
            template[1..5].copy_from_slice(&encoded(&[(u64::from(key.identity), Width::U32)]));
            template[12..16].copy_from_slice(&encoded(&[(0, Width::U32)]));
            r.players.insert(key.identity, packet(106, template));
        }
    }
    let s = &c.sessions[0];
    assert!(s.prepare_character(&body(1)).is_err());
    assert!(s.packet(92, &body(1)).is_err());
    c.shared.lock().unwrap().requested.insert(host);
    assert_eq!(s.prepare_character(&body(1)).unwrap(), Some((host, 1)));
    assert!(s.persisted_character(c.keys[1], &body(1)).is_err());
    s.packet(97, &encoded(&[(5, Width::U8)])).unwrap();
    s.persisted_character(host, &body(1)).unwrap();
    assert!(s.prepare_character(&[]).is_err());
    assert_eq!(s.prepare_character(&body(4)).unwrap(), None);
    assert_eq!(
        s.packet(92, &body(4)).unwrap().character_rejection,
        Some("unmeasured_character")
    );
    {
        let r = c.shared.lock().unwrap();
        assert_eq!(r.model.members[&host.identity].character, Some(0));
        assert!(r.model.members[&c.keys[1].identity].ready);
    }
    assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    let mut setup = Runtime::member_batch(host, None, 0, vec![]);
    setup.setup = Some(host);
    c.sessions[0].finish(&setup).unwrap();
    c.sessions[0].finish(&setup).unwrap();
    for s in &mut c.sessions {
        let update = s.inbox.try_recv().unwrap();
        assert_eq!(update.subject, Some(host));
        assert_eq!(update.packets.len(), 2);
        assert!(s.inbox.try_recv().is_err());
    }
    let r = c.shared.lock().unwrap();
    let selected = &r.model.members[&host.identity];
    assert_eq!((selected.character, selected.team), (Some(1), 5));
    assert!(!r.model.members[&c.keys[1].identity].ready);
}

#[test]
fn unsupported_character_restores_current_slot_without_ready_or_membership_mutation() {
    let mut c = case(2);
    {
        let mut r = c.shared.lock().unwrap();
        r.model.phase = Phase::Idle;
        r.rules.player_choices = true;
        for key in &c.keys {
            r.model.members.get_mut(&key.identity).unwrap().ready = true;
            let mut template = vec![0; 204];
            template[1..5].copy_from_slice(&encoded(&[(u64::from(key.identity), Width::U32)]));
            template[12..16].copy_from_slice(&encoded(&[(0, Width::U32)]));
            r.players.insert(key.identity, packet(106, template));
        }
    }
    let body = encoded(&[(0, Width::U8), (4, Width::U16)]);
    assert_eq!(c.sessions[0].prepare_character(&body).unwrap(), None);
    let observation = c.sessions[0].packet(92, &body).unwrap();
    assert_eq!(
        observation.character_rejection,
        Some("unmeasured_character")
    );
    let batch = c.sessions[0].inbox.try_recv().unwrap();
    assert!(c.sessions[1].inbox.try_recv().is_err());
    assert_eq!(batch.packets.len(), 1);
    assert_eq!(batch.packets[0].1.opcode, 110);
    {
        let r = c.shared.lock().unwrap();
        assert!(r.model.members.values().all(|m| m.ready));
        assert!(r.model.members.values().all(|m| m.character == Some(0)));
        assert_eq!(r.model.members[&c.keys[0].identity].key, c.keys[0]);
    }
    let valid = encoded(&[(0, Width::U8), (1, Width::U16)]);
    assert_eq!(
        c.sessions[0].prepare_character(&valid).unwrap(),
        Some((c.keys[0], 1))
    );
    c.sessions[0].packet(92, &valid).unwrap();
    assert_eq!(
        c.shared.lock().unwrap().model.members[&c.keys[0].identity].character,
        Some(1)
    );
    while c.sessions[0].inbox.try_recv().is_ok() {}
    c.shared.lock().unwrap().model.phase = Phase::Armed { round: c.round };
    assert!(c.sessions[0].prepare_character(&body).is_err());
    // Opcode 92 can race Start121 into non-Idle phases; it is ignored without disconnecting.
    assert!(c.sessions[0].packet(92, &body).is_ok());
    assert!(c.sessions[0].inbox.try_recv().is_err());
    assert_eq!(
        c.shared.lock().unwrap().model.members[&c.keys[0].identity].character,
        Some(1)
    );
    c.shared
        .lock()
        .unwrap()
        .channels
        .get_mut(&c.keys[0].identity)
        .unwrap()
        .connection += 1;
    assert!(c.sessions[0].packet(92, &body).is_err());
}

#[test]
fn all_f1_characters_select_in_room_reset_after_round_and_reject_non_roster_c_keys() {
    let mut c = case(2);
    let keys: Vec<u16> = [
        0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129,
        130, 131, 150, 151, 3000, 3001, 3002, 3003, 3004,
    ]
    .into_iter()
    .collect();
    let row = |key: u16| crate::characters::Stats {
        capacity: 1 + usize::from(key % 3),
        maximum_capacity: 8,
        power: 1,
        maximum_power: 9,
        speed: 4,
        maximum_speed: 9,
    };
    let mut rows = BTreeMap::new();
    rows.insert(
        0,
        crate::characters::Stats {
            capacity: 1,
            maximum_capacity: 10,
            power: 1,
            maximum_power: 7,
            speed: 5,
            maximum_speed: 7,
        },
    );
    rows.insert(
        1,
        crate::characters::Stats {
            capacity: 2,
            maximum_capacity: 7,
            power: 1,
            maximum_power: 9,
            speed: 4,
            maximum_speed: 8,
        },
    );
    for &key in &keys[2..] {
        rows.insert(key, row(key));
    }
    let catalog = crate::characters::Catalog::from_pack(&keys, rows).unwrap();
    {
        let mut r = c.shared.lock().unwrap();
        r.managed_round = Some(Arc::new(ManagedRound {
            characters: Some(catalog),
            bodies: HashMap::new(),
            initial_bomb_capacity: Vec::new(),
            rules: r.rules,
            limits: rules::ReportLimits {
                power: Vec::new(),
                opaque167: rules::ReportLimits::PLAYER_OPAQUE167,
            },
        }));
        r.model.phase = Phase::Idle;
        r.rules.player_choices = true;
        for key in &c.keys {
            let member = r.model.members.get_mut(&key.identity).unwrap();
            member.ready = true;
            member.character = Some(0);
            let mut player = vec![0; 204];
            player[1..5].copy_from_slice(&encoded(&[(u64::from(key.identity), Width::U32)]));
            player[12..16].copy_from_slice(&encoded(&[(0, Width::U32)]));
            r.players.insert(key.identity, packet(106, player));
        }
    }
    for character in keys.iter().copied() {
        let body = encoded(&[(0, Width::U8), (character as u64, Width::U16)]);
        assert_eq!(
            c.sessions[0].prepare_character(&body).unwrap(),
            Some((c.keys[0], character))
        );
        let observation = c.sessions[0].packet(92, &body).unwrap();
        assert!(observation.character_rejection.is_none(), "key {character}");
        while c
            .sessions
            .iter_mut()
            .any(|session| session.inbox.try_recv().is_ok())
        {}
        let r = c.shared.lock().unwrap();
        assert_eq!(
            r.model.members[&c.keys[0].identity].character,
            Some(character)
        );
        assert_eq!(r.model.members[&c.keys[1].identity].character, Some(0));
        drop(r);
        c.shared
            .lock()
            .unwrap()
            .model
            .members
            .get_mut(&c.keys[0].identity)
            .unwrap()
            .ready = true;
    }
    for character in [4000, 4019, 4025, 4026] {
        let body = encoded(&[(0, Width::U8), (character as u64, Width::U16)]);
        assert_eq!(
            c.sessions[0].packet(92, &body).unwrap().character_rejection,
            Some("unmeasured_character")
        );
        while c
            .sessions
            .iter_mut()
            .any(|session| session.inbox.try_recv().is_ok())
        {}
    }
    {
        let mut r = c.shared.lock().unwrap();
        r.model.phase = Phase::Armed { round: c.round };
        r.model.end(c.round).unwrap();
        for key in &c.keys {
            r.model.refreshed(*key, c.round).unwrap();
        }
        r.model.ready(c.keys[1]).unwrap();
        let next = r.model.begin(c.keys[0]).unwrap();
        assert!(
            r.model
                .members
                .values()
                .all(|member| member.item_stats.is_none())
        );
        assert_eq!(r.model.members[&c.keys[0].identity].character, Some(3004));
        assert_ne!(next, c.round);
    }
}
#[test]
fn selected_map_bounds_admission_and_sparse_spawns_without_reassigning_member_slots() {
    let mut c = case(8);
    spawn_choices(&mut c, &[8, 6]);
    {
        let mut r = c.shared.lock().unwrap();
        r.model.end(c.round).unwrap();
        for key in &c.keys {
            r.model.refreshed(*key, c.round).unwrap();
        }
    }
    let select = encoded(&[(801, Width::U16), (1, Width::U32)]);
    assert_eq!(
        c.sessions[0].packet(96, &select).unwrap().map_rejection,
        Some("roster_exceeds_map_spawns")
    );
    {
        let mut r = c.shared.lock().unwrap();
        assert_eq!(r.selected_map, 0);
        assert_eq!(r.map_revision, 0);
        assert_eq!(r.admission_capacity(), 8);
        assert_eq!(r.player_spawns(&r.model).unwrap()[&7], 7);
        // Keep high membership slots in a six-player roster. Compaction affects
        // only the explicit per-round spawn ordinals, never identities/slots.
        for i in [1, 3] {
            r.model.leave(c.keys[i]).unwrap();
        }
        for member in r.model.members.values_mut() {
            member.setup = false;
        }
        r.requested.clear();
    }
    c.sessions[0].packet(96, &select).unwrap();
    {
        let r = c.shared.lock().unwrap();
        assert_eq!(r.selected_map, 1);
        assert_eq!(r.admission_capacity(), 6);
        assert_eq!(r.model.capacity(), 8);
        let assigned = r.player_spawns(&r.model).unwrap();
        for (ordinal, slot) in [0, 2, 4, 5, 6, 7].into_iter().enumerate() {
            assert_eq!(assigned[&slot], ordinal as u8);
            let member = &r.model.members[&c.keys[usize::from(slot)].identity];
            assert_eq!(member.slot, slot);
            assert_eq!(member.key, c.keys[usize::from(slot)]);
        }
    }
    assert!(full_idle(&c.shared).unwrap());
    let back = encoded(&[(800, Width::U16), (0, Width::U32)]);
    c.sessions[0].packet(96, &back).unwrap();
    assert!(!full_idle(&c.shared).unwrap());
    {
        let r = c.shared.lock().unwrap();
        assert_eq!(r.admission_capacity(), 8);
        assert_eq!(r.player_spawns(&r.model).unwrap()[&7], 7);
    }
    assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
}
fn encoded(fields: &[(u64, Width)]) -> Vec<u8> {
    fields
        .iter()
        .flat_map(|&(v, w)| write_uint(v, w).unwrap())
        .collect()
}
fn pickup(slot: u8, row: u8, column: u8, index: u32, kind: u16, key: u32) -> Vec<u8> {
    encoded(&[
        (0, Width::U8),
        (slot.into(), Width::U8),
        (row.into(), Width::U8),
        (column.into(), Width::U8),
        (index.into(), Width::U32),
        (kind.into(), Width::U16),
        (500, Width::U32),
        (key.into(), Width::U32),
        (0, Width::U8),
    ])
}
fn reveal(slot: u8, row: u8, column: u8) -> Vec<u8> {
    reveal_aux(slot, row, column, u32::MAX)
}
fn reveal_aux(slot: u8, row: u8, column: u8, aux: u32) -> Vec<u8> {
    encoded(&[
        (row.into(), Width::U8),
        (column.into(), Width::U8),
        (slot.into(), Width::U8),
        (aux.into(), Width::U32),
    ])
}
#[test]
fn opaque_hidden_report_requires_configured_current_cell_and_all_blast_completions() {
    // Actual Village10 terrain6-r1, channel5/sequence259: row0,col8,
    // selected slot4, aux0. The body is from the retained PCAP decoder,
    // not produced by this implementation. Aux semantics are still unknown.
    let actual = bytes("5a525e96ca5395");
    let mut captured = case(6);
    assert_eq!(
        captured.sessions[4]
            .packet(142, &actual)
            .unwrap()
            .terrain_notice,
        Some("unknown_hidden_cell")
    );
    assert!(
        captured
            .sessions
            .iter_mut()
            .all(|s| s.inbox.try_recv().is_err())
    );
    for aux in [0, 3, 5, 37, 0x12345678, u32::MAX] {
        let mut c = case(6);
        let key = crate::room::wire_key(c.round).unwrap();
        let report = reveal_aux(4, 2, 3, aux);
        assert!(c.sessions[4].packet(142, &report[..6]).is_err());
        assert!(c.sessions[3].packet(142, &report).is_err());
        c.sessions[4].connection += 1;
        assert!(c.sessions[4].packet(142, &report).is_err());
        c.sessions[4].connection -= 1;
        assert_eq!(
            c.sessions[4].packet(142, &report).unwrap().terrain_notice,
            Some("no_current_committed_clearance")
        );
        assert!(
            c.sessions[4]
                .packet(118, &bomb(4, 1, 1, key))
                .unwrap()
                .bomb
                .unwrap()
                .accepted
        );
        let mut blasts = Vec::new();
        for s in &mut c.sessions {
            s.inbox.try_recv().unwrap();
            blasts.push(s.inbox.try_recv().unwrap());
        }
        for (s, batch) in c.sessions.iter().zip(&blasts).take(5) {
            s.finish(batch).unwrap();
        }
        assert_eq!(
            c.sessions[4].packet(142, &report).unwrap().terrain_notice,
            Some("no_current_committed_clearance")
        );
        c.sessions[5].finish(&blasts[5]).unwrap();
        assert_eq!(
            c.sessions[4]
                .packet(142, &reveal_aux(4, 0, 0, aux))
                .unwrap()
                .terrain_notice,
            Some("unknown_hidden_cell")
        );
        assert_eq!(
            c.sessions[4].packet(142, &report).unwrap().terrain_notice,
            Some("revealed_current_hidden_cell")
        );
        assert_eq!(
            c.sessions[4].packet(142, &report).unwrap().terrain_notice,
            Some("already_revealed")
        );
        assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
        let claim = pickup(4, 2, 3, 27, 0, key);
        assert!(
            c.sessions[4]
                .packet(124, &claim)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        confirmations(&mut c);
        assert!(
            !c.sessions[4]
                .packet(124, &claim)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        {
            let mut r = c.shared.lock().unwrap();
            r.model.end(c.round).unwrap();
        }
        assert_eq!(
            c.sessions[4].packet(142, &report).unwrap().terrain_notice,
            Some("inactive_round")
        );
        {
            let mut r = c.shared.lock().unwrap();
            for member in &c.keys {
                r.model.refreshed(*member, c.round).unwrap();
            }
            for member in &c.keys[1..] {
                r.model.ready(*member).unwrap();
            }
            let next = r.model.begin(c.keys[0]).unwrap();
            r.model.pickups = pickups::Round::begin(next, &r.floor_catalog).unwrap();
            for member in &c.keys {
                r.model.ack(*member, next).unwrap();
            }
        }
        // Identical retained body cannot reuse the preceding round's clearance.
        assert_eq!(
            c.sessions[4].packet(142, &report).unwrap().terrain_notice,
            Some("no_current_committed_clearance")
        );
        assert!(
            !c.sessions[4]
                .packet(124, &claim)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
    }
}
fn bomb(slot: u8, serial: u32, power: u8, key: u32) -> Vec<u8> {
    bomb_at(slot, serial, power, key, 3, 3)
}
fn bomb_at(slot: u8, serial: u32, power: u8, key: u32, row: u8, col: u8) -> Vec<u8> {
    encoded(&[
        (key.into(), Width::U32),
        (0, Width::U8),
        (slot.into(), Width::U8),
        (serial.into(), Width::U32),
        (row.into(), Width::U8),
        (col.into(), Width::U8),
        (1, Width::U8),
        (0, Width::U8),
        (0, Width::U8),
        (0, Width::U8),
        (power.into(), Width::U8),
        (1, Width::U32),
        (0, Width::U8),
    ])
}
fn confirmations(c: &mut Case) {
    for s in &mut c.sessions {
        let b = s.inbox.try_recv().unwrap();
        assert!(s.valid(&b));
        assert_eq!(b.packets[0].1.opcode, 165);
        s.finish(&b).unwrap();
    }
}
#[test]
fn f1_priority_floor_claims_apply_and_reset_in_two_player_rounds() {
    // Manifest coordinates in wire order (row, column). Only the terrain
    // cells needed for the checks are modeled here; the matrix exports the actual maps.
    for (row, col, kind, hidden, box_cell, bomb_cell) in [
        (2, 6, 1, false, (2, 8), (2, 6)),
        (2, 1, 0, true, (2, 1), (1, 1)),
    ] {
        let mut c = case(2);
        let catalog = pickups::tests::f1_catalog(row, col, kind, hidden);
        let seed = crate::characters::Catalog::measured(&[0, 1])
            .unwrap()
            .get(0)
            .unwrap();
        {
            let mut r = c.shared.lock().unwrap();
            let mut terrain = crate::terrain::tests::f1_item_map(&[box_cell]);
            terrain.begin(c.round);
            r.model.terrain = Some(terrain);
            r.floor_catalog = catalog.clone();
            r.model.pickups = pickups::Round::begin(c.round, &catalog).unwrap();
        }
        for cycle in 0..2 {
            let key = crate::room::wire_key(c.round).unwrap();
            let claim = pickup(0, row, col, 0, kind, key);
            let place = |c: &Case, power| {
                c.sessions[0]
                    .packet(118, &bomb_at(0, 1, power, key, bomb_cell.0, bomb_cell.1))
                    .unwrap()
                    .bomb
                    .unwrap()
            };
            let collect = |c: &Case| {
                c.sessions[0]
                    .packet(124, &claim)
                    .unwrap()
                    .pickup
                    .unwrap()
                    .accepted
            };
            let report = reveal_aux(0, row, col, 0);
            let disclose = |c: &Case| c.sessions[0].packet(142, &report).unwrap().terrain_notice;
            let blast = |c: &mut Case| {
                let mut blasts = Vec::new();
                for s in &mut c.sessions {
                    assert_eq!(s.inbox.try_recv().unwrap().packets[0].1.opcode, 159);
                    let due = s.inbox.try_recv().unwrap();
                    assert_eq!(due.packets[0].1.opcode, 158);
                    blasts.push(due);
                }
                c.sessions[0].finish(&blasts[0]).unwrap();
                if hidden {
                    assert_eq!(disclose(c), Some("no_current_committed_clearance"));
                    assert!(!collect(c));
                }
                c.sessions[1].finish(&blasts[1]).unwrap();
            };
            if hidden {
                assert!(!collect(&c));
                assert_eq!(disclose(&c), Some("no_current_committed_clearance"));
                assert!(place(&c, seed.power).accepted);
                blast(&mut c);
                assert_eq!(disclose(&c), Some("revealed_current_hidden_cell"));
            } else {
                assert_eq!(
                    place(&c, seed.power + 1).reason,
                    "unsupported_profile_power"
                );
            }
            assert!(collect(&c));
            confirmations(&mut c);
            assert!(!collect(&c));
            {
                let r = c.shared.lock().unwrap();
                let stats = r.model.members[&c.keys[0].identity].item_stats.unwrap();
                assert_eq!(stats.capacity, seed.capacity + usize::from(hidden));
                assert_eq!(r.model.bomb_capacity[0], stats.capacity);
                assert_eq!(stats.power, seed.power + u8::from(!hidden));
                assert_eq!(r.model.members[&c.keys[1].identity].item_stats, Some(seed));
            }
            if !hidden {
                assert_eq!(place(&c, seed.power).reason, "unsupported_profile_power");
                assert!(place(&c, seed.power + 1).accepted);
                blast(&mut c);
                assert!(
                    c.shared
                        .lock()
                        .unwrap()
                        .model
                        .terrain
                        .as_ref()
                        .unwrap()
                        .clearance(c.round, box_cell.0 as u8, box_cell.1 as u8)
                        .is_some()
                );
            }
            if cycle == 0 {
                let mut r = c.shared.lock().unwrap();
                r.model.end(c.round).unwrap();
                for member in &c.keys {
                    r.model.refreshed(*member, c.round).unwrap();
                }
                r.model.ready(c.keys[1]).unwrap();
                c.round = r.model.begin(c.keys[0]).unwrap();
                r.model.pickups = pickups::Round::begin(c.round, &catalog).unwrap();
                for member in &c.keys {
                    r.model.ack(*member, c.round).unwrap();
                    let stats = &mut r
                        .model
                        .members
                        .get_mut(&member.identity)
                        .unwrap()
                        .item_stats;
                    assert_eq!(*stats, None);
                    *stats = Some(seed);
                }
                r.model.bomb_capacity[..2].fill(seed.capacity);
                assert!(
                    !r.model
                        .pickups
                        .clone()
                        .claim(c.round, 0, &pickups::Request::parse(&claim).unwrap())
                        .accepted
                );
            }
        }
    }
}
#[test]
fn maxpower_claim_is_atomic_current_member_owned_and_gates_actual_power_until_reset() {
    // CP045 floor582-kind5.bin, SHA256 9a2e4a18fc34e082357956c960c4b4635
    // 91a95592b9ac8839c68803103e21b34, decoded body at sequence73.
    let catalog = pickups::Catalog::from_floor(&bytes(
        "96ca538396ca428d96cb539596ca538496cf509196ca5395a569",
    ))
    .unwrap();
    let characters = crate::characters::Catalog::measured(&[0, 1]).unwrap();
    // Identity/slot/capacity do not select either the character or the effect.
    for character in [0, 1] {
        let mut c = case(3);
        let slot = 2;
        let seed = characters.get(character).unwrap();
        {
            let mut r = c.shared.lock().unwrap();
            r.floor_catalog = catalog.clone();
            r.model.pickups = pickups::Round::begin(c.round, &catalog).unwrap();
            r.model
                .members
                .get_mut(&c.keys[slot].identity)
                .unwrap()
                .item_stats = Some(seed);
        }
        let key = crate::room::wire_key(c.round).unwrap();
        let claim = pickup(slot as u8, 4, 3, 17, 5, key);
        c.sessions[slot].connection += 1;
        assert!(c.sessions[slot].packet(124, &claim).is_err());
        c.sessions[slot].connection -= 1;
        assert!(
            !c.sessions[slot]
                .packet(124, &pickup(slot as u8, 4, 3, 17, 5, key.wrapping_sub(1)))
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        {
            c.shared
                .lock()
                .unwrap()
                .model
                .members
                .get_mut(&c.keys[slot].identity)
                .unwrap()
                .life
                .death = Some(Instant::now());
        }
        assert!(
            !c.sessions[slot]
                .packet(124, &claim)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        c.shared
            .lock()
            .unwrap()
            .model
            .members
            .get_mut(&c.keys[slot].identity)
            .unwrap()
            .life
            .begin();
        // A full peer queue must not consume the item or publish the new power.
        {
            let r = c.shared.lock().unwrap();
            for _ in 0..8 {
                r.channels[&c.keys[0].identity]
                    .sender
                    .try_send(Runtime::member_batch(c.keys[0], Some(c.round), 0, vec![]))
                    .unwrap_or_else(|_| panic!("fill bounded queue"));
            }
        }
        assert!(c.sessions[slot].packet(124, &claim).is_err());
        assert_eq!(
            c.shared.lock().unwrap().model.members[&c.keys[slot].identity].item_stats,
            Some(seed)
        );
        for _ in 0..8 {
            c.sessions[0].inbox.try_recv().unwrap();
        }
        assert!(
            c.sessions[slot]
                .packet(124, &claim)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        confirmations(&mut c);
        {
            let r = c.shared.lock().unwrap();
            let mut capped = seed;
            capped.power = seed.maximum_power;
            assert_eq!(
                r.model.members[&c.keys[slot].identity].item_stats,
                Some(capped)
            );
            assert_eq!(
                r.model.members[&c.keys[0].identity].item_stats,
                Some(characters.get(0).unwrap())
            );
        }
        assert!(
            !c.sessions[slot]
                .packet(124, &claim)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
        assert!(
            !c.sessions[slot]
                .packet(118, &bomb(slot as u8, 1, 1, key))
                .unwrap()
                .bomb
                .unwrap()
                .accepted
        );
        assert!(
            c.sessions[slot]
                .packet(118, &bomb(slot as u8, 1, seed.maximum_power, key))
                .unwrap()
                .bomb
                .unwrap()
                .accepted
        );
        for s in &mut c.sessions {
            s.inbox.try_recv().unwrap();
            s.inbox.try_recv().unwrap();
        }
        let next = {
            let mut r = c.shared.lock().unwrap();
            r.model.end(c.round).unwrap();
            for key in &c.keys {
                r.model.refreshed(*key, c.round).unwrap();
            }
            for key in &c.keys[1..] {
                r.model.ready(*key).unwrap();
            }
            let next = r.model.begin(c.keys[0]).unwrap();
            assert!(r.model.members.values().all(|m| m.item_stats.is_none()));
            r.model.pickups = pickups::Round::begin(next, &catalog).unwrap();
            next
        };
        assert_ne!(crate::room::wire_key(next).unwrap(), key);
        assert!(
            !c.sessions[slot]
                .packet(124, &claim)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    }
}
#[test]
fn captured_patrit167_is_bounded_current_observation_without_item_or_reply_effects() {
    // Actual Patrit8-r1 PCAP, identity1/channel167/body52/sequence352.
    let body = bytes(
        "a569a56c96ca62aca569a56d6935ac6aa563a56f5a5b6935ac6aa560a56e5a5b6935ac6aa562a56e5b5b6935ac6aa563a5615b5b",
    );
    let mut c = case(3);
    let before = {
        let r = c.shared.lock().unwrap();
        (
            r.model.phase.clone(),
            r.model.members[&c.keys[0].identity].item_stats,
        )
    };
    c.sessions[0].connection += 1;
    assert!(c.sessions[0].packet(167, &body).is_err());
    c.sessions[0].connection -= 1;
    for invalid in [&body[..51], &[0; 53][..]] {
        assert!(c.sessions[0].packet(167, invalid).is_err());
    }
    // Repeated opaque observations cannot produce world effects, extend the
    // per-round budget, or publish acknowledgements to any recipient.
    for _ in 0..64 {
        c.sessions[0].packet(167, &body).unwrap();
    }
    assert!(c.sessions[0].packet(167, &body).is_err());
    assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    let r = c.shared.lock().unwrap();
    assert_eq!(
        (
            r.model.phase.clone(),
            r.model.members[&c.keys[0].identity].item_stats
        ),
        before
    );
    assert!(r.model.pickups.hidden_cell(2, 3));
    assert!(r.model.last_blast.is_none());
}
#[test]
fn basic_pickup_queue_atomicity_current_owner_and_duplicate_are_independent_of_slot_identity() {
    for count in [4, 8] {
        let mut c = case(count);
        let slot = (count - 1) as u8;
        let i = usize::from(slot);
        let key = crate::room::wire_key(c.round).unwrap();
        let body = pickup(slot, 4, 3, 17, 2, key);
        c.sessions[i].connection += 1;
        assert!(c.sessions[i].packet(124, &body).is_err());
        c.sessions[i].connection -= 1;
        {
            let r = c.shared.lock().unwrap();
            for _ in 0..8 {
                r.channels[&c.keys[0].identity]
                    .sender
                    .try_send(Runtime::member_batch(c.keys[0], Some(c.round), 0, vec![]))
                    .unwrap_or_else(|_| panic!("fill bounded queue"));
            }
        }
        assert!(c.sessions[i].packet(124, &body).is_err());
        assert!(c.sessions[i].inbox.try_recv().is_err());
        assert_eq!(
            c.shared.lock().unwrap().model.members[&c.keys[i].identity]
                .item_stats
                .unwrap()
                .speed,
            5
        );
        for _ in 0..8 {
            c.sessions[0].inbox.try_recv().unwrap();
        }
        assert!(
            c.sessions[i]
                .packet(124, &body)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        confirmations(&mut c);
        assert_eq!(
            c.shared.lock().unwrap().model.members[&c.keys[i].identity]
                .item_stats
                .unwrap()
                .speed,
            6
        );
        assert!(
            !c.sessions[i]
                .packet(124, &body)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    }
}
#[test]
fn hidden_items_wait_for_last_current_blast_write_then_adjust_current_character_power_and_capacity()
{
    for count in [4, 8] {
        let mut c = case(count);
        let i = count - 1;
        let slot = i as u8;
        let key = crate::room::wire_key(c.round).unwrap();
        let cap = pickup(slot, 2, 3, 27, 0, key);
        assert!(
            !c.sessions[i]
                .packet(124, &cap)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        assert_eq!(
            c.sessions[i]
                .packet(142, &reveal(slot, 2, 3))
                .unwrap()
                .terrain_notice,
            Some("no_current_committed_clearance")
        );
        assert!(
            c.sessions[i]
                .packet(118, &bomb(slot, 1, 1, key))
                .unwrap()
                .bomb
                .unwrap()
                .accepted
        );
        let mut blasts = Vec::new();
        for s in &mut c.sessions {
            let spawn = s.inbox.try_recv().unwrap();
            assert_eq!(spawn.packets[0].1.opcode, 159);
            let blast = s.inbox.try_recv().unwrap();
            assert_eq!(blast.packets[0].1.opcode, 158);
            blasts.push(blast);
        }
        for (s, b) in c.sessions.iter().zip(&blasts).take(count - 1) {
            assert!(s.valid(b));
            s.finish(b).unwrap();
        }
        assert_eq!(
            c.sessions[i]
                .packet(142, &reveal(slot, 2, 3))
                .unwrap()
                .terrain_notice,
            Some("no_current_committed_clearance")
        );
        c.sessions[i].finish(&blasts[i]).unwrap();
        for (row, col) in [(2, 3), (3, 2)] {
            assert_eq!(
                c.sessions[i]
                    .packet(142, &reveal(slot, row, col))
                    .unwrap()
                    .terrain_notice,
                Some("revealed_current_hidden_cell")
            );
        }
        assert!(
            c.sessions[i]
                .packet(124, &cap)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        confirmations(&mut c);
        let fire = pickup(slot, 3, 2, 28, 1, key);
        assert!(
            c.sessions[i]
                .packet(124, &fire)
                .unwrap()
                .pickup
                .unwrap()
                .accepted
        );
        confirmations(&mut c);
        {
            let r = c.shared.lock().unwrap();
            let stats = r.model.members[&c.keys[i].identity].item_stats.unwrap();
            assert_eq!((stats.capacity, stats.power), (2, 2));
            assert_eq!(r.model.bomb_capacity[i], 2);
        }
        assert!(
            !c.sessions[i]
                .packet(118, &bomb(slot, 2, 1, key))
                .unwrap()
                .bomb
                .unwrap()
                .accepted
        );
        assert!(
            c.sessions[i]
                .packet(118, &bomb(slot, 2, 2, key))
                .unwrap()
                .bomb
                .unwrap()
                .accepted
        );
    }
}
#[test]
fn final_pending_recipient_departure_commits_only_delivered_current_terrain_blast_and_reset_clears_stats()
 {
    let mut c = case(4);
    let key = crate::room::wire_key(c.round).unwrap();
    assert!(
        c.sessions[0]
            .packet(118, &bomb(0, 1, 1, key))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let mut blasts = Vec::new();
    for s in &mut c.sessions {
        s.inbox.try_recv().unwrap();
        blasts.push(s.inbox.try_recv().unwrap());
    }
    for (s, b) in c.sessions.iter().zip(&blasts).take(3) {
        s.finish(b).unwrap();
    }
    {
        let mut r = c.shared.lock().unwrap();
        assert!(
            r.model
                .terrain
                .as_ref()
                .unwrap()
                .clearance(c.round, 2, 3)
                .is_none()
        );
        r.model.depart_player(c.keys[3], Instant::now()).unwrap();
        assert!(
            r.model
                .terrain
                .as_ref()
                .unwrap()
                .clearance(c.round, 2, 3)
                .is_some()
        );
    }
    assert!(!c.sessions[3].valid(&blasts[3]));
    assert!(c.sessions[3].finish(&blasts[3]).is_err());
    {
        let mut r = c.shared.lock().unwrap();
        r.model.end(c.round).unwrap();
        for key in &c.keys[..3] {
            r.model.refreshed(*key, c.round).unwrap();
        }
        for key in &c.keys[1..3] {
            r.model.ready(*key).unwrap();
        }
        let next = r.model.begin(c.keys[0]).unwrap();
        assert_eq!(next, c.round + 1);
        assert!(r.model.members.values().all(|m| m.item_stats.is_none()));
        assert!(
            r.model
                .terrain
                .as_ref()
                .unwrap()
                .clearance(c.round, 2, 3)
                .is_none()
        );
    }
    assert!(!c.sessions[0].valid(&blasts[0]));
}
#[test]
fn sibling_room_and_current_generation_controls_do_not_publish_foreign_or_malformed_item_work() {
    let mut a = case(4);
    let mut b = case(4);
    let key = crate::room::wire_key(a.round).unwrap();
    let body = pickup(0, 4, 3, 17, 2, key);
    assert!(a.sessions[0].packet(124, &body[..body.len() - 1]).is_err());
    assert!(
        !a.sessions[0]
            .packet(124, &pickup(1, 4, 3, 17, 2, key))
            .unwrap()
            .pickup
            .unwrap()
            .accepted
    );
    assert!(
        !a.sessions[0]
            .packet(124, &pickup(0, 4, 3, 17, 2, key + 1))
            .unwrap()
            .pickup
            .unwrap()
            .accepted
    );
    assert!(
        a.sessions[0]
            .packet(124, &body)
            .unwrap()
            .pickup
            .unwrap()
            .accepted
    );
    let batch = a.sessions[0].inbox.try_recv().unwrap();
    assert!(!b.sessions[0].valid(&batch));
    // Dispatch must reject this batch through valid() before sending.
    assert!(b.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    assert_eq!(
        b.shared.lock().unwrap().model.members[&b.keys[0].identity]
            .item_stats
            .unwrap()
            .speed,
        5
    );
    // Same account/slot/key bytes in the other room still refer to its own item.
    assert!(
        b.sessions[0]
            .packet(124, &body)
            .unwrap()
            .pickup
            .unwrap()
            .accepted
    );
    confirmations(&mut b);
    {
        let mut r = a.shared.lock().unwrap();
        r.model.end(a.round).unwrap();
        for member in &a.keys {
            r.model.refreshed(*member, a.round).unwrap();
        }
        for member in &a.keys[1..] {
            r.model.ready(*member).unwrap();
        }
        let next = r.model.begin(a.keys[0]).unwrap();
        for member in &a.keys {
            r.model.ack(*member, next).unwrap();
        }
        r.model.pickups = pickups::Round::begin(next, &r.floor_catalog).unwrap();
    }
    assert!(!a.sessions[0].valid(&batch));
    // The stale batch is rejected by dispatch before writing.
    assert!(
        !a.sessions[0]
            .packet(124, &body)
            .unwrap()
            .pickup
            .unwrap()
            .accepted
    );
    assert_eq!(
        b.shared.lock().unwrap().model.members[&b.keys[0].identity]
            .item_stats
            .unwrap()
            .speed,
        6
    );
}

#[test]
fn map_selection_replaces_terrain_and_claims_atomically_and_fences_prior_map_batches() {
    let mut c = case(4);
    let sibling = case(4);
    {
        let mut r = c.shared.lock().unwrap();
        r.model.end(c.round).unwrap();
        for key in &c.keys {
            r.model.refreshed(*key, c.round).unwrap();
        }
        // Native initial96 can arrive before final setup; isolate map replies
        // here from player projection fixtures tested by the existing harness.
        for member in r.model.members.values_mut() {
            member.setup = false;
        }
        r.requested.insert(c.keys[0]);
        r.maps = Some(Arc::new(crate::map_profile::Catalog {
            choices: vec![
                crate::map_profile::Choice {
                    spawn_count: 8,
                    theme_gt1: 0,
                    spawns: Vec::new(),
                    code: 281,
                    index: 0,
                    bodies: HashMap::from([(
                        Template::Map117,
                        encoded(&[(0, Width::U16), (281, Width::U16), (0, Width::U32)]),
                    )]),
                    floor: r.floor_catalog.clone(),
                    terrain: Some(crate::terrain::tests::basic_items_map()),
                    bomb_cancellation: None,
                },
                crate::map_profile::Choice {
                    spawn_count: 8,
                    theme_gt1: 0,
                    spawns: Vec::new(),
                    code: 1104,
                    index: 1,
                    bodies: HashMap::from([(
                        Template::Map117,
                        encoded(&[(0, Width::U16), (1104, Width::U16), (1, Width::U32)]),
                    )]),
                    floor: pickups::Catalog::default(),
                    terrain: Some(crate::terrain::tests::map()),
                    bomb_cancellation: None,
                },
                crate::map_profile::Choice {
                    spawn_count: 8,
                    theme_gt1: 0,
                    spawns: Vec::new(),
                    code: 777,
                    index: 2,
                    bodies: HashMap::from([(
                        Template::Map117,
                        encoded(&[(0, Width::U16), (777, Width::U16), (2, Width::U32)]),
                    )]),
                    floor: pickups::Catalog::default(),
                    terrain: None,
                    bomb_cancellation: None,
                },
            ],
            theme_headers: HashMap::new(),
        }));
        for _ in 0..8 {
            r.channels[&c.keys[0].identity]
                .sender
                .try_send(Runtime::member_batch(c.keys[0], None, 0, vec![]))
                .unwrap_or_else(|_| panic!("fill map queue"));
        }
    }
    let choose = |code, index| encoded(&[(code, Width::U16), (index, Width::U32)]);
    assert!(c.sessions[1].packet(96, &choose(1104, 1)).is_err());
    assert!(c.sessions[0].packet(96, &choose(1104, 0)).is_err());
    assert!(c.sessions[0].packet(96, &choose(1104, 1)).is_err());
    {
        let r = c.shared.lock().unwrap();
        assert_eq!((r.selected_map, r.map_revision), (0, 0));
        assert!(!r.model.pickups.hidden_cell(2, 3));
        assert!(
            pickups::Round::begin(42, &r.floor_catalog)
                .unwrap()
                .hidden_cell(2, 3)
        );
    }
    for _ in 0..8 {
        c.sessions[0].inbox.try_recv().unwrap();
    }
    c.sessions[0].packet(96, &choose(1104, 1)).unwrap();
    let previous = c.sessions[0].inbox.try_recv().unwrap();
    assert!(c.sessions[0].valid(&previous));
    {
        let r = c.shared.lock().unwrap();
        assert_eq!((r.selected_map, r.map_revision), (1, 1));
        assert!(!r.model.pickups.hidden_cell(2, 3));
        let mut terrain = r.model.terrain.clone().unwrap();
        terrain.begin(42);
        assert!(
            terrain
                .place(crate::terrain::Bomb {
                    id: 1,
                    owner: 0,
                    row: 3,
                    column: 5,
                    power: 1
                })
                .is_err()
        );
        let empty = pickups::Round::begin(42, &r.floor_catalog).unwrap();
        assert!(!empty.hidden_cell(2, 3));
    }
    c.sessions[0].packet(96, &choose(777, 2)).unwrap();
    assert!(!c.sessions[0].valid(&previous));
    assert!(c.shared.lock().unwrap().model.terrain.is_none());
    c.sessions[0].inbox.try_recv().unwrap();
    c.sessions[0].packet(96, &choose(281, 0)).unwrap();
    let r = c.shared.lock().unwrap();
    assert_eq!((r.selected_map, r.map_revision), (0, 3));
    let mut terrain = r.model.terrain.clone().unwrap();
    terrain.begin(43);
    assert!(
        terrain
            .place(crate::terrain::Bomb {
                id: 1,
                owner: 7,
                row: 3,
                column: 5,
                power: 1
            })
            .is_ok()
    );
    assert!(
        pickups::Round::begin(43, &r.floor_catalog)
            .unwrap()
            .hidden_cell(2, 3)
    );
    assert_eq!(
        sibling.shared.lock().unwrap().model.phase,
        Phase::Armed {
            round: sibling.round
        }
    );
    assert!(
        sibling
            .shared
            .lock()
            .unwrap()
            .model
            .pickups
            .hidden_cell(2, 3)
    );
}

#[test]
fn captured59_is_current_no_reply_visit_budget_and_cannot_change_round_or_stats() {
    let body = bytes(
        "5ba56c96ca53bf96ca768d96f852954cb25395560a9cee94ca9905ce0865fe37d2abfaa6c81a39dae977039e0953835b6c",
    );
    let mut c = case(3);
    assert!(Session::handles(59));
    c.sessions[0].connection += 1;
    assert!(c.sessions[0].packet(59, &body).is_err());
    c.sessions[0].connection -= 1;
    assert!(c.sessions[0].packet(59, &body[..body.len() - 1]).is_err());
    for _ in 0..15 {
        c.sessions[0].packet(59, &body).unwrap();
    }
    {
        let mut r = c.shared.lock().unwrap();
        assert_eq!(r.model.phase, Phase::Armed { round: c.round });
        assert_eq!(
            r.model.members[&c.keys[0].identity]
                .item_stats
                .unwrap()
                .speed,
            5
        );
        assert!(r.model.pickups.hidden_cell(2, 3));
        assert!(r.model.last_blast.is_none());
        r.model.end(c.round).unwrap();
        for key in &c.keys {
            r.model.refreshed(*key, c.round).unwrap();
        }
    }
    // Idle after reset is still the same visit; the budget cannot be renewed.
    c.sessions[0].packet(59, &body).unwrap();
    assert!(c.sessions[0].packet(59, &body).is_err());
    assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    assert_eq!(c.shared.lock().unwrap().model.phase, Phase::Idle);
}

// Native CP307 report bytes. These synthetic scenarios check server authority;
// they do not establish native acceptance of the new policy.
fn cancellation_case() -> Case {
    let mut c = case(2);
    spawn_choices(&mut c, &[8, 8]);
    let mut r = c.shared.lock().unwrap();
    let mut choices = Arc::try_unwrap(r.maps.take().unwrap()).ok().unwrap();
    let cfg: rules::BombCancellationConfig = serde_json::from_value(serde_json::json!({
        "map_sha256": "a".repeat(64), "cells": [[6, 2]]
    }))
    .unwrap();
    choices.choices[0].bomb_cancellation = Some(cfg.validate(&"a".repeat(64)).unwrap());
    r.maps = Some(Arc::new(choices));
    r.rules.map_bomb_cancellation = true;
    r.model.terrain = None;
    drop(r);
    c
}
fn cancelled_bomb(serial: u32, key: u32) -> Vec<u8> {
    let mut body = bomb(0, serial, 1, key);
    body[10..12].copy_from_slice(&encoded(&[(6, Width::U8), (2, Width::U8)]));
    body
}
fn report122() -> Vec<u8> {
    bytes("6935ac6aa56fa56b96ca5391a596ca5395")
}
#[test]
fn cancellation_consumes_serial_without_spawn_deadline_or_quota_and_reports_cannot_release_normal_bomb()
 {
    let mut c = cancellation_case();
    let old_key = crate::room::wire_key(c.round).unwrap();
    let report = report122();
    let cancelled = cancelled_bomb(1, old_key);
    let reason = |o: Observation| o.bomb.unwrap().reason;
    assert_eq!(
        reason(c.sessions[1].packet(118, &cancelled).unwrap()),
        "owner_mismatch"
    );
    assert_eq!(
        reason(
            c.sessions[0]
                .packet(118, &cancelled_bomb(1, old_key + 1))
                .unwrap()
        ),
        "round_key_mismatch"
    );
    assert_eq!(
        reason(c.sessions[0].packet(118, &cancelled).unwrap()),
        "map_cell_cancelled"
    );
    assert!(!c.shared.lock().unwrap().model.bombs.pending());
    assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    assert_eq!(
        reason(c.sessions[0].packet(118, &cancelled).unwrap()),
        "duplicate_serial"
    );
    assert_eq!(
        reason(c.sessions[0].packet(118, &bomb(0, 1, 1, old_key)).unwrap()),
        "conflicting_serial"
    );
    let stats = c.shared.lock().unwrap().model.members[&c.keys[0].identity].item_stats;
    for cycle in 0..2 {
        let key = crate::room::wire_key(c.round).unwrap();
        if cycle != 0 {
            assert_eq!(
                reason(c.sessions[0].packet(118, &cancelled).unwrap()),
                "round_key_mismatch"
            );
        }
        let accepted = c.sessions[0]
            .packet(118, &bomb(0, 2, 1, key))
            .unwrap()
            .bomb
            .unwrap();
        assert!(accepted.accepted);
        if cycle == 0 {
            assert_eq!(accepted.id, Some(1));
        }
        c.sessions[0].connection += 1;
        assert!(c.sessions[0].packet(122, &report).is_err());
        c.sessions[0].connection -= 1;
        assert!(c.sessions[0].packet(122, &report[..16]).is_err());
        for _ in 0..64 {
            c.sessions[0].packet(122, &report).unwrap();
        }
        assert!(c.sessions[0].packet(122, &report).is_err());
        assert!(c.shared.lock().unwrap().model.bombs.pending());
        assert_eq!(
            reason(c.sessions[0].packet(118, &bomb(0, 3, 1, key)).unwrap()),
            "owner_capacity_reserved"
        );
        for s in &mut c.sessions {
            let spawn = s.inbox.try_recv().unwrap();
            assert_eq!(spawn.packets[0].1.opcode, 159);
            let deadline = s.inbox.try_recv().unwrap();
            assert_eq!(deadline.packets[0].1.opcode, 158);
            assert!(s.valid(&deadline));
            s.finish(&deadline).unwrap();
            assert!(s.inbox.try_recv().is_err());
        }
        assert!(!c.shared.lock().unwrap().model.bombs.pending());
        {
            let mut r = c.shared.lock().unwrap();
            r.model.end(c.round).unwrap();
        }
        // A tail can be observed during Ending, but never emits a reply.
        c.sessions[1].packet(122, &report).unwrap();
        {
            let mut r = c.shared.lock().unwrap();
            for key in &c.keys {
                r.model.refreshed(*key, c.round).unwrap();
            }
        }
        c.sessions[0].packet(122, &report).unwrap();
        assert!(!c.shared.lock().unwrap().model.bombs.pending());
        if cycle == 0 {
            let mut r = c.shared.lock().unwrap();
            r.model.ready(c.keys[1]).unwrap();
            c.round = r.model.begin(c.keys[0]).unwrap();
            for key in &c.keys {
                r.model.ack(*key, c.round).unwrap();
            }
            for member in r.model.members.values_mut() {
                member.item_stats = stats;
            }
        }
    }
}
#[test]
fn cancellation_and_report_policy_follow_selected_map_and_explicit_enable() {
    let mut c = cancellation_case();
    let report = report122();
    {
        let mut r = c.shared.lock().unwrap();
        r.selected_map = 1;
    }
    assert!(c.sessions[0].packet(122, &report).is_err());
    let key = crate::room::wire_key(c.round).unwrap();
    assert!(
        c.sessions[0]
            .packet(118, &cancelled_bomb(1, key))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    for s in &mut c.sessions {
        s.inbox.try_recv().unwrap();
        s.inbox.try_recv().unwrap();
    }
    {
        let mut r = c.shared.lock().unwrap();
        r.selected_map = 0;
        r.rules.map_bomb_cancellation = false;
    }
    assert!(c.sessions[0].packet(122, &report).is_err());
    c.shared.lock().unwrap().rules.map_bomb_cancellation = true;
    c.sessions[0].packet(122, &report).unwrap();
    assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
}

#[test]
fn durable_box_claim_waits_for_fifth_full_delivery_and_reset_restores_hit_count() {
    let mut c = case(2);
    c.shared.lock().unwrap().model.terrain = Some(crate::terrain::tests::durable_items_map());
    {
        let mut r = c.shared.lock().unwrap();
        r.model.terrain.as_mut().unwrap().begin(c.round);
    }
    let key = crate::room::wire_key(c.round).unwrap();
    for serial in 1..=5 {
        assert!(
            c.sessions[0]
                .packet(118, &bomb(0, serial, 1, key))
                .unwrap()
                .bomb
                .unwrap()
                .accepted
        );
        let mut deadlines = Vec::new();
        for s in &mut c.sessions {
            s.inbox.try_recv().unwrap();
            deadlines.push(s.inbox.try_recv().unwrap());
        }
        c.sessions[0].finish(&deadlines[0]).unwrap();
        assert_eq!(
            c.sessions[0]
                .packet(142, &reveal(0, 2, 3))
                .unwrap()
                .terrain_notice,
            Some("no_current_committed_clearance")
        );
        c.sessions[1].finish(&deadlines[1]).unwrap();
        let expected = if serial == 5 {
            "revealed_current_hidden_cell"
        } else {
            "no_current_committed_clearance"
        };
        assert_eq!(
            c.sessions[0]
                .packet(142, &reveal(0, 2, 3))
                .unwrap()
                .terrain_notice,
            Some(expected)
        );
        let claim = c.sessions[0]
            .packet(124, &pickup(0, 2, 3, 27, 0, key))
            .unwrap()
            .pickup
            .unwrap();
        assert_eq!(claim.accepted, serial == 5);
    }
    confirmations(&mut c);
    {
        let mut r = c.shared.lock().unwrap();
        r.model.end(c.round).unwrap();
        for key in &c.keys {
            r.model.refreshed(*key, c.round).unwrap();
        }
        r.model.ready(c.keys[1]).unwrap();
        c.round = r.model.begin(c.keys[0]).unwrap();
        for key in &c.keys {
            r.model.ack(*key, c.round).unwrap();
        }
        assert!(
            r.model
                .terrain
                .as_ref()
                .unwrap()
                .clearance(c.round, 2, 3)
                .is_none()
        );
        assert!(
            r.model
                .terrain
                .as_ref()
                .unwrap()
                .clearance(c.round - 1, 2, 3)
                .is_none()
        );
    }
    assert!(
        !c.sessions[0]
            .packet(124, &pickup(0, 2, 3, 27, 0, key))
            .unwrap()
            .pickup
            .unwrap()
            .accepted
    );
}

#[test]
fn desert_tent_origin_clears_only_vertical_boxes_after_both_blast_writes() {
    let mut c = case(2);
    // This five-cell cross is from Desert00 (row 1, column 3), KR 00967.
    // The surrounding room and bomb reports are synthetic.
    let horizontal = [(1, 2), (1, 4)];
    let vertical = [(0, 3), (2, 3)];
    let mut kinds = vec![0u8; 195];
    for (row, column) in horizontal.into_iter().chain(vertical) {
        kinds[usize::from(row) * 15 + usize::from(column)] = 2;
    }
    let mut ray_ports = vec![0b1111; 195];
    ray_ports[15 + 3] = 0b1010;
    let profile: crate::terrain::Config = serde_json::from_value(serde_json::json!({
        "width": 15,
        "height": 13,
        "kinds": kinds,
        "ray_ports": ray_ports,
        "map_sha256": "0".repeat(64),
        "seed_sha256": crate::sha256_hex(&kinds),
        "fixtures": {"map": crate::sha256_hex(b"map"), "start": crate::sha256_hex(b"start")},
        "maximum_power": 2,
    }))
    .unwrap();
    let mut terrain = profile.validate(b"map", b"start").unwrap();
    terrain.begin(c.round);
    c.shared.lock().unwrap().model.terrain = Some(terrain);
    let key = crate::room::wire_key(c.round).unwrap();
    assert!(
        c.sessions[0]
            .packet(118, &bomb_at(0, 1, 1, key, 1, 3))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let mut blasts = Vec::new();
    for session in &mut c.sessions {
        assert_eq!(session.inbox.try_recv().unwrap().packets[0].1.opcode, 159);
        let blast = session.inbox.try_recv().unwrap();
        assert_eq!(blast.packets[0].1.opcode, 158);
        blasts.push(blast);
    }
    c.sessions[0].finish(&blasts[0]).unwrap();
    let is_clear = |(row, column)| {
        c.shared
            .lock()
            .unwrap()
            .model
            .terrain
            .as_ref()
            .unwrap()
            .clearance(c.round, row, column)
            .is_some()
    };
    assert!(!vertical.into_iter().any(is_clear));
    c.sessions[1].finish(&blasts[1]).unwrap();
    assert!(vertical.into_iter().all(is_clear));
    assert!(!horizontal.into_iter().any(is_clear));
}

// Candidate Punch slice integration; these are server invariants, not a native oracle.
fn punch_case() -> Case {
    let c = case(2);
    {
        let mut r = c.shared.lock().unwrap();
        r.rules.item_policy = pickups::Policy::ReportDerivedPunch;
        let catalog = pickups::tests::punch_catalog();
        r.model.pickups = pickups::Round::begin(c.round, &catalog).unwrap();
        r.floor_catalog = catalog;
        let mut terrain = crate::terrain::tests::motion_map();
        terrain.begin(c.round);
        r.model.terrain = Some(terrain);
    }
    c
}
fn punch_body(slot: u8, id: u16, source_row: u8) -> Vec<u8> {
    let mut body = wire::BombMotion162 {
        context: 0,
        slot,
        selector: 3,
        bomb_id: id,
        source_row,
        source_column: 3,
        target_row: source_row - 1,
        target_column: 3,
    }
    .encode()
    .unwrap();
    body.extend(encoded(&[(1715, Width::U16), (1, Width::U16)]));
    body
}
fn punch_pickup(c: &mut Case) {
    let key = crate::room::wire_key(c.round).unwrap();
    assert!(
        c.sessions[0]
            .packet(124, &pickup(0, 5, 3, 18, 4, key))
            .unwrap()
            .pickup
            .unwrap()
            .accepted
    );
    confirmations(c);
}
fn punch_place(c: &mut Case, row: u8) -> (u16, Vec<Batch>) {
    punch_place_cell(c, row, 3)
}
fn punch_place_cell(c: &mut Case, row: u8, column: u8) -> (u16, Vec<Batch>) {
    let key = crate::room::wire_key(c.round).unwrap();
    let mut request = bomb(0, 1, 1, key);
    request[10] = write_uint(u64::from(row), Width::U8).unwrap()[0];
    request[11] = write_uint(u64::from(column), Width::U8).unwrap()[0];
    let id = c.sessions[0]
        .packet(118, &request)
        .unwrap()
        .bomb
        .unwrap()
        .id
        .unwrap();
    let mut deadlines = Vec::new();
    for session in &mut c.sessions {
        assert_eq!(session.inbox.try_recv().unwrap().packets[0].1.opcode, 159);
        deadlines.push(session.inbox.try_recv().unwrap());
    }
    (id, deadlines)
}

/// Drain the three server batches produced by a launched bomb: motion,
/// activation (138/state=1), and the landing explosion (158). The placement
/// fuse batch is intentionally left untouched by the caller; its old ticket
/// revision must be rejected after the move.
fn launched_batches(c: &mut Case, expected_motion: &[u8]) -> (Vec<Batch>, Vec<Batch>) {
    let mut motions = Vec::new();
    let mut landings = Vec::new();
    for session in &mut c.sessions {
        let motion = session.inbox.try_recv().unwrap();
        assert!(session.valid(&motion));
        assert_eq!(motion.packets[0].1.opcode, 162);
        assert_eq!(motion.packets[0].1.payload, expected_motion);
        let motion_due = motion.due;
        motions.push(motion);

        let activation = session.inbox.try_recv().unwrap();
        assert!(session.valid(&activation));
        assert_eq!(activation.packets[0].1.opcode, 138);
        assert!(activation.due.duration_since(motion_due) >= std::time::Duration::from_millis(590));

        let landing = session.inbox.try_recv().unwrap();
        assert!(session.valid(&landing));
        assert_eq!(landing.packets[0].1.opcode, 158);
        let activation_due = activation.due;
        assert!(
            landing.due.duration_since(activation_due) >= std::time::Duration::from_millis(1_990)
        );
        landings.push(landing);
    }
    (motions, landings)
}
#[test]
fn punch_keeps_deadline_quota_and_owner_then_commits_terrain_at_moved_root() {
    let mut c = punch_case();
    punch_pickup(&mut c);
    let (id, placement_deadlines) = punch_place(&mut c, 6);
    let request = punch_body(0, id, 6);
    assert!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let (_, mut deadlines) = launched_batches(&mut c, &request[..9]);
    assert_eq!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "bomb_already_moved"
    );
    let key = crate::room::wire_key(c.round).unwrap();
    assert_eq!(
        c.sessions[0]
            .packet(118, &bomb(0, 2, 1, key))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "owner_capacity_reserved"
    );
    for (i, session) in c.sessions.iter().enumerate() {
        assert!(session.prepare_delivery(&mut deadlines[i]).unwrap());
        assert!(deadlines[i].due >= placement_deadlines[i].due);
        assert_eq!(
            deadlines[i]
                .packets
                .iter()
                .map(|p| p.1.payload.len())
                .collect::<Vec<_>>(),
            [4, 13]
        );
        assert_eq!(
            deadlines[i].packets[0].1.payload,
            wire::rebind158(id).unwrap()
        );
        session.finish(&deadlines[i]).unwrap();
        let r = c.shared.lock().unwrap();
        assert_eq!(
            r.model
                .terrain
                .as_ref()
                .unwrap()
                .clearance(c.round, 5, 4)
                .is_some(),
            i == 1
        );
    }
    assert!(
        c.sessions[0]
            .packet(118, &bomb(0, 2, 1, key))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
}
// Down-one server controls; scoped native execution is recorded in #456.
#[test]
fn punch_down_queue_rollback_reserves_target_and_keeps_owner_quota_until_all_receipts() {
    let mut c = punch_case();
    punch_pickup(&mut c);
    let (id, placement_deadlines) = punch_place(&mut c, 6);
    let mut request = punch_body(0, id, 6);
    request[2] = write_uint(1, Width::U8).unwrap()[0];
    request[7] = write_uint(7, Width::U8).unwrap()[0];
    {
        let r = c.shared.lock().unwrap();
        for _ in 0..8 {
            r.channels[&c.keys[1].identity]
                .sender
                .try_send(Runtime::member_batch(c.keys[1], Some(c.round), 0, vec![]))
                .unwrap();
        }
    }
    assert!(c.sessions[0].packet(119, &request).is_err());
    assert!(c.sessions[0].inbox.try_recv().is_err());
    for _ in 0..8 {
        c.sessions[1].inbox.try_recv().unwrap();
    }
    assert!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let (_, mut deadlines) = launched_batches(&mut c, &request[..9]);
    {
        let r = c.shared.lock().unwrap();
        let terrain = r.model.terrain.as_ref().unwrap();
        let probe = crate::terrain::Bomb {
            id: id + 1,
            owner: 0,
            row: 7,
            column: 3,
            power: 1,
        };
        assert!(terrain.clone().place(probe.clone()).is_err());
        assert!(
            terrain
                .clone()
                .place(crate::terrain::Bomb { row: 6, ..probe })
                .is_ok()
        );
    }
    let key = crate::room::wire_key(c.round).unwrap();
    assert_eq!(
        c.sessions[0]
            .packet(118, &bomb(0, 2, 1, key))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "owner_capacity_reserved"
    );
    for (index, session) in c.sessions.iter().enumerate() {
        assert!(session.prepare_delivery(&mut deadlines[index]).unwrap());
        assert!(deadlines[index].due >= placement_deadlines[index].due);
        assert_eq!(
            deadlines[index].packets[0].1.payload,
            wire::rebind158(id).unwrap()
        );
        session.finish(&deadlines[index]).unwrap();
        if index == 0 {
            assert_eq!(
                c.sessions[0]
                    .packet(118, &bomb(0, 2, 1, key))
                    .unwrap()
                    .bomb
                    .unwrap()
                    .reason,
                "owner_capacity_reserved"
            );
        }
    }
    assert!(
        c.sessions[0]
            .packet(118, &bomb(0, 2, 1, key))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let mut blocked = punch_case();
    punch_pickup(&mut blocked);
    let (id, _) = punch_place(&mut blocked, 1);
    let mut request = punch_body(0, id, 1);
    request[2] = write_uint(1, Width::U8).unwrap()[0];
    request[7] = write_uint(2, Width::U8).unwrap()[0];
    for _ in 0..2 {
        assert_eq!(
            blocked.sessions[0]
                .packet(119, &request)
                .unwrap()
                .bomb
                .unwrap()
                .reason,
            "motion_terrain"
        );
        assert!(
            blocked
                .sessions
                .iter_mut()
                .all(|session| session.inbox.try_recv().is_err())
        );
    }
}

#[test]
fn punch_missing_item_transport_slot_foreign_owner_and_old_round_are_fenced() {
    let mut c = punch_case();
    let (id, _) = punch_place(&mut c, 6);
    let request = punch_body(0, id, 6);
    assert_eq!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "missing_punch"
    );
    punch_pickup(&mut c);
    c.sessions[0].connection += 1;
    assert!(c.sessions[0].packet(119, &request).is_err());
    c.sessions[0].connection -= 1;
    assert_eq!(
        c.sessions[0]
            .packet(119, &punch_body(1, id, 6))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "action_actor_mismatch"
    );
    c.shared
        .lock()
        .unwrap()
        .model
        .members
        .get_mut(&c.keys[1].identity)
        .unwrap()
        .punch = true;
    assert_eq!(
        c.sessions[1]
            .packet(119, &punch_body(1, id, 6))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "foreign_bomb"
    );
    c.shared
        .lock()
        .unwrap()
        .model
        .members
        .get_mut(&c.keys[0].identity)
        .unwrap()
        .life
        .death = Some(Instant::now());
    assert_eq!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "report_ineligible"
    );
    {
        let mut r = c.shared.lock().unwrap();
        r.model.end(c.round).unwrap();
        for key in &c.keys {
            r.model.refreshed(*key, c.round).unwrap();
        }
        for key in &c.keys[1..] {
            r.model.ready(*key).unwrap();
        }
        let round = r.model.begin(c.keys[0]).unwrap();
        assert!(r.model.members.values().all(|m| !m.punch));
        for key in &c.keys {
            r.model.ack(*key, round).unwrap();
        }
        r.model.members.get_mut(&c.keys[0].identity).unwrap().punch = true;
    }
    assert_eq!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "inactive_bomb"
    );
}
#[test]
fn punch_queue_and_terrain_failures_leave_retryable_original_ledger_and_root() {
    let mut c = punch_case();
    punch_pickup(&mut c);
    let (id, _) = punch_place(&mut c, 6);
    let request = punch_body(0, id, 6);
    {
        let r = c.shared.lock().unwrap();
        for _ in 0..8 {
            r.channels[&c.keys[1].identity]
                .sender
                .try_send(Runtime::member_batch(c.keys[1], Some(c.round), 0, vec![]))
                .unwrap_or_else(|_| panic!("fill peer queue"));
        }
    }
    assert!(c.sessions[0].packet(119, &request).is_err());
    assert!(c.sessions[0].inbox.try_recv().is_err());
    for _ in 0..8 {
        c.sessions[1].inbox.try_recv().unwrap();
    }
    assert!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let mut blocked = punch_case();
    punch_pickup(&mut blocked);
    let (id, _) = punch_place(&mut blocked, 3); // row2/col3 is a box.
    assert_eq!(
        blocked.sessions[0]
            .packet(119, &punch_body(0, id, 3))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "motion_terrain"
    );
    assert!(
        blocked
            .sessions
            .iter_mut()
            .all(|s| s.inbox.try_recv().is_err())
    );
    // The rejected candidate never marks the original ledger as already moved.
    assert_eq!(
        blocked.sessions[0]
            .packet(119, &punch_body(0, id, 3))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "motion_terrain"
    );
}

#[test]
fn queued_punch_cannot_survive_actor_departure_or_a_new_membership_visit() {
    let mut c = punch_case();
    punch_pickup(&mut c);
    let (id, _) = punch_place(&mut c, 6);
    assert!(
        c.sessions[0]
            .packet(119, &punch_body(0, id, 6))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let old_motion = c.sessions[1].inbox.try_recv().unwrap();
    assert!(c.sessions[1].valid(&old_motion));
    let old = c.keys[0];
    let replacement = {
        let mut r = c.shared.lock().unwrap();
        r.model.leave(old).unwrap();
        let replacement = r
            .model
            .enter(old.identity, old.connection + 1000, false)
            .unwrap();
        assert_ne!(replacement.visit, old.visit);
        assert!(!r.model.members[&old.identity].punch);
        replacement
    };
    assert!(!c.sessions[1].valid(&old_motion));
    assert!(!c.shared.lock().unwrap().model.current(old));
    assert!(c.shared.lock().unwrap().model.current(replacement));
    assert!(c.sessions[0].packet(119, &punch_body(0, id, 6)).is_err());
}

#[test]
fn admitted_punch_and_deadline_survive_actor_departure_in_current_player_round_only() {
    let mut c = punch_case();
    punch_pickup(&mut c);
    let (id, placement_deadlines) = punch_place(&mut c, 6);
    assert!(
        c.sessions[0]
            .packet(119, &punch_body(0, id, 6))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let (motions, mut deadlines) = launched_batches(&mut c, &punch_body(0, id, 6)[..9]);
    let motion = motions.into_iter().nth(1).unwrap();
    let actor = c.keys[0];
    {
        let mut r = c.shared.lock().unwrap();
        assert_eq!(
            r.model.depart_player(actor, Instant::now()).unwrap(),
            c.round
        );
        assert!(!r.model.current(actor));
        assert_eq!(r.model.phase, Phase::Armed { round: c.round });
    }
    // This is already-admitted work for a current bomb, not a new command
    // from the departed account. Both162 and its deadline must still agree.
    assert!(c.sessions[1].valid(&motion));
    assert!(c.sessions[0].packet(119, &punch_body(0, id, 6)).is_err());
    assert!(!c.sessions[0].valid(&placement_deadlines[0]));
    assert!(c.sessions[1].prepare_delivery(&mut deadlines[1]).unwrap());
    assert_eq!(
        deadlines[1].packets[0].1.payload,
        wire::rebind158(id).unwrap()
    );
    c.sessions[1].finish(&deadlines[1]).unwrap();
    {
        let r = c.shared.lock().unwrap();
        assert!(
            r.model
                .terrain
                .as_ref()
                .unwrap()
                .clearance(c.round, 5, 4)
                .is_some()
        );
    }
    assert!(!c.sessions[1].valid(&motion)); // retired allocation, no replay
    {
        let mut r = c.shared.lock().unwrap();
        r.model.end(c.round).unwrap();
        r.model.refreshed(c.keys[1], c.round).unwrap();
    }
    assert!(!c.sessions[1].valid(&motion));
    assert!(!c.sessions[1].valid(&deadlines[1]));
}

// Shoe contract input is a captured CP328 selector5 body; server assertions below
// verify admission/ownership/atomicity, not original KR physics.
fn shoe_body(slot: u8, id: u16) -> Vec<u8> {
    let captured = [
        0x5a, 0x5a, 0x5f, 0xa5, 0x68, 0x5c, 0x59, 0x59, 0x59, 0xa6, 0x81, 0xa5, 0x6a,
    ];
    let mut action = wire::BombAction119::decode(&captured).unwrap();
    action.motion.slot = slot;
    action.motion.bomb_id = id;
    let mut body = action.motion.encode().unwrap();
    body.extend(encoded(&[
        (u64::from(action.opaque_tail[0]), Width::U16),
        (u64::from(action.opaque_tail[1]), Width::U16),
    ]));
    body
}
fn shoe_case() -> Case {
    let c = punch_case();
    {
        let mut r = c.shared.lock().unwrap();
        r.rules.item_policy = pickups::Policy::ReportDerivedShoePunch;
        let catalog = pickups::tests::shoe_catalog();
        r.model.pickups = pickups::Round::begin(c.round, &catalog).unwrap();
        r.floor_catalog = catalog;
    }
    c
}
fn shoe_pickup(c: &mut Case) {
    let key = crate::room::wire_key(c.round).unwrap();
    assert!(
        c.sessions[0]
            .packet(124, &pickup(0, 4, 3, 17, 3, key))
            .unwrap()
            .pickup
            .unwrap()
            .accepted
    );
    confirmations(c);
    assert!(c.shared.lock().unwrap().model.members[&c.keys[0].identity].shoe);
}
fn cell_bomb(slot: u8, serial: u32, row: u8, column: u8, key: u32) -> Vec<u8> {
    let mut request = bomb(slot, serial, 1, key);
    request[10] = write_uint(u64::from(row), Width::U8).unwrap()[0];
    request[11] = write_uint(u64::from(column), Width::U8).unwrap()[0];
    request
}
#[test]
fn shoe_corridor_stays_reserved_until_all_deadlines_finish_then_quota_and_terrain_commit() {
    let mut c = shoe_case();
    shoe_pickup(&mut c);
    let (id, placement_deadlines) = punch_place(&mut c, 6);
    let body = shoe_body(0, id);
    assert!(
        c.sessions[0]
            .packet(119, &body)
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let (_, mut deadlines) = launched_batches(&mut c, &body[..9]);
    assert_eq!(
        c.sessions[0]
            .packet(119, &body)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "bomb_already_moved"
    );
    let key = crate::room::wire_key(c.round).unwrap();
    let request = cell_bomb(1, 2, 4, 3, key);
    for index in 0..2 {
        // Peer still has quota: rejection must be the shared transit corridor,
        // including after only the first recipient writes its deadline.
        assert_eq!(
            c.sessions[1]
                .packet(118, &request)
                .unwrap()
                .bomb
                .unwrap()
                .reason,
            "motion_path_reserved"
        );
        assert!(
            c.sessions[index]
                .prepare_delivery(&mut deadlines[index])
                .unwrap()
        );
        assert!(deadlines[index].due >= placement_deadlines[index].due);
        assert_eq!(
            deadlines[index]
                .packets
                .iter()
                .map(|p| p.1.payload.len())
                .collect::<Vec<_>>(),
            [4, 13]
        );
        assert_eq!(
            deadlines[index].packets[0].1.payload,
            wire::rebind158(id).unwrap()
        );
        c.sessions[index].finish(&deadlines[index]).unwrap();
        assert_eq!(
            c.shared
                .lock()
                .unwrap()
                .model
                .terrain
                .as_ref()
                .unwrap()
                .clearance(c.round, 3, 2)
                .is_some(),
            index == 1
        );
    }
    assert!(
        c.sessions[1]
            .packet(118, &request)
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    assert!(
        c.sessions[0]
            .packet(118, &cell_bomb(0, 2, 6, 3, key))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
}
#[test]
fn shoe_missing_item_wrong_transport_owner_life_and_round_are_fenced() {
    let mut c = shoe_case();
    let (id, _) = punch_place(&mut c, 6);
    let body = shoe_body(0, id);
    assert_eq!(
        c.sessions[0]
            .packet(119, &body)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "missing_shoe"
    );
    shoe_pickup(&mut c);
    c.sessions[0].connection += 1000;
    assert!(c.sessions[0].packet(119, &body).is_err());
    c.sessions[0].connection -= 1000;
    assert_eq!(
        c.sessions[0]
            .packet(119, &shoe_body(1, id))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "action_actor_mismatch"
    );
    c.shared
        .lock()
        .unwrap()
        .model
        .members
        .get_mut(&c.keys[1].identity)
        .unwrap()
        .shoe = true;
    assert_eq!(
        c.sessions[1]
            .packet(119, &shoe_body(1, id))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "foreign_bomb"
    );
    c.shared
        .lock()
        .unwrap()
        .model
        .members
        .get_mut(&c.keys[0].identity)
        .unwrap()
        .life
        .death = Some(Instant::now());
    assert_eq!(
        c.sessions[0]
            .packet(119, &body)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "report_ineligible"
    );
    {
        let mut r = c.shared.lock().unwrap();
        r.model.end(c.round).unwrap();
        for key in &c.keys {
            r.model.refreshed(*key, c.round).unwrap();
        }
        for key in &c.keys[1..] {
            r.model.ready(*key).unwrap();
        }
        let round = r.model.begin(c.keys[0]).unwrap();
        assert!(r.model.members.values().all(|m| !m.shoe && !m.punch));
        for key in &c.keys {
            r.model.ack(*key, round).unwrap();
        }
        r.model.members.get_mut(&c.keys[0].identity).unwrap().shoe = true;
    }
    assert_eq!(
        c.sessions[0]
            .packet(119, &body)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "inactive_bomb"
    );
}
#[test]
fn shoe_terrain_or_queue_rejection_can_retry_without_publishing_moved_root() {
    let mut c = shoe_case();
    shoe_pickup(&mut c);
    let (id, _) = punch_place(&mut c, 6);
    let body = shoe_body(0, id);
    {
        let mut r = c.shared.lock().unwrap();
        let mut terrain = crate::terrain::tests::blocked_shoe_map();
        terrain.begin(c.round);
        terrain
            .place(crate::terrain::Bomb {
                id,
                owner: 0,
                row: 6,
                column: 3,
                power: 1,
            })
            .unwrap();
        r.model.terrain = Some(terrain);
    }
    assert_eq!(
        c.sessions[0]
            .packet(119, &body)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "motion_terrain"
    );
    {
        let mut r = c.shared.lock().unwrap();
        let mut terrain = crate::terrain::tests::motion_map();
        terrain.begin(c.round);
        terrain
            .place(crate::terrain::Bomb {
                id,
                owner: 0,
                row: 6,
                column: 3,
                power: 1,
            })
            .unwrap();
        r.model.terrain = Some(terrain);
    }
    // Fill just one peer's queue: no recipient receives a partial move, and
    // neither ledger root nor its corridor is published before queue reserve.
    let sender = c.shared.lock().unwrap().channels[&c.keys[1].identity]
        .sender
        .clone();
    while sender
        .try_send(Runtime::member_batch(c.keys[1], Some(c.round), 0, vec![]))
        .is_ok()
    {}
    assert!(c.sessions[0].packet(119, &body).is_err());
    assert!(c.sessions[0].inbox.try_recv().is_err());
    while c.sessions[1].inbox.try_recv().is_ok() {}
    assert!(
        c.sessions[0]
            .packet(119, &body)
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
}
#[test]
fn admitted_shoe_corridor_and_peer_motion_survive_actor_departure_but_not_allocation_retirement() {
    let mut c = shoe_case();
    shoe_pickup(&mut c);
    let (id, placement_deadlines) = punch_place(&mut c, 6);
    assert!(
        c.sessions[0]
            .packet(119, &shoe_body(0, id))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let (motions, mut deadlines) = launched_batches(&mut c, &shoe_body(0, id)[..9]);
    let motion = motions.into_iter().nth(1).unwrap();
    {
        let mut r = c.shared.lock().unwrap();
        r.model.depart_player(c.keys[0], Instant::now()).unwrap();
    }
    assert!(c.sessions[1].valid(&motion));
    assert!(c.sessions[0].packet(119, &shoe_body(0, id)).is_err());
    let key = crate::room::wire_key(c.round).unwrap();
    let request = cell_bomb(1, 2, 4, 3, key);
    assert_eq!(
        c.sessions[1]
            .packet(118, &request)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "motion_path_reserved"
    );
    assert!(!c.sessions[1].valid(&placement_deadlines[1]));
    assert!(c.sessions[1].prepare_delivery(&mut deadlines[1]).unwrap());
    c.sessions[1].finish(&deadlines[1]).unwrap();
    assert!(!c.sessions[1].valid(&motion));
    // The corridor is released. The diagnostic allocator's separate existing
    // minimum-roster rule now rejects the sole survivor, instead of an old lease.
    assert_eq!(
        c.sessions[1]
            .packet(118, &request)
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "unsupported_roster"
    );
}

#[test]
fn punch_horizontal_queue_rollback_keeps_row_reservation_and_original_deadline() {
    let mut c = punch_case();
    punch_pickup(&mut c);
    let (id, placement_deadlines) = punch_place(&mut c, 6);
    let mut request = punch_body(0, id, 6);
    request[2] = write_uint(0, Width::U8).unwrap()[0];
    request[7] = write_uint(6, Width::U8).unwrap()[0];
    request[8] = write_uint(5, Width::U8).unwrap()[0];
    {
        let r = c.shared.lock().unwrap();
        for _ in 0..8 {
            r.channels[&c.keys[1].identity]
                .sender
                .try_send(Runtime::member_batch(c.keys[1], Some(c.round), 0, vec![]))
                .unwrap();
        }
    }
    assert!(c.sessions[0].packet(119, &request).is_err());
    assert!(c.sessions[0].inbox.try_recv().is_err());
    for _ in 0..8 {
        c.sessions[1].inbox.try_recv().unwrap();
    }
    assert!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let (_, mut deadlines) = launched_batches(&mut c, &request[..9]);
    {
        let r = c.shared.lock().unwrap();
        let terrain = r.model.terrain.as_ref().unwrap();
        let probe = crate::terrain::Bomb {
            id: id + 1,
            owner: 0,
            row: 6,
            column: 5,
            power: 1,
        };
        assert!(terrain.clone().place(probe.clone()).is_err());
        assert!(
            terrain
                .clone()
                .place(crate::terrain::Bomb { column: 3, ..probe })
                .is_ok()
        );
    }
    let key = crate::room::wire_key(c.round).unwrap();
    assert_eq!(
        c.sessions[0]
            .packet(118, &bomb(0, 2, 1, key))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "owner_capacity_reserved"
    );
    for (index, session) in c.sessions.iter().enumerate() {
        assert!(session.prepare_delivery(&mut deadlines[index]).unwrap());
        assert!(deadlines[index].due >= placement_deadlines[index].due);
        assert_eq!(
            deadlines[index].packets[0].1.payload,
            wire::rebind158(id).unwrap()
        );
        session.finish(&deadlines[index]).unwrap();
        if index == 0 {
            assert_eq!(
                c.sessions[0]
                    .packet(118, &bomb(0, 2, 1, key))
                    .unwrap()
                    .bomb
                    .unwrap()
                    .reason,
                "owner_capacity_reserved"
            );
        }
    }
    assert!(
        c.sessions[0]
            .packet(118, &bomb(0, 2, 1, key))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let mut blocked = punch_case();
    punch_pickup(&mut blocked);
    // The independent test terrain marks (5,4) static. Place at (5,2)
    // so the +two-column landing, rather than a fabricated wall, is blocked.
    let key = crate::room::wire_key(blocked.round).unwrap();
    let mut placement = bomb(0, 1, 1, key);
    placement[10] = write_uint(5, Width::U8).unwrap()[0];
    placement[11] = write_uint(2, Width::U8).unwrap()[0];
    let id = blocked.sessions[0]
        .packet(118, &placement)
        .unwrap()
        .bomb
        .unwrap()
        .id
        .unwrap();
    for session in &mut blocked.sessions {
        session.inbox.try_recv().unwrap();
        session.inbox.try_recv().unwrap();
    }
    let mut request = wire::BombMotion162 {
        context: 0,
        slot: 0,
        selector: 0,
        bomb_id: id,
        source_row: 5,
        source_column: 2,
        target_row: 5,
        target_column: 4,
    }
    .encode()
    .unwrap();
    request.extend(encoded(&[(1790, Width::U16), (1, Width::U16)]));
    for _ in 0..2 {
        assert_eq!(
            blocked.sessions[0]
                .packet(119, &request)
                .unwrap()
                .bomb
                .unwrap()
                .reason,
            "motion_terrain"
        );
        assert!(
            blocked
                .sessions
                .iter_mut()
                .all(|session| session.inbox.try_recv().is_err())
        );
    }
}

#[test]
fn horizontal_punch_cancellation_anywhere_on_row_rejects_without_partial_motion() {
    let mut c = punch_case();
    spawn_choices(&mut c, &[8]);
    {
        let mut r = c.shared.lock().unwrap();
        let mut maps = Arc::try_unwrap(r.maps.take().unwrap()).ok().unwrap();
        // The cancellation cell is behind the source, outside source3..target5.
        // The full-row policy must inspect it rather than assume a short path.
        let cfg: rules::BombCancellationConfig = serde_json::from_value(serde_json::json!({
            "map_sha256": "a".repeat(64), "cells": [[6, 2]]
        }))
        .unwrap();
        maps.choices[0].bomb_cancellation = Some(cfg.validate(&"a".repeat(64)).unwrap());
        r.maps = Some(Arc::new(maps));
        r.rules.map_bomb_cancellation = true;
    }
    punch_pickup(&mut c);
    let (id, _) = punch_place(&mut c, 6);
    let mut request = wire::BombMotion162 {
        context: 0,
        slot: 0,
        selector: 0,
        bomb_id: id,
        source_row: 6,
        source_column: 3,
        target_row: 6,
        target_column: 5,
    }
    .encode()
    .unwrap();
    request.extend(encoded(&[(1790, Width::U16), (1, Width::U16)]));
    for _ in 0..2 {
        assert_eq!(
            c.sessions[0]
                .packet(119, &request)
                .unwrap()
                .bomb
                .unwrap()
                .reason,
            "motion_terrain"
        );
        assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    }
    c.shared.lock().unwrap().rules.map_bomb_cancellation = false;
    assert!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    for session in &mut c.sessions {
        let batch = session.inbox.try_recv().unwrap();
        assert_eq!(batch.packets[0].1.opcode, 162);
        assert_eq!(batch.packets[0].1.payload, request[..9]);
    }
}

#[test]
fn selector2_queue_rollback_keeps_row_reservation_and_original_deadline() {
    let mut c = punch_case();
    punch_pickup(&mut c);
    let (id, placement_deadlines) = punch_place_cell(&mut c, 6, 4);
    let mut request = punch_body(0, id, 6);
    request[2] = write_uint(2, Width::U8).unwrap()[0];
    request[7] = write_uint(6, Width::U8).unwrap()[0];
    request[6] = write_uint(4, Width::U8).unwrap()[0];
    request[8] = write_uint(3, Width::U8).unwrap()[0];
    {
        let r = c.shared.lock().unwrap();
        for _ in 0..8 {
            r.channels[&c.keys[1].identity]
                .sender
                .try_send(Runtime::member_batch(c.keys[1], Some(c.round), 0, vec![]))
                .unwrap();
        }
    }
    assert!(c.sessions[0].packet(119, &request).is_err());
    assert!(c.sessions[0].inbox.try_recv().is_err());
    for _ in 0..8 {
        c.sessions[1].inbox.try_recv().unwrap();
    }
    assert!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let (_, mut deadlines) = launched_batches(&mut c, &request[..9]);
    {
        let r = c.shared.lock().unwrap();
        let terrain = r.model.terrain.as_ref().unwrap();
        let probe = crate::terrain::Bomb {
            id: id + 1,
            owner: 0,
            row: 6,
            column: 3,
            power: 1,
        };
        assert!(terrain.clone().place(probe.clone()).is_err());
        assert!(
            terrain
                .clone()
                .place(crate::terrain::Bomb { column: 4, ..probe })
                .is_ok()
        );
    }
    let key = crate::room::wire_key(c.round).unwrap();
    assert_eq!(
        c.sessions[0]
            .packet(118, &bomb(0, 2, 1, key))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "owner_capacity_reserved"
    );
    for (index, session) in c.sessions.iter().enumerate() {
        assert!(session.prepare_delivery(&mut deadlines[index]).unwrap());
        assert!(deadlines[index].due >= placement_deadlines[index].due);
        assert_eq!(
            deadlines[index].packets[0].1.payload,
            wire::rebind158(id).unwrap()
        );
        session.finish(&deadlines[index]).unwrap();
        if index == 0 {
            assert_eq!(
                c.sessions[0]
                    .packet(118, &bomb(0, 2, 1, key))
                    .unwrap()
                    .bomb
                    .unwrap()
                    .reason,
                "owner_capacity_reserved"
            );
        }
    }
    assert!(
        c.sessions[0]
            .packet(118, &bomb(0, 2, 1, key))
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    let mut blocked = punch_case();
    punch_pickup(&mut blocked);
    // The independent test terrain marks (5,4) static. Place at (5,2)
    // so the +two-column landing, rather than a fabricated wall, is blocked.
    let key = crate::room::wire_key(blocked.round).unwrap();
    let mut placement = bomb(0, 1, 1, key);
    placement[10] = write_uint(5, Width::U8).unwrap()[0];
    placement[11] = write_uint(5, Width::U8).unwrap()[0];
    let id = blocked.sessions[0]
        .packet(118, &placement)
        .unwrap()
        .bomb
        .unwrap()
        .id
        .unwrap();
    for session in &mut blocked.sessions {
        session.inbox.try_recv().unwrap();
        session.inbox.try_recv().unwrap();
    }
    let mut request = wire::BombMotion162 {
        context: 0,
        slot: 0,
        selector: 2,
        bomb_id: id,
        source_row: 5,
        source_column: 5,
        target_row: 5,
        target_column: 4,
    }
    .encode()
    .unwrap();
    request.extend(encoded(&[(2045, Width::U16), (1, Width::U16)]));
    for _ in 0..2 {
        assert_eq!(
            blocked.sessions[0]
                .packet(119, &request)
                .unwrap()
                .bomb
                .unwrap()
                .reason,
            "motion_terrain"
        );
        assert!(
            blocked
                .sessions
                .iter_mut()
                .all(|session| session.inbox.try_recv().is_err())
        );
    }
}

#[test]
fn selector2_cancellation_outside_endpoints_rejects_without_partial_motion() {
    let mut c = punch_case();
    spawn_choices(&mut c, &[8]);
    {
        let mut r = c.shared.lock().unwrap();
        let mut maps = Arc::try_unwrap(r.maps.take().unwrap()).ok().unwrap();
        // The cancellation cell is behind the source, outside source4..target3.
        // The full-row policy must inspect it rather than assume a short path.
        let cfg: rules::BombCancellationConfig = serde_json::from_value(serde_json::json!({
            "map_sha256": "a".repeat(64), "cells": [[6, 2]]
        }))
        .unwrap();
        maps.choices[0].bomb_cancellation = Some(cfg.validate(&"a".repeat(64)).unwrap());
        r.maps = Some(Arc::new(maps));
        r.rules.map_bomb_cancellation = true;
    }
    punch_pickup(&mut c);
    let (id, _) = punch_place_cell(&mut c, 6, 4);
    let mut request = wire::BombMotion162 {
        context: 0,
        slot: 0,
        selector: 2,
        bomb_id: id,
        source_row: 6,
        source_column: 4,
        target_row: 6,
        target_column: 3,
    }
    .encode()
    .unwrap();
    request.extend(encoded(&[(2045, Width::U16), (1, Width::U16)]));
    for _ in 0..2 {
        assert_eq!(
            c.sessions[0]
                .packet(119, &request)
                .unwrap()
                .bomb
                .unwrap()
                .reason,
            "motion_terrain"
        );
        assert!(c.sessions.iter_mut().all(|s| s.inbox.try_recv().is_err()));
    }
    c.shared.lock().unwrap().rules.map_bomb_cancellation = false;
    assert!(
        c.sessions[0]
            .packet(119, &request)
            .unwrap()
            .bomb
            .unwrap()
            .accepted
    );
    for session in &mut c.sessions {
        let batch = session.inbox.try_recv().unwrap();
        assert_eq!(batch.packets[0].1.opcode, 162);
        assert_eq!(batch.packets[0].1.payload, request[..9]);
    }
}
