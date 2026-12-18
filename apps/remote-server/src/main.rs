use avatarana_database::Database;
use avatarana_engine::DownloadEngine;
use avatarana_remote::{serve, RemoteConfig};
use clap::Parser;
use directories::{ProjectDirs, UserDirs};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(
    name = "avatarana-remote-server",
    version,
    about = "Optional authenticated HTTP/SSE remote control server for Avatarana (loopback-only by default)"
)]
struct Args {
    /// Address to bind (default: 127.0.0.1:8787). Non-loopback binds require --allow-remote-bind.
    #[arg(long, default_value = "127.0.0.1:8787")]
    bind: SocketAddr,

    /// Explicitly acknowledge exposing the authenticated API beyond loopback.
    #[arg(long)]
    allow_remote_bind: bool,

    /// Custom path to SQLite database file.
    #[arg(long)]
    db: Option<PathBuf>,

    /// Maximum requests per minute per API token.
    #[arg(long, default_value_t = 120)]
    rate_limit: usize,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args = Args::parse();
    if !args.bind.ip().is_loopback() && !args.allow_remote_bind {
        eprintln!(
            "Refusing to bind non-loopback address {} without --allow-remote-bind (use TLS/VPN when exposing remotely).",
            args.bind
        );
        std::process::exit(1);
    }

    let proj = ProjectDirs::from("org", "avatarana", "Avatarana");
    let data_dir = proj
        .as_ref()
        .map(|p| p.data_local_dir().to_path_buf())
        .unwrap_or_else(|| PathBuf::from(".avatarana"));
    let db_path = args.db.unwrap_or_else(|| data_dir.join("avatarana.db"));
    let default_dir = UserDirs::new()
        .and_then(|u| u.download_dir().map(Path::to_path_buf))
        .map(|d| d.join("Avatarana"))
        .unwrap_or_else(|| PathBuf::from("Downloads").join("Avatarana"));

    let db = Database::connect(&db_path, &default_dir).await.unwrap();
    let engine = DownloadEngine::new(db.clone()).await.unwrap();
    engine.recover_on_startup().await.unwrap();
    engine.spawn_queue_scheduler();

    println!("Avatarana remote API listening on http://{}", args.bind);
    if let Err(err) = serve(
        db,
        engine,
        RemoteConfig {
            bind_addr: args.bind,
            rate_limit_per_minute: args.rate_limit,
        },
    )
    .await
    {
        eprintln!("Remote server failed: {err}");
        std::process::exit(1);
    }
}
