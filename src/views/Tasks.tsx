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
import { Archive, CalendarDays, ChevronLeft, ChevronRight, Columns3, List, Plus, Search, Trash2, X } from "lucide-react";
import { useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errorText, type RecordT } from "../lib/api";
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
  LOCALE, plural, taskCardStyle, taskColor } from "../lib/meta";
import { useRecords, useStore } from "../lib/store";
import { pauseAgentMotion } from "../lib/agentMotion";
import { anonCls, useAnon } from "../lib/anon";
import { Button, Chip, Empty, IconButton, Modal, PageHeader, Segmented, Select, SpaceHint, spring, useSpaceToConfirm } from "../components/ui";
import { bump, Heatmap, type DayCounts } from "../components/Heatmap";

type Mode = "board" | "list" | "calendar";

export function Tasks({ projectId, embedded }: { projectId?: string; embedded?: boolean }) {
  const all = useRecords("task");
  const projects = useRecords("project");
  const anon = useAnon();
  const [mode, setMode] = useState<Mode>(() => useStore.getState().info?.settings.tasks_view || "board");
  const [project, setProject] = useState<string>(projectId ?? "all");
  const [prio, setPrio] = useState("all");
  const [q, setQ] = useState("");
  const [showArchived, setShowArchived] = useState(false);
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
      if (!showArchived && str(t, "status") === "archived") return false;
      if (project === "global" && t.project) return false;
      if (project !== "all" && project !== "global" && t.project !== project) return false;
      if (prio !== "all" && str(t, "priority") !== prio) return false;
      if (ql && !(title(t).toLowerCase().includes(ql) || list(t, "tags").some((x) => x.toLowerCase().includes(ql)) || t.id.includes(ql))) return false;
      return true;
    });
  }, [all, project, prio, q, showArchived]);

  // With "Archived" ticked the board gets an extra Archived column; otherwise those cards are hidden.
  const boardTasks = useMemo(() => (showArchived ? tasks : tasks.filter((t) => str(t, "status") !== "archived")), [tasks, showArchived]);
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
          { value: "board", label: "Board", icon: <Columns3 size={14} /> },
          { value: "list", label: "List", icon: <List size={14} /> },
          { value: "calendar", label: "Calendar", icon: <CalendarDays size={14} /> },
        ]}
      />
      <div className="relative ml-2">
        <Search size={14} className="absolute left-2.5 top-1/2 -translate-y-1/2 text-faint" />
        <input className="field !h-8 !w-56 !pl-8" placeholder="Filter by title, tag, id" value={q} onChange={(e) => setQ(e.target.value)} />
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
          options={[{ value: "all", label: "All projects" }, { value: "global", label: "Global tasks" }, ...projects.map((p) => ({ value: p.id, label: anon.name(p) }))]}
        />
      )}
      <Select
        value={prio}
        onChange={setPrio}
        className="!h-8 !w-40"
        options={[{ value: "all", label: "Any priority" }, ...TASK_PRIORITIES.map((p) => ({ value: p, label: priorityLabel[p], color: priorityColor[p] }))]}
      />
      <label className="ml-1 flex items-center gap-2 text-xs text-muted">
        <input type="checkbox" checked={showArchived} onChange={(e) => setShowArchived(e.target.checked)} className="accent-[var(--accent)]" />
        Archived
      </label>
      <span className="ml-auto text-xs tabular text-faint">{plural(tasks.length, "task")}</span>
    </div>
  );

  return (
    <div className={clsx("flex min-h-0 flex-col", embedded ? "" : "h-full")}>
      {!embedded && (
        <PageHeader
          title="Tasks"
          subtitle="Every card is a Markdown file. Changes here are written straight to disk."
          actions={
            <Button variant="primary" icon={<Plus size={15} />} onClick={() => openQuickTask({ project: projectId ?? (project.startsWith("all") || project === "global" ? null : project) })}>
              New task
            </Button>
          }
        />
      )}
      {toolbar}
      {all.length > 0 && (
        <div className={clsx("grid shrink-0 grid-cols-2 gap-3 pb-4", embedded ? "" : "px-8")}>
          <Heatmap title="Tasks added" counts={activity.added} noun={["task", "tasks"]} color="var(--accent)" />
          <Heatmap title="Tasks closed" counts={activity.closed} noun={["task", "tasks"]} color="var(--ok)" />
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
            <Empty title="No tasks yet" action={<Button variant="primary" onClick={() => openQuickTask()}>Create the first task</Button>}>
              Tasks are Markdown files in each project's Tasks folder, or in Tasks/Global.
            </Empty>
          ) : mode === "board" ? (
            <Board tasks={boardTasks} projectName={projectName} showProject={!projectId} showArchived={showArchived} />
          ) : mode === "list" ? (
            <ListView tasks={tasks} projectName={projectName} showProject={!projectId} />
          ) : (
            <CalendarView tasks={tasks} />
          )}
        </motion.div>
      </AnimatePresence>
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
/** Every column the board can show; "archived" appears only when archived tasks are shown. */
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

/** Archive (grey) and delete (red) drop areas, drawn over the sidebar for the duration of a drag. */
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
      <DropZone id={ZONE_ARCHIVE} icon={<Archive size={20} />} label="Archive" hint="Drop here to archive the task" color="var(--muted)" />
      <DropZone id={ZONE_DELETE} icon={<Trash2 size={20} />} label="Delete" hint="Drop here to delete — you will be asked to confirm" color="var(--p1)" />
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

type Cols = Record<string, string[]>;
const colOf = (c: Cols, id: string) => (id in c ? id : Object.keys(c).find((k) => c[k].includes(id)));

/** The board with card `id` moved to the column of `overId` (at that card's place, or at the end). */
function hop(c: Cols, id: string, overId: string): Cols {
  const from = colOf(c, id);
  const to = colOf(c, overId);
  if (!from || !to || from === to) return c;
  const dst = [...c[to]];
  dst.splice(overId in c ? dst.length : Math.max(0, dst.indexOf(overId)), 0, id);
  return { ...c, [from]: c[from].filter((x) => x !== id), [to]: dst };
}

function Board({ tasks, projectName, showProject, showArchived }: { tasks: RecordT[]; projectName: Map<string, string>; showProject: boolean; showArchived: boolean }) {
  const columns = useMemo(() => (showArchived ? COLUMN_IDS : [...BOARD_STATUSES]), [showArchived]);
  const reload = useStore((s) => s.reload);
  const toast = useStore((s) => s.toast);
  const openQuickTask = useStore((s) => s.openQuickTask);
  const byId = useMemo(() => new Map(tasks.map((t) => [t.id, t])), [tasks]);
  const base = useMemo(() => {
    const cols: Record<string, string[]> = {};
    for (const s of columns) cols[s] = sortColumn(tasks.filter((t) => (str(t, "status") || "todo") === s)).map((t) => t.id);
    return cols;
  }, [tasks, columns]);
  const [cols, setCols] = useState(base);
  const [activeId, setActiveId] = useState<string | null>(null);
  // Column under the pointer (whether over a card or over empty space) — highlighted as a whole.
  const [overCol, setOverCol] = useState<string | null>(null);
  // A card dropped on a sidebar area leaves the board: it must not fly back to its column first.
  const [flyHome, setFlyHome] = useState(true);
  // Before paint, so a change made by an agent is measured and animated in one frame (agentMotion).
  useLayoutEffect(() => setCols(base), [base]);
  // While a card is held, changes from outside are drawn without motion: the board is already moving.
  useEffect(() => {
    pauseAgentMotion(!!activeId);
    return () => pauseAgentMotion(false);
  }, [activeId]);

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
      if (remove) await api.remove(id);
      else await api.update(id, { status: "archived" });
      toast(remove ? `Deleted: ${name} — moved to Archive/Deleted` : `Archived: ${name}`, "ok");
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

  // Drag offset drives the card's tilt; `lift` is how far the card is off the board (0 flat, 1 held).
  // See TiltCard.
  const dragX = useMotionValue(0);
  const dragY = useMotionValue(0);
  const lift = useMotionValue(0);
  /** Lay the held card flat again, finishing before it reaches its slot. */
  const settle = () => animate(lift, 0, { duration: SETTLE_MS / 1000, ease: DROP_CURVE });
  const onStart = (e: DragStartEvent) => {
    lastOver = null;
    dragX.jump(0);
    dragY.jump(0);
    lift.jump(0);
    animate(lift, 1, spring);
    setFlyHome(true);
    setActiveId(String(e.active.id));
    setOverCol(findCol(String(e.active.id)) ?? null);
  };
  const onOver = (e: DragOverEvent) => {
    const { active, over } = e;
    setOverCol(over ? findCol(String(over.id)) ?? null : null);
    window.clearTimeout(hopTimer.current);
    if (!over) return;
    const id = String(active.id);
    const overId = String(over.id);
    const to = findCol(overId);
    if (!to || findCol(id) === to) return;
    // The column makes room only when the card stays over it (see HOP_MS).
    hopTimer.current = window.setTimeout(() => setCols((c) => hop(c, id, overId)), HOP_MS);
  };
  const onEnd = async (e: DragEndEvent) => {
    settle();
    window.clearTimeout(hopTimer.current);
    setActiveId(null);
    setOverCol(null);
    const { active, over } = e;
    if (!over) return setCols(base);
    const id = String(active.id);
    if (isZone(over.id)) {
      const dropped = byId.get(id);
      setFlyHome(false);
      setCols(base);
      if (!dropped) return;
      // Deleting asks first; the card waits in its column until the answer.
      if (over.id === ZONE_DELETE) setDeleting({ id, title: title(dropped) });
      else await leaveBoard(id, title(dropped), false);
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
    const task = byId.get(id);
    if (!task) return;
    const statusChanged = (str(task, "status") || "todo") !== col;
    const positionChanged = JSON.stringify(ids) !== JSON.stringify(base[col]);
    if (!statusChanged && !positionChanged) return;
    // Work out every file change first, apply it to the in-memory snapshot at once (so the card
    // stays exactly where it was dropped), then write the files.
    const writes = new Map<string, Record<string, unknown>>();
    const needsRenumber = ids.some((x) => orderOf(byId.get(x)!) == null);
    if (needsRenumber) {
      ids.forEach((x, i) => {
        const changes: Record<string, unknown> = { order: (i + 1) * 10 };
        if (x === id && statusChanged) changes.status = col;
        if (orderOf(byId.get(x)!) !== (i + 1) * 10 || changes.status) writes.set(x, changes);
      });
    } else {
      const i = ids.indexOf(id);
      const prev = i > 0 ? orderOf(byId.get(ids[i - 1])!)! : undefined;
      const next = i < ids.length - 1 ? orderOf(byId.get(ids[i + 1])!)! : undefined;
      const order = prev != null && next != null ? (prev + next) / 2 : prev != null ? prev + 10 : next != null ? next - 10 : 10;
      writes.set(id, statusChanged ? { status: col, order } : { order });
    }
    useStore.setState((st) =>
      st.snap
        ? { snap: { ...st.snap, records: st.snap.records.map((r) => (writes.has(r.id) ? { ...r, fm: { ...r.fm, ...writes.get(r.id) } } : r)) } }
        : {},
    );
    try {
      await Promise.all([...writes].map(([x, changes]) => api.update(x, changes)));
      if (statusChanged && col === "done") toast(`Done: ${title(task)}`, "ok");
    } catch (err) {
      toast(errorText(err), "error");
    }
    await reload();
  };

  const active = activeId ? byId.get(activeId) : undefined;

  return (
    <DndContext sensors={sensors} collisionDetection={boardCollision} onDragStart={onStart} onDragMove={(e: DragMoveEvent) => (dragX.set(e.delta.x), dragY.set(e.delta.y))} onDragOver={onOver} onDragEnd={onEnd} onDragCancel={() => (settle(), window.clearTimeout(hopTimer.current), setActiveId(null), setOverCol(null), setCols(base))}>
      <div className="flex h-full min-h-[420px] gap-2.5 overflow-x-auto pb-2">
        {columns.map((s) => (
          <Column key={s} status={s} highlight={!!activeId && overCol === s} count={cols[s]?.length ?? 0} onAdd={() => openQuickTask({ status: s })}>
            <SortableContext items={cols[s] ?? []} strategy={verticalListSortingStrategy}>
              {(cols[s] ?? []).map((id) => {
                const t = byId.get(id);
                return t ? <SortableCard key={id} t={t} project={showProject && t.project ? projectName.get(t.project) : undefined} /> : null;
              })}
            </SortableContext>
          </Column>
        ))}
      </div>
      <AnimatePresence>{activeId && <SidebarDropZones />}</AnimatePresence>
      <Modal open={!!deleting} onClose={() => setDeleting(null)} title="Delete this task?" width={440}>
        <p className="px-5 pt-2 text-sm text-muted">
          <span className="text-text">{deleting?.title}</span> moves to <span className="font-mono text-text">Archive/Deleted/</span>, so you can restore it from there.
        </p>
        <div className="flex items-center justify-end gap-2 p-5">
          <SpaceHint action="delete" />
          <Button variant="ghost" onClick={() => setDeleting(null)}>
            Keep task
          </Button>
          <Button variant="danger" onClick={confirmDelete}>
            Delete task
          </Button>
        </div>
      </Modal>
      <DragOverlay dropAnimation={flyHome ? dropIntoPlace : null}>
        {active ? (
          <TiltCard x={dragX} y={dragY} lift={lift}>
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
function TiltCard({ x, y, lift, children }: { x: MotionValue<number>; y: MotionValue<number>; lift: MotionValue<number>; children: ReactNode }) {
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
  return (
    <div>
      <motion.div style={{ rotateX, rotateY, rotate, scale, transformPerspective: 600, transformOrigin: "50% 0%" }}>{children}</motion.div>
    </div>
  );
}

function Column({ status, count, children, onAdd, highlight }: { status: string; count: number; children: ReactNode; onAdd: () => void; highlight: boolean }) {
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
      <div className="flex items-center gap-2 px-3.5 pt-3 pb-2">
        <span className="size-2 rounded-full" style={{ background: statusColor[status] }} />
        <span className="text-sm font-semibold">{statusLabel[status]}</span>
        <span className="text-xs tabular text-faint">{count}</span>
        <IconButton label={`Add to ${statusLabel[status]}`} className="ml-auto size-6" onClick={onAdd}>
          <Plus size={14} />
        </IconButton>
      </div>
      <div data-flip-scope className="scroll-visible flex min-h-16 flex-1 flex-col gap-2 overflow-y-auto px-2 pb-2">{children}</div>
    </div>
  );
}

function SortableCard({ t, project }: { t: RecordT; project?: string }) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: t.id });
  return (
    <div
      ref={setNodeRef}
      // Own compositor layer, like the held card in the drag overlay: text is then smoothed the
      // same way in both, so nothing shifts when the real card replaces the held one on drop.
      style={{ transform: CSS.Translate.toString(transform), transition, willChange: "transform" }}
      {...attributes}
      {...listeners}
      className={clsx("outline-none", isDragging && "opacity-30")}
    >
      <Card t={t} project={project} />
    </div>
  );
}

function Card({ t, project, lifted }: { t: RecordT; project?: string; lifted?: boolean }) {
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
        lifted ? "border-accent shadow-[var(--shadow-pop)]" : paint ? "shadow-[var(--shadow)] hover:brightness-110" : "border-line hover:border-faint shadow-[var(--shadow)]",
        selected && "border-accent",
      )}
    >
      <span className="absolute left-0 top-3 bottom-3 w-[3px] rounded-r-full" style={{ background: priorityColor[prio] }} />
      <div className={clsx("text-sm leading-snug", done && "text-muted line-through decoration-faint")}>{title(t)}</div>
      <div className="mt-2 flex flex-wrap items-center gap-1.5 text-xs">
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
}

// ------------------------------------------------------------------ list

type SortKey = "priority" | "due" | "status" | "title" | "updated";

function ListView({ tasks, projectName, showProject }: { tasks: RecordT[]; projectName: Map<string, string>; showProject: boolean }) {
  const patch = useStore((s) => s.patch);
  const edit = useStore((s) => s.edit);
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

  return (
    <div className="h-full overflow-auto rounded-2xl border border-line bg-surface">
      <table className="w-full border-collapse text-sm">
        <thead className="sticky top-0 z-10 bg-surface">
          <tr className="border-b border-line">
            <th className="w-2" />
            {th("title", "Task")}
            {showProject && <th className="px-3 py-2 text-left text-xs font-medium text-muted">Project</th>}
            {th("status", "Status", "w-40")}
            {th("priority", "Priority", "w-36")}
            {th("due", "Due", "w-28")}
            {th("updated", "Changed", "w-28")}
          </tr>
        </thead>
        <tbody>
          <AnimatePresence initial={false}>
            {sorted.map((t) => {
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
                  transition={{ type: "spring", stiffness: 500, damping: 40 }}
                  className={clsx("group border-b border-line-soft hover:bg-hover/60", anon.cls(t.project))}
                >
                  <td className="pl-2">
                    <span className="block h-5 w-[3px] rounded-full" style={{ background: priorityColor[prio] }} />
                  </td>
                  <td className="px-3 py-2">
                    {taskColor[str(t, "color")] && <span className="mr-2 inline-block size-2 rounded-full align-middle" style={{ background: taskColor[str(t, "color")] }} />}
                    <button className={clsx("text-left hover:text-accent", status === "done" && "text-muted line-through")} onClick={() => edit(t.id)}>
                      {title(t)}
                    </button>
                    {list(t, "tags").length > 0 && <span className="ml-2 text-xs text-faint">{list(t, "tags").map((x) => `#${x}`).join(" ")}</span>}
                  </td>
                  {showProject && <td className="px-3 py-2 text-xs text-muted">{t.project ? projectName.get(t.project) ?? t.project : "Global"}</td>}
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
                  <td className="px-3 py-2 text-xs text-faint tabular">{new Date(t.mtime).toLocaleDateString(LOCALE, { month: "short", day: "numeric" })}</td>
                </motion.tr>
              );
            })}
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
            <h3 className="display text-md font-semibold w-48">{cursor.toLocaleDateString(LOCALE, { month: "long", year: "numeric" })}</h3>
            <IconButton label="Previous month" onClick={() => move(-1)}>
              <ChevronLeft size={16} />
            </IconButton>
            <IconButton label="Next month" onClick={() => move(1)}>
              <ChevronRight size={16} />
            </IconButton>
            <Button size="sm" variant="ghost" onClick={() => setCursor(new Date(new Date().getFullYear(), new Date().getMonth(), 1))}>
              Today
            </Button>
            <span className="ml-auto text-xs text-faint">Drag a task onto a day to set its due date</span>
          </div>
          <div className="grid grid-cols-7 border-y border-line text-xs text-faint">
            {["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map((d) => (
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
                      {(byDay.get(key)?.length ?? 0) > 4 && <div className="px-1 text-2xs text-faint">+{byDay.get(key)!.length - 4} more</div>}
                    </DayCell>
                  );
                })}
              </motion.div>
            </AnimatePresence>
          </div>
        </div>
        <Unscheduled tasks={unscheduled} onOpen={edit} />
      </div>
      <DragOverlay dropAnimation={null}>{drag && <div className="rounded-md border border-accent bg-surface px-2 py-1 text-xs shadow-[var(--shadow-pop)]">{title(drag)}</div>}</DragOverlay>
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
      <span className="truncate">{title(t)}</span>
    </button>
  );
}

function Unscheduled({ tasks, onOpen }: { tasks: RecordT[]; onOpen: (id: string) => void }) {
  const { setNodeRef, isOver } = useDroppable({ id: "unscheduled" });
  return (
    <div ref={setNodeRef} className={clsx("flex w-64 shrink-0 flex-col rounded-2xl border bg-panel", isOver ? "border-accent" : "border-line-soft")}>
      <div className="px-3.5 pt-3 pb-2 text-sm font-semibold">
        No due date <span className="text-xs font-normal text-faint">{tasks.length}</span>
      </div>
      <div data-flip-scope className="flex-1 space-y-0.5 overflow-y-auto px-2 pb-2">
        {tasks.map((t) => (
          <CalTask key={t.id} t={t} onOpen={() => onOpen(t.id)} />
        ))}
      </div>
    </div>
  );
}

