// Runs a website with https for check.sh, and writes cmi5 course structures whose lessons are on it.
//   node tests/app/mac/website.ts <folder with site.pem, site.key, other.pem and other.key>
import { readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { courseStructure, lessonFiles } from "../../../test-packages/build-xapi.mjs";
import { startWebsite } from "../website.ts";

const folder = process.argv[2]!;
const identity = (name: string) => ({ cert: readFileSync(join(folder, `${name}.pem`)), key: readFileSync(join(folder, `${name}.key`)) });
const opener = `<h1>Lesson 1</h1><p>It opens in a window of its own.</p><script>open("window.html" + location.search);</script>`;
// Another server at Track's own address, with a certificate for it that nobody trusts. Without CORS in the way, only the
// certificate can keep the lesson out.
const other = (await startWebsite({ page: "" }, identity("other"))).origin.replace("localhost", "127.0.0.1");
const visit = `<p id="other"></p><script>
  const found = (word) => (document.getElementById("other").textContent = "other server " + word);
  fetch("${other}/page", { mode: "no-cors" }).then(() => found("reached"), () => found("refused"));
</script>`;
const mail = `<a id="mail" href="mailto:nobody@example.com">Write an email</a>`;
const files = lessonFiles();
const lesson = (more: string) => files["index.html"]!.replace("</body>", `${more}</body>`);
const pages = { "index.html": lesson(visit), "opener.html": opener, "window.html": lesson(visit + mail) };
const site = await startWebsite({ ...files, ...pages }, identity("site"));
for (const [name, page] of [["popup", "opener.html"], ["website", "index.html"]] as const) {
  // Whole at once, because check.sh waits for the last of them.
  writeFileSync(join(folder, "writing"), courseStructure(`${site.origin}/${page}`));
  renameSync(join(folder, "writing"), join(folder, `${name}.xml`));
}
