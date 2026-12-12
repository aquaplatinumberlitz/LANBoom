//! O1/PR discovery, LAN UDP short-code probe, and admission. DNS-SD supplies
//! only an untrusted local hint; the code commits to the node key verified by
//! the iroh handshake.
use crate::{
    Connection, DirectRoomInvite, Endpoint, EndpointAddr, EndpointId, Invite, LanRoomInvite,
    RelayMode, RelayUrl, ServerShortInvite, code::is_routable_lan_ipv4, lan_node_tag,
};
use data_encoding::HEXLOWER;
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io,
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket},
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const SERVICE: &str = "_boom-kr._udp.local.";
const SERVER_SERVICE: &str = "_boom-sv._udp.local.";
const MAGIC: &[u8; 8] = b"BOOM-O1\0";
const LAN_PROBE_REQ: &[u8; 8] = b"BOOMLAN1";
const LAN_PROBE_RSP: &[u8; 8] = b"BOOMLAN!";
const ROOM_CODE: usize = 12; // Canonical `PR-XXXX-XXXX`
const MAX_NAME: usize = 64;
const TIMEOUT: Duration = Duration::from_secs(15);

fn fallback_interface_ipv4<'a>(
    candidates: impl IntoIterator<Item = Ipv4Addr> + 'a,
) -> Option<Ipv4Addr> {
    let mut private = None;
    let mut other = None;
    for ip in candidates
        .into_iter()
        .filter(|ip| is_routable_lan_ipv4(*ip))
    {
        if ip.is_private() {
            return Some(ip);
        }
        if ip.is_link_local() {
            other.get_or_insert(ip);
        } else {
            private.get_or_insert(ip);
        }
    }
    private.or(other)
}

/// Ask the OS which IPv4 source it would use. UDP connect sends no packet.
/// On offline/isolated LANs without a default gateway (`ENETUNREACH`), fall
/// back to enumerating active non-loopback IPv4 interfaces so direct LAN
/// codes (`LAN-XXXX-XXXX-XXXX`) work without a router.
pub fn primary_lan_ipv4() -> Option<Ipv4Addr> {
    if let Ok(socket) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        && socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).is_ok()
        && let Ok(SocketAddr::V4(addr)) = socket.local_addr()
        && is_routable_lan_ipv4(*addr.ip())
    {
        return Some(*addr.ip());
    }
    let ifaces = if_addrs::get_if_addrs().ok()?;
    fallback_interface_ipv4(
        ifaces
            .into_iter()
            .filter(|iface| !iface.is_loopback())
            .filter_map(|iface| match iface.ip() {
                std::net::IpAddr::V4(ip) => Some(ip),
                std::net::IpAddr::V6(_) => None,
            }),
    )
}

/// Lightweight 1-RTT UDP responder so a 12-symbol `LAN-XXXX-XXXX-XXXX` code
/// can resolve the full 32-byte `EndpointId` and QUIC port over pure UDP
/// (including across VLANs, Radmin VPN, Tailscale, ZeroTier, or direct cables).
pub struct LanProbe {
    port: u16,
    task: tokio::task::JoinHandle<()>,
}

impl LanProbe {
    pub async fn bind(node: EndpointId, quic_port: u16) -> io::Result<Self> {
        Self::bind_on(Ipv4Addr::UNSPECIFIED, node, quic_port).await
    }

    pub async fn bind_on(bind_ip: Ipv4Addr, node: EndpointId, quic_port: u16) -> io::Result<Self> {
        let socket = tokio::net::UdpSocket::bind((bind_ip, 0)).await?;
        let port = socket.local_addr()?.port();
        let expected_tag = lan_node_tag(node);
        let mut reply = [0u8; 42];
        reply[..8].copy_from_slice(LAN_PROBE_RSP);
        reply[8..40].copy_from_slice(node.as_bytes());
        reply[40..42].copy_from_slice(&quic_port.to_be_bytes());
        let task = tokio::spawn(async move {
            let mut buf = [0u8; 64];
            while let Ok((len, peer)) = socket.recv_from(&mut buf).await {
                if len == 10 && &buf[..8] == LAN_PROBE_REQ {
                    let tag = u16::from_be_bytes([buf[8], buf[9]]) & 0x0fff;
                    if tag == expected_tag {
                        let _ = socket.send_to(&reply, peer).await;
                    }
                }
            }
        });
        Ok(Self { port, task })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn lan_invite(&self, node: EndpointId, ip: Ipv4Addr) -> Option<LanRoomInvite> {
        LanRoomInvite::new(node, ip, self.port).ok()
    }

    pub async fn resolve(invite: &LanRoomInvite) -> io::Result<Route> {
        Self::resolve_addr(invite.ip, invite.probe_port, invite.node_tag).await
    }

    pub async fn resolve_addr(ip: Ipv4Addr, probe_port: u16, node_tag: u16) -> io::Result<Route> {
        let bind_ip = if ip.is_loopback() {
            Ipv4Addr::LOCALHOST
        } else {
            Ipv4Addr::UNSPECIFIED
        };
        let socket = tokio::net::UdpSocket::bind((bind_ip, 0)).await?;
        let target = SocketAddr::V4(SocketAddrV4::new(ip, probe_port));
        let mut req = [0u8; 10];
        req[..8].copy_from_slice(LAN_PROBE_REQ);
        req[8..10].copy_from_slice(&(node_tag & 0x0fff).to_be_bytes());
        let mut rsp = [0u8; 64];
        for _ in 0..6 {
            let _ = socket.send_to(&req, target).await;
            if let Ok(Ok((len, _))) =
                tokio::time::timeout(Duration::from_millis(250), socket.recv_from(&mut rsp)).await
                && len == 42
                && &rsp[..8] == LAN_PROBE_RSP
            {
                let raw_node: [u8; 32] = rsp[8..40].try_into().expect("32-byte node");
                let node = EndpointId::from_bytes(&raw_node).map_err(io::Error::other)?;
                let quic_port = u16::from_be_bytes([rsp[40], rsp[41]]);
                if quic_port != 0 && lan_node_tag(node) == (node_tag & 0x0fff) {
                    return Ok(Route {
                        node,
                        addresses: vec![SocketAddr::V4(SocketAddrV4::new(ip, quic_port))],
                        relay: None,
                    });
                }
            }
        }
        Err(io::Error::new(
            io::ErrorKind::TimedOut,
            "LAN room probe did not respond",
        ))
    }
}

impl Drop for LanProbe {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Route {
    pub node: EndpointId,
    pub addresses: Vec<SocketAddr>,
    pub relay: Option<RelayUrl>,
}

impl Route {
    pub fn from_direct_invite(invite: &DirectRoomInvite) -> Self {
        Self {
            node: invite.node,
            addresses: vec![SocketAddr::V4(invite.addr)],
            relay: None,
        }
    }

    /// Build a legacy shareable direct hint (`O1D-1-...`).
    pub fn direct_invite(&self) -> Option<DirectRoomInvite> {
        self.direct_invite_with(primary_lan_ipv4)
    }

    fn direct_invite_with(
        &self,
        primary: impl FnOnce() -> Option<Ipv4Addr>,
    ) -> Option<DirectRoomInvite> {
        let invite = self.addresses.iter().find_map(|addr| match addr {
            SocketAddr::V4(addr) => DirectRoomInvite::new(self.node, *addr).ok(),
            SocketAddr::V6(_) => None,
        });
        invite.or_else(|| {
            let first = self.addresses.first()?;
            if first.port() == 0 || !self.addresses.iter().all(|addr| addr.ip().is_loopback()) {
                return None;
            }
            DirectRoomInvite::new(self.node, SocketAddrV4::new(primary()?, first.port())).ok()
        })
    }

    /// Build a short 18-character `LAN-XXXX-XXXX-XXXX` invite using the active `LanProbe`.
    pub fn lan_invite(&self, probe_port: u16) -> Option<LanRoomInvite> {
        self.lan_invite_with(probe_port, primary_lan_ipv4)
    }

    fn lan_invite_with(
        &self,
        probe_port: u16,
        primary: impl FnOnce() -> Option<Ipv4Addr>,
    ) -> Option<LanRoomInvite> {
        let ip = self
            .addresses
            .iter()
            .find_map(|addr| match addr {
                SocketAddr::V4(v4) if is_routable_lan_ipv4(*v4.ip()) => Some(*v4.ip()),
                _ => None,
            })
            .or_else(primary)?;
        LanRoomInvite::new(self.node, ip, probe_port).ok()
    }

    fn address(&self) -> io::Result<EndpointAddr> {
        if (self.addresses.is_empty() && self.relay.is_none())
            || self.addresses.len() > 16
            || self.addresses.iter().any(|addr| {
                !addr.is_ipv4()
                    || addr.port() == 0
                    || addr.ip().is_unspecified()
                    || addr.ip().is_multicast()
            })
        {
            return Err(io::Error::other("room route bounds"));
        }
        let address = self
            .addresses
            .iter()
            .copied()
            .fold(EndpointAddr::new(self.node), EndpointAddr::with_ip_addr);
        Ok(if let Some(relay) = &self.relay {
            address.with_relay_url(relay.clone())
        } else {
            address
        })
    }
}

#[derive(Clone)]
pub struct DiscoveredRoom {
    pub route: Route,
    pub host: Option<String>,
}

fn server_candidate(
    target: &ServerShortInvite,
    info: &mdns_sd::ResolvedService,
) -> Option<(Invite, Vec<SocketAddr>)> {
    let node = info
        .get_property_val_str("node")?
        .parse::<EndpointId>()
        .ok()?;
    let tls_sha256 = HEXLOWER
        .decode(info.get_property_val_str("tls")?.as_bytes())
        .ok()?
        .try_into()
        .ok()?;
    if !target.matches(node, &tls_sha256) {
        return None;
    }
    let port = info.get_port();
    let mut private_addrs = Vec::new();
    let mut other_addrs = Vec::new();
    let mut loopback_addrs = Vec::new();
    if port == 0 {
        return None;
    }
    for ip in info.get_addresses_v4() {
        if ip.is_unspecified() || ip.is_multicast() {
            continue;
        }
        let addr = SocketAddr::from((ip, port));
        if ip.is_private() {
            private_addrs.push(addr);
        } else if ip.is_loopback() {
            loopback_addrs.push(addr);
        } else {
            other_addrs.push(addr);
        }
    }
    private_addrs.extend(other_addrs);
    if private_addrs.is_empty() {
        private_addrs.extend(loopback_addrs);
    }
    // DNS-SD can resolve AAAA before A. Keep browsing in the same deadline
    // until this matching server has a route our IPv4 dialer can use.
    if private_addrs.is_empty() {
        return None;
    }
    private_addrs.truncate(16);
    Some((Invite::Server { node, tls_sha256 }, private_addrs))
}

pub struct Discovery(ServiceDaemon);
impl Discovery {
    pub fn new() -> io::Result<Self> {
        Ok(Self(ServiceDaemon::new().map_err(io::Error::other)?))
    }

    pub fn advertise(&self, node: EndpointId, port: u16) -> io::Result<()> {
        self.advertise_host(node, port, "")
    }

    pub fn advertise_host(&self, node: EndpointId, port: u16, host: &str) -> io::Result<()> {
        let code = Invite::room(node).to_string();
        let endpoint = node.to_string();
        let info = ServiceInfo::new(
            SERVICE,
            &code,
            &format!("{code}.local."),
            (),
            port,
            &[("node", endpoint.as_str()), ("host", host)][..],
        )
        .map_err(io::Error::other)?
        .enable_addr_auto();
        self.0.register(info).map_err(io::Error::other)
    }

    /// Advertise a self-hosted `BoomServer` (`SV-XXXX-XXXX-XXXX`) on local LAN mDNS
    /// so players on the same LAN can resolve `SV-...` 100% offline without Internet.
    pub fn advertise_server(
        &self,
        node: EndpointId,
        tls_sha256: &[u8; 32],
        port: u16,
    ) -> io::Result<()> {
        let sv = ServerShortInvite::from_parts(node, tls_sha256).to_string();
        let endpoint = node.to_string();
        let tls_hex = HEXLOWER.encode(tls_sha256);
        let info = ServiceInfo::new(
            SERVER_SERVICE,
            &sv,
            &format!("{sv}.local."),
            (),
            port,
            &[("node", endpoint.as_str()), ("tls", tls_hex.as_str())][..],
        )
        .map_err(io::Error::other)?
        .enable_addr_auto();
        self.0.register(info).map_err(io::Error::other)
    }

    pub async fn find_server(
        &self,
        target: &ServerShortInvite,
        wait: Duration,
    ) -> io::Result<Option<(Invite, Option<SocketAddr>)>> {
        Ok(self
            .find_server_addrs(target, wait)
            .await?
            .map(|(inv, addrs)| (inv, addrs.into_iter().next())))
    }

    /// Resolve a `SV-...` server on LAN mDNS, returning ALL discovered IPv4
    /// addresses (private RFC1918 LAN addresses first, then other non-loopback
    /// IPv4s, falling back to loopback if present) so multi-NIC Windows PCs
    /// (WSL/Docker/Hyper-V/Radmin) never get stuck on a dead virtual adapter.
    pub async fn find_server_addrs(
        &self,
        target: &ServerShortInvite,
        wait: Duration,
    ) -> io::Result<Option<(Invite, Vec<SocketAddr>)>> {
        let receiver = self.0.browse(SERVER_SERVICE).map_err(io::Error::other)?;
        let mut found = None;
        let _ = tokio::time::timeout(wait, async {
            while let Ok(event) = receiver.recv_async().await {
                if let ServiceEvent::ServiceResolved(info) = event
                    && let Some(route) = server_candidate(target, &info)
                {
                    found = Some(route);
                    break;
                }
            }
        })
        .await;
        let _ = self.0.stop_browse(SERVER_SERVICE);
        Ok(found)
    }

    pub async fn rooms(&self, wait: Duration) -> io::Result<Vec<Route>> {
        Ok(self
            .named_rooms(wait)
            .await?
            .into_iter()
            .map(|room| room.route)
            .collect())
    }

    pub async fn named_rooms(&self, wait: Duration) -> io::Result<Vec<DiscoveredRoom>> {
        let receiver = self.0.browse(SERVICE).map_err(io::Error::other)?;
        let mut routes = BTreeMap::new();
        let _ = tokio::time::timeout(wait, async {
            while let Ok(event) = receiver.recv_async().await {
                match event {
                    ServiceEvent::ServiceResolved(info) => {
                        let Some(code) = info
                            .get_fullname()
                            .strip_suffix(&format!(".{SERVICE}"))
                            .and_then(|name| name.parse::<Invite>().ok())
                        else {
                            continue;
                        };
                        let Some(node) = info
                            .get_property_val_str("node")
                            .and_then(|key| key.parse().ok())
                        else {
                            continue;
                        };
                        if routes.len() >= 64
                            || !matches!(code, Invite::Room(_))
                            || !code.matches_node(node)
                        {
                            continue;
                        }
                        let addresses = info
                            .get_addresses_v4()
                            .into_iter()
                            .filter(|ip| !ip.is_loopback())
                            .take(16)
                            .map(|ip| SocketAddr::from((ip, info.get_port())))
                            .collect();
                        let route = Route {
                            node,
                            addresses,
                            relay: None,
                        };
                        if route.address().is_ok() {
                            let host = info
                                .get_property_val_str("host")
                                .filter(|name| {
                                    (1..=MAX_NAME).contains(&name.len())
                                        && !name.chars().any(char::is_control)
                                })
                                .map(str::to_owned);
                            routes.insert(
                                info.get_fullname().to_owned(),
                                DiscoveredRoom { route, host },
                            );
                        }
                    }
                    ServiceEvent::ServiceRemoved(_, name) => {
                        routes.remove(&name);
                    }
                    _ => {}
                }
            }
        })
        .await;
        let _ = self.0.stop_browse(SERVICE);
        Ok(routes.into_values().collect())
    }
}
impl Drop for Discovery {
    fn drop(&mut self) {
        let _ = self.0.shutdown();
    }
}

pub async fn endpoint(public: bool) -> io::Result<Endpoint> {
    let mode = if public {
        RelayMode::Default
    } else {
        RelayMode::Disabled
    };
    crate::endpoint_builder((Ipv4Addr::UNSPECIFIED, 0).into(), mode, None)?
        .bind()
        .await
        .map_err(io::Error::other)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinError {
    Unavailable,
    Version,
    Denied,
}
impl std::fmt::Display for JoinError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "room unavailable",
            Self::Version => "room package differs",
            Self::Denied => "room admission denied",
        })
    }
}
impl std::error::Error for JoinError {}

pub async fn join(
    endpoint: &Endpoint,
    code: &Invite,
    route: &Route,
    package: [u8; 32],
    name: &str,
) -> Result<Connection, JoinError> {
    if !matches!(code, Invite::Room(_)) || !(1..=MAX_NAME).contains(&name.len()) {
        return Err(JoinError::Denied);
    }
    if !code.matches_node(route.node) {
        return Err(JoinError::Unavailable);
    }
    let wire_code = Invite::room(route.node).to_string();
    debug_assert_eq!(wire_code.len(), ROOM_CODE);
    tokio::time::timeout(TIMEOUT, async {
        let address = route.address().map_err(|_| JoinError::Unavailable)?;
        let connection = crate::connect(endpoint, code, address)
            .await
            .map_err(|_| JoinError::Unavailable)?;
        let admission = async {
            let (mut send, mut recv) = connection.open_bi().await.map_err(io::Error::other)?;
            send.write_all(MAGIC).await?;
            send.write_all(wire_code.as_bytes()).await?;
            send.write_all(&package).await?;
            send.write_u8(name.len() as u8).await?;
            send.write_all(name.as_bytes()).await?;
            send.finish().map_err(io::Error::other)?;
            recv.read_u8().await
        }
        .await
        .map_err(|_| JoinError::Unavailable);
        match admission {
            Ok(0) => Ok(connection),
            status => {
                connection.close(1u32.into(), b"room admission rejected");
                Err(match status {
                    Ok(1) => JoinError::Version,
                    Ok(_) => JoinError::Denied,
                    Err(e) => e,
                })
            }
        }
    })
    .await
    .map_err(|_| JoinError::Unavailable)?
}

pub async fn admit(
    connection: &Connection,
    node: EndpointId,
    package: [u8; 32],
    valid_name: impl Fn(&str) -> bool,
) -> io::Result<String> {
    tokio::time::timeout(TIMEOUT, async {
        let (mut send, mut recv) = connection.accept_bi().await.map_err(io::Error::other)?;
        let mut magic = [0; 8];
        let mut code = [0; ROOM_CODE];
        let mut fingerprint = [0; 32];
        recv.read_exact(&mut magic)
            .await
            .map_err(io::Error::other)?;
        recv.read_exact(&mut code).await.map_err(io::Error::other)?;
        recv.read_exact(&mut fingerprint)
            .await
            .map_err(io::Error::other)?;
        let len = recv.read_u8().await? as usize;
        let mut name = [0; MAX_NAME];
        if len <= name.len() {
            recv.read_exact(&mut name[..len])
                .await
                .map_err(io::Error::other)?;
        }
        let name = name
            .get(..len)
            .and_then(|bytes| std::str::from_utf8(bytes).ok());
        let code = std::str::from_utf8(&code)
            .ok()
            .and_then(|code| code.parse::<Invite>().ok());
        let status =
            if magic != *MAGIC || code != Some(Invite::room(node)) || !name.is_some_and(valid_name)
            {
                2
            } else if package != fingerprint {
                1
            } else {
                0
            };
        send.write_u8(status).await?;
        send.finish().map_err(io::Error::other)?;
        if status == 0 {
            Ok(name.expect("admitted name").into())
        } else {
            let _ = tokio::time::timeout(Duration::from_millis(750), send.stopped()).await;
            Err(io::Error::other("room admission rejected"))
        }
    })
    .await
    .map_err(|_| io::Error::other("room admission deadline"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lan_server_waits_for_ipv4_after_ipv6_only_resolution() {
        let node = crate::SecretKey::generate().public();
        let tls = [7; 32];
        let target = ServerShortInvite::from_parts(node, &tls);
        let id = node.to_string();
        let resolved = |ip: &str, port, pin: u8| {
            let cert = HEXLOWER.encode(&[pin; 32]);
            ServiceInfo::new(
                SERVER_SERVICE,
                "sample",
                "sample.local.",
                ip,
                port,
                &[("node", id.as_str()), ("tls", cert.as_str())][..],
            )
            .unwrap()
            .as_resolved_service()
        };
        let events = [
            resolved("::1", 4000, 7),
            resolved("192.0.2.3", 4001, 6),
            resolved("192.0.2.4", 0, 7),
            resolved("192.0.2.5", 4000, 7),
        ];
        let (invite, addrs) = events
            .iter()
            .find_map(|info| server_candidate(&target, info))
            .unwrap();
        assert_eq!(
            invite,
            Invite::Server {
                node,
                tls_sha256: tls
            }
        );
        assert_eq!(addrs, ["192.0.2.5:4000".parse::<SocketAddr>().unwrap()]);
    }

    #[test]
    fn direct_invite_prefers_the_first_usable_ipv4() {
        let route = Route {
            node: crate::SecretKey::generate().public(),
            addresses: [
                "[::1]:111",
                "127.0.0.1:222",
                "192.0.2.2:0",
                "169.254.3.4:333",
                "192.0.2.2:444",
            ]
            .map(|addr| addr.parse().unwrap())
            .into(),
            relay: Some("https://example.com".parse().unwrap()),
        };
        let direct = route.direct_invite().unwrap();
        assert_eq!(direct.addr.to_string(), "169.254.3.4:333");
        let direct_route = Route::from_direct_invite(&direct);
        assert_eq!(direct_route.node, route.node);
        assert_eq!(direct_route.addresses, [SocketAddr::V4(direct.addr)]);
        assert!(direct_route.relay.is_none());
    }

    #[test]
    fn direct_invite_uses_primary_ipv4_with_first_loopback_port() {
        let mut route = Route {
            node: crate::SecretKey::generate().public(),
            addresses: [
                "127.0.0.1:111".parse().unwrap(),
                "127.0.0.2:222".parse().unwrap(),
            ]
            .into(),
            relay: None,
        };
        let ip = Ipv4Addr::new(192, 0, 2, 42);
        assert_eq!(
            route.direct_invite_with(|| Some(ip)).unwrap().addr,
            SocketAddrV4::new(ip, 111)
        );
        assert_eq!(route.lan_invite_with(54321, || Some(ip)).unwrap().ip, ip);
        assert!(route.direct_invite_with(|| None).is_none());
        route.addresses.push("0.0.0.0:333".parse().unwrap());
        assert!(route.direct_invite_with(|| Some(ip)).is_none());
        route.addresses.clear();
        assert!(route.direct_invite().is_none());
    }

    #[test]
    fn offline_lan_fallback_prefers_rfc1918_over_link_local_and_rejects_loopback() {
        assert_eq!(
            fallback_interface_ipv4([
                Ipv4Addr::LOCALHOST,
                Ipv4Addr::new(169, 254, 10, 20),
                Ipv4Addr::new(10, 93, 0, 2),
            ]),
            Some(Ipv4Addr::new(10, 93, 0, 2))
        );
        assert_eq!(
            fallback_interface_ipv4([Ipv4Addr::UNSPECIFIED, Ipv4Addr::LOCALHOST]),
            None
        );
        assert_eq!(
            fallback_interface_ipv4([Ipv4Addr::new(169, 254, 10, 20)]),
            Some(Ipv4Addr::new(169, 254, 10, 20))
        );
    }

    #[tokio::test]
    async fn lan_probe_resolves_full_node_key_over_udp_and_rejects_wrong_tag() {
        let node = crate::SecretKey::from_bytes(&[33; 32]).public();
        let probe = LanProbe::bind_on(Ipv4Addr::LOCALHOST, node, 41999)
            .await
            .unwrap();
        let tag = lan_node_tag(node);
        assert!(
            LanProbe::resolve_addr(Ipv4Addr::LOCALHOST, probe.port(), tag ^ 1)
                .await
                .is_err()
        );
        let route = LanProbe::resolve_addr(Ipv4Addr::LOCALHOST, probe.port(), tag)
            .await
            .unwrap();
        assert_eq!(route.node, node);
        assert_eq!(
            route.addresses,
            [SocketAddr::V4(SocketAddrV4::new(
                Ipv4Addr::LOCALHOST,
                41999
            ))]
        );
    }
}
