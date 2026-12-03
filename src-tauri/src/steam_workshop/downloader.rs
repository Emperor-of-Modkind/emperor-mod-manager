//! Desktop Steam Workshop 4-tier hybrid downloader:
//! 1. Legacy direct `file_url` (HTTP stream)
//! 2. Local Steam Workshop cache (`steamapps/workshop/content/<appid>/<id>`)
//! 3. `steamcmd` anonymous download (`+workshop_download_item`)
//! 4. Steam client subscribe (`steam://url/CommunityFilePage/<id>`) + ACF/folder watcher fallback.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, BufWriter};
use tokio::process::Command;

use crate::config::Paths;
use crate::steam_workshop::local_import::{dir_has_entries, find_local_workshop_item};
use crate::steam_workshop::SteamWorkshopItem;

#[cfg(target_os = "linux")]
const STEAMCMD_DOWNLOAD_URL: &str =
    "https://steamcdn-a.akamaihd.net/client/installer/steamcmd_linux.tar.gz";
#[cfg(target_os = "windows")]
const STEAMCMD_DOWNLOAD_URL: &str =
    "https://steamcdn-a.akamaihd.net/client/installer/steamcmd.zip";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SteamCmdStatus {
    pub installed: bool,
    pub path: Option<String>,
    /// `"custom" | "managed" | "system"`
    pub source: Option<String>,
    /// Saved Steam account name for authenticated SteamCMD downloads (`None` = anonymous).
    #[serde(default)]
    pub username: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SteamCmdLoginResult {
    Success { status: SteamCmdStatus },
    NeedsGuardCode { message: String },
    InvalidCredentials { message: String },
    #[serde(rename = "missing_32bit_libs")]
    Missing32BitLibs { message: String },
    Failed { message: String },
}

#[derive(Debug)]
pub enum SteamCmdDownloadError {
    OwnershipRequired(String),
    SessionExpired(String),
    NotInstalled,
    Cancelled,
    Missing32BitLibs(String),
    Failed(String),
}

impl std::fmt::Display for SteamCmdDownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::OwnershipRequired(msg) => write!(f, "Steam ownership required: {msg}"),
            Self::SessionExpired(msg) => write!(f, "SteamCMD session expired: {msg}"),
            Self::NotInstalled => write!(f, "steamcmd is not installed"),
            Self::Cancelled => write!(f, "Download cancelled"),
            Self::Missing32BitLibs(msg) => write!(f, "steamcmd failed to start (32-bit runtime missing): {msg}"),
            Self::Failed(msg) => write!(f, "steamcmd download failed: {msg}"),
        }
    }
}

impl std::error::Error for SteamCmdDownloadError {}

pub enum SteamDownloadOutcome {
    Archive(PathBuf),
    Directory(PathBuf),
}

/// Directory where Emperor installs its managed copy of `steamcmd`.
pub fn managed_steamcmd_dir(paths: &Paths) -> PathBuf {
    paths.data_dir.join("tools").join("steamcmd")
}

/// Persistent isolated `HOME` directory for `steamcmd` so it never reads or
/// overwrites the user's desktop Steam client config (e.g. `libraryfolders.vdf`).
pub fn isolated_steamcmd_home(paths: &Paths) -> PathBuf {
    paths.data_dir.join("tools").join("steamcmd_home")
}

/// Expected executable path inside the managed `steamcmd` directory.
pub fn managed_steamcmd_bin(paths: &Paths) -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        managed_steamcmd_dir(paths).join("steamcmd.exe")
    }
    #[cfg(not(target_os = "windows"))]
    {
        managed_steamcmd_dir(paths).join("steamcmd.sh")
    }
}

/// Detect `steamcmd` from custom path, managed Emperor tools dir, or system `PATH`.
pub fn detect_steamcmd(
    paths: &Paths,
    custom_path: Option<&str>,
    username: Option<&str>,
) -> SteamCmdStatus {
    let saved_user = username
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    if let Some(raw) = custom_path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = PathBuf::from(raw);
        if p.is_file() {
            return SteamCmdStatus {
                installed: true,
                path: Some(p.to_string_lossy().to_string()),
                source: Some("custom".into()),
                username: saved_user,
            };
        }
    }

    let managed = managed_steamcmd_bin(paths);
    if managed.is_file() {
        return SteamCmdStatus {
            installed: true,
            path: Some(managed.to_string_lossy().to_string()),
            source: Some("managed".into()),
            username: saved_user,
        };
    }

    if let Some(sys) = find_in_path() {
        return SteamCmdStatus {
            installed: true,
            path: Some(sys.to_string_lossy().to_string()),
            source: Some("system".into()),
            username: saved_user,
        };
    }

    SteamCmdStatus {
        installed: false,
        path: None,
        source: None,
        username: saved_user,
    }
}

fn find_in_path() -> Option<PathBuf> {
    let candidates: &[&str] = if cfg!(target_os = "windows") {
        &["steamcmd.exe", "steamcmd"]
    } else {
        &["steamcmd", "steamcmd.sh"]
    };
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        for name in candidates {
            let full = dir.join(name);
            if full.is_file() {
                return Some(full);
            }
        }
    }
    None
}

/// Download and extract Valve's official `steamcmd` bootstrapper into Emperor's managed tools dir.
pub async fn install_managed_steamcmd(
    paths: &Paths,
    username: Option<&str>,
) -> Result<SteamCmdStatus> {
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        let _ = (paths, username);
        bail!("Managed steamcmd installation is only supported on Linux and Windows.");
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    {
        let dir = managed_steamcmd_dir(paths);
        fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;

        let client = reqwest::Client::builder()
            .user_agent("emperor-mod-manager/1.0")
            .timeout(Duration::from_secs(120))
            .build()
            .context("build HTTP client for steamcmd download")?;

        let resp = client
            .get(STEAMCMD_DOWNLOAD_URL)
            .send()
            .await
            .context("download steamcmd archive")?;
        if !resp.status().is_success() {
            bail!(
                "Failed to download steamcmd (HTTP {})",
                resp.status().as_u16()
            );
        }
        let bytes = resp.bytes().await.context("read steamcmd archive bytes")?;

        #[cfg(target_os = "linux")]
        {
            let gz = flate2::read::GzDecoder::new(&bytes[..]);
            let mut archive = tar::Archive::new(gz);
            archive
                .unpack(&dir)
                .with_context(|| format!("extract steamcmd_linux.tar.gz to {}", dir.display()))?;
            use std::os::unix::fs::PermissionsExt;
            let bin = managed_steamcmd_bin(paths);
            if bin.is_file() {
                let mut perms = fs::metadata(&bin)?.permissions();
                perms.set_mode(0o755);
                fs::set_permissions(&bin, perms)?;
            }
        }

        #[cfg(target_os = "windows")]
        {
            let cursor = std::io::Cursor::new(&bytes[..]);
            let mut archive = zip::ZipArchive::new(cursor).context("open steamcmd.zip")?;
            archive
                .extract(&dir)
                .with_context(|| format!("extract steamcmd.zip to {}", dir.display()))?;
        }

        let status = detect_steamcmd(paths, None, username);
        if !status.installed {
            bail!("steamcmd archive extracted but executable was not found");
        }
        Ok(status)
    }
}

/// Check if a local Steam Workshop copy is fresh enough to stage directly (Tier 2).
pub fn is_local_cache_fresh(local_time_updated: u64, remote_time_updated: u64) -> bool {
    if remote_time_updated == 0 {
        return true;
    }
    if local_time_updated == 0 {
        return false;
    }
    local_time_updated >= remote_time_updated
}

/// Tier 1: Download a legacy direct `file_url` via HTTP stream.
pub async fn download_legacy_file_url<F>(
    file_url: &str,
    dest: &Path,
    cancel: Arc<AtomicBool>,
    mut on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(u64, Option<u64>),
{
    let client = reqwest::Client::builder()
        .user_agent("emperor-mod-manager/1.0")
        .timeout(Duration::from_secs(300))
        .build()
        .context("build HTTP client")?;

    let resp = client
        .get(file_url)
        .send()
        .await
        .context("Steam legacy file_url request failed")?;
    if !resp.status().is_success() {
        bail!(
            "Steam legacy file_url download failed (HTTP {})",
            resp.status().as_u16()
        );
    }

    let total = resp.content_length();
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let file = tokio::fs::File::create(dest).await?;
    let mut writer = BufWriter::new(file);
    let mut stream = resp.bytes_stream();
    let mut downloaded = 0u64;

    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            let _ = tokio::fs::remove_file(dest).await;
            bail!("Download cancelled");
        }
        let data = chunk.context("read legacy file_url stream")?;
        writer.write_all(&data).await?;
        downloaded += data.len() as u64;
        on_progress(downloaded, total);
    }
    writer.flush().await?;
    Ok(dest.to_path_buf())
}

/// Classify `steamcmd` download output into structured error kinds.
pub fn classify_steamcmd_output(
    output: &str,
    authenticated: bool,
) -> Option<SteamCmdDownloadError> {
    let lower = output.to_ascii_lowercase();
    if lower.contains("no such file or directory") && lower.contains("linux32/steamcmd") {
        return Some(SteamCmdDownloadError::Missing32BitLibs(
            "Install 32-bit glibc (e.g. lib32-glibc on Arch or libc6:i386 on Debian/Ubuntu)."
                .into(),
        ));
    }
    if authenticated
        && (lower.contains("invalid password")
            || lower.contains("cached credentials")
            || lower.contains("account logon denied")
            || lower.contains("two-factor code")
            || lower.contains("invalid login auth code"))
    {
        return Some(SteamCmdDownloadError::SessionExpired(
            "Your SteamCMD session expired. Open Settings → SteamCMD Setup to sign in again."
                .into(),
        ));
    }
    if lower.contains("access denied")
        || lower.contains("no subscription")
        || lower.contains("not subscribed")
        || lower.contains("invalid password")
        || lower.contains("requires ownership")
        || lower.contains("failed (failure)")
    {
        return Some(SteamCmdDownloadError::OwnershipRequired(if authenticated {
            "This Steam account does not own the game or cannot download this Workshop item."
                .into()
        } else {
            "This game does not allow anonymous SteamCMD workshop downloads.".into()
        }));
    }
    if lower.contains("error! download item") || lower.contains("error! timed out") {
        let line = output
            .lines()
            .find(|l| l.to_ascii_lowercase().contains("error!"))
            .unwrap_or("steamcmd reported a download error");
        return Some(SteamCmdDownloadError::Failed(line.trim().to_string()));
    }
    None
}

/// Classify `steamcmd` login/session-test output into a structured `SteamCmdLoginResult`.
pub fn classify_steamcmd_login_output(
    output: &str,
    status_on_success: SteamCmdStatus,
) -> SteamCmdLoginResult {
    let lower = output.to_ascii_lowercase();
    if lower.contains("no such file or directory") && lower.contains("linux32/steamcmd") {
        return SteamCmdLoginResult::Missing32BitLibs {
            message:
                "Install 32-bit glibc (e.g. lib32-glibc on Arch or libc6:i386 on Debian/Ubuntu)."
                    .into(),
        };
    }
    if lower.contains("logged in ok") || lower.contains("waiting for user info...ok") {
        return SteamCmdLoginResult::Success {
            status: status_on_success,
        };
    }
    if lower.contains("account logon denied")
        || lower.contains("two-factor code")
        || lower.contains("invalid login auth code")
        || lower.contains("steam guard")
        || lower.contains("enter the current code")
        || lower.contains("need two-factor")
    {
        return SteamCmdLoginResult::NeedsGuardCode {
            message: "Steam requires a 5-character Steam Guard code (check your email or Steam Mobile Authenticator)."
                .into(),
        };
    }
    if lower.contains("invalid password") {
        return SteamCmdLoginResult::InvalidCredentials {
            message: "Invalid Steam username or password.".into(),
        };
    }
    if lower.contains("rate limit exceeded") {
        return SteamCmdLoginResult::Failed {
            message: "Steam rate limit exceeded. Wait a few minutes before trying again.".into(),
        };
    }
    let detail = output
        .lines()
        .rev()
        .find(|l| {
            let ll = l.to_ascii_lowercase();
            ll.contains("failed") || ll.contains("error")
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("SteamCMD login did not complete. Check your credentials and try again.");
    SteamCmdLoginResult::Failed {
        message: detail.to_string(),
    }
}

/// RAII guard that removes a temporary `+runscript` file as soon as it goes out of scope.
struct TempSteamCmdScript {
    path: PathBuf,
}

impl Drop for TempSteamCmdScript {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn quote_steamcmd_arg(raw: &str) -> Result<String> {
    if raw.contains('\n') || raw.contains('\r') || raw.contains('\0') {
        bail!("SteamCMD credentials cannot contain line breaks.");
    }
    if raw.contains('"') {
        bail!("SteamCMD script arguments cannot contain double quotes.");
    }
    Ok(format!("\"{raw}\""))
}

fn build_login_script(
    username: &str,
    password: Option<&str>,
    guard_code: Option<&str>,
) -> Result<String> {
    let user = username.trim();
    if user.is_empty() {
        bail!("Steam username is required.");
    }
    let mut lines = vec![
        "@ShutdownOnFailedCommand 1".to_string(),
        "@NoPromptForPassword 1".to_string(),
    ];
    if let Some(code) = guard_code.map(str::trim).filter(|s| !s.is_empty()) {
        lines.push(format!("set_steam_guard_code {}", quote_steamcmd_arg(code)?));
    }
    if let Some(pass) = password {
        if pass.is_empty() {
            bail!("Steam password is required.");
        }
        lines.push(format!(
            "login {} {}",
            quote_steamcmd_arg(user)?,
            quote_steamcmd_arg(pass)?
        ));
    } else {
        lines.push(format!("login {}", quote_steamcmd_arg(user)?));
    }
    lines.push("quit".to_string());
    Ok(lines.join("\n") + "\n")
}

fn write_temp_script(isolated_home: &Path, content: &str) -> Result<TempSteamCmdScript> {
    fs::create_dir_all(isolated_home)
        .with_context(|| format!("create isolated steamcmd home {}", isolated_home.display()))?;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = isolated_home.join(format!(
        "emperor_auth_{}_{}.txt",
        std::process::id(),
        nonce
    ));

    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .with_context(|| format!("create temp steamcmd script {}", path.display()))?;
        f.write_all(content.as_bytes())?;
        f.sync_all()?;
    }

    #[cfg(not(unix))]
    {
        fs::write(&path, content.as_bytes())
            .with_context(|| format!("write temp steamcmd script {}", path.display()))?;
    }

    Ok(TempSteamCmdScript { path })
}

async fn run_steamcmd_auth_script<F>(
    steamcmd_bin: &Path,
    isolated_home: &Path,
    script_content: &str,
    status_on_success: SteamCmdStatus,
    cancel: Arc<AtomicBool>,
    mut on_status: F,
) -> SteamCmdLoginResult
where
    F: FnMut(&str),
{
    if cancel.load(Ordering::Relaxed) {
        return SteamCmdLoginResult::Failed {
            message: "Sign-in cancelled.".into(),
        };
    }

    let script = match write_temp_script(isolated_home, script_content) {
        Ok(s) => s,
        Err(e) => {
            return SteamCmdLoginResult::Failed {
                message: e.to_string(),
            };
        }
    };

    let mut cmd = Command::new(steamcmd_bin);
    if let Err(e) = prepare_isolated_steamcmd_env(&mut cmd, isolated_home, steamcmd_bin) {
        return SteamCmdLoginResult::Failed {
            message: e.to_string(),
        };
    }
    cmd.arg("+runscript")
        .arg(&script.path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    on_status("Starting SteamCMD…");
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return SteamCmdLoginResult::Missing32BitLibs {
                message: format!("SteamCMD could not start: {e}"),
            };
        }
        Err(e) => {
            return SteamCmdLoginResult::Failed {
                message: format!("Failed to launch SteamCMD: {e}"),
            };
        }
    };

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let mut collected = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(120);

    if let Some(out) = stdout {
        let mut lines = BufReader::new(out).lines();
        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill().await;
                return SteamCmdLoginResult::Failed {
                    message: "Sign-in cancelled.".into(),
                };
            }
            if tokio::time::Instant::now() >= deadline {
                let _ = child.kill().await;
                return SteamCmdLoginResult::Failed {
                    message: "Timed out waiting for SteamCMD login confirmation.".into(),
                };
            }
            match tokio::time::timeout(Duration::from_millis(250), lines.next_line()).await {
                Ok(Ok(Some(line))) => {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        collected.push_str(trimmed);
                        collected.push('\n');
                        let lower = trimmed.to_ascii_lowercase();
                        if lower.contains("waiting for confirmation") {
                            on_status("Waiting for Steam Mobile App confirmation…");
                        } else if lower.contains("downloading update")
                            || lower.contains("extracting package")
                        {
                            on_status("Updating SteamCMD runtime (first run)…");
                        } else if lower.contains("logging in user") {
                            on_status("Signing in to Steam…");
                        } else if lower.contains("logged in ok") {
                            on_status("Signed in!");
                        }
                    }
                }
                Ok(Ok(None)) => break,
                Ok(Err(_)) => break,
                Err(_) => {}
            }
        }
    }

    if let Some(err_stream) = stderr {
        let mut lines = BufReader::new(err_stream).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                collected.push_str(trimmed);
                collected.push('\n');
            }
        }
    }

    let _ = child.wait().await;
    drop(script);

    if cancel.load(Ordering::Relaxed) {
        return SteamCmdLoginResult::Failed {
            message: "Sign-in cancelled.".into(),
        };
    }

    classify_steamcmd_login_output(&collected, status_on_success)
}

/// Sign in to SteamCMD once so SteamCMD caches its own session token inside
/// Emperor's isolated directory. Emperor never persists the password.
pub async fn login_steamcmd<F>(
    steamcmd_bin: &Path,
    isolated_home: &Path,
    username: &str,
    password: &str,
    guard_code: Option<&str>,
    status_on_success: SteamCmdStatus,
    cancel: Arc<AtomicBool>,
    on_status: F,
) -> SteamCmdLoginResult
where
    F: FnMut(&str),
{
    let script_content = match build_login_script(username, Some(password), guard_code) {
        Ok(s) => s,
        Err(e) => {
            return SteamCmdLoginResult::Failed {
                message: e.to_string(),
            };
        }
    };
    run_steamcmd_auth_script(
        steamcmd_bin,
        isolated_home,
        &script_content,
        status_on_success,
        cancel,
        on_status,
    )
    .await
}

/// Verify that SteamCMD's cached session token for `username` is still valid.
pub async fn test_steamcmd_session<F>(
    steamcmd_bin: &Path,
    isolated_home: &Path,
    username: &str,
    status_on_success: SteamCmdStatus,
    cancel: Arc<AtomicBool>,
    on_status: F,
) -> SteamCmdLoginResult
where
    F: FnMut(&str),
{
    let script_content = match build_login_script(username, None, None) {
        Ok(s) => s,
        Err(e) => {
            return SteamCmdLoginResult::Failed {
                message: e.to_string(),
            };
        }
    };
    run_steamcmd_auth_script(
        steamcmd_bin,
        isolated_home,
        &script_content,
        status_on_success,
        cancel,
        on_status,
    )
    .await
}

/// Remove cached SteamCMD login token files inside Emperor's isolated directories only.
/// Never touches the user's desktop Steam client directory.
pub fn clear_steamcmd_cached_tokens(paths: &Paths) {
    let isolated = isolated_steamcmd_home(paths);
    let managed = managed_steamcmd_dir(paths);
    let roots = [
        isolated.clone(),
        isolated.join("Steam"),
        isolated.join(".local").join("share").join("Steam"),
        isolated.join(".steam").join("steam"),
        managed,
    ];
    for root in roots {
        let cfg_vdf = root.join("config").join("config.vdf");
        if cfg_vdf.is_file() {
            let _ = fs::remove_file(&cfg_vdf);
        }
        if let Ok(entries) = fs::read_dir(&root) {
            for entry in entries.flatten() {
                let name = entry.file_name();
                if name.to_string_lossy().starts_with("ssfn") {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }
}

/// Configure a `steamcmd` command to run inside an isolated home directory so it
/// never touches the user's desktop Steam installation (`~/.local/share/Steam`,
/// `~/.steam`, `libraryfolders.vdf`, etc.).
fn prepare_isolated_steamcmd_env(
    cmd: &mut Command,
    isolated_home: &Path,
    steamcmd_bin: &Path,
) -> Result<()> {
    fs::create_dir_all(isolated_home)
        .with_context(|| format!("create isolated steamcmd home {}", isolated_home.display()))?;

    #[cfg(unix)]
    {
        let _ = steamcmd_bin;
        let data_home = isolated_home.join(".local").join("share");
        let config_home = isolated_home.join(".config");
        let cache_home = isolated_home.join(".cache");
        let state_home = isolated_home.join(".local").join("state");
        for dir in [&data_home, &config_home, &cache_home, &state_home] {
            fs::create_dir_all(dir)
                .with_context(|| format!("create isolated steamcmd dir {}", dir.display()))?;
        }
        cmd.env("HOME", isolated_home)
            .env("XDG_DATA_HOME", &data_home)
            .env("XDG_CONFIG_HOME", &config_home)
            .env("XDG_CACHE_HOME", &cache_home)
            .env("XDG_STATE_HOME", &state_home)
            .current_dir(isolated_home);
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(parent) = steamcmd_bin.parent().filter(|p| p.is_dir()) {
            cmd.current_dir(parent);
        } else {
            cmd.current_dir(isolated_home);
        }
    }

    Ok(())
}

/// Locate the downloaded Workshop item directory across all candidate paths
/// where `steamcmd` may place files when isolated.
fn find_steamcmd_workshop_output(
    work_dir: &Path,
    isolated_home: &Path,
    steamcmd_bin: &Path,
    app_id: u32,
    published_file_id: u64,
) -> Option<PathBuf> {
    let app = app_id.to_string();
    let item = published_file_id.to_string();
    let mut candidates = vec![
        work_dir
            .join("steamapps")
            .join("workshop")
            .join("content")
            .join(&app)
            .join(&item),
        isolated_home
            .join("Steam")
            .join("steamapps")
            .join("workshop")
            .join("content")
            .join(&app)
            .join(&item),
        isolated_home
            .join(".local")
            .join("share")
            .join("Steam")
            .join("steamapps")
            .join("workshop")
            .join("content")
            .join(&app)
            .join(&item),
        isolated_home
            .join(".steam")
            .join("steam")
            .join("steamapps")
            .join("workshop")
            .join("content")
            .join(&app)
            .join(&item),
    ];
    if let Some(parent) = steamcmd_bin.parent() {
        candidates.push(
            parent
                .join("steamapps")
                .join("workshop")
                .join("content")
                .join(&app)
                .join(&item),
        );
    }
    candidates.into_iter().find(|path| dir_has_entries(path))
}

/// Tier 3: Download a Steam Workshop item via `steamcmd` (using saved cached login or `anonymous`).
/// Caller should hold the `steamcmd_lock` mutex so concurrent calls don't collide.
pub async fn download_via_steamcmd<F>(
    steamcmd_bin: &Path,
    work_dir: &Path,
    isolated_home: &Path,
    username: Option<&str>,
    app_id: u32,
    published_file_id: u64,
    cancel: Arc<AtomicBool>,
    mut on_status: F,
) -> std::result::Result<PathBuf, SteamCmdDownloadError>
where
    F: FnMut(&str),
{
    if cancel.load(Ordering::Relaxed) {
        return Err(SteamCmdDownloadError::Cancelled);
    }
    fs::create_dir_all(work_dir)
        .map_err(|e| SteamCmdDownloadError::Failed(format!("create work dir: {e}")))?;

    let login_user = username
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let authenticated = login_user.is_some();

    let mut cmd = Command::new(steamcmd_bin);
    prepare_isolated_steamcmd_env(&mut cmd, isolated_home, steamcmd_bin)
        .map_err(|e| SteamCmdDownloadError::Failed(e.to_string()))?;
    cmd.arg("+@NoPromptForPassword")
        .arg("1")
        .arg("+force_install_dir")
        .arg(work_dir)
        .arg("+login")
        .arg(login_user.unwrap_or("anonymous"))
        .arg("+workshop_download_item")
        .arg(app_id.to_string())
        .arg(published_file_id.to_string())
        .arg("validate")
        .arg("+quit")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    on_status("Starting SteamCMD...");
    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            SteamCmdDownloadError::Missing32BitLibs(e.to_string())
        } else {
            SteamCmdDownloadError::Failed(format!("spawn steamcmd: {e}"))
        }
    })?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let mut collected = String::new();

    if let Some(out) = stdout {
        let mut lines = BufReader::new(out).lines();
        loop {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill().await;
                return Err(SteamCmdDownloadError::Cancelled);
            }
            match tokio::time::timeout(Duration::from_millis(250), lines.next_line()).await {
                Ok(Ok(Some(line))) => {
                    let trimmed = line.trim();
                    if !trimmed.is_empty() {
                        collected.push_str(trimmed);
                        collected.push('\n');
                        if trimmed.contains("Downloading item")
                            || trimmed.contains("Success. Downloaded item")
                            || trimmed.contains("Logging in anonymously")
                        {
                            on_status(trimmed);
                        }
                    }
                }
                Ok(Ok(None)) => break,
                Ok(Err(_)) => break,
                Err(_) => {
                    // Timeout tick to re-check cancel flag.
                }
            }
        }
    }

    if let Some(err_stream) = stderr {
        let mut lines = BufReader::new(err_stream).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            collected.push_str(line.trim());
            collected.push('\n');
        }
    }

    let status = child
        .wait()
        .await
        .map_err(|e| SteamCmdDownloadError::Failed(format!("wait steamcmd: {e}")))?;

    if cancel.load(Ordering::Relaxed) {
        return Err(SteamCmdDownloadError::Cancelled);
    }

    if let Some(found) = find_steamcmd_workshop_output(
        work_dir,
        isolated_home,
        steamcmd_bin,
        app_id,
        published_file_id,
    ) {
        return Ok(found);
    }

    if let Some(classified) = classify_steamcmd_output(&collected, authenticated) {
        return Err(classified);
    }

    Err(SteamCmdDownloadError::Failed(format!(
        "steamcmd exited ({}) without producing workshop files",
        status
    )))
}

/// Tier 4: Poll local Steam library folders until Steam finishes downloading the subscribed item.
pub async fn wait_for_steam_client_download(
    app_id: u32,
    published_file_id: u64,
    min_time_updated: u64,
    cancel: Arc<AtomicBool>,
) -> Result<PathBuf> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30 * 60);
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("Download cancelled");
        }
        if tokio::time::Instant::now() >= deadline {
            bail!("Timed out waiting for Steam to download Workshop item {published_file_id}");
        }
        if let Some((dir, local_ts, is_downloading)) =
            find_local_workshop_item(app_id, published_file_id)
        {
            if !is_downloading && dir_has_entries(&dir) {
                if min_time_updated == 0 || local_ts == 0 || local_ts >= min_time_updated {
                    return Ok(dir);
                }
            }
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Check Tiers 1 & 2 first (legacy `file_url` or fresh local Steam Workshop cache).
/// Returns `Ok(Some(outcome))` if handled without `steamcmd`, or `Ok(None)` if Tier 3/4 is needed.
pub async fn try_fast_tiers<F>(
    item: &SteamWorkshopItem,
    downloads_dir: &Path,
    dl_id: &str,
    cancel: Arc<AtomicBool>,
    on_progress: F,
) -> Result<Option<SteamDownloadOutcome>>
where
    F: FnMut(u64, Option<u64>),
{
    // Tier 1: Legacy direct file_url
    if let Some(url) = item.file_url.as_deref() {
        let ext = item
            .filename
            .as_deref()
            .and_then(|f| Path::new(f).extension().and_then(|e| e.to_str()))
            .filter(|e| !e.is_empty() && e.len() <= 8)
            .unwrap_or("zip");
        let dest = downloads_dir.join(format!(
            "steam_{dl_id}_{}.{ext}",
            item.published_file_id
        ));
        let path = download_legacy_file_url(url, &dest, cancel, on_progress).await?;
        return Ok(Some(SteamDownloadOutcome::Archive(path)));
    }

    // Tier 2: Fresh local Steam Workshop cache
    if let Some((dir, local_ts, is_downloading)) =
        find_local_workshop_item(item.app_id, item.published_file_id)
    {
        if !is_downloading && is_local_cache_fresh(local_ts, item.time_updated) {
            return Ok(Some(SteamDownloadOutcome::Directory(dir)));
        }
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_steamcmd_ownership_and_session_errors() {
        let out = "Logging in anonymously... OK\nERROR! Download item 123456 failed (Access Denied).\n";
        assert!(matches!(
            classify_steamcmd_output(out, false),
            Some(SteamCmdDownloadError::OwnershipRequired(_))
        ));

        let out2 = "ERROR! Download item 123456 failed (Failure).\n";
        assert!(matches!(
            classify_steamcmd_output(out2, false),
            Some(SteamCmdDownloadError::OwnershipRequired(_))
        ));

        let out3 = "ERROR! Timed out waiting for download.\n";
        assert!(matches!(
            classify_steamcmd_output(out3, false),
            Some(SteamCmdDownloadError::Failed(_))
        ));

        let out4 = "Logging in user 'alice' to Steam Public...FAILED (Invalid Password)\n";
        assert!(matches!(
            classify_steamcmd_output(out4, true),
            Some(SteamCmdDownloadError::SessionExpired(_))
        ));
    }

    #[test]
    fn classifies_steamcmd_login_outcomes() {
        let ok_status = SteamCmdStatus {
            installed: true,
            path: Some("/tmp/steamcmd.sh".into()),
            source: Some("managed".into()),
            username: Some("alice".into()),
        };
        assert!(matches!(
            classify_steamcmd_login_output("Logging in user 'alice'...Logged in OK\n", ok_status.clone()),
            SteamCmdLoginResult::Success { .. }
        ));
        assert!(matches!(
            classify_steamcmd_login_output("FAILED (Account Logon Denied)\n", ok_status.clone()),
            SteamCmdLoginResult::NeedsGuardCode { .. }
        ));
        assert!(matches!(
            classify_steamcmd_login_output("Two-factor code mismatch\n", ok_status.clone()),
            SteamCmdLoginResult::NeedsGuardCode { .. }
        ));
        assert!(matches!(
            classify_steamcmd_login_output("FAILED (Invalid Password)\n", ok_status.clone()),
            SteamCmdLoginResult::InvalidCredentials { .. }
        ));
        assert!(matches!(
            classify_steamcmd_login_output("FAILED (Rate Limit Exceeded)\n", ok_status),
            SteamCmdLoginResult::Failed { .. }
        ));
    }

    #[test]
    fn builds_and_cleans_up_temp_login_script() {
        let script = build_login_script("alice", Some("s3cr3t"), Some("AB12C")).unwrap();
        assert!(script.contains("@NoPromptForPassword 1"));
        assert!(script.contains("set_steam_guard_code \"AB12C\""));
        assert!(script.contains("login \"alice\" \"s3cr3t\""));
        assert!(build_login_script("alice\nquit", Some("pass"), None).is_err());

        let tmp = tempfile::tempdir().unwrap();
        let script_path = {
            let guard = write_temp_script(tmp.path(), &script).unwrap();
            assert!(guard.path.is_file());
            guard.path.clone()
        };
        assert!(!script_path.exists());
    }

    #[test]
    fn checks_local_cache_freshness() {
        assert!(is_local_cache_fresh(1700000100, 1700000000));
        assert!(is_local_cache_fresh(1700000000, 1700000000));
        assert!(!is_local_cache_fresh(1699999999, 1700000000));
        assert!(is_local_cache_fresh(0, 0));
        assert!(!is_local_cache_fresh(0, 1700000000));
    }

    #[test]
    fn isolates_steamcmd_home_and_finds_fallback_workshop_outputs() {
        let tmp = tempfile::tempdir().unwrap();
        let work_dir = tmp.path().join("work");
        let isolated_home = tmp.path().join("steamcmd_home");
        let steamcmd_bin = tmp.path().join("bin").join("steamcmd.sh");
        fs::create_dir_all(steamcmd_bin.parent().unwrap()).unwrap();

        let mut cmd = Command::new(&steamcmd_bin);
        prepare_isolated_steamcmd_env(&mut cmd, &isolated_home, &steamcmd_bin).unwrap();
        assert!(isolated_home.is_dir());

        #[cfg(unix)]
        {
            assert!(isolated_home.join(".local/share").is_dir());
            assert!(isolated_home.join(".config").is_dir());
            assert!(isolated_home.join(".cache").is_dir());
            assert!(isolated_home.join(".local/state").is_dir());
            let envs: std::collections::HashMap<_, _> = cmd
                .as_std()
                .get_envs()
                .filter_map(|(k, v)| Some((k.to_string_lossy().into_owned(), v?.to_string_lossy().into_owned())))
                .collect();
            assert_eq!(envs.get("HOME").map(String::as_str), Some(isolated_home.to_string_lossy().as_ref()));
            assert_eq!(
                envs.get("XDG_DATA_HOME").map(String::as_str),
                Some(isolated_home.join(".local/share").to_string_lossy().as_ref())
            );
            assert_eq!(
                envs.get("XDG_CONFIG_HOME").map(String::as_str),
                Some(isolated_home.join(".config").to_string_lossy().as_ref())
            );
        }

        // Fallback inside isolated_home/.local/share/Steam
        let xdg_out = isolated_home.join(".local/share/Steam/steamapps/workshop/content/108600/42");
        fs::create_dir_all(&xdg_out).unwrap();
        fs::write(xdg_out.join("mod.info"), "name=Test").unwrap();
        assert_eq!(
            find_steamcmd_workshop_output(&work_dir, &isolated_home, &steamcmd_bin, 108600, 42),
            Some(xdg_out)
        );

        // Work dir takes priority when populated
        let work_out = work_dir.join("steamapps/workshop/content/108600/42");
        fs::create_dir_all(&work_out).unwrap();
        fs::write(work_out.join("mod.info"), "name=Work").unwrap();
        assert_eq!(
            find_steamcmd_workshop_output(&work_dir, &isolated_home, &steamcmd_bin, 108600, 42),
            Some(work_out)
        );
    }
}
