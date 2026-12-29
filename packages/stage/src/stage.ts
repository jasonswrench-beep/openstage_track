import { act, type Action, sleep } from "./act.ts";
import { Watcher } from "./record.ts";
import { documentsIn, visibleText } from "./target.ts";

/**
 * Runs in the page around the player while a scenario plays. The server has the
 * scenario. This page asks it what to do next, does it, and says how that went.
 */

type Command =
  | { kind: "open"; url: string }
  | { kind: "close" }
  | { kind: "act"; action: Action }
  | { kind: "record" }
  | { kind: "endRecording" }
  | { kind: "read" };

type Reply = { kind: "done" } | { kind: "recorded"; actions: Action[] } | { kind: "text"; text: string } | { kind: "failed"; problem: string };

const LOAD_PATIENCE = 30_000;
/** After this, a page that can be used will do, though a picture or video is still on its way. */
const FULL_LOAD_PATIENCE = 10_000;
const CLOSE_PATIENCE = 5_000;
const DONE: Reply = { kind: "done" };

const main = document.querySelector("main")!;
const blank = [...main.childNodes];
let frame: HTMLIFrameElement | null = null;
let watcher: Watcher | null = null;

const courseWindow = (): Window => {
  if (!frame?.contentWindow) throw new Error("The course is not open.");
  return frame.contentWindow;
};

/** Whether the course has loaded: its player, and the page the player holds. */
function isLoaded(player: Window, fully: boolean): boolean {
  const problem = player.document.querySelector('[role="alert"]:not([hidden])');
  if (problem) throw new Error(problem.textContent ?? "The course could not be started.");
  const holder = player.document.querySelector("iframe");
  try {
    if (holder && holder.contentWindow?.location.href === "about:blank") return false;
  } catch {
    return holder?.dataset.loading === undefined; // The course is on another site.
  }
  return documentsIn(player).every(({ document }) => document.readyState === "complete" || (!fully && document.readyState === "interactive"));
}

async function open(url: string): Promise<Reply> {
  const next = document.createElement("iframe");
  next.title = "Course";
  next.allow = "autoplay; fullscreen; loopback-network";
  next.src = url;
  const loaded = new Promise((resolve) => next.addEventListener("load", resolve, { once: true }));
  main.replaceChildren(next);
  frame = next;
  const start = Date.now();
  await Promise.race([loaded, sleep(LOAD_PATIENCE)]);
  while (!isLoaded(courseWindow(), Date.now() - start < FULL_LOAD_PATIENCE)) {
    if (Date.now() - start >= LOAD_PATIENCE) throw new Error(`The course was still loading after ${LOAD_PATIENCE / 1000} seconds.`);
    await sleep(20);
  }
  return DONE;
}

async function close(): Promise<Reply> {
  if (frame) {
    // Going to another page, unlike removing the frame, also tells the course that it is about to close.
    const left = new Promise((resolve) => frame!.addEventListener("load", resolve, { once: true }));
    frame.contentWindow?.location.replace("about:blank");
    await Promise.race([left, sleep(CLOSE_PATIENCE)]);
    frame = null;
    main.replaceChildren(...blank);
  }
  return DONE;
}

async function perform(command: Command): Promise<Reply> {
  switch (command.kind) {
    case "open":
      return open(command.url);
    case "close":
      return close();
    case "act":
      await act(courseWindow(), command.action);
      return DONE;
    case "record":
      watcher?.stop();
      watcher = new Watcher(() => frame?.contentWindow ?? null);
      return DONE;
    case "endRecording": {
      const actions = watcher?.stop() ?? [];
      watcher = null;
      return { kind: "recorded", actions };
    }
    case "read":
      return { kind: "text", text: visibleText(courseWindow()) };
  }
}

async function run(): Promise<void> {
  let answer: { id: number; reply: Reply } | null = null;
  let failures = 0;
  // The server goes away when the run is over.
  while (failures < 20) {
    try {
      const response = await fetch("stage/next", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(answer),
      });
      failures = 0;
      answer = null;
      if (response.status === 204) continue;
      if (!response.ok) return;
      const { id, command } = (await response.json()) as { id: number; command: Command };
      const reply = await perform(command).catch((error: unknown): Reply => ({ kind: "failed", problem: error instanceof Error ? error.message : String(error) }));
      answer = { id, reply };
    } catch {
      failures += 1;
      await sleep(100);
    }
  }
}

// The player passes on the window's shortcut keys. It sits one frame deeper here.
addEventListener("message", (event) => {
  if (window.parent !== window && event.source === frame?.contentWindow && event.origin === location.origin) window.parent.postMessage(event.data, "*");
});

void run();
