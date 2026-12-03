use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::account_store::{token_fingerprint, AccountRecord, AccountStore, TokenVault};
use crate::quota_refresh::{commit_quota_outcome, QuotaOutcome, QuotaResult, RefreshNotice};
use crate::oauth::oauth_client_from_env;
use crate::quota::{
    antigravity_user_agent, classify_refresh_failure, fetch_available_models_body,
    load_code_assist_body, parse_load_code_assist, quota_rows_from_catalog_only,
    quota_rows_from_sources, QuotaRow, RefreshFailure, ANTIGRAVITY_CLIENT_VERSION,
    MODEL_CATALOG_HOSTS, QUOTA_SUMMARY_HOSTS, TIER_HOSTS,
};
use crate::session::{
    decode_standalone_backup, email_from_live_stores, encode_jetski_token_file,
    encode_keychain_value, encode_sqlite_token_value, encode_standalone_backup,
    ide_state_database, jetski_token_path, read_jetski_token_file, read_sqlite_oauth_token,
    refresh_token_from_live_stores, replace_sqlite_oauth_token, write_jetski_token_file,
    SessionTarget,
};
use crate::switcher::{FreshSession, IdeProcess, IdeSession, TokenRefresher};

pub const ANTIGRAVITY_APP_PATH: &str = "/Applications/Antigravity.app";
pub const ANTIGRAVITY_APP_BUNDLE_ID: &str = "com.google.antigravity";
pub const ANTIGRAVITY_IDE_APP_PATH: &str = "/Applications/Antigravity IDE.app";
pub const ANTIGRAVITY_IDE_PROCESS_NAME: &str = "Antigravity IDE";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchProcessKind {
    AntigravityApp,
    Ide,
}

pub fn switch_process_kind(app_installed: bool, ide_installed: bool) -> SwitchProcessKind {
    if app_installed || !ide_installed {
        SwitchProcessKind::AntigravityApp
    } else {
        SwitchProcessKind::Ide
    }
}

fn installed_switch_process() -> SwitchProcessKind {
    switch_process_kind(
        Path::new(ANTIGRAVITY_APP_PATH).exists(),
        Path::new(ANTIGRAVITY_IDE_APP_PATH).exists(),
    )
}

pub fn active_product_name() -> &'static str {
    match installed_switch_process() {
        SwitchProcessKind::AntigravityApp => "Antigravity",
        SwitchProcessKind::Ide => "Antigravity IDE",
    }
}

fn launch_path(process_kind: SwitchProcessKind) -> &'static str {
    match process_kind {
        SwitchProcessKind::AntigravityApp => ANTIGRAVITY_APP_PATH,
        SwitchProcessKind::Ide => ANTIGRAVITY_IDE_APP_PATH,
    }
}

pub fn processes_to_quit(
    primary: SwitchProcessKind,
    app_running: bool,
    ide_running: bool,
) -> Vec<SwitchProcessKind> {
    match primary {
        SwitchProcessKind::AntigravityApp => {
            let mut quit_targets = Vec::new();
            if ide_running {
                quit_targets.push(SwitchProcessKind::Ide);
            }
            if app_running {
                quit_targets.push(SwitchProcessKind::AntigravityApp);
            }
            quit_targets
        }
        SwitchProcessKind::Ide if ide_running => vec![SwitchProcessKind::Ide],
        SwitchProcessKind::Ide => Vec::new(),
    }
}

pub fn processes_to_launch(
    primary: SwitchProcessKind,
    ide_installed: bool,
) -> Vec<SwitchProcessKind> {
    if ide_installed {
        vec![SwitchProcessKind::Ide]
    } else {
        vec![primary]
    }
}

fn quit_script(process_kind: SwitchProcessKind) -> String {
    match process_kind {
        SwitchProcessKind::AntigravityApp => {
            format!("tell application id \"{ANTIGRAVITY_APP_BUNDLE_ID}\" to quit")
        }
        SwitchProcessKind::Ide => {
            format!("tell application \"{ANTIGRAVITY_IDE_PROCESS_NAME}\" to quit")
        }
    }
}
const PROCESS_WAIT: Duration = Duration::from_secs(10);
const LAUNCH_STABILITY_WAIT: Duration = Duration::from_millis(750);

pub fn should_strip_launch_env_key(key: &str) -> bool {
    key == "ELECTRON_RUN_AS_NODE"
        || key.starts_with("ELECTRON_")
        || key.starts_with("VSCODE_")
        || key.starts_with("ANTIGRAVITY_")
        || key.starts_with("JETSKI_")
        || key.starts_with("AGY_")
}

fn clean_open_command(target: &str) -> Command {
    let mut command = Command::new("open");
    for (key, _) in std::env::vars_os() {
        if should_strip_launch_env_key(&key.to_string_lossy()) {
            command.env_remove(&key);
        }
    }
    command.env_remove("ELECTRON_RUN_AS_NODE");
    command.arg(target);
    command
}

pub struct MacTokenVault;

impl TokenVault for MacTokenVault {
    fn save_refresh_token(&mut self, account_id: &str, refresh_token: &str) -> Result<(), String> {
        let _ = security(&[
            "delete-generic-password",
            "-s",
            "antigravity-switcher",
            "-a",
            account_id,
        ]);
        let script = add_generic_password_script(
            "antigravity-switcher",
            account_id,
            refresh_token,
            &["-U"],
        )?;
        let output = security_stdin(&script)?;
        command_ok(&output, "Không lưu được refresh token vào Keychain.")
    }

    fn load_refresh_token(&self, account_id: &str) -> Result<String, String> {
        let output = security(&[
            "find-generic-password",
            "-s",
            "antigravity-switcher",
            "-a",
            account_id,
            "-w",
        ])?;
        if !output.status.success() {
            return Err("Không có refresh token trong Keychain.".into());
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    fn delete_refresh_token(&mut self, account_id: &str) -> Result<(), String> {
        let output = security(&[
            "delete-generic-password",
            "-s",
            "antigravity-switcher",
            "-a",
            account_id,
        ])?;
        if output.status.success() || stderr_says_missing(&output) {
            return Ok(());
        }
        Err(format!(
            "Keychain từ chối xóa. {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

pub struct GoogleRefresher;

impl TokenRefresher for GoogleRefresher {
    fn refresh_session(&self, refresh_token: &str) -> Result<FreshSession, String> {
        match refresh_access_session(refresh_token) {
            Ok(fresh_session) => Ok(fresh_session),
            Err(RefreshFailure::Relogin(message)) => Err(format!("relogin:{message}")),
            Err(RefreshFailure::KeepSnapshot(message)) => Err(message),
        }
    }
}

pub struct MacIdeProcess;

impl MacIdeProcess {
    pub fn new() -> Self {
        Self
    }
}

impl IdeProcess for MacIdeProcess {
    fn is_installed(&self) -> bool {
        Path::new(launch_path(installed_switch_process())).exists()
    }

    fn version_text(&self) -> Option<String> {
        read_bundle_version(launch_path(installed_switch_process()))
    }

    fn prefers_sqlite(&self) -> bool {
        installed_switch_process() == SwitchProcessKind::Ide
    }

    fn uses_standalone_store(&self) -> bool {
        installed_switch_process() == SwitchProcessKind::AntigravityApp
    }

    fn is_running(&self) -> bool {
        !running_quit_targets().is_empty()
    }

    fn quit(&self) -> Result<(), String> {
        let quit_targets = running_quit_targets();
        for process_kind in &quit_targets {
            let _ = Command::new("osascript")
                .args(["-e", &quit_script(*process_kind)])
                .output();
        }
        if wait_until(PROCESS_WAIT, || running_quit_targets().is_empty()) {
            Ok(())
        } else {
            Err(format!("{} vẫn đang chạy.", quit_target_label(&running_quit_targets())))
        }
    }

    fn launch(&self) -> Result<(), String> {
        let ide_installed = Path::new(ANTIGRAVITY_IDE_APP_PATH).exists();
        let launch_targets = processes_to_launch(installed_switch_process(), ide_installed);
        for process_kind in launch_targets {
            let status = clean_open_command(launch_path(process_kind))
                .status()
                .map_err(|error| error.to_string())?;
            let product_name = match process_kind {
                SwitchProcessKind::AntigravityApp => "Antigravity",
                SwitchProcessKind::Ide => "Antigravity IDE",
            };
            if !status.success() {
                return Err(format!("Không mở được {product_name}."));
            }
            if !wait_until(PROCESS_WAIT, || process_is_running(process_kind)) {
                return Err(format!("{product_name} không xuất hiện sau khi mở."));
            }
            if !stays_running(LAUNCH_STABILITY_WAIT, || process_is_running(process_kind)) {
                return Err(format!("{product_name} đã thoát ngay sau khi mở."));
            }
        }
        Ok(())
    }
}

pub struct MacIdeSession {
    home_dir: PathBuf,
}

impl MacIdeSession {
    pub fn new() -> Self {
        Self {
            home_dir: home_dir(),
        }
    }
}

impl Default for MacIdeSession {
    fn default() -> Self {
        Self::new()
    }
}

impl IdeSession for MacIdeSession {
    fn sqlite_file_exists(&self) -> bool {
        ide_state_database(&self.home_dir).is_file()
    }

    fn read_backup(&self, target: SessionTarget) -> Result<Option<String>, String> {
        match target {
            SessionTarget::Keychain => read_antigravity_keychain(),
            SessionTarget::Sqlite => read_sqlite_oauth_token(&ide_state_database(&self.home_dir)),
            SessionTarget::Standalone => {
                let keychain_value = read_antigravity_keychain()?;
                let jetski_file = read_jetski_token_file(&jetski_token_path(&self.home_dir))?;
                Ok(Some(encode_standalone_backup(
                    keychain_value.as_deref(),
                    jetski_file.as_deref(),
                )))
            }
        }
    }

    fn write_session(&self, target: SessionTarget, fresh_session: &FreshSession) -> Result<(), String> {
        match target {
            SessionTarget::Keychain => write_antigravity_keychain(fresh_session),
            SessionTarget::Sqlite => write_ide_sqlite(&self.home_dir, fresh_session),
            SessionTarget::Standalone => {
                write_antigravity_keychain(fresh_session)?;
                let token_path = jetski_token_path(&self.home_dir);
                let token_file = encode_jetski_token_file(
                    &fresh_session.access_token,
                    &fresh_session.refresh_token,
                    &fresh_session.expiry_rfc3339,
                    fresh_session.id_token.as_deref(),
                );
                write_jetski_token_file(&token_path, &token_file)
            }
        }
    }

    fn restore_backup(&self, target: SessionTarget, backup_value: Option<&str>) -> Result<(), String> {
        match target {
            SessionTarget::Keychain => restore_antigravity_keychain(backup_value),
            SessionTarget::Sqlite => {
                let path = ide_state_database(&self.home_dir);
                if !path.is_file() {
                    return Ok(());
                }
                match backup_value {
                    Some(value) => replace_sqlite_oauth_token(&path, value),
                    None => Ok(()),
                }
            }
            SessionTarget::Standalone => {
                let (keychain_value, jetski_file) = backup_value
                    .map(decode_standalone_backup)
                    .unwrap_or((None, None));
                restore_antigravity_keychain(keychain_value.as_deref())?;
                restore_jetski_file(&jetski_token_path(&self.home_dir), jetski_file.as_deref())
            }
        }
    }
}

pub fn app_support_dir() -> PathBuf {
    home_dir().join("Library/Application Support/Antigravity Switcher")
}

pub fn executable_belongs_to_ide(command_line: &str) -> bool {
    command_line.contains("/Antigravity IDE.app/Contents/MacOS/")
}

pub fn executable_belongs_to_antigravity_app(command_line: &str) -> bool {
    command_line.contains("/Antigravity.app/Contents/")
}

pub fn browser_launch_args(url: &str) -> Vec<String> {
    vec!["-a".to_string(), "Google Chrome".to_string(), url.to_string()]
}

pub fn open_browser(url: &str) -> bool {
    let chrome_opened = Command::new("open")
        .args(browser_launch_args(url))
        .status()
        .map(|status| status.success())
        .unwrap_or(false);
    if chrome_opened {
        return true;
    }
    Command::new("open")
        .arg(url)
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

pub fn refresh_access_session(refresh_token: &str) -> Result<FreshSession, RefreshFailure> {
    let (client_id, client_secret) = oauth_client_from_env().map_err(RefreshFailure::KeepSnapshot)?;
    let client = http_client().map_err(RefreshFailure::KeepSnapshot)?;
    let response = client
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
        ])
        .send();
    let response = match response {
        Ok(response) => response,
        Err(error) => return Err(RefreshFailure::KeepSnapshot(error.to_string())),
    };
    let status_code = response.status().as_u16();
    let body_text = response.text().unwrap_or_default();
    if !(200..300).contains(&status_code) {
        return Err(classify_refresh_failure(Some(status_code), &body_text));
    }
    parse_token_body(&body_text, refresh_token).map_err(RefreshFailure::KeepSnapshot)
}

pub fn exchange_auth_code(
    auth_code: &str,
    redirect_uri: &str,
) -> Result<FreshSession, String> {
    let (client_id, client_secret) = oauth_client_from_env()?;
    let client = http_client()?;
    let response = client
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("client_id", client_id.as_str()),
            ("client_secret", client_secret.as_str()),
            ("code", auth_code),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .map_err(|error| error.to_string())?;
    let status_code = response.status().as_u16();
    let body_text = response.text().unwrap_or_default();
    if !(200..300).contains(&status_code) {
        return Err(format!("Đổi mã đăng nhập lỗi: {body_text}"));
    }
    parse_token_body(&body_text, "")
}

pub fn fetch_user_email(access_token: &str) -> Result<String, String> {
    let client = http_client()?;
    let response = client
        .get("https://www.googleapis.com/oauth2/v2/userinfo")
        .bearer_auth(access_token)
        .send()
        .map_err(|error| error.to_string())?;
    let body_text = response.text().map_err(|error| error.to_string())?;
    let payload: serde_json::Value = serde_json::from_str(&body_text).map_err(|error| error.to_string())?;
    payload
        .get("email")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|email| !email.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "Google không trả email.".into())
}

pub fn fetch_quota_snapshot(access_token: &str) -> Result<(Vec<QuotaRow>, Option<String>), String> {
    let client = http_client()?;
    let client_version = active_client_version();
    let (tier, project_id) = fetch_code_assist_info(&client, access_token, &client_version);
    let summary_result = post_cloud_code_json(
        &client,
        access_token,
        &QUOTA_SUMMARY_HOSTS,
        &serde_json::json!({}),
        &client_version,
    );
    let models_result = post_cloud_code_json(
        &client,
        access_token,
        &MODEL_CATALOG_HOSTS,
        &fetch_available_models_body(project_id.as_deref()),
        &client_version,
    );
    let quota_rows = match (summary_result, models_result) {
        (Ok(summary_body), models_res) => {
            quota_rows_from_sources(models_res.as_deref().ok(), &summary_body)?
        }
        (Err(_), Ok(models_body)) => quota_rows_from_catalog_only(&models_body)?,
        (Err(summary_err), Err(_)) => return Err(summary_err),
    };
    Ok((quota_rows, tier))
}

fn active_client_version() -> String {
    read_bundle_version(launch_path(installed_switch_process()))
        .unwrap_or_else(|| ANTIGRAVITY_CLIENT_VERSION.to_string())
}

fn post_cloud_code_json(
    client: &reqwest::blocking::Client,
    access_token: &str,
    endpoints: &[&str],
    body: &serde_json::Value,
    client_version: &str,
) -> Result<String, String> {
    let mut last_error = "Không gọi được hạn mức.".to_string();
    for endpoint in endpoints {
        match client
            .post(*endpoint)
            .bearer_auth(access_token)
            .header(
                reqwest::header::USER_AGENT,
                antigravity_user_agent(client_version),
            )
            .json(body)
            .send()
        {
            Ok(response) if response.status().is_success() => {
                return response.text().map_err(|error| error.to_string());
            }
            Ok(response) => {
                last_error = format!("Hạn mức trả {}", response.status());
            }
            Err(error) => last_error = error.to_string(),
        }
    }
    Err(last_error)
}

pub fn apply_quota_refresh<V: TokenVault>(
    store: &Mutex<AccountStore<V>>,
    account_id: &str,
) -> Result<AccountRecord, String> {
    let token_result = {
        let store = store.lock().map_err(|error| error.to_string())?;
        if store.read_record(account_id).is_err() {
            return Err(format!("Không thấy tài khoản {account_id}."));
        }
        store.load_refresh_token(account_id)
    };
    let outcome = match token_result {
        Ok(refresh_token) => fetch_quota_outcome(&refresh_token),
        Err(error) => QuotaOutcome {
            refreshed_token: None,
            result: QuotaResult::Relogin(error),
        },
    };
    let refreshed_at = chrono::Utc::now().to_rfc3339();
    let (record, notice) = {
        let mut store = store.lock().map_err(|error| error.to_string())?;
        commit_quota_outcome(&mut store, account_id, outcome, &refreshed_at)?
    };
    if let Some(notice) = notice {
        send_refresh_notice(&record.email, &notice);
    }
    Ok(record)
}

fn fetch_quota_outcome(refresh_token: &str) -> QuotaOutcome {
    let fresh_session = match refresh_access_session(refresh_token) {
        Ok(session) => session,
        Err(failure) => {
            return QuotaOutcome {
                refreshed_token: None,
                result: refresh_failure_result(failure),
            }
        }
    };
    let result = match fetch_quota_snapshot(&fresh_session.access_token) {
        Ok((quota, tier)) => QuotaResult::Fetched { quota, tier },
        Err(error) => refresh_failure_result(classify_refresh_failure(None, &error)),
    };
    QuotaOutcome {
        refreshed_token: Some(fresh_session.refresh_token),
        result,
    }
}

fn refresh_failure_result(failure: RefreshFailure) -> QuotaResult {
    match failure {
        RefreshFailure::Relogin(message) => QuotaResult::Relogin(message),
        RefreshFailure::KeepSnapshot(message) => QuotaResult::KeepSnapshot(message),
    }
}

fn send_refresh_notice(email: &str, notice: &RefreshNotice) {
    let message = match notice {
        RefreshNotice::SessionExpired => {
            format!("⚠️ Phiên đăng nhập của tài khoản {email} đã hết hạn. Vui lòng đăng nhập lại!")
        }
        RefreshNotice::TierDowngraded { old_tier, new_tier } => format!(
            "⚠️ Cảnh báo: Tài khoản {email} đã bị hạ cấp gói cước ({old_tier} → {new_tier})! Vui lòng kiểm tra lại gói Google."
        ),
    };
    crate::notify::send_notification("Antigravity Switcher", &message);
}

fn fetch_code_assist_info(
    client: &reqwest::blocking::Client,
    access_token: &str,
    client_version: &str,
) -> (Option<String>, Option<String>) {
    for endpoint in TIER_HOSTS {
        let Ok(response) = client
            .post(endpoint)
            .bearer_auth(access_token)
            .header(
                reqwest::header::USER_AGENT,
                antigravity_user_agent(client_version),
            )
            .json(&load_code_assist_body())
            .send()
        else {
            continue;
        };
        if !response.status().is_success() {
            continue;
        }
        let body_text = response.text().unwrap_or_default();
        let (tier, project_id) = parse_load_code_assist(&body_text);
        if tier.is_some() || project_id.is_some() {
            return (tier, project_id);
        }
    }
    (None, None)
}

fn parse_token_body(body_text: &str, previous_refresh_token: &str) -> Result<FreshSession, String> {
    let payload: serde_json::Value = serde_json::from_str(body_text).map_err(|error| error.to_string())?;
    let access_token = payload
        .get("access_token")
        .and_then(|value| value.as_str())
        .filter(|value| !value.is_empty())
        .ok_or("Google không trả access token.")?
        .to_string();
    let refresh_token = payload
        .get("refresh_token")
        .and_then(|value| value.as_str())
        .filter(|value| !value.is_empty())
        .unwrap_or(previous_refresh_token)
        .to_string();
    if refresh_token.is_empty() {
        return Err("Google không trả refresh token.".into());
    }
    let expires_in = payload.get("expires_in").and_then(|value| value.as_i64()).unwrap_or(3600);
    let expiry_rfc3339 = (chrono::Utc::now() + chrono::Duration::seconds(expires_in)).to_rfc3339();
    let id_token = payload
        .get("id_token")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    Ok(FreshSession {
        access_token,
        refresh_token,
        expiry_rfc3339,
        id_token,
    })
}

fn write_antigravity_keychain(fresh_session: &FreshSession) -> Result<(), String> {
    let secret = encode_keychain_value(
        &fresh_session.access_token,
        &fresh_session.refresh_token,
        &fresh_session.expiry_rfc3339,
        fresh_session.id_token.as_deref(),
    );
    let _ = security(&["delete-generic-password", "-s", "gemini", "-a", "antigravity"]);
    // -A lets the Antigravity app read this item without an extra prompt.
    let script = add_generic_password_script("gemini", "antigravity", &secret, &["-A"])?;
    let output = security_stdin(&script)?;
    command_ok(&output, "Không ghi được phiên vào Keychain của Antigravity.")
}

fn read_antigravity_keychain() -> Result<Option<String>, String> {
    let output = security(&["find-generic-password", "-s", "gemini", "-a", "antigravity", "-w"])?;
    if !output.status.success() {
        return Ok(None);
    }
    let secret = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if secret.is_empty() {
        Ok(None)
    } else {
        Ok(Some(secret))
    }
}

fn restore_antigravity_keychain(backup_value: Option<&str>) -> Result<(), String> {
    let _ = security(&["delete-generic-password", "-s", "gemini", "-a", "antigravity"]);
    let Some(backup_value) = backup_value else {
        return Ok(());
    };
    let script = add_generic_password_script("gemini", "antigravity", backup_value, &["-A"])?;
    let output = security_stdin(&script)?;
    command_ok(&output, "Không khôi phục được phiên cũ.")
}

fn process_command_matches(matcher: impl Fn(&str) -> bool) -> bool {
    let output = Command::new("ps").args(["-ax", "-o", "command="]).output();
    match output {
        Ok(output) => String::from_utf8_lossy(&output.stdout).lines().any(matcher),
        Err(_) => false,
    }
}

fn ide_process_is_running() -> bool {
    process_command_matches(executable_belongs_to_ide)
}

fn antigravity_app_is_running() -> bool {
    process_command_matches(executable_belongs_to_antigravity_app)
}

fn process_is_running(process_kind: SwitchProcessKind) -> bool {
    match process_kind {
        SwitchProcessKind::AntigravityApp => antigravity_app_is_running(),
        SwitchProcessKind::Ide => ide_process_is_running(),
    }
}

fn running_quit_targets() -> Vec<SwitchProcessKind> {
    processes_to_quit(
        installed_switch_process(),
        antigravity_app_is_running(),
        ide_process_is_running(),
    )
}

fn quit_target_label(quit_targets: &[SwitchProcessKind]) -> String {
    quit_targets
        .iter()
        .map(|process_kind| match process_kind {
            SwitchProcessKind::AntigravityApp => "Antigravity",
            SwitchProcessKind::Ide => "Antigravity IDE",
        })
        .collect::<Vec<_>>()
        .join(" và ")
}

fn read_bundle_version(app_path: &str) -> Option<String> {
    let output = Command::new("defaults")
        .args([
            "read",
            &format!("{app_path}/Contents/Info"),
            "CFBundleShortVersionString",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let version_text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if version_text.is_empty() {
        None
    } else {
        Some(version_text)
    }
}

fn write_ide_sqlite(home_dir: &Path, fresh_session: &FreshSession) -> Result<(), String> {
    let path = ide_state_database(home_dir);
    let token_value = encode_sqlite_token_value(
        &fresh_session.access_token,
        &fresh_session.refresh_token,
        &fresh_session.expiry_rfc3339,
    );
    replace_sqlite_oauth_token(&path, &token_value)
}

fn restore_jetski_file(path: &Path, backup_value: Option<&str>) -> Result<(), String> {
    match backup_value {
        Some(value) => write_jetski_token_file(path, value),
        None => {
            if path.is_file() {
                std::fs::remove_file(path).map_err(|error| error.to_string())?;
            }
            Ok(())
        }
    }
}

pub fn logged_in_session() -> Option<(String, Option<String>)> {
    match installed_switch_process() {
        SwitchProcessKind::AntigravityApp => {
            let keychain_value = read_antigravity_keychain().ok().flatten();
            let jetski_file = read_jetski_token_file(&jetski_token_path(&home_dir()))
                .ok()
                .flatten();
            let refresh_token =
                refresh_token_from_live_stores(keychain_value.as_deref(), jetski_file.as_deref())?;
            let email = email_from_live_stores(keychain_value.as_deref(), jetski_file.as_deref());
            Some((refresh_token, email))
        }
        SwitchProcessKind::Ide => {
            let encoded = read_sqlite_oauth_token(&ide_state_database(&home_dir()))
                .ok()
                .flatten()?;
            let refresh_token = crate::session::refresh_token_from_oauth_value(&encoded)?;
            Some((refresh_token, None))
        }
    }
}

pub fn align_store_with_live_session<V: TokenVault>(
    store: &mut AccountStore<V>,
) -> Result<bool, String> {
    static RESOLVED_LIVE_EMAIL: OnceLock<Mutex<Option<(String, Option<String>)>>> = OnceLock::new();
    let Some((live_token, offline_email)) = logged_in_session() else {
        return Ok(false);
    };
    store.align_current_session(Some(&live_token), offline_email.as_deref())?;
    if store.current_account_id()?.is_none() && offline_email.is_none() {
        let live_fp = token_fingerprint(&live_token);
        let cache = RESOLVED_LIVE_EMAIL.get_or_init(|| Mutex::new(None));
        let cached_email = cache
            .lock()
            .ok()
            .and_then(|guard| {
                guard
                    .as_ref()
                    .filter(|(fp, _)| fp == &live_fp)
                    .map(|(_, email)| email.clone())
            });
        let resolved_email = match cached_email {
            Some(email) => email,
            None => {
                let fetched = refresh_access_session(&live_token)
                    .ok()
                    .and_then(|fresh| fetch_user_email(&fresh.access_token).ok());
                if let Ok(mut guard) = cache.lock() {
                    *guard = Some((live_fp, fetched.clone()));
                }
                fetched
            }
        };
        if let Some(email) = resolved_email {
            store.align_current_session(Some(&live_token), Some(&email))?;
        }
    }
    Ok(true)
}

fn wait_until(limit: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    condition()
}

fn stays_running(duration: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < duration {
        std::thread::sleep(Duration::from_millis(150));
        if !condition() {
            return false;
        }
    }
    condition()
}

fn home_dir() -> PathBuf {
    PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| "/tmp".into()))
}

fn http_client() -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| error.to_string())
}

fn security(args: &[&str]) -> Result<std::process::Output, String> {
    Command::new("security")
        .args(args)
        .output()
        .map_err(|error| error.to_string())
}

/// The secret stays on stdin. `security -w` would put it in the process list.
fn security_stdin(script: &str) -> Result<std::process::Output, String> {
    let mut child = Command::new("security")
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| error.to_string())?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or("Không mở được stdin của security.")?;
    stdin.write_all(script.as_bytes()).map_err(|error| error.to_string())?;
    if !script.ends_with('\n') {
        stdin.write_all(b"\n").map_err(|error| error.to_string())?;
    }
    drop(stdin);
    child.wait_with_output().map_err(|error| error.to_string())
}

fn add_generic_password_script(
    service: &str,
    account: &str,
    secret: &str,
    extra_flags: &[&str],
) -> Result<String, String> {
    if [service, account, secret]
        .into_iter()
        .any(|value| value.chars().any(char::is_whitespace))
        || extra_flags.iter().any(|flag| flag.chars().any(char::is_whitespace))
    {
        return Err("Mật khẩu Keychain chứa khoảng trắng.".into());
    }
    let mut command = format!("add-generic-password -s {service} -a {account} -w {secret}");
    for flag in extra_flags {
        command.push(' ');
        command.push_str(flag);
    }
    Ok(command)
}

fn command_ok(output: &std::process::Output, fallback: &str) -> Result<(), String> {
    if output.status.success() {
        Ok(())
    } else {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        if detail.is_empty() {
            Err(fallback.into())
        } else {
            Err(format!("{fallback} {detail}"))
        }
    }
}

fn stderr_says_missing(output: &std::process::Output) -> bool {
    let detail = String::from_utf8_lossy(&output.stderr).to_lowercase();
    detail.contains("could not be found") || detail.contains("item not found")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relaunch_opens_only_the_ide_when_installed() {
        assert_eq!(
            processes_to_launch(SwitchProcessKind::AntigravityApp, true),
            vec![SwitchProcessKind::Ide]
        );
        assert_eq!(
            processes_to_launch(SwitchProcessKind::Ide, true),
            vec![SwitchProcessKind::Ide]
        );
        assert_eq!(
            processes_to_launch(SwitchProcessKind::AntigravityApp, false),
            vec![SwitchProcessKind::AntigravityApp]
        );
    }

    #[test]
    fn launch_env_filter_strips_electron_and_ide_vars() {
        for key in [
            "ELECTRON_RUN_AS_NODE",
            "ELECTRON_NO_ASAR",
            "VSCODE_IPC_HOOK",
            "VSCODE_PID",
            "ANTIGRAVITY_CONVERSATION_ID",
            "JETSKI_APP_DATA_DIR",
            "AGY_ENABLE_HUB",
        ] {
            assert!(should_strip_launch_env_key(key), "expected strip for {key}");
        }
        for key in ["HOME", "PATH", "USER", "TMPDIR", "SHELL"] {
            assert!(!should_strip_launch_env_key(key), "unexpected strip for {key}");
        }
    }

    #[test]
    fn stays_running_detects_early_exit() {
        let mut checks = 0;
        assert!(stays_running(Duration::from_millis(200), || {
            checks += 1;
            true
        }));
        assert!(checks >= 1);

        let mut fast_exit_checks = 0;
        assert!(!stays_running(Duration::from_millis(500), || {
            fast_exit_checks += 1;
            fast_exit_checks < 2
        }));
        assert_eq!(fast_exit_checks, 2);
    }

    #[test]
    fn switching_the_app_also_quits_a_running_ide() {
        assert_eq!(
            processes_to_quit(SwitchProcessKind::AntigravityApp, true, true),
            vec![SwitchProcessKind::Ide, SwitchProcessKind::AntigravityApp]
        );
        assert_eq!(
            processes_to_quit(SwitchProcessKind::AntigravityApp, false, true),
            vec![SwitchProcessKind::Ide]
        );
        assert_eq!(
            processes_to_quit(SwitchProcessKind::AntigravityApp, true, false),
            vec![SwitchProcessKind::AntigravityApp]
        );
        assert_eq!(
            processes_to_quit(SwitchProcessKind::Ide, false, true),
            vec![SwitchProcessKind::Ide]
        );
    }

    #[test]
    fn installed_antigravity_app_is_the_switch_process() {
        assert_eq!(
            switch_process_kind(true, true),
            SwitchProcessKind::AntigravityApp
        );
        assert_eq!(switch_process_kind(false, true), SwitchProcessKind::Ide);
        assert_eq!(
            switch_process_kind(false, false),
            SwitchProcessKind::AntigravityApp
        );
    }

    #[test]
    fn antigravity_app_process_line_includes_the_language_server() {
        assert!(executable_belongs_to_antigravity_app(
            "/Applications/Antigravity.app/Contents/MacOS/Antigravity"
        ));
        assert!(executable_belongs_to_antigravity_app(
            "/Applications/Antigravity.app/Contents/Resources/bin/language_server --app_data_dir antigravity"
        ));
        assert!(!executable_belongs_to_antigravity_app(
            "/Applications/Antigravity IDE.app/Contents/MacOS/Electron"
        ));
    }

    #[test]
    fn ide_process_match_uses_the_app_executable() {
        assert!(executable_belongs_to_ide(
            "/Applications/Antigravity IDE.app/Contents/MacOS/Electron"
        ));
        assert!(!executable_belongs_to_ide(
            "/Applications/Antigravity.app/Contents/MacOS/Antigravity"
        ));
        assert!(!executable_belongs_to_ide("Antigravity IDE"));
    }

    #[test]
    fn browser_launch_targets_google_chrome() {
        assert_eq!(
            browser_launch_args("https://accounts.google.com/o/oauth2/v2/auth"),
            vec![
                "-a".to_string(),
                "Google Chrome".to_string(),
                "https://accounts.google.com/o/oauth2/v2/auth".to_string(),
            ]
        );
    }

    #[test]
    fn keychain_add_script_keeps_the_secret_out_of_the_argument_list() {
        let script = add_generic_password_script(
            "antigravity-switcher",
            "account-1",
            "secret+/=test",
            &["-U"],
        )
        .unwrap();
        assert_eq!(
            script,
            "add-generic-password -s antigravity-switcher -a account-1 -w secret+/=test -U"
        );
        assert!(add_generic_password_script("svc", "acct", "has space", &[]).is_err());
    }
}
