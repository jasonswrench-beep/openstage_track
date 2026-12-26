import { type ChildProcess, spawn } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { type Browser, chromium, type Page } from "@playwright/test";

// The checks watch the window through WebView2's debugging port. Since version 150, WebView2 ignores these variables in a
// program run as administrator, as on GitHub's computers; there the workflow sets the same port by policy instead.
const PORT = 9333;

export interface Program {
  process: ChildProcess;
  connect(): Promise<{ browser: Browser; page: Page }>;
  /** Ends the program, and waits until the next one can have the debugging port. */
  stop(): Promise<void>;
}

/** Starts the built program so that a check can watch its window. */
export function start(program: string, args: string[] = [], env: NodeJS.ProcessEnv = {}): Program {
  const app = spawn(program, args, {
    stdio: "inherit",
    env: {
      ...process.env,
      ...(process.env.TRACK_CHECK_BY_POLICY
        ? {}
        : {
            WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
            // A folder of its own, so the check starts with default settings and leaves a person's own alone.
            WEBVIEW2_USER_DATA_FOLDER: mkdtempSync(join(tmpdir(), "track-check-")),
          }),
      ...env,
    },
  });
  let ended = false;
  app.on("exit", () => (ended = true));
  app.on("error", (error) => {
    console.error(error);
    ended = true;
  });

  async function reach(): Promise<Browser> {
    let reason: unknown;
    for (let tries = 0; tries < 60 && !ended; tries++) {
      try {
        // Without its defaults, or Playwright would hold the page to the light theme whatever the window does.
        return await chromium.connectOverCDP(`http://127.0.0.1:${PORT}`, { noDefaults: true });
      } catch (error) {
        reason = error;
        await new Promise((done) => setTimeout(done, 500));
      }
    }
    throw new Error(ended ? "The program closed before its window opened." : "The program's window could not be reached within 30 seconds.", { cause: reason });
  }

  return {
    process: app,
    async stop() {
      app.kill();
      for (let tries = 0; tries < 40; tries++) {
        await new Promise((done) => setTimeout(done, 250));
        if (!ended) continue;
        const reachable = await fetch(`http://127.0.0.1:${PORT}/json/version`).then(() => true, () => false);
        if (!reachable) return;
      }
      // Not thrown, because that would hide what the check itself found.
      console.error("The program or its web view did not end within 10 seconds.");
    },
    async connect() {
      const browser = await reach();
      const context = browser.contexts()[0];
      const page = context.pages()[0] ?? (await context.waitForEvent("page"));
      await page.locator("html[data-theme]").waitFor();
      return { browser, page };
    },
  };
}
