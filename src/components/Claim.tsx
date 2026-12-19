import clsx from "clsx";
import { Bot, X } from "lucide-react";
import type { RecordT } from "../lib/api";
import { CLAIM_FIELDS, claimOf, title } from "../lib/meta";
import { useStore } from "../lib/store";
import { tr } from "../lib/i18n";

/**
 * Frees a task an agent claimed (`claim_task`). The owner is never locked out by a claim: this
 * clears it at once, and the agent that held it is refused on its next change and takes another task.
 */
export function useReleaseClaim() {
  const patch = useStore((s) => s.patch);
  const toast = useStore((s) => s.toast);
  return async (t: RecordT) => {
    const changes = Object.fromEntries(CLAIM_FIELDS.map((k) => [k, null]));
    if (await patch(t.id, changes)) toast(tr("Released: {title}", { title: title(t) }), "ok");
  };
}

/**
 * Who works on the task and until when, with a button that frees it. Nothing while the task is
 * not claimed or its claim has run out. Inside a card the button does not open the task.
 */
export function ClaimBadge({ t, className }: { t: RecordT; className?: string }) {
  const release = useReleaseClaim();
  const claim = claimOf(t);
  if (!claim) return null;
  return (
    <span
      className={clsx("inline-flex max-w-full items-center gap-1 rounded-md bg-[color-mix(in_oklab,var(--accent)_14%,transparent)] py-px pl-1.5 pr-0.5 text-2xs text-accent", className)}
      data-tip={tr("{agent} until {time}", { agent: claim.by, time: claim.until })}
    >
      <Bot size={11} className="shrink-0" />
      <span className="min-w-0 truncate">{tr("{agent} until {time}", { agent: claim.by, time: claim.until })}</span>
      <button
        type="button"
        aria-label={tr("Release the task: other agents can take it")}
        data-tip={tr("Release the task: other agents can take it")}
        onPointerDown={(e) => e.stopPropagation()}
        onClick={(e) => {
          e.stopPropagation();
          void release(t);
        }}
        className="grid size-4 shrink-0 place-items-center rounded hover:bg-[color-mix(in_oklab,var(--accent)_25%,transparent)]"
      >
        <X size={10} />
      </button>
    </span>
  );
}
