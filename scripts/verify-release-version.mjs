import { execFileSync } from "node:child_process";
import { readFile } from "node:fs/promises";

const tag = process.argv[2];
if (!tag) {
  throw new Error("Usage: node scripts/verify-release-version.mjs vX.Y.Z");
}

const version = tag.startsWith("v") ? tag.slice(1) : tag;
const semanticVersion =
  /^\d+\.\d+\.\d+(?:-[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;
if (!semanticVersion.test(version)) {
  throw new Error(`Release tag "${tag}" is not a semantic version.`);
}

const [packageJson, packageLock, tauriConfig] = await Promise.all([
  readFile("package.json", "utf8").then(JSON.parse),
  readFile("package-lock.json", "utf8").then(JSON.parse),
  readFile("src-tauri/tauri.conf.json", "utf8").then(JSON.parse),
]);
const cargo = JSON.parse(
  execFileSync(
    "cargo",
    [
      "metadata",
      "--locked",
      "--no-deps",
      "--format-version",
      "1",
      "--manifest-path",
      "src-tauri/Cargo.toml",
    ],
    { encoding: "utf8" },
  ),
);
const crate = cargo.packages.find((item) => item.name === packageJson.name);

const versions = [
  ["package.json", packageJson.version],
  ["package-lock.json", packageLock.version],
  ["package-lock.json root package", packageLock.packages?.[""]?.version],
  ["src-tauri/Cargo.toml", crate?.version],
  ["src-tauri/tauri.conf.json", tauriConfig.version],
];

const mismatches = versions.filter(([, configuredVersion]) => configuredVersion !== version);
if (mismatches.length > 0) {
  const details = versions
    .map(([file, configuredVersion]) => `${file}: ${configuredVersion}`)
    .join(", ");
  throw new Error(`Release tag ${tag} does not match application versions (${details}).`);
}

console.log(`Release version ${version} verified.`);
