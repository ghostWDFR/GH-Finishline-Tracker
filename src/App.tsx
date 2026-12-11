import { AnimatePresence, motion } from "motion/react";
import { useEffect } from "react";
import { useStore, type Route } from "./lib/store";
import { digitOf, isLetter, isSlash } from "./lib/keys";
import { NAV, Sidebar, TitleBar, Toasts, hiddenSections } from "./components/Shell";
import { Palette } from "./components/Palette";
import { QuickTask, TaskPanel } from "./components/TaskEditor";
import { Spinner } from "./components/ui";
import { Tooltips } from "./components/Tooltip";
import { Dashboard } from "./views/Dashboard";
import { Tasks } from "./views/Tasks";
import { ProjectDetail, Projects } from "./views/Projects";
import { Repositories } from "./views/Repositories";
import { Subscriptions } from "./views/Subscriptions";
import { Income } from "./views/Income";
import { Expenses } from "./views/Expenses";
import { Docs } from "./views/Docs";
import { Reports } from "./views/Reports";
import { Agents } from "./views/Agents";
import { SettingsView } from "./views/Settings";
import { Support } from "./views/Support";
import { Welcome } from "./views/Welcome";

export default function App() {
  const booted = useStore((s) => s.booted);
  const snap = useStore((s) => s.snap);
  const route = useStore((s) => s.route);
  const boot = useStore((s) => s.boot);
  // Read only to draw the whole window again when the language changes: texts are looked up while
  // a component renders (`tr`). Typed text and open dialogs stay as they are.
  useStore((s) => s.info?.settings.language);

  useEffect(() => {
    boot().catch((e) => console.error(e));
  }, [boot]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const s = useStore.getState();
      const typing = (e.target as HTMLElement)?.closest("input, textarea, [contenteditable]");
      let digit: number | null;
      if (e.ctrlKey && isLetter(e, "k")) {
        e.preventDefault();
        s.setPalette(!s.paletteOpen);
      } else if (e.ctrlKey && isLetter(e, "n") && s.snap) {
        e.preventDefault();
        s.openQuickTask();
      } else if (e.ctrlKey && (digit = digitOf(e)) !== null && s.snap) {
        // Each section keeps its own number; a section hidden from the sidebar does not answer.
        const section = NAV.find((n) => n.key === String(digit));
        if (!section || hiddenSections(s.snap.config).has(section.view)) return;
        e.preventDefault();
        s.go({ view: section.view });
      } else if (e.key === "Tab" && !typing && !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey && s.snap && !s.paletteOpen && !document.querySelector('[role="dialog"]')) {
        // Tab shows or hides the sidebar instead of walking the focus over the buttons. In text
        // fields, dialogs and the palette it still moves between the fields.
        e.preventDefault();
        (document.activeElement as HTMLElement | null)?.blur();
        s.toggleSidebar();
      } else if (!typing && !e.ctrlKey && !e.altKey && isSlash(e) && s.snap) {
        e.preventDefault();
        s.setPalette(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  // A button clicked with the mouse must not keep keyboard focus: otherwise the next Space or
  // Enter presses it again and arrow keys stay stuck on it. Keyboard focus (Tab) is untouched —
  // `detail` is 0 for clicks that come from the keyboard.
  useEffect(() => {
    const onClick = (e: MouseEvent) => {
      if (e.detail === 0) return;
      const btn = (e.target as HTMLElement | null)?.closest?.("button, [role=button], a") as HTMLElement | null;
      if (btn && document.activeElement === btn) btn.blur();
    };
    window.addEventListener("click", onClick);
    return () => window.removeEventListener("click", onClick);
  }, []);

  // Block the browser context menu outside text fields: this is a desktop app.
  useEffect(() => {
    const h = (e: MouseEvent) => {
      if (!(e.target as HTMLElement)?.closest("input, textarea, .selectable")) e.preventDefault();
    };
    window.addEventListener("contextmenu", h);
    return () => window.removeEventListener("contextmenu", h);
  }, []);

  return (
    <div className="flex h-full flex-col">
      <TitleBar />
      <div className="flex min-h-0 flex-1">
        {!booted ? (
          <div className="grid flex-1 place-items-center">
            <Spinner size={20} />
          </div>
        ) : !snap ? (
          <div className="flex-1">
            <Welcome />
          </div>
        ) : (
          <>
            <Sidebar />
            <main className="relative min-w-0 flex-1 overflow-hidden">
              <AnimatePresence mode="wait" initial={false}>
                <motion.div
                  key={route.view + (route.view === "project" ? route.id : "")}
                  className="absolute inset-0"
                  initial={{ opacity: 0, y: 8 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -4, transition: { duration: 0.1 } }}
                  transition={{ duration: 0.24, ease: [0.22, 1, 0.36, 1] }}
                >
                  <Screen route={route} />
                </motion.div>
              </AnimatePresence>
            </main>
          </>
        )}
      </div>
      {snap && (
        <>
          <TaskPanel />
          <QuickTask />
          <Palette />
        </>
      )}
      <Toasts />
      <Tooltips />
    </div>
  );
}

/**
 * The page of a route. The route comes from the parent and is not read from the store here:
 * while a page fades out it must keep showing its own route. Reading the store would switch the
 * leaving page to the new one at once, so the new page appeared, faded out and faded in again.
 */
function Screen({ route }: { route: Route }) {
  switch (route.view) {
    case "dashboard":
      return <Dashboard />;
    case "tasks":
      return <Tasks />;
    case "projects":
      return <Projects />;
    case "project":
      return <ProjectDetail id={route.id!} />;
    case "repositories":
      return <Repositories />;
    case "subscriptions":
      return <Subscriptions />;
    case "income":
      return <Income />;
    case "expenses":
      return <Expenses />;
    case "docs":
      return <Docs initialId={route.id} />;
    case "reports":
      return <Reports initialId={route.id} />;
    case "agents":
      return <Agents />;
    case "support":
      return <Support />;
    case "settings":
      return <SettingsView />;
  }
}
