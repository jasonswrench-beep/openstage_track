import { expect, test } from "vitest";
import { createScorm12Api, type Scorm12Api } from "../src/api.ts";
import { type Behavior, STANDARD_BEHAVIOR } from "../src/behavior.ts";
import type { CallRecord } from "../src/calls.ts";

interface Bench {
  api: Scorm12Api;
  log: CallRecord[];
  /** Sets a value and returns the error code. */
  set: (name: string, value: unknown) => string;
  /** Reads a value, or returns the error code as "error 201". */
  get: (name: string) => string;
}

function bench(data: Record<string, string> = {}, behavior: Partial<Behavior> = {}): Bench {
  const log: CallRecord[] = [];
  const api = createScorm12Api({
    data: {
      "cmi.core.lesson_status": "not attempted",
      "cmi.core.lesson_mode": "normal",
      "cmi.core.credit": "credit",
      "cmi.core.student_id": "test-learner",
      ...data,
    },
    behavior: { ...STANDARD_BEHAVIOR, ...behavior },
    onCall: (record) => log.push(record),
  });
  const set = (name: string, value: unknown) => {
    const returned = api.LMSSetValue(name, value);
    const code = api.LMSGetLastError();
    expect(returned).toBe(code === "0" ? "true" : "false");
    return code;
  };
  const get = (name: string) => {
    const returned = api.LMSGetValue(name);
    const code = api.LMSGetLastError();
    if (code === "0") return returned;
    expect(returned).toBe("");
    return `error ${code}`;
  };
  return { api, log, set, get };
}

function running(data?: Record<string, string>, behavior?: Partial<Behavior>): Bench {
  const started = bench(data, behavior);
  expect(started.api.LMSInitialize("")).toBe("true");
  return started;
}

test("calls must come in order", () => {
  const { api } = bench();
  const outcome = (returned: string) => [returned, api.LMSGetLastError()];
  expect(outcome(api.LMSGetValue("cmi.core.entry"))).toEqual(["", "301"]);
  expect(outcome(api.LMSSetValue("cmi.core.exit", ""))).toEqual(["false", "301"]);
  expect(outcome(api.LMSCommit(""))).toEqual(["false", "301"]);
  expect(outcome(api.LMSFinish(""))).toEqual(["false", "301"]);
  expect(outcome(api.LMSInitialize(""))).toEqual(["true", "0"]);
  expect(outcome(api.LMSInitialize(""))).toEqual(["false", "101"]);
  expect(outcome(api.LMSFinish(""))).toEqual(["true", "0"]);
  expect(outcome(api.LMSGetValue("cmi.core.entry"))).toEqual(["", "301"]);
  expect(outcome(api.LMSFinish(""))).toEqual(["false", "301"]);
  expect(outcome(api.LMSInitialize(""))).toEqual(["false", "101"]);
});

test.each([undefined, null, "x", 0])("the empty parameter cannot be %s", (parameter) => {
  const { api } = bench();
  expect(api.LMSInitialize(parameter)).toBe("false");
  expect(api.LMSGetLastError()).toBe("201");
  expect(api.LMSInitialize("")).toBe("true");
  expect(api.LMSCommit(parameter)).toBe("false");
  expect(api.LMSFinish(parameter)).toBe("false");
  expect(api.LMSFinish("")).toBe("true");
});

test("error functions explain the last error and keep it", () => {
  const { api, set } = running();
  expect(set("cmi.core.student_id", "me")).toBe("403");
  expect(api.LMSGetErrorString("403")).toBe("Element is read only");
  expect(api.LMSGetErrorString(403)).toBe("Element is read only");
  expect(api.LMSGetErrorString("toString")).toBe("");
  expect(api.LMSGetDiagnostic("")).toContain("cmi.core.student_id");
  expect(api.LMSGetDiagnostic("301")).toBe("Not initialized");
  expect(api.LMSGetLastError()).toBe("403");
  api.LMSCommit("");
  expect(api.LMSGetLastError()).toBe("0");
});

test.each([
  ["cmi.core.exit", "error 404"],
  ["cmi.core.session_time", "error 404"],
  ["cmi.interactions.0.id", "error 404"],
  ["cmi.core.student_id._children", "error 202"],
  ["cmi.core.student_id._count", "error 203"],
  ["cmi.core._count", "error 203"],
  ["cmi.objectives._count", "0"],
  ["cmi.objectives.0.id", "error 201"],
  ["cmi.objectives.0.score._children", "error 201"],
  ["cmi.core.score._children", "raw,min,max"],
  ["cmi._version", "3.4"],
  ["cmi.core", "error 201"],
  ["cmi.core.nothing", "error 201"],
  ["cmi.core.Lesson_Status", "error 201"],
  ["cmi.objectives.00.id", "error 201"],
  ["cmi.objectives.n.id", "error 201"],
  ["cmi.nothing._children", "error 201"],
  ["adl.nav.request", "error 401"],
  ["constructor", "error 401"],
  ["", "error 201"],
])("reading %s gives %s", (name, expected) => {
  expect(running().get(name)).toBe(expected);
});

test.each([
  ["cmi.core._children", "x", "402"],
  ["cmi.objectives._count", "1", "402"],
  ["cmi._version", "1", "402"],
  ["cmi.core.entry", "resume", "403"],
  ["cmi.core.nothing", "x", "201"],
  ["cmi.core", "x", "201"],
  ["cmi.success_status", "passed", "201"],
  ["adl.nav.request", "x", "401"],
  ["cmi.core.lesson_status", "completed", "0"],
  ["cmi.core.lesson_status", "Completed", "405"],
  ["cmi.core.lesson_status", "not attempted", "405"],
  ["cmi.core.score.raw", "0", "0"],
  ["cmi.core.score.raw", 87.5, "0"],
  ["cmi.core.score.raw", "", "0"],
  ["cmi.core.score.raw", "100.1", "405"],
  ["cmi.core.score.raw", "-1", "405"],
  ["cmi.core.score.raw", "1e1", "405"],
  ["cmi.core.score.raw", "80%", "405"],
  ["cmi.core.score.raw", " 80", "405"],
  ["cmi.core.score.raw", undefined, "201"],
  ["cmi.core.exit", "suspend", "0"],
  ["cmi.core.exit", "", "0"],
  ["cmi.core.exit", "normal", "405"],
  ["cmi.core.session_time", "0001:02:03.45", "0"],
  ["cmi.core.session_time", "00:00:10", "0"],
  ["cmi.core.session_time", "1:02:03", "405"],
  ["cmi.core.session_time", "PT1H", "405"],
  ["cmi.student_preference.audio", "-1", "0"],
  ["cmi.student_preference.audio", "101", "405"],
  ["cmi.student_preference.speed", "1.5", "405"],
  ["cmi.student_preference.text", "", "405"],
  ["cmi.objectives.0.id", "has space", "405"],
  ["cmi.objectives.0.status", "not attempted", "0"],
  ["cmi.objectives.1.id", "gap", "201"],
  ["cmi.interactions.0.type", "essay", "405"],
  ["cmi.interactions.0.time", "24:00:00", "405"],
  ["cmi.interactions.0.result", "wrong", "0"],
  ["cmi.interactions.0.result", "0.5", "0"],
  ["cmi.interactions.0.result", "incorrect", "405"],
  ["cmi.interactions.0.correct_responses.0.pattern", "a,b", "0"],
  ["cmi.interactions.0.correct_responses.1.pattern", "gap", "201"],
])("setting %s to %s gives error code %s", (name, value, code) => {
  expect(running().set(name, value)).toBe(code);
});

test("arrays grow one entry at a time", () => {
  const { get, set } = running({ "cmi.objectives.0.id": "saved" });
  expect(get("cmi.objectives._count")).toBe("1");
  expect(set("cmi.objectives.1.id", "new")).toBe("0");
  expect(set("cmi.objectives.1.score.raw", "50")).toBe("0");
  expect(get("cmi.objectives._count")).toBe("2");
  expect(get("cmi.objectives.1.score.raw")).toBe("50");
  expect(get("cmi.objectives.1.score.max")).toBe("");
  expect(set("cmi.interactions.0.objectives.0.id", "new")).toBe("0");
  expect(get("cmi.interactions.0.objectives._count")).toBe("1");
  expect(get("cmi.interactions.0.correct_responses._count")).toBe("0");
});

test("a refused call changes nothing", () => {
  const { api, log, get, set } = running();
  set("cmi.core.lesson_location", "4");
  api.LMSSetValue("cmi.core.lesson_status", "done");
  expect(log.at(-1)).toMatchObject({ errorCode: "405", changes: {} });
  expect(log.at(-1)?.diagnostic).toContain('"done"');
  expect(get("cmi.core.lesson_status")).toBe("not attempted");
  expect(get("cmi.core.lesson_location")).toBe("4");
});

test("comments add up", () => {
  const { api, log, set, get } = running();
  set("cmi.comments", "one ");
  api.LMSSetValue("cmi.comments", "two");
  expect(log.at(-1)?.changes).toEqual({ "cmi.comments": "one two" });
  expect(get("cmi.comments")).toBe("one two");
});

test.each([
  ["cmi.suspend_data", 4096],
  ["cmi.core.lesson_location", 255],
])("%s is checked against its limit of %i", (name, limit) => {
  const { api, log, get } = running();
  const warningsFor = (value: string) => {
    expect(api.LMSSetValue(name, value)).toBe("true");
    return log.at(-1)?.warnings.map((warning) => warning.code);
  };
  expect(warningsFor("x".repeat(limit / 2))).toEqual([]);
  expect(warningsFor("x".repeat(limit))).toEqual(["value-near-limit"]);
  expect(warningsFor("é".repeat(limit / 2 + 1))).toEqual(["value-near-limit"]);
  expect(warningsFor("x".repeat(limit + 1))).toEqual(["value-too-long"]);
  expect(get(name)).toHaveLength(limit + 1);

  const strict = running({}, { overLimit: "reject" });
  expect(strict.set(name, "x".repeat(limit))).toBe("0");
  expect(strict.api.LMSSetValue(name, "x".repeat(limit + 1))).toBe("false");
  expect(strict.log.at(-1)).toMatchObject({
    errorCode: "405",
    warnings: [{ code: "value-too-long" }],
  });
  expect(strict.get(name)).toHaveLength(limit);
});

test.each([
  ["no status, no score", {}, {}, "completed"],
  ["no status while browsing", { "cmi.core.lesson_mode": "browse" }, {}, "browsed"],
  ["a status of its own", {}, { "cmi.core.lesson_status": "incomplete" }, "incomplete"],
  ["a score but no mastery score", {}, { "cmi.core.score.raw": "10" }, "completed"],
  [
    "a score at the mastery score",
    { "cmi.student_data.mastery_score": "80" },
    { "cmi.core.score.raw": "80", "cmi.core.lesson_status": "completed" },
    "passed",
  ],
  [
    "a score below the mastery score",
    { "cmi.student_data.mastery_score": "80" },
    { "cmi.core.score.raw": "9", "cmi.core.lesson_status": "passed" },
    "failed",
  ],
  [
    "a mastery score without credit",
    { "cmi.student_data.mastery_score": "80", "cmi.core.credit": "no-credit" },
    { "cmi.core.score.raw": "9" },
    "completed",
  ],
])("finishing with %s", (_name, data, sets, status) => {
  const { api, log, set } = running(data as Record<string, string>);
  const before = { "cmi.core.lesson_status": "not attempted", ...sets };
  for (const [name, value] of Object.entries(sets)) expect(set(name, value as string)).toBe("0");
  expect(api.LMSFinish("")).toBe("true");
  const changed = before["cmi.core.lesson_status"] !== status;
  expect(log.at(-1)?.changes).toEqual(changed ? { "cmi.core.lesson_status": status } : {});
  expect(log.at(-1)?.notes).toHaveLength(changed ? 1 : 0);
});

test("odd arguments are logged and never throw into the course", () => {
  const { api, log } = running();
  const hostile = {
    toString() {
      throw new Error("no");
    },
  };
  expect(api.LMSGetValue(hostile)).toBe("");
  expect(api.LMSSetValue("cmi.suspend_data", hostile)).toBe("false");
  expect(api.LMSGetLastError()).toBe("101");
  expect(api.LMSGetErrorString(hostile)).toBe("");
  expect(log.at(1)?.arguments).toEqual(["[object]"]);
});

test("a profile can cut text off, count bytes and set its own limits", () => {
  const cutting = running({}, { overLimit: "truncate" });
  expect(cutting.set("cmi.core.lesson_location", "x".repeat(300))).toBe("0");
  expect(cutting.get("cmi.core.lesson_location")).toBe("x".repeat(255));
  const call = cutting.log.find((entry) => entry.function === "LMSSetValue");
  expect(call?.changes).toEqual({ "cmi.core.lesson_location": "x".repeat(255) });
  expect(call?.warnings.map(({ code }) => code)).toEqual(["value-too-long"]);

  const small = running({}, { overLimit: "truncate", lengthIn: "bytes", limits: { "cmi.suspend_data": 5 } });
  expect(small.set("cmi.suspend_data", "ééé")).toBe("0");
  expect(small.get("cmi.suspend_data")).toBe("éé");
});

test("a profile can lack elements", () => {
  const { get, set } = running({}, { unsupported: ["cmi.interactions", "cmi.core.score.max"] });
  expect(set("cmi.interactions.0.id", "q1")).toBe("401");
  expect(get("cmi.interactions._count")).toBe("error 401");
  expect(get("cmi.core.score._children")).toBe("raw,min");
  expect(get("cmi._children")).not.toContain("interactions");
  expect(set("cmi.core.score.raw", "5")).toBe("0");
  expect(set("cmi.interactions_extra", "5")).toBe("201");
});

test("a profile can ignore changes", () => {
  const ignoredChanges = [{ element: "cmi.core.lesson_status", from: ["passed"], to: ["failed", "incomplete"] }];
  const { get, set, log } = running({}, { ignoredChanges });
  set("cmi.core.lesson_status", "incomplete");
  expect(get("cmi.core.lesson_status")).toBe("incomplete");
  set("cmi.core.lesson_status", "passed");
  expect(set("cmi.core.lesson_status", "failed")).toBe("0");
  expect(log.at(-2)?.notes[0]).toContain('kept cmi.core.lesson_status at "passed"');
  expect(get("cmi.core.lesson_status")).toBe("passed");
});

test("a profile can accept calls out of order", () => {
  const { api, set, get } = bench({}, { callOrder: "lenient" });
  expect(set("cmi.core.lesson_location", "2")).toBe("0");
  expect(api.LMSInitialize("")).toBe("true");
  expect(api.LMSInitialize("")).toBe("true");
  expect(api.LMSFinish("")).toBe("true");
  expect(get("cmi.core.lesson_location")).toBe("2");
});

test("a profile can leave the status alone when the course finishes", () => {
  const mastery = { "cmi.student_data.mastery_score": "80" };
  const { api, log, set } = running(mastery, { scoreDecidesStatus: false, completeOnTerminate: false });
  set("cmi.core.score.raw", "90");
  api.LMSFinish("");
  expect(log.at(-1)?.changes).toEqual({});
});
