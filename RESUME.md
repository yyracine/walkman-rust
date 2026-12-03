# Walkman II — état du projet

> Résumé de reprise. Mis à jour le 3 décembre 2026, commit `ac2aacb`
> (« Embarquer l'interface et le serveur dans l'APK Android »).

## Où en est le projet

L'application tourne : bureau (Tauri), PWA en Wi-Fi, et surtout **APK Android
autonome** installée sur le Redmi 13 (`2404ARN45A`, Android 16 / API 36). L'APK
embarque le serveur Axum et l'interface Yew/WASM : elle lit directement les
fichiers du téléphone, sans PC. Le serveur du téléphone répond
`storage: true` et voit 199 pistes.

Les quatre bugs signalés sur le téléphone sont corrigés et l'APK a été
réinstallée avec succès. Il reste **une confirmation visuelle à faire** sur
l'appareil : au dernier contrôle l'écran était éteint, donc rien n'a été vu
à l'écran.

## Les quatre corrections

1. **Boutons collés** — `crates/web/styles/base.css` : bloc `.row`
   (`display: flex; flex-wrap: wrap; gap: 8px`). Mesuré dans le navigateur en
   412 × 869 : deux boutons voisins à 8 px d'écart.
2. **Pas d'accès aux dossiers musicaux (`HTTP 400` sur `/api/folders`)** —
   permission « Accès à tous les fichiers » (`MANAGE_EXTERNAL_STORAGE`,
   accordée via `adb shell appops set … allow`). Côté serveur :
   `storage_readable()`, champ `"storage"` dans `/api/health`,
   `default_music_dir()`, racines Android dans `quick_roots()`
   (`/storage/emulated/0` + Musique, Téléchargements, Documents, Sonneries,
   dédoublonnées), `default_browse_start()`, repli sur `/storage/emulated/0/Music`
   au scan. Côté web : bannière « Accès aux fichiers refusé : … » et messages
   d'erreur qui reprennent le texte du serveur.
3. **Liste des morceaux non mise à jour au changement d'album** —
   `now_playing_tracks` vient désormais de la **file** (`queue`) et non du filtre
   par `album_id` : la section « Pistes » suit ce qui est en lecture. Vérifié dans
   le navigateur : clic sur « Neon Coast » → titre « Night Drive », 2 pistes.
4. **Menu mal placé (en haut)** — `base.css` : sur `max-width: 900px`, le menu
   passe en bas, juste au-dessus du lecteur (`.app` 3 lignes, `.rail` ligne 2,
   libellés affichés, `.player` ligne 3, `.queue-panel` remonté).

Ces corrections étaient invisibles au premier essai parce que `index.html` et
`sw.js` importaient encore l'ancien nom `walkman_web.js` : le téléphone
chargeait un WASM périmé. Les chemins pointent maintenant sur
`walkman-web.js` / `walkman-web_bg.wasm`, `VERSION = "walkman-v3"`, et les
anciens fichiers `walkman_web*` ont été supprimés de `crates/web/pkg`.

## Reconstruire et réinstaller

```bash
# Interface (WASM → crates/web/pkg)
cargo build --release --target wasm32-unknown-unknown -p walkman-web
D:/Applications/wasm-bindgen/wasm-bindgen-0.2.130-x86_64-pc-windows-msvc/wasm-bindgen.exe \
  --target web --out-dir crates/web/pkg crates/web/target/wasm32-unknown-unknown/release/walkman-web.wasm

# APK
export JAVA_HOME="D:/Applications/jdk17/jdk-17.0.21.1+2"
export ANDROID_HOME="D:/Applications/android-sdk"
export NDK_HOME="D:/Applications/android-sdk/ndk/27.2.12479018"
cd src-tauri && cargo tauri android build --apk --target aarch64
cp gen/android/app/build/outputs/apk/universal/release/app-universal-release.apk \
  ../dist/android/walkman-ii-arm64.apk

# Installation (le fichier reste aussi dans Download du téléphone)
D:/Applications/platform-tools/adb.exe install -r dist/android/walkman-ii-arm64.apk
```

- `wasm-bindgen` est épinglé à `0.2.130` (`crates/web/Cargo.toml`) : une autre
  version de la CLI casse le chargement du module.
- L'interface est embarquée dans `lib/arm64-v8a/libwalkman_desktop.so` via
  `include_dir!` (pas dans les assets de l'APK).
- Gradle a besoin de `cargo-tauri` dans le `PATH` ; en cas d'échec de
  `:app:rustBuildArm64Release`, ajouter `org.gradle.daemon=false` et copier
  `cargo-tauri.exe` dans `~/.cargo/bin`.
- `apksigner` : `D:/Applications/android-sdk/build-tools/37.0.0/apksigner.bat`
  (nécessite `JAVA_HOME` et `MSYS2_ARG_CONV_EXCL='*'` pour les chemins `/…`).

## Vérifications

Fait :

- `cargo build --release --target wasm32-unknown-unknown -p walkman-web` et
  `cargo build --release -p walkman-server` : OK.
- APK reconstruite, signée V2 (SHA-256 `e2291909…aa52`), `adb install -r` →
  `Success`.
- Sur le téléphone, via `adb forward` + `curl` : `/api/health` → `storage: true`,
  `tracks: 199` ; réglages `music_dirs: ["/storage/emulated/0/Music"]`.
- Dans le navigateur, en 412 × 869 : boutons espacés, menu en bas, liste des
  pistes qui suit l'album cliqué.
- Dans le `.so` de l'APK : bannière ×2, `pkg/walkman-web.js` ×5, zéro
  `walkman_web.js`, CSS présent.

Pas fait :

- Aucun contrôle visuel sur le téléphone lui-même (écran éteint, capture noire
  `screenshots/09-apk-fixed.png`).
- Aucune suite de tests automatisés dans le dépôt.

## Dépôt

- Branche `main`, à jour avec `origin/main`
  (`https://github.com/yyracine/walkman-rust.git`).
- `src-tauri/gen/android` est versionné (projet Gradle, manifeste, ressources) ;
  `.gradle`, `.idea`, `.kotlin`, `build`, `assets`, `jniLibs`,
  `local.properties`, `tauri.properties` restent ignorés.
- `crates/web/pkg`, `dist`, `target`, `data` sont ignorés : l'interface compilée
  se régénère, l'APK se reconstruit.
- `dist/android/walkman-ii-arm64.apk` (≈ 24 Mo) existe en local mais n'est pas
  versionné.

## Limites connues

- Codecs : ceux de la WebView (MP3, AAC/M4A, WAV, FLAC, OGG/Opus selon la
  plateforme), pas de transcodage.
- APK signée debug, `arm64` uniquement, API 36, installation manuelle (pas de
  Play Store).
- Le stockage partagé exige l'option « Accès à tous les fichiers » ; sans elle,
  bannière explicative et dossiers vides.
- Hors-ligne du téléphone : seuls les fichiers importés dans l'appli (OPFS) ; en
  mode serveur, l'audio vient du PC.

## Prochaines étapes

1. Déverrouiller le téléphone, ouvrir Walkman II, confirmer les quatre points ;
   si besoin, capture avec
   `adb exec-out screencap -p > screenshots/…png`.
2. Si un défaut subsiste : corriger, rebuild WASM + bindgen, rebuild APK,
   `adb install -r`.
3. Ne rien commiter ni pousser sans demande explicite.
