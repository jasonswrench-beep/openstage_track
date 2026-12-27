import type { Recorder } from "../../scorm12/src/recorder.ts";
import { createScorm2004Api, type Scorm2004Api } from "./api.ts";
import type { Activity } from "./course.ts";
import { DataModel } from "./model.ts";
import { parseRequest, type Request, type RequestType } from "./requests.ts";
import { CourseRun, type CourseVisit, type OpenRequest } from "./visit.ts";

export type { CourseVisit } from "./visit.ts";

/**
 * The SCORM 2004 part of the player page. The page opens one lesson. To move
 * on, it tells the server where to and loads itself again, which closes the
 * lesson the way a real LMS does.
 */

declare global {
  interface Window {
    API_1484_11?: Scorm2004Api;
  }
}

/** Elements that the window lists as empty until the lesson sets them. */
const UNSET = [
  "cmi.exit",
  "cmi.location",
  "cmi.progress_measure",
  "cmi.score.max",
  "cmi.score.min",
  "cmi.score.raw",
  "cmi.score.scaled",
  "cmi.session_time",
  "cmi.suspend_data",
];

/** How long the last calls get to reach the server before the page goes on. */
const LAST_CALLS = 2000;

const words = ({ type, target }: OpenRequest) => (target === undefined ? type : `${type} ${target}`);

export function openCourse(visit: CourseVisit, recorder: Recorder, show: (activity: Activity | null) => void): void {
  const run = new CourseRun(visit);
  const { delivery, message, notes } = run.open();
  const asked = visit.request;
  const opened = delivery?.activity.id ?? null;
  // Opening just the lesson that was clicked is not news. The log says so anyway.
  const plain = asked === null || (asked.type === "open" && asked.target === opened);
  recorder.add({
    kind: "opened",
    state: run.tracking.state,
    navigation:
      plain && notes.length === 0 && message === null
        ? null
        : { request: asked ? words(asked) : "reload", opened, notes: message === null ? notes : [...notes, message] },
    delivery: delivery && {
      activity: opened,
      attempt: delivery.attempt,
      asset: !delivery.activity.sco,
      entry: delivery.entry,
      values: delivery.values,
      unset: UNSET,
    },
  });

  let leaving = false;
  const leave = async (request: Request) => {
    if (leaving) return;
    leaving = true;
    recorder.add({ kind: "navigate", request });
    await recorder.delivered(LAST_CALLS);
    location.reload();
  };

  const model: DataModel | null =
    delivery &&
    new DataModel({
      edition: visit.edition,
      behavior: visit.behavior,
      values: delivery.values,
      sharedData: delivery.activity.sharedData,
      allows: (request) => attempt(request).opens,
    });
  const attempt = (request: Request) => run.try(request, opened, model?.values() ?? {});

  const say = showNavigation(visit, run, delivery?.activity ?? null, (request) => {
    const { refused } = attempt(request);
    if (refused === null) void leave(request);
    else say(refused);
  });
  say(message ?? "");

  if (model) {
    window.API_1484_11 = createScorm2004Api({
      model,
      behavior: visit.behavior,
      onCall: (record) => recorder.call(record),
      onTerminated: () => {
        const request = parseRequest(model.peek("adl.nav.request") ?? "", visit.edition);
        // The lesson may still want to ask whether its last call went well.
        if (request) setTimeout(() => void leave(request));
      },
    });
  }
  show(delivery?.activity ?? null);
}

/** Fills the bar with the buttons that the course allows. Returns a function that shows the learner a message. */
function showNavigation(
  { course }: CourseVisit,
  { tracking }: CourseRun,
  open: Activity | null,
  go: (request: Request) => void,
): (message: string) => void {
  const bar = document.querySelector<HTMLElement>("nav")!;
  const status = document.querySelector<HTMLElement>("[role=status]")!;
  const current = open ?? tracking.find(tracking.state.current);
  const flows = current !== undefined && tracking.parent(current)?.sequencing.flow === true;
  const button = (label: string, type: RequestType, use: boolean) => {
    if (!use || open?.hideLmsUi.includes(type)) return;
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = label;
    button.addEventListener("click", () => go({ type }));
    bar.append(button);
  };
  // A course of one lesson needs no way to move around in it.
  if (current && (course.root.children.length > 1 || course.root.children[0]?.children.length)) {
    button("Previous", "previous", flows);
    button("Continue", "continue", flows);
    button("Save and leave", "suspendAll", true);
    button("Exit course", "exitAll", true);
  }
  bar.hidden = bar.childElementCount === 0;
  return (message) => {
    status.textContent = message;
    status.classList.toggle("empty", message === "");
  };
}
