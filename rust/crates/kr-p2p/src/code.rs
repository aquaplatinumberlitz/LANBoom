use data_encoding::{BASE64URL_NOPAD, Encoding, Specification};
use iroh::EndpointId;
use sha2::{Digest, Sha256};
use std::{
    fmt,
    net::{Ipv4Addr, SocketAddrV4},
    str::FromStr,
    sync::LazyLock,
};

pub const VERSION: u16 = 1;

static ROOM32: LazyLock<Encoding> = LazyLock::new(|| {
    let mut spec = Specification::new();
    spec.symbols.push_str("0123456789ABCDEFGHJKMNPQRSTVWXYZ");
    spec.translate.from.push_str("abcdefghjkmnpqrstvwxyzOoIiLl");
    spec.translate.to.push_str("ABCDEFGHJKMNPQRSTVWXYZ001111");
    spec.encoding().expect("Crockford base32 alphabet")
});

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RoomCommitment {
    /// Friendly 8-symbol (40-bit) room code: `PR-XXXX-XXXX`.
    Short([u8; 5]),
    /// Backwards-compatible 16-symbol (80-bit) room code: `O1-1-XXXX-XXXX-XXXX-XXXX`.
    Legacy([u8; 10]),
}

impl RoomCommitment {
    pub fn prefix5(&self) -> [u8; 5] {
        match self {
            Self::Short(b) => *b,
            Self::Legacy(b) => b[..5].try_into().expect("5-byte prefix"),
        }
    }

    /// Canonical 8-character Crockford Base32 body (`XXXX-XXXX`) used as the
    /// directory mailbox secret for both `PR-...` and legacy `O1-1-...`.
    pub fn mailbox_token(&self) -> String {
        let raw = ROOM32.encode(&self.prefix5());
        format!("{}-{}", &raw[..4], &raw[4..8])
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Invite {
    Room(RoomCommitment),
    Server {
        node: EndpointId,
        tls_sha256: [u8; 32],
    },
}

/// Friendly 12-symbol (60-bit) LAN/VPN room code: `LAN-XXXX-XXXX-XXXX`.
///
/// Packs `32-bit IPv4 + 16-bit UDP probe port + 12-bit node commitment`.
/// A 1-RTT UDP probe fetches the host's full 32-byte `EndpointId` and QUIC
/// port, verifies the commitment, and hands off to the authenticated `iroh`
/// QUIC handshake.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LanRoomInvite {
    pub ip: Ipv4Addr,
    pub probe_port: u16,
    pub node_tag: u16,
}

/// Friendly 12-symbol (60-bit) self-hosted server invite: `SV-XXXX-XXXX-XXXX`.
///
/// Resolves once via Nostr mailbox (PBKDF2 + ChaCha20-Poly1305) or local LAN
/// mDNS (`_boom-sv._udp.local.`) into the full 64-byte `Invite::Server`, which
/// the launcher then pins permanently in `servers.json`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServerShortInvite([u8; 8]);

/// Legacy 57-character direct invite (`O1D-1-...`) embedding the full 32-byte
/// `EndpointId` and `SocketAddrV4` without a UDP probe round-trip.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectRoomInvite {
    pub node: EndpointId,
    pub addr: SocketAddrV4,
}

/// Any invite code or `lanboom://join/...` deep link extracted from clipboard
/// text, chat messages, or command-line arguments.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ParsedInvite {
    Room(Invite),
    RoomLan(LanRoomInvite),
    RoomDirectLegacy(DirectRoomInvite),
    ServerFull(Invite),
    ServerShort(ServerShortInvite),
}

impl ParsedInvite {
    pub fn is_server(&self) -> bool {
        matches!(self, Self::ServerFull(_) | Self::ServerShort(_))
    }

    pub fn canonical_text(&self) -> String {
        match self {
            Self::Room(inv) | Self::ServerFull(inv) => inv.to_string(),
            Self::RoomLan(lan) => lan.to_string(),
            Self::RoomDirectLegacy(dir) => dir.to_string(),
            Self::ServerShort(sv) => sv.to_string(),
        }
    }
}

pub(crate) fn is_routable_lan_ipv4(ip: Ipv4Addr) -> bool {
    !ip.is_unspecified() && !ip.is_loopback() && !ip.is_multicast() && !ip.is_broadcast()
}

fn encode_u60_base32(value: u64) -> [u8; 12] {
    debug_assert_eq!(value >> 60, 0);
    // 60 bits = 12 Base32 symbols; pad low 20 bits to 80 bits (10 bytes -> 16 symbols).
    let shifted = (value as u128) << 20;
    let bytes10: [u8; 10] = shifted.to_be_bytes()[6..].try_into().expect("10 bytes");
    let encoded = ROOM32.encode(&bytes10);
    encoded.as_bytes()[..12].try_into().expect("12 symbols")
}

fn decode_u60_base32(symbols12: &[u8; 12]) -> Result<u64, CodeError> {
    let mut padded = [b'0'; 16];
    padded[..12].copy_from_slice(symbols12);
    let raw = ROOM32.decode(&padded).map_err(|_| CodeError::Format)?;
    let mut b16 = [0u8; 16];
    b16[6..].copy_from_slice(&raw);
    let full = u128::from_be_bytes(b16);
    if (full & ((1u128 << 20) - 1)) != 0 {
        return Err(CodeError::Format);
    }
    Ok((full >> 20) as u64)
}

fn parse_grouped_symbols<const GROUPS: usize, const TOTAL: usize>(
    body: &str,
) -> Result<[u8; TOTAL], CodeError> {
    debug_assert_eq!(GROUPS * 4, TOTAL);
    let cleaned: Vec<u8> = body.bytes().filter(|b| !matches!(b, b'-' | b' ')).collect();
    if cleaned.len() != TOTAL {
        return Err(CodeError::Format);
    }
    // If hyphens are present, disallow leading/trailing or adjacent hyphens.
    let trimmed = body.trim();
    if trimmed.starts_with('-') || trimmed.ends_with('-') || trimmed.contains("--") {
        return Err(CodeError::Format);
    }
    cleaned.try_into().map_err(|_| CodeError::Format)
}

pub fn lan_node_tag(node: EndpointId) -> u16 {
    let digest = Sha256::new()
        .chain_update(b"boom-kr/p2p/LAN-tag/v1\0")
        .chain_update(node.as_bytes())
        .finalize();
    u16::from_be_bytes([digest[0], digest[1]]) >> 4
}

impl LanRoomInvite {
    pub fn new(node: EndpointId, ip: Ipv4Addr, probe_port: u16) -> Result<Self, CodeError> {
        if probe_port == 0 || !is_routable_lan_ipv4(ip) {
            return Err(CodeError::Format);
        }
        Ok(Self {
            ip,
            probe_port,
            node_tag: lan_node_tag(node),
        })
    }

    pub fn matches_node(&self, node: EndpointId) -> bool {
        lan_node_tag(node) == (self.node_tag & 0x0fff)
    }
}

impl fmt::Display for LanRoomInvite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ip = u32::from(self.ip) as u64;
        let port = u64::from(self.probe_port);
        let tag = u64::from(self.node_tag & 0x0fff);
        let packed = (ip << 28) | (port << 12) | tag;
        let sym = encode_u60_base32(packed);
        let s = std::str::from_utf8(&sym).expect("ASCII Base32");
        write!(f, "LAN-{}-{}-{}", &s[..4], &s[4..8], &s[8..12])
    }
}

fn strip_ascii_prefix<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &s[prefix.len()..])
}

impl FromStr for LanRoomInvite {
    type Err = CodeError;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        let rest = strip_ascii_prefix(code.trim(), "lan-").ok_or(CodeError::Format)?;
        let symbols = parse_grouped_symbols::<3, 12>(rest)?;
        let packed = decode_u60_base32(&symbols)?;
        let ip = Ipv4Addr::from(((packed >> 28) & 0xffff_ffff) as u32);
        let probe_port = ((packed >> 12) & 0xffff) as u16;
        let node_tag = (packed & 0x0fff) as u16;
        if probe_port == 0 || !is_routable_lan_ipv4(ip) {
            return Err(CodeError::Format);
        }
        Ok(Self {
            ip,
            probe_port,
            node_tag,
        })
    }
}

impl ServerShortInvite {
    pub fn from_parts(node: EndpointId, tls_sha256: &[u8; 32]) -> Self {
        let digest = Sha256::new()
            .chain_update(b"boom-kr/p2p/SV/v1\0")
            .chain_update(node.as_bytes())
            .chain_update(tls_sha256)
            .finalize();
        let mut raw = [0u8; 8];
        raw.copy_from_slice(&digest[..8]);
        raw[7] &= 0xf0; // keep top 60 bits canonical
        Self(raw)
    }

    pub fn matches(&self, node: EndpointId, tls_sha256: &[u8; 32]) -> bool {
        *self == Self::from_parts(node, tls_sha256)
    }

    pub fn to_u60(self) -> u64 {
        u64::from_be_bytes(self.0) >> 4
    }

    pub fn from_u60(val: u64) -> Self {
        Self(((val & ((1u64 << 60) - 1)) << 4).to_be_bytes())
    }
}

impl fmt::Display for ServerShortInvite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sym = encode_u60_base32(self.to_u60());
        let s = std::str::from_utf8(&sym).expect("ASCII Base32");
        write!(f, "SV-{}-{}-{}", &s[..4], &s[4..8], &s[8..12])
    }
}

impl FromStr for ServerShortInvite {
    type Err = CodeError;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        let rest = strip_ascii_prefix(code.trim(), "sv-").ok_or(CodeError::Format)?;
        let symbols = parse_grouped_symbols::<3, 12>(rest)?;
        let val = decode_u60_base32(&symbols)?;
        Ok(Self::from_u60(val))
    }
}

impl DirectRoomInvite {
    pub fn new(node: EndpointId, addr: SocketAddrV4) -> Result<Self, CodeError> {
        if addr.port() == 0 || !is_routable_lan_ipv4(*addr.ip()) {
            return Err(CodeError::Format);
        }
        Ok(Self { node, addr })
    }

    pub fn invite(&self) -> Invite {
        Invite::room(self.node)
    }

    pub fn route(&self) -> crate::room::Route {
        crate::room::Route::from_direct_invite(self)
    }
}

impl fmt::Display for DirectRoomInvite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut body = [0u8; 38];
        body[..32].copy_from_slice(self.node.as_bytes());
        body[32..36].copy_from_slice(&self.addr.ip().octets());
        body[36..].copy_from_slice(&self.addr.port().to_be_bytes());
        write!(f, "O1D-{VERSION}-{}", BASE64URL_NOPAD.encode(&body))
    }
}

impl FromStr for DirectRoomInvite {
    type Err = CodeError;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        let (kind, rest) = code.trim().split_once('-').ok_or(CodeError::Format)?;
        if kind != "O1D" {
            return Err(CodeError::Format);
        }
        let (version, body) = rest.split_once('-').ok_or(CodeError::Format)?;
        if !version.bytes().all(|c| c.is_ascii_digit()) {
            return Err(CodeError::Format);
        }
        let version = version.parse::<u16>().map_err(|_| CodeError::Format)?;
        if version != VERSION {
            return Err(CodeError::Version(version));
        }
        if body.len() != 51 {
            return Err(CodeError::Format);
        }
        let bytes = BASE64URL_NOPAD
            .decode(body.as_bytes())
            .map_err(|_| CodeError::Format)?;
        if bytes.len() != 38 {
            return Err(CodeError::Format);
        }
        let node = EndpointId::from_bytes(bytes[..32].try_into().map_err(|_| CodeError::Format)?)
            .map_err(|_| CodeError::Format)?;
        let ip = Ipv4Addr::new(bytes[32], bytes[33], bytes[34], bytes[35]);
        let port = u16::from_be_bytes([bytes[36], bytes[37]]);
        Self::new(node, SocketAddrV4::new(ip, port))
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CodeError {
    Format,
    Version(u16),
}

impl fmt::Display for CodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format => f.write_str("invalid room or server invite code"),
            Self::Version(version) => write!(
                f,
                "unsupported code version {version}; download the current package"
            ),
        }
    }
}

impl std::error::Error for CodeError {}

fn room_digest(node: EndpointId) -> [u8; 10] {
    let digest = Sha256::new()
        .chain_update(b"boom-kr/p2p/O1/v1\0")
        .chain_update(node.as_bytes())
        .finalize();
    digest[..10].try_into().expect("80-bit commitment")
}

impl Invite {
    /// Friendly 12-character room code (`PR-XXXX-XXXX`).
    pub fn room(node: EndpointId) -> Self {
        let digest = room_digest(node);
        Self::Room(RoomCommitment::Short(
            digest[..5].try_into().expect("40-bit commitment"),
        ))
    }

    /// Legacy 24-character `O1-1-XXXX-XXXX-XXXX-XXXX` room code.
    pub fn room_legacy(node: EndpointId) -> Self {
        Self::Room(RoomCommitment::Legacy(room_digest(node)))
    }

    /// Use the exact DER leaf certificate pinned by the existing TLS client.
    pub fn server(node: EndpointId, tls_der: &[u8]) -> Self {
        Self::Server {
            node,
            tls_sha256: Sha256::digest(tls_der).into(),
        }
    }

    /// Friendly 17-character short server invite (`SV-XXXX-XXXX-XXXX`) for `Invite::Server`.
    pub fn server_short(&self) -> Option<ServerShortInvite> {
        match self {
            Self::Server { node, tls_sha256 } => {
                Some(ServerShortInvite::from_parts(*node, tls_sha256))
            }
            Self::Room(_) => None,
        }
    }

    /// Compact Invite Pill label for UI badges (e.g. `SV-••••-7Q1R` or `PR-7K9P-2M4X`).
    pub fn masked_pill(&self) -> String {
        match self {
            Self::Room(_) => self.to_string(),
            Self::Server { node, tls_sha256 } => {
                let sv = ServerShortInvite::from_parts(*node, tls_sha256).to_string();
                let tail = sv.rsplit('-').next().unwrap_or(&sv);
                format!("SV-••••-{tail}")
            }
        }
    }

    pub fn matches_node(&self, node: EndpointId) -> bool {
        match self {
            Self::Room(RoomCommitment::Short(prefix)) => &room_digest(node)[..5] == prefix,
            Self::Room(RoomCommitment::Legacy(full)) => &room_digest(node) == full,
            Self::Server { node: expected, .. } => *expected == node,
        }
    }
}

impl fmt::Display for Invite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Room(RoomCommitment::Short(hash5)) => {
                let body = ROOM32.encode(hash5);
                write!(f, "PR-{}-{}", &body[..4], &body[4..8])
            }
            Self::Room(RoomCommitment::Legacy(hash10)) => {
                let body = ROOM32.encode(hash10);
                write!(
                    f,
                    "O1-{VERSION}-{}-{}-{}-{}",
                    &body[..4],
                    &body[4..8],
                    &body[8..12],
                    &body[12..]
                )
            }
            Self::Server { node, tls_sha256 } => {
                let mut body = [0; 64];
                body[..32].copy_from_slice(node.as_bytes());
                body[32..].copy_from_slice(tls_sha256);
                write!(f, "S1-{VERSION}-{}", BASE64URL_NOPAD.encode(&body))
            }
        }
    }
}

impl FromStr for Invite {
    type Err = CodeError;

    fn from_str(code: &str) -> Result<Self, Self::Err> {
        let trimmed = code.trim();
        if let Some(rest) = strip_ascii_prefix(trimmed, "pr-") {
            let symbols = parse_grouped_symbols::<2, 8>(rest)?;
            let hash = ROOM32.decode(&symbols).map_err(|_| CodeError::Format)?;
            return Ok(Self::Room(RoomCommitment::Short(
                hash.try_into().map_err(|_| CodeError::Format)?,
            )));
        }
        let (kind, rest) = trimmed.split_once('-').ok_or(CodeError::Format)?;
        let (version, body) = rest.split_once('-').ok_or(CodeError::Format)?;
        if !matches!(kind, "O1" | "S1") || !version.bytes().all(|c| c.is_ascii_digit()) {
            return Err(CodeError::Format);
        }
        let version = version.parse::<u16>().map_err(|_| CodeError::Format)?;
        if version != VERSION {
            return Err(CodeError::Version(version));
        }
        match kind {
            "O1" => {
                let body = body.as_bytes();
                if body.len() != 19 || [4, 9, 14].iter().any(|&i| body[i] != b'-') {
                    return Err(CodeError::Format);
                }
                let mut symbols = [0; 16];
                for i in 0..4 {
                    symbols[i * 4..i * 4 + 4].copy_from_slice(&body[i * 5..i * 5 + 4]);
                }
                let hash = ROOM32.decode(&symbols).map_err(|_| CodeError::Format)?;
                Ok(Self::Room(RoomCommitment::Legacy(
                    hash.try_into().map_err(|_| CodeError::Format)?,
                )))
            }
            "S1" => {
                if body.len() != 86 {
                    return Err(CodeError::Format);
                }
                let body = BASE64URL_NOPAD
                    .decode(body.as_bytes())
                    .map_err(|_| CodeError::Format)?;
                let node =
                    EndpointId::from_bytes(body[..32].try_into().map_err(|_| CodeError::Format)?)
                        .map_err(|_| CodeError::Format)?;
                let tls_sha256 = body[32..].try_into().map_err(|_| CodeError::Format)?;
                Ok(Self::Server { node, tls_sha256 })
            }
            _ => unreachable!(),
        }
    }
}

fn parse_exact_token(token: &str) -> Option<ParsedInvite> {
    let clean = token.trim_matches(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\''
                    | '`'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '<'
                    | '>'
                    | ','
                    | '.'
                    | ';'
                    | ':'
                    | '!'
                    | '?'
            )
    });
    if clean.is_empty() {
        return None;
    }
    // Check `lanboom://join/<code>` or `lanboom://<code>` URI scheme first.
    if let Some(mut path) = strip_ascii_prefix(clean, "lanboom://") {
        if let Some(after) = strip_ascii_prefix(path, "join/") {
            path = after;
        } else if let Some(after) = strip_ascii_prefix(path, "join") {
            path = after.trim_start_matches('/');
        }
        let path = path
            .split(['?', '#'])
            .next()
            .unwrap_or(path)
            .trim_matches('/');
        let decoded = percent_decode_ascii(path);
        return parse_exact_token(&decoded);
    }
    if let Ok(inv @ Invite::Server { .. }) = clean.parse::<Invite>() {
        return Some(ParsedInvite::ServerFull(inv));
    }
    if let Ok(sv) = clean.parse::<ServerShortInvite>() {
        return Some(ParsedInvite::ServerShort(sv));
    }
    if let Ok(lan) = clean.parse::<LanRoomInvite>() {
        return Some(ParsedInvite::RoomLan(lan));
    }
    if let Ok(dir) = clean.parse::<DirectRoomInvite>() {
        return Some(ParsedInvite::RoomDirectLegacy(dir));
    }
    if let Ok(inv @ Invite::Room(_)) = clean.parse::<Invite>() {
        return Some(ParsedInvite::Room(inv));
    }
    None
}

fn percent_decode_ascii(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3])
            && let Ok(val) = u8::from_str_radix(hex, 16)
        {
            out.push(val);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Extract the first valid invite code or `lanboom://join/<mã>` link from an
/// arbitrary chat message (Zalo, Discord, Messenger), clipboard string, or CLI arg.
pub fn extract_invite(text: &str) -> Option<ParsedInvite> {
    if text.len() > 8192 {
        return None;
    }
    if let Some(parsed) = parse_exact_token(text) {
        return Some(parsed);
    }
    let tokens: Vec<&str> = text.split_whitespace().collect();
    for i in 0..tokens.len() {
        if let Some(parsed) = parse_exact_token(tokens[i]) {
            return Some(parsed);
        }
        // Also support space-separated groups like `PR-7K9P 2M4X` or `SV-4K8M 9P2X 7Q1R`!
        for span in [2usize, 3, 4] {
            if i + span <= tokens.len() {
                let joined = tokens[i..i + span].join("-");
                if let Some(parsed) = parse_exact_token(&joined) {
                    return Some(parsed);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_pr_lan_and_sv_codes_round_trip_and_match_commitments() {
        let node = crate::SecretKey::from_bytes(&[7; 32]).public();
        let other = crate::SecretKey::from_bytes(&[9; 32]).public();

        // 1. PR-XXXX-XXXX (12 chars) & legacy O1-1-... compatibility
        let pr = Invite::room(node);
        let pr_str = pr.to_string();
        assert!(pr_str.starts_with("PR-"), "{pr_str}");
        assert_eq!(pr_str.len(), 12);
        assert_eq!(pr_str.to_lowercase().parse::<Invite>(), Ok(pr.clone()));
        assert!(pr.matches_node(node));
        assert!(!pr.matches_node(other));

        let legacy = Invite::room_legacy(node);
        assert!(legacy.to_string().starts_with("O1-1-"));
        assert!(legacy.matches_node(node));
        if let (Invite::Room(a), Invite::Room(b)) = (&pr, &legacy) {
            assert_eq!(a.mailbox_token(), b.mailbox_token());
        } else {
            panic!("expected room invites");
        }

        // 2. LAN-XXXX-XXXX-XXXX (18 chars)
        let lan = LanRoomInvite::new(node, Ipv4Addr::new(10, 93, 0, 2), 41600).unwrap();
        let lan_str = lan.to_string();
        assert!(lan_str.starts_with("LAN-"), "{lan_str}");
        assert_eq!(lan_str.len(), 18);
        assert_eq!(lan_str.to_lowercase().parse::<LanRoomInvite>(), Ok(lan));
        assert_eq!(lan.ip, Ipv4Addr::new(10, 93, 0, 2));
        assert_eq!(lan.probe_port, 41600);
        assert!(lan.matches_node(node));

        // 3. SV-XXXX-XXXX-XXXX (17 chars) & masked pill
        let srv = Invite::server(node, b"DER-CERT");
        let sv = srv.server_short().unwrap();
        let sv_str = sv.to_string();
        assert!(sv_str.starts_with("SV-"), "{sv_str}");
        assert_eq!(sv_str.len(), 17);
        assert_eq!(sv_str.to_lowercase().parse::<ServerShortInvite>(), Ok(sv));
        assert!(srv.masked_pill().starts_with("SV-••••-"));
    }

    #[test]
    fn extract_invite_pulls_codes_and_uris_from_vietnamese_chat_messages() {
        let node = crate::SecretKey::from_bytes(&[11; 32]).public();
        let pr = Invite::room(node);
        let lan = LanRoomInvite::new(node, Ipv4Addr::new(192, 168, 1, 55), 51234).unwrap();
        let srv = Invite::server(node, b"CERT");
        let sv = srv.server_short().unwrap();

        let chat_pr = format!("Ê vô phòng Boom chiến nè: {} nha anh em!", pr);
        assert_eq!(
            extract_invite(&chat_pr),
            Some(ParsedInvite::Room(pr.clone()))
        );

        let chat_uri = format!("Bấm link vào thẳng game: (lanboom://join/{}/)", sv);
        assert_eq!(
            extract_invite(&chat_uri),
            Some(ParsedInvite::ServerShort(sv))
        );

        let chat_lan = format!(
            "Mạng nội bộ không cần mạng: [{}].",
            lan.to_string().to_lowercase()
        );
        assert_eq!(extract_invite(&chat_lan), Some(ParsedInvite::RoomLan(lan)));

        let chat_s1 = format!("Mã dự phòng offline: {srv}");
        assert_eq!(
            extract_invite(&chat_s1),
            Some(ParsedInvite::ServerFull(srv))
        );

        assert_eq!(extract_invite("Tối nay ăn gì anh em ơi?"), None);
    }

    #[test]
    fn direct_code_round_trips_the_exact_wire_layout() {
        let node = crate::SecretKey::from_bytes(&[7; 32]).public();
        for ip in [
            Ipv4Addr::new(169, 254, 3, 4),
            Ipv4Addr::new(192, 168, 3, 4),
            Ipv4Addr::new(203, 0, 113, 4),
        ] {
            let invite = DirectRoomInvite::new(node, SocketAddrV4::new(ip, 0x1234)).unwrap();
            let text = invite.to_string();
            let body = text.strip_prefix("O1D-1-").unwrap();
            assert_eq!(body.len(), 51);
            let raw = BASE64URL_NOPAD.decode(body.as_bytes()).unwrap();
            assert_eq!(&raw[..32], node.as_bytes());
            assert_eq!(&raw[32..36], &ip.octets());
            assert_eq!(&raw[36..], &[0x12, 0x34]);
            assert_eq!(format!(" {text}\n").parse(), Ok(invite.clone()));
            assert_eq!(text.parse::<Invite>(), Err(CodeError::Format));
            assert_eq!(invite.invite(), Invite::room(node));
        }
    }

    #[test]
    fn direct_code_rejects_malformed_payloads_and_unusable_addresses() {
        let node = crate::SecretKey::from_bytes(&[7; 32]).public();
        let invite = DirectRoomInvite::new(node, "192.0.2.2:9".parse().unwrap()).unwrap();
        let code = invite.to_string();
        let body = code.strip_prefix("O1D-1-").unwrap();
        for malformed in [
            format!("{code}="),
            format!("O1D-1-*{}", &body[1..]),
            format!("O1D-1-{}B", &body[..50]),
            format!("O1D-1-{}", &body[..50]),
            format!("O1D-+1-{body}"),
        ] {
            assert_eq!(
                malformed.parse::<DirectRoomInvite>(),
                Err(CodeError::Format)
            );
        }
        assert_eq!(
            code.replacen("-1-", "-2-", 1).parse::<DirectRoomInvite>(),
            Err(CodeError::Version(2))
        );
        for addr in [
            "0.0.0.0:9",
            "127.0.0.42:9",
            "224.0.0.1:9",
            "255.255.255.255:9",
            "192.0.2.2:0",
        ] {
            let addr = addr.parse().unwrap();
            assert_eq!(DirectRoomInvite::new(node, addr), Err(CodeError::Format));
            let forged = DirectRoomInvite { node, addr }.to_string();
            assert_eq!(forged.parse::<DirectRoomInvite>(), Err(CodeError::Format));
        }
    }
}
