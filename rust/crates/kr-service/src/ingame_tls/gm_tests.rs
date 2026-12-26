use super::*;
use crate::{
    account_bridge::Bridge,
    account_worker::{EconomySettings, Worker},
    accounts::{
        Admin, AuditFilter, EconomyPolicy, ItemGrant, MatchEndReason, MatchExit, MatchFinish,
        MatchKey, MatchOutcome, MatchParticipant, MatchPlayerFinish, MatchStart, ShopCatalog,
        ShopCategory, ShopItem, Store, TEST_SERIAL,
    },
    admin_ops::LiveSessionRegistry,
};
use kr_wire::{Width, read_uint, write_uint};
use std::{fs, sync::Arc, time::Duration};
use tokio::sync::Semaphore;

fn encode_chat18(text: &str) -> Vec<u8> {
    let raw = kr_wire::kr00967::text949x::encode(text).unwrap();
    let mut body = write_uint(raw.len() as u64, Width::U16).unwrap();
    body.extend(kr_wire::kr00967::encode_bytes(&raw).unwrap());
    body
}

fn encode_literal28(text: &str) -> Vec<u8> {
    kr_wire::kr00967::room_chat28_literal(text).unwrap()
}

fn decode_literal28(body: &[u8]) -> String {
    let length = read_uint(&body[..2], Width::U16).unwrap() as usize;
    assert_eq!(body.len(), length + 3, "style-0 literal reply shape");
    let bytes = kr_wire::kr00967::decode_bytes(&body[2..2 + length]).unwrap();
    kr_wire::kr00967::text949x::decode(&bytes).unwrap()
}

fn encode_player_echo28(sender_name: &str, text: &str) -> Vec<u8> {
    let mut bytes = kr_wire::kr00967::text949x::encode_name(sender_name).unwrap();
    bytes.extend_from_slice(b" : ");
    bytes.extend(kr_wire::kr00967::text949x::encode(text).unwrap());
    let mut body = write_uint(bytes.len() as u64, Width::U16).unwrap();
    body.extend(kr_wire::kr00967::encode_bytes(&bytes).unwrap());
    body.extend(write_uint(0, Width::U8).unwrap());
    body
}

#[test]
fn ingame_gm_blocks_non_gm_without_leak_executes_all_commands_and_revokes_live() {
    let _serial = TEST_SERIAL.lock().unwrap();
    let root = std::env::temp_dir().join(format!("kr-ingame-gm-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    crate::self_host::state_dir(&root).unwrap();
    let db = root.join("accounts.sqlite");

    let boot = Admin {
        actor: "test",
        reason: "ingame gm integration",
    };
    let password = b"private-test-password";
    let (gm_player, normal_player, _room_player) = {
        let mut store = Store::open(&db).unwrap();
        let boot_epoch = store.begin_instance(&boot, 100).unwrap();
        let gm = store
            .create_account(&boot, "GmAlpha", "GmUser", password, 100)
            .unwrap();
        let normal = store
            .create_account(&boot, "NormalBeta", "NormUser", password, 100)
            .unwrap();
        let room_p = store
            .create_account(&boot, "RoomGamma", "RoomUser", password, 100)
            .unwrap();
        store.set_gm_role(&boot, gm.account_id, true, 100).unwrap();
        let history_start = MatchStart {
            key: MatchKey {
                boot_epoch,
                room_session: 77,
                room_id: 77,
                room_generation: 1,
                round: 1,
            },
            map_code: 278,
            map_name: "Forest07".into(),
            started_at: 101,
            players: vec![
                MatchParticipant {
                    account_id: normal.account_id,
                    player_id: normal.player_id,
                    slot: 0,
                    character_key: 1,
                    team: 0,
                },
                MatchParticipant {
                    account_id: gm.account_id,
                    player_id: gm.player_id,
                    slot: 1,
                    character_key: 0,
                    team: 1,
                },
            ],
        };
        store.begin_match(&history_start, 101).unwrap();
        store
            .finish_match(
                &history_start.key,
                &MatchFinish {
                    ended_at: 102,
                    reason: MatchEndReason::Elimination,
                    players: vec![
                        MatchPlayerFinish {
                            slot: 0,
                            outcome: MatchOutcome::Loss,
                            exit: MatchExit::Present,
                            pickup_lucci: 0,
                        },
                        MatchPlayerFinish {
                            slot: 1,
                            outcome: MatchOutcome::Win,
                            exit: MatchExit::Present,
                            pickup_lucci: 0,
                        },
                    ],
                },
                102,
            )
            .unwrap();
        (gm, normal, room_p)
    };

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async {
        let catalog = ShopCatalog {
            items: vec![ShopItem {
                sku_id: "balloon_red".into(),
                category: ShopCategory::Decoration,
                price_lucci: 200,
                grant: ItemGrant::Stackable { max_stack: 50 },
                equip_slot: None,
                enabled: true,
            }],
        };
        let economy = EconomySettings::new(EconomyPolicy::default(), catalog).unwrap();
        let worker = Worker::open_with_economy(db.clone(), 8, Duration::from_secs(5), economy)
            .await
            .unwrap();
        let bridge = Bridge::new(worker.client(), 8, Duration::from_secs(60)).unwrap();
        let live_sessions = Arc::new(LiveSessionRegistry::default());
        let hub = crate::room_service::Hub::new(
            &crate::room_service::Config {
                max_rooms: 4,
                round_profile: None,
                player_choices: true,
                capacity: None,
                player_round: Some(crate::room_io::PlayerRoundConfig {
                    pack_stats: None,
                    characters: vec![0, 1],
                }),
            },
            crate::room_io::registry_foundation_tests::player_round_prototype(),
            None,
            None,
        )
        .unwrap();

        let (cert, key) = kr_tunnel::launch_tls::generate_identity().unwrap();
        let server = quinn::Endpoint::server(
            prelogin::server_config(cert.clone(), key.to_vec()).unwrap(),
            "127.0.0.1:0".parse().unwrap(),
        )
        .unwrap();
        let mut client_ep = quinn::Endpoint::client("127.0.0.1:0".parse().unwrap()).unwrap();
        client_ep.set_default_client_config(prelogin::client_config(cert).unwrap());

        let directory = Arc::new(lobby_chat::Directory::default());
        let (halt, stop) = watch::channel(false);
        let (events, mut log) = mpsc::channel(64);
        let mut clients = Vec::new();
        let mut tasks = Vec::new();

        for (login, name_bytes) in [
            ("GmAlpha", b"GmUser".as_slice()),
            ("NormalBeta", b"NormUser".as_slice()),
            ("RoomGamma", b"RoomUser".as_slice()),
        ] {
            let mut res = super::tests::resources_for_gm_test(
                worker.client(),
                worker.service(),
                db.clone(),
                bridge.clone(),
                live_sessions.clone(),
                hub.clone(),
                directory.clone(),
                events.clone(),
            );
            // Exercise the same full-game gate used by the player-facing QOL
            // route for the normal lobby client.  Keep the GM/room peers on
            // their original profile so this regression remains focused.
            if login != "GmAlpha" {
                Arc::get_mut(&mut res)
                    .expect("test resources must be uniquely owned")
                    .player_full_game_mode = true;
            }
            let listener = server.clone();
            let stop_rx = stop.clone();
            let permit = Arc::new(Semaphore::new(1)).acquire_owned().await.unwrap();
            tasks.push(tokio::spawn(async move {
                let incoming = listener.accept().await.unwrap().await.unwrap();
                let _ = &mut res;
                connection(incoming, res, stop_rx, permit).await
            }));
            let tls = prelogin::connect(&client_ep, server.local_addr().unwrap())
                .await
                .unwrap();
            clients.push(super::tests::login_gm_test_client(tls, login, name_bytes).await);
            loop {
                let ev = tokio::time::timeout(Duration::from_secs(3), log.recv())
                    .await
                    .unwrap()
                    .unwrap();
                if ev["event"] == "native_local_lobby_ready" {
                    break;
                }
            }
        }

        let [gm_cli, norm_cli, room_cli] = &mut clients[..] else {
            unreachable!()
        };

        // Move RoomUser into a Waiting Room (#1) so we test both Lobby AND Waiting Room simultaneously!
        let created = room_cli
            .request(81, &super::tests::create_room_for_gm_test(), 86)
            .await;
        let room_id = read_uint(&created.payload[1..3], Width::U16).unwrap();
        room_cli
            .send(585, &write_uint(0, Width::U32).unwrap())
            .await;
        room_cli.requestless(117).await;
        // Full-game lobby admission emits one status-16 frame after the
        // channel transition; consume it before asserting the QOL reply.
        norm_cli.requestless(16).await;
        norm_cli.requestless(273).await;

        // QOL commands are private S->C 28 replies.  They must not enter the
        // ordinary room/lobby broadcast path.  Cover every chat command in the
        // lobby, including the empty-history branches for !stats and !last.
        for (command, marker) in [
            ("!help", "[QOL] Lệnh khả dụng:"),
            ("!online", "[QOL] Online:"),
            ("!room", "[QOL] Bạn chưa ở trong phòng."),
            ("!ping", "[QOL] Pong"),
            ("!stats", "[QOL] Thống kê 1 trận: thắng 0, thua 1"),
            ("!last", "[QOL] Trận gần nhất: Forest07"),
        ] {
            norm_cli.send(18, &encode_chat18(command)).await;
            let reply = norm_cli.requestless(28).await;
            assert!(
                decode_literal28(&reply.payload).starts_with(marker),
                "unexpected QOL reply for {command}: {}",
                decode_literal28(&reply.payload)
            );
        }

        // The same route in a waiting room exposes the room-aware help and
        // room summary.  The waiting-room map/no-item shortcut remains a
        // private reply as well.
        for (command, marker) in [
            ("!help", "!room"),
            ("!room", "[QOL] Phòng "),
            ("!ping", "[QOL] Pong"),
        ] {
            room_cli.send(18, &encode_chat18(command)).await;
            let reply = room_cli.requestless(28).await;
            assert!(
                decode_literal28(&reply.payload).contains(marker),
                "unexpected room QOL reply for {command}: {}",
                decode_literal28(&reply.payload)
            );
        }

        // --- PART 1: Non-GM (`is_gm = false`) in Lobby AND Waiting Room ---
        // NormUser in Lobby attempts /gm notice, /gm grant, /gm kick (rapidly, testing zero rate-limit disconnect & zero leak!)
        for cmd in [
            "/gm notice Hack server",
            "/gm grant NormUser lucci 99999",
            "/gm kick GmUser",
        ] {
            norm_cli.send(18, &encode_chat18(cmd)).await;
            let denied = norm_cli.requestless(28).await;
            assert_eq!(denied.payload, encode_literal28(gm::DENIED_NOTICE));
        }
        // RoomUser in Waiting Room attempts /gm notice & /gm close
        for cmd in ["/gm notice RoomHack", "/gm close"] {
            room_cli.send(18, &encode_chat18(cmd)).await;
            let denied = room_cli.requestless(28).await;
            assert_eq!(denied.payload, encode_literal28(gm::DENIED_NOTICE));
        }

        // Verify ZERO DB changes from non-GM attempts!
        {
            let store = Store::open_existing(&db).unwrap();
            assert_eq!(store.get_profile(normal_player.player_id).unwrap().lucci, 0);
            assert!(live_sessions.is_account_online(gm_player.account_id));
            let rows = store
                .operator_audit(AuditFilter {
                    actor: Some("NormUser".into()),
                    ..AuditFilter::default()
                })
                .unwrap();
            assert!(
                rows.is_empty(),
                "non-GM must write zero audit rows: {rows:?}"
            );
        }

        // Prove ZERO `/gm` packets leaked to GmUser's stream by sending a normal chat from NormUser!
        tokio::time::sleep(Duration::from_millis(550)).await;
        norm_cli.send(18, &encode_chat18("Xin chào")).await;
        assert_eq!(
            gm_cli.requestless(28).await.payload,
            encode_player_echo28("NormUser", "Xin chào")
        );
        assert_eq!(
            norm_cli.requestless(28).await.payload,
            encode_player_echo28("NormUser", "Xin chào")
        );

        // --- PART 2: GM (`is_gm = true`) executes `/gm notice`, `/gm grant`, `/gm mute`, `/gm close`, `/gm kick` ---
        // 2a. `/gm notice`: broadcasts `[GM] Bảo trì sau 5 phút` to BOTH Lobby (NormUser) AND Waiting Room (RoomUser)!
        gm_cli
            .send(18, &encode_chat18("/gm notice Bảo trì sau 5 phút"))
            .await;
        let gm_p1 = gm_cli.requestless(28).await.payload;
        let gm_p2 = gm_cli.requestless(28).await.payload;
        let expected_bcast = encode_literal28("[GM] Bảo trì sau 5 phút");
        let expected_sent = encode_literal28(gm::NOTICE_SENT);
        assert!(
            (gm_p1 == expected_sent && gm_p2 == expected_bcast)
                || (gm_p1 == expected_bcast && gm_p2 == expected_sent)
        );
        assert_eq!(norm_cli.requestless(28).await.payload, expected_bcast);
        assert_eq!(room_cli.requestless(28).await.payload, expected_bcast);

        // 2b. `/gm grant`: grant Lucci AND SKU item!
        gm_cli
            .send(18, &encode_chat18("/gm grant NormUser lucci 2500"))
            .await;
        assert_eq!(
            gm_cli.requestless(28).await.payload,
            encode_literal28("[GM] Đã tặng 2500 Lucci cho NormUser.")
        );
        gm_cli
            .send(18, &encode_chat18("/gm grant NormUser balloon_red 3"))
            .await;
        assert_eq!(
            gm_cli.requestless(28).await.payload,
            encode_literal28("[GM] Đã tặng balloon_red x3 cho NormUser.")
        );
        {
            let store = Store::open_existing(&db).unwrap();
            assert_eq!(
                store.get_profile(normal_player.player_id).unwrap().lucci,
                2500
            );
            let inv = store.list_inventory(normal_player.player_id, 200).unwrap();
            assert_eq!(inv.len(), 1);
            assert_eq!(inv[0].sku_id, "balloon_red");
            assert_eq!(inv[0].quantity, 3);
        }

        // 2c. `/gm mute`: mute NormUser for 10 minutes; NormUser's next chat is blocked!
        gm_cli
            .send(18, &encode_chat18("/gm mute NormUser 10"))
            .await;
        assert_eq!(
            gm_cli.requestless(28).await.payload,
            encode_literal28("[GM] Đã cấm chat NormUser trong 10 phút.")
        );
        tokio::time::sleep(Duration::from_millis(550)).await;
        norm_cli.send(18, &encode_chat18("spam bị chặn")).await;
        assert_eq!(
            norm_cli.requestless(28).await.payload,
            encode_literal28(gm::MUTED_NOTICE)
        );

        // 2d. `/gm close` in Lobby returns private error without disconnecting GM!
        gm_cli.send(18, &encode_chat18("/gm close")).await;
        assert_eq!(
            gm_cli.requestless(28).await.payload,
            encode_literal28(gm::CLOSE_NOT_IN_ROOM)
        );
        assert!(gm_cli.connection.close_reason().is_none());

        // --- PART 3: Immediate GM revocation while connected ---
        {
            let mut store = Store::open_existing(&db).unwrap();
            store
                .set_gm_role(&boot, gm_player.account_id, false, None)
                .unwrap();
        }
        gm_cli
            .send(18, &encode_chat18("/gm notice Sau khi thu hồi"))
            .await;
        assert_eq!(
            gm_cli.requestless(28).await.payload,
            encode_literal28(gm::DENIED_NOTICE)
        );

        // --- PART 4: Re-grant GM, `/gm kick NormUser` disconnects live QUIC immediately ---
        {
            let mut store = Store::open_existing(&db).unwrap();
            store
                .set_gm_role(&boot, gm_player.account_id, true, None)
                .unwrap();
        }
        assert!(live_sessions.is_account_online(normal_player.account_id));
        gm_cli.send(18, &encode_chat18("/gm kick NormUser")).await;
        assert_eq!(
            gm_cli.requestless(28).await.payload,
            encode_literal28("[GM] Đã ngắt kết nối NormUser.")
        );
        let closed_reason =
            tokio::time::timeout(Duration::from_secs(3), norm_cli.connection.closed())
                .await
                .expect("kicked player connection must close immediately");
        match closed_reason {
            quinn::ConnectionError::ApplicationClosed(app) => {
                assert_eq!(app.error_code, prelogin::ACCOUNT_SESSION_ENDED.into());
            }
            other => panic!("expected ApplicationClosed(ACCOUNT_SESSION_ENDED), got {other:?}"),
        }
        assert!(!live_sessions.is_account_online(normal_player.account_id));

        // --- PART 5: GM joins RoomUser's room (#1) and runs `/gm close` via `Hub::operator_close` ---
        let mut join_body = write_uint(room_id, Width::U16).unwrap();
        join_body.extend(write_uint(room_id, Width::U32).unwrap());
        join_body.extend(write_uint(0, Width::U16).unwrap());
        join_body.extend(write_uint(1, Width::U8).unwrap());
        join_body.extend(write_uint(5, Width::U16).unwrap());
        gm_cli.request(82, &join_body, 87).await;
        gm_cli.send(585, &write_uint(0, Width::U32).unwrap()).await;
        gm_cli.requestless(117).await;

        gm_cli.send(18, &encode_chat18("/gm close")).await;
        let close_pkt = gm_cli.requestless(28).await;
        assert_eq!(
            close_pkt.payload,
            encode_literal28(&format!("[GM] Đã đóng phòng #{room_id}."))
        );
        assert!(
            hub.admin_room_details("0123456789abcdef0123456789abcdef", 100)
                .unwrap()
                .is_empty()
        );

        // Verify `operator_audit` contains GM's display name (`GmUser`) and `ingame:/gm ...` reasons!
        {
            let store = Store::open_existing(&db).unwrap();
            let gm_audits = store
                .operator_audit(AuditFilter {
                    actor: Some("GmUser".into()),
                    limit: Some(50),
                    ..AuditFilter::default()
                })
                .unwrap();
            for (op, reason) in [
                ("gm_notice", "ingame:/gm notice"),
                ("admin_grant_lucci", "ingame:/gm grant"),
                ("admin_grant_item", "ingame:/gm grant"),
                ("social_mute_set", "ingame:/gm mute"),
                ("close_room", "ingame:/gm close"),
                ("revoke", "ingame:/gm kick"),
            ] {
                assert!(
                    gm_audits
                        .iter()
                        .any(|r| r.operation == op && r.reason == reason),
                    "missing GM audit ({op}, {reason}) in {gm_audits:?}"
                );
            }
        }

        halt.send_replace(true);
        let room_task = tasks.pop().unwrap();
        let _ = room_task.await;
        for task in tasks {
            let _ = task.await;
        }
        server.close(0u8.into(), b"done");
        client_ep.close(0u8.into(), b"done");
        worker.shutdown().await.unwrap();
    });

    let _ = fs::remove_dir_all(&root);
}
