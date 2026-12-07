import type { RecordT } from "./api";
import { isOpenTask, isOverdue, list, sortProjects, str, taskRank, today } from "./meta";

/**
 * What can be worked on now, and what stands in the way.
 *
 * A task is blocked when its status says so or when a task it depends on is still open. A blocked
 * task never ranks above one that can be done, however late it is: being late does not make it
 * doable. Tasks of a project that is paused or finished are left out of the ranking altogether.
 */

/** Project statuses whose tasks are not offered as work for now. */
const PARKED = ["paused", "done", "abandoned", "archived"];

export const isParkedProject = (p: RecordT | undefined) => PARKED.includes(str(p, "status"));

/** Open tasks this task waits for (`depends_on`). */
export function waitingOn(t: RecordT, tasks: Map<string, RecordT>): RecordT[] {
  return list(t, "depends_on")
    .map((id) => tasks.get(id))
    .filter((d): d is RecordT => !!d && d.id !== t.id && isOpenTask(d));
}

export const isBlockedTask = (t: RecordT, tasks: Map<string, RecordT>) => str(t, "status") === "blocked" || waitingOn(t, tasks).length > 0;

/** Open, blocked tasks that wait for this task: finishing it moves them forward. */
export function unblocks(t: RecordT, all: RecordT[]): RecordT[] {
  return all.filter((x) => x.id !== t.id && isOpenTask(x) && list(x, "depends_on").includes(t.id));
}

const projectRank = (p: RecordT | undefined) => ["P1", "P2", "P3", "P4"].indexOf(str(p, "priority")) + 1 || 5;

/**
 * Open tasks in the order they are worth doing: tasks that can be done first, blocked ones after
 * them. Backlog tasks and tasks of parked projects are not listed.
 */
export function rankWork(tasks: RecordT[], projects: RecordT[]): RecordT[] {
  const byId = new Map(tasks.map((t) => [t.id, t]));
  const project = new Map(projects.map((p) => [p.id, p]));
  const score = (t: RecordT) => {
    if (isBlockedTask(t, byId)) return 1000 + taskRank(t) * 2 + projectRank(t.project ? project.get(t.project) : undefined);
    return (isOverdue(t) ? -10 : 0) + (str(t, "status") === "in_progress" ? -2 : 0) + taskRank(t) * 2 + projectRank(t.project ? project.get(t.project) : undefined);
  };
  return tasks
    .filter((t) => isOpenTask(t) && str(t, "status") !== "backlog" && !(t.project && isParkedProject(project.get(t.project))))
    .sort((a, b) => score(a) - score(b));
}

export interface Blocker {
  /** The blocked task; absent for the project's own `blockers` text. */
  task?: RecordT;
  /** What is in the way, in words. */
  text: string;
  /** The open tasks that clear it. Empty when nobody wrote down what clears it. */
  clearedBy: RecordT[];
}

export interface Focus {
  project: RecordT;
  /** The one task to do; absent when the project has no task that can be done. */
  task?: RecordT;
  /** Blocked tasks that move once `task` is done. */
  clears: RecordT[];
  blockers: Blocker[];
}

/**
 * One active project and one task in it that can be done today. The project is the first active
 * one (by priority, then finish score) that has such a task; without any, the first active one.
 */
export function pickFocus(projects: RecordT[], tasks: RecordT[]): Focus | null {
  const active = sortProjects(projects.filter((p) => (str(p, "status") || "active") === "active"));
  if (!active.length) return null;
  const byId = new Map(tasks.map((t) => [t.id, t]));
  const t0 = today();
  const doable = (p: RecordT) => {
    const mine = tasks.filter((t) => t.project === p.id && isOpenTask(t) && str(t, "status") !== "backlog" && !isBlockedTask(t, byId));
    const score = (t: RecordT) =>
      (str(t, "status") === "in_progress" ? -4 : 0) + (isOverdue(t) ? -3 : 0) + (str(t, "due").slice(0, 10) === t0 ? -2 : 0) + (unblocks(t, tasks).length ? -2 : 0) + taskRank(t) * 2;
    return mine.sort((a, b) => score(a) - score(b))[0];
  };
  let project = active[0];
  let task = doable(project);
  for (const p of active) {
    const t = doable(p);
    if (t) {
      project = p;
      task = t;
      break;
    }
  }
  const blockers: Blocker[] = tasks
    .filter((t) => t.project === project.id && isOpenTask(t) && isBlockedTask(t, byId))
    .sort((a, b) => taskRank(a) - taskRank(b))
    .map((t) => ({ task: t, text: "", clearedBy: waitingOn(t, byId) }));
  const own = str(project, "blockers");
  if (own) blockers.unshift({ text: own, clearedBy: [] });
  return { project, task, clears: task ? unblocks(task, tasks) : [], blockers };
}
