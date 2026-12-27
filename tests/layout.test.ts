import assert from "node:assert/strict";
import { test } from "node:test";
import { DEFAULT_LAYOUT, LIMITS, parseLayout, resizeByKey } from "../src/layout.ts";

test("arrows move a bar the way they point", () => {
  assert.equal(resizeByKey("tree", 20, "ArrowRight"), 22);
  assert.equal(resizeByKey("tree", 20, "ArrowLeft"), 18);
  assert.equal(resizeByKey("data", 20, "ArrowRight"), 18);
  assert.equal(resizeByKey("log", 30, "ArrowUp"), 32);
  assert.equal(resizeByKey("log", 30, "ArrowRight"), null);
});

test("sizes stop at their limits and always leave room for the course", () => {
  assert.equal(resizeByKey("tree", LIMITS.tree.max, "ArrowRight"), LIMITS.tree.max);
  assert.equal(resizeByKey("log", 30, "Home"), LIMITS.log.min);
  assert.equal(resizeByKey("log", 30, "End"), LIMITS.log.max);
  assert.ok(100 - LIMITS.tree.max - LIMITS.data.max >= 20);
  assert.ok(100 - LIMITS.log.max >= 30);
});

test("a damaged saved layout falls back to the default", () => {
  for (const saved of [null, "", "{", "null", "[]", '{"tree":"wide","data":null}']) assert.deepEqual(parseLayout(saved), DEFAULT_LAYOUT);
  assert.deepEqual(parseLayout('{"tree":30,"data":900,"log":-4}'), { tree: 30, data: LIMITS.data.max, log: LIMITS.log.min });
});
