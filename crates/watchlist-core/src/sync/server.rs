//! Embedded sync HTTP server.

use std::net::{IpAddr, SocketAddr};

use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::config::Peer;
use crate::covers::image::{sha256_hex, thumbnail_from_main};
use crate::model::thumb_path_for;
use crate::vault::Tombstone;
use crate::vault::codec;

use super::{
    ApplyOutcome, Health, Manifest, ManifestEntry, PROTOCOL_VERSION, PairRequest, PairResponse,
    SyncError, SyncHost, apply_remote_entry, apply_remote_tombstone, constant_time_eq,
    new_token,
};

const MAX_BODY_BYTES: usize = 25 * 1024 * 1024;

pub struct ServerHandle {
    pub addr: SocketAddr,
    shutdown: CancellationToken,
    task: JoinHandle<()>,
}

impl ServerHandle {
    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    pub async fn stop(self) {
        self.shutdown.cancel();
        let _ = self.task.await;
    }
}

pub async fn start_server(host: SyncHost) -> Result<ServerHandle, SyncError> {
    start_server_on(host, "0.0.0.0:0").await
}

pub async fn start_server_on(host: SyncHost, bind: &str) -> Result<ServerHandle, SyncError> {
    let listener = TcpListener::bind(bind).await?;
    let addr = listener.local_addr()?;
    let app = Router::new()
        .route("/health", get(health))
        .route("/pair", post(pair))
        .route("/manifest", get(manifest))
        .route("/entry/{id}", get(get_entry).put(put_entry))
        .route("/tombstone/{id}", put(put_tombstone))
        .route("/cover/{hash}", get(get_cover).put(put_cover))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn(lan_only))
        .with_state(host);

    let shutdown = CancellationToken::new();
    let token = shutdown.clone();
    let task = tokio::spawn(async move {
        let server = axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async move { token.cancelled().await });
        if let Err(error) = server.await {
            eprintln!("sync server stopped: {error}");
        }
    });

    Ok(ServerHandle {
        addr,
        shutdown,
        task,
    })
}

async fn health(State(host): State<SyncHost>) -> Response {
    let device = host.device().await;
    Json(Health {
        protocol: PROTOCOL_VERSION,
        device_id: device.id,
        device_name: device.name,
        server_time: Utc::now(),
        pairing_active: host.pairing_active().await,
    })
    .into_response()
}

async fn pair(
    State(host): State<SyncHost>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(request): Json<PairRequest>,
) -> Response {
    if request.device_id.trim().is_empty() || request.device_name.trim().is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "Device information is incomplete.");
    }
    let device = host.device().await;
    if request.device_id == device.id {
        return api_error(StatusCode::BAD_REQUEST, "A device cannot pair with itself.");
    }

    let mut pairing = host.pairing.lock().await;
    let Some(session) = pairing.as_mut() else {
        return api_error(StatusCode::FORBIDDEN, "Pairing is not open on this device.");
    };
    if !session.is_active() {
        *pairing = None;
        return api_error(StatusCode::FORBIDDEN, "The pairing code has expired.");
    }
    if !constant_time_eq(session.code.as_bytes(), request.code.trim().as_bytes()) {
        session.attempts += 1;
        let remaining = 5u32.saturating_sub(session.attempts);
        if remaining == 0 {
            *pairing = None;
        }
        return api_error(
            StatusCode::UNAUTHORIZED,
            &format!("Wrong pairing code. {remaining} attempt(s) left."),
        );
    }
    *pairing = None;
    drop(pairing);

    let token = new_token();
    let peer = Peer {
        id: request.device_id,
        name: request.device_name,
        addr: Some(format!("{}:{}", addr.ip(), request.sync_port)),
        token: token.clone(),
        paired_at: Utc::now(),
        last_sync: None,
    };
    if let Err(error) = host.upsert_peer(peer).await {
        return api_error(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string());
    }

    Json(PairResponse {
        token,
        device,
        server_time: Utc::now(),
    })
    .into_response()
}

async fn manifest(State(host): State<SyncHost>, headers: HeaderMap) -> Response {
    let peer = match authenticate(&host, &headers).await {
        Ok(peer) => peer,
        Err(response) => return response,
    };
    host.update_last_sync(&peer.id, Utc::now()).await;
    let device = host.device().await;
    let vault = host.vault.lock().await;
    // A sync fetches the manifest at both ends; flush this peer's batched
    // index/cover maintenance here rather than per received entry.
    if host.take_maintenance_dirty() {
        let _ = vault.cleanup_covers();
        let _ = vault.rewrite_index();
        let cache = host.hash_cache.lock().await;
        let _ = host.config.save_hash_cache(vault.root(), &cache);
    }
    match Manifest::build(&vault, &device) {
        Ok(manifest) => Json(manifest).into_response(),
        Err(error) => api_error(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

async fn get_entry(
    State(host): State<SyncHost>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(response) = authenticate(&host, &headers).await {
        return response;
    }
    let Ok(id) = id.parse::<Uuid>() else {
        return api_error(StatusCode::BAD_REQUEST, "Invalid entry id.");
    };
    let vault = host.vault.lock().await;
    match vault.read_entry_content(id) {
        Ok(Some(content)) => {
            let hash = sha256_hex(content.as_bytes());
            (
                [
                    (header::CONTENT_TYPE, "text/markdown; charset=utf-8".to_string()),
                    (header::HeaderName::from_static("x-content-hash"), hash),
                ],
                content,
            )
                .into_response()
        }
        Ok(None) => api_error(StatusCode::NOT_FOUND, "Entry not found."),
        Err(error) => api_error(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

#[derive(Deserialize)]
struct BaseQuery {
    base: Option<String>,
}

async fn put_entry(
    State(host): State<SyncHost>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<BaseQuery>,
    body: Bytes,
) -> Response {
    let peer = match authenticate(&host, &headers).await {
        Ok(peer) => peer,
        Err(response) => return response,
    };
    let Ok(id) = id.parse::<Uuid>() else {
        return api_error(StatusCode::BAD_REQUEST, "Invalid entry id.");
    };
    let Ok(content) = String::from_utf8(body.to_vec()) else {
        return api_error(StatusCode::BAD_REQUEST, "Entry is not UTF-8.");
    };
    let parsed = match codec::parse(&content) {
        Ok(parsed) => parsed,
        Err(error) => return api_error(StatusCode::BAD_REQUEST, &error.to_string()),
    };
    if parsed.entry.id != id {
        return api_error(StatusCode::BAD_REQUEST, "Entry id does not match the URL.");
    }
    let remote = ManifestEntry {
        id,
        updated: parsed.entry.updated,
        modified_by: parsed.entry.modified_by.clone(),
        content_hash: sha256_hex(content.as_bytes()),
        cover_hash: parsed
            .entry
            .cover
            .as_deref()
            .and_then(crate::covers::cover_hash_from_path),
    };
    let result = {
        let vault = host.vault.lock().await;
        apply_remote_entry(&vault, &peer.id, &remote, &content, query.base.as_deref())
    };
    match result {
        Ok(outcome) => {
            if outcome.applied {
                host.mark_maintenance_dirty();
                let _ = host.note_entry_cache(id).await;
                host.notify_changed();
            }
            Json(outcome).into_response()
        }
        Err(error) => api_error(StatusCode::CONFLICT, &error.to_string()),
    }
}

async fn put_tombstone(
    State(host): State<SyncHost>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Query(query): Query<BaseQuery>,
    Json(mut tombstone): Json<Tombstone>,
) -> Response {
    let peer = match authenticate(&host, &headers).await {
        Ok(peer) => peer,
        Err(response) => return response,
    };
    let Ok(id) = id.parse::<Uuid>() else {
        return api_error(StatusCode::BAD_REQUEST, "Invalid entry id.");
    };
    if tombstone.id != id {
        return api_error(StatusCode::BAD_REQUEST, "Tombstone id does not match the URL.");
    }
    if tombstone.device_id.trim().is_empty() {
        tombstone.device_id = peer.id.clone();
    }
    let result = {
        let vault = host.vault.lock().await;
        apply_remote_tombstone(&vault, &peer.id, &tombstone, query.base.as_deref())
    };
    match result {
        Ok(outcome) => {
            if outcome.applied {
                host.mark_maintenance_dirty();
                let _ = host.forget_entry_cache(id).await;
                host.notify_changed();
            }
            Json(outcome).into_response()
        }
        Err(error) => api_error(StatusCode::CONFLICT, &error.to_string()),
    }
}

async fn get_cover(
    State(host): State<SyncHost>,
    headers: HeaderMap,
    Path(hash): Path<String>,
) -> Response {
    if let Err(response) = authenticate(&host, &headers).await {
        return response;
    }
    let vault = host.vault.lock().await;
    match vault.read_cover(&hash, false) {
        Ok(bytes) => ([(header::CONTENT_TYPE, "image/jpeg")], bytes).into_response(),
        Err(_) => api_error(StatusCode::NOT_FOUND, "Cover not found."),
    }
}

async fn put_cover(
    State(host): State<SyncHost>,
    headers: HeaderMap,
    Path(hash): Path<String>,
    body: Bytes,
) -> Response {
    if let Err(response) = authenticate(&host, &headers).await {
        return response;
    }
    if sha256_hex(&body) != hash {
        return api_error(StatusCode::BAD_REQUEST, "Cover hash does not match its bytes.");
    }
    let thumb = match thumbnail_from_main(&body) {
        Ok(thumb) => thumb,
        Err(error) => return api_error(StatusCode::BAD_REQUEST, &error.to_string()),
    };
    let vault = host.vault.lock().await;
    match vault.write_cover(&hash, &body, Some(&thumb)) {
        Ok(path) => {
            host.notify_changed();
            Json(json!({
                "path": path,
                "thumbPath": thumb_path_for(&path),
            }))
            .into_response()
        }
        Err(error) => api_error(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()),
    }
}

async fn authenticate(host: &SyncHost, headers: &HeaderMap) -> Result<Peer, Response> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|token| !token.is_empty());
    let Some(token) = token else {
        return Err(api_error(StatusCode::UNAUTHORIZED, "Missing sync token."));
    };
    host.peer_for_token(token)
        .await
        .ok_or_else(|| api_error(StatusCode::UNAUTHORIZED, "Unknown or revoked sync token."))
}

async fn lan_only(
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    if is_lan_ip(addr.ip()) {
        next.run(request).await
    } else {
        api_error(StatusCode::FORBIDDEN, "Sync is only available on the local network.")
    }
}

fn is_lan_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        IpAddr::V6(ip) => {
            ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local()
        }
    }
}

fn api_error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

#[allow(dead_code)]
pub fn outcome_json(outcome: &ApplyOutcome) -> serde_json::Value {
    json!({
        "applied": outcome.applied,
        "conflictCopy": outcome.conflict_copy,
        "reason": outcome.reason,
    })
}

#[cfg(test)]
mod tests {
    use super::is_lan_ip;
    use std::net::IpAddr;

    #[test]
    fn lan_filter_accepts_loopback_private_and_link_local() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.5.4",
            "192.168.1.9",
            "169.254.2.3",
            "::1",
            "fd00::1",
            "fe80::1",
        ] {
            let ip: IpAddr = ip.parse().unwrap();
            assert!(is_lan_ip(ip), "{ip} should be treated as LAN");
        }
    }

    #[test]
    fn lan_filter_rejects_public_addresses() {
        for ip in ["8.8.8.8", "1.1.1.1", "203.0.113.10", "2001:4860:4860::8888"] {
            let ip: IpAddr = ip.parse().unwrap();
            assert!(!is_lan_ip(ip), "{ip} should be rejected");
        }
    }
}
