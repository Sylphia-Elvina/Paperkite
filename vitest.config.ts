import fs from "node:fs";
import { fileURLToPath, URL } from "node:url";
import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vitest/config";

const pkg = JSON.parse(fs.readFileSync(new URL("./package.json", import.meta.url), "utf8")) as {
  version: string;
};

function vueClientForVitest() {
  const plugin = vue();
  const origTransform = plugin.transform as
    | ((this: unknown, code: string, id: string, options?: { ssr?: boolean }) => unknown)
    | {
        filter?: unknown;
        handler: (this: unknown, code: string, id: string, options?: { ssr?: boolean }) => unknown;
      }
    | undefined;
  if (!origTransform) return plugin;
  if (typeof origTransform === "function") {
    return {
      ...plugin,
      transform(this: unknown, code: string, id: string, options?: { ssr?: boolean }) {
        return origTransform.call(this, code, id, { ...options, ssr: false });
      },
    };
  }
  return {
    ...plugin,
    transform: {
      ...origTransform,
      handler(this: unknown, code: string, id: string, options?: { ssr?: boolean }) {
        return origTransform.handler.call(this, code, id, { ...options, ssr: false });
      },
    },
  };
}

export default defineConfig({
  plugins: [vueClientForVitest()],
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
  },
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url)),
    },
  },
  test: {
    environment: "node",
    pool: "forks",
    css: { include: [/\?raw$/] },
    include: ["src/**/*.test.ts", ".github/scripts/**/*.test.ts"],
  },
});
