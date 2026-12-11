import { create } from "zustand";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorText, type UpdateInfo } from "./api";
import { useStore } from "./store";
import { tr } from "./i18n";

/** idle → checking → available → downloading → ready (waiting for a restart). */
export type UpdatePhase = "idle" | "checking" | "available" | "downloading" | "ready";

interface UpdateState {
  phase: UpdatePhase;
  release: UpdateInfo | null;
  /** Downloaded part, 0 to 1. */
  progress: number;
  /** The "restart now?" question is on screen. */
  asking: boolean;
  check: () => Promise<void>;
  download: () => Promise<void>;
  install: () => Promise<void>;
  setAsking: (asking: boolean) => void;
}

const toast = (text: string, kind?: "ok" | "error" | "info") => useStore.getState().toast(text, kind);

/** Update state. Nothing here runs on its own: every step starts with a click. */
export const useUpdate = create<UpdateState>((set, get) => ({
  phase: "idle",
  release: null,
  progress: 0,
  asking: false,

  check: async () => {
    if (get().phase !== "idle") return;
    set({ phase: "checking" });
    try {
      const release = await api.checkUpdate();
      if (release.available) {
        set({ phase: "available", release });
        toast(tr("Version {latest} is available. You have {current}.", { latest: release.latest, current: release.current }), "info");
      } else {
        set({ phase: "idle", release });
        toast(tr("You have the latest version, {current}.", { current: release.current }), "ok");
      }
    } catch (e) {
      set({ phase: "idle" });
      toast(errorText(e), "error");
    }
  },

  download: async () => {
    const { phase, release } = get();
    if (phase !== "available" || !release) return;
    if (!release.asset) {
      toast(tr("Version {latest} has no ready build for this system. The release page opens in your browser.", { latest: release.latest }), "info");
      openUrl(release.page_url).catch(() => undefined);
      return;
    }
    set({ phase: "downloading", progress: 0 });
    const stop = await listen<{ done: number; total: number }>("update://progress", (ev) => {
      const { done, total } = ev.payload;
      if (total > 0) set({ progress: Math.min(1, done / total) });
    });
    try {
      await api.downloadUpdate();
      set({ phase: "ready", progress: 1, asking: true });
    } catch (e) {
      set({ phase: "available", progress: 0 });
      toast(errorText(e), "error");
    } finally {
      stop();
    }
  },

  install: async () => {
    set({ asking: false });
    try {
      await api.installUpdate();
    } catch (e) {
      toast(errorText(e), "error");
    }
  },

  setAsking: (asking) => set({ asking }),
}));
