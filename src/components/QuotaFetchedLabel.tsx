import { formatQuotaClock } from "../quotaFetched";
import { translate, type Locale } from "../locale";

function formatRelativeTime(timestamp: number, now: number, locale: Locale): string {
  const diff_sec = Math.max(0, Math.floor((now - timestamp) / 1000));
  if (diff_sec < 10) {
    return translate(locale, "just_now");
  }
  if (diff_sec < 60) {
    return `${diff_sec}s`;
  }
  const diff_min = Math.floor(diff_sec / 60);
  if (diff_min < 60) {
    return `${diff_min}m`;
  }
  const diff_hr = Math.floor(diff_min / 60);
  return `${diff_hr}h`;
}

export function QuotaFetchedLabel({
  iso,
  now_ms,
  locale,
}: {
  iso: string | null;
  now_ms: number;
  locale: Locale;
}) {
  const clock_text = formatQuotaClock(iso, now_ms);
  if (!clock_text || !iso) {
    return <span className="quota-fetched-label">{translate(locale, "quota_not_fetched")}</span>;
  }
  const relative_text = formatRelativeTime(Date.parse(iso), now_ms, locale);
  return (
    <span className="quota-fetched-label" title={iso}>
      {translate(locale, "quota_fetched_at")}: <strong className="mono">{clock_text}</strong> ({relative_text})
    </span>
  );
}
