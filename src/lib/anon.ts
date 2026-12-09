import { createElement, useMemo } from "react";
import { title } from "./meta";
import type { Activity, RecordT } from "./api";
import { useStore } from "./store";

const NONE: string[] = [];

/** Pages about money: each can be blurred as a whole in anonymous mode (and is, by default). */
export type MoneySection = "subscriptions" | "income" | "expenses";

/** Class for anything that may need hiding: "anon" animates the blur in/out. */
export const anonCls = (hidden: boolean) => (hidden ? "anon is-hidden" : "anon");

/**
 * Anonymous (screen-sharing) mode. `hidden(projectId)` is true when the mode is on and the project
 * is marked as hidden; every view blurs all information that belongs to such a project.
 */
export function useAnon() {
  const on = useStore((s) => !!s.info?.settings.anonymous_mode);
  const ids = useStore((s) => s.info?.settings.anonymous_projects ?? NONE);
  // Each workspace has its own list; one that is not listed hides every money page.
  const shown = useStore((s) => s.info?.settings.anonymous_shown?.[s.info.settings.workspace ?? ""] ?? NONE);
  return useMemo(() => {
    const set = new Set(ids);
    const sectionMarked = (section: MoneySection) => !shown.includes(section);
    const hidden = (projectId?: string | null) => on && !!projectId && set.has(projectId);
    return {
      on,
      marked: set,
      hidden,
      /** Is this money page set to be hidden in anonymous mode? */
      sectionMarked,
      /** True when the mode is on and the page is hidden: blur its amounts. */
      section: (section: MoneySection) => on && sectionMarked(section),
      cls: (projectId?: string | null) => anonCls(hidden(projectId)),
      /** Any record: its own project, or itself when it is a project. */
      rec: (r?: RecordT | null) => !!r && hidden(r.type === "project" ? r.id : r.project),
      /** Project name for menus and selects, blurred when hidden. */
      name: (p: RecordT) => createElement("span", { className: anonCls(hidden(p.id)) }, title(p)),
      /** Agent activity lines mention ids like `project=my-game` or `id=task-my-game-001`. */
      activity: (a: Activity) => on && [...set].some((id) => a.summary.includes(`=${id}`) || a.summary.includes(`-${id}-`)),
      /** A line of the agent log: hidden when its arguments or changes name a hidden project's id. */
      logText: (text: string) => on && [...set].some((id) => text.includes(id)),
    };
  }, [on, ids, shown]);
}
