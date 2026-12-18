use avatarana_database::Database;
use avatarana_domain::{
    AddDownloadRequest, ApiScope, ApiTokenRecord, CreateApiTokenRequest, CreateQueueRequest,
    CreatedApiToken, DomainError, DownloadFilter, DownloadId,
};
use avatarana_engine::DownloadEngine;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{Duration as ChronoDuration, Utc};
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::net::SocketAddr;
use std::str::FromStr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use uuid::Uuid;

#[derive(Clone)]
pub struct RemoteConfig {
    pub bind_addr: SocketAddr,
    pub rate_limit_per_minute: usize,
}

impl Default for RemoteConfig {
    fn default() -> Self {
        Self {
            bind_addr: SocketAddr::from(([127, 0, 0, 1], 8787)),
            rate_limit_per_minute: 120,
        }
    }
}

#[derive(Clone)]
pub struct RemoteState {
    pub db: Database,
    pub engine: DownloadEngine,
    rate_limiter: Arc<Mutex<HashMap<Uuid, VecDeque<Instant>>>>,
    rate_limit_per_minute: usize,
}

impl RemoteState {
    #[must_use]
    pub fn new(db: Database, engine: DownloadEngine, rate_limit_per_minute: usize) -> Self {
        Self {
            db,
            engine,
            rate_limiter: Arc::new(Mutex::new(HashMap::new())),
            rate_limit_per_minute: rate_limit_per_minute.max(1),
        }
    }
}

/// Generates a new random bearer token, hashes it with SHA-256, and stores only the hash in SQLite.
pub async fn create_api_token(
    db: &Database,
    req: CreateApiTokenRequest,
) -> Result<CreatedApiToken, DomainError> {
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(DomainError::Validation("token name cannot be empty".into()));
    }
    if req.scopes.is_empty() {
        return Err(DomainError::Validation(
            "token must include at least one scope".into(),
        ));
    }

    let mut raw_bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw_bytes);
    let plaintext = format!("avt_{}", hex::encode(raw_bytes));
    let prefix = plaintext[..12].to_string();
    let hash = sha256_hex(&plaintext);
    let now = Utc::now();
    let expires_at = req
        .expires_in_days
        .map(|days| now + ChronoDuration::days(i64::from(days.max(1))));

    let rec = ApiTokenRecord {
        id: Uuid::new_v4(),
        name: name.clone(),
        token_prefix: prefix,
        scopes: req.scopes,
        revoked: false,
        expires_at,
        last_used_at: None,
        created_at: now,
    };
    db.insert_api_token(&rec, &hash).await?;
    let _ = db
        .record_audit("local", "create_api_token", &name, "allowed", None)
        .await;
    Ok(CreatedApiToken {
        token: rec,
        plaintext_token: plaintext,
    })
}

pub fn sha256_hex(input: &str) -> String {
    let mut h = Sha256::new();
    h.update(input.as_bytes());
    hex::encode(h.finalize())
}

pub fn build_router(state: RemoteState) -> Router {
    Router::new()
        .route(
            "/api/v1/downloads",
            post(create_download).get(list_downloads),
        )
        .route(
            "/api/v1/downloads/{id}",
            get(get_download).delete(delete_download),
        )
        .route("/api/v1/downloads/{id}/pause", post(pause_download))
        .route("/api/v1/downloads/{id}/resume", post(resume_download))
        .route("/api/v1/downloads/{id}/cancel", post(cancel_download))
        .route("/api/v1/queues", get(list_queues).post(create_queue))
        .route("/api/v1/queues/{id}/start", post(start_queue))
        .route("/api/v1/queues/{id}/stop", post(stop_queue))
        .route("/api/v1/status", get(get_status))
        .route("/api/v1/events", get(stream_events))
        .with_state(state)
}

pub async fn serve(
    db: Database,
    engine: DownloadEngine,
    config: RemoteConfig,
) -> Result<(), DomainError> {
    let listener = tokio::net::TcpListener::bind(config.bind_addr)
        .await
        .map_err(|e| DomainError::Internal(format!("failed binding {}: {e}", config.bind_addr)))?;
    let state = RemoteState::new(db, engine, config.rate_limit_per_minute);
    axum::serve(listener, build_router(state))
        .await
        .map_err(|e| DomainError::Internal(format!("remote server error: {e}")))
}

async fn authenticate(
    state: &RemoteState,
    headers: &HeaderMap,
    required_scope: ApiScope,
    action: &str,
) -> Result<ApiTokenRecord, Response> {
    let auth_hdr = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let Some(token) = auth_hdr.strip_prefix("Bearer ").map(str::trim) else {
        let _ = state
            .db
            .record_audit(
                "anonymous",
                action,
                "remote_api",
                "denied",
                Some("missing bearer token"),
            )
            .await;
        return Err(err_resp(StatusCode::UNAUTHORIZED, "missing bearer token"));
    };

    let candidate_hash = sha256_hex(token);
    let found = state
        .db
        .find_api_token_by_hash(&candidate_hash)
        .await
        .map_err(|e| err_resp(StatusCode::INTERNAL_SERVER_ERROR, &e.to_string()))?;

    let Some((rec, stored_hash)) = found else {
        let _ = state
            .db
            .record_audit(
                "unknown",
                action,
                "remote_api",
                "denied",
                Some("invalid token"),
            )
            .await;
        return Err(err_resp(StatusCode::UNAUTHORIZED, "invalid token"));
    };

    if rec.revoked || !bool::from(candidate_hash.as_bytes().ct_eq(stored_hash.as_bytes())) {
        let _ = state
            .db
            .record_audit(
                &rec.token_prefix,
                action,
                "remote_api",
                "denied",
                Some("revoked token"),
            )
            .await;
        return Err(err_resp(StatusCode::UNAUTHORIZED, "token revoked"));
    }

    if let Some(exp) = rec.expires_at {
        if Utc::now() > exp {
            return Err(err_resp(StatusCode::UNAUTHORIZED, "token expired"));
        }
    }

    if !rec.scopes.contains(&required_scope) {
        let _ = state
            .db
            .record_audit(
                &rec.token_prefix,
                action,
                "remote_api",
                "forbidden",
                Some("insufficient scope"),
            )
            .await;
        return Err(err_resp(StatusCode::FORBIDDEN, "insufficient token scope"));
    }

    // Sliding window rate check
    {
        let mut map = state.rate_limiter.lock().await;
        let q = map.entry(rec.id).or_default();
        let now = Instant::now();
        while let Some(&front) = q.front() {
            if now.duration_since(front) > Duration::from_secs(60) {
                q.pop_front();
            } else {
                break;
            }
        }
        if q.len() >= state.rate_limit_per_minute {
            let _ = state
                .db
                .record_audit(
                    &rec.token_prefix,
                    action,
                    "remote_api",
                    "rate_limited",
                    None,
                )
                .await;
            return Err(err_resp(
                StatusCode::TOO_MANY_REQUESTS,
                "rate limit exceeded",
            ));
        }
        q.push_back(now);
    }

    let _ = state.db.touch_api_token(rec.id).await;
    let _ = state
        .db
        .record_audit(&rec.token_prefix, action, "remote_api", "allowed", None)
        .await;
    Ok(rec)
}

async fn create_download(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    Json(req): Json<AddDownloadRequest>,
) -> Response {
    if let Err(r) = authenticate(
        &state,
        &headers,
        ApiScope::ManageDownloads,
        "create_download",
    )
    .await
    {
        return r;
    }
    match state.engine.add_download(req).await {
        Ok(dl) => (StatusCode::CREATED, Json(dl)).into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn list_downloads(State(state): State<RemoteState>, headers: HeaderMap) -> Response {
    if let Err(r) = authenticate(&state, &headers, ApiScope::ReadDownloads, "list_downloads").await
    {
        return r;
    }
    match state
        .engine
        .list_downloads(&DownloadFilter::default())
        .await
    {
        Ok(list) => Json(list).into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn get_download(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = authenticate(&state, &headers, ApiScope::ReadDownloads, "get_download").await {
        return r;
    }
    let Ok(dl_id) = DownloadId::from_str(&id) else {
        return err_resp(StatusCode::BAD_REQUEST, "invalid download id");
    };
    match state.engine.get_download_detail(dl_id).await {
        Ok(det) => Json(det).into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn pause_download(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = authenticate(
        &state,
        &headers,
        ApiScope::ManageDownloads,
        "pause_download",
    )
    .await
    {
        return r;
    }
    let Ok(dl_id) = DownloadId::from_str(&id) else {
        return err_resp(StatusCode::BAD_REQUEST, "invalid download id");
    };
    match state.engine.pause_download(dl_id).await {
        Ok(dl) => Json(dl).into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn resume_download(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = authenticate(
        &state,
        &headers,
        ApiScope::ManageDownloads,
        "resume_download",
    )
    .await
    {
        return r;
    }
    let Ok(dl_id) = DownloadId::from_str(&id) else {
        return err_resp(StatusCode::BAD_REQUEST, "invalid download id");
    };
    match state.engine.resume_download(dl_id).await {
        Ok(dl) => Json(dl).into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn cancel_download(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = authenticate(
        &state,
        &headers,
        ApiScope::ManageDownloads,
        "cancel_download",
    )
    .await
    {
        return r;
    }
    let Ok(dl_id) = DownloadId::from_str(&id) else {
        return err_resp(StatusCode::BAD_REQUEST, "invalid download id");
    };
    match state.engine.cancel_download(dl_id).await {
        Ok(dl) => Json(dl).into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn delete_download(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = authenticate(
        &state,
        &headers,
        ApiScope::ManageDownloads,
        "delete_download",
    )
    .await
    {
        return r;
    }
    let Ok(dl_id) = DownloadId::from_str(&id) else {
        return err_resp(StatusCode::BAD_REQUEST, "invalid download id");
    };
    match state.engine.remove_download(dl_id, false).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn list_queues(State(state): State<RemoteState>, headers: HeaderMap) -> Response {
    if let Err(r) = authenticate(&state, &headers, ApiScope::ReadDownloads, "list_queues").await {
        return r;
    }
    match state.db.list_queues().await {
        Ok(q) => Json(q).into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn create_queue(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    Json(req): Json<CreateQueueRequest>,
) -> Response {
    if let Err(r) = authenticate(&state, &headers, ApiScope::ManageQueues, "create_queue").await {
        return r;
    }
    match state.db.create_queue(req).await {
        Ok(q) => (StatusCode::CREATED, Json(q)).into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn start_queue(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = authenticate(&state, &headers, ApiScope::ManageQueues, "start_queue").await {
        return r;
    }
    match state.engine.start_queue(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn stop_queue(
    State(state): State<RemoteState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(r) = authenticate(&state, &headers, ApiScope::ManageQueues, "stop_queue").await {
        return r;
    }
    match state.engine.stop_queue(&id).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn get_status(State(state): State<RemoteState>, headers: HeaderMap) -> Response {
    if let Err(r) = authenticate(&state, &headers, ApiScope::ReadDownloads, "get_status").await {
        return r;
    }
    match state.engine.get_application_status().await {
        Ok(st) => Json(st).into_response(),
        Err(e) => domain_err_resp(e),
    }
}

async fn stream_events(State(state): State<RemoteState>, headers: HeaderMap) -> Response {
    if let Err(r) = authenticate(&state, &headers, ApiScope::ReadEvents, "stream_events").await {
        return r;
    }
    let rx = state.engine.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(ev) => {
            let data = serde_json::to_string(&ev).unwrap_or_else(|_| "{}".into());
            Some(Ok::<Event, Infallible>(Event::default().data(data)))
        }
        Err(_) => None,
    });
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
        .into_response()
}

fn err_resp(status: StatusCode, msg: &str) -> Response {
    (status, Json(serde_json::json!({ "error": msg }))).into_response()
}

fn domain_err_resp(err: DomainError) -> Response {
    let status = match err {
        DomainError::NotFound(_) => StatusCode::NOT_FOUND,
        DomainError::Validation(_) | DomainError::InvalidTransition { .. } => {
            StatusCode::BAD_REQUEST
        }
        DomainError::Security(_) => StatusCode::FORBIDDEN,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (
        status,
        Json(serde_json::json!({ "code": err.code(), "error": err.to_string() })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tower_http::trace::TraceLayer;

    #[tokio::test]
    async fn enforces_bearer_auth_scopes_revocation_and_rate_limit() {
        let db = Database::connect_in_memory(&PathBuf::from("C:/Downloads"))
            .await
            .unwrap();
        let engine = DownloadEngine::new(db.clone()).await.unwrap();
        let app =
            build_router(RemoteState::new(db.clone(), engine, 3)).layer(TraceLayer::new_for_http());

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let client = reqwest::Client::new();
        let base = format!("http://{addr}");

        // Unauthenticated -> 401
        let resp = client
            .get(format!("{base}/api/v1/status"))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status().as_u16(), 401);

        // Read-only token -> 200 on status, 403 on create_queue
        let read_tok = create_api_token(
            &db,
            CreateApiTokenRequest {
                name: "reader".into(),
                scopes: vec![ApiScope::ReadDownloads],
                expires_in_days: None,
            },
        )
        .await
        .unwrap();

        let ok_resp = client
            .get(format!("{base}/api/v1/status"))
            .bearer_auth(&read_tok.plaintext_token)
            .send()
            .await
            .unwrap();
        assert_eq!(ok_resp.status().as_u16(), 200);

        let forbidden_resp = client
            .post(format!("{base}/api/v1/queues"))
            .bearer_auth(&read_tok.plaintext_token)
            .header(header::CONTENT_TYPE, "application/json")
            .body(serde_json::to_vec(&serde_json::json!({ "name": "Night" })).unwrap())
            .send()
            .await
            .unwrap();
        assert_eq!(forbidden_resp.status().as_u16(), 403);

        // 2nd and 3rd authorized requests allowed (limit = 3), 4th rate limited -> 429
        let _ = client
            .get(format!("{base}/api/v1/status"))
            .bearer_auth(&read_tok.plaintext_token)
            .send()
            .await
            .unwrap();
        let _ = client
            .get(format!("{base}/api/v1/status"))
            .bearer_auth(&read_tok.plaintext_token)
            .send()
            .await
            .unwrap();
        let rl_resp = client
            .get(format!("{base}/api/v1/status"))
            .bearer_auth(&read_tok.plaintext_token)
            .send()
            .await
            .unwrap();
        assert_eq!(rl_resp.status().as_u16(), 429);

        // Revoked token -> 401
        db.revoke_api_token(read_tok.token.id).await.unwrap();
        let rev_resp = client
            .get(format!("{base}/api/v1/status"))
            .bearer_auth(&read_tok.plaintext_token)
            .send()
            .await
            .unwrap();
        assert_eq!(rev_resp.status().as_u16(), 401);
    }
}
