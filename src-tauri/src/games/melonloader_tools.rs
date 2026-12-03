//! Optional MelonLoader mod loader managed via the Plugin Tool system.

use std::fs;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::melonloader::{looks_like_melonloader_pack, melonloader_present};
use super::{PluginToolActionResult, PluginToolRecommendation, PluginToolStatus};
use crate::config::Paths;
use crate::github_release::{self, GhAsset};
use crate::tools::install as tool_install;

pub const TOOL_MELONLOADER: &str = "melonloader";
const MELON_REPO: &str = "LavaGang/MelonLoader";
const MELON_HOMEPAGE: &str = "https://github.com/LavaGang/MelonLoader";
const STATE_FILE: &str = ".emperor-melonloader.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct MelonLoaderState {
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    installed_files: Vec<String>,
}

fn load_state(install_path: &Path) -> MelonLoaderState {
    let path = install_path.join(STATE_FILE);
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(install_path: &Path, state: &MelonLoaderState) -> Result<()> {
    let path = install_path.join(STATE_FILE);
    fs::write(&path, serde_json::to_string_pretty(state)?)
        .with_context(|| format!("write {}", path.display()))
}

fn remove_state(install_path: &Path) {
    let _ = fs::remove_file(install_path.join(STATE_FILE));
}

fn build_status(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    latest_version: Option<&str>,
) -> PluginToolStatus {
    let on_disk = melonloader_present(install_path);
    let staged = crate::mods::find_staged_file_backed_plugin_tool(paths, game_id, TOOL_MELONLOADER);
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
        Some("MelonLoader detected in the game folder.".into())
    } else if staged.is_some() {
        Some("Staged in Emperor (deploy mods to apply to the game folder).".into())
    } else {
        None
    };
    let mut notes = Vec::new();
    if cfg!(target_os = "linux") {
        notes.push(
            "On Proton, ensure WINEDLLOVERRIDES=\"version=n,b\" %command% is set in Steam launch options."
                .into(),
        );
    }
    PluginToolStatus {
        id: TOOL_MELONLOADER.into(),
        name: "MelonLoader".into(),
        description: "Universal Unity mod loader (Mono & IL2CPP) loading mods from Mods/ and Plugins/.".into(),
        homepage_url: Some(MELON_HOMEPAGE.into()),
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
    let release = github_release::fetch_latest_release(MELON_REPO)
        .await?
        .ok_or_else(|| anyhow!("MelonLoader has no GitHub releases"))?;
    Ok(vec![build_status(
        paths,
        game_id,
        install_path,
        Some(&release.tag_name),
    )])
}

pub fn pick_melonloader_asset<'a>(assets: &'a [GhAsset]) -> Option<&'a GhAsset> {
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("MelonLoader.x64.zip"))
        .or_else(|| {
            assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.contains("melonloader") && lower.contains("x64") && lower.ends_with(".zip")
            })
        })
}

pub async fn install_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    domain: &str,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    if tool_id != TOOL_MELONLOADER {
        anyhow::bail!("unknown MelonLoader tool: {tool_id}");
    }
    let release = github_release::fetch_latest_release(MELON_REPO)
        .await?
        .ok_or_else(|| anyhow!("MelonLoader has no GitHub releases"))?;
    let asset = pick_melonloader_asset(&release.assets)
        .ok_or_else(|| anyhow!("MelonLoader release {} has no x64 .zip asset", release.tag_name))?;
    let bytes = github_release::download_bytes(&asset.browser_download_url).await?;

    let tmp_dir = paths
        .cache_dir
        .join("melonloader-extract")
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
        &MelonLoaderState {
            version: Some(release.tag_name.clone()),
            installed_files: copied,
        },
    )?;
    let _ = crate::mods::sync_installed_plugin_tool_tracker(
        paths,
        game_id,
        TOOL_MELONLOADER,
        "MelonLoader",
        domain,
        Some(release.tag_name.clone()),
        true,
    );
    let mut warnings = Vec::new();
    if cfg!(target_os = "linux") {
        warnings.push(
            "On Proton, add WINEDLLOVERRIDES=\"version=n,b\" %command% to Steam launch options."
                .into(),
        );
    }
    let tool = build_status(paths, game_id, install_path, Some(&release.tag_name));
    Ok(PluginToolActionResult {
        tool,
        message: format!("Installed MelonLoader ({}).", release.tag_name),
        warnings,
    })
}

pub fn uninstall_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    if tool_id != TOOL_MELONLOADER {
        anyhow::bail!("unknown MelonLoader tool: {tool_id}");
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
        let ml_dir = install_path.join("MelonLoader");
        if ml_dir.is_dir()
            && fs::read_dir(&ml_dir)
                .map(|mut it| it.next().is_none())
                .unwrap_or(false)
        {
            let _ = fs::remove_dir(&ml_dir);
        }
    } else {
        for name in ["version.dll", "dobby.dll"] {
            let p = install_path.join(name);
            if p.is_file() {
                let _ = fs::remove_file(&p);
            }
        }
        let ml_dir = install_path.join("MelonLoader");
        if ml_dir.is_dir() {
            let _ = fs::remove_dir_all(&ml_dir);
        }
    }
    remove_state(install_path);
    let _ = crate::mods::remove_plugin_tool_mod(paths, game_id, TOOL_MELONLOADER);

    let tool = build_status(paths, game_id, install_path, None);
    Ok(PluginToolActionResult {
        tool,
        message: "Uninstalled MelonLoader (preserved Mods/, Plugins/, UserData/, and UserLibs/)."
            .into(),
        warnings: Vec::new(),
    })
}

pub fn recommended_tools(
    install_path: &Path,
    content_roots: &[&Path],
) -> Vec<PluginToolRecommendation> {
    if melonloader_present(install_path) {
        return Vec::new();
    }
    let mut has_regular_mod = false;
    for root in content_roots {
        if looks_like_melonloader_pack(root) {
            return Vec::new();
        }
        has_regular_mod = true;
    }
    if !has_regular_mod {
        return Vec::new();
    }
    vec![PluginToolRecommendation {
        tool_id: TOOL_MELONLOADER.into(),
        tool_name: "MelonLoader".into(),
        reason: "Enabled mods require MelonLoader to load.".into(),
    }]
}

pub fn detect_staged_tool(content_root: &Path) -> Option<&'static str> {
    if looks_like_melonloader_pack(content_root) {
        Some(TOOL_MELONLOADER)
    } else {
        None
    }
}

fn is_user_preserved_path(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    lower.starts_with("mods/")
        || lower.starts_with("plugins/")
        || lower.starts_with("userdata/")
        || lower.starts_with("userlibs/")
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

    fn test_paths(dir: &Path) -> Paths {
        Paths {
            config_dir: dir.join("cfg"),
            data_dir: dir.join("data"),
            cache_dir: dir.join("cache"),
        }
    }

    #[test]
    fn picks_x64_zip_asset() {
        let assets = vec![
            GhAsset {
                name: "MelonLoader.x86.zip".into(),
                browser_download_url: "https://example/x86.zip".into(),
            },
            GhAsset {
                name: "MelonLoader.x64.zip".into(),
                browser_download_url: "https://example/x64.zip".into(),
            },
        ];
        assert_eq!(
            pick_melonloader_asset(&assets).unwrap().name,
            "MelonLoader.x64.zip"
        );
    }

    #[test]
    fn uninstall_preserves_user_mods_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = test_paths(tmp.path());
        let install = tmp.path().join("game");
        fs::create_dir_all(install.join("MelonLoader")).unwrap();
        fs::create_dir_all(install.join("Mods")).unwrap();
        fs::write(install.join("version.dll"), b"dll").unwrap();
        fs::write(install.join("MelonLoader/MelonLoader.dll"), b"core").unwrap();
        fs::write(install.join("Mods/UserMod.dll"), b"user").unwrap();
        save_state(
            &install,
            &MelonLoaderState {
                version: Some("v0.6.6".into()),
                installed_files: vec![
                    "version.dll".into(),
                    "MelonLoader/MelonLoader.dll".into(),
                    "Mods/UserMod.dll".into(),
                ],
            },
        )
        .unwrap();

        let res = uninstall_tool(&paths, "game-ml", &install, TOOL_MELONLOADER).unwrap();
        assert!(!res.tool.installed);
        assert!(!install.join("version.dll").exists());
        assert!(install.join("Mods/UserMod.dll").is_file());
    }
}
