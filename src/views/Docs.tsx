import { anonCls, useAnon } from "../lib/anon";
import { AnimatePresence, motion } from "motion/react";
import clsx from "clsx";
import { BookOpen, ExternalLink, FileText, FolderGit2, Plus, Search } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { api, errorText, type RecordT } from "../lib/api";
import { normRepo, projectRepos, relDay, repoLabel, title } from "../lib/meta";
import { useRecords, useStore } from "../lib/store";
import { Markdown } from "../components/Markdown";
import { Button, Empty, IconButton, Label, Modal, PageHeader, Select, Spinner } from "../components/ui";
import { BodyEditor } from "./Projects";
import { tr } from "../lib/i18n";

type Sel = { kind: "ws"; id: string } | { kind: "repo"; repo: string; rel: string } | null;

export function Docs({ initialId }: { initialId?: string }) {
  return (
    <div className="flex h-full flex-col">
      <PageHeader title={tr("Documentation")} subtitle={tr("Workspace notes and docs, plus Markdown files in your linked repositories (read-only).")} />
      <div className="min-h-0 flex-1 px-8 pb-6">
        <DocList initialId={initialId} tall />
      </div>
    </div>
  );
}

export function DocList({ projectId, initialId, tall }: { projectId?: string; initialId?: string; tall?: boolean }) {
  const records = useRecords();
  const projects = useRecords("project");
  const anon = useAnon();
  const [project, setProject] = useState(projectId ?? "all");
  const [q, setQ] = useState("");
  const [sel, setSel] = useState<Sel>(initialId ? { kind: "ws", id: initialId } : null);
  const [repoDocs, setRepoDocs] = useState<Record<string, string[]>>({});
  const [creating, setCreating] = useState(false);

  const docs = useMemo(
    () =>
      records
        .filter((r) => ["doc", "note", "milestone"].includes(r.type))
        .filter((r) => project === "all" || r.project === project)
        .filter((r) => !q || title(r).toLowerCase().includes(q.toLowerCase()) || r.body.toLowerCase().includes(q.toLowerCase()))
        .sort((a, b) => b.mtime - a.mtime),
    [records, project, q],
  );

  const repos = useMemo(
    () => projects.filter((p) => project === "all" || p.id === project).flatMap((p) => projectRepos(p).map((r) => ({ p, r }))),
    [projects, project],
  );

  useEffect(() => {
    for (const { r } of repos) {
      if (repoDocs[r]) continue;
      api
        .repoDocs(r)
        .then((files) => setRepoDocs((x) => ({ ...x, [r]: files })))
        .catch(() => setRepoDocs((x) => ({ ...x, [r]: [] })));
    }
  }, [repos]); // eslint-disable-line

  return (
    <div className={clsx("grid grid-cols-[320px_minmax(0,1fr)] gap-5", tall ? "h-full" : "min-h-[560px]")}>
      <div className="flex min-h-0 flex-col rounded-2xl border border-line bg-surface">
        <div className="space-y-2 border-b border-line-soft p-3">
          <div className="relative">
            <Search size={14} className="absolute left-2.5 top-1/2 -translate-y-1/2 text-faint" />
            <input className="field !pl-8" placeholder={tr("Filter documents")} value={q} onChange={(e) => setQ(e.target.value)} />
          </div>
          <div className="flex gap-2">
            {!projectId && (
              <Select value={project} onChange={setProject} className="flex-1" options={[{ value: "all", label: tr("All projects") }, ...projects.map((p) => ({ value: p.id, label: anon.name(p) }))]} />
            )}
            <Button icon={<Plus size={14} />} onClick={() => setCreating(true)}>
              {tr("New")}
            </Button>
          </div>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto p-2">
          <div className="px-2 pb-1 pt-1 text-xs font-medium text-faint">{tr("Workspace")}</div>
          {docs.length === 0 && <p className="px-2 py-1 text-xs text-faint">{tr("No workspace docs yet.")}</p>}
          {docs.map((d) => (
            <button
              key={d.id}
              onClick={() => setSel({ kind: "ws", id: d.id })}
              className={clsx("flex w-full items-center gap-2 rounded-lg px-2 py-1.5 text-left text-sm", sel?.kind === "ws" && sel.id === d.id ? "bg-raised text-text" : "text-muted hover:bg-hover hover:text-text")}
            >
              <FileText size={14} className="shrink-0 text-faint" />
              <span className={clsx("flex-1 truncate", anon.cls(d.project))}>{title(d)}</span>
              <span className="text-2xs text-faint">{relDay(new Date(d.mtime).toISOString().slice(0, 10))}</span>
            </button>
          ))}
          {repos.map(({ p, r }) => (
            <div key={p.id + r} className={clsx("mt-3", anon.cls(p.id))}>
              <div className="flex items-center gap-1.5 px-2 pb-1 text-xs font-medium text-faint">
                <FolderGit2 size={12} /> {repoLabel(p, r)} <span className="font-normal">{tr("· read-only")}</span>
              </div>
              {!repoDocs[r] ? (
                <div className="px-2 py-1">
                  <Spinner size={12} />
                </div>
              ) : (
                repoDocs[r]
                  .filter((f) => !q || f.toLowerCase().includes(q.toLowerCase()))
                  .slice(0, 200)
                  .map((f) => (
                    <button
                      key={f}
                      onClick={() => setSel({ kind: "repo", repo: r, rel: f })}
                      className={clsx(
                        "flex w-full items-center gap-2 rounded-lg px-2 py-1 text-left text-[12.5px]",
                        sel?.kind === "repo" && sel.repo === r && sel.rel === f ? "bg-raised text-text" : "text-muted hover:bg-hover hover:text-text",
                      )}
                    >
                      <BookOpen size={13} className="shrink-0 text-faint" />
                      <span className="truncate font-mono text-[11.5px]">{f}</span>
                    </button>
                  ))
              )}
            </div>
          ))}
        </div>
      </div>
      <div className="min-h-0 overflow-y-auto">
        <AnimatePresence mode="wait">
          <motion.div
            className={anonCls(
              !!sel &&
                (sel.kind === "ws"
                  ? anon.hidden(records.find((r) => r.id === sel.id)?.project)
                  : repos.some(({ p, r }) => r === sel.repo && anon.hidden(p.id))),
            )}
            key={sel ? JSON.stringify(sel) : "none"} initial={{ opacity: 0, x: 8 }} animate={{ opacity: 1, x: 0 }} exit={{ opacity: 0 }} transition={{ duration: 0.18 }}>
            {!sel ? (
              <Empty icon={<BookOpen size={20} />} title={tr("Pick a document")}>
                {tr("Repository docs are shown read-only. Workspace docs can be edited here or in any text editor.")}
              </Empty>
            ) : sel.kind === "ws" ? (
              <WsDoc id={sel.id} records={records} />
            ) : (
              <RepoDoc repo={sel.repo} rel={sel.rel} />
            )}
          </motion.div>
        </AnimatePresence>
      </div>
      <NewDoc open={creating} onClose={() => setCreating(false)} project={project === "all" ? "" : project} onCreated={(id) => setSel({ kind: "ws", id })} />
    </div>
  );
}

function WsDoc({ id, records }: { id: string; records: RecordT[] }) {
  const d = records.find((r) => r.id === id);
  if (!d) return <Empty title={tr("Document not found")} />;
  return (
    <div>
      <div className="mb-3 flex items-baseline justify-between gap-4">
        <h2 className="display text-lg font-semibold">{title(d)}</h2>
        <span className="font-mono text-xs text-faint selectable">{d.path}</span>
      </div>
      <BodyEditor rec={d} />
    </div>
  );
}

function RepoDoc({ repo, rel }: { repo: string; rel: string }) {
  const [text, setText] = useState<string | null>(null);
  const [err, setErr] = useState("");
  const toast = useStore((s) => s.toast);
  const approved = useStore((s) => s.info?.settings.approved_repos ?? []);
  const shared = approved.some((a) => normRepo(a) === normRepo(repo));
  useEffect(() => {
    setText(null);
    setErr("");
    api.repoReadDoc(repo, rel).then(setText).catch((e) => setErr(errorText(e)));
  }, [repo, rel]);
  return (
    <div className="rounded-2xl border border-line bg-surface p-6">
      <div className="mb-4 flex items-center gap-3 border-b border-line-soft pb-3">
        <span className="min-w-0 flex-1 truncate font-mono text-xs text-muted selectable">{rel}</span>
        <span className={clsx("text-xs", shared ? "text-ok" : "text-faint")}>{shared ? tr("Agents can read this") : tr("Hidden from agents")}</span>
        <IconButton label={tr("Open in editor")} onClick={() => api.openInEditor(`${repo}/${rel}`).catch((e) => toast(errorText(e), "error"))}>
          <ExternalLink size={15} />
        </IconButton>
      </div>
      {err ? <p className="text-sm text-p1">{err}</p> : text == null ? <Spinner /> : rel.toLowerCase().endsWith(".txt") ? <pre className="whitespace-pre-wrap text-sm selectable">{text}</pre> : <Markdown text={text.replace(/^---[\s\S]*?\n---\n/, "")} />}
    </div>
  );
}

function NewDoc({ open, onClose, project, onCreated }: { open: boolean; onClose: () => void; project: string; onCreated: (id: string) => void }) {
  const projects = useRecords("project");
  const anon = useAnon();
  const createRecord = useStore((s) => s.createRecord);
  const [t, setT] = useState("");
  const [p, setP] = useState(project);
  useEffect(() => {
    if (open) {
      setT("");
      setP(project);
    }
  }, [open, project]);
  return (
    <Modal open={open} onClose={onClose} title={tr("New document")} width={460}>
      <form
        className="space-y-4 p-5"
        onSubmit={async (e) => {
          e.preventDefault();
          const r = await createRecord(p ? "doc" : "note", { title: t.trim(), project: p || null }, `# ${t.trim()}\n\n`);
          if (r) {
            onCreated(r.id);
            onClose();
          }
        }}
      >
        <div>
          <Label>{tr("Title")}</Label>
          <input autoFocus className="field" value={t} onChange={(e) => setT(e.target.value)} placeholder={tr("Document title")} />
        </div>
        <div>
          <Label hint={p ? tr("Saved in the project's Documentation folder") : tr("Saved in Notes/")}>{tr("Project")}</Label>
          <Select value={p} onChange={setP} options={[{ value: "", label: tr("No project (note)") }, ...projects.map((x) => ({ value: x.id, label: anon.name(x) }))]} />
        </div>
        <div className="flex justify-end gap-2">
          <Button type="button" variant="ghost" onClick={onClose}>
            {tr("Cancel")}
          </Button>
          <Button type="submit" variant="primary" disabled={!t.trim()}>
            {tr("Create document")}
          </Button>
        </div>
      </form>
    </Modal>
  );
}


