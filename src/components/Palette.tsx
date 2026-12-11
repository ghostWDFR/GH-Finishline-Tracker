import clsx from "clsx";
import { anonCls, useAnon } from "../lib/anon";
import { Command } from "cmdk";
import { AnimatePresence, motion } from "motion/react";
import { CornerDownLeft, FileText, FolderKanban, ListTodo, CreditCard, Moon, Plus, Search } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api, type SearchHit } from "../lib/api";
import { title, str, statusColor, typeLabel } from "../lib/meta";
import { nextTheme } from "../lib/themes";
import { useRecords, useStore } from "../lib/store";
import { useNav } from "./Shell";
import { Dot, Kbd, spring } from "./ui";
import { tr, tx } from "../lib/i18n";

export function Palette() {
  const open = useStore((s) => s.paletteOpen);
  const setOpen = useStore((s) => s.setPalette);
  const go = useStore((s) => s.go);
  const edit = useStore((s) => s.edit);
  const openQuickTask = useStore((s) => s.openQuickTask);
  const setTheme = useStore((s) => s.setTheme);
  const next = nextTheme(useStore((s) => s.info?.settings.theme));
  const records = useRecords();
  const anon = useAnon();
  const nav = useNav();
  const [q, setQ] = useState("");
  const [hits, setHits] = useState<SearchHit[]>([]);

  useEffect(() => {
    if (!open) setQ("");
  }, [open]);

  useEffect(() => {
    if (q.trim().length < 2) {
      setHits([]);
      return;
    }
    const t = window.setTimeout(() => api.search(q).then(setHits).catch(() => setHits([])), 90);
    return () => window.clearTimeout(t);
  }, [q]);

  const quick = useMemo(() => {
    const ql = q.toLowerCase();
    if (!ql) return records.filter((r) => r.type === "project").slice(0, 6);
    return records.filter((r) => ["project", "task", "subscription"].includes(r.type) && title(r).toLowerCase().includes(ql)).slice(0, 8);
  }, [q, records]);

  const openRecord = (id: string, type: string, project?: string | null) => {
    setOpen(false);
    if (type === "project") go({ view: "project", id });
    else if (type === "task") {
      go({ view: "tasks" });
      edit(id);
    } else if (type === "subscription") go({ view: "subscriptions" });
    else if (type === "income") go({ view: "income" });
    else if (type === "expense") go({ view: "expenses" });
    else if (type === "report") go({ view: "reports", id });
    else if (project) go({ view: "docs", id });
    else go({ view: "docs", id });
  };

  const icon = (t: string) =>
    t === "project" ? <FolderKanban size={15} /> : t === "task" ? <ListTodo size={15} /> : t === "subscription" ? <CreditCard size={15} /> : <FileText size={15} />;

  return (
    <AnimatePresence>
      {open && (
        <motion.div className="fixed inset-0 z-[90] flex justify-center pt-[14vh]" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.14 }}>
          <div className="absolute inset-0 backdrop-blur-[2px]" style={{ background: "var(--scrim)" }} onMouseDown={() => setOpen(false)} />
          <motion.div
            initial={{ opacity: 0, y: -10, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -6, scale: 0.98, transition: { duration: 0.1 } }}
            transition={spring}
            className="relative h-fit w-[640px] overflow-hidden rounded-2xl border border-line bg-surface shadow-[var(--shadow-pop)]"
          >
            <Command label={tr("Command palette")} shouldFilter={false} loop onKeyDown={(e) => e.key === "Escape" && setOpen(false)}>
              <div className="flex items-center gap-3 border-b border-line px-4">
                <Search size={17} className="text-muted" />
                <Command.Input
                  autoFocus
                  value={q}
                  onValueChange={setQ}
                  placeholder={tr("Find a project, task, doc — or type a command")}
                  className="h-13 flex-1 bg-transparent text-md outline-none focus-visible:outline-none placeholder:text-faint"
                />
                <Kbd>Esc</Kbd>
              </div>
              <Command.List className="max-h-[52vh] overflow-y-auto p-2 [&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:pb-1 [&_[cmdk-group-heading]]:pt-2 [&_[cmdk-group-heading]]:text-xs [&_[cmdk-group-heading]]:text-faint">
                <Command.Empty className="px-3 py-8 text-center text-sm text-muted">{tx("Nothing matches “{q}”.", { q })}</Command.Empty>
                {quick.length > 0 && (
                  <Command.Group heading={q ? tr("Records") : tr("Jump to project")}>
                    {quick.map((r) => (
                      <Item key={r.id} value={`r-${r.id}`} onSelect={() => openRecord(r.id, r.type, r.project)}>
                        <span className="text-muted">{icon(r.type)}</span>
                        <span className={clsx("flex-1 truncate", anonCls(anon.rec(r)))}>{title(r)}</span>
                        {str(r, "status") && <Dot color={statusColor[str(r, "status")] ?? "var(--faint)"} />}
                        <span className="text-xs text-faint">{typeLabel[r.type] ?? r.type}</span>
                      </Item>
                    ))}
                  </Command.Group>
                )}
                {hits.length > 0 && (
                  <Command.Group heading={tr("Full-text matches")}>
                    {hits
                      .filter((h) => !quick.some((r) => r.id === h.id))
                      .slice(0, 10)
                      .map((h) => (
                        <Item key={h.id} value={`h-${h.id}`} onSelect={() => openRecord(h.id, h.type, h.project)}>
                          <span className="text-muted">{icon(h.type)}</span>
                          <span className={clsx("min-w-0 flex-1", anonCls(anon.hidden(h.type === "project" ? h.id : h.project)))}>
                            <span className="block truncate">{h.title}</span>
                            {h.snippet && <span className="block truncate text-xs text-faint">{h.snippet}</span>}
                          </span>
                          <span className="text-xs text-faint">{typeLabel[h.type] ?? h.type}</span>
                        </Item>
                      ))}
                  </Command.Group>
                )}
                {!q && (
                  <Command.Group heading={tr("Actions")}>
                    <Item value="new-task" onSelect={() => (setOpen(false), openQuickTask())}>
                      <Plus size={15} className="text-muted" /> <span className="flex-1">{tr("New task")}</span> <Kbd>Ctrl N</Kbd>
                    </Item>
                    <Item value="theme" onSelect={() => (setOpen(false), setTheme(next.id))}>
                      <Moon size={15} className="text-muted" /> <span className="flex-1">{tx("Switch theme to {label}", { label: tr(next.label) })}</span>
                    </Item>
                    {nav.map((n) => (
                      <Item key={n.view} value={`go-${n.view}`} onSelect={() => (setOpen(false), go({ view: n.view }))}>
                        <span className="text-muted">{n.icon}</span> <span className="flex-1">{tx("Go to {label}", { label: tr(n.label) })}</span> <Kbd>Ctrl {n.key}</Kbd>
                      </Item>
                    ))}
                  </Command.Group>
                )}
              </Command.List>
            </Command>
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

function Item({ children, value, onSelect }: { children: React.ReactNode; value: string; onSelect: () => void }) {
  return (
    <Command.Item
      value={value}
      onSelect={onSelect}
      className="group flex h-10 cursor-default items-center gap-3 rounded-lg px-2.5 text-sm text-text data-[selected=true]:bg-hover"
    >
      {children}
      <CornerDownLeft size={13} className="text-faint opacity-0 group-data-[selected=true]:opacity-100" />
    </Command.Item>
  );
}
