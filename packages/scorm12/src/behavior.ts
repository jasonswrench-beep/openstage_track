/**
 * Where the emulated LMS differs from the plain standard. The server sends all
 * of it at launch. crates/track-server/src/profile.rs explains each field.
 */
export interface Behavior {
  overLimit: "warn" | "truncate" | "reject";
  lengthIn: "characters" | "bytes";
  /** By element, with "n" for an index. */
  limits: Readonly<Record<string, number>>;
  unsupported: readonly string[];
  ignoredChanges: readonly { element: string; from: readonly string[]; to: readonly string[] }[];
  callOrder: "strict" | "lenient";
  scoreDecidesStatus: boolean;
  completeOnTerminate: boolean;
  /** The server sees to this one and the next. */
  save: "always" | "commit" | "terminate";
  keepWithoutSuspend: boolean;
}

export const STANDARD_BEHAVIOR: Behavior = {
  overLimit: "warn",
  lengthIn: "characters",
  limits: {},
  unsupported: [],
  ignoredChanges: [],
  callOrder: "strict",
  scoreDecidesStatus: true,
  completeOnTerminate: true,
  save: "commit",
  keepWithoutSuspend: true,
};

/** Whether the emulated LMS lacks an element. `pattern` has "n" for each index. */
export function isUnsupported({ unsupported }: Behavior, pattern: string): boolean {
  return unsupported.some((name) => pattern === name || pattern.startsWith(`${name}.`));
}

/** Whether the emulated LMS quietly drops this change. */
export function isIgnored({ ignoredChanges }: Behavior, pattern: string, from: string, to: string): boolean {
  const covers = (values: readonly string[], value: string) => values.length === 0 || values.includes(value);
  return ignoredChanges.some(
    (change) => change.element === pattern && covers(change.from, from) && covers(change.to, to),
  );
}

export function lengthOf({ lengthIn }: Behavior, text: string): number {
  return lengthIn === "bytes" ? new TextEncoder().encode(text).length : text.length;
}

/** The longest start of the text that fits, without half a character at its end. */
export function cut(behavior: Behavior, text: string, max: number): string {
  let kept = "";
  let length = 0;
  for (const character of text) {
    length += lengthOf(behavior, character);
    if (length > max) break;
    kept += character;
  }
  return kept;
}
