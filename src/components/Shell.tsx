import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, motion, useReducedMotion } from "motion/react";
import clsx from "clsx";
import {
  BookOpen,
  Bot,
  ChevronLeft,
  CreditCard,
  Wallet,
  Receipt,
  FileText,
  FolderKanban,
  Heart,
  Languages,
  GitBranch,
  LayoutDashboard,
  ListTodo,
  Minus,
  Moon,
  Search,
  Settings,
  Square,
  Sun,
  X,
  Plus,
  CircleAlert,
  CheckCircle2,
  Info,
  Eye,
  EyeOff,
} from "lucide-react";
import { useMemo, useState, type ReactNode } from "react";
import { useAnon } from "../lib/anon";
import { findTheme, nextTheme } from "../lib/themes";
import { useRecords, useStore, type View } from "../lib/store";
import { isOpenTask, isOverdue, priorityColor, sortProjects, str, title } from "../lib/meta";
import { Button, Dot, Kbd, Modal, Select, spring } from "./ui";
import { UpdateButton } from "./UpdateButton";
import { LANGUAGES, findLanguage, plural, tr, type TextKey } from "../lib/i18n";

const win = getCurrentWindow();

export function TitleBar() {
  const name = useStore((s) => s.snap?.name);
  const theme = findTheme(useStore((s) => s.info?.settings.theme));
  const setTheme = useStore((s) => s.setTheme);
  const setPalette = useStore((s) => s.setPalette);
  const lastExternal = useStore((s) => s.lastExternal);
  const fresh = Date.now() - lastExternal < 4000;
  return (
    // The title bar is dragged through Tauri (`data-tauri-drag-region`, which also maximizes on a
    // double click), not through CSS `-webkit-app-region`: WebView2 hands such a region to Windows
    // as the window frame and updates it on every repaint, so on some systems a theme change made
    // the window jump in size and stall. Buttons inside the bar do not start a drag.
    <div data-tauri-drag-region="deep" className="relative z-50 flex h-10 shrink-0 items-center border-b border-line-soft bg-panel pl-3">
      <div className="flex min-w-0 items-center gap-2.5 w-[300px]">
        <Logo />
        <span className="display whitespace-nowrap text-sm font-semibold tracking-tight">GH Finishline Tracker</span>
        {name && <span className="min-w-0 truncate text-xs text-faint">/ {name}</span>}
      </div>
      <button
        onClick={() => setPalette(true)}
        className="mx-auto flex h-7 w-[380px] items-center gap-2 rounded-lg border border-line bg-bg px-2.5 text-sm text-faint hover:border-faint hover:text-muted transition-colors"
      >
        <Search size={14} />
        <span className="flex-1 text-left">{tr("Search or run a command")}</span>
        <Kbd>Ctrl</Kbd>
        <Kbd>K</Kbd>
      </button>
      <div data-tauri-drag-region="false" className="flex items-center gap-1 pr-1">
        {name && <AnonToggle />}
        <AnimatePresence>
          {fresh && (
            <motion.span
              initial={{ opacity: 0, x: 6 }}
              animate={{ opacity: 1, x: 0 }}
              exit={{ opacity: 0 }}
              className="mr-2 flex items-center gap-1.5 text-xs text-muted"
            >
              <Dot color="var(--ok)" pulse />{" "}{tr("Synced from disk")}
            </motion.span>
          )}
        </AnimatePresence>
        <UpdateButton />
        <button
          className="grid size-8 place-items-center rounded-md text-muted hover:bg-hover hover:text-text"
          onClick={() => setTheme(nextTheme(theme.id).id)}
          data-tip={tr("Theme: {label}. Click for {next}", { label: tr(theme.label), next: tr(nextTheme(theme.id).label) })}
        >
          <AnimatePresence mode="wait" initial={false}>
            <motion.span key={theme.id} initial={{ rotate: -90, opacity: 0 }} animate={{ rotate: 0, opacity: 1 }} exit={{ rotate: 90, opacity: 0 }} transition={{ duration: 0.18 }}>
              {theme.mode === "dark" ? <Moon size={15} /> : <Sun size={15} />}
            </motion.span>
          </AnimatePresence>
        </button>
        <LanguageButton />
        <div className="mx-1 h-4 w-px bg-line" />
        <button className="grid h-10 w-11 place-items-center text-muted hover:bg-hover hover:text-text" onClick={() => win.minimize()} aria-label={tr("Minimize")}>
          <Minus size={15} />
        </button>
        <button className="grid h-10 w-11 place-items-center text-muted hover:bg-hover hover:text-text" onClick={() => win.toggleMaximize()} aria-label={tr("Maximize")}>
          <Square size={12} />
        </button>
        <button className="grid h-10 w-11 place-items-center text-muted hover:bg-[#e81123] hover:text-white" onClick={() => win.close()} aria-label={tr("Close")}>
          <X size={16} />
        </button>
      </div>
    </div>
  );
}

/** Title-bar button with the list of languages; it shows the code of the current one. */
function LanguageButton() {
  const setLanguage = useStore((s) => s.setLanguage);
  const language = findLanguage(useStore((s) => s.info?.settings.language));
  return (
    <Select
      align="right"
      value={language.id}
      onChange={setLanguage}
      options={LANGUAGES.map((l) => ({ value: l.id, label: l.label }))}
      trigger={
        <span className="flex h-8 items-center gap-1.5 rounded-md px-2 text-muted hover:bg-hover hover:text-text" data-tip={tr("Language: {language}", { language: language.label })}>
          <Languages size={15} />
          <span className="text-2xs font-semibold uppercase">{language.id}</span>
        </span>
      }
    />
  );
}

/** Title-bar switch for anonymous (screen-sharing) mode. Turning it off asks for confirmation. */
function AnonToggle() {
  const on = useStore((s) => !!s.info?.settings.anonymous_mode);
  const count = useStore((s) => s.info?.settings.anonymous_projects.length ?? 0);
  const setAnonymous = useStore((s) => s.setAnonymous);
  const toast = useStore((s) => s.toast);
  const [confirm, setConfirm] = useState(false);
  const turnOn = async () => {
    await setAnonymous({ enabled: true });
    if (count === 0) toast(tr("Anonymous mode is on. Choose which projects to hide on a project's page or in Settings."), "info");
  };
  return (
    <>
      <button
        role="switch"
        aria-checked={on}
        onClick={() => (on ? setConfirm(true) : turnOn())}
        data-tip={on ? tr("Anonymous mode: {count} hidden", { count: plural(count, "project") }) : tr("Anonymous mode is off")}
        className={clsx(
          "mr-1 flex h-7 items-center gap-2 rounded-full border pl-2.5 pr-1 text-xs font-medium transition-colors",
          on ? "border-[color-mix(in_oklab,var(--violet)_50%,transparent)] bg-[color-mix(in_oklab,var(--violet)_14%,transparent)] text-violet" : "border-line text-muted hover:text-text",
        )}
      >
        <AnimatePresence mode="wait" initial={false}>
          <motion.span key={on ? "on" : "off"} initial={{ scale: 0.6, opacity: 0 }} animate={{ scale: 1, opacity: 1 }} exit={{ scale: 0.6, opacity: 0 }} transition={{ duration: 0.15 }}>
            {on ? <EyeOff size={14} /> : <Eye size={14} />}
          </motion.span>
        </AnimatePresence>
        {tr("Anonymous")}
        <span className={clsx("relative h-4 w-7 rounded-full transition-colors duration-200", on ? "bg-violet" : "bg-line")}>
          <motion.span className="absolute top-0.5 size-3 rounded-full bg-white shadow" animate={{ left: on ? 14 : 2 }} transition={spring} />
        </span>
      </button>
      <Modal open={confirm} onClose={() => setConfirm(false)} title={tr("Turn off anonymous mode?")} width={440}>
        <div className="space-y-4 p-5 pt-3">
          <p className="text-sm text-muted">
            {count > 0
              ? plural(count, "hidden project becomes readable on screen: names, tasks, repositories, documents and reports.", "hidden projects become readable on screen: names, tasks, repositories, documents and reports.")
              : tr("No projects are hidden right now, but projects you mark later will be visible.")}{" "}
            {tr("Make sure you are not sharing or recording your screen.")}
          </p>
          <div className="flex justify-end gap-2">
            <Button variant="primary" autoFocus onClick={() => setConfirm(false)}>
              {tr("Keep hidden")}
            </Button>
            <Button
              variant="danger"
              onClick={async () => {
                setConfirm(false);
                await setAnonymous({ enabled: false });
              }}
            >
              {tr("Turn off")}
            </Button>
          </div>
        </div>
      </Modal>
    </>
  );
}

export function Logo({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden>
      <rect x="2" y="5" width="15" height="3" rx="1.5" fill="var(--accent)" />
      <rect x="2" y="10.5" width="11" height="3" rx="1.5" fill="var(--p1)" />
      <rect x="2" y="16" width="7" height="3" rx="1.5" fill="var(--p3)" />
      <g fill="var(--text)">
        <rect x="19" y="4" width="1.6" height="1.6" />
        <rect x="20.6" y="5.6" width="1.6" height="1.6" />
        <rect x="19" y="7.2" width="1.6" height="1.6" />
        <rect x="20.6" y="8.8" width="1.6" height="1.6" />
        <rect x="19" y="10.4" width="1.6" height="1.6" />
        <rect x="20.6" y="12" width="1.6" height="1.6" />
        <rect x="19" y="13.6" width="1.6" height="1.6" />
        <rect x="20.6" y="15.2" width="1.6" height="1.6" />
        <rect x="19" y="16.8" width="1.6" height="1.6" />
        <rect x="20.6" y="18.4" width="1.6" height="1.6" />
      </g>
    </svg>
  );
}

/** `label` is the English name: show it with `tr(n.label)`. */
const NAV: { view: View; label: TextKey; icon: ReactNode; key: string }[] = [
  { view: "dashboard", label: "Dashboard", icon: <LayoutDashboard size={16} />, key: "1" },
  { view: "tasks", label: "Tasks", icon: <ListTodo size={16} />, key: "2" },
  { view: "projects", label: "Projects", icon: <FolderKanban size={16} />, key: "3" },
  { view: "repositories", label: "Repositories", icon: <GitBranch size={16} />, key: "4" },
  { view: "subscriptions", label: "Subscriptions", icon: <CreditCard size={16} />, key: "5" },
  { view: "income", label: "Income", icon: <Wallet size={16} />, key: "6" },
  { view: "expenses", label: "Expenses", icon: <Receipt size={16} />, key: "7" },
  { view: "docs", label: "Documentation", icon: <BookOpen size={16} />, key: "8" },
  { view: "reports", label: "Reports", icon: <FileText size={16} />, key: "9" },
  { view: "agents", label: "Agents", icon: <Bot size={16} />, key: "0" },
];

export { NAV };

/** The dashboard is the start page and always stays in the sidebar. */
export const canHide = (view: View) => view !== "dashboard";

/** Sections the owner hid from the sidebar: `hidden_sections` in workspace.md. */
export function hiddenSections(config: Record<string, unknown> | undefined): Set<string> {
  const list = config?.hidden_sections;
  return new Set(Array.isArray(list) ? list.map(String).filter((v) => v !== "dashboard") : []);
}

/** The sidebar sections of this workspace, without the hidden ones. */
export function useNav() {
  const config = useStore((s) => s.snap?.config);
  return useMemo(() => {
    const hidden = hiddenSections(config);
    return NAV.filter((n) => !hidden.has(n.view));
  }, [config]);
}

/** Element inside the sidebar that hosts drop areas rendered by the task board. */
export const SIDEBAR_DROP_ID = "sidebar-drop-areas";

export function Sidebar() {
  const route = useStore((s) => s.route);
  const go = useStore((s) => s.go);
  const openQuickTask = useStore((s) => s.openQuickTask);
  const projects = useRecords("project");
  const tasks = useRecords("task");
  const mcp = useStore((s) => s.info?.mcp);
  const activity = useStore((s) => s.activity);
  const recentAgent = activity[0] && Date.now() - Date.parse(activity[0].time) < 60_000;
  const anon = useAnon();
  const nav = useNav();

  const counts = useMemo(() => {
    const open = tasks.filter(isOpenTask);
    return { tasks: open.length, overdue: open.filter(isOverdue).length };
  }, [tasks]);
  const live = useMemo(
    () => sortProjects(projects.filter((p) => ["active", "blocked", "idea"].includes(str(p, "status") || "active"))).slice(0, 9),
    [projects],
  );

  // Folded away or shown: remembered in settings.json, like the view of the Tasks page.
  const collapsed = useStore((s) => !!s.info?.settings.sidebar_collapsed);
  const still = useReducedMotion();
  const toggle = useStore((s) => s.toggleSidebar);

  return (
    <motion.div
      className="relative z-20 shrink-0"
      initial={false}
      animate={{ width: collapsed ? 0 : 232 }}
      transition={still ? { duration: 0 } : { duration: 0.26, ease: [0.22, 1, 0.36, 1] }}
    >
      {/* The tab on the edge: folds the sidebar away or brings it back. */}
      <button
        onClick={toggle}
        data-tip={collapsed ? tr("Show the sidebar (Tab)") : tr("Hide the sidebar (Tab)")}
        aria-label={collapsed ? tr("Show the sidebar") : tr("Hide the sidebar")}
        aria-expanded={!collapsed}
        className="absolute left-full top-1/2 z-40 flex h-12 w-3.5 -translate-y-1/2 items-center justify-center rounded-r-md border border-l-0 border-line-soft bg-panel text-faint transition-[color,width] hover:w-4 hover:text-text"
      >
        <ChevronLeft size={12} strokeWidth={2.5} className={clsx("transition-transform duration-200", collapsed && "rotate-180")} />
      </button>
      <div className="h-full overflow-hidden">
        <nav className="relative flex h-full w-[232px] shrink-0 flex-col border-r border-line-soft bg-panel" inert={collapsed || undefined}>
          {/* While a task card is dragged, the board draws its "archive" and "delete" drop areas
              here; only while the sidebar is shown. */}
          <div id={SIDEBAR_DROP_ID} className="pointer-events-none absolute inset-0 z-30" />
          <div className="px-3 pt-3">
            <button
              onClick={() => openQuickTask()}
              className="group flex h-8.5 w-full items-center gap-2 rounded-lg bg-accent px-3 text-sm font-semibold text-accent-ink transition-[filter,transform] hover:brightness-110 active:scale-[0.98]"
            >
              <Plus size={16} strokeWidth={2.5} className="transition-transform group-hover:rotate-90" />
              {tr("New task")}
              <span className="ml-auto text-[11px] font-medium opacity-60">Ctrl N</span>
            </button>
          </div>
          <div className="mt-3 flex flex-col gap-px px-2">
            {/* A section switched off or on in Settings folds out of the list or back into it. */}
            <AnimatePresence initial={false}>
              {nav.map((n) => {
                const active = route.view === n.view || (n.view === "projects" && route.view === "project");
                return (
                  <motion.button
                    key={n.view}
                    initial={{ height: 0, opacity: 0 }}
                    animate={{ height: 32, opacity: 1 }}
                    exit={{ height: 0, opacity: 0 }}
                    transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
                    onClick={() => go({ view: n.view })}
                    className={clsx(
                      "relative flex shrink-0 items-center gap-2.5 overflow-hidden rounded-lg px-2.5 text-sm transition-colors",
                      active ? "text-text" : "text-muted hover:text-text hover:bg-hover/60",
                    )}
                  >
                    {active && <motion.span layoutId="nav-active" className="absolute inset-0 rounded-lg bg-raised border border-line" transition={spring} />}
                    <span className="relative">{n.icon}</span>
                    <span className="relative flex-1 text-left">{tr(n.label)}</span>
                    {n.view === "tasks" && counts.tasks > 0 && (
                      <span className={clsx("relative tabular text-xs", counts.overdue ? "text-p1" : "text-faint")}>
                        {counts.overdue ? tr("{overdue} late", { overdue: counts.overdue }) : counts.tasks}
                      </span>
                    )}
                    {n.view === "agents" && (
                      <span className="relative">
                        <Dot color={mcp?.running ? "var(--ok)" : "var(--faint)"} pulse={!!recentAgent} />
                      </span>
                    )}
                  </motion.button>
                );
              })}
            </AnimatePresence>
          </div>

          <div className="mt-5 flex items-center justify-between px-5 pb-1.5">
            <span className="text-xs font-medium text-faint">{tr("Projects in play")}</span>
          </div>
          <div className="flex min-h-0 flex-1 flex-col gap-px overflow-y-auto px-2 pb-2">
            {live.map((p) => {
              const active = route.view === "project" && route.id === p.id;
              const prio = str(p, "priority");
              return (
                <button
                  key={p.id}
                  onClick={() => go({ view: "project", id: p.id })}
                  className={clsx(
                    "relative flex h-7.5 items-center gap-2.5 rounded-lg px-2.5 text-sm transition-colors",
                    active ? "text-text" : "text-muted hover:text-text hover:bg-hover/60",
                  )}
                >
                  {active && <motion.span layoutId="nav-active" className="absolute inset-0 rounded-lg bg-raised border border-line" transition={spring} />}
                  <span className="relative h-3 w-1 rounded-full" style={{ background: priorityColor[prio] ?? "var(--faint)" }} />
                  <span className={clsx("relative flex-1 truncate text-left", anon.cls(p.id))}>{title(p)}</span>
                  <span className="relative tabular text-2xs text-faint">{prio}</span>
                </button>
              );
            })}
            {live.length === 0 && <p className="px-3 py-2 text-xs text-faint">{tr("Active projects appear here.")}</p>}
          </div>

          <div className="flex flex-col gap-px border-t border-line-soft p-2">
            <button
              onClick={() => go({ view: "support" })}
              className={clsx(
                "group flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-sm",
                route.view === "support" ? "bg-raised text-text" : "text-muted hover:bg-hover/60 hover:text-text",
              )}
            >
              <Heart size={16} className={clsx("transition-colors", route.view === "support" ? "text-p1" : "group-hover:text-p1")} />{" "}{tr("Support the project")}
            </button>
            <button
              onClick={() => go({ view: "settings" })}
              className={clsx(
                "flex h-8 w-full items-center gap-2.5 rounded-lg px-2.5 text-sm",
                route.view === "settings" ? "bg-raised text-text" : "text-muted hover:bg-hover/60 hover:text-text",
              )}
            >
              <Settings size={16} />{" "}{tr("Settings")}
            </button>
          </div>
        </nav>
      </div>
    </motion.div>
  );
}

export function Toasts() {
  const toasts = useStore((s) => s.toasts);
  return (
    <div className="pointer-events-none fixed bottom-5 left-1/2 z-[200] flex -translate-x-1/2 flex-col items-center gap-2">
      <AnimatePresence>
        {toasts.map((t) => (
          <motion.div
            key={t.id}
            layout
            initial={{ opacity: 0, y: 20, scale: 0.95 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8, scale: 0.97, transition: { duration: 0.14 } }}
            transition={spring}
            className="pointer-events-auto flex max-w-[560px] items-start gap-2.5 rounded-xl border border-line bg-surface px-3.5 py-2.5 text-sm shadow-[var(--shadow-pop)]"
          >
            {t.kind === "error" ? (
              <CircleAlert size={16} className="mt-0.5 shrink-0 text-p1" />
            ) : t.kind === "ok" ? (
              <CheckCircle2 size={16} className="mt-0.5 shrink-0 text-ok" />
            ) : (
              <Info size={16} className="mt-0.5 shrink-0 text-p3" />
            )}
            <span className="selectable">{t.text}</span>
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}
