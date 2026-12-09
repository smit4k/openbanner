import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import path from "node:path";

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      "@wasm": path.resolve(__dirname, "../crates/openbanner-wasm/pkg/openbanner_wasm.js"),
    },
  },
  server: {
    fs: {
      allow: [".."],
    },
  },
});
