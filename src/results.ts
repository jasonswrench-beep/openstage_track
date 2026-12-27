import { el } from "./dom.ts";
import type { RunResult, StepResult } from "./types.ts";

/** A mark and a word, so that the state never depends on colour alone. */
const MARKS = {
  pass: ["✓", "Pass"],
  warning: ["⚠", "Warning"],
  fail: ["✖", "Fail"],
  skipped: ["–", "Does not apply"],
  stopped: ["■", "Stopped"],
  locked: ["–", "Locked at first"],
} as const;

const LONGEST = 60;
const shorten = (value: string) => (value.length > LONGEST ? `${value.slice(0, LONGEST)}… (${value.length} characters)` : value || "(empty)");

const mark = (outcome: keyof typeof MARKS) => el("strong", { class: `outcome ${outcome}` }, MARKS[outcome].join(" "));

function cellFor(step: StepResult | undefined, broken: boolean): HTMLElement {
  if (!step) return el("td", {}, "");
  // A step that the run never came to has nothing to say.
  if (step.outcome === "skipped" && !step.actual) return el("td", {}, broken ? "Not reached" : MARKS.skipped.join(" "));
  const cell = el("td", {}, mark(step.outcome));
  if (step.outcome === "skipped") cell.append(el("p", {}, step.actual!));
  else if (step.outcome !== "pass") {
    if (step.expected) cell.append(el("p", {}, `Expected: ${step.expected}`));
    if (step.actual) cell.append(el("p", {}, `Found: ${step.actual}`));
  }
  return cell;
}

/** Elements that the LMSs ended up with different values for. */
export function differences(results: readonly RunResult[]): string[] {
  const names = new Set(results.flatMap(({ data }) => Object.keys(data)));
  return [...names].filter((name) => new Set(results.map(({ data }) => data[name] ?? "")).size > 1).sort();
}

/** Fills the results dialog: a row for each check and a column for each LMS profile. */
export function showResults(title: HTMLElement, body: HTMLElement, results: readonly RunResult[]): void {
  const [first] = results;
  if (!first) return;
  title.textContent = `Results: ${first.scenario.name}`;
  const row = (head: string, cells: HTMLElement[]) => el("tr", {}, el("th", { scope: "row" }, head), ...cells);
  const heading = (text: string) => el("tr", { class: "group" }, el("th", { scope: "colgroup", colspan: String(results.length + 1) }, text));

  const rows = [
    row(
      "Overall",
      results.map(({ outcome, problem }) => {
        const cell = el("td", {}, mark(outcome));
        if (problem) cell.append(el("p", {}, problem));
        return cell;
      }),
    ),
    ...first.steps
      .filter(({ check }) => check)
      .map(({ number, text }) => row(text, results.map((result) => cellFor(result.steps[number - 1], result.problem !== null || result.outcome === "stopped")))),
  ];

  if (results.some(({ warnings }) => warnings.length > 0)) {
    rows.push(
      row(
        "Warnings in the call log",
        results.map(({ warnings }) => {
          if (warnings.length === 0) return el("td", {}, "None");
          // The same warning can come back each time the course saves.
          const messages = [...new Set(warnings.map(({ code, message }) => `${message} (${code})`))];
          return el("td", {}, mark("warning"), ...messages.map((message) => el("p", {}, message)));
        }),
      ),
    );
  }
  const different = differences(results);
  if (different.length > 0) {
    rows.push(
      heading("Values that these systems saved differently"),
      ...different.map((name) => row(name, results.map(({ data }) => el("td", {}, shorten(data[name] ?? ""))))),
    );
  }

  body.replaceChildren(
    el("p", {}, `Lesson: ${first.item.title}`),
    el(
      "table",
      { "aria-labelledby": title.id },
      el("thead", {}, el("tr", {}, el("th", { scope: "col" }, "Check"), ...results.map(({ profile }) => el("th", { scope: "col" }, profile.name)))),
      el("tbody", {}, ...rows),
    ),
  );
}
