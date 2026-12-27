import { brief, el } from "./dom.ts";
import type { LogEntry } from "./types.ts";

/** The time of day in UTC, to the millisecond, as the log records it. */
export function clock(time: string): string {
  const date = new Date(time);
  return Number.isNaN(date.getTime()) ? time : date.toISOString().slice(11, 23);
}

/** The cells after the line number and time: function, arguments, returned value and error code. */
export function describe(entry: LogEntry): [string, string, string, string] {
  switch (entry.kind) {
    case "call":
      return [
        entry.function,
        entry.arguments.map((argument) => JSON.stringify(argument)).join(", "),
        JSON.stringify(entry.returned),
        entry.diagnostic ? `${entry.errorCode}: ${entry.diagnostic}` : entry.errorCode,
      ];
    case "launched":
      return [`Opened ${entry.sco}, attempt ${entry.attempt}${entry.entry === "resume" ? ", resuming" : ""}`, "", "", ""];
    case "navigation":
      return [`Navigation: ${entry.request}. ${entry.opened === null ? "Nothing opens" : `Opens ${entry.opened}`}`, "", "", ""];
    case "closed":
      return [entry.finished ? "Course closed" : "Course closed without finishing", "", "", ""];
  }
}

/** Fills the call log pane. Returns a function that adds lines at the end. */
export function showLog(body: HTMLElement): (entries: LogEntry[]) => void {
  const heads = ["Line", "Time (UTC)", "Function", "Arguments", "Returned", "Error code"];
  const rows = el("tbody");
  body.replaceChildren(
    el("table", { "aria-labelledby": "log-heading" }, el("thead", {}, el("tr", {}, ...heads.map((head) => el("th", { scope: "col" }, head)))), rows),
  );

  return (entries) => {
    // Follow new lines only if the end was already in view, so reading an earlier line is not interrupted.
    const following = body.scrollHeight - body.scrollTop - body.clientHeight < 8;
    for (const entry of entries) {
      const cells = describe(entry).map((text) => el("td", {}, brief(text)));
      if ("warnings" in entry) {
        for (const warning of entry.warnings) cells[0].append(el("p", { class: "warning" }, `⚠ Warning: ${warning.message} (${warning.code})`));
      }
      if ("notes" in entry) for (const note of entry.notes) cells[0].append(el("p", { class: "note" }, `Track: ${note}`));
      const failed = entry.kind === "call" && entry.errorCode !== "0";
      rows.append(
        el("tr", failed ? { class: "failed" } : {}, el("td", {}, String(entry.index + 1)), el("td", {}, clock(entry.time)), ...cells),
      );
    }
    if (following) body.scrollTop = body.scrollHeight;
  };
}
