// Builds the SCORM 2004 test packages. Needs Node 20 or later and nothing else.
//
//   node test-packages/scorm2004/build.mjs           write the zips and EXPECTED.md
//   node test-packages/scorm2004/build.mjs --check   fail if the committed files are out of date
//
// Every broken package is the baseline course of one edition with one change.
// The expected findings are written by hand in expected.json and are never
// derived from this script, so the two can be compared.

import { dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { finish } from "../finish.mjs";
import { zip } from "../zip.mjs";

const ROOT = dirname(fileURLToPath(import.meta.url));

// --- Course content --------------------------------------------------------

const COURSE_JS = `// Finds the SCORM 2004 API the usual way, then makes the calls listed in SESSION.
function findApi(win) {
  for (var depth = 0; win && depth < 10; depth += 1) {
    if (win.API_1484_11) return win.API_1484_11;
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
    show("No SCORM 2004 API was found.");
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

const page = (title, folder = "") => `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>${title}</title>
<link rel="stylesheet" href="${folder && "../"}styles/course.css">
<script src="session.js"></script>
<script src="${folder && "../"}scripts/course.js"></script>
</head>
<body>
<h1>${title}</h1>
<p>This test page makes a fixed set of LMS calls when it loads.</p>
<ol id="log"></ol>
</body>
</html>
`;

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

const sessionJs = (calls) => `var SESSION = [\n${calls.map((call) => `  ${JSON.stringify(call)}`).join(",\n")}\n];\n`;

const CLEAN_SESSION = [
  ["Initialize", ""],
  ["GetValue", "cmi.learner_name"],
  ["SetValue", "cmi.score.scaled", "0.9"],
  ["SetValue", "cmi.success_status", "passed"],
  ["SetValue", "cmi.completion_status", "completed"],
  ["SetValue", "cmi.session_time", "PT1M"],
  ["Commit", ""],
  ["Terminate", ""],
];

// --- Manifests -------------------------------------------------------------

const EDITIONS = { "2nd": "CAM 1.3", "3rd": "2004 3rd Edition", "4th": "2004 4th Edition" };

/** `organization` goes inside <organization>, `resources` inside <resources>, and `after` follows <resources>. */
const manifest = (edition, organization, resources, after = "") => `<?xml version="1.0" encoding="UTF-8"?>
<manifest identifier="MANIFEST-1" version="1.0"
  xmlns="http://www.imsglobal.org/xsd/imscp_v1p1"
  xmlns:adlcp="http://www.adlnet.org/xsd/adlcp_v1p3"
  xmlns:adlseq="http://www.adlnet.org/xsd/adlseq_v1p3"
  xmlns:adlnav="http://www.adlnet.org/xsd/adlnav_v1p3"
  xmlns:imsss="http://www.imsglobal.org/xsd/imsss">
  <metadata>
    <schema>ADL SCORM</schema>
    <schemaversion>${EDITIONS[edition]}</schemaversion>
  </metadata>
  <organizations default="ORG-1">
    <organization identifier="ORG-1">
      <title>Test course</title>
${organization}
    </organization>
  </organizations>
  <resources>
${resources}
  </resources>${after}
</manifest>
`;

const ITEM = `      <item identifier="ITEM-1" identifierref="RES-1">
        <title>Lesson 1</title>
        <imsss:sequencing>
          <imsss:sequencingRules>
            <imsss:preConditionRule>
              <imsss:ruleConditions>
                <imsss:ruleCondition condition="attemptLimitExceeded"/>
              </imsss:ruleConditions>
              <imsss:ruleAction action="disabled"/>
            </imsss:preConditionRule>
          </imsss:sequencingRules>
          <imsss:limitConditions attemptLimit="5"/>
          <imsss:objectives>
            <imsss:primaryObjective objectiveID="OBJ-1" satisfiedByMeasure="true">
              <imsss:minNormalizedMeasure>0.8</imsss:minNormalizedMeasure>
            </imsss:primaryObjective>
          </imsss:objectives>
        </imsss:sequencing>
      </item>`;

const RESOURCES = `    <resource identifier="RES-1" type="webcontent" adlcp:scormType="sco" href="index.html">
      <file href="index.html"/>
      <file href="session.js"/>
      <file href="scripts/course.js"/>
      <file href="styles/course.css"/>
      <dependency identifierref="RES-2"/>
    </resource>
    <resource identifier="RES-2" type="webcontent" adlcp:scormType="asset" href="extras/handout.html">
      <file href="extras/handout.html"/>
    </resource>`;

const baseline = (edition) => ({
  "imsmanifest.xml": manifest(edition, ITEM, RESOURCES),
  "index.html": page("Lesson 1"),
  "session.js": sessionJs(CLEAN_SESSION),
  "scripts/course.js": COURSE_JS,
  "styles/course.css": STYLE_CSS,
  "extras/handout.html": HANDOUT,
});

/** A course of lessons in folders of their own. `after` goes at the end of the organization. */
function lessons(edition, list, { after = "", end = "" } = {}) {
  const numbered = list.map((lesson, index) => ({ number: index + 1, inside: "", ...lesson }));
  const organization = numbered.map(({ number, inside }) => `      <item identifier="ITEM-${number}" identifierref="RES-${number}">
        <title>Lesson ${number}</title>
${inside}      </item>`).join("\n") + (after && `\n${after}`);
  const resources = numbered.map(({ number }) => `    <resource identifier="RES-${number}" type="webcontent" adlcp:scormType="sco" href="lesson${number}/index.html">
      <file href="lesson${number}/index.html"/>
      <file href="lesson${number}/session.js"/>
      <dependency identifierref="RES-SHARED"/>
    </resource>`);
  resources.push(`    <resource identifier="RES-SHARED" type="webcontent" adlcp:scormType="asset">
      <file href="scripts/course.js"/>
      <file href="styles/course.css"/>
    </resource>`);
  const files = { "imsmanifest.xml": manifest(edition, organization, resources.join("\n"), end) };
  for (const { number, calls } of numbered) {
    files[`lesson${number}/index.html`] = page(`Lesson ${number}`, `lesson${number}`);
    files[`lesson${number}/session.js`] = sessionJs(calls);
  }
  files["scripts/course.js"] = COURSE_JS;
  files["styles/course.css"] = STYLE_CSS;
  return files;
}

// --- Single changes to the baseline ----------------------------------------

/** Replaces text that must occur exactly once, so a change can't silently miss. */
function replace(text, from, to) {
  const parts = text.split(from);
  if (parts.length !== 2) throw new Error(`Expected one of ${JSON.stringify(from)}, found ${parts.length - 1}`);
  return parts.join(to);
}

const changed = (edition, from, to) => {
  const files = baseline(edition);
  files["imsmanifest.xml"] = replace(files["imsmanifest.xml"], from, to);
  return zip(files);
};

const played = (edition, calls) => zip({ ...baseline(edition), "session.js": sessionJs(calls) });

const withCall = (element, value) =>
  CLEAN_SESSION.flatMap((call) => (call[0] === "Commit" ? [["SetValue", element, value], call] : [call]));

const withSetValue = (edition, element, value) => played(edition, withCall(element, value));

// --- Good packages ---------------------------------------------------------

const lessonCalls = (...calls) => [
  ["Initialize", ""],
  ...calls,
  ["SetValue", "cmi.completion_status", "completed"],
  ["Terminate", ""],
];

const FLOW = `      <imsss:sequencing>
        <imsss:controlMode choice="false" flow="true"/>
      </imsss:sequencing>`;

/** The second lesson is closed until the first one is passed. */
const unlocked = (edition) => lessons(edition, [
  {
    inside: `        <imsss:sequencing>
          <imsss:objectives>
            <imsss:primaryObjective objectiveID="PASSED" satisfiedByMeasure="true">
              <imsss:minNormalizedMeasure>0.8</imsss:minNormalizedMeasure>
              <imsss:mapInfo targetObjectiveID="GLOBAL-1" writeSatisfiedStatus="true"/>
            </imsss:primaryObjective>
          </imsss:objectives>
        </imsss:sequencing>
`,
    calls: lessonCalls(["SetValue", "cmi.score.scaled", "0.9"]),
  },
  {
    inside: `        <imsss:sequencing>
          <imsss:sequencingRules>
            <imsss:preConditionRule>
              <imsss:ruleConditions conditionCombination="any">
                <imsss:ruleCondition referencedObjective="FIRST-PASSED" operator="not" condition="satisfied"/>
                <imsss:ruleCondition referencedObjective="FIRST-PASSED" operator="not" condition="objectiveStatusKnown"/>
              </imsss:ruleConditions>
              <imsss:ruleAction action="disabled"/>
            </imsss:preConditionRule>
          </imsss:sequencingRules>
          <imsss:objectives>
            <imsss:primaryObjective objectiveID="SECOND"/>
            <imsss:objective objectiveID="FIRST-PASSED">
              <imsss:mapInfo targetObjectiveID="GLOBAL-1" readSatisfiedStatus="true"/>
            </imsss:objective>
          </imsss:objectives>
        </imsss:sequencing>
`,
    calls: lessonCalls(["SetValue", "cmi.score.scaled", "1"]),
  },
]);

/** The first lesson asks for the next one, and the second one ends the course. */
const navigationRequests = (edition) => lessons(edition, [
  { calls: lessonCalls(["GetValue", "adl.nav.request_valid.continue"], ["SetValue", "adl.nav.request", "continue"]) },
  { calls: lessonCalls(["GetValue", "adl.nav.request_valid.continue"], ["SetValue", "adl.nav.request", "exitAll"]) },
], { after: FLOW });

const buttons = (edition) => lessons(edition, [
  { calls: lessonCalls() },
  {
    calls: lessonCalls(),
    inside: `        <adlnav:presentation>
          <adlnav:navigationInterface>
            <adlnav:hideLMSUI>previous</adlnav:hideLMSUI>
          </adlnav:navigationInterface>
        </adlnav:presentation>
`,
  },
  { calls: lessonCalls() },
], { after: FLOW });

const sharedData = () => {
  const map = (access) => `        <adlcp:data>
          <adlcp:map targetID="NOTES" ${access}/>
        </adlcp:data>
`;
  return lessons("4th", [
    { inside: map('writeSharedData="true"'), calls: lessonCalls(["SetValue", "adl.data.0.store", "Written in lesson 1"]) },
    { inside: map('readSharedData="true"'), calls: lessonCalls(["GetValue", "adl.data.0.store"]) },
  ]);
};

const sharedRules = () => lessons("4th", [
  { calls: lessonCalls(), inside: '        <imsss:sequencing IDRef="THREE-TRIES"/>\n' },
  { calls: lessonCalls(), inside: '        <imsss:sequencing IDRef="THREE-TRIES"/>\n' },
], {
  end: `
  <imsss:sequencingCollection>
    <imsss:sequencing ID="THREE-TRIES">
      <imsss:limitConditions attemptLimit="3"/>
      <imsss:deliveryControls completionSetByContent="true"/>
    </imsss:sequencing>
  </imsss:sequencingCollection>`,
});

/** Every ADL item element, and the 4th edition's additions to sequencing. */
const everyElement = () => lessons("4th", [
  {
    inside: `        <adlcp:timeLimitAction>continue,message</adlcp:timeLimitAction>
        <adlcp:dataFromLMS>level=2</adlcp:dataFromLMS>
        <adlcp:completionThreshold completedByMeasure="true" minProgressMeasure="0.75" progressWeight="0.5"/>
        <imsss:sequencing>
          <imsss:limitConditions attemptAbsoluteDurationLimit="PT30M"/>
          <imsss:rollupRules objectiveMeasureWeight="0.5"/>
          <imsss:objectives>
            <imsss:primaryObjective objectiveID="SCORE">
              <imsss:mapInfo targetObjectiveID="GLOBAL-SCORE" writeNormalizedMeasure="true"/>
            </imsss:primaryObjective>
          </imsss:objectives>
          <adlseq:rollupConsiderations requiredForCompleted="ifNotSkipped"/>
          <adlseq:objectives>
            <adlseq:objective objectiveID="SCORE">
              <adlseq:mapInfo targetObjectiveID="GLOBAL-SCORE" writeRawScore="true"/>
            </adlseq:objective>
          </adlseq:objectives>
        </imsss:sequencing>
`,
    calls: [
      ["Initialize", ""],
      ["GetValue", "cmi.launch_data"],
      ["GetValue", "cmi.max_time_allowed"],
      ["GetValue", "cmi.time_limit_action"],
      ["GetValue", "cmi.completion_threshold"],
      ["SetValue", "cmi.progress_measure", "0.8"],
      ["GetValue", "cmi.completion_status"],
      ["Terminate", ""],
    ],
  },
]);

const perEdition = (name, make) =>
  Object.fromEntries(Object.keys(EDITIONS).map((edition) => [`${name}-${edition}`, () => zip(make(edition))]));

const GOOD = {
  ...perEdition("single-sco", baseline),
  ...perEdition("unlocked-lesson", unlocked),
  ...perEdition("navigation-requests", navigationRequests),
  "navigation-buttons": () => zip(buttons("4th")),
  "shared-data": () => zip(sharedData()),
  "shared-sequencing": () => zip(sharedRules()),
  "every-element": () => zip(everyElement()),
};

// --- Broken packages, one defect each --------------------------------------

const AFTER_TITLE = "        <title>Lesson 1</title>\n";
const MODULE = (mode) => `      <item identifier="ITEM-1" identifierref="RES-1">
        <title>Lesson 1</title>
      </item>
      <item identifier="MODULE-1">
        <title>Module 1</title>
        <item identifier="ITEM-2" identifierref="RES-2">
          <title>Handout</title>
        </item>
        <imsss:sequencing>
          <imsss:controlMode ${mode}/>
        </imsss:sequencing>
      </item>`;

const without = (name) => {
  const files = baseline("4th");
  delete files[name];
  return zip(files);
};

const BROKEN = {
  // Manifest
  "metadata-missing": () => changed("4th", `  <metadata>
    <schema>ADL SCORM</schema>
    <schemaversion>2004 4th Edition</schemaversion>
  </metadata>
`, ""),
  "schemaversion-unknown": () => changed("4th", "2004 4th Edition", "2004 5th Edition"),
  "namespace-from-1.2": () => changed("3rd", "http://www.imsglobal.org/xsd/imscp_v1p1", "http://www.imsproject.org/xsd/imscp_rootv1p1p2"),
  "scormtype-lowercase": () => changed("4th", 'scormType="sco"', 'scormtype="sco"'),
  "mastery-score-from-1.2": () => changed("4th", AFTER_TITLE, `${AFTER_TITLE}        <adlcp:masteryscore>80</adlcp:masteryscore>\n`),
  "time-limit-action-unknown": () => changed("4th", AFTER_TITLE, `${AFTER_TITLE}        <adlcp:timeLimitAction>stop</adlcp:timeLimitAction>\n`),
  "organization-empty": () => changed("4th", "    </organization>\n", `    </organization>
    <organization identifier="ORG-2">
      <title>Nothing here</title>
    </organization>
`),
  "file-missing": () => without("extras/handout.html"),
  "reference-item-unresolved": () => changed("4th", ITEM, `${ITEM}
      <item identifier="ITEM-2" identifierref="RES-9">
        <title>Lesson 2</title>
      </item>`),

  // Parts that an edition does not have
  "edition-shared-data-in-3rd": () => changed("3rd", AFTER_TITLE, `${AFTER_TITLE}        <adlcp:data>
          <adlcp:map targetID="NOTES"/>
        </adlcp:data>
`),
  "edition-completion-threshold-in-3rd": () => {
    const files = baseline("3rd");
    files["imsmanifest.xml"] = replace(files["imsmanifest.xml"], AFTER_TITLE,
      `${AFTER_TITLE}        <adlcp:completionThreshold minProgressMeasure="0.75">0.75</adlcp:completionThreshold>\n`);
    files["session.js"] = sessionJs(withCall("cmi.progress_measure", "1"));
    return zip(files);
  },
  "edition-hide-suspend-all-in-2nd": () => changed("2nd", AFTER_TITLE, `${AFTER_TITLE}        <adlnav:presentation>
          <adlnav:navigationInterface>
            <adlnav:hideLMSUI>suspendAll</adlnav:hideLMSUI>
          </adlnav:navigationInterface>
        </adlnav:presentation>
`),

  // Sequencing
  "sequencing-condition-unknown": () => changed("4th", 'condition="attemptLimitExceeded"', 'condition="attemptsExceeded"'),
  "sequencing-attribute-wrong-case": () => changed("4th", 'attemptLimit="5"', 'attemptlimit="5"'),
  "sequencing-measure-out-of-range": () => changed("4th", ">0.8<", ">80<"),
  "sequencing-elements-out-of-order": () => {
    const limits = '          <imsss:limitConditions attemptLimit="5"/>\n';
    const files = baseline("4th");
    files["imsmanifest.xml"] = replace(replace(files["imsmanifest.xml"], limits, ""), "          <imsss:sequencingRules>\n",
      `${limits}          <imsss:sequencingRules>\n`);
    return zip(files);
  },
  "sequencing-objective-unresolved": () => changed("4th", 'condition="attemptLimitExceeded"', 'referencedObjective="OBJ-9" condition="satisfied"'),
  "sequencing-objective-duplicate": () => changed("4th", "            </imsss:primaryObjective>\n",
    '            </imsss:primaryObjective>\n            <imsss:objective objectiveID="OBJ-1"/>\n'),
  "sequencing-shared-unresolved": () => changed("4th", "<imsss:sequencing>", '<imsss:sequencing IDRef="NOT-THERE">'),
  "sequencing-unreachable": () => changed("4th", ITEM, MODULE('choice="false"')),

  // Run-time: these packages pass inspection and go wrong when played
  "runtime-suspend-data-too-long-2nd": () => withSetValue("2nd", "cmi.suspend_data", "x".repeat(4001)),
  "runtime-suspend-data-too-long-4th": () => withSetValue("4th", "cmi.suspend_data", "x".repeat(64001)),
  "runtime-location-too-long": () => withSetValue("4th", "cmi.location", "x".repeat(1001)),
  "runtime-score-out-of-range": () => played("4th", CLEAN_SESSION.map((call) => (call[1] === "cmi.score.scaled" ? [call[0], call[1], "90"] : call))),
  "runtime-status-overridden": () => played("4th", CLEAN_SESSION.map((call) => (call[1] === "cmi.score.scaled" ? [call[0], call[1], "0.5"] : call))),
  "runtime-no-terminate": () => played("4th", CLEAN_SESSION.filter((call) => call[0] !== "Terminate")),
};

finish(ROOT, "SCORM 2004", { good: GOOD, broken: BROKEN });
