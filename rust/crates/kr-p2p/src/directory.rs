//! Short-code rendezvous over configured Nostr mailboxes. The mailbox sees
//! only an index, ephemeral signing key and ciphertext; no LAN addresses.
use crate::{
    CodeError, DirectRoomInvite, Endpoint, EndpointId, Invite, RelayMode, RelayUrl,
    room::{Discovery, Route},
};
use data_encoding::{BASE64URL_NOPAD, HEXLOWER};
use nostr_sdk::prelude::*;
use ring::{
    aead, hkdf,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const KIND: Kind = Kind::Custom(30078);
const TTL: u64 = 120;
const LIMIT: usize = 2048;
const CONNECT: Duration = Duration::from_secs(3);
const LOOKUP: Duration = Duration::from_secs(4);
const LAN_LOOKUP: Duration = Duration::from_secs(2);

pub const DEFAULT_RELAYS: [&str; 4] = [
    "wss://relay.damus.io",
    "wss://nostr.mom",
    "wss://nos.lol",
    "wss://relay.primal.net",
];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    node: EndpointId,
    relay: RelayUrl,
    expires: u64,
}

fn clock() -> io::Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .map_err(io::Error::other)
}

fn key_error(_: ring::error::Unspecified) -> io::Error {
    io::Error::other("O1 mailbox record")
}

fn index(code: &Invite) -> String {
    HEXLOWER.encode(
        &Sha256::new()
            .chain_update(b"boom-kr/O1/mailbox-index/v1\0")
            .chain_update(code.to_string())
            .finalize(),
    )
}

fn encryption_key(code: &Invite) -> io::Result<aead::LessSafeKey> {
    let salt = hkdf::Salt::new(hkdf::HKDF_SHA256, b"boom-kr/O1/mailbox-key/v1");
    let secret = salt.extract(code.to_string().as_bytes());
    let mut key = [0; 32];
    secret
        .expand(&[b"chacha20-poly1305"], &aead::CHACHA20_POLY1305)
        .map_err(key_error)?
        .fill(&mut key)
        .map_err(key_error)?;
    let result = aead::UnboundKey::new(&aead::CHACHA20_POLY1305, &key).map_err(key_error);
    key.fill(0);
    result.map(aead::LessSafeKey::new)
}

fn seal(code: &Invite, record: &Record) -> io::Result<String> {
    let mut body = serde_json::to_vec(record)?;
    let mut nonce = [0; 12];
    SystemRandom::new().fill(&mut nonce).map_err(key_error)?;
    encryption_key(code)?
        .seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(index(code)),
            &mut body,
        )
        .map_err(key_error)?;
    let mut packet = nonce.to_vec();
    packet.extend(body);
    Ok(BASE64URL_NOPAD.encode(&packet))
}

fn open(code: &Invite, encrypted: &str, now: u64) -> io::Result<Route> {
    if !(40..=LIMIT).contains(&encrypted.len()) {
        return Err(io::Error::other("O1 mailbox length"));
    }
    let mut bytes = BASE64URL_NOPAD
        .decode(encrypted.as_bytes())
        .map_err(io::Error::other)?;
    let (nonce, body) = bytes.split_at_mut(12);
    let body = encryption_key(code)?
        .open_in_place(
            aead::Nonce::assume_unique_for_key(nonce.try_into().expect("12-byte nonce")),
            aead::Aad::from(index(code)),
            body,
        )
        .map_err(key_error)?;
    let record: Record = serde_json::from_slice(body)?;
    if !code.matches_node(record.node)
        || !(now.saturating_add(1)..=now.saturating_add(TTL + 15)).contains(&record.expires)
        || !RelayMode::Default.relay_map().contains(&record.relay)
    {
        return Err(io::Error::other("O1 mailbox record expired or mismatched"));
    }
    Ok(Route {
        node: record.node,
        addresses: Vec::new(),
        relay: Some(record.relay),
    })
}

async fn client_with_relays(relays: &[String]) -> io::Result<Client> {
    if relays.len() > DEFAULT_RELAYS.len() {
        return Err(io::Error::other("O1 directory relays"));
    }
    let client = Client::new(Keys::generate());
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
        return Err(io::Error::other("O1 directory has no usable relay"));
    }
    Ok(client)
}

async fn client(relays: &[String]) -> io::Result<Client> {
    let client = client_with_relays(relays).await?;
    client.connect().await;
    client.wait_for_connection(CONNECT).await;
    Ok(client)
}

/// Parse only O1 room codes. The inner error contains a valid direct invite.
pub fn parse_room_or_direct(input: &str) -> Result<Result<Invite, DirectRoomInvite>, CodeError> {
    if input.trim_start().starts_with("O1D-") {
        return input.parse().map(Err);
    }
    match input.parse()? {
        room @ Invite::Room(_) => Ok(Ok(room)),
        Invite::Server { .. } => Err(CodeError::Format),
    }
}

/// Resolve a direct hint immediately, or look up a short code on LAN then Nostr.
pub async fn resolve_any(input: &str, relays: &[String]) -> io::Result<(Invite, Route)> {
    let code = match parse_room_or_direct(input)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?
    {
        Ok(code) => code,
        Err(direct) => return Ok((direct.invite(), direct.route())),
    };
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

pub async fn publish(endpoint: Endpoint, relays: Vec<String>) -> io::Result<()> {
    let client = client(&relays).await?;
    let code = Invite::room(endpoint.id());
    loop {
        endpoint.online().await;
        if let Some(relay) = endpoint.addr().relay_urls().next() {
            let expires = clock()?.saturating_add(TTL);
            let record = Record {
                node: endpoint.id(),
                relay: relay.clone(),
                expires,
            };
            let event = EventBuilder::new(KIND, seal(&code, &record)?).tags([
                Tag::identifier(index(&code)),
                Tag::expiration(Timestamp::from(expires)),
            ]);
            let _ = tokio::time::timeout(LOOKUP, client.send_event_builder(event)).await;
        }
        tokio::time::sleep(Duration::from_secs(35)).await;
    }
}

pub async fn resolve(code: &Invite, relays: &[String]) -> io::Result<Route> {
    if !matches!(code, Invite::Room(_)) {
        return Err(io::Error::other("not an O1 code"));
    }
    let client = client(relays).await?;
    let now = clock()?;
    let filter = Filter::new()
        .kind(KIND)
        .identifier(index(code))
        .since(Timestamp::from(now.saturating_sub(TTL + 15)))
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
        .find_map(|event| open(code, &event.content, now).ok())
        .ok_or_else(|| io::Error::other("O1 directory has no current room"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_room_and_direct_codes_but_not_server_codes() {
        let node = crate::SecretKey::generate().public();
        let room = Invite::room(node);
        let direct = DirectRoomInvite::new(node, "192.0.2.42:3210".parse().unwrap()).unwrap();
        assert_eq!(parse_room_or_direct(&room.to_string()), Ok(Ok(room)));
        assert_eq!(
            parse_room_or_direct(&format!("  {direct}\n")),
            Ok(Err(direct))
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
    fn mailbox_hides_node_and_requires_current_room_key_and_routes() {
        let host = crate::SecretKey::generate().public();
        let code = Invite::room(host);
        let other = Invite::room(crate::SecretKey::generate().public());
        let record = Record {
            node: host,
            relay: "https://use1-1.relay.n0.iroh.link.".parse().unwrap(),
            expires: 100 + TTL,
        };
        let payload = seal(&code, &record).unwrap();
        assert!(!payload.contains(&host.to_string()));
        assert!(open(&other, &payload, 100).is_err());
        assert!(open(&code, &payload, 100 + TTL).is_err());
        assert_eq!(open(&code, &payload, 100).unwrap().node, host);
        let mut raw = BASE64URL_NOPAD.decode(payload.as_bytes()).unwrap();
        raw[20] ^= 1;
        assert!(open(&code, &BASE64URL_NOPAD.encode(&raw), 100).is_err());
    }
}
