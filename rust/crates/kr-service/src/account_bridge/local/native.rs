//! Bounded native login/channel exchange inside an already owned transport.
//! No listener is opened here. TLS admission is a separate required layer.
use super::{Cancel, LocalAuthority, LocalSession};
use kr_wire::{
    FRAME_OVERHEAD, HEADER_LEN, MAX_FRAME_LEN, Width, kr00967::AccountTemplate, write_uint,
};
use std::{
    collections::BTreeMap,
    io,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

const DEFAULT_PAYLOAD_LIMIT: usize = 512;

/// No Debug or serialization: even obfuscated credential bytes are secrets.
pub struct Input {
    pub opcode: u32,
    mode: u32,
    subtype: u32,
    payload: Zeroizing<Vec<u8>>,
}
impl Input {
    pub(crate) fn mode(&self) -> u32 {
        self.mode
    }
    pub(crate) fn subtype(&self) -> u32 {
        self.subtype
    }
    pub(crate) fn body(&self) -> &[u8] {
        &self.payload
    }
    pub(crate) fn payload_len(&self) -> usize {
        self.payload.len()
    }
    pub(crate) fn lobby_ready(&self) -> bool {
        self.opcode == 67 && self.payload.as_slice() == write_uint(0, Width::U16).expect("zero u16")
    }
    pub fn new(opcode: u32, payload: Zeroizing<Vec<u8>>) -> io::Result<Self> {
        if payload.len() > DEFAULT_PAYLOAD_LIMIT {
            return Err(io::Error::other("native input bound"));
        }
        Ok(Self {
            opcode,
            mode: 0,
            subtype: u32::MAX,
            payload,
        })
    }
}

/// Secret-owning reader. CRC failure also erases the decrypted allocation;
/// the general diagnostic Packet/Receiver types are not used for passwords.
pub async fn read<S: AsyncRead + Unpin>(stream: &mut S, sequence: &mut u32) -> io::Result<Input> {
    read_with_payload_limit(stream, sequence, |_| None).await
}

pub(crate) async fn read_with_payload_limit<S: AsyncRead + Unpin>(
    stream: &mut S,
    sequence: &mut u32,
    payload_limit: impl FnOnce(u32) -> Option<usize>,
) -> io::Result<Input> {
    // Idle lifetime belongs to the transport/DB owner. Once a frame starts,
    // its remaining bytes must still arrive within the bounded frame deadline.
    let mut frame = Zeroizing::new(vec![0; HEADER_LEN]);
    stream.read_exact(&mut frame[..1]).await?;
    tokio::time::timeout(Duration::from_secs(2), async {
        stream.read_exact(&mut frame[1..]).await?;
        let mode = u32::from_le_bytes(frame[1..5].try_into().expect("fixed header"));
        let opcode = u32::from_le_bytes(frame[5..9].try_into().expect("fixed header"));
        let subtype = u32::from_le_bytes(frame[9..13].try_into().expect("fixed header"));
        let size = u32::from_le_bytes(frame[13..17].try_into().expect("fixed header")) as usize;
        let limit = payload_limit(opcode)
            .unwrap_or(DEFAULT_PAYLOAD_LIMIT)
            .min(MAX_FRAME_LEN - FRAME_OVERHEAD);
        if size > limit {
            return Err(io::Error::other("native frame bound"));
        }
        frame.resize(HEADER_LEN + size + 1, 0);
        stream.read_exact(&mut frame[HEADER_LEN..]).await?;
        let payload = Zeroizing::new(kr_wire::crypt(
            &frame[HEADER_LEN..frame.len() - 1],
            *sequence,
            true,
        ));
        if kr_wire::crc8(*sequence, &payload) != frame[frame.len() - 1] {
            return Err(io::Error::other("native checksum"));
        }
        *sequence = sequence.wrapping_add(3);
        Ok(Input {
            opcode,
            mode,
            subtype,
            payload,
        })
    })
    .await
    .map_err(|_| io::Error::other("native read deadline"))?
}

/// Bodies come from the same validated measured fixtures used by M5. Unknown
/// fields retain their provenance; this adapter changes only owned auth rows
/// and the measured per-slot readiness notification.
#[derive(Clone)]
pub struct Templates {
    pub lobby: Option<LobbyTemplates>,
    pub account: Arc<AccountTemplate>,
    pub room_title_identities: Arc<BTreeMap<String, String>>,
    pub auto_identity_string: bool,
    pub lobby_type_square_ui: bool,
    pub header: [u8; HEADER_LEN],
    pub netinfo_header: [u8; HEADER_LEN],
    pub flags_header: [u8; HEADER_LEN],
    pub redirect_header: [u8; HEADER_LEN],
    pub channel_header: [u8; HEADER_LEN],
    pub netinfo: Vec<u8>,
    pub redirect: Vec<u8>,
    pub channel: Vec<u8>,
}
#[derive(Clone)]
pub struct LobbyTemplates {
    pub ready: Vec<u8>,
    pub channel_list: Vec<u8>,
}
impl Templates {
    pub fn startup_frames(profile: &crate::Validated) -> (Vec<u8>, Vec<u8>) {
        (profile.bootstrap.clone(), profile.wcp_second.clone())
    }
    /// Explicit pinned diagnostic handoff for a loopback acceptance run. It
    /// never rewrites an operator's fixture or accepts an unpinned endpoint.
    pub fn local_handoff(
        &mut self,
        netinfo: &crate::LobbyPacketPin,
        redirect: &crate::LobbyPacketPin,
    ) -> io::Result<()> {
        for (pin, opcode) in [(netinfo, 15), (redirect, 7)] {
            let raw = pin.fixture.load()?;
            let packet = kr_wire::decode(
                &raw,
                pin.sequence
                    .ok_or_else(|| io::Error::other("native fixture sequence"))?,
            )
            .map_err(io::Error::other)?;
            if packet.opcode != opcode {
                return Err(io::Error::other("native fixture opcode"));
            }
            let header = raw[..HEADER_LEN].try_into().map_err(io::Error::other)?;
            if opcode == 15 {
                self.netinfo_header = header;
                self.netinfo = packet.payload;
            } else {
                self.redirect_header = header;
                self.redirect = packet.payload;
            }
        }
        Ok(())
    }
    pub fn from_profile(profile: &crate::Validated) -> io::Result<Self> {
        let bound = profile
            .bound
            .as_ref()
            .ok_or_else(|| io::Error::other("native account profile required"))?;
        let account = bound
            .account_template
            .clone()
            .ok_or_else(|| io::Error::other("native database projection required"))?;
        // Reuse the already validated zero-profile source, exactly as M5b does;
        // runtime identities are always projected from DB, never actor aliases.
        let actor = bound
            .actors
            .values()
            .min_by_key(|actor| actor.identity)
            .ok_or_else(|| io::Error::other("native template source missing"))?;
        let get = |name: &str| {
            actor
                .packets
                .get(name)
                .ok_or_else(|| io::Error::other("native template missing"))
        };
        let player_full_game_mode = profile
            .config
            .diagnostic_two_lobby
            .as_ref()
            .and_then(|lobby| lobby.account_admission.as_ref())
            .is_some_and(|account| account.player_full_game_mode);
        let raw_channel_list = get("channel_list")?.payload.clone();
        let channel_list = if player_full_game_mode {
            kr_wire::kr00967::channel::with_channel_lobby_type(
                &raw_channel_list,
                kr_wire::kr00967::channel::LOBBY_TYPE_SQUARE_UI,
            )?
        } else {
            raw_channel_list
        };
        let raw_channel = get("channel")?.payload.clone();
        let channel = if player_full_game_mode && raw_channel.len() >= 37 {
            let mut ch = raw_channel;
            let capass_idx = ch.len() - 2;
            // `S->C 17` (`0x00D82020 -> 0x00840470` field `[+0x21]` -> `0x01248720`
            // `[CGameApp + 0xbb0] = 1`) enables `GlobalUI/CAPass_GlobalBar_Bt` (`0x179E`).
            ch[capass_idx] = 1;
            ch
        } else {
            raw_channel
        };
        Ok(Self {
            lobby: Some(LobbyTemplates {
                ready: get("ready")?.payload.clone(),
                channel_list,
            }),
            account,
            room_title_identities: Arc::new(
                profile
                    .config
                    .diagnostic_two_lobby
                    .as_ref()
                    .and_then(|lobby| lobby.account_admission.as_ref())
                    .map(|account| account.diagnostic_identity_strings.clone())
                    .unwrap_or_default(),
            ),
            auto_identity_string: player_full_game_mode,
            lobby_type_square_ui: player_full_game_mode,
            header: get("auth_A")?.header,
            netinfo_header: get("netinfo")?.header,
            flags_header: get("flags")?.header,
            redirect_header: get("redirect")?.header,
            channel_header: get("channel")?.header,
            netinfo: get("netinfo")?.payload.clone(),
            redirect: get("redirect")?.payload.clone(),
            channel,
        })
    }

    pub(crate) fn ready_payload(&self) -> Option<&[u8]> {
        self.lobby.as_ref().map(|lobby| lobby.ready.as_slice())
    }

    pub(crate) fn set_ready_payload(&mut self, ready: Vec<u8>) {
        if let Some(lobby) = self.lobby.as_mut() {
            lobby.ready = ready;
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Login,
    Info,
    Redirect,
    LoginDone,
    Channel,
    Bound,
    Lobby,
    Denied,
}
pub struct Lane {
    connection: u64,
    phase: Phase,
    send_sequence: u32,
    ancillary: kr_tunnel::prelogin::TrafficBudget,
}
impl Lane {
    pub(crate) fn in_lobby(&self) -> bool {
        self.phase == Phase::Lobby
    }
    pub fn login(connection: u64) -> io::Result<Self> {
        Self::new(connection, Phase::Login)
    }
    pub fn channel(connection: u64) -> io::Result<Self> {
        Self::new(connection, Phase::Channel)
    }
    fn new(connection: u64, phase: Phase) -> io::Result<Self> {
        if connection == 0 {
            return Err(io::Error::other("native connection identity"));
        }
        Ok(Self {
            connection,
            phase,
            send_sequence: 43,
            ancillary: kr_tunnel::prelogin::TrafficBudget::new(64, 64),
        })
    }
}
pub struct Driver {
    session: LocalSession,
    templates: Templates,
    login_connection: u64,
    local_count: usize,
    authorities: Vec<LocalAuthority>,
}
impl Driver {
    async fn write_lobby_packet<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        writer: &mut S,
        encode: impl FnOnce(u32) -> Result<Vec<u8>, kr_wire::CodecError>,
    ) -> io::Result<()> {
        let mut cancel = Cancel(self.session.shared.clone(), true);
        if lane.phase != Phase::Lobby
            || self.authorities.is_empty()
            || self
                .authorities
                .iter()
                .any(|owner| !owner.owns(owner.player().wire_id, lane.connection))
        {
            return Err(io::Error::other("native lobby owner denied"));
        }
        self.inspect().await?;
        let bytes = encode(lane.send_sequence).map_err(io::Error::other)?;
        tokio::time::timeout(Duration::from_secs(2), writer.write_all(&bytes))
            .await
            .map_err(|_| io::Error::other("native lobby delivery deadline"))??;
        lane.send_sequence = lane.send_sequence.wrapping_add(3);
        cancel.1 = false;
        Ok(())
    }
    pub(crate) async fn lobby_reply<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        writer: &mut S,
        opcode: u32,
        body: &[u8],
    ) -> io::Result<()> {
        self.write_lobby_packet(lane, writer, |sequence| {
            kr_wire::kr00967::encode(opcode, body, sequence)
        })
        .await
    }
    pub(crate) async fn lobby_object_reply<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        writer: &mut S,
        opcode: u32,
        subtype: u32,
        body: &[u8],
    ) -> io::Result<()> {
        self.write_lobby_packet(lane, writer, |sequence| {
            kr_wire::kr00967::encode_object(opcode, subtype, body, sequence)
        })
        .await
    }
    pub(crate) async fn reply_lobby_ready<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        writer: &mut S,
    ) -> io::Result<()> {
        let ready = self
            .templates
            .lobby
            .as_ref()
            .ok_or_else(|| io::Error::other("missing native lobby templates"))?
            .ready
            .clone();
        self.lobby_reply(lane, writer, 241, &ready).await
    }
    pub(crate) async fn enter_lobby<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        writer: &mut S,
        catalog: &[(u32, Vec<u8>)],
    ) -> io::Result<()> {
        let levels = vec![0u16; self.authorities.len()];
        self.enter_lobby_with_levels(lane, writer, catalog, &levels)
            .await
    }
    pub(crate) async fn enter_lobby_with_levels<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        writer: &mut S,
        catalog: &[(u32, Vec<u8>)],
        levels: &[u16],
    ) -> io::Result<()> {
        let progression: Vec<(u16, u32)> = levels.iter().map(|&lvl| (lvl, 0)).collect();
        self.enter_lobby_with_progression(lane, writer, catalog, &progression)
            .await
    }
    pub(crate) async fn enter_lobby_with_progression<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        writer: &mut S,
        catalog: &[(u32, Vec<u8>)],
        progression: &[(u16, u32)],
    ) -> io::Result<()> {
        let mut cancel = Cancel(self.session.shared.clone(), true);
        if lane.phase != Phase::Bound
            || self.authorities.is_empty()
            || progression.len() != self.authorities.len()
            || self
                .authorities
                .iter()
                .any(|owner| !owner.owns(owner.player().wire_id, lane.connection))
        {
            return Err(io::Error::other("native lobby owner denied"));
        }
        self.session
            .inspect()
            .await
            .map_err(|_| io::Error::other("native lobby DB denied"))?;
        let lobby = self
            .templates
            .lobby
            .clone()
            .ok_or_else(|| io::Error::other("missing native lobby templates"))?;
        let names = self
            .authorities
            .iter()
            .map(|owner| kr_wire::kr00967::text949x::encode_name(&owner.player().display_name))
            .collect::<io::Result<Vec<_>>>()?;
        let triples: Vec<(&[u8], u16, u32)> = names
            .iter()
            .zip(progression.iter().copied())
            .map(|(name, (level, exp_permille))| (name.as_slice(), level, exp_permille))
            .collect();
        let own = kr_wire::kr00967::local_own291_with_progression(&triples)?;
        let mut replies = Vec::with_capacity(3 + catalog.len());
        if self.templates.lobby_type_square_ui {
            // Deliver `S->C 14` (`CChannelDataMgr`) before `S->C 241` (`SetStage(11)`)
            // so `GetLobbyType(ch_idx)` immediately resolves `2` (`CLobbyStageWithSquareUI`,
            // exposing `CustomMap/Btn_Custom`) on the initial Lobby transition.
            replies.push((14, lobby.channel_list));
            replies.push((241, lobby.ready));
            replies.extend_from_slice(catalog);
        } else {
            replies.push((241, lobby.ready));
            replies.extend_from_slice(catalog);
            replies.push((14, lobby.channel_list));
        }
        replies.push((291, own));
        for (opcode, body) in replies {
            if self.authorities.iter().any(|owner| !owner.current()) {
                return Err(io::Error::other("native lobby owner retired"));
            }
            let bytes = kr_wire::kr00967::encode(opcode, &body, lane.send_sequence)
                .map_err(io::Error::other)?;
            tokio::time::timeout(Duration::from_secs(2), writer.write_all(&bytes))
                .await
                .map_err(|_| io::Error::other("native lobby delivery deadline"))??;
            lane.send_sequence = lane.send_sequence.wrapping_add(3);
        }
        lane.phase = Phase::Lobby;
        cancel.1 = false;
        Ok(())
    }
    pub fn new(session: LocalSession, templates: Templates) -> io::Result<Self> {
        if [&templates.netinfo, &templates.redirect, &templates.channel]
            .iter()
            .any(|body| body.is_empty() || body.len() > 4096)
        {
            return Err(io::Error::other("native reply template bound"));
        }
        let login_connection = session
            .shared
            .lock()
            .map_err(|_| io::Error::other("native owner"))?
            .login;
        Ok(Self {
            session,
            templates,
            login_connection,
            local_count: 0,
            authorities: Vec::new(),
        })
    }
    pub fn has_roster(&self) -> bool {
        self.local_count != 0
    }
    pub fn authorities(&self) -> &[LocalAuthority] {
        &self.authorities
    }
    pub(crate) fn authority_error(error: super::Error) -> io::Error {
        use super::Error::Backend;
        use crate::{account_worker::Error as Worker, accounts::Error as Store};
        io::Error::other(match error {
            super::INVALID_SESSION => "native session ended",
            Backend(Worker::Backend(Store::ClockRollback)) => "native account clock rollback",
            Backend(Worker::Busy | Worker::Backend(Store::Busy)) => "native account worker busy",
            Backend(Worker::QueueExpired) => "native account worker queue expired",
            Backend(Worker::Closed | Worker::WorkerFault) => "native account worker unavailable",
            Backend(Worker::Backend(Store::Storage)) => "native account storage",
            super::Error::Stale => "native account owner stale",
            super::Error::Denied => "native account roster mismatch",
            _ => "native owner denied",
        })
    }
    pub async fn inspect(&mut self) -> io::Result<()> {
        self.session.inspect().await.map_err(Self::authority_error)
    }
    pub(crate) fn prepare_channel_move(&mut self) -> io::Result<()> {
        self.session
            .prepare_channel_move()
            .map_err(|_| io::Error::other("native channel move prepare denied"))
    }
    pub(crate) async fn redirect_channel_move<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        writer: &mut S,
    ) -> io::Result<()> {
        self.session
            .inspect()
            .await
            .map_err(Self::authority_error)?;
        self.write(lane, writer, 7, &self.templates.redirect)
            .await?;
        self.session
            .prepare_channel_move()
            .map_err(|_| io::Error::other("native channel move redirect denied"))?;
        lane.phase = Phase::LoginDone;
        Ok(())
    }
    async fn write<S: AsyncWrite + Unpin>(
        &self,
        lane: &mut Lane,
        writer: &mut S,
        opcode: u32,
        body: &[u8],
    ) -> io::Result<()> {
        let header = match opcode {
            4 => &self.templates.header,
            15 => &self.templates.netinfo_header,
            62 => &self.templates.flags_header,
            7 => &self.templates.redirect_header,
            17 => &self.templates.channel_header,
            _ => return Err(io::Error::other("native reply opcode denied")),
        };
        let bytes =
            kr_wire::encode(header, opcode, body, lane.send_sequence).map_err(io::Error::other)?;
        tokio::time::timeout(Duration::from_secs(2), writer.write_all(&bytes))
            .await
            .map_err(|_| io::Error::other("native write deadline"))??;
        lane.send_sequence = lane.send_sequence.wrapping_add(3);
        Ok(())
    }
    pub async fn packet<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        input: Input,
        writer: &mut S,
        ttl: i64,
        idle: Option<i64>,
    ) -> io::Result<()> {
        // Cancellation while a reply is pending must revoke authority too;
        // checking only returned write errors leaves the owner alive on abort.
        let mut cancel = Cancel(self.session.shared.clone(), true);
        let result = self.exchange(lane, input, writer, ttl, idle).await;
        if result.is_ok() {
            cancel.1 = false;
        }
        result
    }
    async fn exchange<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        input: Input,
        writer: &mut S,
        ttl: i64,
        idle: Option<i64>,
    ) -> io::Result<()> {
        let body = &input.payload;
        match (lane.phase, input.opcode) {
            (Phase::Login, opcode @ (1 | 62)) if lane.connection == self.login_connection => {
                let admitted = if opcode == 1 {
                    self.session.login(body, ttl, idle).await
                } else {
                    self.session.trial(body, ttl, idle).await
                };
                let rows = match admitted {
                    Ok(rows) => rows,
                    Err(_) => {
                        lane.phase = Phase::Denied;
                        self.write(
                            lane,
                            writer,
                            4,
                            &write_uint(1, Width::U8).map_err(io::Error::other)?,
                        )
                        .await?;
                        return Err(io::Error::other("native login denied"));
                    }
                };
                let names = rows
                    .iter()
                    .map(|(player, _)| {
                        kr_wire::kr00967::text949x::encode_name(&player.display_name)
                    })
                    .collect::<io::Result<Vec<_>>>()?;
                let roster = rows
                    .iter()
                    .zip(&names)
                    .map(|((player, echo), name)| (player.wire_id, name.as_slice(), *echo))
                    .collect::<Vec<_>>();
                let fallback_ids = rows
                    .iter()
                    .map(|(player, _)| format!("Player{}", player.player_id))
                    .collect::<Vec<_>>();
                let reply = self
                    .templates
                    .account
                    .project_local_auth_with_identities_and_nexon_sn(
                        &roster,
                        |index| {
                            if opcode == 1
                                && let Some(explicit) = self
                                    .templates
                                    .room_title_identities
                                    .get(&rows[index].0.display_name)
                            {
                                return Some(explicit.as_bytes());
                            }
                            self.templates
                                .auto_identity_string
                                .then(|| fallback_ids[index].as_bytes())
                        },
                        |index| {
                            let player = &rows[index].0;
                            let sn = u64::try_from(player.account_id)
                                .ok()
                                .filter(|&sn| sn > 0)
                                .unwrap_or_else(|| u64::from(player.wire_id).max(1));
                            Some(sn)
                        },
                    )?;
                self.write(lane, writer, 4, &reply).await?;
                self.local_count = rows.len();
                lane.phase = Phase::Info;
            }
            (Phase::Info, 9) if lane.connection == self.login_connection && body.len() == 8 => {
                self.session
                    .inspect()
                    .await
                    .map_err(Self::authority_error)?;
                self.write(lane, writer, 15, &self.templates.netinfo)
                    .await?;
                for slot in 0..self.local_count {
                    let mut flags = write_uint(1, Width::U8).map_err(io::Error::other)?;
                    flags.extend(write_uint(slot as u64, Width::U8).map_err(io::Error::other)?);
                    flags.extend(write_uint(2, Width::U8).map_err(io::Error::other)?);
                    self.write(lane, writer, 62, &flags).await?;
                }
                lane.phase = Phase::Redirect;
            }
            (Phase::Redirect, 5) if lane.connection == self.login_connection && body.len() == 9 => {
                self.session
                    .inspect()
                    .await
                    .map_err(Self::authority_error)?;
                self.write(lane, writer, 7, &self.templates.redirect)
                    .await?;
                self.session
                    .redirected(lane.connection)
                    .map_err(|_| io::Error::other("native handoff denied"))?;
                lane.phase = Phase::LoginDone;
            }
            (Phase::Channel, 6) => {
                self.authorities = self
                    .session
                    .channel(body, lane.connection)
                    .await
                    .map_err(|_| io::Error::other("native channel denied"))?;
                if self.templates.lobby_type_square_ui
                    && let Some(lobby) = self.templates.lobby.as_ref()
                {
                    // `LoginB::OnChannel17` (`0x1107DA0 -> 0xD6E230`) calls `RequestChangeStage(11)`
                    // immediately when `S->C 17` arrives. `S->C 14` (`CStage::OnPacket(14)` @
                    // `0xD69208`) returns `1` (consumed before `LoginB::OnPacket`!), populating
                    // `g_ChannelDataMgr` (`lobby_type = 2`) so `SetStage(11)` constructs
                    // `CLobbyStageWithSquareUI` + `CAPass_GlobalBar_Bt` on initial entry!
                    let bytes =
                        kr_wire::kr00967::encode(14, &lobby.channel_list, lane.send_sequence)
                            .map_err(io::Error::other)?;
                    tokio::time::timeout(Duration::from_secs(2), writer.write_all(&bytes))
                        .await
                        .map_err(|_| io::Error::other("native write deadline"))??;
                    lane.send_sequence = lane.send_sequence.wrapping_add(3);
                }
                self.write(lane, writer, 17, &self.templates.channel)
                    .await?;
                lane.phase = Phase::Bound;
            }
            _ if lane.phase != Phase::Denied
                && (matches!(
                    (input.opcode, body.len()),
                    (60, 20)
                        | (15, 31)
                        | (744, 4)
                        | (745, 0)
                        | (40, 1)
                        | (549, 3)
                        | (567, 0)
                        | (742, 0)
                        | (741, 0)
                        | (715, 0)
                ) || (lane.phase == Phase::Lobby
                    && input.opcode == 87
                    && body.as_slice() == write_uint(0, Width::U16).expect("zero u16"))
                    || (input.opcode == 544
                        && self.authorities.iter().any(|owner| {
                            kr_wire::kr00967::text949x::encode_name(&owner.player().display_name)
                                .is_ok_and(|name| body.len() == 3 + name.len())
                        }))) =>
            {
                if !lane
                    .ancillary
                    .allow(1, lane.phase == Phase::Lobby, Instant::now())
                {
                    return Err(io::Error::other("native ancillary bound"));
                }
                // Pre-auth or foreign lanes cannot use ancillary traffic to
                // borrow a logged-in owner's lifetime or renew idle TTL.
                if lane.connection != self.login_connection
                    && !self
                        .authorities
                        .iter()
                        .any(|a| a.connection() == lane.connection)
                {
                    return Err(io::Error::other("native foreign lane"));
                }
                self.session
                    .inspect()
                    .await
                    .map_err(Self::authority_error)?;
            }
            _ => return Err(io::Error::other("native stage or shape denied")),
        }
        Ok(())
    }
    pub async fn disconnected(&mut self, lane: &Lane) -> io::Result<bool> {
        self.session
            .disconnected(lane.connection)
            .await
            .map_err(|_| io::Error::other("native cleanup failed"))
    }
    /// A TLS stream can be aborted while the connection is closing. Retire
    /// its authority now and leave the exact-token cleanup to Driver::finish.
    pub(crate) fn retire_disconnected(&mut self, lane: &Lane) -> io::Result<bool> {
        self.session
            .retire_disconnected(lane.connection)
            .map_err(|_| io::Error::other("native cleanup failed"))
    }
    pub async fn finish(self) -> io::Result<()> {
        self.session
            .finish()
            .await
            .map_err(|_| io::Error::other("native cleanup failed"))
    }
}

#[cfg(test)]
#[path = "native/fixtures.rs"]
pub(crate) mod fixtures;
#[cfg(test)]
mod tests;
