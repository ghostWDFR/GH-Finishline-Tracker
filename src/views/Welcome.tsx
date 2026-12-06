import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { motion } from "motion/react";
import { FolderOpen, FolderPlus, History } from "lucide-react";
import { useEffect, useState } from "react";
import clsx from "clsx";
import { api, errorText } from "../lib/api";
import { useStore } from "../lib/store";
import { Logo } from "../components/Shell";
import { Button, Label, Modal, Spinner } from "../components/ui";

/** First run: create a new workspace folder, or open one this app created before. */
export function Welcome() {
  const info = useStore((s) => s.info);
  const toast = useStore((s) => s.toast);
  const [busy, setBusy] = useState(false);
  const [creating, setCreating] = useState(false);
  const [notWorkspace, setNotWorkspace] = useState<string | null>(null);

  const enter = async (snap: Awaited<ReturnType<typeof api.openWorkspace>>) => {
    useStore.setState({ snap, info: await api.appInfo(), route: { view: "dashboard" } });
  };

  /** "Open existing": only real workspaces open directly; anything else is explained. */
  const openExisting = async (path?: string) => {
    const d = path ?? (await openDialog({ directory: true, title: "Open a workspace folder" }));
    if (typeof d !== "string") return;
    setBusy(true);
    try {
      const i = await api.inspectFolder(d);
      if (i.is_workspace) await enter(await api.openWorkspace(d, false));
      else setNotWorkspace(d);
    } catch (e) {
      toast(errorText(e), "error");
    }
    setBusy(false);
  };

  const convertInPlace = async () => {
    if (!notWorkspace) return;
    setBusy(true);
    try {
      const name = notWorkspace.split(/[\\/]/).filter(Boolean).pop() ?? "Workspace";
      await enter(await api.openWorkspace(notWorkspace, true, name));
      toast("Workspace created in that folder — existing files were left untouched", "ok");
      setNotWorkspace(null);
    } catch (e) {
      toast(errorText(e), "error");
    }
    setBusy(false);
  };

  const recents = info?.settings.recent_workspaces ?? [];

  return (
    <div className="relative grid h-full place-items-center overflow-hidden">
      {/* Lanes drifting toward the finish line: the one orchestrated moment on first run */}
      <div className="pointer-events-none absolute inset-0 opacity-60">
        {[0.18, 0.3, 0.42, 0.58, 0.7, 0.82].map((y, i) => (
          <div key={y} className="absolute left-0 right-[12%] h-px bg-line-soft" style={{ top: `${y * 100}%` }}>
            <motion.div
              className="absolute top-1/2 h-[3px] -translate-y-1/2 rounded-full"
              style={{ background: ["var(--accent)", "var(--p1)", "var(--p3)", "var(--ok)", "var(--violet)", "var(--orange)"][i] }}
              initial={{ width: "0%" }}
              animate={{ width: `${[78, 54, 91, 36, 66, 47][i]}%` }}
              transition={{ type: "spring", stiffness: 30, damping: 14, delay: 0.2 + i * 0.12 }}
            />
          </div>
        ))}
        <div className="checker absolute bottom-[14%] right-[12%] top-[14%] w-[8px]" />
      </div>

      <motion.div
        initial={{ opacity: 0, y: 12 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.5, ease: [0.22, 1, 0.36, 1], delay: 0.35 }}
        className="relative w-[520px] rounded-3xl border border-line bg-surface/95 p-9 shadow-[var(--shadow-pop)] backdrop-blur"
      >
        <Logo size={34} />
        <h1 className="display mt-5 text-2xl font-semibold leading-[1.1]">Get your projects over the line.</h1>
        <p className="mt-3 text-[15px] text-muted">
          GH Finishline Tracker keeps projects, tasks and subscriptions as plain Markdown files in a folder you choose. Edit them here, in any editor, or let your AI agents do it.
        </p>
        <div className="mt-7 grid grid-cols-2 gap-3">
          <ChoiceButton
            primary
            icon={<FolderPlus size={18} />}
            title="Create workspace"
            hint="Make a new folder for your projects, tasks and subscriptions"
            onClick={() => setCreating(true)}
            disabled={busy}
          />
          <ChoiceButton
            icon={busy ? <Spinner /> : <FolderOpen size={18} />}
            title="Open existing"
            hint="A workspace folder you created earlier"
            onClick={() => openExisting()}
            disabled={busy}
          />
        </div>
        {recents.length > 0 && (
          <div className="mt-7">
            <div className="mb-2 flex items-center gap-1.5 text-xs text-faint">
              <History size={12} /> Recent
            </div>
            {recents.map((r) => (
              <button key={r} onClick={() => openExisting(r)} className="block w-full truncate rounded-lg px-2 py-1.5 text-left font-mono text-xs text-muted hover:bg-hover hover:text-text">
                {r}
              </button>
            ))}
          </div>
        )}
        <p className="mt-7 text-xs text-faint">
          The workspace is where everything is stored as Markdown files. You choose it once; the app reopens it on every start. Your code repositories stay
          where they are — the workspace only links to them.
        </p>
      </motion.div>

      <CreateWorkspace open={creating} onClose={() => setCreating(false)} onCreated={enter} onOpenExisting={(p) => (setCreating(false), openExisting(p))} />

      <Modal open={!!notWorkspace} onClose={() => setNotWorkspace(null)} title="This folder is not a workspace" width={480}>
        <div className="space-y-4 p-5 pt-3">
          <div className="selectable truncate rounded-lg bg-bg px-3 py-2 font-mono text-xs">{notWorkspace}</div>
          <p className="text-sm text-muted">
            A workspace has a <span className="font-mono text-text">workspace.md</span> file. You can turn this folder into one — the app adds its files
            and folders and leaves everything already there untouched — or choose another folder.
          </p>
          <div className="flex justify-end gap-2">
            <Button variant="ghost" onClick={() => (setNotWorkspace(null), openExisting())}>
              Choose another folder
            </Button>
            <Button variant="primary" onClick={convertInPlace} disabled={busy}>
              Make it a workspace
            </Button>
          </div>
        </div>
      </Modal>
    </div>
  );
}

function ChoiceButton({ icon, title, hint, onClick, disabled, primary }: { icon: React.ReactNode; title: string; hint: string; onClick: () => void; disabled?: boolean; primary?: boolean }) {
  return (
    <button
      onClick={onClick}
      disabled={disabled}
      className={clsx(
        "flex flex-col items-start gap-1.5 rounded-xl border p-4 text-left transition-[transform,filter,background,border-color] duration-150 active:scale-[0.98] disabled:opacity-50",
        primary ? "border-transparent bg-accent text-accent-ink hover:brightness-110" : "border-line bg-surface hover:border-faint hover:bg-hover",
      )}
    >
      <span className="flex items-center gap-2 text-sm font-semibold">
        {icon}
        {title}
      </span>
      <span className={clsx("text-xs leading-snug", primary ? "text-accent-ink/75" : "text-muted")}>{hint}</span>
    </button>
  );
}

/** Choose where to create the workspace and name it. */
function CreateWorkspace({
  open,
  onClose,
  onCreated,
  onOpenExisting,
}: {
  open: boolean;
  onClose: () => void;
  onCreated: (snap: Awaited<ReturnType<typeof api.openWorkspace>>) => Promise<void>;
  onOpenExisting: (path: string) => void;
}) {
  const toast = useStore((s) => s.toast);
  const [location, setLocation] = useState("");
  const [name, setName] = useState("Dev Workspace");
  const [busy, setBusy] = useState(false);
  const [target, setTarget] = useState<{ exists: boolean; is_workspace: boolean; empty: boolean } | null>(null);
  const [locOk, setLocOk] = useState<boolean | null>(null);

  const safeName = name.replace(/[<>:"/\\|?*]/g, " ").replace(/\s+/g, " ").trim().replace(/[. ]+$/, "");
  const loc = location.trim().replace(/^["']+|["']+$/g, "").replace(/[\\/]+$/, "");
  const path = loc && safeName ? `${loc}\\${safeName}` : "";

  useEffect(() => {
    if (!loc) return setLocOk(null);
    api.pathInfo(loc).then((i) => setLocOk(i.exists)).catch(() => setLocOk(false));
  }, [loc]);
  useEffect(() => {
    if (!path) return setTarget(null);
    api.inspectFolder(path).then(setTarget).catch(() => setTarget(null));
  }, [path]);

  const canCreate = !!path && locOk === true && !target?.is_workspace && !busy;

  const create = async () => {
    setBusy(true);
    try {
      const snap = await api.openWorkspace(path, true, safeName);
      toast("Workspace created", "ok");
      await onCreated(snap);
      onClose();
    } catch (e) {
      toast(errorText(e), "error");
    }
    setBusy(false);
  };

  const browse = async (title: string, set: (v: string) => void) => {
    const d = await openDialog({ directory: true, title });
    if (typeof d === "string") set(d);
  };

  return (
    <Modal open={open} onClose={onClose} title="Create a workspace" width={560}>
      <form
        className="space-y-4 p-5 pt-3"
        onSubmit={(e) => {
          e.preventDefault();
          if (canCreate) create();
        }}
      >
        <div>
          <Label hint="a new folder is created inside it">Where</Label>
          <div className="flex gap-2">
            <input autoFocus className="field font-mono !text-xs" value={location} onChange={(e) => setLocation(e.target.value)} placeholder="Folder to create the workspace in" spellCheck={false} />
            <Button type="button" icon={<FolderOpen size={15} />} onClick={() => browse("Where to create the workspace", setLocation)}>
              Browse
            </Button>
          </div>
          {locOk === false && <p className="mt-1.5 text-xs text-p1">This folder does not exist.</p>}
        </div>
        <div>
          <Label>Workspace name</Label>
          <input className="field" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        {path && (
          <div className="rounded-lg bg-bg px-3 py-2 text-xs">
            <span className="text-faint">Will be created at </span>
            <span className="selectable font-mono text-text">{path}</span>
            {target?.is_workspace ? (
              <div className="mt-1 text-orange">
                A workspace already exists here.{" "}
                <button type="button" className="underline" onClick={() => onOpenExisting(path)}>
                  Open it instead
                </button>
              </div>
            ) : target?.exists && !target.empty ? (
              <div className="mt-1 text-muted">This folder already has files; they stay untouched.</div>
            ) : null}
          </div>
        )}
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button type="submit" variant="primary" disabled={!canCreate} icon={busy ? <Spinner /> : undefined}>
            Create workspace
          </Button>
        </div>
      </form>
    </Modal>
  );
}
