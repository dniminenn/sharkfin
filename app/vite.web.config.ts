// SPDX-FileCopyrightText: JR Lanteigne <root@dnim.dev>
// SPDX-License-Identifier: GPL-3.0-or-later
// Browser build. Same app, three swaps: the bridge goes to the same core
// built as wasm over WebHID, and the two Tauri plugins get browser shims.
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import path from "node:path";
import { licenseAssets } from "./vite-license-assets";
import { layoutIndex } from "./vite-layout-index";

export default defineConfig({
  plugins: [react(), tailwindcss(), licenseAssets(), layoutIndex()],

  resolve: {
    alias: [
      {
        find: /^@\/lib\/bridge$/,
        replacement: path.resolve(__dirname, "src/web/bridge.ts"),
      },
      {
        find: "@tauri-apps/plugin-dialog",
        replacement: path.resolve(__dirname, "src/web/dialog-shim.ts"),
      },
      {
        find: "@tauri-apps/plugin-opener",
        replacement: path.resolve(__dirname, "src/web/opener-shim.ts"),
      },
      { find: "@", replacement: path.resolve(__dirname, "src") },
    ],
  },

  build: {
    outDir: "dist-web",
    rollupOptions: {
      input: path.resolve(__dirname, "web.html"),
    },
  },
});
