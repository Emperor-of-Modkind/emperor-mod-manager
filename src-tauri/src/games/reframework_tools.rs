//! Optional REFramework loader managed via the Plugin Tool system for RE Engine titles.

use std::fs;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::{PluginToolActionResult, PluginToolRecommendation, PluginToolStatus};
use crate::config::Paths;
use crate::github_release::{self, GhAsset};
use crate::tools::install as tool_install;

pub const TOOL_REFRAMEWORK: &str = "reframework";
const REFRAMEWORK_REPO: &str = "praydog/REFramework";
const REFRAMEWORK_HOMEPAGE: &str = "https://github.com/praydog/REFramework";
const STATE_FILE: &str = ".emperor-reframework.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ReFrameworkState {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    installed_files: Vec<String>,
}

fn load_state(install_path: &Path) -> ReFrameworkState {
    let path = install_path.join(STATE_FILE);
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(install_path: &Path, state: &ReFrameworkState) -> Result<()> {
    let path = install_path.join(STATE_FILE);
    fs::write(&path, serde_json::to_string_pretty(state)?)
        .with_context(|| format!("write {}", path.display()))
}

fn remove_state(install_path: &Path) {
    let _ = fs::remove_file(install_path.join(STATE_FILE));
}

/// Map a plugin_id to the release zip stem published by `praydog/REFramework`.
pub fn asset_stem_for_plugin(plugin_id: &str) -> Option<&'static str> {
    match plugin_id {
        "monsterhunterwilds" => Some("MHWILDS"),
        "monsterhunterrise" => Some("MHR"),
        "dragonsdogma2" => Some("DD2"),
        "devilmaycry5" => Some("DMC5"),
        "streetfighter6" => Some("SF6"),
        "residentevilvillage" => Some("RE8"),
        "residentevil42023" => Some("RE4"),
        "residentevil32020" => Some("RE3"),
        "residentevil22019" => Some("RE2"),
        "residentevil7" => Some("RE7"),
        _ => None,
    }
}

pub fn reframework_present(install_path: &Path) -> bool {
    install_path.join("dinput8.dll").is_file()
        && (install_path.join("reframework").is_dir()
            || install_path.join("re2_framework_log.txt").is_file()
            || install_path.join("reframework.log").is_file()
            || install_path.join(STATE_FILE).is_file())
}

pub fn looks_like_reframework(content_root: &Path) -> bool {
    content_root.join("dinput8.dll").is_file()
        && !content_root.join("modengine.ini").is_file()
}

pub fn detect_staged_tool(content_root: &Path) -> Option<&'static str> {
    if looks_like_reframework(content_root) {
        Some(TOOL_REFRAMEWORK)
    } else {
        None
    }
}

fn build_status(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    latest_version: Option<&str>,
) -> PluginToolStatus {
    let on_disk = reframework_present(install_path);
    let staged = crate::mods::find_staged_file_backed_plugin_tool(paths, game_id, TOOL_REFRAMEWORK);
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
        Some("REFramework (dinput8.dll) detected in the game folder.".into())
    } else if staged.is_some() {
        Some("Staged in Emperor (deploy mods to apply to the game folder).".into())
    } else {
        None
    };
    let mut notes = Vec::new();
    if cfg!(target_os = "linux") {
        notes.push(
            "On Proton, ensure WINEDLLOVERRIDES=\"dinput8=n,b\" %command% is set in Steam launch options."
                .into(),
        );
    }
    PluginToolStatus {
        id: TOOL_REFRAMEWORK.into(),
        name: "REFramework".into(),
        description: "RE Engine scripting platform, Lua mod loader, and loose-file enabler.".into(),
        homepage_url: Some(REFRAMEWORK_HOMEPAGE.into()),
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
    let release = github_release::fetch_latest_release(REFRAMEWORK_REPO)
        .await?
        .ok_or_else(|| anyhow!("REFramework has no GitHub releases"))?;
    Ok(vec![build_status(
        paths,
        game_id,
        install_path,
        Some(&release.tag_name),
    )])
}

pub fn pick_reframework_asset<'a>(assets: &'a [GhAsset], plugin_id: &str) -> Option<&'a GhAsset> {
    let stem = asset_stem_for_plugin(plugin_id)?;
    let exact = format!("{stem}.zip");
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(&exact))
        .or_else(|| {
            let lower_stem = stem.to_ascii_lowercase();
            assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.starts_with(&lower_stem)
                    && lower.ends_with(".zip")
                    && !lower.contains("tdb")
                    && !lower.contains("pdb")
            })
        })
}

pub async fn install_tool(
    paths: &Paths,
    game_id: &str,
    plugin_id: &str,
    install_path: &Path,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    if tool_id != TOOL_REFRAMEWORK {
        anyhow::bail!("unknown REFramework tool: {tool_id}");
    }
    let release = github_release::fetch_latest_release(REFRAMEWORK_REPO)
        .await?
        .ok_or_else(|| anyhow!("REFramework has no GitHub releases"))?;
    let asset = pick_reframework_asset(&release.assets, plugin_id).ok_or_else(|| {
        anyhow!(
            "REFramework release {} has no matching asset for {plugin_id}. Download the nightly build from {REFRAMEWORK_HOMEPAGE} if this title is newly supported.",
            release.tag_name
        )
    })?;
    let bytes = github_release::download_bytes(&asset.browser_download_url).await?;

    let tmp_dir = paths
        .cache_dir
        .join("reframework-extract")
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&tmp_dir)?;
    if let Err(e) = tool_install::extract_archive(&bytes, &asset.name, &tmp_dir) {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(e);
    }

    let copied = copy_reframework_files(&tmp_dir, install_path)?;
    let _ = fs::remove_dir_all(&tmp_dir);
    if copied.is_empty() {
        anyhow::bail!("REFramework archive did not contain dinput8.dll");
    }

    save_state(
        install_path,
        &ReFrameworkState {
            version: Some(release.tag_name.clone()),
            installed_files: copied,
        },
    )?;
    let _ = crate::mods::sync_installed_plugin_tool_tracker(
        paths,
        game_id,
        TOOL_REFRAMEWORK,
        "REFramework",
        plugin_id,
        Some(release.tag_name.clone()),
        true,
    );
    let mut warnings = Vec::new();
    if cfg!(target_os = "linux") {
        warnings.push(
            "On Proton, add WINEDLLOVERRIDES=\"dinput8=n,b\" %command% to Steam launch options."
                .into(),
        );
    }
    let tool = build_status(paths, game_id, install_path, Some(&release.tag_name));
    Ok(PluginToolActionResult {
        tool,
        message: format!("Installed REFramework ({}).", release.tag_name),
        warnings,
    })
}

pub fn uninstall_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    if tool_id != TOOL_REFRAMEWORK {
        anyhow::bail!("unknown REFramework tool: {tool_id}");
    }
    let state = load_state(install_path);
    if !state.installed_files.is_empty() {
        for rel in &state.installed_files {
            if rel.to_ascii_lowercase().starts_with("reframework/") {
                continue;
            }
            let target = install_path.join(rel);
            if target.is_file() {
                let _ = fs::remove_file(&target);
            }
        }
    } else {
        let dll = install_path.join("dinput8.dll");
        if dll.is_file() {
            let _ = fs::remove_file(&dll);
        }
    }
    remove_state(install_path);
    let _ = crate::mods::remove_plugin_tool_mod(paths, game_id, TOOL_REFRAMEWORK);

    let tool = build_status(paths, game_id, install_path, None);
    Ok(PluginToolActionResult {
        tool,
        message: "Uninstalled REFramework (preserved reframework/ scripts and plugins).".into(),
        warnings: Vec::new(),
    })
}

pub fn recommended_tools(
    install_path: &Path,
    content_roots: &[&Path],
) -> Vec<PluginToolRecommendation> {
    if reframework_present(install_path) {
        return Vec::new();
    }
    let mut needs_ref = false;
    for root in content_roots {
        if looks_like_reframework(root) {
            return Vec::new();
        }
        if root.join("reframework").is_dir() || root.join("REFramework").is_dir() {
            needs_ref = true;
        }
    }
    if !needs_ref {
        return Vec::new();
    }
    vec![PluginToolRecommendation {
        tool_id: TOOL_REFRAMEWORK.into(),
        tool_name: "REFramework".into(),
        reason: "Enabled RE Engine script/plugin mods require REFramework to load.".into(),
    }]
}

fn copy_reframework_files(src: &Path, dest: &Path) -> Result<Vec<String>> {
    let mut copied = Vec::new();
    for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if name.eq_ignore_ascii_case("dinput8.dll") {
            let out = dest.join("dinput8.dll");
            fs::copy(entry.path(), &out)?;
            copied.push("dinput8.dll".into());
        }
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_game_specific_zip() {
        let assets = vec![
            GhAsset {
                name: "RE4.zip".into(),
                browser_download_url: "https://example/RE4.zip".into(),
            },
            GhAsset {
                name: "MHR.zip".into(),
                browser_download_url: "https://example/MHR.zip".into(),
            },
        ];
        assert_eq!(
            pick_reframework_asset(&assets, "residentevil42023")
                .unwrap()
                .name,
            "RE4.zip"
        );
        assert_eq!(
            pick_reframework_asset(&assets, "monsterhunterrise")
                .unwrap()
                .name,
            "MHR.zip"
        );
    }

    #[test]
    fn detects_staged_reframework() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("dinput8.dll"), b"dll").unwrap();
        assert_eq!(detect_staged_tool(tmp.path()), Some(TOOL_REFRAMEWORK));
    }
}
