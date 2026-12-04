import {
  formatResetLabel,
  groupQuotaByPool,
  lockedModelsForAccount,
  quotaTone,
  rowsForWindow,
  type AccountRecord,
  type QuotaWindow,
} from "../filterAccounts";
import { translate, type Locale } from "../locale";

interface ModelsModalProps {
  account: AccountRecord;
  quota_window: QuotaWindow;
  now_ms: number;
  locale: Locale;
  on_close: () => void;
}

export function ModelsModal({
  account,
  quota_window,
  now_ms,
  locale,
  on_close,
}: ModelsModalProps) {
  const t = (key: Parameters<typeof translate>[1], values?: Record<string, string>) =>
    translate(locale, key, values);
  const rows = rowsForWindow(account, quota_window);
  const pools = groupQuotaByPool(rows, t("other_models"));
  const locked = lockedModelsForAccount(account);

  return (
    <div
      className="dialog-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          on_close();
        }
      }}
    >
      <div className="dialog models-dialog" role="dialog" aria-modal="true" aria-label={t("supported_models_title")}>
        <header className="models-modal-header">
          <div className="models-modal-title-wrap">
            <div className="models-modal-title-row">
              <h2>{t("supported_models_title")}</h2>
              {account.tier ? (
                <span className={`tier-badge ${account.tier.toLowerCase()}`}>
                  {account.tier === "FREE" ? "FREE" : account.tier}
                </span>
              ) : null}
              <span className="bento-gauge-window">{quota_window === "5h" ? "5H" : t("week")}</span>
            </div>
            <p className="models-modal-email">{account.email}</p>
            <p className="models-modal-subtitle">
              {t("supported_models_subtitle", { window: quota_window === "5h" ? "5H" : t("week") })}
            </p>
          </div>
          <button
            type="button"
            className="settings-close-btn"
            aria-label={t("close")}
            onClick={on_close}
          >
            ✕
          </button>
        </header>

        <div className="models-modal-body">
          {pools.length === 0 && locked.length === 0 ? (
            <p className="muted">{t("no_quota")}</p>
          ) : (
            <>
              {pools.map((pool) => {
                const tone = quotaTone(pool.percent_remaining);
                const reset_status = formatResetLabel(pool.reset_at, now_ms, t("quota_ready"));
                const reset_line = reset_status.is_countdown
                  ? t("resets_in", { time: reset_status.text })
                  : reset_status.text;
                return (
                  <section key={pool.pool_name} className={`models-pool-card ${tone}`}>
                    <div className="models-pool-header">
                      <div className="models-pool-title-group">
                        <h3 className="models-pool-name">{pool.pool_name}</h3>
                        <span className="models-pool-shared-badge">{t("shared_quota_pool")}</span>
                      </div>
                      <span className="models-pool-pct mono">{pool.percent_remaining}%</span>
                    </div>
                    <div className="bento-mini-track">
                      <div
                        className="bento-mini-fill"
                        style={{ width: `${Math.max(0, Math.min(100, pool.percent_remaining))}%` }}
                      />
                    </div>
                    <div className="models-pool-reset">{reset_line}</div>
                    <ul className="models-pool-list">
                      {pool.rows.map((row) => (
                        <li key={`${pool.pool_name}-${row.model_name}`} className="models-pool-item">
                          <span className="models-pool-item-dot" aria-hidden="true" />
                          <span className="models-pool-item-name">{row.model_name}</span>
                        </li>
                      ))}
                    </ul>
                  </section>
                );
              })}
              {locked.length > 0 ? (
                <section className="models-pool-card models-pool-locked">
                  <div className="models-pool-header">
                    <div className="models-pool-title-group">
                      <h3 className="models-pool-name">{t("locked_models_title")}</h3>
                      <span className="models-pool-shared-badge">{t("locked_models_badge")}</span>
                    </div>
                  </div>
                  <ul className="models-pool-list">
                    {locked.map((row) => (
                      <li key={`locked-${row.model_name}`} className="models-pool-item locked">
                        <span className="models-pool-item-lock" aria-hidden="true">🔒</span>
                        <span className="models-pool-item-name">{row.model_name}</span>
                      </li>
                    ))}
                  </ul>
                </section>
              ) : null}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
