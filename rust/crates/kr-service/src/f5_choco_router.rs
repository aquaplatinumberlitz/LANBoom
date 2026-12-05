//! Quy tắc nội bộ (design) cho CHOCO, Messenger và Plaza, không dùng socket
//! hoặc kho tài khoản. Caller chịu trách nhiệm xác thực actor, phân giải đích
//! và áp dụng chính sách chặn, mute và rate limit trước khi gọi router.
//!
//! KR 00967: #849, #866 và #889 xác nhận dispatcher, layout tĩnh và một số
//! system ID. Chúng chưa xác nhận framing, hướng của từng subtype, ACK/lỗi
//! hoặc nghĩa của các opcode Plaza. Các lệnh và kết quả dưới đây là kiểu
//! nội bộ; không có ánh xạ số hay codec suy ra từ các candidate đó.

use crate::{
    accounts::{CHAT_MAX_BYTES, FRIEND_CAP, FRIEND_REQUEST_CAP, GUILD_MEMBER_CAP},
    choco_chat::{CHAT_PLAYER_CAP, F5PlazaZone, F5SocialPolicy},
};
use std::collections::{BTreeMap, BTreeSet};

// Cùng trần với F5SocialPolicy; giới hạn cấu hình có thể thấp hơn.
const MAX_NOTE_INBOX: u16 = 100;

/// Lệnh đã được phân giải sang identity nội bộ. Chuỗi là văn bản trong
/// service, không phải chuỗi ANSI của CHOCO hay UTF-16LE của Messenger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F5ChocoCommand<'a> {
    Whisper { target: i64, text: &'a str },
    FriendAdd { target: i64 },
    FriendList,
    FriendAccept { requester: i64 },
    FriendRemove { target: i64 },
    GuildChat { text: &'a str },
    GuildList,
    NoteSend { target: i64, text: &'a str },
    NoteList,
    NoteRead { id: u64 },
    NoteDelete { id: u64 },
    PlazaEnter { zone: F5PlazaZone },
    PlazaLeave,
    PlazaList { zone: F5PlazaZone },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct F5ChocoNote {
    pub id: u64,
    pub sender: i64,
    pub text: String,
    pub unread: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum F5ChocoReply {
    Applied,
    Chat {
        sender: i64,
        recipients: Vec<i64>,
        text: String,
    },
    Friends {
        accepted: Vec<i64>,
        incoming: Vec<i64>,
        outgoing: Vec<i64>,
    },
    GuildRoster {
        guild_id: i64,
        members: Vec<i64>,
    },
    NoteSent {
        id: u64,
    },
    Notes(Vec<F5ChocoNote>),
    Note(F5ChocoNote),
    PlazaRoster {
        zone: F5PlazaZone,
        occupants: Vec<i64>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum F5ChocoRouterError {
    InvalidPolicy,
    InvalidPlayer,
    UnknownPlayer,
    AlreadyKnown,
    PlayerCapacity,
    ActorOffline,
    Disabled,
    TargetUnavailable,
    InvalidText,
    FriendConflict,
    FriendCapacity,
    RequestCapacity,
    NoFriendRequest,
    NotFriends,
    InvalidGuild,
    NoGuild,
    GuildCapacity,
    InboxFull,
    NoteIdExhausted,
    UnknownNote,
    AlreadyInPlaza,
    NotInPlaza,
    PlazaFull,
}

use F5ChocoRouterError as Error;
type Result<T> = std::result::Result<T, F5ChocoRouterError>;

#[derive(Default)]
struct Player {
    online: bool,
    guild: Option<i64>,
    plaza: Option<F5PlazaZone>,
    friends: BTreeSet<i64>,
    outgoing: BTreeSet<i64>,
    inbox: BTreeMap<u64, F5ChocoNote>,
}

/// Trạng thái trong bộ nhớ, do một owner quản lý. Tài khoản đã biết giữ
/// quan hệ và inbox khi offline; Plaza chỉ giữ người chơi đang online.
/// Roster luôn sắp xếp theo player ID và inbox theo note ID.
#[derive(Default)]
pub struct F5ChocoRouter {
    policy: F5SocialPolicy,
    players: BTreeMap<i64, Player>,
    last_note_id: u64,
}

impl F5ChocoRouter {
    /// Dùng các mục whisper, guild_chat, note_inbox_cap và max_occupants
    /// trong policy. Bạn bè dùng trần Schema 9; chỗ ngồi nằm ngoài router.
    pub fn new(policy: F5SocialPolicy) -> Result<Self> {
        if policy
            .note_inbox_cap
            .is_some_and(|cap| cap.get() > MAX_NOTE_INBOX)
            || policy
                .plaza_zones
                .values()
                .any(|limits| usize::from(limits.max_occupants.get()) > CHAT_PLAYER_CAP)
        {
            return Err(Error::InvalidPolicy);
        }
        Ok(Self {
            policy,
            ..Self::default()
        })
    }

    /// Chỉ owner được thêm identity. Tài khoản mới bắt đầu offline.
    pub fn register_player(&mut self, id: i64) -> Result<()> {
        if id <= 0 {
            return Err(Error::InvalidPlayer);
        }
        if self.players.contains_key(&id) {
            return Err(Error::AlreadyKnown);
        }
        if self.players.len() >= CHAT_PLAYER_CAP {
            return Err(Error::PlayerCapacity);
        }
        self.players.insert(id, Player::default());
        Ok(())
    }

    /// Owner gọi khi kết nối đã xác thực hoặc khi mất kết nối.
    pub fn set_online(&mut self, id: i64, online: bool) -> Result<()> {
        let player = self.player_mut(id)?;
        player.online = online;
        if !online {
            player.plaza = None;
        }
        Ok(())
    }

    /// Chỉ owner được đặt membership từ roster có thẩm quyền.
    pub fn set_guild(&mut self, id: i64, guild: Option<i64>) -> Result<()> {
        let player = self.players.get(&id).ok_or(Error::UnknownPlayer)?;
        if let Some(guild_id) = guild {
            if guild_id <= 0 {
                return Err(Error::InvalidGuild);
            }
            if player.guild != guild
                && self.guild_members(guild_id).count() >= GUILD_MEMBER_CAP as usize
            {
                return Err(Error::GuildCapacity);
            }
        }
        self.player_mut(id)?.guild = guild;
        Ok(())
    }

    /// Actor phải do caller lấy từ kết nối đã xác thực. Reply là quyết định
    /// cho lần gọi hiện tại và không cấp quyền gửi cho lần gọi tiếp theo.
    pub fn route(&mut self, actor: i64, command: F5ChocoCommand<'_>) -> Result<F5ChocoReply> {
        use F5ChocoCommand::*;
        use F5ChocoReply as Reply;

        let player = self.players.get(&actor).ok_or(Error::UnknownPlayer)?;
        if !player.online {
            return Err(Error::ActorOffline);
        }
        match command {
            Whisper { target, text } => {
                if !self.policy.whisper {
                    return Err(Error::Disabled);
                }
                if !self.target(actor, target)?.online {
                    return Err(Error::TargetUnavailable);
                }
                chat_reply(actor, vec![target], text)
            }
            FriendAdd { target } => {
                self.friend_add(actor, target)?;
                Ok(Reply::Applied)
            }
            FriendAccept { requester } => {
                self.friend_accept(actor, requester)?;
                Ok(Reply::Applied)
            }
            FriendRemove { target } => {
                self.target(actor, target)?;
                if !self.player_mut(actor)?.friends.remove(&target) {
                    return Err(Error::NotFriends);
                }
                self.player_mut(target)?.friends.remove(&actor);
                Ok(Reply::Applied)
            }
            FriendList => Ok(Reply::Friends {
                accepted: player.friends.iter().copied().collect(),
                incoming: self.incoming(actor).collect(),
                outgoing: player.outgoing.iter().copied().collect(),
            }),
            GuildChat { text } => {
                if !self.policy.guild_chat {
                    return Err(Error::Disabled);
                }
                let guild_id = player.guild.ok_or(Error::NoGuild)?;
                let recipients = self
                    .guild_members(guild_id)
                    .filter_map(|(id, member)| (id != actor && member.online).then_some(id))
                    .collect();
                chat_reply(actor, recipients, text)
            }
            GuildList => {
                let guild_id = player.guild.ok_or(Error::NoGuild)?;
                Ok(Reply::GuildRoster {
                    guild_id,
                    members: self.guild_members(guild_id).map(|(id, _)| id).collect(),
                })
            }
            NoteSend { target, text } => self.note_send(actor, target, text),
            NoteList => {
                self.note_cap()?;
                Ok(Reply::Notes(player.inbox.values().cloned().collect()))
            }
            NoteRead { id } => {
                self.note_cap()?;
                let note = self
                    .player_mut(actor)?
                    .inbox
                    .get_mut(&id)
                    .ok_or(Error::UnknownNote)?;
                note.unread = false;
                Ok(Reply::Note(note.clone()))
            }
            NoteDelete { id } => {
                self.note_cap()?;
                self.player_mut(actor)?
                    .inbox
                    .remove(&id)
                    .ok_or(Error::UnknownNote)?;
                Ok(Reply::Applied)
            }
            PlazaEnter { zone } => {
                let cap = self.plaza_cap(zone)?;
                if player.plaza.is_some() {
                    return Err(Error::AlreadyInPlaza);
                }
                if self.plaza_occupants(zone).count() >= cap {
                    return Err(Error::PlazaFull);
                }
                self.player_mut(actor)?.plaza = Some(zone);
                Ok(Reply::Applied)
            }
            PlazaLeave => {
                if self.player_mut(actor)?.plaza.take().is_none() {
                    return Err(Error::NotInPlaza);
                }
                Ok(Reply::Applied)
            }
            PlazaList { zone } => {
                self.plaza_cap(zone)?;
                Ok(Reply::PlazaRoster {
                    zone,
                    occupants: self.plaza_occupants(zone).collect(),
                })
            }
        }
    }

    fn player_mut(&mut self, id: i64) -> Result<&mut Player> {
        self.players.get_mut(&id).ok_or(Error::UnknownPlayer)
    }

    fn target(&self, actor: i64, target: i64) -> Result<&Player> {
        if actor == target {
            return Err(Error::TargetUnavailable);
        }
        self.players.get(&target).ok_or(Error::TargetUnavailable)
    }

    fn incoming(&self, recipient: i64) -> impl Iterator<Item = i64> + '_ {
        self.players
            .iter()
            .filter_map(move |(&id, player)| player.outgoing.contains(&recipient).then_some(id))
    }

    fn friend_add(&mut self, actor: i64, target: i64) -> Result<()> {
        let peer = self.target(actor, target)?;
        let sender = &self.players[&actor];
        if sender.friends.contains(&target)
            || sender.outgoing.contains(&target)
            || peer.outgoing.contains(&actor)
        {
            return Err(Error::FriendConflict);
        }
        check_friend_capacity(sender, peer)?;
        if sender.outgoing.len() >= FRIEND_REQUEST_CAP as usize
            || self.incoming(target).count() >= FRIEND_REQUEST_CAP as usize
        {
            return Err(Error::RequestCapacity);
        }
        self.player_mut(actor)?.outgoing.insert(target);
        Ok(())
    }

    fn friend_accept(&mut self, actor: i64, requester: i64) -> Result<()> {
        let peer = self.target(actor, requester)?;
        if !peer.outgoing.contains(&actor) {
            return Err(Error::NoFriendRequest);
        }
        check_friend_capacity(&self.players[&actor], peer)?;
        let peer = self.player_mut(requester)?;
        peer.outgoing.remove(&actor);
        peer.friends.insert(actor);
        self.player_mut(actor)?.friends.insert(requester);
        Ok(())
    }

    fn guild_members(&self, guild_id: i64) -> impl Iterator<Item = (i64, &Player)> + '_ {
        self.players.iter().filter_map(move |(&id, player)| {
            (player.guild == Some(guild_id)).then_some((id, player))
        })
    }

    fn note_cap(&self) -> Result<usize> {
        self.policy
            .note_inbox_cap
            .map(|cap| usize::from(cap.get()))
            .ok_or(Error::Disabled)
    }

    fn note_send(&mut self, actor: i64, target: i64, text: &str) -> Result<F5ChocoReply> {
        let cap = self.note_cap()?;
        let recipient = self.target(actor, target)?;
        validate_text(text)?;
        if recipient.inbox.len() >= cap {
            return Err(Error::InboxFull);
        }
        let id = self
            .last_note_id
            .checked_add(1)
            .ok_or(Error::NoteIdExhausted)?;
        self.player_mut(target)?.inbox.insert(
            id,
            F5ChocoNote {
                id,
                sender: actor,
                text: text.to_owned(),
                unread: true,
            },
        );
        self.last_note_id = id;
        Ok(F5ChocoReply::NoteSent { id })
    }

    fn plaza_cap(&self, zone: F5PlazaZone) -> Result<usize> {
        self.policy
            .plaza_zones
            .get(&zone)
            .map(|limits| usize::from(limits.max_occupants.get()))
            .ok_or(Error::Disabled)
    }

    fn plaza_occupants(&self, zone: F5PlazaZone) -> impl Iterator<Item = i64> + '_ {
        self.players
            .iter()
            .filter_map(move |(&id, player)| (player.plaza == Some(zone)).then_some(id))
    }
}

fn check_friend_capacity(a: &Player, b: &Player) -> Result<()> {
    if a.friends.len().max(b.friends.len()) >= FRIEND_CAP as usize {
        return Err(Error::FriendCapacity);
    }
    Ok(())
}

fn validate_text(text: &str) -> Result<()> {
    if text.len() > CHAT_MAX_BYTES || text.trim().is_empty() || text.chars().any(char::is_control) {
        return Err(Error::InvalidText);
    }
    Ok(())
}

fn chat_reply(sender: i64, recipients: Vec<i64>, text: &str) -> Result<F5ChocoReply> {
    validate_text(text)?;
    Ok(F5ChocoReply::Chat {
        sender,
        recipients,
        text: text.to_owned(),
    })
}

/// VA tĩnh của handler S→C tại CLobbySquareStage::OnPacket (0x82A530,
/// #866). Chỉ trả các case đã đo trong 496..644. Tra cứu này không cấp
/// quyền nhận/gửi opcode hoặc gán nghĩa cho payload của Plaza.
pub fn plaza_dispatch_anchor(opcode: u16) -> Option<u32> {
    Some(match opcode {
        496 => 0x82DA60,
        498 => 0x82F6B0,
        499 => 0x830430,
        500 => 0x830520,
        501 => 0x830640,
        502 => 0x8307C0,
        503 => 0x8308B0,
        504 => 0x831380,
        505 => 0x8313D0,
        506 => 0x831760,
        507 => 0x831890,
        508 => 0x831B80,
        509 => 0x831F10,
        510 => 0x8321E0,
        511 => 0x8323A0,
        512 => 0x832510,
        513 => 0x832680,
        514 => 0x8326F0,
        515 => 0x832810,
        516 => 0x832B30,
        517 => 0x832C20,
        518 => 0x833590,
        521 => 0x831CB0,
        522 => 0x831B90,
        525 => 0x82DE80,
        643 => 0x83C840,
        644 => 0x82F6F0,
        _ => return None,
    })
}

mod live_couple;
mod live_guild;
mod live_plaza;

pub use live_couple::CoupleRingGrant;
pub(crate) use live_couple::CoupleSessions;
pub(crate) use live_guild::GuildSessions;
pub use live_plaza::{PlazaConfig, PlazaHub, PlazaProjection};

/// A body and its route, ready for the transport to frame and sequence.
/// The owner resolves the recipient only against its current registrations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct C4Delivery {
    pub route: C4Route,
    pub recipient: i64,
    pub opcode: u32,
    pub object_subtype: Option<u32>,
    pub body: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum C4Route {
    Primary,
    Square,
}

impl C4Delivery {
    pub(crate) fn packet(recipient: i64, opcode: u32, body: Vec<u8>) -> Self {
        Self {
            recipient,
            opcode,
            object_subtype: None,
            body,
            route: C4Route::Primary,
        }
    }

    pub(crate) fn square(recipient: i64, opcode: u32, body: Vec<u8>) -> Self {
        Self {
            route: C4Route::Square,
            ..Self::packet(recipient, opcode, body)
        }
    }

    pub fn encode(&self, sequence: u32) -> std::result::Result<Vec<u8>, kr_wire::CodecError> {
        match self.object_subtype {
            Some(subtype) => {
                kr_wire::kr00967::encode_object(self.opcode, subtype, &self.body, sequence)
            }
            None => kr_wire::kr00967::encode(self.opcode, &self.body, sequence),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum C4Error {
    Wire,
    Disabled,
    InvalidTransition,
    Full,
    TargetUnavailable,
    Accounts(crate::accounts::Error),
    Bridge(crate::f5_choco_bridge::F5BridgeError),
}

impl From<std::io::Error> for C4Error {
    fn from(_: std::io::Error) -> Self {
        Self::Wire
    }
}

impl From<crate::accounts::Error> for C4Error {
    fn from(error: crate::accounts::Error) -> Self {
        Self::Accounts(error)
    }
}

impl From<crate::f5_choco_bridge::F5BridgeError> for C4Error {
    fn from(error: crate::f5_choco_bridge::F5BridgeError) -> Self {
        Self::Bridge(error)
    }
}

pub type C4Result<T> = std::result::Result<T, C4Error>;

/// Body decoding happens before a service transition. The transport chooses
/// this dispatch only for authenticated C4 traffic; 18 also exists in rooms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum C4GuildCommand {
    Check(kr_wire::kr00967::GuildNameCheck),
    Create(kr_wire::kr00967::GuildCreate),
    SimpleCreate(kr_wire::kr00967::GuildSimpleCreate),
    Overview(kr_wire::kr00967::GuildOverviewRequest),
    Detail(kr_wire::kr00967::GuildDetailRequest),
    Browse(kr_wire::kr00967::GuildBrowseRequest),
    KeywordSearch(kr_wire::kr00967::GuildKeywordSearchRequest),
    Page(kr_wire::kr00967::GuildPageRequest),
    ControlMembers(kr_wire::kr00967::GuildControlMembersRequest),
    Search(kr_wire::kr00967::GuildSearchRequest),
    Applicants(kr_wire::kr00967::GuildApplicantsRequest),
    BbsPage(kr_wire::kr00967::GuildBbsPageRequest),
    NoticeList(kr_wire::kr00967::GuildNoticeListRequest),
    Post(kr_wire::kr00967::GuildPostCommand),
    MemberAction(kr_wire::kr00967::GuildMemberAction),
    UpdateSettings(kr_wire::kr00967::GuildUpdateSettings),
    Invite(kr_wire::kr00967::GuildInviteRequest),
    Answer(kr_wire::kr00967::GuildInviteAnswer),
    Join(kr_wire::kr00967::GuildJoin),
    Quit(kr_wire::kr00967::GuildQuit),
    EntryOrQuit632(kr_wire::kr00967::GuildEntryOrQuit632),
    Cancel(kr_wire::kr00967::GuildCancelJoin),
    Mark(kr_wire::kr00967::GuildMarkRequest),
    MarkReady567,
    Rename(kr_wire::kr00967::GuildRenameRequest),
}

impl C4GuildCommand {
    pub fn decode(opcode: u32, body: &[u8]) -> C4Result<Self> {
        use kr_wire::kr00967 as w;
        Ok(match opcode {
            w::GuildNameCheck::OPCODE => Self::Check(w::GuildNameCheck::decode(body)?),
            w::GuildCreate::OPCODE => Self::Create(w::GuildCreate::decode(body)?),
            w::GuildSimpleCreate::OPCODE => Self::SimpleCreate(w::GuildSimpleCreate::decode(body)?),
            w::GuildOverviewRequest::OPCODE => {
                Self::Overview(w::GuildOverviewRequest::decode(body)?)
            }
            w::GuildDetailRequest::OPCODE => Self::Detail(w::GuildDetailRequest::decode(body)?),
            w::GuildBrowseRequest::OPCODE => Self::Browse(w::GuildBrowseRequest::decode(body)?),
            w::GuildKeywordSearchRequest::OPCODE => {
                Self::KeywordSearch(w::GuildKeywordSearchRequest::decode(body)?)
            }
            w::GuildPageRequest::OPCODE => Self::Page(w::GuildPageRequest::decode(body)?),
            w::GuildControlMembersRequest::OPCODE => {
                Self::ControlMembers(w::GuildControlMembersRequest::decode(body)?)
            }
            w::GuildSearchRequest::OPCODE => Self::Search(w::GuildSearchRequest::decode(body)?),
            w::GuildApplicantsRequest::OPCODE => {
                Self::Applicants(w::GuildApplicantsRequest::decode(body)?)
            }
            w::GuildBbsPageRequest::OPCODE => Self::BbsPage(w::GuildBbsPageRequest::decode(body)?),
            w::GuildNoticeListRequest::OPCODE => {
                Self::NoticeList(w::GuildNoticeListRequest::decode(body)?)
            }
            w::GuildPostCommand::OPCODE => Self::Post(w::GuildPostCommand::decode(body)?),
            w::GuildMemberAction::OPCODE => Self::MemberAction(w::GuildMemberAction::decode(body)?),
            w::GuildUpdateSettings::OPCODE => {
                Self::UpdateSettings(w::GuildUpdateSettings::decode(body)?)
            }
            w::GuildInviteRequest::OPCODE => Self::Invite(w::GuildInviteRequest::decode(body)?),
            w::GuildInviteAnswer::OPCODE => Self::Answer(w::GuildInviteAnswer::decode(body)?),
            w::GuildJoin::OPCODE => Self::Join(w::GuildJoin::decode(body)?),
            w::GuildQuit::OPCODE => Self::Quit(w::GuildQuit::decode(body)?),
            w::GuildEntryOrQuit632::OPCODE => {
                Self::EntryOrQuit632(w::GuildEntryOrQuit632::decode(body)?)
            }
            w::GuildCancelJoin::OPCODE => Self::Cancel(w::GuildCancelJoin::decode(body)?),
            w::GuildMarkRequest::OPCODE => Self::Mark(w::GuildMarkRequest::decode(body)?),
            567 if body.is_empty() => Self::MarkReady567,
            w::GuildRenameRequest::OPCODE => Self::Rename(w::GuildRenameRequest::decode(body)?),
            _ => return Err(C4Error::Wire),
        })
    }

    pub const fn is_read_only(&self) -> bool {
        matches!(
            self,
            Self::Overview(_)
                | Self::Detail(_)
                | Self::Browse(_)
                | Self::KeywordSearch(_)
                | Self::Page(_)
                | Self::ControlMembers(_)
                | Self::Search(_)
                | Self::Applicants(_)
                | Self::BbsPage(_)
                | Self::NoticeList(_)
                | Self::MarkReady567
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum C4CoupleCommand {
    InfoQuery(kr_wire::kr00967::CoupleInfoQuery537),
    Memo(kr_wire::kr00967::CoupleRingMemo539),
    SubAction540(kr_wire::kr00967::CoupleSubAction540),
    FreePropose(kr_wire::kr00967::CoupleFreePropose550),
    Propose(kr_wire::kr00967::CouplePropose),
    RingName(kr_wire::kr00967::CoupleRingName),
    Answer(kr_wire::kr00967::CoupleAnswer),
    Action554(kr_wire::kr00967::CoupleAction554),
    UpgradeRing(kr_wire::kr00967::CoupleUpgradeRing556),
    OneTimeReq(kr_wire::kr00967::CoupleOneTimeReq557),
    OneTimeRes(kr_wire::kr00967::CoupleOneTimeRes558),
    Breakup(kr_wire::kr00967::CoupleBreakup),
    EventReq(kr_wire::kr00967::CoupleEventReq560),
    EventRes(kr_wire::kr00967::CoupleEventRes561),
    PostBreakup519(kr_wire::kr00967::CouplePostBreakup519),
    Days670(kr_wire::kr00967::CoupleDaysRequest670),
}

impl C4CoupleCommand {
    pub fn decode(opcode: u32, body: &[u8]) -> C4Result<Self> {
        use kr_wire::kr00967 as w;
        Ok(match opcode {
            w::CoupleInfoQuery537::OPCODE => Self::InfoQuery(w::CoupleInfoQuery537::decode(body)?),
            w::CoupleRingMemo539::OPCODE => Self::Memo(w::CoupleRingMemo539::decode(body)?),
            w::CoupleSubAction540::OPCODE => {
                Self::SubAction540(w::CoupleSubAction540::decode(body)?)
            }
            w::CoupleFreePropose550::OPCODE => {
                Self::FreePropose(w::CoupleFreePropose550::decode(body)?)
            }
            w::CouplePropose::OPCODE => Self::Propose(w::CouplePropose::decode(body)?),
            w::CoupleRingName::OPCODE => Self::RingName(w::CoupleRingName::decode(body)?),
            w::CoupleAnswer::OPCODE => Self::Answer(w::CoupleAnswer::decode(body)?),
            w::CoupleAction554::OPCODE => Self::Action554(w::CoupleAction554::decode(body)?),
            w::CoupleUpgradeRing556::OPCODE => {
                Self::UpgradeRing(w::CoupleUpgradeRing556::decode(body)?)
            }
            w::CoupleOneTimeReq557::OPCODE => {
                Self::OneTimeReq(w::CoupleOneTimeReq557::decode(body)?)
            }
            w::CoupleOneTimeRes558::OPCODE => {
                Self::OneTimeRes(w::CoupleOneTimeRes558::decode(body)?)
            }
            w::CoupleBreakup::OPCODE => Self::Breakup(w::CoupleBreakup::decode(body)?),
            w::CoupleEventReq560::OPCODE => Self::EventReq(w::CoupleEventReq560::decode(body)?),
            w::CoupleEventRes561::OPCODE => Self::EventRes(w::CoupleEventRes561::decode(body)?),
            w::CouplePostBreakup519::OPCODE => {
                Self::PostBreakup519(w::CouplePostBreakup519::decode(body)?)
            }
            w::CoupleDaysRequest670::OPCODE => {
                Self::Days670(w::CoupleDaysRequest670::decode(body)?)
            }
            _ => return Err(C4Error::Wire),
        })
    }

    pub const fn is_read_only(&self) -> bool {
        matches!(
            self,
            Self::InfoQuery(_) | Self::PostBreakup519(_) | Self::Days670(_)
        )
    }
}
