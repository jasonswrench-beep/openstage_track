import type { Behavior } from "../../scorm12/src/behavior.ts";
import type { Activity, Course, Edition } from "./course.ts";
import { addDurations } from "./datatypes.ts";
import type { Request } from "./requests.ts";
import { Sequencer } from "./sequencing.ts";
import { type CourseState, type Status, Tracking } from "./tracking.ts";

export type Values = Record<string, string>;

/** A lesson that was open, as the server remembers it. */
export interface Visit {
  activity: string;
  /** What the LMS saved, or what the lesson opened with if it never saved anything. */
  values: Values;
  initialized: boolean;
  terminated: boolean;
}

/** `open` is a click on a lesson in Track. The rest come from the course or the navigation buttons. */
export type OpenRequest = Request | { type: "open"; target: string };

export interface Learner {
  id: string;
  name: string;
  credit: boolean;
  mode: "browse" | "normal" | "review";
}

export interface CourseVisit {
  course: Course;
  edition: Edition;
  behavior: Behavior;
  learner: Learner;
  state: CourseState | null;
  /** The lesson that this one takes the place of, if any. */
  previous: Visit | null;
  /** Null when the page was only loaded again. */
  request: OpenRequest | null;
  /** Forget everything about the learner first. */
  startOver: boolean;
  /** Values that a scenario sets for one lesson instead of the manifest's. */
  overrides?: { activity: string; values: Values };
}

export interface Delivery {
  activity: Activity;
  /** Counts from 1, over all of the learner's attempts on this lesson. */
  attempt: number;
  entry: "ab-initio" | "resume" | "";
  values: Values;
}

/** What opening the course, or moving on in it, came to. */
export interface Opening {
  delivery: Delivery | null;
  /** For the learner, when no lesson opens or another one than they asked for. */
  message: string | null;
  /** What the course's rules did, for the log. */
  notes: string[];
}

const ASK_AGAIN = "Choose a lesson to go on.";

/** One page load: ends the lesson that was open, follows the request, and says what to open next. */
export class CourseRun {
  readonly tracking: Tracking;
  readonly #visit: CourseVisit;

  constructor(visit: CourseVisit) {
    this.#visit = visit;
    if (visit.startOver && visit.state) {
      const old = visit.state;
      this.tracking = new Tracking(visit.course);
      for (const [id, { attempts }] of Object.entries(old.activities)) {
        this.tracking.state.earlier[id] = (old.earlier[id] ?? 0) + attempts;
      }
    } else {
      this.tracking = new Tracking(visit.course, visit.state ?? undefined);
    }
  }

  open(): Opening {
    const { previous, startOver } = this.#visit;
    let { request } = this.#visit;
    let left = startOver ? null : previous;
    if (left) {
      // Exit All or Suspend All, if the lesson asked to leave the course as a whole.
      const leave = record(this.#visit, this.tracking, left, request?.type);
      if (leave && request?.type === "open") {
        this.#sequencer().process(leave);
        left = null;
      } else {
        request = leave ?? request ?? { type: "open", target: left.activity };
      }
    }
    if (!request) return { delivery: null, message: ASK_AGAIN, notes: [] };
    return request.type === "open" ? this.#openLesson(request.target, left) : this.#follow(request, left);
  }

  /** Whether sequencing would follow a request if the open lesson ended now with these values. */
  try(request: Request, activity: string | null, values: Values): { opens: boolean; refused: string | null } {
    const trial = new Tracking(this.#visit.course, this.tracking.state);
    if (activity !== null) record(this.#visit, trial, { activity, values, initialized: true, terminated: true }, request.type);
    const { delivered, refused } = this.#sequencer(trial).process(request);
    return { opens: delivered !== null, refused };
  }

  #sequencer(tracking = this.tracking): Sequencer {
    const { edition, behavior, learner } = this.#visit;
    return new Sequencer(tracking, edition, behavior.completeOnTerminate && learner.mode === "normal");
  }

  #follow(request: Request, left: Visit | null): Opening {
    const sequencer = this.#sequencer();
    const { delivered, ended, refused } = sequencer.process(request);
    const { notes } = sequencer;
    if (delivered) return { delivery: this.#delivery(delivered), message: null, notes };
    if (refused !== null) return this.#afterRefusal(refused, left, notes);
    const suspended = this.tracking.state.suspended !== null;
    const message = !ended
      ? `This lesson has ended. ${ASK_AGAIN}`
      : suspended
        ? "The course is suspended. Choose a lesson to come back to it."
        : "The course has ended. Choose a lesson to start it again.";
    return { delivery: null, message, notes };
  }

  /** Goes back to the lesson, or ends it properly if it had already said goodbye. */
  #afterRefusal(refused: string, left: Visit | null, notes: string[]): Opening {
    const activity = this.tracking.find(left?.activity);
    if (left && activity && this.tracking.progress(activity).active) {
      if (!left.terminated || this.tracking.progress(activity).suspended) return this.#reopen(activity, left, refused, notes);
      const { delivery, notes: more } = this.#follow({ type: "exit" }, null);
      return { delivery, message: refused, notes: [...notes, ...more] };
    }
    return { delivery: null, message: `${refused} ${ASK_AGAIN}`, notes };
  }

  #openLesson(id: string, left: Visit | null): Opening {
    const { state } = this.tracking;
    const lesson = this.tracking.find(id);
    if (!lesson) return { delivery: null, message: `The course has no lesson "${id}".`, notes: [] };
    if (left?.activity === id && this.tracking.progress(lesson).active) {
      if (!left.terminated || this.tracking.progress(lesson).suspended) return this.#reopen(lesson, left, null, []);
    }
    if (state.current === null && state.suspended === id) return this.#follow({ type: "resumeAll" }, left);

    const choice: Request = { type: "choice", target: id };
    const { refused } = new Sequencer(new Tracking(this.#visit.course, state), this.#visit.edition).process(choice);
    if (refused === null || (state.current !== null && left?.activity !== id)) return this.#follow(choice, left);

    // The learner can't choose this lesson, but can still open the course as a whole.
    if (state.current !== null) this.#sequencer().process({ type: "exitAll" });
    const resumes = state.suspended !== null;
    const { delivery, message, notes } = this.#follow({ type: resumes ? "resumeAll" : "start" }, null);
    const instead = `${refused} So the course opened ${resumes ? "where the learner left it" : "at its beginning"}.`;
    return delivery?.activity === lesson
      ? { delivery, message, notes: [...notes, instead] }
      : { delivery, message: delivery ? instead : `${refused} ${message ?? ""}`.trim(), notes };
  }

  /** Opens a lesson again within the same attempt. */
  #reopen(activity: Activity, left: Visit, message: string | null, notes: string[]): Opening {
    const progress = this.tracking.progress(activity);
    const before = left.values["cmi.entry"] as Delivery["entry"];
    const entry = progress.suspended ? "resume" : left.initialized ? "" : before;
    progress.suspended = false;
    return { delivery: this.#delivery(activity, entry), message, notes };
  }

  #delivery(activity: Activity, entry?: Delivery["entry"]): Delivery {
    const { attempts, values } = this.tracking.progress(activity);
    const { overrides } = this.#visit;
    const starts = entry ?? (values === null ? "ab-initio" : "resume");
    return {
      activity,
      attempt: attempts + (this.tracking.state.earlier[activity.id] ?? 0),
      entry: starts,
      values: {
        ...initialValues(this.#visit, this.tracking, activity),
        ...values,
        ...this.#stores(activity),
        ...(overrides?.activity === activity.id ? overrides.values : {}),
        "cmi.entry": starts,
      },
    };
  }

  #stores(activity: Activity): Values {
    const values: Values = {};
    activity.sharedData.forEach(({ target }, index) => {
      values[`adl.data.${index}.id`] = target;
      const store = this.tracking.state.stores[target];
      if (store !== undefined) values[`adl.data.${index}.store`] = store;
    });
    return values;
  }
}

/**
 * Takes in what a lesson reported before it is left with a request of type
 * `next`. Returns the request that its `cmi.exit` makes instead, if any.
 */
function record(
  { edition, behavior, learner }: CourseVisit,
  tracking: Tracking,
  left: Visit,
  next?: OpenRequest["type"],
): Request | null {
  const activity = tracking.find(left.activity);
  // An abandoned attempt leaves nothing behind.
  if (!activity || next === "abandon" || next === "abandonAll") return null;
  const progress = tracking.progress(activity);
  const values = { ...left.values };
  const take = (name: string) => {
    const value = values[name];
    delete values[name];
    return value;
  };
  const exit = take("cmi.exit");
  take("adl.nav.request");
  const session = take("cmi.session_time");
  if (session) values["cmi.total_time"] = addDurations(values["cmi.total_time"] ?? "PT0H0M0S", session);
  // A lesson that never initialized was not really visited.
  progress.suspended = exit === "suspend" || (!left.initialized && values["cmi.entry"] === "resume");
  if (!progress.suspended && next !== "suspendAll" && !behavior.keepWithoutSuspend) {
    take("cmi.suspend_data");
    take("cmi.location");
  }
  progress.values = values;

  activity.sharedData.forEach(({ target, write }, index) => {
    const store = values[`adl.data.${index}.store`];
    if (write && store !== undefined) tracking.state.stores[target] = store;
  });
  // What happens in browse and review does not count.
  if (activity.sequencing.tracked && learner.mode === "normal") track(tracking, activity, values);

  if (!left.terminated) return null;
  if (exit === "time-out") return { type: "exitAll" };
  if (exit === "logout") return { type: edition === "2nd" ? "suspendAll" : "exitAll" };
  return null;
}

function track(tracking: Tracking, activity: Activity, values: Values): void {
  const known = (prefix: string): Partial<Status> => {
    const number = (name: string) => (values[prefix + name] === undefined ? {} : Number(values[prefix + name]));
    const completion = values[`${prefix}completion_status`];
    const success = values[`${prefix}success_status`];
    const found = {
      measure: number("score.scaled"),
      raw: number("score.raw"),
      min: number("score.min"),
      max: number("score.max"),
      progress: number("progress_measure"),
      completion: completion === "completed" ? true : completion === "incomplete" || completion === "not attempted" ? false : {},
      satisfied: success === "passed" ? true : success === "failed" ? false : {},
    };
    return Object.fromEntries(Object.entries(found).filter(([, value]) => typeof value !== "object"));
  };
  for (let index = 0; values[`cmi.objectives.${index}.id`] !== undefined; index += 1) {
    const id = values[`cmi.objectives.${index}.id`];
    const objective = activity.sequencing.objectives.findIndex((one) => one.id === id);
    if (objective >= 0) tracking.set(activity, known(`cmi.objectives.${index}.`), objective);
  }
  // The lesson's own status is also that of the primary objective, and it counts more.
  tracking.set(activity, known("cmi."));
}

function initialValues({ learner }: CourseVisit, tracking: Tracking, activity: Activity): Values {
  const { sequencing, completion } = activity;
  const [primary] = sequencing.objectives;
  const values: Record<string, string | null> = {
    "cmi.completion_status": "unknown",
    "cmi.completion_threshold": completion.byMeasure ? String(completion.minMeasure) : null,
    "cmi.credit": learner.credit && learner.mode === "normal" ? "credit" : "no-credit",
    "cmi.launch_data": activity.dataFromLms,
    "cmi.learner_id": learner.id,
    "cmi.learner_name": learner.name,
    "cmi.learner_preference.audio_level": "1",
    "cmi.learner_preference.language": "",
    "cmi.learner_preference.delivery_speed": "1",
    "cmi.learner_preference.audio_captioning": "0",
    "cmi.max_time_allowed": sequencing.timeLimit,
    "cmi.mode": learner.mode,
    "cmi.scaled_passing_score": primary?.satisfiedByMeasure ? String(primary.minMeasure) : null,
    "cmi.success_status": "unknown",
    "cmi.time_limit_action": activity.timeLimitAction ?? "continue,no message",
    "cmi.total_time": "PT0H0M0S",
  };
  // The course finds the objectives that the manifest names, with what is already known about them.
  let count = 0;
  sequencing.objectives.forEach(({ id }, at) => {
    if (id === null) return;
    const name = `cmi.objectives.${count++}`;
    const satisfied = tracking.get(activity, "satisfied", at);
    const completed = tracking.get(activity, "completion", at);
    const number = (field: "measure" | "raw" | "min" | "max" | "progress") => {
      const value = tracking.get(activity, field, at);
      return value === null ? null : String(value);
    };
    values[`${name}.id`] = id;
    values[`${name}.success_status`] = satisfied === null ? "unknown" : satisfied ? "passed" : "failed";
    values[`${name}.completion_status`] = completed === null ? "unknown" : completed ? "completed" : "incomplete";
    values[`${name}.score.scaled`] = number("measure");
    values[`${name}.score.raw`] = number("raw");
    values[`${name}.score.min`] = number("min");
    values[`${name}.score.max`] = number("max");
    values[`${name}.progress_measure`] = number("progress");
  });
  return Object.fromEntries(Object.entries(values).filter((entry): entry is [string, string] => entry[1] !== null));
}
