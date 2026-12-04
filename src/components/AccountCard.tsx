import {
  formatResetCountdown,
  isAccountCritical,
  primaryRowsForWindow,
  quotaTone,
  rowsForWindow,
  type AccountRecord,
  type QuotaWindow,
} from "../filterAccounts";
import { formatDisplayEmail } from "../formatEmail";
import { localizeHostMessage, translate, type Locale, type MessageKey } from "../locale";
import { ActionIcon } from "./ActionIcon";
import { QuotaFetchedLabel } from "./QuotaFetchedLabel";

const phase_keys: Record<string, MessageKey> = {
  quitting: "phase_quitting",
  writing: "phase_writing",
  launching: "phase_launching",
};

interface AccountCardProps {
  account: AccountRecord;
  is_current: boolean;
  is_switching: boolean;
  is_refreshing: boolean;
  controls_locked: boolean;
  switch_phase: string | null;
  relaunch_account_id: string | null;
  quota_window: QuotaWindow;
  now_ms: number;
  locale: Locale;
  on_refresh_one: (account_id: string) => void;
  on_edit_meta: (account: AccountRecord) => void;
  on_delete: (account: AccountRecord) => void;
  on_switch: (account: AccountRecord) => void;
  on_relaunch: (account_id: string) => void;
  on_open_models: (account_id: string) => void;
}

export function AccountGridCard({
  account,
  is_current,
  is_switching,
  is_refreshing,
  controls_locked,
  switch_phase,
  relaunch_account_id,
  quota_window,
  now_ms,
  locale,
  on_refresh_one,
  on_edit_meta,
  on_delete,
  on_switch,
  on_relaunch,
  on_open_models,
}: AccountCardProps) {
  const t = (key: MessageKey, values?: Record<string, string>) => translate(locale, key, values);
  const all_rows = rowsForWindow(account, quota_window);
  const quota_rows = primaryRowsForWindow(account, quota_window, 4);
  const extra_model_count = Math.max(0, all_rows.length - quota_rows.length);
  const is_critical = is_current && isAccountCritical(account);

  return (
    <article className={is_current ? "bento-card current" : "bento-card"}>
      <div className="bento-card-top">
        <div className="bento-card-identity">
          <span className={is_current ? "account-status-dot active" : "account-status-dot"} aria-hidden="true" />
          <div className="bento-card-meta">
            <div className="bento-card-email" title={account.email}>{formatDisplayEmail(account.email)}</div>
            <div className="badge-row">
              {account.tier ? (
                <span className={`tier-badge ${account.tier.toLowerCase()}`}>
                  {account.tier === "FREE" ? "FREE" : account.tier}
                </span>
              ) : null}
              {account.label ? <span className="account-label-badge">{account.label}</span> : null}
              {account.protected ? (
                <span className="protected-badge" title={t("protected_account")}>🛡️</span>
              ) : null}
              {!is_current ? <span className="reserve-badge">{t("reserve_account")}</span> : null}
              {account.needs_relogin ? <span className="warn-badge">{t("relogin")}</span> : null}
            </div>
            <QuotaFetchedLabel iso={account.quota_refreshed_at} now_ms={now_ms} locale={locale} />
          </div>
        </div>
        <div className="bento-card-header-actions">
          <button
            className="icon-button"
            disabled={controls_locked}
            aria-label={t("edit_account_meta")}
            title={t("edit_account_meta")}
            onClick={() => on_edit_meta(account)}
          >
            <ActionIcon icon_name="tag" />
          </button>
          <button
            className={is_refreshing ? "icon-button refresh-btn is-loading" : "icon-button refresh-btn"}
            disabled={controls_locked}
            aria-busy={is_refreshing}
            aria-label={is_refreshing ? t("refreshing") : t("refresh")}
            title={is_refreshing ? t("refreshing") : t("refresh")}
            onClick={() => on_refresh_one(account.id)}
          >
            <ActionIcon icon_name="refresh" />
          </button>
          <button
            className="icon-button danger"
            disabled={controls_locked}
            aria-label={t("delete")}
            title={t("delete")}
            onClick={() => on_delete(account)}
          >
            <ActionIcon icon_name="trash" />
          </button>
        </div>
      </div>
      {is_critical ? (
        <div className="critical-quota-banner" role="alert">
          <span className="critical-quota-icon">🚨</span>
          <span>{t("quota_critical_warning")}</span>
        </div>
      ) : null}
      {account.tier_downgraded ? (
        <div className="tier-downgrade-banner" role="alert">
          <span className="critical-quota-icon">⚠️</span>
          <span>{t("tier_downgrade_warning")}</span>
        </div>
      ) : null}
      {account.needs_relogin ? (
        <div className="relogin-banner" role="alert">
          <span className="critical-quota-icon">🔑</span>
          <span>{t("account_relogin_warning")}</span>
        </div>
      ) : null}
      {is_switching && switch_phase ? (
        <p className="muted">{phase_keys[switch_phase] ? t(phase_keys[switch_phase]) : switch_phase}</p>
      ) : null}
      {is_refreshing ? (
        <p className="muted loading-line">
          <span className="spinner" aria-hidden="true" />
          {t("fetching_quota")}
        </p>
      ) : null}
      {quota_rows.length === 0 ? (
        <p className="muted">{t("no_quota")}</p>
      ) : (
        <div className="bento-mini-quotas">
          {quota_rows.map((row) => {
            const tone = quotaTone(row.percent_remaining);
            const countdown = formatResetCountdown(row.reset_at, now_ms);
            return (
              <div className={`bento-mini-bar ${tone}`} key={`${row.model_name}-${row.window}-${row.reset_at}`}>
                <div className="bento-mini-bar-labels">
                  <span
                    className="bento-mini-name"
                    title={row.pool_group ? `${row.model_name} • ${row.pool_group}` : row.model_name}
                  >
                    {row.model_name}
                  </span>
                  <span className="bento-mini-pct mono">{row.percent_remaining}%</span>
                </div>
                <div className="bento-mini-track">
                  <div
                    className="bento-mini-fill"
                    style={{ width: `${Math.max(0, Math.min(100, row.percent_remaining))}%` }}
                  />
                </div>
                {countdown ? (
                  <div className="bento-mini-reset-line mono" title={t("resets_in", { time: countdown })}>
                    {t("resets_in_short", { time: countdown })}
                  </div>
                ) : null}
              </div>
            );
          })}
          {extra_model_count > 0 ? (
            <button
              type="button"
              className="bento-more-models-btn"
              onClick={() => on_open_models(account.id)}
            >
              {t("more_models", { count: String(extra_model_count) })}
            </button>
          ) : null}
        </div>
      )}
      {account.last_error ? <p className="error-text">{localizeHostMessage(locale, account.last_error)}</p> : null}
      {relaunch_account_id === account.id ? (
        <button className="card-button" disabled={controls_locked} onClick={() => on_relaunch(account.id)}>
          {t("relaunch")}
        </button>
      ) : null}
      {!is_current ? (
        <button
          className="bento-switch-btn"
          disabled={controls_locked || account.needs_relogin}
          aria-label={t("switch_account")}
          title={t("switch_account")}
          onClick={() => on_switch(account)}
        >
          <ActionIcon icon_name="switch" />
          <span>{t("switch_to_this_account")}</span>
        </button>
      ) : (
        <div className="bento-current-indicator">
          <ActionIcon icon_name="check" />
          <span>{t("current")}</span>
        </div>
      )}
    </article>
  );
}

export function AccountListRow({
  account,
  is_current,
  is_switching,
  is_refreshing,
  controls_locked,
  switch_phase,
  quota_window,
  now_ms,
  locale,
  on_refresh_one,
  on_edit_meta,
  on_delete,
  on_switch,
  on_open_models,
}: Omit<AccountCardProps, "relaunch_account_id" | "on_relaunch">) {
  const t = (key: MessageKey, values?: Record<string, string>) => translate(locale, key, values);
  const all_rows = rowsForWindow(account, quota_window);
  const quota_rows = primaryRowsForWindow(account, quota_window, 4);
  const extra_model_count = Math.max(0, all_rows.length - quota_rows.length);
  const is_critical = is_current && isAccountCritical(account);
  const has_warning = account.tier_downgraded || account.needs_relogin || is_critical;

  return (
    <article className={is_current ? "account-row current" : "account-row"}>
      <div className="account-row-identity">
        <span className={is_current ? "account-status-dot active" : "account-status-dot"} aria-hidden="true" />
        <div className="account-row-details">
          <div className="account-row-email" title={account.email}>{formatDisplayEmail(account.email)}</div>
          <div className="account-row-badges">
            {account.tier ? (
              <span className={`tier-badge ${account.tier.toLowerCase()}`}>
                {account.tier === "FREE" ? "FREE" : account.tier}
              </span>
            ) : null}
            {account.label ? <span className="account-label-badge">{account.label}</span> : null}
            {account.protected ? (
              <span className="protected-badge" title={t("protected_account")}>🛡️</span>
            ) : null}
            {has_warning ? <span className="warn-badge" title={t("needs_attention")}>⚠️</span> : null}
          </div>
          <QuotaFetchedLabel iso={account.quota_refreshed_at} now_ms={now_ms} locale={locale} />
        </div>
      </div>

      <div className="account-row-quotas">
        {is_switching && switch_phase ? (
          <span className="muted">{phase_keys[switch_phase] ? t(phase_keys[switch_phase]) : switch_phase}</span>
        ) : is_refreshing ? (
          <span className="muted loading-line">
            <span className="spinner" aria-hidden="true" />
            {t("fetching_quota")}
          </span>
        ) : quota_rows.length === 0 ? (
          <span className="muted text-xs">{t("no_quota")}</span>
        ) : (
          <>
            {quota_rows.map((row) => {
              const tone = quotaTone(row.percent_remaining);
              const countdown = formatResetCountdown(row.reset_at, now_ms);
              const reset_suffix = countdown ? ` • ${t("resets_in", { time: countdown })}` : "";
              return (
                <div
                  key={`${row.model_name}-${row.window}`}
                  className={`compact-quota-chip ${tone}`}
                  title={
                    row.pool_group
                      ? `${row.model_name} (${row.pool_group}): ${row.percent_remaining}%${reset_suffix}`
                      : `${row.model_name}: ${row.percent_remaining}%${reset_suffix}`
                  }
                >
                  <span className="compact-quota-name">{row.model_name}</span>
                  <span className="compact-quota-pct mono">{row.percent_remaining}%</span>
                  {countdown ? <span className="compact-quota-reset mono">· {countdown}</span> : null}
                </div>
              );
            })}
            {extra_model_count > 0 ? (
              <button
                type="button"
                className="compact-more-models-btn"
                title={t("view_all_models", { count: String(all_rows.length) })}
                onClick={() => on_open_models(account.id)}
              >
                +{extra_model_count}
              </button>
            ) : null}
          </>
        )}
      </div>

      <div className="account-row-actions">
        <button
          className="icon-button"
          disabled={controls_locked}
          aria-label={t("edit_account_meta")}
          title={t("edit_account_meta")}
          onClick={() => on_edit_meta(account)}
        >
          <ActionIcon icon_name="tag" />
        </button>
        <button
          className={is_refreshing ? "icon-button refresh-btn is-loading" : "icon-button refresh-btn"}
          disabled={controls_locked}
          aria-busy={is_refreshing}
          aria-label={is_refreshing ? t("refreshing") : t("refresh")}
          title={is_refreshing ? t("refreshing") : t("refresh")}
          onClick={() => on_refresh_one(account.id)}
        >
          <ActionIcon icon_name="refresh" />
        </button>
        {!is_current ? (
          <button
            className="action-button primary compact-switch-btn"
            disabled={controls_locked || account.needs_relogin}
            aria-label={t("switch_account")}
            title={t("switch_account")}
            onClick={() => on_switch(account)}
          >
            <ActionIcon icon_name="switch" />
            <span>{t("switch_account")}</span>
          </button>
        ) : (
          <span className="current-badge-indicator">
            <ActionIcon icon_name="check" />
            <span>{t("current")}</span>
          </span>
        )}
        <button
          className="icon-button danger"
          disabled={controls_locked}
          aria-label={t("delete")}
          title={t("delete")}
          onClick={() => on_delete(account)}
        >
          <ActionIcon icon_name="trash" />
        </button>
      </div>
    </article>
  );
}
