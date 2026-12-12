//! In-game `!bot` (and `/bot`) chat command parser, 3-tier `BotMode` policy gate, and Waiting-Room
//! host authorization (`C->S 18 -> S->C 28`).
//!
//! Intercepted before chat rate-limiting, mute checks, and public chat broadcast
//! so `!bot ...` commands never leak into public Lobby or Waiting Room chat.

use crate::{
    accounts::Player,
    bot_ai::{BotDifficulty, BotLocale, BotManager, BotMode},
    room_registry::RoomKey,
    room_service::Hub,
};
use std::{io, sync::Arc};

pub(crate) const BOT_OFF_NOTICE: &str =
    "[Bot] Máy chủ đang tắt chế độ Bot AI (chỉ người đấu người).";
pub(crate) const BOT_HELP_NOTICE: &str = "[Bot] !bot add [easy|normal|hard|pro] [1-7] | !bot fill [độ khó] | !bot diff <độ khó> | !bot clear | !bot match on|off";
pub(crate) const BOT_ROOM_ONLY_MATCH_NOTICE: &str =
    "[Bot] Máy chủ chỉ cho gọi Bot trong phòng thường (Ghép trận chỉ người đấu người).";
pub(crate) const BOT_NOT_IN_WAITING_ROOM: &str =
    "[Bot] Lệnh này chỉ dùng khi đang ở trong Phòng chờ.";
pub(crate) const BOT_HOST_ONLY_NOTICE: &str =
    "[Bot] Chỉ chủ phòng mới có quyền điều khiển Bot AI trong phòng.";
const BOT_SPAWN_FAILED: &str = "[Bot] Không thể gọi Bot lúc này. Vui lòng thử lại.";
pub(crate) const BOT_ROOM_FULL_NOTICE: &str = "[Bot] Phòng không còn ô mở để gọi thêm Bot AI.";
pub(crate) const BOT_MATCH_ON_NOTICE: &str =
    "[Bot] Đã BẬT tự bù Bot AI khi Ghép trận / Đấu hạng / Giải đấu.";
pub(crate) const BOT_MATCH_OFF_NOTICE: &str =
    "[Bot] Đã TẮT bù Bot AI — chỉ ghép trận với người chơi thật.";

pub(crate) fn is_bot_chat_text(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.len() < 4 {
        return false;
    }
    let bytes = trimmed.as_bytes();
    matches!(bytes[0], b'!' | b'/' | b'.' | b'@')
        && bytes[1..4].eq_ignore_ascii_case(b"bot")
        && (bytes.len() == 4 || bytes[4].is_ascii_whitespace())
}

/// Decode `C->S 18` chat payload; returns `Ok(Some(text))` iff it is a `!bot` / `/bot` command.
pub(crate) fn try_decode_bot_command(body18: &[u8]) -> io::Result<Option<String>> {
    let text = kr_wire::kr00967::room_chat18(body18)?;
    if is_bot_chat_text(&text) {
        Ok(Some(text))
    } else {
        Ok(None)
    }
}

fn notice28(text: &str) -> io::Result<Vec<u8>> {
    kr_wire::kr00967::room_chat28_literal(text)
}

fn verify_waiting_room_host(
    hub: Option<&Arc<Hub>>,
    sender: &Player,
    current_room: Option<RoomKey>,
) -> Result<u16, &'static str> {
    let Some(room_key) = current_room else {
        return Err(BOT_NOT_IN_WAITING_ROOM);
    };
    let Some(hub) = hub else {
        return Err(BOT_NOT_IN_WAITING_ROOM);
    };
    let Ok(Some(snapshot)) = hub.bot_room_snapshot_by_number(room_key.session) else {
        return Err(BOT_NOT_IN_WAITING_ROOM);
    };
    if !snapshot.in_waiting_room {
        return Err(BOT_NOT_IN_WAITING_ROOM);
    }
    if snapshot.host_identity != Some(sender.wire_id) {
        return Err(BOT_HOST_ONLY_NOTICE);
    }
    Ok(room_key.session)
}

fn parse_add_args(tokens: &[&str], default_diff: BotDifficulty) -> Option<(BotDifficulty, usize)> {
    match tokens {
        [] => Some((default_diff, 1)),
        [a] => {
            if let Some(diff) = BotDifficulty::from_token(a) {
                Some((diff, 1))
            } else if let Ok(n) = a.parse::<usize>()
                && (1..=7).contains(&n)
            {
                Some((default_diff, n))
            } else {
                None
            }
        }
        [a, b] => {
            if let (Some(diff), Ok(n)) = (BotDifficulty::from_token(a), b.parse::<usize>())
                && (1..=7).contains(&n)
            {
                Some((diff, n))
            } else if let (Ok(n), Some(diff)) = (a.parse::<usize>(), BotDifficulty::from_token(b))
                && (1..=7).contains(&n)
            {
                Some((diff, n))
            } else {
                None
            }
        }
        _ => None,
    }
}

pub(crate) async fn execute_bot_command(
    bot_manager: Option<&Arc<BotManager>>,
    hub: Option<&Arc<Hub>>,
    sender: &Player,
    current_room: Option<RoomKey>,
    raw_text: &str,
) -> io::Result<Vec<u8>> {
    let Some(manager) = bot_manager else {
        return notice28(BOT_OFF_NOTICE);
    };
    if manager.bot_mode() == BotMode::Off {
        return notice28(BOT_OFF_NOTICE);
    }

    let trimmed = raw_text.trim();
    let tail = trimmed.get(4..).unwrap_or("").trim();
    if tail.is_empty() {
        return notice28(BOT_HELP_NOTICE);
    }
    let parts: Vec<&str> = tail.split_whitespace().collect();
    let subcmd = parts[0].to_ascii_lowercase();
    let args = &parts[1..];

    match subcmd.as_str() {
        "help" | "?" => notice28(BOT_HELP_NOTICE),
        "lang" => {
            if args.len() != 1 {
                return notice28("[Bot] !bot lang <vi|en|ko>");
            }
            let Some(loc) = BotLocale::from_tag(args[0]) else {
                return notice28("[Bot] !bot lang <vi|en|ko>");
            };
            manager.set_locale(loc);
            notice28(&format!(
                "[Bot] Đã đổi ngôn ngữ nickname Bot sang: {}.",
                loc.as_str().to_ascii_uppercase()
            ))
        }
        "match" => {
            if args.len() != 1 {
                return notice28(BOT_HELP_NOTICE);
            }
            let allow = match args[0].to_ascii_lowercase().as_str() {
                "on" | "1" | "true" | "bat" => true,
                "off" | "0" | "false" | "tat" => false,
                _ => return notice28(BOT_HELP_NOTICE),
            };
            let account_opt = (sender.account_id > 0).then_some(sender.account_id);
            let store = Arc::clone(manager);
            let name = sender.display_name.clone();
            if tokio::task::spawn_blocking(move || {
                store.set_player_matchmaking_bots(account_opt, &name, allow)
            })
            .await
            .map_err(io::Error::other)?
            .is_err()
            {
                return notice28("[Bot] Không thể lưu tùy chọn lúc này. Vui lòng thử lại.");
            }
            if allow {
                if manager.bot_mode() == BotMode::RoomOnly {
                    notice28(BOT_ROOM_ONLY_MATCH_NOTICE)
                } else {
                    notice28(BOT_MATCH_ON_NOTICE)
                }
            } else {
                notice28(BOT_MATCH_OFF_NOTICE)
            }
        }
        "add" => {
            let room_number = match verify_waiting_room_host(hub, sender, current_room) {
                Ok(num) => num,
                Err(msg) => return notice28(msg),
            };
            let Some((difficulty, count)) = parse_add_args(args, manager.default_difficulty())
            else {
                return notice28(BOT_HELP_NOTICE);
            };
            let Ok(spawned) = manager
                .spawn_bots_for_room(room_number, count, difficulty, None)
                .await
            else {
                return notice28(BOT_SPAWN_FAILED);
            };
            if spawned == 0 {
                notice28(BOT_ROOM_FULL_NOTICE)
            } else {
                notice28(&format!(
                    "[Bot] Đã gọi {spawned} Bot AI ({}).",
                    difficulty.label_vi()
                ))
            }
        }
        "fill" => {
            let room_number = match verify_waiting_room_host(hub, sender, current_room) {
                Ok(num) => num,
                Err(msg) => return notice28(msg),
            };
            let difficulty = match args {
                [] => manager.default_difficulty(),
                [tok] => match BotDifficulty::from_token(tok) {
                    Some(d) => d,
                    None => return notice28(BOT_HELP_NOTICE),
                },
                _ => return notice28(BOT_HELP_NOTICE),
            };
            let Ok(spawned) = manager.fill_bots_for_room(room_number, difficulty).await else {
                return notice28(BOT_SPAWN_FAILED);
            };
            if spawned == 0 {
                notice28(BOT_ROOM_FULL_NOTICE)
            } else {
                notice28(&format!(
                    "[Bot] Đã lấp đầy {spawned} Bot AI ({}).",
                    difficulty.label_vi()
                ))
            }
        }
        "diff" | "difficulty" => {
            let room_number = match verify_waiting_room_host(hub, sender, current_room) {
                Ok(num) => num,
                Err(msg) => return notice28(msg),
            };
            let [tok] = args else {
                return notice28(BOT_HELP_NOTICE);
            };
            let Some(difficulty) = BotDifficulty::from_token(tok) else {
                return notice28(BOT_HELP_NOTICE);
            };
            let updated = manager.set_room_difficulty(room_number, difficulty);
            if updated == 0 {
                notice28("[Bot] Hiện chưa có Bot AI nào trong phòng.")
            } else {
                notice28(&format!(
                    "[Bot] Đã cập nhật độ khó {updated} Bot AI thành {}.",
                    difficulty.label_vi()
                ))
            }
        }
        "clear" | "off" => {
            let room_number = match verify_waiting_room_host(hub, sender, current_room) {
                Ok(num) => num,
                Err(msg) => return notice28(msg),
            };
            let removed = manager.clear_bots_for_room(room_number).await;
            if removed == 0 {
                notice28("[Bot] Phòng hiện không có Bot AI nào.")
            } else {
                notice28(&format!("[Bot] Đã xoá {removed} Bot AI khỏi phòng."))
            }
        }
        _ => notice28(BOT_HELP_NOTICE),
    }
}
