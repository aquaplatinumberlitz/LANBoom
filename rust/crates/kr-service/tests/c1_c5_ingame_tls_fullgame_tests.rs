//! Public-listener integration tests using a pinned KR diagnostic profile.
//! Set KR_CF4_TEST_PROFILE to a TLS account profile with a Monster map. The
//! profile's read-only fixture pins are reused; all writable state is scratch.
use kr_service::{
    accounts::{Admin, ItemGrant, ShopCatalog, ShopCategory, ShopItem, Store},
    platform::provision_private_dir,
};
use kr_tunnel::prelogin;
use kr_wire::{
    HEADER_LEN, Width,
    kr00967::{self as wire, custom_map::*},
    read_uint, write_uint,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    net::{Ipv4Addr, SocketAddr, TcpListener, UdpSocket},
    path::PathBuf,
    time::Duration,
};
use tokio::{task::JoinHandle, time::timeout};

const PASSWORD: &[u8] = b"cf4-test-account-pass";
const ADMIN: Admin<'static> = Admin {
    actor: "cf4-wire-test",
    reason: "scratch listener fixture",
};

static TLS_SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Self {
        let path = fs::canonicalize(std::env::temp_dir())
            .unwrap()
            .join(format!("kr-cf4-{:016x}", getrandom::u64().unwrap()));
        provision_private_dir(&path).unwrap();
        Self(path)
    }

    fn write(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&path).unwrap().write_all(data).unwrap();
        path
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct TestServer {
    task: JoinHandle<std::io::Result<()>>,
    endpoint: quinn::Endpoint,
    tls: SocketAddr,
    login: u16,
    channel: u16,
    root: Scratch,
}

impl TestServer {
    async fn start(social: bool, maps: bool) -> Option<Self> {
        Self::start_with(social, maps, false).await
    }

    async fn start_with(social: bool, maps: bool, wave2_full: bool) -> Option<Self> {
        let Some(path) = std::env::var_os("KR_CF4_TEST_PROFILE") else {
            eprintln!("set KR_CF4_TEST_PROFILE to run the fixture-backed TLS scenario");
            return None;
        };
        let bytes = fs::read(path).unwrap();
        let mut profile: Value = serde_json::from_slice(&bytes).unwrap();
        let root = Scratch::new();
        let db = root.write("accounts.sqlite", b"");
        let mut store = Store::open(&db).unwrap();
        let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs() as i64;
        for (login, name) in [("AlphaOne", "Alpha01"), ("BetaTwo", "Beta02")] {
            let player = store
                .create_account(&ADMIN, login, name, PASSWORD, now)
                .unwrap();
            if social {
                let grant = ItemGrant::Permanent;
                store
                    .admin_grant_item(
                        &ADMIN,
                        player.player_id,
                        "collection.fx.Pet.Pet_001",
                        grant,
                        1,
                        "cf4-pet",
                        now,
                    )
                    .unwrap();
                store
                    .equip_item(
                        player.player_id,
                        &ShopCatalog {
                            items: vec![ShopItem {
                                sku_id: "collection.fx.Pet.Pet_001".into(),
                                category: ShopCategory::Decoration,
                                price_lucci: 0,
                                grant,
                                equip_slot: Some("pet".into()),
                                enabled: true,
                            }],
                        },
                        "collection.fx.Pet.Pet_001",
                        "pet",
                        now,
                    )
                    .unwrap();
            }
        }
        drop(store);

        profile["bind"] = json!(Ipv4Addr::LOCALHOST);
        profile["allowed_peers"] = json!([Ipv4Addr::LOCALHOST]);
        profile.as_object_mut().unwrap().remove("network_scope");
        assert!(profile.get("udp_relay").is_none_or(Value::is_null));
        let mut tcp = Vec::new();
        let original = profile["ports"].as_array().unwrap().clone();
        let ports: Vec<u16> = original
            .iter()
            .map(|_| {
                let reserve = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
                let port = reserve.local_addr().unwrap().port();
                tcp.push(reserve);
                port
            })
            .collect();
        let replace = |old: &Value| ports[original.iter().position(|port| port == old).unwrap()];
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let relay = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let tls = udp.local_addr().unwrap();
        if let Some(relay_config) = profile.get_mut("authenticated_relay") {
            let address = json!(relay.local_addr().unwrap());
            relay_config["bind"] = address.clone();
            relay_config["advertise"] = address;
        }

        let two = &mut profile["diagnostic_two_lobby"];
        let login = replace(&two["login_port"]);
        let channel = replace(&two["channel_port"]);
        let ordered_ports: Vec<_> = [login, channel]
            .into_iter()
            .chain(
                ports
                    .iter()
                    .copied()
                    .filter(|port| *port != login && *port != channel),
            )
            .collect();
        two["login_port"] = json!(login);
        two["channel_port"] = json!(channel);
        for field in ["wcp_ports", "login_candidate_ports"] {
            if let Some(values) = two[field].as_array() {
                two[field] = json!(values.iter().map(replace).collect::<Vec<_>>());
            }
        }
        for actor in two["actors"].as_array_mut().unwrap() {
            actor["peer"] = json!(Ipv4Addr::LOCALHOST);
            actor.as_object_mut().unwrap().remove("reported_login_ipv4");
        }
        two["fixed_room"]["c2_c3"] = json!({
            "utilities": true, "selected_mode": true, "solo_start": true,
        });
        let account = &mut two["account_admission"];
        account["database"] = json!(db);
        account["launch_socket"] = json!(root.0.join("launch.sock"));
        account["persist_character"] = json!(false);
        account["persist_matches"] = json!(false);
        for key in [
            "public_launcher",
            "web_shop",
            "f4_extended_policy",
            "f5_social_policy",
            "f6_events_policy",
            "f7_custom_map_policy",
            "f4_shop_ssi1_dir",
            "emit_f4_profile_23",
            "emit_f4_shop_20_reply",
            "allow_f4_shop_521_746",
        ] {
            account.as_object_mut().unwrap().remove(key);
        }
        // Running with B4 enabled also tests precedence over its 268 probes.
        account["enable_b4_live_probe"] = json!(maps);
        if social {
            let policy_bytes: &[u8] = if wave2_full {
                br#"{
                "whisper": true, "guild_chat": true,
                "megaphone": {"global": true, "channel": true, "cooldown_seconds": 2, "window_seconds": 60, "quota": 8},
                "note_inbox_cap": 10, "couple": true,
                "plaza_zones": {"square":{"max_occupants":8,"seats":0}}
            }"#
            } else {
                br#"{
                "whisper": false, "guild_chat": true, "megaphone": null,
                "note_inbox_cap": null, "couple": false,
                "plaza_zones": {"square":{"max_occupants":4,"seats":0}}
            }"#
            };
            let policy = root.write("social.json", policy_bytes);
            account["f5_social_policy"] = json!(policy);
            if wave2_full {
                account["unlock_all_catalog"] = json!(true);
            }
        }
        if maps {
            let policy = root.write(
                "maps.json",
                br#"{
                "enabled": true, "max_maps_per_owner": 2, "max_payload_bytes": 8192
            }"#,
            );
            account["f7_custom_map_policy"] = json!(policy);
        }
        let (cert, key) = kr_tunnel::launch_tls::generate_identity().unwrap();
        account["prelogin_tls"] = json!({
            "bind": tls,
            "certificate": {
                "path": root.write("tls.der", &cert),
                "bytes": cert.len(),
                "sha256": Sha256::digest(&cert).iter().map(|byte| format!("{byte:02x}")).collect::<String>(),
            },
            "private_key": root.write("tls.key", &key),
            "max_connections": 4,
            "max_unauthenticated": 4,
            "max_per_ip": 4,
            "prelogin_seconds": 30,
            "session_ttl_seconds": 120,
            "session_idle_seconds": 60,
        });
        profile["ports"] = json!(ordered_ports);
        let cfg = root.write("profile.json", &serde_json::to_vec(&profile).unwrap());
        let validated = kr_service::load_config(&cfg).unwrap();
        drop((tcp, udp, relay));
        let mut endpoint = quinn::Endpoint::client((Ipv4Addr::LOCALHOST, 0).into()).unwrap();
        endpoint.set_default_client_config(prelogin::client_config(cert).unwrap());
        let out = root.0.clone();
        let heartbeat = out.join("owner");
        prelogin::heartbeat::publish(&heartbeat, 1).unwrap();
        let task = tokio::spawn(async move {
            kr_service::serve_owned(validated, &out, Some(&heartbeat)).await
        });
        timeout(Duration::from_secs(5), async {
            loop {
                if fs::read(root.0.join("service-state.json"))
                    .ok()
                    .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                    .is_some_and(|state| state["ready"] == true)
                {
                    break;
                }
                assert!(!task.is_finished(), "service startup failed");
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        Some(Self {
            task,
            endpoint,
            tls,
            login,
            channel,
            root,
        })
    }

    async fn connect(&self, login: &str) -> Client {
        let connection = prelogin::connect(&self.endpoint, self.tls).await.unwrap();
        let mut auth = Stream::open(&connection, self.login).await;
        auth.send(1, &credentials(login)).await;
        let auth_body = auth.expect(4).await;
        let (claims, echo) = channel_claim(&auth_body);
        auth.send(9, &[0; 8]).await;
        auth.expect(15).await;
        auth.expect(62).await;
        auth.send(5, &[0; 9]).await;
        auth.expect(7).await;
        auth.send.finish().unwrap();
        let mut primary = Stream::open(&connection, self.channel).await;
        primary.send(6, &claims).await;
        primary.expect(17).await;
        primary.send(67, &uint(0, Width::U16)).await;
        for opcode in [241, 91, 14, 291] {
            primary.expect(opcode).await;
        }
        Client {
            connection,
            primary,
            claims,
            echo,
        }
    }

    async fn finish(self) {
        self.endpoint.close(0u8.into(), b"test complete");
        self.root.write("owner.cancel", b"");
        timeout(Duration::from_secs(8), self.task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}

fn uint(value: u64, width: Width) -> Vec<u8> {
    write_uint(value, width).unwrap()
}

fn text_field(bytes: &[u8]) -> Vec<u8> {
    let mut field = uint(bytes.len() as u64, Width::U16);
    field.extend(wire::encode_bytes(bytes).unwrap());
    field
}

fn credentials(login: &str) -> Vec<u8> {
    let mut body = uint(0, Width::U8);
    body.extend(uint(1, Width::U8));
    for (bytes, key) in [(login.as_bytes(), 0x11223344), (PASSWORD, 0x44332211)] {
        body.extend(uint(bytes.len() as u64, Width::U16));
        body.extend(kr_wire::crypt(bytes, key, false));
    }
    body.extend([0; 16]);
    body.extend(uint(0, Width::U32));
    body.extend(uint(0x0200007f, Width::U32));
    body.extend(uint(0, Width::U8));
    body
}

fn channel_claim(auth: &[u8]) -> (Vec<u8>, u32) {
    let id = read_uint(&auth[25..29], Width::U32).unwrap();
    let n = read_uint(&auth[29..31], Width::U16).unwrap() as usize;
    let echo = read_uint(&auth[86 + n..90 + n], Width::U32).unwrap();
    let mut out = uint(1, Width::U8);
    out.extend(uint(255, Width::U8));
    out.extend_from_slice(&auth[29..31 + n]);
    out.extend(uint(id, Width::U32));
    out.extend(uint(echo, Width::U32));
    out.extend(uint(1, Width::U64));
    for (value, width) in [
        (0, Width::U8),
        (0, Width::U8),
        (1, Width::U8),
        (0, Width::U32),
        (0, Width::U32),
        (0, Width::U8),
        (0, Width::U32),
    ] {
        out.extend(uint(value, width));
    }
    (out, echo as u32)
}

struct Stream {
    send: quinn::SendStream,
    recv: quinn::RecvStream,
    tx: u32,
    rx: u32,
}
impl Stream {
    async fn open(connection: &quinn::Connection, port: u16) -> Self {
        let (send, mut recv) = prelogin::open(connection, port).await.unwrap();
        timeout(Duration::from_secs(3), recv.read_exact(&mut [0; 15]))
            .await
            .unwrap()
            .unwrap();
        Self {
            send,
            recv,
            tx: 40,
            rx: 43,
        }
    }

    async fn write(&mut self, frame: Vec<u8>) {
        self.send.write_all(&frame).await.unwrap();
        self.tx += 3;
    }

    async fn send(&mut self, opcode: u32, body: &[u8]) {
        self.write(wire::encode(opcode, body, self.tx).unwrap())
            .await;
    }

    async fn receive(&mut self) -> (u32, u32, kr_wire::Packet) {
        timeout(Duration::from_secs(4), async {
            let mut header = [0u8; HEADER_LEN];
            self.recv.read_exact(&mut header).await.unwrap();
            let field = |at| u32::from_le_bytes(header[at..at + 4].try_into().unwrap());
            let n = field(13) as usize;
            assert!(n <= kr_wire::MAX_FRAME_LEN - kr_wire::FRAME_OVERHEAD);
            let mut bytes = header.to_vec();
            bytes.resize(kr_wire::FRAME_OVERHEAD + n, 0);
            self.recv
                .read_exact(&mut bytes[HEADER_LEN..])
                .await
                .unwrap();
            let packet = kr_wire::decode(&bytes, self.rx).unwrap();
            self.rx += 3;
            (field(1), field(9), packet)
        })
        .await
        .unwrap()
    }

    async fn expect(&mut self, opcode: u32) -> Vec<u8> {
        let (_, _, packet) = self.receive().await;
        assert_eq!(packet.opcode, opcode);
        packet.payload
    }

    async fn await_primary(&mut self, opcode: u32) -> Vec<u8> {
        for _ in 0..16 {
            let (_, _, packet) = self.receive().await;
            if packet.opcode == opcode {
                return packet.payload;
            }
            assert!(
                matches!(packet.opcode, 28 | 69 | 74 | 90 | 91 | 730),
                "unexpected primary opcode {}",
                packet.opcode
            );
        }
        panic!("primary opcode {opcode} absent");
    }

    async fn map(&mut self, request: CustomMapRequest) -> CustomMapReply {
        self.write(
            wire::encode_object(268, request.subtype(), &request.encode().unwrap(), self.tx)
                .unwrap(),
        )
        .await;
        for _ in 0..8 {
            let (mode, subtype, packet) = self.receive().await;
            if packet.opcode == 666 {
                return CustomMapReply::decode(mode, subtype, &packet.payload).unwrap();
            }
            assert!(matches!(packet.opcode, 69 | 90 | 91 | 730));
        }
        panic!("missing 666 reply");
    }
}

struct Client {
    connection: quinn::Connection,
    primary: Stream,
    claims: Vec<u8>,
    echo: u32,
}
impl Client {
    async fn square(&mut self, port: u16, foreign: Option<&[u8]>, shortcut: bool) -> (Stream, u16) {
        if shortcut {
            self.primary.send(18, &text_field(b"!square")).await;
        } else {
            self.primary.send(wire::PlazaEnter::OPCODE, &[]).await;
        }
        let reply = self.primary.await_primary(wire::PlazaConnect::OPCODE).await;
        let wire::PlazaConnect::Endpoint(endpoint) = wire::PlazaConnect::decode(&reply).unwrap()
        else {
            panic!("no Square endpoint");
        };
        assert_eq!(endpoint.ip_u32.to_be_bytes(), Ipv4Addr::LOCALHOST.octets());
        assert_eq!(endpoint.port_u16, port);
        if let Some(claims) = foreign {
            let mut wrong = Stream::open(&self.connection, port).await;
            wrong.send(6, claims).await;
            assert!(matches!(
                timeout(Duration::from_secs(3), wrong.recv.read(&mut [0; 1]))
                    .await
                    .unwrap(),
                Ok(None) | Err(quinn::ReadError::Reset(_)),
            ));
        }
        let mut square = Stream::open(&self.connection, port).await;
        square.send(6, &self.claims).await;
        assert_eq!(
            wire::PlazaStage::decode(&square.expect(103).await).unwrap(),
            wire::PlazaStage::Square
        );
        assert_eq!(square.expect(78).await, uint(0, Width::U32));
        square.send(89, &[]).await;
        square.send(638, &[]).await;
        square.send(641, &[]).await;
        square.send(649, &[]).await;
        square.send(647, &[]).await;
        let map = wire::PlazaMap::decode(&square.expect(495).await).unwrap();
        assert_eq!(
            (map.map.as_str(), map.theme.as_str()),
            ("LobbySquare01", "Square")
        );
        let rows = wire::PlazaActors::decode(&square.expect(496).await).unwrap();
        for actor in &rows.0 {
            assert_eq!(actor.y, 940);
            assert!(actor.profile.stream().len() >= 110);
        }
        let slot = rows.0.last().unwrap().square_slot;
        for _ in &rows.0 {
            let _ = wire::PlazaCosmetics::decode(&square.expect(503).await, true, false).unwrap();
        }
        square.send(648, &[]).await;
        (square, slot)
    }
}

#[tokio::test]
async fn guild_invites_and_square_deliveries_reach_the_correct_streams() {
    let _serial = TLS_SERIAL.lock().await;
    let Some(server) = TestServer::start(true, false).await else {
        return;
    };
    let mut a = server.connect("AlphaOne").await;
    let mut b = server.connect("BetaTwo").await;
    let create = wire::GuildCreate {
        local_name: "Alpha01".into(),
        guild_name: "CookieClub".into(),
        password: String::new(),
        reserved_empty: String::new(),
        introduction: "Guild fixture".into(),
        minimum_level: 1,
    };
    a.primary
        .send(wire::GuildCreate::OPCODE, &create.encode().unwrap())
        .await;
    let reply = a
        .primary
        .await_primary(wire::GuildCreateResult::OPCODE)
        .await;
    let wire::GuildCreateResult::Created { guild, .. } =
        wire::GuildCreateResult::decode(&reply).unwrap()
    else {
        panic!("guild creation failed");
    };
    assert_eq!(guild.guild_name, create.guild_name);
    let invite = wire::GuildInviteRequest {
        local_name: "Alpha01".into(),
        target_name: "Beta02".into(),
        guild_key: guild.guild_key,
        local_key_160: 0,
    };
    a.primary
        .send(wire::GuildInviteRequest::OPCODE, &invite.encode().unwrap())
        .await;
    let reply = b.primary.await_primary(wire::GuildInvite::OPCODE).await;
    let invite = wire::GuildInvite::decode(&reply).unwrap();
    assert_eq!(invite.first_number, guild.guild_key);
    assert_eq!(
        (invite.first.as_str(), invite.third.as_str()),
        ("Alpha01", "Beta02")
    );
    let answer = wire::GuildInviteAnswer {
        accepted: true,
        invitee_name: invite.third,
        inviter_name: invite.first,
    };
    b.primary
        .send(wire::GuildInviteAnswer::OPCODE, &answer.encode().unwrap())
        .await;
    let reply = b.primary.await_primary(wire::GuildOverview::OPCODE).await;
    let membership = wire::GuildOverview::decode(&reply).unwrap().record.unwrap();
    assert_eq!(
        (membership.guild_key, membership.member_total),
        (guild.guild_key, 2)
    );

    let (mut square_a, slot_a) = a.square(server.channel, Some(&b.claims), false).await;
    let (mut square_b, slot_b) = b.square(server.channel, None, true).await;
    let arrived = wire::PlazaActor::decode(&square_a.expect(498).await).unwrap();
    assert_eq!(arrived.square_slot, slot_b);
    assert_eq!(
        wire::PlazaCosmetics::decode(&square_a.expect(503).await, true, false)
            .unwrap()
            .slot,
        slot_b
    );
    let movement = wire::PlazaMove {
        slot: slot_a,
        action: 1,
        x: 40,
        y: 80,
    };
    square_a.send(654, &movement.encode().unwrap()).await;
    let updates = wire::PlazaMovements::decode(&square_b.expect(500).await).unwrap();
    assert_eq!(
        (updates.0[0].slot, updates.0[0].x, updates.0[0].y),
        (slot_a as i16, 40, 80)
    );
    let packed = wire::PlazaPosition {
        actor_action: u32::from(slot_a) | (22 << 16),
        coords: 120 | (160 << 16),
    };
    let packed = packed.encode().unwrap();
    square_a.send(653, &packed).await;
    square_a.send(653, &packed).await;
    let updates = wire::PlazaMovements::decode(&square_b.expect(500).await).unwrap();
    assert_eq!(
        (
            updates.0[0].slot,
            updates.0[0].action,
            updates.0[0].x,
            updates.0[0].y
        ),
        (slot_a as i16, 22, 120, 160)
    );

    let state = wire::PlazaStateRequest {
        slot: slot_a,
        state: 1,
    };
    square_a.send(655, &state.encode().unwrap()).await;
    let update = wire::PlazaActorState::decode(&square_b.expect(502).await).unwrap();
    assert_eq!((update.slot, update.state), (slot_a, 1));

    square_a.send(715, &[]).await;
    square_a.send(18, &text_field(b"Hello Square")).await;
    for square in [&mut square_a, &mut square_b] {
        let mut expected = text_field(b"Alpha01 : Hello Square");
        expected.extend(uint(0, Width::U8));
        assert_eq!(square.expect(28).await, expected);
        let bubble = wire::PlazaChatBubble::decode(&square.expect(421).await, false).unwrap();
        assert_eq!(bubble.line, "Alpha01 : Hello Square");
    }

    let leave = wire::PlazaLeave {
        selector: 0,
        local_key: a.echo,
    };
    square_a.send(690, &leave.encode().unwrap()).await;
    let left = wire::PlazaActorLeave::decode(&square_b.expect(499).await).unwrap();
    assert_eq!(left.square_slot, slot_a);
    assert_eq!(
        wire::PlazaStage::decode(&a.primary.await_primary(103).await).unwrap(),
        wire::PlazaStage::Lobby
    );
    a.primary.send(86, &[]).await;
    a.primary.await_primary(241).await;
    a.primary.await_primary(91).await;

    square_b.send.finish().unwrap();
    assert_eq!(
        wire::PlazaStage::decode(&b.primary.await_primary(103).await).unwrap(),
        wire::PlazaStage::Lobby
    );
    let late_leave = wire::PlazaLeave {
        selector: 0,
        local_key: b.echo,
    };
    let mut exit_notice = uint(1, Width::U8);
    exit_notice.extend(uint(5, Width::U8));
    b.primary.send(79, &exit_notice).await;
    b.primary.send(690, &late_leave.encode().unwrap()).await;
    b.primary.send(86, &[]).await;
    b.primary.await_primary(241).await;
    b.primary.await_primary(91).await;
    for client in [&mut a, &mut b] {
        client.primary.send(528, &[]).await;
        client.primary.await_primary(238).await;
    }
    server.finish().await;
}

#[tokio::test]
async fn custom_map_objects_round_trip_then_monster_starts_with_one_player() {
    let _serial = TLS_SERIAL.lock().await;
    let Some(server) = TestServer::start(false, true).await else {
        return;
    };
    let mut player = server.connect("AlphaOne").await;
    let lobby = &mut player.primary;
    let data = serde_json::to_vec_pretty(&json!({
        "schema": CUSTOM_MAP_SCHEMA, "width": 15, "height": 13,
        "tiles": vec![0; 195], "spawns": [[0, 0], [14, 12]],
    }))
    .unwrap();
    assert!(
        data.len() > 512,
        "test must exercise the widened map reader"
    );
    let publish = CustomMapRequest::PublishSlot {
        publish: CustomMapPublish {
            arg: 0,
            name: b"CookieMap".to_vec(),
            slot: 0,
            key: 0,
            map: CustomMapBlob(data.clone()),
        },
    };
    let CustomMapReply::Publish { entry, .. } = lobby.map(publish).await else {
        panic!("missing publish receipt");
    };
    assert_ne!(entry.id, 0);
    assert_eq!(entry.creator, b"Alpha01");
    let id = entry.id;
    let CustomMapReply::NewMaps { page } = lobby
        .map(CustomMapRequest::NewMaps { page: 0, sort: 0 })
        .await
    else {
        panic!("missing map listing");
    };
    assert_eq!(page.entries.0, [entry]);
    let CustomMapReply::Load { load } = lobby
        .map(CustomMapRequest::Load {
            load: CustomMapLoad {
                query: b"CookieMap".to_vec(),
                is_kind_1: true,
                key: id,
            },
        })
        .await
    else {
        panic!("missing saved map");
    };
    assert_eq!((load.key, load.map.0), (id, data));
    let CustomMapReply::MyPc { slots, .. } = lobby
        .map(CustomMapRequest::MyPc {
            query: Vec::new(),
            arg: 0,
            slots: CustomMapSlots(vec![0, 1]),
        })
        .await
    else {
        panic!("missing MyPc reply");
    };
    assert_eq!(
        slots
            .0
            .iter()
            .map(|row| (row.slot, row.key))
            .collect::<Vec<_>>(),
        [(0, id)]
    );
    assert!(
        matches!(lobby.map(CustomMapRequest::Festa {}).await, CustomMapReply::Festa {entries, indexes} if entries.0.is_empty() && indexes.0.is_empty())
    );

    let mut create = text_field(b"MonsterSolo");
    create.extend(uint(0, Width::U16));
    for field in [14, 0, 5, 8191, 0, 0, 0, u32::MAX, 0, 0, 0, 0] {
        create.extend(uint(u64::from(field), Width::U32));
    }
    for _ in 0..4 {
        create.extend(uint(0, Width::U8));
    }
    lobby.send(81, &create).await;
    lobby.await_primary(86).await;
    lobby.send(585, &uint(0, Width::U32)).await;
    loop {
        let (_, _, packet) = lobby.receive().await;
        if packet.opcode == 117 {
            break;
        }
        assert!(matches!(packet.opcode, 90 | 91 | 106 | 110 | 238));
    }
    let CustomMapReply::MyPc {
        slots: room_slots, ..
    } = lobby
        .map(CustomMapRequest::MyPc {
            query: Vec::new(),
            arg: 0,
            slots: CustomMapSlots(vec![0, 1]),
        })
        .await
    else {
        panic!("missing room MyPc reply");
    };
    assert_eq!(room_slots.0[0].key, id);
    lobby.send(104, &[0; 20]).await;
    lobby.expect(582).await;
    let started = lobby.expect(121).await;
    assert_eq!(wire::start121_characters(&started).unwrap().len(), 1);
    assert_eq!(wire::start121_map(&started).unwrap().1, b"MonWarsBBR");
    server.finish().await;
}

#[tokio::test]
async fn wave2b_multizone_plaza_couple_guild_and_megaphone_live_tls() {
    let _serial = TLS_SERIAL.lock().await;
    let Some(server) = TestServer::start_with(true, false, true).await else {
        return;
    };
    let mut a = server.connect("AlphaOne").await;
    let mut b = server.connect("BetaTwo").await;

    // 1. Advanced Guild: 629 create -> 612 (455) & 619 (456) TÌM HỘI -> 616 (461) -> 615 (463) -> 614 (472) & 624 (468)
    let create = wire::GuildSimpleCreate {
        local_name: "Alpha01".into(),
        guild_name: "WaveTwoGuild".into(),
    };
    a.primary
        .send(wire::GuildSimpleCreate::OPCODE, &create.encode().unwrap())
        .await;
    let wire::GuildCreateResult::Created { guild, .. } = wire::GuildCreateResult::decode(
        &a.primary
            .await_primary(wire::GuildCreateResult::OPCODE)
            .await,
    )
    .unwrap() else {
        panic!("629 guild create failed");
    };

    let browse_req = wire::GuildBrowseRequest {
        requester_name: "Beta02".into(),
        offset: 0,
        filter_public: 0,
        aux_flag: 0,
    };
    b.primary
        .send(
            wire::GuildBrowseRequest::OPCODE,
            &browse_req.encode().unwrap(),
        )
        .await;
    let browse = wire::GuildBrowsePage::decode(
        &b.primary.await_primary(wire::GuildBrowsePage::OPCODE).await,
    )
    .unwrap();
    assert_eq!(browse.total_count, 1);
    assert_eq!(browse.rows[0].guild_name, "WaveTwoGuild");

    let kw_req = wire::GuildKeywordSearchRequest {
        requester_name: "Beta02".into(),
        keyword: "WaveTwo".into(),
        offset: 0,
    };
    b.primary
        .send(
            wire::GuildKeywordSearchRequest::OPCODE,
            &kw_req.encode().unwrap(),
        )
        .await;
    let kw = wire::GuildKeywordSearchPage::decode(
        &b.primary
            .await_primary(wire::GuildKeywordSearchPage::OPCODE)
            .await,
    )
    .unwrap();
    assert_eq!(kw.0.len(), 1);

    let join_req = wire::GuildJoin {
        local_name: "Beta02".into(),
        guild_key: guild.guild_key,
    };
    b.primary
        .send(wire::GuildJoin::OPCODE, &join_req.encode().unwrap())
        .await;
    let join_ack = wire::GuildJoinResult::decode(
        &b.primary.await_primary(wire::GuildJoinResult::OPCODE).await,
    )
    .unwrap();
    assert_eq!(join_ack.code, 2);

    let approve = wire::GuildMemberAction::ApproveApplicants {
        guild_key: guild.guild_key,
        applicants: vec!["Beta02".into()],
    };
    a.primary
        .send(wire::GuildMemberAction::OPCODE, &approve.encode().unwrap())
        .await;
    let act_ack = wire::GuildActionResult::decode(
        &a.primary
            .await_primary(wire::GuildActionResult::OPCODE)
            .await,
    )
    .unwrap();
    assert_eq!((act_ack.action_type, act_ack.ok), (0, 1));
    assert_eq!(
        wire::GuildJoinResult::decode(
            &b.primary.await_primary(wire::GuildJoinResult::OPCODE).await,
        )
        .unwrap()
        .code,
        1
    );
    b.primary.await_primary(wire::GuildOverview::OPCODE).await;

    let notice_write = wire::GuildPostCommand::WriteBbs {
        guild_key: guild.guild_key,
        title: "NoticeTitle".into(),
        body: "Live TLS Notice".into(),
    };
    a.primary
        .send(
            wire::GuildPostCommand::OPCODE,
            &notice_write.encode().unwrap(),
        )
        .await;
    assert_eq!(
        wire::GuildPostAck::decode(&a.primary.await_primary(wire::GuildPostAck::OPCODE).await)
            .unwrap()
            .ok,
        1
    );
    let notice_req = wire::GuildNoticeListRequest {
        requester_name: "Beta02".into(),
        guild_key: guild.guild_key,
    };
    b.primary
        .send(
            wire::GuildNoticeListRequest::OPCODE,
            &notice_req.encode().unwrap(),
        )
        .await;
    let notices = wire::GuildNoticeList::decode(
        &b.primary.await_primary(wire::GuildNoticeList::OPCODE).await,
    )
    .unwrap();
    assert_eq!(notices.0[0].author, "NoticeTitle");
    assert_eq!(notices.0[0].date, "Live TLS Notice");

    // 2. Couple System: 551 -> 280 -> 553 -> 281 (grade=Some(1)) -> 559 -> 284 -> 519(kind=7)
    let propose = wire::CouplePropose {
        local_index: 0,
        ring_key: 50_001,
        target: "Beta02".into(),
        message: "Live Couple".into(),
        extra: None,
    };
    a.primary
        .send(wire::CouplePropose::OPCODE, &propose.encode().unwrap())
        .await;
    let prop_280 =
        wire::CoupleProposal::decode(&b.primary.await_primary(wire::CoupleProposal::OPCODE).await)
            .unwrap();
    assert_eq!(prop_280.proposer, "Alpha01");
    b.primary
        .send(
            wire::CoupleAnswer::OPCODE,
            &wire::CoupleAnswer {
                local_index: 0,
                accepted: true,
                extra: None,
            }
            .encode()
            .unwrap(),
        )
        .await;
    for client in [&mut a, &mut b] {
        let res = wire::CoupleResult::decode(
            &client
                .primary
                .await_primary(wire::CoupleResult::OPCODE)
                .await,
        )
        .unwrap();
        assert_eq!(
            (res.result, res.grade),
            (wire::CoupleResult::PAIRED, Some(1))
        );
        client
            .primary
            .await_primary(wire::CoupleStatus::OPCODE)
            .await;
    }
    a.primary
        .send(
            wire::CoupleBreakup::OPCODE,
            &wire::CoupleBreakup { local_index: 0 }.encode().unwrap(),
        )
        .await;
    for client in [&mut a, &mut b] {
        client
            .primary
            .await_primary(wire::CoupleBroken::OPCODE)
            .await;
    }
    a.primary
        .send(
            wire::CouplePostBreakup519::OPCODE,
            &wire::CouplePostBreakup519 {
                local_index: 0,
                kind: 7,
                item_id: 0,
                text: String::new(),
                tail_flags: None,
            }
            .encode()
            .unwrap(),
        )
        .await;
    a.primary.await_primary(wire::CoupleStatus::OPCODE).await;

    // 3. Megaphone: 76 -> 730(sub=5) + 74
    let shout = wire::f5_choco_commands::SpeakerClassic76 {
        local_index: 0,
        speaker_kind: 1,
        color_r: 0,
        color_g: 0,
        lines: vec!["Hello Megaphone TLS".into()],
    };
    a.primary
        .send(
            wire::f5_choco_commands::SpeakerClassic76::OPCODE,
            &shout.encode().unwrap(),
        )
        .await;
    let banner_b = wire::f5_choco_commands::MegaphoneBanner74::decode(
        &b.primary
            .await_primary(wire::f5_choco_commands::MegaphoneBanner74::OPCODE)
            .await,
    )
    .unwrap();
    assert_eq!(banner_b.message, "Hello Megaphone TLS");

    // 4. Multi-Zone Plaza + In-Plaza MyPage (69) & Shop (573 -> 297 -> 109 -> 20 -> 109(0) -> 103(20))
    let (mut square_a, slot_a) = a.square(server.channel, None, false).await;
    let (mut square_b, _slot_b) = b.square(server.channel, None, true).await;
    let _ = square_a.expect(498).await;
    let _ = square_a.expect(503).await;

    // Walk Alpha01 onto orange CAFE arrow -> LobbyCaffe01
    let cafe_pos = wire::PlazaPosition {
        actor_action: u32::from(slot_a),
        coords: 940 | (780 << 16),
    };
    square_a.send(653, &cafe_pos.encode().unwrap()).await;
    assert_eq!(
        wire::PlazaActorLeave::decode(&square_b.expect(499).await)
            .unwrap()
            .square_slot,
        slot_a
    );
    assert_eq!(
        wire::PlazaMap::decode(&square_a.expect(495).await)
            .unwrap()
            .map,
        "LobbyCaffe01"
    );
    let cafe_actors = wire::PlazaActors::decode(&square_a.expect(496).await).unwrap();
    assert_eq!(cafe_actors.0.len(), 1);
    let _ = square_a.expect(503).await;
    square_a.send(648, &[]).await;

    // Open MyPage (69) inside LobbyCaffe01
    let mut mp69 = text_field(b"Alpha01");
    mp69.extend(uint(1, Width::U8));
    mp69.extend(uint(0, Width::U8));
    square_a.send(69, &mp69).await;
    square_a.expect(69).await;
    square_a.expect(70).await;
    square_a.expect(279).await;

    // Open Shop (573 -> 297 -> 109 -> 20) & return (109(0) -> 258 + 103(20) -> 649 + 647 -> LobbyCaffe01)
    square_a.send(573, &uint(0, Width::U8)).await;
    assert_eq!(square_a.expect(297).await, uint(1, Width::U8));
    square_a.send(109, &uint(1, Width::U8)).await;
    square_a.expect(20).await;
    square_a.send(109, &uint(0, Width::U8)).await;
    square_a.expect(258).await;
    assert_eq!(
        wire::PlazaStage::decode(&square_a.expect(103).await).unwrap(),
        wire::PlazaStage::Square
    );
    square_a.send(649, &[]).await;
    square_a.send(647, &[]).await;
    assert_eq!(
        wire::PlazaMap::decode(&square_a.expect(495).await)
            .unwrap()
            .map,
        "LobbyCaffe01"
    );
    let _ = square_a.expect(496).await;
    let _ = square_a.expect(503).await;
    square_a.send(648, &[]).await;

    // Spacebar 650 exit Cafe -> LobbySquare01 -> walk right -> LobbySquare02
    let exit_cafe = wire::PlazaAction {
        slot: slot_a,
        seq: 1,
        tile_x: 24,
        tile_y: 34,
        bomb_range: 1,
        bomb_skin: 0,
        flags: 0,
    };
    square_a.send(650, &exit_cafe.encode().unwrap()).await;
    assert_eq!(
        wire::PlazaMap::decode(&square_a.expect(495).await)
            .unwrap()
            .map,
        "LobbySquare01"
    );
    let sq1_actors = wire::PlazaActors::decode(&square_a.expect(496).await).unwrap();
    assert_eq!(sq1_actors.0.len(), 2);
    for _ in &sq1_actors.0 {
        let _ = square_a.expect(503).await;
    }
    square_a.send(648, &[]).await;
    let _ = square_b.expect(498).await;
    let _ = square_b.expect(503).await;

    let right_gate = wire::PlazaPosition {
        actor_action: u32::from(slot_a),
        coords: 1880 | (700 << 16),
    };
    square_a.send(653, &right_gate.encode().unwrap()).await;
    let _ = square_b.expect(499).await;
    assert_eq!(
        wire::PlazaMap::decode(&square_a.expect(495).await)
            .unwrap()
            .map,
        "LobbySquare02"
    );
    let _ = square_a.expect(496).await;
    let _ = square_a.expect(503).await;
    square_a.send(648, &[]).await;

    for (sq, client) in [(&mut square_a, &mut a), (&mut square_b, &mut b)] {
        sq.send(
            690,
            &wire::PlazaLeave {
                selector: 0,
                local_key: client.echo,
            }
            .encode()
            .unwrap(),
        )
        .await;
        assert_eq!(
            wire::PlazaStage::decode(&client.primary.await_primary(103).await).unwrap(),
            wire::PlazaStage::Lobby
        );
    }
    server.finish().await;
}
