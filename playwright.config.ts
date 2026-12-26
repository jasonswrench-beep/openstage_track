import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "tests/ui",
  forbidOnly: Boolean(process.env.CI),
  use: { baseURL: "http://localhost:1432" },
  webServer: {
    command: "npm run dev",
    url: "http://localhost:1432",
    reuseExistingServer: !process.env.CI,
  },
});
