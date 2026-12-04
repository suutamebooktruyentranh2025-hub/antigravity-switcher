import { autoCheckIntervalOptions } from "../checkInterval";
import type { ColorScheme, ResolvedScheme } from "../colorScheme";
import type { QuotaWindow } from "../filterAccounts";
import { themeDescriptionKey, translate, type Locale, type MessageKey } from "../locale";
import { DEFAULT_THEME_PRESET, THEME_PRESETS } from "../themePresets";
import appLogo from "../assets/logo.png";

export type SettingsTab = "general" | "appearance" | "about";

interface SettingsModalProps {
  settings_tab: SettingsTab;
  locale: Locale;
  color_scheme: ColorScheme;
  resolved_scheme: ResolvedScheme;
  theme_preset: string;
  quota_window: QuotaWindow;
  auto_check_quota: boolean;
  auto_check_interval_minutes: number;
  safe_mode: boolean;
  launch_at_login: boolean;
  app_version: string | null;
  checking_update: boolean;
  update_check_notice: string | null;
  on_change_tab: (tab: SettingsTab) => void;
  on_change_locale: (locale: Locale) => void;
  on_change_color_scheme: (scheme: ColorScheme) => void;
  on_change_theme_preset: (preset: string) => void;
  on_change_quota_window: (window: QuotaWindow) => void;
  on_toggle_auto_check: (enabled: boolean) => void;
  on_change_check_interval: (minutes: number) => void;
  on_toggle_safe_mode: (enabled: boolean) => void;
  on_toggle_launch_at_login: (enabled: boolean) => void;
  on_manual_check_updates: () => void;
  on_open_permissions: () => void;
  on_close: () => void;
}

export function SettingsModal({
  settings_tab,
  locale,
  color_scheme,
  resolved_scheme,
  theme_preset,
  quota_window,
  auto_check_quota,
  auto_check_interval_minutes,
  safe_mode,
  launch_at_login,
  app_version,
  checking_update,
  update_check_notice,
  on_change_tab,
  on_change_locale,
  on_change_color_scheme,
  on_change_theme_preset,
  on_change_quota_window,
  on_toggle_auto_check,
  on_change_check_interval,
  on_toggle_safe_mode,
  on_toggle_launch_at_login,
  on_manual_check_updates,
  on_open_permissions,
  on_close,
}: SettingsModalProps) {
  const t = (key: MessageKey, values?: Record<string, string>) => translate(locale, key, values);

  return (
    <div
      className="dialog-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          on_close();
        }
      }}
    >
      <div className="dialog settings-dialog-v2" role="dialog" aria-modal="true" aria-label={t("settings")}>
        <header className="settings-modal-header">
          <div className="settings-header-brand">
            <div className="settings-header-icon" aria-hidden="true">
              <svg
                width="15"
                height="15"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="2.2"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <circle cx="12" cy="12" r="3" />
                <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9c.3.6.9 1 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
              </svg>
            </div>
            <div>
              <h2 className="settings-header-title">{t("settings")}</h2>
              <p className="settings-header-subtitle">{t("settings_subtitle")}</p>
            </div>
          </div>
          <button type="button" className="settings-close-btn" aria-label={t("close")} onClick={on_close}>
            ✕
          </button>
        </header>

        <div className="settings-body-split">
          <aside className="settings-sidebar">
            <nav className="settings-nav">
              <button
                type="button"
                className={`settings-nav-btn ${settings_tab === "general" ? "active" : ""}`}
                onClick={() => on_change_tab("general")}
              >
                <span className="settings-nav-icon">🌐</span>
                <span>{t("settings_general")}</span>
              </button>
              <button
                type="button"
                className={`settings-nav-btn ${settings_tab === "appearance" ? "active" : ""}`}
                onClick={() => on_change_tab("appearance")}
              >
                <span className="settings-nav-icon">🎨</span>
                <span>{t("settings_appearance")}</span>
              </button>
              <button
                type="button"
                className={`settings-nav-btn ${settings_tab === "about" ? "active" : ""}`}
                onClick={() => on_change_tab("about")}
              >
                <span className="settings-nav-icon">🚀</span>
                <span>{t("settings_about")}</span>
              </button>
            </nav>

            <div className="settings-sidebar-appinfo">
              <div className="appinfo-name">Antigravity Switcher</div>
              <div className="appinfo-badge">v{app_version || "0.1.13"} • Stable</div>
            </div>
          </aside>

          <main className="settings-content-pane">
            {settings_tab === "general" && (
              <div className="settings-pane-section-group">
                <div className="settings-card-section">
                  <div className="settings-row-split">
                    <div>
                      <h3 className="settings-card-title">{t("display_language")}</h3>
                      <p className="settings-card-desc">{t("language_desc")}</p>
                    </div>
                    <div className="segment">
                      <button
                        className={locale === "vi" ? "segment-button active" : "segment-button"}
                        onClick={() => on_change_locale("vi")}
                      >
                        Tiếng Việt
                      </button>
                      <button
                        className={locale === "en" ? "segment-button active" : "segment-button"}
                        onClick={() => on_change_locale("en")}
                      >
                        English
                      </button>
                    </div>
                  </div>
                </div>

                <div className="settings-card-section">
                  <div className="settings-row-split top-aligned">
                    <div className="settings-row-content">
                      <div className="settings-title-badge-row">
                        <h3 className="settings-card-title">{t("safe_mode")}</h3>
                        <span className="settings-badge-recommended">{t("recommended")}</span>
                      </div>
                      <p className="settings-card-desc">{t("safe_mode_desc")}</p>
                    </div>
                    <label className="toggle-switch">
                      <input
                        type="checkbox"
                        checked={safe_mode}
                        onChange={(event) => on_toggle_safe_mode(event.target.checked)}
                      />
                      <span className="toggle-slider" />
                    </label>
                  </div>
                </div>

                <div className="settings-card-section">
                  <div className="settings-row-split top-aligned">
                    <div className="settings-row-content">
                      <h3 className="settings-card-title">{t("launch_at_login")}</h3>
                      <p className="settings-card-desc">{t("launch_at_login_desc")}</p>
                    </div>
                    <label className="toggle-switch">
                      <input
                        type="checkbox"
                        checked={launch_at_login}
                        onChange={(event) => on_toggle_launch_at_login(event.target.checked)}
                      />
                      <span className="toggle-slider" />
                    </label>
                  </div>
                </div>

                <div className="settings-card-section">
                  <div className="settings-row-split top-aligned">
                    <div className="settings-row-content">
                      <div className="settings-title-badge-row">
                        <h3 className="settings-card-title">{t("auto_check_quota")}</h3>
                        <span className="settings-badge-recommended">{t("recommended")}</span>
                      </div>
                      <p className="settings-card-desc">{t("auto_check_quota_desc")}</p>
                    </div>
                    <div className="settings-check-controls">
                      <select
                        className="settings-interval-select"
                        aria-label={t("auto_check_interval")}
                        disabled={!auto_check_quota}
                        value={auto_check_interval_minutes}
                        onChange={(event) => on_change_check_interval(Number(event.target.value))}
                      >
                        {autoCheckIntervalOptions().map((minutes) => (
                          <option key={minutes} value={minutes}>
                            {t("interval_minutes", { minutes: String(minutes) })}
                          </option>
                        ))}
                      </select>
                      <label className="toggle-switch">
                        <input
                          type="checkbox"
                          checked={auto_check_quota}
                          onChange={(event) => on_toggle_auto_check(event.target.checked)}
                        />
                        <span className="toggle-slider" />
                      </label>
                    </div>
                  </div>
                </div>

                <div className="settings-card-section">
                  <div className="settings-row-split">
                    <div>
                      <h3 className="settings-card-title">{t("quota_window_default")}</h3>
                      <p className="settings-card-desc">{t("quota_window_default_desc")}</p>
                    </div>
                    <div className="segment">
                      <button
                        className={quota_window === "5h" ? "segment-button active" : "segment-button"}
                        onClick={() => on_change_quota_window("5h")}
                      >
                        {t("quota_session_5h")}
                      </button>
                      <button
                        className={quota_window === "weekly" ? "segment-button active" : "segment-button"}
                        onClick={() => on_change_quota_window("weekly")}
                      >
                        {t("quota_weekly")}
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            )}

            {settings_tab === "appearance" && (
              <div className="settings-pane-section-group">
                <div className="settings-card-section">
                  <div className="settings-row-split">
                    <div>
                      <h3 className="settings-card-title">{t("mode")}</h3>
                      <p className="settings-card-desc">{t("appearance_desc")}</p>
                    </div>
                    <div className="segment">
                      <button
                        className={color_scheme === "light" ? "segment-button active" : "segment-button"}
                        onClick={() => on_change_color_scheme("light")}
                      >
                        ☀️ {t("light")}
                      </button>
                      <button
                        className={color_scheme === "dark" ? "segment-button active" : "segment-button"}
                        onClick={() => on_change_color_scheme("dark")}
                      >
                        🌙 {t("dark")}
                      </button>
                      <button
                        className={color_scheme === "system" ? "segment-button active" : "segment-button"}
                        onClick={() => on_change_color_scheme("system")}
                      >
                        💻 {t("system")}
                      </button>
                    </div>
                  </div>
                </div>

                <div className="settings-card-section">
                  <div className="settings-row-split palette-header">
                    <div>
                      <h3 className="settings-card-title">{t("palette")}</h3>
                      <p className="settings-card-desc">{t("palette_desc")}</p>
                    </div>
                    {theme_preset !== DEFAULT_THEME_PRESET ? (
                      <button
                        type="button"
                        className="settings-reset-link"
                        onClick={() => on_change_theme_preset(DEFAULT_THEME_PRESET)}
                      >
                        {t("use_default_colors")}
                      </button>
                    ) : null}
                  </div>

                  <div className="theme-grid-v2">
                    {THEME_PRESETS.map((preset) => {
                      const selected = theme_preset === preset.id;
                      return (
                        <button
                          key={preset.id}
                          type="button"
                          className={`theme-card-v2 ${selected ? "selected" : ""}`}
                          aria-pressed={selected}
                          onClick={() => on_change_theme_preset(preset.id)}
                        >
                          <div className="theme-card-v2-main">
                            <div className="theme-card-v2-swatches">
                              {preset.swatches[resolved_scheme].map((swatch_color) => (
                                <span key={swatch_color} className="swatch-bubble" style={{ background: swatch_color }} />
                              ))}
                            </div>
                            <div className="theme-card-v2-info">
                              <div className="theme-card-v2-name">{preset.name}</div>
                              <div className="theme-card-v2-desc">{t(themeDescriptionKey(preset.id))}</div>
                            </div>
                          </div>
                          {selected ? <span className="theme-card-v2-check">✓</span> : null}
                        </button>
                      );
                    })}
                  </div>
                </div>
              </div>
            )}

            {settings_tab === "about" && (
              <div className="settings-pane-section-group">
                <div className="settings-about-hero-card">
                  <div className="settings-about-logo-wrap">
                    <img src={appLogo} alt="Logo" className="settings-about-logo" />
                  </div>
                  <h3 className="settings-about-name">Antigravity Switcher</h3>
                  <p className="settings-about-purpose">{t("app_purpose")}</p>
                  <div className="settings-about-version-badge">
                    {t("current_version_label", { version: app_version || "0.1.13" })}
                  </div>

                  <div className="settings-about-update-box">
                    <div className="settings-about-update-status">
                      <span className="status-indicator-dot" />
                      <span className="status-indicator-text">
                        {update_check_notice ? update_check_notice : t("already_latest_version")}
                      </span>
                    </div>
                    <button
                      type="button"
                      className="settings-check-update-btn"
                      disabled={checking_update}
                      onClick={on_manual_check_updates}
                    >
                      {checking_update ? (
                        <>
                          <span className="spinner" aria-hidden="true" />
                          <span>{t("checking_for_updates")}</span>
                        </>
                      ) : (
                        t("check_for_updates")
                      )}
                    </button>
                  </div>
                </div>

                <div className="settings-card-section risk-notice-card">
                  <h3 className="settings-card-title">⚠️ {t("risk_notice_title")}</h3>
                  <p className="settings-card-desc" style={{ marginTop: 6 }}>{t("risk_notice_body")}</p>
                  <div style={{ marginTop: 10, display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                    <span className="quota-fetched-label">{t("shortcuts_hint")}</span>
                    <button
                      type="button"
                      className="settings-reset-link"
                      onClick={on_open_permissions}
                    >
                      {t("manage_google_permissions")} ↗
                    </button>
                  </div>
                </div>
              </div>
            )}
          </main>
        </div>
      </div>
    </div>
  );
}
