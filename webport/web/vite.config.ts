import { localLibrary } from "./local-library";
import { defineConfig } from "vite";

// The wasm is emitted to web/wasm by wasm-pack (see package.json scripts).
// fs.allow lets vite serve it from outside web/root during dev.
export default defineConfig({
  // Relative, so that the pages also work in a subfolder such as GitHub Pages.
  base: "./",
  plugins: [localLibrary()],
  build: { rollupOptions: { input: ["index.html", "viewer.html", "editor.html"] } },
  server: { fs: { allow: [".."] } },
  // wasm-pack 'web' target loads the .wasm itself via fetch; no extra plugin needed.
  optimizeDeps: { exclude: ["mm2_web"] },
});
