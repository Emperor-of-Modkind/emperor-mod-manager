//! Steam Workshop API client (`IPublishedFileService` + keyless `ISteamRemoteStorage`
//! + `ISteamUser/GetPlayerSummaries`) with desktop downloader and local ACF importer.

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod downloader;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod local_import;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Context, Result};
use reqwest::Client;
use serde::{Deserialize, Deserializer, Serialize};

use crate::rate_limit::RateLimitGate;

const STEAM_API_BASE: &str = "https://api.steampowered.com";
const PERSONA_CACHE_TTL: Duration = Duration::from_secs(3600);
const USER_AGENT: &str = "emperor-mod-manager/1.0";

/// Sort keys used by Emperor's catalog browse UI mapped to Steam's `EPublishedFileQueryType`.
pub fn query_type_for_sort(sort: &str, has_query: bool) -> u32 {
    match sort.trim().to_ascii_lowercase().as_str() {
        "downloads" | "subscriptions" => 9, // RankedByTotalUniqueSubscriptions
        "endorsements" | "votes" | "popular" => 0, // RankedByVote
        "trending" => 3,                    // RankedByTrend
        "updated" | "last_updated" => 21,   // RankedByLastUpdatedDate
        "created" | "newest" => 1,          // RankedByPublicationDate
        "relevance" => {
            if has_query {
                12 // RankedByTextSearch
            } else {
                9 // RankedByTotalUniqueSubscriptions
            }
        }
        _ => {
            if has_query {
                12
            } else {
                9
            }
        }
    }
}

/// Format a Unix timestamp as `YYYY-MM-DD` (UTC) for human-readable version display.
pub fn format_timestamp_version(ts: u64) -> Option<String> {
    if ts == 0 {
        return None;
    }
    chrono::DateTime::from_timestamp(ts as i64, 0).map(|dt| dt.format("%Y-%m-%d").to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteamWorkshopItem {
    pub published_file_id: u64,
    pub app_id: u32,
    pub title: String,
    pub short_description: Option<String>,
    pub description: Option<String>,
    pub preview_url: Option<String>,
    pub previews: Vec<String>,
    pub creator_steam_id: String,
    pub author: Option<String>,
    pub subscriptions: u64,
    pub favorited: u64,
    pub views: u64,
    pub file_size: u64,
    pub file_url: Option<String>,
    pub filename: Option<String>,
    pub time_created: u64,
    pub time_updated: u64,
    pub tags: Vec<String>,
    /// Required dependency publishedfileids (or child items for collections).
    pub children: Vec<u64>,
    pub is_collection: bool,
    pub workshop_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SteamWorkshopCollectionDetail {
    pub collection: SteamWorkshopItem,
    pub items: Vec<SteamWorkshopItem>,
    pub missing_ids: Vec<u64>,
}

#[derive(Debug, Clone)]
pub struct SteamWorkshopQueryOpts {
    pub app_id: u32,
    pub query: String,
    pub sort: String,
    pub tags_include: Vec<String>,
    pub tags_exclude: Vec<String>,
    pub collections_only: bool,
    pub page: u32,
    pub num_per_page: u32,
}

#[derive(Debug, Clone)]
pub struct SteamWorkshopQueryPage {
    pub items: Vec<SteamWorkshopItem>,
    pub total: u32,
}

#[derive(Clone)]
pub struct SteamWorkshopClient {
    http: Client,
    api_key: Option<String>,
    rate_limit: Option<Arc<RateLimitGate>>,
    persona_cache: Arc<Mutex<HashMap<String, (String, Instant)>>>,
}

impl SteamWorkshopClient {
    pub fn new(api_key: Option<String>, rate_limit: Option<Arc<RateLimitGate>>) -> Result<Self> {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(30))
            .build()
            .context("build Steam Workshop HTTP client")?;
        let cleaned_key = api_key
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());
        Ok(Self {
            http,
            api_key: cleaned_key,
            rate_limit,
            persona_cache: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn has_api_key(&self) -> bool {
        self.api_key.is_some()
    }

    /// Search/browse Steam Workshop items or collections via `IPublishedFileService/QueryFiles/v1/`.
    /// Requires a Steam Web API key.
    pub async fn query_files(&self, opts: &SteamWorkshopQueryOpts) -> Result<SteamWorkshopQueryPage> {
        let key = self
            .api_key
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("Steam Web API key required to browse Steam Workshop"))?;

        let trimmed_query = opts.query.trim();
        let query_type = query_type_for_sort(&opts.sort, !trimmed_query.is_empty());
        let filetype = if opts.collections_only { 2u32 } else { 0u32 };
        let page = opts.page.max(1);
        let num_per_page = opts.num_per_page.clamp(1, 100);

        let mut params: Vec<(String, String)> = vec![
            ("key".into(), key.to_string()),
            ("appid".into(), opts.app_id.to_string()),
            ("query_type".into(), query_type.to_string()),
            ("filetype".into(), filetype.to_string()),
            ("page".into(), page.to_string()),
            ("numperpage".into(), num_per_page.to_string()),
            ("return_details".into(), "true".into()),
            ("return_tags".into(), "true".into()),
            ("return_children".into(), "true".into()),
            ("return_short_description".into(), "true".into()),
            ("return_previews".into(), "true".into()),
            ("strip_description_bbcode".into(), "false".into()),
        ];

        if !trimmed_query.is_empty() {
            params.push(("search_text".into(), trimmed_query.to_string()));
        }
        for (idx, tag) in opts.tags_include.iter().enumerate() {
            let t = tag.trim();
            if !t.is_empty() {
                params.push((format!("requiredtags[{idx}]"), t.to_string()));
            }
        }
        for (idx, tag) in opts.tags_exclude.iter().enumerate() {
            let t = tag.trim();
            if !t.is_empty() {
                params.push((format!("excludedtags[{idx}]"), t.to_string()));
            }
        }

        let url = format!("{STEAM_API_BASE}/IPublishedFileService/QueryFiles/v1/");
        let resp = self
            .http
            .get(&url)
            .query(&params)
            .send()
            .await
            .context("Steam IPublishedFileService/QueryFiles request failed")?;

        if resp.status() == reqwest::StatusCode::TOO_MANY_REQUESTS {
            if let Some(gate) = &self.rate_limit {
                gate.record_throttle(Duration::from_secs(10), "Steam Workshop 429");
            }
            bail!("Steam Workshop API rate limited (HTTP 429). Please retry shortly.");
        }
        if resp.status() == reqwest::StatusCode::FORBIDDEN
            || resp.status() == reqwest::StatusCode::UNAUTHORIZED
        {
            bail!("Steam Web API key was rejected (HTTP {}). Check your key in Account Connections.", resp.status().as_u16());
        }
        if !resp.status().is_success() {
            bail!("Steam Workshop QueryFiles failed (HTTP {})", resp.status().as_u16());
        }

        let body: QueryFilesEnvelope = resp
            .json()
            .await
            .context("decode Steam QueryFiles JSON")?;

        let total = body.response.total;
        let mut items: Vec<SteamWorkshopItem> = body
            .response
            .publishedfiledetails
            .into_iter()
            .filter_map(|raw| raw.into_item(opts.app_id, opts.collections_only))
            .collect();

        // Batch-resolve creator SteamID64s to display names.
        let creator_ids: Vec<String> = items
            .iter()
            .map(|i| i.creator_steam_id.clone())
            .filter(|id| !id.is_empty() && id != "0")
            .collect();
        let names = self.resolve_persona_names(&creator_ids).await;
        for item in &mut items {
            if let Some(name) = names.get(&item.creator_steam_id) {
                item.author = Some(name.clone());
            }
        }

        Ok(SteamWorkshopQueryPage { items, total })
    }

    /// Lightweight check whether an App ID has any Steam Workshop items (requires API key).
    pub async fn has_workshop(&self, app_id: u32) -> Result<bool> {
        let key = match self.api_key.as_deref() {
            Some(k) => k,
            None => return Ok(false),
        };
        let url = format!("{STEAM_API_BASE}/IPublishedFileService/QueryFiles/v1/");
        let resp = self
            .http
            .get(&url)
            .query(&[
                ("key", key),
                ("appid", &app_id.to_string()),
                ("numperpage", "1"),
                ("return_details", "false"),
            ])
            .send()
            .await
            .context("Steam has_workshop request")?;
        if !resp.status().is_success() {
            return Ok(false);
        }
        let body: QueryFilesEnvelope = resp.json().await.context("decode Steam has_workshop")?;
        Ok(body.response.total > 0)
    }

    /// Keyless Steam Store title search returning `(app_id, name)` candidates.
    pub async fn search_store_app(&self, title: &str) -> Result<Vec<(u32, String)>> {
        let term = title.trim();
        if term.is_empty() {
            return Ok(Vec::new());
        }
        let resp = self
            .http
            .get("https://store.steampowered.com/api/storesearch/")
            .query(&[("term", term), ("l", "english"), ("cc", "US")])
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .context("Steam storesearch request")?;
        if !resp.status().is_success() {
            return Ok(Vec::new());
        }
        let raw = resp.text().await.context("read Steam storesearch body")?;
        Ok(parse_store_search_items(&raw))
    }

    /// Keyless check whether a Steam App ID supports Steam Workshop via Store `appdetails`
    /// (category ID 30 = "Steam Workshop"). Falls back to `has_workshop` when an API key is set.
    pub async fn app_has_workshop_keyless(&self, app_id: u32) -> Result<bool> {
        if app_id == 0 {
            return Ok(false);
        }
        let app_str = app_id.to_string();
        let resp = self
            .http
            .get("https://store.steampowered.com/api/appdetails")
            .query(&[("appids", app_str.as_str()), ("filters", "categories")])
            .timeout(Duration::from_secs(10))
            .send()
            .await;
        if let Ok(resp) = resp {
            if resp.status().is_success() {
                if let Ok(raw) = resp.text().await {
                    if let Some(has_ws) = parse_appdetails_has_workshop(&raw, app_id) {
                        return Ok(has_ws);
                    }
                }
            }
        }
        if self.has_api_key() {
            return self.has_workshop(app_id).await;
        }
        Ok(false)
    }

    /// Fetch details for one or more Workshop items.
    /// Uses keyless `ISteamRemoteStorage/GetPublishedFileDetails/v1/` (chunked by 100),
    /// and when an API key is configured, also enriches `children` (dependencies) and author names.
    pub async fn get_published_file_details(&self, ids: &[u64]) -> Result<Vec<SteamWorkshopItem>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let mut out = Vec::with_capacity(ids.len());

        // Prefer IPublishedFileService/GetDetails/v1 when API key is available because it returns
        // children (dependencies) and previews in one call; fall back to keyless GetPublishedFileDetails.
        if let Some(key) = self.api_key.as_deref() {
            let mut enriched_ok = true;
            for chunk in ids.chunks(100) {
                let mut params: Vec<(String, String)> = vec![
                    ("key".into(), key.to_string()),
                    ("includetags".into(), "true".into()),
                    ("includechildren".into(), "true".into()),
                    ("includeadditionalpreviews".into(), "true".into()),
                    ("short_description".into(), "false".into()),
                ];
                for (i, id) in chunk.iter().enumerate() {
                    params.push((format!("publishedfileids[{i}]"), id.to_string()));
                }
                let url = format!("{STEAM_API_BASE}/IPublishedFileService/GetDetails/v1/");
                match self.http.get(&url).query(&params).send().await {
                    Ok(resp) if resp.status().is_success() => {
                        match resp.json::<QueryFilesEnvelope>().await {
                            Ok(env) => {
                                for raw in env.response.publishedfiledetails {
                                    if let Some(item) = raw.into_item(0, false) {
                                        out.push(item);
                                    }
                                }
                            }
                            Err(_) => {
                                enriched_ok = false;
                                break;
                            }
                        }
                    }
                    _ => {
                        enriched_ok = false;
                        break;
                    }
                }
            }
            if !enriched_ok {
                out.clear();
            }
        }

        if out.is_empty() {
            for chunk in ids.chunks(100) {
                let mut form: Vec<(String, String)> = Vec::with_capacity(chunk.len() + 1);
                form.push(("itemcount".into(), chunk.len().to_string()));
                for (i, id) in chunk.iter().enumerate() {
                    form.push((format!("publishedfileids[{i}]"), id.to_string()));
                }
                let url = format!("{STEAM_API_BASE}/ISteamRemoteStorage/GetPublishedFileDetails/v1/");
                let resp = self
                    .http
                    .post(&url)
                    .form(&form)
                    .send()
                    .await
                    .context("Steam GetPublishedFileDetails request failed")?;
                if !resp.status().is_success() {
                    bail!(
                        "Steam GetPublishedFileDetails failed (HTTP {})",
                        resp.status().as_u16()
                    );
                }
                let env: QueryFilesEnvelope = resp
                    .json()
                    .await
                    .context("decode Steam GetPublishedFileDetails JSON")?;
                for raw in env.response.publishedfiledetails {
                    if let Some(item) = raw.into_item(0, false) {
                        out.push(item);
                    }
                }
            }
        }

        if self.api_key.is_some() && !out.is_empty() {
            let creator_ids: Vec<String> = out
                .iter()
                .map(|i| i.creator_steam_id.clone())
                .filter(|id| !id.is_empty() && id != "0")
                .collect();
            let names = self.resolve_persona_names(&creator_ids).await;
            for item in &mut out {
                if let Some(name) = names.get(&item.creator_steam_id) {
                    item.author = Some(name.clone());
                }
            }
        }

        Ok(out)
    }

    /// Fetch child `publishedfileid`s for one or more Steam Workshop collections (keyless).
    pub async fn get_collection_details(&self, collection_ids: &[u64]) -> Result<HashMap<u64, Vec<u64>>> {
        let mut out = HashMap::new();
        if collection_ids.is_empty() {
            return Ok(out);
        }
        for chunk in collection_ids.chunks(100) {
            let mut form: Vec<(String, String)> = Vec::with_capacity(chunk.len() + 1);
            form.push(("collectioncount".into(), chunk.len().to_string()));
            for (i, id) in chunk.iter().enumerate() {
                form.push((format!("publishedfileids[{i}]"), id.to_string()));
            }
            let url = format!("{STEAM_API_BASE}/ISteamRemoteStorage/GetCollectionDetails/v1/");
            let resp = self
                .http
                .post(&url)
                .form(&form)
                .send()
                .await
                .context("Steam GetCollectionDetails request failed")?;
            if !resp.status().is_success() {
                bail!(
                    "Steam GetCollectionDetails failed (HTTP {})",
                    resp.status().as_u16()
                );
            }
            let env: CollectionDetailsEnvelope = resp
                .json()
                .await
                .context("decode Steam GetCollectionDetails JSON")?;
            for entry in env.response.collectiondetails {
                if entry.result != 1 || entry.publishedfileid == 0 {
                    continue;
                }
                let child_ids: Vec<u64> = entry
                    .children
                    .into_iter()
                    .filter(|c| c.publishedfileid > 0 && c.filetype == 0)
                    .map(|c| c.publishedfileid)
                    .collect();
                out.insert(entry.publishedfileid, child_ids);
            }
        }
        Ok(out)
    }

    /// Fetch full metadata for a Steam Workshop collection and all of its child mod items.
    pub async fn get_collection_full(
        &self,
        collection_id: u64,
    ) -> Result<SteamWorkshopCollectionDetail> {
        let id_slice = [collection_id];
        let (coll_details, child_map) = tokio::try_join!(
            self.get_published_file_details(&id_slice),
            self.get_collection_details(&id_slice),
        )?;

        let mut collection = coll_details
            .into_iter()
            .next()
            .ok_or_else(|| anyhow::anyhow!("Steam Workshop collection {collection_id} not found"))?;
        collection.is_collection = true;

        let child_ids = child_map.get(&collection_id).cloned().unwrap_or_default();
        collection.children = child_ids.clone();

        let fetched = if child_ids.is_empty() {
            Vec::new()
        } else {
            self.get_published_file_details(&child_ids).await?
        };

        let fetched_map: HashMap<u64, SteamWorkshopItem> = fetched
            .into_iter()
            .map(|item| (item.published_file_id, item))
            .collect();

        let mut ordered_items = Vec::with_capacity(child_ids.len());
        let mut missing_ids = Vec::new();
        for id in &child_ids {
            if let Some(item) = fetched_map.get(id) {
                ordered_items.push(item.clone());
            } else {
                missing_ids.push(*id);
            }
        }

        Ok(SteamWorkshopCollectionDetail {
            collection,
            items: ordered_items,
            missing_ids,
        })
    }

    /// Resolve SteamID64s to display persona names using `ISteamUser/GetPlayerSummaries/v2/`.
    /// Returns an empty map when no Steam Web API key is configured.
    pub async fn resolve_persona_names(&self, steam_ids: &[String]) -> HashMap<String, String> {
        let mut result = HashMap::new();
        let Some(key) = self.api_key.as_deref() else {
            return result;
        };
        let now = Instant::now();
        let mut missing: Vec<String> = Vec::new();
        let mut seen = HashSet::new();

        if let Ok(cache) = self.persona_cache.lock() {
            for id in steam_ids {
                if id.is_empty() || !seen.insert(id.clone()) {
                    continue;
                }
                if let Some((name, exp)) = cache.get(id) {
                    if *exp > now {
                        result.insert(id.clone(), name.clone());
                        continue;
                    }
                }
                missing.push(id.clone());
            }
        } else {
            missing = steam_ids.to_vec();
        }

        if missing.is_empty() {
            return result;
        }

        for chunk in missing.chunks(100) {
            let joined = chunk.join(",");
            let url = format!("{STEAM_API_BASE}/ISteamUser/GetPlayerSummaries/v2/");
            let Ok(resp) = self
                .http
                .get(&url)
                .query(&[("key", key), ("steamids", joined.as_str())])
                .send()
                .await
            else {
                continue;
            };
            if !resp.status().is_success() {
                continue;
            }
            let Ok(env) = resp.json::<PlayerSummariesEnvelope>().await else {
                continue;
            };
            let expiry = Instant::now() + PERSONA_CACHE_TTL;
            if let Ok(mut cache) = self.persona_cache.lock() {
                for player in env.response.players {
                    if !player.steamid.is_empty() && !player.personaname.is_empty() {
                        cache.insert(player.steamid.clone(), (player.personaname.clone(), expiry));
                        result.insert(player.steamid, player.personaname);
                    }
                }
            }
        }
        result
    }
}

// ---------------------------------------------------------------------------
// Wire JSON deserialization types (Steam returns many integers as strings)
// ---------------------------------------------------------------------------

fn de_u64_flex<'de, D>(deserializer: D) -> std::result::Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Flex {
        Num(u64),
        Signed(i64),
        Str(String),
    }
    match Option::<Flex>::deserialize(deserializer)? {
        Some(Flex::Num(v)) => Ok(v),
        Some(Flex::Signed(v)) => Ok(v.max(0) as u64),
        Some(Flex::Str(s)) => Ok(s.trim().parse::<u64>().unwrap_or(0)),
        None => Ok(0),
    }
}

fn de_u32_flex<'de, D>(deserializer: D) -> std::result::Result<u32, D::Error>
where
    D: Deserializer<'de>,
{
    de_u64_flex(deserializer).map(|v| v.min(u32::MAX as u64) as u32)
}

#[derive(Debug, Deserialize)]
struct QueryFilesEnvelope {
    #[serde(default)]
    response: QueryFilesResponse,
}

#[derive(Debug, Default, Deserialize)]
struct QueryFilesResponse {
    #[serde(default, deserialize_with = "de_u32_flex")]
    total: u32,
    #[serde(default)]
    publishedfiledetails: Vec<RawPublishedFile>,
}

#[derive(Debug, Deserialize)]
struct RawTag {
    #[serde(default)]
    tag: String,
    #[serde(default)]
    display_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawChild {
    #[serde(default, deserialize_with = "de_u64_flex")]
    publishedfileid: u64,
    #[serde(default, deserialize_with = "de_u32_flex")]
    file_type: u32,
}

#[derive(Debug, Deserialize)]
struct RawPreview {
    #[serde(default)]
    url: Option<String>,
    #[serde(default, deserialize_with = "de_u32_flex")]
    preview_type: u32,
}

#[derive(Debug, Deserialize)]
struct RawPublishedFile {
    #[serde(default, deserialize_with = "de_u32_flex")]
    result: u32,
    #[serde(default, deserialize_with = "de_u64_flex")]
    publishedfileid: u64,
    #[serde(default, deserialize_with = "de_u32_flex")]
    consumer_app_id: u32,
    #[serde(default, deserialize_with = "de_u32_flex")]
    consumer_appid: u32,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    short_description: Option<String>,
    #[serde(default)]
    file_description: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    preview_url: Option<String>,
    #[serde(default)]
    previews: Vec<RawPreview>,
    #[serde(default)]
    creator: Option<String>,
    #[serde(default, deserialize_with = "de_u64_flex")]
    subscriptions: u64,
    #[serde(default, deserialize_with = "de_u64_flex")]
    lifetime_subscriptions: u64,
    #[serde(default, deserialize_with = "de_u64_flex")]
    favorited: u64,
    #[serde(default, deserialize_with = "de_u64_flex")]
    views: u64,
    #[serde(default, deserialize_with = "de_u64_flex")]
    file_size: u64,
    #[serde(default)]
    file_url: Option<String>,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default, deserialize_with = "de_u64_flex")]
    time_created: u64,
    #[serde(default, deserialize_with = "de_u64_flex")]
    time_updated: u64,
    #[serde(default, deserialize_with = "de_u32_flex")]
    file_type: u32,
    #[serde(default)]
    tags: Vec<RawTag>,
    #[serde(default)]
    children: Vec<RawChild>,
}

impl RawPublishedFile {
    fn into_item(self, fallback_app_id: u32, force_collection: bool) -> Option<SteamWorkshopItem> {
        if self.publishedfileid == 0 {
            return None;
        }
        // `result` is 1 on success (or 0 when omitted on some QueryFiles payloads).
        if self.result != 0 && self.result != 1 {
            return None;
        }
        let app_id = if self.consumer_app_id > 0 {
            self.consumer_app_id
        } else if self.consumer_appid > 0 {
            self.consumer_appid
        } else {
            fallback_app_id
        };
        let title = self
            .title
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("Workshop Item {}", self.publishedfileid));

        let description = self
            .file_description
            .or(self.description)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let short_description = self
            .short_description
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                description.as_deref().map(|d| {
                    let first_line = d.lines().find(|l| !l.trim().is_empty()).unwrap_or(d);
                    first_line.chars().take(220).collect::<String>()
                })
            });

        let preview_url = self
            .preview_url
            .map(|s| s.trim().to_string())
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"));

        let mut previews = Vec::new();
        if let Some(primary) = &preview_url {
            previews.push(primary.clone());
        }
        for p in self.previews {
            // preview_type 0 = image
            if p.preview_type == 0 {
                if let Some(u) = p.url.filter(|u| u.starts_with("http://") || u.starts_with("https://")) {
                    if !previews.contains(&u) {
                        previews.push(u);
                    }
                }
            }
        }

        let tags: Vec<String> = self
            .tags
            .into_iter()
            .filter_map(|t| {
                let s = t.display_name.unwrap_or(t.tag);
                let trimmed = s.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            })
            .collect();

        let children: Vec<u64> = self
            .children
            .into_iter()
            .filter(|c| c.publishedfileid > 0 && c.file_type == 0)
            .map(|c| c.publishedfileid)
            .collect();

        let file_url = self
            .file_url
            .map(|s| s.trim().to_string())
            .filter(|s| s.starts_with("http://") || s.starts_with("https://"));

        let filename = self
            .filename
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let subscriptions = self.subscriptions.max(self.lifetime_subscriptions);
        let is_collection = force_collection || self.file_type == 2;
        let workshop_url = format!(
            "https://steamcommunity.com/sharedfiles/filedetails/?id={}",
            self.publishedfileid
        );

        Some(SteamWorkshopItem {
            published_file_id: self.publishedfileid,
            app_id,
            title,
            short_description,
            description,
            preview_url,
            previews,
            creator_steam_id: self.creator.unwrap_or_default(),
            author: None,
            subscriptions,
            favorited: self.favorited,
            views: self.views,
            file_size: self.file_size,
            file_url,
            filename,
            time_created: self.time_created,
            time_updated: self.time_updated,
            tags,
            children,
            is_collection,
            workshop_url,
        })
    }
}

#[derive(Debug, Deserialize)]
struct CollectionDetailsEnvelope {
    #[serde(default)]
    response: CollectionDetailsResponse,
}

#[derive(Debug, Default, Deserialize)]
struct CollectionDetailsResponse {
    #[serde(default)]
    collectiondetails: Vec<RawCollectionDetail>,
}

#[derive(Debug, Deserialize)]
struct RawCollectionDetail {
    #[serde(default, deserialize_with = "de_u64_flex")]
    publishedfileid: u64,
    #[serde(default, deserialize_with = "de_u32_flex")]
    result: u32,
    #[serde(default)]
    children: Vec<RawCollectionChild>,
}

#[derive(Debug, Deserialize)]
struct RawCollectionChild {
    #[serde(default, deserialize_with = "de_u64_flex")]
    publishedfileid: u64,
    #[serde(default, deserialize_with = "de_u32_flex")]
    filetype: u32,
}

#[derive(Debug, Deserialize)]
struct PlayerSummariesEnvelope {
    #[serde(default)]
    response: PlayerSummariesResponse,
}

#[derive(Debug, Default, Deserialize)]
struct PlayerSummariesResponse {
    #[serde(default)]
    players: Vec<RawPlayerSummary>,
}

#[derive(Debug, Deserialize)]
struct RawPlayerSummary {
    #[serde(default)]
    steamid: String,
    #[serde(default)]
    personaname: String,
}

#[derive(Debug, Deserialize)]
struct StoreSearchResponse {
    #[serde(default)]
    items: Vec<StoreSearchItem>,
}

#[derive(Debug, Deserialize)]
struct StoreSearchItem {
    #[serde(default)]
    id: u32,
    #[serde(default)]
    name: String,
    #[serde(rename = "type", default)]
    item_type: String,
}

fn parse_store_search_items(raw: &str) -> Vec<(u32, String)> {
    let Ok(parsed) = serde_json::from_str::<StoreSearchResponse>(raw) else {
        return Vec::new();
    };
    parsed
        .items
        .into_iter()
        .filter(|it| {
            it.id > 0
                && !it.name.trim().is_empty()
                && (it.item_type.is_empty() || it.item_type.eq_ignore_ascii_case("app"))
        })
        .map(|it| (it.id, it.name))
        .collect()
}

/// Steam Store category ID 30 = "Steam Workshop".
const STEAM_WORKSHOP_CATEGORY_ID: u32 = 30;

fn parse_appdetails_has_workshop(raw: &str, app_id: u32) -> Option<bool> {
    let root: serde_json::Value = serde_json::from_str(raw).ok()?;
    let entry = root.get(&app_id.to_string())?;
    if !entry.get("success").and_then(|v| v.as_bool()).unwrap_or(false) {
        return None;
    }
    let data = entry.get("data")?;
    let cats = data.get("categories").and_then(|v| v.as_array());
    let has_ws = cats
        .map(|arr| {
            arr.iter().any(|c| {
                c.get("id")
                    .and_then(|v| v.as_u64())
                    .is_some_and(|id| id == STEAM_WORKSHOP_CATEGORY_ID as u64)
            })
        })
        .unwrap_or(false);
    Some(has_ws)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_sort_keys_to_query_types() {
        assert_eq!(query_type_for_sort("downloads", false), 9);
        assert_eq!(query_type_for_sort("endorsements", false), 0);
        assert_eq!(query_type_for_sort("trending", false), 3);
        assert_eq!(query_type_for_sort("updated", false), 21);
        assert_eq!(query_type_for_sort("created", false), 1);
        assert_eq!(query_type_for_sort("relevance", true), 12);
        assert_eq!(query_type_for_sort("relevance", false), 9);
    }

    #[test]
    fn parses_query_files_payload_with_string_and_numeric_ids() {
        let json = r#"{
            "response": {
                "total": 42,
                "publishedfiledetails": [
                    {
                        "result": 1,
                        "publishedfileid": "2009463077",
                        "consumer_appid": 294100,
                        "title": "Harmony",
                        "short_description": "Patching library for RimWorld",
                        "file_description": "[h1]Harmony[/h1]\nFull description",
                        "preview_url": "https://images.steamusercontent.com/ugc/harmony.png",
                        "creator": "76561198000000001",
                        "subscriptions": "1500000",
                        "favorited": 12000,
                        "views": "3000000",
                        "file_size": "512000",
                        "time_created": 1582000000,
                        "time_updated": "1732000000",
                        "tags": [{"tag": "1.5", "display_name": "1.5"}, {"tag": "Mod"}],
                        "children": [{"publishedfileid": "818773962", "file_type": 0}]
                    }
                ]
            }
        }"#;

        let env: QueryFilesEnvelope = serde_json::from_str(json).expect("parse QueryFiles");
        assert_eq!(env.response.total, 42);
        let item = env
            .response
            .publishedfiledetails
            .into_iter()
            .next()
            .unwrap()
            .into_item(294100, false)
            .unwrap();
        assert_eq!(item.published_file_id, 2009463077);
        assert_eq!(item.app_id, 294100);
        assert_eq!(item.title, "Harmony");
        assert_eq!(item.subscriptions, 1500000);
        assert_eq!(item.file_size, 512000);
        assert_eq!(item.time_updated, 1732000000);
        assert_eq!(item.tags, vec!["1.5", "Mod"]);
        assert_eq!(item.children, vec![818773962]);
        assert!(!item.is_collection);
    }

    #[test]
    fn parses_collection_details_payload() {
        let json = r#"{
            "response": {
                "result": 1,
                "collectiondetails": [
                    {
                        "publishedfileid": "3000000001",
                        "result": 1,
                        "children": [
                            {"publishedfileid": "2009463077", "filetype": 0},
                            {"publishedfileid": "818773962", "filetype": 0},
                            {"publishedfileid": "999", "filetype": 2}
                        ]
                    }
                ]
            }
        }"#;
        let env: CollectionDetailsEnvelope = serde_json::from_str(json).expect("parse collection");
        let entry = &env.response.collectiondetails[0];
        assert_eq!(entry.publishedfileid, 3000000001);
        let mods: Vec<u64> = entry
            .children
            .iter()
            .filter(|c| c.filetype == 0)
            .map(|c| c.publishedfileid)
            .collect();
        assert_eq!(mods, vec![2009463077, 818773962]);
    }

    #[test]
    fn formats_timestamp_version() {
        assert_eq!(format_timestamp_version(0), None);
        assert_eq!(
            format_timestamp_version(1700000000),
            Some("2023-11-14".to_string())
        );
    }

    #[test]
    fn parses_store_search_and_appdetails_workshop_category() {
        let search_json = r#"{
            "total": 2,
            "items": [
                {"type": "app", "id": 294100, "name": "RimWorld"},
                {"type": "sub", "id": 99999, "name": "RimWorld Bundle"}
            ]
        }"#;
        let items = parse_store_search_items(search_json);
        assert_eq!(items, vec![(294100, "RimWorld".to_string())]);

        let has_ws_json = r#"{
            "294100": {
                "success": true,
                "data": {
                    "categories": [
                        {"id": 2, "description": "Single-player"},
                        {"id": 30, "description": "Steam Workshop"}
                    ]
                }
            }
        }"#;
        assert_eq!(parse_appdetails_has_workshop(has_ws_json, 294100), Some(true));

        let no_ws_json = r#"{
            "12345": {
                "success": true,
                "data": {
                    "categories": [{"id": 2, "description": "Single-player"}]
                }
            }
        }"#;
        assert_eq!(parse_appdetails_has_workshop(no_ws_json, 12345), Some(false));
    }
}
