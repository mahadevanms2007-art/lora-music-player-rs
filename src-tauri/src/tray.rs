use std::sync::atomic::Ordering;

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    App, AppHandle, Emitter, Manager,
};
use tracing::{info, warn};

use crate::desktop;

pub const TRAY_ID: &str = "lora-tray";
pub const MEDIA_ACTION_EVENT: &str = "lora://media-action";

pub fn setup_tray(app: &App) -> tauri::Result<()> {
    let show = MenuItem::with_id(app, "show", "Show Lora", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let play_pause = MenuItem::with_id(app, "play_pause", "Play / Pause", true, None::<&str>)?;
    let next = MenuItem::with_id(app, "next", "Next Track", true, None::<&str>)?;
    let prev = MenuItem::with_id(app, "prev", "Previous Track", true, None::<&str>)?;
    let mute = MenuItem::with_id(app, "mute", "Mute / Unmute", true, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let downloads = MenuItem::with_id(app, "downloads", "Open Downloads", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show,
            &sep1,
            &play_pause,
            &next,
            &prev,
            &mute,
            &sep2,
            &downloads,
            &quit,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Lora Music Player")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => desktop::show_window(app),
            "play_pause" => emit_media_action(app, "play_pause"),
            "next" => emit_media_action(app, "next"),
            "prev" => emit_media_action(app, "prev"),
            "mute" => emit_media_action(app, "mute"),
            "downloads" => {
                let handle = app.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = desktop::open_downloads_dir_inner(&handle).await {
                        warn!("Failed to open downloads directory from tray: {err}");
                    }
                });
            }
            "quit" => {
                if let Some(flag) = app.try_state::<crate::QuittingFlag>() {
                    flag.0.store(true, Ordering::Relaxed);
                }
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                desktop::toggle_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    } else {
        warn!("No default window icon configured; creating tray without explicit icon");
    }

    builder.build(app)?;
    info!("System tray initialized");
    Ok(())
}

pub fn update_tooltip(app: &AppHandle, text: &str) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Err(err) = tray.set_tooltip(Some(text)) {
            warn!("Failed to update tray tooltip: {err}");
        }
    }
}

pub fn emit_media_action(app: &AppHandle, action: &str) {
    if let Err(err) = app.emit_to("main", MEDIA_ACTION_EVENT, action) {
        warn!("Failed to emit media action '{action}': {err}");
    }
}
