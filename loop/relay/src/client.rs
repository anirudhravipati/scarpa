//! Blocking status client for `scarpa-relay status`.
//!
//! Loopback only: refuses any host other than `127.0.0.1`, `::1` or `localhost`. Tries
//! HTTPS first with the loopback-only ephemeral-cert verifier; if the TLS handshake
//! fails (server started with `--no-tls`) it retries plain HTTP on the same loopback
//! address. Never contacts a LAN or internet host.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, StreamOwned};

use crate::error::RelayError;
use crate::tls::loopback_client_config;

const IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Resolve the loopback host accepted by the status client.
pub fn loopback_socket(host: &str, port: u16) -> Result<SocketAddr, RelayError> {
    let ip: IpAddr = match host {
        "localhost" => IpAddr::V4(Ipv4Addr::LOCALHOST),
        "127.0.0.1" => IpAddr::V4(Ipv4Addr::LOCALHOST),
        "::1" | "[::1]" => IpAddr::V6(Ipv6Addr::LOCALHOST),
        other => {
            return Err(RelayError::Usage(format!(
                "status only queries the loopback relay (host 127.0.0.1, ::1 or localhost; got {other:?})"
            )))
        }
    };
    Ok(SocketAddr::new(ip, port))
}

fn build_request(port: u16, token: Option<&str>) -> String {
    let mut req = format!(
        "GET /api/status HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: application/json\r\nConnection: close\r\n"
    );
    if let Some(t) = token {
        req.push_str(&format!("Authorization: Bearer {t}\r\n"));
    }
    req.push_str("\r\n");
    req
}

fn parse_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response (no header terminator)".to_string())?;
    let head = std::str::from_utf8(&raw[..split]).map_err(|_| "non-UTF-8 HTTP headers".to_string())?;
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let mut parts = status_line.split_whitespace();
    let version = parts.next().unwrap_or("");
    let code: u16 = parts
        .next()
        .and_then(|c| c.parse().ok())
        .ok_or_else(|| format!("malformed HTTP status line: {status_line:?}"))?;
    if !version.starts_with("HTTP/1.") {
        return Err(format!("unexpected HTTP version: {status_line:?}"));
    }
    let mut content_length: Option<usize> = None;
    let mut chunked = false;
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            let name = name.trim().to_ascii_lowercase();
            let value = value.trim();
            if name == "content-length" {
                content_length = value.parse::<usize>().ok();
            } else if name == "transfer-encoding" && value.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
        }
    }
    let body = &raw[split + 4..];
    let body = if chunked {
        decode_chunked(body)?
    } else if let Some(len) = content_length {
        if body.len() < len {
            return Err(format!(
                "truncated HTTP body: expected {len} bytes, got {}",
                body.len()
            ));
        }
        body[..len].to_vec()
    } else {
        body.to_vec()
    };
    Ok((code, body))
}

fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    loop {
        let Some(pos) = data.windows(2).position(|w| w == b"\r\n") else {
            return Err("malformed chunked body".to_string());
        };
        let line = std::str::from_utf8(&data[..pos]).map_err(|_| "malformed chunk size".to_string())?;
        let size_hex = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16).map_err(|_| "malformed chunk size".to_string())?;
        data = &data[pos + 2..];
        if size == 0 {
            break;
        }
        if data.len() < size + 2 {
            return Err("truncated chunked body".to_string());
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
    Ok(out)
}

fn read_all(stream: &mut impl Read) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    stream.read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Why an HTTPS status attempt failed: the TCP connect failed (nothing listening —
/// do not retry HTTP) or the TLS/HTTP exchange failed (the server may be `--no-tls`,
/// so retry plain HTTP).
enum HttpsError {
    Connect(String),
    Protocol(String),
}

fn https_get(addr: SocketAddr, port: u16, token: Option<&str>) -> Result<Vec<u8>, HttpsError> {
    let config: ClientConfig =
        loopback_client_config().map_err(|e| HttpsError::Protocol(e.to_string()))?;
    let server_name = ServerName::try_from("localhost")
        .map_err(|e| HttpsError::Protocol(e.to_string()))?;
    let conn = ClientConnection::new(Arc::new(config), server_name)
        .map_err(|e| HttpsError::Protocol(e.to_string()))?;
    let tcp = TcpStream::connect_timeout(&addr, IO_TIMEOUT).map_err(|e| HttpsError::Connect(e.to_string()))?;
    tcp.set_read_timeout(Some(IO_TIMEOUT))
        .map_err(|e| HttpsError::Protocol(e.to_string()))?;
    tcp.set_write_timeout(Some(IO_TIMEOUT))
        .map_err(|e| HttpsError::Protocol(e.to_string()))?;
    let mut tls = StreamOwned::new(conn, tcp);
    let req = build_request(port, token);
    tls.write_all(req.as_bytes())
        .map_err(|e| HttpsError::Protocol(e.to_string()))?;
    tls.flush().map_err(|e| HttpsError::Protocol(e.to_string()))?;
    read_all(&mut tls).map_err(HttpsError::Protocol)
}

fn http_get(addr: SocketAddr, port: u16, token: Option<&str>) -> Result<Vec<u8>, String> {
    let mut tcp = TcpStream::connect_timeout(&addr, IO_TIMEOUT).map_err(|e| e.to_string())?;
    tcp.set_read_timeout(Some(IO_TIMEOUT)).map_err(|e| e.to_string())?;
    tcp.set_write_timeout(Some(IO_TIMEOUT)).map_err(|e| e.to_string())?;
    let req = build_request(port, token);
    tcp.write_all(req.as_bytes()).map_err(|e| e.to_string())?;
    tcp.flush().map_err(|e| e.to_string())?;
    read_all(&mut tcp)
}

/// Query `GET /api/status` on a running loopback relay. Auto-detects TLS: HTTPS first,
/// plain HTTP fallback for `--no-tls` servers. Returns the parsed status JSON.
pub fn query_status(host: &str, port: u16, token: Option<&str>) -> Result<serde_json::Value, RelayError> {
    let addr = loopback_socket(host, port)?;
    let context = format!("{host}:{port}");
    let raw = match https_get(addr, port, token) {
        Ok(raw) => raw,
        // Nothing is listening on the port: retrying plain HTTP would fail the same way.
        Err(HttpsError::Connect(reason)) => {
            return Err(RelayError::Io {
                context,
                reason: format!("cannot query relay: {reason}"),
            })
        }
        // TLS handshake failed: the relay may run with --no-tls; retry plain HTTP.
        Err(HttpsError::Protocol(_tls_err)) => http_get(addr, port, token).map_err(|e| {
            RelayError::Io {
                context: context.clone(),
                reason: format!("cannot query relay: {e}"),
            }
        })?,
    };
    let (status, body) = parse_http_response(&raw).map_err(|reason| RelayError::Io {
        context: context.clone(),
        reason,
    })?;
    let value: serde_json::Value = serde_json::from_slice(&body).map_err(|e| RelayError::Io {
        context: context.clone(),
        reason: format!("relay returned non-JSON status (HTTP {status}): {e}"),
    })?;
    if status != 200 {
        let message = value
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("request refused");
        let code = value.get("error").and_then(|v| v.as_str()).unwrap_or("error");
        return Err(RelayError::Io {
            context,
            reason: format!("relay returned HTTP {status} [{code}]: {message}"),
        });
    }
    Ok(value)
}
