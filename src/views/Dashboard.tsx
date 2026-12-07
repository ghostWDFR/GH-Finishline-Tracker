import { motion } from "motion/react";
import clsx from "clsx";
import { AlertTriangle, ArrowUpRight, Bot, CalendarClock, GitCommitHorizontal, Sparkles } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api, type RecordT, type SubSummary } from "../lib/api";
import {
  complexityColor,
  daysBetween,
  effortLabel,
  isOpenTask,
  isOverdue,
  money,
  num,
  priorityColor,
  priorityLabel,
  projectPriorityLabel,
  projectRepos,
  repoLabel,
  relDay,
  sortProjects,
  statusLabel,
  str,
  taskRank,
  title,
  today,
  LOCALE, plural } from "../lib/meta";
import { useRepoStatus } from "../lib/repos";
import { anonCls, useAnon } from "../lib/anon";
import { useRecords, useStore } from "../lib/store";
import { Chip, Dot, Empty, Panel } from "../components/ui";

export function Dashboard() {
  const projects = useRecords("project");
  const tasks = useRecords("task");
  const reports = useRecords("report");
  const snap = useStore((s) => s.snap);
  const [subs, setSubs] = useState<SubSummary | null>(null);

  useEffect(() => {
    api.subSummary().then(setSubs).catch(() => setSubs(null));
  }, [snap]);

  const inPlay = useMemo(
    () => sortProjects(projects.filter((p) => !["done", "archived", "abandoned"].includes(str(p, "status")))),
    [projects],
  );
  const open = useMemo(() => tasks.filter(isOpenTask), [tasks]);
  const overdue = open.filter(isOverdue);
  const dueToday = open.filter((t) => str(t, "due").slice(0, 10) === today());
  const blocked = open.filter((t) => str(t, "status") === "blocked");

  const dateLine = new Date().toLocaleDateString(LOCALE, { weekday: "long", month: "long", day: "numeric" });
  const summary = [
    dueToday.length ? `${dueToday.length} due today` : null,
    overdue.length ? `${overdue.length} overdue` : null,
    blocked.length ? `${blocked.length} blocked` : null,
  ].filter(Boolean);

  return (
    <div className="h-full overflow-y-auto">
      <header className="px-8 pt-7 pb-2">
        <div className="text-sm text-muted">{dateLine}</div>
        <h1 className="display mt-0.5 text-xl font-semibold">
          {summary.length ? summary.join(", ") : open.length ? `${plural(open.length, "open task")}, nothing urgent` : "A clean slate"}
        </h1>
      </header>

      <div className="grid grid-cols-[minmax(0,1fr)_360px] gap-5 px-8 pb-10 pt-4 max-[1280px]:grid-cols-1">
        <div className="min-w-0 space-y-5">
          <FinishLanes projects={inPlay} tasks={tasks} />
          <PriorityWork tasks={open} projects={projects} />
        </div>
        <div className="space-y-5">
          <MoneyCard subs={subs} />
          <RepoPulse projects={inPlay} />
          <AgentFeed reports={reports} />
        </div>
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ finish lanes (signature)

function FinishLanes({ projects, tasks }: { projects: RecordT[]; tasks: RecordT[] }) {
  const go = useStore((s) => s.go);
  const wip = useStore((s) => s.snap?.config.wip_limits as Record<string, number> | undefined);
  const p1 = projects.filter((p) => str(p, "priority") === "P1").length;
  const p2 = projects.filter((p) => str(p, "priority") === "P2").length;
  const lim1 = wip?.P1 ?? 1;
  const lim2 = wip?.P2 ?? 2;
  const over = p1 > lim1 || p2 > lim2;

  return (
    <Panel className="overflow-hidden">
      <div className="flex items-end justify-between px-6 pt-5">
        <div>
          <h2 className="display text-lg font-semibold">Distance to the finish line</h2>
          <p className="mt-0.5 text-sm text-muted">Each lane is a project. The marker is its progress toward the defined finish line.</p>
        </div>
        <div className={clsx("flex items-center gap-3 text-xs tabular", over ? "text-p1" : "text-muted")}>
          {over && <AlertTriangle size={14} />}
          <span>
            P1 {p1}/{lim1}
          </span>
          <span>
            P2 {p2}/{lim2}
          </span>
        </div>
      </div>

      {projects.length === 0 ? (
        <Empty title="No projects in play" action={<button className="text-sm text-accent" onClick={() => go({ view: "projects" })}>Create a project</button>}>
          Add a project and set its progress, effort and finish line to see how close it is to done.
        </Empty>
      ) : (
        <div className="relative mt-4 pb-3">
          {/* Quarter guides */}
          <div className="pointer-events-none absolute inset-y-0 left-[248px] right-[176px]">
            {[25, 50, 75].map((q) => (
              <div key={q} className="absolute inset-y-0 border-l border-dashed border-line-soft" style={{ left: `${q}%` }}>
                <span className="absolute -top-0.5 -translate-x-1/2 text-[10px] tabular text-faint">{q}</span>
              </div>
            ))}
          </div>
          {projects.map((p, i) => (
            <Lane key={p.id} p={p} i={i} openTasks={tasks.filter((t) => t.project === p.id && isOpenTask(t)).length} />
          ))}
        </div>
      )}
    </Panel>
  );
}

function Lane({ p, i, openTasks }: { p: RecordT; i: number; openTasks: number }) {
  const go = useStore((s) => s.go);
  const prio = str(p, "priority") || "P3";
  const color = priorityColor[prio] ?? "var(--faint)";
  const progress = Math.max(0, Math.min(100, num(p, "progress")));
  const status = str(p, "status") || "active";
  const muted = status === "paused" || prio === "P4";
  const score = (p.computed.finish_score as number) ?? 0;
  const effort = str(p, "remaining_effort") || "unknown";
  const cx = str(p, "complexity") || "unknown";
  const next = str(p, "next_action");
  const delay = 0.12 + i * 0.07;
  const hide = useAnon().hidden(p.id);

  return (
    <motion.button
      initial={{ opacity: 0, x: -8 }}
      animate={{ opacity: 1, x: 0 }}
      transition={{ delay: i * 0.05, duration: 0.3, ease: [0.22, 1, 0.36, 1] }}
      onClick={() => go({ view: "project", id: p.id })}
      className={clsx("group grid w-full grid-cols-[248px_minmax(0,1fr)_176px] items-center px-6 py-2.5 text-left transition-colors hover:bg-hover/50", muted && "opacity-55", anonCls(hide))}
    >
      <div className="min-w-0 pr-5">
        <div className="flex items-center gap-2">
          <span className="rounded px-1 text-[10.5px] font-bold tabular" style={{ color, background: `color-mix(in oklab, ${color} 15%, transparent)` }} title={projectPriorityLabel[prio]}>
            {prio}
          </span>
          <span className="display truncate text-[15px] font-semibold">{title(p)}</span>
          {status !== "active" && <span className="text-xs text-faint">{statusLabel[status] ?? status}</span>}
          {(status === "blocked" || str(p, "blockers")) && (
            <span title={hide ? undefined : str(p, "blockers") || "Blocked"} className="flex shrink-0 items-center gap-1 text-[10.5px] text-p1">
              <AlertTriangle size={11} />
              blocker
            </span>
          )}
        </div>
        <div className="mt-0.5 truncate text-xs text-muted" title={hide ? undefined : next}>
          {next ? next : <span className="text-faint">No next action set</span>}
        </div>
      </div>

      {/* Track */}
      <div className="relative h-8">
        <div className="absolute inset-x-0 top-1/2 h-[3px] -translate-y-1/2 rounded-full bg-track" />
        <motion.div
          className="absolute left-0 top-1/2 h-[3px] -translate-y-1/2 rounded-full"
          style={{ background: `linear-gradient(90deg, color-mix(in oklab, ${color} 10%, transparent), ${color})` }}
          initial={{ width: 0 }}
          animate={{ width: `${progress}%` }}
          transition={{ type: "spring", stiffness: 70, damping: 18, delay }}
        />
        {/* The finish flag is drawn before the marker, so a marker that reaches it stays on top. */}
        <div className="checker absolute right-0 top-1/2 h-6 w-[6px] -translate-y-1/2 rounded-[1px]" />
        <motion.div
          className="absolute top-1/2 -translate-x-1/2 -translate-y-1/2"
          initial={{ left: "0%" }}
          animate={{ left: `${progress}%` }}
          transition={{ type: "spring", stiffness: 70, damping: 18, delay }}
        >
          <div
            className="grid h-5 min-w-9 place-items-center rounded-full border-2 px-1.5 text-[10.5px] font-bold tabular shadow-md transition-transform group-hover:scale-110"
            style={{ borderColor: color, background: "var(--surface)", color }}
          >
            {progress}
          </div>
        </motion.div>
      </div>

      <div className="flex items-center justify-end gap-3 pl-5 text-xs">
        <div className="text-right">
          <div className="tabular text-[15px] font-semibold" title="finish_score: higher = closer to a valuable finish">
            {score.toFixed(2)}
          </div>
          <div className="text-faint">score</div>
        </div>
        <div className="w-[84px] text-right" title={openTasks ? plural(openTasks, "open task") : "No open tasks"}>
          <div className="text-text">{effort === "unknown" ? "effort ?" : effortLabel[effort]}</div>
          <div className="flex items-center justify-end gap-1 text-faint">
            <span className="size-1.5 rounded-full" style={{ background: complexityColor[cx] }} />
            {cx === "unknown" ? "complexity ?" : cx}
          </div>
        </div>
      </div>
    </motion.button>
  );
}

// ------------------------------------------------------------------ priority work

function PriorityWork({ tasks, projects }: { tasks: RecordT[]; projects: RecordT[] }) {
  const edit = useStore((s) => s.edit);
  const go = useStore((s) => s.go);
  const byId = useMemo(() => new Map(projects.map((p) => [p.id, p])), [projects]);
  const anon = useAnon();
  const projectRank = (t: RecordT) => {
    const p = t.project ? byId.get(t.project) : undefined;
    return ["P1", "P2", "P3", "P4"].indexOf(str(p, "priority")) + 1 || 5;
  };
  const ranked = useMemo(() => {
    const score = (t: RecordT) => (isOverdue(t) ? -10 : 0) + (str(t, "status") === "in_progress" ? -2 : 0) + taskRank(t) * 2 + projectRank(t);
    return [...tasks].filter((t) => str(t, "status") !== "backlog").sort((a, b) => score(a) - score(b)).slice(0, 9);
  }, [tasks, byId]); // eslint-disable-line

  return (
    <Panel title="Work that moves the finish line" action={<button className="text-xs text-muted hover:text-text" onClick={() => go({ view: "tasks" })}>All tasks</button>}>
      {ranked.length === 0 ? (
        <p className="px-5 pb-5 text-sm text-muted">No open tasks. Add one with Ctrl N.</p>
      ) : (
        <ul className="px-2 pb-2">
          {ranked.map((t, i) => {
            const p = t.project ? byId.get(t.project) : undefined;
            const due = str(t, "due");
            const prio = str(t, "priority") || "medium";
            return (
              <motion.li key={t.id} initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ delay: 0.2 + i * 0.03 }}>
                <button onClick={() => (go({ view: "tasks" }), edit(t.id))} className={clsx("flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left hover:bg-hover", anon.cls(t.project))}>
                  <span className="h-4 w-1 shrink-0 rounded-full" style={{ background: priorityColor[prio] }} title={priorityLabel[prio]} />
                  <span className="min-w-0 flex-1 truncate text-sm">{title(t)}</span>
                  {str(t, "status") === "in_progress" && <Chip color="var(--accent)">In progress</Chip>}
                  {str(t, "status") === "blocked" && <Chip color="var(--p1)">Blocked</Chip>}
                  {p && <span className="max-w-[140px] truncate text-xs text-muted">{title(p)}</span>}
                  {due && <span className={clsx("w-20 text-right text-xs tabular", isOverdue(t) ? "text-p1" : "text-faint")}>{relDay(due)}</span>}
                </button>
              </motion.li>
            );
          })}
        </ul>
      )}
    </Panel>
  );
}

// ------------------------------------------------------------------ side cards

function MoneyCard({ subs }: { subs: SubSummary | null }) {
  const go = useStore((s) => s.go);
  const anon = useAnon();
  if (!subs) return null;
  const main = subs.total ?? (subs.by_currency[0] ? { monthly: subs.by_currency[0].monthly, yearly: subs.by_currency[0].yearly, currency: subs.by_currency[0].currency } : null);
  return (
    <Panel title="Recurring costs" action={<button className="text-xs text-muted hover:text-text" onClick={() => go({ view: "subscriptions" })}>Subscriptions</button>}>
      <div className={clsx("px-5 pb-4", anonCls(anon.section("subscriptions")))}>
        {main ? (
          <>
            <div className="flex items-baseline gap-2">
              <span className="display text-2xl font-semibold tabular leading-none">{money(main.monthly, main.currency)}</span>
              <span className="text-sm text-muted">per month</span>
            </div>
            <div className="mt-1 text-sm text-muted tabular">{money(main.yearly, main.currency)} per year · {subs.active_count} active</div>
            {!subs.total && subs.by_currency.length > 1 && (
              <div className="mt-2 text-xs text-orange">
                Also {subs.by_currency.slice(1).map((c) => money(c.monthly, c.currency)).join(", ")} / month — add exchange rates to combine.
              </div>
            )}
          </>
        ) : (
          <p className="text-sm text-muted">No active subscriptions yet.</p>
        )}
        {subs.upcoming.length > 0 && (
          <ul className="mt-4 space-y-1.5">
            {subs.upcoming.slice(0, 4).map((u) => (
              <li key={u.id} className="flex items-center gap-2 text-sm">
                <CalendarClock size={14} className={u.days <= 3 ? "text-orange" : "text-faint"} />
                <span className="flex-1 truncate">{u.name}</span>
                <span className="tabular text-muted">{money(u.price, u.currency)}</span>
                <span className={clsx("w-20 text-right text-xs tabular", u.days <= 3 ? "text-orange" : "text-faint")}>{relDay(u.date)}</span>
              </li>
            ))}
          </ul>
        )}
      </div>
    </Panel>
  );
}

function RepoPulse({ projects }: { projects: RecordT[] }) {
  const go = useStore((s) => s.go);
  const repos = projects.flatMap((p) => projectRepos(p).map((r) => ({ p, r }))).slice(0, 8);
  const anon = useAnon();
  return (
    <Panel title="Repository pulse" action={<button className="text-xs text-muted hover:text-text" onClick={() => go({ view: "repositories" })}>Repositories</button>}>
      {repos.length === 0 ? (
        <p className="px-5 pb-5 text-sm text-muted">Link a local repository to a project to see its commits here.</p>
      ) : (
        <ul className="px-2 pb-2">
          {repos.map(({ p, r }) => (
            <PulseRow key={p.id + r} name={repoLabel(p, r)} path={r} hidden={anon.hidden(p.id)} onClick={() => go({ view: "project", id: p.id })} />
          ))}
        </ul>
      )}
    </Panel>
  );
}

function PulseRow({ name, path, onClick, hidden }: { name: string; path: string; onClick: () => void; hidden: boolean }) {
  const { status } = useRepoStatus(path);
  const last = status?.last_commit_date ?? status?.last_activity ?? "";
  const idle = last ? daysBetween(last, today()) : null;
  const stale = idle != null && idle > 30;
  const c30 = status?.commits_30d ?? 0;
  return (
    <li>
      <button onClick={onClick} className={clsx("flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left hover:bg-hover", anonCls(hidden))}>
        <GitCommitHorizontal size={15} className={stale ? "text-orange" : "text-faint"} />
        <span className="min-w-0 flex-1">
          <span className="block truncate text-sm">{name}</span>
          <span className="block truncate text-xs text-faint">{status?.last_commit?.subject ?? (status && !status.exists ? "folder not found" : " ")}</span>
        </span>
        <Spark value={c30} />
        <span className={clsx("w-20 shrink-0 whitespace-nowrap text-right text-xs tabular", stale ? "text-orange" : "text-muted")}>{last ? relDay(last) : "—"}</span>
      </button>
    </li>
  );
}

/** Tiny bar for commits in the last 30 days. */
function Spark({ value }: { value: number }) {
  const w = Math.min(40, Math.round(Math.sqrt(value) * 6));
  return (
    <span className="flex w-14 items-center justify-end gap-1.5" title={`${value} commits in 30 days`}>
      <span className="h-1 rounded-full bg-ok/70" style={{ width: w }} />
      <span className="text-2xs tabular text-faint">{value}</span>
    </span>
  );
}

function AgentFeed({ reports }: { reports: RecordT[] }) {
  const go = useStore((s) => s.go);
  const activity = useStore((s) => s.activity);
  const latest = useMemo(
    () => reports.filter((r) => str(r, "status") !== "archived").sort((a, b) => (str(b, "created") + b.mtime).localeCompare(str(a, "created") + a.mtime)).slice(0, 4),
    [reports],
  );
  const writes = activity.filter((a) => a.write && a.ok).slice(0, 3);
  const anon = useAnon();
  return (
    <Panel title="From your agents" action={<button className="text-xs text-muted hover:text-text" onClick={() => go({ view: "reports" })}>Reports</button>}>
      <div className="px-2 pb-2">
        {latest.length === 0 && writes.length === 0 && (
          <p className="px-3 pb-3 text-sm text-muted">
            Connect Claude Code or Codex in <button className="text-accent" onClick={() => go({ view: "agents" })}>Agents</button>. Their reports and changes show up here.
          </p>
        )}
        {latest.map((r) => (
          <button key={r.id} onClick={() => go({ view: "reports", id: r.id })} className={clsx("flex w-full items-start gap-3 rounded-lg px-3 py-2 text-left hover:bg-hover", anon.cls(r.project))}>
            <Sparkles size={15} className="mt-0.5 text-violet" />
            <span className="min-w-0 flex-1">
              <span className="block truncate text-sm">{title(r)}</span>
              <span className="block text-xs text-faint">
                {str(r, "author") || "agent"} · {str(r, "created") ? relDay(str(r, "created")) : ""}
              </span>
            </span>
            <ArrowUpRight size={14} className="text-faint" />
          </button>
        ))}
        {writes.map((a, i) => (
          <div key={i} className={clsx("flex items-center gap-3 px-3 py-1.5 text-xs text-muted", anonCls(anon.activity(a)))}>
            <Bot size={14} className="text-faint" />
            <span className="truncate">
              <span className="text-text">{a.tool}</span> {a.summary}
            </span>
            <Dot color="var(--ok)" />
          </div>
        ))}
      </div>
    </Panel>
  );
}
