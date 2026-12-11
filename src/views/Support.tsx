import { openUrl } from "@tauri-apps/plugin-opener";
import { Bug, ExternalLink, GitBranch, Heart } from "lucide-react";
import type { ReactNode } from "react";
import { Button, PageHeader, Panel } from "../components/ui";
import { DONATE_URL, REPO_URL } from "../lib/links";
import { tr } from "../lib/i18n";

const open = (url: string) => openUrl(url).catch(() => undefined);
const bare = (url: string) => url.replace("https://", "");

/** Where the project lives and how to support it. Reached from the button above Settings. */
export function Support() {
  return (
    <div className="h-full overflow-y-auto">
      <PageHeader title={tr("Support the project")} subtitle={tr("GH Finishline Tracker is free. Here is where it lives and how you can help it grow.")} />
      <div className="grid max-w-[1100px] grid-cols-2 gap-5 px-8 pb-10 max-[1150px]:grid-cols-1">
        <Card
          icon={<Heart size={18} />}
          color="var(--p1)"
          title={tr("Donate on itch.io")}
          url={DONATE_URL}
          actions={
            <Button variant="primary" icon={<Heart size={14} />} onClick={() => open(DONATE_URL)}>
              {tr("Open the itch.io page")}
            </Button>
          }
        >
          <p>{tr("If the program helps you, you can support its development with a donation of any size on the project's itch.io page.")}</p>
          <p>{tr("A donation is a thank-you. It does not unlock anything: the program works the same with or without it.")}</p>
        </Card>
        <Card
          icon={<GitBranch size={18} />}
          color="var(--accent)"
          title={tr("Repository on GitHub")}
          url={REPO_URL}
          actions={
            <>
              <Button icon={<ExternalLink size={14} />} onClick={() => open(REPO_URL)}>
                {tr("Open the repository")}
              </Button>
              <Button icon={<Bug size={14} />} onClick={() => open(`${REPO_URL}/issues`)}>
                {tr("Report a problem")}
              </Button>
            </>
          }
        >
          <p>{tr("The repository holds the source code, new versions and the list of known problems. Report a bug or suggest a feature there.")}</p>
          <p>{tr("A star on GitHub costs nothing and helps other people find the project.")}</p>
        </Card>
      </div>
      <p className="px-8 pb-10 text-xs text-faint">{tr("Links open in your browser.")}</p>
    </div>
  );
}

function Card({ icon, color, title, url, actions, children }: { icon: ReactNode; color: string; title: string; url: string; actions: ReactNode; children: ReactNode }) {
  return (
    <Panel>
      <div className="flex h-full flex-col gap-4 p-5">
        <div className="flex items-center gap-3">
          <span className="grid size-9 shrink-0 place-items-center rounded-xl" style={{ color, background: `color-mix(in oklab, ${color} 14%, transparent)` }}>
            {icon}
          </span>
          <div className="min-w-0">
            <h2 className="text-sm font-semibold">{title}</h2>
            <p className="selectable truncate font-mono text-xs text-faint">{bare(url)}</p>
          </div>
        </div>
        <div className="flex-1 space-y-2 text-sm text-muted">{children}</div>
        <div className="flex flex-wrap gap-2">{actions}</div>
      </div>
    </Panel>
  );
}
