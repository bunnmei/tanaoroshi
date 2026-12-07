import { defineConfig } from "vite";

// Vite はまとめ役と開発サーバだけ。UI はフレームワークなしの TypeScript と DOM。
export default defineConfig({
  root: "ui",
  clearScreen: false,
  server: { port: 1421, strictPort: true },
  build: { outDir: "../dist", emptyOutDir: true, target: "es2022" },
  test: { include: ["tests/**/*.test.ts"], environment: "node" },
});
