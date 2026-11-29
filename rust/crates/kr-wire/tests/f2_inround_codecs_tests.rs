use kr_wire::{
    FRAME_OVERHEAD, MAX_FRAME_LEN,
    kr00967::{f2_inround::*, rank175_players, return180},
};
use std::{fmt::Debug, io, num::NonZeroU8};

// Field-order fixtures transcribed from the RE tables, independent of the
// crate writer. These are static wire vectors, not captured packets.
#[derive(Clone, Copy)]
enum F {
    B(u8),
    W(u16),
    D(u32),
}
use F::{B, D, W};

fn wire(fields: &[F]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for field in fields {
        match *field {
            B(value) => bytes.push(value ^ 0x5a),
            W(value) => bytes.extend_from_slice(&(value ^ 0xa569).to_be_bytes()),
            D(value) => bytes.extend_from_slice(&(value ^ 0x96ca5395).to_be_bytes()),
        }
    }
    bytes
}

fn check<T: Debug + Eq>(
    value: T,
    encoded: Vec<u8>,
    expected: &[u8],
    decode: fn(&[u8]) -> io::Result<T>,
    valid_shorter_lengths: &[usize],
) {
    assert_eq!(encoded, expected);
    assert_eq!(decode(expected).unwrap(), value);
    for cut in 0..expected.len() {
        if !valid_shorter_lengths.contains(&cut) {
            assert!(
                decode(&expected[..cut]).is_err(),
                "{value:?} accepted truncation at {cut}"
            );
        }
    }
}

macro_rules! exact {
    ($ty:ident, $packet:expr, $fields:expr) => {{
        let value = $packet;
        let encoded = value.encode().unwrap();
        check(value, encoded, &wire($fields), $ty::decode, &[]);
    }};
}

#[test]
fn zombie_and_gumiho_shared_sync_subtypes() {
    let grid = GridValue {
        x: 4,
        y: 5,
        value: 0x12345678,
    };
    let examples = [
        (RoleSync::State3 { slot: 3 }, vec![B(0), B(3)]),
        (
            RoleSync::State1 {
                slot_a: 2,
                slot_b: 6,
            },
            vec![B(2), B(2), B(6)],
        ),
        (
            RoleSync::Timer {
                slot: 5,
                flag: 0x81,
            },
            vec![B(3), B(5), B(0x81)],
        ),
        (
            RoleSync::Effect4 {
                value: 0x12345678,
                a: 5,
                b: 6,
            },
            vec![B(4), D(0x12345678), B(5), B(6)],
        ),
        (
            RoleSync::Effect5 {
                value: 0x89abcdef,
                a: 6,
                b: 7,
            },
            vec![B(5), D(0x89abcdef), B(6), B(7)],
        ),
        (
            RoleSync::Grid {
                slot: 4,
                entries: None,
            },
            vec![B(6), B(4)],
        ),
        (
            RoleSync::Grid {
                slot: 4,
                entries: Some(vec![]),
            },
            vec![B(6), B(4), B(0)],
        ),
        (
            RoleSync::Grid {
                slot: 4,
                entries: Some(vec![grid]),
            },
            vec![B(6), B(4), B(1), B(4), B(5), D(0x12345678)],
        ),
        (RoleSync::Callback { slot: 2 }, vec![B(7), B(2)]),
    ];
    for (payload, fields) in examples {
        let bytes = wire(&fields);
        let allowed: &[usize] = if matches!(
            &payload,
            RoleSync::Grid {
                entries: Some(_),
                ..
            }
        ) {
            &[2]
        } else {
            &[]
        };
        let zombie = ZombieSync212::Shared(payload.clone());
        let gumiho = GumihoSync357::Shared(payload);
        check(
            zombie.clone(),
            zombie.encode().unwrap(),
            &bytes,
            ZombieSync212::decode,
            allowed,
        );
        check(
            gumiho.clone(),
            gumiho.encode().unwrap(),
            &bytes,
            GumihoSync357::decode,
            allowed,
        );
        let trailing = [bytes, vec![0]].concat();
        assert!(ZombieSync212::decode(&trailing).is_err());
        assert!(GumihoSync357::decode(&trailing).is_err());
    }

    let mut bonus_bytes = wire(&[B(8), B(3), D(0x12345678)]);
    assert!(ZombieSync212::decode(&bonus_bytes).is_err());
    assert!(GumihoSync357::decode(&bonus_bytes).is_err());
    let empty = RoleSync::Bonus {
        slot: 3,
        value: 0x12345678,
        bonus_wire: vec![],
    };
    assert!(ZombieSync212::Shared(empty).encode().is_err());
    bonus_bytes.extend([0xde, 0x00, 0xfa]);
    let payload = RoleSync::Bonus {
        slot: 3,
        value: 0x12345678,
        bonus_wire: vec![0xde, 0x00, 0xfa],
    };
    let zombie = ZombieSync212::Shared(payload.clone());
    let gumiho = GumihoSync357::Shared(payload);
    // A shorter, nonempty opaque tail cannot be validated internally.
    check(
        zombie.clone(),
        zombie.encode().unwrap(),
        &bonus_bytes,
        ZombieSync212::decode,
        &[7, 8],
    );
    check(
        gumiho.clone(),
        gumiho.encode().unwrap(),
        &bonus_bytes,
        GumihoSync357::decode,
        &[7, 8],
    );
}

#[test]
fn zombie_and_gumiho_distinguish_component_specific_sync() {
    assert_eq!(ZombieSync212::OPCODE, 212);
    assert_eq!(GumihoSync357::OPCODE, 357);
    exact!(
        ZombieSync212,
        ZombieSync212::State2 { slot: 4 },
        &[B(1), B(4)]
    );
    exact!(
        GumihoSync357,
        GumihoSync357::State2 {
            slot: 4,
            secondary: None
        },
        &[B(1), B(4), B(0)]
    );
    exact!(
        GumihoSync357,
        GumihoSync357::State2 {
            slot: 4,
            secondary: Some((NonZeroU8::new(0x81).unwrap(), 7))
        },
        &[B(1), B(4), B(0x81), B(7)]
    );
    exact!(
        GumihoSync357,
        GumihoSync357::Subtype9 { slot: 5 },
        &[B(9), B(5)]
    );
    assert!(ZombieSync212::decode(&wire(&[B(1), B(4), B(0)])).is_err());
    assert!(ZombieSync212::decode(&wire(&[B(9), B(5)])).is_err());
    assert!(GumihoSync357::decode(&wire(&[B(1), B(4), B(0), B(7)])).is_err());
    assert!(GumihoSync357::decode(&wire(&[B(10), B(5)])).is_err());
}

#[test]
fn zombie_and_gumiho_commands_use_their_own_opcodes() {
    assert_eq!(ZombieCommand182::OPCODE, 182);
    assert_eq!(GumihoCommand236::OPCODE, 236);
    let entry = RoleCommandEntry {
        a: 2,
        b: 7,
        value: 0x12345678,
        tail: 0x9abc,
    };
    for (command, fields) in [
        (RoleCommand::Kind0 { a: 2, b: 3 }, vec![B(0), B(2), B(3)]),
        (
            RoleCommand::Kind2 {
                slot: 4,
                table_a: 5,
                table_b: 6,
            },
            vec![B(2), B(4), B(5), B(6)],
        ),
        (
            RoleCommand::Kind3 {
                slot: 5,
                table_a: 6,
                table_b: 7,
            },
            vec![B(3), B(5), B(6), B(7)],
        ),
        (
            RoleCommand::Kind4 {
                slot: 6,
                entries: vec![entry],
            },
            vec![B(4), B(6), B(1), B(2), B(7), D(0x12345678), W(0x9abc)],
        ),
        (RoleCommand::Kind5 { slot: 7 }, vec![B(5), B(7)]),
    ] {
        exact!(ZombieCommand182, ZombieCommand182(command.clone()), &fields);
        exact!(GumihoCommand236, GumihoCommand236(command), &fields);
        let trailing = [wire(&fields), vec![0]].concat();
        assert!(ZombieCommand182::decode(&trailing).is_err());
        assert!(GumihoCommand236::decode(&trailing).is_err());
    }
    let bad_count = wire(&[B(4), B(6), B(2), B(2), B(7), D(1), W(2)]);
    assert!(ZombieCommand182::decode(&bad_count).is_err());
    assert!(GumihoCommand236::decode(&wire(&[B(1), B(7)])).is_err());
    let too_many = RoleCommand::Kind4 {
        slot: 0,
        entries: vec![entry; 256],
    };
    assert!(ZombieCommand182(too_many).encode().is_err());
    assert!(
        ZombieSync212::Shared(RoleSync::Grid {
            slot: 0,
            entries: Some(vec![
                GridValue {
                    x: 0,
                    y: 0,
                    value: 0
                };
                256
            ]),
        })
        .encode()
        .is_err()
    );
}

#[test]
fn hamster_rabbit_and_shared_game_events() {
    assert_eq!(HamsterSync182::OPCODE, 182);
    assert_eq!(RabbitSync182::OPCODE, 182);
    assert_eq!(CatchTick159::OPCODE, 159);
    assert_eq!(ComponentEvent186::OPCODE, 186);
    assert_eq!(PackedState110::OPCODE, 110);
    assert_eq!(RebirthToGhost::OPCODE, 185);
    let fields = HamsterSync182 {
        slot: 2,
        a: 0x1234,
        b: 0xabcd,
        key: 0x4567,
        value: 0x89ab,
    };
    let hamster = [W(2), W(0x1234), W(0xabcd), W(0x4567), W(0x89ab)];
    let rabbit = [W(2), W(0x1234), W(0xabcd), W(0x4567), W(0x89ab), B(0x81)];
    exact!(HamsterSync182, fields, &hamster);
    exact!(RabbitSync182, RabbitSync182 { fields, flag: 0x81 }, &rabbit);
    assert!(HamsterSync182::decode(&wire(&rabbit)).is_err());
    assert!(RabbitSync182::decode(&wire(&hamster)).is_err());
    assert!(RabbitSync182::decode(&[wire(&rabbit), vec![0]].concat()).is_err());
    exact!(CatchTick159, CatchTick159 { slot: 4 }, &[B(4)]);
    exact!(
        ComponentEvent186,
        ComponentEvent186 {
            field_a: 3,
            field_b: 5,
            value: 0x12345678
        },
        &[B(3), B(5), D(0x12345678)]
    );
    exact!(
        PackedState110,
        PackedState110 {
            slot: 3,
            packed_state: 0x12345678
        },
        &[B(3), D(0x12345678)]
    );
    exact!(RebirthToGhost, RebirthToGhost { selector: 3 }, &[B(3)]);
    assert!(CatchTick159::decode(&wire(&[B(4), B(0)])).is_err());
    assert!(ComponentEvent186::decode(&wire(&[B(3), B(5), D(0), B(0)])).is_err());
    assert!(PackedState110::decode(&wire(&[B(3), D(0x12345678), B(0)])).is_err());
}

#[test]
fn coloring_sync_and_replies() {
    assert_eq!(ColoringSync351::OPCODE, 351);
    assert_eq!(ColoringCommand229::OPCODE, 229);
    let tile = ColoringTile {
        key: 0x1234,
        x: 0x5678,
        y: 0x9abc,
        color_a: 2,
        color_b: 3,
    };
    let tile_fields = [W(0x1234), W(0x5678), W(0x9abc), B(2), B(3)];
    exact!(
        ColoringSync351,
        ColoringSync351::Token(0x1234),
        &[W(1), W(0x1234)]
    );
    exact!(
        ColoringSync351,
        ColoringSync351::Tile {
            tile,
            values: [0x12345678, 0x89abcdef]
        },
        &[&[W(2)][..], &tile_fields, &[D(0x12345678), D(0x89abcdef)]].concat()
    );
    exact!(
        ColoringSync351,
        ColoringSync351::Coordinates {
            a: 7,
            b: 8,
            tiles: vec![[9, 10], [11, 12]]
        },
        &[W(3), D(7), D(8), D(2), D(9), D(10), D(11), D(12)]
    );
    exact!(
        ColoringSync351,
        ColoringSync351::Counts([0x12345678, 0x89abcdef]),
        &[W(4), D(0x12345678), D(0x89abcdef)]
    );
    exact!(
        ColoringSync351,
        ColoringSync351::Tiles(vec![tile]),
        &[&[W(5), W(1)][..], &tile_fields].concat()
    );
    exact!(
        ColoringSync351,
        ColoringSync351::Effect {
            slot: 7,
            value: 0x12345678
        },
        &[W(6), B(7), D(0x12345678)]
    );
    exact!(
        ColoringSync351,
        ColoringSync351::Timer {
            slot: 3,
            stamp: 0x12345678,
            duration: 0x89abcdef
        },
        &[W(7), B(3), D(0x12345678), D(0x89abcdef)]
    );
    exact!(
        ColoringCommand229,
        ColoringCommand229::Position {
            token: 0x1234,
            x: 0xabcd,
            y: 0x5678
        },
        &[W(1), W(0x1234), W(0xabcd), W(0x5678)]
    );
    exact!(
        ColoringCommand229,
        ColoringCommand229::Values([1, 2, 3, 4]),
        &[W(2), D(1), D(2), D(3), D(4)]
    );

    assert!(ColoringSync351::decode(&wire(&[W(3), D(1), D(2), D(u32::MAX)])).is_err());
    assert!(ColoringSync351::decode(&wire(&[W(5), W(0), B(0)])).is_err());
    assert!(ColoringSync351::decode(&wire(&[W(8)])).is_err());
    assert!(ColoringCommand229::decode(&wire(&[W(0)])).is_err());
}

#[test]
fn superfighter_commands_and_pair_boundaries() {
    assert_eq!(SuperFighterSync659::OPCODE, 659);
    assert_eq!(SuperFighterReport256::OPCODE, 256);
    exact!(
        SuperFighterSync659,
        SuperFighterSync659::Command2 { entity: 2 },
        &[D(2), D(2)]
    );
    exact!(
        SuperFighterSync659,
        SuperFighterSync659::Command21100 { entity: 0x1234 },
        &[D(21100), D(0x1234)]
    );
    exact!(
        SuperFighterSync659,
        SuperFighterSync659::Command21200 { entity: 0x5678 },
        &[D(21200), D(0x5678)]
    );
    exact!(
        SuperFighterSync659,
        SuperFighterSync659::Command21400 {
            token: 0x12345678,
            pairs: [[1, 2], [3, 4], [5, 6], [7, 8], [9, 10]],
        },
        &[
            D(21400),
            D(0x12345678),
            B(1),
            B(2),
            B(3),
            B(4),
            B(5),
            B(6),
            B(7),
            B(8),
            B(9),
            B(10)
        ]
    );
    exact!(
        SuperFighterSync659,
        SuperFighterSync659::Command21500 { token: 0x89abcdef },
        &[D(21500), D(0x89abcdef)]
    );
    assert!(SuperFighterSync659::decode(&wire(&[D(21500), D(0), B(0)])).is_err());
    assert!(SuperFighterSync659::decode(&wire(&[D(21300), D(0)])).is_err());

    for (tag, kind) in [
        (1, SuperFighterReportKind::Kind1),
        (2, SuperFighterReportKind::Kind2),
    ] {
        let report = SuperFighterReport256 {
            kind,
            token_low_byte: 0x9a,
            list_value: 0x12345678,
            pairs: vec![[3, 4], [5, 6]],
        };
        let bytes = wire(&[B(tag), B(0x9a), D(0x12345678), D(3), D(4), D(5), D(6)]);
        let encoded = report.encode().unwrap();
        check(
            report,
            encoded,
            &bytes,
            SuperFighterReport256::decode,
            &[6, 14],
        );
        assert!(
            SuperFighterReport256::decode(&bytes[..6])
                .unwrap()
                .pairs
                .is_empty()
        );
        assert_eq!(
            SuperFighterReport256::decode(&bytes[..14]).unwrap().pairs,
            [[3, 4]]
        );
        assert!(SuperFighterReport256::decode(&[bytes, vec![0]].concat()).is_err());
    }
    assert!(SuperFighterReport256::decode(&wire(&[B(3), B(0), D(0)])).is_err());
}

#[test]
fn capong_sync_and_replies() {
    assert_eq!(CapongSync353::OPCODE, 353);
    assert_eq!(CapongCommand231::OPCODE, 231);
    exact!(
        CapongSync353,
        CapongSync353::List(vec![0x1234, 0x5678]),
        &[W(0), W(2), W(0x1234), W(0x5678)]
    );
    exact!(
        CapongSync353,
        CapongSync353::Scores([11, 12]),
        &[W(1), D(11), D(12)]
    );
    exact!(
        CapongSync353,
        CapongSync353::PositionRequest(13),
        &[W(2), D(13)]
    );
    exact!(
        CapongSync353,
        CapongSync353::BoxTile {
            coord_a: 0x1234,
            coord_b: 0x5678,
            a: u32::MAX,
            b: 14
        },
        &[W(4), W(0x1234), W(0x5678), D(u32::MAX), D(14)]
    );
    exact!(
        CapongSync353,
        CapongSync353::ObjectValue {
            object_index: 15,
            value: 16
        },
        &[W(5), D(15), D(16)]
    );
    exact!(
        CapongSync353,
        CapongSync353::ObjectPositionRequest {
            a: 17,
            b: 18,
            flag: 0x81
        },
        &[W(6), D(17), D(18), B(0x81)]
    );
    exact!(
        CapongSync353,
        CapongSync353::ObjectPosition {
            object_index: 19,
            coord_a: 20,
            coord_b: 21,
            flag: 0x82
        },
        &[W(7), D(19), D(20), D(21), B(0x82)]
    );
    exact!(
        CapongSync353,
        CapongSync353::TargetTile { x: 22, y: 23 },
        &[W(8), D(22), D(23)]
    );
    exact!(CapongSync353, CapongSync353::MapValue(24), &[W(9), D(24)]);
    exact!(
        CapongCommand231,
        CapongCommand231::Position {
            value: 30,
            x: 0x1234,
            y: 0x5678
        },
        &[W(2), D(30), W(0x1234), W(0x5678)]
    );
    exact!(
        CapongCommand231,
        CapongCommand231::ObjectPosition {
            a: 31,
            b: 32,
            x: 0x1234,
            y: 0x5678,
            flag: 0x83
        },
        &[W(3), D(31), D(32), W(0x1234), W(0x5678), B(0x83)]
    );
    assert!(CapongSync353::decode(&wire(&[W(3)])).is_err());
    assert!(CapongSync353::decode(&wire(&[W(0), W(u16::MAX)])).is_err());
    assert!(CapongCommand231::decode(&wire(&[W(2), D(30), W(0x1234), W(0x5678), B(0)])).is_err());
    assert!(CapongCommand231::decode(&wire(&[W(4)])).is_err());
}

#[test]
fn result_and_return_validate_only_the_pinned_envelopes() {
    assert_eq!(Result175::OPCODE, 175);
    assert_eq!(Return180::OPCODE, 180);

    // Seven serialized bytes exercise chunk widths 4, 2, 1 after the u32 length.
    let result = Result175 {
        serialized_blob: vec![0x18, 2, 0, 0, 0, 0, 0xff],
    };
    let bytes = [
        0x96, 0xca, 0x53, 0x92, 0x96, 0xca, 0x51, 0x8d, 0xa5, 0x69, 0xa5,
    ];
    check(
        result.clone(),
        result.encode().unwrap(),
        &bytes,
        Result175::decode,
        &[],
    );
    assert!(Result175::decode(&wire(&[D(0)])).is_err());
    assert!(Result175::decode(&wire(&[D(u32::MAX)])).is_err());
    assert!(Result175::decode(&[&bytes[..], &[0]].concat()).is_err());
    assert!(
        Result175 {
            serialized_blob: vec![]
        }
        .encode()
        .is_err()
    );

    let existing_result = rank175_players(&[(0, 0), (1, 1)], 1).unwrap();
    let parsed = Result175::decode(&existing_result).unwrap();
    assert_eq!(parsed.serialized_blob.len(), 298);
    assert_eq!(parsed.encode().unwrap(), existing_result);

    let no_mode = Return180 {
        control: 0,
        policy: 1,
        mode: None,
    };
    exact!(Return180, no_mode, &[B(0), B(1), B(0)]);
    assert_eq!(no_mode.encode().unwrap(), return180(1).unwrap());
    exact!(
        Return180,
        Return180 {
            control: 5,
            policy: 6,
            mode: Some((NonZeroU8::new(0x80).unwrap(), 0x12345678))
        },
        &[B(5), B(6), B(0x80), D(0x12345678)]
    );
    assert!(Return180::decode(&wire(&[B(0), B(1), B(0), D(19)])).is_err());
    assert!(Return180::decode(&wire(&[B(0), B(1), B(1), D(19), B(0)])).is_err());
}

#[test]
fn frame_bounds_apply_before_processing_large_counts_or_blobs() {
    let max_body = MAX_FRAME_LEN - FRAME_OVERHEAD;
    let maximum_result = Result175 {
        serialized_blob: vec![0x12; max_body - 4],
    };
    let encoded = maximum_result.encode().unwrap();
    assert_eq!(encoded.len(), max_body);
    assert_eq!(Result175::decode(&encoded).unwrap(), maximum_result);
    assert!(
        Result175 {
            serialized_blob: vec![0; max_body - 3]
        }
        .encode()
        .is_err()
    );
    assert!(Result175::decode(&[encoded, vec![0]].concat()).is_err());

    let max_entries = (max_body - 4) / 2;
    let maximum_list = CapongSync353::List(vec![0x1234; max_entries]);
    let encoded = maximum_list.encode().unwrap();
    assert_eq!(encoded.len(), max_body);
    assert_eq!(CapongSync353::decode(&encoded).unwrap(), maximum_list);
    assert!(
        CapongSync353::List(vec![0; max_entries + 1])
            .encode()
            .is_err()
    );
    assert!(
        ColoringSync351::Tiles(vec![
            ColoringTile {
                key: 0,
                x: 0,
                y: 0,
                color_a: 0,
                color_b: 0,
            };
            usize::from(u16::MAX) + 1
        ])
        .encode()
        .is_err()
    );
}
