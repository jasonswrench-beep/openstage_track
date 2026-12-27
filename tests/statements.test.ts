import assert from "node:assert/strict";
import { test } from "node:test";
import { actorKey, actorName, matches, momentOf, objectName, resultText, verbName } from "../src/statements.ts";
import type { StatementEntry } from "../src/types.ts";

const entry = (statement: unknown): StatementEntry => ({
  index: 0,
  received: "2026-01-05T09:00:00.000Z",
  source: "course",
  accepted: true,
  problems: [],
  statement,
});

test("a statement is summed up in words", () => {
  const statement = {
    actor: { name: "Ann", mbox: "mailto:ann@example.com" },
    verb: { id: "http://adlnet.gov/expapi/verbs/passed" },
    object: { id: "https://example.com/1", definition: { name: { en: "Lesson 1" } } },
    result: { success: true, score: { scaled: 0.9 }, duration: "PT1M" },
  };
  assert.equal(actorName(statement), "Ann");
  assert.equal(actorKey(statement), "ann@example.com");
  assert.equal(verbName(statement), "passed");
  assert.equal(objectName(statement), "Lesson 1 (https://example.com/1)");
  assert.equal(resultText(statement), "success true, scaled score 0.9, duration PT1M");
});

test("a refused statement can have any shape", () => {
  for (const statement of [null, 1, "x", [], { actor: 5, verb: [], object: null, result: "x", timestamp: {} }]) {
    assert.equal(actorName(statement), "(no actor)");
    assert.equal(verbName(statement), "(no verb)");
    assert.equal(objectName(statement), "(no object)");
    assert.equal(resultText(statement), "");
    assert.equal(momentOf(entry(statement)).toISOString(), "2026-01-05T09:00:00.000Z");
  }
});

test("the time filters read UTC and include the whole second", () => {
  const at = entry({ timestamp: "2026-01-05T10:00:00.900+01:00" });
  const none = { verb: "", actor: "", from: "", to: "" };
  assert.ok(matches(at, none));
  assert.ok(matches(at, { ...none, from: "2026-01-05T09:00", to: "2026-01-05T09:00" }));
  assert.ok(!matches(at, { ...none, from: "2026-01-05T09:00:01" }));
  assert.ok(!matches(at, { ...none, to: "2026-01-05T08:59:59" }));
  assert.ok(!matches(at, { ...none, verb: "https://example.com/v" }));
});
