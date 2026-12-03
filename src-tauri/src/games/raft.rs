//! Raft game plugin (`<install_path>/mods/` for Raft Mod Loader `.rmod` / `.cs` mods).

use std::future::Future;
use std::path::{Component, Path, PathBuf};
use std::pin::Pin;

use anyhow::Result;

use super::{
    normalize_relative, GamePlugin, GamePluginInfo, PluginToolActionResult,
    PluginToolRecommendation, PluginToolStatus,
};
use crate::config::Paths;

pub struct RaftPlugin;

impl GamePlugin for RaftPlugin {
    fn info(&self) -> GamePluginInfo {
        GamePluginInfo {
            id: "raft",
            display_name: "Raft",
            nexus_domain: "raft",
            match_names: &["raft"],
        }
    }

    fn prefers_mod_folder(&self) -> bool {
        false
    }

    fn preserve_staging_root_names(&self) -> &[&str] {
        &["mods"]
    }

    fn resolve_deploy_root(&self, install_path: &Path, relative: &Path) -> Result<PathBuf> {
        let normalized = normalize_relative(relative);
        let mut comps = normalized.components();
        let first = comps
            .next()
            .and_then(|c| match c {
                Component::Normal(s) => Some(s.to_string_lossy().to_lowercase()),
                _ => None,
            })
            .unwrap_or_default();
        if first == "mods" {
            let rest: PathBuf = comps.collect();
            return Ok(install_path.join("mods").join(rest));
        }
        Ok(install_path.join("mods").join(&normalized))
    }

    fn prunable_dirs(&self, install_path: &Path) -> Vec<PathBuf> {
        vec![install_path.join("mods")]
    }

    fn preflight_warnings(&self, install_path: &Path) -> Vec<String> {
        if super::rml_tools::rml_present(install_path) {
            Vec::new()
        } else {
            vec![
                "Raft Mod Loader (RML) was not detected in the Raft folder. Install RML from Tools or raftmodding.com and launch Raft through RMLLauncher.exe so .rmod mods load."
                    .to_string(),
            ]
        }
    }

    fn deploys_to_install_root(&self, content_root: &Path) -> bool {
        super::rml_tools::looks_like_rml(content_root)
    }

    fn load_log_sources(&self, install_path: &Path) -> Vec<super::LogSource> {
        super::log_sources::proton_player_logs(install_path)
    }

    fn has_plugin_tools(&self) -> bool {
        true
    }

    fn plugin_tools_status(
        &self,
        paths: &Paths,
        game_id: &str,
        install_path: &Path,
    ) -> Vec<PluginToolStatus> {
        super::rml_tools::tools_status(paths, game_id, install_path)
    }

    fn check_plugin_tool_updates<'a>(
        &'a self,
        paths: &'a Paths,
        game_id: &'a str,
        install_path: &'a Path,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<PluginToolStatus>>> + Send + 'a>> {
        Box::pin(async move { super::rml_tools::check_tool_updates(paths, game_id, install_path).await })
    }

    fn install_plugin_tool<'a>(
        &'a self,
        paths: &'a Paths,
        game_id: &'a str,
        install_path: &'a Path,
        tool_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<PluginToolActionResult>> + Send + 'a>> {
        let id = tool_id.to_string();
        Box::pin(async move { super::rml_tools::install_tool(paths, game_id, install_path, &id).await })
    }

    fn uninstall_plugin_tool<'a>(
        &'a self,
        paths: &'a Paths,
        game_id: &'a str,
        install_path: &'a Path,
        tool_id: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<PluginToolActionResult>> + Send + 'a>> {
        let id = tool_id.to_string();
        Box::pin(async move { super::rml_tools::uninstall_tool(paths, game_id, install_path, &id) })
    }

    fn recommended_plugin_tools(
        &self,
        _paths: &Paths,
        install_path: &Path,
        content_roots: &[&Path],
    ) -> Vec<PluginToolRecommendation> {
        super::rml_tools::recommended_tools(install_path, content_roots)
    }

    fn detect_staged_plugin_tool(&self, content_root: &Path) -> Option<&'static str> {
        super::rml_tools::detect_staged_tool(content_root)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deploys_rmod_and_cs_into_mods_dir() {
        assert_eq!(
            RaftPlugin
                .resolve_deploy_root(Path::new("/raft"), Path::new("ItemSpawner 6.2.4.rmod"))
                .unwrap(),
            PathBuf::from("/raft/mods/ItemSpawner 6.2.4.rmod")
        );
        assert_eq!(
            RaftPlugin
                .resolve_deploy_root(Path::new("/raft"), Path::new("mods/BetterBows.cs"))
                .unwrap(),
            PathBuf::from("/raft/mods/BetterBows.cs")
        );
        assert_eq!(
            RaftPlugin
                .resolve_deploy_root(Path::new("/raft"), Path::new("Mods/MyMod.rmod"))
                .unwrap(),
            PathBuf::from("/raft/mods/MyMod.rmod")
        );
    }

    #[test]
    fn exposes_rml_plugin_tool_and_preflight_warning() {
        assert!(RaftPlugin.has_plugin_tools());
        let data = tempfile::tempdir().unwrap();
        let paths = Paths::from_dirs(
            data.path().join("config"),
            data.path().join("data"),
            data.path().join("cache"),
        )
        .unwrap();
        let install = tempfile::tempdir().unwrap();

        let status = RaftPlugin.plugin_tools_status(&paths, "", install.path());
        assert_eq!(status.len(), 1);
        assert_eq!(status[0].id, "rml");
        assert!(!status[0].installed);
        assert!(!RaftPlugin.preflight_warnings(install.path()).is_empty());

        std::fs::write(install.path().join("RMLLauncher.exe"), b"MZ").unwrap();
        let status = RaftPlugin.plugin_tools_status(&paths, "", install.path());
        assert!(status[0].installed);
        assert!(RaftPlugin.preflight_warnings(install.path()).is_empty());
        assert!(RaftPlugin.deploys_to_install_root(install.path()));
    }
}
