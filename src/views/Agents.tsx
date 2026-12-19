import { anonCls, useAnon } from "../lib/anon";
import { AnimatePresence, motion } from "motion/react";
import clsx from "clsx";
import { Check, Copy, KeyRound, PenLine, Eye, ShieldCheck, Radio } from "lucide-react";
import { useEffect, useState } from "react";
import { api, errorText } from "../lib/api";
import { normRepo, projectRepos, repoLabel } from "../lib/meta";
import { useRecords, useStore } from "../lib/store";
import { AgentLogsPanel } from "../components/AgentLogs";
import { Button, Dot, Label, Modal, PageHeader, Panel, Segmented, SpaceHint, spring, useSpaceToConfirm } from "../components/ui";
import { tr, tx, type TextKey } from "../lib/i18n";

export function useCopy() {
  const [copied, setCopied] = useState<string | null>(null);
  const copy = (text: string, key = text) => {
    navigator.clipboard.writeText(text).then(() => {
      setCopied(key);
      window.setTimeout(() => setCopied((c) => (c === key ? null : c)), 1600);
    });
  };
  return { copied, copy };
}

export function CopyButton({ text, label = tr("Copy"), primary }: { text: string; label?: string; primary?: boolean }) {
  const { copied, copy } = useCopy();
  const done = copied === text;
  return (
    <Button variant={primary ? "primary" : "outline"} size={primary ? "md" : "sm"} onClick={() => copy(text)} className="min-w-[92px]">
      <AnimatePresence mode="wait" initial={false}>
        <motion.span key={done ? "ok" : "copy"} initial={{ y: 6, opacity: 0 }} animate={{ y: 0, opacity: 1 }} exit={{ y: -6, opacity: 0 }} transition={{ duration: 0.14 }} className="flex items-center gap-1.5">
          {done ? <Check size={14} /> : <Copy size={14} />}
          {done ? tr("Copied") : label}
        </motion.span>
      </AnimatePresence>
    </Button>
  );
}

/** `shown` is what is drawn when it differs from what is copied (the access token is drawn masked). */
function Snippet({ text, shown, note }: { text: string; shown?: string; note?: string }) {
  return (
    <div className="group relative">
      <pre className={clsx("whitespace-pre-wrap break-all rounded-xl border border-line bg-bg px-4 py-3 pr-28 font-mono text-[12px] leading-relaxed text-text", (shown ?? text) === text && "selectable")}>{shown ?? text}</pre>
      <div className="absolute right-2 top-2">
        <CopyButton text={text} />
      </div>
      {note && <p className="mt-1.5 text-xs text-faint">{note}</p>}
    </div>
  );
}

type Client = "claude" | "codex" | "json";

export function Agents() {
  const info = useStore((s) => s.info);
  const refreshInfo = useStore((s) => s.refreshInfo);
  const toast = useStore((s) => s.toast);
  const activity = useStore((s) => s.activity);
  const projects = useRecords("project");
  const anon = useAnon();
  const mcp = info?.mcp;
  const [client, setClient] = useState<Client>("claude");
  const [rulesFor, setRulesFor] = useState<"mcp" | "cli">("mcp");
  // STDIO needs no server, so it is offered first until the HTTP server is running.
  const [transport, setTransport] = useState<"http" | "stdio">(mcp?.running ? "http" : "stdio");
  const [askToken, setAskToken] = useState(false);
  const [port, setPort] = useState(String(mcp?.port ?? 7419));
  const [busy, setBusy] = useState(false);
  useEffect(() => setPort(String(mcp?.port ?? 7419)), [mcp?.port]);

  const url = mcp?.url ?? "http://127.0.0.1:7419/mcp";
  const exe = (mcp?.exe ?? "finishline.exe").replace(/\\/g, "/");
  const approved = info?.settings.approved_repos ?? [];
  const repos = projects.flatMap((p) => projectRepos(p).map((r) => ({ p, r })));
  const readable = repos.filter(({ r }) => approved.some((a) => normRepo(a) === normRepo(r)));

  const configure = async (enabled: boolean, p = Number(port)) => {
    setBusy(true);
    try {
      const res = await api.mcpConfigure(enabled, p);
      await refreshInfo();
      if (res.error) toast(res.error, "error");
      else toast(enabled ? tr("MCP server listening on port {port}", { port: res.port }) : tr("MCP server stopped"), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
    setBusy(false);
  };

  const newToken = async () => {
    setAskToken(false);
    setBusy(true);
    try {
      await api.mcpNewToken();
      await refreshInfo();
      toast(tr("New access token created. Update the configuration of your clients."), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
    setBusy(false);
  };
  useSpaceToConfirm(askToken, newToken);

  // The token is created when the server is started for the first time.
  const token = mcp?.token || "";
  const bearer = `Bearer ${token || "<token>"}`;
  const masked = token ? `${token.slice(0, 4)}${"•".repeat(12)}${token.slice(-4)}` : "";
  const httpNote = (text: string) => (!token ? tr("Start the server first: that creates your access token.") : !mcp?.running ? tr("{text} The server is off now: start it above.", { text }) : tr("{text} The token is drawn masked; Copy takes the whole text.", { text }));

  const snippets: Record<Client, Record<"http" | "stdio", { text: string; note: string }>> = {
    claude: {
      http: { text: `claude mcp add --transport http --scope user finishline ${url} --header "Authorization: ${bearer}"`, note: httpNote(tr("Run once in a terminal. Works while GH Finishline Tracker is open.")) },
      stdio: { text: `claude mcp add --scope user finishline -- "${exe}" --mcp-stdio`, note: tr("Claude Code starts the server itself; the app does not need to be open.") },
    },
    codex: {
      http: { text: `# ~/.codex/config.toml\n[mcp_servers.finishline]\nurl = "${url}"\nhttp_headers = { "Authorization" = "${bearer}" }`, note: httpNote(tr("Add to Codex's config.toml. Works while GH Finishline Tracker is open.")) },
      stdio: { text: `# ~/.codex/config.toml\n[mcp_servers.finishline]\ncommand = "${exe}"\nargs = ["--mcp-stdio"]`, note: tr("Codex starts the server itself; the app does not need to be open.") },
    },
    json: {
      http: { text: JSON.stringify({ mcpServers: { finishline: { type: "http", url, headers: { Authorization: bearer } } } }, null, 2), note: httpNote(tr("For .mcp.json or any client that accepts the standard JSON format.")) },
      stdio: { text: JSON.stringify({ mcpServers: { finishline: { command: exe, args: ["--mcp-stdio"] } } }, null, 2), note: tr("STDIO variant: the client launches GH Finishline Tracker in server mode.") },
    },
  };
  const sn = snippets[client][transport];

  const prompts = [
    tr("Use the finishline MCP server. Review every active project: read its repository (read-only), update progress, next_action and last_reviewed, append a log entry, then write a priority review report."),
    tr("Use finishline to find TODO/FIXME markers in my P1 project's repository and propose tasks for the important ones. Don't create duplicates."),
    tr("Use finishline: which tasks look stale or duplicated? Write a report with confirmed findings and recommendations."),
  ];

  return (
    <div className="h-full overflow-y-auto">
      <PageHeader title={tr("Agents")} subtitle={tr("Connect Claude Code, Codex or any MCP client. Agents edit workspace records and can only read the repositories you share.")} />
      <div className="grid grid-cols-[minmax(0,1fr)_380px] gap-5 px-8 pb-10 max-[1250px]:grid-cols-1">
        <div className="space-y-5">
          {/* Address */}
          <section className="relative overflow-hidden rounded-2xl border border-line bg-surface p-6 shadow-[var(--shadow)]">
            <div className="flex items-center gap-2 text-sm">
              <Dot color={mcp?.running ? "var(--ok)" : mcp?.error ? "var(--p1)" : "var(--faint)"} pulse={mcp?.running} />
              <span className={mcp?.running ? "text-ok" : "text-muted"}>{mcp?.running ? tr("HTTP server is running") : mcp?.error ? tr("HTTP server could not start") : tr("HTTP server is off")}</span>
              <span className="ml-auto text-xs text-faint">{tr("Local only · 127.0.0.1 · access token · no account, no cloud")}</span>
            </div>
            <div className="mt-4 flex items-center gap-3">
              <motion.div layout className="selectable min-w-0 flex-1 truncate rounded-xl border border-line bg-bg px-4 py-3 font-mono text-[17px] tracking-tight">
                {url}
              </motion.div>
              <CopyButton text={url} label={tr("Copy address")} primary />
            </div>
            {mcp?.error && <p className="mt-3 text-sm text-p1">{tx("{error}. Choose another port below.", { error: mcp.error })}</p>}
            {!mcp?.running && !mcp?.error && (
              <p className="mt-3 text-sm text-muted">{tr("The server starts only when you start it. A client on this computer can use STDIO instead, which needs no server; see \"Connect a client\" below.")}</p>
            )}
            {token && (
              <div className="mt-4 flex items-center gap-3">
                <KeyRound size={15} className="shrink-0 text-muted" />
                <div className="min-w-0 flex-1">
                  <div className="truncate font-mono text-sm">{masked}</div>
                  <div className="text-xs text-faint">{tr("Access token. Every request must carry it; the commands below already do.")}</div>
                </div>
                <CopyButton text={token} label={tr("Copy token")} />
                <Button size="sm" variant="ghost" disabled={busy} onClick={() => setAskToken(true)}>
                  {tr("New token")}
                </Button>
              </div>
            )}
            <div className="mt-5 flex items-end gap-3">
              <div>
                <Label>{tr("Port")}</Label>
                <input className="field !w-28 tabular" value={port} onChange={(e) => setPort(e.target.value.replace(/\D/g, ""))} />
              </div>
              <Button disabled={busy || Number(port) < 1024} onClick={() => configure(true)}>
                {mcp?.running ? tr("Restart") : tr("Start server")}
              </Button>
              {mcp?.running && (
                <Button variant="ghost" disabled={busy} onClick={() => configure(false)}>
                  {tr("Stop")}
                </Button>
              )}
            </div>
          </section>

          {/* Connect */}
          <Panel title={tr("Connect a client")}>
            <div className="space-y-4 px-5 pb-5">
              <div className="flex flex-wrap items-center gap-3">
                <Segmented
                  value={client}
                  onChange={setClient}
                  options={[
                    { value: "claude", label: "Claude Code" },
                    { value: "codex", label: "Codex" },
                    { value: "json", label: tr("Other (JSON)") },
                  ]}
                />
                <Segmented
                  size="sm"
                  value={transport}
                  onChange={setTransport}
                  options={[
                    { value: "http", label: tr("HTTP address") },
                    { value: "stdio", label: tr("STDIO (no app needed)") },
                  ]}
                />
              </div>
              <AnimatePresence mode="wait">
                <motion.div key={client + transport} initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} transition={{ duration: 0.15 }}>
                  <Snippet text={sn.text} shown={token ? sn.text.replaceAll(token, masked) : undefined} note={sn.note} />
                </motion.div>
              </AnimatePresence>
            </div>
          </Panel>

          {/* Rules for agents that work at the same time */}
          <Panel title={tr("Rules for agents working in parallel")}>
            <div className="space-y-4 px-5 pb-5">
              <p className="text-sm text-muted">{tr("Several agents or subagents on one workspace: paste this into your CLAUDE.md or AGENTS.md, so each one claims a task before working on it and no two work on the same task.")}</p>
              <Segmented
                size="sm"
                value={rulesFor}
                onChange={setRulesFor}
                options={[
                  { value: "mcp", label: tr("MCP tools") },
                  { value: "cli", label: tr("Command line") },
                ]}
              />
              <AnimatePresence mode="wait">
                <motion.div key={rulesFor} initial={{ opacity: 0, y: 4 }} animate={{ opacity: 1, y: 0 }} exit={{ opacity: 0 }} transition={{ duration: 0.15 }}>
                  <Snippet text={rulesFor === "mcp" ? parallelRulesMcp : parallelRulesCli(exe)} note={tr("The text is in English: agents read it.")} />
                </motion.div>
              </AnimatePresence>
            </div>
          </Panel>

          {/* Prompts */}
          <Panel title={tr("Things to ask your agent")}>
            <div className="space-y-2 px-5 pb-5">
              {prompts.map((p) => (
                <div key={p} className="flex items-start gap-3 rounded-xl border border-line-soft bg-bg/50 px-4 py-3">
                  <p className="selectable flex-1 text-sm text-muted">{p}</p>
                  <CopyButton text={p} />
                </div>
              ))}
            </div>
          </Panel>

          <ToolList />
        </div>

        <div className="space-y-5">
          <Panel title={tr("Read access")}>
            <div className="px-5 pb-5">
              <p className="text-sm text-muted">
                {tx("Agents can read {n} of {total} linked repositories. They can never write to them, run builds or scripts, or read {env}/key files and {git} internals. Agents can add a repository, but it stays unreadable until you allow it.", { n: <span className="text-text">{readable.length}</span>, total: repos.length, env: <span className="font-mono text-xs">.env</span>, git: <span className="font-mono text-xs">.git</span> })}
              </p>
              <ul className="mt-3 space-y-1.5">
                {repos.map(({ p, r }) => {
                  const ok = approved.some((a) => normRepo(a) === normRepo(r));
                  return (
                    <li key={p.id + r} className="flex items-center gap-2 text-sm">
                      <ShieldCheck size={14} className={ok ? "text-ok" : "text-faint"} />
                      <span className={clsx("truncate", !ok && "text-faint", anon.cls(p.id))}>{repoLabel(p, r)}</span>
                      <span className="ml-auto text-xs text-faint">{ok ? tr("read-only") : tr("hidden")}</span>
                    </li>
                  );
                })}
              </ul>
            </div>
          </Panel>
          <AgentLogsPanel />
          <Panel
            title={
              <span className="flex items-center gap-2">
                <Radio size={14} className="text-muted" />{" "}{tr("Live activity")}
              </span>
            }
          >
            <div className="max-h-[560px] overflow-y-auto px-2 pb-2">
              {activity.length === 0 ? (
                <p className="px-3 pb-3 text-sm text-faint">{tr("Tool calls from connected agents appear here as they happen.")}</p>
              ) : (
                <ul>
                  <AnimatePresence initial={false}>
                    {activity.slice(0, 80).map((a) => (
                      <motion.li
                        key={a.time + a.tool + a.summary}
                        layout
                        initial={{ opacity: 0, height: 0, y: -6 }}
                        animate={{ opacity: 1, height: "auto", y: 0 }}
                        transition={spring}
                        className={clsx("flex items-start gap-2.5 rounded-lg px-3 py-1.5", anonCls(anon.activity(a)))}
                      >
                        <span className="mt-1">
                          {a.write ? <PenLine size={13} className={a.ok ? "text-accent" : "text-p1"} /> : <Eye size={13} className={a.ok ? "text-faint" : "text-p1"} />}
                        </span>
                        <span className="min-w-0 flex-1">
                          <span className={clsx("font-mono text-xs", a.ok ? "text-text" : "text-p1")}>{a.tool}</span>
                          {a.agent && <span className="ml-2 text-2xs text-muted">{a.agent}</span>}
                          <span className="block truncate text-xs text-faint">{a.summary || " "}</span>
                        </span>
                        <span className="text-2xs tabular text-faint">{a.time.slice(11, 19)}</span>
                      </motion.li>
                    ))}
                  </AnimatePresence>
                </ul>
              )}
            </div>
          </Panel>
        </div>
      </div>
      <Modal open={askToken} onClose={() => setAskToken(false)} title={tr("Create a new access token?")} width={460}>
        <p className="px-5 pt-2 text-sm text-muted">{tr("Clients that use the current token are refused until you put the new one into their configuration.")}</p>
        <div className="flex items-center justify-end gap-2 p-5">
          <SpaceHint action="create" />
          <Button variant="ghost" onClick={() => setAskToken(false)}>
            {tr("Keep the current token")}
          </Button>
          <Button variant="primary" onClick={newToken}>
            {tr("Create new token")}
          </Button>
        </div>
      </Modal>
    </div>
  );
}

/**
 * Rules for agents that work on one workspace at the same time (claim_task). Agents read them, so
 * they stay English; they name no folder, project or tool of the owner.
 */
const parallelRulesMcp = `## Working in parallel on the GH Finishline Tracker workspace

Several agents and subagents may work on this workspace at the same time (finishline MCP server).

- Take work with \`next_task\` (pass a short \`label\`; a subagent uses its own, e.g.
  \`backend-1\`). It gives the most important ready task, already claimed for you and in progress,
  with its claim key. \`task: null\` means nothing is ready: stop and say so.
- To work on a task you were given by name, claim it with \`claim_task\` (its \`id\` and your
  \`label\`). If it is refused, the task is taken: do not work on it.
- Pass the claim key as \`claim\` with every \`update_task\`, \`move_task\` and \`archive_task\` of
  that task. Each use extends the claim by 30 minutes; a claim unused for 30 minutes runs out.
- When your work on the task is finished, set it to \`review\` (the owner checks it and sets
  \`done\`) with the key, then call \`release_task\`.
- Pass \`expected_version\` from your last read when you change a record. If the change is refused
  as a conflict, read the record again and redo the change.
- A subagent given a task by its parent works with the parent's claim key, or claims the task
  itself with its own label.`;

const parallelRulesCli = (exe: string) => `## Working in parallel on the GH Finishline Tracker workspace

Several agents and subagents may work on this workspace at the same time, through the command
line of GH Finishline Tracker: \`"${exe}" --cli <command> [options]\`.

- \`--cli help\` lists the commands; \`--cli help <command>\` explains one and its options.
- Run every command with \`FINISHLINE_AGENT=<agent>/<label>\` (e.g. \`claude/backend-1\`), so the
  agent log tells subagents apart.
- Take work with \`--cli next_task --label <label>\`: it prints the most important ready task,
  already claimed for you and in progress, with the key in \`claim\`. \`"task": null\` means
  nothing is ready: stop and say so.
- To work on a task you were given by name: \`--cli claim_task --id <task> --label <label>\`. If
  it is refused, the task is taken: do not work on it.
- Pass \`--claim <key>\` with every \`update_task\`, \`move_task\` and \`archive_task\` of that task,
  e.g. \`--cli update_task --id <task> --claim <key> --status review\`. Each use extends the claim
  by 30 minutes; a claim unused for 30 minutes runs out.
- When your work on the task is finished, set it to review (the owner checks it and sets done),
  then release it: \`--cli release_task --id <task> --claim <key>\`.
- Pass \`--expected_version\` from your last read when you change a record; after a conflict,
  read the record again and redo the change.
- Exit codes: 0 done (JSON on stdout); 1 refused or failed (\`{"error": …}\` on stderr, e.g. the
  task is claimed by another agent: take another task); 2 the command line is wrong.`;

const TOOL_GROUPS: { name: TextKey; tools: [string, boolean][] }[] = [
  { name: "Workspace", tools: [["get_workspace_info", false], ["get_schema", false], ["search_workspace", false], ["get_record", false]] },
  { name: "Projects", tools: [["list_projects", false], ["get_project", false], ["get_project_summary", false], ["create_project", true], ["update_project", true]] },
  { name: "Tasks", tools: [["list_tasks", false], ["get_task", false], ["create_task", true], ["update_task", true], ["move_task", true], ["archive_task", true], ["next_task", true], ["claim_task", true], ["release_task", true], ["list_task_groups", false], ["get_task_group", false], ["create_task_group", true], ["update_task_group", true], ["move_task_group", true], ["delete_task_group", true]] },
  { name: "Subscriptions", tools: [["list_subscriptions", false], ["get_subscription_summary", false], ["get_subscription_spending", false], ["create_subscription", true], ["update_subscription", true]] },
  { name: "Income", tools: [["list_income", false], ["get_income_summary", false], ["create_income", true], ["update_income", true]] },
  { name: "Expenses", tools: [["list_expenses", false], ["get_expense_summary", false], ["create_expense", true], ["update_expense", true]] },
  { name: "Documentation", tools: [["search_documentation", false], ["read_document", false], ["list_project_documents", false]] },
  {
    name: "Repositories",
    tools: [
      ["link_repository", true],
      ["rename_repository", true],
      ["list_repositories", false],
      ["get_repository_status", false],
      ["get_recent_commits", false],
      ["get_commit", false],
      ["get_repository_diff", false],
      ["list_repository_files", false],
      ["read_repository_file", false],
      ["search_repository", false],
      ["find_todo_markers", false],
    ],
  },
  { name: "Reports", tools: [["create_report", true], ["archive_report", true], ["delete_report", true], ["list_reports", false]] },
];

function ToolList() {
  return (
    <Panel title={tr("Tools the agent gets")}>
      <div className="grid grid-cols-2 gap-x-8 gap-y-4 px-5 pb-5 max-[1100px]:grid-cols-1">
        {TOOL_GROUPS.map((g) => (
          <div key={g.name}>
            <div className="mb-1.5 text-xs font-medium text-muted">{tr(g.name)}</div>
            <div className="flex flex-wrap gap-1.5">
              {g.tools.map(([t, w]) => (
                <span key={t} className={clsx("rounded-md border px-1.5 py-0.5 font-mono text-[11px]", w ? "border-[color-mix(in_oklab,var(--accent)_35%,transparent)] text-accent" : "border-line text-muted")}>
                  {t}
                </span>
              ))}
            </div>
          </div>
        ))}
        <p className="col-span-full text-xs text-faint">{tr("Amber tools write to workspace files. Every write keeps unknown fields and the Markdown body, and refuses to overwrite a newer version of a file.")}</p>
      </div>
    </Panel>
  );
}
