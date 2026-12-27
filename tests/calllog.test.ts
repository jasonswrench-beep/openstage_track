import assert from "node:assert/strict";
import { test } from "node:test";
import { clock, describe } from "../src/calllog.ts";

const time = "2026-01-05T09:00:00.5Z";

test("a call shows its arguments and result exactly, and why it failed", () => {
  const call = { index: 0, kind: "call", time, function: "LMSSetValue", arguments: ["cmi.suspend_data", ' a"b'], returned: "false", errorCode: "405", diagnostic: "Incorrect data type", warnings: [], notes: [] } as const;
  assert.deepEqual(describe(call), [
    "LMSSetValue",
    '"cmi.suspend_data", " a\\"b"',
    '"false"',
    "405: Incorrect data type",
  ]);
});

test("opening and closing the course are told apart in words", () => {
  assert.equal(describe({ index: 0, kind: "launched", time, sco: "ITEM-1", attempt: 2, entry: "resume" })[0], "Opened ITEM-1, attempt 2, resuming");
  assert.equal(describe({ index: 1, kind: "closed", time, finished: false, warnings: [] })[0], "Course closed without finishing");
});

test("times are shown to the millisecond, and an unreadable one as it came", () => {
  assert.equal(clock(time), "09:00:00.500");
  assert.equal(clock("later"), "later");
});
