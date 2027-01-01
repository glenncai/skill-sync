import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import type {
  AppSnapshot,
  CommandAgent,
  CommandError,
  ImportInput,
  PlanView,
  SyncInput,
} from "@/types";

export const getAppSnapshot = () => invoke<AppSnapshot>("get_app_snapshot");

export const setExistingRepository = (path: string) =>
  invoke<AppSnapshot>("set_existing_repository", { input: { path } });

export type GitProgress = (transferId: number | null) => void;

const progressChannel = (onProgress: GitProgress) => new Channel(onProgress);

export const cloneRepository = (remote: string, destination: string, onProgress: GitProgress) =>
  invoke<AppSnapshot>("clone_repository", {
    input: { remote, destination },
    progress: progressChannel(onProgress),
  });

export const setGitExecutable = (path: string) =>
  invoke<AppSnapshot>("set_git_executable", { input: { path } });

export const gitPull = (onProgress: GitProgress) =>
  invoke<AppSnapshot>("git_pull", { progress: progressChannel(onProgress) });

export const gitPush = (destinations: string[], onProgress: GitProgress) =>
  invoke<AppSnapshot>("git_push", { destinations, progress: progressChannel(onProgress) });

export const cancelOperation = (transferId: number) =>
  invoke<void>("cancel_operation", { transferId });

export const resetAppConfiguration = () => invoke<AppSnapshot>("reset_app_configuration");

export const setSkillLink = (skillName: string, target: string, enabled: boolean) =>
  invoke<AppSnapshot>("set_skill_link", { input: { skillName, target, enabled } });

export const addSkillTarget = (label: string, path: string) =>
  invoke<AppSnapshot>("add_skill_target", { input: { label, path } });

export const removeSkillTarget = (id: string) =>
  invoke<AppSnapshot>("remove_skill_target", { input: { id } });

export const setCommandsLink = (agent: CommandAgent, enabled: boolean) =>
  invoke<AppSnapshot>("set_commands_link", { input: { agent, enabled } });

export async function choosePath(title: string, directory: boolean): Promise<string | null> {
  const selected = await open({ title, directory, multiple: false });
  return typeof selected === "string" ? selected : (selected?.[0] ?? null);
}

export function commandError(error: unknown): CommandError {
  const value = typeof error === "string" ? parse(error) : error;
  if (value && typeof value === "object") {
    const item = value as Record<string, unknown>;
    return {
      code: typeof item.code === "string" ? item.code : "command_failed",
      message:
        typeof item.message === "string" ? item.message : "The operation could not be completed.",
      ...(typeof item.detail === "string" ? { detail: item.detail } : {}),
    };
  }
  return {
    code: "command_failed",
    message: typeof value === "string" ? value : "The operation could not be completed.",
  };
}

function parse(value: string): unknown {
  try {
    return JSON.parse(value) as unknown;
  } catch {
    return value;
  }
}

export const addProject = (path: string, projectId: string) =>
  invoke<AppSnapshot>("add_project", { path, projectId });

export const removeProject = (bindingId: string) =>
  invoke<AppSnapshot>("remove_project", { bindingId });

export const previewSync = (input: SyncInput) => invoke<PlanView>("preview_sync", { input });

export const applySync = (input: SyncInput, token: string) =>
  invoke<AppSnapshot>("apply_sync", { input, token });

export const previewImport = (input: ImportInput) => invoke<PlanView>("preview_import", { input });

export const applyImport = (input: ImportInput, token: string) =>
  invoke<AppSnapshot>("apply_import", { input, token });
