import { createElement, useMemo } from "react";
import { title } from "./meta";
import type { Activity, RecordT } from "./api";
import { useStore } from "./store";

const NONE: string[] = [];

/** Class for anything that may need hiding: "anon" animates the blur in/out. */
export const anonCls = (hidden: boolean) => (hidden ? "anon is-hidden" : "anon");

/**
 * Anonymous (screen-sharing) mode. `hidden(projectId)` is true when the mode is on and the project
 * is marked as hidden; every view blurs all information that belongs to such a project.
 */
export function useAnon() {
  const on = useStore((s) => !!s.info?.settings.anonymous_mode);
  const ids = useStore((s) => s.info?.settings.anonymous_projects ?? NONE);
  return useMemo(() => {
    const set = new Set(ids);
    const hidden = (projectId?: string | null) => on && !!projectId && set.has(projectId);
    return {
      on,
      marked: set,
      hidden,
      cls: (projectId?: string | null) => anonCls(hidden(projectId)),
      /** Any record: its own project, or itself when it is a project. */
      rec: (r?: RecordT | null) => !!r && hidden(r.type === "project" ? r.id : r.project),
      /** Project name for menus and selects, blurred when hidden. */
      name: (p: RecordT) => createElement("span", { className: anonCls(hidden(p.id)) }, title(p)),
      /** Agent activity lines mention ids like `project=my-game` or `id=task-my-game-001`. */
      activity: (a: Activity) => on && [...set].some((id) => a.summary.includes(`=${id}`) || a.summary.includes(`-${id}-`)),
    };
  }, [on, ids]);
}
