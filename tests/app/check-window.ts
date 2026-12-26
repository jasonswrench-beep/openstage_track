// Opens the built Windows program and checks its real window: four panes, both themes, and keyboard operation.
//   npm run test:app -- path\to\openstage-track.exe [folder for pictures]
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "@playwright/test";

const [program, pictures = "test-results/window"] = process.argv.slice(2);
if (!program) throw new Error("Say which program to check.");
mkdirSync(pictures, { recursive: true });

// The check watches the window through WebView2's debugging port. Since version 150, WebView2 ignores these variables in a
// program run as administrator, as on GitHub's computers; there the workflow sets the same port by policy instead.
const PORT = 9333;
const app = spawn(program, {
  stdio: "inherit",
  env: process.env.TRACK_CHECK_BY_POLICY
    ? process.env
    : {
        ...process.env,
        WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${PORT}`,
        // A folder of its own, so the check starts with default settings and leaves a person's own alone.
        WEBVIEW2_USER_DATA_FOLDER: mkdtempSync(join(tmpdir(), "track-check-")),
      },
});
let ended = false;
app.on("exit", () => (ended = true));
app.on("error", (error) => {
  console.error(error);
  ended = true;
});

async function connect() {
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

const errors: string[] = [];
try {
  const browser = await connect();
  const context = browser.contexts()[0];
  const page = context.pages()[0] ?? (await context.waitForEvent("page"));
  await page.locator("html[data-theme]").waitFor();

  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  page.on("pageerror", (error) => errors.push(error.message));

  assert.equal(await page.title(), "OpenStage Track");
  assert.deepEqual(await page.locator(".pane:visible h2").allTextContents(), ["Package", "Course", "Learner data", "Call log"]);

  for (const theme of ["light", "dark"]) {
    await page.getByLabel("Theme").selectOption(theme);
    // The page's own preference changes only when the program's window has taken the theme too.
    await page.waitForFunction((dark) => matchMedia("(prefers-color-scheme: dark)").matches === dark, theme === "dark");
    assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), theme);
    await page.screenshot({ path: join(pictures, `${theme}.png`) });
  }

  for (const id of ["tree", "course", "data", "log"]) {
    await page.keyboard.press("F6");
    assert.equal(await page.evaluate(() => document.activeElement?.id), id);
  }
  await page.locator("#split-log").focus();
  await page.keyboard.press("ArrowUp");
  assert.equal(await page.locator("#split-log").getAttribute("aria-valuenow"), "36");
  await page.keyboard.press("F1");
  assert.ok(await page.locator("#shortcuts").isVisible());
  await page.keyboard.press("Escape");
  assert.ok(await page.locator("#shortcuts").isHidden());

  assert.deepEqual(errors, []);
  console.log("The window opened with four panes. Both themes and the keyboard work.");
  await browser.close();
} catch (error) {
  if (errors.length) console.error("Errors in the page:", errors);
  throw error;
} finally {
  app.kill();
}
