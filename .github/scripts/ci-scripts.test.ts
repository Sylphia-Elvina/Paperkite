import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
  buildSigningSubprocessEnv,
  compareVersionDirs,
  discoverPluginTestTasks,
  findSingleApk,
  parseAapt2Badging,
  resolveAndroidToolchain,
  resolveSigningMode,
  runAndroidBuild,
  runAndroidBuildUnsigned,
  runAndroidPluginTests,
  runAndroidPrepare,
  runAndroidSign,
  setupAndroidEnv,
  stripSigningEnv,
  syncAndroidLauncherIcons,
  validateApkMetadata,
  validateTauriProperties,
} from "./android-release.mjs";
import { bumpWorkspaceVersion, resolveTargetVersion } from "./bump-version.mjs";
import { collectWindowsInstaller } from "./collect-windows.mjs";
import {
  buildReleaseCommands,
  checkReleaseExists,
  collectAndValidateAssets,
  generateSha256SumsFile,
  parseAnnotatedTagNotes,
  publishRelease,
} from "./publish-release.mjs";
import {
  extractCargoPackageVersion,
  scanHardcodedFallbackVersions,
  verifyWorkspaceVersions,
} from "./verify-version.mjs";

const REPO_ROOT = path.resolve(__dirname, "../..");

function createFixtureWorkspace(version = "1.2.3") {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-ver-test-"));
  fs.mkdirSync(path.join(dir, "src-tauri"), { recursive: true });
  fs.mkdirSync(path.join(dir, "src/api"), { recursive: true });
  fs.mkdirSync(path.join(dir, "src/components/lobby/settings"), { recursive: true });

  fs.writeFileSync(
    path.join(dir, "src-tauri/Cargo.toml"),
    `[package]\nname = "paperkite"\nversion = "${version}"\n\n[dependencies]\nserde = { version = "1" }\n`,
  );
  fs.writeFileSync(
    path.join(dir, "src-tauri/Cargo.lock"),
    `[[package]]\nname = "other"\nversion = "0.1.0"\n\n[[package]]\nname = "paperkite"\nversion = "${version}"\n`,
  );
  fs.writeFileSync(path.join(dir, "package.json"), JSON.stringify({ name: "paperkite", version }));
  fs.writeFileSync(
    path.join(dir, "package-lock.json"),
    JSON.stringify({ name: "paperkite", version, packages: { "": { name: "paperkite", version } } }),
  );
  fs.writeFileSync(
    path.join(dir, "src-tauri/tauri.conf.json"),
    JSON.stringify({ productName: "纸鸢", version }),
  );
  fs.writeFileSync(path.join(dir, "src/api/tauri.ts"), `const fallback = { version: __APP_VERSION__ };`);
  fs.writeFileSync(
    path.join(dir, "src/components/lobby/settings/SettingsAboutPage.vue"),
    `<script setup>const FALLBACK_APP_VERSION = __APP_VERSION__;</script><template>{{ props.appInfo?.version ?? FALLBACK_APP_VERSION }}</template>`,
  );
  return dir;
}

function createMockSdk(rootDir) {
  const sdkRoot = path.join(rootDir, "android-sdk");
  fs.mkdirSync(path.join(sdkRoot, "ndk/28.0.12433566"), { recursive: true });
  fs.mkdirSync(path.join(sdkRoot, "ndk/30.0.16248370"), { recursive: true });
  fs.mkdirSync(path.join(sdkRoot, "ndk/30.0.16248370-rc1"), { recursive: true });

  // Incomplete newer build-tools should be skipped in favor of complete stable directory
  const incompleteBt = path.join(sdkRoot, "build-tools/38.0.0-rc1");
  fs.mkdirSync(incompleteBt, { recursive: true });
  fs.writeFileSync(path.join(incompleteBt, "zipalign"), "");

  const stableBt = path.join(sdkRoot, "build-tools/37.0.0");
  fs.mkdirSync(stableBt, { recursive: true });
  for (const bin of ["zipalign", "apksigner", "aapt2"]) {
    fs.writeFileSync(path.join(stableBt, bin), "");
    if (process.platform === "win32") {
      fs.writeFileSync(path.join(stableBt, `${bin}.exe`), "");
    }
  }
  return { sdkRoot, stableBt, latestNdk: path.join(sdkRoot, "ndk/30.0.16248370") };
}

describe("verify-version CI script", () => {
  it("extracts version strictly from [package] section of Cargo.toml", () => {
    const toml = [
      "[workspace]",
      'version = "9.9.9"',
      "[package]",
      'name = "paperkite"',
      'version = "1.2.3" # inline comment',
      "[dependencies]",
      'version = "8.8.8"',
    ].join("\n");
    expect(extractCargoPackageVersion(toml)).toBe("1.2.3");
  });

  it("validates current workspace versions strictly", () => {
    const res = verifyWorkspaceVersions({ rootDir: REPO_ROOT, githubRef: "" });
    expect(res.version).toMatch(/^\d+\.\d+\.\d+/);
  });

  it("passes when all version sources and git tag match", () => {
    const dir = createFixtureWorkspace("2.0.1");
    try {
      expect(verifyWorkspaceVersions({ rootDir: dir, githubRef: "refs/tags/v2.0.1" })).toEqual({
        version: "2.0.1",
      });
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("rejects mismatched lockfiles, hardcoded frontend versions in nested components, or tag mismatch", () => {
    const dir = createFixtureWorkspace("2.0.1");
    try {
      fs.writeFileSync(
        path.join(dir, "src-tauri/Cargo.lock"),
        `[[package]]\nname = "paperkite"\nversion = "2.0.0"\n`,
      );
      fs.writeFileSync(path.join(dir, "src/api/tauri.ts"), `const fallback = { version: "2.0.1" };`);
      fs.writeFileSync(
        path.join(dir, "src/components/lobby/settings/SettingsAboutPage.vue"),
        `<script setup>const FALLBACK_APP_VERSION = "2.0.1";</script>`,
      );
      expect(scanHardcodedFallbackVersions(dir)).toHaveLength(2);
      expect(() => verifyWorkspaceVersions({ rootDir: dir, githubRef: "refs/tags/v2.0.2" })).toThrow(
        /Cargo\.lock[\s\S]*src\/api\/tauri\.ts[\s\S]*SettingsAboutPage\.vue[\s\S]*Git tag/,
      );
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("rejects missing lockfiles or missing tauri.conf.json version by default", () => {
    const dir = createFixtureWorkspace("2.0.1");
    try {
      fs.rmSync(path.join(dir, "package-lock.json"));
      fs.writeFileSync(
        path.join(dir, "src-tauri/tauri.conf.json"),
        JSON.stringify({ productName: "纸鸢" }),
      );
      expect(() => verifyWorkspaceVersions({ rootDir: dir, githubRef: "" })).toThrow(
        /package-lock\.json[\s\S]*tauri\.conf\.json missing required "version"/,
      );
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe("bump-version CI script", () => {
  it("resolves patch/minor/major keywords and explicit SemVer strings", () => {
    expect(resolveTargetVersion("1.1.2", "patch")).toBe("1.1.3");
    expect(resolveTargetVersion("1.1.2", "minor")).toBe("1.2.0");
    expect(resolveTargetVersion("1.1.2", "major")).toBe("2.0.0");
    expect(resolveTargetVersion("1.1.2", "v1.4.0-beta.1")).toBe("1.4.0-beta.1");
    expect(() => resolveTargetVersion("1.1.2", "not-a-version")).toThrow(/Invalid SemVer/);
  });

  it("synchronizes all 5 version files atomically, preserves Cargo dependencies, and passes verify", () => {
    const dir = createFixtureWorkspace("1.1.2");
    try {
      const dry = bumpWorkspaceVersion({ rootDir: dir, target: "patch", dryRun: true });
      expect(dry.toVersion).toBe("1.1.3");
      expect(dry.updatedFiles).toHaveLength(5);
      // Dry run must leave disk untouched
      expect(verifyWorkspaceVersions({ rootDir: dir, githubRef: "" }).version).toBe("1.1.2");

      const res = bumpWorkspaceVersion({ rootDir: dir, target: "patch" });
      expect(res.fromVersion).toBe("1.1.2");
      expect(res.toVersion).toBe("1.1.3");
      expect(res.updatedFiles).toEqual([
        "package.json",
        "package-lock.json",
        "src-tauri/Cargo.toml",
        "src-tauri/Cargo.lock",
        "src-tauri/tauri.conf.json",
      ]);

      expect(verifyWorkspaceVersions({ rootDir: dir, githubRef: "refs/tags/v1.1.3" })).toEqual({
        version: "1.1.3",
      });
      const cargoToml = fs.readFileSync(path.join(dir, "src-tauri/Cargo.toml"), "utf8");
      expect(cargoToml).toContain('serde = { version = "1" }');
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe("collect-windows CI script", () => {
  it("collects and canonically renames the single NSIS installer", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-win-"));
    try {
      const nsisDir = path.join(dir, "nsis");
      const outDir = path.join(dir, "release-windows");
      fs.mkdirSync(nsisDir, { recursive: true });
      fs.writeFileSync(path.join(nsisDir, "纸鸢_1.1.2_x64-setup.exe"), Buffer.alloc(4096));

      const res = collectWindowsInstaller({ version: "1.1.2", nsisDir, outDir, minBytes: 1024 });
      expect(res.fileName).toBe("Paperkite_1.1.2_x64-setup.exe");
      expect(fs.existsSync(res.outputPath)).toBe(true);
      expect(fs.statSync(res.outputPath).size).toBe(4096);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("rejects missing, multiple, or unexpectedly small NSIS installers", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-win-err-"));
    try {
      const nsisDir = path.join(dir, "nsis");
      const outDir = path.join(dir, "release-windows");
      fs.mkdirSync(nsisDir, { recursive: true });

      expect(() => collectWindowsInstaller({ version: "1.1.2", nsisDir, outDir })).toThrow(/found 0/);

      fs.writeFileSync(path.join(nsisDir, "a.exe"), Buffer.alloc(128));
      expect(() => collectWindowsInstaller({ version: "1.1.2", nsisDir, outDir })).toThrow(/unexpectedly small/);

      fs.writeFileSync(path.join(nsisDir, "b.exe"), Buffer.alloc(2048));
      expect(() =>
        collectWindowsInstaller({ version: "1.1.2", nsisDir, outDir, minBytes: 1024 }),
      ).toThrow(/found 2/);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe("android-release CI script", () => {
  it("sorts stable Android SDK version directories ahead of prereleases", () => {
    expect(compareVersionDirs("37.0.0", "37.0.0-rc1")).toBeGreaterThan(0);
    expect(compareVersionDirs("37.0.0", "36.1.0")).toBeGreaterThan(0);
    expect(compareVersionDirs("30.0.16248370", "28.0.12433566")).toBeGreaterThan(0);
  });

  it("resolves latest stable NDK and complete build-tools and writes GITHUB_ENV", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-sdk-"));
    try {
      const { sdkRoot, stableBt, latestNdk } = createMockSdk(dir);
      const ghEnv = path.join(dir, "github_env");
      const res = setupAndroidEnv({
        env: { ANDROID_HOME: sdkRoot, GITHUB_ENV: ghEnv },
      });
      expect(res).toEqual({ sdkRoot, ndkDir: latestNdk, buildToolsDir: stableBt });
      const written = fs.readFileSync(ghEnv, "utf8");
      expect(written).toContain(`ANDROID_BUILD_TOOLS=${stableBt}`);
      expect(written).toContain(`NDK_HOME=${latestNdk}`);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("fails clearly when no build-tools contains all required binaries", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-sdk-bad-"));
    try {
      const sdkRoot = path.join(dir, "sdk");
      fs.mkdirSync(path.join(sdkRoot, "ndk/30.0.0"), { recursive: true });
      fs.mkdirSync(path.join(sdkRoot, "build-tools/37.0.0"), { recursive: true });
      expect(() => resolveAndroidToolchain({ env: { ANDROID_HOME: sdkRoot } })).toThrow(
        /missing: zipalign, apksigner, aapt2/,
      );
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("supports pinned NDK and build-tools prefixes and rejects missing pinned versions", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-sdk-pin-"));
    try {
      const { sdkRoot, stableBt } = createMockSdk(dir);
      const pinned = resolveAndroidToolchain({
        env: {
          ANDROID_HOME: sdkRoot,
          PAPERKITE_ANDROID_NDK_PREFIX: "28.",
          PAPERKITE_ANDROID_BUILD_TOOLS_PREFIX: "37.",
        },
      });
      expect(pinned.ndkDir).toBe(path.join(sdkRoot, "ndk/28.0.12433566"));
      expect(pinned.buildToolsDir).toBe(stableBt);

      expect(() =>
        resolveAndroidToolchain({
          env: { ANDROID_HOME: sdkRoot, PAPERKITE_ANDROID_NDK_PREFIX: "99." },
        }),
      ).toThrow(/pinned prefix "99\."/);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("strips signing secrets from build/verify subprocess envs and minimizes apksigner sign env", () => {
    const full = {
      PATH: "/usr/bin",
      ANDROID_KEYSTORE_BASE64: "secret-b64",
      ANDROID_KEYSTORE_PASSWORD: "secret-ks-pass",
      ANDROID_KEY_ALIAS: "paperkite",
      ANDROID_KEY_PASSWORD: "secret-key-pass",
    };
    const clean = stripSigningEnv(full);
    expect(clean.PATH).toBe("/usr/bin");
    expect(clean.ANDROID_KEYSTORE_BASE64).toBeUndefined();
    expect(clean.ANDROID_KEYSTORE_PASSWORD).toBeUndefined();
    expect(clean.ANDROID_KEY_ALIAS).toBeUndefined();
    expect(clean.ANDROID_KEY_PASSWORD).toBeUndefined();

    const signEnv = buildSigningSubprocessEnv(full);
    expect(signEnv.ANDROID_KEYSTORE_BASE64).toBeUndefined();
    expect(signEnv.ANDROID_KEY_ALIAS).toBeUndefined();
    expect(signEnv.ANDROID_KEYSTORE_PASSWORD).toBe("secret-ks-pass");
    expect(signEnv.ANDROID_KEY_PASSWORD).toBe("secret-key-pass");
  });

  it("enforces strict signing mode rules for tag releases, partial configs, and debug dispatches", () => {
    const fullSecrets = {
      ANDROID_KEYSTORE_BASE64: "YWJj",
      ANDROID_KEYSTORE_PASSWORD: "pass",
      ANDROID_KEY_ALIAS: "paperkite",
      ANDROID_KEY_PASSWORD: "keypass",
    };

    expect(resolveSigningMode({ githubRef: "refs/tags/v1.1.2", env: fullSecrets })).toEqual({
      mode: "release",
      isTagRelease: true,
    });
    expect(resolveSigningMode({ githubRef: "refs/heads/main", env: {} })).toEqual({
      mode: "debug",
      isTagRelease: false,
    });
    expect(() => resolveSigningMode({ githubRef: "refs/tags/v1.1.2", env: {} })).toThrow(
      /Missing Android release signing secrets/,
    );
    expect(() =>
      resolveSigningMode({
        githubRef: "refs/heads/main",
        env: { ANDROID_KEYSTORE_BASE64: "YWJj", ANDROID_KEY_ALIAS: "paperkite" },
      }),
    ).toThrow(/Incomplete Android release signing configuration.*ANDROID_KEYSTORE_PASSWORD/);
  });

  it("prepares Android project and icons without requiring tauri.properties yet", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-android-prep-"));
    try {
      fs.mkdirSync(path.join(dir, "src-tauri/icons/android/values"), { recursive: true });
      fs.writeFileSync(
        path.join(dir, "src-tauri/icons/android/values/ic_launcher_background.xml"),
        "<resources><color name=\"ic_launcher_background\">#FCF8F1</color></resources>",
      );

      const calls: string[][] = [];
      const res = runAndroidPrepare({
        rootDir: dir,
        exec: (_cmd, args) => {
          calls.push(args);
          if (args.includes("init")) {
            const mipmapDir = path.join(dir, "src-tauri/gen/android/app/src/main/res/mipmap-anydpi-v26");
            fs.mkdirSync(mipmapDir, { recursive: true });
            fs.writeFileSync(path.join(mipmapDir, "ic_launcher.xml"), "<adaptive-icon/>");
          }
        },
      });

      expect(calls).toEqual([
        ["--no-install", "tauri", "android", "init", "--ci"],
        ["--no-install", "tauri", "icon", "src-tauri/icons/icon-manifest.json"],
      ]);
      expect(fs.existsSync(res.roundLauncherXml)).toBe(true);
      expect(fs.existsSync(res.bgTargetXml)).toBe(true);
      expect(fs.existsSync(path.join(dir, "src-tauri/gen/android/app/tauri.properties"))).toBe(false);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("syncs launcher icons and fails fast when adaptive launcher XML is missing", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-icons-missing-"));
    try {
      expect(() => syncAndroidLauncherIcons({ rootDir: dir })).toThrow(/ic_launcher\.xml/);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("discovers all 4 Paperkite plugin unit test tasks from Gradle settings", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-gradle-plugins-"));
    try {
      const androidDir = path.join(dir, "src-tauri/gen/android");
      fs.mkdirSync(androidDir, { recursive: true });
      fs.writeFileSync(
        path.join(androidDir, "settings.gradle"),
        [
          "include ':app'",
          "// include ':tauri-plugin-paperkite-ignored'",
          "/* include ':tauri-plugin-paperkite-commented' */",
          "apply from: 'tauri.settings.gradle'",
        ].join("\n"),
      );
      fs.writeFileSync(
        path.join(androidDir, "tauri.settings.gradle"),
        [
          "include ':tauri-android'",
          "include ':tauri-plugin-paperkite-keystore'",
          'include(":tauri-plugin-paperkite-android-transfer", ":tauri-plugin-paperkite-android-ime")',
          "include ':tauri-plugin-paperkite-android-nav'",
        ].join("\n"),
      );

      expect(discoverPluginTestTasks({ androidDir })).toEqual([
        ":tauri-plugin-paperkite-keystore:testDebugUnitTest",
        ":tauri-plugin-paperkite-android-transfer:testDebugUnitTest",
        ":tauri-plugin-paperkite-android-ime:testDebugUnitTest",
        ":tauri-plugin-paperkite-android-nav:testDebugUnitTest",
      ]);

      const gradlewName = process.platform === "win32" ? "gradlew.bat" : "gradlew";
      fs.writeFileSync(path.join(androidDir, gradlewName), "");
      let capturedArgs: string[] = [];
      let capturedEnv: Record<string, string | undefined> = {};
      runAndroidPluginTests({
        rootDir: dir,
        env: { PATH: "/usr/bin", ANDROID_KEYSTORE_BASE64: "secret" },
        exec: (_cmd, args, opts) => {
          capturedArgs = args;
          capturedEnv = opts?.env || {};
        },
      });
      expect(capturedArgs).toEqual([
        ":tauri-plugin-paperkite-keystore:testDebugUnitTest",
        ":tauri-plugin-paperkite-android-transfer:testDebugUnitTest",
        ":tauri-plugin-paperkite-android-ime:testDebugUnitTest",
        ":tauri-plugin-paperkite-android-nav:testDebugUnitTest",
        "--no-daemon",
        "--stacktrace",
      ]);
      expect(capturedEnv.ANDROID_KEYSTORE_BASE64).toBeUndefined();
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("fails clearly when Gradle settings or required Android plugins are missing", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-gradle-missing-"));
    try {
      const androidDir = path.join(dir, "src-tauri/gen/android");
      fs.mkdirSync(androidDir, { recursive: true });
      expect(() => discoverPluginTestTasks({ androidDir })).toThrow(/No Gradle settings file/);
      expect(() => runAndroidPluginTests({ rootDir: dir })).toThrow(/Missing Gradle wrapper/);

      fs.writeFileSync(
        path.join(androidDir, "settings.gradle"),
        "include ':tauri-plugin-paperkite-keystore'\ninclude ':tauri-plugin-paperkite-android-runtime'\n",
      );
      expect(() => discoverPluginTestTasks({ androidDir })).toThrow(/Missing required Android plugin "transfer"/);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("validates tauri.properties and aapt2 APK metadata strictly", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-props-"));
    try {
      const propsPath = path.join(dir, "tauri.properties");
      expect(() => validateTauriProperties({ propsPath, expectedVersion: "1.1.2" })).toThrow(
        /Missing generated/,
      );

      fs.writeFileSync(propsPath, "tauri.android.versionName=1.1.2\ntauri.android.versionCode=1001002\n");
      expect(validateTauriProperties({ propsPath, expectedVersion: "1.1.2" })).toEqual({
        versionName: "1.1.2",
        versionCode: 1001002,
      });
      expect(() => validateTauriProperties({ propsPath, expectedVersion: "1.1.3" })).toThrow(
        /1\.1\.2.*1\.1\.3/,
      );

      const badging = "package: name='io.paperkite.app' versionCode='1001002' versionName='1.1.2' platformBuildVersionName='15'\n";
      expect(parseAapt2Badging(badging)).toEqual({
        packageName: "io.paperkite.app",
        versionCode: 1001002,
        versionName: "1.1.2",
      });

      expect(
        validateApkMetadata({
          apkPath: "/tmp/app.apk",
          expectedVersion: "1.1.2",
          expectedVersionCode: 1001002,
          aapt2Path: "aapt2",
          exec: () => badging,
        }),
      ).toEqual({
        packageName: "io.paperkite.app",
        versionCode: 1001002,
        versionName: "1.1.2",
      });

      expect(() =>
        validateApkMetadata({
          apkPath: "/tmp/app.apk",
          expectedVersion: "1.1.2",
          expectedVersionCode: 999,
          aapt2Path: "aapt2",
          exec: () => badging,
        }),
      ).toThrow(/versionCode/);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("runs end-to-end Android release build: build -> tauri.properties -> zipalign -> apksigner -> aapt2", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-android-e2e-"));
    try {
      const { sdkRoot, stableBt } = createMockSdk(dir);
      const stepOrder: string[] = [];
      let capturedKsPath = "";

      const result = runAndroidBuild({
        version: "1.1.2",
        rootDir: dir,
        githubRef: "refs/tags/v1.1.2",
        minBytes: 1024,
        env: {
          ANDROID_HOME: sdkRoot,
          ANDROID_BUILD_TOOLS: stableBt,
          ANDROID_KEYSTORE_BASE64: Buffer.from("mock-keystore-bytes").toString("base64") + "\n",
          ANDROID_KEYSTORE_PASSWORD: "ks-pass",
          ANDROID_KEY_ALIAS: "paperkite",
          ANDROID_KEY_PASSWORD: "key-pass",
        },
        exec: (cmd, args, opts) => {
          if (args.includes("build")) {
            stepOrder.push("tauri-build");
            // Signing secrets must never leak into Gradle/Tauri build subprocess
            expect(opts?.env?.ANDROID_KEYSTORE_BASE64).toBeUndefined();
            expect(opts?.env?.ANDROID_KEYSTORE_PASSWORD).toBeUndefined();
            expect(opts?.env?.ANDROID_KEY_ALIAS).toBeUndefined();
            expect(opts?.env?.ANDROID_KEY_PASSWORD).toBeUndefined();
            // Simulate Tauri generating tauri.properties and unsigned release APK during build
            const appDir = path.join(dir, "src-tauri/gen/android/app");
            const apkDir = path.join(appDir, "build/outputs/apk/universal/release");
            fs.mkdirSync(apkDir, { recursive: true });
            fs.writeFileSync(
              path.join(appDir, "tauri.properties"),
              "tauri.android.versionName=1.1.2\ntauri.android.versionCode=1001002\n",
            );
            fs.writeFileSync(path.join(apkDir, "app-universal-release-unsigned.apk"), Buffer.alloc(4096));
            return;
          }
          if (cmd.includes("zipalign")) {
            stepOrder.push("zipalign");
            expect(opts?.env?.ANDROID_KEYSTORE_BASE64).toBeUndefined();
            expect(opts?.env?.ANDROID_KEYSTORE_PASSWORD).toBeUndefined();
            const alignedOut = args[args.length - 1];
            fs.writeFileSync(alignedOut, Buffer.alloc(4096));
            return;
          }
          if (cmd.includes("apksigner") && args[0] === "sign") {
            stepOrder.push("apksigner-sign");
            expect(opts?.env?.ANDROID_KEYSTORE_BASE64).toBeUndefined();
            expect(opts?.env?.ANDROID_KEYSTORE_PASSWORD).toBe("ks-pass");
            expect(opts?.env?.ANDROID_KEY_PASSWORD).toBe("key-pass");
            capturedKsPath = args[args.indexOf("--ks") + 1];
            expect(fs.existsSync(capturedKsPath)).toBe(true);
            const outApk = args[args.indexOf("--out") + 1];
            fs.writeFileSync(outApk, Buffer.alloc(4096));
            return;
          }
          if (cmd.includes("apksigner") && args[0] === "verify") {
            stepOrder.push("apksigner-verify");
            expect(opts?.env?.ANDROID_KEYSTORE_PASSWORD).toBeUndefined();
          }
        },
        execCapture: (cmd, args, opts) => {
          expect(cmd).toContain("aapt2");
          expect(args.slice(0, 2)).toEqual(["dump", "badging"]);
          expect(opts?.env?.ANDROID_KEYSTORE_BASE64).toBeUndefined();
          stepOrder.push("aapt2-badging");
          return "package: name='io.paperkite.app' versionCode='1001002' versionName='1.1.2'\n";
        },
      });

      expect(stepOrder).toEqual([
        "tauri-build",
        "zipalign",
        "apksigner-sign",
        "apksigner-verify",
        "aapt2-badging",
      ]);
      expect(result.mode).toBe("release");
      expect(result.fileName).toBe("Paperkite_1.1.2_aarch64-release.apk");
      expect(result.versionCode).toBe(1001002);
      expect(fs.existsSync(result.outputPath)).toBe(true);
      // Temp keystore directory must be cleaned up after signing
      expect(fs.existsSync(capturedKsPath)).toBe(false);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("rejects zero or multiple APKs in findSingleApk", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-apk-find-"));
    try {
      expect(() => findSingleApk(dir)).toThrow(/found 0/);
      fs.writeFileSync(path.join(dir, "a.apk"), "1");
      fs.writeFileSync(path.join(dir, "b.apk"), "2");
      expect(() => findSingleApk(dir)).toThrow(/found 2/);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("supports physically split build-unsigned and sign stages", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-android-split-"));
    try {
      const { sdkRoot, stableBt } = createMockSdk(dir);
      const unsigned = runAndroidBuildUnsigned({
        version: "1.3.6",
        rootDir: dir,
        env: { ANDROID_HOME: sdkRoot, ANDROID_BUILD_TOOLS: stableBt },
        exec: (_cmd, args) => {
          expect(args).toContain("build");
          const appDir = path.join(dir, "src-tauri/gen/android/app");
          const apkDir = path.join(appDir, "build/outputs/apk/universal/release");
          fs.mkdirSync(apkDir, { recursive: true });
          fs.writeFileSync(
            path.join(appDir, "tauri.properties"),
            "tauri.android.versionName=1.3.6\ntauri.android.versionCode=1003006\n",
          );
          fs.writeFileSync(path.join(apkDir, "app-universal-release-unsigned.apk"), Buffer.alloc(4096));
        },
      });
      expect(fs.existsSync(unsigned.unsignedApkPath)).toBe(true);

      const signed = runAndroidSign({
        version: "1.3.6",
        rootDir: dir,
        githubRef: "refs/tags/v1.3.6",
        minBytes: 1024,
        env: {
          ANDROID_HOME: sdkRoot,
          ANDROID_BUILD_TOOLS: stableBt,
          ANDROID_KEYSTORE_BASE64: Buffer.from("ks-data").toString("base64"),
          ANDROID_KEYSTORE_PASSWORD: "p1",
          ANDROID_KEY_ALIAS: "paperkite",
          ANDROID_KEY_PASSWORD: "p2",
        },
        exec: (cmd, args) => {
          if (cmd.includes("zipalign")) fs.writeFileSync(args[args.length - 1], Buffer.alloc(4096));
          if (cmd.includes("apksigner") && args[0] === "sign") {
            fs.writeFileSync(args[args.indexOf("--out") + 1], Buffer.alloc(4096));
          }
        },
        execCapture: () =>
          "package: name='io.paperkite.app' versionCode='1003006' versionName='1.3.6'\n",
      });
      expect(signed.fileName).toBe("Paperkite_1.3.6_aarch64-release.apk");
      expect(signed.versionCode).toBe(1003006);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe("publish-release CI script", () => {
  it("extracts annotated tag notes cleanly and strips title line & PGP signature", () => {
    const raw = [
      "Paperkite v1.1.1",
      "",
      "### 缺陷修复",
      "- 修复某问题",
      "-----BEGIN PGP SIGNATURE-----",
      "iQEzBAABCAAdFiEE...",
      "-----END PGP SIGNATURE-----",
    ].join("\n");
    expect(parseAnnotatedTagNotes(raw, "v1.1.1")).toBe("### 缺陷修复\n- 修复某问题");
    expect(parseAnnotatedTagNotes("v1.1.1\n\n仅正文", "v1.1.1")).toBe("仅正文");
    expect(parseAnnotatedTagNotes("", "v1.1.1")).toBe("");
  });

  it("validates release bundle strictly and rejects debug APK or tiny files", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-bundle-"));
    try {
      fs.writeFileSync(path.join(dir, "Paperkite_1.1.1_x64-setup.exe"), Buffer.alloc(2048));
      fs.writeFileSync(path.join(dir, "Paperkite_1.1.1_aarch64-release.apk"), Buffer.alloc(2048));

      const ok = collectAndValidateAssets(dir, "1.1.1", { minBytes: 1024 });
      expect(ok).toHaveLength(2);

      // Untrusted pre-existing SHA256SUMS.txt in bundleDir must be rejected
      fs.writeFileSync(path.join(dir, "SHA256SUMS.txt"), "deadbeef  fake.exe\n");
      expect(() => collectAndValidateAssets(dir, "1.1.1", { minBytes: 1024 })).toThrow(
        /Unexpected files/,
      );
      fs.rmSync(path.join(dir, "SHA256SUMS.txt"));

      expect(() => collectAndValidateAssets(dir, "1.1.1")).toThrow(/unexpectedly small/);

      fs.rmSync(path.join(dir, "Paperkite_1.1.1_aarch64-release.apk"));
      fs.writeFileSync(path.join(dir, "Paperkite_1.1.1_aarch64-debug.apk"), Buffer.alloc(2048));
      expect(() => collectAndValidateAssets(dir, "1.1.1", { minBytes: 1024 })).toThrow(
        /Expected 1 Android APK/,
      );
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("always injects --repo into every gh release command (works without .git)", () => {
    const createCmds = buildReleaseCommands({
      repo: "owner/repo",
      tag: "v1.1.1",
      assets: ["a.exe", "b.apk"],
      notesFile: "/tmp/notes.md",
      releaseExists: false,
    });
    expect(createCmds).toEqual([
      [
        "release",
        "create",
        "v1.1.1",
        "a.exe",
        "b.apk",
        "--repo",
        "owner/repo",
        "--title",
        "Paperkite v1.1.1",
        "--verify-tag",
        "--notes-file",
        "/tmp/notes.md",
      ],
    ]);

    const editCmds = buildReleaseCommands({
      repo: "owner/repo",
      tag: "v1.2.0-beta.1",
      assets: ["a.exe", "b.apk"],
      notesFile: "/tmp/notes.md",
      releaseExists: true,
    });
    expect(editCmds).toHaveLength(2);
    for (const cmd of editCmds) {
      expect(cmd).toContain("--repo");
      expect(cmd).toContain("owner/repo");
    }
    expect(editCmds[0]).toContain("--prerelease");
  });

  it("distinguishes 404 (not found) from auth/network failures in checkReleaseExists", () => {
    expect(
      checkReleaseExists({
        repo: "owner/repo",
        tag: "v1.1.1",
        execGh: () => {
          throw new Error("gh: Not Found (HTTP 404)");
        },
      }),
    ).toBe(false);

    expect(() =>
      checkReleaseExists({
        repo: "owner/repo",
        tag: "v1.1.1",
        execGh: () => {
          throw new Error("gh: Bad credentials (HTTP 401)");
        },
      }),
    ).toThrow(/401/);
  });

  it("executes end-to-end publishRelease flow with mocked gh and cleans temp notes", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-pub-"));
    try {
      fs.writeFileSync(path.join(dir, "Paperkite_1.1.1_x64-setup.exe"), Buffer.alloc(1024 * 1024));
      fs.writeFileSync(
        path.join(dir, "Paperkite_1.1.1_aarch64-release.apk"),
        Buffer.alloc(1024 * 1024),
      );

      const calls: string[][] = [];
      const execGh = (args: string[]) => {
        calls.push(args);
        if (args[0] === "api" && args[1].includes("/git/ref/tags/")) {
          return JSON.stringify({ object: { type: "tag", sha: "abc123" } });
        }
        if (args[0] === "api" && args[1].includes("/git/tags/abc123")) {
          return JSON.stringify({ message: "Paperkite v1.1.1\n\n### 更新\n- 新特性" });
        }
        if (args[0] === "api" && args[1].includes("/releases/tags/")) {
          throw new Error("HTTP 404 Not Found");
        }
        return "https://github.com/owner/repo/releases/tag/v1.1.1";
      };

      const result = publishRelease({
        repo: "owner/repo",
        tag: "v1.1.1",
        version: "1.1.1",
        bundleDir: dir,
        execGh,
      });

      expect(result.releaseExists).toBe(false);
      expect(result.notes).toBe("### 更新\n- 新特性");
      expect(result.assets).toHaveLength(3);
      expect(result.assets.some((a) => path.basename(a) === "SHA256SUMS.txt")).toBe(true);
      const releaseCall = calls.find((c) => c[0] === "release");
      expect(releaseCall).toBeTruthy();
      expect(releaseCall).toContain("--repo");
      expect(releaseCall).toContain("owner/repo");
      expect(releaseCall).toContain("--verify-tag");
      expect(releaseCall?.some((arg) => arg.endsWith("SHA256SUMS.txt"))).toBe(true);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  it("generates deterministic GNU coreutils SHA256SUMS.txt sorted by filename", () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-sums-"));
    try {
      const f1 = path.join(dir, "Paperkite_1.3.5_x64-setup.exe");
      const f2 = path.join(dir, "Paperkite_1.3.5_aarch64-release.apk");
      fs.writeFileSync(f1, "win-bytes");
      fs.writeFileSync(f2, "apk-bytes");
      const outFile = generateSha256SumsFile([f1, f2], path.join(dir, "out"));
      const lines = fs.readFileSync(outFile, "utf8").trim().split("\n");
      expect(lines).toHaveLength(2);
      expect(lines[0]).toMatch(/^[a-f0-9]{64}  Paperkite_1\.3\.5_aarch64-release\.apk$/);
      expect(lines[1]).toMatch(/^[a-f0-9]{64}  Paperkite_1\.3\.5_x64-setup\.exe$/);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });
});

describe("release.yml workflow invariants", () => {
  const workflowText = fs.readFileSync(
    path.join(REPO_ROOT, ".github/workflows/release.yml"),
    "utf8",
  );
  const androidScriptText = fs.readFileSync(
    path.join(REPO_ROOT, ".github/scripts/android-release.mjs"),
    "utf8",
  );

  it("enforces least-privilege top-level permissions and scoped publish-release write", () => {
    expect(workflowText).toMatch(/^permissions:\r?\n\s+contents:\s*read/m);
    expect(workflowText).toMatch(
      /publish-release:[\s\S]*?permissions:\r?\n\s+contents:\s*write/,
    );
  });

  it("keeps workflow thin with zero inline node -e or python scripts and no fetch-tags", () => {
    expect(workflowText).not.toMatch(/fetch-tags:\s*true/);
    expect(workflowText).not.toMatch(/\bnode\s+-e\b/);
    expect(workflowText).not.toMatch(/\bpython3?\b/);
    expect(workflowText).not.toMatch(/ls\s+-d[^\n]*\|\s*sort\s+-V\s*\|\s*tail/);
  });

  it("delegates all release stages to dedicated testable scripts and syntax-checks every script", () => {
    expect(workflowText).toContain("node .github/scripts/verify-version.mjs");
    expect(workflowText).toContain('for script in .github/scripts/*.mjs; do');
    expect(workflowText).toContain("CI= npm run test");
    expect(workflowText).toContain("cargo test --workspace --lib --manifest-path src-tauri/Cargo.toml");
    expect(workflowText).toContain("cargo clippy --workspace --lib --manifest-path src-tauri/Cargo.toml");
    expect(workflowText).toContain("node .github/scripts/collect-windows.mjs");
    expect(workflowText).toContain("node .github/scripts/android-release.mjs setup-env");
    expect(workflowText).toContain("node .github/scripts/android-release.mjs prepare");
    expect(workflowText).toContain("node .github/scripts/android-release.mjs test-plugins");
    expect(workflowText).toContain("node .github/scripts/android-release.mjs build-unsigned");
    expect(workflowText).toContain("node .github/scripts/android-release.mjs sign");
    expect(workflowText).toContain("node .github/scripts/publish-release.mjs");
    expect(workflowText).toMatch(/GH_REPO:\s*\$\{\{\s*github\.repository\s*\}\}/);
  });

  it("pins every third-party GitHub Action to an exact 40-char commit SHA and isolates Android signing secrets", () => {
    const usesMatches = [...workflowText.matchAll(/uses:\s*([^\s#]+)/g)].map((m) => m[1]);
    expect(usesMatches.length).toBeGreaterThanOrEqual(8);
    for (const ref of usesMatches) {
      expect(ref).toMatch(/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+@[0-9a-f]{40}$/);
    }
    expect(workflowText).toMatch(/toolchain:\s*"1\.100\.1"/);
    expect(workflowText).toMatch(/PAPERKITE_ANDROID_NDK_PREFIX:\s*"30\."/);
    expect(workflowText).toMatch(/PAPERKITE_ANDROID_BUILD_TOOLS_PREFIX:\s*"37\."/);

    // Verify Build unsigned Android APK step does NOT receive any ANDROID_KEY* secrets
    const unsignedStepStart = workflowText.indexOf("- name: Build unsigned Android APK");
    const signStepStart = workflowText.indexOf("- name: Sign & validate Android APK");
    expect(unsignedStepStart).toBeGreaterThan(-1);
    expect(signStepStart).toBeGreaterThan(unsignedStepStart);
    const unsignedStepBlock = workflowText.slice(unsignedStepStart, signStepStart);
    expect(unsignedStepBlock).not.toContain("ANDROID_KEY");
  });

  it("validates tauri.properties and APK metadata only after tauri android build", () => {
    const setupIdx = workflowText.indexOf("android-release.mjs setup-env");
    const prepareIdx = workflowText.indexOf("android-release.mjs prepare");
    const buildIdx = workflowText.indexOf("android-release.mjs build-unsigned");
    const testPluginsIdx = workflowText.indexOf("android-release.mjs test-plugins");
    const signIdx = workflowText.indexOf("android-release.mjs sign");
    expect(setupIdx).toBeGreaterThan(-1);
    expect(prepareIdx).toBeGreaterThan(setupIdx);
    expect(buildIdx).toBeGreaterThan(prepareIdx);
    expect(testPluginsIdx).toBeGreaterThan(buildIdx);
    expect(signIdx).toBeGreaterThan(testPluginsIdx);

    const buildFnStart = androidScriptText.indexOf("export function runAndroidBuildUnsigned");
    const tauriBuildIdx = androidScriptText.indexOf('"tauri", "android", "build"', buildFnStart);
    const propsCheckIdx = androidScriptText.indexOf("validateTauriProperties(", buildFnStart);
    const signFnStart = androidScriptText.indexOf("export function runAndroidSign");
    const apkCheckIdx = androidScriptText.indexOf("validateApkMetadata(", signFnStart);
    expect(tauriBuildIdx).toBeGreaterThan(buildFnStart);
    expect(propsCheckIdx).toBeGreaterThan(tauriBuildIdx);
    expect(apkCheckIdx).toBeGreaterThan(signFnStart);
  });
});
