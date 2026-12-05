use kr_wire::kr00967::f4_shop_mypage::*;
use kr_wire::{FRAME_OVERHEAD, MAX_FRAME_LEN};
use std::{fmt::Debug, io, num::NonZeroU8};

// Assemble layout vectors independently of kr-wire's writer. These check the
// static reader/writer layouts, not native capture or transaction semantics.
#[derive(Default)]
struct Vector(Vec<u8>);

impl Vector {
    fn byte(&mut self, n: u8) {
        self.0.push(n ^ 0x5a);
    }

    fn word(&mut self, n: u16) {
        self.0.extend((n ^ 0xa569).to_be_bytes());
    }

    fn dword(&mut self, n: u32) {
        self.0.extend((n ^ 0x96ca_5395).to_be_bytes());
    }

    fn qword(&mut self, n: u64) {
        self.0.extend((n ^ 0x71b1_8589).to_be_bytes());
    }

    fn string(&mut self, n: u16, encoded: &[u8]) {
        assert_eq!(usize::from(n), encoded.len());
        self.word(n);
        self.0.extend(encoded);
    }
}

fn exact_body<T: Debug>(body: &[u8], decode: impl Fn(&[u8]) -> io::Result<T>) {
    for len in 0..body.len() {
        assert!(
            decode(&body[..len]).is_err(),
            "accepted prefix of length {len} (full length {})",
            body.len()
        );
    }
    let mut excess = body.to_vec();
    excess.push(0x5a);
    assert_eq!(
        decode(&excess).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}

fn round_trip<T: Debug + Eq>(
    body: &[u8],
    value: T,
    decode: impl Fn(&[u8]) -> io::Result<T>,
    encode: impl FnOnce(&T) -> io::Result<Vec<u8>>,
) {
    assert_eq!(decode(body).unwrap(), value);
    assert_eq!(encode(&value).unwrap(), body);
    exact_body(body, decode);
}

#[test]
fn shop_handshake297_and_type35_notification566_are_single_typed_bytes() {
    for (value, byte) in [(false, 0x5a), (true, 0x5b)] {
        round_trip(
            &[byte],
            ShopHandshake297 { ok: value },
            ShopHandshake297::decode,
            |value| value.encode(),
        );
    }
    assert!(ShopHandshake297::decode(&[0xa5]).unwrap().ok); // Decoded 255.
    round_trip(
        &[0x58],
        MyPageType35Notification566 { index: 2 },
        MyPageType35Notification566::decode,
        |value| value.encode(),
    );
    assert_eq!(MyPageType35Notification566::OPCODE, 566);
}

#[test]
fn shop_entry_requests_validate_counts_and_fixed_markers() {
    let open = [0x5b];
    assert_eq!(ShopOpen573::decode(&open).unwrap().local_index, 1);
    exact_body(&open, ShopOpen573::decode);

    let catalog = [
        0x58, 0x58, // mode 2, two entries.
        0xa5, 0x6c, 0xd2, 0x89, 0x11, 0xd4, 0x30, // Length 5, encoded ABCDj.
        0x97, 0xc8, 0x50, 0x91, // value 0x01020304.
        0xa5, 0x69, 0x16, 0x4a, 0x53, 0x95, // Empty string, value 0x80800000.
        0x5b, // local index.
    ];
    let catalog_expected = ShopCatalog38 {
        mode: 2,
        entries: vec![
            ShopCatalogEntry38 {
                name: b"ABCDj".to_vec(),
                value: 0x0102_0304,
            },
            ShopCatalogEntry38 {
                name: vec![],
                value: 0x8080_0000,
            },
        ],
        local_index: 1,
    };
    assert_eq!(ShopCatalog38::decode(&catalog).unwrap(), catalog_expected);
    exact_body(&catalog, ShopCatalog38::decode);
    let mut bad_count = catalog;
    bad_count[1] = 0xa5; // u8::MAX.
    assert!(ShopCatalog38::decode(&bad_count).is_err());
    let mut bad_string = catalog;
    bad_string[2..4].copy_from_slice(&[0x5a, 0x96]); // u16::MAX.
    assert!(ShopCatalog38::decode(&bad_string).is_err());

    for validate in [validate_shop109, validate_mypage702] {
        validate(&[0x5b]).unwrap();
        exact_body(&[0x5b], validate);
        assert_eq!(
            validate(&[0x5a]).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            validate(&[0x58]).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}

#[test]
fn mypage_entry_requests_distinguish_201_548_and_69() {
    let profile = [0xa5, 0x6b, 0x04, 0xd9, 0x5b]; // Native bytes B0 A1 and literal 1.
    assert_eq!(
        MyPageProfile201::decode(&profile).unwrap(),
        MyPageProfile201 {
            name: vec![0xb0, 0xa1],
            is_own: true,
        }
    );
    exact_body(&profile, MyPageProfile201::decode);
    let peer_profile = [0xa5, 0x6b, 0x04, 0xd9, 0x5a]; // Peer flag 0 (no local_index).
    assert_eq!(
        MyPageProfile201::decode(&peer_profile).unwrap(),
        MyPageProfile201 {
            name: vec![0xb0, 0xa1],
            is_own: false,
        }
    );
    assert_eq!(
        MyPageSelect69::decode(&peer_profile).unwrap(),
        MyPageSelect69 {
            name: vec![0xb0, 0xa1],
            is_own: false,
            local_index: 0,
        }
    );
    exact_body(&peer_profile, MyPageSelect69::decode);
    let mut select = profile.to_vec();
    select.push(0x5b);
    assert_eq!(
        MyPageSelect69::decode(&select).unwrap(),
        MyPageSelect69 {
            name: vec![0xb0, 0xa1],
            is_own: true,
            local_index: 1,
        }
    );
    exact_body(&select, MyPageSelect69::decode);
    select[4] = 0x5a; // Peer flag 0 with extra trailing byte must fail.
    assert!(MyPageSelect69::decode(&select).is_err());
    select[4] = 0x58; // Flag 2 is invalid for both 201 and 69.
    assert!(MyPageSelect69::decode(&select).is_err());
    assert!(MyPageProfile201::decode(&select[..5]).is_err());
    select[0..2].copy_from_slice(&[0x5a, 0x96]);
    assert!(MyPageSelect69::decode(&select).is_err());
    validate_mypage548(&[]).unwrap();
    assert!(validate_mypage548(&[0x5a]).is_err());
}

fn stage20_value() -> Stage20 {
    Stage20 {
        local_index: 1,
        value_a: 2,
        value_b: 3,
        remain_lucci: 1_000,
        value_d: 4,
        value_e: 5,
        extra_profile: None,
        sub_ca4ce0: None,
        sub_8c8270: None,
        block_844760: None,
        words: [6, 7],
        byte: 8,
        word: 9,
        name: vec![],
        blob: vec![],
        blobs: vec![],
        extra_groups: None,
    }
}

fn stage20_prefix() -> Vector {
    let mut v = Vector::default();
    v.byte(1);
    v.byte(2);
    for word in [3, 1_000, 4, 5] {
        v.dword(word);
    }
    v
}

fn stage20_common(v: &mut Vector) {
    v.dword(6);
    v.dword(7);
    v.byte(8);
    v.dword(9);
}

#[test]
fn stage20_encodes_profile_and_wallet_without_an_intent_field() {
    let mut v = stage20_prefix();
    stage20_common(&mut v);
    v.string(0, &[]);
    v.dword(0); // Empty blob.
    v.dword(0); // No further blobs.
    assert_eq!(v.0.len(), 41);
    assert_eq!(Stage20::SHOP_INTENT, 14);
    let decode = |bytes: &[u8]| Stage20::decode(bytes, Stage20Layout::default());
    round_trip(&v.0, stage20_value(), decode, Stage20::encode);

    let mut length_overrun = v.0.clone();
    length_overrun[33..37].copy_from_slice(&[0x69, 0x35, 0xac, 0x6a]); // u32::MAX.
    assert!(decode(&length_overrun).is_err());
    length_overrun[33..37].copy_from_slice(&[0x96, 0xca, 0x53, 0x95]);
    length_overrun[37..41].copy_from_slice(&[0x69, 0x35, 0xac, 0x6a]); // Count.
    assert!(decode(&length_overrun).is_err());
}

#[test]
fn stage20_guarded_fields_preserve_order_and_nested_counts() {
    let mut packet = stage20_value();
    packet.extra_profile = Some(Stage20ExtraProfile {
        tag: 6,
        words: [7, 8, 9, 10],
        name: b"A".to_vec(),
    });
    packet.sub_ca4ce0 = Some((true, 12));
    packet.sub_8c8270 = Some(13);
    packet.block_844760 = Some(Stage20Block844760::Present {
        flag: NonZeroU8::new(11).unwrap(),
        words: [101, 102, 103, 104, 105, 106, 107, 108],
    });
    packet.name = b"B".to_vec();
    packet.blob = b"C".to_vec();
    packet.blobs = vec![vec![], b"D".to_vec()];
    packet.extra_groups = Some(Stage20ExtraGroups {
        word: 502,
        groups: vec![
            Stage20Group {
                key: 601,
                values: vec![700, 701],
            },
            Stage20Group {
                key: 602,
                values: vec![],
            },
        ],
    });
    let layout = Stage20Layout {
        sub_d95c30: true,
        sub_ca4ce0: true,
        sub_8c8270: true,
        sub_844760: true,
        sub_9c8df0: true,
    };
    let mut v = stage20_prefix();
    v.byte(6);
    for word in 7..=10 {
        v.dword(word);
    }
    v.string(1, &[0x1b]); // A.
    v.byte(1);
    v.dword(12);
    v.byte(13);
    let block_offset = v.0.len();
    v.byte(11);
    for word in 101..=108 {
        v.word(word);
    }
    stage20_common(&mut v);
    v.dword(502);
    v.string(1, &[0x18]); // B.
    v.dword(1);
    v.byte(b'C');
    v.dword(2); // Blob list.
    v.dword(0);
    v.dword(1);
    v.byte(b'D');
    v.dword(2); // Group list.
    v.dword(601);
    let values_count_offset = v.0.len();
    v.dword(2);
    v.dword(700);
    v.dword(701);
    v.dword(602);
    v.dword(0);

    let decode = |bytes: &[u8]| Stage20::decode(bytes, layout);
    round_trip(&v.0, packet.clone(), decode, Stage20::encode);
    assert!(Stage20::decode(&v.0, Stage20Layout::default()).is_err());
    let mut wrong_count = v.0.clone();
    wrong_count[values_count_offset..values_count_offset + 4]
        .copy_from_slice(&[0x69, 0x35, 0xac, 0x6a]);
    assert!(decode(&wrong_count).is_err());

    v.0.splice(block_offset..block_offset + 17, [0x5a]);
    packet.block_844760 = Some(Stage20Block844760::Absent);
    round_trip(&v.0, packet, decode, Stage20::encode);
}

#[test]
fn buy535_matches_documented_record_order_and_chunked_strings() {
    let record = ShopBuyRecord535 {
        key: 0x0123_4567,
        value_d4: 2,
        metadata: 0x4000,
        quantity: 3,
        days: 4,
        base_price: 500,
        reference_price: 600,
        value_50: 7,
        currency: 1,
        value_128: 8,
        name: b"ABCDEFG".to_vec(),
        extra: vec![],
    };
    let mut second = record.clone();
    second.key = 0x89ab_cdef;
    second.name.clear();
    second.extra = vec![0xb0, 0xa1];
    let mut v = Vector::default();
    v.dword(0x7654_3210);
    v.dword(2);
    for (key, name_len, name, extra_len, extra) in [
        (
            0x0123_4567,
            7,
            &[0xd2, 0x89, 0x11, 0xd4, 0xe3, 0x2c, 0x1d][..],
            0,
            &[][..],
        ),
        (0x89ab_cdef, 0, &[][..], 2, &[0x04, 0xd9][..]),
    ] {
        for word in [key, 2, 0x4000, 3, 4, 500, 600, 7] {
            v.dword(word);
        }
        v.byte(1);
        v.byte(8);
        v.string(name_len, name);
        v.string(extra_len, extra);
    }
    round_trip(
        &v.0,
        ShopBuy535 {
            stage_context: 0x7654_3210,
            records: vec![record, second],
        },
        ShopBuy535::decode,
        ShopBuy535::encode,
    );
    let mut bad_count = v.0.clone();
    bad_count[4..8].copy_from_slice(&[0x69, 0x35, 0xac, 0x6a]);
    assert!(ShopBuy535::decode(&bad_count).is_err());
    v.0[42..44].copy_from_slice(&[0x5a, 0x96]);
    assert!(ShopBuy535::decode(&v.0).is_err());
}

#[test]
fn result229_item_branches_expect_fixed_words_and_only_the_guarded_list() {
    let words = [2026, 11, 29, 4, 5, 6, 7, 8];
    let entries = vec![(9, 0x1122_3344_5566_7788), (10, u64::MAX)];
    for result in [0, 2, 37, 47, 48] {
        for item_preview in [false, true] {
            for entry_guard in [false, true] {
                let layout = ShopBuy229Layout {
                    item_preview,
                    entries: entry_guard,
                    gift_retry: None,
                };
                let has_entries = entry_guard && result != 47;
                let mut v = Vector::default();
                v.byte(result);
                if item_preview {
                    v.byte(1);
                    v.dword(501);
                }
                for word in words {
                    v.word(word);
                }
                if has_entries {
                    v.dword(2);
                    v.dword(9);
                    v.qword(0x1122_3344_5566_7788);
                    v.dword(10);
                    v.qword(u64::MAX);
                }
                round_trip(
                    &v.0,
                    ShopBuy229 {
                        result,
                        fields: ShopBuy229Fields::Item {
                            preview: item_preview.then_some((true, 501)),
                            words,
                            entries: has_entries.then(|| entries.clone()),
                        },
                    },
                    |bytes| ShopBuy229::decode(bytes, layout),
                    |packet| packet.encode(layout),
                );
                if has_entries {
                    let count = 1 + if item_preview { 5 } else { 0 } + 16;
                    v.0[count..count + 4].copy_from_slice(&[0x69, 0x35, 0xac, 0x6a]);
                    assert!(ShopBuy229::decode(&v.0, layout).is_err());
                }
            }
        }
    }
}

#[test]
fn result229_validates_gift_retry_paths_and_optional_strings() {
    let decode = |bytes: &[u8]| ShopBuy229::decode(bytes, ShopBuy229Layout::default());
    let no_fields = ShopBuy229 {
        result: 4,
        fields: ShopBuy229Fields::None,
    };
    round_trip(&[0x5e], no_fields, decode, |value| {
        value.encode(ShopBuy229Layout::default())
    });

    for sub_5705c0 in [false, true] {
        for sub_1041a00 in [false, true] {
            let layout = ShopBuy229Layout {
                gift_retry: Some(ShopGiftRetryLayout {
                    sub_5705c0,
                    sub_1041a00,
                }),
                ..ShopBuy229Layout::default()
            };
            let mut v = Vector::default();
            v.byte(4);
            v.dword(65);
            v.string(1, &[0x1b]); // A.
            v.string(1, &[0x18]); // B.
            if sub_5705c0 {
                v.string(0, &[]);
            }
            if sub_1041a00 {
                v.string(1, &[0x19]); // C.
                v.string(1, &[0x1e]); // D.
            }
            let value = ShopBuy229 {
                result: 4,
                fields: ShopBuy229Fields::GiftRetry {
                    key: 65,
                    recipient: b"A".to_vec(),
                    message: b"B".to_vec(),
                    password: sub_5705c0.then(Vec::new),
                    tpa: sub_1041a00.then(|| [b"C".to_vec(), b"D".to_vec()]),
                },
            };
            assert!(value.encode(ShopBuy229Layout::default()).is_err());
            round_trip(
                &v.0,
                value,
                |bytes| ShopBuy229::decode(bytes, layout),
                |value| value.encode(layout),
            );
        }
    }
}

#[test]
fn result229_checks_word_boolean_empty_and_unknown_branches() {
    let layout = ShopBuy229Layout::default();
    let decode = |bytes: &[u8]| ShopBuy229::decode(bytes, layout);
    for result in [6, 9, 15, 24] {
        round_trip(
            &[result ^ 0x5a, 0x97, 0xc8, 0x50, 0x91],
            ShopBuy229 {
                result,
                fields: ShopBuy229Fields::Word(0x0102_0304),
            },
            decode,
            |packet| packet.encode(layout),
        );
    }
    for ok in [false, true] {
        round_trip(
            &[0x66, u8::from(ok) ^ 0x5a],
            ShopBuy229 {
                result: 60,
                fields: ShopBuy229Fields::MultipleBuy(ok),
            },
            decode,
            |packet| packet.encode(layout),
        );
    }
    assert_eq!(
        decode(&[0x66, 0x58]).unwrap().fields,
        ShopBuy229Fields::MultipleBuy(true)
    );
    for result in [1, 27, 28, 29, 36, 59, 61, 63, 71] {
        round_trip(
            &[result ^ 0x5a],
            ShopBuy229 {
                result,
                fields: ShopBuy229Fields::None,
            },
            decode,
            |packet| packet.encode(layout),
        );
    }
    for result in [33, 44, 62, 72, 255] {
        assert!(decode(&[result ^ 0x5a]).is_err());
        assert!(
            ShopBuy229 {
                result,
                fields: ShopBuy229Fields::None
            }
            .encode(layout)
            .is_err()
        );
    }
    assert!(
        ShopBuy229 {
            result: 6,
            fields: ShopBuy229Fields::None
        }
        .encode(layout)
        .is_err()
    );
}

#[test]
fn equip519_distinguishes_guard_bytes_from_token_zero() {
    let mut v = Vector::default();
    v.byte(1);
    v.byte(7);
    v.dword(0x1234_5678);
    v.string(2, &[0x04, 0xd9]);
    let mut packet = MyPageEquip519 {
        index: 1,
        slot: 7,
        token: 0x1234_5678,
        name: vec![0xb0, 0xa1],
        extra: None,
    };
    round_trip(
        &v.0,
        packet.clone(),
        |bytes| MyPageEquip519::decode(bytes, false),
        MyPageEquip519::encode,
    );
    assert!(MyPageEquip519::decode(&v.0, true).is_err());

    v.0[2..6].copy_from_slice(&[0x96, 0xca, 0x53, 0x95]);
    v.byte(23);
    v.byte(42);
    packet.token = 0;
    packet.extra = Some(MyPageEquip519Extra {
        catalog_value: 23,
        derived_value: 42,
    });
    round_trip(
        &v.0,
        packet,
        |bytes| MyPageEquip519::decode(bytes, true),
        MyPageEquip519::encode,
    );
    assert!(MyPageEquip519::decode(&v.0, false).is_err());
}

fn mypage_record() -> MyPage235Record {
    MyPage235Record {
        extended: None,
        a: 100,
        b: 2,
        words: [300, 400, 500],
        c: 3,
        d: 4,
        e: 0x1234,
        strings: [b"A".to_vec(), vec![]],
    }
}

#[test]
fn mypage235_matches_nested_groups_and_preserves_extension_flags_and_tail() {
    let layout = MyPage235Layout::default();
    let record = mypage_record();
    let mut extended = record.clone();
    extended.extended = Some(MyPage235Extended {
        flag: NonZeroU8::new(7).unwrap(),
        value: 600,
        strings: [vec![], b"B".to_vec()],
    });
    let mut v = Vector::default();
    v.byte(2); // Two groups.
    v.byte(0); // First group is empty.
    v.byte(2);
    for extended in [false, true] {
        v.byte(if extended { 7 } else { 0 });
        if extended {
            v.dword(600);
            v.string(0, &[]);
            v.string(1, &[0x18]); // B.
        }
        v.dword(100);
        v.byte(2);
        for word in [300, 400, 500] {
            v.dword(word);
        }
        v.byte(3);
        v.byte(4);
        v.word(0x1234);
        v.string(1, &[0x1b]); // A.
        v.string(0, &[]);
    }
    v.byte(128);
    let decode = |bytes: &[u8]| MyPageInventory235::decode(bytes, layout);
    round_trip(
        &v.0,
        MyPageInventory235 {
            groups: vec![vec![], vec![record, extended]],
            tail: 128,
        },
        decode,
        |value| value.encode(layout),
    );

    v.0[2] = 0xa5; // Record count 255 exceeds the available body.
    assert!(decode(&v.0).is_err());
    round_trip(
        &[0x5a, 0x5a],
        MyPageInventory235 {
            groups: vec![],
            tail: 0,
        },
        decode,
        |value| value.encode(layout),
    );
}

#[test]
fn mypage235_rejects_unspecified_guard_blocks_and_encode_count_overflow() {
    let packet = MyPageInventory235 {
        groups: vec![],
        tail: 0,
    };
    for layout in [
        MyPage235Layout {
            sub_11dc4a0: true,
            sub_11dc4e0: false,
        },
        MyPage235Layout {
            sub_11dc4a0: false,
            sub_11dc4e0: true,
        },
    ] {
        assert_eq!(
            MyPageInventory235::decode(&[0x5a, 0x5a], layout)
                .unwrap_err()
                .kind(),
            io::ErrorKind::Unsupported
        );
        assert_eq!(
            packet.encode(layout).unwrap_err().kind(),
            io::ErrorKind::Unsupported
        );
    }
    for groups in [vec![vec![]; 256], vec![vec![mypage_record(); 256]]] {
        assert!(
            MyPageInventory235 { groups, tail: 0 }
                .encode(MyPage235Layout::default())
                .is_err()
        );
    }
}

#[test]
fn string_and_body_bounds_reject_oversized_inputs_without_truncation() {
    let max_body = MAX_FRAME_LEN - FRAME_OVERHEAD;
    let mut packet = MyPageEquip519 {
        index: 0,
        slot: 0,
        token: 0,
        name: vec![b'A'; max_body - 8],
        extra: None,
    };
    let mut body = packet.encode().unwrap();
    assert_eq!(body.len(), max_body);
    assert_eq!(MyPageEquip519::decode(&body, false).unwrap(), packet);

    body.push(0);
    assert_eq!(
        MyPageEquip519::decode(&body, false).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    packet.name.push(b'A');
    assert_eq!(
        packet.encode().unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    packet.name.resize(usize::from(u16::MAX) + 1, b'A');
    assert_eq!(
        packet.encode().unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );

    let overflowing_blob = Stage20 {
        blob: vec![0; max_body],
        ..stage20_value()
    };
    assert_eq!(
        overflowing_blob.encode().unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
}

#[test]
fn peer_user_info_70_and_cash_inventory_locker_codecs_match_kr00967_layout() {
    assert_eq!(
        encode_user_info_70_not_found().unwrap(),
        [0x96, 0xca, 0x53, 0x94]
    );

    let peer = PeerUserInfo70 {
        name: b"CookieB".to_vec(),
        wins: 12,
        draws: 3,
        losses: 4,
        guild_role: 1,
        guild_name: b"BoomKR".to_vec(),
        guild_mark: 7,
        level: 5,
        exp: 450,
        next_exp: 1000,
        equipped_sys_item_ids: vec![1001, 2002],
    };
    let encoded70 = encode_peer_user_info_70(&peer).unwrap();
    // Begins with u32(0) result, u32(0) is_own, and u16(7) + scrambled "CookieB" (no local_index u8!).
    assert_eq!(
        &encoded70[..17],
        &[
            0x96, 0xca, 0x53, 0x95, 0x96, 0xca, 0x53, 0x95, 0xa5, 0x6e, 0xfd, 0xa5, 0x3c, 0xd6,
            0xc0, 0x00, 0x18,
        ]
    );

    let mut q536 = Vector::default();
    q536.string(7, &[0xfd, 0xa5, 0x3c, 0xd6, 0xc0, 0x00, 0x18]);
    assert_eq!(decode_peer_status_query536(&q536.0).unwrap(), b"CookieB");
    let av253 = encode_peer_avatar_253(4, &[1001]).unwrap();
    assert_eq!(av253.len(), 16);
    assert_eq!(&av253[..4], &[0x5a, 0x5a, 0x5a, 0x5a]);

    assert_eq!(validate_cash_inventory574(&[0x5a]).unwrap(), 0);
    assert_eq!(validate_cash_inventory574(&[0x5b]).unwrap(), 1);
    assert!(validate_cash_inventory574(&[0x58]).is_err());

    assert_eq!(
        CashInventory580::decode(&[0x5a, 0x5a]).unwrap(),
        CashInventory580 {
            local_index: 0,
            sub_cmd: 0,
        }
    );
    assert_eq!(
        encode_cash_inventory_404(0).unwrap(),
        [0x5a, 0x5b, 0xa5, 0x69]
    );
    assert_eq!(encode_cash_inventory_404(2).unwrap(), [0x58, 0x5a]);
}
