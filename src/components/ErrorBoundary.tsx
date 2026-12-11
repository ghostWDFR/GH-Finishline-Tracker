import { Component, type ErrorInfo, type ReactNode } from "react";
import { tr } from "../lib/i18n";

/**
 * Last line of defence: if rendering fails anywhere, show what happened and a way back instead
 * of an empty window. Workspace files are written before the UI updates, so nothing is lost.
 */
export class ErrorBoundary extends Component<{ children: ReactNode }, { error: Error | null }> {
  state = { error: null as Error | null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("UI crashed:", error, info.componentStack);
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    return (
      <div className="grid h-screen place-items-center bg-bg p-8 text-text">
        <div className="w-full max-w-lg rounded-2xl border border-line bg-surface p-7 shadow-[var(--shadow-pop)]">
          <h1 className="display text-lg font-semibold">{tr("The screen could not be drawn")}</h1>
          <p className="mt-2 text-sm text-muted">
            {tr("Something in the interface failed. Your workspace files are safe — changes are written to disk before the screen updates. Reload to continue.")}
          </p>
          <pre className="selectable mt-4 max-h-40 overflow-auto rounded-lg border border-line-soft bg-bg p-3 font-mono text-xs whitespace-pre-wrap text-muted">{error.message || String(error)}</pre>
          <div className="mt-5 flex justify-end gap-2">
            <button
              className="h-8.5 rounded-lg border border-line bg-surface px-3.5 text-sm font-medium hover:bg-hover"
              onClick={() => this.setState({ error: null })}
            >
              {tr("Try again")}
            </button>
            <button className="h-8.5 rounded-lg bg-accent px-3.5 text-sm font-medium text-accent-ink hover:brightness-110" onClick={() => window.location.reload()}>
              {tr("Reload the app")}
            </button>
          </div>
        </div>
      </div>
    );
  }
}
