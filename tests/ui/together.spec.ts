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
        expect({ name, outcome: seen[1].outcome, attempts: seen[1].attempts, steps: seen[1].scenarios[0].steps.filter((step: { outcome: string }) => !["pass", "skipped"].includes(step.outcome)), warnings: seen[1].scenarios[0].warnings }).toMatchObject({ outcome: "pass", steps: [], warnings: [] });
      });
    }
  });
}
