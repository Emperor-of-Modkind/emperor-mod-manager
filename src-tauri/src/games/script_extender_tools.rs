//! Optional Creation Engine Script Extenders (SKSE64, F4SE, xNVSE, xOBSE, SFSE, etc.)
//! managed via the Plugin Tool system.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use super::{
    PluginToolActionResult, PluginToolInstallContext, PluginToolInstallOutcome,
    PluginToolRecommendation, PluginToolStatus, ToolAssistRequest,
};
use crate::config::Paths;
use crate::github_release::{self, GhAsset};
use crate::nexus::NexusClient;
use crate::tools::install as tool_install;

const STATE_FILE: &str = ".emperor-script-extender.json";

#[derive(Debug, Clone, Copy)]
pub enum ExtenderSource {
    Github {
        repo: &'static str,
        homepage: &'static str,
    },
    Nexus {
        domain: &'static str,
        mod_id: u64,
        homepage: &'static str,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct ScriptExtenderSpec {
    pub tool_id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub nexus_domain: &'static str,
    pub markers: &'static [&'static str],
    pub data_subdir: &'static str,
    pub source: ExtenderSource,
}

pub fn spec_for_plugin(plugin_id: &str) -> Option<ScriptExtenderSpec> {
    match plugin_id {
        "skyrimspecialedition" => Some(ScriptExtenderSpec {
            tool_id: "skse64",
            name: "Skyrim Script Extender (SKSE64)",
            description: "Required by SKSE64 DLL plugins and script-heavy Skyrim SE/AE mods.",
            nexus_domain: "skyrimspecialedition",
            markers: &["skse64_loader.exe", "skse64_loader", "skse64.dll"],
            data_subdir: "SKSE",
            source: ExtenderSource::Nexus {
                domain: "skyrimspecialedition",
                mod_id: 30379,
                homepage: "https://www.nexusmods.com/skyrimspecialedition/mods/30379",
            },
        }),
        "skyrim" => Some(ScriptExtenderSpec {
            tool_id: "skse",
            name: "Skyrim Script Extender (SKSE)",
            description: "Required by SKSE DLL plugins for Skyrim (Classic).",
            nexus_domain: "skyrim",
            markers: &["skse_loader.exe", "skse_loader", "skse_1_9_32.dll"],
            data_subdir: "SKSE",
            source: ExtenderSource::Nexus {
                domain: "skyrim",
                mod_id: 100216,
                homepage: "https://skse.silverlock.org/",
            },
        }),
        "fallout4" => Some(ScriptExtenderSpec {
            tool_id: "f4se",
            name: "Fallout 4 Script Extender (F4SE)",
            description: "Required by F4SE DLL plugins and script mods for Fallout 4.",
            nexus_domain: "fallout4",
            markers: &["f4se_loader.exe", "f4se_loader", "f4se.dll"],
            data_subdir: "F4SE",
            source: ExtenderSource::Nexus {
                domain: "fallout4",
                mod_id: 42147,
                homepage: "https://www.nexusmods.com/fallout4/mods/42147",
            },
        }),
        "newvegas" => Some(ScriptExtenderSpec {
            tool_id: "nvse",
            name: "New Vegas Script Extender (xNVSE)",
            description: "Community-maintained script extender for Fallout: New Vegas.",
            nexus_domain: "newvegas",
            markers: &["nvse_loader.exe", "nvse_loader", "nvse_1_4.dll"],
            data_subdir: "NVSE",
            source: ExtenderSource::Github {
                repo: "xNVSE/NVSE",
                homepage: "https://github.com/xNVSE/NVSE",
            },
        }),
        "fallout3" => Some(ScriptExtenderSpec {
            tool_id: "fose",
            name: "Fallout Script Extender (FOSE)",
            description: "Script extender for Fallout 3.",
            nexus_domain: "fallout3",
            markers: &["fose_loader.exe", "fose_loader", "fose_1_7.dll"],
            data_subdir: "FOSE",
            source: ExtenderSource::Nexus {
                domain: "fallout3",
                mod_id: 8606,
                homepage: "https://www.nexusmods.com/fallout3/mods/8606",
            },
        }),
        "oblivion" => Some(ScriptExtenderSpec {
            tool_id: "obse",
            name: "Oblivion Script Extender (xOBSE)",
            description: "Community-maintained script extender for The Elder Scrolls IV: Oblivion.",
            nexus_domain: "oblivion",
            markers: &["obse_loader.exe", "obse_loader", "obse_1_2_416.dll"],
            data_subdir: "OBSE",
            source: ExtenderSource::Github {
                repo: "llde/xOBSE",
                homepage: "https://github.com/llde/xOBSE",
            },
        }),
        "starfield" => Some(ScriptExtenderSpec {
            tool_id: "sfse",
            name: "Starfield Script Extender (SFSE)",
            description: "Required by SFSE DLL plugins for Starfield.",
            nexus_domain: "starfield",
            markers: &["sfse_loader.exe", "sfse_loader", "sfse.dll"],
            data_subdir: "SFSE",
            source: ExtenderSource::Nexus {
                domain: "starfield",
                mod_id: 106,
                homepage: "https://www.nexusmods.com/starfield/mods/106",
            },
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ScriptExtenderState {
    #[serde(default)]
    tool_id: Option<String>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    installed_files: Vec<String>,
}

fn load_state(install_path: &Path) -> ScriptExtenderState {
    let path = install_path.join(STATE_FILE);
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(install_path: &Path, state: &ScriptExtenderState) -> Result<()> {
    let path = install_path.join(STATE_FILE);
    fs::write(&path, serde_json::to_string_pretty(state)?)
        .with_context(|| format!("write {}", path.display()))
}

fn remove_state(install_path: &Path) {
    let _ = fs::remove_file(install_path.join(STATE_FILE));
}

pub fn extender_present_for_spec(install_path: &Path, spec: ScriptExtenderSpec) -> bool {
    spec.markers
        .iter()
        .any(|m| install_path.join(m).is_file())
}

pub fn detect_staged_tool(plugin_id: &str, content_root: &Path) -> Option<&'static str> {
    let spec = spec_for_plugin(plugin_id)?;
    if extender_present_for_spec(content_root, spec) {
        return Some(spec.tool_id);
    }
    // Some archives keep the loader DLLs inside a single versioned directory before peel.
    if let Ok(entries) = fs::read_dir(content_root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name.ends_with(".dll") && name.starts_with(spec.tool_id) {
                return Some(spec.tool_id);
            }
        }
    }
    None
}

fn build_status(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    spec: ScriptExtenderSpec,
    latest_version: Option<&str>,
) -> PluginToolStatus {
    let on_disk = extender_present_for_spec(install_path, spec);
    let staged = crate::mods::find_staged_file_backed_plugin_tool(paths, game_id, spec.tool_id);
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
    let (homepage, mut notes) = match spec.source {
        ExtenderSource::Github { homepage, .. } => (homepage, Vec::new()),
        ExtenderSource::Nexus { homepage, .. } => (
            homepage,
            vec![
                "Downloaded from Nexus Mods (Premium direct download, or Download Assist for free accounts)."
                    .into(),
            ],
        ),
    };
    let status_detail = if on_disk {
        Some(format!("{} detected in the game folder.", spec.name))
    } else if staged.is_some() {
        Some("Staged in Emperor (deploy mods to apply to the game folder).".into())
    } else {
        None
    };
    if on_disk && state.installed_files.is_empty() && staged.is_none() {
        notes.push("Detected an existing install. Uninstalling will preserve Data/ plugins.".into());
    }
    PluginToolStatus {
        id: spec.tool_id.into(),
        name: spec.name.into(),
        description: spec.description.into(),
        homepage_url: Some(homepage.into()),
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
    plugin_id: &str,
    install_path: &Path,
) -> Vec<PluginToolStatus> {
    let Some(spec) = spec_for_plugin(plugin_id) else {
        return Vec::new();
    };
    vec![build_status(paths, game_id, install_path, spec, None)]
}

pub async fn check_tool_updates(
    paths: &Paths,
    game_id: &str,
    plugin_id: &str,
    install_path: &Path,
) -> Result<Vec<PluginToolStatus>> {
    let Some(spec) = spec_for_plugin(plugin_id) else {
        return Ok(Vec::new());
    };
    let latest = match spec.source {
        ExtenderSource::Github { repo, .. } => github_release::fetch_latest_release(repo)
            .await?
            .map(|r| r.tag_name),
        ExtenderSource::Nexus { .. } => None,
    };
    Ok(vec![build_status(
        paths,
        game_id,
        install_path,
        spec,
        latest.as_deref(),
    )])
}

pub fn pick_github_archive_asset<'a>(assets: &'a [GhAsset]) -> Option<&'a GhAsset> {
    assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            (lower.ends_with(".7z") || lower.ends_with(".zip"))
                && !lower.contains("pdb")
                && !lower.contains("src")
                && !lower.contains("source")
        })
        .or_else(|| {
            assets.iter().find(|a| {
                let lower = a.name.to_ascii_lowercase();
                lower.ends_with(".7z") || lower.ends_with(".zip")
            })
        })
}

pub async fn install_tool_ctx(
    ctx: &PluginToolInstallContext<'_>,
    plugin_id: &str,
    tool_id: &str,
) -> Result<PluginToolInstallOutcome> {
    let spec = spec_for_plugin(plugin_id)
        .filter(|s| s.tool_id == tool_id)
        .ok_or_else(|| anyhow!("unknown script extender tool: {tool_id}"))?;

    match spec.source {
        ExtenderSource::Github { repo, .. } => {
            let release = github_release::fetch_latest_release(repo)
                .await?
                .ok_or_else(|| anyhow!("{} has no GitHub releases", spec.name))?;
            let asset = pick_github_archive_asset(&release.assets).ok_or_else(|| {
                anyhow!("release {} has no downloadable archive asset", release.tag_name)
            })?;
            let bytes = github_release::download_bytes(&asset.browser_download_url).await?;
            let tmp_dir = ctx
                .paths
                .cache_dir
                .join("script-extender-dl")
                .join(uuid::Uuid::new_v4().to_string());
            fs::create_dir_all(&tmp_dir)?;
            let archive_path = tmp_dir.join(&asset.name);
            fs::write(&archive_path, &bytes)?;
            let res = install_from_archive_inner(
                ctx.paths,
                ctx.game_id,
                ctx.install_path,
                spec,
                &archive_path,
                Some(release.tag_name),
            );
            let _ = fs::remove_dir_all(&tmp_dir);
            Ok(PluginToolInstallOutcome::Done(res?))
        }
        ExtenderSource::Nexus {
            domain,
            mod_id,
            homepage,
        } => match (ctx.nexus, ctx.premium) {
            (Some(client), true) => {
                let res = download_and_install_nexus(
                    client,
                    ctx.paths,
                    ctx.game_id,
                    ctx.install_path,
                    spec,
                    domain,
                    mod_id,
                )
                .await?;
                Ok(PluginToolInstallOutcome::Done(res))
            }
            (Some(client), false) => {
                let files = client.list_mod_files(domain, mod_id).await?;
                let file = files
                    .iter()
                    .find(|f| f.is_primary)
                    .or_else(|| files.first())
                    .ok_or_else(|| anyhow!("{} has no Nexus files", spec.name))?;
                Ok(PluginToolInstallOutcome::NeedsAssist {
                    request: ToolAssistRequest {
                        domain: domain.to_string(),
                        mod_id,
                        file_id: file.file_id,
                        plugin_id: plugin_id.to_string(),
                        tool_id: spec.tool_id.to_string(),
                        install_path: ctx.install_path.to_path_buf(),
                        label: spec.name.to_string(),
                    },
                })
            }
            (None, _) => Err(anyhow!(
                "No Nexus API key configured. Sign in to Nexus in Settings or download {} manually from {homepage}.",
                spec.name
            )),
        },
    }
}

async fn download_and_install_nexus(
    client: &NexusClient,
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    spec: ScriptExtenderSpec,
    domain: &str,
    mod_id: u64,
) -> Result<PluginToolActionResult> {
    let files = client.list_mod_files(domain, mod_id).await?;
    let file = files
        .iter()
        .find(|f| f.is_primary)
        .or_else(|| files.first())
        .ok_or_else(|| anyhow!("{} has no Nexus files", spec.name))?;
    let archive_name = file
        .file_name
        .clone()
        .unwrap_or_else(|| format!("{}.7z", spec.tool_id));
    let dl_dir = paths
        .cache_dir
        .join("script-extender-nexus")
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&dl_dir)?;
    let archive_path = dl_dir.join(&archive_name);
    let dl_res = client
        .download_file(
            domain,
            mod_id,
            file.file_id,
            &archive_path,
            true,
            None,
            None,
            0,
            None,
            None,
        )
        .await;
    if let Err(e) = dl_res {
        let _ = fs::remove_dir_all(&dl_dir);
        return Err(e);
    }
    let res = install_from_archive_inner(
        paths,
        game_id,
        install_path,
        spec,
        &archive_path,
        file.version.clone(),
    );
    let _ = fs::remove_dir_all(&dl_dir);
    res
}

pub fn install_tool_from_archive(
    paths: &Paths,
    plugin_id: &str,
    install_path: &Path,
    tool_id: &str,
    archive: &Path,
) -> Result<PluginToolActionResult> {
    let spec = spec_for_plugin(plugin_id)
        .filter(|s| s.tool_id == tool_id)
        .ok_or_else(|| anyhow!("unknown script extender archive tool: {tool_id}"))?;
    install_from_archive_inner(paths, "", install_path, spec, archive, None)
}

fn install_from_archive_inner(
    paths: &Paths,
    game_id: &str,
    install_path: &Path,
    spec: ScriptExtenderSpec,
    archive: &Path,
    version: Option<String>,
) -> Result<PluginToolActionResult> {
    let tmp_dir = paths
        .cache_dir
        .join("script-extender-extract")
        .join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&tmp_dir)?;
    let extract_res = if archive
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
    {
        fs::read(archive)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| {
                let name = archive
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("extender.zip");
                tool_install::extract_archive(&bytes, name, &tmp_dir)
            })
    } else {
        crate::mods::extract_archive(archive, &tmp_dir)
    };
    if let Err(e) = extract_res {
        let _ = fs::remove_dir_all(&tmp_dir);
        return Err(e);
    }

    let source_root = peel_extender_wrapper(&tmp_dir, spec);
    let copied = copy_tree_tracked(&source_root, install_path)?;
    let _ = fs::remove_dir_all(&tmp_dir);

    let ver = version.or_else(|| Some("installed".into()));
    save_state(
        install_path,
        &ScriptExtenderState {
            tool_id: Some(spec.tool_id.into()),
            version: ver.clone(),
            installed_files: copied,
        },
    )?;
    let _ = crate::mods::sync_installed_plugin_tool_tracker(
        paths,
        game_id,
        spec.tool_id,
        spec.name,
        spec.nexus_domain,
        ver.clone(),
        true,
    );
    let tool = build_status(paths, game_id, install_path, spec, ver.as_deref());
    Ok(PluginToolActionResult {
        tool,
        message: format!("Installed {}.", spec.name),
        warnings: Vec::new(),
    })
}

pub fn tool_assist_ready(plugin_id: &str, install_path: &Path, tool_id: &str) -> bool {
    spec_for_plugin(plugin_id)
        .filter(|s| s.tool_id == tool_id)
        .is_some_and(|spec| extender_present_for_spec(install_path, spec))
}

pub fn uninstall_tool(
    paths: &Paths,
    game_id: &str,
    plugin_id: &str,
    install_path: &Path,
    tool_id: &str,
) -> Result<PluginToolActionResult> {
    let spec = spec_for_plugin(plugin_id)
        .filter(|s| s.tool_id == tool_id)
        .ok_or_else(|| anyhow!("unknown script extender tool: {tool_id}"))?;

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
        for marker in spec.markers {
            let p = install_path.join(marker);
            if p.is_file() {
                let _ = fs::remove_file(&p);
            }
        }
    }
    remove_state(install_path);
    let _ = crate::mods::remove_plugin_tool_mod(paths, game_id, spec.tool_id);

    let tool = build_status(paths, game_id, install_path, spec, None);
    Ok(PluginToolActionResult {
        tool,
        message: format!("Uninstalled {} (preserved Data/ plugins).", spec.name),
        warnings: Vec::new(),
    })
}

pub fn recommended_tools(
    plugin_id: &str,
    install_path: &Path,
    content_roots: &[&Path],
) -> Vec<PluginToolRecommendation> {
    let Some(spec) = spec_for_plugin(plugin_id) else {
        return Vec::new();
    };
    if extender_present_for_spec(install_path, spec) {
        return Vec::new();
    }
    let mut needs = false;
    for root in content_roots {
        if detect_staged_tool(plugin_id, root).is_some() {
            return Vec::new();
        }
        if root.join(spec.data_subdir).is_dir()
            || root.join("Data").join(spec.data_subdir).is_dir()
            || root.join("data").join(spec.data_subdir).is_dir()
        {
            needs = true;
        }
    }
    if !needs {
        return Vec::new();
    }
    vec![PluginToolRecommendation {
        tool_id: spec.tool_id.into(),
        tool_name: spec.name.into(),
        reason: format!(
            "Enabled {}/ plugins require {} to load.",
            spec.data_subdir, spec.name
        ),
    }]
}

fn is_user_preserved_path(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    lower.starts_with("data/skse/plugins/")
        || lower.starts_with("data/f4se/plugins/")
        || lower.starts_with("data/nvse/plugins/")
        || lower.starts_with("data/fose/plugins/")
        || lower.starts_with("data/obse/plugins/")
        || lower.starts_with("data/sfse/plugins/")
}

fn peel_extender_wrapper(root: &Path, spec: ScriptExtenderSpec) -> PathBuf {
    let mut cur = root.to_path_buf();
    for _ in 0..3 {
        if extender_present_for_spec(&cur, spec) {
            return cur;
        }
        let Ok(entries) = fs::read_dir(&cur) else {
            break;
        };
        let dirs: Vec<PathBuf> = entries
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        if dirs.len() == 1 {
            cur = dirs[0].clone();
        } else {
            break;
        }
    }
    cur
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
    fn specs_exist_for_creation_engine_titles() {
        assert_eq!(spec_for_plugin("skyrimspecialedition").unwrap().tool_id, "skse64");
        assert_eq!(spec_for_plugin("fallout4").unwrap().tool_id, "f4se");
        assert_eq!(spec_for_plugin("newvegas").unwrap().tool_id, "nvse");
        assert_eq!(spec_for_plugin("starfield").unwrap().tool_id, "sfse");
    }

    #[test]
    fn detects_staged_skse64() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(tmp.path().join("skse64_loader.exe"), b"exe").unwrap();
        assert_eq!(
            detect_staged_tool("skyrimspecialedition", tmp.path()),
            Some("skse64")
        );
    }
}
