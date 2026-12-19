import { listen } from "@tauri-apps/api/event";
import clsx from "clsx";
import { CalendarDays, Check, FolderKanban, Hash, Plus } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText, type RecordT } from "../lib/api";
import { applyTheme } from "../lib/themes";
import { applyLanguage, tr } from "../lib/i18n";
import { priorityColor, priorityLabel, relDay, title } from "../lib/meta";
import { parseQuick, projectMatches, quickProjects } from "../lib/quickParse";

/** The `@word` the caret stands in: where it starts and what is typed after `@`; null outside one. */
function atWord(line: string, caret: number): { start: number; end: number; text: string } | null {
  const start = line.lastIndexOf(" ", caret - 1) + 1;
  const after = line.indexOf(" ", caret);
  const end = after < 0 ? line.length : after;
  const word = line.slice(start, end);
  return word.startsWith("@") ? { start, end, text: word.slice(1) } : null;
}

/** How many projects are offered at once under the line. */
const MAX_OFFERS = 5;

/**
 * The quick entry window (`quick.rs`): one line on top of everything, opened by the owner's global
 * hotkey. What the line says is shown under it as it is typed; Enter adds the task to To do,
 * Escape or a click elsewhere hides the window.
 */
export function QuickEntryWindow() {
  const [line, setLine] = useState("");
  const [projects, setProjects] = useState<RecordT[]>([]);
  const [noWorkspace, setNoWorkspace] = useState(false);
  const [error, setError] = useState("");
  const [added, setAdded] = useState("");
  // Where the caret is, and which offered project is lit: Tab puts that one into the line.
  const [caret, setCaret] = useState(0);
  const [lit, setLit] = useState(0);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const load = () => {
      api
        .appInfo()
        .then(({ settings, workspace_open }) => {
          applyTheme(settings.theme);
          applyLanguage(settings.language);
          setNoWorkspace(!workspace_open);
          if (workspace_open) return api.snapshot().then((s) => setProjects(quickProjects(s.records.filter((r) => r.type === "project"))));
        })
        .catch(() => undefined);
    };
    const reset = () => {
      setLine("");
      setError("");
      setAdded("");
      load();
      window.setTimeout(() => input.current?.focus(), 0);
    };
    reset();
    const stop = listen("quick://show", reset);
    // A click on another window puts the line away, like a menu.
    const away = () => void api.quickEntryHide();
    window.addEventListener("blur", away);
    return () => {
      stop.then((off) => off());
      window.removeEventListener("blur", away);
    };
  }, []);

  const task = useMemo(() => parseQuick(line, projects), [line, projects]);
  const at = atWord(line, caret);
  const offers = useMemo(() => (at ? projectMatches(at.text, projects).slice(0, MAX_OFFERS) : []), [at?.text, at?.start, projects]); // eslint-disable-line
  const pick = (p: RecordT) => {
    if (!at) return;
    // The id goes into the line: it has no spaces and never changes.
    const before = line.slice(0, at.start) + "@" + p.id;
    const rest = line.slice(at.end).replace(/^ /, "");
    const next = `${before} ${rest}`;
    setLine(next);
    setLit(0);
    const pos = before.length + 1;
    setCaret(pos);
    window.setTimeout(() => input.current?.setSelectionRange(pos, pos), 0);
  };

  const add = async () => {
    if (!task.title.trim() || noWorkspace) return;
    try {
      const rec = await api.create("task", {
        title: task.title.trim(),
        status: "todo",
        priority: task.priority ?? "medium",
        project: task.project?.id ?? null,
        due: task.due ?? null,
        tags: task.tags.length ? task.tags : null,
      });
      await api.quickEntryAdded(rec.path);
      setAdded(title(rec));
      setLine("");
      window.setTimeout(() => void api.quickEntryHide(), 650);
    } catch (e) {
      setError(errorText(e));
    }
  };

  return (
    <div data-tauri-drag-region className="flex h-full flex-col gap-2 overflow-hidden rounded-xl border border-line bg-surface px-4 py-3">
      <div className="flex items-center gap-3">
        <span className={clsx("grid size-7 shrink-0 place-items-center rounded-lg", added ? "bg-[color-mix(in_oklab,var(--ok)_18%,transparent)] text-ok" : "bg-raised text-muted")}>
          {added ? <Check size={16} /> : <Plus size={16} />}
        </span>
        <input
          ref={input}
          autoFocus
          value={line}
          disabled={noWorkspace}
          onChange={(e) => (setLine(e.target.value), setCaret(e.target.selectionStart ?? e.target.value.length), setLit(0), setError(""), setAdded(""))}
          onSelect={(e) => setCaret(e.currentTarget.selectionStart ?? 0)}
          onKeyDown={(e) => {
            if (offers.length && e.key === "Tab") {
              e.preventDefault();
              pick(offers[Math.min(lit, offers.length - 1)]);
              return;
            }
            if (offers.length && (e.key === "ArrowDown" || e.key === "ArrowUp")) {
              e.preventDefault();
              setLit((i) => (i + (e.key === "ArrowDown" ? 1 : offers.length - 1)) % offers.length);
              return;
            }
            if (e.key === "Tab") e.preventDefault();
            if (e.key === "Enter") {
              e.preventDefault();
              void add();
            }
            if (e.key === "Escape") void api.quickEntryHide();
          }}
          placeholder={noWorkspace ? tr("Open a workspace in GH Finishline Tracker first") : tr("Fix the export !high @project tomorrow #tag")}
          aria-label={tr("New task")}
          className="display min-w-0 flex-1 bg-transparent text-lg outline-none placeholder:text-faint"
        />
      </div>
      <div className="flex min-h-6 flex-wrap items-center gap-1.5 pl-10 text-xs">
        {added ? (
          <span className="text-ok">{tr("Added to To do: {title}", { title: added })}</span>
        ) : error ? (
          <span className="text-p1">{error}</span>
        ) : offers.length ? (
          <>
            {offers.map((p, i) => (
              <button
                key={p.id}
                type="button"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => pick(p)}
                className={clsx("inline-flex max-w-48 items-center gap-1 rounded-md px-1.5 py-0.5", i === Math.min(lit, offers.length - 1) ? "bg-[color-mix(in_oklab,var(--accent)_18%,transparent)] text-text" : "bg-raised text-muted hover:text-text")}
              >
                <FolderKanban size={11} className="shrink-0" />
                <span className="truncate">{title(p)}</span>
              </button>
            ))}
            <span className="ml-auto text-faint">{tr("Tab picks · ↑↓ choose")}</span>
          </>
        ) : at ? (
          <span className="text-orange">{tr("No project @{name}", { name: at.text })}</span>
        ) : (
          <>
            {task.priority && (
              <span className="inline-flex items-center gap-1 rounded-md bg-raised px-1.5 py-0.5">
                <span className="size-1.5 rounded-full" style={{ background: priorityColor[task.priority] }} />
                {priorityLabel[task.priority]}
              </span>
            )}
            {task.project && (
              <span className="inline-flex items-center gap-1 rounded-md bg-raised px-1.5 py-0.5">
                <FolderKanban size={11} className="text-muted" />
                {title(task.project)}
              </span>
            )}
            {task.unknownProject && <span className="rounded-md bg-[color-mix(in_oklab,var(--orange)_14%,transparent)] px-1.5 py-0.5 text-orange">{tr("No project @{name}", { name: task.unknownProject })}</span>}
            {task.due && (
              <span className="inline-flex items-center gap-1 rounded-md bg-raised px-1.5 py-0.5">
                <CalendarDays size={11} className="text-muted" />
                {relDay(task.due)}
              </span>
            )}
            {task.tags.map((t) => (
              <span key={t} className="inline-flex items-center gap-0.5 rounded-md bg-raised px-1.5 py-0.5 text-muted">
                <Hash size={10} />
                {t}
              </span>
            ))}
            <span className="ml-auto text-faint">{tr("Enter adds · Esc closes")}</span>
          </>
        )}
      </div>
    </div>
  );
}
