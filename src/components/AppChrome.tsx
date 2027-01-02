import { AlertCircle, CheckCircle2, LoaderCircle, RefreshCw, X } from "lucide-react";
import { useState } from "react";
import type { ReactNode } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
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

const PROJECT_REPOSITORY_URL = "https://github.com/glenncai/skill-sync";

export function AppHeader({ children }: Readonly<{ children?: ReactNode }>) {
  const [openingRepository, setOpeningRepository] = useState(false);
  const [repositoryError, setRepositoryError] = useState(false);

  async function openRepository() {
    setOpeningRepository(true);
    setRepositoryError(false);
    try {
      await openUrl(PROJECT_REPOSITORY_URL);
    } catch {
      setRepositoryError(true);
    } finally {
      setOpeningRepository(false);
    }
  }

  return (
    <header className="app-header">
      <div className="header-inner">
        <div className="brand">
          <img alt="" src="/skill-sync-icon.svg" />
          <b>Skill Sync</b>
        </div>
        <div className="header-actions">
          {children}
          <div className="github-action">
            <button
              type="button"
              className="quiet github-button"
              aria-label="Open Skill Sync on GitHub"
              title="Open Skill Sync on GitHub"
              aria-busy={openingRepository}
              disabled={openingRepository}
              onClick={() => void openRepository()}
            >
              <img src="/github-mark.svg" alt="" width={20} height={20} />
            </button>
            {repositoryError && (
              <div className="github-error" role="alert">
                <span>Could not open GitHub. Try again.</span>
                <button
                  type="button"
                  className="quiet"
                  aria-label="Dismiss GitHub error"
                  onClick={() => setRepositoryError(false)}
                >
                  <X size={16} aria-hidden="true" />
                </button>
              </div>
            )}
          </div>
        </div>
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
