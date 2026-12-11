import { useAnon } from "../lib/anon";
import { AnimatePresence, motion } from "motion/react";
import clsx from "clsx";
import { Archive, ArchiveRestore, FileText, Sparkles, Trash2 } from "lucide-react";
import { useMemo, useState } from "react";
import { api, errorText, type RecordT } from "../lib/api";
import { relDay, str, title } from "../lib/meta";
import { useRecords, useStore } from "../lib/store";
import { Button, Chip, Empty, Modal, PageHeader, Segmented } from "../components/ui";
import { Markdown } from "../components/Markdown";
import { tr, tx } from "../lib/i18n";

export function Reports({ initialId }: { initialId?: string }) {
  return (
    <div className="flex h-full flex-col">
      <PageHeader title={tr("Reports")} subtitle={tr("Analyses written by your agents or by you. Findings, hypotheses and recommendations stay separate.")} />
      <div className="min-h-0 flex-1 px-8 pb-6">
        <ReportList initialId={initialId} tall />
      </div>
    </div>
  );
}

type Box = "active" | "archive";

const isArchived = (r: RecordT) => str(r, "status") === "archived";

export function ReportList({ projectId, initialId, tall }: { projectId?: string; initialId?: string; tall?: boolean }) {
  const reports = useRecords("report");
  const projects = useRecords("project");
  const anon = useAnon();
  const patch = useStore((s) => s.patch);
  const reload = useStore((s) => s.reload);
  const toast = useStore((s) => s.toast);
  const names = useMemo(() => new Map(projects.map((p) => [p.id, title(p)])), [projects]);
  const all = useMemo(
    () =>
      reports
        .filter((r) => !projectId || r.project === projectId)
        .sort((a, b) => (str(b, "created") || "").localeCompare(str(a, "created") || "") || b.mtime - a.mtime),
    [reports, projectId],
  );
  const archivedCount = useMemo(() => all.filter(isArchived).length, [all]);
  // Open the archive straight away when the requested report lives there.
  const [box, setBox] = useState<Box>(() => (initialId && all.some((r) => r.id === initialId && isArchived(r)) ? "archive" : "active"));
  const list = useMemo(() => all.filter((r) => isArchived(r) === (box === "archive")), [all, box]);
  const [sel, setSel] = useState<string | undefined>(initialId);
  const [deleting, setDeleting] = useState<{ id: string; title: string } | null>(null);
  const current = list.find((r) => r.id === sel) ?? list[0];

  /** The report to show once `id` leaves the current list, so the reader stays in place. */
  const neighbour = (id: string) => {
    const i = list.findIndex((r) => r.id === id);
    return (list[i + 1] ?? list[i - 1])?.id;
  };

  const setArchived = async (r: RecordT, archived: boolean) => {
    const next = neighbour(r.id);
    const ok = await patch(r.id, { status: archived ? "archived" : null });
    if (!ok) return;
    setSel(next);
    toast(archived ? tr("Report archived") : tr("Report restored"), "ok");
  };

  const remove = async () => {
    if (!deleting) return;
    const next = neighbour(deleting.id);
    try {
      await api.remove(deleting.id);
      setSel(next);
      setDeleting(null);
      await reload();
      toast(tr("Report deleted — moved to Archive/Deleted"), "ok");
    } catch (e) {
      toast(errorText(e), "error");
    }
  };

  if (all.length === 0)
    return (
      <Empty icon={<Sparkles size={20} />} title={tr("No reports yet")}>
        {tr("Ask an agent connected through the Agents page to review a project — it saves its report here with create_report.")}
      </Empty>
    );

  return (
    <div className={clsx("grid grid-cols-[320px_minmax(0,1fr)] gap-5", tall ? "h-full" : "min-h-[520px]")}>
      <div className="flex min-h-0 flex-col rounded-2xl border border-line bg-surface">
        <div className="shrink-0 border-b border-line p-2">
          <Segmented<Box>
            full
            size="sm"
            value={box}
            onChange={(v) => {
              setBox(v);
              setSel(undefined);
            }}
            options={[
              { value: "active", label: tr("Reports · {n}", { n: all.length - archivedCount }), icon: <FileText size={13} /> },
              { value: "archive", label: tr("Archive · {n}", { n: archivedCount }), icon: <Archive size={13} /> },
            ]}
          />
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-2">
          {list.length === 0 && (
            <p className="px-3 py-6 text-center text-sm text-muted">
              {box === "archive" ? tr("The archive is empty. Archive a report to keep it out of the way without deleting it.") : tr("No active reports. Older ones are in the archive.")}
            </p>
          )}
          {list.map((r) => {
            const author = str(r, "author");
            const isAgent = author && !["owner", "me", "imported"].includes(author);
            return (
              <button
                key={r.id}
                data-rec={r.id}
                onClick={() => setSel(r.id)}
                className={clsx("relative flex w-full items-start gap-2.5 rounded-lg px-3 py-2.5 text-left", current?.id === r.id ? "bg-raised" : "hover:bg-hover", anon.cls(r.project))}
              >
                {isAgent ? <Sparkles size={15} className="mt-0.5 shrink-0 text-violet" /> : <FileText size={15} className="mt-0.5 shrink-0 text-faint" />}
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-sm font-medium">{title(r)}</span>
                  <span className="block truncate text-xs text-faint">
                    {[r.project ? names.get(r.project) : null, author || null, str(r, "created") ? relDay(str(r, "created")) : null].filter(Boolean).join(" · ")}
                  </span>
                </span>
              </button>
            );
          })}
        </div>
      </div>
      <div className="min-h-0 overflow-y-auto">
        <AnimatePresence mode="wait">
          {current && (
            <motion.article
              key={current.id}
              initial={{ opacity: 0, y: 8 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0 }}
              transition={{ duration: 0.2 }}
              className={clsx("rounded-2xl border border-line bg-surface p-7", anon.cls(current.project))}
            >
              {/* Actions sit on their own row, top left, so the title length never moves them. */}
              <div className="mb-4 flex items-center gap-2">
                {isArchived(current) ? (
                  <Button size="sm" icon={<ArchiveRestore size={14} />} onClick={() => setArchived(current, false)}>
                    {tr("Restore")}
                  </Button>
                ) : (
                  <Button size="sm" icon={<Archive size={14} />} onClick={() => setArchived(current, true)}>
                    {tr("Archive")}
                  </Button>
                )}
                <Button size="sm" variant="danger" icon={<Trash2 size={14} />} onClick={() => setDeleting({ id: current.id, title: title(current) })}>
                  {tr("Delete")}
                </Button>
                <span className="ml-auto min-w-0 truncate font-mono text-xs text-faint selectable">{current.path}</span>
              </div>
              <div className="mb-5 flex flex-wrap items-center gap-2">
                <h2 className="display mr-2 text-lg font-semibold">{title(current)}</h2>
                {str(current, "kind") && <Chip color="var(--violet)">{str(current, "kind")}</Chip>}
                {str(current, "author") && <Chip>{str(current, "author")}</Chip>}
                {isArchived(current) && <Chip>{tr("archived")}</Chip>}
              </div>
              <Markdown text={current.body} />
            </motion.article>
          )}
        </AnimatePresence>
      </div>
      <Modal open={!!deleting} onClose={() => setDeleting(null)} title={tr("Delete this report?")} width={420}>
        <p className="px-5 pt-2 text-sm text-muted">
          {tx("{title} moves to {folder}, so you can restore it from there.", { title: <span className="text-text">{deleting?.title}</span>, folder: <span className="font-mono text-text">Archive/Deleted/</span> })}
        </p>
        <div className="flex justify-end gap-2 p-5">
          <Button variant="ghost" onClick={() => setDeleting(null)}>
            {tr("Keep report")}
          </Button>
          <Button variant="danger" onClick={remove}>
            {tr("Delete report")}
          </Button>
        </div>
      </Modal>
    </div>
  );
}
