import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import AxeBuilder from "@axe-core/playwright";
import { test as base, expect, type Page } from "@playwright/test";
import { Bridge, buildBridge } from "./bridge.ts";

const packages2004 = fileURLToPath(new URL("../../test-packages/scorm2004", import.meta.url));
const packages = fileURLToPath(new URL("../../test-packages/scorm12", import.meta.url));

type Text = string | { repeat: string; times: number };
interface Expected {
  sessions: Record<string, [string, ...Text[]][]>;
  packages: {
    package: string;
    inspection: { code: string; file: string | null; line: number | null }[];
    runtime: { code: string }[] | null;
    launches?: { item: string; session: string | null }[];
    /** Set if the lessons can't simply be opened one after the other. */
    play?: string;
  }[];
}

const test = base.extend<{ bridge: Bridge }>({
  bridge: async ({ page }, use) => {
    const bridge = new Bridge();
    await bridge.attach(page);
    await use(bridge);
    await bridge.stop();
  },
});

test.beforeAll(async () => {
  test.setTimeout(600_000);
  await buildBridge();
  execFileSync("cargo", ["build", "--example", "report"], { cwd: fileURLToPath(new URL("../../crates/report", import.meta.url)), stdio: "inherit" });
});

const open = async (page: Page, bridge: Bridge, name: string, folder = packages) => {
  bridge.choice = join(folder, name);
  await page.getByRole("button", { name: "Open package" }).click();
  await expect(page.locator("#announce")).toHaveText(new RegExp(`^${name.split("/").at(-1)} (is open|can't be played)`));
};
const lessons = (page: Page) => page.getByRole("treeitem").filter({ hasNot: page.getByRole("treeitem") });
const lines = (page: Page) => page.locator("#log tbody tr");
const value = (page: Page, element: string) => page.locator("#data").getByRole("row", { name: element }).getByRole("cell");
const focusedPane = (page: Page) => page.evaluate(() => document.activeElement?.closest(".pane")?.querySelector("h2")?.textContent);

for (const [standard, folder] of [["SCORM 1.2", packages], ["SCORM 2004", packages2004]]) test(`every ${standard} test package shows exactly the expected problems, and its courses play as expected`, async ({ page, bridge }) => {
  const expected = JSON.parse(readFileSync(join(folder, "expected.json"), "utf8")) as Expected;
  test.setTimeout(180_000);
  await page.goto("/");
  for (const { package: name, inspection, runtime, launches, play } of expected.packages) {
    await test.step(name, async () => {
      await open(page, bridge, name, folder);
      await expect(page.locator("#problems-heading")).toHaveText(`Problems (${inspection.length})`);
      const wheres = await page.locator("#problems .where").allTextContents();
      expect(wheres).toHaveLength(inspection.length);
      for (const { code, file, line } of inspection) {
        const where = wheres.find((text) => text.endsWith(`(${code})`));
        expect(where).toBeDefined();
        if (file && line) expect(where).toBe(`${file}, line ${line} (${code})`);
      }
      if (runtime === null || !launches || play) return;

      await expect(lessons(page)).toHaveCount(launches.length);
      for (const [at, { session }] of launches.entries()) {
        const before = await lines(page).count();
        await lessons(page).nth(at).click();
        const calls = session === null ? [] : expected.sessions[session];
        // One line for opening the course, then one for each call.
        await expect(lines(page)).toHaveCount(before + 1 + calls.length);
        await expect(page.frameLocator("#course iframe").frameLocator("iframe").locator("body")).toBeVisible();
        const rows = await lines(page).evaluateAll((all) => all.map((row) => [...row.querySelectorAll("td")].map((cell) => (cell.querySelector("details > div") ?? cell.firstChild)?.textContent ?? "")));
        const made = rows.slice(before + 1).map((cells) => [cells[2], cells[3]]);
        const spell = (text: Text) => JSON.stringify(typeof text === "string" ? text : text.repeat.repeat(text.times));
        expect(made).toEqual(calls.map(([call, ...given]) => [call, given.map(spell).join(", ")]));
        await page.getByRole("button", { name: "Close course" }).click();
        await expect(lines(page).last()).toContainText("Course closed");
      }
      const warnings = await page.locator("#log .warning").allTextContents();
      expect(warnings.map((text) => /\(([\w-]+)\)$/.exec(text)?.[1])).toEqual(runtime.map(({ code }) => code));
    });
  }
});

test("a problem found while playing is listed with the others, and a long value is cut short", async ({ page, bridge }, info) => {
  await page.goto("/");
  await open(page, bridge, "broken/runtime-suspend-data-too-long.zip");
  const heading = page.locator("#problems-heading");
  await expect(heading).toHaveText("Problems (0)");
  await lessons(page).first().click();
  await expect(heading).toHaveText("Problems (1)");
  await expect(page.locator("#problems li")).toContainText("Found while playing, call log line");
  await expect(page.locator("#announce")).toContainText("Problem found while playing: ");
  const long = page.locator("#log details");
  await expect(long.locator("div")).toBeHidden();
  expect((await page.locator("#log tr", { has: page.locator("details") }).boundingBox())!.height).toBeLessThan(150);
  await page.screenshot({ path: info.outputPath("problem.png") });
  await long.locator("summary").focus();
  await page.keyboard.press("Enter");
  await expect(long.locator("div")).toBeVisible();

  // The same value in the learner data stays open while other values change.
  const data = page.locator("#data details");
  await data.locator("summary").click();
  await lessons(page).first().click();
  await expect(value(page, "cmi.core.total_time")).toHaveText("0000:01:00.00");
  await expect(data).toHaveAttribute("open", "");
  await expect(page.locator("#problems li")).toContainText("and 1 more");
  await expect(heading).toHaveText("Problems (1)");
  // The disabled rule is explained in window.spec.ts.
  const found = await new AxeBuilder({ page }).exclude("#course iframe").disableRules(["label-content-name-mismatch"]).analyze();
  expect(found.violations).toEqual([]);

  // Another package starts with a clean list.
  await open(page, bridge, "good/single-sco.zip");
  await expect(heading).toHaveText("Problems (0)");
});

test("a package that can't be played never shows as passed, even if the checks found nothing", async ({ page, bridge }) => {
  // Stands in for a reason that only comes up while unpacking, such as a full disk.
  await page.addInitScript(() => {
    const internals = (window as any).__TAURI_INTERNALS__;
    if (!internals) return;
    const invoke = internals.invoke;
    internals.invoke = async (command: string, args: unknown) => {
      const answer = await invoke(command, args);
      return command === "open_package" ? { ...answer, cannotPlay: "The disk is full." } : answer;
    };
  });
  await page.goto("/");
  await open(page, bridge, "good/single-sco.zip");
  await expect(page.locator("#announce")).toHaveText("single-sco.zip can't be played. No problems found.");
  await expect(page.locator("#tree")).toContainText("The disk is full.");
  await expect(page.locator("#problems")).toHaveText("✖ Not passed. The package checks found no problems, but Track can't play this package.");
});

test("a lesson plays, resumes, starts over and closes", async ({ page, bridge }) => {
  await page.goto("/");
  await open(page, bridge, "good/single-sco.zip");
  const log = page.locator("#log");
  // Each time: one line for opening, seven calls, and one line for closing.
  await lessons(page).first().click();
  await expect(lines(page)).toHaveCount(8);
  await expect(value(page, "cmi.core.score.raw")).toHaveText("90");
  await expect(value(page, "cmi.core.lesson_status")).toHaveText("completed");
  await expect(value(page, "cmi.core.total_time")).toHaveText("0000:00:00.00");

  await lessons(page).first().click();
  await expect(lines(page)).toHaveCount(17);
  await expect(log.getByText("Opened ITEM-1, attempt 1")).toHaveCount(2);
  await expect(value(page, "cmi.core.total_time")).toHaveText("0000:01:00.00");

  await page.getByRole("button", { name: "Start over" }).click();
  await expect(lines(page)).toHaveCount(26);
  await expect(log).toContainText("Opened ITEM-1, attempt 2");
  await expect(value(page, "cmi.core.total_time")).toHaveText("0000:00:00.00");

  await page.getByRole("button", { name: "Close course" }).click();
  await expect(lines(page)).toHaveCount(27);
  await expect(page.locator("#course iframe")).toHaveCount(0);
  await expect(log.getByText("Course closed", { exact: true })).toHaveCount(3);
  await expect(page.getByRole("button", { name: "Start over" })).toBeHidden();
  expect(await focusedPane(page)).toBe("Course");
});

test("everything works by keyboard, also from inside the course", async ({ page, bridge }, info) => {
  await page.goto("/");
  bridge.choice = join(packages, "good/single-sco.zip");
  await page.keyboard.press("Control+o");
  await expect(page.getByRole("tree")).toBeVisible();
  await expect(page.getByRole("treeitem").first()).toBeFocused();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(lines(page)).toHaveCount(8);
  expect(await focusedPane(page)).toBe("Package");

  const inside = page.frameLocator("#course iframe").frameLocator("iframe").locator("body");
  await page.keyboard.press("Control+2");
  await expect(page.locator("#course iframe")).toBeFocused();
  await inside.evaluate((body) => {
    body.tabIndex = 0;
    body.focus();
  });
  await page.keyboard.press("F6");
  await expect.poll(() => focusedPane(page)).toBe("Learner data");
  await inside.focus();
  await page.keyboard.press("Shift+F6");
  await expect.poll(() => focusedPane(page)).toBe("Package");
  await inside.focus();
  await page.keyboard.press("Control+4");
  await expect.poll(() => focusedPane(page)).toBe("Call log");
  await inside.focus();
  await page.keyboard.press("F1");
  await expect(page.getByRole("dialog", { name: "Keyboard shortcuts" })).toBeVisible();
  await page.keyboard.press("Escape");

  await inside.focus();
  bridge.choice = info.outputPath("report.json");
  await page.keyboard.press("Control+s");
  await expect(page.locator("#saved")).toHaveText("✓ The report was saved as report.json.");
  await inside.focus();
  bridge.choice = join(packages, "good/multiple-scos.zip");
  await page.keyboard.press("Control+o");
  await expect(page.getByRole("treeitem", { name: "multiple-scos.zip" })).toBeFocused();
});

test("another package replaces the first, and cancelling or failing keeps it", async ({ page, bridge }) => {
  await page.goto("/");
  await open(page, bridge, "good/single-sco.zip");
  await lessons(page).first().click();
  await expect(lines(page)).toHaveCount(8);

  bridge.choice = null;
  await page.getByRole("button", { name: "Open package" }).click();
  await expect(page.getByRole("button", { name: "Open package" })).toBeEnabled();
  bridge.choice = join(packages, "no-such-file.zip");
  await page.getByRole("button", { name: "Open package" }).click();
  await expect(page.locator("#notice")).toContainText("The package could not be opened");
  await expect(lines(page)).toHaveCount(8);

  await open(page, bridge, "broken/zip-unsafe-path.zip");
  await expect(page.locator("#notice")).toBeEmpty();
  await expect(page.locator("#tree")).toContainText("can't be played");
  await expect(page.locator("#course iframe")).toHaveCount(0);
  await expect(page.locator("#log")).toContainText("No calls yet");
  await page.keyboard.press("Control+1");
  await expect(page.locator("#tree")).toBeFocused();
});

test("a course can ask a question and open a window of its own that finds the course's API", async ({ page, bridge }) => {
  await page.goto("/");
  await open(page, bridge, "good/single-sco.zip");
  await lessons(page).first().click();
  await expect(lines(page)).toHaveCount(8);
  const inside = page.frameLocator("#course iframe").frameLocator("iframe").locator("body");
  page.once("dialog", (dialog) => void dialog.accept());
  expect(await inside.evaluate(() => confirm("Carry on where you left off?"))).toBe(true);
  const opened = page.waitForEvent("popup");
  await inside.evaluate(() => void window.open("index.html"));
  expect(await (await opened).evaluate(() => typeof (window.opener.parent as any).API)).toBe("object");
});

const inPlayer = (page: Page) => page.frameLocator("#course iframe");
const opened = (page: Page) => page.locator("#log").getByText(/^Opened /);

test("SCORM 2004 lessons unlock, resume and start over by the course's rules", async ({ page, bridge }) => {
  await page.goto("/");
  await open(page, bridge, "good/unlocked-lesson-3rd.zip", packages2004);
  await lessons(page).nth(1).click();
  await expect(inPlayer(page).getByRole("status")).toContainText("Lesson 2");
  await expect(page.locator("#log")).toContainText("Navigation: open ITEM-2. Nothing opens");
  await expect(opened(page)).toHaveCount(0);

  await lessons(page).first().click();
  await expect(value(page, "cmi.success_status")).toHaveText("passed");
  await lessons(page).nth(1).click();
  await expect(opened(page).last()).toHaveText("Opened ITEM-2, attempt 1");
  await expect(value(page, "cmi.completion_status")).toHaveText("completed");

  // Starting over forgets that lesson 1 was passed.
  await page.getByRole("button", { name: "Start over" }).click();
  await expect(page.locator("#log").getByText("Navigation: open ITEM-2. Nothing opens")).toHaveCount(2);
});

for (const edition of ["2nd", "3rd", "4th"]) {
  test(`a SCORM 2004 ${edition} edition course moves on by itself`, async ({ page, bridge }) => {
    await page.goto("/");
    await open(page, bridge, `good/navigation-requests-${edition}.zip`, packages2004);
    await lessons(page).first().click();
    const log = page.locator("#log");
    await expect(log).toContainText("Navigation: continue. Opens ITEM-2");
    await expect(log).toContainText("Navigation: exitAll. Nothing opens");
    await expect(opened(page)).toHaveText(["Opened ITEM-1, attempt 1", "Opened ITEM-2, attempt 1"]);
    await expect(page.locator("#log .warning")).toHaveCount(0);
    await expect(inPlayer(page).getByRole("status")).not.toBeEmpty();
    const asked = lines(page).filter({ hasText: "adl.nav.request_valid.continue" });
    await expect(asked.nth(0)).toContainText('"true"');
    await expect(asked.nth(1)).toContainText(edition === "2nd" ? '"false"' : '"');
  });
}

test("the player's own buttons move through a SCORM 2004 course", async ({ page, bridge }) => {
  await page.goto("/");
  await open(page, bridge, "good/navigation-buttons.zip", packages2004);
  await lessons(page).first().click();
  const bar = inPlayer(page).getByRole("navigation", { name: "Course navigation" });
  await bar.getByRole("button", { name: "Previous" }).click();
  await expect(inPlayer(page).getByRole("status")).not.toBeEmpty();
  await expect(opened(page)).toHaveCount(1);

  await bar.getByRole("button", { name: "Continue" }).press("Enter");
  await expect(opened(page).last()).toHaveText("Opened ITEM-2, attempt 1");
  await expect(bar.getByRole("button", { name: "Continue" })).toBeVisible();
  await expect(bar.getByRole("button", { name: "Previous" })).toHaveCount(0);
  await bar.getByRole("button", { name: "Continue" }).click();
  await expect(opened(page).last()).toHaveText("Opened ITEM-3, attempt 1");
  const found = await new AxeBuilder({ page })
    .include("#course iframe")
    .exclude({ fromFrames: ["#course iframe", "iframe"] })
    // The window around the player has these.
    .disableRules(["landmark-one-main", "page-has-heading-one"])
    .analyze();
  expect(found.violations).toEqual([]);
  await bar.getByRole("button", { name: "Exit course" }).click();
  await expect(page.locator("#log")).toContainText("Navigation: exitAll. Nothing opens");
});

test("SCORM 2004 lessons share a data store", async ({ page, bridge }) => {
  await page.goto("/");
  await open(page, bridge, "good/shared-data.zip", packages2004);
  await lessons(page).first().click();
  await expect(lines(page)).toHaveCount(5);
  await lessons(page).nth(1).click();
  await expect(lines(page).filter({ hasText: "GetValue" })).toContainText('"Written in lesson 1"');
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`no accessibility problems are found while a course plays: ${colorScheme}`, async ({ page, bridge }) => {
    await page.emulateMedia({ colorScheme });
    await page.goto("/");
    await open(page, bridge, "broken/file-missing.zip");
    await lessons(page).first().click();
    await expect(lines(page)).toHaveCount(8);
    // The course's own accessibility is not Track's to check. The disabled rule is explained in window.spec.ts.
    const found = await new AxeBuilder({ page }).exclude("#course iframe").disableRules(["label-content-name-mismatch"]).analyze();
    expect(found.violations).toEqual([]);
  });
}

test("a report is saved as each type, by keyboard, with what was played", async ({ page, bridge }, info) => {
  await page.goto("/");
  const save = page.getByRole("button", { name: "Save report" });
  await expect(save).toBeHidden();
  await open(page, bridge, "broken/file-missing.zip");
  await lessons(page).first().click();
  await expect(lines(page)).toHaveCount(8);

  for (const type of ["html", "pdf", "json"]) {
    bridge.choice = info.outputPath(`report.${type}`);
    await page.keyboard.press("Control+s");
    await expect(page.locator("#saved")).toHaveText(`✓ The report was saved as report.${type}.`);
  }
  expect(readFileSync(info.outputPath("report.pdf"), "latin1")).toMatch(/^%PDF-/);
  const report = JSON.parse(readFileSync(info.outputPath("report.json"), "utf8"));
  expect(report).toMatchObject({ outcome: "fail", package: { name: "file-missing.zip" }, attempts: [{ calls: 7, results: { "cmi.core.score.raw": "90" } }] });

  bridge.choice = null;
  await save.click();
  await expect(save).toBeEnabled();
  await expect(save).toBeFocused();
  await expect(page.locator("#saved")).toBeEmpty();
  bridge.choice = info.outputPath("report.txt");
  await save.click();
  await expect(page.locator("#notice")).toContainText("must end in .html, .pdf or .json");
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`no accessibility problems are found in a report: ${colorScheme}`, async ({ page }, info) => {
    const file = info.outputPath("report.html");
    execFileSync("cargo", ["run", "--quiet", "--example", "report", "--", "--sample", join(packages, "broken/file-missing.zip"), file], {
      cwd: fileURLToPath(new URL("../../crates/report", import.meta.url)),
    });
    await page.emulateMedia({ colorScheme });
    await page.setViewportSize({ width: 320, height: 640 });
    await page.goto(pathToFileURL(file).href);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Test report: file-missing.zip");
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
    // At 320 pixels, which is a wide window zoomed to 400 percent, only the table may need sideways scrolling.
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(320);
  });
}
