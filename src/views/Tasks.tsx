import {
  closestCorners,
  pointerWithin,
  type CollisionDetection,
  DndContext,
  DragOverlay,
  defaultDropAnimationSideEffects,
  type DropAnimation,
  KeyboardSensor,
  PointerSensor,
  useDroppable,
  useSensor,
  useSensors,
  useDraggable,
  type DragEndEvent,
  type DragMoveEvent,
  type DragOverEvent,
  type DragStartEvent,
} from "@dnd-kit/core";
import { SortableContext, sortableKeyboardCoordinates, useSortable, verticalListSortingStrategy, arrayMove } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import { animate, AnimatePresence, motion, useMotionValue, useReducedMotion, useSpring, useTransform, useVelocity, type MotionValue } from "motion/react";
import clsx from "clsx";
import { createPortal } from "react-dom";
import { SIDEBAR_DROP_ID } from "../components/Shell";
import { Archive, Ban, Bot, CalendarDays, Hourglass, Repeat2, Eye, ChevronLeft, ChevronRight, Columns3, List, Pencil, Plus, Search, Trash2, X } from "lucide-react";
import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errorText, type Fields, type RecordT } from "../lib/api";
import {
  BOARD_STATUSES,
  isOverdue,
  list,
  priorityColor,
  priorityLabel,
  relDay,
  statusColor,
  statusLabel,
  str,
  TASK_PRIORITIES,
  TASK_STATUSES,
  taskRank,
  title,
  today,
  taskCardStyle,
  taskColor,
  TASK_COLORS,
  taskColorLabel,
  claimOf,
  withNum,
  repeatLabel,
} from "../lib/meta";
import { useRecord, useRecords, useStore, whileWriting } from "../lib/store";
import { CARD_IN_AIR_Z, pauseAgentMotion } from "../lib/agentMotion";
import { anonCls, useAnon } from "../lib/anon";
import { Button, Chip, Empty, IconButton, Label, Modal, PageHeader, Segmented, Select, softSpring, SpaceHint, spring, Switch, useOutside, useSpaceToConfirm } from "../components/ui";
import { FolderIcon, TaskIcon } from "../components/TaskIcon";
import { ClaimBadge } from "../components/Claim";
import { waitingOn } from "../lib/focus";
import { bump, Heatmap, type DayCounts } from "../components/Heatmap";
import { LOCALE, capital, plural, tr, tx } from "../lib/i18n";

type Mode = "board" | "list" | "calendar";

/** The id of the group a task is kept in, or "" for a task outside groups. */
type GroupOf = (t: RecordT | undefined) => string;
/** What the views need to draw task folders. */
/** What the group editor was opened for. */
interface GroupForm {
  id?: string;
  column?: string;
}

interface FolderProps {
  /** Groups to draw, in the order of their names. */
  folders: RecordT[];
  groupOf: GroupOf;
  onEditGroup: (id: string) => void;
  /** Make a new group whose empty folder waits in this column. */
  onNewGroup: (column: string) => void;
}

export function Tasks({ projectId, embedded }: { projectId?: string; embedded?: boolean }) {
  const all = useRecords("task");
  const projects = useRecords("project");
  const groups = useRecords("group");
  const anon = useAnon();
  // The group editor: `{ id }` changes a group; without an id it makes a new one, whose empty
  // folder waits in `column` (the column whose plus was pressed).
  const [groupForm, setGroupForm] = useState<GroupForm | null>(null);
  const [mode, setMode] = useState<Mode>(() => useStore.getState().info?.settings.tasks_view || "board");
  const [project, setProject] = useState<string>(projectId ?? "all");
  const [prio, setPrio] = useState("all");
  const [q, setQ] = useState("");
  // Only the tasks an agent is working on now (a running claim, see claim_task).
  const [onlyClaimed, setOnlyClaimed] = useState(false);
  // Columns switched off in the Columns menu: their tasks stay as they are, only not drawn.
  // Remembered in settings.json for each workspace; Archived is off until the owner turns it on.
  const hiddenList = useStore((s) => s.info?.settings.hidden_columns?.[s.info.settings.workspace ?? ""]);
  const hidden = useMemo(() => new Set(hiddenList ?? ["archived"]), [hiddenList]);
  const setHidden = (next: Set<string>) => {
    const info = useStore.getState().info;
    if (!info) return;
    const list = COLUMN_IDS.filter((c) => next.has(c));
    const ws = info.settings.workspace ?? "";
    useStore.setState({ info: { ...info, settings: { ...info.settings, hidden_columns: { ...info.settings.hidden_columns, [ws]: list } } } });
    api.savePreferences({ hiddenColumns: list }).catch(() => undefined);
  };
  const openQuickTask = useStore((s) => s.openQuickTask);

  useEffect(() => {
    // Remembered in settings.json: the webview runs in private mode and keeps no storage.
    const info = useStore.getState().info;
    if (!info || info.settings.tasks_view === mode) return;
    useStore.setState({ info: { ...info, settings: { ...info.settings, tasks_view: mode } } });
    api.savePreferences({ tasksView: mode }).catch(() => undefined);
  }, [mode]);
  useEffect(() => setProject(projectId ?? "all"), [projectId]);

  const tasks = useMemo(() => {
    const ql = q.toLowerCase().trim();
    return all.filter((t) => {
      if (hidden.has(str(t, "status") || "todo")) return false;
      if (project === "global" && t.project) return false;
      if (project !== "all" && project !== "global" && t.project !== project) return false;
      if (prio !== "all" && str(t, "priority") !== prio) return false;
      if (onlyClaimed && !claimOf(t)) return false;
      if (ql && !(title(t).toLowerCase().includes(ql) || list(t, "tags").some((x) => x.toLowerCase().includes(ql)) || t.id.includes(ql))) return false;
      return true;
    });
  }, [all, project, prio, q, hidden, onlyClaimed]);
  const claimedCount = useMemo(() => all.filter((t) => claimOf(t)).length, [all]);

  // A task that names a group that no longer exists is a task outside groups.
  const groupOf = useMemo<GroupOf>(() => {
    const ids = new Set(groups.map((g) => g.id));
    return (t) => (ids.has(str(t, "group")) ? str(t, "group") : "");
  }, [groups]);
  // Folders on screen: every group with a task in the current filter, and groups that have no
  // task yet, so that something can be put into them. An empty folder is not shown while a
  // search or a priority filter is on: there it would only be noise.
  const folders = useMemo(() => {
    const shown = new Set(tasks.map(groupOf));
    const filled = new Set(all.filter((t) => str(t, "status") !== "archived").map(groupOf));
    const narrowed = prio !== "all" || q.trim() !== "" || onlyClaimed;
    const inScope = (g: RecordT) => project === "all" || (project === "global" ? !g.project : g.project === project);
    return groups.filter((g) => shown.has(g.id) || (!filled.has(g.id) && !narrowed && inScope(g))).sort((a, b) => title(a).localeCompare(title(b)));
  }, [groups, tasks, all, groupOf, prio, q, project, onlyClaimed]);
  const folderProps: FolderProps = { folders, groupOf, onEditGroup: (id) => setGroupForm({ id }), onNewGroup: (column) => setGroupForm({ column }) };

  const columns = useMemo(() => COLUMN_IDS.filter((c) => !hidden.has(c)), [hidden]);
  const projectName = useMemo(() => new Map(projects.map((p) => [p.id, title(p)])), [projects]);

  // Heatmaps follow the project filter only, so they show the pace of work, not the current search.
  const activity = useMemo(() => {
    const added: DayCounts = new Map();
    const closed: DayCounts = new Map();
    for (const t of all) {
      if (project === "global" && t.project) continue;
      if (project !== "all" && project !== "global" && t.project !== project) continue;
      bump(added, str(t, "created"));
      const status = str(t, "status");
      // Tasks closed before the app recorded `completed` fall back to their last change.
      if (status === "done") bump(closed, str(t, "completed") || str(t, "updated"));
      else if (status === "archived") bump(closed, str(t, "completed"));
    }
    return { added, closed };
  }, [all, project]);

  const toolbar = (
    <div className={clsx("flex flex-wrap items-center gap-2", embedded ? "px-0 pb-4" : "px-8 pb-4")}>
      <Segmented
        value={mode}
        onChange={setMode}
        options={[
          { value: "board", label: tr("Board"), icon: <Columns3 size={14} /> },
          { value: "list", label: tr("List"), icon: <List size={14} /> },
          { value: "calendar", label: tr("Calendar"), icon: <CalendarDays size={14} /> },
        ]}
      />
      <div className="relative ml-2">
        <Search size={14} className="absolute left-2.5 top-1/2 -translate-y-1/2 text-faint" />
        <input className="field !h-8 !w-56 !pl-8" placeholder={tr("Filter by title, tag, id")} value={q} onChange={(e) => setQ(e.target.value)} />
        {q && (
          <button className="absolute right-2 top-1/2 -translate-y-1/2 text-faint hover:text-text" onClick={() => setQ("")}>
            <X size={13} />
          </button>
        )}
      </div>
      {!projectId && (
        <Select
          value={project}
          onChange={setProject}
          className="!h-8 !w-48"
          options={[{ value: "all", label: tr("All projects") }, { value: "global", label: tr("Global tasks") }, ...projects.map((p) => ({ value: p.id, label: anon.name(p) }))]}
        />
      )}
      <Select
        value={prio}
        onChange={setPrio}
        className="!h-8 !w-40"
        options={[{ value: "all", label: tr("Any priority") }, ...TASK_PRIORITIES.map((p) => ({ value: p, label: priorityLabel[p], color: priorityColor[p] }))]}
      />
      <ColumnsMenu hidden={hidden} onChange={setHidden} />
      {(claimedCount > 0 || onlyClaimed) && (
        <Button
          size="sm"
          variant="ghost"
          icon={<Bot size={14} />}
          aria-pressed={onlyClaimed}
          data-tip={tr("Show only tasks an agent is working on")}
          onClick={() => setOnlyClaimed((v) => !v)}
          className={clsx(onlyClaimed && "bg-hover text-text")}
        >
          {tr("Taken by agents")}
          <span className="tabular text-faint">{claimedCount}</span>
        </Button>
      )}
      <span className="ml-auto text-xs tabular text-faint">{plural(tasks.length, "task")}</span>
    </div>
  );

  return (
    <div className={clsx("flex min-h-0 flex-col", embedded ? "" : "h-full")}>
      {!embedded && (
        <PageHeader
          title={tr("Tasks")}
          subtitle={tr("Every card is a Markdown file. Changes here are written straight to disk.")}
          actions={
            <Button variant="primary" icon={<Plus size={15} />} onClick={() => openQuickTask({ project: projectId ?? (project.startsWith("all") || project === "global" ? null : project) })}>
              {tr("New task")}
            </Button>
          }
        />
      )}
      {toolbar}
      {all.length > 0 && (
        <div className={clsx("grid shrink-0 grid-cols-2 gap-3 pb-4", embedded ? "" : "px-8")}>
          <Heatmap title={tr("Tasks added")} counts={activity.added} noun={{ one: "task", none: tr("No tasks") }} color="var(--accent)" />
          <Heatmap title={tr("Tasks closed")} counts={activity.closed} noun={{ one: "task", none: tr("No tasks") }} color="var(--ok)" />
        </div>
      )}
      <AnimatePresence mode="wait">
        <motion.div
          key={mode}
          initial={{ opacity: 0, y: 6 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -4, transition: { duration: 0.1 } }}
          transition={{ duration: 0.22, ease: [0.22, 1, 0.36, 1] }}
          className={clsx("min-h-0 flex-1", embedded ? "" : "px-8 pb-6")}
        >
          {all.length === 0 ? (
            <Empty title={tr("No tasks yet")} action={<Button variant="primary" onClick={() => openQuickTask()}>{tr("Create the first task")}</Button>}>
              {tr("Tasks are Markdown files in each project's Tasks folder, or in Tasks/Global.")}
            </Empty>
          ) : mode === "board" ? (
            <Board tasks={tasks} columns={columns} {...folderProps} projectName={projectName} showProject={!projectId} />
          ) : mode === "list" ? (
            <ListView tasks={tasks} {...folderProps} projectName={projectName} showProject={!projectId} />
          ) : (
            <CalendarView tasks={tasks} />
          )}
        </motion.div>
      </AnimatePresence>
      <GroupEditor form={groupForm} onClose={() => setGroupForm(null)} project={project === "all" || project === "global" ? null : project} />
    </div>
  );
}

// ------------------------------------------------------------------ columns menu

/**
 * Which board columns are drawn. Switching a column off hides it and its tasks on this page (board,
 * list and calendar); the tasks themselves do not change. The last shown column cannot be switched off.
 */
function ColumnsMenu({ hidden, onChange }: { hidden: Set<string>; onChange: (next: Set<string>) => void }) {
  const [open, setOpen] = useState(false);
  const btn = useRef<HTMLSpanElement>(null);
  const pop = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState({ top: 0, left: 0 });
  useOutside(pop, () => setOpen(false), open);
  useLayoutEffect(() => {
    if (!open || !btn.current) return;
    const r = btn.current.getBoundingClientRect();
    setPos({ top: r.bottom + 6, left: r.left });
  }, [open]);
  const shown = COLUMN_IDS.length - hidden.size;
  const toggle = (c: string) => {
    const next = new Set(hidden);
    if (next.has(c)) next.delete(c);
    else next.add(c);
    onChange(next);
  };
  return (
    <>
      <span ref={btn} className="ml-1">
      <Button
        size="sm"
        variant="ghost"
        icon={<Eye size={14} />}
        onClick={(e) => {
          e.stopPropagation();
          setOpen((o) => !o);
        }}
        aria-expanded={open}
        className={clsx(open && "bg-hover text-text")}
      >
        {tr("Columns")}
        {hidden.size > 0 && <span className="tabular text-faint">{shown}/{COLUMN_IDS.length}</span>}
      </Button>
      </span>
      {createPortal(
        <AnimatePresence>
          {open && (
            <motion.div
              ref={pop}
              initial={{ opacity: 0, y: -4, scale: 0.97 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: -4, scale: 0.98, transition: { duration: 0.1 } }}
              transition={spring}
              className="fixed z-[100] w-60 rounded-xl border border-line bg-surface p-1 shadow-[var(--shadow-pop)]"
              style={{ top: pos.top, left: pos.left, transformOrigin: "top left" }}
              onClick={(e) => e.stopPropagation()}
            >
              <p className="px-2.5 pb-1 pt-1.5 text-xs text-faint">{tr("Shown columns. Hidden tasks are not changed.")}</p>
              {COLUMN_IDS.map((c) => {
                const on = !hidden.has(c);
                const last = on && shown === 1;
                return (
                  <div
                    key={c}
                    onClick={() => !last && toggle(c)}
                    data-tip={last ? tr("At least one column stays shown") : undefined}
                    className={clsx("flex h-8 items-center gap-2.5 rounded-lg px-2.5 text-sm", last ? "opacity-60" : "cursor-pointer hover:bg-hover")}
                  >
                    <span className="size-2 shrink-0 rounded-full" style={{ background: statusColor[c] }} />
                    <span className={clsx("flex-1", on ? "text-text" : "text-muted")}>{statusLabel[c]}</span>
                    <span onClick={(e) => e.stopPropagation()} className={clsx(last && "pointer-events-none")}>
                      <Switch on={on} onChange={() => toggle(c)} label={tr("Show {status}", { status: statusLabel[c] })} />
                    </span>
                  </div>
                );
              })}
              {hidden.size > 0 && (
                <button onClick={() => onChange(new Set())} className="mt-1 flex h-8 w-full items-center rounded-lg border-t border-line-soft px-2.5 text-sm text-muted hover:bg-hover hover:text-text">
                  {tr("Show all columns")}
                </button>
              )}
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
}

// ------------------------------------------------------------------ groups

/** Creates a task group, or renames, recolours and deletes an existing one. */
function GroupEditor({ form, onClose, project }: { form: GroupForm | null; onClose: () => void; project: string | null }) {
  const patch = useStore((s) => s.patch);
  const createRecord = useStore((s) => s.createRecord);
  const reload = useStore((s) => s.reload);
  const toast = useStore((s) => s.toast);
  // Kept while the window closes, so its texts do not change on the way out.
  const [id, setId] = useState<string | undefined>();
  const group = useRecord(id);
  const [name, setName] = useState("");
  const [color, setColor] = useState("");
  useEffect(() => {
    if (!form) return;
    const rec = useStore.getState().snap?.records.find((r) => r.id === form.id);
    setId(rec?.id);
    setName(rec ? title(rec) : "");
    setColor(rec && taskColor[str(rec, "color")] ? str(rec, "color") : "");
  }, [form]);

  const save = async () => {
    const text = name.trim();
    if (!text) return;
    if (id) await patch(id, { title: text, color: color || null });
    else if (await createRecord("group", { title: text, project, color: color || null, column: form?.column ?? null })) toast(tr("Group created: {text}", { text }), "ok");
    onClose();
  };
  const remove = async () => {
    if (!id) return;
    onClose();
    try {
      await whileWriting(() => api.remove(id));
      toast(tr("Group deleted. Its tasks are still on the board."), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
    await reload();
  };

  return (
    <Modal open={!!form} onClose={onClose} title={id ? tr("Edit group") : tr("New group")} width={440}>
      <form
        className="space-y-4 p-5"
        onSubmit={(e) => {
          e.preventDefault();
          void save();
        }}
      >
        <div>
          <Label>{tr("Name")}</Label>
          <input autoFocus className="field" value={name} onChange={(e) => setName(e.target.value)} placeholder={tr("Release checklist")} />
        </div>
        <div>
          <Label>{tr("Folder color")}</Label>
          <div className="flex items-center gap-1.5" role="radiogroup" aria-label={tr("Folder color")}>
            <button
              type="button"
              role="radio"
              aria-checked={!color}
              data-tip={tr("Default folder")}
              aria-label={tr("Default folder")}
              onClick={() => setColor("")}
              className={clsx("grid size-6 place-items-center rounded-full border text-faint transition-colors hover:text-text", !color ? "border-text text-text" : "border-line")}
            >
              <Ban size={13} />
            </button>
            {TASK_COLORS.map((c) => (
              <button
                key={c}
                type="button"
                role="radio"
                aria-checked={color === c}
                data-tip={taskColorLabel[c]}
                aria-label={taskColorLabel[c]}
                onClick={() => setColor(c)}
                className={clsx("size-6 rounded-full border-2 transition-transform hover:scale-110", color === c ? "border-text" : "border-transparent")}
                style={{ background: taskColor[c] }}
              />
            ))}
          </div>
        </div>
        {group && <p className="text-xs text-faint">{tr("Deleting a group keeps its tasks: they only leave the folder.")}</p>}
        <div className="flex items-center gap-2">
          {group && (
            <Button type="button" variant="danger" onClick={remove}>
              {tr("Delete group")}
            </Button>
          )}
          <div className="ml-auto flex gap-2">
            <Button type="button" variant="ghost" onClick={onClose}>
              {tr("Cancel")}
            </Button>
            <Button type="submit" variant="primary" disabled={!name.trim()}>
              {id ? tr("Save group") : tr("Create group")}
            </Button>
          </div>
        </div>
      </form>
    </Modal>
  );
}

/** The place of a group's folder in the list view; on the board the place is the column. */
const LIST_PLACE = "list";

/**
 * Where the folders of a group are open: each column of the board and the list have a folder
 * of their own, and each is opened by itself. The answer is in the group's file (`open`), so a
 * folder stays as it was left: after a restart, and on another computer the workspace is synced to.
 */
const openPlaces = (group: RecordT) => list(group, "open");
const isOpen = (group: RecordT, place: string) => openPlaces(group).includes(place);

/** Opens a closed folder and closes an open one. A group with no open folder has no `open` field. */
function useToggleFolder() {
  const patch = useStore((s) => s.patch);
  return (group: RecordT, place: string) => {
    const rest = openPlaces(group).filter((p) => p !== place);
    const next = isOpen(group, place) ? rest : [...rest, place];
    void patch(group.id, { open: next.length ? next : null });
  };
}

/** The row of a folder: click it to open or close the folder. Used by the board and the list. */
function FolderHead({ group, count, open, target, onToggle, onAdd, onEdit }: { group: RecordT; count: number; open: boolean; target?: boolean; onToggle: () => void; onAdd?: () => void; onEdit: () => void }) {
  const hide = useAnon().hidden(group.project);
  const color = taskColor[str(group, "color")] ?? "var(--muted)";
  const action = (run: () => void) => (e: React.MouseEvent) => {
    e.stopPropagation();
    run();
  };
  return (
    <div
      role="button"
      tabIndex={0}
      aria-expanded={open}
      data-rec={group.id}
      onClick={onToggle}
      onKeyDown={(e) => {
        if (e.target !== e.currentTarget || (e.key !== "Enter" && e.key !== " ")) return;
        e.preventDefault();
        onToggle();
      }}
      className={clsx(
        "group/folder relative flex h-9 items-center gap-2 rounded-xl border px-2.5 text-sm outline-none transition-[border-color,background] duration-150 focus-visible:border-accent",
        target ? "border-accent bg-[color-mix(in_oklab,var(--accent)_12%,var(--raised))]" : "border-line bg-raised hover:border-faint",
      )}
    >
      {/* The folder opens for a card that is held over it, and for the click that opens it. */}
      <motion.span className="shrink-0" style={{ color }} animate={{ scale: target ? 1.2 : 1 }} transition={spring}>
        <FolderIcon state={open || target ? "open" : "closed"} />
      </motion.span>
      <span className={clsx("min-w-0 flex-1 truncate font-medium", anonCls(hide))}>{title(group)}</span>
      <span className="shrink-0 text-xs tabular text-faint">{count}</span>
      {/* The actions lie over the end of the row, so the name keeps its full width in a narrow column. */}
      <span className="absolute inset-y-0 right-1 hidden items-center rounded-r-xl bg-raised pl-1 group-hover/folder:flex group-focus-within/folder:flex">
        {onAdd && (
          <IconButton label={tr("Add a task to this group")} className="size-6" onClick={action(onAdd)}>
            <Plus size={13} />
          </IconButton>
        )}
        <IconButton label={tr("Edit group")} className="size-6" onClick={action(onEdit)}>
          <Pencil size={12} />
        </IconButton>
      </span>
    </div>
  );
}

// ------------------------------------------------------------------ board

function orderOf(t: RecordT): number | undefined {
  const o = t.fm.order;
  return typeof o === "number" ? o : undefined;
}

function sortColumn(ts: RecordT[]): RecordT[] {
  return [...ts].sort((a, b) => {
    const oa = orderOf(a);
    const ob = orderOf(b);
    if (oa != null && ob != null) return oa - ob;
    if (oa != null) return -1;
    if (ob != null) return 1;
    return taskRank(a) - taskRank(b) || str(a, "created").localeCompare(str(b, "created"));
  });
}

/**
 * The whole column is a drop target: whatever is under the pointer wins.
 * Over a card -> that card (insert at its position); over empty column space -> the column (append).
 * Only when the pointer is outside every column do we fall back to the nearest corners.
 */
/** Every column the board can show, in board order; the Columns menu switches each on or off. */
const COLUMN_IDS: string[] = [...BOARD_STATUSES, "archived"];

/** Drop areas shown in the sidebar while a card is dragged. */
const ZONE_ARCHIVE = "zone:archive";
const ZONE_DELETE = "zone:delete";
const isZone = (id: unknown) => String(id).startsWith("zone:");

/** What the dragged card was last over. Only one board is dragged at a time. */
let lastOver: string | null = null;

/**
 * The drop target is whatever is under the pointer. While the pointer is between targets (the
 * gaps between columns, the strip next to the sidebar, above the board) the card stays with its
 * last target.
 *
 * It must NOT fall back to "the nearest card" there: the nearest card can be in another column,
 * the card then moves to that column, the layout shifts, another card becomes the nearest, and
 * the board re-renders in an endless loop until React gives up and the whole window goes blank.
 */
const boardCollision: CollisionDetection = (args) => {
  const targets = args.droppableContainers.filter((c) => !isZone(c.id));
  // Keyboard dragging has no pointer; the nearest card is the only sensible target there.
  if (!args.pointerCoordinates) return closestCorners({ ...args, droppableContainers: targets });
  const hits = pointerWithin(args);
  if (hits.length) {
    const pick = hits.find((h) => !COLUMN_IDS.includes(String(h.id))) ?? hits[0];
    lastOver = String(pick.id);
    return [pick];
  }
  // A sidebar drop area counts only while the pointer is on it.
  if (lastOver && !isZone(lastOver) && targets.some((c) => String(c.id) === lastOver)) return [{ id: lastOver }];
  return [];
};

/**
 * Archive (grey) and delete (red) drop areas, drawn over the sidebar for the duration of a drag.
 * Only while the sidebar is shown: a folded sidebar has no room for them, and areas that cannot
 * be seen only catch cards meant for the first column.
 */
function SidebarDropZones() {
  const host = typeof document === "undefined" ? null : document.getElementById(SIDEBAR_DROP_ID);
  if (!host) return null;
  return createPortal(
    <motion.div
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.15 }}
      className="absolute inset-0 flex flex-col gap-2 bg-panel p-2"
    >
      <DropZone id={ZONE_ARCHIVE} icon={<Archive size={20} />} label={tr("Archive")} hint={tr("Drop here to archive the task")} color="var(--muted)" />
      <DropZone id={ZONE_DELETE} icon={<Trash2 size={20} />} label={tr("Delete")} hint={tr("Drop here to delete — you will be asked to confirm")} color="var(--p1)" />
    </motion.div>,
    host,
  );
}

function DropZone({ id, icon, label, hint, color }: { id: string; icon: ReactNode; label: string; hint: string; color: string }) {
  const { setNodeRef, isOver } = useDroppable({ id });
  return (
    <div
      ref={setNodeRef}
      className="flex flex-1 flex-col items-center justify-center gap-1.5 rounded-2xl border-2 border-dashed px-4 text-center transition-[background,transform,border-color] duration-150"
      style={{
        color,
        borderColor: `color-mix(in oklab, ${color} ${isOver ? 90 : 45}%, transparent)`,
        background: `color-mix(in oklab, ${color} ${isOver ? 22 : 8}%, var(--panel))`,
        transform: isOver ? "scale(0.98)" : undefined,
      }}
    >
      {icon}
      <span className="text-sm font-semibold">{label}</span>
      <span className="text-xs opacity-80">{hint}</span>
    </div>
  );
}

/**
 * How long the held card must stay over another column before that column makes room for it.
 * A card that is only carried across a column on its way further does not touch it: without
 * the wait every column on the way opened a gap and closed it again, as if the card hit it.
 */
const HOP_MS = 140;

/**
 * A folder without a single task waits in the column it was made in (`column` of the group).
 * A group made elsewhere (in the list, by an agent) names none, and waits in this one.
 */
const EMPTY_FOLDER_COLUMN = "todo";

/** A folder is a drop target of its own, one for every column it is shown in. */
const FOLDER_PREFIX = "folder:";
const folderId = (status: string, group: string) => `${FOLDER_PREFIX}${status}:${group}`;
function folderOf(id: unknown): { status: string; group: string } | null {
  const text = String(id);
  if (!text.startsWith(FOLDER_PREFIX)) return null;
  const rest = text.slice(FOLDER_PREFIX.length);
  const cut = rest.indexOf(":");
  return { status: rest.slice(0, cut), group: rest.slice(cut + 1) };
}

type Cols = Record<string, string[]>;
const colOf = (c: Cols, id: string) => (id in c ? id : folderOf(id)?.status ?? Object.keys(c).find((k) => c[k].includes(id)));

/** The board with card `id` moved to the column of `overId` (at that card's place, or at the end). */
function hop(c: Cols, id: string, overId: string): Cols {
  const from = colOf(c, id);
  const to = colOf(c, overId);
  if (!from || !to || from === to) return c;
  const dst = [...c[to]];
  dst.splice(overId in c ? dst.length : Math.max(0, dst.indexOf(overId)), 0, id);
  return { ...c, [from]: c[from].filter((x) => x !== id), [to]: dst };
}

function Board({ tasks, columns, folders, groupOf, onEditGroup, onNewGroup, projectName, showProject }: { tasks: RecordT[]; columns: string[]; projectName: Map<string, string>; showProject: boolean } & FolderProps) {
  const reload = useStore((s) => s.reload);
  const toast = useStore((s) => s.toast);
  const openQuickTask = useStore((s) => s.openQuickTask);
  const toggleFolder = useToggleFolder();
  const byId = useMemo(() => new Map(tasks.map((t) => [t.id, t])), [tasks]);
  // Every task, the hidden and filtered ones too: a card waits for its open dependencies wherever they are.
  const everyTask = useRecords("task");
  const waiting = useMemo(() => {
    const all = new Map(everyTask.map((t) => [t.id, t]));
    const out = new Map<string, string>();
    for (const t of tasks) {
      const open = waitingOn(t, all);
      if (open.length) out.set(t.id, open.map(title).join("\n"));
    }
    return out;
  }, [tasks, everyTask]);
  const groupOfId = (id: string) => groupOf(byId.get(id));
  // Per column: its folders, the number of its tasks, and the cards that can be seen and sorted.
  // The cards of a closed folder are not among them. Cards of open folders come first, folder by
  // folder, then the cards outside folders: the same order as on screen.
  // A group gets a folder in a column only for two cards or more there: one card of a group is
  // drawn as an ordinary card of the column (it stays in its group), so it is not hidden behind
  // a folder with a single thing in it. A group with no task at all keeps its empty folder.
  const layout = useMemo(() => {
    const cards: Cols = {};
    const shown: Record<string, { group: RecordT; count: number }[]> = {};
    const foldered: Record<string, Set<string>> = {};
    const counts: Record<string, number> = {};
    const filled = new Set(tasks.map(groupOf));
    // An empty folder waits in its own column; if that one is switched off, in "To do" or the first shown.
    const fallback = columns.includes(EMPTY_FOLDER_COLUMN) ? EMPTY_FOLDER_COLUMN : columns[0];
    const home = (g: RecordT) => (columns.includes(str(g, "column")) ? str(g, "column") : fallback);
    for (const s of columns) {
      const inCol = sortColumn(tasks.filter((t) => (str(t, "status") || "todo") === s));
      counts[s] = inCol.length;
      shown[s] = folders
        .map((group) => ({ group, count: inCol.filter((t) => groupOf(t) === group.id).length }))
        .filter((f) => f.count > 1 || (f.count === 0 && s === home(f.group) && !filled.has(f.group.id)));
      foldered[s] = new Set(shown[s].map((f) => f.group.id));
      const open = shown[s].filter((f) => isOpen(f.group, s));
      cards[s] = [...open.flatMap((f) => inCol.filter((t) => groupOf(t) === f.group.id)), ...inCol.filter((t) => !foldered[s].has(groupOf(t)))].map((t) => t.id);
    }
    return { cards, shown, counts, foldered };
  }, [tasks, columns, folders, groupOf]);
  /** Where a card stands in a column: the group whose folder it is drawn in, or "" for a plain card. */
  const areaIn = (col: string | undefined, id: string) => {
    const group = groupOfId(id);
    return col && layout.foldered[col]?.has(group) ? group : "";
  };
  const base = layout.cards;
  const [cols, setCols] = useState(base);
  const sidebarShown = useStore((s) => !s.info?.settings.sidebar_collapsed);
  const [activeId, setActiveId] = useState<string | null>(null);
  // Column under the pointer (whether over a card or over empty space) — highlighted as a whole.
  const [overCol, setOverCol] = useState<string | null>(null);
  // Folder under the held card: it opens to take the card.
  const [overFolder, setOverFolder] = useState<string | null>(null);
  // Where a card carried into another column was put there: a folder's group id, or "" among plain cards.
  // `null` while the card is still in its own column and drawn in its own place.
  const [hopGroup, setHopGroup] = useState<string | null>(null);
  // The group the held card gets when it is dropped now ("" = none): the group of the card or
  // folder it was last over. A card that was drawn as a plain card keeps its own group among
  // plain cards; one taken out of a folder leaves its group there.
  const dropGroup = useRef("");
  // The place it lands in: the folder of a group, or "" among the plain cards of the column.
  const dropArea = useRef("");
  // The group the held card keeps when it is put among plain cards.
  const keepGroup = useRef("");
  // The folder that is held: a folder is dragged to another column with the cards it has there.
  const [heldFolder, setHeldFolder] = useState<{ status: string; group: string } | null>(null);
  // A card dropped on a sidebar area, or a folder dropped on another column, leaves its place:
  // it must not fly back there first.
  const [flyHome, setFlyHome] = useState(true);
  // While a card is held, changes from outside are drawn without motion: the board is already moving.
  const dragging = !!activeId || !!heldFolder;
  // The board follows the files, but not while something is held: a reload in the middle of a
  // drag put the held card back into its old column, and the drag seemed to stop or the card
  // went back on drop. What changed meanwhile is drawn when the drag ends.
  // Set during render, not in an effect: the new cards are drawn in the same pass (an opening
  // folder gets its cards at once, and agentMotion measures the change in one frame).
  const [drawnBase, setDrawnBase] = useState(base);
  if (!dragging && drawnBase !== base) {
    setDrawnBase(base);
    setCols(base);
  }
  useEffect(() => {
    pauseAgentMotion(dragging);
    return () => pauseAgentMotion(false);
  }, [dragging]);

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 5 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );

  const findCol = (id: string) => colOf(cols, id);
  const hopTimer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(hopTimer.current), []);

  // Card dropped on "Delete": waiting for confirmation.
  const [deleting, setDeleting] = useState<{ id: string; title: string } | null>(null);
  /** Archive or delete a card: take it off the board at once, then write the change. */
  const leaveBoard = async (id: string, name: string, remove: boolean) => {
    useStore.setState((st) =>
      st.snap
        ? {
            snap: {
              ...st.snap,
              records: remove ? st.snap.records.filter((r) => r.id !== id) : st.snap.records.map((r) => (r.id === id ? { ...r, fm: { ...r.fm, status: "archived" } } : r)),
            },
          }
        : {},
    );
    try {
      await whileWriting<unknown>(() => (remove ? api.remove(id) : api.update(id, { status: "archived" })));
      toast(remove ? tr("Deleted: {name} — moved to Archive/Deleted", { name }) : tr("Archived: {name}", { name }), "ok");
    } catch (err) {
      toast(errorText(err), "error");
    }
    await reload();
  };
  const confirmDelete = () => {
    if (!deleting) return;
    const d = deleting;
    setDeleting(null);
    void leaveBoard(d.id, d.title, true);
  };
  useSpaceToConfirm(!!deleting, confirmDelete);

  /**
   * Apply file changes to the in-memory snapshot at once (so every card stays exactly where it
   * was dropped), then write the files.
   */
  const write = async (writes: Map<string, Fields>, moved: RecordT, to: string) => {
    useStore.setState((st) =>
      st.snap
        ? { snap: { ...st.snap, records: st.snap.records.map((r) => (writes.has(r.id) ? { ...r, fm: { ...r.fm, ...writes.get(r.id) } } : r)) } }
        : {},
    );
    try {
      await whileWriting(() => Promise.all([...writes].map(([x, changes]) => api.update(x, changes))));
      if (to === "done" && str(moved, "status") !== "done") toast(tr("Done: {title}", { title: title(moved) }), "ok");
    } catch (err) {
      toast(errorText(err), "error");
    }
    await reload();
  };

  /** A card dropped on a folder joins its group, takes the folder's column and goes to the end. */
  const intoFolder = async (task: RecordT, folder: { status: string; group: string }) => {
    const changes: Fields = {};
    if (groupOf(task) !== folder.group) changes.group = folder.group;
    if ((str(task, "status") || "todo") !== folder.status) changes.status = folder.status;
    if (!Object.keys(changes).length) return;
    const orders = tasks
      .filter((t) => t.id !== task.id && (str(t, "status") || "todo") === folder.status && groupOf(t) === folder.group)
      .map(orderOf)
      .filter((o) => o != null);
    // Among cards that were never sorted by hand, this one is sorted like them: by priority.
    changes.order = orders.length ? Math.max(...orders) + 10 : null;
    await write(new Map([[task.id, changes]]), task, folder.status);
  };

  /** A folder dropped on another column: its cards of the old column take the new column's status. */
  const moveFolder = async (folder: { status: string; group: string }, to: string) => {
    const moved = tasks.filter((t) => groupOf(t) === folder.group && (str(t, "status") || "todo") === folder.status);
    // Drawn at once; the core then writes the same change to the files (`Workspace::move_group`).
    useStore.setState((st) =>
      st.snap
        ? {
            snap: {
              ...st.snap,
              records: st.snap.records.map((r) => {
                if (moved.some((t) => t.id === r.id)) return { ...r, fm: { ...r.fm, status: to } };
                if (r.id !== folder.group) return r;
                const open = openPlaces(r);
                return { ...r, fm: { ...r.fm, ...(moved.length ? {} : { column: to }), ...(open.includes(folder.status) ? { open: [...open.filter((p) => p !== folder.status && p !== to), to] } : {}) } };
              }),
            },
          }
        : {},
    );
    try {
      await whileWriting(() => api.moveGroup(folder.group, folder.status, to));
      if (moved.length) toast(tr("Moved to {status}: {count}", { status: statusLabel[to], count: plural(moved.length, "task") }), "ok");
    } catch (err) {
      toast(errorText(err), "error");
    }
    await reload();
  };

  // Drag offset drives the card's tilt; `lift` is how far the card is off the board (0 flat, 1 held).
  // See TiltCard.
  const dragX = useMotionValue(0);
  const dragY = useMotionValue(0);
  const lift = useMotionValue(0);
  /** Lay the held card flat again, finishing before it reaches its slot. */
  const settle = () => animate(lift, 0, { duration: SETTLE_MS / 1000, ease: DROP_CURVE });
  /** The card is no longer held: forget everything that belonged to the drag. */
  const release = () => {
    settle();
    window.clearTimeout(hopTimer.current);
    setActiveId(null);
    setHeldFolder(null);
    setOverCol(null);
    setOverFolder(null);
    setHopGroup(null);
  };
  const onStart = (e: DragStartEvent) => {
    const id = String(e.active.id);
    lastOver = null;
    setFlyHome(true);
    const folder = folderOf(id);
    if (folder) {
      setHeldFolder(folder);
      setOverCol(folder.status);
      return;
    }
    dropGroup.current = groupOfId(id);
    dropArea.current = areaIn(findCol(id), id);
    keepGroup.current = dropArea.current ? "" : groupOfId(id);
    dragX.jump(0);
    dragY.jump(0);
    lift.jump(0);
    animate(lift, 1, spring);
    setActiveId(id);
    setOverCol(findCol(id) ?? null);
  };
  const onOver = (e: DragOverEvent) => {
    const { active, over } = e;
    const overId = over ? String(over.id) : null;
    // A held folder only shows which column it is over: nothing makes room for it.
    if (folderOf(active.id)) return setOverCol(overId && !isZone(overId) ? findCol(overId) ?? null : null);
    const folder = overId ? folderOf(overId) : null;
    setOverCol(overId ? findCol(overId) ?? null : null);
    setOverFolder(folder ? overId : null);
    window.clearTimeout(hopTimer.current);
    if (!overId || isZone(overId)) return;
    const id = String(active.id);
    // A folder takes the card as it is: the board does not make room for it.
    if (folder) {
      dropGroup.current = folder.group;
      dropArea.current = folder.group;
      return;
    }
    // Over a card in a folder: that folder. Over a plain card or the free space of a column: among
    // the plain cards. Over its own slot: no news.
    if (overId !== id) {
      dropArea.current = overId in cols ? "" : areaIn(findCol(overId), overId);
      dropGroup.current = dropArea.current || keepGroup.current;
    }
    const to = findCol(overId);
    if (!to || findCol(id) === to) return;
    const group = dropArea.current;
    // The column makes room only when the card stays over it (see HOP_MS).
    hopTimer.current = window.setTimeout(() => {
      setCols((c) => hop(c, id, overId));
      setHopGroup(group);
    }, HOP_MS);
  };
  const onEnd = async (e: DragEndEvent) => {
    release();
    const { active, over } = e;
    const held = folderOf(active.id);
    if (held) {
      // Whatever the folder was dropped on, a card, another folder or free space, names a column.
      const to = over && !isZone(over.id) ? findCol(String(over.id)) : undefined;
      if (!to || to === held.status) return;
      setFlyHome(false);
      await moveFolder(held, to);
      return;
    }
    if (!over) return setCols(base);
    const id = String(active.id);
    const task = byId.get(id);
    if (isZone(over.id)) {
      setFlyHome(false);
      setCols(base);
      if (!task) return;
      // Deleting asks first; the card waits in its column until the answer.
      if (over.id === ZONE_DELETE) setDeleting({ id, title: title(task) });
      else await leaveBoard(id, title(task), false);
      return;
    }
    if (!task) return setCols(base);
    const folder = folderOf(over.id);
    if (folder) {
      setCols(base);
      await intoFolder(task, folder);
      return;
    }
    // A card dropped before its wait over a new column ended goes to that column all the same.
    const placed = hop(cols, id, String(over.id));
    const col = colOf(placed, id);
    if (!col) return;
    let ids = placed[col];
    const overIdx = ids.indexOf(String(over.id));
    const curIdx = ids.indexOf(id);
    // After a move to another column the card already stands at the place it was dropped on.
    if (placed === cols && overIdx >= 0 && overIdx !== curIdx) ids = arrayMove(ids, curIdx, overIdx);
    if (placed !== cols || ids !== placed[col]) setCols({ ...placed, [col]: ids });
    const group = dropGroup.current;
    const groupChanged = group !== groupOf(task);
    const statusChanged = (str(task, "status") || "todo") !== col;
    // The card is ordered among the cards it now stands with: its folder, or the plain cards.
    const area = dropArea.current;
    const peers = ids.filter((x) => x === id || areaIn(col, x) === area);
    const before = (base[col] ?? []).filter((x) => areaIn(col, x) === area);
    if (!statusChanged && !groupChanged && JSON.stringify(peers) === JSON.stringify(before)) return;
    // Work out every file change first.
    const writes = new Map<string, Fields>();
    const moved: Fields = { ...(statusChanged ? { status: col } : {}), ...(groupChanged ? { group: group || null } : {}) };
    const needsRenumber = peers.some((x) => orderOf(byId.get(x)!) == null);
    if (needsRenumber) {
      peers.forEach((x, i) => {
        const changes: Fields = x === id ? { ...moved, order: (i + 1) * 10 } : { order: (i + 1) * 10 };
        if (orderOf(byId.get(x)!) !== (i + 1) * 10 || Object.keys(changes).length > 1) writes.set(x, changes);
      });
    } else {
      const i = peers.indexOf(id);
      const prev = i > 0 ? orderOf(byId.get(peers[i - 1])!)! : undefined;
      const next = i < peers.length - 1 ? orderOf(byId.get(peers[i + 1])!)! : undefined;
      const order = prev != null && next != null ? (prev + next) / 2 : prev != null ? prev + 10 : next != null ? next - 10 : 10;
      writes.set(id, { ...moved, order });
    }
    await write(writes, task, col);
  };

  const active = activeId ? byId.get(activeId) : undefined;
  const byGroup = new Map(folders.map((g) => [g.id, g]));
  const heldCount = heldFolder ? (layout.shown[heldFolder.status] ?? []).find((f) => f.group.id === heldFolder.group)?.count ?? 0 : 0;

  return (
    <DndContext sensors={sensors} collisionDetection={boardCollision} onDragStart={onStart} onDragMove={(e: DragMoveEvent) => (dragX.set(e.delta.x), dragY.set(e.delta.y))} onDragOver={onOver} onDragEnd={onEnd} onDragCancel={() => (release(), setCols(base))}>
      <div className="flex h-full min-h-[420px] gap-2.5 overflow-x-auto pb-2">
        {columns.map((s) => {
          const ids = cols[s] ?? [];
          const shown = layout.shown[s] ?? [];
          const open = new Set(shown.filter((f) => isOpen(f.group, s)).map((f) => f.group.id));
          // The held card is drawn where it was put when it came into this column (hopGroup);
          // every other card, and the held one in its own column, in its own group.
          const place = (id: string) => {
            const group = id === activeId && hopGroup !== null ? hopGroup : areaIn(s, id);
            return open.has(group) ? group : "";
          };
          const inFolder = (group: string) => ids.filter((id) => place(id) === group);
          const loose = ids.filter((id) => !place(id));
          const card = (id: string, folder: boolean) => {
            const t = byId.get(id);
            return t ? <SortableCard key={id} t={t} inFolder={folder} waits={waiting.get(id)} project={showProject && t.project ? projectName.get(t.project) : undefined} /> : null;
          };
          return (
            <Column key={s} status={s} highlight={dragging && overCol === s} count={layout.counts[s] ?? 0} onAddTask={() => openQuickTask({ status: s })} onAddGroup={() => onNewGroup(s)}>
              <SortableContext items={[...shown.flatMap((f) => inFolder(f.group.id)), ...loose]} strategy={verticalListSortingStrategy}>
                {shown.map((f) => (
                  <BoardFolder
                    key={f.group.id}
                    status={s}
                    group={f.group}
                    count={f.count}
                    open={open.has(f.group.id)}
                    target={overFolder === folderId(s, f.group.id)}
                    onToggle={() => toggleFolder(f.group, s)}
                    onAdd={() => openQuickTask({ status: s, group: f.group.id, project: f.group.project })}
                    onEdit={() => onEditGroup(f.group.id)}
                  >
                    {inFolder(f.group.id).map((id) => card(id, true))}
                  </BoardFolder>
                ))}
                {loose.map((id) => card(id, false))}
              </SortableContext>
            </Column>
          );
        })}
      </div>
      <AnimatePresence>{activeId && sidebarShown && <SidebarDropZones />}</AnimatePresence>
      <Modal open={!!deleting} onClose={() => setDeleting(null)} title={tr("Delete this task?")} width={440}>
        <p className="px-5 pt-2 text-sm text-muted">
          {tx("{title} moves to {folder}, so you can restore it from there.", { title: <span className="text-text">{deleting?.title}</span>, folder: <span className="font-mono text-text">Archive/Deleted/</span> })}
        </p>
        <div className="flex items-center justify-end gap-2 p-5">
          <SpaceHint action="delete" />
          <Button variant="ghost" onClick={() => setDeleting(null)}>
            {tr("Keep task")}
          </Button>
          <Button variant="danger" onClick={confirmDelete}>
            {tr("Delete task")}
          </Button>
        </div>
      </Modal>
      <DragOverlay zIndex={CARD_IN_AIR_Z} dropAnimation={flyHome ? dropIntoPlace : null}>
        {heldFolder && byGroup.has(heldFolder.group) ? (
          <div className="shadow-[var(--shadow-pop)]">
            <FolderHead group={byGroup.get(heldFolder.group)!} count={heldCount} open={false} target onToggle={noop} onEdit={noop} />
          </div>
        ) : active ? (
          <TiltCard x={dragX} y={dragY} lift={lift} inFolder={!!areaIn(findCol(active.id), active.id)}>
            <Card t={active} project={showProject && active.project ? projectName.get(active.project) : undefined} lifted />
          </TiltCard>
        ) : null}
      </DragOverlay>
    </DndContext>
  );
}

/**
 * Drop: the held card flies to its slot while it lays flat, shrinks back and loses its accent
 * border and deep shadow. Tilt and scale are finished (SETTLE_MS) before the flight ends
 * (DROP_MS), so at the moment the real card replaces the held one they are pixel-identical.
 * The slot stays hidden until then.
 */
const DROP_MS = 260;
const SETTLE_MS = 200;
const DROP_EASE = "cubic-bezier(0.2, 0.9, 0.3, 1)";
const DROP_CURVE = [0.2, 0.9, 0.3, 1] as const;
const dropIntoPlace: DropAnimation = {
  duration: DROP_MS,
  easing: DROP_EASE,
  sideEffects: (args) => {
    const restore = defaultDropAnimationSideEffects({ styles: { active: { opacity: "0" } } })(args);
    args.dragOverlay.node.querySelectorAll<HTMLElement>("[data-card]").forEach((el) => {
      el.style.transition = `border-color ${SETTLE_MS}ms ${DROP_EASE}, box-shadow ${SETTLE_MS}ms ${DROP_EASE}`;
      el.style.borderColor = "var(--line)";
      el.style.boxShadow = "var(--shadow)";
    });
    return () => restore?.();
  },
};

/**
 * The held card tilts in 3D like a real card pulled by its top edge: it swings back around the
 * vertical axis when moved sideways, around the horizontal axis when moved up or down, and leans
 * a little into the direction of travel. Speed drives the angles, springs smooth them, and
 * everything is scaled by `lift`, so the card is perfectly flat when lift is 0.
 */
function TiltCard({ x, y, lift, inFolder, children }: { x: MotionValue<number>; y: MotionValue<number>; lift: MotionValue<number>; inFolder: boolean; children: ReactNode }) {
  const still = useReducedMotion();
  const vx = useVelocity(x);
  const vy = useVelocity(y);
  const swing = { stiffness: 260, damping: 20, mass: 0.6 };
  const yaw = useSpring(useTransform(vx, [-1200, 0, 1200], [-42, 0, 42], { clamp: true }), swing);
  const pitch = useSpring(useTransform(vy, [-1200, 0, 1200], [36, 0, -36], { clamp: true }), swing);
  const lean = useSpring(useTransform(vx, [-1400, 0, 1400], [-12, 0, 12], { clamp: true }), swing);
  const k = still ? 0 : 1;
  const rotateY = useTransform([yaw, lift], ([a, l]: number[]) => a * l * k);
  const rotateX = useTransform([pitch, lift], ([a, l]: number[]) => a * l * k);
  const rotate = useTransform([lean, lift], ([a, l]: number[]) => a * l * k);
  const scale = useTransform(lift, (l) => 1 + 0.04 * l);
  // The plain outer div matters: on drop dnd-kit measures the overlay's only child to work out
  // where to land. If that child were the scaled and rotated element, its bounding box would be
  // wider and taller than the card and the card would land off its slot (to the right and down).
  // A card taken from a folder keeps the folder's indent, so it is as wide as it was in its slot.
  return (
    <div className={inFolder ? FOLDER_INDENT : undefined}>
      <motion.div style={{ rotateX, rotateY, rotate, scale, transformPerspective: 600, transformOrigin: "50% 0%" }}>{children}</motion.div>
    </div>
  );
}

/**
 * A scrolling box cuts off everything outside it, and the outline of a record an agent has just
 * changed is drawn outside the record. So the box itself keeps this much space above its first
 * item; with none, the outline of the first item lost its upper edge.
 */
const SCROLL_TOP = "pt-1";

/** What the plus of a column can make. */
const addOptions = () => [
  { value: "task", label: <span className="flex items-center gap-2"><Plus size={14} className="text-muted" />{" "}{tr("New task")}</span> },
  { value: "group", label: <span className="flex items-center gap-2"><FolderIcon state="add" size={14} className="text-muted" />{" "}{tr("New group")}</span> },
];

function Column({ status, count, children, onAddTask, onAddGroup, highlight }: { status: string; count: number; children: ReactNode; onAddTask: () => void; onAddGroup: () => void; highlight: boolean }) {
  const { setNodeRef } = useDroppable({ id: status });
  const isOver = highlight;
  return (
    <div
      ref={setNodeRef}
      className={clsx(
        "flex min-w-[168px] flex-1 basis-0 flex-col rounded-2xl border transition-colors duration-200",
        isOver ? "border-[color-mix(in_oklab,var(--accent)_50%,transparent)] bg-[color-mix(in_oklab,var(--accent)_5%,var(--panel))]" : "border-line-soft bg-panel",
      )}
    >
      <div className="flex items-center gap-2 px-3.5 pt-3 pb-1">
        <span className="size-2 shrink-0 rounded-full" style={{ background: statusColor[status] }} />
        <span className="min-w-0 truncate text-sm font-semibold">{statusLabel[status]}</span>
        <span className="text-xs tabular text-faint">{count}</span>
        {/* The plus asks what to add: a task, or a group (a folder) that starts in this column. */}
        <Select
          value=""
          align="right"
          className="ml-auto"
          options={addOptions()}
          onChange={(what) => (what === "group" ? onAddGroup() : onAddTask())}
          trigger={
            <span data-tip={tr("Add to {status}", { status: statusLabel[status] })} aria-label={tr("Add to {status}", { status: statusLabel[status] })} className="grid size-6 place-items-center rounded-md text-muted transition-colors hover:bg-hover hover:text-text">
              <Plus size={14} />
            </span>
          }
        />
      </div>
      {/* No gap between the items: each carries its own space below (SLOT), so the pointer is
          always over a card or a folder and never over a strip of the column between two of them. */}
      {/* The space above the first card is inside the scrolling box (SCROLL_TOP), not in the header. */}
      <div data-flip-scope className={clsx("scroll-visible flex min-h-16 flex-1 flex-col overflow-y-auto px-2", SCROLL_TOP)}>{children}</div>
    </div>
  );
}

/** Space below every card and folder of a column. */
const SLOT = "pb-2";
/** A card in an open folder stands to the right of a line that runs down from the folder. */
const FOLDER_INDENT = "pl-3.5";
const FOLDER_LINE = "relative before:absolute before:inset-y-0 before:left-1.5 before:w-px before:bg-line";

/** An open folder's cards: they slide out from under the folder and back under it. */
function FolderCards({ open, children }: { open: boolean; children: ReactNode }) {
  const still = useReducedMotion();
  return (
    <AnimatePresence initial={false}>
      {open && (
        <motion.div
          // Clipped only while it moves: a card that is being sorted must be free to leave its place.
          initial={{ height: 0, opacity: 0, overflow: "hidden" }}
          animate={{ height: "auto", opacity: 1, transitionEnd: { overflow: "visible" } }}
          exit={{ height: 0, opacity: 0, overflow: "hidden" }}
          transition={still ? { duration: 0 } : softSpring}
          // The cards are held by their lower edge, so a growing box lets them down like a blind.
          className="flex flex-col justify-end"
        >
          <div>{children}</div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

const noop = () => undefined;

function BoardFolder({ status, target, children, ...head }: { status: string; children: ReactNode } & Parameters<typeof FolderHead>[0]) {
  const id = folderId(status, head.group.id);
  // The row of the folder is a place to drop a card on, and a thing to drag itself.
  const drop = useDroppable({ id });
  const drag = useDraggable({ id });
  const setNodeRef = (el: HTMLDivElement | null) => {
    drop.setNodeRef(el);
    drag.setNodeRef(el);
  };
  // Only the pointer starts a drag: Enter and Space on the row open and close the folder.
  const { onKeyDown: _keyboard, ...byPointer } = drag.listeners ?? {};
  return (
    <div className={clsx(drag.isDragging && "opacity-30")}>
      <div ref={setNodeRef} {...byPointer} className={SLOT}>
        <FolderHead {...head} target={target} />
      </div>
      <FolderCards open={head.open}>{children}</FolderCards>
    </div>
  );
}

function SortableCard({ t, project, inFolder, waits }: { t: RecordT; project?: string; inFolder: boolean; waits?: string }) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: t.id });
  return (
    <div
      ref={setNodeRef}
      // Own compositor layer, like the held card in the drag overlay: text is then smoothed the
      // same way in both, so nothing shifts when the real card replaces the held one on drop.
      style={{ transform: CSS.Translate.toString(transform), transition, willChange: "transform" }}
      {...attributes}
      {...listeners}
      className={clsx("outline-none", SLOT, inFolder && [FOLDER_INDENT, FOLDER_LINE], isDragging && "opacity-30")}
    >
      <Card t={t} project={project} waits={waits} />
    </div>
  );
}

/** Drawn again only when its task changes: a board with many cards stays light while one is dragged. */
/**
 * `waits`: the titles of the open tasks this one depends on (`depends_on`), one per line. Such a
 * card is drawn dimmed: it cannot be done yet, and agents are not given it (`next_task`).
 */
const Card = memo(function Card({ t, project, lifted, waits }: { t: RecordT; project?: string; lifted?: boolean; waits?: string }) {
  const edit = useStore((s) => s.edit);
  const selected = useStore((s) => s.editing === t.id);
  const prio = str(t, "priority") || "medium";
  const due = str(t, "due");
  const late = isOverdue(t);
  const tags = list(t, "tags");
  const done = str(t, "status") === "done";
  const hide = useAnon().hidden(t.project);
  const paint = taskCardStyle(t) || undefined;
  return (
    <div
      data-card
      data-flip={lifted ? undefined : t.id}
      onClick={() => edit(t.id)}
      // A painted card keeps its colour in every column; the accent border of a held or open
      // card still wins over the colour's own border.
      style={paint && { background: paint.background, ...(lifted || selected ? {} : { borderColor: paint.borderColor }) }}
      className={clsx(
        "group relative rounded-xl border bg-surface px-3 py-2.5 transition-[border-color,box-shadow,background,filter] duration-150",
        anonCls(hide),
        waits && !lifted && "opacity-60 hover:opacity-100",
        lifted ? "border-accent shadow-[var(--shadow-pop)]" : paint ? "shadow-[var(--shadow)] hover:brightness-110" : "border-line hover:border-faint shadow-[var(--shadow)]",
        selected && "border-accent",
      )}
    >
      <span className="absolute left-0 top-3 bottom-3 w-[3px] rounded-r-full" style={{ background: priorityColor[prio] }} />
      <div className={clsx("text-sm leading-snug", done && "text-muted line-through decoration-faint")}>
        <TaskIcon name={str(t, "icon")} className="mr-1.5 -mt-0.5 inline-block text-muted" />
        {title(t)}
      </div>
      <div className="mt-2 flex flex-wrap items-center gap-1.5 text-xs">
        <ClaimBadge t={t} />
        {repeatLabel[str(t, "repeat")] && (
          <span className="inline-flex items-center text-faint" data-tip={repeatLabel[str(t, "repeat")]}>
            <Repeat2 size={12} />
          </span>
        )}
        {waits && (
          <span className="inline-flex items-center gap-1 text-faint" data-tip={tr("Waits for:\n{tasks}", { tasks: waits })}>
            <Hourglass size={11} />
            {plural(waits.split("\n").length, "open dependency")}
          </span>
        )}
        {project && <span className="max-w-[140px] truncate text-muted">{project}</span>}
        {tags.slice(0, 3).map((x) => (
          <span key={x} className="rounded bg-raised px-1.5 py-px text-2xs text-muted">
            #{x}
          </span>
        ))}
        {due && <span className={clsx("ml-auto tabular", late ? "font-medium text-p1" : "text-faint")}>{relDay(due)}</span>}
      </div>
    </div>
  );
});

// ------------------------------------------------------------------ list

type SortKey = "priority" | "due" | "status" | "title" | "updated";

function ListView({ tasks, folders, groupOf, onEditGroup, projectName, showProject }: { tasks: RecordT[]; projectName: Map<string, string>; showProject: boolean } & FolderProps) {
  const patch = useStore((s) => s.patch);
  const edit = useStore((s) => s.edit);
  const toggleFolder = useToggleFolder();
  const openQuickTask = useStore((s) => s.openQuickTask);
  const anon = useAnon();
  const [sort, setSort] = useState<SortKey>("priority");
  const sorted = useMemo(() => {
    const s = [...tasks];
    const st = (t: RecordT) => TASK_STATUSES.indexOf((str(t, "status") || "todo") as (typeof TASK_STATUSES)[number]);
    s.sort((a, b) => {
      switch (sort) {
        case "priority":
          return taskRank(a) - taskRank(b) || st(a) - st(b);
        case "due":
          return (str(a, "due") || "9999").localeCompare(str(b, "due") || "9999");
        case "status":
          return st(a) - st(b) || taskRank(a) - taskRank(b);
        case "title":
          return title(a).localeCompare(title(b));
        case "updated":
          return b.mtime - a.mtime;
      }
    });
    return s;
  }, [tasks, sort]);

  const th = (k: SortKey, label: string, cls = "") => (
    <th className={clsx("px-3 py-2 text-left text-xs font-medium", cls)}>
      <button onClick={() => setSort(k)} className={sort === k ? "text-text" : "text-muted hover:text-text"}>
        {label}
        {sort === k && " ↓"}
      </button>
    </th>
  );


  const rowSpring = { type: "spring", stiffness: 500, damping: 40 } as const;
  /** One task; a task in an open folder stands under the folder's name. */
  const row = (t: RecordT, inFolder: boolean) => {
    const prio = str(t, "priority") || "medium";
    const status = str(t, "status") || "todo";
    return (
      <motion.tr
        key={t.id}
        data-rec={t.id}
        layout="position"
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0 }}
        transition={rowSpring}
        className={clsx("group border-b border-line-soft hover:bg-hover/60", anon.cls(t.project))}
      >
        <td className="pl-2">
          <span className="block h-5 w-[3px] rounded-full" style={{ background: priorityColor[prio] }} />
        </td>
        <td className={clsx("py-2 pr-3", inFolder ? "pl-9" : "pl-3")}>
          <TaskIcon name={str(t, "icon")} className="mr-1.5 -mt-0.5 inline-block text-muted" />
          {taskColor[str(t, "color")] && <span className="mr-2 inline-block size-2 rounded-full align-middle" style={{ background: taskColor[str(t, "color")] }} />}
          <button className={clsx("text-left hover:text-accent", status === "done" && "text-muted line-through")} onClick={() => edit(t.id)}>
            {title(t)}
          </button>
          {list(t, "tags").length > 0 && <span className="ml-2 text-xs text-faint">{list(t, "tags").map((x) => `#${x}`).join(" ")}</span>}
          <ClaimBadge t={t} className="ml-2 align-middle" />
        </td>
        {showProject && <td className="px-3 py-2 text-xs text-muted">{t.project ? projectName.get(t.project) ?? t.project : tr("Global")}</td>}
        <td className="px-3 py-1.5">
          <Select
            value={status}
            onChange={(v) => patch(t.id, { status: v })}
            options={TASK_STATUSES.map((s) => ({ value: s, label: statusLabel[s], color: statusColor[s] }))}
            trigger={<Chip color={statusColor[status]}>{statusLabel[status]}</Chip>}
          />
        </td>
        <td className="px-3 py-1.5">
          <Select
            value={prio}
            onChange={(v) => patch(t.id, { priority: v })}
            options={TASK_PRIORITIES.map((p) => ({ value: p, label: priorityLabel[p], color: priorityColor[p] }))}
            trigger={<Chip color={priorityColor[prio]}>{priorityLabel[prio]}</Chip>}
          />
        </td>
        <td className={clsx("px-3 py-2 text-xs tabular", isOverdue(t) ? "text-p1" : "text-muted")}>{str(t, "due") ? relDay(str(t, "due")) : "—"}</td>
        <td className="px-3 py-2 text-xs text-faint tabular">{withNum(new Date(t.mtime).toLocaleDateString(LOCALE, { month: "short", day: "numeric" }), new Date(t.mtime))}</td>
      </motion.tr>
    );
  };

  return (
    <div className="h-full overflow-auto rounded-2xl border border-line bg-surface">
      <table className="w-full border-collapse text-sm">
        <thead className="sticky top-0 z-10 bg-surface">
          <tr className="border-b border-line">
            <th className="w-2" />
            {th("title", tr("Task"))}
            {showProject && <th className="px-3 py-2 text-left text-xs font-medium text-muted">{tr("Project")}</th>}
            {th("status", tr("Status"), "w-40")}
            {th("priority", tr("Priority"), "w-36")}
            {th("due", tr("Due"), "w-28")}
            {th("updated", tr("Changed"), "w-28")}
          </tr>
        </thead>
        <tbody>
          <AnimatePresence initial={false}>
            {folders.flatMap((g) => {
              const inside = sorted.filter((t) => groupOf(t) === g.id);
              const open = isOpen(g, LIST_PLACE);
              return [
                <motion.tr key={g.id} layout="position" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={rowSpring} className="border-b border-line-soft">
                  <td colSpan={showProject ? 7 : 6} className="px-2 py-1.5">
                    <FolderHead
                      group={g}
                      count={inside.length}
                      open={open}
                      onToggle={() => toggleFolder(g, LIST_PLACE)}
                      onAdd={() => openQuickTask({ group: g.id, project: g.project })}
                      onEdit={() => onEditGroup(g.id)}
                    />
                  </td>
                </motion.tr>,
                ...(open ? inside.map((t) => row(t, true)) : []),
              ];
            })}
            {sorted.filter((t) => !groupOf(t)).map((t) => row(t, false))}
          </AnimatePresence>
        </tbody>
      </table>
    </div>
  );
}


// ------------------------------------------------------------------ calendar

const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;

function CalendarView({ tasks }: { tasks: RecordT[] }) {
  const patch = useStore((s) => s.patch);
  const edit = useStore((s) => s.edit);
  const [cursor, setCursor] = useState(() => {
    const d = new Date();
    return new Date(d.getFullYear(), d.getMonth(), 1);
  });
  const [dir, setDir] = useState(0);
  const [drag, setDrag] = useState<RecordT | null>(null);
  const sensors = useSensors(useSensor(PointerSensor, { activationConstraint: { distance: 5 } }));

  const days = useMemo(() => {
    const first = new Date(cursor);
    const offset = (first.getDay() + 6) % 7; // Monday first
    const start = new Date(first.getFullYear(), first.getMonth(), 1 - offset);
    return Array.from({ length: 42 }, (_, i) => new Date(start.getFullYear(), start.getMonth(), start.getDate() + i));
  }, [cursor]);

  const byDay = useMemo(() => {
    const m = new Map<string, RecordT[]>();
    for (const t of tasks) {
      const d = str(t, "due").slice(0, 10);
      if (!d) continue;
      m.set(d, [...(m.get(d) ?? []), t]);
    }
    for (const v of m.values()) v.sort((a, b) => taskRank(a) - taskRank(b));
    return m;
  }, [tasks]);
  const unscheduled = tasks.filter((t) => !str(t, "due") && !["done", "archived"].includes(str(t, "status")));
  const move = (n: number) => {
    setDir(n);
    setCursor((c) => new Date(c.getFullYear(), c.getMonth() + n, 1));
  };
  const t0 = today();
  // Monday to Sunday; 3 January 2000 was a Monday.
  const weekdays = Array.from({ length: 7 }, (_, i) => new Date(2000, 0, 3 + i).toLocaleDateString(LOCALE, { weekday: "short" }));

  return (
    <DndContext
      sensors={sensors}
      collisionDetection={pointerWithin}
      onDragStart={(e) => setDrag(tasks.find((t) => t.id === e.active.id) ?? null)}
      onDragEnd={(e) => {
        setDrag(null);
        if (!e.over) return;
        const day = String(e.over.id);
        const id = String(e.active.id);
        if (day === "unscheduled") patch(id, { due: null });
        else if (str(tasks.find((t) => t.id === id), "due").slice(0, 10) !== day) patch(id, { due: day });
      }}
    >
      <div className="flex h-full gap-4">
        <div className="flex min-w-0 flex-1 flex-col rounded-2xl border border-line bg-surface">
          <div className="flex items-center gap-2 px-4 py-3">
            <h3 className="display text-md font-semibold w-48">{capital(cursor.toLocaleDateString(LOCALE, { month: "long", year: "numeric" }))}</h3>
            <IconButton label={tr("Previous month")} onClick={() => move(-1)}>
              <ChevronLeft size={16} />
            </IconButton>
            <IconButton label={tr("Next month")} onClick={() => move(1)}>
              <ChevronRight size={16} />
            </IconButton>
            <Button size="sm" variant="ghost" onClick={() => setCursor(new Date(new Date().getFullYear(), new Date().getMonth(), 1))}>
              {tr("Today")}
            </Button>
            <span className="ml-auto text-xs text-faint">{tr("Drag a task onto a day to set its due date")}</span>
          </div>
          <div className="grid grid-cols-7 border-y border-line text-xs text-faint">
            {weekdays.map((d) => (
              <div key={d} className="px-2 py-1.5">
                {d}
              </div>
            ))}
          </div>
          <div className="relative min-h-0 flex-1 overflow-hidden">
            <AnimatePresence initial={false} custom={dir} mode="popLayout">
              <motion.div
                key={iso(cursor)}
                custom={dir}
                initial={{ x: dir * 60, opacity: 0 }}
                animate={{ x: 0, opacity: 1 }}
                exit={{ x: dir * -60, opacity: 0 }}
                transition={{ type: "spring", stiffness: 300, damping: 34 }}
                className="grid h-full grid-cols-7 grid-rows-6"
              >
                {days.map((d) => {
                  const key = iso(d);
                  return (
                    <DayCell key={key} id={key} day={d.getDate()} outside={d.getMonth() !== cursor.getMonth()} isToday={key === t0} past={key < t0}>
                      {(byDay.get(key) ?? []).slice(0, 4).map((t) => (
                        <CalTask key={t.id} t={t} onOpen={() => edit(t.id)} />
                      ))}
                      {(byDay.get(key)?.length ?? 0) > 4 && <div className="px-1 text-2xs text-faint">{tx("+{n} more", { n: byDay.get(key)!.length - 4 })}</div>}
                    </DayCell>
                  );
                })}
              </motion.div>
            </AnimatePresence>
          </div>
        </div>
        <Unscheduled tasks={unscheduled} onOpen={edit} />
      </div>
      <DragOverlay zIndex={CARD_IN_AIR_Z} dropAnimation={null}>{drag && <div className="rounded-md border border-accent bg-surface px-2 py-1 text-xs shadow-[var(--shadow-pop)]">{title(drag)}</div>}</DragOverlay>
    </DndContext>
  );
}

function DayCell({ id, day, outside, isToday, past, children }: { id: string; day: number; outside: boolean; isToday: boolean; past: boolean; children: ReactNode }) {
  const { setNodeRef, isOver } = useDroppable({ id });
  return (
    <div
      ref={setNodeRef}
      data-flip-scope
      className={clsx(
        "flex min-h-0 flex-col gap-0.5 overflow-hidden border-b border-r border-line-soft p-1 transition-colors",
        outside && "bg-bg/40",
        isOver && "bg-[color-mix(in_oklab,var(--accent)_12%,transparent)]",
      )}
    >
      <span
        className={clsx(
          "mb-0.5 grid size-5.5 place-items-center rounded-full text-xs tabular",
          isToday ? "bg-accent font-semibold text-accent-ink" : outside ? "text-faint" : past ? "text-muted" : "text-text",
        )}
      >
        {day}
      </span>
      {children}
    </div>
  );
}

function CalTask({ t, onOpen }: { t: RecordT; onOpen: () => void }) {
  const { attributes, listeners, setNodeRef, isDragging } = useDraggable({ id: t.id });
  const done = ["done", "archived"].includes(str(t, "status"));
  const hide = useAnon().hidden(t.project);
  return (
    <button
      ref={setNodeRef}
      {...attributes}
      {...listeners}
      data-flip={t.id}
      onClick={onOpen}
      className={clsx(
        "flex items-center gap-1.5 truncate rounded-md px-1.5 py-0.5 text-left text-[11.5px] hover:bg-hover",
        isDragging && "opacity-30",
        done && "text-faint line-through",
        anonCls(hide),
        isOverdue(t) && "text-p1",
      )}
    >
      <span className="size-1.5 shrink-0 rounded-full" style={{ background: priorityColor[str(t, "priority") || "medium"] }} />
      <TaskIcon name={str(t, "icon")} size={12} className="shrink-0" />
      <span className="truncate">{title(t)}</span>
    </button>
  );
}

function Unscheduled({ tasks, onOpen }: { tasks: RecordT[]; onOpen: (id: string) => void }) {
  const { setNodeRef, isOver } = useDroppable({ id: "unscheduled" });
  return (
    <div ref={setNodeRef} className={clsx("flex w-64 shrink-0 flex-col rounded-2xl border bg-panel", isOver ? "border-accent" : "border-line-soft")}>
      <div className="px-3.5 pt-3 pb-1 text-sm font-semibold">
        {tr("No due date")}{" "}<span className="text-xs font-normal text-faint">{tasks.length}</span>
      </div>
      <div data-flip-scope className={clsx("flex-1 space-y-0.5 overflow-y-auto px-2 pb-2", SCROLL_TOP)}>
        {tasks.map((t) => (
          <CalTask key={t.id} t={t} onOpen={() => onOpen(t.id)} />
        ))}
      </div>
    </div>
  );
}

