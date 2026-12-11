import { listen } from "@tauri-apps/api/event";
import { X } from "lucide-react";
import { useEffect, useState } from "react";
import { api, type Notice } from "../lib/api";
import { applyTheme } from "../lib/themes";
import { Logo } from "./Shell";
import { applyLanguage, tr } from "../lib/i18n";

/** How long a notice stays on screen when nobody touches it. */
const SHOWN_MS = 12_000;

/**
 * The content of the notice window: a small window in the corner of the screen that the core
 * opens while there is something to say (`notice.rs`) and closes when the last notice is gone.
 * Each row is as high as `ROW` there.
 */
export function NoticeWindow() {
  const [notices, setNotices] = useState<Notice[]>([]);

  useEffect(() => {
    const load = () => api.notices().then(setNotices).catch(() => undefined);
    api
      .appInfo()
      .then(({ settings }) => {
        applyTheme(settings.theme);
        applyLanguage(settings.language);
      })
      .catch(() => undefined);
    load();
    const stop = listen("notice://changed", load);
    return () => {
      stop.then((off) => off());
    };
  }, []);

  return (
    <div className="flex h-full flex-col overflow-hidden border border-line bg-surface">
      {notices.map((n) => (
        <NoticeRow key={n.id} notice={n} />
      ))}
    </div>
  );
}

function NoticeRow({ notice }: { notice: Notice }) {
  // The time runs only while the pointer is away, so a notice cannot vanish while it is read.
  const [held, setHeld] = useState(false);
  useEffect(() => {
    if (held) return;
    const timer = window.setTimeout(() => api.noticeDismiss(notice.id), SHOWN_MS);
    return () => window.clearTimeout(timer);
  }, [held, notice.id]);

  return (
    <div
      role="button"
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(false)}
      onClick={() => api.noticeOpen(notice.id)}
      className="group flex h-[72px] shrink-0 cursor-default items-center gap-3 border-b border-line-soft px-4 last:border-b-0 hover:bg-hover"
    >
      <span className="shrink-0 text-accent">
        <Logo size={20} />
      </span>
      <div className="min-w-0 flex-1">
        <div className="truncate text-sm font-semibold">{notice.title}</div>
        <div className="truncate text-xs text-muted">{notice.text}</div>
      </div>
      <button
        aria-label={tr("Close")}
        onClick={(e) => {
          e.stopPropagation();
          api.noticeDismiss(notice.id);
        }}
        className="grid size-6 shrink-0 place-items-center rounded-md text-faint hover:bg-raised hover:text-text"
      >
        <X size={14} />
      </button>
    </div>
  );
}
