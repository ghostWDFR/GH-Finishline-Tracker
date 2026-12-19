import { AnimatePresence, motion } from "motion/react";
import clsx from "clsx";
import { AlertCircle, Eye, PenLine, ScrollText } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, errorText, type LogDay, type LogEntry } from "../lib/api";
import { anonCls, useAnon } from "../lib/anon";
import { today, withNum } from "../lib/meta";
import { useStore } from "../lib/store";
import { Button, Chip, Drawer, Panel, Segmented, Select, Spinner } from "./ui";
import { LOCALE, lazy, plural, tr, tx } from "../lib/i18n";

/** "Today", "Yesterday" or "Mon, Dec 7". */
function dayLabel(date: string) {
  const t = today();
  const y = new Date(Date.now() - 86_400_000);
  const yesterday = `${y.getFullYear()}-${String(y.getMonth() + 1).padStart(2, "0")}-${String(y.getDate()).padStart(2, "0")}`;
  if (date === t) return tr("Today");
  if (date === yesterday) return tr("Yesterday");
  const d = new Date(`${date}T00:00:00`);
  return withNum(d.toLocaleDateString(LOCALE, { weekday: "short", month: "short", day: "numeric", year: date.slice(0, 4) === t.slice(0, 4) ? undefined : "numeric" }), date);
}

const transportLabel: Record<string, string> = lazy({ http: "HTTP", stdio: "STDIO", cli: "Command line", "cli-app": "Command line, through the program", rules: "Rules" });

/** The days of the workspace's agent log; refreshed when an agent calls a tool. */
function useLogDays() {
  const [days, setDays] = useState<LogDay[] | null>(null);
  const latest = useStore((s) => s.activity[0]?.time);
  const reload = useCallback(() => {
    api.agentLogDays().then(setDays).catch(() => setDays([]));
  }, []);
  useEffect(reload, [reload, latest]);
  return { days, reload };
}

/** The "Agent logs" panel of the Agents page: the latest days, each opens its log. */
export function AgentLogsPanel() {
  const { days, reload } = useLogDays();
  const [open, setOpen] = useState<string | null>(null);
  const recent = (days ?? []).slice(0, 5);
  return (
    <>
      <Panel
        title={
          <span className="flex items-center gap-2">
            <ScrollText size={14} className="text-muted" />{" "}{tr("Agent logs")}
          </span>
        }
        action={
          days && days.length > 0 ? (
            <Button size="sm" variant="ghost" onClick={() => setOpen(days[0].date)}>
              {tr("Open logs")}
            </Button>
          ) : undefined
        }
      >
        <div className="px-2 pb-2">
          {days === null ? (
            <div className="px-3 pb-3">
              <Spinner />
            </div>
          ) : recent.length === 0 ? (
            <p className="px-3 pb-3 text-sm text-faint">{tr("Every tool call of an agent is written to the workspace, one file per day in Logs/Agents. The days appear here.")}</p>
          ) : (
            <ul>
              {recent.map((d) => (
                <li key={d.date}>
                  <button onClick={() => setOpen(d.date)} className="flex w-full items-center gap-3 rounded-lg px-3 py-1.5 text-left hover:bg-hover/60">
                    <span className="w-24 shrink-0 text-sm text-text">{dayLabel(d.date)}</span>
                    <span className="min-w-0 flex-1 truncate text-xs text-muted">{d.agents.join(", ")}</span>
                    <span className="shrink-0 text-2xs tabular text-faint">
                      {plural(d.calls, "call")}
                      {d.writes > 0 && <span className="text-accent"> · {plural(d.writes, "change")}</span>}
                      {d.errors > 0 && <span className="text-p1"> · {plural(d.errors, "error")}</span>}
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </Panel>
      <LogDrawer date={open} days={days ?? []} onDate={setOpen} onClose={() => setOpen(null)} onLoaded={reload} />
    </>
  );
}

type Show = "all" | "changes";

/** One day of the log: who called what, and what changed in the workspace. */
function LogDrawer({ date, days, onDate, onClose, onLoaded }: { date: string | null; days: LogDay[]; onDate: (d: string) => void; onClose: () => void; onLoaded: () => void }) {
  const [entries, setEntries] = useState<LogEntry[] | null>(null);
  const [error, setError] = useState("");
  const [agent, setAgent] = useState("all");
  // One piece of work: the label of a claim, or its key when it has none.
  const [work, setWork] = useState("all");
  const [show, setShow] = useState<Show>("all");
  const latest = useStore((s) => s.activity[0]?.time);
  const anon = useAnon();

  useEffect(() => {
    if (!date) return;
    let live = true;
    api
      .agentLogDay(date)
      .then((e) => live && (setEntries(e), setError("")))
      .catch((e) => live && (setEntries([]), setError(errorText(e))));
    return () => {
      live = false;
    };
  }, [date, latest]);
  useEffect(() => {
    if (date) onLoaded();
  }, [date, onLoaded]);
  useEffect(() => (setAgent("all"), setWork("all")), [date]);

  const agents = useMemo(() => [...new Set((entries ?? []).map((e) => e.agent))], [entries]);
  const works = useMemo(() => [...new Set((entries ?? []).map(workOf).filter((w): w is string => !!w))], [entries]);
  // Newest first, like Live activity.
  const shown = useMemo(
    () => (entries ?? []).filter((e) => (agent === "all" || e.agent === agent) && (work === "all" || workOf(e) === work) && (show === "all" || (e.write && e.ok))).reverse(),
    [entries, agent, work, show],
  );

  return (
    <Drawer open={!!date} onClose={onClose} width={680}>
      <div className="flex items-center gap-3 border-b border-line-soft px-5 py-4">
        <ScrollText size={16} className="text-muted" />
        <h2 className="display text-md font-semibold">{tr("Agent log")}</h2>
        <span className="ml-auto text-xs text-faint">Logs/Agents/{date}.jsonl</span>
      </div>
      <div className="flex flex-wrap items-center gap-2 px-5 py-3">
        <Select
          value={date ?? ""}
          onChange={onDate}
          className="!h-8 !w-48"
          options={days.map((d) => ({ value: d.date, label: dayLabel(d.date), hint: d.calls }))}
        />
        <Select
          value={agent}
          onChange={setAgent}
          className="!h-8 !w-40"
          options={[{ value: "all", label: tr("All agents") }, ...agents.map((a) => ({ value: a, label: a }))]}
        />
        {works.length > 0 && (
          <Select
            value={work}
            onChange={setWork}
            className="!h-8 !w-40"
            options={[{ value: "all", label: tr("All claims") }, ...works.map((w) => ({ value: w, label: w }))]}
          />
        )}
        <Segmented
          value={show}
          onChange={setShow}
          options={[
            { value: "all", label: tr("All calls") },
            { value: "changes", label: tr("Changes only") },
          ]}
        />
        <span className="ml-auto text-xs tabular text-faint">{plural(shown.length, "call")}</span>
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-3 pb-4">
        {entries === null ? (
          <div className="px-3 py-4">
            <Spinner />
          </div>
        ) : error ? (
          <p className="px-3 py-4 text-sm text-p1">{tx("The log could not be read: {error}", { error })}</p>
        ) : shown.length === 0 ? (
          <p className="px-3 py-4 text-sm text-faint">{entries.length === 0 ? tr("Nothing was logged on this day.") : tr("No calls match the filter.")}</p>
        ) : (
          <ul className="space-y-0.5">
            <AnimatePresence initial={false}>
              {shown.map((e, i) => (
                <motion.li
                  key={`${e.time}-${e.tool}-${shown.length - i}`}
                  initial={{ opacity: 0 }}
                  animate={{ opacity: 1 }}
                  transition={{ duration: 0.15 }}
                  className={clsx("rounded-lg px-3 py-2 hover:bg-hover/40", anonCls(anon.logText(JSON.stringify(e))))}
                >
                  <LogLine e={e} />
                </motion.li>
              ))}
            </AnimatePresence>
          </ul>
        )}
      </div>
    </Drawer>
  );
}

/** The piece of work a call belongs to: the label of its claim, or the key of a claim without one. */
const workOf = (e: LogEntry) => e.label || e.claim || "";

/**
 * The full name a command was run under (`FINISHLINE_AGENT`, e.g. `claude/backend-1`), when it
 * says more than the short agent name. The names MCP clients give themselves stay in the tooltip.
 */
const fullName = (e: LogEntry) =>
  e.transport.startsWith("cli") && e.client && e.client.toLowerCase() !== e.agent.toLowerCase() && !GUESSED_CLIENTS.includes(e.client) ? e.client : "";
/** What the command line writes when it recognised the agent by its environment, not by a name it was given. */
const GUESSED_CLIENTS = ["claude-code", "codex"];

function LogLine({ e }: { e: LogEntry }) {
  const args = Object.entries(e.args ?? {}).filter(([k]) => k !== "claim");
  return (
    <div className="flex items-start gap-2.5">
      <span className="mt-0.5 shrink-0">
        {!e.ok ? <AlertCircle size={13} className="text-p1" /> : e.write ? <PenLine size={13} className="text-accent" /> : <Eye size={13} className="text-faint" />}
      </span>
      <div className="min-w-0 flex-1">
        <div className="flex items-center gap-2">
          <span className={clsx("font-mono text-xs", e.ok ? "text-text" : "text-p1")}>{e.tool}</span>
          <Chip>{e.agent}</Chip>
          {fullName(e) && <span className="font-mono text-2xs text-muted">{fullName(e)}</span>}
          {workOf(e) && (
            <span className="rounded bg-raised px-1.5 py-px font-mono text-2xs text-muted" data-tip={e.claim ? tr("Claim key: {key}", { key: e.claim }) : undefined}>
              {workOf(e)}
            </span>
          )}
          <span className="text-2xs text-faint" data-tip={e.client ? tr("Client: {client}", { client: e.client }) : undefined}>
            {transportLabel[e.transport] ?? e.transport}
          </span>
          <span className="ml-auto text-2xs tabular text-faint">{e.time.slice(11, 19)}</span>
        </div>
        {args.length > 0 && (
          <p className="mt-0.5 break-words font-mono text-2xs text-faint">
            {args.map(([k, v]) => `${k}=${typeof v === "string" ? v : JSON.stringify(v)}`).join("  ")}
          </p>
        )}
        {e.changes?.map((c, i) => (
          <p key={i} className="mt-0.5 text-xs text-accent">
            {c}
          </p>
        ))}
        {e.error && <p className="mt-0.5 text-xs text-p1">{e.error}</p>}
      </div>
    </div>
  );
}
