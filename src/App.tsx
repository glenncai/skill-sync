import { FolderOpen, LoaderCircle, RefreshCw, Upload, X } from "lucide-react";
import { useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import AgentCommands from "@/components/AgentCommands";
import SkillRow from "@/components/SkillRow";
import {
  cloneRepository,
  gitPull,
  gitPush,
  resetAppConfiguration,
  setExistingRepository,
  setGitExecutable,
  setSkillLink,
  setCommandsLink,
} from "@/lib/tauri";
import type { CommandError, RepositoryLink, SkillTarget, UnifiedView } from "@/types";
import { useAppController } from "@/hooks/useAppController";
import type { Operation } from "@/hooks/useAppController";
import SkillDirectories from "@/components/SkillDirectories";
import UnifiedConfiguration from "@/components/UnifiedConfiguration";
import "./App.css";

const operationLabels: Record<Operation, string> = {
  setup: "Updating Skill Sync…",
  clone: "Cloning repository…",
  pull: "Pulling repository…",
  push: "Pushing existing commits…",
  link: "Updating Skill Sync…",
  targets: "Updating Skill Sync…",
  refresh: "Refreshing Skill Sync…",
  sync: "Synchronizing configuration…",
  import: "Importing configuration…",
  project: "Updating project binding…",
};

function Brand() {
  return (
    <div className="brand">
      <img alt="" src="/skill-sync-icon.png" />
      <b>Skill Sync</b>
    </div>
  );
}

function needsUnifiedCleanup(view: UnifiedView | undefined): view is UnifiedView {
  return (
    !!view && (view.managedCount > 0 || view.globalAgents.length > 0 || view.projects.length > 0)
  );
}

export default function App() {
  const { snapshot, error, operation, busy, verified, refresh, run, choose, cancel } =
    useAppController();
  const [remote, setRemote] = useState("");
  const [destination, setDestination] = useState("");
  const blocked = busy || !verified;
  const chooseGit = () =>
    choose("Choose the Git executable", false, (path) =>
      run("setup", () => setGitExecutable(path)),
    );

  if (!snapshot) {
    if (!error && operation !== "setup") {
      return (
        <main className="loading">
          {operation ? (
            <OperationStatus operation={operation} cancel={cancel} />
          ) : (
            <p className="loading-message" role="status">
              <LoaderCircle className="spin" /> Loading Skill Sync…
            </p>
          )}
        </main>
      );
    }
    return (
      <main className="startup-error">
        <div>
          <Brand />
          <h1>Skill Sync could not start.</h1>
          <p>
            Reset clears this app&apos;s saved repository, Git executable, and directory settings.
          </p>
          {error && <ErrorNotice error={error} />}
          {operation && <OperationStatus operation={operation} cancel={cancel} />}
          <div className="actions plain-actions">
            <button disabled={busy} onClick={() => void refresh()}>
              <RefreshCw size={15} /> Retry
            </button>
            <button
              className="primary"
              disabled={busy}
              onClick={() => void run("setup", resetAppConfiguration)}
            >
              Reset local settings
            </button>
          </div>
        </div>
      </main>
    );
  }

  const commandsPanel = snapshot.commandGroups
    .filter(
      ({ link, error: commandError }) =>
        snapshot.repository !== null ||
        link.kind === "linked" ||
        link.kind === "broken" ||
        commandError !== null,
    )
    .map((commands) => (
      <AgentCommands
        key={commands.agent}
        commands={commands}
        busy={blocked}
        repositoryAvailable={snapshot.repository !== null}
        onChange={(enabled) => void run("link", () => setCommandsLink(commands.agent, enabled))}
      />
    ));

  const cleanupPanel = snapshot.orphanLinks.length > 0 && (
    <OrphanLinks
      links={snapshot.orphanLinks}
      targets={snapshot.targets}
      busy={blocked}
      onRemove={(link) => void run("link", () => setSkillLink(link.name, link.target, false))}
    />
  );

  if (!snapshot.repository) {
    return (
      <Setup
        git={snapshot.git.executable !== null}
        busy={blocked}
        error={error}
        remote={remote}
        destination={destination}
        setRemote={setRemote}
        setDestination={setDestination}
        chooseGit={chooseGit}
        chooseExisting={() =>
          choose("Choose a Git repository", true, (path) =>
            run("setup", () => setExistingRepository(path)),
          )
        }
        chooseDestination={() => choose("Choose an empty clone destination", true, setDestination)}
        clone={() =>
          void run("clone", (onProgress) => cloneRepository(remote.trim(), destination, onProgress))
        }
        cancel={cancel}
        commandsPanel={commandsPanel}
        cleanupPanel={
          <>
            {cleanupPanel}
            {needsUnifiedCleanup(snapshot.unified) && (
              <UnifiedConfiguration
                view={snapshot.unified}
                busy={blocked}
                repositoryAvailable={false}
                run={run}
                choose={choose}
              />
            )}
          </>
        }
        refresh={() => void refresh()}
        refreshBusy={busy}
        operation={operation}
      />
    );
  }

  const repo = snapshot.repository;
  const pullBlocked = blocked || repo.dirty || repo.branch === null;
  const pushBlocked = blocked || repo.branch === null || repo.pushDestinations.length === 0;
  return (
    <main className="app">
      <header>
        <Brand />
        <button aria-label="Refresh Skill Sync" disabled={busy} onClick={() => void refresh()}>
          <RefreshCw size={15} /> Refresh
        </button>
      </header>
      {error && <ErrorNotice error={error} />}
      {operation && <OperationStatus operation={operation} cancel={cancel} />}
      <section className="card">
        <div className="repo">
          <div>
            <small>REPOSITORY</small>
            <h1>{repo.remoteDisplay}</h1>
            <code>{repo.path}</code>
          </div>
          <button
            disabled={blocked}
            onClick={() =>
              void choose("Choose a Git repository", true, (path) =>
                run("setup", () => setExistingRepository(path)),
              )
            }
          >
            <FolderOpen size={15} /> Change
          </button>
        </div>
        <div className="actions">
          <span>{repo.dirty ? `${repo.changedFileCount} local changes` : "Clean"}</span>
          <span>{repo.branch ?? "Detached HEAD"}</span>
          {repo.ahead !== null && <span>{repo.ahead} ahead</span>}
          {repo.behind !== null && <span>{repo.behind} behind</span>}
          <i />
          <button disabled={pullBlocked} onClick={() => void run("pull", gitPull)}>
            {operation === "pull" ? (
              <LoaderCircle className="spin" size={15} />
            ) : (
              <RefreshCw size={15} />
            )}{" "}
            Pull
          </button>
          <button
            className="primary"
            disabled={pushBlocked}
            title={
              repo.pushDestinations.length
                ? `Push to ${repo.pushDestinations.join(", ")}`
                : undefined
            }
            onClick={() =>
              void run("push", (onProgress) => gitPush(repo.pushDestinations, onProgress))
            }
          >
            {operation === "push" ? (
              <LoaderCircle className="spin" size={15} />
            ) : (
              <Upload size={15} />
            )}{" "}
            Push commits
          </button>
        </div>
        {repo.branch === null ? (
          <small className="hint">Check out a branch with Git before pulling or pushing.</small>
        ) : (
          <>
            {repo.dirty && (
              <small className="hint">Commit or discard local changes before pulling.</small>
            )}
            <PushDestinationHint
              destinationUrls={repo.pushDestinations}
              repositoryUrl={repo.remoteDisplay}
            />
          </>
        )}
      </section>
      {snapshot.unified && (
        <UnifiedConfiguration view={snapshot.unified} busy={blocked} run={run} choose={choose} />
      )}
      <SkillDirectories
        snapshot={snapshot}
        busy={blocked}
        choose={choose}
        chooseGit={chooseGit}
        run={run}
      />
      {cleanupPanel}
      <section className="card">
        <div className="section-title">
          <div>
            <b>Skills</b>
            <small>Manage links in your skill directories.</small>
          </div>
          <small>{snapshot.skills.length} skills</small>
        </div>
        {snapshot.skills.length === 0 ? (
          <p className="empty">
            No skills found. Add folders with <code>SKILL.md</code> under <code>skills/</code>.
          </p>
        ) : (
          <div
            className="grid"
            style={{ "--target-count": snapshot.targets.length } as CSSProperties}
          >
            <div className="head">
              <span>Name</span>
              {snapshot.targets.map((target) => (
                <span key={target.id} title={target.root}>
                  {target.label}
                </span>
              ))}
            </div>
            {snapshot.skills.map((skill) => (
              <SkillRow
                key={skill.name}
                skill={skill}
                targets={snapshot.targets}
                busy={blocked}
                onChange={(target, enabled) =>
                  void run("link", () => setSkillLink(skill.name, target, enabled))
                }
              />
            ))}
          </div>
        )}
      </section>
      {commandsPanel}
    </main>
  );
}

function PushDestinationHint({
  destinationUrls,
  repositoryUrl,
}: Readonly<{ destinationUrls: string[]; repositoryUrl: string }>) {
  if (destinationUrls.length === 0)
    return <small className="hint">No push destination is available for this checkout.</small>;
  if (destinationUrls.length === 1 && destinationUrls[0] === repositoryUrl) return null;
  return (
    <div className="hint">
      <span>Push to</span>
      <ul className="push-destinations">
        {[...new Set(destinationUrls)].map((destination) => (
          <li key={destination}>
            <code>{destination}</code>
          </li>
        ))}
      </ul>
    </div>
  );
}

function OperationStatus({
  operation,
  cancel,
}: Readonly<{ operation: Operation; cancel: (() => void) | undefined }>) {
  return (
    <div className="operation" role="status">
      <LoaderCircle className="spin" size={16} />
      <span>{operationLabels[operation]}</span>
      {cancel && (
        <button onClick={cancel}>
          <X size={15} /> Cancel
        </button>
      )}
    </div>
  );
}

function OrphanLinks({
  links,
  targets,
  busy,
  onRemove,
}: Readonly<{
  links: RepositoryLink[];
  targets: SkillTarget[];
  busy: boolean;
  onRemove: (link: RepositoryLink) => void;
}>) {
  return (
    <section className="card orphan-links">
      <div className="section-title">
        <div>
          <b>Links requiring cleanup</b>
          <small>
            The repository or source skill is unavailable or requires cleanup. Remove only the
            listed Skill Sync link.
          </small>
        </div>
        <small>{links.length} links</small>
      </div>
      {links.map((link) => (
        <div className="orphan-row" key={`${link.target}:${link.destination}`}>
          <div>
            <b>
              {link.name} ·{" "}
              {targets.find((target) => target.id === link.target)?.label ?? link.target}
            </b>
            <code>{link.destination}</code>
          </div>
          <button disabled={busy} onClick={() => onRemove(link)}>
            Remove link
          </button>
        </div>
      ))}
    </section>
  );
}

function Setup(
  props: Readonly<{
    commandsPanel: ReactNode;
    cleanupPanel: ReactNode;
    refresh: () => void;
    refreshBusy: boolean;
    operation: Operation | null;
    git: boolean;
    busy: boolean;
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
  const enabled =
    props.git && Boolean(props.remote.trim()) && Boolean(props.destination.trim()) && !props.busy;
  return (
    <main className="setup">
      <div>
        <header className="setup-header">
          <Brand />
          <button disabled={props.refreshBusy} onClick={props.refresh}>
            <RefreshCw size={15} /> Refresh
          </button>
        </header>
        <div className="setup-intro">
          <h1>Connect your Git repository.</h1>
          <p>Share instructions, skills, and commands.</p>
        </div>
        {props.error && <ErrorNotice error={props.error} />}
        {props.operation && <OperationStatus operation={props.operation} cancel={props.cancel} />}
        {props.git ? (
          <details className="card setup-git">
            <summary>System Git is available</summary>
            <p className="hint">Choose another Git installation if needed.</p>
            <button disabled={props.busy} onClick={() => void props.chooseGit()}>
              <FolderOpen size={15} /> Change Git executable
            </button>
          </details>
        ) : (
          <section className="card">
            <b>System Git is required</b>
            <p className="hint">
              Install Git or choose the executable already installed on this computer.
            </p>
            <button disabled={props.busy} onClick={() => void props.chooseGit()}>
              <FolderOpen size={15} /> Choose Git executable
            </button>
          </section>
        )}
        {props.cleanupPanel}
        <button
          className="wide"
          disabled={!props.git || props.busy}
          onClick={() => void props.chooseExisting()}
        >
          <FolderOpen size={15} /> Use existing repository
        </button>
        <form
          className="card form"
          onSubmit={(event) => {
            event.preventDefault();
            if (enabled) props.clone();
          }}
        >
          <b>Clone a repository</b>
          <div className="form-field">
            <label htmlFor="repository-url">Repository URL</label>
            <input
              id="repository-url"
              aria-describedby="repository-url-hint"
              disabled={!props.git || props.busy}
              onChange={(event) => props.setRemote(event.currentTarget.value)}
              placeholder="https://git.example.com/team/agent-library.git"
              value={props.remote}
            />
            <small className="hint" id="repository-url-hint">
              GitHub, GitLab, and self-hosted Git servers.
            </small>
          </div>
          <div className="form-field">
            <label htmlFor="clone-destination">Empty local folder</label>
            <div className="directory-picker">
              <input
                id="clone-destination"
                disabled={!props.git || props.busy}
                onChange={(event) => props.setDestination(event.currentTarget.value)}
                value={props.destination}
              />
              <button
                type="button"
                disabled={!props.git || props.busy}
                onClick={() => void props.chooseDestination()}
              >
                <FolderOpen size={15} /> Choose
              </button>
            </div>
          </div>
          <button className="primary" type="submit" disabled={!enabled}>
            Clone repository
          </button>
        </form>
        {props.commandsPanel}
      </div>
    </main>
  );
}

function ErrorNotice({ error }: Readonly<{ error: CommandError }>) {
  return (
    <div className="error" role="alert">
      <b>{error.message}</b>
      {error.detail && <small>{error.detail}</small>}
    </div>
  );
}
