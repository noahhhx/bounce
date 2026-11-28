//! Finds the server over mDNS for [`Server::Discover`].

use std::collections::BTreeSet;
use std::io;
use std::net::{SocketAddr, SocketAddrV6};
use std::time::{Duration, Instant};

use bounce_client_core::transport::Resolver;
use bounce_common::protocol::MDNS_SERVICE;
use mdns_sd::{ScopedIp, ServiceDaemon, ServiceEvent};
use tracing::info;

use crate::config::Server;

/// Responders answer within 120 ms (RFC 6762 section 6). This leaves room
/// for the browser's retransmits when a query or answer is lost.
const DISCOVERY_TIMEOUT: Duration = Duration::from_secs(5);

/// The daemon resolves a service once per interface that answers, each time
/// with the addresses learned so far. Waiting this long after the first
/// gathers every interface's answer, so the choice does not depend on which
/// link answered first.
const SETTLE: Duration = Duration::from_millis(500);

impl Resolver for Server {
    fn resolve(&self) -> io::Result<SocketAddr> {
        match self {
            Self::Fixed(server) => Ok(*server),
            Self::Discover => discover(DISCOVERY_TIMEOUT),
        }
    }
}

/// A fresh daemon per lookup, so a server that changed address is never
/// answered from a stale cache, and no mDNS thread runs while connected.
fn discover(timeout: Duration) -> io::Result<SocketAddr> {
    let daemon = ServiceDaemon::new().map_err(io::Error::other)?;
    let found = browse(&daemon, timeout);
    let _ = daemon.shutdown();
    found
}

fn browse(daemon: &ServiceDaemon, timeout: Duration) -> io::Result<SocketAddr> {
    let events = daemon.browse(MDNS_SERVICE).map_err(io::Error::other)?;
    let mut deadline = Instant::now() + timeout;
    let mut found: Option<(String, BTreeSet<SocketAddr>)> = None;
    while let Ok(event) = events.recv_deadline(deadline) {
        let ServiceEvent::ServiceResolved(service) = event else {
            continue;
        };
        let name = service.get_fullname();
        let port = service.get_port();
        let offered = service
            .get_addresses()
            .iter()
            .map(|ip| socket_addr(ip, port));
        match &mut found {
            None => {
                found = Some((name.to_owned(), offered.collect()));
                deadline = deadline.min(Instant::now() + SETTLE);
            }
            Some((first, addrs)) if first == name => addrs.extend(offered),
            Some(_) => {}
        }
    }
    let Some((name, addrs)) = found else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("no {MDNS_SERVICE} answered within {timeout:?}"),
        ));
    };
    let server = prefer_ipv4(addrs.iter().copied()).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{name} offered no address"),
        )
    })?;
    info!(name, %server, offered = ?addrs, "discovered server");
    Ok(server)
}

fn socket_addr(ip: &ScopedIp, port: u16) -> SocketAddr {
    match ip {
        ScopedIp::V6(v6) => SocketAddrV6::new(*v6.addr(), port, 0, v6.scope_id().index).into(),
        ip => SocketAddr::new(ip.to_ip_addr(), port),
    }
}

fn prefer_ipv4(offered: impl IntoIterator<Item = SocketAddr>) -> Option<SocketAddr> {
    offered
        .into_iter()
        .min_by_key(|addr| (addr.is_ipv6(), *addr))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_prefers_ipv4_when_both_are_offered() {
        let v6 = SocketAddr::from(([0xfe80, 0, 0, 0, 0, 0, 0, 1], 7700));
        let v4 = SocketAddr::from(([192, 168, 1, 5], 7700));
        assert_eq!(prefer_ipv4([v6, v4]), Some(v4));
        assert_eq!(prefer_ipv4([v6]), Some(v6));
        assert_eq!(prefer_ipv4([]), None);
    }
}
