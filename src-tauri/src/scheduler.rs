use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

use crate::commands::AppState;
use crate::host::apply_quota_refresh;
use crate::tray::{account_warning_status, update_tray_icon_state};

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
        loop {
            std::thread::sleep(Duration::from_secs(15));
            check_ide_account_change(&app_ide_watcher);
        }
    });

    let wakeup = app.state::<AppState>().scheduler_wakeup.clone();
    std::thread::spawn(move || {
        // Kiểm tra hạn mức ngay sau khi mở ứng dụng 2 giây để luôn có dữ liệu mới nhất
        if !wakeup.wait_or_wake(Duration::from_secs(2)) {
            check_and_refresh_current_account(&app);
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
    let (changed, notification_msg) = {
        let Ok(mut store) = state.store.lock() else {
            return;
        };
        let previous_current_id = store.current_account_id().unwrap_or(None);
        let has_live_token = crate::host::align_store_with_live_session(&mut store).unwrap_or(false);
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

    if changed {
        crate::tray::refresh(app);
        let _ = app.emit("accounts-changed", ());
        if let Some(msg) = notification_msg {
            crate::notify::send_notification("Antigravity Switcher", &msg);
        }
    }
}

pub fn check_and_refresh_current_account(app: &AppHandle) {
    let state = app.state::<AppState>();
    let enabled = {
        let Ok(store) = state.store.lock() else {
            return;
        };
        store.read_auto_check_quota()
    };

    if !enabled {
        return;
    }

    refresh_current_account_now(app);
}

pub fn refresh_current_account_now(app: &AppHandle) {
    let state = app.state::<AppState>();
    let current_account_id = {
        let Ok(mut store) = state.store.lock() else {
            return;
        };
        let _ = crate::host::align_store_with_live_session(&mut store);
        store.current_account_id().unwrap_or(None)
    };

    let Some(account_id) = current_account_id else {
        return;
    };

    let _ = app.emit("refreshing-account", Some(&account_id));

    let refresh_result = apply_quota_refresh(&state.store, &account_id);

    let _ = app.emit("refreshing-account", None::<String>);

    if let Ok(record) = refresh_result {
        let warning = account_warning_status(&record);
        update_tray_icon_state(app, warning);
        crate::tray::refresh(app);
        let _ = app.emit("accounts-changed", ());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
