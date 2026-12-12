use super::*;
use crate::{
    account_bridge::Bridge,
    account_worker::{EconomySettings, Worker},
    accounts::{
        Admin, EconomyPolicy, ItemGrant, ShopCatalog, ShopCategory, ShopItem, Store, TEST_SERIAL,
    },
    admin_ops::LiveSessionRegistry,
};
use serde_json::{Value, json};
use std::{
    fs,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct TempState(PathBuf);
impl Drop for TempState {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn new_temp_state(tag: &str) -> TempState {
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let dir = std::env::temp_dir().join(format!(
        "kr-web-admin-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = fs::remove_dir_all(&dir);
    crate::self_host::state_dir(&dir).unwrap();
    TempState(dir)
}

async fn http_call_from(
    local_bind: Option<Ipv4Addr>,
    addr: SocketAddr,
    method: &str,
    target: &str,
    token: Option<&str>,
    body: Option<&Value>,
) -> (u16, String, String, Value) {
    let payload = body
        .map(|v| serde_json::to_vec(v).unwrap())
        .unwrap_or_default();
    let mut raw = format!("{method} {target} HTTP/1.1\r\nHost: 127.0.0.1\r\n");
    if let Some(tok) = token {
        raw.push_str(&format!("Authorization: Bearer {tok}\r\n"));
    }
    if body.is_some() {
        raw.push_str("Content-Type: application/json\r\n");
    }
    raw.push_str(&format!("Content-Length: {}\r\n\r\n", payload.len()));

    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    if let Some(ip) = local_bind {
        socket
            .bind(SocketAddr::V4(SocketAddrV4::new(ip, 0)))
            .unwrap();
    }
    let mut stream = socket.connect(addr).await.unwrap();
    stream.write_all(raw.as_bytes()).await.unwrap();
    if !payload.is_empty() {
        stream.write_all(&payload).await.unwrap();
    }
    let mut resp = Vec::new();
    stream.read_to_end(&mut resp).await.unwrap();
    let text = String::from_utf8(resp).unwrap();
    let (head, body_str) = text.split_once("\r\n\r\n").unwrap();
    let code = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();
    let parsed = serde_json::from_str(body_str).unwrap_or(Value::Null);
    (code, head.to_owned(), body_str.to_owned(), parsed)
}

fn write_private_json(state: &Path, name: &str, value: &Value) -> PathBuf {
    let path = state.join(name);
    let mut file = crate::platform::private_options()
        .write(true)
        .create_new(true)
        .open(&path)
        .unwrap();
    std::io::Write::write_all(&mut file, &serde_json::to_vec_pretty(value).unwrap()).unwrap();
    path
}

#[test]
fn admin_spa_html_enforces_strict_xss_csp_and_fragment_token_invariants() {
    let html = super::ADMIN_PAGE;
    for forbidden in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "http://",
        "https://",
    ] {
        assert!(
            !html.contains(forbidden),
            "ADMIN_PAGE must never contain {forbidden:?}"
        );
    }
    assert!(html.contains("#token="));
    assert!(html.contains("sessionStorage"));
    assert!(html.contains("history.replaceState(null, \"\", \"/admin\")"));
    assert!(html.contains("document.createElement"));
    assert!(html.contains("/api/admin/users"));
    assert!(html.contains("/api/admin/economy/grant-lucci"));
    assert!(html.contains("/api/admin/economy/grant-cash"));
    assert!(html.contains("/api/admin/economy/grant-item"));
    assert!(html.contains("/api/admin/vouchers"));
    assert!(html.contains("/api/admin/server/unlock-all"));
    assert!(html.contains("/api/admin/shop/items"));
    assert!(html.contains("/api/admin/shop/override"));
    assert!(html.contains("/api/admin/shop/campaigns"));
    assert!(html.contains("/api/admin/shop/tlshop"));
    assert!(html.contains("/api/admin/liveops/policy-audit"));
    assert!(html.contains("/api/admin/moderation/mute-set"));
    assert!(html.contains("/api/admin/rooms"));
    assert!(html.contains("/api/admin/audit"));
}

#[test]
fn web_admin_enforces_loopback_bearer_audit_and_executes_all_six_tabs() {
    let _serial = TEST_SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(web_admin_all_six_tabs_inner());
}

async fn web_admin_all_six_tabs_inner() {
    let state = new_temp_state("all-tabs");
    let db = state.0.join("accounts.sqlite");

    let boot_admin = Admin {
        actor: "bootstrap",
        reason: "init admin test db",
    };
    let epoch = {
        let mut store = Store::open(&db).unwrap();
        let ep = store.begin_instance(&boot_admin, 1_700_000_000).unwrap();
        store
            .create_account(
                &boot_admin,
                "HostOne",
                "HostOne",
                b"host-secret-password",
                1_700_000_000,
            )
            .unwrap();
        ep
    };

    // Write valid F3..F7 policies into private state.
    let f3_path = write_private_json(&state.0, "f3.json", &json!({"enabled": true}));
    let f4_path = write_private_json(
        &state.0,
        "f4.json",
        &json!({
            "titles": {
                "enabled": true,
                "equip_slot": "title",
                "notify_on_unlock": true,
                "unlock_table": [{
                    "title": "starter",
                    "condition": "level>=1"
                }]
            },
            "lucci_vault": {
                "enabled": true,
                "base_lucci_cap": 100000,
                "expansion_step": 10000,
                "max_expansions": 4,
                "max_lucci_cap": 200000
            },
            "record_erasers": {
                "enabled": true,
                "allowed_scopes": ["level"],
                "erasers": [{
                    "sku": "eraser_wl",
                    "reset_to": {"level": 1}
                }]
            },
            "gift_coupons": {
                "enabled": true,
                "coupon_offers": [{
                    "offer": "welcome-pack",
                    "valid_for_seconds": 864000,
                    "grant": {
                        "sku": "balloon_red",
                        "quantity": 1
                    }
                }]
            },
            "upgrades": {
                "enabled": true,
                "recipes": [{
                    "sku": "balloon_red",
                    "family": "water_balloon",
                    "from_level": 0,
                    "to_level": 1,
                    "max_level": 1,
                    "materials": [{"sku": "upgrade_stone", "quantity": 1}],
                    "lucci_cost": 100,
                    "success_bps": 10000,
                    "on_failure": "keep",
                    "charge_on_failure": false
                }]
            }
        }),
    );
    let f5_path = write_private_json(
        &state.0,
        "f5.json",
        &json!({
            "whisper": true,
            "guild_chat": true,
            "note_inbox_cap": 10
        }),
    );
    let mut f6_systems = serde_json::Map::new();
    for name in crate::f6_policy::F6EventPolicy::system_names() {
        f6_systems.insert(
            (*name).to_owned(),
            json!({
                "enabled": *name == "CAPass",
                "start_utc": if *name == "CAPass" { Value::from("2020-01-01T00:00:00Z") } else { Value::Null },
                "end_utc": if *name == "CAPass" { Value::from("2035-01-01T00:00:00Z") } else { Value::Null },
                "rate_caps": {
                    "per_account_per_hour": if *name == "CAPass" { 10 } else { 0 },
                    "global_per_minute": if *name == "CAPass" { 50 } else { 0 }
                }
            }),
        );
    }
    let f6_path = write_private_json(
        &state.0,
        "f6.json",
        &json!({
            "schema": "kre.f6-events-policy.v1",
            "default_enabled": false,
            "systems": f6_systems
        }),
    );
    let f7_path = write_private_json(
        &state.0,
        "f7.json",
        &json!({"enabled": true, "max_maps_per_owner": 8, "max_payload_bytes": 4096}),
    );

    let catalog = ShopCatalog {
        items: vec![
            ShopItem {
                sku_id: "balloon_red".into(),
                category: ShopCategory::Decoration,
                price_lucci: 300,
                grant: ItemGrant::Permanent,
                equip_slot: Some("balloon".into()),
                enabled: true,
            },
            ShopItem {
                sku_id: "eraser_wl".into(),
                category: ShopCategory::Consumable,
                price_lucci: 100,
                grant: ItemGrant::Stackable { max_stack: 99 },
                equip_slot: None,
                enabled: true,
            },
        ],
    };
    let economy = EconomySettings::new(EconomyPolicy::default(), catalog).unwrap();
    let worker = Worker::open_with_economy(db.clone(), 8, Duration::from_secs(3), economy)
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
    let instance_hex = "0123456789abcdef0123456789abcdef".to_owned();

    // Provision private admin.token via self_host helper and verify URL reader.
    let token_digest = crate::self_host::ensure_admin_token_digest(&state.0).unwrap();
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let SocketAddr::V4(bind_v4) = addr else {
        panic!("expected IPv4 listener");
    };
    crate::self_host::write_admin_endpoint(&state.0, bind_v4).unwrap();
    let admin_url = crate::self_host::admin_url(&state.0).unwrap();
    assert!(crate::self_host::is_valid_admin_url(&admin_url));
    let admin_token = admin_url.split_once("#token=").unwrap().1.to_owned();

    // Allow both 127.0.0.1 and 127.0.0.2 on WebShop so we prove /admin & /api/admin/*
    // still strictly reject 127.0.0.2 with 403 Forbidden!
    let mut cfg = super::tests::config();
    cfg.bind = bind_v4;
    cfg.max_body_bytes = 8192;
    cfg.allowed_peers = vec![Ipv4Addr::LOCALHOST, Ipv4Addr::new(127, 0, 0, 2)];

    let auth = WebShopAuth::new(cfg.session_ttl_seconds).unwrap();
    let lobby_chat = Arc::new(crate::ingame_tls::lobby_chat::Directory::default());
    let unlock_all_state = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let full_game_hub = Arc::new(std::sync::Mutex::new(None));
    let shop = WebShop::new(cfg).with_admin(AdminContext {
        token_digest,
        database: db.clone(),
        policy_paths: AdminPolicyPaths {
            f3: Some(f3_path),
            f4: Some(f4_path),
            f5: Some(f5_path),
            f6: Some(f6_path),
            f7: Some(f7_path),
        },
        bridge: Some(bridge.clone()),
        live_sessions: live_sessions.clone(),
        lobby_chat,
        full_game_hub,
        unlock_all_state,
        shop_ssi1_catalog: None,
        hub: Some(hub.clone()),
        epoch: Some(epoch),
        instance: Some(instance_hex.clone()),
    });
    let (stop_tx, stop_rx) = watch::channel(false);
    let server_auth = auth.clone();
    let server_service = worker.service();
    let server_task = tokio::spawn(async move {
        serve_loop(listener, shop, server_service, server_auth, Some(stop_rx)).await
    });

    // 1. Non-loopback peer (127.0.0.2) is allowed on /health (200) but strictly rejected (403) on /admin & /api/admin/*
    let lab_peer = Some(Ipv4Addr::new(127, 0, 0, 2));
    assert_eq!(
        http_call_from(lab_peer, addr, "GET", "/health", None, None)
            .await
            .0,
        200
    );
    assert_eq!(
        http_call_from(lab_peer, addr, "GET", "/admin", None, None)
            .await
            .0,
        403
    );
    assert_eq!(
        http_call_from(
            lab_peer,
            addr,
            "GET",
            "/api/admin/overview",
            Some(&admin_token),
            None
        )
        .await
        .0,
        403
    );

    // 2. /admin HTML serves CSP header and rejects ?token= query parameter (400).
    let (code, head, html_body, _) = http_call_from(None, addr, "GET", "/admin", None, None).await;
    assert_eq!(code, 200);
    assert!(head.contains("Content-Security-Policy: default-src 'none'"));
    assert!(html_body.contains("history.replaceState"));
    assert_eq!(
        http_call_from(
            None,
            addr,
            "GET",
            &format!("/admin?token={admin_token}"),
            None,
            None
        )
        .await
        .0,
        400
    );

    // 3. Missing / wrong / uppercase token -> 401 Unauthorized.
    for bad in [
        None,
        Some("0000000000000000000000000000000000000000000000000000000000000000"),
        Some(&admin_token.to_ascii_uppercase()[..]),
    ] {
        assert_eq!(
            http_call_from(None, addr, "GET", "/api/admin/overview", bad, None)
                .await
                .0,
            401
        );
    }

    // 4. Write POST with missing/empty/whitespace actor or reason -> 400 Bad Request.
    for bad_audit in [
        json!({"actor": "", "reason": "valid reason", "account_id": 1, "is_gm": true}),
        json!({"actor": "owner", "reason": "   ", "account_id": 1, "is_gm": true}),
        json!({"actor": "bad\nactor", "reason": "valid", "account_id": 1, "is_gm": true}),
    ] {
        let (status, _, _, err_json) = http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/users/set-gm",
            Some(&admin_token),
            Some(&bad_audit),
        )
        .await;
        assert_eq!(status, 400, "{err_json}");
    }

    // 5. Tab 1: Users (create, wildcard-safe search, detail, set-gm, disable/enable, kick, rename, password-reset, match-history).
    let (status, _, _, created) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/users/create",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "create test player",
            "login": "Player_Two",
            "display_name": "BảoBối02",
            "password": "initial-player-password"
        })),
    )
    .await;
    assert_eq!(status, 200, "{created}");
    let p2_account = created["player"]["account_id"].as_i64().unwrap();
    let p2_player = created["player"]["player_id"].as_i64().unwrap();

    // SQLite LIKE wildcard '%' must be escaped literally (searching "%" finds 0 accounts).
    let (status, _, _, wildcard_search) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/users?q=%25",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(wildcard_search["users"].as_array().unwrap().len(), 0);

    let (status, _, _, search_ok) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/users?q=Player_Two",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(search_ok["users"].as_array().unwrap().len(), 1);
    assert_eq!(search_ok["users"][0]["is_gm"], false);

    // Toggle GM on, check detail.
    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/users/set-gm",
            Some(&admin_token),
            Some(&json!({
                "actor": "owner",
                "reason": "promote gm",
                "account_id": p2_account,
                "is_gm": true
            })),
        )
        .await
        .0,
        200
    );

    // Issue a live DB session + web_shop token + TCP live registration, then kick via Web Admin!
    {
        let mut s = Store::open_existing(&db).unwrap();
        let _ = s
            .login_current("player_two", b"initial-player-password", 300)
            .unwrap();
    }
    let ws_tok = auth.issue_token(p2_player).unwrap();
    let p2_struct = crate::accounts::Player {
        account_id: p2_account,
        player_id: p2_player,
        wire_id: 2,
        display_name: "BảoBối02".into(),
        profile_version: 1,
    };
    let (_tcp_reg, mut tcp_kicked) = live_sessions.register_tcp(&p2_struct);
    let (_, _, _, detail) = http_call_from(
        None,
        addr,
        "GET",
        &format!("/api/admin/users/detail?account_id={p2_account}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(detail["user"]["is_gm"], true);
    assert_eq!(detail["user"]["has_active_session"], true);
    assert_eq!(detail["user"]["live_online"], true);

    let (status, _, _, kick_res) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/users/kick",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "kick active session",
            "account_id": p2_account
        })),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(kick_res["disconnected_connections"], 1);
    assert!(*tcp_kicked.borrow_and_update());
    assert_eq!(auth.player(&token_digest_for_test(ws_tok.as_str())), None);

    // Disable & re-enable, rename (plus stale expected_version -> 409), password-reset, match-history.
    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/users/disable",
            Some(&admin_token),
            Some(&json!({"actor": "owner", "reason": "temp lock", "account_id": p2_account})),
        )
        .await
        .0,
        200
    );
    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/users/enable",
            Some(&admin_token),
            Some(&json!({"actor": "owner", "reason": "unlock", "account_id": p2_account})),
        )
        .await
        .0,
        200
    );
    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/users/rename",
            Some(&admin_token),
            Some(&json!({
                "actor": "owner",
                "reason": "rename user",
                "account_id": p2_account,
                "display_name": "BảoBốiVIP",
                "expected_version": 1
            })),
        )
        .await
        .0,
        200
    );
    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/users/rename",
            Some(&admin_token),
            Some(&json!({
                "actor": "owner",
                "reason": "stale rename",
                "account_id": p2_account,
                "display_name": "StaleName",
                "expected_version": 1
            })),
        )
        .await
        .0,
        409
    );
    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/users/password-reset",
            Some(&admin_token),
            Some(&json!({
                "actor": "owner",
                "reason": "reset pass",
                "account_id": p2_account,
                "password": "updated-player-password"
            })),
        )
        .await
        .0,
        200
    );
    assert_eq!(
        http_call_from(
            None,
            addr,
            "GET",
            &format!("/api/admin/users/match-history?account_id={p2_account}"),
            Some(&admin_token),
            None,
        )
        .await
        .0,
        200
    );

    // 6. Tab 2: Inventory & Lucci (grant Lucci, deduct Lucci, reject below-zero, grant items, read state).
    let (status, _, _, lucci_grant) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/economy/grant-lucci",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "event reward",
            "player_id": p2_player,
            "lucci_delta": 5000
        })),
    )
    .await;
    assert_eq!(status, 200, "{lucci_grant}");
    assert_eq!(lucci_grant["balance_after"], 5000);
    assert_eq!(lucci_grant["ledger"]["profile"]["lucci"], 5000);

    // Overdraft deduction rejected with 409 InsufficientFunds.
    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/economy/grant-lucci",
            Some(&admin_token),
            Some(&json!({
                "actor": "owner",
                "reason": "overdraft",
                "player_id": p2_player,
                "lucci_delta": -99999
            })),
        )
        .await
        .0,
        409
    );

    // Grant stackable eraser_wl + upgrade_stone so F4 erase-record & upgrade-item can consume them in Tab 3!
    for sku in ["eraser_wl", "upgrade_stone"] {
        assert_eq!(
            http_call_from(
                None,
                addr,
                "POST",
                "/api/admin/economy/grant-item",
                Some(&admin_token),
                Some(&json!({
                    "actor": "owner",
                    "reason": "grant liveops materials",
                    "player_id": p2_player,
                    "sku_id": sku,
                    "quantity": 2,
                    "grant": {"kind": "stackable", "max_stack": 99}
                })),
            )
            .await
            .0,
            200
        );
    }

    let (status, _, _, econ_state) = http_call_from(
        None,
        addr,
        "GET",
        &format!("/api/admin/economy/state?player_id={p2_player}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(econ_state["profile"]["lucci"], 5000);
    assert_eq!(econ_state["inventory"].as_array().unwrap().len(), 2);
    assert_eq!(econ_state["ledger"].as_array().unwrap().len(), 3);

    // 7. Tab 3: LiveOps (policy-audit, f6-claim-event, f4-redeem-coupon, f4-erase-record, f4-upgrade-item, f4-evaluate-title).
    let (status, _, _, pol_audit) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/liveops/policy-audit",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200, "{pol_audit}");
    for family in ["F3", "F4", "F5", "F6", "F7"] {
        assert_eq!(pol_audit["summary"][family]["enabled"], true, "{family}");
    }

    let (status, _, _, f6_res) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/liveops/f6-claim-event",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "f6 pass grant",
            "player_id": p2_player,
            "event_id": "CAPass",
            "claim_id": "tier-1",
            "reward": {"lucci": 300}
        })),
    )
    .await;
    assert_eq!(status, 200, "{f6_res}");
    assert_eq!(f6_res["result"]["granted"], true);

    let (status, _, _, f4_coupon) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/liveops/f4-redeem-coupon",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "redeem welcome coupon",
            "player_id": p2_player,
            "coupon_id": 9001,
            "offer": "welcome-pack"
        })),
    )
    .await;
    assert_eq!(status, 200, "{f4_coupon}");

    let (status, _, _, f4_erase) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/liveops/f4-erase-record",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "erase level",
            "player_id": p2_player,
            "sku": "eraser_wl",
            "scope": "level"
        })),
    )
    .await;
    assert_eq!(status, 200, "{f4_erase}");

    let (status, _, _, f4_upg) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/liveops/f4-upgrade-item",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "upgrade balloon",
            "player_id": p2_player,
            "sku": "balloon_red",
            "family": "water_balloon",
            "level": 0,
            "roll_bps": 0
        })),
    )
    .await;
    assert_eq!(status, 200, "{f4_upg}");

    let (status, _, _, f4_title) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/liveops/f4-evaluate-title",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "check starter title",
            "player_id": p2_player,
            "title": "starter"
        })),
    )
    .await;
    assert_eq!(status, 200, "{f4_title}");
    assert_eq!(f4_title["result"]["eligible"], true);

    // 8. Tab 4: Moderation (mute-set, mute-clear, abuse-list, guild create/get/add/remove/disband).
    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/moderation/mute-set",
            Some(&admin_token),
            Some(&json!({
                "actor": "owner",
                "reason": "mute spammer",
                "player_id": p2_player,
                "duration_seconds": 600
            })),
        )
        .await
        .0,
        200
    );
    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/moderation/mute-clear",
            Some(&admin_token),
            Some(&json!({
                "actor": "owner",
                "reason": "unmute",
                "player_id": p2_player
            })),
        )
        .await
        .0,
        200
    );
    assert_eq!(
        http_call_from(
            None,
            addr,
            "GET",
            "/api/admin/moderation/abuse-list",
            Some(&admin_token),
            None
        )
        .await
        .0,
        200
    );

    let (status, _, _, g_created) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/moderation/guild-create",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "create guild",
            "leader_player_id": 1,
            "name": "BoomWinners"
        })),
    )
    .await;
    assert_eq!(status, 200, "{g_created}");
    let guild_id = g_created["guild"]["id"].as_i64().unwrap();

    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/moderation/guild-member-add",
            Some(&admin_token),
            Some(&json!({
                "actor": "owner",
                "reason": "add member",
                "guild_id": guild_id,
                "player_id": p2_player
            })),
        )
        .await
        .0,
        200
    );
    let (_, _, _, g_info) = http_call_from(
        None,
        addr,
        "GET",
        &format!("/api/admin/moderation/guild?guild_id={guild_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(g_info["members"].as_array().unwrap().len(), 2);

    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/moderation/guild-member-remove",
            Some(&admin_token),
            Some(&json!({
                "actor": "owner",
                "reason": "remove member",
                "guild_id": guild_id,
                "player_id": p2_player
            })),
        )
        .await
        .0,
        200
    );
    assert_eq!(
        http_call_from(
            None,
            addr,
            "POST",
            "/api/admin/moderation/guild-disband",
            Some(&admin_token),
            Some(&json!({
                "actor": "owner",
                "reason": "disband guild",
                "guild_id": guild_id
            })),
        )
        .await
        .0,
        200
    );

    // 9. Tab 5: Rooms (open a live room on Hub, list via /api/admin/rooms, close via /api/admin/rooms/close).
    let mut local_sess =
        crate::account_bridge::local::LocalSession::new(worker.client(), 901).unwrap();
    let mut login_body = kr_wire::write_uint(0, kr_wire::Width::U8).unwrap();
    login_body.extend(kr_wire::write_uint(1, kr_wire::Width::U8).unwrap());
    for (bytes, key) in [
        (b"HostOne".as_slice(), 0x1122_3344),
        (b"host-secret-password".as_slice(), 0x4433_2211),
    ] {
        login_body.extend(kr_wire::write_uint(bytes.len() as u64, kr_wire::Width::U16).unwrap());
        login_body.extend(kr_wire::crypt(bytes, key, false));
    }
    login_body.extend([0u8; 16]);
    login_body.extend(kr_wire::write_uint(0, kr_wire::Width::U32).unwrap());
    login_body.extend(kr_wire::write_uint(0x0200_007f, kr_wire::Width::U32).unwrap());
    login_body.extend(kr_wire::write_uint(0, kr_wire::Width::U8).unwrap());
    let rows = local_sess.login(&login_body, 300, None).await.unwrap();
    local_sess.redirected(901).unwrap();
    let handles = local_sess
        .channel(&crate::account_bridge::local::tests::channel(&rows), 902)
        .await
        .unwrap();
    let lobby_roster = hub.register_local(&handles).unwrap();
    let mut create_payload = kr_wire::write_uint(8, kr_wire::Width::U16).unwrap();
    create_payload.extend(kr_wire::kr00967::encode_bytes(b"BossRoom").unwrap());
    create_payload.extend(kr_wire::write_uint(0, kr_wire::Width::U16).unwrap());
    for v in [0u32, 0, 5, 8191, 0, 0, 0, u32::MAX, 0, 0, 0, 0] {
        create_payload.extend(kr_wire::write_uint(u64::from(v), kr_wire::Width::U32).unwrap());
    }
    create_payload.extend([0u8; 4]);
    let room_selection = lobby_roster
        .select_roster(81, &create_payload, Ipv4Addr::LOCALHOST)
        .unwrap();
    let crate::room_service::LocalSelection::Joined(_room_sessions) = room_selection else {
        panic!("expected joined room");
    };

    let (status, _, _, rooms_json) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/rooms",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200);
    let rooms = rooms_json["rooms"].as_array().unwrap();
    assert_eq!(rooms.len(), 1);
    assert_eq!(rooms[0]["title"], "BossRoom");
    assert_eq!(rooms[0]["player_count"], 1);
    assert_eq!(rooms[0]["phase"], "idle");

    let (status, _, _, close_res) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/rooms/close",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "close stuck room",
            "room_id": rooms[0]["room_id"],
            "session": rooms[0]["session"],
            "generation": rooms[0]["generation"],
            "instance": rooms[0]["instance"],
            "epoch": rooms[0]["epoch"]
        })),
    )
    .await;
    assert_eq!(status, 200, "{close_res}");
    let (_, _, _, after_close) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/rooms",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(after_close["rooms"].as_array().unwrap().len(), 0);

    // 10. Tab 6: Audit Log (verify recorded operations + actor filter + before_id pagination).
    let (status, _, _, audit_resp) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/audit?actor=owner&limit=100",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200);
    let audit_rows = audit_resp["rows"].as_array().unwrap();
    for expected_op in [
        "create_account",
        "set_gm",
        "revoke",
        "disable",
        "enable",
        "rename_player",
        "reset_password",
        "admin_grant_lucci",
        "admin_grant_item",
        "f6_claim_event",
        "f4_redeem_coupon",
        "f4_erase_record",
        "f4_upgrade_item",
        "f4_evaluate_title",
        "social_mute_set",
        "social_mute_clear",
        "social_guild_create",
        "social_guild_member_add",
        "social_guild_member_remove",
        "social_guild_disband",
        "close_room",
    ] {
        assert!(
            audit_rows.iter().any(|r| r["operation"] == expected_op),
            "missing audit operation {expected_op} in {audit_rows:?}"
        );
    }

    let first_id = audit_rows[0]["id"].as_i64().unwrap();
    let (status, _, _, paged_audit) = http_call_from(
        None,
        addr,
        "GET",
        &format!("/api/admin/audit?actor=owner&limit=5&before_id={first_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert!(
        paged_audit["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["id"].as_i64().unwrap() < first_id)
    );

    stop_tx.send_replace(true);
    server_task.await.unwrap().unwrap();
    worker.shutdown().await.unwrap();
}

fn token_digest_for_test(token: &str) -> TokenDigest {
    super::token_digest(token)
}

#[test]
fn p521_unlock_all_toggle_custom_vouchers_grant_cash_and_cash_purchases_end_to_end() {
    let _serial = TEST_SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(p521_end_to_end_inner());
}

async fn p521_end_to_end_inner() {
    use crate::accounts::{NativeCartLine, NativeCouponOutcome};
    use kr_wire::kr00967::decode_cash18;

    let state = new_temp_state("p521");
    let db = state.0.join("accounts.sqlite");

    {
        let boot_admin = Admin {
            actor: "bootstrap",
            reason: "init p521 test db",
        };
        let mut store = Store::open(&db).unwrap();
        store.begin_instance(&boot_admin, 1_700_000_000).unwrap();
    }

    let catalog = ShopCatalog {
        items: vec![
            ShopItem {
                sku_id: "character.0".into(),
                category: ShopCategory::Character,
                price_lucci: 500,
                grant: ItemGrant::Permanent,
                equip_slot: None,
                enabled: true,
            },
            ShopItem {
                sku_id: "eraser_wl".into(),
                category: ShopCategory::Consumable,
                price_lucci: 100,
                grant: ItemGrant::Stackable { max_stack: 99 },
                equip_slot: None,
                enabled: true,
            },
        ],
    };
    let economy = EconomySettings::new(EconomyPolicy::default(), catalog).unwrap();
    let worker = Worker::open_with_economy(db.clone(), 8, Duration::from_secs(3), economy)
        .await
        .unwrap();
    let service = worker.service();
    let bridge = Bridge::new(worker.client(), 8, Duration::from_secs(60)).unwrap();
    let live_sessions = Arc::new(LiveSessionRegistry::default());
    let lobby_chat = Arc::new(crate::ingame_tls::lobby_chat::Directory::default());
    let unlock_all_state = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let full_game_hub = Arc::new(std::sync::Mutex::new(None));

    let token_digest = crate::self_host::ensure_admin_token_digest(&state.0).unwrap();
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
    let addr = listener.local_addr().unwrap();
    let SocketAddr::V4(bind_v4) = addr else {
        panic!("expected IPv4 listener");
    };
    crate::self_host::write_admin_endpoint(&state.0, bind_v4).unwrap();
    let admin_url = crate::self_host::admin_url(&state.0).unwrap();
    let admin_token = admin_url.split_once("#token=").unwrap().1.to_owned();

    let mut cfg = super::tests::config();
    cfg.bind = bind_v4;
    cfg.max_body_bytes = 8192;

    let auth = WebShopAuth::new(cfg.session_ttl_seconds).unwrap();
    let shop = WebShop::new(cfg).with_admin(AdminContext {
        token_digest,
        database: db.clone(),
        policy_paths: AdminPolicyPaths::default(),
        bridge: Some(bridge),
        live_sessions,
        lobby_chat: lobby_chat.clone(),
        full_game_hub,
        unlock_all_state: unlock_all_state.clone(),
        shop_ssi1_catalog: None,
        hub: None,
        epoch: None,
        instance: None,
    });
    let (stop_tx, stop_rx) = watch::channel(false);
    let server_auth = auth.clone();
    let server_service = service.clone();
    let server_task = tokio::spawn(async move {
        serve_loop(listener, shop, server_service, server_auth, Some(stop_rx)).await
    });

    // Create two players: PlayerA and PlayerB.
    let (status, _, _, created_a) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/users/create",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "p521 test player A",
            "login": "PlayerA",
            "display_name": "PlayerA",
            "password": "StrongPassword123!"
        })),
    )
    .await;
    assert_eq!(status, 200, "{created_a}");
    let player_a_id = created_a["player"]["player_id"].as_i64().unwrap();

    let (status, _, _, created_b) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/users/create",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "p521 test player B",
            "login": "PlayerB",
            "display_name": "PlayerB",
            "password": "StrongPassword123!"
        })),
    )
    .await;
    assert_eq!(status, 200, "{created_b}");
    let player_b_id = created_b["player"]["player_id"].as_i64().unwrap();

    // Register PlayerA as online in lobby_chat to verify live S->C 18 (`cash18`) push!
    let mut rx_a = lobby_chat.register_test_listener(101, "PlayerA");

    // 1. Grant +50,000 XU (Cash) via Web Admin -> verify SQLite balance, cash ledger, and live S->C 18!
    let (status, _, _, grant_res) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/economy/grant-cash",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "Grant 50k XU",
            "player_id": player_a_id,
            "cash_delta": 50_000,
            "idempotency_key": "p521-cash-1"
        })),
    )
    .await;
    assert_eq!(status, 200, "{grant_res}");
    assert_eq!(grant_res["cash"], 50_000);
    assert_eq!(grant_res["pushed_live"], true);

    let pushed_msg = rx_a.try_recv().expect("expected live S->C 227 cash push");
    assert_eq!(pushed_msg.opcode, kr_wire::kr00967::CASH_SYNC_S2C_OPCODE);
    assert_eq!(decode_cash18(&pushed_msg.body).unwrap(), (0, 50_000));

    // Purchase a Cash (`currency=0`) item (`kr-item-1101`, cost 150 XU) via AccountService!
    let buy_receipt = service
        .purchase_native_lucci_cart(
            player_a_id,
            vec![NativeCartLine {
                rental_days: 0,
                item_key: 1101,
                bundle_quantity: 3,
                lucci_cost: 0,
                cash_cost: 150,
            }],
            "p521-buy-1101",
        )
        .await
        .unwrap();
    assert_eq!(buy_receipt.cash_balance, 49_850);
    assert_eq!(buy_receipt.items[0].total_quantity, 3);

    // Verify /api/admin/economy/state reflects 49,850 XU and 2 cash_ledger entries.
    let (status, _, _, econ_state) = http_call_from(
        None,
        addr,
        "GET",
        &format!("/api/admin/economy/state?player_id={player_a_id}"),
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200, "{econ_state}");
    assert_eq!(econ_state["cash"], 49_850);
    assert_eq!(econ_state["cash_ledger"].as_array().unwrap().len(), 2);

    // Verify negative deduction clamps cleanly at 0 without violating cash ledger invariant!
    let (status, _, _, clamp_res) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/economy/grant-cash",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "Clamp test",
            "player_id": player_b_id,
            "cash_delta": -99_999
        })),
    )
    .await;
    assert_eq!(status, 200, "{clamp_res}");
    assert_eq!(clamp_res["cash"], 0);

    // 2. Custom Voucher create / toggle / redeem / max_uses / delete!
    let (status, _, _, create_voucher) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/vouchers/create",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "VIP Giftcode",
            "coupon_code": "ADMINVIP2026",
            "lucci_reward": 25_000,
            "cash_reward": 15_000,
            "items": [
                {"sku_id": "kr-item-1600382", "quantity": 2},
                {"sku_id": "character.0", "quantity": 1}
            ],
            "max_uses": 1,
            "note": "VIP test voucher"
        })),
    )
    .await;
    assert_eq!(status, 200, "{create_voucher}");
    assert_eq!(create_voucher["voucher"]["coupon_code"], "ADMINVIP2026");

    // Toggle OFF -> redeem returns InvalidCode
    let (status, _, _, toggle_off) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/vouchers/toggle",
        Some(&admin_token),
        Some(&json!({"coupon_code": "ADMINVIP2026", "enabled": false})),
    )
    .await;
    assert_eq!(status, 200, "{toggle_off}");
    assert_eq!(
        service
            .redeem_native_event_coupon(player_a_id, "adminvip2026")
            .await
            .unwrap(),
        NativeCouponOutcome::InvalidCode
    );

    // Toggle ON -> PlayerA redeems and gets +25,000 Lucci, +15,000 XU, and both items!
    let (status, _, _, toggle_on) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/vouchers/toggle",
        Some(&admin_token),
        Some(&json!({"coupon_code": "ADMINVIP2026", "enabled": true})),
    )
    .await;
    assert_eq!(status, 200, "{toggle_on}");

    let NativeCouponOutcome::Redeemed(redeemed) = service
        .redeem_native_event_coupon(player_a_id, "adminvip2026")
        .await
        .unwrap()
    else {
        panic!("expected ADMINVIP2026 redemption");
    };
    assert_eq!(redeemed.lucci_granted, 25_000);
    assert_eq!(redeemed.cash_granted, 15_000);
    assert_eq!(redeemed.profile.lucci, 25_000);
    assert_eq!(redeemed.cash_balance, 64_850);
    assert_eq!(redeemed.items.len(), 2);

    // Same account -> AlreadyUsed; second account -> InvalidCode (max_uses == 1 reached!)
    assert_eq!(
        service
            .redeem_native_event_coupon(player_a_id, "ADMINVIP2026")
            .await
            .unwrap(),
        NativeCouponOutcome::AlreadyUsed
    );
    assert_eq!(
        service
            .redeem_native_event_coupon(player_b_id, "ADMINVIP2026")
            .await
            .unwrap(),
        NativeCouponOutcome::InvalidCode
    );

    let (status, _, _, v_list) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/vouchers",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200, "{v_list}");
    let custom_entry = v_list["vouchers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["coupon_code"] == "ADMINVIP2026")
        .expect("ADMINVIP2026 in list");
    assert_eq!(custom_entry["used_count"], 1);

    // Delete custom voucher
    let (status, _, _, del_res) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/vouchers/delete",
        Some(&admin_token),
        Some(&json!({"coupon_code": "ADMINVIP2026"})),
    )
    .await;
    assert_eq!(status, 200, "{del_res}");
    assert_eq!(del_res["deleted"], true);

    // 3. Server-wide Unlock All 100% live toggle + persistence!
    let (status, _, _, ov_before) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/overview",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(ov_before["unlock_all"], false);

    let ws_token = auth.issue_token(player_a_id).unwrap();
    let (status, _, _, cat_std) = http_call_from(
        None,
        addr,
        "GET",
        "/api/v1/catalog",
        Some(ws_token.as_str()),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(cat_std["mode"], "standard");

    let (status, _, _, set_unlock) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/server/unlock-all",
        Some(&admin_token),
        Some(&json!({"unlock_all": true})),
    )
    .await;
    assert_eq!(status, 200, "{set_unlock}");
    assert_eq!(set_unlock["unlock_all"], true);
    assert!(unlock_all_state.load(std::sync::atomic::Ordering::Relaxed));

    let (status, _, _, ov_after) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/overview",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(ov_after["unlock_all"], true);

    // WebShop dynamically reflects unlock_all without restarting!
    let (status, _, _, cat_unlock) = http_call_from(
        None,
        addr,
        "GET",
        "/api/v1/catalog",
        Some(ws_token.as_str()),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(cat_unlock["mode"], "unlock_all");

    // 4. Dynamic Shop Item Price & Currency Override + Scheduled % Sale Campaign + TLShop Flash Sale!
    let (status, _, _, ov_set) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/shop/override",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "Flip Vàng -> Xu at 2,000",
            "item_key": 1_600_283,
            "price": 2_000,
            "ref_price": 0,
            "currency": 0,
            "enabled": true,
            "note": "p522 override test"
        })),
    )
    .await;
    assert_eq!(status, 200, "{ov_set}");
    assert_eq!(ov_set["override"]["price"], 2_000);
    assert_eq!(ov_set["override"]["currency"], 0);

    let now_ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let (status, _, _, camp_res) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/shop/campaigns/create",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "50% Xu Sale",
            "name": "Siêu Sale Xu -50%",
            "discount_percent": 50,
            "target_scope": "cash",
            "start_utc": now_ts - 60,
            "end_utc": now_ts + 3600,
            "enabled": true
        })),
    )
    .await;
    assert_eq!(status, 200, "{camp_res}");
    let camp_id = camp_res["campaign"]["id"].as_i64().unwrap();

    // Verify /api/admin/shop/items reflects 50% active discount (`2,000 -> 1,000 Xu`)!
    let (status, _, _, items_res) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/shop/items?overridden_only=1",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200, "{items_res}");
    let row = &items_res["items"][0];
    assert_eq!(row["item_key"], 1_600_283);
    assert_eq!(row["effective_currency"], 0);
    assert_eq!(row["effective_price"], 1_000);
    assert_eq!(row["active_discount_percent"], 50);

    // Toggle campaign off -> effective_price reverts to 2,000 Xu; then delete campaign & override!
    let (status, _, _, _) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/shop/campaigns/toggle",
        Some(&admin_token),
        Some(&json!({"id": camp_id, "enabled": false})),
    )
    .await;
    assert_eq!(status, 200);
    let (status, _, _, items_after_tog) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/shop/items?overridden_only=1",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(items_after_tog["items"][0]["effective_price"], 2_000);

    let (status, _, _, _) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/shop/campaigns/delete",
        Some(&admin_token),
        Some(&json!({"id": camp_id})),
    )
    .await;
    assert_eq!(status, 200);
    let (status, _, _, _) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/shop/override-delete",
        Some(&admin_token),
        Some(&json!({"item_key": 1_600_283})),
    )
    .await;
    assert_eq!(status, 200);

    // TLShop Flash Sale upsert + list + delete!
    let (status, _, _, tl_up) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/shop/tlshop/upsert",
        Some(&admin_token),
        Some(&json!({
            "actor": "owner",
            "reason": "TLShop Flash Sale",
            "sys_item_id": 151_705,
            "title": "Cần câu VIP Flash",
            "desc_text": "Giảm 85% giờ vàng",
            "qty": 1,
            "duration_days": 30,
            "grade": 3,
            "currency": 0,
            "orig_price": 10_000,
            "sale_price": 1_500,
            "badge_text": "-85%",
            "is_hot": true,
            "start_utc": now_ts - 60,
            "end_utc": now_ts + 3600,
            "enabled": true
        })),
    )
    .await;
    assert_eq!(status, 200, "{tl_up}");
    let tl_key = tl_up["item"]["tl_item_key"].as_u64().unwrap();

    let (status, _, _, tl_list) = http_call_from(
        None,
        addr,
        "GET",
        "/api/admin/shop/tlshop",
        Some(&admin_token),
        None,
    )
    .await;
    assert_eq!(status, 200, "{tl_list}");
    assert_eq!(tl_list["items"].as_array().unwrap().len(), 1);
    assert_eq!(tl_list["items"][0]["badge_text"], "-85%");

    let (status, _, _, tl_del) = http_call_from(
        None,
        addr,
        "POST",
        "/api/admin/shop/tlshop/delete",
        Some(&admin_token),
        Some(&json!({"tl_item_key": tl_key})),
    )
    .await;
    assert_eq!(status, 200, "{tl_del}");
    assert_eq!(tl_del["deleted"], true);

    stop_tx.send_replace(true);
    server_task.await.unwrap().unwrap();
    worker.shutdown().await.unwrap();

    // Reopen Store to verify schema 13 cash ledger invariants & persisted unlock_all_override!
    let reopened = Store::open_existing(&db).unwrap();
    assert_eq!(reopened.get_unlock_all_override().unwrap(), Some(true));
    assert_eq!(reopened.get_cash(player_a_id).unwrap(), 64_850);
}
