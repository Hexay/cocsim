import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  build: { outDir: "../python/cocsim/viewer/static", emptyOutDir: true },
  server: { proxy: { "/api": "http://127.0.0.1:8790", "/art": "http://127.0.0.1:8790" } },
});
