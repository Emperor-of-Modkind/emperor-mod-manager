//! Optional Unity Mod Manager (UMM) loader managed via the Plugin Tool system
//! for Owlcat RPG titles (Pathfinder: WOTR, Warhammer 40,000: Rogue Trader).

use std::fs;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::{PluginToolActionResult, PluginToolRecommendation, PluginToolStatus};
use crate::config::Paths;
use crate::github_release::{self, GhAsset};
use crate::tools::install as tool_install;

pub const TOOL_UMM: &str = "umm";
const UMM_REPO: &str = "newman55/unity-mod-manager";
const UMM_HOMEPAGE: &str = "https://github.com/newman55/unity-mod-manager";
const STATE_FILE: &str = ".emperor-umm.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct UmmState {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    installed_files: Vec<String>,
}

fn load_state(install_path: &Path) -> UmmState {
    let path = install_path.join(STATE_FILE);
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(install_path: &Path, state: &UmmState) -> Result<()> {
    let path = install_path.join(STATE_FILE);
    fs::write(&path, serde_json::to_string_pretty(state)?)
        .with_context(|| format!("write {}", path.display()))
}

fn remove_state(install_path: &Path) {
    let _ = fs::remove_file(install_path.join(STATE_FILE));
}

pub fn umm_present(install_path: &Path) -> bool {
    install_path.join("UnityModManager").is_dir()
        || (install_path.join("winhttp.dll").is_file()
            && install_path.join("doorstop_config.ini").is_file())
}

pub fn looks_like_umm(content_root: &Path) -> bool {
    content_root.join("UnityModManager").is_dir()
        || content_root.join("UnityModManager.exe").is_file()
}

pub fn detect_staged_tool(content_root: &Path) -> Option<&'static str> {
    if looks_like_umm(content_root) {
        Some(TOOL_UMM)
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
    let on_disk = umm_present(install_path);
    let staged = crate::mods::find_staged_file_backed_plugin_tool(paths, game_id, TOOL_UMM);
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
        Some("Unity Mod Manager detected in the game folder.".into())
    } else if staged.is_some() {
        Some("Staged in Emperor (deploy mods to apply to the game folder).".into())
    } else {
        None
    };
    PluginToolStatus {
        id: TOOL_UMM.into(),
        name: "Unity Mod Manager (UMM)".into(),
        description: "Mod loader for Unity/Owlcat RPGs (Info.json mods).".into(),
        homepage_url: Some(UMM_HOMEPAGE.into()),
        installed,
        installed_version,
        latest_version: latest_version.map(str::to_string),
        update_available,
        status_detail,
        notes: Vec::new(),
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
    let release = github_release::fetch_latest_release(UMM_REPO)
        .await?
        .ok_or_else(|| anyhow!("Unity Mod Manager has no GitHub releases"))?;
    Ok(vec![build_status(
        paths,
        game_id,
        install_path,
        Some(&release.tag_name),
    )])
}

pub fn pick_umm_asset<'a>(assets: &'a [GhAsset]) -> Option<&'a GhAsset> {
    assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower.ends_with(".zip") && lower.contains("unitymodmanager")
    })
}

pub async fn install_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    domain: &str,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    if tool_id != TOOL_UMM {
        anyhow::bail!("unknown UMM tool: {tool_id}");
    }
    let release = github_release::fetch_latest_release(UMM_REPO)
        .await?
        .ok_or_else(|| anyhow!("Unity Mod Manager has no GitHub releases"))?;
    let asset = pick_umm_asset(&release.assets)
        .ok_or_else(|| anyhow!("UMM release {} has no .zip asset", release.tag_name))?;
    let bytes = github_release::download_bytes(&asset.browser_download_url).await?;

    let tmp_dir = paths
        .cache_dir
        .join("umm-extract")
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&tmp_dir)?;
    if let Err(e) = tool_install::extract_archive(&bytes, &asset.name, &tmp_dir) {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(e);
    }

    let dest = install_path.join("UnityModManager");
    let copied = copy_tree_tracked(&tmp_dir, &dest, "UnityModManager")?;
    let _ = fs::remove_dir_all(&tmp_dir);

    save_state(
        install_path,
        &UmmState {
            version: Some(release.tag_name.clone()),
            installed_files: copied,
        },
    )?;
    let _ = crate::mods::sync_installed_plugin_tool_tracker(
        paths,
        game_id,
        TOOL_UMM,
        "Unity Mod Manager (UMM)",
        domain,
        Some(release.tag_name.clone()),
        true,
    );
    let tool = build_status(paths, game_id, install_path, Some(&release.tag_name));
    Ok(PluginToolActionResult {
        tool,
        message: format!("Installed Unity Mod Manager ({}).", release.tag_name),
        warnings: Vec::new(),
    })
}

pub fn uninstall_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    if tool_id != TOOL_UMM {
        anyhow::bail!("unknown UMM tool: {tool_id}");
    }
    let state = load_state(install_path);
    if !state.installed_files.is_empty() {
        for rel in &state.installed_files {
            if rel.to_ascii_lowercase().starts_with("mods/") {
                continue;
            }
            let target = install_path.join(rel);
            if target.is_file() {
                let _ = fs::remove_file(&target);
            }
        }
    }
    let umm_dir = install_path.join("UnityModManager");
    if umm_dir.is_dir() {
        let _ = fs::remove_dir_all(&umm_dir);
    }
    remove_state(install_path);
    let _ = crate::mods::remove_plugin_tool_mod(paths, game_id, TOOL_UMM);

    let tool = build_status(paths, game_id, install_path, None);
    Ok(PluginToolActionResult {
        tool,
        message: "Uninstalled Unity Mod Manager (preserved Mods/).".into(),
        warnings: Vec::new(),
    })
}

pub fn recommended_tools(
    install_path: &Path,
    content_roots: &[&Path],
) -> Vec<PluginToolRecommendation> {
    if umm_present(install_path) {
        return Vec::new();
    }
    let mut needs = false;
    for root in content_roots {
        if looks_like_umm(root) {
            return Vec::new();
        }
        if root.join("Info.json").is_file() || root.join("info.json").is_file() {
            needs = true;
        }
    }
    if !needs {
        return Vec::new();
    }
    vec![PluginToolRecommendation {
        tool_id: TOOL_UMM.into(),
        tool_name: "Unity Mod Manager (UMM)".into(),
        reason: "Enabled Info.json mods require Unity Mod Manager to load.".into(),
    }]
}

fn copy_tree_tracked(src: &Path, dest: &Path, prefix: &str) -> Result<Vec<String>> {
    let mut copied = Vec::new();
    for entry in WalkDir::new(src).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry.path().strip_prefix(src)?;
        let out = dest.join(rel);
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(entry.path(), &out)
            .with_context(|| format!("copy {} to {}", entry.path().display(), out.display()))?;
        copied.push(format!("{prefix}/{}", rel.to_string_lossy().replace('\\', "/")));
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_staged_umm() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("UnityModManager")).unwrap();
        assert_eq!(detect_staged_tool(tmp.path()), Some(TOOL_UMM));
    }
}
