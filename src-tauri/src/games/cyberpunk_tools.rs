//! Optional RED4ext loader managed via the Plugin Tool system for Cyberpunk 2077.

use std::fs;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::{PluginToolActionResult, PluginToolRecommendation, PluginToolStatus};
use crate::config::Paths;
use crate::github_release::{self, GhAsset};
use crate::tools::install as tool_install;

pub const TOOL_RED4EXT: &str = "red4ext";
const RED4EXT_REPO: &str = "WopsS/RED4ext";
const RED4EXT_HOMEPAGE: &str = "https://github.com/WopsS/RED4ext";
const STATE_FILE: &str = ".emperor-red4ext.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Red4extState {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    installed_files: Vec<String>,
}

fn load_state(install_path: &Path) -> Red4extState {
    let path = install_path.join(STATE_FILE);
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(install_path: &Path, state: &Red4extState) -> Result<()> {
    let path = install_path.join(STATE_FILE);
    fs::write(&path, serde_json::to_string_pretty(state)?)
        .with_context(|| format!("write {}", path.display()))
}

fn remove_state(install_path: &Path) {
    let _ = fs::remove_file(install_path.join(STATE_FILE));
}

pub fn red4ext_present(install_path: &Path) -> bool {
    install_path.join("red4ext").join("RED4ext.dll").is_file()
        || (install_path.join("bin").join("x64").join("winmm.dll").is_file()
            && install_path.join("red4ext").is_dir())
}

pub fn looks_like_red4ext(content_root: &Path) -> bool {
    content_root.join("red4ext").join("RED4ext.dll").is_file()
        || (content_root.join("bin").join("x64").join("winmm.dll").is_file()
            && content_root.join("red4ext").is_dir())
}

pub fn detect_staged_tool(content_root: &Path) -> Option<&'static str> {
    if looks_like_red4ext(content_root) {
        Some(TOOL_RED4EXT)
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
    let on_disk = red4ext_present(install_path);
    let staged = crate::mods::find_staged_file_backed_plugin_tool(paths, game_id, TOOL_RED4EXT);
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
        Some("RED4ext detected in the game folder.".into())
    } else if staged.is_some() {
        Some("Staged in Emperor (deploy mods to apply to the game folder).".into())
    } else {
        None
    };
    let mut notes = Vec::new();
    if cfg!(target_os = "linux") {
        notes.push(
            "On Proton, ensure WINEDLLOVERRIDES=\"winmm,version=n,b\" %command% is set in Steam launch options."
                .into(),
        );
    }
    PluginToolStatus {
        id: TOOL_RED4EXT.into(),
        name: "RED4ext".into(),
        description: "Script extender and native plugin loader for Cyberpunk 2077.".into(),
        homepage_url: Some(RED4EXT_HOMEPAGE.into()),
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
    let release = github_release::fetch_latest_release(RED4EXT_REPO)
        .await?
        .ok_or_else(|| anyhow!("RED4ext has no GitHub releases"))?;
    Ok(vec![build_status(
        paths,
        game_id,
        install_path,
        Some(&release.tag_name),
    )])
}

pub fn pick_red4ext_asset<'a>(assets: &'a [GhAsset]) -> Option<&'a GhAsset> {
    assets.iter().find(|a| {
        let lower = a.name.to_ascii_lowercase();
        lower.starts_with("red4ext_") && lower.ends_with(".zip") && !lower.contains("pdb")
    })
}

pub async fn install_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    if tool_id != TOOL_RED4EXT {
        anyhow::bail!("unknown Cyberpunk 2077 tool: {tool_id}");
    }
    let release = github_release::fetch_latest_release(RED4EXT_REPO)
        .await?
        .ok_or_else(|| anyhow!("RED4ext has no GitHub releases"))?;
    let asset = pick_red4ext_asset(&release.assets)
        .ok_or_else(|| anyhow!("RED4ext release {} has no .zip asset", release.tag_name))?;
    let bytes = github_release::download_bytes(&asset.browser_download_url).await?;

    let tmp_dir = paths
        .cache_dir
        .join("red4ext-extract")
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&tmp_dir)?;
    if let Err(e) = tool_install::extract_archive(&bytes, &asset.name, &tmp_dir) {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(e);
    }

    let copied = copy_tree_tracked(&tmp_dir, install_path)?;
    let _ = fs::remove_dir_all(&tmp_dir);

    save_state(
        install_path,
        &Red4extState {
            version: Some(release.tag_name.clone()),
            installed_files: copied,
        },
    )?;
    let _ = crate::mods::sync_installed_plugin_tool_tracker(
        paths,
        game_id,
        TOOL_RED4EXT,
        "RED4ext",
        "cyberpunk2077",
        Some(release.tag_name.clone()),
        true,
    );
    let tool = build_status(paths, game_id, install_path, Some(&release.tag_name));
    Ok(PluginToolActionResult {
        tool,
        message: format!("Installed RED4ext ({}).", release.tag_name),
        warnings: Vec::new(),
    })
}

pub fn uninstall_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    if tool_id != TOOL_RED4EXT {
        anyhow::bail!("unknown Cyberpunk 2077 tool: {tool_id}");
    }
    let state = load_state(install_path);
    if !state.installed_files.is_empty() {
        for rel in &state.installed_files {
            if rel.to_ascii_lowercase().starts_with("red4ext/plugins/") {
                continue;
            }
            let target = install_path.join(rel);
            if target.is_file() {
                let _ = fs::remove_file(&target);
            }
        }
    } else {
        for name in ["red4ext/RED4ext.dll", "bin/x64/winmm.dll"] {
            let p = install_path.join(name);
            if p.is_file() {
                let _ = fs::remove_file(&p);
            }
        }
    }
    remove_state(install_path);
    let _ = crate::mods::remove_plugin_tool_mod(paths, game_id, TOOL_RED4EXT);

    let tool = build_status(paths, game_id, install_path, None);
    Ok(PluginToolActionResult {
        tool,
        message: "Uninstalled RED4ext (preserved red4ext/plugins/).".into(),
        warnings: Vec::new(),
    })
}

pub fn recommended_tools(
    install_path: &Path,
    content_roots: &[&Path],
) -> Vec<PluginToolRecommendation> {
    if red4ext_present(install_path) {
        return Vec::new();
    }
    let mut needs = false;
    for root in content_roots {
        if looks_like_red4ext(root) {
            return Vec::new();
        }
        if root.join("red4ext").join("plugins").is_dir() {
            needs = true;
        }
    }
    if !needs {
        return Vec::new();
    }
    vec![PluginToolRecommendation {
        tool_id: TOOL_RED4EXT.into(),
        tool_name: "RED4ext".into(),
        reason: "Enabled red4ext/plugins/ mods require RED4ext to load.".into(),
    }]
}

fn copy_tree_tracked(src: &Path, dest: &Path) -> Result<Vec<String>> {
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
        copied.push(rel.to_string_lossy().replace('\\', "/"));
    }
    Ok(copied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_red4ext_zip() {
        let assets = vec![
            GhAsset {
                name: "red4ext_1.27.0_pdb.zip".into(),
                browser_download_url: "https://example/pdb.zip".into(),
            },
            GhAsset {
                name: "red4ext_1.27.0.zip".into(),
                browser_download_url: "https://example/red4ext.zip".into(),
            },
        ];
        assert_eq!(
            pick_red4ext_asset(&assets).unwrap().name,
            "red4ext_1.27.0.zip"
        );
    }
}
