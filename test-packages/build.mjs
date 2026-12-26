// Builds the SCORM 1.2 test packages. Needs Node 20 or later and nothing else.
//
//   node test-packages/build.mjs           write the zips and EXPECTED.md
//   node test-packages/build.mjs --check   fail if the committed files are out of date
//
// Every broken package is the baseline course with one change. The expected
// findings are written by hand in scorm12/expected.json and are never derived
// from this script, so the two can be compared.

import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { crc32, deflateRawSync, inflateRawSync } from "node:zlib";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "scorm12");

// --- Zip writing -----------------------------------------------------------
// Written by hand because ordinary zip tools refuse, or silently repair, the
// entry names that some of the broken packages need.

const DOS_DATE = ((2026 - 1980) << 9) | (1 << 5) | 1; // 1 January 2026, so builds repeat exactly

function zip(files, { compress = false } = {}) {
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const [name, content] of Object.entries(files)) {
    const nameBytes = Buffer.from(name, "utf8");
    const data = Buffer.from(content, "utf8");
    const deflate = compress && data.length > 0;
    const body = deflate ? deflateRawSync(data) : data;

    const shared = Buffer.alloc(26);
    shared.writeUInt16LE(20, 0); // version needed
    shared.writeUInt16LE(/[^\x00-\x7f]/.test(name) ? 0x0800 : 0, 2); // UTF-8 name flag
    shared.writeUInt16LE(deflate ? 8 : 0, 4);
    shared.writeUInt16LE(0, 6); // time
    shared.writeUInt16LE(DOS_DATE, 8);
    shared.writeUInt32LE(crc32(data), 10);
    shared.writeUInt32LE(body.length, 14);
    shared.writeUInt32LE(data.length, 18);
    shared.writeUInt16LE(nameBytes.length, 22);

    const local = Buffer.concat([Buffer.from("PK\x03\x04", "latin1"), shared, nameBytes, body]);
    const tail = Buffer.alloc(14);
    if (name.endsWith("/")) tail.writeUInt32LE(0x10, 6); // directory attribute
    tail.writeUInt32LE(offset, 10);
    centrals.push(Buffer.concat([Buffer.from("PK\x01\x02\x14\x00", "latin1"), shared, tail, nameBytes]));
    locals.push(local);
    offset += local.length;
  }
  const central = Buffer.concat(centrals);
  const end = Buffer.alloc(22);
  end.write("PK\x05\x06", 0, "latin1");
  end.writeUInt16LE(centrals.length, 8);
  end.writeUInt16LE(centrals.length, 10);
  end.writeUInt32LE(central.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, central, end]);
}

// Compressed bytes can differ between zlib versions, so compressed packages are
// compared after unpacking. Only reads archives written by zip() above.
function unpack(buffer) {
  const entries = [];
  let at = 0;
  while (buffer.toString("latin1", at, at + 4) === "PK\x03\x04") {
    const packedSize = buffer.readUInt32LE(at + 18);
    const nameLength = buffer.readUInt16LE(at + 26);
    const start = at + 30 + nameLength;
    const body = buffer.subarray(start, start + packedSize);
    const data = buffer.readUInt16LE(at + 8) === 8 ? inflateRawSync(body) : body;
    entries.push([buffer.toString("utf8", at + 30, start), data.toString("utf8")]);
    at = start + packedSize;
  }
  return JSON.stringify(entries);
}

// --- Course content --------------------------------------------------------

const COURSE_JS = `// Finds the SCORM 1.2 API the usual way, then makes the calls listed in SESSION.
function findApi(win) {
  for (var depth = 0; win && depth < 10; depth += 1) {
    if (win.API) return win.API;
    if (win.parent === win) return null;
    win = win.parent;
  }
  return null;
}

window.addEventListener("load", function () {
  var api = findApi(window) || (window.opener && findApi(window.opener));
  var log = document.getElementById("log");
  function show(text) {
    var line = document.createElement("li");
    line.textContent = text;
    log.appendChild(line);
  }
  if (!api) {
    show("No SCORM 1.2 API was found.");
    return;
  }
  SESSION.forEach(function (call) {
    var result = api[call[0]].apply(api, call.slice(1));
    show(call[0] + " returned " + JSON.stringify(String(result)));
  });
});
`;

const STYLE_CSS = `body {
  font-family: sans-serif;
  margin: 2rem;
}
`;

function page(title, { base = "", session = "scripts/session.js" } = {}) {
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>${title}</title>
<link rel="stylesheet" href="${base}styles/course.css">
<script src="${session}"></script>
<script src="${base}scripts/course.js"></script>
</head>
<body>
<h1>${title}</h1>
<p>This test page makes a fixed set of LMS calls when it loads.</p>
<ol id="log"></ol>
</body>
</html>
`;
}

const HANDOUT = `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>Handout</title>
</head>
<body>
<h1>Handout</h1>
</body>
</html>
`;

function sessionJs(calls) {
  return `var SESSION = [\n${calls.map((call) => `  ${JSON.stringify(call)}`).join(",\n")}\n];\n`;
}

const CLEAN_SESSION = [
  ["LMSInitialize", ""],
  ["LMSGetValue", "cmi.core.student_name"],
  ["LMSSetValue", "cmi.core.score.raw", "90"],
  ["LMSSetValue", "cmi.core.lesson_status", "completed"],
  ["LMSSetValue", "cmi.core.session_time", "0000:01:00"],
  ["LMSCommit", ""],
  ["LMSFinish", ""],
];

const MANIFEST_OPEN = `<?xml version="1.0" encoding="UTF-8"?>
<manifest identifier="MANIFEST-1" version="1.0"
  xmlns="http://www.imsproject.org/xsd/imscp_rootv1p1p2"
  xmlns:adlcp="http://www.adlnet.org/xsd/adlcp_rootv1p2">
  <metadata>
    <schema>ADL SCORM</schema>
    <schemaversion>1.2</schemaversion>
  </metadata>
`;

const MANIFEST = `${MANIFEST_OPEN}  <organizations default="ORG-1">
    <organization identifier="ORG-1">
      <title>Test course</title>
      <item identifier="ITEM-1" identifierref="RES-1">
        <title>Lesson 1</title>
      </item>
    </organization>
  </organizations>
  <resources>
    <resource identifier="RES-1" type="webcontent" adlcp:scormtype="sco" href="index.html">
      <file href="index.html"/>
      <file href="scripts/course.js"/>
      <file href="scripts/session.js"/>
      <file href="styles/course.css"/>
      <dependency identifierref="RES-2"/>
    </resource>
    <resource identifier="RES-2" type="webcontent" adlcp:scormtype="asset" href="extras/handout.html">
      <file href="extras/handout.html"/>
    </resource>
  </resources>
</manifest>
`;

function baseline() {
  return {
    "imsmanifest.xml": MANIFEST,
    "index.html": page("Lesson 1"),
    "scripts/course.js": COURSE_JS,
    "scripts/session.js": sessionJs(CLEAN_SESSION),
    "styles/course.css": STYLE_CSS,
    "extras/handout.html": HANDOUT,
  };
}

// --- Single changes to the baseline ----------------------------------------

/** Replaces text that must occur exactly `times` times, so a change can't silently miss. */
function replace(text, from, to, times = 1) {
  const parts = text.split(from);
  if (parts.length !== times + 1) {
    throw new Error(`Expected ${times} of ${JSON.stringify(from)}, found ${parts.length - 1}`);
  }
  return parts.join(to);
}

const editManifest = (from, to, times) => {
  const files = baseline();
  files["imsmanifest.xml"] = replace(files["imsmanifest.xml"], from, to, times);
  return files;
};

function rename(files, from, to) {
  if (!(from in files)) throw new Error(`No file ${from}`);
  return Object.fromEntries(Object.entries(files).map(([name, data]) => [name === from ? to : name, data]));
}

function remove(files, name) {
  if (!(name in files)) throw new Error(`No file ${name}`);
  delete files[name];
  return files;
}

/** Moves the handout, in the zip and in both manifest references to it. */
const moveHandout = (path) =>
  rename(editManifest("extras/handout.html", path, 2), "extras/handout.html", path);

const withSession = (calls) => ({ ...baseline(), "scripts/session.js": sessionJs(calls) });

const withSetValue = (element, value) =>
  withSession(CLEAN_SESSION.flatMap((call) => (call[0] === "LMSCommit" ? [["LMSSetValue", element, value], call] : [call])));

// --- Good packages ---------------------------------------------------------

function multipleScos() {
  const lesson = (score) => [
    ["LMSInitialize", ""],
    ["LMSSetValue", "cmi.core.score.raw", score],
    ["LMSSetValue", "cmi.core.lesson_status", "completed"],
    ["LMSFinish", ""],
  ];
  const lessonPage = (title) => page(title, { base: "../../shared/", session: "session.js" });
  return {
    "imsmanifest.xml": `${MANIFEST_OPEN}  <organizations default="ORG-1">
    <organization identifier="ORG-1">
      <title>Course with two lessons</title>
      <item identifier="MODULE-1">
        <title>Module 1</title>
        <item identifier="ITEM-1" identifierref="RES-1">
          <title>Lesson 1</title>
          <adlcp:masteryscore>80</adlcp:masteryscore>
        </item>
        <item identifier="ITEM-2" identifierref="RES-2">
          <title>Lesson 2</title>
          <adlcp:prerequisites type="aicc_script">ITEM-1</adlcp:prerequisites>
          <adlcp:maxtimeallowed>0000:30:00</adlcp:maxtimeallowed>
          <adlcp:timelimitaction>continue,message</adlcp:timelimitaction>
          <adlcp:datafromlms>level=2</adlcp:datafromlms>
        </item>
      </item>
      <item identifier="ITEM-3" identifierref="RES-3">
        <title>Handout</title>
      </item>
    </organization>
  </organizations>
  <resources xml:base="course/">
    <resource identifier="RES-1" type="webcontent" adlcp:scormtype="sco" xml:base="lessons/one/" href="index.html">
      <file href="index.html"/>
      <file href="session.js"/>
      <dependency identifierref="RES-SHARED"/>
    </resource>
    <resource identifier="RES-2" type="webcontent" adlcp:scormtype="sco" xml:base="lessons/two/" href="index.html">
      <file href="index.html"/>
      <file href="session.js"/>
      <dependency identifierref="RES-SHARED"/>
    </resource>
    <resource identifier="RES-3" type="webcontent" adlcp:scormtype="asset" href="handout.html">
      <file href="handout.html"/>
    </resource>
    <resource identifier="RES-SHARED" type="webcontent" adlcp:scormtype="asset">
      <file href="shared/scripts/course.js"/>
      <file href="shared/styles/course.css"/>
    </resource>
  </resources>
</manifest>
`,
    "course/lessons/one/index.html": lessonPage("Lesson 1"),
    "course/lessons/one/session.js": sessionJs(lesson("85")),
    "course/lessons/two/index.html": lessonPage("Lesson 2"),
    "course/lessons/two/session.js": sessionJs(lesson("70")),
    "course/handout.html": HANDOUT,
    "course/shared/scripts/course.js": COURSE_JS,
    "course/shared/styles/course.css": STYLE_CSS,
  };
}

function launchWithParameters() {
  return editManifest('identifierref="RES-1">', 'identifierref="RES-1" parameters="?lesson=1&amp;mode=full">');
}

function withFolderEntries() {
  const { "imsmanifest.xml": manifest, ...rest } = baseline();
  return { "imsmanifest.xml": manifest, "extras/": "", "scripts/": "", "styles/": "", ...rest };
}

function byteOrderMark() {
  const files = baseline();
  files["imsmanifest.xml"] = `\uFEFF${files["imsmanifest.xml"]}`;
  return files;
}

function renamedInZipOnly(manifestPath, zipPath) {
  return rename(editManifest("extras/handout.html", manifestPath, 2), "extras/handout.html", zipPath);
}

const GOOD = {
  "single-sco": () => zip(baseline()),
  "multiple-scos": () => zip(multipleScos()),
  "launch-parameters": () => zip(launchWithParameters()),
  "spaces-in-names": () => zip(renamedInZipOnly("extras/my%20handout.html", "extras/my handout.html")),
  "accented-names": () => zip(renamedInZipOnly("extras/r%C3%A9sum%C3%A9.html", "extras/résumé.html")),
  "external-link": () => zip(editManifest(
    "    </resource>\n  </resources>",
    '    </resource>\n    <resource identifier="RES-3" type="webcontent" adlcp:scormtype="asset" href="https://example.com/reading.html"/>\n  </resources>',
  )),
  "compressed-with-folders": () => zip(withFolderEntries(), { compress: true }),
  "byte-order-mark": () => zip(byteOrderMark()),
};

// --- Broken packages, one defect each --------------------------------------

function nested() {
  return Object.fromEntries(Object.entries(baseline()).map(([name, data]) => [`course/${name}`, data]));
}

function resourcesFirst() {
  const files = baseline();
  const [, organizations] = MANIFEST.match(/( {2}<organizations[^]*<\/organizations>\n)/);
  const [, resources] = MANIFEST.match(/( {2}<resources>[^]*<\/resources>\n)/);
  files["imsmanifest.xml"] = replace(MANIFEST, organizations + resources, resources + organizations);
  return files;
}

const LONG_PATH = `${"a-folder-name-that-is-exactly-fifty-characters-long/".repeat(6)}handout.html`;

const BROKEN = {
  // Zip structure
  "zip-truncated": () => {
    const whole = zip(baseline());
    return whole.subarray(0, Math.floor(whole.length / 2));
  },
  "zip-not-a-zip": () => Buffer.from(page("Lesson 1")),
  "zip-unsafe-path": () => zip({ ...baseline(), "../outside.html": HANDOUT }),
  "zip-backslash-path": () => zip(rename(baseline(), "extras/handout.html", "extras\\handout.html")),

  // Manifest
  "manifest-missing": () => zip(remove(baseline(), "imsmanifest.xml")),
  "manifest-in-subfolder": () => zip(nested()),
  "manifest-wrong-case": () => zip(rename(baseline(), "imsmanifest.xml", "IMSManifest.xml")),
  "manifest-malformed": () => zip(editManifest("<title>Lesson 1</title>", "<title>Lesson 1")),
  "manifest-elements-out-of-order": () => zip(resourcesFirst()),
  "manifest-resource-type-missing": () => zip(editManifest(
    'identifier="RES-2" type="webcontent"', 'identifier="RES-2"')),
  "manifest-scormtype-wrong-case": () => zip(editManifest('scormtype="sco"', 'scormtype="SCO"')),
  "metadata-missing": () => zip(editManifest(
    "  <metadata>\n    <schema>ADL SCORM</schema>\n    <schemaversion>1.2</schemaversion>\n  </metadata>\n", "")),

  // Identifiers and references
  "identifier-duplicate-item": () => zip(editManifest(
    "      </item>\n",
    '      </item>\n      <item identifier="ITEM-1" identifierref="RES-2">\n        <title>Handout</title>\n      </item>\n')),
  "identifier-duplicate-across-elements": () => zip(editManifest('item identifier="ITEM-1"', 'item identifier="MANIFEST-1"')),
  "identifier-starts-with-digit": () => zip(editManifest('item identifier="ITEM-1"', 'item identifier="1-ITEM"')),
  "identifier-contains-space": () => zip(editManifest('item identifier="ITEM-1"', 'item identifier="ITEM 1"')),
  "reference-item-unresolved": () => zip(editManifest(
    "      </item>\n",
    '      </item>\n      <item identifier="ITEM-2" identifierref="RES-9">\n        <title>Lesson 2</title>\n      </item>\n')),
  "reference-dependency-unresolved": () => zip(editManifest(
    '<dependency identifierref="RES-2"/>', '<dependency identifierref="RES-9"/>')),
  "reference-default-organization-unresolved": () => zip(editManifest('default="ORG-1"', 'default="ORG-9"')),

  // Files
  "file-missing": () => zip(remove(baseline(), "extras/handout.html")),
  "file-missing-launch": () => zip(remove(baseline(), "index.html")),
  "file-wrong-case": () => zip(rename(baseline(), "extras/handout.html", "extras/Handout.html")),
  "file-wrong-case-folder": () => zip(rename(baseline(), "extras/handout.html", "Extras/handout.html")),
  "file-wrong-case-launch": () => zip(rename(baseline(), "index.html", "Index.html")),
  "path-too-long": () => zip(moveHandout(LONG_PATH)),
  "path-illegal-character": () => zip(moveHandout("extras/part:1.html")),

  // Launch
  "launch-no-href": () => zip(editManifest('scormtype="sco" href="index.html"', 'scormtype="sco"')),
  "launch-no-item": () => zip(editManifest(' identifierref="RES-1"', "")),
  "launch-file-empty": () => zip({ ...baseline(), "index.html": "" }),

  // Run-time: these packages pass inspection and go wrong when played
  "runtime-suspend-data-too-long": () => zip(withSetValue("cmi.suspend_data", "x".repeat(4097))),
  "runtime-lesson-location-too-long": () => zip(withSetValue("cmi.core.lesson_location", "x".repeat(256))),
  "runtime-score-out-of-range": () => zip(withSession(
    CLEAN_SESSION.map((call) => (call[1] === "cmi.core.score.raw" ? [call[0], call[1], "150"] : call)))),
  "runtime-no-finish": () => zip(withSession(CLEAN_SESSION.filter((call) => call[0] !== "LMSFinish"))),
};

// --- EXPECTED.md -----------------------------------------------------------

function findingText(finding) {
  const where = finding.line ? ` at ${finding.file} line ${finding.line}` : "";
  const subject = finding.subject ? ` (${finding.subject})` : "";
  return `\`${finding.code}\`${where}${subject}`;
}

function expectedMarkdown({ packages }) {
  const rows = (prefix) => packages.filter((entry) => entry.package.startsWith(prefix)).map((entry) => {
    const inspection = entry.inspection.map(findingText).join("<br>") || "none";
    const runtime = entry.runtime === null ? "not played" : entry.runtime.map(findingText).join("<br>") || "none";
    return `| [${entry.package.slice(prefix.length, -4)}](${entry.package}) | ${entry.about} | ${inspection} | ${runtime} |`;
  }).join("\n");
  const head = (label) => `| Package | ${label} | Inspection finding | Run-time finding |\n| --- | --- | --- | --- |`;
  return `# Expected findings, SCORM 1.2

Written from [expected.json](expected.json) by \`build.mjs\`. Edit that file, not this one.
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

const outputs = new Map();
for (const [folder, set] of Object.entries({ good: GOOD, broken: BROKEN })) {
  for (const [name, make] of Object.entries(set)) outputs.set(`${folder}/${name}.zip`, make());
}

const problems = [];
const expected = JSON.parse(readFileSync(join(ROOT, "expected.json"), "utf8"));
const listed = expected.packages.map((entry) => entry.package);
for (const name of outputs.keys()) {
  if (!listed.includes(name)) problems.push(`${name} has no entry in expected.json`);
}
for (const [index, name] of listed.entries()) {
  if (!outputs.has(name)) problems.push(`expected.json lists ${name}, which is not built`);
  if (listed.indexOf(name) !== index) problems.push(`expected.json lists ${name} twice`);
}
outputs.set("EXPECTED.md", Buffer.from(expectedMarkdown(expected)));

const check = process.argv.includes("--check");
for (const [name, data] of outputs) {
  const path = join(ROOT, name);
  if (!check) {
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, data);
    continue;
  }
  const current = existsSync(path) ? readFileSync(path) : null;
  const same = current !== null && (current.equals(data)
    || (name === "good/compressed-with-folders.zip" && unpack(current) === unpack(data)));
  if (!same) problems.push(`${name} is out of date; run node test-packages/build.mjs`);
}
for (const folder of ["good", "broken"]) {
  if (!existsSync(join(ROOT, folder))) continue;
  for (const name of readdirSync(join(ROOT, folder))) {
    if (!outputs.has(`${folder}/${name}`)) problems.push(`${folder}/${name} is not built by this script`);
  }
}

if (problems.length > 0) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`${check ? "Checked" : "Wrote"} ${outputs.size - 1} packages`);
