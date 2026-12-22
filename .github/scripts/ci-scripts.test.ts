import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { describe, expect, it } from "vitest";
import {
  buildReleaseCommands,
  checkReleaseExists,
  collectAndValidateAssets,
  parseAnnotatedTagNotes,
  publishRelease,
} from "./publish-release.mjs";
import { verifyWorkspaceVersions } from "./verify-version.mjs";

const REPO_ROOT = path.resolve(__dirname, "../..");

function createFixtureWorkspace(version = "1.2.3") {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "pk-ver-test-"));
  fs.mkdirSync(path.join(dir, "src-tauri"), { recursive: true });
  fs.mkdirSync(path.join(dir, "src/api"), { recursive: true });
  fs.mkdirSync(path.join(dir, "src/components/lobby"), { recursive: true });

  fs.writeFileSync(
    path.join(dir, "src-tauri/Cargo.toml"),
    `[package]\nname = "paperkite"\nversion = "${version}"\n`,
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
  fs.writeFileSync(path.join(dir, "src-tauri/tauri.conf.json"), JSON.stringify({ productName: "纸鸢" }));
  fs.writeFileSync(path.join(dir, "src/api/tauri.ts"), `const fallback = { version: __APP_VERSION__ };`);
  fs.writeFileSync(
    path.join(dir, "src/components/lobby/SettingsMePanel.vue"),
    `<template>{{ props.appInfo?.version ?? FALLBACK_APP_VERSION }}</template>`,
  );
  return dir;
}

describe("verify-version CI script", () => {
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

  it("rejects mismatched Cargo.lock, package-lock.json, hardcoded frontend version, or git tag", () => {
    const dir = createFixtureWorkspace("2.0.1");
    try {
      fs.writeFileSync(
        path.join(dir, "src-tauri/Cargo.lock"),
        `[[package]]\nname = "paperkite"\nversion = "2.0.0"\n`,
      );
      fs.writeFileSync(
        path.join(dir, "src/api/tauri.ts"),
        `const fallback = { version: "2.0.1" };`,
      );
      expect(() => verifyWorkspaceVersions({ rootDir: dir, githubRef: "refs/tags/v2.0.2" })).toThrow(
        /Cargo\.lock[\s\S]*__APP_VERSION__[\s\S]*Git tag/,
      );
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

      // Tiny file should fail default 1 MiB threshold
      expect(() => collectAndValidateAssets(dir, "1.1.1")).toThrow(/unexpectedly small/);

      // Debug APK must be rejected for official releases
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
          const err = new Error("gh: Not Found (HTTP 404)");
          throw err;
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
      const releaseCall = calls.find((c) => c[0] === "release");
      expect(releaseCall).toBeTruthy();
      expect(releaseCall).toContain("--repo");
      expect(releaseCall).toContain("owner/repo");
      expect(releaseCall).toContain("--verify-tag");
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

  it("enforces least-privilege top-level permissions and scoped publish-release write", () => {
    expect(workflowText).toMatch(/^permissions:\r?\n\s+contents:\s*read/m);
    expect(workflowText).toMatch(
      /publish-release:[\s\S]*?permissions:\r?\n\s+contents:\s*write/,
    );
  });

  it("never enables fetch-tags: true on checkout and avoids fragile ls|sort|tail pipes", () => {
    expect(workflowText).not.toMatch(/fetch-tags:\s*true/);
    expect(workflowText).not.toMatch(/ls\s+-d[^\n]*\|\s*sort\s+-V\s*\|\s*tail/);
  });

  it("wires GH_REPO and dedicated testable scripts for verify and publish-release", () => {
    expect(workflowText).toContain("node .github/scripts/verify-version.mjs");
    expect(workflowText).toContain("node .github/scripts/publish-release.mjs");
    expect(workflowText).toMatch(/GH_REPO:\s*\$\{\{\s*github\.repository\s*\}\}/);
  });

  it("blocks falling back to debug APK on official version tags", () => {
    expect(workflowText).toMatch(/refs\/tags\/v/);
    expect(workflowText).toMatch(/ANDROID_KEYSTORE_BASE64/);
    expect(workflowText).toMatch(/Missing Android release signing secrets/);
  });
});
