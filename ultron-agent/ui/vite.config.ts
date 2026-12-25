import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

// Builds into the folder the Rust agent serves. Node is needed only here, to
// build; Ultron itself runs without it.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  build: { outDir: "../console", emptyOutDir: true, chunkSizeWarningLimit: 2000 },
  // The skins add heads to the ones it has, so there must be only one of it.
  optimizeDeps: { exclude: ["visi-react"] },
  server: { proxy: { "/api": "http://127.0.0.1:8090" } },
});
