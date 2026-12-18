use avatarana_app::{AvataranaApp, AvataranaPaths};
use avatarana_domain::{AddDownloadRequest, DownloadId, DownloadStatus};
use axum::body::Body;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use futures_util::Stream;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tempfile::tempdir;
use tokio::net::TcpListener;

#[cfg(target_os = "windows")]
mod os_metrics {
    #[repr(C)]
    #[derive(Default, Copy, Clone)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn to_100ns(self) -> u64 {
            ((self.high as u64) << 32) | (self.low as u64)
        }
    }

    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut core::ffi::c_void;
        fn GetProcessTimes(
            process: *mut core::ffi::c_void,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn K32GetProcessMemoryInfo(
            process: *mut core::ffi::c_void,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    /// Returns `(total_cpu_ms, working_set_bytes, peak_working_set_bytes)`.
    pub fn sample_process_resources() -> (f64, u64, u64) {
        unsafe {
            let proc_handle = GetCurrentProcess();
            let mut creation = FileTime::default();
            let mut exit = FileTime::default();
            let mut kernel = FileTime::default();
            let mut user = FileTime::default();
            let cpu_ms = if GetProcessTimes(
                proc_handle,
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            ) != 0
            {
                ((kernel.to_100ns() + user.to_100ns()) as f64) / 10_000.0
            } else {
                0.0
            };

            let mut mem = ProcessMemoryCounters {
                cb: core::mem::size_of::<ProcessMemoryCounters>() as u32,
                ..Default::default()
            };
            let (ws, peak_ws) = if K32GetProcessMemoryInfo(proc_handle, &mut mem, mem.cb) != 0 {
                (
                    mem.working_set_size as u64,
                    mem.peak_working_set_size as u64,
                )
            } else {
                (0, 0)
            };
            (cpu_ms, ws, peak_ws)
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod os_metrics {
    pub fn sample_process_resources() -> (f64, u64, u64) {
        (0.0, 0, 0)
    }
}

#[derive(Clone)]
struct BenchServerState {
    payload: Arc<Vec<u8>>,
    chunk_size: usize,
    per_chunk_delay: Duration,
    slow_every_nth_req: usize,
    request_counter: Arc<AtomicUsize>,
    bytes_served: Arc<AtomicU64>,
}

// Clean wrapper around mpsc::Receiver
struct MpscBodyStream(tokio::sync::mpsc::Receiver<Result<axum::body::Bytes, std::io::Error>>);

impl Stream for MpscBodyStream {
    type Item = Result<axum::body::Bytes, std::io::Error>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

fn parse_range_header(hdr: &str, total: usize) -> Option<(usize, usize)> {
    let rest = hdr.strip_prefix("bytes=")?;
    let (s, e) = rest.split_once('-')?;
    let start: usize = s.parse().ok()?;
    if start >= total {
        return None;
    }
    let end: usize = if e.is_empty() {
        total - 1
    } else {
        e.parse::<usize>().ok()?.min(total - 1)
    };
    (start <= end).then_some((start, end))
}

async fn handle_head(State(st): State<BenchServerState>) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_LENGTH, st.payload.len().to_string())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, "\"bench-etag-v1\"")
        .body(Body::empty())
        .unwrap()
}

async fn handle_get(State(st): State<BenchServerState>, headers: HeaderMap) -> Response {
    let req_idx = st.request_counter.fetch_add(1, Ordering::Relaxed) + 1;
    let total = st.payload.len();
    let range_opt = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|r| parse_range_header(r, total));

    let (start, end, is_partial) = match range_opt {
        Some((s, e)) => (s, e, true),
        None => (0, total.saturating_sub(1), false),
    };

    let len = end - start + 1;
    let payload = Arc::clone(&st.payload);
    let chunk_sz = st.chunk_size;
    let is_straggler = st.slow_every_nth_req > 0 && (req_idx % st.slow_every_nth_req == 0);
    let delay = if is_straggler {
        st.per_chunk_delay
            .saturating_mul(6)
            .max(Duration::from_millis(4))
    } else {
        st.per_chunk_delay
    };
    let served_counter = Arc::clone(&st.bytes_served);

    let (tx, rx) = tokio::sync::mpsc::channel::<Result<axum::body::Bytes, std::io::Error>>(16);
    tokio::spawn(async move {
        let mut cursor = start;
        while cursor <= end {
            let take = (end - cursor + 1).min(chunk_sz);
            if !delay.is_zero() {
                tokio::time::sleep(delay).await;
            }
            let slice = axum::body::Bytes::copy_from_slice(&payload[cursor..cursor + take]);
            served_counter.fetch_add(take as u64, Ordering::Relaxed);
            if tx.send(Ok(slice)).await.is_err() {
                break;
            }
            cursor += take;
        }
    });

    let mut builder = Response::builder()
        .status(if is_partial {
            StatusCode::PARTIAL_CONTENT
        } else {
            StatusCode::OK
        })
        .header(header::CONTENT_LENGTH, len.to_string())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ETAG, "\"bench-etag-v1\"");

    if is_partial {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{total}"),
        );
    }
    builder.body(Body::from_stream(MpscBodyStream(rx))).unwrap()
}

async fn handle_no_range_head(State(st): State<BenchServerState>) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_LENGTH, st.payload.len().to_string())
        .header(header::ACCEPT_RANGES, "none")
        .body(Body::empty())
        .unwrap()
}

async fn handle_no_range_get(State(st): State<BenchServerState>) -> Response {
    st.request_counter.fetch_add(1, Ordering::Relaxed);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_LENGTH, st.payload.len().to_string())
        .header(header::ACCEPT_RANGES, "none")
        .body(Body::from(st.payload.as_ref().clone()))
        .unwrap()
}

async fn wait_done(app: &AvataranaApp, id: DownloadId) -> DownloadStatus {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let det = app.get_download(id).await.unwrap();
        if det.download.status.is_terminal() {
            return det.download.status;
        }
        assert!(
            Instant::now() < deadline,
            "benchmark timed out waiting for {id}"
        );
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

async fn spawn_bench_server(state: BenchServerState) -> std::net::SocketAddr {
    let router = Router::new()
        .route("/bench.bin", get(handle_get).head(handle_head))
        .route(
            "/norange.bin",
            get(handle_no_range_get).head(handle_no_range_head),
        )
        .with_state(state);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    addr
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn run_reproducible_performance_benchmarks() {
    // 1. High-throughput Disk + Syscall Stress Benchmark (32 MiB file delivered in 4 KiB TCP frames)
    let size_32mb: usize = 32 * 1024 * 1024;
    let payload_32mb = Arc::new(
        (0..size_32mb)
            .map(|i| (i.wrapping_mul(31) % 251) as u8)
            .collect::<Vec<u8>>(),
    );

    println!("\n=== AVATARANA PERFORMANCE BENCHMARK SUITE ===");
    for &conns in &[1_u32, 4, 8, 16] {
        let req_count = Arc::new(AtomicUsize::new(0));
        let bytes_served = Arc::new(AtomicU64::new(0));
        let addr = spawn_bench_server(BenchServerState {
            payload: Arc::clone(&payload_32mb),
            chunk_size: 4096, // 4 KiB chunks (8,192 chunks per 32 MiB transfer!)
            per_chunk_delay: Duration::ZERO,
            slow_every_nth_req: 0,
            request_counter: Arc::clone(&req_count),
            bytes_served: Arc::clone(&bytes_served),
        })
        .await;

        let tmp = tempdir().unwrap();
        let db_path = tmp.path().join("bench.db");
        let out_dir = tmp.path().join("downloads");
        let app = AvataranaApp::open(AvataranaPaths {
            db_path,
            default_download_dir: out_dir.clone(),
        })
        .await
        .unwrap();

        let (cpu_before, ws_before, _) = os_metrics::sample_process_resources();
        let t0 = Instant::now();
        let dl = app
            .add_download(AddDownloadRequest {
                url: format!("http://{addr}/bench.bin"),
                file_name: Some(format!("fast_{conns}.bin")),
                output_dir: Some(out_dir.to_string_lossy().into()),
                category_id: None,
                conflict_policy: None,
                requested_segments: Some(conns),
                expected_sha256: None,
                custom_headers: None,
                start_immediately: Some(true),
                ..Default::default()
            })
            .await
            .unwrap();

        let st = wait_done(&app, dl.id).await;
        let elapsed = t0.elapsed();
        let (cpu_after, ws_after, peak_ws) = os_metrics::sample_process_resources();
        assert_eq!(st, DownloadStatus::Completed);

        let mb_per_sec = (size_32mb as f64 / (1024.0 * 1024.0)) / elapsed.as_secs_f64();
        let cpu_delta_ms = (cpu_after - cpu_before).max(0.0);
        println!(
            "[Scenario 1: 32 MiB @ 4 KiB chunks | conns={conns:>2}] time={:>6.1} ms | throughput={:>7.2} MiB/s | cpu={:>5.1} ms | ram_ws={:.1} MiB (peak {:.1} MiB) | http_reqs={}",
            elapsed.as_secs_f64() * 1000.0,
            mb_per_sec,
            cpu_delta_ms,
            ws_after.max(ws_before) as f64 / (1024.0 * 1024.0),
            peak_ws as f64 / (1024.0 * 1024.0),
            req_count.load(Ordering::Relaxed)
        );
    }

    // 2. Default Automatic Profile on Per-Connection Bandwidth-Limited WAN Link
    // (16 MiB file where each TCP stream is BDP-limited: 64 KiB per 12 ms ~= 5.2 MiB/s per connection)
    let size_16mb = 16 * 1024 * 1024;
    let payload_16mb = Arc::new(vec![0xAB_u8; size_16mb]);
    {
        let req_count = Arc::new(AtomicUsize::new(0));
        let bytes_served = Arc::new(AtomicU64::new(0));
        let addr = spawn_bench_server(BenchServerState {
            payload: Arc::clone(&payload_16mb),
            chunk_size: 64 * 1024,
            per_chunk_delay: Duration::from_millis(12),
            slow_every_nth_req: 0,
            request_counter: Arc::clone(&req_count),
            bytes_served: Arc::clone(&bytes_served),
        })
        .await;

        let tmp = tempdir().unwrap();
        let app = AvataranaApp::open(AvataranaPaths {
            db_path: tmp.path().join("wan.db"),
            default_download_dir: tmp.path().join("out"),
        })
        .await
        .unwrap();

        let (cpu_before, _, _) = os_metrics::sample_process_resources();
        let t0 = Instant::now();
        // Notice: `requested_segments: None` tests Avatarana's DEFAULT out-of-the-box behavior!
        let dl = app
            .add_download(AddDownloadRequest {
                url: format!("http://{addr}/bench.bin"),
                file_name: Some("wan_auto.bin".into()),
                output_dir: None,
                category_id: None,
                conflict_policy: None,
                requested_segments: None,
                expected_sha256: None,
                custom_headers: None,
                start_immediately: Some(true),
                ..Default::default()
            })
            .await
            .unwrap();
        let st = wait_done(&app, dl.id).await;
        let elapsed = t0.elapsed();
        let (cpu_after, _, _) = os_metrics::sample_process_resources();
        assert_eq!(st, DownloadStatus::Completed);
        let mb_per_sec = (size_16mb as f64 / (1024.0 * 1024.0)) / elapsed.as_secs_f64();
        println!(
            "[Scenario 2: 16 MiB BDP-Limited WAN (DEFAULT auto config)] time={:>6.1} ms | throughput={:>7.2} MiB/s | cpu={:>5.1} ms | http_reqs={}",
            elapsed.as_secs_f64() * 1000.0,
            mb_per_sec,
            (cpu_after - cpu_before).max(0.0),
            req_count.load(Ordering::Relaxed)
        );
    }

    // 3. Straggler / Throttled Route Scenario (12 MiB file where every 4th connection is 6x slower)
    let size_12mb = 12 * 1024 * 1024;
    let payload_12mb = Arc::new(vec![0x5A_u8; size_12mb]);
    {
        let req_count = Arc::new(AtomicUsize::new(0));
        let bytes_served = Arc::new(AtomicU64::new(0));
        let addr = spawn_bench_server(BenchServerState {
            payload: Arc::clone(&payload_12mb),
            chunk_size: 64 * 1024,
            per_chunk_delay: Duration::from_millis(4),
            slow_every_nth_req: 4,
            request_counter: Arc::clone(&req_count),
            bytes_served: Arc::clone(&bytes_served),
        })
        .await;

        let tmp = tempdir().unwrap();
        let app = AvataranaApp::open(AvataranaPaths {
            db_path: tmp.path().join("straggler.db"),
            default_download_dir: tmp.path().join("out"),
        })
        .await
        .unwrap();

        let t0 = Instant::now();
        let dl = app
            .add_download(AddDownloadRequest {
                url: format!("http://{addr}/bench.bin"),
                file_name: Some("straggler.bin".into()),
                output_dir: None,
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
        let st = wait_done(&app, dl.id).await;
        let elapsed = t0.elapsed();
        assert_eq!(st, DownloadStatus::Completed);
        let mb_per_sec = (size_12mb as f64 / (1024.0 * 1024.0)) / elapsed.as_secs_f64();
        println!(
            "[Scenario 3: 12 MiB Straggler Connection] time={:>6.1} ms | throughput={:>7.2} MiB/s | http_reqs={}",
            elapsed.as_secs_f64() * 1000.0,
            mb_per_sec,
            req_count.load(Ordering::Relaxed)
        );
    }

    // 4. Multi-Download + Small-File Anti-Starvation Benchmark
    // Queue 4 x 8 MiB transfers + 1 x 256 KiB small transfer simultaneously under default settings
    let size_8mb = 8 * 1024 * 1024;
    let payload_8mb = Arc::new(vec![0x33_u8; size_8mb]);
    let payload_small = Arc::new(vec![0x77_u8; 256 * 1024]);
    {
        let addr_big = spawn_bench_server(BenchServerState {
            payload: Arc::clone(&payload_8mb),
            chunk_size: 32 * 1024,
            per_chunk_delay: Duration::from_millis(3),
            slow_every_nth_req: 0,
            request_counter: Arc::new(AtomicUsize::new(0)),
            bytes_served: Arc::new(AtomicU64::new(0)),
        })
        .await;
        let addr_small = spawn_bench_server(BenchServerState {
            payload: Arc::clone(&payload_small),
            chunk_size: 32 * 1024,
            per_chunk_delay: Duration::from_millis(1),
            slow_every_nth_req: 0,
            request_counter: Arc::new(AtomicUsize::new(0)),
            bytes_served: Arc::new(AtomicU64::new(0)),
        })
        .await;

        let tmp = tempdir().unwrap();
        let app = AvataranaApp::open(AvataranaPaths {
            db_path: tmp.path().join("multi.db"),
            default_download_dir: tmp.path().join("out"),
        })
        .await
        .unwrap();

        let t0 = Instant::now();
        let mut big_ids = Vec::new();
        for idx in 0..4 {
            let d = app
                .add_download(AddDownloadRequest {
                    url: format!("http://{addr_big}/bench.bin"),
                    file_name: Some(format!("big_{idx}.bin")),
                    output_dir: None,
                    category_id: None,
                    conflict_policy: None,
                    requested_segments: None,
                    expected_sha256: None,
                    custom_headers: None,
                    start_immediately: Some(true),
                    ..Default::default()
                })
                .await
                .unwrap();
            big_ids.push(d.id);
        }
        let small_dl = app
            .add_download(AddDownloadRequest {
                url: format!("http://{addr_small}/norange.bin"),
                file_name: Some("small_doc.pdf".into()),
                output_dir: None,
                category_id: None,
                conflict_policy: None,
                requested_segments: None,
                expected_sha256: None,
                custom_headers: None,
                start_immediately: Some(true),
                ..Default::default()
            })
            .await
            .unwrap();

        let small_st = wait_done(&app, small_dl.id).await;
        let small_latency = t0.elapsed();
        assert_eq!(small_st, DownloadStatus::Completed);

        for bid in big_ids {
            assert_eq!(wait_done(&app, bid).await, DownloadStatus::Completed);
        }
        let total_elapsed = t0.elapsed();
        let total_mb = (4.0 * 8.0) + 0.25;
        println!(
            "[Scenario 4: 4x8 MiB + 1x256 KiB Concurrent] total_time={:>6.1} ms | agg_throughput={:>7.2} MiB/s | small_file_latency={:>6.1} ms",
            total_elapsed.as_secs_f64() * 1000.0,
            total_mb / total_elapsed.as_secs_f64(),
            small_latency.as_secs_f64() * 1000.0
        );
    }
    println!("=== END BENCHMARK SUITE ===\n");
}
