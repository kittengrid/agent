use ipnetwork::Ipv4Network;
use serde::Deserialize;
use std::{fmt, io, net::Ipv4Addr};

/// The local side of a tunnel, compatible with the peer registration response.
#[derive(Deserialize, Clone)]
pub struct Peer {
    pub address: Ipv4Addr,
    pub public_key: String,
    pub private_key: String,
    pub network: String,
}

impl fmt::Debug for Peer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Peer")
            .field("address", &self.address)
            .field("public_key", &self.public_key)
            .field("network", &self.network)
            .finish_non_exhaustive()
    }
}

// Keep the agent's existing owned-value accessors for API compatibility.
impl Peer {
    pub fn network(&self) -> String {
        self.network.clone()
    }
    pub fn public_key(&self) -> String {
        self.public_key.clone()
    }
    pub fn private_key(&self) -> String {
        self.private_key.clone()
    }
    pub fn address(&self) -> Ipv4Addr {
        self.address
    }
}

/// Remote WireGuard gateway. `address` is its tunnel IP; `public_url` is host:port.
#[derive(Deserialize, Debug, Clone)]
pub struct Endpoint {
    pub public_url: String,
    pub address: Ipv4Addr,
    pub public_key: String,
    pub network: String,
}

impl Endpoint {
    pub fn network(&self) -> String {
        self.network.clone()
    }
    pub fn public_key(&self) -> String {
        self.public_key.clone()
    }
    pub fn address(&self) -> Ipv4Addr {
        self.address
    }
    pub fn public_url(&self) -> String {
        self.public_url.clone()
    }
}

/// Which inner IP addresses the authenticated WireGuard gateway can route.
#[derive(Clone, Copy, Debug)]
pub enum SourcePolicy {
    /// Allow the peer's assigned IPv4 network (existing agent behavior).
    TunnelNetwork,
    /// Accept only the gateway's tunnel IP. The gateway must block peer-to-peer
    /// forwarding before SNAT; a client cannot distinguish sources after SNAT.
    GatewayOnly,
}

impl SourcePolicy {
    pub(crate) fn allowed_network(
        self,
        network: Ipv4Network,
        local: Ipv4Addr,
        gateway: Ipv4Addr,
    ) -> io::Result<Ipv4Network> {
        if !network.contains(local) {
            return Err(crate::invalid(
                "Peer address must belong to its IPv4 network",
            ));
        }
        match self {
            Self::TunnelNetwork => Ok(network),
            Self::GatewayOnly if gateway != local && network.contains(gateway) => {
                Ok(gateway.into())
            }
            Self::GatewayOnly => Err(crate::invalid(
                "Expected a distinct gateway in the peer network",
            )),
        }
    }
}
