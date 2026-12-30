/** What the panes show. The log entry has the shape that crates/track-server writes as JSON, and the package has
    the shape that crates/open-course does. */

export interface TreeNode {
  id: string;
  label: string;
  children?: TreeNode[];
}

export interface Warning {
  code: string;
  message: string;
}

export type LogEntry = { index: number } & (
  | {
      kind: "call";
      time: string;
      function: string;
      arguments: readonly string[];
      returned: string;
      errorCode: string;
      diagnostic: string;
      warnings: readonly Warning[];
      /** What the LMS itself did as a result, such as changing the status. */
      notes: readonly string[];
    }
  | { kind: "launched"; time: string; sco: string; attempt: number; entry: string }
  /** SCORM 2004 only: someone asked to go somewhere in the course, and the sequencing rules decided. */
  | { kind: "navigation"; time: string; request: string; opened: string | null; notes: readonly string[] }
  | { kind: "closed"; time: string; finished: boolean; warnings: readonly Warning[] }
);

export interface Finding {
  code: string;
  severity: "error" | "warning";
  message: string;
  file: string | null;
  line: number | null;
}

export interface LaunchItem {
  identifier: string;
  organization: string;
  title: string | null;
  /** Where it opens: in the package, or a whole address if it is on another website. */
  href: string;
  /** SCORM: places in the report's `modules` of the ones around the lesson, outermost first. */
  modules?: number[];
  /** cmi5 and xAPI: the same, in the course's `blocks`. */
  activity: { blocks: number[] } | null;
}

/** A part of the course that holds lessons. */
export interface Group {
  identifier: string;
  title: string | null;
}

/** A statement that reached the record store of a cmi5 or xAPI course. */
export interface StatementEntry {
  index: number;
  /** When it arrived. */
  received: string;
  source: "course" | "track";
  /** Whether the store kept it. */
  accepted: boolean;
  problems: readonly Warning[];
  statement: unknown;
}

export interface OpenedPackage {
  name: string;
  report: {
    standard: string | null;
    findings: Finding[];
    default_organization: string | null;
    items: LaunchItem[];
    /** SCORM only, and left out when there are none. */
    organizations?: Group[];
    modules?: Group[];
    /** cmi5 and xAPI only. */
    course: { blocks: Group[] } | null;
  };
  /** Why nothing in the package can be played, if that is so. */
  cannotPlay: string | null;
}

export interface CourseUpdate {
  /** Which log this is. A lesson played by hand and each scenario run have their own. */
  source: number;
  byHand: boolean;
  /** The lesson that a SCORM 2004 course opened last in `log`, which can be another than the one asked for. */
  item: number | null;
  log: LogEntry[];
  /** `fromEarlierVisit`: the lesson has sent nothing since it was opened, so its results are from before. */
  data: { values: Record<string, string>; fromEarlierVisit: boolean };
}

export interface Library {
  scenarios: { id: string; name: string; description: string; needsPerson: boolean; added: boolean }[];
  profiles: { id: string; name: string; description: string; added: boolean }[];
  /** Files that were added earlier and can't be read now, and why. */
  problems: string[];
}

export interface Named {
  id: string;
  name: string;
}

export interface RunStatus {
  running: boolean;
  item: number;
  scenario: Named | null;
  profiles: Named[];
  /** How many of the profiles are done. */
  done: number;
  stageUrl: string | null;
  step: { number: number; total: number; text: string } | null;
  /** Set while the run waits for the person to play the course. */
  learner: { instructions: string } | null;
  /** Scenarios that can be replayed, by lesson. */
  recorded: [item: number, scenario: string][];
}

export type StepOutcome = "pass" | "warning" | "fail" | "skipped";

export interface StepResult {
  number: number;
  text: string;
  outcome: StepOutcome;
  expected: string | null;
  actual: string | null;
  check: boolean;
}

/** One scenario in one kind of LMS, as crates/scenario writes it. */
export interface RunResult {
  scenario: Named;
  profile: Named;
  item: { identifier: string; title: string };
  outcome: "pass" | "warning" | "fail" | "stopped" | "locked";
  problem: string | null;
  steps: StepResult[];
  warnings: Warning[];
  data: Record<string, string>;
}
