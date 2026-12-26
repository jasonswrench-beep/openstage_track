import { type ChildProcess, spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import type { Page } from "@playwright/test";

const crate = fileURLToPath(new URL("../../crates/open-course", import.meta.url));

/** Builds the bridge. The first time can take minutes. */
export async function buildBridge(): Promise<void> {
  const [code] = await once(spawn("cargo", ["build", "--example", "bridge"], { cwd: crate, stdio: "inherit" }), "exit");
  if (code !== 0) throw new Error("The bridge did not build.");
}

/**
 * Stands in for the Tauri program: passes the page's commands to the same Rust code that the program runs, through
 * crates/open-course/examples/bridge.rs. Only the file dialog, the window and the way messages travel differ.
 */
export class Bridge {
  /** The file that the next dialog, to open or to save, returns, or null if the person cancels it. */
  choice: string | null = null;
  /** The same for the dialog that asks where to save. */
  saveAs: string | null = null;
  readonly #process: ChildProcess;
  readonly #waiting = new Map<number, (answer: { ok?: unknown; error?: string }) => void>();
  #next = 1;

  constructor() {
    this.#process = spawn("cargo", ["run", "--quiet", "--example", "bridge"], { cwd: crate, stdio: ["pipe", "pipe", "inherit"] });
  }

  async attach(page: Page): Promise<void> {
    createInterface({ input: this.#process.stdout! }).on("line", (line) => {
      const answer = JSON.parse(line);
      if (answer.event) {
        // The page may be gone already when the last calls arrive.
        page.evaluate((event) => (window as any).__emit(event), answer.event).catch(() => {});
      } else {
        this.#waiting.get(answer.id)?.(answer);
        this.#waiting.delete(answer.id);
      }
    });
    await page.exposeFunction("__ask", (command: string, args: Record<string, unknown>) => this.#ask(command, args));
    await page.addInitScript(() => {
      // Only Track's own page may give commands. tests/app/check-course.ts checks that the program sees to that.
      if (window.top !== window) return;
      const callbacks = new Map<number, (message: unknown) => void>();
      const listeners = new Map<string, number>();
      const w = window as any;
      w.isTauri = true;
      w.__emit = (event: string) => callbacks.get(listeners.get(event)!)?.({ event, id: 0, payload: null });
      w.__TAURI_INTERNALS__ = {
        metadata: { currentWindow: { label: "main" }, currentWebview: { label: "main", windowLabel: "main" } },
        transformCallback: (callback: (message: unknown) => void) => callbacks.set(callbacks.size + 1, callback).size,
        invoke: async (command: string, args: any) => {
          if (command === "plugin:event|listen") listeners.set(args.event, args.handler);
          if (command.startsWith("plugin:")) return null;
          const answer = await w.__ask(command, args ?? {});
          if (answer.error !== undefined) throw answer.error;
          return answer.ok;
        },
      };
    });
    // Cargo can keep it waiting while another test file builds something.
    await this.#ask("chosen_package", {});
  }

  #ask(command: string, args: Record<string, unknown>): Promise<{ ok?: unknown; error?: string }> {
    // The page can still ask for news of the last calls while a test ends.
    if (this.#process.stdin!.writableEnded) return Promise.resolve({ error: "the test has ended" });
    if (["choose_package", "save_report", "add_scenario_file", "save_scenario"].includes(command)) {
      if (this.choice === null) return Promise.resolve({ ok: command === "save_scenario" ? false : null });
      args = { ...args, path: this.choice };
    }
    if (command === "export_statements") args = { ...args, path: this.saveAs };
    const id = this.#next++;
    return new Promise((resolve) => {
      this.#waiting.set(id, resolve);
      this.#process.stdin!.write(`${JSON.stringify({ id, command, args })}\n`);
    });
  }

  async stop(): Promise<void> {
    if (this.#process.exitCode !== null) return;
    this.#process.stdin!.end();
    await once(this.#process, "exit");
  }
}
