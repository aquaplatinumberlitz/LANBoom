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
