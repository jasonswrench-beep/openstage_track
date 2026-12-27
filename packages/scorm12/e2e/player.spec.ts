import { type ChildProcess, spawn } from "node:child_process";
import { once } from "node:events";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { expect, type Page, test } from "@playwright/test";

/** Plays a real course page against the real server, through the `play` example. */

interface Entry {
  kind: "call" | "launched" | "closed";
  launch: number;
  function: string;
  arguments: string[];
  returned: string;
  errorCode: string;
  finished?: boolean;
  warnings?: { code: string }[];
}

type ExpectedCall = [string, string[], string, string, ...string[]];

const here = (path: string) => fileURLToPath(new URL(path, import.meta.url));
const expected = JSON.parse(readFileSync(here("expected-log.json"), "utf8")) as Record<
  "first launch" | "second launch",
  ExpectedCall[]
>;

class Track {
  readonly #process: ChildProcess;
  readonly #lines: AsyncIterator<string>;

  constructor() {
    const settings = { id: "sco", title: "Test course", masteryScore: "80", dataFromLms: "level=2" };
    this.#process = spawn(
      "cargo",
      ["run", "--quiet", "--example", "play", "--", here("course"), "index.html", JSON.stringify(settings)],
      { cwd: here("../../../crates/track-server"), stdio: ["pipe", "pipe", "ignore"] },
    );
    const lines = createInterface({ input: this.#process.stdout! });
    this.#lines = lines[Symbol.asyncIterator]();
  }

  async read(): Promise<string> {
    const { value, done } = await this.#lines.next();
    if (done) throw new Error("the server stopped");
    return value;
  }

  ask(command: string): Promise<string> {
    this.#process.stdin!.write(`${command}\n`);
    return this.read();
  }

  async log(): Promise<Entry[]> {
    return JSON.parse(await this.ask("log")) as Entry[];
  }

  async closed(launch: number): Promise<Entry> {
    let entry: Entry | undefined;
    await expect
      .poll(async () => {
        entry = (await this.log()).find((e) => e.kind === "closed" && e.launch === launch);
        return entry;
      })
      .toBeDefined();
    return entry!;
  }

  async stop(): Promise<void> {
    this.#process.stdin!.end();
    await once(this.#process, "exit");
  }
}

const calls = (log: Entry[], launch: number) =>
  log
    .filter((entry) => entry.kind === "call" && entry.launch === launch)
    .map((entry) => [
      entry.function,
      entry.arguments,
      entry.returned,
      entry.errorCode,
      ...(entry.warnings ?? []).map((warning) => warning.code),
    ]);

const play = async (page: Page, url: string) => {
  await page.goto(url);
  await expect(page.frameLocator("iframe").getByText("Done")).toBeVisible();
};

// Building the server for the first time can take a while.
test.beforeAll(async () => {
  test.setTimeout(300_000);
  const build = spawn("cargo", ["build", "--example", "play"], {
    cwd: here("../../../crates/track-server"),
    stdio: "inherit",
  });
  expect(await once(build, "exit")).toEqual([0, null]);
});

test("the call log matches the hand-written sequence", async ({ page }) => {
  const track = new Track();
  const url = await track.read();

  await play(page, url);
  // Reloading closes the first launch and resumes in a second one.
  await page.reload();
  await expect(page.frameLocator("iframe").getByText("Done")).toBeVisible();
  await page.goto("about:blank");

  expect(await track.closed(1)).toMatchObject({ finished: true, warnings: [] });
  expect(await track.closed(2)).toMatchObject({ finished: true, warnings: [] });
  const log = await track.log();
  expect(calls(log, 1)).toEqual(expected["first launch"]);
  expect(calls(log, 2)).toEqual(expected["second launch"]);

  // The mastery score of 80 turns the course's "completed" into "passed".
  const { values } = JSON.parse(await track.ask("data")) as { values: Record<string, string> };
  expect(values["cmi.core.lesson_status"]).toBe("passed");
  await track.stop();
});

test("closing the window without LMSFinish is reported", async ({ context }) => {
  const track = new Track();
  const page = await context.newPage();
  await page.goto(await track.read());
  await expect(page.frameLocator("iframe").getByText("Done")).toBeVisible();

  // The second launch plays a page that never finishes.
  await page.route("**/course/index.html", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: `<script src="scorm.js"></script><script>
        API.LMSInitialize("");
        API.LMSSetValue("cmi.core.lesson_location", "page-4");
      </script><p>Done</p>`,
    }),
  );
  await play(page, await track.ask("relaunch"));
  // While a route is set, Playwright holds every request until it answers, and a page that closes can lose its last one.
  await page.unrouteAll();
  await page.close();

  const closed = await track.closed(2);
  expect(closed.finished).toBe(false);
  expect(closed.warnings?.map((warning) => warning.code)).toEqual([
    "finish-missing",
    "data-not-committed",
  ]);
  await track.stop();
});

test("shortcut keys reach the window around the player", async ({ page }) => {
  const track = new Track();
  const url = await track.read();
  const html = (body: string) => ({ contentType: "text/html", body });
  /** Presses keys in a field, then checks which ones the window heard about. */
  const press = async (selector: string, keys: string[], heard: string[]) => {
    const course = page.frameLocator("iframe").frameLocator("iframe");
    const field = selector.startsWith("inner ")
      ? course.frameLocator("iframe").locator(selector.slice(6))
      : course.locator(selector);
    await field.focus();
    for (const key of keys) await page.keyboard.press(key);
    const received = () => page.evaluate(() => (window as unknown as { keys: string[] }).keys);
    await expect.poll(received).toEqual(heard.map((key) => `openstage-track:key ${key}`));
    await page.evaluate(() => (window as unknown as { keys: string[] }).keys.splice(0));
  };

  // The course: a page with a nested frame, each of which can move to a new page.
  await page.route("**/course/index.html", (route) =>
    route.fulfill(
      html(`<input id="one"><iframe src="inner.html"></iframe>
        <script>onkeydown = (e) => { if (e.key === "F1") e.preventDefault(); }</script>
        <button onclick="location = 'next.html'">Next</button>`),
    ),
  );
  await page.route("**/course/inner.html", (route) =>
    route.fulfill(html(`<input id="two"><a href="inner2.html">More</a>`)),
  );
  await page.route("**/course/inner2.html", (route) =>
    route.fulfill(html(`<input id="three">`)),
  );
  // Never finishes loading, because its image never arrives.
  await page.route("**/course/slow.png", () => {});
  await page.route("**/course/next.html", (route) =>
    route.fulfill(html(`<input id="four"><img src="slow.png">`)),
  );

  // The window has another origin than the player, as in the app. It needs a real
  // server, because Chrome keeps intercepted pages away from local addresses.
  const windowServer = createServer((_request, response) => {
    response.setHeader("Content-Type", "text/html");
    response.end(`<script>
        const keys = [];
        window.keys = keys;
        addEventListener("message", ({ data }) => keys.push(
          [data.type, data.ctrlKey && "Ctrl", data.shiftKey && "Shift", data.key].filter(Boolean).join(" ")));
      </script>
      <iframe src="${url}" sandbox="allow-scripts allow-same-origin"></iframe>`);
  }).listen(0, "127.0.0.1");
  await once(windowServer, "listening");
  const { port } = windowServer.address() as AddressInfo;
  await page.goto(`http://127.0.0.1:${port}/`);

  const course = page.frameLocator("iframe").frameLocator("iframe");
  const ignored = ["a", "F5", "Shift+F1", "Control+6", "Alt+1", "Control+Meta+1", "s", "Control+Shift+s"];
  // The course uses F1 itself, so the window does not hear about it.
  await press(
    "#one",
    ["F6", "Shift+F6", "F1", "Control+1", "Control+5", "Meta+2", "Control+o", "Meta+s", ...ignored],
    ["F6", "Shift F6", "Ctrl 1", "Ctrl 5", "Ctrl 2", "Ctrl o", "Ctrl s"],
  );
  await press("inner #two", ["F1", "F6"], ["F1", "F6"]);
  await course.frameLocator("iframe").getByText("More").click();
  await press("inner #three", ["F6"], ["F6"]);
  await course.getByText("Next").click();
  await press("#four", ["F6"], ["F6"]);
  windowServer.close();
  await track.stop();
});
