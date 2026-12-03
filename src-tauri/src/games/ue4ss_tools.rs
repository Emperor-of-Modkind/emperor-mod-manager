//! Optional UE4SS (RE-UE4SS) loader/framework managed via the Plugin Tool system
//! for Unreal Engine 4 / 5 titles.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::unreal_engine::{
    detect_ue_layout_with_preferred, resolve_layout, staging_has_logicmod_marker, UeLayout,
};
use super::{PluginToolActionResult, PluginToolRecommendation, PluginToolStatus};
use crate::config::{self, Paths};
use crate::github_release::{self, GhAsset, GhRelease};
use crate::tools::install as tool_install;

pub const TOOL_UE4SS: &str = "ue4ss";
pub const TOOL_UE4SS_EXPERIMENTAL: &str = "ue4ss_experimental";

const CHANNEL_STABLE: &str = "stable";
const CHANNEL_EXPERIMENTAL: &str = "experimental";

const UE4SS_REPO: &str = "UE4SS-RE/RE-UE4SS";
const UE4SS_HOMEPAGE: &str = "https://github.com/UE4SS-RE/RE-UE4SS";
const EXPERIMENTAL_TAG: &str = "experimental-latest";

const STATE_FILE: &str = ".emperor-ue4ss.json";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Ue4ssState {
    #[serde(default)]
    channel: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    binaries_rel: Option<String>,
    #[serde(default)]
    installed_files: Vec<String>,
}

fn load_state(install_path: &Path) -> Ue4ssState {
    let path = install_path.join(STATE_FILE);
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(install_path: &Path, state: &Ue4ssState) -> Result<()> {
    let path = install_path.join(STATE_FILE);
    fs::write(&path, serde_json::to_string_pretty(state)?)
        .with_context(|| format!("write {}", path.display()))
}

fn remove_state(install_path: &Path) {
    let _ = fs::remove_file(install_path.join(STATE_FILE));
}

fn resolve_project_override(paths: &Paths, game_id: &str) -> Option<String> {
    if game_id.is_empty() {
        return None;
    }
    let cfg = config::load_config(paths).ok()?;
    cfg.managed_games
        .into_iter()
        .find(|g| g.id == game_id)
        .and_then(|g| g.project_name)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn detect_layout_for_game(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    preferred_project: Option<&str>,
) -> Option<UeLayout> {
    let override_name = resolve_project_override(paths, game_id);
    let preferred = override_name.as_deref().or(preferred_project);
    detect_ue_layout_with_preferred(install_path, preferred).or_else(|| {
        preferred.map(|name| UeLayout {
            project_name: name.to_string(),
            binaries_platform: "Win64".into(),
        })
    })
}

fn resolve_layout_for_game(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    preferred_project: Option<&str>,
) -> Result<UeLayout> {
    let override_name = resolve_project_override(paths, game_id);
    let preferred = override_name.as_deref().or(preferred_project);
    resolve_layout(install_path, preferred)
}

fn binaries_dir_from_state_or_layout(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    preferred_project: Option<&str>,
    state: &Ue4ssState,
) -> Option<(PathBuf, String)> {
    if let Some(layout) = detect_layout_for_game(paths, game_id, install_path, preferred_project) {
        let rel = format!("{}/Binaries/{}", layout.project_name, layout.binaries_platform);
        return Some((layout.binaries_dir(install_path), rel));
    }
    state
        .binaries_rel
        .as_ref()
        .map(|rel| (install_path.join(rel), rel.clone()))
}

/// Returns true if UE4SS core binaries are present in `binaries_dir`.
pub fn ue4ss_present_in(binaries_dir: &Path) -> bool {
    if binaries_dir.join("ue4ss").join("UE4SS.dll").is_file()
        || binaries_dir.join("UE4SS.dll").is_file()
    {
        return true;
    }
    let ue4ss_dir = binaries_dir.join("ue4ss");
    if ue4ss_dir.is_dir() {
        for proxy in ["dwmapi.dll", "xinput1_3.dll", "xinput1_4.dll"] {
            if binaries_dir.join(proxy).is_file() {
                return true;
            }
        }
    }
    false
}

/// Returns true if UE4SS is present for `install_path`.
pub fn ue4ss_present(install_path: &Path, preferred_project: Option<&str>) -> bool {
    let Some(layout) = detect_ue_layout_with_preferred(install_path, preferred_project) else {
        return false;
    };
    ue4ss_present_in(&layout.binaries_dir(install_path))
}

fn build_channel_status(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    preferred_project: Option<&str>,
    channel: &str,
    latest_version: Option<&str>,
) -> PluginToolStatus {
    let state = load_state(install_path);
    let target = binaries_dir_from_state_or_layout(
        paths,
        game_id,
        install_path,
        preferred_project,
        &state,
    );
    let present_on_disk = target
        .as_ref()
        .map(|(dir, _)| ue4ss_present_in(dir))
        .unwrap_or(false);

    let is_experimental = channel == CHANNEL_EXPERIMENTAL;
    let (id, name, description) = if is_experimental {
        (
            TOOL_UE4SS_EXPERIMENTAL,
            "UE4SS (Experimental)",
            "Rolling experimental RE-UE4SS build for newer Unreal Engine 5.4+ titles.",
        )
    } else {
        (
            TOOL_UE4SS,
            "UE4SS",
            "Unreal Engine 4/5 scripting system, Lua mod loader, and Blueprint LogicMods framework.",
        )
    };

    let staged = crate::mods::find_staged_file_backed_plugin_tool(paths, game_id, id);

    let active_channel = state.channel.as_deref();
    let installed_on_disk = if !present_on_disk {
        false
    } else {
        match active_channel {
            Some(ch) => ch == channel,
            // Unmanaged pre-existing UE4SS install: surface on the primary stable card.
            None => channel == CHANNEL_STABLE,
        }
    };
    let installed = installed_on_disk || staged.is_some();

    let installed_version = if installed_on_disk {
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

    let status_detail = if installed_on_disk {
        target
            .as_ref()
            .map(|(_, rel)| format!("UE4SS detected under {rel}."))
            .or_else(|| Some("UE4SS detected in game Binaries folder.".into()))
    } else if staged.is_some() {
        Some("Staged in Emperor (deploy mods to apply to the game folder).".into())
    } else if present_on_disk {
        let other = if is_experimental {
            "Stable UE4SS"
        } else {
            "UE4SS (Experimental)"
        };
        Some(format!(
            "{other} is currently installed. Installing this build will switch channels while preserving ue4ss/Mods and UE4SS-settings.ini."
        ))
    } else {
        None
    };

    let mut notes = Vec::new();
    if installed && state.installed_files.is_empty() {
        notes.push(
            "Detected an existing unmanaged UE4SS install. Reinstalling or uninstalling will preserve ue4ss/Mods and UE4SS-settings.ini."
                .into(),
        );
    }
    if target.is_none() {
        notes.push(
            "Unreal project folder could not be auto-detected yet. Set a project folder name in game settings if installation fails."
                .into(),
        );
    }

    PluginToolStatus {
        id: id.into(),
        name: name.into(),
        description: description.into(),
        homepage_url: Some(UE4SS_HOMEPAGE.into()),
        installed,
        installed_version,
        latest_version: latest_version.map(str::to_string),
        update_available,
        status_detail,
        notes,
        can_uninstall: installed,
    }
}

pub fn tools_status(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    preferred_project: Option<&str>,
) -> Vec<PluginToolStatus> {
    vec![
        build_channel_status(
            paths,
            game_id,
            install_path,
            preferred_project,
            CHANNEL_STABLE,
            None,
        ),
        build_channel_status(
            paths,
            game_id,
            install_path,
            preferred_project,
            CHANNEL_EXPERIMENTAL,
            None,
        ),
    ]
}

pub async fn check_tool_updates(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    preferred_project: Option<&str>,
) -> Result<Vec<PluginToolStatus>> {
    let stable_latest = github_release::fetch_latest_release(UE4SS_REPO)
        .await?
        .map(|r| {
            let asset = select_ue4ss_asset(&r);
            version_for_release(CHANNEL_STABLE, &r, asset)
        });
    let exp_latest = github_release::fetch_release_by_tag(UE4SS_REPO, EXPERIMENTAL_TAG)
        .await
        .ok()
        .flatten()
        .map(|r| {
            let asset = select_ue4ss_asset(&r);
            version_for_release(CHANNEL_EXPERIMENTAL, &r, asset)
        });

    Ok(vec![
        build_channel_status(
            paths,
            game_id,
            install_path,
            preferred_project,
            CHANNEL_STABLE,
            stable_latest.as_deref(),
        ),
        build_channel_status(
            paths,
            game_id,
            install_path,
            preferred_project,
            CHANNEL_EXPERIMENTAL,
            exp_latest.as_deref(),
        ),
    ])
}

pub async fn install_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    preferred_project: Option<&str>,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    let channel = match tool_id {
        TOOL_UE4SS => CHANNEL_STABLE,
        TOOL_UE4SS_EXPERIMENTAL => CHANNEL_EXPERIMENTAL,
        other => anyhow::bail!("unknown UE4SS tool: {other}"),
    };

    let release = match channel {
        CHANNEL_STABLE => github_release::fetch_latest_release(UE4SS_REPO)
            .await?
            .ok_or_else(|| anyhow!("RE-UE4SS has no GitHub releases"))?,
        CHANNEL_EXPERIMENTAL => github_release::fetch_release_by_tag(UE4SS_REPO, EXPERIMENTAL_TAG)
            .await?
            .ok_or_else(|| anyhow!("RE-UE4SS {EXPERIMENTAL_TAG} release was not found"))?,
        _ => unreachable!(),
    };

    let asset = select_ue4ss_asset(&release).ok_or_else(|| {
        anyhow!(
            "RE-UE4SS release {} has no standard .zip asset",
            release.tag_name
        )
    })?;
    let version = version_for_release(channel, &release, Some(asset));
    let bytes = github_release::download_bytes(&asset.browser_download_url).await?;

    install_from_archive_bytes(
        paths,
        game_id,
        install_path,
        preferred_project,
        channel,
        &version,
        &asset.name,
        &bytes,
    )
}

#[allow(clippy::too_many_arguments)]
fn install_from_archive_bytes(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    preferred_project: Option<&str>,
    channel: &str,
    version: &str,
    asset_name: &str,
    bytes: &[u8],
) -> Result<PluginToolActionResult> {
    let layout = resolve_layout_for_game(paths, game_id, install_path, preferred_project)?;
    let binaries_dir = layout.binaries_dir(install_path);
    let binaries_rel = format!("{}/Binaries/{}", layout.project_name, layout.binaries_platform);
    fs::create_dir_all(&binaries_dir)
        .with_context(|| format!("create {}", binaries_dir.display()))?;

    let tmp_dir = paths
        .cache_dir
        .join("ue4ss-extract")
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&tmp_dir)?;
    if let Err(e) = tool_install::extract_archive(bytes, asset_name, &tmp_dir) {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(e);
    }

    let source_root = peel_ue4ss_wrapper(&tmp_dir);
    if !looks_like_ue4ss_tree(&source_root) {
        let _ = fs::remove_dir_all(&tmp_dir);
        anyhow::bail!("downloaded UE4SS archive ({asset_name}) did not contain UE4SS files");
    }

    let prev_state = load_state(install_path);
    let prev_binaries_dir = prev_state
        .binaries_rel
        .as_ref()
        .map(|rel| install_path.join(rel))
        .unwrap_or_else(|| binaries_dir.clone());

    // Copy new files first into destination, preserving existing user config files.
    let copy_res = copy_ue4ss_tree(&source_root, &binaries_dir);
    let _ = fs::remove_dir_all(&tmp_dir);
    let installed_files = copy_res?;

    // Remove stale files tracked from a previous managed install / channel switch.
    let new_set: HashSet<String> = installed_files
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    for old_rel in &prev_state.installed_files {
        if is_user_preserved_path(old_rel) {
            continue;
        }
        if prev_binaries_dir == binaries_dir && new_set.contains(&old_rel.to_ascii_lowercase()) {
            continue;
        }
        let old_path = prev_binaries_dir.join(old_rel);
        if old_path.is_file() {
            let _ = fs::remove_file(&old_path);
        }
    }

    save_state(
        install_path,
        &Ue4ssState {
            channel: Some(channel.to_string()),
            version: Some(version.to_string()),
            binaries_rel: Some(binaries_rel.clone()),
            installed_files,
        },
    )?;

    let (tool_id, other_id, label) = if channel == CHANNEL_EXPERIMENTAL {
        (TOOL_UE4SS_EXPERIMENTAL, TOOL_UE4SS, "UE4SS (Experimental)")
    } else {
        (TOOL_UE4SS, TOOL_UE4SS_EXPERIMENTAL, "UE4SS")
    };
    let _ = crate::mods::sync_installed_plugin_tool_tracker(
        paths,
        game_id,
        tool_id,
        label,
        "",
        Some(version.to_string()),
        true,
    );
    let _ = crate::mods::sync_installed_plugin_tool_tracker(
        paths, game_id, other_id, "", "", None, false,
    );
    let tool = build_channel_status(
        paths,
        game_id,
        install_path,
        preferred_project,
        channel,
        Some(version),
    );
    Ok(PluginToolActionResult {
        tool,
        message: format!("Installed {label} ({version}) into {binaries_rel}."),
        warnings: Vec::new(),
    })
}

pub fn uninstall_tool(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    preferred_project: Option<&str>,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    let channel = match tool_id {
        TOOL_UE4SS => CHANNEL_STABLE,
        TOOL_UE4SS_EXPERIMENTAL => CHANNEL_EXPERIMENTAL,
        other => anyhow::bail!("unknown UE4SS tool: {other}"),
    };

    let state = load_state(install_path);
    let binaries_dir = binaries_dir_from_state_or_layout(
        paths,
        game_id,
        install_path,
        preferred_project,
        &state,
    )
    .map(|(dir, _)| dir);

    if let Some(dir) = binaries_dir.as_deref() {
        if !state.installed_files.is_empty() {
            for rel in &state.installed_files {
                if is_user_preserved_path(rel) {
                    continue;
                }
                let target = dir.join(rel);
                if target.is_file() {
                    let _ = fs::remove_file(&target);
                }
            }
        } else {
            // Fallback cleanup for unmanaged UE4SS installs: remove core loader and proxy DLLs,
            // preserving ue4ss/Mods and ue4ss/UE4SS-settings.ini.
            for file in [
                "dwmapi.dll",
                "xinput1_3.dll",
                "xinput1_4.dll",
                "UE4SS.dll",
                "ue4ss/UE4SS.dll",
                "ue4ss/UE4SS.pdb",
                "ue4ss/UE4SS.log",
                "ue4ss/README.md",
                "ue4ss/Changelog.md",
            ] {
                let p = dir.join(file);
                if p.is_file() {
                    let _ = fs::remove_file(&p);
                }
            }
            let sigs = dir.join("ue4ss").join("UE4SS_Signatures");
            if sigs.is_dir() {
                let _ = fs::remove_dir_all(&sigs);
            }
        }

        let ue4ss_dir = dir.join("ue4ss");
        if ue4ss_dir.is_dir() {
            prune_empty_dirs(&ue4ss_dir);
        }
    }

    remove_state(install_path);
    let _ = crate::mods::remove_plugin_tool_mod(paths, game_id, tool_id);

    let tool = build_channel_status(
        paths,
        game_id,
        install_path,
        preferred_project,
        channel,
        None,
    );
    Ok(PluginToolActionResult {
        tool,
        message: "Uninstalled UE4SS (preserved user mods in ue4ss/Mods and UE4SS-settings.ini)."
            .into(),
        warnings: Vec::new(),
    })
}

pub fn detect_staged_tool(content_root: &Path) -> Option<&'static str> {
    if root_bundles_ue4ss(content_root) {
        Some(TOOL_UE4SS)
    } else {
        None
    }
}

pub fn recommended_tools(
    install_path: &Path,
    preferred_project: Option<&str>,
    content_roots: &[&Path],
) -> Vec<PluginToolRecommendation> {
    if ue4ss_present(install_path, preferred_project) {
        return Vec::new();
    }

    let mut needs_ue4ss = false;
    for root in content_roots {
        if root_bundles_ue4ss(root) {
            return Vec::new();
        }
        if root_needs_ue4ss(root) {
            needs_ue4ss = true;
        }
    }

    if !needs_ue4ss {
        return Vec::new();
    }

    vec![PluginToolRecommendation {
        tool_id: TOOL_UE4SS.into(),
        tool_name: "UE4SS".into(),
        reason: "Enabled script mods or LogicMods require UE4SS to load.".into(),
    }]
}

/// Select the standard non-developer `.zip` asset from a RE-UE4SS GitHub release.
pub(crate) fn select_ue4ss_asset(release: &GhRelease) -> Option<&GhAsset> {
    let zips: Vec<&GhAsset> = release
        .assets
        .iter()
        .filter(|a| {
            let lower = a.name.to_ascii_lowercase();
            lower.ends_with(".zip") && !lower.starts_with("zdev")
        })
        .collect();

    zips.iter()
        .copied()
        .find(|a| a.name.to_ascii_lowercase().starts_with("ue4ss"))
        .or_else(|| zips.into_iter().next())
}

pub(crate) fn version_for_release(
    channel: &str,
    release: &GhRelease,
    asset: Option<&GhAsset>,
) -> String {
    if channel == CHANNEL_EXPERIMENTAL {
        if let Some(a) = asset {
            if let Some(parsed) = parse_asset_version(&a.name) {
                return parsed;
            }
        }
    }
    release.tag_name.clone()
}

fn parse_asset_version(asset_name: &str) -> Option<String> {
    let stem = asset_name
        .strip_suffix(".zip")
        .or_else(|| asset_name.strip_suffix(".ZIP"))?;
    let trimmed = stem
        .strip_prefix("UE4SS_")
        .or_else(|| stem.strip_prefix("ue4ss_"))
        .or_else(|| stem.strip_prefix("UE4SS-"))
        .or_else(|| stem.strip_prefix("ue4ss-"))
        .unwrap_or(stem)
        .trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn peel_ue4ss_wrapper(root: &Path) -> PathBuf {
    let mut cur = root.to_path_buf();
    for _ in 0..3 {
        if looks_like_ue4ss_tree(&cur) {
            return cur;
        }
        let Ok(entries) = fs::read_dir(&cur) else {
            break;
        };
        let mut dirs = Vec::new();
        let mut has_files = false;
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_dir() {
                dirs.push(entry.path());
            } else if ft.is_file() {
                has_files = true;
            }
        }
        if !has_files && dirs.len() == 1 {
            let only = &dirs[0];
            let name = only
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if name == "ue4ss" {
                break;
            }
            cur = only.clone();
        } else {
            break;
        }
    }
    cur
}

fn looks_like_ue4ss_tree(dir: &Path) -> bool {
    dir.join("dwmapi.dll").is_file()
        || dir.join("xinput1_3.dll").is_file()
        || dir.join("UE4SS.dll").is_file()
        || dir.join("ue4ss").join("UE4SS.dll").is_file()
        || dir.join("ue4ss").is_dir()
}

fn is_user_preserved_path(rel: &str) -> bool {
    let lower = rel.replace('\\', "/").to_ascii_lowercase();
    lower == "ue4ss/ue4ss-settings.ini"
        || lower == "ue4ss-settings.ini"
        || lower == "ue4ss/mods/mods.txt"
        || lower == "mods/mods.txt"
}

fn copy_ue4ss_tree(src_root: &Path, dest_root: &Path) -> Result<Vec<String>> {
    let mut tracked = Vec::new();
    for entry in WalkDir::new(src_root).into_iter().filter_map(|e| e.ok()) {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry.path().strip_prefix(src_root)?;
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        let dest = dest_root.join(rel);

        // Preserve existing user config and mods.txt on reinstall/update.
        if is_user_preserved_path(&rel_str) && dest.is_file() {
            continue;
        }

        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("create {}", parent.display()))?;
        }
        fs::copy(entry.path(), &dest)
            .with_context(|| format!("copy {} -> {}", entry.path().display(), dest.display()))?;
        if !is_user_preserved_path(&rel_str) {
            tracked.push(rel_str);
        }
    }
    tracked.sort();
    Ok(tracked)
}

fn prune_empty_dirs(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            prune_empty_dirs(&p);
        }
    }
    if fs::read_dir(dir)
        .map(|mut it| it.next().is_none())
        .unwrap_or(false)
    {
        let _ = fs::remove_dir(dir);
    }
}

fn root_bundles_ue4ss(content_root: &Path) -> bool {
    if !content_root.is_dir() {
        return false;
    }
    for entry in WalkDir::new(content_root)
        .max_depth(4)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if name.eq_ignore_ascii_case("UE4SS.dll") {
            return true;
        }
    }
    false
}

fn root_needs_ue4ss(content_root: &Path) -> bool {
    if !content_root.is_dir() {
        return false;
    }
    if staging_has_logicmod_marker(content_root) {
        return true;
    }
    for entry in WalkDir::new(content_root)
        .max_depth(5)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let name = entry.file_name().to_string_lossy();
        if entry.file_type().is_dir() {
            if name.eq_ignore_ascii_case("ue4ss") || name.eq_ignore_ascii_case("logicmods") {
                return true;
            }
        } else if entry.file_type().is_file() && name.eq_ignore_ascii_case("main.lua") {
            if let Some(parent) = entry.path().parent().and_then(|p| p.file_name()) {
                if parent.to_string_lossy().eq_ignore_ascii_case("scripts") {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    fn test_paths(dir: &Path) -> Paths {
        Paths {
            config_dir: dir.join("cfg"),
            data_dir: dir.join("data"),
            cache_dir: dir.join("cache"),
        }
    }

    fn make_ue_install(project: &str, platform: &str) -> TempDir {
        let dir = TempDir::new().unwrap();
        fs::create_dir_all(dir.path().join(project).join("Content").join("Paks")).unwrap();
        fs::create_dir_all(dir.path().join(project).join("Binaries").join(platform)).unwrap();
        dir
    }

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let options = zip::write::SimpleFileOptions::default();
            for (name, data) in entries {
                zip.start_file(*name, options).unwrap();
                zip.write_all(data).unwrap();
            }
            zip.finish().unwrap();
        }
        buf.into_inner()
    }

    #[test]
    fn select_asset_skips_zdev_and_picks_standard_zip() {
        let release = GhRelease {
            tag_name: "v3.0.1".into(),
            prerelease: false,
            html_url: None,
            assets: vec![
                GhAsset {
                    name: "zDEV-UE4SS_v3.0.1.zip".into(),
                    browser_download_url: "https://example.invalid/zdev.zip".into(),
                },
                GhAsset {
                    name: "UE4SS_v3.0.1.zip".into(),
                    browser_download_url: "https://example.invalid/std.zip".into(),
                },
                GhAsset {
                    name: "checksums.txt".into(),
                    browser_download_url: "https://example.invalid/sums.txt".into(),
                },
            ],
        };
        let picked = select_ue4ss_asset(&release).unwrap();
        assert_eq!(picked.name, "UE4SS_v3.0.1.zip");
        assert_eq!(
            version_for_release(CHANNEL_STABLE, &release, Some(picked)),
            "v3.0.1"
        );
    }

    #[test]
    fn experimental_version_parsed_from_asset_name() {
        let release = GhRelease {
            tag_name: "experimental-latest".into(),
            prerelease: true,
            html_url: None,
            assets: vec![
                GhAsset {
                    name: "zDEV-UE4SS_v3.0.1-394-g1a2b3c4.zip".into(),
                    browser_download_url: "https://example.invalid/zdev.zip".into(),
                },
                GhAsset {
                    name: "UE4SS_v3.0.1-394-g1a2b3c4.zip".into(),
                    browser_download_url: "https://example.invalid/exp.zip".into(),
                },
            ],
        };
        let picked = select_ue4ss_asset(&release).unwrap();
        assert_eq!(picked.name, "UE4SS_v3.0.1-394-g1a2b3c4.zip");
        assert_eq!(
            version_for_release(CHANNEL_EXPERIMENTAL, &release, Some(picked)),
            "v3.0.1-394-g1a2b3c4"
        );
    }

    #[test]
    fn install_reinstall_and_uninstall_preserve_user_mods_and_settings() {
        let tmp = TempDir::new().unwrap();
        let paths = test_paths(tmp.path());
        let install = make_ue_install("Stalker2", "Win64");

        let zip_bytes = make_zip(&[
            ("UE4SS_v3.0.1/dwmapi.dll", b"proxy-v1"),
            ("UE4SS_v3.0.1/ue4ss/UE4SS.dll", b"core-v1"),
            ("UE4SS_v3.0.1/ue4ss/UE4SS-settings.ini", b"default-ini"),
            ("UE4SS_v3.0.1/ue4ss/Mods/mods.txt", b"BPModLoaderMod : 1\n"),
            (
                "UE4SS_v3.0.1/ue4ss/Mods/BPModLoaderMod/scripts/main.lua",
                b"-- builtin",
            ),
        ]);

        let res = install_from_archive_bytes(
            &paths,
            "",
            install.path(),
            Some("Stalker2"),
            CHANNEL_STABLE,
            "v3.0.1",
            "UE4SS_v3.0.1.zip",
            &zip_bytes,
        )
        .unwrap();
        assert!(res.tool.installed);
        assert_eq!(res.tool.installed_version.as_deref(), Some("v3.0.1"));

        let bin = install.path().join("Stalker2/Binaries/Win64");
        assert!(bin.join("dwmapi.dll").is_file());
        assert!(bin.join("ue4ss/UE4SS.dll").is_file());
        assert!(ue4ss_present(install.path(), Some("Stalker2")));

        // User edits settings.ini and adds a custom mod.
        fs::write(bin.join("ue4ss/UE4SS-settings.ini"), b"user-custom-ini").unwrap();
        let user_mod = bin.join("ue4ss/Mods/MyCustomMod/scripts/main.lua");
        fs::create_dir_all(user_mod.parent().unwrap()).unwrap();
        fs::write(&user_mod, b"-- user mod").unwrap();

        // Switch to experimental channel; user settings + custom mod must survive.
        let exp_zip = make_zip(&[
            ("dwmapi.dll", b"proxy-exp"),
            ("ue4ss/UE4SS.dll", b"core-exp"),
            ("ue4ss/UE4SS-settings.ini", b"exp-default-ini"),
            ("ue4ss/Mods/mods.txt", b"BPModLoaderMod : 1\n"),
        ]);
        let res2 = install_from_archive_bytes(
            &paths,
            "",
            install.path(),
            Some("Stalker2"),
            CHANNEL_EXPERIMENTAL,
            "v3.0.1-400-gabcdef",
            "UE4SS_v3.0.1-400-gabcdef.zip",
            &exp_zip,
        )
        .unwrap();
        assert!(res2.tool.installed);
        assert_eq!(
            fs::read(bin.join("ue4ss/UE4SS-settings.ini")).unwrap(),
            b"user-custom-ini"
        );
        assert_eq!(fs::read(&user_mod).unwrap(), b"-- user mod");
        assert_eq!(fs::read(bin.join("ue4ss/UE4SS.dll")).unwrap(), b"core-exp");
        // Stale builtin from stable was cleaned up.
        assert!(!bin
            .join("ue4ss/Mods/BPModLoaderMod/scripts/main.lua")
            .exists());

        // Status reflects experimental installed, stable not installed.
        let statuses = tools_status(&paths, "", install.path(), Some("Stalker2"));
        assert_eq!(statuses.len(), 2);
        assert!(!statuses[0].installed);
        assert!(statuses[1].installed);

        // Uninstall removes core files but preserves user mod and settings.
        let un = uninstall_tool(
            &paths,
            "",
            install.path(),
            Some("Stalker2"),
            TOOL_UE4SS_EXPERIMENTAL,
        )
        .unwrap();
        assert!(!un.tool.installed);
        assert!(!bin.join("dwmapi.dll").exists());
        assert!(!bin.join("ue4ss/UE4SS.dll").exists());
        assert!(user_mod.is_file());
        assert!(bin.join("ue4ss/UE4SS-settings.ini").is_file());
    }

    #[test]
    fn install_supports_wingdk_platform() {
        let tmp = TempDir::new().unwrap();
        let paths = test_paths(tmp.path());
        let install = make_ue_install("Pal", "WinGDK");

        let zip_bytes = make_zip(&[
            ("dwmapi.dll", b"proxy"),
            ("ue4ss/UE4SS.dll", b"core"),
        ]);
        install_from_archive_bytes(
            &paths,
            "",
            install.path(),
            Some("Pal"),
            CHANNEL_STABLE,
            "v3.0.1",
            "UE4SS_v3.0.1.zip",
            &zip_bytes,
        )
        .unwrap();

        assert!(install.path().join("Pal/Binaries/WinGDK/dwmapi.dll").is_file());
        assert!(install
            .path()
            .join("Pal/Binaries/WinGDK/ue4ss/UE4SS.dll")
            .is_file());
    }

    #[test]
    fn recommendations_trigger_for_script_and_logic_mods_only() {
        let install = make_ue_install("Pal", "Win64");

        // Plain pak mod: no UE4SS recommendation.
        let pak_mod = TempDir::new().unwrap();
        fs::write(pak_mod.path().join("CoolMesh_P.pak"), b"pak").unwrap();
        assert!(recommended_tools(install.path(), Some("Pal"), &[pak_mod.path()]).is_empty());

        // LogicMods folder: recommends UE4SS.
        let logic_mod = TempDir::new().unwrap();
        fs::create_dir_all(logic_mod.path().join("LogicMods")).unwrap();
        fs::write(logic_mod.path().join("LogicMods/Bp.pak"), b"bp").unwrap();
        let recs = recommended_tools(install.path(), Some("Pal"), &[logic_mod.path()]);
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].tool_id, TOOL_UE4SS);

        // Lua script mod: recommends UE4SS.
        let lua_mod = TempDir::new().unwrap();
        fs::create_dir_all(lua_mod.path().join("ue4ss/Mods/Foo/scripts")).unwrap();
        fs::write(
            lua_mod.path().join("ue4ss/Mods/Foo/scripts/main.lua"),
            b"print('hi')",
        )
        .unwrap();
        let recs2 = recommended_tools(install.path(), Some("Pal"), &[lua_mod.path()]);
        assert_eq!(recs2.len(), 1);

        // Once UE4SS is present on disk, no recommendation.
        let bin = install.path().join("Pal/Binaries/Win64/ue4ss");
        fs::create_dir_all(&bin).unwrap();
        fs::write(bin.join("UE4SS.dll"), b"dll").unwrap();
        assert!(recommended_tools(install.path(), Some("Pal"), &[lua_mod.path()]).is_empty());
    }
}
