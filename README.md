# Lora Music Player (Rust Desktop Edition)

Cross-platform desktop port of **Lora Music Player** built with **Rust**, **Tauri v2**, and **Axum** — no Python runtime required. Ships native Linux and Windows desktop builds with an embedded local HTTP/Range streaming backend, OS media integration, and a `--headless` server mode.

## Features

- **Glassmorphic Vinyl Player**: Spinning turntable platter with interactive scratching, dynamic cover-art color extraction, audio-reactive radial visualizer, and 10-band Web Audio equalizer.
- **Pure-Rust YouTube Music Backend**: Direct InnerTube (`WEB_REMIX`) client in Rust for search, charts/home shelves, albums, watch-playlist radio, artist portraits, and personalized For You dashboard (`Daily Mix 01-04`, `Quick Picks`, `Related`, `Genre Picks`, `New Releases`).
- **HTTP Range Streaming Proxy & Caching**: Local Axum proxy (`200`/`206`/`416`) forwarding byte ranges for smooth seeking, with local disk cache hits served directly.
- **Managed Standalone `yt-dlp` Installer**: Resolves streams via `yt-dlp` (with pure-Rust InnerTube player fallback) and downloads/updates the official standalone `yt-dlp` binary for Linux/Windows directly from **Settings** (plus optional `ffmpeg` detection).
- **Multi-Source Synced Lyrics**: LRCLIB + NetEase Cloud Music fetcher with atomic disk `.lrc` cache and optional line-by-line translation proxy.
- **Built-in Proxies**: SponsorBlock segment skipping (`/api/sponsorblock/{video_id}`) and SSRF-protected album-art CORS proxy (`/api/cover`).
- **Library, Playlists & Stats**: Local file/folder scanning (MP3, FLAC, M4A, AAC, WAV, OGG, Opus) with sibling `.lrc` detection, custom playlists, offline caching, disk export, and persistent listening stats stored in OS app data (`state.json`).
- **Desktop Integration**: System tray with close-to-tray behavior, single-instance focus, native file/folder dialogs, and OS media controls (**MPRIS** on Linux, **SMTC** on Windows).
- **Headless Mode**: Run the embedded Axum API and UI without opening a desktop window via `--headless`.

## Architecture

No Node.js build step is required for the frontend; `ui/` is vanilla HTML/CSS/JS bundled by Tauri and embedded with `rust-embed` for `--headless` mode.

| Path | Responsibility |
| --- | --- |
| `src-tauri/src/main.rs` | Binary entrypoint (`lora-music-player`) |
| `src-tauri/src/lib.rs` | Tracing init, CLI flag handling (`--headless`, `--port`), Tauri app setup |
| `src-tauri/src/desktop.rs` | Tauri IPC commands (settings, tools, native dialogs, state backup, now-playing) |
| `src-tauri/src/tray.rs` | System tray menu and tooltip updates |
| `src-tauri/src/media_keys.rs` | OS media controls via `souvlaki` (Linux MPRIS / Windows SMTC) |
| `src-tauri/src/config.rs` | OS app-data path resolution (`LORA_DATA_DIR` override) and atomic `Settings` |
| `src-tauri/src/storage.rs` | Atomic persistent state store (`state.json` for playlists, stats, favorites) |
| `src-tauri/src/state.rs` | Shared `AppState`, HTTP client, local library scanner with UUID file tokens |
| `src-tauri/src/api/` | Axum router (`mod.rs`), YTM routes (`ytm_routes.rs`), media/range routes (`media_routes.rs`), system/settings/state routes (`system_routes.rs`) |
| `src-tauri/src/ytm/` | Pure-Rust InnerTube client (`mod.rs`), types (`types.rs`), response parser (`parser.rs`), dashboard builder (`dashboard.rs`) |
| `src-tauri/src/audio/` | Stream resolver (`resolver.rs`), Range streaming proxy (`proxy.rs`), downloader (`downloader.rs`), standalone `yt-dlp`/`ffmpeg` manager (`tools.rs`) |
| `src-tauri/src/lyrics/` | Multi-source lyrics engine (`mod.rs`), LRCLIB (`lrclib.rs`), NetEase (`netease.rs`), disk cache (`cache.rs`) |
| `src-tauri/src/proxy_extras.rs` | SponsorBlock fetcher, translation proxy, SSRF-safe cover-art CORS proxy |
| `ui/` | Glassmorphic frontend (`index.html`, `styles.css`, `js/desktop-bridge.js`, `js/app.js`, visualizer, metadata, offline store, stats, color extraction) |

## Building from Source

Prerequisites: **Rust (stable)** via [rustup](https://rustup.rs) and platform WebView libraries. TLS uses `rustls`, so system OpenSSL headers are only needed if required by transitive Linux packages.

### Linux

Run the dependency helper script (detects `pacman`, `apt`, and `dnf`, supports `-y`/`--yes` and `--no-optional`):

```bash
./scripts/setup-linux.sh
```

Or install manually:

**Arch Linux**

```bash
sudo pacman -S --needed webkit2gtk-4.1 libayatana-appindicator gtk3 librsvg base-devel curl wget file openssl pkgconf alsa-lib dbus patchelf yt-dlp ffmpeg
```

**Ubuntu / Debian**

```bash
sudo apt-get update
sudo apt-get install -y libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf libasound2-dev libdbus-1-dev libssl-dev libxdo-dev pkg-config build-essential curl wget file yt-dlp ffmpeg
```

**Fedora**

```bash
sudo dnf install -y webkit2gtk4.1-devel libappindicator-gtk3-devel librsvg2-devel patchelf alsa-lib-devel dbus-devel openssl-devel libxdo-devel pkgconf-pkg-config gcc gcc-c++ make curl wget file yt-dlp ffmpeg-free
```

Build and run:

```bash
# Check & test Rust backend
cargo check --manifest-path src-tauri/Cargo.toml --all-targets
cargo test --manifest-path src-tauri/Cargo.toml --lib

# Build desktop binary
cargo build --manifest-path src-tauri/Cargo.toml --release

# Or build installers (.AppImage / .deb) with Tauri CLI
npx --yes @tauri-apps/cli@^2 build --bundles appimage,deb
```

### Windows

1. Install **Rust (stable, MSVC toolchain)** and the **Visual Studio C++ Build Tools** (Desktop development with C++).
2. Ensure **Microsoft Edge WebView2 Runtime** is installed (preinstalled on Windows 11 and current Windows 10).
3. Build from PowerShell:

```powershell
cargo build --manifest-path src-tauri/Cargo.toml --release

# Or build installers (.exe NSIS / .msi) with Tauri CLI
npx --yes @tauri-apps/cli@^2 build --bundles nsis,msi
```

Optional: `yt-dlp` can be installed/updated later from **Settings** inside the app; `ffmpeg` is optional and detected on `PATH` or `~/.spotdl/`.

## Headless Server Mode

Run the Rust API server and embedded UI in a browser without creating a desktop window:

```bash
lora-music-player --headless --port 48124
```

Then open `http://127.0.0.1:48124/`. Set `LORA_DATA_DIR` to store config, downloads, lyrics cache, and `state.json` in a custom directory.

## CI/CD & Release Formats

- **CI** ([`.github/workflows/ci.yml`](.github/workflows/ci.yml)): runs `cargo check --all-targets`, `cargo test --lib`, and `cargo clippy --all-targets --no-deps -- -D warnings` on `ubuntu-22.04` and `windows-latest` for pushes to `main` and pull requests.
- **Release** ([`.github/workflows/release.yml`](.github/workflows/release.yml)):
  - Tag pushes matching `v*` publish a GitHub Release via `tauri-apps/tauri-action@v0`.
  - Manual `workflow_dispatch` runs build and upload workflow artifacts via `actions/upload-artifact@v4`.
  - Output formats:
    - Linux (`ubuntu-22.04`): `.AppImage`, `.deb`
    - Windows (`windows-latest`): `.exe` (NSIS), `.msi`

## Credits

Ported from the original [lora-music-player](https://github.com/mahadevanms2007-art/lora-music-player) project (Python/Flask backend + C# Windows launcher).
