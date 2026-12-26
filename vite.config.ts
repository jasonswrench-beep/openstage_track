import { defineConfig } from "vite";

export default defineConfig({
  clearScreen: false,
  server: {
    // Not 1430, which the other OpenStage apps use, so that Track can run beside them in development.
    port: 1432,
    strictPort: true,
    // Rust's build folder is locked while compiling, so Vite must not watch it.
    watch: { ignored: ["**/src-tauri/**", "**/crates/**", "**/target/**"] },
  },
  build: {
    target: "es2022",
    outDir: "dist",
  },
});
