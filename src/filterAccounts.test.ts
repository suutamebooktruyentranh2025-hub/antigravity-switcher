import { describe, expect, it } from "vitest";
import {
  bestReserveAccount,
  countTiers,
  formatResetCountdown,
  formatResetLabel,
  groupQuotaByPool,
  isAccountCritical,
  isRapidSwitch,
  isReadyResetAt,
  lockedModelsForAccount,
  primaryRowsForWindow,
  quotaTone,
  rowsForWindow,
  sortAccounts,
  SWITCH_COOLDOWN_MS,
  visibleAccounts,
  type AccountRecord,
} from "./filterAccounts";

const accounts: AccountRecord[] = [
  {
    id: "1",
    email: "Ada@Example.com",
    tier: "PRO",
    quota: [
      { model_name: "Flash", window: "5h", percent_remaining: 100, reset_at: "2026-10-09T16:00:00Z" },
      { model_name: "Pro", window: "weekly", percent_remaining: 40, reset_at: "2026-10-16T16:00:00Z" },
    ],
    quota_refreshed_at: null,
    created_at: "2026-10-09T00:00:00Z",
    last_used_at: null,
    needs_relogin: false,
    last_error: null,
  },
  {
    id: "2",
    email: "free@example.com",
    tier: "FREE",
    quota: [],
    quota_refreshed_at: null,
    created_at: "2026-10-09T00:00:00Z",
    last_used_at: null,
    needs_relogin: false,
    last_error: null,
  },
  {
    id: "3",
    email: "ultra@example.com",
    tier: "ULTRA",
    quota: [],
    quota_refreshed_at: null,
    created_at: "2026-10-09T00:00:00Z",
    last_used_at: null,
    needs_relogin: false,
    last_error: null,
  },
  {
    id: "4",
    email: "unknown@example.com",
    tier: null,
    quota: [],
    quota_refreshed_at: null,
    created_at: "2026-10-09T00:00:00Z",
    last_used_at: null,
    needs_relogin: false,
    last_error: null,
  },
];

describe("account filters", () => {
  it("counts tiers after search and before the tier chip", () => {
    const counts = countTiers(accounts, "example.com");
    expect(counts).toEqual({ all_count: 4, pro_count: 1, ultra_count: 1, free_count: 1 });
    expect(countTiers(accounts, "ada").all_count).toBe(1);
  });

  it("keeps unknown tiers only in all", () => {
    expect(visibleAccounts(accounts, "", "FREE").map((account) => account.id)).toEqual(["2"]);
    expect(visibleAccounts(accounts, "", "ALL").map((account) => account.id)).toEqual(["1", "2", "3", "4"]);
  });

  it("changes quota rows with the window and leaves the card list alone", () => {
    const visible = visibleAccounts(accounts, "", "ALL");
    expect(rowsForWindow(visible[0], "5h").map((row) => row.model_name)).toEqual(["Flash"]);
    expect(rowsForWindow(visible[0], "weekly").map((row) => row.model_name)).toEqual(["Pro"]);
    expect(visible).toHaveLength(4);
  });

  it("colors remaining quota like the manager", () => {
    expect(quotaTone(50)).toBe("success");
    expect(quotaTone(20)).toBe("warning");
    expect(quotaTone(19)).toBe("error");
  });

  it("formats the reset countdown", () => {
    const now_ms = Date.parse("2026-10-09T12:00:00Z");
    expect(formatResetCountdown("2026-10-09T16:54:00Z", now_ms)).toBe("4h 54m");
    expect(formatResetCountdown("2026-10-10T16:00:00Z", now_ms)).toBe("1d 4h");
    expect(formatResetCountdown("1970-01-01T00:00:00Z", now_ms)).toBe("");
    expect(isReadyResetAt("")).toBe(true);
    expect(isReadyResetAt("1970-01-01T00:00:00Z")).toBe(true);
    expect(isReadyResetAt("invalid")).toBe(false);
    expect(isReadyResetAt("2026-10-09T16:54:00Z")).toBe(false);
    expect(formatResetLabel("1970-01-01T00:00:00Z", now_ms, "Sẵn sàng")).toEqual({
      text: "Sẵn sàng",
      is_countdown: false,
    });
    expect(formatResetLabel("2026-10-09T16:54:00Z", now_ms, "Sẵn sàng")).toEqual({
      text: "4h 54m",
      is_countdown: true,
    });
    expect(formatResetLabel("invalid", now_ms, "Sẵn sàng")).toEqual({
      text: "N/A",
      is_countdown: false,
    });
  });

  it("detects critical quota only when all 5h models have <= 5% remaining", () => {
    const safe_account: AccountRecord = {
      id: "safe",
      email: "safe@example.com",
      tier: "PRO",
      quota: [
        { model_name: "Flash", window: "5h", percent_remaining: 6, reset_at: "2026-10-09T16:00:00Z" },
        { model_name: "Pro", window: "weekly", percent_remaining: 2, reset_at: "2026-10-16T16:00:00Z" },
      ],
      quota_refreshed_at: null,
      created_at: "2026-10-09T08:00:00Z",
      last_used_at: null,
      needs_relogin: false,
      last_error: null,
    };
    expect(isAccountCritical(safe_account)).toBe(false);

    // 1 model 5h hết hạn mức nhưng 1 model 5h khác còn hạn mức -> KHÔNG cảnh báo
    const mixed_account: AccountRecord = {
      ...safe_account,
      quota: [
        { model_name: "Flash", window: "5h", percent_remaining: 0, reset_at: "2026-10-09T16:00:00Z" },
        { model_name: "Pro", window: "5h", percent_remaining: 50, reset_at: "2026-10-09T16:00:00Z" },
      ],
    };
    expect(isAccountCritical(mixed_account)).toBe(false);

    // TẤT CẢ các model 5h đều <= 5% -> Có cảnh báo
    const critical_account: AccountRecord = {
      ...safe_account,
      quota: [
        { model_name: "Flash", window: "5h", percent_remaining: 5, reset_at: "2026-10-09T16:00:00Z" },
        { model_name: "Pro", window: "5h", percent_remaining: 2, reset_at: "2026-10-09T16:00:00Z" },
      ],
    };
    expect(isAccountCritical(critical_account)).toBe(true);
  });

  it("selects primary rows cleanly and groups all models by pool", () => {
    const rich_account: AccountRecord = {
      id: "rich",
      email: "rich@example.com",
      tier: "PRO",
      quota: [
        { model_name: "Gemini 4 Hydrogen", window: "5h", percent_remaining: 75, reset_at: "2026-11-30T16:53:25Z", pool_group: "Gemini", is_primary: true },
        { model_name: "Gemini 3.8 Flash", window: "5h", percent_remaining: 75, reset_at: "2026-11-30T16:53:25Z", pool_group: "Gemini", is_primary: true },
        { model_name: "Claude Sonnet 4.6 (Thinking)", window: "5h", percent_remaining: 100, reset_at: "2026-11-30T17:30:26Z", pool_group: "Claude & GPT", is_primary: true },
        { model_name: "Claude Opus 4.6 (Thinking)", window: "5h", percent_remaining: 100, reset_at: "2026-11-30T17:30:26Z", pool_group: "Claude & GPT", is_primary: true },
        { model_name: "GPT-OSS 120B (Medium)", window: "5h", percent_remaining: 100, reset_at: "2026-11-30T17:30:26Z", pool_group: "Claude & GPT", is_primary: false },
        { model_name: "Claude Opus 5.5", window: "locked", percent_remaining: 0, reset_at: "", pool_group: "Paid Pro", is_primary: false, disabled: true },
      ],
      quota_refreshed_at: null,
      created_at: "2026-11-30T00:00:00Z",
      last_used_at: null,
      needs_relogin: false,
      last_error: null,
    };

    const primary = primaryRowsForWindow(rich_account, "5h", 4);
    expect(primary.map((r) => r.model_name)).toEqual([
      "Gemini 4 Hydrogen",
      "Gemini 3.8 Flash",
      "Claude Sonnet 4.6 (Thinking)",
      "Claude Opus 4.6 (Thinking)",
    ]);
    expect(lockedModelsForAccount(rich_account).map((r) => r.model_name)).toEqual(["Claude Opus 5.5"]);

    const grouped = groupQuotaByPool(rowsForWindow(rich_account, "5h"), "Other");
    expect(grouped).toHaveLength(2);
    expect(grouped[0].pool_name).toBe("Gemini");
    expect(grouped[0].rows.map((r) => r.model_name)).toEqual(["Gemini 4 Hydrogen", "Gemini 3.8 Flash"]);
    expect(grouped[1].pool_name).toBe("Claude & GPT");
    expect(grouped[1].rows).toHaveLength(3);
  });

  it("matches search queries against account labels as well as emails", () => {
    const labeled: AccountRecord[] = [
      { ...accounts[0], label: "Công việc" },
      { ...accounts[1], label: "Family Backup" },
    ];
    expect(countTiers(labeled, "công việc").all_count).toBe(1);
    expect(visibleAccounts(labeled, "family", "ALL").map((a) => a.id)).toEqual(["2"]);
  });

  it("sorts accounts by remaining quota descending or earliest reset time ascending", () => {
    const now_ms = Date.parse("2026-10-09T12:00:00Z");
    const sortable: AccountRecord[] = [
      {
        ...accounts[0],
        id: "low",
        quota: [{ model_name: "Flash", window: "5h", percent_remaining: 20, reset_at: "2026-10-09T13:00:00Z" }],
      },
      {
        ...accounts[1],
        id: "empty",
        quota: [],
      },
      {
        ...accounts[2],
        id: "high",
        quota: [{ model_name: "Flash", window: "5h", percent_remaining: 95, reset_at: "2026-10-09T17:00:00Z" }],
      },
    ];
    expect(sortAccounts(sortable, "quota_desc", "5h", now_ms).map((a) => a.id)).toEqual([
      "high",
      "low",
      "empty",
    ]);
    expect(sortAccounts(sortable, "reset_asc", "5h", now_ms).map((a) => a.id)).toEqual([
      "low",
      "high",
      "empty",
    ]);
  });

  it("detects rapid consecutive switches only when safe mode is enabled", () => {
    const base = 1_700_000_000_000;
    expect(isRapidSwitch(null, base, true)).toBe(false);
    expect(isRapidSwitch(base - 60_000, base, true)).toBe(true);
    expect(isRapidSwitch(base - 60_000, base, false)).toBe(false);
    expect(isRapidSwitch(base - SWITCH_COOLDOWN_MS - 1, base, true)).toBe(false);
  });

  it("picks the highest-quota eligible reserve account and excludes current, relogin, and depleted accounts", () => {
    const base_account: AccountRecord = {
      id: "cur",
      email: "cur@example.com",
      tier: "PRO",
      quota: [{ model_name: "Flash", window: "5h", percent_remaining: 0, reset_at: "" }],
      quota_refreshed_at: null,
      created_at: "2026-10-09T00:00:00Z",
      last_used_at: null,
      needs_relogin: false,
      last_error: null,
    };
    const relogin_high: AccountRecord = {
      ...base_account,
      id: "relogin",
      email: "relogin@example.com",
      needs_relogin: true,
      quota: [{ model_name: "Flash", window: "5h", percent_remaining: 100, reset_at: "" }],
    };
    const depleted: AccountRecord = {
      ...base_account,
      id: "depleted",
      email: "depleted@example.com",
      quota: [{ model_name: "Flash", window: "5h", percent_remaining: 5, reset_at: "" }],
    };
    const free_tie: AccountRecord = {
      ...base_account,
      id: "free-tie",
      email: "free@example.com",
      tier: "FREE",
      quota: [
        { model_name: "Flash", window: "5h", percent_remaining: 80, reset_at: "" },
        { model_name: "Pro", window: "5h", percent_remaining: 80, reset_at: "" },
      ],
    };
    const pro_tie: AccountRecord = {
      ...base_account,
      id: "pro-tie",
      email: "pro@example.com",
      tier: "PRO",
      quota: [
        { model_name: "Flash", window: "5h", percent_remaining: 80, reset_at: "" },
        { model_name: "Pro", window: "5h", percent_remaining: 80, reset_at: "" },
      ],
    };
    const lower_pro: AccountRecord = {
      ...base_account,
      id: "lower-pro",
      email: "lower@example.com",
      tier: "PRO",
      quota: [{ model_name: "Flash", window: "5h", percent_remaining: 40, reset_at: "" }],
    };

    expect(
      bestReserveAccount([base_account, relogin_high, depleted, lower_pro, free_tie, pro_tie], "cur", "5h")?.id,
    ).toBe("pro-tie");
    expect(bestReserveAccount([base_account, relogin_high, depleted], "cur", "5h")).toBeNull();
  });
});
