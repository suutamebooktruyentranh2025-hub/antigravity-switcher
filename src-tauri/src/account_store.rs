use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
#[cfg(test)]
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
#[cfg(test)]
use std::path::Path;

use crate::quota::QuotaRow;

const DEFAULT_AUTO_CHECK_INTERVAL_MINUTES: u64 = 10;

/// Keep 10, 20, ..., 120. Anything else falls back to the 10-minute default.
pub fn normalize_auto_check_interval_minutes(minutes: u64) -> u64 {
    if (10..=120).contains(&minutes) && minutes.is_multiple_of(10) {
        minutes
    } else {
        DEFAULT_AUTO_CHECK_INTERVAL_MINUTES
    }
}

pub fn token_fingerprint(refresh_token: &str) -> String {
    let digest = Sha256::digest(refresh_token.as_bytes());
    const HEX: &[u8; 16] = b"0123456789abcdef";
    digest
        .iter()
        .flat_map(|byte| [HEX[(byte >> 4) as usize] as char, HEX[(byte & 0x0f) as usize] as char])
        .collect()
}

pub trait TokenVault {
    fn save_refresh_token(&mut self, account_id: &str, refresh_token: &str) -> Result<(), String>;
    fn load_refresh_token(&self, account_id: &str) -> Result<String, String>;
    fn delete_refresh_token(&mut self, account_id: &str) -> Result<(), String>;
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccountRecord {
    pub id: String,
    pub email: String,
    pub tier: Option<String>,
    pub quota: Vec<QuotaRow>,
    pub quota_refreshed_at: Option<String>,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub needs_relogin: bool,
    pub last_error: Option<String>,
    #[serde(default)]
    pub tier_downgraded: bool,
    #[serde(default)]
    pub token_fingerprint: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub protected: bool,
}

const MAX_ACCOUNT_LABEL_CHARS: usize = 40;

pub fn normalize_account_label(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let truncated: String = trimmed.chars().take(MAX_ACCOUNT_LABEL_CHARS).collect();
    Some(truncated.trim().to_string()).filter(|value| !value.is_empty())
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct AccountIndex {
    ordered_ids: Vec<String>,
    current_account_id: Option<String>,
}

pub struct AccountStore<V: TokenVault> {
    root_dir: PathBuf,
    token_vault: V,
}

impl<V: TokenVault> AccountStore<V> {
    pub fn open(root_dir: PathBuf, token_vault: V) -> Result<Self, String> {
        fs::create_dir_all(root_dir.join("accounts")).map_err(|error| error.to_string())?;
        let store = Self {
            root_dir,
            token_vault,
        };
        if !store.index_path().exists() {
            store.write_index(&AccountIndex::default())?;
        }
        Ok(store)
    }

    pub fn list_accounts(&self) -> Result<Vec<AccountRecord>, String> {
        let index = self.read_index()?;
        index
            .ordered_ids
            .iter()
            .map(|account_id| self.read_record(account_id))
            .collect()
    }

    pub fn current_account_id(&self) -> Result<Option<String>, String> {
        Ok(self.read_index()?.current_account_id)
    }

    pub fn read_ui_locale(&self) -> String {
        match fs::read_to_string(self.root_dir.join("ui-locale")) {
            Ok(value) if value.trim() == "en" => "en".to_string(),
            _ => "vi".to_string(),
        }
    }

    pub fn write_ui_locale(&self, locale: &str) -> Result<(), String> {
        let value = if locale == "en" { "en" } else { "vi" };
        fs::write(self.root_dir.join("ui-locale"), value).map_err(|error| error.to_string())
    }

    pub fn read_auto_check_quota(&self) -> bool {
        match fs::read_to_string(self.root_dir.join("auto-check-quota")) {
            Ok(value) => value.trim() != "false",
            Err(_) => true,
        }
    }

    pub fn write_auto_check_quota(&self, enabled: bool) -> Result<(), String> {
        let value = if enabled { "true" } else { "false" };
        fs::write(self.root_dir.join("auto-check-quota"), value).map_err(|error| error.to_string())
    }

    pub fn read_auto_check_interval_minutes(&self) -> u64 {
        let Ok(raw_text) = fs::read_to_string(self.root_dir.join("auto-check-interval")) else {
            return DEFAULT_AUTO_CHECK_INTERVAL_MINUTES;
        };
        let Ok(parsed_minutes) = raw_text.trim().parse::<u64>() else {
            return DEFAULT_AUTO_CHECK_INTERVAL_MINUTES;
        };
        normalize_auto_check_interval_minutes(parsed_minutes)
    }

    pub fn write_auto_check_interval_minutes(&self, minutes: u64) -> Result<(), String> {
        let saved_minutes = normalize_auto_check_interval_minutes(minutes);
        fs::write(
            self.root_dir.join("auto-check-interval"),
            saved_minutes.to_string(),
        )
        .map_err(|error| error.to_string())
    }

    pub fn read_safe_mode(&self) -> bool {
        match fs::read_to_string(self.root_dir.join("safe-mode")) {
            Ok(value) => value.trim() != "false",
            Err(_) => true,
        }
    }

    pub fn write_safe_mode(&self, enabled: bool) -> Result<(), String> {
        let value = if enabled { "true" } else { "false" };
        fs::write(self.root_dir.join("safe-mode"), value).map_err(|error| error.to_string())
    }

    pub fn update_account_meta(
        &mut self,
        account_id: &str,
        label: Option<&str>,
        protected: bool,
    ) -> Result<AccountRecord, String> {
        let index = self.read_index()?;
        if !index.ordered_ids.iter().any(|stored_id| stored_id == account_id) {
            return Err(format!("Không thấy tài khoản {account_id}."));
        }
        let mut record = self.read_record(account_id)?;
        record.label = normalize_account_label(label);
        record.protected = protected;
        self.write_record(&record)?;
        Ok(record)
    }

    pub fn align_current_session(
        &mut self,
        refresh_token: Option<&str>,
        live_email: Option<&str>,
    ) -> Result<(), String> {
        let Some(refresh_token) = refresh_token.map(str::trim).filter(|value| !value.is_empty()) else {
            return Ok(());
        };
        self.backfill_missing_fingerprints()?;
        let live_fingerprint = token_fingerprint(refresh_token);
        let records = self.list_accounts()?;
        let mut matched_id = records.iter().find_map(|record| {
            (!record.token_fingerprint.is_empty() && record.token_fingerprint == live_fingerprint)
                .then_some(record.id.clone())
        });
        if matched_id.is_none() {
            if let Some(clean_email) = live_email.map(str::trim).filter(|value| !value.is_empty()) {
                if let Some(mut record) = records
                    .into_iter()
                    .find(|record| record.email.eq_ignore_ascii_case(clean_email))
                {
                    // Adopt a re-authenticated/rotated token created inside the IDE so the
                    // active card stays synced and subsequent switches use the newer token.
                    self.token_vault
                        .save_refresh_token(&record.id, refresh_token)?;
                    record.token_fingerprint = live_fingerprint;
                    record.needs_relogin = false;
                    record.last_error = None;
                    self.write_record(&record)?;
                    matched_id = Some(record.id);
                }
            }
        }
        let mut index = self.read_index()?;
        if index.current_account_id == matched_id {
            return Ok(());
        }
        index.current_account_id = matched_id;
        self.write_index(&index)
    }

    pub fn upsert_account(&mut self, email: &str, refresh_token: &str) -> Result<AccountRecord, String> {
        let clean_email = email.trim();
        if clean_email.is_empty() {
            return Err("Email trống.".into());
        }
        if refresh_token.trim().is_empty() {
            return Err("Refresh token trống.".into());
        }

        let mut index = self.read_index()?;
        if let Some(existing) = self.find_by_email(&index, clean_email)? {
            self.token_vault
                .save_refresh_token(&existing.id, refresh_token)?;
            let mut updated = existing;
            updated.email = clean_email.to_string();
            updated.token_fingerprint = token_fingerprint(refresh_token);
            updated.needs_relogin = false;
            updated.last_error = None;
            self.write_record(&updated)?;
            return Ok(updated);
        }

        let account_id = uuid::Uuid::new_v4().to_string();
        self.token_vault
            .save_refresh_token(&account_id, refresh_token)?;
        let created = AccountRecord {
            id: account_id.clone(),
            email: clean_email.to_string(),
            tier: None,
            quota: Vec::new(),
            quota_refreshed_at: None,
            created_at: chrono::Utc::now().to_rfc3339(),
            last_used_at: None,
            needs_relogin: false,
            last_error: None,
            tier_downgraded: false,
            token_fingerprint: token_fingerprint(refresh_token),
            label: None,
            protected: false,
        };
        self.write_record(&created)?;
        index.ordered_ids.push(account_id);
        self.write_index(&index)?;
        Ok(created)
    }

    pub fn save_record(&mut self, record: &AccountRecord) -> Result<(), String> {
        let index = self.read_index()?;
        if !index.ordered_ids.iter().any(|account_id| account_id == &record.id) {
            return Err(format!("Không thấy tài khoản {}.", record.id));
        }
        self.write_record(record)
    }

    pub fn load_refresh_token(&self, account_id: &str) -> Result<String, String> {
        self.token_vault.load_refresh_token(account_id)
    }

    pub fn save_refresh_token(&mut self, account_id: &str, refresh_token: &str) -> Result<(), String> {
        self.token_vault.save_refresh_token(account_id, refresh_token)?;
        if let Ok(mut record) = self.read_record(account_id) {
            record.token_fingerprint = token_fingerprint(refresh_token);
            self.write_record(&record)?;
        }
        Ok(())
    }

    fn backfill_missing_fingerprints(&mut self) -> Result<(), String> {
        let records = self.list_accounts()?;
        for record in records {
            if !record.token_fingerprint.is_empty() {
                continue;
            }
            let Ok(stored_token) = self.load_refresh_token(&record.id) else {
                continue;
            };
            let mut updated = record;
            updated.token_fingerprint = token_fingerprint(&stored_token);
            self.write_record(&updated)?;
        }
        Ok(())
    }

    pub fn set_current_account(&mut self, account_id: &str) -> Result<AccountRecord, String> {
        let mut index = self.read_index()?;
        if !index.ordered_ids.iter().any(|stored_id| stored_id == account_id) {
            return Err(format!("Không thấy tài khoản {}.", account_id));
        }
        index.current_account_id = Some(account_id.to_string());
        self.write_index(&index)?;
        let mut record = self.read_record(account_id)?;
        record.last_used_at = Some(chrono::Utc::now().to_rfc3339());
        self.write_record(&record)?;
        Ok(record)
    }

    pub fn delete_account(&mut self, account_id: &str) -> Result<(), String> {
        let mut index = self.read_index()?;
        if !index.ordered_ids.iter().any(|stored_id| stored_id == account_id) {
            return Err(format!("Không thấy tài khoản {}.", account_id));
        }
        self.token_vault.delete_refresh_token(account_id)?;
        index.ordered_ids.retain(|stored_id| stored_id != account_id);
        if index.current_account_id.as_deref() == Some(account_id) {
            index.current_account_id = None;
        }
        self.write_index(&index)?;
        let record_path = self.record_path(account_id);
        if record_path.exists() {
            fs::remove_file(&record_path).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn find_by_email(&self, index: &AccountIndex, email: &str) -> Result<Option<AccountRecord>, String> {
        for account_id in &index.ordered_ids {
            let record = self.read_record(account_id)?;
            if record.email.eq_ignore_ascii_case(email) {
                return Ok(Some(record));
            }
        }
        Ok(None)
    }

    pub fn read_record(&self, account_id: &str) -> Result<AccountRecord, String> {
        let raw = fs::read_to_string(self.record_path(account_id)).map_err(|error| error.to_string())?;
        serde_json::from_str(&raw).map_err(|error| error.to_string())
    }

    fn write_record(&self, record: &AccountRecord) -> Result<(), String> {
        let raw = serde_json::to_string_pretty(record).map_err(|error| error.to_string())?;
        fs::write(self.record_path(&record.id), raw).map_err(|error| error.to_string())
    }

    fn read_index(&self) -> Result<AccountIndex, String> {
        let raw = fs::read_to_string(self.index_path()).map_err(|error| error.to_string())?;
        serde_json::from_str(&raw).map_err(|error| error.to_string())
    }

    fn write_index(&self, index: &AccountIndex) -> Result<(), String> {
        let raw = serde_json::to_string_pretty(index).map_err(|error| error.to_string())?;
        fs::write(self.index_path(), raw).map_err(|error| error.to_string())
    }

    fn index_path(&self) -> PathBuf {
        self.root_dir.join("accounts.json")
    }

    fn record_path(&self, account_id: &str) -> PathBuf {
        self.root_dir.join("accounts").join(format!("{account_id}.json"))
    }

    #[cfg(test)]
    pub fn root_dir(&self) -> &Path {
        &self.root_dir
    }
}

#[derive(Default)]
#[cfg(test)]
pub struct MemoryTokenVault {
    tokens: std::collections::HashMap<String, String>,
    pub fail_delete: bool,
    pub fail_load: bool,
    pub load_count: Cell<u32>,
}

#[cfg(test)]
impl TokenVault for MemoryTokenVault {
    fn save_refresh_token(&mut self, account_id: &str, refresh_token: &str) -> Result<(), String> {
        self.tokens
            .insert(account_id.to_string(), refresh_token.to_string());
        Ok(())
    }

    fn load_refresh_token(&self, account_id: &str) -> Result<String, String> {
        self.load_count.set(self.load_count.get() + 1);
        if self.fail_load {
            return Err("Keychain từ chối đọc.".into());
        }
        self.tokens
            .get(account_id)
            .cloned()
            .ok_or_else(|| format!("Không có refresh token cho {account_id}."))
    }

    fn delete_refresh_token(&mut self, account_id: &str) -> Result<(), String> {
        if self.fail_delete {
            return Err("Keychain từ chối xóa.".into());
        }
        self.tokens.remove(account_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store() -> AccountStore<MemoryTokenVault> {
        let root_dir = std::env::temp_dir().join(format!(
            "antigravity-switcher-test-{}",
            uuid::Uuid::new_v4()
        ));
        AccountStore::open(root_dir, MemoryTokenVault::default()).unwrap()
    }

    #[test]
    fn duplicate_email_updates_one_card_and_keeps_id() {
        let mut store = temp_store();
        let created = store.upsert_account("Ada@Example.com", "token-1").unwrap();
        let updated = store.upsert_account("ada@example.com", "token-2").unwrap();
        assert_eq!(created.id, updated.id);
        assert_eq!(store.list_accounts().unwrap().len(), 1);
        assert_eq!(store.load_refresh_token(&created.id).unwrap(), "token-2");
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn failed_keychain_delete_keeps_the_card() {
        let mut store = temp_store();
        let created = store.upsert_account("ada@example.com", "token-1").unwrap();
        store.token_vault.fail_delete = true;
        let error = store.delete_account(&created.id).unwrap_err();
        assert!(error.contains("Keychain"));
        assert_eq!(store.list_accounts().unwrap().len(), 1);
        assert!(store.root_dir().join("accounts").join(format!("{}.json", created.id)).exists());
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn deleting_current_account_clears_current_id() {
        let mut store = temp_store();
        let created = store.upsert_account("ada@example.com", "token-1").unwrap();
        store.set_current_account(&created.id).unwrap();
        store.delete_account(&created.id).unwrap();
        assert_eq!(store.current_account_id().unwrap(), None);
        assert!(store.list_accounts().unwrap().is_empty());
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn ui_locale_defaults_to_vietnamese_and_accepts_english() {
        let store = temp_store();
        assert_eq!(store.read_ui_locale(), "vi");
        store.write_ui_locale("en").unwrap();
        assert_eq!(store.read_ui_locale(), "en");
        store.write_ui_locale("fr").unwrap();
        assert_eq!(store.read_ui_locale(), "vi");
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn auto_check_quota_defaults_to_true_and_persists() {
        let store = temp_store();
        assert!(store.read_auto_check_quota());
        store.write_auto_check_quota(false).unwrap();
        assert!(!store.read_auto_check_quota());
        store.write_auto_check_quota(true).unwrap();
        assert!(store.read_auto_check_quota());
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn auto_check_interval_keeps_multiples_of_ten_minutes() {
        let store = temp_store();
        assert_eq!(store.read_auto_check_interval_minutes(), 10);
        store.write_auto_check_interval_minutes(10).unwrap();
        assert_eq!(store.read_auto_check_interval_minutes(), 10);
        store.write_auto_check_interval_minutes(120).unwrap();
        assert_eq!(store.read_auto_check_interval_minutes(), 120);
        store.write_auto_check_interval_minutes(15).unwrap();
        assert_eq!(store.read_auto_check_interval_minutes(), 10);
        store.write_auto_check_interval_minutes(0).unwrap();
        assert_eq!(store.read_auto_check_interval_minutes(), 10);
        store.write_auto_check_interval_minutes(130).unwrap();
        assert_eq!(store.read_auto_check_interval_minutes(), 10);
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn align_matches_a_stored_fingerprint_without_reading_the_vault() {
        let mut store = temp_store();
        let created = store.upsert_account("ada@example.com", "refresh-token").unwrap();
        store.token_vault.fail_load = true;
        store.align_current_session(Some("refresh-token"), None).unwrap();
        assert_eq!(store.current_account_id().unwrap().as_deref(), Some(created.id.as_str()));
        assert_eq!(store.token_vault.load_count.get(), 0);
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn align_backfills_a_missing_fingerprint_once() {
        let mut store = temp_store();
        let created = store.upsert_account("ada@example.com", "refresh-token").unwrap();
        let mut record = store.read_record(&created.id).unwrap();
        record.token_fingerprint.clear();
        store.write_record(&record).unwrap();
        store.align_current_session(Some("refresh-token"), None).unwrap();
        assert_eq!(store.current_account_id().unwrap().as_deref(), Some(created.id.as_str()));
        assert!(!store.read_record(&created.id).unwrap().token_fingerprint.is_empty());
        let reads_after_backfill = store.token_vault.load_count.get();
        store.token_vault.fail_load = true;
        store.align_current_session(Some("other-token"), None).unwrap();
        assert_eq!(store.token_vault.load_count.get(), reads_after_backfill);
        assert_eq!(store.current_account_id().unwrap(), None);
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn align_current_session_adopts_rotated_token_by_email() {
        let mut store = temp_store();
        let mut created = store.upsert_account("linhnv2590@gmail.com", "old-refresh-token").unwrap();
        created.needs_relogin = true;
        created.last_error = Some("Phiên hết hạn".into());
        store.save_record(&created).unwrap();

        store
            .align_current_session(Some("new-refresh-token"), Some("LinhNV2590@gmail.com"))
            .unwrap();

        assert_eq!(
            store.current_account_id().unwrap().as_deref(),
            Some(created.id.as_str())
        );
        assert_eq!(store.load_refresh_token(&created.id).unwrap(), "new-refresh-token");
        let updated = store.read_record(&created.id).unwrap();
        assert_eq!(updated.token_fingerprint, token_fingerprint("new-refresh-token"));
        assert!(!updated.needs_relogin);
        assert_eq!(updated.last_error, None);

        store
            .align_current_session(Some("unknown-token"), Some("other@example.com"))
            .unwrap();
        assert_eq!(store.current_account_id().unwrap(), None);
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn account_meta_normalizes_labels_and_deserializes_legacy_records() {
        assert_eq!(normalize_account_label(None), None);
        assert_eq!(normalize_account_label(Some("   ")), None);
        assert_eq!(
            normalize_account_label(Some("  Công việc  ")),
            Some("Công việc".to_string())
        );
        let long_label = "a".repeat(60);
        assert_eq!(
            normalize_account_label(Some(&long_label)).unwrap().chars().count(),
            40
        );

        let mut store = temp_store();
        let created = store.upsert_account("ada@example.com", "rt-1").unwrap();
        let updated = store
            .update_account_meta(&created.id, Some("  Cá nhân  "), true)
            .unwrap();
        assert_eq!(updated.label.as_deref(), Some("Cá nhân"));
        assert!(updated.protected);

        let cleared = store
            .update_account_meta(&created.id, Some("   "), false)
            .unwrap();
        assert_eq!(cleared.label, None);
        assert!(!cleared.protected);

        // Legacy JSON missing label/protected must deserialize cleanly.
        let legacy_json = serde_json::json!({
            "id": created.id,
            "email": "ada@example.com",
            "tier": "PRO",
            "quota": [],
            "quota_refreshed_at": null,
            "created_at": "2026-10-09T00:00:00Z",
            "last_used_at": null,
            "needs_relogin": false,
            "last_error": null
        });
        fs::write(store.record_path(&created.id), legacy_json.to_string()).unwrap();
        let parsed = store.read_record(&created.id).unwrap();
        assert_eq!(parsed.label, None);
        assert!(!parsed.protected);
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn safe_mode_defaults_to_true_and_persists() {
        let store = temp_store();
        assert!(store.read_safe_mode());
        store.write_safe_mode(false).unwrap();
        assert!(!store.read_safe_mode());
        store.write_safe_mode(true).unwrap();
        assert!(store.read_safe_mode());
        let _ = fs::remove_dir_all(store.root_dir());
    }
}
