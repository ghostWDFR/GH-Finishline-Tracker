import { motion } from "motion/react";
import { Archive, Ban, Bot, Flag, Hourglass, Repeat2, CalendarDays, Palette as PaletteIcon, Shapes, ExternalLink, FileCode2, FolderKanban, Gauge, Hash, Tag, Trash2, X, AlertTriangle } from "lucide-react";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorText, type RecordT } from "../lib/api";
import {
  priorityColor,
  priorityLabel,
  relDay,
  statusColor,
  statusLabel,
  str,
  list,
  TASK_PRIORITIES,
  TASK_STATUSES,
  title,
  today,
  isOverdue, TASK_COLORS, taskColor, taskColorLabel, TASK_ICONS, taskIconLabel } from "../lib/meta";
import { useRecord, useRecords, useStore } from "../lib/store";
import { anonCls, useAnon } from "../lib/anon";
import { useReleaseClaim } from "./Claim";
import { claimOf, repeatLabel, TASK_REPEATS } from "../lib/meta";
import { isLetter } from "../lib/keys";
import clsx from "clsx";
import { Markdown } from "./Markdown";
import { Button, Chip, Drawer, IconButton, InlineInput, Label, Modal, Segmented, Select, SpaceHint, useSpaceToConfirm } from "./ui";
import { DatePicker } from "./DatePicker";
import { FolderIcon, hasTaskIcon, TaskIcon } from "./TaskIcon";
import { LOCALE, tr, tx } from "../lib/i18n";

/** Side panel for one task. Field edits save immediately; the body saves on demand. */
export function TaskPanel() {
  const editing = useStore((s) => s.editing);
  const edit = useStore((s) => s.edit);
  const rec = useRecord(editing);
  return (
    <Drawer open={!!editing && !!rec && rec.type === "task"} onClose={() => edit(null)}>
      {rec && <TaskPanelBody key={rec.id} id={rec.id} />}
    </Drawer>
  );
}

/**
 * The tasks this one waits for (`depends_on`): open ones first, each opens on a click and can be
 * taken out; a task to wait for is added from the open tasks. Under them, the open tasks that wait
 * for this one. A task with an open dependency is dimmed on the board and not given to agents.
 */
function Dependencies({ t }: { t: RecordT }) {
  const all = useRecords("task");
  const patch = useStore((s) => s.patch);
  const edit = useStore((s) => s.edit);
  const anon = useAnon();
  const ids = list(t, "depends_on");
  const byId = useMemo(() => new Map(all.map((x) => [x.id, x])), [all]);
  const waitsForMe = useMemo(() => all.filter((x) => x.id !== t.id && !["done", "archived"].includes(str(x, "status")) && list(x, "depends_on").includes(t.id)), [all, t.id]);
  const candidates = useMemo(
    () =>
      all
        .filter((x) => x.id !== t.id && !ids.includes(x.id) && !["done", "archived"].includes(str(x, "status")))
        .sort((a, b) => Number(b.project === t.project) - Number(a.project === t.project) || title(a).localeCompare(title(b)))
        .map((x) => ({ value: x.id, label: anon.hidden(x.project) ? tr("Hidden task") : title(x) })),
    [all, t.id, t.project, ids.join(","), anon],
  );
  const set = (next: string[]) => patch(t.id, { depends_on: next.length ? next : null });
  const chip = (x: RecordT | undefined, id: string, removable: boolean) => {
    const status = str(x, "status") || "todo";
    const closed = ["done", "archived"].includes(status);
    return (
      <span key={id} className={clsx("inline-flex max-w-full items-center gap-1.5 rounded-lg border border-line-soft bg-raised py-0.5 pl-2 pr-1 text-xs", anonCls(anon.hidden(x?.project)))}>
        <span className="size-1.5 shrink-0 rounded-full" style={{ background: statusColor[status] }} />
        <button className={clsx("min-w-0 truncate text-left hover:text-accent", closed && "text-muted line-through")} onClick={() => x && edit(x.id)} data-tip={x ? statusLabel[status] : tr("No task with this id")}>
          {x ? title(x) : id}
        </button>
        {removable && (
          <button aria-label={tr("Remove this dependency")} data-tip={tr("Remove this dependency")} onClick={() => set(ids.filter((d) => d !== id))} className="grid size-4 place-items-center rounded text-faint hover:bg-hover hover:text-text">
            <X size={11} />
          </button>
        )}
      </span>
    );
  };
  return (
    <div className="space-y-1.5">
      <div className="flex flex-wrap items-center gap-1.5">
        {ids.map((d) => chip(byId.get(d), d, true))}
        {candidates.length > 0 && (
          <Select
            value=""
            onChange={(v) => v && set([...ids, v])}
            options={candidates}
            trigger={<span className="inline-flex h-6 items-center rounded-lg border border-dashed border-line px-2 text-xs text-muted hover:text-text">{tr("Add a task to wait for")}</span>}
          />
        )}
      </div>
      {waitsForMe.length > 0 && (
        <div className="flex flex-wrap items-center gap-1.5 text-xs text-faint">
          {tr("Waiting for this task:")}
          {waitsForMe.map((x) => chip(x, x.id, false))}
        </div>
      )}
    </div>
  );
}

/** An agent works on the task: who and until when, and a button that frees it. */
function ClaimNotice({ t }: { t: RecordT }) {
  const release = useReleaseClaim();
  const claim = claimOf(t);
  if (!claim) return null;
  return (
    <div data-rec={t.id} className="mt-3 flex items-center gap-2.5 rounded-xl border border-[color-mix(in_oklab,var(--accent)_35%,transparent)] bg-[color-mix(in_oklab,var(--accent)_8%,transparent)] px-3 py-2 text-sm">
      <Bot size={15} className="shrink-0 text-accent" />
      <span className="min-w-0 flex-1 text-muted">{tr("{agent} works on this task until {time}. Your edits are not blocked.", { agent: claim.by, time: claim.until })}</span>
      <Button size="sm" variant="ghost" onClick={() => void release(t)} data-tip={tr("Release the task: other agents can take it")}>
        {tr("Release")}
      </Button>
    </div>
  );
}

function TaskPanelBody({ id }: { id: string }) {
  const rec = useRecord(id)!;
  const anon = useAnon();
  const hide = anon.hidden(rec.project);
  const patch = useStore((s) => s.patch);
  const edit = useStore((s) => s.edit);
  const toast = useStore((s) => s.toast);
  const reload = useStore((s) => s.reload);
  const root = useStore((s) => s.snap?.root ?? "");
  const projects = useRecords("project");
  const groups = useRecords("group");
  const [mode, setMode] = useState<"read" | "edit">("read");
  const [draft, setDraft] = useState(rec.body);
  const baseHash = useRef(rec.hash);
  const dirty = mode === "edit" && draft !== rec.body;

  useEffect(() => {
    if (mode === "read") {
      setDraft(rec.body);
      baseHash.current = rec.hash;
    }
  }, [rec.body, rec.hash, mode]);

  const externalChange = mode === "edit" && rec.hash !== baseHash.current && rec.body !== draft;

  const saveBody = async () => {
    try {
      await api.update(id, {}, { body: draft, baseHash: baseHash.current });
      await reload();
      setMode("read");
      toast(tr("Description saved"), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
  };

  const projectOptions = useMemo(
    () => [{ value: "", label: tr("No project (global)") }, ...projects.map((p) => ({ value: p.id, label: anon.name(p) }))],
    [projects, anon, LOCALE],
  );
  const status = str(rec, "status") || "todo";
  const prio = str(rec, "priority") || "medium";
  const due = str(rec, "due");
  const color = taskColor[str(rec, "color")] ? str(rec, "color") : "";
  const icon = hasTaskIcon(str(rec, "icon")) ? str(rec, "icon") : "";
  // A group that no longer exists counts as no group.
  const group = groups.some((g) => g.id === str(rec, "group")) ? str(rec, "group") : "";
  const groupOptions = useMemo(
    () => [{ value: "", label: tr("No group") }, ...[...groups].sort((a, b) => title(a).localeCompare(title(b))).map((g) => ({ value: g.id, label: anon.hidden(g.project) ? tr("Hidden group") : title(g) }))],
    [groups, anon, LOCALE],
  );
  // Milestones of the task's project; the task's own stays listed even when it is closed.
  const allMilestones = useRecords("milestone");
  const milestones = useMemo(() => allMilestones.filter((m) => m.project === rec.project && (!["done", "dropped"].includes(str(m, "status")) || m.id === str(rec, "milestone"))), [allMilestones, rec]);
  const milestoneOptions = useMemo(() => [{ value: "", label: tr("No milestone") }, ...milestones.map((m) => ({ value: m.id, label: title(m) }))], [milestones, LOCALE]);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const removeTask = async () => {
    setConfirmDelete(false);
    try {
      await api.remove(id);
      edit(null);
      await reload();
      toast(tr("Task deleted — moved to Archive/Deleted"), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  useSpaceToConfirm(confirmDelete, removeTask);

  return (
    <>
      <div className="flex items-center gap-2 border-b border-line px-5 h-12 shrink-0">
        <span className={clsx("font-mono text-xs text-faint selectable", anonCls(hide))}>{rec.id}</span>
        <div className="ml-auto flex items-center gap-1">
          <IconButton label={tr("Open file in editor")} onClick={() => api.openInEditor(`${root}/${rec.path}`).catch((e) => toast(errorText(e), "error"))}>
            <ExternalLink size={15} />
          </IconButton>
          <IconButton label={tr("Archive")} onClick={() => patch(id, { status: "archived" }).then(() => toast(tr("Task archived"), "ok"))}>
            <Archive size={15} />
          </IconButton>
          <IconButton label={tr("Delete")} onClick={() => setConfirmDelete(true)}>
            <Trash2 size={15} />
          </IconButton>
          <IconButton label={tr("Close")} onClick={() => edit(null)}>
            <X size={16} />
          </IconButton>
        </div>
      </div>
      <div className={clsx("flex-1 overflow-y-auto px-6 pb-8", anonCls(hide))}>
        <motion.div initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} transition={{ delay: 0.05 }}>
          <TitleEditor value={title(rec)} onCommit={(v) => v.trim() && patch(id, { title: v.trim() })} />
          <ClaimNotice t={rec} />

          <div className="mt-3 grid grid-cols-[120px_minmax(0,1fr)] items-center gap-x-3 gap-y-2.5 text-sm">
            <span className="flex items-center gap-2 text-muted">
              <Gauge size={14} />{" "}{tr("Status")}
            </span>
            <Select
              value={status}
              onChange={(v) => patch(id, { status: v })}
              options={TASK_STATUSES.map((s) => ({ value: s, label: statusLabel[s], color: statusColor[s] }))}
              className="!w-56"
            />
            <span className="flex items-center gap-2 text-muted">
              <Hash size={14} />{" "}{tr("Priority")}
            </span>
            <Segmented
              wrap
              size="sm"
              value={prio}
              onChange={(v) => patch(id, { priority: v })}
              options={TASK_PRIORITIES.map((p) => ({
                value: p,
                label: priorityLabel[p],
                icon: <span className="size-1.5 rounded-full" style={{ background: priorityColor[p] }} />,
              }))}
            />
            <span className="flex items-center gap-2 text-muted">
              <PaletteIcon size={14} />{" "}{tr("Card color")}
            </span>
            <div className="flex items-center gap-1.5" role="radiogroup" aria-label={tr("Card color")}>
              <button
                role="radio"
                aria-checked={!color}
                data-tip={tr("Default card")}
                aria-label={tr("Default card")}
                onClick={() => color && patch(id, { color: null })}
                className={clsx("grid size-6 place-items-center rounded-full border text-faint transition-colors hover:text-text", !color ? "border-text text-text" : "border-line")}
              >
                <Ban size={13} />
              </button>
              {TASK_COLORS.map((c) => (
                <button
                  key={c}
                  role="radio"
                  aria-checked={color === c}
                  data-tip={taskColorLabel[c]}
                  aria-label={taskColorLabel[c]}
                  onClick={() => color !== c && patch(id, { color: c })}
                  className={clsx("size-6 rounded-full border-2 transition-transform hover:scale-110", color === c ? "border-text" : "border-transparent")}
                  style={{ background: taskColor[c] }}
                />
              ))}
            </div>
            <span className="flex items-center gap-2 self-start pt-1 text-muted">
              <Shapes size={14} />{" "}{tr("Icon")}
            </span>
            <div className="flex flex-wrap items-center gap-1" role="radiogroup" aria-label={tr("Icon")}>
              <button
                role="radio"
                aria-checked={!icon}
                data-tip={tr("No icon")}
                aria-label={tr("No icon")}
                onClick={() => icon && patch(id, { icon: null })}
                className={clsx("grid size-7 place-items-center rounded-lg border text-faint transition-colors hover:text-text", !icon ? "border-text text-text" : "border-transparent")}
              >
                <Ban size={13} />
              </button>
              {TASK_ICONS.map((name) => (
                <button
                  key={name}
                  role="radio"
                  aria-checked={icon === name}
                  data-tip={taskIconLabel[name]}
                  aria-label={taskIconLabel[name]}
                  onClick={() => icon !== name && patch(id, { icon: name })}
                  className={clsx("grid size-7 place-items-center rounded-lg border transition-colors hover:bg-hover hover:text-text", icon === name ? "border-accent bg-raised text-text" : "border-transparent text-muted")}
                >
                  <TaskIcon name={name} size={16} />
                </button>
              ))}
            </div>
            {groups.length > 0 && (
              <>
                <span className="flex items-center gap-2 text-muted">
                  <FolderIcon size={14} />{" "}{tr("Group")}
                </span>
                <Select value={group} options={groupOptions} className="!w-56" onChange={(v) => patch(id, { group: v || null })} />
              </>
            )}
            <span className="flex items-center gap-2 text-muted">
              <FolderKanban size={14} />{" "}{tr("Project")}
            </span>
            <Select
              value={rec.project ?? ""}
              options={projectOptions}
              className="!w-56"
              onChange={async (v) => {
                try {
                  await api.moveTask(id, v || null);
                  await reload();
                  toast(v ? tr("Task moved") : tr("Task moved to global tasks"), "ok");
                } catch (e) {
                  toast(errorText(e), "error");
                }
              }}
            />
            <span className="flex items-center gap-2 text-muted">
              <CalendarDays size={14} />{" "}{tr("Due")}
            </span>
            <div className="flex items-center gap-2">
              <DatePicker className="!w-64" clearable value={due.slice(0, 10)} onChange={(v) => patch(id, { due: v || null })} />
              {due && <span className={isOverdue(rec) ? "text-p1 text-xs" : "text-xs text-muted"}>{relDay(due)}</span>}
              {!due && (
                <Button size="sm" variant="ghost" onClick={() => patch(id, { due: today() })}>
                  {tr("Today")}
                </Button>
              )}
            </div>
            <span className="flex items-center gap-2 text-muted">
              <Tag size={14} />{" "}{tr("Tags")}
            </span>
            <InlineInput
              value={list(rec, "tags").join(", ")}
              placeholder={tr("bug, ui")}
              onCommit={(v) => {
                const tags = v.split(",").map((t) => t.trim()).filter(Boolean);
                patch(id, { tags: tags.length ? tags : null });
              }}
            />
            <span className="flex items-center gap-2 text-muted">
              <FileCode2 size={14} />{" "}{tr("Estimate")}
            </span>
            <InlineInput value={str(rec, "estimate")} placeholder={tr("2h, 3d")} className="!w-44" onCommit={(v) => patch(id, { estimate: v || null })} />
            <span className="flex items-center gap-2 text-muted">
              <Repeat2 size={14} />{" "}{tr("Repeat")}
            </span>
            <Select
              value={TASK_REPEATS.includes(str(rec, "repeat") as (typeof TASK_REPEATS)[number]) ? str(rec, "repeat") : ""}
              options={[{ value: "", label: tr("Does not repeat") }, ...TASK_REPEATS.map((r) => ({ value: r, label: repeatLabel[r] }))]}
              className="!w-56"
              onChange={(v) => patch(id, { repeat: v || null })}
            />
            {milestoneOptions.length > 1 && (
              <>
                <span className="flex items-center gap-2 text-muted">
                  <Flag size={14} />{" "}{tr("Milestone")}
                </span>
                <Select value={milestones.some((m) => m.id === str(rec, "milestone")) ? str(rec, "milestone") : ""} options={milestoneOptions} className="!w-56" onChange={(v) => patch(id, { milestone: v || null })} />
              </>
            )}
            <span className="flex items-center gap-2 self-start pt-1 text-muted">
              <Hourglass size={14} />{" "}{tr("Depends on")}
            </span>
            <Dependencies t={rec} />
          </div>

          {rec.issues.length > 0 && (
            <div className="mt-4 rounded-lg border border-[color-mix(in_oklab,var(--orange)_40%,transparent)] bg-[color-mix(in_oklab,var(--orange)_8%,transparent)] px-3 py-2 text-xs text-orange">
              {rec.issues.map((i) => (
                <div key={i}>{i}</div>
              ))}
            </div>
          )}

          <div className="mt-6 flex items-center justify-between">
            <span className="text-xs font-medium text-muted">{tr("Description")}</span>
            <Segmented
              size="sm"
              value={mode}
              onChange={(m) => {
                if (m === "edit") baseHash.current = rec.hash;
                setMode(m);
              }}
              options={[
                { value: "read", label: tr("Preview") },
                { value: "edit", label: tr("Markdown") },
              ]}
            />
          </div>
          <div className="mt-2">
            {mode === "read" ? (
              rec.body.trim() ? (
                <div onDoubleClick={() => setMode("edit")} className="rounded-xl border border-line-soft bg-bg/40 px-4 py-3">
                  <Markdown text={rec.body} />
                </div>
              ) : (
                <button onClick={() => setMode("edit")} className="w-full rounded-xl border border-dashed border-line px-4 py-6 text-sm text-faint hover:text-muted">
                  {tr("Add a description, acceptance criteria or notes")}
                </button>
              )
            ) : (
              <>
                {externalChange && (
                  <div className="mb-2 flex items-center gap-2 rounded-lg bg-[color-mix(in_oklab,var(--orange)_10%,transparent)] px-3 py-2 text-xs text-orange">
                    <AlertTriangle size={14} />{" "}{tr("This file changed on disk while you were editing. Saving will be refused; copy your text, then reload.")}
                  </div>
                )}
                <textarea
                  autoFocus
                  className="field min-h-[320px] font-mono !text-[12.5px]"
                  value={draft}
                  onChange={(e) => setDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.ctrlKey && isLetter(e, "s")) {
                      e.preventDefault();
                      saveBody();
                    }
                  }}
                />
                <div className="mt-2 flex items-center justify-end gap-2">
                  <span className="mr-auto text-xs text-faint">{tr("Ctrl S to save")}</span>
                  <Button size="sm" variant="ghost" onClick={() => (setDraft(rec.body), setMode("read"))}>
                    {tr("Discard")}
                  </Button>
                  <Button size="sm" variant="primary" disabled={!dirty} onClick={saveBody}>
                    {tr("Save description")}
                  </Button>
                </div>
              </>
            )}
          </div>

          <div className="mt-6 space-y-1 text-xs text-faint">
            <div className="font-mono selectable">{rec.path}</div>
            <div>
              {tr("Created {date}", { date: str(rec, "created") || "—" })}
              {str(rec, "updated") && ` · ${tr("updated {date}", { date: str(rec, "updated") })}`}
            </div>
          </div>
        </motion.div>
      </div>
      <Modal open={confirmDelete} onClose={() => setConfirmDelete(false)} title={tr("Delete this task?")} width={420}>
        <p className="px-5 pt-2 text-sm text-muted">
          {tx("The file moves to {folder}, so you can restore it from there.", { folder: <span className="font-mono text-text">Archive/Deleted/</span> })}
        </p>
        <div className="flex items-center justify-end gap-2 p-5">
          <SpaceHint action="delete" />
          <Button variant="ghost" onClick={() => setConfirmDelete(false)}>
            {tr("Keep task")}
          </Button>
          <Button variant="danger" onClick={removeTask}>
            {tr("Delete task")}
          </Button>
        </div>
      </Modal>
    </>
  );
}

function TitleEditor({ value, onCommit }: { value: string; onCommit: (v: string) => void }) {
  const [v, setV] = useState(value);
  useEffect(() => setV(value), [value]);
  return (
    <textarea
      rows={1}
      value={v}
      onChange={(e) => setV(e.target.value)}
      onBlur={() => v !== value && onCommit(v)}
      onKeyDown={(e) => {
        if (e.key === "Enter") {
          e.preventDefault();
          (e.target as HTMLTextAreaElement).blur();
        }
      }}
      className="display mt-5 w-full resize-none bg-transparent text-lg font-semibold leading-snug outline-none [field-sizing:content]"
    />
  );
}

/** Quick task creation (Ctrl+N). */
export function QuickTask() {
  const qt = useStore((s) => s.quickTask);
  const close = useStore((s) => s.closeQuickTask);
  const createRecord = useStore((s) => s.createRecord);
  const toast = useStore((s) => s.toast);
  const route = useStore((s) => s.route);
  const projects = useRecords("project");
  const group = useRecord(qt.group);
  const anon = useAnon();
  const [t, setT] = useState("");
  const [project, setProject] = useState("");
  const [priority, setPriority] = useState("medium");
  const [due, setDue] = useState("");
  const [another, setAnother] = useState(false);

  useEffect(() => {
    if (qt.open) {
      setT("");
      setDue("");
      setPriority("medium");
      setProject(qt.project ?? (route.view === "project" ? route.id ?? "" : ""));
    }
  }, [qt.open]); // eslint-disable-line

  const submit = async () => {
    if (!t.trim()) return;
    const rec = await createRecord("task", {
      title: t.trim(),
      project: project || null,
      priority,
      status: qt.status ?? "todo",
      group: group?.id ?? null,
      due: due || null,
    });
    if (rec) {
      toast(tr("Created {id}", { id: rec.id }), "ok");
      if (another) setT("");
      else close();
    }
  };

  return (
    <Modal open={qt.open} onClose={close} width={560}>
      <form
        className="p-5"
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        <input
          autoFocus
          value={t}
          onChange={(e) => setT(e.target.value)}
          placeholder={tr("What needs to be done?")}
          className="display w-full bg-transparent text-lg font-semibold outline-none placeholder:text-faint"
        />
        <div className="mt-4 grid grid-cols-3 gap-3">
          <div>
            <Label>{tr("Project")}</Label>
            <Select value={project} onChange={setProject} options={[{ value: "", label: tr("Global") }, ...projects.map((p) => ({ value: p.id, label: anon.name(p) }))]} />
          </div>
          <div>
            <Label>{tr("Priority")}</Label>
            <Select value={priority} onChange={setPriority} options={TASK_PRIORITIES.map((p) => ({ value: p, label: priorityLabel[p], color: priorityColor[p] }))} />
          </div>
          <div>
            <Label>{tr("Due")}</Label>
            <DatePicker clearable value={due} onChange={setDue} />
          </div>
        </div>
        <div className="mt-5 flex items-center gap-3">
          <label className="flex items-center gap-2 text-xs text-muted">
            <input type="checkbox" checked={another} onChange={(e) => setAnother(e.target.checked)} className="accent-[var(--accent)]" />
            {tr("Create another")}
          </label>
          <div className="ml-auto flex gap-2">
            <Button type="button" variant="ghost" onClick={close}>
              {tr("Cancel")}
            </Button>
            <Button type="submit" variant="primary" disabled={!t.trim()}>
              {tr("Create task")}
            </Button>
          </div>
        </div>
        <div className="mt-3 flex flex-wrap gap-2 empty:hidden">
          {qt.status && <Chip color={statusColor[qt.status]}>{tx("Will be added to {status}", { status: statusLabel[qt.status] })}</Chip>}
          {group && <Chip className={anonCls(anon.hidden(group.project))}>{tx("In the group {title}", { title: title(group) })}</Chip>}
        </div>
      </form>
    </Modal>
  );
}
