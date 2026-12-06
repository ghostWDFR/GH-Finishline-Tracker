import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

// Tauri expects a fixed dev port and must not clear its console output.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  // Keep Vite's dependency cache inside the project (drive D:), never on C:.
  cacheDir: "node_modules/.vite",
  server: { port: 1420, strictPort: true, host: "127.0.0.1", watch: { ignored: ["**/src-tauri/**"] } },
  build: { target: "es2022", outDir: "dist", emptyOutDir: true, chunkSizeWarningLimit: 4000 },
});
