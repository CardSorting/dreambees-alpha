// [LAYER: UI]
import path from "node:path";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": path.resolve(__dirname, "./src"),
    },
  },
  server: {
    port: 5173,
    proxy: {
      "/api": {
        target: process.env.VITE_API_URL || "http://127.0.0.1:8787",
        changeOrigin: true,
      },
      "/healthz": {
        target: process.env.VITE_API_URL || "http://127.0.0.1:8787",
        changeOrigin: true,
      },
      "/readyz": {
        target: process.env.VITE_API_URL || "http://127.0.0.1:8787",
        changeOrigin: true,
      },
    },
  },
});
