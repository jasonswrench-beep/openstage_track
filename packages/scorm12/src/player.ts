import { type CourseVisit, openCourse } from "../../scorm2004/src/player.ts";
import { createScorm12Api, type Scorm12Api } from "./api.ts";
import type { Behavior } from "./behavior.ts";
import { forwardShortcuts } from "./keys.ts";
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
  /** Where the lesson is, or for SCORM 2004, where the package is. */
  courseUrl: string;
  data: Record<string, string>;
  behavior: Behavior;
  scorm2004?: Omit<CourseVisit, "behavior">;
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
  window.addEventListener("pagehide", () => recorder.close());
  const show = (title: string, url: string) => {
    document.title = title;
    frame.title = title;
    frame.src = url;
  };
  if (launch.scorm2004) {
    openCourse({ ...launch.scorm2004, behavior: launch.behavior }, recorder, (activity) => {
      if (activity) show(activity.title, `${launch.courseUrl}${activity.launch}`);
      else frame.remove();
    });
    return;
  }
  window.API = createScorm12Api({
    data: launch.data,
    behavior: launch.behavior,
    onCall: (record) => recorder.call(record),
  });
  show(launch.title, launch.courseUrl);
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
