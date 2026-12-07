use kr_service::{
    accounts::Player,
    choco_chat::{F5PlazaLimits, F5PlazaZone, F5SocialPolicy},
    f5_choco_router::{PlazaConfig, PlazaHub, PlazaProjection},
};
use kr_wire::kr00967::f5_choco_commands::{GuildChatObject, GuildChatObjectDirection};
use kr_wire::kr00967::{
    PlazaActor, PlazaActors, PlazaMap, PlazaMove, PlazaMovements, PlazaStage, SlotAccessoryPacket,
};
use std::{collections::BTreeMap, num::NonZeroU16};

fn policy() -> F5SocialPolicy {
    let mut zones = BTreeMap::new();
    zones.insert(
        F5PlazaZone::Square,
        F5PlazaLimits {
            max_occupants: NonZeroU16::new(4).unwrap(),
            seats: 0,
        },
    );
    F5SocialPolicy {
        plaza_zones: zones,
        guild_chat: true,
        couple: true,
        ..Default::default()
    }
}

fn player(id: i64, wire_id: u32, name: &str) -> Player {
    Player {
        account_id: id,
        player_id: id,
        wire_id,
        display_name: name.into(),
        profile_version: 1,
    }
}

fn projection() -> PlazaProjection {
    PlazaProjection {
        profile: kr_wire::kr00967::PlazaBlob::from_inner(&[0]).unwrap(),
        character: 1,
        character_variant: 0,
        x: 40,
        y: 80,
        lookup_key: 99,
        local_key: 7,
        accessories: SlotAccessoryPacket::default(),
        pet: None,
        pet_gate: false,
        pet_extra_gate: false,
    }
}

#[test]
fn plaza_allocates_distinct_slots_and_relays_active_snapshot() {
    let config = PlazaConfig {
        endpoint: kr_wire::kr00967::PlazaEndpoint {
            selector: 1,
            aux: 0,
            ip_u32: 1,
            port_u16: 2,
        },
        map: PlazaMap {
            map: "Village00".into(),
            theme: "Default".into(),
            aux: 0,
        },
    };
    let mut hub = PlazaHub::new(config, &policy()).unwrap();
    let a = player(1, 101, "Alice");
    let b = player(2, 102, "Bob");
    let enter = kr_wire::kr00967::PlazaEnter.encode().unwrap();
    hub.enter(&a, projection(), &enter).unwrap();
    let enter_b = hub.enter(&b, projection(), &enter).unwrap();
    assert_eq!(enter_b.opcode, 535);
    let rows = PlazaActors(vec![PlazaActor {
        square_slot: 1,
        player_id: 1,
        profile: kr_wire::kr00967::PlazaBlob::from_inner(&[0]).unwrap(),
        character: 1,
        character_variant: 0,
        x: 1,
        y: 1,
        actor_state: 0,
        accessories: SlotAccessoryPacket::default(),
        extra: kr_wire::kr00967::PlazaBlob::from_inner(&[0]).unwrap(),
        lookup_key: 0,
        extensions: Vec::new(),
    }]);
    assert_eq!(PlazaActors::decode(&rows.encode().unwrap()).unwrap(), rows);
}

#[test]
fn guild_object_mode_keeps_subtype_in_header_direction() {
    let object = GuildChatObject::from_text("hello", 42).unwrap();
    let body = object.encode().unwrap();
    let decoded =
        GuildChatObject::decode(GuildChatObjectDirection::FromClient, 763, 200, 5, &body).unwrap();
    assert_eq!(decoded, object);
    assert!(
        GuildChatObject::decode(GuildChatObjectDirection::FromClient, 763, 200, 4, &body).is_err()
    );
}

#[test]
fn movement_bodies_preserve_signed_raw_entries() {
    let movements = PlazaMovements(vec![kr_wire::kr00967::PlazaMovement {
        slot: -1,
        action: 2,
        x: -3,
        y: 4,
    }]);
    assert_eq!(
        PlazaMovements::decode(&movements.encode().unwrap()).unwrap(),
        movements
    );
    assert_eq!(
        PlazaStage::decode(&PlazaStage::Square.encode().unwrap()).unwrap(),
        PlazaStage::Square
    );
    let _ = PlazaMove {
        slot: 1,
        action: 2,
        x: 3,
        y: 4,
    };
}

mod wave2b_suite {
    use super::*;
    use kr_service::{
        accounts::{Admin, ChatMuteReason, ItemGrant, Store},
        choco_chat::{ChocoChatPresence, F5MegaphonePolicy},
        f5_choco_bridge::F5ChocoBridge,
        f5_choco_router::C4Route,
        platform::provision_private_dir,
    };
    use kr_wire::kr00967 as w;
    use kr_wire::kr00967::f5_choco_commands::{
        MegaphoneBanner74, ShoutObjectCommand, SpeakerClassic76,
    };
    use kr_wire::kr00967::inventory::Inventory316;
    use std::{
        fs,
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering},
        },
    };

    const NOW: i64 = 1_735_689_600;
    const ADMIN: Admin<'static> = Admin {
        actor: "wave2b-test",
        reason: "wave2b social plaza verification",
    };

    static HASH_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

    struct ScratchDir(PathBuf);
    impl ScratchDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(1);
            let dir = std::env::temp_dir().join(format!(
                "kr-wave2b-c4-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            provision_private_dir(&dir).unwrap();
            Self(dir)
        }
    }
    impl Drop for ScratchDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn full_policy() -> F5SocialPolicy {
        let mut zones = BTreeMap::new();
        zones.insert(
            F5PlazaZone::Square,
            F5PlazaLimits {
                max_occupants: NonZeroU16::new(8).unwrap(),
                seats: 0,
            },
        );
        F5SocialPolicy {
            whisper: true,
            guild_chat: true,
            megaphone: Some(F5MegaphonePolicy {
                global: true,
                channel: true,
                cooldown_seconds: 5,
                window_seconds: 60,
                quota: 4,
            }),
            note_inbox_cap: NonZeroU16::new(10),
            couple: true,
            plaza_zones: zones,
        }
    }

    fn named_projection(name: &[u8], x: u16, y: u16, local_key: u32) -> PlazaProjection {
        PlazaProjection {
            profile: w::PlazaBlob::from_user_simple_info(name, 5).unwrap(),
            character: 0,
            character_variant: 0,
            x,
            y,
            lookup_key: u64::from(local_key),
            local_key,
            accessories: SlotAccessoryPacket::default(),
            pet: None,
            pet_gate: true,
            pet_extra_gate: false,
        }
    }

    #[test]
    fn multizone_plaza_portals_isolate_zones_and_preserve_zone_across_shop() {
        let dir = ScratchDir::new();
        let mut store = Store::open(&dir.0.join("plaza.sqlite")).unwrap();
        store.begin_instance(&ADMIN, NOW).unwrap();
        let (alice, bob) = {
            let _guard = HASH_SERIAL.lock().unwrap();
            let alice = store
                .create_account(&ADMIN, "AliceLogin", "Alice01", b"pass-alice-123", NOW)
                .unwrap();
            let bob = store
                .create_account(&ADMIN, "BobLogin", "Bob02", b"pass-bob-12345", NOW)
                .unwrap();
            (alice, bob)
        };

        let config = PlazaConfig {
            endpoint: w::PlazaEndpoint {
                selector: 1,
                aux: 0,
                ip_u32: 0x7f00_0001,
                port_u16: 29001,
            },
            map: PlazaMap {
                map: "LobbySquare01".into(),
                theme: "Square".into(),
                aux: 0,
            },
        };
        let mut hub = PlazaHub::new(config, &full_policy()).unwrap();
        let enter = w::PlazaEnter.encode().unwrap();

        // Both enter LobbySquare01
        hub.enter(&alice, named_projection(b"Alice01", 960, 940, 11), &enter)
            .unwrap();
        hub.stage_ready(alice.player_id).unwrap();
        let load_a = hub
            .dispatch(&mut store, alice.player_id, 647, &[], NOW)
            .unwrap();
        assert_eq!(
            PlazaMap::decode(&load_a[0].body).unwrap().map,
            "LobbySquare01"
        );
        hub.dispatch(&mut store, alice.player_id, 648, &[], NOW)
            .unwrap();

        hub.enter(&bob, named_projection(b"Bob02", 1000, 940, 22), &enter)
            .unwrap();
        hub.stage_ready(bob.player_id).unwrap();
        hub.dispatch(&mut store, bob.player_id, 647, &[], NOW)
            .unwrap();
        let joined_b = hub
            .dispatch(&mut store, bob.player_id, 648, &[], NOW)
            .unwrap();
        assert!(
            joined_b
                .iter()
                .any(|d| d.recipient == alice.player_id && d.opcode == 498)
        );

        // 1. Alice walks onto orange CAFE arrow (940, 780 -> tile 23, 19) via C->S 653 -> LobbyCaffe01
        let cafe_pos = w::PlazaPosition {
            actor_action: 1,
            coords: 940 | (780 << 16),
        };
        let to_cafe = hub
            .dispatch(
                &mut store,
                alice.player_id,
                653,
                &cafe_pos.encode().unwrap(),
                NOW,
            )
            .unwrap();
        assert_eq!(hub.occupant_zone(alice.player_id), Some("LobbyCaffe01"));
        assert!(
            to_cafe
                .iter()
                .any(|d| d.recipient == bob.player_id && d.opcode == w::PlazaActorLeave::OPCODE)
        );
        let map_cafe = to_cafe
            .iter()
            .find(|d| d.recipient == alice.player_id && d.opcode == 495)
            .unwrap();
        assert_eq!(
            PlazaMap::decode(&map_cafe.body).unwrap(),
            PlazaMap {
                map: "LobbyCaffe01".into(),
                theme: "Square".into(),
                aux: 0,
            }
        );
        let actors_cafe = PlazaActors::decode(
            &to_cafe
                .iter()
                .find(|d| d.recipient == alice.player_id && d.opcode == 496)
                .unwrap()
                .body,
        )
        .unwrap();
        assert_eq!(actors_cafe.0.len(), 1);
        assert_eq!((actors_cafe.0[0].x, actors_cafe.0[0].y), (980, 1260));
        // Auto 648 in LobbyCaffe01 must NOT send 498 to Bob in LobbySquare01
        let cafe_loaded = hub
            .dispatch(&mut store, alice.player_id, 648, &[], NOW)
            .unwrap();
        assert!(cafe_loaded.is_empty());

        // Zone isolation: Alice walking & chatting in LobbyCaffe01 does NOT reach Bob in LobbySquare01
        let indoor_move = PlazaMove {
            slot: 1,
            action: 1,
            x: 980,
            y: 1100,
        };
        let move_deliveries = hub
            .dispatch(
                &mut store,
                alice.player_id,
                654,
                &indoor_move.encode().unwrap(),
                NOW,
            )
            .unwrap();
        assert!(move_deliveries.is_empty());
        let chat_deliveries = hub
            .dispatch(
                &mut store,
                alice.player_id,
                18,
                &w::PlazaChat("Ca phe ngon qua".into()).encode().unwrap(),
                NOW,
            )
            .unwrap();
        assert!(
            chat_deliveries
                .iter()
                .all(|d| d.recipient == alice.player_id)
        );

        // In-Plaza Shop round-trip preserves LobbyCaffe01
        hub.enter_shop(alice.player_id).unwrap();
        assert!(hub.is_staged(alice.player_id));
        let reload_cafe = hub
            .dispatch(&mut store, alice.player_id, 647, &[], NOW)
            .unwrap();
        assert_eq!(
            PlazaMap::decode(&reload_cafe[0].body).unwrap().map,
            "LobbyCaffe01"
        );
        hub.dispatch(&mut store, alice.player_id, 648, &[], NOW)
            .unwrap();

        // 2. Alice presses Spacebar (C->S 650) at Cafe exit mat (tile 24, 34) -> back to LobbySquare01
        let exit_action = w::PlazaAction {
            slot: 1,
            seq: 1,
            tile_x: 24,
            tile_y: 34,
            bomb_range: 1,
            bomb_skin: 0,
            flags: 0,
        };
        let back_sq1 = hub
            .dispatch(
                &mut store,
                alice.player_id,
                650,
                &exit_action.encode().unwrap(),
                NOW,
            )
            .unwrap();
        assert_eq!(hub.occupant_zone(alice.player_id), Some("LobbySquare01"));
        let actors_sq1 = PlazaActors::decode(
            &back_sq1
                .iter()
                .find(|d| d.recipient == alice.player_id && d.opcode == 496)
                .unwrap()
                .body,
        )
        .unwrap();
        assert_eq!(actors_sq1.0.len(), 2); // Alice + Bob both visible in LobbySquare01!
        let rejoin_sq1 = hub
            .dispatch(&mut store, alice.player_id, 648, &[], NOW)
            .unwrap();
        assert!(
            rejoin_sq1
                .iter()
                .any(|d| d.recipient == bob.player_id && d.opcode == 498)
        );

        // 3. Alice walks right (1780, 700) -> LobbySquare02 -> Pet Shop (460, 700) -> LobbyPet01 -> back
        for (coords, expected_zone, expected_spawn) in [
            (1780 | (700 << 16), "LobbySquare02", (140, 720)),
            (460 | (700 << 16), "LobbyPet01", (980, 1260)),
            (980 | (1400 << 16), "LobbySquare02", (460, 780)),
            (20 | (700 << 16), "LobbySquare01", (1700, 700)),
        ] {
            let pos = w::PlazaPosition {
                actor_action: 1,
                coords,
            };
            let packets = hub
                .dispatch(
                    &mut store,
                    alice.player_id,
                    653,
                    &pos.encode().unwrap(),
                    NOW,
                )
                .unwrap();
            assert_eq!(hub.occupant_zone(alice.player_id), Some(expected_zone));
            let map_pkt = PlazaMap::decode(
                &packets
                    .iter()
                    .find(|d| d.recipient == alice.player_id && d.opcode == 495)
                    .unwrap()
                    .body,
            )
            .unwrap();
            assert_eq!(map_pkt.map, expected_zone);
            let actors = PlazaActors::decode(
                &packets
                    .iter()
                    .find(|d| d.recipient == alice.player_id && d.opcode == 496)
                    .unwrap()
                    .body,
            )
            .unwrap();
            let me = actors.0.iter().find(|a| a.square_slot == 1).unwrap();
            assert_eq!((me.x, me.y), expected_spawn);
            hub.dispatch(&mut store, alice.player_id, 648, &[], NOW)
                .unwrap();
        }
    }

    #[test]
    fn couple_ring_sqlite_persistence_grade_byte_and_post_breakup_519() {
        let dir = ScratchDir::new();
        let db_path = dir.0.join("couple.sqlite");
        let mut store = Store::open(&db_path).unwrap();
        store.begin_instance(&ADMIN, NOW).unwrap();
        let (a, b, g_a, g_b) = {
            let _guard = HASH_SERIAL.lock().unwrap();
            let a = store
                .create_account(&ADMIN, "RomeoOne", "Romeo01", b"pass-romeo-123", NOW)
                .unwrap();
            let b = store
                .create_account(&ADMIN, "JulietTwo", "Juliet02", b"pass-juliet-12", NOW)
                .unwrap();
            let g_a = store
                .login("RomeoOne", b"pass-romeo-123", 600, NOW)
                .unwrap();
            let g_b = store
                .login("JulietTwo", b"pass-juliet-12", 600, NOW)
                .unwrap();
            (a, b, g_a, g_b)
        };

        let t_a = Arc::new(g_a.token);
        let t_b = Arc::new(g_b.token);

        // Grant Lucci-buyable Heart Couple Ring SKU (shop_key=3500003 -> sys_id=50001, ring_type=1)
        store
            .admin_grant_item(
                &ADMIN,
                a.player_id,
                "kr-item-3500003",
                ItemGrant::Permanent,
                1,
                "couple-ring-grant",
                NOW,
            )
            .unwrap();

        let mut bridge = F5ChocoBridge::new(full_policy(), true).unwrap();
        let s_a = bridge
            .register_session(
                &mut store,
                a.player_id,
                Arc::clone(&t_a),
                ChocoChatPresence::default(),
                NOW,
            )
            .unwrap();
        let s_b = bridge
            .register_session(
                &mut store,
                b.player_id,
                Arc::clone(&t_b),
                ChocoChatPresence::default(),
                NOW,
            )
            .unwrap();

        // Propose (551) using owned Couple Ring SKU without manual grant_couple_ring
        let propose = w::CouplePropose {
            local_index: 0,
            ring_key: 50_001,
            target: "Juliet02".into(),
            message: "Ket doi nha".into(),
            extra: None,
        };
        let prop_out = bridge
            .dispatch_couple(&mut store, s_a, 551, &propose.encode().unwrap(), NOW)
            .unwrap();
        assert_eq!(prop_out.len(), 1);
        assert_eq!(
            (prop_out[0].recipient, prop_out[0].opcode),
            (b.player_id, 280)
        );
        let decoded_280 = w::CoupleProposal::decode(&prop_out[0].body).unwrap();
        assert_eq!(decoded_280.ring_selector, 1);

        // Accept (553) -> consumes ring via 316, sends 281 with mandatory 5th field u8 ring_type=1
        let answer = w::CoupleAnswer {
            local_index: 0,
            accepted: true,
            extra: None,
        };
        let ans_out = bridge
            .dispatch_couple(&mut store, s_b, 553, &answer.encode().unwrap(), NOW + 1)
            .unwrap();
        let inv316 = ans_out
            .iter()
            .find(|d| d.recipient == a.player_id && d.opcode == 316)
            .expect("proposer Couple Ring consumed via 316");
        assert_eq!(Inventory316::decode(&inv316.body).unwrap().b, 50_001);
        for recipient in [a.player_id, b.player_id] {
            let pkt281 = ans_out
                .iter()
                .find(|d| d.recipient == recipient && d.opcode == 281)
                .unwrap();
            let res = w::CoupleResult::decode(&pkt281.body).unwrap();
            assert_eq!(res.result, w::CoupleResult::PAIRED);
            assert_eq!(res.grade, Some(1));
        }

        // Simulate full reconnect onto a brand-new F5ChocoBridge -> SQLite couple survives!
        drop(bridge);
        let mut bridge2 = F5ChocoBridge::new(full_policy(), true).unwrap();
        let s_a2 = bridge2
            .register_session(
                &mut store,
                a.player_id,
                t_a,
                ChocoChatPresence::default(),
                NOW + 2,
            )
            .unwrap();
        let _s_b2 = bridge2
            .register_session(
                &mut store,
                b.player_id,
                t_b,
                ChocoChatPresence::default(),
                NOW + 2,
            )
            .unwrap();

        let query537 = w::CoupleInfoQuery537 {
            local_index: 0,
            target: "Romeo01".into(),
        };
        let info_out = bridge2
            .dispatch_couple(&mut store, s_a2, 537, &query537.encode().unwrap(), NOW + 2)
            .unwrap();
        let status = w::CoupleStatus::decode(&info_out[0].body).unwrap();
        assert_eq!(status.0[0].partner, Some((1, "Juliet02".into())));

        // Memo (539), Upgrade Ring (556 -> 283), CoupleDays (670 -> 273 + 279 with ring_type=2)
        let memo = w::CoupleRingMemo539 {
            local_index: 0,
            memo: "Mai ben nhau".into(),
        };
        bridge2
            .dispatch_couple(&mut store, s_a2, 539, &memo.encode().unwrap(), NOW + 3)
            .unwrap();
        let upgrade = w::CoupleUpgradeRing556 {
            local_index: 0,
            ring_a: 50_002,
            ring_b: 0,
        };
        let up_out = bridge2
            .dispatch_couple(&mut store, s_a2, 556, &upgrade.encode().unwrap(), NOW + 3)
            .unwrap();
        assert!(up_out.iter().any(|d| d.opcode == 283));

        let days670 = w::CoupleDaysRequest670::SubAction {
            local_index: 0,
            sub_action: 1,
        };
        let days_out = bridge2
            .dispatch_couple(&mut store, s_a2, 670, &days670.encode().unwrap(), NOW + 4)
            .unwrap();
        assert_eq!(days_out[0].opcode, 273);
        let status_after_up = w::CoupleStatus::decode(&days_out[1].body).unwrap();
        assert_eq!(status_after_up.0[0].partner, Some((2, "Juliet02".into())));

        // Breakup (559 -> 284) + client auto-sent C->S 519(kind=7)
        let brk = w::CoupleBreakup { local_index: 0 };
        let brk_out = bridge2
            .dispatch_couple(&mut store, s_a2, 559, &brk.encode().unwrap(), NOW + 5)
            .unwrap();
        assert_eq!(brk_out.len(), 2);
        assert!(brk_out.iter().all(|d| d.opcode == 284));

        let post519 = w::CouplePostBreakup519 {
            local_index: 0,
            kind: 7,
            item_id: 0,
            text: String::new(),
            tail_flags: None,
        };
        let ack519 = bridge2
            .dispatch_couple(&mut store, s_a2, 519, &post519.encode().unwrap(), NOW + 5)
            .unwrap();
        let cleared = w::CoupleStatus::decode(&ack519[0].body).unwrap();
        assert_eq!(cleared.0[0].state, 0);
        assert!(
            store
                .social_couple_for_player(a.player_id, NOW + 6)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn advanced_guild_ui_find_apply_approve_notice_bbs_settings_mark_rename_and_megaphone() {
        let dir = ScratchDir::new();
        let mut store = Store::open(&dir.0.join("guild_mega.sqlite")).unwrap();
        store.begin_instance(&ADMIN, NOW).unwrap();
        let (master, applicant, g_m, g_j) = {
            let _guard = HASH_SERIAL.lock().unwrap();
            let master = store
                .create_account(&ADMIN, "MasterAcc", "Master01", b"pass-master-12", NOW)
                .unwrap();
            let applicant = store
                .create_account(&ADMIN, "JoinerAcc", "Joiner02", b"pass-joiner-12", NOW)
                .unwrap();
            let g_m = store
                .login("MasterAcc", b"pass-master-12", 600, NOW)
                .unwrap();
            let g_j = store
                .login("JoinerAcc", b"pass-joiner-12", 600, NOW)
                .unwrap();
            (master, applicant, g_m, g_j)
        };

        let mut bridge = F5ChocoBridge::new(full_policy(), true).unwrap();
        bridge.set_unlock_all(true);
        let s_m = bridge
            .register_session(
                &mut store,
                master.player_id,
                Arc::new(g_m.token),
                ChocoChatPresence::default(),
                NOW,
            )
            .unwrap();
        let s_j = bridge
            .register_session(
                &mut store,
                applicant.player_id,
                Arc::new(g_j.token),
                ChocoChatPresence::default(),
                NOW,
            )
            .unwrap();

        // 1. Guildless queries (611 with stale key, 80(0,0), 613, 624) succeed cleanly
        let ov_empty = bridge
            .dispatch_guild(
                &mut store,
                s_j,
                611,
                &w::GuildOverviewRequest {
                    local_index: 0,
                    guild_key: 0x1234_5678,
                }
                .encode()
                .unwrap(),
                NOW,
            )
            .unwrap();
        assert!(
            w::GuildOverview::decode(&ov_empty[0].body)
                .unwrap()
                .record
                .is_none()
        );
        let mark_probe = bridge
            .dispatch_guild(
                &mut store,
                s_j,
                80,
                &w::GuildMarkRequest {
                    local_index: 0,
                    mark_data: 0,
                }
                .encode()
                .unwrap(),
                NOW,
            )
            .unwrap();
        assert!(mark_probe.is_empty());

        // 2. Create guild via 629 -> 459, update settings via 628 -> 475
        let create_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                629,
                &w::GuildSimpleCreate {
                    local_name: "Master01".into(),
                    guild_name: "BoomHeroes".into(),
                }
                .encode()
                .unwrap(),
                NOW,
            )
            .unwrap();
        let w::GuildCreateResult::Created { guild, .. } =
            w::GuildCreateResult::decode(&create_out[0].body).unwrap()
        else {
            panic!("expected Created");
        };
        let settings_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                628,
                &w::GuildUpdateSettings {
                    guild_key: guild.guild_key,
                    is_public: 1,
                    password: String::new(),
                    minimum_level: 1,
                    introduction: "Hoi vui ve".into(),
                }
                .encode()
                .unwrap(),
                NOW + 1,
            )
            .unwrap();
        assert_eq!(
            w::GuildSettingsAck::decode(&settings_out[0].body).unwrap(),
            w::GuildSettingsAck::Updated {
                is_public: 1,
                minimum_level: 1,
            }
        );

        // 3. TÌM HỘI browse (612 -> 455 with total_count) & keyword search (619 -> 456 without trailing u32)
        let browse_out = bridge
            .dispatch_guild(
                &mut store,
                s_j,
                612,
                &w::GuildBrowseRequest {
                    requester_name: "Joiner02".into(),
                    offset: 0,
                    filter_public: 0,
                    aux_flag: 0,
                }
                .encode()
                .unwrap(),
                NOW + 1,
            )
            .unwrap();
        let browse = w::GuildBrowsePage::decode(&browse_out[0].body).unwrap();
        assert_eq!(browse.total_count, 1);
        assert_eq!(browse.rows[0].guild_name, "BoomHeroes");

        let kw_out = bridge
            .dispatch_guild(
                &mut store,
                s_j,
                619,
                &w::GuildKeywordSearchRequest {
                    requester_name: "Joiner02".into(),
                    keyword: "Boom".into(),
                    offset: 0,
                }
                .encode()
                .unwrap(),
                NOW + 1,
            )
            .unwrap();
        let kw = w::GuildKeywordSearchPage::decode(&kw_out[0].body).unwrap();
        assert_eq!(kw.0.len(), 1);
        assert_eq!(kw.0[0].guild_key, guild.guild_key);

        // 4. Apply (616 -> 461 code=2), list applicants (623 -> 466), approve (615 sub=0 -> 463 + 461 code=1)
        let apply_out = bridge
            .dispatch_guild(
                &mut store,
                s_j,
                616,
                &w::GuildJoin {
                    local_name: "Joiner02".into(),
                    guild_key: guild.guild_key,
                }
                .encode()
                .unwrap(),
                NOW + 2,
            )
            .unwrap();
        assert_eq!(
            w::GuildJoinResult::decode(&apply_out[0].body).unwrap().code,
            2
        );
        assert_eq!(
            bridge
                .pending_guild_application(&mut store, s_j, NOW + 2)
                .unwrap(),
            Some(i64::from(guild.guild_key))
        );

        let apps_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                623,
                &w::GuildApplicantsRequest {
                    requester_name: "Master01".into(),
                    guild_key: guild.guild_key,
                    offset: 0,
                }
                .encode()
                .unwrap(),
                NOW + 2,
            )
            .unwrap();
        let apps = w::GuildApplicantList::decode(&apps_out[0].body).unwrap();
        assert_eq!(apps.0.len(), 1);
        assert_eq!(apps.0[0].applicant_name, "Joiner02");

        let approve_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                615,
                &w::GuildMemberAction::ApproveApplicants {
                    guild_key: guild.guild_key,
                    applicants: vec!["Joiner02".into()],
                }
                .encode()
                .unwrap(),
                NOW + 3,
            )
            .unwrap();
        assert!(approve_out.iter().any(|d| d.opcode == 463));
        assert!(approve_out.iter().any(|d| {
            d.recipient == applicant.player_id
                && d.opcode == 461
                && w::GuildJoinResult::decode(&d.body).unwrap().code == 1
        }));

        // 5. Notice (614 sub=2 -> 472, 624 -> 468) & BBS (614 sub=0 -> 472, 613 -> 457)
        let notice_ack = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                614,
                &w::GuildPostCommand::WriteBbs {
                    guild_key: guild.guild_key,
                    title: "Thong bao".into(),
                    body: "Hop hoi 20h".into(),
                }
                .encode()
                .unwrap(),
                NOW + 4,
            )
            .unwrap();
        assert_eq!(
            w::GuildPostAck::decode(&notice_ack[0].body).unwrap(),
            w::GuildPostAck { sub_op: 2, ok: 1 }
        );
        let notices_out = bridge
            .dispatch_guild(
                &mut store,
                s_j,
                624,
                &w::GuildNoticeListRequest {
                    requester_name: "Joiner02".into(),
                    guild_key: guild.guild_key,
                }
                .encode()
                .unwrap(),
                NOW + 4,
            )
            .unwrap();
        let notices = w::GuildNoticeList::decode(&notices_out[0].body).unwrap();
        assert_eq!(notices.0.len(), 1);
        assert_eq!(notices.0[0].author, "Thong bao");
        assert_eq!(notices.0[0].date, "Hop hoi 20h");

        let bbs_ack = bridge
            .dispatch_guild(
                &mut store,
                s_j,
                614,
                &w::GuildPostCommand::SetNotice {
                    guild_key: guild.guild_key,
                    content: "Chao ca hoi".into(),
                }
                .encode()
                .unwrap(),
                NOW + 4,
            )
            .unwrap();
        assert_eq!(
            w::GuildPostAck::decode(&bbs_ack[0].body).unwrap(),
            w::GuildPostAck { sub_op: 0, ok: 1 }
        );
        let bbs_out = bridge
            .dispatch_guild(
                &mut store,
                s_j,
                613,
                &w::GuildBbsPageRequest {
                    guild_key: guild.guild_key,
                    page: 0,
                }
                .encode()
                .unwrap(),
                NOW + 4,
            )
            .unwrap();
        let bbs = w::GuildBbsPage::decode(&bbs_out[0].body).unwrap();
        assert_eq!(bbs.total_posts, 1);
        assert_eq!(bbs.rows[0].date, "Chao ca hoi");

        // 6. Role change (615 sub=2 -> 2 SubMaster), Mark (80 -> 520), Rename (640 -> 335), Kick (615 sub=2 -> 4 -> 479)
        bridge
            .dispatch_guild(
                &mut store,
                s_m,
                615,
                &w::GuildMemberAction::RoleOrKick {
                    guild_key: guild.guild_key,
                    member_name: "Joiner02".into(),
                    role_or_kick: w::GuildMemberAction::ROLE_SUBMASTER,
                }
                .encode()
                .unwrap(),
                NOW + 5,
            )
            .unwrap();
        let ctrl_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                622,
                &w::GuildControlMembersRequest {
                    guild_key: guild.guild_key,
                    offset: 0,
                    limit: 12,
                }
                .encode()
                .unwrap(),
                NOW + 5,
            )
            .unwrap();
        let ctrl_rows = w::GuildControlMemberPage::decode(&ctrl_out[0].body).unwrap();
        assert_eq!(
            ctrl_rows
                .0
                .iter()
                .find(|r| r.name == "Joiner02")
                .unwrap()
                .aux_flag,
            2
        );

        let mark_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                80,
                &w::GuildMarkRequest {
                    local_index: 0,
                    mark_data: 7,
                }
                .encode()
                .unwrap(),
                NOW + 6,
            )
            .unwrap();
        assert_eq!(
            w::GuildMarkResult::decode(&mark_out[0].body).unwrap(),
            w::GuildMarkResult::Updated {
                guild_mark: 7,
                local_index: 0,
            }
        );

        let rename_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                640,
                &w::GuildRenameRequest::Submit {
                    local_index: 0,
                    new_name: "BoomLegends".into(),
                }
                .encode()
                .unwrap(),
                NOW + 6,
            )
            .unwrap();
        assert_eq!(
            w::GuildRenameResult::decode(&rename_out[0].body).unwrap(),
            w::GuildRenameResult::Renamed {
                new_name: "BoomLegends".into(),
            }
        );

        let kick_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                615,
                &w::GuildMemberAction::RoleOrKick {
                    guild_key: guild.guild_key,
                    member_name: "Joiner02".into(),
                    role_or_kick: w::GuildMemberAction::ACTION_KICK,
                }
                .encode()
                .unwrap(),
                NOW + 7,
            )
            .unwrap();
        assert!(
            kick_out
                .iter()
                .any(|d| d.recipient == applicant.player_id && d.opcode == w::GuildKicked::OPCODE)
        );

        // 7. Megaphone (763 mode=200 sub=2 + 76) consumes kr-item-94 via 316, broadcasts 730/74, respects mute
        bridge.set_unlock_all(false);
        store
            .admin_grant_item(
                &ADMIN,
                master.player_id,
                "kr-item-94",
                ItemGrant::Stackable { max_stack: 99 },
                2,
                "mega-grant",
                NOW + 8,
            )
            .unwrap();
        let shout = ShoutObjectCommand::from_lines(1, vec!["Loa loa toan server".into()]).unwrap();
        let (mega_out, notice28) = bridge
            .dispatch_megaphone(
                &mut store,
                s_m,
                763,
                w::OBJECT_PACKET_MODE,
                2,
                &shout.encode().unwrap(),
                NOW + 8,
            )
            .unwrap();
        assert!(notice28.is_some());
        assert!(mega_out.iter().any(|d| {
            d.recipient == master.player_id
                && d.opcode == 316
                && Inventory316::decode(&d.body).unwrap().b == 10_008
        }));
        for target in [master.player_id, applicant.player_id] {
            assert!(mega_out.iter().any(|d| {
                d.recipient == target
                    && d.route == C4Route::Primary
                    && d.opcode == 730
                    && d.object_subtype == Some(5)
            }));
            let b74 = mega_out
                .iter()
                .find(|d| d.recipient == target && d.opcode == 74)
                .unwrap();
            assert_eq!(
                MegaphoneBanner74::decode(&b74.body).unwrap().message,
                "Loa loa toan server"
            );
        }

        // Echo ack 763 sub=6 is cleanly absorbed
        let (echo_out, echo_notice) = bridge
            .dispatch_megaphone(&mut store, s_j, 763, w::OBJECT_PACKET_MODE, 6, &[], NOW + 9)
            .unwrap();
        assert!(echo_out.is_empty() && echo_notice.is_none());

        // Muted sender is rejected without consuming the second speaker charge
        store
            .mute_social_player(master.player_id, 60, ChatMuteReason::Spam, NOW + 15)
            .unwrap();
        let classic = SpeakerClassic76 {
            local_index: 0,
            speaker_kind: 0,
            color_r: 0,
            color_g: 0,
            lines: vec!["Muted shout".into()],
        };
        assert!(
            bridge
                .dispatch_megaphone(
                    &mut store,
                    s_m,
                    76,
                    0,
                    0,
                    &classic.encode().unwrap(),
                    NOW + 20
                )
                .is_err()
        );
        assert_eq!(
            store.list_inventory(master.player_id, NOW + 20).unwrap()[0].quantity,
            1
        );
    }

    #[test]
    fn long_guild_notice_bbs_and_overview_fields_stay_bounded_and_unswapped() {
        let dir = ScratchDir::new();
        let mut store = Store::open(&dir.0.join("guild_long.sqlite")).unwrap();
        store.begin_instance(&ADMIN, NOW).unwrap();
        let (master, g_m) = {
            let _guard = HASH_SERIAL.lock().unwrap();
            let master = store
                .create_account(
                    &ADMIN,
                    "MasterLongAcc",
                    "MasterLong",
                    b"pass-master-12",
                    NOW,
                )
                .unwrap();
            let g_m = store
                .login("MasterLongAcc", b"pass-master-12", 600, NOW)
                .unwrap();
            (master, g_m)
        };
        let mut bridge = F5ChocoBridge::new(full_policy(), true).unwrap();
        let s_m = bridge
            .register_session(
                &mut store,
                master.player_id,
                Arc::new(g_m.token),
                ChocoChatPresence::default(),
                NOW,
            )
            .unwrap();

        let long_intro = "Chào mừng đại gia đình Boom Online Việt Nam! ".repeat(8);
        let created_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                618,
                &w::GuildCreate {
                    local_name: "MasterLong".into(),
                    guild_name: "LongGuild".into(),
                    password: String::new(),
                    reserved_empty: String::new(),
                    introduction: long_intro,
                    minimum_level: 5,
                }
                .encode()
                .unwrap(),
                NOW,
            )
            .unwrap();
        let w::GuildCreateResult::Created { guild, .. } =
            w::GuildCreateResult::decode(&created_out[0].body).unwrap()
        else {
            panic!("expected guild created");
        };

        // Overview (458) must project join date in aux_text, leader role=3 in aux_e, capacity=30 in aux_f, min_level=5
        let ov_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                611,
                &w::GuildOverviewRequest {
                    local_index: 0,
                    guild_key: guild.guild_key,
                }
                .encode()
                .unwrap(),
                NOW,
            )
            .unwrap();
        let ov = w::GuildOverview::decode(&ov_out[0].body)
            .unwrap()
            .record
            .unwrap();
        assert_eq!(ov.minimum_level, 5);
        assert_eq!(ov.aux_e, 3);
        assert_eq!(ov.aux_f, 100);
        assert_eq!(ov.aux_text.len(), 10); // YYYY-MM-DD join date, never long introduction!

        // Fallback NoticeList (468) before writing any post projects clamped intro title + YYYY-MM-DD date
        let fallback_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                624,
                &w::GuildNoticeListRequest {
                    requester_name: "MasterLong".into(),
                    guild_key: guild.guild_key,
                }
                .encode()
                .unwrap(),
                NOW,
            )
            .unwrap();
        let fallback = w::GuildNoticeList::decode(&fallback_out[0].body).unwrap();
        assert_eq!(fallback.0.len(), 1);
        assert!(fallback.0[0].author.ends_with("..."));
        assert_eq!(fallback.0[0].content.len(), 10);

        // Long explicit Notice + long BBS stay within UI pixel/byte caps
        let long_title = "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWWW";
        let long_body = "Nội dung thông báo hội rất dài kiểm tra tràn khung UI! ".repeat(8);
        bridge
            .dispatch_guild(
                &mut store,
                s_m,
                614,
                &w::GuildPostCommand::WriteBbs {
                    guild_key: guild.guild_key,
                    title: long_title.into(),
                    body: long_body,
                }
                .encode()
                .unwrap(),
                NOW + 1,
            )
            .unwrap();
        let notices_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                624,
                &w::GuildNoticeListRequest {
                    requester_name: "MasterLong".into(),
                    guild_key: guild.guild_key,
                }
                .encode()
                .unwrap(),
                NOW + 1,
            )
            .unwrap();
        let notices = w::GuildNoticeList::decode(&notices_out[0].body).unwrap();
        assert!(notices.0[0].author.ends_with("..."));
        assert!(
            kr_wire::kr00967::text949x::encode(&notices.0[0].author)
                .unwrap()
                .len()
                <= 40
        );
        assert!(
            kr_wire::kr00967::text949x::encode(&notices.0[0].date)
                .unwrap()
                .len()
                <= 240
        );
        assert_eq!(notices.0[0].content.len(), 10);

        let long_bbs = "Bảng tin hội siêu dài kiểm tra giới hạn hai dòng của client CA.exe 00967 không bị tràn ngang!".to_string();
        bridge
            .dispatch_guild(
                &mut store,
                s_m,
                614,
                &w::GuildPostCommand::SetNotice {
                    guild_key: guild.guild_key,
                    content: long_bbs,
                }
                .encode()
                .unwrap(),
                NOW + 2,
            )
            .unwrap();
        let bbs_out = bridge
            .dispatch_guild(
                &mut store,
                s_m,
                613,
                &w::GuildBbsPageRequest {
                    guild_key: guild.guild_key,
                    page: 0,
                }
                .encode()
                .unwrap(),
                NOW + 2,
            )
            .unwrap();
        let bbs = w::GuildBbsPage::decode(&bbs_out[0].body).unwrap();
        assert!(
            kr_wire::kr00967::text949x::encode(&bbs.rows[0].date)
                .unwrap()
                .len()
                <= 70
        );
        assert_eq!(bbs.rows[0].content.len(), 10);
    }
}
