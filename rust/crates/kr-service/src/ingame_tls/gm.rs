//! In-game `/gm` chat command parser and live authorization/execution.
//!
//! Security invariants:
//! 1. Intercepted before rate-limiting, mute checks, and normal chat broadcast so `/gm...`
//!    never leaks to Lobby, Waiting Room, or Plaza chat under any circumstance.
//! 2. `Store::is_account_gm(account_id)` is checked live against SQLite on every invocation
//!    (never cached in session state), so revoking GM takes effect immediately.
//! 3. Every write operation records `operator_audit` with the GM's display name as `actor`
//!    and `"ingame:/gm <subcmd>"` as `reason`.

use crate::{
    account_bridge::Bridge,
    accounts::{Admin, ChatMuteReason, Error, ItemGrant, Player, ShopCatalog, utc},
    admin_ops::{
        Command, LiveSessionRegistry, execute_with_audit, kick_account_everywhere,
        random_idempotency_key, with_live_store,
    },
    room_registry::RoomKey,
    room_service::Hub,
    web_shop::WebShopAuth,
};
use std::{io, path::Path, sync::Arc, time::Duration};
use tokio::{task::spawn_blocking, time::timeout};

pub(crate) const DENIED_NOTICE: &str = "[GM] Không có quyền thực thi lệnh GM.";
pub(crate) const HELP_NOTICE: &str = "[GM] Lệnh: /gm notice | kick | mute | close | grant";
pub(crate) const USAGE_NOTICE: &str = "[GM] Cú pháp: /gm notice <nội dung>";
pub(crate) const NOTICE_TOO_LONG: &str = "[GM] Nội dung thông báo quá dài hoặc không hợp lệ.";
pub(crate) const NOTICE_SENT: &str = "[GM] Đã phát thông báo toàn máy chủ.";
pub(crate) const USAGE_KICK: &str = "[GM] Cú pháp: /gm kick <tên>";
pub(crate) const USAGE_MUTE: &str = "[GM] Cú pháp: /gm mute <tên> <phút>";
pub(crate) const USAGE_CLOSE: &str = "[GM] Cú pháp: /gm close";
pub(crate) const CLOSE_NOT_IN_ROOM: &str = "[GM] Lệnh /gm close chỉ dùng khi đang ở trong phòng.";
pub(crate) const CLOSE_FAILED: &str = "[GM] Không thể đóng phòng hiện tại.";
pub(crate) const USAGE_GRANT: &str = "[GM] Cú pháp: /gm grant <tên> <lucci|sku> [số lượng]";
pub(crate) const TARGET_NOT_FOUND: &str = "[GM] Không tìm thấy người chơi.";
pub(crate) const TARGET_AMBIGUOUS: &str = "[GM] Tên người chơi trùng lặp, hãy dùng login.";
pub(crate) const ACTION_FAILED: &str = "[GM] Thao tác thất bại: dữ liệu không hợp lệ.";
pub(crate) const MUTED_NOTICE: &str = "[Hệ thống] Bạn đang bị cấm chat tạm thời.";

pub(crate) struct GmEnv<'a> {
    pub database: Option<&'a Path>,
    pub catalog: Option<&'a ShopCatalog>,
    pub web_shop_auth: Option<&'a WebShopAuth>,
    pub bridge: Option<&'a Bridge>,
    pub live_sessions: &'a LiveSessionRegistry,
    pub lobby_chat: &'a super::lobby_chat::Directory,
    pub hub: Option<&'a Arc<Hub>>,
    pub full_game: Option<&'a Arc<super::live_fullgame::LiveFullGameHub>>,
}

pub(crate) fn is_gm_chat_text(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.len() < 3 {
        return false;
    }
    let bytes = trimmed.as_bytes();
    matches!(bytes[0], b'/' | b'!' | b'.')
        && bytes[1..3].eq_ignore_ascii_case(b"gm")
        && (bytes.len() == 3 || bytes[3].is_ascii_whitespace())
}

/// Decode `C->S 18` chat payload; returns `Ok(Some(text))` iff it is a `/gm` command.
pub(crate) fn try_decode_gm_command(body18: &[u8]) -> io::Result<Option<String>> {
    let text = kr_wire::kr00967::room_chat18(body18)?;
    if is_gm_chat_text(&text) {
        Ok(Some(text))
    } else {
        Ok(None)
    }
}

pub(crate) fn notice28(text: &str) -> io::Result<Vec<u8>> {
    kr_wire::kr00967::room_chat28_literal(text)
}

/// Check whether `player_id` currently has an active operator/moderation chat mute.
pub(crate) async fn check_sender_muted(
    database: &Path,
    player_id: i64,
) -> io::Result<Option<Vec<u8>>> {
    let db = database.to_path_buf();
    let muted = spawn_blocking(move || {
        let now = utc().map_err(|e| io::Error::other(e.to_string()))?;
        let status = with_live_store(&db, |store| store.social_mute_status(player_id, now))
            .map_err(|e| io::Error::other(e.to_string()))?;
        Ok::<bool, io::Error>(status.is_some())
    })
    .await
    .map_err(io::Error::other)??;
    if muted {
        Ok(Some(notice28(MUTED_NOTICE)?))
    } else {
        Ok(None)
    }
}

fn map_target_error(error: Error) -> &'static str {
    match error {
        Error::InvalidCredentials => TARGET_NOT_FOUND,
        Error::Conflict => TARGET_AMBIGUOUS,
        _ => ACTION_FAILED,
    }
}

pub(crate) async fn execute_gm_command(
    env: GmEnv<'_>,
    sender: &Player,
    current_room: Option<RoomKey>,
    raw_text: &str,
) -> io::Result<Vec<u8>> {
    let Some(database) = env.database else {
        return notice28(DENIED_NOTICE);
    };
    let db_check = database.to_path_buf();
    let sender_account_id = sender.account_id;
    let is_gm = spawn_blocking(move || {
        with_live_store(&db_check, |store| store.is_account_gm(sender_account_id))
    })
    .await
    .map_err(io::Error::other)?;
    match is_gm {
        Ok(true) => {}
        Ok(false) | Err(Error::InvalidInput | Error::InvalidCredentials) => {
            return notice28(DENIED_NOTICE);
        }
        Err(error) => return Err(io::Error::other(error.to_string())),
    }

    let trimmed = raw_text.trim();
    let after_prefix = trimmed.get(3..).unwrap_or("").trim();
    if after_prefix.is_empty() {
        return notice28(HELP_NOTICE);
    }
    let (subcmd_raw, tail_raw) = match after_prefix.find(char::is_whitespace) {
        Some(idx) => (&after_prefix[..idx], after_prefix[idx..].trim()),
        None => (after_prefix, ""),
    };
    let subcmd = subcmd_raw.to_ascii_lowercase();
    let actor_name = sender.display_name.clone();

    match subcmd.as_str() {
        "notice" => {
            if tail_raw.is_empty() {
                return notice28(USAGE_NOTICE);
            }
            let broadcast_text = format!("[GM] {tail_raw}");
            let Ok(broadcast_body) = kr_wire::kr00967::room_chat28_literal(&broadcast_text) else {
                return notice28(NOTICE_TOO_LONG);
            };
            let db = database.to_path_buf();
            let detail = tail_raw.to_owned();
            let actor = actor_name;
            spawn_blocking(move || {
                with_live_store(&db, |store| {
                    let admin = Admin {
                        actor: &actor,
                        reason: "ingame:/gm notice",
                    };
                    store.operator_event(&admin, "gm_notice", ("broadcast", &detail), "ok")
                })
            })
            .await
            .map_err(io::Error::other)?
            .map_err(|e| io::Error::other(e.to_string()))?;

            let _ = env.lobby_chat.broadcast_system_notice(&broadcast_body);
            if let Some(hub) = env.hub {
                let _ = hub.broadcast_system_notice(&broadcast_body, None);
            }
            if let Some(fg) = env.full_game {
                let _ = fg.broadcast_plaza_notice(&broadcast_body).await;
            }
            notice28(NOTICE_SENT)
        }
        "kick" => {
            if tail_raw.is_empty() || tail_raw.chars().any(char::is_whitespace) {
                return notice28(USAGE_KICK);
            }
            let db = database.to_path_buf();
            let target_name = tail_raw.to_owned();
            let actor = actor_name;
            let auth = env.web_shop_auth.cloned();
            let bridge = env.bridge.cloned();
            let live = env.live_sessions;
            // Run DB lookup + session revocation on blocking pool, then evict live handle.
            let outcome = spawn_blocking(move || {
                with_live_store(&db, |store| {
                    let target = store.resolve_target_player(&target_name)?;
                    let admin = Admin {
                        actor: &actor,
                        reason: "ingame:/gm kick",
                    };
                    store.revoke(&admin, target.account_id, None)?;
                    Ok(target)
                })
            })
            .await
            .map_err(io::Error::other)?;
            match outcome {
                Ok(target) => {
                    if let Some(ref a) = auth {
                        a.revoke_player(target.player_id);
                    }
                    if let Some(ref b) = bridge {
                        b.forget_player(target.player_id);
                    }
                    let _ = live.kick_account(target.account_id);
                    notice28(&format!("[GM] Đã ngắt kết nối {}.", target.display_name))
                }
                Err(err) => notice28(map_target_error(err)),
            }
        }
        "mute" => {
            let mut parts = tail_raw.split_whitespace();
            let (Some(target_raw), Some(minutes_raw), None) =
                (parts.next(), parts.next(), parts.next())
            else {
                return notice28(USAGE_MUTE);
            };
            let Ok(minutes) = minutes_raw.parse::<u32>() else {
                return notice28(USAGE_MUTE);
            };
            if !(1..=525_600).contains(&minutes) {
                return notice28(USAGE_MUTE);
            }
            let duration_seconds = minutes.saturating_mul(60);
            let db = database.to_path_buf();
            let target_name = target_raw.to_owned();
            let actor = actor_name;
            let outcome = spawn_blocking(move || {
                with_live_store(&db, |store| {
                    let target = store.resolve_target_player(&target_name)?;
                    let admin = Admin {
                        actor: &actor,
                        reason: "ingame:/gm mute",
                    };
                    execute_with_audit(
                        store,
                        &admin,
                        Command::SocialMuteSet {
                            player_id: target.player_id,
                            duration_seconds,
                            mute_reason: ChatMuteReason::Moderation,
                        },
                        None,
                    )?;
                    Ok(target)
                })
            })
            .await
            .map_err(io::Error::other)?;
            match outcome {
                Ok(target) => notice28(&format!(
                    "[GM] Đã cấm chat {} trong {} phút.",
                    target.display_name, minutes
                )),
                Err(err) => notice28(map_target_error(err)),
            }
        }
        "close" => {
            if !tail_raw.is_empty() {
                return notice28(USAGE_CLOSE);
            }
            let Some(room_key) = current_room else {
                return notice28(CLOSE_NOT_IN_ROOM);
            };
            let Some(hub) = env.hub.cloned() else {
                return notice28(CLOSE_FAILED);
            };
            let close_res = hub.operator_close(room_key);
            let (closed, ticket) = match close_res {
                Ok(Some(ticket)) => (true, ticket),
                Ok(None) | Err(_) => (false, None),
            };
            let mut audit_result = if closed { "ok" } else { "rejected" };
            if let Some(ticket) = ticket
                && !matches!(
                    timeout(Duration::from_secs(7), ticket.wait()).await,
                    Ok(Ok(()))
                )
            {
                audit_result = "journal_unconfirmed";
            }
            let db = database.to_path_buf();
            let actor = actor_name;
            let room_audit_id = format!(
                "{}:{}:{}",
                room_key.id.0, room_key.session, room_key.generation
            );
            spawn_blocking(move || {
                with_live_store(&db, |store| {
                    let admin = Admin {
                        actor: &actor,
                        reason: "ingame:/gm close",
                    };
                    store.operator_event(
                        &admin,
                        "close_room",
                        ("room", &room_audit_id),
                        audit_result,
                    )
                })
            })
            .await
            .map_err(io::Error::other)?
            .map_err(|e| io::Error::other(e.to_string()))?;

            if closed {
                notice28(&format!("[GM] Đã đóng phòng #{}.", room_key.id.0))
            } else {
                notice28(CLOSE_FAILED)
            }
        }
        "grant" => {
            let parts: Vec<&str> = tail_raw.split_whitespace().collect();
            if !(2..=3).contains(&parts.len()) {
                return notice28(USAGE_GRANT);
            }
            let target_raw = parts[0];
            let kind_or_sku = parts[1];
            if kind_or_sku.eq_ignore_ascii_case("lucci") {
                let Some(amount_str) = parts.get(2) else {
                    return notice28(USAGE_GRANT);
                };
                let Ok(amount) = amount_str.parse::<i64>() else {
                    return notice28(USAGE_GRANT);
                };
                if !(1..=1_000_000_000_000).contains(&amount) {
                    return notice28(USAGE_GRANT);
                }
                let key = random_idempotency_key("gm-lucci")?;
                let db = database.to_path_buf();
                let target_name = target_raw.to_owned();
                let actor = actor_name;
                let outcome = spawn_blocking(move || {
                    with_live_store(&db, |store| {
                        let target = store.resolve_target_player(&target_name)?;
                        let admin = Admin {
                            actor: &actor,
                            reason: "ingame:/gm grant",
                        };
                        execute_with_audit(
                            store,
                            &admin,
                            Command::AdminGrantLucci {
                                player_id: target.player_id,
                                lucci_delta: amount,
                                idempotency_key: key.clone(),
                            },
                            None,
                        )?;
                        Ok(target)
                    })
                })
                .await
                .map_err(io::Error::other)?;
                match outcome {
                    Ok(target) => notice28(&format!(
                        "[GM] Đã tặng {} Lucci cho {}.",
                        amount, target.display_name
                    )),
                    Err(err) => notice28(map_target_error(err)),
                }
            } else {
                let quantity = match parts.get(2) {
                    None => 1u32,
                    Some(q_str) => match q_str.parse::<u32>() {
                        Ok(q) if (1..=1_000_000).contains(&q) => q,
                        _ => return notice28(USAGE_GRANT),
                    },
                };
                if !(1..=64).contains(&kind_or_sku.len())
                    || kind_or_sku.chars().any(char::is_control)
                {
                    return notice28(USAGE_GRANT);
                }
                let grant = env
                    .catalog
                    .and_then(|cat| cat.item(kind_or_sku))
                    .map(|item| item.grant)
                    .unwrap_or(ItemGrant::Permanent);
                let sku_owned = kind_or_sku.to_owned();
                let sku_reply = sku_owned.clone();
                let key = random_idempotency_key("gm-item")?;
                let db = database.to_path_buf();
                let target_name = target_raw.to_owned();
                let actor = actor_name;
                let outcome = spawn_blocking(move || {
                    with_live_store(&db, |store| {
                        let target = store.resolve_target_player(&target_name)?;
                        let admin = Admin {
                            actor: &actor,
                            reason: "ingame:/gm grant",
                        };
                        execute_with_audit(
                            store,
                            &admin,
                            Command::AdminGrantItem {
                                player_id: target.player_id,
                                sku_id: sku_owned.clone(),
                                quantity,
                                grant,
                                idempotency_key: key.clone(),
                            },
                            None,
                        )?;
                        Ok(target)
                    })
                })
                .await
                .map_err(io::Error::other)?;
                match outcome {
                    Ok(target) => notice28(&format!(
                        "[GM] Đã tặng {} x{} cho {}.",
                        sku_reply, quantity, target.display_name
                    )),
                    Err(err) => notice28(map_target_error(err)),
                }
            }
        }
        _ => {
            let _ = kick_account_everywhere;
            notice28(HELP_NOTICE)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_gm_notice_templates_encode_cleanly_in_949x() {
        let templates = [
            DENIED_NOTICE,
            HELP_NOTICE,
            USAGE_NOTICE,
            NOTICE_TOO_LONG,
            NOTICE_SENT,
            USAGE_KICK,
            USAGE_MUTE,
            USAGE_CLOSE,
            CLOSE_NOT_IN_ROOM,
            CLOSE_FAILED,
            USAGE_GRANT,
            TARGET_NOT_FOUND,
            TARGET_AMBIGUOUS,
            ACTION_FAILED,
            MUTED_NOTICE,
            "[GM] Bảo trì máy chủ sau 5 phút.",
            "[GM] Đã ngắt kết nối BảoBối01.",
            "[GM] Đã cấm chat BảoBối01 trong 30 phút.",
            "[GM] Đã đóng phòng #42.",
            "[GM] Đã tặng 50000 Lucci cho BảoBối01.",
            "[GM] Đã tặng balloon_red x5 cho BảoBối01.",
        ];
        for text in templates {
            let encoded =
                notice28(text).unwrap_or_else(|e| panic!("failed encoding {text:?}: {e}"));
            assert!(encoded.len() >= 4, "{text:?}");
        }
    }

    #[test]
    fn gm_prefix_detection_is_strict_and_case_insensitive() {
        assert!(is_gm_chat_text("/gm"));
        assert!(is_gm_chat_text("  /GM  "));
        assert!(is_gm_chat_text("/gm notice Xin chào"));
        assert!(is_gm_chat_text("/Gm kick AlphaOne"));
        assert!(!is_gm_chat_text("gm notice hi"));
        assert!(!is_gm_chat_text("/gmm notice hi"));
        assert!(!is_gm_chat_text("hello /gm notice hi"));
    }
}
