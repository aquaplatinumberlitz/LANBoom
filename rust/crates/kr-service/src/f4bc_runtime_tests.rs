use super::*;
use crate::{
    account_bridge::{
        Channel,
        local::{
            LocalSession,
            tests::{channel, login},
        },
        tests::{PASSWORD, Temp, admin, channel_body, login_body},
    },
    account_serving::Active,
    account_worker::{self, EconomySettings, Worker},
    accounts::{EconomyPolicy, ItemGrant, ShopCatalog, ShopCategory, ShopItem, Store, TEST_SERIAL},
    match_journal::{Manager, utc},
    room_io::{self, registry_foundation_tests::player_round_prototype},
    room_registry::{RoomId, RoomKey},
    rules::ResultPolicy,
    web_shop,
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    net::{Ipv4Addr, SocketAddr},
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::watch,
};

const QUICK: &str = "quick";
const STACK: &str = "test.stack";

async fn login_with_busy_retry(
    client: &account_worker::Client,
    login: &str,
) -> account_worker::Result<crate::accounts::Grant> {
    for attempt in 0..200 {
        let result = match client.try_login(login, PASSWORD, 60, utc().unwrap()) {
            Ok(pending) => pending.wait().await,
            Err(error) => Err(error),
        };
        match result {
            Err(
                account_worker::Error::Busy
                | account_worker::Error::RateLimited
                | account_worker::Error::Backend(crate::accounts::Error::Busy),
            ) if attempt < 199 => tokio::time::sleep(Duration::from_millis(25)).await,
            result => return result,
        }
    }
    unreachable!("busy retry loop returns on its final attempt")
}

async fn fixture(
    unlock_all: bool,
) -> (
    Temp,
    Worker,
    Active,
    LocalSession,
    Channel,
    Vec<Session>,
    Option<Manager>,
    u64,
) {
    let (temp, a, _) = {
        let _serial = TEST_SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Temp::new()
    };
    let stack = ItemGrant::Stackable { max_stack: 8 };
    let settings = EconomySettings::new(
        EconomyPolicy {
            enabled: !unlock_all,
            ..EconomyPolicy::default()
        },
        ShopCatalog {
            items: vec![
                ShopItem {
                    sku_id: STACK.into(),
                    category: ShopCategory::Consumable,
                    price_lucci: 0,
                    grant: stack,
                    equip_slot: Some(QUICK.into()),
                    enabled: true,
                },
                ShopItem {
                    sku_id: "test.hat".into(),
                    category: ShopCategory::Decoration,
                    price_lucci: 0,
                    grant: ItemGrant::Permanent,
                    equip_slot: Some("head".into()),
                    enabled: true,
                },
            ],
        },
    )
    .unwrap();
    if !unlock_all {
        temp.store()
            .admin_grant_item(
                &admin(),
                a.player_id,
                STACK,
                stack,
                2,
                "fixture:stack",
                utc().unwrap(),
            )
            .unwrap();
    }
    let worker = Worker::open_with_economy(temp.db(), 8, Duration::from_secs(3), settings)
        .await
        .unwrap();
    let mut active = Active::login_test_client(worker.client());
    assert!(active.match_items(!unlock_all).is_none());
    active.service = Some(worker.service());
    active
        .unlock_all_state()
        .store(unlock_all, std::sync::atomic::Ordering::SeqCst);
    active.bridge = active.bridge.with_unlock_all(unlock_all);
    assert_eq!(active.match_items(false).is_some(), unlock_all);
    let items = active.match_items(!unlock_all).unwrap();

    let shared = player_round_prototype();
    {
        let mut room = shared.lock().unwrap();
        room.rules.result = ResultPolicy::Players;
        room.public_key = Some(RoomKey {
            id: RoomId(1),
            session: 1,
            generation: 1,
        });
        room.model
            .set_allocation(crate::rules::SlotAllocation::FirstVacant)
            .unwrap();
        room.model.round_roster = crate::rules::RoundRoster::Players;
    }
    let journal = (!unlock_all).then(|| {
        let epoch = Store::probe_epoch(&temp.db()).unwrap();
        let manager = Manager::open(worker.client(), epoch);
        room_io::install_journal(&shared, manager.factory().owner()).unwrap();
        manager
    });
    install_match_items(&shared, items).unwrap();

    let peer = Ipv4Addr::LOCALHOST;
    let grant = login_with_busy_retry(&worker.client(), "Alice")
        .await
        .unwrap();
    let issued = active
        .bridge
        .issue(&grant.token, a.player_id, peer)
        .await
        .unwrap();
    let body = login_body(issued.token().expose_secret(), peer);
    issued.delivered();
    let pending = active.bridge.login(&body, peer, 11).await.unwrap();
    let body = channel_body(&pending.player, pending.echo);
    pending.redirected().unwrap();
    let launcher = active.bridge.channel(&body, peer, 22).await.unwrap();

    let mut local = LocalSession::new(worker.client(), 33).unwrap();
    let rows = local.login(&login(&["Bob"]), 60, None).await.unwrap();
    local.redirected(33).unwrap();
    let authorities = local.channel(&channel(&rows), 44).await.unwrap();
    let sessions = [launcher.relay_authority(), authorities[0].relay_authority()]
        .into_iter()
        .zip([22, 44])
        .map(|(owner, conn)| {
            Session::open_with_authority(&shared, owner.player().wire_id, conn, None, Some(owner))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let round = {
        // Drive the real room model and journal; the fixture supplies no KR item packets.
        let mut room = shared.lock().unwrap();
        let mut next = room.model.clone();
        let keys = sessions
            .iter()
            .enumerate()
            .map(|(i, session)| {
                let key = next
                    .enter(session.identity, session.connection, i == 0)
                    .unwrap();
                next.restore_character(key, 0).unwrap();
                next.setup(key).unwrap();
                key
            })
            .collect::<Vec<_>>();
        next.choose(keys[1], None, Some(3)).unwrap();
        next.ready(keys[1]).unwrap();
        let round = next.begin(keys[0]).unwrap();
        if let Some(start) = room.journal_start(&next).unwrap() {
            room.journal.as_mut().unwrap().begin(start).unwrap();
        }
        for key in keys {
            next.ack(key, round).unwrap();
        }
        room.model = next;
        round
    };
    sessions[0].wait_journal().await.unwrap();
    (
        temp, worker, active, local, launcher, sessions, journal, round,
    )
}

#[tokio::test]
async fn standard_room_use_requires_equipment_and_persists_one_receipt_on_replay() {
    let (temp, worker, active, local, _launcher, sessions, journal, round) = fixture(false).await;
    let member = &sessions[0];
    let service = active.account_service().unwrap();
    let player = member.shared.lock().unwrap().channels[&member.identity]
        .relay_authority
        .as_ref()
        .unwrap()
        .player()
        .player_id;
    assert_eq!(
        member
            .consume_item_in_match(round, 1, QUICK, STACK, 1)
            .await,
        Err(Error::Backend(accounts::Error::InvalidInput))
    );
    service.equip_item(player, STACK, QUICK).await.unwrap();
    assert_eq!(
        member
            .consume_item_in_match(round + 1, 1, QUICK, STACK, 1)
            .await,
        Err(STALE)
    );
    let MatchItemConsumptionOutcome::Persisted(receipt) = member
        .consume_item_in_match(round, 1, QUICK, STACK, 1)
        .await
        .unwrap()
    else {
        panic!("standard use must persist");
    };
    assert_eq!(
        (
            receipt.consumed_qty,
            receipt.remaining_qty,
            receipt.replayed
        ),
        (1, 1, false)
    );
    assert_eq!(
        member
            .consume_item_in_match(round, 1, QUICK, STACK, 1)
            .await
            .unwrap(),
        MatchItemConsumptionOutcome::Persisted(crate::accounts::MatchItemConsumptionReceipt {
            replayed: true,
            ..receipt.clone()
        })
    );
    assert_eq!(
        member
            .consume_item_in_match(round, 1, QUICK, STACK, 2)
            .await,
        Err(Error::Backend(accounts::Error::Conflict))
    );
    assert_eq!(service.inventory_list(player).await.unwrap()[0].quantity, 1);
    let db = Connection::open(temp.db()).unwrap();
    let row = db
        .query_row(
            "SELECT count(*),max(id),max(match_id),max(remaining_qty) FROM match_item_consumptions",
            [],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(row, (1, receipt.id, receipt.match_id, 1));
    room_io::cancel_journal(&member.shared).unwrap();
    member.wait_journal().await.unwrap();
    drop(sessions);
    local.finish().await.unwrap();
    journal.unwrap().shutdown().await.unwrap();
    worker.shutdown().await.unwrap();
}

async fn http(
    addr: SocketAddr,
    token: &web_shop::WebShopToken,
    body: Option<&str>,
) -> (u16, Value) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let request = match body {
        Some(body) => format!(
            "POST /api/v1/equip HTTP/1.1\r\nHost: local\r\nAuthorization: Bearer {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            token.as_str(),
            body.len()
        ),
        None => format!(
            "GET /api/v1/inventory HTTP/1.1\r\nHost: local\r\nAuthorization: Bearer {}\r\n\r\n",
            token.as_str()
        ),
    };
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    stream.read_to_string(&mut reply).await.unwrap();
    let (headers, body) = reply.split_once("\r\n\r\n").unwrap();
    (
        headers.split_whitespace().nth(1).unwrap().parse().unwrap(),
        serde_json::from_str(body).unwrap(),
    )
}

#[tokio::test]
async fn o1_room_and_web_shop_bypass_worker_and_revoke_on_logout() {
    let (temp, worker, mut active, local, _launcher, sessions, _, round) = fixture(true).await;
    let member = &sessions[0];
    let (player, token) = {
        let room = member.shared.lock().unwrap();
        let owner = room.channels[&member.identity]
            .relay_authority
            .as_ref()
            .unwrap();
        (owner.player().player_id, owner.item_use_token().unwrap())
    };
    let address = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let SocketAddr::V4(addr) = address.local_addr().unwrap() else {
        unreachable!()
    };
    drop(address);
    let shop = web_shop::open(web_shop::Config {
        bind: addr,
        allowed_peers: vec![Ipv4Addr::LOCALHOST],
        max_connections: 4,
        request_timeout_ms: 1000,
        max_body_bytes: 1024,
        session_ttl_seconds: 60,
        unlock_all: true,
    })
    .await
    .unwrap();
    let auth = shop.auth();
    active.web_shop = Some(auth.clone());
    let (stop, stopped) = watch::channel(false);
    let task = tokio::spawn(web_shop::serve_until(shop, worker.service(), stopped));
    let db = Connection::open(temp.db()).unwrap();
    let version = || {
        db.pragma_query_value::<i64, _>(None, "data_version", |row| row.get(0))
            .unwrap()
    };
    let before = version();
    let first = active.issue_web_shop_token(&token, player).await.unwrap();
    let other = active.issue_web_shop_token(&token, player).await.unwrap();
    let expiring = auth
        .issue_until(player, Some(Instant::now() + Duration::from_secs(1)))
        .unwrap();
    let resume = crate::account_worker::tests::pause(&worker.client()).await;
    let empty = json!({"inventory":[],"equipped":[]});
    let equip = Some(r#"{"sku":"test.hat"}"#);
    assert_eq!(http(addr.into(), &first, equip).await.0, 200);
    assert_eq!(http(addr.into(), &other, None).await, (200, empty));
    assert_eq!(
        http(addr.into(), &first, None).await.1["equipped"],
        json!([{"sku_id":"test.hat","slot":"head"}])
    );
    assert_eq!(http(addr.into(), &expiring, equip).await.0, 200);
    assert_eq!(
        member
            .consume_item_in_match(round, 1, QUICK, STACK, 3)
            .await,
        Ok(MatchItemConsumptionOutcome::SessionUnlocked)
    );
    assert_eq!(
        member
            .consume_item_in_match(round, 2, "head", "test.hat", 1)
            .await,
        Err(Error::InvalidInput)
    );
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(http(addr.into(), &expiring, None).await.0, 401);
    assert_eq!(version(), before);
    for table in [
        "player_inventory",
        "player_equipped",
        "match_item_consumptions",
        "matches",
    ] {
        assert_eq!(
            db.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    resume.send(()).unwrap();
    assert!(active.logout_public(token, player).await.unwrap());
    for revoked in [&first, &other] {
        assert_eq!(http(addr.into(), revoked, None).await.0, 401);
    }
    assert_eq!(
        member
            .consume_item_in_match(round, 3, QUICK, STACK, 1)
            .await,
        Err(STALE)
    );
    stop.send_replace(true);
    task.await.unwrap().unwrap();
    drop(sessions);
    local.finish().await.unwrap();
    worker.shutdown().await.unwrap();
}

#[tokio::test]
async fn room_accessories_projection_emits_valid_106_without_changing_empty_baseline_or_110() {
    let (temp, a, _) = {
        let _serial = TEST_SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Temp::new()
    };
    let worker = Worker::open_with_economy(
        temp.db(),
        8,
        Duration::from_secs(3),
        EconomySettings::default(),
    )
    .await
    .unwrap();
    let active = Active::login_test_client(worker.client());
    let shared = player_round_prototype();
    shared.lock().unwrap().public_key = Some(RoomKey {
        id: RoomId(1),
        session: 1,
        generation: 1,
    });
    let peer = Ipv4Addr::LOCALHOST;
    let grant = login_with_busy_retry(&worker.client(), "Alice")
        .await
        .unwrap();
    let issued = active
        .bridge
        .issue(&grant.token, a.player_id, peer)
        .await
        .unwrap();
    let body = login_body(issued.token().expose_secret(), peer);
    issued.delivered();
    let pending = active.bridge.login(&body, peer, 11).await.unwrap();
    let body = channel_body(&pending.player, pending.echo);
    pending.redirected().unwrap();
    let launcher = active.bridge.channel(&body, peer, 22).await.unwrap();
    let owner_a = launcher.relay_authority();

    let mut local = LocalSession::new(worker.client(), 33).unwrap();
    let rows = local.login(&login(&["Bob"]), 60, None).await.unwrap();
    local.redirected(33).unwrap();
    let authorities = local.channel(&channel(&rows), 44).await.unwrap();
    let owner_b = authorities[0].relay_authority();
    let alice_name_len = owner_a.player().display_name.len();
    let bob_name_len = owner_b.player().display_name.len();

    let mut session_a = Session::open_with_authority(
        &shared,
        owner_a.player().wire_id,
        22,
        Some(Ipv4Addr::LOCALHOST),
        Some(owner_a),
    )
    .unwrap();
    let mut session_b = Session::open_with_authority(
        &shared,
        owner_b.player().wire_id,
        44,
        Some(Ipv4Addr::new(127, 0, 0, 2)),
        Some(owner_b),
    )
    .unwrap();
    {
        let mut runtime = shared.lock().unwrap();
        runtime
            .model
            .enter(session_a.identity, session_a.connection, true)
            .unwrap();
        runtime
            .model
            .enter(session_b.identity, session_b.connection, false)
            .unwrap();
    }

    // Empty default produces baseline S->C 106 (no trailing cosmetic entries).
    let expected = kr_wire::kr00967::SlotAccessoryPacket::from_equipped_skus([
        "decoration.CharTE.CharDeco.CharDeco_A0126",
        "decoration.CharTE.BombDeco.Bomb002",
        "decoration.EmoTE.Slot.Slot01_0001",
    ]);
    assert_eq!(expected.slot_decos, vec![(1, 1)]);
    assert_eq!(expected.char_decos, vec![(u32::MAX, 0, 126)]);
    assert_eq!(expected.bomb_decos, vec![(2, 0, 0)]);

    // Set accessories on player A before setup (585) broadcasts 106 to A and B.
    let setup_585 = kr_wire::write_uint(0, kr_wire::Width::U32).unwrap();
    session_a
        .set_accessories(expected.clone(), Some(1))
        .unwrap();
    session_a.packet(585, &setup_585).unwrap();
    session_b.packet(585, &setup_585).unwrap();

    let mut observed_106_sizes = Vec::new();
    let mut observed_110_sizes = Vec::new();
    for (recipient, inbox) in [
        (session_a.identity, &mut session_a.inbox),
        (session_b.identity, &mut session_b.inbox),
    ] {
        while let Ok(batch) = inbox.try_recv() {
            for (_label, reply) in batch.packets {
                if reply.opcode == 106 {
                    assert!(
                        kr_wire::kr00967::PlayerTemplate::is_valid_account_with_accessories(
                            &reply.payload
                        )
                    );
                    let field = |range: std::ops::Range<usize>, width| {
                        kr_wire::read_uint(&reply.payload[range], width).unwrap()
                    };
                    let alice = field(1..5, kr_wire::Width::U32) == u64::from(session_a.identity);
                    assert_eq!(field(5..6, kr_wire::Width::U8), u64::from(alice));
                    if alice {
                        assert_eq!(field(8..12, kr_wire::Width::U32), 1);
                    }
                    observed_106_sizes.push((recipient, reply.payload.len()));
                } else if reply.opcode == 110 {
                    assert_eq!(reply.payload.len(), 6);
                    observed_110_sizes.push(reply.payload.len());
                }
            }
        }
    }
    // Equipped slots (1 slot=3B + 1 char=12B + 1 bomb=12B = +27B) only enlarge A's S->C 106.
    assert!(
        observed_106_sizes
            .iter()
            .filter(|&&(recipient, len)| recipient == session_a.identity
                && len == 190 + 2 * alice_name_len + 27)
            .count()
            == 1
            && observed_106_sizes
                .iter()
                .filter(|&&(recipient, len)| recipient == session_b.identity
                    && len == 190 + 2 * alice_name_len + 27)
                .count()
                == 1,
        "expected projected A S->C 106 for both A and B in {observed_106_sizes:?}"
    );
    // Unequipped player B stays exact zero-profile baseline length for both recipients.
    assert!(
        observed_106_sizes
            .iter()
            .filter(|&&(recipient, len)| recipient == session_a.identity
                && len == 190 + 2 * bob_name_len)
            .count()
            == 1
            && observed_106_sizes
                .iter()
                .filter(|&&(recipient, len)| recipient == session_b.identity
                    && len == 190 + 2 * bob_name_len)
                .count()
                == 1,
        "expected empty B S->C 106 in {observed_106_sizes:?}"
    );
    assert!(!observed_110_sizes.is_empty());

    drop(session_a);
    drop(session_b);
    local.finish().await.unwrap();
    worker.shutdown().await.unwrap();
}

#[tokio::test]
async fn b1_room_projects_pet_and_cosmetics_into_106_428_and_start121() {
    use kr_wire::{Width, kr00967 as wire, read_uint, write_uint};

    let (temp, a, _) = {
        let _serial = TEST_SERIAL
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Temp::new()
    };
    let worker = Worker::open_with_economy(
        temp.db(),
        8,
        Duration::from_secs(3),
        EconomySettings::default(),
    )
    .await
    .unwrap();
    let active = Active::login_test_client(worker.client());
    let shared = player_round_prototype();
    {
        let mut runtime = shared.lock().unwrap();
        runtime.rules.endpoint = crate::rules::EndpointPolicy::LegacyDirect;
        runtime
            .model
            .set_allocation(crate::rules::SlotAllocation::FirstVacant)
            .unwrap();
        let start = runtime
            .bodies
            .get_mut(&crate::room_packets::Template::Start121)
            .unwrap();
        let tail_start = start.len() - 18;
        // Replace the synthetic zero padding with the measured empty pet section.
        start[tail_start + 3..tail_start + 16].copy_from_slice(&[
            0x5a, 0xa5, 0x69, 0x96, 0xca, 0x53, 0x93, 0x96, 0xca, 0x52, 0x8d, 0xa5, 0x69,
        ]);
    }
    let peer = Ipv4Addr::LOCALHOST;
    let grant = login_with_busy_retry(&worker.client(), "Alice")
        .await
        .unwrap();
    let issued = active
        .bridge
        .issue(&grant.token, a.player_id, peer)
        .await
        .unwrap();
    let body = login_body(issued.token().expose_secret(), peer);
    issued.delivered();
    let pending = active.bridge.login(&body, peer, 11).await.unwrap();
    let body = channel_body(&pending.player, pending.echo);
    pending.redirected().unwrap();
    let launcher = active.bridge.channel(&body, peer, 22).await.unwrap();
    let owner_a = launcher.relay_authority();

    let mut local = LocalSession::new(worker.client(), 33).unwrap();
    let rows = local.login(&login(&["Bob"]), 60, None).await.unwrap();
    local.redirected(33).unwrap();
    let authorities = local.channel(&channel(&rows), 44).await.unwrap();
    let owner_b = authorities[0].relay_authority();
    let alice_name = wire::text949x::encode_name(&owner_a.player().display_name).unwrap();

    let mut session_a = Session::open_with_authority(
        &shared,
        owner_a.player().wire_id,
        22,
        Some(Ipv4Addr::LOCALHOST),
        Some(owner_a),
    )
    .unwrap();
    let mut session_b = Session::open_with_authority(
        &shared,
        owner_b.player().wire_id,
        44,
        Some(Ipv4Addr::new(127, 0, 0, 2)),
        Some(owner_b),
    )
    .unwrap();
    let baseline_b = {
        let mut runtime = shared.lock().unwrap();
        runtime
            .model
            .enter(session_a.identity, session_a.connection, true)
            .unwrap();
        runtime
            .model
            .enter(session_b.identity, session_b.connection, false)
            .unwrap();
        runtime
            .player(
                &runtime.model.members[&session_b.identity],
                runtime.model.host,
            )
            .unwrap()
            .payload
    };

    let accessories =
        wire::SlotAccessoryPacket::from_equipped_skus(["decoration.EmoTE.Slot.Slot01_0001"]);
    assert_eq!(accessories.slot_decos, [(1, 1)]);
    let pet =
        wire::PetInfo::from_equipped_skus(["collection.fx.Pet.Pet_001"], &alice_name).unwrap();
    assert_eq!((pet.kind, pet.id), (1, 1));
    session_a
        .set_accessories(accessories.clone(), None)
        .unwrap();
    session_a.set_pet(Some(pet.clone())).unwrap();

    let setup_585 = write_uint(0, Width::U32).unwrap();
    session_a.packet(585, &setup_585).unwrap();
    // Regression guard for r43a: C->S 205 (9B) emitted in Idle before peer setup succeeds cleanly.
    let solo_say = [0x5a, 0xa5, 0x69, 0xa5, 0x68, 0x5a, 0x96, 0xa5, 0x69];
    assert!(
        session_a
            .packet(205, &solo_say)
            .unwrap()
            .start_rejection
            .is_none()
    );
    session_b.packet(585, &setup_585).unwrap();

    for (expected_label, session) in [("own428", &mut session_a), ("peer428", &mut session_b)] {
        let mut slots_106 = Vec::new();
        let mut labels_428 = Vec::new();
        while let Ok(batch) = session.inbox.try_recv() {
            assert!(session.valid(&batch));
            session.finish(&batch).unwrap();
            for (label, reply) in batch.packets {
                if reply.opcode == 106 {
                    let body = &reply.payload;
                    assert!(wire::PlayerTemplate::is_valid_account_with_accessories(
                        body
                    ));
                    let slot = read_uint(&body[..1], Width::U8).unwrap();
                    slots_106.push(slot);
                    if slot == 0 {
                        let profile_len = read_uint(&body[16..20], Width::U32).unwrap() as usize;
                        let suffix = &body[25 + profile_len + alice_name.len()..];
                        assert_eq!(read_uint(&suffix[12..13], Width::U8).unwrap(), 1);
                        let mut tail = &suffix[13..];
                        assert_eq!(wire::PetInfo::decode_blob(&mut tail, true).unwrap(), pet);
                        assert_eq!(
                            wire::SlotAccessoryPacket::decode(&tail[16..]).unwrap(),
                            accessories
                        );
                    } else {
                        assert_eq!(*body, baseline_b);
                    }
                } else if reply.opcode == 428 {
                    let p428 = wire::Pet428Projection::decode(&reply.payload, true).unwrap();
                    assert_eq!(p428.room_slot, 0);
                    assert_eq!(p428.present, 1);
                    assert_eq!(p428.pet.as_ref(), Some(&pet));
                    labels_428.push(label);
                }
            }
        }
        slots_106.sort_unstable();
        assert_eq!(slots_106, [0, 1]);
        assert_eq!(labels_428, [expected_label]);
    }

    // Two-player waiting-room C->S 205 (in_battle=0) relays S->C 425 to setup peers.
    let obs_205 = session_a.packet(205, &solo_say).unwrap();
    assert!(obs_205.start_rejection.is_none());
    while let Ok(batch) = session_b.inbox.try_recv() {
        assert!(session_b.valid(&batch));
        session_b.finish(&batch).unwrap();
        let mut seen_425 = 0;
        for (label, reply) in batch.packets {
            if reply.opcode == wire::PetSay205::S2C_OPCODE {
                assert_eq!(label, "pet_say425");
                assert_eq!(
                    wire::PetSay205::decode(&reply.payload).unwrap(),
                    wire::PetSay205 {
                        in_battle: 0,
                        slot: 0,
                        pet_type: 1,
                        say_action: 0xFFFF,
                        say_index: 0,
                    }
                );
                seen_425 += 1;
            }
        }
        assert_eq!(seen_425, 1);
    }
    assert!(session_a.inbox.try_recv().is_err());

    // Ready B and start round; verify Start121 carries slot 0 Pet_001.
    let mut ready = write_uint(6, Width::U32).unwrap();
    ready.extend([0; 6]);
    ready.extend(write_uint(1, Width::U8).unwrap());
    ready.extend(write_uint(0, Width::U32).unwrap());
    session_b.packet(95, &ready).unwrap();
    let start = session_a.packet(104, &[0; 20]).unwrap();
    assert_eq!(start.start_rejection, None);
    for inbox in [&mut session_a.inbox, &mut session_b.inbox] {
        let mut seen_121 = 0;
        while let Ok(batch) = inbox.try_recv() {
            for (_label, reply) in batch.packets {
                if reply.opcode == 121 {
                    let size = read_uint(&reply.payload[1..5], Width::U32).unwrap() as usize;
                    let tail = &reply.payload[5 + size..];
                    assert_eq!(read_uint(&tail[4..6], Width::U16).unwrap(), 1);
                    let stream_len = read_uint(&tail[6..10], Width::U32).unwrap() as usize;
                    let stream = wire::decode_bytes(&tail[10..10 + stream_len]).unwrap();
                    assert_eq!(stream[0], 0x18);
                    assert_eq!(stream[5], 0);
                    let (slot, mut inner) = stream[6..].split_at(4);
                    assert_eq!(u32::from_le_bytes(slot.try_into().unwrap()), 0);
                    assert_eq!(wire::PetInfo::decode_inner(&mut inner, true).unwrap(), pet);
                    assert!(inner.is_empty());
                    seen_121 += 1;
                }
            }
        }
        assert_eq!(seen_121, 1);
    }

    // Both clients ACK load (99) and reach Phase::Armed; verify in-battle 205 -> 425 relay.
    let mut loading_a = [0; 23];
    loading_a[8..10].copy_from_slice(&write_uint(9001, Width::U16).unwrap());
    let mut loading_b = [0; 23];
    loading_b[8..10].copy_from_slice(&write_uint(9002, Width::U16).unwrap());
    let _ = session_a.packet(99, &loading_a).unwrap();
    let _ = session_b.packet(99, &loading_b).unwrap();
    while session_a.inbox.try_recv().is_ok() {}
    while session_b.inbox.try_recv().is_ok() {}
    let battle_say = wire::PetSay205 {
        in_battle: 1,
        slot: 7,
        pet_type: 1,
        say_action: 4,
        say_index: 2,
    }
    .encode()
    .unwrap();
    let _ = session_a.packet(205, &battle_say).unwrap();
    let mut seen_battle_425 = 0;
    while let Ok(batch) = session_b.inbox.try_recv() {
        for (label, reply) in batch.packets {
            if reply.opcode == wire::PetSay205::S2C_OPCODE {
                assert_eq!(label, "pet_say425");
                assert_eq!(
                    wire::PetSay205::decode(&reply.payload).unwrap(),
                    wire::PetSay205 {
                        in_battle: 1,
                        slot: 0,
                        pet_type: 1,
                        say_action: 4,
                        say_index: 2,
                    }
                );
                seen_battle_425 += 1;
            }
        }
    }
    assert_eq!(seen_battle_425, 1);
    assert!(session_a.inbox.try_recv().is_err());

    drop(session_a);
    drop(session_b);
    local.finish().await.unwrap();
    worker.shutdown().await.unwrap();
}
