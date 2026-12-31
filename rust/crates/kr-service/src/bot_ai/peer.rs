//! Loopback QUIC + authenticated companion UDP `BotPeer` client.
//!
//! Connects through the exact same prelogin TLS + companion `kr_tunnel::Link`
//! pipeline as a real player (`load_driver/client.rs`), so Waiting Room slots,
//! Kick (`C->S 102`), Slot Close (`C->S 101`), Ready (`C->S 95`), Start (`S->C 121`),
//! UDP Relay (`C->S 99 -> S->C 153`), Settlement (`S->C 175 -> C->S 202`), and
//! Return (`S->C 180 -> C->S 585`) work 100% natively without touching `room.rs`.

use super::{
    brain::{
        BotAction, BotBrain, BotLifeState, BrainWorld, FloorItem, PeerLifeState, PeerStatus,
        decode_udp_movement, tile_center_pixels,
    },
    policy::BotDifficulty,
};
use crate::room_service::Hub;
use kr_tunnel::prelogin;
use kr_wire::{Packet, Width, Width::*, read_uint, write_uint};
use std::{
    io,
    net::{Ipv4Addr, SocketAddrV4},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    io::AsyncReadExt,
    net::UdpSocket,
    sync::{oneshot, watch},
    time::timeout,
};
use zeroize::Zeroizing;

const CONNECT_DEADLINE: Duration = Duration::from_secs(15);
const FRIENDS_GUEST_TAG: &[u8; 8] = b"KR-O1-01";

#[derive(Clone)]
pub enum BotAuthMode {
    FriendsGuest {
        display_name: String,
    },
    RegisteredAccount {
        login: String,
        display_name: String,
        password: Zeroizing<String>,
    },
}

impl BotAuthMode {
    pub fn display_name(&self) -> &str {
        match self {
            Self::FriendsGuest { display_name } => display_name,
            Self::RegisteredAccount { display_name, .. } => display_name,
        }
    }
}

pub(crate) struct BotHostCreateSpec {
    pub title: String,
    pub min_members_to_start: usize,
}

pub(crate) struct BotSpawnSpec {
    pub bot_index: usize,
    pub endpoint: quinn::Endpoint,
    pub server_addr: SocketAddrV4,
    pub relay_addr: Option<SocketAddrV4>,
    pub login_port: u16,
    pub channel_port: u16,
    pub auth: BotAuthMode,
    pub room_session: u16,
    pub room_id: u32,
    pub ai_battle: bool,
    pub host_create: Option<BotHostCreateSpec>,
    pub password_bytes: Vec<u8>,
    pub player_choices: bool,
    pub initial_character: u16,
    pub initial_team: u8,
    pub difficulty_rx: watch::Receiver<BotDifficulty>,
    pub leave_rx: watch::Receiver<bool>,
    pub hub: Arc<Hub>,
}

#[derive(Clone, Copy, Debug)]
pub struct JoinedBotInfo {
    pub wire_id: u32,
    pub slot: u8,
    pub room_session: u16,
    pub room_id: u32,
}

fn failure(msg: &'static str) -> io::Error {
    io::Error::other(msg)
}

fn fields(items: &[(u64, Width)]) -> Vec<u8> {
    items
        .iter()
        .flat_map(|&(value, width)| write_uint(value, width).expect("bounded wire field"))
        .collect()
}

fn get(body: &[u8], at: usize, width: Width) -> io::Result<u64> {
    let size = match width {
        U8 => 1,
        U16 => 2,
        U32 => 4,
        U64 => 8,
    };
    read_uint(
        body.get(at..at + size)
            .ok_or_else(|| failure("truncated bot wire reply"))?,
        width,
    )
    .map_err(io::Error::other)
}

/// Extract `(wire_id, channel_claim_6_body)` from `S->C 4` (`auth`), supporting both
/// legacy diagnostic mode (empty `id_str`, non-zero legacy `echo`) and
/// `player_full_game_mode` (`id_str` populated + `with_full_game_auth_projection`,
/// where the `u32` at `sn_at + 49` carries live `guild_key` which is `0` for guildless bots).
pub(crate) fn parse_auth_claims(
    auth: &[u8],
    expected_name_949x: &[u8],
) -> io::Result<(u32, Vec<u8>)> {
    let len = get(auth, 29, U16)? as usize;
    let raw_name = auth
        .get(31..31 + len)
        .ok_or_else(|| failure("truncated bot account profile"))?;
    let decoded_name = kr_wire::kr00967::decode_bytes(raw_name).map_err(io::Error::other)?;
    let id = get(auth, 25, U32)?;
    let id_at = 32usize
        .checked_add(len)
        .ok_or_else(|| failure("bot auth id offset overflow"))?;
    let id_str_len = get(auth, id_at, U16)? as usize;
    let s2_at = id_at
        .checked_add(2)
        .and_then(|v| v.checked_add(id_str_len))
        .ok_or_else(|| failure("bot auth s2 offset overflow"))?;
    let s2_len = get(auth, s2_at, U16)? as usize;
    let sn_at = s2_at
        .checked_add(2)
        .and_then(|v| v.checked_add(s2_len))
        .and_then(|v| v.checked_add(1))
        .ok_or_else(|| failure("bot auth sn offset overflow"))?;
    let has_guild_name = get(auth, sn_at + 39, U8)?;
    let echo = if has_guild_name != 0 {
        let guild_name_len = get(auth, sn_at + 40, U16)? as usize;
        get(auth, sn_at + 42 + guild_name_len + 9, U32)?
    } else {
        get(auth, sn_at + 49, U32)?
    };
    if decoded_name != expected_name_949x || id == 0 || (id_str_len == 0 && echo == 0) {
        return Err(failure("bot account profile mismatch"));
    }
    let mut body = fields(&[(1, U8), (255, U8), (len as u64, U16)]);
    body.extend(kr_wire::kr00967::encode_bytes(&decoded_name).map_err(io::Error::other)?);
    body.extend(fields(&[(id, U32), (echo, U32), (1, U64), (0, U8)]));
    body.extend(fields(&[
        (0, U8),
        (1, U8),
        (0, U32),
        (0, U32),
        (0, U8),
        (0, U32),
    ]));
    Ok((id as u32, body))
}

/// Cancel-safe buffered KR `00967` stream codec.
struct Wire {
    tx: quinn::SendStream,
    rx: quinn::RecvStream,
    buf: Vec<u8>,
    send_seq: u32,
    recv_seq: u32,
}

impl Wire {
    async fn open(conn: &quinn::Connection, port: u16) -> io::Result<Self> {
        let (tx, mut rx) = prelogin::open(conn, port).await?;
        let mut prefix = [0u8; 3];
        rx.read_exact(&mut prefix).await.map_err(io::Error::other)?;
        let hello_tail_len = if prefix[0] == 0x69 {
            let len = u16::from_be_bytes([prefix[1], prefix[2]]) as usize;
            if !(12..=512).contains(&len) {
                return Err(failure("invalid KR hello length"));
            }
            len
        } else if prefix == [0, 0, 0] {
            // Synthetic 15-byte zero bootstrap used in in-process unit test fixtures.
            12
        } else {
            return Err(failure("invalid KR hello tag"));
        };
        let mut hello_tail = vec![0u8; hello_tail_len];
        rx.read_exact(&mut hello_tail)
            .await
            .map_err(io::Error::other)?;
        Ok(Self {
            tx,
            rx,
            buf: Vec::with_capacity(2048),
            send_seq: 40,
            recv_seq: 43,
        })
    }

    async fn send(&mut self, op: u32, body: &[u8]) -> io::Result<()> {
        let bytes = Zeroizing::new(
            kr_wire::encode(&[0; 37], op, body, self.send_seq).map_err(io::Error::other)?,
        );
        timeout(Duration::from_secs(4), self.tx.write_all(&bytes))
            .await?
            .map_err(io::Error::other)?;
        self.send_seq = self.send_seq.wrapping_add(3);
        Ok(())
    }

    fn try_pop_packet(&mut self) -> io::Result<Option<Packet>> {
        if self.buf.len() < 37 {
            return Ok(None);
        }
        let n = u32::from_le_bytes(self.buf[13..17].try_into().expect("4B len")) as usize;
        if n > 262_144 {
            return Err(failure("oversize server frame to bot"));
        }
        let total = 38 + n;
        if self.buf.len() < total {
            return Ok(None);
        }
        let raw: Vec<u8> = self.buf.drain(..total).collect();
        let packet = kr_wire::decode(&raw, self.recv_seq).map_err(io::Error::other)?;
        self.recv_seq = self.recv_seq.wrapping_add(3);
        Ok(Some(packet))
    }

    /// 100% cancel-safe packet read suitable for `tokio::select!`.
    async fn recv_next(&mut self) -> io::Result<Packet> {
        loop {
            if let Some(pkt) = self.try_pop_packet()? {
                return Ok(pkt);
            }
            let mut scratch = [0u8; 2048];
            let Some(n) = self.rx.read(&mut scratch).await.map_err(io::Error::other)? else {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "bot channel stream closed",
                ));
            };
            if n == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "bot channel stream eof",
                ));
            }
            self.buf.extend_from_slice(&scratch[..n]);
        }
    }

    async fn expect_until(&mut self, expected: u32) -> io::Result<Packet> {
        timeout(CONNECT_DEADLINE, async {
            for _ in 0..256 {
                let pkt = self.recv_next().await?;
                if pkt.opcode == expected {
                    return Ok(pkt);
                }
            }
            Err(failure("too many frames before expected bot reply"))
        })
        .await?
    }
}

struct ConnGuard(quinn::Connection);
impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.0.close(0u32.into(), b"bot peer finished");
    }
}

struct CompanionGuard {
    stop_tx: watch::Sender<bool>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for CompanionGuard {
    fn drop(&mut self) {
        let _ = self.stop_tx.send(true);
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

async fn open_companion(
    conn: &quinn::Connection,
    relay_override: Option<SocketAddrV4>,
) -> io::Result<Option<CompanionGuard>> {
    let offer_res = timeout(Duration::from_millis(1200), conn.accept_uni()).await;
    let Ok(Ok(mut offer)) = offer_res else {
        return Ok(None);
    };
    if offer.read_u8().await? != 1 {
        return Err(failure("expected one companion offer"));
    }
    let mut ip = [0; 4];
    offer.read_exact(&mut ip).await.map_err(io::Error::other)?;
    let advertised = SocketAddrV4::new(ip.into(), offer.read_u16().await?);
    let size = offer.read_u16().await? as usize;
    if !(1..=4096).contains(&size) {
        return Err(failure("companion certificate length"));
    }
    let mut cert = vec![0; size];
    offer
        .read_exact(&mut cert)
        .await
        .map_err(io::Error::other)?;
    let mut secret = Zeroizing::new([0; 32]);
    offer
        .read_exact(secret.as_mut())
        .await
        .map_err(io::Error::other)?;
    let dial = relay_override.unwrap_or(advertised);
    let ep = kr_tunnel::client((Ipv4Addr::UNSPECIFIED, 0).into(), cert.into())?;
    let link =
        kr_tunnel::Link::connect(&ep, dial.into(), &kr_tunnel::Secret::from_bytes(*secret)).await?;
    let (stop_tx, stop_rx) = watch::channel(false);
    let task = tokio::spawn(async move {
        let _ = kr_tunnel::companion::run(link, Ipv4Addr::LOCALHOST.into(), 64, stop_rx).await;
        ep.close(0u32.into(), b"bot companion finished");
    });
    Ok(Some(CompanionGuard {
        stop_tx,
        task: Some(task),
    }))
}

#[derive(Clone, Copy, Debug)]
struct StartRow {
    slot: u8,
    spawn: u8,
    character: u16,
    team: u8,
}

fn parse_start121_rows(body: &[u8]) -> io::Result<(Vec<StartRow>, u8)> {
    if body.len() < 6 {
        return Err(failure("short Start121"));
    }
    let size = get(body, 1, U32)? as usize;
    let encoded = body
        .get(5..5 + size)
        .ok_or_else(|| failure("truncated Start121 stream"))?;
    let stream = kr_wire::kr00967::decode_bytes(encoded).map_err(io::Error::other)?;
    if stream.len() < 44 || stream[0] != 0x18 {
        return Err(failure("invalid Start121 smart stream"));
    }
    let name_size = u32::from_le_bytes(stream[28..32].try_into().expect("4B")) as usize;
    let base_rows = 43usize
        .checked_add(name_size)
        .ok_or_else(|| failure("Start121 name overflow"))?;
    if base_rows > stream.len() {
        return Err(failure("Start121 rows out of bounds"));
    }
    let roomtype = stream[36 + name_size];
    let extra =
        kr_wire::kr00967::start121_mode_extra_len(roomtype, &stream[base_rows..]).unwrap_or(0);
    let rows_at = base_rows + extra;
    let count = usize::from(stream[base_rows - 5]);
    if rows_at + count * 26 > stream.len() {
        return Err(failure("Start121 player rows truncated"));
    }
    let mut out = Vec::with_capacity(count);
    for row in stream[rows_at..rows_at + count * 26].as_chunks::<26>().0 {
        out.push(StartRow {
            slot: row[0],
            spawn: row[2],
            character: u16::from_le_bytes([row[3], row[4]]),
            team: row[5],
        });
    }
    Ok((out, roomtype))
}

fn parse_routes153(body: &[u8], own_slot: u8) -> io::Result<(u32, Vec<(u8, SocketAddrV4)>)> {
    let round_key = get(body, 15, U32)? as u32;
    let mut routes = Vec::new();
    let mut at = 35usize;
    for peer in 0..26u8 {
        if at >= body.len() {
            break;
        }
        let present = get(body, at, U8)?;
        at += 1;
        if present == 1 {
            if at + 18 > body.len() {
                return Err(failure("truncated 153 route entry"));
            }
            let ip = Ipv4Addr::from(get(body, at, U32)? as u32);
            let port = get(body, at + 4, U16)? as u16;
            at += 18;
            if peer != own_slot && !ip.is_unspecified() && port != 0 {
                routes.push((peer, SocketAddrV4::new(ip, port)));
            }
        }
    }
    Ok((round_key, routes))
}

fn ready95_payload() -> Vec<u8> {
    let mut ready = fields(&[(6, U32)]);
    ready.extend([0; 6]);
    ready.extend(fields(&[(1, U8), (0, U32)]));
    ready
}

struct ActiveRound {
    brain: BotBrain,
    round_start: Instant,
    round_key: Option<u32>,
    routes: Vec<(u8, SocketAddrV4)>,
    bomb_serial: u32,
    last_survivor_ms: u64,
    is_hidden_catch: bool,
}

pub(crate) async fn run_bot_peer(
    spec: BotSpawnSpec,
    joined_tx: oneshot::Sender<io::Result<JoinedBotInfo>>,
) {
    let mut joined_tx = Some(joined_tx);
    let outcome = run_bot_peer_inner(spec, &mut joined_tx).await;
    if let Some(tx) = joined_tx.take() {
        let _ = tx.send(Err(outcome.err().unwrap_or_else(|| failure("bot aborted"))));
    }
}

async fn run_bot_peer_inner(
    mut spec: BotSpawnSpec,
    joined_tx: &mut Option<oneshot::Sender<io::Result<JoinedBotInfo>>>,
) -> io::Result<()> {
    let expected_name_949x = kr_wire::kr00967::text949x::encode_name(spec.auth.display_name())?;
    let (
        conn_guard,
        mut wire,
        _companion_guard,
        udp,
        bot_profile_id,
        assigned_slot,
        active_room_session,
        active_room_id,
        initial_ready_sent,
    ) = timeout(CONNECT_DEADLINE, async {
        let conn = ConnGuard(prelogin::connect(&spec.endpoint, spec.server_addr.into()).await?);
        if let BotAuthMode::FriendsGuest { display_name } = &spec.auth {
            let mut uni = conn.0.open_uni().await.map_err(io::Error::other)?;
            let mut meta = Vec::with_capacity(8 + display_name.len());
            meta.extend_from_slice(FRIENDS_GUEST_TAG);
            meta.extend_from_slice(display_name.as_bytes());
            uni.write_all(&meta).await.map_err(io::Error::other)?;
            uni.finish().map_err(io::Error::other)?;
        }

        let mut login = Wire::open(&conn.0, spec.login_port).await?;
        match &spec.auth {
            BotAuthMode::FriendsGuest { .. } => {
                let mut trial = fields(&[(1, U8)]);
                trial.extend([0u8; 16]);
                trial.extend(fields(&[(0, U32), (0x0100_007f, U32)]));
                login.send(62, &trial).await?;
            }
            BotAuthMode::RegisteredAccount {
                login: user,
                password,
                ..
            } => {
                let mut credentials = Zeroizing::new(fields(&[(0, U8), (1, U8)]));
                for (data, key) in [
                    (user.as_bytes(), 0x1122_3344),
                    (password.as_bytes(), 0x4433_2211),
                ] {
                    credentials.extend(fields(&[(data.len() as u64, U16)]));
                    credentials.extend(kr_wire::crypt(data, key, false));
                }
                credentials.extend([0; 16]);
                credentials.extend(fields(&[(0, U32), (0x0200_007f, U32), (0, U8)]));
                login.send(1, &credentials).await?;
            }
        }
        let auth_pkt = login.expect_until(4).await?;
        let (profile_id, claim) = parse_auth_claims(&auth_pkt.payload, &expected_name_949x)?;
        let claim = Zeroizing::new(claim);
        login.send(9, &[0; 8]).await?;
        login.expect_until(15).await?;
        login.expect_until(62).await?;
        login.send(5, &[0; 9]).await?;
        login.expect_until(7).await?;
        login.tx.finish().map_err(io::Error::other)?;

        let mut wire = Wire::open(&conn.0, spec.channel_port).await?;
        wire.send(6, &claim).await?;
        wire.expect_until(17).await?;
        wire.send(67, &fields(&[(0, U16)])).await?;
        wire.expect_until(291).await?;

        let companion = open_companion(&conn.0, spec.relay_addr).await?;
        let udp = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;

        let (active_room_session, active_room_id, slot) =
            if let Some(create) = spec.host_create.as_ref() {
                let title_949x = kr_wire::kr00967::text949x::encode(&create.title)
                    .unwrap_or_else(|_| b"Match".to_vec());
                let mut body = fields(&[(title_949x.len() as u64, U16)]);
                body.extend(kr_wire::kr00967::encode_bytes(&title_949x).map_err(io::Error::other)?);
                body.extend(fields(&[(0, U16)]));
                let values = [0, 0, 5, 8191, 0, 0, 0, u32::MAX, 0, 0, 0, 0];
                body.extend(fields(&values.map(|v| (u64::from(v), U32))));
                body.extend(fields(&[(0, U8); 4]));
                wire.send(81, &body).await?;
                let created = wire.expect_until(86).await?;
                let created_session = get(&created.payload, 1, U16)? as u16;
                if created_session == 0 {
                    return Err(failure("bot create81 returned invalid session 0"));
                }
                let created_id = spec
                    .hub
                    .bot_room_snapshot_by_number(created_session)?
                    .map(|s| s.key.id.0)
                    .unwrap_or(u32::from(created_session));
                (created_session, created_id, 0u8)
            } else {
                // Join waiting room via C->S 82 (supporting optional room password!).
                let mut join_body = fields(&[
                    (u64::from(spec.room_session), U16),
                    (u64::from(spec.room_id), U32),
                    (spec.password_bytes.len() as u64, U16),
                ]);
                if !spec.password_bytes.is_empty() {
                    join_body.extend(
                        kr_wire::kr00967::encode_bytes(&spec.password_bytes)
                            .map_err(io::Error::other)?,
                    );
                }
                join_body.extend(fields(&[(1, U8), (5, U16)]));
                if spec.ai_battle {
                    spec.hub
                        .mark_bot_target(profile_id, spec.room_session, spec.room_id)?;
                }
                wire.send(82, &join_body).await?;
                let join_reply = wire.expect_until(87).await?;
                if get(&join_reply.payload, 0, U8)? != 0 {
                    return Err(failure("bot room join82 rejected"));
                }
                let slot = get(&join_reply.payload, 1, U8)? as u8;
                (spec.room_session, spec.room_id, slot)
            };

        // Complete Waiting Room setup C->S 585 -> S->C 238 + S->C 117.
        // Wait for `table238` first so an in-flight host `C->S 96 -> selected117`
        // cannot be mistaken for our `4000ms` setup `final_batch`, then confirm
        // `Hub` has committed `member.setup = true` before sending `92`/`97`/`95`.
        wire.send(585, &fields(&[(0, U32)])).await?;
        wire.expect_until(238).await?;
        wire.expect_until(117).await?;
        let setup_deadline = Instant::now() + Duration::from_secs(2);
        while !spec
            .hub
            .bot_member_is_setup(active_room_session, profile_id)
        {
            if Instant::now() >= setup_deadline {
                return Err(failure("bot setup commit deadline"));
            }
            tokio::time::sleep(Duration::from_millis(15)).await;
        }

        if spec.player_choices {
            if spec.initial_character != 0 {
                wire.send(
                    92,
                    &fields(&[(0, U8), (u64::from(spec.initial_character), U16)]),
                )
                .await?;
            }
            if spec.initial_team != 0 {
                wire.send(97, &fields(&[(u64::from(spec.initial_team), U8)]))
                    .await?;
            }
        }
        let mut initial_ready = false;
        if spec
            .hub
            .bot_member_needs_ready(active_room_session, profile_id)
        {
            wire.send(95, &ready95_payload()).await?;
            initial_ready = true;
        }
        Ok((
            conn,
            wire,
            companion,
            udp,
            profile_id,
            slot,
            active_room_session,
            active_room_id,
            initial_ready,
        ))
    })
    .await??;

    if let Some(tx) = joined_tx.take() {
        let _ = tx.send(Ok(JoinedBotInfo {
            wire_id: bot_profile_id,
            slot: assigned_slot,
            room_session: active_room_session,
            room_id: active_room_id,
        }));
    }

    let host_autostart_min = spec.host_create.as_ref().map(|c| c.min_members_to_start);
    let mut autostart_ready_since: Option<Instant> = None;
    let mut last_start_sent: Option<Instant> = None;
    let mut current_difficulty = *spec.difficulty_rx.borrow_and_update();
    let mut difficulty_closed = false;
    let mut last_ready_sent: Option<Instant> = initial_ready_sent.then(Instant::now);
    let mut pending_floor: Option<crate::pickups::Catalog> = None;
    let mut active_round: Option<ActiveRound> = None;
    let mut in_waiting_room = true;
    let mut life_tick: u32 = 100;
    let mut tick_timer = tokio::time::interval(Duration::from_millis(40));
    tick_timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut udp_buf = [0u8; 128];

    loop {
        if *spec.leave_rx.borrow() {
            if in_waiting_room {
                let _ = wire.send(86, &[]).await;
                let _ = timeout(Duration::from_millis(400), wire.expect_until(241)).await;
            }
            drop(conn_guard);
            return Ok(());
        }

        tokio::select! {
            biased;
            leave_res = spec.leave_rx.changed() => {
                if leave_res.is_err() || *spec.leave_rx.borrow() {
                    if in_waiting_room {
                        let _ = wire.send(86, &[]).await;
                        let _ = timeout(Duration::from_millis(400), wire.expect_until(241)).await;
                    }
                    drop(conn_guard);
                    return Ok(());
                }
            }
            changed = spec.difficulty_rx.changed(), if !difficulty_closed => {
                if changed.is_ok() {
                    current_difficulty = *spec.difficulty_rx.borrow_and_update();
                    if let Some(round) = active_round.as_mut() {
                        round.brain.set_difficulty(current_difficulty);
                    }
                } else {
                    difficulty_closed = true;
                }
            }
            udp_res = udp.recv_from(&mut udp_buf), if active_round.is_some() => {
                if let Ok((n, _src)) = udp_res
                    && let Some(peer_udp) = decode_udp_movement(&udp_buf[..n])
                    && let Some(round) = active_round.as_mut()
                {
                    let now_ms = round.round_start.elapsed().as_millis() as u64;
                    round.brain.on_peer_udp(peer_udp, now_ms);
                }
            }
            pkt_res = wire.recv_next() => {
                let pkt = match pkt_res {
                    Ok(pkt) => pkt,
                    Err(_) => return Ok(()),
                };
                match pkt.opcode {
                    // Kicked (`C->S 102`) or slot closed (`C->S 101`) or returned to Lobby (`241`).
                    // Never auto-rejoin!
                    107 => {
                        if pkt.payload.len() >= 5 {
                            let removed_slot = get(&pkt.payload, 0, U8).unwrap_or(255) as u8;
                            let removed_id = get(&pkt.payload, 1, U32).unwrap_or(0) as u32;
                            if removed_slot == assigned_slot || removed_id == bot_profile_id {
                                return Ok(());
                            }
                            if let Some(round) = active_round.as_mut() {
                                let now_ms = round.round_start.elapsed().as_millis() as u64;
                                round
                                    .brain
                                    .on_peer_life170(20, removed_slot, None, None, now_ms);
                            }
                        }
                    }
                    241 => {
                        return Ok(());
                    }
                    110 | 117 => {
                        if pkt.opcode == 110 && pkt.payload.len() >= 5 {
                            let slot = get(&pkt.payload, 0, U8).unwrap_or(255) as u8;
                            let flags = get(&pkt.payload, 1, U32).unwrap_or(0);
                            if slot == assigned_slot && (flags & 4) != 0 {
                                last_ready_sent = None;
                            }
                        }
                        // Any choice or map change in Waiting Room clears guest readiness in `room.rs`.
                        // Re-assert Ready (`C->S 95`) iff `Hub` confirms we are an idle non-host unready member
                        // and no `95` is already in flight on our QUIC stream!
                        if in_waiting_room
                            && !last_ready_sent
                                .is_some_and(|t| t.elapsed() < Duration::from_millis(600))
                            && spec
                                .hub
                                .bot_member_needs_ready(active_room_session, bot_profile_id)
                        {
                            wire.send(95, &ready95_payload()).await?;
                            last_ready_sent = Some(Instant::now());
                        }
                    }
                    582 => {
                        let parsed = crate::pickups::Catalog::from_floor_for_grid(
                            &pkt.payload,
                            crate::terrain::STANDARD_SIZE,
                        )
                        .or_else(|_| {
                            crate::pickups::Catalog::from_floor_for_grid(
                                &pkt.payload,
                                crate::terrain::BIG_BATTLE_SIZE,
                            )
                        })
                        .ok();
                        pending_floor = parsed;
                    }
                    121 => {
                        in_waiting_room = false;
                        last_ready_sent = None;
                        let (rows, roomtype) = parse_start121_rows(&pkt.payload)?;
                        let own = rows
                            .iter()
                            .copied()
                            .find(|r| r.slot == assigned_slot)
                            .unwrap_or(StartRow {
                                slot: assigned_slot,
                                spawn: assigned_slot.min(7),
                                character: spec.initial_character,
                                team: spec.initial_team,
                            });
                        let is_hidden_catch =
                            kr_wire::kr00967::hidden_catch::is_hidden_catch_room_mode(roomtype);
                        let map_snap = spec
                            .hub
                            .bot_round_map_snapshot(active_room_session, own.character)?
                            .unwrap_or_else(super::manager::BotRoomMapSnapshot::fallback);
                        let mut world = BrainWorld::from_terrain_arrays(
                            map_snap.width,
                            map_snap.height,
                            &map_snap.kinds,
                            &map_snap.hits,
                            &map_snap.ray_barriers,
                            &map_snap.ray_ports,
                            map_snap.disable_bombs || is_hidden_catch,
                        );
                        world.set_exploding_boxes(&map_snap.exploding_boxes);
                        if let Some(floor) = pending_floor.take() {
                            for (index, row, col, kind) in floor.visible_items() {
                                world.items.insert(
                                    index,
                                    FloorItem {
                                        index,
                                        row,
                                        col,
                                        kind,
                                        revealed: true,
                                    },
                                );
                            }
                            for (index, row, col, kind) in floor.hidden_items() {
                                world.items.insert(
                                    index,
                                    FloorItem {
                                        index,
                                        row,
                                        col,
                                        kind,
                                        revealed: false,
                                    },
                                );
                            }
                        }
                        let spawn_coords = |spawn_idx: u8| -> (u8, u8) {
                            if let Some(&[col, row]) = map_snap.spawns.get(usize::from(spawn_idx)) {
                                (
                                    row.min(map_snap.height.saturating_sub(1)),
                                    col.min(map_snap.width.saturating_sub(1)),
                                )
                            } else {
                                (0, 0)
                            }
                        };
                        for peer_row in &rows {
                            if peer_row.slot != own.slot {
                                let (pr, pc) = spawn_coords(peer_row.spawn);
                                let (px, py) = tile_center_pixels(pr, pc);
                                world.peers.insert(
                                    peer_row.slot,
                                    PeerStatus {
                                        slot: peer_row.slot,
                                        team: peer_row.team,
                                        pixel_x: px,
                                        pixel_y: py,
                                        row: pr,
                                        col: pc,
                                        prev_tile: None,
                                        life: PeerLifeState::Alive,
                                        last_seen_ms: 0,
                                    },
                                );
                            }
                        }
                        let (spawn_row, spawn_col) = spawn_coords(own.spawn);
                        let seed = (u64::from(bot_profile_id) << 32)
                            ^ (spec.bot_index as u64).wrapping_mul(0x9E37_79B9);
                        let mut brain = BotBrain::new(
                            own.slot,
                            own.team,
                            current_difficulty,
                            spawn_row,
                            spawn_col,
                            world,
                            seed,
                        );
                        brain.stats = map_snap.stats;
                        brain.needle_supported = map_snap.needle_supported;
                        brain.rescue_supported = map_snap.rescue_supported;
                        brain.shield_supported = map_snap.shield_supported;
                        if current_difficulty.profile().use_active_items {
                            brain.has_needle = map_snap.needle_supported;
                            // No free starter Shield: bots must pick up Shield 151 like humans.
                            brain.shield_charges = 0;
                        }

                        active_round = Some(ActiveRound {
                            brain,
                            round_start: Instant::now(),
                            round_key: None,
                            routes: Vec::new(),
                            bomb_serial: 1,
                            last_survivor_ms: 0,
                            is_hidden_catch,
                        });

                        // Acknowledge map load & report local UDP socket port via C->S 99.
                        wire.send(
                            99,
                            &fields(&[
                                (0, U32),
                                (0, U32),
                                (udp.local_addr()?.port().into(), U16),
                                (0, U32),
                                (0, U16),
                                (0, U8),
                                (0, U8),
                                (0, U8),
                                (0, U32),
                            ]),
                        )
                        .await?;
                    }
                    153 => {
                        if let Some(round) = active_round.as_mut() {
                            let (rkey, routes) = parse_routes153(&pkt.payload, round.brain.slot)?;
                            round.round_key = Some(rkey);
                            round.routes = routes;
                            round.round_start = Instant::now();
                            round
                                .brain
                                .set_start_freeze_ms(super::brain::ROUND_START_FREEZE_MS);
                            if round.is_hidden_catch {
                                wire.send(
                                    kr_wire::kr00967::hidden_catch::HC_C2S_READY_240,
                                    &[0; 4],
                                )
                                .await?;
                            } else {
                                // Emit initial spawn UDP frame & survivor witness 21 immediately.
                                if let Some(frame17) =
                                    round.brain.step_udp_movement(0, rkey, bot_profile_id)
                                {
                                    for &(_, addr) in &round.routes {
                                        let _ = udp.send_to(&frame17, addr).await;
                                    }
                                }
                                life_tick = life_tick.wrapping_add(1);
                                send_survivor21(
                                    &mut wire,
                                    round.brain.slot,
                                    round.brain.pixel_x.max(0) as u16,
                                    round.brain.pixel_y.max(0) as u16,
                                    life_tick,
                                )
                                .await?;
                            }
                        }
                    }
                    159 => {
                        if let Some(round) = active_round.as_mut()
                            && round.round_key.is_some()
                            && pkt.payload.len() >= 26
                        {
                            let owner = get(&pkt.payload, 1, U8).unwrap_or(0) as u8;
                            let row = get(&pkt.payload, 16, U8).unwrap_or(0) as u8;
                            let col = get(&pkt.payload, 17, U8).unwrap_or(0) as u8;
                            let power = get(&pkt.payload, 18, U8).unwrap_or(1) as u8;
                            let flags = get(&pkt.payload, 23, U8).unwrap_or(0) as u8;
                            let id_off = if (flags & 0x03) != 0 { 31 } else { 24 };
                            let id = if pkt.payload.len() >= id_off + 2 {
                                get(&pkt.payload, id_off, U16).unwrap_or(0) as u16
                            } else {
                                0
                            };
                            if id != 0 {
                                let now_ms = round.round_start.elapsed().as_millis() as u64;
                                round
                                    .brain
                                    .on_bomb_spawned(id, owner, row, col, power, now_ms);
                            }
                        }
                    }
                    158 => {
                        if let Some(round) = active_round.as_mut()
                            && let Some(rkey) = round.round_key
                            && pkt.payload.len() >= 3
                        {
                            let id = get(&pkt.payload, 1, U16).unwrap_or(0) as u16;
                            if id != 0 {
                                let now_ms = round.round_start.elapsed().as_millis() as u64;
                                let actions = round.brain.on_bomb_exploded(id, now_ms);
                                dispatch_brain_actions(
                                    &mut wire,
                                    round,
                                    rkey,
                                    &mut life_tick,
                                    actions,
                                )
                                .await?;
                            }
                        }
                    }
                    162 => {
                        if let Some(round) = active_round.as_mut()
                            && let Ok(mv) = kr_wire::kr00967::BombMotion162::decode(&pkt.payload)
                        {
                            let now_ms = round.round_start.elapsed().as_millis() as u64;
                            round.brain.on_bomb_moved162(
                                mv.bomb_id,
                                mv.target_row,
                                mv.target_column,
                                now_ms,
                            );
                        }
                    }
                    164 => {
                        if let Some(round) = active_round.as_mut()
                            && let Ok(mv) = kr_wire::kr00967::decode_block_move123(&pkt.payload)
                        {
                            round.brain.on_block_move164(
                                mv.from_row,
                                mv.from_col,
                                mv.to_row,
                                mv.to_col,
                            );
                        }
                    }
                    165 => {
                        if let Some(round) = active_round.as_mut()
                            && pkt.payload.len() >= 11
                        {
                            let slot = get(&pkt.payload, 2, U8).unwrap_or(255) as u8;
                            let index = get(&pkt.payload, 5, U32).unwrap_or(0) as u32;
                            let kind = get(&pkt.payload, 9, U16).unwrap_or(0) as u16;
                            round.brain.on_item_picked_up(slot, index, kind);
                        }
                    }
                    170 => {
                        if let Some(round) = active_round.as_mut()
                            && pkt.payload.len() >= 2
                        {
                            let subtype = get(&pkt.payload, 0, U8).unwrap_or(255) as u8;
                            let slot = get(&pkt.payload, 1, U8).unwrap_or(255) as u8;
                            let (px, py) = if pkt.payload.len() >= 6 && subtype != 20 {
                                (
                                    get(&pkt.payload, 2, U16).ok().map(|v| v as u16),
                                    get(&pkt.payload, 4, U16).ok().map(|v| v as u16),
                                )
                            } else {
                                (None, None)
                            };
                            let now_ms = round.round_start.elapsed().as_millis() as u64;
                            round.brain.on_peer_life170(subtype, slot, px, py, now_ms);
                        }
                    }
                    175 => {
                        active_round = None;
                        let mut tail = fields(&[(0, U8), (1, U8)]);
                        tail.extend([0; 20]);
                        wire.send(202, &tail).await?;
                    }
                    180 => {
                        active_round = None;
                        in_waiting_room = true;
                        last_ready_sent = None;
                        wire.send(585, &fields(&[(0, U32)])).await?;
                    }
                    _ => {}
                }
            }
            _ = tick_timer.tick() => {
                if in_waiting_room {
                    if !last_ready_sent.is_some_and(|t| t.elapsed() < Duration::from_millis(600))
                        && spec
                            .hub
                            .bot_member_needs_ready(active_room_session, bot_profile_id)
                    {
                        wire.send(95, &ready95_payload()).await?;
                        last_ready_sent = Some(Instant::now());
                    }
                    if let Some(min_members) = host_autostart_min {
                        if spec.hub.bot_host_ready_to_autostart(
                            active_room_session,
                            bot_profile_id,
                            min_members,
                        ) {
                            let since = *autostart_ready_since.get_or_insert_with(Instant::now);
                            if since.elapsed() >= Duration::from_millis(450)
                                && !last_start_sent
                                    .is_some_and(|t| t.elapsed() < Duration::from_millis(1500))
                            {
                                wire.send(104, &[0; 20]).await?;
                                last_start_sent = Some(Instant::now());
                            }
                        } else {
                            autostart_ready_since = None;
                        }
                    }
                    continue;
                }
                if let Some(round) = active_round.as_mut()
                    && !round.is_hidden_catch
                    && let Some(rkey) = round.round_key
                {
                    let now_ms = round.round_start.elapsed().as_millis() as u64;
                    let actions = round.brain.poll_actions(now_ms);
                    if !actions.is_empty() {
                        dispatch_brain_actions(
                            &mut wire,
                            round,
                            rkey,
                            &mut life_tick,
                            actions,
                        )
                        .await?;
                    }
                    if let Some(frame17) =
                        round.brain.step_udp_movement(now_ms, rkey, bot_profile_id)
                    {
                        for &(_, addr) in &round.routes {
                            let _ = udp.send_to(&frame17, addr).await;
                        }
                    }
                    if round.brain.life == BotLifeState::Alive
                        && now_ms.saturating_sub(round.last_survivor_ms) >= 1200
                    {
                        round.last_survivor_ms = now_ms;
                        life_tick = life_tick.wrapping_add(1);
                        send_survivor21(
                            &mut wire,
                            round.brain.slot,
                            round.brain.pixel_x.max(0) as u16,
                            round.brain.pixel_y.max(0) as u16,
                            life_tick,
                        )
                        .await?;
                    }
                }
            }
        }
    }
}

async fn send_survivor21(
    wire: &mut Wire,
    slot: u8,
    pixel_x: u16,
    pixel_y: u16,
    tick: u32,
) -> io::Result<()> {
    let body = fields(&[
        (21, U8),
        (u64::from(slot), U8),
        (u64::from(pixel_x), U16),
        (u64::from(pixel_y), U16),
        (u64::from(tick), U32),
        (0, U32),
    ]);
    wire.send(127, &body).await
}

async fn dispatch_brain_actions(
    wire: &mut Wire,
    round: &mut ActiveRound,
    round_key: u32,
    life_tick: &mut u32,
    actions: Vec<BotAction>,
) -> io::Result<()> {
    let slot = round.brain.slot;
    for action in actions {
        match action {
            BotAction::PlaceBomb118 { row, col, power } => {
                let serial = round.bomb_serial;
                round.bomb_serial = round.bomb_serial.wrapping_add(1).max(1);
                let body = fields(&[
                    (u64::from(round_key), U32),
                    (0, U8),
                    (u64::from(slot), U8),
                    (u64::from(serial), U32),
                    (u64::from(row), U8),
                    (u64::from(col), U8),
                    (1, U8),
                    (0, U8),
                    (0, U8),
                    (0, U8),
                    (u64::from(power), U8),
                    (1, U32),
                    (0, U8),
                ]);
                wire.send(118, &body).await?;
            }
            BotAction::ClaimItem124 {
                index,
                row,
                col,
                kind,
            } => {
                *life_tick = life_tick.wrapping_add(1);
                let body = fields(&[
                    (0, U8),
                    (u64::from(slot), U8),
                    (u64::from(row), U8),
                    (u64::from(col), U8),
                    (u64::from(index), U32),
                    (u64::from(kind), U16),
                    (u64::from(*life_tick), U32),
                    (u64::from(round_key), U32),
                    (0, U8),
                ]);
                wire.send(124, &body).await?;
            }
            BotAction::SendTrap17 { pixel_x, pixel_y } => {
                *life_tick = life_tick.wrapping_add(1);
                let mut body = fields(&[
                    (17, U8),
                    (u64::from(slot), U8),
                    (u64::from(pixel_x), U16),
                    (u64::from(pixel_y), U16),
                    (u64::from(*life_tick), U32),
                    (0, U32),
                    (14, U32),
                ]);
                let mut transient = [0u8; 14];
                transient[0] = 24;
                transient[1..5].copy_from_slice(&9u32.to_le_bytes());
                transient[10..14].copy_from_slice(&7u32.to_le_bytes());
                body.extend(kr_wire::kr00967::encode_bytes(&transient).map_err(io::Error::other)?);
                wire.send(127, &body).await?;
            }
            BotAction::SendDeath19 {
                pixel_x,
                pixel_y,
                drops,
            } => {
                *life_tick = life_tick.wrapping_add(1);
                let transient = encode_death19_stream(&drops);
                let mut body = fields(&[
                    (19, U8),
                    (u64::from(slot), U8),
                    (u64::from(pixel_x), U16),
                    (u64::from(pixel_y), U16),
                    (u64::from(*life_tick), U32),
                    (0, U32),
                    (transient.len() as u64, U32),
                ]);
                body.extend(kr_wire::kr00967::encode_bytes(&transient).map_err(io::Error::other)?);
                wire.send(127, &body).await?;
            }
            BotAction::SendRescue18 {
                rescuer_slot,
                pixel_x,
                pixel_y,
            } => {
                *life_tick = life_tick.wrapping_add(1);
                let mut body = fields(&[
                    (18, U8),
                    (u64::from(slot), U8),
                    (u64::from(pixel_x), U16),
                    (u64::from(pixel_y), U16),
                    (u64::from(*life_tick), U32),
                    (0, U32),
                    (10, U32),
                ]);
                let mut raw = [0u8; 10];
                raw[..6].copy_from_slice(&[24, 5, 0, 0, 0, 0]);
                raw[6..10].copy_from_slice(&u32::from(rescuer_slot).to_le_bytes());
                body.extend(kr_wire::kr00967::encode_bytes(&raw).map_err(io::Error::other)?);
                wire.send(127, &body).await?;
            }
            BotAction::SendNeedleEscape { pixel_x, pixel_y } => {
                *life_tick = life_tick.wrapping_add(1);
                let tick = *life_tick;
                let stage1 = fields(&[
                    (1, U8),
                    (u64::from(slot), U8),
                    (u64::from(pixel_x), U16),
                    (u64::from(pixel_y), U16),
                    (u64::from(tick), U32),
                    (0, U32),
                ]);
                let consume0 = fields(&[
                    (0, U8),
                    (u64::from(slot), U8),
                    (u64::from(pixel_x), U16),
                    (u64::from(pixel_y), U16),
                    (u64::from(tick), U32),
                    (0, U32),
                    (1, U8),
                    (145, U16),
                    (0, U8),
                    (0, U32),
                ]);
                wire.send(127, &stage1).await?;
                wire.send(127, &consume0).await?;
            }
            BotAction::UseShield127 { pixel_x, pixel_y } => {
                *life_tick = life_tick.wrapping_add(1);
                let body = fields(&[
                    (0, U8),
                    (u64::from(slot), U8),
                    (u64::from(pixel_x), U16),
                    (u64::from(pixel_y), U16),
                    (u64::from(*life_tick), U32),
                    (0, U32),
                    (1, U8),
                    (151, U16),
                    (0, U8),
                    (0, U32),
                ]);
                wire.send(127, &body).await?;
            }
        }
    }
    Ok(())
}

/// Encode the KR 00967 `C->S 127/sub19` death transient stream:
/// `[24, stream_len_u32, 0, killer_slot_u32, count_u8, count*(index_u32, kind_u16, row, col)]`.
/// - `kr-wire`'s `death_peer_tail` rotates each 8-byte entry into `S->C 170/sub19`
///   order `(row, col, index_u32, kind_u16)` for `CA.exe` `0x1403e90`.
/// - Uses `u32::MAX` (`NO_KILLER`) so `CA.exe` `0x00e8696c` does not credit slot 0.
/// - Drops any `index >= MAX_CLIENT_ITEM_INDEX` (`1000`) because `CA.exe` `0x011902b0`
///   and `0x01190470` write `[esi + index * 0x14 + ...]` without bounds checks.
pub(crate) fn encode_death19_stream(drops: &[(u8, u8, u32, u16)]) -> Vec<u8> {
    let valid: Vec<(u8, u8, u32, u16)> = drops
        .iter()
        .copied()
        .filter(|&(_, _, index, _)| index < crate::pickups::MAX_CLIENT_ITEM_INDEX)
        .take(u8::MAX as usize)
        .collect();
    let stream_len = 6 + valid.len() * 8;
    let mut transient = Vec::with_capacity(5 + stream_len);
    transient.push(24);
    transient.extend_from_slice(&(stream_len as u32).to_le_bytes());
    transient.push(0);
    transient.extend_from_slice(&u32::MAX.to_le_bytes());
    transient.push(valid.len() as u8);
    for (row, col, index, kind) in valid {
        transient.extend_from_slice(&index.to_le_bytes());
        transient.extend_from_slice(&kind.to_le_bytes());
        transient.push(row);
        transient.push(col);
    }
    transient
}
