import type { ReactNode } from "react";

/**
 * The app's own drawings for task icons and task folders. Every shape is made for a 24-point
 * grid and drawn with one round stroke in the colour of the text around it. The names of the
 * task icons are fixed by the schema (`TASK_ICONS` in `lib/meta.ts`).
 */
const TASK_SHAPES: Record<string, ReactNode> = {
  bug: (
    <>
      <ellipse cx="12" cy="14.5" rx="4.5" ry="5.5" />
      <path d="M9 9.6a3 3 0 0 1 6 0M12 9v11M10 6.5 8.5 4.5M14 6.5l1.5-2M7.6 12.5H4.5M7.5 15.5h-3M8.4 18.3l-2 1.7M16.4 12.5h3.1M16.5 15.5h3M15.6 18.3l2 1.7" />
    </>
  ),
  fix: <path d="M15.6 4.6a4.5 4.5 0 0 0-5.3 6l-6 6a2.05 2.05 0 0 0 2.9 2.9l6-6a4.5 4.5 0 0 0 6-5.3l-2.7 2.7-2.6-.7-.7-2.6z" />,
  feature: <path d="M11 4l1.9 5.1L18 11l-5.1 1.9L11 18l-1.9-5.1L4 11l5.1-1.9zM18.5 15.5v4M16.5 17.5h4" />,
  idea: <path d="M8.2 14.2a5.5 5.5 0 1 1 7.6 0c-.6.6-.8 1.2-.8 1.8v1H9v-1c0-.6-.2-1.2-.8-1.8zM10 20.5h4" />,
  code: <path d="M8.5 7.5 4 12l4.5 4.5M15.5 7.5 20 12l-4.5 4.5M13.5 5.5l-3 13" />,
  test: <path d="M9.5 3.5h5M10.5 3.5v6L5.3 18.2a1.6 1.6 0 0 0 1.4 2.3h10.6a1.6 1.6 0 0 0 1.4-2.3L13.5 9.5v-6M7.8 15h8.4" />,
  docs: <path d="M7 3.5h7l4 4V19a1.5 1.5 0 0 1-1.5 1.5h-9A1.5 1.5 0 0 1 6 19V4.5a1 1 0 0 1 1-1zM14 3.5v4h4M9 12.5h6M9 16h6" />,
  design: <path d="M4 20l1-4.5L16.5 4a2.1 2.1 0 0 1 3 3L8 18.5zM14.5 6 18 9.5" />,
  art: (
    <>
      <rect x="3.5" y="5" width="17" height="14" rx="2" />
      <circle cx="9" cy="10" r="1.5" />
      <path d="M4 17.5 8.5 13l3.5 3.5 3-3 5 5" />
    </>
  ),
  audio: (
    <>
      <circle cx="7.3" cy="17.5" r="2.3" />
      <circle cx="16.3" cy="15.5" r="2.3" />
      <path d="M9.6 17.5V6.2l9-2v11.3" />
    </>
  ),
  video: (
    <>
      <rect x="3.5" y="5.5" width="17" height="13" rx="2" />
      <path d="M10.5 9.3v5.4l4.5-2.7z" />
    </>
  ),
  data: (
    <>
      <ellipse cx="12" cy="6.5" rx="7" ry="3" />
      <path d="M5 6.5v11c0 1.7 3.1 3 7 3s7-1.3 7-3v-11M5 12c0 1.7 3.1 3 7 3s7-1.3 7-3" />
    </>
  ),
  build: <path d="M12 3.5l7.5 4v9l-7.5 4-7.5-4v-9zM4.5 7.5l7.5 4 7.5-4M12 11.5v9" />,
  release: (
    <>
      <path d="M12 3c3 2.2 4.5 5.4 4.5 9.2V16h-9v-3.8C7.5 8.4 9 5.2 12 3zM7.5 12.5l-3 3.2V19l3-3M16.5 12.5l3 3.2V19l-3-3M10.5 19c.4 1 .9 1.6 1.5 2 .6-.4 1.1-1 1.5-2" />
      <circle cx="12" cy="10" r="1.6" />
    </>
  ),
  research: (
    <>
      <circle cx="10.5" cy="10.5" r="6" />
      <path d="M15 15l5 5" />
    </>
  ),
  review: (
    <>
      <path d="M2.5 12c2.4-4.3 5.6-6.5 9.5-6.5s7.1 2.2 9.5 6.5c-2.4 4.3-5.6 6.5-9.5 6.5S4.9 16.3 2.5 12z" />
      <circle cx="12" cy="12" r="2.8" />
    </>
  ),
  security: <path d="M12 3.5l7 2.5v5.5c0 4.3-2.7 7.4-7 9-4.3-1.6-7-4.7-7-9V6zM9 12l2.2 2.2L15 10.3" />,
  speed: <path d="M13 3 5.5 13.5H11L10 21l8-11h-5.5z" />,
  money: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M14.6 9.6c-.5-.8-1.4-1.2-2.6-1.2-1.6 0-2.7.7-2.7 1.8s.9 1.6 2.7 1.8 2.8.7 2.8 1.9-1.2 1.8-2.8 1.8c-1.3 0-2.3-.5-2.8-1.3M12 6.8v1.6M12 15.7v1.5" />
    </>
  ),
  chat: <path d="M4.5 5.5h15a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H11l-4.5 3.5v-3.5h-2a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1z" />,
  question: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M9.6 9.6a2.5 2.5 0 1 1 3.6 2.3c-.8.4-1.2 1-1.2 1.8v.3M12 17.1v.1" />
    </>
  ),
  star: <path d="M12 3.8l2.5 5.2 5.7.8-4.1 4 1 5.7-5.1-2.7-5.1 2.7 1-5.7-4.1-4 5.7-.8z" />,
  flag: <path d="M6 21V4M6 4.5h11l-2.2 3.8 2.2 3.8H6" />,
  web: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M3.5 12h17M12 3.5c2.3 2.4 3.5 5.2 3.5 8.5s-1.2 6.1-3.5 8.5c-2.3-2.4-3.5-5.2-3.5-8.5S9.7 5.9 12 3.5z" />
    </>
  ),
};

const FOLDER_SHAPES = {
  closed: <path d="M3.5 7A1.5 1.5 0 0 1 5 5.5h4.2l2 2.2H19a1.5 1.5 0 0 1 1.5 1.5v8.3A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z" />,
  open: <path d="M3.5 17.5V7A1.5 1.5 0 0 1 5 5.5h4.2l2 2.2H18a1.5 1.5 0 0 1 1.5 1.5v1.3M5.2 19a1.4 1.4 0 0 1-1.3-1.9l2-5.6a1.5 1.5 0 0 1 1.4-1h13a1 1 0 0 1 .9 1.4l-2.2 6.1a1.5 1.5 0 0 1-1.4 1z" />,
  add: <path d="M3.5 7A1.5 1.5 0 0 1 5 5.5h4.2l2 2.2H19a1.5 1.5 0 0 1 1.5 1.5v8.3A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5zM12 10.5v5M9.5 13h5" />,
};

function Drawing({ size, className, children }: { size: number; className?: string; children: ReactNode }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.75} strokeLinecap="round" strokeLinejoin="round" aria-hidden className={className}>
      {children}
    </svg>
  );
}

/** Is this the name of a task icon the app can draw? Files may carry anything. */
export const hasTaskIcon = (name: string) => name in TASK_SHAPES;

/** The icon of a task. Draws nothing for a name the app does not know. */
export function TaskIcon({ name, size = 14, className }: { name: string; size?: number; className?: string }) {
  const shape = TASK_SHAPES[name];
  return shape ? (
    <Drawing size={size} className={className}>
      {shape}
    </Drawing>
  ) : null;
}

/** A task folder: closed, open, or with a plus for "New group". */
export function FolderIcon({ state = "closed", size = 16, className }: { state?: keyof typeof FOLDER_SHAPES; size?: number; className?: string }) {
  return (
    <Drawing size={size} className={className}>
      {FOLDER_SHAPES[state]}
    </Drawing>
  );
}
