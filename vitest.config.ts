import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react()],
  test: {
    environment: "jsdom",
    setupFiles: ["src/testing/loadLocales.ts"],
    include: ["src/**/*.test.{ts,tsx}"],
    css: { include: [/\/src\/styles\/.+\.css/] },
  },
});
