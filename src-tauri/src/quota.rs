use std::collections::{HashMap, HashSet};

use serde::Deserialize;
use serde::Serialize;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuotaRow {
    pub model_name: String,
    pub window: String,
    pub percent_remaining: i32,
    pub reset_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool_group: Option<String>,
    #[serde(default)]
    pub is_primary: bool,
    #[serde(default)]
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshFailure {
    Relogin(String),
    KeepSnapshot(String),
}

pub fn normalize_tier(raw_tier: &str) -> Option<String> {
    let lower_tier = raw_tier.trim().to_lowercase();
    if lower_tier.is_empty() {
        return None;
    }
    if lower_tier.contains("ultra") || lower_tier.contains("helium") {
        return Some("ULTRA".into());
    }
    if lower_tier.contains("free") || lower_tier.contains("starter") {
        return Some("FREE".into());
    }
    if lower_tier.contains("pro") || lower_tier.contains("premium") || lower_tier.contains("advanced") {
        return Some("PRO".into());
    }
    None
}

fn tier_rank(tier: Option<&str>) -> u8 {
    match tier.map(str::to_uppercase).as_deref() {
        Some("ULTRA") => 3,
        Some("PRO") => 2,
        Some("FREE") => 1,
        _ => 0,
    }
}

pub fn is_tier_downgrade(old_tier: Option<&str>, new_tier: Option<&str>) -> bool {
    let old_rank = tier_rank(old_tier);
    let new_rank = tier_rank(new_tier);
    old_rank >= 2 && new_rank < old_rank
}

pub fn classify_refresh_failure(status_code: Option<u16>, body_text: &str) -> RefreshFailure {
    let lower_body = body_text.to_lowercase();
    let needs_relogin = status_code == Some(401)
        || lower_body.contains("invalid_grant")
        || lower_body.contains("invalid_client")
        || lower_body.contains("unauthorized_client")
        || lower_body.contains("token expired")
        || lower_body.contains("expired");
    if needs_relogin {
        return RefreshFailure::Relogin(body_text.to_string());
    }
    RefreshFailure::KeepSnapshot(body_text.to_string())
}

#[derive(Debug, Deserialize)]
struct QuotaSummaryResponse {
    #[serde(default)]
    groups: Vec<QuotaSummaryGroup>,
}

#[derive(Debug, Deserialize)]
struct QuotaSummaryGroup {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    description: Option<String>,
    #[serde(default)]
    buckets: Vec<QuotaSummaryBucket>,
}

#[derive(Debug, Deserialize)]
struct QuotaSummaryBucket {
    #[serde(rename = "bucketId")]
    bucket_id: Option<String>,
    #[serde(alias = "refreshWindowLabel")]
    window: Option<String>,
    description: Option<String>,
    #[serde(rename = "remainingFraction")]
    remaining_fraction: Option<f64>,
    #[serde(rename = "resetTime")]
    reset_time: Option<String>,
    #[serde(default)]
    disabled: bool,
}

#[derive(Debug, Deserialize)]
struct TierPayload {
    id: Option<String>,
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LoadCodeAssistResponse {
    #[serde(rename = "currentTier")]
    current_tier: Option<TierPayload>,
    #[serde(rename = "paidTier")]
    paid_tier: Option<TierPayload>,
    #[serde(rename = "cloudaicompanionProject")]
    project_id: Option<serde_json::Value>,
}

fn raw_tier_label(tier: &TierPayload) -> Option<String> {
    tier.id
        .clone()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| tier.name.clone().filter(|value| !value.trim().is_empty()))
}

fn extract_project_id(value: Option<&serde_json::Value>) -> Option<String> {
    let raw = match value? {
        serde_json::Value::String(text) => Some(text.as_str()),
        serde_json::Value::Object(map) => map.get("id").and_then(|v| v.as_str()),
        _ => None,
    }?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub fn parse_load_code_assist(body_text: &str) -> (Option<String>, Option<String>) {
    let Ok(payload) = serde_json::from_str::<LoadCodeAssistResponse>(body_text) else {
        return (None, None);
    };
    let raw_tier = payload
        .paid_tier
        .as_ref()
        .and_then(raw_tier_label)
        .or_else(|| payload.current_tier.as_ref().and_then(raw_tier_label));
    let tier = raw_tier.as_deref().and_then(normalize_tier);
    let project_id = extract_project_id(payload.project_id.as_ref());
    (tier, project_id)
}

#[cfg(test)]
pub fn parse_tier_id(body_text: &str) -> Option<String> {
    parse_load_code_assist(body_text).0
}

fn normalize_window(window_text: &str, bucket_id: &str, description: &str) -> Option<String> {
    let window_lower = window_text.trim().to_lowercase();
    if !window_lower.is_empty() {
        if window_lower.contains("5h")
            || window_lower.contains("5-hour")
            || window_lower.contains("five hour")
        {
            return Some("5h".into());
        }
        if window_lower.contains("week") || window_lower.contains("7d") {
            return Some("weekly".into());
        }
        return None;
    }

    let bucket_lower = bucket_id.trim().to_lowercase();
    if bucket_lower.contains("5h") {
        return Some("5h".into());
    }
    if bucket_lower.contains("week") || bucket_lower.contains("7d") {
        return Some("weekly".into());
    }
    if bucket_lower.contains("daily") {
        return None;
    }

    let desc_lower = description.trim().to_lowercase();
    if desc_lower.contains("hour") {
        return Some("5h".into());
    }
    if desc_lower.contains("day") || desc_lower.contains("week") {
        return Some("weekly".into());
    }
    None
}

pub const ANTIGRAVITY_CLIENT_VERSION: &str = "2.37.0";
pub const ANTIGRAVITY_CLI_VERSION: &str = "1.5.23";
pub const ANTIGRAVITY_CLIENT_CL: &str = "1035033525";

pub fn parse_agy_version_json(body: &str) -> Option<String> {
    let parsed: serde_json::Value = serde_json::from_str(body).ok()?;
    let version = parsed.get("version")?.as_str()?.trim();
    if version.is_empty() {
        None
    } else {
        Some(version.to_string())
    }
}

pub fn antigravity_user_agent_for(cli_version: &str, os: &str, arch: &str) -> String {
    format!(
        "antigravity/cli/{cli_version} (aidev_client; os_type={os}; arch={arch}; cl={ANTIGRAVITY_CLIENT_CL}; auth_method=consumer)"
    )
}

pub fn antigravity_user_agent(cli_version: &str) -> String {
    let os = match std::env::consts::OS {
        "macos" => "darwin",
        "windows" => "windows",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        "x86" => "386",
        other => other,
    };
    let version = cli_version.trim();
    let effective_version = if version.is_empty() {
        ANTIGRAVITY_CLI_VERSION
    } else {
        version
    };
    antigravity_user_agent_for(effective_version, os, arch)
}

pub fn load_code_assist_body(version: &str) -> serde_json::Value {
    serde_json::json!({
        "metadata": {
            "ideName": "antigravity",
            "ideType": "ANTIGRAVITY",
            "ideVersion": version
        }
    })
}

fn project_request_body(project_id: Option<&str>) -> serde_json::Value {
    match project_id.map(str::trim).filter(|value| !value.is_empty()) {
        Some(project) => serde_json::json!({ "project": project }),
        None => serde_json::json!({}),
    }
}

pub fn fetch_available_models_body(project_id: Option<&str>) -> serde_json::Value {
    project_request_body(project_id)
}

pub fn retrieve_user_quota_summary_body(project_id: Option<&str>) -> serde_json::Value {
    project_request_body(project_id)
}

pub const QUOTA_SUMMARY_HOSTS: [&str; 3] = [
    "https://daily-cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary",
    "https://daily-cloudcode-pa.sandbox.googleapis.com/v1internal:retrieveUserQuotaSummary",
    "https://cloudcode-pa.googleapis.com/v1internal:retrieveUserQuotaSummary",
];

pub const TIER_HOSTS: [&str; 3] = [
    "https://daily-cloudcode-pa.googleapis.com/v1internal:loadCodeAssist",
    "https://daily-cloudcode-pa.sandbox.googleapis.com/v1internal:loadCodeAssist",
    "https://cloudcode-pa.googleapis.com/v1internal:loadCodeAssist",
];

pub const MODEL_CATALOG_HOSTS: [&str; 3] = [
    "https://daily-cloudcode-pa.googleapis.com/v1internal:fetchAvailableModels",
    "https://daily-cloudcode-pa.sandbox.googleapis.com/v1internal:fetchAvailableModels",
    "https://cloudcode-pa.googleapis.com/v1internal:fetchAvailableModels",
];

#[derive(Debug, Deserialize)]
struct CatalogResponse {
    #[serde(default)]
    models: HashMap<String, CatalogModel>,
    #[serde(rename = "defaultAgentModelId")]
    default_agent_model_id: Option<String>,
    #[serde(rename = "agentModelSorts", default)]
    agent_model_sorts: Vec<AgentModelSort>,
    #[serde(rename = "groupedModels", default)]
    grouped_models: HashMap<String, GroupedModel>,
}

#[derive(Debug, Deserialize)]
struct CatalogModel {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    #[serde(default)]
    recommended: bool,
    #[serde(default)]
    disabled: bool,
    #[serde(rename = "quotaInfo")]
    quota_info: Option<CatalogQuotaInfo>,
}

#[derive(Debug, Deserialize)]
struct CatalogQuotaInfo {
    #[serde(rename = "remainingFraction")]
    remaining_fraction: Option<f64>,
    #[serde(rename = "resetTime")]
    reset_time: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AgentModelSort {
    #[serde(default)]
    groups: Vec<AgentModelSortGroup>,
}

#[derive(Debug, Deserialize)]
struct AgentModelSortGroup {
    #[serde(rename = "modelIds", default)]
    model_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct GroupedModel {
    #[serde(rename = "displayName")]
    display_name: Option<String>,
    #[serde(rename = "supportedThinkingLevels", default)]
    supported_thinking_levels: Vec<ThinkingLevel>,
}

#[derive(Debug, Deserialize)]
struct ThinkingLevel {
    #[serde(rename = "thinkingSuffix")]
    thinking_suffix: Option<String>,
}

struct SummaryBucket {
    bucket_id: String,
    window_name: String,
    percent_remaining: i32,
    reset_at: String,
}

struct SummaryGroup {
    display_name: String,
    description: String,
    buckets: Vec<SummaryBucket>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PoolKind {
    Gemini,
    ThirdParty,
    Other,
}

impl PoolKind {
    fn from_model_id(model_id: &str) -> Self {
        let key = model_id.to_lowercase();
        if key.starts_with("claude") || key.starts_with("gpt") || key.starts_with("openai") {
            Self::ThirdParty
        } else if key.starts_with("gemini") {
            Self::Gemini
        } else {
            Self::Other
        }
    }

    fn from_display_name(display_name: &str) -> Self {
        let key = display_name.to_lowercase();
        if key.contains("claude") || key.contains("gpt") {
            Self::ThirdParty
        } else if key.contains("gemini") || key.contains("orchestrator") {
            Self::Gemini
        } else {
            Self::Other
        }
    }

    fn classify(model_id: &str, display_name: &str) -> Self {
        match Self::from_model_id(model_id) {
            Self::Other => Self::from_display_name(display_name),
            kind => kind,
        }
    }

    fn label(self) -> Option<&'static str> {
        match self {
            Self::Gemini => Some("Gemini"),
            Self::ThirdParty => Some("Claude & GPT"),
            Self::Other => None,
        }
    }
}

struct DiscoveredModel {
    canonical_id: String,
    display_name: String,
    pool_kind: PoolKind,
    variant_ids: Vec<String>,
}

/// Builds quota rows from dynamic model catalog & quota summary responses.
pub fn quota_rows_from_sources(
    models_body: Option<&str>,
    summary_body: &str,
) -> Result<Vec<QuotaRow>, String> {
    let groups = parse_summary_groups(summary_body)?;
    if let Some(models_body) = models_body {
        if let Ok(catalog) = serde_json::from_str::<CatalogResponse>(models_body) {
            let discovered = discover_catalog_models(&catalog, &groups);
            if !discovered.is_empty() {
                let mut rows = build_rows_for_models(&discovered, &groups, Some(&catalog));
                if !rows.is_empty() {
                    rows.extend(discover_locked_model_rows(&catalog));
                    return Ok(rows);
                }
            }
        }
    }

    let described_models = discover_models_from_descriptions(&groups);
    if !described_models.is_empty() {
        let rows = build_rows_for_models(&described_models, &groups, None);
        if !rows.is_empty() {
            return Ok(rows);
        }
    }

    Ok(group_quota_rows(&groups))
}

fn normalize_reset_time(raw: Option<&str>) -> String {
    let Some(trimmed) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return String::new();
    };
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(trimmed) {
        if parsed.timestamp() <= 0 {
            return String::new();
        }
    }
    trimmed.to_string()
}

fn catalog_quota_row(
    model: &DiscoveredModel,
    catalog: &CatalogResponse,
    is_primary: bool,
    now: chrono::DateTime<chrono::Utc>,
) -> Option<QuotaRow> {
    let qi = model
        .variant_ids
        .iter()
        .find_map(|id| catalog.models.get(id).and_then(|m| m.quota_info.as_ref()))?;
    let reset_at = normalize_reset_time(qi.reset_time.as_deref());
    if reset_at.is_empty() && qi.remaining_fraction.is_none() {
        return None;
    }
    let window = infer_window_from_reset_at(&reset_at, now);
    let percent_remaining = ((qi.remaining_fraction.unwrap_or(0.0) * 100.0).round() as i32)
        .clamp(0, 100);
    Some(QuotaRow {
        model_name: model.display_name.clone(),
        window,
        percent_remaining,
        reset_at,
        pool_group: model.pool_kind.label().map(str::to_string),
        is_primary,
        disabled: false,
    })
}

/// Builds quota rows purely from `fetchAvailableModels` when `retrieveUserQuotaSummary` is unavailable (e.g. 403).
pub fn quota_rows_from_catalog_only(models_body: &str) -> Result<Vec<QuotaRow>, String> {
    let catalog: CatalogResponse =
        serde_json::from_str(models_body).map_err(|error| error.to_string())?;
    let discovered = discover_catalog_models(&catalog, &[]);
    let primary_names = choose_primary_models(&discovered);
    let now = chrono::Utc::now();
    let mut rows = Vec::new();

    for model in &discovered {
        if let Some(row) = catalog_quota_row(
            model,
            &catalog,
            primary_names.contains(&model.display_name),
            now,
        ) {
            rows.push(row);
        }
    }

    rows.extend(discover_locked_model_rows(&catalog));
    if rows.is_empty() {
        return Err("Không đọc được danh sách model khả dụng.".into());
    }
    Ok(rows)
}

fn infer_window_from_reset_at(reset_at: &str, now: chrono::DateTime<chrono::Utc>) -> String {
    if let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(reset_at) {
        let delta = parsed.with_timezone(&chrono::Utc) - now;
        if delta > chrono::Duration::hours(12) {
            return "weekly".into();
        }
    }
    "5h".into()
}

fn parse_summary_groups(body_text: &str) -> Result<Vec<SummaryGroup>, String> {
    let summary: QuotaSummaryResponse =
        serde_json::from_str(body_text).map_err(|error| error.to_string())?;
    let mut groups = Vec::new();
    for group in summary.groups {
        let mut buckets = Vec::new();
        for bucket in group.buckets {
            if bucket.disabled {
                continue;
            }
            let bucket_id = bucket.bucket_id.unwrap_or_default();
            let description = bucket.description.unwrap_or_default();
            let Some(window_name) = normalize_window(
                bucket.window.as_deref().unwrap_or(""),
                &bucket_id,
                &description,
            ) else {
                continue;
            };
            let reset_at = normalize_reset_time(bucket.reset_time.as_deref());
            // Skip completely empty buckets; allow missing/epoch-0 resetTime (when 100%) or missing remainingFraction (proto3 0.0).
            if bucket.remaining_fraction.is_none() && reset_at.is_empty() {
                continue;
            }
            let remaining_fraction = bucket.remaining_fraction.unwrap_or(0.0);
            buckets.push(SummaryBucket {
                bucket_id,
                window_name,
                percent_remaining: ((remaining_fraction * 100.0).round() as i32).clamp(0, 100),
                reset_at,
            });
        }
        groups.push(SummaryGroup {
            display_name: group.display_name.unwrap_or_default(),
            description: group.description.unwrap_or_default(),
            buckets,
        });
    }
    Ok(groups)
}

fn is_internal_model_id(model_id: &str) -> bool {
    let lower = model_id.trim().to_lowercase();
    lower.is_empty()
        || lower.starts_with("tab_")
        || lower.starts_with("chat_")
        || lower.ends_with("-sonar")
        || lower.ends_with("-tiered")
}

fn is_model_disabled(catalog: &CatalogResponse, model_id: &str) -> bool {
    let lower = model_id.trim().to_lowercase();
    if lower.ends_with("-disabled") {
        return true;
    }
    catalog
        .models
        .get(model_id)
        .is_some_and(|model| model.disabled)
}

fn build_variant_to_group_map(catalog: &CatalogResponse) -> HashMap<String, (String, String)> {
    let mut variant_map = HashMap::new();
    for (group_key, group) in &catalog.grouped_models {
        let group_name = group
            .display_name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(group_key.as_str())
            .to_string();
        for level in &group.supported_thinking_levels {
            if let Some(suffix) = level
                .thinking_suffix
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                let variant_id = format!("{group_key}-{suffix}");
                variant_map.insert(variant_id, (group_key.clone(), group_name.clone()));
            }
        }
        let prefix = format!("{group_key}-");
        for model_id in catalog.models.keys() {
            if model_id.starts_with(&prefix)
                && !is_internal_model_id(model_id)
                && !is_model_disabled(catalog, model_id)
            {
                variant_map
                    .entry(model_id.clone())
                    .or_insert_with(|| (group_key.clone(), group_name.clone()));
            }
        }
    }
    variant_map
}

fn strip_thinking_suffix(display_name: &str) -> Option<&str> {
    for suffix in [
        " (High)",
        " (Medium)",
        " (Low)",
        " (XHigh)",
        " (Extra High)",
        " (Max)",
        " (Minimal)",
    ] {
        if let Some(base) = display_name.strip_suffix(suffix) {
            return Some(base.trim());
        }
    }
    None
}

fn collapse_orchestrator_display_name(display_name: &str) -> Option<&'static str> {
    let trimmed = display_name.trim();
    if trimmed.starts_with("Orchestrator (") && trimmed.ends_with(')') {
        Some("Orchestrator")
    } else {
        None
    }
}

fn resolve_catalog_id_and_name<'a>(
    model_id: &'a str,
    catalog: &'a CatalogResponse,
    variant_map: &'a HashMap<String, (String, String)>,
) -> Option<(&'a str, &'a str)> {
    if let Some((group_key, group_name)) = variant_map.get(model_id) {
        return Some((group_key.as_str(), group_name.as_str()));
    }
    let raw_name = catalog
        .models
        .get(model_id)
        .and_then(|m| m.display_name.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    Some((model_id, raw_name))
}

fn model_sort_key(model_id: &str, model: &CatalogModel) -> (u8, std::cmp::Reverse<(u32, u32)>, u8, String) {
    let lower = model_id.to_lowercase();
    let family_rank = if lower.starts_with("gemini") {
        0
    } else if lower.starts_with("claude") {
        1
    } else if lower.starts_with("gpt") {
        2
    } else {
        3
    };
    let mut major = 0u32;
    let mut minor = 0u32;
    for part in lower.split(['-', '_']) {
        if let Some((a, b)) = part.split_once('.') {
            if let (Ok(ma), Ok(mi)) = (a.parse::<u32>(), b.parse::<u32>()) {
                major = ma;
                minor = mi;
                break;
            }
        } else if let Ok(ma) = part.parse::<u32>() {
            if ma < 20 {
                major = ma;
                break;
            }
        }
    }
    let rec_rank = if model.recommended { 0 } else { 1 };
    (family_rank, std::cmp::Reverse((major, minor)), rec_rank, lower)
}

fn sorted_enabled_catalog_ids(catalog: &CatalogResponse) -> Vec<String> {
    let mut candidates: Vec<(&String, &CatalogModel)> = catalog
        .models
        .iter()
        .filter(|(id, model)| {
            !is_internal_model_id(id)
                && !is_model_disabled(catalog, id)
                && model
                    .display_name
                    .as_deref()
                    .is_some_and(|name| !name.trim().is_empty())
        })
        .collect();
    candidates.sort_by(|(id_a, m_a), (id_b, m_b)| {
        model_sort_key(id_a, m_a).cmp(&model_sort_key(id_b, m_b))
    });
    candidates.into_iter().map(|(id, _)| id.clone()).collect()
}

fn discover_catalog_models(
    catalog: &CatalogResponse,
    summary_groups: &[SummaryGroup],
) -> Vec<DiscoveredModel> {
    let variant_map = build_variant_to_group_map(catalog);
    let mut ordered_ids: Vec<String> = Vec::new();
    let mut seen_raw_ids = HashSet::new();

    if !catalog.agent_model_sorts.is_empty() {
        if let Some(default_id) = catalog
            .default_agent_model_id
            .as_deref()
            .map(str::trim)
            .filter(|id| {
                !id.is_empty() && !is_internal_model_id(id) && !is_model_disabled(catalog, id)
            })
        {
            if seen_raw_ids.insert(default_id.to_string()) {
                ordered_ids.push(default_id.to_string());
            }
        }
        for sort in &catalog.agent_model_sorts {
            for group in &sort.groups {
                for model_id in &group.model_ids {
                    if !is_internal_model_id(model_id)
                        && !is_model_disabled(catalog, model_id)
                        && seen_raw_ids.insert(model_id.clone())
                    {
                        ordered_ids.push(model_id.clone());
                    }
                }
            }
        }
    }

    let mut represented_pools: HashSet<PoolKind> = ordered_ids
        .iter()
        .filter_map(|id| {
            resolve_catalog_id_and_name(id, catalog, &variant_map)
                .map(|(canonical, name)| PoolKind::classify(canonical, name))
        })
        .filter(|pool| *pool != PoolKind::Other)
        .collect();

    let locked_names: HashSet<String> = discover_locked_model_rows(catalog)
        .into_iter()
        .map(|row| row.model_name.to_lowercase())
        .collect();

    let mut described_additions: Vec<DiscoveredModel> = Vec::new();
    let mut pools_filled_by_descriptions = HashSet::new();
    for model in discover_models_from_descriptions(summary_groups) {
        if model.pool_kind != PoolKind::Other
            && !represented_pools.contains(&model.pool_kind)
            && !locked_names.contains(&model.display_name.to_lowercase())
        {
            pools_filled_by_descriptions.insert(model.pool_kind);
            described_additions.push(model);
        }
    }
    represented_pools.extend(pools_filled_by_descriptions);

    let has_sort_entries = !ordered_ids.is_empty();
    let fallback_ids = sorted_enabled_catalog_ids(catalog);
    for model_id in fallback_ids {
        let pool = resolve_catalog_id_and_name(&model_id, catalog, &variant_map)
            .map(|(canonical, name)| PoolKind::classify(canonical, name))
            .unwrap_or(PoolKind::Other);
        let allow_other = !has_sort_entries && represented_pools.is_empty();
        let should_add = (pool != PoolKind::Other || allow_other) && !represented_pools.contains(&pool);
        if should_add && seen_raw_ids.insert(model_id.clone()) {
            ordered_ids.push(model_id);
        }
    }

    // Count occurrences of stripped base display names & Orchestrator variants so variants collapse cleanly.
    let mut base_name_counts: HashMap<String, usize> = HashMap::new();
    let mut orchestrator_count = 0usize;
    for id in &ordered_ids {
        if !variant_map.contains_key(id) {
            if let Some(name) = catalog.models.get(id).and_then(|m| m.display_name.as_deref()) {
                let trimmed = name.trim();
                if collapse_orchestrator_display_name(trimmed).is_some() {
                    orchestrator_count += 1;
                } else if let Some(base) = strip_thinking_suffix(trimmed) {
                    *base_name_counts.entry(base.to_lowercase()).or_insert(0) += 1;
                }
            }
        }
    }

    let mut discovered: Vec<DiscoveredModel> = Vec::new();
    let mut seen_keys: HashMap<String, usize> = HashMap::new();

    for model_id in ordered_ids {
        let (canonical_id, display_name) = if let Some((group_key, group_name)) = variant_map.get(&model_id) {
            (group_key.clone(), group_name.clone())
        } else {
            let Some(raw_name) = catalog
                .models
                .get(&model_id)
                .and_then(|m| m.display_name.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            if let Some(orch_name) = (orchestrator_count > 1)
                .then(|| collapse_orchestrator_display_name(raw_name))
                .flatten()
            {
                ("orchestrator".to_string(), orch_name.to_string())
            } else if let Some(base) = strip_thinking_suffix(raw_name)
                .filter(|b| base_name_counts.get(&b.to_lowercase()).copied().unwrap_or(0) > 1)
            {
                (base.to_lowercase().replace(' ', "-"), base.to_string())
            } else {
                (model_id.clone(), raw_name.to_string())
            }
        };

        let dedupe_key = display_name.to_lowercase();
        if let Some(&idx) = seen_keys.get(&dedupe_key) {
            discovered[idx].variant_ids.push(model_id);
        } else {
            seen_keys.insert(dedupe_key, discovered.len());
            let pool_kind = PoolKind::classify(&canonical_id, &display_name);
            discovered.push(DiscoveredModel {
                canonical_id,
                display_name,
                pool_kind,
                variant_ids: vec![model_id],
            });
        }
    }

    for model in described_additions {
        let dedupe_key = model.display_name.to_lowercase();
        if !seen_keys.contains_key(&dedupe_key) {
            seen_keys.insert(dedupe_key, discovered.len());
            discovered.push(model);
        }
    }

    discovered
}

fn discover_locked_model_rows(catalog: &CatalogResponse) -> Vec<QuotaRow> {
    let mut locked: Vec<(String, String)> = catalog
        .models
        .iter()
        .filter(|(id, _)| !is_internal_model_id(id) && is_model_disabled(catalog, id))
        .filter_map(|(id, model)| {
            model
                .display_name
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(|name| (id.clone(), name.to_string()))
        })
        .collect();
    locked.sort_by(|a, b| a.1.cmp(&b.1));

    let mut seen = HashSet::new();
    let mut rows = Vec::new();
    for (_id, display_name) in locked {
        if !seen.insert(display_name.to_lowercase()) {
            continue;
        }
        rows.push(QuotaRow {
            model_name: display_name,
            window: "locked".into(),
            percent_remaining: 0,
            reset_at: String::new(),
            pool_group: Some("Paid Pro".into()),
            is_primary: false,
            disabled: true,
        });
    }
    rows
}

fn discover_models_from_descriptions(groups: &[SummaryGroup]) -> Vec<DiscoveredModel> {
    let mut discovered = Vec::new();
    let mut seen = HashSet::new();
    for group in groups {
        let Some((_, rest)) = group.description.split_once(':') else {
            continue;
        };
        let lower_desc = group.description.to_lowercase();
        if !lower_desc.contains("models within this group") {
            continue;
        }
        let group_pool = PoolKind::from_display_name(&group.display_name);
        let items: Vec<&str> = rest
            .split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .collect();
        let orchestrator_count = items
            .iter()
            .filter(|item| collapse_orchestrator_display_name(item).is_some())
            .count();
        for item in items {
            let name = if orchestrator_count > 1 {
                collapse_orchestrator_display_name(item).unwrap_or(item)
            } else {
                item
            };
            if seen.insert(name.to_lowercase()) {
                let canonical_id = name.to_lowercase().replace(' ', "-");
                let pool_kind = match PoolKind::from_display_name(name) {
                    PoolKind::Other => group_pool,
                    kind => kind,
                };
                discovered.push(DiscoveredModel {
                    canonical_id,
                    display_name: name.to_string(),
                    pool_kind,
                    variant_ids: Vec::new(),
                });
            }
        }
    }
    discovered
}

fn find_matching_buckets<'a>(
    model: &DiscoveredModel,
    groups: &'a [SummaryGroup],
) -> Vec<&'a SummaryBucket> {
    // 1. Check per-model buckets (e.g. cloudcode-pa "All Models" fallback).
    for group in groups {
        let model_buckets: Vec<&SummaryBucket> = group
            .buckets
            .iter()
            .filter(|bucket| {
                let bid = bucket.bucket_id.to_lowercase();
                bid == model.canonical_id.to_lowercase()
                    || model.variant_ids.iter().any(|v| v.to_lowercase() == bid)
                    || bid.starts_with(&format!("{}-", model.canonical_id.to_lowercase()))
            })
            .collect();
        if !model_buckets.is_empty() {
            return model_buckets;
        }
    }

    // 2. Otherwise match by shared pool group, preferring explicit non-empty family matches before generic fallback groups.
    if let Some(group) = groups
        .iter()
        .find(|group| group_match_priority(model, group) == 2)
        .or_else(|| {
            groups
                .iter()
                .find(|group| group_match_priority(model, group) == 1)
        })
    {
        return group.buckets.iter().collect();
    }

    Vec::new()
}

fn choose_primary_models(models: &[DiscoveredModel]) -> HashSet<String> {
    let mut selected = HashSet::new();
    let mut gemini_count = 0usize;
    let mut third_party_count = 0usize;

    for model in models {
        match model.pool_kind {
            PoolKind::Gemini if gemini_count < 2 => {
                selected.insert(model.display_name.clone());
                gemini_count += 1;
            }
            PoolKind::ThirdParty if third_party_count < 2 => {
                selected.insert(model.display_name.clone());
                third_party_count += 1;
            }
            _ => {}
        }
    }

    for model in models {
        if selected.len() >= 4 {
            break;
        }
        selected.insert(model.display_name.clone());
    }

    selected
}

fn build_rows_for_models(
    models: &[DiscoveredModel],
    groups: &[SummaryGroup],
    catalog: Option<&CatalogResponse>,
) -> Vec<QuotaRow> {
    let primary_names = choose_primary_models(models);
    let now = chrono::Utc::now();
    let mut quota_rows = Vec::new();
    for model in models {
        let is_primary = primary_names.contains(&model.display_name);
        let buckets = find_matching_buckets(model, groups);
        if buckets.is_empty() {
            if let Some(cat) = catalog {
                if let Some(row) = catalog_quota_row(model, cat, is_primary, now) {
                    quota_rows.push(row);
                }
            }
            continue;
        }
        let mut seen_windows = HashSet::new();
        let pool_group = model.pool_kind.label().map(str::to_string);
        for bucket in buckets {
            if !seen_windows.insert(bucket.window_name.as_str()) {
                continue;
            }
            quota_rows.push(QuotaRow {
                model_name: model.display_name.clone(),
                window: bucket.window_name.clone(),
                percent_remaining: bucket.percent_remaining,
                reset_at: bucket.reset_at.clone(),
                pool_group: pool_group.clone(),
                is_primary,
                disabled: false,
            });
        }
    }
    quota_rows
}

fn group_match_priority(model: &DiscoveredModel, group: &SummaryGroup) -> u8 {
    if group.buckets.is_empty() {
        return 0;
    }
    let group_key = group.display_name.to_lowercase();
    match model.pool_kind {
        PoolKind::ThirdParty => {
            if group_key.contains("claude") || group_key.contains("gpt") || group_key.contains("3p") {
                2
            } else {
                0
            }
        }
        PoolKind::Gemini => {
            if group_key.contains("gemini") {
                2
            } else if !group_key.contains("claude")
                && !group_key.contains("gpt")
                && !group_key.contains("3p")
            {
                1
            } else {
                0
            }
        }
        PoolKind::Other => 0,
    }
}

fn group_quota_rows(groups: &[SummaryGroup]) -> Vec<QuotaRow> {
    let mut quota_rows = Vec::new();
    for group in groups {
        let model_name = if group.display_name.trim().is_empty() {
            "Model".to_string()
        } else {
            group.display_name.clone()
        };
        let pool_group = PoolKind::from_display_name(&model_name)
            .label()
            .map(str::to_string);
        for bucket in &group.buckets {
            quota_rows.push(QuotaRow {
                model_name: model_name.clone(),
                window: bucket.window_name.clone(),
                percent_remaining: bucket.percent_remaining,
                reset_at: bucket.reset_at.clone(),
                pool_group: pool_group.clone(),
                is_primary: true,
                disabled: false,
            });
        }
    }
    quota_rows
}

pub fn has_critical_quota(quota_rows: &[QuotaRow]) -> bool {
    let rows_5h: Vec<&QuotaRow> = quota_rows
        .iter()
        .filter(|row| !row.disabled && row.window == "5h")
        .collect();
    if rows_5h.is_empty() {
        return false;
    }
    rows_5h.iter().all(|row| row.percent_remaining <= 5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_code_requests_identify_as_antigravity() {
        let user_agent = antigravity_user_agent_for(ANTIGRAVITY_CLI_VERSION, "darwin", "arm64");
        assert_eq!(
            user_agent,
            "antigravity/cli/1.5.23 (aidev_client; os_type=darwin; arch=arm64; cl=1035033525; auth_method=consumer)"
        );
        assert!(antigravity_user_agent(ANTIGRAVITY_CLI_VERSION).starts_with("antigravity/cli/1.5.23 (aidev_client; "));

        let lca_body = load_code_assist_body("2.37.0");
        assert_eq!(lca_body["metadata"]["ideName"], "antigravity");
        assert_eq!(lca_body["metadata"]["ideType"], "ANTIGRAVITY");
        assert_eq!(lca_body["metadata"]["ideVersion"], "2.37.0");

        assert_eq!(
            retrieve_user_quota_summary_body(Some("proj-1")),
            serde_json::json!({"project": "proj-1"})
        );
        assert_eq!(
            retrieve_user_quota_summary_body(None),
            serde_json::json!({})
        );
    }

    #[test]
    fn paid_tier_overrides_the_active_free_tier() {
        let body = r#"{
          "currentTier": {"id": "free-tier", "name": "Antigravity"},
          "paidTier": {"id": "g1-pro-tier", "name": "Google AI Pro"}
        }"#;
        assert_eq!(parse_tier_id(body).as_deref(), Some("PRO"));
        let free_only = r#"{"currentTier": {"id": "free-tier", "name": "Antigravity"}}"#;
        assert_eq!(parse_tier_id(free_only).as_deref(), Some("FREE"));
    }

    #[test]
    fn tier_and_quota_rows_follow_the_spec() {
        assert_eq!(normalize_tier("g1-pro-tier").as_deref(), Some("PRO"));
        assert_eq!(normalize_tier("g1-ultra-tier").as_deref(), Some("ULTRA"));
        assert_eq!(normalize_tier("free-tier").as_deref(), Some("FREE"));
        assert_eq!(normalize_tier("standard-tier"), None);

        let body = r#"{
          "groups": [{
            "displayName": "Gemini",
            "buckets": [
              {"bucketId": "gemini-5h", "window": "5h", "remainingFraction": 0.985, "resetTime": "2026-10-09T12:00:00Z", "displayName": "Gemini 3 Flash"},
              {"bucketId": "claude-weekly", "window": "weekly", "remainingFraction": 0.08, "resetTime": "2026-10-16T12:00:00Z", "displayName": "Claude Sonnet 4.6"},
              {"bucketId": "other", "window": "daily", "remainingFraction": 1, "resetTime": "2026-10-10T12:00:00Z"}
            ]
          }]
        }"#;
        let rows = quota_rows_from_sources(None, body).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].percent_remaining, 99);
        assert_eq!(rows[0].window, "5h");
        assert_eq!(rows[1].window, "weekly");
        assert_eq!(rows[1].percent_remaining, 8);
    }

    #[test]
    fn model_rows_use_catalog_names_and_shared_group_quota() {
        let summary = r#"{
          "groups": [
            {"displayName": "Gemini Models", "buckets": [
              {"bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.87, "resetTime": "2026-10-15T07:00:00Z", "displayName": "Weekly Limit Remaining"},
              {"bucketId": "gemini-5h", "window": "5h", "remainingFraction": 1, "resetTime": "2026-10-09T21:30:00Z", "displayName": "Five Hour Limit Remaining"}
            ]},
            {"displayName": "Claude and GPT models", "buckets": [
              {"bucketId": "claude-weekly", "window": "weekly", "remainingFraction": 0.49, "resetTime": "2026-10-15T07:00:00Z", "displayName": "Weekly Limit Remaining"},
              {"bucketId": "claude-5h", "window": "5h", "remainingFraction": 1, "resetTime": "2026-10-09T21:40:00Z", "displayName": "Five Hour Limit Remaining"}
            ]}
          ]
        }"#;
        let models = r#"{
          "models": {
            "gemini-3.8-flash-low": {"displayName": "Gemini 3.8 Flash (Low)"},
            "gemini-3.1-flash-image": {"displayName": "Gemini 3.1 Flash Image"},
            "gemini-3-flash": {"displayName": "Gemini 3 Flash"},
            "gemini-pro-agent": {"displayName": "Gemini 3.1 Pro (High)"},
            "claude-sonnet-4-6": {"displayName": "Claude Sonnet 4.6 (Thinking)"}
          }
        }"#;
        let rows = quota_rows_from_sources(Some(models), summary).unwrap();
        let five_hour: Vec<_> = rows
            .iter()
            .filter(|row| row.window == "5h")
            .map(|row| (row.model_name.as_str(), row.percent_remaining, row.reset_at.as_str()))
            .collect();
        assert!(five_hour.contains(&("Gemini 3.8 Flash (Low)", 100, "2026-10-09T21:30:00Z")));
        assert!(five_hour.contains(&("Gemini 3.1 Flash Image", 100, "2026-10-09T21:30:00Z")));
        assert!(five_hour.contains(&("Gemini 3 Flash", 100, "2026-10-09T21:30:00Z")));
        assert!(five_hour.contains(&("Gemini 3.1 Pro (High)", 100, "2026-10-09T21:30:00Z")));
        assert!(five_hour.contains(&("Claude Sonnet 4.6 (Thinking)", 100, "2026-10-09T21:40:00Z")));

        let weekly: Vec<_> = rows
            .iter()
            .filter(|row| row.window == "weekly")
            .map(|row| (row.model_name.as_str(), row.percent_remaining))
            .collect();
        assert!(weekly.contains(&("Gemini 3.8 Flash (Low)", 87)));
        assert!(weekly.contains(&("Claude Sonnet 4.6 (Thinking)", 49)));
    }

    #[test]
    fn dynamic_catalog_deduplicates_grouped_models_filters_internals_and_picks_balanced_primary() {
        let summary = r#"{
          "groups": [
            {
              "displayName": "Gemini Models",
              "description": "Models within this group: Gemini 4 Hydrogen, Gemini 3.8 Flash",
              "buckets": [
                {"bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.51, "resetTime": "2026-12-05T16:29:59Z"},
                {"bucketId": "gemini-5h", "window": "5h", "remainingFraction": 0.75, "resetTime": "2026-11-30T16:53:25Z"}
              ]
            },
            {
              "displayName": "Claude and GPT models",
              "description": "Models within this group: Claude Sonnet 4.6, Claude Opus 4.6, GPT-OSS 120B",
              "buckets": [
                {"bucketId": "3p-weekly", "window": "weekly", "remainingFraction": 0.90, "resetTime": "2026-12-07T12:30:26Z"},
                {"bucketId": "3p-5h", "window": "5h", "remainingFraction": 1.0, "resetTime": "2026-11-30T17:30:26Z"}
              ]
            }
          ]
        }"#;
        let models = r#"{
          "defaultAgentModelId": "gemini-4-hydrogen-high",
          "agentModelSorts": [{
            "displayName": "Recommended",
            "groups": [{
              "modelIds": [
                "gemini-4-hydrogen-high",
                "gemini-4-hydrogen-medium",
                "gemini-3.8-flash-high",
                "gemini-3.8-flash-medium",
                "gemini-3.8-flash-low",
                "claude-sonnet-4-6",
                "claude-opus-4-6-thinking",
                "gpt-oss-120b-medium"
              ]
            }]
          }],
          "groupedModels": {
            "gemini-4-hydrogen": {
              "displayName": "Gemini 4 Hydrogen",
              "supportedThinkingLevels": [
                {"thinkingSuffix": "medium"},
                {"thinkingSuffix": "high"}
              ]
            },
            "gemini-3.8-flash": {
              "displayName": "Gemini 3.8 Flash",
              "supportedThinkingLevels": [
                {"thinkingSuffix": "low"},
                {"thinkingSuffix": "medium"},
                {"thinkingSuffix": "high"}
              ]
            }
          },
          "models": {
            "tab_jump_flash_lite_preview": {},
            "chat_20706": {},
            "gemini-4-hydrogen-sonar": {},
            "gemini-4-hydrogen-high": {"displayName": "Gemini 4 Hydrogen (High)"},
            "gemini-4-hydrogen-medium": {"displayName": "Gemini 4 Hydrogen (Medium)"},
            "gemini-3.8-flash-high": {"displayName": "Gemini 3.8 Flash (High)"},
            "gemini-3.8-flash-medium": {"displayName": "Gemini 3.8 Flash (Medium)"},
            "gemini-3.8-flash-low": {"displayName": "Gemini 3.8 Flash (Low)"},
            "claude-sonnet-4-6": {"displayName": "Claude Sonnet 4.6 (Thinking)"},
            "claude-opus-4-6-thinking": {"displayName": "Claude Opus 4.6 (Thinking)"},
            "gpt-oss-120b-medium": {"displayName": "GPT-OSS 120B (Medium)"}
          }
        }"#;

        let rows = quota_rows_from_sources(Some(models), summary).unwrap();
        let rows_5h: Vec<_> = rows.iter().filter(|r| r.window == "5h").collect();
        let names_5h: Vec<&str> = rows_5h.iter().map(|r| r.model_name.as_str()).collect();
        assert_eq!(
            names_5h,
            vec![
                "Gemini 4 Hydrogen",
                "Gemini 3.8 Flash",
                "Claude Sonnet 4.6 (Thinking)",
                "Claude Opus 4.6 (Thinking)",
                "GPT-OSS 120B (Medium)",
            ]
        );
        assert_eq!(rows_5h[0].pool_group.as_deref(), Some("Gemini"));
        assert_eq!(rows_5h[2].pool_group.as_deref(), Some("Claude & GPT"));
        assert_eq!(rows_5h[0].percent_remaining, 75);
        assert_eq!(rows_5h[4].percent_remaining, 100);

        let primary_5h: Vec<&str> = rows_5h
            .iter()
            .filter(|r| r.is_primary)
            .map(|r| r.model_name.as_str())
            .collect();
        assert_eq!(
            primary_5h,
            vec![
                "Gemini 4 Hydrogen",
                "Gemini 3.8 Flash",
                "Claude Sonnet 4.6 (Thinking)",
                "Claude Opus 4.6 (Thinking)",
            ]
        );
    }

    #[test]
    fn cloudcode_pa_fallback_infers_5h_window_from_description() {
        let summary = r#"{
          "groups": [{
            "displayName": "All Models",
            "buckets": [
              {
                "bucketId": "gemini-3.8-flash-high",
                "displayName": "Gemini 3.8 Flash (High)",
                "resetTime": "2026-11-30T17:26:32Z",
                "description": "Quota resets in 4 hours, 59 minutes.",
                "remainingFraction": 0.92
              },
              {
                "bucketId": "claude-sonnet-4-6",
                "displayName": "Claude Sonnet 4.6 (Thinking)",
                "resetTime": "2026-11-30T17:26:32Z",
                "description": "Quota resets in 4 hours, 59 minutes.",
                "remainingFraction": 0.80
              }
            ]
          }]
        }"#;
        let models = r#"{
          "agentModelSorts": [{
            "groups": [{
              "modelIds": ["gemini-3.8-flash-high", "claude-sonnet-4-6"]
            }]
          }],
          "models": {
            "gemini-3.8-flash-high": {"displayName": "Gemini 3.8 Flash (High)"},
            "claude-sonnet-4-6": {"displayName": "Claude Sonnet 4.6 (Thinking)"}
          }
        }"#;

        let rows = quota_rows_from_sources(Some(models), summary).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].window, "5h");
        assert_eq!(rows[0].percent_remaining, 92);
        assert_eq!(rows[1].window, "5h");
        assert_eq!(rows[1].percent_remaining, 80);
    }

    #[test]
    fn parse_load_code_assist_extracts_tier_and_project() {
        let body = r#"{
          "currentTier": {"id": "free-tier", "name": "Antigravity"},
          "paidTier": {"id": "g1-pro-tier", "name": "Google AI Pro"},
          "cloudaicompanionProject": "aicode-consumers"
        }"#;
        let (tier, project) = parse_load_code_assist(body);
        assert_eq!(tier.as_deref(), Some("PRO"));
        assert_eq!(project.as_deref(), Some("aicode-consumers"));
        assert_eq!(
            fetch_available_models_body(project.as_deref()),
            serde_json::json!({"project": "aicode-consumers"})
        );
        assert_eq!(fetch_available_models_body(None), serde_json::json!({}));
    }

    #[test]
    fn disabled_models_in_agent_sorts_do_not_hide_enabled_catalog_models() {
        let summary = r#"{
          "groups": [
            {
              "displayName": "Gemini Models",
              "buckets": [
                {"bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.43, "resetTime": "2026-12-05T16:29:59Z"},
                {"bucketId": "gemini-5h", "window": "5h", "remainingFraction": 0.80, "resetTime": "2026-12-01T07:08:23Z"}
              ]
            },
            {
              "displayName": "Claude and GPT models",
              "buckets": [
                {"bucketId": "3p-weekly", "window": "weekly", "remainingFraction": 1, "resetTime": "2026-12-08T02:18:34Z"},
                {"bucketId": "3p-5h", "window": "5h", "remainingFraction": 1, "resetTime": "2026-12-01T07:18:34Z"}
              ]
            }
          ]
        }"#;
        let models = r#"{
          "agentModelSorts": [{
            "displayName": "Recommended",
            "groups": [{
              "modelIds": ["claude-opus-5-5-disabled", "claude-sonnet-5-5-disabled"]
            }]
          }],
          "models": {
            "claude-opus-5-5-disabled": {"displayName": "Claude Opus 5.5", "disabled": true, "recommended": true},
            "claude-sonnet-5-5-disabled": {"displayName": "Claude Sonnet 5.5", "disabled": true, "recommended": true},
            "claude-opus-4-6-thinking": {"displayName": "Claude Opus 4.6 (Thinking)", "recommended": true, "quotaInfo": {"remainingFraction": 1, "resetTime": "2026-12-01T07:18:34Z"}},
            "claude-sonnet-4-6": {"displayName": "Claude Sonnet 4.6 (Thinking)", "recommended": true, "quotaInfo": {"remainingFraction": 1, "resetTime": "2026-12-01T07:18:34Z"}},
            "gpt-oss-120b-medium": {"displayName": "GPT-OSS 120B (Medium)", "recommended": true, "quotaInfo": {"remainingFraction": 1, "resetTime": "2026-12-01T07:18:34Z"}},
            "gemini-3.8-flash-high": {"displayName": "Gemini 3.8 Flash (High)", "recommended": true, "quotaInfo": {"remainingFraction": 0.80, "resetTime": "2026-12-01T07:08:23Z"}},
            "gemini-3.8-flash-medium": {"displayName": "Gemini 3.8 Flash (Medium)", "recommended": true, "quotaInfo": {"remainingFraction": 0.80, "resetTime": "2026-12-01T07:08:23Z"}},
            "gemini-3.8-flash-low": {"displayName": "Gemini 3.8 Flash (Low)", "recommended": true, "quotaInfo": {"remainingFraction": 0.80, "resetTime": "2026-12-01T07:08:23Z"}},
            "gemini-4-hydrogen-sonar": {"recommended": true, "quotaInfo": {"remainingFraction": 0.80, "resetTime": "2026-12-01T07:08:23Z"}}
          }
        }"#;

        let rows = quota_rows_from_sources(Some(models), summary).unwrap();
        let active_5h: Vec<_> = rows
            .iter()
            .filter(|r| !r.disabled && r.window == "5h")
            .collect();
        let active_names: Vec<&str> = active_5h.iter().map(|r| r.model_name.as_str()).collect();
        assert!(active_names.contains(&"Gemini 3.8 Flash"));
        assert!(active_names.contains(&"Claude Opus 4.6 (Thinking)"));
        assert!(active_names.contains(&"Claude Sonnet 4.6 (Thinking)"));
        assert!(active_names.contains(&"GPT-OSS 120B (Medium)"));
        assert!(!active_names.contains(&"Claude Opus 5.5"));
        assert!(!active_names.contains(&"Claude Sonnet 5.5"));

        let gemini_5h = active_5h.iter().find(|r| r.model_name == "Gemini 3.8 Flash").unwrap();
        assert_eq!(gemini_5h.percent_remaining, 80);

        let locked_names: Vec<&str> = rows
            .iter()
            .filter(|r| r.disabled)
            .map(|r| r.model_name.as_str())
            .collect();
        assert!(locked_names.contains(&"Claude Opus 5.5"));
        assert!(locked_names.contains(&"Claude Sonnet 5.5"));
    }

    #[test]
    fn proto3_omitted_zero_fraction_and_missing_summary_fallback_to_catalog_quota() {
        let summary_zero = r#"{
          "groups": [{
            "displayName": "Gemini Models",
            "buckets": [
              {"bucketId": "gemini-5h", "window": "5h", "resetTime": "2026-12-01T07:08:23Z"}
            ]
          }]
        }"#;
        let models = r#"{
          "models": {
            "gemini-3.8-flash-high": {"displayName": "Gemini 3.8 Flash (High)", "recommended": true, "quotaInfo": {"resetTime": "2026-12-01T07:08:23Z"}},
            "claude-sonnet-4-6": {"displayName": "Claude Sonnet 4.6 (Thinking)", "recommended": true, "quotaInfo": {"remainingFraction": 1, "resetTime": "2026-12-08T02:18:42Z"}}
          }
        }"#;

        let rows_zero = quota_rows_from_sources(Some(models), summary_zero).unwrap();
        let gem = rows_zero.iter().find(|r| r.model_name == "Gemini 3.8 Flash (High)").unwrap();
        assert_eq!(gem.percent_remaining, 0);

        let rows_no_summary = quota_rows_from_catalog_only(models).unwrap();
        assert!(rows_no_summary.iter().any(|r| r.model_name == "Claude Sonnet 4.6 (Thinking)" && r.percent_remaining == 100));
    }

    #[test]
    fn summary_buckets_without_reset_time_and_missing_pool_groups_fall_back_to_catalog_quota() {
        let summary = r#"{
          "groups": [{
            "displayName": "Claude and GPT models",
            "buckets": [
              {"bucketId": "3p-weekly", "window": "weekly", "remainingFraction": 1},
              {"bucketId": "3p-5h", "window": "5h", "remainingFraction": 1}
            ]
          }]
        }"#;
        let models = r#"{
          "defaultAgentModelId": "claude-opus-5-5-low",
          "agentModelSorts": [{
            "displayName": "Recommended",
            "groups": [{
              "modelIds": ["claude-opus-5-5-low", "claude-opus-5-5-high", "claude-sonnet-5-5-medium"]
            }]
          }],
          "groupedModels": {
            "claude-opus-5-5": {
              "displayName": "Claude Opus 5.5",
              "supportedThinkingLevels": [{"thinkingSuffix": "low"}, {"thinkingSuffix": "high"}]
            },
            "claude-sonnet-5-5": {
              "displayName": "Claude Sonnet 5.5",
              "supportedThinkingLevels": [{"thinkingSuffix": "medium"}]
            }
          },
          "models": {
            "claude-opus-5-5-low": {"displayName": "Claude Opus 5.5 (Low)", "quotaInfo": {"remainingFraction": 1}},
            "claude-opus-5-5-high": {"displayName": "Claude Opus 5.5 (High)", "quotaInfo": {"remainingFraction": 1}},
            "claude-sonnet-5-5-medium": {"displayName": "Claude Sonnet 5.5 (Medium)", "quotaInfo": {"remainingFraction": 1}},
            "gemini-3.5-flash-lite": {"displayName": "Gemini 3.5 Flash Lite", "recommended": true, "quotaInfo": {"remainingFraction": 0.44048786, "resetTime": "2026-12-03T06:56:43Z"}},
            "gemini-3.1-flash-lite": {"displayName": "Gemini 3.1 Flash Lite", "recommended": true, "quotaInfo": {"remainingFraction": 0.44048786, "resetTime": "2026-12-03T06:56:43Z"}}
          }
        }"#;

        let rows = quota_rows_from_sources(Some(models), summary).unwrap();
        assert!(rows.iter().any(|r| r.model_name == "Claude Opus 5.5" && r.window == "5h" && r.percent_remaining == 100));
        assert!(rows.iter().any(|r| r.model_name == "Claude Opus 5.5" && r.window == "weekly" && r.percent_remaining == 100));
        assert!(rows.iter().any(|r| r.model_name == "Claude Sonnet 5.5" && r.window == "5h" && r.percent_remaining == 100));
        assert!(rows.iter().any(|r| r.model_name == "Gemini 3.5 Flash Lite" && r.percent_remaining == 44));
    }

    #[test]
    fn missing_catalog_labels_groups_instead_of_bucket_titles() {
        let summary = r#"{
          "groups": [
            {"displayName": "Gemini Models", "buckets": [
              {"bucketId": "gemini-5h", "window": "5h", "remainingFraction": 1, "resetTime": "2026-10-09T21:30:00Z", "displayName": "Five Hour Limit Remaining"}
            ]},
            {"displayName": "Claude and GPT models", "buckets": [
              {"bucketId": "claude-weekly", "window": "weekly", "remainingFraction": 0.49, "resetTime": "2026-10-15T07:00:00Z", "displayName": "Weekly Limit Remaining"}
            ]}
          ]
        }"#;
        let rows = quota_rows_from_sources(None, summary).unwrap();
        assert_eq!(rows[0].model_name, "Gemini Models");
        assert_eq!(rows[1].model_name, "Claude and GPT models");
        assert!(rows.iter().all(|row| !row.model_name.contains("Limit Remaining")));
    }

    #[test]
    fn refresh_failure_class_splits_relogin_from_snapshot() {
        assert!(matches!(
            classify_refresh_failure(Some(401), "nope"),
            RefreshFailure::Relogin(_)
        ));
        assert!(matches!(
            classify_refresh_failure(Some(400), "invalid_grant"),
            RefreshFailure::Relogin(_)
        ));
        assert!(matches!(
            classify_refresh_failure(Some(429), "too many"),
            RefreshFailure::KeepSnapshot(_)
        ));
        assert!(matches!(
            classify_refresh_failure(None, "connection reset"),
            RefreshFailure::KeepSnapshot(_)
        ));
    }

    #[test]
    fn test_account_has_critical_quota() {
        let rows_safe = vec![
            QuotaRow {
                model_name: "Gemini 3 Flash".into(),
                window: "5h".into(),
                percent_remaining: 6,
                reset_at: "2026-11-07T18:00:00Z".into(),
                ..Default::default()
            },
            QuotaRow {
                model_name: "Claude Sonnet 4.6".into(),
                window: "weekly".into(),
                percent_remaining: 2,
                reset_at: "2026-11-14T18:00:00Z".into(),
                ..Default::default()
            },
        ];
        assert!(!has_critical_quota(&rows_safe));

        // Mixed: 1 model 5h hết hạn mức (0%), nhưng 1 model 5h khác còn 50% -> KHÔNG cảnh báo
        let rows_mixed = vec![
            QuotaRow {
                model_name: "Gemini 3 Flash".into(),
                window: "5h".into(),
                percent_remaining: 0,
                reset_at: "2026-11-07T18:00:00Z".into(),
                ..Default::default()
            },
            QuotaRow {
                model_name: "Claude Sonnet 4.6".into(),
                window: "5h".into(),
                percent_remaining: 50,
                reset_at: "2026-11-07T18:00:00Z".into(),
                ..Default::default()
            },
        ];
        assert!(!has_critical_quota(&rows_mixed));

        // Critical: TẤT CẢ các model 5h đều <= 5% -> Có cảnh báo
        let rows_critical = vec![
            QuotaRow {
                model_name: "Gemini 3 Flash".into(),
                window: "5h".into(),
                percent_remaining: 5,
                reset_at: "2026-11-07T18:00:00Z".into(),
                ..Default::default()
            },
            QuotaRow {
                model_name: "Claude Sonnet 4.6".into(),
                window: "5h".into(),
                percent_remaining: 2,
                reset_at: "2026-11-07T18:00:00Z".into(),
                ..Default::default()
            },
        ];
        assert!(has_critical_quota(&rows_critical));
    }

    #[test]
    fn test_is_tier_downgrade() {
        assert!(is_tier_downgrade(Some("PRO"), Some("FREE")));
        assert!(is_tier_downgrade(Some("PRO"), None));
        assert!(is_tier_downgrade(Some("ULTRA"), Some("PRO")));
        assert!(is_tier_downgrade(Some("ULTRA"), Some("FREE")));

        assert!(!is_tier_downgrade(Some("FREE"), Some("PRO")));
        assert!(!is_tier_downgrade(Some("FREE"), Some("FREE")));
        assert!(!is_tier_downgrade(None, Some("FREE")));
        assert!(!is_tier_downgrade(Some("PRO"), Some("PRO")));
    }

    #[test]
    fn gemini_4_ide_catalog_and_both_windows_match_antigravity_ide() {
        let summary = r#"{
          "groups": [
            {
              "displayName": "Gemini Models",
              "description": "Models within this group: Gemini 4 Neon, Gemini 4 Carbon, Gemini 4 Hydrogen, Orchestrator (Neon), Orchestrator (Carbon), Orchestrator (Argon)",
              "buckets": [
                {"bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.854, "resetTime": "2026-12-11T02:04:12Z"},
                {"bucketId": "gemini-5h", "window": "5h", "remainingFraction": 0.483, "resetTime": "2026-12-04T07:04:12Z"}
              ]
            },
            {
              "displayName": "Claude and GPT models",
              "description": "Models within this group: Claude Opus 5.5, Claude Sonnet 5.5",
              "buckets": [
                {"bucketId": "3p-weekly", "window": "weekly", "remainingFraction": 1.0, "resetTime": "1970-01-01T00:00:00Z"},
                {"bucketId": "3p-5h", "window": "5h", "remainingFraction": 1.0, "resetTime": "1970-01-01T00:00:00Z"}
              ]
            }
          ]
        }"#;
        let models = r#"{
          "defaultAgentModelId": "gemini-4-neon-high",
          "agentModelSorts": [{
            "displayName": "Recommended",
            "groups": [{
              "modelIds": [
                "gemini-4-neon-high",
                "gemini-4-neon-xhigh",
                "gemini-4-neon-medium",
                "gemini-4-neon-low",
                "gemini-4-carbon-medium",
                "gemini-4-carbon-high",
                "gemini-4-carbon-low",
                "gemini-4-hydrogen-high",
                "gemini-4-hydrogen-xhigh",
                "gemini-4-hydrogen-medium",
                "gemini-4-hydrogen-low",
                "gemini-pro-orchestrator-neon",
                "gemini-pro-orchestrator",
                "gemini-pro-orchestrator-argon",
                "claude-opus-5-5-low",
                "claude-opus-5-5-medium",
                "claude-opus-5-5-high",
                "claude-sonnet-5-5-low",
                "claude-sonnet-5-5-medium",
                "claude-sonnet-5-5-high"
              ]
            }]
          }],
          "models": {
            "gemini-4-neon-high": {"displayName": "Gemini 4 Neon (High)"},
            "gemini-4-neon-xhigh": {"displayName": "Gemini 4 Neon (XHigh)"},
            "gemini-4-neon-medium": {"displayName": "Gemini 4 Neon (Medium)"},
            "gemini-4-neon-low": {"displayName": "Gemini 4 Neon (Low)"},
            "gemini-4-carbon-medium": {"displayName": "Gemini 4 Carbon (Medium)"},
            "gemini-4-carbon-high": {"displayName": "Gemini 4 Carbon (High)"},
            "gemini-4-carbon-low": {"displayName": "Gemini 4 Carbon (Low)"},
            "gemini-4-hydrogen-high": {"displayName": "Gemini 4 Hydrogen (High)"},
            "gemini-4-hydrogen-xhigh": {"displayName": "Gemini 4 Hydrogen (XHigh)"},
            "gemini-4-hydrogen-medium": {"displayName": "Gemini 4 Hydrogen (Medium)"},
            "gemini-4-hydrogen-low": {"displayName": "Gemini 4 Hydrogen (Low)"},
            "gemini-pro-orchestrator-neon": {"displayName": "Orchestrator (Neon)"},
            "gemini-pro-orchestrator": {"displayName": "Orchestrator (Carbon)"},
            "gemini-pro-orchestrator-argon": {"displayName": "Orchestrator (Argon)"},
            "claude-opus-5-5-low": {"displayName": "Claude Opus 5.5 (Low)"},
            "claude-opus-5-5-medium": {"displayName": "Claude Opus 5.5 (Medium)"},
            "claude-opus-5-5-high": {"displayName": "Claude Opus 5.5 (High)"},
            "claude-sonnet-5-5-low": {"displayName": "Claude Sonnet 5.5 (Low)"},
            "claude-sonnet-5-5-medium": {"displayName": "Claude Sonnet 5.5 (Medium)"},
            "claude-sonnet-5-5-high": {"displayName": "Claude Sonnet 5.5 (High)"},
            "gemini-3.5-flash-lite": {"displayName": "Gemini 3.5 Flash Lite"}
          }
        }"#;

        let rows = quota_rows_from_sources(Some(models), summary).unwrap();
        let expected_names = vec![
            "Gemini 4 Neon",
            "Gemini 4 Carbon",
            "Gemini 4 Hydrogen",
            "Orchestrator",
            "Claude Opus 5.5",
            "Claude Sonnet 5.5",
        ];

        for window in ["5h", "weekly"] {
            let win_rows: Vec<_> = rows.iter().filter(|r| r.window == window).collect();
            let names: Vec<&str> = win_rows.iter().map(|r| r.model_name.as_str()).collect();
            assert_eq!(names, expected_names, "mismatch for window {window}");

            let primary: Vec<&str> = win_rows
                .iter()
                .filter(|r| r.is_primary)
                .map(|r| r.model_name.as_str())
                .collect();
            assert_eq!(
                primary,
                vec![
                    "Gemini 4 Neon",
                    "Gemini 4 Carbon",
                    "Claude Opus 5.5",
                    "Claude Sonnet 5.5",
                ]
            );
        }

        let orch = rows
            .iter()
            .find(|r| r.model_name == "Orchestrator" && r.window == "weekly")
            .unwrap();
        assert_eq!(orch.pool_group.as_deref(), Some("Gemini"));
        assert_eq!(orch.percent_remaining, 85);

        let claude_weekly = rows
            .iter()
            .find(|r| r.model_name == "Claude Opus 5.5" && r.window == "weekly")
            .unwrap();
        assert_eq!(claude_weekly.reset_at, "");
    }

    #[test]
    fn partial_agent_sorts_prefers_summary_group_descriptions_over_legacy_catalog_models() {
        let summary = r#"{
          "groups": [
            {
              "displayName": "Gemini Models",
              "description": "Models within this group: Gemini 4 Neon, Gemini 4 Carbon, Gemini 4 Hydrogen, Orchestrator (Neon), Orchestrator (Carbon)",
              "buckets": [
                {"bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.72, "resetTime": "2026-12-11T02:04:12Z"},
                {"bucketId": "gemini-5h", "window": "5h", "remainingFraction": 0.64, "resetTime": "2026-12-04T07:04:12Z"}
              ]
            },
            {
              "displayName": "Claude and GPT models",
              "description": "Models within this group: Claude Opus 5.5, Claude Sonnet 5.5",
              "buckets": [
                {"bucketId": "3p-weekly", "window": "weekly", "remainingFraction": 1.0, "resetTime": "1970-01-01T00:00:00Z"},
                {"bucketId": "3p-5h", "window": "5h", "remainingFraction": 1.0, "resetTime": "1970-01-01T00:00:00Z"}
              ]
            }
          ]
        }"#;
        let models = r#"{
          "agentModelSorts": [{
            "displayName": "Recommended",
            "groups": [{
              "modelIds": ["claude-opus-5-5-medium", "claude-sonnet-5-5-medium"]
            }]
          }],
          "models": {
            "claude-opus-5-5-medium": {"displayName": "Claude Opus 5.5 (Medium)"},
            "claude-sonnet-5-5-medium": {"displayName": "Claude Sonnet 5.5 (Medium)"},
            "gemini-3.5-flash-lite": {"displayName": "Gemini 3.5 Flash Lite", "recommended": true}
          }
        }"#;

        let rows = quota_rows_from_sources(Some(models), summary).unwrap();
        for window in ["5h", "weekly"] {
            let names: Vec<&str> = rows
                .iter()
                .filter(|r| r.window == window)
                .map(|r| r.model_name.as_str())
                .collect();
            assert!(names.contains(&"Gemini 4 Neon"), "missing Gemini 4 Neon in {window}");
            assert!(names.contains(&"Gemini 4 Carbon"), "missing Gemini 4 Carbon in {window}");
            assert!(names.contains(&"Gemini 4 Hydrogen"), "missing Gemini 4 Hydrogen in {window}");
            assert!(names.contains(&"Orchestrator"), "missing Orchestrator in {window}");
            assert!(!names.contains(&"Gemini 3.5 Flash Lite"), "legacy model leaked in {window}");
        }
    }

    #[test]
    fn aicode_refresh_window_label_and_non_gemini_id_classification() {
        let summary = r#"{
          "groups": [
            {
              "displayName": "Gemini Models",
              "buckets": [
                {"bucketId": "gemini-weekly", "refreshWindowLabel": "weekly", "remainingFraction": 0.90, "resetTime": "2026-12-11T02:04:12Z"},
                {"bucketId": "gemini-5h", "refreshWindowLabel": "5h", "remainingFraction": 0.60, "resetTime": "2026-12-04T07:04:12Z"}
              ]
            }
          ]
        }"#;
        let models = r#"{
          "agentModelSorts": [{
            "groups": [{
              "modelIds": ["MODEL_PLACEHOLDER_M42"]
            }]
          }],
          "models": {
            "MODEL_PLACEHOLDER_M42": {"displayName": "Gemini 4 Neon (High)"}
          }
        }"#;

        let rows = quota_rows_from_sources(Some(models), summary).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().any(|r| r.model_name == "Gemini 4 Neon (High)" && r.window == "5h" && r.percent_remaining == 60 && r.pool_group.as_deref() == Some("Gemini")));
        assert!(rows.iter().any(|r| r.model_name == "Gemini 4 Neon (High)" && r.window == "weekly" && r.percent_remaining == 90 && r.pool_group.as_deref() == Some("Gemini")));
    }

    #[test]
    fn explicit_gemini_group_wins_over_earlier_empty_or_other_group_and_non_string_project_preserves_tier() {
        let summary = r#"{
          "groups": [
            {
              "displayName": "Other",
              "buckets": []
            },
            {
              "displayName": "Gemini Models",
              "buckets": [
                {"bucketId": "gemini-weekly", "window": "weekly", "remainingFraction": 0.77, "resetTime": "2026-12-11T02:04:12Z"},
                {"bucketId": "gemini-5h", "window": "5h", "remainingFraction": 0.66, "resetTime": "2026-12-04T07:04:12Z"}
              ]
            }
          ]
        }"#;
        let models = r#"{
          "agentModelSorts": [{
            "groups": [{
              "modelIds": ["gemini-4-neon-high"]
            }]
          }],
          "models": {
            "gemini-4-neon-high": {"displayName": "Gemini 4 Neon (High)"},
            "experimental-other-model": {"displayName": "Experimental Helper"}
          }
        }"#;

        let rows = quota_rows_from_sources(Some(models), summary).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().any(|r| r.model_name == "Gemini 4 Neon (High)" && r.window == "5h" && r.percent_remaining == 66));
        assert!(rows.iter().any(|r| r.model_name == "Gemini 4 Neon (High)" && r.window == "weekly" && r.percent_remaining == 77));

        let lca = r#"{
          "paidTier": {"id": "g1-pro-tier", "name": "Google AI Pro"},
          "cloudaicompanionProject": {"id": "obj-proj-1"}
        }"#;
        let (tier, project) = parse_load_code_assist(lca);
        assert_eq!(tier.as_deref(), Some("PRO"));
        assert_eq!(project.as_deref(), Some("obj-proj-1"));
    }

    #[test]
    fn parse_agy_version_json_reads_valid_version_and_rejects_invalid() {
        assert_eq!(
            parse_agy_version_json(r#"{"version":"1.6.0","installedAt":"2026-12-01"}"#),
            Some("1.6.0".to_string())
        );
        assert_eq!(
            parse_agy_version_json(r#"{"version":"  1.5.24  "}"#),
            Some("1.5.24".to_string())
        );
        assert_eq!(parse_agy_version_json(r#"{"version":"   "}"#), None);
        assert_eq!(parse_agy_version_json(r#"{"other":"1.5.24"}"#), None);
        assert_eq!(parse_agy_version_json("not json"), None);
    }

    #[test]
    fn antigravity_user_agent_uses_cli_version_when_provided_and_falls_back_when_empty() {
        let ua = antigravity_user_agent("1.6.9");
        assert!(ua.starts_with("antigravity/cli/1.6.9 "));
        let fallback_ua = antigravity_user_agent("   ");
        assert!(fallback_ua.starts_with(&format!("antigravity/cli/{ANTIGRAVITY_CLI_VERSION} ")));
    }
}
