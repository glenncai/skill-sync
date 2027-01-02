import { FolderOpen } from "lucide-react";
import { useState } from "react";
import type { AppSnapshot } from "@/types";
import type { Operation } from "@/hooks/useAppController";
import { addSkillTarget, removeSkillTarget } from "@/lib/tauri";

type Choose = (
  title: string,
  directory: boolean,
  callback: (path: string) => void | Promise<void>,
) => Promise<void>;

export default function SkillDirectories({
  snapshot,
  busy,
  choose,
  chooseGit,
  run,
}: Readonly<{
  snapshot: AppSnapshot;
  busy: boolean;
  choose: Choose;
  chooseGit: () => Promise<void>;
  run: (kind: Operation, job: () => Promise<AppSnapshot>) => Promise<void>;
}>) {
  const [label, setLabel] = useState("");
  const [path, setPath] = useState("");
  const active = new Set([
    ...snapshot.skills.flatMap((skill) =>
      skill.links
        .filter((link) => link.kind === "linked" || link.kind === "broken")
        .map((link) => link.target),
    ),
    ...snapshot.orphanLinks.map((link) => link.target),
  ]);
  return (
    <section className="card directory-settings" aria-labelledby="directory-heading">
      <h2 id="directory-heading">Skill directories and Git</h2>
      <div className="git-setting">
        <div>
          <b>Git executable</b>
          <code>{snapshot.git.executable ?? "Not found"}</code>
          {snapshot.git.version && <small>{snapshot.git.version}</small>}
        </div>
        <button disabled={busy} onClick={() => void chooseGit()}>
          Change Git executable
        </button>
      </div>
      <h3>Skill directories</h3>
      <p className="hint">
        Each switch manages one directory link. Agents may also discover skills in other
        directories.
      </p>
      <ul className="directory-list">
        {snapshot.targets.map((target) => (
          <li key={target.id}>
            <div>
              <b>{target.label}</b>
              <code>{target.root}</code>
              <small>{target.hint}</small>
            </div>
            {target.custom && (
              <button
                disabled={busy || active.has(target.id)}
                aria-label={`Remove ${target.label} directory from settings`}
                title={
                  active.has(target.id)
                    ? "Remove its skill links first."
                    : "Remove from this list; files are kept."
                }
                onClick={() => void run("targets", () => removeSkillTarget(target.id))}
              >
                Remove
              </button>
            )}
          </li>
        ))}
      </ul>
      <form
        className="form directory-form"
        onSubmit={(event) => {
          event.preventDefault();
          if (busy || !label.trim() || !path.trim()) return;
          void run("targets", async () => {
            const next = await addSkillTarget(label.trim(), path.trim());
            setLabel("");
            setPath("");
            return next;
          });
        }}
      >
        <b>Add another skill directory</b>
        <div className="form-field">
          <label htmlFor="skill-directory-label">Label</label>
          <input
            id="skill-directory-label"
            maxLength={48}
            disabled={busy}
            value={label}
            onChange={(event) => setLabel(event.currentTarget.value)}
            placeholder="Another editor"
          />
        </div>
        <div className="form-field">
          <label htmlFor="skill-directory-path">Skill directory</label>
          <div className="directory-picker">
            <input
              id="skill-directory-path"
              disabled={busy}
              value={path}
              onChange={(event) => setPath(event.currentTarget.value)}
            />
            <button
              type="button"
              disabled={busy}
              onClick={() => void choose("Choose the agent's skill directory", true, setPath)}
            >
              <FolderOpen size={15} /> Choose
            </button>
          </div>
          <small className="hint">
            Use a directory your agent reads. The app creates one link per skill inside it.
          </small>
        </div>
        <button type="submit" disabled={busy || !label.trim() || !path.trim()}>
          Add directory
        </button>
      </form>
    </section>
  );
}
