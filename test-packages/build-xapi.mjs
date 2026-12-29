// Builds the cmi5 and xAPI test packages. Needs Node 20 or later and nothing else.
//
//   node test-packages/build-xapi.mjs           write the zips and each EXPECTED.md
//   node test-packages/build-xapi.mjs --check   fail if the committed files are out of date
//
// Every broken package is the baseline course with one change. The expected
// findings are written by hand in cmi5/expected.json and xapi/expected.json and
// are never derived from this script, so the two can be compared.

import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { zip } from "./zip.mjs";

const ROOT = dirname(fileURLToPath(import.meta.url));

// --- Course content --------------------------------------------------------

const COURSE_JS = `// Reads the launch address, then takes the steps listed in SESSION, one after another.
const query = new URLSearchParams(location.search);
const CMI5 = "https://w3id.org/xapi/cmi5/context/";
const VERBS = "http://adlnet.gov/expapi/verbs/";

let authorization = query.get("auth");
let version = "1.0.3";
let launchData = {};

function request(method, resource, parameters, body, headers = {}) {
  const address = query.get("endpoint") + resource + "?" + new URLSearchParams(parameters);
  const all = { Authorization: authorization, "X-Experience-API-Version": version, ...headers };
  if (!all.Authorization) delete all.Authorization;
  if (!version) delete all["X-Experience-API-Version"];
  if (body !== undefined) all["Content-Type"] = "application/json";
  return fetch(address, { method, headers: all, body: body === undefined ? undefined : JSON.stringify(body) });
}

const stateOf = (stateId) => ({
  stateId,
  activityId: query.get("activityId") || query.get("activity_id"),
  agent: query.get("actor"),
  registration: query.get("registration"),
});

/** A correct statement: one of cmi5's own if this is a cmi5 launch. */
function statement(verb) {
  const isScored = verb === "passed" || verb === "failed";
  const made = {
    id: crypto.randomUUID(),
    actor: JSON.parse(query.get("actor")),
    verb: { id: VERBS + verb, display: { "en-US": verb } },
    object: { objectType: "Activity", id: stateOf().activityId },
    context: { ...structuredClone(launchData.contextTemplate), registration: query.get("registration") },
    timestamp: new Date().toISOString(),
  };
  if (verb !== "initialized") made.result = { duration: "PT1M" };
  if (verb === "completed") made.result.completion = true;
  if (isScored) Object.assign(made.result, { success: verb === "passed", score: { scaled: verb === "passed" ? 0.9 : 0.5 } });
  if (query.has("fetch")) {
    const category = [{ id: CMI5 + "categories/cmi5" }];
    if (isScored || verb === "completed") category.push({ id: CMI5 + "categories/moveon" });
    made.context.contextActivities = { ...made.context.contextActivities, category };
    if (isScored) made.context.extensions[CMI5 + "extensions/masteryscore"] = launchData.masteryScore;
  }
  return made;
}

/** Sets the value at a path in an object, or removes it if the value is null. */
function change(object, [...path], value) {
  const last = path.pop();
  const parent = path.reduce((at, name) => at[name], object);
  if (value === null) delete parent[last];
  else parent[last] = value;
}

const STEPS = {
  async token() {
    const answer = await fetch(query.get("fetch"), { method: "POST" });
    const token = (await answer.clone().json())["auth-token"];
    if (token) authorization = "Basic " + token;
    return answer;
  },
  async launchData() {
    const answer = await request("GET", "activities/state", stateOf("LMS.LaunchData"));
    launchData = await answer.clone().json();
    return answer;
  },
  preferences: () => request("GET", "agents/profile", { profileId: "cmi5LearnerPreferences", agent: query.get("actor") }),
  send(verb, ...changes) {
    const made = statement(verb);
    for (const [path, value] of changes) change(made, path, value);
    return made.id ? request("PUT", "statements", { statementId: made.id }, made) : request("POST", "statements", {}, made);
  },
  save: (name, content) => request("PUT", "activities/state", stateOf(name), content),
  read: (name) => request("GET", "activities/state", stateOf(name)),
  // These two change how later requests are made, and send nothing.
  useVersion: (text) => void (version = text),
  useBareToken: () => void (authorization = authorization.replace("Basic ", "")),
};

addEventListener("load", async () => {
  const log = document.getElementById("log");
  for (const [step, ...details] of SESSION) {
    const answer = await STEPS[step](...details);
    if (!answer) continue;
    const line = document.createElement("li");
    line.textContent = step + " " + (typeof details[0] === "string" ? details[0] + " " : "") + "was answered with " + answer.status;
    log.append(line);
  }
  document.body.dataset.done = "true";
});
`;

const page = (title, session = "session.js") => `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>${title}</title>
<script src="scripts/${session}"></script>
<script src="scripts/course.js"></script>
</head>
<body>
<h1>${title}</h1>
<p>This test page sends a fixed set of requests to the record store when it loads.</p>
<ol id="log"></ol>
</body>
</html>
`;

const sessionJs = (steps) => `const SESSION = [\n${steps.map((step) => `  ${JSON.stringify(step)}`).join(",\n")}\n];\n`;

/** What every cmi5 course does first. */
const OPENING = [["token"], ["launchData"], ["preferences"], ["send", "initialized"]];
const CMI5_SESSION = [...OPENING, ["send", "completed"], ["send", "passed"], ["send", "terminated"]];
const XAPI_SESSION = [["send", "initialized"], ["send", "completed"], ["send", "passed"]];

const langstring = (text) => `<langstring lang="en-US">${text}</langstring>`;

const CMI5_XML = `<?xml version="1.0" encoding="UTF-8"?>
<courseStructure xmlns="https://w3id.org/xapi/profiles/cmi5/v1/CourseStructure.xsd">
  <course id="https://example.com/course">
    <title>${langstring("Test course")}</title>
    <description>${langstring("A course for testing.")}</description>
  </course>
  <objectives>
    <objective id="https://example.com/course/objective-1">
      <title>${langstring("Objective 1")}</title>
      <description>${langstring("Know the first thing.")}</description>
    </objective>
  </objectives>
  <au id="https://example.com/course/lesson-1" moveOn="CompletedAndPassed" masteryScore="0.8" launchMethod="AnyWindow">
    <title>${langstring("Lesson 1")}</title>
    <description>${langstring("The first lesson.")}</description>
    <objectives><objective idref="https://example.com/course/objective-1"/></objectives>
    <url>index.html</url>
    <launchParameters>level=2</launchParameters>
  </au>
</courseStructure>
`;

const TINCAN_XML = `<?xml version="1.0" encoding="UTF-8"?>
<tincan xmlns="http://projecttincan.com/tincan.xsd">
  <activities>
    <activity id="https://example.com/course" type="http://adlnet.gov/expapi/activities/course">
      <name>Test course</name>
      <description lang="en-US">A course for testing.</description>
      <launch lang="en-US">index.html</launch>
    </activity>
  </activities>
</tincan>
`;

const course = (steps) => ({
  "index.html": page("Lesson 1"),
  "scripts/course.js": COURSE_JS,
  "scripts/session.js": sessionJs(steps),
});
const cmi5 = (steps = CMI5_SESSION) => ({ "cmi5.xml": CMI5_XML, ...course(steps) });
const xapi = (steps = XAPI_SESSION) => ({ "tincan.xml": TINCAN_XML, ...course(steps) });

/** The files of a cmi5 lesson, for a website of its own. */
export const lessonFiles = () => course(CMI5_SESSION);
/** The course structure of the baseline, with its lesson at another address. */
export const courseStructure = (url) => replace(CMI5_XML, "<url>index.html</url>", `<url>${url}</url>`);

// --- Single changes to the baseline ----------------------------------------

/** Replaces text that must occur exactly once, so a change can't silently miss. */
function replace(text, from, to) {
  const parts = text.split(from);
  if (parts.length !== 2) throw new Error(`Expected one of ${JSON.stringify(from)}, found ${parts.length - 1}`);
  return parts.join(to);
}

function edit(files, from, to) {
  const [manifest] = Object.keys(files);
  return { ...files, [manifest]: replace(files[manifest], from, to) };
}

const rename = (files, from, to) => {
  if (!(from in files)) throw new Error(`No file ${from}`);
  return Object.fromEntries(Object.entries(files).map(([name, data]) => [name === from ? to : name, data]));
};
const without = (files, gone) => {
  if (!(gone in files)) throw new Error(`No file ${gone}`);
  return Object.fromEntries(Object.entries(files).filter(([name]) => name !== gone));
};
const inFolder = (files, folder) => Object.fromEntries(Object.entries(files).map(([name, data]) => [`${folder}/${name}`, data]));

/** The cmi5 session with other steps in place of "completed" and "passed". */
const middle = (...steps) => cmi5([...OPENING, ...steps, ["send", "terminated"]]);
const CATEGORY = ["context", "contextActivities", "category"];
const MASTERY = ["context", "extensions", "https://w3id.org/xapi/cmi5/context/extensions/masteryscore"];

const au = (number, attributes, url, more = "") => `<au id="https://example.com/course/lesson-${number}"${attributes}>
        <title>${langstring(`Lesson ${number}`)}</title>
        <description>${langstring(`Lesson number ${number}.`)}</description>
        <url>${url}</url>${more}
      </au>`;

const BLOCKS_XML = `<?xml version="1.0" encoding="UTF-8"?>
<courseStructure xmlns="https://w3id.org/xapi/profiles/cmi5/v1/CourseStructure.xsd">
  <course id="https://example.com/course">
    <title>${langstring("Course with blocks")}</title>
    <description>${langstring("Two blocks, one inside the other.")}</description>
  </course>
  <block id="https://example.com/course/part-1">
    <title>${langstring("Part 1")}</title>
    <description>${langstring("The outer block.")}</description>
    <block id="https://example.com/course/part-1/section-1">
      <title>${langstring("Section 1")}</title>
      <description>${langstring("The inner block.")}</description>
      ${au(1, ' moveOn="Completed"', "lesson-1.html?lang=en#start")}
    </block>
    ${au(2, ' moveOn="Passed" masteryScore="0.8"', "lesson-2.html")}
  </block>
  ${au(3, "", "lesson-3.html", "\n        <entitlementKey>key-3</entitlementKey>")}
</courseStructure>
`;

const SETS = {
  cmi5: {
    good: {
      "single-au": () => cmi5(),
      "blocks": () => ({
        "cmi5.xml": BLOCKS_XML,
        "lesson-1.html": page("Lesson 1", "complete.js"),
        "lesson-2.html": page("Lesson 2", "pass.js"),
        "lesson-3.html": page("Lesson 3", "look.js"),
        "scripts/course.js": COURSE_JS,
        "scripts/complete.js": sessionJs([...OPENING, ["send", "completed"], ["send", "terminated"]]),
        "scripts/pass.js": sessionJs([...OPENING, ["send", "passed"], ["send", "terminated"]]),
        "scripts/look.js": sessionJs([...OPENING, ["send", "terminated"]]),
      }),
      "own-window": () => edit(cmi5(), "AnyWindow", "OwnWindow"),
      "extra-statements-and-state": () => middle(
        ["read", "bookmark"],
        ["save", "bookmark", { page: 2 }],
        ["read", "bookmark"],
        ["send", "experienced", [CATEGORY, null], [["object", "id"], "https://example.com/course/page-2"]],
        ["send", "completed"],
        ["send", "passed"],
      ),
      "with-scorm-manifest": () => ({ ...cmi5(), "imsmanifest.xml": "<manifest/>" }),
    },
    broken: {
      "manifest-malformed": () => edit(cmi5(), "</courseStructure>", ""),
      "manifest-in-folder": () => inFolder(cmi5(), "course"),
      "manifest-wrong-case": () => rename(cmi5(), "cmi5.xml", "CMI5.xml"),
      "manifest-wrong-namespace": () => edit(cmi5(), "cmi5/v1/CourseStructure.xsd", "cmi5/CourseStructure.xsd"),
      "manifest-no-description": () => edit(cmi5(), `    <description>${langstring("The first lesson.")}</description>\n`, ""),
      "manifest-wrong-order": () => edit(cmi5(),
        "<url>index.html</url>\n    <launchParameters>level=2</launchParameters>",
        "<launchParameters>level=2</launchParameters>\n    <url>index.html</url>"),
      "manifest-move-on-unknown": () => edit(cmi5(), 'moveOn="CompletedAndPassed"', 'moveOn="PassedAndCompleted"'),
      "manifest-mastery-score-percent": () => edit(cmi5(), 'masteryScore="0.8"', 'masteryScore="80"'),
      "id-not-an-address": () => edit(cmi5(), "https://example.com/course/lesson-1", "lesson-1"),
      "id-duplicate": () => edit(cmi5(), '"https://example.com/course/lesson-1"', '"https://example.com/course"'),
      "objective-unresolved": () => edit(cmi5(), 'idref="https://example.com/course/objective-1"', 'idref="https://example.com/course/objective-9"'),
      "launch-empty": () => edit(cmi5(), "<url>index.html</url>", "<url></url>"),
      "launch-outside-package": () => edit(cmi5(), "<url>index.html</url>", "<url>../index.html</url>"),
      "launch-parameter-conflict": () => edit(cmi5(), "<url>index.html</url>", "<url>index.html?registration=1</url>"),
      "launch-file-missing": () => without(cmi5(), "index.html"),
      "launch-file-wrong-case": () => rename(cmi5(), "index.html", "Index.html"),
      "launch-file-empty": () => ({ ...cmi5(), "index.html": "" }),

      // Run-time: these packages pass inspection and go wrong when played
      "runtime-token-never-fetched": () => cmi5([]),
      "runtime-token-fetched-twice": () => cmi5([["token"], ...CMI5_SESSION]),
      "runtime-token-without-basic": () => cmi5([...CMI5_SESSION, ["useBareToken"], ["read", "bookmark"]]),
      "runtime-no-version-header": () => cmi5([...CMI5_SESSION, ["useVersion", ""], ["read", "bookmark"]]),
      "runtime-launch-data-not-read": () => cmi5(CMI5_SESSION.filter(([step, verb]) => step !== "launchData" && verb !== "completed" && verb !== "passed")),
      "runtime-preferences-not-read": () => cmi5(CMI5_SESSION.filter(([step]) => step !== "preferences")),
      "runtime-no-initialized": () => cmi5(CMI5_SESSION.filter(([, verb]) => verb !== "initialized")),
      "runtime-no-terminated": () => cmi5(CMI5_SESSION.filter(([, verb]) => verb !== "terminated")),
      "runtime-after-terminated": () => cmi5([...OPENING, ["send", "passed"], ["send", "terminated"], ["send", "completed"]]),
      "runtime-passed-and-failed": () => middle(["send", "failed"], ["send", "passed"]),
      "runtime-completed-twice": () => middle(["send", "completed"], ["send", "completed"]),
      "runtime-passed-below-mastery": () => middle(["send", "passed", [["result", "score"], { scaled: 0.6 }]]),
      "runtime-mastery-score-not-repeated": () => middle(["send", "passed", [MASTERY, null]]),
      "runtime-no-duration": () => middle(["send", "completed", [["result", "duration"], null]]),
      "runtime-no-category": () => middle(["send", "completed", [CATEGORY, null]]),
      "runtime-no-context-template": () => middle(
        ["send", "completed", [["context", "extensions"], null], [["context", "contextActivities", "grouping"], null]]),
      "runtime-publisher-id-as-object": () => middle(["send", "completed", [["object", "id"], "https://example.com/course/lesson-1"]]),
      "runtime-timestamp-not-utc": () => middle(["send", "completed", [["timestamp"], "2099-01-01T09:00:00+01:00"]]),
      "runtime-statement-invalid": () => middle(["send", "completed", [["result", "duration"], "1 minute"]]),
    },
  },
  xapi: {
    good: {
      "single-activity": () => xapi(),
      "in-folder": () => inFolder(xapi(), "course"),
      "several-activities": () => edit(xapi(), "  </activities>", `    <activity id="https://example.com/course/question-1" type="http://adlnet.gov/expapi/activities/interaction">
      <name>Question 1</name>
    </activity>
  </activities>`),
      "save-and-read-state": () => xapi([["read", "bookmark"], ["save", "bookmark", { page: 2 }], ["read", "bookmark"], ...XAPI_SESSION]),
    },
    broken: {
      "manifest-malformed": () => edit(xapi(), "</tincan>", ""),
      "manifest-not-alone-in-folder": () => ({ ...inFolder(xapi(), "course"), "readme.txt": "Read me.\n" }),
      "manifest-wrong-namespace": () => edit(xapi(), "tincan.xsd", "tincan"),
      "manifest-no-name": () => edit(xapi(), "      <name>Test course</name>\n", ""),
      "id-not-an-address": () => edit(xapi(), '"https://example.com/course"', '"course"'),
      "launch-missing": () => edit(xapi(), '      <launch lang="en-US">index.html</launch>\n', ""),
      "launch-parameter-conflict": () => edit(xapi(), ">index.html<", ">index.html?actor=me<"),
      "launch-file-missing": () => without(xapi(), "index.html"),
      "launch-file-wrong-case": () => rename(xapi(), "index.html", "Index.html"),

      // Run-time
      "runtime-no-statements": () => xapi([]),
      "runtime-no-version-header": () => xapi([...XAPI_SESSION, ["useVersion", ""], ["read", "bookmark"]]),
      "runtime-score-out-of-range": () => xapi([["send", "passed", [["result", "score", "scaled"], 90]], ["send", "completed"]]),
      "runtime-verb-not-an-address": () => xapi([["send", "completed", [["verb", "id"], "completed"]], ["send", "passed"]]),
    },
  },
};

// --- EXPECTED.md -----------------------------------------------------------

function findingText(finding) {
  const where = finding.line ? ` at ${finding.file} line ${finding.line}` : "";
  const subject = finding.subject ? ` (${finding.subject})` : "";
  return `\`${finding.code}\`${where}${subject}`;
}

function expectedMarkdown(name, { packages }) {
  const rows = (prefix) => packages.filter((entry) => entry.package.startsWith(prefix)).map((entry) => {
    const inspection = entry.inspection.map(findingText).join("<br>") || "none";
    const runtime = entry.runtime === null ? "not played" : entry.runtime.map(findingText).join("<br>") || "none";
    return `| [${entry.package.slice(prefix.length, -4)}](${entry.package}) | ${entry.about} | ${inspection} | ${runtime} |`;
  }).join("\n");
  const head = (label) => `| Package | ${label} | Inspection finding | Run-time finding |\n| --- | --- | --- | --- |`;
  return `# Expected findings, ${name}

Written from [expected.json](expected.json) by \`build-xapi.mjs\`. Edit that file, not this one.
"None" means that any finding is a failure of the checker.

## Good packages

${head("What it covers")}
${rows("good/")}

## Broken packages

${head("The one defect")}
${rows("broken/")}
`;
}

// --- Write or check --------------------------------------------------------

function main() {
  const check = process.argv.includes("--check");
  const problems = [];
  let count = 0;
  for (const [folder, title] of [["cmi5", "cmi5"], ["xapi", "xAPI"]]) {
    const expected = JSON.parse(readFileSync(join(ROOT, folder, "expected.json"), "utf8"));
    const listed = expected.packages.map((entry) => entry.package);
    const outputs = new Map();
    for (const [group, set] of Object.entries(SETS[folder])) {
      for (const [name, make] of Object.entries(set)) outputs.set(`${group}/${name}.zip`, zip(make()));
    }
    count += outputs.size;
    for (const name of outputs.keys()) {
      if (!listed.includes(name)) problems.push(`${folder}/${name} has no entry in expected.json`);
    }
    for (const [index, name] of listed.entries()) {
      if (!outputs.has(name)) problems.push(`${folder}/expected.json lists ${name}, which is not built`);
      if (listed.indexOf(name) !== index) problems.push(`${folder}/expected.json lists ${name} twice`);
    }
    outputs.set("EXPECTED.md", Buffer.from(expectedMarkdown(title, expected)));

    for (const [name, data] of outputs) {
      const path = join(ROOT, folder, name);
      if (!check) {
        mkdirSync(dirname(path), { recursive: true });
        writeFileSync(path, data);
      } else if (!existsSync(path) || !readFileSync(path).equals(data)) {
        problems.push(`${folder}/${name} is out of date; run node test-packages/build-xapi.mjs`);
      }
    }
    for (const group of ["good", "broken"]) {
      if (!existsSync(join(ROOT, folder, group))) continue;
      for (const name of readdirSync(join(ROOT, folder, group))) {
        if (!outputs.has(`${group}/${name}`)) problems.push(`${folder}/${group}/${name} is not built by this script`);
      }
    }
  }

  if (problems.length > 0) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log(`${check ? "Checked" : "Wrote"} ${count} packages`);
}

// The browser tests import the course below without writing anything.
if (process.argv[1] === fileURLToPath(import.meta.url)) main();
