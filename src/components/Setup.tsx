import {
  ArrowLeft,
  ArrowRight,
  BookOpen,
  CheckCircle2,
  FolderOpen,
  GitBranch,
  Settings,
} from "lucide-react";
import { useRef, useState } from "react";
import type { ReactNode } from "react";
import { AppHeader, RefreshButton, StatusDock } from "@/components/AppChrome";
import type { Operation } from "@/hooks/useAppController";
import type { AppSnapshot, CommandError } from "@/types";

type SetupPage = "welcome" | "clone" | "guide" | "settings";

export default function Setup(
  props: Readonly<{
    commandsPanel: ReactNode;
    cleanupPanel: ReactNode;
    refresh: () => void;
    operation: Operation | null;
    completed: Operation | null;
    git: AppSnapshot["git"];
    busy: boolean;
    verified: boolean;
    error: CommandError | null;
    remote: string;
    destination: string;
    setRemote: (value: string) => void;
    setDestination: (value: string) => void;
    chooseGit: () => Promise<void>;
    chooseExisting: () => Promise<void>;
    chooseDestination: () => Promise<void>;
    clone: () => void;
    cancel: (() => void) | undefined;
  }>,
) {
  const [page, setPage] = useState<SetupPage>("welcome");
  const scroll = useRef<HTMLDivElement>(null);
  const gitAvailable = props.git.executable !== null;
  const blocked = props.busy || !props.verified;
  const fieldsLocked = !gitAvailable || props.operation === "clone" || props.operation === "setup";
  const enabled =
    gitAvailable && Boolean(props.remote.trim()) && Boolean(props.destination.trim()) && !blocked;

  const navigate = (next: SetupPage) => {
    setPage(next);
    if (scroll.current) scroll.current.scrollTop = 0;
  };

  return (
    <main className="app-shell">
      <AppHeader>
        <RefreshButton
          refresh={props.refresh}
          busy={props.busy}
          refreshing={props.operation === "refresh"}
        />
        <button
          className="quiet"
          aria-label="Git settings"
          disabled={props.operation === "clone"}
          onClick={() => navigate("settings")}
        >
          <Settings size={16} /> Settings
        </button>
      </AppHeader>
      <div className="app-scroll" ref={scroll}>
        <div className="setup">
          {page !== "welcome" && (
            <button
              className="back-button quiet"
              disabled={props.operation === "clone"}
              onClick={() => navigate("welcome")}
            >
              <ArrowLeft size={16} /> Back to setup
            </button>
          )}
          {page === "welcome" && (
            <>
              <div className="setup-intro">
                <h1>Welcome to Skill Sync</h1>
                <p>
                  Manage instructions, skills, and commands for your AI coding agents in one Git
                  library.
                </p>
              </div>
              <section className="setup-options" aria-label="Connect your library">
                <h2>Connect your library</h2>
                {!gitAvailable && (
                  <div className="notice warning">
                    <b>Git is required</b>
                    <p>
                      Install Git, then refresh. If Git is already installed, select its executable.
                    </p>
                    <button disabled={blocked} onClick={() => void props.chooseGit()}>
                      <FolderOpen size={16} /> Choose Git executable
                    </button>
                  </div>
                )}
                <button
                  className="setup-choice"
                  aria-label="Clone a repository"
                  disabled={!gitAvailable || blocked}
                  onClick={() => navigate("clone")}
                >
                  <span className="choice-icon">
                    <GitBranch size={22} />
                  </span>
                  <span className="choice-copy">
                    <b>Clone a repository</b>
                    <small>
                      Connect a remote library from GitHub, GitLab, or your own Git server.
                    </small>
                  </span>
                  <ArrowRight className="choice-arrow" size={19} />
                </button>
                <button
                  className="setup-choice"
                  aria-label="Use existing repository"
                  disabled={!gitAvailable || blocked}
                  onClick={() => void props.chooseExisting()}
                >
                  <span className="choice-icon">
                    <FolderOpen size={22} />
                  </span>
                  <span className="choice-copy">
                    <b>Use existing repository</b>
                    <small>Open a Git library already on this computer.</small>
                  </span>
                  <ArrowRight className="choice-arrow" size={19} />
                </button>
                <button
                  className="setup-choice setup-guide-choice"
                  onClick={() => navigate("guide")}
                >
                  <span className="choice-icon">
                    <BookOpen size={22} />
                  </span>
                  <span className="choice-copy">
                    <b>I don&apos;t have a repository yet</b>
                    <small>Set up your own agent configuration library.</small>
                  </span>
                  <ArrowRight className="choice-arrow" size={19} />
                </button>
              </section>
            </>
          )}
          {page === "clone" && (
            <>
              <div className="setup-intro">
                <h1>Clone a repository</h1>
                <p>
                  Enter the Git URL of your agent configuration library and choose where to store
                  it.
                </p>
              </div>
              <form
                className="card form"
                onSubmit={(event) => {
                  event.preventDefault();
                  if (enabled) props.clone();
                }}
              >
                <div className="form-field">
                  <label htmlFor="repository-url">Repository URL</label>
                  <input
                    id="repository-url"
                    aria-describedby="repository-url-hint"
                    disabled={fieldsLocked}
                    onChange={(event) => props.setRemote(event.currentTarget.value)}
                    placeholder="https://github.com/your-name/agent-library.git"
                    value={props.remote}
                    spellCheck={false}
                  />
                  <small className="hint" id="repository-url-hint">
                    Use an HTTPS or SSH Git URL. Configure authentication with system Git first.
                  </small>
                </div>
                <div className="form-field">
                  <label htmlFor="clone-destination">Empty local folder</label>
                  <div className="directory-picker">
                    <input
                      id="clone-destination"
                      disabled={fieldsLocked}
                      onChange={(event) => props.setDestination(event.currentTarget.value)}
                      value={props.destination}
                      placeholder="Choose an empty folder"
                      spellCheck={false}
                    />
                    <button
                      type="button"
                      disabled={!gitAvailable || blocked}
                      onClick={() => void props.chooseDestination()}
                    >
                      <FolderOpen size={16} /> Choose
                    </button>
                  </div>
                  <small className="hint">
                    The library is cloned here. This is separate from your agents&apos;
                    configuration directories.
                  </small>
                </div>
                <button className="primary form-submit" type="submit" disabled={!enabled}>
                  Clone repository <ArrowRight size={16} />
                </button>
              </form>
            </>
          )}
          {page === "guide" && (
            <>
              <div className="setup-intro">
                <h1>Create your own library</h1>
                <p>Skill Sync deploys your configuration from a Git repository that you control.</p>
              </div>
              <section className="card guide-steps" aria-label="Create a Git library">
                <ol>
                  <li>
                    <b>Create a Git repository</b>
                    <p>
                      Use GitHub, GitLab, a self-hosted Git server, or your existing team library.
                      Set up Git authentication first.
                    </p>
                  </li>
                  <li>
                    <b>Add at least one configuration resource</b>
                    <p>
                      For example, commit an <code>AGENTS.md</code> file at the root, or a skill
                      with a valid <code>SKILL.md</code>.
                    </p>
                    <pre>{`agent-library/
  AGENTS.md
  skills/
    review-pull-request/
      SKILL.md
  commands/
    shared/
      review-diff.md`}</pre>
                  </li>
                  <li>
                    <b>Connect the library and choose your agents</b>
                    <p>
                      Clone the repository here or open an existing checkout. Preview your changes
                      before applying them.
                    </p>
                  </li>
                </ol>
                <button
                  className="primary form-submit"
                  disabled={!gitAvailable || blocked}
                  onClick={() => navigate("clone")}
                >
                  Connect a repository <ArrowRight size={16} />
                </button>
              </section>
            </>
          )}
          {page === "settings" && (
            <>
              <div className="setup-intro">
                <h1>Git settings</h1>
                <p>Skill Sync uses the Git installation on this computer.</p>
              </div>
              <section className="card form">
                <div className="form-field">
                  <b>Git executable</b>
                  <code className="path-text">{props.git.executable ?? "Not found"}</code>
                  {props.git.version && <small>{props.git.version}</small>}
                </div>
                <button
                  className="form-submit"
                  disabled={blocked}
                  onClick={() => void props.chooseGit()}
                >
                  <FolderOpen size={16} />{" "}
                  {gitAvailable ? "Change Git executable" : "Choose Git executable"}
                </button>
              </section>
            </>
          )}
          <div className="git-indicator">
            {gitAvailable ? <CheckCircle2 size={16} /> : <GitBranch size={16} />}
            <span>{gitAvailable ? "Git detected" : "Git not found"}</span>
            {gitAvailable && props.git.version && <small>{props.git.version}</small>}
          </div>
          {props.cleanupPanel}
          {props.commandsPanel}
        </div>
      </div>
      <StatusDock
        operation={props.operation}
        completed={props.completed}
        error={props.error}
        verified={props.verified}
        cancel={props.cancel}
      />
    </main>
  );
}
