import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { openPath } from "@tauri-apps/plugin-opener";
import { AnimatePresence, motion } from "motion/react";
import clsx from "clsx";
import { ArrowLeft, Eye, EyeOff, FolderKanban, FolderOpen, Plus, Star, AlertTriangle } from "lucide-react";
import { useMemo, useState } from "react";
import { api, errorText, type RecordT } from "../lib/api";
import {
  COMPLEXITIES,
  complexityColor,
  complexityLabel,
  stageLabel,
  EFFORTS,
  effortLabel,
  isOpenTask,
  num,
  PROJECT_PRIORITIES,
  PROJECT_STATUSES,
  priorityColor,
  projectPriorityLabel,
  projectRepos,
  sortProjects,
  STAGES,
  statusColor,
  statusLabel,
  str,
  title, repoNamesWithout } from "../lib/meta";
import { useRecord, useRecords, useStore } from "../lib/store";
import { useAnon } from "../lib/anon";
import { isLetter } from "../lib/keys";
import { Markdown } from "../components/Markdown";
import { Bar, Button, Chip, Empty, InlineInput, Label, Modal, PageHeader, Panel, Segmented, Select, spring } from "../components/ui";
import { Tasks } from "./Tasks";
import { RepoCard } from "./Repositories";
import { DocList } from "./Docs";
import { ReportList } from "./Reports";
import { plural, tr } from "../lib/i18n";

// ------------------------------------------------------------------ list

export function Projects() {
  const projects = useRecords("project");
  const tasks = useRecords("task");
  const anon = useAnon();
  const go = useStore((s) => s.go);
  const [filter, setFilter] = useState<"play" | "all" | "done">("play");
  const [creating, setCreating] = useState(false);

  const shown = useMemo(() => {
    const f = projects.filter((p) => {
      const s = str(p, "status") || "active";
      if (filter === "play") return !["done", "archived", "abandoned"].includes(s);
      if (filter === "done") return ["done", "archived", "abandoned"].includes(s);
      return true;
    });
    return sortProjects(f);
  }, [projects, filter]);

  return (
    <div className="flex h-full flex-col">
      <PageHeader
        title={tr("Projects")}
        subtitle={tr("Sorted by priority, then by finish score — the projects closest to a valuable finish come first.")}
        actions={
          <>
            <Segmented
              value={filter}
              onChange={setFilter}
              options={[
                { value: "play", label: tr("In play") },
                { value: "done", label: tr("Finished") },
                { value: "all", label: tr("All") },
              ]}
            />
            <Button variant="primary" icon={<Plus size={15} />} onClick={() => setCreating(true)}>
              {tr("New project")}
            </Button>
          </>
        }
      />
      <div className="min-h-0 flex-1 overflow-y-auto px-8 pb-8">
        {shown.length === 0 ? (
          <Empty icon={<FolderKanban size={20} />} title={projects.length ? tr("Nothing in this view") : tr("No projects yet")} action={<Button variant="primary" onClick={() => setCreating(true)}>{tr("Create a project")}</Button>}>
            {tr("A project is a folder with a project.md file. Link its local Git repository to track commits and let agents analyze it.")}
          </Empty>
        ) : (
          <div className="overflow-hidden rounded-2xl border border-line bg-surface">
            <div className="grid grid-cols-[minmax(0,2.2fr)_110px_minmax(150px,1.3fr)_100px_110px_80px_70px] gap-4 border-b border-line px-5 py-2.5 text-xs font-medium text-muted">
              <span>{tr("Project")}</span>
              <span>{tr("Status")}</span>
              <span>{tr("Progress")}</span>
              <span>{tr("Effort left")}</span>
              <span>{tr("Complexity")}</span>
              <span>{tr("Value")}</span>
              <span className="text-right">{tr("Score")}</span>
            </div>
            {shown.map((p, i) => {
              const prio = str(p, "priority") || "P3";
              const status = str(p, "status") || "active";
              const open = tasks.filter((t) => t.project === p.id && isOpenTask(t)).length;
              const cx = str(p, "complexity") || "unknown";
              return (
                <motion.button
                  key={p.id}
                  data-rec={p.id}
                  layout="position"
                  initial={{ opacity: 0, y: 4 }}
                  animate={{ opacity: 1, y: 0 }}
                  transition={{ delay: i * 0.025 }}
                  onClick={() => go({ view: "project", id: p.id })}
                  className={clsx("grid w-full grid-cols-[minmax(0,2.2fr)_110px_minmax(150px,1.3fr)_100px_110px_80px_70px] items-center gap-4 border-b border-line-soft px-5 py-3 text-left last:border-b-0 hover:bg-hover/60", anon.cls(p.id))}
                >
                  <span className="flex min-w-0 items-center gap-3">
                    <span className="rounded px-1 text-[10.5px] font-bold" style={{ color: priorityColor[prio], background: `color-mix(in oklab, ${priorityColor[prio]} 15%, transparent)` }}>
                      {prio}
                    </span>
                    <span className="min-w-0">
                      <span className="display block truncate text-[15px] font-semibold">{title(p)}</span>
                      <span className="block truncate text-xs text-muted">
                        {[str(p, "category"), stageLabel[str(p, "stage")] ?? str(p, "stage"), open ? plural(open, "open task") : null].filter(Boolean).join(" · ") || "—"}
                      </span>
                    </span>
                  </span>
                  <span>
                    <Chip color={statusColor[status]}>{statusLabel[status] ?? status}</Chip>
                  </span>
                  <span className="flex items-center gap-2">
                    <Bar value={num(p, "progress")} color={priorityColor[prio]} className="flex-1" delay={i * 0.03} />
                    <span className="w-8 text-right text-xs tabular text-muted">{num(p, "progress")}%</span>
                  </span>
                  <span className="text-sm">{str(p, "remaining_effort") === "unknown" ? tr("unknown") : str(p, "remaining_effort") || "?"}</span>
                  <span className="flex items-center gap-1.5 text-sm">
                    <span className="size-1.5 rounded-full" style={{ background: complexityColor[cx] }} />
                    {complexityLabel[cx] ?? cx}
                  </span>
                  <Stars value={num(p, "value", 3)} />
                  <span className="text-right text-sm font-semibold tabular">{((p.computed.finish_score as number) ?? 0).toFixed(2)}</span>
                </motion.button>
              );
            })}
          </div>
        )}
      </div>
      <NewProject open={creating} onClose={() => setCreating(false)} />
    </div>
  );
}

function Stars({ value, onChange }: { value: number; onChange?: (v: number) => void }) {
  const [hover, setHover] = useState(0);
  const shown = hover || value;
  return (
    <span className="inline-flex items-center gap-0.5" onMouseLeave={() => setHover(0)}>
      {[1, 2, 3, 4, 5].map((n) => (
        <span
          key={n}
          onMouseEnter={() => onChange && setHover(n)}
          onClick={(e) => {
            if (!onChange) return;
            e.stopPropagation();
            onChange(n);
          }}
          className={clsx(onChange && "cursor-pointer transition-transform hover:scale-125")}
        >
          <Star size={13} className={n <= shown ? "text-accent" : "text-line"} fill={n <= shown ? "currentColor" : "none"} />
        </span>
      ))}
    </span>
  );
}

function NewProject({ open, onClose }: { open: boolean; onClose: () => void }) {
  const createRecord = useStore((s) => s.createRecord);
  const go = useStore((s) => s.go);
  const toast = useStore((s) => s.toast);
  const refreshInfo = useStore((s) => s.refreshInfo);
  const [name, setName] = useState("");
  const [category, setCategory] = useState("");
  const [repo, setRepo] = useState("");
  // Read access for agents is never given by default: the owner ticks it.
  const [share, setShare] = useState(false);
  const [priority, setPriority] = useState("P3");

  const pick = async () => {
    const dir = await openDialog({ directory: true, title: tr("Choose the project's repository folder") });
    if (typeof dir === "string") {
      setRepo(dir);
      if (!name) setName(dir.split(/[\\/]/).pop() ?? "");
    }
  };
  const submit = async () => {
    const rec = await createRecord("project", {
      name: name.trim(),
      category: category.trim() || null,
      priority,
      repositories: repo ? [repo.replace(/\\/g, "/")] : null,
    });
    if (rec) {
      if (repo && share) {
        await api.setRepoAccess(repo, true).catch(() => undefined);
        await refreshInfo();
      }
      toast(tr("Project {title} created", { title: title(rec) }), "ok");
      onClose();
      setName("");
      setRepo("");
      setCategory("");
      go({ view: "project", id: rec.id });
    }
  };

  return (
    <Modal open={open} onClose={onClose} title={tr("New project")} width={540}>
      <form
        className="space-y-4 p-5"
        onSubmit={(e) => {
          e.preventDefault();
          if (name.trim()) submit();
        }}
      >
        <div>
          <Label>{tr("Name")}</Label>
          <input autoFocus className="field" value={name} onChange={(e) => setName(e.target.value)} placeholder={tr("Project name")} />
        </div>
        <div className="grid grid-cols-2 gap-3">
          <div>
            <Label>{tr("Category")}</Label>
            <input className="field" value={category} onChange={(e) => setCategory(e.target.value)} placeholder={tr("game, tool, plugin…")} />
          </div>
          <div>
            <Label>{tr("Priority")}</Label>
            <Select value={priority} onChange={setPriority} options={PROJECT_PRIORITIES.map((p) => ({ value: p, label: `${p} — ${projectPriorityLabel[p]}`, color: priorityColor[p] }))} />
          </div>
        </div>
        <div>
          <Label hint={tr("optional")}>{tr("Local repository")}</Label>
          <div className="flex gap-2">
            <input className="field font-mono !text-xs" value={repo} onChange={(e) => setRepo(e.target.value)} placeholder={tr("Path to the project folder")} />
            <Button type="button" icon={<FolderOpen size={15} />} onClick={pick}>
              {tr("Browse")}
            </Button>
          </div>
          {repo && (
            <label className="mt-2 flex items-center gap-2 text-xs text-muted">
              <input type="checkbox" checked={share} onChange={(e) => setShare(e.target.checked)} className="accent-[var(--accent)]" />
              {tr("Let agents read this repository (read-only). The workspace never copies or changes your source code.")}
            </label>
          )}
        </div>
        <div className="flex justify-end gap-2 pt-1">
          <Button type="button" variant="ghost" onClick={onClose}>
            {tr("Cancel")}
          </Button>
          <Button type="submit" variant="primary" disabled={!name.trim()}>
            {tr("Create project")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}

// ------------------------------------------------------------------ detail

type Tab = "overview" | "tasks" | "repository" | "docs" | "reports";

export function ProjectDetail({ id }: { id: string }) {
  const p = useRecord(id);
  const go = useStore((s) => s.go);
  const patch = useStore((s) => s.patch);
  const tasks = useRecords("task");
  const anon = useAnon();
  const setAnonymous = useStore((s) => s.setAnonymous);
  const [tab, setTab] = useState<Tab>("overview");
  if (!p) {
    return (
      <Empty title={tr("Project not found")} action={<Button onClick={() => go({ view: "projects" })}>{tr("Back to projects")}</Button>}>
        {tr("It may have been renamed or removed on disk.")}
      </Empty>
    );
  }
  const prio = str(p, "priority") || "P3";
  const status = str(p, "status") || "active";
  const open = tasks.filter((t) => t.project === id && isOpenTask(t)).length;
  const tabs: { id: Tab; label: string; count?: number }[] = [
    { id: "overview", label: tr("Overview") },
    { id: "tasks", label: tr("Tasks"), count: open },
    { id: "repository", label: tr("Repository"), count: projectRepos(p).length },
    { id: "docs", label: tr("Documentation") },
    { id: "reports", label: tr("Reports") },
  ];

  return (
    <div className="flex h-full flex-col">
      <div className="px-8 pt-5">
        <button onClick={() => go({ view: "projects" })} className="flex items-center gap-1.5 text-xs text-muted hover:text-text">
          <ArrowLeft size={13} />{" "}{tr("Projects")}
        </button>
        <div className="mt-2 flex items-start gap-4">
          <div className={clsx("min-w-0 flex-1", anon.cls(id))}>
            <motion.h1 layoutId={`title-${id}`} className="display truncate text-2xl font-semibold leading-tight">
              {title(p)}
            </motion.h1>
            <div className="mt-2 flex flex-wrap items-center gap-2">
              <Select
                value={status}
                onChange={(v) => patch(id, { status: v })}
                options={PROJECT_STATUSES.map((s) => ({ value: s, label: statusLabel[s], color: statusColor[s] }))}
                trigger={<Chip color={statusColor[status]}>{statusLabel[status] ?? status}</Chip>}
              />
              <Select
                value={prio}
                onChange={(v) => patch(id, { priority: v })}
                options={PROJECT_PRIORITIES.map((x) => ({ value: x, label: `${x} — ${projectPriorityLabel[x]}`, color: priorityColor[x] }))}
                trigger={<Chip color={priorityColor[prio]}>{prio} · {projectPriorityLabel[prio]}</Chip>}
              />
              {str(p, "category") && <Chip>{str(p, "category")}</Chip>}
              {str(p, "engine") && <Chip>{str(p, "engine")}</Chip>}
              <span className="font-mono text-xs text-faint selectable">{p.path}</span>
            </div>
          </div>
          <HideInAnonymous
            marked={anon.marked.has(id)}
            active={anon.on}
            onChange={(hidden) => setAnonymous({ project: id, hidden })}
          />
          <div className={clsx("text-right", anon.cls(id))}>
            <div className="display text-2xl font-semibold tabular leading-none">{((p.computed.finish_score as number) ?? 0).toFixed(2)}</div>
            <div className="mt-1 text-xs text-muted">{tr("finish score")}</div>
          </div>
        </div>
        <div className="mt-5 flex gap-1 border-b border-line">
          {tabs.map((t) => (
            <button key={t.id} onClick={() => setTab(t.id)} className={clsx("relative px-3 pb-2.5 pt-1 text-sm", tab === t.id ? "text-text" : "text-muted hover:text-text")}>
              {t.label}
              {!!t.count && <span className="ml-1.5 text-xs tabular text-faint">{t.count}</span>}
              {tab === t.id && <motion.span layoutId="proj-tab" className="absolute inset-x-1 -bottom-px h-0.5 rounded-full bg-accent" transition={spring} />}
            </button>
          ))}
        </div>
      </div>
      <div className={clsx("min-h-0 flex-1 overflow-y-auto", anon.cls(id))}>
        <AnimatePresence mode="wait">
          <motion.div
            key={tab}
            initial={{ opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, transition: { duration: 0.08 } }}
            transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
            className="px-8 py-6"
          >
            {tab === "overview" && <Overview p={p} />}
            {tab === "tasks" && <Tasks projectId={id} embedded />}
            {tab === "repository" && <ProjectRepos p={p} />}
            {tab === "docs" && <DocList projectId={id} />}
            {tab === "reports" && <ReportList projectId={id} />}
          </motion.div>
        </AnimatePresence>
      </div>
    </div>
  );
}

function Overview({ p }: { p: RecordT }) {
  const patch = useStore((s) => s.patch);
  const id = p.id;
  const progress = num(p, "progress");
  const [prog, setProg] = useState<number | null>(null);
  const shown = prog ?? progress;
  const prio = str(p, "priority") || "P3";

  return (
    <div className="grid grid-cols-[400px_minmax(0,1fr)] gap-6 max-[1200px]:grid-cols-1">
      <div className="space-y-5">
        <Panel>
          <div className="space-y-4 p-5">
            <div>
              <Label hint={tr("{shown}% toward the finish line", { shown })}>{tr("Progress")}</Label>
              <div className="relative h-6">
                <div className="absolute inset-x-0 top-1/2 h-1.5 -translate-y-1/2 rounded-full bg-track" />
                <motion.div className="absolute left-0 top-1/2 h-1.5 -translate-y-1/2 rounded-full" style={{ background: priorityColor[prio] }} animate={{ width: `${shown}%` }} transition={spring} />
                <input
                  type="range"
                  min={0}
                  max={100}
                  step={5}
                  value={shown}
                  onChange={(e) => setProg(Number(e.target.value))}
                  onPointerUp={() => {
                    if (prog != null && prog !== progress) patch(id, { progress: prog });
                    setProg(null);
                  }}
                  onKeyUp={() => {
                    if (prog != null && prog !== progress) patch(id, { progress: prog });
                    setProg(null);
                  }}
                  className="absolute inset-0 w-full cursor-pointer opacity-0"
                  aria-label={tr("Progress")}
                />
                <motion.div className="pointer-events-none absolute top-1/2 size-4 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 bg-surface" style={{ borderColor: priorityColor[prio] }} animate={{ left: `${shown}%` }} transition={spring} />
              </div>
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div>
                <Label>{tr("Stage")}</Label>
                <Select value={str(p, "stage")} onChange={(v) => patch(id, { stage: v })} options={STAGES.map((s) => ({ value: s, label: stageLabel[s] }))} />
              </div>
              <div>
                <Label>{tr("Value to you")}</Label>
                <div className="flex h-[34px] items-center">
                  <Stars value={num(p, "value", 3)} onChange={(v) => patch(id, { value: v })} />
                </div>
              </div>
              <div>
                <Label>{tr("Effort left")}</Label>
                <Select value={str(p, "remaining_effort") || "unknown"} onChange={(v) => patch(id, { remaining_effort: v })} options={EFFORTS.map((e) => ({ value: e, label: e === "unknown" ? tr("unknown") : e, hint: e === "unknown" ? undefined : effortLabel[e] }))} />
              </div>
              <div>
                <Label>{tr("Complexity")}</Label>
                <Select
                  value={str(p, "complexity") || "unknown"}
                  onChange={(v) => patch(id, { complexity: v })}
                  options={COMPLEXITIES.map((c) => ({ value: c, label: complexityLabel[c], color: complexityColor[c] }))}
                />
              </div>
            </div>
          </div>
        </Panel>
        <Panel>
          <div className="space-y-3.5 p-5">
            {(
              [
                ["finish_line", tr("Finish line"), tr("What “done” means, in one sentence")],
                ["next_milestone", tr("Next milestone"), ""],
                ["next_action", tr("Next action"), tr("The single most useful next step")],
                ["blockers", tr("Blockers"), tr("Nothing blocking")],
                ["revenue_path", tr("Revenue path"), tr("How it earns money")],
              ] as const
            ).map(([k, label, ph]) => (
              <div key={k}>
                <Label>
                  {k === "blockers" && str(p, k) ? (
                    <span className="flex items-center gap-1 text-p1">
                      <AlertTriangle size={12} /> {label}
                    </span>
                  ) : (
                    label
                  )}
                </Label>
                <InlineInput multiline value={str(p, k)} placeholder={ph} onCommit={(v) => patch(id, { [k]: v.trim() || null })} />
              </div>
            ))}
            <div className="grid grid-cols-2 gap-3">
              <div>
                <Label>{tr("Category")}</Label>
                <InlineInput value={str(p, "category")} onCommit={(v) => patch(id, { category: v || null })} />
              </div>
              <div>
                <Label>{tr("Engine / stack")}</Label>
                <InlineInput value={str(p, "engine")} onCommit={(v) => patch(id, { engine: v || null })} />
              </div>
            </div>
            <div className="text-xs text-faint">{tr("Last reviewed by an agent: {date}", { date: str(p, "last_reviewed") || tr("never") })}</div>
          </div>
        </Panel>
      </div>
      <BodyEditor rec={p} />
    </div>
  );
}

/** Markdown body with preview/edit and conflict-safe saving. */
export function BodyEditor({ rec }: { rec: RecordT }) {
  const reload = useStore((s) => s.reload);
  const toast = useStore((s) => s.toast);
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState("");
  const [base, setBase] = useState("");
  const save = async () => {
    try {
      await api.update(rec.id, {}, { body: draft, baseHash: base });
      await reload();
      setEditing(false);
      toast(tr("Saved"), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  return (
    <Panel
      title={tr("Notes")}
      action={
        editing ? (
          <div className="flex gap-2">
            <Button size="sm" variant="ghost" onClick={() => setEditing(false)}>
              {tr("Discard")}
            </Button>
            <Button size="sm" variant="primary" onClick={save}>
              {tr("Save notes")}
            </Button>
          </div>
        ) : (
          <Button size="sm" onClick={() => (setDraft(rec.body), setBase(rec.hash), setEditing(true))}>
            {tr("Edit Markdown")}
          </Button>
        )
      }
    >
      <div className="px-5 pb-5">
        {editing ? (
          <textarea
            autoFocus
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.ctrlKey && isLetter(e, "s")) {
                e.preventDefault();
                save();
              }
            }}
            className="field min-h-[560px] font-mono !text-[12.5px]"
          />
        ) : rec.body.trim() ? (
          <Markdown text={rec.body} />
        ) : (
          <p className="text-sm text-muted">{tr("No notes yet.")}</p>
        )}
      </div>
    </Panel>
  );
}

function ProjectRepos({ p }: { p: RecordT }) {
  const patch = useStore((s) => s.patch);
  const refreshInfo = useStore((s) => s.refreshInfo);
  const repos = projectRepos(p);
  const add = async () => {
    const dir = await openDialog({ directory: true, title: tr("Choose a repository folder") });
    if (typeof dir !== "string") return;
    const path = dir.replace(/\\/g, "/");
    const list = Array.isArray(p.fm.repositories) ? (p.fm.repositories as string[]) : repos;
    await patch(p.id, { repositories: [...list.filter((r) => r !== path), path] });
    await api.setRepoAccess(path, true);
    await refreshInfo();
  };
  const remove = async (r: string) => {
    const list = Array.isArray(p.fm.repositories) ? (p.fm.repositories as string[]) : [];
    const changes: Record<string, unknown> = { repositories: list.filter((x) => x !== r) };
    if (str(p, "repository") === r) changes.repository = null;
    if (str(p, "path") === r) changes.path = null;
    if ((changes.repositories as string[]).length === 0) changes.repositories = null;
    // Its display name goes with it.
    if (p.fm.repository_names) changes.repository_names = repoNamesWithout(p, r);
    await patch(p.id, changes);
  };
  return (
    <div className="space-y-4">
      {repos.length === 0 ? (
        <Empty icon={<FolderOpen size={20} />} title={tr("No repository linked")} action={<Button variant="primary" onClick={add}>{tr("Link a local repository")}</Button>}>
          {tr("The workspace only stores the path. Your source code stays where it is and is never modified.")}
        </Empty>
      ) : (
        <>
          {repos.map((r) => (
            <RepoCard key={r} path={r} projectName={title(p)} onRemove={() => remove(r)} expanded />
          ))}
          <Button icon={<Plus size={15} />} onClick={add}>
            {tr("Link another repository")}
          </Button>
        </>
      )}
    </div>
  );
}

/** Per-project switch: should this project be blurred while anonymous mode is on? */
function HideInAnonymous({ marked, active, onChange }: { marked: boolean; active: boolean; onChange: (hidden: boolean) => void }) {
  return (
    <button
      onClick={() => onChange(!marked)}
      data-tip={marked ? (active ? tr("Hidden now — anonymous mode is on") : tr("Will be hidden when anonymous mode is on")) : tr("Shown in anonymous mode")}
      className={clsx(
        "mt-1 flex h-8 items-center gap-2 rounded-lg border px-3 text-xs font-medium transition-colors",
        marked ? "border-[color-mix(in_oklab,var(--violet)_45%,transparent)] bg-[color-mix(in_oklab,var(--violet)_12%,transparent)] text-violet" : "border-line text-muted hover:text-text",
      )}
    >
      {marked ? <EyeOff size={14} /> : <Eye size={14} />}
      {marked ? tr("Hidden in anonymous mode") : tr("Hide in anonymous mode")}
    </button>
  );
}

export function revealFolder(path: string) {
  return openPath(path);
}
