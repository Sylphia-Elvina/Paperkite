import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const MIN_ANDROID_APK_BYTES = 1024 * 1024; // 1 MiB sanity threshold
export const EXPECTED_ANDROID_PACKAGE = "io.paperkite.app";
export const REQUIRED_BUILD_TOOLS = ["zipalign", "apksigner", "aapt2"];
export const SIGNING_ENV_KEYS = [
  "ANDROID_KEYSTORE_BASE64",
  "ANDROID_KEYSTORE_PASSWORD",
  "ANDROID_KEY_ALIAS",
  "ANDROID_KEY_PASSWORD",
];

function parseVersionDir(name) {
  const [core, prerelease = ""] = String(name || "").split("-", 2);
  const parts = core.split(".").map((segment) => {
    const num = Number.parseInt(segment, 10);
    return Number.isFinite(num) ? num : -1;
  });
  return { parts, prerelease, raw: String(name || "") };
}

/**
 * Compare Android SDK version directory names (e.g., 35.0.0 vs 35.0.0-rc1 vs 36.1.0).
 * Stable releases sort higher than prereleases of the same numeric tuple.
 */
export function compareVersionDirs(a, b) {
  const va = parseVersionDir(a);
  const vb = parseVersionDir(b);
  const len = Math.max(va.parts.length, vb.parts.length);
  for (let i = 0; i < len; i += 1) {
    const pa = va.parts[i] ?? 0;
    const pb = vb.parts[i] ?? 0;
    if (pa !== pb) return pa - pb;
  }
  if (va.prerelease !== vb.prerelease) {
    if (!va.prerelease) return 1;
    if (!vb.prerelease) return -1;
    return va.prerelease.localeCompare(vb.prerelease, undefined, {
      numeric: true,
      sensitivity: "base",
    });
  }
  return va.raw.localeCompare(vb.raw);
}

function listSubdirsDescending(parentDir) {
  if (!fs.existsSync(parentDir)) return [];
  return fs
    .readdirSync(parentDir, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort((a, b) => compareVersionDirs(b, a));
}

function resolveToolBinary(dir, toolName) {
  const candidates = process.platform === "win32" ? [`${toolName}.exe`, `${toolName}.bat`, toolName] : [toolName];
  for (const candidate of candidates) {
    const full = path.join(dir, candidate);
    if (fs.existsSync(full)) return full;
  }
  return "";
}

/**
 * Resolve Android SDK, latest stable NDK, and latest stable Build-Tools containing all required binaries.
 */
export function resolveAndroidToolchain({ env = process.env } = {}) {
  const sdkRoot = env.ANDROID_HOME || env.ANDROID_SDK_ROOT || "/usr/local/lib/android/sdk";
  if (!fs.existsSync(sdkRoot)) {
    throw new Error(`Android SDK root does not exist: ${sdkRoot}`);
  }

  let ndkDir = "";
  for (const candidate of [env.ANDROID_NDK_LATEST_HOME, env.ANDROID_NDK_HOME, env.NDK_HOME]) {
    if (candidate && fs.existsSync(candidate)) {
      ndkDir = candidate;
      break;
    }
  }
  if (!ndkDir) {
    const ndkVersions = listSubdirsDescending(path.join(sdkRoot, "ndk"));
    if (ndkVersions.length > 0) {
      ndkDir = path.join(sdkRoot, "ndk", ndkVersions[0]);
    }
  }
  if (!ndkDir || !fs.existsSync(ndkDir)) {
    throw new Error(`Android NDK not found under ${path.join(sdkRoot, "ndk")}`);
  }

  const buildToolsRoot = path.join(sdkRoot, "build-tools");
  const buildToolsVersions = listSubdirsDescending(buildToolsRoot);
  let buildToolsDir = "";
  const rejected = [];
  for (const ver of buildToolsVersions) {
    const dir = path.join(buildToolsRoot, ver);
    const missing = REQUIRED_BUILD_TOOLS.filter((tool) => !resolveToolBinary(dir, tool));
    if (missing.length === 0) {
      buildToolsDir = dir;
      break;
    }
    rejected.push(`${ver} (missing: ${missing.join(", ")})`);
  }

  if (!buildToolsDir) {
    throw new Error(
      `No usable Android build-tools found under ${buildToolsRoot}` +
        (rejected.length > 0 ? `; checked: ${rejected.join("; ")}` : ""),
    );
  }

  return { sdkRoot, ndkDir, buildToolsDir };
}

/**
 * Write resolved Android toolchain paths to GITHUB_ENV when running in GitHub Actions.
 */
export function setupAndroidEnv({ env = process.env } = {}) {
  const toolchain = resolveAndroidToolchain({ env });
  const envLines = [
    `ANDROID_HOME=${toolchain.sdkRoot}`,
    `ANDROID_SDK_ROOT=${toolchain.sdkRoot}`,
    `NDK_HOME=${toolchain.ndkDir}`,
    `ANDROID_NDK_HOME=${toolchain.ndkDir}`,
    `ANDROID_BUILD_TOOLS=${toolchain.buildToolsDir}`,
  ];
  if (env.GITHUB_ENV) {
    fs.appendFileSync(env.GITHUB_ENV, `${envLines.join("\n")}\n`, "utf8");
  }
  return toolchain;
}

/**
 * Sync adaptive round launcher XML and background color XML into the generated Android project.
 */
export function syncAndroidLauncherIcons({ rootDir = process.cwd() } = {}) {
  const resDir = path.join(rootDir, "src-tauri/gen/android/app/src/main/res");
  const launcherXml = path.join(resDir, "mipmap-anydpi-v26/ic_launcher.xml");
  const roundLauncherXml = path.join(resDir, "mipmap-anydpi-v26/ic_launcher_round.xml");
  const bgSourceXml = path.join(rootDir, "src-tauri/icons/android/values/ic_launcher_background.xml");
  const bgTargetXml = path.join(resDir, "values/ic_launcher_background.xml");

  if (!fs.existsSync(launcherXml)) {
    throw new Error(`Missing generated adaptive launcher icon XML: ${launcherXml}`);
  }
  fs.copyFileSync(launcherXml, roundLauncherXml);

  if (!fs.existsSync(bgSourceXml)) {
    throw new Error(`Missing Android launcher background XML: ${bgSourceXml}`);
  }
  fs.mkdirSync(path.dirname(bgTargetXml), { recursive: true });
  fs.copyFileSync(bgSourceXml, bgTargetXml);

  return { launcherXml, roundLauncherXml, bgTargetXml };
}

/**
 * Determine whether Android signing uses release keystore or debug fallback.
 * - All 4 secrets present -> release
 * - Partially configured secrets -> always fail fast
 * - Missing secrets on official v* tags -> fail fast (never publish debug APK)
 * - Missing secrets on non-tag manual dispatch -> debug
 */
export function resolveSigningMode({ githubRef = "", env = process.env } = {}) {
  const isTagRelease = String(githubRef || "").startsWith("refs/tags/v");
  const present = [];
  const missing = [];
  for (const key of SIGNING_ENV_KEYS) {
    const raw = env[key];
    const hasValue = key === "ANDROID_KEYSTORE_BASE64" ? Boolean(String(raw || "").trim()) : Boolean(raw);
    if (hasValue) present.push(key);
    else missing.push(key);
  }

  if (missing.length === 0) {
    return { mode: "release", isTagRelease };
  }
  if (present.length > 0) {
    throw new Error(
      `Incomplete Android release signing configuration; missing: ${missing.join(", ")}`,
    );
  }
  if (isTagRelease) {
    throw new Error(
      `Missing Android release signing secrets for official tag release (${githubRef}); refusing to publish a debug APK.`,
    );
  }
  return { mode: "debug", isTagRelease };
}

/**
 * Validate src-tauri/gen/android/app/tauri.properties generated by `tauri android build`.
 */
export function validateTauriProperties({ propsPath, expectedVersion }) {
  if (!fs.existsSync(propsPath)) {
    const parentDir = path.dirname(propsPath);
    const siblings = fs.existsSync(parentDir) ? fs.readdirSync(parentDir).sort().join(", ") : "(missing dir)";
    throw new Error(`Missing generated ${propsPath} (directory contents: ${siblings})`);
  }

  const text = fs.readFileSync(propsPath, "utf8");
  const vcMatch = text.match(/^tauri\.android\.versionCode=(\d+)\s*$/m);
  const vnMatch = text.match(/^tauri\.android\.versionName=(.+)\s*$/m);

  const versionCode = vcMatch ? Number.parseInt(vcMatch[1], 10) : 0;
  const versionName = vnMatch ? vnMatch[1].trim() : "";

  if (!Number.isInteger(versionCode) || versionCode <= 0) {
    throw new Error(`Invalid Android versionCode in ${propsPath}:\n${text}`);
  }
  if (!versionName || versionName !== expectedVersion) {
    throw new Error(`Android versionName (${versionName || "<empty>"}) != expected (${expectedVersion})`);
  }

  return { versionCode, versionName };
}

/**
 * Parse `aapt2 dump badging <apk>` output for package name, versionCode, and versionName.
 */
export function parseAapt2Badging(output) {
  const pkgLine = String(output || "")
    .split(/\r?\n/)
    .find((line) => line.startsWith("package:"));
  if (!pkgLine) {
    throw new Error("aapt2 dump badging output missing package: header");
  }
  const nameMatch = pkgLine.match(/\bname='([^']+)'/);
  const codeMatch = pkgLine.match(/\bversionCode='(\d+)'/);
  const versionMatch = pkgLine.match(/\bversionName='([^']+)'/);
  if (!nameMatch || !codeMatch || !versionMatch) {
    throw new Error(`Failed to parse package metadata from aapt2 output: ${pkgLine}`);
  }
  return {
    packageName: nameMatch[1],
    versionCode: Number.parseInt(codeMatch[1], 10),
    versionName: versionMatch[1],
  };
}

/**
 * Validate final APK metadata directly via aapt2 dump badging.
 */
export function validateApkMetadata({
  apkPath,
  expectedVersion,
  expectedVersionCode,
  expectedPackageName = EXPECTED_ANDROID_PACKAGE,
  aapt2Path,
  exec = defaultExecCapture,
}) {
  const output = exec(aapt2Path, ["dump", "badging", apkPath]);
  const meta = parseAapt2Badging(output);
  if (expectedPackageName && meta.packageName !== expectedPackageName) {
    throw new Error(`APK packageName (${meta.packageName}) != expected (${expectedPackageName})`);
  }
  if (meta.versionName !== expectedVersion) {
    throw new Error(`APK versionName (${meta.versionName}) != expected (${expectedVersion})`);
  }
  if (!Number.isInteger(meta.versionCode) || meta.versionCode <= 0) {
    throw new Error(`Invalid APK versionCode (${meta.versionCode})`);
  }
  if (expectedVersionCode && meta.versionCode !== expectedVersionCode) {
    throw new Error(
      `APK versionCode (${meta.versionCode}) != tauri.properties versionCode (${expectedVersionCode})`,
    );
  }
  return meta;
}

/**
 * Locate the single APK emitted under Android Gradle's outputs/apk directory.
 */
export function findSingleApk(apkRootDir) {
  if (!fs.existsSync(apkRootDir)) {
    throw new Error(`Android APK output directory does not exist: ${apkRootDir}`);
  }
  const found = [];
  const walk = (dir) => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const fullPath = path.join(dir, entry.name);
      if (entry.isDirectory()) walk(fullPath);
      else if (entry.isFile() && entry.name.toLowerCase().endsWith(".apk")) found.push(fullPath);
    }
  };
  walk(apkRootDir);
  found.sort();

  if (found.length !== 1) {
    throw new Error(
      `Expected exactly 1 Android APK under ${apkRootDir}, found ${found.length}` +
        (found.length > 0 ? `:\n- ${found.join("\n- ")}` : ""),
    );
  }
  return found[0];
}

function defaultExecInherit(cmd, args, opts = {}) {
  execFileSync(cmd, args, { stdio: "inherit", ...opts });
}

function defaultExecCapture(cmd, args, opts = {}) {
  return execFileSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], ...opts });
}

function npxBin() {
  return process.platform === "win32" ? "npx.cmd" : "npx";
}

/**
 * Prepare generated Android project and adaptive icons.
 * Intentionally does NOT inspect tauri.properties because it is generated later during `tauri android build`.
 */
export function runAndroidPrepare({ rootDir = process.cwd(), exec = defaultExecInherit } = {}) {
  exec(npxBin(), ["--no-install", "tauri", "android", "init", "--ci"], { cwd: rootDir });
  exec(npxBin(), ["--no-install", "tauri", "icon", "src-tauri/icons/icon-manifest.json"], {
    cwd: rootDir,
  });
  return syncAndroidLauncherIcons({ rootDir });
}

/**
 * Build, sign (for release), verify signature, and validate version metadata on the final Android APK.
 */
export function runAndroidBuild({
  version,
  rootDir = process.cwd(),
  outDir = path.join(rootDir, "release-android"),
  githubRef = process.env.GITHUB_REF || "",
  env = process.env,
  minBytes = MIN_ANDROID_APK_BYTES,
  exec = defaultExecInherit,
  execCapture = defaultExecCapture,
}) {
  if (!version) {
    throw new Error("Missing required parameter: version");
  }

  const { mode } = resolveSigningMode({ githubRef, env });
  const buildToolsDir = env.ANDROID_BUILD_TOOLS || resolveAndroidToolchain({ env }).buildToolsDir;
  const zipalignPath = resolveToolBinary(buildToolsDir, "zipalign");
  const apksignerPath = resolveToolBinary(buildToolsDir, "apksigner");
  const aapt2Path = resolveToolBinary(buildToolsDir, "aapt2");
  if (!zipalignPath || !apksignerPath || !aapt2Path) {
    throw new Error(`Missing required build-tools binaries in ${buildToolsDir}`);
  }

  const apkOutputsDir = path.join(rootDir, "src-tauri/gen/android/app/build/outputs/apk");
  fs.rmSync(apkOutputsDir, { recursive: true, force: true });
  fs.rmSync(outDir, { recursive: true, force: true });
  fs.mkdirSync(outDir, { recursive: true });

  const buildArgs =
    mode === "release"
      ? ["--no-install", "tauri", "android", "build", "--apk", "--target", "aarch64"]
      : ["--no-install", "tauri", "android", "build", "--apk", "--debug", "--target", "aarch64"];
  exec(npxBin(), buildArgs, { cwd: rootDir, env });

  const propsPath = path.join(rootDir, "src-tauri/gen/android/app/tauri.properties");
  const propsMeta = validateTauriProperties({ propsPath, expectedVersion: version });

  const builtApk = findSingleApk(apkOutputsDir);
  const fileName =
    mode === "release"
      ? `Paperkite_${version}_aarch64-release.apk`
      : `Paperkite_${version}_aarch64-debug.apk`;
  const outputPath = path.join(outDir, fileName);

  if (mode === "release") {
    const tempDir = fs.mkdtempSync(path.join(os.tmpdir(), "paperkite-android-sign-"));
    try {
      const ksPath = path.join(tempDir, "release.jks");
      const alignedPath = path.join(tempDir, "aligned.apk");
      const cleanedBase64 = String(env.ANDROID_KEYSTORE_BASE64 || "").replace(/\s+/g, "");
      const ksBuffer = Buffer.from(cleanedBase64, "base64");
      if (ksBuffer.length === 0) {
        throw new Error("Decoded ANDROID_KEYSTORE_BASE64 is empty");
      }
      fs.writeFileSync(ksPath, ksBuffer, { mode: 0o600 });

      exec(zipalignPath, ["-p", "-f", "4", builtApk, alignedPath], { cwd: rootDir, env });
      exec(
        apksignerPath,
        [
          "sign",
          "--ks",
          ksPath,
          "--ks-pass",
          "env:ANDROID_KEYSTORE_PASSWORD",
          "--ks-key-alias",
          env.ANDROID_KEY_ALIAS,
          "--key-pass",
          "env:ANDROID_KEY_PASSWORD",
          "--out",
          outputPath,
          alignedPath,
        ],
        { cwd: rootDir, env },
      );
      exec(apksignerPath, ["verify", outputPath], { cwd: rootDir, env });
    } finally {
      fs.rmSync(tempDir, { recursive: true, force: true });
    }
  } else {
    fs.copyFileSync(builtApk, outputPath);
  }

  const size = fs.statSync(outputPath).size;
  if (size < minBytes) {
    throw new Error(`Android APK ${fileName} is unexpectedly small (${size} bytes < ${minBytes})`);
  }

  const apkMeta = validateApkMetadata({
    apkPath: outputPath,
    expectedVersion: version,
    expectedVersionCode: propsMeta.versionCode,
    aapt2Path,
    exec: execCapture,
  });

  return {
    mode,
    outputPath,
    fileName,
    size,
    versionName: apkMeta.versionName,
    versionCode: apkMeta.versionCode,
    packageName: apkMeta.packageName,
  };
}

function parseCliArgs(argv) {
  const [command, ...rest] = argv;
  const opts = { version: "", outDir: "" };
  for (let i = 0; i < rest.length; i += 1) {
    const flag = rest[i];
    if (flag === "--version") opts.version = rest[++i] || "";
    else if (flag === "--out-dir") opts.outDir = rest[++i] || "";
    else throw new Error(`Unknown CLI argument: ${flag}`);
  }
  return { command, opts };
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));
if (isDirectRun) {
  const { command, opts } = parseCliArgs(process.argv.slice(2));
  if (command === "setup-env") {
    const res = setupAndroidEnv();
    console.log("Configured Android toolchain:", JSON.stringify(res));
  } else if (command === "prepare") {
    const res = runAndroidPrepare();
    console.log("Prepared Android project & adaptive icons:", JSON.stringify(res));
  } else if (command === "build") {
    const res = runAndroidBuild({
      version: opts.version,
      ...(opts.outDir ? { outDir: path.resolve(opts.outDir) } : {}),
    });
    console.log(
      `Built Android ${res.mode} APK: ${res.outputPath} ` +
        `(${(res.size / (1024 * 1024)).toFixed(2)} MiB, versionName=${res.versionName}, versionCode=${res.versionCode})`,
    );
  } else {
    throw new Error(`Unknown android-release command: "${command || ""}". Expected setup-env | prepare | build`);
  }
}
