//! Detect game executables and Steam app IDs from install paths.

use std::{
    fs,
    path::{Path, PathBuf},
};

use regex::Regex;
use walkdir::WalkDir;

/// Scan install directory for Windows executables (Proton games).
#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub fn detect_executables(install_path: &str, max: usize) -> Vec<String> {
    let root = Path::new(install_path);
    if !root.is_dir() {
        return Vec::new();
    }
    let mut found = Vec::new();
    for entry in WalkDir::new(root)
        .max_depth(4)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy();
        if !name.ends_with(".exe") {
            continue;
        }
        let lower = name.to_lowercase();
        if lower.contains("unins")
            || lower.contains("setup")
            || lower.contains("redist")
            || lower.contains("crash")
            || lower.contains("launcher") && !lower.contains("shipping")
        {
            continue;
        }
        let exe = name.to_string();
        if !found.iter().any(|e: &String| e.eq_ignore_ascii_case(&exe)) {
            found.push(exe);
        }
        if found.len() >= max {
            break;
        }
    }
    found.sort_by_key(|a| a.to_lowercase());
    found
}

/// Resolve Steam app ID from install path via appmanifest.
pub fn steam_app_id_from_install(install_path: &str) -> Option<String> {
    let trimmed = install_path.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return None;
    }
    let install = Path::new(trimmed);
    let steamapps = find_steamapps_dir(install)?;
    let game_name = install.file_name()?.to_str()?;
    let acf_path = find_appmanifest_for_game(&steamapps, game_name)?;
    parse_appmanifest_appid(&acf_path)
}

/// Check whether Steam already has a local `appworkshop_<app_id>.acf` manifest next to `install_path`.
pub fn local_workshop_acf_exists(install_path: &str, app_id: u32) -> bool {
    if app_id == 0 {
        return false;
    }
    let trimmed = install_path.trim().trim_end_matches(['/', '\\']);
    if trimmed.is_empty() {
        return false;
    }
    let Some(steamapps) = find_steamapps_dir(Path::new(trimmed)) else {
        return false;
    };
    steamapps
        .join("workshop")
        .join(format!("appworkshop_{app_id}.acf"))
        .is_file()
}

fn find_steamapps_dir(install_path: &Path) -> Option<PathBuf> {
    let mut cur = Some(install_path);
    while let Some(p) = cur {
        if p.file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case("steamapps"))
        {
            return Some(p.to_path_buf());
        }
        cur = p.parent();
    }
    None
}

fn find_appmanifest_for_game(steamapps: &Path, game_folder: &str) -> Option<PathBuf> {
    let re = Regex::new(r#"^\s*"installdir"\s+"([^"]+)"\s*$"#).ok()?;
    for entry in fs::read_dir(steamapps).ok()? {
        let Ok(entry) = entry else {
            continue;
        };
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
            continue;
        }
        let Ok(content) = fs::read_to_string(entry.path()) else {
            continue;
        };
        for line in content.lines() {
            if let Some(cap) = re.captures(line) {
                if cap
                    .get(1)
                    .is_some_and(|m| m.as_str().trim().eq_ignore_ascii_case(game_folder))
                {
                    return Some(entry.path());
                }
            }
        }
    }
    None
}

fn parse_appmanifest_appid(acf_path: &Path) -> Option<String> {
    let content = fs::read_to_string(acf_path).ok()?;
    let re = Regex::new(r#"^\s*"appid"\s+"(\d+)"\s*$"#).ok()?;
    for line in content.lines() {
        if let Some(cap) = re.captures(line) {
            return cap.get(1).map(|m| m.as_str().to_string());
        }
    }
    None
}

#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
pub fn profile_name_for_game(game_id: &str) -> String {
    format!("emm-{game_id}")
}

/// Find relative paths to candidate game executables inside `install_path`.
/// Prefers `.exe` files (Windows/Proton) and falls back to native executable
/// binaries on Unix when no `.exe` is present.
pub fn find_launch_executables(install_path: &str, max: usize) -> Vec<PathBuf> {
    let root = Path::new(install_path);
    if !root.is_dir() {
        return Vec::new();
    }
    let mut exe_candidates: Vec<PathBuf> = Vec::new();
    #[cfg(unix)]
    let mut unix_candidates: Vec<PathBuf> = Vec::new();

    for entry in WalkDir::new(root)
        .max_depth(3)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy();
        let lower = name.to_lowercase();
        if lower.contains("unins")
            || lower.contains("setup")
            || lower.contains("redist")
            || lower.contains("crash")
            || lower.contains("updater")
            || (lower.contains("launcher") && !lower.contains("shipping"))
        {
            continue;
        }
        let Ok(rel) = path.strip_prefix(root) else {
            continue;
        };
        if lower.ends_with(".exe") {
            exe_candidates.push(rel.to_path_buf());
            if exe_candidates.len() >= max {
                break;
            }
            continue;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let is_exec = entry
                .metadata()
                .map(|m| m.permissions().mode() & 0o111 != 0)
                .unwrap_or(false);
            let ext_skip = lower.ends_with(".so")
                || lower.ends_with(".dll")
                || lower.ends_with(".sh")
                || lower.ends_with(".py");
            if is_exec && !ext_skip && unix_candidates.len() < max {
                unix_candidates.push(rel.to_path_buf());
            }
        }
    }

    if !exe_candidates.is_empty() {
        exe_candidates.sort_by_key(|p| (p.components().count(), p.to_string_lossy().to_lowercase()));
        return exe_candidates;
    }
    #[cfg(unix)]
    {
        unix_candidates.sort_by_key(|p| (p.components().count(), p.to_string_lossy().to_lowercase()));
        return unix_candidates;
    }
    #[cfg(not(unix))]
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_app_id_from_install_handles_case_trailing_slash_and_corrupt_acf() {
        let dir = tempfile::tempdir().unwrap();
        let steamapps = dir.path().join("steamapps");
        let game_dir = steamapps.join("common").join("RimWorld");
        fs::create_dir_all(&game_dir).unwrap();
        // Write a corrupt non-UTF8 manifest that should be skipped rather than aborting.
        fs::write(steamapps.join("appmanifest_000001.acf"), [0xFF, 0xFE, 0x00]).unwrap();
        fs::write(
            steamapps.join("appmanifest_294100.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"294100\"\n\t\"installdir\"\t\t\"rimworld\"\n}\n",
        )
        .unwrap();

        let with_slash = format!("{}/", game_dir.to_string_lossy());
        assert_eq!(
            steam_app_id_from_install(&with_slash).as_deref(),
            Some("294100")
        );
        assert!(!local_workshop_acf_exists(&with_slash, 294100));

        let workshop = steamapps.join("workshop");
        fs::create_dir_all(&workshop).unwrap();
        fs::write(workshop.join("appworkshop_294100.acf"), "\"AppWorkshop\" {}").unwrap();
        assert!(local_workshop_acf_exists(&with_slash, 294100));
    }
}
