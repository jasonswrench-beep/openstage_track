// Runs scenarios with the built command-line runner, and checks that it gives what Track's own window gives.
//   npm run test:app:runner -- path\to\openstage-track-cli.exe [path\to\openstage-track.exe]
// Without the second program it checks only the runner.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { expect } from "@playwright/test";
import { zip } from "../../test-packages/zip.mjs";
import { type Program, start } from "./program.ts";

const [runner, program] = process.argv.slice(2);
if (!runner) throw new Error("Say which runner to check.");

const folder = mkdtempSync(join(tmpdir(), "track-runner-"));
const temporary = mkdtempSync(join(tmpdir(), "track-course-"));
const probe = (name: string) => readFileSync(fileURLToPath(new URL(`probe/${name}`, import.meta.url)), "utf8");
const course = join(folder, "probe.zip");
writeFileSync(course, zip(Object.fromEntries(["imsmanifest.xml", "index.html", "popup.html"].map((name) => [name, probe(name)]))));

/** Runs the runner to its end. `during` gets its process id every half second. */
async function run(args: string[], during?: (pid: number) => void) {
  const child = spawn(runner, args, { env: { ...process.env, TMP: temporary, TEMP: temporary, TMPDIR: temporary }, windowsHide: true });
  let text = "";
  let problems = "";
  child.stdout.on("data", (part) => (text += part));
  child.stderr.on("data", (part) => (problems += part));
  const timer = during && setInterval(() => during(child.pid!), 500);
  const limit = setTimeout(() => child.kill(), 120_000);
  const [code] = await once(child, "close");
  clearInterval(timer);
  clearTimeout(limit);
  console.log(`> openstage-track-cli ${args.join(" ")}\n${text}${problems}ended with ${code}`);
  return { code, text, problems };
}

/** The windows of a program that somebody could see, on Windows. Every Tauri program also has one named "Tao Thread Event
    Target", which counts as visible so that it gets messages, but is never drawn. */
function windowsOf(pid: number): string {
  const script = `
$ProgressPreference = 'SilentlyContinue'
$ErrorActionPreference = 'Stop'
Add-Type -IgnoreWarnings -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class Screen {
  public delegate bool Each(IntPtr window, IntPtr extra);
  public struct Box { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr extra);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Box box);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int size);
  public static string Of(uint wanted) {
    var found = new StringBuilder();
    EnumWindows((window, extra) => {
      uint pid;
      Box box;
      GetWindowThreadProcessId(window, out pid);
      if (pid != wanted || !IsWindowVisible(window) || !GetWindowRect(window, out box)) return true;
      if (box.Right <= box.Left || box.Bottom <= box.Top) return true;
      var name = new StringBuilder(200);
      GetClassName(window, name, 200);
      if (name.ToString() == "Tao Thread Event Target") return true;
      found.AppendFormat("[{0} at {1},{2} to {3},{4}]", name, box.Left, box.Top, box.Right, box.Bottom);
      return true;
    }, IntPtr.Zero);
    return found.ToString();
  }
}
'@
[Screen]::Of(${pid})`;
  const found = spawnSync("powershell", ["-NoProfile", "-EncodedCommand", Buffer.from(script, "utf16le").toString("base64")], { encoding: "utf8" });
  assert.equal(found.status, 0, found.stderr);
  return found.stdout.trim();
}

/** The same results without the clock, which is all that may differ. */
const timeless = (value: unknown) => JSON.parse(JSON.stringify(value, (key, inner) => (key === "time" ? undefined : inner)));

const scenarios = ["first-launch", "time-limit", "learner-name"];
const file = join(folder, "report.json");
const page = join(folder, "report.html");

let app: Program | undefined;
try {
  const theirs: unknown[] = [];
  if (program) {
    // It stays open while the runner works, as it may on an author's computer.
    app = start(program, [course]);
    const { page: window } = await app.connect();
    window.on("dialog", (dialog) => void dialog.accept());
    for (const scenario of scenarios) {
      await window.locator("select", { has: window.locator(`option[value="${scenario}"]`) }).selectOption(scenario);
      await window.getByRole("button", { name: "Run", exact: true }).click();
      const results = window.getByRole("dialog", { name: /^Results/ });
      await expect(results).toBeVisible({ timeout: 60_000 });
      theirs.push(...(await window.evaluate(() => (globalThis as any).__TAURI_INTERNALS__.invoke("scenario_results"))));
      await results.getByRole("button", { name: "Close" }).click();
    }
  }

  let windows = "";
  const lookForWindows = (pid: number) => {
    if (process.platform === "win32") windows += windowsOf(pid);
  };
  const all = await run([course, "--report", file, "--report", page], lookForWindows);
  const report = JSON.parse(readFileSync(file, "utf8"));
  for (const result of report.scenarios) console.log(result.scenario.id, result.outcome, result.data["cmi.suspend_data"]);
  assert.equal(all.code, report.outcome === "fail" ? 1 : 0);
  assert.deepEqual(report.scenarios.map((result: any) => result.scenario.id), scenarios);
  assert.match(readFileSync(page, "utf8"), /First launch and clean exit/);
  assert.equal(windows, "", "The runner must not show a window.");
  const seen = JSON.parse(report.scenarios[0].data["cmi.suspend_data"]);
  assert.deepEqual(seen, { visible: "visible", animates: true, takesFocus: true, focused: true, confirmed: true, topInReach: false, storage: 0 });
  if (program) assert.deepEqual(timeless(report.scenarios), timeless(theirs), "The runner and the window must give the same results.");

  const popup = join(folder, "popup.json");
  const arrived = { do: "check", name: "The popup reaches the course", that: { value: { element: "location", is: "popup" } }, seconds: 10 };
  writeFileSync(popup, JSON.stringify({ id: "popup", name: "Popup", steps: [{ do: "open" }, { do: "click", target: "text=Open popup" }, arrived, { do: "close" }] }));
  const opened = await run([course, "--scenario", popup, "--report", file], lookForWindows);
  assert.equal(opened.code, 0, JSON.stringify(JSON.parse(readFileSync(file, "utf8")).scenarios, null, 1));
  assert.equal(windows, "", "A window that the course opens must stay out of sight.");

  // A course that a scenario fails, one that can't be played, and commands that make no sense.
  const failing = join(folder, "failing.json");
  const check = { do: "check", name: "The lesson is completed", that: { value: { element: "completion", is: "completed" } } };
  writeFileSync(failing, JSON.stringify({ id: "failing", name: "Failing", steps: [{ do: "open" }, check, { do: "close" }] }));
  assert.equal((await run([course, "--scenario", failing, "--report", file])).code, 1);
  const broken = fileURLToPath(new URL("../../test-packages/scorm12/broken/zip-truncated.zip", import.meta.url));
  assert.equal((await run([broken, "--report", file])).code, 1);
  assert.notEqual(JSON.parse(readFileSync(file, "utf8")).cannotPlay, null);

  const nothing = join(folder, "nothing.json");
  const needsPerson = await run([course, "--scenario", "pass", "--report", nothing]);
  assert.equal(needsPerson.code, 2);
  assert.match(needsPerson.problems, /needs a person/);
  assert.equal((await run([join(folder, "missing.zip"), "--report", nothing])).code, 2);
  assert.equal((await run([course, "--lesson", "9", "--report", nothing])).code, 2);
  assert.equal(existsSync(nothing), false);

  assert.deepEqual(readdirSync(temporary).filter((name) => name.startsWith("openstage-track-")), [], "The unpacked course must be deleted.");
  console.log(program ? "The runner gave the same results as the window." : "The runner works. It was not compared with a window.");
} finally {
  app?.process.kill();
}
