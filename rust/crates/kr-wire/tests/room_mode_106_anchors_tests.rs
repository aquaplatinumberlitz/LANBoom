use kr_wire::kr00967::{
    CREATE_ROOM_81_ANCHORS, PackedSlotState, ROOM_MODE_MIN_THRESHOLDS, RoomTeamSelector,
    START_GATE_RETURN_CODES, decode_packed_slot_state, player106, player106_character, slot110,
    with_packed_slot_team,
};

#[test]
fn coloring01_110_low_bytes_distinguish_ready_from_team() {
    // Decoded low bytes from r3/Coloring01 S→C 110, zero-extended here.
    for (low, ready_group) in [(0x60, 0), (0x64, 1)] {
        assert_eq!(
            decode_packed_slot_state(low),
            PackedSlotState {
                active: false,
                ready_group,
                team: 3,
                aux_flag: false,
                raw: low,
            }
        );
    }
}

#[test]
fn mon_snow_bear07_110_team_zero_is_distinct_from_the_control() {
    // #838/#847 observed team zero. The ready bit here is synthetic, so the
    // test can distinguish that bit from the team field.
    assert_eq!(decode_packed_slot_state(0x04).team, 0);
}

#[test]
fn replacing_team_preserves_active_ready_aux_and_opaque_bits() {
    let raw = 0xa5a5_ffff;
    assert_eq!(decode_packed_slot_state(raw).team, 31);
    for (team, expected_word, expected_team) in [
        (3, 0xa5a5_fc7f, 3),
        (0, 0xa5a5_fc1f, 0),
        (0xe2, 0xa5a5_fc5f, 2),
    ] {
        let updated = with_packed_slot_team(raw, team);
        assert_eq!(updated, expected_word);
        assert_eq!(
            decode_packed_slot_state(updated),
            PackedSlotState {
                active: true,
                ready_group: 7,
                team: expected_team,
                aux_flag: true,
                raw: expected_word,
            }
        );
    }
}

#[test]
fn room_mode_thresholds_match_the_client_helper() {
    let thresholds = ROOM_MODE_MIN_THRESHOLDS;
    assert_eq!(thresholds.helper_va, 0x138A940);
    assert_eq!(thresholds.default, (2, 2));
    assert_eq!(thresholds.by_mode.len(), 12);
    for (modes, expected) in [
        (&[14, 16, 17, 19, 22, 32, 33, 39][..], (1, 1)),
        (&[18, 20, 21, 25][..], (2, 2)),
    ] {
        for &mode in modes {
            assert!(thresholds.by_mode.contains(&(mode, expected)));
        }
    }
}

#[test]
fn create_room_and_start_gate_anchors_match_kr00967() {
    assert_eq!(CREATE_ROOM_81_ANCHORS.sender_va, 0xDB35E0);
    assert_eq!(
        CREATE_ROOM_81_ANCHORS.selectors,
        [(0, RoomTeamSelector::Free), (1, RoomTeamSelector::Manner)]
    );
    assert_eq!(START_GATE_RETURN_CODES, [0, 1, 2, 3, 4, 5, 6, 7, 12]);
}

#[test]
fn existing_player106_and_slot110_keep_their_exact_bytes() {
    // Synthetic baseline: identity 7, slot 1, prior state 0x8123_fc03.
    let mut template = [0xa5; 204];
    template[..5].copy_from_slice(&[0x5b, 0x96, 0xca, 0x53, 0x92]);
    template[12..16].copy_from_slice(&[0x17, 0xe9, 0xaf, 0x96]);

    let player = player106(&template, 7, 2, 3, true, false).unwrap();
    let mut expected = template;
    expected[0] = 0x58;
    expected[12..16].copy_from_slice(&[0x17, 0xe9, 0x53, 0xf1]); // 0x8123_0064
    assert_eq!(player, expected);
    assert_eq!(
        slot110(2, 0x8123_0064).unwrap(),
        [0x58, 0x17, 0xe9, 0x53, 0xf1, 0x5a]
    );

    expected[12..16].copy_from_slice(&[0x16, 0xcb, 0x53, 0xf1]); // 0x8001_0064
    assert_eq!(player106_character(&player, 1).unwrap(), expected);
}
