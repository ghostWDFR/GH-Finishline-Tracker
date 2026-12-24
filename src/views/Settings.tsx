import clsx from "clsx";
import { EyeOff } from "lucide-react";
import { useAnon } from "../lib/anon";
import { priorityColor, title } from "../lib/meta";
import { THEMES, findTheme, themeAttrs } from "../lib/themes";
import { useRecords } from "../lib/store";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { Licenses } from "../components/Licenses";
import { ExportButton, ImportButton } from "../components/WorkspaceTransfer";
import { AUTHOR, AUTHOR_URL, REPO_URL } from "../lib/links";
import { Archive, Bell, FolderOpen, GitBranch, Import, Info, Keyboard, ListChecks, Palette, Workflow, Wrench } from "lucide-react";
import { motion } from "motion/react";
import { useEffect, useState, type ReactNode } from "react";
import { api, errorText, type Background, type Commit, type RepoStatus, type RulesInfo, type TemplateInfo } from "../lib/api";
import { relDay } from "../lib/meta";
import { useStore } from "../lib/store";
import { Button, Chip, InlineInput, Label, PageHeader, Panel, Select, Spinner } from "../components/ui";
import { NAV, canHide, hiddenSections } from "../components/Shell";
import { revealFolder } from "./Projects";
import { LANGUAGES, findLanguage, plural, tr, tx } from "../lib/i18n";

export function SettingsView() {
  const info = useStore((s) => s.info);
  const snap = useStore((s) => s.snap);
  const setTheme = useStore((s) => s.setTheme);
  const setLanguage = useStore((s) => s.setLanguage);
  const language = findLanguage(useStore((s) => s.info?.settings.language));
  const theme = findTheme(info?.settings.theme);
  const toast = useStore((s) => s.toast);
  const reload = useStore((s) => s.reload);
  const refreshInfo = useStore((s) => s.refreshInfo);
  const boot = useStore((s) => s.boot);
  const [repairing, setRepairing] = useState(false);
  const [tab, setTab] = useState<SettingsTab>(lastTab);
  const pickTab = (t: SettingsTab) => {
    lastTab = t;
    setTab(t);
  };

  return (
    <div className="flex h-full flex-col">
      <PageHeader title={tr("Settings")} />
      <div className="flex min-h-0 flex-1 gap-6 pl-8">
        <SettingsTabs value={tab} onChange={pickTab} />
        {/* Only the panels of the open tab scroll; the menu stays in place. */}
        <div className="@container min-h-0 flex-1 overflow-y-auto pr-8 pb-8">
          <motion.div
            key={tab}
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="grid max-w-[1100px] grid-cols-1 items-start gap-5 @4xl:grid-cols-2"
          >
        {tab === "workspace" && (<>
        <Col>
        <Panel title={tr("Workspace")}>
          <div className="space-y-4 px-5 pb-5">
            <div>
              <Label>{tr("Folder")}</Label>
              <div className="flex gap-2">
                <div className="field selectable truncate font-mono !text-xs">{snap?.root}</div>
                <Button icon={<FolderOpen size={14} />} onClick={() => snap && revealFolder(snap.root)}>
                  {tr("Show")}
                </Button>
              </div>
              <p className="mt-1.5 text-xs text-faint">{tr("All your data lives here as Markdown. You can edit, copy or back it up with any tool.")}</p>
            </div>
            <div className="flex flex-wrap gap-2">
              <Button
                onClick={async () => {
                  await api.closeWorkspace();
                  useStore.setState({ snap: null });
                  await boot();
                }}
              >
                {tr("Switch workspace")}
              </Button>
              <Button
                icon={repairing ? <Spinner /> : <Wrench size={14} />}
                onClick={async () => {
                  setRepairing(true);
                  try {
                    const changed = await api.repair();
                    await reload();
                    toast(changed.length ? tr("Assigned ids in {count}", { count: plural(changed.length, "file") }) : tr("Nothing to repair — every record has an id"), "ok");
                  } catch (e) {
                    toast(errorText(e), "error");
                  }
                  setRepairing(false);
                }}
              >
                {tr("Repair missing ids")}
              </Button>
            </div>
            {snap && snap.issues.length > 0 && (
              <div className="rounded-lg border border-line bg-bg p-3 text-xs text-orange">
                {snap.issues.slice(0, 8).map((i) => (
                  <div key={i}>{i}</div>
                ))}
              </div>
            )}
            {snap && <InvalidRecords />}
          </div>
        </Panel>
        <GitSync />
        </Col>
        <Col>
        <TransferSettings />
        <ImportObsidian />
        </Col>
        </>)}

        {tab === "appearance" && (<>
        <Col>
        <Panel title={tr("Appearance & tools")}>
          <div className="space-y-4 px-5 pb-5">
            <div>
              <Label>{tr("Theme")}</Label>
              <div className="flex flex-wrap gap-1.5">
                {THEMES.map((t) => (
                  <button
                    key={t.id}
                    aria-pressed={t.id === theme.id}
                    onClick={() => setTheme(t.id)}
                    className={clsx(
                      "flex items-center gap-2 rounded-lg border py-1.5 pr-3 pl-2 text-sm transition-colors",
                      t.id === theme.id ? "border-accent bg-raised text-text" : "border-line text-muted hover:bg-hover hover:text-text",
                    )}
                  >
                    {/* The swatch takes its colours from the preset's own tokens. */}
                    <span {...themeAttrs(t)} className="flex size-4 overflow-hidden rounded-full" style={{ boxShadow: "0 0 0 1px var(--line)" }}>
                      <span className="flex-1" style={{ background: "var(--bg)" }} />
                      <span className="flex-1" style={{ background: "var(--accent)" }} />
                    </span>
                    {tr(t.label)}
                  </button>
                ))}
              </div>
            </div>
            <div>
              <Label>{tr("Language")}</Label>
              <Select value={language.id} onChange={setLanguage} options={LANGUAGES.map((l) => ({ value: l.id, label: l.label }))} />
            </div>
            <div>
              <Label hint={tr("used by “Open in editor”")}>{tr("Editor command")}</Label>
              <InlineInput
                value={info?.settings.editor_command ?? "code"}
                onCommit={async (v) => {
                  await api.savePreferences({ editorCommand: v.trim() || "code" });
                  await refreshInfo();
                  toast(tr("Editor command saved"), "ok");
                }}
              />
            </div>
            <div>
              <Label>{tr("App data")}</Label>
              <div className="field selectable truncate font-mono !text-xs">{info?.data_dir}</div>
              <p className="mt-1.5 text-xs text-faint">{tx("Settings live in this folder next to the program, not in AppData. The webview keeps no data between runs. Version {version}.", { version: info?.version ?? "" })}</p>
            </div>
          </div>
        </Panel>

        </Col>
        <Col>
        <SidebarSettings />
        <AnonymousSettings />
        </Col>
        </>)}

        {tab === "notices" && (<>
        <Col><BackgroundSettings /></Col>
        <Col><QuickEntrySettings /></Col>
        </>)}

        {tab === "automation" && (<>
        <Col><RulesSettings /></Col>
        <Col><TemplateSettings /></Col>
        </>)}

        {tab === "about" && <Col><About version={info?.version} /></Col>}
          </motion.div>
        </div>
      </div>
    </div>
  );
}

/**
 * One column of panels. The two columns of a tab stack their panels independently, so a short
 * panel does not leave a gap under itself the height of its taller neighbour.
 */
function Col({ children }: { children: ReactNode }) {
  return <div className="flex min-w-0 flex-col gap-5">{children}</div>;
}

type SettingsTab = "workspace" | "appearance" | "notices" | "automation" | "about";

const TABS: { id: SettingsTab; label: () => string; icon: ReactNode }[] = [
  { id: "workspace", label: () => tr("Workspace"), icon: <FolderOpen size={15} /> },
  { id: "appearance", label: () => tr("Appearance"), icon: <Palette size={15} /> },
  { id: "notices", label: () => tr("Notices"), icon: <Bell size={15} /> },
  { id: "automation", label: () => tr("Automation"), icon: <Workflow size={15} /> },
  { id: "about", label: () => tr("About"), icon: <Info size={15} /> },
];

/** The tab open last; Settings opens on it again while the program runs. */
let lastTab: SettingsTab = "workspace";

/** The menu of the settings pages, drawn like the main sidebar. */
function SettingsTabs({ value, onChange }: { value: SettingsTab; onChange: (t: SettingsTab) => void }) {
  return (
    <nav className="flex w-48 shrink-0 flex-col gap-px" aria-label={tr("Settings")}>
      {TABS.map((t) => {
        const active = t.id === value;
        return (
          <button
            key={t.id}
            onClick={() => onChange(t.id)}
            aria-current={active ? "page" : undefined}
            className={clsx(
              "relative flex h-8 items-center gap-2.5 rounded-lg px-2.5 text-sm transition-colors",
              active ? "text-text" : "text-muted hover:bg-hover/60 hover:text-text",
            )}
          >
            {active && <motion.span layoutId="settings-tab" className="absolute inset-0 rounded-lg border border-line bg-raised" transition={{ type: "spring", stiffness: 520, damping: 40 }} />}
            <span className="relative">{t.icon}</span>
            <span className="relative flex-1 text-left">{t.label()}</span>
          </button>
        );
      })}
    </nav>
  );
}

/** Who made the program, its links and terms: the panel of the About tab. */
function About({ version }: { version?: string }) {
  const [licenses, setLicenses] = useState(false);
  const link = "text-accent hover:underline";
  return (
    <Panel title={<span className="flex items-center gap-2"><Info size={14} className="text-muted" />{" "}{tr("About")}</span>}>
      <div className="space-y-2.5 px-5 pb-5 text-sm text-muted">
        <p className="display text-base font-semibold text-text">GH Finishline Tracker{version ? ` ${version}` : ""}</p>
        <p>
          {tr("Made by")}{" "}
          <button className={link} data-tip={AUTHOR_URL} onClick={() => openUrl(AUTHOR_URL).catch(() => undefined)}>
            {AUTHOR}
          </button>
        </p>
        <p>
          {tx("New versions and source code: {link}. Links open in your browser.", { link: <button className={link} data-tip={REPO_URL} onClick={() => openUrl(REPO_URL).catch(() => undefined)}>
            {REPO_URL.replace("https://", "")}
          </button> })}
        </p>
        <p>
          {tx("The program is provided as is, without warranty of any kind, as far as the law allows. Keep backups of your workspace. {link} shows the full terms and the licenses of the components the program includes.", { link: <button className={link} onClick={() => setLicenses(true)}>
            {tr("Licenses")}
          </button> })}
        </p>
        <p className="text-xs text-faint">{tx("© 2026 {author}. All rights reserved.", { author: AUTHOR })}</p>
      </div>
      <Licenses open={licenses} onClose={() => setLicenses(false)} version={version} />
    </Panel>
  );
}

function InvalidRecords() {
  const records = useStore((s) => s.snap?.records ?? []);
  const bad = records.filter((r) => r.issues.length > 0);
  if (!bad.length) return null;
  return (
    <div>
      <Label>{tr("Files that need attention")}</Label>
      <ul className="space-y-1 text-xs">
        {bad.slice(0, 12).map((r) => (
          <li key={r.path} className="flex gap-2">
            <span className="truncate font-mono text-muted">{r.path}</span>
            <span className="ml-auto shrink-0 text-orange">{r.issues[0]}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Which sections the sidebar shows. Saved in workspace.md, so every workspace has its own set. */
function SidebarSettings() {
  const config = useStore((s) => s.snap?.config);
  const reload = useStore((s) => s.reload);
  const toast = useStore((s) => s.toast);
  const hidden = hiddenSections(config);
  const set = async (view: string, shown: boolean) => {
    const next = NAV.map((n) => n.view as string).filter((v) => (v === view ? !shown : hidden.has(v)));
    try {
      // An empty list is removed from the file.
      await api.updateConfig({ hidden_sections: next.length ? next : null });
      await reload();
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  return (
    <Panel title={tr("Sidebar")}>
      <div className="space-y-3 px-5 pb-5">
        <p className="text-sm text-muted">
          {tr("Untick the sections you do not use in this workspace. A hidden section keeps its records and its files, and agents can still work with them; you can bring it back here at any time.")}
        </p>
        <ul className="grid grid-cols-2 gap-x-3 gap-y-0.5">
          {NAV.filter((n) => canHide(n.view)).map((n) => (
            <li key={n.view}>
              <label className="flex items-center gap-2.5 rounded-lg px-2 py-1.5 text-sm hover:bg-hover">
                <input type="checkbox" className="accent-[var(--accent)]" checked={!hidden.has(n.view)} onChange={(e) => set(n.view, e.target.checked)} />
                <span className="text-muted">{n.icon}</span>
                <span className={hidden.has(n.view) ? "text-faint" : undefined}>{tr(n.label)}</span>
              </label>
            </li>
          ))}
        </ul>
        <p className="text-xs text-faint">
          {hidden.size ? tr("{n} hidden. Their Ctrl+number shortcuts are off; the other sections keep their numbers.", { n: hidden.size }) : tr("Every section is shown.")}
        </p>
      </div>
    </Panel>
  );
}

/** Longest time ahead a payment can be announced; the core refuses more. */
const MAX_PAYMENT_NOTICE_DAYS = 14;

/** What the program does while its window is closed or behind other windows. */
function BackgroundSettings() {
  const info = useStore((s) => s.info);
  const toast = useStore((s) => s.toast);
  const settings = info?.settings;
  if (!info || !settings) return null;
  const save = async (options: Background) => {
    try {
      const next = await api.setBackground(options);
      useStore.setState({ info: { ...info, settings: next } });
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  const tick = (label: string, hint: string, checked: boolean, onChange: (on: boolean) => void) => (
    <label className="flex items-start gap-2.5 rounded-lg px-2 py-1.5 text-sm hover:bg-hover">
      <input type="checkbox" className="mt-0.5 accent-[var(--accent)]" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      <span>
        {label}
        <span className="block text-xs text-faint">{hint}</span>
      </span>
    </label>
  );
  return (
    <Panel title={<span className="flex items-center gap-2"><Bell size={14} className="text-muted" />{" "}{tr("Tray and notices")}</span>}>
      <div className="space-y-3 px-5 pb-5">
        {tick(tr("Keep running in the tray"), tr("Closing the window hides it. The tray icon opens it again; its menu has Quit."), settings.close_to_tray, (on) => save({ close_to_tray: on }))}
        <div>
          <Label hint={tr("a small window in the corner of the screen")}>{tr("Notices")}</Label>
          {tick(tr("Tasks due today and overdue"), tr("Once a day, for all tasks together."), settings.notify_tasks, (on) => save({ notify_tasks: on }))}
          {tick(tr("Subscription payments"), tr("Ahead of the payment, and again on its day."), settings.notify_payments, (on) => save({ notify_payments: on }))}
          {settings.notify_payments && (
            <div className="flex items-center gap-2 py-1.5 pl-8 text-sm text-muted">
              {tr("Announce a payment")}
              <Select
                className="!h-8 !w-40"
                value={String(settings.notify_payment_days)}
                onChange={(v) => save({ notify_payment_days: Number(v) })}
                options={Array.from({ length: MAX_PAYMENT_NOTICE_DAYS + 1 }, (_, d) => ({ value: String(d), label: d === 0 ? tr("on its day only") : tr("{count} ahead", { count: plural(d, "day") }) }))}
              />
            </div>
          )}
          {tick(tr("Reports from agents"), tr("When an agent writes a report while this window is not in front."), settings.notify_reports, (on) => save({ notify_reports: on }))}
          {tick(tr("Tasks ready for review"), tr("When an agent or another program moves a task into Review while this window is not in front."), settings.notify_review, (on) => save({ notify_review: on }))}
        </div>
        <ProjectNotices />
        <p className="text-xs text-faint">
          {tr("Notices appear only while the program runs, so they work best together with the tray. In anonymous mode they say how many, never what.")}
        </p>
      </div>
    </Panel>
  );
}

/** One archive with the whole workspace, out and back in, without opening its folder. */
function TransferSettings() {
  const ws = useStore((s) => s.info?.workspace_open);
  if (!ws) return null;
  return (
    <Panel title={<span className="flex items-center gap-2"><Archive size={14} className="text-muted" />{" "}{tr("Export and import")}</span>}>
      <div className="space-y-3 px-5 pb-5">
        <p className="text-sm text-muted">{tr("One archive with the whole workspace, to move it to another computer or keep a copy. The program's own settings, the access token and the repositories open to agents are not in it.")}</p>
        <div className="flex flex-wrap items-center gap-2">
          <ExportButton />
          <ImportButton />
        </div>
      </div>
    </Panel>
  );
}

/** The tasks every new project starts with: `_Templates/Project tasks.md` in the workspace. */
function TemplateSettings() {
  const ws = useStore((s) => s.info?.workspace_open);
  const toast = useStore((s) => s.toast);
  const [info, setInfo] = useState<TemplateInfo | null>(null);
  useEffect(() => {
    if (ws) api.templateInfo().then(setInfo).catch(() => setInfo(null));
  }, [ws]);
  if (!ws || !info) return null;
  const open = () => api.openInEditor(info.path).catch((e) => toast(errorText(e), "error"));
  return (
    <Panel title={<span className="flex items-center gap-2"><ListChecks size={14} className="text-muted" />{" "}{tr("New project tasks")}</span>}>
      <div className="space-y-3 px-5 pb-5">
        <p className="text-sm text-muted">{tr("Every new project starts with the tasks of this template, made by you or by an agent. One list item of the file is one task.")}</p>
        {info.exists ? (
          info.tasks.length ? (
            <ul className="space-y-0.5 text-sm">
              {info.tasks.map((t, i) => (
                <li key={i} className="flex items-center gap-2">
                  <span className="size-1.5 shrink-0 rounded-full" style={{ background: priorityColor[t.priority ?? "medium"] }} />
                  <span className="truncate">{t.title}</span>
                  {t.tags?.map((g) => (
                    <span key={g} className="text-xs text-faint">#{g}</span>
                  ))}
                </li>
              ))}
            </ul>
          ) : (
            <p className="text-sm text-faint">{tr("The template has no tasks yet: new projects start empty.")}</p>
          )
        ) : (
          <p className="text-sm text-faint">{tr("There is no template: new projects start empty.")}</p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          {info.exists ? (
            <Button size="sm" variant="ghost" onClick={open}>
              {tr("Edit the template")}
            </Button>
          ) : (
            <Button size="sm" variant="ghost" onClick={async () => setInfo(await api.templateCreate())}>
              {tr("Create the template")}
            </Button>
          )}
          <Button size="sm" variant="ghost" onClick={() => api.templateInfo().then(setInfo)}>
            {tr("Refresh")}
          </Button>
          <span className="ml-auto font-mono text-2xs text-faint">{info.file}</span>
        </div>
      </div>
    </Panel>
  );
}

/** What each known rule does, in the words of the interface; the file keeps the English names. */
const ruleText: Record<string, () => string> = {
  close_milestone: () => tr("When every task of a milestone is done, set the milestone to done"),
  raise_priority: () => tr("When a task is past its due date, raise its priority one step, once, and say so"),
};

/**
 * "If - then" rules: changes the program makes by itself. Kept in the workspace (Rules.md), so
 * they belong to the workspace, not to this computer; all are off until switched on here.
 */
function RulesSettings() {
  const ws = useStore((s) => s.info?.workspace_open);
  const toast = useStore((s) => s.toast);
  const reload = useStore((s) => s.reload);
  const [info, setInfo] = useState<RulesInfo | null>(null);
  useEffect(() => {
    if (ws) api.rulesGet().then(setInfo).catch(() => setInfo(null));
  }, [ws]);
  if (!ws || !info) return null;
  return (
    <Panel title={<span className="flex items-center gap-2"><Workflow size={14} className="text-muted" />{" "}{tr("Rules")}</span>}>
      <div className="space-y-3 px-5 pb-5">
        {info.rules.map((r) => (
          <label key={r.when + r.then} className="flex items-start gap-2.5 rounded-lg px-2 py-1.5 text-sm hover:bg-hover">
            <input
              type="checkbox"
              className="mt-0.5 accent-[var(--accent)]"
              checked={r.on}
              onChange={async (e) => {
                try {
                  setInfo(await api.rulesSet(r.when, r.then, e.target.checked));
                  await reload();
                } catch (err) {
                  toast(errorText(err), "error");
                }
              }}
            />
            <span>
              {ruleText[r.then]?.() ?? r.text}
              <span className="block font-mono text-2xs text-faint">
                {r.when} → {r.then}
              </span>
            </span>
          </label>
        ))}
        {info.unknown.map((u) => (
          <p key={u} className="text-xs text-orange">{u}</p>
        ))}
        <p className="text-xs text-faint">{tx("Stored in {file} in the workspace. The program checks them every few minutes; every change they make is in the agent log under Rules.", { file: <span className="font-mono">{info.file}</span> })}</p>
      </div>
    </Panel>
  );
}

/** A hotkey as the core reads it (`Ctrl+Alt+KeyQ`) in the words of a keyboard (`Ctrl+Alt+Q`). */
const keyLabel = (s: string) => s.split("+").map((k) => k.replace(/^Key(?=[A-Z]$)/, "").replace(/^Digit(?=\d$)/, "")).join(" + ");

/**
 * Quick entry: a one-line window on top of everything, opened by a global hotkey even while this
 * window is behind others. Off until the owner switches it on.
 */
function QuickEntrySettings() {
  const info = useStore((s) => s.info);
  const toast = useStore((s) => s.toast);
  const [recording, setRecording] = useState(false);
  const current = info?.settings.quick_entry_shortcut ?? "";
  const save = async (shortcut: string) => {
    if (!info) return;
    try {
      const next = await api.setQuickEntry(shortcut);
      useStore.setState({ info: { ...info, settings: next } });
      if (shortcut) toast(tr("Quick entry: press {keys}", { keys: keyLabel(shortcut) }), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  // While recording, the next key pressed with Ctrl, Alt, Shift or Win becomes the hotkey.
  useEffect(() => {
    if (!recording) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return setRecording(false);
      if (["Control", "Alt", "Shift", "Meta"].includes(e.key)) return;
      const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
      if (!mods.length) return;
      setRecording(false);
      void save([...mods, e.code].join("+"));
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording]); // eslint-disable-line
  if (!info) return null;
  return (
    <Panel title={<span className="flex items-center gap-2"><Keyboard size={14} className="text-muted" />{" "}{tr("Quick entry")}</span>}>
      <div className="space-y-3 px-5 pb-5">
        <label className="flex items-start gap-2.5 rounded-lg px-2 py-1.5 text-sm hover:bg-hover">
          {/* No hotkey is chosen for the owner: switching it on waits for the keys to press. */}
          <input
            type="checkbox"
            className="mt-0.5 accent-[var(--accent)]"
            checked={!!current || recording}
            onChange={(e) => {
              if (e.target.checked) setRecording(true);
              else {
                setRecording(false);
                if (current) void save("");
              }
            }}
          />
          <span>
            {tr("Add a task from anywhere with a hotkey")}
            <span className="block text-xs text-faint">{tr("A one-line window opens on top of every program, even while this window is behind others.")}</span>
          </span>
        </label>
        {(current || recording) && (
          <div className="flex items-center gap-2 pl-8 text-sm text-muted">
            {tr("Hotkey")}
            <span className="rounded-md border border-line bg-raised px-2 py-0.5 font-mono text-xs text-text">{recording ? tr("Press the keys…") : keyLabel(current)}</span>
            <Button size="sm" variant="ghost" onClick={() => setRecording((r) => !r)}>
              {recording ? tr("Cancel") : tr("Change")}
            </Button>
          </div>
        )}
        {recording && <p className="pl-8 text-xs text-faint">{tr("Press the combination you want, with Ctrl, Alt, Shift or Win. Escape cancels.")}</p>}
        <p className="text-xs text-faint">
          {tr("In the line: !high sets the priority, @name the project, #word a tag, and today, tomorrow, a weekday or a date the due date. Enter adds the task to To do.")}
        </p>
      </div>
    </Panel>
  );
}

/**
 * Notices project by project, in this workspace only: a project switched off gives no notice
 * (due tasks, reviews, reports). Nothing else about it changes; agents work on it as before.
 */
function ProjectNotices() {
  const projects = useRecords("project");
  const info = useStore((s) => s.info);
  const toast = useStore((s) => s.toast);
  const anon = useAnon();
  if (!info || !projects.length) return null;
  const muted = new Set(info.settings.muted_projects?.[info.settings.workspace ?? ""] ?? []);
  const set = async (id: string, on: boolean) => {
    try {
      const next = await api.setProjectMuted(id, !on);
      useStore.setState({ info: { ...info, settings: next } });
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  return (
    <div>
      <Label hint={tr("in this workspace")}>{tr("Notices from projects")}</Label>
      <ul className="grid grid-cols-2 gap-x-3">
        {[...projects]
          .sort((a, b) => title(a).localeCompare(title(b)))
          .map((p) => (
            <li key={p.id}>
              <label className="flex items-center gap-2.5 rounded-lg px-2 py-1 text-sm hover:bg-hover">
                <input type="checkbox" className="accent-[var(--accent)]" checked={!muted.has(p.id)} onChange={(e) => void set(p.id, e.target.checked)} />
                <span className={clsx("truncate", muted.has(p.id) && "text-faint", anon.cls(p.id))}>{title(p)}</span>
              </label>
            </li>
          ))}
      </ul>
    </div>
  );
}

function AnonymousSettings() {
  const projects = useRecords("project");
  const anon = useAnon();
  const setAnonymous = useStore((s) => s.setAnonymous);
  return (
    <Panel title={<span className="flex items-center gap-2"><EyeOff size={14} className="text-muted" />{" "}{tr("Anonymous mode")}</span>}>
      <div className="space-y-3 px-5 pb-5">
        <p className="text-sm text-muted">
          {tr("For streams, screenshots and screen sharing. While the mode is on (switch in the title bar), everything that belongs to the projects checked below is blurred: names, tasks, repositories, documents, reports and related subscriptions. The Subscriptions, Income and Expenses pages are blurred as a whole; each has a switch at its top if you want it to stay readable.")}
        </p>
        <div className={clsx("text-xs", anon.on ? "text-violet" : "text-faint")}>{anon.on ? tr("Anonymous mode is on.") : tr("Anonymous mode is off.")}</div>
        <ul className="max-h-64 space-y-0.5 overflow-y-auto">
          {projects.map((p) => (
            <li key={p.id}>
              <label className="flex items-center gap-2.5 rounded-lg px-2 py-1.5 text-sm hover:bg-hover">
                <input
                  type="checkbox"
                  className="accent-[var(--violet)]"
                  checked={anon.marked.has(p.id)}
                  onChange={(e) => setAnonymous({ project: p.id, hidden: e.target.checked })}
                />
                <span className={anon.cls(p.id)}>{title(p)}</span>
              </label>
            </li>
          ))}
          {projects.length === 0 && <li className="text-sm text-faint">{tr("No projects yet.")}</li>}
        </ul>
      </div>
    </Panel>
  );
}

function GitSync() {
  const toast = useStore((s) => s.toast);
  const [status, setStatus] = useState<RepoStatus | null>(null);
  const [log, setLog] = useState<Commit[]>([]);
  const [msg, setMsg] = useState("");
  const [remote, setRemote] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [out, setOut] = useState("");

  const refresh = async () => {
    try {
      const s = (await api.wsGit("status")) as RepoStatus;
      setStatus(s);
      if (s.is_repo) setLog(((await api.wsGit("log")) as Commit[]) ?? []);
    } catch (e) {
      setOut(errorText(e));
    }
  };
  useEffect(() => {
    refresh();
  }, []);

  const run = async (action: string, extra?: { message?: string; url?: string }) => {
    setBusy(action);
    try {
      const r = (await api.wsGit(action, extra)) as { output?: string };
      setOut((r?.output ?? "").trim() || tr("Done."));
      toast(tr("git {action} finished", { action }), "ok");
      if (action === "commit") setMsg("");
    } catch (e) {
      setOut(errorText(e));
      toast(tr("git {action} failed — see the output below", { action }), "error");
    }
    setBusy(null);
    refresh();
  };

  return (
    <Panel title={<span className="flex items-center gap-2"><GitBranch size={14} className="text-muted" />{" "}{tr("Sync with Git")}</span>}>
      <div className="space-y-4 px-5 pb-5">
        {!status ? (
          <Spinner />
        ) : !status.is_repo ? (
          <>
            <p className="text-sm text-muted">{tr("The workspace is not a Git repository. Initialize one to keep history and sync through GitHub, GitLab or any Git remote.")}</p>
            <Button variant="primary" onClick={() => run("init")} disabled={!!busy}>
              {tr("Initialize Git")}
            </Button>
          </>
        ) : (
          <>
            <div className="flex flex-wrap items-center gap-2 text-sm">
              <Chip color="var(--p3)">{status.branch}</Chip>
              <span className="text-muted">{plural(status.changes?.length ?? 0, "changed file")}</span>
              {status.upstream && (
                <span className="text-muted">
                  · ↑{status.ahead} ↓{status.behind} {status.upstream}
                </span>
              )}
              {!!status.conflicts && <Chip color="var(--p1)">{plural(status.conflicts, "conflict")}</Chip>}
            </div>
            {!!status.conflicts && (
              <p className="rounded-lg bg-[color-mix(in_oklab,var(--p1)_10%,transparent)] p-3 text-xs text-p1">
                {tr("Some files have merge conflicts. Open them in your editor, keep the right lines, remove the <<<<<<< / >>>>>>> markers, then commit. The app refreshes automatically.")}
              </p>
            )}
            <div className="flex gap-2">
              <input className="field" placeholder={tr("Commit message")} value={msg} onChange={(e) => setMsg(e.target.value)} />
              <Button variant="primary" disabled={!msg.trim() || !!busy} onClick={() => run("commit", { message: msg })}>
                {tr("Commit all")}
              </Button>
            </div>
            <div className="flex flex-wrap gap-2">
              <Button disabled={!!busy || !status.remote} onClick={() => run("pull")}>
                {busy === "pull" ? <Spinner /> : null}{" "}{tr("Pull")}
              </Button>
              <Button disabled={!!busy || !status.remote} onClick={() => run("push")}>
                {busy === "push" ? <Spinner /> : null}{" "}{tr("Push")}
              </Button>
            </div>
            <div>
              <Label hint={status.remote ?? tr("no remote")}>{tr("Remote URL")}</Label>
              <div className="flex gap-2">
                <input className="field font-mono !text-xs" placeholder="git@github.com:me/workspace.git" value={remote} onChange={(e) => setRemote(e.target.value)} />
                <Button disabled={!remote.trim() || !!busy} onClick={() => run("remote", { url: remote.trim() })}>
                  {tr("Set")}
                </Button>
              </div>
            </div>
            {log.length > 0 && (
              <ul className="space-y-1 text-xs">
                {log.slice(0, 5).map((c) => (
                  <li key={c.hash} className="flex gap-2">
                    <span className="font-mono text-faint">{c.short}</span>
                    <span className="truncate">{c.subject}</span>
                    <span className="ml-auto shrink-0 text-faint">{relDay(c.date)}</span>
                  </li>
                ))}
              </ul>
            )}
          </>
        )}
        {out && <pre className="selectable max-h-40 overflow-auto rounded-lg bg-bg p-3 font-mono text-[11px] text-muted">{out}</pre>}
      </div>
    </Panel>
  );
}

export function ImportObsidian({ compact }: { compact?: boolean }) {
  const toast = useStore((s) => s.toast);
  const refreshInfo = useStore((s) => s.refreshInfo);
  const [src, setSrc] = useState("");
  const [share, setShare] = useState(true);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<string>("");
  const run = async () => {
    setBusy(true);
    try {
      const r = await api.importObsidian(src, share);
      await refreshInfo();
      const done = tr("Imported {projects} and {reports}.", { projects: plural(r.projects.length, "project"), reports: plural(r.reports.length, "report") });
      setResult(r.skipped.length ? `${done} ${tr("Skipped: {names}.", { names: r.skipped.join(", ") })}` : done);
      toast(tr("Imported {projects}", { projects: plural(r.projects.length, "project") }), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
    setBusy(false);
  };
  const body = (
    <div className="space-y-3">
      <p className="text-sm text-muted">{tr("Bring in project pages and reports from an Obsidian vault that has a Projects folder. The vault itself is only read.")}</p>
      <div className="flex gap-2">
        <input className="field font-mono !text-xs" value={src} onChange={(e) => setSrc(e.target.value)} placeholder={tr("Path to the Obsidian vault")} />
        <Button
          icon={<FolderOpen size={14} />}
          onClick={async () => {
            const d = await openDialog({ directory: true, title: tr("Choose the Obsidian tracker folder") });
            if (typeof d === "string") setSrc(d);
          }}
        >
          {tr("Browse")}
        </Button>
      </div>
      <label className="flex items-center gap-2 text-xs text-muted">
        <input type="checkbox" checked={share} onChange={(e) => setShare(e.target.checked)} className="accent-[var(--accent)]" />
        {tr("Let agents read the imported repositories (read-only)")}
      </label>
      <Button variant="primary" icon={busy ? <Spinner /> : <Import size={14} />} disabled={!src.trim() || busy} onClick={run}>
        {tr("Import")}
      </Button>
      {result && <p className="text-sm text-ok">{result}</p>}
    </div>
  );
  if (compact) return body;
  return (
    <Panel title={tr("Import from Obsidian")}>
      <div className="px-5 pb-5">{body}</div>
    </Panel>
  );
}
