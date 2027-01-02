import type { CommandAgent, CommandsView } from "@/types";

const STATUS_LABELS = {
  not_linked: "Not linked",
  linked: "Linked",
  broken: "Link requires cleanup",
  conflict: "Conflict",
};

const AGENTS: Record<CommandAgent, { label: string; reload: string }> = {
  opencode: { label: "OpenCode", reload: "Restart OpenCode after updates." },
  qoder: { label: "Qoder", reload: "Refresh the /commands list in Qoder CLI or restart Qoder." },
};

export default function AgentCommands({
  commands,
  busy,
  repositoryAvailable,
  onChange,
}: Readonly<{
  commands: CommandsView;
  busy: boolean;
  repositoryAvailable: boolean;
  onChange: (enabled: boolean) => void;
}>) {
  const { agent, link, items, error } = commands;
  const { label, reload } = AGENTS[agent];
  const headingId = `commands-heading-${agent}`;
  const linked = link.kind === "linked";
  const canEnable = repositoryAvailable && items.length > 0 && !error && link.kind === "not_linked";
  return (
    <section className="card commands" aria-labelledby={headingId}>
      <div className="section-title">
        <div>
          <h2 id={headingId}>{label} commands</h2>
          <small>Enable all commands on this device.</small>
        </div>
        <button
          className={`switch ${linked ? "on" : ""}`}
          role="switch"
          aria-label={`${label} commands`}
          aria-checked={linked}
          disabled={busy || (!linked && !canEnable)}
          onClick={() => onChange(!linked)}
        >
          <span />
        </button>
      </div>
      <dl className="command-paths">
        <dt>Source</dt>
        <dd>
          <code>{commands.sourcePath}</code>
        </dd>
        <dt>Destination</dt>
        <dd>
          <code>{link.destination}</code>
        </dd>
      </dl>
      <p className={`command-status status-pill ${link.kind}`}>{STATUS_LABELS[link.kind]}</p>
      {link.kind === "conflict" && (
        <p className="hint">
          {link.detail} Move the commands you want to share into the repository, then move the
          existing destination aside yourself. Skill Sync will not overwrite it.
        </p>
      )}
      {link.kind === "broken" && (
        <button disabled={busy} onClick={() => onChange(false)}>
          Remove {label} commands link
        </button>
      )}
      {error && (
        <div className="error" role="alert">
          <b>{error.message}</b>
          {error.detail && <small>{error.detail}</small>}
        </div>
      )}
      {items.length > 0 ? (
        <ul className="command-list">
          {items.map((command) => (
            <li key={command.name}>
              <b>/{command.name}</b>
              {command.description && <span>{command.description}</span>}
              <code>{command.sourcePath}</code>
            </li>
          ))}
        </ul>
      ) : (
        !error && (
          <p className="empty">
            Add command Markdown files under <code>commands/{agent}/</code>.
          </p>
        )
      )}
      <small className="hint">{reload}</small>
    </section>
  );
}
