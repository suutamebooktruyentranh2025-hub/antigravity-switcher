use crate::account_store::{AccountRecord, AccountStore, TokenVault};
use crate::quota::{is_tier_downgrade, QuotaRow};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuotaResult {
    Fetched {
        quota: Vec<QuotaRow>,
        tier: Option<String>,
    },
    Relogin(String),
    KeepSnapshot(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotaOutcome {
    pub refreshed_token: Option<String>,
    pub result: QuotaResult,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshNotice {
    SessionExpired,
    TierDowngraded { old_tier: String, new_tier: String },
}

pub fn apply_quota_result(
    record: &mut AccountRecord,
    result: &QuotaResult,
    refreshed_at: &str,
) -> Option<RefreshNotice> {
    match result {
        QuotaResult::Fetched { quota, tier } => {
            let mut notice = None;
            if is_tier_downgrade(record.tier.as_deref(), tier.as_deref()) {
                record.tier_downgraded = true;
                notice = Some(RefreshNotice::TierDowngraded {
                    old_tier: record.tier.clone().unwrap_or_else(|| "PRO".into()),
                    new_tier: tier.clone().unwrap_or_else(|| "FREE".into()),
                });
            } else if matches!(tier.as_deref(), Some("PRO") | Some("ULTRA")) {
                record.tier_downgraded = false;
            }
            record.quota = quota.clone();
            record.tier = tier.clone();
            record.quota_refreshed_at = Some(refreshed_at.to_string());
            record.needs_relogin = false;
            record.last_error = None;
            notice
        }
        QuotaResult::Relogin(message) => {
            let notice = (!record.needs_relogin).then_some(RefreshNotice::SessionExpired);
            record.needs_relogin = true;
            record.last_error = Some(message.clone());
            notice
        }
        QuotaResult::KeepSnapshot(message) => {
            record.last_error = Some(message.clone());
            None
        }
    }
}

/// Applies the result to the record as saved now, so changes made during the network call survive.
pub fn commit_quota_outcome<V: TokenVault>(
    store: &mut AccountStore<V>,
    account_id: &str,
    outcome: QuotaOutcome,
    refreshed_at: &str,
) -> Result<(AccountRecord, Option<RefreshNotice>), String> {
    if store.read_record(account_id).is_err() {
        return Err(format!("Không thấy tài khoản {account_id}."));
    }
    if let Some(refreshed_token) = outcome.refreshed_token.as_deref() {
        store.save_refresh_token(account_id, refreshed_token)?;
    }
    let mut record = store.read_record(account_id)?;
    let notice = apply_quota_result(&mut record, &outcome.result, refreshed_at);
    store.save_record(&record)?;
    Ok((record, notice))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account_store::{AccountStore, MemoryTokenVault};
    use crate::quota::QuotaRow;
    use std::fs;

    fn temp_store() -> AccountStore<MemoryTokenVault> {
        let root_dir = std::env::temp_dir().join(format!(
            "antigravity-switcher-refresh-test-{}",
            uuid::Uuid::new_v4()
        ));
        AccountStore::open(root_dir, MemoryTokenVault::default()).unwrap()
    }

    fn sample_rows() -> Vec<QuotaRow> {
        vec![QuotaRow {
            model_name: "Gemini 3 Flash".into(),
            window: "5h".into(),
            percent_remaining: 80,
            reset_at: "2026-11-23T20:00:00Z".into(),
            ..Default::default()
        }]
    }

    #[test]
    fn fetched_quota_updates_only_quota_fields() {
        let mut store = temp_store();
        let created = store.upsert_account("ada@example.com", "refresh-token").unwrap();
        let mut record = store.read_record(&created.id).unwrap();
        record.last_error = Some("old error".into());
        record.last_used_at = Some("2026-11-22T00:00:00Z".into());
        store.save_record(&record).unwrap();

        let (saved_record, notice) = commit_quota_outcome(
            &mut store,
            &created.id,
            QuotaOutcome {
                refreshed_token: Some("refresh-token".into()),
                result: QuotaResult::Fetched {
                    quota: sample_rows(),
                    tier: Some("PRO".into()),
                },
            },
            "2026-11-23T15:00:00Z",
        )
        .unwrap();

        assert_eq!(notice, None);
        assert_eq!(saved_record.quota, sample_rows());
        assert_eq!(saved_record.tier.as_deref(), Some("PRO"));
        assert_eq!(saved_record.quota_refreshed_at.as_deref(), Some("2026-11-23T15:00:00Z"));
        assert_eq!(saved_record.last_error, None);
        assert_eq!(saved_record.email, "ada@example.com");
        assert_eq!(saved_record.last_used_at.as_deref(), Some("2026-11-22T00:00:00Z"));
        assert_eq!(saved_record.token_fingerprint, created.token_fingerprint);
        assert_eq!(store.read_record(&created.id).unwrap(), saved_record);
        let _ = fs::remove_dir_all(store.root_dir());
    }

    #[test]
    fn tier_drop_sets_the_flag_and_asks_for_a_notice() {
        let mut sample_account = sample_record();
        sample_account.tier = Some("PRO".into());
        let notice = apply_quota_result(
            &mut sample_account,
            &QuotaResult::Fetched {
                quota: sample_rows(),
                tier: Some("FREE".into()),
            },
            "2026-11-23T15:00:00Z",
        );
        assert!(sample_account.tier_downgraded);
        assert_eq!(
            notice,
            Some(RefreshNotice::TierDowngraded {
                old_tier: "PRO".into(),
                new_tier: "FREE".into(),
            })
        );

        let notice = apply_quota_result(
            &mut sample_account,
            &QuotaResult::Fetched {
                quota: sample_rows(),
                tier: Some("PRO".into()),
            },
            "2026-11-23T16:00:00Z",
        );
        assert!(!sample_account.tier_downgraded);
        assert_eq!(notice, None);
    }

    #[test]
    fn relogin_notifies_only_the_first_time() {
        let mut sample_account = sample_record();
        sample_account.quota = sample_rows();
        let notice = apply_quota_result(
            &mut sample_account,
            &QuotaResult::Relogin("invalid_grant".into()),
            "2026-11-23T15:00:00Z",
        );
        assert_eq!(notice, Some(RefreshNotice::SessionExpired));
        assert!(sample_account.needs_relogin);
        assert_eq!(sample_account.last_error.as_deref(), Some("invalid_grant"));
        assert_eq!(sample_account.quota, sample_rows());

        let notice = apply_quota_result(
            &mut sample_account,
            &QuotaResult::Relogin("invalid_grant".into()),
            "2026-11-23T16:00:00Z",
        );
        assert_eq!(notice, None);
    }

    #[test]
    fn deleted_account_drops_the_result_and_the_token() {
        let mut store = temp_store();
        let created = store.upsert_account("ada@example.com", "refresh-token").unwrap();
        store.delete_account(&created.id).unwrap();

        let commit_result = commit_quota_outcome(
            &mut store,
            &created.id,
            QuotaOutcome {
                refreshed_token: Some("new-token".into()),
                result: QuotaResult::Fetched {
                    quota: sample_rows(),
                    tier: Some("PRO".into()),
                },
            },
            "2026-11-23T15:00:00Z",
        );

        assert!(commit_result.is_err());
        assert!(store.read_record(&created.id).is_err());
        assert!(store.load_refresh_token(&created.id).is_err());
        let _ = fs::remove_dir_all(store.root_dir());
    }

    fn sample_record() -> AccountRecord {
        AccountRecord {
            id: "account-1".into(),
            email: "ada@example.com".into(),
            tier: None,
            quota: Vec::new(),
            quota_refreshed_at: None,
            created_at: "2026-11-01T00:00:00Z".into(),
            last_used_at: None,
            needs_relogin: false,
            last_error: None,
            tier_downgraded: false,
            token_fingerprint: String::new(),
            label: None,
            protected: false,
        }
    }
}
