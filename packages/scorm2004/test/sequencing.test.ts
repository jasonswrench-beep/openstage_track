import { expect, test } from "vitest";
import { STANDARD_BEHAVIOR } from "../../scorm12/src/behavior.ts";
import type { Course, Edition, Shared } from "../src/course.ts";
import { type CourseState, CourseRun, type CourseVisit, type Opening, type OpenRequest, parseRequest, type Values } from "../src/index.ts";
import { course, group, lesson, primary, rollup, rule } from "./courses.ts";

/** A learner who moves through a course, one page load at a time. */
class Learner {
  state: CourseState | null = null;
  opening: Opening | null = null;
  readonly #visit: Pick<CourseVisit, "course" | "edition" | "behavior" | "learner">;

  constructor(tree: Course, edition: Edition = "4th", more: Partial<CourseVisit["learner"]> = {}, behavior = {}) {
    this.#visit = {
      course: tree,
      edition,
      behavior: { ...STANDARD_BEHAVIOR, ...behavior },
      learner: { id: "test-learner", name: "Learner, Test", credit: true, mode: "normal", ...more },
    };
  }

  /**
   * Ends the open lesson with these values and follows the request. Returns the
   * lesson that opens next, or the message when none does.
   */
  go(request: OpenRequest | string | null, values: Values = {}, terminated = true, startOver = false): string {
    const open = this.opening?.delivery;
    const run = new CourseRun({
      ...this.#visit,
      state: this.state,
      previous: open ? { activity: open.activity.id, values: { ...open.values, ...values }, initialized: true, terminated } : null,
      request: typeof request === "string" ? (parseRequest(request, "4th") ?? { type: "open", target: request }) : request,
      startOver,
    });
    this.opening = run.open();
    this.state = run.tracking.state;
    return this.opening.delivery?.activity.id ?? this.opening.message!;
  }

  /** Whether the course is told that a request would work, with these values set. */
  can(request: string, values: Values = {}): boolean {
    const { activity, values: before } = this.opening!.delivery!;
    const run = new CourseRun({ ...this.#visit, state: this.state, previous: null, request: null, startOver: false });
    return run.try(parseRequest(request, "4th")!, activity.id, { ...before, ...values }).opens;
  }

  get values(): Values {
    return this.opening!.delivery!.values;
  }

  status(id: string) {
    const { completion, satisfied, measure } = this.state!.activities[id]!.objectives[0]!;
    return { completion, satisfied, measure };
  }
}

const PASSED = { "cmi.completion_status": "completed", "cmi.success_status": "passed" };
const FAILED = { "cmi.completion_status": "completed", "cmi.success_status": "failed" };
const SUSPEND = { "cmi.exit": "suspend" };
const abc = () => [lesson("A"), lesson("B"), lesson("C")];

test("continue and previous follow the order of the tree", () => {
  const learner = new Learner(course({ flow: true }, lesson("A"), group("G", { flow: true }, lesson("B"), lesson("C")), lesson("D")));
  expect(learner.go("A")).toBe("A");
  expect(learner.can("previous")).toBe(false);
  expect(learner.go("continue")).toBe("B");
  expect(learner.go("continue")).toBe("C");
  expect(learner.go("continue")).toBe("D");
  expect(learner.can("continue")).toBe(false);
  expect(learner.go("previous")).toBe("C");
  expect(learner.go("previous")).toBe("B");
  expect(learner.go("previous")).toBe("A");
});

test("going past the last lesson ends the course, except in the 2nd edition", () => {
  const third = new Learner(course({ flow: true }, lesson("A")), "3rd");
  third.go("A");
  expect(third.go("continue")).toContain("The course has ended");
  expect(third.state!.current).toBeNull();
  const second = new Learner(course({ flow: true }, lesson("A")), "2nd");
  second.go("A");
  expect(second.go("continue")).toContain("no lesson after this one");
  expect(second.state!.current).toBe("A");
});

test("without flow, only choice works", () => {
  const learner = new Learner(course({}, ...abc()));
  expect(learner.go("B")).toBe("B");
  expect(learner.can("continue")).toBe(false);
  expect(learner.can("{target=C}choice")).toBe(true);
  expect(learner.go("C")).toBe("C");
});

test("without choice, a click on a lesson opens the course at its beginning or stays put", () => {
  const learner = new Learner(course({ choice: false, flow: true }, ...abc()));
  expect(learner.go("B")).toBe("A");
  expect(learner.opening!.message).toContain("choice turned on");
  expect(learner.can("{target=C}choice")).toBe(false);
  expect(learner.go("continue")).toBe("B");
  expect(learner.go("C", { "cmi.location": "3" }, false)).toBe("B");
  expect(learner.values["cmi.location"]).toBe("3");
  // The learner clicks the lesson again after it said goodbye.
  expect(new Learner(course({ choice: false, flow: true }, lesson("A"))).go("A")).toBe("A");
  const again = new Learner(course({ choice: false, flow: true }, lesson("A")));
  again.go("A");
  expect(again.go("A")).toBe("A");
  expect(again.opening!.delivery).toMatchObject({ attempt: 2, entry: "ab-initio" });
});

test("a suspended lesson resumes with its data, and any other end starts a new attempt", () => {
  const learner = new Learner(course({}, ...abc()));
  learner.go("A");
  expect(learner.values["cmi.entry"]).toBe("ab-initio");
  expect(learner.go("A", { ...SUSPEND, "cmi.suspend_data": "page=3", "cmi.session_time": "PT1M30S" })).toBe("A");
  expect(learner.values).toMatchObject({ "cmi.entry": "resume", "cmi.suspend_data": "page=3", "cmi.total_time": "PT0H1M30S" });
  expect(learner.values["cmi.exit"]).toBeUndefined();
  // It also resumes after another lesson was open in between.
  learner.go("B", { ...SUSPEND, "cmi.session_time": "PT45S" });
  learner.go("A");
  expect(learner.opening!.delivery).toMatchObject({ attempt: 1, entry: "resume" });
  expect(learner.values["cmi.total_time"]).toBe("PT0H2M15S");
  learner.go("A", { "cmi.exit": "normal" });
  expect(learner.opening!.delivery).toMatchObject({ attempt: 2, entry: "ab-initio" });
  expect(learner.values["cmi.suspend_data"]).toBeUndefined();
});

test("a lesson that was closed without terminating goes on with what was saved", () => {
  const learner = new Learner(course({}, ...abc()));
  learner.go("A");
  learner.go("A", { "cmi.location": "2" }, false);
  expect(learner.opening!.delivery).toMatchObject({ attempt: 1, entry: "" });
  expect(learner.values["cmi.location"]).toBe("2");
  const strict = new Learner(course({}, ...abc()), "4th", {}, { keepWithoutSuspend: false });
  strict.go("A");
  strict.go("A", { "cmi.location": "2" }, false);
  expect(strict.values["cmi.location"]).toBeUndefined();
});

test("suspend all comes back to the same lesson", () => {
  const learner = new Learner(course({ choice: false, flow: true }, ...abc()));
  learner.go("A");
  learner.go("continue");
  expect(learner.go("suspendAll", { "cmi.location": "2" })).toContain("suspended");
  expect(learner.go("A")).toBe("B");
  expect(learner.values).toMatchObject({ "cmi.entry": "resume", "cmi.location": "2" });
});

test.each([
  ["time-out", "4th", null],
  ["logout", "4th", null],
  ["logout", "2nd", "A"],
] as const)("an exit of %s leaves the course in the %s edition", (exit, edition, suspended) => {
  const learner = new Learner(course({ flow: true }, ...abc()), edition);
  learner.go("A");
  learner.go("continue", { "cmi.exit": exit });
  expect(learner.opening!.delivery).toBeNull();
  expect(learner.state).toMatchObject({ current: null, suspended });
});

test("abandoning keeps nothing", () => {
  const learner = new Learner(course({ flow: true }, ...abc()));
  learner.go("A");
  learner.go("abandon", { ...PASSED, ...SUSPEND, "cmi.location": "2" });
  expect(learner.status("A").completion).toBeNull();
  expect(learner.go("A")).toBe("A");
  expect(learner.opening!.delivery).toMatchObject({ attempt: 2, entry: "ab-initio" });
});

test("start over forgets everything but goes on counting attempts", () => {
  const learner = new Learner(course({}, ...abc()));
  learner.go("A");
  learner.go("A", { ...SUSPEND, "cmi.location": "2" }, true, true);
  expect(learner.opening!.delivery).toMatchObject({ attempt: 2, entry: "ab-initio" });
  expect(learner.values["cmi.location"]).toBeUndefined();
});

test("a lesson that says nothing counts as completed and satisfied, unless the manifest asks it to say so", () => {
  const byContent = { completionSetByContent: true, objectiveSetByContent: true };
  const learner = new Learner(course({ flow: true }, lesson("A"), lesson("B", byContent)));
  learner.go("A");
  learner.go("continue");
  expect(learner.status("A")).toMatchObject({ completion: true, satisfied: true });
  learner.go("exitAll");
  expect(learner.status("B")).toMatchObject({ completion: null, satisfied: null });
  const browsing = new Learner(course({ flow: true }, ...abc()), "4th", { mode: "browse" });
  browsing.go("A");
  browsing.go("continue", PASSED);
  expect(browsing.status("A")).toMatchObject({ completion: null, satisfied: null });
  expect(browsing.values["cmi.credit"]).toBe("no-credit");
});

test("pre condition rules skip, disable, hide and stop", () => {
  const skip = new Learner(course({ flow: true }, lesson("A"), lesson("B", { preRules: [rule("skip", "always")] }), lesson("C")));
  skip.go("A");
  expect(skip.go("continue")).toBe("C");
  expect(skip.opening!.notes).toEqual(['A rule of the course skipped "B".']);
  expect(skip.go("previous")).toBe("A");

  const disabled = new Learner(course({ flow: true }, lesson("A"), lesson("B", { preRules: [rule("disabled", "not attempted")] })));
  disabled.go("A");
  expect(disabled.can("continue")).toBe(false);
  expect(disabled.can("{target=B}choice")).toBe(false);

  const hidden = new Learner(course({ flow: true }, lesson("A"), lesson("B", { preRules: [rule("hiddenFromChoice", "always")] })));
  hidden.go("A");
  expect(hidden.can("{target=B}choice")).toBe(false);
  expect(hidden.can("continue")).toBe(true);

  const stop = new Learner(course({ flow: true }, lesson("A", { preRules: [rule("stopForwardTraversal", "not satisfied")] }), lesson("B"), lesson("C")));
  stop.go("A");
  expect(stop.can("{target=C}choice", FAILED)).toBe(false);
  expect(stop.can("{target=C}choice", PASSED)).toBe(true);
  // This kind of rule is only about choice.
  expect(stop.can("continue", FAILED)).toBe(true);
});

test("post condition rules retry, move on and leave", () => {
  const after = (action: string, condition: string) => [rule(action, condition)];
  const retry = new Learner(course({ flow: true }, lesson("A", { postRules: after("retry", "not satisfied") }), lesson("B")));
  retry.go("A");
  expect(retry.go("continue", FAILED)).toBe("A");
  expect(retry.opening!.delivery).toMatchObject({ attempt: 2, entry: "ab-initio" });
  expect(retry.go("continue", PASSED)).toBe("B");

  const parent = new Learner(
    course({ flow: true }, group("G", { flow: true, postRules: after("continue", "always") }, lesson("A", { postRules: after("exitParent", "satisfied") }), lesson("B")), lesson("C")),
  );
  parent.go("A");
  expect(parent.go("exit", PASSED)).toBe("C");

  const all = new Learner(course({ flow: true }, lesson("A"), lesson("B", { postRules: after("retryAll", "not satisfied") })));
  all.go("A");
  all.go("continue", PASSED);
  expect(all.go("continue", FAILED)).toBe("A");
  expect(all.status("A")).toEqual({ completion: null, satisfied: null, measure: null });

  // A suspended lesson has not ended, so its rules wait.
  const suspended = new Learner(course({ flow: true }, lesson("A", { postRules: after("retry", "always") }), lesson("B")));
  suspended.go("A");
  expect(suspended.go("continue", SUSPEND)).toBe("B");
});

test("an exit rule on a group ends it", () => {
  const learner = new Learner(
    course({ flow: true }, group("G", { flow: true, exitRules: [rule("exit", "satisfied")], rollupRules: [rollup("satisfied", "any", "satisfied")] }, lesson("A"), lesson("B")), lesson("C")),
  );
  learner.go("A");
  expect(learner.go("continue", FAILED)).toBe("B");
  expect(learner.go("previous", PASSED)).toContain("no lesson before");
  expect(learner.opening!.notes).toEqual(['A rule of the course ended "G".']);
  expect(learner.state!.current).toBe("G");
});

test("attempt limits", () => {
  const learner = new Learner(course({ flow: true }, lesson("A", { attemptLimit: 1 }), lesson("B")));
  learner.go("A");
  expect(learner.go("A", SUSPEND)).toBe("A");
  learner.go("continue");
  expect(learner.can("previous")).toBe(false);
  expect(learner.go("A")).toContain("allows 1 attempt");
});

test("statuses and scores roll up", () => {
  const learner = new Learner(course({ flow: true }, lesson("A", { objectiveMeasureWeight: 3 }), lesson("B"), lesson("C", { tracked: false })));
  learner.go("A");
  learner.go("continue", { ...PASSED, "cmi.score.scaled": "1" });
  expect(learner.status("ORG")).toEqual({ completion: null, satisfied: null, measure: 0.75 });
  learner.go("continue", { ...FAILED, "cmi.score.scaled": "0.4" });
  expect(learner.status("ORG")).toEqual({ completion: true, satisfied: false, measure: 0.85 });
});

test("rollup rules and what they count", () => {
  const after = (rules: Parameters<typeof course>[0], first: Values, second: Values, a = {}) => {
    const learner = new Learner(course({ flow: true, ...rules }, lesson("A", a), lesson("B"), lesson("C")));
    learner.go("A");
    learner.go("continue", first);
    learner.go("continue", second);
    return learner.status("ORG");
  };
  const satisfied = (children: "atLeastCount" | "atLeastPercent" | "none" | "any" | "all", more = {}) => ({
    rollupRules: [rollup("satisfied", children, "satisfied", more)],
  });
  expect(after(satisfied("atLeastCount", { minimumCount: 2 }), PASSED, PASSED).satisfied).toBe(true);
  expect(after(satisfied("atLeastCount", { minimumCount: 2 }), PASSED, FAILED).satisfied).toBeNull();
  expect(after(satisfied("atLeastPercent", { minimumPercent: 0.6 }), PASSED, PASSED).satisfied).toBe(true);
  expect(after(satisfied("atLeastPercent", { minimumPercent: 0.7 }), PASSED, PASSED).satisfied).toBeNull();
  expect(after(satisfied("any"), FAILED, PASSED).satisfied).toBe(true);
  // C is not known yet, and "none" needs to know.
  expect(after(satisfied("none"), FAILED, FAILED).satisfied).toBeNull();
  const optional = new Learner(course({ flow: true }, lesson("A", { requiredForCompleted: "ifAttempted" }), lesson("B")));
  optional.go("B");
  optional.go("exit", PASSED);
  expect(optional.status("ORG")).toMatchObject({ completion: true, satisfied: null });
  const uncounted = new Learner(course({ flow: true }, lesson("A", { rollupObjectiveSatisfied: false }), lesson("B")));
  uncounted.go("B");
  uncounted.go("exit", PASSED);
  expect(uncounted.status("ORG")).toMatchObject({ completion: null, satisfied: true });
});

test("satisfied by measure and completed by measure", () => {
  const byMeasure = { objectives: [primary({ satisfiedByMeasure: true, minMeasure: 0.7 })] };
  const root = course({ flow: true, ...byMeasure, preRules: [] }, lesson("A", {}, { completion: { byMeasure: false, minMeasure: 1, weight: 1 } }), lesson("B", { preRules: [rule("skip", "satisfied")], ...byMeasure }));
  root.root.completion = { byMeasure: true, minMeasure: 0.5, weight: 1 };
  const learner = new Learner(root);
  learner.go("A");
  learner.go("continue", { "cmi.score.scaled": "0.9", "cmi.progress_measure": "1" });
  expect(learner.values["cmi.scaled_passing_score"]).toBe("0.7");
  expect(learner.status("ORG")).toMatchObject({ completion: true, measure: 0.45 });
  learner.go("exit", { "cmi.score.scaled": "0.7", "cmi.progress_measure": "0.2" });
  expect(learner.status("ORG")).toMatchObject({ measure: 0.8 });
  // B now has the passing score, so its own rule skips it.
  expect(learner.go("A")).toBe("A");
  expect(learner.go("continue")).toContain("The course has ended");
});

test("objectives are shared through global ones", () => {
  const map = (target: string, read: Shared[], write: Shared[]) => [{ target, read, write }];
  const learner = new Learner(
    course(
      { flow: true },
      lesson("PRETEST", { objectives: [primary(), primary({ id: "one", maps: map("G1", [], ["satisfied", "measure"]) }), primary({ id: "two", maps: map("G2", [], ["satisfied"]) })] }),
      lesson("ONE", { objectives: [primary({ maps: map("G1", ["satisfied"], []) })], preRules: [rule("skip", "satisfied")] }),
      lesson("TWO", { objectives: [primary({ id: "main" }), primary({ id: "goal", maps: map("G2", ["satisfied"], []) })], preRules: [rule("skip", "satisfied goal")] }),
      lesson("LAST", { objectives: [primary(), primary({ id: "seen", maps: map("G1", ["satisfied", "measure"], []) })] }),
    ),
  );
  learner.go("PRETEST");
  expect(learner.values).toMatchObject({ "cmi.objectives.0.id": "one", "cmi.objectives.1.id": "two" });
  expect(learner.go("continue", { "cmi.objectives.0.success_status": "passed", "cmi.objectives.0.score.scaled": "0.9", "cmi.objectives.1.success_status": "failed" })).toBe("TWO");
  expect(learner.values).toMatchObject({ "cmi.objectives.0.id": "main", "cmi.objectives.1.success_status": "failed" });
  expect(learner.go("continue")).toBe("LAST");
  expect(learner.values).toMatchObject({ "cmi.objectives.0.success_status": "passed", "cmi.objectives.0.score.scaled": "0.9" });
});

test("4th edition data stores are shared between lessons", () => {
  const sharedData = [{ target: "notes", read: true, write: true }];
  const learner = new Learner(course({ flow: true }, lesson("A", {}, { sharedData }), lesson("B", {}, { sharedData: [...sharedData, { target: "other", read: true, write: false }] })));
  learner.go("A");
  expect(learner.values).toMatchObject({ "adl.data.0.id": "notes" });
  learner.go("continue", { "adl.data.0.store": "hello" });
  expect(learner.values).toMatchObject({ "adl.data.0.store": "hello", "adl.data.1.id": "other" });
  expect(learner.values["adl.data.1.store"]).toBeUndefined();
});

test("controls that limit choice", () => {
  const tree = (g: object, h: object) =>
    new Learner(course({ flow: true }, group("G", { flow: true, ...g }, lesson("A"), lesson("B")), group("H", { flow: true, ...h }, lesson("C"), lesson("D")), group("I", { flow: true }, lesson("E"))));
  const from = (learner: Learner) => {
    learner.go("A");
    return ["B", "C", "D", "E"].filter((id) => learner.can(`{target=${id}}choice`)).join("");
  };
  expect(from(tree({}, {}))).toBe("BCDE");
  expect(from(tree({ choiceExit: false }, {}))).toBe("B");
  expect(from(tree({ constrainChoice: true }, {}))).toBe("BCD");
  expect(from(tree({}, { preventActivation: true }))).toBe("BE");
  expect(from(tree({ choice: false }, {}))).toBe("CDE");
  const forward = new Learner(course({ flow: true, forwardOnly: true }, ...abc()));
  forward.go("B");
  expect(forward.can("previous")).toBe(false);
  expect(forward.can("{target=A}choice")).toBe(false);
  expect(forward.can("{target=C}choice")).toBe(true);
});

test("a group that only goes forward is entered at its first lesson, also from behind", () => {
  const learner = new Learner(course({ flow: true }, group("G", { flow: true, forwardOnly: true }, lesson("A"), lesson("B")), lesson("C")));
  learner.go("C");
  expect(learner.go("previous")).toBe("A");
});

test("jump goes anywhere", () => {
  const learner = new Learner(course({ choice: false }, ...abc()));
  expect(learner.go("A")).toContain("The learner has to choose one");
  const inside = new Learner(course({ choice: false, flow: true }, ...abc()));
  inside.go("A");
  expect(inside.go("{target=C}jump")).toBe("C");
});

test("only the first lessons are used when the manifest selects some", () => {
  const learner = new Learner(course({ flow: true, selectionTiming: "once", selectCount: 2 }, ...abc()));
  learner.go("B");
  expect(learner.can("continue")).toBe(false);
  expect(learner.can("{target=C}choice")).toBe(false);
});
