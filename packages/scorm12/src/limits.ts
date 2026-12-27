import { type Behavior, cut, lengthOf } from "./behavior.ts";
import type { Warning } from "./errors.ts";

/** Longest text for one element: what the standard says, or what this LMS allows instead. */
export interface Limit {
  max: number;
  /** Such as "SCORM 1.2", or undefined if the limit is this LMS's own. */
  standard?: string;
}

/** Applies a text limit. `refused` says why the LMS turns the text down, if it does. */
export function limitLength(
  behavior: Behavior,
  name: string,
  value: string,
  { max, standard }: Limit,
): { stored: string; warnings: Warning[]; refused?: string } {
  const length = lengthOf(behavior, value);
  if (length > max) {
    const limit = standard ? `The ${standard} limit is` : "This LMS's limit is";
    const problem = `${name} is ${length} ${behavior.lengthIn}. ${limit} ${max}`;
    if (behavior.overLimit === "reject") return { stored: value, warnings: [], refused: `${problem}, so the LMS refused it.` };
    const cutOff = behavior.overLimit === "truncate";
    const message = cutOff
      ? `${problem}, so the LMS cut off the rest without telling the course.`
      : `${problem}, so a strict LMS would refuse it or cut it off.`;
    return { stored: cutOff ? cut(behavior, value, max) : value, warnings: [{ code: "value-too-long", message }] };
  }
  const near = (message: string) => ({ stored: value, warnings: [{ code: "value-near-limit" as const, message }] });
  const bytes = lengthOf({ ...behavior, lengthIn: "bytes" }, value);
  if (bytes > max) {
    return near(
      `${name} is within ${max} characters but takes ${bytes} bytes, so an LMS that counts bytes would refuse it or cut it off.`,
    );
  }
  if (length >= max * 0.9) {
    return near(`${name} is ${length} ${behavior.lengthIn}, close to ${standard ? `the ${standard}` : "this LMS's"} limit of ${max}.`);
  }
  return { stored: value, warnings: [] };
}
