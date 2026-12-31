use super::{
    BOT_DISPLAY_NAMES, BotAction, BotBrain, BotDifficulty, BotLocale, BotManager, BotMode,
    BotPreferenceStore, BrainWorld, CellKind, Facing, FloorItem, MAX_BOT_ACCOUNTS,
    POPULAR_BOT_CHARACTERS, PeerLifeState, PeerStatus, UDP_MOVE_FRAME_LEN, bot_cosmetics_for_index,
    bot_cosmetics_for_index_and_char, bot_identity, bot_identity_for_locale,
    bot_index_for_any_name, bot_level_for_index, bot_pet_for_index,
    brain::{BotLifeState, MIN_TRAP_BEFORE_ENEMY_POP_MS, tile_center_pixels},
    decode_udp_movement, encode_udp_movement, encode_udp_movement_raw, is_reserved_bot_login,
};
use crate::{
    FixturePin,
    account_bridge::local::native::fixtures,
    accounts::{Admin, Player, Store, TEST_SERIAL},
    ingame_tls::bot_cmd::{
        BOT_HELP_NOTICE, BOT_HOST_ONLY_NOTICE, BOT_MATCH_OFF_NOTICE, BOT_MATCH_ON_NOTICE,
        BOT_NOT_IN_WAITING_ROOM, BOT_OFF_NOTICE, BOT_ROOM_ONLY_MATCH_NOTICE, execute_bot_command,
        is_bot_chat_text, try_decode_bot_command,
    },
    room_registry::RoomId,
};
use kr_tunnel::prelogin;
use kr_wire::{Packet, Width, Width::*, read_uint, write_uint};
use std::{
    collections::HashSet,
    fs::{self, OpenOptions},
    io::{self, Write},
    net::{Ipv4Addr, SocketAddrV4, UdpSocket as StdUdpSocket},
    os::unix::fs::OpenOptionsExt,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::AsyncReadExt,
    net::UdpSocket,
    sync::watch,
    time::{sleep, timeout},
};
use zeroize::Zeroizing;

static TEMP_SEQ: AtomicUsize = AtomicUsize::new(1);
static LIVE_E2E_SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "kr-bot-ai-{label}-{}-{seq}-{nanos}",
            std::process::id()
        ));
        crate::platform::provision_private_dir(&path).expect("private temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn hex_decode(raw: &str) -> Vec<u8> {
    assert_eq!(raw.len() % 2, 0);
    (0..raw.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&raw[i..i + 2], 16).expect("hex byte"))
        .collect()
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn fields(items: &[(u64, Width)]) -> Vec<u8> {
    items
        .iter()
        .flat_map(|&(v, w)| write_uint(v, w).expect("wire uint"))
        .collect()
}

fn get_u(body: &[u8], at: usize, width: Width) -> u64 {
    let n = match width {
        U8 => 1,
        U16 => 2,
        U32 => 4,
        U64 => 8,
    };
    read_uint(&body[at..at + n], width).expect("read wire uint")
}

#[test]
fn udp_movement_encoder_matches_captured_wine_golden_hex_and_roundtrips() {
    // Golden frame #1 captured from active Wine client (`CP046`/`CP047` / `f1e-5fam-active-wine.json`):
    // slot=0, key_xor=0x38, move_flag=0x00, pixel_x=0 (col=0), pixel_y=119 (row=2), anim=0x17, tick=0x11 -> crc=0x07
    let golden_0 = "1001000000380000000000770017001107";
    let encoded_0 = encode_udp_movement_raw(0, 0x38, 0x00, 0, 119, 0x17, 0x11);
    assert_eq!(hex_encode(&encoded_0), golden_0);
    let parsed_0 = decode_udp_movement(&encoded_0).expect("valid golden #1");
    assert_eq!(parsed_0.slot, 0);
    assert_eq!(parsed_0.key_xor, 0x38);
    assert_eq!((parsed_0.row, parsed_0.col), (2, 0));
    assert_eq!((parsed_0.pixel_x, parsed_0.pixel_y), (0, 119));
    assert_eq!(parsed_0.anim_state, 0x17);
    assert_eq!(parsed_0.tick, 0x11);

    // Golden frame #2 captured from active Wine client:
    // slot=1, key_xor=0x3b, move_flag=0x00, pixel_x=560 (col=14), pixel_y=439 (row=10), anim=0x0e, tick=0x62 -> crc=0x15
    let golden_1 = "10010100003b0001003002b7010e006215";
    let encoded_1 = encode_udp_movement(
        1,
        0xDEAD_BE3A,
        0x0000_0001,
        false,
        560,
        439,
        Facing::Right,
        0x62,
    );
    assert_eq!(hex_encode(&encoded_1), golden_1);
    let parsed_1 = decode_udp_movement(&encoded_1).expect("valid golden #2");
    assert_eq!(parsed_1.slot, 1);
    assert_eq!(parsed_1.key_xor, 0x3b);
    assert_eq!((parsed_1.row, parsed_1.col), (10, 14));
    assert_eq!((parsed_1.pixel_x, parsed_1.pixel_y), (560, 439));
    assert_eq!(parsed_1.anim_state, 0x0e);
    assert_eq!(parsed_1.tick, 0x62);

    // Moving frame uses move_flag = 0x3a and moving anim_state (0x14..=0x17).
    let (px, py) = tile_center_pixels(5, 7);
    let moving_pkt =
        encode_udp_movement(3, 0x1234_5678, 0x0000_0040, true, px, py, Facing::Left, 9);
    assert_eq!(moving_pkt[8], 0x3a);
    assert_eq!(moving_pkt[13], 0x14);
    assert_eq!(moving_pkt[5], 0x78 ^ 0x40);
    let decoded_moving = decode_udp_movement(&moving_pkt).expect("valid moving frame");
    assert_eq!(
        (decoded_moving.slot, decoded_moving.row, decoded_moving.col),
        (3, 5, 7)
    );

    // Reject corrupted CRC-8, wrong selector, or wrong packet length.
    let mut bad_crc = moving_pkt;
    bad_crc[16] ^= 0x01;
    assert!(decode_udp_movement(&bad_crc).is_none());
    let mut bad_sel = moving_pkt;
    bad_sel[1] = 0x02;
    bad_sel[16] = kr_wire::crc8(0, &bad_sel[..16]);
    assert!(decode_udp_movement(&bad_sel).is_none());
    assert!(decode_udp_movement(&moving_pkt[..16]).is_none());

    // Verify 80ms rate-limiter stays <= 13 pkt/s (strictly inside CP377 <= 27 pkt/s budget).
    let world = BrainWorld::new(15, 13);
    let mut brain = BotBrain::new(0, 0, BotDifficulty::Pro, 0, 0, world, 42);
    brain.target_tile = Some((0, 10));
    brain.moving = true;
    let mut emitted = 0usize;
    for now_ms in (0..1000).step_by(10) {
        if let Some(pkt) = brain.step_udp_movement(now_ms, 0xAA, 0x55) {
            assert_eq!(pkt.len(), UDP_MOVE_FRAME_LEN);
            assert!(decode_udp_movement(&pkt).is_some());
            emitted += 1;
        }
    }
    assert!(
        (12..=13).contains(&emitted),
        "expected ~12.5 pkt/s over 1000ms, got {emitted}"
    );
}

#[test]
fn reserved_bot_identities_fit_949x_hud_budget_and_block_user_registration() {
    let _serial = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(BOT_DISPLAY_NAMES.len(), MAX_BOT_ACCOUNTS);
    assert_eq!(POPULAR_BOT_CHARACTERS.len(), 31);
    for hidden in [3000u16, 3001, 3002, 3003, 3004] {
        assert!(
            POPULAR_BOT_CHARACTERS.contains(&hidden),
            "hidden character {hidden} must be in POPULAR_BOT_CHARACTERS"
        );
    }

    let mut seen_names_global = HashSet::new();
    for locale in BotLocale::ALL {
        let mut seen_logins = HashSet::new();
        for idx in 0..MAX_BOT_ACCOUNTS {
            let ident = bot_identity_for_locale(idx, locale);
            assert!(is_reserved_bot_login(&ident.login));
            assert!(seen_logins.insert(ident.login.clone()));
            assert!(
                seen_names_global.insert(ident.display_name),
                "duplicate bot display name across VI/EN/KO pools: {}",
                ident.display_name
            );
            assert_eq!(bot_index_for_any_name(ident.display_name), Some(idx));
            let encoded_949x = kr_wire::kr00967::text949x::encode_name(ident.display_name)
                .unwrap_or_else(|e| {
                    panic!("failed encoding {} ({:?}): {e}", ident.display_name, locale)
                });
            let decoded_back = kr_wire::kr00967::text949x::decode(&encoded_949x)
                .expect("949x bot name roundtrips");
            assert_eq!(decoded_back, ident.display_name);
            assert!(
                (5..=12).contains(&encoded_949x.len()),
                "bot display name {} ({:?}) encoded to {} bytes (must be 5..=12)",
                ident.display_name,
                locale,
                encoded_949x.len()
            );
            let pet = bot_pet_for_index(idx, &encoded_949x).expect("valid bot pet");
            assert!(pet.encode_blob().is_ok());
            assert!((20..=50).contains(&bot_level_for_index(idx, BotDifficulty::Easy)));
            assert!((305..=445).contains(&bot_level_for_index(idx, BotDifficulty::Pro)));
        }
    }
    for (idx, &char_key) in POPULAR_BOT_CHARACTERS.iter().enumerate() {
        let cosmetics = bot_cosmetics_for_index_and_char(idx, char_key);
        assert_eq!(cosmetics.slot_decos.len(), 4);
        assert_eq!(cosmetics.bomb_decos.len(), 1);
        assert!(cosmetics.char_decos.len() >= 3);
        let raw = cosmetics.encode().expect("cosmetics encode cleanly");
        assert_eq!(
            kr_wire::kr00967::SlotAccessoryPacket::decode(&raw).unwrap(),
            cosmetics
        );
    }
    for idx in 0..MAX_BOT_ACCOUNTS {
        let cosmetics = bot_cosmetics_for_index(idx);
        assert!(
            cosmetics.encode().is_ok(),
            "bot cosmetics at {idx} must encode cleanly"
        );
    }

    // Normal player registration cannot claim `__bot_*`, whereas internal BotManager can.
    let temp = TempDir::new("reserved-accounts");
    let db = temp.0.join("accounts.sqlite");
    let mut store = Store::open(&db).expect("init accounts db");
    let audit = Admin {
        actor: "public-launcher",
        reason: "player signup",
    };
    store.begin_instance(&audit, 100).expect("begin instance");
    assert!(
        store
            .create_account(&audit, "__bot_01", "FakeBot", b"ValidPass1234!", None)
            .is_err(),
        "public registration must reject __bot_ prefix"
    );
    assert!(
        store
            .create_account(&audit, "__BOT_custom", "FakeBot2", b"ValidPass1234!", None)
            .is_err(),
        "case-insensitive __bot_ prefix must also be blocked"
    );
    let ident0 = bot_identity(0);
    store
        .ensure_bot_account(&ident0.login, ident0.display_name, b"InternalBotPass1234!")
        .expect("internal bot provisioning succeeds");
    let authed = store
        .login(&ident0.login, b"InternalBotPass1234!", 60, 2_500_000_000)
        .expect("bot account authenticates")
        .player;
    assert_eq!(authed.display_name, ident0.display_name);
}

#[test]
fn layer1_never_self_traps_in_dead_end_and_escapes_when_escape_exists() {
    // 1. 2-tile sealed dead-end corridor: (1,1) and (1,2) surrounded by solid walls, soft box at (1,3).
    // Placing even a power-1 or power-2 bomb at (1,2) leaves zero safe tiles outside the ray!
    let mut dead_end = BrainWorld::new(7, 5);
    for r in 0..5 {
        for c in 0..7 {
            dead_end.set_cell(r, c, CellKind::Solid);
        }
    }
    dead_end.set_cell(1, 1, CellKind::Empty);
    dead_end.set_cell(1, 2, CellKind::Empty);
    dead_end.set_cell(1, 3, CellKind::SoftBox { hits: 1 });
    dead_end.set_cell(2, 2, CellKind::SoftBox { hits: 1 });

    let mut trapped_brain = BotBrain::new(0, 0, BotDifficulty::Pro, 1, 2, dead_end, 7);
    trapped_brain.stats.power = 2;
    assert_eq!(
        trapped_brain.verify_escape_after_bomb(100, 1, 2, 2),
        None,
        "dead-end corridor must fail escape check"
    );
    let actions = trapped_brain.poll_actions(100);
    assert!(
        !actions
            .iter()
            .any(|a| matches!(a, BotAction::PlaceBomb118 { .. })),
        "bot must NEVER self-trap in a dead end: {actions:?}"
    );

    // 2. Open an L-corner safe tile at (2, 1): walking (1,2) -> (1,1) -> (2,1) escapes the blast ray!
    let mut l_escape = trapped_brain.world.clone();
    l_escape.set_cell(2, 1, CellKind::Empty);
    let mut safe_brain = BotBrain::new(0, 0, BotDifficulty::Pro, 1, 2, l_escape, 7);
    safe_brain.stats.power = 2;
    assert_eq!(
        safe_brain.verify_escape_after_bomb(100, 1, 2, 2),
        Some((1, 1))
    );
    let actions = safe_brain.poll_actions(100);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, BotAction::PlaceBomb118 { row: 1, col: 2, .. })),
        "bot with verified L-corner escape should place farming bomb: {actions:?}"
    );
    assert_eq!(safe_brain.target_tile, Some((1, 1)));
}

#[test]
fn layer1_propagates_chain_detonation_eta_and_dodges_linked_ray() {
    let mut world = BrainWorld::new(9, 9);
    // Bomb #1 at (2, 2), power=3, exploding in 450ms!
    // Bomb #2 at (2, 4), power=3, BnbEmu-aligned 2600ms fuse, linked inside Bomb #1's East ray!
    world.bombs.insert(
        1,
        super::LiveBomb {
            id: 1,
            owner: 1,
            row: 2,
            col: 2,
            power: 3,
            detonate_at_ms: 1450,
        },
    );
    world.bombs.insert(
        2,
        super::LiveBomb {
            id: 2,
            owner: 1,
            row: 2,
            col: 4,
            power: 3,
            detonate_at_ms: 3600,
        },
    );

    // Tile (4, 4) lies ONLY in Bomb #2's South ray.
    let mut normal_bot = BotBrain::new(0, 0, BotDifficulty::Normal, 4, 4, world.clone(), 11);
    assert_eq!(normal_bot.danger_eta_ms(1000, 4, 4), Some(450));
    let _ = normal_bot.poll_actions(1000);
    assert!(
        matches!(normal_bot.target_tile, Some((4, 3) | (4, 5))),
        "chain-aware Normal bot must immediately step perpendicular out of linked ray, got {:?}",
        normal_bot.target_tile
    );

    // Easy bot has simpler 1-step danger awareness (no chain ETA propagation), seeing 2600ms on (4,4),
    // yet still dodges out of Bomb #2's ray!
    let mut easy_bot = BotBrain::new(0, 0, BotDifficulty::Easy, 4, 4, world, 11);
    assert_eq!(easy_bot.danger_eta_ms(1000, 4, 4), Some(2600));
    let _ = easy_bot.poll_actions(1000);
    assert!(matches!(easy_bot.target_tile, Some((4, 3) | (4, 5))));
}

#[test]
fn layer1_and_layer3_bubble_trap_hit_detection_needle_rescue_and_pop() {
    // 1. Blast hit detection -> SendTrap17 + soft-box destruction + hidden item reveal + Needle escape!
    let mut world = BrainWorld::new(9, 9);
    world.set_cell(3, 5, CellKind::SoftBox { hits: 1 });
    world.items.insert(
        7,
        FloorItem {
            index: 7,
            row: 3,
            col: 5,
            kind: 2,
            revealed: false,
        },
    );
    let mut hard_bot = BotBrain::new(0, 0, BotDifficulty::Hard, 3, 3, world, 99);
    hard_bot.has_needle = true;
    hard_bot.on_bomb_spawned(10, 1, 3, 4, 2, 1000);

    let hit_actions = hard_bot.on_bomb_exploded(10, 4000);
    assert_eq!(hit_actions.len(), 1);
    assert!(matches!(hit_actions[0], BotAction::SendTrap17 { .. }));
    assert!(matches!(hard_bot.life, BotLifeState::Trapped { .. }));
    assert_eq!(hard_bot.world.cell(3, 5), CellKind::Empty);
    assert!(hard_bot.world.items[&7].revealed);

    // Before 800ms reaction minimum, Needle does not fire instantaneously (bubble animation visible!).
    assert!(hard_bot.poll_actions(4500).is_empty());
    // After 1250ms upper bound, Hard bot pops Needle (`SendNeedleEscape`) and returns to `Alive`.
    let pop_actions = hard_bot.poll_actions(5400);
    assert!(
        pop_actions
            .iter()
            .any(|a| matches!(a, BotAction::SendNeedleEscape { .. }))
    );
    assert_eq!(hard_bot.life, BotLifeState::Alive);
    assert!(!hard_bot.has_needle);
    assert_eq!(hard_bot.invulnerable_until_ms, 5400 + 990);
    assert_eq!(hard_bot.release_lock_until_ms, 5400 + 480);
    assert!(hard_bot.poll_actions(5500).is_empty());

    // 2. Easy bot (`use_active_items == false`) does NOT pop Needle, gets rescued when a teammate touches its tile!
    let mut easy_bot = BotBrain::new(0, 0, BotDifficulty::Easy, 2, 2, BrainWorld::new(7, 7), 55);
    easy_bot.has_needle = true;
    easy_bot.on_bomb_spawned(11, 1, 2, 2, 1, 0);
    let _ = easy_bot.on_bomb_exploded(11, 3000);
    assert!(matches!(easy_bot.life, BotLifeState::Trapped { .. }));
    assert!(easy_bot.poll_actions(4200).is_empty());

    let (px, py) = tile_center_pixels(2, 2);
    easy_bot.world.peers.insert(
        2,
        PeerStatus {
            slot: 2,
            team: 0, // Same team -> teammate rescue!
            pixel_x: px,
            pixel_y: py,
            row: 2,
            col: 2,
            prev_tile: None,
            life: PeerLifeState::Alive,
            last_seen_ms: 4300,
        },
    );
    let rescue_actions = easy_bot.poll_actions(4300);
    assert!(matches!(
        rescue_actions.as_slice(),
        [BotAction::SendRescue18 {
            rescuer_slot: 2,
            ..
        }]
    ));
    assert_eq!(easy_bot.life, BotLifeState::Alive);

    // 3. Enemy touching a trapped bot pops the bubble (`SendDeath19`).
    easy_bot.on_bomb_spawned(12, 1, 2, 2, 1, 5000);
    let _ = easy_bot.on_bomb_exploded(12, 8000);
    easy_bot.world.peers.clear();
    easy_bot.world.peers.insert(
        3,
        PeerStatus {
            slot: 3,
            team: 3, // Opposing team -> pop-kill!
            pixel_x: px,
            pixel_y: py,
            row: 2,
            col: 2,
            prev_tile: None,
            life: PeerLifeState::Alive,
            last_seen_ms: 8600,
        },
    );
    let death_actions = easy_bot.poll_actions(8000 + super::brain::MIN_TRAP_BEFORE_ENEMY_POP_MS);
    assert!(matches!(
        death_actions.as_slice(),
        [BotAction::SendDeath19 { .. }]
    ));
    assert_eq!(easy_bot.life, BotLifeState::Dead);
}

#[test]
fn flame_window_catches_bot_entering_water_after_explosion_packet() {
    let mut bot = BotBrain::new(0, 0, BotDifficulty::Easy, 2, 4, BrainWorld::new(7, 7), 123);
    bot.on_bomb_spawned(77, 1, 2, 2, 1, 0);
    assert!(bot.on_bomb_exploded(77, 100).is_empty());

    // The movement update arrives after S2C 158; the bot is now visibly on
    // the adjacent flame cell but still inside the 570 ms damage window.
    bot.row = 2;
    bot.col = 3;
    let actions = bot.poll_actions(500);
    assert!(matches!(actions.as_slice(), [BotAction::SendTrap17 { .. }]));
    assert!(matches!(bot.life, BotLifeState::Trapped { .. }));
}

#[test]
fn layer2_and_layer3_priority_ordering_rescue_over_pop_over_item_farming() {
    let mut world = BrainWorld::new(11, 11);
    // Revealed Needle item 2 tiles East at (5, 7)
    world.items.insert(
        1,
        FloorItem {
            index: 1,
            row: 5,
            col: 7,
            kind: 145,
            revealed: true,
        },
    );
    // Trapped enemy 2 tiles South at (7, 5)
    let (ex, ey) = tile_center_pixels(7, 5);
    world.peers.insert(
        1,
        PeerStatus {
            slot: 1,
            team: 3,
            pixel_x: ex,
            pixel_y: ey,
            row: 7,
            col: 5,
            prev_tile: None,
            life: PeerLifeState::Trapped { since_ms: 100 },
            last_seen_ms: 100,
        },
    );
    // Trapped teammate 3 tiles West at (5, 2)
    let (tx, ty) = tile_center_pixels(5, 2);
    world.peers.insert(
        2,
        PeerStatus {
            slot: 2,
            team: 0,
            pixel_x: tx,
            pixel_y: ty,
            row: 5,
            col: 2,
            prev_tile: None,
            life: PeerLifeState::Trapped { since_ms: 100 },
            last_seen_ms: 100,
        },
    );

    let mut bot = BotBrain::new(0, 0, BotDifficulty::Pro, 5, 5, world, 123);
    // 1. Teammate rescue beats enemy pop AND item pickup!
    let _ = bot.poll_actions(1000);
    assert_eq!(bot.target_tile, Some((5, 4)));

    // 2. Once teammate is rescued (`S->C 170 subtype=18`), enemy bubble pop beats item pickup!
    bot.on_peer_life170(18, 2, None, None, 1100);
    let _ = bot.poll_actions(1200);
    assert_eq!(bot.target_tile, Some((6, 5)));

    // 3. Once enemy is eliminated (`S->C 170 subtype=19`), bot rushes the revealed Needle item!
    bot.on_peer_life170(19, 1, None, None, 1300);
    let _ = bot.poll_actions(1400);
    assert_eq!(bot.target_tile, Some((5, 6)));

    // 4. Walking onto the item tile emits `ClaimItem124`, and `on_item_picked_up` updates live stats!
    bot.row = 5;
    bot.col = 7;
    let claim = bot.poll_actions(1600);
    assert!(claim.iter().any(|a| matches!(
        a,
        BotAction::ClaimItem124 {
            index: 1,
            kind: 145,
            ..
        }
    )));
    bot.on_item_picked_up(0, 1, 145);
    bot.on_item_picked_up(0, 2, 0); // +1 bomb capacity
    bot.on_item_picked_up(0, 3, 1); // +1 blast range
    bot.on_item_picked_up(0, 4, 2); // +1 roller speed
    assert!(bot.has_needle);
    assert_eq!(bot.stats.capacity, 2);
    assert_eq!(bot.stats.power, 2);
    assert_eq!(bot.stats.speed, 6);
}

#[test]
fn bot_farms_from_a_safe_end_instead_of_stalling_at_unsafe_spawn() {
    // Desert05 T-junction, Patrit14 short corridor, sealed control.
    for (branch, power, can_escape) in [(true, 2, true), (false, 2, true), (false, 3, false)] {
        let mut world = BrainWorld::new(7, 7);
        for r in 0..7 {
            for c in 0..7 {
                world.set_cell(r, c, CellKind::SoftBox { hits: 1 });
            }
        }
        for (r, c) in [(3, 3), (3, 2), (3, 4), if branch { (2, 3) } else { (3, 1) }] {
            world.set_cell(r, c, CellKind::Empty);
        }
        let mut bot = BotBrain::new(4, 3, BotDifficulty::Hard, 3, 3, world, 42);
        bot.stats.power = power;
        assert!(bot.verify_escape_after_bomb(0, 3, 3, power).is_none());
        let mut placed = false;
        for t in (0..4000).step_by(40) {
            let can_escape_before = bot
                .verify_escape_after_bomb(t, bot.row, bot.col, power)
                .is_some();
            if bot
                .poll_actions(t)
                .iter()
                .any(|a| matches!(a, BotAction::PlaceBomb118 { .. }))
            {
                assert!(can_escape_before);
                assert_eq!(bot.active_own_bombs_at(t), 1);
                placed = true;
                break;
            }
            bot.step_udp_movement(t, 1, 1);
        }
        assert_eq!(placed, can_escape, "branch={branch}, power={power}");
    }
}

#[test]
fn bot_crosses_open_ground_to_engage_a_distant_opponent() {
    for (team, gap, expected_attack) in [(3, 15, true), (3, 2, true), (3, 0, false), (0, 15, false)]
    {
        let mut world = BrainWorld::new(15, 13);
        // A partial wall requires moving away from the opponent first.
        for col in gap..15 {
            world.set_cell(6, col, CellKind::Solid);
        }
        let (x, y) = tile_center_pixels(0, 14);
        world.peers.insert(
            1,
            PeerStatus {
                slot: 1,
                team,
                pixel_x: x,
                pixel_y: y,
                row: 0,
                col: 14,
                prev_tile: None,
                life: PeerLifeState::Alive,
                last_seen_ms: 0,
            },
        );
        let mut bot = BotBrain::new(4, 0, BotDifficulty::Hard, 12, 7, world, 42);
        let mut attacked = false;
        for tick in (0..15000).step_by(40) {
            if bot
                .poll_actions(tick)
                .iter()
                .any(|a| matches!(a, BotAction::PlaceBomb118 { .. }))
            {
                attacked = true;
                break;
            }
            bot.step_udp_movement(tick, 1, 1);
        }
        assert_eq!(
            attacked, expected_attack,
            "stopped at {},{}",
            bot.row, bot.col
        );
        if !expected_attack {
            assert_eq!((bot.row, bot.col), (12, 7));
        }
    }
}

#[test]
fn layer4_difficulty_profiles_enforce_cadence_bomb_caps_and_corridor_prediction() {
    assert_eq!(BotDifficulty::Easy.profile().decision_tick_ms, 360);
    assert_eq!(BotDifficulty::Normal.profile().decision_tick_ms, 230);
    assert_eq!(BotDifficulty::Hard.profile().decision_tick_ms, 140);
    assert_eq!(BotDifficulty::Pro.profile().decision_tick_ms, 90);
    assert_eq!(BotDifficulty::Easy.profile().max_simultaneous_bombs, 1);

    // Narrow corridor along row 3 with walls on rows 2 & 4 (except col 1 escape):
    // Enemy at (3, 5) moving West (`prev_tile = (3, 6)` -> predicted next tile `(3, 4)`).
    // Bot at (3, 2) with `power = 2`: blast reaches `(3, 4)` (predicted tile) but NOT `(3, 5)` (current tile)!
    let mut world = BrainWorld::new(9, 7);
    for c in 3..8 {
        world.set_cell(2, c, CellKind::Solid);
        world.set_cell(4, c, CellKind::Solid);
    }
    let (ex, ey) = tile_center_pixels(3, 5);
    world.peers.insert(
        1,
        PeerStatus {
            slot: 1,
            team: 3,
            pixel_x: ex,
            pixel_y: ey,
            row: 3,
            col: 5,
            prev_tile: Some((3, 6)),
            life: PeerLifeState::Alive,
            last_seen_ms: 500,
        },
    );

    // Pro/Hard bot predicts enemy arrival at choke point `(3, 4)` and places a cut-off trap bomb at `(3, 2)`!
    let mut pro_bot = BotBrain::new(0, 0, BotDifficulty::Pro, 3, 2, world.clone(), 77);
    pro_bot.stats.power = 2;
    let pro_actions = pro_bot.poll_actions(1000);
    assert!(
        pro_actions.iter().any(|a| matches!(
            a,
            BotAction::PlaceBomb118 {
                row: 3,
                col: 2,
                power: 2
            }
        )),
        "Pro bot must place predictive corridor cut-off bomb: {pro_actions:?}"
    );

    // Easy bot (`corridor_trapping == false`) does not place a predictive choke-point trap at `(3, 2)`.
    let mut easy_bot = BotBrain::new(0, 0, BotDifficulty::Easy, 3, 2, world, 0);
    easy_bot.stats.power = 2;
    for t in [1000, 1400, 1800] {
        let easy_actions = easy_bot.poll_actions(t);
        assert!(
            !easy_actions
                .iter()
                .any(|a| matches!(a, BotAction::PlaceBomb118 { .. })),
            "Easy bot must not place predictive corridor trap: {easy_actions:?}"
        );
    }
}

#[tokio::test]
async fn tier3_tier2_tier1_bot_commands_and_sqlite_preferences_enforce_host_and_mode_rules() {
    assert!(is_bot_chat_text("!bot"));
    assert!(is_bot_chat_text("  !BOT add hard 2 "));
    assert!(is_bot_chat_text(".bot match off"));
    assert!(is_bot_chat_text("@bot fill pro"));
    assert!(!is_bot_chat_text("!bottle"));
    assert!(!is_bot_chat_text("hello !bot"));
    assert!(is_bot_chat_text("/bot"));
    assert!(is_bot_chat_text("  /BOT add hard 2 "));
    assert!(!is_bot_chat_text("/bottle"));
    assert!(!is_bot_chat_text("hello /bot"));

    let raw18 = {
        let encoded = kr_wire::kr00967::text949x::encode("/bot match off").unwrap();
        let mut b = fields(&[(encoded.len() as u64, U16)]);
        b.extend(kr_wire::kr00967::encode_bytes(&encoded).unwrap());
        b
    };
    assert_eq!(
        try_decode_bot_command(&raw18).unwrap().as_deref(),
        Some("/bot match off")
    );

    let decode_notice = |pkt28: &[u8]| -> String {
        let n = get_u(pkt28, 0, U16) as usize;
        let raw = kr_wire::kr00967::decode_bytes(&pkt28[2..2 + n]).unwrap();
        kr_wire::kr00967::text949x::decode(&raw).unwrap()
    };

    let temp = TempDir::new("tier-policy");
    let db_path = temp.0.join("accounts.sqlite");

    // Build a minimal Hub with 1 room owned by host `wire_id = 10`, with guest `wire_id = 20`.
    let prototype = crate::room_io::registry_foundation_tests::player_round_prototype_8();
    let hub = crate::room_service::Hub::new(
        &crate::room_service::Config {
            max_rooms: 4,
            round_profile: None,
            player_choices: true,
            capacity: Some(8),
            player_round: Some(crate::room_io::PlayerRoundConfig {
                pack_stats: None,
                characters: vec![0, 1],
            }),
        },
        prototype,
        None,
        None,
    )
    .unwrap();

    let host_player = Player {
        account_id: 101,
        player_id: 101,
        wire_id: 10,
        display_name: "HostOne".into(),
        profile_version: 1,
    };
    let guest_player = Player {
        account_id: 202,
        player_id: 202,
        wire_id: 20,
        display_name: "GuestTwo".into(),
        profile_version: 1,
    };
    let trial_player = Player {
        account_id: 0,
        player_id: 0,
        wire_id: 30,
        display_name: "TrialGuest".into(),
        profile_version: 1,
    };

    // 1. Tier 3 `BotMode::Off`: rejects `/bot` commands and disables matchmaking bot-fill.
    let mgr_off = BotManager::policy_only(
        BotMode::Off,
        BotDifficulty::Normal,
        Some(&db_path),
        hub.clone(),
    )
    .unwrap();
    assert!(!mgr_off.player_allows_matchmaking_bots(Some(101), "HostOne"));
    let reply_off = execute_bot_command(Some(&mgr_off), Some(&hub), &host_player, None, "/bot")
        .await
        .unwrap();
    assert_eq!(decode_notice(&reply_off), BOT_OFF_NOTICE);

    // 2. Tier 3 `BotMode::RoomOnly`: matchmaking bot-fill stays `false` even after `/bot match on`!
    let mgr_room = BotManager::policy_only(
        BotMode::RoomOnly,
        BotDifficulty::Normal,
        Some(&db_path),
        hub.clone(),
    )
    .unwrap();
    assert!(!mgr_room.player_allows_matchmaking_bots(Some(101), "HostOne"));
    let reply_ro_match = execute_bot_command(
        Some(&mgr_room),
        Some(&hub),
        &host_player,
        None,
        "/bot match on",
    )
    .await
    .unwrap();
    assert_eq!(decode_notice(&reply_ro_match), BOT_ROOM_ONLY_MATCH_NOTICE);
    assert!(!mgr_room.player_allows_matchmaking_bots(Some(101), "HostOne"));

    // 3. Tier 3 `BotMode::Full` + Tier 2 `/bot match off|on` SQLite persistence + guest cache:
    let mgr_full = BotManager::policy_only(
        BotMode::Full,
        BotDifficulty::Normal,
        Some(&db_path),
        hub.clone(),
    )
    .unwrap();
    assert!(mgr_full.player_allows_matchmaking_bots(Some(101), "HostOne"));
    assert!(mgr_full.player_allows_matchmaking_bots(None, "TrialGuest"));

    let help_reply =
        execute_bot_command(Some(&mgr_full), Some(&hub), &host_player, None, "/bot help")
            .await
            .unwrap();
    assert_eq!(decode_notice(&help_reply), BOT_HELP_NOTICE);

    let off_reply = execute_bot_command(
        Some(&mgr_full),
        Some(&hub),
        &host_player,
        None,
        "/bot match off",
    )
    .await
    .unwrap();
    assert_eq!(decode_notice(&off_reply), BOT_MATCH_OFF_NOTICE);
    assert!(!mgr_full.player_allows_matchmaking_bots(Some(101), "HostOne"));

    // Guest (`account_id == 0`) updates in-memory preference cache cleanly.
    let _ = execute_bot_command(
        Some(&mgr_full),
        Some(&hub),
        &trial_player,
        None,
        "/bot match off",
    )
    .await
    .unwrap();
    assert!(!mgr_full.player_allows_matchmaking_bots(None, "TrialGuest"));

    // Reopen `BotPreferenceStore` from SQLite sidecar -> registered player's `false` persisted!
    let reopened = BotPreferenceStore::open(Some(&db_path)).unwrap();
    assert!(!reopened.get(Some(101), "HostOne"));

    // A failed SQLite write must not change live matchmaking preferences.
    {
        let lock = rusqlite::Connection::open(BotPreferenceStore::sidecar_path(&db_path)).unwrap();
        lock.execute_batch("BEGIN IMMEDIATE").unwrap();
        let denied = execute_bot_command(
            Some(&mgr_full),
            Some(&hub),
            &host_player,
            None,
            "/bot match on",
        )
        .await;
        assert!(!mgr_full.player_allows_matchmaking_bots(Some(101), "HostOne"));
        assert!(!mgr_full.player_allows_matchmaking_bots(None, "HostOne"));
        assert_eq!(
            decode_notice(&denied.unwrap()),
            "[Bot] Không thể lưu tùy chọn lúc này. Vui lòng thử lại."
        );
        lock.execute_batch("ROLLBACK").unwrap();
        let reopened = BotPreferenceStore::open(Some(&db_path)).unwrap();
        assert!(!reopened.get(Some(101), "HostOne"));
    }

    let on_reply = execute_bot_command(
        Some(&mgr_full),
        Some(&hub),
        &host_player,
        None,
        "/bot match on",
    )
    .await
    .unwrap();
    assert_eq!(decode_notice(&on_reply), BOT_MATCH_ON_NOTICE);
    assert!(mgr_full.player_allows_matchmaking_bots(Some(101), "HostOne"));

    // 4. Tier 1 Waiting-Room & Host-Only Authorization:
    // Outside any room -> `BOT_NOT_IN_WAITING_ROOM`.
    let lobby_add = execute_bot_command(
        Some(&mgr_full),
        Some(&hub),
        &host_player,
        None,
        "/bot add 2",
    )
    .await
    .unwrap();
    assert_eq!(decode_notice(&lobby_add), BOT_NOT_IN_WAITING_ROOM);

    // Open a real room in `hub` with `host_player` (`wire_id = 10`) as host and `guest_player` (`20`) as guest!
    let create_payload = {
        let title = b"BotRoom";
        let mut p = fields(&[(title.len() as u64, U16)]);
        p.extend(kr_wire::kr00967::encode_bytes(title).unwrap());
        p.extend(fields(&[(0, U16)]));
        for v in [0u32, 0, 5, 8191, 0, 0, 0, u32::MAX, 0, 0, 0, 0] {
            p.extend(fields(&[(u64::from(v), U32)]));
        }
        p.extend([0u8; 4]);
        p
    };
    let (room_key, _shared, _host_session) = hub
        .select_fixture(81, &create_payload, 10)
        .expect("room creation admission");

    let join_payload = fields(&[
        (u64::from(room_key.session), U16),
        (u64::from(room_key.id.0), U32),
        (0, U16),
        (1, U8),
        (5, U16),
    ]);
    let (_g_key, _g_shared, _guest_session) = hub
        .select_fixture(82, &join_payload, 20)
        .expect("guest room join");

    // Non-host guest calling `/bot add`, `/bot fill`, `/bot diff`, or `/bot clear` is rejected!
    for cmd in ["/bot add 1", "/bot fill", "/bot diff hard", "/bot clear"] {
        let denied = execute_bot_command(
            Some(&mgr_full),
            Some(&hub),
            &guest_player,
            Some(room_key),
            cmd,
        )
        .await
        .unwrap();
        assert_eq!(decode_notice(&denied), BOT_HOST_ONLY_NOTICE, "cmd={cmd}");
    }
    let fake_key = crate::room_registry::RoomKey {
        session: 999,
        id: RoomId(999),
        generation: 1,
    };
    let missing_room = execute_bot_command(
        Some(&mgr_full),
        Some(&hub),
        &host_player,
        Some(fake_key),
        "/bot add 1",
    )
    .await
    .unwrap();
    assert_eq!(decode_notice(&missing_room), BOT_NOT_IN_WAITING_ROOM);
}

fn free_udp_addr() -> SocketAddrV4 {
    let sock = StdUdpSocket::bind("127.0.0.1:0").expect("bind ephemeral udp");
    match sock.local_addr().expect("local addr") {
        std::net::SocketAddr::V4(v4) => v4,
        _ => unreachable!(),
    }
}

struct TestWire {
    tx: quinn::SendStream,
    rx: quinn::RecvStream,
    send_seq: u32,
    recv_seq: u32,
    buf: Vec<u8>,
}

impl TestWire {
    async fn open(conn: &quinn::Connection, port: u16) -> io::Result<Self> {
        let (tx, mut rx) = prelogin::open(conn, port).await?;
        rx.read_exact(&mut [0u8; 15])
            .await
            .map_err(io::Error::other)?;
        Ok(Self {
            tx,
            rx,
            send_seq: 40,
            recv_seq: 43,
            buf: Vec::with_capacity(4096),
        })
    }

    async fn send(&mut self, opcode: u32, body: &[u8]) -> io::Result<()> {
        let raw =
            kr_wire::encode(&[0; 37], opcode, body, self.send_seq).map_err(io::Error::other)?;
        self.tx.write_all(&raw).await.map_err(io::Error::other)?;
        self.send_seq = self.send_seq.wrapping_add(3);
        Ok(())
    }

    async fn recv(&mut self) -> io::Result<Packet> {
        loop {
            if self.buf.len() >= 37 {
                let n = u32::from_le_bytes(self.buf[13..17].try_into().unwrap()) as usize;
                let total = 38 + n;
                if self.buf.len() >= total {
                    let raw: Vec<u8> = self.buf.drain(..total).collect();
                    let pkt = kr_wire::decode(&raw, self.recv_seq).map_err(io::Error::other)?;
                    self.recv_seq = self.recv_seq.wrapping_add(3);
                    return Ok(pkt);
                }
            }
            let mut scratch = [0u8; 2048];
            let Some(read_n) = self.rx.read(&mut scratch).await.map_err(io::Error::other)? else {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "stream closed",
                ));
            };
            if read_n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "eof"));
            }
            self.buf.extend_from_slice(&scratch[..read_n]);
        }
    }

    async fn recv_until<F>(
        &mut self,
        wait: Duration,
        label: &str,
        events_file: &std::path::Path,
        mut pred: F,
    ) -> Packet
    where
        F: FnMut(&Packet) -> bool,
    {
        let mut seen = Vec::new();
        timeout(wait, async {
            loop {
                let pkt = self.recv().await.unwrap_or_else(|e| {
                    let ev = fs::read_to_string(events_file).unwrap_or_default();
                    panic!("wire packet error at {label} (seen {seen:?}): {e}\nevents:\n{ev}");
                });
                seen.push(pkt.opcode);
                if pred(&pkt) {
                    return pkt;
                }
            }
        })
        .await
        .unwrap_or_else(|_| {
            let ev = fs::read_to_string(events_file).unwrap_or_default();
            panic!("timed out at {label} (seen opcodes: {seen:?})\nevents:\n{ev}");
        })
    }
}

async fn send_chat18(wire: &mut TestWire, text: &str) {
    let encoded = kr_wire::kr00967::text949x::encode(text).expect("encode 949x chat");
    let mut body = fields(&[(encoded.len() as u64, U16)]);
    body.extend(kr_wire::kr00967::encode_bytes(&encoded).expect("encode_bytes"));
    wire.send(18, &body).await.expect("send chat 18");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_human_and_ai_bots_play_full_round_kick_and_auto_despawn() {
    let _serial = LIVE_E2E_SERIAL.lock().await;
    let temp = TempDir::new("live-e2e");
    let db_path = temp.0.join("accounts.sqlite");
    let out_dir = temp.0.join("out");
    crate::platform::provision_private_dir(&out_dir).expect("private out dir");

    // 1. Initialize SQLite DB with 1 human account (`HumanOne` / `HumanHost`).
    {
        // Share the account fixture gate with the other tests creating users.
        // LIVE_E2E_SERIAL only coordinates the two bot servers.
        let _account_setup = TEST_SERIAL.lock().unwrap();
        let mut store = Store::open(&db_path).expect("init store");
        let admin = Admin {
            actor: "bot-e2e-test",
            reason: "create human host",
        };
        store.begin_instance(&admin, 100).expect("begin instance");
        store
            .create_account(&admin, "HumanOne", "HumanHost", b"HumanPassword1234!", None)
            .expect("create human account");
    }

    // 2. Generate self-signed TLS identity & build in-process `Validated` server with `BotMode::Full`.
    let (cert_der, key_pk8) = kr_tunnel::launch_tls::generate_identity().expect("tls identity");
    let cert_path = temp.0.join("cert.der");
    fs::write(&cert_path, &cert_der).expect("write cert");
    let key_path = temp.0.join("private.pk8");
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&key_path)
        .expect("open pk8")
        .write_all(&key_pk8)
        .expect("write pk8");

    let tls_addr = free_udp_addr();
    let relay_addr = free_udp_addr();
    let login_port = 19101u16;
    let channel_port = 19102u16;

    let pin = FixturePin {
        path: cert_path,
        sha256: crate::sha256_hex(&cert_der),
        bytes: cert_der.len(),
    };
    let prelogin_cfg = crate::ingame_tls::Config {
        friends_guest_only: false,
        bind: tls_addr,
        certificate: pin.clone(),
        private_key: key_path,
        max_connections: 16,
        max_unauthenticated: 8,
        max_per_ip: 16,
        prelogin_seconds: 15,
        admissions_per_ip_per_minute: 60,
        session_ttl_seconds: 300,
        session_idle_seconds: 180,
    };
    let relay_cfg = crate::authenticated_peer::Config {
        bind: relay_addr,
        advertise: relay_addr,
        max_peers: 32,
        route_capacity: 128,
        queue_messages: 32,
        send_budget: 64,
        pending_ms: 5000,
        lease_seconds: 120,
    };
    let authenticated = crate::authenticated_peer::Hub::new(&relay_cfg).expect("relay hub");
    let prototype = crate::room_io::registry_foundation_tests::player_round_prototype_8();
    let hub = crate::room_service::Hub::new(
        &crate::room_service::Config {
            max_rooms: 8,
            round_profile: None,
            player_choices: true,
            capacity: Some(8),
            player_round: Some(crate::room_io::PlayerRoundConfig {
                pack_stats: None,
                characters: vec![0, 1],
            }),
        },
        prototype,
        None,
        Some(authenticated.clone()),
    )
    .expect("room service hub");

    let account_template = Arc::new(
        kr_wire::kr00967::AccountTemplate::parse(
            &hex_decode(fixtures::AUTH),
            &hex_decode(fixtures::OWN),
            &hex_decode(fixtures::PLAYER),
        )
        .expect("account template"),
    );
    let reply_stub = crate::Reply {
        header: [0; 37],
        opcode: 0,
        payload: vec![0x5a],
    };
    let actor_packets = [
        "ready",
        "channel_list",
        "auth_A",
        "netinfo",
        "flags",
        "redirect",
        "channel",
    ]
    .into_iter()
    .map(|k| (k.to_owned(), reply_stub.clone()))
    .collect();

    let validated = crate::Validated {
        config: crate::Config {
            udp_relay: None,
            authenticated_relay: Some(relay_cfg),
            schema: "kr-rust-diagnostic-v1".into(),
            diagnostic_login_error_only: false,
            bind: Ipv4Addr::LOCALHOST,
            allowed_peers: vec![Ipv4Addr::LOCALHOST],
            network_scope: Default::default(),
            ports: vec![login_port, channel_port],
            max_connections: 16,
            idle_timeout_seconds: 20,
            write_timeout_ms: 2000,
            bootstrap: pin.clone(),
            login_error: pin.clone(),
            wcp_second: pin,
            diagnostic_local_lobby: None,
            bot_mode: BotMode::Full,
            initial_bots: 0,
            bot_difficulty: BotDifficulty::Hard,
            diagnostic_two_lobby: Some(crate::TwoLobbyConfig {
                wcp_ports: vec![],
                login_port,
                login_candidate_ports: vec![],
                channel_port,
                actors: vec![],
                fixed_room: None,
                managed_rooms: None,
                account_admission: Some(crate::account_serving::Config {
                    backup: None,
                    prelogin_tls: Some(prelogin_cfg),
                    public_launcher: None,
                    persist_character: false,
                    persist_matches: true,
                    database: db_path.clone(),
                    launch_socket: temp.0.join("launch.sock"),
                    launch_ttl_seconds: 60,
                    worker_queue_capacity: 32,
                    profile_mode: crate::account_serving::ProfileMode::DatabaseZero,
                    patched_949x_names: true,
                    max_sessions: Some(32),
                    diagnostic_identity_strings: Default::default(),
                    economy_policy: Default::default(),
                    shop_catalog: Default::default(),
                    economy_profile_path: None,
                    equipment_rules_path: None,
                    f6_events_policy: None,
                    f4_extended_policy: None,
                    f3_pve_policy: None,
                    f7_custom_map_policy: None,
                    f5_social_policy: None,
                    emit_lucci_135: false,
                    enable_b4_live_probe: false,
                    project_own291_level: false,
                    unlock_all_catalog: false,
                    player_full_game_mode: false,
                    web_shop: None,
                }),
            }),
        },
        bootstrap: {
            let mut hello = vec![0u8; 15];
            hello[0] = 0x69;
            hello[2] = 12;
            hello
        },
        error_header: [0; 37],
        wcp_second: vec![1; 15],
        lobby: None,
        bound: Some(crate::BoundProfiles {
            authenticated: Some(authenticated),
            account_template: Some(account_template),
            managed: Some(hub.clone()),
            actors: [(
                1,
                crate::ActorProfile {
                    identity: 1,
                    name: b"Template".to_vec(),
                    packets: actor_packets,
                    reported_login_ipv4: None,
                    configured_peer: Ipv4Addr::LOCALHOST,
                },
            )]
            .into(),
            legacy_peers: Default::default(),
            registry: Default::default(),
            rooms: None,
        }),
        accounts: None,
    };

    let out_for_server = out_dir.clone();
    let server_task = tokio::spawn(async move {
        let _ = crate::serve(validated, &out_for_server).await;
    });

    // Wait for service-state.json ready=true.
    timeout(Duration::from_secs(6), async {
        loop {
            if let Ok(bytes) = fs::read(out_dir.join("service-state.json"))
                && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes)
                && val["ready"] == true
            {
                break;
            }
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("in-process kr-service ready");

    // 3. Connect simulated human player over QUIC + companion UDP link!
    let client_ep =
        prelogin::endpoint(cert_der.clone(), kr_tunnel::UdpBackend::Native).expect("client ep");
    let conn = prelogin::connect(&client_ep, tls_addr.into())
        .await
        .expect("human quic connect");

    let mut login_wire = TestWire::open(&conn, login_port).await.expect("login wire");
    let mut login_body = fields(&[(0, U8), (1, U8)]);
    for (plain, key) in [
        (b"HumanOne".as_slice(), 0x1122_3344u32),
        (b"HumanPassword1234!".as_slice(), 0x4433_2211u32),
    ] {
        login_body.extend(fields(&[(plain.len() as u64, U16)]));
        login_body.extend(kr_wire::crypt(plain, key, false));
    }
    login_body.extend([0u8; 16]);
    login_body.extend(fields(&[(0, U32), (0x0200_007f, U32), (0, U8)]));
    login_wire.send(1, &login_body).await.expect("send login 1");
    let events_file = out_dir.join("rust-events.jsonl");
    let auth4 = login_wire
        .recv_until(Duration::from_secs(5), "auth4", &events_file, |p| {
            p.opcode == 4
        })
        .await;
    let human_id = get_u(&auth4.payload, 25, U32) as u32;
    let name_len = get_u(&auth4.payload, 29, U16) as usize;
    let echo = get_u(&auth4.payload, 86 + name_len, U32) as u32;

    login_wire.send(9, &[0u8; 8]).await.unwrap();
    let _ = login_wire
        .recv_until(Duration::from_secs(5), "login15", &events_file, |p| {
            p.opcode == 15
        })
        .await;
    let _ = login_wire
        .recv_until(Duration::from_secs(5), "login62", &events_file, |p| {
            p.opcode == 62
        })
        .await;
    login_wire.send(5, &[0u8; 9]).await.unwrap();
    let _ = login_wire
        .recv_until(Duration::from_secs(5), "login7", &events_file, |p| {
            p.opcode == 7
        })
        .await;
    login_wire.tx.finish().unwrap();

    let mut ch_wire = TestWire::open(&conn, channel_port)
        .await
        .expect("channel wire");
    drop(login_wire);

    let mut claim6 = fields(&[(1, U8), (255, U8), (name_len as u64, U16)]);
    claim6.extend(kr_wire::kr00967::encode_bytes(b"HumanHost").unwrap());
    claim6.extend(fields(&[
        (u64::from(human_id), U32),
        (u64::from(echo), U32),
        (1, U64),
        (0, U8),
        (0, U8),
        (1, U8),
        (0, U32),
        (0, U32),
        (0, U8),
        (0, U32),
    ]));
    ch_wire.send(6, &claim6).await.expect("send claim 6");
    let _ = ch_wire
        .recv_until(Duration::from_secs(5), "claim17", &events_file, |p| {
            p.opcode == 17
        })
        .await;
    ch_wire
        .send(67, &fields(&[(0, U16)]))
        .await
        .expect("send enter lobby 67");
    let _ = ch_wire
        .recv_until(Duration::from_secs(5), "own291", &events_file, |p| {
            p.opcode == 291
        })
        .await;

    // Accept companion UDP tunnel offer for human player.
    let mut offer = timeout(Duration::from_secs(5), conn.accept_uni())
        .await
        .expect("companion offer timeout")
        .expect("companion offer stream");
    assert_eq!(offer.read_u8().await.unwrap(), 1);
    let mut ip_b = [0u8; 4];
    offer.read_exact(&mut ip_b).await.unwrap();
    let _adv_port = offer.read_u16().await.unwrap();
    let cert_len = offer.read_u16().await.unwrap() as usize;
    let mut comp_cert = vec![0u8; cert_len];
    offer.read_exact(&mut comp_cert).await.unwrap();
    let mut comp_secret = Zeroizing::new([0u8; 32]);
    offer.read_exact(comp_secret.as_mut()).await.unwrap();
    let comp_ep = kr_tunnel::client((Ipv4Addr::UNSPECIFIED, 0).into(), comp_cert.into()).unwrap();
    let comp_link = kr_tunnel::Link::connect(
        &comp_ep,
        relay_addr.into(),
        &kr_tunnel::Secret::from_bytes(*comp_secret),
    )
    .await
    .expect("human companion link");
    let (comp_stop_tx, comp_stop_rx) = watch::channel(false);
    let comp_task = tokio::spawn(async move {
        let _ = kr_tunnel::companion::run(comp_link, Ipv4Addr::LOCALHOST.into(), 64, comp_stop_rx)
            .await;
    });

    // 4. Create waiting room (`C->S 81 -> S->C 86`, `C->S 585 -> S->C 117`).
    let mut create81 = fields(&[(7, U16)]);
    create81.extend(kr_wire::kr00967::encode_bytes(b"BotLive").unwrap());
    create81.extend(fields(&[(0, U16)]));
    for v in [0u32, 0, 5, 8191, 0, 0, 0, u32::MAX, 0, 0, 0, 0] {
        create81.extend(fields(&[(u64::from(v), U32)]));
    }
    create81.extend([0u8; 4]);
    ch_wire.send(81, &create81).await.expect("send create 81");
    let _ = ch_wire
        .recv_until(Duration::from_secs(5), "create86", &events_file, |p| {
            p.opcode == 86
        })
        .await;
    ch_wire
        .send(585, &fields(&[(0, U32)]))
        .await
        .expect("send setup 585");
    let _ = ch_wire
        .recv_until(Duration::from_secs(5), "map117", &events_file, |p| {
            p.opcode == 117
        })
        .await;
    // Choose character 0 & Red team 0 for host.
    ch_wire
        .send(92, &fields(&[(0, U8), (0, U16)]))
        .await
        .unwrap();
    ch_wire.send(97, &fields(&[(0, U8)])).await.unwrap();

    // 5. Test `/bot add hard 1`, then right-click Kick (`C->S 102`) -> bot leaves and NEVER auto-rejoins!
    send_chat18(&mut ch_wire, "/bot add hard 1").await;
    // Wait until bot joins slot 1 and marks Ready (`S->C 110` for slot 1 with ready bit `0x04`!)
    let _ = ch_wire
        .recv_until(Duration::from_secs(8), "bot1_ready110", &events_file, |p| {
            p.opcode == 110
                && p.payload.len() >= 5
                && get_u(&p.payload, 0, U8) == 1
                && (get_u(&p.payload, 1, U32) & 4) != 0
        })
        .await;

    let bot1_wire_id = hub
        .bot_room_snapshot_by_number(1)
        .unwrap()
        .expect("room 1 open")
        .member_teams
        .iter()
        .find(|&&(slot, _, _)| slot == 1)
        .expect("bot in slot 1")
        .1;

    // Kick bot in slot 1 (`C->S 102`: `u32 target_wire_id, u8 flag`).
    ch_wire
        .send(102, &fields(&[(u64::from(bot1_wire_id), U32), (0, U8)]))
        .await
        .expect("send kick 102");
    let kicked107 = ch_wire
        .recv_until(Duration::from_secs(5), "kick107", &events_file, |p| {
            p.opcode == 107
        })
        .await;
    assert_eq!(get_u(&kicked107.payload, 0, U8), 1);
    sleep(Duration::from_millis(350)).await;
    let snap_after_kick = hub
        .bot_room_snapshot_by_number(1)
        .unwrap()
        .expect("room 1 open");
    assert_eq!(
        snap_after_kick.member_teams.len(),
        1,
        "kicked bot must exit cleanly and never auto-rejoin"
    );

    // Fail provisioning only. A database-wide lock also prevents normal
    // session checks and would not exercise the command handler.
    {
        let writer = rusqlite::Connection::open(&db_path).unwrap();
        writer
            .execute_batch(
                "CREATE TRIGGER fail_bot_insert BEFORE INSERT ON accounts
             WHEN NEW.login GLOB '__bot_*'
             BEGIN SELECT RAISE(ABORT, 'fixture bot unavailable'); END;",
            )
            .unwrap();
        let busy = kr_wire::kr00967::room_chat28_literal(
            "[Bot] Không thể gọi Bot lúc này. Vui lòng thử lại.",
        )
        .unwrap();
        for cmd in ["/bot add hard 1", "/bot fill"] {
            send_chat18(&mut ch_wire, cmd).await;
            ch_wire
                .recv_until(Duration::from_secs(8), "busy28", &events_file, |p| {
                    p.opcode == 28 && p.payload == busy
                })
                .await;
            let room = hub.bot_room_snapshot_by_number(1).unwrap().unwrap();
            assert_eq!(room.host_identity, snap_after_kick.host_identity);
            assert_eq!(room.member_teams, snap_after_kick.member_teams);
        }
        writer
            .execute_batch("DROP TRIGGER fail_bot_insert")
            .unwrap();
    }

    // 6. Summon 1 Hard AI bot (`/bot add hard 1`) and start a real round (`C->S 104`)!
    send_chat18(&mut ch_wire, "/bot add hard 1").await;
    let _ = ch_wire
        .recv_until(Duration::from_secs(8), "bot2_ready110", &events_file, |p| {
            p.opcode == 110
                && p.payload.len() >= 5
                && get_u(&p.payload, 0, U8) == 1
                && (get_u(&p.payload, 1, U32) & 4) != 0
        })
        .await;
    let snap_before_start = hub.bot_room_snapshot_by_number(1).unwrap().unwrap();
    assert_eq!(snap_before_start.member_teams.len(), 2);
    // Verify balanced teams (Human = 0 Red, Bot = 3 Blue)!
    assert_ne!(
        snap_before_start.member_teams[0].2,
        snap_before_start.member_teams[1].2
    );

    let human_udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("human udp");
    let human_udp_port = human_udp.local_addr().unwrap().port();

    ch_wire.send(104, &[0u8; 20]).await.expect("send start 104");
    let _ = ch_wire
        .recv_until(Duration::from_secs(6), "start121", &events_file, |p| {
            p.opcode == 121
        })
        .await;

    ch_wire
        .send(
            99,
            &fields(&[
                (0, U32),
                (0, U32),
                (u64::from(human_udp_port), U16),
                (0, U32),
                (0, U16),
                (0, U8),
                (0, U8),
                (0, U8),
                (0, U32),
            ]),
        )
        .await
        .expect("send ready 99");

    let peer153 = ch_wire
        .recv_until(Duration::from_secs(6), "peer153", &events_file, |p| {
            p.opcode == 153
        })
        .await;
    let round_key = get_u(&peer153.payload, 15, U32) as u32;
    // Slot 0 entry is at 35 (1 + 18 = 19 bytes), Slot 1 entry is at 35 + 19 = 54!
    assert_eq!(
        get_u(&peer153.payload, 54, U8),
        1,
        "bot slot 1 present in 153"
    );
    let bot_proxy_ip = Ipv4Addr::from(get_u(&peer153.payload, 55, U32) as u32);
    let bot_proxy_port = get_u(&peer153.payload, 59, U16) as u16;
    let bot_proxy_addr = SocketAddrV4::new(bot_proxy_ip, bot_proxy_port);

    // 7. Prime human companion route with an initial 17-byte spawn frame (matching `CA.exe` on `153`
    // so `kr_tunnel::companion` learns `human_udp`'s local ephemeral socket), then receive an
    // authentic 17-byte CRC-8 UDP movement datagram from the AI bot AND observe `S->C 159` bomb placement!
    let human_prime = encode_udp_movement(0, round_key, human_id, true, 60, 59, Facing::Down, 0);
    human_udp
        .send_to(&human_prime, bot_proxy_addr)
        .await
        .expect("prime human companion udp");
    let mut udp_rx_buf = [0u8; 64];
    let (udp_len, _) = timeout(Duration::from_secs(4), human_udp.recv_from(&mut udp_rx_buf))
        .await
        .expect("bot udp movement timeout")
        .expect("bot udp recv");
    assert_eq!(udp_len, UDP_MOVE_FRAME_LEN);
    let bot_udp = decode_udp_movement(&udp_rx_buf[..udp_len])
        .expect("bot UDP packet must pass 17-byte layout + CRC-8 validation");
    assert_eq!(bot_udp.slot, 1);

    // Send human 17-byte UDP movement placing human 1 tile adjacent to the bot so the bot places a bomb (`C->S 118 -> S->C 159`)!
    let adj_row = bot_udp.row.saturating_sub(1);
    let adj_col = bot_udp.col;
    let (hx, hy) = tile_center_pixels(adj_row, adj_col);
    let human_move = encode_udp_movement(0, round_key, human_id, false, hx, hy, Facing::Down, 1);
    human_udp
        .send_to(&human_move, bot_proxy_addr)
        .await
        .expect("send human udp");

    let bomb159 = ch_wire
        .recv_until(Duration::from_secs(5), "bomb159", &events_file, |p| {
            p.opcode == 159
        })
        .await;
    assert!(
        !bomb159.payload.is_empty(),
        "expected S->C 159 bomb placement from AI bot"
    );
    let _ = ch_wire
        .recv_until(Duration::from_secs(10), "blast158", &events_file, |p| {
            p.opcode == 158
        })
        .await;

    // 8. Settle the round after blast158 (`human` trapped 17 -> died 19 while bot dodges & sends survivor 21 -> bot wins -> `S->C 175 -> C->S 202` -> `S->C 180 -> C->S 585`)!
    for (kind, size) in [(17u64, 14u32), (19, 11)] {
        let mut body = fields(&[
            (kind, U8),
            (0, U8),
            (120, U16),
            (159, U16),
            (100 + kind, U32),
            (0, U32),
            (u64::from(size), U32),
        ]);
        let mut transient = vec![0u8; size as usize];
        transient[0] = 24;
        transient[1..5].copy_from_slice(&(size - 5).to_le_bytes());
        if kind == 17 {
            transient[10..14].copy_from_slice(&7u32.to_le_bytes());
        }
        body.extend(kr_wire::kr00967::encode_bytes(&transient).unwrap());
        ch_wire.send(127, &body).await.expect("send human die 127");
    }

    let _ = ch_wire
        .recv_until(Duration::from_secs(16), "rank175", &events_file, |p| {
            p.opcode == 175
        })
        .await;
    let mut ack202 = fields(&[(0, U8), (1, U8)]);
    ack202.extend([0u8; 20]);
    ch_wire.send(202, &ack202).await.expect("send ack 202");

    // Both legacy and full-game modes hold the result panel for 5s before `return180`.
    let _ = ch_wire
        .recv_until(Duration::from_secs(12), "return180", &events_file, |p| {
            p.opcode == 180
        })
        .await;
    ch_wire
        .send(585, &fields(&[(0, U32)]))
        .await
        .expect("send return setup 585");

    // Verify bot returns to Waiting Room and automatically re-asserts Ready (`S->C 110` slot 1 bit 0x04)!
    let _ = ch_wire
        .recv_until(
            Duration::from_secs(10),
            "post_return_bot_ready110",
            &events_file,
            |p| {
                p.opcode == 110
                    && p.payload.len() >= 5
                    && get_u(&p.payload, 0, U8) == 1
                    && (get_u(&p.payload, 1, U32) & 4) != 0
            },
        )
        .await;

    // 9. Human leaves the room (`C->S 86 -> S->C 241`) -> BotManager auto-despawns remaining bots so 0 rooms remain!
    ch_wire.send(86, &[]).await.expect("send leave 86");
    let _ = ch_wire
        .recv_until(Duration::from_secs(5), "leave241", &events_file, |p| {
            p.opcode == 241
        })
        .await;

    timeout(Duration::from_secs(5), async {
        loop {
            if hub.bot_all_room_snapshots().unwrap().is_empty() {
                break;
            }
            sleep(Duration::from_millis(40)).await;
        }
    })
    .await
    .expect("humanless room and all bots must auto-despawn cleanly");

    let _ = comp_stop_tx.send(true);
    comp_task.abort();
    conn.close(0u32.into(), b"e2e done");
    client_ep.close(0u32.into(), b"e2e done");
    let _ = fs::write(out_dir.join("service.stop"), b"stop");
    server_task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn live_friends_guest_fullgame_vi_initial_bots_join_waiting_room() {
    let _e2e_guard = LIVE_E2E_SERIAL.lock().await;
    let temp = TempDir::new("friends-o1-fullgame");
    let db_path = temp.0.join("accounts.sqlite3");
    let out_dir = temp.0.join("out");
    crate::platform::provision_private_dir(&out_dir).expect("out dir");
    {
        let mut store = Store::open(&db_path).expect("open db");
        let admin = Admin {
            actor: "o1-bot-test",
            reason: "init instance",
        };
        store.begin_instance(&admin, 100).expect("begin instance");
    }

    let (cert_der, key_pk8) = kr_tunnel::launch_tls::generate_identity().expect("tls identity");
    let cert_path = temp.0.join("cert.der");
    fs::write(&cert_path, &cert_der).expect("write cert");
    let key_path = temp.0.join("private.pk8");
    OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&key_path)
        .expect("open pk8")
        .write_all(&key_pk8)
        .expect("write pk8");

    let tls_addr = free_udp_addr();
    let relay_addr = free_udp_addr();
    let login_port = 19111u16;
    let channel_port = 19112u16;
    let pin = FixturePin {
        path: cert_path,
        sha256: crate::sha256_hex(&cert_der),
        bytes: cert_der.len(),
    };
    let prelogin_cfg = crate::ingame_tls::Config {
        friends_guest_only: true,
        bind: tls_addr,
        certificate: pin.clone(),
        private_key: key_path,
        max_connections: 16,
        max_unauthenticated: 8,
        max_per_ip: 16,
        prelogin_seconds: 15,
        admissions_per_ip_per_minute: 60,
        session_ttl_seconds: 300,
        session_idle_seconds: 180,
    };
    let relay_cfg = crate::authenticated_peer::Config {
        bind: relay_addr,
        advertise: relay_addr,
        max_peers: 32,
        route_capacity: 128,
        queue_messages: 32,
        send_budget: 64,
        pending_ms: 5000,
        lease_seconds: 120,
    };
    let authenticated = crate::authenticated_peer::Hub::new(&relay_cfg).expect("relay hub");
    let prototype = crate::room_io::registry_foundation_tests::player_round_prototype_8();
    let hub = crate::room_service::Hub::new(
        &crate::room_service::Config {
            max_rooms: 8,
            round_profile: None,
            player_choices: true,
            capacity: Some(8),
            player_round: Some(crate::room_io::PlayerRoundConfig {
                pack_stats: None,
                characters: vec![0, 1],
            }),
        },
        prototype,
        None,
        Some(authenticated.clone()),
    )
    .expect("room service hub");

    let account_template = Arc::new(
        kr_wire::kr00967::AccountTemplate::parse(
            &hex_decode(fixtures::AUTH),
            &hex_decode(fixtures::OWN),
            &hex_decode(fixtures::PLAYER),
        )
        .expect("account template"),
    );
    let reply_stub = crate::Reply {
        header: [0; 37],
        opcode: 0,
        payload: vec![0x5a],
    };
    let actor_packets = [
        "ready",
        "channel_list",
        "auth_A",
        "netinfo",
        "flags",
        "redirect",
        "channel",
    ]
    .into_iter()
    .map(|k| {
        if k == "redirect" {
            let mut body = vec![0u8; 14];
            body[0] = 1;
            (
                k.to_owned(),
                crate::Reply {
                    header: [0; 37],
                    opcode: 7,
                    payload: body,
                },
            )
        } else {
            (k.to_owned(), reply_stub.clone())
        }
    })
    .collect();

    let validated = crate::Validated {
        config: crate::Config {
            udp_relay: None,
            authenticated_relay: Some(relay_cfg),
            schema: "kr-rust-diagnostic-v1".into(),
            diagnostic_login_error_only: false,
            bind: Ipv4Addr::LOCALHOST,
            allowed_peers: vec![Ipv4Addr::LOCALHOST],
            network_scope: Default::default(),
            ports: vec![login_port, channel_port],
            max_connections: 16,
            idle_timeout_seconds: 20,
            write_timeout_ms: 2000,
            bootstrap: pin.clone(),
            login_error: pin.clone(),
            wcp_second: pin,
            diagnostic_local_lobby: None,
            bot_mode: BotMode::Full,
            initial_bots: 1,
            bot_difficulty: BotDifficulty::Hard,
            diagnostic_two_lobby: Some(crate::TwoLobbyConfig {
                wcp_ports: vec![],
                login_port,
                login_candidate_ports: vec![],
                channel_port,
                actors: vec![],
                fixed_room: None,
                managed_rooms: None,
                account_admission: Some(crate::account_serving::Config {
                    backup: None,
                    prelogin_tls: Some(prelogin_cfg),
                    public_launcher: None,
                    persist_character: false,
                    persist_matches: true,
                    database: db_path.clone(),
                    launch_socket: temp.0.join("launch.sock"),
                    launch_ttl_seconds: 60,
                    worker_queue_capacity: 32,
                    profile_mode: crate::account_serving::ProfileMode::DatabaseZero,
                    patched_949x_names: true,
                    max_sessions: Some(32),
                    diagnostic_identity_strings: Default::default(),
                    economy_policy: Default::default(),
                    shop_catalog: Default::default(),
                    economy_profile_path: None,
                    equipment_rules_path: None,
                    f6_events_policy: None,
                    f4_extended_policy: None,
                    f3_pve_policy: None,
                    f7_custom_map_policy: None,
                    f5_social_policy: None,
                    emit_lucci_135: true,
                    enable_b4_live_probe: true,
                    project_own291_level: true,
                    unlock_all_catalog: true,
                    player_full_game_mode: false,
                    web_shop: None,
                }),
            }),
        },
        bootstrap: {
            let mut hello = vec![0u8; 15];
            hello[0] = 0x69;
            hello[2] = 12;
            hello
        },
        error_header: [0; 37],
        wcp_second: vec![1; 15],
        lobby: None,
        bound: Some(crate::BoundProfiles {
            authenticated: Some(authenticated),
            account_template: Some(account_template),
            managed: Some(hub.clone()),
            actors: [(
                1,
                crate::ActorProfile {
                    identity: 1,
                    name: b"Template".to_vec(),
                    packets: actor_packets,
                    reported_login_ipv4: None,
                    configured_peer: Ipv4Addr::LOCALHOST,
                },
            )]
            .into(),
            legacy_peers: Default::default(),
            registry: Default::default(),
            rooms: None,
        }),
        accounts: None,
    };

    let beat_path = temp.0.join("owner.beat");
    kr_tunnel::prelogin::heartbeat::publish(&beat_path, 1).expect("publish heartbeat");
    let out_for_server = out_dir.clone();
    let beat_for_server = beat_path.clone();
    let server_task = tokio::spawn(async move {
        if let Err(err) =
            crate::serve_owned(validated, &out_for_server, Some(&beat_for_server)).await
        {
            eprintln!("O1 test server error: {err}");
        }
    });
    timeout(Duration::from_secs(6), async {
        loop {
            if let Ok(bytes) = fs::read(out_dir.join("service-state.json"))
                && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&bytes)
                && val["ready"] == true
            {
                break;
            }
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("O1 server ready");

    let client_ep =
        prelogin::endpoint(cert_der.clone(), kr_tunnel::UdpBackend::Native).expect("client ep");
    let conn = prelogin::connect(&client_ep, tls_addr.into())
        .await
        .expect("human quic connect");
    {
        let mut uni = conn.open_uni().await.expect("open uni");
        uni.write_all(b"KR-O1-01Player1")
            .await
            .expect("write guest");
        uni.finish().expect("finish guest");
    }

    let mut login_wire = TestWire::open(&conn, login_port).await.expect("login wire");
    let mut trial = fields(&[(1, U8)]);
    trial.extend([0u8; 16]);
    trial.extend(fields(&[(0, U32), (0x0100_007f, U32)]));
    login_wire.send(62, &trial).await.expect("send trial 62");
    let events_file = out_dir.join("rust-events.jsonl");
    let auth4 = login_wire
        .recv_until(Duration::from_secs(5), "auth4", &events_file, |p| {
            p.opcode == 4
        })
        .await;
    let human_id = get_u(&auth4.payload, 25, U32) as u32;
    let name_len = get_u(&auth4.payload, 29, U16) as usize;
    let id_str_len = get_u(&auth4.payload, 32 + name_len, U16) as usize;
    let echo = get_u(&auth4.payload, 86 + name_len + id_str_len, U32) as u32;

    login_wire.send(9, &[0u8; 8]).await.unwrap();
    let _ = login_wire
        .recv_until(Duration::from_secs(5), "login15", &events_file, |p| {
            p.opcode == 15
        })
        .await;
    let _ = login_wire
        .recv_until(Duration::from_secs(5), "login62", &events_file, |p| {
            p.opcode == 62
        })
        .await;
    login_wire.send(5, &[0u8; 9]).await.unwrap();
    let _ = login_wire
        .recv_until(Duration::from_secs(5), "login7", &events_file, |p| {
            p.opcode == 7
        })
        .await;
    login_wire.tx.finish().unwrap();

    let mut ch_wire = TestWire::open(&conn, channel_port)
        .await
        .expect("channel wire");
    drop(login_wire);

    let mut claim6 = fields(&[(1, U8), (255, U8), (name_len as u64, U16)]);
    claim6.extend(kr_wire::kr00967::encode_bytes(b"Player1").unwrap());
    claim6.extend(fields(&[
        (u64::from(human_id), U32),
        (u64::from(echo), U32),
        (1, U64),
        (0, U8),
        (0, U8),
        (1, U8),
        (0, U32),
        (0, U32),
        (0, U8),
        (0, U32),
    ]));
    ch_wire.send(6, &claim6).await.expect("send claim 6");
    let _ = ch_wire
        .recv_until(Duration::from_secs(5), "claim17", &events_file, |p| {
            p.opcode == 17
        })
        .await;
    ch_wire.send(67, &fields(&[(0, U16)])).await.unwrap();
    let _ = ch_wire
        .recv_until(Duration::from_secs(5), "own291", &events_file, |p| {
            p.opcode == 291
        })
        .await;

    let mut create81 = fields(&[(7, U16)]);
    create81.extend(kr_wire::kr00967::encode_bytes(b"O1Room!").unwrap());
    create81.extend(fields(&[(0, U16)]));
    for v in [0u32, 0, 5, 8191, 0, 0, 0, u32::MAX, 0, 0, 0, 0] {
        create81.extend(fields(&[(u64::from(v), U32)]));
    }
    create81.extend([0u8; 4]);
    ch_wire.send(81, &create81).await.unwrap();
    let _ = ch_wire
        .recv_until(Duration::from_secs(5), "create86", &events_file, |p| {
            p.opcode == 86
        })
        .await;
    ch_wire.send(585, &fields(&[(0, U32)])).await.unwrap();
    let _ = ch_wire
        .recv_until(Duration::from_secs(5), "map117", &events_file, |p| {
            p.opcode == 117
        })
        .await;

    // Initial bot (`initial_bots = 1`) must auto-join slot 1 & Ready!
    let _ = ch_wire
        .recv_until(
            Duration::from_secs(8),
            "o1_initial_bot_ready110",
            &events_file,
            |p| {
                p.opcode == 110
                    && p.payload.len() >= 5
                    && get_u(&p.payload, 0, U8) == 1
                    && (get_u(&p.payload, 1, U32) & 4) != 0
            },
        )
        .await;

    let snap = hub.bot_room_snapshot_by_number(1).unwrap().unwrap();
    assert_eq!(
        snap.member_teams.len(),
        2,
        "O1 initial bot must join waiting room"
    );

    conn.close(0u32.into(), b"o1 bot test done");
    client_ep.close(0u32.into(), b"o1 bot test done");
    let _ = fs::write(out_dir.join("service.stop"), b"stop");
    server_task.abort();
}

#[test]
fn parse_auth_claims_accepts_full_game_zero_guild_key_and_populated_guild_key() {
    let template = kr_wire::kr00967::AccountTemplate::parse(
        &hex_decode(fixtures::AUTH),
        &hex_decode(fixtures::OWN),
        &hex_decode(fixtures::PLAYER),
    )
    .expect("account template");
    let name_949x = kr_wire::kr00967::text949x::encode_name("PéKẹo9x").expect("949x");

    // 1. Full-game guildless bot (`guild_key = 0` overwrites legacy echo at `sn_at + 49`)!
    let full_guildless = template
        .project_local_auth_with_full_game(
            &[(77, &name_949x, 0x1234_5678)],
            |_| Some(b"Player77".as_slice()),
            |_| Some(77),
            |_| {
                Some(kr_wire::kr00967::AuthFullGameProjection {
                    level: 45,
                    guild: None,
                })
            },
        )
        .expect("project guildless full-game auth");
    let (wire_id, claim) = super::peer::parse_auth_claims(&full_guildless, &name_949x)
        .expect("guildless full-game auth must parse");
    assert_eq!(wire_id, 77);
    let parsed_claim =
        crate::account_bridge::wire::local_channel_identities(&claim).expect("claim6");
    assert_eq!(parsed_claim.len(), 1);
    assert_eq!(parsed_claim[0].wire_id, 77);
    assert_eq!(parsed_claim[0].echo, 0);

    // 2. Full-game guilded account (`has_guild_name = 1`, `guild_key = 4242`)!
    let full_guilded = template
        .project_local_auth_with_full_game(
            &[(88, &name_949x, 0x1234_5678)],
            |_| Some(b"Player88".as_slice()),
            |_| Some(88),
            |_| {
                Some(kr_wire::kr00967::AuthFullGameProjection {
                    level: 99,
                    guild: Some((4242, b"BoomVIP", 2)),
                })
            },
        )
        .expect("project guilded full-game auth");
    let (wire_id2, claim2) = super::peer::parse_auth_claims(&full_guilded, &name_949x)
        .expect("guilded full-game auth must parse");
    assert_eq!(wire_id2, 88);
    let parsed_claim2 =
        crate::account_bridge::wire::local_channel_identities(&claim2).expect("claim6");
    assert_eq!(parsed_claim2[0].echo, 4242);
}

#[test]
fn manner_bot_team_assignment_stays_balanced_for_all_even_odd_and_incremental_counts() {
    use super::manager::choose_balanced_bot_team_for_total;
    use std::collections::HashMap;

    let assert_manner_balanced = |teams: &[u8], label: &str| {
        let mut counts: HashMap<u8, usize> = HashMap::new();
        for &t in teams {
            *counts.entry(t).or_insert(0) += 1;
        }
        assert!(
            counts.len() >= 2,
            "{label}: expected >= 2 teams, got {counts:?}"
        );
        let min = counts.values().copied().min().unwrap();
        let max = counts.values().copied().max().unwrap();
        assert_eq!(
            min, max,
            "{label}: Manner buckets must be equal-sized, got {counts:?}"
        );
    };

    // 1. Batch spawns (`!bot add N` / `initial_bots = N`) for all N in 1..=7 (totals 2..=8).
    for add in 1..=7usize {
        let mut teams = vec![0u8];
        let final_total = 1 + add;
        for _ in 0..add {
            let pick = choose_balanced_bot_team_for_total(false, true, &teams, final_total);
            teams.push(pick);
        }
        assert_manner_balanced(&teams, &format!("batch 1+{add}"));
        if final_total % 2 == 0 {
            let distinct: HashSet<u8> = teams.iter().copied().collect();
            assert_eq!(
                distinct.len(),
                2,
                "even batch total {final_total} should form crisp 2-team Red vs Green"
            );
        }
    }

    // 2. Incremental `+1` spawns (`initial_bots = 1` then repeated `!bot add 1`) up to 8 players.
    let mut inc = vec![0u8];
    for step in 1..=7usize {
        let pick = choose_balanced_bot_team_for_total(false, true, &inc, inc.len() + 1);
        inc.push(pick);
        assert_manner_balanced(&inc, &format!("incremental step {step}"));
    }
}

#[test]
fn camp08_barbed_wire_blocks_bot_walking_but_passes_blast_rays() {
    // Load exact LJ_Camp08 terrain kinds directly from the checked-in full-game rules.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../server/pack-data/full-game/LJ_Camp08.rules.json");
    let rules: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).expect("read LJ_Camp08.rules.json"))
            .expect("parse LJ_Camp08.rules.json");
    let t = &rules["terrain"];
    let w = t["width"].as_u64().unwrap() as u8;
    let h = t["height"].as_u64().unwrap() as u8;
    let kinds: Vec<u8> = t["kinds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as u8)
        .collect();
    let hits = vec![1u8; kinds.len()];
    let barriers = vec![0u8; kinds.len()];
    let ports = vec![0b1111u8; kinds.len()];
    let mut world = BrainWorld::from_terrain_arrays(w, h, &kinds, &hits, &barriers, &ports, false);
    // Column 7 is the Camp barbed-wire fence (Tile16_Passble/Line01..02, d6=0, d8=0x01010101).
    for row in 0..h {
        assert!(
            !world.is_walkable(row, 7),
            "LJ_Camp08 barbed-wire cell ({row}, 7) must block bot walking"
        );
    }
    world.set_cell(6, 6, CellKind::Empty);
    world.set_cell(6, 8, CellKind::Empty);
    assert!(!world.can_step(6, 6, 6, 7));
    assert!(!world.can_step(6, 8, 6, 7));
    // Bomb rays still pass right through the barbed-wire fence.
    let (affected, _) = world.blast_footprint(6, 6, 3);
    assert!(
        affected.contains(&(6, 7)) && affected.contains(&(6, 8)),
        "blast rays must still pass through barbed-wire col 7: {affected:?}"
    );
}

#[test]
fn round_start_freeze_and_trap_pop_grace_window() {
    use super::brain::{MIN_TRAP_BEFORE_ENEMY_POP_MS, ROUND_START_FREEZE_MS};
    let mut world = BrainWorld::new(7, 7);
    let (ex, ey) = tile_center_pixels(3, 3);
    world.peers.insert(
        1,
        PeerStatus {
            slot: 1,
            team: 1,
            pixel_x: ex,
            pixel_y: ey,
            row: 3,
            col: 3,
            prev_tile: None,
            life: PeerLifeState::Alive,
            last_seen_ms: 0,
        },
    );
    let mut bot = BotBrain::new(0, 0, BotDifficulty::Easy, 3, 3, world, 7);
    bot.set_start_freeze_ms(ROUND_START_FREEZE_MS);
    // During READY/GO countdown, bot emits NO actions and holds still.
    assert!(bot.poll_actions(500).is_empty());
    assert!(bot.poll_actions(ROUND_START_FREEZE_MS - 1).is_empty());
    assert!(bot.step_udp_movement(500, 1, 1).is_none());
    // After countdown, bot is trapped on (3, 3) with enemy on the same tile!
    bot.on_bomb_spawned(1, 1, 3, 3, 1, ROUND_START_FREEZE_MS);
    let hit = bot.on_bomb_exploded(1, ROUND_START_FREEZE_MS);
    assert!(
        hit.iter()
            .any(|a| matches!(a, BotAction::SendTrap17 { .. }))
    );
    // While trapped, bot must NOT emit idle/walk UDP frames that clobber the bubble animation.
    assert!(
        bot.step_udp_movement(ROUND_START_FREEZE_MS + 10, 1, 1)
            .is_none()
    );
    assert!(
        bot.step_udp_movement(ROUND_START_FREEZE_MS + 820, 1, 1)
            .is_none()
    );
    // Must stay inside bubble animation for MIN_TRAP_BEFORE_ENEMY_POP_MS before enemy pop!
    assert!(
        !bot.poll_actions(ROUND_START_FREEZE_MS + MIN_TRAP_BEFORE_ENEMY_POP_MS - 1)
            .iter()
            .any(|a| matches!(a, BotAction::SendDeath19 { .. }))
    );
    assert!(
        bot.poll_actions(ROUND_START_FREEZE_MS + MIN_TRAP_BEFORE_ENEMY_POP_MS)
            .iter()
            .any(|a| matches!(a, BotAction::SendDeath19 { .. }))
    );
}

#[test]
fn bubble_contact_accepts_native_body_overlap_across_tile_boundary() {
    let mut world = BrainWorld::new(7, 7);
    let (ex, ey) = tile_center_pixels(3, 3);
    world.peers.insert(
        1,
        PeerStatus {
            slot: 1,
            team: 1,
            pixel_x: ex + 21,
            pixel_y: ey,
            row: 3,
            col: 4,
            prev_tile: Some((3, 3)),
            life: PeerLifeState::Alive,
            last_seen_ms: 0,
        },
    );
    let mut bot = BotBrain::new(0, 0, BotDifficulty::Easy, 3, 3, world, 9);
    bot.on_bomb_spawned(1, 1, 3, 3, 1, 0);
    assert!(
        bot.on_bomb_exploded(1, 1000)
            .iter()
            .any(|a| matches!(a, BotAction::SendTrap17 { .. }))
    );
    let actions = bot.poll_actions(1000 + MIN_TRAP_BEFORE_ENEMY_POP_MS);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, BotAction::SendDeath19 { .. }))
    );
}

#[test]
fn authoritative_sub17_traps_bot_so_enemy_contact_pops_it() {
    let mut world = BrainWorld::new(7, 7);
    let (bx, by) = tile_center_pixels(3, 3);
    world.peers.insert(
        1,
        PeerStatus {
            slot: 1,
            team: 1,
            pixel_x: bx + 21,
            pixel_y: by,
            row: 3,
            col: 4,
            prev_tile: Some((3, 3)),
            life: PeerLifeState::Alive,
            last_seen_ms: 0,
        },
    );
    let mut bot = BotBrain::new(0, 0, BotDifficulty::Easy, 3, 3, world, 11);

    // This is the path taken when a human's blast traps the bot: the server
    // sends 170/sub17 to the bot, without a local 158 simulation being needed.
    bot.on_peer_life170(17, 0, Some(bx as u16), Some(by as u16), 1000);
    assert!(matches!(bot.life, BotLifeState::Trapped { .. }));

    let actions = bot.poll_actions(1000 + MIN_TRAP_BEFORE_ENEMY_POP_MS);
    assert!(
        actions
            .iter()
            .any(|a| matches!(a, BotAction::SendDeath19 { .. }))
    );
}

#[test]
fn bot_death_drops_roll_60_percent_skip_lucci_blocked_cells_and_monster_mode() {
    let mut world = BrainWorld::new(5, 5);
    // Block every cell except (0,0) (bot death cell), (0,1) (item), (0,2) (bomb),
    // (1,0) (wire/zero move port), and open cells (2,2), (3,3), (4,4).
    world.cells.fill(CellKind::Solid);
    for (r, c) in [
        (0usize, 0usize),
        (0, 1),
        (0, 2),
        (1, 0),
        (2, 2),
        (3, 3),
        (4, 4),
    ] {
        world.cells[r * 5 + c] = CellKind::Empty;
    }
    world.move_ports[5] = 0; // (1,0) blocked by wire
    world.items.insert(
        99,
        FloorItem {
            index: 99,
            row: 0,
            col: 1,
            kind: 0,
            revealed: true,
        },
    );
    world.bombs.insert(
        7,
        crate::bot_ai::LiveBomb {
            id: 7,
            owner: 1,
            row: 0,
            col: 2,
            power: 1,
            detonate_at_ms: 5_000,
        },
    );

    // Statistical check across 100 trials x 20 eaten non-Lucci items ~= 60% drop rate.
    let mut dropped_total = 0usize;
    let mut trial_total = 0usize;
    for seed in 0..100u64 {
        let mut bot = BotBrain::new(1, 1, BotDifficulty::Normal, 0, 0, world.clone(), seed);
        for idx in 0..20u32 {
            bot.on_item_picked_up(1, idx, (idx % 3) as u16);
        }
        // Lucci currency items must never be added to death drops.
        bot.on_item_picked_up(1, 200, 69);
        bot.on_item_picked_up(1, 201, 70);
        // Foreign slot pickups must be ignored.
        bot.on_item_picked_up(2, 300, 1);

        let mut open = BrainWorld::new(15, 13);
        open.items = world.items.clone();
        open.bombs = world.bombs.clone();
        bot.world = open;
        let drops = bot.plan_death_drops();
        assert!(drops.iter().all(|&(_, _, idx, _)| idx < 20));
        // Second call after death must be empty (cleared).
        assert!(bot.plan_death_drops().is_empty());
        dropped_total += drops.len();
        trial_total += 20;
    }
    let ratio = dropped_total as f64 / trial_total as f64;
    assert!(
        (0.50..=0.70).contains(&ratio),
        "expected ~60% drop rate, got {ratio:.3}"
    );

    // Placement check on constrained board: only (2,2), (3,3), (4,4) are legal.
    let mut bot = BotBrain::new(1, 1, BotDifficulty::Normal, 0, 0, world.clone(), 42);
    for idx in 10..18u32 {
        bot.on_item_picked_up(1, idx, 0);
    }
    let drops = bot.plan_death_drops();
    let allowed = std::collections::BTreeSet::from([(2u8, 2u8), (3, 3), (4, 4)]);
    let mut seen_cells = std::collections::BTreeSet::new();
    for &(r, c, _, _) in &drops {
        assert!(allowed.contains(&(r, c)), "illegal drop cell ({r},{c})");
        assert!(seen_cells.insert((r, c)), "duplicate drop cell ({r},{c})");
    }

    // Monster mode disables death drops completely.
    let mut mon_bot = BotBrain::new(1, 1, BotDifficulty::Normal, 0, 0, world, 42);
    mon_bot.death_drop_enabled = false;
    for idx in 0..10u32 {
        mon_bot.on_item_picked_up(1, idx, 0);
    }
    assert!(mon_bot.plan_death_drops().is_empty());

    // Dynamic airplane indices (>= 1000) must never enter death-drop streams (`0x01190470`).
    let mut dyn_bot = BotBrain::new(1, 1, BotDifficulty::Normal, 0, 0, BrainWorld::new(5, 5), 42);
    dyn_bot.on_item_picked_up(1, 5_001, 0);
    dyn_bot.on_item_picked_up(1, 1_000, 1);
    assert!(dyn_bot.plan_death_drops().is_empty());

    let stream = super::peer::encode_death19_stream(&[
        (7, 7, 43, 2),
        (2, 4, 1_000, 1),
        (2, 5, 5_001, 2),
        (2, 6, 999, 1),
    ]);
    assert_eq!(stream[0], 24);
    assert_eq!(u32::from_le_bytes(stream[1..5].try_into().unwrap()), 22);
    assert_eq!(stream[5], 0);
    assert_eq!(
        u32::from_le_bytes(stream[6..10].try_into().unwrap()),
        u32::MAX
    );
    assert_eq!(stream[10], 2);
    // C->S 127/sub19 entry order is (index_u32, kind_u16, row, col).
    assert_eq!(u32::from_le_bytes(stream[11..15].try_into().unwrap()), 43);
    assert_eq!(u16::from_le_bytes(stream[15..17].try_into().unwrap()), 2);
    assert_eq!((stream[17], stream[18]), (7, 7));
    assert_eq!(u32::from_le_bytes(stream[19..23].try_into().unwrap()), 999);
    assert_eq!(u16::from_le_bytes(stream[23..25].try_into().unwrap()), 1);
    assert_eq!((stream[25], stream[26]), (2, 6));

    // Round-trip through the real server `report127` -> `decode_death_drops_170` path
    // to prove the S->C 170/sub19 rotated order matches `(row, col, index, kind)`.
    let mut body = fields(&[
        (19, U8),
        (1, U8),
        (100, U16),
        (100, U16),
        (1, U32),
        (0, U32),
        (stream.len() as u64, U32),
    ]);
    body.extend(kr_wire::kr00967::encode_bytes(&stream).unwrap());
    let report = kr_wire::kr00967::report127(&body).unwrap();
    let drops = crate::pickups::Round::decode_death_drops_170(&report.forward.unwrap());
    assert_eq!(drops, vec![(7, 7, 43, 2), (2, 6, 999, 1)]);
}

#[test]
fn bot_avoids_active_flames_and_cancels_unsafe_target_immediately() {
    // Open 5x5 grid; bomb at (2, 3) power 1 explodes leaving active flames on
    // (2, 2), (2, 3), (2, 4), (1, 3), (3, 3) — right in front of bot at (2, 1), not on it.
    let mut world = BrainWorld::new(5, 5);
    world.items.insert(
        1,
        super::brain::FloorItem {
            index: 1,
            row: 2,
            col: 2,
            kind: 5, // Mega power right inside active flame
            revealed: true,
        },
    );
    let mut bot = BotBrain::new(1, 0, BotDifficulty::Easy, 2, 1, world, 7);
    // Record a recent decision tick so poll_actions(1_100) is inside Easy's 360ms cadence.
    let _ = bot.poll_actions(1_000);
    // Spawn & explode bomb at (2, 3) power 1 at t = 1_050.
    bot.on_bomb_spawned(9, 0, 2, 3, 1, 0);
    let _ = bot.on_bomb_exploded(9, 1_050);
    assert_eq!(bot.life, BotLifeState::Alive);

    // step_udp_movement must refuse to walk into the burning flame at (2, 2).
    bot.target_tile = Some((2, 2));
    bot.moving = true;
    let _ = bot.step_udp_movement(1_090, 1, 1);
    assert_eq!((bot.row, bot.col), (2, 1));
    assert_eq!(bot.target_tile, None);

    // Re-aim into the flame and call poll_actions inside decision_tick_ms:
    // urgent target guard must cancel immediately without waiting 360ms or hesitating!
    bot.target_tile = Some((2, 2));
    bot.moving = true;
    let _ = bot.poll_actions(1_100);
    assert_ne!(bot.target_tile, Some((2, 2)));
}

#[test]
fn movement_safety_veto_cancels_target_when_blast_arrives_between_ai_ticks() {
    // The bot is moving east toward (2, 2).  A bomb on (2, 3) is due in 100 ms;
    // the next 40 ms movement tick must veto the step even though no 158 blast
    // packet has arrived yet.
    let mut world = BrainWorld::new(5, 5);
    world.bombs.insert(
        9,
        super::LiveBomb {
            id: 9,
            owner: 1,
            row: 2,
            col: 3,
            power: 1,
            detonate_at_ms: 100,
        },
    );
    let mut bot = BotBrain::new(0, 0, BotDifficulty::Normal, 2, 1, world, 17);
    bot.target_tile = Some((2, 2));
    bot.moving = true;

    let _ = bot.step_udp_movement(40, 1, 1);

    assert_eq!((bot.row, bot.col), (2, 1));
    assert_eq!(bot.target_tile, None);
    assert!(!bot.moving);
}

#[test]
fn bot_records_pending_own_bomb_and_blocks_chain_trapping_box_bomb() {
    // 1. Pending own bomb blocks double-placement before S->C 159 echo arrives.
    let mut world = BrainWorld::new(5, 5);
    world.set_cell(0, 1, CellKind::SoftBox { hits: 1 });
    let mut bot = BotBrain::new(1, 0, BotDifficulty::Pro, 1, 1, world, 11);
    bot.stats.capacity = 3;
    let a1 = bot.poll_actions(1_000);
    assert!(
        a1.iter()
            .any(|a| matches!(a, BotAction::PlaceBomb118 { row: 1, col: 1, .. })),
        "expected initial box-farming bomb, got {a1:?}"
    );
    // Without calling on_bomb_spawned (no server echo yet), bot must NOT place a second bomb
    // on the same tile or count active_own_bombs_at as 0.
    assert_eq!(bot.active_own_bombs_at(1_100), 1);
    let a2 = bot.poll_actions(1_100);
    assert!(
        !a2.iter()
            .any(|a| matches!(a, BotAction::PlaceBomb118 { row: 1, col: 1, .. })),
        "must not double-place while pending bomb awaits echo: {a2:?}"
    );
    // Server echo clears pending bomb cleanly without double-counting.
    bot.on_bomb_spawned(77, 1, 1, 1, bot.stats.power, 1_120);
    assert_eq!(bot.active_own_bombs_at(1_120), 1);

    // 2. Chain-detonation trap check: bot next to a box where a fast enemy bomb at (2, 4)
    // would immediately chain-detonate our bomb across the only escape corridor must NOT bomb!
    let mut trap_world = BrainWorld::new(5, 5);
    for (r, c) in [
        (0, 0),
        (0, 1),
        (0, 2),
        (0, 3),
        (0, 4),
        (1, 0),
        (1, 2),
        (1, 3),
        (1, 4),
        (3, 0),
        (3, 1),
        (3, 2),
        (3, 3),
        (3, 4),
        (4, 0),
        (4, 1),
        (4, 2),
        (4, 3),
        (4, 4),
    ] {
        trap_world.set_cell(r, c, CellKind::Solid);
    }
    trap_world.set_cell(2, 0, CellKind::SoftBox { hits: 1 });
    let mut trap_bot = BotBrain::new(2, 0, BotDifficulty::Pro, 2, 1, trap_world, 13);
    trap_bot.stats.power = 2;
    trap_bot.stats.speed = 1; // slow enough that escaping past (2, 4)'s early blast fails
    // Enemy bomb at (2, 4) detonating in 350ms (`detonate_at_ms = 2350`).
    trap_bot.world.bombs.insert(
        50,
        super::brain::LiveBomb {
            id: 50,
            owner: 0,
            row: 2,
            col: 4,
            power: 3,
            detonate_at_ms: 2_350,
        },
    );
    assert_eq!(
        trap_bot.can_safely_place_bomb_here(2_000, &BotDifficulty::Pro.profile()),
        None
    );
}

#[test]
fn bot_smart_escape_prefers_open_off_axis_intersection_over_dead_end() {
    // Layout (5x5):
    //   R0: S  .  S  S  S     <- (0,1) is a 1-exit dead-end pocket (dist=1 from (1,1)!)
    //   R1: S [B] .  .  .     <- Bot at (1,1) escaping bomb at (1,1)
    //   R2: S  S  .  S  .     <- (2,2) is off-axis AND open intersection (dist=2!)
    //   R3: S  S  .  .  .
    //   R4: S  S  S  S  S
    let mut world = BrainWorld::new(5, 5);
    for (r, c) in [
        (0, 0),
        (0, 2),
        (0, 3),
        (0, 4),
        (1, 0),
        (2, 0),
        (2, 1),
        (2, 3),
        (3, 0),
        (3, 1),
        (4, 0),
        (4, 1),
        (4, 2),
        (4, 3),
        (4, 4),
    ] {
        world.set_cell(r, c, CellKind::Solid);
    }
    let mut bot = BotBrain::new(1, 0, BotDifficulty::Hard, 1, 1, world, 19);
    bot.stats.power = 1;
    bot.on_bomb_spawned(1, 1, 1, 1, 1, 1_000);
    let _ = bot.poll_actions(1_040);
    // Must step EAST toward the open off-axis intersection `(2,2)`, NOT north into dead-end `(0,1)`.
    assert_eq!(
        bot.target_tile,
        Some((1, 2)),
        "expected smart escape toward open intersection (1,2)->(2,2), got {:?}",
        bot.target_tile
    );
}

#[test]
fn headless_two_hard_bots_farm_and_fight_without_self_kills() {
    let mut base = BrainWorld::new(9, 9);
    // Classic alternating pillars + destructible soft boxes.
    for r in 0..9u8 {
        for c in 0..9u8 {
            if r % 2 == 1 && c % 2 == 1 {
                base.set_cell(r, c, CellKind::Solid);
            } else if (2..=6).contains(&r) && (2..=6).contains(&c) && (r + c) % 2 == 0 {
                base.set_cell(r, c, CellKind::SoftBox { hits: 1 });
            }
        }
    }
    let mut b0 = BotBrain::new(0, 0, BotDifficulty::Hard, 0, 0, base.clone(), 101);
    let mut b1 = BotBrain::new(1, 1, BotDifficulty::Hard, 8, 8, base, 202);
    let (p0x, p0y) = tile_center_pixels(0, 0);
    let (p1x, p1y) = tile_center_pixels(8, 8);
    b0.world.peers.insert(
        1,
        PeerStatus {
            slot: 1,
            team: 1,
            pixel_x: p1x,
            pixel_y: p1y,
            row: 8,
            col: 8,
            prev_tile: None,
            life: PeerLifeState::Alive,
            last_seen_ms: 0,
        },
    );
    b1.world.peers.insert(
        0,
        PeerStatus {
            slot: 0,
            team: 0,
            pixel_x: p0x,
            pixel_y: p0y,
            row: 0,
            col: 0,
            prev_tile: None,
            life: PeerLifeState::Alive,
            last_seen_ms: 0,
        },
    );
    let mut next_bomb_id: u16 = 1;
    let mut placed_by: std::collections::BTreeMap<u16, (u8, u64)> =
        std::collections::BTreeMap::new();
    let mut bombs_placed = 0usize;
    let mut self_traps = 0usize;

    for tick in 0..625u64 {
        let now_ms = tick * 40;
        // Sync peer views.
        b0.on_peer_life170(
            1,
            1,
            Some(b1.pixel_x as u16),
            Some(b1.pixel_y as u16),
            now_ms,
        );
        b1.on_peer_life170(
            0,
            1,
            Some(b0.pixel_x as u16),
            Some(b0.pixel_y as u16),
            now_ms,
        );

        // Explode any due bombs on both bots.
        let due: Vec<u16> = placed_by
            .iter()
            .filter(|&(_, &(_, det))| now_ms >= det)
            .map(|(&id, _)| id)
            .collect();
        for id in due {
            let (owner, _) = placed_by.remove(&id).unwrap();
            for act in b0.on_bomb_exploded(id, now_ms) {
                if matches!(act, BotAction::SendTrap17 { .. }) && owner == 0 {
                    self_traps += 1;
                }
            }
            for act in b1.on_bomb_exploded(id, now_ms) {
                if matches!(act, BotAction::SendTrap17 { .. }) && owner == 1 {
                    self_traps += 1;
                }
            }
        }

        // Poll & advance both bots, then broadcast newly placed bombs to both.
        let mut spawned: Vec<(u8, u8, u8, u8)> = Vec::new();
        for (owner, bot) in [(0u8, &mut b0), (1u8, &mut b1)] {
            let acts = bot.poll_actions(now_ms);
            let _ = bot.step_udp_movement(now_ms, 1, u32::from(owner) + 1);
            for act in acts {
                if let BotAction::PlaceBomb118 { row, col, power } = act {
                    spawned.push((owner, row, col, power));
                }
            }
        }
        for (owner, row, col, power) in spawned {
            let id = next_bomb_id;
            next_bomb_id += 1;
            bombs_placed += 1;
            placed_by.insert(id, (owner, now_ms + super::brain::DEFAULT_BOMB_FUSE_MS));
            b0.on_bomb_spawned(id, owner, row, col, power, now_ms);
            b1.on_bomb_spawned(id, owner, row, col, power, now_ms);
        }
    }

    assert!(
        bombs_placed >= 6,
        "bots should actively farm boxes and fight (placed={bombs_placed})"
    );
    assert_eq!(
        self_traps, 0,
        "Hard bots must not self-trap on their own bombs (self_traps={self_traps}, placed={bombs_placed})"
    );
}

#[test]
fn pocket_spawn_bots_on_factory07_and_forest07_farm_instead_of_freezing() {
    for (rules_json, json_path, spawn_idx, power, speed, enemy_pos) in [
        (
            include_str!("../../../../../server/pack-data/full-game/CaJJ_Factory07.rules.json"),
            include_str!("../../../../../server/pack-data/full-game/CaJJ_Factory07.json"),
            2usize,
            1u8,
            5u8,
            (6u8, 14u8),
        ),
        (
            include_str!("../../../../../server/pack-data/full-game/CaJJ_Forest07.rules.json"),
            include_str!("../../../../../server/pack-data/full-game/CaJJ_Forest07.json"),
            2usize,
            1u8,
            7u8,
            (3u8, 10u8),
        ),
    ] {
        let rules: serde_json::Value = serde_json::from_str(rules_json).unwrap();
        let map: serde_json::Value = serde_json::from_str(json_path).unwrap();
        let w = rules["terrain"]["width"].as_u64().unwrap() as u8;
        let h = rules["terrain"]["height"].as_u64().unwrap() as u8;
        let kinds: Vec<u8> = rules["terrain"]["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        let hits = kinds
            .iter()
            .map(|&k| if k == 2 { 1 } else { 0 })
            .collect::<Vec<_>>();
        let barriers = vec![0u8; kinds.len()];
        let ports = vec![0b1111u8; kinds.len()];
        let sp = &map["spawns"][spawn_idx];
        let (sc, sr) = (sp[0].as_u64().unwrap() as u8, sp[1].as_u64().unwrap() as u8);
        let mut world =
            BrainWorld::from_terrain_arrays(w, h, &kinds, &hits, &barriers, &ports, false);
        let (epx, epy) = tile_center_pixels(enemy_pos.0, enemy_pos.1);
        world.peers.insert(
            4,
            PeerStatus {
                slot: 4,
                team: 3,
                pixel_x: epx,
                pixel_y: epy,
                row: enemy_pos.0,
                col: enemy_pos.1,
                prev_tile: None,
                life: PeerLifeState::Alive,
                last_seen_ms: 0,
            },
        );
        let mut bot = BotBrain::new(2, 0, BotDifficulty::Normal, sr, sc, world, 42);
        bot.stats.power = power;
        bot.stats.speed = speed;
        let mut bombs = 0usize;
        let mut moved = false;
        let mut placed: Option<(u16, u64)> = None;
        for tick in 0..250u64 {
            let now_ms = tick * 40;
            if let Some((id, det)) = placed
                && now_ms >= det
            {
                let _ = bot.on_bomb_exploded(id, now_ms);
                placed = None;
            }
            for act in bot.poll_actions(now_ms) {
                if let BotAction::PlaceBomb118 { row, col, power } = act {
                    bombs += 1;
                    bot.on_bomb_spawned(bombs as u16, 2, row, col, power, now_ms);
                    placed = Some((bombs as u16, now_ms + super::brain::DEFAULT_BOMB_FUSE_MS));
                }
            }
            let _ = bot.step_udp_movement(now_ms, 1, 100);
            if (bot.row, bot.col) != (sr, sc) {
                moved = true;
            }
        }
        assert!(
            moved,
            "bot at spawn {spawn_idx} ({sr},{sc}) must leave spawn tile"
        );
        assert!(
            bombs >= 1,
            "bot at spawn {spawn_idx} ({sr},{sc}) must place at least 1 bomb"
        );
    }
}

#[test]
fn kicked_bomb_162_moves_blast_and_traps_both_bots_and_overlap_traps() {
    let world = BrainWorld::new(15, 13);
    // Bot A sits directly on (5, 7); Bot B has just stepped 2 px past the midpoint toward (5, 8).
    let mut bot_a = BotBrain::new(1, 1, BotDifficulty::Easy, 5, 7, world.clone(), 1);
    let mut bot_b = BotBrain::new(2, 1, BotDifficulty::Easy, 5, 8, world, 2);
    let (cx7, cy5) = tile_center_pixels(5, 7);
    bot_b.pixel_x = cx7 + 22;
    bot_b.pixel_y = cy5;

    // Bomb #42 was placed at (5, 2), then kicked (`S->C 162`) to (5, 6) with power 1.
    bot_a.on_bomb_spawned(42, 0, 5, 2, 1, 1000);
    bot_b.on_bomb_spawned(42, 0, 5, 2, 1, 1000);
    bot_a.on_bomb_moved162(42, 5, 6, 1200);
    bot_b.on_bomb_moved162(42, 5, 6, 1200);

    let acts_a = bot_a.on_bomb_exploded(42, 3800);
    let acts_b = bot_b.on_bomb_exploded(42, 3800);
    assert!(
        acts_a
            .iter()
            .any(|a| matches!(a, BotAction::SendTrap17 { .. })),
        "bot A on landing blast cell must be trapped after S->C 162: {acts_a:?}"
    );
    assert!(
        acts_b
            .iter()
            .any(|a| matches!(a, BotAction::SendTrap17 { .. })),
        "bot B overlapping landing blast cell by 18px must be trapped: {acts_b:?}"
    );
}
