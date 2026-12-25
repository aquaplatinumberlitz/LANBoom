use super::*;

#[test]
fn mypage_select69_accepts_peer_flag_without_local_index() {
    let mut peer = crate::write_uint(b"CookieB".len() as u64, Width::U16).unwrap();
    peer.extend(crate::kr00967::encode_bytes(b"CookieB").unwrap());
    peer.extend(crate::write_uint(0, Width::U8).unwrap());
    let decoded = MyPageSelect69::decode(&peer).expect("peer flag=0 is a valid user-page request");
    assert_eq!(decoded.name, b"CookieB");
    assert!(!decoded.is_own);
    assert_eq!(decoded.local_index, 0);
}

#[test]
fn diy_bomb_registration_and_permanent_slots() {
    let mut body = [
        150, 202, 83, 149, 150, 202, 83, 134, 150, 202, 93, 141, 150, 202, 83, 149, 150, 202, 83,
        149, 192, 164, 83, 149, 165, 107, 91,
    ];
    let change = BombChange {
        local: 0,
        slot: 0,
        item: 153198,
        equip: true,
    };
    assert_eq!(BombChange::decode(&body).unwrap(), change);
    body[26] = 90;
    assert_eq!(
        BombChange::decode(&body).unwrap(),
        BombChange {
            equip: false,
            ..change
        }
    );
    body[26] = 88;
    assert!(BombChange::decode(&body).is_err());
    assert!(BombChange::decode(&body[..26]).is_err());
    let slots = bomb_slots_654(0, [153198, 0]).unwrap();
    let (_, _, _, raw) = decode_memory_stream(&slots[4..]);
    assert_eq!(raw.len(), 8 + 6 * 25);
    assert_eq!(raw[4], 6);
    assert_eq!(raw[12..16], 153198u32.to_le_bytes());
    assert_eq!(
        raw[8..]
            .as_chunks::<25>()
            .0
            .iter()
            .map(|r| r[8])
            .collect::<Vec<_>>(),
        [1, 1, 0, 0, 0, 0]
    );
}

fn decode_memory_stream(wire: &[u8]) -> (u8, u32, u8, Vec<u8>) {
    let mut r = Reader::new(wire).unwrap();
    let buf = r.blob().unwrap();
    r.finish().unwrap();
    assert!(buf.len() > 5);
    let magic = buf[0];
    let inner_len = u32::from_le_bytes(buf[1..5].try_into().unwrap());
    assert_eq!(buf.len(), 5 + inner_len as usize);
    (magic, inner_len, buf[5], buf[6..].to_vec())
}

#[test]
fn memory_stream_empty_shop_encoders_match_wire_layout() {
    assert!(encode_memory_stream_raw_blob(&[]).is_err());

    let p64 = encode_empty_shop_stock_64().unwrap();
    let mut r64 = Reader::new(&p64).unwrap();
    assert_eq!(r64.u32().unwrap(), 1);
    assert_eq!(r64.u32().unwrap(), 0);
    let stock_blob = r64.blob().unwrap();
    r64.finish().unwrap();
    assert_eq!(stock_blob, [0x18, 5, 0, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(p64.len(), 8 + 4 + 10);

    for (wire, expected_raw) in [
        (encode_empty_shop_packagemap_65().unwrap(), vec![0u8; 2]),
        (encode_empty_shop_stringtable_231().unwrap(), vec![0u8; 2]),
        (encode_empty_shop_product_406().unwrap(), vec![0u8; 10]),
    ] {
        let (magic, inner_len, flag, raw) = decode_memory_stream(&wire);
        assert_eq!(magic, 0x18);
        assert_eq!(inner_len as usize, 1 + expected_raw.len());
        assert_eq!(flag, 0x00);
        assert_eq!(raw, expected_raw);
    }
}

fn build_ssi1(inner: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(13 + inner.len());
    out.extend_from_slice(b"ssi1");
    out.extend_from_slice(&[0; 4]);
    out.push(0x18);
    out.extend_from_slice(&(inner.len() as u32).to_le_bytes());
    out.extend_from_slice(inner);
    let file_crc = adler32_seed0(&out[8..]);
    out[4..8].copy_from_slice(&file_crc.to_le_bytes());
    out
}

#[test]
fn adler32_seed0_and_ssi1_parser_round_trip() {
    assert_eq!(adler32_seed0(&[]), 0);
    assert_eq!(adler32_seed0(b"abc"), (0x024a << 16) | 0x0126);

    let raw_ssi1 = build_ssi1(&[0x00, 0x01, 0x02, 0x03, 0x04]);
    let parsed = parse_ssi1_stream(&raw_ssi1).unwrap();
    assert_eq!(parsed.stream_checksum, adler32_seed0(&[0x00, 1, 2, 3, 4]));
    assert_eq!(parsed.stream_bytes, raw_ssi1[8..]);

    let zlib_ssi1 = build_ssi1(&[0x01, 0x04, 0x00, 0x00, 0x00, 0x78, 0xda]);
    let parsed_zlib = parse_ssi1_stream(&zlib_ssi1).unwrap();
    assert_eq!(
        parsed_zlib.stream_checksum,
        adler32_seed0(&[0x01, 0x04, 0x00, 0x00, 0x00, 0x78, 0xda])
    );

    let mut bad_magic = raw_ssi1.clone();
    bad_magic[0] = b'x';
    assert!(parse_ssi1_stream(&bad_magic).is_err());

    let mut bad_crc = raw_ssi1.clone();
    bad_crc[4] ^= 0xff;
    assert!(parse_ssi1_stream(&bad_crc).is_err());

    assert!(parse_ssi1_stream(&build_ssi1(&[])).is_err());

    let mut bad_stream = raw_ssi1;
    bad_stream[8] = 0x19;
    let new_crc = adler32_seed0(&bad_stream[8..]);
    bad_stream[4..8].copy_from_slice(&new_crc.to_le_bytes());
    assert!(parse_ssi1_stream(&bad_stream).is_err());
}

#[test]
fn real_shop_part_encoders_validate_bounds() {
    let ssi1 = build_ssi1(&[0x00, 0x10, 0x20]);
    let parsed = parse_ssi1_stream(&ssi1).unwrap();
    let part0 = encode_shop_stock_part_64(2, 0, &parsed.stream_bytes).unwrap();
    let part1 = encode_shop_stock_part_64(2, 1, &parsed.stream_bytes).unwrap();
    let mut r0 = Reader::new(&part0).unwrap();
    assert_eq!(r0.u32().unwrap(), 2);
    assert_eq!(r0.u32().unwrap(), 0);
    assert_eq!(r0.blob().unwrap(), parsed.stream_bytes);
    r0.finish().unwrap();

    let mut r1 = Reader::new(&part1).unwrap();
    assert_eq!(r1.u32().unwrap(), 2);
    assert_eq!(r1.u32().unwrap(), 1);
    assert_eq!(r1.blob().unwrap(), parsed.stream_bytes);
    r1.finish().unwrap();

    assert!(encode_shop_stock_part_64(0, 0, &parsed.stream_bytes).is_err());
    assert!(encode_shop_stock_part_64(2, 2, &parsed.stream_bytes).is_err());
    assert_eq!(
        encode_shop_packagemap_65(&parsed.stream_bytes).unwrap(),
        encode_shop_stringtable_231(&parsed.stream_bytes).unwrap()
    );
    assert_eq!(
        encode_shop_product_406(&parsed.stream_bytes).unwrap(),
        encode_memory_stream_blob(&parsed.stream_bytes).unwrap()
    );
}

#[test]
fn shop_categories_675_encodes_memory_stream_tree() {
    assert!(encode_shop_categories_675(&[]).is_err());

    let wire = encode_shop_categories_675(DEFAULT_KR00967_SHOP_CATEGORIES).unwrap();
    let (magic, inner_len, flag, raw) = decode_memory_stream(&wire);
    assert_eq!(magic, 0x18);
    assert_eq!(flag, 0x00);
    assert_eq!(inner_len as usize, 1 + raw.len());

    let count = u16::from_le_bytes(raw[..2].try_into().unwrap());
    assert_eq!(count, 38);
    let mut cursor = &raw[2..];
    let mut parsed = Vec::new();
    for _ in 0..count {
        let cat_id = u32::from_le_bytes(cursor[0..4].try_into().unwrap());
        let sub_id = u32::from_le_bytes(cursor[4..8].try_into().unwrap());
        let len = u32::from_le_bytes(cursor[8..12].try_into().unwrap()) as usize;
        let name = &cursor[12..12 + len];
        parsed.push((cat_id, sub_id, name));
        cursor = &cursor[12 + len..];
    }
    assert!(cursor.is_empty());
    assert!(parsed.contains(&(0, 1, &[0xc3, 0xdf, 0xc3, 0xb5][..])));
    assert!(parsed.contains(&(1, 1, &[0xc0, 0xfc, 0xc3, 0xbc][..])));
    assert!(parsed.contains(&(2, 1, &[0xc0, 0xfc, 0xc3, 0xbc][..])));
    assert!(parsed.contains(&(3, 1, &[0xc0, 0xfc, 0xc3, 0xbc][..])));
    assert_eq!(
        parsed.first().copied(),
        Some((0, 0, &[0xc3, 0xdf, 0xc3, 0xb5][..]))
    );
    assert_eq!(
        parsed.last().copied(),
        Some((6, 1, &[0xbc, 0xbc, 0xc6, 0xae][..]))
    );

    for (tag, expected) in [
        ("vi", ShopFallbackLocale::Vi),
        ("EN", ShopFallbackLocale::En),
        ("ko", ShopFallbackLocale::Ko),
    ] {
        let loc = ShopFallbackLocale::from_tag(tag).unwrap();
        assert_eq!(loc, expected);
        assert_eq!(loc.shop_categories().len(), 38);
        assert_eq!(loc.fxstock_checksums().len(), 4);
        let encoded = encode_shop_categories_675(loc.shop_categories()).unwrap();
        let (_, _, _, loc_raw) = decode_memory_stream(&encoded);
        assert_eq!(u16::from_le_bytes(loc_raw[..2].try_into().unwrap()), 38);
    }
    assert!(ShopFallbackLocale::from_tag("fr").is_none());
}

#[test]
fn server_time_564_encodes_systemtime_and_noop_local_index() {
    let t0 = WireSystemTime::from_unix_secs(0);
    assert_eq!(
        t0,
        WireSystemTime {
            year: 1970,
            month: 1,
            day_of_week: 4,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        }
    );

    let leap = WireSystemTime::from_unix_secs(1_709_164_800);
    assert_eq!(
        (leap.year, leap.month, leap.day, leap.day_of_week),
        (2024, 2, 29, 4)
    );

    let now = WireSystemTime::from_unix_secs(1_795_996_800);
    assert_eq!(
        (now.year, now.month, now.day, now.day_of_week),
        (2026, 11, 30, 1)
    );

    let wire = encode_server_time_564(now).unwrap();
    assert_eq!(wire.len(), 29);
    let mut r = Reader::new(&wire[..17]).unwrap();
    assert_eq!(r.u16().unwrap(), 2026);
    assert_eq!(r.u16().unwrap(), 11);
    assert_eq!(r.u16().unwrap(), 1);
    assert_eq!(r.u16().unwrap(), 30);
    assert_eq!(r.u16().unwrap(), 0);
    assert_eq!(r.u16().unwrap(), 0);
    assert_eq!(r.u16().unwrap(), 0);
    assert_eq!(r.u16().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0xff);
    r.finish().unwrap();
    let (magic, inner_len, flag, raw) = decode_memory_stream(&wire[17..]);
    assert_eq!(magic, 0x18);
    assert_eq!(inner_len, 3);
    assert_eq!(flag, 0x00);
    assert_eq!(raw, vec![0, 0]);
}

#[test]
fn mypage_user_info_70_encodes_exact_kr00967_layout() {
    assert_eq!(encode_mypage_user_info_70(0, b"").unwrap().len(), 299);
    let wire = encode_mypage_user_info_70(1, b"CookieA").unwrap();
    assert_eq!(wire.len(), 299 + 2 * b"CookieA".len());

    let mut r = Reader::new(&wire).unwrap();
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u32().unwrap(), 1);
    assert_eq!(r.u8().unwrap(), 1);
    assert_eq!(r.string().unwrap(), b"CookieA");
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.string().unwrap(), b"");
    assert_eq!(r.string().unwrap(), b"");
    assert_eq!(r.u8().unwrap(), 0);
    for _ in 0..6 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.string().unwrap(), b"");
    assert_eq!(r.u16().unwrap(), 0);
    assert_eq!(r.string().unwrap(), b"");
    assert_eq!(r.u32().unwrap(), 0);
    for _ in 0..3 {
        assert_eq!(r.u8().unwrap(), 0);
    }
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    for _ in 0..5 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    assert_eq!(r.u8().unwrap(), 0);
    for _ in 0..4 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    for _ in 0..4 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    for _ in 0..6 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    assert_eq!(r.u8().unwrap(), 0);
    for _ in 0..8 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    assert_eq!(r.string().unwrap(), b"");
    assert_eq!(r.u16().unwrap(), 0);
    assert_eq!(r.string().unwrap(), b"CookieA");
    assert_eq!(r.string().unwrap(), b"");
    for _ in 0..4 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    assert_eq!(r.u8().unwrap(), 0);
    for _ in 0..2 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.string().unwrap(), b"");
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.string().unwrap(), b"");
    assert_eq!(r.string().unwrap(), b"");
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.string().unwrap(), b"");
    for _ in 0..2 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.string().unwrap(), b"");
    for _ in 0..5 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    for _ in 0..4 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    r.finish().unwrap();
}

#[test]
fn shop_buy_single_506_roundtrip_and_length_bounds() {
    let req = ShopBuySingle506 {
        local_index: 2,
        item_key: 1_600_377,
        currency: 1,
        is_package: false,
        flag_rent_or_event: true,
        flag_oneplusone: false,
        flag_ca4ce0: true,
    };
    let wire = req.encode().unwrap();
    assert_eq!(wire.len(), 10);
    assert_eq!(ShopBuySingle506::decode(&wire).unwrap(), req);
    assert!(ShopBuySingle506::decode(&wire[..9]).is_err());

    let mut extended = wire;
    extended.push(0);
    assert!(ShopBuySingle506::decode(&extended).is_err());
}

#[test]
fn parse_fxstock_prices_reads_raw_and_zlib_records() {
    use flate2::{Compression, write::ZlibEncoder};
    use std::io::Write;

    let build_record = |key: u32, currency: u8, price: u32| -> Vec<u8> {
        let mut rec = Vec::new();
        rec.extend_from_slice(&key.to_le_bytes());
        rec.push(1);
        rec.extend_from_slice(&4u32.to_le_bytes());
        rec.extend_from_slice(b"test");
        rec.extend_from_slice(&[0; 12]);
        rec.extend_from_slice(&4u32.to_le_bytes());
        rec.extend_from_slice(b"icon");
        rec.extend_from_slice(&price.to_le_bytes());
        rec.extend_from_slice(&price.to_le_bytes());
        rec.extend_from_slice(&[0; 12]);
        rec.push(currency);
        rec.extend_from_slice(&[0; 15 + 68]);
        rec
    };

    let mut empty_raw = Vec::new();
    empty_raw.extend_from_slice(&0u32.to_le_bytes());
    let empty_ssi1 = build_ssi1(&[&[0x00], empty_raw.as_slice()].concat());
    let empty_stream = parse_ssi1_stream(&empty_ssi1).unwrap().stream_bytes;
    assert_eq!(parse_fxstock_prices(&empty_stream).unwrap(), Vec::new());

    let mut raw = Vec::new();
    raw.extend_from_slice(&2u32.to_le_bytes());
    raw.extend_from_slice(&build_record(1_600_377, 1, 1));
    raw.extend_from_slice(&build_record(1_600_283, 1, 1000));

    let raw_ssi1 = build_ssi1(&[&[0x00], raw.as_slice()].concat());
    let raw_stream = parse_ssi1_stream(&raw_ssi1).unwrap().stream_bytes;
    assert_eq!(
        parse_fxstock_prices(&raw_stream).unwrap(),
        vec![
            FxStockPriceEntry {
                key: 1_600_377,
                currency: 1,
                price: 1,
            },
            FxStockPriceEntry {
                key: 1_600_283,
                currency: 1,
                price: 1000,
            },
        ]
    );

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(&raw).unwrap();
    let compressed = enc.finish().unwrap();
    let mut inner = vec![0x01];
    inner.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    inner.extend_from_slice(&compressed);
    let zlib_ssi1 = build_ssi1(&inner);
    let zlib_stream = parse_ssi1_stream(&zlib_ssi1).unwrap().stream_bytes;
    assert_eq!(
        parse_fxstock_prices(&zlib_stream).unwrap(),
        vec![
            FxStockPriceEntry {
                key: 1_600_377,
                currency: 1,
                price: 1,
            },
            FxStockPriceEntry {
                key: 1_600_283,
                currency: 1,
                price: 1000,
            },
        ]
    );
}

#[test]
fn parse_fxstock_sysitems_and_encode_51_packets() {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    let build_record = |key: u32, cat: u8, name: &[u8], item_id: u32, icon: &[u8]| -> Vec<u8> {
        let mut rec = Vec::new();
        rec.extend_from_slice(&key.to_le_bytes());
        rec.push(cat);
        rec.extend_from_slice(&(name.len() as u32).to_le_bytes());
        rec.extend_from_slice(name);
        rec.extend_from_slice(&key.to_le_bytes());
        rec.extend_from_slice(&item_id.to_le_bytes());
        rec.extend_from_slice(&1u32.to_le_bytes());
        rec.extend_from_slice(&(icon.len() as u32).to_le_bytes());
        rec.extend_from_slice(icon);
        rec.extend_from_slice(&1u32.to_le_bytes());
        rec.extend_from_slice(&1u32.to_le_bytes());
        rec.extend_from_slice(&[0; 12]);
        rec.push(1);
        rec.extend_from_slice(&[0; 15 + 68]);
        rec
    };

    let mut raw = Vec::new();
    raw.extend_from_slice(&3u32.to_le_bytes());
    raw.extend_from_slice(&build_record(1_600_377, 69, b"rod", 151_348, b"rod_ico"));
    raw.extend_from_slice(&build_record(99, 10, b"pkg", 0, b"pkg_ico"));
    raw.extend_from_slice(&build_record(1_600_033, 5, b"badge", 16, b"badge_ico"));

    let ssi1 = build_ssi1(&[&[0x00], raw.as_slice()].concat());
    let stream = parse_ssi1_stream(&ssi1).unwrap().stream_bytes;
    let records = parse_fxstock_sysitems(&stream).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].item_id, 151_348);
    assert_eq!(records[0].item_type, 69);
    assert_eq!(records[0].icon, b"rod_ico");
    assert_eq!(records[0].name, b"rod");
    assert_eq!(records[1].item_id, 16);

    assert!(encode_sys_item_catalog_51_packets(&[], 10).is_err());
    assert!(encode_sys_item_catalog_51_packets(&records, 0).is_err());

    let packets = encode_sys_item_catalog_51_packets(&records, 1).unwrap();
    assert_eq!(packets.len(), 3);
    assert_eq!(packets[0], 2u16.to_le_bytes());

    let mut r = Reader::new(&packets[1]).unwrap();
    let blob = r.blob().unwrap();
    r.finish().unwrap();
    assert_eq!(blob[0], 0x18);
    let inner_len = u32::from_le_bytes(blob[1..5].try_into().unwrap()) as usize;
    assert_eq!(5 + inner_len, blob.len());
    assert_eq!(blob[5], 0x01);
    let raw_len = u32::from_le_bytes(blob[6..10].try_into().unwrap()) as usize;
    let mut decompressed = Vec::new();
    ZlibDecoder::new(&blob[10..])
        .read_to_end(&mut decompressed)
        .unwrap();
    assert_eq!(decompressed.len(), raw_len);

    let mut expected = Vec::new();
    expected.extend_from_slice(&1u32.to_le_bytes());
    expected.extend_from_slice(&151_348u32.to_le_bytes());
    expected.push(69);
    expected.extend_from_slice(&7u32.to_le_bytes());
    expected.extend_from_slice(b"rod_ico");
    expected.extend_from_slice(&[0; 12]);
    expected.extend_from_slice(&3u32.to_le_bytes());
    expected.extend_from_slice(b"rod");
    expected.push(0);
    expected.extend_from_slice(&0u16.to_le_bytes());
    expected.push(0);
    assert_eq!(decompressed, expected);
}

#[test]
fn encode_profile_23_single_player_matches_13e4100_layout() {
    let body = encode_profile_23_single_player(7, 100_030, DEFAULT_PROFILE_23_BAG_PAGES, 3)
        .expect("encode S->C 23 single player");
    let mut r = Reader::new(&body).unwrap();
    assert_eq!(r.u8().unwrap(), 0); // v34
    assert_eq!(r.u8().unwrap(), 1); // v55
    assert_eq!(r.u16().unwrap(), 7); // level
    assert_eq!(r.u8().unwrap(), 2); // sub_13E2380 verified account
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 1); // lucci cap tier
    assert_eq!(r.u32().unwrap(), 100_030); // lucci
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u32().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u16().unwrap(), DEFAULT_PROFILE_23_BAG_PAGES);
    assert_eq!(r.u8().unwrap(), 3); // sub_13E5020 ext_slots
    assert!(r.string().unwrap().is_empty());
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u32().unwrap(), 0);
    let v24 = r.blob().unwrap();
    assert_eq!(v24[0], 0x18);
    assert_eq!(u32::from_le_bytes(v24[1..5].try_into().unwrap()), 18);
    assert_eq!(v24[5], 0x00);
    assert_eq!(v24[6..], [0u8; 17]);
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u8().unwrap(), 0);
    for _ in 0..4 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    let v26 = r.blob().unwrap();
    assert_eq!(v26[0], 0x18);
    assert_eq!(u32::from_le_bytes(v26[1..5].try_into().unwrap()), 5);
    assert_eq!(v26[5], 0x00);
    assert_eq!(v26[6..], [0u8; 4]);
    assert!(r.string().unwrap().is_empty());
    r.finish().unwrap();
}

#[test]
fn encode_profile_23_local_players_two_player_matches_13e4100_layout() {
    let body = encode_profile_23_local_players(&[
        (3, 50_000, DEFAULT_PROFILE_23_BAG_PAGES, 0),
        (5, 75_000, DEFAULT_PROFILE_23_BAG_PAGES, 0),
    ])
    .expect("encode S->C 23 two local players");
    let mut r = Reader::new(&body).unwrap();
    assert_eq!(r.u8().unwrap(), 0); // v34
    assert_eq!(r.u8().unwrap(), 2); // v55 = 2 local players
    for (exp_level, exp_lucci) in [(3u16, 50_000u32), (5u16, 75_000u32)] {
        assert_eq!(r.u16().unwrap(), exp_level);
        assert_eq!(r.u8().unwrap(), 2);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 1);
        assert_eq!(r.u32().unwrap(), exp_lucci);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u16().unwrap(), DEFAULT_PROFILE_23_BAG_PAGES);
        assert_eq!(r.u8().unwrap(), 0);
        assert!(r.string().unwrap().is_empty());
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u32().unwrap(), 0);
        let v24 = r.blob().unwrap();
        assert_eq!(v24[0], 0x18);
        assert_eq!(v24[6..], [0u8; 17]);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
        assert_eq!(r.u8().unwrap(), 0);
    }
    for _ in 0..8 {
        assert_eq!(r.u32().unwrap(), 0);
    }
    let v26 = r.blob().unwrap();
    assert_eq!(v26[0], 0x18);
    assert_eq!(u32::from_le_bytes(v26[1..5].try_into().unwrap()), 9);
    assert_eq!(v26[5], 0x00);
    assert_eq!(v26[6..], [0u8; 8]);
    assert!(r.string().unwrap().is_empty());
    assert!(r.string().unwrap().is_empty());
    r.finish().unwrap();
}
