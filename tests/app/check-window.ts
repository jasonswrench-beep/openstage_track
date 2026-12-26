// Opens the built Windows program and checks its real window: four panes, both themes, and keyboard operation.
//   npm run test:app -- path\to\openstage-track.exe [folder for pictures]
import assert from "node:assert/strict";
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { start } from "./program.ts";

const [program, pictures = "test-results/window"] = process.argv.slice(2);
if (!program) throw new Error("Say which program to check.");
mkdirSync(pictures, { recursive: true });

const app = start(program);
const errors: string[] = [];
try {
  const { browser, page } = await app.connect();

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
  app.process.kill();
}
