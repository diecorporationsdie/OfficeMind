import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import path from "node:path";

// SPDX-License-Identifier: AGPL-3.0-or-later
// OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.

export default defineConfig(() => {
  // GitHub Pages serves a project site from /<repo>/, so the workflow sets
  // VITE_BASE_PATH. The Tauri build leaves it unset and uses "/".
  const base = process.env.VITE_BASE_PATH || "/";

  return {
    base,
    plugins: [react()],
    resolve: {
      alias: {
        "@": path.resolve(__dirname, "./src"),
      },
    },
    // Tauri expects a fixed port and no auto-open.
    server: {
      port: 1420,
      strictPort: true,
      host: "127.0.0.1",
      watch: { ignored: ["**/src-tauri/**"] },
    },
    build: {
      target: "chrome110",
      minify: "esbuild",
      sourcemap: false,
      chunkSizeWarningLimit: 1200,
      outDir: "dist",
    },
    clearScreen: false,
  };
});

