import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) } },
  server: { port: 5179, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  build: { target: "chrome120", assetsInlineLimit: 0 },
  clearScreen: false,
});
