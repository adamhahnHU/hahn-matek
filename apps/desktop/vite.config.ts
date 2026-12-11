import { svelte } from "@sveltejs/vite-plugin-svelte";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vitest/config";

// Tauri expects a fixed dev port and must see Rust compiler output (no screen clearing).
const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [tailwindcss(), svelte()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    ...(host ? { hmr: { protocol: "ws", host, port: 1421 } } : {}),
    watch: { ignored: ["**/src-tauri/**"] },
    // Dev bridge (ADR-015): `cargo run -p hm-cli -- dev-server` serves the real backend on 127.0.0.1:1430.
    proxy: { "/__hm": { target: "http://127.0.0.1:1430", rewrite: (p) => p.replace(/^\/__hm/, "") } },
  },
  // Component tests mount Svelte in jsdom: resolve Svelte's client build, not the server one.
  ...(process.env.VITEST ? { resolve: { conditions: ["browser"] } } : {}),
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: {
    // WebView2 is evergreen Chromium.
    target: "chrome120",
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
    // The bundle (MathLive + Tiptap) is loaded from disk by the desktop shell, never over a network.
    chunkSizeWarningLimit: 3000,
  },
  test: {
    include: ["src/**/*.test.ts"],
    environment: "node",
  },
});
