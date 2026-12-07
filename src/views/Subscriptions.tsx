import { anonCls, useAnon } from "../lib/anon";
import { AnonSection } from "../components/AnonSection";
import { motion } from "motion/react";
import clsx from "clsx";
import { CreditCard, Plus, Trash2, X } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api, errorText, type RecordT, type SubSpending, type SubSummary } from "../lib/api";
import { BILLING, list, money, num, plural, relDay, shortDate, statusColor, statusLabel, str, SUB_STATUSES, title, today } from "../lib/meta";
import { useRecords, useStore } from "../lib/store";
import { Button, Chip, Empty, IconButton, Label, Modal, PageHeader, Panel, Segmented, Select } from "../components/ui";
import { DatePicker } from "../components/DatePicker";
import { ChartToggle, MonthChart, PeriodFields, PeriodPresets, useChartStyle, usePeriod } from "../components/MonthChart";

const PALETTE = ["var(--accent)", "var(--p3)", "var(--ok)", "var(--violet)", "var(--orange)", "var(--p1)", "var(--muted)"];

export function Subscriptions() {
  const subs = useRecords("subscription");
  const snap = useStore((s) => s.snap);
  const [summary, setSummary] = useState<SubSummary | null>(null);
  const [editing, setEditing] = useState<RecordT | "new" | null>(null);
  const [filter, setFilter] = useState<"active" | "all">("active");
  const [rates, setRates] = useState(false);

  useEffect(() => {
    api.subSummary().then(setSummary).catch(() => setSummary(null));
  }, [snap]);

  const anon = useAnon();
  const subHidden = (s?: RecordT) => !!s && list(s, "projects").some((p) => anon.hidden(p));
  const shown = useMemo(
    () =>
      subs
        .filter((s) => filter === "all" || (str(s, "status") || "active") === "active")
        .sort((a, b) => ((a.computed.days_until as number) ?? 9999) - ((b.computed.days_until as number) ?? 9999)),
    [subs, filter],
  );

  const main = summary?.total ?? (summary?.by_currency[0] ? { ...summary.by_currency[0] } : null);
  const base = summary?.total?.currency ?? summary?.base_currency ?? "USD";

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title="Subscriptions"
        subtitle="Recurring tools and services. Costs in different currencies are only combined with your own exchange rates."
        actions={
          <>
            <AnonSection section="subscriptions" label="Subscriptions" />
            <Button onClick={() => setRates(true)}>Exchange rates</Button>
            <Button variant="primary" icon={<Plus size={15} />} onClick={() => setEditing("new")}>
              Add subscription
            </Button>
          </>
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto px-8 pb-8">
        {subs.length === 0 ? (
          <Empty icon={<CreditCard size={20} />} title="No subscriptions tracked" action={<Button variant="primary" onClick={() => setEditing("new")}>Add your first subscription</Button>}>
            Each subscription is a Markdown file in Subscriptions/. Track price, billing period and next payment date.
          </Empty>
        ) : (
          <div className={clsx("grid grid-cols-[minmax(0,1fr)_340px] gap-5 max-[1200px]:grid-cols-1", anonCls(anon.section("subscriptions")))}>
            <div className="space-y-5">
              <div className="grid grid-cols-3 gap-4">
                <Figure label="Per month" value={main ? money(main.monthly, (main as { currency: string }).currency) : "—"} />
                <Figure label="Per year" value={main ? money(main.yearly, (main as { currency: string }).currency) : "—"} />
                <Figure label="Active" value={String(summary?.active_count ?? 0)} sub={summary?.missing_rates.length ? `No rate for ${summary.missing_rates.join(", ")}` : `Totals in ${base}`} warn={!!summary?.missing_rates.length} />
              </div>
              <Spending subs={subs} snap={snap} />
              <Panel
                title="All subscriptions"
                action={
                  <Segmented
                    size="sm"
                    value={filter}
                    onChange={setFilter}
                    options={[
                      { value: "active", label: "Active" },
                      { value: "all", label: "All" },
                    ]}
                  />
                }
              >
                <div className="px-2 pb-2">
                  {shown.map((s, i) => {
                    const status = str(s, "status") || "active";
                    const days = s.computed.days_until as number | undefined;
                    return (
                      <motion.button
                        key={s.id}
                        data-rec={s.id}
                        layout="position"
                        initial={{ opacity: 0 }}
                        animate={{ opacity: 1 }}
                        transition={{ delay: i * 0.02 }}
                        onClick={() => setEditing(s)}
                        className={clsx("grid w-full grid-cols-[minmax(0,1fr)_120px_130px_120px] items-center gap-4 rounded-lg px-3 py-2.5 text-left hover:bg-hover", status !== "active" && "opacity-55", anonCls(subHidden(s)))}
                      >
                        <span className="min-w-0">
                          <span className="block truncate text-sm font-medium">{title(s)}</span>
                          <span className="block truncate text-xs text-muted">{[str(s, "provider"), str(s, "category"), lifetime(s)].filter(Boolean).join(" · ") || "—"}</span>
                        </span>
                        <span className="text-right text-sm tabular">
                          {money(num(s, "price"), str(s, "currency") || "USD")}
                          <span className="block text-xs text-faint">{str(s, "billing_period") || "monthly"}</span>
                        </span>
                        <span className="text-right text-sm tabular text-muted">
                          {s.computed.monthly != null ? `${money(s.computed.monthly as number, str(s, "currency") || "USD")}/mo` : "—"}
                        </span>
                        <span className="text-right text-xs">
                          {status !== "active" ? (
                            <Chip color={statusColor[status]}>{statusLabel[status]}</Chip>
                          ) : days != null ? (
                            <span className={clsx("tabular", days <= 3 ? "text-orange" : "text-muted")}>
                              {relDay(s.computed.next_due as string)}
                              {!!s.computed.next_payment_stale && <span className="block text-2xs text-faint">date rolled forward</span>}
                            </span>
                          ) : (
                            <span className="text-faint">no date</span>
                          )}
                        </span>
                      </motion.button>
                    );
                  })}
                </div>
              </Panel>
            </div>
            <div className="space-y-5">
              {summary && <CategoryChart summary={summary} />}
              {summary && summary.upcoming.length > 0 && (
                <Panel title="Next 31 days">
                  <ol className="relative mx-5 mb-5 space-y-3 border-l border-line pl-4">
                    {summary.upcoming.map((u) => (
                      <li key={u.id} className={clsx("relative", anonCls(subHidden(subs.find((x) => x.id === u.id))))}>
                        <span className={clsx("absolute -left-[21px] top-1.5 size-2 rounded-full border-2 border-surface", u.days <= 3 ? "bg-orange" : "bg-faint")} />
                        <div className="flex items-baseline justify-between gap-3 text-sm">
                          <span className="truncate">{u.name}</span>
                          <span className="tabular">{money(u.price, u.currency)}</span>
                        </div>
                        <div className="text-xs text-faint">
                          {shortDate(u.date)} · {relDay(u.date)}
                        </div>
                      </li>
                    ))}
                  </ol>
                </Panel>
              )}
            </div>
          </div>
        )}
      </div>
      <SubEditor rec={editing} onClose={() => setEditing(null)} />
      <RatesEditor open={rates} onClose={() => setRates(false)} />
    </div>
  );
}

/** "since Mar 2025 · $240 paid" — when the subscription ran and what it has cost so far. */
function lifetime(s: RecordT): string {
  const start = s.computed.started as string | undefined;
  if (!start) return "start date unknown";
  const end = str(s, "cancelled_on").slice(0, 10);
  const span = end && end <= today() ? `${shortDate(start)} – ${shortDate(end)}` : `since ${s.computed.start_estimated ? "about " : ""}${shortDate(start)}`;
  const paid = s.computed.paid_total as number | undefined;
  return paid ? `${span} · ${money(paid, str(s, "currency") || "USD")} paid` : span;
}

/** What was actually paid in a chosen period: totals, months, and each subscription. */
function Spending({ subs, snap }: { subs: RecordT[]; snap: unknown }) {
  const [data, setData] = useState<SubSpending | null>(null);
  const [error, setError] = useState("");
  const [chart, setChart] = useChartStyle();
  const earliest = useMemo(() => {
    const starts = subs.map((s) => s.computed.started as string | undefined).filter((x): x is string => !!x);
    return starts.length ? starts.sort()[0].slice(0, 7) : `${new Date().getFullYear()}-01`;
  }, [subs]);
  const period = usePeriod(earliest);
  const range = period.range;

  useEffect(() => {
    if (!range) {
      setError("The first month is later than the last one. Swap them.");
      return;
    }
    let alive = true;
    api
      .subSpending(range.from, range.to)
      .then((d) => alive && (setData(d), setError("")))
      .catch((e) => alive && setError(errorText(e)));
    return () => {
      alive = false;
    };
  }, [range?.from, range?.to, snap]); // eslint-disable-line

  // One currency to chart: the combined total when rates allow it, else the largest currency.
  const main = data?.total ?? (data?.by_currency.length ? [...data.by_currency].sort((a, b) => b.spent + b.planned - (a.spent + a.planned))[0] : null);
  const months = (data?.by_month ?? []).map((m) => {
    const v = data?.total ? m.total : m.amounts.find((a) => a.currency === main?.currency);
    return { month: m.month, amount: v?.spent ?? 0, planned: v?.planned ?? 0 };
  });
  const cur = main?.currency ?? "USD";

  return (
    <Panel
      title="Spending"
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
          <div className="ml-auto text-right">
            <div className="text-xs text-muted">Spent in this period</div>
            <div className="display text-xl font-semibold tabular">{main ? money(main.spent, cur) : "—"}</div>
            {!!main?.planned && <div className="text-xs text-faint tabular">+ {money(main.planned, cur)} still to come</div>}
          </div>
        </div>
        {error && <p className="text-sm text-p1">{error}</p>}
        {data && !data.total && data.by_currency.length > 1 && (
          <p className="text-xs text-orange">
            {data.by_currency.map((c) => money(c.spent, c.currency)).join(" + ")} — add an exchange rate for {data.missing_rates.join(", ")} to see one total. The chart shows {cur} only.
          </p>
        )}
        <MonthChart months={months} cur={cur} chart={chart} />
        {data && data.by_subscription.length > 0 ? (
          <div>
            {data.by_subscription.map((s) => (
              <div key={s.id} className="grid grid-cols-[minmax(0,1fr)_110px_120px] items-baseline gap-4 border-t border-line-soft py-2 text-sm">
                <span className="min-w-0">
                  <span className="block truncate">{s.name}</span>
                  <span className="block truncate text-xs text-faint">
                    {[s.category, s.first && s.last ? (s.first === s.last ? shortDate(s.first) : `${shortDate(s.first)} – ${shortDate(s.last)}`) : null, s.start_estimated ? "start date estimated" : null].filter(Boolean).join(" · ")}
                  </span>
                </span>
                <span className="text-right text-xs text-muted tabular">{plural(s.payments, "payment")}</span>
                <span className="text-right tabular">
                  {money(s.spent, s.currency)}
                  {s.planned > 0 && <span className="block text-xs text-faint">+ {money(s.planned, s.currency)}</span>}
                </span>
              </div>
            ))}
          </div>
        ) : (
          data && <p className="text-sm text-muted">No payments in this period.</p>
        )}
        {data && data.by_category.length > 1 && (
          <div>
            <div className="mb-2 text-xs font-medium text-muted">By category</div>
            <div className="space-y-2">
              {[...data.by_category]
                .map((c) => ({ ...c, size: c.total?.spent ?? c.amounts.reduce((a, b) => a + b.spent, 0) }))
                .sort((a, b) => b.size - a.size)
                .map((c, i, all) => (
                  <div key={c.category}>
                    <div className="mb-1 flex items-baseline justify-between gap-3 text-sm">
                      <span className="truncate">{c.category}</span>
                      <span className="tabular text-muted">{c.total ? money(c.total.spent, c.total.currency) : c.amounts.map((a) => money(a.spent, a.currency)).join(" + ")}</span>
                    </div>
                    <div className="h-1.5 overflow-hidden rounded-full bg-track">
                      <div className="h-full rounded-full" style={{ width: `${(c.size / Math.max(1, all[0].size)) * 100}%`, background: PALETTE[i % PALETTE.length] }} />
                    </div>
                  </div>
                ))}
            </div>
          </div>
        )}
        {data && data.unknown_start.length > 0 && (
          <div className="rounded-xl border border-line-soft p-3">
            <p className="text-xs text-orange">Not counted — the start date is unknown. Set it to include these subscriptions:</p>
            <div className="mt-2 space-y-2">
              {data.unknown_start.map((u) => (
                <SetStart key={u.id} id={u.id} name={u.name} />
              ))}
            </div>
          </div>
        )}
      </div>
    </Panel>
  );
}

/** One row of the "start date unknown" note: pick the date and it is saved at once. */
function SetStart({ id, name }: { id: string; name: string }) {
  const patch = useStore((s) => s.patch);
  const toast = useStore((s) => s.toast);
  return (
    <div className="grid grid-cols-[minmax(0,1fr)_180px] items-center gap-3 text-sm">
      <span className="truncate">{name}</span>
      <DatePicker
        placeholder="Set start date"
        value=""
        max={today()}
        onChange={async (v) => {
          if (!v) return;
          if (await patch(id, { started: v })) toast(`${name} starts ${shortDate(v)}`, "ok");
        }}
      />
    </div>
  );
}

function Figure({ label, value, sub, warn }: { label: string; value: string; sub?: string; warn?: boolean }) {
  return (
    <div className="rounded-2xl border border-line bg-surface px-5 py-4 shadow-[var(--shadow)]">
      <div className="text-xs text-muted">{label}</div>
      <div className="display mt-1 text-xl font-semibold tabular">{value}</div>
      {sub && <div className={clsx("mt-0.5 text-xs", warn ? "text-orange" : "text-faint")}>{sub}</div>}
    </div>
  );
}

function CategoryChart({ summary }: { summary: SubSummary }) {
  // One bar per category in its main currency; categories with mixed currencies list each.
  const rows = summary.by_category.flatMap((c) => c.amounts.map((a) => ({ category: c.category, ...a })));
  const max = Math.max(1, ...rows.map((r) => r.monthly));
  rows.sort((a, b) => b.monthly - a.monthly);
  return (
    <Panel title="Monthly by category">
      <div className="space-y-2.5 px-5 pb-5">
        {rows.map((r, i) => (
          <div key={r.category + r.currency}>
            <div className="mb-1 flex items-baseline justify-between text-sm">
              <span className="truncate">{r.category}</span>
              <span className="tabular text-muted">{money(r.monthly, r.currency)}</span>
            </div>
            <div className="h-2 overflow-hidden rounded-full bg-track">
              <motion.div
                className="h-full rounded-full"
                style={{ background: PALETTE[i % PALETTE.length] }}
                initial={{ width: 0 }}
                animate={{ width: `${(r.monthly / max) * 100}%` }}
                transition={{ type: "spring", stiffness: 120, damping: 20, delay: 0.1 + i * 0.05 }}
              />
            </div>
          </div>
        ))}
      </div>
    </Panel>
  );
}

function SubEditor({ rec, onClose }: { rec: RecordT | "new" | null; onClose: () => void }) {
  const createRecord = useStore((s) => s.createRecord);
  const patch = useStore((s) => s.patch);
  const reload = useStore((s) => s.reload);
  const toast = useStore((s) => s.toast);
  const projects = useRecords("project");
  const anonName = useAnon().name;
  const isNew = rec === "new";
  const r = rec && rec !== "new" ? rec : undefined;
  const [f, setF] = useState<Record<string, string>>({});
  useEffect(() => {
    if (!rec) return;
    setF({
      name: str(r, "name"),
      provider: str(r, "provider"),
      price: r ? String(num(r, "price")) : "",
      currency: str(r, "currency") || "USD",
      billing_period: str(r, "billing_period") || "monthly",
      billing_interval_days: str(r, "billing_interval_days"),
      next_payment: str(r, "next_payment").slice(0, 10),
      // A new subscription starts today; an existing one keeps whatever its file says.
      started: r ? str(r, "started").slice(0, 10) : today(),
      cancelled_on: str(r, "cancelled_on").slice(0, 10),
      status: str(r, "status") || "active",
      category: str(r, "category"),
      project: list(r, "projects")[0] ?? "",
    });
  }, [rec]); // eslint-disable-line
  const set = (k: string) => (v: string) => setF((x) => ({ ...x, [k]: v }));
  // Paused periods as they are in the file; rows without a start date are dropped on save.
  const readPauses = () => (Array.isArray(r?.fm.pauses) ? (r!.fm.pauses as { from?: string; to?: string }[]) : []).map((p) => ({ from: String(p.from ?? "").slice(0, 10), to: String(p.to ?? "").slice(0, 10) }));
  const [pauses, setPauses] = useState<{ from: string; to: string }[]>([]);
  useEffect(() => {
    if (rec) setPauses(readPauses());
  }, [rec]); // eslint-disable-line

  const save = async () => {
    const price = Number(f.price);
    if (!f.name?.trim() || !Number.isFinite(price)) return;
    const fields: Record<string, unknown> = {
      name: f.name.trim(),
      provider: f.provider || null,
      price,
      currency: (f.currency || "USD").toUpperCase(),
      billing_period: f.billing_period,
      billing_interval_days: f.billing_period === "custom" && f.billing_interval_days ? Number(f.billing_interval_days) : null,
      next_payment: f.next_payment || null,
      status: f.status,
      category: f.category || null,
      projects: f.project ? [f.project] : null,
    };
    // Dates are sent only when they were edited here: otherwise the app keeps them itself
    // (cancelling stamps the cancellation date, reactivating removes it; pausing opens a period).
    const kept = pauses.filter((p) => p.from).map((p) => (p.to ? { from: p.from, to: p.to } : { from: p.from }));
    const before = readPauses().map((p) => (p.to ? { from: p.from, to: p.to } : { from: p.from }));
    if (JSON.stringify(kept) !== JSON.stringify(before)) fields.pauses = kept.length ? kept : null;
    if (isNew) {
      if (f.started) fields.started = f.started;
      if (f.cancelled_on) fields.cancelled_on = f.cancelled_on;
      const created = await createRecord("subscription", fields);
      if (!created) return;
      toast(`Added ${title(created)}`, "ok");
    } else if (r) {
      if (f.started !== str(r, "started").slice(0, 10)) fields.started = f.started || null;
      if (f.cancelled_on !== str(r, "cancelled_on").slice(0, 10)) fields.cancelled_on = f.cancelled_on || null;
      // Price history is appended by the app when the price changes.
      const saved = await patch(r.id, fields);
      if (!saved) return;
      toast("Subscription saved", "ok");
    }
    onClose();
  };

  return (
    <Modal open={!!rec} onClose={onClose} title={isNew ? "Add subscription" : `Edit ${f.name ?? ""}`} width={560}>
      <form
        className="space-y-4 p-5"
        onSubmit={(e) => {
          e.preventDefault();
          save();
        }}
      >
        <div className="grid grid-cols-2 gap-3">
          <div>
            <Label>Name</Label>
            <input autoFocus className="field" value={f.name ?? ""} onChange={(e) => set("name")(e.target.value)} placeholder="Service name" />
          </div>
          <div>
            <Label>Provider</Label>
            <input className="field" value={f.provider ?? ""} onChange={(e) => set("provider")(e.target.value)} placeholder="Company" />
          </div>
        </div>
        <div className="grid grid-cols-[1fr_100px_1fr] gap-3">
          <div>
            <Label>Price</Label>
            <input className="field tabular" inputMode="decimal" value={f.price ?? ""} onChange={(e) => set("price")(e.target.value.replace(",", "."))} placeholder="20" />
          </div>
          <div>
            <Label>Currency</Label>
            <input className="field uppercase" maxLength={3} value={f.currency ?? ""} onChange={(e) => set("currency")(e.target.value)} />
          </div>
          <div>
            <Label>Billing</Label>
            <Select value={f.billing_period ?? "monthly"} onChange={set("billing_period")} options={BILLING.map((b) => ({ value: b, label: b }))} />
          </div>
        </div>
        {f.billing_period === "custom" && (
          <div>
            <Label>Every N days</Label>
            <input className="field" value={f.billing_interval_days ?? ""} onChange={(e) => set("billing_interval_days")(e.target.value)} />
          </div>
        )}
        <div className="grid grid-cols-3 gap-3">
          <div>
            <Label>Next payment</Label>
            <DatePicker clearable value={f.next_payment ?? ""} onChange={set("next_payment")} />
          </div>
          <div>
            <Label>Category</Label>
            <input className="field" value={f.category ?? ""} onChange={(e) => set("category")(e.target.value)} placeholder="AI, Hosting…" />
          </div>
          <div>
            <Label>Status</Label>
            <Select value={f.status ?? "active"} onChange={set("status")} options={SUB_STATUSES.map((s) => ({ value: s, label: statusLabel[s], color: statusColor[s] }))} />
          </div>
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <Label hint={!isNew && !f.started ? "needed for spending reports" : undefined}>Start date</Label>
            <DatePicker clearable value={f.started ?? ""} max={f.cancelled_on || undefined} onChange={set("started")} />
          </div>
          <div>
            <Label hint={f.status === "cancelled" && !f.cancelled_on ? "today if left empty" : "optional"}>Cancellation date</Label>
            <DatePicker clearable value={f.cancelled_on ?? ""} min={f.started || undefined} onChange={set("cancelled_on")} />
          </div>
        </div>
        <div>
          <Label hint="no payments are counted inside these periods">Paused periods</Label>
          <div className="space-y-2">
            {pauses.map((p, i) => (
              <div key={i} className="grid grid-cols-[1fr_1fr_auto] items-center gap-2">
                <DatePicker placeholder="From" value={p.from} max={p.to || undefined} onChange={(v) => setPauses((x) => x.map((y, j) => (j === i ? { ...y, from: v } : y)))} />
                <DatePicker clearable placeholder="Still paused" value={p.to} min={p.from || undefined} onChange={(v) => setPauses((x) => x.map((y, j) => (j === i ? { ...y, to: v } : y)))} />
                <IconButton type="button" label="Remove this period" onClick={() => setPauses((x) => x.filter((_, j) => j !== i))}>
                  <X size={14} />
                </IconButton>
              </div>
            ))}
            <Button type="button" size="sm" variant="ghost" icon={<Plus size={13} />} onClick={() => setPauses((x) => [...x, { from: "", to: "" }])}>
              Add a paused period
            </Button>
          </div>
        </div>
        <div>
          <Label hint="optional">Used by project</Label>
          <Select value={f.project ?? ""} onChange={set("project")} options={[{ value: "", label: "Not tied to a project" }, ...projects.map((p) => ({ value: p.id, label: anonName(p) }))]} />
        </div>
        {r && Array.isArray(r.fm.price_history) && (r.fm.price_history as unknown[]).length > 0 && (
          <div className="text-xs text-muted">
            Price history:{" "}
            {(r.fm.price_history as { date: string; price: number; previous?: number }[]).map((h) => `${h.date}: ${h.previous ?? "?"} → ${h.price}`).join(" · ")}
          </div>
        )}
        <div className="flex items-center gap-2 pt-1">
          {r && (
            <Button
              type="button"
              variant="danger"
              icon={<Trash2 size={14} />}
              onClick={async () => {
                try {
                  await api.remove(r.id);
                  await reload();
                  toast("Subscription moved to Archive/Deleted", "ok");
                  onClose();
                } catch (e) {
                  toast(errorText(e), "error");
                }
              }}
            >
              Delete
            </Button>
          )}
          <div className="ml-auto flex gap-2">
            <Button type="button" variant="ghost" onClick={onClose}>
              Cancel
            </Button>
            <Button type="submit" variant="primary" disabled={!f.name?.trim() || !f.price}>
              {isNew ? "Add subscription" : "Save changes"}
            </Button>
          </div>
        </div>
      </form>
    </Modal>
  );
}

/** One entry of `exchange_rate_history` in workspace.md. */
interface RateChange {
  date: string;
  currency: string;
  rate: number;
  previous: number;
}

/** Rate text without float noise, e.g. 33.97 rather than 33.969999999. */
const tidy = (n: number) => String(Number(n.toPrecision(8)));

/**
 * Exchange rates are typed the way they are usually quoted — "1 USD = 33.97 THB" — and stored in
 * workspace.md as the value of one unit of that currency in the base currency (1 / 33.97).
 */
function RatesEditor({ open, onClose }: { open: boolean; onClose: () => void }) {
  const config = useStore((s) => s.snap?.config);
  const reload = useStore((s) => s.reload);
  const toast = useStore((s) => s.toast);
  const [base, setBase] = useState("USD");
  const [show, setShow] = useState("USD");
  // `was` / `stored`: the text and exact value loaded from the file. A row left untouched is
  // saved back exactly as stored, so rounding never looks like a rate change.
  const [rows, setRows] = useState<{ cur: string; rate: string; was?: string; stored?: number }[]>([]);
  const [history, setHistory] = useState<RateChange[]>([]);
  const [historyEdited, setHistoryEdited] = useState(false);
  useEffect(() => {
    if (!open) return;
    const b = String(config?.base_currency ?? "USD").toUpperCase();
    setBase(b);
    setShow(String(config?.display_currency ?? b).toUpperCase());
    const r = (config?.exchange_rates as Record<string, number> | undefined) ?? {};
    setRows([
      ...Object.entries(r).map(([cur, v]) => {
        const text = Number(v) > 0 ? tidy(1 / Number(v)) : "";
        return { cur, rate: text, was: text, stored: Number(v) };
      }),
      { cur: "", rate: "" },
    ]);
    setHistory(Array.isArray(config?.exchange_rate_history) ? (config!.exchange_rate_history as RateChange[]) : []);
    setHistoryEdited(false);
  }, [open]); // eslint-disable-line
  const baseCode = base.trim().toUpperCase() || "USD";
  const valid = rows
    .map((r) => ({ cur: r.cur.trim().toUpperCase(), n: Number(r.rate), value: r.stored && r.rate === r.was ? r.stored : 1 / Number(r.rate) }))
    .filter((r) => r.cur && r.cur !== baseCode && r.n > 0);
  const choices = [baseCode, ...valid.map((r) => r.cur).filter((c, i, all) => all.indexOf(c) === i)];
  const shown = choices.includes(show) ? show : baseCode;
  const save = async () => {
    const rates: Record<string, number> = {};
    for (const r of valid) rates[r.cur] = r.value;
    try {
      const changes: Record<string, unknown> = { base_currency: baseCode, exchange_rates: rates, display_currency: shown === baseCode ? null : shown };
      // Sent only when an entry was removed here; otherwise the app keeps the history itself.
      if (historyEdited) changes.exchange_rate_history = history.length ? history : null;
      await api.updateConfig(changes);
      await reload();
      toast(`Exchange rates saved — totals are shown in ${shown}`, "ok");
      onClose();
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  return (
    <Modal open={open} onClose={onClose} title="Exchange rates" width={460}>
      <div className="space-y-4 p-5">
        <p className="text-sm text-muted">
          Rates you type here work offline. They are used to add up subscriptions in different currencies and to show totals in the currency you choose below.
        </p>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <Label>Base currency</Label>
            <input className="field uppercase" maxLength={3} value={base} onChange={(e) => setBase(e.target.value)} />
          </div>
          <div>
            <Label>Show totals in</Label>
            <Select value={shown} onChange={setShow} options={choices.map((c) => ({ value: c, label: c }))} />
          </div>
        </div>
        <div className="space-y-2">
          <Label>Rates</Label>
          {rows.map((r, i) => {
            const n = Number(r.rate);
            const code = r.cur.trim().toUpperCase();
            return (
              <div key={i}>
                <div className="grid grid-cols-[auto_1fr_90px] items-center gap-2">
                  <span className="text-sm tabular text-muted">1 {baseCode} =</span>
                  <input className="field tabular" inputMode="decimal" placeholder="33.97" value={r.rate} onChange={(e) => setRows((x) => x.map((y, j) => (j === i ? { ...y, rate: e.target.value.replace(",", ".") } : y)))} />
                  <input
                    className="field uppercase"
                    maxLength={3}
                    placeholder="EUR"
                    value={r.cur}
                    onChange={(e) =>
                      setRows((x) => {
                        const next = [...x];
                        next[i] = { ...next[i], cur: e.target.value };
                        if (i === next.length - 1 && e.target.value) next.push({ cur: "", rate: "" });
                        return next;
                      })
                    }
                  />
                </div>
                {code && n > 0 && code !== baseCode && (
                  <div className="mt-1 text-2xs text-faint tabular">
                    1 {code} = {tidy(1 / n)} {baseCode}
                  </div>
                )}
                {code === baseCode && <div className="mt-1 text-2xs text-orange">This is the base currency — it needs no rate.</div>}
              </div>
            );
          })}
        </div>
        {history.length > 0 && (
          <div>
            <Label hint="payments before each date use the earlier rate">Earlier rates</Label>
            <div className="space-y-1">
              {history.map((h, i) => (
                <div key={i} className="flex items-center gap-2 text-xs text-muted tabular">
                  <span className="flex-1">
                    Before {shortDate(h.date)}: 1 {baseCode} = {h.previous > 0 ? tidy(1 / h.previous) : "?"} {h.currency}
                  </span>
                  <IconButton
                    type="button"
                    label="Forget this earlier rate"
                    className="size-6"
                    onClick={() => {
                      setHistory((x) => x.filter((_, j) => j !== i));
                      setHistoryEdited(true);
                    }}
                  >
                    <X size={13} />
                  </IconButton>
                </div>
              ))}
            </div>
          </div>
        )}
        <div className="flex justify-end gap-2">
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" onClick={save}>
            Save rates
          </Button>
        </div>
      </div>
    </Modal>
  );
}
