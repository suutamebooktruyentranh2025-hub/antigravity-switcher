import { CircularGauge } from "../CircularGauge";
import {
  formatResetLabel,
  isAccountCritical,
  primaryRowsForWindow,
  rowsForWindow,
  type AccountRecord,
  type QuotaWindow,
} from "../filterAccounts";
import { translate, type Locale } from "../locale";
import { ActionIcon } from "./ActionIcon";
import { QuotaFetchedLabel } from "./QuotaFetchedLabel";

interface ActiveHeroSectionProps {
  current_account: AccountRecord | undefined;
  accounts_count: number;
  quota_window: QuotaWindow;
  now_ms: number;
  locale: Locale;
  controls_locked: boolean;
  is_current_refreshing: boolean;
  hero_copied: boolean;
  ide_running: boolean;
  auto_check_quota: boolean;
  auto_check_interval_minutes: number;
  safe_mode: boolean;
  best_reserve: { account: AccountRecord; percent: number } | null;
  on_copy_email: (email: string) => void;
  on_refresh_one: (account_id: string) => void;
  on_open_models: (account_id: string) => void;
  on_edit_meta: (account: AccountRecord) => void;
  on_start_oauth: () => void;
  on_switch_reserve: (account: AccountRecord) => void;
}

export function ActiveHeroSection({
  current_account,
  accounts_count,
  quota_window,
  now_ms,
  locale,
  controls_locked,
  is_current_refreshing,
  hero_copied,
  ide_running,
  auto_check_quota,
  auto_check_interval_minutes,
  safe_mode,
  best_reserve,
  on_copy_email,
  on_refresh_one,
  on_open_models,
  on_edit_meta,
  on_start_oauth,
  on_switch_reserve,
}: ActiveHeroSectionProps) {
  const t = (key: Parameters<typeof translate>[1], values?: Record<string, string>) =>
    translate(locale, key, values);
  const current_rows = current_account ? rowsForWindow(current_account, quota_window) : [];
  const current_primary_rows = current_account
    ? primaryRowsForWindow(current_account, quota_window, 4)
    : [];
  const is_current_critical = current_account ? isAccountCritical(current_account) : false;
  const has_current_health_warning = current_account
    ? current_account.tier_downgraded || current_account.needs_relogin || is_current_critical
    : false;

  return (
    <section className="bento-hero-grid" aria-label="Bento Hero Dashboard">
      {current_account ? (
        <article className="bento-tile bento-active-tile" aria-label={t("connected_ide")}>
          <div className="bento-tile-head">
            <div className="bento-active-info">
              <div className="bento-status-row">
                <span className="bento-status-pill">
                  <span className="pulse-dot" aria-hidden="true" />
                  {t("connected_ide")}
                </span>
                {current_account.tier ? (
                  <span className={`tier-badge ${current_account.tier.toLowerCase()}`}>
                    {current_account.tier === "FREE" ? "FREE" : current_account.tier}
                  </span>
                ) : null}
                {current_account.label ? (
                  <span className="account-label-badge">{current_account.label}</span>
                ) : null}
                {current_account.protected ? (
                  <span className="protected-badge" title={t("protected_account")}>
                    🛡️ {t("protected_badge")}
                  </span>
                ) : null}
                {has_current_health_warning ? (
                  <span className="bento-health-badge">⚠️ {t("needs_attention")}</span>
                ) : null}
              </div>
              <div className="bento-title-row">
                <h1 className="bento-email">{current_account.email}</h1>
                <button
                  type="button"
                  className="bento-copy-btn"
                  title={hero_copied ? t("copied_email") : t("copy_email")}
                  aria-label={t("copy_email")}
                  onClick={() => on_copy_email(current_account.email)}
                >
                  <ActionIcon icon_name={hero_copied ? "check" : "copy"} />
                </button>
                <button
                  type="button"
                  className="bento-copy-btn"
                  title={t("edit_account_meta")}
                  aria-label={t("edit_account_meta")}
                  onClick={() => on_edit_meta(current_account)}
                >
                  <ActionIcon icon_name="tag" />
                </button>
              </div>
              <div className="bento-meta-row">
                <QuotaFetchedLabel iso={current_account.quota_refreshed_at} now_ms={now_ms} locale={locale} />
              </div>
            </div>

            <div className="bento-active-actions">
              <button
                type="button"
                className={is_current_refreshing ? "bento-refresh-btn is-loading" : "bento-refresh-btn"}
                disabled={controls_locked}
                aria-busy={is_current_refreshing}
                onClick={() => on_refresh_one(current_account.id)}
              >
                <ActionIcon icon_name="refresh" />
                <span>{is_current_refreshing ? t("refreshing") : t("refresh_quota")}</span>
              </button>
            </div>
          </div>

          <div className="bento-banners">
            {current_account.tier_downgraded ? (
              <div className="tier-downgrade-banner" role="alert">
                <span className="critical-quota-icon">⚠️</span>
                <span>{t("tier_downgrade_warning")}</span>
              </div>
            ) : null}
            {is_current_critical ? (
              <div className="critical-quota-banner" role="alert">
                <div className="critical-quota-text">
                  <span className="critical-quota-icon">🚨</span>
                  <span>{t("quota_critical_warning")}</span>
                </div>
                {best_reserve ? (
                  <button
                    type="button"
                    className="critical-quick-switch-btn"
                    disabled={controls_locked}
                    onClick={() => on_switch_reserve(best_reserve.account)}
                  >
                    {t("quick_switch_reserve", {
                      label: best_reserve.account.label?.trim() || best_reserve.account.email.split("@")[0],
                      pct: String(best_reserve.percent),
                    })}
                  </button>
                ) : null}
              </div>
            ) : null}
            {current_account.needs_relogin ? (
              <div className="relogin-banner" role="alert">
                <span className="critical-quota-icon">🔑</span>
                <span>{t("account_relogin_warning")}</span>
              </div>
            ) : null}
          </div>

          {current_primary_rows.length === 0 ? (
            <p className="bento-no-quota">{t("no_quota")}</p>
          ) : (
            <>
              <div className="bento-gauges-row">
                {current_primary_rows.map((row) => {
                  const reset_status = formatResetLabel(row.reset_at, now_ms, t("quota_ready"));
                  const reset_text = reset_status.is_countdown
                    ? t("resets_in_short", { time: reset_status.text })
                    : reset_status.text;
                  return (
                    <CircularGauge
                      key={`bento-hero-${row.model_name}-${row.window}-${row.reset_at}`}
                      model_name={row.model_name}
                      percent={row.percent_remaining}
                      reset_text={reset_text}
                      window_label={row.window === "5h" ? "5H" : t("week")}
                      pool_group={row.pool_group}
                    />
                  );
                })}
              </div>
              {current_rows.length > 0 ? (
                <div className="bento-gauges-footer">
                  <button
                    type="button"
                    className="bento-view-models-btn"
                    onClick={() => on_open_models(current_account.id)}
                  >
                    <span>{t("view_all_models", { count: String(current_rows.length) })}</span>
                    <span aria-hidden="true">›</span>
                  </button>
                </div>
              ) : null}
            </>
          )}
        </article>
      ) : (
        <article className="bento-tile bento-active-tile bento-active-empty" aria-label={t("no_active_account")}>
          <div className="bento-active-empty-content">
            <h2 className="bento-active-empty-title">{t("no_active_account")}</h2>
            <p className="bento-active-empty-desc">{t("no_active_account_desc")}</p>
          </div>
        </article>
      )}

      <aside className="bento-tile bento-telemetry-tile">
        <div className="bento-telemetry-head">
          <span className="bento-telemetry-badge">⚡ TELEMETRY</span>
          <h3 className="bento-telemetry-title">{t("system_status")}</h3>
        </div>

        <div className="bento-telemetry-metrics">
          <div className="bento-metric-row">
            <span className="bento-metric-label">Antigravity IDE</span>
            <span className={`bento-metric-value ${ide_running ? "active-val" : "stopped-val"}`}>
              <span className={ide_running ? "pulse-dot-sm" : "stopped-dot-sm"} aria-hidden="true" />
              {ide_running ? t("ide_running_status") : t("ide_stopped_status")}
            </span>
          </div>
          <div className="bento-metric-row">
            <span className="bento-metric-label">{t("auto_check_quota")}</span>
            <span className="bento-metric-value mono">
              {!auto_check_quota
                ? t("auto_check_off")
                : ide_running
                  ? `${auto_check_interval_minutes}m`
                  : t("auto_check_paused")}
            </span>
          </div>
          <div className="bento-metric-row">
            <span className="bento-metric-label">{t("available_accounts")}</span>
            <span className="bento-metric-value mono font-bold">{accounts_count}</span>
          </div>
          <div className="bento-metric-row">
            <span className="bento-metric-label">{t("safe_mode").split(" (")[0]}</span>
            <span className={`bento-metric-value ${safe_mode ? "active-val" : ""}`}>
              {safe_mode
                ? `🛡️ ${locale === "vi" ? "Bật" : "On"}`
                : locale === "vi"
                  ? "Tắt"
                  : "Off"}
            </span>
          </div>
        </div>

        <button
          type="button"
          className="bento-telemetry-add-btn"
          onClick={on_start_oauth}
        >
          <ActionIcon icon_name="plus" />
          <span>{t("add_account")}</span>
        </button>
      </aside>
    </section>
  );
}
