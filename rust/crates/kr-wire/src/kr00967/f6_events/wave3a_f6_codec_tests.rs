use super::*;

#[test]
fn quest_table_state_accept_progress_cancel_and_reward_encode_cleanly() {
    let rows = vec![
        QuestTableRow277 {
            quest_id: 101,
            script_name: b"WelcomeToBnB.luc".to_vec(),
            flag: 1,
        },
        QuestTableRow277 {
            quest_id: 102,
            script_name: b"Novice.luc".to_vec(),
            flag: 1,
        },
    ];
    let body277 = encode_quest_table_277(&rows).expect("277");
    assert_eq!(decode_quest_table_277(&body277).expect("decode 277"), rows);

    let entry = QuestEntry48 {
        quest_id: 101,
        steps: [1, 0, 0, 0, 1, 0],
        state: 2,
        reward_lucci: 2500,
        reward_exp: 100,
        reward_item_id: 151350,
        is_new: 1,
        is_repeat: 0,
    };
    assert_eq!(QuestEntry48::from_bytes(&entry.to_bytes()), entry);

    // `CAHero*` & `PCRoom*` scripts are rejected fail-closed in `S->C 273`.
    assert!(encode_quest_list_273(0, 101, &[entry], &[(999, b"CAHeroQuest.luc")]).is_err());
    assert!(encode_quest_list_273(0, 101, &[entry], &[(999, b"PCRoomDaily.luc")]).is_err());

    let body273 =
        encode_quest_list_273(0, 101, &[entry], &[(101, b"WelcomeToBnB.luc")]).expect("273");
    let mut r = Reader::new(&body273).unwrap();
    assert_eq!(r.u8().unwrap(), 0);
    assert_eq!(r.u32().unwrap(), 101);
    assert_eq!(r.u32().unwrap(), 1);
    let entries_stream = r.blob().unwrap();
    assert_eq!(r.u32().unwrap(), 0);
    let scripts_stream = r.blob().unwrap();
    assert_eq!(r.u8().unwrap(), 0);
    r.finish().unwrap();
    let entries_inner = decode_smart_stream_18(&entries_stream, 4096).unwrap();
    assert_eq!(entries_inner.len(), 48);
    let scripts_inner = decode_smart_stream_18(&scripts_stream, 4096).unwrap();
    let mut sr: &[u8] = &scripts_inner;
    assert_eq!(u32::from_le_bytes(sr[..4].try_into().unwrap()), 101);
    sr = &sr[4..];
    assert_eq!(read_str32(&mut sr).unwrap(), b"WelcomeToBnB.luc");
    assert_eq!(sr, &0u32.to_le_bytes());

    let mut open512 = Writer::default();
    open512.u8(7).unwrap();
    open512.u8(0).unwrap();
    open512.u16(0).unwrap();
    open512.u8(1).unwrap();
    open512.u8(0).unwrap();
    assert_eq!(decode_quest_dlg_open_512(&open512.0).unwrap(), Some(1));
    assert_eq!(decode_quest_dlg_open_512(&[0x5a; 4]).unwrap(), None);

    let mut dm759 = Writer::default();
    dm759.u16(1).unwrap();
    dm759.u8(0).unwrap();
    assert_eq!(decode_daily_mission_759(&dm759.0).unwrap(), (1, 0));

    assert!(!encode_quest_update_274(0, &[entry]).unwrap().is_empty());
    assert!(!encode_quest_single_276(0, &entry).unwrap().is_empty());
    assert!(
        !encode_quest_reward_674(
            b"Quest Complete!",
            &[101, 2500, 151350, 1, 0, 0, 0, 0, 0, 0, 0, 0],
        )
        .unwrap()
        .is_empty()
    );

    let mut req46 = Writer::default();
    req46.u8(0).unwrap();
    req46.u32(102).unwrap();
    assert_eq!(
        QuestClientRequest::decode(46, &req46.0).unwrap(),
        QuestClientRequest::Accept46 {
            user_idx: 0,
            quest_id: 102,
        }
    );
    let mut req764 = Writer::default();
    req764.u8(0).unwrap();
    req764.u32(101).unwrap();
    req764.u32(2).unwrap();
    assert_eq!(
        QuestClientRequest::decode(764, &req764.0).unwrap(),
        QuestClientRequest::SelectClaim764 {
            user_idx: 0,
            quest_id: 101,
            reward_choice: 2,
        }
    );
}

#[test]
fn attendance_capass_tlshop_magic_market_and_magic_book_roundtrip() {
    let att_req = AttendanceRequest549::decode(&[0x5b, 0x5a, 0x5a]).expect("549 poll");
    assert_eq!(
        att_req,
        AttendanceRequest549 {
            action: 1,
            tab: 0,
            day_or_flag: 0,
        }
    );
    assert_eq!(att_req.encode().unwrap(), vec![0x5b, 0x5a, 0x5a]);
    let days = [AttendanceDayEntry {
        day_no: 1,
        reward_sys_id: 151350,
        label: b"Day 1".to_vec(),
        qty: 10,
        state: 1,
        extra_b: 1000,
        desc: b"Thuong ngay 1".to_vec(),
        extra_c: 0,
    }];
    assert!(
        !encode_attendance_712(0, false, 0, &days)
            .unwrap()
            .is_empty()
    );
    assert!(!encode_attendance_gauge_713(1, 7).unwrap().is_empty());

    let cts = encode_ctimestamp_16(2027, 12, 31, 23);
    assert_eq!(u16::from_le_bytes([cts[4], cts[5]]), 31);
    assert_eq!(u16::from_le_bytes([cts[6], cts[7]]), 23);
    let ts = encode_systemtime_16(2027, 12, 31, 23);
    assert_eq!(u16::from_le_bytes([ts[4], ts[5]]), 0);
    assert_eq!(u16::from_le_bytes([ts[6], ts[7]]), 31);
    let cap1 = encode_capass_season_661_tag1(1, 10, cts, cts).unwrap();
    let cap1_dec = SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &cap1).unwrap();
    assert_eq!(cap1_dec.tag, 1);
    assert!(
        !decode_smart_stream_18(&cap1_dec.payload, 4096)
            .unwrap()
            .is_empty()
    );
    assert!(!encode_capass_open_661_tag0(0, 0).unwrap().is_empty());
    let cap4 = encode_capass_point_store_661_tag4(&[CaPassPointTierEntry {
        point_item_sn: 1,
        req_points: 100,
        track: b"Basic".to_vec(),
        reward_sys_item_id: 700_201,
        reward_qty: 50,
        reward_period_days: 0,
        desc: b"Pass Coin x50".to_vec(),
    }])
    .unwrap();
    let cap4_dec = SeasonalBuffer::decode(SeasonalBufferRoute::CAPassReply, &cap4).unwrap();
    assert_eq!(cap4_dec.tag, 4);
    let cap4_inner = decode_smart_stream_18(&cap4_dec.payload, 4096).unwrap();
    assert_eq!(cap4_inner[0], 1);
    assert_eq!(cap4_inner.len(), 1 + 4 + 4 + (4 + 5) + 4 + 4 + 4 + (4 + 13));
    assert!(
        !encode_capass_store_menu_661_tag2(&[CaPassStoreMenuEntry {
            menu_id: 1,
            menu_name: b"LANBoom".to_vec(),
            sort_order: 1,
            start_ts: cts,
            end_ts: cts,
        }])
        .unwrap()
        .is_empty()
    );
    assert!(
        !encode_capass_store_items_661_tag3(&[CaPassStoreItemEntry {
            shop_uid: 1001,
            menu_name: b"LANBoom".to_vec(),
            reward_sys_item_id: 150_443,
            reward_qty: 5,
            reward_period_days: 0,
            limit_type: 3,
            limit_count: 5,
            coin_sys_item_id: 700_201,
            coin_price: 50,
            req_pass_points: 0,
            desc1: b"Hammer".to_vec(),
            desc2: b"Egg hammer".to_vec(),
        }])
        .unwrap()
        .is_empty()
    );
    assert!(
        !encode_capass_store_restrictions_661_tag5(0, &[(1001, 1, cts)])
            .unwrap()
            .is_empty()
    );
    assert!(
        !encode_capass_point_history_661_tag6(0, &[(b"Basic", 1, cts)])
            .unwrap()
            .is_empty()
    );
    assert!(
        !encode_capass_user_state_661_tag7(250, true)
            .unwrap()
            .is_empty()
    );
    assert!(
        !encode_capass_store_buy_result_661_tag8(
            0, 0, 150_443, 5, 0, b"Hammer", 700_201, 50, 1001, cts,
        )
        .unwrap()
        .is_empty()
    );
    assert!(
        !encode_capass_point_claim_result_661_tag9(0, 0, 700_201, 50, 0, 1, b"Pass Coin x50")
            .unwrap()
            .is_empty()
    );

    let tl0 = encode_tlshop_open_612_tag0(0, 0, 1, ts, 3).unwrap();
    let tl0_dec = TlShopFrame::decode(&tl0).unwrap();
    assert_eq!(tl0_dec.tag, 0);
    assert_eq!(tl0_dec.inner.len(), 30);
    let dtt = encode_dropthetem_open_613_tag0(cts).unwrap();
    let dtt_dec = TlShopFrame::decode(&dtt).unwrap();
    assert_eq!(dtt_dec.tag, 0);
    assert_eq!(dtt_dec.inner.len(), 62);

    let mm_req = SeasonalBuffer {
        tag: 2,
        payload: encode_smart_stream_18_raw(&[1, 2]).unwrap(),
    }
    .encode(SeasonalBufferRoute::MagicMarketRequest)
    .unwrap();
    assert_eq!(
        decode_magic_market_request_667(&mm_req).unwrap(),
        (2, vec![1, 2])
    );
    assert!(
        !encode_magic_market_open_672_tag0(0, 0, 0)
            .unwrap()
            .is_empty()
    );
    assert!(!encode_magic_book_open_450().unwrap().is_empty());
    assert!(
        !encode_global_ui_buttons_719(&[(0, 4, true), (1, 7, true), (1, 8, true), (2, 11, true)])
            .unwrap()
            .is_empty()
    );
}

#[test]
fn gachapon_and_basket_codecs_round_trip_and_match_kr00967_layout() {
    let req569 = BasketListRequest569 { basket_type: 0 };
    assert_eq!(
        BasketListRequest569::decode(&req569.encode().unwrap()).unwrap(),
        req569
    );

    let req568 = BasketWhackRequest568 {
        slot_mode: 0,
        field_a: 1,
        hammer_sys_item_id: 150443,
        egg_id: 1001,
        whack_count: 1,
        selected_idx: 0,
        flag1: 1,
        flag2: 0,
    };
    assert_eq!(
        BasketWhackRequest568::decode(&req568.encode().unwrap()).unwrap(),
        req568
    );

    let req572 = BasketThrowAwayRequest572 {
        egg_id: 1001,
        slot_mode: 0,
    };
    assert_eq!(
        BasketThrowAwayRequest572::decode(&req572.encode().unwrap()).unwrap(),
        req572
    );

    let req562 = BingBingSpinRequest562 {
        card_mode: 1,
        coupon_sn: 42,
        count: 5,
    };
    assert_eq!(
        BingBingSpinRequest562::decode(&req562.encode().unwrap()).unwrap(),
        req562
    );

    let req563 = BigLuckBoxOpenRequest563 {
        box_type: 0,
        item_sn: 77,
    };
    assert_eq!(
        BigLuckBoxOpenRequest563::decode(&req563.encode().unwrap()).unwrap(),
        req563
    );

    let list292 = encode_basket_list_292(&[BasketEggEntry292 {
        egg_id: 1001,
        hammer_sys_item_id: 150443,
        egg_group_or_cost: 1,
        label: b"Alsong Egg".to_vec(),
        egg_color: 2,
    }])
    .unwrap();
    assert!(list292.len() > 10);

    let disp293 = encode_basket_display_293(&[(50001, 5), (151350, 10)]).unwrap();
    assert_eq!(disp293.len(), 4 + 2 * 8);

    let err290 = encode_gachapon_result_290_err(1, 0, 3, Some(2)).unwrap();
    assert_eq!(err290.len(), 1 + 4 + 4 + 1 + 1);
    let mut r_err = Reader::new(&err290).unwrap();
    assert_eq!(r_err.u8().unwrap(), 0);
    assert_eq!(r_err.u32().unwrap(), 1);
    assert_eq!(r_err.u32().unwrap(), 0);
    assert_eq!(r_err.u8().unwrap(), 3);
    assert_eq!(r_err.u8().unwrap(), 2);
    r_err.finish().unwrap();

    let ok290 = encode_gachapon_result_290_ok(&GachaponSuccess290 {
        slot_or_kind: 0,
        consumed_item_sn: 150443,
        consumed_qty: 1,
        bonus_coupon_add: 0,
        timestamp_bits: 0,
        result_flag: 0,
        param_a: 0,
        is_offline_prize: 0,
        is_multi_mode: 0,
        is_alt_mode: 0,
        param_b: 0,
        rewards: vec![GachaponRewardItem290 {
            item_sn: 50001,
            sys_item_id: 50001,
            term_or_expire: 0,
            qty: 5,
            extra_flag: 0,
            prize_label: b"Needle x5".to_vec(),
            is_rare_announce: 0,
            bag_inserts: vec![(50001, 0, 5)],
        }],
        extra_display: Vec::new(),
    })
    .unwrap();
    let mut r_ok = Reader::new(&ok290).unwrap();
    assert_eq!(r_ok.u8().unwrap(), 1);
    assert_eq!(r_ok.u8().unwrap(), 0);
    assert_eq!(r_ok.u32().unwrap(), 150443);
    assert_eq!(r_ok.u32().unwrap(), 1);
    assert!(ok290.len() > 40);
}

#[test]
fn dropthetem_595_and_613_codecs_round_trip() {
    let cases = [
        DropTheTemRequest595::Open { player_idx: 0 },
        DropTheTemRequest595::Close { player_idx: 0 },
        DropTheTemRequest595::Spin {
            player_idx: 0,
            board_kind: 1,
        },
        DropTheTemRequest595::Refresh {
            player_idx: 0,
            board_kind: 0,
        },
        DropTheTemRequest595::ClaimPointReward {
            player_idx: 0,
            reward_kind: 1,
            reward_idx: 2,
        },
        DropTheTemRequest595::Ack {
            player_idx: 0,
            err: 0,
        },
        DropTheTemRequest595::ToggleLock {
            player_idx: 0,
            board_kind: 0,
            slot_idx: 5,
        },
        DropTheTemRequest595::PcRoomRefresh {
            player_idx: 0,
            board_kind: 1,
        },
        DropTheTemRequest595::OpenSeasonShop { player_idx: 0 },
        DropTheTemRequest595::BuySeasonShopNormal {
            player_idx: 0,
            shop_item_uid: 101,
        },
        DropTheTemRequest595::BuySeasonShopSpecial {
            player_idx: 0,
            shop_item_uid: 202,
        },
    ];
    for c in &cases {
        let wire = c.encode().unwrap();
        assert_eq!(&DropTheTemRequest595::decode(&wire).unwrap(), c);
    }

    let ts = encode_ctimestamp_16(2027, 12, 31, 23);
    let slot = DttSlotWire {
        slot_uid: 1,
        is_s_item: 1,
        sys_item_id: 150_443,
        count: 3,
        period_days: 0,
        label: b"Hammer".to_vec(),
    };
    let board = DttBoardWire {
        board_kind: 0,
        pcroom_refresh_left: 3,
        next_refresh_ts: ts,
        slots: std::array::from_fn(|_| slot.clone()),
    };
    let b1 = encode_dropthetem_boards_613(
        0,
        0,
        20,
        [1, 0, 0, 0],
        std::slice::from_ref(&board),
        Some(30),
    )
    .unwrap();
    assert_eq!(TlShopFrame::decode(&b1).unwrap().tag, 1);
    let b2 =
        encode_dropthetem_boards_613(0, 0, 20, [1, 0, 0, 0], &[board.clone(), board], Some(30))
            .unwrap();
    assert_eq!(TlShopFrame::decode(&b2).unwrap().tag, 2);

    let rew = DttPointRewardWire {
        reward_uid: 10,
        reward_kind: 1,
        required_point: 10,
        sys_item_id: 50_001,
        count: 15,
        period_days: 0,
        name: b"Needle".to_vec(),
        desc: b"10P".to_vec(),
        extra: 0,
    };
    let r3 =
        encode_dropthetem_point_rewards_613_tag3(&std::array::from_fn(|_| rew.clone())).unwrap();
    assert_eq!(TlShopFrame::decode(&r3).unwrap().tag, 3);
    let r4 = encode_dropthetem_claim_flags_613_tag4(0, [1, 0, 0, 0]).unwrap();
    assert_eq!(TlShopFrame::decode(&r4).unwrap().inner.len(), 17);
    let r5 = encode_dropthetem_spin_result_613_tag5(&DttSpinResult613 {
        player_idx: 0,
        err_code: 0,
        win_slot_idx: 3,
        new_cd_count: 4,
        unlocked_slot_on_win: false,
        item_uid: 9001,
        is_s_item: 0,
        sys_item_id: 50_001,
        count: 10,
        period_days: 0,
        name: b"Needle".to_vec(),
        has_lock_update: false,
        new_lock_extra_cd: 0,
        board_kind: 0,
        unlocked_slot_idx: 0,
    })
    .unwrap();
    assert_eq!(TlShopFrame::decode(&r5).unwrap().tag, 5);
    let r6 = encode_dropthetem_refresh_result_613_tag6(0, 0, 3).unwrap();
    assert_eq!(TlShopFrame::decode(&r6).unwrap().inner.len(), 6);
    let r7 = encode_dropthetem_point_reward_result_613_tag7(
        0, 0, 0, 9002, 50_001, 15, 0, b"Needle", b"10P",
    )
    .unwrap();
    assert_eq!(TlShopFrame::decode(&r7).unwrap().tag, 7);
    let r9 = encode_dropthetem_lock_result_613_tag9(0, true, 0, 2, 1, 1).unwrap();
    assert_eq!(TlShopFrame::decode(&r9).unwrap().inner.len(), 9);
    let r12 = encode_dropthetem_season_shop_613_tag12(
        0,
        50,
        &[DttSeasonShopItemWire {
            shop_uid: 101,
            sys_item_id: 150_443,
            count: 5,
            period_days: 0,
            name: b"Hammer".to_vec(),
            desc: b"Season".to_vec(),
            price_season_point: 20,
            stock_limit: 1,
            is_special: 0,
            extra_desc: Vec::new(),
            is_owned: 0,
            category: 0,
            sort_order: 1,
        }],
    )
    .unwrap();
    assert_eq!(TlShopFrame::decode(&r12).unwrap().tag, 12);
    let r13 = encode_dropthetem_season_shop_buy_613_tag13(
        0, 0, 30, 9003, 150_443, 5, 0, b"Hammer", b"Season",
    )
    .unwrap();
    assert_eq!(TlShopFrame::decode(&r13).unwrap().tag, 13);
}

#[test]
fn f6_06_bigluckbox_and_selection_box_wire_roundtrip() {
    let open575 = BigLuckBoxOpenDlgRequest575 { player_idx: 0 }
        .encode()
        .unwrap();
    assert_eq!(
        BigLuckBoxOpenDlgRequest575::decode(&open575).unwrap(),
        BigLuckBoxOpenDlgRequest575 { player_idx: 0 }
    );
    let open295 = encode_open_bigluckbox_295(0, 150_732).unwrap();
    let mut r295 = Reader::new(&open295).unwrap();
    assert_eq!(r295.u8().unwrap(), 0);
    assert_eq!(r295.u32().unwrap(), 150_732);
    r295.finish().unwrap();

    let list682 = encode_bigluckbox_list_682(&[150_732, 152_052, 152_053]).unwrap();
    let mut r682 = Reader::new(&list682).unwrap();
    assert_eq!(r682.u8().unwrap(), 3);
    assert_eq!(r682.u32().unwrap(), 150_732);
    assert_eq!(r682.u32().unwrap(), 152_052);
    assert_eq!(r682.u32().unwrap(), 152_053);
    r682.finish().unwrap();

    let sel774 = SelectionBoxOpenRequest774 {
        player_idx: 0,
        box_sys_item_id: 700_100,
    }
    .encode()
    .unwrap();
    assert_eq!(
        SelectionBoxOpenRequest774::decode(&sel774).unwrap(),
        SelectionBoxOpenRequest774 {
            player_idx: 0,
            box_sys_item_id: 700_100,
        }
    );

    let sel744 = encode_selection_box_open_744(
        0,
        700_100,
        &[SelectionBoxOption744 {
            sys_item_id: 150_443,
            qty: 5,
            period_days: 0,
            desc: b"Hammer x5".to_vec(),
            expire_year: 2027,
            expire_month: 12,
            expire_day: 31,
        }],
    )
    .unwrap();
    let mut r744 = Reader::new(&sel744).unwrap();
    assert_eq!(r744.u8().unwrap(), 0);
    assert_eq!(r744.u32().unwrap(), 700_100);
    assert_eq!(r744.u32().unwrap(), 1);
    let stream = r744.blob().unwrap();
    r744.finish().unwrap();
    assert_eq!(stream[0], 0x18);

    let sel773 = SelectionBoxChooseRequest773 {
        player_idx: 0,
        box_sys_item_id: 700_100,
        selected_idx: 2,
    }
    .encode()
    .unwrap();
    assert_eq!(
        SelectionBoxChooseRequest773::decode(&sel773).unwrap(),
        SelectionBoxChooseRequest773 {
            player_idx: 0,
            box_sys_item_id: 700_100,
            selected_idx: 2,
        }
    );

    let ok745 = encode_selection_box_result_745_ok(150_443).unwrap();
    let mut rok = Reader::new(&ok745).unwrap();
    assert_eq!(rok.u8().unwrap(), 1);
    assert_eq!(rok.u32().unwrap(), 150_443);
    rok.finish().unwrap();

    let err745 = encode_selection_box_result_745_err(5).unwrap();
    let mut rerr = Reader::new(&err745).unwrap();
    assert_eq!(rerr.u8().unwrap(), 0);
    assert_eq!(rerr.u8().unwrap(), 5);
    rerr.finish().unwrap();
}

#[test]
fn f6_07_marble_coin_wire_roundtrip() {
    let o586 = MarbleCoinOpenRequest586 { player_idx: 0 }.encode().unwrap();
    assert_eq!(
        MarbleCoinOpenRequest586::decode(&o586).unwrap(),
        MarbleCoinOpenRequest586 { player_idx: 0 }
    );
    let r328 = encode_marble_coin_open_328(0, 150_565, 0).unwrap();
    let mut rr = Reader::new(&r328).unwrap();
    assert_eq!(rr.u8().unwrap(), 0);
    assert_eq!(rr.u32().unwrap(), 150_565);
    assert_eq!(rr.u8().unwrap(), 0);
    rr.finish().unwrap();

    let l587 = MarbleCoinListRequest587 { player_idx: 0 }.encode().unwrap();
    assert_eq!(
        MarbleCoinListRequest587::decode(&l587).unwrap(),
        MarbleCoinListRequest587 { player_idx: 0 }
    );
    let r329 = encode_marble_coin_list_329(true, &[(150_565, 5), (150_583, 2)]).unwrap();
    let mut rl = Reader::new(&r329).unwrap();
    assert_eq!(rl.u8().unwrap(), 1);
    assert_eq!(rl.u32().unwrap(), 2);
    assert_eq!(rl.u32().unwrap(), 150_565);
    assert_eq!(rl.u32().unwrap(), 5);
    assert_eq!(rl.u32().unwrap(), 150_583);
    assert_eq!(rl.u32().unwrap(), 2);
    rl.finish().unwrap();

    let c588 = MarbleCoinCrackRequest588 {
        player_idx: 0,
        jar_slot_idx: 4,
        use_count: 1,
        is_bonus: 0,
        is_blood: 0,
        coin_sys_item_id: 150_565,
    }
    .encode()
    .unwrap();
    assert_eq!(
        MarbleCoinCrackRequest588::decode(&c588).unwrap(),
        MarbleCoinCrackRequest588 {
            player_idx: 0,
            jar_slot_idx: 4,
            use_count: 1,
            is_bonus: 0,
            is_blood: 0,
            coin_sys_item_id: 150_565,
        }
    );

    let r330 = encode_marble_coin_preview_330(&[MarbleCoinPreviewSlot330 {
        slot_idx: 0,
        group_id: 0,
        reward_sys_item_id: 50_001,
        qty: 10,
        period_days: 0,
        extra: 0,
    }])
    .unwrap();
    let mut rp = Reader::new(&r330).unwrap();
    assert_eq!(rp.u32().unwrap(), 1);
    assert_eq!(rp.u32().unwrap(), 0);
    assert_eq!(rp.u32().unwrap(), 0);
    assert_eq!(rp.u32().unwrap(), 50_001);
    assert_eq!(rp.u32().unwrap(), 10);
    assert_eq!(rp.u32().unwrap(), 0);
    assert_eq!(rp.u32().unwrap(), 0);
    rp.finish().unwrap();

    let r331 = encode_marble_coin_state_331(true, 0, 150_565, false, false, 10).unwrap();
    let mut rs = Reader::new(&r331).unwrap();
    assert_eq!(rs.u8().unwrap(), 1);
    assert_eq!(rs.u8().unwrap(), 0);
    assert_eq!(rs.u32().unwrap(), 150_565);
    assert_eq!(rs.u8().unwrap(), 0);
    assert_eq!(rs.u8().unwrap(), 0);
    assert_eq!(rs.u32().unwrap(), 10);
    rs.finish().unwrap();

    let r332 = encode_marble_coin_blood_332(0).unwrap();
    let mut rb = Reader::new(&r332).unwrap();
    assert_eq!(rb.u8().unwrap(), 0);
    rb.finish().unwrap();
}

#[test]
fn f6_08_timestop_wire_roundtrip() {
    let req = TimeStopRequest722 {
        player_idx: 0,
        timestop_sys_item_id: 77_173,
        target_sys_item_id: 20_001,
    };
    let bytes = req.encode().unwrap();
    assert_eq!(TimeStopRequest722::decode(&bytes).unwrap(), req);

    let ok317 = encode_timestop_result_317_ok(0, 77_173, 20_001, 2100, 1, 1, 2_400_000).unwrap();
    let mut rok = Reader::new(&ok317).unwrap();
    assert_eq!(rok.u8().unwrap(), 1);
    assert_eq!(rok.u8().unwrap(), 0);
    assert_eq!(rok.u32().unwrap(), 77_173);
    assert_eq!(rok.u32().unwrap(), 20_001);
    assert_eq!(rok.u16().unwrap(), 2100);
    assert_eq!(rok.u16().unwrap(), 1);
    assert_eq!(rok.u16().unwrap(), 0);
    assert_eq!(rok.u16().unwrap(), 1);
    assert_eq!(rok.u16().unwrap(), 0);
    assert_eq!(rok.u16().unwrap(), 0);
    assert_eq!(rok.u16().unwrap(), 0);
    assert_eq!(rok.u16().unwrap(), 0);
    assert_eq!(rok.u32().unwrap(), 2_400_000);
    rok.finish().unwrap();

    let err317 = encode_timestop_result_317_err(0, 77_173, 20_001).unwrap();
    let mut rerr = Reader::new(&err317).unwrap();
    assert_eq!(rerr.u8().unwrap(), 0);
    assert_eq!(rerr.u8().unwrap(), 0);
    assert_eq!(rerr.u32().unwrap(), 77_173);
    assert_eq!(rerr.u32().unwrap(), 20_001);
    rerr.finish().unwrap();
}

#[test]
fn f6_10_exchange_and_magic_book_wire_roundtrip() {
    let reg = MagicBookRegisterRequest609 {
        player_idx: 0,
        book_uid: 42,
        price_cash: 500,
    };
    assert_eq!(
        MagicBookRegisterRequest609::decode(&reg.encode().unwrap()).unwrap(),
        reg
    );

    let buy = MagicBookBuyRequest610 {
        mat1_item_id: 151_911,
        mat2_item_id: 151_912,
        result_item_id: 150_443,
        listing_uid: 7,
    };
    assert_eq!(
        MagicBookBuyRequest610::decode(&buy.encode().unwrap()).unwrap(),
        buy
    );

    let book = MagicBookItemWire {
        key: MagicBookKeyWire {
            mat1_item_id: 151_911,
            mat2_item_id: 151_912,
            result_item_id: 150_443,
            extra: 0,
        },
        uid: 42,
        tradable: 1,
        qty_or_level: 1,
        filetime: [0; 8],
    };
    assert!(
        !encode_magic_book_bag_410(0, std::slice::from_ref(&book))
            .unwrap()
            .is_empty()
    );
    assert!(
        !encode_magic_book_prices_411(&[100, 200, 500, 1000, 2000])
            .unwrap()
            .is_empty()
    );
    assert!(
        !encode_magic_book_categories_412(&[(150_443, 1)])
            .unwrap()
            .is_empty()
    );
    assert!(
        !encode_magic_book_allowed_items_413(&[150_443, 150_457])
            .unwrap()
            .is_empty()
    );
    assert!(!encode_magic_book_enter_449(1, b"").unwrap().is_empty());
    assert!(
        !encode_magic_book_register_ack_452(0, 1, 1, 42)
            .unwrap()
            .is_empty()
    );
    assert!(
        !encode_magic_book_buy_result_453(1, 0, Some(&book))
            .unwrap()
            .is_empty()
    );
    assert!(
        !encode_magic_book_buy_result_453(1, 3, None)
            .unwrap()
            .is_empty()
    );

    let offer = ExchangeOfferWire {
        lucci: 12_000,
        items: vec![ExchangeOfferItemWire {
            sys_item_id: 150_443,
            expire_systemtime: [1; 16],
            qty: 2,
        }],
    };
    let lock = ExchangeAction111::LockOffer(offer.clone());
    assert_eq!(
        ExchangeAction111::decode(&lock.encode().unwrap()).unwrap(),
        lock
    );
    assert_eq!(
        ExchangeAction111::decode(&ExchangeAction111::Unlock.encode().unwrap()).unwrap(),
        ExchangeAction111::Unlock
    );
    assert_eq!(
        ExchangeAction111::decode(&ExchangeAction111::Execute.encode().unwrap()).unwrap(),
        ExchangeAction111::Execute
    );
    assert!(
        !encode_exchange_state_143(2, &ExchangeEvent144::Joined)
            .unwrap()
            .is_empty()
    );
    assert!(
        !encode_exchange_event_144(&ExchangeEvent144::TradeComplete(
            offer.clone(),
            ExchangeOfferWire::default()
        ))
        .unwrap()
        .is_empty()
    );
    assert!(!encode_exchange_offer_145(0, &offer).unwrap().is_empty());
    assert!(!encode_exchange_ssn_147(1).unwrap().is_empty());

    // Exchange C->S 81 rewrite round-trip into standard create81 (`room_type = 0` = Exchange Stage 16)!
    let mut ex81 = Writer::default();
    ex81.u8(0).unwrap();
    ex81.string(b"TradeRoom").unwrap();
    ex81.u32(0).unwrap();
    ex81.u32(0).unwrap();
    ex81.string(b"").unwrap();
    ex81.u8(0).unwrap();
    let (rewritten, is_ex) = rewrite_exchange_create81(&ex81.0).unwrap().unwrap();
    assert!(is_ex);
    let parsed = crate::kr00967::create81(&rewritten).unwrap();
    assert_eq!(parsed.title, b"TradeRoom");
    assert_eq!(
        parsed.team_selector,
        crate::kr00967::RoomTeamSelector::Manner
    );
}

#[test]
fn f6_11_lucky_card_camarble_and_bingo_wire_roundtrip() {
    let cards = [
        LuckyCardOfferWire {
            reward_type: 1,
            item_sys_id: 1,
            qty_or_amount: 1500,
            period_or_extra: 0,
        },
        LuckyCardOfferWire {
            reward_type: 2,
            item_sys_id: 50_001,
            qty_or_amount: 5,
            period_or_extra: 0,
        },
        LuckyCardOfferWire {
            reward_type: 2,
            item_sys_id: 150_443,
            qty_or_amount: 2,
            period_or_extra: 0,
        },
    ];
    let body584 = encode_lucky_card_offer_584(0, &cards).unwrap();
    let mut r584 = Reader::new(&body584).unwrap();
    assert_eq!(r584.u8().unwrap(), 0);
    assert_eq!(r584.u8().unwrap(), 3);
    assert_eq!(r584.u16().unwrap(), 1);
    assert_eq!(r584.u32().unwrap(), 1);
    assert_eq!(r584.u32().unwrap(), 1500);
    assert_eq!(r584.u32().unwrap(), 0);

    let pick216 = LuckyCardPickRequest216 {
        player_idx: 0,
        card_idx: 2,
    };
    assert_eq!(
        LuckyCardPickRequest216::decode(&pick216.encode().unwrap()).unwrap(),
        pick216
    );

    let cm733 = CaMarbleRequest733 {
        board_id: 0,
        action: 0,
        player_idx: 0,
    };
    assert_eq!(
        CaMarbleRequest733::decode(&cm733.encode().unwrap()).unwrap(),
        cm733
    );

    let bingo32 =
        encode_bingo_reward_popup_32(7, b"Bingo #7", b"Nhan 1,000 Vang!", [50_001, 150_443, 0])
            .unwrap();
    let mut r32 = Reader::new(&bingo32).unwrap();
    assert_eq!(r32.u8().unwrap(), 16);
    assert_eq!(r32.u32().unwrap(), 7);
    assert_eq!(r32.string().unwrap(), b"Bingo #7");
    assert_eq!(r32.string().unwrap(), b"Nhan 1,000 Vang!");
    assert_eq!(r32.u32().unwrap(), 50_001);
    assert_eq!(r32.u32().unwrap(), 150_443);
    assert_eq!(r32.u32().unwrap(), 0);
    r32.finish().unwrap();
}
