//! Coquille de l'application : démarre le serveur embarqué sur la boucle
//! locale, puis ouvre l'interface dans une fenêtre (WebView2 sur Windows,
//! WebView Android dans l'APK).

use std::path::PathBuf;
use std::time::Duration;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
#[cfg(not(target_os = "android"))]
use std::sync::mpsc;
#[cfg(not(target_os = "android"))]
use tauri_plugin_dialog::DialogExt;

/// Sur Android, le port est fixe : la fenêtre ouvre `http://127.0.0.1:8765`.
const MOBILE_PORT: u16 = 8765;
/// Dossier musical proposé par défaut sur Android (« tous les fichiers »).
#[cfg(target_os = "android")]
const MOBILE_MUSIC: &str = "/storage/emulated/0/Music";

/// Interface compilée, embarquée dans l'APK : Android n'a pas de dossier
/// `crates/web` sur le disque, le serveur la sert depuis la mémoire.
#[cfg(target_os = "android")]
static WEB_ASSETS: include_dir::Dir<'static> =
    include_dir::include_dir!("$CARGO_MANIFEST_DIR/../crates/web");

#[cfg(not(target_os = "android"))]
fn free_port() -> u16 {
    for port in 8765..8800 {
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
    MOBILE_PORT
}

fn data_dir(app: &tauri::AppHandle) -> PathBuf {
    app.path()
        .app_local_data_dir()
        .unwrap_or_else(|_| PathBuf::from("data"))
}

#[cfg(not(target_os = "android"))]
fn web_dir(app: &tauri::AppHandle) -> PathBuf {
    if let Ok(resource) = app.path().resource_dir() {
        for candidate in [
            resource.join("_up_").join("crates").join("web"),
            resource.join("crates").join("web"),
            resource.join("web"),
        ] {
            if candidate.join("index.html").exists() {
                return candidate;
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("crates")
        .join("web")
}

#[cfg(target_os = "android")]
fn web_assets() -> &'static [walkman_server::Asset] {
    static ASSETS: std::sync::OnceLock<&'static [walkman_server::Asset]> =
        std::sync::OnceLock::new();
    ASSETS.get_or_init(|| {
        let mut list = Vec::new();
        collect(&WEB_ASSETS, &mut list);
        Box::leak(list.into_boxed_slice())
    })
}

#[cfg(target_os = "android")]
fn collect(dir: &'static include_dir::Dir<'static>, out: &mut Vec<walkman_server::Asset>) {
    for entry in dir.entries() {
        match entry {
            include_dir::DirEntry::Dir(sub) => collect(sub, out),
            include_dir::DirEntry::File(file) => {
                let path = file.path().to_string_lossy().replace('\\', "/");
                // Les sources Rust et le manifeste du crate web ne sont pas servis.
                if path.starts_with("src/") || path == "Cargo.toml" {
                    continue;
                }
                let mime = match path.rsplit('.').next().unwrap_or_default() {
                    "html" => "text/html; charset=utf-8",
                    "css" => "text/css; charset=utf-8",
                    "js" => "text/javascript; charset=utf-8",
                    "wasm" => "application/wasm",
                    "svg" => "image/svg+xml",
                    "png" => "image/png",
                    "webmanifest" => "application/manifest+json",
                    "json" => "application/json",
                    "ico" => "image/x-icon",
                    _ => "application/octet-stream",
                };
                out.push(walkman_server::Asset {
                    path: Box::leak(path.into_boxed_str()),
                    mime,
                    bytes: file.contents(),
                });
            }
        }
    }
}

#[cfg(not(target_os = "android"))]
fn saved_music_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    let path = data_dir(app).join("settings.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let dir = value.get("music_dir")?.as_str()?.to_string();
    if dir.is_empty() {
        None
    } else {
        Some(PathBuf::from(dir))
    }
}

#[cfg(not(target_os = "android"))]
fn start_music_dir(app: &tauri::AppHandle) -> Option<PathBuf> {
    saved_music_dir(app)
}

#[cfg(target_os = "android")]
fn start_music_dir(_app: &tauri::AppHandle) -> Option<PathBuf> {
    let dir = PathBuf::from(MOBILE_MUSIC);
    if dir.is_dir() {
        Some(dir)
    } else {
        None
    }
}

#[cfg(not(target_os = "android"))]
#[tauri::command]
async fn pick_music_dir(app: tauri::AppHandle) -> Option<String> {
    let (sender, receiver) = mpsc::channel();
    app.dialog().file().pick_folder(move |path| {
        let _ = sender.send(path);
    });
    let picked = receiver.recv().ok().flatten()?;
    picked
        .into_path()
        .ok()
        .map(|path| path.to_string_lossy().to_string())
}

/// Point d'entrée unique, appelé par `main.rs` sur le bureau et par
/// l'activité Android (`mobile_entry_point`).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());

    #[cfg(not(target_os = "android"))]
    let builder = builder.invoke_handler(tauri::generate_handler![pick_music_dir]);

    builder
        .setup(|app| {
            let handle = app.handle().clone();
            #[cfg(target_os = "android")]
            let port = MOBILE_PORT;
            #[cfg(not(target_os = "android"))]
            let port = free_port();
            #[cfg(target_os = "android")]
            let web = PathBuf::new();
            #[cfg(not(target_os = "android"))]
            let web = web_dir(&handle);
            #[cfg(target_os = "android")]
            let assets = Some(web_assets());
            #[cfg(not(target_os = "android"))]
            let assets = None;
            #[cfg(target_os = "android")]
            {
                // Ancienne interface recopiée sur le disque : plus utilisée.
                let _ = std::fs::remove_dir_all(data_dir(&handle).join("web"));
            }
            let data = data_dir(&handle);
            let music = start_music_dir(&handle);

            std::thread::spawn(move || {
                let options = walkman_server::Options {
                    music_dir: music,
                    data_dir: data,
                    web_dir: web,
                    port,
                    lan: false,
                    token: None,
                    https: false,
                    cert: None,
                    key: None,
                    quiet: true,
                    assets,
                };
                match tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => {
                        if let Err(error) = runtime.block_on(walkman_server::serve(options)) {
                            eprintln!("serveur : {error:#}");
                        }
                    }
                    Err(error) => eprintln!("runtime : {error:#}"),
                }
            });

            let url = format!("http://127.0.0.1:{port}");
            std::thread::spawn(move || {
                for _ in 0..150 {
                    if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                }
                let window_url = match url.parse() {
                    Ok(parsed) => WebviewUrl::External(parsed),
                    Err(error) => {
                        eprintln!("url : {error}");
                        return;
                    }
                };
                let main_thread_handle = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    let built = WebviewWindowBuilder::new(&main_thread_handle, "main", window_url)
                        .title("Walkman II")
                        .inner_size(1280.0, 840.0)
                        .min_inner_size(960.0, 640.0)
                        .build();
                    if let Err(error) = built {
                        eprintln!("fenêtre : {error}");
                    }
                });
            });

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Walkman II");
}
