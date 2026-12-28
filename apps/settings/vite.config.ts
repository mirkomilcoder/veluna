import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: "chrome120",
    sourcemap: false,
    // The settings, and the buddy's chat in a window of its own.
    rollupOptions: { input: ["index.html", "chat.html"] },
  },
});
