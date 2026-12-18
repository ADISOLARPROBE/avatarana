use avatarana_domain::{
    DomainError, DownloadId, DownloadSegment, PerformanceProfile, SegmentStatus,
};
use avatarana_http::HttpClient;
use avatarana_storage::{open_temp_writer, write_all_positional};
use chrono::Utc;
use futures_util::StreamExt;
use std::collections::VecDeque;
use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};
use tokio::task::{JoinHandle, JoinSet};
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

pub const MAX_SEGMENTS: u32 = 32;
pub const MIN_WORK_STEAL_SLICE: u64 = 512 * 1024;
pub const DEFAULT_DISK_BUFFER_BYTES: usize = 512 * 1024;
const NO_END_BYTE: u64 = u64::MAX;

#[inline]
fn status_to_u8(s: SegmentStatus) -> u8 {
    match s {
        SegmentStatus::Pending => 0,
        SegmentStatus::Downloading => 1,
        SegmentStatus::Paused => 2,
        SegmentStatus::Completed => 3,
        SegmentStatus::Failed => 4,
    }
}

#[inline]
fn u8_to_status(v: u8) -> SegmentStatus {
    match v {
        1 => SegmentStatus::Downloading,
        2 => SegmentStatus::Paused,
        3 => SegmentStatus::Completed,
        4 => SegmentStatus::Failed,
        _ => SegmentStatus::Pending,
    }
}

/// Computes an adaptive initial connection count from file size, range support, performance profile,
/// and any cached optimal concurrency learned for the host.
#[must_use]
pub fn recommended_initial_connections(
    total_bytes: Option<u64>,
    accept_ranges: bool,
    max_per_download: u32,
    min_segment_size: u64,
    profile: PerformanceProfile,
    auto_optimize: bool,
    cached_host_optimal: Option<u32>,
) -> u32 {
    if !accept_ranges {
        return 1;
    }
    let Some(total) = total_bytes else {
        return 1;
    };
    if total == 0 {
        return 0;
    }
    let cap = max_per_download.clamp(1, MAX_SEGMENTS);
    let min_seg = min_segment_size.max(64 * 1024);
    let max_by_size = (total / min_seg).max(1) as u32;

    if !auto_optimize {
        return cap.min(max_by_size).max(1);
    }

    const MIB: u64 = 1024 * 1024;
    const GIB: u64 = 1024 * MIB;

    let bracket_default = if total < 5 * MIB {
        match profile {
            PerformanceProfile::Aggressive if total >= 2 * MIB => 2,
            _ => 1,
        }
    } else if total < 50 * MIB {
        match profile {
            PerformanceProfile::Conservative => 2,
            PerformanceProfile::Balanced => 4,
            PerformanceProfile::Aggressive => 6,
        }
    } else if total < 500 * MIB {
        match profile {
            PerformanceProfile::Conservative => 4,
            PerformanceProfile::Balanced => 8,
            PerformanceProfile::Aggressive => 12,
        }
    } else if total < 2 * GIB {
        match profile {
            PerformanceProfile::Conservative => 6,
            PerformanceProfile::Balanced => 12,
            PerformanceProfile::Aggressive => 16,
        }
    } else {
        match profile {
            PerformanceProfile::Conservative => 8,
            PerformanceProfile::Balanced => 16,
            PerformanceProfile::Aggressive => 24,
        }
    };

    let desired = if total >= 5 * MIB {
        cached_host_optimal
            .map(|learned| learned.max(bracket_default.min(4)))
            .unwrap_or(bracket_default)
    } else {
        bracket_default
    };

    desired.min(cap).min(max_by_size).max(1)
}

/// Computes dynamic tail-stealing granularity proportional to total file size.
#[must_use]
pub fn adaptive_min_steal_slice(total_bytes: Option<u64>, configured_min_segment: u64) -> u64 {
    let base = match total_bytes {
        Some(t) if t <= 8 * 1024 * 1024 => 96 * 1024,
        Some(t) if t <= 64 * 1024 * 1024 => 192 * 1024,
        _ => MIN_WORK_STEAL_SLICE,
    };
    base.min(configured_min_segment.max(64 * 1024))
        .max(64 * 1024)
}

/// Plans non-overlapping inclusive byte-range segments for a download.
#[must_use]
pub fn plan_segments(
    download_id: DownloadId,
    total_bytes: Option<u64>,
    accept_ranges: bool,
    requested_segments: u32,
    min_segment_size: u64,
) -> Vec<DownloadSegment> {
    let now = Utc::now();
    let Some(total) = total_bytes else {
        return vec![DownloadSegment {
            id: Uuid::new_v4(),
            download_id,
            segment_index: 0,
            start_byte: 0,
            end_byte: None,
            downloaded_bytes: 0,
            status: SegmentStatus::Pending,
            updated_at: now,
        }];
    };

    if total == 0 {
        return vec![];
    }

    let capped_req = requested_segments.min(MAX_SEGMENTS);
    let min_size = min_segment_size.max(1);
    let max_by_size = (total / min_size).max(1) as u32;
    let count = if !accept_ranges || capped_req <= 1 || total < min_size.saturating_mul(2) {
        1
    } else {
        capped_req.min(max_by_size).max(1)
    };

    if count == 1 {
        return vec![DownloadSegment {
            id: Uuid::new_v4(),
            download_id,
            segment_index: 0,
            start_byte: 0,
            end_byte: Some(total - 1),
            downloaded_bytes: 0,
            status: SegmentStatus::Pending,
            updated_at: now,
        }];
    }

    let base_len = total / u64::from(count);
    let remainder = total % u64::from(count);
    let mut segments = Vec::with_capacity(count as usize);
    let mut cursor = 0_u64;

    for idx in 0..count {
        let extra = if u64::from(idx) < remainder { 1 } else { 0 };
        let len = base_len + extra;
        let start = cursor;
        let end = start + len - 1;
        cursor = end + 1;
        segments.push(DownloadSegment {
            id: Uuid::new_v4(),
            download_id,
            segment_index: idx,
            start_byte: start,
            end_byte: Some(end),
            downloaded_bytes: 0,
            status: SegmentStatus::Pending,
            updated_at: now,
        });
    }

    segments
}

/// Shared async token-bucket rate limiter across segments.
#[derive(Clone)]
pub struct SpeedLimiter {
    max_bps: Arc<AtomicU64>,
    state: Arc<Mutex<LimiterState>>,
}

struct LimiterState {
    tokens: f64,
    last_refill: Instant,
}

impl SpeedLimiter {
    #[must_use]
    pub fn new(max_bps: u64) -> Self {
        Self {
            max_bps: Arc::new(AtomicU64::new(max_bps)),
            state: Arc::new(Mutex::new(LimiterState {
                tokens: max_bps as f64,
                last_refill: Instant::now(),
            })),
        }
    }

    pub fn set_limit(&self, max_bps: u64) {
        self.max_bps.store(max_bps, Ordering::Relaxed);
    }

    pub async fn acquire(&self, bytes: usize, cancel: &CancellationToken) {
        let limit = self.max_bps.load(Ordering::Relaxed);
        if limit == 0 || bytes == 0 {
            return;
        }

        let needed = bytes as f64;
        loop {
            if cancel.is_cancelled() {
                return;
            }
            let wait_dur = {
                let mut st = self.state.lock().await;
                let now = Instant::now();
                let elapsed = now.duration_since(st.last_refill).as_secs_f64();
                let rate = self.max_bps.load(Ordering::Relaxed) as f64;
                if rate <= 0.0 {
                    return;
                }
                let burst = rate.max(64.0 * 1024.0);
                st.tokens = (st.tokens + elapsed * rate).min(burst);
                st.last_refill = now;

                if st.tokens >= needed {
                    st.tokens -= needed;
                    return;
                }
                let deficit = needed - st.tokens;
                st.tokens = 0.0;
                Duration::from_secs_f64((deficit / rate).min(0.5))
            };

            tokio::select! {
                () = cancel.cancelled() => return,
                () = tokio::time::sleep(wait_dur) => {}
            }
        }
    }
}

/// Lock-free hot-path slot tracking a single segment or dynamically stolen tail range.
pub struct SegmentSlot {
    pub id: Uuid,
    pub download_id: DownloadId,
    pub segment_index: u32,
    pub start_byte: u64,
    end_byte_raw: AtomicU64,
    /// Bytes durably written to disk (resume-safe checkpoint boundary).
    pub downloaded_bytes: AtomicU64,
    /// Bytes received over the network (including buffered bytes not yet flushed).
    pub live_bytes: AtomicU64,
    /// Live smoothed per-connection throughput in bytes/sec.
    pub speed_bps: AtomicU64,
    status_raw: AtomicU8,
}

impl SegmentSlot {
    fn from_segment(seg: &DownloadSegment) -> Self {
        Self {
            id: seg.id,
            download_id: seg.download_id,
            segment_index: seg.segment_index,
            start_byte: seg.start_byte,
            end_byte_raw: AtomicU64::new(seg.end_byte.unwrap_or(NO_END_BYTE)),
            downloaded_bytes: AtomicU64::new(seg.downloaded_bytes),
            live_bytes: AtomicU64::new(seg.downloaded_bytes),
            speed_bps: AtomicU64::new(0),
            status_raw: AtomicU8::new(status_to_u8(seg.status)),
        }
    }

    #[inline]
    #[must_use]
    pub fn status(&self) -> SegmentStatus {
        u8_to_status(self.status_raw.load(Ordering::Acquire))
    }

    #[inline]
    pub fn set_status(&self, s: SegmentStatus) {
        self.status_raw.store(status_to_u8(s), Ordering::Release);
    }

    #[must_use]
    pub fn end_byte(&self) -> Option<u64> {
        let raw = self.end_byte_raw.load(Ordering::Acquire);
        (raw != NO_END_BYTE).then_some(raw)
    }

    #[must_use]
    pub fn expected_len(&self) -> Option<u64> {
        self.end_byte()
            .map(|end| end.saturating_sub(self.start_byte).saturating_add(1))
    }

    fn to_download_segment(&self) -> DownloadSegment {
        DownloadSegment {
            id: self.id,
            download_id: self.download_id,
            segment_index: self.segment_index,
            start_byte: self.start_byte,
            end_byte: self.end_byte(),
            downloaded_bytes: self.downloaded_bytes.load(Ordering::Acquire),
            status: self.status(),
            updated_at: Utc::now(),
        }
    }
}

/// Lock-free progress tracker shared between segment workers and the engine ticker,
/// supporting dynamic tail work-stealing, straggler mitigation, and disk I/O metrics.
pub struct SegmentProgressTracker {
    slots: std::sync::Mutex<Vec<Arc<SegmentSlot>>>,
    disk_bytes_flushed: AtomicU64,
    disk_flush_ns: AtomicU64,
    total_retries: AtomicU32,
}

impl SegmentProgressTracker {
    #[must_use]
    pub fn new(segments: &[DownloadSegment]) -> Self {
        let slots = segments
            .iter()
            .map(|s| Arc::new(SegmentSlot::from_segment(s)))
            .collect();
        Self {
            slots: std::sync::Mutex::new(slots),
            disk_bytes_flushed: AtomicU64::new(0),
            disk_flush_ns: AtomicU64::new(0),
            total_retries: AtomicU32::new(0),
        }
    }

    /// Durable bytes written to disk across all segments.
    #[must_use]
    pub fn total_downloaded(&self) -> u64 {
        let guard = self.slots.lock().expect("slots mutex poisoned");
        guard
            .iter()
            .map(|s| s.downloaded_bytes.load(Ordering::Relaxed))
            .sum()
    }

    /// Real-time received bytes (including write-buffered bytes in transit).
    #[must_use]
    pub fn total_live_downloaded(&self) -> u64 {
        let guard = self.slots.lock().expect("slots mutex poisoned");
        guard
            .iter()
            .map(|s| {
                s.live_bytes
                    .load(Ordering::Relaxed)
                    .max(s.downloaded_bytes.load(Ordering::Relaxed))
            })
            .sum()
    }

    #[must_use]
    pub fn disk_write_bps(&self) -> u64 {
        let bytes = self.disk_bytes_flushed.load(Ordering::Relaxed);
        let ns = self.disk_flush_ns.load(Ordering::Relaxed);
        if bytes == 0 || ns == 0 {
            return 0;
        }
        ((bytes as f64) / (ns as f64 / 1_000_000_000.0)) as u64
    }

    #[must_use]
    pub fn retry_count(&self) -> u32 {
        self.total_retries.load(Ordering::Relaxed)
    }

    #[must_use]
    pub fn active_segment_count_sync(&self) -> u32 {
        let guard = self.slots.lock().expect("slots mutex poisoned");
        guard
            .iter()
            .filter(|s| s.status() == SegmentStatus::Downloading)
            .count() as u32
    }

    pub async fn active_segment_count(&self) -> u32 {
        self.active_segment_count_sync()
    }

    #[must_use]
    pub fn snapshot_segments_sync(&self) -> Vec<DownloadSegment> {
        let guard = self.slots.lock().expect("slots mutex poisoned");
        guard.iter().map(|s| s.to_download_segment()).collect()
    }

    pub async fn snapshot_segments(&self) -> Vec<DownloadSegment> {
        self.snapshot_segments_sync()
    }

    /// Returns `(total_remaining_bytes, fastest_worker_bps)` across downloading segments.
    fn fleet_stats(&self) -> (u64, u64) {
        let guard = self.slots.lock().expect("slots mutex poisoned");
        let mut total_remaining = 0_u64;
        let mut fastest_bps = 0_u64;
        for slot in guard.iter() {
            if slot.status() != SegmentStatus::Downloading {
                continue;
            }
            if let Some(end) = slot.end_byte() {
                let pos = slot
                    .start_byte
                    .saturating_add(slot.live_bytes.load(Ordering::Acquire));
                total_remaining =
                    total_remaining.saturating_add(end.saturating_add(1).saturating_sub(pos));
            }
            fastest_bps = fastest_bps.max(slot.speed_bps.load(Ordering::Relaxed));
        }
        (total_remaining, fastest_bps)
    }

    /// Atomically claims an unstarted `Pending` segment if any remain (when concurrency was
    /// initially bounded by the global connection budget), or steals half of the largest
    /// active range segment's tail.
    fn try_claim_pending_or_steal(
        &self,
        min_slice: u64,
        prefer_straggler: bool,
        allow_tail_steal: bool,
    ) -> Option<Arc<SegmentSlot>> {
        {
            let guard = self.slots.lock().expect("slots mutex poisoned");
            for slot in guard.iter() {
                if slot
                    .status_raw
                    .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
                    .is_ok()
                {
                    return Some(Arc::clone(slot));
                }
            }
        }
        if allow_tail_steal {
            self.try_steal_tail_internal(min_slice, prefer_straggler)
        } else {
            None
        }
    }

    /// Splits the largest active range segment in half when at least `min_slice * 2` bytes
    /// remain unconsumed. Prioritizes straggler segments when `prefer_straggler` is set.
    fn try_steal_tail_internal(
        &self,
        min_slice: u64,
        prefer_straggler: bool,
    ) -> Option<Arc<SegmentSlot>> {
        let snapshot: Vec<Arc<SegmentSlot>> = {
            let guard = self.slots.lock().expect("slots mutex poisoned");
            if guard.len() >= MAX_SEGMENTS as usize {
                return None;
            }
            guard.clone()
        };

        let fastest_bps = snapshot
            .iter()
            .filter(|s| s.status() == SegmentStatus::Downloading)
            .map(|s| s.speed_bps.load(Ordering::Relaxed))
            .max()
            .unwrap_or(0);

        let mut best: Option<(Arc<SegmentSlot>, u64, u64, u64, u64)> = None;
        for slot in &snapshot {
            if slot.status() != SegmentStatus::Downloading {
                continue;
            }
            let Some(end) = slot.end_byte() else {
                continue;
            };
            // Use `live_bytes` (buffered+flushed) so we don't re-download buffered tail bytes!
            let cur_pos = slot
                .start_byte
                .saturating_add(slot.live_bytes.load(Ordering::Acquire));
            let remaining = end.saturating_add(1).saturating_sub(cur_pos);
            if remaining < min_slice.saturating_mul(2) {
                continue;
            }

            let spd = slot.speed_bps.load(Ordering::Relaxed);
            // Weight score higher for straggler segments when requested.
            let score = if prefer_straggler && fastest_bps > 0 && spd < fastest_bps / 3 {
                remaining.saturating_mul(3)
            } else {
                remaining
            };

            if best.as_ref().map(|b| score > b.4).unwrap_or(true) {
                best = Some((Arc::clone(slot), cur_pos, end, remaining, score));
            }
        }

        let (donor, cur_pos, expected_end, remaining, _) = best?;
        let new_donor_end = cur_pos.saturating_add(remaining / 2).saturating_sub(1);
        if new_donor_end <= cur_pos || new_donor_end >= expected_end {
            return None;
        }
        if donor
            .end_byte_raw
            .compare_exchange(
                expected_end,
                new_donor_end,
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_err()
        {
            return None;
        }

        let mut guard = self.slots.lock().expect("slots mutex poisoned");
        let next_idx = u32::try_from(guard.len()).unwrap_or(u32::MAX);
        let stolen = Arc::new(SegmentSlot::from_segment(&DownloadSegment {
            id: Uuid::new_v4(),
            download_id: donor.download_id,
            segment_index: next_idx,
            start_byte: new_donor_end + 1,
            end_byte: Some(expected_end),
            downloaded_bytes: 0,
            status: SegmentStatus::Downloading,
            updated_at: Utc::now(),
        }));
        guard.push(Arc::clone(&stolen));
        Some(stolen)
    }

    pub async fn try_steal_tail(&self, min_slice: u64) -> Option<Arc<SegmentSlot>> {
        self.try_steal_tail_internal(min_slice, true)
    }
}

/// Mirror source health & performance score tracker for multi-source downloads.
pub struct MirrorSource {
    pub url: Url,
    pub speed_bps: AtomicU64,
    pub active_conns: AtomicU32,
    pub failures: AtomicU32,
    cooldown_until_ms: AtomicU64,
}

pub struct MirrorPool {
    sources: Vec<MirrorSource>,
    epoch: Instant,
}

impl MirrorPool {
    #[must_use]
    pub fn new(primary: Url, validated_mirrors: Vec<(Url, u64)>, primary_latency_ms: u64) -> Self {
        let mut sources = Vec::with_capacity(1 + validated_mirrors.len());
        let primary_seed = (10_000_000_u64).saturating_div(primary_latency_ms.max(1));
        sources.push(MirrorSource {
            url: primary,
            speed_bps: AtomicU64::new(primary_seed),
            active_conns: AtomicU32::new(0),
            failures: AtomicU32::new(0),
            cooldown_until_ms: AtomicU64::new(0),
        });
        for (url, lat_ms) in validated_mirrors {
            let seed = (10_000_000_u64).saturating_div(lat_ms.max(1));
            sources.push(MirrorSource {
                url,
                speed_bps: AtomicU64::new(seed),
                active_conns: AtomicU32::new(0),
                failures: AtomicU32::new(0),
                cooldown_until_ms: AtomicU64::new(0),
            });
        }
        Self {
            sources,
            epoch: Instant::now(),
        }
    }

    #[inline]
    fn now_ms(&self) -> u64 {
        self.epoch.elapsed().as_millis().min(u128::from(u64::MAX)) as u64
    }

    fn acquire_best(&self) -> (usize, Url) {
        if self.sources.len() == 1 {
            self.sources[0].active_conns.fetch_add(1, Ordering::Relaxed);
            return (0, self.sources[0].url.clone());
        }
        let now = self.now_ms();
        let mut best_idx = 0_usize;
        let mut best_score = 0_u64;

        for (idx, src) in self.sources.iter().enumerate() {
            let cd = src.cooldown_until_ms.load(Ordering::Relaxed);
            let active = u64::from(src.active_conns.load(Ordering::Relaxed));
            let spd = src.speed_bps.load(Ordering::Relaxed).max(1_000);
            let fails = u64::from(src.failures.load(Ordering::Relaxed));
            let penalty = if cd > now { 100 } else { 1 + fails * 4 };
            let score = spd / ((active + 1) * penalty);
            if idx == 0 || score > best_score {
                best_score = score;
                best_idx = idx;
            }
        }
        self.sources[best_idx]
            .active_conns
            .fetch_add(1, Ordering::Relaxed);
        (best_idx, self.sources[best_idx].url.clone())
    }

    fn release_success(&self, idx: usize, avg_bps: u64) {
        if let Some(s) = self.sources.get(idx) {
            s.active_conns.fetch_sub(1, Ordering::Relaxed);
            if avg_bps > 0 {
                let prev = s.speed_bps.load(Ordering::Relaxed);
                let ema = if prev == 0 {
                    avg_bps
                } else {
                    (prev * 3 + avg_bps) / 4
                };
                s.speed_bps.store(ema, Ordering::Relaxed);
            }
        }
    }

    fn release_failure(&self, idx: usize, cooldown_ms: u64) {
        if let Some(s) = self.sources.get(idx) {
            s.active_conns.fetch_sub(1, Ordering::Relaxed);
            s.failures.fetch_add(1, Ordering::Relaxed);
            if cooldown_ms > 0 {
                s.cooldown_until_ms
                    .store(self.now_ms().saturating_add(cooldown_ms), Ordering::Relaxed);
            }
        }
    }
}

pub struct SegmentRunContext {
    pub http: HttpClient,
    pub url: Url,
    pub mirrors: Arc<MirrorPool>,
    pub temp_path: PathBuf,
    pub if_range: Option<String>,
    pub custom_headers: Vec<(String, String)>,
    pub use_ranges: bool,
    pub max_retries: u32,
    pub max_connections: u32,
    pub auto_optimize: bool,
    pub min_steal_slice: u64,
    pub disk_buffer_bytes: usize,
    pub limiter: SpeedLimiter,
    pub global_conn_sem: Arc<Semaphore>,
    pub cancel: CancellationToken,
    pub tracker: Arc<SegmentProgressTracker>,
    /// Set by adaptive controller when concurrency saturated or server throttled.
    allow_more_work_steal: AtomicBool,
    rate_limit_hits: AtomicU32,
    peak_learned_connections: AtomicU32,
    peak_bps_observed: AtomicU64,
}

impl SegmentRunContext {
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn new(
        http: HttpClient,
        url: Url,
        mirrors: Arc<MirrorPool>,
        temp_path: PathBuf,
        if_range: Option<String>,
        custom_headers: Vec<(String, String)>,
        use_ranges: bool,
        max_retries: u32,
        max_connections: u32,
        auto_optimize: bool,
        min_steal_slice: u64,
        disk_buffer_bytes: usize,
        limiter: SpeedLimiter,
        global_conn_sem: Arc<Semaphore>,
        cancel: CancellationToken,
        tracker: Arc<SegmentProgressTracker>,
    ) -> Self {
        Self {
            http,
            url,
            mirrors,
            temp_path,
            if_range,
            custom_headers,
            use_ranges,
            max_retries,
            max_connections: max_connections.clamp(1, MAX_SEGMENTS),
            auto_optimize,
            min_steal_slice: min_steal_slice.max(64 * 1024),
            disk_buffer_bytes: disk_buffer_bytes.clamp(64 * 1024, 4 * 1024 * 1024),
            limiter,
            global_conn_sem,
            cancel,
            tracker,
            allow_more_work_steal: AtomicBool::new(true),
            rate_limit_hits: AtomicU32::new(0),
            peak_learned_connections: AtomicU32::new(1),
            peak_bps_observed: AtomicU64::new(0),
        }
    }

    #[must_use]
    pub fn learned_optimal_connections(&self) -> u32 {
        self.peak_learned_connections.load(Ordering::Relaxed)
    }
}

type InflightWrite = (JoinHandle<Result<(Vec<u8>, u64, u64), DomainError>>, u64);

/// Double-buffered positional disk writer.
/// Accumulates HTTP chunks up to `capacity` in memory, then offloads positional `seek_write`
/// onto `tokio::task::spawn_blocking` while network reads proceed concurrently in the spare buffer.
struct AsyncPositionalWriter {
    file: Arc<File>,
    capacity: usize,
    active_buf: Vec<u8>,
    spare_buf: Vec<u8>,
    active_start_offset: u64,
    inflight: Option<InflightWrite>,
}

impl AsyncPositionalWriter {
    fn new(file: File, start_offset: u64, capacity: usize) -> Self {
        let cap = capacity.clamp(64 * 1024, 4 * 1024 * 1024);
        Self {
            file: Arc::new(file),
            capacity: cap,
            active_buf: Vec::with_capacity(cap),
            spare_buf: Vec::with_capacity(cap),
            active_start_offset: start_offset,
            inflight: None,
        }
    }

    async fn await_inflight(
        &mut self,
        slot: &SegmentSlot,
        tracker: &SegmentProgressTracker,
        durable_written: &mut u64,
    ) -> Result<(), DomainError> {
        if let Some((handle, bytes_len)) = self.inflight.take() {
            let (mut returned_buf, wrote, elapsed_ns) = handle
                .await
                .map_err(|e| DomainError::Storage(format!("disk writer task panicked: {e}")))??;
            returned_buf.clear();
            self.spare_buf = returned_buf;
            *durable_written = durable_written.saturating_add(wrote.max(bytes_len));
            slot.downloaded_bytes
                .store(*durable_written, Ordering::Release);
            tracker
                .disk_bytes_flushed
                .fetch_add(wrote, Ordering::Relaxed);
            tracker
                .disk_flush_ns
                .fetch_add(elapsed_ns.max(1), Ordering::Relaxed);
        }
        Ok(())
    }

    async fn write_chunk(
        &mut self,
        data: &[u8],
        slot: &SegmentSlot,
        tracker: &SegmentProgressTracker,
        durable_written: &mut u64,
    ) -> Result<(), DomainError> {
        self.active_buf.extend_from_slice(data);
        if self.active_buf.len() >= self.capacity {
            self.submit_active_buffer(slot, tracker, durable_written)
                .await?;
        }
        Ok(())
    }

    async fn submit_active_buffer(
        &mut self,
        slot: &SegmentSlot,
        tracker: &SegmentProgressTracker,
        durable_written: &mut u64,
    ) -> Result<(), DomainError> {
        if self.active_buf.is_empty() {
            return Ok(());
        }
        self.await_inflight(slot, tracker, durable_written).await?;

        let buf_to_write = std::mem::take(&mut self.active_buf);
        let write_len = buf_to_write.len() as u64;
        let offset = self.active_start_offset;
        self.active_start_offset = self.active_start_offset.saturating_add(write_len);

        // Reuse the pre-allocated spare buffer immediately for the next incoming chunks.
        if self.spare_buf.capacity() < self.capacity {
            self.spare_buf.reserve(self.capacity);
        }
        self.active_buf = std::mem::take(&mut self.spare_buf);

        let file = Arc::clone(&self.file);
        let handle = tokio::task::spawn_blocking(move || {
            let t0 = Instant::now();
            write_all_positional(&file, offset, &buf_to_write)?;
            let ns = t0.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
            Ok((buf_to_write, write_len, ns))
        });
        self.inflight = Some((handle, write_len));
        Ok(())
    }

    async fn flush_and_sync(
        &mut self,
        slot: &SegmentSlot,
        tracker: &SegmentProgressTracker,
        durable_written: &mut u64,
        fsync: bool,
    ) -> Result<(), DomainError> {
        self.submit_active_buffer(slot, tracker, durable_written)
            .await?;
        self.await_inflight(slot, tracker, durable_written).await?;
        if fsync {
            let file = Arc::clone(&self.file);
            tokio::task::spawn_blocking(move || {
                file.sync_data()
                    .map_err(|e| DomainError::Storage(format!("sync failed: {e}")))
            })
            .await
            .map_err(|e| DomainError::Storage(format!("disk sync task panicked: {e}")))??;
        }
        Ok(())
    }
}

/// Executes all incomplete segments concurrently with adaptive concurrency scaling,
/// mirror routing, proactive straggler splitting, and double-buffered positional disk I/O.
pub async fn run_segments(
    ctx: Arc<SegmentRunContext>,
    _segments: &[DownloadSegment],
) -> Result<(), DomainError> {
    let initial_slots: Vec<Arc<SegmentSlot>> = {
        let guard = ctx.tracker.slots.lock().expect("slots mutex poisoned");
        guard.clone()
    };
    if initial_slots.is_empty() {
        return Ok(());
    }

    let mut join_set: JoinSet<Result<(), DomainError>> = JoinSet::new();
    let mut spawned_count = 0_u32;

    for slot in initial_slots {
        if slot.status() == SegmentStatus::Completed {
            continue;
        }
        // First worker always gets a fast entry; subsequent initial workers try to acquire global budget.
        let permit = if spawned_count == 0 {
            ctx.global_conn_sem.clone().acquire_owned().await.ok()
        } else {
            ctx.global_conn_sem.clone().try_acquire_owned().ok()
        };
        if spawned_count > 0 && permit.is_none() {
            // Reassign incomplete segment work later via stealing once a global permit frees up.
            break;
        }
        spawned_count += 1;
        let c = Arc::clone(&ctx);
        join_set.spawn(async move { run_worker_with_stealing(c, slot, permit).await });
    }

    ctx.peak_learned_connections
        .store(spawned_count.max(1), Ordering::Relaxed);

    let mut controller_tick = tokio::time::interval(Duration::from_millis(200));
    controller_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut last_bytes = ctx.tracker.total_live_downloaded();
    let mut last_sample = Instant::now();
    let mut speed_window: VecDeque<(Instant, u64)> = VecDeque::with_capacity(8);
    let mut baseline_bps_before_scale: u64 = 0;
    let mut baseline_workers_before_scale: u32 = spawned_count.max(1);
    let mut last_scale_at = Instant::now() - Duration::from_millis(200);
    let mut scale_probing = false;
    let mut effective_cap = ctx.max_connections;

    let mut first_err: Option<DomainError> = None;

    loop {
        if join_set.is_empty() {
            break;
        }

        tokio::select! {
            res_opt = join_set.join_next() => {
                let Some(res) = res_opt else { break; };
                match res {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => {
                        if first_err.is_none() && !ctx.cancel.is_cancelled() {
                            first_err = Some(e);
                            ctx.cancel.cancel();
                        }
                    }
                    Err(join_err) => {
                        if first_err.is_none() {
                            first_err = Some(DomainError::Internal(format!(
                                "segment task panicked: {join_err}"
                            )));
                            ctx.cancel.cancel();
                        }
                    }
                }
            }
            _ = controller_tick.tick(), if ctx.use_ranges && !ctx.cancel.is_cancelled() => {
                let now = Instant::now();
                let cur_bytes = ctx.tracker.total_live_downloaded();
                speed_window.push_back((now, cur_bytes));
                while speed_window.len() > 2
                    && now.duration_since(speed_window.front().unwrap().0) > Duration::from_millis(600)
                {
                    speed_window.pop_front();
                }

                let rolling_bps = if let (Some(f), Some(l)) = (speed_window.front(), speed_window.back()) {
                    let dt = l.0.duration_since(f.0).as_secs_f64();
                    if dt > 0.08 && l.1 >= f.1 {
                        ((l.1 - f.1) as f64 / dt) as u64
                    } else {
                        0
                    }
                } else {
                    0
                };

                let _ = (last_bytes, last_sample);
                last_bytes = cur_bytes;
                last_sample = now;

                let active_workers = join_set.len() as u32;
                let (remaining_bytes, _fastest_bps) = ctx.tracker.fleet_stats();

                if rolling_bps > ctx.peak_bps_observed.load(Ordering::Relaxed) {
                    ctx.peak_bps_observed.store(rolling_bps, Ordering::Relaxed);
                    ctx.peak_learned_connections.store(active_workers.max(1), Ordering::Relaxed);
                }

                // Back off concurrency if HTTP 429 rate-limiting was triggered.
                let rate_hits = ctx.rate_limit_hits.load(Ordering::Relaxed);
                if rate_hits > 0 {
                    effective_cap = effective_cap.min((active_workers / 2).max(1));
                    ctx.allow_more_work_steal.store(false, Ordering::Relaxed);
                    continue;
                }

                // Evaluate recent scale-up step for diminishing returns / regression.
                if scale_probing && now.duration_since(last_scale_at) >= Duration::from_millis(250) {
                    scale_probing = false;
                    if baseline_bps_before_scale > 0 && rolling_bps > 0 {
                        let improvement_ratio = (rolling_bps as f64) / (baseline_bps_before_scale as f64);
                        if improvement_ratio < 1.05 {
                            // Diminishing returns or disk/server saturation detected -> stop adding sockets!
                            effective_cap = effective_cap.min(baseline_workers_before_scale.max(2));
                            ctx.allow_more_work_steal.store(false, Ordering::Relaxed);
                        } else {
                            ctx.allow_more_work_steal.store(true, Ordering::Relaxed);
                        }
                    }
                }

                // Adaptive scale-up: spawn additional range workers if beneficial & remaining tail is sizable.
                if ctx.auto_optimize
                    && !scale_probing
                    && active_workers < effective_cap
                    && remaining_bytes >= ctx.min_steal_slice.saturating_mul(2)
                    && now.duration_since(last_scale_at) >= Duration::from_millis(220)
                {
                    let target_add = (if active_workers < 8 { 4 } else { 2 }).min(effective_cap - active_workers);
                    let mut added_any = false;
                    baseline_bps_before_scale = rolling_bps;
                    baseline_workers_before_scale = active_workers.max(1);

                    for _ in 0..target_add {
                        if let Ok(permit) = ctx.global_conn_sem.clone().try_acquire_owned() {
                            if let Some(next_slot) = ctx.tracker.try_claim_pending_or_steal(ctx.min_steal_slice, true, true) {
                                let c = Arc::clone(&ctx);
                                join_set.spawn(async move {
                                    run_worker_with_stealing(c, next_slot, Some(permit)).await
                                });
                                added_any = true;
                            } else {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    if added_any {
                        last_scale_at = now;
                        scale_probing = true;
                    }
                }
            }
        }
    }

    if let Some(err) = first_err {
        return Err(err);
    }
    // Sync durability once after all parallel workers flush buffers rather than N simultaneous fsyncs.
    let path = ctx.temp_path.clone();
    tokio::task::spawn_blocking(move || {
        if let Ok(file) = open_temp_writer(&path) {
            let _ = file.sync_data();
        }
    })
    .await
    .map_err(|e| DomainError::Storage(format!("final sync task panicked: {e}")))?;
    Ok(())
}

async fn run_worker_with_stealing(
    ctx: Arc<SegmentRunContext>,
    initial_slot: Arc<SegmentSlot>,
    _global_permit: Option<OwnedSemaphorePermit>,
) -> Result<(), DomainError> {
    let mut current = initial_slot;
    loop {
        run_single_slot(&ctx, &current).await?;
        if ctx.cancel.is_cancelled() || !ctx.use_ranges {
            return Ok(());
        }
        let allow_tail_steal = ctx.allow_more_work_steal.load(Ordering::Relaxed)
            || ctx.rate_limit_hits.load(Ordering::Relaxed) == 0;
        match ctx
            .tracker
            .try_claim_pending_or_steal(ctx.min_steal_slice, true, allow_tail_steal)
        {
            Some(stolen_slot) => current = stolen_slot,
            None => return Ok(()),
        }
    }
}

async fn run_single_slot(ctx: &SegmentRunContext, slot: &SegmentSlot) -> Result<(), DomainError> {
    let mut durable_downloaded = slot.downloaded_bytes.load(Ordering::Acquire);
    slot.live_bytes.store(durable_downloaded, Ordering::Release);
    if let Some(expected_len) = slot.expected_len() {
        if durable_downloaded >= expected_len {
            slot.set_status(SegmentStatus::Completed);
            return Ok(());
        }
    }

    slot.set_status(SegmentStatus::Downloading);

    let mut attempt = 0_u32;
    loop {
        if ctx.cancel.is_cancelled() {
            slot.set_status(SegmentStatus::Paused);
            return Ok(());
        }

        // For unknown-length non-range streams, restart from 0 cleanly on retry.
        if !ctx.use_ranges && slot.end_byte().is_none() && attempt > 0 {
            durable_downloaded = 0;
            slot.downloaded_bytes.store(0, Ordering::Release);
            slot.live_bytes.store(0, Ordering::Release);
        }

        let start = slot.start_byte.saturating_add(durable_downloaded);
        let range = if ctx.use_ranges || (durable_downloaded > 0 && slot.end_byte().is_some()) {
            Some((start, slot.end_byte()))
        } else {
            None
        };

        let (mirror_idx, mirror_url) = ctx.mirrors.acquire_best();
        let req_started = Instant::now();
        let result = stream_slot_once(ctx, slot, &mirror_url, range, &mut durable_downloaded).await;
        let elapsed = req_started.elapsed().as_secs_f64().max(0.01);

        match result {
            Ok(session_bytes) => {
                let bps = (session_bytes as f64 / elapsed) as u64;
                ctx.mirrors.release_success(mirror_idx, bps);
                slot.speed_bps.store(0, Ordering::Relaxed);
                if ctx.cancel.is_cancelled() {
                    slot.set_status(SegmentStatus::Paused);
                } else {
                    slot.set_status(SegmentStatus::Completed);
                }
                return Ok(());
            }
            Err(DomainError::RateLimited {
                retry_after_secs, ..
            }) if attempt < ctx.max_retries && !ctx.cancel.is_cancelled() => {
                ctx.rate_limit_hits.fetch_add(1, Ordering::Relaxed);
                ctx.mirrors
                    .release_failure(mirror_idx, retry_after_secs * 1000);
                ctx.tracker.total_retries.fetch_add(1, Ordering::Relaxed);
                attempt += 1;
                tokio::select! {
                    () = ctx.cancel.cancelled() => {
                        slot.set_status(SegmentStatus::Paused);
                        return Ok(());
                    }
                    () = tokio::time::sleep(Duration::from_secs(retry_after_secs.min(10))) => {}
                }
            }
            Err(err)
                if err.is_recoverable()
                    && attempt < ctx.max_retries
                    && !ctx.cancel.is_cancelled() =>
            {
                ctx.mirrors.release_failure(mirror_idx, 1500);
                ctx.tracker.total_retries.fetch_add(1, Ordering::Relaxed);
                attempt += 1;
                let backoff_ms = 250_u64.saturating_mul(1_u64 << (attempt - 1).min(4));
                tokio::select! {
                    () = ctx.cancel.cancelled() => {
                        slot.set_status(SegmentStatus::Paused);
                        return Ok(());
                    }
                    () = tokio::time::sleep(Duration::from_millis(backoff_ms)) => {}
                }
            }
            Err(err) => {
                ctx.mirrors.release_failure(mirror_idx, 5000);
                slot.speed_bps.store(0, Ordering::Relaxed);
                slot.set_status(SegmentStatus::Failed);
                return Err(err);
            }
        }
    }
}

async fn stream_slot_once(
    ctx: &SegmentRunContext,
    slot: &SegmentSlot,
    url: &Url,
    range: Option<(u64, Option<u64>)>,
    durable_downloaded: &mut u64,
) -> Result<u64, DomainError> {
    let resp = ctx
        .http
        .fetch_stream(url, range, ctx.if_range.as_deref(), &ctx.custom_headers)
        .await?;

    let file = open_temp_writer(&ctx.temp_path)?;
    let start_offset = slot.start_byte.saturating_add(*durable_downloaded);
    let mut writer = AsyncPositionalWriter::new(file, start_offset, ctx.disk_buffer_bytes);
    let mut live_downloaded = *durable_downloaded;
    slot.live_bytes.store(live_downloaded, Ordering::Release);

    let mut stream = resp.bytes_stream();
    let session_start = Instant::now();
    let mut session_bytes = 0_u64;
    let mut window_bytes = 0_u64;
    let mut window_start = Instant::now();

    loop {
        let next_chunk = tokio::select! {
            () = ctx.cancel.cancelled() => {
                let _ = writer.flush_and_sync(slot, &ctx.tracker, durable_downloaded, true).await;
                return Ok(session_bytes);
            }
            item = stream.next() => item,
        };

        let Some(chunk_res) = next_chunk else {
            break;
        };

        let chunk = chunk_res.map_err(|e| DomainError::RecoverableNetwork(e.to_string()))?;
        if chunk.is_empty() {
            continue;
        }

        // Re-read dynamic end bound on every chunk in case another worker stole a trailing slice.
        let expected_len = slot.expected_len();
        let write_slice = if let Some(exp) = expected_len {
            let remaining = exp.saturating_sub(live_downloaded) as usize;
            if remaining == 0 {
                break;
            }
            &chunk[..chunk.len().min(remaining)]
        } else {
            &chunk[..]
        };

        ctx.limiter.acquire(write_slice.len(), &ctx.cancel).await;
        if ctx.cancel.is_cancelled() {
            let _ = writer
                .flush_and_sync(slot, &ctx.tracker, durable_downloaded, true)
                .await;
            return Ok(session_bytes);
        }

        writer
            .write_chunk(write_slice, slot, &ctx.tracker, durable_downloaded)
            .await?;

        let n = write_slice.len() as u64;
        live_downloaded = live_downloaded.saturating_add(n);
        session_bytes = session_bytes.saturating_add(n);
        window_bytes = window_bytes.saturating_add(n);
        slot.live_bytes.store(live_downloaded, Ordering::Release);

        let w_elapsed = window_start.elapsed();
        if w_elapsed >= Duration::from_millis(180) {
            let bps = ((window_bytes as f64) / w_elapsed.as_secs_f64()) as u64;
            let prev = slot.speed_bps.load(Ordering::Relaxed);
            let ema = if prev == 0 { bps } else { (prev + bps) / 2 };
            slot.speed_bps.store(ema, Ordering::Relaxed);
            window_bytes = 0;
            window_start = Instant::now();
        }

        if let Some(exp) = slot.expected_len() {
            if live_downloaded >= exp {
                break;
            }
        }
    }

    writer
        .flush_and_sync(slot, &ctx.tracker, durable_downloaded, false)
        .await?;

    if let Some(exp) = slot.expected_len() {
        if *durable_downloaded < exp && !ctx.cancel.is_cancelled() {
            return Err(DomainError::RecoverableNetwork(format!(
                "segment {} truncated at {}/{} bytes",
                slot.segment_index, *durable_downloaded, exp
            )));
        }
    }

    let _ = session_start;
    Ok(session_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_segments_and_adaptive_connection_profiles() {
        let id = DownloadId::new();

        // Unknown total size -> 1 open-ended segment.
        let unknown = plan_segments(id, None, true, 4, 512 * 1024);
        assert_eq!(unknown.len(), 1);
        assert_eq!(unknown[0].start_byte, 0);
        assert_eq!(unknown[0].end_byte, None);

        // Zero-byte file -> 0 segments.
        assert!(plan_segments(id, Some(0), true, 4, 512 * 1024).is_empty());

        // No range support -> 1 full segment.
        let no_range = plan_segments(id, Some(10_000_000), false, 4, 512 * 1024);
        assert_eq!(no_range.len(), 1);
        assert_eq!(no_range[0].start_byte, 0);
        assert_eq!(no_range[0].end_byte, Some(9_999_999));

        // Non-multiple size splits cleanly across 4 segments covering every byte.
        let multi = plan_segments(id, Some(10_003), true, 4, 1024);
        assert_eq!(multi.len(), 4);
        assert_eq!(multi[0].start_byte, 0);
        assert_eq!(multi[3].end_byte, Some(10_002));
        let total_covered: u64 = multi.iter().filter_map(|s| s.expected_len()).sum();
        assert_eq!(total_covered, 10_003);
        for pair in multi.windows(2) {
            assert_eq!(pair[0].end_byte.unwrap() + 1, pair[1].start_byte);
        }

        // Clamps above MAX_SEGMENTS (32) cleanly.
        let capped = plan_segments(id, Some(64 * 1024 * 1024), true, 64, 512 * 1024);
        assert_eq!(capped.len(), MAX_SEGMENTS as usize);

        // Experimental initial connection size brackets (Balanced auto mode)
        assert_eq!(
            recommended_initial_connections(
                Some(3 * 1024 * 1024),
                true,
                16,
                512 * 1024,
                PerformanceProfile::Balanced,
                true,
                None
            ),
            1
        );
        assert_eq!(
            recommended_initial_connections(
                Some(20 * 1024 * 1024),
                true,
                16,
                512 * 1024,
                PerformanceProfile::Balanced,
                true,
                None
            ),
            4
        );
        assert_eq!(
            recommended_initial_connections(
                Some(200 * 1024 * 1024),
                true,
                16,
                512 * 1024,
                PerformanceProfile::Balanced,
                true,
                None
            ),
            8
        );
        assert_eq!(
            recommended_initial_connections(
                Some(1024 * 1024 * 1024),
                true,
                16,
                512 * 1024,
                PerformanceProfile::Balanced,
                true,
                None
            ),
            12
        );
        assert_eq!(
            recommended_initial_connections(
                Some(3 * 1024 * 1024 * 1024),
                true,
                16,
                512 * 1024,
                PerformanceProfile::Balanced,
                true,
                None
            ),
            16
        );
    }

    #[tokio::test]
    async fn work_stealing_splits_largest_active_segment() {
        let id = DownloadId::new();
        let segs = plan_segments(id, Some(4 * 1024 * 1024), true, 2, 512 * 1024);
        let tracker = SegmentProgressTracker::new(&segs);
        {
            let slots = tracker.slots.lock().unwrap().clone();
            slots[0].set_status(SegmentStatus::Completed);
            slots[0]
                .downloaded_bytes
                .store(2 * 1024 * 1024, Ordering::Relaxed);
            slots[0]
                .live_bytes
                .store(2 * 1024 * 1024, Ordering::Relaxed);
            slots[1].set_status(SegmentStatus::Downloading);
            slots[1].downloaded_bytes.store(0, Ordering::Relaxed);
            slots[1].live_bytes.store(0, Ordering::Relaxed);
        }

        let stolen = tracker.try_steal_tail(MIN_WORK_STEAL_SLICE).await.unwrap();
        let snap = tracker.snapshot_segments().await;
        assert_eq!(snap.len(), 3);
        assert_eq!(snap[1].end_byte.unwrap() + 1, stolen.start_byte);
        assert_eq!(stolen.end_byte(), Some(4 * 1024 * 1024 - 1));
    }
}
