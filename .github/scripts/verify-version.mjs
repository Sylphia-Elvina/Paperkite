import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SEMVER_RE = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;

/**
 * Validate that all version declarations across Cargo, npm, lockfiles, frontend fallbacks,
 * optional Tauri config, and Git tag (when running on refs/tags/v*) match strictly.
 */
export function verifyWorkspaceVersions({
  rootDir = process.cwd(),
  githubRef = process.env.GITHUB_REF || "",
} = {}) {
  const errors = [];

  const readText = (relPath) => fs.readFileSync(path.join(rootDir, relPath), "utf8");

  const cargoToml = readText("src-tauri/Cargo.toml");
  const cargoMatch = cargoToml.match(/^version\s*=\s*"([^"]+)"/m);
  if (!cargoMatch) {
    throw new Error("Version not found in src-tauri/Cargo.toml");
  }
  const version = cargoMatch[1].trim();
  if (!SEMVER_RE.test(version)) {
    throw new Error(`Invalid SemVer in src-tauri/Cargo.toml: "${version}"`);
  }

  const pkgJson = JSON.parse(readText("package.json"));
  if (pkgJson.version !== version) {
    errors.push(`package.json (${pkgJson.version}) != Cargo.toml (${version})`);
  }

  const pkgLockPath = path.join(rootDir, "package-lock.json");
  if (fs.existsSync(pkgLockPath)) {
    const pkgLock = JSON.parse(fs.readFileSync(pkgLockPath, "utf8"));
    if (pkgLock.version !== version) {
      errors.push(`package-lock.json top-level (${pkgLock.version}) != Cargo.toml (${version})`);
    }
    const rootPkgVer = pkgLock.packages?.[""]?.version;
    if (rootPkgVer !== version) {
      errors.push(`package-lock.json packages[""] (${rootPkgVer}) != Cargo.toml (${version})`);
    }
  }

  const cargoLockPath = path.join(rootDir, "src-tauri/Cargo.lock");
  if (fs.existsSync(cargoLockPath)) {
    const cargoLock = fs.readFileSync(cargoLockPath, "utf8");
    const lockMatch = cargoLock.match(
      /\[\[package\]\]\r?\nname\s*=\s*"paperkite"\r?\nversion\s*=\s*"([^"]+)"/,
    );
    if (!lockMatch) {
      errors.push('src-tauri/Cargo.lock missing [[package]] entry for "paperkite"');
    } else if (lockMatch[1] !== version) {
      errors.push(`src-tauri/Cargo.lock (${lockMatch[1]}) != Cargo.toml (${version})`);
    }
  }

  const tauriConfPath = path.join(rootDir, "src-tauri/tauri.conf.json");
  if (fs.existsSync(tauriConfPath)) {
    const tauriConf = JSON.parse(fs.readFileSync(tauriConfPath, "utf8"));
    if (typeof tauriConf.version === "string" && tauriConf.version !== version) {
      errors.push(`src-tauri/tauri.conf.json (${tauriConf.version}) != Cargo.toml (${version})`);
    }
  }

  const tauriApiPath = path.join(rootDir, "src/api/tauri.ts");
  if (fs.existsSync(tauriApiPath)) {
    const tauriApi = fs.readFileSync(tauriApiPath, "utf8");
    const apiMatch = tauriApi.match(/version:\s*"(\d+\.\d+\.\d+[^"]*)"/);
    if (!apiMatch) {
      errors.push("src/api/tauri.ts missing fallback app version");
    } else if (apiMatch[1] !== version) {
      errors.push(`src/api/tauri.ts fallback (${apiMatch[1]}) != Cargo.toml (${version})`);
    }
  }

  const settingsPanelPath = path.join(rootDir, "src/components/lobby/SettingsMePanel.vue");
  if (fs.existsSync(settingsPanelPath)) {
    const settingsPanel = fs.readFileSync(settingsPanelPath, "utf8");
    const fallbackMatches = [...settingsPanel.matchAll(/appInfo\?\.version\s*\?\?\s*"([^"]+)"/g)];
    if (fallbackMatches.length === 0) {
      errors.push("src/components/lobby/SettingsMePanel.vue missing fallback app version");
    }
    for (const match of fallbackMatches) {
      if (match[1] !== version) {
        errors.push(
          `src/components/lobby/SettingsMePanel.vue fallback (${match[1]}) != Cargo.toml (${version})`,
        );
      }
    }
  }

  if (githubRef.startsWith("refs/tags/v")) {
    const tagVer = githubRef.slice("refs/tags/v".length);
    if (tagVer !== version) {
      errors.push(`Git tag (${githubRef}) != Cargo.toml (${version})`);
    }
  }

  if (errors.length > 0) {
    throw new Error(`Version consistency check failed:\n- ${errors.join("\n- ")}`);
  }

  return { version };
}

function main() {
  const { version } = verifyWorkspaceVersions();
  const outputFile = process.env.GITHUB_OUTPUT;
  if (outputFile) {
    fs.appendFileSync(outputFile, `version=${version}\n`, "utf8");
  }
  console.log(`Validated version consistency: ${version}`);
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));
if (isDirectRun) {
  main();
}
