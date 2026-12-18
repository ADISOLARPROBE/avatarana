pub mod bencode;
pub mod metainfo;

use crate::bencode::{decode, BValue};
use crate::metainfo::{
    parse_magnet_uri, parse_torrent_bytes, safe_torrent_output_path, ParsedTorrent,
};
use avatarana_database::Database;
use avatarana_domain::{
    AddTorrentRequest, DomainError, DownloadEvent, TorrentJob, TorrentStatus,
    UpdateTorrentLimitsRequest,
};
use chrono::Utc;
use rand::Rng;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{broadcast, Mutex};
use tokio_util::sync::CancellationToken;
use url::Url;
use uuid::Uuid;

const BLOCK_SIZE: u32 = 16 * 1024;

#[derive(Clone)]
pub struct TorrentEngine {
    db: Database,
    events_tx: broadcast::Sender<DownloadEvent>,
    active: Arc<Mutex<HashMap<Uuid, CancellationToken>>>,
    parsed_cache: Arc<Mutex<HashMap<Uuid, ParsedTorrent>>>,
}

impl TorrentEngine {
    #[must_use]
    pub fn new(db: Database, events_tx: broadcast::Sender<DownloadEvent>) -> Self {
        Self {
            db,
            events_tx,
            active: Arc::new(Mutex::new(HashMap::new())),
            parsed_cache: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn add_torrent(
        &self,
        req: AddTorrentRequest,
        default_output_dir: &Path,
    ) -> Result<TorrentJob, DomainError> {
        let src = req.torrent_path_or_magnet.trim().to_string();
        let out_dir = req
            .output_dir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(Path::new)
            .unwrap_or(default_output_dir);

        let now = Utc::now();
        let id = Uuid::new_v4();

        if src.starts_with("magnet:") {
            let magnet = parse_magnet_uri(&src)?;
            let job = TorrentJob {
                id,
                info_hash: magnet.info_hash_hex,
                name: magnet.name,
                source_uri: src,
                output_dir: out_dir.to_string_lossy().to_string(),
                total_bytes: 0,
                downloaded_bytes: 0,
                uploaded_bytes: 0,
                download_speed_bps: 0,
                upload_speed_bps: 0,
                download_limit_bps: req.download_limit_bps.unwrap_or(0),
                upload_limit_bps: req.upload_limit_bps.unwrap_or(0),
                piece_count: 0,
                pieces_completed: 0,
                peers_connected: 0,
                trackers: magnet.trackers,
                files: vec![],
                sequential: req.sequential.unwrap_or(false),
                status: TorrentStatus::Paused,
                error_message: Some(
                    "Magnet metadata added; tracker announce requires a .torrent metainfo file or metadata peer".into(),
                ),
                created_at: now,
                updated_at: now,
            };
            self.db.upsert_torrent_job(&job).await?;
            return Ok(job);
        }

        let bytes = fs::read(&src).map_err(|e| {
            DomainError::Storage(format!("failed to read torrent file '{src}': {e}"))
        })?;
        let parsed = parse_torrent_bytes(&bytes)?;
        let job = TorrentJob {
            id,
            info_hash: parsed.info_hash_hex.clone(),
            name: parsed.name.clone(),
            source_uri: src,
            output_dir: out_dir.to_string_lossy().to_string(),
            total_bytes: parsed.total_bytes,
            downloaded_bytes: 0,
            uploaded_bytes: 0,
            download_speed_bps: 0,
            upload_speed_bps: 0,
            download_limit_bps: req.download_limit_bps.unwrap_or(0),
            upload_limit_bps: req.upload_limit_bps.unwrap_or(0),
            piece_count: parsed.piece_hashes.len() as u32,
            pieces_completed: 0,
            peers_connected: 0,
            trackers: parsed.trackers.clone(),
            files: parsed.files.clone(),
            sequential: req.sequential.unwrap_or(false),
            status: TorrentStatus::Queued,
            error_message: None,
            created_at: now,
            updated_at: now,
        };

        self.db.upsert_torrent_job(&job).await?;
        self.parsed_cache.lock().await.insert(id, parsed);
        self.spawn_torrent_task(id);
        Ok(job)
    }

    pub async fn pause_torrent(&self, id: Uuid) -> Result<TorrentJob, DomainError> {
        if let Some(cancel) = self.active.lock().await.get(&id).cloned() {
            cancel.cancel();
        }
        let mut job = self
            .db
            .get_torrent_job(id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("torrent {id} not found")))?;
        if job.status != TorrentStatus::Completed {
            job.status = TorrentStatus::Paused;
            job.download_speed_bps = 0;
            job.updated_at = Utc::now();
            self.db.upsert_torrent_job(&job).await?;
        }
        Ok(job)
    }

    pub async fn resume_torrent(&self, id: Uuid) -> Result<TorrentJob, DomainError> {
        let mut job = self
            .db
            .get_torrent_job(id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("torrent {id} not found")))?;
        if job.status == TorrentStatus::Completed {
            return Ok(job);
        }
        if !self.parsed_cache.lock().await.contains_key(&id)
            && !job.source_uri.starts_with("magnet:")
        {
            let bytes = fs::read(&job.source_uri).map_err(|e| {
                DomainError::Storage(format!("failed to re-read '{}': {e}", job.source_uri))
            })?;
            let parsed = parse_torrent_bytes(&bytes)?;
            self.parsed_cache.lock().await.insert(id, parsed);
        }
        job.status = TorrentStatus::Queued;
        job.error_message = None;
        job.updated_at = Utc::now();
        self.db.upsert_torrent_job(&job).await?;
        self.spawn_torrent_task(id);
        Ok(job)
    }

    pub async fn update_limits(
        &self,
        id: Uuid,
        req: UpdateTorrentLimitsRequest,
    ) -> Result<TorrentJob, DomainError> {
        let mut job = self
            .db
            .get_torrent_job(id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("torrent {id} not found")))?;
        if let Some(dl) = req.download_limit_bps {
            job.download_limit_bps = dl;
        }
        if let Some(ul) = req.upload_limit_bps {
            job.upload_limit_bps = ul;
        }
        if let Some(seq) = req.sequential {
            job.sequential = seq;
        }
        job.updated_at = Utc::now();
        self.db.upsert_torrent_job(&job).await?;
        Ok(job)
    }

    pub async fn remove_torrent(&self, id: Uuid) -> Result<(), DomainError> {
        if let Some(cancel) = self.active.lock().await.remove(&id) {
            cancel.cancel();
        }
        self.parsed_cache.lock().await.remove(&id);
        self.db.delete_torrent_job(id).await
    }

    fn spawn_torrent_task(&self, id: Uuid) {
        let engine = self.clone();
        tokio::spawn(async move {
            let cancel = CancellationToken::new();
            {
                let mut active = engine.active.lock().await;
                if active.contains_key(&id) {
                    return;
                }
                active.insert(id, cancel.clone());
            }

            let res = engine.run_torrent(id, cancel.clone()).await;
            engine.active.lock().await.remove(&id);

            if let Err(err) = res {
                if !cancel.is_cancelled() {
                    if let Ok(Some(mut job)) = engine.db.get_torrent_job(id).await {
                        job.status = TorrentStatus::Failed;
                        job.error_message = Some(err.to_string());
                        job.download_speed_bps = 0;
                        job.updated_at = Utc::now();
                        let _ = engine.db.upsert_torrent_job(&job).await;
                    }
                }
            }
        });
    }

    async fn run_torrent(&self, id: Uuid, cancel: CancellationToken) -> Result<(), DomainError> {
        let mut job = self
            .db
            .get_torrent_job(id)
            .await?
            .ok_or_else(|| DomainError::NotFound(format!("torrent {id} not found")))?;

        let parsed = self
            .parsed_cache
            .lock()
            .await
            .get(&id)
            .cloned()
            .ok_or_else(|| {
                DomainError::Validation("parsed torrent metadata unavailable for job".into())
            })?;

        job.status = TorrentStatus::Downloading;
        job.updated_at = Utc::now();
        self.db.upsert_torrent_job(&job).await?;

        let peer_id = generate_peer_id();
        let peers = announce_http_trackers(&parsed, &peer_id).await?;
        if peers.is_empty() {
            return Err(DomainError::RecoverableNetwork(
                "no peers returned by torrent trackers".into(),
            ));
        }

        // Preallocate output files safely inside job.output_dir
        let out_dir = PathBuf::from(&job.output_dir);
        for f in &parsed.files {
            let full = safe_torrent_output_path(&out_dir, &f.path)?;
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| DomainError::Storage(format!("mkdir failed: {e}")))?;
            }
            let file = OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&full)
                .map_err(|e| DomainError::Storage(format!("open torrent file failed: {e}")))?;
            file.set_len(f.length)
                .map_err(|e| DomainError::Storage(format!("set_len failed: {e}")))?;
        }

        let mut completed_pieces = vec![false; parsed.piece_hashes.len()];
        let mut last_err: Option<DomainError> = None;

        for peer_addr in peers {
            if cancel.is_cancelled() {
                return Ok(());
            }
            if completed_pieces.iter().all(|&c| c) {
                break;
            }
            job.peers_connected = 1;
            let _ = self.db.upsert_torrent_job(&job).await;

            match download_from_peer(
                peer_addr,
                &parsed,
                peer_id,
                &out_dir,
                &mut completed_pieces,
                &mut job,
                &self.db,
                &self.events_tx,
                &cancel,
            )
            .await
            {
                Ok(()) => {}
                Err(e) => {
                    last_err = Some(e);
                }
            }
        }

        if cancel.is_cancelled() {
            return Ok(());
        }

        if completed_pieces.iter().all(|&c| c) {
            job.status = TorrentStatus::Completed;
            job.download_speed_bps = 0;
            job.peers_connected = 0;
            job.pieces_completed = parsed.piece_hashes.len() as u32;
            job.downloaded_bytes = parsed.total_bytes;
            job.updated_at = Utc::now();
            self.db.upsert_torrent_job(&job).await?;
            let _ = self.events_tx.send(DownloadEvent::TorrentProgress {
                torrent_id: job.id,
                downloaded_bytes: job.downloaded_bytes,
                total_bytes: job.total_bytes,
                download_speed_bps: 0,
                pieces_completed: job.pieces_completed,
                piece_count: job.piece_count,
                peers_connected: 0,
                status: job.status,
            });
            Ok(())
        } else {
            Err(last_err.unwrap_or_else(|| {
                DomainError::RecoverableNetwork("unable to download all pieces from peers".into())
            }))
        }
    }
}

fn generate_peer_id() -> [u8; 20] {
    let mut id = *b"-AV0010-000000000000";
    let mut rng = rand::thread_rng();
    for b in &mut id[8..] {
        *b = rng.gen_range(b'0'..=b'9');
    }
    id
}

async fn announce_http_trackers(
    parsed: &ParsedTorrent,
    peer_id: &[u8; 20],
) -> Result<Vec<SocketAddr>, DomainError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| DomainError::Internal(e.to_string()))?;

    let encoded_hash = pct_encode_bytes(&parsed.info_hash);
    let encoded_peer = pct_encode_bytes(peer_id);
    let mut peers = Vec::new();

    for tracker in &parsed.trackers {
        if !tracker.starts_with("http://") && !tracker.starts_with("https://") {
            continue;
        }
        let Ok(mut url) = Url::parse(tracker) else {
            continue;
        };
        let sep = if url.query().is_some() { "&" } else { "?" };
        let full = format!(
            "{url}{sep}info_hash={encoded_hash}&peer_id={encoded_peer}&port=6881&uploaded=0&downloaded=0&left={}&compact=1&event=started",
            parsed.total_bytes
        );
        url = Url::parse(&full).map_err(|e| DomainError::Validation(e.to_string()))?;

        if let Ok(resp) = client.get(url).send().await {
            if let Ok(body) = resp.bytes().await {
                if let Ok(val) = decode(&body) {
                    if let Some(dict) = val.as_dict() {
                        if let Some(p_val) = dict.get(b"peers".as_slice()) {
                            parse_tracker_peers(p_val, &mut peers);
                        }
                    }
                }
            }
        }
        if !peers.is_empty() {
            break;
        }
    }

    Ok(peers)
}

fn parse_tracker_peers(val: &BValue, out: &mut Vec<SocketAddr>) {
    if let Some(compact) = val.as_bytes() {
        for chunk in compact.chunks_exact(6) {
            let ip = Ipv4Addr::new(chunk[0], chunk[1], chunk[2], chunk[3]);
            let port = u16::from_be_bytes([chunk[4], chunk[5]]);
            if port > 0 {
                out.push(SocketAddr::new(IpAddr::V4(ip), port));
            }
        }
    } else if let Some(list) = val.as_list() {
        for item in list {
            if let Some(d) = item.as_dict() {
                if let (Some(ip_s), Some(port_i)) = (
                    d.get(b"ip".as_slice()).and_then(BValue::as_str),
                    d.get(b"port".as_slice()).and_then(BValue::as_int),
                ) {
                    if let (Ok(ip), Ok(port)) = (ip_s.parse::<IpAddr>(), u16::try_from(port_i)) {
                        out.push(SocketAddr::new(ip, port));
                    }
                }
            }
        }
    }
}

fn pct_encode_bytes(bytes: &[u8]) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(bytes.len() * 3);
    for &b in bytes {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
async fn download_from_peer(
    addr: SocketAddr,
    parsed: &ParsedTorrent,
    peer_id: [u8; 20],
    output_dir: &Path,
    completed_pieces: &mut [bool],
    job: &mut TorrentJob,
    db: &Database,
    events_tx: &broadcast::Sender<DownloadEvent>,
    cancel: &CancellationToken,
) -> Result<(), DomainError> {
    let mut stream = tokio::time::timeout(Duration::from_secs(10), TcpStream::connect(addr))
        .await
        .map_err(|_| DomainError::RecoverableNetwork(format!("peer connect timeout {addr}")))?
        .map_err(|e| DomainError::RecoverableNetwork(format!("peer connect {addr}: {e}")))?;

    // BEP 3 Handshake: 19 + "BitTorrent protocol" + 8 zero bytes + info_hash + peer_id
    let mut hs = Vec::with_capacity(68);
    hs.push(19);
    hs.extend_from_slice(b"BitTorrent protocol");
    hs.extend_from_slice(&[0u8; 8]);
    hs.extend_from_slice(&parsed.info_hash);
    hs.extend_from_slice(&peer_id);
    stream
        .write_all(&hs)
        .await
        .map_err(|e| DomainError::RecoverableNetwork(e.to_string()))?;

    let mut peer_hs = [0u8; 68];
    stream
        .read_exact(&mut peer_hs)
        .await
        .map_err(|e| DomainError::RecoverableNetwork(format!("peer handshake failed: {e}")))?;
    if &peer_hs[1..20] != b"BitTorrent protocol" || peer_hs[28..48] != parsed.info_hash {
        return Err(DomainError::Validation(
            "peer handshake info_hash mismatch".into(),
        ));
    }

    // Send interested (len=1, id=2)
    stream
        .write_all(&[0, 0, 0, 1, 2])
        .await
        .map_err(|e| DomainError::RecoverableNetwork(e.to_string()))?;

    let mut choked = true;
    let total_pieces = parsed.piece_hashes.len();
    let mut peer_has = vec![false; total_pieces];
    let started_at = Instant::now();

    // Wait for bitfield / unchoke
    while choked {
        if cancel.is_cancelled() {
            return Ok(());
        }
        let Some((msg_id, payload)) = read_peer_msg(&mut stream).await? else {
            continue;
        };
        match msg_id {
            1 => choked = false, // unchoke
            4 if payload.len() == 4 => {
                let idx =
                    u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
                if idx < peer_has.len() {
                    peer_has[idx] = true;
                }
            }
            5 => {
                for (byte_i, &b) in payload.iter().enumerate() {
                    for bit in 0..8 {
                        let idx = byte_i * 8 + bit;
                        if idx < peer_has.len() && (b & (1 << (7 - bit))) != 0 {
                            peer_has[idx] = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    for (piece_idx, done) in completed_pieces.iter_mut().enumerate() {
        if *done || cancel.is_cancelled() {
            continue;
        }
        if !peer_has.is_empty() && !peer_has[piece_idx] {
            continue;
        }

        let piece_len = piece_byte_len(parsed, piece_idx);
        let mut piece_buf = vec![0u8; piece_len];
        let mut offset = 0_u32;

        while (offset as usize) < piece_len {
            if cancel.is_cancelled() {
                return Ok(());
            }
            let req_len = BLOCK_SIZE.min((piece_len as u32) - offset);
            let mut req_msg = Vec::with_capacity(17);
            req_msg.extend_from_slice(&13_u32.to_be_bytes());
            req_msg.push(6); // request
            req_msg.extend_from_slice(&(piece_idx as u32).to_be_bytes());
            req_msg.extend_from_slice(&offset.to_be_bytes());
            req_msg.extend_from_slice(&req_len.to_be_bytes());
            stream
                .write_all(&req_msg)
                .await
                .map_err(|e| DomainError::RecoverableNetwork(e.to_string()))?;

            // Read until matching piece block arrives
            loop {
                let Some((msg_id, payload)) = read_peer_msg(&mut stream).await? else {
                    continue;
                };
                if msg_id == 7 && payload.len() >= 8 {
                    let p_idx = u32::from_be_bytes([payload[0], payload[1], payload[2], payload[3]])
                        as usize;
                    let begin = u32::from_be_bytes([payload[4], payload[5], payload[6], payload[7]])
                        as usize;
                    let block = &payload[8..];
                    if p_idx == piece_idx && begin + block.len() <= piece_buf.len() {
                        piece_buf[begin..begin + block.len()].copy_from_slice(block);
                        if job.download_limit_bps > 0 {
                            let sleep_s = block.len() as f64 / job.download_limit_bps as f64;
                            tokio::time::sleep(Duration::from_secs_f64(sleep_s.min(0.5))).await;
                        }
                        break;
                    }
                }
            }
            offset += req_len;
        }

        // Verify SHA-1 piece hash before committing to disk!
        let mut hasher = Sha1::new();
        hasher.update(&piece_buf);
        let digest: [u8; 20] = hasher.finalize().into();
        if digest != parsed.piece_hashes[piece_idx] {
            return Err(DomainError::VerificationFailed(format!(
                "torrent piece #{piece_idx} SHA-1 verification failed"
            )));
        }

        write_piece_to_files(parsed, output_dir, piece_idx, &piece_buf)?;
        *done = true;

        job.pieces_completed += 1;
        job.downloaded_bytes = job.downloaded_bytes.saturating_add(piece_buf.len() as u64);
        let elapsed = started_at.elapsed().as_secs_f64().max(0.05);
        job.download_speed_bps = (job.downloaded_bytes as f64 / elapsed) as u64;
        job.updated_at = Utc::now();
        db.upsert_torrent_job(job).await?;
        let _ = events_tx.send(DownloadEvent::TorrentProgress {
            torrent_id: job.id,
            downloaded_bytes: job.downloaded_bytes,
            total_bytes: job.total_bytes,
            download_speed_bps: job.download_speed_bps,
            pieces_completed: job.pieces_completed,
            piece_count: job.piece_count,
            peers_connected: job.peers_connected,
            status: job.status,
        });
    }

    Ok(())
}

async fn read_peer_msg(stream: &mut TcpStream) -> Result<Option<(u8, Vec<u8>)>, DomainError> {
    let mut len_buf = [0u8; 4];
    stream
        .read_exact(&mut len_buf)
        .await
        .map_err(|e| DomainError::RecoverableNetwork(format!("peer read error: {e}")))?;
    let len = u32::from_be_bytes(len_buf) as usize;
    if len == 0 {
        return Ok(None); // keep-alive
    }
    if len > 2 * 1024 * 1024 {
        return Err(DomainError::Security("oversized peer wire message".into()));
    }
    let mut body = vec![0u8; len];
    stream
        .read_exact(&mut body)
        .await
        .map_err(|e| DomainError::RecoverableNetwork(format!("peer payload error: {e}")))?;
    let id = body[0];
    Ok(Some((id, body[1..].to_vec())))
}

fn piece_byte_len(parsed: &ParsedTorrent, piece_idx: usize) -> usize {
    let start = (piece_idx as u64) * parsed.piece_length;
    let remaining = parsed.total_bytes.saturating_sub(start);
    remaining.min(parsed.piece_length) as usize
}

fn write_piece_to_files(
    parsed: &ParsedTorrent,
    output_dir: &Path,
    piece_idx: usize,
    data: &[u8],
) -> Result<(), DomainError> {
    let global_start = (piece_idx as u64) * parsed.piece_length;
    let global_end = global_start + data.len() as u64;

    for f in &parsed.files {
        let f_start = f.offset;
        let f_end = f.offset + f.length;
        if global_end <= f_start || global_start >= f_end {
            continue;
        }
        let overlap_start = global_start.max(f_start);
        let overlap_end = global_end.min(f_end);
        let data_slice_start = (overlap_start - global_start) as usize;
        let data_slice_end = (overlap_end - global_start) as usize;
        let file_offset = overlap_start - f_start;

        let path = safe_torrent_output_path(output_dir, &f.path)?;
        let mut file = OpenOptions::new()
            .write(true)
            .open(&path)
            .map_err(|e| DomainError::Storage(format!("open '{}' failed: {e}", path.display())))?;
        file.seek(SeekFrom::Start(file_offset))
            .map_err(|e| DomainError::Storage(format!("seek failed: {e}")))?;
        file.write_all(&data[data_slice_start..data_slice_end])
            .map_err(|e| DomainError::Storage(format!("write failed: {e}")))?;
        file.flush()
            .map_err(|e| DomainError::Storage(format!("flush failed: {e}")))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bencode::BValue;
    use axum::routing::get;
    use axum::Router;
    use std::collections::BTreeMap;
    use tempfile::tempdir;
    use tokio::net::TcpListener;

    fn build_test_torrent(announce: &str, name: &str, payload: &[u8], piece_len: usize) -> Vec<u8> {
        let mut pieces = Vec::new();
        for chunk in payload.chunks(piece_len) {
            let mut h = Sha1::new();
            h.update(chunk);
            pieces.extend_from_slice(&h.finalize());
        }
        let mut info = BTreeMap::new();
        info.insert(b"length".to_vec(), BValue::Int(payload.len() as i64));
        info.insert(b"name".to_vec(), BValue::Bytes(name.as_bytes().to_vec()));
        info.insert(b"piece length".to_vec(), BValue::Int(piece_len as i64));
        info.insert(b"pieces".to_vec(), BValue::Bytes(pieces));

        let mut root = BTreeMap::new();
        root.insert(
            b"announce".to_vec(),
            BValue::Bytes(announce.as_bytes().to_vec()),
        );
        root.insert(b"info".to_vec(), BValue::Dict(info));
        BValue::Dict(root).encode()
    }

    #[test]
    fn rejects_path_traversal_in_torrent_metadata() {
        let mut file_entry = BTreeMap::new();
        file_entry.insert(b"length".to_vec(), BValue::Int(10));
        file_entry.insert(
            b"path".to_vec(),
            BValue::List(vec![
                BValue::Bytes(b"..".to_vec()),
                BValue::Bytes(b"evil.exe".to_vec()),
            ]),
        );

        let mut info = BTreeMap::new();
        info.insert(b"name".to_vec(), BValue::Bytes(b"pkg".to_vec()));
        info.insert(b"piece length".to_vec(), BValue::Int(16384));
        info.insert(b"pieces".to_vec(), BValue::Bytes(vec![0u8; 20]));
        info.insert(
            b"files".to_vec(),
            BValue::List(vec![BValue::Dict(file_entry)]),
        );

        let mut root = BTreeMap::new();
        root.insert(b"info".to_vec(), BValue::Dict(info));
        let bytes = BValue::Dict(root).encode();

        assert!(parse_torrent_bytes(&bytes).is_err());
    }

    #[tokio::test]
    async fn downloads_and_verifies_multi_piece_torrent_over_tracker_and_peer_wire() {
        let payload: Vec<u8> = (0..40_000).map(|i| (i % 241) as u8).collect();
        let piece_len = 16_384;

        // Start local TCP seeder peer
        let peer_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let peer_addr = peer_listener.local_addr().unwrap();

        let announce_url = format!("http://127.0.0.1:{}/announce", 0);
        let temp = tempdir().unwrap();
        let torrent_bytes = build_test_torrent(&announce_url, "sample.bin", &payload, piece_len);
        let parsed = parse_torrent_bytes(&torrent_bytes).unwrap();
        let info_hash = parsed.info_hash;

        // Start mock HTTP tracker returning compact peer_addr
        let mut compact = Vec::new();
        if let IpAddr::V4(v4) = peer_addr.ip() {
            compact.extend_from_slice(&v4.octets());
            compact.extend_from_slice(&peer_addr.port().to_be_bytes());
        }
        let mut tracker_dict = BTreeMap::new();
        tracker_dict.insert(b"interval".to_vec(), BValue::Int(60));
        tracker_dict.insert(b"peers".to_vec(), BValue::Bytes(compact));
        let tracker_body = BValue::Dict(tracker_dict).encode();

        let tracker_router = Router::new().route(
            "/announce",
            get(move || {
                let body = tracker_body.clone();
                async move { body }
            }),
        );
        let tracker_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tracker_addr = tracker_listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(tracker_listener, tracker_router).await.unwrap();
        });

        // Rebuild torrent bytes pointing to actual tracker_addr
        let real_announce = format!("http://{tracker_addr}/announce");
        let real_torrent = build_test_torrent(&real_announce, "sample.bin", &payload, piece_len);
        let real_parsed = parse_torrent_bytes(&real_torrent).unwrap();
        let real_info_hash = real_parsed.info_hash;
        assert_ne!(info_hash, [0u8; 20]);

        let seeder_payload = payload.clone();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = peer_listener.accept().await {
                let mut hs = [0u8; 68];
                sock.read_exact(&mut hs).await.unwrap();
                let mut reply = Vec::with_capacity(68);
                reply.push(19);
                reply.extend_from_slice(b"BitTorrent protocol");
                reply.extend_from_slice(&[0u8; 8]);
                reply.extend_from_slice(&real_info_hash);
                reply.extend_from_slice(b"-SEEDER0000000000000");
                sock.write_all(&reply).await.unwrap();

                // Bitfield (3 pieces -> 0b1110_0000)
                sock.write_all(&[0, 0, 0, 2, 5, 0b1110_0000]).await.unwrap();
                // Unchoke
                sock.write_all(&[0, 0, 0, 1, 1]).await.unwrap();

                while let Ok(Some((id, p))) = read_peer_msg(&mut sock).await {
                    if id == 6 && p.len() == 12 {
                        let idx = u32::from_be_bytes([p[0], p[1], p[2], p[3]]) as usize;
                        let begin = u32::from_be_bytes([p[4], p[5], p[6], p[7]]) as usize;
                        let len = u32::from_be_bytes([p[8], p[9], p[10], p[11]]) as usize;
                        let start = idx * piece_len + begin;
                        let slice = &seeder_payload[start..start + len];
                        let msg_len = (9 + slice.len()) as u32;
                        let mut out = Vec::with_capacity(4 + msg_len as usize);
                        out.extend_from_slice(&msg_len.to_be_bytes());
                        out.push(7);
                        out.extend_from_slice(&(idx as u32).to_be_bytes());
                        out.extend_from_slice(&(begin as u32).to_be_bytes());
                        out.extend_from_slice(slice);
                        sock.write_all(&out).await.unwrap();
                    }
                }
            }
        });

        let torrent_file = temp.path().join("sample.torrent");
        fs::write(&torrent_file, &real_torrent).unwrap();
        let out_dir = temp.path().join("out");
        fs::create_dir_all(&out_dir).unwrap();

        let db = Database::connect_in_memory(&out_dir).await.unwrap();
        let (tx, _) = broadcast::channel(64);
        let engine = TorrentEngine::new(db.clone(), tx);

        let job = engine
            .add_torrent(
                AddTorrentRequest {
                    torrent_path_or_magnet: torrent_file.to_string_lossy().into(),
                    output_dir: Some(out_dir.to_string_lossy().into()),
                    sequential: Some(true),
                    download_limit_bps: None,
                    upload_limit_bps: None,
                },
                &out_dir,
            )
            .await
            .unwrap();

        for _ in 0..80 {
            let cur = db.get_torrent_job(job.id).await.unwrap().unwrap();
            if cur.status == TorrentStatus::Completed || cur.status == TorrentStatus::Failed {
                assert_eq!(
                    cur.status,
                    TorrentStatus::Completed,
                    "err: {:?}",
                    cur.error_message
                );
                break;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }

        let final_job = db.get_torrent_job(job.id).await.unwrap().unwrap();
        assert_eq!(final_job.status, TorrentStatus::Completed);
        assert_eq!(final_job.pieces_completed, 3);
        assert_eq!(fs::read(out_dir.join("sample.bin")).unwrap(), payload);
    }
}
