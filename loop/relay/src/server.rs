//! HTTP(S) + WebSocket server, control API and ingestion loop.

use std::collections::HashMap;
use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, DefaultBodyLimit, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::error::RelayError;
use crate::files::OutDir;
use crate::interface::{
    now_unix_us, parse_interface_message, parse_say_request, InterfaceInbound, InterfaceOut,
    InterfaceState, IntentAck, PhoneIntent, MAX_AUDIO_QUERY_LIMIT, MAX_INTERFACE_EVENTS,
    MAX_STATE_BODY_BYTES, MAX_TTS_BODY_BYTES,
};
use crate::net::{cert_sans, detect_lan_ipv4};
use crate::page::PAGE_HTML;
use crate::protocol::{
    decode_binary, parse_client_control, ClientControl, FrameFormat, IncomingBinary, ServerControl,
    MAX_AUDIO_BYTES, MAX_FRAME_BYTES, MAX_FRAME_SIDE, MAX_WS_MESSAGE_BYTES, PROTOCOL_VERSION,
};
use crate::registry::{now_unix_ms, sanitize_device_name, DeviceRecord, Role};
use crate::ring::StoredFrame;
use crate::state::{
    BoundInfo, RelayState, ServerConfig, StatusReport, StopReason, TokenSpec,
};
use crate::tls::TlsIdentity;
use crate::token::{hex_encode, SessionAuth};

/// Peer address carried through axum's `ConnectInfo` for both the plain TCP listener
/// and the TLS listener (the newtype lets us implement `Connected` for `TlsListener`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerAddr(pub SocketAddr);

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, TcpListener>>
    for PeerAddr
{
    fn connect_info(stream: axum::serve::IncomingStream<'_, TcpListener>) -> Self {
        PeerAddr(*stream.remote_addr())
    }
}

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_, TlsListener>>
    for PeerAddr
{
    fn connect_info(stream: axum::serve::IncomingStream<'_, TlsListener>) -> Self {
        PeerAddr(*stream.remote_addr())
    }
}

/// Who is calling the control API.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlAuth {
    /// Request came from a loopback peer (`127.0.0.1` / `::1`): trusted, sees pairing secrets.
    Loopback,
    /// Remote peer presenting the valid session token: allowed, but never sees token/code.
    Token,
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hex_encode(&hasher.finalize())
}

// ---------------------------------------------------------------------------
// Control API authorization
// ---------------------------------------------------------------------------

/// Control API rule: loopback peers are trusted; every other peer must present the
/// session token either as `Authorization: Bearer <token>`, `X-Scarpa-Token: <token>`,
/// or `?token=<token>`. Wrong/expired/revoked tokens are typed refusals.
pub fn authorize_control(
    state: &RelayState,
    peer: SocketAddr,
    headers: &HeaderMap,
    query_token: Option<&str>,
) -> Result<ControlAuth, RelayError> {
    if peer.ip().is_loopback() {
        return Ok(ControlAuth::Loopback);
    }
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ").or_else(|| v.strip_prefix("bearer ")))
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let direct = headers
        .get("x-scarpa-token")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let token = bearer.or(direct).or(query_token.map(str::trim).filter(|t| !t.is_empty()));
    match token {
        None => Err(RelayError::Unauthorized(
            "control API requires a loopback connection or the session token (Authorization: Bearer <token> or ?token=)".to_string(),
        )),
        Some(t) => state
            .validate_token(t)
            .map(|()| ControlAuth::Token),
    }
}

fn json_error(err: &RelayError) -> Response {
    let status = StatusCode::from_u16(err.http_status()).unwrap_or(StatusCode::BAD_REQUEST);
    (
        status,
        Json(json!({
            "ok": false,
            "error": err.code(),
            "code": err.code(),
            "message": err.to_string(),
        })),
    )
        .into_response()
}

fn json_bad_request(code: &str, message: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "ok": false, "error": code, "code": code, "message": message.into() })),
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// Router and simple handlers
// ---------------------------------------------------------------------------

pub fn router(state: RelayState) -> Router {
    Router::new()
        .route("/", get(page_handler))
        .route("/join", get(page_handler))
        .route("/ws", get(ws_handler))
        .route("/ws/phone", get(ws_phone_handler))
        .route(
            "/api/interface/state",
            post(publish_state_handler).layer(DefaultBodyLimit::max(MAX_STATE_BODY_BYTES + 1024)),
        )
        .route("/api/interface/events", get(interface_events_handler))
        .route("/api/interface/audio", get(interface_audio_handler))
        .route(
            "/api/interface/audio/latest",
            get(interface_audio_latest_handler),
        )
        .route(
            "/api/interface/say",
            post(say_handler)
                .delete(say_stop_handler)
                .layer(DefaultBodyLimit::max(MAX_TTS_BODY_BYTES + 1024)),
        )
        .route("/api/interface/status", get(interface_status_handler))
        .route("/api/pair", post(pair_handler).layer(DefaultBodyLimit::max(4096)))
        .route("/api/status", get(status_handler))
        .route(
            "/api/snapshot",
            post(snapshot_handler).layer(DefaultBodyLimit::max(8192)),
        )
        .route("/api/frame/latest", get(frame_latest_handler))
        .route(
            "/api/revoke",
            post(revoke_handler).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/api/token/rotate",
            post(rotate_handler).layer(DefaultBodyLimit::max(1024)),
        )
        .with_state(state)
}

async fn page_handler() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (
                header::REFERRER_POLICY,
                "no-referrer",
            ),
        ],
        PAGE_HTML,
    )
        .into_response()
}

#[derive(Debug, Deserialize, Default)]
struct WsQuery {
    token: Option<String>,
    code: Option<String>,
    device: Option<String>,
    role: Option<String>,
}

fn authorize_ws(state: &RelayState, q: &WsQuery, source: std::net::IpAddr) -> Result<(), RelayError> {
    match (&q.token, &q.code) {
        (Some(t), _) if !t.is_empty() => state.validate_token(t),
        (Some(_), Some(c)) | (None, Some(c)) if !c.is_empty() => {
            state.exchange_code_from(source, c).map(|_| ())
        }
        _ => Err(RelayError::MissingToken),
    }
}

async fn ws_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    Query(q): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    if let Err(e) = authorize_ws(&state, &q, peer.0.ip()) {
        return json_error(&e);
    }
    let role = match Role::parse(q.role.as_deref().unwrap_or("")) {
        Ok(r) => r,
        Err(e) => return json_error(&e),
    };
    let name = match sanitize_device_name(q.device.as_deref().unwrap_or("phone")) {
        Ok(n) => n,
        Err(e) => return json_error(&e),
    };
    {
        let reg = match state.registry_lock() {
            Ok(r) => r,
            Err(e) => return json_error(&e),
        };
        if reg.connected_count() >= reg.max_devices() {
            return json_error(&RelayError::MaxDevices {
                max: reg.max_devices(),
            });
        }
    }
    let upgrade = ws
        .max_message_size(MAX_WS_MESSAGE_BYTES)
        .max_frame_size(MAX_WS_MESSAGE_BYTES);
    upgrade.on_upgrade(move |socket| async move {
        if role == Role::Interface {
            run_interface_device(state, socket, name, peer.0).await;
        } else {
            run_device(state, socket, name, role, peer.0).await;
        }
    })
}

/// `GET /ws/phone?token=...&device=<name>` — dedicated interface WebSocket (same token
/// or code auth as `/ws`; equivalent to `/ws?...&role=interface`).
async fn ws_phone_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    Query(q): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    if let Err(e) = authorize_ws(&state, &q, peer.0.ip()) {
        return json_error(&e);
    }
    if let Some(role) = q.role.as_deref() {
        if role != "interface" {
            return json_error(&RelayError::InvalidRole(role.to_string()));
        }
    }
    let name = match sanitize_device_name(q.device.as_deref().unwrap_or("phone")) {
        Ok(n) => n,
        Err(e) => return json_error(&e),
    };
    {
        let reg = match state.registry_lock() {
            Ok(r) => r,
            Err(e) => return json_error(&e),
        };
        if reg.connected_count() >= reg.max_devices() {
            return json_error(&RelayError::MaxDevices {
                max: reg.max_devices(),
            });
        }
    }
    let upgrade = ws
        .max_message_size(MAX_WS_MESSAGE_BYTES)
        .max_frame_size(MAX_WS_MESSAGE_BYTES);
    upgrade.on_upgrade(move |socket| async move {
        run_interface_device(state, socket, name, peer.0).await;
    })
}

async fn pair_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    body: axum::body::Bytes,
) -> Response {
    #[derive(Deserialize)]
    struct PairRequest {
        code: String,
    }
    let req: PairRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => {
            return json_bad_request(
                "bad_request",
                format!("expected JSON {{\"code\":\"123456\"}}: {e}"),
            )
        }
    };
    match state.exchange_code_from(peer.0.ip(), &req.code) {
        Ok(token) => {
            state.emit("paired", "pairing code exchanged for the session token (now single-use)");
            (StatusCode::OK, Json(json!({ "ok": true, "token": token }))).into_response()
        }
        Err(e) => json_error(&e),
    }
}

fn control_auth(
    state: &RelayState,
    peer: SocketAddr,
    headers: &HeaderMap,
    query: &HashMap<String, String>,
) -> Result<ControlAuth, Response> {
    authorize_control(
        state,
        peer,
        headers,
        query.get("token").map(String::as_str),
    )
    .map_err(|e| json_error(&e))
}

async fn status_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    match control_auth(&state, peer.0, &headers, &query) {
        Err(resp) => resp,
        Ok(auth) => {
            let report: StatusReport = state.build_status(auth == ControlAuth::Loopback);
            (StatusCode::OK, Json(report)).into_response()
        }
    }
}

#[derive(Debug, Deserialize, Default)]
struct DeviceSelector {
    device: Option<String>,
}

fn selector_from(
    body: &axum::body::Bytes,
    query: &HashMap<String, String>,
) -> Result<Option<String>, Response> {
    let req: DeviceSelector = if body.is_empty() {
        DeviceSelector::default()
    } else {
        serde_json::from_slice(body).map_err(|e| {
            json_bad_request(
                "bad_request",
                format!("expected optional JSON {{\"device\":\"dev-1\"}}: {e}"),
            )
        })?
    };
    Ok(req.device.or_else(|| query.get("device").cloned()))
}

fn latest_frame(
    state: &RelayState,
    device: Option<&str>,
) -> Result<StoredFrame, RelayError> {
    if let Some(id) = device {
        let reg = state.registry_lock()?;
        if !reg.contains(id) {
            return Err(RelayError::UnknownDevice(id.to_string()));
        }
    }
    let ring = state.ring_lock()?;
    let found = match device {
        Some(id) => ring.latest_for_device(id),
        None => ring.latest(),
    };
    found.cloned().ok_or_else(|| {
        RelayError::NoFrame(match device {
            Some(id) => format!("device {id} has not delivered a frame yet"),
            None => "no frame has been received yet".to_string(),
        })
    })
}

fn raw_frame_response(frame: &StoredFrame) -> Response {
    let mut resp = Response::new(Body::from(frame.payload.to_vec()));
    let h = resp.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static(frame.format.content_type()),
    );
    h.insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, header::HeaderValue::from_static("nosniff"));
    if let Ok(v) = header::HeaderValue::from_str(&frame.device_id) {
        h.insert("x-scarpa-device", v);
    }
    if let Ok(v) = header::HeaderValue::from_str(&frame.format.name()) {
        h.insert("x-scarpa-format", v);
    }
    h.insert("x-scarpa-seq", header::HeaderValue::from(frame.seq));
    h.insert(
        "x-scarpa-ingest-seq",
        header::HeaderValue::from(frame.ingest_seq),
    );
    h.insert("x-scarpa-width", header::HeaderValue::from(frame.width));
    h.insert("x-scarpa-height", header::HeaderValue::from(frame.height));
    resp
}

async fn snapshot_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: axum::body::Bytes,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    let device = match selector_from(&body, &query) {
        Ok(d) => d,
        Err(resp) => return resp,
    };
    let frame = match latest_frame(&state, device.as_deref()) {
        Ok(f) => f,
        Err(e) => return json_error(&e),
    };
    let raw = query
        .get("raw")
        .is_some_and(|v| v == "1" || v == "true")
        || headers
            .get(header::ACCEPT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|a| a.starts_with("image/"));
    if raw {
        return raw_frame_response(&frame);
    }
    let sha = sha256_hex(&frame.payload);
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "schema": "scarpa.relay.snapshot/1",
            "snapshot": {
                "ingest_seq": frame.ingest_seq,
                "device_id": frame.device_id,
                "seq": frame.seq,
                "timestamp_us": frame.timestamp_us,
                "received_at_ms": frame.received_at_ms,
                "width": frame.width,
                "height": frame.height,
                "format": frame.format.name(),
                "content_type": frame.format.content_type(),
                "payload_len": frame.payload.len(),
                "sha256": sha,
                "saved_path": frame.saved_path,
            },
            "path": frame.saved_path,
        })),
    )
        .into_response()
}

async fn frame_latest_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    let found = {
        match state.ring_lock() {
            Ok(ring) => ring.latest_with_format(FrameFormat::Jpeg).cloned(),
            Err(e) => return json_error(&e),
        }
    };
    match found {
        Some(frame) => raw_frame_response(&frame),
        None => json_error(&RelayError::NoFrame(
            "no JPEG frame has been received yet".to_string(),
        )),
    }
}

async fn revoke_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: axum::body::Bytes,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    #[derive(Deserialize, Default)]
    struct RevokeSelector {
        device_id: Option<String>,
        device: Option<String>,
    }
    let req: RevokeSelector = if body.is_empty() {
        RevokeSelector::default()
    } else {
        match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => {
                return json_bad_request(
                    "bad_request",
                    format!("expected optional JSON {{\"device_id\":\"dev-1\"}}: {e}"),
                )
            }
        }
    };
    let device = req
        .device_id
        .or(req.device)
        .or_else(|| query.get("device_id").cloned())
        .or_else(|| query.get("device").cloned());
    match device {
        Some(id) => match state.revoke_device(&id) {
            Ok(signalled) => (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "revoked": "device",
                    "device_id": id,
                    "disconnected": if signalled { 1 } else { 0 },
                })),
            )
                .into_response(),
            Err(e) => json_error(&e),
        },
        None => match state.revoke_token() {
            Ok(ids) => (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "revoked": "token",
                    "disconnected": ids.len(),
                    "devices": ids,
                })),
            )
                .into_response(),
            Err(e) => json_error(&e),
        },
    }
}

async fn rotate_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    _body: axum::body::Bytes,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    match state.rotate_token() {
        Ok(token) => {
            let status = state.build_status(true);
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "token": token,
                    "expires_in_ms": status.pairing.expires_in_ms,
                    "code_locked": status.pairing.code_locked,
                })),
            )
                .into_response()
        }
        Err(e) => json_error(&e),
    }
}

// ---------------------------------------------------------------------------
// scarpa.phone/1 interface control API
// ---------------------------------------------------------------------------

async fn publish_state_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: axum::body::Bytes,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    if body.len() > MAX_STATE_BODY_BYTES {
        return json_error(&RelayError::StateTooLarge {
            len: body.len(),
            cap: MAX_STATE_BODY_BYTES,
        });
    }
    let parsed: InterfaceState = match serde_json::from_slice(&body) {
        Ok(s) => s,
        Err(e) => {
            return json_error(&RelayError::InvalidState(format!(
                "cannot parse JSON: {e}"
            )))
        }
    };
    match state.publish_interface_state(parsed, now_unix_ms()) {
        Ok(out) => (
            StatusCode::OK,
            Json(json!({
                "ok": true,
                "seq": out.seq,
                "duplicate": out.duplicate,
                "broadcast": out.broadcast,
                "proposal_updates": out.proposal_updates,
                "last_state_seq": out.seq,
            })),
        )
            .into_response(),
        Err(RelayError::StaleState { got, last }) => (
            StatusCode::CONFLICT,
            Json(json!({
                "ok": false,
                "error": "stale_seq",
                "code": "stale_seq",
                "message": format!("stale state seq {got} (last accepted seq is {last}; seq must increase)"),
                "got_seq": got,
                "last_state_seq": last,
            })),
        )
            .into_response(),
        Err(e) => json_error(&e),
    }
}

async fn interface_events_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    let after = match query.get("after") {
        None => 0u64,
        Some(v) => match v.parse::<u64>() {
            Ok(n) => n,
            Err(_) => {
                return json_bad_request(
                    "bad_request",
                    format!("after must be a non-negative integer, got {v:?}"),
                )
            }
        },
    };
    let limit = match query.get("limit") {
        None => MAX_INTERFACE_EVENTS,
        Some(v) => match v.parse::<usize>() {
            Ok(n) if (1..=MAX_INTERFACE_EVENTS).contains(&n) => n,
            _ => {
                return json_bad_request(
                    "bad_request",
                    format!("limit must be 1..={MAX_INTERFACE_EVENTS}, got {v:?}"),
                )
            }
        },
    };
    let events = state.interface_events_after(after, limit);
    (StatusCode::OK, Json(events)).into_response()
}

/// `GET /api/interface/audio?after=<id>&limit=<n>` — non-consuming phone push-to-talk
/// utterance queue (`scarpa.phone.audio/1`). Same control auth as the other interface
/// routes; the desktop advances `after` to `next_after`.
async fn interface_audio_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    let after = match query.get("after") {
        None => 0u64,
        Some(v) => match v.parse::<u64>() {
            Ok(n) => n,
            Err(_) => {
                return json_bad_request(
                    "bad_request",
                    format!("after must be a non-negative integer, got {v:?}"),
                )
            }
        },
    };
    let limit = match query.get("limit") {
        None => MAX_AUDIO_QUERY_LIMIT,
        Some(v) => match v.parse::<usize>() {
            Ok(n) if (1..=MAX_AUDIO_QUERY_LIMIT).contains(&n) => n,
            _ => {
                return json_bad_request(
                    "bad_request",
                    format!("limit must be 1..={MAX_AUDIO_QUERY_LIMIT}, got {v:?}"),
                )
            }
        },
    };
    let response = state.interface_audio_after(after, limit);
    (StatusCode::OK, Json(response)).into_response()
}

/// `GET /api/interface/audio/latest` — non-consuming latest finalized utterance in
/// the same `scarpa.phone.audio/1` envelope (at most one utterance).
async fn interface_audio_latest_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    (StatusCode::OK, Json(state.interface_audio_latest())).into_response()
}

async fn interface_status_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    (StatusCode::OK, Json(state.interface_status())).into_response()
}

async fn say_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
    body: axum::body::Bytes,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    let content_type = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok());
    let chunks = match parse_say_request(content_type, &query, &body) {
        Ok(c) => c,
        Err(e) => return json_error(&e),
    };
    match state.interface_say(chunks, now_unix_us()) {
        Ok(out) => {
            if out.dropped > 0 {
                state.emit(
                    "tts_dropped",
                    format!(
                        "TTS: {} chunk(s) dropped for backpressure on {} phone(s)",
                        out.dropped, out.phones
                    ),
                );
            }
            (
                StatusCode::OK,
                Json(json!({
                    "ok": true,
                    "chunks": out.chunks,
                    "seqs": out.seqs,
                    "epoch": out.epoch,
                    "phones": out.phones,
                    "queued": out.queued,
                    "dropped": out.dropped,
                    "speaking": out.speaking,
                })),
            )
                .into_response()
        }
        Err(e) => json_error(&e),
    }
}

async fn say_stop_handler(
    State(state): State<RelayState>,
    ConnectInfo(peer): ConnectInfo<PeerAddr>,
    headers: HeaderMap,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    if let Err(resp) = control_auth(&state, peer.0, &headers, &query) {
        return resp;
    }
    let delivered = state.interface_tts_stop("stopped");
    state.emit(
        "tts_stopped",
        format!("TTS stopped by desktop ({delivered} phone(s) notified)"),
    );
    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "stopped": true,
            "phones": delivered,
            "speaking": false,
        })),
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// WebSocket device connection
// ---------------------------------------------------------------------------

fn negotiate_control(state: &RelayState) -> ServerControl {
    let c = state.config();
    ServerControl::Negotiate {
        protocol: PROTOCOL_VERSION,
        fps: c.fps,
        fps_cap: c.fps_cap,
        max_width: c.max_width,
        max_side: MAX_FRAME_SIDE,
        max_frame_bytes: MAX_FRAME_BYTES as u64,
        max_audio_bytes: MAX_AUDIO_BYTES as u64,
        max_devices: c.max_devices,
        ring_frames: c.ring_frames,
    }
}

fn device_status_control(state: &RelayState, device_id: &str) -> Option<ServerControl> {
    let now = Instant::now();
    let now_ms = now_unix_ms();
    let reg = state.registry_lock().ok()?;
    let rec: &DeviceRecord = reg.get(device_id)?;
    let d = rec.status_at(now, now_ms);
    let sensing = reg.devices().iter().any(|d| d.streaming_at(now));
    Some(ServerControl::Status {
        paired: true,
        device_id: d.id,
        role: d.role,
        receiving: d.streaming,
        streaming: d.streaming,
        sensing,
        fps: d.fps,
        frames_received: d.frames_received,
        frames_accepted: d.frames_accepted,
        dropped_frames: d.dropped_frames,
        frames_rejected: d.frames_rejected,
        bytes_received: d.bytes_received,
        width: d.width,
        height: d.height,
        format: d.format,
        last_frame_ms: d.last_frame_ms,
        audio_chunks: d.audio_chunks,
        audio_bytes: d.audio_bytes,
        ring_frames: state.ring_lock().map(|r| r.len()).unwrap_or(0),
    })
}

async fn send_control(socket: &mut WebSocket, msg: &ServerControl) {
    if let Ok(text) = serde_json::to_string(msg) {
        let _ = socket.send(Message::Text(text.into())).await;
    }
}

async fn send_ack(
    socket: &mut WebSocket,
    kind: &str,
    seq: u32,
    accepted: bool,
    reason: Option<&str>,
    ingest_seq: Option<u64>,
    saved: Option<bool>,
) {
    send_control(
        socket,
        &ServerControl::Ack {
            kind: kind.to_string(),
            seq,
            accepted,
            reason: reason.map(str::to_string),
            ingest_seq,
            saved,
        },
    )
    .await;
}

async fn run_device(
    state: RelayState,
    mut socket: WebSocket,
    name: String,
    role: Role,
    peer: SocketAddr,
) {
    let now = Instant::now();
    let now_ms = now_unix_ms();
    let register_result: Result<String, RelayError> = match state.registry_lock() {
        Ok(mut reg) => reg.register(&name, role, &peer.to_string(), now_ms, now),
        Err(e) => Err(e),
    };
    let device_id = match register_result {
        Ok(id) => id,
        Err(e) => {
            send_control(&mut socket, &ServerControl::error(&e)).await;
            let _ = socket
                .send(Message::Close(Some(CloseFrame {
                    code: 1008,
                    reason: e.code().into(),
                })))
                .await;
            return;
        }
    };
    let (cancel_tx, mut cancel_rx) = watch::channel(StopReason::None);
    if let Ok(mut map) = state.cancel_lock() {
        map.insert(device_id.clone(), cancel_tx);
    }
    state.emit(
        "device_connected",
        format!(
            "device {device_id} name=\"{name}\" role={} connected from {peer}; {} connected, {} sensing",
            role.as_str(),
            state.connected_count(),
            state.sensing_count()
        ),
    );
    send_control(&mut socket, &negotiate_control(&state)).await;
    if let Some(st) = device_status_control(&state, &device_id) {
        send_control(&mut socket, &st).await;
    }

    let mut first_frame = true;
    let mut first_audio = true;
    let mut last_status_sent = Instant::now();
    let mut drop_logged = false;

    loop {
        tokio::select! {
            biased;
            changed = cancel_rx.changed() => {
                if changed.is_err() {
                    break;
                }
                let reason = *cancel_rx.borrow();
                if reason != StopReason::None {
                    send_control(
                        &mut socket,
                        &ServerControl::error_msg(reason.code(), reason.message()),
                    )
                    .await;
                    let _ = socket
                        .send(Message::Close(Some(CloseFrame {
                            code: 1008,
                            reason: reason.code().into(),
                        })))
                        .await;
                    break;
                }
            }
            msg = socket.recv() => {
                match msg {
                    None => break,
                    Some(Err(_)) => break,
                    Some(Ok(Message::Binary(bytes))) => {
                        handle_binary(
                            &state,
                            &device_id,
                            role,
                            &mut socket,
                            &bytes,
                            &mut first_frame,
                            &mut first_audio,
                            &mut last_status_sent,
                            &mut drop_logged,
                        )
                        .await;
                    }
                    Some(Ok(Message::Text(text))) => {
                        if handle_text(&state, &device_id, &mut socket, text.as_str()).await {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) => break,
                    Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => {}
                }
            }
        }
    }

    if let Ok(mut map) = state.cancel_lock() {
        map.remove(&device_id);
    }
    let summary = {
        match state.registry_lock() {
            Ok(mut reg) => {
                let rec = reg.disconnect(&device_id, now_unix_ms());
                rec.map(|d| {
                    (
                        d.frames_accepted,
                        d.dropped_frames,
                        d.audio_chunks,
                    )
                })
            }
            Err(_) => None,
        }
    };
    let (acc, dropped, audio) = summary.unwrap_or((0, 0, 0));
    state.emit(
        "device_disconnected",
        format!(
            "device {device_id} name=\"{name}\" role={} disconnected (frames accepted {acc}, dropped {dropped}, audio chunks {audio}); {} connected, {} sensing",
            role.as_str(),
            state.connected_count(),
            state.sensing_count()
        ),
    );
    if state.config().once {
        // `--once`: exit after the first device disconnects (test hook).
        state.request_shutdown();
    }
}

/// Interface device connection (`role=interface`, `/ws/phone` or `/ws?role=interface`).
/// Runs the existing device audio ingest (`SCA1`) plus the `scarpa.phone/1` bridge:
/// state snapshots via a coalescing watch, bounded control/TTS channel, intents queue.
async fn run_interface_device(
    state: RelayState,
    mut socket: WebSocket,
    name: String,
    peer: SocketAddr,
) {
    let now = Instant::now();
    let now_ms = now_unix_ms();
    let register_result: Result<String, RelayError> = match state.registry_lock() {
        Ok(mut reg) => reg.register(&name, Role::Interface, &peer.to_string(), now_ms, now),
        Err(e) => Err(e),
    };
    let device_id = match register_result {
        Ok(id) => id,
        Err(e) => {
            send_control(&mut socket, &ServerControl::error(&e)).await;
            let _ = socket
                .send(Message::Close(Some(CloseFrame {
                    code: 1008,
                    reason: e.code().into(),
                })))
                .await;
            return;
        }
    };
    let (cancel_tx, mut cancel_rx) = watch::channel(StopReason::None);
    if let Ok(mut map) = state.cancel_lock() {
        map.insert(device_id.clone(), cancel_tx);
    }
    let (mut out_rx, out_queued_bytes) = state.interface_out_register(&device_id);
    let mut state_rx = state.subscribe_interface_state();
    let mut stop_rx = state.subscribe_tts_stop();
    let initial_state = state_rx.borrow_and_update().clone();
    let initial_stop = stop_rx.borrow_and_update().clone();
    let mut stopped_epoch: u64 = initial_stop.map(|s| s.epoch).unwrap_or(0);
    let mut announced_epoch: u64 = 0;
    state.emit(
        "device_connected",
        format!(
            "device {device_id} name=\"{name}\" role=interface connected from {peer}; {} connected, {} phone(s)",
            state.connected_count(),
            state.interface_phone_count()
        ),
    );
    send_control(&mut socket, &negotiate_control(&state)).await;
    if let Some(st) = device_status_control(&state, &device_id) {
        send_control(&mut socket, &st).await;
    }
    if let Some(b) = initial_state {
        let _ = socket
            .send(Message::Text((*b.text).clone().into()))
            .await;
    }

    let mut first_frame = false;
    let mut first_audio = true;
    let mut last_status_sent = Instant::now();
    let mut drop_logged = false;

    loop {
        // `biased` gives the reliable control watches priority over TTS audio: a full
        // audio queue can never delay or drop state snapshots, proposal_update,
        // tts_stop or tts_begin. `changed()` marks the value seen, so each branch reads
        // and handles the new value directly.
        tokio::select! {
            biased;
            changed = cancel_rx.changed() => {
                if changed.is_err() {
                    break;
                }
                let reason = *cancel_rx.borrow();
                if reason != StopReason::None {
                    send_control(
                        &mut socket,
                        &ServerControl::error_msg(reason.code(), reason.message()),
                    )
                    .await;
                    let _ = socket
                        .send(Message::Close(Some(CloseFrame {
                            code: 1008,
                            reason: reason.code().into(),
                        })))
                        .await;
                    break;
                }
            }
            changed = stop_rx.changed() => {
                if changed.is_err() {
                    break;
                }
                let signal = stop_rx.borrow_and_update().clone();
                if let Some(signal) = signal {
                    if signal.epoch >= stopped_epoch {
                        stopped_epoch = signal.epoch;
                        announced_epoch = 0;
                        let msg = json!({
                            "type": "tts_stop",
                            "reason": signal.reason,
                            "epoch": signal.epoch,
                        });
                        if socket
                            .send(Message::Text(msg.to_string().into()))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            }
            changed = state_rx.changed() => {
                if changed.is_err() {
                    break;
                }
                let broadcast = state_rx.borrow_and_update().clone();
                if let Some(b) = broadcast {
                    if socket
                        .send(Message::Text((*b.text).clone().into()))
                        .await
                        .is_err()
                    {
                        break;
                    }
                    for (id, new_state) in &b.updates {
                        let msg = json!({
                            "type": "proposal_update",
                            "id": id,
                            "state": new_state.as_str(),
                            "seq": b.seq,
                        });
                        if socket
                            .send(Message::Text(msg.to_string().into()))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            }
            out = out_rx.recv() => {
                match out {
                    Some(InterfaceOut::Tts { epoch, bytes }) => {
                        let len = bytes.len();
                        state.interface_tts_release_queued(&out_queued_bytes, len);
                        // Frames of a stopped epoch are discarded without touching the wire.
                        if epoch <= stopped_epoch {
                            continue;
                        }
                        if epoch != announced_epoch {
                            let begin = json!({"type": "tts_begin", "epoch": epoch});
                            if socket
                                .send(Message::Text(begin.to_string().into()))
                                .await
                                .is_err()
                            {
                                break;
                            }
                            announced_epoch = epoch;
                        }
                        if socket
                            .send(Message::Binary((*bytes).to_vec().into()))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                    None => break,
                }
            }
            msg = socket.recv() => {
                match msg {
                    None => break,
                    Some(Err(_)) => break,
                    Some(Ok(Message::Binary(bytes))) => {
                        // Interface role: SCA1 microphone audio is accepted (voice_start/stop
                        // govern it on the phone); camera frames are refused role_not_allowed.
                        handle_binary(
                            &state,
                            &device_id,
                            Role::Interface,
                            &mut socket,
                            &bytes,
                            &mut first_frame,
                            &mut first_audio,
                            &mut last_status_sent,
                            &mut drop_logged,
                        )
                        .await;
                    }
                    Some(Ok(Message::Text(text))) => {
                        match parse_interface_message(text.as_str()) {
                            Err(e) => {
                                state.emit(
                                    "control_error",
                                    format!("device {device_id}: {} ({e})", e.code()),
                                );
                                send_control(&mut socket, &ServerControl::error(&e)).await;
                            }
                            Ok(InterfaceInbound::Control(_)) => {
                                if handle_text(&state, &device_id, &mut socket, text.as_str()).await {
                                    break;
                                }
                            }
                            Ok(InterfaceInbound::Intent(intent)) => {
                                handle_interface_intent(&state, &device_id, &name, &intent, &mut socket)
                                    .await;
                            }
                        }
                    }
                    Some(Ok(Message::Close(_))) => break,
                    Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => {}
                }
            }
        }
    }

    state.interface_out_unregister(&device_id);
    if state.interface_audio_discard_partial(&device_id) {
        state.emit(
            "audio_partial_dropped",
            format!("device {device_id} name=\"{name}\" disconnected with an open push-to-talk utterance; partial discarded"),
        );
    }
    if let Ok(mut map) = state.cancel_lock() {
        map.remove(&device_id);
    }
    let summary = match state.registry_lock() {
        Ok(mut reg) => reg.disconnect(&device_id, now_unix_ms()).map(|d| {
            (
                d.audio_chunks,
                d.audio_bytes,
                d.dropped_frames,
                d.frames_rejected,
            )
        }),
        Err(_) => None,
    };
    let (audio_chunks, audio_bytes, dropped, rejected) = summary.unwrap_or((0, 0, 0, 0));
    state.emit(
        "device_disconnected",
        format!(
            "device {device_id} name=\"{name}\" role=interface disconnected (audio chunks {audio_chunks}, audio bytes {audio_bytes}, frames rejected {rejected}, dropped {dropped}); {} connected, {} phone(s)",
            state.connected_count(),
            state.interface_phone_count()
        ),
    );
    if state.config().once {
        state.request_shutdown();
    }
}

fn intent_proposal_id(intent: &PhoneIntent) -> Option<&str> {
    match intent {
        PhoneIntent::ProposalAccept { id }
        | PhoneIntent::ProposalReject { id }
        | PhoneIntent::ProposalEdit { id, .. } => Some(id.as_str()),
        _ => None,
    }
}

async fn handle_interface_intent(
    state: &RelayState,
    device_id: &str,
    device_name: &str,
    intent: &PhoneIntent,
    socket: &mut WebSocket,
) {
    let now_ms = now_unix_ms();
    if matches!(intent, PhoneIntent::Ping) {
        let status = state.interface_status();
        let pong = json!({
            "type": "pong",
            "at_ms": now_ms,
            "last_state_seq": status.last_state_seq,
            "last_intent_seq": status.last_intent_seq,
        });
        let _ = socket
            .send(Message::Text(pong.to_string().into()))
            .await;
        return;
    }
    if matches!(intent, PhoneIntent::Interrupt) {
        // Interrupt clears playback on every interface phone before the intent is queued.
        state.interface_tts_stop("interrupt");
    } else if matches!(intent, PhoneIntent::CancelRun) {
        // Cancelling the run also stops any reply speech on every phone.
        state.interface_tts_stop("cancel_run");
    }
    // voice_stop finalizes the open utterance before the intent is queued so the audio
    // queue already holds it when the desktop observes the intent.
    if matches!(intent, PhoneIntent::VoiceStop) {
        state.interface_audio_voice_stop(device_id);
    }
    let ack = match state.submit_interface_intent(device_id, device_name, intent, now_ms) {
        Ok(IntentAck::Queued { seq, kind }) => {
            if matches!(intent, PhoneIntent::VoiceStart) {
                state.interface_audio_voice_start(device_id, device_name, seq);
            }
            let mut v = json!({
                "type": "ack",
                "ok": true,
                "kind": kind,
                "seq": seq,
            });
            if let Some(id) = intent_proposal_id(intent) {
                v["id"] = json!(id);
            }
            v
        }
        Ok(IntentAck::AlreadyDecided { kind, id }) => json!({
            "type": "ack",
            "ok": false,
            "kind": kind,
            "id": id,
            "reason": "already_decided",
        }),
        Err(e) => {
            state.emit(
                "intent_rejected",
                format!("device {device_id}: {} ({e})", e.code()),
            );
            send_control(socket, &ServerControl::error(&e)).await;
            return;
        }
    };
    let _ = socket
        .send(Message::Text(ack.to_string().into()))
        .await;
}

async fn handle_text(
    state: &RelayState,
    device_id: &str,
    socket: &mut WebSocket,
    text: &str,
) -> bool {
    match parse_client_control(text) {
        Err(e) => {
            state.emit("control_error", format!("device {device_id}: {e}"));
            send_control(socket, &ServerControl::error(&e)).await;
            false
        }
        Ok(ClientControl::Hello { .. }) => {
            send_control(socket, &negotiate_control(state)).await;
            if let Some(st) = device_status_control(state, device_id) {
                send_control(socket, &st).await;
            }
            false
        }
        Ok(ClientControl::Status) => {
            if let Some(st) = device_status_control(state, device_id) {
                send_control(socket, &st).await;
            }
            false
        }
        Ok(ClientControl::Ack { .. }) | Ok(ClientControl::Error { .. }) => false,
        Ok(ClientControl::Stop) => {
            let _ = socket
                .send(Message::Close(Some(CloseFrame {
                    code: 1000,
                    reason: "stop".into(),
                })))
                .await;
            true
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_binary(
    state: &RelayState,
    device_id: &str,
    role: Role,
    socket: &mut WebSocket,
    bytes: &[u8],
    first_frame: &mut bool,
    first_audio: &mut bool,
    last_status_sent: &mut Instant,
    drop_logged: &mut bool,
) {
    let now = Instant::now();
    let now_ms = now_unix_ms();
    let incoming = match decode_binary(bytes) {
        Ok(i) => i,
        Err(e) => {
            // Unknown magic or malformed header: count as a rejected frame (or audio
            // chunk for `SCA1` messages) and reply typed; the connection stays open so
            // a single bad message is not fatal.
            let is_audio = bytes.len() >= 4 && &bytes[0..4] == b"SCA1";
            if is_audio {
                if let Ok(mut reg) = state.registry_lock() {
                    reg.record_audio_rejected(device_id);
                }
                if let Ok(mut stats) = state.stats_lock() {
                    stats.audio_rejected += 1;
                }
                state.emit(
                    "audio_rejected",
                    format!("device {device_id}: {} ({})", e.code(), e),
                );
                if role == Role::Interface && state.interface_audio_discard_partial(device_id) {
                    state.emit(
                        "audio_partial_dropped",
                        format!("device {device_id}: audio error discarded the open push-to-talk utterance"),
                    );
                }
            } else {
                if let Ok(mut reg) = state.registry_lock() {
                    reg.record_frame_rejected(device_id);
                }
                if let Ok(mut stats) = state.stats_lock() {
                    stats.frames_rejected += 1;
                }
                state.emit(
                    "frame_rejected",
                    format!("device {device_id}: {} ({})", e.code(), e),
                );
            }
            send_control(socket, &ServerControl::error(&e)).await;
            return;
        }
    };

    match incoming {
        IncomingBinary::Frame(frame) => {
            let h = frame.header;
            if !role.allows_frames() {
                let e = RelayError::RoleNotAllowed {
                    role: role.as_str().to_string(),
                    kind: "camera frames",
                };
                reject_frame(state, device_id, socket, &e).await;
                return;
            }
            {
                if let Ok(mut reg) = state.registry_lock() {
                    reg.count_frame_received(device_id);
                }
                if let Ok(mut stats) = state.stats_lock() {
                    stats.frames_decoded += 1;
                }
            }
            let max_width = state.config().max_width;
            let side = h.width.max(h.height);
            if side as u32 > max_width {
                let e = RelayError::DimensionTooLarge {
                    width: h.width,
                    height: h.height,
                    cap: max_width.min(MAX_FRAME_SIDE as u32) as u16,
                };
                reject_frame(state, device_id, socket, &e).await;
                return;
            }
            let allowed = match state.registry_lock() {
                Ok(reg) => reg.frame_allowed_by_fps(device_id, now, state.fps_min_interval()),
                Err(_) => false,
            };
            if !allowed {
                let dropped_total = {
                    if let Ok(mut reg) = state.registry_lock() {
                        reg.record_frame_dropped(device_id);
                        reg.get(device_id).map(|d| d.dropped_frames).unwrap_or(0)
                    } else {
                        0
                    }
                };
                if let Ok(mut stats) = state.stats_lock() {
                    stats.frames_dropped += 1;
                }
                if !*drop_logged {
                    *drop_logged = true;
                    state.emit(
                        "frame_dropped",
                        format!(
                            "device {device_id}: frame #{} dropped (fps cap {}); further drops counted silently",
                            h.seq, state.config().fps_cap
                        ),
                    );
                }
                let _ = dropped_total;
                send_ack(socket, "frame", h.seq, false, Some("fps_cap"), None, None).await;
                return;
            }

            let ingest_seq = state.next_ingest_seq();
            let had_out = state.out_dir().is_some();
            let mut saved_path: Option<String> = None;
            if let Some(out) = state.out_dir() {
                // Atomic persistence: temp sibling + fsync + atomic replace. A failed
                // persist rejects the frame (no ring push, no accepted:true ack) and
                // leaves no partial frame-* file behind.
                match out
                    .write_snapshot_atomic(ingest_seq, h.format, frame.payload)
                    .await
                {
                    Ok(path) => {
                        saved_path = Some(path.display().to_string());
                        if let Ok(mut stats) = state.stats_lock() {
                            stats.snapshots_saved += 1;
                        }
                    }
                    Err(err) => {
                        {
                            if let Ok(mut stats) = state.stats_lock() {
                                stats.snapshot_write_errors += 1;
                                stats.frames_rejected += 1;
                            }
                            if let Ok(mut reg) = state.registry_lock() {
                                reg.record_frame_rejected(device_id);
                            }
                        }
                        state.emit(
                            "snapshot_write_failed",
                            format!("device {device_id}: {err}"),
                        );
                        send_control(
                            socket,
                            &ServerControl::error_msg(
                                "snapshot_write_failed",
                                format!("cannot persist snapshot atomically: {err}"),
                            ),
                        )
                        .await;
                        send_ack(
                            socket,
                            "frame",
                            h.seq,
                            false,
                            Some("snapshot_write_failed"),
                            None,
                            Some(false),
                        )
                        .await;
                        return;
                    }
                }
            }
            let stored = StoredFrame {
                ingest_seq,
                device_id: device_id.to_string(),
                seq: h.seq,
                timestamp_us: h.timestamp_us,
                received_at_ms: now_ms,
                width: h.width,
                height: h.height,
                format: h.format,
                saved_path: saved_path.clone(),
                payload: Arc::from(frame.payload),
            };
            let outcome = state.store_frame(stored);
            if let Ok(mut reg) = state.registry_lock() {
                reg.record_frame_accepted(
                    device_id,
                    h.width,
                    h.height,
                    h.format,
                    frame.payload.len(),
                    now_ms,
                    now,
                );
            }
            send_ack(
                socket,
                "frame",
                h.seq,
                true,
                None,
                Some(ingest_seq),
                if had_out { Some(true) } else { None },
            )
            .await;
            // Old frames leaving the ring are backpressure, not device drops; the
            // eviction count is visible in /api/status (frames.ring_evicted) without a
            // per-frame log line.
            let _ = outcome.evicted;
            if !outcome.stored {
                state.emit(
                    "ring_refused",
                    format!("frame ingest #{ingest_seq} exceeded the ring byte cap and was not retained in memory"),
                );
            }
            if *first_frame {
                *first_frame = false;
                state.emit(
                    "sensing_on",
                    format!(
                        "sensing ON: device {device_id} role={} first frame {}x{} {} ({} bytes{}, ingest #{ingest_seq})",
                        role.as_str(),
                        h.width,
                        h.height,
                        h.format.name(),
                        frame.payload.len(),
                        saved_path
                            .as_ref()
                            .map(|p| format!(", saved {p}"))
                            .unwrap_or_default()
                    ),
                );
            }
            if now.saturating_duration_since(*last_status_sent) >= Duration::from_secs(1) {
                *last_status_sent = now;
                if let Some(st) = device_status_control(state, device_id) {
                    if let ServerControl::Status {
                        fps,
                        frames_accepted,
                        dropped_frames,
                        ..
                    } = &st
                    {
                        state.emit(
                            "frames",
                            format!(
                                "device {device_id}: frames accepted {frames_accepted}, fps {fps:.1}, dropped {dropped_frames}, last {}x{} {}",
                                h.width,
                                h.height,
                                h.format.name()
                            ),
                        );
                    }
                    send_control(socket, &st).await;
                }
            }
        }
        IncomingBinary::Audio(audio) => {
            let a = audio.header;
            if !role.allows_audio() {
                let e = RelayError::RoleNotAllowed {
                    role: role.as_str().to_string(),
                    kind: "audio",
                };
                reject_audio(state, device_id, socket, &e).await;
                return;
            }
            {
                if let Ok(mut reg) = state.registry_lock() {
                    reg.record_audio_accepted(device_id, a.codec, audio.payload.len(), now_ms, now);
                }
                if let Ok(mut stats) = state.stats_lock() {
                    stats.audio_chunks += 1;
                    stats.audio_bytes += audio.payload.len() as u64;
                }
            }
            // Phone push-to-talk utterances are fed only from `role=interface` sockets;
            // other roles (camera/mic) keep their existing audio ingest and never enter
            // the utterance queue.
            if role == Role::Interface {
                state.interface_audio_chunk(device_id, a.codec, audio.payload);
            }
            send_ack(socket, "audio", a.seq, true, None, None, None).await;
            if *first_audio {
                *first_audio = false;
                state.emit(
                    "audio_on",
                    format!(
                        "sensing ON: device {device_id} role={} first audio chunk codec={} ({} bytes, seq #{})",
                        role.as_str(),
                        a.codec.name(),
                        audio.payload.len(),
                        a.seq
                    ),
                );
            }
        }
    }
}

async fn reject_frame(
    state: &RelayState,
    device_id: &str,
    socket: &mut WebSocket,
    err: &RelayError,
) {
    {
        if let Ok(mut reg) = state.registry_lock() {
            reg.record_frame_rejected(device_id);
        }
        if let Ok(mut stats) = state.stats_lock() {
            stats.frames_rejected += 1;
        }
    }
    state.emit(
        "frame_rejected",
        format!("device {device_id}: {} ({})", err.code(), err),
    );
    send_control(socket, &ServerControl::error(err)).await;
}

async fn reject_audio(
    state: &RelayState,
    device_id: &str,
    socket: &mut WebSocket,
    err: &RelayError,
) {
    {
        if let Ok(mut reg) = state.registry_lock() {
            reg.record_audio_rejected(device_id);
        }
        if let Ok(mut stats) = state.stats_lock() {
            stats.audio_rejected += 1;
        }
    }
    state.emit(
        "audio_rejected",
        format!("device {device_id}: {} ({})", err.code(), err),
    );
    send_control(socket, &ServerControl::error(err)).await;
}

// ---------------------------------------------------------------------------
// Server lifecycle
// ---------------------------------------------------------------------------

/// TLS listener adapter for `axum::serve`: a background accept task performs each
/// rustls handshake concurrently (5 s timeout, failed handshakes dropped) so a slow or
/// bogus client never stalls the accept loop. Ready TLS streams are handed to axum
/// through a bounded channel; the task exits and closes the listening socket on server
/// shutdown.
struct TlsListener {
    rx: tokio::sync::mpsc::Receiver<(tokio_rustls::server::TlsStream<tokio::net::TcpStream>, SocketAddr)>,
    local: SocketAddr,
}

impl TlsListener {
    fn new(
        tcp: TcpListener,
        acceptor: tokio_rustls::TlsAcceptor,
        local: SocketAddr,
        mut shutdown: watch::Receiver<bool>,
    ) -> Self {
        let (tx, rx) = tokio::sync::mpsc::channel(64);
        tokio::spawn(async move {
            loop {
                let stop = async {
                    loop {
                        if *shutdown.borrow() {
                            break;
                        }
                        if shutdown.changed().await.is_err() {
                            break;
                        }
                    }
                };
                tokio::select! {
                    biased;
                    _ = stop => break,
                    res = tcp.accept() => {
                        match res {
                            Ok((stream, addr)) => {
                                let acceptor = acceptor.clone();
                                let tx = tx.clone();
                                tokio::spawn(async move {
                                    if let Ok(Ok(tls)) = tokio::time::timeout(
                                        Duration::from_secs(5),
                                        acceptor.accept(stream),
                                    )
                                    .await
                                    {
                                        let _ = tx.send((tls, addr)).await;
                                    }
                                });
                            }
                            Err(_) => tokio::time::sleep(Duration::from_millis(20)).await,
                        }
                    }
                }
            }
            // Dropping `tcp` and `tx` closes the listening socket and ends `accept()`.
        });
        Self { rx, local }
    }
}

impl axum::serve::Listener for TlsListener {
    type Io = tokio_rustls::server::TlsStream<tokio::net::TcpStream>;
    type Addr = SocketAddr;

    fn accept(&mut self) -> impl Future<Output = (Self::Io, Self::Addr)> + Send {
        async move {
            match self.rx.recv().await {
                Some(pair) => pair,
                // Channel closed (shutdown): park; axum's graceful-shutdown signal wins.
                None => std::future::pending().await,
            }
        }
    }

    fn local_addr(&self) -> std::io::Result<Self::Addr> {
        Ok(self.local)
    }
}

/// A running relay server (plain or TLS).
pub struct RelayServer {
    state: RelayState,
    addr: SocketAddr,
    task: Option<JoinHandle<Result<(), RelayError>>>,
}

impl RelayServer {
    /// Validate config, create `--out` if requested, generate credentials + ephemeral
    /// certificate, bind, and start serving. `port: 0` binds an OS-assigned port; read it
    /// with [`RelayServer::port`].
    pub async fn start(config: ServerConfig) -> Result<Self, RelayError> {
        config.validate()?;
        let out = match &config.out {
            Some(dir) => Some(OutDir::new(dir)?),
            None => None,
        };
        let auth = match &config.token {
            TokenSpec::Auto => SessionAuth::generate(config.token_ttl)?,
            TokenSpec::Fixed(t) => SessionAuth::with_token(t, config.token_ttl)?,
        };
        let bind = config.bind;
        let lan_ip = detect_lan_ipv4();
        let tls_identity = if config.no_tls {
            None
        } else {
            let sans = cert_sans(bind, lan_ip);
            Some(TlsIdentity::generate(&sans)?)
        };
        let sock_addr = SocketAddr::new(bind, config.port);
        let listener = TcpListener::bind(sock_addr).await.map_err(|e| RelayError::Io {
            context: sock_addr.to_string(),
            reason: format!("cannot bind: {e}"),
        })?;
        let local_addr = listener.local_addr().map_err(|e| RelayError::io(sock_addr.to_string(), &e))?;
        let state = RelayState::new(config.clone(), auth, out)?;
        state.set_bound(BoundInfo {
            bind,
            port: local_addr.port(),
            tls: !config.no_tls,
            lan_ip,
            fingerprint_hex: tls_identity.as_ref().map(|i| i.fingerprint_hex().to_string()),
        });
        state.emit(
            "server_started",
            format!(
                "relay listening on {sock_addr} (port {}, {}); sensing OFF",
                local_addr.port(),
                if config.no_tls { "TLS OFF (dev/localhost only)" } else { "TLS on, ephemeral self-signed certificate" }
            ),
        );
        let app = router(state.clone());
        let shutdown_tls = state.subscribe_shutdown();
        let mut shutdown_rx = state.subscribe_shutdown();
        let shutdown_fut = async move {
            loop {
                if *shutdown_rx.borrow() {
                    break;
                }
                if shutdown_rx.changed().await.is_err() {
                    break;
                }
            }
        };
        let task_state = state.clone();
        let task = tokio::spawn(async move {
            let result: Result<(), RelayError> = if let Some(identity) = tls_identity {
                let server_config = identity.server_config()?;
                let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(server_config));
                let tls_listener = TlsListener::new(listener, acceptor, local_addr, shutdown_tls);
                axum::serve(
                    tls_listener,
                    app.into_make_service_with_connect_info::<PeerAddr>(),
                )
                .with_graceful_shutdown(shutdown_fut)
                .await
                .map_err(|e| RelayError::Io {
                    context: "serve".to_string(),
                    reason: e.to_string(),
                })
            } else {
                axum::serve(
                    listener,
                    app.into_make_service_with_connect_info::<PeerAddr>(),
                )
                .with_graceful_shutdown(shutdown_fut)
                .await
                .map_err(|e| RelayError::Io {
                    context: "serve".to_string(),
                    reason: e.to_string(),
                })
            };
            if result.is_ok() {
                task_state.emit("server_stopped", "relay stopped");
            }
            result
        });
        Ok(Self {
            state,
            addr: local_addr,
            task: Some(task),
        })
    }

    pub fn state(&self) -> &RelayState {
        &self.state
    }

    /// Bound socket address (for `--bind 0.0.0.0 --port 0` this has the real port).
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub fn request_shutdown(&self) {
        self.state.request_shutdown();
    }

    /// Ask the server to stop and wait for graceful shutdown (WS clients receive a
    /// `server_shutdown` error + close frame).
    pub async fn shutdown(self) -> Result<(), RelayError> {
        self.request_shutdown();
        self.wait().await
    }

    /// Wait for the server task to finish (it finishes after shutdown is requested,
    /// e.g. by Ctrl+C, `/api/revoke`, or `--once` device disconnect). No internal
    /// timeout: a CLI `serve` runs for hours, and tests wrap this in their own timeout.
    pub async fn wait(mut self) -> Result<(), RelayError> {
        let Some(task) = self.task.take() else {
            return Ok(());
        };
        match task.await {
            Ok(result) => result,
            Err(join_err) => Err(RelayError::Io {
                context: "serve".to_string(),
                reason: format!("server task failed: {join_err}"),
            }),
        }
    }
}

impl Drop for RelayServer {
    fn drop(&mut self) {
        self.state.request_shutdown();
    }
}
