import { anonCls, useAnon } from "../lib/anon";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { AnimatePresence, motion } from "motion/react";
import clsx from "clsx";
import { Code2, FolderOpen, FolderPlus, GitBranch, Pencil, Plus, GitCommitHorizontal, RefreshCw, ShieldCheck, ShieldOff, SquareTerminal, Unlink } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api, errorText, type Commit, type RecordT, type RepoStatus, type TaskRef, type TodoMarker } from "../lib/api";
import { daysBetween, list, normRepo, projectRepos, relDay, str, repoCustomName, repoLabel, repoNamesWithout, shortDate, title, today } from "../lib/meta";
import { refreshRepo, useRemoteCheck, useRepoStatus } from "../lib/repos";
import { useRecords, useStore } from "../lib/store";
import { Button, Chip, Empty, IconButton, Label, Modal, PageHeader, Select, Spinner, spring, Switch } from "../components/ui";
import { revealFolder } from "./Projects";
import { bump, Heatmap, type DayCounts } from "../components/Heatmap";
import { noun, plural, tr, tx } from "../lib/i18n";

export function Repositories() {
  const projects = useRecords("project");
  const patch = useStore((s) => s.patch);
  const items = projects.flatMap((p) => projectRepos(p).map((r) => ({ p, r })));
  const approved = useStore((s) => s.info?.settings.approved_repos ?? []);
  const shared = items.filter(({ r }) => approved.some((a) => normRepo(a) === normRepo(r))).length;
  const [adding, setAdding] = useState<string | null>(null);
  const [dropping, setDropping] = useState(false);

  // Drop a folder from Explorer anywhere on this page to add it.
  useEffect(() => {
    let off: (() => void) | undefined;
    let alive = true;
    getCurrentWebview()
      .onDragDropEvent((e) => {
        const t = e.payload.type;
        if (t === "enter" || t === "over") setDropping(true);
        else if (t === "leave") setDropping(false);
        else if (t === "drop") {
          setDropping(false);
          const first = e.payload.paths[0];
          if (first) setAdding(first);
        }
      })
      .then((u) => (alive ? (off = u) : u()));
    return () => {
      alive = false;
      off?.();
    };
  }, []);

  return (
    <div className="relative flex h-full flex-col">
      <PageHeader
        title={tr("Repositories")}
        subtitle={
          items.length
            ? tr("{items} linked · {shared} readable by agents. Agents can only read — never write, build or run.", { items: items.length, shared })
            : tr("Local folders and Git repositories linked to your projects.")
        }
        actions={
          <Button variant="primary" icon={<Plus size={15} />} onClick={() => setAdding("")}>
            {tr("Add repository")}
          </Button>
        }
      />
      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-8 pb-8">
        {items.length === 0 ? (
          <Empty icon={<GitBranch size={20} />} title={tr("No repositories linked")} action={<Button variant="primary" onClick={() => setAdding("")}>{tr("Add a repository")}</Button>}>
            {tr("Paste a folder path, browse for it, or drop a folder from Explorer onto this window.")}
          </Empty>
        ) : (
          <>
            <CommitActivity paths={items.map(({ r }) => r)} />
            {items.map(({ p, r }, i) => (
            <motion.div key={p.id + r} layout initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: i * 0.04 }}>
              <RepoCard path={r} projectName={title(p)} projectId={p.id} onRemove={() => unlinkRepo(p, r, patch)} />
            </motion.div>
            ))}
          </>
        )}
      </div>

      <AnimatePresence>
        {dropping && (
          <motion.div
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{ opacity: 0 }}
            className="pointer-events-none absolute inset-4 z-40 grid place-items-center rounded-3xl border-2 border-dashed border-accent bg-[color-mix(in_oklab,var(--accent)_8%,var(--bg))]"
          >
            <motion.div initial={{ scale: 0.95 }} animate={{ scale: 1 }} transition={spring} className="flex flex-col items-center gap-2 text-center">
              <FolderPlus size={28} className="text-accent" />
              <div className="display text-lg font-semibold">{tr("Drop the folder to add it")}</div>
              <div className="text-sm text-muted">{tr("Git history is shown when the folder is a Git repository.")}</div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      <AddRepository initial={adding} onClose={() => setAdding(null)} />
    </div>
  );
}

/** Commits per day across every linked repository (read-only `git log`). */
function CommitActivity({ paths }: { paths: string[] }) {
  // One entry per folder (original spelling kept for git), stable while the list is unchanged.
  // "|" cannot appear in a Windows path, so it is a safe separator.
  const key = useMemo(() => [...new Map(paths.map((p) => [normRepo(p), p])).values()].sort().join("|"), [paths]);
  const [counts, setCounts] = useState<DayCounts>(() => new Map());
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let alive = true;
    const list = key ? key.split("|") : [];
    // Five calendar years are enough to step back through; folders without Git are skipped.
    const since = `${new Date().getFullYear() - 4}-01-01`;
    setLoading(true);
    Promise.allSettled(list.map((p) => api.repoActivity(p, since))).then((results) => {
      if (!alive) return;
      const m: DayCounts = new Map();
      for (const r of results) if (r.status === "fulfilled") for (const [day, n] of Object.entries(r.value)) bump(m, day, n);
      setCounts(m);
      setLoading(false);
    });
    return () => {
      alive = false;
    };
  }, [key]);

  return <Heatmap title={tr("Commit activity")} counts={counts} noun={{ one: "commit", none: tr("No commits") }} color="var(--ok)" loading={loading} />;
}

/** Remove a repository path from a project (all three accepted fields). */
export async function unlinkRepo(p: RecordT, r: string, patch: (id: string, c: Record<string, unknown>) => Promise<unknown>) {
  const list = Array.isArray(p.fm.repositories) ? (p.fm.repositories as unknown[]).map(String) : [];
  const rest = list.filter((x) => normRepo(x) !== normRepo(r));
  const changes: Record<string, unknown> = { repositories: rest.length ? rest : null };
  // Its display name goes with it.
  if (p.fm.repository_names) changes.repository_names = repoNamesWithout(p, r);
  if (normRepo(String(p.fm.repository ?? "")) === normRepo(r)) changes.repository = null;
  if (normRepo(String(p.fm.path ?? "")) === normRepo(r)) changes.path = null;
  await patch(p.id, changes);
}

/** Paste / browse / drop a folder path and link it to an existing or new project. */
function AddRepository({ initial, onClose }: { initial: string | null; onClose: () => void }) {
  const projects = useRecords("project");
  const anon = useAnon();
  const patch = useStore((s) => s.patch);
  const createRecord = useStore((s) => s.createRecord);
  const refreshInfo = useStore((s) => s.refreshInfo);
  const toast = useStore((s) => s.toast);
  const go = useStore((s) => s.go);
  const [path, setPath] = useState("");
  const [project, setProject] = useState("__new");
  const [name, setName] = useState("");
  // Read access for agents is never given by default: the owner ticks it.
  const [share, setShare] = useState(false);
  const [info, setInfo] = useState<{ exists: boolean; is_repo: boolean } | null>(null);
  const [checking, setChecking] = useState(false);
  const open = initial !== null;

  // Paths copied with Explorer's "Copy as path" come wrapped in quotes.
  const clean = path.trim().replace(/^["']+|["']+$/g, "").replace(/[\\/]+$/, "");
  const folderName = clean.split(/[\\/]/).filter(Boolean).pop() ?? "";

  useEffect(() => {
    if (!open) return;
    setPath(initial ?? "");
    setProject("__new");
    setName("");
    setInfo(null);
  }, [open, initial]);

  useEffect(() => {
    if (!clean) return setInfo(null);
    setChecking(true);
    const t = window.setTimeout(() => {
      api
        .pathInfo(clean)
        .then(setInfo)
        .catch(() => setInfo(null))
        .finally(() => setChecking(false));
    }, 200);
    return () => window.clearTimeout(t);
  }, [clean]);

  // Suggest the project whose name matches the folder.
  useEffect(() => {
    if (!folderName) return;
    const match = projects.find((p) => title(p).toLowerCase() === folderName.toLowerCase());
    if (match) setProject(match.id);
  }, [folderName]); // eslint-disable-line

  const already = projects.find((p) => projectRepos(p).some((r) => normRepo(r) === normRepo(clean)));
  const canSave = !!clean && !!info?.exists && !already && (project !== "__new" || (name || folderName).trim().length > 0);

  const save = async () => {
    const stored = clean.replace(/\\/g, "/");
    let pid = project;
    if (project === "__new") {
      const rec = await createRecord("project", { name: (name || folderName).trim(), repositories: [stored] });
      if (!rec) return;
      pid = rec.id;
    } else {
      const p = projects.find((x) => x.id === project);
      if (!p) return;
      const list = Array.isArray(p.fm.repositories) ? (p.fm.repositories as unknown[]).map(String) : [];
      const ok = await patch(p.id, { repositories: [...list, stored] });
      if (!ok) return;
    }
    if (share) await api.setRepoAccess(stored, true).catch(() => undefined);
    await refreshInfo();
    toast(info?.is_repo ? tr("Repository added") : tr("Folder added — it has no Git history, so only file activity is shown"), "ok");
    onClose();
    if (project === "__new") go({ view: "repositories" });
    void pid;
  };

  return (
    <Modal open={open} onClose={onClose} title={tr("Add repository")} width={560}>
      <form
        className="space-y-4 p-5"
        onSubmit={(e) => {
          e.preventDefault();
          if (canSave) save();
        }}
      >
        <div>
          <Label hint={tr("paste, browse or drop a folder")}>{tr("Folder path")}</Label>
          <div className="flex gap-2">
            <input
              autoFocus
              className="field font-mono !text-xs"
              value={path}
              onChange={(e) => setPath(e.target.value)}
              placeholder={tr("Path to the project folder")}
              spellCheck={false}
            />
            <Button
              type="button"
              icon={<FolderOpen size={15} />}
              onClick={async () => {
                const d = await openDialog({ directory: true, title: tr("Choose a repository folder") });
                if (typeof d === "string") setPath(d);
              }}
            >
              {tr("Browse")}
            </Button>
          </div>
          <div className="mt-2 flex h-5 items-center gap-2 text-xs">
            {!clean ? (
              <span className="text-faint">{tr("The folder is only linked — nothing is copied or changed.")}</span>
            ) : checking ? (
              <Spinner size={12} />
            ) : already ? (
              <span className="text-orange">{tx("Already linked to {title}.", { title: title(already) })}</span>
            ) : !info?.exists ? (
              <span className="text-p1">{tr("Folder not found. Check the path.")}</span>
            ) : info.is_repo ? (
              <span className="flex items-center gap-1.5 text-ok">
                <GitBranch size={13} />{" "}{tr("Git repository — commits and history will be shown.")}
              </span>
            ) : (
              <span className="text-muted">{tr("Folder without Git — it is added, but no commit data is shown.")}</span>
            )}
          </div>
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <Label>{tr("Project")}</Label>
            <Select
              value={project}
              onChange={setProject}
              options={[{ value: "__new", label: tr("New project") }, ...projects.map((p) => ({ value: p.id, label: anon.name(p) }))]}
            />
          </div>
          {project === "__new" && (
            <div>
              <Label>{tr("Project name")}</Label>
              <input className="field" value={name} placeholder={folderName || tr("My project")} onChange={(e) => setName(e.target.value)} />
            </div>
          )}
        </div>
        <label className="flex items-center gap-2 text-xs text-muted">
          <input type="checkbox" checked={share} onChange={(e) => setShare(e.target.checked)} className="accent-[var(--accent)]" />
          {tr("Let agents read this folder (read-only)")}
        </label>
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={onClose}>
            {tr("Cancel")}
          </Button>
          <Button type="submit" variant="primary" disabled={!canSave}>
            {tr("Add repository")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}


export function RepoCard({ path, projectName, projectId, onRemove, expanded }: { path: string; projectName: string; projectId?: string; onRemove?: () => void; expanded?: boolean }) {
  const { status, loading } = useRepoStatus(path);
  const anon = useAnon();
  const owners = useRecords("project").filter((p) => projectRepos(p).some((r) => normRepo(r) === normRepo(path)));
  const hide = owners.some((p) => anon.hidden(p.id));
  const approved = useStore((s) => s.info?.settings.approved_repos ?? []);
  const refreshInfo = useStore((s) => s.refreshInfo);
  const toast = useStore((s) => s.toast);
  const go = useStore((s) => s.go);
  const shared = approved.some((a) => normRepo(a) === normRepo(path));
  const reload = useStore((s) => s.reload);
  // The repository's own name when the owner gave it one; otherwise a fallback from the core.
  const owner = owners[0];
  const label = owner ? repoLabel(owner, path) : projectName;
  const customName = owner ? repoCustomName(owner, path) : "";
  const [renaming, setRenaming] = useState(false);
  const [draft, setDraft] = useState("");
  const rename = async () => {
    setRenaming(false);
    if (!owner || draft.trim() === customName) return;
    try {
      await api.renameRepository(owner.id, path, draft.trim());
      await reload();
      toast(draft.trim() ? tr("Repository renamed to {draft}", { draft: draft.trim() }) : tr("Custom name removed"), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  const [open, setOpen] = useState(!!expanded);
  const [commits, setCommits] = useState<Commit[] | null>(null);
  const [spinning, setSpinning] = useState(false);

  useEffect(() => {
    if (open && status?.is_repo) api.repoCommits(path, 15).then(setCommits).catch(() => setCommits([]));
  }, [open, status?.is_repo, path]);

  const last = status?.last_commit_date ?? status?.last_activity ?? "";
  const idle = last ? daysBetween(last, today()) : null;
  const changes = status?.changes?.length ?? 0;

  const setShared = async (v: boolean) => {
    try {
      await api.setRepoAccess(path, v);
      await refreshInfo();
      toast(v ? tr("Agents can now read this repository (read-only)") : tr("Agents can no longer read this repository"), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
  };

  return (
    <div className="rounded-2xl border border-line bg-surface shadow-[var(--shadow)]">
      <div className="flex items-start gap-4 p-5">
        <div className="mt-0.5 grid size-9 shrink-0 place-items-center rounded-xl border border-line bg-raised text-muted">
          <GitBranch size={17} />
        </div>
        <div className={clsx("min-w-0 flex-1", anonCls(hide))}>
          <div className="flex items-center gap-2">
            {renaming ? (
              <input
                autoFocus
                className="field display !h-7 !w-56 !py-0 text-md font-semibold"
                value={draft}
                maxLength={60}
                placeholder={projectName}
                aria-label={tr("Repository name")}
                onChange={(e) => setDraft(e.target.value)}
                onBlur={rename}
                onKeyDown={(e) => {
                  if (e.key === "Enter") rename();
                  if (e.key === "Escape") setRenaming(false);
                }}
              />
            ) : projectId ? (
              <button className="display text-md font-semibold hover:text-accent" onClick={() => go({ view: "project", id: projectId })}>
                {label}
              </button>
            ) : (
              <span className="display text-md font-semibold">{label}</span>
            )}
            {!renaming && owner && !hide && (
              <IconButton
                label={customName ? tr("Rename repository") : tr("Give this repository its own name")}
                className="!size-6"
                onClick={() => {
                  setDraft(customName);
                  setRenaming(true);
                }}
              >
                <Pencil size={13} />
              </IconButton>
            )}
            {!renaming && label !== projectName && <span className="truncate text-xs text-muted">{tx("in {projectName}", { projectName })}</span>}
            {status?.is_repo && status.branch && <Chip color="var(--p3)">{status.branch}</Chip>}
            {status && !status.exists && <Chip color="var(--p1)">{tr("Folder not found")}</Chip>}
            {status?.exists && !status.is_repo && <Chip>{tr("Not a Git repository")}</Chip>}
            {!!status?.conflicts && <Chip color="var(--p1)">{plural(status.conflicts, "conflict")}</Chip>}
          </div>
          <div className="mt-0.5 truncate font-mono text-xs text-faint selectable" data-tip={hide ? undefined : path}>
            {path}
          </div>
          {loading ? (
            <div className="mt-3 flex items-center gap-2 text-xs text-muted">
              <Spinner />{" "}{tr("Reading git history…")}
            </div>
          ) : status?.is_repo ? (
            <div className="mt-3 grid grid-cols-5 gap-4">
              <Stat label={tr("Last commit")} value={last ? relDay(last) : "—"} sub={last ? shortDate(last) : ""} warn={idle != null && idle > 30} />
              <Stat label={tr("Last 30 days")} value={`${status.commits_30d ?? 0}`} sub={noun(status.commits_30d ?? 0, "commit")} />
              <Stat label={tr("All time")} value={`${status.commits_total ?? 0}`} sub={status.first_commit_date ? tr("since {date}", { date: shortDate(status.first_commit_date) }) : noun(status.commits_total ?? 0, "commit")} />
              <Stat label={tr("Uncommitted")} value={`${changes}`} sub={noun(changes, "file")} warn={changes > 0} />
              <SyncStat path={path} status={status} />
            </div>
          ) : status?.exists ? (
            <div className="mt-3 text-xs text-muted">{tr("Last file change {day}", { day: status.last_activity ? relDay(status.last_activity) : tr("unknown") })}</div>
          ) : null}
          {status?.last_commit && (
            <div className="mt-3 flex items-center gap-2 truncate text-sm text-muted">
              <GitCommitHorizontal size={14} className="shrink-0 text-faint" />
              <span className="truncate">{status.last_commit.subject}</span>
              <span className="shrink-0 text-xs text-faint">— {status.last_commit.author}</span>
            </div>
          )}
        </div>
        <div className="flex shrink-0 flex-col items-end gap-3">
          <div className="flex items-center gap-2.5">
            <span className={clsx("flex items-center gap-1.5 text-xs", shared ? "text-ok" : "text-muted")}>
              {shared ? <ShieldCheck size={14} /> : <ShieldOff size={14} />}
              {shared ? tr("Agents: read-only") : tr("Hidden from agents")}
            </span>
            <Switch on={shared} onChange={setShared} label={tr("Allow agents to read")} />
          </div>
          <div className="flex items-center gap-0.5">
            <IconButton
              label={tr("Refresh")}
              onClick={async () => {
                setSpinning(true);
                await refreshRepo(path);
                setSpinning(false);
              }}
            >
              <RefreshCw size={15} className={spinning ? "animate-spin" : ""} />
            </IconButton>
            <IconButton label={tr("Open in editor")} onClick={() => api.openInEditor(path).catch((e) => toast(errorText(e), "error"))}>
              <Code2 size={15} />
            </IconButton>
            <IconButton label={tr("Open terminal")} onClick={() => api.openTerminal(path).catch((e) => toast(errorText(e), "error"))}>
              <SquareTerminal size={15} />
            </IconButton>
            <IconButton label={tr("Show in Explorer")} onClick={() => revealFolder(path).catch((e) => toast(errorText(e), "error"))}>
              <FolderOpen size={15} />
            </IconButton>
            {onRemove && (
              <IconButton label={tr("Unlink from project")} onClick={onRemove}>
                <Unlink size={15} />
              </IconButton>
            )}
          </div>
        </div>
      </div>
      {status?.is_repo && (
        <div className="border-t border-line-soft">
          <button className="w-full px-5 py-2 text-left text-xs text-muted hover:text-text" onClick={() => setOpen((o) => !o)}>
            {open ? tr("Hide history") : tr("Show recent commits and changes")}
          </button>
          {open && (
            <motion.div initial={{ height: 0, opacity: 0 }} animate={{ height: "auto", opacity: 1 }} className={clsx("grid grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)] gap-6 overflow-hidden px-5 pb-5", anonCls(hide))}>
              <div>
                <div className="mb-2 text-xs font-medium text-muted">{tr("Recent commits")}</div>
                {!commits ? (
                  <Spinner />
                ) : (
                  <ol className="relative space-y-0.5 border-l border-line pl-4">
                    {commits.map((c) => (
                      <li key={c.hash} className="relative py-1">
                        <span className="absolute -left-[21px] top-2.5 size-2 rounded-full border-2 border-surface bg-faint" />
                        <div className="flex items-baseline gap-2 text-sm">
                          <span className="truncate">{c.subject}</span>
                        </div>
                        <div className="text-xs text-faint">
                          <span className="font-mono">{c.short}</span> · {c.author} · {relDay(c.date)}
                        </div>
                      </li>
                    ))}
                  </ol>
                )}
              </div>
              <div className="space-y-5">
              <div>
                <div className="mb-2 text-xs font-medium text-muted">{tr("Uncommitted changes")}</div>
                {changes === 0 ? (
                  <p className="text-sm text-faint">{tr("Working tree is clean.")}</p>
                ) : (
                  <ul className="space-y-1">
                    {status.changes!.slice(0, 40).map((c) => (
                      <li key={c.path} className="flex items-center gap-2 font-mono text-xs">
                        <span className={clsx("w-5", c.code.includes("?") ? "text-ok" : c.code.includes("D") ? "text-p1" : "text-accent")}>{c.code.trim()}</span>
                        <span className="truncate text-muted">{c.path}</span>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
              <ClosedByCommits path={path} />
              </div>
              <div className="col-span-2">
                <TodoMarkers path={path} projectId={owner?.id ?? projectId} />
              </div>
            </motion.div>
          )}
        </div>
      )}
    </div>
  );
}

/**
 * Commits that say they close an open task ("closes task-…"). The repository is only read: the
 * owner closes the task here with one click; nothing is closed without it.
 */
function ClosedByCommits({ path }: { path: string }) {
  const tasks = useRecords("task");
  const patch = useStore((s) => s.patch);
  const toast = useStore((s) => s.toast);
  const edit = useStore((s) => s.edit);
  const [refs, setRefs] = useState<TaskRef[] | null>(null);
  // Open tasks change while the card is open: their ids decide what is looked for.
  const openIds = tasks.filter((t) => !["done", "archived"].includes(str(t, "status"))).map((t) => t.id).join(",");
  useEffect(() => {
    let live = true;
    api.repoTaskRefs(path).then((r) => live && setRefs(r)).catch(() => live && setRefs([]));
    return () => {
      live = false;
    };
  }, [path, openIds]);
  const shown = (refs ?? []).filter((r) => tasks.some((t) => t.id === r.task && !["done", "archived"].includes(str(t, "status"))));
  if (!shown.length) return null;
  return (
    <div>
      <div className="mb-2 text-xs font-medium text-muted">{tr("Commits that close tasks")}</div>
      <ul className="space-y-1.5">
        {shown.map((r) => {
          const t = tasks.find((x) => x.id === r.task)!;
          return (
            <li key={r.task} className="flex items-start gap-2 rounded-lg border border-line-soft bg-bg/40 px-2.5 py-1.5">
              <div className="min-w-0 flex-1">
                <button className="block truncate text-left text-sm hover:text-accent" onClick={() => edit(t.id)}>
                  {title(t)}
                </button>
                <div className="truncate text-xs text-faint">
                  <span className="font-mono">{r.short}</span> · {r.subject} · {relDay(r.date)}
                </div>
              </div>
              <Button
                size="sm"
                variant="ghost"
                onClick={async () => {
                  if (await patch(t.id, { status: "done" })) toast(tr("Done: {title}", { title: title(t) }), "ok");
                }}
              >
                {tr("Close task")}
              </Button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}

/** What a marker line says, without the comment sign and the marker word: the title of its task. */
function markerTitle(text: string): string {
  const cut = text.replace(/^.*?\b(TODO|FIXME|HACK|XXX|BUG)\b\s*(\([^)]*\))?\s*[:\-–]?\s*/i, "").replace(/\s*(\*\/|-->)\s*$/, "").trim();
  const base = cut || text.trim();
  return base.length > 120 ? `${base.slice(0, 117)}…` : base;
}

/**
 * TODO / FIXME / HACK markers of the repository, found on request; each becomes a task of the
 * project in the backlog with one click. A marker whose task already exists says so.
 */
function TodoMarkers({ path, projectId }: { path: string; projectId?: string }) {
  const tasks = useRecords("task");
  const createRecord = useStore((s) => s.createRecord);
  const toast = useStore((s) => s.toast);
  const [found, setFound] = useState<{ matches: TodoMarker[]; truncated: boolean } | null>(null);
  const [busy, setBusy] = useState(false);
  const find = async () => {
    setBusy(true);
    try {
      setFound(await api.repoTodoMarkers(path));
    } catch (e) {
      toast(errorText(e), "error");
    }
    setBusy(false);
  };
  const where = (m: TodoMarker) => `${m.path}:${m.line}`;
  const existing = (m: TodoMarker) =>
    tasks.find((t) => (!projectId || t.project === projectId) && (list(t, "refs").includes(where(m)) || title(t).toLowerCase() === markerTitle(m.text).toLowerCase()));
  const create = async (m: TodoMarker) => {
    const name = markerTitle(m.text);
    const body = `\nFound in \`${where(m)}\`:\n\n\`\`\`\n${m.text.trim()}\n\`\`\`\n`;
    const rec = await createRecord("task", { title: name, project: projectId ?? null, status: "backlog", tags: ["todo"], refs: [where(m)] }, body);
    if (rec) toast(tr("Created {id}", { id: rec.id }), "ok");
  };
  return (
    <div>
      <div className="mb-2 flex items-center gap-2">
        <span className="text-xs font-medium text-muted">{tr("TODO markers")}</span>
        {found && <span className="text-xs tabular text-faint">{found.matches.length}{found.truncated ? "+" : ""}</span>}
        <Button size="sm" variant="ghost" className="ml-auto" onClick={find} disabled={busy}>
          {busy ? <Spinner /> : found ? tr("Search again") : tr("Find TODO markers")}
        </Button>
      </div>
      {found &&
        (found.matches.length === 0 ? (
          <p className="text-sm text-faint">{tr("No TODO, FIXME or HACK markers found.")}</p>
        ) : (
          <ul className="max-h-72 space-y-1 overflow-y-auto">
            {found.matches.map((m) => {
              const has = existing(m);
              return (
                <li key={where(m)} className="flex items-center gap-2 rounded-lg px-2 py-1 hover:bg-hover/40">
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-sm">{markerTitle(m.text)}</div>
                    <div className="truncate font-mono text-2xs text-faint">{where(m)}</div>
                  </div>
                  {has ? (
                    <span className="shrink-0 text-xs text-faint" data-tip={title(has)}>{tr("Task exists")}</span>
                  ) : (
                    <Button size="sm" variant="ghost" icon={<Plus size={13} />} onClick={() => create(m)}>
                      {tr("Create task")}
                    </Button>
                  )}
                </li>
              );
            })}
          </ul>
        ))}
    </div>
  );
}

/**
 * Honest sync state. Uncommitted work always means "not synced"; commits are compared with the
 * remote's current state (live `git ls-remote`), falling back to the last fetch when offline.
 */
function SyncStat({ path, status }: { path: string; status: RepoStatus }) {
  const hasRemote = !!status.remote || !!status.upstream;
  const { remote, checking, error } = useRemoteCheck(path, hasRemote);
  const dirty = status.changes?.length ?? 0;
  if (!hasRemote) return <Stat label={tr("Sync")} value={tr("No remote")} sub={tr("local repository only")} />;

  let commits: { text: string; warn: boolean };
  if (remote) {
    const a = remote.ahead ?? 0;
    const b = remote.behind ?? 0;
    commits =
      remote.state === "in_sync"
        ? { text: tr("commits match the remote"), warn: false }
        : remote.state === "ahead"
          ? { text: plural(a, "commit not pushed", "commits not pushed"), warn: true }
          : remote.state === "behind"
            ? { text: plural(b, "commit to pull", "commits to pull"), warn: true }
            : remote.state === "diverged"
              ? { text: tr("diverged: {a} to push, {b} to pull", { a, b }), warn: true }
              : remote.state === "remote_has_new_commits"
                ? { text: tr("remote has new commits"), warn: true }
                : { text: tr("branch not on the remote"), warn: true };
  } else {
    const a = status.ahead ?? 0;
    const b = status.behind ?? 0;
    commits = {
      text: checking ? tr("checking the remote…") : a || b ? tr("↑{a} ↓{b} as of last fetch", { a, b }) : error ? tr("remote unreachable — last fetch: no difference") : tr("as of last fetch: no difference"),
      warn: !!(a || b),
    };
  }
  const value = dirty
    ? tr("{dirty} uncommitted", { dirty })
    : remote?.state === "in_sync"
      ? tr("In sync")
      : remote
        ? remote.state === "ahead"
          ? tr("Not pushed")
          : remote.state === "behind" || remote.state === "remote_has_new_commits"
            ? tr("Behind remote")
            : remote.state === "diverged"
              ? tr("Diverged")
              : tr("Not on remote")
        : checking
          ? tr("Checking…")
          : tr("Unknown");
  return (
    <div className="min-w-0" data-tip={error ?? (remote ? `${remote.remote}/${remote.branch}` : "")}>
      <div className="text-xs text-faint">{tr("Sync with {remote}", { remote: remote ? `${remote.remote}/${remote.branch}` : status.upstream ?? "remote" })}</div>
      <div className={clsx("tabular text-md font-semibold", (dirty || commits.warn) && "text-orange", !dirty && remote?.state === "in_sync" && "text-ok")}>{value}</div>
      <div className={clsx("truncate text-2xs", commits.warn ? "text-orange" : "text-faint")}>{checking && remote ? tr("re-checking…") : commits.text}</div>
    </div>
  );
}

function Stat({ label, value, sub, warn }: { label: string; value: string; sub?: string; warn?: boolean }) {
  return (
    <div className="min-w-0">
      <div className="text-xs text-faint">{label}</div>
      <div className={clsx("tabular text-md font-semibold", warn && "text-orange")}>{value}</div>
      {sub && <div className="truncate text-2xs text-faint">{sub}</div>}
    </div>
  );
}


