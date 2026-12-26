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
  report: { standard: string | null; findings: Finding[]; default_organization: string | null; items: LaunchItem[] };
  /** Why nothing in the package can be played, if that is so. */
  cannotPlay: string | null;
}

export interface CourseUpdate {
  log: LogEntry[];
  data: { values: Record<string, string> };
}
