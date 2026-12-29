//! Player-facing quality-of-life chat commands.
//!
//! These commands are deliberately handled at the authenticated in-game layer.
//! They expose only bounded, server-owned summaries and never echo credentials,
//! addresses, database paths, or raw diagnostics.

use crate::{accounts::MatchRecord, bot_ai::BotRoomSnapshot, monitoring::Lobby, platform};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Help,
    Online,
    Room,
    Ping,
    Stats,
    Last,
}

pub(crate) fn parse(text: &str) -> Option<Command> {
    let command = text.trim().to_ascii_lowercase();
    match command.as_str() {
        "!help" | "/help" | ".help" | "@help" => Some(Command::Help),
        "!online" | "/online" | ".online" | "@online" => Some(Command::Online),
        "!room" | "/room" | ".room" | "@room" => Some(Command::Room),
        "!ping" | "/ping" | ".ping" | "@ping" => Some(Command::Ping),
        "!stats" | "/stats" | ".stats" | "@stats" => Some(Command::Stats),
        "!last" | "/last" | ".last" | "@last" => Some(Command::Last),
        _ => None,
    }
}

pub(crate) fn notice(
    command: Command,
    lobby: Option<&Lobby>,
    room: Option<&BotRoomSnapshot>,
    bot_enabled: bool,
    bot_count: usize,
    room_bot_count: usize,
    rtt: Option<Duration>,
) -> String {
    match command {
        Command::Help => help_notice(room.is_some(), bot_enabled),
        Command::Online => match lobby {
            Some(lobby) => format!(
                "[QOL] Online: {} người, {} Bot, {} phòng ({} đang chơi, {} đang tải).",
                lobby.online_players.saturating_sub(bot_count),
                bot_count,
                lobby.room_count,
                lobby.active_rounds,
                lobby.loading_rounds
            ),
            None => "[QOL] Chưa lấy được trạng thái sảnh.".into(),
        },
        Command::Room => match room {
            Some(room) => {
                let phase = if room.in_waiting_room {
                    "chờ"
                } else {
                    "đang chơi"
                };
                let members = room.member_teams.len().saturating_sub(room_bot_count);
                format!(
                    "[QOL] Phòng {}: {} · {} người, {} Bot · còn {} ô · {}.",
                    room.key.session,
                    room.room_title,
                    members,
                    room_bot_count,
                    room.open_slots,
                    phase
                )
            }
            None => "[QOL] Bạn chưa ở trong phòng.".into(),
        },
        Command::Ping => match rtt {
            Some(rtt) => format!(
                "[QOL] Pong · {} ms.",
                rtt.as_millis().min(u128::from(u64::MAX))
            ),
            None => "[QOL] Pong từ server.".into(),
        },
        Command::Stats => format_stats(lobby, room),
        Command::Last => "[QOL] Chưa có trận nào được lưu cho tài khoản này.".into(),
    }
}

fn help_notice(in_room: bool, bot_enabled: bool) -> String {
    let mut commands = vec!["!help", "!online", "!ping", "!stats", "!last"];
    if in_room {
        commands.insert(2, "!room");
    }
    if bot_enabled {
        commands.push("!bot help");
    }
    format!("[QOL] Lệnh khả dụng: {}.", commands.join(" | "))
}

pub(crate) fn history_notice(command: Command, history: &[MatchRecord], player_id: i64) -> String {
    if history.is_empty() {
        return "[QOL] Chưa có trận nào được lưu cho tài khoản này.".into();
    }
    match command {
        Command::Last => {
            let record = &history[0];
            let result = player_result(record, player_id).unwrap_or("unknown");
            format!(
                "[QOL] Trận gần nhất: {} · map {} · kết quả {}.",
                record.start.map_name, record.start.map_code, result
            )
        }
        Command::Stats => {
            let mut wins = 0;
            let mut losses = 0;
            let mut draws = 0;
            let mut cancelled = 0;
            for record in history {
                match player_result(record, player_id) {
                    Some("win") => wins += 1,
                    Some("loss") => losses += 1,
                    Some("draw") => draws += 1,
                    Some("cancelled") => cancelled += 1,
                    _ => {}
                }
            }
            format!(
                "[QOL] Thống kê {} trận: thắng {}, thua {}, hòa {}, hủy {}.",
                history.len(),
                wins,
                losses,
                draws,
                cancelled
            )
        }
        _ => unreachable!("history_notice only handles stats and last"),
    }
}

pub(crate) fn shop_denial_notice(reason: &str) -> Option<String> {
    let message = match reason {
        "insufficient_funds" | "insufficient_lucci" => "Không đủ Lucci/Cash để mua món này.",
        "bag_limit" => "Túi đồ đã đầy hoặc chưa mở đủ ô.",
        "unknown_item_key" | "no_catalog" => "Món đồ này hiện không còn trong Shop.",
        "unsupported_currency" => "Loại tiền này không được dùng cho món đồ.",
        "invalid_recipient" => "Không thể tặng món đồ cho người nhận này.",
        "not_owned" => "Bạn chưa sở hữu món đồ cần dùng.",
        "purchase_failed" | "backend_error" => {
            "Giao dịch chưa hoàn tất; hãy kiểm tra túi và số dư trước khi thử lại."
        }
        _ => return None,
    };
    Some(format!("[Shop] {message}"))
}

pub(crate) fn remember_map(
    database: Option<&Path>,
    player_id: i64,
    mode: Option<u8>,
    map_code: u16,
    map_name: &str,
) -> io::Result<()> {
    let Some(database) = database else {
        return Ok(());
    };
    if player_id <= 0 || map_name.is_empty() || map_name.len() > 64 {
        return Err(io::Error::other("QOL map preference bounds"));
    }
    let path = sidecar_path(database);
    ensure_sidecar(&path)?;
    let conn = Connection::open(&path).map_err(io::Error::other)?;
    conn.busy_timeout(std::time::Duration::from_millis(250))
        .map_err(io::Error::other)?;
    conn.execute(
        "INSERT INTO qol_map_preferences(player_id, mode, map_code, map_name, updated_at)
         VALUES (?1, ?2, ?3, ?4, strftime('%s','now'))
         ON CONFLICT(player_id, mode) DO UPDATE SET
           map_code=excluded.map_code, map_name=excluded.map_name,
           updated_at=excluded.updated_at",
        params![player_id, i64::from(mode.unwrap_or(0)), map_code, map_name],
    )
    .map_err(io::Error::other)?;
    Ok(())
}

pub(crate) fn last_map(
    database: Option<&Path>,
    player_id: i64,
    mode: Option<u8>,
) -> io::Result<Option<(u16, String)>> {
    let Some(database) = database else {
        return Ok(None);
    };
    if player_id <= 0 {
        return Ok(None);
    }
    let path = sidecar_path(database);
    ensure_sidecar(&path)?;
    let conn = Connection::open(&path).map_err(io::Error::other)?;
    conn.busy_timeout(std::time::Duration::from_millis(250))
        .map_err(io::Error::other)?;
    conn.query_row(
        "SELECT map_code, map_name FROM qol_map_preferences WHERE player_id=?1 AND mode=?2",
        params![player_id, i64::from(mode.unwrap_or(0))],
        |row| Ok((row.get::<_, u16>(0)?, row.get::<_, String>(1)?)),
    )
    .optional()
    .map_err(io::Error::other)
}

pub(crate) fn remember_no_items(
    database: Option<&Path>,
    player_id: i64,
    mode: Option<u8>,
    enabled: bool,
) -> io::Result<()> {
    let Some(database) = database else {
        return Ok(());
    };
    if player_id <= 0 {
        return Ok(());
    }
    let path = sidecar_path(database);
    ensure_sidecar(&path)?;
    let conn = Connection::open(&path).map_err(io::Error::other)?;
    conn.busy_timeout(std::time::Duration::from_millis(250))
        .map_err(io::Error::other)?;
    conn.execute(
        "INSERT INTO qol_room_preferences(player_id, mode, no_items, updated_at)
         VALUES (?1, ?2, ?3, strftime('%s','now'))
         ON CONFLICT(player_id, mode) DO UPDATE SET
           no_items=excluded.no_items, updated_at=excluded.updated_at",
        params![player_id, i64::from(mode.unwrap_or(0)), i64::from(enabled)],
    )
    .map_err(io::Error::other)?;
    Ok(())
}

pub(crate) fn last_no_items(
    database: Option<&Path>,
    player_id: i64,
    mode: Option<u8>,
) -> io::Result<bool> {
    let Some(database) = database else {
        return Ok(false);
    };
    if player_id <= 0 {
        return Ok(false);
    }
    let path = sidecar_path(database);
    ensure_sidecar(&path)?;
    let conn = Connection::open(&path).map_err(io::Error::other)?;
    conn.busy_timeout(std::time::Duration::from_millis(250))
        .map_err(io::Error::other)?;
    conn.query_row(
        "SELECT no_items FROM qol_room_preferences WHERE player_id=?1 AND mode=?2",
        params![player_id, i64::from(mode.unwrap_or(0))],
        |row| Ok(row.get::<_, i64>(0)? != 0),
    )
    .optional()
    .map(|value| value.unwrap_or(false))
    .map_err(io::Error::other)
}

fn sidecar_path(database: &Path) -> PathBuf {
    let mut value = database.as_os_str().to_os_string();
    value.push(".qol-preferences.sqlite");
    PathBuf::from(value)
}

fn ensure_sidecar(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        platform::provision_private_dir(parent)?;
    }
    match platform::private_options()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            platform::private_file(path)?;
        }
        Err(error) => return Err(error),
    }
    let conn = Connection::open(path).map_err(io::Error::other)?;
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=FULL;
         CREATE TABLE IF NOT EXISTS qol_map_preferences(
           player_id INTEGER NOT NULL CHECK(player_id > 0),
           mode INTEGER NOT NULL CHECK(mode BETWEEN 0 AND 255),
           map_code INTEGER NOT NULL CHECK(map_code BETWEEN 0 AND 65535),
           map_name TEXT NOT NULL CHECK(length(map_name) BETWEEN 1 AND 64),
           updated_at INTEGER NOT NULL,
           PRIMARY KEY(player_id, mode)
         ) STRICT;
         CREATE TABLE IF NOT EXISTS qol_room_preferences(
           player_id INTEGER NOT NULL CHECK(player_id > 0),
           mode INTEGER NOT NULL CHECK(mode BETWEEN 0 AND 255),
           no_items INTEGER NOT NULL CHECK(no_items IN (0, 1)),
           updated_at INTEGER NOT NULL,
           PRIMARY KEY(player_id, mode)
         ) STRICT;",
    )
    .map_err(io::Error::other)
}

fn format_stats(lobby: Option<&Lobby>, room: Option<&BotRoomSnapshot>) -> String {
    match (lobby, room) {
        (Some(lobby), Some(room)) => format!(
            "[QOL] Phòng {} · {} người; toàn sảnh {} người / {} phòng.",
            room.key.session,
            room.member_teams.len(),
            lobby.online_players,
            lobby.room_count
        ),
        (Some(lobby), None) => format!(
            "[QOL] Toàn sảnh: {} người / {} phòng.",
            lobby.online_players, lobby.room_count
        ),
        _ => "[QOL] Chưa lấy được thống kê lúc này.".into(),
    }
}

fn player_result(record: &MatchRecord, player_id: i64) -> Option<&'static str> {
    let participant = record
        .start
        .players
        .iter()
        .find(|player| player.player_id == player_id)?;
    let finish = record.finish.as_ref()?;
    let result = finish
        .players
        .iter()
        .find(|player| player.slot == participant.slot)?
        .outcome;
    Some(match result {
        crate::accounts::MatchOutcome::Win => "win",
        crate::accounts::MatchOutcome::Loss => "loss",
        crate::accounts::MatchOutcome::Draw => "draw",
        crate::accounts::MatchOutcome::Cancelled => "cancelled",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_qol_aliases_and_rejects_embedded_commands() {
        assert_eq!(parse(" !HELP "), Some(Command::Help));
        assert_eq!(parse("/online"), Some(Command::Online));
        assert_eq!(parse(".room"), Some(Command::Room));
        assert_eq!(parse("@ping"), Some(Command::Ping));
        assert_eq!(parse("!stats"), Some(Command::Stats));
        assert_eq!(parse("!last"), Some(Command::Last));
        assert_eq!(parse("hello !help"), None);
    }

    #[test]
    fn help_and_ping_are_safe_static_notices() {
        assert!(notice(Command::Help, None, None, false, 0, 0, None).contains("!online"));
        assert!(!notice(Command::Help, None, None, false, 0, 0, None).contains("!room"));
        assert!(notice(Command::Help, None, None, true, 0, 0, None).contains("!bot help"));
        assert_eq!(
            notice(
                Command::Ping,
                None,
                None,
                false,
                0,
                0,
                Some(Duration::from_millis(7))
            ),
            "[QOL] Pong · 7 ms."
        );
        let lobby = Lobby {
            online_players: 4,
            room_count: 2,
            rooms: Vec::new(),
            active_rounds: 1,
            loading_rounds: 0,
        };
        let online = notice(Command::Online, Some(&lobby), None, true, 2, 0, None);
        assert!(online.contains("2 người") && online.contains("2 Bot"));
    }

    #[test]
    fn shop_denial_notice_maps_only_safe_bounded_reasons() {
        for reason in [
            "insufficient_funds",
            "insufficient_lucci",
            "bag_limit",
            "unknown_item_key",
            "no_catalog",
            "unsupported_currency",
            "invalid_recipient",
            "not_owned",
            "purchase_failed",
            "backend_error",
        ] {
            assert!(
                shop_denial_notice(reason).is_some(),
                "missing safe mapping: {reason}"
            );
        }
        assert_eq!(
            shop_denial_notice("insufficient_funds").as_deref(),
            Some("[Shop] Không đủ Lucci/Cash để mua món này.")
        );
        assert_eq!(shop_denial_notice("item_key_123"), None);
    }

    #[test]
    fn room_notice_separates_humans_and_bots() {
        let room = BotRoomSnapshot {
            key: crate::room_registry::RoomKey {
                id: crate::room_registry::RoomId(3),
                session: 9,
                generation: 1,
            },
            in_waiting_room: true,
            host_identity: Some(1),
            open_slots: 2,
            password: Vec::new(),
            team_mode: false,
            coop_single_team: false,
            ai_battle: false,
            player_choices: true,
            member_teams: vec![(0, 1, 0), (1, 0xB001, 1), (2, 0xB002, 0)],
            admitted_characters: Vec::new(),
            existing_characters: Vec::new(),
            host_display_name: Some("Host".into()),
            room_title: "Room".into(),
        };
        let text = notice(Command::Room, None, Some(&room), true, 2, 2, None);
        assert!(text.contains("1 người") && text.contains("2 Bot"));
        assert!(text.contains("còn 2 ô") && text.contains("chờ"));
    }

    #[test]
    fn history_notices_are_bounded_and_distinguish_empty_history() {
        assert!(history_notice(Command::Last, &[], 7).contains("Chưa có trận"));
        let record = MatchRecord {
            id: 1,
            start: crate::accounts::MatchStart {
                key: crate::accounts::MatchKey {
                    boot_epoch: 1,
                    room_session: 1,
                    room_id: 1,
                    room_generation: 1,
                    round: 1,
                },
                map_code: 278,
                map_name: "Forest07".into(),
                started_at: 1,
                players: vec![crate::accounts::MatchParticipant {
                    account_id: 7,
                    player_id: 7,
                    slot: 0,
                    character_key: 1,
                    team: 0,
                }],
            },
            finish: Some(crate::accounts::MatchFinish {
                ended_at: 2,
                reason: crate::accounts::MatchEndReason::Elimination,
                players: vec![crate::accounts::MatchPlayerFinish {
                    slot: 0,
                    outcome: crate::accounts::MatchOutcome::Win,
                    exit: crate::accounts::MatchExit::Present,
                    pickup_lucci: 0,
                }],
            }),
            reward_per_player: 0,
        };
        assert!(
            history_notice(Command::Last, std::slice::from_ref(&record), 7).contains("Forest07")
        );
        assert!(history_notice(Command::Stats, &[record], 7).contains("thắng 1"));
    }

    #[test]
    fn history_stats_cover_loss_draw_and_cancelled_outcomes() {
        fn record(id: i64, outcome: crate::accounts::MatchOutcome) -> MatchRecord {
            MatchRecord {
                id,
                start: crate::accounts::MatchStart {
                    key: crate::accounts::MatchKey {
                        boot_epoch: 1,
                        room_session: id as u16,
                        room_id: id as u32,
                        room_generation: 1,
                        round: 1,
                    },
                    map_code: 501,
                    map_name: "Village00".into(),
                    started_at: id,
                    players: vec![crate::accounts::MatchParticipant {
                        account_id: 7,
                        player_id: 7,
                        slot: 0,
                        character_key: 1,
                        team: 0,
                    }],
                },
                finish: Some(crate::accounts::MatchFinish {
                    ended_at: id + 1,
                    reason: crate::accounts::MatchEndReason::Elimination,
                    players: vec![crate::accounts::MatchPlayerFinish {
                        slot: 0,
                        outcome,
                        exit: crate::accounts::MatchExit::Present,
                        pickup_lucci: 0,
                    }],
                }),
                reward_per_player: 0,
            }
        }
        let text = history_notice(
            Command::Stats,
            &[
                record(1, crate::accounts::MatchOutcome::Loss),
                record(2, crate::accounts::MatchOutcome::Draw),
                record(3, crate::accounts::MatchOutcome::Cancelled),
            ],
            7,
        );
        assert!(text.contains("thua 1") && text.contains("hòa 1") && text.contains("hủy 1"));
    }

    #[test]
    fn map_preferences_are_scoped_by_player_and_mode() {
        let root = std::env::temp_dir().join(format!("kr-qol-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let db = root.join("accounts.sqlite");
        remember_map(Some(&db), 7, Some(15), 278, "Forest07").unwrap();
        remember_map(Some(&db), 7, Some(0), 501, "Village00").unwrap();
        assert_eq!(
            last_map(Some(&db), 7, Some(15)).unwrap(),
            Some((278, "Forest07".into()))
        );
        assert_eq!(
            last_map(Some(&db), 7, Some(0)).unwrap(),
            Some((501, "Village00".into()))
        );
        assert_eq!(last_map(Some(&db), 8, Some(15)).unwrap(), None);
        remember_no_items(Some(&db), 7, Some(15), true).unwrap();
        assert!(last_no_items(Some(&db), 7, Some(15)).unwrap());
        assert!(!last_no_items(Some(&db), 7, Some(0)).unwrap());
        let _ = std::fs::remove_dir_all(root);
    }
}
