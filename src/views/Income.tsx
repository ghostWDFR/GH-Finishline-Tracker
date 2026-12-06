import clsx from "clsx";
import { CopyPlus, Plus, Trash2, Wallet } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { anonCls, useAnon } from "../lib/anon";
import { api, errorText, type IncomeSummary, type RecordT } from "../lib/api";
import { money, num, plural, shortDate, str, title, today } from "../lib/meta";
import { useRecords, useStore } from "../lib/store";
import { DatePicker } from "../components/DatePicker";
import { ChartToggle, MonthChart, monthName, PeriodFields, PeriodPresets, useChartStyle, usePeriod } from "../components/MonthChart";
import { Button, Empty, Label, Modal, PageHeader, Panel, Select, SpaceHint, useSpaceToConfirm } from "../components/ui";

const PALETTE = ["var(--ok)", "var(--accent)", "var(--p3)", "var(--violet)", "var(--orange)", "var(--muted)"];
/** Suggestions only — the category is free text. */
const CATEGORIES = ["Salary", "Freelance", "Sales", "Royalties", "Refund", "Gift", "Other"];

const received = (r: RecordT) => str(r, "received").slice(0, 10);

export function Income() {
  const entries = useRecords("income");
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
      setError("The first month is later than the last one. Swap them.");
      return;
    }
    let alive = true;
    api
      .incomeSummary(range.from, range.to)
      .then((d) => alive && (setData(d), setError("")))
      .catch((e) => alive && setError(errorText(e)));
    return () => {
      alive = false;
    };
  }, [range?.from, range?.to, snap]); // eslint-disable-line

  // In screen-sharing mode every amount on this page is blurred: income is private as a whole.
  const blur = anonCls(anon.on);

  // One currency to chart: the combined total when rates allow it, else the largest currency.
  const main = data?.total ?? (data?.by_currency.length ? [...data.by_currency].sort((a, b) => b.amount - a.amount)[0] : null);
  const cur = main?.currency ?? "USD";
  const months = (data?.by_month ?? []).map((m) => ({ month: m.month, amount: (data?.total ? m.total?.amount : m.amounts.find((a) => a.currency === cur)?.amount) ?? 0 }));
  const monthsWithIncome = months.filter((m) => m.amount > 0).length;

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
        title="Income"
        subtitle="Salary and other money you received. Each entry is a Markdown file in Income/."
        actions={
          <Button variant="primary" icon={<Plus size={15} />} onClick={() => setEditing("new")}>
            Add income
          </Button>
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto px-8 pb-8">
        {entries.length === 0 ? (
          <Empty icon={<Wallet size={20} />} title="No income recorded" action={<Button variant="primary" onClick={() => setEditing("new")}>Add your first entry</Button>}>
            Record each payment you receive — salary, client invoices, sales — with its amount and date.
          </Empty>
        ) : (
          <div className="space-y-5">
            <Panel
              title="Received"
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
                      <div className="text-xs text-muted">Average per month</div>
                      <div className="display text-xl font-semibold tabular text-muted">{main && months.length ? money(Math.round((main.amount / months.length) * 100) / 100, cur) : "—"}</div>
                      <div className="text-xs text-faint tabular">
                        {monthsWithIncome} of {plural(months.length, "month")} with income
                      </div>
                    </div>
                    <div>
                      <div className="text-xs text-muted">Received in this period</div>
                      <div className="display text-xl font-semibold tabular">{main ? money(main.amount, cur) : "—"}</div>
                      <div className="text-xs text-faint tabular">{plural(data?.entries ?? 0, "entry", "entries")}</div>
                    </div>
                  </div>
                </div>
                {error && <p className="text-sm text-p1">{error}</p>}
                {data && !data.total && data.by_currency.length > 1 && (
                  <p className={clsx("text-xs text-orange", blur)}>
                    {data.by_currency.map((c) => money(c.amount, c.currency)).join(" + ")} — add an exchange rate for {data.missing_rates.join(", ")} (Subscriptions → Exchange rates) to see one total. The chart shows {cur} only.
                  </p>
                )}
                <div className={blur}>
                  <MonthChart months={months} cur={cur} chart={chart} color="var(--ok)" />
                </div>
                {data && data.by_category.length > 1 && (
                  <div className={blur}>
                    <div className="mb-2 text-xs font-medium text-muted">By category</div>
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
                              <div className="h-full rounded-full" style={{ width: `${(c.size / Math.max(1, all[0].size)) * 100}%`, background: PALETTE[i % PALETTE.length] }} />
                            </div>
                          </div>
                        ))}
                    </div>
                  </div>
                )}
                {data && data.undated.length > 0 && (
                  <p className="text-xs text-orange">Not counted — no date: {data.undated.map((u) => u.title).join(", ")}. Open the entry and set the day it was received.</p>
                )}
              </div>
            </Panel>

            <Panel title="Entries" action={<span className="text-xs tabular text-faint">{plural(shown.length, "entry", "entries")} in this period</span>}>
              <div className="px-2 pb-2">
                {shown.length === 0 && <p className="px-3 py-4 text-sm text-muted">Nothing was received in this period.</p>}
                {groups.map((g) => (
                  <div key={g.month || "undated"}>
                    <div className="px-3 pt-3 pb-1 text-xs font-medium text-faint">{g.month ? monthName(g.month, true) : "No date"}</div>
                    {g.rows.map((r) => (
                      <button
                        key={r.id}
                        onClick={() => setEditing(r)}
                        className={clsx("grid w-full grid-cols-[90px_minmax(0,1fr)_140px] items-center gap-4 rounded-lg px-3 py-2 text-left hover:bg-hover", blur)}
                      >
                        <span className="text-xs tabular text-muted">{received(r) ? shortDate(received(r)) : "—"}</span>
                        <span className="min-w-0">
                          <span className="block truncate text-sm font-medium">{title(r)}</span>
                          <span className="block truncate text-xs text-muted">{[str(r, "category"), str(r, "payer")].filter(Boolean).join(" · ") || "—"}</span>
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
      <IncomeEditor rec={editing} onClose={() => setEditing(null)} />
    </div>
  );
}

function IncomeEditor({ rec, onClose }: { rec: RecordT | "new" | null; onClose: () => void }) {
  const createRecord = useStore((s) => s.createRecord);
  const patch = useStore((s) => s.patch);
  const reload = useStore((s) => s.reload);
  const toast = useStore((s) => s.toast);
  const baseCurrency = useStore((s) => String(s.snap?.config?.base_currency ?? "USD"));
  const projects = useRecords("project");
  const all = useRecords("income");
  const anonName = useAnon().name;
  const isNew = rec === "new";
  const r = rec && rec !== "new" ? rec : undefined;
  const [f, setF] = useState<Record<string, string>>({});
  const [confirmDelete, setConfirmDelete] = useState(false);
  useEffect(() => {
    if (!rec) return;
    setConfirmDelete(false);
    // A new entry starts from the most recent one's currency: salaries rarely change currency.
    const last = [...all].sort((a, b) => received(b).localeCompare(received(a)))[0];
    setF({
      title: str(r, "title"),
      amount: r ? String(num(r, "amount")) : "",
      currency: str(r, "currency") || str(last, "currency") || baseCurrency,
      received: r ? received(r) : today(),
      category: str(r, "category"),
      payer: str(r, "payer"),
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
    received: f.received,
    category: f.category?.trim() || null,
    payer: f.payer?.trim() || null,
    project: f.project || null,
  });

  const save = async () => {
    if (!valid) return;
    if (isNew) {
      const created = await createRecord("income", fields());
      if (!created) return;
      toast(`Added ${title(created)}`, "ok");
    } else if (r) {
      if (!(await patch(r.id, fields()))) return;
      toast("Income entry saved", "ok");
    }
    onClose();
  };

  /** The same payment again, dated today — for salary and other repeating income. */
  const addAgain = async () => {
    if (!valid) return;
    const created = await createRecord("income", { ...fields(), received: today() });
    if (!created) return;
    toast(`Added ${title(created)} for ${shortDate(today())}`, "ok");
    onClose();
  };

  const remove = async () => {
    if (!r) return;
    setConfirmDelete(false);
    try {
      await api.remove(r.id);
      await reload();
      toast("Income entry deleted — moved to Archive/Deleted", "ok");
      onClose();
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  useSpaceToConfirm(confirmDelete, remove);

  return (
    <>
      <Modal open={!!rec} onClose={onClose} title={isNew ? "Add income" : `Edit ${f.title ?? ""}`} width={560}>
        <form
          className="space-y-4 p-5"
          onSubmit={(e) => {
            e.preventDefault();
            save();
          }}
        >
          <div className="grid grid-cols-2 gap-3">
            <div>
              <Label>What it was</Label>
              <input autoFocus className="field" value={f.title ?? ""} onChange={(e) => set("title")(e.target.value)} placeholder="Salary" />
            </div>
            <div>
              <Label hint="optional">Paid by</Label>
              <input className="field" value={f.payer ?? ""} onChange={(e) => set("payer")(e.target.value)} placeholder="Company or client" />
            </div>
          </div>
          <div className="grid grid-cols-[1fr_100px_1fr] gap-3">
            <div>
              <Label>Amount</Label>
              <input className="field tabular" inputMode="decimal" value={f.amount ?? ""} onChange={(e) => set("amount")(e.target.value.replace(",", "."))} placeholder="1500" />
            </div>
            <div>
              <Label>Currency</Label>
              <input className="field uppercase" maxLength={3} value={f.currency ?? ""} onChange={(e) => set("currency")(e.target.value)} />
            </div>
            <div>
              <Label>Received on</Label>
              <DatePicker value={f.received ?? ""} onChange={set("received")} />
            </div>
          </div>
          <div className="grid grid-cols-2 gap-3">
            <div>
              <Label hint="optional">Category</Label>
              <input className="field" list="income-categories" value={f.category ?? ""} onChange={(e) => set("category")(e.target.value)} placeholder="Salary, Freelance…" />
              <datalist id="income-categories">
                {CATEGORIES.map((c) => (
                  <option key={c} value={c} />
                ))}
              </datalist>
            </div>
            <div>
              <Label hint="optional">Earned by project</Label>
              <Select value={f.project ?? ""} onChange={set("project")} options={[{ value: "", label: "Not tied to a project" }, ...projects.map((p) => ({ value: p.id, label: anonName(p) }))]} />
            </div>
          </div>
          {f.amount !== "" && !(Number.isFinite(amount) && amount >= 0) && <p className="text-xs text-p1">The amount must be a number, 0 or more.</p>}
          <div className="flex items-center gap-2 pt-1">
            {r && (
              <>
                <Button type="button" variant="danger" icon={<Trash2 size={14} />} onClick={() => setConfirmDelete(true)}>
                  Delete
                </Button>
                <Button type="button" variant="ghost" icon={<CopyPlus size={14} />} disabled={!valid} title="Create the same entry dated today" onClick={addAgain}>
                  Add again today
                </Button>
              </>
            )}
            <div className="ml-auto flex gap-2">
              <Button type="button" variant="ghost" onClick={onClose}>
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={!valid}>
                {isNew ? "Add income" : "Save changes"}
              </Button>
            </div>
          </div>
        </form>
      </Modal>
      <Modal open={confirmDelete} onClose={() => setConfirmDelete(false)} title="Delete this entry?" width={420}>
        <p className="px-5 pt-2 text-sm text-muted">
          <span className="text-text">{f.title}</span> moves to <span className="font-mono text-text">Archive/Deleted/</span>, so you can restore it from there.
        </p>
        <div className="flex items-center justify-end gap-2 p-5">
          <SpaceHint action="delete" />
          <Button variant="ghost" onClick={() => setConfirmDelete(false)}>
            Keep entry
          </Button>
          <Button variant="danger" onClick={remove}>
            Delete entry
          </Button>
        </div>
      </Modal>
    </>
  );
}
