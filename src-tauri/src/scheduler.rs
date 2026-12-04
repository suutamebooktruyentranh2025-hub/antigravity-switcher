use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::AppState;
use crate::host::apply_quota_refresh;
use crate::tray::account_warning_status;

pub const ACTIVE_REFRESH_TTL: Duration = Duration::from_secs(60);

pub struct ActiveRefreshGate {
    state: Mutex<bool>,
    cvar: Condvar,
}

impl ActiveRefreshGate {
    pub const fn new() -> Self {
        Self {
            state: Mutex::new(false),
            cvar: Condvar::new(),
        }
    }

    pub fn try_acquire(&self) -> Option<ActiveRefreshGuard<'_>> {
        let mut in_flight = self.state.lock().ok()?;
        if *in_flight {
            return None;
        }
        *in_flight = true;
        Some(ActiveRefreshGuard { gate: self })
    }

    pub fn is_in_flight(&self) -> bool {
        self.state.lock().map(|guard| *guard).unwrap_or(false)
    }

    pub fn wait_until_idle(&self, timeout: Duration) -> bool {
        let Ok(mut in_flight) = self.state.lock() else {
            return true;
        };
        let deadline = Instant::now() + timeout;
        while *in_flight {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            if remaining.is_zero() {
                return false;
            }
            let Ok((guard, wait_res)) = self.cvar.wait_timeout(in_flight, remaining) else {
                return false;
            };
            in_flight = guard;
            if wait_res.timed_out() && *in_flight {
                return false;
            }
        }
        true
    }
}

pub struct ActiveRefreshGuard<'a> {
    gate: &'a ActiveRefreshGate,
}

impl Drop for ActiveRefreshGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut in_flight) = self.gate.state.lock() {
            *in_flight = false;
            self.gate.cvar.notify_all();
        }
    }
}

static ACTIVE_REFRESH_GATE: ActiveRefreshGate = ActiveRefreshGate::new();
static LAST_OPEN_REFRESH_ATTEMPT: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
static LAST_IDE_RUNNING: OnceLock<Mutex<Option<bool>>> = OnceLock::new();

pub fn active_refresh_gate() -> &'static ActiveRefreshGate {
    &ACTIVE_REFRESH_GATE
}

fn last_open_refresh_attempt() -> &'static Mutex<Option<(String, Instant)>> {
    LAST_OPEN_REFRESH_ATTEMPT.get_or_init(|| Mutex::new(None))
}

pub fn attempt_within_cooldown(
    last_attempt: Option<(&str, Instant)>,
    account_id: &str,
    now: Instant,
    ttl: Duration,
) -> bool {
    let Some((last_id, ts)) = last_attempt else {
        return false;
    };
    last_id == account_id && now.saturating_duration_since(ts) < ttl
}

pub fn is_quota_stale(
    quota_refreshed_at: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
    ttl: Duration,
) -> bool {
    let Some(raw) = quota_refreshed_at.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) else {
        return true;
    };
    let elapsed = now.signed_duration_since(parsed.with_timezone(&chrono::Utc));
    let threshold = chrono::Duration::from_std(ttl).unwrap_or_else(|_| chrono::Duration::seconds(60));
    elapsed >= threshold
}

pub fn should_refresh_on_open(
    needs_relogin: bool,
    quota_refreshed_at: Option<&str>,
    now: chrono::DateTime<chrono::Utc>,
    ttl: Duration,
) -> bool {
    !needs_relogin && is_quota_stale(quota_refreshed_at, now, ttl)
}

#[derive(Clone, Default)]
pub struct SchedulerWakeup {
    inner: Arc<(Mutex<u64>, Condvar)>,
}

impl SchedulerWakeup {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn notify(&self) {
        let (lock, cvar) = &*self.inner;
        if let Ok(mut generation) = lock.lock() {
            *generation = generation.wrapping_add(1);
            cvar.notify_all();
        }
    }

    pub fn wait_or_wake(&self, duration: Duration) -> bool {
        let (lock, cvar) = &*self.inner;
        let Ok(guard) = lock.lock() else {
            std::thread::sleep(duration);
            return false;
        };
        let start_gen = *guard;
        let result = cvar.wait_timeout_while(guard, duration, |gen| *gen == start_gen);
        match result {
            Ok((guard, _)) => *guard != start_gen,
            Err(_) => false,
        }
    }
}

pub fn start_hourly_quota_worker(app: AppHandle) {
    let app_ide_watcher = app.clone();
    // Giám sát nhẹ thay đổi tài khoản trong Antigravity IDE (mỗi 15 giây)
    std::thread::spawn(move || {
        let mut tick: u8 = 0;
        loop {
            std::thread::sleep(Duration::from_secs(15));
            check_ide_account_change(&app_ide_watcher);
            tick = tick.wrapping_add(1);
            if tick % 4 == 0 {
                crate::tray::refresh_tooltip(&app_ide_watcher);
            }
        }
    });

    let wakeup = app.state::<AppState>().scheduler_wakeup.clone();
    std::thread::spawn(move || {
        // Kiểm tra hạn mức ngay sau khi mở ứng dụng 2 giây nếu dữ liệu đã cũ (> TTL)
        if !wakeup.wait_or_wake(Duration::from_secs(2)) {
            let enabled = app
                .state::<AppState>()
                .store
                .lock()
                .map(|store| store.read_auto_check_quota())
                .unwrap_or(false);
            if should_run_background_quota_check(enabled, crate::host::any_antigravity_process_running()) {
                refresh_current_account_if_stale(&app, ACTIVE_REFRESH_TTL);
            }
        }

        loop {
            let woken_early = wakeup.wait_or_wake(auto_check_wait(&app));
            if woken_early {
                continue;
            }
            check_and_refresh_current_account(&app);
        }
    });
}

fn auto_check_wait(app: &AppHandle) -> Duration {
    let state = app.state::<AppState>();
    let minutes = match state.store.lock() {
        Ok(store) => store.read_auto_check_interval_minutes(),
        Err(_) => 10,
    };
    Duration::from_secs(minutes.saturating_mul(60))
}

pub fn check_ide_account_change(app: &AppHandle) {
    let state = app.state::<AppState>();
    let previous_current_id = {
        let Ok(store) = state.store.lock() else {
            return;
        };
        store.current_account_id().unwrap_or(None)
    };
    let has_live_token = crate::host::align_store_with_live_session(&state.store).unwrap_or(false);
    let (changed, notification_msg) = {
        let Ok(store) = state.store.lock() else {
            return;
        };
        let current_id = store.current_account_id().unwrap_or(None);

        if previous_current_id != current_id {
            let msg = if let Some(ref new_id) = current_id {
                let email = store.read_record(new_id).map(|r| r.email).unwrap_or_default();
                if !email.is_empty() {
                    Some(format!(
                        "Tài khoản trên {} đã chuyển sang {email}",
                        crate::host::active_product_name()
                    ))
                } else {
                    None
                }
            } else if !has_live_token && previous_current_id.is_some() {
                Some(format!(
                    "{} đã đăng xuất tài khoản.",
                    crate::host::active_product_name()
                ))
            } else {
                None
            };
            (true, msg)
        } else {
            (false, None)
        }
    };

    let ide_running = crate::host::any_antigravity_process_running();
    let ide_changed = LAST_IDE_RUNNING
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .map(|mut guard| {
            let prev = *guard;
            *guard = Some(ide_running);
            prev.is_some_and(|was_running| was_running != ide_running)
        })
        .unwrap_or(false);

    if changed {
        crate::tray::refresh(app);
        let _ = app.emit("accounts-changed", ());
        if let Some(msg) = notification_msg {
            crate::notify::send_notification("Antigravity Switcher", &msg);
        }
    } else if ide_changed {
        let _ = app.emit("accounts-changed", ());
    }
}

pub fn should_run_background_quota_check(auto_check_enabled: bool, ide_running: bool) -> bool {
    auto_check_enabled && ide_running
}

pub fn check_and_refresh_current_account(app: &AppHandle) {
    let state = app.state::<AppState>();
    let enabled = {
        let Ok(store) = state.store.lock() else {
            return;
        };
        store.read_auto_check_quota()
    };

    if !should_run_background_quota_check(enabled, crate::host::any_antigravity_process_running()) {
        return;
    }

    refresh_current_account_now(app);
}

fn run_active_account_refresh(app: &AppHandle, ttl: Option<Duration>) {
    let Some(_guard) = active_refresh_gate().try_acquire() else {
        return;
    };

    let state = app.state::<AppState>();
    let _ = crate::host::align_store_with_live_session(&state.store);
    let target_account_id = {
        let Ok(store) = state.store.lock() else {
            return;
        };
        let Some(account_id) = store.current_account_id().unwrap_or(None) else {
            return;
        };
        if let Some(ttl) = ttl {
            let Ok(record) = store.read_record(&account_id) else {
                return;
            };
            if !should_refresh_on_open(
                record.needs_relogin,
                record.quota_refreshed_at.as_deref(),
                chrono::Utc::now(),
                ttl,
            ) {
                return;
            }
            let now_inst = Instant::now();
            if let Ok(mut guard) = last_open_refresh_attempt().lock() {
                let last_ref = guard.as_ref().map(|(id, ts)| (id.as_str(), *ts));
                if attempt_within_cooldown(last_ref, &account_id, now_inst, ttl) {
                    return;
                }
                *guard = Some((account_id.clone(), now_inst));
            }
        }
        account_id
    };

    let _ = app.emit("refreshing-account", Some(&target_account_id));

    let refresh_result = apply_quota_refresh(&state.store, &target_account_id);

    let _ = app.emit("refreshing-account", None::<String>);

    if let Ok(record) = refresh_result {
        let _ = account_warning_status(&record);
        crate::tray::refresh(app);
        let _ = app.emit("accounts-changed", ());
    }
}

pub fn refresh_current_account_now(app: &AppHandle) {
    run_active_account_refresh(app, None);
}

pub fn refresh_current_account_if_stale(app: &AppHandle, ttl: Duration) {
    run_active_account_refresh(app, Some(ttl));
}

pub fn trigger_refresh_if_stale(app: &AppHandle) {
    if active_refresh_gate().is_in_flight() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        refresh_current_account_if_stale(&app, ACTIVE_REFRESH_TTL);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::switcher::SwitchGuard;
    use std::time::Instant;

    #[test]
    fn scheduler_wakeup_interrupts_long_wait_immediately() {
        let wakeup = SchedulerWakeup::new();
        let notifier = wakeup.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(30));
            notifier.notify();
        });
        let started = Instant::now();
        let woken = wakeup.wait_or_wake(Duration::from_secs(60));
        assert!(woken);
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn scheduler_wakeup_times_out_when_not_notified() {
        let wakeup = SchedulerWakeup::new();
        assert!(!wakeup.wait_or_wake(Duration::from_millis(20)));
    }

    #[test]
    fn background_quota_check_requires_both_setting_and_running_ide() {
        assert!(should_run_background_quota_check(true, true));
        assert!(!should_run_background_quota_check(true, false));
        assert!(!should_run_background_quota_check(false, true));
        assert!(!should_run_background_quota_check(false, false));
    }

    #[test]
    fn quota_staleness_respects_ttl_and_skips_relogin_accounts() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-04T04:00:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let ttl = Duration::from_secs(60);

        assert!(should_refresh_on_open(false, None, now, ttl));
        assert!(should_refresh_on_open(false, Some("  "), now, ttl));
        assert!(should_refresh_on_open(false, Some("not-a-timestamp"), now, ttl));

        assert!(!should_refresh_on_open(
            false,
            Some("2026-12-04T03:59:01Z"),
            now,
            ttl,
        ));
        assert!(should_refresh_on_open(
            false,
            Some("2026-12-04T03:59:00Z"),
            now,
            ttl,
        ));
        // Future clock skew treated as fresh
        assert!(!should_refresh_on_open(
            false,
            Some("2026-12-04T04:05:00Z"),
            now,
            ttl,
        ));
        // Needs relogin skipped even if stale
        assert!(!should_refresh_on_open(true, None, now, ttl));
        assert!(!should_refresh_on_open(
            true,
            Some("2026-12-04T03:00:00Z"),
            now,
            ttl,
        ));
    }

    #[test]
    fn in_flight_guard_blocks_concurrent_acquisition_and_releases_on_drop() {
        let flag = std::sync::atomic::AtomicBool::new(false);
        {
            let guard = SwitchGuard::acquire(&flag);
            assert!(guard.is_some());
            assert!(SwitchGuard::acquire(&flag).is_none());
        }
        assert!(SwitchGuard::acquire(&flag).is_some());
    }

    #[test]
    fn open_refresh_attempt_cooldown_throttles_same_account_failures() {
        let ttl = Duration::from_secs(60);
        let t0 = Instant::now();
        assert!(!attempt_within_cooldown(None, "acc-1", t0, ttl));
        assert!(attempt_within_cooldown(
            Some(("acc-1", t0)),
            "acc-1",
            t0 + Duration::from_secs(30),
            ttl
        ));
        assert!(!attempt_within_cooldown(
            Some(("acc-1", t0)),
            "acc-2",
            t0 + Duration::from_secs(30),
            ttl
        ));
        assert!(!attempt_within_cooldown(
            Some(("acc-1", t0)),
            "acc-1",
            t0 + Duration::from_secs(60),
            ttl
        ));
    }

    #[test]
    fn active_refresh_gate_deduplicates_and_wakes_waiters_on_drop() {
        let gate = Arc::new(ActiveRefreshGate::new());
        let guard = gate.try_acquire().expect("first acquire succeeds");
        assert!(gate.is_in_flight());
        assert!(gate.try_acquire().is_none());

        let gate_waiter = Arc::clone(&gate);
        let handle = std::thread::spawn(move || gate_waiter.wait_until_idle(Duration::from_secs(2)));

        std::thread::sleep(Duration::from_millis(25));
        drop(guard);

        assert!(handle.join().unwrap());
        assert!(!gate.is_in_flight());
        assert!(gate.try_acquire().is_some());
    }
}
