import { Buffer } from "node:buffer";
import { clearTimeout, setTimeout } from "node:timers";
import { URL } from "node:url";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import {
  mkdtempSync,
  mkdirSync,
  readFileSync,
  renameSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as delay } from "node:timers/promises";

// Contract smoke test against an installed OpenCode; no prompt or model is invoked.
const executable = process.argv[2] ?? "opencode";
const root = mkdtempSync(join(tmpdir(), "skill-sync-opencode-"));
const source = join(root, "computer-a");
const clone = join(root, "computer-b");
const remote = join(root, "remote.git");
const project = join(root, "project");
const home = join(root, "home");
const config = join(root, "config", "opencode");
const destination = join(config, "commands");
const commandName = "skill-sync-smoke";
const skillName = `${commandName}-skill`;
const controlSkillName = `${commandName}-control`;
const skillContent = `---\nname: ${skillName}\ndescription: Skill Sync shared-directory smoke\n---\nRead the local project before making changes.\n`;
const environment = {
  ...process.env,
  XDG_CONFIG_HOME: join(root, "config"),
  XDG_DATA_HOME: join(root, "data"),
  XDG_CACHE_HOME: join(root, "cache"),
  XDG_STATE_HOME: join(root, "state"),
  OPENCODE_TEST_HOME: home,
  OPENCODE_DISABLE_MODELS_FETCH: "1",
  GIT_TERMINAL_PROMPT: "0",
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_CONFIG_GLOBAL: join(root, "gitconfig"),
};
for (const key of [
  "OPENCODE_CONFIG",
  "OPENCODE_CONFIG_DIR",
  "OPENCODE_CONFIG_CONTENT",
  "OPENCODE_DISABLE_CLAUDE_CODE",
  "OPENCODE_DISABLE_CLAUDE_CODE_SKILLS",
  "OPENCODE_DISABLE_EXTERNAL_SKILLS",
  "CLAUDE_CONFIG_DIR",
  "GIT_CONFIG_COUNT",
]) {
  delete environment[key];
}
let version;
let server;
let endpoint;
let authorization;

function run(command, args, cwd = root) {
  const result = spawnSync(command, args, {
    cwd,
    env: environment,
    encoding: "utf8",
    timeout: 30_000,
    windowsHide: true,
  });
  if (result.error) throw result.error;
  assert.equal(result.status, 0, `${command} ${args.join(" ")}\n${result.stderr}`);
  return result.stdout;
}
const git = (cwd, ...args) => run("git", args, cwd);
const prompt = (revision) => `Review $ARGUMENTS ${revision}. @README.md\n!\`git diff\``;
const content = (revision) =>
  `---\ndescription: Skill Sync smoke ${revision}\nagent: plan\nmodel: smoke/model\nsubtask: false\nsubagent: false\n---\n${prompt(revision)}\n`;

async function startServer() {
  server = spawn(executable, ["serve", "--hostname", "127.0.0.1", "--port", "0"], {
    cwd: project,
    env: environment,
    windowsHide: true,
    stdio: ["ignore", "pipe", "pipe"],
  });
  // Keep the ephemeral server credential in memory, never in logs or assertions.
  await new Promise((resolve, reject) => {
    let output = "";
    const timer = setTimeout(
      () => reject(new Error("OpenCode v2 server startup timed out")),
      30_000,
    );
    const fail = (error) => {
      clearTimeout(timer);
      reject(error);
    };
    server.once("error", fail);
    server.once("exit", () => fail(new Error("OpenCode v2 server exited before startup")));
    server.stderr.resume();
    server.stdout.on("data", (data) => {
      output = (output + data).slice(-16_384);
      endpoint = output.match(/listening on (http:\/\/\S+)/)?.[1];
      const password = output.match(/server password (\S+)/)?.[1];
      if (endpoint && password) {
        authorization = `Basic ${Buffer.from(`opencode:${password}`).toString("base64")}`;
        clearTimeout(timer);
        resolve();
      }
    });
  });
}

async function request(path, method = "GET") {
  const response = await globalThis.fetch(new URL(path, endpoint), {
    method,
    headers: { authorization },
    signal: globalThis.AbortSignal.timeout(15_000),
  });
  assert.ok(response.ok, `OpenCode v2 ${method} ${path}: HTTP ${response.status}`);
  return response.status === 204 ? null : response.json();
}

async function commands(name, revision) {
  if (version.startsWith("1."))
    return JSON.parse(run(executable, ["debug", "config"], project)).command ?? {};
  await startServer();
  try {
    // v2 activates configuration plugins after location startup. Its public API
    // only lists names/descriptions; wait for the expected inventory to be ready.
    const deadline = Date.now() + 30_000;
    while (Date.now() < deadline) {
      const response = await request("/api/command");
      assert.ok(Array.isArray(response.data), "OpenCode v2 command.list must return a data array");
      const items = Object.fromEntries(response.data.map((item) => [item.name, item]));
      if (
        items.init &&
        (revision === null
          ? !items[name]
          : items[name]?.description === `Skill Sync smoke ${revision}`)
      )
        return items;
      await delay(100);
    }
    throw new Error("OpenCode v2 did not discover the expected command inventory");
  } finally {
    await stopServer();
  }
}

async function stopServer() {
  const running = server;
  server = null;
  if (!running || running.exitCode !== null) return;
  await new Promise((resolve) => {
    const timer = setTimeout(() => {
      running.kill("SIGKILL");
      resolve();
    }, 3000);
    running.once("exit", () => {
      clearTimeout(timer);
      resolve();
    });
    running.kill();
  });
}

async function expectCommand(name, revision) {
  const items = await commands(name, revision);
  if (revision === null) assert.equal(items[name], undefined);
  else {
    assert.equal(items[name]?.description, `Skill Sync smoke ${revision}`);
    // v2 exposes command names/descriptions, not templates, in its public API.
    if (version.startsWith("1.")) assert.equal(items[name]?.template, prompt(revision));
  }
  return items;
}

async function expectSkill(present) {
  const verify = (items) => {
    assert.ok(
      items.some((item) => item.name === controlSkillName),
      "Skill discovery must be ready before checking the managed link",
    );
    const skill = items.find((item) => item.name === skillName);
    if (!present) assert.equal(skill, undefined);
    else {
      assert.ok(skill, "OpenCode must discover the linked skill");
      assert.equal(skill.description, "Skill Sync shared-directory smoke");
    }
  };
  if (version.startsWith("1.")) {
    verify(JSON.parse(run(executable, ["debug", "skill"], project)));
    return;
  }
  await startServer();
  try {
    const deadline = Date.now() + 30_000;
    while (Date.now() < deadline) {
      const commands = await request("/api/command");
      const skills = await request("/api/skill");
      assert.ok(Array.isArray(skills.data), "OpenCode v2 skill.list must return a data array");
      if (
        commands.data?.some((item) => item.name === "init") &&
        skills.data.some((item) => item.name === controlSkillName) &&
        skills.data.some((item) => item.name === skillName) === present
      ) {
        verify(skills.data);
        return;
      }
      await delay(100);
    }
    throw new Error("OpenCode v2 did not discover the expected skill inventory");
  } finally {
    await stopServer();
  }
}

try {
  mkdirSync(join(source, "commands", "opencode"), { recursive: true });
  mkdirSync(join(source, "skills", skillName), { recursive: true });
  writeFileSync(join(source, "skills", skillName, "SKILL.md"), skillContent);
  mkdirSync(config, { recursive: true });
  mkdirSync(project);
  mkdirSync(home);
  writeFileSync(environment.GIT_CONFIG_GLOBAL, "");
  version = run(executable, ["--version"])
    .trim()
    .match(/(?:^|\s)v?(\d+\.\d+\.\d+)/)?.[1];
  assert.ok(
    version && /^[12]\./.test(version),
    "This contract test supports OpenCode major versions 1 and 2",
  );
  git(project, "init", "--initial-branch=main");
  const commandFile = join(source, "commands", "opencode", `${commandName}.md`);
  writeFileSync(commandFile, content("v1"));
  git(root, "init", "--bare", "--initial-branch=main", remote);
  git(source, "init", "--initial-branch=main");
  git(source, "config", "user.name", "Skill Sync Smoke");
  git(source, "config", "user.email", "smoke@example.invalid");
  git(source, "add", ".");
  git(source, "commit", "-m", "Initial commands");
  git(source, "remote", "add", "origin", remote);
  git(source, "push", "--set-upstream", "origin", "main");
  git(root, "clone", remote, clone);
  symlinkSync(
    join(clone, "commands", "opencode"),
    destination,
    process.platform === "win32" ? "junction" : "dir",
  );
  await expectCommand(commandName, "v1");
  assert.equal(readFileSync(commandFile, "utf8"), content("v1"));

  writeFileSync(commandFile, content("v2"));
  git(source, "add", ".");
  git(source, "commit", "-m", "Update command");
  git(source, "push");
  git(clone, "pull", "--ff-only");
  await expectCommand(commandName, "v2");

  const renamedName = `${commandName}-renamed`;
  const renamedFile = join(source, "commands", "opencode", `${renamedName}.md`);
  renameSync(commandFile, renamedFile);
  git(source, "add", "-A");
  git(source, "commit", "-m", "Rename command");
  git(source, "push");
  git(clone, "pull", "--ff-only");
  assert.equal((await expectCommand(renamedName, "v2"))[commandName], undefined);

  rmSync(renamedFile);
  git(source, "add", "-A");
  git(source, "commit", "-m", "Remove last command");
  git(source, "push");
  git(clone, "pull", "--ff-only");
  await expectCommand(renamedName, null);
  mkdirSync(join(source, "commands", "opencode"), { recursive: true });
  writeFileSync(renamedFile, content("v2"));
  git(source, "add", ".");
  git(source, "commit", "-m", "Restore command");
  git(source, "push");
  git(clone, "pull", "--ff-only");
  await expectCommand(renamedName, "v2");

  rmSync(destination);
  await expectCommand(renamedName, null);
  mkdirSync(join(config, "skills", controlSkillName), { recursive: true });
  writeFileSync(
    join(config, "skills", controlSkillName, "SKILL.md"),
    `---\nname: ${controlSkillName}\ndescription: Discovery readiness control\n---\nRead the project first.\n`,
  );
  for (const directory of [
    join(home, ".agents", "skills"),
    join(home, ".claude", "skills"),
    join(config, "skills"),
  ]) {
    mkdirSync(directory, { recursive: true });
    const link = join(directory, skillName);
    symlinkSync(
      join(clone, "skills", skillName),
      link,
      process.platform === "win32" ? "junction" : "dir",
    );
    await expectSkill(true);
    rmSync(link);
    await expectSkill(false);
  }
  assert.equal(readFileSync(join(clone, "skills", skillName, "SKILL.md"), "utf8"), skillContent);
  git(clone, "diff", "--exit-code");
  console.log(
    `OpenCode ${version}: commands, shared/Claude/OpenCode skill directories, Git updates, rename, last-command deletion/restoration, and unlink passed (${process.platform}).`,
  );
} finally {
  await stopServer();
  rmSync(root, { recursive: true, force: true });
}
