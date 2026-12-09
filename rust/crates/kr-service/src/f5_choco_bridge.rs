//! Opt-in local messenger dispatch for authenticated service sessions.
//! The KR 00967 CHOCO anchors do not establish live framing, command
//! directions, or acknowledgements. Commands and replies here are local types.
//! Keep the bridge and its account Store on the same bounded synchronous owner.
#![deny(unsafe_code)]

use crate::{
    accounts::{self, FriendRequest, Guild, GuildMember, Player, Store, Token},
    choco_chat::{
        CHAT_PLAYER_CAP, ChocoChatError, ChocoChatPresence, ChocoChatRouter, ChocoChatSession,
        F5ChatRoute, F5MegaphoneScope, F5Message, F5NoteInbox, F5NoteRecord, F5SocialError,
        F5SocialPolicy,
    },
    f5_choco_router::{
        C4CoupleCommand, C4Delivery, C4Error, C4GuildCommand, C4Result, C4Route, CoupleRingGrant,
        CoupleSessions, GuildSessions, PlazaConfig, PlazaHub, PlazaProjection,
    },
};
use kr_wire::kr00967 as wire;
use kr_wire::kr00967::f5_choco_commands::{
    CHOCO_PACKET_TYPE, CHOCO_SEND_TYPE, CHOCO_TEAM_SEND_TYPE, ChocoInnerFrame, ChocoSubtype,
    GUILD_NOTICE_PACKET_TYPE, GuildChatCommand, GuildChatObject, GuildChatObjectDirection,
    GuildNoticeCommand, MegaphoneBanner74, ShoutObjectCommand, SpeakerClassic76, WhisperCommand,
};
use kr_wire::kr00967::inventory::{Inventory316, InventoryTail};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    io,
    num::NonZeroU32,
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
    FriendList,
    FriendRespond,
    FriendCancel,
    FriendBlock,
    GuildStatus,
    GuildChat,
    NoteEnqueue,
    NoteDeliver,
    NoteList,
    NoteRead,
    NoteDelete,
}

/// Local commands. The actor comes only from the connection's session handle.
/// Player IDs in commands are targets already resolved by the service.
#[derive(Clone, Copy)]
pub enum F5BridgeCommand<'a> {
    Whisper { target_id: i64, message: &'a str },
    FriendRequest { target_id: i64 },
    FriendAccept { sender_id: i64 },
    FriendRemove { friend_id: i64 },
    FriendList,
    FriendRespond { sender_id: i64, accept: bool },
    FriendCancel { target_id: i64 },
    FriendBlock { target_id: i64, block: bool },
    GuildStatus,
    GuildChat { message: &'a str },
    NoteEnqueue { recipient_id: i64, message: &'a str },
    NoteDeliver,
    NoteList,
    NoteRead { note_id: u64 },
    NoteDelete { note_id: u64 },
}

impl F5BridgeCommand<'_> {
    fn metadata(self) -> (F5BridgeOperation, Option<i64>) {
        use F5BridgeOperation as Op;
        match self {
            Self::Whisper { target_id, .. } => (Op::Whisper, Some(target_id)),
            Self::FriendRequest { target_id } => (Op::FriendRequest, Some(target_id)),
            Self::FriendAccept { sender_id } => (Op::FriendAccept, Some(sender_id)),
            Self::FriendRemove { friend_id } => (Op::FriendRemove, Some(friend_id)),
            Self::FriendList => (Op::FriendList, None),
            Self::FriendRespond { sender_id, .. } => (Op::FriendRespond, Some(sender_id)),
            Self::FriendCancel { target_id } => (Op::FriendCancel, Some(target_id)),
            Self::FriendBlock { target_id, .. } => (Op::FriendBlock, Some(target_id)),
            Self::NoteList => (Op::NoteList, None),
            Self::NoteRead { .. } => (Op::NoteRead, None),
            Self::NoteDelete { .. } => (Op::NoteDelete, None),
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
    Friends {
        accepted: Vec<FriendPresence>,
        pending: Vec<FriendRequest>,
    },
    GuildStatus(Option<(Guild, Vec<GuildMember>)>),
    NoteQueued(u64),
    /// The owner takes these notes out of the queue to deliver to this session.
    Notes(Vec<F5NoteRecord>),
    Note(F5NoteRecord),
    NoteDeleted,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FriendPresence {
    pub player: Player,
    pub online: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F5BridgeError {
    Disabled,
    InvalidSession,
    RateLimited,
    NoteQueueFull,
    NoteIdExhausted,
    UnknownNote,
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
    unlock_all: bool,
    sessions: BTreeMap<i64, SessionState>,
    mailboxes: BTreeMap<i64, Vec<F5NoteRecord>>,
    last_note_id: u64,
    audit: VecDeque<F5BridgeAuditEvent>,
    guild: GuildSessions,
    couple: CoupleSessions,
    plaza: Option<PlazaHub>,
    guild_echoes: BTreeMap<i64, PendingGuildEcho>,
}

struct PendingGuildEcho {
    object: GuildChatObject,
    guild_id: i64,
    expires: i64,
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
                    match (opcode, subtype) {
                        (CHOCO_PACKET_TYPE, 4) => {
                            return GuildChatObject::decode(
                                GuildChatObjectDirection::ToClient,
                                opcode,
                                mode,
                                subtype,
                                body,
                            )
                            .map(|_| ());
                        }
                        (CHOCO_SEND_TYPE, 5) => {
                            return GuildChatObject::decode(
                                GuildChatObjectDirection::FromClient,
                                opcode,
                                mode,
                                subtype,
                                body,
                            )
                            .map(|_| ());
                        }
                        _ => {}
                    }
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
            couple: CoupleSessions::new(&policy),
            policy,
            friends_enabled,
            ..Self::default()
        })
    }

    pub fn set_unlock_all(&mut self, unlock_all: bool) {
        self.unlock_all = unlock_all;
        self.couple.set_unlock_all(unlock_all);
        self.guild.set_unlock_all(unlock_all);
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
        let _ = self
            .router
            .update_f5_service_channel(handle, Some(NonZeroU32::MIN));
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
        self.disconnect_session(session).map(|_| ())
    }

    /// Use this on the transport close path to emit the square leave event.
    pub fn disconnect_session(&mut self, session: ChocoChatSession) -> Result<Vec<C4Delivery>> {
        self.router.unregister_session(session)?;
        let player = session.player_id();
        self.sessions.remove(&player);
        self.guild.disconnect(player);
        self.couple.disconnect(player);
        self.guild_echoes.remove(&player);
        match self.plaza.as_mut() {
            // A known u16 slot always encodes. Preserve the legacy bridge
            // error type at the boundary if the invariant ever changes.
            Some(hub) => hub
                .disconnect(player)
                .map_err(|_| F5BridgeError::Accounts(accounts::Error::Storage)),
            None => Ok(Vec::new()),
        }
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
            Op::NoteEnqueue | Op::NoteDeliver | Op::NoteList | Op::NoteRead | Op::NoteDelete => {
                self.policy.note_inbox_cap.is_some()
            }
            Op::FriendRequest
            | Op::FriendAccept
            | Op::FriendRemove
            | Op::FriendList
            | Op::FriendRespond
            | Op::FriendCancel
            | Op::FriendBlock => self.friends_enabled,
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
            Cmd::FriendList => {
                let mut accepted = Vec::new();
                for id in store.list_friends(actor, now_utc)? {
                    match store.social_player(id, now_utc) {
                        Ok(player) => accepted.push(FriendPresence {
                            player,
                            online: self.live_peer(store, id, now_utc)?,
                        }),
                        Err(accounts::Error::InvalidCredentials) => {}
                        Err(error) => return Err(error.into()),
                    }
                }
                return Ok(Reply::Friends {
                    accepted,
                    pending: store.list_friend_requests(actor, now_utc)?,
                });
            }
            Cmd::FriendRespond { sender_id, accept } => {
                return Ok(Reply::FriendChanged(
                    store.respond_friend_request(actor, sender_id, accept, now_utc)?,
                ));
            }
            Cmd::FriendCancel { target_id } => {
                return Ok(Reply::FriendChanged(
                    store.cancel_friend_request(actor, target_id, now_utc)?,
                ));
            }
            Cmd::FriendBlock { target_id, block } => {
                let changed = if block {
                    store.block_player(actor, target_id, now_utc)?
                } else {
                    store.unblock_player(actor, target_id, now_utc)?
                };
                return Ok(Reply::FriendChanged(changed));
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
            Cmd::NoteList => {
                let mut visible = Vec::new();
                for note in self.mailboxes.get(&actor).into_iter().flatten() {
                    if note_visible(store, note, now_utc)? {
                        visible.push(note.clone());
                    }
                }
                return Ok(Reply::Notes(visible));
            }
            Cmd::NoteRead { note_id } => {
                let note = self
                    .mailboxes
                    .get_mut(&actor)
                    .and_then(|notes| notes.iter_mut().find(|note| note.note_id == note_id))
                    .ok_or(F5BridgeError::UnknownNote)?;
                if !note_visible(store, note, now_utc)? {
                    return Err(F5BridgeError::UnknownNote);
                }
                note.unread = false;
                return Ok(Reply::Note(note.clone()));
            }
            Cmd::NoteDelete { note_id } => {
                let notes = self
                    .mailboxes
                    .get_mut(&actor)
                    .ok_or(F5BridgeError::UnknownNote)?;
                let index = notes
                    .iter()
                    .position(|note| note.note_id == note_id)
                    .ok_or(F5BridgeError::UnknownNote)?;
                notes.remove(index);
                if notes.is_empty() {
                    self.mailboxes.remove(&actor);
                }
                return Ok(Reply::NoteDeleted);
            }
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
            .map(|note| note_visible(store, note, now_utc))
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

fn note_visible(store: &mut Store, note: &F5NoteRecord, now: i64) -> accounts::Result<bool> {
    match store.can_receive_public_chat(note.sender_id, note.recipient_id, now) {
        Err(accounts::Error::InvalidCredentials) => Ok(false),
        result => result,
    }
}

impl F5ChocoBridge {
    fn actor(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        now: i64,
        rate: bool,
    ) -> Result<Player> {
        let state = self
            .sessions
            .get_mut(&session.player_id())
            .filter(|state| state.handle == session)
            .ok_or(F5BridgeError::InvalidSession)?;
        if rate {
            state.admit(now)?;
        }
        store
            .inspect_session(&state.token, session.player_id(), now)
            .map_err(|error| match error {
                accounts::Error::InvalidSession | accounts::Error::InvalidCredentials => {
                    F5BridgeError::InvalidSession
                }
                _ => error.into(),
            })
    }

    fn live_peer(&self, store: &mut Store, player: i64, now: i64) -> Result<bool> {
        let Some(state) = self.sessions.get(&player) else {
            return Ok(false);
        };
        match store.inspect_session(&state.token, player, now) {
            Ok(_) => Ok(true),
            Err(accounts::Error::InvalidSession | accounts::Error::InvalidCredentials) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    fn named_peer(&self, store: &mut Store, name: &str, now: i64) -> C4Result<Player> {
        let peer = store
            .social_player_named(name, now)?
            .ok_or(C4Error::TargetUnavailable)?;
        if !self.live_peer(store, peer.player_id, now)? {
            return Err(C4Error::TargetUnavailable);
        }
        Ok(peer)
    }

    /// Attach configuration for one square. The owner retains the primary
    /// session handle while binding the separately authenticated square socket.
    pub fn configure_plaza(&mut self, config: PlazaConfig) -> C4Result<()> {
        if self.plaza.is_some() {
            return Err(C4Error::InvalidTransition);
        }
        self.plaza = Some(PlazaHub::new(config, &self.policy)?);
        Ok(())
    }

    pub fn enter_plaza(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        projection: PlazaProjection,
        body: &[u8],
        now: i64,
    ) -> C4Result<C4Delivery> {
        let player = self.actor(store, session, now, true)?;
        self.plaza
            .as_mut()
            .ok_or(C4Error::Disabled)?
            .enter(&player, projection, body)
    }

    pub fn plaza_stage_ready(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        now: i64,
    ) -> C4Result<C4Delivery> {
        let actor = self.actor(store, session, now, false)?;
        self.plaza
            .as_mut()
            .ok_or(C4Error::Disabled)?
            .stage_ready(actor.player_id)
    }

    pub fn dispatch_plaza(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        opcode: u32,
        body: &[u8],
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        let state = self
            .sessions
            .get(&session.player_id())
            .filter(|state| state.handle == session)
            .ok_or(F5BridgeError::InvalidSession)?;
        let player = store.inspect_live(&state.token, session.player_id(), now, true)?;
        self.plaza.as_mut().ok_or(C4Error::Disabled)?.dispatch(
            store,
            player.player_id,
            opcode,
            body,
            now,
        )
    }

    /// Release a failed or closed auxiliary route while keeping lobby login.
    pub fn disconnect_plaza(&mut self, session: ChocoChatSession) -> C4Result<Vec<C4Delivery>> {
        if !self
            .sessions
            .get(&session.player_id())
            .is_some_and(|state| state.handle == session)
        {
            return Err(F5BridgeError::InvalidSession.into());
        }
        self.plaza
            .as_mut()
            .ok_or(C4Error::Disabled)?
            .disconnect(session.player_id())
    }

    pub fn update_plaza_cosmetics(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        accessories: wire::SlotAccessoryPacket,
        pet: Option<wire::PetInfo>,
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        let actor = self.actor(store, session, now, false)?;
        self.plaza
            .as_mut()
            .ok_or(C4Error::Disabled)?
            .update_cosmetics(actor.player_id, accessories, pet)
    }

    pub fn plaza_occupant_zone(&self, player_id: i64) -> Option<&str> {
        self.plaza.as_ref()?.occupant_zone(player_id)
    }

    pub fn plaza_is_staged(&self, player_id: i64) -> bool {
        self.plaza
            .as_ref()
            .is_some_and(|hub| hub.is_staged(player_id))
    }

    pub fn enter_plaza_shop(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        let actor = self.actor(store, session, now, false)?;
        self.plaza
            .as_mut()
            .ok_or(C4Error::Disabled)?
            .enter_shop(actor.player_id)
    }

    pub fn dispatch_guild(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        opcode: u32,
        body: &[u8],
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        if !self.policy.guild_chat {
            return Err(C4Error::Disabled);
        }
        let command = C4GuildCommand::decode(opcode, body)?;
        let actor = self.actor(store, session, now, !command.is_read_only())?;
        let peer = match &command {
            C4GuildCommand::Invite(req) => Some(self.named_peer(store, &req.target_name, now)?),
            C4GuildCommand::Answer(wire::GuildInviteAnswer { accepted: true, .. }) => {
                let inviter = self
                    .guild
                    .inviter(actor.player_id, now)
                    .ok_or(C4Error::InvalidTransition)?;
                if !self.live_peer(store, inviter, now)? {
                    return Err(C4Error::TargetUnavailable);
                }
                None
            }
            _ => None,
        };
        let membership_changed = matches!(
            &command,
            C4GuildCommand::Create(_)
                | C4GuildCommand::SimpleCreate(_)
                | C4GuildCommand::Quit(_)
                | C4GuildCommand::EntryOrQuit632(_)
                | C4GuildCommand::MemberAction(_)
                | C4GuildCommand::Answer(wire::GuildInviteAnswer { accepted: true, .. })
        );
        let result = self
            .guild
            .dispatch(store, &actor, command, peer.as_ref(), now)?;
        if membership_changed {
            self.sync_guild(store, session, now)?;
            let handles: Vec<ChocoChatSession> = self.sessions.values().map(|s| s.handle).collect();
            for handle in handles {
                if handle != session {
                    let _ = self.sync_guild(store, handle, now);
                }
            }
        }
        Ok(result)
    }

    pub fn pending_guild_application(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        now: i64,
    ) -> C4Result<Option<i64>> {
        if !self.policy.guild_chat {
            return Err(C4Error::Disabled);
        }
        let player = self.actor(store, session, now, false)?.player_id;
        self.guild.application(store, player, now)
    }

    fn sync_guild(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        now: i64,
    ) -> Result<Option<i64>> {
        let guild = store
            .guild_for_player(session.player_id(), now)?
            .map(|(guild, _)| guild.id);
        self.router.update_guild_presence(session, guild)?;
        Ok(guild)
    }

    /// Open a one-shot object exchange. The client automatically echoes
    /// 730/sub4 as 763/sub5; transmitting 730 to every echo recipient would
    /// feed the dispatcher back into itself.
    pub fn begin_guild_chat_object(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        object: GuildChatObject,
        now: i64,
    ) -> C4Result<C4Delivery> {
        if !self.policy.guild_chat {
            return Err(C4Error::Disabled);
        }
        let actor = self.actor(store, session, now, true)?;
        let guild_id = self
            .sync_guild(store, session, now)?
            .ok_or(C4Error::InvalidTransition)?;
        let text = object.text()?;
        if text.is_empty()
            || text.len() > crate::accounts::CHAT_MAX_BYTES
            || text.chars().any(char::is_control)
        {
            return Err(C4Error::Wire);
        }
        wire::room_chat28_literal(&format!("{} : {text}", actor.display_name))?;
        if self
            .guild_echoes
            .get(&actor.player_id)
            .is_some_and(|pending| pending.expires > now)
        {
            return Err(C4Error::InvalidTransition);
        }
        let direction = GuildChatObjectDirection::ToClient;
        let packet = C4Delivery {
            recipient: actor.player_id,
            opcode: direction.opcode(),
            object_subtype: Some(direction.subtype()),
            body: object.encode()?,
            route: C4Route::Primary,
        };
        let expires = now.checked_add(10).ok_or(C4Error::InvalidTransition)?;
        self.guild_echoes.insert(
            actor.player_id,
            PendingGuildEcho {
                object,
                guild_id,
                expires,
            },
        );
        Ok(packet)
    }

    /// Consume the matching echo once, OR dispatch direct client Guild Chat
    /// (`C->S 763` `mode=200` `subtype=1`: `(str message, u32 client_guild_key)`).
    pub fn dispatch_guild_chat_object(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        mode: u32,
        subtype: u32,
        body: &[u8],
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        if !self.policy.guild_chat {
            return Err(C4Error::Disabled);
        }
        if mode == wire::OBJECT_PACKET_MODE && subtype == 1 {
            if body.len() < 7 {
                return Err(C4Error::InvalidTransition);
            }
            let message = wire::room_chat18(&body[..body.len() - 4])
                .map_err(|_| C4Error::InvalidTransition)?;
            return self.broadcast_live_guild_chat(store, session, &message, now);
        }
        let actor = self.actor(store, session, now, false)?;
        let dir = GuildChatObjectDirection::FromClient;
        let object = GuildChatObject::decode(dir, dir.opcode(), mode, subtype, body)?;
        let pending = self
            .guild_echoes
            .get(&actor.player_id)
            .filter(|pending| pending.expires > now && pending.object == object)
            .ok_or(C4Error::InvalidTransition)?;
        let guild_id = pending.guild_id;
        let message = object.text()?;
        let line = wire::room_chat28_literal(&format!("{} : {message}", actor.display_name))?;
        self.guild_echoes.remove(&actor.player_id);
        let (guild, members) = store
            .guild_for_player(actor.player_id, now)?
            .filter(|(guild, _)| guild.id == guild_id)
            .ok_or(C4Error::InvalidTransition)?;
        self.router
            .update_guild_presence(session, Some(guild.id))
            .map_err(F5BridgeError::from)?;
        for member in members {
            if let Some(state) = self.sessions.get(&member.player_id) {
                self.router
                    .update_guild_presence(state.handle, Some(guild.id))
                    .map_err(F5BridgeError::from)?;
            }
        }
        let F5BridgeReply::ChatRecipients(recipients) = self.dispatch(
            store,
            session,
            F5BridgeCommand::GuildChat { message: &message },
            now,
        )?
        else {
            unreachable!()
        };
        Ok(std::iter::once(session)
            .chain(recipients)
            .map(|recipient| {
                C4Delivery::packet(
                    recipient.player_id(),
                    wire::PlazaChatLine::OPCODE,
                    line.clone(),
                )
            })
            .collect())
    }

    /// Classic Guild Chat (`C->S 53` / `0x35`, `0xD4B84A`: `(u32 client_guild_key, str message)`),
    /// emitted by `CChatWnd` when `<Hội>` (`mode=2`) is selected and `CCHOCOMan::IsEnabled` is `0`.
    pub fn dispatch_classic_guild_chat_53(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        body: &[u8],
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        if !self.policy.guild_chat {
            return Err(C4Error::Disabled);
        }
        if body.len() < 7 {
            return Err(C4Error::InvalidTransition);
        }
        let message = wire::room_chat18(&body[4..]).map_err(|_| C4Error::InvalidTransition)?;
        self.broadcast_live_guild_chat(store, session, &message, now)
    }

    fn broadcast_live_guild_chat(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        message: &str,
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        let actor = self.actor(store, session, now, false)?;
        let trimmed = message.trim();
        if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
            return Ok(Vec::new());
        }
        let Some((guild, members)) = store.guild_for_player(actor.player_id, now)? else {
            let err_line = wire::room_chat28_literal("[Hội] Bạn hiện chưa tham gia Bang Hội nào.")?;
            return Ok(vec![C4Delivery::packet(
                actor.player_id,
                wire::PlazaChatLine::OPCODE,
                err_line,
            )]);
        };
        // Native `S->C 420` (`CChatMgr::OnGuildChat` at `0x00D40340`):
        // `(u32 guild_key, str "[Hội] <Sender> : <Message>", u8 is_master_gold, u8 0, u8 0)`
        // renders in gold (`is_master=1`) / purple (`is_master=0`) in both `Tất cả` and `Hội` tabs.
        let guild_key = u32::try_from(guild.id).map_err(|_| C4Error::InvalidTransition)?;
        let encoded_line =
            wire::text949x::encode(&format!("[Hội] {} : {trimmed}", actor.display_name))
                .map_err(|_| C4Error::Wire)?;
        let is_master = u8::from(guild.leader_player_id == actor.player_id);
        let mut native_guild_chat_420 =
            kr_wire::write_uint(u64::from(guild_key), kr_wire::Width::U32)
                .map_err(std::io::Error::other)?;
        native_guild_chat_420.extend(
            kr_wire::write_uint(encoded_line.len() as u64, kr_wire::Width::U16)
                .map_err(std::io::Error::other)?,
        );
        native_guild_chat_420.extend(wire::encode_bytes(&encoded_line)?);
        for flag in [is_master, 0u8, 0u8] {
            native_guild_chat_420.extend(
                kr_wire::write_uint(u64::from(flag), kr_wire::Width::U8)
                    .map_err(std::io::Error::other)?,
            );
        }
        self.router
            .update_guild_presence(session, Some(guild.id))
            .map_err(F5BridgeError::from)?;
        for member in &members {
            if let Some(state) = self.sessions.get(&member.player_id) {
                self.router
                    .update_guild_presence(state.handle, Some(guild.id))
                    .map_err(F5BridgeError::from)?;
            }
        }
        let F5BridgeReply::ChatRecipients(recipients) = self.dispatch(
            store,
            session,
            F5BridgeCommand::GuildChat { message: trimmed },
            now,
        )?
        else {
            unreachable!()
        };
        Ok(std::iter::once(session)
            .chain(recipients)
            .map(|recipient| {
                C4Delivery::packet(recipient.player_id(), 420, native_guild_chat_420.clone())
            })
            .collect())
    }

    pub fn is_social_chat_body18(body18: &[u8]) -> bool {
        wire::room_chat18(body18)
            .map(|t| Self::is_social_chat_text(&t))
            .unwrap_or(false)
    }

    pub fn is_social_chat_text(text: &str) -> bool {
        let trimmed = text.trim();
        let Some((&lead, tail)) = trimmed.as_bytes().split_first() else {
            return false;
        };
        if !matches!(lead, b'/' | b'!' | b'.') {
            return false;
        }
        for kw in [b"friend".as_slice(), b"note".as_slice(), b"mail".as_slice()] {
            if tail.len() >= kw.len()
                && tail[..kw.len()].eq_ignore_ascii_case(kw)
                && (tail.len() == kw.len() || tail[kw.len()].is_ascii_whitespace())
            {
                return true;
            }
        }
        false
    }

    pub fn execute_social_chat_command(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        raw_text: &str,
        now: i64,
    ) -> C4Result<(String, Vec<C4Delivery>)> {
        let actor = self.actor(store, session, now, false)?;
        let trimmed = raw_text.trim();
        let (cmd_raw, rest) = match trimmed.find(char::is_whitespace) {
            Some(idx) => (&trimmed[..idx], trimmed[idx..].trim()),
            None => (trimmed, ""),
        };
        let cmd = cmd_raw
            .trim_start_matches(['/', '!', '.'])
            .to_ascii_lowercase();
        let notice = |player_id: i64, msg: &str| -> C4Result<C4Delivery> {
            Ok(C4Delivery::packet(
                player_id,
                wire::PlazaChatLine::OPCODE,
                wire::room_chat28_literal(msg)?,
            ))
        };

        if cmd == "friend" {
            let (sub_raw, arg) = match rest.find(char::is_whitespace) {
                Some(idx) => (&rest[..idx], rest[idx..].trim()),
                None => (rest, ""),
            };
            let sub = sub_raw.to_ascii_lowercase();
            match sub.as_str() {
                "add" => {
                    if arg.is_empty() {
                        return Ok((
                            "friend_usage".into(),
                            vec![notice(
                                actor.player_id,
                                "[Bạn bè] Cú pháp: /friend add <tên>",
                            )?],
                        ));
                    }
                    let Some(target) = store.social_player_named(arg, now)? else {
                        return Ok((
                            "friend_not_found".into(),
                            vec![notice(
                                actor.player_id,
                                "[Bạn bè] Không tìm thấy người chơi.",
                            )?],
                        ));
                    };
                    let F5BridgeReply::FriendChanged(changed) = self.dispatch(
                        store,
                        session,
                        F5BridgeCommand::FriendRequest {
                            target_id: target.player_id,
                        },
                        now,
                    )?
                    else {
                        unreachable!()
                    };
                    let mut out = vec![notice(
                        actor.player_id,
                        &format!(
                            "[Bạn bè] Đã gửi lời mời kết bạn tới {} (changed={changed}).",
                            target.display_name
                        ),
                    )?];
                    if self.live_peer(store, target.player_id, now)? {
                        out.push(notice(
                            target.player_id,
                            &format!(
                                "[Bạn bè] {} đã gửi lời mời kết bạn! Gõ /friend accept {}",
                                actor.display_name, actor.display_name
                            ),
                        )?);
                    }
                    Ok(("friend_add".into(), out))
                }
                "accept" => {
                    if arg.is_empty() {
                        return Ok((
                            "friend_usage".into(),
                            vec![notice(
                                actor.player_id,
                                "[Bạn bè] Cú pháp: /friend accept <tên>",
                            )?],
                        ));
                    }
                    let Some(requester) = store.social_player_named(arg, now)? else {
                        return Ok((
                            "friend_not_found".into(),
                            vec![notice(
                                actor.player_id,
                                "[Bạn bè] Không tìm thấy người chơi.",
                            )?],
                        ));
                    };
                    let F5BridgeReply::FriendChanged(changed) = self.dispatch(
                        store,
                        session,
                        F5BridgeCommand::FriendAccept {
                            sender_id: requester.player_id,
                        },
                        now,
                    )?
                    else {
                        unreachable!()
                    };
                    let req_online = self.live_peer(store, requester.player_id, now)?;
                    let status_tag = if req_online { "Online" } else { "Offline" };
                    let mut out = vec![notice(
                        actor.player_id,
                        &format!(
                            "[Bạn bè] Đã kết bạn với {} [{status_tag}] (changed={changed}).",
                            requester.display_name
                        ),
                    )?];
                    if req_online {
                        out.push(notice(
                            requester.player_id,
                            &format!(
                                "[Bạn bè] {} đã đồng ý kết bạn! [Online]",
                                actor.display_name
                            ),
                        )?);
                    }
                    Ok(("friend_accept".into(), out))
                }
                _ => {
                    let F5BridgeReply::Friends { accepted, pending } =
                        self.dispatch(store, session, F5BridgeCommand::FriendList, now)?
                    else {
                        unreachable!()
                    };
                    let list_str = if accepted.is_empty() {
                        "Trống".to_owned()
                    } else {
                        accepted
                            .iter()
                            .map(|f| {
                                format!(
                                    "{}({})",
                                    f.player.display_name,
                                    if f.online { "Online" } else { "Offline" }
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    let out = vec![notice(
                        actor.player_id,
                        &format!(
                            "[Bạn bè] Danh sách ({}, chờ={}): {list_str}",
                            accepted.len(),
                            pending.len()
                        ),
                    )?];
                    Ok(("friend_list".into(), out))
                }
            }
        } else {
            let (sub_raw, arg) = match rest.find(char::is_whitespace) {
                Some(idx) => (&rest[..idx], rest[idx..].trim()),
                None => (rest, ""),
            };
            let sub = sub_raw.to_ascii_lowercase();
            match sub.as_str() {
                "send" => {
                    let (target_name, msg_body) = match arg.find(char::is_whitespace) {
                        Some(idx) => (&arg[..idx], arg[idx..].trim()),
                        None => (arg, ""),
                    };
                    if target_name.is_empty() || msg_body.is_empty() {
                        return Ok((
                            "note_usage".into(),
                            vec![notice(
                                actor.player_id,
                                "[Tin nhắn] Cú pháp: /note send <tên> <nội dung>",
                            )?],
                        ));
                    }
                    let Some(target) = store.social_player_named(target_name, now)? else {
                        return Ok((
                            "note_not_found".into(),
                            vec![notice(
                                actor.player_id,
                                "[Tin nhắn] Không tìm thấy người nhận.",
                            )?],
                        ));
                    };
                    let db_note_id =
                        store.social_send_note(actor.player_id, target.player_id, msg_body, now)?;
                    let _ = self.dispatch(
                        store,
                        session,
                        F5BridgeCommand::NoteEnqueue {
                            recipient_id: target.player_id,
                            message: msg_body,
                        },
                        now,
                    );
                    let mut out = vec![notice(
                        actor.player_id,
                        &format!(
                            "[Tin nhắn] Đã gửi lời nhắn #{} tới {}.",
                            db_note_id, target.display_name
                        ),
                    )?];
                    if self.live_peer(store, target.player_id, now)? {
                        out.push(notice(
                            target.player_id,
                            &format!(
                                "[Tin nhắn] Lời nhắn mới #{} từ {}: {}",
                                db_note_id, actor.display_name, msg_body
                            ),
                        )?);
                    }
                    Ok(("note_send".into(), out))
                }
                "read" => {
                    let wanted_id = if arg.is_empty() {
                        None
                    } else {
                        arg.parse::<i64>().ok()
                    };
                    match store.social_read_note(actor.player_id, wanted_id, now)? {
                        Some(row) => {
                            if let Ok(uid) = u64::try_from(row.id) {
                                let _ = self.dispatch(
                                    store,
                                    session,
                                    F5BridgeCommand::NoteRead { note_id: uid },
                                    now,
                                );
                            }
                            Ok((
                                "note_read".into(),
                                vec![notice(
                                    actor.player_id,
                                    &format!(
                                        "[Tin nhắn #{}] Từ {}: {}",
                                        row.id, row.sender_name, row.message
                                    ),
                                )?],
                            ))
                        }
                        None => Ok((
                            "note_empty".into(),
                            vec![notice(
                                actor.player_id,
                                "[Tin nhắn] Không có lời nhắn nào.",
                            )?],
                        )),
                    }
                }
                _ => {
                    let rows = store.social_list_notes(actor.player_id, now)?;
                    let unread_cnt = rows.iter().filter(|r| r.unread).count();
                    let summary = if rows.is_empty() {
                        "Hộp thư trống".to_owned()
                    } else {
                        rows.iter()
                            .take(3)
                            .map(|r| {
                                format!(
                                    "#{} từ {} ({})",
                                    r.id,
                                    r.sender_name,
                                    if r.unread { "Mới" } else { "Đã đọc" }
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    Ok((
                        "note_list".into(),
                        vec![notice(
                            actor.player_id,
                            &format!(
                                "[Tin nhắn] Tổng={}, chưa đọc={}: {summary}",
                                rows.len(),
                                unread_cnt
                            ),
                        )?],
                    ))
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_megaphone(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        opcode: u32,
        mode: u32,
        subtype: u32,
        body: &[u8],
        now: i64,
    ) -> C4Result<(Vec<C4Delivery>, Option<Vec<u8>>)> {
        if opcode == 259
            || (opcode == CHOCO_SEND_TYPE
                && mode == wire::OBJECT_PACKET_MODE
                && matches!(subtype, 4 | 6 | 7))
        {
            self.actor(store, session, now, false)?;
            return Ok((Vec::new(), None));
        }
        let mega_policy = self.policy.megaphone.ok_or(C4Error::Disabled)?;
        let (local_index, speaker_kind, color_a, color_b, requested_sys_id, raw_lines) =
            match opcode {
                CHOCO_SEND_TYPE => {
                    let cmd = ShoutObjectCommand::decode(mode, subtype, body)?;
                    (
                        cmd.local_index,
                        cmd.speaker_kind,
                        cmd.color_a,
                        cmd.color_b,
                        cmd.speaker_sys_id,
                        cmd.lines,
                    )
                }
                SpeakerClassic76::OPCODE => {
                    let cmd = SpeakerClassic76::decode(body)?;
                    (
                        cmd.local_index,
                        cmd.speaker_kind,
                        cmd.color_r,
                        cmd.color_g,
                        None,
                        cmd.lines,
                    )
                }
                _ => return Err(C4Error::Wire),
            };
        let actor = self.actor(store, session, now, false)?;
        let lines: Vec<String> = raw_lines
            .into_iter()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect();
        if lines.is_empty() {
            return Err(C4Error::Wire);
        }
        let full_text = lines.join(" ");
        if full_text.len() > crate::accounts::CHAT_MAX_BYTES
            || full_text.chars().any(char::is_control)
        {
            return Err(C4Error::Wire);
        }
        let scope = if mega_policy.global && (speaker_kind != 0 || !mega_policy.channel) {
            F5MegaphoneScope::Global
        } else if mega_policy.channel {
            F5MegaphoneScope::Channel
        } else {
            F5MegaphoneScope::Global
        };
        let recipients = self
            .router
            .route_f5(
                store,
                Some(session),
                F5ChatRoute::Megaphone(scope),
                F5Message::Utf8(&full_text),
                now,
            )
            .map_err(F5BridgeError::from)?;
        let consumed = match store.social_consume_megaphone(
            actor.player_id,
            requested_sys_id,
            self.unlock_all,
            now,
        ) {
            Ok(sys_id) => sys_id,
            Err(accounts::Error::InsufficientQuantity) => return Err(C4Error::InvalidTransition),
            Err(error) => return Err(error.into()),
        };

        let mut shout_lines = lines;
        let prefix = format!("{} : ", actor.display_name);
        if !shout_lines[0].starts_with(&prefix) {
            shout_lines[0] = format!("{prefix}{}", shout_lines[0]);
        }
        let shout_body = ShoutObjectCommand {
            local_index: 0,
            speaker_kind,
            color_a,
            color_b,
            speaker_sys_id: None,
            lines: shout_lines,
        }
        .encode()?;
        let banner_body = MegaphoneBanner74 {
            kind: speaker_kind,
            sender_name: actor.display_name.clone(),
            message: full_text.clone(),
        }
        .encode()?;
        let notice28 =
            wire::room_chat28_literal(&format!("[Loa] {} : {full_text}", actor.display_name))?;

        let mut deliveries = Vec::new();
        if let Some(sys_id) = consumed {
            let inv316 = Inventory316 {
                a: local_index,
                b: sys_id,
                c: 1,
                tail: InventoryTail(Vec::new()),
            }
            .encode()?;
            deliveries.push(C4Delivery::packet(
                actor.player_id,
                Inventory316::OPCODE,
                inv316,
            ));
        }
        let mut target_ids = BTreeSet::new();
        target_ids.insert(actor.player_id);
        for recipient in recipients {
            target_ids.insert(recipient.player_id());
        }
        for target_id in target_ids {
            deliveries.push(C4Delivery {
                recipient: target_id,
                opcode: ShoutObjectCommand::S2C_OPCODE,
                object_subtype: Some(ShoutObjectCommand::S2C_SUBTYPE),
                body: shout_body.clone(),
                route: C4Route::Primary,
            });
            deliveries.push(C4Delivery::packet(
                target_id,
                MegaphoneBanner74::OPCODE,
                banner_body.clone(),
            ));
        }
        Ok((deliveries, Some(notice28)))
    }

    pub fn dispatch_couple(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        opcode: u32,
        body: &[u8],
        now: i64,
    ) -> C4Result<Vec<C4Delivery>> {
        if !self.policy.couple {
            return Err(C4Error::Disabled);
        }
        let command = C4CoupleCommand::decode(opcode, body)?;
        let player = self.actor(store, session, now, !command.is_read_only())?;
        let peer = match &command {
            C4CoupleCommand::Propose(req) => Some(self.named_peer(store, &req.target, now)?),
            C4CoupleCommand::FreePropose(req) => Some(self.named_peer(store, &req.target, now)?),
            C4CoupleCommand::Answer(wire::CoupleAnswer { accepted: true, .. }) => {
                let proposer = self
                    .couple
                    .proposer(player.player_id, now)
                    .ok_or(C4Error::InvalidTransition)?;
                if !self.live_peer(store, proposer, now)? {
                    return Err(C4Error::TargetUnavailable);
                }
                None
            }
            _ => None,
        };
        self.couple
            .dispatch(store, &player, command, peer.as_ref(), now)
    }

    pub fn grant_couple_ring(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        grant: CoupleRingGrant,
        now: i64,
    ) -> C4Result<()> {
        if !self.policy.couple {
            return Err(C4Error::Disabled);
        }
        let player = self.actor(store, session, now, false)?.player_id;
        self.couple.grant(store, player, grant, now)
    }

    pub fn couple_status(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        now: i64,
    ) -> C4Result<C4Delivery> {
        if !self.policy.couple {
            return Err(C4Error::Disabled);
        }
        let player = self.actor(store, session, now, false)?.player_id;
        self.couple.status(store, player, now)
    }

    pub fn prompt_couple_ring_name(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        prompt: wire::CoupleRingPrompt,
        now: i64,
    ) -> C4Result<C4Delivery> {
        if !self.policy.couple {
            return Err(C4Error::Disabled);
        }
        let player = self.actor(store, session, now, false)?.player_id;
        self.couple.prompt_ring(store, player, prompt, now)
    }

    pub fn couple_ring_name(
        &mut self,
        store: &mut Store,
        session: ChocoChatSession,
        now: i64,
    ) -> C4Result<Option<&str>> {
        if !self.policy.couple {
            return Err(C4Error::Disabled);
        }
        let player = self.actor(store, session, now, false)?.player_id;
        self.couple.ring_name(store, player, now)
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
