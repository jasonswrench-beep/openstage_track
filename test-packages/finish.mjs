// The last step of building the test packages of any standard: writes the zips
// and EXPECTED.md, or with --check fails if the committed files are out of date.

import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { unpack } from "./zip.mjs";

function findingText(finding) {
  const where = finding.line ? ` at ${finding.file} line ${finding.line}` : "";
  const subject = finding.subject ? ` (${finding.subject})` : "";
  return `\`${finding.code}\`${where}${subject}`;
}

function expectedMarkdown({ packages }, standard) {
  const rows = (prefix) => packages.filter((entry) => entry.package.startsWith(prefix)).map((entry) => {
    const inspection = entry.inspection.map(findingText).join("<br>") || "none";
    const runtime = entry.runtime === null ? "not played" : entry.runtime.map(findingText).join("<br>") || "none";
    return `| [${entry.package.slice(prefix.length, -4)}](${entry.package}) | ${entry.about} | ${inspection} | ${runtime} |`;
  }).join("\n");
  const head = (label) => `| Package | ${label} | Inspection finding | Run-time finding |\n| --- | --- | --- | --- |`;
  return `# Expected findings, ${standard}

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

/** `packages` maps a folder, `good` or `broken`, to functions that make each zip by name. */
export function finish(root, standard, packages) {
  const outputs = new Map();
  for (const [folder, set] of Object.entries(packages)) {
    for (const [name, make] of Object.entries(set)) outputs.set(`${folder}/${name}.zip`, make());
  }

  const problems = [];
  const expected = JSON.parse(readFileSync(join(root, "expected.json"), "utf8"));
  const listed = expected.packages.map((entry) => entry.package);
  for (const name of outputs.keys()) {
    if (!listed.includes(name)) problems.push(`${name} has no entry in expected.json`);
  }
  for (const [index, name] of listed.entries()) {
    if (!outputs.has(name)) problems.push(`expected.json lists ${name}, which is not built`);
    if (listed.indexOf(name) !== index) problems.push(`expected.json lists ${name} twice`);
  }
  outputs.set("EXPECTED.md", Buffer.from(expectedMarkdown(expected, standard)));

  const check = process.argv.includes("--check");
  for (const [name, data] of outputs) {
    const path = join(root, name);
    if (!check) {
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, data);
      continue;
    }
    const current = existsSync(path) ? readFileSync(path) : null;
    const same = current !== null && (current.equals(data)
      || (name === "good/compressed-with-folders.zip" && unpack(current) === unpack(data)));
    if (!same) problems.push(`${name} is out of date; run ${relative(process.cwd(), process.argv[1])}`);
  }
  for (const folder of ["good", "broken"]) {
    if (!existsSync(join(root, folder))) continue;
    for (const name of readdirSync(join(root, folder))) {
      if (!outputs.has(`${folder}/${name}`)) problems.push(`${folder}/${name} is not built by this script`);
    }
  }

  if (problems.length > 0) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log(`${check ? "Checked" : "Wrote"} ${outputs.size - 1} packages`);
}
