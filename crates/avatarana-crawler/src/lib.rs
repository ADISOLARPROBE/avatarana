use avatarana_database::Database;
use avatarana_domain::{
    CrawlJob, CrawlStatus, CrawlUrlRecord, DomainError, DownloadEvent, StartCrawlRequest,
};
use avatarana_security::{validate_download_url, validate_public_ip};
use chrono::Utc;
use reqwest::header::{ACCEPT, LOCATION};
use reqwest::{Client, Response};
use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;
use tokio::sync::broadcast;
use url::Url;
use uuid::Uuid;

const CRAWLER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Avatarana/0.1";

/// Static web-page boilerplate extensions that should neither be crawled as HTML pages
/// nor offered as user-facing file downloads unless explicitly requested in `extensions`.
const NON_PAGE_STATIC_EXTS: &[&str] = &[
    "css", "js", "mjs", "cjs", "map", "woff", "woff2", "ttf", "otf", "eot", "ico",
];

/// Default downloadable file extensions recognized when no custom extension filter is set.
const DEFAULT_DOWNLOADABLE_EXTS: &[&str] = &[
    // Documents
    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "epub", "csv", "txt", "rtf",
    // Archives & Disk Images
    "zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "zst", "iso", "img",
    // Programs & Packages
    "exe", "msi", "msix", "dmg", "pkg", "deb", "rpm", "appimage", "apk",
    // Video & Audio
    "mp4", "mkv", "webm", "mov", "avi", "m4v", "mp3", "flac", "wav", "m4a", "aac", "ogg", "opus",
    "m3u8", "mpd", // Images
    "png", "jpg", "jpeg", "webp", "gif", "svg", "avif",
];

#[derive(Debug, Clone, Copy, Default)]
pub struct CrawlPolicy {
    /// Production crawls MUST keep `false` so loopback/private/link-local targets are blocked.
    /// Set to `true` only in unit/integration tests targeting a local mock server.
    pub allow_private_ips: bool,
}

#[derive(Debug, Default, Clone)]
struct RobotsRules {
    disallowed_prefixes: Vec<String>,
    allowed_prefixes: Vec<String>,
    crawl_delay_ms: Option<u64>,
}

impl RobotsRules {
    fn parse(body: &str) -> Self {
        let mut rules = Self::default();
        let mut group_agents: Vec<String> = Vec::new();
        let mut in_rule_block = false;

        let group_matches = |agents: &[String]| -> bool {
            agents
                .iter()
                .any(|a| a == "*" || a.eq_ignore_ascii_case("avatarana"))
        };

        for raw_line in body.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((key, val)) = line.split_once(':') else {
                continue;
            };
            let k = key.trim().to_ascii_lowercase();
            let v = val.trim();
            match k.as_str() {
                "user-agent" => {
                    if in_rule_block {
                        group_agents.clear();
                        in_rule_block = false;
                    }
                    group_agents.push(v.to_string());
                }
                "disallow" => {
                    in_rule_block = true;
                    if group_matches(&group_agents) && !v.is_empty() {
                        rules.disallowed_prefixes.push(v.to_string());
                    }
                }
                "allow" => {
                    in_rule_block = true;
                    if group_matches(&group_agents) && !v.is_empty() {
                        rules.allowed_prefixes.push(v.to_string());
                    }
                }
                "crawl-delay" => {
                    in_rule_block = true;
                    if group_matches(&group_agents) {
                        if let Ok(secs) = v.parse::<f64>() {
                            if secs.is_finite() && secs >= 0.0 {
                                rules.crawl_delay_ms = Some((secs * 1000.0) as u64);
                            }
                        }
                    }
                }
                _ => {
                    in_rule_block = true;
                }
            }
        }
        rules
    }

    fn is_allowed(&self, url: &Url) -> bool {
        let path = url.path();
        let best_allow = self
            .allowed_prefixes
            .iter()
            .filter(|p| path.starts_with(p.as_str()))
            .map(String::len)
            .max()
            .unwrap_or(0);
        let best_disallow = self
            .disallowed_prefixes
            .iter()
            .filter(|p| path.starts_with(p.as_str()))
            .map(String::len)
            .max()
            .unwrap_or(0);
        best_allow >= best_disallow
    }
}

/// Validates URL scheme, resolves DNS, enforces public IP check (unless explicitly overridden
/// in tests), and follows up to 10 redirects re-validating every single hop against SSRF.
pub async fn ssrf_safe_get(
    client: &Client,
    initial_url: &Url,
    policy: CrawlPolicy,
) -> Result<(Url, Response), DomainError> {
    let mut current = validate_download_url(initial_url.as_str())?;

    for _hop in 0..=10 {
        verify_host_ssrf(&current, policy).await?;

        let resp = client
            .get(current.clone())
            .header(
                ACCEPT,
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            )
            .send()
            .await
            .map_err(|e| DomainError::RecoverableNetwork(e.to_string()))?;

        if resp.status().is_redirection() {
            let loc = resp
                .headers()
                .get(LOCATION)
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| {
                    DomainError::Validation("redirect missing Location header".into())
                })?;
            let next = current
                .join(loc)
                .map_err(|e| DomainError::Validation(format!("invalid redirect target: {e}")))?;
            current = validate_download_url(next.as_str())?;
            continue;
        }

        return Ok((current, resp));
    }

    Err(DomainError::Validation("too many redirects (>10)".into()))
}

async fn verify_host_ssrf(url: &Url, policy: CrawlPolicy) -> Result<(), DomainError> {
    if policy.allow_private_ips {
        return Ok(());
    }
    let host = url
        .host_str()
        .ok_or_else(|| DomainError::Validation("URL missing host".into()))?;
    let port = url.port_or_known_default().unwrap_or(80);

    if let Ok(ip) = host.trim_matches(['[', ']']).parse() {
        return validate_public_ip(ip);
    }

    let addrs = tokio::net::lookup_host((host, port)).await.map_err(|e| {
        DomainError::RecoverableNetwork(format!("DNS lookup failed for {host}: {e}"))
    })?;

    let mut count = 0;
    for sock in addrs {
        count += 1;
        validate_public_ip(sock.ip())?;
    }
    if count == 0 {
        return Err(DomainError::Validation(format!(
            "DNS returned no addresses for {host}"
        )));
    }
    Ok(())
}

/// Normalizes a URL for deduplication (strips fragment, lowercases scheme/host).
#[must_use]
pub fn normalize_url(url: &Url) -> String {
    let mut clone = url.clone();
    clone.set_fragment(None);
    if let Some(host) = clone.host_str().map(str::to_ascii_lowercase) {
        let _ = clone.set_host(Some(&host));
    }
    clone.to_string()
}

fn decode_basic_html_entities(raw: &str) -> String {
    raw.replace("&amp;", "&")
        .replace("&#38;", "&")
        .replace("&#x26;", "&")
}

fn resolve_document_base(page_url: &Url, html: &str) -> Url {
    let lower = html.to_ascii_lowercase();
    if let Some(base_pos) = lower.find("<base ") {
        let tail = &html[base_pos..];
        let tail_lower = &lower[base_pos..];
        if let Some(end_tag) = tail_lower.find('>') {
            let tag_slice = &tail[..end_tag];
            let tag_lower = &tail_lower[..end_tag];
            if let Some(href_pos) = tag_lower.find("href=") {
                let after = tag_slice[href_pos + 5..].trim_start();
                let val = match after.chars().next() {
                    Some('"') => after[1..].split('"').next(),
                    Some('\'') => after[1..].split('\'').next(),
                    _ => after.split_whitespace().next(),
                };
                if let Some(raw_base) = val {
                    let decoded = decode_basic_html_entities(raw_base.trim());
                    if let Ok(joined) = page_url.join(&decoded) {
                        if matches!(joined.scheme(), "http" | "https") {
                            return joined;
                        }
                    }
                }
            }
        }
    }
    page_url.clone()
}

/// Extracts candidate URLs from `href=`, `src=`, `data-src=`, `data-href=`, `poster=`, and `srcset=` in HTML.
#[must_use]
pub fn extract_html_links(page_url: &Url, html: &str) -> Vec<(Url, bool)> {
    let base = resolve_document_base(page_url, html);
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();

    for attr in ["href=", "src=", "data-src=", "data-href=", "poster="] {
        let is_media_src = attr != "href=" && attr != "data-href=";
        let mut search_idx = 0;
        while let Some(pos) = lower[search_idx..].find(attr) {
            let abs_pos = search_idx + pos;
            // Ensure attribute boundary (not e.g. `xhRef=` matching `href=`)
            if attr == "href=" || attr == "src=" {
                if let Some(prev) = html[..abs_pos].chars().next_back() {
                    if prev.is_ascii_alphanumeric() || prev == '-' || prev == '_' {
                        search_idx = abs_pos + attr.len();
                        continue;
                    }
                }
            }
            let val_start = abs_pos + attr.len();
            let rest = &html[val_start..];
            let trimmed = rest.trim_start();
            let quote = trimmed.chars().next();
            let extracted = match quote {
                Some('"') => trimmed[1..].split('"').next(),
                Some('\'') => trimmed[1..].split('\'').next(),
                _ => trimmed
                    .split(|c: char| c.is_whitespace() || c == '>')
                    .next(),
            };
            if let Some(raw_link) = extracted {
                push_candidate_link(&base, raw_link, is_media_src, &mut out);
            }
            search_idx = val_start;
        }
    }

    // Parse `srcset="url1 1x, url2 2x"`
    let mut search_idx = 0;
    while let Some(pos) = lower[search_idx..].find("srcset=") {
        let val_start = search_idx + pos + "srcset=".len();
        let rest = &html[val_start..];
        let trimmed = rest.trim_start();
        let quote = trimmed.chars().next();
        let extracted = match quote {
            Some('"') => trimmed[1..].split('"').next(),
            Some('\'') => trimmed[1..].split('\'').next(),
            _ => None,
        };
        if let Some(raw_srcset) = extracted {
            for entry in raw_srcset.split(',') {
                if let Some(first_token) = entry.split_whitespace().next() {
                    push_candidate_link(&base, first_token, true, &mut out);
                }
            }
        }
        search_idx = val_start;
    }

    out
}

fn push_candidate_link(base: &Url, raw_link: &str, is_media_src: bool, out: &mut Vec<(Url, bool)>) {
    let cleaned = decode_basic_html_entities(raw_link.trim());
    if cleaned.is_empty()
        || cleaned.starts_with('#')
        || cleaned.starts_with("javascript:")
        || cleaned.starts_with("mailto:")
        || cleaned.starts_with("tel:")
        || cleaned.starts_with("data:")
        || cleaned.starts_with("blob:")
    {
        return;
    }
    if let Ok(resolved) = base.join(&cleaned) {
        if matches!(resolved.scheme(), "http" | "https") {
            out.push((resolved, is_media_src));
        }
    }
}

fn extract_url_extension(url: &Url) -> Option<String> {
    if let Some(ext) = url
        .path_segments()
        .and_then(|mut s| s.next_back())
        .and_then(|seg| seg.rsplit_once('.'))
        .map(|(_, e)| e.to_ascii_lowercase())
        .filter(|e| !e.is_empty() && e.len() <= 10 && e.chars().all(|c| c.is_ascii_alphanumeric()))
    {
        return Some(ext);
    }

    // Check common download query parameters such as `?file=archive.zip` or `?filename=report.pdf`
    for (k, v) in url.query_pairs() {
        let key = k.to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "file" | "filename" | "name" | "download" | "attachment"
        ) {
            if let Some((_, ext)) = v.rsplit_once('.') {
                let lower = ext.to_ascii_lowercase();
                if !lower.is_empty()
                    && lower.len() <= 10
                    && lower.chars().all(|c| c.is_ascii_alphanumeric())
                {
                    return Some(lower);
                }
            }
        }
    }
    None
}

fn should_follow_as_html_page(url: &Url, is_media_src: bool) -> bool {
    if is_media_src {
        return false;
    }
    match extract_url_extension(url) {
        None => true,
        Some(ext) => {
            if NON_PAGE_STATIC_EXTS.contains(&ext.as_str())
                || DEFAULT_DOWNLOADABLE_EXTS.contains(&ext.as_str())
            {
                return false;
            }
            matches!(
                ext.as_str(),
                "html" | "htm" | "xhtml" | "php" | "asp" | "aspx" | "jsp" | "shtml"
            )
        }
    }
}

/// Executes a bounded, SSRF-protected crawl job and persists discovered pages & resources in SQLite.
pub async fn run_crawl(
    db: &Database,
    events_tx: Option<&broadcast::Sender<DownloadEvent>>,
    req: StartCrawlRequest,
    policy: CrawlPolicy,
) -> Result<CrawlJob, DomainError> {
    let root_url = validate_download_url(&req.root_url)?;
    verify_host_ssrf(&root_url, policy).await?;

    let root_host = root_url
        .host_str()
        .map(str::to_ascii_lowercase)
        .ok_or_else(|| DomainError::Validation("root URL missing host".into()))?;

    let allowed_domains: Vec<String> = match req.allowed_domains.filter(|d| !d.is_empty()) {
        Some(explicit) => explicit,
        None => {
            let bare = root_host
                .strip_prefix("www.")
                .unwrap_or(&root_host)
                .to_string();
            if bare != root_host {
                vec![bare, root_host]
            } else {
                vec![root_host]
            }
        }
    };
    let allowed_domains: Vec<String> = allowed_domains
        .into_iter()
        .map(|d| d.trim().to_ascii_lowercase())
        .filter(|d| !d.is_empty())
        .collect();

    let extensions: Vec<String> = req
        .extensions
        .unwrap_or_default()
        .into_iter()
        .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|e| !e.is_empty())
        .collect();

    let max_depth = req.max_depth.unwrap_or(2).min(6);
    let max_pages = req.max_pages.unwrap_or(30).clamp(1, 500);
    let crawl_delay_ms = req.crawl_delay_ms.unwrap_or(100).min(10_000);
    let respect_robots = req.respect_robots.unwrap_or(true);

    let now = Utc::now();
    let mut job = CrawlJob {
        id: Uuid::new_v4(),
        root_url: root_url.to_string(),
        allowed_domains: allowed_domains.clone(),
        max_depth,
        max_pages,
        extensions: extensions.clone(),
        url_pattern: req.url_pattern.clone(),
        crawl_delay_ms,
        respect_robots,
        status: CrawlStatus::Running,
        pages_visited: 0,
        resources_found: 0,
        error_message: None,
        created_at: now,
        updated_at: now,
    };
    db.insert_crawl_job(&job).await?;

    let client = Client::builder()
        .user_agent(CRAWLER_USER_AGENT)
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| DomainError::Internal(format!("crawler HTTP client init failed: {e}")))?;

    let mut robots_cache: HashMap<String, RobotsRules> = HashMap::new();
    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(Url, u32)> = VecDeque::new();
    queue.push_back((root_url.clone(), 0));
    visited.insert(normalize_url(&root_url));

    while let Some((current_url, depth)) = queue.pop_front() {
        if job.pages_visited >= max_pages {
            break;
        }
        if depth > 0 && !domain_allowed(&current_url, &allowed_domains) {
            continue;
        }

        if respect_robots {
            let origin = origin_key(&current_url);
            if !robots_cache.contains_key(&origin) {
                let rules = fetch_robots(&client, &current_url, policy).await;
                robots_cache.insert(origin.clone(), rules);
            }
            if let Some(rules) = robots_cache.get(&origin) {
                if !rules.is_allowed(&current_url) {
                    if depth == 0 {
                        job.error_message = Some(
                            "Blocked by site robots.txt rules. Uncheck 'Respect robots.txt' if you have permission to scan this page."
                                .into(),
                        );
                    }
                    continue;
                }
            }
        }

        if job.pages_visited > 0 && crawl_delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(crawl_delay_ms)).await;
        }

        match ssrf_safe_get(&client, &current_url, policy).await {
            Ok((final_url, resp)) => {
                let status = resp.status();
                let status_ok = status.is_success();
                if !status_ok {
                    if depth == 0 {
                        job.error_message = Some(format!(
                            "Target server returned HTTP {} ({})",
                            status.as_u16(),
                            status.canonical_reason().unwrap_or("request rejected")
                        ));
                    }
                    continue;
                }

                // If root redirected to a canonical host (e.g. shortlink or subdomain), include it for depth > 0 traversal.
                let mut active_domains = allowed_domains.clone();
                if depth == 0 {
                    if let Some(final_host) = final_url.host_str().map(str::to_ascii_lowercase) {
                        let bare = final_host
                            .strip_prefix("www.")
                            .unwrap_or(&final_host)
                            .to_string();
                        if !active_domains.contains(&bare) {
                            active_domains.push(bare);
                        }
                    }
                }

                let mime = resp
                    .headers()
                    .get(reqwest::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .map(|s| s.split(';').next().unwrap_or(s).trim().to_string());
                let content_len = resp
                    .headers()
                    .get(reqwest::header::CONTENT_LENGTH)
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.trim().parse::<u64>().ok());

                let mime_is_html = mime.as_deref().is_some_and(|m| {
                    m.eq_ignore_ascii_case("text/html")
                        || m.eq_ignore_ascii_case("application/xhtml+xml")
                });
                let mime_missing_or_text = mime
                    .as_deref()
                    .map(|m| m.is_empty() || m.eq_ignore_ascii_case("text/plain"))
                    .unwrap_or(true);

                if mime_is_html
                    || (mime_missing_or_text && extract_url_extension(&final_url).is_none())
                {
                    let body = resp.text().await.unwrap_or_default();
                    let sniffed_html = mime_is_html || {
                        let trimmed = body.trim_start();
                        trimmed.len() >= 5
                            && (trimmed[..trimmed.len().min(64)]
                                .to_ascii_lowercase()
                                .contains("<html")
                                || trimmed[..trimmed.len().min(64)]
                                    .to_ascii_lowercase()
                                    .contains("<!doctype html"))
                    };

                    if sniffed_html {
                        job.pages_visited += 1;
                        let links = extract_html_links(&final_url, &body);

                        for (link_url, is_src) in links {
                            let norm = normalize_url(&link_url);
                            if !visited.insert(norm.clone()) {
                                continue;
                            }

                            let same_domain = domain_allowed(&link_url, &active_domains);
                            if is_resource_candidate(
                                &link_url,
                                is_src,
                                &extensions,
                                job.url_pattern.as_deref(),
                            ) {
                                // Respect robots.txt on same-origin resources when enabled.
                                if respect_robots && same_domain {
                                    let origin = origin_key(&link_url);
                                    if !robots_cache.contains_key(&origin) {
                                        let r = fetch_robots(&client, &link_url, policy).await;
                                        robots_cache.insert(origin.clone(), r);
                                    }
                                    if let Some(rules) = robots_cache.get(&origin) {
                                        if !rules.is_allowed(&link_url) {
                                            continue;
                                        }
                                    }
                                }
                                let rec = CrawlUrlRecord {
                                    id: Uuid::new_v4(),
                                    crawl_job_id: job.id,
                                    normalized_url: norm,
                                    raw_url: link_url.to_string(),
                                    depth: depth + 1,
                                    kind: "resource".into(),
                                    mime_type: None,
                                    content_length: None,
                                    status: "discovered".into(),
                                    error_message: None,
                                    queued_download_id: None,
                                    created_at: Utc::now(),
                                };
                                db.upsert_crawl_url(&rec).await?;
                                job.resources_found += 1;
                            } else if depth < max_depth
                                && same_domain
                                && should_follow_as_html_page(&link_url, is_src)
                            {
                                queue.push_back((link_url, depth + 1));
                            }
                        }
                    }
                } else if is_resource_candidate(
                    &final_url,
                    true,
                    &extensions,
                    job.url_pattern.as_deref(),
                ) || depth == 0
                {
                    // Direct file URL supplied directly to crawler
                    let rec = CrawlUrlRecord {
                        id: Uuid::new_v4(),
                        crawl_job_id: job.id,
                        normalized_url: normalize_url(&final_url),
                        raw_url: final_url.to_string(),
                        depth,
                        kind: "resource".into(),
                        mime_type: mime,
                        content_length: content_len,
                        status: "discovered".into(),
                        error_message: None,
                        queued_download_id: None,
                        created_at: Utc::now(),
                    };
                    db.upsert_crawl_url(&rec).await?;
                    job.resources_found += 1;
                }
            }
            Err(err) => {
                if depth == 0 {
                    job.error_message = Some(err.to_string());
                }
                let rec = CrawlUrlRecord {
                    id: Uuid::new_v4(),
                    crawl_job_id: job.id,
                    normalized_url: normalize_url(&current_url),
                    raw_url: current_url.to_string(),
                    depth,
                    kind: "error".into(),
                    mime_type: None,
                    content_length: None,
                    status: "error".into(),
                    error_message: Some(err.to_string()),
                    queued_download_id: None,
                    created_at: Utc::now(),
                };
                let _ = db.upsert_crawl_url(&rec).await;
            }
        }

        job.updated_at = Utc::now();
        db.update_crawl_job(&job).await?;
        if let Some(tx) = events_tx {
            let _ = tx.send(DownloadEvent::CrawlerProgress {
                crawl_job_id: job.id,
                pages_visited: job.pages_visited,
                resources_found: job.resources_found,
                status: job.status,
            });
        }
    }

    job.status =
        if job.pages_visited == 0 && job.resources_found == 0 && job.error_message.is_some() {
            CrawlStatus::Failed
        } else {
            CrawlStatus::Completed
        };
    job.updated_at = Utc::now();
    db.update_crawl_job(&job).await?;
    if let Some(tx) = events_tx {
        let _ = tx.send(DownloadEvent::CrawlerProgress {
            crawl_job_id: job.id,
            pages_visited: job.pages_visited,
            resources_found: job.resources_found,
            status: job.status,
        });
    }
    Ok(job)
}

async fn fetch_robots(client: &Client, any_url: &Url, policy: CrawlPolicy) -> RobotsRules {
    let Ok(robots_url) = any_url.join("/robots.txt") else {
        return RobotsRules::default();
    };
    if let Ok((_, resp)) = ssrf_safe_get(client, &robots_url, policy).await {
        if resp.status().is_success() {
            if let Ok(body) = resp.text().await {
                return RobotsRules::parse(&body);
            }
        }
    }
    RobotsRules::default()
}

fn origin_key(url: &Url) -> String {
    format!(
        "{}://{}:{}",
        url.scheme(),
        url.host_str().unwrap_or(""),
        url.port_or_known_default().unwrap_or(80)
    )
}

fn domain_allowed(url: &Url, allowed_domains: &[String]) -> bool {
    let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
        return false;
    };
    allowed_domains
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

fn is_resource_candidate(
    url: &Url,
    _is_media_src: bool,
    extensions: &[String],
    pattern: Option<&str>,
) -> bool {
    if let Some(pat) = pattern.map(str::trim).filter(|s| !s.is_empty()) {
        if !url
            .as_str()
            .to_ascii_lowercase()
            .contains(&pat.to_ascii_lowercase())
        {
            return false;
        }
    }

    let ext = extract_url_extension(url);

    if !extensions.is_empty() {
        return ext.is_some_and(|e| extensions.iter().any(|want| want == &e));
    }

    let Some(e) = ext else {
        return false;
    };
    if NON_PAGE_STATIC_EXTS.contains(&e.as_str()) {
        return false;
    }
    DEFAULT_DOWNLOADABLE_EXTS.contains(&e.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::{header, StatusCode};
    use axum::response::{Html, Response};
    use axum::routing::get;
    use axum::Router;
    use std::path::PathBuf;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn blocks_ssrf_to_loopback_and_private_ips() {
        let db = Database::connect_in_memory(&PathBuf::from("C:/Downloads"))
            .await
            .unwrap();
        let res = run_crawl(
            &db,
            None,
            StartCrawlRequest {
                root_url: "http://127.0.0.1:8080/".into(),
                allowed_domains: None,
                max_depth: Some(1),
                max_pages: Some(5),
                extensions: None,
                url_pattern: None,
                crawl_delay_ms: Some(0),
                respect_robots: Some(false),
            },
            CrawlPolicy {
                allow_private_ips: false,
            },
        )
        .await;
        assert!(res.is_err());

        let priv_res = run_crawl(
            &db,
            None,
            StartCrawlRequest {
                root_url: "http://169.254.169.254/latest/meta-data/".into(),
                allowed_domains: None,
                max_depth: Some(1),
                max_pages: Some(5),
                extensions: None,
                url_pattern: None,
                crawl_delay_ms: Some(0),
                respect_robots: Some(false),
            },
            CrawlPolicy::default(),
        )
        .await;
        assert!(priv_res.is_err());
    }

    #[tokio::test]
    async fn crawls_html_respects_robots_and_filters_extensions() {
        let app = Router::new()
            .route(
                "/robots.txt",
                get(|| async { "User-agent: Googlebot\nUser-agent: *\nDisallow: /secret/\n" }),
            )
            .route(
                "/",
                get(|| async {
                    Html(
                        r#"<html><body>
                        <script src="/static/bundle.js"></script>
                        <link rel="stylesheet" href="/static/site.css" />
                        <a href="/files/manual.pdf">Manual</a>
                        <a href="/files/archive.zip">Archive</a>
                        <a href="/secret/hidden.pdf">Secret</a>
                        <a href="/sub">Subpage</a>
                        </body></html>"#,
                    )
                }),
            )
            .route(
                "/sub",
                get(|| async {
                    Html(r#"<html><body><a href="/files/extra.pdf">Extra</a></body></html>"#)
                }),
            )
            .route(
                "/secret/hidden.pdf",
                get(|| async {
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_TYPE, "application/pdf")
                        .body(axum::body::Body::from("secret"))
                        .unwrap()
                }),
            );

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let db = Database::connect_in_memory(&PathBuf::from("C:/Downloads"))
            .await
            .unwrap();
        let job = run_crawl(
            &db,
            None,
            StartCrawlRequest {
                root_url: format!("http://{addr}/"),
                allowed_domains: None,
                max_depth: Some(2),
                max_pages: Some(10),
                extensions: Some(vec!["pdf".into()]),
                url_pattern: None,
                crawl_delay_ms: Some(0),
                respect_robots: Some(true),
            },
            CrawlPolicy {
                allow_private_ips: true,
            },
        )
        .await
        .unwrap();

        assert_eq!(job.status, CrawlStatus::Completed);
        let urls = db.list_crawl_urls(job.id).await.unwrap();
        assert!(urls
            .iter()
            .any(|u| u.raw_url.ends_with("/files/manual.pdf")));
        assert!(urls.iter().any(|u| u.raw_url.ends_with("/files/extra.pdf")));
        assert!(!urls
            .iter()
            .any(|u| u.raw_url.ends_with("/files/archive.zip")));
        assert!(!urls
            .iter()
            .any(|u| u.raw_url.ends_with("/secret/hidden.pdf")));
    }

    #[test]
    fn extracts_cdn_resources_srcset_and_html_entities_without_js_css_noise() {
        let base = Url::parse("https://www.example.com/releases/index.html").unwrap();
        let html = r#"
            <html>
              <head>
                <link rel="stylesheet" href="/app.css">
                <script src="/vendor.js"></script>
              </head>
              <body>
                <a href="https://cdn.example-files.net/builds/setup.exe?dl=1&amp;arch=x64">Installer</a>
                <img srcset="/media/hero-1x.webp 1x, /media/hero-2x.webp 2x" />
                <video data-src="/videos/demo.mp4"></video>
              </body>
            </html>
        "#;
        let links = extract_html_links(&base, html);
        let resources: Vec<String> = links
            .into_iter()
            .filter(|(u, src)| is_resource_candidate(u, *src, &[], None))
            .map(|(u, _)| u.to_string())
            .collect();

        assert!(resources
            .contains(&"https://cdn.example-files.net/builds/setup.exe?dl=1&arch=x64".to_string()));
        assert!(resources.contains(&"https://www.example.com/media/hero-2x.webp".to_string()));
        assert!(resources.contains(&"https://www.example.com/videos/demo.mp4".to_string()));
        assert!(!resources
            .iter()
            .any(|r| r.ends_with(".js") || r.ends_with(".css")));
    }
}
