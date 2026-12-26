//! Player-facing quality-of-life chat commands.
//!
//! These commands are deliberately handled at the authenticated in-game layer.
//! They expose only bounded, server-owned summaries and never echo credentials,
//! addresses, database paths, or raw diagnostics.

use crate::{accounts::MatchRecord, bot_ai::BotRoomSnapshot, monitoring::Lobby};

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
) -> String {
    match command {
        Command::Help => help_notice(room.is_some(), bot_enabled),
        Command::Online => match lobby {
            Some(lobby) => format!(
                "[QOL] Online: {} người, {} phòng ({} đang chơi, {} đang tải).",
                lobby.online_players, lobby.room_count, lobby.active_rounds, lobby.loading_rounds
            ),
            None => "[QOL] Chưa lấy được trạng thái sảnh.".into(),
        },
        Command::Room => match room {
            Some(room) => {
                let phase = if room.in_waiting_room { "chờ" } else { "đang chơi" };
                format!(
                    "[QOL] Phòng {}: {} · {} người · còn {} ô · {}.",
                    room.key.session,
                    room.room_title,
                    room.member_teams.len(),
                    room.open_slots,
                    phase
                )
            }
            None => "[QOL] Bạn chưa ở trong phòng.".into(),
        },
        Command::Ping => {
            "[QOL] Pong từ server. Hãy dùng thời gian hiển thị ở client để đọc RTT; server không giả lập số ping.".into()
        }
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
        assert!(notice(Command::Help, None, None, false).contains("!online"));
        assert!(!notice(Command::Help, None, None, false).contains("!room"));
        assert!(notice(Command::Help, None, None, true).contains("!bot help"));
        assert!(notice(Command::Ping, None, None, false).contains("RTT"));
    }

    #[test]
    fn shop_denial_notice_maps_only_safe_bounded_reasons() {
        assert_eq!(
            shop_denial_notice("insufficient_funds").as_deref(),
            Some("[Shop] Không đủ Lucci/Cash để mua món này.")
        );
        assert_eq!(shop_denial_notice("item_key_123"), None);
    }
}
