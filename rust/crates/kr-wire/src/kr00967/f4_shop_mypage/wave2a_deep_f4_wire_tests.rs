use super::*;

#[test]
fn coupon527_sell245_gift230_slash637_modify68_rank583_and_channel65_roundtrip() {
    let c527 = Coupon527 {
        serial: b"N7BOOM2026".to_vec(),
        tpa_name: Vec::new(),
        tpa_birth: Vec::new(),
    };
    assert_eq!(Coupon527::decode(&c527.encode().unwrap()).unwrap(), c527);

    let sell_req = ShopSellBack529 {
        shop_item_key: 3_500_003,
        slot_or_uid: 7,
        lock_password: None,
    };
    assert_eq!(
        ShopSellBack529::decode(&sell_req.encode().unwrap()).unwrap(),
        sell_req
    );
    let sell_req_pwd = ShopSellBack529 {
        shop_item_key: 3_700_053,
        slot_or_uid: 4,
        lock_password: Some(b"boom77".to_vec()),
    };
    assert_eq!(
        ShopSellBack529::decode(&sell_req_pwd.encode().unwrap()).unwrap(),
        sell_req_pwd
    );

    let sell_ok = ShopSellResult245::ok(0, 42, 250_000, 350_000);
    assert_eq!(
        ShopSellResult245::decode(&sell_ok.encode().unwrap()).unwrap(),
        sell_ok
    );
    let sell_err = ShopSellResult245::error(0, 4);
    assert_eq!(
        ShopSellResult245::decode(&sell_err.encode().unwrap()).unwrap(),
        sell_err
    );

    let g230 = GiftCount230 { unread_count: 3 };
    assert_eq!(GiftCount230::decode(&g230.encode().unwrap()).unwrap(), g230);

    let sc = SlashCommand637 {
        command: b"/sc".to_vec(),
        argument: b"UpdateFxItem".to_vec(),
    };
    assert_eq!(SlashCommand637::decode(&sc.encode().unwrap()).unwrap(), sc);

    let wb749 = ShopWishBuy749 {
        entries: vec![
            ShopWishBuyEntry749 {
                sub_opcode: 506,
                special_strings: None,
                item: ShopBuySingle506 {
                    local_index: 0,
                    item_key: 1600401,
                    currency: 1,
                    is_package: false,
                    flag_rent_or_event: false,
                    flag_oneplusone: false,
                    flag_ca4ce0: false,
                },
            },
            ShopWishBuyEntry749 {
                sub_opcode: 506,
                special_strings: None,
                item: ShopBuySingle506 {
                    local_index: 0,
                    item_key: 1600402,
                    currency: 1,
                    is_package: false,
                    flag_rent_or_event: false,
                    flag_oneplusone: false,
                    flag_ca4ce0: false,
                },
            },
        ],
    };
    assert_eq!(
        ShopWishBuy749::decode(&wb749.encode().unwrap()).unwrap(),
        wb749
    );

    let m68 = ModifyUserInfo68 {
        local_index: 0,
        new_password: b"boom77".to_vec(),
        real_name: b"CookieA".to_vec(),
        open_real_name: 1,
        self_intro: b"Xin chao Boom!".to_vec(),
        show_self_intro: 1,
        email: b"a@b.vn".to_vec(),
        couple_intro: b"Love".to_vec(),
        is_pwd_changed: 1,
    };
    assert_eq!(
        ModifyUserInfo68::decode(&m68.encode().unwrap()).unwrap(),
        m68
    );

    let r215 = RankRequest215 { rank_type: 1 };
    assert_eq!(
        RankRequest215::decode(&r215.encode().unwrap()).unwrap(),
        r215
    );
    let r583 = RankList583 {
        entries: vec![(b"CookieA".to_vec(), 15), (b"CookieB".to_vec(), 9)],
    };
    assert_eq!(RankList583::decode(&r583.encode().unwrap()).unwrap(), r583);
    let r639 = MonsterRankReq639 {
        mode: 0,
        target_name: b"CookieA".to_vec(),
    };
    assert_eq!(
        MonsterRankReq639::decode(&r639.encode().unwrap()).unwrap(),
        r639
    );
    let r362 = MonsterRankReply362 {
        target_name: b"CookieA".to_vec(),
        mode: 0,
        entries: vec![(b"mon01".to_vec(), 5)],
    };
    assert_eq!(
        MonsterRankReply362::decode(&r362.encode().unwrap()).unwrap(),
        r362
    );

    let pre65 = ChannelMovePre65 {
        host_key: None,
        users: vec![(b"CookieA".to_vec(), 12345)],
    };
    assert_eq!(
        ChannelMovePre65::decode(&pre65.encode().unwrap()).unwrap(),
        pre65
    );
    let ack63 = ChannelMovePreAck63 { ok: true };
    assert_eq!(
        ChannelMovePreAck63::decode(&ack63.encode().unwrap()).unwrap(),
        ack63
    );
    let req12_short = ChannelMoveReq12 {
        channel_id: 0,
        channel_type: None,
    };
    assert_eq!(
        ChannelMoveReq12::decode(&req12_short.encode().unwrap()).unwrap(),
        req12_short
    );
    let req12_typed = ChannelMoveReq12 {
        channel_id: 2,
        channel_type: Some(0x80),
    };
    assert_eq!(
        ChannelMoveReq12::decode(&req12_typed.encode().unwrap()).unwrap(),
        req12_typed
    );
    assert_eq!(
        ChannelMovePre65::decode(&[]).unwrap(),
        ChannelMovePre65 {
            host_key: None,
            users: Vec::new()
        }
    );

    let dict603 = encode_title_dictionary_603(&[TitleDictionaryEntry603 {
        title_id: 1_001_000,
        prefix_word: b"Cao thu",
        suffix_word: b"Boom",
        description: b"Thang 50 tran",
    }])
    .unwrap();
    assert!(!dict603.is_empty());
    let list604 = encode_user_titles_604(
        &[TitleUnlockedEntry604 {
            title_id: 1_001_000,
            progress: 50,
            target: 50,
            status: 2,
            is_new: 0,
        }],
        1_001_000,
        2_017_000,
    )
    .unwrap();
    // 1 (u8) + 4 (u32) + 1 * (17 + 32) + 8 = 62 bytes
    assert_eq!(list604.len(), 62);

    let opt746 = encode_game_options_746(0).unwrap();
    assert_eq!(opt746, vec![0x96, 0xca, 0x53, 0x95]);
    assert_eq!(crate::read_uint(&opt746, crate::Width::U32).unwrap(), 0);
    let mut pkt776 = Writer::default();
    pkt776.string(b"CookieA").unwrap();
    pkt776.u32(1).unwrap();
    let (u776, f776) = decode_game_options_save_776(&pkt776.0).unwrap();
    assert_eq!(u776, b"CookieA");
    assert_eq!(f776, 1);
}

#[test]
fn rewrite_fxstock_stream_updates_price_currency_discount_and_disable_with_valid_crc() {
    fn synth_record(
        key: u32,
        item_id: u32,
        name: &[u8],
        price: u32,
        ref_price: u32,
        currency: u8,
    ) -> Vec<u8> {
        let mut r = Vec::new();
        r.extend_from_slice(&key.to_le_bytes());
        r.push(18); // item_type
        r.extend_from_slice(&(name.len() as u32).to_le_bytes());
        r.extend_from_slice(name);
        r.extend_from_slice(&0u32.to_le_bytes()); // _w1
        r.extend_from_slice(&item_id.to_le_bytes());
        r.extend_from_slice(&1u32.to_le_bytes()); // bundle_count
        let icon = b"Item/Test";
        r.extend_from_slice(&(icon.len() as u32).to_le_bytes());
        r.extend_from_slice(icon);
        r.extend_from_slice(&price.to_le_bytes());
        r.extend_from_slice(&ref_price.to_le_bytes());
        let mut mid = [0u8; 12];
        if key == 1002 {
            mid[5..7].copy_from_slice(&365u16.to_le_bytes());
        }
        r.extend_from_slice(&mid);
        r.push(currency);
        r.extend_from_slice(&[0u8; 15 + 68]); // _tail
        r
    }

    let mut raw = Vec::new();
    raw.extend_from_slice(&3u32.to_le_bytes());
    raw.extend_from_slice(&synth_record(1001, 50001, b"LucciHat", 40_000, 0, 1));
    raw.extend_from_slice(&synth_record(1002, 50002, b"CashWing", 1_200, 0, 0));
    raw.extend_from_slice(&synth_record(1003, 50003, b"HiddenItem", 900, 0, 0));

    let mut stream_bytes = Vec::with_capacity(6 + raw.len());
    stream_bytes.push(0x18);
    stream_bytes.extend_from_slice(&((1 + raw.len()) as u32).to_le_bytes());
    stream_bytes.push(0x00); // uncompressed base
    stream_bytes.extend_from_slice(&raw);
    let mut ssi1_file = b"ssi1".to_vec();
    ssi1_file.extend_from_slice(&adler32_seed0(&stream_bytes).to_le_bytes());
    ssi1_file.extend_from_slice(&stream_bytes);
    let base = parse_ssi1_stream(&ssi1_file).expect("valid base ssi1");

    // No-op rewrite returns identical stream & checksum without re-encoding
    let unchanged = rewrite_fxstock_stream(&base, |_, p, rp, c| FxStockRecordPatch {
        price: p,
        ref_price: rp,
        currency: c,
        enabled: true,
        direct_buy_tab: None,
        popularity_rank: None,
    })
    .expect("noop rewrite");
    assert_eq!(unchanged, base);

    // Rewrite: flip 1001 Vàng (1) -> Xu (0) at 500 with ref_price 1000, flip 1002 Xu (0) -> Vàng (1) at 25000, disable 1003!
    let patched = rewrite_fxstock_stream(&base, |key, p, rp, c| match key {
        1001 => FxStockRecordPatch {
            price: 500,
            ref_price: 1_000,
            currency: 0,
            enabled: true,
            direct_buy_tab: Some([1, 7]),
            popularity_rank: Some(999),
        },
        1002 => FxStockRecordPatch {
            price: 25_000,
            ref_price: 50_000,
            currency: 1,
            enabled: true,
            direct_buy_tab: None,
            popularity_rank: None,
        },
        1003 => FxStockRecordPatch {
            price: p,
            ref_price: rp,
            currency: c,
            enabled: false,
            direct_buy_tab: None,
            popularity_rank: None,
        },
        _ => unreachable!(),
    })
    .expect("patched rewrite");

    assert_ne!(patched.stream_checksum, base.stream_checksum);
    let mut patched_file = b"ssi1".to_vec();
    patched_file.extend_from_slice(&patched.file_crc.to_le_bytes());
    patched_file.extend_from_slice(&patched.stream_bytes);
    let reparsed = parse_ssi1_stream(&patched_file).expect("valid patched ssi1");
    assert_eq!(reparsed.stream_checksum, patched.stream_checksum);

    let metas = parse_fxstock_metas(&reparsed.stream_bytes).expect("metas");
    assert_eq!(metas.len(), 2);
    assert_eq!((metas[0].rental_days, metas[1].rental_days), (0, 365));
    let items_with_tabs = parse_fxstock_sysitems_with_tabs(&reparsed.stream_bytes).expect("tabs");
    assert_eq!(items_with_tabs[0].1, [1, 7]);
    assert_eq!(
        (
            metas[0].key,
            metas[0].price,
            metas[0].ref_price,
            metas[0].currency
        ),
        (1001, 500, 1_000, 0)
    );
    assert_eq!(
        (
            metas[1].key,
            metas[1].price,
            metas[1].ref_price,
            metas[1].currency
        ),
        (1002, 25_000, 50_000, 1)
    );
}

#[test]
fn normalize_kr00967_icon_fixes_verified_pet_key_speaker_and_case_paths() {
    assert_eq!(
        normalize_kr00967_icon(59, 600_001, b"Item/Pet001").as_deref(),
        Some(b"Item/ItemPet001".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(59, 600_002, b"Item/Pet002").as_deref(),
        Some(b"Item/ItemPet002".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(59, 150_549, b"Item/Pet010").as_deref(),
        Some(b"Item/ItemPet010".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(59, 150_151, b"Item/AvatarDeco").as_deref(),
        Some(b"Item/ItemPet004".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(60, 610_002, b"ItemItemPetKey").as_deref(),
        Some(b"Item/ItemPetKey".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(34, 150_443, b"ItemHammer11").as_deref(),
        Some(b"Icon/ItemHammer11".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(34, 151_619, b"Icon/ItemHammer16").as_deref(),
        Some(b"Icon/ItemHammer08".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(34, 87_002, b"Icon/ItemHammer").as_deref(),
        Some(b"Icon/ItemHammer13".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(15, 1_700_028, b"LineFriends/ItemSpeaker_Line_Brown").as_deref(),
        Some(b"Item/ItemSpeaker_Line_Brown".as_slice())
    );
    // `cat = 32` auto-prepends `Icon/` inside CA.exe (`0x1169f20`); keep bare stems.
    assert_eq!(normalize_kr00967_icon(32, 150_510, b"ItemStarSeed"), None);
    assert_eq!(
        normalize_kr00967_icon(32, 153_407, b"IconRedJamStone").as_deref(),
        Some(b"RedJamStone".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(32, 153_406, b"Icon/Monthly_Speaker").as_deref(),
        Some(b"Monthly_Speaker".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(13, 1_700_103, b"Item/LucciBagX50").as_deref(),
        Some(b"Item/LucciBagx50".as_slice())
    );
    assert_eq!(
        normalize_kr00967_icon(26, 1_600_159, b"Icon/SetCharDeco_0073Icon").as_deref(),
        Some(b"Icon/SetCharDeco_0073icon".as_slice())
    );
    // Categories resolved via field_56/68/80 stay untouched.
    assert_eq!(normalize_kr00967_icon(14, 7_024, b"Item/Bomb015"), None);
    assert_eq!(
        normalize_kr00967_icon(19, 1_500_001, b"Item/AvatarDeco"),
        None
    );

    // Confirm rewrite_fxstock_stream actually rewrites `Item/Pet001` inside S->C 20/64 stream.
    let mut raw = Vec::new();
    raw.extend_from_slice(&1u32.to_le_bytes());
    raw.extend_from_slice(&1_600_281u32.to_le_bytes());
    raw.push(59);
    raw.extend_from_slice(&10u32.to_le_bytes());
    raw.extend_from_slice(b"Bunny mini");
    raw.extend_from_slice(&0u32.to_le_bytes());
    raw.extend_from_slice(&600_001u32.to_le_bytes());
    raw.extend_from_slice(&1u32.to_le_bytes());
    raw.extend_from_slice(&11u32.to_le_bytes());
    raw.extend_from_slice(b"Item/Pet001");
    raw.extend_from_slice(&8_000u32.to_le_bytes());
    raw.extend_from_slice(&0u32.to_le_bytes());
    raw.extend_from_slice(&[0u8; 12]);
    raw.push(0);
    raw.extend_from_slice(&[0u8; 15 + 68]);
    let mut stream = vec![0x18];
    stream.extend_from_slice(&(1 + raw.len() as u32).to_le_bytes());
    stream.push(0x00);
    stream.extend_from_slice(&raw);
    let mut file_bytes = b"ssi1".to_vec();
    file_bytes.extend_from_slice(&adler32_seed0(&stream).to_le_bytes());
    file_bytes.extend_from_slice(&stream);
    let base = parse_ssi1_stream(&file_bytes).expect("valid base");
    let patched = rewrite_fxstock_stream(&base, |_, p, rp, c| FxStockRecordPatch {
        price: p,
        ref_price: rp,
        currency: c,
        enabled: true,
        direct_buy_tab: None,
        popularity_rank: None,
    })
    .expect("icon rewrite");
    assert_ne!(patched.stream_checksum, base.stream_checksum);
    let items = parse_fxstock_sysitems(&patched.stream_bytes).expect("reparsed items");
    assert_eq!(items[0].icon, b"Item/ItemPet001");
}
