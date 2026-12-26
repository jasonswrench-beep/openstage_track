import { createScorm12Api, type Scorm12Api } from "./api.ts";
import { forwardShortcuts } from "./keys.ts";
import type { OverLimit } from "./model.ts";
import { Recorder } from "./recorder.ts";

/**
 * Runs in the page that surrounds the course. It puts the API on this window,
 * where the course finds it by walking up its parent frames as in a real LMS.
 */

declare global {
  interface Window {
    API?: Scorm12Api;
  }
}

/** Answer of the server's `start` endpoint. */
interface Launch {
  launch: number;
  title: string;
  courseUrl: string;
  data: Record<string, string>;
  overLimit: OverLimit;
}

/** Browsers refuse `keepalive` bodies over 64 KB. */
const KEEPALIVE_LIMIT = 60_000;

async function post(url: string, body: string, keepalive: boolean): Promise<Response> {
  const response = await fetch(url, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body,
    keepalive,
  });
  if (!response.ok) throw new Error(`${url} answered ${response.status}`);
  return response;
}

async function start(frame: HTMLIFrameElement): Promise<void> {
  // Asked for here rather than built into the page, because on a reload the
  // previous page only reports its last calls once this one has loaded.
  const launch = (await (await post("start", "{}", false)).json()) as Launch;
  const recorder = new Recorder(async (body, unloading) => {
    const small = new TextEncoder().encode(body).length < KEEPALIVE_LIMIT;
    await post(`launches/${launch.launch}/calls`, body, unloading && small);
  });
  window.API = createScorm12Api({
    data: launch.data,
    overLimit: launch.overLimit,
    onCall: (record) => recorder.call(record),
  });
  window.addEventListener("pagehide", () => recorder.close());
  document.title = launch.title;
  frame.title = launch.title;
  frame.src = launch.courseUrl;
}

if (window.parent !== window) forwardShortcuts(window);

const frame = document.querySelector("iframe");
const problem = document.querySelector<HTMLElement>("[role=alert]");
if (frame && problem) {
  start(frame).catch((error: unknown) => {
    frame.hidden = true;
    problem.hidden = false;
    problem.textContent = `The course could not be started. ${String(error)}`;
  });
}
