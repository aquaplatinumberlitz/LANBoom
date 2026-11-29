//! Opt-in local messenger dispatch for authenticated service sessions.
//! The KR 00967 CHOCO anchors do not establish live framing, command
//! directions, or acknowledgements. Commands and replies here are local types.
//! Keep the bridge and its account Store on the same bounded synchronous owner.
#![deny(unsafe_code)]

use crate::{
    accounts::{self, Guild, GuildMember, Store, Token},
    choco_chat::{
        CHAT_PLAYER_CAP, ChocoChatError, ChocoChatPresence, ChocoChatRouter, ChocoChatSession,
        F5ChatRoute, F5Message, F5NoteInbox, F5NoteRecord, F5SocialError, F5SocialPolicy,
    },
};
use kr_wire::kr00967::f5_choco_commands::{
    CHOCO_PACKET_TYPE, CHOCO_SEND_TYPE, CHOCO_TEAM_SEND_TYPE, ChocoInnerFrame, ChocoSubtype,
    GUILD_NOTICE_PACKET_TYPE, GuildChatCommand, GuildNoticeCommand, WhisperCommand,
};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    sync::Arc,
};

const AUDIT_CAP: usize = 256;
const SESSION_QUOTA: usize = 8;
const SESSION_WINDOW_SECONDS: i64 = 10;
const NOTE_MAILBOX_CAP: usize = CHAT_PLAYER_CAP;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F5BridgeOperation {
    Whisper,
    FriendRequest,
    FriendAccept,
    FriendRemove,
    GuildStatus,
    GuildChat,
    NoteEnqueue,
    NoteDeliver,
}

/// Local commands. The actor comes only from the connection's session handle.
/// Player IDs in commands are targets already resolved by the service.
#[derive(Clone, Copy)]
pub enum F5BridgeCommand<'a> {
    Whisper { target_id: i64, message: &'a str },
    FriendRequest { target_id: i64 },
    FriendAccept { sender_id: i64 },
    FriendRemove { friend_id: i64 },
    GuildStatus,
    GuildChat { message: &'a str },
    NoteEnqueue { recipient_id: i64, message: &'a str },
    NoteDeliver,
}

impl F5BridgeCommand<'_> {
    fn metadata(self) -> (F5BridgeOperation, Option<i64>) {
        use F5BridgeOperation as Op;
        match self {
            Self::Whisper { target_id, .. } => (Op::Whisper, Some(target_id)),
            Self::FriendRequest { target_id } => (Op::FriendRequest, Some(target_id)),
            Self::FriendAccept { sender_id } => (Op::FriendAccept, Some(sender_id)),
            Self::FriendRemove { friend_id } => (Op::FriendRemove, Some(friend_id)),
            Self::GuildStatus => (Op::GuildStatus, None),
            Self::GuildChat { .. } => (Op::GuildChat, None),
            Self::NoteEnqueue { recipient_id, .. } => (Op::NoteEnqueue, Some(recipient_id)),
            Self::NoteDeliver => (Op::NoteDeliver, None),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum F5BridgeReply {
    /// Use these session handles only for the current send.
    ChatRecipients(Vec<ChocoChatSession>),
    /// False means the requested friendship change was a no-op.
    FriendChanged(bool),
    GuildStatus(Option<(Guild, Vec<GuildMember>)>),
    NoteQueued(u64),
    /// The owner takes these notes out of the queue to deliver to this session.
    Notes(Vec<F5NoteRecord>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F5BridgeError {
    Disabled,
    InvalidSession,
    RateLimited,
    NoteQueueFull,
    NoteIdExhausted,
    Chat(F5SocialError),
    Accounts(accounts::Error),
}

type Result<T> = std::result::Result<T, F5BridgeError>;

impl From<F5SocialError> for F5BridgeError {
    fn from(error: F5SocialError) -> Self {
        match error {
            F5SocialError::Chat(ChocoChatError::Unauthenticated) => Self::InvalidSession,
            _ => Self::Chat(error),
        }
    }
}

impl From<ChocoChatError> for F5BridgeError {
    fn from(error: ChocoChatError) -> Self {
        Self::from(F5SocialError::Chat(error))
    }
}

impl From<accounts::Error> for F5BridgeError {
    fn from(error: accounts::Error) -> Self {
        Self::Accounts(error)
    }
}

/// Process-local metadata. Message bodies and tokens are never recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct F5BridgeAuditEvent {
    /// Present when the handle matched a registration, even if its token expired.
    pub actor_id: Option<i64>,
    pub target_id: Option<i64>,
    pub operation: F5BridgeOperation,
    pub outcome: Result<()>,
    pub at_utc: i64,
}

struct SessionState {
    handle: ChocoChatSession,
    token: Arc<Token>,
    attempts: VecDeque<i64>,
}

impl SessionState {
    fn admit(&mut self, now: i64) -> Result<()> {
        if now < 0 || self.attempts.back().is_some_and(|&at| now < at) {
            return Err(accounts::Error::ClockRollback.into());
        }
        let cutoff = now - SESSION_WINDOW_SECONDS;
        while self.attempts.front().is_some_and(|&at| at <= cutoff) {
            self.attempts.pop_front();
        }
        if self.attempts.len() >= SESSION_QUOTA {
            return Err(F5BridgeError::RateLimited);
        }
        self.attempts.push_back(now);
        Ok(())
    }
}

/// One live registration per player, with a quota shared across its commands.
/// Offline notes are held in bounded process memory until pulled by the
/// recipient. They survive disconnection but are lost when the bridge stops.
#[derive(Default)]
pub struct F5ChocoBridge {
    router: ChocoChatRouter,
    policy: F5SocialPolicy,
    friends_enabled: bool,
    sessions: BTreeMap<i64, SessionState>,
    mailboxes: BTreeMap<i64, Vec<F5NoteRecord>>,
    last_note_id: u64,
    audit: VecDeque<F5BridgeAuditEvent>,
}

impl F5ChocoBridge {
    pub(crate) fn is_live_probe_opcode(opcode: u32) -> bool {
        matches!(
            opcode,
            CHOCO_PACKET_TYPE | CHOCO_SEND_TYPE | CHOCO_TEAM_SEND_TYPE | GUILD_NOTICE_PACKET_TYPE
        )
    }

    /// Check the available CHOCO codecs for candidate live probes. When `mode`
    /// equals `OBJECT_PACKET_MODE` (`200`), `CCHOCOMan` (`0x0098A4E0`) carries
    /// `subtype` in `header[9..13]` (`0..=7`) rather than at `body[0]`.
    pub(crate) fn observe_live_probe(
        opcode: u32,
        mode: u32,
        subtype: u32,
        body: &[u8],
    ) -> io::Result<()> {
        match opcode {
            CHOCO_PACKET_TYPE | CHOCO_SEND_TYPE => {
                if mode == kr_wire::kr00967::OBJECT_PACKET_MODE {
                    let sub_byte = u8::try_from(subtype)
                        .map_err(|_| io::Error::other("invalid CHOCO object subtype"))?;
                    let sub = ChocoSubtype::decode(sub_byte)?;
                    match sub {
                        ChocoSubtype::WhisperReply => WhisperCommand::decode(body).map(|_| ()),
                        _ => Ok(()),
                    }
                } else {
                    let frame = ChocoInnerFrame::decode(body)?;
                    match frame.subtype {
                        ChocoSubtype::GuildChat => {
                            GuildChatCommand::decode_frame(&frame).map(|_| ())
                        }
                        ChocoSubtype::WhisperReply => {
                            WhisperCommand::decode_frame(&frame).map(|_| ())
                        }
                        _ => Ok(()),
                    }
                }
            }
            GUILD_NOTICE_PACKET_TYPE => GuildNoticeCommand::decode(body).map(|_| ()),
            CHOCO_TEAM_SEND_TYPE => Ok(()),
            _ => Err(io::Error::other("unknown CHOCO probe opcode")),
        }
    }

    /// The default policy disables all commands. Friend changes require their
    /// own opt-in; enabling chat or notes does not grant that permission.
    pub fn new(policy: F5SocialPolicy, friends_enabled: bool) -> Result<Self> {
        Ok(Self {
            router: ChocoChatRouter::with_f5_policy(policy.clone())?,
            policy,
            friends_enabled,
            ..Self::default()
        })
    }

    /// Bind the opaque handle to the authenticated connection. The owner must
    /// unregister it on close and supply the Store's UTC clock on dispatch.
    pub fn register_session(
        &mut self,
        store: &mut Store,
        player_id: i64,
        token: Arc<Token>,
        presence: ChocoChatPresence,
        now_utc: i64,
    ) -> Result<ChocoChatSession> {
        let handle = self.router.register_session(
            store,
            player_id,
            Arc::clone(&token),
            presence,
            now_utc,
        )?;
        self.sessions.insert(
            player_id,
            SessionState {
                handle,
                token,
                attempts: VecDeque::new(),
            },
        );
        Ok(handle)
    }

    pub fn unregister_session(&mut self, session: ChocoChatSession) -> Result<()> {
        self.router.unregister_session(session)?;
        self.sessions.remove(&session.player_id());
        Ok(())
    }

    /// Refresh service-owned presence on changes. Guild chat also checks the
    /// current Store roster before choosing recipients.
    pub fn update_presence(
        &mut self,
        session: ChocoChatSession,
        presence: ChocoChatPresence,
    ) -> Result<()> {
        self.router
            .update_presence(session, presence)
            .map_err(Into::into)
    }

    pub fn audit_events(&self) -> impl Iterator<Item = &F5BridgeAuditEvent> {
        self.audit.iter()
    }

    fn enabled(&self, operation: F5BridgeOperation) -> bool {
        use F5BridgeOperation as Op;
        match operation {
            Op::Whisper => self.policy.whisper,
            Op::GuildChat | Op::GuildStatus => self.policy.guild_chat,
            Op::NoteEnqueue | Op::NoteDeliver => self.policy.note_inbox_cap.is_some(),
            Op::FriendRequest | Op::FriendAccept | Op::FriendRemove => self.friends_enabled,
        }
    }

    /// Dispatch one local command and audit its result. Once an enabled
    /// command claims a slot, failures also count toward the session's quota.
    pub fn dispatch(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        command: F5BridgeCommand<'_>,
        now_utc: i64,
    ) -> Result<F5BridgeReply> {
        let (operation, target_id) = command.metadata();
        let player_id = session.player_id();
        let enabled = self.enabled(operation);
        let state = self
            .sessions
            .get_mut(&player_id)
            .filter(|state| state.handle == session);
        let actor_id = state.as_ref().map(|_| player_id);
        let admission = match (enabled, state) {
            (false, _) => Err(F5BridgeError::Disabled),
            (true, None) => Err(F5BridgeError::InvalidSession),
            (true, Some(state)) => state.admit(now_utc).and_then(|()| {
                // Message sends already validate the token in the router.
                if !matches!(
                    command,
                    F5BridgeCommand::Whisper { .. }
                        | F5BridgeCommand::GuildChat { .. }
                        | F5BridgeCommand::NoteEnqueue { .. }
                ) {
                    store
                        .inspect_session(&state.token, player_id, now_utc)
                        .map_err(|error| match error {
                            accounts::Error::InvalidSession
                            | accounts::Error::InvalidCredentials => F5BridgeError::InvalidSession,
                            _ => error.into(),
                        })?;
                }
                Ok(())
            }),
        };
        let result = admission.and_then(|()| self.apply(store, session, command, now_utc));

        if self.audit.len() == AUDIT_CAP {
            self.audit.pop_front();
        }
        self.audit.push_back(F5BridgeAuditEvent {
            actor_id,
            target_id,
            operation,
            outcome: result.as_ref().map(|_| ()).map_err(|error| *error),
            at_utc: now_utc,
        });
        result
    }

    fn apply(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        command: F5BridgeCommand<'_>,
        now_utc: i64,
    ) -> Result<F5BridgeReply> {
        use F5BridgeCommand as Cmd;
        use F5BridgeReply as Reply;
        let actor = session.player_id();
        let (route, message) = match command {
            Cmd::Whisper { target_id, message } => (F5ChatRoute::Whisper(target_id), message),
            Cmd::GuildChat { message } => (F5ChatRoute::Guild, message),
            Cmd::FriendRequest { target_id } => {
                return Ok(Reply::FriendChanged(
                    store.send_friend_request(actor, target_id, now_utc)?,
                ));
            }
            Cmd::FriendAccept { sender_id } => {
                return Ok(Reply::FriendChanged(
                    store.accept_friend_request(actor, sender_id, now_utc)?,
                ));
            }
            Cmd::FriendRemove { friend_id } => {
                return Ok(Reply::FriendChanged(
                    store.remove_friend(actor, friend_id, now_utc)?,
                ));
            }
            Cmd::GuildStatus => {
                return Ok(Reply::GuildStatus(store.guild_for_player(actor, now_utc)?));
            }
            Cmd::NoteEnqueue {
                recipient_id,
                message,
            } => {
                return self
                    .enqueue_note(store, session, recipient_id, message, now_utc)
                    .map(Reply::NoteQueued);
            }
            Cmd::NoteDeliver => return self.deliver_notes(store, actor, now_utc).map(Reply::Notes),
        };
        Ok(Reply::ChatRecipients(self.router.route_f5(
            store,
            Some(session),
            route,
            F5Message::Utf8(message),
            now_utc,
        )?))
    }

    fn enqueue_note(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        recipient_id: i64,
        message: &str,
        now_utc: i64,
    ) -> Result<u64> {
        let queued = self.mailboxes.get(&recipient_id);
        let count = queued.map_or(0, Vec::len);
        self.router.authorize_f5_note(
            store,
            Some(session),
            F5NoteInbox {
                recipient_id,
                messages: count,
                unread: count,
            },
            F5Message::Utf8(message),
            now_utc,
        )?;
        if queued.is_none() && self.mailboxes.len() >= NOTE_MAILBOX_CAP {
            return Err(F5BridgeError::NoteQueueFull);
        }
        let note_id = self
            .last_note_id
            .checked_add(1)
            .ok_or(F5BridgeError::NoteIdExhausted)?;
        self.mailboxes
            .entry(recipient_id)
            .or_default()
            .push(F5NoteRecord {
                note_id,
                recipient_id,
                sender_id: session.player_id(),
                created_unix: now_utc,
                expires_unix: None,
                unread: true,
                body: message.to_owned(),
            });
        self.last_note_id = note_id;
        Ok(note_id)
    }

    fn deliver_notes(
        &mut self,
        store: &mut Store,
        recipient_id: i64,
        now_utc: i64,
    ) -> Result<Vec<F5NoteRecord>> {
        let Some(notes) = self.mailboxes.get(&recipient_id) else {
            return Ok(Vec::new());
        };
        // Respect blocks added after enqueue. Leave the queue intact on a
        // storage failure so a later dispatch can retry.
        let eligible = notes
            .iter()
            .map(|note| {
                match store.can_receive_public_chat(note.sender_id, recipient_id, now_utc) {
                    Err(accounts::Error::InvalidCredentials) => Ok(false),
                    result => result,
                }
            })
            .collect::<accounts::Result<Vec<_>>>()?;
        Ok(self
            .mailboxes
            .remove(&recipient_id)
            .unwrap_or_default()
            .into_iter()
            .zip(eligible)
            .filter_map(|(note, receive)| receive.then_some(note))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::{F5BridgeCommand as Cmd, F5BridgeError as Error, F5BridgeReply as Reply, *};
    use crate::{accounts::ChatMuteReason, platform::provision_private_dir};
    use std::{
        fs,
        num::NonZeroU16,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    const NOW: i64 = 100;
    const ADMIN: accounts::Admin<'static> = accounts::Admin {
        actor: "test",
        reason: "local F5 messenger bridge",
    };

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "kr-f5-bridge-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            provision_private_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    struct Fixture {
        bridge: F5ChocoBridge,
        store: Store,
        _dir: TempDir,
    }

    impl Fixture {
        fn new(policy: F5SocialPolicy, friends: bool) -> Self {
            let dir = TempDir::new();
            let mut store = Store::open(&dir.0.join("social.sqlite")).unwrap();
            store.begin_instance(&ADMIN, NOW).unwrap();
            Self {
                bridge: F5ChocoBridge::new(policy, friends).unwrap(),
                store,
                _dir: dir,
            }
        }

        fn guest(&mut self) -> (i64, Arc<Token>) {
            let grant = self
                .store
                .trial_local(1, 100, None, NOW)
                .unwrap()
                .pop()
                .unwrap();
            (grant.player.player_id, Arc::new(grant.token))
        }

        fn register(&mut self, player: (i64, Arc<Token>), now: i64) -> ChocoChatSession {
            self.bridge
                .register_session(
                    &mut self.store,
                    player.0,
                    player.1,
                    ChocoChatPresence::default(),
                    now,
                )
                .unwrap()
        }

        fn online(&mut self) -> ChocoChatSession {
            let player = self.guest();
            self.register(player, NOW)
        }

        fn dispatch(
            &mut self,
            session: ChocoChatSession,
            command: Cmd<'_>,
            now: i64,
        ) -> Result<Reply> {
            self.bridge.dispatch(&mut self.store, session, command, now)
        }
    }

    fn chat_error(error: ChocoChatError) -> Error {
        Error::Chat(F5SocialError::Chat(error))
    }

    #[test]
    fn default_dispatch_fails_closed_and_audits_without_mutating_social_state() {
        let mut f = Fixture::new(F5SocialPolicy::default(), false);
        f.bridge = F5ChocoBridge::default();
        let actor = f.online();
        let peer = f.online().player_id();
        for command in [
            Cmd::Whisper {
                target_id: peer,
                message: "hello",
            },
            Cmd::FriendRequest { target_id: peer },
            Cmd::FriendAccept { sender_id: peer },
            Cmd::FriendRemove { friend_id: peer },
            Cmd::GuildStatus,
            Cmd::GuildChat { message: "hello" },
            Cmd::NoteEnqueue {
                recipient_id: peer,
                message: "hello",
            },
            Cmd::NoteDeliver,
        ] {
            assert_eq!(f.dispatch(actor, command, NOW), Err(Error::Disabled));
        }
        assert!(
            f.store
                .list_friend_requests(actor.player_id(), NOW)
                .unwrap()
                .is_empty()
        );
        assert_eq!(f.bridge.audit_events().count(), 8);
        assert!(f.bridge.audit_events().all(|event| {
            event.actor_id == Some(actor.player_id()) && event.outcome == Err(Error::Disabled)
        }));
    }

    #[test]
    fn whisper_delivers_only_to_a_live_target_and_obeys_mute_and_block() {
        let mut f = Fixture::new(
            F5SocialPolicy {
                whisper: true,
                ..Default::default()
            },
            false,
        );
        let sender = f.online();
        let target = f.online();
        let command = Cmd::Whisper {
            target_id: target.player_id(),
            message: "hello",
        };

        assert_eq!(
            f.dispatch(sender, command, NOW),
            Ok(Reply::ChatRecipients(vec![target]))
        );
        assert_eq!(
            f.dispatch(
                sender,
                Cmd::FriendRequest {
                    target_id: target.player_id()
                },
                NOW
            ),
            Err(Error::Disabled)
        );
        f.store
            .block_player(target.player_id(), sender.player_id(), NOW)
            .unwrap();
        assert_eq!(
            f.dispatch(sender, command, NOW),
            Err(chat_error(ChocoChatError::Blocked))
        );
        assert_eq!(
            f.bridge.audit_events().last(),
            Some(&F5BridgeAuditEvent {
                actor_id: Some(sender.player_id()),
                target_id: Some(target.player_id()),
                operation: F5BridgeOperation::Whisper,
                outcome: Err(chat_error(ChocoChatError::Blocked)),
                at_utc: NOW,
            })
        );
        f.store
            .unblock_player(target.player_id(), sender.player_id(), NOW)
            .unwrap();
        let expiry = f
            .store
            .mute_social_player(sender.player_id(), 30, ChatMuteReason::Spam, NOW)
            .unwrap();
        assert_eq!(
            f.dispatch(sender, command, expiry - 1),
            Err(chat_error(ChocoChatError::Muted))
        );
        assert_eq!(
            f.dispatch(sender, command, expiry),
            Ok(Reply::ChatRecipients(vec![target]))
        );
        f.bridge.unregister_session(target).unwrap();
        assert_eq!(
            f.dispatch(sender, command, expiry),
            Err(chat_error(ChocoChatError::TargetUnavailable))
        );
    }

    #[test]
    fn friend_dispatch_uses_authenticated_sender_and_request_recipient() {
        let mut f = Fixture::new(F5SocialPolicy::default(), true);
        let sender = f.online();
        let recipient = f.online();
        let other = f.online();
        let a = sender.player_id();
        let b = recipient.player_id();

        assert_eq!(
            f.dispatch(sender, Cmd::FriendRequest { target_id: b }, NOW),
            Ok(Reply::FriendChanged(true))
        );
        assert!(f.store.list_friends(a, NOW).unwrap().is_empty());
        assert_eq!(
            f.dispatch(other, Cmd::FriendAccept { sender_id: a }, NOW),
            Ok(Reply::FriendChanged(false))
        );
        assert_eq!(
            f.dispatch(recipient, Cmd::FriendAccept { sender_id: a }, NOW),
            Ok(Reply::FriendChanged(true))
        );
        assert_eq!(f.store.list_friends(b, NOW).unwrap(), [a]);
        assert_eq!(
            f.dispatch(sender, Cmd::FriendRemove { friend_id: b }, NOW),
            Ok(Reply::FriendChanged(true))
        );
        assert!(f.store.list_friends(b, NOW).unwrap().is_empty());
        f.store.block_player(b, a, NOW).unwrap();
        assert_eq!(
            f.dispatch(sender, Cmd::FriendRequest { target_id: b }, NOW),
            Err(Error::Accounts(accounts::Error::Conflict))
        );
    }

    #[test]
    fn guild_status_and_chat_use_current_roster_and_blocks() {
        let mut f = Fixture::new(
            F5SocialPolicy {
                guild_chat: true,
                ..Default::default()
            },
            false,
        );
        let leader = f.online();
        let member = f.online();
        let outsider = f.online();
        let guild = f
            .store
            .create_guild(leader.player_id(), "Bridge Guild", NOW)
            .unwrap();
        f.store
            .join_guild(member.player_id(), guild.id, NOW)
            .unwrap();
        let chat = Cmd::GuildChat {
            message: "hello guild",
        };

        let Reply::GuildStatus(Some((status, members))) =
            f.dispatch(leader, Cmd::GuildStatus, NOW).unwrap()
        else {
            panic!("expected the leader's guild and roster");
        };
        assert_eq!(status, guild);
        assert!(
            members
                .iter()
                .any(|entry| entry.player_id == member.player_id())
        );
        assert_eq!(
            f.dispatch(outsider, Cmd::GuildStatus, NOW),
            Ok(Reply::GuildStatus(None))
        );
        assert_eq!(
            f.dispatch(leader, chat, NOW),
            Err(chat_error(ChocoChatError::NoGuild))
        );
        for session in [leader, member, outsider] {
            f.bridge
                .update_presence(
                    session,
                    ChocoChatPresence {
                        guild_id: Some(guild.id),
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        assert_eq!(
            f.dispatch(leader, chat, NOW),
            Ok(Reply::ChatRecipients(vec![member]))
        );
        f.store
            .block_player(member.player_id(), leader.player_id(), NOW)
            .unwrap();
        assert_eq!(
            f.dispatch(leader, chat, NOW),
            Ok(Reply::ChatRecipients(vec![]))
        );
    }

    #[test]
    fn offline_notes_are_scoped_to_recipient_and_free_capacity_on_delivery() {
        let mut f = Fixture::new(
            F5SocialPolicy {
                note_inbox_cap: NonZeroU16::new(1),
                ..Default::default()
            },
            false,
        );
        let sender = f.online();
        let recipient = f.guest();
        let command = Cmd::NoteEnqueue {
            recipient_id: recipient.0,
            message: "offline note",
        };

        assert_eq!(f.dispatch(sender, command, NOW), Ok(Reply::NoteQueued(1)));
        assert_eq!(
            f.dispatch(sender, command, NOW),
            Err(Error::Chat(F5SocialError::InboxFull))
        );
        assert_eq!(
            f.dispatch(sender, Cmd::NoteDeliver, NOW),
            Ok(Reply::Notes(vec![]))
        );
        let recipient = f.register(recipient, NOW);
        assert_eq!(
            f.dispatch(recipient, Cmd::NoteDeliver, NOW),
            Ok(Reply::Notes(vec![F5NoteRecord {
                note_id: 1,
                recipient_id: recipient.player_id(),
                sender_id: sender.player_id(),
                created_unix: NOW,
                expires_unix: None,
                unread: true,
                body: "offline note".to_owned(),
            }]))
        );
        assert_eq!(
            f.dispatch(recipient, Cmd::NoteDeliver, NOW),
            Ok(Reply::Notes(vec![]))
        );
        assert_eq!(f.dispatch(sender, command, NOW), Ok(Reply::NoteQueued(2)));
        f.store
            .block_player(recipient.player_id(), sender.player_id(), NOW)
            .unwrap();
        assert_eq!(
            f.dispatch(recipient, Cmd::NoteDeliver, NOW),
            Ok(Reply::Notes(vec![]))
        );
        assert_eq!(
            f.dispatch(sender, command, NOW),
            Err(chat_error(ChocoChatError::Blocked))
        );
    }

    #[test]
    fn sessions_are_rechecked_and_stale_handles_cannot_dispatch() {
        let mut f = Fixture::new(
            F5SocialPolicy {
                guild_chat: true,
                note_inbox_cap: NonZeroU16::new(2),
                ..Default::default()
            },
            true,
        );
        let (id, token) = f.guest();
        let stale = f.register((id, Arc::clone(&token)), NOW);
        f.bridge.unregister_session(stale).unwrap();
        let current = f.register((id, token), NOW);
        assert_eq!(
            f.dispatch(stale, Cmd::NoteDeliver, NOW),
            Err(Error::InvalidSession)
        );
        assert_eq!(f.bridge.audit_events().last().unwrap().actor_id, None);
        let sender = f.online();
        assert_eq!(
            f.dispatch(
                sender,
                Cmd::NoteEnqueue {
                    recipient_id: id,
                    message: "hello"
                },
                NOW
            ),
            Ok(Reply::NoteQueued(1))
        );

        f.store.begin_instance(&ADMIN, NOW + 1).unwrap();
        for command in [
            Cmd::FriendRequest {
                target_id: sender.player_id(),
            },
            Cmd::GuildStatus,
            Cmd::NoteDeliver,
        ] {
            assert_eq!(
                f.dispatch(current, command, NOW + 1),
                Err(Error::InvalidSession)
            );
        }
        assert_eq!(f.bridge.mailboxes.get(&id).unwrap().len(), 1);
    }

    #[test]
    fn quota_is_shared_per_session_bounded_and_reopens_at_window_boundary() {
        let mut f = Fixture::new(
            F5SocialPolicy {
                whisper: true,
                guild_chat: true,
                ..Default::default()
            },
            true,
        );
        let sender = f.online();
        let other = f.online();
        // Rejected attempts to whisper to oneself also consume bridge slots.
        for _ in 0..SESSION_QUOTA {
            assert_eq!(
                f.dispatch(
                    sender,
                    Cmd::Whisper {
                        target_id: sender.player_id(),
                        message: "hello"
                    },
                    NOW
                ),
                Err(chat_error(ChocoChatError::TargetUnavailable))
            );
        }
        for _ in 0..=AUDIT_CAP {
            assert_eq!(
                f.dispatch(
                    sender,
                    Cmd::FriendRequest {
                        target_id: other.player_id()
                    },
                    NOW + SESSION_WINDOW_SECONDS - 1
                ),
                Err(Error::RateLimited)
            );
        }
        assert_eq!(f.bridge.audit_events().count(), AUDIT_CAP);
        assert!(
            f.bridge
                .audit_events()
                .all(|event| event.outcome == Err(Error::RateLimited))
        );
        assert_eq!(
            f.dispatch(other, Cmd::GuildStatus, NOW + SESSION_WINDOW_SECONDS - 1),
            Ok(Reply::GuildStatus(None))
        );
        assert_eq!(
            f.dispatch(
                sender,
                Cmd::FriendRequest {
                    target_id: other.player_id()
                },
                NOW + SESSION_WINDOW_SECONDS
            ),
            Ok(Reply::FriendChanged(true))
        );
    }

    #[test]
    fn observe_live_probe_accepts_object_mode_header_subtypes() {
        let mode = kr_wire::kr00967::OBJECT_PACKET_MODE;
        F5ChocoBridge::observe_live_probe(CHOCO_SEND_TYPE, mode, 4, &[0x01, 0x02]).unwrap();
        let whisper = WhisperCommand::from_text("CookieA", "hi")
            .unwrap()
            .encode()
            .unwrap();
        F5ChocoBridge::observe_live_probe(CHOCO_SEND_TYPE, mode, 7, &whisper).unwrap();
        assert!(F5ChocoBridge::observe_live_probe(CHOCO_SEND_TYPE, mode, 8, &[]).is_err());
    }
}
