import fs from "node:fs";
import path from "node:path";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

function windowsCacheResilience(): Plugin {
  const cleanDepsTemp = () => {
    try {
      const viteDir = path.resolve(process.cwd(), "node_modules/.vite");
      if (fs.existsSync(viteDir)) {
        for (const item of fs.readdirSync(viteDir)) {
          if (item.startsWith("deps_temp") || item.startsWith(".deps_temp")) {
            fs.rmSync(path.resolve(viteDir, item), { recursive: true, force: true });
          }
        }
      }
    } catch {}
  };
  const cleanAssets = () => {
    try {
      const assetsDir = path.resolve(process.cwd(), "dist/frontend/assets");
      if (fs.existsSync(assetsDir)) {
        fs.rmSync(assetsDir, { recursive: true, force: true });
      }
    } catch {}
  };

  cleanDepsTemp();

  return {
    name: "windows-cache-resilience",
    buildStart() {
      cleanDepsTemp();
      cleanAssets();
    },
    configureServer() {
      cleanDepsTemp();
    },
  };
}

function thirdPartyNoticesAsset(): Plugin {
  return {
    name: "third-party-notices-asset",
    generateBundle() {
      this.emitFile({
        type: "asset",
        fileName: "licenses/THIRD-PARTY-NOTICES.md",
        source: fs.readFileSync(new URL("./THIRD-PARTY-NOTICES.md", import.meta.url), "utf8"),
      });
    },
  };
}

// Tauri expects a fixed dev port and doesn't want the CLI clearing the screen.
export default defineConfig({
  plugins: [react(), windowsCacheResilience(), thirdPartyNoticesAsset()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/node_modules/.vite/**"],
    },
  },
  optimizeDeps: {
    holdUntilCrawlEnd: true,
  },
  envPrefix: ["VITE_", "TAURI_"],
  build: {
    outDir: "dist/frontend",
    target: "es2022",
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
    assetsInlineLimit: 0,
    emptyOutDir: false,
    rolldownOptions: {
      output: {
        codeSplitting: {
          groups: [{ name: (id) => /[\\/]src[\\/]locales[\\/](?!en[\\/])([^\\/]+)[\\/](?!meta\.json).+\.json/.exec(id)?.[1] }],
        },
      },
    },
  },
});
