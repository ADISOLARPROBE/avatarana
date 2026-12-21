use avatarana_app::{AvataranaApp, AvataranaPaths};
use avatarana_domain::{
    AddDownloadRequest, ConflictPolicy, DownloadEvent, DownloadId, DownloadStatus,
    UpdateSettingsRequest,
};
use axum::body::Body;
use axum::extract::{Path as AxumPath, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use hex::encode as hex_encode;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tempfile::tempdir;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
struct ServerState {
    payload: Arc<Vec<u8>>,
    etag: Arc<std::sync::Mutex<String>>,
    flaky_counter: Arc<AtomicUsize>,
}

async fn start_test_server(payload: Vec<u8>) -> (String, ServerState, CancellationToken) {
    let state = ServerState {
        payload: Arc::new(payload),
        etag: Arc::new(std::sync::Mutex::new("\"v1\"".to_string())),
        flaky_counter: Arc::new(AtomicUsize::new(0)),
    };

    let router = Router::new()
        .route("/range/{name}", get(serve_range).head(serve_range_head))
        .route("/single/{name}", get(serve_single).head(serve_single_head))
        .route(
            "/throttled/{name}",
            get(serve_throttled).head(serve_range_head),
        )
        .route("/flaky/{name}", get(serve_flaky).head(serve_range_head))
        .route("/redirect", get(serve_redirect))
        .route("/chunked", get(serve_chunked))
        .with_state(state.clone());

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let cancel = CancellationToken::new();
    let cancel_clone = cancel.clone();

    tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                cancel_clone.cancelled().await;
            })
            .await
            .unwrap();
    });

    (format!("http://{addr}"), state, cancel)
}

async fn serve_range_head(State(st): State<ServerState>) -> Response {
    let etag = st.etag.lock().unwrap().clone();
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_LENGTH, st.payload.len().to_string())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, etag)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::empty())
        .unwrap()
}

async fn serve_range(
    State(st): State<ServerState>,
    AxumPath(name): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let etag = st.etag.lock().unwrap().clone();
    if let Some(if_range) = headers.get(header::IF_RANGE).and_then(|v| v.to_str().ok()) {
        if if_range != etag {
            return Response::builder()
                .status(StatusCode::PRECONDITION_FAILED)
                .body(Body::empty())
                .unwrap();
        }
    }

    if let Some(range_hdr) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        if let Some((start, end)) = parse_range(range_hdr, st.payload.len()) {
            let slice = st.payload[start..=end].to_vec();
            return Response::builder()
                .status(StatusCode::PARTIAL_CONTENT)
                .header(header::CONTENT_LENGTH, slice.len().to_string())
                .header(
                    header::CONTENT_RANGE,
                    format!("bytes {start}-{end}/{}", st.payload.len()),
                )
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::ETAG, etag)
                .header(
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"{name}\""),
                )
                .body(Body::from(slice))
                .unwrap();
        }
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_LENGTH, st.payload.len().to_string())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, etag)
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        )
        .body(Body::from(st.payload.as_ref().clone()))
        .unwrap()
}

async fn serve_single_head(State(st): State<ServerState>) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_LENGTH, st.payload.len().to_string())
        .header(header::ACCEPT_RANGES, "none")
        .body(Body::empty())
        .unwrap()
}

async fn serve_single(State(st): State<ServerState>, AxumPath(name): AxumPath<String>) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_LENGTH, st.payload.len().to_string())
        .header(header::ACCEPT_RANGES, "none")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{name}\""),
        )
        .body(Body::from(st.payload.as_ref().clone()))
        .unwrap()
}

async fn serve_throttled(State(st): State<ServerState>, headers: HeaderMap) -> Response {
    let etag = st.etag.lock().unwrap().clone();
    let (start, end) = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|r| parse_range(r, st.payload.len()))
        .unwrap_or((0, st.payload.len() - 1));

    let data = st.payload[start..=end].to_vec();
    let stream = async_stream_chunks(data, 16 * 1024, Duration::from_millis(25));
    let status = if headers.contains_key(header::RANGE) {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };

    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_LENGTH, (end - start + 1).to_string())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, etag);
    if status == StatusCode::PARTIAL_CONTENT {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{}", st.payload.len()),
        );
    }
    builder.body(Body::from_stream(stream)).unwrap()
}

async fn serve_flaky(State(st): State<ServerState>, headers: HeaderMap) -> Response {
    let n = st.flaky_counter.fetch_add(1, Ordering::SeqCst);
    if n < 2 {
        return Response::builder()
            .status(StatusCode::SERVICE_UNAVAILABLE)
            .body(Body::empty())
            .unwrap();
    }
    serve_range(State(st), AxumPath("flaky.bin".into()), headers).await
}

async fn serve_redirect() -> Response {
    Response::builder()
        .status(StatusCode::FOUND)
        .header(header::LOCATION, "/single/redirected-asset.bin")
        .body(Body::empty())
        .unwrap()
}

async fn serve_chunked(State(st): State<ServerState>) -> Response {
    let data = st.payload.as_ref().clone();
    let stream = async_stream_chunks(data, 32 * 1024, Duration::from_millis(1));
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from_stream(stream))
        .unwrap()
}

fn async_stream_chunks(
    data: Vec<u8>,
    chunk_size: usize,
    delay: Duration,
) -> impl futures_core_stream<Item = Result<Vec<u8>, std::io::Error>> {
    // Build a simple channel-backed stream using tokio::sync::mpsc + ReceiverStream-like adapter.
    let (tx, rx) = tokio::sync::mpsc::channel(4);
    tokio::spawn(async move {
        for chunk in data.chunks(chunk_size) {
            tokio::time::sleep(delay).await;
            if tx.send(Ok(chunk.to_vec())).await.is_err() {
                break;
            }
        }
    });
    ChannelStream(rx)
}

use futures_util::Stream as futures_core_stream;
struct ChannelStream(tokio::sync::mpsc::Receiver<Result<Vec<u8>, std::io::Error>>);

impl futures_core_stream for ChannelStream {
    type Item = Result<Vec<u8>, std::io::Error>;

    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

fn parse_range(hdr: &str, total: usize) -> Option<(usize, usize)> {
    let rest = hdr.strip_prefix("bytes=")?;
    let (s, e) = rest.split_once('-')?;
    let start: usize = s.parse().ok()?;
    let end: usize = if e.is_empty() {
        total.saturating_sub(1)
    } else {
        e.parse::<usize>().ok()?.min(total.saturating_sub(1))
    };
    if start <= end && start < total {
        Some((start, end))
    } else {
        None
    }
}

fn sha256_bytes(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex_encode(h.finalize())
}

async fn wait_until_terminal(app: &AvataranaApp, id: DownloadId) -> DownloadStatus {
    let mut rx = app.subscribe_events();
    loop {
        let detail = app.get_download(id).await.unwrap();
        if detail.download.status.is_terminal() {
            return detail.download.status;
        }
        tokio::select! {
            ev = rx.recv() => {
                if let Ok(
                    DownloadEvent::Completed { download_id, .. }
                    | DownloadEvent::Failed { download_id, .. }
                    | DownloadEvent::Cancelled { download_id },
                ) = ev {
                    if download_id == id {
                        return app.get_download(id).await.unwrap().download.status;
                    }
                }
            }
            () = tokio::time::sleep(Duration::from_millis(50)) => {}
        }
    }
}

fn make_payload(len: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * 31 + 7) % 251) as u8).collect()
}

#[tokio::test]
async fn single_and_multi_segment_downloads_verify_sha256() {
    let payload = make_payload(1_500_000);
    let expected_hash = sha256_bytes(&payload);
    let (base_url, _st, cancel) = start_test_server(payload.clone()).await;

    let tmp = tempdir().unwrap();
    let app = AvataranaApp::open_in_memory(tmp.path().to_path_buf())
        .await
        .unwrap();
    app.update_settings(UpdateSettingsRequest {
        default_output_dir: None,
        max_concurrent_downloads: Some(4),
        default_segments: Some(4),
        min_segment_size_bytes: Some(128 * 1024),
        max_speed_bps: None,
        conflict_policy: Some(ConflictPolicy::Rename),
        auto_resume_on_startup: None,
        max_retries: None,
        ..Default::default()
    })
    .await
    .unwrap();

    // 1. Single-stream download
    let dl_single = app
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/single/single.bin"),
            file_name: None,
            output_dir: Some(tmp.path().to_string_lossy().into()),
            category_id: None,
            conflict_policy: None,
            requested_segments: Some(4),
            expected_sha256: Some(expected_hash.clone()),
            custom_headers: None,
            start_immediately: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        wait_until_terminal(&app, dl_single.id).await,
        DownloadStatus::Completed
    );
    let det_single = app.get_download(dl_single.id).await.unwrap();
    assert_eq!(det_single.segments.len(), 1);
    assert_eq!(
        det_single.checksum.unwrap().actual_value.unwrap(),
        expected_hash
    );

    // 2. Multi-segment download (4 segments)
    let dl_multi = app
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/range/multi.bin"),
            file_name: None,
            output_dir: Some(tmp.path().to_string_lossy().into()),
            category_id: None,
            conflict_policy: None,
            requested_segments: Some(4),
            expected_sha256: Some(expected_hash.clone()),
            custom_headers: None,
            start_immediately: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        wait_until_terminal(&app, dl_multi.id).await,
        DownloadStatus::Completed
    );
    let det_multi = app.get_download(dl_multi.id).await.unwrap();
    assert_eq!(det_multi.segments.len(), 4);
    assert_eq!(
        std::fs::read(det_multi.download.output_path.unwrap()).unwrap(),
        payload
    );

    cancel.cancel();
}

#[tokio::test]
async fn pause_resume_and_validator_mismatch() {
    let payload = make_payload(800_000);
    let expected_hash = sha256_bytes(&payload);
    let (base_url, st, cancel) = start_test_server(payload.clone()).await;

    let tmp = tempdir().unwrap();
    let app = AvataranaApp::open_in_memory(tmp.path().to_path_buf())
        .await
        .unwrap();
    app.update_settings(UpdateSettingsRequest {
        default_output_dir: None,
        max_concurrent_downloads: Some(2),
        default_segments: Some(2),
        min_segment_size_bytes: Some(128 * 1024),
        max_speed_bps: None,
        conflict_policy: Some(ConflictPolicy::Rename),
        auto_resume_on_startup: None,
        max_retries: None,
        ..Default::default()
    })
    .await
    .unwrap();

    let dl = app
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/throttled/slow.bin"),
            file_name: Some("slow.bin".into()),
            output_dir: Some(tmp.path().to_string_lossy().into()),
            category_id: None,
            conflict_policy: None,
            requested_segments: Some(2),
            expected_sha256: Some(expected_hash.clone()),
            custom_headers: None,
            start_immediately: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();

    // Wait until some bytes are downloaded, then pause.
    for _ in 0..40 {
        let cur = app.get_download(dl.id).await.unwrap().download;
        if cur.downloaded_bytes > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    let paused = app.pause_download(dl.id).await.unwrap();
    assert_eq!(paused.status, DownloadStatus::Paused);
    assert!(paused.downloaded_bytes < payload.len() as u64);

    // Resume and complete cleanly.
    app.resume_download(dl.id).await.unwrap();
    assert_eq!(
        wait_until_terminal(&app, dl.id).await,
        DownloadStatus::Completed
    );
    let finished = app.get_download(dl.id).await.unwrap();
    assert_eq!(
        std::fs::read(finished.download.output_path.unwrap()).unwrap(),
        payload
    );

    // Test ETag change -> ValidatorMismatch failure on resume.
    let dl2 = app
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/throttled/mismatch.bin"),
            file_name: Some("mismatch.bin".into()),
            output_dir: Some(tmp.path().to_string_lossy().into()),
            category_id: None,
            conflict_policy: None,
            requested_segments: Some(2),
            expected_sha256: None,
            custom_headers: None,
            start_immediately: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();
    for _ in 0..40 {
        let cur = app.get_download(dl2.id).await.unwrap().download;
        if cur.downloaded_bytes > 0 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    app.pause_download(dl2.id).await.unwrap();
    *st.etag.lock().unwrap() = "\"v2-changed\"".to_string();
    app.resume_download(dl2.id).await.unwrap();
    assert_eq!(
        wait_until_terminal(&app, dl2.id).await,
        DownloadStatus::Failed
    );
    let failed_det = app.get_download(dl2.id).await.unwrap();
    assert_eq!(
        failed_det.download.error_code.as_deref(),
        Some("VALIDATOR_MISMATCH")
    );

    cancel.cancel();
}

#[tokio::test]
async fn retries_transient_errors_redirects_chunked_conflicts_and_crash_recovery() {
    let payload = make_payload(128 * 1024);
    let (base_url, _st, cancel) = start_test_server(payload.clone()).await;

    let tmp = tempdir().unwrap();
    let db_path = tmp.path().join("test.db");
    let app = AvataranaApp::open(AvataranaPaths {
        db_path: db_path.clone(),
        default_download_dir: tmp.path().to_path_buf(),
    })
    .await
    .unwrap();

    // 1. Transient 503 retry recovery
    let flaky = app
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/flaky/flaky.bin"),
            file_name: None,
            output_dir: Some(tmp.path().to_string_lossy().into()),
            category_id: None,
            conflict_policy: None,
            requested_segments: Some(1),
            expected_sha256: None,
            custom_headers: None,
            start_immediately: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        wait_until_terminal(&app, flaky.id).await,
        DownloadStatus::Completed
    );

    // 2. Redirect + Content-Disposition filename
    let redir = app
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/redirect"),
            file_name: None,
            output_dir: Some(tmp.path().to_string_lossy().into()),
            category_id: None,
            conflict_policy: None,
            requested_segments: Some(1),
            expected_sha256: None,
            custom_headers: None,
            start_immediately: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        wait_until_terminal(&app, redir.id).await,
        DownloadStatus::Completed
    );
    let redir_det = app.get_download(redir.id).await.unwrap();
    assert_eq!(
        redir_det.download.file_name.as_deref(),
        Some("redirected-asset.bin")
    );

    // 3. Unknown Content-Length chunked stream
    let chunked = app
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/chunked"),
            file_name: Some("chunked.bin".into()),
            output_dir: Some(tmp.path().to_string_lossy().into()),
            category_id: None,
            conflict_policy: None,
            requested_segments: Some(4),
            expected_sha256: None,
            custom_headers: None,
            start_immediately: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        wait_until_terminal(&app, chunked.id).await,
        DownloadStatus::Completed
    );
    assert_eq!(
        std::fs::read(
            app.get_download(chunked.id)
                .await
                .unwrap()
                .download
                .output_path
                .unwrap()
        )
        .unwrap(),
        payload
    );

    // 4. ConflictPolicy::Rename produces "chunked (1).bin"
    let conflict = app
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/chunked"),
            file_name: Some("chunked.bin".into()),
            output_dir: Some(tmp.path().to_string_lossy().into()),
            category_id: None,
            conflict_policy: Some(ConflictPolicy::Rename),
            requested_segments: Some(1),
            expected_sha256: None,
            custom_headers: None,
            start_immediately: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(
        wait_until_terminal(&app, conflict.id).await,
        DownloadStatus::Completed
    );
    let conflict_path = app
        .get_download(conflict.id)
        .await
        .unwrap()
        .download
        .output_path
        .unwrap();
    assert!(Path::new(&conflict_path)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .contains("chunked (1).bin"));

    // 5. Crash recovery: simulate a download stuck in `Downloading` before restart.
    let crashed = app
        .add_download(AddDownloadRequest {
            url: format!("{base_url}/range/recover.bin"),
            file_name: Some("recover.bin".into()),
            output_dir: Some(tmp.path().to_string_lossy().into()),
            category_id: None,
            conflict_policy: None,
            requested_segments: Some(1),
            expected_sha256: None,
            custom_headers: None,
            start_immediately: Some(false),
            ..Default::default()
        })
        .await
        .unwrap();
    let mut stuck = app
        .database()
        .get_download(&crashed.id)
        .await
        .unwrap()
        .unwrap();
    let part = tmp.path().join(".recover.bin.part");
    std::fs::write(&part, &payload[..1024]).unwrap();
    stuck.status = DownloadStatus::Downloading;
    stuck.temp_path = Some(part.to_string_lossy().into());
    stuck.downloaded_bytes = 1024;
    app.database().update_download(&stuck).await.unwrap();
    drop(app);

    // Re-open app -> crash recovery transitions stuck job to Paused.
    let reopened = AvataranaApp::open(AvataranaPaths {
        db_path,
        default_download_dir: tmp.path().to_path_buf(),
    })
    .await
    .unwrap();
    let recovered = reopened.get_download(crashed.id).await.unwrap().download;
    assert_eq!(recovered.status, DownloadStatus::Paused);
    reopened.resume_download(crashed.id).await.unwrap();
    assert_eq!(
        wait_until_terminal(&reopened, crashed.id).await,
        DownloadStatus::Completed
    );

    cancel.cancel();
}

#[tokio::test]
async fn queues_media_hls_crawler_tokens_and_plugins_end_to_end() {
    use avatarana_crawler::CrawlPolicy;
    use avatarana_domain::{
        ApiScope, CreateApiTokenRequest, CreateQueueRequest, DownloadMediaRequest,
        InstallPluginRequest, PluginCapability, PluginManifest, ProbeMediaRequest,
        StartCrawlRequest,
    };

    let media_router = Router::new()
        .route(
            "/hls/master.m3u8",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                    .body(Body::from(
                        "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360\nstream.m3u8\n",
                    ))
                    .unwrap()
            }),
        )
        .route(
            "/hls/stream.m3u8",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "application/vnd.apple.mpegurl")
                    .body(Body::from("#EXTM3U\n#EXTINF:2.0,\nseg0.ts\n#EXTINF:2.0,\nseg1.ts\n#EXT-X-ENDLIST\n"))
                    .unwrap()
            }),
        )
        .route("/hls/seg0.ts", get(|| async { b"PART0-".to_vec() }))
        .route("/hls/seg1.ts", get(|| async { b"PART1".to_vec() }))
        .route(
            "/drm/master.m3u8",
            get(|| async {
                "#EXTM3U\n#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://drm\"\nseg0.ts\n"
            }),
        )
        .route(
            "/site",
            get(|| async {
                axum::response::Html(
                    r#"<html><body><a href="/assets/spec.pdf">Spec</a></body></html>"#,
                )
            }),
        )
        .route(
            "/assets/spec.pdf",
            get(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_TYPE, "application/pdf")
                    .body(Body::from("PDFDATA"))
                    .unwrap()
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, media_router).await.unwrap();
    });

    let tmp = tempdir().unwrap();
    let app = AvataranaApp::open_in_memory(tmp.path().to_path_buf())
        .await
        .unwrap();

    // 1. Queues & Duplicate Check
    let q = app
        .create_queue(CreateQueueRequest {
            name: "Night Batch".into(),
            max_concurrent: Some(2),
            schedule_start: Some("23:00".into()),
            schedule_stop: Some("06:00".into()),
            ordering_policy: Some("fifo".into()),
            speed_limit_bps: Some(0),
        })
        .await
        .unwrap();
    app.stop_queue(&q.id).await.unwrap();
    app.start_queue(&q.id).await.unwrap();

    // 2. HLS Media Probe + Non-DRM Stream Download
    let asset = app
        .probe_media(ProbeMediaRequest {
            url: format!("http://{addr}/hls/master.m3u8"),
            source_page_url: None,
        })
        .await
        .unwrap();
    assert!(!asset.is_drm_protected);
    let saved_path = app
        .download_media(DownloadMediaRequest {
            asset_id: asset.id,
            format_id: Some("hls-0".into()),
            file_name: Some("clip.ts".into()),
            output_dir: Some(tmp.path().to_string_lossy().into()),
            clip_start: None,
            clip_end: None,
        })
        .await
        .unwrap();
    assert_eq!(std::fs::read(&saved_path).unwrap(), b"PART0-PART1");

    // 2b. Tracked background HLS download job emits progress & completion into DB
    let tracked = app
        .start_media_download(DownloadMediaRequest {
            asset_id: asset.id,
            format_id: Some("hls-0".into()),
            file_name: Some("tracked_clip.ts".into()),
            output_dir: Some(tmp.path().to_string_lossy().into()),
            clip_start: None,
            clip_end: None,
        })
        .await
        .unwrap();
    assert_eq!(
        wait_until_terminal(&app, tracked.id).await,
        DownloadStatus::Completed
    );
    let detail = app.get_download(tracked.id).await.unwrap();
    assert_eq!(
        std::fs::read(detail.download.output_path.unwrap()).unwrap(),
        b"PART0-PART1"
    );

    // 3. DRM Media Rejection
    let drm_asset = app
        .probe_media(ProbeMediaRequest {
            url: format!("http://{addr}/drm/master.m3u8"),
            source_page_url: None,
        })
        .await
        .unwrap();
    assert!(drm_asset.is_drm_protected);
    assert!(app
        .download_media(DownloadMediaRequest {
            asset_id: drm_asset.id,
            format_id: None,
            file_name: None,
            output_dir: None,
            clip_start: None,
            clip_end: None,
        })
        .await
        .is_err());

    // 4. SSRF blocks production crawl of 127.0.0.1, explicit test policy discovers & queues spec.pdf
    assert!(app
        .start_crawl(StartCrawlRequest {
            root_url: format!("http://{addr}/site"),
            allowed_domains: None,
            max_depth: Some(1),
            max_pages: Some(5),
            extensions: Some(vec!["pdf".into()]),
            url_pattern: None,
            crawl_delay_ms: Some(0),
            respect_robots: Some(false),
        })
        .await
        .is_err());

    let crawl_job = app
        .start_crawl_with_policy(
            StartCrawlRequest {
                root_url: format!("http://{addr}/site"),
                allowed_domains: None,
                max_depth: Some(1),
                max_pages: Some(5),
                extensions: Some(vec!["pdf".into()]),
                url_pattern: None,
                crawl_delay_ms: Some(0),
                respect_robots: Some(false),
            },
            CrawlPolicy {
                allow_private_ips: true,
            },
        )
        .await
        .unwrap();
    let queued = app.queue_crawl_urls(crawl_job.id, vec![]).await.unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(
        wait_until_terminal(&app, queued[0].id).await,
        DownloadStatus::Completed
    );
    assert!(!app
        .find_duplicates(&queued[0].source_url)
        .await
        .unwrap()
        .is_empty());

    // 5. API Token Create + Revoke + Audit Log
    let tok = app
        .create_api_token(CreateApiTokenRequest {
            name: "cli-remote".into(),
            scopes: vec![ApiScope::ReadDownloads],
            expires_in_days: Some(30),
        })
        .await
        .unwrap();
    app.revoke_api_token(tok.token.id).await.unwrap();
    assert!(!app.list_audit_logs(20).await.unwrap().is_empty());

    // 6. WASM Plugin Install + Enable + Hook
    let wasm_path = tmp.path().join("hook.wasm");
    std::fs::write(
        &wasm_path,
        [
            0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x0a, 0x02, 0x60, 0x00, 0x01,
            0x7f, 0x60, 0x01, 0x7f, 0x01, 0x7f, 0x03, 0x03, 0x02, 0x00, 0x01, 0x07, 0x1a, 0x02,
            0x0b, b'a', b'p', b'i', b'_', b'v', b'e', b'r', b's', b'i', b'o', b'n', 0x00, 0x00,
            0x08, b'o', b'n', b'_', b'e', b'v', b'e', b'n', b't', 0x00, 0x01, 0x0a, 0x0e, 0x02,
            0x04, 0x00, 0x41, 0x01, 0x0b, 0x07, 0x00, 0x20, 0x00, 0x41, 0x0a, 0x6a, 0x0b,
        ],
    )
    .unwrap();
    let plugin = app
        .install_plugin(InstallPluginRequest {
            manifest: PluginManifest {
                name: "test-plugin".into(),
                version: "0.1.0".into(),
                api_version: 1,
                description: "Integration test plugin".into(),
                capabilities: vec![PluginCapability::HandleLifecycleEvents],
            },
            wasm_path: wasm_path.to_string_lossy().into(),
        })
        .await
        .unwrap();
    app.set_plugin_enabled(plugin.id, true).await.unwrap();
    let hook_res = app.run_plugin_hook(plugin.id, "on_event", 7).await.unwrap();
    assert_eq!(hook_res.output_code, 17);
}

#[tokio::test]
async fn mirrors_validation_and_rate_limit_recovery() {
    use sha2::{Digest, Sha256};
    use std::sync::atomic::{AtomicBool, Ordering};

    let payload = Arc::new(
        (0..(2 * 1024 * 1024_usize))
            .map(|i| (i.wrapping_mul(17) % 251) as u8)
            .collect::<Vec<u8>>(),
    );
    let expected_hash = hex::encode(Sha256::digest(&*payload));
    let mirror_hits = Arc::new(AtomicUsize::new(0));
    let incompatible_hits = Arc::new(AtomicUsize::new(0));
    let rate_limit_once = Arc::new(AtomicBool::new(true));

    let p_main = Arc::clone(&payload);
    let p_mirror = Arc::clone(&payload);
    let m_hits = Arc::clone(&mirror_hits);
    let bad_hits = Arc::clone(&incompatible_hits);
    let rl_flag = Arc::clone(&rate_limit_once);

    let router = Router::new()
        .route(
            "/primary.bin",
            get(move |headers: HeaderMap| {
                let p = Arc::clone(&p_main);
                let flag = Arc::clone(&rl_flag);
                async move {
                    if flag.swap(false, Ordering::SeqCst) {
                        return Response::builder()
                            .status(StatusCode::TOO_MANY_REQUESTS)
                            .header(header::RETRY_AFTER, "1")
                            .body(Body::empty())
                            .unwrap();
                    }
                    let total = p.len();
                    if let Some(r) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
                        if let Some((s, e)) =
                            r.strip_prefix("bytes=").and_then(|x| x.split_once('-'))
                        {
                            let start: usize = s.parse().unwrap_or(0);
                            let end: usize = e.parse().unwrap_or(total - 1).min(total - 1);
                            return Response::builder()
                                .status(StatusCode::PARTIAL_CONTENT)
                                .header(header::CONTENT_LENGTH, (end - start + 1).to_string())
                                .header(header::ACCEPT_RANGES, "bytes")
                                .header(header::ETAG, "\"mirror-v1\"")
                                .header(
                                    header::CONTENT_RANGE,
                                    format!("bytes {start}-{end}/{total}"),
                                )
                                .body(Body::from(p[start..=end].to_vec()))
                                .unwrap();
                        }
                    }
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_LENGTH, total.to_string())
                        .header(header::ACCEPT_RANGES, "bytes")
                        .header(header::ETAG, "\"mirror-v1\"")
                        .body(Body::from((*p).clone()))
                        .unwrap()
                }
            })
            .head({
                let len = payload.len();
                move || async move {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_LENGTH, len.to_string())
                        .header(header::ACCEPT_RANGES, "bytes")
                        .header(header::ETAG, "\"mirror-v1\"")
                        .body(Body::empty())
                        .unwrap()
                }
            }),
        )
        .route(
            "/good-mirror.bin",
            get(move |headers: HeaderMap| {
                let p = Arc::clone(&p_mirror);
                let hits = Arc::clone(&m_hits);
                async move {
                    hits.fetch_add(1, Ordering::Relaxed);
                    let total = p.len();
                    if let Some(r) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
                        if let Some((s, e)) =
                            r.strip_prefix("bytes=").and_then(|x| x.split_once('-'))
                        {
                            let start: usize = s.parse().unwrap_or(0);
                            let end: usize = e.parse().unwrap_or(total - 1).min(total - 1);
                            return Response::builder()
                                .status(StatusCode::PARTIAL_CONTENT)
                                .header(header::CONTENT_LENGTH, (end - start + 1).to_string())
                                .header(header::ACCEPT_RANGES, "bytes")
                                .header(header::ETAG, "\"mirror-v1\"")
                                .header(
                                    header::CONTENT_RANGE,
                                    format!("bytes {start}-{end}/{total}"),
                                )
                                .body(Body::from(p[start..=end].to_vec()))
                                .unwrap();
                        }
                    }
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_LENGTH, total.to_string())
                        .header(header::ACCEPT_RANGES, "bytes")
                        .header(header::ETAG, "\"mirror-v1\"")
                        .body(Body::from((*p).clone()))
                        .unwrap()
                }
            })
            .head({
                let len = payload.len();
                move || async move {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_LENGTH, len.to_string())
                        .header(header::ACCEPT_RANGES, "bytes")
                        .header(header::ETAG, "\"mirror-v1\"")
                        .body(Body::empty())
                        .unwrap()
                }
            }),
        )
        .route(
            "/bad-mirror.bin",
            get(move || {
                let hits = Arc::clone(&bad_hits);
                async move {
                    hits.fetch_add(1, Ordering::Relaxed);
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_LENGTH, "999")
                        .header(header::ETAG, "\"wrong-etag\"")
                        .body(Body::from(vec![0_u8; 999]))
                        .unwrap()
                }
            })
            .head(|| async {
                Response::builder()
                    .status(StatusCode::OK)
                    .header(header::CONTENT_LENGTH, "999")
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::ETAG, "\"wrong-etag\"")
                    .body(Body::empty())
                    .unwrap()
            }),
        );

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });

    let tmp = tempdir().unwrap();
    let app = AvataranaApp::open(AvataranaPaths {
        db_path: tmp.path().join("mirror.db"),
        default_download_dir: tmp.path().to_path_buf(),
    })
    .await
    .unwrap();

    let dl = app
        .add_download(AddDownloadRequest {
            url: format!("http://{addr}/primary.bin"),
            file_name: Some("verified.bin".into()),
            output_dir: Some(tmp.path().to_string_lossy().into()),
            mirror_urls: Some(vec![
                format!("http://{addr}/bad-mirror.bin"),
                format!("http://{addr}/good-mirror.bin"),
            ]),
            expected_sha256: Some(expected_hash),
            requested_segments: Some(4),
            start_immediately: Some(true),
            ..Default::default()
        })
        .await
        .unwrap();

    let st = wait_until_terminal(&app, dl.id).await;
    assert_eq!(st, DownloadStatus::Completed);
    // Incompatible mirror must never be served as byte segments (only probed).
    assert_eq!(incompatible_hits.load(Ordering::Relaxed), 0);
    // Compatible mirror should assist or handle primary 429 recovery seamlessly.
    assert!(mirror_hits.load(Ordering::Relaxed) >= 1);
}
