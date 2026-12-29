import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  build: { outDir: "../python/cocsim/viewer/static", emptyOutDir: true },
  server: { proxy: { "/api": "http://localhost:8790", "/art": "http://localhost:8790" } },
});
