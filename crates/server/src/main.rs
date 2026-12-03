use std::path::PathBuf;

use walkman_server::{serve, Options};

const DEFAULT_PORT: u16 = 8765;

fn print_help() {
    println!(
        "Walkman II — serveur local\n\n\
         USAGE:\n    walkman-server [OPTIONS]\n\n\
         OPTIONS:\n\
         \x20   --music-dir <DIR>   Dossier musical scanné au démarrage\n\
         \x20   --data-dir <DIR>    Cache et playlists (défaut : ./data)\n\
         \x20   --web-dir <DIR>     Interface compilée (défaut : ./crates/web)\n\
         \x20   --port <PORT>       Port d'écoute (défaut : 8765)\n\
         \x20   --lan               Écoute sur le réseau local + token\n\
         \x20   --token <TOKEN>     Token LAN imposé (sinon généré)\n\
         \x20   --https             Sert en HTTPS (autorité locale générée)\n\
         \x20   --cert <PEM>        Certificat HTTPS fourni (avec --key)\n\
         \x20   --key <PEM>         Clé privée HTTPS fournie (avec --cert)\n\
         \x20   -h, --help          Cette aide"
    );
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::INFO)
        .with_target(false)
        .init();

    let mut options = Options {
        music_dir: None,
        data_dir: PathBuf::from("data"),
        web_dir: PathBuf::from("crates/web"),
        port: DEFAULT_PORT,
        lan: false,
        token: std::env::var("WALKMAN_TOKEN").ok(),
        https: false,
        cert: None,
        key: None,
        quiet: false,
        assets: None,
    };

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--music-dir" => options.music_dir = args.next().map(PathBuf::from),
            "--data-dir" => {
                if let Some(value) = args.next() {
                    options.data_dir = PathBuf::from(value);
                }
            }
            "--web-dir" => {
                if let Some(value) = args.next() {
                    options.web_dir = PathBuf::from(value);
                }
            }
            "--port" => {
                if let Some(value) = args.next() {
                    options.port = value.parse().unwrap_or(DEFAULT_PORT);
                }
            }
            "--lan" => options.lan = true,
            "--token" => options.token = args.next(),
            "--https" => options.https = true,
            "--cert" => options.cert = args.next().map(PathBuf::from),
            "--key" => options.key = args.next().map(PathBuf::from),
            "-h" | "--help" => {
                print_help();
                return Ok(());
            }
            _ => {}
        }
    }

    serve(options).await
}
