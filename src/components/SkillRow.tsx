import { X } from "lucide-react";
import { useId, useRef, useState } from "react";
import type { AppSnapshot, LinkStatus, SkillTarget } from "@/types";

export default function SkillRow({
  skill,
  targets,
  busy,
  onChange,
}: Readonly<{
  skill: AppSnapshot["skills"][number];
  targets: SkillTarget[];
  busy: boolean;
  onChange: (target: string, enabled: boolean) => void;
}>) {
  const [selectedTarget, setSelectedTarget] = useState<string | null>(null);
  const inspectButton = useRef<HTMLButtonElement | null>(null);
  const detailsId = useId();
  const links = targets.map((target) => ({
    target,
    link: skill.links.find((link) => link.target === target.id) ?? {
      target: target.id,
      kind: "conflict" as const,
      destination: "Unavailable",
      detail: "Skill Sync did not receive link information for this target.",
    },
  }));
  const selected = links.find(
    ({ target, link }) => target.id === selectedTarget && requiresAttention(link),
  );

  return (
    <div className="skill-entry">
      <div className="row">
        <div>
          <b>{skill.name}</b>
          <code>{skill.sourcePath}</code>
          {skill.validationError && (
            <small className="skill-warning">
              {skill.validationError.detail ?? skill.validationError.message}
            </small>
          )}
        </div>
        {links.map(({ target, link }) => (
          <Toggle
            key={target.id}
            skill={skill.name}
            target={target}
            link={link}
            busy={busy}
            invalid={!!skill.validationError}
            expanded={selected?.target.id === target.id}
            detailsId={detailsId}
            onInspect={(button) => {
              inspectButton.current = button;
              setSelectedTarget(selectedTarget === target.id ? null : target.id);
            }}
            onChange={(enabled) => onChange(target.id, enabled)}
          />
        ))}
      </div>
      {selected && (
        <section className="link-details" id={detailsId} aria-labelledby={`${detailsId}-heading`}>
          <div className="link-details-heading">
            <b id={`${detailsId}-heading`}>
              {selected.target.label} ·{" "}
              {selected.link.kind === "broken" ? "Broken link" : "Conflict"}
            </b>
            <button
              aria-label={`Close link details for ${skill.name}`}
              onClick={() => {
                setSelectedTarget(null);
                inspectButton.current?.focus();
              }}
            >
              <X size={14} /> Close
            </button>
          </div>
          <dl className="command-paths">
            <dt>Destination</dt>
            <dd>
              <code>{selected.link.destination}</code>
            </dd>
            {selected.link.detail && (
              <>
                <dt>Details</dt>
                <dd>{selected.link.detail}</dd>
              </>
            )}
          </dl>
          {selected.link.kind === "broken" && (
            <button disabled={busy} onClick={() => onChange(selected.target.id, false)}>
              Remove broken link
            </button>
          )}
        </section>
      )}
    </div>
  );
}

function requiresAttention(link: LinkStatus): boolean {
  return link.kind === "broken" || link.kind === "conflict";
}

function Toggle({
  skill,
  target,
  link,
  busy,
  invalid,
  expanded,
  detailsId,
  onInspect,
  onChange,
}: Readonly<{
  skill: string;
  target: SkillTarget;
  link: LinkStatus;
  busy: boolean;
  invalid: boolean;
  expanded: boolean;
  detailsId: string;
  onInspect: (button: HTMLButtonElement) => void;
  onChange: (enabled: boolean) => void;
}>) {
  const on = link.kind === "linked";
  const disabled = busy || link.kind === "conflict" || (!on && (invalid || !target.canLink));
  return (
    <div className="toggle">
      <button
        aria-label={`${target.label} link for ${skill}`}
        aria-checked={on}
        className={`switch ${on ? "on" : ""}`}
        disabled={disabled}
        onClick={() => onChange(!on)}
        role="switch"
      >
        <span />
      </button>
      {requiresAttention(link) && (
        <button
          className="link-issue"
          aria-label={`${link.kind === "broken" ? "Broken link" : "Conflict"}: ${target.label} link for ${skill}`}
          aria-expanded={expanded}
          aria-controls={expanded ? detailsId : undefined}
          onClick={(event) => onInspect(event.currentTarget)}
        >
          {link.kind === "broken" ? "Broken link" : "Conflict"}
        </button>
      )}
    </div>
  );
}
