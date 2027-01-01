import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import path from "node:path";

const apiProxyTarget = process.env.VITE_API_PROXY_TARGET;
const localUserId = process.env.CYLENCLAR_DEV_USER_ID;

export default defineConfig(({ command, isPreview }) => ({
  plugins: [react(), tailwindcss(), (command === "build" || isPreview) && cloudflare()],
  resolve: {
    alias: {
      "@": path.resolve(import.meta.dirname, "./src"),
    },
  },
  server: {
    proxy: {
      "/api": {
        target: apiProxyTarget ?? "http://127.0.0.1:8787",
        headers:
          apiProxyTarget === undefined && localUserId
            ? { "x-authenticated-user-id": localUserId }
            : undefined,
        changeOrigin: true,
        rewrite: (requestPath) => requestPath.replace(/^\/api/, ""),
      },
    },
  },
}));
