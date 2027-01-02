import { FolderOpen, Plus } from "lucide-react";
import { useState } from "react";
import {
  addProject,
  applyImport,
  applySync,
  getAppSnapshot,
  previewImport,
  previewSync,
  removeProject,
} from "@/lib/tauri";
import type { useAppController } from "@/hooks/useAppController";
import type { Agent, ImportInput, PlanView, SyncInput, UnifiedView } from "@/types";

const AGENTS: { id: Agent; label: string }[] = [
  { id: "opencode", label: "OpenCode" },
  { id: "qoder", label: "Qoder" },
  { id: "claude-code", label: "Claude Code" },
  { id: "codex", label: "Codex" },
  { id: "github-copilot", label: "GitHub Copilot" },
];

type Pending =
  | { kind: "sync"; input: SyncInput; plan: PlanView }
  | { kind: "import"; input: ImportInput; plan: PlanView };

type Controller = ReturnType<typeof useAppController>;

export default function UnifiedConfiguration({
  view,
  busy,
  repositoryAvailable = true,
  run,
  choose,
}: Readonly<{
  view: UnifiedView;
  busy: boolean;
  repositoryAvailable?: boolean;
  run: Controller["run"];
  choose: Controller["choose"];
}>) {
  const [scope, setScope] = useState("global");
  const [draftAgents, setDraftAgents] = useState<Agent[] | null>(null);
  const [pending, setPending] = useState<Pending | null>(null);
  const [showAdd, setShowAdd] = useState(false);
  const [projectPath, setProjectPath] = useState("");
  const [profile, setProfile] = useState("");
  const [importAgent, setImportAgent] = useState<Agent>("opencode");
  const selected = view.projects.find((project) => project.id === scope);
  const bindingId = selected?.id ?? null;
  const agents = draftAgents ?? selected?.agents ?? view.globalAgents;
  const scopeHint = selected
    ? "Project resources are copied into the checkout. Review Git changes before committing."
    : "Global resources are shared across all local projects.";

  const selectScope = (id: string) => {
    setScope(id);
    setDraftAgents(null);
    setPending(null);
  };

  const toggleAgent = (agent: Agent) => {
    setDraftAgents(
      agents.includes(agent) ? agents.filter((value) => value !== agent) : [...agents, agent],
    );
    setPending(null);
  };

  const preview = (kind: "sync" | "import") =>
    run(kind === "sync" ? "preview-sync" : "preview-import", async () => {
      if (kind === "sync") {
        const input = { bindingId, agents };
        setPending({ kind, input, plan: await previewSync(input) });
      } else {
        const input = { bindingId, agent: importAgent };
        setPending({ kind, input, plan: await previewImport(input) });
      }
      return getAppSnapshot();
    });

  const apply = () => {
    if (!pending) return;
    void run(pending.kind, async () => {
      const next =
        pending.kind === "sync"
          ? await applySync(pending.input, pending.plan.token)
          : await applyImport(pending.input, pending.plan.token);
      setPending(null);
      setDraftAgents(null);
      return next;
    });
  };

  return (
    <section className="card unified" aria-labelledby="unified-heading">
      <div className="section-title">
        <div>
          <h2 id="unified-heading">Agent configuration</h2>
          <small>Choose where to deploy the library, select agents, then preview changes.</small>
        </div>
        <button disabled={busy || !repositoryAvailable} onClick={() => setShowAdd(!showAdd)}>
          <Plus size={15} /> Add project
        </button>
      </div>
      <div className="form-field">
        <label htmlFor="unified-scope">Scope</label>
        <select
          id="unified-scope"
          disabled={busy}
          value={bindingId ?? "global"}
          onChange={(event) => selectScope(event.currentTarget.value)}
        >
          <option value="global">Global — all projects</option>
          {view.projects.map((project) => (
            <option key={project.id} value={project.id}>
              {project.projectId} — {project.root}
            </option>
          ))}
        </select>
        {selected && <code>{selected.root}</code>}
      </div>
      {showAdd && (
        <div className="unified-form">
          <div className="form-field">
            <label htmlFor="project-path">Local project root</label>
            <div className="directory-picker">
              <input
                id="project-path"
                value={projectPath}
                disabled={busy}
                onChange={(event) => setProjectPath(event.currentTarget.value)}
              />
              <button
                disabled={busy}
                onClick={() => void choose("Choose a project checkout", true, setProjectPath)}
              >
                <FolderOpen size={15} /> Choose
              </button>
            </div>
          </div>
          <div className="form-field">
            <label htmlFor="project-profile">Central project profile</label>
            <input
              id="project-profile"
              list="project-profiles"
              placeholder="backend-monorepo"
              disabled={busy}
              value={profile}
              onChange={(event) => setProfile(event.currentTarget.value)}
            />
            <datalist id="project-profiles">
              {view.profiles.map((name) => (
                <option key={name} value={name} />
              ))}
            </datalist>
            <small>Choose an existing profile or enter a new ID.</small>
          </div>
          <div className="actions">
            <button disabled={busy} onClick={() => setShowAdd(false)}>
              Cancel
            </button>
            <button
              className="primary"
              disabled={busy || !projectPath.trim() || !profile.trim()}
              onClick={() =>
                void run("project", async () => {
                  const next = await addProject(projectPath.trim(), profile.trim());
                  const projects = next.unified?.projects ?? [];
                  const binding = projects[projects.length - 1];
                  if (binding) selectScope(binding.id);
                  setShowAdd(false);
                  setProfile("");
                  setProjectPath("");
                  return next;
                })
              }
            >
              Add binding
            </button>
          </div>
        </div>
      )}
      <h3>Target agents</h3>
      <div className="unified-agents">
        {AGENTS.map((agent) => (
          <label key={agent.id}>
            <input
              type="checkbox"
              checked={agents.includes(agent.id)}
              disabled={busy || (!repositoryAvailable && !agents.includes(agent.id))}
              onChange={() => toggleAgent(agent.id)}
            />
            {agent.label}
          </label>
        ))}
      </div>
      <small className="hint">
        {repositoryAvailable
          ? scopeHint
          : "Library unavailable. Disable all agents and apply synchronization to clean up managed files."}
      </small>
      <div className="actions">
        <button
          className="primary"
          disabled={busy || (!repositoryAvailable && agents.length > 0)}
          onClick={() => void preview("sync")}
        >
          Preview sync
        </button>
        {selected && (
          <button
            disabled={busy || selected.agents.length > 0}
            title={
              selected.agents.length > 0
                ? "Disable agents and apply sync before removing this binding."
                : undefined
            }
            onClick={() =>
              void run("project", async () => {
                const next = await removeProject(selected.id);
                selectScope("global");
                return next;
              })
            }
          >
            Remove binding
          </button>
        )}
      </div>
      <div className="unified-import">
        <h3>Import existing configuration</h3>
        <label htmlFor="import-agent">Source agent</label>
        <div className="actions">
          <select
            id="import-agent"
            value={importAgent}
            disabled={busy}
            onChange={(event) => {
              const value = AGENTS.find((agent) => agent.id === event.currentTarget.value);
              if (value) setImportAgent(value.id);
              setPending(null);
            }}
          >
            {AGENTS.map((agent) => (
              <option key={agent.id} value={agent.id}>
                {agent.label}
              </option>
            ))}
          </select>
          <button disabled={busy || !repositoryAvailable} onClick={() => void preview("import")}>
            Preview import
          </button>
        </div>
        <small>
          Copy existing agent files into your library. Review and commit the imported files with
          Git.
        </small>
      </div>
      {pending && (
        <Preview pending={pending} busy={busy} onCancel={() => setPending(null)} onApply={apply} />
      )}
    </section>
  );
}

function Preview({
  pending,
  busy,
  onCancel,
  onApply,
}: Readonly<{ pending: Pending; busy: boolean; onCancel: () => void; onApply: () => void }>) {
  const { rows } = pending.plan;
  const conflicts = rows.filter((row) => row.action === "conflict").length;
  const changes = rows.filter((row) => row.action !== "keep" && row.action !== "conflict").length;
  return (
    <section
      className="unified-preview"
      aria-label={pending.kind === "sync" ? "Sync preview" : "Import preview"}
    >
      <div className="section-title">
        <b>{pending.kind === "sync" ? "Sync preview" : "Import preview"}</b>
        <small>
          {changes} changes · {conflicts} conflicts
        </small>
      </div>
      {conflicts > 0 && (
        <p className="hint">
          Conflicting files will be preserved. Review the listed paths before retrying.
        </p>
      )}
      {rows.length === 0 && <p className="empty">No resources to apply.</p>}
      <ul className="unified-plan">
        {rows.map((row, index) => (
          <li key={`${row.destination}:${row.action}:${index}`}>
            <div>
              <b>{row.resource}</b>
              <span className={`plan-action ${row.action}`}>{row.action}</span>
            </div>
            <code>{row.destination}</code>
            <small>{row.detail}</small>
          </li>
        ))}
      </ul>
      <div className="actions">
        <button disabled={busy} onClick={onCancel}>
          Cancel
        </button>
        <button className="primary" disabled={busy} onClick={onApply}>
          {pending.kind === "sync" ? "Apply sync" : "Import files"}
        </button>
      </div>
    </section>
  );
}
