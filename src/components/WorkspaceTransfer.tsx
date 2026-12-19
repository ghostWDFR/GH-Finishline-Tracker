import { open as openDialog, save as saveDialog } from "@tauri-apps/plugin-dialog";
import { Download, Upload } from "lucide-react";
import { useState } from "react";
import { api, errorText, type ImportPlan } from "../lib/api";
import { useStore } from "../lib/store";
import { plural, tr, tx } from "../lib/i18n";
import { today } from "../lib/meta";
import { Button, Modal, Spinner } from "./ui";

/** Packs the open workspace into one archive the owner chooses where to save. */
export function ExportButton() {
  const toast = useStore((s) => s.toast);
  const snap = useStore((s) => s.snap);
  const [busy, setBusy] = useState(false);
  const run = async () => {
    const name = (snap?.name || "Workspace").replace(/[\\/:*?"<>|]/g, "");
    const dest = await saveDialog({ title: tr("Export the workspace"), defaultPath: `${name} ${today()}.zip`, filters: [{ name: "Zip", extensions: ["zip"] }] });
    if (!dest) return;
    setBusy(true);
    try {
      const n = await api.exportWorkspace(dest);
      toast(tr("Exported {count} to {file}", { count: plural(n, "file"), file: dest }), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
    setBusy(false);
  };
  return (
    <Button size="sm" variant="ghost" icon={busy ? <Spinner /> : <Download size={14} />} onClick={run} disabled={busy}>
      {tr("Export the workspace")}
    </Button>
  );
}

/**
 * Import: choose the archive, then the folder; the core says what would happen there before
 * anything is written (`transfer.rs`), and the owner decides.
 */
export function ImportButton({ variant = "ghost" }: { variant?: "ghost" | "primary" }) {
  const toast = useStore((s) => s.toast);
  const [archive, setArchive] = useState("");
  const [plan, setPlan] = useState<ImportPlan | null>(null);
  const [replaceNewer, setReplaceNewer] = useState(false);
  const [busy, setBusy] = useState(false);

  const look = async (zip: string, folder: string) => {
    try {
      setReplaceNewer(false);
      setPlan(await api.importPlan(zip, folder));
    } catch (e) {
      toast(errorText(e), "error");
    }
  };
  const chooseFolder = async (zip = archive) => {
    const folder = await openDialog({ directory: true, title: tr("Where the workspace goes") });
    if (typeof folder === "string") await look(zip, folder);
  };
  const start = async () => {
    const zip = await openDialog({ title: tr("Choose a workspace archive"), filters: [{ name: "Zip", extensions: ["zip"] }] });
    if (typeof zip !== "string") return;
    setArchive(zip);
    await chooseFolder(zip);
  };
  const apply = async () => {
    if (!plan) return;
    setBusy(true);
    try {
      const done = await api.importApply(archive, plan.folder, replaceNewer);
      setPlan(null);
      useStore.setState({ info: await api.appInfo(), snap: await api.snapshot(), route: { view: "dashboard" } });
      toast(done.backup ? tr("Imported: {count}. The replaced files were copied to {folder} first.", { count: plural(done.written, "file"), folder: done.backup }) : tr("Imported: {count}", { count: plural(done.written, "file") }), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
    setBusy(false);
  };

  const list = (title: string, files: string[]) =>
    files.length > 0 && (
      <details className="text-sm">
        <summary className="cursor-pointer text-muted">
          {title}: <span className="tabular text-text">{files.length}</span>
        </summary>
        <ul className="mt-1 max-h-40 overflow-y-auto pl-4 font-mono text-2xs text-faint">
          {files.map((f) => (
            <li key={f}>{f}</li>
          ))}
        </ul>
      </details>
    );

  return (
    <>
      <Button size="sm" variant={variant} icon={<Upload size={14} />} onClick={start}>
        {tr("Import a workspace")}
      </Button>
      <Modal open={!!plan} onClose={() => setPlan(null)} title={tr("Import a workspace")} width={540}>
        {plan && (
          <div className="space-y-4 p-5 pt-3">
            <div className="selectable truncate rounded-lg bg-bg px-3 py-2 font-mono text-xs">{plan.folder}</div>
            {plan.case === "create" && <p className="text-sm text-muted">{tx("The workspace {name} will be created in this folder: {count}.", { name: <b className="text-text">{plan.name}</b>, count: plural(plan.files, "file") })}</p>}
            {plan.case === "update" && (
              <>
                <p className="text-sm text-muted">{tx("This folder holds the same workspace, {name}. The import updates it; files that are not in the archive stay as they are, and every file it replaces is copied first.", { name: <b className="text-text">{plan.name}</b> })}</p>
                {list(tr("Added"), plan.added)}
                {list(tr("Changed"), plan.changed)}
                {plan.newer_on_disk.length > 0 && (
                  <div className="space-y-1.5 rounded-lg border border-[color-mix(in_oklab,var(--orange)_40%,transparent)] px-3 py-2">
                    {list(tr("Newer here than in the archive"), plan.newer_on_disk)}
                    <label className="flex items-center gap-2 text-sm">
                      <input type="checkbox" className="accent-[var(--accent)]" checked={replaceNewer} onChange={(e) => setReplaceNewer(e.target.checked)} />
                      {tr("Replace them with the older files from the archive too")}
                    </label>
                  </div>
                )}
                {!plan.added.length && !plan.changed.length && !plan.newer_on_disk.length && <p className="text-sm text-faint">{tr("Nothing to update: every file is the same.")}</p>}
              </>
            )}
            {plan.case === "other_workspace" && <p className="text-sm text-muted">{tx("Another workspace, {name}, is in this folder. It is not written over: choose another folder.", { name: <b className="text-text">{plan.name}</b> })}</p>}
            {plan.case === "other_files" && <p className="text-sm text-muted">{tx("This folder holds other files; they are not touched. The workspace can go into a new folder inside it: {folder}", { folder: <span className="font-mono text-xs text-text">{plan.suggested}</span> })}</p>}
            <div className="flex items-center justify-end gap-2">
              <Button variant="ghost" onClick={() => chooseFolder()}>
                {tr("Choose another folder")}
              </Button>
              {plan.case === "other_files" && (
                <Button variant="primary" onClick={() => look(archive, plan.suggested)}>
                  {tr("Use the new folder")}
                </Button>
              )}
              {(plan.case === "create" || (plan.case === "update" && (plan.added.length || plan.changed.length || replaceNewer))) && (
                <Button variant="primary" onClick={apply} disabled={busy} icon={busy ? <Spinner /> : undefined}>
                  {plan.case === "create" ? tr("Create the workspace") : tr("Update the workspace")}
                </Button>
              )}
            </div>
          </div>
        )}
      </Modal>
    </>
  );
}
