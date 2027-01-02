import {
  FolderOpen,
  LoaderCircle,
  RefreshCw,
  Upload,
  SlidersHorizontal,
  Library,
  Settings,
  GitBranch,
} from "lucide-react";
import { useRef, useState } from "react";
import type { CSSProperties } from "react";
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
import type { AppSnapshot, RepositoryLink, SkillTarget, UnifiedView } from "@/types";
import { useAppController } from "@/hooks/useAppController";
import { AppHeader, RefreshButton, StatusDock } from "@/components/AppChrome";
import Setup from "@/components/Setup";
import SkillDirectories from "@/components/SkillDirectories";
import UnifiedConfiguration from "@/components/UnifiedConfiguration";
import "./App.css";

type WorkspacePage = "sync" | "library" | "settings";

function needsUnifiedCleanup(view: UnifiedView | undefined): view is UnifiedView {
  return (
    !!view && (view.managedCount > 0 || view.globalAgents.length > 0 || view.projects.length > 0)
  );
}

export default function App() {
  const { snapshot, error, operation, completed, busy, verified, refresh, run, choose, cancel } =
    useAppController();
  const [remote, setRemote] = useState("");
  const [destination, setDestination] = useState("");
  const [view, setView] = useState<WorkspacePage>("sync");
  const scroll = useRef<HTMLDivElement>(null);
  const blocked = busy || !verified;
  const chooseGit = () =>
    choose("Choose the Git executable", false, (path) =>
      run("setup", () => setGitExecutable(path)),
    );

  const status = (
    <StatusDock
      operation={operation}
      completed={completed}
      error={error}
      verified={verified}
      cancel={cancel}
    />
  );
  if (!snapshot) {
    return (
      <main className="app-shell">
        <AppHeader />
        <div className="app-scroll">
          <div className="setup startup">
            {!error && operation !== "setup" ? (
              <div className="loading-message">
                <LoaderCircle className="spin" size={20} /> Loading Skill Sync…
              </div>
            ) : (
              <>
                <h1>Skill Sync could not start.</h1>
                <p>
                  Reset clears this app&apos;s saved repository, Git executable, and directory
                  settings.
                </p>
                <div className="actions">
                  <button disabled={busy} onClick={() => void refresh()}>
                    <RefreshCw size={16} /> Retry
                  </button>
                  <button
                    className="primary"
                    disabled={busy}
                    onClick={() => void run("setup", resetAppConfiguration)}
                  >
                    Reset local settings
                  </button>
                </div>
              </>
            )}
          </div>
        </div>
        {status}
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
        git={snapshot.git}
        busy={busy}
        verified={verified}
        completed={completed}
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
        operation={operation}
      />
    );
  }

  const repo = snapshot.repository;
  const activePage = view === "sync" && !snapshot.unified ? "library" : view;
  const navigate = (page: WorkspacePage) => {
    setView(page);
    if (scroll.current) scroll.current.scrollTop = 0;
  };
  return (
    <main className="app-shell">
      <AppHeader>
        <RefreshButton
          refresh={() => void refresh()}
          busy={busy}
          refreshing={operation === "refresh"}
        />
      </AppHeader>
      <div className="app-scroll" ref={scroll}>
        <div className="workspace">
          <RepositoryPanel
            repo={repo}
            blocked={blocked}
            operation={operation}
            run={run}
            choose={choose}
          />
          {cleanupPanel}
          <nav className="workspace-nav" aria-label="Workspace">
            {snapshot.unified && (
              <button
                aria-current={activePage === "sync" ? "page" : undefined}
                onClick={() => navigate("sync")}
              >
                <SlidersHorizontal size={17} /> Agent configuration
              </button>
            )}
            <button
              aria-current={activePage === "library" ? "page" : undefined}
              onClick={() => navigate("library")}
            >
              <Library size={17} /> Skills &amp; commands
            </button>
            <button
              aria-current={activePage === "settings" ? "page" : undefined}
              onClick={() => navigate("settings")}
            >
              <Settings size={17} /> Settings
            </button>
          </nav>
          {snapshot.unified && (
            <div className="workspace-panel" hidden={activePage !== "sync"}>
              <UnifiedConfiguration
                key={repo.path}
                view={snapshot.unified}
                busy={blocked}
                run={run}
                choose={choose}
              />
            </div>
          )}
          <div className="workspace-panel" hidden={activePage !== "settings"}>
            <SkillDirectories
              snapshot={snapshot}
              busy={blocked}
              choose={choose}
              chooseGit={chooseGit}
              run={run}
            />
          </div>
          <div className="workspace-panel" hidden={activePage !== "library"}>
            <SkillLibrary key={repo.path} snapshot={snapshot} blocked={blocked} run={run} />
            {commandsPanel}
          </div>
        </div>
      </div>
      {status}
    </main>
  );
}

function RepositoryPanel({
  repo,
  blocked,
  operation,
  run,
  choose,
}: Readonly<{
  repo: NonNullable<AppSnapshot["repository"]>;
  blocked: boolean;
  operation: ReturnType<typeof useAppController>["operation"];
  run: ReturnType<typeof useAppController>["run"];
  choose: ReturnType<typeof useAppController>["choose"];
}>) {
  const pullBlocked = blocked || repo.dirty || repo.branch === null;
  const pushBlocked = blocked || repo.branch === null || repo.pushDestinations.length === 0;
  return (
    <section className="card repository-card" aria-label="Repository">
      <div className="repo">
        <div>
          <small className="repo-label">Repository</small>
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
      <div className="actions repo-actions">
        <span className={`status-pill ${repo.dirty ? "warning" : "positive"}`}>
          {repo.dirty ? `${repo.changedFileCount} local changes` : "Clean"}
        </span>
        <span className="status-pill">
          <GitBranch size={14} />
          {repo.branch ?? "Detached HEAD"}
        </span>
        {repo.ahead !== null && <span>{repo.ahead} ahead</span>}
        {repo.behind !== null && <span>{repo.behind} behind</span>}
        <span className="action-spacer" />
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
            repo.pushDestinations.length ? `Push to ${repo.pushDestinations.join(", ")}` : undefined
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
  );
}

function SkillLibrary({
  snapshot,
  blocked,
  run,
}: Readonly<{
  snapshot: AppSnapshot;
  blocked: boolean;
  run: ReturnType<typeof useAppController>["run"];
}>) {
  const [search, setSearch] = useState("");
  const filteredSkills = snapshot.skills.filter((skill) =>
    skill.name.toLowerCase().includes(search.trim().toLowerCase()),
  );
  let emptyMessage = null;
  if (snapshot.skills.length === 0) {
    emptyMessage = (
      <>
        No skills found. Add folders with <code>SKILL.md</code> under <code>skills/</code>.
      </>
    );
  } else if (filteredSkills.length === 0) {
    emptyMessage = <>No skills match your search.</>;
  }
  return (
    <section className="card">
      <div className="section-title">
        <div>
          <h2>Skills</h2>
          <small>
            Manage individual directory links. For agent-wide sync, use Agent configuration.
          </small>
        </div>
        <small>{snapshot.skills.length} skills</small>
      </div>
      {snapshot.skills.length > 0 && (
        <div className="search-field">
          <label htmlFor="skill-search">Find a skill</label>
          <input
            id="skill-search"
            value={search}
            placeholder="Search by name"
            onChange={(event) => setSearch(event.currentTarget.value)}
          />
        </div>
      )}
      {emptyMessage ? (
        <p className="empty">{emptyMessage}</p>
      ) : (
        <div
          role="region"
          aria-label="Skill links by directory"
          tabIndex={0}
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
          {filteredSkills.map((skill) => (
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
