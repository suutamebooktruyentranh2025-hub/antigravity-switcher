export type QuotaWindow = "5h" | "weekly";
export type TierFilter = "ALL" | "PRO" | "ULTRA" | "FREE";
export type SortMode = "default" | "quota_desc" | "reset_asc";
export type QuotaTone = "success" | "warning" | "error";

export const SWITCH_COOLDOWN_MS = 15 * 60 * 1000;
export interface QuotaRow {
  model_name: string;
  window: string;
  percent_remaining: number;
  reset_at: string;
  pool_group?: string | null;
  is_primary?: boolean;
  disabled?: boolean;
}

export interface QuotaPoolGroup {
  pool_name: string;
  percent_remaining: number;
  reset_at: string;
  rows: QuotaRow[];
}

export interface AccountRecord {
  id: string;
  email: string;
  tier: string | null;
  quota: QuotaRow[];
  quota_refreshed_at: string | null;
  created_at: string;
  last_used_at: string | null;
  needs_relogin: boolean;
  last_error: string | null;
  tier_downgraded?: boolean;
  label?: string | null;
  protected?: boolean;
}

export interface TierCounts {
  all_count: number;
  pro_count: number;
  ultra_count: number;
  free_count: number;
}

export function matchesEmail(email: string, search_query: string): boolean {
  const needle = search_query.trim().toLowerCase();
  if (!needle) {
    return true;
  }
  return email.toLowerCase().includes(needle);
}

export function matchesAccount(
  account: Pick<AccountRecord, "email" | "label">,
  search_query: string,
): boolean {
  const needle = search_query.trim().toLowerCase();
  if (!needle) {
    return true;
  }
  if (account.email.toLowerCase().includes(needle)) {
    return true;
  }
  return Boolean(account.label && account.label.toLowerCase().includes(needle));
}

export function countTiers(accounts: AccountRecord[], search_query: string): TierCounts {
  const matched_accounts = accounts.filter((account) => matchesAccount(account, search_query));
  return {
    all_count: matched_accounts.length,
    pro_count: matched_accounts.filter((account) => account.tier === "PRO").length,
    ultra_count: matched_accounts.filter((account) => account.tier === "ULTRA").length,
    free_count: matched_accounts.filter((account) => account.tier === "FREE").length,
  };
}

export function visibleAccounts(
  accounts: AccountRecord[],
  search_query: string,
  tier_filter: TierFilter,
): AccountRecord[] {
  return accounts.filter((account) => {
    if (!matchesAccount(account, search_query)) {
      return false;
    }
    if (tier_filter === "ALL") {
      return true;
    }
    return account.tier === tier_filter;
  });
}

function accountQuotaScore(account: AccountRecord, quota_window: QuotaWindow): number {
  const rows = rowsForWindow(account, quota_window);
  if (rows.length === 0) {
    return -1;
  }
  const sum = rows.reduce((total, row) => total + row.percent_remaining, 0);
  return sum / rows.length;
}

function earliestResetMs(account: AccountRecord, quota_window: QuotaWindow, now_ms: number): number {
  const rows = rowsForWindow(account, quota_window);
  let earliest = Number.POSITIVE_INFINITY;
  for (const row of rows) {
    if (!row.reset_at) {
      continue;
    }
    const ms = Date.parse(row.reset_at);
    if (!Number.isNaN(ms) && ms >= now_ms - 60_000 && ms < earliest) {
      earliest = ms;
    }
  }
  return earliest;
}

export function sortAccounts(
  accounts: AccountRecord[],
  sort_mode: SortMode,
  quota_window: QuotaWindow,
  now_ms: number,
): AccountRecord[] {
  if (sort_mode === "default") {
    return accounts;
  }
  const indexed = accounts.map((account, index) => ({ account, index }));
  indexed.sort((a, b) => {
    if (sort_mode === "quota_desc") {
      const diff =
        accountQuotaScore(b.account, quota_window) - accountQuotaScore(a.account, quota_window);
      if (diff !== 0) {
        return diff;
      }
      return a.index - b.index;
    }
    const resetDiff =
      earliestResetMs(a.account, quota_window, now_ms) -
      earliestResetMs(b.account, quota_window, now_ms);
    if (resetDiff !== 0) {
      return resetDiff;
    }
    return a.index - b.index;
  });
  return indexed.map((entry) => entry.account);
}

export function isRapidSwitch(
  last_switch_ms: number | null,
  now_ms: number,
  safe_mode: boolean,
): boolean {
  if (!safe_mode || last_switch_ms === null) {
    return false;
  }
  return now_ms >= last_switch_ms && now_ms - last_switch_ms < SWITCH_COOLDOWN_MS;
}

export function quotaTone(percent_remaining: number): QuotaTone {
  if (percent_remaining >= 50) {
    return "success";
  }
  if (percent_remaining >= 20) {
    return "warning";
  }
  return "error";
}

export function rowsForWindow(account: AccountRecord, quota_window: QuotaWindow): QuotaRow[] {
  return account.quota.filter((row) => !row.disabled && row.window === quota_window);
}

export function lockedModelsForAccount(account: AccountRecord): QuotaRow[] {
  return account.quota.filter((row) => Boolean(row.disabled));
}

export function primaryRowsForWindow(
  account: AccountRecord,
  quota_window: QuotaWindow,
  max_count = 4,
): QuotaRow[] {
  const rows = rowsForWindow(account, quota_window);
  const flagged = rows.filter((row) => row.is_primary);
  if (flagged.length > 0) {
    return flagged.slice(0, max_count);
  }
  return rows.slice(0, max_count);
}

export function groupQuotaByPool(rows: QuotaRow[], fallback_pool_name: string): QuotaPoolGroup[] {
  const groups: QuotaPoolGroup[] = [];
  const index_by_name = new Map<string, number>();

  for (const row of rows) {
    const pool_name = row.pool_group?.trim() || fallback_pool_name;
    const existing_idx = index_by_name.get(pool_name);
    if (existing_idx !== undefined) {
      groups[existing_idx].rows.push(row);
    } else {
      index_by_name.set(pool_name, groups.length);
      groups.push({
        pool_name,
        percent_remaining: row.percent_remaining,
        reset_at: row.reset_at,
        rows: [row],
      });
    }
  }

  return groups;
}

export function isAccountCritical(account: AccountRecord): boolean {
  const rows_5h = account.quota.filter((q) => !q.disabled && q.window === "5h");
  if (rows_5h.length === 0) {
    return false;
  }
  return rows_5h.every((q) => q.percent_remaining <= 5);
}

export function isReadyResetAt(reset_at: string): boolean {
  const trimmed = reset_at.trim();
  if (!trimmed) {
    return true;
  }
  const reset_ms = Date.parse(trimmed);
  return !Number.isNaN(reset_ms) && reset_ms <= 0;
}

export function formatResetCountdown(reset_at: string, now_ms: number): string {
  const reset_ms = Date.parse(reset_at);
  if (Number.isNaN(reset_ms) || reset_ms <= 0) {
    return "";
  }
  const total_minutes = Math.floor(Math.max(0, reset_ms - now_ms) / 60000);
  const day_count = Math.floor(total_minutes / (60 * 24));
  const hour_count = Math.floor((total_minutes % (60 * 24)) / 60);
  const minute_count = total_minutes % 60;
  if (day_count > 0) {
    return `${day_count}d ${hour_count}h`;
  }
  if (hour_count > 0) {
    return `${hour_count}h ${minute_count}m`;
  }
  return `${minute_count}m`;
}

export function formatResetLabel(
  reset_at: string,
  now_ms: number,
  ready_label: string,
  fallback = "N/A",
): { text: string; is_countdown: boolean } {
  const countdown = formatResetCountdown(reset_at, now_ms);
  if (countdown) {
    return { text: countdown, is_countdown: true };
  }
  return {
    text: isReadyResetAt(reset_at) ? ready_label : fallback,
    is_countdown: false,
  };
}

export function minPercentForWindow(account: AccountRecord, window: QuotaWindow = "5h"): number | null {
  const rows = rowsForWindow(account, window);
  if (rows.length === 0) {
    return null;
  }
  return Math.min(...rows.map((row) => row.percent_remaining));
}

function tierRank(tier: string | null): number {
  const upper = (tier ?? "").trim().toUpperCase();
  if (upper === "ULTRA") return 3;
  if (upper === "PRO") return 2;
  if (upper === "FREE") return 1;
  return 0;
}

export function bestReserveAccount(
  accounts: AccountRecord[],
  current_id: string | null,
  window: QuotaWindow = "5h",
): AccountRecord | null {
  const candidates = accounts
    .filter((account) => account.id !== current_id && !account.needs_relogin)
    .map((account) => {
      const rows = rowsForWindow(account, window);
      if (rows.length === 0) {
        return null;
      }
      const min_pct = Math.min(...rows.map((row) => row.percent_remaining));
      if (min_pct <= 5) {
        return null;
      }
      const avg_pct = rows.reduce((sum, row) => sum + row.percent_remaining, 0) / rows.length;
      return { account, min_pct, avg_pct, tier_rank: tierRank(account.tier) };
    })
    .filter((entry): entry is NonNullable<typeof entry> => entry !== null);

  if (candidates.length === 0) {
    return null;
  }

  candidates.sort((a, b) => {
    if (b.min_pct !== a.min_pct) return b.min_pct - a.min_pct;
    if (b.avg_pct !== a.avg_pct) return b.avg_pct - a.avg_pct;
    return b.tier_rank - a.tier_rank;
  });

  return candidates[0].account;
}
