import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import AxeBuilder from "@axe-core/playwright";
import { test as base, expect, type Page } from "@playwright/test";
import { zip } from "../../test-packages/zip.mjs";
import { Bridge, buildBridge } from "./bridge.ts";

const lesson = (name: string) => readFileSync(fileURLToPath(new URL(`lesson/${name}`, import.meta.url)), "utf8");

const test = base.extend<{ bridge: Bridge; folder: string }>({
  folder: async ({}, use) => {
    const folder = mkdtempSync(join(tmpdir(), "track-test-"));
    await use(folder);
    rmSync(folder, { recursive: true });
  },
  // Every test starts with the lesson open, also one that doesn't mention the bridge.
  bridge: [async ({ page, folder }, use) => {
    const bridge = new Bridge();
    await bridge.attach(page);
    bridge.choice = join(folder, "ladders.zip");
    writeFileSync(bridge.choice, zip({ "imsmanifest.xml": lesson("imsmanifest.xml"), "index.html": lesson("index.html") }));
    await page.goto("/");
    await page.getByRole("button", { name: "Open package" }).click();
    await expect(page.locator("#announce")).toHaveText(/^ladders.zip is open. No problems/);
    await use(bridge);
    await bridge.stop();
  }, { auto: true }],
});

test.beforeAll(async () => {
  test.setTimeout(600_000);
  await buildBridge();
});

const bar = (page: Page) => page.getByRole("region", { name: "Scenario" });
const course = (page: Page) => page.frameLocator("#course iframe").frameLocator("iframe").frameLocator("iframe");
const results = (page: Page) => page.getByRole("dialog", { name: /^Results/ });

async function run(page: Page, scenario: string, profiles: string[] = ["Follows the standard"], button = "Run") {
  await page.getByRole("combobox", { name: "Scenario" }).selectOption(scenario);
  if ((await bar(page).getByRole("checkbox").count()) === 0) await bar(page).locator("summary").click();
  for (const box of await bar(page).getByRole("checkbox").all()) {
    const name = await box.evaluate((input: HTMLInputElement) => input.labels![0].textContent!);
    await box.setChecked(profiles.includes(name));
  }
  await page.keyboard.press("Escape");
  await bar(page).getByRole("button", { name: button, exact: true }).click();
}

/** Each check's words for every profile, by the check's name. */
async function table(page: Page): Promise<Record<string, string[]>> {
  await expect(results(page)).toBeVisible({ timeout: 60_000 });
  const rows = await results(page)
    .locator("tbody tr")
    .evaluateAll((all) => all.map((row) => [row.querySelector("th")!.textContent!, [...row.querySelectorAll("td")].map((cell) => cell.querySelector("strong")?.textContent ?? cell.textContent!)] as const));
  return Object.fromEntries(rows);
}
const addFile = async (page: Page, bridge: Bridge, path: string, content: unknown) => {
  writeFileSync(path, typeof content === "string" ? content : JSON.stringify(content));
  bridge.choice = path;
  await bar(page).getByRole("button", { name: "Add file" }).click();
};

test("a scenario with no person in it runs and passes", async ({ page }) => {
  await run(page, "First launch and clean exit");
  const checks = await table(page);
  expect(checks["Overall"]).toEqual(["✓ Pass"]);
  expect(Object.values(checks).flat().every((text) => text === "✓ Pass")).toBe(true);
  await expect(results(page).getByRole("button", { name: "Save scenario with my clicks" })).toBeHidden();
  await page.keyboard.press("Escape");
  await expect(page.locator("#log")).toContainText("Opened LESSON, attempt 1");
  await expect(bar(page).getByRole("button", { name: "Replay" })).toBeDisabled();
});

test("what the learner does once is repeated for every other profile, and on replay", async ({ page }) => {
  test.setTimeout(90_000);
  const profiles = ["Follows the standard", "Strict", "Core features only"];
  await run(page, "Finish with a pass", profiles);
  await expect(page.locator("#turn")).toContainText("Finish the lesson");
  await course(page).getByRole("button", { name: "Next" }).click();
  await course(page).getByRole("button", { name: "Next" }).click();
  await course(page).getByText("Concrete").click();
  await course(page).getByLabel("Steps up for each step out").pressSequentially("4");
  // By keyboard, because the browser marks what Playwright's own selectOption does as not done by a person.
  await course(page).getByLabel("Hold on with").press("b");
  await course(page).getByRole("button", { name: "Check my answers" }).click();
  await expect(course(page).getByText("You have finished")).toBeVisible();
  await page.keyboard.press("Control+5");
  await expect(page.getByRole("button", { name: "Done" })).toBeFocused();
  await page.keyboard.press("Enter");

  const first = await table(page);
  expect(first["Overall"]).toEqual(["✓ Pass", "✓ Pass", "✓ Pass"]);
  expect(first["The lesson counts as passed"]).toEqual(["✓ Pass", "✓ Pass", "✓ Pass"]);
  expect(first["The score reaches the mastery score"]).toEqual(["✓ Pass", "✓ Pass", "✓ Pass"]);
  expect(first["The progress reaches the completion threshold"][0]).toBe("– Does not apply");
  await expect(results(page)).toContainText('SCORM 1.2 has no "progress"');
  await page.keyboard.press("Escape");

  await run(page, "Finish with a pass", profiles, "Replay");
  expect(await table(page)).toEqual(first);
});

/** The same lesson, in a SCORM 2004 package. */
const manifest2004 = () =>
  lesson("imsmanifest.xml")
    .replace("http://www.imsproject.org/xsd/imscp_rootv1p1p2", "http://www.imsglobal.org/xsd/imscp_v1p1")
    .replace("http://www.adlnet.org/xsd/adlcp_rootv1p2", "http://www.adlnet.org/xsd/adlcp_v1p3")
    .replace("<schemaversion>1.2<", "<schemaversion>2004 4th Edition<")
    .replace("adlcp:scormtype", "adlcp:scormType")
    .replace(
      "<adlcp:masteryscore>80</adlcp:masteryscore>",
      `<sequencing xmlns="http://www.imsglobal.org/xsd/imsss"><objectives><primaryObjective objectiveID="PASS" satisfiedByMeasure="true">
        <minNormalizedMeasure>0.8</minNormalizedMeasure></primaryObjective></objectives></sequencing>`,
    );

test("the same scenarios run on a SCORM 2004 lesson", async ({ page, bridge, folder }) => {
  test.setTimeout(120_000);
  bridge.choice = join(folder, "ladders2004.zip");
  writeFileSync(bridge.choice, zip({ "imsmanifest.xml": manifest2004(), "index.html": lesson("index.html") }));
  await page.getByRole("button", { name: "Open package" }).click();
  await expect(page.locator("#announce")).toHaveText(/^ladders2004.zip is open. No problems/);
  const profiles = ["Follows the standard", "Strict", "Core features only"];

  await run(page, "Finish with a pass", profiles);
  await expect(page.locator("#turn")).toContainText("Finish the lesson");
  await course(page).getByRole("button", { name: "Next" }).click();
  await course(page).getByRole("button", { name: "Next" }).click();
  await course(page).getByText("Concrete").click();
  await course(page).getByLabel("Steps up for each step out").pressSequentially("4");
  await course(page).getByLabel("Hold on with").press("b");
  await course(page).getByRole("button", { name: "Check my answers" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  const passed = await table(page);
  for (const check of ["Overall", "The lesson counts as passed", "The score reaches the mastery score"]) {
    expect(passed[check]).toEqual(["✓ Pass", "✓ Pass", "✓ Pass"]);
  }
  await page.keyboard.press("Escape");

  // It asks for a saved place before there is one, which SCORM 2004 answers with an error.
  await run(page, "First launch and clean exit", ["Strict"]);
  expect((await table(page))["Overall"]).toEqual(["✓ Pass"]);
  await page.keyboard.press("Escape");

  await run(page, "Leave partway and resume", profiles);
  await expect(page.locator("#turn")).toContainText("Go partway");
  await course(page).getByRole("button", { name: "Next" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  expect((await table(page))["Overall"]).toEqual(["✓ Pass", "✓ Pass", "✓ Pass"]);
});

test("resuming fails only where the LMS cuts off the saved text", async ({ page, bridge, folder }) => {
  test.setTimeout(90_000);
  const click = { do: "click", target: "text=Next" };
  await addFile(page, bridge, join(folder, "long.json"), {
    id: "long",
    name: "Resume with a lot to save",
    course: { launchData: "long" },
    steps: [
      { do: "open" },
      click,
      { do: "close" },
      { do: "open" },
      { do: "check", name: "The second page is back", that: { screen: { shows: ["Set the angle"] } } },
    ],
  });
  await expect(page.locator("#announce")).toHaveText("Resume with a lot to save was added and chosen.");
  await run(page, "Resume with a lot to save", ["Follows the standard", "Strict", "Lenient", "Cuts long text"]);
  const checks = await table(page);
  expect(checks["The second page is back"]).toEqual(["✓ Pass", "✖ Fail", "✓ Pass", "✖ Fail"]);
  expect(checks["Overall"]).toEqual(["⚠ Warning", "✖ Fail", "⚠ Warning", "✖ Fail"]);
  await expect(results(page)).toContainText("Values that these systems saved differently");
  await expect(results(page)).toContainText("(value-too-long)");

  await page.keyboard.press("Escape");
  await run(page, "First launch and clean exit");
  await table(page);
  await page.keyboard.press("Escape");
  bridge.choice = join(folder, "report.html");
  await page.getByRole("button", { name: "Save report" }).click();
  await expect(page.locator("#saved")).toContainText("report.html");
  // Both runs are in the report, and neither counts as played by hand.
  await page.goto(pathToFileURL(bridge.choice).href);
  const cells = await page.locator("tbody tr").evaluateAll((rows) => rows.map((row) => [...row.children].map((cell) => cell.textContent)));
  expect(cells).toEqual([
    ["Resume with a lot to save", "⚠\ufe0e Warning", "✖\ufe0e Failed", "⚠\ufe0e Warning", "✖\ufe0e Failed"],
    ["First launch and clean exit", "✓ Passed", "Not run", "Not run", "Not run"],
  ]);
  await expect(page.getByText("No lesson was played by hand.")).toBeVisible();
});

test("a recorded scenario can be saved and then runs by itself", async ({ page, bridge, folder }) => {
  await run(page, "Leave partway and resume");
  await expect(page.locator("#turn")).toBeVisible();
  await course(page).getByRole("button", { name: "Next" }).click();
  await page.getByRole("button", { name: "Done" }).click();
  expect((await table(page))["Overall"]).toEqual(["✓ Pass"]);

  bridge.choice = join(folder, "saved.json");
  await results(page).getByRole("button", { name: "Save scenario with my clicks" }).click();
  await expect(results(page)).toBeHidden();
  await expect(page.locator("#saved")).toHaveText("✓ The scenario was saved and added to the list of scenarios.");
  const saved = JSON.parse(readFileSync(bridge.choice, "utf8"));
  const { actions } = saved.steps.find((step: { do: string }) => step.do === "learner");
  expect(actions).toContainEqual({ do: "click", target: expect.stringContaining("button"), label: "Next" });
  await run(page, "Leave partway and resume (recorded)");
  expect((await table(page))["The lesson opens where the learner left it"]).toEqual(["✓ Pass"]);
});

test("a run can be stopped, and a lesson can't be played by hand meanwhile", async ({ page }) => {
  await run(page, "Finish with a pass");
  await expect(page.locator("#turn")).toBeVisible();
  await page.getByRole("treeitem", { name: "Ladders" }).last().click();
  await expect(page.locator("#notice")).toContainText("a scenario is running, so stop it first");
  await expect(page.locator("#turn")).toBeVisible();
  await bar(page).getByRole("button", { name: "Stop" }).click();
  expect((await table(page))["Overall"]).toEqual(["■ Stopped"]);
  await page.keyboard.press("Escape");
  await page.getByRole("treeitem", { name: "Ladders" }).last().click();
  await expect(page.locator("#log")).toContainText("LMSInitialize");
  await expect(page.locator("#log tbody tr").first()).toContainText("Opened LESSON, attempt 1");
  await expect(page.locator("#notice")).toBeEmpty();
});

test("a file with a mistake is refused with a reason", async ({ page, bridge, folder }) => {
  await addFile(page, bridge, join(folder, "bad.json"), { id: "bad", name: "Bad", steps: [{ do: "open" }, { do: "check", name: "x", that: { value: { element: "score" } } }] });
  await expect(page.locator("#notice")).toContainText('step 2: "value" needs exactly one test');
  await addFile(page, bridge, join(folder, "bad.json"), "{");
  await expect(page.locator("#notice")).toContainText("not valid JSON");
  await addFile(page, bridge, join(folder, "bad.json"), { id: "strict", name: "Mine", behavior: {} });
  await expect(page.locator("#notice")).toContainText("belongs to one that comes with Track");
});

test("an action that finds nothing ends the run with a reason", async ({ page, bridge, folder }) => {
  const steps = [{ do: "open" }, { do: "click", target: "#absent" }, { do: "check", name: "Later", that: { noErrors: true } }];
  await addFile(page, bridge, join(folder, "absent.json"), { id: "absent", name: "Absent", steps });
  await run(page, "Absent");
  const checks = await table(page);
  expect(checks["Overall"]).toEqual(["✖ Fail"]);
  expect(checks["Later"]).toEqual(["Not reached"]);
  await expect(results(page)).toContainText('Nothing on screen matches "#absent"');
});

for (const colorScheme of ["light", "dark"] as const) {
  test(`no accessibility problems are found in the scenario bar and results: ${colorScheme}`, async ({ page }) => {
    await page.emulateMedia({ colorScheme });
    // Explained in window.spec.ts. The course's own accessibility is not Track's to check.
    const problems = async () => (await new AxeBuilder({ page }).exclude("#course iframe").disableRules(["label-content-name-mismatch"]).analyze()).violations;
    await bar(page).locator("summary").click();
    expect(await problems()).toEqual([]);
    await run(page, "Finish with a fail", ["Follows the standard", "Strict"]);
    await expect(page.locator("#turn")).toBeVisible();
    expect(await problems()).toEqual([]);
    await page.getByRole("button", { name: "Done" }).click();
    expect((await table(page))["The lesson counts as failed"]).toEqual(["⚠ Warning", "⚠ Warning"]);
    expect(await problems()).toEqual([]);
  });
}
