export interface SkillTarget {
  id: string;
  label: string;
  root: string;
  hint: string;
  custom: boolean;
  canLink: boolean;
}

type LinkStatusKind = "not_linked" | "linked" | "broken" | "conflict";

export interface CommandError {
  code: string;
  message: string;
  detail?: string;
}

interface GitView {
  executable: string | null;
  version: string | null;
}

interface RepositoryView {
  path: string;
  remoteDisplay: string;
  pushDestinations: string[];
  branch: string | null;
  dirty: boolean;
  changedFileCount: number;
  ahead: number | null;
  behind: number | null;
}

export interface LinkStatus {
  target: string;
  kind: LinkStatusKind;
  destination: string;
  detail?: string;
}

interface SkillView {
  name: string;
  sourcePath: string;
  links: LinkStatus[];
  validationError?: CommandError;
}

export interface RepositoryLink {
  name: string;
  target: string;
  sourcePath: string;
  destination: string;
}

export type CommandAgent = "opencode" | "qoder";

interface AgentCommand {
  name: string;
  sourcePath: string;
  description: string | null;
}

export interface CommandsView {
  agent: CommandAgent;
  sourcePath: string;
  link: LinkStatus;
  items: AgentCommand[];
  error: CommandError | null;
}

export interface AppSnapshot {
  unified?: UnifiedView;
  git: GitView;
  targets: SkillTarget[];
  repository: RepositoryView | null;
  skills: SkillView[];
  orphanLinks: RepositoryLink[];
  commandGroups: CommandsView[];
  configurationError?: CommandError;
}

export type Agent = "opencode" | "qoder" | "claude-code" | "codex" | "github-copilot";

interface ProjectBinding {
  id: string;
  projectId: string;
  root: string;
  agents: Agent[];
}

export interface UnifiedView {
  globalAgents: Agent[];
  projects: ProjectBinding[];
  profiles: string[];
  managedCount: number;
}

export interface SyncInput {
  bindingId: string | null;
  agents: Agent[];
}

export interface ImportInput {
  bindingId: string | null;
  agent: Agent;
}

interface PlanRow {
  resource: string;
  destination: string;
  action: "create" | "update" | "adopt" | "keep" | "remove" | "preserve" | "conflict";
  detail: string;
  checksum: string;
}

export interface PlanView {
  token: string;
  rows: PlanRow[];
}
