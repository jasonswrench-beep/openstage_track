/** What the panes show. The log entry has the shape that crates/track-server writes as JSON. */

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
    }
  | { kind: "launched"; time: string; entry: string }
  | { kind: "closed"; time: string; finished: boolean; warnings: readonly Warning[] }
);
