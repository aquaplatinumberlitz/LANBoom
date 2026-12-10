//! Short-code rendezvous over configured Nostr mailboxes (with PBKDF2-HMAC-SHA256
//! key stretching) and local LAN mDNS/UDP probes. The Nostr mailbox sees only a
//! stretched index, ephemeral signing key and AEAD ciphertext; no LAN addresses.
use crate::{
    CodeError, DirectRoomInvite, Endpoint, EndpointId, Invite, LanRoomInvite, ParsedInvite,
    RelayMode, RelayUrl, ServerShortInvite, extract_invite,
    room::{Discovery, LanProbe, Route},
};
use data_encoding::{BASE64URL_NOPAD, HEXLOWER};
use nostr_sdk::prelude::*;
use ring::{
    aead, pbkdf2,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{
    io,
    net::SocketAddr,
    num::NonZeroU32,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const KIND: Kind = Kind::Custom(30078);
const ROOM_TTL: u64 = 900;
const SERVER_TTL: u64 = 3600;
const CLOCK_SKEW: u64 = 900;
const LIMIT: usize = 2048;
const CONNECT: Duration = Duration::from_secs(3);
const LOOKUP: Duration = Duration::from_secs(4);
const LAN_LOOKUP: Duration = Duration::from_secs(2);
const PBKDF2_ITERS: NonZeroU32 = NonZeroU32::new(100_000).expect("nonzero PBKDF2 iterations");

pub const DEFAULT_RELAYS: [&str; 4] = [
    "wss://relay.damus.io",
    "wss://nostr.mom",
    "wss://nos.lol",
    "wss://relay.primal.net",
];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RoomRecord {
    node: EndpointId,
    relay: RelayUrl,
    expires: u64,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ServerRecord {
    node: EndpointId,
    tls_sha256: [u8; 32],
    expires: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    relay: Option<RelayUrl>,
}

/// Resolved route for a `BoomServer` (`SV-...` or `S1-...`), carrying all
/// discovered LAN IPv4 hints (for direct LAN/same-host dialing) and an optional
/// verified iroh relay URL published in the server's encrypted Nostr record.
#[derive(Clone, Debug)]
pub struct ServerRoute {
    pub invite: Invite,
    pub hints: Vec<SocketAddr>,
    pub relay: Option<RelayUrl>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RoomInput {
    Room(Invite),
    Lan(LanRoomInvite),
    Direct(DirectRoomInvite),
}

fn clock() -> io::Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(io::Error::other)
}

fn key_error(_: ring::error::Unspecified) -> io::Error {
    io::Error::other("mailbox record")
}

/// Stretch a short human-readable invite token with 100,000 rounds of
/// PBKDF2-HMAC-SHA256 into a `(mailbox_index_hex, ChaCha20-Poly1305 key)` pair.
fn derive_mailbox_material(
    domain_salt: &[u8],
    secret_token: &str,
) -> io::Result<(String, aead::LessSafeKey)> {
    let mut derived = [0u8; 64];
    pbkdf2::derive(
        pbkdf2::PBKDF2_HMAC_SHA256,
        PBKDF2_ITERS,
        domain_salt,
        secret_token.as_bytes(),
        &mut derived,
    );
    let idx = HEXLOWER.encode(&derived[..32]);
    let unbound =
        aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &derived[32..64]).map_err(key_error);
    derived.fill(0);
    Ok((idx, aead::LessSafeKey::new(unbound?)))
}

/// Derive a deterministic NIP-33 author keypair from the PBKDF2-stretched mailbox
/// index so refreshes replace the single `(author, kind=30078, d=idx)` slot in place
/// and `resolve` hits every Nostr relay's primary `(author, kind, d)` index in O(1).
fn derive_nostr_keys(author_domain: &[u8], idx: &str) -> io::Result<Keys> {
    for ctr in 0u8..=4 {
        let mut salt = Vec::with_capacity(author_domain.len() + 1);
        salt.extend_from_slice(author_domain);
        salt.push(ctr);
        let mut seed = [0u8; 32];
        pbkdf2::derive(
            pbkdf2::PBKDF2_HMAC_SHA256,
            NonZeroU32::new(1).expect("nonzero"),
            &salt,
            idx.as_bytes(),
            &mut seed,
        );
        let res = nostr_sdk::SecretKey::from_slice(&seed);
        seed.fill(0);
        if let Ok(sk) = res {
            return Ok(Keys::new(sk));
        }
    }
    Err(io::Error::other("nostr key derivation"))
}

fn room_secret_token(code: &Invite) -> io::Result<String> {
    match code {
        Invite::Room(commitment) => Ok(commitment.mailbox_token()),
        Invite::Server { .. } => Err(io::Error::other("not a room invite")),
    }
}

fn seal_payload<T: Serialize>(
    domain_salt: &[u8],
    secret_token: &str,
    record: &T,
) -> io::Result<(String, String)> {
    let (idx, key) = derive_mailbox_material(domain_salt, secret_token)?;
    let mut body = serde_json::to_vec(record)?;
    let mut nonce = [0; 12];
    SystemRandom::new().fill(&mut nonce).map_err(key_error)?;
    key.seal_in_place_append_tag(
        aead::Nonce::assume_unique_for_key(nonce),
        aead::Aad::from(idx.as_str()),
        &mut body,
    )
    .map_err(key_error)?;
    let mut packet = nonce.to_vec();
    packet.extend(body);
    Ok((idx, BASE64URL_NOPAD.encode(&packet)))
}

fn open_payload<T: for<'de> Deserialize<'de>>(
    idx: &str,
    key: &aead::LessSafeKey,
    encrypted: &str,
) -> io::Result<T> {
    if !(40..=LIMIT).contains(&encrypted.len()) {
        return Err(io::Error::other("mailbox length"));
    }
    let mut bytes = BASE64URL_NOPAD
        .decode(encrypted.as_bytes())
        .map_err(io::Error::other)?;
    let (nonce, body) = bytes.split_at_mut(12);
    let plain = key
        .open_in_place(
            aead::Nonce::assume_unique_for_key(nonce.try_into().expect("12-byte nonce")),
            aead::Aad::from(idx),
            body,
        )
        .map_err(key_error)?;
    serde_json::from_slice(plain).map_err(io::Error::other)
}

fn seal_room(code: &Invite, record: &RoomRecord) -> io::Result<(String, String)> {
    let token = room_secret_token(code)?;
    seal_payload(b"boom-kr/PR/mailbox/v2", &token, record)
}

fn open_room(
    code: &Invite,
    idx: &str,
    key: &aead::LessSafeKey,
    encrypted: &str,
    now: u64,
) -> io::Result<Route> {
    let record: RoomRecord = open_payload(idx, key, encrypted)?;
    if !code.matches_node(record.node)
        || !(now.saturating_add(1)..=now.saturating_add(ROOM_TTL + CLOCK_SKEW))
            .contains(&record.expires)
        || !RelayMode::Default.relay_map().contains(&record.relay)
    {
        return Err(io::Error::other(
            "room mailbox record expired or mismatched",
        ));
    }
    Ok(Route {
        node: record.node,
        addresses: Vec::new(),
        relay: Some(record.relay),
    })
}

fn seal_server(code: &ServerShortInvite, record: &ServerRecord) -> io::Result<(String, String)> {
    seal_payload(b"boom-kr/SV/mailbox/v1", &code.to_string(), record)
}

fn open_server(
    code: &ServerShortInvite,
    idx: &str,
    key: &aead::LessSafeKey,
    encrypted: &str,
    now: u64,
) -> io::Result<(Invite, Option<RelayUrl>)> {
    let record: ServerRecord = open_payload(idx, key, encrypted)?;
    if !code.matches(record.node, &record.tls_sha256)
        || !(now.saturating_add(1)..=now.saturating_add(SERVER_TTL + CLOCK_SKEW))
            .contains(&record.expires)
    {
        return Err(io::Error::other(
            "server mailbox record expired or mismatched",
        ));
    }
    let relay = record
        .relay
        .filter(|r| RelayMode::Default.relay_map().contains(r));
    Ok((
        Invite::Server {
            node: record.node,
            tls_sha256: record.tls_sha256,
        },
        relay,
    ))
}

async fn client_with_relays_and_keys(relays: &[String], keys: Keys) -> io::Result<Client> {
    if relays.len() > DEFAULT_RELAYS.len() {
        return Err(io::Error::other("directory relays"));
    }
    let client = Client::new(keys);
    let mut added = false;
    for url in relays
        .iter()
        .filter(|url| url.starts_with("wss://") && url.len() <= 256)
    {
        if let Ok(true) = client.add_relay(url).await {
            added = true;
        }
    }
    if !added {
        return Err(io::Error::other("directory has no usable relay"));
    }
    Ok(client)
}

#[cfg(test)]
async fn client_with_relays(relays: &[String]) -> io::Result<Client> {
    client_with_relays_and_keys(relays, Keys::generate()).await
}

async fn client_with_keys(relays: &[String], keys: Keys) -> io::Result<Client> {
    let client = client_with_relays_and_keys(relays, keys).await?;
    client.connect().await;
    client.wait_for_connection(CONNECT).await;
    Ok(client)
}

async fn client(relays: &[String]) -> io::Result<Client> {
    client_with_keys(relays, Keys::generate()).await
}

/// Parse `PR-...`, `O1-1-...`, or legacy `O1D-1-...` room codes directly.
pub fn parse_room_or_direct(input: &str) -> Result<Result<Invite, DirectRoomInvite>, CodeError> {
    if input.trim_start().starts_with("O1D-") {
        return input.parse().map(Err);
    }
    match input.parse()? {
        room @ Invite::Room(_) => Ok(Ok(room)),
        Invite::Server { .. } => Err(CodeError::Format),
    }
}

/// Parse any room code (`PR-...`, `LAN-...`, `O1-1-...`, `O1D-1-...`), including
/// when embedded inside a `lanboom://join/...` link or a chat message.
pub fn parse_room_input(input: &str) -> Result<RoomInput, CodeError> {
    let trimmed = input.trim();
    if trimmed.starts_with("O1D-") {
        return trimmed.parse().map(RoomInput::Direct);
    }
    if trimmed
        .get(..4)
        .is_some_and(|head| head.eq_ignore_ascii_case("lan-"))
    {
        return trimmed.parse().map(RoomInput::Lan);
    }
    if let Ok(inv) = trimmed.parse::<Invite>() {
        return match inv {
            Invite::Room(_) => Ok(RoomInput::Room(inv)),
            Invite::Server { .. } => Err(CodeError::Format),
        };
    }
    // Check explicit version errors before falling back to chat scanning.
    if trimmed.starts_with("O1-") {
        let _ = trimmed.parse::<Invite>()?;
    }
    match extract_invite(trimmed) {
        Some(ParsedInvite::Room(inv)) => Ok(RoomInput::Room(inv)),
        Some(ParsedInvite::RoomLan(lan)) => Ok(RoomInput::Lan(lan)),
        Some(ParsedInvite::RoomDirectLegacy(dir)) => Ok(RoomInput::Direct(dir)),
        _ => Err(CodeError::Format),
    }
}

/// Resolve a direct hint immediately, probe a `LAN-...` code over UDP, or look
/// up a `PR-...` / `O1-1-...` code on LAN mDNS then Nostr.
pub async fn resolve_any(input: &str, relays: &[String]) -> io::Result<(Invite, Route)> {
    let parsed =
        parse_room_input(input).map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
    match parsed {
        RoomInput::Direct(direct) => Ok((direct.invite(), direct.route())),
        RoomInput::Lan(lan) => {
            let route = LanProbe::resolve(&lan).await?;
            Ok((Invite::room(route.node), route))
        }
        RoomInput::Room(code) => {
            if let Ok(discovery) = Discovery::new()
                && let Ok(routes) = discovery.rooms(LAN_LOOKUP).await
                && let Some(route) = routes
                    .into_iter()
                    .find(|route| code.matches_node(route.node))
            {
                return Ok((code, route));
            }
            let route = resolve(&code, relays).await?;
            Ok((code, route))
        }
    }
}

pub async fn publish(endpoint: Endpoint, relays: Vec<String>) -> io::Result<()> {
    let code = Invite::room(endpoint.id());
    let token = room_secret_token(&code)?;
    let (idx, _) = derive_mailbox_material(b"boom-kr/PR/mailbox/v2", &token)?;
    let author = derive_nostr_keys(b"boom-kr/PR/author/v1", &idx)?;
    let client = client_with_keys(&relays, author).await?;
    loop {
        endpoint.online().await;
        client.connect().await;
        if let Some(relay) = endpoint.addr().relay_urls().next() {
            let expires = clock()?.saturating_add(ROOM_TTL);
            let record = RoomRecord {
                node: endpoint.id(),
                relay: relay.clone(),
                expires,
            };
            let (idx, ciphertext) = seal_room(&code, &record)?;
            let event = EventBuilder::new(KIND, ciphertext).tags([
                Tag::identifier(idx),
                Tag::expiration(Timestamp::from(expires)),
            ]);
            let _ = tokio::time::timeout(LOOKUP, client.send_event_builder(event)).await;
        }
        tokio::time::sleep(Duration::from_secs(35)).await;
    }
}

pub async fn resolve(code: &Invite, relays: &[String]) -> io::Result<Route> {
    let token = room_secret_token(code)?;
    let (idx, key) = derive_mailbox_material(b"boom-kr/PR/mailbox/v2", &token)?;
    let author = derive_nostr_keys(b"boom-kr/PR/author/v1", &idx)?;
    let client = client(relays).await?;
    let now = clock()?;
    let filter = Filter::new()
        .author(author.public_key())
        .kind(KIND)
        .identifier(&idx)
        .limit(16);
    let events = tokio::time::timeout(
        LOOKUP + Duration::from_secs(1),
        client.fetch_events(filter, LOOKUP),
    )
    .await
    .map_err(io::Error::other)?;
    client.disconnect().await;
    events
        .map_err(io::Error::other)?
        .iter()
        .take(16)
        .filter(|event| event.content.len() <= LIMIT && event.verify().is_ok())
        .find_map(|event| open_room(code, &idx, &key, &event.content, now).ok())
        .ok_or_else(|| io::Error::other("directory has no current room"))
}

/// Continuously publish a `BoomServer`'s encrypted `{ node, tls_sha256, relay }`
/// record under its short `SV-XXXX-XXXX-XXXX` invite so players only ever type
/// 12 symbols once when adding the server.
pub async fn publish_server(invite: Invite, relays: Vec<String>) -> io::Result<()> {
    publish_server_with_endpoint(invite, None, relays).await
}

/// Same as [`publish_server`], also waiting briefly for the server's iroh
/// endpoint to obtain its home relay URL and embedding it inside the encrypted
/// record (so Internet clients can connect immediately without waiting on
/// `n0_dns`). Retries quickly (`5s -> 15s -> 30s`) if initial publication fails
/// before settling into a 5-minute refresh interval.
pub async fn publish_server_with_endpoint(
    invite: Invite,
    endpoint: Option<Endpoint>,
    relays: Vec<String>,
) -> io::Result<()> {
    let Invite::Server { node, tls_sha256 } = invite else {
        return Err(io::Error::other("expected server invite"));
    };
    let short = ServerShortInvite::from_parts(node, &tls_sha256);
    let (idx, _) = derive_mailbox_material(b"boom-kr/SV/mailbox/v1", &short.to_string())?;
    let author = derive_nostr_keys(b"boom-kr/SV/author/v1", &idx)?;
    let mut consecutive_failures: u32 = 0;
    loop {
        if let Some(ep) = endpoint.as_ref() {
            let _ = tokio::time::timeout(Duration::from_secs(5), ep.online()).await;
        }
        let relay = endpoint
            .as_ref()
            .and_then(|ep| ep.addr().relay_urls().next().cloned())
            .filter(|r| RelayMode::Default.relay_map().contains(r));
        let mut published = false;
        if let Ok(client) = client_with_keys(&relays, author.clone()).await {
            if let Ok(now) = clock() {
                let expires = now.saturating_add(SERVER_TTL);
                let record = ServerRecord {
                    node,
                    tls_sha256,
                    expires,
                    relay,
                };
                if let Ok((idx, ciphertext)) = seal_server(&short, &record) {
                    let event = EventBuilder::new(KIND, ciphertext).tags([
                        Tag::identifier(idx),
                        Tag::expiration(Timestamp::from(expires)),
                    ]);
                    if let Ok(Ok(out)) =
                        tokio::time::timeout(LOOKUP, client.send_event_builder(event)).await
                        && !out.success.is_empty()
                    {
                        published = true;
                    }
                }
            }
            client.disconnect().await;
        }
        if published {
            consecutive_failures = 0;
            tokio::time::sleep(Duration::from_secs(300)).await;
        } else {
            consecutive_failures = consecutive_failures.saturating_add(1);
            let backoff = match consecutive_failures {
                1 => 5,
                2 => 15,
                _ => 30,
            };
            tokio::time::sleep(Duration::from_secs(backoff)).await;
        }
    }
}

async fn lan_find_server_with_retry(short: ServerShortInvite) -> Option<(Invite, Vec<SocketAddr>)> {
    // Two consecutive browse windows (2.5s + 3.5s) handle Windows mDNS cold
    // starts and transient first-packet multicast drops while remaining fast.
    for wait_ms in [2500u64, 3500u64] {
        if let Ok(discovery) = Discovery::new()
            && let Ok(Some(found)) = discovery
                .find_server_addrs(&short, Duration::from_millis(wait_ms))
                .await
        {
            return Some(found);
        }
    }
    None
}

async fn nostr_resolve_server(
    short: ServerShortInvite,
    relays: Vec<String>,
) -> io::Result<(Invite, Option<RelayUrl>)> {
    let effective: Vec<String> = if relays.is_empty() {
        DEFAULT_RELAYS.iter().map(|s| (*s).to_owned()).collect()
    } else {
        relays
    };
    let (idx, key) = derive_mailbox_material(b"boom-kr/SV/mailbox/v1", &short.to_string())?;
    let author = derive_nostr_keys(b"boom-kr/SV/author/v1", &idx)?;
    let client = client(&effective).await?;
    let now = clock()?;
    let filter = Filter::new()
        .author(author.public_key())
        .kind(KIND)
        .identifier(&idx)
        .limit(16);
    let events = tokio::time::timeout(
        LOOKUP + Duration::from_secs(1),
        client.fetch_events(filter, LOOKUP),
    )
    .await
    .map_err(io::Error::other)?;
    client.disconnect().await;
    events
        .map_err(io::Error::other)?
        .iter()
        .take(16)
        .filter(|event| event.content.len() <= LIMIT && event.verify().is_ok())
        .find_map(|event| open_server(&short, &idx, &key, &event.content, now).ok())
        .ok_or_else(|| io::Error::other("directory has no current server for SV code"))
}

/// Resolve either a short `SV-XXXX-XXXX-XXXX` server code (racing continuous
/// LAN mDNS discovery in parallel with Nostr relays so neither slow Windows
/// mDNS nor offline LANs cause spurious failures) or a full self-contained
/// `S1-1-...` server code.
pub async fn resolve_server_route(input: &str, relays: &[String]) -> io::Result<ServerRoute> {
    let parsed = extract_invite(input)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid server invite code"))?;
    let short = match parsed {
        ParsedInvite::ServerFull(invite) => {
            return Ok(ServerRoute {
                invite,
                hints: Vec::new(),
                relay: None,
            });
        }
        ParsedInvite::ServerShort(sv) => sv,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "not a server invite code",
            ));
        }
    };
    let mut lan = std::pin::pin!(lan_find_server_with_retry(short));
    let mut nostr = std::pin::pin!(nostr_resolve_server(short, relays.to_vec()));
    let mut lan_done = false;
    let mut nostr_err: Option<io::Error> = None;
    loop {
        tokio::select! {
            res = &mut lan, if !lan_done => {
                lan_done = true;
                if let Some((invite, hints)) = res {
                    return Ok(ServerRoute { invite, hints, relay: None });
                }
                if let Some(err) = nostr_err.take() {
                    return Err(err);
                }
            }
            res = &mut nostr, if nostr_err.is_none() => {
                match res {
                    Ok((invite, relay)) => {
                        return Ok(ServerRoute { invite, hints: Vec::new(), relay });
                    }
                    Err(err) => {
                        if lan_done {
                            return Err(err);
                        }
                        nostr_err = Some(err);
                    }
                }
            }
        }
    }
}

/// Backwards-compatible wrapper around [`resolve_server_route`] returning the
/// primary LAN hint (if any).
pub async fn resolve_server_any(
    input: &str,
    relays: &[String],
) -> io::Result<(Invite, Option<SocketAddr>)> {
    let route = resolve_server_route(input, relays).await?;
    Ok((route.invite, route.hints.into_iter().next()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_room_and_direct_codes_but_not_server_codes() {
        let node = crate::SecretKey::generate().public();
        let room = Invite::room(node);
        let direct = DirectRoomInvite::new(node, "192.0.2.42:3210".parse().unwrap()).unwrap();
        let lan = LanRoomInvite::new(node, "192.0.2.42".parse().unwrap(), 3210).unwrap();
        assert_eq!(
            parse_room_or_direct(&room.to_string()),
            Ok(Ok(room.clone()))
        );
        assert_eq!(
            parse_room_or_direct(&format!("  {direct}\n")),
            Ok(Err(direct))
        );
        assert_eq!(
            parse_room_input(&format!("Vào phòng LAN nè: {lan}")),
            Ok(RoomInput::Lan(lan))
        );
        assert_eq!(
            parse_room_or_direct(&Invite::server(node, b"DER").to_string()),
            Err(CodeError::Format)
        );
        assert_eq!(
            parse_room_or_direct("O1D-2-abc"),
            Err(CodeError::Version(2))
        );
    }

    #[test]
    fn direct_resolution_is_ready_on_first_poll_without_any_relay() {
        use std::{
            future::Future,
            task::{Context, Poll, Waker},
        };
        let node = crate::SecretKey::generate().public();
        let direct = DirectRoomInvite::new(node, "192.0.2.42:3210".parse().unwrap()).unwrap();
        let input = direct.to_string();
        let mut future = std::pin::pin!(resolve_any(&input, &[]));
        // No Tokio runtime: any DNS-SD or Nostr wait would break this test.
        let Poll::Ready(Ok((invite, route))) = future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        else {
            panic!("direct resolution must return immediately");
        };
        assert_eq!(invite, Invite::room(node));
        assert_eq!(route.addresses, [direct.addr.into()]);
        assert!(route.relay.is_none());
    }

    #[tokio::test]
    async fn relay_preparation_keeps_usable_relays_when_an_add_fails() {
        let invalid = String::from("wss://[");
        let valid = String::from("wss://example.com");
        assert!(
            client_with_relays(std::slice::from_ref(&invalid))
                .await
                .is_err()
        );
        assert!(client_with_relays(&[]).await.is_err());
        let client = client_with_relays(&[invalid, valid.clone(), valid])
            .await
            .unwrap();
        assert_eq!(client.relays().await.len(), 1);
    }

    #[test]
    fn mailbox_hides_node_and_requires_pbkdf2_stretched_room_and_server_keys() {
        let host = crate::SecretKey::generate().public();
        let code = Invite::room(host);
        let other = Invite::room(crate::SecretKey::generate().public());
        let record = RoomRecord {
            node: host,
            relay: "https://use1-1.relay.n0.iroh.link.".parse().unwrap(),
            expires: 100 + ROOM_TTL,
        };
        let (idx, payload) = seal_room(&code, &record).unwrap();
        let (_, key) =
            derive_mailbox_material(b"boom-kr/PR/mailbox/v2", &room_secret_token(&code).unwrap())
                .unwrap();
        let (other_idx, other_key) = derive_mailbox_material(
            b"boom-kr/PR/mailbox/v2",
            &room_secret_token(&other).unwrap(),
        )
        .unwrap();
        assert!(!payload.contains(&host.to_string()));
        assert!(open_room(&other, &other_idx, &other_key, &payload, 100).is_err());
        assert!(open_room(&code, &idx, &key, &payload, 100 + ROOM_TTL).is_err());
        assert_eq!(
            open_room(&code, &idx, &key, &payload, 100).unwrap().node,
            host
        );
        let mut raw = BASE64URL_NOPAD.decode(payload.as_bytes()).unwrap();
        raw[20] ^= 1;
        assert!(open_room(&code, &idx, &key, &BASE64URL_NOPAD.encode(&raw), 100).is_err());

        // Server SV-... PBKDF2 mailbox round-trip (with & without optional relay URL)
        let srv = Invite::server(host, b"SERVER-CERT");
        let sv = srv.server_short().unwrap();
        let Invite::Server { tls_sha256, .. } = srv else {
            unreachable!()
        };
        let srv_rec = ServerRecord {
            node: host,
            tls_sha256,
            expires: 500 + SERVER_TTL,
            relay: None,
        };
        let (s_idx, s_payload) = seal_server(&sv, &srv_rec).unwrap();
        let (_, s_key) =
            derive_mailbox_material(b"boom-kr/SV/mailbox/v1", &sv.to_string()).unwrap();
        assert_eq!(
            open_server(&sv, &s_idx, &s_key, &s_payload, 500).unwrap(),
            (srv.clone(), None)
        );
        let relay_url: RelayUrl = "https://use1-1.relay.n0.iroh.link.".parse().unwrap();
        let srv_rec_relay = ServerRecord {
            node: host,
            tls_sha256,
            expires: 500 + SERVER_TTL,
            relay: Some(relay_url.clone()),
        };
        let (s_idx2, s_payload2) = seal_server(&sv, &srv_rec_relay).unwrap();
        assert_eq!(
            open_server(&sv, &s_idx2, &s_key, &s_payload2, 500).unwrap(),
            (srv, Some(relay_url))
        );

        // Clock-skew tolerance: Host up to 15 min ahead of Guest still opens cleanly,
        // while records past their ROOM_TTL expiration are strictly rejected.
        assert_eq!(
            open_room(&code, &idx, &key, &payload, 100).unwrap().node,
            host
        );
        let ahead_record = RoomRecord {
            node: host,
            relay: "https://use1-1.relay.n0.iroh.link.".parse().unwrap(),
            expires: 100 + ROOM_TTL + CLOCK_SKEW,
        };
        let (_, ahead_payload) = seal_room(&code, &ahead_record).unwrap();
        assert_eq!(
            open_room(&code, &idx, &key, &ahead_payload, 100)
                .unwrap()
                .node,
            host
        );
        assert_eq!(
            derive_nostr_keys(b"boom-kr/PR/author/v1", &idx)
                .unwrap()
                .public_key(),
            derive_nostr_keys(b"boom-kr/PR/author/v1", &idx)
                .unwrap()
                .public_key()
        );
    }

    #[tokio::test]
    #[ignore]
    async fn live_public_nostr_and_iroh_relay_probe() {
        let relays: Vec<String> = DEFAULT_RELAYS.iter().map(|s| (*s).to_owned()).collect();
        let host = crate::room::endpoint(true).await.unwrap();
        host.online().await;
        let code = Invite::room(host.id());
        let pub_task = tokio::spawn(publish(host.clone(), relays.clone()));
        tokio::time::sleep(Duration::from_secs(6)).await;
        let route = resolve(&code, &relays)
            .await
            .expect("live public Nostr resolve");
        eprintln!("LIVE_RESOLVE_OK code={code} route={route:?}");
        let guest = crate::room::endpoint(true).await.unwrap();
        let accept_task = tokio::spawn({
            let host = host.clone();
            async move {
                let conn = host.accept().await.unwrap().await.unwrap();
                let admitted = crate::room::admit(&conn, host.id(), [9; 32], |_| true).await;
                (conn, admitted)
            }
        });
        let conn = crate::room::join(&guest, &code, &route, [9; 32], "PubGuest")
            .await
            .expect("live public iroh relay room::join");
        let (host_conn, admitted) = accept_task.await.unwrap();
        let admitted = admitted.expect("admitted");
        eprintln!(
            "LIVE_JOIN_ADMIT_OK remote={} admitted={admitted}",
            conn.remote_id()
        );
        assert_eq!(admitted, "PubGuest");
        host_conn.close(0u32.into(), b"done");
        guest.close().await;
        pub_task.abort();
        host.close().await;
    }
}
