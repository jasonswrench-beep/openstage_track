import { forwardShortcuts } from "./keys.ts";

/**
 * Runs in the page that surrounds a cmi5 or xAPI course. Such a course talks to
 * the record store itself, so this page only opens it and reports its end.
 */

/** Answer of the server's `activity/start` endpoint. */
interface Launch {
  launch: number;
  title: string;
  courseUrl: string;
  ownWindow: boolean;
  /** The course is on another website. */
  outside: boolean;
}

/** A browser doesn't say when another window closes, so it has to be asked. */
const WINDOW_CHECK = 500;

/** How long a lesson on another website may be silent before the page says so. */
const SILENCE = 4000;

/**
 * Shows a note while a lesson on another website has sent nothing. If its site can't be reached, the frame stays empty, and
 * a browser tells neither this page nor the person why.
 */
function watchForSilence(launch: Launch, note: HTMLElement): void {
  const site = new URL(launch.courseUrl).host;
  const check = async (): Promise<void> => {
    let heard = false;
    try {
      const response = await fetch(`activity/launches/${launch.launch}/heard`);
      // The launch has ended.
      if (!response.ok) return;
      heard = (await response.json()) as boolean;
    } catch {
      // Track may be busy. Ask again.
    }
    if (heard) {
      note.textContent = "";
      return;
    }
    if (!note.textContent) {
      note.textContent =
        `This lesson has not sent anything to Track yet. If its page does not appear below, ${site} can't be reached, or it does ` +
        "not let its page open here. Check your connection and the lesson's address, then play the lesson again.";
    }
    setTimeout(() => void check(), WINDOW_CHECK);
  };
  setTimeout(() => void check(), SILENCE);
}

function post(url: string, keepalive: boolean): Promise<Response> {
  return fetch(url, { method: "POST", headers: { "Content-Type": "application/json" }, body: "{}", keepalive });
}

/** Whether the page around this one is the server's page for scenarios. */
function inScenario(): boolean {
  try {
    return window.parent !== window && /\/stage$/.test(window.parent.location.pathname);
  } catch {
    return false; // The window belongs to Track itself, on another origin.
  }
}

async function start(frame: HTMLIFrameElement, opener: HTMLElement, note: HTMLElement): Promise<void> {
  const response = await post("activity/start", false);
  if (!response.ok) throw new Error(`The server answered ${response.status}`);
  const launch = (await response.json()) as Launch;
  document.title = launch.title;

  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    // The page may be going away, so nothing could retry.
    post(`activity/launches/${launch.launch}/closing`, true).catch(() => {});
  };
  window.addEventListener("pagehide", close);

  // A scenario can't act in another window, so there the course stays in this one.
  if (!launch.ownWindow || inScenario()) {
    frame.title = launch.title;
    if (launch.outside) {
      // Newer browsers let a website reach this computer only if every page around it agrees and the person does.
      frame.allow += "; loopback-network";
      // The stage can't look into the page to see whether it has loaded.
      frame.dataset.loading = "";
      frame.addEventListener("load", () => delete frame.dataset.loading, { once: true });
      watchForSilence(launch, note);
    }
    frame.src = launch.courseUrl;
    return;
  }
  frame.hidden = true;
  opener.hidden = false;
  const text = opener.querySelector("p");
  const button = opener.querySelector("button");
  if (!text || !button) return;
  button.addEventListener("click", () => {
    const course = window.open(launch.courseUrl, "_blank");
    if (!course) {
      text.textContent = "The window could not be opened.";
      return;
    }
    button.hidden = true;
    text.textContent = "The course is open in its own window.";
    const timer = setInterval(() => {
      if (!course.closed) return;
      clearInterval(timer);
      text.textContent = "The course's window was closed.";
      close();
    }, WINDOW_CHECK);
    window.addEventListener("pagehide", () => course.close());
  });
}

if (window.parent !== window) forwardShortcuts(window);

const frame = document.querySelector("iframe");
const opener = document.querySelector<HTMLElement>("#own-window");
const note = document.querySelector<HTMLElement>("[role=status]");
const problem = document.querySelector<HTMLElement>("[role=alert]");
if (frame && opener && note && problem) {
  start(frame, opener, note).catch((error: unknown) => {
    frame.hidden = true;
    problem.hidden = false;
    problem.textContent = `The course could not be started. ${String(error)}`;
  });
}
