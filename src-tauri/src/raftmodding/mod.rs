//! RaftModding (`raftmodding.com`) public mod catalog API client.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use reqwest::header::{HeaderMap, HeaderValue, USER_AGENT};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::config::{APP_NAME, APP_VERSION};
use crate::nexus::{
    is_retryable_transfer_err, stream_url_to_file, TransferControl, CANCELLED_MSG, PAUSED_MSG,
};
use crate::rate_limit::{backoff_with_jitter, sleep_interruptible};

pub const RM_BASE: &str = "https://www.raftmodding.com";

#[derive(Clone)]
pub struct RaftModdingClient {
    http: reqwest::Client,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RmModVersion {
    pub id: u64,
    #[serde(rename = "modId", default)]
    pub mod_id: String,
    pub version: String,
    #[serde(default)]
    pub changelog: String,
    #[serde(rename = "downloadUrl", default)]
    pub download_url: String,
    #[serde(rename = "downloadCount", default)]
    pub download_count: u64,
    #[serde(rename = "minRaftVersionId", default)]
    pub min_raft_version_id: Option<u64>,
    #[serde(rename = "maxRaftVersionId", default)]
    pub max_raft_version_id: Option<u64>,
    #[serde(rename = "definiteMaxRaftVersion", default)]
    pub definite_max_raft_version: bool,
    #[serde(rename = "createdAt", default)]
    pub created_at: String,
    #[serde(rename = "updatedAt", default)]
    pub updated_at: String,
    #[serde(rename = "fileHashSha256", default)]
    pub file_hash_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RmMod {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub author: String,
    #[serde(rename = "bannerImageUrl", default)]
    pub banner_image_url: Option<String>,
    #[serde(rename = "iconImageUrl", default)]
    pub icon_image_url: Option<String>,
    #[serde(rename = "mod-versions", default)]
    pub versions: Vec<RmModVersion>,
}

impl RmMod {
    pub fn total_downloads(&self) -> u64 {
        self.versions.iter().map(|v| v.download_count).sum()
    }

    pub fn latest_version(&self) -> Option<&RmModVersion> {
        self.versions.first()
    }

    pub fn picture_url(&self) -> Option<String> {
        self.banner_image_url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .or_else(|| {
                self.icon_image_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|u| !u.is_empty())
            })
            .map(|u| resolve_asset_url(u))
    }

    pub fn icon_url(&self) -> Option<String> {
        self.icon_image_url
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(|u| resolve_asset_url(u))
    }

    pub fn mod_url(&self) -> String {
        format!("{RM_BASE}/mods/{}", self.id)
    }

    pub fn latest_updated_at(&self) -> &str {
        self.versions
            .first()
            .map(|v| {
                if !v.updated_at.is_empty() {
                    v.updated_at.as_str()
                } else {
                    v.created_at.as_str()
                }
            })
            .unwrap_or("")
    }

    pub fn to_detail(&self) -> RmModDetail {
        RmModDetail {
            id: self.id.clone(),
            title: self.title.clone(),
            description: self.description.clone(),
            category: self.category.clone(),
            author: self.author.clone(),
            banner_image_url: self.picture_url(),
            icon_image_url: self.icon_url(),
            mod_url: self.mod_url(),
            downloads: self.total_downloads(),
            latest_version: self.latest_version().map(|v| v.version.clone()),
            versions: self.versions.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RmModDetail {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: String,
    pub author: String,
    pub banner_image_url: Option<String>,
    pub icon_image_url: Option<String>,
    pub mod_url: String,
    pub downloads: u64,
    pub latest_version: Option<String>,
    pub versions: Vec<RmModVersion>,
}

fn resolve_asset_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("https://{rest}")
    } else if trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with('/') {
        format!("{RM_BASE}{trimmed}")
    } else {
        format!("{RM_BASE}/{trimmed}")
    }
}

/// Resolve a `downloadUrl` from RaftModding into a directly downloadable HTTPS URL.
///
/// Relative paths (like `/mods/itemspawner/6.2.4/ItemSpawner 6.2.4.rmod`) are
/// resolved against `https://www.raftmodding.com`, percent-encoded via `url::Url`,
/// and given `?ignoreVirusScan=true` so RaftModding serves the binary directly
/// instead of its HTTP 300 warning interstitial.
pub fn resolve_download_url(raw: &str) -> Result<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("RaftModding version has no download URL");
    }
    let mut parsed = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        url::Url::parse(trimmed).with_context(|| format!("invalid download URL: {trimmed}"))?
    } else {
        let base = url::Url::parse(RM_BASE).expect("valid RM_BASE");
        base.join(trimmed)
            .with_context(|| format!("join RaftModding download URL: {trimmed}"))?
    };

    let is_rm_host = parsed
        .host_str()
        .is_some_and(|h| h.eq_ignore_ascii_case("raftmodding.com") || h.eq_ignore_ascii_case("www.raftmodding.com"));

    if is_rm_host {
        let has_flag = parsed
            .query_pairs()
            .any(|(k, _)| k.eq_ignore_ascii_case("ignoreVirusScan"));
        if !has_flag {
            parsed
                .query_pairs_mut()
                .append_pair("ignoreVirusScan", "true");
        }
    }

    Ok(parsed.to_string())
}

/// Extract a usable filename from a version's `downloadUrl` (e.g. `ItemSpawner 6.2.4.rmod`).
pub fn filename_from_download_url(raw: &str, fallback_slug: &str, version: &str) -> String {
    let base_part = raw.split('?').next().unwrap_or(raw);
    let last_seg = base_part.rsplit('/').next().unwrap_or("").trim();
    let decoded = url::form_urlencoded::parse(format!("f={last_seg}").as_bytes())
        .next()
        .map(|(_, v)| v.into_owned())
        .unwrap_or_else(|| last_seg.to_string());
    let sanitized = sanitize_filename::sanitize(&decoded);
    if !sanitized.is_empty() && sanitized.contains('.') {
        sanitized
    } else {
        let safe_slug = sanitize_filename::sanitize(fallback_slug);
        let safe_ver = sanitize_filename::sanitize(version);
        if safe_ver.is_empty() {
            format!("{safe_slug}.rmod")
        } else {
            format!("{safe_slug}_{safe_ver}.rmod")
        }
    }
}

fn build_http() -> Result<reqwest::Client> {
    let mut headers = HeaderMap::new();
    headers.insert(
        USER_AGENT,
        HeaderValue::from_str(&format!("{APP_NAME}/{APP_VERSION}"))?,
    );
    Ok(reqwest::Client::builder()
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(30))
        .read_timeout(Duration::from_secs(60))
        .build()?)
}

impl RaftModdingClient {
    pub fn new() -> Result<Self> {
        Ok(Self {
            http: build_http()?,
        })
    }

    pub async fn list_mods(&self) -> Result<Vec<RmMod>> {
        let url = format!("{RM_BASE}/api/v1/mods");
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .with_context(|| format!("GET {url}"))?;
        if !resp.status().is_success() {
            bail!("RaftModding list mods failed: {}", resp.status());
        }
        let mods: Vec<RmMod> = resp.json().await.context("decode RaftModding mod list")?;
        Ok(mods)
    }

    pub async fn get_mod(&self, slug: &str) -> Result<RmMod> {
        let trimmed = slug.trim();
        if trimmed.is_empty() {
            bail!("RaftModding mod slug is empty");
        }
        let url = format!("{RM_BASE}/api/v1/mods/{trimmed}");
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .with_context(|| format!("GET {url}"))?;
        if !resp.status().is_success() {
            bail!("RaftModding get mod `{trimmed}` failed: {}", resp.status());
        }
        let m: RmMod = resp
            .json()
            .await
            .with_context(|| format!("decode RaftModding mod `{trimmed}`"))?;
        Ok(m)
    }

    pub async fn fetch_mod_page_html(&self, slug: &str) -> Result<String> {
        let trimmed = slug.trim();
        if trimmed.is_empty() {
            bail!("RaftModding mod slug is empty");
        }
        let url = format!("{RM_BASE}/mods/{trimmed}");
        let resp = self
            .http
            .get(&url)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .with_context(|| format!("GET {url}"))?;
        if !resp.status().is_success() {
            bail!("RaftModding page `{trimmed}` failed: {}", resp.status());
        }
        let body = resp
            .text()
            .await
            .with_context(|| format!("read RaftModding page `{trimmed}`"))?;
        Ok(body)
    }

    pub async fn download_file(
        &self,
        raw_download_url: &str,
        dest: &Path,
        expected_sha256: Option<&str>,
        control: &TransferControl,
        on_progress: Arc<dyn Fn(u64, u64) + Send + Sync>,
    ) -> Result<()> {
        let url = resolve_download_url(raw_download_url)?;
        let max_attempts = 4u32;
        let mut last_err: Option<anyhow::Error> = None;

        for attempt in 0..max_attempts {
            if control.cancel.load(Ordering::Relaxed) {
                bail!(CANCELLED_MSG);
            }
            if control.pause.load(Ordering::Relaxed) {
                bail!(PAUSED_MSG);
            }
            if attempt > 0 {
                let wait = backoff_with_jitter(attempt - 1, 1000, 15_000);
                if !sleep_interruptible(wait, Some(&control.cancel), Some(&control.pause)).await {
                    if control.cancel.load(Ordering::Relaxed) {
                        bail!(CANCELLED_MSG);
                    }
                    bail!(PAUSED_MSG);
                }
            }
            let offset = std::fs::metadata(dest).map(|m| m.len()).unwrap_or(0);
            let prog_cb = on_progress.clone();
            let stream_cb: Arc<dyn Fn(u64, Option<u64>, u64) + Send + Sync> =
                Arc::new(move |done, total, _speed| {
                    prog_cb(done, total.unwrap_or(0));
                });
            match stream_url_to_file(
                &self.http,
                &url,
                dest,
                offset,
                None,
                Some(control),
                Some(&stream_cb),
            )
            .await
            {
                Ok(()) => {
                    if let Some(expected) = expected_sha256.map(str::trim).filter(|s| !s.is_empty())
                    {
                        verify_sha256(dest, expected)?;
                    }
                    return Ok(());
                }
                Err(e) => {
                    let msg = e.to_string();
                    if msg == CANCELLED_MSG || msg == PAUSED_MSG {
                        return Err(e);
                    }
                    let retryable = is_retryable_transfer_err(&msg);
                    last_err = Some(e);
                    if !retryable {
                        break;
                    }
                }
            }
        }
        Err(last_err.unwrap_or_else(|| anyhow!("RaftModding download failed")))
    }
}

fn verify_sha256(path: &Path, expected_hex: &str) -> Result<()> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("read downloaded file for SHA-256 verification: {}", path.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let actual = hex::encode(hasher.finalize());
    if !actual.eq_ignore_ascii_case(expected_hex) {
        let _ = std::fs::remove_file(path);
        bail!(
            "SHA-256 mismatch for {}: expected {expected_hex}, got {actual}",
            path.display()
        );
    }
    Ok(())
}

/// Filter, sort, and paginate RaftModding mods locally.
pub fn filter_and_sort_mods<'a>(
    mods: &'a [RmMod],
    query: &str,
    sort: &str,
    category: Option<&str>,
    author: Option<&str>,
    offset: usize,
    count: usize,
) -> (Vec<&'a RmMod>, usize) {
    let q = query.trim().to_lowercase();
    let cat_filter = category
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase());
    let author_filter = author
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_lowercase());

    let mut matched: Vec<(&RmMod, u8)> = mods
        .iter()
        .filter_map(|m| {
            if let Some(ref cat) = cat_filter {
                if m.category.to_lowercase() != *cat {
                    return None;
                }
            }
            if let Some(ref auth) = author_filter {
                if m.author.to_lowercase() != *auth {
                    return None;
                }
            }
            if q.is_empty() {
                return Some((m, 0));
            }
            let title_l = m.title.to_lowercase();
            let id_l = m.id.to_lowercase();
            let author_l = m.author.to_lowercase();
            let desc_l = m.description.to_lowercase();
            let score = if title_l == q || id_l == q {
                4
            } else if title_l.starts_with(&q) || id_l.starts_with(&q) {
                3
            } else if title_l.contains(&q) || id_l.contains(&q) {
                2
            } else if author_l.contains(&q) || desc_l.contains(&q) {
                1
            } else {
                return None;
            };
            Some((m, score))
        })
        .collect();

    match sort {
        "updated" | "latest" | "newest" => {
            matched.sort_by(|(a, _), (b, _)| {
                b.latest_updated_at()
                    .cmp(a.latest_updated_at())
                    .then_with(|| b.total_downloads().cmp(&a.total_downloads()))
            });
        }
        "name" | "title" => {
            matched.sort_by(|(a, _), (b, _)| {
                a.title
                    .to_lowercase()
                    .cmp(&b.title.to_lowercase())
                    .then_with(|| a.id.cmp(&b.id))
            });
        }
        "relevance" if !q.is_empty() => {
            matched.sort_by(|(a, sa), (b, sb)| {
                sb.cmp(sa)
                    .then_with(|| b.total_downloads().cmp(&a.total_downloads()))
            });
        }
        _ => {
            // Default: downloads descending.
            matched.sort_by(|(a, _), (b, _)| {
                b.total_downloads()
                    .cmp(&a.total_downloads())
                    .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
            });
        }
    }

    let total = matched.len();
    let page = matched
        .into_iter()
        .skip(offset)
        .take(count)
        .map(|(m, _)| m)
        .collect();
    (page, total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_mods() -> Vec<RmMod> {
        let raw = r#"[
            {
                "id": "itemspawner",
                "title": "Item Spawner",
                "description": "Spawn any item in Raft.",
                "category": "utility",
                "author": "TeKGameR950",
                "bannerImageUrl": "https://i.imgur.com/81tKPri.png",
                "iconImageUrl": "https://i.imgur.com/5U3P6sp.png",
                "mod-versions": [
                    {
                        "id": 1988,
                        "modId": "itemspawner",
                        "version": "6.2.4",
                        "changelog": "Fixed for latest update",
                        "downloadUrl": "/mods/itemspawner/6.2.4/ItemSpawner 6.2.4.rmod",
                        "downloadCount": 44243,
                        "minRaftVersionId": 31,
                        "maxRaftVersionId": 31,
                        "definiteMaxRaftVersion": false,
                        "createdAt": "2026-03-10T18:37:08.551Z",
                        "updatedAt": "2026-11-30T01:39:22.307Z",
                        "fileHashSha256": "1a3ee72b410286be32cb7b3fa8f1f2c5bf81bb26e2b9982197937138b6570b9c"
                    },
                    {
                        "id": 1668,
                        "modId": "itemspawner",
                        "version": "6.2.2",
                        "changelog": "Old version",
                        "downloadUrl": "/mods/itemspawner/6.2.2/ItemSpawner 6.2.2.rmod",
                        "downloadCount": 1000,
                        "createdAt": "2025-01-01T00:00:00.000Z",
                        "updatedAt": "2025-01-02T00:00:00.000Z"
                    }
                ]
            },
            {
                "id": "furniture-mod",
                "title": "Furniture Mod",
                "description": "Adds decorative furniture.",
                "category": "content",
                "author": "Aidanamite",
                "bannerImageUrl": null,
                "iconImageUrl": "https://example.com/icon.png",
                "mod-versions": [
                    {
                        "id": 500,
                        "modId": "furniture-mod",
                        "version": "2.0.0",
                        "changelog": "",
                        "downloadUrl": "/mods/furniture-mod/2.0.0/FurnitureMod.rmod",
                        "downloadCount": 5000,
                        "createdAt": "2026-11-29T00:00:00.000Z",
                        "updatedAt": "2026-11-29T12:00:00.000Z"
                    }
                ]
            }
        ]"#;
        serde_json::from_str(raw).unwrap()
    }

    #[test]
    fn parses_raftmodding_json_and_computes_totals() {
        let mods = sample_mods();
        assert_eq!(mods.len(), 2);
        assert_eq!(mods[0].total_downloads(), 45243);
        assert_eq!(mods[0].latest_version().unwrap().version, "6.2.4");
        assert_eq!(
            mods[0].mod_url(),
            "https://www.raftmodding.com/mods/itemspawner"
        );
        // Falls back to icon when banner is null.
        assert_eq!(
            mods[1].picture_url().as_deref(),
            Some("https://example.com/icon.png")
        );
    }

    #[test]
    fn resolves_download_urls_with_encoding_and_virus_scan_flag() {
        let url = resolve_download_url("/mods/itemspawner/6.2.4/ItemSpawner 6.2.4.rmod").unwrap();
        assert_eq!(
            url,
            "https://www.raftmodding.com/mods/itemspawner/6.2.4/ItemSpawner%206.2.4.rmod?ignoreVirusScan=true"
        );

        let already =
            resolve_download_url("https://www.raftmodding.com/mods/a/1.0/a.rmod?ignoreVirusScan=true")
                .unwrap();
        assert_eq!(
            already,
            "https://www.raftmodding.com/mods/a/1.0/a.rmod?ignoreVirusScan=true"
        );

        let external =
            resolve_download_url("https://github.com/user/repo/releases/download/v1/Mod.cs")
                .unwrap();
        assert_eq!(
            external,
            "https://github.com/user/repo/releases/download/v1/Mod.cs"
        );
    }

    #[test]
    fn extracts_filename_from_download_url() {
        assert_eq!(
            filename_from_download_url("/mods/itemspawner/6.2.4/ItemSpawner 6.2.4.rmod", "itemspawner", "6.2.4"),
            "ItemSpawner 6.2.4.rmod"
        );
        assert_eq!(
            filename_from_download_url("/mods/a/1.0/Mod%20v1.rmod?ignoreVirusScan=true", "a", "1.0"),
            "Mod v1.rmod"
        );
    }

    #[test]
    fn filters_and_sorts_mods() {
        let mods = sample_mods();
        let (by_dl, total) = filter_and_sort_mods(&mods, "", "downloads", None, None, 0, 24);
        assert_eq!(total, 2);
        assert_eq!(by_dl[0].id, "itemspawner");

        let (by_cat, total) = filter_and_sort_mods(&mods, "", "downloads", Some("content"), None, 0, 24);
        assert_eq!(total, 1);
        assert_eq!(by_cat[0].id, "furniture-mod");

        let (by_author, total) =
            filter_and_sort_mods(&mods, "", "downloads", None, Some("aidanamite"), 0, 24);
        assert_eq!(total, 1);
        assert_eq!(by_author[0].id, "furniture-mod");

        let (by_query, total) = filter_and_sort_mods(&mods, "spawner", "relevance", None, None, 0, 24);
        assert_eq!(total, 1);
        assert_eq!(by_query[0].id, "itemspawner");
    }

    #[test]
    fn extracts_raftmodding_dependency_slugs_in_requirement_context() {
        let readme = r#"
# My Mod
Check out my other mod at https://www.raftmodding.com/mods/other-mod!

## Requirements
- Requires [Extra Settings API](https://www.raftmodding.com/mods/extra-settings-api)
- Also depends on https://raftmodding.com/mods/modutils/
- Self link: https://www.raftmodding.com/mods/my-mod

## Changelog
Unrelated mention of https://www.raftmodding.com/mods/unrelated-mod
"#;
        let deps = extract_raftmodding_mod_slugs_from_text(readme, "my-mod");
        assert_eq!(
            deps,
            vec!["extra-settings-api".to_string(), "modutils".to_string()]
        );
    }

    #[test]
    fn inspects_rmod_zip_for_modinfo_dependencies() {
        let dir = tempfile::tempdir().unwrap();
        let rmod_path = dir.path().join("MyMod.rmod");
        let file = std::fs::File::create(&rmod_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("modinfo.json", opts).unwrap();
        use std::io::Write;
        zip.write_all(
            br#"{
                "name": "MyMod",
                "description": "Requires https://www.raftmodding.com/mods/extra-settings-api",
                "dependencies": ["modutils", "my-mod"]
            }"#,
        )
        .unwrap();
        zip.finish().unwrap();

        let deps = inspect_rmod_dependencies(dir.path(), "my-mod");
        assert_eq!(
            deps,
            vec!["modutils".to_string(), "extra-settings-api".to_string()]
        );
    }
}

fn is_requirement_context_line(lower: &str) -> bool {
    lower.contains("require")
        || lower.contains("depend")
        || lower.contains("prerequisite")
        || lower.contains("must install")
        || lower.contains("must have")
        || lower.contains("needs ")
        || lower.contains("need ")
}

fn is_valid_rm_slug(slug: &str) -> bool {
    if slug.is_empty() || slug.len() > 120 {
        return false;
    }
    if matches!(
        slug,
        "create" | "search" | "browse" | "new" | "edit" | "api" | "categories" | "download"
    ) {
        return false;
    }
    slug.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn extract_mod_slugs_from_segment(segment: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = segment.to_ascii_lowercase();
    let needles = ["raftmodding.com/mods/", "href=\"/mods/", "href='/mods/"];
    for needle in needles {
        let mut start = 0usize;
        while let Some(rel) = lower[start..].find(needle) {
            let slug_start = start + rel + needle.len();
            let rest = &lower[slug_start..];
            let slug_end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                .unwrap_or(rest.len());
            let slug = &rest[..slug_end];
            // Ignore download file paths like `/mods/slug/1.0/File.rmod` (followed by `/<digit>`).
            let after = &rest[slug_end..];
            let is_versioned_file = after.starts_with('/')
                && after[1..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit());
            if !is_versioned_file && is_valid_rm_slug(slug) && !out.iter().any(|s| s == slug) {
                out.push(slug.to_string());
            }
            start = slug_start + slug_end;
        }
    }
    out
}

/// Extract RaftModding dependency slugs from markdown, plain text, or HTML
/// when referenced in a requirement/dependency line or section.
pub fn extract_raftmodding_mod_slugs_from_text(text: &str, self_slug: &str) -> Vec<String> {
    let self_lower = self_slug.trim().to_ascii_lowercase();
    let mut out = Vec::new();
    let mut in_req_section = false;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        let lower = line.to_ascii_lowercase();

        // Detect markdown/HTML headings to toggle requirement section context.
        let is_heading = line.starts_with('#')
            || lower.contains("<h1")
            || lower.contains("<h2")
            || lower.contains("<h3")
            || lower.contains("<h4");
        if is_heading {
            in_req_section = is_requirement_context_line(&lower);
        }

        if in_req_section || is_requirement_context_line(&lower) {
            for slug in extract_mod_slugs_from_segment(line) {
                if slug != self_lower && !out.iter().any(|s| s == &slug) {
                    out.push(slug);
                }
            }
        }
    }

    out
}

/// Inspect staged `.rmod` ZIP archive(s) in `staging_path` for `modinfo.json`
/// `dependencies` / `requiredMods` entries or requirement links in `description`.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn inspect_rmod_dependencies(staging_path: &Path, self_slug: &str) -> Vec<String> {
    let self_lower = self_slug.trim().to_ascii_lowercase();
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(staging_path) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_rmod = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("rmod"));
        if !is_rmod || !path.is_file() {
            continue;
        }
        let Ok(file) = std::fs::File::open(&path) else {
            continue;
        };
        let Ok(mut archive) = zip::ZipArchive::new(file) else {
            continue;
        };
        for i in 0..archive.len() {
            let Ok(zf) = archive.by_index(i) else {
                continue;
            };
            let name = zf.name().to_ascii_lowercase();
            if name != "modinfo.json" && !name.ends_with("/modinfo.json") {
                continue;
            }
            let mut raw = String::new();
            use std::io::Read;
            if zf.take(256 * 1024).read_to_string(&mut raw).is_err() {
                continue;
            }
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            for key in ["dependencies", "requiredMods", "required_mods"] {
                if let Some(arr) = val.get(key).and_then(|v| v.as_array()) {
                    for item in arr {
                        let raw_dep = item
                            .as_str()
                            .or_else(|| item.get("id").and_then(|v| v.as_str()))
                            .or_else(|| item.get("slug").and_then(|v| v.as_str()));
                        if let Some(dep) = raw_dep {
                            let slug = dep.trim().to_ascii_lowercase();
                            if is_valid_rm_slug(&slug)
                                && slug != self_lower
                                && !out.iter().any(|s| s == &slug)
                            {
                                out.push(slug);
                            }
                        }
                    }
                }
            }
            if let Some(desc) = val.get("description").and_then(|v| v.as_str()) {
                for slug in extract_raftmodding_mod_slugs_from_text(desc, self_slug) {
                    if !out.iter().any(|s| s == &slug) {
                        out.push(slug);
                    }
                }
            }
        }
    }
    out
}
