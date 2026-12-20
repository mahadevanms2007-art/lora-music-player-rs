#[cfg(any(target_os = "linux", target_os = "windows"))]
mod platform {
    use std::sync::Mutex;
    use std::time::Duration;

    use souvlaki::{
        MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
        PlatformConfig,
    };
    use tauri::{App, AppHandle, Emitter, Manager};
    use tracing::{info, warn};

    use crate::tray::MEDIA_ACTION_EVENT;

    pub struct MediaControlsHandle(Mutex<Option<MediaControls>>);

    pub fn init_media_controls(app: &App) {
        #[cfg(target_os = "windows")]
        let hwnd = match app.get_webview_window("main") {
            Some(window) => match window.hwnd() {
                #[allow(clippy::unnecessary_cast)]
                Ok(h) => Some(h.0 as *mut std::ffi::c_void),
                Err(err) => {
                    warn!("Failed to retrieve HWND for Windows media controls: {err}");
                    app.manage(MediaControlsHandle(Mutex::new(None)));
                    return;
                }
            },
            None => {
                warn!("Main window not found during media controls init");
                app.manage(MediaControlsHandle(Mutex::new(None)));
                return;
            }
        };

        #[cfg(not(target_os = "windows"))]
        let hwnd = None;

        let config = PlatformConfig {
            dbus_name: "lora_music_player",
            display_name: "Lora Music Player",
            hwnd,
        };

        let mut controls = match MediaControls::new(config) {
            Ok(c) => c,
            Err(err) => {
                warn!("OS media controls unavailable: {err:?}");
                app.manage(MediaControlsHandle(Mutex::new(None)));
                return;
            }
        };

        let app_handle = app.handle().clone();
        if let Err(err) = controls.attach(move |event: MediaControlEvent| {
            handle_event(&app_handle, event);
        }) {
            warn!("Failed to attach OS media controls listener: {err:?}");
            app.manage(MediaControlsHandle(Mutex::new(None)));
            return;
        }

        info!("OS media controls initialized");
        app.manage(MediaControlsHandle(Mutex::new(Some(controls))));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_now_playing(
        app: &AppHandle,
        title: &str,
        artist: &str,
        album: &str,
        cover_url: &str,
        playing: bool,
        duration_sec: Option<f64>,
        position_sec: Option<f64>,
    ) {
        let Some(state) = app.try_state::<MediaControlsHandle>() else {
            return;
        };
        let Ok(mut guard) = state.0.lock() else {
            return;
        };
        let Some(controls) = guard.as_mut() else {
            return;
        };

        let clean_cover =
            if cover_url.starts_with("http://")
                || cover_url.starts_with("https://")
                || cover_url.starts_with("file://")
            {
                Some(cover_url)
            } else {
                None
            };

        let duration = duration_sec
            .filter(|d| d.is_finite() && *d > 0.0)
            .map(Duration::from_secs_f64);

        let metadata = MediaMetadata {
            title: (!title.is_empty()).then_some(title),
            artist: (!artist.is_empty()).then_some(artist),
            album: (!album.is_empty()).then_some(album),
            cover_url: clean_cover,
            duration,
        };

        if let Err(err) = controls.set_metadata(metadata) {
            warn!("Failed to update OS media metadata: {err:?}");
        }

        let progress = position_sec
            .filter(|p| p.is_finite() && *p >= 0.0)
            .map(|p| MediaPosition(Duration::from_secs_f64(p)));

        let playback = if title.is_empty() && !playing {
            MediaPlayback::Stopped
        } else if playing {
            MediaPlayback::Playing { progress }
        } else {
            MediaPlayback::Paused { progress }
        };

        if let Err(err) = controls.set_playback(playback) {
            warn!("Failed to update OS media playback state: {err:?}");
        }
    }

    fn handle_event(app: &AppHandle, event: MediaControlEvent) {
        match event {
            MediaControlEvent::Play => emit_str(app, "play"),
            MediaControlEvent::Pause => emit_str(app, "pause"),
            MediaControlEvent::Toggle => emit_str(app, "play_pause"),
            MediaControlEvent::Next => emit_str(app, "next"),
            MediaControlEvent::Previous => emit_str(app, "prev"),
            MediaControlEvent::Stop => emit_str(app, "stop"),
            MediaControlEvent::SetPosition(MediaPosition(dur)) => {
                let payload = serde_json::json!({
                    "action": "seek",
                    "positionSec": dur.as_secs_f64(),
                });
                if let Err(err) = app.emit_to("main", MEDIA_ACTION_EVENT, payload) {
                    warn!("Failed to emit seek media action: {err}");
                }
            }
            _ => {}
        }
    }

    fn emit_str(app: &AppHandle, action: &str) {
        if let Err(err) = app.emit_to("main", MEDIA_ACTION_EVENT, action) {
            warn!("Failed to emit media action '{action}': {err}");
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod platform {
    use tauri::{App, AppHandle};

    pub fn init_media_controls(_app: &App) {}

    #[allow(clippy::too_many_arguments)]
    pub fn update_now_playing(
        _app: &AppHandle,
        _title: &str,
        _artist: &str,
        _album: &str,
        _cover_url: &str,
        _playing: bool,
        _duration_sec: Option<f64>,
        _position_sec: Option<f64>,
    ) {
    }
}

pub use platform::{init_media_controls, update_now_playing};
