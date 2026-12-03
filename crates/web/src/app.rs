use std::rc::Rc;

use gloo_timers::future::TimeoutFuture;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::spawn_local;
use web_sys::{Event, HtmlAudioElement, HtmlInputElement, HtmlSelectElement, InputEvent, MouseEvent};
use yew::prelude::*;
use yew::TargetCast;

use walkman_shared::{
    Library, PlayerState, Playlist, RepeatMode, ScanStatus, Settings, Theme, Track,
};

use crate::api;
use crate::local;
use crate::model::{self, Album, View};

/// Attend la fin du scan en cours puis recharge la bibliothèque.
async fn wait_scan(
    scan: UseStateHandle<Option<ScanStatus>>,
    library: UseStateHandle<Option<Library>>,
) {
    for _ in 0..900 {
        if let Ok(status) = api::get::<ScanStatus>("/api/scan").await {
            let running = status.running;
            scan.set(Some(status));
            if !running {
                break;
            }
        }
        TimeoutFuture::new(600).await;
    }
    if let Ok(lib) = api::get::<Library>("/api/library").await {
        library.set(Some(lib));
    }
}

/// "D:\\Musique" -> "Musique" ; sur Android le chemin est gardé après
/// `/storage/emulated/0/` : deux dossiers qui s'appellent « Music »
/// (« Music » et « Music/Music ») restent ainsi distincts à l'écran.
fn folder_label(path: &str) -> String {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let short = ["/storage/emulated/0/", "/sdcard/", "/storage/emulated/0"]
        .iter()
        .find_map(|prefix| trimmed.strip_prefix(prefix))
        .map(|rest| rest.trim_matches(['/', '\\']))
        .unwrap_or_else(|| {
            trimmed
                .rsplit(['\\', '/'])
                .next()
                .filter(|name| !name.is_empty())
                .unwrap_or(trimmed)
        });
    if short.is_empty() {
        "Stockage".to_string()
    } else {
        short.to_string()
    }
}

#[function_component(App)]
pub fn app() -> Html {
    let library = use_state(|| Option::<Library>::None);
    let error = use_state(|| Option::<String>::None);
    let ready = use_state(|| false);
    let view = use_state(|| View::Home);
    let query = use_state(String::new);
    let theme = use_state(|| Theme::Cassette);
    let queue = use_state(|| Rc::new(Vec::<Track>::new()));
    let index = use_state(|| Option::<usize>::None);
    let playing = use_state(|| false);
    let position = use_state(|| 0.0f64);
    let duration = use_state(|| 0.0f64);
    let volume = use_state(|| 0.85f64);
    let shuffle = use_state(|| false);
    let repeat = use_state(|| RepeatMode::Off);
    let show_queue = use_state(|| false);
    let playlists = use_state(Vec::<Playlist>::new);
    let settings = use_state(Settings::default);
    let scan = use_state(|| Option::<ScanStatus>::None);
    let browser = use_state(|| Option::<api::BrowseListing>::None);
    let playlist_target = use_state(String::new);
    let selected_playlist = use_state(|| Option::<String>::None);
    let new_playlist = use_state(String::new);
    let pending_seek = use_state(|| Option::<f64>::None);
    let local_mode = use_state(|| false);
    let local_entries = use_state(Vec::<local::LocalEntry>::new);
    let importing = use_state(|| Option::<(u64, u64, String)>::None);
    let storage_ok = use_state(|| Option::<bool>::None);
    let storage_denied = use_state(|| false);
    let play_token = use_mut_ref(|| 0u64);
    let audio_ref = use_node_ref();

    // ---- chargement initial -------------------------------------------------
    {
        let library = library.clone();
        let error = error.clone();
        let ready = ready.clone();
        let theme = theme.clone();
        let volume = volume.clone();
        let shuffle = shuffle.clone();
        let repeat = repeat.clone();
        let playlists = playlists.clone();
        let settings = settings.clone();
        let queue = queue.clone();
        let index = index.clone();
        let position = position.clone();
        let pending_seek = pending_seek.clone();
        let local_mode = local_mode.clone();
        let local_entries = local_entries.clone();
        let storage_denied = storage_denied.clone();

        use_effect_with((), move |_| {
            spawn_local(async move {
                if local::mode_local() {
                    let entries = local::meta();
                    let tracks = local::to_tracks(&entries);
                    local_entries.set(entries);
                    library.set(Some(Library {
                        music_dirs: vec!["Cet appareil".to_string()],
                        scanned_at: None,
                        tracks,
                        errors: Vec::new(),
                    }));
                    if let Some(key) = local::stored_theme() {
                        theme.set(match key.as_str() {
                            "graphite" => Theme::Graphite,
                            "aurora" => Theme::Aurora,
                            _ => Theme::Cassette,
                        });
                    }
                    local_mode.set(true);
                    ready.set(true);
                    return;
                }

                match api::get::<Library>("/api/library").await {
                    Ok(lib) => {
                        if let Ok(state) = api::get::<PlayerState>("/api/state").await {
                            theme.set(state.theme);
                            volume.set(state.volume as f64);
                            shuffle.set(state.shuffle);
                            repeat.set(state.repeat);
                            if let Some(track_id) = state.track_id.clone() {
                                if let Some(track) =
                                    lib.tracks.iter().find(|t| t.id == track_id).cloned()
                                {
                                    let tracks: Vec<Track> = lib
                                        .tracks
                                        .iter()
                                        .filter(|t| t.album_id == track.album_id)
                                        .cloned()
                                        .collect();
                                    if let Some(position_in_album) =
                                        tracks.iter().position(|t| t.id == track.id)
                                    {
                                        let seek = state.position_ms as f64 / 1000.0;
                                        queue.set(Rc::new(tracks));
                                        index.set(Some(position_in_album));
                                        position.set(seek);
                                        pending_seek.set(Some(seek));
                                    }
                                }
                            }
                        }
                        library.set(Some(lib));
                    }
                    Err(message) => error.set(Some(message)),
                }

                if let Ok(saved) = api::get::<Settings>("/api/settings").await {
                    settings.set(saved);
                }
                if let Ok(list) = api::get::<Vec<Playlist>>("/api/playlists").await {
                    playlists.set(list);
                }
                if let Ok(health) = api::get::<api::Health>("/api/health").await {
                    storage_denied.set(health.storage == Some(false));
                }
                ready.set(true);
            });
            || ()
        });
    }

    // ---- thème sur <html> ---------------------------------------------------
    {
        let current = *theme;
        use_effect_with(current, move |current| {
            if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                if let Some(root) = document.document_element() {
                    let _ = root.set_attribute("data-theme", current.key());
                }
            }
            || ()
        });
    }

    // ---- source audio (serveur HTTP ou fichier local OPFS) ------------------
    {
        let audio_ref = audio_ref.clone();
        let queue = queue.clone();
        let play_token = play_token.clone();
        // La piste compte aussi : changer d'album peut garder le même index,
        // et sans elle l'ancien fichier continuait de jouer.
        let playing_id = (*index)
            .and_then(|i| queue.get(i))
            .map(|track| track.id.clone());
        use_effect_with((*index, *playing, playing_id), move |(index, playing, _)| {
            *play_token.borrow_mut() += 1;
            let token = *play_token.borrow();
            let playing = *playing;

            if let Some(current_index) = *index {
                if let Some(track) = queue.get(current_index).cloned() {
                    if track.id.starts_with("local:") {
                        let audio_ref = audio_ref.clone();
                        let play_token = play_token.clone();
                        let key = track.path.clone();
                        spawn_local(async move {
                            let Ok(url) = local::url(&key).await else {
                                return;
                            };
                            if *play_token.borrow() != token {
                                return;
                            }
                            if let Some(audio) = audio_ref.cast::<HtmlAudioElement>() {
                                audio.set_src(&url);
                                let _ = audio.load();
                                if playing {
                                    let _ = audio.play();
                                } else {
                                    audio.pause().ok();
                                }
                            }
                        });
                    } else if let Some(audio) = audio_ref.cast::<HtmlAudioElement>() {
                        let src = format!("/media/audio/{}", track.id);
                        if audio.get_attribute("src").as_deref() != Some(src.as_str()) {
                            audio.set_src(&src);
                            let _ = audio.load();
                        }
                        if playing {
                            let _ = audio.play();
                        } else {
                            audio.pause().ok();
                        }
                    }
                }
            }
            || ()
        });
    }

    // ---- volume -------------------------------------------------------------
    {
        let audio_ref = audio_ref.clone();
        use_effect_with(*volume, move |volume| {
            if let Some(audio) = audio_ref.cast::<HtmlAudioElement>() {
                audio.set_volume(*volume);
            }
            || ()
        });
    }

    // ---- sauvegarde de la reprise ------------------------------------------
    let persist_state = {
        let queue = queue.clone();
        let index = index.clone();
        let volume = volume.clone();
        let shuffle = shuffle.clone();
        let repeat = repeat.clone();
        let theme = theme.clone();
        let position = position.clone();
        Callback::from(move |_: ()| {
            let track_id = (*index)
                .and_then(|i| queue.get(i))
                .map(|track| track.id.clone());
            let state = PlayerState {
                track_id,
                position_ms: (*position * 1000.0) as u64,
                volume: *volume as f32,
                shuffle: *shuffle,
                repeat: *repeat,
                theme: *theme,
                updated_at: 0,
            };
            spawn_local(async move {
                let _ = api::put_json("/api/state", &state).await;
            });
        })
    };

    {
        let ready = ready.clone();
        let persist_state = persist_state.clone();
        let bucket = (*position / 20.0) as u64;
        // Le volume n'est pas une dépendance : il est enregistré au
        // relâchement du curseur, pas à chaque pixel de glissement.
        use_effect_with(
            (bucket, *ready, *shuffle, *repeat, *theme, *index),
            move |_| {
                if *ready {
                    persist_state.emit(());
                }
                || ()
            },
        );
    }

    // ---- callbacks ----------------------------------------------------------
    let on_search = {
        let query = query.clone();
        Callback::from(move |event: InputEvent| {
            if let Some(input) = event.target_dyn_into::<HtmlInputElement>() {
                query.set(input.value());
            }
        })
    };

    let set_theme = {
        let theme = theme.clone();
        let settings = settings.clone();
        Callback::from(move |next: Theme| {
            theme.set(next);
            local::store_theme(next.key());
            let mut updated = (*settings).clone();
            updated.theme = next;
            settings.set(updated.clone());
            spawn_local(async move {
                let _ = api::put_json("/api/settings", &updated).await;
            });
        })
    };

    let start_album = {
        let queue = queue.clone();
        let index = index.clone();
        let playing = playing.clone();
        let pending_seek = pending_seek.clone();
        let position = position.clone();
        let duration = duration.clone();
        Callback::from(move |(tracks, start): (Rc<Vec<Track>>, usize)| {
            queue.set(tracks);
            index.set(Some(start));
            pending_seek.set(None);
            position.set(0.0);
            duration.set(0.0);
            playing.set(true);
        })
    };

    let play_track = {
        let library = library.clone();
        let start_album = start_album.clone();
        Callback::from(move |track: Track| {
            if let Some(lib) = (*library).as_ref() {
                start_album.emit(album_group(&lib.tracks, &track));
            }
        })
    };

    let jump_to = {
        let index = index.clone();
        let playing = playing.clone();
        let pending_seek = pending_seek.clone();
        let position = position.clone();
        let duration = duration.clone();
        Callback::from(move |next: usize| {
            pending_seek.set(None);
            index.set(Some(next));
            position.set(0.0);
            duration.set(0.0);
            playing.set(true);
        })
    };

    let advance = {
        let queue = queue.clone();
        let index = index.clone();
        let playing = playing.clone();
        let shuffle = shuffle.clone();
        let repeat = repeat.clone();
        let library = library.clone();
        let pending_seek = pending_seek.clone();
        let position = position.clone();
        let start_album = start_album.clone();
        Callback::from(move |delta: i64| {
            let len = queue.len();
            let current = (*index).unwrap_or(0);
            let library = (*library).as_ref();

            // Fin (ou début) de la file : suivant / précédent continue
            // avec la piste voisine de la bibliothèque, même si elle vient
            // d'un autre album (dossier Music mélangé). La file reste
            // celle de l'album joué : pas la bibliothèque entière.
            if !*shuffle && len > 0 && (current + 1 >= len || current == 0) {
                let follow = library.zip(queue.get(current)).and_then(
                    |(library, track)| {
                        let found = library
                            .tracks
                            .iter()
                            .position(|candidate| candidate.id == track.id)?;
                        let target = if delta > 0 {
                            found + 1
                        } else {
                            found.checked_sub(1)?
                        };
                        let next = library.tracks.get(target)?;
                        Some(album_group(&library.tracks, next))
                    },
                );
                if let Some(follow) = follow {
                    start_album.emit(follow);
                    return;
                }
                // Bout de la bibliothèque : « Tout » repart de l'autre
                // bout ; sinon c'est la fin (« suivant » arrête) et le
                // début (« précédent », comme « Un morceau ») reprend le
                // morceau depuis zéro.
                if *repeat == RepeatMode::All {
                    let edge = library.and_then(|library| {
                        let track = if delta > 0 {
                            library.tracks.first()
                        } else {
                            library.tracks.last()
                        }?;
                        Some(album_group(&library.tracks, track))
                    });
                    if let Some(edge) = edge {
                        start_album.emit(edge);
                        return;
                    }
                }
                if delta > 0 && *repeat != RepeatMode::One {
                    playing.set(false);
                    return;
                }
                index.set(Some(current));
                pending_seek.set(Some(0.0));
                position.set(0.0);
                playing.set(true);
                return;
            }

            if len == 0 {
                return;
            }
            // Au milieu de la file : la piste voisine, au hasard si mélangé.
            let next = if *shuffle {
                if len == 1 {
                    0
                } else {
                    let mut candidate = current;
                    while candidate == current {
                        candidate = (js_sys::Math::random() * len as f64) as usize;
                    }
                    candidate
                }
            } else if delta > 0 {
                current + 1
            } else {
                current.saturating_sub(1)
            };
            index.set(Some(next));
            playing.set(true);
        })
    };

    let on_next = {
        let advance = advance.clone();
        Callback::from(move |_: MouseEvent| advance.emit(1))
    };
    let on_prev = {
        let advance = advance.clone();
        Callback::from(move |_: MouseEvent| advance.emit(-1))
    };

    // Avance / retour rapide : 10 secondes dans la piste en cours.
    let seek_by = {
        let audio_ref = audio_ref.clone();
        let position = position.clone();
        Callback::from(move |delta: f64| {
            if let Some(audio) = audio_ref.cast::<HtmlAudioElement>() {
                let total = audio.duration();
                let mut next = audio.current_time() + delta;
                if next.is_finite() && total.is_finite() && total > 0.0 {
                    next = next.clamp(0.0, total);
                } else if !next.is_finite() || next < 0.0 {
                    next = 0.0;
                }
                audio.set_current_time(next);
                position.set(next);
            }
        })
    };

    let on_rewind = {
        let seek_by = seek_by.clone();
        Callback::from(move |_: MouseEvent| seek_by.emit(-10.0))
    };

    let on_forward = {
        let seek_by = seek_by.clone();
        Callback::from(move |_: MouseEvent| seek_by.emit(10.0))
    };

    let toggle = {
        let playing = playing.clone();
        let index = index.clone();
        let queue = queue.clone();
        let library = library.clone();
        let pending_seek = pending_seek.clone();
        Callback::from(move |_: ()| {
            if (*index).is_none() {
                let existing: Vec<Track> = (*queue).iter().cloned().collect();
                let tracks = if existing.is_empty() {
                    (*library)
                        .as_ref()
                        .map(|library| library.tracks.clone())
                        .unwrap_or_default()
                } else {
                    existing
                };
                if !tracks.is_empty() {
                    queue.set(Rc::new(tracks));
                    index.set(Some(0));
                    pending_seek.set(None);
                    playing.set(true);
                }
                return;
            }
            playing.set(!*playing);
        })
    };

    let toggle_play = {
        let toggle = toggle.clone();
        Callback::from(move |_: MouseEvent| toggle.emit(()))
    };

    // Commandes envoyées par l'écran verrouillé Android (notification média).
    // Le rappel JS reste installé une seule fois, mais il relit à chaque appel
    // le dernier rappel Rust : `use_state` fige la valeur au rendu, et un
    // rappel gardé depuis le premier rendu voyait une file vide, donc
    // « suivant » croyait toujours être en fin de file.
    let media_commands = use_mut_ref(|| Option::<Callback<String>>::None);
    {
        let advance = advance.clone();
        let seek_by = seek_by.clone();
        let toggle = toggle.clone();
        let playing = playing.clone();
        let audio_ref = audio_ref.clone();
        let position = position.clone();
        *media_commands.borrow_mut() = Some(Callback::from(move |command: String| {
            let (name, value) = match command.split_once(':') {
                Some((name, value)) => (name.to_string(), value.parse::<f64>().ok()),
                None => (command.clone(), None),
            };
            match name.as_str() {
                "next" => advance.emit(1),
                "prev" => advance.emit(-1),
                "forward" => seek_by.emit(10.0),
                "rewind" => seek_by.emit(-10.0),
                "toggle" => toggle.emit(()),
                "play" => playing.set(true),
                "pause" => playing.set(false),
                "seek" => {
                    if let (Some(time), Some(audio)) =
                        (value, audio_ref.cast::<HtmlAudioElement>())
                    {
                        let total = audio.duration();
                        let next = if total.is_finite() && total > 0.0 {
                            time.clamp(0.0, total)
                        } else {
                            time.max(0.0)
                        };
                        audio.set_current_time(next);
                        position.set(next);
                    }
                }
                _ => {}
            }
        }));
    }
    {
        let media_commands = media_commands.clone();
        use_effect_with((), move |_| {
            let handler = Closure::<dyn Fn(String)>::new(move |command: String| {
                let callback = media_commands.borrow().clone();
                if let Some(callback) = callback {
                    callback.emit(command);
                }
            });
            local::set_media_command(handler.as_ref().unchecked_ref());
            handler.forget();
            || ()
        });
    }

    let on_shuffle = {
        let shuffle = shuffle.clone();
        Callback::from(move |_: MouseEvent| shuffle.set(!*shuffle))
    };

    let on_repeat = {
        let repeat = repeat.clone();
        Callback::from(move |_: MouseEvent| {
            let next = match *repeat {
                RepeatMode::Off => RepeatMode::All,
                RepeatMode::All => RepeatMode::One,
                RepeatMode::One => RepeatMode::Off,
            };
            repeat.set(next);
        })
    };

    let on_loaded = {
        let audio_ref = audio_ref.clone();
        let duration = duration.clone();
        let pending_seek = pending_seek.clone();
        let position = position.clone();
        Callback::from(move |_: Event| {
            if let Some(audio) = audio_ref.cast::<HtmlAudioElement>() {
                let value = audio.duration();
                duration.set(if value.is_finite() { value } else { 0.0 });
                if let Some(seek) = *pending_seek {
                    audio.set_current_time(seek);
                    position.set(seek);
                    pending_seek.set(None);
                }
            }
        })
    };

    let on_time = {
        let audio_ref = audio_ref.clone();
        let position = position.clone();
        Callback::from(move |_: Event| {
            if let Some(audio) = audio_ref.cast::<HtmlAudioElement>() {
                position.set(audio.current_time());
            }
        })
    };

    let on_ended = {
        let advance = advance.clone();
        let repeat = repeat.clone();
        let audio_ref = audio_ref.clone();
        Callback::from(move |_: Event| {
            if *repeat == RepeatMode::One {
                if let Some(audio) = audio_ref.cast::<HtmlAudioElement>() {
                    audio.set_current_time(0.0);
                    let _ = audio.play();
                }
            } else {
                advance.emit(1);
            }
        })
    };

    let on_audio_error = {
        let error = error.clone();
        Callback::from(move |_: Event| {
            error.set(Some(
                "Lecture impossible : le navigateur ne décode pas ce format.".to_string(),
            ));
        })
    };

    let on_seek = {
        let audio_ref = audio_ref.clone();
        let position = position.clone();
        Callback::from(move |event: Event| {
            if let Some(input) = event.target_dyn_into::<HtmlInputElement>() {
                if let Ok(value) = input.value().parse::<f64>() {
                    if let Some(audio) = audio_ref.cast::<HtmlAudioElement>() {
                        audio.set_current_time(value);
                        position.set(value);
                    }
                }
            }
        })
    };

    // Volume : `input` suit le doigt pendant le glissement, `change`
    // n'enregistre qu'une fois, au relâchement du curseur.
    let on_volume = {
        let volume = volume.clone();
        Callback::from(move |event: InputEvent| {
            if let Some(input) = event.target_dyn_into::<HtmlInputElement>() {
                if let Ok(value) = input.value().parse::<f64>() {
                    volume.set(value);
                }
            }
        })
    };

    let on_volume_commit = {
        let persist_state = persist_state.clone();
        Callback::from(move |_: Event| persist_state.emit(()))
    };

    let on_add_to_playlist = {
        let playlist_target = playlist_target.clone();
        let playlists = playlists.clone();
        let index = index.clone();
        let queue = queue.clone();
        Callback::from(move |event: Event| {
            let Some(select) = event.target_dyn_into::<HtmlSelectElement>() else {
                return;
            };
            let playlist_id = select.value();
            if playlist_id.is_empty() {
                return;
            }
            let track_id = (*index).and_then(|i| queue.get(i)).map(|t| t.id.clone());
            if let Some(track_id) = track_id {
                let playlists = playlists.clone();
                spawn_local(async move {
                    let body = serde_json::json!({ "track_id": track_id });
                    let _ = api::post_json(
                        &format!("/api/playlists/{playlist_id}/tracks"),
                        &body,
                    )
                    .await;
                    if let Ok(list) = api::get::<Vec<Playlist>>("/api/playlists").await {
                        playlists.set(list);
                    }
                });
            }
            playlist_target.set(String::new());
        })
    };

    let on_create_playlist = {
        let new_playlist = new_playlist.clone();
        let playlists = playlists.clone();
        Callback::from(move |_: MouseEvent| {
            let name = (*new_playlist).trim().to_string();
            if name.is_empty() {
                return;
            }
            let playlists = playlists.clone();
            let new_playlist = new_playlist.clone();
            spawn_local(async move {
                let _ = api::post_json("/api/playlists", &serde_json::json!({ "name": name })).await;
                if let Ok(list) = api::get::<Vec<Playlist>>("/api/playlists").await {
                    playlists.set(list);
                }
                new_playlist.set(String::new());
            });
        })
    };

    // Rescanner tous les dossiers déjà enregistrés.
    let on_scan = {
        let scan = scan.clone();
        let library = library.clone();
        let error = error.clone();
        Callback::from(move |_: MouseEvent| {
            let scan = scan.clone();
            let library = library.clone();
            let error = error.clone();
            spawn_local(async move {
                if let Err(message) = api::post_json("/api/scan", &serde_json::json!({})).await {
                    error.set(Some(message));
                    return;
                }
                wait_scan(scan, library).await;
            });
        })
    };

    // Retirer un dossier de la bibliothèque.
    let on_remove_folder = {
        let settings = settings.clone();
        let scan = scan.clone();
        let library = library.clone();
        let error = error.clone();
        Callback::from(move |path: String| {
            let settings = settings.clone();
            let scan = scan.clone();
            let library = library.clone();
            let error = error.clone();
            spawn_local(async move {
                let encoded = js_sys::encode_uri_component(&path)
                    .as_string()
                    .unwrap_or_default();
                match api::delete_as::<Settings>(&format!("/api/folders?path={encoded}")).await {
                    Ok(saved) => {
                        settings.set(saved);
                        wait_scan(scan, library).await;
                    }
                    Err(message) => error.set(Some(message)),
                }
            });
        })
    };

    // Ouvrir le navigateur de dossiers (serveur local, donc aussi vrai en Tauri).
    let on_open_browser = {
        let browser = browser.clone();
        let error = error.clone();
        Callback::from(move |_: MouseEvent| {
            let browser = browser.clone();
            let error = error.clone();
            spawn_local(async move {
                match api::get::<api::BrowseListing>("/api/browse").await {
                    Ok(listing) => browser.set(Some(listing)),
                    Err(message) => error.set(Some(message)),
                }
            });
        })
    };

    let load_dir = {
        let browser = browser.clone();
        let error = error.clone();
        Callback::from(move |path: Option<String>| {
            let browser = browser.clone();
            let error = error.clone();
            spawn_local(async move {
                let url = match path {
                    Some(path) => {
                        let encoded = js_sys::encode_uri_component(&path)
                            .as_string()
                            .unwrap_or_default();
                        format!("/api/browse?path={encoded}")
                    }
                    None => "/api/browse".to_string(),
                };
                match api::get::<api::BrowseListing>(&url).await {
                    Ok(listing) => browser.set(Some(listing)),
                    Err(message) => error.set(Some(message)),
                }
            });
        })
    };

    // Ajouter le dossier choisi à la bibliothèque.
    let choose_dir = {
        let browser = browser.clone();
        let settings = settings.clone();
        let scan = scan.clone();
        let library = library.clone();
        let error = error.clone();
        Callback::from(move |path: String| {
            browser.set(None);
            let settings = settings.clone();
            let scan = scan.clone();
            let library = library.clone();
            let error = error.clone();
            spawn_local(async move {
                let body = serde_json::json!({ "path": path });
                match api::post_json_as::<_, Settings>("/api/folders", &body).await {
                    Ok(saved) => {
                        settings.set(saved);
                        wait_scan(scan, library).await;
                    }
                    Err(message) => error.set(Some(message)),
                }
            });
        })
    };

    let folder_modal = if let Some(listing) = (*browser).clone() {
        let close = {
            let browser = browser.clone();
            Callback::from(move |_: MouseEvent| browser.set(None))
        };
        let stop = Callback::from(|event: MouseEvent| event.stop_propagation());
        let choose = {
            let choose_dir = choose_dir.clone();
            let path = listing.path.clone();
            Callback::from(move |_: MouseEvent| choose_dir.emit(path.clone()))
        };

        html! {
            <div class="modal-backdrop" onclick={close.clone()}>
                <div class="modal" onclick={stop}>
                    <div class="modal-head">
                        <h3>{ "Dossier de musique" }</h3>
                        <button class="modal-close" onclick={close} title="Fermer">{ "✕" }</button>
                    </div>
                    <p class="current-path" title={listing.path.clone()}>{ listing.path.clone() }</p>
                    <div class="quick-roots">
                        { for listing.roots.iter().map(|root| {
                            let load_dir = load_dir.clone();
                            let path = root.path.clone();
                            html! {
                                <button class="chip" onclick={Callback::from(move |_: MouseEvent| load_dir.emit(Some(path.clone())))}>
                                    { root.name.clone() }
                                </button>
                            }
                        }) }
                    </div>
                    <div class="folder-list">
                        { if let Some(parent) = listing.parent.clone() {
                            let load_dir = load_dir.clone();
                            html! {
                                <button class="folder-row is-up" onclick={Callback::from(move |_: MouseEvent| load_dir.emit(Some(parent.clone())))}>
                                    <span class="folder-mark">{ "⬑" }</span>
                                    <span>{ "Dossier parent" }</span>
                                </button>
                            }
                        } else { Html::default() } }
                        { for listing.dirs.iter().map(|dir| {
                            let load_dir = load_dir.clone();
                            let path = dir.path.clone();
                            html! {
                                <button class="folder-row" onclick={Callback::from(move |_: MouseEvent| load_dir.emit(Some(path.clone())))}>
                                    <span class="folder-mark">{ "▸" }</span>
                                    <span>{ dir.name.clone() }</span>
                                </button>
                            }
                        }) }
                        { if listing.dirs.is_empty() {
                            html! { <p class="hint folder-empty">{ "Aucun sous-dossier lisible ici : vérifie l'autorisation « Accès à tous les fichiers » de l'application." }</p> }
                        } else { Html::default() } }
                    </div>
                    <div class="modal-foot">
                        <span class="hint">{ "Le dossier est ajouté à ta bibliothèque, puis scanné." }</span>
                        <button class="btn" onclick={choose}>{ "Ajouter ce dossier" }</button>
                    </div>
                </div>
            </div>
        }
    } else {
        Html::default()
    };

    let on_import = {
        let importing = importing.clone();
        let library = library.clone();
        let local_entries = local_entries.clone();
        let local_mode = local_mode.clone();
        let error = error.clone();
        let storage_ok = storage_ok.clone();
        Callback::from(move |_: MouseEvent| {
            let importing = importing.clone();
            let library = library.clone();
            let local_entries = local_entries.clone();
            let local_mode = local_mode.clone();
            let error = error.clone();
            let storage_ok = storage_ok.clone();
            let progress_importing = importing.clone();
            let progress = Callback::from(move |(done, total, name): (u64, u64, String)| {
                progress_importing.set(Some((done, total, name)));
            });
            spawn_local(async move {
                match local::import(progress).await {
                    Ok(entries) => {
                        let tracks = local::to_tracks(&entries);
                        local_entries.set(entries);
                        library.set(Some(Library {
                            music_dirs: vec!["Cet appareil".to_string()],
                            scanned_at: None,
                            tracks,
                            errors: Vec::new(),
                        }));
                        local_mode.set(true);
                        local::set_mode(true);
                        storage_ok.set(Some(local::persist().await));
                    }
                    Err(message) => error.set(Some(message)),
                }
                importing.set(None);
            });
        })
    };

    let on_clear_local = {
        let library = library.clone();
        let local_entries = local_entries.clone();
        let error = error.clone();
        let storage_ok = storage_ok.clone();
        Callback::from(move |_: MouseEvent| {
            let library = library.clone();
            let local_entries = local_entries.clone();
            let error = error.clone();
            let storage_ok = storage_ok.clone();
            spawn_local(async move {
                match local::clear().await {
                    Ok(()) => {
                        local_entries.set(Vec::new());
                        library.set(Some(Library {
                            music_dirs: vec!["Cet appareil".to_string()],
                            scanned_at: None,
                            tracks: Vec::new(),
                            errors: Vec::new(),
                        }));
                        storage_ok.set(None);
                    }
                    Err(message) => error.set(Some(message)),
                }
            });
        })
    };

    let set_mode = {
        let local_mode = local_mode.clone();
        let library = library.clone();
        let local_entries = local_entries.clone();
        let error = error.clone();
        Callback::from(move |local_now: bool| {
            local_mode.set(local_now);
            local::set_mode(local_now);
            let library = library.clone();
            let local_entries = local_entries.clone();
            let error = error.clone();
            if local_now {
                let entries = local::meta();
                let tracks = local::to_tracks(&entries);
                local_entries.set(entries);
                library.set(Some(Library {
                    music_dirs: vec!["Cet appareil".to_string()],
                    scanned_at: None,
                    tracks,
                    errors: Vec::new(),
                }));
            } else {
                spawn_local(async move {
                    match api::get::<Library>("/api/library").await {
                        Ok(lib) => library.set(Some(lib)),
                        Err(message) => error.set(Some(message)),
                    }
                });
            }
        })
    };

    // ---- données dérivées ---------------------------------------------------
    let tracks: Vec<Track> = (*library)
        .as_ref()
        .map(|library| library.tracks.clone())
        .unwrap_or_default();
    let album_list = model::albums(&tracks);
    let artist_list = model::artists(&tracks);

    let needle = query.trim().to_lowercase();
    let filtered_albums: Vec<Album> = if needle.is_empty() {
        album_list.clone()
    } else {
        album_list
            .iter()
            .filter(|album| {
                album.title.to_lowercase().contains(&needle)
                    || album.artist.to_lowercase().contains(&needle)
                    || album
                        .tracks
                        .iter()
                        .any(|track| track.title.to_lowercase().contains(&needle))
            })
            .cloned()
            .collect()
    };

    let visible_tracks: Vec<Track> = if needle.is_empty() {
        tracks.clone()
    } else {
        tracks
            .iter()
            .filter(|track| {
                track.title.to_lowercase().contains(&needle)
                    || track.artist.to_lowercase().contains(&needle)
                    || track.album.to_lowercase().contains(&needle)
            })
            .cloned()
            .collect()
    };

    let current: Option<Track> = (*index).and_then(|i| queue.get(i).cloned());
    let active_id = current.as_ref().map(|track| track.id.clone());
    // Téléphone : liste compacte, sans pochette. La largeur de la fenêtre
    // décide aussi, pour ne dépendre que du rendu réel de l'appareil.
    let compact = compact_ui();

    // La section « Pistes » suit la file en cours : cliquer un autre album
    // remplace la liste au lieu de garder les mêmes morceaux à l'écran.
    let now_playing_tracks: Vec<Track> = if needle.is_empty() && !queue.is_empty() {
        (*queue).as_ref().clone()
    } else {
        visible_tracks.clone()
    };

    {
        let session_track = current.clone();
        let dependency = active_id.clone();
        use_effect_with(dependency, move |_| {
            if let Some(track) = session_track.as_ref() {
                let artwork = if track.id.starts_with("local:") {
                    String::new()
                } else {
                    model::cover_url(&track.album_id, &track.album)
                };
                local::media_session(&track.title, &track.artist, &track.album, &artwork);
                if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                    document.set_title(&format!("{} — {} · Walkman II", track.title, track.artist));
                }
            }
            || ()
        });
    }

    // Écran verrouillé Android : l'état part vers la MediaSession native, qui
    // n'existe que dans l'APK. La position n'est rafraîchie que toutes les 5 s.
    {
        let payload = serde_json::json!({
            "title": current.as_ref().map(|t| t.title.clone()).unwrap_or_default(),
            "artist": current.as_ref().map(|t| t.artist.clone()).unwrap_or_default(),
            "album": current.as_ref().map(|t| t.album.clone()).unwrap_or_default(),
            "playing": *playing,
            "position": *position,
            "duration": *duration,
        })
        .to_string();
        let key = format!("{payload}|{}", (*position / 5.0) as u64);
        use_effect_with(key, move |_| {
            local::native_update(&payload);
            || ()
        });
    }

    // ---- morceaux d'interface ----------------------------------------------
    let nav = html! {
        <nav class="nav">
            { for [
                (View::Home, "Accueil", "◉"),
                (View::Albums, "Albums", "▤"),
                (View::Artists, "Artistes", "☷"),
                (View::Playlists, "Playlists", "♫"),
                (View::Settings, "Réglages", "⚙"),
            ]
            .iter()
            .map(|(target, label, glyph)| {
                let view = view.clone();
                let target = *target;
                let active = *view == target;
                html! {
                    <button
                        class={classes!("nav-btn", active.then_some("is-active"))}
                        onclick={Callback::from(move |_: MouseEvent| view.set(target))}
                    >
                        <span class="nav-glyph">{ *glyph }</span>
                        <span class="nav-label">{ *label }</span>
                    </button>
                }
            }) }
        </nav>
    };

    let deck = html! {
        <div class={classes!("deck", (*playing).then_some("is-playing"))}>
            <div class="deck-body">
                <span class="reel reel-left"><span class="reel-hub" /></span>
                <span class="reel reel-right"><span class="reel-hub" /></span>
                <span class="tape-window" />
            </div>
            <div class="deck-meta">
                <span class="deck-title">
                    { current.as_ref().map(|t| t.title.clone()).unwrap_or_else(|| "Aucune bande".to_string()) }
                </span>
                <span class="deck-artist">
                    { current.as_ref().map(|t| t.artist.clone()).unwrap_or_default() }
                </span>
            </div>
            <div class="counter">{ model::fmt_time(*position) }</div>
        </div>
    };

    let rail = html! {
        <aside class="rail">
            <div class="brand">
                <span class="brand-mark">{ "◉◉" }</span>
                <span class="brand-name">{ "WALKMAN" }<em>{ "II" }</em></span>
            </div>
            { nav }
            { if *theme == Theme::Cassette { deck } else { Html::default() } }
            <div class="rail-foot">
                <span>{ format!("{} albums", album_list.len()) }</span>
                <span>{ format!("{} pistes", tracks.len()) }</span>
            </div>
        </aside>
    };

    let topbar = html! {
        <header class="topbar">
            <div class="search">
                <input
                    type="search"
                    placeholder="Rechercher un album, un artiste, un titre…"
                    value={(*query).clone()}
                    oninput={on_search}
                />
            </div>
            <div class="theme-switch">
                { for Theme::all().iter().map(|candidate| {
                    let set_theme = set_theme.clone();
                    let candidate = *candidate;
                    let active = *theme == candidate;
                    html! {
                        <button
                            class={classes!("theme-btn", active.then_some("is-active"))}
                            title={candidate.label()}
                            onclick={Callback::from(move |_: MouseEvent| set_theme.emit(candidate))}
                        >
                            <span class={classes!("swatch", format!("swatch-{}", candidate.key()))} />
                            <span class="theme-label">{ candidate.label() }</span>
                        </button>
                    }
                }) }
            </div>
        </header>
    };

    let hero = {
        let cover = current
            .as_ref()
            .map(|track| model::cover_url(&track.album_id, &track.album))
            .unwrap_or_default();
        let style = if cover.is_empty() {
            String::new()
        } else {
            format!("--hero: url('{cover}');")
        };
        html! {
            <section class="hero" style={style}>
                { if compact { Html::default() } else { html! {
                    <div class="hero-art" style={if cover.is_empty() { String::new() } else { format!("background-image:url('{cover}')") }} />
                } } }
                <div class="hero-text">
                    <p class="eyebrow">{ if *playing { "EN LECTURE" } else { "PRÊT" } }</p>
                    <h2>{ current.as_ref().map(|t| t.title.clone()).unwrap_or_else(|| "Choisis une piste".to_string()) }</h2>
                    <p class="hero-sub">{ current.as_ref().map(|t| format!("{} — {}", t.artist, t.album)).unwrap_or_default() }</p>
                </div>
            </section>
        }
    };

    let album_grid = html! {
        <div class="album-grid">
            { for filtered_albums.iter().map(|album| album_card(album, &start_album, compact)) }
        </div>
    };

    let folder_chips: Html = if settings.music_dirs.is_empty() {
        html! {
            <p class="hint">
                { "Aucun dossier pour l'instant. Clique sur « + Ajouter un dossier » pour choisir celui qui contient tes albums." }
            </p>
        }
    } else {
        html! {
            <div class="folder-chips">
                { for settings.music_dirs.iter().map(|dir| {
                    let on_remove_folder = on_remove_folder.clone();
                    let path = dir.clone();
                    html! {
                        <span class="folder-chip" title={dir.clone()}>
                            <span class="folder-name">{ folder_label(dir) }</span>
                            <button
                                class="chip-remove"
                                title="Retirer ce dossier"
                                onclick={Callback::from(move |event: MouseEvent| {
                                    event.stop_propagation();
                                    on_remove_folder.emit(path.clone());
                                })}
                            >{ "✕" }</button>
                        </span>
                    }
                }) }
            </div>
        }
    };

    let folder_status: Html = match (*scan).clone() {
        Some(status) if status.running => html! {
            <p class="scan-status">
                { format!("Scan en cours… {} / {}", status.scanned, status.total) }
            </p>
        },
        Some(status) => match status.message.clone() {
            Some(message) => html! { <p class="scan-status">{ message }</p> },
            None => Html::default(),
        },
        None => Html::default(),
    };

    let folders_panel = if *local_mode {
        Html::default()
    } else {
        html! {
            <section class="section folders">
                <div class="section-head">
                    <h2>{ "Dossiers musicaux" }</h2>
                    <div class="row">
                        <button class="btn" onclick={on_open_browser}>{ "+ Ajouter un dossier" }</button>
                        <button class="btn" onclick={on_scan}>{ "Rescanner" }</button>
                    </div>
                </div>
                { folder_chips }
                { folder_status }
            </section>
        }
    };

    let home = html! {
        <>
            { if *theme == Theme::Aurora { hero } else { Html::default() } }
            { folders_panel }
            <section class="section">
                <div class="section-head">
                    <h2>{ "Albums" }</h2>
                    <span class="section-count">{ filtered_albums.len() }</span>
                </div>
                { album_grid.clone() }
            </section>
            <section class="section">
                <div class="section-head">
                    <h2>{ "Pistes" }</h2>
                    <span class="section-count">{ now_playing_tracks.len() }</span>
                </div>
                { if let (true, Some(track)) = (needle.is_empty(), current.as_ref()) {
                    html! { <p class="hint">{ format!("En lecture : {} — {}", track.album, track.artist) }</p> }
                } else { Html::default() } }
                <div class="track-list">
                    { for now_playing_tracks.iter().take(14).enumerate().map(|(position_in_list, track)| {
                        let active = active_id.as_deref() == Some(track.id.as_str());
                        track_row(track, position_in_list, active, &play_track)
                    }) }
                </div>
            </section>
        </>
    };

    let albums_view = html! {
        <section class="section">
            <div class="section-head">
                <h2>{ "Albums" }</h2>
                <span class="section-count">{ filtered_albums.len() }</span>
            </div>
            { album_grid }
        </section>
    };

    let artists_view = html! {
        <section class="section">
            <div class="section-head">
                <h2>{ "Artistes" }</h2>
                <span class="section-count">{ artist_list.len() }</span>
            </div>
            <div class="artist-list">
                { for artist_list.iter().map(|artist| {
                    let library = library.clone();
                    let queue = queue.clone();
                    let index = index.clone();
                    let playing = playing.clone();
                    let name = artist.name.clone();
                    let on_click = Callback::from(move |_: MouseEvent| {
                        if let Some(lib) = (*library).as_ref() {
                            let tracks: Vec<Track> = lib
                                .tracks
                                .iter()
                                .filter(|track| track.artist == name)
                                .cloned()
                                .collect();
                            if !tracks.is_empty() {
                                queue.set(Rc::new(tracks));
                                index.set(Some(0));
                                playing.set(true);
                            }
                        }
                    });
                    html! {
                        <button class="artist-row" onclick={on_click}>
                            <span class="artist-name">{ artist.name.clone() }</span>
                            <span class="artist-meta">
                                { format!("{} albums · {} pistes", artist.albums, artist.tracks) }
                            </span>
                        </button>
                    }
                }) }
            </div>
        </section>
    };

    let playlist_detail: Vec<Track> = (*selected_playlist)
        .as_ref()
        .and_then(|id| playlists.iter().find(|playlist| &playlist.id == id))
        .map(|playlist| {
            playlist
                .track_ids
                .iter()
                .filter_map(|track_id| tracks.iter().find(|track| &track.id == track_id).cloned())
                .collect()
        })
        .unwrap_or_default();

    let playlists_view = html! {
        <section class="section">
            <div class="section-head">
                <h2>{ "Playlists" }</h2>
            </div>
            <div class="playlist-create">
                <input
                    type="text"
                    placeholder="Nom de la nouvelle playlist"
                    value={(*new_playlist).clone()}
                    oninput={{
                        let new_playlist = new_playlist.clone();
                        Callback::from(move |event: InputEvent| {
                            if let Some(input) = event.target_dyn_into::<HtmlInputElement>() {
                                new_playlist.set(input.value());
                            }
                        })
                    }}
                />
                <button class="btn" onclick={on_create_playlist}>{ "Créer" }</button>
            </div>
            <div class="playlist-list">
                { for playlists.iter().map(|playlist| {
                    let id = playlist.id.clone();
                    let name = playlist.name.clone();
                    let count = playlist.track_ids.len();
                    let selected = (*selected_playlist).as_deref() == Some(id.as_str());

                    let queue = queue.clone();
                    let index = index.clone();
                    let playing = playing.clone();
                    let all_tracks = tracks.clone();
                    let ids = playlist.track_ids.clone();
                    let on_play = Callback::from(move |_: MouseEvent| {
                        let playlist_tracks: Vec<Track> = ids
                            .iter()
                            .filter_map(|track_id| all_tracks.iter().find(|t| &t.id == track_id).cloned())
                            .collect();
                        if !playlist_tracks.is_empty() {
                            queue.set(Rc::new(playlist_tracks));
                            index.set(Some(0));
                            playing.set(true);
                        }
                    });

                    let selected_playlist = selected_playlist.clone();
                    let id_select = id.clone();
                    let on_select = Callback::from(move |_: MouseEvent| {
                        selected_playlist.set(Some(id_select.clone()));
                    });

                    let playlists_handle = playlists.clone();
                    let id_delete = id.clone();
                    let on_delete = Callback::from(move |_: MouseEvent| {
                        let playlists_handle = playlists_handle.clone();
                        let id = id_delete.clone();
                        spawn_local(async move {
                            let _ = api::delete(&format!("/api/playlists/{id}")).await;
                            if let Ok(list) = api::get::<Vec<Playlist>>("/api/playlists").await {
                                playlists_handle.set(list);
                            }
                        });
                    });

                    html! {
                        <div class={classes!("playlist-row", selected.then_some("is-selected"))}>
                            <button class="playlist-main" onclick={on_select}>
                                <span class="playlist-name">{ name }</span>
                                <span class="playlist-count">{ format!("{count} pistes") }</span>
                            </button>
                            <button class="icon-btn" onclick={on_play} title="Lire">{ "▶" }</button>
                            <button class="icon-btn danger" onclick={on_delete} title="Supprimer">{ "✕" }</button>
                        </div>
                    }
                }) }
            </div>

            { if selected_playlist.is_some() {
                let playlist_id = (*selected_playlist).clone().unwrap_or_default();
                let playlists_handle = playlists.clone();
                html! {
                    <div class="playlist-tracks">
                        <div class="section-head">
                            <h3>{ "Contenu" }</h3>
                            <span class="section-count">{ playlist_detail.len() }</span>
                        </div>
                        <div class="track-list">
                            { for playlist_detail.iter().map(|track| {
                                let playlists_handle = playlists_handle.clone();
                                let playlist_id = playlist_id.clone();
                                let track_id = track.id.clone();
                                let on_remove = Callback::from(move |event: MouseEvent| {
                                    event.stop_propagation();
                                    let playlists_handle = playlists_handle.clone();
                                    let url = format!("/api/playlists/{}/tracks?track_id={}", playlist_id, track_id);
                                    spawn_local(async move {
                                        let _ = api::delete(&url).await;
                                        if let Ok(list) = api::get::<Vec<Playlist>>("/api/playlists").await {
                                            playlists_handle.set(list);
                                        }
                                    });
                                });
                                html! {
                                    <div class="playlist-track">
                                        { track_row(track, 0, false, &play_track) }
                                        <button class="icon-btn danger" onclick={on_remove} title="Retirer">{ "✕" }</button>
                                    </div>
                                }
                            }) }
                        </div>
                    </div>
                }
            } else { Html::default() } }
        </section>
    };

    let settings_view = html! {
        <section class="section settings">
            <div class="section-head">
                <h2>{ "Réglages" }</h2>
            </div>

            <div class="setting">
                <label>{ "Bibliothèque de cet appareil (jogging)" }</label>
                <div class="row">
                    <button
                        class={classes!("btn", (!*local_mode).then_some("is-ghost"))}
                        onclick={{
                            let set_mode = set_mode.clone();
                            Callback::from(move |_: MouseEvent| set_mode.emit(false))
                        }}
                    >{ "PC (serveur)" }</button>
                    <button
                        class={classes!("btn", (*local_mode).then_some("is-ghost"))}
                        onclick={{
                            let set_mode = set_mode.clone();
                            Callback::from(move |_: MouseEvent| set_mode.emit(true))
                        }}
                    >{ "Cet appareil" }</button>
                    <button class="btn" onclick={on_import}>{ "Importer mes fichiers" }</button>
                </div>
                { if let Some((done, total, name)) = (*importing).clone() {
                    html! { <p class="scan-status">{ format!("Import {done}/{total} — {name}") }</p> }
                } else { Html::default() } }
                { if let Some(ok) = *storage_ok {
                    html! {
                        <p class="hint">
                            { if ok { "Stockage persistant accordé : Chrome ne supprimera pas l'import." } else { "Stockage persistant refusé : Chrome peut nettoyer l'import si l'espace manque." } }
                        </p>
                    }
                } else { Html::default() } }
                <p class="hint">
                    { "Choisis le dossier de musique du téléphone : les fichiers sont copiés une fois dans le navigateur, puis lus hors-ligne, écran verrouillé compris. L'import dédoublonne et ne touche pas aux originaux." }
                </p>
                <button class="icon-btn danger" onclick={on_clear_local}>{ "Vider l'import" }</button>
            </div>

            <div class="setting">
                <label>{ "Design" }</label>
                <div class="theme-cards">
                    { for Theme::all().iter().map(|candidate| {
                        let set_theme = set_theme.clone();
                        let candidate = *candidate;
                        let active = *theme == candidate;
                        html! {
                            <button
                                class={classes!("theme-card", active.then_some("is-active"))}
                                onclick={Callback::from(move |_: MouseEvent| set_theme.emit(candidate))}
                            >
                                <span class={classes!("swatch", format!("swatch-{}", candidate.key()))} />
                                <span class="theme-card-name">{ candidate.label() }</span>
                            </button>
                        }
                    }) }
                </div>
            </div>

            <div class="setting">
                <label>{ "Volume" }</label>
                <input
                    class="volume-wide"
                    type="range"
                    min="0"
                    max="1"
                    step="0.01"
                    value={format!("{:.2}", *volume)}
                    oninput={on_volume.clone()}
                    onchange={on_volume_commit.clone()}
                />
            </div>

            <div class="setting">
                <label>{ "Téléphone / jogging" }</label>
                <p class="hint">
                    { "Ouvre cette adresse dans Chrome sur ton téléphone, puis « Ajouter à l'écran d'accueil » pour l'installer. Le mode hors-ligne arrive avec l'import de tes fichiers." }
                </p>
            </div>
        </section>
    };

    let content = html! {
        <main class="content">
            { if *local_mode {
                html! { <div class="banner">{ "Mode hors-ligne : bibliothèque importée sur cet appareil." }</div> }
            } else { Html::default() } }
            { if *storage_denied {
                html! {
                    <div class="banner is-error">
                        { "Accès aux fichiers refusé : ouvre les réglages Android → Applications → Walkman II → Autorisations → « Accès à tous les fichiers », puis « Rescanner »." }
                    </div>
                }
            } else { Html::default() } }
            { if let Some(message) = (*error).clone() {
                html! { <div class="banner is-error">{ message }</div> }
            } else { Html::default() } }
            { if tracks.is_empty() && *ready {
                html! {
                    <div class="empty">
                        <h2>{ "Aucune piste" }</h2>
                        <p>{ "Ajoute un dossier musical depuis l'accueil (section « Dossiers musicaux »)." }</p>
                    </div>
                }
            } else { Html::default() } }
            { match *view {
                View::Home => home,
                View::Albums => albums_view,
                View::Artists => artists_view,
                View::Playlists => playlists_view,
                View::Settings => settings_view,
            } }
        </main>
    };

    let queue_panel = if *show_queue {
        html! {
            <aside class="queue-panel">
                <div class="queue-head">
                    <h3>{ "File d'attente" }</h3>
                    <button class="icon-btn" onclick={{
                        let show_queue = show_queue.clone();
                        Callback::from(move |_: MouseEvent| show_queue.set(false))
                    }}>{ "✕" }</button>
                </div>
                <div class="queue-list">
                    { for (*queue).iter().enumerate().map(|(position_in_queue, track)| {
                        let jump_to = jump_to.clone();
                        let active = *index == Some(position_in_queue);
                        html! {
                            <button
                                class={classes!("queue-row", active.then_some("is-active"))}
                                onclick={Callback::from(move |_: MouseEvent| jump_to.emit(position_in_queue))}
                            >
                                <span class="queue-no">{ format!("{:02}", position_in_queue + 1) }</span>
                                <span class="queue-title">{ track.title.clone() }</span>
                                <span class="queue-artist">{ track.artist.clone() }</span>
                            </button>
                        }
                    }) }
                </div>
            </aside>
        }
    } else {
        Html::default()
    };

    let vu = html! {
        <div class={classes!("vu", (*playing).then_some("is-playing"))}>
            <span class="vu-meter"><span class="vu-fill" /></span>
            <span class="vu-meter"><span class="vu-fill" /></span>
        </div>
    };

    let player = html! {
        <footer class="player">
            <audio
                ref={audio_ref}
                preload="metadata"
                onloadedmetadata={on_loaded}
                ontimeupdate={on_time}
                onended={on_ended}
                onerror={on_audio_error}
            />
            <div class="player-now">
                { if compact { Html::default() } else { html! {
                    <div
                        class={classes!("player-art", current.is_none().then_some("is-empty"))}
                        style={current.as_ref().map(|track| format!("background-image:url('{}')", model::cover_url(&track.album_id, &track.album))).unwrap_or_default()}
                    />
                } } }
                <div class="player-text">
                    <span class="player-title">
                        { current.as_ref().map(|track| track.title.clone()).unwrap_or_else(|| "Aucune piste".to_string()) }
                    </span>
                    <span class="player-sub">
                        { current.as_ref().map(|track| format!("{} — {}", track.artist, track.album)).unwrap_or_default() }
                    </span>
                </div>
            </div>

            <div class="player-center">
                <div class="transport">
                    <button
                        class={classes!("icon-btn", "transport-mode", (*shuffle).then_some("is-on"))}
                        title="Aléatoire"
                        onclick={on_shuffle}
                    >{ "⤨" }</button>
                    <button class="icon-btn" title="Morceau précédent" onclick={on_prev}>{ "⏮" }</button>
                    <button class="icon-btn" title="Retour 10 secondes" onclick={on_rewind}>{ "◀◀" }</button>
                    <button
                        class={classes!("play-btn", (*playing).then_some("is-playing"))}
                        title="Lecture / pause"
                        onclick={toggle_play}
                    >{ if *playing { "❚❚" } else { "▶" } }</button>
                    <button class="icon-btn" title="Avance 10 secondes" onclick={on_forward}>{ "▶▶" }</button>
                    <button class="icon-btn" title="Morceau suivant" onclick={on_next}>{ "⏭" }</button>
                    <button
                        class={classes!("icon-btn", "transport-mode", (*repeat != RepeatMode::Off).then_some("is-on"))}
                        title="Répéter"
                        onclick={on_repeat}
                    >{ "↻" }</button>
                </div>
                <div class="seek">
                    <span class="time">{ model::fmt_time(*position) }</span>
                    <input
                        type="range"
                        min="0"
                        max={format!("{:.1}", (*duration).max(1.0))}
                        step="0.5"
                        value={format!("{:.1}", *position)}
                        onchange={on_seek}
                    />
                    <span class="time">{ model::fmt_time(*duration) }</span>
                </div>
            </div>

            <div class="player-extra">
                { if *theme == Theme::Cassette { vu } else { Html::default() } }
                <button
                    class={classes!("icon-btn", (*show_queue).then_some("is-on"))}
                    title="File d'attente"
                    onclick={{
                        let show_queue = show_queue.clone();
                        Callback::from(move |_: MouseEvent| show_queue.set(!*show_queue))
                    }}
                >{ "☰" }</button>
                { if !*local_mode {
                    html! {
                        <select class="playlist-pick" value={(*playlist_target).clone()} onchange={on_add_to_playlist}>
                            <option value="">{ "Ajouter à…" }</option>
                            { for playlists.iter().map(|playlist| html! {
                                <option value={playlist.id.clone()}>{ playlist.name.clone() }</option>
                            }) }
                        </select>
                    }
                } else { Html::default() } }
                <input
                    class="volume"
                    type="range"
                    min="0"
                    max="1"
                    step="0.01"
                    value={format!("{:.2}", *volume)}
                    oninput={on_volume.clone()}
                    onchange={on_volume_commit.clone()}
                />
            </div>
        </footer>
    };

    html! {
        <div class="app">
            { rail }
            <div class="workspace">
                { topbar }
                { content }
            </div>
            { queue_panel }
            { player }
            { folder_modal }
        </div>
    }
}

/// Album de `track` dans `tracks`, et la place du morceau dedans : en fin
/// d'album, suivant / précédent ouvre l'album voisin tout seul au lieu de
/// mettre toute la bibliothèque dans la file.
fn album_group(tracks: &[Track], track: &Track) -> (Rc<Vec<Track>>, usize) {
    let album: Vec<Track> = tracks
        .iter()
        .filter(|candidate| candidate.album_id == track.album_id)
        .cloned()
        .collect();
    let index = album
        .iter()
        .position(|candidate| candidate.id == track.id)
        .unwrap_or(0);
    (Rc::new(album), index)
}

/// Android : l'interface reste compacte, sans pochette d'album, pour gagner
/// de la place sur l'écran du téléphone. Ailleurs, les pochettes restent.
fn compact_ui() -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let android = window
        .navigator()
        .user_agent()
        .map(|agent| agent.contains("Android"))
        .unwrap_or(false);
    let narrow = window
        .inner_width()
        .ok()
        .and_then(|width| width.as_f64())
        .map(|width| width > 0.0 && width < 900.0)
        .unwrap_or(false);
    android || narrow
}

fn album_card(
    album: &Album,
    start_album: &Callback<(Rc<Vec<Track>>, usize)>,
    compact: bool,
) -> Html {
    let tracks = Rc::new(album.tracks.clone());
    let on_start = {
        let start_album = start_album.clone();
        let tracks = tracks.clone();
        Callback::from(move |event: MouseEvent| {
            event.stop_propagation();
            start_album.emit((tracks.clone(), 0));
        })
    };

    let art = if compact {
        Html::default()
    } else {
        html! {
            <div
                class="album-art"
                style={format!("background-image:url('{}')", model::cover_url(&album.id, &album.title))}
            >
                <button class="album-play" onclick={on_start.clone()} title="Lire l'album">{ "▶" }</button>
                <span class="album-badge">{ album.tracks.len() }</span>
            </div>
        }
    };

    html! {
        <article class="album-card" onclick={on_start.clone()}>
            { art }
            <div class="album-meta">
                <h3 class="album-title">{ album.title.clone() }</h3>
                <p class="album-artist">{ album.artist.clone() }</p>
            </div>
            <span class="album-tracks">{ format!("{} pistes", album.tracks.len()) }</span>
        </article>
    }
}

fn track_row(
    track: &Track,
    number_in_list: usize,
    active: bool,
    on_play: &Callback<Track>,
) -> Html {
    let on_click = {
        let on_play = on_play.clone();
        let track = track.clone();
        Callback::from(move |_: MouseEvent| on_play.emit(track.clone()))
    };

    html! {
        <button class={classes!("track-row", active.then_some("is-active"))} onclick={on_click}>
            <span class="track-no">{ format!("{:02}", number_in_list + 1) }</span>
            <span class="track-title">{ track.title.clone() }</span>
            <span class="track-artist">{ track.artist.clone() }</span>
            <span class="track-format">{ track.format.to_uppercase() }</span>
            <span class="track-dur">{ model::fmt_time(track.duration_ms as f64 / 1000.0) }</span>
        </button>
    }
}
