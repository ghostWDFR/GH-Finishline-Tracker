import { useMemo } from "react";
import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { applyTheme } from "./themes";
import { applyLanguage } from "./i18n";
import { showExternalChange } from "./agentMotion";
import { api, errorText, type Activity, type AppInfo, type Fields, type RecordT, type Snapshot } from "./api";

export type View =
  | "dashboard"
  | "tasks"
  | "projects"
  | "project"
  | "repositories"
  | "subscriptions"
  | "income"
  | "expenses"
  | "docs"
  | "reports"
  | "agents"
  | "support"
  | "settings";

export interface Route {
  view: View;
  id?: string;
}

export interface Toast {
  id: number;
  kind: "ok" | "error" | "info";
  text: string;
}

interface State {
  info: AppInfo | null;
  snap: Snapshot | null;
  booted: boolean;
  route: Route;
  toasts: Toast[];
  paletteOpen: boolean;
  quickTask: { open: boolean; project?: string | null; status?: string; group?: string };
  editing: string | null; // record id open in the side panel
  activity: Activity[];
  /** Folds the sidebar away or brings it back; remembered in settings.json. */
  toggleSidebar: () => void;
  lastExternal: number; // timestamp of the last external change (for the status pulse)

  boot: () => Promise<void>;
  reload: () => Promise<void>;
  refreshInfo: () => Promise<void>;
  go: (route: Route) => void;
  toast: (text: string, kind?: Toast["kind"]) => void;
  setPalette: (open: boolean) => void;
  openQuickTask: (opts?: { project?: string | null; status?: string; group?: string }) => void;
  closeQuickTask: () => void;
  edit: (id: string | null) => void;
  setTheme: (t: string) => void;
  /** Switches the language of the interface at once; `App` draws everything again. */
  setLanguage: (id: string) => void;
  setAnonymous: (p: { enabled?: boolean; project?: string; section?: string; hidden?: boolean }) => Promise<void>;

  /** Optimistic frontmatter update; rolls back on error. */
  patch: (id: string, changes: Fields, body?: string) => Promise<RecordT | null>;
  createRecord: (kind: string, fields: Fields, body?: string) => Promise<RecordT | null>;
}

let toastId = 1;
let listening = false;
/** A change made outside the window (an agent, another editor) is waiting to be drawn with motion. */
let externalPending = false;

/**
 * Reloads arrive from several places at once (the file watcher, every write of the window) and
 * a snapshot can take a while with many records. Only the last reload started is drawn: an older
 * one that finished later used to put the board back as it was a moment ago, so a dropped card
 * jumped back and an opened folder closed and opened again.
 */
let reloadRun = 0;
/**
 * Writes of the window in progress. A snapshot read meanwhile would show some files written and
 * some not, and undo the change already drawn on screen; the reload waits for the writes to end.
 */
let writing = 0;
let reloadWanted = false;
/** The records of the last snapshot as the core sent them, by id. */
let known = new Map<string, RecordT>();

/**
 * Runs the window's own file writes. While any is in progress, reloads wait; one reload follows
 * the last of them if any was asked for meanwhile.
 */
export async function whileWriting<T>(work: () => Promise<T>): Promise<T> {
  writing++;
  try {
    return await work();
  } finally {
    writing--;
    if (writing === 0 && reloadWanted) {
      reloadWanted = false;
      void useStore.getState().reload();
    }
  }
}

/**
 * The new snapshot keeps every record object whose file did not change, and the very same list
 * when nothing changed: the views then draw again only what changed. With many tasks (archived
 * ones included) every reload used to draw the whole board anew, also in the middle of a drag.
 */
function reuse(next: Snapshot): Snapshot {
  const prev = known;
  let same = prev.size === next.records.length;
  const records = next.records.map((r) => {
    const old = prev.get(r.id);
    if (old && old.hash === r.hash && old.path === r.path && old.mtime === r.mtime) return old;
    same = false;
    return r;
  });
  known = new Map(records.map((r) => [r.id, r]));
  const before = useStore.getState().snap;
  return { ...next, records: same && before && sameRecords(before.records, records) ? before.records : records };
}
const sameRecords = (a: RecordT[], b: RecordT[]) => a.length === b.length && a.every((r, i) => r === b[i]);

export const useStore = create<State>((set, get) => ({
  info: null,
  snap: null,
  booted: false,
  route: { view: "dashboard" },
  toasts: [],
  paletteOpen: false,
  quickTask: { open: false },
  editing: null,
  activity: [],
  toggleSidebar: () => {
    const info = get().info;
    if (!info) return;
    const next = !info.settings.sidebar_collapsed;
    set({ info: { ...info, settings: { ...info.settings, sidebar_collapsed: next } } });
    api.savePreferences({ sidebarCollapsed: next }).catch(() => undefined);
  },
  lastExternal: 0,

  boot: async () => {
    const info = await api.appInfo();
    applyTheme(info.settings.theme);
    applyLanguage(info.settings.language);
    set({ info });
    if (info.workspace_open) {
      try {
        set({ snap: reuse(await api.snapshot()) });
      } catch (e) {
        get().toast(errorText(e), "error");
      }
    }
    try {
      set({ activity: await api.mcpActivity() });
    } catch {
      /* ignore */
    }
    set({ booted: true });
    if (!listening) {
      listening = true;
      let timer: number | undefined;
      await listen<{ paths: string[]; source: string }>("workspace://changed", (ev) => {
        if (ev.payload.source !== "ui") set({ lastExternal: Date.now() });
        if (ev.payload.source === "agent" || ev.payload.source === "external") externalPending = true;
        window.clearTimeout(timer);
        timer = window.setTimeout(() => get().reload(), 120);
      });
      await listen<Activity>("mcp://activity", (ev) => {
        set((s) => ({ activity: [ev.payload, ...s.activity].slice(0, 300) }));
      });
      // "New task" in the tray menu.
      await listen("tray://new-task", () => {
        if (get().snap) get().openQuickTask();
      });
      // A notice was clicked: open the section it is about.
      // `tasks:<id>` opens that task on the board.
      await listen<string>("notice://open", (ev) => {
        if (!get().snap) return;
        const [view, id] = ev.payload.split(":");
        get().go({ view: view as View });
        if (id) get().edit(id);
      });
    }
  },

  reload: async () => {
    if (!get().info?.workspace_open && !get().snap) return;
    if (writing > 0) {
      reloadWanted = true;
      return;
    }
    const run = ++reloadRun;
    try {
      const raw = await api.snapshot();
      // A newer reload is on its way, or a write started meanwhile: this snapshot is already old.
      if (run !== reloadRun) return;
      if (writing > 0) {
        reloadWanted = true;
        return;
      }
      const next = reuse(raw);
      const before = get().snap;
      if (before && before.records === next.records && before.root === next.root && before.name === next.name && JSON.stringify([before.config, before.issues]) === JSON.stringify([next.config, next.issues])) {
        externalPending = false;
        return;
      }
      if (externalPending && before && before.root === next.root) {
        externalPending = false;
        const known = new Map(before.records.map((r) => [r.id, r.hash]));
        const touched = new Set(next.records.filter((r) => known.get(r.id) !== r.hash).map((r) => r.id));
        showExternalChange(() => set({ snap: next }), touched);
      } else {
        externalPending = false;
        set({ snap: next });
      }
    } catch (e) {
      get().toast(errorText(e), "error");
    }
  },

  refreshInfo: async () => set({ info: await api.appInfo() }),

  go: (route) => set({ route, editing: route.view === "tasks" ? get().editing : null }),

  toast: (text, kind = "info") => {
    const id = toastId++;
    set((s) => ({ toasts: [...s.toasts, { id, kind, text }] }));
    window.setTimeout(() => set((s) => ({ toasts: s.toasts.filter((t) => t.id !== id) })), kind === "error" ? 7000 : 3200);
  },

  setPalette: (open) => set({ paletteOpen: open }),
  openQuickTask: (opts) => set({ quickTask: { open: true, ...opts } }),
  closeQuickTask: () => set({ quickTask: { open: false } }),
  edit: (id) => set({ editing: id }),

  setTheme: (t) => {
    applyTheme(t);
    const info = get().info;
    if (info) set({ info: { ...info, settings: { ...info.settings, theme: t } } });
    api.savePreferences({ theme: t }).catch(() => undefined);
  },

  setLanguage: (id) => {
    applyLanguage(id);
    const info = get().info;
    if (info) set({ info: { ...info, settings: { ...info.settings, language: id } } });
    api.savePreferences({ language: id }).catch((e) => get().toast(errorText(e), "error"));
  },

  setAnonymous: async (p) => {
    try {
      const settings = await api.setAnonymous(p);
      const info = get().info;
      if (info) set({ info: { ...info, settings } });
    } catch (e) {
      get().toast(errorText(e), "error");
    }
  },

  patch: async (id, changes, body) => {
    const before = get().snap;
    if (before) {
      set({
        snap: {
          ...before,
          records: before.records.map((r) => {
            if (r.id !== id) return r;
            const fm = { ...r.fm };
            for (const [k, v] of Object.entries(changes)) {
              if (v === null) delete fm[k];
              else fm[k] = v;
            }
            return { ...r, fm, body: body ?? r.body };
          }),
        },
      });
    }
    try {
      const rec = await whileWriting(() => api.update(id, changes, { body }));
      await get().reload();
      return rec;
    } catch (e) {
      if (before) set({ snap: before });
      get().toast(errorText(e), "error");
      return null;
    }
  },

  createRecord: async (kind, fields, body) => {
    try {
      const rec = await api.create(kind, fields, body);
      await get().reload();
      return rec;
    } catch (e) {
      get().toast(errorText(e), "error");
      return null;
    }
  },
}));

/** Convenience selectors. */
export function useRecords(kind?: string): RecordT[] {
  const all = useStore((s) => s.snap?.records ?? EMPTY);
  return useMemo(() => (kind ? all.filter((r) => r.type === kind) : all), [all, kind]);
}
const EMPTY: RecordT[] = [];

export function useRecord(id: string | null | undefined): RecordT | undefined {
  return useStore((s) => (id ? s.snap?.records.find((r) => r.id === id) : undefined));
}
