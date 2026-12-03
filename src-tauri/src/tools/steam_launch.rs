//! Steam launch option merge for Vulkan tool env vars.

use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{anyhow, Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};

const EMM_BEGIN: &str = "EMM_TOOLS_BEGIN";
const EMM_END: &str = "EMM_TOOLS_END";

#[derive(Debug, Clone, Default)]
pub struct LaunchEnvBlock {
    pub lsfg_vk: Option<LsfgLaunch>,
    pub autohdr_vk: bool,
}

#[derive(Debug, Clone)]
pub struct LsfgLaunch {
    pub config_path: String,
    pub profile: String,
}

pub fn build_launch_block(block: &LaunchEnvBlock) -> String {
    let mut vars = Vec::new();
    if let Some(lsfg) = &block.lsfg_vk {
        vars.push(format!("LSFGVK_CONFIG={}", lsfg.config_path));
        vars.push(format!("LSFGVK_PROFILE={}", lsfg.profile));
    }
    if block.autohdr_vk {
        vars.push("ENABLE_AUTOHDR=1".to_string());
    }
    if vars.is_empty() {
        return String::new();
    }
    format!("{EMM_BEGIN} {} {EMM_END} %command%", vars.join(" "))
}

pub fn merge_launch_options(existing: &str, block: &LaunchEnvBlock) -> String {
    let stripped = strip_emperor_block(existing);
    let emperor = build_launch_block(block);
    if emperor.is_empty() {
        return stripped.trim().to_string();
    }
    let base = stripped.trim();
    if base.is_empty() {
        return emperor;
    }
    // The tools block is an environment prefix. Keep whatever command the
    // existing options already name, so a SMAPI exe before %command% is not
    // joined onto a second %command%.
    let prefix = emperor
        .strip_suffix("%command%")
        .unwrap_or(emperor.as_str())
        .trim();
    if base.contains("%command%") {
        format!("{prefix} {base}")
    } else {
        format!("{prefix} {base} %command%")
    }
}

pub fn strip_emperor_block(opts: &str) -> String {
    let mut out = opts.to_string();
    while let Some(start) = out.find(EMM_BEGIN) {
        if let Some(end) = out[start..].find(EMM_END) {
            let end = start + end + EMM_END.len();
            out.replace_range(start..end, "");
        } else {
            break;
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn steam_userdata_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Ok(home) = std::env::var("HOME") {
        let home_path = PathBuf::from(&home);
        let candidates = [
            home_path.join(".local/share/Steam/userdata"),
            home_path.join(".steam/steam/userdata"),
            home_path.join(".steam/debian-installation/userdata"),
            home_path.join(".steam/root/userdata"),
            home_path.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/userdata"),
            home_path.join(".var/app/com.valvesoftware.Steam/.steam/steam/userdata"),
        ];
        for root in candidates {
            if !root.is_dir() {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&root) {
                for entry in entries.flatten() {
                    if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                        continue;
                    }
                    let path = entry.path();
                    let key = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                    if seen.insert(key) {
                        dirs.push(path);
                    }
                }
            }
        }
    }
    dirs
}

pub fn read_launch_options(app_id: &str) -> Result<Option<String>> {
    // Prefer accounts that already have a non-empty LaunchOptions line for this app.
    let mut fallback = None;
    for userdata in steam_userdata_dirs() {
        let path = userdata.join("config/localconfig.vdf");
        if !path.exists() {
            continue;
        }
        if let Some(opts) = read_launch_from_vdf(&path, app_id)? {
            if !opts.trim().is_empty() {
                return Ok(Some(opts));
            }
            if fallback.is_none() {
                fallback = Some(opts);
            }
        }
    }
    Ok(fallback)
}

fn read_launch_from_vdf(path: &Path, app_id: &str) -> Result<Option<String>> {
    let content =
        fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(extract_launch_options_for_app(&content, app_id))
}

/// Find the byte range `(open_brace_idx, close_brace_idx)` of a named VDF block inside `slice`.
fn find_vdf_section_range(slice: &str, key: &str) -> Option<(usize, usize)> {
    let pat = format!(r#"(?is)("{}")\s*(\{{)"#, regex::escape(key));
    let re = Regex::new(&pat).ok()?;
    let caps = re.captures(slice)?;
    let open_brace = caps.get(2)?.start();
    let close_brace = find_matching_brace(slice, open_brace)?;
    Some((open_brace, close_brace))
}

/// Locate the `"Software" -> "Valve" -> "Steam" -> "apps"` block in `localconfig.vdf`,
/// returning `(content_start, close_brace)` byte offsets into `content`.
fn find_steam_apps_section(content: &str) -> Option<(usize, usize)> {
    let mut offset = 0usize;
    let mut end = content.len();
    for key in ["Software", "Valve", "Steam", "apps"] {
        let (open_rel, close_rel) = find_vdf_section_range(&content[offset..end], key)?;
        let abs_open = offset + open_rel;
        let abs_close = offset + close_rel;
        offset = abs_open + 1;
        end = abs_close;
    }
    Some((offset, end))
}

/// Escape-aware LaunchOptions parser for a Steam app block.
pub fn extract_launch_options_for_app(content: &str, app_id: &str) -> Option<String> {
    let (scope_start, scope_end) =
        find_steam_apps_section(content).unwrap_or((0, content.len()));
    let scope = &content[scope_start..scope_end];
    let app_pattern = format!(r#"(?s)("{}")\s*(\{{)"#, regex::escape(app_id));
    let re_app = Regex::new(&app_pattern).ok()?;
    let caps = re_app.captures(scope)?;
    let open_brace = caps.get(2)?.end();
    let block_end = find_matching_brace(scope, open_brace - 1)?;
    let block = &scope[caps.get(0)?.start()..=block_end];
    extract_launch_options_value(block)
}

/// Parse `"LaunchOptions" "…"` allowing `\"` escapes inside the value.
pub fn extract_launch_options_value(block: &str) -> Option<String> {
    let key = "\"LaunchOptions\"";
    let idx = block.find(key)?;
    let after = block[idx + key.len()..].trim_start();
    if !after.starts_with('"') {
        return None;
    }
    Some(unescape_vdf_quoted(&after[1..])?.0)
}

fn unescape_vdf_quoted(s: &str) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut chars = s.char_indices();
    while let Some((i, c)) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some((_, '\\')) => out.push('\\'),
                Some((_, 'n')) => out.push('\n'),
                Some((_, 't')) => out.push('\t'),
                Some((_, '"')) => out.push('"'),
                Some((_, other)) => out.push(other),
                None => break,
            }
        } else if c == '"' {
            return Some((out, i + 1));
        } else {
            out.push(c);
        }
    }
    None
}

pub fn escape_vdf_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

pub fn write_launch_options(app_id: &str, launch_options: &str) -> Result<()> {
    let userdata_dirs = steam_userdata_dirs();
    if userdata_dirs.is_empty() {
        return Err(anyhow!("Steam userdata directory not found"));
    }
    // Prefer the userdata that already has a real LaunchOptions value for this app
    // so we do not corrupt idle/secondary Steam accounts.
    let mut preferred = Vec::new();
    let mut others = Vec::new();
    for userdata in &userdata_dirs {
        let path = userdata.join("config/localconfig.vdf");
        if !path.exists() {
            continue;
        }
        match read_launch_from_vdf(&path, app_id) {
            Ok(Some(opts)) if !opts.trim().is_empty() => preferred.push(path),
            Ok(Some(_)) | Ok(None) => {
                // Still a candidate if the app block exists (write_launch_to_vdf returns false otherwise).
                others.push(path);
            }
            Err(_) => others.push(path),
        }
    }
    let mut wrote = false;
    for path in preferred.into_iter().chain(others) {
        if write_launch_to_vdf(&path, app_id, launch_options)? {
            wrote = true;
            // One successful preferred/secondary write is enough when preferred was used;
            // still write all preferred accounts (usually one), skip blank secondary corruption
            // by stopping after the first successful write if it came from preferred set.
            break;
        }
    }
    if wrote {
        Ok(())
    } else {
        Err(anyhow!(
            "could not update Steam launch options for app {app_id}"
        ))
    }
}

fn write_launch_to_vdf(path: &Path, app_id: &str, launch_options: &str) -> Result<bool> {
    let content =
        fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let Some(updated) = replace_launch_options_in_vdf(&content, app_id, launch_options) else {
        return Ok(false);
    };
    fs::write(path, updated).with_context(|| format!("writing {}", path.display()))?;
    Ok(true)
}

/// Replace or insert LaunchOptions for `app_id`.
/// Scopes edits to `"Software" -> "Valve" -> "Steam" -> "apps"` when present,
/// inserting a new app block inside `"apps"` if the app has never had options saved.
pub fn replace_launch_options_in_vdf(
    content: &str,
    app_id: &str,
    launch_options: &str,
) -> Option<String> {
    let apps_section = find_steam_apps_section(content);
    let (scope_start, scope_end) = apps_section.unwrap_or((0, content.len()));
    let scope = &content[scope_start..scope_end];
    let app_pattern = format!(r#"(?s)("{}")\s*(\{{)"#, regex::escape(app_id));
    let re_app = Regex::new(&app_pattern).ok()?;
    if let Some(caps) = re_app.captures(scope) {
        let block_start = scope_start + caps.get(0)?.start();
        let open_brace = scope_start + caps.get(2)?.end();
        let block_end = find_matching_brace(content, open_brace - 1)?;
        let mut block = content[block_start..=block_end].to_string();
        block = set_launch_options_in_block(&block, launch_options);

        let mut out = String::new();
        out.push_str(&content[..block_start]);
        out.push_str(&block);
        out.push_str(&content[block_end + 1..]);
        return Some(out);
    }

    // App block didn't exist yet inside `"apps"` — insert one if we have non-empty options.
    if let Some((_, apps_close)) = apps_section {
        if launch_options.trim().is_empty() {
            return Some(content.to_string());
        }
        let escaped = escape_vdf_string(launch_options);
        let insert = format!(
            "\n\t\t\t\t\t\"{app_id}\"\n\t\t\t\t\t{{\n\t\t\t\t\t\t\"LaunchOptions\"\t\t\"{escaped}\"\n\t\t\t\t\t}}\n"
        );
        let mut out = String::new();
        out.push_str(&content[..apps_close]);
        out.push_str(&insert);
        out.push_str(&content[apps_close..]);
        return Some(out);
    }

    None
}

fn set_launch_options_in_block(block: &str, launch_options: &str) -> String {
    let key = "\"LaunchOptions\"";
    if let Some(idx) = block.find(key) {
        let after_key = idx + key.len();
        let rest = &block[after_key..];
        let trimmed_start = rest.len() - rest.trim_start().len();
        let value_start = after_key + trimmed_start;
        if !block[value_start..].starts_with('"') {
            return block.to_string();
        }
        let Some((_, consumed)) = unescape_vdf_quoted(&block[value_start + 1..]) else {
            return block.to_string();
        };
        let value_end = value_start + 1 + consumed;
        if launch_options.trim().is_empty() {
            // Drop the whole LaunchOptions line (from prior newline if present).
            let line_start = block[..idx].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let mut line_end = value_end;
            if block[line_end..].starts_with('\n') {
                line_end += 1;
            }
            let mut out = String::new();
            out.push_str(&block[..line_start]);
            out.push_str(&block[line_end..]);
            return out;
        }
        let escaped = escape_vdf_string(launch_options);
        let mut out = String::new();
        out.push_str(&block[..value_start]);
        out.push('"');
        out.push_str(&escaped);
        out.push('"');
        out.push_str(&block[value_end..]);
        return out;
    }

    if launch_options.trim().is_empty() {
        return block.to_string();
    }
    let escaped = escape_vdf_string(launch_options);
    let insert = format!("\n\t\t\"LaunchOptions\"\t\t\"{escaped}\"");
    let close = block.rfind('}').unwrap_or(block.len());
    let mut out = String::new();
    out.push_str(&block[..close]);
    out.push_str(&insert);
    out.push_str(&block[close..]);
    out
}

fn find_matching_brace(content: &str, open_idx: usize) -> Option<usize> {
    let bytes = content.as_bytes();
    if bytes.get(open_idx) != Some(&b'{') {
        return None;
    }
    let mut depth = 0i32;
    for (i, &b) in bytes.iter().enumerate().skip(open_idx) {
        match b {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SteamLaunchBackup {
    pub app_id: String,
    pub original_options: Option<String>,
}

/// Read an existing backup file if present.
pub fn read_steam_launch_backup(backup_path: &Path) -> Option<SteamLaunchBackup> {
    let raw = fs::read_to_string(backup_path).ok()?;
    serde_json::from_str(&raw).ok()
}

/// Snapshot Steam's original `LaunchOptions` before Emperor temporarily modifies them.
/// Idempotent: if a backup already exists for this game, preserves and returns it.
pub fn backup_steam_launch_options_value(
    backup_path: &Path,
    app_id: &str,
    current_options: Option<String>,
) -> Result<Option<String>> {
    if let Some(existing) = read_steam_launch_backup(backup_path) {
        if existing.app_id == app_id {
            return Ok(existing.original_options);
        }
    }
    if let Some(parent) = backup_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let backup = SteamLaunchBackup {
        app_id: app_id.to_string(),
        original_options: current_options.clone(),
    };
    fs::write(backup_path, serde_json::to_string_pretty(&backup)?)
        .with_context(|| format!("writing {}", backup_path.display()))?;
    Ok(current_options)
}

/// Snapshot Steam's current `LaunchOptions` for `app_id` from `localconfig.vdf`.
pub fn backup_steam_launch_options(backup_path: &Path, app_id: &str) -> Result<Option<String>> {
    if let Some(existing) = read_steam_launch_backup(backup_path) {
        if existing.app_id == app_id {
            return Ok(existing.original_options);
        }
    }
    let current = read_launch_options(app_id).unwrap_or(None);
    backup_steam_launch_options_value(backup_path, app_id, current)
}

/// Return the user's true Steam `LaunchOptions` — preferring the saved backup if a modded
/// launch is currently active so previews never double-count temporary Emperor options.
pub fn read_effective_steam_options(backup_path: &Path, app_id: &str) -> Option<String> {
    if let Some(existing) = read_steam_launch_backup(backup_path) {
        if existing.app_id == app_id {
            return existing.original_options;
        }
    }
    read_launch_options(app_id).ok().flatten()
}

/// Restore backed-up Steam `LaunchOptions` (if any) and delete the backup file.
pub fn restore_steam_launch_options(backup_path: &Path) -> Result<()> {
    let Some(backup) = read_steam_launch_backup(backup_path) else {
        return Ok(());
    };
    let restore_val = backup.original_options.as_deref().unwrap_or("");
    let _ = write_launch_options(&backup.app_id, restore_val);
    let _ = fs::remove_file(backup_path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_escaped_winedlloverrides_quotes() {
        let vdf = r#"
"UserLocalConfigStore"
{
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"apps"
				{
					"335670"
					{
						"LaunchOptions"		"WINEDLLOVERRIDES=\"dinput8=n,b\" %command%"
					}
				}
			}
		}
	}
}
"#;
        let opts = extract_launch_options_for_app(vdf, "335670").unwrap();
        assert_eq!(opts, r#"WINEDLLOVERRIDES="dinput8=n,b" %command%"#);
        assert!(opts.contains("dinput8=n,b"));
    }

    #[test]
    fn writes_unquoted_override_round_trip() {
        let vdf = r#"
"UserLocalConfigStore"
{
	"apps"
	{
		"335670"
		{
			"LaunchOptions"		"PROTON_ENABLE_WAYLAND=1 %command%"
		}
	}
}
"#;
        let updated =
            replace_launch_options_in_vdf(vdf, "335670", "WINEDLLOVERRIDES=dinput8=n,b %command%")
                .unwrap();
        let opts = extract_launch_options_for_app(&updated, "335670").unwrap();
        assert_eq!(opts, "WINEDLLOVERRIDES=dinput8=n,b %command%");
        // Value stored without needing nested quote escapes when unquoted.
        assert!(updated.contains(r#""LaunchOptions"		"WINEDLLOVERRIDES=dinput8=n,b %command%""#));
    }

    #[test]
    fn round_trips_quoted_value_with_escapes() {
        let vdf = r#"
"apps"
{
	"1"
	{
		"LaunchOptions"		"old"
	}
}
"#;
        let written = r#"WINEDLLOVERRIDES="dinput8=n,b" %command%"#;
        let updated = replace_launch_options_in_vdf(vdf, "1", written).unwrap();
        assert!(updated.contains(r#"WINEDLLOVERRIDES=\"dinput8=n,b\""#));
        let opts = extract_launch_options_for_app(&updated, "1").unwrap();
        assert_eq!(opts, written);
    }

    #[test]
    fn merge_keeps_a_single_command_when_the_game_exe_is_replaced() {
        let existing = r#"EMM_TOOLS_BEGIN ENABLE_AUTOHDR=1 EMM_TOOLS_END "/game/Stardew Valley/StardewModdingAPI.exe" %command%"#;
        let block = LaunchEnvBlock {
            lsfg_vk: None,
            autohdr_vk: true,
        };
        let merged = merge_launch_options(existing, &block);
        assert_eq!(merged, existing);
        assert_eq!(merged.matches("%command%").count(), 1);

        let with_tools = merge_launch_options(
            r#""/game/Stardew Valley/StardewModdingAPI.exe" %command%"#,
            &block,
        );
        assert_eq!(
            with_tools,
            r#"EMM_TOOLS_BEGIN ENABLE_AUTOHDR=1 EMM_TOOLS_END "/game/Stardew Valley/StardewModdingAPI.exe" %command%"#
        );
        assert_eq!(with_tools.matches("%command%").count(), 1);

        let prefixed = merge_launch_options("PROTON_ENABLE_WAYLAND=1", &block);
        assert_eq!(
            prefixed,
            "EMM_TOOLS_BEGIN ENABLE_AUTOHDR=1 EMM_TOOLS_END PROTON_ENABLE_WAYLAND=1 %command%"
        );
        assert_eq!(prefixed.matches("%command%").count(), 1);
    }

    #[test]
    fn escape_vdf_string_escapes_quotes_and_backslashes() {
        assert_eq!(
            escape_vdf_string(r#"WINEDLLOVERRIDES="dinput8=n,b""#),
            r#"WINEDLLOVERRIDES=\"dinput8=n,b\""#
        );
    }

    #[test]
    fn steam_backup_is_idempotent_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let backup_path = dir.path().join("steam-launch-backup.json");

        let first = backup_steam_launch_options_value(
            &backup_path,
            "1091500",
            Some("PROTON_ENABLE_WAYLAND=1 %command%".into()),
        )
        .unwrap();
        assert_eq!(
            first.as_deref(),
            Some("PROTON_ENABLE_WAYLAND=1 %command%")
        );

        // Second backup attempt must NOT overwrite the original snapshot.
        let second = backup_steam_launch_options_value(
            &backup_path,
            "1091500",
            Some("WINEDLLOVERRIDES=winmm=n,b %command%".into()),
        )
        .unwrap();
        assert_eq!(
            second.as_deref(),
            Some("PROTON_ENABLE_WAYLAND=1 %command%")
        );

        let loaded = read_steam_launch_backup(&backup_path).unwrap();
        assert_eq!(loaded.app_id, "1091500");
        assert_eq!(
            loaded.original_options.as_deref(),
            Some("PROTON_ENABLE_WAYLAND=1 %command%")
        );
    }

    #[test]
    fn scopes_launch_options_to_software_valve_steam_apps_and_inserts_missing() {
        let vdf = r#"
"UserLocalConfigStore"
{
	"Cloud"
	{
		"648800"
		{
			"enabled"		"1"
		}
	}
	"Software"
	{
		"Valve"
		{
			"Steam"
			{
				"apps"
				{
					"413150"
					{
						"LastPlayed"		"12345"
					}
				}
			}
		}
	}
}
"#;
        // Must NOT match the Cloud/648800 block.
        assert_eq!(extract_launch_options_for_app(vdf, "648800"), None);

        // Inserting options for 648800 must add a new block inside Software/Valve/Steam/apps,
        // leaving Cloud/648800 untouched.
        let updated = replace_launch_options_in_vdf(
            vdf,
            "648800",
            r#"WINEDLLOVERRIDES="winhttp=n,b" %command%"#,
        )
        .unwrap();
        assert_eq!(
            extract_launch_options_for_app(&updated, "648800").as_deref(),
            Some(r#"WINEDLLOVERRIDES="winhttp=n,b" %command%"#)
        );
        let cloud_pos = updated.find("\"Cloud\"").unwrap();
        let apps_pos = updated.find("\"apps\"").unwrap();
        let launch_pos = updated.find("\"LaunchOptions\"").unwrap();
        assert!(launch_pos > apps_pos && apps_pos > cloud_pos);
    }
}
