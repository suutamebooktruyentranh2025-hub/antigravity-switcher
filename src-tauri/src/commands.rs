use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::account_store::{AccountRecord, AccountStore};
use crate::host::{
    active_product_name, align_store_with_live_session, app_support_dir, apply_quota_refresh,
    evict_cached_access_token, exchange_auth_code, fetch_quota_snapshot, fetch_user_email,
    launch_at_login_enabled, open_browser, set_launch_at_login, GoogleRefresher, MacIdeProcess,
    MacIdeSession, MacTokenVault,
};
use crate::oauth::{build_auth_url, callback_page, oauth_client_from_env, parse_callback_request, OAUTH_WAIT_SECONDS};
use crate::switcher::{switch_to_account, IdeProcess, SwitchError, SwitchGuard};

pub struct PendingOAuth {
    redirect_uri: String,
    auth_code: Arc<Mutex<Option<String>>>,
    started_at: Instant,
}

pub struct AppState {
    pub store: Mutex<AccountStore<MacTokenVault>>,
    pub pending_oauth: Mutex<Option<PendingOAuth>>,
    pub switch_in_progress: AtomicBool,
    pub scheduler_wakeup: crate::scheduler::SchedulerWakeup,
    pub last_refresh_all: Mutex<Option<Instant>>,
}

impl AppState {
    pub fn open() -> Result<Self, String> {
        Ok(Self {
            store: Mutex::new(AccountStore::open(app_support_dir(), MacTokenVault)?),
            pending_oauth: Mutex::new(None),
            switch_in_progress: AtomicBool::new(false),
            scheduler_wakeup: crate::scheduler::SchedulerWakeup::new(),
            last_refresh_all: Mutex::new(None),
        })
    }
}

const REFRESH_ALL_COOLDOWN: Duration = Duration::from_secs(60);
const SAFE_MODE_REFRESH_DELAY: Duration = Duration::from_millis(1200);

pub fn refresh_all_cooldown_remaining(
    last_refresh: Option<Instant>,
    now: Instant,
    safe_mode: bool,
    cooldown: Duration,
) -> Option<u64> {
    if !safe_mode {
        return None;
    }
    let elapsed = now.saturating_duration_since(last_refresh?);
    if elapsed < cooldown {
        Some((cooldown - elapsed).as_secs().max(1))
    } else {
        None
    }
}

#[derive(Serialize)]
pub struct AccountList {
    pub accounts: Vec<AccountRecord>,
    pub current_account_id: Option<String>,
    pub ide_running: bool,
}

#[derive(Serialize)]
pub struct RefreshAllResult {
    pub accounts: Vec<AccountRecord>,
    pub failed_count: usize,
    pub error_summary: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
struct RefreshAllFailureSummary {
    failed_count: usize,
    error_summary: Option<String>,
}

fn summarize_refresh_all_failures(
    _success_count: usize,
    failed_count: usize,
    first_error: Option<String>,
) -> RefreshAllFailureSummary {
    RefreshAllFailureSummary {
        failed_count,
        error_summary: if failed_count > 0 { first_error } else { None },
    }
}

#[derive(Serialize)]
pub struct OAuthStart {
    pub url: String,
    pub browser_opened: bool,
}

#[derive(Clone, Serialize)]
struct SwitchPhaseEvent {
    account_id: String,
    phase: String,
}

#[tauri::command(async)]
pub fn list_accounts(state: State<'_, AppState>) -> Result<AccountList, String> {
    align_store_with_live_session(&state.store)?;
    let (accounts, current_account_id) = {
        let store = state.store.lock().map_err(|error| error.to_string())?;
        (store.list_accounts()?, store.current_account_id()?)
    };
    let ide_running = crate::host::any_antigravity_process_running();
    Ok(AccountList {
        accounts,
        current_account_id,
        ide_running,
    })
}

#[tauri::command]
pub fn start_oauth_login(app: AppHandle, state: State<'_, AppState>) -> Result<OAuthStart, String> {
    let (client_id, _) = oauth_client_from_env()?;
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|error| error.to_string())?;
    let local_port = listener.local_addr().map_err(|error| error.to_string())?.port();
    let redirect_uri = format!("http://127.0.0.1:{local_port}/auth/callback");
    let expected_state = uuid::Uuid::new_v4().to_string();
    let auth_url = build_auth_url(&client_id, &redirect_uri, &expected_state)?;
    let auth_code = Arc::new(Mutex::new(None));
    let thread_code = auth_code.clone();
    let thread_state = expected_state.clone();
    let callback_app = app.clone();
    let callback_locale = state.store.lock().map(|store| store.read_ui_locale()).unwrap_or_else(|_| "vi".to_string());
    std::thread::spawn(move || accept_oauth_callback(listener, thread_state, thread_code, callback_app, callback_locale));
    *state.pending_oauth.lock().map_err(|error| error.to_string())? = Some(PendingOAuth {
        redirect_uri,
        auth_code,
        started_at: Instant::now(),
    });
    let browser_opened = open_browser(&auth_url);
    Ok(OAuthStart {
        url: auth_url,
        browser_opened,
    })
}

#[tauri::command(async)]
pub fn finish_oauth_login(app: AppHandle, state: State<'_, AppState>) -> Result<AccountRecord, String> {
    let pending = state
        .pending_oauth
        .lock()
        .map_err(|error| error.to_string())?
        .as_ref()
        .map(|item| {
            (
                item.redirect_uri.clone(),
                item.auth_code.clone(),
                item.started_at,
            )
        })
        .ok_or("Chưa có lượt đăng nhập nào.")?;
    if pending.2.elapsed() > Duration::from_secs(OAUTH_WAIT_SECONDS) {
        *state.pending_oauth.lock().map_err(|error| error.to_string())? = None;
        return Err("Hết giờ đăng nhập. Hãy thử lại.".into());
    }
    let auth_code = pending
        .1
        .lock()
        .map_err(|error| error.to_string())?
        .clone()
        .ok_or("Chưa nhận được mã đăng nhập.")?;
    let fresh_session = exchange_auth_code(&auth_code, &pending.0)?;
    let email = fetch_user_email(&fresh_session.access_token)?;
    let quota_snapshot = fetch_quota_snapshot(&fresh_session.access_token);
    let mut store = state.store.lock().map_err(|error| error.to_string())?;
    let mut record = store.upsert_account(&email, &fresh_session.refresh_token)?;
    match quota_snapshot {
        Ok((quota_rows, tier)) => {
            record.quota = quota_rows;
            record.tier = tier;
            record.quota_refreshed_at = Some(chrono::Utc::now().to_rfc3339());
            record.last_error = None;
            record.needs_relogin = false;
        }
        Err(error) => {
            record.last_error = Some(error);
        }
    }
    store.save_record(&record)?;
    drop(store);
    *state.pending_oauth.lock().map_err(|error| error.to_string())? = None;
    crate::tray::refresh(&app);
    Ok(record)
}

fn refresh_current_account_deduped<V: crate::account_store::TokenVault>(
    store: &std::sync::Mutex<crate::account_store::AccountStore<V>>,
    account_id: &str,
) -> Result<AccountRecord, String> {
    let before_refreshed_at = {
        let guard = store.lock().map_err(|error| error.to_string())?;
        guard
            .read_record(account_id)
            .ok()
            .and_then(|record| record.quota_refreshed_at)
    };
    let deadline = Instant::now() + Duration::from_secs(25);
    loop {
        if let Some(_guard) = crate::scheduler::active_refresh_gate().try_acquire() {
            let existing = {
                let guard = store.lock().map_err(|error| error.to_string())?;
                guard.read_record(account_id)?
            };
            if existing.quota_refreshed_at != before_refreshed_at {
                return Ok(existing);
            }
            return apply_quota_refresh(store, account_id);
        }
        let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
            let guard = store.lock().map_err(|error| error.to_string())?;
            return guard.read_record(account_id);
        };
        if remaining.is_zero() {
            let guard = store.lock().map_err(|error| error.to_string())?;
            return guard.read_record(account_id);
        }
        let _ = crate::scheduler::active_refresh_gate().wait_until_idle(remaining);
    }
}

#[tauri::command(async)]
pub fn refresh_account(app: AppHandle, account_id: String, state: State<'_, AppState>) -> Result<AccountRecord, String> {
    let is_current = {
        let store = state.store.lock().map_err(|error| error.to_string())?;
        store
            .current_account_id()
            .ok()
            .flatten()
            .as_deref()
            == Some(account_id.as_str())
    };

    let record = if is_current {
        refresh_current_account_deduped(&state.store, &account_id)
    } else {
        apply_quota_refresh(&state.store, &account_id)
    };
    crate::tray::refresh(&app);
    record
}

#[tauri::command(async)]
pub fn refresh_all_accounts(app: AppHandle, state: State<'_, AppState>) -> Result<RefreshAllResult, String> {
    let (account_ids, current_account_id, safe_mode) = {
        let store = state.store.lock().map_err(|error| error.to_string())?;
        let ids = store.list_accounts()?.into_iter().map(|record| record.id).collect::<Vec<_>>();
        (ids, store.current_account_id().ok().flatten(), store.read_safe_mode())
    };
    if !account_ids.is_empty() {
        let last_guard = state.last_refresh_all.lock().map_err(|error| error.to_string())?;
        if let Some(remaining_secs) = refresh_all_cooldown_remaining(
            *last_guard,
            Instant::now(),
            safe_mode,
            REFRESH_ALL_COOLDOWN,
        ) {
            return Err(error_json(
                "cooldown",
                &format!(
                    "Vừa làm mới toàn bộ xong. Đợi {remaining_secs}s để tránh gửi yêu cầu quá dày."
                ),
            ));
        }
    }
    let mut success_count = 0usize;
    let mut failed_count = 0usize;
    let mut first_error = None;
    for (idx, account_id) in account_ids.iter().enumerate() {
        if safe_mode && idx > 0 {
            std::thread::sleep(SAFE_MODE_REFRESH_DELAY);
        }
        let is_current = current_account_id.as_deref() == Some(account_id.as_str());
        let outcome = if is_current {
            refresh_current_account_deduped(&state.store, account_id)
        } else {
            apply_quota_refresh(&state.store, account_id)
        };
        match outcome {
            Ok(record) => {
                if let Some(err) = record.last_error.clone() {
                    failed_count += 1;
                    if first_error.is_none() {
                        first_error = Some(err);
                    }
                } else {
                    success_count += 1;
                }
            }
            Err(error) => {
                failed_count += 1;
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }
    if success_count > 0 {
        if let Ok(mut last_guard) = state.last_refresh_all.lock() {
            *last_guard = Some(Instant::now());
        }
    }
    crate::tray::refresh(&app);
    let accounts = {
        let store = state.store.lock().map_err(|error| error.to_string())?;
        store.list_accounts()?
    };
    let summary = summarize_refresh_all_failures(success_count, failed_count, first_error);
    Ok(RefreshAllResult {
        accounts,
        failed_count: summary.failed_count,
        error_summary: summary.error_summary,
    })
}

#[tauri::command(async)]
pub fn switch_account(app: AppHandle, account_id: String) -> Result<AccountRecord, String> {
    let result = switch_saved_account(&app, &account_id);
    crate::tray::refresh(&app);
    result
}

pub fn switch_saved_account(app: &AppHandle, account_id: &str) -> Result<AccountRecord, String> {
    let account_id = account_id.to_string();
    let state = app.state::<AppState>();
    let Some(_switch_guard) = SwitchGuard::acquire(&state.switch_in_progress) else {
        return Err(error_json(
            "busy",
            "Đang chuyển tài khoản. Hãy đợi lượt trước xong.",
        ));
    };
    let refresh_token = {
        let store = state.store.lock().map_err(|error| error.to_string())?;
        let existing = store
            .read_record(&account_id)
            .map_err(|_| format!("Không thấy tài khoản {account_id}."))?;
        if existing.needs_relogin {
            return Err(error_json(
                "relogin",
                "Phiên hết hạn. Hãy đăng nhập lại tài khoản này.",
            ));
        }
        store
            .load_refresh_token(&account_id)
            .map_err(|error| error_json("relogin", &error))?
    };
    let phase_app = app.clone();
    let phase_account_id = account_id.clone();
    let ide_process = MacIdeProcess::new();
    let switched = switch_to_account(
        &refresh_token,
        &GoogleRefresher,
        &ide_process,
        &MacIdeSession::new(),
        |phase| {
            let _ = phase_app.emit(
                "switch-phase",
                SwitchPhaseEvent {
                    account_id: phase_account_id.clone(),
                    phase: phase.to_string(),
                },
            );
        },
    );
    let mut store = state.store.lock().map_err(|error| error.to_string())?;
    match switched {
        Ok(fresh_session) => {
            if store.read_record(&account_id).is_err() {
                return Err(format!("Không thấy tài khoản {account_id}."));
            }
            store.save_refresh_token(&account_id, &fresh_session.refresh_token)?;
            store.set_current_account(&account_id)
        }
        Err(error) => {
            let failure_json = switch_error_json(error);
            let failure_message = serde_json::from_str::<serde_json::Value>(&failure_json)
                .ok()
                .and_then(|value| value.get("message").and_then(|item| item.as_str()).map(str::to_string))
                .unwrap_or_else(|| "Chuyển tài khoản lỗi.".into());
            let Ok(mut record) = store.read_record(&account_id) else {
                return Err(failure_json);
            };
            if failure_json.contains("\"relogin\"") {
                record.needs_relogin = true;
            }
            record.last_error = Some(failure_message);
            store.save_record(&record)?;
            Err(failure_json)
        }
    }
}

#[tauri::command(async)]
pub fn relaunch_antigravity() -> Result<(), String> {
    MacIdeProcess::new().launch()
}

#[tauri::command(async)]
pub fn delete_account(app: AppHandle, account_id: String, state: State<'_, AppState>) -> Result<(), String> {
    let token_fingerprint = {
        let mut store = state.store.lock().map_err(|error| error.to_string())?;
        let fp = store
            .read_record(&account_id)
            .ok()
            .map(|record| record.token_fingerprint);
        store.delete_account(&account_id)?;
        fp
    };
    if let Some(fp) = token_fingerprint.filter(|value| !value.is_empty()) {
        evict_cached_access_token(&fp);
    }
    crate::tray::refresh(&app);
    Ok(())
}

#[tauri::command]
pub fn set_ui_locale(app: AppHandle, locale: String, state: State<'_, AppState>) -> Result<(), String> {
    {
        let store = state.store.lock().map_err(|error| error.to_string())?;
        store.write_ui_locale(&locale)?;
    }
    crate::tray::refresh(&app);
    Ok(())
}

#[tauri::command]
pub fn get_auto_check_quota(state: State<'_, AppState>) -> Result<bool, String> {
    let store = state.store.lock().map_err(|error| error.to_string())?;
    Ok(store.read_auto_check_quota())
}

#[tauri::command]
pub fn get_auto_check_interval(state: State<'_, AppState>) -> Result<u64, String> {
    let store = state.store.lock().map_err(|error| error.to_string())?;
    Ok(store.read_auto_check_interval_minutes())
}

#[tauri::command(async)]
pub fn update_account_meta(
    app: AppHandle,
    account_id: String,
    label: Option<String>,
    protected: bool,
    state: State<'_, AppState>,
) -> Result<AccountRecord, String> {
    let record = {
        let mut store = state.store.lock().map_err(|error| error.to_string())?;
        store.update_account_meta(&account_id, label.as_deref(), protected)?
    };
    crate::tray::refresh(&app);
    Ok(record)
}

#[tauri::command]
pub fn get_safe_mode(state: State<'_, AppState>) -> Result<bool, String> {
    let store = state.store.lock().map_err(|error| error.to_string())?;
    Ok(store.read_safe_mode())
}

#[tauri::command]
pub fn set_safe_mode(enabled: bool, state: State<'_, AppState>) -> Result<(), String> {
    let store = state.store.lock().map_err(|error| error.to_string())?;
    store.write_safe_mode(enabled)
}

#[tauri::command]
pub fn get_launch_at_login() -> bool {
    launch_at_login_enabled()
}

#[tauri::command]
pub fn set_launch_at_login_enabled(enabled: bool) -> Result<bool, String> {
    set_launch_at_login(enabled)?;
    Ok(launch_at_login_enabled())
}

pub fn is_allowed_external_url(url: &str) -> bool {
    url.starts_with("https://myaccount.google.com/")
        || url.starts_with("https://github.com/")
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<bool, String> {
    if !is_allowed_external_url(&url) {
        return Err("Liên kết ngoài không được hỗ trợ.".into());
    }
    Ok(open_browser(&url))
}

#[tauri::command]
pub fn set_auto_check_interval(
    interval_minutes: u64,
    state: State<'_, AppState>,
) -> Result<u64, String> {
    let saved = {
        let store = state.store.lock().map_err(|error| error.to_string())?;
        store.write_auto_check_interval_minutes(interval_minutes)?;
        store.read_auto_check_interval_minutes()
    };
    state.scheduler_wakeup.notify();
    Ok(saved)
}

#[tauri::command]
pub fn set_auto_check_quota(app: AppHandle, enabled: bool, state: State<'_, AppState>) -> Result<(), String> {
    {
        let store = state.store.lock().map_err(|error| error.to_string())?;
        store.write_auto_check_quota(enabled)?;
    }
    state.scheduler_wakeup.notify();
    if enabled {
        let app_handle = app.clone();
        std::thread::spawn(move || {
            crate::scheduler::check_and_refresh_current_account(&app_handle);
        });
    }
    Ok(())
}

#[tauri::command(async)]
pub fn check_for_updates() -> Result<crate::updater::UpdateCheckResult, String> {
    crate::updater::check_for_updates()
}

#[tauri::command(async)]
pub fn download_update(app: AppHandle, download_url: String, file_name: String) -> Result<String, String> {
    crate::updater::download_update(&app, &download_url, &file_name)
}

#[tauri::command(async)]
pub fn install_update_and_relaunch(file_path: String) -> Result<(), String> {
    crate::updater::install_update_and_relaunch(&file_path)
}

fn accept_oauth_callback(
    listener: TcpListener,
    expected_state: String,
    auth_code: Arc<Mutex<Option<String>>>,
    app: AppHandle,
    locale: String,
) {
    let _ = listener.set_nonblocking(false);
    let Ok((mut stream, _)) = listener.accept() else {
        return;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let mut buffer = [0_u8; 8192];
    let read_count = stream.read(&mut buffer).unwrap_or(0);
    let request_text = String::from_utf8_lossy(&buffer[..read_count]);
    let first_line = request_text.lines().next().unwrap_or("");
    if let Some((code, state)) = parse_callback_request(first_line) {
        if state == expected_state {
            if let Ok(mut slot) = auth_code.lock() {
                *slot = Some(code);
            }
            let _ = app.emit("oauth-callback-received", ());
        }
    }
    let body = callback_page(&locale);
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
}

fn switch_error_json(error: SwitchError) -> String {
    match error {
        SwitchError::RefreshFailed(message) if message.starts_with("relogin:") => {
            error_json("relogin", "Phiên hết hạn. Hãy đăng nhập lại tài khoản này.")
        }
        SwitchError::RefreshFailed(message) => error_json("refresh_failed", &message),
        SwitchError::NotInstalled => {
            error_json("not_installed", &format!("Máy chưa cài {}.", active_product_name()))
        }
        SwitchError::StillRunning => error_json(
            "still_running",
            &format!("{} không chịu thoát. Phiên chưa được ghi.", active_product_name()),
        ),
        SwitchError::WriteFailed(_) => error_json(
            "write_failed",
            &format!("Ghi phiên lỗi. {} đã được mở lại với phiên cũ.", active_product_name()),
        ),
        SwitchError::LaunchFailed(_) => error_json(
            "launch_failed",
            &format!("Phiên đã ghi nhưng {} không mở lại.", active_product_name()),
        ),
    }
}

fn error_json(code: &str, message: &str) -> String {
    serde_json::json!({ "code": code, "message": message }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_all_cooldown_only_enforces_in_safe_mode() {
        let start = Instant::now();
        let within = start + Duration::from_secs(15);
        let expired = start + Duration::from_secs(65);
        assert_eq!(
            refresh_all_cooldown_remaining(Some(start), within, true, Duration::from_secs(60)),
            Some(45)
        );
        assert_eq!(
            refresh_all_cooldown_remaining(Some(start), expired, true, Duration::from_secs(60)),
            None
        );
        assert_eq!(
            refresh_all_cooldown_remaining(Some(start), within, false, Duration::from_secs(60)),
            None
        );
    }

    #[test]
    fn allowed_external_urls_restrict_to_trusted_https_domains() {
        assert!(is_allowed_external_url("https://myaccount.google.com/permissions"));
        assert!(is_allowed_external_url("https://github.com/suutamebook/antigravity-switcher"));
        assert!(!is_allowed_external_url("http://myaccount.google.com/permissions"));
        assert!(!is_allowed_external_url("file:///etc/passwd"));
        assert!(!is_allowed_external_url("javascript:alert(1)"));
    }

    #[test]
    fn refresh_all_summary_reports_partial_failures_cleanly() {
        let ok = summarize_refresh_all_failures(3, 0, None);
        assert_eq!(ok.failed_count, 0);
        assert_eq!(ok.error_summary, None);

        let partial = summarize_refresh_all_failures(2, 1, Some("timeout".to_string()));
        assert_eq!(partial.failed_count, 1);
        assert_eq!(partial.error_summary.as_deref(), Some("timeout"));
    }
}
