import type { Edition } from "./course.ts";

/** What a learner or a course asks sequencing to do. */
export type RequestType =
  | "start"
  | "resumeAll"
  | "continue"
  | "previous"
  | "choice"
  | "jump"
  | "exit"
  | "exitAll"
  | "abandon"
  | "abandonAll"
  | "suspendAll";

export interface Request {
  type: RequestType;
  /** Activity to open, for `choice` and `jump`. */
  target?: string;
}

/**
 * Reads a value of `adl.nav.request`, such as "{target=ITEM-2}choice". With
 * `query`, reads the end of an `adl.nav.request_valid` name instead, such as
 * "choice.{target=ITEM-2}".
 */
export function parseRequest(text: string, edition: Edition, query = false): Request | undefined {
  const [, first, second] = (query ? /^(choice|jump)\.\{target=(.+)\}$/ : /^\{target=([^}]+)\}(choice|jump)$/).exec(text) ?? [];
  if (first !== undefined && second !== undefined) {
    const [type, target] = (query ? [first, second] : [second, first]) as ["choice" | "jump", string];
    return type === "jump" && edition !== "4th" ? undefined : { type, target };
  }
  const plain = query
    ? ["continue", "previous"]
    : ["continue", "previous", "exit", "exitAll", "abandon", "abandonAll", ...(edition === "2nd" ? [] : ["suspendAll"])];
  return plain.includes(text) ? { type: text as RequestType } : undefined;
}
