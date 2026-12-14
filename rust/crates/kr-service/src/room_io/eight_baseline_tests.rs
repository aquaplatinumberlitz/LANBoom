use super::*;
use crate::life::Report;
fn armed() -> (Room, [Membership; 8], u64) {
    let mut room = Room::with_capacity(8).unwrap();
    let keys = std::array::from_fn(|i| {
        let k = room.enter(i as u32 + 1, i as u64 + 31, i == 0).unwrap();
        room.setup(k).unwrap();
        if i > 0 {
            room.ready(k).unwrap();
        }
        k
    });
    let round = room.begin(keys[0]).unwrap();
    for k in keys {
        room.ack(k, round).unwrap();
    }
    (room, keys, round)
}
fn report(slot: u8, subtype: u8, tick: u32) -> Report {
    Report {
        slot,
        subtype,
        tick,
        digest: format!("{slot}:{subtype}:{tick}"),
        forward: None,
    }
}
#[test]
fn eight_native_accepted_cp210_rank_hashes_are_wire_regression_only() {
    for (team, hash) in [
        (
            0,
            "3ce601dd5323d5a0f5fae33c932da1f92f4129c2d33b3a681260eb961f1a33a5",
        ),
        (
            1,
            "5efff3e6576d7241a58b889e27b1f085e66c9313ecfd6a74ade4c630469551bf",
        ),
    ] {
        let body = crate::four_results::rank_body(&[0, 1, 0, 1, 0, 1, 0, 1], team).unwrap();
        assert_eq!(body.len(), 1082);
        assert_eq!(crate::sha256_hex(&body), hash);
    }
    assert!(crate::four_results::rank_body(&[0; 7], 0).is_err());
}
#[test]
fn eight_waits_all_seven_distinct_life_writes_then_current_witness_and_fences_loss() {
    let (mut room, keys, round) = armed();
    let at = Instant::now();
    for slot in [0, 2, 4, 6] {
        let life = &mut room.members.get_mut(&(slot as u32 + 1)).unwrap().life;
        assert!(life.apply(slot, &report(slot, 17, 1), at, None).accepted);
        assert!(life.apply(slot, &report(slot, 19, 2), at, None).accepted);
    }
    let witness = &mut room.members.get_mut(&2).unwrap().life;
    assert!(
        witness
            .apply(1, &report(1, 21, 1), at + Duration::from_secs(1), None)
            .accepted
    );
    let targets = keys[1..].to_vec();
    room.members
        .get_mut(&1)
        .unwrap()
        .life
        .forward_report_targets("death", &targets)
        .unwrap();
    for target in &targets[..6] {
        room.members
            .get_mut(&1)
            .unwrap()
            .life
            .report_delivered("death", *target);
        assert_eq!(
            crate::four_results::winner(&room, at + Duration::from_secs(8)),
            None
        );
    }
    room.members
        .get_mut(&1)
        .unwrap()
        .life
        .report_delivered("death", targets[5]);
    assert_eq!(
        crate::four_results::winner(&room, at + Duration::from_secs(8)),
        None
    );
    room.members
        .get_mut(&1)
        .unwrap()
        .life
        .report_delivered("death", targets[6]);
    assert_eq!(
        crate::four_results::winner(&room, at + Duration::from_secs(8)),
        Some(1)
    );
    room.fence_eight(keys[7]).unwrap();
    assert!(!room.deliverable(keys[0], Some(round)));
    assert!(room.enter(8, 999, false).is_err());
    assert_eq!(room.host, Some(1));
}
#[test]
fn eight_barrier_needs_eighth_ack_and_measured_bomb_capacities() {
    let mut room = Room::with_capacity(8).unwrap();
    let keys: [Membership; 8] = std::array::from_fn(|i| {
        let k = room.enter(i as u32 + 1, i as u64 + 41, i == 0).unwrap();
        room.setup(k).unwrap();
        if i > 0 {
            room.ready(k).unwrap();
        }
        k
    });
    assert!(room.enter(9, 77, false).is_err());
    let round = room.begin(keys[0]).unwrap();
    for k in &keys[..7] {
        assert!(!room.ack(*k, round).unwrap());
    }
    assert!(room.ack(keys[7], round).unwrap());
    assert_eq!(room.bomb_capacity, [1, 2, 1, 1, 2, 1, 1, 1]);
    let endpoints: Vec<_> = (0..8).map(|i| (0x0a4d0002 + i, 32001 + i as u16)).collect();
    assert_eq!(
        wire::peer153(&[0; 61], 12346, 7, &endpoints).unwrap().len(),
        205
    );
}
