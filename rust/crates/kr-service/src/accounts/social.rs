//! Social storage and company policy. Player actions take server-resolved IDs;
//! local operator actions take an Admin and audit changes in the same transaction.
use super::*;

#[cfg(test)]
#[path = "social_tests.rs"]
mod tests;

pub const FRIEND_CAP: i64 = 100;
pub const BLOCK_CAP: i64 = 100;
/// Separate incoming and outgoing caps keep request lists bounded.
pub const FRIEND_REQUEST_CAP: i64 = 100;
pub const GUILD_MEMBER_CAP: i64 = 100;
pub const CHAT_MAX_BYTES: usize = 512;
pub const CHAT_WINDOW_SECONDS: i64 = 10;
pub const CHAT_WINDOW_CAP: i64 = 5;
pub const SOCIAL_MUTE_MAX_SECONDS: u32 = 30 * 86_400;
pub const RANKING_PAGE_MAX: u32 = 100;
pub const RANKING_OFFSET_MAX: u32 = 10_000;

#[derive(Debug, Serialize)]
pub struct ChatAbuseEvent {
    pub id: i64,
    pub sender_id: i64,
    pub recipient_id: Option<i64>,
    pub reason: String,
    pub message_bytes: i64,
    pub accepted_in_window: i64,
    pub at_utc: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct FriendRequest {
    pub sender_id: i64,
    pub recipient_id: i64,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatMuteReason {
    Spam,
    Harassment,
    Moderation,
}
impl ChatMuteReason {
    fn code(self) -> &'static str {
        match self {
            Self::Spam => "spam",
            Self::Harassment => "harassment",
            Self::Moderation => "moderation",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct SocialMute {
    pub mute_until: i64,
    /// Schema 9 stores only the fixed ChatMuteReason codes.
    pub reason: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatPermission {
    Allowed,
    Blocked,
    Muted,
    InvalidLength,
    RateLimited,
}
impl ChatPermission {
    fn denial_code(self) -> Option<&'static str> {
        match self {
            Self::Allowed => None,
            Self::Blocked => Some("blocked"),
            Self::Muted => Some("muted"),
            Self::InvalidLength => Some("invalid_length"),
            Self::RateLimited => Some("rate_limited"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GuildRole {
    Leader,
    Officer,
    Member,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Guild {
    pub id: i64,
    pub name: String,
    pub leader_player_id: i64,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct GuildMember {
    pub player_id: i64,
    pub role: GuildRole,
    pub joined_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuildLeaderAction {
    AddMember(i64),
    RemoveMember(i64),
    TransferLeadership(i64),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RankingEntry {
    pub player_id: i64,
    pub display_name: String,
    pub level: i64,
    pub exp: i64,
    pub wins: i64,
}

fn active_player(db: &Connection, player: i64, now: i64) -> Result<()> {
    let enabled: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM players p JOIN accounts a ON a.id=p.account_id
         WHERE p.id=?1 AND a.disabled=0 AND a.login NOT GLOB '~deleted_*'
         AND NOT EXISTS(SELECT 1 FROM guest_accounts g WHERE g.account_id=a.id AND g.expires_at<=?2))",
        params![player, now],
        |row| row.get(0),
    )?;
    if !enabled {
        return Err(Error::InvalidCredentials);
    }
    Ok(())
}

fn distinct_players(a: i64, b: i64) -> Result<(i64, i64)> {
    if a <= 0 || b <= 0 || a == b {
        return Err(Error::InvalidInput);
    }
    Ok((a.min(b), a.max(b)))
}

fn blocked(db: &Connection, a: i64, b: i64) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM player_blocks WHERE
          (blocker_id=?1 AND blocked_id=?2) OR (blocker_id=?2 AND blocked_id=?1))",
        params![a, b],
        |row| row.get(0),
    )?)
}

fn friends(db: &Connection, pair: (i64, i64)) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM friendships WHERE player_low_id=?1 AND player_high_id=?2)",
        params![pair.0, pair.1],
        |row| row.get(0),
    )?)
}

fn check_friend_capacity(db: &Connection, player: i64) -> Result<()> {
    let count: i64 = db.query_row(
        "SELECT count(*) FROM friendships WHERE player_low_id=?1 OR player_high_id=?1",
        [player],
        |row| row.get(0),
    )?;
    if count >= FRIEND_CAP {
        return Err(Error::Exhausted);
    }
    Ok(())
}

impl Store {
    /// Returns true when a new invitation is saved. An opposite pending
    /// invitation requires an explicit accept; sending never creates a friendship.
    pub fn send_friend_request(&mut self, sender: i64, recipient: i64, now: i64) -> Result<bool> {
        let pair = distinct_players(sender, recipient)?;
        self.at(now, |tx| {
            active_player(tx, sender, now)?;
            active_player(tx, recipient, now)?;
            if blocked(tx, sender, recipient)? {
                return Err(Error::Conflict);
            }
            if friends(tx, pair)? {
                return Ok(false);
            }
            let existing: Option<i64> = tx
                .query_row(
                    "SELECT sender_id FROM friend_requests WHERE
                     min(sender_id,recipient_id)=?1 AND max(sender_id,recipient_id)=?2",
                    params![pair.0, pair.1],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(existing) = existing {
                return if existing == sender {
                    Ok(false)
                } else {
                    Err(Error::Conflict)
                };
            }
            check_friend_capacity(tx, sender)?;
            check_friend_capacity(tx, recipient)?;
            let full: bool = tx.query_row(
                "SELECT (SELECT count(*) FROM friend_requests WHERE sender_id=?1)>=?3
                     OR (SELECT count(*) FROM friend_requests WHERE recipient_id=?2)>=?3",
                params![sender, recipient, FRIEND_REQUEST_CAP],
                |row| row.get(0),
            )?;
            if full {
                return Err(Error::Exhausted);
            }
            Ok(tx.execute(
                "INSERT INTO friend_requests VALUES(?1,?2,?3)",
                params![sender, recipient, now],
            )? == 1)
        })
    }

    /// Only the recipient can accept a pending invitation from the named sender.
    pub fn accept_friend_request(&mut self, recipient: i64, sender: i64, now: i64) -> Result<bool> {
        let pair = distinct_players(sender, recipient)?;
        self.at(now, |tx| {
            active_player(tx, recipient, now)?;
            active_player(tx, sender, now)?;
            if blocked(tx, sender, recipient)? {
                return Err(Error::Conflict);
            }
            if tx.execute(
                "DELETE FROM friend_requests WHERE sender_id=?1 AND recipient_id=?2",
                params![sender, recipient],
            )? == 0
            {
                return Ok(false);
            }
            check_friend_capacity(tx, sender)?;
            check_friend_capacity(tx, recipient)?;
            tx.execute(
                "INSERT INTO friendships VALUES(?1,?2,?3)",
                params![pair.0, pair.1, now],
            )?;
            Ok(true)
        })
    }

    pub fn decline_friend_request(
        &mut self,
        recipient: i64,
        sender: i64,
        now: i64,
    ) -> Result<bool> {
        self.remove_friend_request(recipient, sender, recipient, now)
    }

    /// Respond to a pending request with an explicit recipient ownership check.
    /// A caller that is neither the request recipient nor the requester cannot
    /// consume or alter the request.
    pub fn respond_friend_request(
        &mut self,
        recipient: i64,
        sender: i64,
        accept: bool,
        now: i64,
    ) -> Result<bool> {
        distinct_players(sender, recipient)?;
        self.at(now, |tx| {
            active_player(tx, recipient, now)?;
            active_player(tx, sender, now)?;
            let pending_recipient: Option<i64> = tx
                .query_row(
                    "SELECT recipient_id FROM friend_requests
                     WHERE sender_id=?1 AND recipient_id=?2",
                    params![sender, recipient],
                    |row| row.get(0),
                )
                .optional()?;
            if pending_recipient.is_none() {
                let has_other_recipient: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM friend_requests
                     WHERE sender_id=?1 AND recipient_id<>?2)",
                    params![sender, recipient],
                    |row| row.get(0),
                )?;
                if has_other_recipient {
                    return Err(Error::Conflict);
                }
                return Ok(false);
            }
            if blocked(tx, sender, recipient)? {
                return Err(Error::Conflict);
            }
            if tx.execute(
                "DELETE FROM friend_requests WHERE sender_id=?1 AND recipient_id=?2",
                params![sender, recipient],
            )? == 0
            {
                return Ok(false);
            }
            if accept {
                check_friend_capacity(tx, sender)?;
                check_friend_capacity(tx, recipient)?;
                tx.execute(
                    "INSERT INTO friendships VALUES(?1,?2,?3)",
                    params![sender.min(recipient), sender.max(recipient), now],
                )?;
            }
            Ok(true)
        })
    }

    pub fn cancel_friend_request(&mut self, sender: i64, recipient: i64, now: i64) -> Result<bool> {
        self.remove_friend_request(sender, sender, recipient, now)
    }

    fn remove_friend_request(
        &mut self,
        actor: i64,
        sender: i64,
        recipient: i64,
        now: i64,
    ) -> Result<bool> {
        distinct_players(sender, recipient)?;
        self.at(now, |tx| {
            active_player(tx, actor, now)?;
            Ok(tx.execute(
                "DELETE FROM friend_requests WHERE sender_id=?1 AND recipient_id=?2",
                params![sender, recipient],
            )? == 1)
        })
    }

    pub fn remove_friend(&mut self, player: i64, friend: i64, now: i64) -> Result<bool> {
        let pair = distinct_players(player, friend)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            Ok(tx.execute(
                "DELETE FROM friendships WHERE player_low_id=?1 AND player_high_id=?2",
                params![pair.0, pair.1],
            )? == 1)
        })
    }

    /// A block removes a friendship and either direction of pending invitation.
    /// Removing the block does not restore those relationships.
    pub fn block_player(&mut self, blocker: i64, target: i64, now: i64) -> Result<bool> {
        let pair = distinct_players(blocker, target)?;
        self.at(now, |tx| {
            active_player(tx, blocker, now)?;
            let (exists, count): (bool, i64) = tx.query_row(
                "SELECT coalesce(max(blocked_id=?2),0), count(*) FROM player_blocks WHERE blocker_id=?1",
                params![blocker, target],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            if exists {
                return Ok(false);
            }
            if count >= BLOCK_CAP {
                return Err(Error::Exhausted);
            }
            tx.execute("INSERT INTO player_blocks VALUES(?1,?2,?3)", params![blocker, target, now])?;
            tx.execute(
                "DELETE FROM friendships WHERE player_low_id=?1 AND player_high_id=?2",
                params![pair.0, pair.1],
            )?;
            tx.execute(
                "DELETE FROM friend_requests WHERE
                 min(sender_id,recipient_id)=?1 AND max(sender_id,recipient_id)=?2",
                params![pair.0, pair.1],
            )?;
            Ok(true)
        })
    }

    pub fn unblock_player(&mut self, blocker: i64, target: i64, now: i64) -> Result<bool> {
        distinct_players(blocker, target)?;
        self.at(now, |tx| {
            active_player(tx, blocker, now)?;
            Ok(tx.execute(
                "DELETE FROM player_blocks WHERE blocker_id=?1 AND blocked_id=?2",
                params![blocker, target],
            )? == 1)
        })
    }

    pub fn list_friends(&mut self, player: i64, now: i64) -> Result<Vec<i64>> {
        self.social_ids(
            player,
            now,
            "SELECT player_high_id FROM friendships WHERE player_low_id=?1
             UNION ALL SELECT player_low_id FROM friendships WHERE player_high_id=?1
             ORDER BY 1",
        )
    }

    pub fn list_blocks(&mut self, player: i64, now: i64) -> Result<Vec<i64>> {
        self.social_ids(
            player,
            now,
            "SELECT blocked_id FROM player_blocks WHERE blocker_id=?1 ORDER BY blocked_id",
        )
    }

    fn social_ids(&mut self, player: i64, now: i64, sql: &str) -> Result<Vec<i64>> {
        positive_id(player)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            Ok(tx
                .prepare(sql)?
                .query_map([player], |row| row.get(0))?
                .collect::<std::result::Result<_, _>>()?)
        })
    }

    pub fn list_friend_requests(&mut self, player: i64, now: i64) -> Result<Vec<FriendRequest>> {
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            Ok(tx
                .prepare(
                    "SELECT sender_id,recipient_id,created_at FROM friend_requests
                 WHERE sender_id=?1 OR recipient_id=?1 ORDER BY created_at,sender_id,recipient_id",
                )?
                .query_map([player], |row| {
                    Ok(FriendRequest {
                        sender_id: row.get(0)?,
                        recipient_id: row.get(1)?,
                        created_at: row.get(2)?,
                    })
                })?
                .collect::<std::result::Result<_, _>>()?)
        })
    }

    /// Trusted moderator operation. A new grant never shortens another one.
    /// A mute expires exactly at its UTC deadline unless cleared by an operator.
    pub fn mute_social_player(
        &mut self,
        player: i64,
        duration: u32,
        reason: ChatMuteReason,
        now: i64,
    ) -> Result<i64> {
        positive_id(player)?;
        validate_mute_duration(duration)?;
        self.at(now, |tx| insert_mute(tx, player, duration, reason, now))
    }

    /// Read the active grant with the latest deadline. The deferred snapshot
    /// validates the actor and reads the grant without advancing the DB clock.
    pub fn social_mute_status(&self, player: i64, now: i64) -> Result<Option<SocialMute>> {
        positive_id(player)?;
        let tx = self.db.unchecked_transaction()?;
        active_player(&tx, player, now)?;
        let mute = tx
            .query_row(
                "SELECT expires_at,reason FROM social_mutes
                 WHERE player_id=?1 AND expires_at>?2 ORDER BY expires_at DESC,id DESC LIMIT 1",
                params![player, now],
                |row| {
                    Ok(SocialMute {
                        mute_until: row.get(0)?,
                        reason: row.get(1)?,
                    })
                },
            )
            .optional()?;
        tx.commit()?;
        Ok(mute)
    }

    /// Checks and consumes one send slot atomically. Only `Ok(Allowed)` permits
    /// sending. Pass a recipient for any addressed message; for a broadcast, call
    /// `can_receive_public_chat` for each recipient before delivery.
    pub fn check_chat_permission(
        &mut self,
        sender: i64,
        recipient: Option<i64>,
        message_bytes: usize,
        now: i64,
    ) -> Result<ChatPermission> {
        if let Some(recipient) = recipient {
            distinct_players(sender, recipient)?;
        }
        self.at(now, |tx| {
            active_player(tx, sender, now)?;
            let is_blocked = if let Some(recipient) = recipient {
                active_player(tx, recipient, now)?;
                blocked(tx, sender, recipient)?
            } else {
                false
            };
            let muted: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM social_mutes WHERE player_id=?1 AND expires_at>?2)",
                params![sender, now],
                |row| row.get(0),
            )?;
            let window = now - now.rem_euclid(CHAT_WINDOW_SECONDS);
            let accepted: i64 = tx.query_row(
                "SELECT coalesce((SELECT accepted FROM chat_rate_windows
                                  WHERE player_id=?1 AND window_start=?2),0)",
                params![sender, window],
                |row| row.get(0),
            )?;
            let permission = if is_blocked {
                ChatPermission::Blocked
            } else if muted {
                ChatPermission::Muted
            } else if !(1..=CHAT_MAX_BYTES).contains(&message_bytes) {
                ChatPermission::InvalidLength
            } else if accepted >= CHAT_WINDOW_CAP {
                ChatPermission::RateLimited
            } else {
                ChatPermission::Allowed
            };
            if let Some(reason) = permission.denial_code() {
                tx.execute(
                    "INSERT INTO chat_abuse_events(sender_id,recipient_id,reason,message_bytes,accepted_in_window,at_utc)
                     VALUES(?1,?2,?3,?4,?5,?6)",
                    params![sender, recipient, reason, i64::try_from(message_bytes).unwrap_or(i64::MAX), accepted, now],
                )?;
            } else {
                tx.execute(
                    "INSERT INTO chat_rate_windows VALUES(?1,?2,?3)
                     ON CONFLICT(player_id) DO UPDATE SET window_start=excluded.window_start,accepted=excluded.accepted",
                    params![sender, window, accepted + 1],
                )?;
            }
            Ok(permission)
        })
    }

    /// Delivery filter for an already authorized broadcast. It never reserves a
    /// rate slot. Only `Ok(true)` permits this recipient to receive the message.
    pub fn can_receive_public_chat(
        &mut self,
        sender: i64,
        recipient: i64,
        now: i64,
    ) -> Result<bool> {
        self.at(now, |tx| {
            active_player(tx, sender, now)?;
            active_player(tx, recipient, now)?;
            Ok(!blocked(tx, sender, recipient)?)
        })
    }

    pub fn create_guild(&mut self, leader: i64, name: &str, now: i64) -> Result<Guild> {
        let name = normalize_guild_name(name)?;
        self.at(now, |tx| insert_guild(tx, leader, name, now))
    }

    pub fn join_guild(&mut self, player: i64, guild_id: i64, now: i64) -> Result<bool> {
        self.at(now, |tx| insert_guild_member(tx, player, guild_id, now))
    }

    pub fn leave_guild(&mut self, player: i64, guild_id: i64, now: i64) -> Result<bool> {
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            delete_guild_member(tx, guild_id, player, guild_owner(tx, guild_id)?)
        })
    }

    /// Web self-service leave is deliberately fail-closed. A caller must be
    /// a current non-leader member; leaders use the explicit disband action.
    pub fn leave_guild_self_service(
        &mut self,
        player: i64,
        guild_id: i64,
        now: i64,
    ) -> Result<bool> {
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let owner = guild_owner(tx, guild_id)?.ok_or(Error::InvalidInput)?;
            if owner == player {
                return Err(Error::Conflict);
            }
            let member = guild_role(tx, guild_id, player)?.ok_or(Error::Conflict)?;
            if member == "leader" {
                return Err(Error::Conflict);
            }
            let changed = tx.execute(
                "DELETE FROM guild_members WHERE guild_id=?1 AND player_id=?2",
                params![guild_id, player],
            )?;
            if changed != 1 {
                return Err(Error::Conflict);
            }
            Ok(true)
        })
    }

    pub fn disband_guild(&mut self, leader: i64, guild_id: i64, now: i64) -> Result<bool> {
        self.at(now, |tx| {
            active_player(tx, leader, now)?;
            let Some(owner) = guild_owner(tx, guild_id)? else {
                return Ok(false);
            };
            if owner != leader {
                return Err(Error::Conflict);
            }
            Ok(tx.execute("DELETE FROM guilds WHERE id=?1", [guild_id])? == 1)
        })
    }

    pub fn set_guild_officer(
        &mut self,
        leader: i64,
        guild_id: i64,
        player: i64,
        officer: bool,
        now: i64,
    ) -> Result<bool> {
        distinct_players(leader, player)?;
        self.at(now, |tx| {
            require_guild_owner(tx, leader, guild_id, now)?;
            let role = guild_role(tx, guild_id, player)?.ok_or(Error::InvalidInput)?;
            let updated = if officer { "officer" } else { "member" };
            if role == updated {
                return Ok(false);
            }
            Ok(tx.execute(
                "UPDATE guild_members SET role=?3 WHERE guild_id=?1 AND player_id=?2",
                params![guild_id, player, updated],
            )? == 1)
        })
    }

    /// Apply a leader action to the actor's current guild. An expected guild
    /// binds the request to a roster that the caller previously displayed.
    pub fn manage_guild(
        &mut self,
        leader: i64,
        expected_guild: Option<i64>,
        action: GuildLeaderAction,
        now: i64,
    ) -> Result<()> {
        use GuildLeaderAction::*;
        let target = match action {
            AddMember(target) | RemoveMember(target) | TransferLeadership(target) => target,
        };
        distinct_players(leader, target)?;
        if let Some(id) = expected_guild {
            positive_id(id)?;
        }

        self.at(now, |tx| {
            active_player(tx, leader, now)?;
            // Schema 9 ties the sole leader membership to guilds.leader_player_id.
            let guild_id = tx
                .query_row(
                    "SELECT guild_id FROM guild_members WHERE player_id=?1 AND role='leader'",
                    [leader],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or(Error::Conflict)?;
            if expected_guild.is_some_and(|id| id != guild_id) {
                return Err(Error::Conflict);
            }

            match action {
                AddMember(_) => {
                    if blocked(tx, leader, target)? {
                        return Err(Error::Conflict);
                    }
                    match insert_guild_member(tx, target, guild_id, now) {
                        Ok(true) => Ok(()),
                        Ok(false) => Err(Error::Conflict),
                        Err(Error::InvalidCredentials) => Err(Error::InvalidInput),
                        Err(err) => Err(err),
                    }
                }
                RemoveMember(_) => {
                    if delete_guild_member(tx, guild_id, target, Some(leader))? {
                        Ok(())
                    } else {
                        Err(Error::Conflict)
                    }
                }
                TransferLeadership(_) => transfer_guild_leader(tx, guild_id, leader, target, now),
            }
        })
    }

    pub fn transfer_guild_leadership(
        &mut self,
        leader: i64,
        guild_id: i64,
        successor: i64,
        now: i64,
    ) -> Result<()> {
        distinct_players(leader, successor)?;
        self.at(now, |tx| {
            require_guild_owner(tx, leader, guild_id, now)?;
            transfer_guild_leader(tx, guild_id, leader, successor, now)
        })
    }

    pub fn list_guild_members(&mut self, guild_id: i64, now: i64) -> Result<Vec<GuildMember>> {
        self.at(now, |tx| guild_members(tx, guild_id))
    }

    pub fn get_guild(&mut self, guild_id: i64) -> Result<(Guild, Vec<GuildMember>)> {
        positive_id(guild_id)?;
        let tx = self.db.transaction()?;
        let guild = tx
            .query_row(
                "SELECT name,leader_player_id,created_at FROM guilds WHERE id=?1",
                [guild_id],
                |r| {
                    Ok(Guild {
                        id: guild_id,
                        name: r.get(0)?,
                        leader_player_id: r.get(1)?,
                        created_at: r.get(2)?,
                    })
                },
            )
            .optional()?
            .ok_or(Error::InvalidInput)?;
        let members = guild_members(&tx, guild_id)?;
        tx.commit()?;
        Ok((guild, members))
    }

    /// Returns the guild containing the player, including its current roster.
    /// A player without membership is represented by `None`.
    pub fn guild_for_player(
        &mut self,
        player: i64,
        now: i64,
    ) -> Result<Option<(Guild, Vec<GuildMember>)>> {
        positive_id(player)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let Some(guild_id) = tx
                .query_row(
                    "SELECT guild_id FROM guild_members WHERE player_id=?1",
                    [player],
                    |row| row.get(0),
                )
                .optional()?
            else {
                return Ok(None);
            };
            let guild = tx
                .query_row(
                    "SELECT name,leader_player_id,created_at FROM guilds WHERE id=?1",
                    [guild_id],
                    |row| {
                        Ok(Guild {
                            id: guild_id,
                            name: row.get(0)?,
                            leader_player_id: row.get(1)?,
                            created_at: row.get(2)?,
                        })
                    },
                )
                .optional()?
                .ok_or(Error::Storage)?;
            Ok(Some((guild, guild_members(tx, guild_id)?)))
        })
    }

    pub fn get_player_guild(
        &mut self,
        player: i64,
        now: i64,
    ) -> Result<Option<(Guild, Vec<GuildMember>)>> {
        self.guild_for_player(player, now)
    }

    pub fn list_chat_abuse(
        &self,
        sender_id: Option<i64>,
        before_id: Option<i64>,
        limit: u8,
    ) -> Result<Vec<ChatAbuseEvent>> {
        if !(1..=100).contains(&limit) {
            return Err(Error::InvalidInput);
        }
        if let Some(id) = before_id {
            positive_id(id)?;
        }
        // Keep a separate sender predicate so SQLite can use the sender history index.
        let predicate = if let Some(sender) = sender_id {
            positive_id(sender)?;
            "sender_id=?1 AND id<=?2"
        } else {
            "id<=?2"
        };
        let last_id = before_id.map_or(i64::MAX, |id| id - 1);
        let mut query = self.db.prepare(&format!(
            "SELECT id,sender_id,recipient_id,reason,message_bytes,accepted_in_window,at_utc
             FROM chat_abuse_events WHERE {predicate} ORDER BY id DESC LIMIT ?3"
        ))?;
        Ok(query
            .query_map(params![sender_id, last_id, limit], |r| {
                Ok(ChatAbuseEvent {
                    id: r.get(0)?,
                    sender_id: r.get(1)?,
                    recipient_id: r.get(2)?,
                    reason: r.get(3)?,
                    message_bytes: r.get(4)?,
                    accepted_in_window: r.get(5)?,
                    at_utc: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<_, _>>()?)
    }

    pub fn admin_set_social_mute(
        &mut self,
        admin: &Admin<'_>,
        player: i64,
        duration: u32,
        reason: ChatMuteReason,
    ) -> Result<i64> {
        validate_mute_duration(duration)?;
        self.social_admin_write(
            admin,
            "social_mute_set",
            ("player", player),
            Some(player),
            |tx, now| insert_mute(tx, player, duration, reason, now),
        )
    }

    pub fn admin_clear_social_mute(&mut self, admin: &Admin<'_>, player: i64) -> Result<usize> {
        self.social_admin_write(
            admin,
            "social_mute_clear",
            ("player", player),
            Some(player),
            |tx, now| {
                Ok(tx.execute(
                    "DELETE FROM social_mutes WHERE player_id=?1 AND expires_at>?2",
                    params![player, now],
                )?)
            },
        )
    }

    pub fn admin_create_guild(
        &mut self,
        admin: &Admin<'_>,
        leader: i64,
        name: &str,
    ) -> Result<Guild> {
        let name = normalize_guild_name(name)?;
        self.social_admin_write(
            admin,
            "social_guild_create",
            ("player", leader),
            Some(leader),
            |tx, now| insert_guild(tx, leader, name, now),
        )
    }

    pub fn admin_add_guild_member(
        &mut self,
        admin: &Admin<'_>,
        guild_id: i64,
        player: i64,
    ) -> Result<bool> {
        self.social_admin_write(
            admin,
            "social_guild_member_add",
            ("guild", guild_id),
            Some(player),
            |tx, now| insert_guild_member(tx, player, guild_id, now),
        )
    }

    pub fn admin_remove_guild_member(
        &mut self,
        admin: &Admin<'_>,
        guild_id: i64,
        player: i64,
    ) -> Result<bool> {
        self.social_admin_write(
            admin,
            "social_guild_member_remove",
            ("guild", guild_id),
            Some(player),
            |tx, _| {
                let owner = guild_owner(tx, guild_id)?.ok_or(Error::InvalidInput)?;
                delete_guild_member(tx, guild_id, player, Some(owner))
            },
        )
    }

    pub fn admin_disband_guild(&mut self, admin: &Admin<'_>, guild_id: i64) -> Result<()> {
        self.social_admin_write(
            admin,
            "social_guild_disband",
            ("guild", guild_id),
            None,
            |tx, _| {
                if tx.execute("DELETE FROM guilds WHERE id=?1", [guild_id])? != 1 {
                    return Err(Error::InvalidInput);
                }
                Ok(())
            },
        )
    }

    fn social_admin_write<T>(
        &mut self,
        admin: &Admin<'_>,
        op: &str,
        (kind, id): (&str, i64),
        player: Option<i64>,
        apply: impl FnOnce(&Transaction<'_>, i64) -> Result<T>,
    ) -> Result<T> {
        admin.validate()?;
        positive_id(id)?;
        if let Some(player) = player {
            positive_id(player)?;
        }
        let request = hex(&self.random::<32>()?);
        self.at_admin(None, |tx, now| {
            let account = player.map(|player| Self::player_exists(tx, player)).transpose()?;
            let result = apply(tx, now)?;
            tx.execute(
                "INSERT INTO admin_audit(request_id,actor,operation,account_id,reason,at_utc,details,target_kind,target_id)
                 VALUES(?1,?2,?3,?4,?5,?6,'{}',?7,?8)",
                params![request, admin.actor, op, account, admin.reason, now, kind, id.to_string()],
            )?;
            Ok(result)
        })
    }

    /// Local ranking of active registered players, including default profiles.
    /// Ordering is stable for unchanged data; separate pages share no snapshot.
    pub fn ranking(&self, offset: u32, limit: u32) -> Result<Vec<RankingEntry>> {
        if limit == 0 || limit > RANKING_PAGE_MAX || offset > RANKING_OFFSET_MAX {
            return Err(Error::InvalidInput);
        }
        let mut stmt = self.db.prepare(
            "SELECT p.id,p.display_name,coalesce(pp.level,1) AS level,coalesce(pp.exp,0) AS exp,
                    (SELECT count(*) FROM match_players mp JOIN matches m ON m.id=mp.match_id
                     WHERE mp.player_id=p.id AND mp.outcome='win' AND m.state='complete') AS wins
             FROM players p LEFT JOIN player_profiles pp ON pp.player_id=p.id
             JOIN accounts a ON a.id=p.account_id
             WHERE a.disabled=0 AND a.login NOT GLOB '~deleted_*'
             AND NOT EXISTS(SELECT 1 FROM guest_accounts g WHERE g.account_id=a.id)
             ORDER BY level DESC,exp DESC,wins DESC,p.id ASC LIMIT ?1 OFFSET ?2",
        )?;
        Ok(stmt
            .query_map(params![limit, offset], |r| {
                Ok(RankingEntry {
                    player_id: r.get(0)?,
                    display_name: r.get(1)?,
                    level: r.get(2)?,
                    exp: r.get(3)?,
                    wins: r.get(4)?,
                })
            })?
            .collect::<std::result::Result<_, _>>()?)
    }
}

fn positive_id(id: i64) -> Result<()> {
    if id <= 0 {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn validate_mute_duration(duration: u32) -> Result<()> {
    if !(1..=SOCIAL_MUTE_MAX_SECONDS).contains(&duration) {
        return Err(Error::InvalidInput);
    }
    Ok(())
}

fn insert_mute(
    db: &Connection,
    player: i64,
    duration: u32,
    reason: ChatMuteReason,
    now: i64,
) -> Result<i64> {
    let expires = now
        .checked_add(i64::from(duration))
        .ok_or(Error::Exhausted)?;
    db.execute(
        "INSERT INTO social_mutes(player_id,reason,created_at,expires_at) VALUES(?1,?2,?3,?4)",
        params![player, reason.code(), now, expires],
    )?;
    Ok(expires)
}

fn insert_guild(db: &Connection, leader: i64, name: String, now: i64) -> Result<Guild> {
    active_player(db, leader, now)?;
    let already_member: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM guild_members WHERE player_id=?1)",
        [leader],
        |row| row.get(0),
    )?;
    if already_member {
        return Err(Error::Conflict);
    }
    db.execute(
        "INSERT INTO guilds(name,name_key,leader_player_id,created_at) VALUES(?1,?2,?3,?4)",
        params![name, name.to_ascii_lowercase(), leader, now],
    )?;
    let id = db.last_insert_rowid();
    db.execute(
        "INSERT INTO guild_members(guild_id,player_id,role,joined_at) VALUES(?1,?2,'leader',?3)",
        params![id, leader, now],
    )?;
    db.execute(
        "DELETE FROM guild_applications WHERE player_id=?1",
        [leader],
    )?;
    Ok(Guild {
        id,
        name,
        leader_player_id: leader,
        created_at: now,
    })
}

fn insert_guild_member(db: &Connection, player: i64, guild_id: i64, now: i64) -> Result<bool> {
    active_player(db, player, now)?;
    let current: Option<i64> = db
        .query_row(
            "SELECT guild_id FROM guild_members WHERE player_id=?1",
            [player],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(current) = current {
        return if current == guild_id {
            Ok(false)
        } else {
            Err(Error::Conflict)
        };
    }
    guild_owner(db, guild_id)?.ok_or(Error::InvalidInput)?;
    let members: i64 = db.query_row(
        "SELECT count(*) FROM guild_members WHERE guild_id=?1",
        [guild_id],
        |r| r.get(0),
    )?;
    if members >= GUILD_MEMBER_CAP {
        return Err(Error::Exhausted);
    }
    let inserted = db.execute(
        "INSERT INTO guild_members(guild_id,player_id,role,joined_at) VALUES(?1,?2,'member',?3)",
        params![guild_id, player, now],
    )? == 1;
    if inserted {
        db.execute(
            "DELETE FROM guild_applications WHERE player_id=?1",
            [player],
        )?;
    }
    Ok(inserted)
}

fn delete_guild_member(
    db: &Connection,
    guild_id: i64,
    player: i64,
    owner: Option<i64>,
) -> Result<bool> {
    if owner == Some(player) {
        return Err(Error::Conflict);
    }
    Ok(db.execute(
        "DELETE FROM guild_members WHERE guild_id=?1 AND player_id=?2",
        params![guild_id, player],
    )? == 1)
}

fn guild_members(db: &Connection, guild_id: i64) -> Result<Vec<GuildMember>> {
    Ok(db
        .prepare(
            "SELECT player_id,role,joined_at FROM guild_members WHERE guild_id=?1
         ORDER BY CASE role WHEN 'leader' THEN 0 WHEN 'officer' THEN 1 ELSE 2 END,player_id",
        )?
        .query_map([guild_id], |r| {
            Ok(GuildMember {
                player_id: r.get(0)?,
                role: parse_role(&r.get::<_, String>(1)?)?,
                joined_at: r.get(2)?,
            })
        })?
        .collect::<std::result::Result<_, _>>()?)
}

fn normalize_guild_name(value: &str) -> Result<String> {
    if value.len() > 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b' ')
    {
        return Err(Error::InvalidInput);
    }
    let normalized = value.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
    if !(3..=24).contains(&normalized.len()) {
        return Err(Error::InvalidInput);
    }
    Ok(normalized)
}

fn guild_owner(db: &Connection, guild_id: i64) -> Result<Option<i64>> {
    Ok(db
        .query_row(
            "SELECT leader_player_id FROM guilds WHERE id=?1",
            [guild_id],
            |r| r.get(0),
        )
        .optional()?)
}

fn require_guild_owner(db: &Connection, player: i64, guild_id: i64, now: i64) -> Result<()> {
    active_player(db, player, now)?;
    if guild_owner(db, guild_id)? != Some(player) {
        return Err(Error::Conflict);
    }
    Ok(())
}

fn transfer_guild_leader(
    tx: &Transaction<'_>,
    guild_id: i64,
    leader: i64,
    successor: i64,
    now: i64,
) -> Result<()> {
    active_player(tx, successor, now)?;
    guild_role(tx, guild_id, successor)?.ok_or(Error::InvalidInput)?;
    // Demote first for the unique index; the deferred FK checks the final leader.
    tx.execute(
        "UPDATE guild_members SET role='member' WHERE guild_id=?1 AND player_id=?2",
        params![guild_id, leader],
    )?;
    tx.execute(
        "UPDATE guild_members SET role='leader' WHERE guild_id=?1 AND player_id=?2",
        params![guild_id, successor],
    )?;
    tx.execute(
        "UPDATE guilds SET leader_player_id=?1 WHERE id=?2",
        params![successor, guild_id],
    )?;
    Ok(())
}

fn guild_role(db: &Connection, guild_id: i64, player: i64) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT role FROM guild_members WHERE guild_id=?1 AND player_id=?2",
            params![guild_id, player],
            |r| r.get(0),
        )
        .optional()?)
}

fn parse_role(role: &str) -> rusqlite::Result<GuildRole> {
    match role {
        "leader" => Ok(GuildRole::Leader),
        "officer" => Ok(GuildRole::Officer),
        "member" => Ok(GuildRole::Member),
        _ => Err(rusqlite::Error::InvalidQuery),
    }
}

/// Schema 9/11 projection for the in-game guild tabs. No wire defaults live here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialGuildMemberDetail {
    pub member: GuildMember,
    pub display_name: String,
    pub level: u32,
    pub wire_role: u8,
    pub join_date_text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialGuildView {
    pub guild: Guild,
    pub master_name: String,
    pub creation_date_text: String,
    pub is_public: bool,
    pub join_password: String,
    pub min_level: u32,
    pub introduction: String,
    pub guild_mark: u32,
    pub members: Vec<(GuildMember, String)>,
    pub member_details: Vec<SocialGuildMemberDetail>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialGuildDirectoryEntry {
    pub guild_id: i64,
    pub name: String,
    pub master_name: String,
    pub is_public: bool,
    pub member_count: u16,
    pub guild_mark: u32,
    pub min_level: u32,
    pub creation_date_text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialGuildApplicant {
    pub player_id: i64,
    pub display_name: String,
    pub level: u32,
    pub apply_date_text: String,
    pub intro: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialGuildPost {
    pub id: u32,
    pub author_name: String,
    pub created_date_text: String,
    pub title: String,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocialGuildApplyOutcome {
    Pending { guild_name: String, guild_mark: u32 },
    AlreadyInGuild,
    AlreadyApplied,
    Overflow { guild_name: String, guild_mark: u32 },
    LevelLimit { guild_name: String, guild_mark: u32 },
    NotFound,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocialGuildMarkOutcome {
    Updated {
        guild_mark: u32,
        consumed_sys_id: Option<u32>,
    },
    NotMember,
    NotMaster,
    NoTicket,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocialGuildRenameOutcome {
    NotMaster,
    NoTicket,
    Confirm,
    DuplicateOrInvalid(u32),
    Renamed {
        new_name: String,
        consumed_sys_id: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialCoupleView {
    pub proposer_id: i64,
    pub partner_id: i64,
    pub partner_name: String,
    pub ring_sys_id: u32,
    pub ring_type: u8,
    pub ring_name: String,
    pub propose_msg: String,
    pub own_memo: String,
    pub partner_memo: String,
    pub created_at: i64,
    pub couple_days: u32,
    pub anniversary_ymd: u32,
}

impl Store {
    pub fn social_player(&mut self, player: i64, now: i64) -> Result<Player> {
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            tx.query_row(
                "SELECT account_id,id,wire_id,display_name,profile_version FROM players WHERE id=?1",
                [player],
                |r| Ok(Player {
                    account_id: r.get(0)?,
                    player_id: r.get(1)?,
                    wire_id: r.get(2)?,
                    display_name: r.get(3)?,
                    profile_version: r.get(4)?,
                }),
            ).map_err(Into::into)
        })
    }

    pub fn social_guild_name_available(
        &mut self,
        player: i64,
        name: &str,
        now: i64,
    ) -> Result<bool> {
        let name = normalize_guild_name(name)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            Ok(!tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM guilds WHERE name_key=lower(?1))",
                [name],
                |r| r.get::<_, bool>(0),
            )?)
        })
    }

    /// Overview uses the actor's current membership. A keyed detail lookup
    /// can also show another guild, for example from a pending invitation.
    pub fn social_guild_view(
        &mut self,
        player: i64,
        guild_id: Option<i64>,
        now: i64,
    ) -> Result<Option<SocialGuildView>> {
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let Some(id) = guild_id.or(current_guild(tx, player)?) else {
                return Ok(None);
            };
            let Some((
                guild,
                master_name,
                creation_date_text,
                is_public,
                join_password,
                min_level,
                introduction,
                guild_mark,
            )) = tx
                .query_row(
                    "SELECT g.name,g.leader_player_id,g.created_at,p.display_name,
                        coalesce(strftime('%Y-%m-%d',g.created_at,'unixepoch'),''),
                        g.is_public,g.join_password,g.min_level,g.introduction,g.guild_mark
                 FROM guilds g JOIN players p ON p.id=g.leader_player_id WHERE g.id=?1",
                    [id],
                    |r| {
                        Ok((
                            Guild {
                                id,
                                name: r.get(0)?,
                                leader_player_id: r.get(1)?,
                                created_at: r.get(2)?,
                            },
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(4)?,
                            r.get::<_, i64>(5)? != 0,
                            r.get::<_, String>(6)?,
                            u32::try_from(r.get::<_, i64>(7)?.max(0)).unwrap_or(1),
                            r.get::<_, String>(8)?,
                            u32::try_from(r.get::<_, i64>(9)?.max(0)).unwrap_or(0),
                        ))
                    },
                )
                .optional()?
            else {
                return Ok(None);
            };
            let mut detail_stmt = tx.prepare(
                "SELECT gm.player_id,gm.role,gm.joined_at,gm.sub_role,p.display_name,
                        coalesce((SELECT level FROM player_profiles WHERE player_id=gm.player_id),1),
                        coalesce(strftime('%Y-%m-%d',gm.joined_at,'unixepoch'),'')
                 FROM guild_members gm JOIN players p ON p.id=gm.player_id
                 WHERE gm.guild_id=?1
                 ORDER BY CASE gm.role WHEN 'leader' THEN 0 WHEN 'officer' THEN 1 ELSE 2 END,gm.player_id",
            )?;
            let member_details: Vec<SocialGuildMemberDetail> = detail_stmt
                .query_map([id], |r| {
                    let role = parse_role(&r.get::<_, String>(1)?)?;
                    let sub_role: i64 = r.get(3)?;
                    let wire_role = match role {
                        GuildRole::Leader => 3,
                        GuildRole::Officer => {
                            if sub_role == 1 {
                                1
                            } else {
                                2
                            }
                        }
                        GuildRole::Member => 0,
                    };
                    Ok(SocialGuildMemberDetail {
                        member: GuildMember {
                            player_id: r.get(0)?,
                            role,
                            joined_at: r.get(2)?,
                        },
                        display_name: r.get(4)?,
                        level: u32::try_from(r.get::<_, i64>(5)?.clamp(1, 9999)).unwrap_or(1),
                        wire_role,
                        join_date_text: r.get(6)?,
                    })
                })?
                .collect::<std::result::Result<_, _>>()?;
            let members = member_details
                .iter()
                .map(|d| (d.member, d.display_name.clone()))
                .collect();
            Ok(Some(SocialGuildView {
                guild,
                master_name,
                creation_date_text,
                is_public,
                join_password,
                min_level,
                introduction,
                guild_mark,
                members,
                member_details,
            }))
        })
    }

    pub fn social_guild_join_eligible(
        &mut self,
        player: i64,
        guild_id: i64,
        minimum_level: u16,
        now: i64,
    ) -> Result<()> {
        self.at(now, |tx| {
            guild_join_eligible(tx, player, guild_id, minimum_level, now)
        })
    }

    pub fn social_guild_invite(
        &mut self,
        inviter: i64,
        target: i64,
        guild_id: i64,
        minimum_level: u16,
        now: i64,
    ) -> Result<()> {
        self.at(now, |tx| {
            guild_invite_eligible(tx, inviter, target, guild_id, minimum_level, now)
        })
    }

    /// Revalidate role, blocks, eligibility and membership in the same
    /// transaction that consumes the invitation at the service layer.
    pub fn social_guild_accept_invite(
        &mut self,
        inviter: i64,
        target: i64,
        guild_id: i64,
        minimum_level: u16,
        now: i64,
    ) -> Result<()> {
        self.at(now, |tx| {
            guild_invite_eligible(tx, inviter, target, guild_id, minimum_level, now)?;
            if !insert_guild_member(tx, target, guild_id, now)? {
                return Err(Error::Conflict);
            }
            Ok(())
        })
    }
}

fn current_guild(db: &Connection, player: i64) -> Result<Option<i64>> {
    Ok(db
        .query_row(
            "SELECT guild_id FROM guild_members WHERE player_id=?1",
            [player],
            |r| r.get(0),
        )
        .optional()?)
}

fn guild_join_eligible(
    db: &Connection,
    player: i64,
    guild_id: i64,
    minimum_level: u16,
    now: i64,
) -> Result<()> {
    active_player(db, player, now)?;
    guild_owner(db, guild_id)?.ok_or(Error::InvalidInput)?;
    if current_guild(db, player)?.is_some() {
        return Err(Error::Conflict);
    }
    let (level, members): (i64, i64) = db.query_row(
        "SELECT coalesce((SELECT level FROM player_profiles WHERE player_id=?1),1),
                (SELECT count(*) FROM guild_members WHERE guild_id=?2)",
        params![player, guild_id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    if members >= GUILD_MEMBER_CAP {
        return Err(Error::Exhausted);
    }
    if level < i64::from(minimum_level) {
        return Err(Error::Conflict);
    }
    Ok(())
}

fn guild_invite_eligible(
    db: &Connection,
    inviter: i64,
    target: i64,
    guild_id: i64,
    minimum_level: u16,
    now: i64,
) -> Result<()> {
    distinct_players(inviter, target)?;
    active_player(db, inviter, now)?;
    guild_join_eligible(db, target, guild_id, minimum_level, now)?;
    if !matches!(
        guild_role(db, guild_id, inviter)?.as_deref(),
        Some("leader" | "officer")
    ) || blocked(db, inviter, target)?
    {
        return Err(Error::Conflict);
    }
    Ok(())
}

impl Store {
    /// Resolve a wire display name to an active account. Ambiguous names
    /// are deliberately rejected rather than choosing a recipient by ID.
    pub fn social_player_named(&mut self, name: &str, now: i64) -> Result<Option<Player>> {
        display_name(name)?;
        self.at(now, |tx| {
            let mut query = tx.prepare(
                "SELECT p.account_id,p.id,p.wire_id,p.display_name,p.profile_version
                 FROM players p JOIN accounts a ON a.id=p.account_id
                 WHERE p.display_name=?1 COLLATE NOCASE AND a.disabled=0
                 AND a.login NOT GLOB '~deleted_*'
                 AND NOT EXISTS(SELECT 1 FROM guest_accounts g WHERE g.account_id=a.id AND g.expires_at<=?2)
                 LIMIT 2",
            )?;
            let mut rows = query.query(params![name, now])?;
            let Some(row) = rows.next()? else { return Ok(None); };
            let player = Player {
                account_id: row.get(0)?, player_id: row.get(1)?, wire_id: row.get(2)?,
                display_name: row.get(3)?, profile_version: row.get(4)?,
            };
            if rows.next()?.is_some() {
                return Err(Error::Conflict);
            }
            Ok(Some(player))
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn social_create_guild_with_settings(
        &mut self,
        leader: i64,
        name: &str,
        is_public: bool,
        password: &str,
        min_level: u16,
        introduction: &str,
        now: i64,
    ) -> Result<Guild> {
        let name = normalize_guild_name(name)?;
        if password.len() > 128
            || introduction.len() > 600
            || min_level > 999
            || password.chars().any(char::is_control)
            || introduction
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\r')
        {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            let guild = insert_guild(tx, leader, name, now)?;
            tx.execute(
                "UPDATE guilds SET is_public=?2,join_password=?3,min_level=?4,introduction=?5 WHERE id=?1",
                params![
                    guild.id,
                    i64::from(is_public),
                    password,
                    i64::from(min_level),
                    introduction,
                ],
            )?;
            Ok(guild)
        })
    }

    pub fn social_guild_browse(
        &mut self,
        player: i64,
        offset: u32,
        filter_public: bool,
        limit: u32,
        now: i64,
    ) -> Result<(Vec<SocialGuildDirectoryEntry>, u32)> {
        let limit = limit.clamp(1, 20);
        if offset > RANKING_OFFSET_MAX {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let total: i64 = if filter_public {
                tx.query_row("SELECT count(*) FROM guilds WHERE is_public=1", [], |r| {
                    r.get(0)
                })?
            } else {
                tx.query_row("SELECT count(*) FROM guilds", [], |r| r.get(0))?
            };
            let predicate = if filter_public {
                "WHERE g.is_public=1"
            } else {
                ""
            };
            let sql = format!(
                "SELECT g.id,g.name,p.display_name,g.is_public,
                        (SELECT count(*) FROM guild_members gm WHERE gm.guild_id=g.id),
                        g.guild_mark,g.min_level,
                        coalesce(strftime('%Y-%m-%d',g.created_at,'unixepoch'),'')
                 FROM guilds g JOIN players p ON p.id=g.leader_player_id
                 {predicate}
                 ORDER BY g.id DESC LIMIT ?1 OFFSET ?2"
            );
            let mut stmt = tx.prepare(&sql)?;
            let rows = stmt
                .query_map(params![limit, offset], |r| {
                    Ok(SocialGuildDirectoryEntry {
                        guild_id: r.get(0)?,
                        name: r.get(1)?,
                        master_name: r.get(2)?,
                        is_public: r.get::<_, i64>(3)? != 0,
                        member_count: u16::try_from(
                            r.get::<_, i64>(4)?.clamp(0, i64::from(u16::MAX)),
                        )
                        .unwrap_or(0),
                        guild_mark: u32::try_from(r.get::<_, i64>(5)?.max(0)).unwrap_or(0),
                        min_level: u32::try_from(r.get::<_, i64>(6)?.max(0)).unwrap_or(1),
                        creation_date_text: r.get(7)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok((rows, u32::try_from(total.max(0)).unwrap_or(u32::MAX)))
        })
    }

    pub fn social_guild_keyword_search(
        &mut self,
        player: i64,
        keyword: &str,
        offset: u32,
        limit: u32,
        now: i64,
    ) -> Result<Vec<SocialGuildDirectoryEntry>> {
        let trimmed = keyword.trim();
        if trimmed.is_empty()
            || trimmed.len() > 64
            || trimmed.chars().any(char::is_control)
            || offset > RANKING_OFFSET_MAX
        {
            return Err(Error::InvalidInput);
        }
        let limit = limit.clamp(1, 20);
        let needle = trimmed.to_ascii_lowercase();
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let mut stmt = tx.prepare(
                "SELECT g.id,g.name,p.display_name,g.is_public,
                        (SELECT count(*) FROM guild_members gm WHERE gm.guild_id=g.id),
                        g.guild_mark,g.min_level,
                        coalesce(strftime('%Y-%m-%d',g.created_at,'unixepoch'),'')
                 FROM guilds g JOIN players p ON p.id=g.leader_player_id
                 WHERE instr(g.name_key,?1)>0 OR instr(lower(p.display_name),?1)>0
                 ORDER BY g.id DESC LIMIT ?2 OFFSET ?3",
            )?;
            Ok(stmt
                .query_map(params![needle, limit, offset], |r| {
                    Ok(SocialGuildDirectoryEntry {
                        guild_id: r.get(0)?,
                        name: r.get(1)?,
                        master_name: r.get(2)?,
                        is_public: r.get::<_, i64>(3)? != 0,
                        member_count: u16::try_from(
                            r.get::<_, i64>(4)?.clamp(0, i64::from(u16::MAX)),
                        )
                        .unwrap_or(0),
                        guild_mark: u32::try_from(r.get::<_, i64>(5)?.max(0)).unwrap_or(0),
                        min_level: u32::try_from(r.get::<_, i64>(6)?.max(0)).unwrap_or(1),
                        creation_date_text: r.get(7)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn social_guild_set_settings(
        &mut self,
        actor: i64,
        guild_id: i64,
        is_public: bool,
        password: &str,
        min_level: u32,
        introduction: &str,
        now: i64,
    ) -> Result<()> {
        positive_id(guild_id)?;
        if password.len() > 128
            || introduction.len() > 600
            || min_level > 999
            || password.chars().any(char::is_control)
            || introduction
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\r')
        {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            require_guild_owner(tx, actor, guild_id, now)?;
            tx.execute(
                "UPDATE guilds SET is_public=?2,join_password=?3,min_level=?4,introduction=?5 WHERE id=?1",
                params![
                    guild_id,
                    i64::from(is_public),
                    password,
                    i64::from(min_level),
                    introduction,
                ],
            )?;
            Ok(())
        })
    }

    pub fn social_guild_apply(
        &mut self,
        player: i64,
        guild_id: i64,
        now: i64,
    ) -> Result<SocialGuildApplyOutcome> {
        positive_id(guild_id)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let Some((guild_name, min_level, guild_mark)): Option<(String, i64, i64)> = tx
                .query_row(
                    "SELECT name,min_level,guild_mark FROM guilds WHERE id=?1",
                    [guild_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?
            else {
                return Ok(SocialGuildApplyOutcome::NotFound);
            };
            let guild_mark = u32::try_from(guild_mark.max(0)).unwrap_or(0);
            if current_guild(tx, player)?.is_some() {
                return Ok(SocialGuildApplyOutcome::AlreadyInGuild);
            }
            let existing_app: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM guild_applications WHERE player_id=?1)",
                [player],
                |r| r.get(0),
            )?;
            if existing_app {
                return Ok(SocialGuildApplyOutcome::AlreadyApplied);
            }
            let (level, members): (i64, i64) = tx.query_row(
                "SELECT coalesce((SELECT level FROM player_profiles WHERE player_id=?1),1),
                        (SELECT count(*) FROM guild_members WHERE guild_id=?2)",
                params![player, guild_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            if members >= GUILD_MEMBER_CAP {
                return Ok(SocialGuildApplyOutcome::Overflow {
                    guild_name,
                    guild_mark,
                });
            }
            if level < min_level {
                return Ok(SocialGuildApplyOutcome::LevelLimit {
                    guild_name,
                    guild_mark,
                });
            }
            let app_count: i64 = tx.query_row(
                "SELECT count(*) FROM guild_applications WHERE guild_id=?1",
                [guild_id],
                |r| r.get(0),
            )?;
            if app_count >= GUILD_MEMBER_CAP {
                return Ok(SocialGuildApplyOutcome::Overflow {
                    guild_name,
                    guild_mark,
                });
            }
            tx.execute(
                "INSERT INTO guild_applications(guild_id,player_id,intro,created_at) VALUES(?1,?2,'',?3)",
                params![guild_id, player, now],
            )?;
            Ok(SocialGuildApplyOutcome::Pending {
                guild_name,
                guild_mark,
            })
        })
    }

    pub fn social_guild_pending_application(
        &mut self,
        player: i64,
        now: i64,
    ) -> Result<Option<i64>> {
        positive_id(player)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            Ok(tx
                .query_row(
                    "SELECT guild_id FROM guild_applications WHERE player_id=?1",
                    [player],
                    |r| r.get(0),
                )
                .optional()?)
        })
    }

    pub fn social_guild_cancel_application(&mut self, player: i64, now: i64) -> Result<bool> {
        positive_id(player)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            Ok(tx.execute(
                "DELETE FROM guild_applications WHERE player_id=?1",
                [player],
            )? == 1)
        })
    }

    pub fn social_guild_list_applicants(
        &mut self,
        actor: i64,
        guild_id: i64,
        offset: u32,
        limit: u32,
        now: i64,
    ) -> Result<Vec<SocialGuildApplicant>> {
        positive_id(guild_id)?;
        if offset > RANKING_OFFSET_MAX {
            return Err(Error::InvalidInput);
        }
        let limit = limit.clamp(1, 50);
        self.at(now, |tx| {
            active_player(tx, actor, now)?;
            if guild_role(tx, guild_id, actor)?.is_none() {
                return Err(Error::Conflict);
            }
            let mut stmt = tx.prepare(
                "SELECT ga.player_id,p.display_name,
                        coalesce((SELECT level FROM player_profiles WHERE player_id=ga.player_id),1),
                        coalesce(strftime('%Y-%m-%d',ga.created_at,'unixepoch'),''),
                        ga.intro
                 FROM guild_applications ga JOIN players p ON p.id=ga.player_id
                 WHERE ga.guild_id=?1
                 ORDER BY ga.created_at ASC,ga.player_id ASC LIMIT ?2 OFFSET ?3",
            )?;
            Ok(stmt
                .query_map(params![guild_id, limit, offset], |r| {
                    Ok(SocialGuildApplicant {
                        player_id: r.get(0)?,
                        display_name: r.get(1)?,
                        level: u32::try_from(r.get::<_, i64>(2)?.clamp(1, 9999)).unwrap_or(1),
                        apply_date_text: r.get(3)?,
                        intro: r.get(4)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?)
        })
    }

    pub fn social_guild_approve_applicants(
        &mut self,
        actor: i64,
        guild_id: i64,
        names: &[String],
        now: i64,
    ) -> Result<Vec<Player>> {
        positive_id(guild_id)?;
        if names.is_empty() || names.len() > 50 {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            active_player(tx, actor, now)?;
            if !matches!(
                guild_role(tx, guild_id, actor)?.as_deref(),
                Some("leader" | "officer")
            ) {
                return Err(Error::Conflict);
            }
            let mut approved = Vec::new();
            for name in names {
                display_name(name)?;
                let Some(applicant): Option<Player> = tx
                    .query_row(
                        "SELECT p.account_id,p.id,p.wire_id,p.display_name,p.profile_version
                         FROM guild_applications ga
                         JOIN players p ON p.id=ga.player_id
                         WHERE ga.guild_id=?1 AND p.display_name=?2 COLLATE NOCASE",
                        params![guild_id, name],
                        |r| {
                            Ok(Player {
                                account_id: r.get(0)?,
                                player_id: r.get(1)?,
                                wire_id: r.get(2)?,
                                display_name: r.get(3)?,
                                profile_version: r.get(4)?,
                            })
                        },
                    )
                    .optional()?
                else {
                    continue;
                };
                if !blocked(tx, actor, applicant.player_id)?
                    && insert_guild_member(tx, applicant.player_id, guild_id, now)?
                {
                    approved.push(applicant);
                } else {
                    tx.execute(
                        "DELETE FROM guild_applications WHERE guild_id=?1 AND player_id=?2",
                        params![guild_id, applicant.player_id],
                    )?;
                }
            }
            Ok(approved)
        })
    }

    pub fn social_guild_reject_applicants(
        &mut self,
        actor: i64,
        guild_id: i64,
        names: &[String],
        now: i64,
    ) -> Result<usize> {
        positive_id(guild_id)?;
        if names.is_empty() || names.len() > 50 {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            active_player(tx, actor, now)?;
            if !matches!(
                guild_role(tx, guild_id, actor)?.as_deref(),
                Some("leader" | "officer")
            ) {
                return Err(Error::Conflict);
            }
            let mut removed = 0usize;
            for name in names {
                display_name(name)?;
                removed += tx.execute(
                    "DELETE FROM guild_applications WHERE guild_id=?1
                     AND player_id IN (SELECT id FROM players WHERE display_name=?2 COLLATE NOCASE)",
                    params![guild_id, name],
                )?;
            }
            Ok(removed)
        })
    }

    pub fn social_guild_role_or_kick(
        &mut self,
        actor: i64,
        guild_id: i64,
        member_name: &str,
        role_or_kick: u16,
        now: i64,
    ) -> Result<Option<i64>> {
        positive_id(guild_id)?;
        display_name(member_name)?;
        self.at(now, |tx| {
            require_guild_owner(tx, actor, guild_id, now)?;
            let target_id: i64 = tx
                .query_row(
                    "SELECT gm.player_id FROM guild_members gm
                     JOIN players p ON p.id=gm.player_id
                     WHERE gm.guild_id=?1 AND p.display_name=?2 COLLATE NOCASE",
                    params![guild_id, member_name],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or(Error::InvalidInput)?;
            if target_id == actor {
                return Err(Error::Conflict);
            }
            match role_or_kick {
                0 => {
                    tx.execute(
                        "UPDATE guild_members SET role='member',sub_role=0 WHERE guild_id=?1 AND player_id=?2",
                        params![guild_id, target_id],
                    )?;
                    Ok(None)
                }
                1 => {
                    tx.execute(
                        "UPDATE guild_members SET role='officer',sub_role=1 WHERE guild_id=?1 AND player_id=?2",
                        params![guild_id, target_id],
                    )?;
                    Ok(None)
                }
                2 => {
                    tx.execute(
                        "UPDATE guild_members SET role='officer',sub_role=2 WHERE guild_id=?1 AND player_id=?2",
                        params![guild_id, target_id],
                    )?;
                    Ok(None)
                }
                4 => {
                    if !delete_guild_member(tx, guild_id, target_id, Some(actor))? {
                        return Err(Error::Conflict);
                    }
                    Ok(Some(target_id))
                }
                _ => Err(Error::InvalidInput),
            }
        })
    }

    pub fn social_guild_transfer_master_named(
        &mut self,
        leader: i64,
        guild_id: i64,
        target_name: &str,
        now: i64,
    ) -> Result<i64> {
        positive_id(guild_id)?;
        display_name(target_name)?;
        self.at(now, |tx| {
            require_guild_owner(tx, leader, guild_id, now)?;
            let successor: i64 = tx
                .query_row(
                    "SELECT gm.player_id FROM guild_members gm
                     JOIN players p ON p.id=gm.player_id
                     WHERE gm.guild_id=?1 AND p.display_name=?2 COLLATE NOCASE",
                    params![guild_id, target_name],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or(Error::InvalidInput)?;
            if successor == leader {
                return Err(Error::Conflict);
            }
            tx.execute(
                "UPDATE guild_members SET sub_role=0 WHERE guild_id=?1 AND player_id IN (?2,?3)",
                params![guild_id, leader, successor],
            )?;
            transfer_guild_leader(tx, guild_id, leader, successor, now)?;
            Ok(successor)
        })
    }

    pub fn social_guild_write_post(
        &mut self,
        actor: i64,
        guild_id: i64,
        kind: &str,
        title: &str,
        body: &str,
        now: i64,
    ) -> Result<u32> {
        positive_id(guild_id)?;
        if !matches!(kind, "notice" | "bbs")
            || title.len() > 128
            || body.len() > 1024
            || (title.trim().is_empty() && body.trim().is_empty())
            || title.chars().any(char::is_control)
            || body
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\r')
        {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            active_player(tx, actor, now)?;
            let role = guild_role(tx, guild_id, actor)?.ok_or(Error::Conflict)?;
            if kind == "notice" && role == "member" {
                return Err(Error::Conflict);
            }
            let existing: i64 = tx.query_row(
                "SELECT count(*) FROM guild_posts WHERE guild_id=?1 AND kind=?2",
                params![guild_id, kind],
                |r| r.get(0),
            )?;
            if existing >= 200 {
                tx.execute(
                    "DELETE FROM guild_posts WHERE id IN (
                        SELECT id FROM guild_posts WHERE guild_id=?1 AND kind=?2 ORDER BY id ASC LIMIT 1
                    )",
                    params![guild_id, kind],
                )?;
            }
            tx.execute(
                "INSERT INTO guild_posts(guild_id,kind,author_id,title,body,created_at)
                 VALUES(?1,?2,?3,?4,?5,?6)",
                params![guild_id, kind, actor, title, body, now],
            )?;
            Ok(u32::try_from(tx.last_insert_rowid()).unwrap_or(1))
        })
    }

    pub fn social_guild_edit_post(
        &mut self,
        actor: i64,
        guild_id: i64,
        post_id: u32,
        title: &str,
        body: &str,
        now: i64,
    ) -> Result<()> {
        positive_id(guild_id)?;
        if title.len() > 128
            || body.len() > 1024
            || (title.trim().is_empty() && body.trim().is_empty())
            || title.chars().any(char::is_control)
            || body
                .chars()
                .any(|c| c.is_control() && c != '\n' && c != '\r')
        {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            active_player(tx, actor, now)?;
            let role = guild_role(tx, guild_id, actor)?.ok_or(Error::Conflict)?;
            let author_id: i64 = tx
                .query_row(
                    "SELECT author_id FROM guild_posts WHERE id=?1 AND guild_id=?2",
                    params![i64::from(post_id), guild_id],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or(Error::InvalidInput)?;
            if author_id != actor && role == "member" {
                return Err(Error::Conflict);
            }
            tx.execute(
                "UPDATE guild_posts SET title=?3,body=?4 WHERE id=?1 AND guild_id=?2",
                params![i64::from(post_id), guild_id, title, body],
            )?;
            Ok(())
        })
    }

    pub fn social_guild_delete_post(
        &mut self,
        actor: i64,
        guild_id: i64,
        kind: &str,
        post_id: u32,
        now: i64,
    ) -> Result<()> {
        positive_id(guild_id)?;
        if !matches!(kind, "notice" | "bbs") {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            active_player(tx, actor, now)?;
            let role = guild_role(tx, guild_id, actor)?.ok_or(Error::Conflict)?;
            let author_id: i64 = tx
                .query_row(
                    "SELECT author_id FROM guild_posts WHERE id=?1 AND guild_id=?2 AND kind=?3",
                    params![i64::from(post_id), guild_id, kind],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or(Error::InvalidInput)?;
            if author_id != actor && role == "member" {
                return Err(Error::Conflict);
            }
            tx.execute(
                "DELETE FROM guild_posts WHERE id=?1 AND guild_id=?2 AND kind=?3",
                params![i64::from(post_id), guild_id, kind],
            )?;
            Ok(())
        })
    }

    pub fn social_guild_list_posts(
        &mut self,
        actor: i64,
        guild_id: i64,
        kind: &str,
        offset: u32,
        limit: u32,
        now: i64,
    ) -> Result<(Vec<SocialGuildPost>, u32)> {
        positive_id(guild_id)?;
        if !matches!(kind, "notice" | "bbs") || offset > RANKING_OFFSET_MAX {
            return Err(Error::InvalidInput);
        }
        let limit = limit.clamp(1, 50);
        self.at(now, |tx| {
            active_player(tx, actor, now)?;
            let total: i64 = tx.query_row(
                "SELECT count(*) FROM guild_posts WHERE guild_id=?1 AND kind=?2",
                params![guild_id, kind],
                |r| r.get(0),
            )?;
            let mut stmt = tx.prepare(
                "SELECT gp.id,p.display_name,
                        coalesce(strftime('%Y-%m-%d',gp.created_at,'unixepoch'),''),
                        gp.title,gp.body
                 FROM guild_posts gp JOIN players p ON p.id=gp.author_id
                 WHERE gp.guild_id=?1 AND gp.kind=?2
                 ORDER BY gp.id DESC LIMIT ?3 OFFSET ?4",
            )?;
            let rows = stmt
                .query_map(params![guild_id, kind, limit, offset], |r| {
                    Ok(SocialGuildPost {
                        id: u32::try_from(r.get::<_, i64>(0)?.max(1)).unwrap_or(1),
                        author_name: r.get(1)?,
                        created_date_text: r.get(2)?,
                        title: r.get(3)?,
                        body: r.get(4)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok((rows, u32::try_from(total.max(0)).unwrap_or(0)))
        })
    }

    pub fn social_guild_change_mark(
        &mut self,
        actor: i64,
        mark_data: u32,
        unlock_all: bool,
        now: i64,
    ) -> Result<SocialGuildMarkOutcome> {
        positive_id(actor)?;
        self.at(now, |tx| {
            active_player(tx, actor, now)?;
            let Some(guild_id) = current_guild(tx, actor)? else {
                return Ok(SocialGuildMarkOutcome::NotMember);
            };
            if guild_owner(tx, guild_id)? != Some(actor) {
                return Ok(SocialGuildMarkOutcome::NotMaster);
            }
            let consumed = consume_matching_inventory(
                tx,
                actor,
                &["kr-item-3700053", "kr-item-1600451", "guild.mark_ticket"],
                now,
            )?;
            if consumed.is_none() && !unlock_all {
                return Ok(SocialGuildMarkOutcome::NoTicket);
            }
            tx.execute(
                "UPDATE guilds SET guild_mark=?2 WHERE id=?1",
                params![guild_id, i64::from(mark_data)],
            )?;
            Ok(SocialGuildMarkOutcome::Updated {
                guild_mark: mark_data,
                consumed_sys_id: consumed.map(|_| 76_000),
            })
        })
    }

    pub fn social_guild_rename(
        &mut self,
        actor: i64,
        new_name: Option<&str>,
        unlock_all: bool,
        now: i64,
    ) -> Result<SocialGuildRenameOutcome> {
        positive_id(actor)?;
        self.at(now, |tx| {
            active_player(tx, actor, now)?;
            let Some(guild_id) = current_guild(tx, actor)? else {
                return Ok(SocialGuildRenameOutcome::NotMaster);
            };
            if guild_owner(tx, guild_id)? != Some(actor) {
                return Ok(SocialGuildRenameOutcome::NotMaster);
            }
            let ticket_skus = ["kr-item-1600376", "guild.name_ticket"];
            let has_ticket = has_matching_inventory(tx, actor, &ticket_skus, now)?;
            if !has_ticket && !unlock_all {
                return Ok(SocialGuildRenameOutcome::NoTicket);
            }
            let Some(raw_name) = new_name else {
                return Ok(SocialGuildRenameOutcome::Confirm);
            };
            let Ok(normalized) = normalize_guild_name(raw_name) else {
                return Ok(SocialGuildRenameOutcome::DuplicateOrInvalid(3));
            };
            let key = normalized.to_ascii_lowercase();
            let exists: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM guilds WHERE name_key=?1 AND id<>?2)",
                params![key, guild_id],
                |r| r.get(0),
            )?;
            if exists {
                return Ok(SocialGuildRenameOutcome::DuplicateOrInvalid(1));
            }
            let consumed = consume_matching_inventory(tx, actor, &ticket_skus, now)?;
            tx.execute(
                "UPDATE guilds SET name=?2,name_key=?3 WHERE id=?1",
                params![guild_id, normalized, key],
            )?;
            Ok(SocialGuildRenameOutcome::Renamed {
                new_name: normalized,
                consumed_sys_id: consumed.map(|_| 151_320),
            })
        })
    }

    pub fn social_couple_for_player(
        &mut self,
        player: i64,
        now: i64,
    ) -> Result<Option<SocialCoupleView>> {
        positive_id(player)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            read_couple_view(tx, player, now)
        })
    }

    pub fn social_couple_ring_eligibility(
        &mut self,
        player: i64,
        requested_key: u32,
        unlock_all: bool,
        now: i64,
    ) -> Result<Option<(u32, u8, Option<String>)>> {
        positive_id(player)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            if let Some((sku, sys_id, ring_type)) =
                find_owned_couple_ring(tx, player, requested_key, now)?
            {
                return Ok(Some((sys_id, ring_type, Some(sku))));
            }
            if unlock_all {
                let (sys_id, ring_type) = couple_ring_meta_from_key(requested_key);
                return Ok(Some((sys_id, ring_type, None)));
            }
            Ok(None)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn social_create_couple(
        &mut self,
        proposer: i64,
        partner: i64,
        ring_sys_id: u32,
        ring_type: u8,
        propose_msg: &str,
        consume_sku: Option<&str>,
        now: i64,
    ) -> Result<SocialCoupleView> {
        let (low, high) = distinct_players(proposer, partner)?;
        let ring_type = ring_type.clamp(1, 30);
        let ring_sys_id = if ring_sys_id == 0 {
            50_001
        } else {
            ring_sys_id
        };
        if propose_msg.len() > 512 || propose_msg.chars().any(char::is_control) {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            active_player(tx, proposer, now)?;
            active_player(tx, partner, now)?;
            if blocked(tx, proposer, partner)? {
                return Err(Error::Conflict);
            }
            let occupied: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM couples WHERE
                 player_low_id IN (?1,?2) OR player_high_id IN (?1,?2))",
                params![low, high],
                |r| r.get(0),
            )?;
            if occupied {
                return Err(Error::Conflict);
            }
            if let Some(sku) = consume_sku
                && consume_matching_inventory(tx, proposer, &[sku], now)?.is_none()
            {
                return Err(Error::InsufficientQuantity);
            }
            tx.execute(
                "INSERT INTO couples(player_low_id,player_high_id,proposer_id,ring_sys_id,ring_type,ring_name,propose_msg,memo_low,memo_high,created_at,anniversary_ymd)
                 VALUES(?1,?2,?3,?4,?5,'',?6,'','',?7,0)",
                params![
                    low,
                    high,
                    proposer,
                    i64::from(ring_sys_id),
                    i64::from(ring_type),
                    propose_msg,
                    now,
                ],
            )?;
            read_couple_view(tx, proposer, now)?.ok_or(Error::Storage)
        })
    }

    pub fn social_breakup_couple(&mut self, player: i64, now: i64) -> Result<Option<i64>> {
        positive_id(player)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let Some((low, high)): Option<(i64, i64)> = tx
                .query_row(
                    "SELECT player_low_id,player_high_id FROM couples
                     WHERE player_low_id=?1 OR player_high_id=?1",
                    [player],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
            else {
                return Ok(None);
            };
            tx.execute(
                "DELETE FROM couples WHERE player_low_id=?1 AND player_high_id=?2",
                params![low, high],
            )?;
            Ok(Some(if low == player { high } else { low }))
        })
    }

    pub fn social_set_couple_ring_name(
        &mut self,
        player: i64,
        ring_name: &str,
        now: i64,
    ) -> Result<()> {
        positive_id(player)?;
        if ring_name.trim().is_empty()
            || ring_name.len() > 64
            || ring_name.chars().any(char::is_control)
        {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let changed = tx.execute(
                "UPDATE couples SET ring_name=?2 WHERE player_low_id=?1 OR player_high_id=?1",
                params![player, ring_name],
            )?;
            if changed != 1 {
                return Err(Error::Conflict);
            }
            Ok(())
        })
    }

    pub fn social_set_couple_memo(&mut self, player: i64, memo: &str, now: i64) -> Result<()> {
        positive_id(player)?;
        if memo.len() > 256 || memo.chars().any(char::is_control) {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let Some((low, high)): Option<(i64, i64)> = tx
                .query_row(
                    "SELECT player_low_id,player_high_id FROM couples
                     WHERE player_low_id=?1 OR player_high_id=?1",
                    [player],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
            else {
                return Err(Error::Conflict);
            };
            if player == low {
                tx.execute(
                    "UPDATE couples SET memo_low=?3 WHERE player_low_id=?1 AND player_high_id=?2",
                    params![low, high, memo],
                )?;
            } else {
                tx.execute(
                    "UPDATE couples SET memo_high=?3 WHERE player_low_id=?1 AND player_high_id=?2",
                    params![low, high, memo],
                )?;
            }
            Ok(())
        })
    }

    pub fn social_set_couple_anniversary(
        &mut self,
        player: i64,
        year: u16,
        month: u8,
        day: u8,
        now: i64,
    ) -> Result<()> {
        positive_id(player)?;
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year > 9999 {
            return Err(Error::InvalidInput);
        }
        let ymd = i64::from(year) * 10_000 + i64::from(month) * 100 + i64::from(day);
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let changed = tx.execute(
                "UPDATE couples SET anniversary_ymd=?2 WHERE player_low_id=?1 OR player_high_id=?1",
                params![player, ymd],
            )?;
            if changed != 1 {
                return Err(Error::Conflict);
            }
            Ok(())
        })
    }

    pub fn social_upgrade_couple_ring(
        &mut self,
        player: i64,
        ring_sys_id: u32,
        ring_type: u8,
        now: i64,
    ) -> Result<i64> {
        positive_id(player)?;
        let ring_sys_id = if ring_sys_id == 0 {
            50_002
        } else {
            ring_sys_id
        };
        let ring_type = ring_type.clamp(1, 30);
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let Some((low, high)): Option<(i64, i64)> = tx
                .query_row(
                    "SELECT player_low_id,player_high_id FROM couples
                     WHERE player_low_id=?1 OR player_high_id=?1",
                    [player],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?
            else {
                return Err(Error::Conflict);
            };
            tx.execute(
                "UPDATE couples SET ring_sys_id=?3,ring_type=?4 WHERE player_low_id=?1 AND player_high_id=?2",
                params![low, high, i64::from(ring_sys_id), i64::from(ring_type)],
            )?;
            Ok(if low == player { high } else { low })
        })
    }

    pub fn social_consume_megaphone(
        &mut self,
        player: i64,
        requested_sys_id: Option<u32>,
        unlock_all: bool,
        now: i64,
    ) -> Result<Option<u32>> {
        positive_id(player)?;
        self.at(now, |tx| {
            active_player(tx, player, now)?;
            let candidates: &[(&str, u32)] = match requested_sys_id {
                Some(150_552) => &[
                    ("kr-item-700135", 150_552),
                    ("kr-item-5100000", 150_552),
                    ("item.speaker.love_all", 150_552),
                ],
                Some(150_512) => &[("kr-item-5100001", 150_512), ("item.speaker.all", 150_512)],
                _ => &[
                    ("kr-item-94", 10_008),
                    ("kr-item-700135", 150_552),
                    ("kr-item-5100000", 150_552),
                    ("kr-item-5100001", 150_512),
                    ("item.speaker", 10_008),
                    ("megaphone.channel", 10_008),
                    ("megaphone.global", 150_512),
                ],
            };
            for &(sku, sys_id) in candidates {
                if consume_matching_inventory(tx, player, &[sku], now)?.is_some() {
                    return Ok(Some(sys_id));
                }
            }
            if unlock_all {
                return Ok(None);
            }
            Err(Error::InsufficientQuantity)
        })
    }
}

fn couple_ring_meta_from_key(key: u32) -> (u32, u8) {
    match key {
        50_001..=50_030 => (key, u8::try_from(key - 50_000).unwrap_or(1)),
        3_500_003 | 1_600_438 => (50_001, 1),
        1_600_439 => (50_002, 2),
        1_600_440 => (50_003, 3),
        1_600_441 => (50_004, 4),
        1..=30 => (50_000 + key, key as u8),
        _ => (50_001, 1),
    }
}

fn find_owned_couple_ring(
    tx: &Connection,
    player: i64,
    requested_key: u32,
    now: i64,
) -> Result<Option<(String, u32, u8)>> {
    let mut stmt = tx.prepare(
        "SELECT sku_id FROM player_inventory
         WHERE player_id=?1 AND quantity>=1 AND (expires_at IS NULL OR expires_at>?2)
         ORDER BY acquired_at ASC, sku_id ASC",
    )?;
    let skus = stmt
        .query_map(params![player, now], |r| r.get::<_, String>(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    for sku in skus {
        let lower = sku.to_ascii_lowercase();
        let matched = match sku
            .strip_prefix("kr-item-")
            .and_then(|s| s.parse::<u32>().ok())
        {
            Some(item_key @ (3_500_003 | 1_600_438..=1_600_460 | 50_001..=50_030)) => {
                let (sys_id, ring_type) = couple_ring_meta_from_key(item_key);
                if requested_key == 0
                    || requested_key == item_key
                    || requested_key == sys_id
                    || requested_key == u32::from(ring_type)
                {
                    Some((sys_id, ring_type))
                } else {
                    None
                }
            }
            _ if lower.contains("couplering") || lower.starts_with("couple.ring") => {
                let (sys_id, ring_type) = couple_ring_meta_from_key(requested_key);
                Some((sys_id, ring_type))
            }
            _ => None,
        };
        if let Some((sys_id, ring_type)) = matched {
            return Ok(Some((sku, sys_id, ring_type)));
        }
    }
    Ok(None)
}

fn has_matching_inventory(tx: &Connection, player: i64, skus: &[&str], now: i64) -> Result<bool> {
    for &sku in skus {
        let exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM player_inventory
             WHERE player_id=?1 AND sku_id=?2 AND quantity>=1
             AND (expires_at IS NULL OR expires_at>?3))",
            params![player, sku, now],
            |r| r.get(0),
        )?;
        if exists {
            return Ok(true);
        }
    }
    Ok(false)
}

fn consume_matching_inventory(
    tx: &Connection,
    player: i64,
    skus: &[&str],
    now: i64,
) -> Result<Option<String>> {
    for &sku in skus {
        let Some((grant_kind, qty, updated_at)): Option<(String, i64, i64)> = tx
            .query_row(
                "SELECT grant_kind,quantity,updated_at FROM player_inventory
                 WHERE player_id=?1 AND sku_id=?2 AND quantity>=1
                 AND (expires_at IS NULL OR expires_at>?3)",
                params![player, sku, now],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        else {
            continue;
        };
        if grant_kind == "stackable" && qty > 1 {
            tx.execute(
                "UPDATE player_inventory SET quantity=quantity-1,updated_at=?3
                 WHERE player_id=?1 AND sku_id=?2",
                params![player, sku, now.max(updated_at)],
            )?;
        } else {
            tx.execute(
                "DELETE FROM player_equipped WHERE player_id=?1 AND sku_id=?2",
                params![player, sku],
            )?;
            tx.execute(
                "DELETE FROM player_inventory WHERE player_id=?1 AND sku_id=?2",
                params![player, sku],
            )?;
        }
        return Ok(Some(sku.to_owned()));
    }
    Ok(None)
}

fn read_couple_view(tx: &Connection, player: i64, now: i64) -> Result<Option<SocialCoupleView>> {
    let Some((
        low,
        high,
        proposer_id,
        ring_sys_id,
        ring_type,
        ring_name,
        propose_msg,
        memo_low,
        memo_high,
        created_at,
        anniversary_ymd,
    )) = tx
        .query_row(
            "SELECT player_low_id,player_high_id,proposer_id,ring_sys_id,ring_type,
                    ring_name,propose_msg,memo_low,memo_high,created_at,anniversary_ymd
             FROM couples WHERE player_low_id=?1 OR player_high_id=?1",
            [player],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    u32::try_from(r.get::<_, i64>(3)?.max(1)).unwrap_or(50_001),
                    u8::try_from(r.get::<_, i64>(4)?.clamp(1, 30)).unwrap_or(1),
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, String>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, i64>(9)?,
                    u32::try_from(r.get::<_, i64>(10)?.max(0)).unwrap_or(0),
                ))
            },
        )
        .optional()?
    else {
        return Ok(None);
    };
    let partner_id = if low == player { high } else { low };
    let partner_name: String = tx.query_row(
        "SELECT display_name FROM players WHERE id=?1",
        [partner_id],
        |r| r.get(0),
    )?;
    let (own_memo, partner_memo) = if low == player {
        (memo_low, memo_high)
    } else {
        (memo_high, memo_low)
    };
    let elapsed_days = u32::try_from(now.saturating_sub(created_at) / 86_400)
        .unwrap_or(0)
        .saturating_add(1);
    Ok(Some(SocialCoupleView {
        proposer_id,
        partner_id,
        partner_name,
        ring_sys_id,
        ring_type,
        ring_name,
        propose_msg,
        own_memo,
        partner_memo,
        created_at,
        couple_days: elapsed_days,
        anniversary_ymd,
    }))
}

pub const SOCIAL_NOTE_ITEM_KEY: i64 = 999_001;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SocialNoteRow {
    pub id: i64,
    pub sender_id: i64,
    pub sender_name: String,
    pub recipient_id: i64,
    pub message: String,
    pub unread: bool,
    pub created_at: i64,
}

impl Store {
    pub fn social_send_note(
        &mut self,
        sender: i64,
        recipient: i64,
        message: &str,
        now: i64,
    ) -> Result<i64> {
        distinct_players(sender, recipient)?;
        let trimmed = message.trim();
        if trimmed.is_empty() || trimmed.len() > 240 || trimmed.chars().any(char::is_control) {
            return Err(Error::InvalidInput);
        }
        self.at(now, |tx| {
            active_player(tx, sender, now)?;
            active_player(tx, recipient, now)?;
            if blocked(tx, sender, recipient)? {
                return Err(Error::Conflict);
            }
            tx.execute(
                "INSERT INTO player_gifts(sender_player_id,recipient_player_id,shop_item_key,quantity,memo,unread,created_at)
                 VALUES(?1,?2,?3,1,?4,1,?5)",
                params![sender, recipient, SOCIAL_NOTE_ITEM_KEY, trimmed.as_bytes(), now],
            )?;
            Ok(tx.last_insert_rowid())
        })
    }

    pub fn social_list_notes(&mut self, recipient: i64, now: i64) -> Result<Vec<SocialNoteRow>> {
        self.at(now, |tx| {
            active_player(tx, recipient, now)?;
            let mut stmt = tx.prepare(
                "SELECT g.id,g.sender_player_id,p.display_name,g.recipient_player_id,g.memo,g.unread,g.created_at
                 FROM player_gifts g JOIN players p ON p.id=g.sender_player_id
                 WHERE g.recipient_player_id=?1 AND g.shop_item_key=?2
                 ORDER BY g.id DESC LIMIT 30",
            )?;
            let rows = stmt
                .query_map(params![recipient, SOCIAL_NOTE_ITEM_KEY], |r| {
                    let raw: Vec<u8> = r.get(4)?;
                    Ok(SocialNoteRow {
                        id: r.get(0)?,
                        sender_id: r.get(1)?,
                        sender_name: r.get(2)?,
                        recipient_id: r.get(3)?,
                        message: String::from_utf8_lossy(&raw).into_owned(),
                        unread: r.get::<_, i64>(5)? != 0,
                        created_at: r.get(6)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    pub fn social_read_note(
        &mut self,
        recipient: i64,
        note_id: Option<i64>,
        now: i64,
    ) -> Result<Option<SocialNoteRow>> {
        self.at(now, |tx| {
            active_player(tx, recipient, now)?;
            let target_id: Option<i64> = match note_id {
                Some(id) => Some(id),
                None => tx
                    .query_row(
                        "SELECT id FROM player_gifts
                         WHERE recipient_player_id=?1 AND shop_item_key=?2
                         ORDER BY unread DESC, id DESC LIMIT 1",
                        params![recipient, SOCIAL_NOTE_ITEM_KEY],
                        |r| r.get(0),
                    )
                    .optional()?,
            };
            let Some(id) = target_id else {
                return Ok(None);
            };
            let row = tx
                .query_row(
                    "SELECT g.id,g.sender_player_id,p.display_name,g.recipient_player_id,g.memo,g.unread,g.created_at
                     FROM player_gifts g JOIN players p ON p.id=g.sender_player_id
                     WHERE g.id=?1 AND g.recipient_player_id=?2 AND g.shop_item_key=?3",
                    params![id, recipient, SOCIAL_NOTE_ITEM_KEY],
                    |r| {
                        let raw: Vec<u8> = r.get(4)?;
                        Ok(SocialNoteRow {
                            id: r.get(0)?,
                            sender_id: r.get(1)?,
                            sender_name: r.get(2)?,
                            recipient_id: r.get(3)?,
                            message: String::from_utf8_lossy(&raw).into_owned(),
                            unread: false,
                            created_at: r.get(6)?,
                        })
                    },
                )
                .optional()?;
            if row.is_some() {
                tx.execute(
                    "UPDATE player_gifts SET unread=0 WHERE id=?1 AND recipient_player_id=?2 AND shop_item_key=?3",
                    params![id, recipient, SOCIAL_NOTE_ITEM_KEY],
                )?;
            }
            Ok(row)
        })
    }
}
