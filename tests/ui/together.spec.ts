// The parts of Track on courses of every standard: play, scenarios, statements and the report in one go.
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { test as base, expect, type Page } from "@playwright/test";
import { zip } from "../../test-packages/zip.mjs";
import { steady } from "../app/steady.ts";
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

test("a scenario of clicks and checks works on a cmi5 course, and its statements are shown", async ({ page, bridge, folder }, info) => {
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
  // The course's four, and "launched" and "satisfied" from Track.
  await expect(rows).toHaveCount(6);
  await page.screenshot({ path: info.outputPath("cmi5.png") });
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

test("an xAPI course that never reports completion is told so in the window and the reports", async ({ page, bridge, folder }) => {
  bridge.choice = join(folder, "silent.zip");
  writeFileSync(
    bridge.choice,
    zip({
      "tincan.xml": `<tincan xmlns="http://projecttincan.com/tincan.xsd"><activities><activity id="https://example.com/silent" type="http://adlnet.gov/expapi/activities/course"><name>Silent</name><description lang="en-US">Silent</description><launch lang="en-US">index.html</launch></activity></activities></tincan>`,
      "index.html": `<!DOCTYPE html><html lang="en"><title>Silent</title><h1>Silent</h1><script>
        const query = new URLSearchParams(location.search);
        const statement = {
          id: crypto.randomUUID(),
          actor: JSON.parse(query.get("actor")),
          verb: { id: "http://adlnet.gov/expapi/verbs/experienced" },
          object: { id: query.get("activity_id") },
        };
        fetch(query.get("endpoint") + "statements?statementId=" + statement.id, {
          method: "PUT",
          headers: { Authorization: query.get("auth"), "X-Experience-API-Version": "1.0.3", "Content-Type": "application/json" },
          body: JSON.stringify(statement),
        });
      </script></html>`,
    }),
  );
  await page.getByRole("button", { name: "Open package" }).click();
  await expect(page.locator("#announce")).toHaveText(/^silent.zip is open. No problems/);
  await page.getByRole("combobox", { name: "Scenario" }).selectOption("Leave without finishing");
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await page.getByRole("button", { name: "Done" }).click();
  await expect(results(page)).toBeVisible({ timeout: 60_000 });

  const found = "no statement that the LMS stored says in its result whether the lesson is completed";
  const check = results(page).getByRole("row", { name: "The lesson counts as incomplete" });
  await expect(check).toContainText("Warning");
  await expect(check).toContainText(`Expected: completion is "incomplete"`);
  await expect(check).toContainText(`Found: ${found}`);
  await page.keyboard.press("Escape");

  const { scenarios } = await report(page, bridge, folder);
  expect(scenarios[0].outcome).toBe("warning");
  expect(scenarios[0].steps.at(-1)).toMatchObject({ outcome: "warning", actual: found });
  bridge.choice = join(folder, "report.html");
  await page.getByRole("button", { name: "Save report" }).click();
  await expect(page.locator("#saved")).toContainText("report.html");
  await page.goto(pathToFileURL(bridge.choice).href);
  await expect(page.locator("body")).toContainText(`Actual: ${found}.`);
});

test("Track marks the lesson that the course's rules open, not the one that was clicked", async ({ page, bridge }, info) => {
  await open(page, bridge, "scorm2004/good/navigation-buttons.zip");
  const marked = page.getByRole("treeitem", { selected: true });
  const lesson = page.getByLabel("Lesson", { exact: true });
  const shows = async (title: string) => {
    await expect(marked).toHaveText(title);
    await expect(lesson.locator("option:checked")).toHaveText(title);
    await expect(page.locator("#course iframe")).toHaveAttribute("title", title);
    await expect(page.locator("#announce")).toContainText(`Playing ${title}.`);
  };
  await page.getByRole("treeitem", { name: "Lesson 3" }).click();
  await shows("Lesson 1");
  await page.screenshot({ path: info.outputPath("rules.png") });
  await page.frameLocator("#course iframe").getByRole("button", { name: "Continue" }).click();
  await shows("Lesson 2");
});

test("a lesson that the course locks at first doesn't count against the course", async ({ page, bridge, folder }) => {
  await open(page, bridge, "scorm2004/good/unlocked-lesson-4th.zip");
  await page.getByLabel("Lesson", { exact: true }).selectOption("Lesson 2");
  await run(page, "First launch and clean exit");
  await expect(results(page).getByRole("row", { name: "Overall" })).toContainText("Locked at first");
  await page.keyboard.press("Escape");
  expect((await report(page, bridge, folder)).outcome).toBe("pass");
});

// Needs the built runner: TRACK_CLI=path/to/openstage-track-cli npm run test:ui
test("the command-line runner writes the same report as the window", async ({ page, bridge, folder }) => {
  const runner = process.env.TRACK_CLI;
  test.skip(!runner, "TRACK_CLI doesn't name the built runner");
  test.setTimeout(240_000);
  const courses = ["scorm12/good/single-sco", "scorm12/broken/file-missing", "scorm2004/good/navigation-buttons", "scorm2004/good/unlocked-lesson-4th", "cmi5/good/single-au", "cmi5/broken/runtime-no-terminated", "xapi/good/save-and-read-state"];
  for (const course of courses) {
    await test.step(course, async () => {
      await open(page, bridge, `${course}.zip`);
      await run(page, "First launch and clean exit");
      await page.keyboard.press("Escape");
      const ours = await report(page, bridge, folder);
      const file = join(folder, "runner.json");
      const done = spawnSync(runner!, [join(packages, `${course}.zip`), "--lesson", "1", "--scenario", "first-launch", "--report", file], { encoding: "utf8" });
      expect(done.status, done.stderr).toBe(ours.outcome === "fail" ? 1 : 0);
      const theirs = JSON.parse(readFileSync(file, "utf8"));
      // The bridge calls its version "test".
      expect(steady({ ...theirs, trackVersion: "" })).toEqual(steady({ ...ours, trackVersion: "" }));
    });
  }
});

test("the package tree shows the modules and blocks around the lessons", async ({ page, bridge }) => {
  // What a treeitem says of itself, indented by how deep it is.
  const outline = () =>
    page.getByRole("treeitem").evaluateAll((items) =>
      items.map((item) => {
        let depth = -1;
        for (let at: Element | null = item; at; at = at.parentElement!.closest('[role="treeitem"]')) depth++;
        return "  ".repeat(depth) + item.querySelector(".tree-label")!.textContent;
      }),
    );
  await open(page, bridge, "scorm12/good/multiple-scos.zip");
  expect(await outline()).toEqual(["multiple-scos.zip", "  Module 1", "    Lesson 1", "    Lesson 2", "  Handout"]);
  // A module only opens and closes. Its lessons play.
  const module = page.getByRole("treeitem", { name: "Module 1", exact: true });
  await module.click({ position: { x: 20, y: 8 } });
  await expect(module).toHaveAttribute("aria-expanded", "false");
  await expect(page.locator("#course iframe")).toHaveCount(0);
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(page.locator("#announce")).toContainText("Playing Lesson 2.");

  await open(page, bridge, "cmi5/good/blocks.zip");
  expect(await outline()).toEqual(["blocks.zip", "  Part 1", "    Section 1", "      Lesson 1", "    Lesson 2", "  Lesson 3"]);
});
