import { useEffect, useRef, useState } from "react";
import {
  checkForUpdates,
  deleteAccount,
  finishOAuthLogin,
  getAutoCheckInterval,
  getAutoCheckQuota,
  getLaunchAtLogin,
  getSafeMode,
  listAccounts,
  listenAccountsChanged,
  listenOAuthCallback,
  listenRefreshingAccount,
  listenSwitchPhase,
  openExternalUrl,
  parseCommandError,
  readAppVersion,
  refreshAccount,
  refreshAllAccounts,
  relaunchAntigravity,
  setAutoCheckInterval,
  setAutoCheckQuota,
  setLaunchAtLogin,
  setSafeMode,
  setUiLocale,
  startOAuthLogin,
  switchAccount,
  updateAccountMeta,
  type UpdateCheckResult,
} from "./api";
import appLogo from "./assets/logo.png";
import { normalizeAutoCheckInterval } from "./checkInterval";
import {
  COLOR_SCHEME_STORAGE_KEY,
  readColorScheme,
  resolveColorScheme,
  type ColorScheme,
  type ResolvedScheme,
} from "./colorScheme";
import { copyLinkMessageKey, copyLinkPhaseAfterWrite, type CopyLinkPhase } from "./copyLink";
import {
  bestReserveAccount,
  countTiers,
  isRapidSwitch,
  minPercentForWindow,
  sortAccounts,
  visibleAccounts,
  type AccountRecord,
  type QuotaWindow,
  type SortMode,
  type TierFilter,
} from "./filterAccounts";
import {
  LOCALE_STORAGE_KEY,
  localizeHostMessage,
  readLocale,
  translate,
  type Locale,
  type MessageKey,
} from "./locale";
import { DEFAULT_THEME_PRESET, THEME_PRESET_STORAGE_KEY, readThemePreset } from "./themePresets";
import { UpdateModal } from "./UpdateModal";
import { readViewMode, VIEW_MODE_STORAGE_KEY, type ViewMode } from "./viewMode";
import { AccountGridCard, AccountListRow } from "./components/AccountCard";
import { AccountMetaModal } from "./components/AccountMetaModal";
import { ActionIcon } from "./components/ActionIcon";
import { ActiveHeroSection } from "./components/ActiveHeroSection";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { ModelsModal } from "./components/ModelsModal";
import { SettingsModal, type SettingsTab } from "./components/SettingsModal";

const SORT_MODE_STORAGE_KEY = "accounts_sort_mode";
const LAST_SWITCH_STORAGE_KEY = "last_account_switch_ms";

function storedColorScheme(): ColorScheme {
  return readColorScheme(localStorage.getItem(COLOR_SCHEME_STORAGE_KEY));
}

function storedThemePreset(): string {
  return readThemePreset(localStorage.getItem(THEME_PRESET_STORAGE_KEY));
}

function storedLocale(): Locale {
  return readLocale(localStorage.getItem(LOCALE_STORAGE_KEY));
}

function storedQuotaWindow(): QuotaWindow {
  return localStorage.getItem("accounts_quota_window") === "weekly" ? "weekly" : "5h";
}

function storedSortMode(): SortMode {
  const saved = localStorage.getItem(SORT_MODE_STORAGE_KEY);
  return saved === "quota_desc" || saved === "reset_asc" ? saved : "default";
}

function storedLastSwitchMs(): number | null {
  const raw = localStorage.getItem(LAST_SWITCH_STORAGE_KEY);
  if (!raw) {
    return null;
  }
  const parsed = Number(raw);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : null;
}

interface PendingSwitchConfirm {
  account: AccountRecord;
  reason: "protected" | "rapid";
  protected_email: string;
}

export function App() {
  const [accounts, setAccounts] = useState<AccountRecord[]>([]);
  const [current_account_id, setCurrentAccountId] = useState<string | null>(null);
  const [ide_running, setIdeRunning] = useState(true);
  const [search_query, setSearchQuery] = useState("");
  const [quota_window, setQuotaWindow] = useState<QuotaWindow>(storedQuotaWindow);
  const [tier_filter, setTierFilter] = useState<TierFilter>("ALL");
  const [sort_mode, setSortMode] = useState<SortMode>(storedSortMode);
  const [color_scheme, setColorScheme] = useState<ColorScheme>(storedColorScheme);
  const [theme_preset, setThemePreset] = useState(storedThemePreset);
  const [locale, setLocale] = useState<Locale>(storedLocale);
  const [system_dark, setSystemDark] = useState(() => window.matchMedia("(prefers-color-scheme: dark)").matches);
  const [settings_open, setSettingsOpen] = useState(false);
  const [settings_tab, setSettingsTab] = useState<SettingsTab>("general");
  const [app_version, setAppVersion] = useState<string | null>(null);
  const [busy_switch_id, setBusySwitchId] = useState<string | null>(null);
  const [switch_phase, setSwitchPhase] = useState<string | null>(null);
  const [manual_refreshing_id, setManualRefreshingId] = useState<string | null>(null);
  const [auto_refreshing_id, setAutoRefreshingId] = useState<string | null>(null);
  const [relaunch_account_id, setRelaunchAccountId] = useState<string | null>(null);
  const [add_open, setAddOpen] = useState(false);
  const [oauth_url, setOauthUrl] = useState("");
  const [copy_link_phase, setCopyLinkPhase] = useState<CopyLinkPhase>("idle");
  const [oauth_notice, setOauthNotice] = useState<{ key: MessageKey } | { text: string } | null>(null);
  const [oauth_failed, setOauthFailed] = useState(false);
  const [delete_target, setDeleteTarget] = useState<AccountRecord | null>(null);
  const [meta_modal_account, setMetaModalAccount] = useState<AccountRecord | null>(null);
  const [saving_meta, setSavingMeta] = useState(false);
  const [switch_confirm, setSwitchConfirm] = useState<PendingSwitchConfirm | null>(null);
  const [auto_check_quota, setAutoCheckQuotaState] = useState(true);
  const [auto_check_interval_minutes, setAutoCheckIntervalMinutes] = useState(10);
  const [safe_mode, setSafeModeState] = useState(true);
  const [launch_at_login, setLaunchAtLoginState] = useState(false);
  const [last_switch_ms, setLastSwitchMs] = useState<number | null>(storedLastSwitchMs);
  const [global_notice, setGlobalNotice] = useState<string | null>(null);
  const [update_info, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [checking_update, setCheckingUpdate] = useState(false);
  const [update_check_notice, setUpdateCheckNotice] = useState<string | null>(null);
  const [now_ms, setNowMs] = useState(() => Date.now());
  const [view_mode, setViewMode] = useState<ViewMode>(() => readViewMode(localStorage.getItem(VIEW_MODE_STORAGE_KEY)));
  const [hero_copied, setHeroCopied] = useState(false);
  const [models_modal_account_id, setModelsModalAccountId] = useState<string | null>(null);

  const search_input_ref = useRef<HTMLInputElement>(null);
  const oauth_active_ref = useRef(false);
  const oauth_finishing_ref = useRef(false);
  const finish_oauth_ref = useRef<() => Promise<void>>(async () => {});
  const refresh_one_ref = useRef<(account_id: string) => Promise<void>>(async () => {});
  const shortcut_state_ref = useRef({
    can_refresh_current: false,
    current_account_id: null as string | null,
    any_modal_open: false,
  });

  async function reload() {
    const list = await listAccounts();
    setAccounts(list.accounts);
    setCurrentAccountId(list.current_account_id);
    setIdeRunning(list.ide_running);
  }

  function showGlobalNotice(message: string) {
    setGlobalNotice(message);
  }

  useEffect(() => {
    if (!global_notice) {
      return;
    }
    const timer = window.setTimeout(() => setGlobalNotice(null), 6000);
    return () => window.clearTimeout(timer);
  }, [global_notice]);

  async function onCopyHeroEmail(email: string) {
    try {
      await navigator.clipboard.writeText(email);
      setHeroCopied(true);
      setTimeout(() => setHeroCopied(false), 2000);
    } catch {}
  }

  async function onFinishOAuth() {
    if (oauth_finishing_ref.current || !oauth_active_ref.current) {
      return;
    }
    oauth_finishing_ref.current = true;
    oauth_active_ref.current = false;
    setOauthFailed(false);
    setOauthNotice({ key: "oauth_saving" });
    try {
      await finishOAuthLogin();
      setAddOpen(false);
      setOauthUrl("");
      setOauthNotice(null);
      setCopyLinkPhase("idle");
      await reload();
    } catch (error) {
      oauth_active_ref.current = true;
      setOauthFailed(true);
      setOauthNotice({ text: parseCommandError(error).message });
    } finally {
      oauth_finishing_ref.current = false;
    }
  }

  finish_oauth_ref.current = onFinishOAuth;

  useEffect(() => {
    void readAppVersion().then(setAppVersion);
    void getAutoCheckQuota().then(setAutoCheckQuotaState);
    void getAutoCheckInterval().then((minutes) => setAutoCheckIntervalMinutes(normalizeAutoCheckInterval(minutes)));
    void getSafeMode().then(setSafeModeState);
    void getLaunchAtLogin().then(setLaunchAtLoginState);
    void checkForUpdates()
      .then((res) => {
        if (res.has_update) {
          setUpdateInfo(res);
        }
      })
      .catch(() => {});
    void reload();
    const timer = window.setInterval(() => setNowMs(Date.now()), 30000);
    let unlisten_phase = () => {};
    let unlisten_oauth = () => {};
    let unlisten_accounts = () => {};
    let unlisten_refreshing = () => {};
    void listenSwitchPhase((event) => {
      setBusySwitchId(event.account_id);
      setSwitchPhase(event.phase);
    }).then((stop) => {
      unlisten_phase = stop;
    });
    void listenRefreshingAccount((accountId) => {
      setAutoRefreshingId(accountId);
    }).then((stop) => {
      unlisten_refreshing = stop;
    });
    void listenAccountsChanged(() => {
      setBusySwitchId(null);
      setSwitchPhase(null);
      void reload();
    }).then((stop) => {
      unlisten_accounts = stop;
    });
    void listenOAuthCallback(() => {
      void finish_oauth_ref.current();
    }).then((stop) => {
      unlisten_oauth = stop;
    });
    return () => {
      window.clearInterval(timer);
      unlisten_phase();
      unlisten_oauth();
      unlisten_accounts();
      unlisten_refreshing();
    };
  }, []);

  useEffect(() => {
    localStorage.setItem(VIEW_MODE_STORAGE_KEY, view_mode);
  }, [view_mode]);

  useEffect(() => {
    localStorage.setItem(SORT_MODE_STORAGE_KEY, sort_mode);
  }, [sort_mode]);

  useEffect(() => {
    localStorage.setItem("accounts_quota_window", quota_window);
  }, [quota_window]);

  useEffect(() => {
    const media_query = window.matchMedia("(prefers-color-scheme: dark)");
    const apply_scheme = () => {
      const next_dark = media_query.matches;
      setSystemDark(next_dark);
      document.documentElement.dataset.colorScheme = resolveColorScheme(color_scheme, next_dark);
    };
    apply_scheme();
    localStorage.setItem(COLOR_SCHEME_STORAGE_KEY, color_scheme);
    media_query.addEventListener("change", apply_scheme);
    return () => media_query.removeEventListener("change", apply_scheme);
  }, [color_scheme]);

  useEffect(() => {
    if (theme_preset === DEFAULT_THEME_PRESET) {
      delete document.documentElement.dataset.theme;
    } else {
      document.documentElement.dataset.theme = theme_preset;
    }
    localStorage.setItem(THEME_PRESET_STORAGE_KEY, theme_preset);
  }, [theme_preset]);

  useEffect(() => {
    document.documentElement.lang = locale;
    localStorage.setItem(LOCALE_STORAGE_KEY, locale);
    void setUiLocale(locale);
  }, [locale]);

  const resolved_scheme: ResolvedScheme = resolveColorScheme(color_scheme, system_dark);
  const t = (key: MessageKey, values?: Record<string, string>) => translate(locale, key, values);
  const oauth_message = oauth_notice
    ? "key" in oauth_notice
      ? t(oauth_notice.key)
      : localizeHostMessage(locale, oauth_notice.text)
    : "";
  const counts = countTiers(accounts, search_query);
  const filtered_visible = visibleAccounts(accounts, search_query, tier_filter);
  const visible = sortAccounts(filtered_visible, sort_mode, quota_window, now_ms);
  const refreshing_id = manual_refreshing_id ?? auto_refreshing_id;
  const controls_locked = busy_switch_id !== null || refreshing_id !== null;

  const current_account = accounts.find((a) => a.id === current_account_id);
  const models_modal_account = models_modal_account_id
    ? accounts.find((a) => a.id === models_modal_account_id) ?? null
    : null;
  const is_current_refreshing = current_account
    ? refreshing_id === "all" || refreshing_id === current_account.id
    : false;

  shortcut_state_ref.current = {
    can_refresh_current: !controls_locked && Boolean(current_account_id),
    current_account_id,
    any_modal_open: Boolean(
      settings_open ||
        models_modal_account_id ||
        meta_modal_account ||
        delete_target ||
        switch_confirm ||
        add_open,
    ),
  };

  useEffect(() => {
    const on_key_down = (event: KeyboardEvent) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "f") {
        event.preventDefault();
        search_input_ref.current?.focus();
        search_input_ref.current?.select();
        return;
      }
      if ((event.metaKey || event.ctrlKey) && event.key === ",") {
        event.preventDefault();
        setSettingsTab("general");
        setSettingsOpen(true);
        return;
      }
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "r") {
        event.preventDefault();
        const snap = shortcut_state_ref.current;
        if (!snap.any_modal_open && snap.can_refresh_current && snap.current_account_id) {
          void refresh_one_ref.current(snap.current_account_id);
        }
        return;
      }
      if (event.key === "Escape") {
        setSettingsOpen(false);
        setModelsModalAccountId(null);
        setMetaModalAccount(null);
        setDeleteTarget(null);
        setSwitchConfirm(null);
        if (oauth_active_ref.current) {
          oauth_active_ref.current = false;
        }
        setAddOpen(false);
      }
    };
    window.addEventListener("keydown", on_key_down);
    return () => window.removeEventListener("keydown", on_key_down);
  }, []);

  async function onRefreshAll() {
    setManualRefreshingId("all");
    setGlobalNotice(null);
    try {
      const result = await refreshAllAccounts();
      setAccounts(result.accounts);
      if (result.failed_count > 0) {
        const ok = Math.max(0, result.accounts.length - result.failed_count);
        const summary = t("refresh_all_partial_failure", {
          ok: String(ok),
          total: String(result.accounts.length),
          failed: String(result.failed_count),
        });
        showGlobalNotice(
          result.error_summary ? `${summary} ${localizeHostMessage(locale, result.error_summary)}` : summary,
        );
      }
    } catch (error) {
      const parsed = parseCommandError(error);
      showGlobalNotice(localizeHostMessage(locale, parsed.message));
    } finally {
      setManualRefreshingId(null);
    }
  }

  async function onRefreshOne(account_id: string) {
    setManualRefreshingId(account_id);
    try {
      const updated = await refreshAccount(account_id);
      setAccounts((current) => current.map((account) => (account.id === updated.id ? updated : account)));
    } catch (error) {
      const parsed = parseCommandError(error);
      showGlobalNotice(localizeHostMessage(locale, parsed.message));
    } finally {
      setManualRefreshingId(null);
    }
  }

  refresh_one_ref.current = onRefreshOne;

  async function onToggleAutoCheck(enabled: boolean) {
    setAutoCheckQuotaState(enabled);
    await setAutoCheckQuota(enabled);
  }

  async function onChangeCheckInterval(raw_minutes: number) {
    const saved_minutes = normalizeAutoCheckInterval(raw_minutes);
    setAutoCheckIntervalMinutes(saved_minutes);
    const stored_minutes = await setAutoCheckInterval(saved_minutes);
    setAutoCheckIntervalMinutes(normalizeAutoCheckInterval(stored_minutes));
  }

  async function onToggleSafeMode(enabled: boolean) {
    setSafeModeState(enabled);
    await setSafeMode(enabled);
  }

  async function onToggleLaunchAtLogin(enabled: boolean) {
    try {
      const stored = await setLaunchAtLogin(enabled);
      setLaunchAtLoginState(stored);
    } catch (error) {
      showGlobalNotice(localizeHostMessage(locale, parseCommandError(error).message));
    }
  }

  async function onManualCheckUpdates() {
    setCheckingUpdate(true);
    setUpdateCheckNotice(null);
    try {
      const res = await checkForUpdates();
      if (res.has_update) {
        setUpdateInfo(res);
      } else {
        setUpdateCheckNotice(t("already_latest_version"));
      }
    } catch (err) {
      setUpdateCheckNotice(String(err));
    } finally {
      setCheckingUpdate(false);
    }
  }

  function requestSwitch(account: AccountRecord) {
    if (safe_mode) {
      if (account.protected) {
        setSwitchConfirm({
          account,
          reason: "protected",
          protected_email: account.email,
        });
        return;
      }
      if (current_account?.protected) {
        setSwitchConfirm({
          account,
          reason: "protected",
          protected_email: current_account.email,
        });
        return;
      }
      if (isRapidSwitch(last_switch_ms, Date.now(), safe_mode)) {
        setSwitchConfirm({
          account,
          reason: "rapid",
          protected_email: account.email,
        });
        return;
      }
    }
    void performSwitch(account.id);
  }

  async function performSwitch(account_id: string) {
    setRelaunchAccountId(null);
    setBusySwitchId(account_id);
    setSwitchPhase("quitting");
    try {
      const updated = await switchAccount(account_id);
      const switched_at = Date.now();
      setLastSwitchMs(switched_at);
      localStorage.setItem(LAST_SWITCH_STORAGE_KEY, String(switched_at));
      setCurrentAccountId(updated.id);
      setAccounts((current) =>
        current.map((account) => (account.id === updated.id ? { ...updated, last_error: null } : account)),
      );
    } catch (error) {
      const parsed = parseCommandError(error);
      setRelaunchAccountId(parsed.code === "launch_failed" ? account_id : null);
      setAccounts((current) =>
        current.map((account) =>
          account.id === account_id
            ? { ...account, last_error: parsed.message, needs_relogin: parsed.code === "relogin" }
            : account,
        ),
      );
    } finally {
      setBusySwitchId(null);
      setSwitchPhase(null);
    }
  }

  async function onRelaunch(account_id: string) {
    setManualRefreshingId(`relaunch:${account_id}`);
    try {
      await relaunchAntigravity();
      setRelaunchAccountId(null);
      setAccounts((current) =>
        current.map((account) => (account.id === account_id ? { ...account, last_error: null } : account)),
      );
      await reload();
    } catch (error) {
      setAccounts((current) =>
        current.map((account) =>
          account.id === account_id ? { ...account, last_error: parseCommandError(error).message } : account,
        ),
      );
    } finally {
      setManualRefreshingId(null);
    }
  }

  async function onSaveMeta(account_id: string, label: string | null, is_protected: boolean) {
    setSavingMeta(true);
    try {
      const updated = await updateAccountMeta(account_id, label, is_protected);
      setAccounts((current) => current.map((account) => (account.id === updated.id ? updated : account)));
      setMetaModalAccount(null);
    } finally {
      setSavingMeta(false);
    }
  }

  async function onCopyOauthLink() {
    try {
      await navigator.clipboard.writeText(oauth_url);
      setCopyLinkPhase(copyLinkPhaseAfterWrite(true));
    } catch {
      setCopyLinkPhase(copyLinkPhaseAfterWrite(false));
    }
  }

  async function onStartOAuth() {
    setOauthFailed(false);
    setOauthNotice({ key: "oauth_opening" });
    setCopyLinkPhase("idle");
    setAddOpen(true);
    try {
      const started = await startOAuthLogin();
      oauth_active_ref.current = true;
      setOauthUrl(started.url);
      setOauthFailed(!started.browser_opened);
      setOauthNotice({ key: started.browser_opened ? "oauth_chrome" : "oauth_chrome_failed" });
    } catch (error) {
      oauth_active_ref.current = false;
      setOauthFailed(true);
      setOauthNotice({ text: parseCommandError(error).message });
    }
  }

  async function onConfirmDelete() {
    if (!delete_target) {
      return;
    }
    try {
      await deleteAccount(delete_target.id);
      if (current_account_id === delete_target.id) {
        setCurrentAccountId(null);
      }
      setDeleteTarget(null);
      await reload();
    } catch (error) {
      setAccounts((current) =>
        current.map((account) =>
          account.id === delete_target.id ? { ...account, last_error: parseCommandError(error).message } : account,
        ),
      );
      setDeleteTarget(null);
    }
  }

  return (
    <main className="app-shell">
      <header className="app-titlebar">
        <div className="app-titlebar-brand">
          <img src={appLogo} alt="Logo" className="brand-logo-img" />
          <span className="brand-name">{t("dashboard_title")}</span>
          {app_version ? <span className="brand-version">{app_version}</span> : null}
        </div>
        <div className="app-titlebar-actions">
          <button
            className={refreshing_id === "all" ? "icon-button refresh-btn is-loading" : "icon-button refresh-btn"}
            disabled={controls_locked || accounts.length === 0}
            aria-busy={refreshing_id === "all"}
            aria-label={refreshing_id === "all" ? t("refreshing") : t("refresh_all")}
            title={refreshing_id === "all" ? t("refreshing") : t("refresh_all")}
            onClick={() => void onRefreshAll()}
          >
            <ActionIcon icon_name="refresh" />
          </button>
          <button
            className="icon-button"
            aria-label={t("settings")}
            title={t("settings")}
            onClick={() => {
              setSettingsTab("general");
              setSettingsOpen(true);
            }}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
              <circle cx="12" cy="12" r="3" />
              <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9c.3.6.9 1 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
            </svg>
          </button>
        </div>
      </header>

      {accounts.length > 0 ? (
        <ActiveHeroSection
          current_account={current_account}
          accounts_count={accounts.length}
          quota_window={quota_window}
          now_ms={now_ms}
          locale={locale}
          controls_locked={controls_locked}
          is_current_refreshing={is_current_refreshing}
          hero_copied={hero_copied}
          ide_running={ide_running}
          auto_check_quota={auto_check_quota}
          auto_check_interval_minutes={auto_check_interval_minutes}
          safe_mode={safe_mode}
          best_reserve={(() => {
            const candidate = bestReserveAccount(accounts, current_account_id, "5h");
            const percent = candidate ? minPercentForWindow(candidate, "5h") : null;
            return candidate && percent !== null ? { account: candidate, percent } : null;
          })()}
          on_copy_email={(email) => void onCopyHeroEmail(email)}
          on_refresh_one={(account_id) => void onRefreshOne(account_id)}
          on_open_models={(account_id) => setModelsModalAccountId(account_id)}
          on_edit_meta={(account) => setMetaModalAccount(account)}
          on_start_oauth={() => void onStartOAuth()}
          on_switch_reserve={requestSwitch}
        />
      ) : null}

      <header className="toolbar">
        <input
          ref={search_input_ref}
          className="search-input"
          placeholder={`${t("search_placeholder")} (⌘F)`}
          value={search_query}
          onChange={(event) => setSearchQuery(event.target.value)}
        />
        <div className="segment">
          <button
            className={quota_window === "5h" ? "segment-button active" : "segment-button"}
            onClick={() => setQuotaWindow("5h")}
          >
            5H
          </button>
          <button
            className={quota_window === "weekly" ? "segment-button active" : "segment-button"}
            onClick={() => setQuotaWindow("weekly")}
          >
            {t("week")}
          </button>
        </div>
        <div className="segment filter-segment">
          <button className={tier_filter === "ALL" ? "segment-button active" : "segment-button"} onClick={() => setTierFilter("ALL")}>
            {t("all")} <span>{counts.all_count}</span>
          </button>
          <button className={tier_filter === "PRO" ? "segment-button active" : "segment-button"} onClick={() => setTierFilter("PRO")}>
            PRO <span>{counts.pro_count}</span>
          </button>
          <button className={tier_filter === "ULTRA" ? "segment-button active" : "segment-button"} onClick={() => setTierFilter("ULTRA")}>
            ULTRA <span>{counts.ultra_count}</span>
          </button>
          <button className={tier_filter === "FREE" ? "segment-button active" : "segment-button"} onClick={() => setTierFilter("FREE")}>
            FREE <span>{counts.free_count}</span>
          </button>
        </div>
        <div className="toolbar-select-wrap">
          <select
            className="toolbar-sort-select"
            aria-label={t("sort_by")}
            value={sort_mode}
            onChange={(event) => setSortMode(event.target.value as SortMode)}
          >
            <option value="default">{t("sort_default")}</option>
            <option value="quota_desc">{t("sort_quota_desc")}</option>
            <option value="reset_asc">{t("sort_reset_asc")}</option>
          </select>
          <svg
            className="toolbar-select-chevron"
            width="14"
            height="14"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2.2"
            strokeLinecap="round"
            strokeLinejoin="round"
            aria-hidden="true"
          >
            <path d="m7 15 5 5 5-5" />
            <path d="m7 9 5-5 5 5" />
          </svg>
        </div>
        <div className="segment view-mode-segment">
          <button
            className={view_mode === "grid" ? "segment-button active" : "segment-button"}
            title={t("view_grid")}
            aria-label={t("view_grid")}
            onClick={() => setViewMode("grid")}
          >
            <ActionIcon icon_name="grid" />
          </button>
          <button
            className={view_mode === "list" ? "segment-button active" : "segment-button"}
            title={t("view_list")}
            aria-label={t("view_list")}
            onClick={() => setViewMode("list")}
          >
            <ActionIcon icon_name="list" />
          </button>
        </div>
      </header>

      {global_notice ? (
        <div className="global-notice-banner" role="status">
          <span>🛡️ {global_notice}</span>
          <button
            type="button"
            className="global-notice-close"
            aria-label={t("close")}
            onClick={() => setGlobalNotice(null)}
          >
            ✕
          </button>
        </div>
      ) : null}

      {accounts.length === 0 ? (
        <section className="empty-state">
          <p>{t("empty_accounts")}</p>
          <button
            className="action-button primary"
            aria-label={t("add_account")}
            title={t("add_account")}
            onClick={() => void onStartOAuth()}
          >
            <ActionIcon icon_name="plus" />
            <span>{t("add_account")}</span>
          </button>
        </section>
      ) : visible.length === 0 ? (
        <section className="empty-state">
          <p>{t("no_match")}</p>
        </section>
      ) : (
        <section className={view_mode === "list" ? "card-list" : "card-grid"}>
          {visible.map((account) =>
            view_mode === "list" ? (
              <AccountListRow
                key={account.id}
                account={account}
                is_current={account.id === current_account_id}
                is_switching={account.id === busy_switch_id}
                is_refreshing={refreshing_id === "all" || refreshing_id === account.id}
                controls_locked={controls_locked}
                switch_phase={switch_phase}
                quota_window={quota_window}
                now_ms={now_ms}
                locale={locale}
                on_refresh_one={(account_id) => void onRefreshOne(account_id)}
                on_edit_meta={(target) => setMetaModalAccount(target)}
                on_delete={(target) => setDeleteTarget(target)}
                on_switch={requestSwitch}
                on_open_models={(account_id) => setModelsModalAccountId(account_id)}
              />
            ) : (
              <AccountGridCard
                key={account.id}
                account={account}
                is_current={account.id === current_account_id}
                is_switching={account.id === busy_switch_id}
                is_refreshing={refreshing_id === "all" || refreshing_id === account.id}
                controls_locked={controls_locked}
                switch_phase={switch_phase}
                relaunch_account_id={relaunch_account_id}
                quota_window={quota_window}
                now_ms={now_ms}
                locale={locale}
                on_refresh_one={(account_id) => void onRefreshOne(account_id)}
                on_edit_meta={(target) => setMetaModalAccount(target)}
                on_delete={(target) => setDeleteTarget(target)}
                on_switch={requestSwitch}
                on_relaunch={(account_id) => void onRelaunch(account_id)}
                on_open_models={(account_id) => setModelsModalAccountId(account_id)}
              />
            ),
          )}
        </section>
      )}

      {settings_open ? (
        <SettingsModal
          settings_tab={settings_tab}
          locale={locale}
          color_scheme={color_scheme}
          resolved_scheme={resolved_scheme}
          theme_preset={theme_preset}
          quota_window={quota_window}
          auto_check_quota={auto_check_quota}
          auto_check_interval_minutes={auto_check_interval_minutes}
          safe_mode={safe_mode}
          launch_at_login={launch_at_login}
          app_version={app_version}
          checking_update={checking_update}
          update_check_notice={update_check_notice}
          on_change_tab={setSettingsTab}
          on_change_locale={setLocale}
          on_change_color_scheme={setColorScheme}
          on_change_theme_preset={setThemePreset}
          on_change_quota_window={setQuotaWindow}
          on_toggle_auto_check={(enabled) => void onToggleAutoCheck(enabled)}
          on_change_check_interval={(minutes) => void onChangeCheckInterval(minutes)}
          on_toggle_safe_mode={(enabled) => void onToggleSafeMode(enabled)}
          on_toggle_launch_at_login={(enabled) => void onToggleLaunchAtLogin(enabled)}
          on_manual_check_updates={() => void onManualCheckUpdates()}
          on_open_permissions={() => void openExternalUrl("https://myaccount.google.com/permissions")}
          on_close={() => setSettingsOpen(false)}
        />
      ) : null}

      {add_open ? (
        <div className="dialog-backdrop">
          <div className="dialog">
            <h2>{t("add_account")}</h2>
            <p className="muted">{t("add_account_help")}</p>
            {oauth_url ? <div className="link-box">{oauth_url}</div> : null}
            {oauth_message ? <p className={oauth_failed ? "error-text" : "muted"}>{oauth_message}</p> : null}
            <div className="dialog-actions">
              <button
                className="action-button"
                onClick={() => {
                  oauth_active_ref.current = false;
                  setCopyLinkPhase("idle");
                  setAddOpen(false);
                }}
              >
                {t("close")}
              </button>
              <button
                className={copy_link_phase === "copied" ? "action-button copied" : "action-button"}
                disabled={!oauth_url}
                aria-live="polite"
                onClick={() => void onCopyOauthLink()}
              >
                {t(copyLinkMessageKey(copy_link_phase))}
              </button>
              <button
                className="action-button primary"
                disabled={!oauth_url}
                onClick={() => {
                  oauth_active_ref.current = true;
                  void onFinishOAuth();
                }}
              >
                {t("signed_in")}
              </button>
            </div>
          </div>
        </div>
      ) : null}

      {delete_target ? (
        <ConfirmDialog
          title={t("delete_title", { email: delete_target.email })}
          body={t("delete_help")}
          confirm_label={t("delete")}
          cancel_label={t("cancel")}
          confirm_tone="danger"
          on_confirm={() => void onConfirmDelete()}
          on_cancel={() => setDeleteTarget(null)}
        />
      ) : null}

      {switch_confirm ? (
        <ConfirmDialog
          title={
            switch_confirm.reason === "protected"
              ? t("confirm_protected_switch_title")
              : t("confirm_rapid_switch_title")
          }
          body={
            switch_confirm.reason === "protected"
              ? t("confirm_protected_switch_body", { email: switch_confirm.protected_email })
              : t("confirm_rapid_switch_body")
          }
          confirm_label={t("switch_anyway")}
          cancel_label={t("cancel")}
          confirm_tone="primary"
          on_confirm={() => {
            const target_id = switch_confirm.account.id;
            setSwitchConfirm(null);
            void performSwitch(target_id);
          }}
          on_cancel={() => setSwitchConfirm(null)}
        />
      ) : null}

      {meta_modal_account ? (
        <AccountMetaModal
          account={meta_modal_account}
          locale={locale}
          saving={saving_meta}
          on_save={onSaveMeta}
          on_close={() => setMetaModalAccount(null)}
        />
      ) : null}

      {models_modal_account ? (
        <ModelsModal
          account={models_modal_account}
          quota_window={quota_window}
          now_ms={now_ms}
          locale={locale}
          on_close={() => setModelsModalAccountId(null)}
        />
      ) : null}

      {update_info && update_info.has_update ? (
        <UpdateModal update_info={update_info} locale={locale} onClose={() => setUpdateInfo(null)} />
      ) : null}
    </main>
  );
}
