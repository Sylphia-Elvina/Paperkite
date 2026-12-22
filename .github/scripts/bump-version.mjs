import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { extractCargoPackageVersion, verifyWorkspaceVersions } from "./verify-version.mjs";

const SEMVER_RE = /^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?$/;
const CORE_SEMVER_RE = /^(\d+)\.(\d+)\.(\d+)/;

/**
 * Resolve target version from an explicit SemVer string (with optional leading "v")
 * or a bump keyword ("patch" | "minor" | "major").
 */
export function resolveTargetVersion(currentVersion, input) {
  const raw = String(input || "").trim();
  if (!raw) {
    throw new Error("Missing target version. Usage: bump-version.mjs <X.Y.Z|patch|minor|major> [--dry-run]");
  }

  if (raw === "patch" || raw === "minor" || raw === "major") {
    const match = String(currentVersion || "").match(CORE_SEMVER_RE);
    if (!match) {
      throw new Error(`Cannot increment "${raw}" from non-SemVer current version: "${currentVersion}"`);
    }
    const major = Number.parseInt(match[1], 10);
    const minor = Number.parseInt(match[2], 10);
    const patch = Number.parseInt(match[3], 10);
    if (raw === "major") return `${major + 1}.0.0`;
    if (raw === "minor") return `${major}.${minor + 1}.0`;
    return `${major}.${minor}.${patch + 1}`;
  }

  const normalized = raw.startsWith("v") ? raw.slice(1) : raw;
  if (!SEMVER_RE.test(normalized)) {
    throw new Error(`Invalid SemVer target version: "${raw}"`);
  }
  return normalized;
}

function detectEol(text) {
  return text.includes("\r\n") ? "\r\n" : "\n";
}

function updateJsonVersion(text, toVersion, relPath) {
  const multilineRe = /^([ \t]*"version"\s*:\s*)"[^"]*"/m;
  if (multilineRe.test(text)) {
    const next = text.replace(multilineRe, `$1"${toVersion}"`);
    const parsed = JSON.parse(next);
    if (parsed.version !== toVersion) {
      throw new Error(`Updated ${relPath} failed JSON version verification`);
    }
    return next;
  }

  // Fallback for multiline tauri.conf.json without "version": insert cleanly after "productName"
  const eol = detectEol(text);
  const prodRe = /^([ \t]*"productName"\s*:\s*"[^"]*",?)(\r?\n)/m;
  if (prodRe.test(text)) {
    const next = text.replace(prodRe, (_full, line, nl) => {
      const indent = line.match(/^[ \t]*/)?.[0] ?? "  ";
      const withComma = line.endsWith(",") ? line : `${line},`;
      return `${withComma}${nl}${indent}"version": "${toVersion}",${eol}`;
    });
    const parsed = JSON.parse(next);
    if (parsed.version !== toVersion) {
      throw new Error(`Inserted version in ${relPath} failed JSON verification`);
    }
    return next;
  }

  // Fallback for single-line / compact JSON
  const parsed = JSON.parse(text);
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    throw new Error(`Expected JSON object in ${relPath}`);
  }
  parsed.version = toVersion;
  const isMultiline = text.includes("\n");
  const trailingNewline = text.endsWith("\n") ? eol : "";
  return (
    (isMultiline ? JSON.stringify(parsed, null, 2).replace(/\n/g, eol) : JSON.stringify(parsed)) +
    trailingNewline
  );
}

function updatePackageLockVersion(text, toVersion) {
  const topRe = /^([ \t]{2}"version"\s*:\s*)"[^"]*"/m;
  const rootPkgRe = /(""\s*:\s*\{[\s\S]*?[ \t]+"version"\s*:\s*)"[^"]*"/;

  let next = text;
  if (topRe.test(next) && rootPkgRe.test(next)) {
    next = next.replace(topRe, `$1"${toVersion}"`).replace(rootPkgRe, `$1"${toVersion}"`);
    const parsed = JSON.parse(next);
    if (parsed.version === toVersion && parsed.packages?.[""]?.version === toVersion) {
      return next;
    }
  }

  // Fallback to structured JSON rewrite preserving line endings
  const eol = detectEol(text);
  const parsed = JSON.parse(text);
  parsed.version = toVersion;
  if (parsed.packages?.[""]) {
    parsed.packages[""].version = toVersion;
  }
  const trailingNewline = text.endsWith("\n") ? eol : "";
  return JSON.stringify(parsed, null, 2).replace(/\n/g, eol) + trailingNewline;
}

function updateCargoTomlVersion(text, toVersion) {
  const eol = detectEol(text);
  const lines = text.split(/\r?\n/);
  let inPackageSection = false;
  let updated = false;

  const nextLines = lines.map((line) => {
    const stripped = line.replace(/#.*$/, "").trim();
    if (stripped.startsWith("[")) {
      inPackageSection = stripped === "[package]";
      return line;
    }
    if (inPackageSection && !updated) {
      const match = line.match(/^(\s*version\s*=\s*)"([^"]+)"(.*)$/);
      if (match) {
        updated = true;
        return `${match[1]}"${toVersion}"${match[3]}`;
      }
    }
    return line;
  });

  if (!updated) {
    throw new Error("Unable to locate version inside [package] section of src-tauri/Cargo.toml");
  }
  return nextLines.join(eol);
}

function updateCargoLockVersion(text, toVersion) {
  const re = /(\[\[package\]\]\r?\nname\s*=\s*"paperkite"\r?\nversion\s*=\s*)"([^"]+)"/;
  if (!re.test(text)) {
    throw new Error('Unable to locate [[package]] entry for "paperkite" in src-tauri/Cargo.lock');
  }
  return text.replace(re, `$1"${toVersion}"`);
}

/**
 * Atomically synchronize all 5 workspace version declarations and verify consistency.
 */
export function bumpWorkspaceVersion({ rootDir = process.cwd(), target, dryRun = false } = {}) {
  const cargoTomlPath = path.join(rootDir, "src-tauri/Cargo.toml");
  const currentVersion = extractCargoPackageVersion(fs.readFileSync(cargoTomlPath, "utf8"));
  if (!currentVersion) {
    throw new Error("Current version not found in [package] section of src-tauri/Cargo.toml");
  }

  const toVersion = resolveTargetVersion(currentVersion, target);

  const plan = [
    { relPath: "package.json", transform: (text) => updateJsonVersion(text, toVersion, "package.json") },
    { relPath: "package-lock.json", transform: (text) => updatePackageLockVersion(text, toVersion) },
    { relPath: "src-tauri/Cargo.toml", transform: (text) => updateCargoTomlVersion(text, toVersion) },
    { relPath: "src-tauri/Cargo.lock", transform: (text) => updateCargoLockVersion(text, toVersion) },
    {
      relPath: "src-tauri/tauri.conf.json",
      transform: (text) => updateJsonVersion(text, toVersion, "src-tauri/tauri.conf.json"),
    },
  ];

  // Prepare and validate all edits in memory before touching disk
  const prepared = plan.map(({ relPath, transform }) => {
    const absPath = path.join(rootDir, relPath);
    if (!fs.existsSync(absPath)) {
      throw new Error(`Missing required version file: ${relPath}`);
    }
    const before = fs.readFileSync(absPath, "utf8");
    const after = transform(before);
    return { relPath, absPath, changed: before !== after, after };
  });

  if (!dryRun) {
    for (const item of prepared) {
      if (item.changed) {
        fs.writeFileSync(item.absPath, item.after, "utf8");
      }
    }
    verifyWorkspaceVersions({ rootDir, githubRef: "" });
  }

  return {
    fromVersion: currentVersion,
    toVersion,
    dryRun,
    updatedFiles: prepared.filter((item) => item.changed).map((item) => item.relPath),
  };
}

function parseCliArgs(argv) {
  let target = "";
  let dryRun = false;
  for (const arg of argv) {
    if (arg === "--dry-run") dryRun = true;
    else if (arg.startsWith("-")) throw new Error(`Unknown CLI argument: ${arg}`);
    else if (!target) target = arg;
    else throw new Error(`Unexpected extra positional argument: ${arg}`);
  }
  return { target, dryRun };
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));
if (isDirectRun) {
  const { target, dryRun } = parseCliArgs(process.argv.slice(2));
  const res = bumpWorkspaceVersion({ target, dryRun });
  const prefix = dryRun ? "[dry-run] " : "";
  console.log(
    `${prefix}Version ${res.fromVersion} -> ${res.toVersion} (${res.updatedFiles.length} file(s)${
      res.updatedFiles.length > 0 ? `: ${res.updatedFiles.join(", ")}` : ""
    })`,
  );
}
