#![deny(unsafe_code)]

use kr_service::room::{Membership, Room};
use kr_wire::{FRAME_OVERHEAD, HEADER_LEN, crypt, decode, kr00967};

fn loading_room() -> (Room, Membership, Membership, u64) {
    let mut room = Room::default();
    room.set_player_round();
    room.set_allow_coop_single_team_start(true);
    room.set_emit_f3_spawn_203_204(true);
    let host = room.enter(1, 11, true).unwrap();
    let guest = room.enter(2, 22, false).unwrap();
    room.setup(host).unwrap();
    room.setup(guest).unwrap();
    room.ready(guest).unwrap();
    let round = room.begin(host).unwrap();
    (room, host, guest, round)
}

#[test]
fn spawn_opt_in_defaults_off_and_requires_both_prerequisites() {
    let mut room = Room::default();
    assert!(!room.emit_f3_spawn_203_204());
    room.validate_emit_f3_spawn_203_204().unwrap();
    let host = room.enter(1, 11, true).unwrap();
    assert!(room.observe_f3_spawn_frame(host, 1).is_err());

    room.set_emit_f3_spawn_203_204(true);
    assert!(!room.emit_f3_monhost_132());
    assert_eq!(
        room.begin(host).unwrap_err().to_string(),
        "emit_f3_spawn_203_204 requires allow_coop_single_team_start",
    );
    room.set_allow_coop_single_team_start(true);
    assert_eq!(
        room.begin(host).unwrap_err().to_string(),
        "emit_f3_spawn_203_204 requires player_round",
    );
    room.set_player_round();
    room.validate_emit_f3_spawn_203_204().unwrap();
}

#[test]
fn r8_xor_recipe_is_preserved_under_outer_transport_crypt() {
    let mut logical_spawn = [0; 34];
    logical_spawn[..2].copy_from_slice(&[1, 1]);
    let mut expected_spawn = [0x5a; 34];
    expected_spawn[..6].copy_from_slice(&[0x5b, 0x5b, 0x5a, 0x5a, 0x5a, 0x5a]);
    for (opcode, logical, expected) in [
        (203, &logical_spawn[..], &expected_spawn[..]),
        (204, &[1, 0, 0], &[0x5b, 0x5a, 0x5a]),
    ] {
        let payload: Vec<_> = logical.iter().map(|byte| byte ^ 0x5a).collect();
        assert_eq!(payload, expected);
        let sequence = 31;
        let frame = kr00967::encode(opcode, &payload, sequence).unwrap();
        assert_eq!(frame.len(), FRAME_OVERHEAD + expected.len());
        let ciphertext = &frame[HEADER_LEN..frame.len() - 1];
        assert_ne!(ciphertext, expected);
        assert_eq!(crypt(ciphertext, sequence, true), expected);
        let decoded = decode(&frame, sequence).unwrap();
        assert_eq!(decoded.opcode, opcode);
        assert_eq!(decoded.payload, expected);
    }
}

#[test]
fn spawn_observation_is_armed_and_bounded_across_members() {
    let (mut room, host, guest, round) = loading_room();
    assert_eq!(room.observe_f3_spawn_frame(host, 1).unwrap(), None);
    assert!(!room.ack(host, round).unwrap());
    assert!(room.ack(guest, round).unwrap());
    assert_eq!(room.observe_f3_spawn_frame(host, 4097).unwrap(), None);
    assert_eq!(room.observe_f3_spawn_frame(host, 4095).unwrap(), Some(1));
    assert_eq!(room.observe_f3_spawn_frame(guest, 2).unwrap(), None);
    assert_eq!(room.observe_f3_spawn_frame(guest, 1).unwrap(), Some(2));
    assert_eq!(room.observe_f3_spawn_frame(host, 1).unwrap(), None);
    for frame in 3..=256 {
        assert_eq!(room.observe_f3_spawn_frame(guest, 0).unwrap(), Some(frame));
    }
    assert_eq!(room.observe_f3_spawn_frame(guest, 0).unwrap(), None);

    room.leave(guest).unwrap();
    assert!(room.observe_f3_spawn_frame(guest, 1).is_err());
    let guest = room.enter(2, 23, false).unwrap();
    room.setup(guest).unwrap();
    room.ready(guest).unwrap();
    let next_round = room.begin(host).unwrap();
    assert!(!room.ack(host, next_round).unwrap());
    assert!(room.ack(guest, next_round).unwrap());
    assert_eq!(room.observe_f3_spawn_frame(guest, 4096).unwrap(), Some(1));
}

#[test]
fn r9_basicmon_203_204_real_codecs_round_trip() {
    use kr_wire::kr00967::f3_monaction::{MonActionDelegationCandidate, SpawnMonsterCandidate};

    let mut raw = [0u8; 28];
    raw[0..2].copy_from_slice(&4_i16.to_le_bytes());
    raw[2..4].copy_from_slice(&4_i16.to_le_bytes());
    raw[20..24].copy_from_slice(&201_u32.to_le_bytes());

    let encoded_spawn = SpawnMonsterCandidate::new(0, 1, 0, 4, raw)
        .encode()
        .unwrap();
    let decoded_spawn = SpawnMonsterCandidate::decode(&encoded_spawn).unwrap();
    assert_eq!(decoded_spawn.stage, 0);
    assert_eq!(decoded_spawn.object_id, 1);
    assert_eq!(decoded_spawn.owner_slot, 0);
    assert_eq!(decoded_spawn.class_selector, 4);
    assert_eq!(decoded_spawn.basic_mon_position_override(), Some((4, 4)));
    assert_eq!(decoded_spawn.basic_mon_definition_key(), 201);

    let encoded_del = MonActionDelegationCandidate::new(204, 1, 0)
        .unwrap()
        .encode()
        .unwrap();
    let decoded_del = MonActionDelegationCandidate::decode(&encoded_del).unwrap();
    assert_eq!(decoded_del.object_id, 1);
    assert_eq!(decoded_del.owner_slot, 0);
}
