use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use futures_util::StreamExt;
use serde::Serialize;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tracing::{info, warn};

const MIN_YTDLP_BYTES: u64 = 500 * 1024;
const VERSION_TIMEOUT: Duration = Duration::from_secs(6);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, Serialize)]
pub struct ToolInfo {
    pub installed: bool,
    pub path: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolStatus {
    pub ytdlp: ToolInfo,
    pub ffmpeg: ToolInfo,
}

/// Applies platform-specific process options (hides console windows on Windows).
pub fn configure_command(cmd: &mut Command) {
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW prevents a console window from flashing for helper binaries.
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn ytdlp_binary_name() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    }
}

fn ffmpeg_binary_name() -> &'static str {
    if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|meta| meta.is_file())
        .unwrap_or(false)
}

fn search_path_env(binary_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary_name);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub fn find_ytdlp(bin_dir: &Path) -> Option<PathBuf> {
    let name = ytdlp_binary_name();

    let managed = bin_dir.join(name);
    if is_executable_file(&managed) {
        return Some(managed);
    }

    if let Some(home) = dirs::home_dir() {
        let local_bin = home.join(".local").join("bin").join(name);
        if is_executable_file(&local_bin) {
            return Some(local_bin);
        }
    }

    if let Some(found) = search_path_env(name) {
        return Some(found);
    }

    #[cfg(windows)]
    {
        if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") {
            let candidate = PathBuf::from(local_app_data)
                .join("Lora")
                .join("bin")
                .join("yt-dlp.exe");
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }

    None
}

pub fn find_ffmpeg(bin_dir: &Path) -> Option<PathBuf> {
    let name = ffmpeg_binary_name();

    let managed = bin_dir.join(name);
    if is_executable_file(&managed) {
        return Some(managed);
    }

    if let Some(found) = search_path_env(name) {
        return Some(found);
    }

    if let Some(home) = dirs::home_dir() {
        let spotdl = home.join(".spotdl").join(name);
        if is_executable_file(&spotdl) {
            return Some(spotdl);
        }

        let local_bin = home.join(".local").join("bin").join(name);
        if is_executable_file(&local_bin) {
            return Some(local_bin);
        }
    }

    None
}

async fn probe_version(path: &Path, flag: &str) -> Option<String> {
    let mut cmd = Command::new(path);
    cmd.arg(flag)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    configure_command(&mut cmd);

    let output = tokio::time::timeout(VERSION_TIMEOUT, cmd.output())
        .await
        .ok()?
        .ok()?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    stdout
        .lines()
        .chain(stderr.lines())
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| line.chars().take(120).collect())
}

async fn inspect_tool(path: Option<PathBuf>, version_flag: &str) -> ToolInfo {
    let Some(path) = path else {
        return ToolInfo {
            installed: false,
            path: None,
            version: None,
        };
    };
    let version = probe_version(&path, version_flag).await;
    ToolInfo {
        installed: true,
        path: Some(path.to_string_lossy().into_owned()),
        version,
    }
}

pub async fn tool_status(bin_dir: &Path) -> ToolStatus {
    let (ytdlp, ffmpeg) = tokio::join!(
        inspect_tool(find_ytdlp(bin_dir), "--version"),
        inspect_tool(find_ffmpeg(bin_dir), "-version"),
    );
    ToolStatus { ytdlp, ffmpeg }
}

fn ytdlp_download_spec() -> anyhow::Result<(&'static str, &'static str)> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        return Ok((
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux",
            "yt-dlp",
        ));
    }
    #[cfg(all(target_os = "linux", target_arch = "aarch64"))]
    {
        return Ok((
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux_aarch64",
            "yt-dlp",
        ));
    }
    #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
    {
        return Ok((
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe",
            "yt-dlp.exe",
        ));
    }
    #[cfg(all(target_os = "windows", target_arch = "aarch64"))]
    {
        return Ok((
            "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_arm64.exe",
            "yt-dlp.exe",
        ));
    }
    #[allow(unreachable_code)]
    Err(anyhow::anyhow!(
        "Automatic yt-dlp install is not configured for this OS/architecture"
    ))
}

pub async fn install_ytdlp(http: &reqwest::Client, bin_dir: &Path) -> anyhow::Result<ToolInfo> {
    let (url, file_name) = ytdlp_download_spec()?;
    tokio::fs::create_dir_all(bin_dir).await?;

    let dest_path = bin_dir.join(file_name);
    let tmp_path = bin_dir.join(format!(".{file_name}.tmp.{}", uuid::Uuid::new_v4()));

    info!(url = %url, dest = %dest_path.display(), "Downloading standalone yt-dlp binary");

    let write_res: anyhow::Result<u64> = async {
        let resp = http
            .get(url)
            .timeout(DOWNLOAD_TIMEOUT)
            .send()
            .await?
            .error_for_status()?;

        let mut file = tokio::fs::File::create(&tmp_path).await?;
        let mut total_bytes: u64 = 0;
        let mut stream = resp.bytes_stream();

        while let Some(chunk) = stream.next().await {
            let chunk = chunk?;
            file.write_all(&chunk).await?;
            total_bytes += chunk.len() as u64;
        }

        file.flush().await?;
        file.sync_all().await?;
        drop(file);

        if total_bytes <= MIN_YTDLP_BYTES {
            anyhow::bail!(
                "Downloaded yt-dlp binary is unexpectedly small ({total_bytes} bytes)"
            );
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = std::fs::Permissions::from_mode(0o755);
            tokio::fs::set_permissions(&tmp_path, perms).await?;
        }

        Ok(total_bytes)
    }
    .await;

    if let Err(err) = write_res {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err);
    }

    if let Err(err) = tokio::fs::rename(&tmp_path, &dest_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return Err(err.into());
    }

    let version = probe_version(&dest_path, "--version").await;
    if version.is_none() {
        warn!(path = %dest_path.display(), "Installed yt-dlp did not report a version");
    } else {
        info!(path = %dest_path.display(), version = ?version, "Installed yt-dlp successfully");
    }

    Ok(ToolInfo {
        installed: true,
        path: Some(dest_path.to_string_lossy().into_owned()),
        version,
    })
}
