import { expect, test } from "vitest";
import { type Behavior, STANDARD_BEHAVIOR } from "../../scorm12/src/behavior.ts";
import type { CallRecord } from "../../scorm12/src/calls.ts";
import { createScorm2004Api, DataModel, type ModelOptions } from "../src/index.ts";

const DATA = {
  "cmi.completion_status": "unknown",
  "cmi.success_status": "unknown",
  "cmi.learner_id": "test-learner",
};

function bench(options: Omit<Partial<ModelOptions>, "behavior"> & { behavior?: Partial<Behavior> } = {}) {
  const log: CallRecord[] = [];
  let terminated = 0;
  const behavior = { ...STANDARD_BEHAVIOR, ...options.behavior };
  const model = new DataModel({ edition: "4th", ...options, values: { ...DATA, ...options.values }, behavior });
  const api = createScorm2004Api({
    model,
    behavior,
    onCall: (record) => log.push(record),
    onTerminated: () => (terminated += 1),
  });
  /** Sets a value and returns the error code. */
  const set = (name: string, value: unknown) => {
    const returned = api.SetValue(name, value);
    const code = api.GetLastError();
    expect(returned).toBe(code === "0" ? "true" : "false");
    return code;
  };
  /** Reads a value, or returns the error code as "error 401". */
  const get = (name: string) => {
    const returned = api.GetValue(name);
    const code = api.GetLastError();
    if (code === "0") return returned;
    expect(returned).toBe("");
    return `error ${code}`;
  };
  /** The record of the latest SetValue, Terminate or other call that did something. */
  const last = () => log.filter((record) => !record.function.startsWith("GetLast")).at(-1)!;
  return { api, log, set, get, last, terminated: () => terminated };
}

function running(options?: Parameters<typeof bench>[0]) {
  const started = bench(options);
  expect(started.api.Initialize("")).toBe("true");
  return started;
}

test("each call out of order has its own error code", () => {
  const { api } = bench();
  const code = (returned: string, expected: string) => {
    expect(returned).toBe(expected);
    return api.GetLastError();
  };
  expect(code(api.GetValue("cmi.entry"), "")).toBe("122");
  expect(code(api.SetValue("cmi.exit", ""), "false")).toBe("132");
  expect(code(api.Commit(""), "false")).toBe("142");
  expect(code(api.Terminate(""), "false")).toBe("112");
  expect(code(api.Initialize("x"), "false")).toBe("201");
  expect(code(api.Initialize(""), "true")).toBe("0");
  expect(code(api.Initialize(""), "false")).toBe("103");
  expect(code(api.Commit(null), "false")).toBe("201");
  expect(code(api.Terminate(""), "true")).toBe("0");
  expect(code(api.GetValue("cmi.entry"), "")).toBe("123");
  expect(code(api.SetValue("cmi.exit", ""), "false")).toBe("133");
  expect(code(api.Commit(""), "false")).toBe("143");
  expect(code(api.Terminate(""), "false")).toBe("113");
  expect(code(api.Initialize(""), "false")).toBe("104");
});

test("error functions explain the last error and keep it", () => {
  const { api, set } = running();
  expect(set("cmi.learner_id", "me")).toBe("404");
  expect(api.GetErrorString("404")).toBe("Data Model Element Is Read Only");
  expect(api.GetErrorString("999")).toBe("");
  expect(api.GetDiagnostic("")).toContain("cmi.learner_id");
  expect(api.GetLastError()).toBe("404");
});

test("unknown names, groups and keywords", () => {
  const { get, set } = running();
  expect(get("cmi._version")).toBe("1.0");
  expect(get("cmi.score._children")).toBe("scaled,raw,min,max");
  expect(get("cmi.objectives._children")).toBe("id,score,success_status,completion_status,progress_measure,description");
  expect(get("cmi.objectives._count")).toBe("0");
  expect(get("cmi.core.lesson_status")).toBe("error 401");
  expect(get("cmi.location._children")).toBe("error 301");
  expect(get("cmi.score._count")).toBe("error 301");
  expect(get("cmi.objectives.0.id")).toBe("error 301");
  expect(get("")).toBe("error 301");
  expect(set("", "x")).toBe("351");
  expect(set("cmi.score", "1")).toBe("351");
  expect(set("cmi.interactions._count", "1")).toBe("404");
  expect(set("cmi._version", "2")).toBe("404");
  expect(set("cmi.Location", "x")).toBe("401");
  expect(get("cmi.location")).toBe("error 403");
  expect(set("cmi.location", "")).toBe("0");
  expect(get("cmi.location")).toBe("");
  expect(get("cmi.exit")).toBe("error 405");
});

test.each([
  ["cmi.score.scaled", ["0.85", "-1", "1", ".5"], ["85%", "", "1e-1"], ["1.01", "-2"]],
  ["cmi.score.raw", ["85", "-3.5"], ["high"], []],
  ["cmi.progress_measure", ["0", "1"], ["all"], ["-0.1", "1.5"]],
  ["cmi.completion_status", ["completed", "not attempted", "unknown"], ["passed", ""], []],
  ["cmi.success_status", ["passed", "failed"], ["completed"], []],
  ["cmi.exit", ["suspend", "normal", ""], ["Suspend"], []],
  ["cmi.session_time", ["PT0S", "PT1H5M3.25S", "P1DT2H", "P1Y"], ["00:01:00", "P", "PT", "PT1.234S", "PT5"], []],
  ["cmi.learner_preference.audio_level", ["0", "2.5"], ["loud"], ["-1"]],
  ["cmi.learner_preference.audio_captioning", ["-1", "1"], ["2"], []],
  ["cmi.learner_preference.language", ["", "en", "fr-CA"], ["english language"], []],
  [
    "cmi.comments_from_learner.0.timestamp",
    ["2026", "2026-02-28", "2026-01-31T09:30:00", "2026-01-31T09:30:00.5Z", "2026-01-31T09:30:00-05:00"],
    ["2026-02-30", "2026-01-31 09:30", "2026-01-31T25:00:00", "31/01/2026", "1950"],
    [],
  ],
  ["cmi.comments_from_learner.0.comment", ["Fine", "{lang=fr}Bien"], ["{lang=}x"], []],
])("%s takes the values that the standard allows", (name, good, wrongType, outOfRange) => {
  const { set } = running();
  for (const value of good) expect([value, set(name, value)]).toEqual([value, "0"]);
  for (const value of wrongType) expect([value, set(name, value)]).toEqual([value, "406"]);
  for (const value of outOfRange) expect([value, set(name, value)]).toEqual([value, "407"]);
});

test("objectives need an identifier first, and keep it", () => {
  const { set, get } = running();
  expect(set("cmi.objectives.0.success_status", "passed")).toBe("408");
  expect(set("cmi.objectives.1.id", "one")).toBe("351");
  expect(set("cmi.objectives.0.id", "has space")).toBe("406");
  expect(set("cmi.objectives.0.id", "one")).toBe("0");
  expect(get("cmi.objectives.0.success_status")).toBe("unknown");
  expect(get("cmi.objectives.0.score.scaled")).toBe("error 403");
  expect(set("cmi.objectives.0.id", "one")).toBe("0");
  expect(set("cmi.objectives.0.id", "two")).toBe("351");
  expect(set("cmi.objectives.1.id", "one")).toBe("351");
  expect(get("cmi.objectives._count")).toBe("1");
});

test("interactions need an identifier, and a type before answers", () => {
  const { set, get } = running();
  expect(set("cmi.interactions.0.type", "choice")).toBe("408");
  expect(set("cmi.interactions.0.id", "q1")).toBe("0");
  expect(set("cmi.interactions.0.learner_response", "a")).toBe("408");
  expect(set("cmi.interactions.0.type", "multiple")).toBe("406");
  expect(set("cmi.interactions.0.type", "choice")).toBe("0");
  expect(set("cmi.interactions.0.correct_responses.0.pattern", "a[,]b")).toBe("0");
  expect(set("cmi.interactions.0.correct_responses.1.pattern", "a[,]b")).toBe("351");
  expect(set("cmi.interactions.0.correct_responses.1.pattern", "c")).toBe("0");
  expect(set("cmi.interactions.0.objectives.0.id", "one")).toBe("0");
  expect(set("cmi.interactions.0.objectives.1.id", "one")).toBe("351");
  expect(set("cmi.interactions.0.result", "wrong")).toBe("406");
  expect(set("cmi.interactions.0.result", "incorrect")).toBe("0");
  // Unlike in SCORM 1.2, a course can read them back.
  expect(get("cmi.interactions.0.correct_responses._count")).toBe("2");
  expect(get("cmi.interactions.0.result")).toBe("incorrect");
  expect(set("cmi.interactions.1.id", "q2")).toBe("0");
  expect(set("cmi.interactions.1.type", "true-false")).toBe("0");
  expect(set("cmi.interactions.1.correct_responses.0.pattern", "true")).toBe("0");
  expect(set("cmi.interactions.1.correct_responses.1.pattern", "false")).toBe("351");
});

test.each([
  ["true-false", ["true"], ["t", "1"], ["false"], ["yes"]],
  ["choice", ["a", "a[,]b", ""], ["a[,]a", "a b"], ["b[,]a"], ["a[,]"]],
  ["fill-in", ["{case_matters=true}{order_matters=false}{lang=en}one[,]two"], ["{case_matters=maybe}one"], ["one[,]two"], ["{lang=?}x"]],
  ["long-fill-in", ["{case_matters=false}text"], ["{order_matters=true}text"], ["Any text, at all"], ["{lang=?}x"]],
  ["matching", ["a[.]1[,]b[.]2"], ["a,1", "a[.]1[,]b"], ["a[.]2"], ["a"]],
  ["performance", ["{order_matters=false}open[.]1[:]3[,]close[.]", "[.]twice"], ["open", "[.]"], ["open[.]2"], ["open"]],
  ["sequencing", ["a[,]b[,]a"], ["a b"], ["b[,]a"], ["a[,]"]],
  ["likert", ["agree"], ["", "strongly agree"], ["agree"], [""]],
  ["numeric", ["1[:]10", "[:]5", "[:]"], ["5", "10[:]1", "a[:]b"], ["7.5"], ["seven"]],
  ["other", ["anything at all"], [], ["", "x y"], []],
])("answers of type %s", (type, patterns, badPatterns, responses, badResponses) => {
  const { set } = running();
  set("cmi.interactions.0.id", "q");
  set("cmi.interactions.0.type", type);
  const check = (element: string, values: string[], code: string) => {
    for (const value of values) expect([value, set(`cmi.interactions.0.${element}`, value)]).toEqual([value, code]);
  };
  check("correct_responses.0.pattern", badPatterns, "406");
  check("correct_responses.0.pattern", patterns, "0");
  check("learner_response", badResponses, "406");
  check("learner_response", responses, "0");
});

test("the text limit for suspend data grew after the 2nd edition", () => {
  const long = "x".repeat(4001);
  for (const [edition, codes] of [["2nd", ["value-too-long"]], ["3rd", []]] as const) {
    const { set, get, last } = running({ edition });
    expect(set("cmi.suspend_data", long)).toBe("0");
    expect(last().warnings.map(({ code }) => code)).toEqual(codes);
    expect(get("cmi.suspend_data")).toBe(long);
  }
  const { set, last } = running();
  set("cmi.suspend_data", "x".repeat(64_001));
  expect(last().warnings[0]?.message).toContain("SCORM 2004 4th edition limit is 64000");
});

test("a language code in front of a comment does not count towards its limit", () => {
  const { set, last } = running({ behavior: { overLimit: "truncate" } });
  set("cmi.comments_from_learner.0.comment", `{lang=en}${"x".repeat(4000)}y`);
  expect(last().warnings[0]?.code).toBe("value-too-long");
  expect(last().changes["cmi.comments_from_learner.0.comment"]).toBe(`{lang=en}${"x".repeat(4000)}`);
});

test("a status that a threshold overrules is reported at the end, whatever the order of the calls", () => {
  const values = { "cmi.scaled_passing_score": "0.7" };
  for (const [score, codes] of [["0.8", []], ["0.6", ["status-overridden"]], [null, ["status-overridden"]]] as const) {
    const { set, api, last } = running({ values });
    set("cmi.success_status", "passed");
    if (score) set("cmi.score.scaled", score);
    expect(last().warnings).toEqual([]);
    api.Terminate("");
    expect(last().warnings.map(({ code }) => code)).toEqual(codes);
  }
});

test("thresholds in the manifest decide the statuses", () => {
  const { set, get, last } = running({ values: { "cmi.completion_threshold": "0.8", "cmi.scaled_passing_score": "0.7" } });
  set("cmi.completion_status", "completed");
  expect(last().notes[0]).toContain('to "unknown"');
  expect(get("cmi.completion_status")).toBe("unknown");
  set("cmi.progress_measure", "0.5");
  expect(get("cmi.completion_status")).toBe("incomplete");
  set("cmi.progress_measure", "0.8");
  expect(last()).toMatchObject({ changes: { "cmi.completion_status": "completed" }, warnings: [] });
  set("cmi.score.scaled", "0.69");
  expect(get("cmi.success_status")).toBe("failed");
  set("cmi.score.scaled", "0.7");
  expect(get("cmi.success_status")).toBe("passed");
});

test("navigation requests depend on the edition", () => {
  const allows = ({ type }: { type: string }) => (type === "continue" ? true : type === "previous" ? false : undefined);
  const { set, get } = running({ allows });
  expect(get("adl.nav.request")).toBe("_none_");
  for (const request of ["continue", "suspendAll", "{target=ITEM-2}choice", "{target=ITEM-2}jump", "_none_"]) {
    expect([request, set("adl.nav.request", request)]).toEqual([request, "0"]);
  }
  for (const request of ["next", "choice", "{target=}choice", ""]) {
    expect([request, set("adl.nav.request", request)]).toEqual([request, "406"]);
  }
  expect(get("adl.nav.request_valid.continue")).toBe("true");
  expect(get("adl.nav.request_valid.previous")).toBe("false");
  expect(get("adl.nav.request_valid.choice.{target=ITEM.2}")).toBe("unknown");
  expect(get("adl.nav.request_valid.sideways")).toBe("error 401");
  expect(set("adl.nav.request_valid.continue", "true")).toBe("404");

  const second = running({ edition: "2nd" });
  expect(second.set("adl.nav.request", "suspendAll")).toBe("406");
  expect(second.set("adl.nav.request", "{target=ITEM-2}jump")).toBe("406");
});

test("shared data stores follow the rights in the manifest", () => {
  const values = { "adl.data.0.id": "notes", "adl.data.1.id": "secret" };
  const sharedData = [
    { read: true, write: false },
    { read: false, write: true },
  ];
  const { set, get } = running({ values, sharedData });
  expect(get("adl.data._count")).toBe("2");
  expect(get("adl.data.0.id")).toBe("notes");
  expect(get("adl.data.0.store")).toBe("error 403");
  expect(set("adl.data.0.store", "x")).toBe("404");
  expect(set("adl.data.1.store", "x")).toBe("0");
  expect(get("adl.data.1.store")).toBe("error 405");
  expect(set("adl.data.2.store", "x")).toBe("351");
  expect(running({ edition: "3rd", values, sharedData }).get("adl.data._count")).toBe("error 401");
});

test("forgetting to suspend is reported when the course ends", () => {
  const finish = (values: [string, string][]) => {
    const { api, set, last } = running();
    for (const [name, value] of values) set(name, value);
    api.Terminate("");
    return last().warnings.map(({ code }) => code);
  };
  const place: [string, string] = ["cmi.location", "page-3"];
  expect(finish([place])).toEqual(["data-not-resumed"]);
  expect(finish([place, ["cmi.exit", "suspend"]])).toEqual([]);
  expect(finish([place, ["adl.nav.request", "suspendAll"]])).toEqual([]);
  expect(finish([place, ["cmi.completion_status", "completed"]])).toEqual([]);
  expect(finish([])).toEqual([]);
});

test("a profile changes what the LMS does", () => {
  const { api, set, get, terminated } = bench({
    behavior: { callOrder: "lenient", unsupported: ["cmi.interactions"], scoreDecidesStatus: false },
    values: { "cmi.scaled_passing_score": "0.7" },
  });
  expect(set("cmi.score.scaled", "0.9")).toBe("0");
  expect(get("cmi.success_status")).toBe("unknown");
  expect(set("cmi.interactions.0.id", "q")).toBe("402");
  api.Terminate("");
  expect(terminated()).toBe(1);
});
