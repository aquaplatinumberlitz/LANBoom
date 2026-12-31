use kr_service::room::{Phase, Room};
use kr_wire::{
    Width,
    kr00967::{self as wire, f3_pve},
    read_uint, write_uint,
};

fn scalar(value: u64, width: Width) -> Vec<u8> {
    write_uint(value, width).unwrap()
}

fn string(value: &[u8]) -> Vec<u8> {
    let mut field = scalar(value.len() as u64, Width::U16);
    field.extend(wire::encode_bytes(value).unwrap());
    field
}

#[test]
fn password_shifts_create_carriers_and_join_keeps_the_selection_tuple() {
    let title = [0xb9, 0xe6];
    let mut create = string(&title);
    create.extend(string(b"abc12"));
    for value in [22, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] {
        create.extend(scalar(value, Width::U32));
    }
    create.extend([0x5a; 4]);

    let parsed = wire::create81(&create).unwrap();
    assert_eq!(parsed.title, title);
    assert_eq!(parsed.password, b"abc12");
    assert_eq!(parsed.room_mode, 22);
    assert_eq!(parsed.team_selector, wire::RoomTeamSelector::Manner);
    assert!(wire::create81_title(&create).is_err()); // strict legacy helper
    assert!(wire::create81(&create[..create.len() - 1]).is_err());

    // CP226 tuple for session 1 / room 101, with the candidate password field.
    let captured = [165, 104, 150, 202, 83, 240, 165, 105, 91, 165, 108];
    let expected = wire::join82_selection(&captured).unwrap();
    let mut join = captured[..6].to_vec();
    join.extend(string(b"abc12"));
    join.extend_from_slice(&captured[8..]);
    assert_eq!(
        wire::join82_with_password(&join).unwrap(),
        (expected, b"abc12".to_vec())
    );
    assert!(wire::join82_selection(&join).is_err());
    join.push(0x5a);
    assert!(wire::join82_with_password(&join).is_err());
}

#[test]
fn solo_is_explicit_and_requires_a_supported_mode_and_tutorial_map_type() {
    for (mode, game_type) in [
        (14, Some(108)),
        (15, Some(107)),
        (16, None),
        (19, Some(107)),
        (22, None),
        (32, None),
    ] {
        let mut room = Room::default();
        room.set_player_round();
        room.set_solo_start_mode(mode, game_type).unwrap();
        let player = room.enter(1, 100, true).unwrap();
        assert!(room.begin(player).is_err());
        room.setup(player).unwrap();
        let round = room.begin(player).unwrap();
        assert!(room.ack(player, round).unwrap());
        assert_eq!(room.phase, Phase::Armed { round });
    }
    let mut room = Room::default();
    room.set_player_round();
    assert!(room.set_solo_start_mode(0, Some(107)).is_err());
    assert!(room.set_solo_start_mode(15, None).is_err());
    assert!(room.set_solo_start_mode(14, Some(243)).is_err());
    room.set_allow_coop_single_team_start(true);
    let host = room.enter(1, 100, true).unwrap();
    room.setup(host).unwrap();
    assert!(room.begin(host).is_err());
}

#[test]
fn solo_rank_uses_one_active_row_and_preserves_the_multiplayer_encoder() {
    for (body, rank) in [
        (
            f3_pve::rank175_coop_victory_players(&[(3, 5)], true).unwrap(),
            1,
        ),
        (f3_pve::rank175_coop_all_dead_players(&[(3, 5)]).unwrap(), 2),
    ] {
        let envelope = wire::decode_bytes(&body[4..]).unwrap();
        assert_eq!(&envelope[..6], &[24, 163, 0, 0, 0, 0]);
        assert_eq!(&envelope[22..26], &[0, 0, 0, 1]);
        assert_eq!(envelope[30], rank);
        assert_eq!(&envelope[156..], &[0; 12]);
    }
    let roster = [(0, 3), (2, 3)];
    assert_eq!(
        f3_pve::rank175_coop_victory_players(&roster, true).unwrap(),
        wire::rank175_coop_victory_players(&roster, true).unwrap()
    );
    assert!(f3_pve::rank175_coop_victory_players(&[(8, 3)], true).is_err());
}

#[test]
fn stage_clear_envelopes_match_the_directional_fields_in_p465() {
    let row = f3_pve::StageClearRow {
        slot: 2,
        visibility: 1,
        spawn: 0,
        position: 17,
        team: 3,
        option_a: 4,
        option_b: 5,
        words: [0x1234, 0x5678, 0x9abc],
    };
    let body = f3_pve::stage_clear600(14, 0x01020304, 0x1234, &[row]).unwrap();
    assert_eq!(read_uint(&body[..4], Width::U32).unwrap(), 44);
    assert_eq!(
        wire::decode_bytes(&body[4..]).unwrap(),
        [
            24, 39, 0, 0, 0, 0, // raw blob envelope
            2, 14, 0, 0, 0, 4, 3, 2, 1, 0x34, 0x12, 0, 0, 0, 0, 1, 0, 2, 1, 0, 17, 0, 3, 4, 5,
            0x34, 0x12, 0, 0, 0x78, 0x56, 0, 0, 0xbc, 0x9a, 0, 0, 0,
        ]
    );
    assert!(f3_pve::stage_clear600(14, 7, 0x1234, &[row, row]).is_err());
    let map = f3_pve::stage_clear196(0x01020304, 0x1234).unwrap();
    assert_eq!(read_uint(&map[..1], Width::U8).unwrap(), 0);
    assert_eq!(read_uint(&map[1..5], Width::U32).unwrap(), 0x01020304);
    assert_eq!(read_uint(&map[5..7], Width::U16).unwrap(), 0x1234);
    let clock = f3_pve::stage_clear198(0, 120_000, 30_000, 0).unwrap();
    assert_eq!(clock.len(), 13);
    assert_eq!(read_uint(&clock[..4], Width::U32).unwrap(), 0);
    assert_eq!(read_uint(&clock[4..8], Width::U32).unwrap(), 120_000);
    assert_eq!(read_uint(&clock[8..12], Width::U32).unwrap(), 30_000);
    assert_eq!(read_uint(&clock[12..13], Width::U8).unwrap(), 0);
    assert!(f3_pve::stage_clear_ack147(&[0x5b]).is_ok());
    assert!(f3_pve::stage_clear_ack147(&[0x5a]).is_err());
    assert!(f3_pve::stage_clear_ack147(&[0x5b, 0x5a]).is_err());
}

#[test]
fn room_options_round_trip_both_forms_and_slot_and_bot_use_distinct_widths() {
    for options in [None, Some((1, 16))] {
        let original = wire::RoomOptions90 {
            title: b"Example".to_vec(),
            password: b"abc12".to_vec(),
            options,
        };
        let encoded = original.encode().unwrap();
        let decoded = wire::RoomOptions90::decode(&encoded).unwrap();
        assert_eq!(decoded.title, original.title);
        assert_eq!(decoded.password, original.password);
        assert_eq!(decoded.options, options);
    }
    let slot = wire::SlotToggle {
        slot: 7,
        enabled: false,
    };
    assert_eq!(slot.encode().unwrap(), [0x5d, 0x5a]);
    assert_eq!(wire::SlotToggle::decode(&[0x5d, 0x5a]).unwrap(), slot);
    assert!(wire::SlotToggle::decode(&[0x5d, 0x58]).is_err());
    let bot = wire::ai_slot111(7, true, 0, -1).unwrap();
    assert_eq!(read_uint(&bot[..2], Width::U16).unwrap(), 7);
    assert_eq!(read_uint(&bot[2..3], Width::U8).unwrap(), 1);
    assert_eq!(read_uint(&bot[5..7], Width::U16).unwrap(), 65535);
}

#[test]
fn c2_utilities_accept_random_and_no_item_selectors_empty_title_fallback_and_no_item_channel() {
    for raw_sel in [2u64, 3] {
        let mut create = string(b"");
        create.extend(string(b""));
        for value in [0, raw_sel, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] {
            create.extend(scalar(value, Width::U32));
        }
        create.extend([0x5a; 4]);
        let (parsed, decoded_sel) = wire::create81_with_c2_utilities(&create).unwrap();
        assert_eq!(decoded_sel, raw_sel as u8);
        assert_eq!(parsed.team_selector, wire::RoomTeamSelector::Free);
        assert!(parsed.title.is_empty());
        assert!(wire::create81(&create).is_err());
    }

    let mut empty_opts = string(b"");
    empty_opts.extend(string(b""));
    empty_opts.extend(scalar(2, Width::U8));
    empty_opts.extend(scalar(12, Width::U8));
    let decoded = wire::RoomOptions90::decode_allow_empty_title(&empty_opts).unwrap();
    assert!(decoded.title.is_empty());
    assert_eq!(decoded.options, Some((2, 12)));
    assert!(wire::RoomOptions90::decode(&empty_opts).is_err());

    let ch = wire::f2_special::encode_channel_list14(&[wire::f2_special::ChannelEntrySpec {
        name_949x: b"No-Item".to_vec(),
        capacity: 200,
        channel_kind: wire::f2_special::CHANNEL_KIND_NO_ITEM,
        group_type: wire::f2_special::DEFAULT_CHANNEL_GROUP_TYPE,
        lobby_type: wire::f2_special::LOBBY_TYPE_WITH_SQUARE_UI,
    }])
    .unwrap();
    assert!(!ch.is_empty());
}
