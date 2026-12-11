import clsx from "clsx";
import { Eye, EyeOff } from "lucide-react";
import { useState } from "react";
import { useAnon, type MoneySection } from "../lib/anon";
import { useStore } from "../lib/store";
import { Button, Modal } from "./ui";
import { tr, tx } from "../lib/i18n";

/**
 * Switch at the top of a money page (Subscriptions, Income, Expenses): is the page blurred while
 * anonymous mode is on? It is by default. Showing it asks first, like turning the mode off does:
 * amounts must not become readable by a stray click during a stream.
 */
export function AnonSection({ section, label }: { section: MoneySection; label: string }) {
  const anon = useAnon();
  const setAnonymous = useStore((s) => s.setAnonymous);
  const [confirm, setConfirm] = useState(false);
  const marked = anon.sectionMarked(section);
  return (
    <>
      <button
        role="switch"
        aria-checked={marked}
        onClick={() => (marked ? setConfirm(true) : setAnonymous({ section, hidden: true }))}
        data-tip={marked ? (anon.on ? tr("Hidden now — anonymous mode is on") : tr("Will be hidden when anonymous mode is on")) : tr("Shown in anonymous mode")}
        className={clsx(
          "flex h-8 items-center gap-2 rounded-lg border px-3 text-xs font-medium transition-colors",
          marked ? "border-[color-mix(in_oklab,var(--violet)_45%,transparent)] bg-[color-mix(in_oklab,var(--violet)_12%,transparent)] text-violet" : "border-line text-muted hover:text-text",
        )}
      >
        {marked ? <EyeOff size={14} /> : <Eye size={14} />}
        {marked ? tr("Hidden in anonymous mode") : tr("Hide in anonymous mode")}
      </button>
      <Modal open={confirm} onClose={() => setConfirm(false)} title={tr("Show {label} in anonymous mode?", { label })} width={440}>
        <div className="space-y-4 p-5 pt-3">
          <p className="text-sm text-muted">
            {anon.on
              ? tr("Anonymous mode is on: every amount on the {label} page becomes readable on screen right away.", { label })
              : tr("The {label} page will stay readable when you switch anonymous mode on.", { label })}{" "}
            {tr("Make sure you are not sharing or recording your screen.")}
          </p>
          <div className="flex justify-end gap-2">
            <Button variant="primary" autoFocus onClick={() => setConfirm(false)}>
              {tr("Keep hidden")}
            </Button>
            <Button
              variant="danger"
              onClick={async () => {
                setConfirm(false);
                await setAnonymous({ section, hidden: false });
              }}
            >
              {tx("Show {label}", { label })}
            </Button>
          </div>
        </div>
      </Modal>
    </>
  );
}
