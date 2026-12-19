import type { RecordT } from "./api";
import { LOCALE, lazy } from "./i18n";

export const TASK_STATUSES = ["backlog", "todo", "in_progress", "blocked", "review", "done", "archived"] as const;
export const BOARD_STATUSES = ["backlog", "todo", "in_progress", "blocked", "review", "done"] as const;
export const TASK_PRIORITIES = ["critical", "high", "medium", "low", "someday"] as const;
export const PROJECT_STATUSES = ["idea", "active", "paused", "blocked", "done", "abandoned", "archived"] as const;
export const PROJECT_PRIORITIES = ["P1", "P2", "P3", "P4"] as const;
export const STAGES = ["concept", "prototype", "vertical-slice", "alpha", "beta", "release-candidate", "released"] as const;
export const EFFORTS = ["S", "M", "L", "XL", "unknown"] as const;
export const COMPLEXITIES = ["low", "medium", "high", "very-high", "unknown"] as const;
export const SUB_STATUSES = ["active", "paused", "cancelled", "archived"] as const;
export const BILLING = ["weekly", "monthly", "quarterly", "yearly", "custom"] as const;

export const statusLabel: Record<string, string> = lazy({
  backlog: "Backlog",
  todo: "To do",
  in_progress: "In progress",
  blocked: "Blocked",
  review: "Review",
  done: "Done",
  archived: "Archived",
  idea: "Idea",
  active: "Active",
  paused: "Paused",
  abandoned: "Abandoned",
  cancelled: "Cancelled",
  planned: "Planned",
  dropped: "Dropped",
});

export const statusColor: Record<string, string> = {
  backlog: "var(--faint)",
  todo: "var(--muted)",
  in_progress: "var(--accent)",
  blocked: "var(--p1)",
  review: "var(--violet)",
  done: "var(--ok)",
  archived: "var(--faint)",
  idea: "var(--violet)",
  active: "var(--ok)",
  paused: "var(--muted)",
  abandoned: "var(--faint)",
  cancelled: "var(--faint)",
};

export const priorityLabel: Record<string, string> = lazy({
  critical: "Critical",
  high: "High",
  medium: "Medium",
  low: "Low",
  someday: "Someday",
});

export const priorityColor: Record<string, string> = {
  critical: "var(--p1)",
  high: "var(--orange)",
  medium: "var(--p3)",
  low: "var(--muted)",
  someday: "var(--faint)",
  P1: "var(--p1)",
  P2: "var(--accent)",
  P3: "var(--p3)",
  P4: "var(--p4)",
};

export const projectPriorityLabel: Record<string, string> = lazy({
  P1: "Focus now",
  P2: "Next",
  P3: "Later",
  P4: "Parked",
});

export const effortLabel: Record<string, string> = lazy({
  S: "≤ 1 week",
  M: "1–4 weeks",
  L: "1–3 months",
  XL: "3+ months",
  unknown: "Unknown",
});

export const complexityLabel: Record<string, string> = lazy({
  low: "low",
  medium: "medium",
  high: "high",
  "very-high": "very-high",
  unknown: "unknown",
});

export const stageLabel: Record<string, string> = lazy({
  concept: "concept",
  prototype: "prototype",
  "vertical-slice": "vertical-slice",
  alpha: "alpha",
  beta: "beta",
  "release-candidate": "release-candidate",
  released: "released",
});

export const billingLabel: Record<string, string> = lazy({
  weekly: "weekly",
  monthly: "monthly",
  quarterly: "quarterly",
  yearly: "yearly",
  custom: "custom",
});

/** Names of the record types. */
export const typeLabel: Record<string, string> = lazy({
  project: "project",
  task: "task",
  group: "group",
  subscription: "subscription",
  income: "income",
  expense: "expense",
  milestone: "milestone",
  report: "report",
  doc: "doc",
  note: "note",
});

export const complexityColor: Record<string, string> = {
  low: "var(--ok)",
  medium: "var(--accent)",
  high: "var(--orange)",
  "very-high": "var(--p1)",
  unknown: "var(--faint)",
};

export const str = (r: RecordT | undefined, k: string): string => {
  const v = r?.fm[k];
  return typeof v === "string" ? v : v == null ? "" : String(v);
};
export const num = (r: RecordT | undefined, k: string, d = 0): number => {
  const v = r?.fm[k];
  const n = typeof v === "number" ? v : Number(v);
  return Number.isFinite(n) ? n : d;
};
export const list = (r: RecordT | undefined, k: string): string[] => {
  const v = r?.fm[k];
  return Array.isArray(v) ? v.map(String) : [];
};
export const title = (r: RecordT) => str(r, "title") || str(r, "name") || r.path.split("/").pop()!.replace(/\.md$/i, "");

export const isOpenTask = (t: RecordT) => !["done", "archived"].includes(str(t, "status"));

export function today(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function daysBetween(a: string, b: string): number {
  return Math.round((Date.parse(b) - Date.parse(a)) / 86_400_000);
}

export function isOverdue(t: RecordT): boolean {
  const due = str(t, "due");
  return !!due && isOpenTask(t) && due.slice(0, 10) < today();
}

/**
 * The exact day in numbers, DD.MM.YYYY (09.12.2026), whatever the language. Every date the
 * interface writes in words or as "in 3 days" carries it too (`withNum`), so the day, month and
 * year can always be read directly. Taken from the text of the date, not through `Date`, so the
 * time zone can never move it to the day before.
 */
export function numDate(date: string | Date): string {
  const p = (n: number) => String(n).padStart(2, "0");
  if (date instanceof Date) return `${p(date.getDate())}.${p(date.getMonth() + 1)}.${date.getFullYear()}`;
  const m = /^(\d{4})-(\d{2})-(\d{2})/.exec(date);
  return m ? `${m[3]}.${m[2]}.${m[1]}` : date;
}

/** A date in words with its numbers after it: "tomorrow · 20.12.2026". */
export const withNum = (words: string, date: string | Date) => `${words} · ${numDate(date)}`;

/** The words of `relDay` without the numbers, for places that put the numbers on a line of their own. */
export function relWords(date: string): string {
  if (!date) return "";
  const d = daysBetween(today(), date.slice(0, 10));
  // "yesterday", "in 5 days", "3 days ago" in the language of the interface.
  if (d < 14) return new Intl.RelativeTimeFormat(LOCALE, { numeric: "auto" }).format(d, "day");
  return new Date(date).toLocaleDateString(LOCALE, { month: "short", day: "numeric" });
}

export function relDay(date: string): string {
  return date ? withNum(relWords(date), date) : "";
}

export function shortDate(date: string): string {
  if (!date) return "";
  return withNum(new Date(date).toLocaleDateString(LOCALE, { month: "short", day: "numeric", year: date.slice(0, 4) === today().slice(0, 4) ? undefined : "numeric" }), date);
}

export function money(amount: number, currency: string): string {
  try {
    return new Intl.NumberFormat(LOCALE, { style: "currency", currency, currencyDisplay: currency === "USD" ? "narrowSymbol" : "symbol", maximumFractionDigits: amount % 1 === 0 ? 0 : 2 }).format(amount);
  } catch {
    return `${amount.toFixed(2)} ${currency}`;
  }
}

export function projectRepos(p: RecordT): string[] {
  return (p.computed.repositories as string[] | undefined) ?? [];
}

export function normRepo(p: string): string {
  return p.trim().replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

/**
 * What a linked repository is called on screen: the name the owner gave it, otherwise the
 * project's name, or the folder's name when the project has several repositories. Worked out by
 * the core (`repository_labels`), so the app and agents always see the same name.
 */
export function repoLabel(p: RecordT, path: string): string {
  const labels = (p.computed.repository_labels as Record<string, string> | undefined) ?? {};
  const key = Object.keys(labels).find((k) => normRepo(k) === normRepo(path));
  return (key && labels[key]) || title(p);
}

/** The name the owner gave to a repository, or "" when it is shown by a fallback name. */
export function repoCustomName(p: RecordT, path: string): string {
  const names = (p.fm.repository_names as Record<string, unknown> | undefined) ?? {};
  const key = Object.keys(names).find((k) => normRepo(k) === normRepo(path));
  return key && typeof names[key] === "string" ? (names[key] as string).trim() : "";
}

/** `repository_names` of a project without the entry for `path`; null when nothing is left. */
export function repoNamesWithout(p: RecordT, path: string): Record<string, unknown> | null {
  const names = (p.fm.repository_names as Record<string, unknown> | undefined) ?? {};
  const rest = Object.fromEntries(Object.entries(names).filter(([k]) => normRepo(k) !== normRepo(path)));
  return Object.keys(rest).length ? rest : null;
}

/**
 * Preset colours of a task card (`color` in the task file). Each is a colour of the current
 * theme, so a card stays readable in every theme. The names are fixed by the schema.
 */
export const TASK_COLORS = ["red", "orange", "yellow", "green", "blue", "violet", "gray"] as const;
export const taskColor: Record<string, string> = {
  red: "var(--p1)",
  orange: "var(--orange)",
  yellow: "var(--accent)",
  green: "var(--ok)",
  blue: "var(--p3)",
  violet: "var(--violet)",
  gray: "var(--p4)",
};
export const taskColorLabel: Record<string, string> = lazy({ red: "Red", orange: "Orange", yellow: "Yellow", green: "Green", blue: "Blue", violet: "Violet", gray: "Gray" });

/**
 * Preset icons of a task (`icon` in the task file): what kind of work it is. The names are fixed
 * by the schema; the drawings are in `components/TaskIcon.tsx`.
 */
export const TASK_ICONS = [
  "bug", "fix", "feature", "idea", "code", "test", "docs", "design", "art", "audio", "video", "data", "build", "release", "research",
  "review", "security", "speed", "money", "chat", "question", "star", "flag", "web",
] as const;
export const taskIconLabel: Record<string, string> = lazy({
  bug: "Bug", fix: "Fix", feature: "Feature", idea: "Idea", code: "Code", test: "Test", docs: "Docs", design: "Design", art: "Art", audio: "Audio",
  video: "Video", data: "Data", build: "Build", release: "Release", research: "Research", review: "Review", security: "Security", speed: "Speed",
  money: "Money", chat: "Discussion", question: "Question", star: "Important", flag: "Milestone", web: "Web",
});

/** Background and border of a painted task card: the colour mixed into the card's own surface. */
export function taskCardStyle(t: RecordT | undefined): { background: string; borderColor: string } | undefined {
  const c = taskColor[str(t, "color")];
  if (!c) return undefined;
  return { background: `color-mix(in oklab, ${c} 17%, var(--surface))`, borderColor: `color-mix(in oklab, ${c} 42%, var(--line))` };
}

export function sortProjects(ps: RecordT[]): RecordT[] {
  return [...ps].sort((a, b) => {
    const pa = str(a, "priority") || "P9";
    const pb = str(b, "priority") || "P9";
    if (pa !== pb) return pa.localeCompare(pb);
    return ((b.computed.finish_score as number) ?? 0) - ((a.computed.finish_score as number) ?? 0);
  });
}

export function taskRank(t: RecordT): number {
  const i = TASK_PRIORITIES.indexOf(str(t, "priority") as (typeof TASK_PRIORITIES)[number]);
  return i < 0 ? 9 : i;
}

/** How often a recurring task comes back (`repeat`); its next copy is made when it is closed. */
export const TASK_REPEATS = ["daily", "weekly", "monthly", "yearly"] as const;
export const repeatLabel: Record<string, string> = lazy({ daily: "Every day", weekly: "Every week", monthly: "Every month", yearly: "Every year" });

/** Fields of an agent's claim on a task (`claim_task`); the owner's Release clears them all. */
export const CLAIM_FIELDS = ["claimed_by", "claim_label", "claimed_at", "claim_until", "claim"] as const;

/** Local time as the core writes it: `YYYY-MM-DDTHH:MM:SS`. */
const localIso = (d: Date) => {
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
};

/**
 * The agent working on a task and until when, while its claim runs. A claim whose end has passed
 * is free (the agent stopped or crashed) and is not shown.
 */
export function claimOf(t: RecordT): { by: string; until: string } | null {
  const key = str(t, "claim");
  const until = str(t, "claim_until");
  if (!key || !until || until <= localIso(new Date())) return null;
  const at = new Date(until);
  const sameDay = until.slice(0, 10) === localIso(new Date()).slice(0, 10);
  const clock = Number.isNaN(at.getTime()) ? until.slice(11, 16) : at.toLocaleTimeString(LOCALE, { hour: "2-digit", minute: "2-digit" });
  const time = sameDay ? clock : `${numDate(until)} ${clock}`;
  return { by: str(t, "claimed_by") || "Agent", until: time };
}
