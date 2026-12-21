mod mcp;

use avatarana_app::{AvataranaApp, AvataranaPaths};
use avatarana_domain::{
    AddDownloadRequest, AddTorrentRequest, ApiScope, CreateApiTokenRequest, CreateQueueRequest,
    DomainError, DownloadEvent, DownloadFilter, DownloadId, DownloadMediaRequest, DownloadStatus,
    InstallPluginRequest, PluginCapability, PluginManifest, ProbeMediaRequest, StartCrawlRequest,
};
use clap::{Parser, Subcommand};
use std::io::Write;
use std::path::PathBuf;
use std::str::FromStr;
use uuid::Uuid;

#[derive(Parser)]
#[command(
    name = "avatarana",
    version,
    about = "Avatarana open-source download manager CLI"
)]
struct Cli {
    /// Custom path to SQLite database file (also reads AVATARANA_DB env var).
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    /// Emit structured JSON output.
    #[arg(long, global = true)]
    json: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Add a new HTTP/HTTPS download.
    Add {
        url: String,
        #[arg(short, long)]
        output: Option<String>,
        #[arg(short = 'f', long)]
        filename: Option<String>,
        #[arg(short, long)]
        category: Option<String>,
        #[arg(short = 'n', long)]
        segments: Option<u32>,
        #[arg(long)]
        checksum: Option<String>,
        #[arg(long)]
        no_wait: bool,
    },
    /// List downloads.
    List {
        #[arg(long)]
        status: Option<String>,
    },
    /// Show detailed information and segment progress for a download.
    Show { id: String },
    /// Pause an active or queued download.
    Pause { id: String },
    /// Resume a paused download.
    Resume {
        id: String,
        #[arg(long)]
        no_wait: bool,
    },
    /// Cancel a download and remove temporary partial data.
    Cancel { id: String },
    /// Retry a failed or cancelled download.
    Retry {
        id: String,
        #[arg(long)]
        no_wait: bool,
    },
    /// Remove a download record (and optionally its output file).
    Remove {
        id: String,
        #[arg(long)]
        delete_file: bool,
    },
    /// Show aggregate application status.
    Status,
    /// Import URLs from a text file (one URL per line).
    Import {
        file: PathBuf,
        #[arg(short, long)]
        output: Option<String>,
        #[arg(long)]
        no_wait: bool,
    },
    /// Export download list as JSON.
    Export {
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Manage download queues and schedules.
    Queue {
        #[command(subcommand)]
        action: QueueCmd,
    },
    /// Probe and download supported media (Direct, HLS, DASH).
    Media {
        #[command(subcommand)]
        action: MediaCmd,
    },
    /// SSRF-protected website crawler for discovering downloadable resources.
    Crawl {
        #[command(subcommand)]
        action: CrawlCmd,
    },
    /// Isolated BitTorrent management.
    Torrent {
        #[command(subcommand)]
        action: TorrentCmd,
    },
    /// Manage Remote API bearer tokens.
    Token {
        #[command(subcommand)]
        action: TokenCmd,
    },
    /// Manage sandboxed WASM plugins.
    Plugin {
        #[command(subcommand)]
        action: PluginCmd,
    },
    /// Expand and optionally queue a batch URL pattern such as part-[001..020].zip.
    Batch {
        pattern: String,
        #[arg(long)]
        queue: bool,
    },
    /// Inspect files inside a remote HTTP ZIP archive without downloading the full file.
    ZipPeek { url: String },
    /// Probe or download files from a Hugging Face model repository (e.g. Qwen/Qwen3-8B).
    Hf {
        repo: String,
        #[arg(long)]
        mirror: Option<String>,
        #[arg(long)]
        token: Option<String>,
        #[arg(long)]
        filter: Option<String>,
        #[arg(long)]
        download: bool,
    },
    /// Start a JSON-RPC 2.0 MCP server over stdio for AI coding agents.
    Mcp,
}

#[derive(Subcommand)]
enum QueueCmd {
    List,
    Create {
        name: String,
        #[arg(long)]
        max_concurrent: Option<u32>,
        #[arg(long)]
        start: Option<String>,
        #[arg(long)]
        stop: Option<String>,
    },
    Start {
        id: String,
    },
    Stop {
        id: String,
    },
    Delete {
        id: String,
    },
}

#[derive(Subcommand)]
enum MediaCmd {
    Probe {
        url: String,
    },
    List,
    Download {
        asset_id: String,
        #[arg(long)]
        format_id: Option<String>,
        #[arg(short, long)]
        output: Option<String>,
    },
    /// Install external yt-dlp and ffmpeg binaries into Avatarana's tools directory.
    InstallTools,
}

#[derive(Subcommand)]
enum CrawlCmd {
    Start {
        url: String,
        #[arg(long, default_value_t = 2)]
        max_depth: u32,
        #[arg(long, default_value_t = 30)]
        max_pages: u32,
        #[arg(long)]
        ext: Vec<String>,
    },
    List,
    Show {
        id: String,
    },
    QueueAll {
        id: String,
    },
}

#[derive(Subcommand)]
enum TorrentCmd {
    Add {
        source: String,
        #[arg(short, long)]
        output: Option<String>,
        #[arg(long)]
        sequential: bool,
    },
    List,
    Pause {
        id: String,
    },
    Resume {
        id: String,
    },
    Remove {
        id: String,
    },
}

#[derive(Subcommand)]
enum TokenCmd {
    Create {
        name: String,
        #[arg(long)]
        read_only: bool,
    },
    List,
    Revoke {
        id: String,
    },
}

#[derive(Subcommand)]
enum PluginCmd {
    Install {
        name: String,
        wasm_path: PathBuf,
        #[arg(long, default_value = "0.1.0")]
        version: String,
    },
    List,
    Enable {
        id: String,
    },
    Disable {
        id: String,
    },
    RunHook {
        id: String,
        hook: String,
        #[arg(long, default_value_t = 0)]
        arg: i32,
    },
    Remove {
        id: String,
    },
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    if let Err(err) = run(cli).await {
        eprintln!("Error [{}]: {err}", err.code());
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> Result<(), DomainError> {
    let db_path = cli
        .db
        .or_else(|| std::env::var_os("AVATARANA_DB").map(PathBuf::from));
    let paths = AvataranaPaths::system_default(db_path);
    let app = AvataranaApp::open(paths).await?;

    match cli.command {
        Commands::Add {
            url,
            output,
            filename,
            category,
            segments,
            checksum,
            no_wait,
        } => {
            let dl = app
                .add_download(AddDownloadRequest {
                    url,
                    file_name: filename,
                    output_dir: output,
                    category_id: category,
                    requested_segments: segments,
                    expected_sha256: checksum,
                    start_immediately: Some(true),
                    ..Default::default()
                })
                .await?;
            if no_wait {
                print_value(&dl, cli.json, || {
                    println!(
                        "Queued {} ({})",
                        dl.id,
                        dl.file_name.as_deref().unwrap_or("pending")
                    );
                });
            } else {
                wait_for_download(&app, dl.id, cli.json).await?;
            }
        }
        Commands::List { status } => {
            let status_filter = status.as_deref().map(DownloadStatus::parse).transpose()?;
            let list = app
                .list_downloads(DownloadFilter {
                    status: status_filter,
                    ..Default::default()
                })
                .await?;
            print_value(&list, cli.json, || {
                if list.is_empty() {
                    println!("No downloads.");
                    return;
                }
                println!(
                    "{:<36}  {:<11}  {:>7}  {:>12}  FILE",
                    "ID", "STATUS", "PROG", "SIZE"
                );
                for d in &list {
                    let pct = match d.total_bytes {
                        Some(t) if t > 0 => {
                            format!("{:>5.1}%", (d.downloaded_bytes as f64 / t as f64) * 100.0)
                        }
                        _ => "   -- ".to_string(),
                    };
                    let size = d
                        .total_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| format_bytes(d.downloaded_bytes));
                    println!(
                        "{}  {:<11}  {:>7}  {:>12}  {}",
                        d.id,
                        d.status,
                        pct,
                        size,
                        d.file_name.as_deref().unwrap_or(&d.source_url)
                    );
                }
            });
        }
        Commands::Show { id } => {
            let dl_id = parse_id(&id)?;
            let detail = app.get_download(dl_id).await?;
            print_value(&detail, cli.json, || {
                let d = &detail.download;
                println!("ID:       {}", d.id);
                println!(
                    "File:     {}",
                    d.file_name.as_deref().unwrap_or("(pending)")
                );
                println!("Status:   {}", d.status);
                println!("URL:      {}", d.source_url);
                println!("Dir:      {}", d.output_dir);
                if let Some(ref op) = d.output_path {
                    println!("Output:   {op}");
                }
                println!(
                    "Progress: {} / {}",
                    format_bytes(d.downloaded_bytes),
                    d.total_bytes
                        .map(format_bytes)
                        .unwrap_or_else(|| "unknown".into())
                );
                println!("Segments: {}", detail.segments.len());
                for seg in &detail.segments {
                    println!(
                        "  #{} [{}..{}] {} ({:?})",
                        seg.segment_index,
                        seg.start_byte,
                        seg.end_byte.map_or("*".into(), |e| e.to_string()),
                        format_bytes(seg.downloaded_bytes),
                        seg.status
                    );
                }
                if let Some(ref err) = d.error_message {
                    println!("Error:    {err}");
                }
            });
        }
        Commands::Pause { id } => {
            let dl = app.pause_download(parse_id(&id)?).await?;
            print_value(&dl, cli.json, || println!("Paused {}", dl.id));
        }
        Commands::Resume { id, no_wait } => {
            let dl_id = parse_id(&id)?;
            let dl = app.resume_download(dl_id).await?;
            if no_wait {
                print_value(&dl, cli.json, || println!("Resumed {}", dl.id));
            } else {
                wait_for_download(&app, dl_id, cli.json).await?;
            }
        }
        Commands::Cancel { id } => {
            let dl = app.cancel_download(parse_id(&id)?).await?;
            print_value(&dl, cli.json, || println!("Cancelled {}", dl.id));
        }
        Commands::Retry { id, no_wait } => {
            let dl_id = parse_id(&id)?;
            let dl = app.retry_download(dl_id).await?;
            if no_wait {
                print_value(&dl, cli.json, || println!("Retrying {}", dl.id));
            } else {
                wait_for_download(&app, dl_id, cli.json).await?;
            }
        }
        Commands::Remove { id, delete_file } => {
            let dl_id = parse_id(&id)?;
            app.remove_download(dl_id, delete_file).await?;
            print_value(&serde_json::json!({"removed": dl_id}), cli.json, || {
                println!("Removed {dl_id}");
            });
        }
        Commands::Status => {
            let status = app.get_application_status().await?;
            print_value(&status, cli.json, || {
                println!("Total:     {}", status.total_downloads);
                println!("Active:    {}", status.active_downloads);
                println!("Queued:    {}", status.queued_downloads);
                println!("Paused:    {}", status.paused_downloads);
                println!("Completed: {}", status.completed_downloads);
                println!("Failed:    {}", status.failed_downloads);
                println!("Speed:     {}/s", format_bytes(status.total_speed_bps));
            });
        }
        Commands::Import {
            file,
            output,
            no_wait,
        } => {
            let text = std::fs::read_to_string(&file).map_err(|e| {
                DomainError::Storage(format!("failed to read '{}': {e}", file.display()))
            })?;
            let mut added = Vec::new();
            for line in text.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') {
                    continue;
                }
                let dl = app
                    .add_download(AddDownloadRequest {
                        url: trimmed.to_string(),
                        output_dir: output.clone(),
                        start_immediately: Some(true),
                        ..Default::default()
                    })
                    .await?;
                added.push(dl);
            }
            if !no_wait {
                for dl in &added {
                    wait_for_download(&app, dl.id, cli.json).await?;
                }
            } else {
                print_value(&added, cli.json, || {
                    println!("Imported {} downloads", added.len());
                });
            }
        }
        Commands::Export { output } => {
            let json = app.export_downloads_json().await?;
            if let Some(path) = output {
                std::fs::write(&path, &json).map_err(|e| {
                    DomainError::Storage(format!("failed writing '{}': {e}", path.display()))
                })?;
                println!("Exported to {}", path.display());
            } else {
                println!("{json}");
            }
        }
        Commands::Queue { action } => match action {
            QueueCmd::List => {
                let list = app.list_queues().await?;
                print_value(&list, cli.json, || {
                    for q in &list {
                        println!(
                            "{}  {}  enabled={}  max={}",
                            q.id, q.name, q.enabled, q.max_concurrent
                        );
                    }
                });
            }
            QueueCmd::Create {
                name,
                max_concurrent,
                start,
                stop,
            } => {
                let q = app
                    .create_queue(CreateQueueRequest {
                        name,
                        max_concurrent,
                        schedule_start: start,
                        schedule_stop: stop,
                        ordering_policy: None,
                        speed_limit_bps: None,
                    })
                    .await?;
                print_value(&q, cli.json, || {
                    println!("Created queue {} ({})", q.name, q.id)
                });
            }
            QueueCmd::Start { id } => {
                app.start_queue(&id).await?;
                println!("Started queue {id}");
            }
            QueueCmd::Stop { id } => {
                app.stop_queue(&id).await?;
                println!("Stopped queue {id}");
            }
            QueueCmd::Delete { id } => {
                app.delete_queue(&id).await?;
                println!("Deleted queue {id}");
            }
        },
        Commands::Media { action } => match action {
            MediaCmd::Probe { url } => {
                let asset = app
                    .probe_media(ProbeMediaRequest {
                        url,
                        source_page_url: None,
                    })
                    .await?;
                print_value(&asset, cli.json, || {
                    println!(
                        "Asset {} ({:?}, drm={}): {} formats",
                        asset.id,
                        asset.protocol,
                        asset.is_drm_protected,
                        asset.formats.len()
                    );
                    for f in &asset.formats {
                        println!("  {} -> {}", f.format_id, f.label);
                    }
                });
            }
            MediaCmd::List => {
                let list = app.list_media_assets().await?;
                print_value(&list, cli.json, || {
                    for a in &list {
                        println!("{}  {:?}  {}", a.id, a.protocol, a.media_url);
                    }
                });
            }
            MediaCmd::Download {
                asset_id,
                format_id,
                output,
            } => {
                let id = parse_uuid(&asset_id)?;
                let res = app
                    .download_media(DownloadMediaRequest {
                        asset_id: id,
                        format_id,
                        file_name: None,
                        output_dir: output,
                        clip_start: None,
                        clip_end: None,
                    })
                    .await?;
                if let Ok(dl_id) = DownloadId::from_str(res.trim()) {
                    wait_for_download(&app, dl_id, cli.json).await?;
                } else {
                    println!("Media saved: {res}");
                }
            }
            MediaCmd::InstallTools => {
                let res = app.install_external_media_tools().await?;
                print_value(&res, cli.json, || {
                    println!("External tools ready: {res}");
                });
            }
        },
        Commands::Crawl { action } => match action {
            CrawlCmd::Start {
                url,
                max_depth,
                max_pages,
                ext,
            } => {
                let job = app
                    .start_crawl(StartCrawlRequest {
                        root_url: url,
                        allowed_domains: None,
                        max_depth: Some(max_depth),
                        max_pages: Some(max_pages),
                        extensions: if ext.is_empty() { None } else { Some(ext) },
                        url_pattern: None,
                        crawl_delay_ms: None,
                        respect_robots: Some(true),
                    })
                    .await?;
                print_value(&job, cli.json, || {
                    println!(
                        "Crawl {} finished ({:?}): {} pages, {} resources",
                        job.id, job.status, job.pages_visited, job.resources_found
                    );
                });
            }
            CrawlCmd::List => {
                let jobs = app.list_crawl_jobs().await?;
                print_value(&jobs, cli.json, || {
                    for j in &jobs {
                        println!(
                            "{}  {:?}  {} ({} resources)",
                            j.id, j.status, j.root_url, j.resources_found
                        );
                    }
                });
            }
            CrawlCmd::Show { id } => {
                let det = app.get_crawl_detail(parse_uuid(&id)?).await?;
                print_value(&det, cli.json, || {
                    for u in &det.urls {
                        println!("[{}] {} -> {}", u.kind, u.status, u.raw_url);
                    }
                });
            }
            CrawlCmd::QueueAll { id } => {
                let dls = app.queue_crawl_urls(parse_uuid(&id)?, vec![]).await?;
                print_value(&dls, cli.json, || {
                    println!("Queued {} downloads", dls.len())
                });
            }
        },
        Commands::Torrent { action } => match action {
            TorrentCmd::Add {
                source,
                output,
                sequential,
            } => {
                let job = app
                    .add_torrent(AddTorrentRequest {
                        torrent_path_or_magnet: source,
                        output_dir: output,
                        sequential: Some(sequential),
                        download_limit_bps: None,
                        upload_limit_bps: None,
                    })
                    .await?;
                print_value(&job, cli.json, || {
                    println!("Added torrent {} ({})", job.name, job.id)
                });
            }
            TorrentCmd::List => {
                let list = app.list_torrents().await?;
                print_value(&list, cli.json, || {
                    for t in &list {
                        println!(
                            "{}  {:?}  {}/{} pieces  {}",
                            t.id, t.status, t.pieces_completed, t.piece_count, t.name
                        );
                    }
                });
            }
            TorrentCmd::Pause { id } => {
                let t = app.pause_torrent(parse_uuid(&id)?).await?;
                print_value(&t, cli.json, || println!("Paused torrent {}", t.id));
            }
            TorrentCmd::Resume { id } => {
                let t = app.resume_torrent(parse_uuid(&id)?).await?;
                print_value(&t, cli.json, || println!("Resumed torrent {}", t.id));
            }
            TorrentCmd::Remove { id } => {
                app.remove_torrent(parse_uuid(&id)?).await?;
                println!("Removed torrent {id}");
            }
        },
        Commands::Token { action } => match action {
            TokenCmd::Create { name, read_only } => {
                let scopes = if read_only {
                    vec![ApiScope::ReadDownloads, ApiScope::ReadEvents]
                } else {
                    vec![
                        ApiScope::ReadDownloads,
                        ApiScope::ManageDownloads,
                        ApiScope::ManageQueues,
                        ApiScope::ReadEvents,
                    ]
                };
                let created = app
                    .create_api_token(CreateApiTokenRequest {
                        name,
                        scopes,
                        expires_in_days: Some(90),
                    })
                    .await?;
                print_value(&created, cli.json, || {
                    println!(
                        "Token created (save now, shown once): {}",
                        created.plaintext_token
                    );
                });
            }
            TokenCmd::List => {
                let list = app.list_api_tokens().await?;
                print_value(&list, cli.json, || {
                    for t in &list {
                        println!(
                            "{}  {}*  revoked={}  {}",
                            t.id, t.token_prefix, t.revoked, t.name
                        );
                    }
                });
            }
            TokenCmd::Revoke { id } => {
                app.revoke_api_token(parse_uuid(&id)?).await?;
                println!("Revoked token {id}");
            }
        },
        Commands::Plugin { action } => match action {
            PluginCmd::Install {
                name,
                wasm_path,
                version,
            } => {
                let rec = app
                    .install_plugin(InstallPluginRequest {
                        manifest: PluginManifest {
                            name,
                            version,
                            api_version: 1,
                            description: "Installed via CLI".into(),
                            capabilities: vec![PluginCapability::HandleLifecycleEvents],
                        },
                        wasm_path: wasm_path.to_string_lossy().into(),
                    })
                    .await?;
                print_value(&rec, cli.json, || {
                    println!("Installed plugin {} ({})", rec.name, rec.id)
                });
            }
            PluginCmd::List => {
                let list = app.list_plugins().await?;
                print_value(&list, cli.json, || {
                    for p in &list {
                        println!(
                            "{}  enabled={}  v{}  {}",
                            p.id, p.enabled, p.version, p.name
                        );
                    }
                });
            }
            PluginCmd::Enable { id } => {
                let p = app.set_plugin_enabled(parse_uuid(&id)?, true).await?;
                print_value(&p, cli.json, || println!("Enabled plugin {}", p.name));
            }
            PluginCmd::Disable { id } => {
                let p = app.set_plugin_enabled(parse_uuid(&id)?, false).await?;
                print_value(&p, cli.json, || println!("Disabled plugin {}", p.name));
            }
            PluginCmd::RunHook { id, hook, arg } => {
                let res = app.run_plugin_hook(parse_uuid(&id)?, &hook, arg).await?;
                print_value(&res, cli.json, || {
                    println!("Hook '{}' returned {}", res.hook, res.output_code)
                });
            }
            PluginCmd::Remove { id } => {
                app.remove_plugin(parse_uuid(&id)?).await?;
                println!("Removed plugin {id}");
            }
        },
        Commands::Batch { pattern, queue } => {
            let urls = app.expand_batch_urls(&pattern)?;
            if queue {
                let dls = app.import_urls(urls).await?;
                print_value(&dls, cli.json, || {
                    println!("Queued {} batch download(s)", dls.len());
                });
            } else {
                print_value(&urls, cli.json, || {
                    for u in &urls {
                        println!("{u}");
                    }
                });
            }
        }
        Commands::ZipPeek { url } => {
            let res = app.peek_remote_zip(&url).await?;
            print_value(&res, cli.json, || {
                println!(
                    "Remote ZIP ({} bytes, {} entries):",
                    res.total_archive_bytes,
                    res.entries.len()
                );
                for e in &res.entries {
                    println!("  {:>10}  {}", e.uncompressed_size, e.name);
                }
            });
        }
        Commands::Hf {
            repo,
            mirror,
            token,
            filter,
            download,
        } => {
            let info = app.probe_huggingface_model(&repo, mirror, token).await?;
            let matched: Vec<_> = match filter {
                Some(ref pat) => {
                    let p = pat.to_ascii_lowercase();
                    info.files
                        .iter()
                        .filter(|f| f.path.to_ascii_lowercase().contains(&p))
                        .cloned()
                        .collect()
                }
                None => info.files.clone(),
            };
            if download {
                let dls = app.queue_huggingface_files(matched).await?;
                print_value(&dls, cli.json, || {
                    println!("Queued {} file(s) from {}", dls.len(), info.repo_id);
                });
            } else {
                print_value(&matched, cli.json, || {
                    println!("Model {} ({} file(s)):", info.repo_id, matched.len());
                    for f in &matched {
                        println!(
                            "  {:>12}  {}  sha256={}",
                            f.size,
                            f.path,
                            f.sha256.as_deref().unwrap_or("-")
                        );
                    }
                });
            }
        }
        Commands::Mcp => {
            mcp::run_mcp_stdio(&app).await?;
        }
    }
    Ok(())
}

fn parse_uuid(raw: &str) -> Result<Uuid, DomainError> {
    Uuid::parse_str(raw.trim())
        .map_err(|_| DomainError::Validation(format!("invalid UUID '{raw}'")))
}

async fn wait_for_download(
    app: &AvataranaApp,
    id: DownloadId,
    json_output: bool,
) -> Result<(), DomainError> {
    let mut rx = app.subscribe_events();
    let initial = app.get_download(id).await?;
    if initial.download.status == DownloadStatus::Completed {
        print_value(&initial.download, json_output, || {
            println!(
                "Completed: {}",
                initial.download.output_path.as_deref().unwrap_or("")
            );
        });
        return Ok(());
    }
    if initial.download.status == DownloadStatus::Failed {
        return Err(DomainError::Internal(
            initial
                .download
                .error_message
                .unwrap_or_else(|| "download failed".into()),
        ));
    }
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);

    loop {
        tokio::select! {
            _ = &mut ctrl_c => {
                if !json_output {
                    eprintln!("\nInterrupt received, pausing download cleanly...");
                }
                let paused = app.pause_download(id).await?;
                print_value(&paused, json_output, || {
                    println!("Paused {} at {} bytes", paused.id, paused.downloaded_bytes);
                });
                return Ok(());
            }
            ev = rx.recv() => {
                match ev {
                    Ok(DownloadEvent::Progress {
                        download_id,
                        downloaded_bytes,
                        total_bytes,
                        speed_bps,
                        eta_seconds,
                        active_segments,
                    }) if download_id == id => {
                        if !json_output {
                            let pct = total_bytes
                                .filter(|t| *t > 0)
                                .map(|t| format!("{:.1}%", (downloaded_bytes as f64 / t as f64) * 100.0))
                                .unwrap_or_else(|| "...".into());
                            let total_str = total_bytes.map(format_bytes).unwrap_or_else(|| "?".into());
                            let eta_str = eta_seconds.map(|s| format!("{s}s")).unwrap_or_else(|| "--".into());
                            eprint!(
                                "\r[{pct}] {} / {} | {}/s | ETA {eta_str} | {active_segments} segs   ",
                                format_bytes(downloaded_bytes),
                                total_str,
                                format_bytes(speed_bps)
                            );
                            let _ = std::io::stderr().flush();
                        }
                    }
                    Ok(DownloadEvent::Completed { download_id, output_path, total_bytes, sha256 }) if download_id == id => {
                        if !json_output {
                            eprintln!();
                        }
                        let detail = app.get_download(id).await?;
                        print_value(&detail.download, json_output, || {
                            println!("Completed: {output_path} ({}, sha256: {sha256})", format_bytes(total_bytes));
                        });
                        return Ok(());
                    }
                    Ok(DownloadEvent::Failed { download_id, error_code, error_message }) if download_id == id => {
                        if !json_output {
                            eprintln!();
                        }
                        return Err(DomainError::Internal(format!("[{error_code}] {error_message}")));
                    }
                    Ok(DownloadEvent::Cancelled { download_id }) if download_id == id => {
                        if !json_output {
                            eprintln!();
                        }
                        println!("Cancelled {id}");
                        return Ok(());
                    }
                    _ => {
                        let current = app.get_download(id).await?;
                        if current.download.status == DownloadStatus::Completed {
                            print_value(&current.download, json_output, || {
                                println!("Completed: {}", current.download.output_path.as_deref().unwrap_or(""));
                            });
                            return Ok(());
                        }
                        if current.download.status == DownloadStatus::Failed {
                            return Err(DomainError::Internal(
                                current.download.error_message.unwrap_or_else(|| "download failed".into()),
                            ));
                        }
                    }
                }
            }
        }
    }
}

fn parse_id(raw: &str) -> Result<DownloadId, DomainError> {
    DownloadId::from_str(raw.trim())
        .map_err(|_| DomainError::Validation(format!("invalid download ID '{raw}'")))
}

fn print_value<T: serde::Serialize>(value: &T, json: bool, text_printer: impl FnOnce()) {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(value).unwrap_or_else(|_| "{}".into())
        );
    } else {
        text_printer();
    }
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: &[&str] = &["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx + 1 < UNITS.len() {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}
