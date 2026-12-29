import { el } from "./dom.ts";
import type { Finding, LogEntry } from "./types.ts";

/** Where a finding points, then its code, which the package checks' README explains. */
export function whereabouts({ file, line, code }: Finding): string {
  const place = file && line ? `${file}, line ${line}` : file;
  return place ? `${place} (${code})` : `(${code})`;
}

/** Errors first, each group in the order it was found. */
export function sorted(findings: readonly Finding[]): Finding[] {
  return [...findings].sort((a, b) => Number(a.severity === "warning") - Number(b.severity === "warning"));
}

/** A warning in the call log. The same one can come back at every visit. */
export interface PlayProblem {
  code: string;
  message: string;
  /** Lines of the call log, as they are numbered there. */
  lines: number[];
}

/** Adds the warnings in new log lines to those already found. Returns the ones that are new. */
export function addPlayProblems(problems: PlayProblem[], entries: readonly LogEntry[]): PlayProblem[] {
  const before = problems.length;
  for (const entry of entries) {
    for (const { code, message } of "warnings" in entry ? entry.warnings : []) {
      const same = problems.find((problem) => problem.code === code && problem.message === message);
      if (same) same.lines.push(entry.index + 1);
      else problems.push({ code, message, lines: [entry.index + 1] });
    }
  }
  return problems.slice(before);
}

const whenPlayed = ({ code, lines }: PlayProblem) =>
  `Found while playing, call log line ${lines[0]}${lines.length > 1 ? ` and ${lines.length - 1} more` : ""} (${code})`;

/**
 * Lists what the package checks found, then what came up while its lessons were played. A package that can't be played has
 * not passed, even if the checks found nothing.
 */
export function showFindings(body: HTMLElement, findings: readonly Finding[], played: readonly PlayProblem[], playable: boolean): void {
  body.replaceChildren(
    findings.length + played.length === 0
      ? el(
          "p",
          { class: "empty" },
          playable ? "✓ Passed. No problems were found." : "✖ Not passed. The package checks found no problems, but Track can't play this package.",
        )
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
          ...played.map((problem) =>
            el("li", {}, el("strong", {}, "⚠ Warning: "), problem.message, el("span", { class: "where" }, whenPlayed(problem))),
          ),
        ),
  );
}
