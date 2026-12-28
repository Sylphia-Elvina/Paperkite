import { execFileSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const MIN_ASSET_BYTES = 1024 * 1024; // 1 MiB sanity threshold
export const SHA256SUMS_FILENAME = "SHA256SUMS.txt";

function escapeRegex(value) {
  return value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

/**
 * Strip PGP signature block and deduplicate optional leading title line ("Paperkite vX.Y.Z" or "vX.Y.Z")
 * from an annotated Git tag message.
 */
export function parseAnnotatedTagNotes(rawMessage, tag) {
  let raw = String(rawMessage || "").trim();
  if (!raw) return "";
  raw = raw.split("-----BEGIN PGP SIGNATURE-----", 1)[0].trim();
  const lines = raw.replace(/\r\n/g, "\n").split("\n");
  const titleRe = new RegExp(`^(?:Paperkite\\s+)?${escapeRegex(tag)}$`, "i");
  if (lines.length > 0 && titleRe.test(lines[0].trim())) {
    return lines.slice(1).join("\n").trim();
  }
  return lines.join("\n").trim();
}

/**
 * Validate release bundle contents strictly before calling GitHub Release APIs.
 * Ensures exactly 1 expected Windows NSIS installer and 1 expected Android APK exist
 * with valid non-trivial file sizes, and blocks debug APKs from official releases.
 */
export function collectAndValidateAssets(
  bundleDir,
  version,
  { allowDebugApk = false, minBytes = MIN_ASSET_BYTES } = {},
) {
  if (!bundleDir || !fs.existsSync(bundleDir)) {
    throw new Error(`Release bundle directory does not exist: ${bundleDir}`);
  }
  if (!version) {
    throw new Error("Expected version is required to validate release assets");
  }

  const entries = fs
    .readdirSync(bundleDir, { withFileTypes: true })
    .filter((entry) => entry.isFile())
    .map((entry) => {
      const fullPath = path.join(bundleDir, entry.name);
      const stat = fs.statSync(fullPath);
      return { name: entry.name, fullPath, size: stat.size };
    })
    .sort((a, b) => a.name.localeCompare(b.name));

  const expectedWin = `Paperkite_${version}_x64-setup.exe`;
  const expectedAndroidRelease = `Paperkite_${version}_aarch64-release.apk`;
  const expectedAndroidDebug = `Paperkite_${version}_aarch64-debug.apk`;

  const winAssets = entries.filter((f) => f.name === expectedWin);
  const apkAssets = entries.filter(
    (f) => f.name === expectedAndroidRelease || (allowDebugApk && f.name === expectedAndroidDebug),
  );
  const unexpected = entries.filter(
    (f) =>
      f.name !== expectedWin &&
      f.name !== expectedAndroidRelease &&
      !(allowDebugApk && f.name === expectedAndroidDebug),
  );

  const problems = [];
  if (winAssets.length !== 1) {
    problems.push(`Expected 1 Windows installer (${expectedWin}), found ${winAssets.length}`);
  }
  if (apkAssets.length !== 1) {
    const allowedLabel = allowDebugApk
      ? `${expectedAndroidRelease} or ${expectedAndroidDebug}`
      : expectedAndroidRelease;
    problems.push(`Expected 1 Android APK (${allowedLabel}), found ${apkAssets.length}`);
  }
  if (unexpected.length > 0) {
    problems.push(`Unexpected files in release bundle: ${unexpected.map((f) => f.name).join(", ")}`);
  }
  for (const asset of [...winAssets, ...apkAssets]) {
    if (asset.size < minBytes) {
      problems.push(`Asset ${asset.name} is unexpectedly small (${asset.size} bytes < ${minBytes})`);
    }
  }

  if (problems.length > 0) {
    throw new Error(
      `Release asset validation failed:\n- ${problems.join("\n- ")}\nFound files: ${
        entries.map((e) => `${e.name} (${e.size}B)`).join(", ") || "(empty)"
      }`,
    );
  }

  return [...winAssets, ...apkAssets].map((a) => a.fullPath);
}

/**
 * Compute GNU coreutils formatted SHA256SUMS.txt ("<64-hex>  <basename>\n")
 * sorted deterministically by asset basename.
 */
export function generateSha256SumsFile(assetPaths, outDir) {
  if (!Array.isArray(assetPaths) || assetPaths.length === 0) {
    throw new Error("At least one asset path is required to generate SHA256SUMS.txt");
  }
  if (!outDir) {
    throw new Error("Output directory is required to generate SHA256SUMS.txt");
  }
  fs.mkdirSync(outDir, { recursive: true });
  const rows = assetPaths
    .map((assetPath) => {
      const basename = path.basename(assetPath);
      const data = fs.readFileSync(assetPath);
      const digest = crypto.createHash("sha256").update(data).digest("hex").toLowerCase();
      return { basename, line: `${digest}  ${basename}` };
    })
    .sort((a, b) => a.basename.localeCompare(b.basename));

  const outFile = path.join(outDir, SHA256SUMS_FILENAME);
  fs.writeFileSync(outFile, `${rows.map((r) => r.line).join("\n")}\n`, "utf8");
  return outFile;
}

/**
 * Build deterministic `gh` CLI commands for creating or updating a GitHub Release.
 * Every command explicitly carries `--repo <repo>` so it never depends on a local `.git` directory.
 */
export function buildReleaseCommands({ repo, tag, assets, notesFile, releaseExists }) {
  if (!repo) throw new Error("Missing required parameter: repo");
  if (!tag) throw new Error("Missing required parameter: tag");
  if (!Array.isArray(assets) || assets.length === 0) {
    throw new Error("At least one validated asset is required");
  }

  const baseFlags = ["--repo", repo, "--title", `Paperkite ${tag}`];
  if (tag.includes("-")) {
    baseFlags.push("--prerelease");
  }

  if (releaseExists) {
    const cmds = [];
    if (notesFile) {
      cmds.push(["release", "edit", tag, ...baseFlags, "--notes-file", notesFile]);
    }
    cmds.push(["release", "upload", tag, ...assets, "--repo", repo, "--clobber"]);
    return cmds;
  }

  const notesFlags = notesFile ? ["--notes-file", notesFile] : ["--generate-notes"];
  return [["release", "create", tag, ...assets, ...baseFlags, "--verify-tag", ...notesFlags]];
}

function defaultExecGh(args, { repo }) {
  return execFileSync("gh", args, {
    encoding: "utf8",
    env: {
      ...process.env,
      GH_REPO: repo,
    },
    stdio: ["ignore", "pipe", "pipe"],
  });
}

function isHttp404Error(err) {
  const combined = [err?.stderr, err?.stdout, err?.message]
    .filter(Boolean)
    .map((part) => String(part))
    .join("\n");
  return /\b404\b/.test(combined) || /Not Found/i.test(combined);
}

export function fetchAnnotatedTagNotes({ repo, tag, execGh = defaultExecGh }) {
  const refRaw = execGh(["api", `repos/${repo}/git/ref/tags/${encodeURIComponent(tag)}`], { repo });
  const refObj = JSON.parse(refRaw)?.object || {};
  if (refObj.type !== "tag" || !refObj.sha) {
    return "";
  }
  const tagRaw = execGh(["api", `repos/${repo}/git/tags/${refObj.sha}`], { repo });
  const message = JSON.parse(tagRaw)?.message || "";
  return parseAnnotatedTagNotes(message, tag);
}

export function checkReleaseExists({ repo, tag, execGh = defaultExecGh }) {
  try {
    execGh(["api", `repos/${repo}/releases/tags/${encodeURIComponent(tag)}`], { repo });
    return true;
  } catch (err) {
    if (isHttp404Error(err)) {
      return false;
    }
    throw new Error(
      `Failed to check existing GitHub Release for ${tag}: ${err?.stderr || err?.message || err}`,
    );
  }
}

export function publishRelease({
  repo,
  tag,
  version,
  bundleDir,
  dryRun = false,
  execGh = defaultExecGh,
}) {
  if (!repo) throw new Error("Missing --repo / GITHUB_REPOSITORY");
  if (!tag) throw new Error("Missing --tag / GITHUB_REF_NAME");
  const resolvedVersion = version || (tag.startsWith("v") ? tag.slice(1) : tag);

  const validatedAssets = collectAndValidateAssets(bundleDir, resolvedVersion, { allowDebugApk: false });
  const notes = fetchAnnotatedTagNotes({ repo, tag, execGh });
  const releaseExists = checkReleaseExists({ repo, tag, execGh });

  const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), "paperkite-release-"));
  let notesFile = null;
  try {
    const checksumFile = generateSha256SumsFile(validatedAssets, tempDir);
    const assets = [...validatedAssets, checksumFile];
    if (notes) {
      notesFile = path.join(tempDir, "notes.md");
      fs.writeFileSync(notesFile, `${notes}\n`, "utf8");
    }

    const commands = buildReleaseCommands({
      repo,
      tag,
      assets,
      notesFile,
      releaseExists,
    });

    if (dryRun) {
      console.log("[dry-run] Validated assets:", assets);
      console.log("[dry-run] Release exists:", releaseExists);
      console.log("[dry-run] Has annotated tag notes:", Boolean(notes));
      for (const cmd of commands) {
        console.log("[dry-run] gh", cmd.join(" "));
      }
      return { commands, assets, releaseExists, notes, checksumFile };
    }

    for (const cmd of commands) {
      console.log(`Running: gh ${cmd.join(" ")}`);
      const out = execGh(cmd, { repo });
      if (out && out.trim()) {
        console.log(out.trim());
      }
    }

    return { commands, assets, releaseExists, notes, checksumFile };
  } finally {
    fs.rmSync(tempDir, { recursive: true, force: true });
  }
}

function parseCliArgs(argv) {
  const args = {
    repo: process.env.GITHUB_REPOSITORY || "",
    tag: process.env.GITHUB_REF_NAME || "",
    version: "",
    bundleDir: "release-bundle",
    dryRun: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    const flag = argv[i];
    if (flag === "--repo") args.repo = argv[++i] || "";
    else if (flag === "--tag") args.tag = argv[++i] || "";
    else if (flag === "--version") args.version = argv[++i] || "";
    else if (flag === "--bundle-dir") args.bundleDir = argv[++i] || "";
    else if (flag === "--dry-run") args.dryRun = true;
    else throw new Error(`Unknown CLI argument: ${flag}`);
  }
  return args;
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));
if (isDirectRun) {
  const opts = parseCliArgs(process.argv.slice(2));
  publishRelease(opts);
}
