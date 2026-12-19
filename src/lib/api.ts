import { invoke } from "@tauri-apps/api/core";

export type Fields = Record<string, unknown>;

export interface RecordT {
  id: string;
  type: "project" | "task" | "group" | "subscription" | "income" | "expense" | "milestone" | "report" | "doc" | "note" | string;
  path: string;
  fm: Fields;
  body: string;
  hash: string;
  mtime: number;
  project: string | null;
  computed: Fields;
  issues: string[];
}

export interface Snapshot {
  root: string;
  name: string;
  config: Fields;
  records: RecordT[];
  issues: string[];
  scanned_at: string;
}

export interface Settings {
  workspace: string | null;
  recent_workspaces: string[];
  mcp_port: number;
  mcp_enabled: boolean;
  /** Access token of the MCP HTTP server; empty until the server is started for the first time. */
  mcp_token: string;
  /** Theme id, see `lib/themes.ts`. */
  theme: string;
  /** Language of the interface, see `lib/i18n.ts`. */
  language: string;
  editor_command: string;
  approved_repos: string[];
  anonymous_mode: boolean;
  anonymous_projects: string[];
  /** Per workspace folder: money pages kept readable in anonymous mode; the others are blurred. */
  anonymous_shown: Record<string, string[]>;
  tasks_view: "board" | "list" | "calendar";
  spending_chart: "bars" | "line";
  /** The sidebar is folded away; its tab on the left edge brings it back. */
  sidebar_collapsed: boolean;
  /** Per workspace folder: task statuses whose columns are not drawn on the Tasks page.
   *  A workspace that is not listed hides only Archived. */
  hidden_columns: Record<string, string[]>;
  /** Closing the window keeps the program running, with an icon in the system tray. */
  close_to_tray: boolean;
  /** Notices in the corner of the screen: tasks due or overdue, payments, reports from agents. */
  notify_tasks: boolean;
  notify_payments: boolean;
  /** How many days ahead a payment is announced. */
  notify_payment_days: number;
  notify_reports: boolean;
  /** A notice when a task moves into Review (an agent or another program moved it). */
  notify_review: boolean;
  /** Per workspace folder: projects whose notices are off. */
  muted_projects: Record<string, string[]>;
  /** Global hotkey of the quick entry window; empty when it is off. */
  quick_entry_shortcut: string;
}

/** The tray and notice choices `setBackground` can change; only the fields that are passed change. */
export type Background = Partial<Pick<Settings, "close_to_tray" | "notify_tasks" | "notify_payments" | "notify_payment_days" | "notify_reports" | "notify_review">>;

/** A message in the notice window. */
export interface Notice {
  id: number;
  title: string;
  text: string;
  /** App section a click opens. */
  view: string | null;
}

export interface McpInfo {
  enabled: boolean;
  running: boolean;
  port: number;
  url: string;
  /** Sent by clients as `Authorization: Bearer <token>`; empty until the server is started for the first time. */
  token: string;
  error: string | null;
  exe: string;
}

export interface AppInfo {
  settings: Settings;
  data_dir: string;
  workspace_open: boolean;
  mcp: McpInfo;
  version: string;
}

/** Result of "Check for updates". */
export interface UpdateInfo {
  current: string;
  latest: string;
  /** The latest release is newer than this program. */
  available: boolean;
  /** Page of the release in the browser. */
  page_url: string;
  /** The file for this system; `null` when the release has no build for it. */
  asset: { name: string; size: number } | null;
}

export interface Activity {
  time: string;
  tool: string;
  ok: boolean;
  write: boolean;
  summary: string;
  transport: string;
  client: string | null;
  /** The agent by name: "Claude", "Codex", "Cursor", … */
  agent: string;
}

/** One line of the workspace's agent log (`Logs/Agents/<date>.jsonl`). */
export interface LogEntry {
  time: string;
  agent: string;
  client?: string;
  /** "http", "stdio", "cli", or "cli-app" for a command run through the program. */
  transport: string;
  tool: string;
  ok: boolean;
  write: boolean;
  args?: Record<string, unknown>;
  /** What changed in the workspace, one line per change. */
  changes?: string[];
  error?: string;
  /** The claim key the call was made with (claim_task), and the label of that claim. */
  claim?: string;
  label?: string;
}

/** One day of the agent log. */
/** What importing an archive into a folder would do (`transfer.rs`); nothing is written yet. */
export type ImportPlan =
  | { case: "create"; folder: string; name: string; files: number }
  | { case: "update"; folder: string; name: string; added: string[]; changed: string[]; newer_on_disk: string[]; unchanged: number }
  | { case: "other_workspace"; folder: string; name: string; archive_name: string }
  | { case: "other_files"; folder: string; suggested: string; name: string };

/** The project template (_Templates/Project tasks.md): the tasks every new project starts with. */
export interface TemplateInfo {
  file: string;
  path: string;
  exists: boolean;
  tasks: { title: string; priority?: string; tags?: string[] }[];
}

/** The "if - then" rules of the workspace (Rules.md). */
export interface RulesInfo {
  rules: { when: string; then: string; on: boolean; text: string }[];
  /** Entries of the file that name no known rule; they do nothing. */
  unknown: string[];
  file: string;
}

/** A commit whose message closes an open task. */
export interface TaskRef {
  task: string;
  hash: string;
  short: string;
  date: string;
  subject: string;
}

/** A TODO / FIXME / HACK line found in a repository. */
export interface TodoMarker {
  path: string;
  line: number;
  text: string;
}

export interface LogDay {
  date: string;
  calls: number;
  writes: number;
  errors: number;
  agents: string[];
}

export interface Commit {
  hash: string;
  short: string;
  date: string;
  author: string;
  subject: string;
}

export interface RepoStatus {
  exists: boolean;
  is_repo: boolean;
  branch?: string;
  upstream?: string | null;
  ahead?: number;
  behind?: number;
  changes?: { code: string; path: string }[];
  conflicts?: number;
  last_commit?: Commit | null;
  last_commit_date?: string | null;
  last_activity?: string | null;
  commits_30d?: number;
  commits_total?: number;
  first_commit_date?: string | null;
  remote?: string | null;
}

export interface RemoteCheck {
  state: "in_sync" | "ahead" | "behind" | "diverged" | "remote_has_new_commits" | "no_remote_branch";
  remote: string;
  branch: string;
  ahead?: number | null;
  behind?: number | null;
  checked_at?: string;
}

export interface SubSummary {
  base_currency: string;
  /** Currency the combined total is shown in (the base currency unless the owner chose another). */
  display_currency: string;
  rated_currencies: string[];
  active_count: number;
  by_currency: { currency: string; monthly: number; yearly: number; count: number }[];
  by_category: { category: string; amounts: { currency: string; monthly: number }[] }[];
  total: { monthly: number; yearly: number; currency: string } | null;
  missing_rates: string[];
  upcoming: { id: string; name: string; date: string; days: number; price: number; currency: string }[];
}

/** What was paid for subscriptions in a period. `planned` = payments dated after today. */
export interface SubSpending {
  from: string;
  to: string;
  today: string;
  base_currency: string;
  display_currency: string;
  by_currency: { currency: string; spent: number; planned: number; payments: number }[];
  total: { spent: number; planned: number; currency: string } | null;
  missing_rates: string[];
  by_subscription: {
    id: string;
    name: string;
    currency: string;
    category: string;
    spent: number;
    planned: number;
    payments: number;
    first: string | null;
    last: string | null;
    started: string | null;
    start_estimated: boolean;
    cancelled_on: string | null;
  }[];
  by_category: { category: string; amounts: { currency: string; spent: number; planned: number }[]; total: { spent: number; planned: number; currency: string } | null }[];
  by_month: { month: string; amounts: { currency: string; spent: number; planned: number }[]; total: { spent: number; planned: number; currency: string } | null }[];
  unknown_start: { id: string; name: string; status: string }[];
}

type MoneyPart = { currency: string; amount: number; entries: number };
type MoneyTotal = { amount: number; currency: string } | null;

/**
 * Money received in a period, each entry converted at the rate of the day it arrived.
 * One-off expenses of a period come in the same shape (`expenseSummary`).
 */
export interface IncomeSummary {
  from: string;
  to: string;
  base_currency: string;
  display_currency: string;
  entries: number;
  by_currency: MoneyPart[];
  total: MoneyTotal;
  missing_rates: string[];
  by_category: { category: string; amounts: MoneyPart[]; total: MoneyTotal; entries: number }[];
  by_source: { source: string; amounts: MoneyPart[]; total: MoneyTotal; entries: number }[];
  by_month: { month: string; amounts: MoneyPart[]; total: MoneyTotal; entries: number }[];
  undated: { id: string; title: string }[];
}

export interface SearchHit {
  id: string;
  type: string;
  title: string;
  path: string;
  project: string | null;
  snippet: string;
}

export const api = {
  appInfo: () => invoke<AppInfo>("app_info"),
  inspectFolder: (path: string) =>
    invoke<{ exists: boolean; is_workspace: boolean; empty: boolean; looks_like_obsidian_tracker: boolean }>("inspect_folder", { path }),
  openWorkspace: (path: string, create: boolean, name?: string) => invoke<Snapshot>("open_workspace", { path, create, name }),
  closeWorkspace: () => invoke<void>("close_workspace"),
  snapshot: () => invoke<Snapshot>("snapshot"),
  schema: () => invoke<Fields>("get_schema"),
  create: (kind: string, fields: Fields, body?: string) => invoke<RecordT>("create_record", { kind, fields, body }),
  update: (id: string, changes: Fields, opts?: { body?: string; baseHash?: string }) =>
    invoke<RecordT>("update_record", { id, changes, body: opts?.body, baseHash: opts?.baseHash }),
  moveTask: (id: string, project: string | null) => invoke<RecordT>("move_task", { id, project }),
  /** Moves a group's folder to another board column, with the tasks it holds there. Returns their ids. */
  moveGroup: (id: string, from: string, to: string) => invoke<string[]>("move_group", { id, from, to }),
  remove: (id: string) => invoke<string>("delete_record", { id }),
  repair: () => invoke<string[]>("repair_workspace"),
  updateConfig: (changes: Fields) => invoke<void>("update_workspace_config", { changes }),
  search: (query: string) => invoke<SearchHit[]>("search", { query }),
  subSummary: () => invoke<SubSummary>("subscription_summary"),
  /** Spending between two dates (`YYYY-MM-DD`, inclusive). */
  subSpending: (from: string, to: string) => invoke<SubSpending>("subscription_spending", { from, to }),
  /** Income between two dates (`YYYY-MM-DD`, inclusive). */
  incomeSummary: (from: string, to: string) => invoke<IncomeSummary>("income_summary", { from, to }),
  /** One-off expenses between two dates (`YYYY-MM-DD`, inclusive). Subscriptions are not included. */
  expenseSummary: (from: string, to: string) => invoke<IncomeSummary>("expense_summary", { from, to }),
  repoStatus: (path: string) => invoke<RepoStatus>("repo_status", { path }),
  repoRemoteCheck: (path: string) => invoke<RemoteCheck>("repo_remote_check", { path }),
  /** Commits per day (`YYYY-MM-DD` → count) since a date. Read-only. */
  repoActivity: (path: string, since: string) => invoke<Record<string, number>>("repo_activity", { path, since }),
  repoCommits: (path: string, limit = 30) => invoke<Commit[]>("repo_commits", { path, limit }),
  /** Commits that say they close an open task ("closes <id>"): the newest one per task. */
  repoTaskRefs: (path: string) => invoke<TaskRef[]>("repo_task_refs", { path }),
  repoTodoMarkers: (path: string) => invoke<{ matches: TodoMarker[]; truncated: boolean }>("repo_todo_markers", { path }),
  repoDocs: (path: string) => invoke<string[]>("repo_docs", { path }),
  repoReadDoc: (path: string, rel: string) => invoke<string>("repo_read_doc", { path, rel }),
  /** Give a linked repository its own display name; an empty name removes it. */
  renameRepository: (project: string, path: string, name: string) => invoke<RecordT>("rename_repository", { project, path, name }),
  setRepoAccess: (path: string, allowed: boolean) => invoke<string[]>("set_repo_access", { path, allowed }),
  pathInfo: (path: string) => invoke<{ exists: boolean; is_repo: boolean }>("path_info", { path }),
  wsGit: (action: string, extra?: { message?: string; url?: string }) => invoke<unknown>("ws_git", { action, ...extra }),
  mcpActivity: () => invoke<Activity[]>("mcp_activity"),
  agentLogDays: () => invoke<LogDay[]>("agent_log_days"),
  agentLogDay: (date: string) => invoke<LogEntry[]>("agent_log_day", { date }),
  mcpConfigure: (enabled: boolean, port: number) => invoke<McpInfo>("mcp_configure", { enabled, port }),
  /** Replaces the access token; clients that use the old one are refused from then on. */
  mcpNewToken: () => invoke<McpInfo>("mcp_new_token"),
  savePreferences: (p: { theme?: string; language?: string; editorCommand?: string; tasksView?: string; spendingChart?: string; sidebarCollapsed?: boolean; hiddenColumns?: string[] }) => invoke<void>("save_preferences", p),
  /** Saves the tray and notice choices and applies them at once. */
  setBackground: (options: Background) => invoke<Settings>("set_background", { options }),
  notices: () => invoke<Notice[]>("notices"),
  rulesGet: () => invoke<RulesInfo>("rules_get"),
  rulesSet: (when: string, then: string, on: boolean) => invoke<RulesInfo>("rules_set", { when, then, on }),
  exportWorkspace: (dest: string) => invoke<number>("export_workspace", { dest }),
  importPlan: (archive: string, folder: string) => invoke<ImportPlan>("import_plan", { archive, folder }),
  importApply: (archive: string, folder: string, replaceNewer: boolean) => invoke<{ folder: string; written: number; backup: string | null }>("import_apply", { archive, folder, replaceNewer }),
  templateInfo: () => invoke<TemplateInfo>("template_info"),
  templateCreate: () => invoke<TemplateInfo>("template_create"),
  setProjectMuted: (project: string, muted: boolean) => invoke<Settings>("set_project_muted", { project, muted }),
  setQuickEntry: (shortcut: string) => invoke<Settings>("set_quick_entry", { shortcut }),
  quickEntryHide: () => invoke<void>("quick_entry_hide"),
  quickEntryAdded: (path: string) => invoke<void>("quick_entry_added", { path }),
  noticeDismiss: (id: number) => invoke<void>("notice_dismiss", { id }),
  /** Brings the main window to the front and opens the section the notice is about. */
  noticeOpen: (id: number) => invoke<void>("notice_open", { id }),
  openInEditor: (path: string) => invoke<void>("open_in_editor", { path }),
  openTerminal: (path: string) => invoke<void>("open_terminal", { path }),
  setAnonymous: (p: { enabled?: boolean; project?: string; section?: string; hidden?: boolean }) => invoke<Settings>("set_anonymous", p),
  /** Asks GitHub for the latest release. The only network call besides Git remotes; runs on a click. */
  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  /** Downloads the found release next to the program; progress comes as `update://progress` events. */
  downloadUpdate: () => invoke<void>("download_update"),
  /** Replaces the program file with the downloaded version and restarts. */
  installUpdate: () => invoke<void>("install_update"),
  importObsidian: (source: string, shareRepos: boolean) =>
    invoke<{ projects: string[]; reports: string[]; skipped: string[]; repositories: string[] }>("import_obsidian", { source, shareRepos }),
};

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  return JSON.stringify(e);
}
