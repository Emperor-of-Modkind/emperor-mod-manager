#![cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
//! Path helpers and persistent app configuration.

pub mod secret_store;

use std::{collections::HashMap, fs, path::PathBuf};

use anyhow::{Context, Result};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "emperor-mod-manager";
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const KEYRING_SERVICE: &str = "emperor-mod-manager";
pub const KEYRING_USER: &str = "nexus-api-key";
pub const STEAM_API_KEYRING_USER: &str = "steam-api-key";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    Light,
    Dark,
    System,
}

impl Default for ThemePreference {
    fn default() -> Self {
        Self::System
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ThemeStyle {
    Brand,
    App,
    System,
}

impl Default for ThemeStyle {
    fn default() -> Self {
        Self::App
    }
}

/// Which Linux toolkit palette System style should read.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LinuxSystemBackend {
    Gtk,
    Qt,
}

impl Default for LinuxSystemBackend {
    fn default() -> Self {
        default_linux_system_backend()
    }
}

/// True when the session looks like KDE/Plasma.
pub fn is_kde_desktop() -> bool {
    if std::env::var_os("KDE_SESSION_VERSION").is_some() {
        return true;
    }
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    desktop
        .to_ascii_lowercase()
        .split(':')
        .any(|part| part == "kde")
}

fn default_linux_system_backend() -> LinuxSystemBackend {
    if is_kde_desktop() {
        LinuxSystemBackend::Qt
    } else {
        LinuxSystemBackend::Gtk
    }
}

pub const DEFAULT_ACCENT_COLOR: &str = "#0078d4";

/// Normalize a `#rrggbb` accent, or return the default when the value is invalid.
pub fn normalize_accent_color(raw: &str) -> String {
    let s = raw.trim();
    let hex = s.strip_prefix('#').unwrap_or(s);
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        format!("#{}", hex.to_ascii_lowercase())
    } else {
        DEFAULT_ACCENT_COLOR.to_string()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum InstallClickBehavior {
    Stay,
    Downloads,
}

impl Default for InstallClickBehavior {
    fn default() -> Self {
        Self::Downloads
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub managed_games: Vec<ManagedGame>,
    pub adult_content: bool,
    /// When true, staged mods that do not match the game version are called out.
    #[serde(default = "default_true")]
    pub game_version_warnings: bool,
    pub last_active_game_id: Option<String>,
    /// When true, the free-download WebView auto-clicks Mod Manager / Slow Download once ready.
    pub autoclick_free_download: bool,
    pub theme: ThemePreference,
    /// Brand (warm palette), App (monochrome + accent), or System (OS colors).
    #[serde(default)]
    pub theme_style: ThemeStyle,
    /// Accent used when `theme_style` is App (`#rrggbb`).
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    /// Linux System style toolkit: Gtk or Qt. Ignored on other platforms.
    #[serde(default = "default_linux_system_backend")]
    pub linux_system_backend: LinuxSystemBackend,
    /// Whether Install switches to the Downloads tab or keeps the current tab.
    pub install_click_behavior: InstallClickBehavior,
    /// How many finished downloads to keep in the Recent list.
    #[serde(default = "default_recent_downloads_limit")]
    pub recent_downloads_limit: u32,
    /// Auto-dismiss timeouts (seconds) for status banners; `0` means never.
    #[serde(default)]
    pub banner_timeouts: BannerTimeouts,
    /// Which banner kinds are persisted across app restarts.
    #[serde(default)]
    pub banner_persistence: BannerPersistence,
    /// When true, retrying, resetting, or removing a failed download dismisses its error banner.
    #[serde(default = "default_true")]
    pub dismiss_banner_on_retry: bool,
    /// Last used minimum card width (px) for the Browse grid.
    #[serde(default = "default_browse_grid_size")]
    pub browse_grid_size: u32,
    /// Set after the first import of managed games from legacy nexus-manager config.
    #[serde(default)]
    pub legacy_games_merged: bool,
    /// Vulkan tool integration (lsfg-vk, AutoHDR-VK).
    #[serde(default)]
    pub tools: ToolsConfig,
    /// `None` until the first settings read decides it. Existing installs with an
    /// API key become complete; a saved `false` stays incomplete after a key is added.
    #[serde(default)]
    pub initial_setup_complete: Option<bool>,
    /// Nexus website session captured by the sign-in window (Stay signed in).
    #[serde(default)]
    pub nexus_website_signed_in: bool,
    /// mod.io website session captured by the sign-in window.
    #[serde(default)]
    pub modio_website_signed_in: bool,
    /// When true, automatically sort staged mods by requirements before deploying.
    #[serde(default)]
    pub auto_sort_before_deploy: bool,
    /// When true, paired mobile devices may also connect outside the local network via iroh relay.
    #[serde(default = "default_true")]
    pub remote_allow_relay: bool,
    /// Optional SteamID64 override for Steam library sync (when None, auto-detected from loginusers.vdf).
    #[serde(default)]
    pub steam_id_override: Option<String>,
    /// Whether to fetch owned Steam games remotely via Steam Web API or public profile XML.
    #[serde(default)]
    pub steam_library_sync_enabled: bool,
    /// Optional custom path to the `steamcmd` executable for Steam Workshop downloads.
    #[serde(default)]
    pub steamcmd_path: Option<String>,
    /// Saved Steam account name for authenticated SteamCMD Workshop downloads (`None` = anonymous).
    /// Password is never stored; SteamCMD uses its own cached session token inside Emperor's isolated dir.
    #[serde(default)]
    pub steamcmd_username: Option<String>,
    /// Global add-on launch options combined with detected required commands for games using Emperor launch commands.
    #[serde(default)]
    pub global_launch_options: GlobalLaunchOptions,
    /// Desktop background execution, system tray, and login autostart preferences.
    #[serde(default)]
    pub background: BackgroundSettings,
    /// Per-game Emperor favorite/hidden overrides for uninstalled Launcher Library titles (keyed by LibraryGame.id).
    #[serde(default)]
    pub library_game_overrides: HashMap<String, LibraryGameOverride>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct LibraryGameOverride {
    pub favorite: Option<bool>,
    pub hidden: Option<bool>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct BackgroundSettings {
    /// Master switch: keep a system tray icon active so Emperor can run in the background.
    pub run_in_background: bool,
    /// Hide the main window to the tray instead of quitting when closed.
    pub close_to_tray: bool,
    /// Hide the main window to the tray instead of the taskbar when minimized.
    pub minimize_to_tray: bool,
    /// Launch Emperor automatically when signing in to the OS.
    pub start_on_login: bool,
    /// Start hidden in the system tray (requires `run_in_background`).
    pub start_minimized: bool,
}

impl Default for BackgroundSettings {
    fn default() -> Self {
        Self {
            run_in_background: false,
            close_to_tray: true,
            minimize_to_tray: false,
            start_on_login: false,
            start_minimized: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolsConfig {
    pub lsfg_vk_repo: String,
    pub autohdr_vk_repo: String,
}

impl Default for ToolsConfig {
    fn default() -> Self {
        Self {
            lsfg_vk_repo: "LewisTansley/lsfg-vk".to_string(),
            autohdr_vk_repo: "LewisTansley/AutoHDR-VK".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GameToolOverrides {
    #[serde(default)]
    pub lsfg_vk: ToolGameState,
    #[serde(default)]
    pub autohdr_vk: ToolGameState,
    /// Windows/Linux executables used for profile matching (e.g. Game.exe).
    #[serde(default)]
    pub executables: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ToolGameState {
    #[serde(default)]
    pub enabled: bool,
    /// When true, inherit global tool settings instead of per-game overrides.
    #[serde(default = "default_use_global")]
    pub use_global_settings: bool,
}

fn default_use_global() -> bool {
    true
}

fn default_true() -> bool {
    true
}

fn default_accent_color() -> String {
    DEFAULT_ACCENT_COLOR.to_string()
}

pub const MIN_RECENT_DOWNLOADS_LIMIT: u32 = 1;
pub const MAX_RECENT_DOWNLOADS_LIMIT: u32 = 500;

fn default_recent_downloads_limit() -> u32 {
    50
}

pub fn clamp_recent_downloads_limit(limit: u32) -> u32 {
    limit.clamp(MIN_RECENT_DOWNLOADS_LIMIT, MAX_RECENT_DOWNLOADS_LIMIT)
}

pub const MIN_BROWSE_GRID_SIZE: u32 = 120;
pub const MAX_BROWSE_GRID_SIZE: u32 = 280;
pub const DEFAULT_BROWSE_GRID_SIZE: u32 = 160;

fn default_browse_grid_size() -> u32 {
    DEFAULT_BROWSE_GRID_SIZE
}

pub fn clamp_browse_grid_size(size: u32) -> u32 {
    size.clamp(MIN_BROWSE_GRID_SIZE, MAX_BROWSE_GRID_SIZE)
}

pub const MAX_BANNER_TIMEOUT_SECONDS: u32 = 86_400;

/// Which status banner kinds are persisted across app restarts.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum BannerPersistence {
    Off,
    #[default]
    Errors,
    ErrorsAndWarnings,
}

/// Per-color auto-dismiss timeouts in seconds (`0` means never auto-dismiss).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct BannerTimeouts {
    pub info: u32,
    pub warn: u32,
    pub error: u32,
}

impl Default for BannerTimeouts {
    fn default() -> Self {
        Self {
            info: 10,
            warn: 300,
            error: 0,
        }
    }
}

pub fn clamp_banner_timeout_seconds(seconds: u32) -> u32 {
    if seconds == 0 {
        0
    } else {
        seconds.min(MAX_BANNER_TIMEOUT_SECONDS)
    }
}

pub fn clamp_banner_timeouts(timeouts: BannerTimeouts) -> BannerTimeouts {
    BannerTimeouts {
        info: clamp_banner_timeout_seconds(timeouts.info),
        warn: clamp_banner_timeout_seconds(timeouts.warn),
        error: clamp_banner_timeout_seconds(timeouts.error),
    }
}

/// Resolves a missing first-run flag. `None` means the field was never saved:
/// existing installs with an API key are complete, and everyone else stays in setup.
/// A saved `false` is left false even when an API key exists later.
pub fn resolve_initial_setup(complete: Option<bool>, has_api_key: bool) -> bool {
    match complete {
        Some(value) => value,
        None => has_api_key,
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            managed_games: Vec::new(),
            adult_content: true,
            game_version_warnings: true,
            last_active_game_id: None,
            autoclick_free_download: true,
            theme: ThemePreference::System,
            theme_style: ThemeStyle::App,
            accent_color: default_accent_color(),
            linux_system_backend: default_linux_system_backend(),
            install_click_behavior: InstallClickBehavior::Downloads,
            recent_downloads_limit: default_recent_downloads_limit(),
            banner_timeouts: BannerTimeouts::default(),
            banner_persistence: BannerPersistence::default(),
            dismiss_banner_on_retry: true,
            browse_grid_size: default_browse_grid_size(),
            legacy_games_merged: false,
            tools: ToolsConfig::default(),
            initial_setup_complete: None,
            nexus_website_signed_in: false,
            modio_website_signed_in: false,
            auto_sort_before_deploy: false,
            remote_allow_relay: true,
            steam_id_override: None,
            steam_library_sync_enabled: false,
            steamcmd_path: None,
            steamcmd_username: None,
            global_launch_options: GlobalLaunchOptions::default(),
            background: BackgroundSettings::default(),
            library_game_overrides: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LaunchEnvVar {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
#[serde(default)]
pub struct GlobalLaunchOptions {
    pub enabled: bool,
    pub env_vars: Vec<LaunchEnvVar>,
    pub wrapper: Option<String>,
    pub launch_args: Option<String>,
    pub raw_command: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LaunchCommandSource {
    #[default]
    Emperor,
    Merged,
    Launcher,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagedGame {
    pub id: String,
    pub title: String,
    /// Nexus Mods domain; empty when Thunderstore-only.
    #[serde(default)]
    pub nexus_domain: String,
    pub install_path: String,
    pub launcher: String,
    pub plugin_id: String,
    #[serde(default)]
    pub cover_path: Option<String>,
    /// Remote poster used when `cover_path` is empty (Heroic or a mod catalog).
    #[serde(default)]
    pub cover_url: Option<String>,
    /// Optional Unreal project folder override (e.g. "Pal", "Phoenix").
    #[serde(default)]
    pub project_name: Option<String>,
    /// Thunderstore community identifier (e.g. "lethal-company").
    #[serde(default)]
    pub thunderstore_community: Option<String>,
    /// mod.io numeric game id when this title is catalogued there.
    #[serde(default)]
    pub modio_game_id: Option<u32>,
    /// Steam App ID for Steam Workshop browsing/downloading (auto-detected for Steam installs, editable for GOG/Epic).
    #[serde(default)]
    pub steam_workshop_app_id: Option<u32>,
    /// Whether RaftModding (`raftmodding.com`) is enabled as a catalog source.
    #[serde(default)]
    pub raftmodding_enabled: bool,
    /// Per-game Vulkan tool overrides (lsfg-vk, AutoHDR-VK).
    #[serde(default)]
    pub tool_overrides: Option<GameToolOverrides>,
    /// User-set game version. Empty means use the version read from the executable.
    #[serde(default)]
    pub game_version: Option<String>,
    /// Requirements hidden from the review until the user unignores them.
    #[serde(default)]
    pub ignored_requirements: Vec<IgnoredRequirement>,
    /// Optional relative or absolute executable override for launching non-Steam games.
    #[serde(default)]
    pub launch_executable: Option<String>,
    /// Whether Emperor applies its own launch commands (WINEDLLOVERRIDES, tool env) or defers to the launcher.
    #[serde(default)]
    pub launch_command_source: LaunchCommandSource,
    /// User-defined custom environment variables for launching modded.
    #[serde(default)]
    pub custom_env_vars: Vec<LaunchEnvVar>,
    /// Optional wrapper command (e.g. "gamemoderun").
    #[serde(default)]
    pub custom_wrapper: Option<String>,
    /// Optional extra launch arguments (e.g. "--launcher-skip").
    #[serde(default)]
    pub custom_launch_args: Option<String>,
    /// Optional freeform additional launch command combined on top of Emperor commands.
    #[serde(default)]
    pub custom_raw_command: Option<String>,
    /// Whether global add-on launch commands are included for this game.
    #[serde(default = "default_true")]
    pub use_global_launch_options: bool,
    /// Whether the user dismissed the inline Proton launch options notice for this game.
    #[serde(default)]
    pub wine_overrides_dismissed: bool,
    /// Plugin tool IDs whose inline recommendation notice the user dismissed for this game.
    #[serde(default)]
    pub dismissed_tool_recommendations: Vec<String>,
}

/// A requirement the user chose to hide for one managed game.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IgnoredRequirement {
    pub key: String,
    pub name: String,
}

#[derive(Clone)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl Paths {
    /// Initialize from explicit directories (used by Android/Tauri path resolver and tests).
    pub fn from_dirs(config_dir: PathBuf, data_dir: PathBuf, cache_dir: PathBuf) -> Result<Self> {
        let paths = Self {
            config_dir,
            data_dir,
            cache_dir,
        };
        fs::create_dir_all(&paths.config_dir)?;
        fs::create_dir_all(&paths.data_dir)?;
        fs::create_dir_all(&paths.cache_dir)?;
        fs::create_dir_all(paths.downloads_dir())?;
        fs::create_dir_all(paths.remote_covers_dir())?;
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            fs::create_dir_all(paths.assist_webview_dir())?;
            fs::create_dir_all(paths.modio_webview_dir())?;
        }
        Ok(paths)
    }

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    pub fn resolve() -> Result<Self> {
        let dirs = ProjectDirs::from("dev", "emperormodmanager", APP_NAME)
            .context("failed to resolve project directories")?;
        Self::from_dirs(
            dirs.config_dir().to_path_buf(),
            dirs.data_dir().to_path_buf(),
            dirs.cache_dir().to_path_buf(),
        )
    }

    /// Paired mobile devices allowed to connect to this desktop via `emperor-remote/1`.
    pub fn paired_devices_file(&self) -> PathBuf {
        self.config_dir.join("paired_devices.json")
    }

    /// Mobile-side persisted paired desktop peer info.
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub fn paired_host_file(&self) -> PathBuf {
        self.config_dir.join("paired_host.json")
    }

    /// Mobile-side persistent Ed25519 iroh secret key.
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub fn mobile_secret_key_file(&self) -> PathBuf {
        self.config_dir.join("mobile_iroh_key.enc")
    }

    /// Mobile-side offline snapshot cache.
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub fn remote_cache_file(&self) -> PathBuf {
        self.data_dir.join("remote_cache.json")
    }

    /// Mobile-side cached game cover thumbnails synced from desktop.
    pub fn remote_covers_dir(&self) -> PathBuf {
        self.cache_dir.join("remote-covers")
    }

    /// Mobile-side encrypted Nexus API key file (AES-256-GCM via secret_store).
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub fn mobile_nexus_key_file(&self) -> PathBuf {
        self.config_dir.join("mobile_nexus_api_key.enc")
    }

    /// Mobile-side encrypted mod.io API key file (AES-256-GCM via secret_store).
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub fn mobile_modio_key_file(&self) -> PathBuf {
        self.config_dir.join("mobile_modio_api_key.enc")
    }

    /// Mobile-side encrypted Steam Web API key file (AES-256-GCM via secret_store).
    #[cfg(any(target_os = "android", target_os = "ios", test))]
    pub fn mobile_steam_key_file(&self) -> PathBuf {
        self.config_dir.join("mobile_steam_api_key.enc")
    }

    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    pub fn downloads_dir(&self) -> PathBuf {
        self.cache_dir.join("downloads")
    }

    /// Finished downloads shown in the Recent list.
    pub fn recent_downloads_file(&self) -> PathBuf {
        self.data_dir.join("recent_downloads.json")
    }

    /// Persisted restart metadata for failed/cancelled recent downloads.
    pub fn recent_download_restart_meta_file(&self) -> PathBuf {
        self.data_dir.join("recent_download_restart_meta.json")
    }

    /// Status banners persisted across app restarts.
    pub fn persisted_banners_file(&self) -> PathBuf {
        self.data_dir.join("persisted_banners.json")
    }

    /// Persistent WebKit profile for Download Assist (Nexus website cookies).
    pub fn assist_webview_dir(&self) -> PathBuf {
        self.data_dir.join("assist-webview")
    }

    /// Persistent WebKit profile for mod.io website login cookies.
    pub fn modio_webview_dir(&self) -> PathBuf {
        self.data_dir.join("modio-webview")
    }

    pub fn game_data_dir(&self, game_id: &str) -> PathBuf {
        self.data_dir.join(game_id)
    }

    pub fn mods_dir(&self, game_id: &str) -> PathBuf {
        self.game_data_dir(game_id).join("mods")
    }

    pub fn loadorder_file(&self, game_id: &str) -> PathBuf {
        self.game_data_dir(game_id).join("loadorder.json")
    }

    pub fn plugins_order_file(&self, game_id: &str) -> PathBuf {
        self.game_data_dir(game_id).join("plugins_order.json")
    }

    pub fn loot_dir(&self) -> PathBuf {
        self.data_dir.join("loot")
    }

    pub fn collections_file(&self, game_id: &str) -> PathBuf {
        self.game_data_dir(game_id).join("collections.json")
    }

    pub fn deploy_manifest(&self, game_id: &str) -> PathBuf {
        self.game_data_dir(game_id).join("deployed.json")
    }

    pub fn last_launch_manifest(&self, game_id: &str) -> PathBuf {
        self.game_data_dir(game_id).join("last-launch-deployed.json")
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn steam_launch_backup_file(&self, game_id: &str) -> PathBuf {
        self.game_data_dir(game_id).join("steam-launch-backup.json")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn log_file(&self) -> PathBuf {
        self.logs_dir().join("emperor.log")
    }

    /// Local library of Emperor share codes (not per-game staging).
    pub fn saved_collections_file(&self) -> PathBuf {
        self.data_dir.join("saved_collections.json")
    }

    pub fn tools_dir(&self) -> PathBuf {
        self.data_dir.join("tools")
    }

    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn tools_manifest_file(&self) -> PathBuf {
        self.tools_dir().join("manifest.json")
    }

    pub fn lsfg_vk_install_dir(&self) -> PathBuf {
        self.tools_dir().join("lsfg-vk")
    }

    pub fn autohdr_vk_install_dir(&self) -> PathBuf {
        self.tools_dir().join("autohdr-vk")
    }

    pub fn lsfg_vk_config_file(&self) -> PathBuf {
        self.lsfg_vk_install_dir().join("conf.toml")
    }

    pub fn autohdr_vk_config_file(&self) -> PathBuf {
        self.autohdr_vk_install_dir().join("conf.toml")
    }

    /// Cached legacy Mod Engine (`dinput8.dll`) packs per FromSoft plugin id.
    pub fn fromsoft_legacy_modengine_dir(&self, plugin_id: &str) -> PathBuf {
        self.tools_dir()
            .join("fromsoft-modengine-legacy")
            .join(plugin_id)
    }

    pub fn me3_install_dir(&self) -> PathBuf {
        self.tools_dir().join("me3")
    }

    /// Cached BepInEx pack for one loader build (`mono-5.4.23.5`, a Thunderstore id, …).
    pub fn bepinex_cache_dir(&self, cache_id: &str) -> PathBuf {
        self.tools_dir().join("bepinex").join(cache_id)
    }

    /// Cached SMAPI installer for one GitHub release tag.
    pub fn smapi_cache_dir(&self, tag: &str) -> PathBuf {
        let safe: String = tag
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let safe = if safe.is_empty() {
            "unknown".to_string()
        } else {
            safe
        };
        self.tools_dir().join("smapi").join(safe)
    }
}

pub fn load_config(paths: &Paths) -> Result<AppConfig> {
    let path = paths.config_file();
    if !path.exists() {
        let cfg = AppConfig::default();
        save_config(paths, &cfg)?;
        return Ok(cfg);
    }
    let raw =
        fs::read_to_string(&path).with_context(|| format!("reading config {}", path.display()))?;
    let cfg: AppConfig = toml::from_str(&raw).context("parsing config.toml")?;
    Ok(cfg)
}

pub fn save_config(paths: &Paths, cfg: &AppConfig) -> Result<()> {
    let path = paths.config_file();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let raw = toml::to_string_pretty(cfg).context("serializing config")?;
    fs::write(&path, raw).with_context(|| format!("writing config {}", path.display()))?;
    Ok(())
}

pub fn ensure_game_dirs(paths: &Paths, game_id: &str) -> Result<()> {
    fs::create_dir_all(paths.mods_dir(game_id))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_setup_flag_follows_api_key() {
        assert!(resolve_initial_setup(None, true));
        assert!(!resolve_initial_setup(None, false));
    }

    #[test]
    fn saved_incomplete_setup_stays_incomplete_when_api_key_exists() {
        assert!(!resolve_initial_setup(Some(false), true));
        assert!(resolve_initial_setup(Some(true), false));
    }

    #[test]
    fn old_config_omits_setup_flag() {
        let cfg: AppConfig = toml::from_str("").unwrap();
        assert_eq!(cfg.initial_setup_complete, None);
        assert!(!cfg.nexus_website_signed_in);
        assert!(!cfg.modio_website_signed_in);
    }

    #[test]
    fn theme_style_defaults_to_app() {
        let cfg: AppConfig = toml::from_str("").unwrap();
        assert_eq!(cfg.theme_style, ThemeStyle::App);
        assert_eq!(
            normalize_accent_color(&cfg.accent_color),
            DEFAULT_ACCENT_COLOR
        );
        assert_eq!(cfg.linux_system_backend, default_linux_system_backend());
    }

    #[test]
    fn normalize_accent_color_accepts_hex() {
        assert_eq!(normalize_accent_color("#AABBCC"), "#aabbcc");
        assert_eq!(normalize_accent_color("112233"), "#112233");
        assert_eq!(normalize_accent_color("nope"), DEFAULT_ACCENT_COLOR);
    }

    #[test]
    fn banner_timeouts_defaults_and_roundtrip_zero_as_never() {
        let cfg: AppConfig = toml::from_str("").unwrap();
        assert_eq!(
            cfg.banner_timeouts,
            BannerTimeouts {
                info: 10,
                warn: 300,
                error: 0,
            }
        );

        let mut custom = cfg.clone();
        custom.banner_timeouts = clamp_banner_timeouts(BannerTimeouts {
            info: 0,
            warn: 100_000,
            error: 15,
        });
        assert_eq!(
            custom.banner_timeouts,
            BannerTimeouts {
                info: 0,
                warn: MAX_BANNER_TIMEOUT_SECONDS,
                error: 15,
            }
        );

        let raw = toml::to_string_pretty(&custom).unwrap();
        let reloaded: AppConfig = toml::from_str(&raw).unwrap();
        assert_eq!(reloaded.banner_timeouts, custom.banner_timeouts);
    }

    #[test]
    fn browse_grid_size_defaults_and_clamps() {
        let cfg: AppConfig = toml::from_str("").unwrap();
        assert_eq!(cfg.browse_grid_size, DEFAULT_BROWSE_GRID_SIZE);
        assert_eq!(clamp_browse_grid_size(40), MIN_BROWSE_GRID_SIZE);
        assert_eq!(clamp_browse_grid_size(500), MAX_BROWSE_GRID_SIZE);
        assert_eq!(clamp_browse_grid_size(220), 220);

        let mut custom = cfg;
        custom.browse_grid_size = clamp_browse_grid_size(240);
        let raw = toml::to_string_pretty(&custom).unwrap();
        let reloaded: AppConfig = toml::from_str(&raw).unwrap();
        assert_eq!(reloaded.browse_grid_size, 240);
    }

    #[test]
    fn banner_persistence_defaults_and_roundtrip() {
        let cfg: AppConfig = toml::from_str("").unwrap();
        assert_eq!(cfg.banner_persistence, BannerPersistence::Errors);
        assert!(cfg.dismiss_banner_on_retry);

        let mut custom = cfg;
        custom.banner_persistence = BannerPersistence::ErrorsAndWarnings;
        custom.dismiss_banner_on_retry = false;
        let raw = toml::to_string_pretty(&custom).unwrap();
        let reloaded: AppConfig = toml::from_str(&raw).unwrap();
        assert_eq!(
            reloaded.banner_persistence,
            BannerPersistence::ErrorsAndWarnings
        );
        assert!(!reloaded.dismiss_banner_on_retry);
    }

    #[test]
    fn wine_overrides_dismissed_defaults_false_and_roundtrips() {
        let raw = r#"
[[managed_games]]
id = "g1"
title = "Game"
nexus_domain = "game"
install_path = "/games/game"
launcher = "Steam"
plugin_id = "ue"
"#;
        let mut cfg: AppConfig = toml::from_str(raw).unwrap();
        assert_eq!(cfg.managed_games.len(), 1);
        assert!(!cfg.managed_games[0].wine_overrides_dismissed);

        cfg.managed_games[0].wine_overrides_dismissed = true;
        let serialized = toml::to_string_pretty(&cfg).unwrap();
        let reloaded: AppConfig = toml::from_str(&serialized).unwrap();
        assert!(reloaded.managed_games[0].wine_overrides_dismissed);
    }

    #[test]
    fn launch_options_defaults_and_roundtrip() {
        let raw = r#"
[[managed_games]]
id = "g1"
title = "Game"
nexus_domain = "game"
install_path = "/games/game"
launcher = "Steam"
plugin_id = "ue"
"#;
        let mut cfg: AppConfig = toml::from_str(raw).unwrap();
        assert!(!cfg.global_launch_options.enabled);
        assert!(cfg.global_launch_options.env_vars.is_empty());
        assert_eq!(cfg.managed_games[0].launch_command_source, LaunchCommandSource::Emperor);
        assert!(cfg.managed_games[0].use_global_launch_options);
        assert_eq!(cfg.managed_games[0].custom_raw_command, None);

        cfg.global_launch_options.enabled = true;
        cfg.global_launch_options.wrapper = Some("gamemoderun".into());
        cfg.global_launch_options.raw_command = Some("MANGOHUD=1 %command%".into());
        cfg.managed_games[0].launch_command_source = LaunchCommandSource::Merged;
        cfg.managed_games[0].use_global_launch_options = false;
        cfg.managed_games[0].custom_raw_command = Some("PROTON_LOG=1 %command% -dx12".into());

        let serialized = toml::to_string_pretty(&cfg).unwrap();
        let reloaded: AppConfig = toml::from_str(&serialized).unwrap();
        assert_eq!(reloaded.global_launch_options, cfg.global_launch_options);
        assert_eq!(reloaded.managed_games[0].launch_command_source, LaunchCommandSource::Merged);
        assert!(!reloaded.managed_games[0].use_global_launch_options);
        assert_eq!(
            reloaded.managed_games[0].custom_raw_command.as_deref(),
            Some("PROTON_LOG=1 %command% -dx12")
        );
    }

    #[test]
    fn background_settings_defaults_and_roundtrip() {
        let cfg: AppConfig = toml::from_str("").unwrap();
        assert_eq!(
            cfg.background,
            BackgroundSettings {
                run_in_background: false,
                close_to_tray: true,
                minimize_to_tray: false,
                start_on_login: false,
                start_minimized: false,
            }
        );

        let mut custom = cfg;
        custom.background = BackgroundSettings {
            run_in_background: true,
            close_to_tray: true,
            minimize_to_tray: true,
            start_on_login: true,
            start_minimized: true,
        };
        let serialized = toml::to_string_pretty(&custom).unwrap();
        let reloaded: AppConfig = toml::from_str(&serialized).unwrap();
        assert_eq!(reloaded.background, custom.background);
    }
}
