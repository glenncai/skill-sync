import { AlertCircle, CheckCircle2, LoaderCircle, RefreshCw, X } from "lucide-react";
import type { ReactNode } from "react";
import type { Operation } from "@/hooks/useAppController";
import type { CommandError } from "@/types";

const operationLabels: Record<Operation, string> = {
  setup: "Updating Skill Sync…",
  clone: "Cloning repository…",
  pull: "Pulling repository…",
  push: "Pushing existing commits…",
  link: "Updating directory links…",
  targets: "Updating skill directories…",
  refresh: "Refreshing Skill Sync…",
  "preview-sync": "Preparing sync preview…",
  "preview-import": "Preparing import preview…",
  sync: "Synchronizing configuration…",
  import: "Importing configuration…",
  project: "Updating project binding…",
};

const completeLabels: Record<Operation, string> = {
  setup: "Settings updated",
  clone: "Repository connected",
  pull: "Repository updated",
  push: "Commits pushed",
  link: "Directory links updated",
  targets: "Skill directories updated",
  refresh: "Up to date",
  "preview-sync": "Sync preview ready",
  "preview-import": "Import preview ready",
  sync: "Configuration synchronized",
  import: "Configuration imported",
  project: "Project bindings updated",
};

export function AppHeader({ children }: Readonly<{ children?: ReactNode }>) {
  return (
    <header className="app-header">
      <div className="header-inner">
        <div className="brand">
          <img alt="" src="/skill-sync-icon.png" />
          <b>Skill Sync</b>
        </div>
        <div className="header-actions">{children}</div>
      </div>
    </header>
  );
}

export function RefreshButton({
  refresh,
  busy,
  refreshing,
}: Readonly<{ refresh: () => void; busy: boolean; refreshing: boolean }>) {
  return (
    <button
      className="quiet"
      aria-label="Refresh Skill Sync"
      aria-busy={refreshing}
      disabled={busy}
      onClick={refresh}
    >
      <RefreshCw className={refreshing ? "spin" : undefined} size={16} />
      Refresh
    </button>
  );
}

export function StatusDock({
  operation,
  completed,
  error,
  verified,
  cancel,
}: Readonly<{
  operation: Operation | null;
  completed: Operation | null;
  error: CommandError | null;
  verified: boolean;
  cancel: (() => void) | undefined;
}>) {
  const readyLabel = completed ? completeLabels[completed] : "Ready";
  return (
    <footer className="status-dock" aria-label="Application status">
      <div className="status-inner">
        {error && (
          <div className="status-error" role="alert">
            <AlertCircle size={16} aria-hidden="true" />
            <b>{error.message}</b>
            {error.detail && (
              <details className="status-details" key={error.detail}>
                <summary>Details</summary>
                <div className="error-popover">
                  <span>{error.detail}</span>
                </div>
              </details>
            )}
          </div>
        )}
        {operation ? (
          <div className="operation" role="status">
            <LoaderCircle className="spin" size={16} aria-hidden="true" />
            <span>{operationLabels[operation]}</span>
            {cancel && (
              <button className="quiet" onClick={cancel}>
                <X size={15} /> Cancel
              </button>
            )}
          </div>
        ) : (
          !error && (
            <div className={verified ? "status-ready" : "status-checking"} role="status">
              {verified ? (
                <CheckCircle2 size={16} aria-hidden="true" />
              ) : (
                <LoaderCircle className="spin" size={16} aria-hidden="true" />
              )}
              <span>{verified ? readyLabel : "Checking state…"}</span>
            </div>
          )
        )}
      </div>
    </footer>
  );
}
