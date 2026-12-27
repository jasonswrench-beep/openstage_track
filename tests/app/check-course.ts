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

  // On Windows, Tauri's script also lands in the frames of a page, so what counts is that the program refuses to obey it.
  for (const command of ["chosen_package", "end_course"]) {
    const answer = await inside.evaluate(async (_, command) => {
      const tauri = (window as { __TAURI_INTERNALS__?: { invoke(command: string): Promise<unknown> } }).__TAURI_INTERNALS__;
      if (!tauri) return "refused";
      const silence = new Promise((done) => setTimeout(() => done("refused"), 3000));
      return Promise.race([tauri.invoke(command).then(() => "obeyed", () => "refused"), silence]);
    }, command);
    assert.equal(answer, "refused", `The program must not obey ${command} from a course.`);
  }
  // Had end_course been obeyed without an answer, the log would have a closing line.
  await expect(lines).toHaveCount(8);

  const replaced = await inside.evaluate(() =>
    (["alert", "confirm", "prompt", "print", "open"] as const).filter((name) => !/\[native code\]/.test(Function.prototype.toString.call(window[name]))),
  );
  assert.deepEqual(replaced, [], "The course must get the browser's own functions.");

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

  // A scenario plays the course one frame deeper, and opens and closes it by itself.
  await page.getByRole("combobox", { name: "Scenario" }).selectOption("First launch and clean exit");
  await page.getByRole("button", { name: "Run", exact: true }).click();
  const results = page.getByRole("dialog", { name: /^Results/ });
  await expect(results).toBeVisible({ timeout: 60_000 });
  await page.screenshot({ path: join(pictures, "scenario-results.png") });
  await expect(results.getByRole("row", { name: "Overall" })).toContainText("Pass");
  await results.getByRole("button", { name: "Close" }).click();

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
