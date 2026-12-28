import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import AxeBuilder from "@axe-core/playwright";
import { test as base, expect, type Page } from "@playwright/test";
import { Bridge, buildBridge } from "./bridge.ts";

const packages = fileURLToPath(new URL("../../test-packages", import.meta.url));

interface Expected {
  /** The requests that a course makes, as the call log names them. */
  sessions: Record<string, string[]>;
  packages: {
    package: string;
    inspection: { code: string; file: string | null; line: number | null }[];
    runtime: { code: string }[] | null;
    launches?: { item: string; session: string }[];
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
});

const open = async (page: Page, bridge: Bridge, name: string) => {
  bridge.choice = join(packages, name);
  await page.getByRole("button", { name: "Open package" }).click();
  await expect(page.locator("#announce")).toHaveText(new RegExp(`^${name.split("/").at(-1)} (is open|can't be played)`));
};
const lessons = (page: Page) => page.getByRole("treeitem").filter({ hasNot: page.getByRole("treeitem") });
const lines = (page: Page) => page.locator("#log tbody tr");
const statements = (page: Page) => page.locator("#statements tbody tr:not(.json):visible");
const focusedPane = (page: Page) => page.evaluate(() => document.activeElement?.closest(".pane")?.querySelector("h2")?.textContent);

/** Plays the first lesson of a package until it has made all its requests, and closes it. */
const playAll = async (page: Page, bridge: Bridge, name: string, requests: number) => {
  await open(page, bridge, name);
  await lessons(page).first().click();
  await expect(lines(page)).toHaveCount(1 + requests);
  await page.getByRole("button", { name: "Close course" }).click();
  await expect(lines(page).last()).toContainText("Course closed");
};

for (const standard of ["cmi5", "xapi"]) {
  test(`every ${standard} test package shows exactly the expected problems, before and while it plays`, async ({ page, bridge }) => {
    test.setTimeout(180_000);
    const expected = JSON.parse(readFileSync(join(packages, standard, "expected.json"), "utf8")) as Expected;
    await page.goto("/");
    for (const { package: name, inspection, runtime, launches } of expected.packages) {
      await test.step(name, async () => {
        await open(page, bridge, `${standard}/${name}`);
        await expect(page.locator("#problems-heading")).toHaveText(`Problems (${inspection.length})`);
        if (runtime === null || !launches) return;

        await expect(lessons(page)).toHaveCount(launches.length);
        for (const [at, { session }] of launches.entries()) {
          const before = await lines(page).count();
          const requests = expected.sessions[session];
          await lessons(page).nth(at).click();
          if (name === "good/own-window.zip") {
            const popup = page.waitForEvent("popup");
            await page.frameLocator("#course iframe").getByRole("button", { name: "Open the course" }).click();
            const course = await popup;
            await expect(lines(page)).toHaveCount(before + 1 + requests.length);
            await course.close();
          } else {
            await expect(page.frameLocator("#course iframe").frameLocator("iframe").locator("body")).toHaveAttribute("data-done", "true");
            await expect(lines(page)).toHaveCount(before + 1 + requests.length);
            await page.getByRole("button", { name: "Close course" }).click();
          }
          await expect(lines(page).last()).toContainText("Course closed");
          const made = await lines(page).evaluateAll((all) => all.map((row) => row.querySelectorAll("td")[2].firstChild?.textContent));
          expect(made.slice(before + 1, -1)).toEqual(requests);
        }
        const warnings = await page.locator("#log .warning").allTextContents();
        expect(warnings.map((text) => /\(([\w-]+)\)$/.exec(text)?.[1])).toEqual(runtime.map(({ code }) => code));
      });
    }
  });
}

test("statements are listed, filtered, shown as JSON and exported", async ({ page, bridge }, info) => {
  await page.goto("/");
  await expect(page.getByRole("button", { name: "Statements" })).toBeHidden();
  await playAll(page, bridge, "cmi5/broken/runtime-no-duration.zip", 6);
  await page.getByRole("button", { name: "Statements" }).click();
  await expect(page.locator("#log-heading")).toHaveText("Statements");
  await expect(page.locator("#log")).toBeHidden();
  const verbs = async () => (await statements(page).evaluateAll((rows) => rows.map((row) => row.querySelectorAll("td")[3].firstChild?.textContent)));
  expect(await verbs()).toEqual(["launched", "initialized", "completed", "terminated"]);
  await expect(statements(page).nth(0)).toContainText("Written by Track as the LMS");
  await expect(statements(page).nth(1)).toContainText("✓ Valid");
  await expect(statements(page).nth(2)).toContainText("✗ Refused");
  await expect(statements(page).nth(2)).toContainText("(duration-missing)");

  const json = page.getByRole("button", { name: "JSON of statement 3" });
  await json.press("Enter");
  await expect(json).toHaveAttribute("aria-expanded", "true");
  await expect(page.locator("#statements pre")).toContainText('"completion": true');

  await page.getByLabel("Verb", { exact: true }).selectOption({ label: "initialized" });
  expect(await verbs()).toEqual(["initialized"]);
  await expect(page.locator("#statements pre")).toBeHidden();
  await expect(page.locator("#statement-count")).toHaveText("1 of 4 statements");
  await page.getByLabel("From (UTC)").fill("2099-01-01T00:00:01");
  expect(await verbs()).toEqual([]);
  await expect(page.getByRole("button", { name: "Export JSON" })).toBeDisabled();
  await page.getByRole("button", { name: "Clear filters" }).click();
  await page.getByLabel("Actor").selectOption({ index: 1 });
  expect(await verbs()).toHaveLength(4);

  // Cancelling the dialog saves nothing and says nothing.
  await page.getByRole("button", { name: "Export JSON" }).click();
  await expect(page.locator("#notice")).toBeEmpty();
  bridge.saveAs = info.outputPath("statements.json");
  await page.getByRole("button", { name: "Export JSON" }).click();
  await expect(page.locator("#saved")).toHaveText("✓ 3 statements were saved.");
  const saved = JSON.parse(readFileSync(bridge.saveAs, "utf8"));
  expect(saved.map((statement: any) => statement.verb.id.split("/").at(-1))).toEqual(["launched", "initialized", "terminated"]);

  // The next package starts with an empty list, and one without statements has no such view.
  await open(page, bridge, "xapi/good/single-activity.zip");
  await expect(page.locator("#statements")).toContainText("No statements yet");
  await expect(page.getByLabel("Actor").locator("option")).toHaveCount(1);
  await open(page, bridge, "scorm12/good/single-sco.zip");
  await expect(page.getByRole("button", { name: "Statements" })).toBeHidden();
  await expect(page.locator("#log")).toBeVisible();
});

test("the statements can be reached by keyboard, also from inside the course", async ({ page, bridge }) => {
  await page.goto("/");
  await open(page, bridge, "xapi/good/single-activity.zip");
  await lessons(page).first().click();
  await expect(lines(page)).toHaveCount(4);
  await page.getByRole("button", { name: "Statements" }).press("Enter");
  await expect(statements(page)).toHaveCount(3);
  const inside = page.frameLocator("#course iframe").frameLocator("iframe").locator("body");
  await inside.evaluate((body) => {
    body.tabIndex = 0;
    body.focus();
  });
  await page.keyboard.press("Control+4");
  await expect.poll(() => focusedPane(page)).toBe("Statements");
  await expect(page.locator("#statements")).toBeFocused();
});

test("starting over begins a new registration", async ({ page, bridge }) => {
  await page.goto("/");
  await open(page, bridge, "cmi5/good/single-au.zip");
  await lessons(page).first().click();
  await expect(lines(page)).toHaveCount(8);
  const registration = page.locator("#data").getByRole("row", { name: "cmi5.registration" }).getByRole("cell");
  const first = await registration.textContent();
  await page.getByRole("button", { name: "Start over" }).click();
  await expect(lines(page)).toHaveCount(17);
  await expect(page.locator("#log")).toContainText(", attempt 2");
  expect(await registration.textContent()).not.toBe(first);
  await expect(page.locator("#log .warning")).toHaveCount(0);
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`the statements have no accessibility problems: ${colorScheme}`, async ({ page, bridge }) => {
    await page.emulateMedia({ colorScheme });
    await page.goto("/");
    await playAll(page, bridge, "cmi5/broken/runtime-no-duration.zip", 6);
    await page.getByRole("button", { name: "Statements" }).click();
    await page.getByRole("button", { name: "JSON of statement 3" }).click();
    const found = await new AxeBuilder({ page }).disableRules(["label-content-name-mismatch"]).analyze();
    expect(found.violations).toEqual([]);
  });
}
