import clsx from "clsx";
import { Download, RefreshCw, RotateCw } from "lucide-react";
import { useUpdate } from "../lib/update";
import { Button, Modal } from "./ui";

const megabytes = (bytes: number) => `${(bytes / 1024 / 1024).toFixed(1)} MB`;

const PILL =
  "relative mr-1 flex h-7 items-center gap-1.5 overflow-hidden rounded-full border px-2.5 text-xs font-medium transition-colors " +
  "border-[color-mix(in_oklab,var(--ok)_55%,transparent)] bg-[color-mix(in_oklab,var(--ok)_16%,transparent)] text-ok";
const PILL_HOVER = "hover:bg-[color-mix(in_oklab,var(--ok)_28%,transparent)]";

/**
 * Title-bar button for updates. Grey while there is nothing to do; green when a new version
 * can be downloaded, while it downloads (with the percentage) and when it waits for a restart.
 */
export function UpdateButton() {
  const { phase, release, progress, asking, check, download, install, setAsking } = useUpdate();
  const latest = release?.latest ?? "";
  const percent = Math.round(progress * 100);

  let button;
  if (phase === "available") {
    const size = release?.asset?.size;
    button = (
      <button
        className={clsx(PILL, PILL_HOVER)}
        onClick={download}
        data-tip={release?.asset ? `Download version ${latest}${size ? ` (${megabytes(size)})` : ""}` : `Open the page of version ${latest}`}
      >
        <Download size={14} />
        Update to {latest}
      </button>
    );
  } else if (phase === "downloading") {
    button = (
      <div className={PILL} role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent} aria-label={`Downloading version ${latest}`}>
        <span
          className="absolute inset-y-0 left-0 bg-[color-mix(in_oklab,var(--ok)_30%,transparent)] transition-[width] duration-150"
          style={{ width: `${percent}%` }}
        />
        <Download size={14} className="relative" />
        <span className="tabular relative">Downloading {percent}%</span>
      </div>
    );
  } else if (phase === "ready") {
    button = (
      <button className={clsx(PILL, PILL_HOVER)} onClick={() => setAsking(true)} data-tip={`Version ${latest} is downloaded`}>
        <RotateCw size={14} />
        Restart to update
      </button>
    );
  } else {
    const checking = phase === "checking";
    button = (
      <button
        className="grid size-8 place-items-center rounded-md text-muted hover:bg-hover hover:text-text disabled:hover:bg-transparent"
        onClick={check}
        disabled={checking}
        data-tip={checking ? "Checking for updates…" : "Check for updates"}
        aria-label="Check for updates"
      >
        <RefreshCw size={15} className={clsx(checking && "motion-safe:animate-spin")} />
      </button>
    );
  }

  return (
    <>
      {button}
      <Modal open={asking} onClose={() => setAsking(false)} title={`Restart to finish updating to ${latest}?`} width={440}>
        <div className="space-y-4 p-5 pt-3">
          <p className="text-sm text-muted">
            The new version is downloaded. The program closes and opens again as version {latest}. Your workspace files and settings stay as they are.
          </p>
          <div className="flex justify-end gap-2">
            <Button onClick={() => setAsking(false)}>Later</Button>
            <Button variant="primary" autoFocus onClick={install}>
              Restart now
            </Button>
          </div>
        </div>
      </Modal>
    </>
  );
}
