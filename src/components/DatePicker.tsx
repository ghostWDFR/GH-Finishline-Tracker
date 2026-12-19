import clsx from "clsx";
import { CalendarDays, ChevronLeft, ChevronRight, X } from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";

import { spring, useOutside } from "./ui";
import { withNum } from "../lib/meta";
import { LOCALE, capital, tr } from "../lib/i18n";

const pad = (n: number) => String(n).padStart(2, "0");
const isoDay = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
const isoMonth = (y: number, m: number) => `${y}-${pad(m + 1)}`;
/** Monday to Sunday in two letters; 3 January 2000 was a Monday. */
const weekdays = () => Array.from({ length: 7 }, (_, i) => new Date(2000, 0, 3 + i).toLocaleDateString(LOCALE, { weekday: "short" }).slice(0, 2));
const months = () => Array.from({ length: 12 }, (_, m) => new Date(2000, m, 1).toLocaleDateString(LOCALE, { month: "short" }));

function label(value: string, mode: "day" | "month"): string {
  const [y, m, d] = value.split("-").map(Number);
  if (!y || !m) return "";
  return mode === "month"
    ? capital(new Date(y, m - 1, 1).toLocaleDateString(LOCALE, { month: "long", year: "numeric" }))
    : withNum(new Date(y, m - 1, d || 1).toLocaleDateString(LOCALE, { month: "short", day: "numeric", year: "numeric" }), new Date(y, m - 1, d || 1));
}

/**
 * The app's own calendar, used instead of the browser's date input so it looks and reads the
 * same on every system (the native control follows the Windows display language).
 *
 * `mode="day"` works with `YYYY-MM-DD`, `mode="month"` with `YYYY-MM`. `min` / `max` use the
 * same format as the value. An empty string means "no date".
 */
export function DatePicker({
  value,
  onChange,
  mode = "day",
  min,
  max,
  clearable,
  placeholder,
  className,
}: {
  value: string;
  onChange: (v: string) => void;
  mode?: "day" | "month";
  min?: string;
  max?: string;
  clearable?: boolean;
  placeholder?: string;
  className?: string;
}) {
  const [open, setOpen] = useState(false);
  const btn = useRef<HTMLButtonElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ top: 0, left: 0 });
  // What the popover shows: a month of days, or the twelve months of a year.
  const [view, setView] = useState<"days" | "months">(mode === "month" ? "months" : "days");
  const now = new Date();
  const [year, setYear] = useState(now.getFullYear());
  const [month, setMonth] = useState(now.getMonth());
  useOutside(pop, () => setOpen(false), open);

  const show = () => {
    const [y, m] = (value || (max && max < isoDay(now) ? max : "") || isoDay(now)).split("-").map(Number);
    setYear(y || now.getFullYear());
    setMonth((m || now.getMonth() + 1) - 1);
    setView(mode === "month" ? "months" : "days");
    setOpen(true);
  };

  useLayoutEffect(() => {
    if (!open || !btn.current) return;
    const r = btn.current.getBoundingClientRect();
    const h = 330;
    const w = 268;
    setPos({
      top: r.bottom + h + 8 > window.innerHeight ? Math.max(8, r.top - h - 6) : r.bottom + 6,
      left: Math.max(8, Math.min(r.left, window.innerWidth - w - 8)),
    });
  }, [open]);

  const pick = (v: string) => {
    onChange(v);
    setOpen(false);
  };
  const dayOk = (v: string) => (!min || v >= min) && (!max || v <= max);
  // For a day picker the month grid is only navigation, so limits are compared by month.
  const monthOk = (v: string) => (!min || v >= min.slice(0, 7)) && (!max || v <= max.slice(0, 7));
  const todayIso = isoDay(now);
  const thisMonth = isoMonth(now.getFullYear(), now.getMonth());

  const first = new Date(year, month, 1);
  const gridStart = new Date(year, month, 1 - ((first.getDay() + 6) % 7));
  const days = Array.from({ length: 42 }, (_, i) => new Date(gridStart.getFullYear(), gridStart.getMonth(), gridStart.getDate() + i));
  const step = (n: number) => {
    const d = new Date(year, month + n, 1);
    setYear(d.getFullYear());
    setMonth(d.getMonth());
  };
  const nav = "inline-grid size-7 place-items-center rounded-md text-muted hover:bg-hover hover:text-text";

  return (
    <>
      <button
        ref={btn}
        type="button"
        onClick={(e) => {
          e.stopPropagation();
          if (open) setOpen(false);
          else show();
        }}
        className={clsx("field flex items-center justify-between gap-2 text-left", className)}
      >
        <span className={clsx("truncate tabular", !value && "text-faint")}>{value ? label(value, mode) : (placeholder ?? (mode === "month" ? tr("Choose a month") : tr("Choose a date")))}</span>
        <CalendarDays size={14} className="shrink-0 text-muted" />
      </button>
      {createPortal(
        <AnimatePresence>
          {open && (
            <motion.div
              ref={pop}
              initial={{ opacity: 0, y: -4, scale: 0.97 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -4, scale: 0.98, transition: { duration: 0.1 } }}
              transition={spring}
              className="fixed z-[100] w-[268px] rounded-xl border border-line bg-surface p-3 shadow-[var(--shadow-pop)]"
              style={{ top: pos.top, left: pos.left, transformOrigin: "top" }}
              onClick={(e) => e.stopPropagation()}
            >
              <div className="mb-2 flex items-center gap-1">
                <button type="button" aria-label={view === "days" ? tr("Previous month") : tr("Previous year")} className={nav} onClick={() => (view === "days" ? step(-1) : setYear((y) => y - 1))}>
                  <ChevronLeft size={15} />
                </button>
                {view === "days" ? (
                  <button type="button" data-tip={tr("Choose a month")} className="flex-1 rounded-md py-1 text-center text-sm font-medium hover:bg-hover" onClick={() => setView("months")}>
                    {capital(first.toLocaleDateString(LOCALE, { month: "long", year: "numeric" }))}
                  </button>
                ) : (
                  <span className="flex-1 py-1 text-center text-sm font-medium tabular">{year}</span>
                )}
                <button type="button" aria-label={view === "days" ? tr("Next month") : tr("Next year")} className={nav} onClick={() => (view === "days" ? step(1) : setYear((y) => y + 1))}>
                  <ChevronRight size={15} />
                </button>
              </div>

              {view === "days" ? (
                <>
                  <div className="grid grid-cols-7 text-center text-2xs text-faint">
                    {weekdays().map((w) => (
                      <span key={w} className="py-1">
                        {w}
                      </span>
                    ))}
                  </div>
                  <div className="grid grid-cols-7 gap-px">
                    {days.map((d) => {
                      const v = isoDay(d);
                      const ok = dayOk(v);
                      return (
                        <button
                          key={v}
                          type="button"
                          disabled={!ok}
                          onClick={() => pick(v)}
                          className={clsx(
                            "h-8 rounded-md text-xs tabular transition-colors",
                            v === value ? "bg-accent font-semibold text-accent-ink" : ok ? "hover:bg-hover" : "",
                            v !== value && (d.getMonth() !== month ? "text-faint" : "text-text"),
                            !ok && "cursor-default opacity-30",
                            v === todayIso && v !== value && "ring-1 ring-inset ring-line",
                          )}
                        >
                          {d.getDate()}
                        </button>
                      );
                    })}
                  </div>
                </>
              ) : (
                <div className="grid grid-cols-3 gap-1">
                  {months().map((name, m) => {
                    const v = isoMonth(year, m);
                    const ok = monthOk(v);
                    const selected = mode === "month" ? v === value : v === value.slice(0, 7);
                    return (
                      <button
                        key={name}
                        type="button"
                        disabled={!ok}
                        onClick={() => {
                          if (mode === "month") return pick(v);
                          setMonth(m);
                          setView("days");
                        }}
                        className={clsx(
                          "h-10 rounded-md text-sm transition-colors",
                          selected ? "bg-accent font-semibold text-accent-ink" : ok ? "hover:bg-hover" : "",
                          !ok && "cursor-default opacity-30",
                          v === thisMonth && !selected && "ring-1 ring-inset ring-line",
                        )}
                      >
                        {name}
                      </button>
                    );
                  })}
                </div>
              )}

              <div className="mt-2 flex items-center justify-between border-t border-line-soft pt-2 text-xs">
                {mode === "month" ? (
                  <button type="button" disabled={!monthOk(thisMonth)} className="rounded-md px-2 py-1 text-muted hover:bg-hover hover:text-text disabled:opacity-30" onClick={() => pick(thisMonth)}>
                    {tr("This month")}
                  </button>
                ) : (
                  <button type="button" disabled={!dayOk(todayIso)} className="rounded-md px-2 py-1 text-muted hover:bg-hover hover:text-text disabled:opacity-30" onClick={() => pick(todayIso)}>
                    {tr("Today")}
                  </button>
                )}
                {clearable && value && (
                  <button type="button" className="flex items-center gap-1 rounded-md px-2 py-1 text-muted hover:bg-hover hover:text-text" onClick={() => pick("")}>
                    <X size={12} />{" "}{tr("Clear")}
                  </button>
                )}
              </div>
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
}
