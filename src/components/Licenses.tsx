import clsx from "clsx";
import { ExternalLink, Search } from "lucide-react";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useMemo, useState } from "react";
import appLicense from "../../LICENSE?raw";
import { Modal, Spinner } from "./ui";
import { tr } from "../lib/i18n";

/** One third-party component, as written by `Scripts/licenses.mjs`. */
interface Component {
  kind: string;
  name: string;
  version: string;
  license: string;
  url: string;
  authors: string[];
  /** Numbers of the license texts in `texts`. */
  texts: number[];
}
interface ThirdParty {
  packages: Component[];
  texts: string[];
}

const APP = "GH Finishline Tracker";

/**
 * The license of the program and the licenses of everything it includes. The third-party list
 * is large, so it is loaded only when the window is opened.
 */
export function Licenses({ open, onClose, version }: { open: boolean; onClose: () => void; version?: string }) {
  const [data, setData] = useState<ThirdParty | null>(null);
  const [query, setQuery] = useState("");
  /** Position in `data.packages`; `null` shows the license of the program itself. */
  const [selected, setSelected] = useState<number | null>(null);

  useEffect(() => {
    if (!open || data) return;
    import("../generated/third-party-licenses.json").then((m) => setData(m.default as ThirdParty)).catch(() => setData({ packages: [], texts: [] }));
  }, [open, data]);

  const shown = useMemo(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return (data?.packages ?? [])
      .map((p, i) => ({ p, i }))
      .filter(({ p }) => words.every((w) => p.name.toLowerCase().includes(w) || p.license.toLowerCase().includes(w)));
  }, [data, query]);

  const item = selected === null ? null : data?.packages[selected];
  const text = item
    ? item.texts.length
      ? item.texts.map((n) => data!.texts[n]).join("\n\n────────────────────────────────────────\n\n")
      : tr("This component does not include a license file. It is licensed under: {license}.", { license: item.license })
    : appLicense;

  return (
    <Modal open={open} onClose={onClose} title={tr("Licenses")} width={920}>
      <div className="flex h-[66vh] min-h-[420px] gap-3 p-5 pt-3">
        <div className="flex w-[300px] shrink-0 flex-col gap-2">
          <div className="relative">
            <Search size={14} className="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-faint" />
            <input className="field !pl-8 !text-sm" placeholder={tr("Find a component or a license")} value={query} onChange={(e) => setQuery(e.target.value)} />
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto rounded-lg border border-line bg-bg p-1">
            <Row active={selected === null} title={APP} note={tr("This program")} onClick={() => setSelected(null)} />
            <p className="px-2.5 pb-1 pt-3 text-2xs font-medium text-faint">
              {data ? shown.length === data.packages.length ? tr("Included components: {n}", { n: shown.length }) : tr("Included components: {n} of {total}", { n: shown.length, total: data.packages.length }) : tr("Included components")}
            </p>
            {!data && (
              <div className="grid place-items-center py-6">
                <Spinner />
              </div>
            )}
            {shown.map(({ p, i }) => (
              <Row key={i} active={selected === i} title={p.name} version={p.version} note={p.license} onClick={() => setSelected(i)} />
            ))}
            {data && shown.length === 0 && <p className="px-2.5 py-2 text-xs text-faint">{tr("Nothing matches. Clear the search to see every component.")}</p>}
          </div>
        </div>
        <div className="flex min-w-0 flex-1 flex-col rounded-lg border border-line bg-bg">
          <div className="flex items-center gap-3 border-b border-line-soft px-4 py-2.5">
            <div className="min-w-0 flex-1">
              <p className="truncate text-sm font-medium text-text">
                {item ? item.name : APP} <span className="tabular font-normal text-faint">{item ? item.version : version}</span>
              </p>
              <p className="truncate text-xs text-muted">
                {item ? `${item.kind} · ${item.license}${item.authors.length ? ` · ${item.authors.join(", ")}` : ""}` : tr("Source-available license")}
              </p>
            </div>
            {item && (
              <button className="flex shrink-0 items-center gap-1.5 text-xs text-accent hover:underline" data-tip={item.url} onClick={() => openUrl(item.url).catch(() => undefined)}>
                <ExternalLink size={13} />{" "}{tr("Source")}
              </button>
            )}
          </div>
          {/* The key puts the scroll position back to the top for every component. */}
          <pre key={selected ?? "app"} className="selectable min-h-0 flex-1 overflow-y-auto whitespace-pre-wrap break-words px-4 py-3 font-mono text-xs leading-relaxed text-muted">
            {text}
          </pre>
        </div>
      </div>
    </Modal>
  );
}

function Row({ active, title, version, note, onClick }: { active: boolean; title: string; version?: string; note: string; onClick: () => void }) {
  return (
    <button onClick={onClick} className={clsx("block w-full rounded-md px-2.5 py-1.5 text-left transition-colors", active ? "bg-raised" : "hover:bg-hover/60")}>
      <span className={clsx("block truncate text-sm", active ? "text-text" : "text-muted")}>
        {title} {version && <span className="tabular text-xs text-faint">{version}</span>}
      </span>
      <span className="block truncate text-2xs text-faint">{note}</span>
    </button>
  );
}
