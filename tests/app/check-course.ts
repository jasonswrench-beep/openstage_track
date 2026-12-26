// Opens a package in the built Windows program and plays it: what the browser tests can't show, because they have no
// real window. That is the frame the course runs in, windows a course opens, and what a course must not reach.
//   npm run test:app:course -- path\to\openstage-track.exe [folder for pictures]
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, mkdtempSync, readdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect } from "@playwright/test";
import { start } from "./program.ts";

const [program, pictures = "test-results/window"] = process.argv.slice(2);
if (!program) throw new Error("Say which program to check.");
mkdirSync(pictures, { recursive: true });

const course = fileURLToPath(new URL("../../test-packages/scorm12/good/single-sco.zip", import.meta.url));
// Its own temporary folder, to see that the unpacked course is deleted from it.
const temporary = mkdtempSync(join(tmpdir(), "track-course-"));
const unpacked = () => readdirSync(temporary).filter((name) => name.startsWith("openstage-track-"));

const app = start(program, [course], { TMP: temporary, TEMP: temporary });
const seen: string[] = [];
try {
  const { browser, page } = await app.connect();
  page.on("console", (message) => message.type() === "error" && seen.push(message.text()));
  page.on("requestfailed", (request) => seen.push(`${request.url()}: ${request.failure()?.errorText}`));

  await page.getByRole("treeitem").last().click();
  const lines = page.locator("#log tbody tr");
  await expect(lines).toHaveCount(8, { timeout: 15_000 });
  await expect(page.locator("#data").getByRole("row", { name: "cmi.core.lesson_status" })).toContainText("completed");
  const inside = page.frameLocator("#course iframe").frameLocator("iframe").locator("body");
  await expect(inside).toBeVisible();
  for (const theme of ["light", "dark"]) {
    await page.getByLabel("Theme").selectOption(theme);
    await page.screenshot({ path: join(pictures, `course-${theme}.png`) });
  }

  await inside.evaluate((body) => {
    body.tabIndex = 0;
    body.focus();
  });
  await page.keyboard.press("F6");
  await expect(page.locator("#data")).toBeFocused();

  assert.deepEqual(
    await inside.evaluate(() => ["__TAURI_INTERNALS__", "isTauri"].filter((name) => name in window || name in window.parent)),
    [],
    "The course must not reach the program's commands.",
  );

  const address = page.url();
  const opened = page.context().waitForEvent("page");
  await inside.evaluate(() => void window.open("index.html"));
  const own = await opened;
  assert.equal(await own.evaluate(() => typeof (window.opener.parent as { API?: unknown }).API), "object");
  await own.close();

  await inside.evaluate(() => void (window.top!.location.href = "https://example.com/"));
  await page.waitForTimeout(2000);
  assert.equal(page.url(), address, "The course must not replace Track's own page.");

  await page.getByRole("button", { name: "Close course" }).click();
  await expect(lines.last()).toContainText("Course closed");

  assert.equal(unpacked().length, 1);
  await browser.close();
  // Asks the window to close, as a person would.
  const gone = once(app.process, "exit");
  spawnSync("taskkill", ["/PID", String(app.process.pid)], { stdio: "inherit" });
  await Promise.race([gone, new Promise((_, fail) => setTimeout(() => fail(new Error("The program did not close.")), 15_000).unref())]);
  assert.deepEqual(unpacked(), [], "The unpacked course must be deleted when the program closes.");
  console.log("The program opened a package, played it, kept it apart from the program, and cleaned up.");
} catch (error) {
  if (seen.length) console.error("Seen in the page:", seen);
  throw error;
} finally {
  app.process.kill();
}
