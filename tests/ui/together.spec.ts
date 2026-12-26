// The parts of Track on courses of every standard: play, scenarios, statements and the report in one go.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { test as base, expect, type Page } from "@playwright/test";
import { Bridge, buildBridge } from "./bridge.ts";

const packages = fileURLToPath(new URL("../../test-packages", import.meta.url));
const STANDARDS = ["scorm12", "scorm2004", "cmi5", "xapi"];

const test = base.extend<{ bridge: Bridge; folder: string }>({
  folder: async ({}, use) => {
    const folder = mkdtempSync(join(tmpdir(), "track-test-"));
    await use(folder);
    rmSync(folder, { recursive: true });
  },
  bridge: async ({ page }, use) => {
    const bridge = new Bridge();
    await bridge.attach(page);
    await page.goto("/");
    await use(bridge);
    await bridge.stop();
  },
});

// Each test has a program of its own.
test.describe.configure({ mode: "parallel" });

test.beforeAll(async () => {
  test.setTimeout(600_000);
  await buildBridge();
});

const results = (page: Page) => page.getByRole("dialog", { name: /^Results/ });
const lines = (page: Page) => page.locator("#log tbody tr");

async function open(page: Page, bridge: Bridge, name: string) {
  bridge.choice = join(packages, name);
  await page.getByRole("button", { name: "Open package" }).click();
  await expect(page.locator("#announce")).toHaveText(new RegExp(`^${name.split("/").at(-1)} is open`));
}

async function run(page: Page, scenario: string) {
  await page.getByRole("combobox", { name: "Scenario" }).selectOption(scenario);
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(results(page)).toBeVisible({ timeout: 60_000 });
}

async function report(page: Page, bridge: Bridge, folder: string) {
  bridge.choice = join(folder, "report.json");
  await page.getByRole("button", { name: "Save report" }).click();
  await expect(page.locator("#saved")).toHaveText("✓ The report was saved as report.json.");
  return JSON.parse(readFileSync(bridge.choice, "utf8"));
}

async function addScenario(page: Page, bridge: Bridge, folder: string, scenario: { id: string; name: string; [field: string]: unknown }) {
  bridge.choice = join(folder, `${scenario.id}.json`);
  writeFileSync(bridge.choice, JSON.stringify(scenario));
  await page.getByRole("button", { name: "Add file" }).click();
  await expect(page.getByRole("combobox", { name: "Scenario" })).toHaveValue(scenario.id);
}

/** What must be the same in two runs: everything but clock times, server addresses and identifiers made for each launch. */
const steady = (value: unknown): unknown =>
  JSON.parse(
    JSON.stringify(value, (key, inner) => (["time", "created"].includes(key) ? undefined : inner))
      .replaceAll(/[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}/g, "ID")
      .replaceAll(/127\.0\.0\.1:\d+\/[0-9a-f]{32}/g, "SERVER")
      .replaceAll(/\d{4}-\d\d-\d\dT[\d:.]+Z/g, "TIME"),
  );

for (const standard of STANDARDS) {
  test(`every good ${standard} package plays, passes a scenario twice with the same results, and reports clean`, async ({ page, bridge, folder }) => {
    test.setTimeout(240_000);
    const { packages: all } = JSON.parse(readFileSync(join(packages, standard, "expected.json"), "utf8")) as { packages: { package: string }[] };
    for (const { package: name } of all.filter((entry) => entry.package.startsWith("good/"))) {
      await test.step(name, async () => {
        await open(page, bridge, `${standard}/${name}`);
        await page.getByRole("treeitem").filter({ hasNot: page.getByRole("treeitem") }).first().click();
        if (name === "good/own-window.zip" && standard === "cmi5") await page.frameLocator("#course iframe").getByRole("button", { name: "Open the course" }).click();
        await expect(lines(page).nth(1)).toBeVisible();
        await page.waitForTimeout(500);
        await page.getByRole("button", { name: "Close course" }).click();
        await expect(lines(page).last()).toContainText("Course closed");

        const seen = [];
        for (let time = 0; time < 2; time++) {
          await run(page, "First launch and clean exit");
          await page.keyboard.press("Escape");
          seen.push(await report(page, bridge, folder));
        }
        expect(steady(seen[1].scenarios)).toEqual(steady(seen[0].scenarios));
        const { outcome, attempts, scenarios } = seen[1];
        const steps = scenarios[0].steps.filter((step: { outcome: string }) => !["pass", "skipped"].includes(step.outcome)).map((step: { text: string }) => step.text);
        // This one reads and writes every other element, but leaves its status to the LMS. The scenario is right to say so.
        const silent = name === "good/every-element.zip" && standard === "scorm2004";
        expect({ outcome, steps, warnings: scenarios[0].warnings, played: attempts.map((attempt: { outcome: string; problems: unknown[] }) => [attempt.outcome, attempt.problems]) }).toEqual({
          outcome: silent ? "warning" : "pass",
          steps: silent ? ["The course reports a completion status itself"] : [],
          warnings: [],
          played: attempts.map(() => ["pass", []]),
        });
      });
    }
  });
}

test("a scenario of clicks and checks works on a cmi5 course, and its statements are shown", async ({ page, bridge, folder }) => {
  await open(page, bridge, "cmi5/good/single-au.zip");
  await expect(page.locator("#profiles")).toBeHidden();
  const check = (name: string, that: unknown) => ({ do: "check", name, that, seconds: 5 });
  await addScenario(page, bridge, folder, {
    id: "cmi5-outcome",
    name: "cmi5 outcome",
    steps: [
      { do: "open" },
      check("It begins", { called: { function: "initialize" } }),
      check("It ends", { called: { function: "terminate" } }),
      check("Completed", { value: { element: "completion", is: "completed" } }),
      check("Passed", { value: { element: "success", is: "passed" } }),
      check("Score", { value: { element: "score", atLeast: "masteryScore" } }),
      { do: "close" },
      check("Still passed", { value: { element: "success", is: "passed" } }),
      check("Commit is not a thing", { called: { function: "commit" } }),
      check("Says goodbye", { notWarned: ["finish-missing"] }),
      { do: "open", attempt: "new" },
      { do: "close", abrupt: true },
      check("Starting over forgot the first try", { value: { element: "entry", empty: true } }),
    ],
  });
  await run(page, "cmi5 outcome");
  await page.keyboard.press("Escape");
  const { scenarios } = await report(page, bridge, folder);
  const outcomes = scenarios[0].steps.filter((step: { check: boolean }) => step.check).map((step: { text: string; outcome: string }) => [step.text, step.outcome]);
  expect(outcomes).toEqual([
    ["It begins", "pass"],
    ["It ends", "pass"],
    ["Completed", "pass"],
    ["Passed", "pass"],
    ["Score", "pass"],
    ["Still passed", "pass"],
    ["Commit is not a thing", "skipped"],
    ["Says goodbye", "pass"],
    ["Starting over forgot the first try", "skipped"],
  ]);
  // The list has the statements of the run, then those of the lesson played by hand.
  await page.getByRole("button", { name: "Statements" }).click();
  const rows = page.locator("#statements tbody tr");
  await expect(rows.filter({ hasText: "launched" })).toHaveCount(2);
  await page.getByRole("treeitem").last().click();
  await expect(rows.filter({ hasText: "launched" })).toHaveCount(1);
});

test("a course that crashes is not blamed for what the crash cut off", async ({ page, bridge, folder }) => {
  await open(page, bridge, "cmi5/broken/runtime-no-terminated.zip");
  await addScenario(page, bridge, folder, { id: "crash", name: "Crash", steps: [{ do: "open" }, { do: "wait", seconds: 1 }, { do: "close", abrupt: true }] });
  await run(page, "Crash");
  await expect(results(page).getByRole("row", { name: "Overall" })).toContainText("Pass");
});

test("a scenario that needs what a standard lacks says so instead of failing", async ({ page, bridge }) => {
  await open(page, bridge, "xapi/good/single-activity.zip");
  await page.getByRole("combobox", { name: "Scenario" }).selectOption("Time limit reached");
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await expect(page.locator("#notice")).toHaveText("The scenario can't run: it sets a time limit, and xAPI has nothing to tell a course about that.");
});
