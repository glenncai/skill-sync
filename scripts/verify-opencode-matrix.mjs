import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

// Pin tested contracts independently from the user's global OpenCode installation.
const versions = [
  { name: "opencode-ai", version: "1.19.3" },
  { name: "@opencode/cli", version: "2.0.32" },
];
const root = mkdtempSync(join(tmpdir(), "skill-sync-opencode-matrix-"));
const npmCli = process.env.npm_execpath;
assert.ok(npmCli, "Run this script with npm run verify:opencode:matrix");
function run(args) {
  const result = spawnSync(process.execPath, args, {
    stdio: "inherit",
    env: { ...process.env, OPENCODE_DISABLE_MODELS_FETCH: "1" },
    timeout: 240_000,
    windowsHide: true,
  });
  if (result.error) throw result.error;
  assert.equal(result.status, 0, `OpenCode compatibility step failed: ${args[0]}`);
}
try {
  for (const item of versions) {
    const destination = join(root, item.version);
    run([
      npmCli,
      "install",
      "--prefix",
      destination,
      "--no-audit",
      "--no-fund",
      `${item.name}@${item.version}`,
    ]);
    run([
      join(dirname(fileURLToPath(import.meta.url)), "verify-opencode-commands.mjs"),
      join(destination, "node_modules", item.name, "bin", "opencode.exe"),
    ]);
  }
} finally {
  rmSync(root, { recursive: true, force: true });
}
