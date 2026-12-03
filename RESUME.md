# Walkman II — état du projet

> Résumé de reprise. Mis à jour le 3 décembre 2026, commit `f736d53`
> (« Enchaîner les morceaux et piloter la lecture depuis l'écran
> verrouillé »), poussé sur `origin/main`.

## Où en est le projet

L'application tourne : bureau (Tauri), PWA en Wi-Fi, et surtout **APK Android
autonome** installée sur le Redmi 13 (`2404ARN45A`, Android 16 / API 36). L'APK
embarque le serveur Axum et l'interface Yew/WASM : elle lit directement les
fichiers du téléphone, sans PC. Le serveur du téléphone répond
`storage: true` et voit 199 pistes.

Les quatre bugs signalés sur le téléphone sont corrigés et l'APK a été
réinstallée avec succès. Il reste **une confirmation visuelle à faire** sur
l'appareil : au dernier contrôle l'écran était éteint, donc rien n'a été vu
à l'écran. Tout le travail est commité et poussé (`f736d53`) : l'APK
installée contient exactement le WASM des sources.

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
5. **Place sur Android** — `app.rs` : `compact_ui()` combine
   `navigator.userAgent` **et** la largeur de fenêtre (`< 900 px`) ; la
   détection par le seul user-agent ne suffisait pas sur la WebView du
   téléphone. En mode compact, `album_card` ne rend plus `.album-art`, la
   pochette du lecteur (`.player-art`) ni celle du bandeau Aurora
   (`.hero-art`) : une ligne par album avec titre, artiste et nombre de
   pistes (`N pistes`, masqué sur ordinateur). En secours, `base.css` sous
   `max-width: 900px` masque aussi `.album-art` (avec `!important`) et passe
   la grille en une colonne. Les règles mobiles sont préfixées
   `html[data-theme]` : les thèmes, chargés après `base.css`, écrasaient sinon
   la mise en page.
6. **« Music » affiché deux fois** — `folder_label` garde le chemin après
   `/storage/emulated/0/` : le dossier `Music` de la racine et le sous-dossier
   `Music/Music` ne portent plus la même étiquette. Le serveur dédupliquait déjà
   les doublons exacts (`add_folder`).
7. **Corrections invisibles dans l'APK** — `include_dir!` ne prévient pas
   Cargo quand un fichier de `crates/web` change : `src-tauri/build.rs` déclare
   maintenant `cargo:rerun-if-changed=../crates/web`, donc le `.so` embarque
   toujours le CSS et le WASM à jour.
8. **Boutons du lecteur** — `app.rs` : la rangée de transport affiche
   « morceau précédent » (⏮), « retour 10 s » (◀◀), lecture/pause, « avance
   10 s » (▶▶) et « morceau suivant » (⏭). Les deux boutons ◀◀/▶▶ font
   maintenant un vrai déplacement de 10 s dans la piste (`seek_by`), au lieu de
   changer de morceau sans effet visible. Aléatoire et Répéter restent sur
   ordinateur (`transport-mode`) et sont masqués sous 900 px pour laisser la
   place aux cinq boutons.
9. **Écran verrouillé (Android)** — la WebView ne crée pas de notification
   média : une **MediaSession native** a été ajoutée dans
   `src-tauri/gen/android/app/src/main/java/dev/walkman2/desktop/`
   (`MediaPlaybackService.kt`, `WalkmanNative.kt`, `MainActivity.kt`,
   manifeste : service `mediaPlayback`, `MediaActionReceiver`, permissions
   `POST_NOTIFICATIONS` / `FOREGROUND_SERVICE_MEDIA_PLAYBACK`).
   L'interface envoie titre, artiste, album, lecture, position et durée à
   `window.WalkmanNative` (`local::native_update`) ; les boutons de la
   notification appellent `window.walkmanMediaCommand("next" | "prev" |
   "forward" | "rewind" | "toggle" | "play" | "pause" | "seek:<s>")`, traitée
   par un rappel Rust (`local::set_media_command`).
10. **« Morceau suivant » sans effet** — beaucoup d'albums ne contiennent
   qu'une piste (un fichier par artiste) : la file faisait un seul morceau et
   `advance` s'arrêtait net. En fin de file (ou sur une file d'un morceau),
   suivant / précédent continuent avec **la piste voisine de la bibliothèque**
   (`album_group`, même regroupement que `play_track`), même si elle vient
   d'un autre album ; la file ne contient que l'album de cette piste, pas la
   bibliothèque entière. `advance` ne consulte plus le mode répétition pour
   cette bascule : « Tout » ne boucle plus l'album sur lui-même et ne rejoue
   plus le premier morceau ; au bout de la bibliothèque, « Tout » revient au
   début, « Aucun » arrête la lecture, « Un morceau » rejoue la piste.
   `advance` et `play_track` ne recopient plus la remise à zéro : ils
   passent par `album_group` + `start_album` (file, piste, position et durée).
11. **Boutons de l'écran verrouillé inertes** — le rappel JS était installé
   une seule fois et gardait les états du **premier rendu** (Yew fige la valeur
   d'un `use_state` dans le `UseStateHandle`) : il voyait une file vide et
   croyait être en fin de lecture. Le rappel est maintenant relu à chaque appel
   via `use_mut_ref` (dernier rendu), et `MainActivity` règle
   `settings.mediaPlaybackRequiresUserGesture = false` : sans cela, Chromium
   refuse `audio.play()` déclenché par la notification, sans geste dans la page.
   `MediaBridge` garde aussi les commandes reçues avant le pont (`attach`).

Ces corrections étaient invisibles au premier essai parce que `index.html` et
`sw.js` importaient encore l'ancien nom `walkman_web.js` : le téléphone
chargeait un WASM périmé. Les chemins pointent maintenant sur
`walkman-web.js` / `walkman-web_bg.wasm`, `VERSION = "walkman-v4"`, et les
anciens fichiers `walkman_web*` ont été supprimés de `crates/web/pkg`.

## Reconstruire et réinstaller

```bash
# Interface (WASM → crates/web/pkg)
cargo build --release --target wasm32-unknown-unknown -p walkman-web
D:/Applications/wasm-bindgen/wasm-bindgen-0.2.130-x86_64-pc-windows-msvc/wasm-bindgen.exe \
  --target web --out-dir crates/web/pkg target/wasm32-unknown-unknown/release/walkman-web.wasm
# (le WASM sort dans `target/` à la racine du dépôt, pas dans `crates/web/target/`)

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
  `include_dir!` (pas dans les assets de l'APK) et servie **depuis la mémoire** :
  plus d'extraction sur le disque, donc plus d'ancienne version affichée après
  une mise à jour (`walkman_server::build_embedded`, `Options::assets`).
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
- Sur le téléphone, via `adb forward` : `/styles/base.css` fait 27 046 octets,
  et `/pkg/walkman-web_bg.wasm` a le même SHA-256 que
  `crates/web/pkg/walkman-web_bg.wasm` (celui qui contient la détection
  Android). L'ancienne version venait bien de l'embarquement figé.
- Après le dernier rebuild, toujours via `adb forward` : `base.css`
  (27 267 octets) et `walkman-web_bg.wasm` (1 282 723 octets) identiques aux
  fichiers du dépôt (même SHA-256), `/api/health` → 199 pistes, application
  relancée sans plantage au `logcat`.
- Dans le navigateur (serveur local du dépôt), fenêtre 390 × 844 :
  `0` `.album-art`, `0` `.player-art`, 24 lignes d'album de 61 px, libellé
  « N pistes » visible, et exactement les cinq boutons demandés (les autres
  sont en `display: none`). Clics testés : morceau suivant → titre changé,
  précédent → titre revenu, avance 10 s → position 4,8 s → 8 s (fin de piste),
  retour 10 s → 0 s, puis lecture qui reprend.
- Dans le navigateur, vérifié en mode « Tout » (celui qui bloquait) et
  « Aucun » : 25 pistes dont 21 « albums » d'une piste (compilation multi-
  artistes) — ⏭ passe de « Night Drive » à « Cassette Sunrise » (album),
  puis à « Reel to Reel » (1 ligne), puis à « Green Onions » (1 ligne) ;
  en fin de bibliothèque, « Tout » boucle sur « Sweet Soul Music » puis la
  lecture continue, « Aucun » arrête (titre inchangé, `paused=true`) ; ⏮ →
  « Reel to Reel » → « Cassette Sunrise » ; en fin de morceau,
  l'enchaînement automatique « Sweet Soul Music » → « Night Drive » se fait
  sans clic ; cliquer la ligne « Cassette Sunrise » ouvre bien son album
  (⏮ → « Night Drive »). Mêmes résultats après la simplification
  (`advance`, `play_track` → `start_album`, `album_group`).
- Dans le navigateur, commandes de l'écran verrouillé (même fonction que la
  notification) : `walkmanMediaCommand("next")` change de piste
  (« Piece of My Heart » → « Standing In The Shadows Of Love »),
  `"forward"` déplace de 0 s à 10 s, `"pause"` / `"play"` coupent et
  reprennent la lecture (classe `is-playing` et audio vérifiés).
- APK reconstruite et réinstallée (`adb install -r` → `Success`, PID vivant) :
  le WASM embarqué dans `libwalkman_desktop.so` est exactement le WASM
  source courant (1 287 635 octets, SHA-256 `d18551f2…`, présent octet pour
  octet), et `classes.dex` contient
  `setMediaPlaybackRequiresUserGesture` et `MediaBridge`. APK reconstruite
  après la simplification (25 187 054 octets →
  `dist/android/walkman-ii-arm64.apk`, `adb install -r` → `Success`, app
  relancée PID 11770, `logcat` sans `FATAL EXCEPTION`).

Pas fait :

- Aucun contrôle visuel sur le téléphone lui-même (écran éteint, captures
  noires `screenshots/09-apk-fixed.png`, `screenshots/16-apk-sans-pochettes.png`,
  `screenshots/17-apk-lecteur.png`).
- Notification / MediaSession de l'écran verrouillé : le chemin de commande
  est vérifié dans le navigateur, mais **pas vu fonctionner sur le téléphone**
  (verrouillage et écoute à faire par l'utilisateur).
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

## Suites proposées (classées par valeur, aucune commencée)

1. **Pochette sur l'écran verrouillé** — `MediaPlaybackService.refresh()` ne
   remplit que titre, artiste, album et durée, sans `setLargeIcon` : l'écran
   verrouillé montre l'icône générique alors que les pochettes existent
   (`/media/cover/{album}`). Effort moyen (version bitmap PNG).
2. **Position et déplacement depuis l'écran verrouillé** —
   `navigator.mediaSession.setPositionState` n'est jamais appelé et `refresh()`
   ne part qu'aux changements d'état (`position / 5`) : pas de barre fiable.
   Effort faible.
3. **File d'attente persistante** — `/api/state` ne garde que `track_id` : au
   redémarrage la file est reconstruite depuis l'album du morceau, donc la
   bascule inter-albums est perdue. Effort moyen.
4. **Aléatoire avec historique** — en aléatoire, `advance` tire au hasard dans
   les deux sens : ⏮ ne revient pas au morceau réellement joué. Effort
   faible-moyen.
5. **Actions sur la file** — le panneau ne permet que de sauter (`jump_to`),
   sans retirer, réordonner ni « lire ensuite ». Effort moyen.
6. **Enchaînement sans blanc** — `on_ended` change le `src` du même `<audio>` ;
   deux éléments audio préchargés supprimeraient le blanc. Effort moyen.
7. **Focus audio et casque débranché** — aucune demande de focus audio, pas de
   récepteur `becoming noisy` : la musique se mélange avec une autre appli et
   continue sur le haut-parleur. Effort faible-moyen.
8. **Vue compacte et file système** — `setShowActionsInCompactView(0, 1, 2, 3)`
   cache ⏭ des boutons repliés, et `MediaSession.setQueue` n'est pas publié.
   Effort faible.

Ordre conseillé : 1 → 2 → 3, puis 4 et 5, enfin 6, 7 et 8. Chacun demande
une vérification navigateur (ou téléphone pour le natif) puis une
reconstruction de l'APK. Rien n'a été commencé.

## Reprise demain

1. Sur le téléphone : ouvrir Walkman II, lancer un morceau, puis vérifier ⏭ /
   ⏮ en fin d'album et, écran verrouillé, les cinq boutons de la
   notification ; si besoin, capture avec
   `adb exec-out screencap -p > screenshots/…png`.
2. Si un défaut subsiste : corriger, rebuild WASM + bindgen, rebuild APK,
   `adb install -r`.
3. Choisir une suite parmi les huit ci-dessus avant de coder.
