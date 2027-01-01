//! LAN-only networking helpers: address validation, local IPv4 discovery (no packets
//! sent), URL/host selection and certificate SAN lists.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, UdpSocket};

use crate::error::RelayError;

/// Parse `--bind`: must be an IP literal (never a hostname). `0.0.0.0` / `::` bind all
/// interfaces; a LAN or loopback address binds only that interface.
pub fn parse_bind(s: &str) -> Result<IpAddr, RelayError> {
    s.parse::<IpAddr>()
        .map_err(|_| RelayError::Usage(format!("--bind expects an IP address literal, got {s:?}")))
}

/// Best-effort local IPv4 address on the default route.
///
/// Uses the UDP `connect` route-lookup trick against TEST-NET-1 (`192.0.2.1:9`): a UDP
/// `connect` only selects a local source address in the kernel and sends **zero**
/// packets. Returns `None` when the host has no route (offline LAN); callers fall back
/// to the loopback URL.
pub fn detect_lan_ipv4() -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:9").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified() => Some(v4),
        _ => None,
    }
}

pub fn is_loopback(ip: IpAddr) -> bool {
    ip.is_loopback()
}

/// Host to put in the printed LAN URL for a bound address.
pub fn advertised_host(bind: IpAddr, lan_ipv4: Option<Ipv4Addr>) -> String {
    match bind {
        IpAddr::V4(v4) if v4.is_unspecified() => lan_ipv4
            .map(|v| v.to_string())
            .unwrap_or_else(|| "127.0.0.1".to_string()),
        IpAddr::V6(v6) if v6.is_unspecified() => lan_ipv4
            .map(|v| v.to_string())
            .unwrap_or_else(|| "::1".to_string()),
        other => other.to_string(),
    }
}

/// Local loopback URL host for the bound address.
pub fn loopback_host(bind: IpAddr) -> &'static str {
    match bind {
        IpAddr::V6(_) => "::1",
        IpAddr::V4(_) => "127.0.0.1",
    }
}

/// Subject alternative names for the ephemeral certificate: localhost, loopback and the
/// bound / detected LAN addresses.
pub fn cert_sans(bind: IpAddr, lan_ipv4: Option<Ipv4Addr>) -> Vec<String> {
    let mut sans = vec![
        "localhost".to_string(),
        "127.0.0.1".to_string(),
        "::1".to_string(),
    ];
    if !bind.is_unspecified() {
        sans.push(bind.to_string());
    }
    if let Some(v4) = lan_ipv4 {
        sans.push(v4.to_string());
    }
    sans.sort();
    sans.dedup();
    sans
}

pub fn is_unspecified(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_unspecified(),
        IpAddr::V6(v6) => v6.is_unspecified(),
    }
}

pub fn loopback_v6() -> Ipv6Addr {
    Ipv6Addr::LOCALHOST
}
