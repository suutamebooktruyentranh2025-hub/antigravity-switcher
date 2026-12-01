export type QuotaWindow = "5h" | "weekly";
export type TierFilter = "ALL" | "PRO" | "ULTRA" | "FREE";
export type QuotaTone = "success" | "warning" | "error";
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

export function countTiers(accounts: AccountRecord[], search_query: string): TierCounts {
  const matched_accounts = accounts.filter((account) => matchesEmail(account.email, search_query));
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
    if (!matchesEmail(account.email, search_query)) {
      return false;
    }
    if (tier_filter === "ALL") {
      return true;
    }
    return account.tier === tier_filter;
  });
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

export function formatResetCountdown(reset_at: string, now_ms: number): string {
  const reset_ms = Date.parse(reset_at);
  if (Number.isNaN(reset_ms)) {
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
