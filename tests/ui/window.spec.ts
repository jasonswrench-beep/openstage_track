import AxeBuilder from "@axe-core/playwright";
import { expect, type Page, test } from "@playwright/test";

const PANES = ["Package", "Course", "Learner data", "Call log"];

const focusedPane = (page: Page) => page.evaluate(() => document.activeElement?.closest(".pane")?.querySelector("h2")?.textContent);
const theme = (page: Page) => page.evaluate(() => document.documentElement.dataset.theme);

test("the window has four panes", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator(".pane h2")).toHaveText(PANES);
  for (const name of PANES) await expect(page.getByRole("region", { name })).toBeVisible();
});

test("F6 and Ctrl with a number move between the panes", async ({ page }) => {
  await page.goto("/");
  for (const name of [...PANES, PANES[0]]) {
    await page.keyboard.press("F6");
    expect(await focusedPane(page)).toBe(name);
  }
  await page.keyboard.press("Shift+F6");
  expect(await focusedPane(page)).toBe("Call log");
  for (const [at, name] of PANES.entries()) {
    await page.keyboard.press(`Control+${at + 1}`);
    expect(await focusedPane(page)).toBe(name);
  }
});

test.describe("on a Mac", () => {
  test.beforeEach(({ page }) => page.addInitScript(() => Object.defineProperty(navigator, "platform", { value: "MacIntel" })));

  test("Command works in place of Ctrl, and the list of shortcuts says so", async ({ page }) => {
    await page.goto("/");
    for (const [at, name] of PANES.entries()) {
      await page.keyboard.press(`Meta+${at + 1}`);
      expect(await focusedPane(page)).toBe(name);
    }
    await page.keyboard.press("Meta+5");
    await expect(page.locator("#scenario")).toBeFocused();
    await page.keyboard.press("Meta+o");
    await expect(page.locator("#notice")).toContainText("Packages can be opened only in the OpenStage Track program");
    await expect(page.getByRole("button", { name: "Open package" })).toHaveAttribute("aria-keyshortcuts", "Meta+O");
    await page.keyboard.press("F1");
    const list = page.getByRole("dialog", { name: "Keyboard shortcuts" });
    await expect(list).toContainText("Command + O");
    await expect(list).not.toContainText("Ctrl");
    await expect(list).toContainText("hold Fn for F1 and F6");
    expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  });
});

test("Tab reaches everything in reading order and leaves again", async ({ page }) => {
  await page.goto("/?sample");
  await expect(page.getByRole("tree")).toBeVisible();
  const stops: string[] = [];
  for (let i = 0; i < 14; i++) {
    await page.keyboard.press("Tab");
    stops.push(await page.evaluate(() => document.activeElement!.id || document.activeElement!.getAttribute("role")!));
  }
  expect(stops).toEqual(["open-package", "theme", "reset-panes", "show-shortcuts", "scenario", "profiles-summary", "add-scenario", "treeitem", "split-tree", "course", "split-data", "data", "split-log", "log"]);
  await page.keyboard.press("Shift+Tab");
  await expect(page.locator("#split-log")).toBeFocused();
});

test("panes resize by keyboard, are remembered, and reset", async ({ page }) => {
  await page.goto("/");
  const bar = page.getByRole("separator", { name: "Package pane width" });
  const width = async () => (await page.locator("#pane-tree").boundingBox())!.width;
  const before = await width();
  await bar.focus();
  await page.keyboard.press("ArrowRight");
  await expect(bar).toHaveAttribute("aria-valuenow", "22");
  expect(await width()).toBeGreaterThan(before);
  await page.reload();
  await expect(bar).toHaveAttribute("aria-valuenow", "22");
  await page.getByRole("button", { name: "Reset panes" }).press("Enter");
  await expect(bar).toHaveAttribute("aria-valuenow", "20");
  expect(await width()).toBeCloseTo(before, 0);
});

test("panes resize by mouse", async ({ page }) => {
  await page.goto("/");
  const box = (await page.locator("#split-log").boundingBox())!;
  const height = async () => (await page.locator("#pane-log").boundingBox())!.height;
  const before = await height();
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2, box.y - 80);
  await page.mouse.up();
  expect(await height()).toBeGreaterThan(before + 60);
});

test("the theme follows the system until one is chosen, and is remembered", async ({ page }) => {
  await page.emulateMedia({ colorScheme: "dark" });
  await page.goto("/");
  expect(await theme(page)).toBe("dark");
  await page.emulateMedia({ colorScheme: "light" });
  await expect.poll(() => theme(page)).toBe("light");
  await page.getByLabel("Theme").selectOption("Dark");
  expect(await theme(page)).toBe("dark");
  await page.reload();
  expect(await theme(page)).toBe("dark");
  await expect(page.getByLabel("Theme")).toHaveValue("dark");
});

test("the shortcut list opens with F1, closes with Escape and gives the focus back", async ({ page }) => {
  await page.goto("/");
  await page.keyboard.press("Control+4");
  await page.keyboard.press("F1");
  const dialog = page.getByRole("dialog", { name: "Keyboard shortcuts" });
  await expect(dialog).toBeVisible();
  await page.keyboard.press("F6");
  await expect(dialog).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  expect(await focusedPane(page)).toBe("Call log");
});

test("the package tree works by keyboard", async ({ page }) => {
  await page.goto("/?sample");
  const item = (name: string) => page.getByRole("treeitem", { name, exact: true });
  await item("Safe Ladder Use").focus();
  await page.keyboard.press("ArrowDown");
  await expect(item("Introduction")).toBeFocused();
  await page.keyboard.press("s");
  await expect(item("Setting up")).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(item("Check the ground")).toBeHidden();
  await page.keyboard.press("ArrowDown");
  await expect(item("Quiz")).toBeFocused();
  await page.keyboard.press("ArrowLeft");
  await expect(item("Safe Ladder Use")).toBeFocused();
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  await expect(item("Quiz")).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("F6");
  await page.keyboard.press("Shift+F6");
  await expect(item("Quiz")).toBeFocused();
});

test("text from a course is shown as text, never as HTML", async ({ page }) => {
  await page.goto("/?sample");
  await expect(page.locator("#log")).toContainText("<b>page-2</b>");
  await expect(page.locator("#data")).toContainText("<b>page-2</b>");
  await expect(page.locator("#workspace b")).toHaveCount(0);
});

test("at 200 percent in a small window the panes stack with no sideways scrolling", async ({ page }) => {
  await page.setViewportSize({ width: 480, height: 400 });
  await page.goto("/?sample");
  await expect(page.getByRole("tree")).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth)).toBeLessThanOrEqual(0);
  await page.keyboard.press("Control+4");
  await expect(page.locator("#log")).toBeInViewport();
});

// A parent item in a tree holds its children, so it is named by its own label only, as the ARIA guide says to. This rule
// expects the children's text in the name as well.
const problems = async (page: Page) =>
  (await new AxeBuilder({ page }).disableRules(["label-content-name-mismatch"]).analyze()).violations;

for (const colorScheme of ["light", "dark"] as const) {
  for (const path of ["/", "/?sample"]) {
    test(`no accessibility problems are found: ${colorScheme}, ${path}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme });
      await page.goto(path);
      if (path !== "/") await expect(page.getByRole("tree")).toBeVisible();
      expect(await problems(page)).toEqual([]);
      await page.keyboard.press("F1");
      expect(await problems(page)).toEqual([]);
    });
  }
}
