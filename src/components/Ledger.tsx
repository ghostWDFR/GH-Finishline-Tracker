import clsx from "clsx";
import { CopyPlus, Plus, Trash2 } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { anonCls, useAnon, type MoneySection } from "../lib/anon";
import { AnonSection } from "./AnonSection";
import { api, errorText, type IncomeSummary, type RecordT } from "../lib/api";
import { money, num, shortDate, str, title, today } from "../lib/meta";
import { useRecords, useStore } from "../lib/store";
import { DatePicker } from "./DatePicker";
import { ChartToggle, MonthChart, monthName, PeriodFields, PeriodPresets, useChartStyle, usePeriod } from "./MonthChart";
import { Button, Empty, Label, Modal, PageHeader, Panel, Select, SpaceHint, useSpaceToConfirm } from "./ui";
import { plural, tr, tx, type PluralKey } from "../lib/i18n";

/**
 * What differs between the two money pages: Income (money received) and Expenses (one-off
 * payments made). Both are lists of dated entries with the same summary, chart and editor.
 */
export interface LedgerKind {
  /** Record type. */
  kind: "income" | "expense";
  /** Frontmatter field with the day of the entry. */
  dateKey: string;
  /** Frontmatter field with the other side: who paid, or who was paid. */
  partyKey: string;
  summary: (from: string, to: string) => Promise<IncomeSummary>;
  icon: (size: number) => ReactNode;
  /** Colour of the chart, and of the category bars in order. */
  color: string;
  palette: string[];
  /** Suggestions only — the category is free text. */
  categories: () => string[];
  amountExample: string;
  /** The noun of "3 of 12 months with income". */
  monthWith: PluralKey;
  text: {
    title: string;
    subtitle: string;
    add: string;
    emptyTitle: string;
    emptyBody: string;
    panel: string;
    total: string;
    nothing: string;
    undated: string;
    what: string;
    whatExample: string;
    party: string;
    partyExample: string;
    day: string;
    categoryExample: string;
    project: string;
    saved: string;
    deleted: string;
  };
}

export function Ledger({ of: k }: { of: LedgerKind }) {
  const t = k.text;
  const received = (r: RecordT) => str(r, k.dateKey).slice(0, 10);
  const entries = useRecords(k.kind);
  const snap = useStore((s) => s.snap);
  const anon = useAnon();
  const [editing, setEditing] = useState<RecordT | "new" | null>(null);
  const [data, setData] = useState<IncomeSummary | null>(null);
  const [error, setError] = useState("");
  const [chart, setChart] = useChartStyle();
  const earliest = useMemo(() => {
    const days = entries.map(received).filter(Boolean).sort();
    return days.length ? days[0].slice(0, 7) : `${new Date().getFullYear()}-01`;
  }, [entries]);
  const period = usePeriod(earliest);
  const range = period.range;

  useEffect(() => {
    if (!range) {
      setError(tr("The first month is later than the last one. Swap them."));
      return;
    }
    let alive = true;
    k.summary(range.from, range.to)
      .then((d) => alive && (setData(d), setError("")))
      .catch((e) => alive && setError(errorText(e)));
    return () => {
      alive = false;
    };
  }, [range?.from, range?.to, snap]); // eslint-disable-line

  // In screen-sharing mode every amount on this page is blurred, unless the owner chose to show
  // the page (the switch in the header).
  const section: MoneySection = k.kind === "income" ? "income" : "expenses";
  const blur = anonCls(anon.section(section));

  // One currency to chart: the combined total when rates allow it, else the largest currency.
  const main = data?.total ?? (data?.by_currency.length ? [...data.by_currency].sort((a, b) => b.amount - a.amount)[0] : null);
  const cur = main?.currency ?? "USD";
  const months = (data?.by_month ?? []).map((m) => ({ month: m.month, amount: (data?.total ? m.total?.amount : m.amounts.find((a) => a.currency === cur)?.amount) ?? 0 }));
  const monthsWithMoney = months.filter((m) => m.amount > 0).length;

  const shown = useMemo(
    () =>
      entries
        .filter((r) => !range || !received(r) || (received(r) >= range.from && received(r) <= range.to))
        .sort((a, b) => received(b).localeCompare(received(a)) || b.mtime - a.mtime),
    [entries, range?.from, range?.to], // eslint-disable-line
  );
  // Entries grouped under month headings, newest first; undated ones come last.
  const groups = useMemo(() => {
    const out: { month: string; rows: RecordT[] }[] = [];
    for (const r of shown) {
      const month = received(r).slice(0, 7);
      if (out[out.length - 1]?.month !== month) out.push({ month, rows: [] });
      out[out.length - 1].rows.push(r);
    }
    return out;
  }, [shown]);

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title={t.title}
        subtitle={t.subtitle}
        actions={
          <>
            <AnonSection section={section} label={t.title} />
            <Button variant="primary" icon={<Plus size={15} />} onClick={() => setEditing("new")}>
              {t.add}
            </Button>
          </>
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto px-8 pb-8">
        {entries.length === 0 ? (
          <Empty icon={k.icon(20)} title={t.emptyTitle} action={<Button variant="primary" onClick={() => setEditing("new")}>{tr("Add your first entry")}</Button>}>
            {t.emptyBody}
          </Empty>
        ) : (
          <div className="space-y-5">
            <Panel
              title={t.panel}
              action={
                <div className="flex items-center gap-2">
                  <ChartToggle value={chart} onChange={setChart} />
                  <PeriodPresets period={period} />
                </div>
              }
            >
              <div className="space-y-4 px-5 pb-5">
                <div className="flex flex-wrap items-end gap-3">
                  <PeriodFields period={period} />
                  <div className={clsx("ml-auto flex gap-8 text-right", blur)}>
                    <div>
                      <div className="text-xs text-muted">{tr("Average per month")}</div>
                      <div className="display text-xl font-semibold tabular text-muted">{main && months.length ? money(Math.round((main.amount / months.length) * 100) / 100, cur) : "—"}</div>
                      <div className="text-xs text-faint tabular">
                        {tr("{n} of {count}", { n: monthsWithMoney, count: plural(months.length, k.monthWith, k.monthWith.replace("month", "months")) })}
                      </div>
                    </div>
                    <div>
                      <div className="text-xs text-muted">{t.total}</div>
                      <div className="display text-xl font-semibold tabular">{main ? money(main.amount, cur) : "—"}</div>
                      <div className="text-xs text-faint tabular">{plural(data?.entries ?? 0, "entry", "entries")}</div>
                    </div>
                  </div>
                </div>
                {error && <p className="text-sm text-p1">{error}</p>}
                {data && !data.total && data.by_currency.length > 1 && (
                  <p className={clsx("text-xs text-orange", blur)}>
                    {tr("{sums} — add an exchange rate for {rates} (Subscriptions → Exchange rates) to see one total. The chart shows {currency} only.", { sums: data.by_currency.map((c) => money(c.amount, c.currency)).join(" + "), rates: data.missing_rates.join(", "), currency: cur })}
                  </p>
                )}
                <div className={blur}>
                  <MonthChart months={months} cur={cur} chart={chart} color={k.color} />
                </div>
                {data && data.by_category.length > 1 && (
                  <div className={blur}>
                    <div className="mb-2 text-xs font-medium text-muted">{tr("By category")}</div>
                    <div className="space-y-2">
                      {[...data.by_category]
                        .map((c) => ({ ...c, size: c.total?.amount ?? c.amounts.reduce((a, b) => a + b.amount, 0) }))
                        .sort((a, b) => b.size - a.size)
                        .map((c, i, all) => (
                          <div key={c.category}>
                            <div className="mb-1 flex items-baseline justify-between gap-3 text-sm">
                              <span className="truncate">{c.category}</span>
                              <span className="tabular text-muted">{c.total ? money(c.total.amount, c.total.currency) : c.amounts.map((a) => money(a.amount, a.currency)).join(" + ")}</span>
                            </div>
                            <div className="h-1.5 overflow-hidden rounded-full bg-track">
                              <div className="h-full rounded-full" style={{ width: `${(c.size / Math.max(1, all[0].size)) * 100}%`, background: k.palette[i % k.palette.length] }} />
                            </div>
                          </div>
                        ))}
                    </div>
                  </div>
                )}
                {data && data.undated.length > 0 && (
                  <p className="text-xs text-orange">{tr("Not counted — no date: {titles}.", { titles: data.undated.map((u) => u.title).join(", ") })} {t.undated}</p>
                )}
              </div>
            </Panel>

            <Panel title={tr("Entries")} action={<span className="text-xs tabular text-faint">{tx("{count} in this period", { count: plural(shown.length, "entry", "entries") })}</span>}>
              <div className="px-2 pb-2">
                {shown.length === 0 && <p className="px-3 py-4 text-sm text-muted">{t.nothing}</p>}
                {groups.map((g) => (
                  <div key={g.month || "undated"}>
                    <div className="px-3 pt-3 pb-1 text-xs font-medium text-faint">{g.month ? monthName(g.month, true) : tr("No date")}</div>
                    {g.rows.map((r) => (
                      <button
                        key={r.id}
                        data-rec={r.id}
                        onClick={() => setEditing(r)}
                        className={clsx("grid w-full grid-cols-[90px_minmax(0,1fr)_140px] items-center gap-4 rounded-lg px-3 py-2 text-left hover:bg-hover", blur)}
                      >
                        <span className="text-xs tabular text-muted">{received(r) ? shortDate(received(r)) : "—"}</span>
                        <span className="min-w-0">
                          <span className="block truncate text-sm font-medium">{title(r)}</span>
                          <span className="block truncate text-xs text-muted">{[str(r, "category"), str(r, k.partyKey)].filter(Boolean).join(" · ") || "—"}</span>
                        </span>
                        <span className="text-right text-sm tabular">{money(num(r, "amount"), str(r, "currency") || "USD")}</span>
                      </button>
                    ))}
                  </div>
                ))}
              </div>
            </Panel>
          </div>
        )}
      </div>
      <EntryEditor of={k} rec={editing} onClose={() => setEditing(null)} />
    </div>
  );
}

function EntryEditor({ of: k, rec, onClose }: { of: LedgerKind; rec: RecordT | "new" | null; onClose: () => void }) {
  const t = k.text;
  const received = (r: RecordT) => str(r, k.dateKey).slice(0, 10);
  const createRecord = useStore((s) => s.createRecord);
  const patch = useStore((s) => s.patch);
  const reload = useStore((s) => s.reload);
  const toast = useStore((s) => s.toast);
  const baseCurrency = useStore((s) => String(s.snap?.config?.base_currency ?? "USD"));
  const projects = useRecords("project");
  const all = useRecords(k.kind);
  const anonName = useAnon().name;
  const isNew = rec === "new";
  const r = rec && rec !== "new" ? rec : undefined;
  const [f, setF] = useState<Record<string, string>>({});
  const [confirmDelete, setConfirmDelete] = useState(false);
  useEffect(() => {
    if (!rec) return;
    setConfirmDelete(false);
    // A new entry starts from the most recent one's currency: it rarely changes.
    const last = [...all].sort((a, b) => received(b).localeCompare(received(a)))[0];
    setF({
      title: str(r, "title"),
      amount: r ? String(num(r, "amount")) : "",
      currency: str(r, "currency") || str(last, "currency") || baseCurrency,
      received: r ? received(r) : today(),
      category: str(r, "category"),
      party: str(r, k.partyKey),
      project: r?.project ?? "",
    });
  }, [rec]); // eslint-disable-line
  const set = (k: string) => (v: string) => setF((x) => ({ ...x, [k]: v }));
  const amount = Number(f.amount);
  const valid = !!f.title?.trim() && f.amount !== "" && Number.isFinite(amount) && amount >= 0 && !!f.received;

  const fields = (): Record<string, unknown> => ({
    title: f.title.trim(),
    amount,
    currency: (f.currency || baseCurrency).trim().toUpperCase(),
    [k.dateKey]: f.received,
    category: f.category?.trim() || null,
    [k.partyKey]: f.party?.trim() || null,
    project: f.project || null,
  });

  const save = async () => {
    if (!valid) return;
    if (isNew) {
      const created = await createRecord(k.kind, fields());
      if (!created) return;
      toast(tr("Added {title}", { title: title(created) }), "ok");
    } else if (r) {
      if (!(await patch(r.id, fields()))) return;
      toast(t.saved, "ok");
    }
    onClose();
  };

  /** The same payment again, dated today — for salary and other repeating entries. */
  const addAgain = async () => {
    if (!valid) return;
    const created = await createRecord(k.kind, { ...fields(), [k.dateKey]: today() });
    if (!created) return;
    toast(tr("Added {title} for {date}", { title: title(created), date: shortDate(today()) }), "ok");
    onClose();
  };

  const remove = async () => {
    if (!r) return;
    setConfirmDelete(false);
    try {
      await api.remove(r.id);
      await reload();
      toast(t.deleted, "ok");
      onClose();
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  useSpaceToConfirm(confirmDelete, remove);

  return (
    <>
      <Modal open={!!rec} onClose={onClose} title={isNew ? t.add : tr("Edit {title}", { title: f.title ?? "" })} width={560}>
        <form
          className="space-y-4 p-5"
          onSubmit={(e) => {
            e.preventDefault();
            save();
          }}
        >
          <div className="grid grid-cols-2 gap-3">
            <div>
              <Label>{t.what}</Label>
              <input autoFocus className="field" value={f.title ?? ""} onChange={(e) => set("title")(e.target.value)} placeholder={t.whatExample} />
            </div>
            <div>
              <Label hint={tr("optional")}>{t.party}</Label>
              <input className="field" value={f.party ?? ""} onChange={(e) => set("party")(e.target.value)} placeholder={t.partyExample} />
            </div>
          </div>
          <div className="grid grid-cols-[1fr_100px_1fr] gap-3">
            <div>
              <Label>{tr("Amount")}</Label>
              <input className="field tabular" inputMode="decimal" value={f.amount ?? ""} onChange={(e) => set("amount")(e.target.value.replace(",", "."))} placeholder={k.amountExample} />
            </div>
            <div>
              <Label>{tr("Currency")}</Label>
              <input className="field uppercase" maxLength={3} value={f.currency ?? ""} onChange={(e) => set("currency")(e.target.value)} />
            </div>
            <div>
              <Label>{t.day}</Label>
              <DatePicker value={f.received ?? ""} onChange={set("received")} />
            </div>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <Label hint={tr("optional")}>{tr("Category")}</Label>
              <input className="field" list={`${k.kind}-categories`} value={f.category ?? ""} onChange={(e) => set("category")(e.target.value)} placeholder={t.categoryExample} />
              <datalist id={`${k.kind}-categories`}>
                {k.categories().map((c) => (
                  <option key={c} value={c} />
                ))}
              </datalist>
            </div>
            <div>
              <Label hint={tr("optional")}>{t.project}</Label>
              <Select value={f.project ?? ""} onChange={set("project")} options={[{ value: "", label: tr("Not tied to a project") }, ...projects.map((p) => ({ value: p.id, label: anonName(p) }))]} />
            </div>
          </div>
          {f.amount !== "" && !(Number.isFinite(amount) && amount >= 0) && <p className="text-xs text-p1">{tr("The amount must be a number, 0 or more.")}</p>}
          <div className="flex items-center gap-2 pt-1">
            {r && (
              <>
                <Button type="button" variant="danger" icon={<Trash2 size={14} />} onClick={() => setConfirmDelete(true)}>
                  {tr("Delete")}
                </Button>
                <Button type="button" variant="ghost" icon={<CopyPlus size={14} />} disabled={!valid} data-tip={tr("Create the same entry dated today")} onClick={addAgain}>
                  {tr("Add again today")}
                </Button>
              </>
            )}
            <div className="ml-auto flex gap-2">
              <Button type="button" variant="ghost" onClick={onClose}>
                {tr("Cancel")}
              </Button>
              <Button type="submit" variant="primary" disabled={!valid}>
                {isNew ? t.add : tr("Save changes")}
              </Button>
            </div>
          </div>
        </form>
      </Modal>
      <Modal open={confirmDelete} onClose={() => setConfirmDelete(false)} title={tr("Delete this entry?")} width={420}>
        <p className="px-5 pt-2 text-sm text-muted">
          {tx("{title} moves to {folder}, so you can restore it from there.", { title: <span className="text-text">{f.title}</span>, folder: <span className="font-mono text-text">Archive/Deleted/</span> })}
        </p>
        <div className="flex items-center justify-end gap-2 p-5">
          <SpaceHint action="delete" />
          <Button variant="ghost" onClick={() => setConfirmDelete(false)}>
            {tr("Keep entry")}
          </Button>
          <Button variant="danger" onClick={remove}>
            {tr("Delete entry")}
          </Button>
        </div>
      </Modal>
    </>
  );
}
