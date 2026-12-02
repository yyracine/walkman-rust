# Walkman II

Lecteur de musique local, écrit en Rust. Un serveur HTTP embarqué scanne tes dossiers
musicaux et sert l'audio ; l'interface est écrite en Rust (Yew → WebAssembly) ; une
coquille Tauri 2 ouvre le tout dans une fenêtre de bureau. Les mêmes pages se lancent
depuis Chrome sur un téléphone Android, en Wi-Fi.

## Fonctionnalités

- Bibliothèque multi-dossiers, scannée au démarrage et à la demande, sans jamais écrire
  dans les dossiers de musique.
- Métadonnées lues avec `lofty` (titre, artiste, album, année, numéro de piste/disque,
  pochette intégrée).
- Lecture en streaming HTTP avec requêtes `Range` (seek instantané), volume, aléatoire,
  répétition, file d'attente.
- Vues Accueil, Albums, Artistes, Playlists, Réglages ; recherche globale.
- Trois designs sombres commutables, mémorisés : **Cassette Deck** (défaut),
  **Graphite**, **Aurora**.
- Reprise de la lecture (piste, position, volume, thème) sauvegardée côté serveur.
- Mode téléphone : URL LAN protégée par un token, affichée avec un QR code.
- Mode « Cet appareil » : import des fichiers dans le navigateur (OPFS) pour écouter
  hors-ligne, avec MediaSession (écran verrouillé).

## Architecture

```
crates/shared ── modèles serde partagés : Track, Library, Settings, PlayerState, Playlist
crates/core   ── scan des fichiers, extraction des tags et pochettes, état persistant
crates/server ── API Axum, streaming audio (206), service des fichiers de l'interface
crates/web    ── interface Yew compilée en WebAssembly (crates/web/pkg)
src-tauri     ── coquille Tauri 2 : démarre le serveur puis ouvre la fenêtre
```

Le point important : **l'interface ne lit jamais un fichier directement**. Elle demande
`/media/audio/{id}` au serveur et laisse la balise `<audio>` faire le travail. C'est ce qui
permet d'avoir le même code sur le PC (loopback) et sur le téléphone (LAN), et de seeker
proprement via les réponses `206 Partial Content`.

L'application de bureau démarre le serveur sur un port libre entre 8765 et 8800, puis
ouvre une fenêtre WebView2 sur `http://127.0.0.1:<port>`. Le serveur tourne donc dans le
même processus que la fenêtre ; fermer la fenêtre arrête tout.

Les données locales vivent dans un dossier de données (`data/` pour le serveur autonome,
`app_local_data_dir` pour l'application de bureau) :

| Fichier | Contenu |
| --- | --- |
| `settings.json` | dossiers musicaux, thème |
| `library.json` | index des pistes issue du dernier scan |
| `playlists.json` | playlists |
| `state.json` | piste et position en cours, volume, aléatoire, répétition |
| `covers/` | pochettes extraites, nommées `<album_id>.<ext>` |

Les dossiers musicaux sont ouverts en lecture seule. Un dossier peut en contenir un
autre : la déduplication se fait par chemin canonique.

## Prérequis

- Rust stable récent (édition 2021).
- Cible `wasm32-unknown-unknown` et `wasm-bindgen-cli` **0.2.130** (le crate
  `wasm-bindgen` est épinglé à cette version ; une version différente de la CLI casse
  le chargement du module).
- Tauri CLI 2 pour l'application de bureau, et WebView2 (fourni avec Windows 10/11).
- Bun uniquement pour les scripts de génération (`scripts/make-sample-music.ts`,
  `scripts/make-icons.ts`).

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130
cargo install tauri-cli --version "^2"
```

## Construire l'interface (WASM)

`crates/web/pkg` n'est pas versionné : il faut le produire avant de lancer le serveur.

```bash
cargo build --release --target wasm32-unknown-unknown -p walkman-web
wasm-bindgen --target web --out-dir crates/web/pkg --out-name walkman_web \
  --no-typescript target/wasm32-unknown-unknown/release/walkman-web.wasm
```

`index.html` charge `/pkg/walkman_web.js` ; le serveur sert `crates/web` comme racine
statique par défaut.

## Lancer le serveur

```bash
cargo run --release -p walkman-server -- --music-dir "D:/Musique" --port 8765
```

ou, après `cargo build --release -p walkman-server` :

```bash
./target/release/walkman-server.exe --music-dir "D:/Musique"
```

Options :

| Option | Rôle |
| --- | --- |
| `--music-dir <DIR>` | dossier ajouté à la bibliothèque puis scanné au démarrage |
| `--data-dir <DIR>` | cache, playlists et état (défaut : `./data`) |
| `--web-dir <DIR>` | interface compilée (défaut : `./crates/web`) |
| `--port <PORT>` | port d'écoute (défaut : `8765`) |
| `--lan` | écoute sur `0.0.0.0` et impose un token |
| `--token <TOKEN>` | token LAN imposé (sinon généré) |

Ensuite : <http://127.0.0.1:8765>. Les dossiers s'ajoutent depuis l'Accueil, section
« Dossiers musicaux ».

## Construire l'application de bureau

```bash
cd src-tauri
cargo tauri build --no-bundle
```

L'exécutable est écrit dans `src-tauri/target/release/walkman-desktop.exe` ; Tauri copie
l'interface dans `target/release/_up_/crates/web`. Un `cargo tauri build` complet produit
en plus un installeur NSIS.

Une copie de distribution prête à lancer est conservée dans `dist/desktop/`
(`walkman-desktop.exe` + `web/`, l'exe cherchant l'interface dans `web/` à côté de lui) :

```bash
cp src-tauri/target/release/walkman-desktop.exe dist/desktop/
cp crates/web/index.html crates/web/icon.svg crates/web/manifest.webmanifest dist/desktop/web/
rm -rf dist/desktop/web/pkg dist/desktop/web/styles
cp -r crates/web/pkg crates/web/styles dist/desktop/web/
```

## Téléphone (Xiaomi / Android) en Wi-Fi

1. Ajoute tes dossiers musicaux dans l'application sur le PC (ou passe `--music-dir`).
2. Sur le PC et le téléphone, connecte-toi au **même réseau Wi-Fi**.
3. Lance le serveur en mode LAN :

   ```bash
   cargo run --release -p walkman-server -- --lan --music-dir "D:/Musique" --port 8765
   ```

4. Au premier lancement, Windows demande l'autorisation du pare-feu : autorise sur les
   **réseaux privés** (port 8765).
5. Le terminal affiche une URL du type `http://192.168.1.24:8765/?t=<token>` et un QR
   code. Scanne-le avec l'appareil photo du Xiaomi, ou recopie l'URL dans Chrome.
6. Le token est mémorisé dans un cookie (7 jours) : les visites suivantes peuvent se
   faire sans `?t=`.
7. Dans Chrome : menu **⋮ → Ajouter à l'écran d'accueil** pour avoir l'icône Walkman II.
8. Pour la lecture écran verrouillé, laisse Chrome tourner : l'interface publie les
   métadonnées via MediaSession. Si HyperOS coupe le son en arrière-plan, mets Chrome en
   **Sans restriction** d'économie de batterie (Paramètres → Applications → Chrome →
   Économiseur de batterie).

### Ce que le mode PWA fait, et ne fait pas, aujourd'hui

- Ce qui fonctionne en Wi-Fi : toute l'interface, la bibliothèque du PC, la lecture, les
  playlists, le seek, les trois thèmes. L'icône ajoutée à l'écran d'accueil est un
  **raccourci** : le PC doit rester allumé et le serveur lancé.
- Il n'y a **pas encore de service worker** : l'application ne se lance donc pas
  hors-ligne et Chrome ne la propose pas comme PWA installable.
- Le mode « Cet appareil » (import OPFS) exige un **contexte sécurisé** (HTTPS ou
  `localhost`). Il fonctionne depuis `http://127.0.0.1` sur le PC, mais **pas** depuis
  `http://192.168.x.x` : sur le téléphone en Wi-Fi, l'import ne peut pas s'ouvrir. Pour
  l'essayer sur le téléphone il faudrait soit servir l'application en HTTPS, soit passer
  par `adb reverse tcp:8765 tcp:8765` puis ouvrir `http://localhost:8765` sur le
  téléphone (nécessite les platform-tools Android et le débogage USB).
- Le mode `--lan` n'est pas chiffré et donne accès à la navigation dans les dossiers du
  PC via `/api/browse` : à réserver à un réseau de confiance.

## API

| Route | Méthode | Rôle |
| --- | --- | --- |
| `/api/health` | GET | état du serveur |
| `/api/library` | GET | bibliothèque indexée |
| `/api/scan` | GET / POST | état du scan / relancer un scan (`{ "dirs": [...] }` optionnel) |
| `/api/settings` | GET / PUT | dossiers musicaux, thème |
| `/api/folders` | POST / DELETE | ajouter / retirer un dossier (`?path=`) |
| `/api/browse` | GET | navigation dans les dossiers du serveur (`?path=`) |
| `/api/state` | GET / PUT | reprise de lecture |
| `/api/playlists` | GET / POST | lister / créer |
| `/api/playlists/{id}` | PUT / DELETE | renommer / supprimer |
| `/api/playlists/{id}/tracks` | POST / DELETE | ajouter / retirer une piste |
| `/media/audio/{id}` | GET | flux audio, réponses `206` pour le seek |
| `/media/cover/{album}` | GET | pochette (fichier extrait ou SVG de secours) |

## Limites connues

- La lecture dépend des codecs du navigateur ou de WebView2 (MP3, AAC/M4A, WAV, FLAC,
  OGG/Opus selon la plateforme) ; le serveur ne transcode pas.
- Pas de suite de tests automatisés dans le dépôt.
- Pas de service worker, donc pas de PWA hors-ligne (voir plus haut).
- Pas d'application Android native : le téléphone passe par Chrome.

## Structure du dépôt

```
crates/shared/   modèles serde partagés
crates/core/     scan, tags, pochettes, stockage JSON
crates/server/   Axum : API, streaming, fichiers statiques
crates/web/      Yew + WASM (index.html, styles/, pkg/ généré)
src-tauri/       coquille de bureau Tauri 2
scripts/         génération des WAV d'exemple et de l'icône
sample-music/    trois pistes de test générées
screenshots/     captures des trois thèmes et du sélecteur de dossier
```
