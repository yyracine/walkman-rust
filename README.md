# Walkman II

Lecteur de musique local, écrit en Rust. Un serveur HTTP embarqué scanne tes dossiers
musicaux et sert l'audio ; l'interface est écrite en Rust (Yew → WebAssembly) ; une
coquille Tauri 2 ouvre le tout dans une fenêtre de bureau ; sur Android, la même
coquille (Tauri 2 mobile) embarque le serveur dans l'APK et affiche l'interface dans
une WebView. La PWA reste disponible pour écouter la bibliothèque du PC en Wi-Fi.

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
- PWA installable : manifeste, service worker (coque hors-ligne) et option HTTPS avec
  autorité locale pour que le téléphone fasse confiance au serveur.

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
- Pour l'APK : JDK 17, Android SDK (`platforms;android-36`, `build-tools;37.0.0`) et
  NDK r27, avec `ANDROID_HOME` et `NDK_HOME` définis ; `D:\Applications\tauri-cli`
  dans le `PATH` pour que Gradle trouve `cargo tauri`.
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
statique par défaut. `sw.js` et `icons/` sont des fichiers statiques servis tels quels.
Les icônes PWA sont versionnées ; `bun scripts/make-pwa-icons.ts` les régénère.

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
| `--https` | sert en HTTPS avec une autorité locale générée dans `data/tls/` |
| `--cert <PEM>` | certificat HTTPS fourni (exige `--key`) |
| `--key <PEM>` | clé privée HTTPS fournie (exige `--cert`) |

`--cert` et `--key` vont obligatoirement ensemble : si un seul des deux est fourni, le
serveur refuse de démarrer avec un message explicite (code de sortie 1).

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
cp crates/web/index.html crates/web/icon.svg crates/web/manifest.webmanifest \
  crates/web/sw.js dist/desktop/web/
rm -rf dist/desktop/web/pkg dist/desktop/web/styles dist/desktop/web/icons
cp -r crates/web/pkg crates/web/styles crates/web/icons dist/desktop/web/
```

## Téléphone (Xiaomi / Android)

### 0. APK (recommandé : tout embarqué, sans PC)

L'APK contient le serveur et l'interface : il lit directement les fichiers du
téléphone, sans PC ni navigateur.

```bash
cargo tauri android init                          # une seule fois
cargo tauri android build --apk --target aarch64   # Android 64 bits
```

L'APK sort dans `src-tauri/gen/android/app/build/outputs/apk/universal/release/`
(copie prête à installer : `dist/android/walkman-ii-arm64.apk`) et est signé avec la
clé de debug (installation personnelle, pas de publication Play Store).

1. Installe-le : `adb install -r dist/android/walkman-ii-arm64.apk` (ou copie le
   fichier sur le téléphone et ouvre-le).
2. Au premier lancement, Android 11+ ouvre **Accès à tous les fichiers** : active
   l'option pour que le serveur lise `/storage/emulated/0/Music`.
3. L'app scanne ce dossier au démarrage ; d'autres dossiers s'ajoutent depuis
   l'Accueil, section « Dossiers musicaux » (navigation dans les dossiers du téléphone).
4. Après avoir copié de nouveaux fichiers, relance le scan.

L'écran verrouillé fonctionne via MediaSession (lecture dans la WebView).

### 1. Écouter la bibliothèque du PC en Wi-Fi (sans installation)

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
7. Menu **⋮ → Ajouter à l'écran d'accueil** : simple raccourci (le PC doit rester
   allumé). En HTTP, Chrome ne propose pas d'installation et le stockage local du
   téléphone reste indisponible.
8. Pour la lecture écran verrouillé : MediaSession. Si HyperOS coupe le son en
   arrière-plan, mets Chrome en **Sans restriction** d'économie de batterie
   (Paramètres → Applications → Chrome → Économiseur de batterie).

### 2. Installer la PWA et écouter hors-ligne (HTTPS + autorité locale)

Le service worker et l'import OPFS exigent un **contexte sécurisé**. Le serveur peut se
mettre en HTTPS avec sa propre autorité : le téléphone l'installe une fois, Chrome devient
confiant et tout le reste (installation, stockage local) fonctionne.

1. Lance le serveur en HTTPS :

   ```bash
   cargo run --release -p walkman-server -- --lan --https --music-dir "D:/Musique" --port 8765
   ```

   Au premier lancement, l'autorité locale est créée dans `data/tls/` (`ca.pem`,
   `ca-key.pem`) et un certificat serveur est signé pour `localhost` et l'adresse LAN
   détectée. Le terminal affiche l'URL `https://…`, le chemin de `ca.pem` et le QR code.
2. Copie `data/tls/ca.pem` sur le téléphone (câble USB, e-mail, Drive…).
3. Installe l'autorité sur le Xiaomi : Paramètres → Sécurité (ou « Mot de passe et
   sécurité ») → Chiffrement et identifiants → **Installer un certificat** →
   **Certificat d'autorité (CA)** → choisir `ca.pem`. Les libellés varient selon
   HyperOS : cherche « installer un certificat » dans les réglages.
4. Ouvre `https://192.168.x.x:8765/?t=<token>` (ou scanne le QR code) : le cadenas doit
   être normal, sans avertissement.
5. Chrome → menu **⋮ → Installer l'application**. L'icône Walkman II ouvre l'app en
   plein écran, sans barre d'adresse.
6. Pour le jogging hors-ligne : Réglages → **Cet appareil** → **Importer mes fichiers**,
   puis choisis le dossier de musique du téléphone. Les fichiers sont copiés une fois
   dans le navigateur (sans doublon) ; ensuite l'app démarre sans PC et lit depuis le
   stockage local, écran verrouillé compris.
7. Si HyperOS coupe la lecture en arrière-plan, mets Chrome en **Sans restriction**
   d'économie de batterie.

À savoir :

- Après un rebuild, l'application installée se met à jour au prochain lancement en ligne :
  le service worker demande d'abord le réseau et ne sert le cache qu'hors-ligne. Si une
  ancienne version s'affiche alors que le serveur répond, ferme et relance l'application.
- Le certificat serveur est régénéré à chaque démarrage, donc un changement d'adresse IP
  ne demande pas de réinstaller l'autorité. Si tu supprimes `data/tls/`, il faut
  réinstaller `ca.pem` sur le téléphone.
- `--cert <PEM> --key <PEM>` remplace l'autorité générée par un certificat existant
  (mkcert, autorité d'entreprise…).
- Après un rebuild de l'APK, réinstalle-le (`adb install -r`) : les données internes
  sont conservées et l'interface embarquée est recopiée au démarrage.
- Sans certificat : `adb reverse tcp:8765 tcp:8765` puis `http://localhost:8765` sur le
  téléphone fonctionne aussi (`localhost` est un contexte sécurisé), mais demande le
  câble USB et les platform-tools Android.
- Une autorité installée rend le téléphone confiant pour tout certificat qu'elle signe :
  à garder sur un appareil personnel.

### Ce qui marche selon le mode

| Mode | Interface + lecture du PC | Installation PWA | Démarrage hors-ligne | Import OPFS |
| --- | --- | --- | --- | --- |
| HTTP (`--lan`) | oui | non (raccourci) | non | non |
| HTTPS (`--lan --https`) | oui | oui | oui | oui |

Le mode `--lan` donne aussi accès à la navigation dans les dossiers du PC via
`/api/browse`, protégée par le token : à réserver à un réseau de confiance.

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
- Le hors-ligne du téléphone ne couvre que les fichiers importés dans l'application
  (OPFS) ; en mode serveur, l'audio vient du PC.
- L'APK Android n'est pas publié : c'est un APK signé debug, installé à la main
  (`arm64` uniquement, API 36). Le stockage partagé demande l'option « Accès à tous
  les fichiers ».

## Structure du dépôt

```
crates/shared/   modèles serde partagés
crates/core/     scan, tags, pochettes, stockage JSON
crates/server/   Axum : API, streaming, fichiers statiques, HTTPS local (tls.rs)
crates/web/      Yew + WASM (index.html, styles/, icons/, sw.js, pkg/ généré)
src-tauri/       coquille Tauri 2 : bureau + Android (gen/android versionné)
scripts/         WAV d'exemple, icône Windows et icônes PWA
sample-music/    trois pistes de test générées
screenshots/     captures des trois thèmes et du sélecteur de dossier
```
