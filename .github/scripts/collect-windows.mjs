import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const MIN_WINDOWS_INSTALLER_BYTES = 1024 * 1024; // 1 MiB sanity threshold

/**
 * Collect, validate, and canonically name the built Windows NSIS installer.
 */
export function collectWindowsInstaller({
  version,
  nsisDir = "src-tauri/target/release/bundle/nsis",
  outDir = "release-windows",
  minBytes = MIN_WINDOWS_INSTALLER_BYTES,
}) {
  if (!version) {
    throw new Error("Missing required parameter: version");
  }
  if (!fs.existsSync(nsisDir)) {
    throw new Error(`NSIS bundle directory does not exist: ${nsisDir}`);
  }

  const exeFiles = fs
    .readdirSync(nsisDir, { withFileTypes: true })
    .filter((entry) => entry.isFile() && entry.name.toLowerCase().endsWith(".exe"))
    .map((entry) => {
      const fullPath = path.join(nsisDir, entry.name);
      return { name: entry.name, fullPath, size: fs.statSync(fullPath).size };
    })
    .sort((a, b) => a.name.localeCompare(b.name));

  if (exeFiles.length !== 1) {
    throw new Error(
      `Expected exactly 1 NSIS installer (.exe) in ${nsisDir}, found ${exeFiles.length}` +
        (exeFiles.length > 0 ? `: ${exeFiles.map((f) => f.name).join(", ")}` : ""),
    );
  }

  const [installer] = exeFiles;
  if (installer.size < minBytes) {
    throw new Error(
      `NSIS installer ${installer.name} is unexpectedly small (${installer.size} bytes < ${minBytes})`,
    );
  }

  fs.rmSync(outDir, { recursive: true, force: true });
  fs.mkdirSync(outDir, { recursive: true });

  const fileName = `Paperkite_${version}_x64-setup.exe`;
  const outputPath = path.join(outDir, fileName);
  fs.copyFileSync(installer.fullPath, outputPath);

  return {
    sourcePath: installer.fullPath,
    outputPath,
    fileName,
    size: installer.size,
  };
}

function parseCliArgs(argv) {
  const args = {
    version: "",
    nsisDir: "src-tauri/target/release/bundle/nsis",
    outDir: "release-windows",
  };
  for (let i = 0; i < argv.length; i += 1) {
    const flag = argv[i];
    if (flag === "--version") args.version = argv[++i] || "";
    else if (flag === "--nsis-dir") args.nsisDir = argv[++i] || "";
    else if (flag === "--out-dir") args.outDir = argv[++i] || "";
    else throw new Error(`Unknown CLI argument: ${flag}`);
  }
  return args;
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === path.resolve(fileURLToPath(import.meta.url));
if (isDirectRun) {
  const opts = parseCliArgs(process.argv.slice(2));
  const result = collectWindowsInstaller(opts);
  console.log(
    `Collected Windows installer: ${result.outputPath} (${(result.size / (1024 * 1024)).toFixed(2)} MiB)`,
  );
}
