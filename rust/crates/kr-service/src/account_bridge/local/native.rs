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
        let account_cfg = profile
            .config
            .diagnostic_two_lobby
            .as_ref()
            .and_then(|lobby| lobby.account_admission.as_ref());
        let player_full_game_mode =
            account_cfg.is_some_and(|account| account.player_full_game_mode);
        let vi_channels = account_cfg.is_some_and(|account| account.is_vietnamese_shop());
        let channel_list = if player_full_game_mode {
            use kr_wire::kr00967::f2_special::{
                CHANNEL_KIND_FREE, CHANNEL_KIND_HIDDEN_CATCH, CHANNEL_KIND_RANKED_GROUP,
                ChannelEntrySpec, DEFAULT_CHANNEL_GROUP_TYPE, LOBBY_TYPE_SQUARE_PLAZA,
                LOBBY_TYPE_WITH_SQUARE_UI, encode_channel_list14,
            };
            let (free_lbl, pond_lbl, hc_lbl, rank_lbl, noitem_lbl, exchange_lbl) = if vi_channels {
                (
                    "Tự do 1",
                    "Hồ cá",
                    "Soi 1",
                    "Siêu cấp",
                    "Không đồ",
                    "Giao dịch",
                )
            } else {
                ("Free 1", "Pond 1", "HC 1", "Ranked", "No-Item", "Exchange")
            };
            let f6_flags = crate::f6_live_events::F6FeatureFlags::from_env();
            let mut channels = vec![
                ChannelEntrySpec {
                    name_949x: kr_wire::kr00967::text949x::encode(free_lbl)
                        .unwrap_or_else(|_| b"Free 1".to_vec()),
                    capacity: 200,
                    channel_kind: CHANNEL_KIND_FREE,
                    group_type: DEFAULT_CHANNEL_GROUP_TYPE,
                    lobby_type: LOBBY_TYPE_WITH_SQUARE_UI,
                },
                ChannelEntrySpec {
                    name_949x: kr_wire::kr00967::text949x::encode(pond_lbl)
                        .unwrap_or_else(|_| b"Pond 1".to_vec()),
                    capacity: 200,
                    channel_kind: CHANNEL_KIND_FREE,
                    group_type: DEFAULT_CHANNEL_GROUP_TYPE,
                    lobby_type: LOBBY_TYPE_SQUARE_PLAZA,
                },
                ChannelEntrySpec {
                    name_949x: kr_wire::kr00967::text949x::encode(hc_lbl)
                        .unwrap_or_else(|_| b"HC 1".to_vec()),
                    capacity: 200,
                    channel_kind: CHANNEL_KIND_HIDDEN_CATCH,
                    group_type: DEFAULT_CHANNEL_GROUP_TYPE,
                    lobby_type: LOBBY_TYPE_WITH_SQUARE_UI,
                },
                ChannelEntrySpec {
                    name_949x: kr_wire::kr00967::text949x::encode(rank_lbl)
                        .unwrap_or_else(|_| b"Ranked".to_vec()),
                    capacity: 200,
                    channel_kind: CHANNEL_KIND_RANKED_GROUP,
                    group_type: DEFAULT_CHANNEL_GROUP_TYPE,
                    lobby_type: LOBBY_TYPE_WITH_SQUARE_UI,
                },
                ChannelEntrySpec {
                    name_949x: kr_wire::kr00967::text949x::encode(noitem_lbl)
                        .unwrap_or_else(|_| b"No-Item".to_vec()),
                    capacity: 200,
                    // Expose under CHANNEL_KIND_FREE so it appears directly in
                    // the Lobby sub-channel dropdown in KR00967 (`ChannelMoveDlg`
                    // has no 0x6C group button); `selected_channel_idx == 4` still
                    // auto-enables No-Item mode on room creation!
                    channel_kind: CHANNEL_KIND_FREE,
                    group_type: DEFAULT_CHANNEL_GROUP_TYPE,
                    lobby_type: LOBBY_TYPE_WITH_SQUARE_UI,
                },
            ];
            if f6_flags.exchange {
                channels.push(ChannelEntrySpec {
                    name_949x: kr_wire::kr00967::text949x::encode(exchange_lbl)
                        .unwrap_or_else(|_| b"Exchange".to_vec()),
                    capacity: 200,
                    channel_kind: kr_wire::kr00967::f2_special::CHANNEL_KIND_EXCHANGE,
                    group_type: DEFAULT_CHANNEL_GROUP_TYPE,
                    lobby_type: LOBBY_TYPE_WITH_SQUARE_UI,
                });
            }
            encode_channel_list14(&channels)?
        } else {
            get("channel_list")?.payload.clone()
        };
        let raw_channel = get("channel")?.payload.clone();
        let channel = if player_full_game_mode && raw_channel.len() == 37 {
            let mut ch = raw_channel;
            let u8_one = kr_wire::write_uint(1, kr_wire::Width::U8).map_err(io::Error::other)?[0];
            let f6_flags = crate::f6_live_events::F6FeatureFlags::from_env();
            // `S->C 17` (`0x00840470` -> `0x00D82020`):
            // - `ch[21]` (`[+0x15] == 1` -> `0x013A5BE0`) unlocks `GlobalUI/BtMagicBookMarket` (`F6-10`).
            // - `ch[24]` (`[+0x19] == 1` -> `0x012446D0(2)`) unlocks `CAO THỦ BOOM` (`CA Jjang`).
            // - `ch[28]` (`[+0x1d] == 1` -> `0x012416F0(1)`) shows `GIẢI ĐẤU` (`Tournament`) bar button.
            // - `ch[35]` (`[+0x21]` / `CGameApp + 0xbb0`) enables `BOOM PASS` (`F6-09`) toolbar button.
            ch[21] = if f6_flags.magicbook { u8_one } else { 0 };
            ch[24] = u8_one;
            ch[28] = u8_one;
            ch[35] = if f6_flags.capass { u8_one } else { 0 };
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
    pub(crate) fn is_closing_after_channel_move(&self) -> bool {
        self.phase == Phase::LoginDone
    }
    pub fn login(connection: u64) -> io::Result<Self> {
        Self::new(connection, Phase::Login)
    }
    pub fn channel(connection: u64) -> io::Result<Self> {
        Self::new(connection, Phase::Channel)
    }
    pub(crate) fn channel_after_pre65(connection: u64) -> io::Result<Self> {
        let mut lane = Self::new(connection, Phase::Channel)?;
        lane.send_sequence = 46;
        Ok(lane)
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
    selected_channel_idx: u32,
    login_failures: u8,
    last_login_denied: Option<&'static str>,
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
        let mut replies = Vec::new();
        if self.templates.auto_identity_string {
            let status16 = kr_wire::kr00967::f2_special::encode_channel_status16(6, 2)?;
            replies.push((14, lobby.channel_list.clone()));
            replies.push((16, status16.clone()));
            replies.push((241, lobby.ready));
            replies.extend_from_slice(catalog);
            replies.push((14, lobby.channel_list));
            replies.push((16, status16));
            replies.push((291, own));
        } else {
            replies.push((241, lobby.ready));
            replies.extend_from_slice(catalog);
            replies.push((14, lobby.channel_list));
            replies.push((291, own));
        }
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
        if templates.auto_identity_string {
            session.enable_full_game_guild_channel();
        }
        Ok(Self {
            session,
            templates,
            login_connection,
            local_count: 0,
            authorities: Vec::new(),
            selected_channel_idx: 0,
            login_failures: 0,
            last_login_denied: None,
        })
    }
    pub fn take_last_login_denied(&mut self) -> Option<&'static str> {
        self.last_login_denied.take()
    }
    pub(crate) fn selected_channel_idx(&self) -> u32 {
        self.selected_channel_idx
    }
    pub(crate) fn prepare_hot_channel_rebind(&mut self, body6: &[u8]) -> io::Result<u32> {
        self.session
            .prepare_hot_channel_rebind()
            .map_err(|_| io::Error::other("native hot channel rebind denied"))?;
        let target_idx = if self.authorities.is_empty() {
            // `C->S 5` (`switch_channel_from_lobby` / `redirect_hot_channel_select`) already
            // resolved `selected_channel_idx` and cleared `authorities`; preserve it!
            self.selected_channel_idx
        } else {
            let idx = kr_wire::kr00967::f2_special::channel_bind6_sub_idx(body6)
                .unwrap_or(0)
                .min(4);
            self.selected_channel_idx = idx;
            self.authorities.clear();
            idx
        };
        Ok(target_idx)
    }
    pub(crate) async fn redirect_hot_channel_select<S: AsyncWrite + Unpin>(
        &mut self,
        writer: &mut S,
        body: &[u8],
        send_sequence: u32,
    ) -> io::Result<u32> {
        let mut cancel = Cancel(self.session.shared.clone(), true);
        if !self.has_roster() {
            return Err(io::Error::other("native hot channel roster absent"));
        }
        self.inspect().await?;
        let sel = kr_wire::kr00967::f2_special::ChannelSelect5::decode(body)?;
        let target_idx = if sel.sub_idx == u32::MAX {
            match sel.extra as u8 {
                kr_wire::kr00967::f2_special::CHANNEL_KIND_HIDDEN_CATCH => 2,
                kr_wire::kr00967::f2_special::CHANNEL_KIND_RANKED_GROUP
                | kr_wire::kr00967::f2_special::CHANNEL_KIND_CA_JJANG => 3,
                kr_wire::kr00967::f2_special::CHANNEL_KIND_NO_ITEM => 4,
                kr_wire::kr00967::f2_special::CHANNEL_KIND_EXCHANGE => 5,
                _ => 0,
            }
        } else {
            sel.sub_idx.min(5)
        };
        self.session
            .prepare_hot_channel_rebind()
            .map_err(|_| io::Error::other("native hot channel redirect denied"))?;
        let redirect_payload = kr_wire::kr00967::f2_special::redirect7_with_sub_idx(
            &self.templates.redirect,
            sel.group_type,
            target_idx,
        )?;
        let bytes = kr_wire::encode(
            &self.templates.redirect_header,
            7,
            &redirect_payload,
            send_sequence,
        )
        .map_err(io::Error::other)?;
        tokio::time::timeout(Duration::from_secs(2), writer.write_all(&bytes))
            .await
            .map_err(|_| io::Error::other("native hot redirect write deadline"))??;
        self.selected_channel_idx = target_idx;
        self.authorities.clear();
        cancel.1 = false;
        Ok(target_idx)
    }
    pub(crate) async fn switch_channel_from_lobby<S: AsyncWrite + Unpin>(
        &mut self,
        lane: &mut Lane,
        writer: &mut S,
        body: &[u8],
    ) -> io::Result<u32> {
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
        let sel = kr_wire::kr00967::f2_special::ChannelSelect5::decode(body)?;
        let target_idx = if sel.sub_idx == u32::MAX {
            // `ChannelMoveDlg` (`0x56B040` -> `0xD4DFF8`) sends `sub_idx = -1` and
            // `extra = channel_kind` (`0xC8` -> HiddenCatch `2`, `0x33`/`0x50` -> Ranked `3`,
            // `0x6C` -> No-Item `4`, `0x80` -> Exchange `5`, `0x00` -> Free `0`).
            match sel.extra as u8 {
                kr_wire::kr00967::f2_special::CHANNEL_KIND_HIDDEN_CATCH => 2,
                kr_wire::kr00967::f2_special::CHANNEL_KIND_RANKED_GROUP
                | kr_wire::kr00967::f2_special::CHANNEL_KIND_CA_JJANG => 3,
                kr_wire::kr00967::f2_special::CHANNEL_KIND_NO_ITEM => 4,
                kr_wire::kr00967::f2_special::CHANNEL_KIND_EXCHANGE => 5,
                _ => 0,
            }
        } else {
            sel.sub_idx.min(5)
        };
        let redirect_payload = kr_wire::kr00967::f2_special::redirect7_with_sub_idx(
            &self.templates.redirect,
            sel.group_type,
            target_idx,
        )?;
        self.write(lane, writer, 7, &redirect_payload).await?;
        self.session
            .prepare_hot_channel_rebind()
            .map_err(|_| io::Error::other("native channel switch denied"))?;
        self.selected_channel_idx = target_idx;
        self.authorities.clear();
        lane.phase = Phase::LoginDone;
        cancel.1 = false;
        Ok(target_idx)
    }
    pub fn has_roster(&self) -> bool {
        self.local_count != 0
    }
    pub(crate) fn login_connection(&self) -> u64 {
        self.login_connection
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
            .prepare_hot_channel_rebind()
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
                let allow_retry = self.templates.auto_identity_string && self.login_failures < 10;
                let admitted = if opcode == 1 {
                    self.session
                        .login_with_retry(body, ttl, idle, allow_retry)
                        .await
                } else {
                    self.session.trial(body, ttl, idle).await
                };
                let rows = match admitted {
                    Ok(rows) => rows,
                    Err(err) => {
                        let reason = match err {
                            super::Error::Backend(crate::account_worker::Error::Backend(
                                crate::accounts::Error::ActiveSession,
                            )) => "active_session",
                            super::Error::Backend(crate::account_worker::Error::Backend(
                                crate::accounts::Error::InvalidCredentials,
                            )) => "invalid_credentials",
                            super::Error::Backend(crate::account_worker::Error::Backend(
                                crate::accounts::Error::InvalidInput,
                            )) => "invalid_input",
                            super::Error::UnsupportedWire => "unsupported_wire",
                            super::Error::Stale => "stale",
                            super::Error::Denied => "denied",
                            super::Error::Unavailable => "unavailable",
                            _ => "backend_other",
                        };
                        self.last_login_denied = Some(reason);
                        let wire_code: u64 = match err {
                            super::Error::Backend(crate::account_worker::Error::Backend(
                                crate::accounts::Error::ActiveSession,
                            )) => 2,
                            super::Error::Backend(crate::account_worker::Error::Backend(
                                crate::accounts::Error::InvalidCredentials
                                | crate::accounts::Error::InvalidInput,
                            )) => 1,
                            _ if allow_retry => 1,
                            _ => 1,
                        };
                        self.write(
                            lane,
                            writer,
                            4,
                            &write_uint(wire_code, Width::U8).map_err(io::Error::other)?,
                        )
                        .await?;
                        if allow_retry && opcode == 1 {
                            self.login_failures = self.login_failures.saturating_add(1);
                            return Ok(());
                        }
                        lane.phase = Phase::Denied;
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
                let fg_rows = if self.templates.auto_identity_string {
                    Some(
                        self.session
                            .full_game_auth_rows()
                            .await
                            .map_err(Self::authority_error)?,
                    )
                } else {
                    None
                };
                let mut reply = self.templates.account.project_local_auth_with_full_game(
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
                    |index| {
                        fg_rows.as_ref().and_then(|list| list.get(index)).map(|fg| {
                            kr_wire::kr00967::AuthFullGameProjection {
                                level: fg.level,
                                guild: fg.guild.as_ref().map(|(k, n, r)| (*k, n.as_slice(), *r)),
                            }
                        })
                    },
                )?;
                if self.templates.auto_identity_string && reply.len() >= 19 {
                    // `S->C 4` 19B tail (`0x10FEA5F` -> `0x13B4010`): `tail[3..5]` (`reply[len-16..len-14]`)
                    // is `u16 channel_move_timeout_ms`. Zero causes `CChannelMoveWaitDlg` (`0x572390`)
                    // to abort with `EndDialog(2)` on frame 1 before `C->S 5` can run.
                    let timeout_ms = write_uint(10_000, Width::U16).map_err(io::Error::other)?;
                    let at = reply.len() - 16;
                    reply[at..at + 2].copy_from_slice(&timeout_ms);
                }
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
                if self.templates.auto_identity_string {
                    let sel = kr_wire::kr00967::f2_special::ChannelSelect5::decode(body)?;
                    // On initial login (`CLoginStage`), the client has not yet received our
                    // 3-entry `S->C 14` channel list and picks a high index from local
                    // `channel2_001.ssd`. Always start in Channel 0 ("Tự Do 1", Free) so
                    // classic/full-game lobby stays the default until the player explicitly
                    // switches channels in Lobby (`prepare_hot_channel_rebind` / `C->S 5`).
                    self.selected_channel_idx = 0;
                    let redirect_payload = kr_wire::kr00967::f2_special::redirect7_with_sub_idx(
                        &self.templates.redirect,
                        sel.group_type,
                        0,
                    )?;
                    self.write(lane, writer, 7, &redirect_payload).await?;
                } else {
                    self.write(lane, writer, 7, &self.templates.redirect)
                        .await?;
                }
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
                    // `g_ChannelDataMgr` (`lobby_type` `2` or `0`) before `SetStage(11)` runs!
                    let bytes =
                        kr_wire::kr00967::encode(14, &lobby.channel_list, lane.send_sequence)
                            .map_err(io::Error::other)?;
                    tokio::time::timeout(Duration::from_secs(2), writer.write_all(&bytes))
                        .await
                        .map_err(|_| io::Error::other("native write deadline"))??;
                    lane.send_sequence = lane.send_sequence.wrapping_add(3);
                    let f6_flags = crate::f6_live_events::F6FeatureFlags::from_env();
                    let btn_list = f6_flags.buttons_719();
                    let dyn_names = f6_flags.dynamic_names_719();
                    if let Ok(btn719) =
                        kr_wire::kr00967::f6_events::encode_global_ui_buttons_719_with_names(
                            &btn_list, &dyn_names,
                        )
                        && let Ok(frame719) =
                            kr_wire::kr00967::encode(719, &btn719, lane.send_sequence)
                    {
                        tokio::time::timeout(Duration::from_secs(2), writer.write_all(&frame719))
                            .await
                            .map_err(|_| io::Error::other("native write deadline"))??;
                        lane.send_sequence = lane.send_sequence.wrapping_add(3);
                    }
                }
                if self.templates.auto_identity_string {
                    let kind = match self.selected_channel_idx {
                        2 => kr_wire::kr00967::f2_special::CHANNEL_KIND_HIDDEN_CATCH,
                        3 => kr_wire::kr00967::f2_special::CHANNEL_KIND_CA_JJANG,
                        5 => kr_wire::kr00967::f2_special::CHANNEL_KIND_EXCHANGE,
                        _ => kr_wire::kr00967::f2_special::CHANNEL_KIND_FREE,
                    };
                    let channel_body = kr_wire::kr00967::f2_special::channel_enter17_for_spec(
                        &self.templates.channel,
                        self.selected_channel_idx,
                        kind,
                    )
                    .unwrap_or_else(|_| self.templates.channel.clone());
                    self.write(lane, writer, 17, &channel_body).await?;
                } else {
                    self.write(lane, writer, 17, &self.templates.channel)
                        .await?;
                }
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
                    || (self.templates.auto_identity_string
                        && lane.phase == Phase::Login
                        && input.opcode == 11)
                    || (self.templates.auto_identity_string
                        && lane.phase == Phase::Bound
                        && input.opcode == 585
                        && kr_wire::kr00967::zero585_setup(body).unwrap_or(false))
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
                if !(self.templates.auto_identity_string
                    && lane.phase == Phase::Login
                    && !self.has_roster())
                {
                    self.session
                        .inspect()
                        .await
                        .map_err(Self::authority_error)?;
                }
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
