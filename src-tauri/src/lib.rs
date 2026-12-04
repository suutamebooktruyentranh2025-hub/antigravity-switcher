mod account_store;
mod commands;
mod host;
mod oauth;
mod quota;
mod quota_refresh;
mod session;
mod switcher;
mod tray;
mod scheduler;
mod updater;
mod notify;

use tauri::{Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(commands::AppState::open().expect("Không mở được kho tài khoản."))
        .setup(|app| {
            tray::install(app)?;
            scheduler::start_hourly_quota_worker(app.handle().clone());
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            WindowEvent::Focused(true) if window.label() == "main" => {
                scheduler::trigger_refresh_if_stale(window.app_handle());
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_accounts,
            commands::start_oauth_login,
            commands::finish_oauth_login,
            commands::refresh_account,
            commands::refresh_all_accounts,
            commands::switch_account,
            commands::relaunch_antigravity,
            commands::delete_account,
            commands::update_account_meta,
            commands::set_ui_locale,
            commands::get_auto_check_quota,
            commands::set_auto_check_quota,
            commands::get_auto_check_interval,
            commands::set_auto_check_interval,
            commands::get_safe_mode,
            commands::set_safe_mode,
            commands::get_launch_at_login,
            commands::set_launch_at_login_enabled,
            commands::open_external_url,
            commands::check_for_updates,
            commands::download_update,
            commands::install_update_and_relaunch
        ])
        .run(tauri::generate_context!())
        .expect("Antigravity Switcher dừng vì lỗi.");
}

