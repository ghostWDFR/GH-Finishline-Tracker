import type { RecordT } from "./api";
import { str, TASK_PRIORITIES, title, today } from "./meta";

/** A name without spaces, signs and case, so `@mygame` and `@my-game` both find "My Game". */
const slug = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");

/**
 * One line of the quick entry window, read into a task: "fix the export !high @my-game tomorrow #ui".
 *
 * - `!word` sets the priority: any start of critical, high, medium, low, someday (`!h`, `!crit`).
 * - `@word` sets the project: its id, or the start of its name written without spaces (`@my-ga`).
 * - `#word` adds a tag.
 * - A due date: `today`, `tomorrow`, a weekday (`fri`, `friday`: the next one), `2026-12-24`, or
 *   `24.12` (this year, or the next when the day has passed). Russian words work too.
 * - Everything else is the title.
 */
export interface QuickTask {
  title: string;
  priority?: string;
  project?: RecordT;
  /** `@word` that names no project: shown, so a typo is not saved as a global task unnoticed. */
  unknownProject?: string;
  tags: string[];
  due?: string;
}

const WEEKDAYS: Record<string, number> = {
  sun: 0, sunday: 0, mon: 1, monday: 1, tue: 2, tuesday: 2, wed: 3, wednesday: 3, thu: 4, thursday: 4, fri: 5, friday: 5, sat: 6, saturday: 6,
  вс: 0, воскресенье: 0, пн: 1, понедельник: 1, вт: 2, вторник: 2, ср: 3, среда: 3, чт: 4, четверг: 4, пт: 5, пятница: 5, сб: 6, суббота: 6,
};

const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

/** A word that is a due date, as YYYY-MM-DD; undefined for any other word. */
export function dueOf(word: string, now = new Date()): string | undefined {
  const w = word.toLowerCase();
  const day = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  if (w === "today" || w === "сегодня") return iso(day);
  if (w === "tomorrow" || w === "завтра") return iso(new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1));
  if (w in WEEKDAYS) {
    const ahead = (WEEKDAYS[w] - day.getDay() + 7) % 7 || 7;
    return iso(new Date(day.getFullYear(), day.getMonth(), day.getDate() + ahead));
  }
  if (/^\d{4}-\d{2}-\d{2}$/.test(w) && !Number.isNaN(new Date(w).getTime())) return w;
  const m = /^(\d{1,2})\.(\d{1,2})$/.exec(w);
  if (m) {
    const [d, mo] = [Number(m[1]), Number(m[2])];
    if (mo < 1 || mo > 12 || d < 1 || d > 31) return undefined;
    let date = new Date(day.getFullYear(), mo - 1, d);
    if (date.getMonth() !== mo - 1) return undefined;
    if (iso(date) < today()) date = new Date(day.getFullYear() + 1, mo - 1, d);
    return iso(date);
  }
  return undefined;
}

/**
 * Projects a `@word` can mean, the best first: the exact id, the exact name, then the ones whose
 * id or name starts with it, then the ones whose name contains it. An empty word lists them all.
 */
export function projectMatches(word: string, projects: RecordT[]): RecordT[] {
  const w = word.toLowerCase();
  const s = slug(word);
  const score = (p: RecordT) => {
    const name = slug(title(p));
    if (!w) return 4;
    if (p.id.toLowerCase() === w) return 0;
    if (name === s) return 1;
    if (name.startsWith(s) || p.id.toLowerCase().startsWith(w)) return 2;
    if (s && name.includes(s)) return 3;
    return -1;
  };
  return projects
    .map((p, i) => ({ p, i, k: score(p) }))
    .filter((x) => x.k >= 0)
    .sort((a, b) => a.k - b.k || a.i - b.i)
    .map((x) => x.p);
}

export function parseQuick(line: string, projects: RecordT[], now = new Date()): QuickTask {
  const out: QuickTask = { title: "", tags: [] };
  const words: string[] = [];
  for (const word of line.trim().split(/\s+/).filter(Boolean)) {
    const rest = word.slice(1).toLowerCase();
    if (word.startsWith("!") && rest) {
      const p = TASK_PRIORITIES.find((x) => x.startsWith(rest));
      if (p) {
        out.priority = p;
        continue;
      }
    }
    if (word.startsWith("@") && rest) {
      const found = projectMatches(rest, projects)[0];
      if (found) {
        out.project = found;
        out.unknownProject = undefined;
      } else out.unknownProject = word.slice(1);
      continue;
    }
    if (word.startsWith("#") && rest) {
      if (!out.tags.includes(word.slice(1))) out.tags.push(word.slice(1));
      continue;
    }
    const due = dueOf(word, now);
    if (due) {
      out.due = due;
      continue;
    }
    words.push(word);
  }
  out.title = words.join(" ");
  return out;
}

/** Active projects first: they are the ones a quick task is most likely for. */
export const quickProjects = (projects: RecordT[]) =>
  [...projects].sort((a, b) => Number(["active", ""].includes(str(b, "status"))) - Number(["active", ""].includes(str(a, "status"))));
