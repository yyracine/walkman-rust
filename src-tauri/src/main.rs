#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_dialog::DialogExt;

fn free_port() -> u16 {
    for port in 8765..8800 {
        if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
            return port;
        }
    }
    8765
}

fn data_dir(app: &tauri::AppHandle) -> PathBuf {
    app.path()
        .app_local_data_dir()
        .unwrap_or_else(|_| PathBuf::from("data"))
}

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

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![pick_music_dir])
        .setup(|app| {
            let handle = app.handle().clone();
            let port = free_port();
            let web = web_dir(&handle);
            let data = data_dir(&handle);
            let music = saved_music_dir(&handle);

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
