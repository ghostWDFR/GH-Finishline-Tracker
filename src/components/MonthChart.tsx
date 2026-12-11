import clsx from "clsx";
import { BarChart3, LineChart } from "lucide-react";
import { useState } from "react";
import { api } from "../lib/api";
import { money } from "../lib/meta";
import { useStore } from "../lib/store";
import { DatePicker } from "./DatePicker";
import { Label, Segmented } from "./ui";
import { LOCALE, capital, tr } from "../lib/i18n";

// ------------------------------------------------------------------ months

/** `YYYY-MM` of a date. */
export const ym = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
/** "Mar" or "March 2026" for a `YYYY-MM` value. */
export const monthName = (m: string, long = false) =>
  capital(new Date(Number(m.slice(0, 4)), Number(m.slice(5, 7)) - 1, 1).toLocaleDateString(LOCALE, long ? { month: "long", year: "numeric" } : { month: "short" }));
/** Last day of a `YYYY-MM` month as `YYYY-MM-DD`. */
export const lastDay = (m: string) => `${m}-${String(new Date(Number(m.slice(0, 4)), Number(m.slice(5, 7)), 0).getDate()).padStart(2, "0")}`;

// ------------------------------------------------------------------ period

export type Preset = "12m" | "year" | "all" | "custom";

/**
 * A reporting period in whole months, with the usual presets. `earliest` (`YYYY-MM`) is where
 * "All time" starts.
 */
export function usePeriod(earliest: string) {
  const now = new Date();
  const thisMonth = ym(now);
  const yearAgo = () => ym(new Date(now.getFullYear(), now.getMonth() - 11, 1));
  const [preset, setPreset] = useState<Preset>("12m");
  const [from, setFromRaw] = useState(yearAgo);
  const [to, setToRaw] = useState(thisMonth);
  const choose = (p: Preset) => {
    setPreset(p);
    if (p === "custom") return;
    setToRaw(thisMonth);
    setFromRaw(p === "year" ? `${now.getFullYear()}-01` : p === "all" ? (earliest < thisMonth ? earliest : thisMonth) : yearAgo());
  };
  const ok = /^\d{4}-\d{2}$/.test(from) && /^\d{4}-\d{2}$/.test(to) && from <= to;
  return {
    preset,
    from,
    to,
    choose,
    setFrom: (v: string) => (setPreset("custom"), setFromRaw(v)),
    setTo: (v: string) => (setPreset("custom"), setToRaw(v)),
    /** First and last day of the period, or null while the months are not a valid range. */
    range: ok ? { from: `${from}-01`, to: lastDay(to) } : null,
  };
}

export type Period = ReturnType<typeof usePeriod>;

export function PeriodPresets({ period }: { period: Period }) {
  return (
    <Segmented<Preset>
      size="sm"
      value={period.preset}
      onChange={period.choose}
      options={[
        { value: "12m", label: tr("Last 12 months") },
        { value: "year", label: tr("This year") },
        { value: "all", label: tr("All time") },
        { value: "custom", label: tr("Custom") },
      ]}
    />
  );
}

export function PeriodFields({ period }: { period: Period }) {
  return (
    <>
      <div>
        <Label>{tr("From")}</Label>
        <DatePicker mode="month" className="!w-44" value={period.from} max={period.to} onChange={period.setFrom} />
      </div>
      <div>
        <Label>{tr("To")}</Label>
        <DatePicker mode="month" className="!w-44" value={period.to} min={period.from} onChange={period.setTo} />
      </div>
    </>
  );
}

// ------------------------------------------------------------------ chart style

export type ChartStyle = "bars" | "line";

/** Bars or a line for money-per-month charts; one choice for the whole app, kept in settings. */
export function useChartStyle(): [ChartStyle, (v: ChartStyle) => void] {
  const chart = useStore((s) => s.info?.settings.spending_chart ?? "bars");
  const set = (v: ChartStyle) => {
    const info = useStore.getState().info;
    if (info) useStore.setState({ info: { ...info, settings: { ...info.settings, spending_chart: v } } });
    api.savePreferences({ spendingChart: v }).catch(() => undefined);
  };
  return [chart, set];
}

/** Icon-only switch between bars and a line, sized to sit next to the period presets. */
export function ChartToggle({ value, onChange }: { value: ChartStyle; onChange: (v: ChartStyle) => void }) {
  return (
    <Segmented<ChartStyle>
      size="sm"
      value={value}
      onChange={onChange}
      options={[
        { value: "bars", label: <span className="sr-only">{tr("Bars")}</span>, icon: <BarChart3 size={14} aria-label={tr("Bars")} /> },
        { value: "line", label: <span className="sr-only">{tr("Line")}</span>, icon: <LineChart size={14} aria-label={tr("Line")} /> },
      ]}
    />
  );
}

// ------------------------------------------------------------------ chart

/** One month: `amount` is settled money, `planned` is money still to come (drawn dashed). */
export type MonthPoint = { month: string; amount: number; planned?: number };

/** Money per month as bars or as a line, with month labels underneath. */
export function MonthChart({ months, cur, chart, color = "var(--accent)" }: { months: MonthPoint[]; cur: string; chart: ChartStyle; color?: string }) {
  if (months.length === 0) return null;
  const max = Math.max(1, ...months.map((m) => m.amount + (m.planned ?? 0)));
  const tip = (m: MonthPoint) => `${monthName(m.month, true)}: ${money(m.amount, cur)}${m.planned ? ` + ${tr("{money} to come", { money: money(m.planned, cur) })}` : ""}`;
  const minWidth = months.length * 22;
  return (
    <div className="overflow-x-auto">
      {chart === "bars" ? (
        <div className="flex h-32 items-end gap-1.5" style={{ minWidth }}>
          {months.map((m) => {
            const planned = m.planned ?? 0;
            return (
              <div key={m.month} className="flex h-full min-w-4 flex-1 flex-col justify-end" data-tip={tip(m)}>
                {planned > 0 && <div className="rounded-t-[3px] border border-b-0 border-dashed" style={{ height: `${(planned / max) * 100}%`, borderColor: color }} />}
                <div className={planned > 0 ? "" : "rounded-t-[3px]"} style={{ height: `${(m.amount / max) * 100}%`, minHeight: m.amount > 0 ? 2 : 0, background: color }} />
              </div>
            );
          })}
        </div>
      ) : (
        <Line months={months} max={max} tip={tip} color={color} minWidth={minWidth} />
      )}
      <div className="mt-1 flex gap-1.5 text-[11px] text-faint" style={{ minWidth }}>
        {months.map((m, i) => (
          <span key={m.month} className="min-w-4 flex-1 truncate text-center">
            {months.length <= 14 || m.month.endsWith("-01") || i === 0 ? (m.month.endsWith("-01") || i === 0 ? `${monthName(m.month)} ${m.month.slice(2, 4)}` : monthName(m.month)) : ""}
          </span>
        ))}
      </div>
    </div>
  );
}

/**
 * Each point is the month's total; the stretch that still contains money to come is dashed and
 * its points are hollow, like the dashed part of the bars.
 */
function Line({ months, max, tip, color, minWidth }: { months: MonthPoint[]; max: number; tip: (m: MonthPoint) => string; color: string; minWidth: number }) {
  const n = months.length;
  // SVG units: x runs 0–100 across the columns, y leaves room for the dots.
  const x = (i: number) => ((i + 0.5) / n) * 100;
  const y = (m: MonthPoint) => 94 - ((m.amount + (m.planned ?? 0)) / max) * 88;
  const firstPlanned = months.findIndex((m) => (m.planned ?? 0) > 0);
  const solidEnd = firstPlanned === -1 ? n - 1 : firstPlanned - 1;
  const pts = (from: number, to: number) =>
    months
      .slice(from, to + 1)
      .map((m, i) => `${x(from + i)},${y(m)}`)
      .join(" ");
  return (
    <div className="relative h-32" style={{ minWidth }}>
      <svg className="absolute inset-0 size-full" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden>
        {solidEnd >= 0 && <polygon points={`${x(0)},100 ${pts(0, solidEnd)} ${x(solidEnd)},100`} fill={`color-mix(in oklab, ${color} 14%, transparent)`} />}
        {solidEnd >= 1 && <polyline points={pts(0, solidEnd)} fill="none" stroke={color} strokeWidth={2} strokeLinejoin="round" strokeLinecap="round" vectorEffect="non-scaling-stroke" />}
        {firstPlanned !== -1 && n > 1 && (
          <polyline points={pts(Math.max(0, solidEnd), n - 1)} fill="none" stroke={color} strokeWidth={2} strokeDasharray="4 4" strokeLinejoin="round" vectorEffect="non-scaling-stroke" />
        )}
      </svg>
      {/* One column per month: the hover target, with the point drawn at the line's height. */}
      <div className="absolute inset-0 flex">
        {months.map((m) => (
          <div key={m.month} className="group relative h-full min-w-4 flex-1" data-tip={tip(m)}>
            <span
              className={clsx("absolute left-1/2 size-2 -translate-x-1/2 translate-y-1/2 rounded-full border-2 transition-transform group-hover:scale-150", (m.planned ?? 0) > 0 && "bg-surface")}
              style={{ bottom: `${100 - y(m)}%`, borderColor: color, background: (m.planned ?? 0) > 0 ? undefined : color }}
            />
          </div>
        ))}
      </div>
    </div>
  );
}
