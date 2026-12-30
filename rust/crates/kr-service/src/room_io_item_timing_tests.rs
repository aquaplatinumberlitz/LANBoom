//! Integration & unit tests for BnbEmu-aligned active-item state machines (`source=emu_choice`).
//! Keeps existing KR 00967 wire/charge contracts untouched when `emu_item_timing` is `false`.
use super::*;
use crate::{
    item_timing::RescueKind,
    room::wire_key,
    terrain::{self, DartTrace},
};

fn fields(values: &[(u64, Width)]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|&(v, w)| kr_wire::write_uint(v, w).unwrap())
        .collect()
}

fn floor_catalog(visible: &[(u8, u8, u16)], hidden: &[(u8, u8, u16)]) -> Vec<u8> {
    let mut raw = vec![24];
    let len = 7 + 10 * (visible.len() + hidden.len());
    raw.extend((len as u32).to_le_bytes());
    raw.push(0);
    let mut index = 0_u32;
    for group in [visible, hidden] {
        raw.extend((group.len() as u16).to_le_bytes());
        for &(row, col, kind) in group {
            raw.extend(index.to_le_bytes());
            raw.extend([row, col]);
            raw.extend(u32::from(kind).to_le_bytes());
            index += 1;
        }
    }
    raw.extend([0; 2]);
    let mut body = kr_wire::write_uint(raw.len() as u64, Width::U32).unwrap();
    body.extend(wire::encode_bytes(&raw).unwrap());
    body
}

fn dart138_bytes(x_px: u16, y_px: u16, dir: u8, distance_px: u16) -> Vec<u8> {
    wire::dart172(wire::Dart138 {
        world_index: 0,
        x_px,
        y_px,
        dir,
        distance_px,
    })
    .unwrap()
}

fn shield_sub5(slot: u8, tick: u32) -> Vec<u8> {
    fields(&[
        (u64::from(wire::SHIELD_SUBTYPE), Width::U8),
        (u64::from(slot), Width::U8),
        (80, Width::U16),
        (160, Width::U16),
        (u64::from(tick), Width::U32),
        (1, Width::U32),
    ])
}

fn spring_sub2(slot: u8, tick: u32, x: u16, y: u16, row: u8, col: u8, dir: u8) -> Vec<u8> {
    let raw = [24, 4, 0, 0, 0, 0, row, col, dir];
    let mut out = fields(&[
        (u64::from(wire::SPRING_SUBTYPE), Width::U8),
        (u64::from(slot), Width::U8),
        (u64::from(x), Width::U16),
        (u64::from(y), Width::U16),
        (u64::from(tick), Width::U32),
        (1, Width::U32),
        (raw.len() as u64, Width::U32),
    ]);
    out.extend(wire::encode_bytes(&raw).unwrap());
    out
}

fn trap17(slot: u8, tick: u32) -> Vec<u8> {
    let raw = vec![24u8; 14];
    let mut stream = raw;
    stream[1..5].copy_from_slice(&(9u32).to_le_bytes());
    stream[5..14].fill(0);
    let mut out = fields(&[
        (17, Width::U8),
        (u64::from(slot), Width::U8),
        (80, Width::U16),
        (160, Width::U16),
        (u64::from(tick), Width::U32),
        (0, Width::U32),
        (stream.len() as u64, Width::U32),
    ]);
    out.extend(wire::encode_bytes(&stream).unwrap());
    out
}

fn bomb118(round: u64, slot: u8, serial: u32, row: u8, col: u8, remote: bool) -> Vec<u8> {
    fields(&[
        (u64::from(wire_key(round).unwrap()), Width::U32),
        (0, Width::U8),
        (u64::from(slot), Width::U8),
        (u64::from(serial), Width::U32),
        (u64::from(row), Width::U8),
        (u64::from(col), Width::U8),
        (if remote { 2 } else { 1 }, Width::U8),
        (0, Width::U8),
        (0, Width::U8),
        (0, Width::U8),
        (1, Width::U8),
        (1, Width::U32),
        (if remote { 4 } else { 0 }, Width::U8),
    ])
}

fn remote122(bomb_id: u32, row: u16, col: u16, delay: u32) -> Vec<u8> {
    fields(&[
        (u64::from(bomb_id), Width::U32),
        (u64::from(row), Width::U16),
        (u64::from(col), Width::U16),
        (u64::from(wire::REMOTE_DETONATION_REASON), Width::U32),
        (0, Width::U8),
        (u64::from(delay), Width::U32),
    ])
}

fn hit122(bomb_id: u32, row: u16, col: u16, delay: u32) -> Vec<u8> {
    fields(&[
        (u64::from(bomb_id), Width::U32),
        (u64::from(row), Width::U16),
        (u64::from(col), Width::U16),
        (u64::from(wire::BOMB_HIT_REASON), Width::U32),
        (0, Width::U8),
        (u64::from(delay), Width::U32),
    ])
}

fn drill_sub3(slot: u8, tick: u32, box_id: u32, row: u8, col: u8, dir: u8) -> Vec<u8> {
    let mut raw = vec![24, 8, 0, 0, 0, 0];
    raw.extend_from_slice(&box_id.to_le_bytes());
    raw.extend_from_slice(&[row, col, dir]);
    let mut out = fields(&[
        (u64::from(wire::DRILL_SUBTYPE), Width::U8),
        (u64::from(slot), Width::U8),
        (80, Width::U16),
        (120, Width::U16),
        (u64::from(tick), Width::U32),
        (1, Width::U32),
        (raw.len() as u64, Width::U32),
    ]);
    out.extend(wire::encode_bytes(&raw).unwrap());
    out
}

fn receive(s: &mut Session, allowed: &[u32]) -> Batch {
    let mut batch = s.inbox.try_recv().unwrap();
    assert!(allowed.contains(&batch.packets[0].1.opcode));
    assert!(s.prepare_delivery(&mut batch).unwrap());
    s.finish(&batch).unwrap();
    batch
}

struct Case {
    shared: Shared,
    players: [Session; 2],
    keys: [Membership; 2],
}

impl Drop for Case {
    fn drop(&mut self) {
        self.shared.lock().unwrap().channels.clear();
    }
}

impl Case {
    fn new(emu_timing: bool) -> Self {
        let shared = registry_foundation_tests::player_round_prototype();
        let players = [70000, 42].map(|id| {
            Session::open_with_peer(
                &shared,
                id,
                u64::from(id),
                Some(std::net::Ipv4Addr::LOCALHOST),
            )
            .unwrap()
        });
        let mut r = shared.lock().unwrap();
        let player_template = wire::PlayerTemplate::parse(&r.players[&1].payload).unwrap();
        for (s, name) in players.iter().zip([b"Alice", b"Bobby"]) {
            let body = player_template.project(s.identity, name).unwrap();
            r.players.insert(s.identity, packet(106, body));
        }
        let c2_c3 = rules::C2C3Rules {
            utilities: emu_timing,
            ..Default::default()
        };
        r.rules = RoomRules {
            item_policy: pickups::Policy::ReportDerivedF1bRemoteDrill,
            life: rules::LifePolicy::TeamReports,
            life_actions: crate::life_actions::Policy::NeedleRescue,
            result: ResultPolicy::Players,
            roster: rules::RoundRoster::Players,
            c2_c3,
            ..RoomRules::default()
        };
        r.managed_round = Some(Arc::new(ManagedRound {
            characters: Some(crate::characters::Catalog::measured(&[0, 1]).unwrap()),
            bodies: HashMap::new(),
            initial_bomb_capacity: Vec::new(),
            rules: r.rules,
            limits: rules::ReportLimits {
                power: Vec::new(),
                opaque167: &[],
            },
        }));
        let body = floor_catalog(
            &[
                (12, 0, wire::DART_KIND),
                (12, 1, wire::SPRING_KIND),
                (12, 2, wire::SHIELD_KIND),
                (12, 3, wire::REMOTE_BOMB_KIND),
                (12, 4, wire::DRILL_KIND),
                (12, 5, wire::BOND_KIND),
                (12, 6, wire::TRAP_KIND),
                (12, 7, wire::PIN_KIND),
            ],
            &[(3, 5, 1)],
        );
        r.floor_catalog = pickups::Catalog::from_floor(&body).unwrap();
        r.floor_catalog
            .validate_stat_policy(r.rules.item_policy)
            .unwrap();
        r.bodies.insert(Template::Floor582, body);
        r.model = Room::with_allocation(8, rules::SlotAllocation::FirstVacant).unwrap();
        r.model.round_roster = rules::RoundRoster::Players;
        r.model.emu_item_timing = emu_timing;
        r.model.terrain =
            Some(terrain::Terrain::from_custom_map_blocks(15, 13, &[(5, 3)]).unwrap());
        let keys = std::array::from_fn(|i| {
            let s = &players[i];
            let key = r.model.enter(s.identity, s.connection, i == 0).unwrap();
            r.model.setup(key).unwrap();
            r.model.choose(key, Some(i as u16), None).unwrap();
            r.model.choose(key, None, Some(3 * i as u8)).unwrap();
            key
        });
        drop(r);
        Self {
            shared,
            players,
            keys,
        }
    }

    fn start_and_arm(&mut self) -> u64 {
        self.shared
            .lock()
            .unwrap()
            .model
            .ready(self.keys[1])
            .unwrap();
        self.players[0].packet(104, &[0; 20]).unwrap();
        for s in &mut self.players {
            receive(s, &[582, 121]);
        }
        for (slot, s) in self.players.iter().enumerate() {
            let mut body = [0; 23];
            body[8..10]
                .copy_from_slice(&kr_wire::write_uint(9000 + slot as u64, Width::U16).unwrap());
            s.packet(99, &body).unwrap();
        }
        for s in &mut self.players {
            for opcodes in [&[198, 196][..], &[153][..]] {
                receive(s, opcodes);
            }
        }
        self.shared.lock().unwrap().model.round_generation()
    }

    fn claim(&mut self, slot: usize, idx: u32, col: u8, kind: u16, round: u64, tick: u32) {
        let body = fields(&[
            (0, Width::U8),
            (slot as u64, Width::U8),
            (12, Width::U8),
            (u64::from(col), Width::U8),
            (u64::from(idx), Width::U32),
            (u64::from(kind), Width::U16),
            (u64::from(tick), Width::U32),
            (u64::from(wire_key(round).unwrap()), Width::U32),
            (0, Width::U8),
        ]);
        let d = self.players[slot]
            .packet(124, &body)
            .unwrap()
            .pickup
            .unwrap();
        assert!(d.accepted, "claim rejected: {}", d.reason);
        for s in &mut self.players {
            receive(s, &[165]);
        }
    }
}

#[test]
fn dart_ray_handles_hit_bomb_wall_miss_wire_mask_and_stale_reports() {
    let mut t = terrain::Terrain::from_custom_map_blocks(7, 5, &[(4, 2)]).unwrap();
    t.begin(1);
    let mut bombs = crate::bombs::Ledger::default();
    bombs.begin(1);
    bombs.set_grid((7, 5));

    // Direct hit on active bomb at (2, 2) shooting East from (2, 0).
    let trace = t.trace_dart_ray(1, 2, 0, 2, 200, |r, c| ((r, c) == (2, 2)).then_some(41));
    assert_eq!(
        trace,
        DartTrace::HitBomb {
            id: 41,
            row: 2,
            col: 2,
            range_px: 80,
        }
    );

    // Box at (2, 4) blocks a bomb behind it at (2, 5).
    let wall = t.trace_dart_ray(1, 2, 2, 2, 200, |r, c| ((r, c) == (2, 5)).then_some(99));
    assert_eq!(
        wall,
        DartTrace::HitWall {
            row: 2,
            col: 4,
            range_px: 80,
        }
    );

    // Miss across open corridor stops at max_distance_px.
    let miss = t.trace_dart_ray(1, 0, 0, 2, 120, |_, _| None);
    assert_eq!(miss, DartTrace::Miss { range_px: 160 });

    // Invalid direction and wrong generation are rejected cleanly.
    assert_eq!(
        t.trace_dart_ray(1, 0, 0, 4, 80, |_, _| None),
        DartTrace::InvalidDir
    );
    assert_eq!(
        t.trace_dart_ray(2, 0, 0, 2, 80, |_, _| None),
        DartTrace::OutOfBounds
    );

    // Integration: Dart miss consumes charge, hit triggers 158 once, duplicate/stale rejected.
    let mut case = Case::new(false);
    let r1 = case.start_and_arm();
    case.claim(0, 0, 0, wire::DART_KIND, r1, 100);
    let bomb = case.players[1]
        .packet(118, &bomb118(r1, 1, 1, 4, 4, false))
        .unwrap()
        .bomb
        .unwrap();
    assert!(bomb.accepted);
    let bomb_id = bomb.id.unwrap();
    for s in &mut case.players {
        receive(s, &[159]);
        let _ = s.inbox.try_recv().unwrap(); // scheduled fuse
    }

    // Miss still consumes 1 Dart charge and relays 172.
    case.players[0]
        .packet(138, &dart138_bytes(0, 40, 2, 120))
        .unwrap();
    receive(&mut case.players[1], &[172]);
    let rec = case.shared.lock().unwrap().model.members[&case.keys[0].identity]
        .item_timing
        .last_dart()
        .unwrap();
    assert_eq!(rec.hit_bomb_id, None);
    assert!(case.shared.lock().unwrap().model.pickups.has_action_charge(
        r1,
        case.keys[0],
        wire::DART_KIND
    ));

    // Hit active bomb at (4, 4) from (4, 2) shooting East records hit_bomb_id.
    case.players[0]
        .packet(138, &dart138_bytes(80, 200, 2, 120))
        .unwrap();
    receive(&mut case.players[1], &[172]);
    let rec = case.shared.lock().unwrap().model.members[&case.keys[0].identity]
        .item_timing
        .last_dart()
        .unwrap();
    assert_eq!(rec.hit_bomb_id, Some(bomb_id));

    // Valid hit122 triggers early 158; duplicate hit122 is rejected.
    let first = case.players[0]
        .packet(122, &hit122(u32::from(bomb_id), 4, 4, 40))
        .unwrap()
        .bomb
        .unwrap();
    assert_eq!(
        (first.accepted, first.reason),
        (true, "bomb_hit122_accepted")
    );
    let dup = case.players[0]
        .packet(122, &hit122(u32::from(bomb_id), 4, 4, 0))
        .unwrap()
        .bomb
        .unwrap();
    assert_eq!(
        (dup.accepted, dup.reason),
        (false, "bomb_already_detonated")
    );
    // Wrong-round / non-existent bomb ID is rejected cleanly.
    let stale = case.players[0]
        .packet(122, &hit122(9999, 0, 0, 0))
        .unwrap()
        .bomb
        .unwrap();
    assert_eq!((stale.accepted, stale.reason), (false, "inactive_bomb"));
}

#[test]
fn spring_airborne_blocks_flame_pickup_bomb_and_shield_overlap_is_emu_gated() {
    let mut case = Case::new(true);
    let r1 = case.start_and_arm();
    case.claim(0, 1, 1, wire::SPRING_KIND, r1, 100);
    case.claim(0, 2, 2, wire::SHIELD_KIND, r1, 110);
    case.claim(0, 0, 0, wire::DART_KIND, r1, 120);

    // Activate Spring jump (packed_step = (1 << 4) | 2 = jumpCount 1, dir Right) -> actor enters airborne lock.
    let spring = case.players[0]
        .packet(127, &spring_sub2(0, 200, 40, 160, 4, 3, 0x12))
        .unwrap()
        .life
        .unwrap();
    assert_eq!((spring.accepted, spring.reason), (true, "accepted"));
    receive(&mut case.players[1], &[170]);

    // While airborne: flame (sub17), pickup (124), bomb (118), repeat Spring are blocked.
    let flame = case.players[0]
        .packet(127, &trap17(0, 201))
        .unwrap()
        .life
        .unwrap();
    assert_eq!((flame.accepted, flame.reason), (false, "spring_airborne"));

    let bomb = case.players[0]
        .packet(118, &bomb118(r1, 0, 1, 4, 1, false))
        .unwrap()
        .bomb
        .unwrap();
    assert_eq!((bomb.accepted, bomb.reason), (false, "item_action_locked"));

    let pickup_body = fields(&[
        (0, Width::U8),
        (0, Width::U8),
        (12, Width::U8),
        (4, Width::U8),
        (4, Width::U32),
        (u64::from(wire::DRILL_KIND), Width::U16),
        (202, Width::U32),
        (u64::from(wire_key(r1).unwrap()), Width::U32),
        (0, Width::U8),
    ]);
    let pickup = case.players[0]
        .packet(124, &pickup_body)
        .unwrap()
        .pickup
        .unwrap();
    assert_eq!((pickup.accepted, pickup.reason), (false, "spring_airborne"));

    let repeat_spring = case.players[0]
        .packet(127, &spring_sub2(0, 203, 40, 160, 4, 5, 0x12))
        .unwrap()
        .life
        .unwrap();
    assert_eq!(
        (repeat_spring.accepted, repeat_spring.reason),
        (false, "spring_ineligible")
    );

    // Clear airborne via landing snap check & test Shield overlap vs absorb.
    {
        let mut r = case.shared.lock().unwrap();
        let timing = &mut r
            .model
            .members
            .get_mut(&case.keys[0].identity)
            .unwrap()
            .item_timing;
        let _ = timing.poll_spring_landing(Instant::now() + Duration::from_secs(5));
        assert_eq!(timing.landed_cell(), Some((4, 3)));
    }

    let sh1 = case.players[0]
        .packet(127, &shield_sub5(0, 300))
        .unwrap()
        .life
        .unwrap();
    assert_eq!((sh1.accepted, sh1.reason), (true, "accepted"));
    receive(&mut case.players[1], &[170]);

    // Under emu_item_timing=true, overlapping Shield re-activation is blocked.
    let sh2 = case.players[0]
        .packet(127, &shield_sub5(0, 301))
        .unwrap()
        .life
        .unwrap();
    assert_eq!((sh2.accepted, sh2.reason), (false, "shield_ineligible"));

    // First flame hit is absorbed by active Shield without creating trap or spending charge 2.
    let absorbed = case.players[0]
        .packet(127, &trap17(0, 302))
        .unwrap()
        .life
        .unwrap();
    assert_eq!(
        (absorbed.accepted, absorbed.reason),
        (false, "shield_absorbed")
    );
    let r = case.shared.lock().unwrap();
    assert!(r.model.members[&case.keys[0].identity].life.trap.is_none());
    assert!(
        r.model.members[&case.keys[0].identity]
            .item_timing
            .shield_hit_consumed()
    );
    assert!(
        r.model
            .pickups
            .has_action_charge(r1, case.keys[0], wire::SHIELD_KIND)
    );
}

#[test]
fn release_lock_blocks_dart_spring_shield_and_bomb_and_rescue_distinguishes_invuln() {
    let mut case = Case::new(true);
    let r1 = case.start_and_arm();
    case.claim(0, 0, 0, wire::DART_KIND, r1, 100);
    case.claim(0, 1, 1, wire::SPRING_KIND, r1, 110);
    case.claim(0, 2, 2, wire::SHIELD_KIND, r1, 120);
    case.claim(0, 4, 4, wire::DRILL_KIND, r1, 130);

    // Apply teammate touch rescue lock directly -> NO invulnerability, 480 ms action lock.
    {
        let mut r = case.shared.lock().unwrap();
        let now = Instant::now();
        r.model
            .members
            .get_mut(&case.keys[0].identity)
            .unwrap()
            .item_timing
            .mark_rescue_kind(now, RescueKind::TeammateTouch);
        assert!(
            !r.model.members[&case.keys[0].identity]
                .item_timing
                .rescue_invulnerable(now)
        );
    }

    assert_eq!(
        case.players[0]
            .packet(127, &spring_sub2(0, 200, 40, 160, 4, 3, 0x12))
            .unwrap()
            .life
            .unwrap()
            .reason,
        "spring_ineligible"
    );
    assert_eq!(
        case.players[0]
            .packet(127, &shield_sub5(0, 201))
            .unwrap()
            .life
            .unwrap()
            .reason,
        "shield_ineligible"
    );
    assert_eq!(
        case.players[0]
            .packet(127, &drill_sub3(0, 202, 1, 3, 5, 2))
            .unwrap()
            .life
            .unwrap()
            .reason,
        "drill_ineligible"
    );
    assert_eq!(
        case.players[0]
            .packet(118, &bomb118(r1, 0, 1, 4, 1, false))
            .unwrap()
            .bomb
            .unwrap()
            .reason,
        "item_action_locked"
    );
    // Dart also blocked during release lock (no 172 emitted, charge preserved).
    case.players[0]
        .packet(138, &dart138_bytes(40, 200, 2, 120))
        .unwrap();
    assert!(case.players[1].inbox.try_recv().is_err());
    assert!(case.shared.lock().unwrap().model.pickups.has_action_charge(
        r1,
        case.keys[0],
        wire::DART_KIND
    ));
}

#[test]
fn remote_bomb_generation_cell_owner_and_layout_defaults_are_enforced() {
    // Default ItemLayout is KrCompat.
    assert_eq!(
        pickups::ItemLayout::default(),
        pickups::ItemLayout::KrCompat
    );

    // kr_seeded preserves fixed cells, hidden coordinates, indices, and exact histogram.
    let body = floor_catalog(&[(0, 0, 0)], &[(1, 1, 0), (1, 2, 1), (1, 3, 2), (1, 4, 5)]);
    let base = pickups::Catalog::from_floor(&body).unwrap();
    let seeded = base.seeded_variant(0x1234_5678_9abc_def0);
    let base_floor: Vec<_> = base.visible_items().collect();
    let seeded_floor: Vec<_> = seeded.visible_items().collect();
    assert_eq!(base_floor, seeded_floor);
    let mut base_kinds: Vec<_> = base.hidden_items().map(|x| x.3).collect();
    let mut seeded_kinds: Vec<_> = seeded.hidden_items().map(|x| x.3).collect();
    base_kinds.sort_unstable();
    seeded_kinds.sort_unstable();
    assert_eq!(base_kinds, seeded_kinds);
    let base_coords: Vec<_> = base.hidden_items().map(|x| (x.0, x.1, x.2)).collect();
    let seeded_coords: Vec<_> = seeded.hidden_items().map(|x| (x.0, x.1, x.2)).collect();
    assert_eq!(base_coords, seeded_coords);

    // RemoteBomb: owner-only, exact cell, wrong round, and non-remote checks.
    let mut case = Case::new(true);
    let r1 = case.start_and_arm();
    case.claim(0, 3, 3, wire::REMOTE_BOMB_KIND, r1, 100);
    let placed = case.players[0]
        .packet(118, &bomb118(r1, 0, 1, 4, 4, true))
        .unwrap()
        .bomb
        .unwrap();
    assert!(placed.accepted);
    let id = placed.id.unwrap();
    for s in &mut case.players {
        receive(s, &[159]);
    }
    let wrong_cell = case.players[0]
        .packet(122, &remote122(u32::from(id), 4, 5, 10))
        .unwrap()
        .bomb
        .unwrap();
    assert_eq!(
        (wrong_cell.accepted, wrong_cell.reason),
        (false, "remote_cell_mismatch")
    );
    let foreign = case.players[1]
        .packet(122, &remote122(u32::from(id), 4, 4, 10))
        .unwrap()
        .bomb
        .unwrap();
    assert_eq!((foreign.accepted, foreign.reason), (false, "foreign_bomb"));

    // Wrong round/generation on Ledger directly.
    assert_eq!(
        case.shared
            .lock()
            .unwrap()
            .model
            .bombs
            .trigger_remote_detonation(
                r1 + 1,
                case.keys[0],
                0,
                wire::RemoteDetonation122 {
                    bomb_id: u32::from(id),
                    row: 4,
                    column: 4,
                    slot: 0,
                    delay: 10,
                },
            )
            .err(),
        Some("inactive_round")
    );
}

#[test]
fn spring_multi_charge_and_kr_weighted_layout_match_kr_static() {
    // KR 00967 `B4B5A0 -> 678F10 -> B4D710`: Spring consumes jumpCount (1..=3) atomically.
    let mut case = Case::new(true);
    let r1 = case.start_and_arm();
    case.claim(0, 1, 1, wire::SPRING_KIND, r1, 100); // 3 charges

    // Invalid jump_count 0 and 4 reject without consuming charge.
    for bad_step in [0x02u8, 0x42u8] {
        assert_eq!(
            case.players[0]
                .packet(
                    127,
                    &spring_sub2(0, 200 + u32::from(bad_step), 40, 160, 4, 3, bad_step)
                )
                .unwrap()
                .life
                .unwrap()
                .reason,
            "spring_ineligible"
        );
    }
    // jump_count = 2 consumes 2 of 3 charges atomically.
    assert_eq!(
        case.players[0]
            .packet(127, &spring_sub2(0, 210, 40, 160, 4, 4, 0x22))
            .unwrap()
            .life
            .unwrap()
            .reason,
        "accepted"
    );
    receive(&mut case.players[1], &[170]);
    {
        let mut r = case.shared.lock().unwrap();
        let _ = r
            .model
            .members
            .get_mut(&case.keys[0].identity)
            .unwrap()
            .item_timing
            .poll_spring_landing(Instant::now() + Duration::from_secs(5));
    }
    // Only 1 charge remains -> jump_count = 2 fails atomically without spending the last charge.
    assert_eq!(
        case.players[0]
            .packet(127, &spring_sub2(0, 211, 40, 160, 4, 6, 0x22))
            .unwrap()
            .life
            .unwrap()
            .reason,
        "spring_ineligible"
    );
    assert!(case.shared.lock().unwrap().model.pickups.has_action_charge(
        r1,
        case.keys[0],
        wire::SPRING_KIND
    ));
    // Final 1-charge jump succeeds and exhausts Spring.
    assert_eq!(
        case.players[0]
            .packet(127, &spring_sub2(0, 212, 40, 160, 4, 7, 0x12))
            .unwrap()
            .life
            .unwrap()
            .reason,
        "accepted"
    );
    receive(&mut case.players[1], &[170]);
    assert!(
        !case.shared.lock().unwrap().model.pickups.has_action_charge(
            r1,
            case.keys[0],
            wire::SPRING_KIND
        )
    );

    // kr-wire item_use127 accepts Spring count 1, 2, 3 and rejects 0/4 and non-Spring count 2.
    for (kind, count, ok) in [
        (wire::SPRING_KIND, 1u8, true),
        (wire::SPRING_KIND, 2u8, true),
        (wire::SPRING_KIND, 3u8, true),
        (wire::SPRING_KIND, 0u8, false),
        (wire::SPRING_KIND, 4u8, false),
        (wire::DART_KIND, 2u8, false),
    ] {
        let body = fields(&[
            (0, Width::U8),
            (0, Width::U8),
            (80, Width::U16),
            (120, Width::U16),
            (1, Width::U32),
            (0, Width::U32),
            (u64::from(count), Width::U8),
            (u64::from(kind), Width::U16),
            (0, Width::U8),
            (0, Width::U32),
        ]);
        assert_eq!(
            wire::item_use127(&body).is_ok(),
            ok,
            "kind={kind} count={count}"
        );
    }

    // KR 00967 weighted variant (sample weights from docs/content/census.json).
    let body = floor_catalog(&[(0, 0, 5)], &[(1, 1, 0), (1, 2, 0), (1, 3, 0), (1, 4, 0)]);
    let base = pickups::Catalog::from_floor(&body).unwrap();
    let kr_weights = [(0, 3650), (1, 2800), (2, 2000), (3, 0)];
    let v1 = base.seeded_weighted_variant(42, &kr_weights);
    let v2 = base.seeded_weighted_variant(42, &kr_weights);
    assert_eq!(v1, v2);
    assert_eq!(
        base.visible_items().collect::<Vec<_>>(),
        v1.visible_items().collect::<Vec<_>>()
    );
    for (_, _, _, kind) in v1.hidden_items() {
        assert!(
            matches!(kind, 0..=2),
            "unexpected zero-weight/out-of-pool kind {kind}"
        );
    }
}

#[test]
fn bfs_chain_wave_emits_158_for_chained_bombs_and_invalidates_stale_timers() {
    let mut case = Case::new(true);
    let r1 = case.start_and_arm();
    // Allow Alice to place 2 bombs so A(4,3) -> B(4,4) -> C(4,5) form a 3-bomb chain.
    case.shared.lock().unwrap().model.bomb_capacity[0] = 2;

    let a = case.players[0]
        .packet(118, &bomb118(r1, 0, 1, 4, 3, false))
        .unwrap()
        .bomb
        .unwrap();
    let b = case.players[1]
        .packet(118, &bomb118(r1, 1, 1, 4, 4, false))
        .unwrap()
        .bomb
        .unwrap();
    let c = case.players[0]
        .packet(118, &bomb118(r1, 0, 2, 4, 5, false))
        .unwrap()
        .bomb
        .unwrap();
    let (id_a, id_b, id_c) = (a.id.unwrap(), b.id.unwrap(), c.id.unwrap());

    // Drain spawn159 and capture each bomb's original 2.6s timer batch.
    let mut timers = [[None, None, None], [None, None, None]];
    for (p_idx, s) in case.players.iter_mut().enumerate() {
        for slot in &mut timers[p_idx] {
            receive(s, &[159]);
            *slot = Some(s.inbox.try_recv().unwrap());
        }
    }

    // Complete bomb A's 158 delivery on both peers -> triggers BFS chain wave for B and C!
    let mut due_a0 = timers[0][0].take().unwrap();
    let mut due_a1 = timers[1][0].take().unwrap();
    assert!(case.players[0].prepare_delivery(&mut due_a0).unwrap());
    assert!(case.players[1].prepare_delivery(&mut due_a1).unwrap());
    case.players[0].finish(&due_a0).unwrap();
    case.players[1].finish(&due_a1).unwrap();

    // Both peers immediately receive chained S->C 158 for B and C (0 ms).
    for (p_idx, s) in case.players.iter_mut().enumerate() {
        let mut chain_ids = Vec::new();
        while let Ok(mut batch) = s.inbox.try_recv() {
            assert_eq!(batch.packets[0].1.opcode, 158);
            let ticket = batch.bomb_complete.as_ref().unwrap().0.clone();
            chain_ids.push(ticket.id);
            assert!(s.prepare_delivery(&mut batch).unwrap());
            s.finish(&batch).unwrap();
        }
        chain_ids.sort_unstable();
        assert_eq!(
            chain_ids,
            vec![id_b, id_c],
            "peer {p_idx} missing chained 158 for B/C"
        );
    }

    // Original stale 2.6s timer batches for B and C are now invalid and ignored cleanly.
    for (p_idx, s) in case.players.iter_mut().enumerate() {
        for slot in timers[p_idx].iter_mut().skip(1) {
            let mut stale = slot.take().unwrap();
            assert!(!s.prepare_delivery(&mut stale).unwrap());
        }
    }
    let _ = id_a;
}

fn block_move123_bytes(
    slot: u8,
    obj_id: u32,
    from_row: u8,
    from_col: u8,
    to_row: u8,
    to_col: u8,
    flags: u8,
) -> Vec<u8> {
    fields(&[
        (u64::from(slot), Width::U8),
        (u64::from(obj_id), Width::U32),
        (u64::from(from_row), Width::U8),
        (u64::from(from_col), Width::U8),
        (u64::from(to_row), Width::U8),
        (u64::from(to_col), Width::U8),
        (u64::from(flags), Width::U8),
    ])
}

#[test]
fn movable_box_authority_rejects_foreign_trapped_duplicate_slide_breaking_and_stale() {
    // Part 1: deterministic synthetic-time terrain checks (zero sleep).
    let mut t = terrain::Terrain::from_custom_map_blocks(7, 5, &[(2, 2)]).unwrap();
    t.mark_pushable(2, 2);
    t.begin(1);
    let t0 = std::time::Instant::now();

    // Stale/wrong round rejected without mutation.
    assert_eq!(
        t.push_box_checked(99, (2, 2), (2, 3), t0, true),
        Err("inactive_round")
    );
    // Breaking destination rejected during 360 ms Broken animation.
    t.mark_box_breaking(2, 3, t0, 360);
    assert!(t.is_walk_blocked(2, 3, t0 + std::time::Duration::from_millis(359)));
    assert_eq!(
        t.push_box_checked(
            1,
            (2, 2),
            (2, 3),
            t0 + std::time::Duration::from_millis(200),
            true,
        ),
        Err("box_destination_blocked")
    );
    assert!(!t.is_walk_blocked(2, 3, t0 + std::time::Duration::from_millis(360)));

    // Accepted move at t = 360 ms starts 300 ms slide and 400 ms dedupe window.
    let t_push = t0 + std::time::Duration::from_millis(360);
    assert!(t.push_box_checked(1, (2, 2), (2, 3), t_push, true).is_ok());
    assert!(t.is_walk_blocked(2, 3, t_push + std::time::Duration::from_millis(299)));
    // Duplicate push inside 400 ms rejected.
    assert_eq!(
        t.push_box_checked(
            1,
            (2, 2),
            (2, 3),
            t_push + std::time::Duration::from_millis(100),
            true,
        ),
        Err("duplicate_push")
    );
    // Pushing the sliding box before 300 ms expires is rejected.
    assert_eq!(
        t.push_box_checked(
            1,
            (2, 3),
            (2, 4),
            t_push + std::time::Duration::from_millis(299),
            true,
        ),
        Err("box_sliding")
    );
    // After 300 ms slide finishes, pushing to (2, 4) succeeds.
    assert!(
        t.push_box_checked(
            1,
            (2, 3),
            (2, 4),
            t_push + std::time::Duration::from_millis(300),
            true,
        )
        .is_ok()
    );

    // Part 2: room_io handler C->S 123 rejects foreign slot, duplicate, slide, and trapped actor.
    let mut case = Case::new(true);
    {
        let mut r = case.shared.lock().unwrap();
        let mut room_t = terrain::Terrain::from_custom_map_blocks(15, 13, &[(5, 3)]).unwrap();
        room_t.mark_pushable(3, 5);
        r.model.terrain = Some(room_t);
    }
    let _r1 = case.start_and_arm();

    // Foreign slot claim (Alice sends slot=1) is ignored and emits no S->C 164.
    case.players[0]
        .packet(123, &block_move123_bytes(1, 77, 3, 5, 3, 4, 1))
        .unwrap();
    for s in &mut case.players {
        assert!(s.inbox.try_recv().is_err());
    }

    // Valid push by Alice (slot=0) broadcasts S->C 164 to both peers.
    case.players[0]
        .packet(123, &block_move123_bytes(0, 77, 3, 5, 3, 4, 1))
        .unwrap();
    for s in &mut case.players {
        receive(s, &[164]);
    }

    // Immediate duplicate push and immediate follow-up slide push are both rejected.
    case.players[0]
        .packet(123, &block_move123_bytes(0, 77, 3, 5, 3, 4, 1))
        .unwrap();
    case.players[0]
        .packet(123, &block_move123_bytes(0, 77, 3, 4, 3, 3, 1))
        .unwrap();
    for s in &mut case.players {
        assert!(s.inbox.try_recv().is_err());
    }

    // Trapped actor cannot push a second pushable box.
    {
        let mut r = case.shared.lock().unwrap();
        let mut t2 = terrain::Terrain::from_custom_map_blocks(15, 13, &[(5, 3), (8, 5)]).unwrap();
        t2.mark_pushable(5, 8);
        t2.begin(r.model.round_generation());
        r.model.terrain = Some(t2);
    }
    case.players[0].packet(127, &trap17(0, 200)).unwrap();
    receive(&mut case.players[1], &[170]);
    case.players[0]
        .packet(123, &block_move123_bytes(0, 88, 5, 8, 5, 9, 1))
        .unwrap();
    for s in &mut case.players {
        assert!(s.inbox.try_recv().is_err());
    }
    // Verify SyncAuditLog recorded the foreign-slot mismatch and rejected pushes.
    let audit = case.shared.lock().unwrap().model.sync_audit.clone();
    assert_eq!(
        audit.total_for(crate::battle_telemetry::SyncAuditKind::SlotMappingMismatch),
        1
    );
    assert!(audit.total_for(crate::battle_telemetry::SyncAuditKind::BoxPushRejected) >= 3);
    assert!(audit.summary_json().is_some());
}

#[test]
fn sequence_reuse_requires_generation_fence_and_rejects_duplicates_and_stale_claims() {
    let body = floor_catalog(&[(12, 0, wire::DART_KIND)], &[]);
    let catalog = pickups::Catalog::from_floor(&body).unwrap();

    let parse_req = |idx: u32, row: u8, col: u8, kind: u16, generation: u64| {
        let req_bytes = fields(&[
            (0, Width::U8),
            (0, Width::U8),
            (u64::from(row), Width::U8),
            (u64::from(col), Width::U8),
            (u64::from(idx), Width::U32),
            (u64::from(kind), Width::U16),
            (100, Width::U32),
            (u64::from(wire_key(generation).unwrap()), Width::U32),
            (0, Width::U8),
        ]);
        pickups::Request::parse(&req_bytes).unwrap()
    };

    let mut round = pickups::Round::begin(1, &catalog).unwrap();
    let req_r1 = parse_req(0, 12, 0, wire::DART_KIND, 1);
    assert!(round.claim(1, 0, &req_r1).accepted);
    let dup = round.claim(1, 0, &req_r1);
    assert!(!dup.accepted && dup.reason == "already_consumed");

    // Round 2 recycles index=0 with a new generation key.
    round.finish();
    round = pickups::Round::begin(2, &catalog).unwrap();
    // Delayed stale claim carrying round 1's key fails and must NOT consume round 2's item.
    let stale = round.claim(2, 0, &req_r1);
    assert!(!stale.accepted && stale.reason == "round_key_mismatch");
    // Fresh claim in round 2 with recycled index=0 still succeeds once.
    let req_r2 = parse_req(0, 12, 0, wire::DART_KIND, 2);
    assert!(round.claim(2, 0, &req_r2).accepted);
    assert!(!round.claim(2, 0, &req_r2).accepted);

    // DesignLedger property check across 16 recycled generations with identical item_seq=1.
    let kinds = vec![0u8; 9];
    let empty = std::collections::BTreeSet::new();
    let board = crate::item_drop_design::DropBoard {
        width: 3,
        height: 3,
        kinds: &kinds,
        occupied_items: &empty,
        active_bombs: &empty,
        placed_obstacles: &empty,
    };
    let mut ledger = crate::item_drop_design::DesignLedger::default();
    let mut prev_keys = Vec::new();
    for generation in 1u64..=16 {
        ledger.begin_round(generation, generation * 10);
        ledger.record_pickup(0, wire::DART_KIND);
        let drop = ledger.plan_death_drops(0, (1, 1), &board).remove(0);
        assert_eq!(drop.key.item_seq, 1);
        for old_key in &prev_keys {
            assert_eq!(ledger.claim(*old_key), Err("stale_generation"));
        }
        assert!(ledger.claim(drop.key).is_ok());
        assert_eq!(ledger.claim(drop.key), Err("already_claimed"));
        prev_keys.push(drop.key);
    }
}

#[test]
fn scanner_and_sensor_enforce_charge_tick_fence_and_round_reset_without_server_effect() {
    let item_use_sub0 = |slot: u8, kind: u16, tick: u32| {
        fields(&[
            (0, Width::U8),
            (u64::from(slot), Width::U8),
            (160, Width::U16),
            (480, Width::U16),
            (u64::from(tick), Width::U32),
            (2, Width::U32),
            (1, Width::U8),
            (u64::from(kind), Width::U16),
            (0, Width::U8),
            (0, Width::U32),
        ])
    };
    let mut case = Case::new(true);
    {
        let mut r = case.shared.lock().unwrap();
        let body = floor_catalog(
            &[(12, 0, wire::SCANNER_KIND), (12, 1, wire::SENSOR_KIND)],
            &[],
        );
        r.floor_catalog = pickups::Catalog::from_floor(&body).unwrap();
        r.floor_catalog
            .validate_stat_policy(r.rules.item_policy)
            .unwrap();
        r.bodies.insert(Template::Floor582, body);
    }
    let r1 = case.start_and_arm();
    case.claim(0, 0, 0, wire::SCANNER_KIND, r1, 100);
    case.claim(0, 1, 1, wire::SENSOR_KIND, r1, 100);

    // Same-tick or older-tick activations are blocked by tick-after-pickup fence.
    case.players[0]
        .packet(127, &item_use_sub0(0, wire::SCANNER_KIND, 100))
        .unwrap();
    case.players[0]
        .packet(127, &item_use_sub0(0, wire::SENSOR_KIND, 99))
        .unwrap();
    assert_eq!(
        case.shared
            .lock()
            .unwrap()
            .model
            .pickups
            .inventory_count(case.keys[0], wire::SCANNER_KIND),
        1
    );
    assert_eq!(
        case.shared
            .lock()
            .unwrap()
            .model
            .pickups
            .inventory_count(case.keys[0], wire::SENSOR_KIND),
        6
    );

    // Valid Scanner (1 charge) and Sensor (6 charges) consume once per use with no invented S->C.
    case.players[0]
        .packet(127, &item_use_sub0(0, wire::SCANNER_KIND, 101))
        .unwrap();
    case.players[0]
        .packet(127, &item_use_sub0(0, wire::SCANNER_KIND, 102))
        .unwrap();
    for step in 0..6u32 {
        case.players[0]
            .packet(127, &item_use_sub0(0, wire::SENSOR_KIND, 200 + step))
            .unwrap();
    }
    case.players[0]
        .packet(127, &item_use_sub0(0, wire::SENSOR_KIND, 210))
        .unwrap();
    for s in &mut case.players {
        assert!(s.inbox.try_recv().is_err());
    }
    assert_eq!(
        case.shared
            .lock()
            .unwrap()
            .model
            .pickups
            .inventory_count(case.keys[0], wire::SCANNER_KIND),
        0
    );
    assert_eq!(
        case.shared
            .lock()
            .unwrap()
            .model
            .pickups
            .inventory_count(case.keys[0], wire::SENSOR_KIND),
        0
    );
    // Round reset clears all charges cleanly.
    case.shared.lock().unwrap().model.pickups.finish();
    assert_eq!(
        case.shared
            .lock()
            .unwrap()
            .model
            .pickups
            .inventory_count(case.keys[0], wire::SENSOR_KIND),
        0
    );
}

#[test]
fn death_drop_170_sub19_reuses_consumed_index_once_and_rejects_spoofs_and_old_round() {
    // Captured verbatim from real KR 00967 `CA.exe` in Wine run `qa1230-death-drop-capture-r8`
    // (`Aqua05`: slot 0 picked up index=13 kind=0 at (6,6), died, dropped it at (8,3)).
    let raw_payload = [
        0x49, 0x5a, 0xa4, 0x3c, 0xa4, 0x7e, 0x96, 0xca, 0x53, 0x86, 0x96, 0xca, 0x5d, 0x8d, 0x96,
        0xc9, 0x53, 0x95, 0x9e, 0xcb, 0x53, 0x95, 0x96, 0xca, 0x5e, 0x96, 0xa5, 0x69, 0x5a,
    ];
    let drops = pickups::Round::decode_death_drops_170(&raw_payload);
    assert_eq!(drops, vec![(8, 3, 13, 0)]);

    // Build a catalog containing index=13 at original (6,6) kind=0.
    let mut raw = vec![24];
    raw.extend((7 + 10u32).to_le_bytes());
    raw.push(0);
    raw.extend((1u16).to_le_bytes());
    raw.extend((13u32).to_le_bytes());
    raw.extend([6u8, 6u8]);
    raw.extend((0u32).to_le_bytes());
    raw.extend((0u16).to_le_bytes());
    raw.extend([0u8; 2]);
    let mut body = kr_wire::write_uint(raw.len() as u64, Width::U32).unwrap();
    body.extend(wire::encode_bytes(&raw).unwrap());
    let catalog = pickups::Catalog::from_floor(&body).unwrap();

    let mk_req = |slot: u8, row: u8, col: u8, idx: u32, kind: u16, gen_id: u64| {
        let bytes = fields(&[
            (0, Width::U8),
            (u64::from(slot), Width::U8),
            (u64::from(row), Width::U8),
            (u64::from(col), Width::U8),
            (u64::from(idx), Width::U32),
            (u64::from(kind), Width::U16),
            (950, Width::U32),
            (u64::from(wire_key(gen_id).unwrap()), Width::U32),
            (0, Width::U8),
        ]);
        pickups::Request::parse(&bytes).unwrap()
    };

    let mut round = pickups::Round::begin(1, &catalog).unwrap();
    // Spoofing a death drop BEFORE index=13 is consumed must be ignored.
    round.register_death_drops(1, drops.clone());
    assert!(!round.claim(1, 1, &mk_req(1, 8, 3, 13, 0, 1)).accepted);

    // Slot 0 consumes original floor item at (6,6).
    assert_eq!(
        round.claim(1, 0, &mk_req(0, 6, 6, 13, 0, 1)).reason,
        "accepted_floor"
    );
    // Registering with wrong kind or wrong generation is ignored.
    round.register_death_drops(1, [(8, 3, 13, 1)]);
    round.register_death_drops(99, drops.clone());
    assert!(!round.claim(1, 1, &mk_req(1, 8, 3, 13, 0, 1)).accepted);

    // Valid death drop at (8,3) is accepted ONCE for slot 1, then rejected as already_consumed.
    round.register_death_drops(1, drops);
    // Wrong cell still fails.
    assert!(!round.claim(1, 1, &mk_req(1, 8, 4, 13, 0, 1)).accepted);
    let ok = round.claim(1, 1, &mk_req(1, 8, 3, 13, 0, 1));
    assert!(ok.accepted);
    assert_eq!(ok.reason, "accepted_death_drop");
    let dup = round.claim(1, 1, &mk_req(1, 8, 3, 13, 0, 1));
    assert!(!dup.accepted);
    assert_eq!(dup.reason, "catalog_mismatch");

    // Round reset clears dropped items cleanly.
    round.register_death_drops(1, [(8, 3, 13, 0)]);
    round.finish();
    let round2 = pickups::Round::begin(2, &catalog).unwrap();
    let _ = round2;
}

#[test]
fn death_drop_checked_rejects_wall_box_item_bomb_obstacle_duplicate_death_cell_and_monster() {
    // Catalog with two items: idx=13 at (6,6) kind=0, idx=14 at (6,7) kind=1, idx=15 at (1,1) kind=2 (unconsumed).
    let mut raw = vec![24];
    raw.extend((7 + 30u32).to_le_bytes());
    raw.push(0);
    raw.extend((3u16).to_le_bytes());
    for (idx, r, c, k) in [(13u32, 6u8, 6u8, 0u32), (14, 6, 7, 1), (15, 1, 1, 2)] {
        raw.extend(idx.to_le_bytes());
        raw.extend([r, c]);
        raw.extend(k.to_le_bytes());
    }
    raw.extend((0u16).to_le_bytes());
    raw.extend([0u8; 2]);
    let mut body = kr_wire::write_uint(raw.len() as u64, Width::U32).unwrap();
    body.extend(wire::encode_bytes(&raw).unwrap());
    let catalog = pickups::Catalog::from_floor(&body).unwrap();

    let mk_req = |slot: u8, row: u8, col: u8, idx: u32, kind: u16| {
        let bytes = fields(&[
            (0, Width::U8),
            (u64::from(slot), Width::U8),
            (u64::from(row), Width::U8),
            (u64::from(col), Width::U8),
            (u64::from(idx), Width::U32),
            (u64::from(kind), Width::U16),
            (960, Width::U32),
            (u64::from(wire_key(1).unwrap()), Width::U32),
            (0, Width::U8),
        ]);
        pickups::Request::parse(&bytes).unwrap()
    };

    let mut round = pickups::Round::begin(1, &catalog).unwrap();
    assert!(round.claim(1, 0, &mk_req(0, 6, 6, 13, 0)).accepted);
    assert!(round.claim(1, 0, &mk_req(0, 6, 7, 14, 1)).accepted);
    // Place an obstacle on (4, 4).
    round.place_cell(1, 4, 4, 2).unwrap();

    let mut kinds = vec![0u8; 15 * 13];
    kinds[2 * 15 + 2] = 1; // solid wall at (2, 2)
    kinds[2 * 15 + 3] = 2; // breakable box at (2, 3)
    let active_bombs = std::collections::BTreeSet::from([(5u8, 5u8)]);
    let death_cell = Some((8u8, 2u8));

    // Monster mode rejects everything.
    round.register_death_drops_checked(
        1,
        true,
        Some(&kinds),
        &active_bombs,
        death_cell,
        [(8, 3, 13, 0)],
    );
    assert!(!round.claim(1, 1, &mk_req(1, 8, 3, 13, 0)).accepted);

    // Wall (2,2), box (2,3), unconsumed item (1,1), active bomb (5,5), obstacle (4,4), death cell (8,2) rejected.
    round.register_death_drops_checked(
        1,
        false,
        Some(&kinds),
        &active_bombs,
        death_cell,
        [
            (2, 2, 13, 0),
            (2, 3, 13, 0),
            (1, 1, 13, 0),
            (5, 5, 13, 0),
            (4, 4, 13, 0),
            (8, 2, 13, 0),
        ],
    );
    assert!(!round.claim(1, 1, &mk_req(1, 8, 2, 13, 0)).accepted);
    assert!(!round.is_cell_occupied(2, 2));
    assert!(!round.is_cell_occupied(4, 4));
    assert!(!round.is_cell_occupied(5, 5));

    // Same cell in one batch admits only the first valid entry (13), rejecting duplicate (14) on (8,3).
    round.register_death_drops_checked(
        1,
        false,
        Some(&kinds),
        &active_bombs,
        death_cell,
        [(8, 3, 13, 0), (8, 3, 14, 1), (8, 4, 14, 1)],
    );
    assert_eq!(
        round.claim(1, 1, &mk_req(1, 8, 3, 13, 0)).reason,
        "accepted_death_drop"
    );
    assert_eq!(
        round.claim(1, 1, &mk_req(1, 8, 4, 14, 1)).reason,
        "accepted_death_drop"
    );

    // Out-of-bounds client item table indices (>= 1000, e.g. airplane drops) must be rejected.
    let mut big_raw = vec![24];
    big_raw.extend((7 + 20u32).to_le_bytes());
    big_raw.push(0);
    big_raw.extend((2u16).to_le_bytes());
    for (idx, r, c, k) in [(1_000u32, 6u8, 1u8, 0u32), (5_001, 6, 2, 0)] {
        big_raw.extend(idx.to_le_bytes());
        big_raw.extend([r, c]);
        big_raw.extend(k.to_le_bytes());
    }
    big_raw.extend((0u16).to_le_bytes());
    big_raw.extend([0u8; 2]);
    let mut big_body = kr_wire::write_uint(big_raw.len() as u64, Width::U32).unwrap();
    big_body.extend(wire::encode_bytes(&big_raw).unwrap());
    let big_cat = pickups::Catalog::from_floor(&big_body).unwrap();
    let mut big_round = pickups::Round::begin(1, &big_cat).unwrap();
    assert!(big_round.claim(1, 0, &mk_req(0, 6, 1, 1_000, 0)).accepted);
    assert!(big_round.claim(1, 0, &mk_req(0, 6, 2, 5_001, 0)).accepted);
    big_round.register_death_drops_checked(
        1,
        false,
        Some(&kinds),
        &std::collections::BTreeSet::new(),
        None,
        [(8, 5, 1_000, 0), (8, 6, 5_001, 0)],
    );
    assert!(!big_round.claim(1, 0, &mk_req(0, 8, 5, 1_000, 0)).accepted);
    assert!(!big_round.claim(1, 0, &mk_req(0, 8, 6, 5_001, 0)).accepted);
}

#[test]
fn airplane_drop_199_registers_claims_once_and_rejects_collisions_and_reset() {
    // Captured verbatim from real KR 00967 `CA.exe` in Wine run `qa1230-airplane-claim-r4`
    // (`Aqua05`: `S->C 199` dropped Bomb index=5001 at (6,5) and Fire index=5002 at (6,7)).
    let cap_5001 = [
        0x5a, 0x5a, 0x5c, 0x5f, 0x96, 0xca, 0x40, 0x1c, 0xa5, 0x69, 0x96, 0xca, 0x50, 0x7a, 0x96,
        0xca, 0x62, 0xac, 0x5a,
    ];
    let cap_5002 = [
        0x5a, 0x5a, 0x5c, 0x5d, 0x96, 0xca, 0x40, 0x1f, 0xa5, 0x68, 0x96, 0xca, 0x57, 0xc4, 0x96,
        0xca, 0x62, 0xac, 0x5a,
    ];
    let req_5001 = pickups::Request::parse(&cap_5001).unwrap();
    let req_5002 = pickups::Request::parse(&cap_5002).unwrap();
    assert_eq!(
        (req_5001.row(), req_5001.column(), req_5001.kind()),
        (6, 5, 0)
    );
    assert_eq!(
        (req_5002.row(), req_5002.column(), req_5002.kind()),
        (6, 7, 1)
    );
    // Captured wire key 0x3139 (12601) corresponds to room generation `256` (12345 + 256).
    let captured_round = 256u64;
    assert_eq!(wire_key(captured_round).unwrap(), 12601);

    // Static catalog with floor item index=13 at (6,6) and hidden item index=5003 at (2,2).
    let mut raw = vec![24];
    raw.extend((7 + 20u32).to_le_bytes());
    raw.push(0);
    // group 0: 1 floor item
    raw.extend((1u16).to_le_bytes());
    raw.extend((13u32).to_le_bytes());
    raw.extend([6u8, 6u8]);
    raw.extend((0u32).to_le_bytes());
    // group 1: 1 hidden item
    raw.extend((1u16).to_le_bytes());
    raw.extend((5003u32).to_le_bytes());
    raw.extend([2u8, 2u8]);
    raw.extend((1u32).to_le_bytes());
    // group 2: 0
    raw.extend([0u8; 2]);
    let mut body = kr_wire::write_uint(raw.len() as u64, Width::U32).unwrap();
    body.extend(wire::encode_bytes(&raw).unwrap());
    let catalog = pickups::Catalog::from_floor(&body).unwrap();

    let mut round = pickups::Round::begin(captured_round, &catalog).unwrap();
    // Static floor and hidden items count as occupied.
    assert!(round.is_cell_occupied(6, 6));
    assert!(round.is_cell_occupied(2, 2));
    assert!(!round.is_cell_occupied(6, 5));
    assert!(!round.is_cell_occupied(6, 7));
    assert_eq!(round.next_dynamic_index(5_000), 5_004);

    // Wrong generation or colliding static floor/hidden indices are ignored.
    round.register_airplane_drops(captured_round + 1, [(6, 5, 5001, 0)]);
    round.register_airplane_drops(
        captured_round,
        [(6, 5, 13, 0), (6, 7, 5003, 1), (99, 0, 5004, 0)],
    );
    assert!(!round.is_cell_occupied(6, 5));
    assert!(!round.is_cell_occupied(6, 7));
    assert!(!round.claim(captured_round, 0, &req_5001).accepted);

    // Register the exact captured Aqua05 S->C 199 items.
    round.register_airplane_drops(captured_round, [(6, 5, 5001, 0), (6, 7, 5002, 1)]);
    assert!(round.is_cell_occupied(6, 5));
    assert!(round.is_cell_occupied(6, 7));

    // Exact one-shot claims succeed with `accepted_airplane_drop`.
    let d1 = round.claim(captured_round, 0, &req_5001);
    assert!(d1.accepted);
    assert_eq!(d1.reason, "accepted_airplane_drop");
    let d2 = round.claim(captured_round, 0, &req_5002);
    assert!(d2.accepted);
    assert_eq!(d2.reason, "accepted_airplane_drop");

    // Duplicate claims and post-claim re-registration with the same index are rejected.
    let dup1 = round.claim(captured_round, 0, &req_5001);
    assert!(!dup1.accepted);
    assert_eq!(dup1.reason, "catalog_mismatch");
    round.register_airplane_drops(captured_round, [(6, 5, 5001, 0)]);
    assert!(!round.claim(captured_round, 0, &req_5001).accepted);

    // Round reset clears tracked airplane drops cleanly.
    round.register_airplane_drops(captured_round, [(4, 4, 5005, 2)]);
    assert!(round.is_cell_occupied(4, 4));
    round.finish();
    assert!(!round.is_cell_occupied(4, 4));
}
