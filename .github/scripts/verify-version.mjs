import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SEMVER_RE = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const HARDCODED_API_VERSION_RE = /\bversion:\s*"\d+\.\d+\.\d+[^"]*"/;
const HARDCODED_FALLBACK_RE =
  /(?:appInfo\?\.version\s*\?\?\s*|FALLBACK_APP_VERSION\s*=\s*)["']\d+\.\d+\.\d+[^"']*["']/;

/**
 * Extract the version declared inside the [package] section of Cargo.toml.
 */
export function extractCargoPackageVersion(cargoToml) {
  const lines = String(cargoToml || "").split(/\r?\n/);
  let inPackageSection = false;
  for (const rawLine of lines) {
    const line = rawLine.replace(/#.*$/, "").trim();
    if (!line) continue;
    if (line.startsWith("[")) {
      inPackageSection = line === "[package]";
      continue;
    }
    if (!inPackageSection) continue;
    const match = line.match(/^version\s*=\s*"([^"]+)"$/);
    if (match) {
      return match[1].trim();
    }
  }
  return "";
}

function walkSourceFiles(dir, result = []) {
  if (!fs.existsSync(dir)) return result;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const fullPath = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (entry.name === "node_modules" || entry.name === "dist") continue;
      walkSourceFiles(fullPath, result);
      continue;
    }
    if (!/\.(?:ts|vue)$/.test(entry.name)) continue;
    if (/\.(?:test|spec)\.ts$/.test(entry.name)) continue;
    result.push(fullPath);
  }
  return result;
}

/**
 * Scan frontend source files to ensure app version fallbacks always use __APP_VERSION__.
 */
export function scanHardcodedFallbackVersions(rootDir) {
  const problems = [];
  const tauriApiPath = path.join(rootDir, "src/api/tauri.ts");
  if (fs.existsSync(tauriApiPath)) {
    const tauriApi = fs.readFileSync(tauriApiPath, "utf8");
    if (HARDCODED_API_VERSION_RE.test(tauriApi)) {
      problems.push("src/api/tauri.ts must use __APP_VERSION__ instead of a hardcoded version");
    }
  }

  const srcDir = path.join(rootDir, "src");
  for (const filePath of walkSourceFiles(srcDir)) {
    const content = fs.readFileSync(filePath, "utf8");
    if (HARDCODED_FALLBACK_RE.test(content)) {
      const rel = path.relative(rootDir, filePath).replace(/\\/g, "/");
      problems.push(`${rel} must use __APP_VERSION__ instead of a hardcoded version fallback`);
    }
  }

  return problems;
}

/**
 * Validate that all version declarations across Cargo, npm, lockfiles, frontend fallbacks,
 * optional Tauri config, and Git tag (when running on refs/tags/v*) match strictly.
 */
export function verifyWorkspaceVersions({
  rootDir = process.cwd(),
  githubRef = process.env.GITHUB_REF || "",
  requireLockfiles = true,
} = {}) {
  const errors = [];

  const readText = (relPath) => fs.readFileSync(path.join(rootDir, relPath), "utf8");

  const cargoToml = readText("src-tauri/Cargo.toml");
  const version = extractCargoPackageVersion(cargoToml);
  if (!version) {
    throw new Error("Version not found in [package] section of src-tauri/Cargo.toml");
  }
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
  } else if (requireLockfiles) {
    errors.push("Missing required lockfile: package-lock.json");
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
  } else if (requireLockfiles) {
    errors.push("Missing required lockfile: src-tauri/Cargo.lock");
  }

  const tauriConfPath = path.join(rootDir, "src-tauri/tauri.conf.json");
  if (!fs.existsSync(tauriConfPath)) {
    errors.push("Missing required file: src-tauri/tauri.conf.json");
  } else {
    const tauriConf = JSON.parse(fs.readFileSync(tauriConfPath, "utf8"));
    if (typeof tauriConf.version !== "string" || !tauriConf.version.trim()) {
      errors.push(
        'src-tauri/tauri.conf.json missing required "version" field (required by Tauri Android tauri.properties generation)',
      );
    } else if (tauriConf.version !== version) {
      errors.push(`src-tauri/tauri.conf.json (${tauriConf.version}) != Cargo.toml (${version})`);
    }
  }

  errors.push(...scanHardcodedFallbackVersions(rootDir));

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
