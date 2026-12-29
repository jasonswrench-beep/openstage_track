// Plays a course of each newer standard in the built Windows program, by hand and in a scenario. With the command-line
// runner as well, checks that both give the same results. check-course.ts covers the window itself, with SCORM 1.2.
//   npm run test:app:standards -- path\to\openstage-track.exe [path\to\openstage-track-cli.exe]
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect } from "@playwright/test";
import { courseStructure, lessonFiles } from "../../test-packages/build-xapi.mjs";
import { start } from "./program.ts";
import { steady } from "./steady.ts";
import { startWebsite } from "./website.ts";

const [program, runner] = process.argv.slice(2);
if (!program) throw new Error("Say which program to check.");
const pictures = "test-results/window";
mkdirSync(pictures, { recursive: true });
const folder = mkdtempSync(join(tmpdir(), "track-standards-"));
const SCENARIO = "first-launch";

const courses = [
  { path: "scorm12/good/single-sco.zip", statements: 0 },
  { path: "scorm2004/good/single-sco-4th.zip", statements: 0 },
  // Track writes "launched", and "satisfied" for the course.
  { path: "cmi5/good/single-au.zip", statements: 6 },
  { path: "cmi5/good/own-window.zip", statements: 6 },
  { path: "xapi/good/single-activity.zip", statements: 3 },
  // A lesson on another website, in a course structure without a zip.
  { path: "cmi5.xml", statements: 6 },
];
const site = await startWebsite(lessonFiles());
const outside = join(folder, "cmi5.xml");
writeFileSync(outside, courseStructure(`${site.origin}/index.html`));

for (const { path, statements } of courses) {
  const course = path === "cmi5.xml" ? outside : fileURLToPath(new URL(`../../test-packages/${path}`, import.meta.url));
  const app = start(program, [course]);
  try {
    const { browser, page } = await app.connect();
    const lines = page.locator("#log tbody tr");
    await page.getByRole("treeitem").last().click();
    if (path.includes("own-window")) {
      const opened = page.context().waitForEvent("page");
      await page.frameLocator("#course iframe").getByRole("button", { name: "Open the course" }).click();
      const own = await opened;
      await expect(own.locator("body")).toHaveAttribute("data-done", "true", { timeout: 15_000 });
      await own.close();
    } else {
      await expect(lines.nth(3)).toBeVisible({ timeout: 15_000 });
      await page.waitForTimeout(1000);
      await page.getByRole("button", { name: "Close course" }).click();
    }
    await expect(lines.last()).toContainText("Course closed", { timeout: 10_000 });
    assert.deepEqual(await page.locator("#log .warning").allTextContents(), [], `${path} must play without a warning.`);
    if (statements > 0) {
      await page.getByRole("button", { name: "Statements" }).click();
      await expect(page.locator("#statements tbody tr")).toHaveCount(statements);
      await page.screenshot({ path: join(pictures, `${path.split("/")[0]}.png`) });
    }

    await page.locator("#scenario").selectOption(SCENARIO);
    await page.getByRole("button", { name: "Run", exact: true }).click();
    const results = page.getByRole("dialog", { name: /^Results/ });
    await expect(results).toBeVisible({ timeout: 60_000 });
    await expect(results.getByRole("row", { name: "Overall" })).toContainText("Pass");
    const theirs = await page.evaluate(() => (globalThis as any).__TAURI_INTERNALS__.invoke("scenario_results"));
    await browser.close();

    if (runner) {
      const file = join(folder, "report.json");
      // Not spawnSync, because the website has to answer meanwhile.
      const run = spawn(runner, [course, "--scenario", SCENARIO, "--report", file], { stdio: "inherit", timeout: 120_000, windowsHide: true });
      const [status] = await once(run, "exit");
      assert.equal(status, 0, `The runner failed on ${path}.`);
      assert.deepEqual(steady(JSON.parse(readFileSync(file, "utf8")).scenarios), steady(theirs), `The runner and the window must give the same results for ${path}.`);
    }
    console.log(`${path} played${runner ? ", and the runner gave the same results" : ""}.`);
  } finally {
    await app.stop();
  }
}
site.stop();
