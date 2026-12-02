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

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Invite {
    Room([u8; 10]),
    Server {
        node: EndpointId,
        tls_sha256: [u8; 32],
    },
}

/// A node key and LAN routing hint embedded in an O1 direct invite.
///
/// The address is only a routing hint; the QUIC handshake still authenticates
/// `node` before any room protocol is accepted. The code itself has no
/// checksum or signature.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectRoomInvite {
    pub node: EndpointId,
    pub addr: SocketAddrV4,
}

pub(crate) fn is_routable_lan_ipv4(ip: Ipv4Addr) -> bool {
    !ip.is_unspecified() && !ip.is_loopback() && !ip.is_multicast() && !ip.is_broadcast()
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

impl Invite {
    pub fn room(node: EndpointId) -> Self {
        let digest = Sha256::new()
            .chain_update(b"boom-kr/p2p/O1/v1\0")
            .chain_update(node.as_bytes())
            .finalize();
        Self::Room(digest[..10].try_into().expect("80-bit commitment"))
    }

    /// Use the exact DER leaf certificate pinned by the existing TLS client.
    pub fn server(node: EndpointId, tls_der: &[u8]) -> Self {
        Self::Server {
            node,
            tls_sha256: Sha256::digest(tls_der).into(),
        }
    }

    pub fn matches_node(&self, node: EndpointId) -> bool {
        match self {
            Self::Room(_) => *self == Self::room(node),
            Self::Server { node: expected, .. } => *expected == node,
        }
    }
}

impl fmt::Display for Invite {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Room(hash) => {
                let body = ROOM32.encode(hash);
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
        let (kind, rest) = code.trim().split_once('-').ok_or(CodeError::Format)?;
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
                Ok(Self::Room(hash.try_into().map_err(|_| CodeError::Format)?))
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

#[cfg(test)]
mod tests {
    use super::*;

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
            format!("O1D-1-{}B", &body[..50]), // nonzero unused base64 bits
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
            // Encode invalid fields to exercise decoder validation independently.
            let forged = DirectRoomInvite { node, addr }.to_string();
            assert_eq!(forged.parse::<DirectRoomInvite>(), Err(CodeError::Format));
        }
    }
}
