// cmi5 lessons on another website, in a course structure that comes without a zip.
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test as base, expect, type Page } from "@playwright/test";
import { courseStructure, lessonFiles } from "../../test-packages/build-xapi.mjs";
import { startWebsite, type Website } from "../app/website.ts";
import { Bridge, buildBridge } from "./bridge.ts";

const test = base.extend<{ bridge: Bridge; site: Website; open: (structure: string) => Promise<void> }>({
  bridge: async ({ page }, use) => {
    const bridge = new Bridge();
    await bridge.attach(page);
    await page.goto("/");
    await use(bridge);
    await bridge.stop();
  },
  site: async ({}, use) => {
    const site = await startWebsite({ ...lessonFiles(), "silent.html": "<h1>Nothing happens here</h1>" });
    await use(site);
    site.stop();
  },
  open: async ({ page, bridge }, use) => {
    const folder = mkdtempSync(join(tmpdir(), "track-test-"));
    await use(async (structure) => {
      bridge.choice = join(folder, "cmi5.xml");
      writeFileSync(bridge.choice, structure);
      await page.getByRole("button", { name: "Open package" }).click();
      await expect(page.locator("#announce")).toHaveText(/^cmi5.xml (is open|can't be played)/);
    });
    rmSync(folder, { recursive: true });
  },
});

test.beforeAll(async () => {
  test.setTimeout(600_000);
  await buildBridge();
});

const lines = (page: Page) => page.locator("#log tbody tr");
const lesson = (page: Page) => page.getByRole("treeitem", { name: /^Lesson 1/ });

test("a lesson on another website plays, reports and passes a scenario", async ({ page, site, open }) => {
  await open(courseStructure(`${site.origin}/index.html`));
  await expect(page.locator("#problems-heading")).toHaveText("Problems (0)");
  await expect(lesson(page)).toHaveText(`Lesson 1 (on ${new URL(site.origin).host})`);
  await lesson(page).click();
  await expect(page.frameLocator("#course iframe").frameLocator("iframe").locator("body")).toHaveAttribute("data-done", "true");
  await expect(lines(page)).toHaveCount(8);
  await page.getByRole("button", { name: "Close course" }).click();
  await expect(lines(page).last()).toContainText("Course closed");
  await expect(page.locator("#log .warning")).toHaveCount(0);
  await expect(page.locator("#data")).toContainText("cmi5.course.satisfied");

  await page.getByRole("combobox", { name: "Scenario" }).selectOption("First launch and clean exit");
  await page.getByRole("button", { name: "Run", exact: true }).click();
  const results = page.getByRole("dialog", { name: /^Results/ });
  await expect(results.getByRole("row", { name: "Overall" })).toContainText("Pass", { timeout: 60_000 });
});

test("a website may send the browser on to another one", async ({ page, site, open }) => {
  const first = await startWebsite({ start: `${site.origin}/index.html` });
  await open(courseStructure(`${first.origin}/start`));
  await lesson(page).click();
  await expect(lines(page)).toHaveCount(8);
  await expect(page.locator("#log .warning")).toHaveCount(0);
  first.stop();
});

test("a page that never reports gets a hint that fits another website", async ({ page, site, open }) => {
  await open(courseStructure(`${site.origin}/silent.html`));
  await lesson(page).click();
  await expect(page.frameLocator("#course iframe").frameLocator("iframe").locator("h1")).toBeVisible();
  await page.getByRole("button", { name: "Close course" }).click();
  await expect(page.locator("#log .warning")).toContainText(`The lesson is on ${site.origin}, so first check that its page opened`);
});

test("a website that can't be reached gets words, and earlier results are marked as such", async ({ page, site, open }) => {
  const { host } = new URL(site.origin);
  const note = page.frameLocator("#course iframe").getByRole("status");
  const data = page.locator("#data");
  await open(courseStructure(`${site.origin}/index.html`));
  await lesson(page).click();
  await expect(lines(page)).toHaveCount(8);
  await page.getByRole("button", { name: "Close course" }).click();
  await expect(lines(page).last()).toContainText("Course closed");
  await expect(data).toContainText("cmi5.completed");
  await expect(data).not.toContainText("Not from this visit");

  site.stop();
  await lesson(page).click();
  await expect(data).toContainText("Not from this visit");
  await expect(note).toContainText(`${host} can't be reached`, { timeout: 10_000 });
  await page.screenshot({ path: "test-results/unreachable-website.png" });
  await page.getByRole("button", { name: "Close course" }).click();
  await expect(lines(page).last()).toContainText("Course closed");
  await expect(data).toContainText("Not from this visit");
});

test("the note about a silent lesson goes away when the lesson reports", async ({ page, open }) => {
  const late = `<h1>Late</h1><script>setTimeout(() => fetch(new URLSearchParams(location.search).get("fetch"), { method: "POST" }), 7000)</script>`;
  const site = await startWebsite({ "late.html": late });
  const note = page.frameLocator("#course iframe").getByRole("status");
  await open(courseStructure(`${site.origin}/late.html`));
  await lesson(page).click();
  await expect(note).toContainText("has not sent anything", { timeout: 10_000 });
  await expect(note).toHaveText("", { timeout: 10_000 });
  site.stop();
});

test("a course structure without a zip can't use files, or addresses that are not web pages", async ({ page, open }) => {
  await open(courseStructure("index.html"));
  await expect(page.locator("#announce")).toHaveText(/can't be played/);
  await expect(page.locator("#problems")).toContainText("Give the whole address");
  await open(courseStructure("javascript:alert(1)"));
  await lesson(page).click();
  await expect(page.locator("#notice")).toHaveText(/can't be played: its address begins with "javascript:"/);
});
