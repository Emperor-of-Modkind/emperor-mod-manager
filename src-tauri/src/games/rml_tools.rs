//! Optional Raft Mod Loader (RML) managed via the Plugin Tool system for Raft.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};

use super::{PluginToolActionResult, PluginToolRecommendation, PluginToolStatus};
use crate::config::{Paths, APP_NAME, APP_VERSION};
use crate::raftmodding::RM_BASE;

pub const TOOL_RML: &str = "rml";
pub const RML_SHIM_NAME: &str = "emperor-rml-shim.sh";
pub const RML_BYPASS_MARKER: &str = ".emperor-rml-bypass";
pub const RAFT_STEAM_APP_ID: &str = "648800";
const RML_DOWNLOAD_PAGE: &str = "https://www.raftmodding.com/download";
const RML_HOMEPAGE: &str = "https://www.raftmodding.com/download";
const STATE_FILE: &str = ".emperor-rml.json";

const RML_SHIM_SCRIPT: &str = r#"#!/bin/sh
# Emperor RML shim:
# - Once winhttp.dll is present, run Raft.exe directly (preserving native Wayland).
# - Otherwise, run RMLLauncher.exe over XWayland so it can initialize RML.
RML_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
RML_EXE="$RML_DIR/RMLLauncher.exe"
if [ ! -f "$RML_EXE" ] || [ -f "$RML_DIR/.emperor-rml-bypass" ] || [ -f "$RML_DIR/winhttp.dll" ]; then
    exec "$@"
fi
# RMLLauncher.exe renders a blank grey window under native Wine Wayland; force XWayland.
export PROTON_ENABLE_WAYLAND=0
if [ -n "${DISPLAY:-}" ]; then
    unset WAYLAND_DISPLAY
fi
n=$#
i=0
while [ "$i" -lt "$n" ]; do
    arg="$1"
    shift
    case "$arg" in
        */Raft.exe|Raft.exe|*\\Raft.exe)
            set -- "$@" "$RML_EXE"
            ;;
        *)
            set -- "$@" "$arg"
            ;;
    esac
    i=$((i + 1))
done
exec "$@"
"#;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct RmlState {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    installed_files: Vec<String>,
}

fn load_state(install_path: &Path) -> RmlState {
    let path = install_path.join(STATE_FILE);
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(install_path: &Path, state: &RmlState) -> Result<()> {
    let path = install_path.join(STATE_FILE);
    fs::write(&path, serde_json::to_string_pretty(state)?)
        .with_context(|| format!("write {}", path.display()))
}

fn remove_state(install_path: &Path) {
    let _ = fs::remove_file(install_path.join(STATE_FILE));
}

pub fn rml_launcher_path(install_path: &Path) -> Option<PathBuf> {
    let p = install_path.join("RMLLauncher.exe");
    if p.is_file() {
        Some(p)
    } else {
        None
    }
}

/// Whether RML's `winhttp.dll` proxy hook is already installed in `install_path`,
/// allowing `Raft.exe` to launch directly (including under native Wayland).
pub fn rml_hook_ready(install_path: &Path) -> bool {
    install_path.join("winhttp.dll").is_file()
}

#[cfg(target_os = "linux")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtonRuntime {
    pub proton: PathBuf,
    pub compat_data_path: PathBuf,
    pub steam_client_path: PathBuf,
}

#[cfg(target_os = "linux")]
fn find_proton_from_config_info(compat_data_path: &Path) -> Option<PathBuf> {
    let raw = fs::read_to_string(compat_data_path.join("config_info")).ok()?;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('/') {
            continue;
        }
        let path = Path::new(trimmed);
        for ancestor in path.ancestors() {
            let candidate = ancestor.join("proton");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn find_fallback_proton(search_dirs: &[PathBuf]) -> Option<PathBuf> {
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    for dir in search_dirs {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let proton = path.join("proton");
            if proton.is_file() {
                let name = entry.file_name().to_string_lossy().to_string();
                candidates.push((name, proton));
            }
        }
    }
    if candidates.is_empty() {
        return None;
    }
    // Prefer Proton Experimental, then sort descending by name (e.g. Proton 9.0 > Proton 8.0).
    candidates.sort_by(|a, b| {
        let a_exp = a.0.to_ascii_lowercase().contains("experimental");
        let b_exp = b.0.to_ascii_lowercase().contains("experimental");
        b_exp.cmp(&a_exp).then_with(|| b.0.cmp(&a.0))
    });
    candidates.into_iter().next().map(|(_, p)| p)
}

/// Resolve Raft's Steam Proton runtime on Linux so Emperor can launch `RMLLauncher.exe`
/// directly inside Raft's Proton prefix without requiring a Steam restart.
#[cfg(target_os = "linux")]
pub fn resolve_proton_runtime(install_path: &Path, app_id: &str) -> Option<ProtonRuntime> {
    let steamapps = super::user_data::find_steamapps_dir(install_path)?;
    let home = std::env::var("HOME").ok().map(PathBuf::from);
    let mut steam_roots: Vec<PathBuf> = Vec::new();
    if let Some(ref h) = home {
        for rel in [
            ".local/share/Steam",
            ".steam/steam",
            ".var/app/com.valvesoftware.Steam/.local/share/Steam",
            ".var/app/com.valvesoftware.Steam/.steam/steam",
        ] {
            let p = h.join(rel);
            if p.is_dir() {
                steam_roots.push(p);
            }
        }
    }
    if let Some(parent) = steamapps.parent() {
        if parent.is_dir() {
            steam_roots.push(parent.to_path_buf());
        }
    }
    let steam_client_path = steam_roots
        .first()
        .cloned()
        .or_else(|| steamapps.parent().map(Path::to_path_buf))?;

    let mut compat_data_path = steamapps.join("compatdata").join(app_id);
    if !compat_data_path.is_dir() {
        for root in &steam_roots {
            let alt = root.join("steamapps").join("compatdata").join(app_id);
            if alt.is_dir() {
                compat_data_path = alt;
                break;
            }
        }
    }

    let proton = find_proton_from_config_info(&compat_data_path).or_else(|| {
        let mut search_dirs = vec![steamapps.join("common")];
        for root in &steam_roots {
            search_dirs.push(root.join("steamapps").join("common"));
            search_dirs.push(root.join("compatibilitytools.d"));
        }
        find_fallback_proton(&search_dirs)
    })?;

    Some(ProtonRuntime {
        proton,
        compat_data_path,
        steam_client_path,
    })
}

pub fn rml_present(install_path: &Path) -> bool {
    install_path.join("RMLLauncher.exe").is_file()
        || install_path.join("RaftModLoader.dll").is_file()
}

pub fn looks_like_rml(content_root: &Path) -> bool {
    content_root.join("RMLLauncher.exe").is_file()
        || content_root.join("RaftModLoader.dll").is_file()
}

pub fn detect_staged_tool(content_root: &Path) -> Option<&'static str> {
    if looks_like_rml(content_root) {
        Some(TOOL_RML)
    } else {
        None
    }
}

/// Write the executable POSIX shim script (`emperor-rml-shim.sh`) next to `RMLLauncher.exe`.
pub fn ensure_linux_shim(install_path: &Path) -> Result<PathBuf> {
    let shim_path = install_path.join(RML_SHIM_NAME);
    fs::create_dir_all(install_path)?;
    fs::write(&shim_path, RML_SHIM_SCRIPT)
        .with_context(|| format!("write {}", shim_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = fs::metadata(&shim_path)?.permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&shim_path, perms)
            .with_context(|| format!("chmod +x {}", shim_path.display()))?;
    }
    Ok(shim_path)
}

pub fn set_rml_bypass(install_path: &Path) {
    if install_path.join(RML_SHIM_NAME).is_file() {
        let _ = fs::write(install_path.join(RML_BYPASS_MARKER), b"1");
    }
}

pub fn clear_rml_bypass(install_path: &Path) {
    let _ = fs::remove_file(install_path.join(RML_BYPASS_MARKER));
}

/// Format a path token for Steam launch options, quoting if it contains whitespace.
pub fn format_shim_token(shim_path: &Path) -> String {
    let raw = shim_path.display().to_string();
    if raw.chars().any(char::is_whitespace) {
        format!("\"{raw}\"")
    } else {
        raw
    }
}

/// Build Steam launch options that inject `WINEDLLOVERRIDES="winhttp=n,b"` and
/// invoke `emperor-rml-shim.sh` right before `%command%`.
pub fn rml_launch_options(existing: &str, shim_path: &Path) -> String {
    let shim_tok = format_shim_token(shim_path);
    let cleaned = strip_rml_shim_options(existing);
    let has_winhttp = cleaned
        .to_ascii_lowercase()
        .contains("winhttp");
    let winhttp_prefix = if has_winhttp {
        ""
    } else {
        "WINEDLLOVERRIDES=\"winhttp=n,b\""
    };

    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return format!("{winhttp_prefix} {shim_tok} %command%").trim().to_string();
    }

    if let Some(pos) = trimmed.find("%command%") {
        let before = trimmed[..pos].trim();
        let after = trimmed[pos + "%command%".len()..].trim();
        let mut parts: Vec<&str> = Vec::new();
        if !winhttp_prefix.is_empty() {
            parts.push(winhttp_prefix);
        }
        if !before.is_empty() {
            parts.push(before);
        }
        parts.push(&shim_tok);
        parts.push("%command%");
        if !after.is_empty() {
            parts.push(after);
        }
        parts.join(" ")
    } else {
        let mut parts: Vec<&str> = Vec::new();
        if !winhttp_prefix.is_empty() {
            parts.push(winhttp_prefix);
        }
        parts.push(trimmed);
        parts.push(&shim_tok);
        parts.push("%command%");
        parts.join(" ")
    }
}

/// Remove any `emperor-rml-shim.sh` token (quoted or unquoted) from Steam launch options.
pub fn strip_rml_shim_options(existing: &str) -> String {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for c in existing.chars() {
        if let Some(q) = quote {
            current.push(c);
            if c == q {
                quote = None;
            }
        } else if c == '"' || c == '\'' {
            quote = Some(c);
            current.push(c);
        } else if c.is_whitespace() {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    let filtered: Vec<String> = out
        .into_iter()
        .filter(|tok| {
            let unquoted = tok.trim_matches(|c| c == '"' || c == '\'');
            !unquoted.ends_with(RML_SHIM_NAME)
        })
        .collect();
    if filtered.len() == 1 && filtered[0] == "%command%" {
        return String::new();
    }
    filtered.join(" ")
}

#[cfg(target_os = "linux")]
fn ensure_linux_steam_launch(install_path: &Path, shim_path: &Path) -> Vec<String> {
    use crate::tools::steam_launch::{read_launch_options, write_launch_options};

    let app_id =
        crate::tools::executables::steam_app_id_from_install(&install_path.to_string_lossy())
            .unwrap_or_else(|| RAFT_STEAM_APP_ID.to_string());
    let existing = match read_launch_options(&app_id) {
        Ok(value) => value.unwrap_or_default(),
        Err(e) => {
            let manual = rml_launch_options("", shim_path);
            return vec![format!(
                "Could not read Steam launch options ({e:#}). Set Raft's Steam Launch Options to: {manual}"
            )];
        }
    };
    let updated = rml_launch_options(&existing, shim_path);
    if existing.trim() == updated.trim() {
        return vec![format!(
            "Steam launch options are configured for RMLLauncher.exe. If Steam was already open, restart Steam so it picks up the launch options, then click Play in RMLLauncher."
        )];
    }
    match write_launch_options(&app_id, &updated) {
        Ok(()) => vec![format!(
            "Updated Raft Steam launch options to: {updated} — If Steam is currently running, restart Steam (or paste this into Steam → Raft → Properties → Launch Options) so RMLLauncher.exe opens when you launch Raft."
        )],
        Err(e) => vec![format!(
            "Could not update Steam launch options automatically ({e:#}). Set Raft's Steam Launch Options manually to: {updated}"
        )],
    }
}

#[cfg(target_os = "linux")]
fn cleanup_linux_steam_launch(install_path: &Path) {
    use crate::tools::steam_launch::{read_launch_options, write_launch_options};

    let app_id =
        crate::tools::executables::steam_app_id_from_install(&install_path.to_string_lossy())
            .unwrap_or_else(|| RAFT_STEAM_APP_ID.to_string());
    if let Ok(Some(existing)) = read_launch_options(&app_id) {
        if existing.contains(RML_SHIM_NAME) {
            let cleaned = strip_rml_shim_options(&existing);
            let _ = write_launch_options(&app_id, &cleaned);
        }
    }
}

/// Extract `(version, download_url)` for the latest `RMLLauncher.exe` from the
/// `raftmodding.com/download` HTML page.
pub fn parse_latest_launcher_from_html(html: &str) -> Option<(String, String)> {
    for needle in [
        "/launcher/",
        "https://www.raftmodding.com/launcher/",
        "https://raftmodding.com/launcher/",
    ] {
        let mut search_from = 0;
        while let Some(rel_idx) = html[search_from..].find(needle) {
            let start = search_from + rel_idx + needle.len();
            let rest = &html[start..];
            if let Some(end_rel) = rest.find("/download") {
                let version = rest[..end_rel].trim();
                if !version.is_empty()
                    && !version.contains('/')
                    && !version.contains('"')
                    && !version.contains('\'')
                    && !version.contains('<')
                    && !version.contains(' ')
                {
                    let url = format!("{RM_BASE}/launcher/{version}/download");
                    return Some((version.to_string(), url));
                }
            }
            search_from = start;
        }
    }
    None
}

fn build_http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(format!("{APP_NAME}/{APP_VERSION}"))
        .timeout(Duration::from_secs(30))
        .build()
        .context("build RML HTTP client")
}

async fn fetch_latest_launcher() -> Result<(String, String)> {
    let client = build_http_client()?;
    let resp = client
        .get(RML_DOWNLOAD_PAGE)
        .send()
        .await
        .context("fetch RaftModding download page")?;
    if !resp.status().is_success() {
        anyhow::bail!("RaftModding download page returned HTTP {}", resp.status());
    }
    let html = resp
        .text()
        .await
        .context("read RaftModding download page")?;
    parse_latest_launcher_from_html(&html)
        .ok_or_else(|| anyhow!("could not find RMLLauncher download link on raftmodding.com"))
}

fn build_status(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    latest_version: Option<&str>,
) -> PluginToolStatus {
    let on_disk = rml_present(install_path);
    let staged = crate::mods::find_staged_file_backed_plugin_tool(paths, game_id, TOOL_RML);
    let installed = on_disk || staged.is_some();
    let state = load_state(install_path);
    let installed_version = if on_disk {
        state
            .version
            .clone()
            .or_else(|| staged.as_ref().and_then(|m| m.version.clone()))
    } else if let Some(m) = staged.as_ref() {
        m.version.clone()
    } else {
        None
    };
    let update_available = match (installed, installed_version.as_deref(), latest_version) {
        (true, Some(cur), Some(latest)) => cur.trim() != latest.trim(),
        _ => false,
    };
    let status_detail = if on_disk {
        Some("Raft Mod Loader detected in the Raft folder.".into())
    } else if staged.is_some() {
        Some("Staged in Emperor (deploy mods to apply to the game folder).".into())
    } else {
        None
    };
    let mut notes = vec![
        "Launch Raft through RMLLauncher.exe, click Play in RML, then press F9 in-game to enable/load .rmod mods.".into(),
    ];
    if cfg!(target_os = "linux") {
        let shim = install_path.join(RML_SHIM_NAME);
        let opts = rml_launch_options("", &shim);
        notes.push(format!(
            "Linux/Proton Steam Launch Options: {opts} (restart Steam after installing RML if Steam was already running)."
        ));
    }
    PluginToolStatus {
        id: TOOL_RML.into(),
        name: "Raft Mod Loader (RML)".into(),
        description: "Official Raft Mod Loader launcher (RMLLauncher.exe) required for .rmod and .cs mods from raftmodding.com."
            .into(),
        homepage_url: Some(RML_HOMEPAGE.into()),
        installed,
        installed_version,
        latest_version: latest_version.map(str::to_string),
        update_available,
        status_detail,
        notes,
        can_uninstall: installed,
    }
}

pub fn tools_status(paths: &Paths, game_id: &str, install_path: &Path) -> Vec<PluginToolStatus> {
    vec![build_status(paths, game_id, install_path, None)]
}

pub async fn check_tool_updates(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
) -> Result<Vec<PluginToolStatus>> {
    let (latest, _) = fetch_latest_launcher().await?;
    Ok(vec![build_status(
        paths,
        game_id,
        install_path,
        Some(&latest),
    )])
}

pub async fn install_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    if tool_id != TOOL_RML {
        anyhow::bail!("unknown Raft tool: {tool_id}");
    }
    let (version, download_url) = fetch_latest_launcher().await?;
    let client = build_http_client()?;
    let resp = client
        .get(&download_url)
        .send()
        .await
        .with_context(|| format!("download RML from {download_url}"))?;
    if !resp.status().is_success() {
        anyhow::bail!("RML download failed with HTTP {}", resp.status());
    }
    let bytes = resp.bytes().await.context("read RML launcher bytes")?;
    if bytes.len() < 2 || &bytes[..2] != b"MZ" {
        anyhow::bail!(
            "downloaded RML payload from {download_url} is not a valid Windows executable"
        );
    }

    fs::create_dir_all(install_path)?;
    let prev_state = load_state(install_path);
    if prev_state.version.as_deref() != Some(version.as_str()) {
        // Force a one-time RMLLauncher.exe run on next launch so RML refreshes its DLLs.
        let winhttp = install_path.join("winhttp.dll");
        if winhttp.is_file() {
            let _ = fs::remove_file(&winhttp);
        }
    }
    let target = install_path.join("RMLLauncher.exe");
    fs::write(&target, &bytes).with_context(|| format!("write {}", target.display()))?;

    let mut installed_files = vec!["RMLLauncher.exe".to_string()];
    let mut warnings = Vec::new();

    #[cfg(target_os = "linux")]
    {
        let shim_path = ensure_linux_shim(install_path)?;
        installed_files.push(RML_SHIM_NAME.to_string());
        clear_rml_bypass(install_path);
        warnings.extend(ensure_linux_steam_launch(install_path, &shim_path));
    }
    #[cfg(not(target_os = "linux"))]
    {
        warnings.push(
            "Use Launch Modded in Emperor (or run RMLLauncher.exe directly) and click Play in RML so .rmod mods load."
                .to_string(),
        );
    }

    save_state(
        install_path,
        &RmlState {
            version: Some(version.clone()),
            installed_files,
        },
    )?;
    let _ = crate::mods::sync_installed_plugin_tool_tracker(
        paths,
        game_id,
        TOOL_RML,
        "Raft Mod Loader (RML)",
        "raft",
        Some(version.clone()),
        true,
    );

    let tool = build_status(paths, game_id, install_path, Some(&version));
    Ok(PluginToolActionResult {
        tool,
        message: format!("Installed Raft Mod Loader ({version})."),
        warnings,
    })
}

pub fn uninstall_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    if tool_id != TOOL_RML {
        anyhow::bail!("unknown Raft tool: {tool_id}");
    }
    let state = load_state(install_path);
    if !state.installed_files.is_empty() {
        for rel in &state.installed_files {
            if is_user_preserved_path(rel) {
                continue;
            }
            let target = install_path.join(rel);
            if target.is_file() {
                let _ = fs::remove_file(&target);
            }
        }
    } else {
        for name in ["RMLLauncher.exe", "RaftModLoader.dll", RML_SHIM_NAME] {
            let p = install_path.join(name);
            if p.is_file() {
                let _ = fs::remove_file(&p);
            }
        }
    }
    let shim = install_path.join(RML_SHIM_NAME);
    if shim.is_file() {
        let _ = fs::remove_file(&shim);
    }
    clear_rml_bypass(install_path);
    #[cfg(target_os = "linux")]
    cleanup_linux_steam_launch(install_path);
    remove_state(install_path);
    let _ = crate::mods::remove_plugin_tool_mod(paths, game_id, TOOL_RML);

    let tool = build_status(paths, game_id, install_path, None);
    Ok(PluginToolActionResult {
        tool,
        message: "Uninstalled Raft Mod Loader (preserved mods/).".into(),
        warnings: Vec::new(),
    })
}

pub fn recommended_tools(
    install_path: &Path,
    content_roots: &[&Path],
) -> Vec<PluginToolRecommendation> {
    if rml_present(install_path) {
        return Vec::new();
    }
    let mut has_regular_mod = false;
    for root in content_roots {
        if looks_like_rml(root) {
            return Vec::new();
        }
        has_regular_mod = true;
    }
    if !has_regular_mod {
        return Vec::new();
    }
    vec![PluginToolRecommendation {
        tool_id: TOOL_RML.into(),
        tool_name: "Raft Mod Loader (RML)".into(),
        reason: "Enabled Raft mods (.rmod / .cs) require Raft Mod Loader to load.".into(),
    }]
}

fn is_user_preserved_path(rel: &str) -> bool {
    rel.to_ascii_lowercase().starts_with("mods/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_latest_launcher_link_from_download_html() {
        let html = r#"
            <html><body>
            <a class="btn btn-success" href="/launcher/2.8.10/download">Download</a>
            <a href="/launcher/2.8.9">2.8.9</a>
            </body></html>
        "#;
        let parsed = parse_latest_launcher_from_html(html).unwrap();
        assert_eq!(parsed.0, "2.8.10");
        assert_eq!(
            parsed.1,
            "https://www.raftmodding.com/launcher/2.8.10/download"
        );
    }

    #[test]
    fn rml_present_detects_launcher_or_dll_not_mods_dir() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("mods")).unwrap();
        assert!(!rml_present(tmp.path()));

        fs::write(tmp.path().join("RMLLauncher.exe"), b"MZ").unwrap();
        assert!(rml_present(tmp.path()));
    }

    #[test]
    fn recommends_rml_when_mods_enabled_and_loader_missing() {
        let install = tempfile::tempdir().unwrap();
        let mod_root = tempfile::tempdir().unwrap();
        fs::write(mod_root.path().join("ItemSpawner.rmod"), b"rmod").unwrap();

        let recs = recommended_tools(install.path(), &[mod_root.path()]);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].tool_id, TOOL_RML);

        fs::write(install.path().join("RMLLauncher.exe"), b"MZ").unwrap();
        assert!(recommended_tools(install.path(), &[mod_root.path()]).is_empty());
    }

    #[test]
    fn formats_and_strips_rml_launch_options() {
        let shim = Path::new("/home/user/Steam Library/steamapps/common/Raft/emperor-rml-shim.sh");
        let opts = rml_launch_options("", shim);
        assert_eq!(
            opts,
            "WINEDLLOVERRIDES=\"winhttp=n,b\" \"/home/user/Steam Library/steamapps/common/Raft/emperor-rml-shim.sh\" %command%"
        );

        // Idempotent when called again.
        assert_eq!(rml_launch_options(&opts, shim), opts);

        // Preserves existing wrappers and game args.
        let with_gamemode = rml_launch_options("gamemoderun %command% -windowed", shim);
        assert_eq!(
            with_gamemode,
            "WINEDLLOVERRIDES=\"winhttp=n,b\" gamemoderun \"/home/user/Steam Library/steamapps/common/Raft/emperor-rml-shim.sh\" %command% -windowed"
        );

        // Stripping removes the shim cleanly.
        assert_eq!(
            strip_rml_shim_options(&with_gamemode),
            "WINEDLLOVERRIDES=\"winhttp=n,b\" gamemoderun %command% -windowed"
        );
        assert_eq!(
            strip_rml_shim_options("\"/path/to/emperor-rml-shim.sh\" %command%"),
            ""
        );
    }

    #[cfg(unix)]
    #[test]
    fn linux_shim_rewrites_raft_exe_and_respects_bypass() {
        use std::process::Command;

        let install = tempfile::tempdir().unwrap();
        let shim = ensure_linux_shim(install.path()).unwrap();
        fs::write(install.path().join("RMLLauncher.exe"), b"MZ").unwrap();

        let raft_exe = install.path().join("Raft.exe");
        let expected_rml = install.path().join("RMLLauncher.exe");

        let out = Command::new(&shim)
            .arg("/bin/echo")
            .arg("waitforexitandrun")
            .arg(&raft_exe)
            .arg("--flag")
            .output()
            .unwrap();
        assert!(out.status.success());
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            stdout.contains(&expected_rml.display().to_string()),
            "expected RMLLauncher.exe in shim output, got: {stdout}"
        );
        assert!(stdout.contains("--flag"));

        // Shim forces XWayland (PROTON_ENABLE_WAYLAND=0 and unsets WAYLAND_DISPLAY when DISPLAY is set).
        let env_out = Command::new(&shim)
            .env("PROTON_ENABLE_WAYLAND", "1")
            .env("DISPLAY", ":0")
            .env("WAYLAND_DISPLAY", "wayland-0")
            .arg("/bin/sh")
            .arg("-c")
            .arg("printf '%s|%s' \"$PROTON_ENABLE_WAYLAND\" \"${WAYLAND_DISPLAY:-unset}\"")
            .output()
            .unwrap();
        assert!(env_out.status.success());
        assert_eq!(String::from_utf8_lossy(&env_out.stdout), "0|unset");

        // With bypass marker, Raft.exe is passed through unchanged.
        set_rml_bypass(install.path());
        let out_bypass = Command::new(&shim)
            .arg("/bin/echo")
            .arg("waitforexitandrun")
            .arg(&raft_exe)
            .output()
            .unwrap();
        assert!(out_bypass.status.success());
        let stdout_bypass = String::from_utf8_lossy(&out_bypass.stdout);
        assert!(
            stdout_bypass.contains(&raft_exe.display().to_string()),
            "expected Raft.exe when bypassed, got: {stdout_bypass}"
        );
        clear_rml_bypass(install.path());

        // Once winhttp.dll is present, Raft.exe runs directly with native Wayland preserved.
        fs::write(install.path().join("winhttp.dll"), b"MZ").unwrap();
        let wayland_out = Command::new(&shim)
            .env("PROTON_ENABLE_WAYLAND", "1")
            .env("DISPLAY", ":0")
            .env("WAYLAND_DISPLAY", "wayland-0")
            .arg("/bin/sh")
            .arg("-c")
            .arg("printf '%s|%s|%s' \"$PROTON_ENABLE_WAYLAND\" \"$WAYLAND_DISPLAY\" \"$1\"")
            .arg("--")
            .arg(&raft_exe)
            .output()
            .unwrap();
        assert!(wayland_out.status.success());
        assert_eq!(
            String::from_utf8_lossy(&wayland_out.stdout),
            format!("1|wayland-0|{}", raft_exe.display())
        );
    }

    #[test]
    fn uninstall_removes_launcher_and_shim_and_preserves_mods() {
        let data = tempfile::tempdir().unwrap();
        let paths = Paths::from_dirs(
            data.path().join("config"),
            data.path().join("data"),
            data.path().join("cache"),
        )
        .unwrap();
        let install = tempfile::tempdir().unwrap();
        fs::create_dir_all(install.path().join("mods")).unwrap();
        fs::write(install.path().join("mods").join("Test.rmod"), b"mod").unwrap();
        fs::write(install.path().join("RMLLauncher.exe"), b"MZ").unwrap();
        ensure_linux_shim(install.path()).unwrap();
        save_state(
            install.path(),
            &RmlState {
                version: Some("2.8.10".into()),
                installed_files: vec!["RMLLauncher.exe".into(), RML_SHIM_NAME.into()],
            },
        )
        .unwrap();

        let res = uninstall_tool(&paths, "", install.path(), TOOL_RML).unwrap();
        assert!(!res.tool.installed);
        assert!(!install.path().join("RMLLauncher.exe").exists());
        assert!(!install.path().join(RML_SHIM_NAME).exists());
        assert!(!install.path().join(STATE_FILE).exists());
        assert!(install.path().join("mods").join("Test.rmod").is_file());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn resolves_proton_runtime_from_config_info() {
        let tmp = tempfile::tempdir().unwrap();
        let steamapps = tmp.path().join("steamapps");
        let raft_dir = steamapps.join("common").join("Raft");
        let compat = steamapps.join("compatdata").join("648800");
        let proton_dir = steamapps.join("common").join("Proton 9.0");
        let fonts_dir = proton_dir.join("files").join("share").join("fonts");
        fs::create_dir_all(&raft_dir).unwrap();
        fs::create_dir_all(&compat).unwrap();
        fs::create_dir_all(&fonts_dir).unwrap();
        fs::write(proton_dir.join("proton"), "#!/bin/sh\n").unwrap();
        fs::write(
            compat.join("config_info"),
            format!("9.0-4\n{}\n", fonts_dir.display()),
        )
        .unwrap();

        let rt = resolve_proton_runtime(&raft_dir, "648800").unwrap();
        assert_eq!(rt.proton, proton_dir.join("proton"));
        assert_eq!(rt.compat_data_path, compat);
    }
}
