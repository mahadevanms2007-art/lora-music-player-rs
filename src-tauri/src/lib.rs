pub mod api;
pub mod audio;
pub mod config;
pub mod desktop;
pub mod lyrics;
pub mod media_keys;
pub mod proxy_extras;
pub mod spotify;
pub mod state;
pub mod storage;
pub mod tray;
pub mod ytm;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use tauri::{Manager, WindowEvent};
use tracing::{error, info, warn};
use tracing_subscriber::EnvFilter;

use crate::config::AppPaths;
use crate::state::build_app_state;

pub(crate) struct CloseToTrayFlag(pub AtomicBool);
pub(crate) struct QuittingFlag(pub AtomicBool);

#[derive(Debug, Default)]
struct CliOptions {
    headless: bool,
    port: Option<u16>,
}

fn parse_cli_args() -> Result<CliOptions, String> {
    let mut opts = CliOptions::default();
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--headless" | "--serve" => opts.headless = true,
            "--port" => {
                let raw = args
                    .next()
                    .ok_or_else(|| "Missing port value after --port".to_string())?;
                let parsed = raw
                    .parse::<u16>()
                    .map_err(|_| format!("Invalid port value '{raw}'"))?;
                opts.port = Some(parsed);
            }
            _ => {
                if let Some(raw) = arg.strip_prefix("--port=") {
                    let parsed = raw
                        .parse::<u16>()
                        .map_err(|_| format!("Invalid port value '{raw}'"))?;
                    opts.port = Some(parsed);
                }
            }
        }
    }

    Ok(opts)
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

fn run_headless(cli_port: Option<u16>) {
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("Failed to initialize async runtime: {err}");
            std::process::exit(1);
        }
    };

    if let Err(err) = rt.block_on(async move {
        let paths = AppPaths::resolve()?;
        let state = build_app_state(paths)?;
        let preferred_port = match cli_port {
            Some(p) => p,
            None => state.settings.read().await.preferred_port,
        };

        let (listener, bound_port) = api::bind_listener(preferred_port).await?;
        *state.backend_port.write().await = bound_port;

        println!("Lora Music Player server running at http://127.0.0.1:{bound_port}/");
        info!("Headless server listening on http://127.0.0.1:{bound_port}/");

        tokio::select! {
            res = api::run_server(state, listener) => {
                res?;
            }
            sig = tokio::signal::ctrl_c() => {
                if let Err(e) = sig {
                    warn!("Ctrl+C signal listener error: {e}");
                }
                info!("Shutdown signal received, stopping server");
            }
        }
        Ok::<(), anyhow::Error>(())
    }) {
        eprintln!("Headless server error: {err:#}");
        std::process::exit(1);
    }
}

pub fn run() {
    init_tracing();

    let cli = match parse_cli_args() {
        Ok(opts) => opts,
        Err(err) => {
            eprintln!("Argument error: {err}");
            std::process::exit(2);
        }
    };

    if cli.headless {
        run_headless(cli.port);
        return;
    }

    let paths = match AppPaths::resolve() {
        Ok(p) => p,
        Err(err) => {
            error!("Failed to resolve application paths: {err:#}");
            std::process::exit(1);
        }
    };

    let app_state = match build_app_state(paths) {
        Ok(s) => s,
        Err(err) => {
            error!("Failed to initialize application state: {err:#}");
            std::process::exit(1);
        }
    };

    let (preferred_port, initial_close_to_tray) = {
        let s = app_state.settings.blocking_read();
        let port = cli.port.unwrap_or(s.preferred_port);
        (port, s.close_to_tray)
    };

    let setup_state = Arc::clone(&app_state);
    let close_state = Arc::clone(&app_state);

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            desktop::show_window(app);
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(app_state)
        .manage(CloseToTrayFlag(AtomicBool::new(initial_close_to_tray)))
        .manage(QuittingFlag(AtomicBool::new(false)))
        .setup(move |app| {
            let server_state = Arc::clone(&setup_state);
            let (listener, bound_port) = tauri::async_runtime::block_on(async move {
                let (listener, bound_port) = api::bind_listener(preferred_port).await?;
                *server_state.backend_port.write().await = bound_port;
                Ok::<_, anyhow::Error>((listener, bound_port))
            })
            .map_err(|e| std::io::Error::other(format!("Failed to bind local backend: {e:#}")))?;

            info!("Local Axum backend listening on http://127.0.0.1:{bound_port}/");

            let run_state = Arc::clone(&setup_state);
            tauri::async_runtime::spawn(async move {
                if let Err(err) = api::run_server(run_state, listener).await {
                    error!("Local Axum backend terminated with error: {err:#}");
                }
            });

            if let Err(err) = tray::setup_tray(app) {
                warn!("System tray unavailable: {err}");
            }

            media_keys::init_media_controls(app);

            Ok(())
        })
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() != "main" {
                    return;
                }
                let app = window.app_handle();
                let is_quitting = app
                    .try_state::<QuittingFlag>()
                    .map(|f| f.0.load(Ordering::Relaxed))
                    .unwrap_or(false);
                if is_quitting {
                    return;
                }

                let close_to_tray = close_state
                    .settings
                    .try_read()
                    .map(|s| s.close_to_tray)
                    .unwrap_or_else(|_| {
                        app.try_state::<CloseToTrayFlag>()
                            .map(|f| f.0.load(Ordering::Relaxed))
                            .unwrap_or(true)
                    });

                if close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            desktop::get_backend_url,
            desktop::get_settings,
            desktop::save_settings,
            desktop::get_tool_status,
            desktop::install_ytdlp,
            desktop::pick_music_folder,
            desktop::pick_audio_files,
            desktop::pick_download_dir,
            desktop::export_track_file,
            desktop::open_downloads_dir,
            desktop::open_data_dir,
            desktop::load_app_state,
            desktop::save_app_state,
            desktop::update_now_playing,
            desktop::show_main_window,
            desktop::quit_app,
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        error!("Tauri application error: {err}");
        std::process::exit(1);
    }
}
