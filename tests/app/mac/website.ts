// Runs a website with https for check.sh, and writes cmi5 course structures whose lessons are on it.
//   node tests/app/mac/website.ts <folder with site.pem and site.key>
import { readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { courseStructure, lessonFiles } from "../../../test-packages/build-xapi.mjs";
import { startWebsite } from "../website.ts";

const folder = process.argv[2]!;
const secure = { cert: readFileSync(join(folder, "site.pem")), key: readFileSync(join(folder, "site.key")) };
const opener = `<h1>Lesson 1</h1><p>It opens in a window of its own.</p><script>open("index.html" + location.search);</script>`;
const site = await startWebsite({ ...lessonFiles(), "opener.html": opener }, secure);
for (const [name, page] of [["popup", "opener.html"], ["website", "index.html"]] as const) {
  // Whole at once, because check.sh waits for the last of them.
  writeFileSync(join(folder, "writing"), courseStructure(`${site.origin}/${page}`));
  renameSync(join(folder, "writing"), join(folder, `${name}.xml`));
}
