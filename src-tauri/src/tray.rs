use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, OnceLock};

use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::AppState;
use crate::switcher::SwitchGuard;

pub const TRAY_ID: &str = "main";
const ACCOUNT_PREFIX: &str = "account:";

static SWITCH_IN_PROGRESS: AtomicBool = AtomicBool::new(false);
static TRAY_APPLY_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static LIVE_TRAY_MENU: OnceLock<Mutex<Option<LiveTrayMenu>>> = OnceLock::new();

struct LiveTrayMenu {
    locale: String,
    pool_items: Vec<MenuItem<tauri::Wry>>,
    refresh_item: MenuItem<tauri::Wry>,
    account_ids: Vec<String>,
    account_items: Vec<CheckMenuItem<tauri::Wry>>,
}

fn live_tray_menu() -> &'static Mutex<Option<LiveTrayMenu>> {
    LIVE_TRAY_MENU.get_or_init(|| Mutex::new(None))
}

pub fn can_update_menu_in_place(
    existing_locale: &str,
    existing_pool_count: usize,
    existing_account_ids: &[String],
    next_locale: &str,
    next_pool_count: usize,
    next_account_ids: &[String],
) -> bool {
    existing_locale == next_locale
        && existing_pool_count == next_pool_count
        && existing_account_ids == next_account_ids
}

fn tray_apply_lock() -> &'static Mutex<()> {
    TRAY_APPLY_LOCK.get_or_init(|| Mutex::new(()))
}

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
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } => {
                show_main_window(tray.app_handle());
                crate::scheduler::trigger_refresh_if_stale(tray.app_handle());
            }
            TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Down,
                ..
            } => {
                crate::scheduler::trigger_refresh_if_stale(tray.app_handle());
            }
            _ => {}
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
    let Some(_switch_guard) = SwitchGuard::acquire(&SWITCH_IN_PROGRESS) else {
        return;
    };
    if let Err(error) = crate::commands::switch_saved_account(&app, &account_id) {
        let copy = tray_copy(&ui_locale(&app));
        let detail = extract_error_message(&error);
        crate::notify::send_notification(
            "Antigravity Switcher",
            &format!("{}: {detail}", copy.switch_failed_prefix),
        );
    }
    let _ = app.emit("accounts-changed", ());
    let _ = apply_menu(&app);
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
    let _apply_guard = tray_apply_lock().lock().map_err(|error| error.to_string())?;
    let (account_rows, current_account_id, current_warning, current_email, current_summary, current_pools, locale) = {
        let state = app.state::<AppState>();
        let store = state.store.lock().map_err(|error| error.to_string())?;
        let locale = store.read_ui_locale();
        let current_account_id = store.current_account_id().unwrap_or(None);
        let current_record = current_account_id
            .as_deref()
            .and_then(|id| store.read_record(id).ok());
        let current_warning = current_record.as_ref().and_then(account_warning_status);
        let current_email = current_record.as_ref().map(|record| record.email.clone());
        let current_summary = current_record
            .as_ref()
            .and_then(|record| quota_summary_from_rows(&record.quota));
        let current_pools = current_record
            .as_ref()
            .map(|record| pool_quota_snapshots(&record.quota))
            .unwrap_or_default();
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
            current_pools,
            locale,
        )
    };
    let now = chrono::Utc::now();
    update_tray_icon_state_with_locale(app, current_warning, &locale);
    update_tray_status_summary(
        app,
        current_warning,
        current_email.as_deref(),
        &current_pools,
        current_summary,
        &locale,
        now,
    );
    let copy = tray_copy(&locale);
    let next_account_ids: Vec<String> = account_rows
        .iter()
        .map(|(account_id, ..)| account_id.clone())
        .collect();

    if let Ok(live_guard) = live_tray_menu().lock() {
        if let Some(live) = live_guard.as_ref() {
            if can_update_menu_in_place(
                &live.locale,
                live.pool_items.len(),
                &live.account_ids,
                &locale,
                current_pools.len(),
                &next_account_ids,
            ) {
                for (item, pool) in live.pool_items.iter().zip(current_pools.iter()) {
                    let label = escape_menu_text(&format_pool_quota_line_at(pool, &locale, now));
                    let _ = item.set_text(label);
                }
                let _ = live.refresh_item.set_enabled(current_account_id.is_some());
                for (item, (account_id, email, label, quota, needs_relogin)) in
                    live.account_items.iter().zip(account_rows.iter())
                {
                    let is_current = current_account_id.as_deref() == Some(account_id.as_str());
                    let item_label = tray_account_label(
                        email,
                        label.as_deref(),
                        quota,
                        *needs_relogin,
                        copy.relogin_suffix,
                    );
                    let _ = item.set_text(item_label);
                    let _ = item.set_enabled(!needs_relogin);
                    let _ = item.set_checked(is_current);
                }
                return Ok(());
            }
        }
    }

    let mut pool_items = Vec::with_capacity(current_pools.len());
    for (idx, pool) in current_pools.iter().enumerate() {
        let label = escape_menu_text(&format_pool_quota_line_at(pool, &locale, now));
        pool_items.push(
            MenuItem::with_id(app, format!("pool_info:{idx}"), label, false, None::<&str>)
                .map_err(|error| error.to_string())?,
        );
    }
    let pool_separator = (!pool_items.is_empty())
        .then(|| PredefinedMenuItem::separator(app))
        .transpose()
        .map_err(|error| error.to_string())?;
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
    let empty_item = account_items
        .is_empty()
        .then(|| MenuItem::with_id(app, "empty", copy.empty, false, None::<&str>))
        .transpose()
        .map_err(|error| error.to_string())?;

    let mut menu_refs: Vec<&dyn IsMenuItem<_>> = Vec::new();
    for pool_item in &pool_items {
        menu_refs.push(pool_item);
    }
    if let Some(sep) = &pool_separator {
        menu_refs.push(sep);
    }
    menu_refs.push(&show_item);
    menu_refs.push(&refresh_item);
    menu_refs.push(&top_separator);
    if let Some(empty) = &empty_item {
        menu_refs.push(empty);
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
    if let Ok(mut live_guard) = live_tray_menu().lock() {
        *live_guard = Some(LiveTrayMenu {
            locale,
            pool_items,
            refresh_item,
            account_ids: next_account_ids,
            account_items,
        });
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolQuotaSnapshot {
    pub pool_name: String,
    pub pct_5h: Option<i32>,
    pub pct_weekly: Option<i32>,
    pub reset_5h: Option<String>,
    pub reset_weekly: Option<String>,
}

fn valid_reset_timestamp(raw: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = chrono::DateTime::parse_from_rfc3339(trimmed)
        .ok()?
        .with_timezone(&chrono::Utc);
    if parsed.timestamp() <= 0 {
        return None;
    }
    Some(parsed)
}

fn pick_earlier_reset(existing: Option<String>, candidate_raw: &str) -> Option<String> {
    let Some(candidate_ts) = valid_reset_timestamp(candidate_raw) else {
        return existing;
    };
    let candidate_trimmed = candidate_raw.trim().to_string();
    match existing.as_deref().and_then(valid_reset_timestamp) {
        Some(existing_ts) if existing_ts <= candidate_ts => existing,
        _ => Some(candidate_trimmed),
    }
}

pub fn format_reset_countdown_at(
    reset_at: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> Option<String> {
    let parsed = valid_reset_timestamp(reset_at)?;
    let total_minutes = parsed.signed_duration_since(now).num_minutes().max(0);
    let day_count = total_minutes / (60 * 24);
    let hour_count = (total_minutes % (60 * 24)) / 60;
    let minute_count = total_minutes % 60;
    if day_count > 0 {
        Some(format!("{day_count}d {hour_count}h"))
    } else if hour_count > 0 {
        Some(format!("{hour_count}h {minute_count}m"))
    } else {
        Some(format!("{minute_count}m"))
    }
}

fn infer_pool_name(row: &crate::quota::QuotaRow) -> String {
    if let Some(group) = row.pool_group.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
        return group.to_string();
    }
    let lower = row.model_name.to_lowercase();
    if lower.contains("claude") || lower.contains("gpt") {
        "Claude & GPT".to_string()
    } else if lower.contains("gemini") || lower.contains("orchestrator") {
        "Gemini".to_string()
    } else {
        "Other".to_string()
    }
}

pub fn pool_quota_snapshots(quota: &[crate::quota::QuotaRow]) -> Vec<PoolQuotaSnapshot> {
    let mut pools: Vec<PoolQuotaSnapshot> = Vec::new();
    for row in quota {
        if row.disabled || (row.window != "5h" && row.window != "weekly") {
            continue;
        }
        let pool_name = infer_pool_name(row);
        let pct = row.percent_remaining.clamp(0, 100);
        let idx = match pools.iter().position(|item| item.pool_name == pool_name) {
            Some(idx) => idx,
            None => {
                pools.push(PoolQuotaSnapshot {
                    pool_name,
                    pct_5h: None,
                    pct_weekly: None,
                    reset_5h: None,
                    reset_weekly: None,
                });
                pools.len() - 1
            }
        };
        if row.window == "5h" {
            let slot = &mut pools[idx].pct_5h;
            *slot = Some(slot.map_or(pct, |existing| existing.min(pct)));
            pools[idx].reset_5h = pick_earlier_reset(pools[idx].reset_5h.take(), &row.reset_at);
        } else {
            let slot = &mut pools[idx].pct_weekly;
            *slot = Some(slot.map_or(pct, |existing| existing.min(pct)));
            pools[idx].reset_weekly =
                pick_earlier_reset(pools[idx].reset_weekly.take(), &row.reset_at);
        }
    }
    let mut result: Vec<PoolQuotaSnapshot> = pools
        .into_iter()
        .filter(|pool| pool.pct_5h.is_some() || pool.pct_weekly.is_some())
        .collect();
    result.sort_by_key(|pool| match pool.pool_name.as_str() {
        "Gemini" => 0u8,
        "Claude & GPT" => 1u8,
        _ => 2u8,
    });
    result
}

fn format_window_segment(
    label: &str,
    pct: i32,
    reset_at: Option<&str>,
    locale: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> String {
    if let Some(cd) = reset_at.and_then(|raw| format_reset_countdown_at(raw, now)) {
        if locale == "en" {
            format!("{label} {pct}% (Resets in {cd})")
        } else {
            format!("{label} {pct}% (Reset sau {cd})")
        }
    } else {
        format!("{label} {pct}%")
    }
}

pub fn format_pool_quota_line_at(
    snapshot: &PoolQuotaSnapshot,
    locale: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> String {
    let week_label = if locale == "en" { "Week" } else { "Tuần" };
    let mut parts = Vec::with_capacity(2);
    if let Some(p5) = snapshot.pct_5h {
        parts.push(format_window_segment(
            "5H",
            p5,
            snapshot.reset_5h.as_deref(),
            locale,
            now,
        ));
    }
    if let Some(pw) = snapshot.pct_weekly {
        parts.push(format_window_segment(
            week_label,
            pw,
            snapshot.reset_weekly.as_deref(),
            locale,
            now,
        ));
    }
    if parts.is_empty() {
        snapshot.pool_name.clone()
    } else {
        format!("{}: {}", snapshot.pool_name, parts.join(" · "))
    }
}

pub fn escape_menu_text(text: &str) -> String {
    text.replace('&', "&&")
}

pub fn format_tray_tooltip_at(
    current_email: Option<&str>,
    pools: &[PoolQuotaSnapshot],
    fallback_summary: Option<(&'static str, i32)>,
    locale: &str,
    now: chrono::DateTime<chrono::Utc>,
) -> String {
    if let Some(email) = current_email {
        if !pools.is_empty() {
            let week_label = if locale == "en" { "Week" } else { "Tuần" };
            let reset_prefix = if locale == "en" { "Resets in" } else { "Reset sau" };
            let mut lines = Vec::with_capacity(1 + pools.len() * 3);
            lines.push(format!("Antigravity Switcher — {email}"));
            for pool in pools {
                lines.push(pool.pool_name.clone());
                if let Some(p5) = pool.pct_5h {
                    if let Some(cd) = pool.reset_5h.as_deref().and_then(|r| format_reset_countdown_at(r, now)) {
                        lines.push(format!("  5H: {p5}% · {reset_prefix} {cd}"));
                    } else {
                        lines.push(format!("  5H: {p5}%"));
                    }
                }
                if let Some(pw) = pool.pct_weekly {
                    if let Some(cd) = pool.reset_weekly.as_deref().and_then(|r| format_reset_countdown_at(r, now)) {
                        lines.push(format!("  {week_label}: {pw}% · {reset_prefix} {cd}"));
                    } else {
                        lines.push(format!("  {week_label}: {pw}%"));
                    }
                }
            }
            return lines.join("\n");
        }
    }
    match (current_email, fallback_summary) {
        (Some(email), Some((window, pct))) => format!("Antigravity Switcher — {email} ({window}: {pct}%)"),
        (Some(email), None) => format!("Antigravity Switcher — {email}"),
        _ => "Antigravity Switcher".to_string(),
    }
}

fn min_percent_for<'a>(
    rows: impl Iterator<Item = &'a crate::quota::QuotaRow>,
    window: &str,
) -> Option<i32> {
    rows.filter(|row| !row.disabled && row.window == window)
        .map(|row| row.percent_remaining)
        .min()
        .map(|pct| pct.clamp(0, 100))
}

pub fn quota_summary_from_rows(quota: &[crate::quota::QuotaRow]) -> Option<(&'static str, i32)> {
    if let Some(pct) = min_percent_for(
        quota.iter().filter(|row| infer_pool_name(row) == "Gemini"),
        "5h",
    ) {
        return Some(("5H", pct));
    }
    if let Some(pct) = min_percent_for(
        quota.iter().filter(|row| infer_pool_name(row) == "Gemini"),
        "weekly",
    ) {
        return Some(("W", pct));
    }
    if let Some(pct) = min_percent_for(quota.iter(), "5h") {
        return Some(("5H", pct));
    }
    min_percent_for(quota.iter(), "weekly").map(|pct| ("W", pct))
}

pub fn tray_account_label(
    email: &str,
    label: Option<&str>,
    quota: &[crate::quota::QuotaRow],
    needs_relogin: bool,
    relogin_suffix: &str,
) -> String {
    let safe_email = escape_menu_text(email);
    let clean_label = label
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(escape_menu_text);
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

pub fn refresh_tooltip(app: &AppHandle) {
    let Ok(_apply_guard) = tray_apply_lock().lock() else {
        return;
    };
    let state = app.state::<AppState>();
    let Ok(store) = state.store.lock() else {
        return;
    };
    let locale = store.read_ui_locale();
    let current_account_id = store.current_account_id().unwrap_or(None);
    let current_record = current_account_id
        .as_deref()
        .and_then(|id| store.read_record(id).ok());
    let current_warning = current_record.as_ref().and_then(account_warning_status);
    let current_email = current_record.as_ref().map(|record| record.email.clone());
    let current_summary = current_record
        .as_ref()
        .and_then(|record| quota_summary_from_rows(&record.quota));
    let current_pools = current_record
        .as_ref()
        .map(|record| pool_quota_snapshots(&record.quota))
        .unwrap_or_default();
    drop(store);
    let now = chrono::Utc::now();
    update_tray_status_summary(
        app,
        current_warning,
        current_email.as_deref(),
        &current_pools,
        current_summary,
        &locale,
        now,
    );
    if let Ok(live_guard) = live_tray_menu().lock() {
        if let Some(live) = live_guard.as_ref() {
            if live.locale == locale && live.pool_items.len() == current_pools.len() {
                for (item, pool) in live.pool_items.iter().zip(current_pools.iter()) {
                    let label = escape_menu_text(&format_pool_quota_line_at(pool, &locale, now));
                    let _ = item.set_text(label);
                }
            }
        }
    }
}

fn update_tray_status_summary(
    app: &AppHandle,
    warning: Option<WarningReason>,
    current_email: Option<&str>,
    pools: &[PoolQuotaSnapshot],
    summary: Option<(&'static str, i32)>,
    locale: &str,
    now: chrono::DateTime<chrono::Utc>,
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
        let tooltip = format_tray_tooltip_at(current_email, pools, summary, locale, now);
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

fn update_tray_icon_state_with_locale(app: &AppHandle, warning: Option<WarningReason>, locale: &str) {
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
    use super::{
        can_update_menu_in_place, escape_menu_text, extract_error_message,
        format_pool_quota_line_at, format_reset_countdown_at, format_tray_tooltip_at,
        pool_quota_snapshots, quota_summary_from_rows, tray_account_label, tray_copy,
        PoolQuotaSnapshot,
    };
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

    #[test]
    fn pool_quota_snapshots_groups_both_pools_and_windows_ignoring_locked() {
        let rows = vec![
            QuotaRow {
                model_name: "Claude Opus 5.5".into(),
                window: "5h".into(),
                percent_remaining: 100,
                reset_at: String::new(),
                pool_group: Some("Claude & GPT".into()),
                is_primary: true,
                disabled: false,
            },
            QuotaRow {
                model_name: "Claude Sonnet 5.5".into(),
                window: "weekly".into(),
                percent_remaining: 75,
                reset_at: String::new(),
                pool_group: Some("Claude & GPT".into()),
                is_primary: true,
                disabled: false,
            },
            QuotaRow {
                model_name: "Gemini 4 Neon".into(),
                window: "5h".into(),
                percent_remaining: 59,
                reset_at: "2026-12-04T09:46:00Z".into(),
                pool_group: Some("Gemini".into()),
                is_primary: true,
                disabled: false,
            },
            QuotaRow {
                model_name: "Gemini 4 Hydrogen".into(),
                window: "5h".into(),
                percent_remaining: 59,
                reset_at: "2026-12-04T10:00:00Z".into(),
                pool_group: Some("Gemini".into()),
                is_primary: false,
                disabled: false,
            },
            QuotaRow {
                model_name: "Gemini 4 Carbon".into(),
                window: "weekly".into(),
                percent_remaining: 88,
                reset_at: "2026-12-10T02:00:00Z".into(),
                pool_group: Some("Gemini".into()),
                is_primary: true,
                disabled: false,
            },
            QuotaRow {
                model_name: "Locked Model".into(),
                window: "locked".into(),
                percent_remaining: 0,
                reset_at: String::new(),
                pool_group: Some("Paid Pro".into()),
                is_primary: false,
                disabled: true,
            },
        ];

        let pools = pool_quota_snapshots(&rows);
        assert_eq!(
            pools,
            vec![
                PoolQuotaSnapshot {
                    pool_name: "Gemini".into(),
                    pct_5h: Some(59),
                    pct_weekly: Some(88),
                    reset_5h: Some("2026-12-04T09:46:00Z".into()),
                    reset_weekly: Some("2026-12-10T02:00:00Z".into()),
                },
                PoolQuotaSnapshot {
                    pool_name: "Claude & GPT".into(),
                    pct_5h: Some(100),
                    pct_weekly: Some(75),
                    reset_5h: None,
                    reset_weekly: None,
                },
            ]
        );
    }

    #[test]
    fn format_reset_countdown_at_handles_ranges_and_invalid_inputs() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-04T07:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        assert_eq!(
            format_reset_countdown_at("2026-12-10T02:00:00Z", now).as_deref(),
            Some("5d 19h")
        );
        assert_eq!(
            format_reset_countdown_at("2026-12-04T09:46:00Z", now).as_deref(),
            Some("2h 46m")
        );
        assert_eq!(
            format_reset_countdown_at("2026-12-04T07:15:00Z", now).as_deref(),
            Some("15m")
        );
        assert_eq!(
            format_reset_countdown_at("2026-12-04T06:50:00Z", now).as_deref(),
            Some("0m")
        );
        assert_eq!(format_reset_countdown_at("", now), None);
        assert_eq!(format_reset_countdown_at("1970-01-01T00:00:00Z", now), None);
        assert_eq!(format_reset_countdown_at("not-a-timestamp", now), None);
    }

    #[test]
    fn tray_tooltip_and_menu_line_format_both_pools_and_escape_ampersands() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-04T07:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let gemini = PoolQuotaSnapshot {
            pool_name: "Gemini".into(),
            pct_5h: Some(59),
            pct_weekly: Some(88),
            reset_5h: Some("2026-12-04T09:46:00Z".into()),
            reset_weekly: Some("2026-12-10T02:00:00Z".into()),
        };
        let claude = PoolQuotaSnapshot {
            pool_name: "Claude & GPT".into(),
            pct_5h: Some(100),
            pct_weekly: Some(100),
            reset_5h: None,
            reset_weekly: None,
        };

        assert_eq!(
            format_pool_quota_line_at(&gemini, "vi", now),
            "Gemini: 5H 59% (Reset sau 2h 46m) · Tuần 88% (Reset sau 5d 19h)"
        );
        assert_eq!(
            format_pool_quota_line_at(&gemini, "en", now),
            "Gemini: 5H 59% (Resets in 2h 46m) · Week 88% (Resets in 5d 19h)"
        );
        assert_eq!(
            format_pool_quota_line_at(&claude, "en", now),
            "Claude & GPT: 5H 100% · Week 100%"
        );
        assert_eq!(
            escape_menu_text(&format_pool_quota_line_at(&claude, "vi", now)),
            "Claude && GPT: 5H 100% · Tuần 100%"
        );

        let tooltip_vi = format_tray_tooltip_at(
            Some("ada@example.com"),
            &[gemini.clone(), claude.clone()],
            Some(("5H", 59)),
            "vi",
            now,
        );
        assert_eq!(
            tooltip_vi,
            "Antigravity Switcher — ada@example.com\nGemini\n  5H: 59% · Reset sau 2h 46m\n  Tuần: 88% · Reset sau 5d 19h\nClaude & GPT\n  5H: 100%\n  Tuần: 100%"
        );

        let tooltip_en = format_tray_tooltip_at(
            Some("ada@example.com"),
            &[gemini, claude],
            Some(("5H", 59)),
            "en",
            now,
        );
        assert_eq!(
            tooltip_en,
            "Antigravity Switcher — ada@example.com\nGemini\n  5H: 59% · Resets in 2h 46m\n  Week: 88% · Resets in 5d 19h\nClaude & GPT\n  5H: 100%\n  Week: 100%"
        );
    }

    #[test]
    fn quota_summary_prioritizes_gemini_over_lower_claude_and_falls_back_when_absent() {
        let mixed_5h = vec![
            QuotaRow {
                model_name: "Claude Opus 5.5".into(),
                window: "5h".into(),
                percent_remaining: 15,
                reset_at: String::new(),
                pool_group: Some("Claude & GPT".into()),
                is_primary: true,
                disabled: false,
            },
            QuotaRow {
                model_name: "Gemini 4 Neon".into(),
                window: "5h".into(),
                percent_remaining: 75,
                reset_at: String::new(),
                pool_group: Some("Gemini".into()),
                is_primary: true,
                disabled: false,
            },
        ];
        assert_eq!(quota_summary_from_rows(&mixed_5h), Some(("5H", 75)));

        let gemini_weekly_claude_5h = vec![
            QuotaRow {
                model_name: "Claude Opus 5.5".into(),
                window: "5h".into(),
                percent_remaining: 20,
                reset_at: String::new(),
                pool_group: Some("Claude & GPT".into()),
                is_primary: true,
                disabled: false,
            },
            QuotaRow {
                model_name: "Gemini 4 Carbon".into(),
                window: "weekly".into(),
                percent_remaining: 88,
                reset_at: String::new(),
                pool_group: Some("Gemini".into()),
                is_primary: true,
                disabled: false,
            },
        ];
        assert_eq!(quota_summary_from_rows(&gemini_weekly_claude_5h), Some(("W", 88)));

        let claude_only = vec![
            QuotaRow {
                model_name: "Gemini 4 Neon".into(),
                window: "5h".into(),
                percent_remaining: 0,
                reset_at: String::new(),
                pool_group: Some("Gemini".into()),
                is_primary: false,
                disabled: true,
            },
            QuotaRow {
                model_name: "Claude Opus 5.5".into(),
                window: "5h".into(),
                percent_remaining: 30,
                reset_at: String::new(),
                pool_group: Some("Claude & GPT".into()),
                is_primary: true,
                disabled: false,
            },
        ];
        assert_eq!(quota_summary_from_rows(&claude_only), Some(("5H", 30)));
    }

    #[test]
    fn in_place_menu_update_matches_only_when_structure_unchanged() {
        let ids = vec!["a".to_string(), "b".to_string()];
        assert!(can_update_menu_in_place("vi", 2, &ids, "vi", 2, &ids));
        assert!(!can_update_menu_in_place("vi", 2, &ids, "en", 2, &ids));
        assert!(!can_update_menu_in_place("vi", 2, &ids, "vi", 1, &ids));
        let reordered = vec!["b".to_string(), "a".to_string()];
        assert!(!can_update_menu_in_place("vi", 2, &ids, "vi", 2, &reordered));
    }
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
}
