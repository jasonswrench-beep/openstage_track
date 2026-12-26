import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path: string) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

// A release is built from the tag v<version>, and stops if one of these says something else.
test("the version is the same everywhere a release looks for it", () => {
  const { version } = JSON.parse(read("src-tauri/tauri.conf.json"));
  assert.match(version, /^\d+\.\d+\.\d+$/);
  assert.equal(JSON.parse(read("package.json")).version, version, "package.json");
  const lock = JSON.parse(read("package-lock.json"));
  assert.equal(lock.version, version, "package-lock.json");
  assert.equal(lock.packages[""].version, version, "package-lock.json, the first package");
  assert.equal(/^\[package\][^[]*?^version = "([^"]+)"/ms.exec(read("src-tauri/Cargo.toml"))?.[1], version, "Cargo.toml");
  assert.equal(/^name = "openstage-track"\nversion = "([^"]+)"/m.exec(read("src-tauri/Cargo.lock"))?.[1], version, "Cargo.lock");
});
