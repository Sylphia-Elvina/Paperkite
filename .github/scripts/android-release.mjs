import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const MIN_ANDROID_APK_BYTES = 1024 * 1024; // 1 MiB sanity threshold
export const EXPECTED_ANDROID_PACKAGE = "io.paperkite.app";
export const REQUIRED_BUILD_TOOLS = ["zipalign", "apksigner", "aapt2"];
export const REQUIRED_ANDROID_PLUGINS = ["keystore", "transfer", "ime", "nav"];
export const SIGNING_ENV_KEYS = [
  "ANDROID_KEYSTORE_BASE64",
  "ANDROID_KEYSTORE_PASSWORD",
  "ANDROID_KEY_ALIAS",
  "ANDROID_KEY_PASSWORD",
];
export const DEFAULT_UNSIGNED_DIR_NAME = "release-android-unsigned";
const BUILD_META_FILENAME = "build-meta.json";

/**
 * Return a copy of `env` with all Android signing secret keys stripped out.
 * Used for untrusted build tools (Gradle/Cargo/Tauri) and non-signing SDK tools.
 */
export function stripSigningEnv(env = process.env) {
  const clean = { ...env };
  for (const key of SIGNING_ENV_KEYS) {
    delete clean[key];
  }
  return clean;
}

/**
 * Return minimal environment for `apksigner sign`: strips ANDROID_KEYSTORE_BASE64 and
 * ANDROID_KEY_ALIAS, passing only the password env vars referenced via `env:...`.
 */
export function buildSigningSubprocessEnv(env = process.env) {
  const clean = stripSigningEnv(env);
  if (env.ANDROID_KEYSTORE_PASSWORD) {
    clean.ANDROID_KEYSTORE_PASSWORD = env.ANDROID_KEYSTORE_PASSWORD;
  }
  if (env.ANDROID_KEY_PASSWORD) {
    clean.ANDROID_KEY_PASSWORD = env.ANDROID_KEY_PASSWORD;
  }
  return clean;
}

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
 * Resolve Android SDK, NDK, and Build-Tools containing all required binaries.
 * Supports optional prefix pinning via PAPERKITE_ANDROID_NDK_PREFIX and
 * PAPERKITE_ANDROID_BUILD_TOOLS_PREFIX so CI never silently drifts across major versions.
 */
export function resolveAndroidToolchain({ env = process.env } = {}) {
  const sdkRoot = env.ANDROID_HOME || env.ANDROID_SDK_ROOT || "/usr/local/lib/android/sdk";
  if (!fs.existsSync(sdkRoot)) {
    throw new Error(`Android SDK root does not exist: ${sdkRoot}`);
  }

  const ndkPrefix = String(env.PAPERKITE_ANDROID_NDK_PREFIX || "").trim();
  const buildToolsPrefix = String(env.PAPERKITE_ANDROID_BUILD_TOOLS_PREFIX || "").trim();

  let ndkDir = "";
  const ndkRoot = path.join(sdkRoot, "ndk");
  const allNdkVersions = listSubdirsDescending(ndkRoot);
  if (ndkPrefix) {
    const matched = allNdkVersions.find((ver) => ver.startsWith(ndkPrefix));
    if (!matched) {
      throw new Error(
        `No Android NDK matching pinned prefix "${ndkPrefix}" under ${ndkRoot}` +
          (allNdkVersions.length > 0 ? `; available: ${allNdkVersions.join(", ")}` : ""),
      );
    }
    ndkDir = path.join(ndkRoot, matched);
  } else {
    for (const candidate of [env.ANDROID_NDK_LATEST_HOME, env.ANDROID_NDK_HOME, env.NDK_HOME]) {
      if (candidate && fs.existsSync(candidate)) {
        ndkDir = candidate;
        break;
      }
    }
    if (!ndkDir && allNdkVersions.length > 0) {
      ndkDir = path.join(ndkRoot, allNdkVersions[0]);
    }
  }
  if (!ndkDir || !fs.existsSync(ndkDir)) {
    throw new Error(`Android NDK not found under ${ndkRoot}`);
  }

  const buildToolsRoot = path.join(sdkRoot, "build-tools");
  const allBuildToolsVersions = listSubdirsDescending(buildToolsRoot);
  const candidateBuildTools = buildToolsPrefix
    ? allBuildToolsVersions.filter((ver) => ver.startsWith(buildToolsPrefix))
    : allBuildToolsVersions;

  if (buildToolsPrefix && candidateBuildTools.length === 0) {
    throw new Error(
      `No Android build-tools matching pinned prefix "${buildToolsPrefix}" under ${buildToolsRoot}` +
        (allBuildToolsVersions.length > 0
          ? `; available: ${allBuildToolsVersions.join(", ")}`
          : ""),
    );
  }

  let buildToolsDir = "";
  const rejected = [];
  for (const ver of candidateBuildTools) {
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

function stripGradleComments(source) {
  return String(source || "")
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/(^|\s)\/\/.*$/gm, "$1");
}

/**
 * Parse Gradle settings files under src-tauri/gen/android to discover Paperkite plugin
 * subprojects and map all required plugins to their `:project:testDebugUnitTest` tasks.
 */
export function discoverPluginTestTasks({
  androidDir,
  requiredPlugins = REQUIRED_ANDROID_PLUGINS,
}) {
  const candidateFiles = ["settings.gradle", "settings.gradle.kts", "tauri.settings.gradle"]
    .map((name) => path.join(androidDir, name))
    .filter((filePath) => fs.existsSync(filePath));

  if (candidateFiles.length === 0) {
    throw new Error(`No Gradle settings file found under ${androidDir}`);
  }

  const included = new Set();
  const includeStmtRegex = /\binclude\s*(?:\(([^)]*)\)|([^\r\n;]+))/g;
  for (const filePath of candidateFiles) {
    const cleaned = stripGradleComments(fs.readFileSync(filePath, "utf8"));
    for (const match of cleaned.matchAll(includeStmtRegex)) {
      const argList = match[1] ?? match[2] ?? "";
      for (const quoted of argList.matchAll(/['"]([^'"]+)['"]/g)) {
        const name = quoted[1].trim().replace(/^:+/, "");
        if (name && /paperkite/i.test(name)) {
          included.add(name);
        }
      }
    }
  }

  const discovered = [...included].sort();
  const tasks = [];
  for (const pluginKey of requiredPlugins) {
    const matches = discovered.filter((name) =>
      name.toLowerCase().split(/[-_]/).includes(pluginKey.toLowerCase()),
    );
    if (matches.length === 0) {
      throw new Error(
        `Missing required Android plugin "${pluginKey}" in Gradle settings under ${androidDir}` +
          (discovered.length > 0 ? `; discovered: ${discovered.join(", ")}` : "; discovered: none"),
      );
    }
    if (matches.length > 1) {
      throw new Error(
        `Ambiguous Android plugin "${pluginKey}" in Gradle settings under ${androidDir}: ${matches.join(", ")}`,
      );
    }
    tasks.push(`:${matches[0]}:testDebugUnitTest`);
  }

  return tasks;
}

/**
 * Run JVM unit tests (`testDebugUnitTest`) for all 4 Paperkite Android plugins
 * with signing secrets stripped from the Gradle environment.
 */
export function runAndroidPluginTests({
  rootDir = process.cwd(),
  env = process.env,
  exec = defaultExecInherit,
} = {}) {
  const androidDir = path.join(rootDir, "src-tauri/gen/android");
  const gradlewName = process.platform === "win32" ? "gradlew.bat" : "gradlew";
  const gradlewPath = path.join(androidDir, gradlewName);
  if (!fs.existsSync(gradlewPath)) {
    throw new Error(`Missing Gradle wrapper: ${gradlewPath}`);
  }

  const tasks = discoverPluginTestTasks({ androidDir });
  exec(gradlewPath, [...tasks, "--no-daemon", "--stacktrace"], {
    cwd: androidDir,
    env: stripSigningEnv(env),
  });

  return { androidDir, gradlewPath, tasks };
}

/**
 * Stage 1 (isolated, zero signing secrets): build unsigned Android APK and verify tauri.properties.
 */
export function runAndroidBuildUnsigned({
  version,
  rootDir = process.cwd(),
  unsignedDir = path.join(rootDir, DEFAULT_UNSIGNED_DIR_NAME),
  mode = "release",
  env = process.env,
  exec = defaultExecInherit,
}) {
  if (!version) {
    throw new Error("Missing required parameter: version");
  }
  if (mode !== "release" && mode !== "debug") {
    throw new Error(`Invalid Android build mode: "${mode}". Expected release | debug`);
  }

  const cleanEnv = stripSigningEnv(env);
  const apkOutputsDir = path.join(rootDir, "src-tauri/gen/android/app/build/outputs/apk");
  fs.rmSync(apkOutputsDir, { recursive: true, force: true });
  fs.rmSync(unsignedDir, { recursive: true, force: true });
  fs.mkdirSync(unsignedDir, { recursive: true });

  const buildArgs =
    mode === "release"
      ? ["--no-install", "tauri", "android", "build", "--apk", "--target", "aarch64"]
      : ["--no-install", "tauri", "android", "build", "--apk", "--debug", "--target", "aarch64"];
  exec(npxBin(), buildArgs, { cwd: rootDir, env: cleanEnv });

  const propsPath = path.join(rootDir, "src-tauri/gen/android/app/tauri.properties");
  const propsMeta = validateTauriProperties({ propsPath, expectedVersion: version });

  const builtApk = findSingleApk(apkOutputsDir);
  const unsignedApkPath = path.join(unsignedDir, "unsigned.apk");
  fs.copyFileSync(builtApk, unsignedApkPath);

  const meta = {
    version,
    versionCode: propsMeta.versionCode,
    mode,
    apkFile: "unsigned.apk",
  };
  const metaPath = path.join(unsignedDir, BUILD_META_FILENAME);
  fs.writeFileSync(metaPath, `${JSON.stringify(meta, null, 2)}\n`, "utf8");

  return {
    mode,
    version,
    versionCode: propsMeta.versionCode,
    unsignedApkPath,
    metaPath,
  };
}

/**
 * Stage 2 (isolated signing step): align, sign with minimal secret env, verify signature,
 * and validate final APK metadata via aapt2.
 */
export function runAndroidSign({
  version,
  rootDir = process.cwd(),
  unsignedDir = path.join(rootDir, DEFAULT_UNSIGNED_DIR_NAME),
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

  const metaPath = path.join(unsignedDir, BUILD_META_FILENAME);
  if (!fs.existsSync(metaPath)) {
    throw new Error(`Missing unsigned build metadata: ${metaPath}`);
  }
  const meta = JSON.parse(fs.readFileSync(metaPath, "utf8"));
  if (meta.version !== version) {
    throw new Error(
      `Unsigned APK metadata version (${meta.version}) != requested version (${version})`,
    );
  }
  const unsignedApkPath = path.join(unsignedDir, meta.apkFile || "unsigned.apk");
  if (!fs.existsSync(unsignedApkPath)) {
    throw new Error(`Missing unsigned Android APK: ${unsignedApkPath}`);
  }

  const { mode } = resolveSigningMode({ githubRef, env });
  if (meta.mode === "release" && mode !== "release") {
    throw new Error(
      "Unsigned release APK cannot be finalized without Android release signing secrets.",
    );
  }

  const cleanEnv = stripSigningEnv(env);
  const buildToolsDir =
    cleanEnv.ANDROID_BUILD_TOOLS || resolveAndroidToolchain({ env: cleanEnv }).buildToolsDir;
  const zipalignPath = resolveToolBinary(buildToolsDir, "zipalign");
  const apksignerPath = resolveToolBinary(buildToolsDir, "apksigner");
  const aapt2Path = resolveToolBinary(buildToolsDir, "aapt2");
  if (!zipalignPath || !apksignerPath || !aapt2Path) {
    throw new Error(`Missing required build-tools binaries in ${buildToolsDir}`);
  }

  fs.rmSync(outDir, { recursive: true, force: true });
  fs.mkdirSync(outDir, { recursive: true });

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

      exec(zipalignPath, ["-p", "-f", "4", unsignedApkPath, alignedPath], {
        cwd: rootDir,
        env: cleanEnv,
      });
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
        { cwd: rootDir, env: buildSigningSubprocessEnv(env) },
      );
      exec(apksignerPath, ["verify", outputPath], { cwd: rootDir, env: cleanEnv });
    } finally {
      fs.rmSync(tempDir, { recursive: true, force: true });
    }
  } else {
    fs.copyFileSync(unsignedApkPath, outputPath);
  }

  const size = fs.statSync(outputPath).size;
  if (size < minBytes) {
    throw new Error(`Android APK ${fileName} is unexpectedly small (${size} bytes < ${minBytes})`);
  }

  const apkMeta = validateApkMetadata({
    apkPath: outputPath,
    expectedVersion: version,
    expectedVersionCode: meta.versionCode,
    aapt2Path,
    exec: (cmd, args) => execCapture(cmd, args, { env: cleanEnv }),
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

/**
 * Combined local entry point: internally isolates build and sign subprocess environments.
 */
export function runAndroidBuild({
  version,
  rootDir = process.cwd(),
  unsignedDir = path.join(rootDir, DEFAULT_UNSIGNED_DIR_NAME),
  outDir = path.join(rootDir, "release-android"),
  githubRef = process.env.GITHUB_REF || "",
  env = process.env,
  minBytes = MIN_ANDROID_APK_BYTES,
  exec = defaultExecInherit,
  execCapture = defaultExecCapture,
}) {
  const { mode } = resolveSigningMode({ githubRef, env });
  runAndroidBuildUnsigned({ version, rootDir, unsignedDir, mode, env, exec });
  return runAndroidSign({
    version,
    rootDir,
    unsignedDir,
    outDir,
    githubRef,
    env,
    minBytes,
    exec,
    execCapture,
  });
}

function parseCliArgs(argv) {
  const [command, ...rest] = argv;
  const opts = { version: "", outDir: "", unsignedDir: "", mode: "release" };
  for (let i = 0; i < rest.length; i += 1) {
    const flag = rest[i];
    if (flag === "--version") opts.version = rest[++i] || "";
    else if (flag === "--out-dir") opts.outDir = rest[++i] || "";
    else if (flag === "--unsigned-dir") opts.unsignedDir = rest[++i] || "";
    else if (flag === "--mode") opts.mode = rest[++i] || "release";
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
  } else if (command === "test-plugins") {
    const res = runAndroidPluginTests();
    console.log("Passed Android plugin JVM unit tests:", JSON.stringify(res.tasks));
  } else if (command === "build-unsigned") {
    const res = runAndroidBuildUnsigned({
      version: opts.version,
      mode: opts.mode,
      ...(opts.unsignedDir ? { unsignedDir: path.resolve(opts.unsignedDir) } : {}),
    });
    console.log(
      `Built unsigned Android ${res.mode} APK: ${res.unsignedApkPath} (version=${res.version}, versionCode=${res.versionCode})`,
    );
  } else if (command === "sign") {
    const res = runAndroidSign({
      version: opts.version,
      ...(opts.unsignedDir ? { unsignedDir: path.resolve(opts.unsignedDir) } : {}),
      ...(opts.outDir ? { outDir: path.resolve(opts.outDir) } : {}),
    });
    console.log(
      `Signed Android ${res.mode} APK: ${res.outputPath} ` +
        `(${(res.size / (1024 * 1024)).toFixed(2)} MiB, versionName=${res.versionName}, versionCode=${res.versionCode})`,
    );
  } else if (command === "build") {
    const res = runAndroidBuild({
      version: opts.version,
      ...(opts.unsignedDir ? { unsignedDir: path.resolve(opts.unsignedDir) } : {}),
      ...(opts.outDir ? { outDir: path.resolve(opts.outDir) } : {}),
    });
    console.log(
      `Built Android ${res.mode} APK: ${res.outputPath} ` +
        `(${(res.size / (1024 * 1024)).toFixed(2)} MiB, versionName=${res.versionName}, versionCode=${res.versionCode})`,
    );
  } else {
    throw new Error(
      `Unknown android-release command: "${command || ""}". Expected setup-env | prepare | test-plugins | build-unsigned | sign | build`,
    );
  }
}
