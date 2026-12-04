export type ActionIconName =
  | "plus"
  | "refresh"
  | "repeat"
  | "switch"
  | "trash"
  | "copy"
  | "check"
  | "grid"
  | "list"
  | "tag"
  | "shield";

export function ActionIcon({ icon_name }: { icon_name: ActionIconName }) {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true">
      {icon_name === "plus" ? <path d="M12 5v14M5 12h14" /> : null}
      {icon_name === "refresh" ? (
        <>
          <path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" />
          <path d="M21 3v5h-5" />
          <path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" />
          <path d="M8 16H3v5" />
        </>
      ) : null}
      {icon_name === "repeat" ? (
        <>
          <path d="m17 2 4 4-4 4" />
          <path d="M3 11v-1a4 4 0 0 1 4-4h14" />
          <path d="m7 22-4-4 4-4" />
          <path d="M21 13v1a4 4 0 0 1-4 4H3" />
        </>
      ) : null}
      {icon_name === "switch" ? (
        <>
          <path d="M8 3 4 7l4 4" />
          <path d="M4 7h16" />
          <path d="M16 21l4-4-4-4" />
          <path d="M20 17H4" />
        </>
      ) : null}
      {icon_name === "trash" ? (
        <>
          <path d="M3 6h18" />
          <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" />
          <path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />
          <path d="M10 11v6M14 11v6" />
        </>
      ) : null}
      {icon_name === "copy" ? (
        <>
          <rect width="13" height="13" x="8" y="8" rx="2" ry="2" />
          <path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" />
        </>
      ) : null}
      {icon_name === "check" ? <path d="M20 6 9 17l-5-5" /> : null}
      {icon_name === "grid" ? (
        <>
          <rect width="7" height="7" x="3" y="3" rx="1.5" />
          <rect width="7" height="7" x="14" y="3" rx="1.5" />
          <rect width="7" height="7" x="14" y="14" rx="1.5" />
          <rect width="7" height="7" x="3" y="14" rx="1.5" />
        </>
      ) : null}
      {icon_name === "list" ? (
        <>
          <line x1="8" x2="21" y1="6" y2="6" />
          <line x1="8" x2="21" y1="12" y2="12" />
          <line x1="8" x2="21" y1="18" y2="18" />
          <line x1="3" x2="3.01" y1="6" y2="6" strokeWidth="2.5" />
          <line x1="3" x2="3.01" y1="12" y2="12" strokeWidth="2.5" />
          <line x1="3" x2="3.01" y1="18" y2="18" strokeWidth="2.5" />
        </>
      ) : null}
      {icon_name === "tag" ? (
        <>
          <path d="M12 2H2v10l9.29 9.29c.94.94 2.48.94 3.42 0l6.58-6.58c.94-.94.94-2.48 0-3.42L12 2Z" />
          <path d="M7 7h.01" />
        </>
      ) : null}
      {icon_name === "shield" ? (
        <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10Z" />
      ) : null}
    </svg>
  );
}
