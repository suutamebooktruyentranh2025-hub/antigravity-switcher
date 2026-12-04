import { useState } from "react";
import { parseCommandError } from "../api";
import type { AccountRecord } from "../filterAccounts";
import { localizeHostMessage, translate, type Locale } from "../locale";

interface AccountMetaModalProps {
  account: AccountRecord;
  locale: Locale;
  saving: boolean;
  on_save: (account_id: string, label: string | null, protected_flag: boolean) => Promise<void>;
  on_close: () => void;
}

export function AccountMetaModal({
  account,
  locale,
  saving,
  on_save,
  on_close,
}: AccountMetaModalProps) {
  const [label, setLabel] = useState(account.label ?? "");
  const [is_protected, setIsProtected] = useState(Boolean(account.protected));
  const [error_text, setErrorText] = useState<string | null>(null);
  const t = (key: Parameters<typeof translate>[1], values?: Record<string, string>) =>
    translate(locale, key, values);

  const presets = [
    t("preset_personal"),
    t("preset_work"),
    t("preset_family"),
    t("preset_reserve"),
  ];

  async function handleSubmit(event: React.FormEvent) {
    event.preventDefault();
    setErrorText(null);
    try {
      await on_save(account.id, label.trim() || null, is_protected);
    } catch (err) {
      setErrorText(localizeHostMessage(locale, parseCommandError(err).message));
    }
  }

  return (
    <div
      className="dialog-backdrop"
      onClick={(event) => {
        if (event.target === event.currentTarget && !saving) {
          on_close();
        }
      }}
    >
      <div className="dialog meta-dialog" role="dialog" aria-modal="true" aria-label={t("edit_account_meta")}>
        <header className="models-modal-header">
          <div>
            <h2 style={{ margin: 0, fontSize: 16 }}>{t("edit_account_meta")}</h2>
            <p className="models-modal-email" style={{ marginTop: 4 }}>{account.email}</p>
          </div>
          <button
            type="button"
            className="settings-close-btn"
            aria-label={t("close")}
            disabled={saving}
            onClick={on_close}
          >
            ✕
          </button>
        </header>

        <form onSubmit={(e) => void handleSubmit(e)} className="meta-form">
          <div className="meta-field">
            <label htmlFor="account-label-input" className="settings-card-title">
              {t("account_label")}
            </label>
            <input
              id="account-label-input"
              type="text"
              maxLength={40}
              autoFocus
              className="search-input meta-input"
              placeholder={t("account_label_placeholder")}
              value={label}
              onChange={(event) => setLabel(event.target.value)}
            />
            <div className="meta-presets-row">
              <span className="meta-presets-caption">{t("account_label_presets")}:</span>
              {presets.map((preset) => (
                <button
                  key={preset}
                  type="button"
                  className={`meta-preset-chip ${label.trim() === preset ? "active" : ""}`}
                  onClick={() => setLabel(label.trim() === preset ? "" : preset)}
                >
                  {preset}
                </button>
              ))}
            </div>
          </div>

          <div className="settings-card-section meta-protect-box">
            <div className="settings-row-split">
              <div className="settings-row-content">
                <div className="settings-card-title">{t("protected_account")}</div>
                <p className="settings-card-desc">{t("protected_account_desc")}</p>
              </div>
              <label className="toggle-switch">
                <input
                  type="checkbox"
                  checked={is_protected}
                  onChange={(event) => setIsProtected(event.target.checked)}
                />
                <span className="toggle-slider" />
              </label>
            </div>
          </div>

          {error_text ? <p className="error-text">{error_text}</p> : null}

          <div className="dialog-actions">
            <button type="button" className="action-button" disabled={saving} onClick={on_close}>
              {t("cancel")}
            </button>
            <button type="submit" className="action-button primary" disabled={saving}>
              {t("save")}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
