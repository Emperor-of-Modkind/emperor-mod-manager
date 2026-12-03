//! Local Steam Workshop discovery (`appworkshop_<appid>.acf` + `steamapps/workshop/content/<appid>/`).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::detection::libraries::steam_library::{parse_library_folders, steam_roots};
use crate::mods::{ModSource, StagedMod};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AcfWorkshopItem {
    pub published_file_id: u64,
    pub size: u64,
    pub time_updated: u64,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedAppWorkshopAcf {
    pub installed: HashMap<u64, AcfWorkshopItem>,
    pub downloading: HashSet<u64>,
    pub needs_update: HashSet<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalWorkshopItem {
    pub app_id: u32,
    pub published_file_id: u64,
    pub content_path: String,
    pub local_time_updated: u64,
    pub local_size_bytes: u64,
    pub already_staged: bool,
    pub title: Option<String>,
    pub author: Option<String>,
    pub preview_url: Option<String>,
    pub summary: Option<String>,
    pub tags: Vec<String>,
}

/// Return all Steam library root folders discovered on the host.
pub fn all_steam_library_folders() -> Vec<PathBuf> {
    let mut libs = Vec::new();
    let mut seen = HashSet::new();
    for root in steam_roots() {
        for lib in parse_library_folders(&root) {
            if seen.insert(lib.clone()) {
                libs.push(lib);
            }
        }
    }
    libs
}

/// Find a locally downloaded Steam Workshop item directory across all Steam libraries.
/// Returns `(content_dir, local_time_updated, is_downloading)`.
pub fn find_local_workshop_item(
    app_id: u32,
    published_file_id: u64,
) -> Option<(PathBuf, u64, bool)> {
    let id_str = published_file_id.to_string();
    for lib in all_steam_library_folders() {
        let workshop_root = lib.join("steamapps").join("workshop");
        let content_dir = workshop_root
            .join("content")
            .join(app_id.to_string())
            .join(&id_str);
        if !dir_has_entries(&content_dir) {
            continue;
        }
        let acf_path = workshop_root.join(format!("appworkshop_{app_id}.acf"));
        let acf = fs::read_to_string(&acf_path)
            .ok()
            .map(|text| parse_appworkshop_acf(&text))
            .unwrap_or_default();
        let is_downloading = acf.downloading.contains(&published_file_id);
        let time_updated = acf
            .installed
            .get(&published_file_id)
            .map(|i| i.time_updated)
            .unwrap_or(0);
        return Some((content_dir, time_updated, is_downloading));
    }
    None
}

/// Scan all Steam libraries for locally downloaded Workshop items for `app_id`.
pub fn scan_local_workshop(app_id: u32, staged_mods: &[StagedMod]) -> Vec<LocalWorkshopItem> {
    let staged_ids: HashSet<u64> = staged_mods
        .iter()
        .filter(|m| m.source == ModSource::Steam && m.steam_app_id == Some(app_id))
        .filter_map(|m| m.steam_published_file_id)
        .collect();

    let mut seen = HashSet::new();
    let mut out = Vec::new();

    for lib in all_steam_library_folders() {
        let workshop_root = lib.join("steamapps").join("workshop");
        let content_app_dir = workshop_root.join("content").join(app_id.to_string());
        if !content_app_dir.is_dir() {
            continue;
        }
        let acf_path = workshop_root.join(format!("appworkshop_{app_id}.acf"));
        let acf = fs::read_to_string(&acf_path)
            .ok()
            .map(|text| parse_appworkshop_acf(&text))
            .unwrap_or_default();

        let Ok(entries) = fs::read_dir(&content_app_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let Ok(pub_id) = name.parse::<u64>() else {
                continue;
            };
            if pub_id == 0 || !seen.insert(pub_id) {
                continue;
            }
            if !dir_has_entries(&path) {
                continue;
            }
            let acf_info = acf.installed.get(&pub_id);
            out.push(LocalWorkshopItem {
                app_id,
                published_file_id: pub_id,
                content_path: path.to_string_lossy().to_string(),
                local_time_updated: acf_info.map(|i| i.time_updated).unwrap_or(0),
                local_size_bytes: acf_info.map(|i| i.size).unwrap_or(0),
                already_staged: staged_ids.contains(&pub_id),
                title: None,
                author: None,
                preview_url: None,
                summary: None,
                tags: Vec::new(),
            });
        }
    }

    out.sort_by(|a, b| b.local_time_updated.cmp(&a.local_time_updated));
    out
}

pub fn dir_has_entries(path: &Path) -> bool {
    path.is_dir()
        && fs::read_dir(path)
            .ok()
            .and_then(|mut it| it.next())
            .is_some()
}

/// Parse Valve KeyValues `appworkshop_<appid>.acf` into installed/downloading/needs-update maps.
pub fn parse_appworkshop_acf(text: &str) -> ParsedAppWorkshopAcf {
    let mut parsed = ParsedAppWorkshopAcf::default();
    let tokens = tokenize_vdf(text);
    let mut pos = 0usize;
    let mut stack: Vec<String> = Vec::new();
    let mut pending_key: Option<String> = None;

    while pos < tokens.len() {
        match &tokens[pos] {
            VdfToken::Str(s) => {
                if let Some(key) = pending_key.take() {
                    // Key-value pair inside current block
                    record_vdf_kv(&stack, &key, s, &mut parsed);
                } else {
                    pending_key = Some(s.clone());
                }
            }
            VdfToken::LBrace => {
                let block_name = pending_key.take().unwrap_or_default();
                stack.push(block_name);
            }
            VdfToken::RBrace => {
                pending_key = None;
                stack.pop();
            }
        }
        pos += 1;
    }

    parsed
}

fn record_vdf_kv(stack: &[String], key: &str, value: &str, out: &mut ParsedAppWorkshopAcf) {
    // Expected nesting:
    // ["AppWorkshop", "WorkshopItemsInstalled", "<publishedfileid>"] -> "size", "timeupdated"
    // ["AppWorkshop", "WorkshopItemDetails", "<publishedfileid>"] -> "timeupdated", "needsupdate"
    // ["AppWorkshop", "WorkshopItemsDownloading", "<publishedfileid>"] -> ...
    if stack.len() < 3 {
        return;
    }
    let section = stack[stack.len() - 2].as_str();
    let item_id_str = stack[stack.len() - 1].as_str();
    let Ok(pub_id) = item_id_str.parse::<u64>() else {
        return;
    };
    if pub_id == 0 {
        return;
    }

    if section.eq_ignore_ascii_case("WorkshopItemsInstalled") {
        let entry = out.installed.entry(pub_id).or_insert(AcfWorkshopItem {
            published_file_id: pub_id,
            size: 0,
            time_updated: 0,
        });
        if key.eq_ignore_ascii_case("size") {
            if let Ok(v) = value.parse::<u64>() {
                entry.size = v;
            }
        } else if key.eq_ignore_ascii_case("timeupdated") {
            if let Ok(v) = value.parse::<u64>() {
                entry.time_updated = v;
            }
        }
    } else if section.eq_ignore_ascii_case("WorkshopItemsDownloading") {
        out.downloading.insert(pub_id);
    } else if section.eq_ignore_ascii_case("WorkshopItemDetails") {
        if key.eq_ignore_ascii_case("needsupdate") && value == "1" {
            out.needs_update.insert(pub_id);
        } else if key.eq_ignore_ascii_case("timeupdated") {
            if let Ok(v) = value.parse::<u64>() {
                if let Some(entry) = out.installed.get_mut(&pub_id) {
                    if entry.time_updated == 0 {
                        entry.time_updated = v;
                    }
                }
            }
        }
    }
}

#[derive(Debug)]
enum VdfToken {
    Str(String),
    LBrace,
    RBrace,
}

fn tokenize_vdf(text: &str) -> Vec<VdfToken> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            ' ' | '\t' | '\r' | '\n' => {
                chars.next();
            }
            '/' => {
                chars.next();
                if chars.peek() == Some(&'/') {
                    // line comment
                    for ch in chars.by_ref() {
                        if ch == '\n' {
                            break;
                        }
                    }
                }
            }
            '{' => {
                chars.next();
                tokens.push(VdfToken::LBrace);
            }
            '}' => {
                chars.next();
                tokens.push(VdfToken::RBrace);
            }
            '"' => {
                chars.next();
                let mut s = String::new();
                while let Some(ch) = chars.next() {
                    if ch == '\\' {
                        if let Some(esc) = chars.next() {
                            s.push(esc);
                        }
                    } else if ch == '"' {
                        break;
                    } else {
                        s.push(ch);
                    }
                }
                tokens.push(VdfToken::Str(s));
            }
            _ => {
                let mut s = String::new();
                while let Some(&ch) = chars.peek() {
                    if ch.is_whitespace() || ch == '{' || ch == '}' || ch == '"' {
                        break;
                    }
                    s.push(ch);
                    chars.next();
                }
                if !s.is_empty() {
                    tokens.push(VdfToken::Str(s));
                }
            }
        }
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_appworkshop_acf_installed_and_downloading() {
        let sample = r#"
"AppWorkshop"
{
	"appid"		"294100"
	"SizeOnDisk"		"123456"
	"NeedsUpdate"		"0"
	"WorkshopItemsInstalled"
	{
		"2009463077"
		{
			"size"		"512000"
			"timeupdated"		"1732000000"
			"manifest"		"1234567890"
		}
		"818773962"
		{
			"size"		"2048000"
			"timeupdated"		"1731000000"
		}
	}
	"WorkshopItemsDownloading"
	{
		"999999999"
		{
			"manifest"		"555"
		}
	}
	"WorkshopItemDetails"
	{
		"818773962"
		{
			"needsupdate"		"1"
		}
	}
}
"#;
        let parsed = parse_appworkshop_acf(sample);
        assert_eq!(parsed.installed.len(), 2);
        let harmony = parsed.installed.get(&2009463077).unwrap();
        assert_eq!(harmony.size, 512000);
        assert_eq!(harmony.time_updated, 1732000000);
        assert!(parsed.downloading.contains(&999999999));
        assert!(parsed.needs_update.contains(&818773962));
    }
}
