import { type ChildProcess, spawn } from "node:child_process";
import { once } from "node:events";
import { readFileSync } from "node:fs";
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
  await page.close();

  const closed = await track.closed(2);
  expect(closed.finished).toBe(false);
  expect(closed.warnings?.map((warning) => warning.code)).toEqual([
    "finish-missing",
    "data-not-committed",
  ]);
  await track.stop();
});
