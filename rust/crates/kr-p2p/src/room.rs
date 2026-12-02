//! O1 discovery and admission. DNS-SD supplies only an untrusted local hint;
//! the code commits to the full node key verified by the iroh handshake.
use crate::{
    Connection, DirectRoomInvite, Endpoint, EndpointAddr, EndpointId, Invite, RelayMode, RelayUrl,
    code::is_routable_lan_ipv4,
};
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
const MAGIC: &[u8; 8] = b"BOOM-O1\0";
const ROOM_CODE: usize = 24;
const MAX_NAME: usize = 64;
const TIMEOUT: Duration = Duration::from_secs(5);

/// Ask the OS which IPv4 source it would use. UDP connect sends no packet.
pub fn primary_lan_ipv4() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(addr) if is_routable_lan_ipv4(*addr.ip()) => Some(*addr.ip()),
        _ => None,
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

    /// Build a shareable hint. For a loopback route, the endpoint must also
    /// listen on the selected LAN address for the hint to be reachable.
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
    tokio::time::timeout(TIMEOUT, async {
        let address = route.address().map_err(|_| JoinError::Unavailable)?;
        let connection = crate::connect(endpoint, code, address)
            .await
            .map_err(|_| JoinError::Unavailable)?;
        let admission = async {
            let (mut send, mut recv) = connection.open_bi().await.map_err(io::Error::other)?;
            send.write_all(MAGIC).await?;
            send.write_all(code.to_string().as_bytes()).await?;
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
        assert!(route.direct_invite_with(|| None).is_none());
        route.addresses.push("0.0.0.0:333".parse().unwrap());
        assert!(route.direct_invite_with(|| Some(ip)).is_none());
        route.addresses.clear();
        assert!(route.direct_invite().is_none());
    }
}
