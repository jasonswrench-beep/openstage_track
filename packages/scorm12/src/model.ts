import { type Behavior, cut, isIgnored, isUnsupported, lengthOf } from "./behavior.ts";
import { ScormError, type Warning } from "./errors.ts";

/**
 * The SCORM 1.2 data model, held as a flat map of full element names to string
 * values, for example "cmi.objectives.0.id" to "intro".
 */

type Access = "read-only" | "write-only" | "read-write";

interface Rule {
  access: Access;
  /** Returns why the value is not acceptable, or undefined when it is. */
  check?: (value: string) => string | undefined;
  /** Smallest and largest number allowed. */
  range?: readonly [number, number];
  /** Longest text, in characters, that the standard makes an LMS keep. */
  maxLength?: number;
  /** Each set adds to the value instead of replacing it. */
  appends?: boolean;
}

export interface SetResult {
  /** The value as stored. It differs from the one passed when a set appends or is cut off or ignored. */
  stored: string;
  warnings: Warning[];
  /** What this LMS did differently from the standard. */
  notes: string[];
}

const DECIMAL = /^-?(\d+(\.\d*)?|\.\d+)$/;

const oneOf =
  (...words: string[]) =>
  (value: string) =>
    words.includes(value)
      ? undefined
      : `must be one of: ${words.map((word) => `"${word}"`).join(", ")}`;

const decimal = (value: string) => (DECIMAL.test(value) ? undefined : "must be a decimal number");

const wholeNumber = (value: string) =>
  /^-?\d+$/.test(value) ? undefined : "must be a whole number";

const timespan = (value: string) =>
  /^\d{2,4}:\d{2}:\d{2}(\.\d{1,2})?$/.test(value) ? undefined : "must look like HHHH:MM:SS.SS";

const time = (value: string) =>
  /^([01]\d|2[0-3]):[0-5]\d:[0-5]\d(\.\d{1,2})?$/.test(value)
    ? undefined
    : "must be a time of day like HH:MM:SS.SS";

const identifier = (value: string) =>
  /^[\x21-\x7e]{1,255}$/.test(value)
    ? undefined
    : "must be 1 to 255 plain characters with no spaces";

const result = (value: string) =>
  DECIMAL.test(value) ? undefined : oneOf("correct", "wrong", "unanticipated", "neutral")(value);

const readOnly: Rule = { access: "read-only" };
const readWrite = (check: Rule["check"]): Rule => ({ access: "read-write", check });
const writeOnly = (check?: Rule["check"]): Rule => ({ access: "write-only", check });

const score: Rule = {
  access: "read-write",
  check: (value) => (value === "" || DECIMAL.test(value) ? undefined : "must be a number or blank"),
  range: [0, 100],
};
const preference = (min: number, max: number): Rule => ({
  access: "read-write",
  check: wholeNumber,
  range: [min, max],
});

/** Every element that holds a value. "n" stands for an array index. */
const ELEMENTS = new Map<string, Rule>([
  ["cmi.core.student_id", readOnly],
  ["cmi.core.student_name", readOnly],
  ["cmi.core.lesson_location", { access: "read-write", maxLength: 255 }],
  ["cmi.core.credit", readOnly],
  // "not attempted" is in the vocabulary, but only the LMS may set it (3.4.4).
  [
    "cmi.core.lesson_status",
    readWrite(oneOf("passed", "completed", "failed", "incomplete", "browsed")),
  ],
  ["cmi.core.entry", readOnly],
  ["cmi.core.score.raw", score],
  ["cmi.core.score.min", score],
  ["cmi.core.score.max", score],
  ["cmi.core.total_time", readOnly],
  ["cmi.core.lesson_mode", readOnly],
  ["cmi.core.exit", writeOnly(oneOf("time-out", "suspend", "logout", ""))],
  ["cmi.core.session_time", writeOnly(timespan)],
  ["cmi.suspend_data", { access: "read-write", maxLength: 4096 }],
  ["cmi.launch_data", readOnly],
  ["cmi.comments", { access: "read-write", maxLength: 4096, appends: true }],
  ["cmi.comments_from_lms", readOnly],
  ["cmi.objectives.n.id", readWrite(identifier)],
  ["cmi.objectives.n.score.raw", score],
  ["cmi.objectives.n.score.min", score],
  ["cmi.objectives.n.score.max", score],
  [
    "cmi.objectives.n.status",
    readWrite(oneOf("passed", "completed", "failed", "incomplete", "browsed", "not attempted")),
  ],
  ["cmi.student_data.mastery_score", readOnly],
  ["cmi.student_data.max_time_allowed", readOnly],
  ["cmi.student_data.time_limit_action", readOnly],
  ["cmi.student_preference.audio", preference(-1, 100)],
  ["cmi.student_preference.language", { access: "read-write", maxLength: 255 }],
  ["cmi.student_preference.speed", preference(-100, 100)],
  ["cmi.student_preference.text", preference(-1, 1)],
  ["cmi.interactions.n.id", writeOnly(identifier)],
  ["cmi.interactions.n.objectives.n.id", writeOnly(identifier)],
  ["cmi.interactions.n.time", writeOnly(time)],
  [
    "cmi.interactions.n.type",
    writeOnly(
      oneOf(
        "true-false",
        "choice",
        "fill-in",
        "matching",
        "performance",
        "sequencing",
        "likert",
        "numeric",
      ),
    ),
  ],
  ["cmi.interactions.n.correct_responses.n.pattern", { access: "write-only", maxLength: 255 }],
  ["cmi.interactions.n.weighting", writeOnly(decimal)],
  ["cmi.interactions.n.student_response", { access: "write-only", maxLength: 255 }],
  ["cmi.interactions.n.result", writeOnly(result)],
  ["cmi.interactions.n.latency", writeOnly(timespan)],
]);

/** Groups that answer _children. */
const CHILDREN = new Map<string, string>([
  [
    "cmi",
    "core,suspend_data,launch_data,comments,comments_from_lms,objectives,student_data,student_preference,interactions",
  ],
  [
    "cmi.core",
    "student_id,student_name,lesson_location,credit,lesson_status,entry,score,total_time,lesson_mode,exit,session_time",
  ],
  ["cmi.core.score", "raw,min,max"],
  ["cmi.objectives", "id,score,status"],
  ["cmi.objectives.n.score", "raw,min,max"],
  ["cmi.student_data", "mastery_score,max_time_allowed,time_limit_action"],
  ["cmi.student_preference", "audio,language,speed,text"],
  [
    "cmi.interactions",
    "id,objectives,time,type,correct_responses,weighting,student_response,result,latency",
  ],
]);

/** Groups that answer _count. */
const ARRAYS = new Set([
  "cmi.objectives",
  "cmi.interactions",
  "cmi.interactions.n.objectives",
  "cmi.interactions.n.correct_responses",
]);

const KEYWORDS = ["_children", "_count", "_version"];

/** Turns indexes into "n". A name that already has an "n" matches nothing. */
const toPattern = (name: string) =>
  /\.n(?=\.|$)/.test(name) ? "" : name.replace(/\.(0|[1-9]\d*)(?=\.|$)/g, ".n");

const isGroup = (pattern: string) => CHILDREN.has(pattern) || ARRAYS.has(pattern);

export class DataModel {
  readonly #values: Map<string, string>;
  readonly #behavior: Behavior;

  constructor(initial: Record<string, string>, behavior: Behavior) {
    this.#values = new Map(Object.entries(initial));
    this.#behavior = behavior;
  }

  /** Reads a value the way the LMS itself can, with no access rules. */
  peek(name: string): string {
    return this.#values.get(name) ?? "";
  }

  /** Writes a value the way the LMS itself can, with no access rules. */
  poke(name: string, value: string): void {
    this.#values.set(name, value);
  }

  get(name: string): string {
    const { base, keyword } = splitKeyword(name);
    const pattern = toPattern(base);
    if (keyword) return this.#getKeyword(name, base, pattern, keyword);

    const rule = findRule(name, pattern);
    this.#checkSupport(name, pattern);
    if (rule.access === "write-only") {
      throw new ScormError("404", `${name} can be set but not read.`);
    }
    this.#checkIndexes(base, false);
    return this.peek(name);
  }

  set(name: string, value: string): SetResult {
    const { base, keyword } = splitKeyword(name);
    const pattern = toPattern(base);
    if (keyword && (ELEMENTS.has(pattern) || isGroup(pattern))) {
      throw new ScormError("402", `${keyword} is a keyword and cannot be set.`);
    }
    const rule = findRule(name, toPattern(name));
    this.#checkSupport(name, pattern);
    if (rule.access === "read-only") {
      throw new ScormError("403", `${name} is set by the LMS and cannot be changed by the course.`);
    }
    this.#checkIndexes(name, true);

    const problem = rule.check?.(value);
    if (problem) throw new ScormError("405", `${name} ${problem}. The course sent "${value}".`);
    // A blank score passes, because Number("") is 0.
    if (rule.range && (Number(value) < rule.range[0] || Number(value) > rule.range[1])) {
      throw new ScormError(
        "405",
        `${name} must be from ${rule.range[0]} to ${rule.range[1]}. The course sent "${value}".`,
        "value-out-of-range",
      );
    }

    const before = this.peek(name);
    if (isIgnored(this.#behavior, pattern, before, value)) {
      const note = `The LMS answered "true" but kept ${name} at "${before}", as this profile says.`;
      return { stored: before, warnings: [], notes: [note] };
    }
    const wanted = rule.appends ? before + value : value;
    const max = this.#behavior.limits[pattern] ?? rule.maxLength;
    const { stored, warnings } =
      max === undefined ? { stored: wanted, warnings: [] } : this.#limitLength(name, wanted, max, max === rule.maxLength);
    this.#values.set(name, stored);
    return { stored, warnings, notes: [] };
  }

  #checkSupport(name: string, pattern: string): void {
    if (isUnsupported(this.#behavior, pattern)) {
      throw new ScormError("401", `This LMS does not support ${name}.`);
    }
  }

  #getKeyword(name: string, base: string, pattern: string, keyword: string): string {
    if (!ELEMENTS.has(pattern) && !isGroup(pattern)) throw unknownElement(name);
    this.#checkSupport(name, pattern);
    if (keyword === "_version") {
      if (base === "cmi") return "3.4";
      throw unknownElement(name);
    }
    this.#checkIndexes(base, false);
    if (keyword === "_children") {
      const children = CHILDREN.get(pattern);
      if (children === undefined) throw new ScormError("202", `${base} has no child elements.`);
      const supported = (child: string) => !isUnsupported(this.#behavior, `${pattern}.${child}`);
      return children.split(",").filter(supported).join(",");
    }
    if (!ARRAYS.has(pattern)) throw new ScormError("203", `${base} is not an array.`);
    return String(this.#count(base));
  }

  #count(array: string): number {
    const prefix = `${array}.`;
    let count = 0;
    for (const name of this.#values.keys()) {
      if (!name.startsWith(prefix)) continue;
      const index = Number.parseInt(name.slice(prefix.length), 10);
      if (index >= count) count = index + 1;
    }
    return count;
  }

  /** A set may use the next free index. Anything beyond that would leave a gap. */
  #checkIndexes(name: string, creating: boolean): void {
    const parts = name.split(".");
    parts.forEach((part, position) => {
      if (!/^\d+$/.test(part)) return;
      const array = parts.slice(0, position).join(".");
      const count = this.#count(array);
      if (Number(part) < count || (creating && Number(part) === count)) return;
      throw new ScormError(
        "201",
        creating
          ? `${array} has ${count} entries, so the next index is ${count}, not ${part}.`
          : `${array} has ${count} entries, so index ${part} does not exist.`,
      );
    });
  }

  #limitLength(name: string, value: string, max: number, standard: boolean): { stored: string; warnings: Warning[] } {
    const behavior = this.#behavior;
    const length = lengthOf(behavior, value);
    const limit = standard ? "The SCORM 1.2 limit is" : "This LMS's limit is";
    if (length > max) {
      const problem = `${name} is ${length} ${behavior.lengthIn}. ${limit} ${max}`;
      if (behavior.overLimit === "reject") {
        throw new ScormError("405", `${problem}, so the LMS refused it.`, "value-too-long");
      }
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
      return near(`${name} is ${length} ${behavior.lengthIn}, close to ${standard ? "the SCORM 1.2" : "this LMS's"} limit of ${max}.`);
    }
    return { stored: value, warnings: [] };
  }
}

function splitKeyword(name: string): { base: string; keyword?: string } {
  const dot = name.lastIndexOf(".");
  const last = name.slice(dot + 1);
  return dot > 0 && KEYWORDS.includes(last)
    ? { base: name.slice(0, dot), keyword: last }
    : { base: name };
}

function findRule(name: string, pattern: string): Rule {
  const rule = ELEMENTS.get(pattern);
  if (rule) return rule;
  if (isGroup(pattern)) {
    throw new ScormError("201", `${name} is a group of elements and has no value of its own.`);
  }
  throw unknownElement(name);
}

function unknownElement(name: string): ScormError {
  // 3.3.3 separates names missing from the cmi model (201) from other models (401).
  return name === "cmi" || name.startsWith("cmi.")
    ? new ScormError("201", `${name} is not in the SCORM 1.2 data model. Names are case-sensitive.`)
    : new ScormError("401", `"${name}" is not part of the cmi data model.`);
}
