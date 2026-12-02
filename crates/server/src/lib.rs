pub mod api;
pub mod media;
pub mod tls;

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;

use axum::routing::{get, post, put};
use axum::Router;
use tower_http::cors::CorsLayer;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use walkman_core::store::Store;
use walkman_shared::{fnv1a, now_ms};

pub use api::AppState;

pub struct Options {
    pub music_dir: Option<PathBuf>,
    pub data_dir: PathBuf,
    pub web_dir: PathBuf,
    pub port: u16,
    pub lan: bool,
    pub token: Option<String>,
    pub https: bool,
    pub cert: Option<PathBuf>,
    pub key: Option<PathBuf>,
    pub quiet: bool,
}

pub fn build(state: AppState, web_dir: PathBuf) -> Router {
    Router::new()
        .route("/api/health", get(api::health))
        .route("/api/library", get(api::library))
        .route("/api/scan", get(api::scan_status).post(api::start_scan))
        .route("/api/settings", get(api::get_settings).put(api::put_settings))
        .route("/api/browse", get(api::browse))
        .route(
            "/api/folders",
            post(api::add_folder).delete(api::remove_folder),
        )
        .route("/api/state", get(api::get_state).put(api::put_state))
        .route("/api/playlists", get(api::list_playlists).post(api::create_playlist))
        .route(
            "/api/playlists/{id}",
            put(api::rename_playlist).delete(api::delete_playlist),
        )
        .route("/api/playlists/{id}/tracks", post(api::add_track).delete(api::remove_track))
        .route("/media/audio/{id}", get(media::audio))
        .route("/media/cover/{album}", get(media::cover))
        .fallback_service(ServeDir::new(web_dir).append_index_html_on_directories(true))
        .layer(axum::middleware::from_fn_with_state(state.clone(), api::guard))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Clé de comparaison d'un dossier : séparateurs unifiés, casse ignorée.
pub(crate) fn path_key(text: &str) -> String {
    text.trim()
        .trim_end_matches(['\\', '/'])
        .replace('\\', "/")
        .to_lowercase()
}

fn lan_ip() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    socket.local_addr().ok().map(|addr| addr.ip())
}

/// Démarre le serveur embarqué et rend la main quand il s'arrête.
pub async fn serve(options: Options) -> anyhow::Result<()> {
    if options.cert.is_some() != options.key.is_some() {
        anyhow::bail!(
            "--cert et --key vont ensemble : fournis les deux fichiers PEM, ou aucun des deux pour utiliser l'autorité locale"
        );
    }

    let store = Store::open(options.data_dir.clone())?;

    let mut settings = store.settings();
    if let Some(dir) = options.music_dir.clone() {
        let text = dir.to_string_lossy().to_string();
        if !settings
            .music_dirs
            .iter()
            .any(|existing| path_key(existing) == path_key(&text))
        {
            settings.music_dirs.push(text);
            let _ = store.put_settings(settings);
        }
    }
    let roots: Vec<PathBuf> = store
        .settings()
        .music_dirs
        .iter()
        .map(PathBuf::from)
        .filter(|path| path.is_dir())
        .collect();
    if !roots.is_empty() {
        tracing::info!("scan initial de {} dossier(s)", roots.len());
        store.start_scan(roots);
    }

    let token = if options.lan {
        Some(
            options
                .token
                .clone()
                .unwrap_or_else(|| fnv1a(&format!("{}-{}", now_ms(), std::process::id()))[..12].to_string()),
        )
    } else {
        None
    };

    let state = AppState {
        store: Arc::clone(&store),
        lan: options.lan,
        token: token.clone(),
        port: options.port,
    };

    let app = build(state, options.web_dir.clone());

    let ip = if options.lan {
        IpAddr::V4(Ipv4Addr::UNSPECIFIED)
    } else {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let addr = SocketAddr::new(ip, options.port);
    let detected_ip = if options.lan { lan_ip() } else { None };
    let tls = if options.https {
        Some(
            tls::prepare(
                &options.data_dir,
                detected_ip,
                options.cert.as_deref(),
                options.key.as_deref(),
            )
            .await?,
        )
    } else {
        None
    };
    let scheme = if tls.is_some() { "https" } else { "http" };

    if !options.quiet {
        println!();
        println!("  WALKMAN II · STEREO");
        println!("  local   {scheme}://127.0.0.1:{}", options.port);
        if let Some(ca) = tls.as_ref().and_then(|setup| setup.ca_path.as_ref()) {
            println!("  CA      {} (a installer sur le telephone)", ca.display());
        }
        if let (true, Some(token)) = (options.lan, token.as_deref()) {
            if let Some(lan) = detected_ip {
                let url = format!("{scheme}://{lan}:{}/?t={token}", options.port);
                println!("  reseau  {url}");
                println!("  token   {token}");
                if let Ok(code) = qrcode::QrCode::new(url.as_bytes()) {
                    let art = code
                        .render::<qrcode::render::unicode::Dense1x2>()
                        .quiet_zone(true)
                        .build();
                    println!("{art}");
                }
            } else {
                println!("  reseau  (aucune adresse LAN détectée)");
            }
        }
        println!("  stop    Ctrl+C");
        println!();
    }

    if let Some(setup) = tls {
        axum_server::bind_rustls(addr, setup.config)
            .serve(app.into_make_service())
            .await?;
    } else {
        let listener = tokio::net::TcpListener::bind(addr).await?;
        axum::serve(listener, app).await?;
    }
    Ok(())
}
