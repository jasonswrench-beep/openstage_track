import { el } from "./dom.ts";
import type { Finding } from "./types.ts";

/** Where a finding points, then its code, which the package checks' README explains. */
export function whereabouts({ file, line, code }: Finding): string {
  const place = file && line ? `${file}, line ${line}` : file;
  return place ? `${place} (${code})` : `(${code})`;
}

/** Errors first, each group in the order it was found. */
export function sorted(findings: readonly Finding[]): Finding[] {
  return [...findings].sort((a, b) => Number(a.severity === "warning") - Number(b.severity === "warning"));
}

/** Lists what the package checks found. */
export function showFindings(body: HTMLElement, findings: readonly Finding[]): void {
  body.replaceChildren(
    findings.length === 0
      ? el("p", { class: "empty" }, "✓ Passed. No problems were found.")
      : el(
          "ul",
          { class: "findings", role: "list" },
          ...sorted(findings).map((finding) =>
            el(
              "li",
              {},
              el("strong", {}, finding.severity === "error" ? "✖ Error: " : "⚠ Warning: "),
              finding.message,
              el("span", { class: "where" }, whereabouts(finding)),
            ),
          ),
        ),
  );
}
