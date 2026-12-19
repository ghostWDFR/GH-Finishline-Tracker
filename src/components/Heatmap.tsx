import clsx from "clsx";
import { ChevronDown, ChevronLeft, ChevronRight } from "lucide-react";
import { useMemo, useState } from "react";

import { IconButton } from "./ui";
import { withNum } from "../lib/meta";
import { LOCALE, plural, tr, tx, type PluralKey } from "../lib/i18n";

/** What is counted, and the text of a day without it: `{ one: "commit", none: tr("No commits") }`. */
export type Noun = { one: PluralKey; none: string };

/** Activity counts keyed by local day, `YYYY-MM-DD`. */
export type DayCounts = Map<string, number>;

const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
const addDays = (d: Date, n: number) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
const dayLabel = (d: Date) => withNum(d.toLocaleDateString(LOCALE, { weekday: "short", month: "short", day: "numeric", year: "numeric" }), d);

/** Add `n` to a day in a counts map; ignores values that are not dates. */
export function bump(m: DayCounts, date: string | undefined | null, n = 1) {
  const day = (date ?? "").slice(0, 10);
  if (/^\d{4}-\d{2}-\d{2}$/.test(day)) m.set(day, (m.get(day) ?? 0) + n);
}

/** Four intensity steps relative to the busiest day on screen; 0 = nothing that day. */
function level(count: number, max: number): number {
  if (count <= 0 || max <= 0) return 0;
  return Math.max(1, Math.ceil((count / max) * 4));
}

const MIX = [0, 28, 50, 74, 100];

function Cell({ date, count, max, color, noun, dim }: { date: Date; count: number; max: number; color: string; noun: Noun; dim?: boolean }) {
  const l = level(count, max);
  return (
    <span
      data-tip={`${count === 0 ? noun.none : plural(count, noun.one)} · ${dayLabel(date)}`}
      className={clsx("block aspect-square w-full rounded-[3px]", dim && "opacity-35")}
      style={{ background: l === 0 ? "var(--raised)" : `color-mix(in oklab, ${color} ${MIX[l]}%, var(--raised))` }}
    />
  );
}

/**
 * Activity heatmap. Collapsed it shows the last 30 days in one row; click it to open a whole
 * year (weeks as columns, Monday on top) and step through other years.
 */
export function Heatmap({
  title,
  counts,
  noun,
  color = "var(--ok)",
  loading,
  className,
}: {
  title: string;
  counts: DayCounts;
  noun: Noun;
  /** A design-token color, e.g. "var(--ok)". */
  color?: string;
  loading?: boolean;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const now = new Date();
  const todayIso = iso(now);
  const thisYear = now.getFullYear();
  const [year, setYear] = useState(thisYear);

  const last30 = useMemo(() => {
    const end = new Date();
    const days = Array.from({ length: 30 }, (_, i) => addDays(end, i - 29));
    const values = days.map((d) => counts.get(iso(d)) ?? 0);
    return { days, values, total: values.reduce((a, b) => a + b, 0), max: Math.max(0, ...values) };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [counts, todayIso]);

  const firstYear = useMemo(() => {
    let min = thisYear;
    for (const [day, n] of counts) if (n > 0) min = Math.min(min, Number(day.slice(0, 4)) || min);
    return min;
  }, [counts, thisYear]);

  const yearView = useMemo(() => {
    if (!open) return null;
    const jan1 = new Date(year, 0, 1);
    const dec31 = new Date(year, 11, 31);
    const start = addDays(jan1, -((jan1.getDay() + 6) % 7)); // Monday on or before Jan 1
    const weeks: (Date | null)[][] = [];
    const months: { label: string; col: number }[] = [];
    let total = 0;
    let max = 0;
    for (let w = start; w <= dec31; w = addDays(w, 7)) {
      const week: (Date | null)[] = [];
      for (let i = 0; i < 7; i++) {
        const d = addDays(w, i);
        if (d.getFullYear() !== year) {
          week.push(null);
          continue;
        }
        week.push(d);
        if (d.getDate() === 1) months.push({ label: d.toLocaleDateString(LOCALE, { month: "short" }), col: weeks.length + 1 });
        const c = counts.get(iso(d)) ?? 0;
        total += c;
        max = Math.max(max, c);
      }
      weeks.push(week);
    }
    return { weeks, months, total, max };
    // `LOCALE` changes with the language of the interface.
  }, [open, year, counts, LOCALE]);

  return (
    <section className={clsx("rounded-2xl border border-line bg-surface shadow-[var(--shadow)]", open && "col-span-full", className)}>
      <button
        type="button"
        aria-expanded={open}
        data-tip={open ? tr("Show the last 30 days") : tr("Show the whole year")}
        onClick={() => setOpen((v) => !v)}
        className="block w-full rounded-2xl px-5 pt-3.5 pb-3 text-left hover:bg-hover/40"
      >
        <span className="flex items-center gap-3">
          <span className="text-sm font-semibold">{title}</span>
          <span className="text-xs text-muted tabular">
            {loading ? tr("Loading…") : tr("{count} in the last 30 days", { count: plural(last30.total, noun.one) })}
          </span>
          <ChevronDown size={15} className={clsx("ml-auto shrink-0 text-faint transition-transform duration-200", open && "rotate-180")} />
        </span>
        {!open && (
          <span className="mt-3 grid max-w-[620px] gap-[3px]" style={{ gridTemplateColumns: "repeat(30, minmax(0, 1fr))" }}>
            {last30.days.map((d, i) => (
              <Cell key={i} date={d} count={last30.values[i]} max={last30.max} color={color} noun={noun} />
            ))}
          </span>
        )}
      </button>

      {open && yearView && (
        <div className="px-5 pb-5">
          <div className="mb-3 flex items-center gap-1">
            <IconButton label={tr("Previous year")} disabled={year <= firstYear} className="disabled:opacity-30" onClick={() => setYear((y) => y - 1)}>
              <ChevronLeft size={15} />
            </IconButton>
            <span className="w-11 text-center text-sm font-medium tabular">{year}</span>
            <IconButton label={tr("Next year")} disabled={year >= thisYear} className="disabled:opacity-30" onClick={() => setYear((y) => y + 1)}>
              <ChevronRight size={15} />
            </IconButton>
            <span className="ml-2 text-xs text-muted tabular">
              {tx("{count} in {year}", { count: plural(yearView.total, noun.one), year })}
            </span>
            <span className="ml-auto flex items-center gap-1 text-[11px] text-faint">
              {tr("Less")}
              {MIX.map((m, i) => (
                <span key={i} className="size-2.5 rounded-[3px]" style={{ background: m === 0 ? "var(--raised)" : `color-mix(in oklab, ${color} ${m}%, var(--raised))` }} />
              ))}
              {tr("More")}
            </span>
          </div>
          <div className="max-w-[980px]">
            <div className="grid grid-flow-col gap-[3px]" style={{ gridTemplateColumns: `repeat(${yearView.weeks.length}, minmax(0, 1fr))`, gridTemplateRows: "repeat(7, auto)" }}>
              {yearView.weeks.map((week, w) =>
                week.map((d, i) =>
                  d ? (
                    <Cell key={`${w}-${i}`} date={d} count={counts.get(iso(d)) ?? 0} max={yearView.max} color={color} noun={noun} dim={iso(d) > todayIso} />
                  ) : (
                    <span key={`${w}-${i}`} className="block aspect-square w-full" />
                  ),
                ),
              )}
            </div>
            <div className="mt-1.5 grid gap-[3px] text-[11px] text-faint" style={{ gridTemplateColumns: `repeat(${yearView.weeks.length}, minmax(0, 1fr))` }}>
              {yearView.months.map((m) => (
                <span key={m.label} className="whitespace-nowrap" style={{ gridColumnStart: m.col, gridRowStart: 1 }}>
                  {m.label}
                </span>
              ))}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
