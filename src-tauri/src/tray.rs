use std::sync::atomic::{AtomicBool, Ordering};

use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::{switch_saved_account, AppState};

pub const TRAY_ID: &str = "main";
const ACCOUNT_PREFIX: &str = "account:";

static SWITCH_IN_PROGRESS: AtomicBool = AtomicBool::new(false);

struct TrayCopy {
    show: &'static str,
    refresh_current: &'static str,
    quit: &'static str,
    empty: &'static str,
    relogin_suffix: &'static str,
    switch_failed_prefix: &'static str,
}

fn tray_copy(locale: &str) -> TrayCopy {
    if locale == "en" {
        TrayCopy {
            show: "Open window",
            refresh_current: "Refresh active quota",
            quit: "Quit",
            empty: "No accounts",
            relogin_suffix: "(sign in again)",
            switch_failed_prefix: "Could not switch account",
        }
    } else {
        TrayCopy {
            show: "Mở cửa sổ",
            refresh_current: "Làm mới hạn mức",
            quit: "Thoát",
            empty: "Chưa có tài khoản",
            relogin_suffix: "(đăng nhập lại)",
            switch_failed_prefix: "Không thể đổi tài khoản",
        }
    }
}

fn ui_locale(app: &AppHandle) -> String {
    app.state::<AppState>()
        .store
        .lock()
        .map(|store| store.read_ui_locale())
        .unwrap_or_else(|_| "vi".to_string())
}

pub fn install(app: &tauri::App) -> tauri::Result<()> {
    let copy = tray_copy(&ui_locale(app.handle()));
    let show_item = MenuItem::with_id(app, "show", copy.show, true, None::<&str>)?;
    let refresh_item = MenuItem::with_id(app, "refresh_current", copy.refresh_current, true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", copy.quit, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &refresh_item, &quit_item])?;
    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| handle_menu(app, event.id.as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    refresh(app.handle());
    Ok(())
}

pub fn refresh(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let _ = apply_menu(&app);
    });
}

fn handle_menu(app: &AppHandle, item_id: &str) {
    match item_id {
        "quit" => app.exit(0),
        "show" => show_main_window(app),
        "refresh_current" => {
            let app = app.clone();
            std::thread::spawn(move || {
                crate::scheduler::refresh_current_account_now(&app);
            });
        }
        _ => {
            let Some(account_id) = item_id.strip_prefix(ACCOUNT_PREFIX) else {
                return;
            };
            let account_id = account_id.to_string();
            let app = app.clone();
            std::thread::spawn(move || switch_from_tray(app, account_id));
        }
    }
}

fn switch_from_tray(app: AppHandle, account_id: String) {
    let already_current = app
        .state::<AppState>()
        .store
        .lock()
        .ok()
        .and_then(|store| store.current_account_id().ok().flatten());
    if already_current.as_deref() == Some(account_id.as_str()) {
        return;
    }
    if SWITCH_IN_PROGRESS
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    if let Err(error) = switch_saved_account(&app, &account_id) {
        let copy = tray_copy(&ui_locale(&app));
        let detail = extract_error_message(&error);
        crate::notify::send_notification(
            "Antigravity Switcher",
            &format!("{}: {detail}", copy.switch_failed_prefix),
        );
    }
    let _ = app.emit("accounts-changed", ());
    let _ = apply_menu(&app);
    SWITCH_IN_PROGRESS.store(false, Ordering::SeqCst);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WarningReason {
    NeedsRelogin,
    TierDowngraded,
    CriticalQuota,
}

pub fn account_warning_status(record: &crate::account_store::AccountRecord) -> Option<WarningReason> {
    if record.needs_relogin {
        Some(WarningReason::NeedsRelogin)
    } else if record.tier_downgraded {
        Some(WarningReason::TierDowngraded)
    } else if crate::quota::has_critical_quota(&record.quota) {
        Some(WarningReason::CriticalQuota)
    } else {
        None
    }
}

fn apply_menu(app: &AppHandle) -> Result<(), String> {
    let (account_rows, current_account_id, current_warning, current_email, current_summary) = {
        let state = app.state::<AppState>();
        let store = state.store.lock().map_err(|error| error.to_string())?;
        let current_account_id = store.current_account_id().unwrap_or(None);
        let current_record = current_account_id
            .as_deref()
            .and_then(|id| store.read_record(id).ok());
        let current_warning = current_record.as_ref().and_then(account_warning_status);
        let current_email = current_record.as_ref().map(|record| record.email.clone());
        let current_summary = current_record
            .as_ref()
            .and_then(|record| quota_summary_from_rows(&record.quota));
        let account_rows = store
            .list_accounts()
            .unwrap_or_default()
            .into_iter()
            .map(|record| {
                (
                    record.id,
                    record.email,
                    record.label,
                    record.quota,
                    record.needs_relogin,
                )
            })
            .collect::<Vec<_>>();
        (
            account_rows,
            current_account_id,
            current_warning,
            current_email,
            current_summary,
        )
    };
    update_tray_icon_state(app, current_warning);
    update_tray_status_summary(app, current_warning, current_email.as_deref(), current_summary);
    let copy = tray_copy(&ui_locale(app));

    let show_item = MenuItem::with_id(app, "show", copy.show, true, None::<&str>).map_err(|error| error.to_string())?;
    let refresh_item = MenuItem::with_id(
        app,
        "refresh_current",
        copy.refresh_current,
        current_account_id.is_some(),
        None::<&str>,
    )
    .map_err(|error| error.to_string())?;
    let quit_item = MenuItem::with_id(app, "quit", copy.quit, true, None::<&str>).map_err(|error| error.to_string())?;
    let top_separator = PredefinedMenuItem::separator(app).map_err(|error| error.to_string())?;
    let bottom_separator = PredefinedMenuItem::separator(app).map_err(|error| error.to_string())?;
    let empty_item = MenuItem::with_id(app, "empty", copy.empty, false, None::<&str>).map_err(|error| error.to_string())?;
    let mut account_items = Vec::new();
    for (account_id, email, label, quota, needs_relogin) in &account_rows {
        let is_current = current_account_id.as_deref() == Some(account_id.as_str());
        let item_label = tray_account_label(
            email,
            label.as_deref(),
            quota,
            *needs_relogin,
            copy.relogin_suffix,
        );
        account_items.push(CheckMenuItem::with_id(
            app,
            format!("{ACCOUNT_PREFIX}{account_id}"),
            item_label,
            !needs_relogin,
            is_current,
            None::<&str>,
        ).map_err(|error| error.to_string())?);
    }

    let mut menu_refs: Vec<&dyn IsMenuItem<_>> = vec![&show_item, &refresh_item, &top_separator];
    if account_items.is_empty() {
        menu_refs.push(&empty_item);
    }
    for account_item in &account_items {
        menu_refs.push(account_item);
    }
    menu_refs.push(&bottom_separator);
    menu_refs.push(&quit_item);
    let menu = Menu::with_items(app, &menu_refs).map_err(|error| error.to_string())?;
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        tray.set_menu(Some(menu)).map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub fn quota_summary_from_rows(quota: &[crate::quota::QuotaRow]) -> Option<(&'static str, i32)> {
    let min_5h = quota
        .iter()
        .filter(|row| !row.disabled && row.window == "5h")
        .map(|row| row.percent_remaining)
        .min();
    if let Some(pct) = min_5h {
        return Some(("5H", pct.clamp(0, 100)));
    }
    let min_weekly = quota
        .iter()
        .filter(|row| !row.disabled && row.window == "weekly")
        .map(|row| row.percent_remaining)
        .min();
    min_weekly.map(|pct| ("W", pct.clamp(0, 100)))
}

pub fn tray_account_label(
    email: &str,
    label: Option<&str>,
    quota: &[crate::quota::QuotaRow],
    needs_relogin: bool,
    relogin_suffix: &str,
) -> String {
    let safe_email = email.replace('&', "&&");
    let clean_label = label
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.replace('&', "&&"));
    let prefix = match clean_label {
        Some(tag) => format!("[{tag}] {safe_email}"),
        None => safe_email,
    };
    if needs_relogin {
        format!("{prefix} {relogin_suffix}")
    } else if let Some((window, pct)) = quota_summary_from_rows(quota) {
        format!("{prefix} ({window}: {pct}%)")
    } else {
        prefix
    }
}

pub fn extract_error_message(raw_error: &str) -> String {
    serde_json::from_str::<serde_json::Value>(raw_error)
        .ok()
        .and_then(|value| {
            value
                .get("message")
                .and_then(|item| item.as_str())
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| raw_error.trim().to_string())
}

fn update_tray_status_summary(
    app: &AppHandle,
    warning: Option<WarningReason>,
    current_email: Option<&str>,
    summary: Option<(&'static str, i32)>,
) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    #[cfg(target_os = "macos")]
    {
        let title_text = summary.map(|(_, pct)| format!("{pct}%")).unwrap_or_default();
        let _ = tray.set_title(Some(title_text));
    }
    if warning.is_none() {
        let tooltip = match (current_email, summary) {
            (Some(email), Some((window, pct))) => format!("Antigravity Switcher — {email} ({window}: {pct}%)"),
            (Some(email), None) => format!("Antigravity Switcher — {email}"),
            _ => "Antigravity Switcher".to_string(),
        };
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

pub fn update_tray_icon_state(app: &AppHandle, warning: Option<WarningReason>) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let is_warning = warning.is_some();
        let icon_bytes: &[u8] = if is_warning {
            include_bytes!("../icons/warning-32x32.png")
        } else {
            include_bytes!("../icons/32x32.png")
        };
        if let Ok(img) = tauri::image::Image::from_bytes(icon_bytes) {
            let _ = tray.set_icon(Some(img));
        }
        let locale = ui_locale(app);
        let tooltip = match warning {
            Some(WarningReason::NeedsRelogin) => {
                if locale == "en" {
                    "Antigravity Switcher: Current account expired, please sign in again!"
                } else {
                    "Antigravity Switcher: Tài khoản hiện tại đã hết hạn, vui lòng đăng nhập lại!"
                }
            }
            Some(WarningReason::TierDowngraded) => {
                if locale == "en" {
                    "Antigravity Switcher: Current account tier was downgraded to FREE!"
                } else {
                    "Antigravity Switcher: Tài khoản hiện tại đã bị hạ cấp xuống FREE!"
                }
            }
            Some(WarningReason::CriticalQuota) => {
                if locale == "en" {
                    "Antigravity Switcher: 5H quota low (≤ 5%), please switch account!"
                } else {
                    "Antigravity Switcher: Hạn mức 5H sắp hết (≤ 5%), vui lòng đổi tài khoản!"
                }
            }
            None => "Antigravity Switcher",
        };
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

#[cfg(test)]
mod tests {
    use super::{extract_error_message, quota_summary_from_rows, tray_account_label, tray_copy};
    use crate::quota::QuotaRow;

    fn sample_row(window: &str, pct: i32, disabled: bool) -> QuotaRow {
        QuotaRow {
            model_name: "Gemini".into(),
            window: window.into(),
            percent_remaining: pct,
            reset_at: String::new(),
            pool_group: None,
            is_primary: true,
            disabled,
        }
    }

    #[test]
    fn english_tray_uses_english_labels() {
        let copy = tray_copy("en");
        assert_eq!(copy.show, "Open window");
        assert_eq!(copy.refresh_current, "Refresh active quota");
        assert_eq!(copy.quit, "Quit");
        assert_eq!(
            tray_account_label("a&b@example.com", None, &[], true, copy.relogin_suffix),
            "a&&b@example.com (sign in again)"
        );
        assert_eq!(tray_copy("vi").empty, "Chưa có tài khoản");
    }

    #[test]
    fn tray_label_includes_tag_and_minimum_active_quota() {
        let rows = vec![
            sample_row("5h", 82, false),
            sample_row("5h", 45, false),
            sample_row("locked", 0, true),
            sample_row("weekly", 90, false),
        ];
        assert_eq!(quota_summary_from_rows(&rows), Some(("5H", 45)));
        assert_eq!(
            tray_account_label("ada@example.com", Some("Work & Dev"), &rows, false, "(relogin)"),
            "[Work && Dev] ada@example.com (5H: 45%)"
        );

        let weekly_only = vec![sample_row("weekly", 60, false)];
        assert_eq!(quota_summary_from_rows(&weekly_only), Some(("W", 60)));
    }

    #[test]
    fn extract_error_message_reads_json_payload_or_raw_text() {
        assert_eq!(
            extract_error_message(r#"{"code":"still_running","message":"IDE vẫn đang chạy."}"#),
            "IDE vẫn đang chạy."
        );
        assert_eq!(extract_error_message("  Plain error  "), "Plain error");
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}
