import { type Behavior, isIgnored, isUnsupported } from "../../scorm12/src/behavior.ts";
import type { Warning } from "../../scorm12/src/errors.ts";
import { limitLength } from "../../scorm12/src/limits.ts";
import type { Edition } from "./course.ts";
import {
  type Check,
  duration,
  identifier,
  interactionResult,
  INTERACTIONS,
  language,
  localized,
  localizedText,
  oneOf,
  real,
  timestamp,
} from "./datatypes.ts";
import { ScormError } from "./errors.ts";
import { parseRequest, type Request } from "./requests.ts";

/**
 * The SCORM 2004 data model, held as a flat map of full element names to string
 * values, for example "cmi.objectives.0.id" to "intro". An element that has no
 * value yet is not in the map.
 */

type Access = "read-only" | "write-only" | "read-write";

interface Rule {
  access: Access;
  check?: Check;
  /** Smallest and largest number allowed. */
  range?: readonly [number, number];
  /** Longest text, in characters, that the standard makes an LMS keep. */
  maxLength?: number;
}

export interface SetResult {
  warnings: Warning[];
  /** What this LMS did besides storing the value. */
  notes: string[];
  /** Every value that changed. */
  changes: Record<string, string>;
}

export interface ModelOptions {
  edition: Edition;
  values: Readonly<Record<string, string>>;
  behavior: Behavior;
  /** Rights to each of the activity's data stores, in the order of `adl.data`. */
  sharedData?: readonly { read: boolean; write: boolean }[];
  /** Whether sequencing would allow a request now, or undefined if that is not known. */
  allows?: (request: Request) => boolean | undefined;
}

const readOnly: Rule = { access: "read-only" };
const readWrite = (check?: Check, more: Partial<Rule> = {}): Rule => ({ access: "read-write", check, ...more });
const writeOnly = (check: Check): Rule => ({ access: "write-only", check });

const id = readWrite(identifier, { maxLength: 4000 });
const text = (maxLength: number) => readWrite(localized, { maxLength });
const completion = readWrite(oneOf("completed", "incomplete", "not attempted", "unknown"));
const success = readWrite(oneOf("passed", "failed", "unknown"));
const scaled = readWrite(real, { range: [-1, 1] });
const share = readWrite(real, { range: [0, 1] });
const level = readWrite(real, { range: [0, Number.POSITIVE_INFINITY] });

/** Every element that holds a value. "n" stands for an array index. */
const ELEMENTS = new Map<string, Rule>([
  ["cmi._version", readOnly],
  ["cmi.comments_from_learner.n.comment", text(4000)],
  ["cmi.comments_from_learner.n.location", readWrite(undefined, { maxLength: 250 })],
  ["cmi.comments_from_learner.n.timestamp", readWrite(timestamp)],
  ["cmi.comments_from_lms.n.comment", readOnly],
  ["cmi.comments_from_lms.n.location", readOnly],
  ["cmi.comments_from_lms.n.timestamp", readOnly],
  ["cmi.completion_status", completion],
  ["cmi.completion_threshold", readOnly],
  ["cmi.credit", readOnly],
  ["cmi.entry", readOnly],
  ["cmi.exit", writeOnly(oneOf("time-out", "suspend", "logout", "normal", ""))],
  ["cmi.interactions.n.id", id],
  ["cmi.interactions.n.type", readWrite(oneOf(...Object.keys(INTERACTIONS)))],
  ["cmi.interactions.n.objectives.n.id", id],
  ["cmi.interactions.n.timestamp", readWrite(timestamp)],
  ["cmi.interactions.n.correct_responses.n.pattern", readWrite()],
  ["cmi.interactions.n.weighting", readWrite(real)],
  ["cmi.interactions.n.learner_response", readWrite()],
  ["cmi.interactions.n.result", readWrite(interactionResult)],
  ["cmi.interactions.n.latency", readWrite(duration)],
  ["cmi.interactions.n.description", text(250)],
  ["cmi.launch_data", readOnly],
  ["cmi.learner_id", readOnly],
  ["cmi.learner_name", readOnly],
  ["cmi.learner_preference.audio_level", level],
  ["cmi.learner_preference.language", readWrite(language, { maxLength: 250 })],
  ["cmi.learner_preference.delivery_speed", level],
  ["cmi.learner_preference.audio_captioning", readWrite(oneOf("-1", "0", "1"))],
  ["cmi.location", readWrite(undefined, { maxLength: 1000 })],
  ["cmi.max_time_allowed", readOnly],
  ["cmi.mode", readOnly],
  ["cmi.objectives.n.id", id],
  ["cmi.objectives.n.score.scaled", scaled],
  ["cmi.objectives.n.score.raw", readWrite(real)],
  ["cmi.objectives.n.score.min", readWrite(real)],
  ["cmi.objectives.n.score.max", readWrite(real)],
  ["cmi.objectives.n.success_status", success],
  ["cmi.objectives.n.completion_status", completion],
  ["cmi.objectives.n.progress_measure", share],
  ["cmi.objectives.n.description", text(250)],
  ["cmi.progress_measure", share],
  ["cmi.scaled_passing_score", readOnly],
  ["cmi.score.scaled", scaled],
  ["cmi.score.raw", readWrite(real)],
  ["cmi.score.min", readWrite(real)],
  ["cmi.score.max", readWrite(real)],
  ["cmi.session_time", writeOnly(duration)],
  ["cmi.success_status", success],
  ["cmi.suspend_data", readWrite(undefined, { maxLength: 64_000 })],
  ["cmi.time_limit_action", readOnly],
  ["cmi.total_time", readOnly],
  ["adl.nav.request", readWrite()],
  ["adl.data.n.id", readOnly],
  ["adl.data.n.store", readWrite(undefined, { maxLength: 64_000 })],
]);

const COMMENTS = "comment,location,timestamp";
const SCORE = "scaled,raw,min,max";

/** Groups that answer _children. */
const CHILDREN = new Map<string, string>([
  ["cmi.comments_from_learner", COMMENTS],
  ["cmi.comments_from_lms", COMMENTS],
  [
    "cmi.interactions",
    "id,type,objectives,timestamp,correct_responses,weighting,learner_response,result,latency,description",
  ],
  ["cmi.learner_preference", "audio_level,language,delivery_speed,audio_captioning"],
  ["cmi.objectives", "id,score,success_status,completion_status,progress_measure,description"],
  ["cmi.objectives.n.score", SCORE],
  ["cmi.score", SCORE],
  ["adl.data", "id,store"],
]);

/** Groups that answer _count, with how many entries the standard makes an LMS keep. */
const ARRAYS = new Map([
  ["cmi.comments_from_learner", 250],
  ["cmi.comments_from_lms", 100],
  ["cmi.interactions", 250],
  ["cmi.interactions.n.objectives", 10],
  ["cmi.interactions.n.correct_responses", 10],
  ["cmi.objectives", 100],
  ["adl.data", Number.POSITIVE_INFINITY],
]);

/** What a new entry starts with, besides the value that made it. */
const NEW_OBJECTIVE = { success_status: "unknown", completion_status: "unknown" };

/** Turns indexes into "n". A name that already has an "n" matches nothing. */
const toPattern = (name: string) =>
  /\.n(?=\.|$)/.test(name) ? "" : name.replace(/\.(0|[1-9]\d*)(?=\.|$)/g, ".n");

const isGroup = (pattern: string) =>
  pattern === "cmi" || pattern === "adl" || pattern === "adl.nav" || CHILDREN.has(pattern) || ARRAYS.has(pattern);

export class DataModel {
  /** The statuses as the course set them. */
  readonly #reported = new Map<string, string>();
  readonly #values: Map<string, string>;
  readonly #options: ModelOptions;

  constructor(options: ModelOptions) {
    this.#options = options;
    this.#values = new Map(Object.entries(options.values));
  }

  values(): Record<string, string> {
    return Object.fromEntries(this.#values);
  }

  /** Reads a value the way the LMS itself can, with no access rules. */
  peek(name: string): string | undefined {
    return this.#values.get(name);
  }

  get(name: string): string {
    if (name.startsWith("adl.nav.request_valid.")) return this.#requestValid(name);
    const { base, keyword } = splitKeyword(name);
    const pattern = toPattern(base);
    if (keyword) return this.#getKeyword(name, base, pattern, keyword);

    const rule = this.#findRule(name, pattern, "301");
    if (rule.access === "write-only") throw new ScormError("405", `${name} can be set but not read.`);
    this.#checkIndexes(base, "301");
    if (pattern === "adl.data.n.store" && !this.#storeRights(name)?.read) {
      throw new ScormError("405", `The manifest does not let this activity read ${name}.`);
    }
    if (name === "cmi._version") return "1.0";
    const value = this.peek(name);
    if (value === undefined) {
      if (name === "adl.nav.request") return "_none_";
      throw new ScormError("403", `${name} has no value yet.`);
    }
    return value;
  }

  set(name: string, value: string): SetResult {
    const { base, keyword } = splitKeyword(name);
    const pattern = toPattern(name);
    if (name === "cmi._version" || name.startsWith("adl.nav.request_valid.")) {
      throw new ScormError("404", `${name} is set by the LMS and cannot be changed by the course.`);
    }
    if (keyword && isGroup(toPattern(base))) throw new ScormError("404", `${keyword} is a keyword and cannot be set.`);
    const rule = this.#findRule(name, pattern, "351");
    if (rule.access === "read-only") {
      throw new ScormError("404", `${name} is set by the LMS and cannot be changed by the course.`);
    }
    if (pattern === "adl.data.n.store" && this.#storeRights(name)?.write === false) {
      throw new ScormError("404", `The manifest does not let this activity change ${name}.`);
    }
    this.#checkIndexes(name, "351");
    this.#checkOrder(name, pattern);

    const problem = this.#check(rule, name, pattern)(value);
    if (problem) throw new ScormError("406", `${name} ${problem}. The course sent "${value}".`);
    const { range } = rule;
    if (range && (Number(value) < range[0] || Number(value) > range[1])) {
      const limits = Number.isFinite(range[1]) ? `from ${range[0]} to ${range[1]}` : `${range[0]} or more`;
      throw new ScormError("407", `${name} must be ${limits}. The course sent "${value}".`, "value-out-of-range");
    }
    this.#checkUnique(name, pattern, value);
    return this.#write(name, pattern, rule, value);
  }

  #write(name: string, pattern: string, rule: Rule, value: string): SetResult {
    const { behavior } = this.#options;
    const before = this.peek(name);
    if (isIgnored(behavior, pattern, before ?? "", value)) {
      const kept = before === undefined ? "without a value" : `at "${before}"`;
      return { warnings: [], notes: [`The LMS answered "true" but kept ${name} ${kept}, as this profile says.`], changes: {} };
    }

    const changes: Record<string, string> = {};
    const { stored, warnings, refused } = this.#limit(name, pattern, rule, value);
    if (refused) throw new ScormError("406", refused, "value-too-long");
    const notes: string[] = [];
    const entry = /^(cmi\.objectives\.\d+)\.id$/.exec(name)?.[1];
    if (entry && before === undefined) {
      for (const [child, initial] of Object.entries(NEW_OBJECTIVE)) changes[`${entry}.${child}`] = initial;
    }
    if (before === undefined) warnings.push(...this.#checkCount(name));
    changes[name] = stored;
    for (const [changed, to] of Object.entries(changes)) this.#values.set(changed, to);
    if (name === "cmi.completion_status" || name === "cmi.success_status") this.#reported.set(name, value);
    this.#evaluate(name, { notes, changes });
    return { warnings, notes, changes };
  }

  /** Lets progress and the score decide the statuses, where the manifest has a threshold for them. */
  #evaluate(name: string, { notes, changes }: Pick<SetResult, "notes" | "changes">): void {
    const decide = (status: string, threshold: string, measure: string, reached: string, missed: string) => {
      if (name !== status && name !== measure) return;
      const limit = this.peek(threshold);
      if (limit === undefined) return;
      const reading = this.peek(measure);
      const wanted = reading === undefined ? "unknown" : Number(reading) >= Number(limit) ? reached : missed;
      const current = this.peek(status);
      if (current === wanted) return;
      this.#values.set(status, wanted);
      changes[status] = wanted;
      const reason =
        reading === undefined
          ? `the manifest sets ${threshold} and the course has not set ${measure}`
          : `${measure} is ${reading} and ${threshold} is ${limit}`;
      notes.push(`The LMS set ${status} to "${wanted}" because ${reason}.`);
    };
    decide("cmi.completion_status", "cmi.completion_threshold", "cmi.progress_measure", "completed", "incomplete");
    if (this.#options.behavior.scoreDecidesStatus) {
      decide("cmi.success_status", "cmi.scaled_passing_score", "cmi.score.scaled", "passed", "failed");
    }
  }

  /**
   * Statuses that ended up different from what the course said. Only worth asking at the end, since the course may
   * report its score or progress after its status.
   */
  overruled(): Warning[] {
    return [...this.#reported].flatMap(([status, reported]): Warning[] => {
      const counts = this.peek(status);
      const harmless = counts === "unknown" && !["completed", "passed", "failed"].includes(reported);
      if (counts === reported || harmless) return [];
      const [measure, threshold] =
        status === "cmi.completion_status"
          ? ["cmi.progress_measure", "cmi.completion_threshold"]
          : ["cmi.score.scaled", "cmi.scaled_passing_score"];
      const message =
        `The course set ${status} to "${reported}", but the LMS counts it as "${counts}". The manifest sets ` +
        `${threshold} to ${this.peek(threshold)}, so ${measure} decides, and the course ` +
        `${this.peek(measure) === undefined ? "never set it" : `set it to ${this.peek(measure)}`}.`;
      return [{ code: "status-overridden", message }];
    });
  }

  #storeRights(name: string) {
    return this.#options.sharedData?.[Number(name.split(".")[2])];
  }

  #requestValid(name: string): string {
    const request = parseRequest(name.slice("adl.nav.request_valid.".length), this.#options.edition, true);
    if (!request) throw unknownElement(name);
    const allowed = this.#options.allows?.(request);
    return allowed === undefined ? "unknown" : String(allowed);
  }

  #getKeyword(name: string, base: string, pattern: string, keyword: string): string {
    if (!isGroup(pattern)) {
      if (keyword === "_version" || !ELEMENTS.has(pattern)) throw unknownElement(name);
      throw new ScormError("301", keyword === "_children" ? `${base} has no child elements.` : `${base} is not an array.`);
    }
    this.#checkSupport(name, pattern);
    this.#checkIndexes(base, "301");
    if (keyword === "_children") {
      const children = CHILDREN.get(pattern);
      if (children === undefined) throw new ScormError("301", `${base} does not answer _children.`);
      const supported = (child: string) => !isUnsupported(this.#options.behavior, `${pattern}.${child}`);
      return children.split(",").filter(supported).join(",");
    }
    if (!ARRAYS.has(pattern)) throw new ScormError("301", `${base} is not an array.`);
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

  #findRule(name: string, pattern: string, groupError: "301" | "351"): Rule {
    const rule = ELEMENTS.get(pattern);
    if (!rule && isGroup(pattern)) {
      throw new ScormError(groupError, `${name} is a group of elements and has no value of its own.`);
    }
    if (!rule) throw unknownElement(name);
    this.#checkSupport(name, pattern);
    return rule;
  }

  #checkSupport(name: string, pattern: string): void {
    if (pattern.startsWith("adl.data") && this.#options.edition !== "4th") {
      throw new ScormError("401", `${name} came with the 4th edition. This course says it uses the ${this.#options.edition} edition.`);
    }
    if (isUnsupported(this.#options.behavior, pattern)) throw new ScormError("402", `This LMS does not support ${name}.`);
  }

  /** A set may use the next free index. Anything beyond that would leave a gap. */
  #checkIndexes(name: string, error: "301" | "351"): void {
    const parts = name.split(".");
    parts.forEach((part, position) => {
      if (!/^\d+$/.test(part)) return;
      const array = parts.slice(0, position).join(".");
      const count = this.#count(array);
      if (Number(part) < count || (error === "351" && Number(part) === count && array !== "adl.data")) return;
      throw new ScormError(
        error,
        error === "351"
          ? `${array} has ${count} entries, so the next index is ${count}, not ${part}.`
          : `${array} has ${count} entries, so index ${part} does not exist.`,
      );
    });
  }

  /** Some elements can only be set once another says what they belong to. */
  #checkOrder(name: string, pattern: string): void {
    const [, entry, rest] = /^(cmi\.(?:objectives|interactions)\.\d+)\.(.+)$/.exec(name) ?? [];
    if (!entry || rest === "id") return;
    const need = (element: string) => {
      if (this.peek(element) === undefined) {
        throw new ScormError("408", `${name} can be set only after ${element}.`);
      }
    };
    need(`${entry}.id`);
    if (/\.(pattern|learner_response)$/.test(pattern)) need(`${entry}.type`);
  }

  #interaction(name: string) {
    return INTERACTIONS[this.peek(`${name.split(".").slice(0, 3).join(".")}.type`) ?? ""];
  }

  #check(rule: Rule, name: string, pattern: string): Check {
    const passes: Check = () => undefined;
    if (pattern.endsWith(".pattern")) return this.#interaction(name)?.pattern ?? passes;
    if (pattern.endsWith(".learner_response")) return this.#interaction(name)?.response ?? passes;
    if (pattern === "adl.nav.request") {
      return (value) =>
        value === "_none_" || parseRequest(value, this.#options.edition)
          ? undefined
          : 'must be a navigation request such as "continue", "exitAll" or "{target=ITEM-2}choice"';
    }
    return rule.check ?? passes;
  }

  #checkUnique(name: string, pattern: string, value: string): void {
    const siblings = (array: string, child: string) =>
      Array.from({ length: this.#count(array) }, (_, index) => `${array}.${index}.${child}`).filter((other) => other !== name);
    const array = name.split(".").slice(0, -2).join(".");
    if (pattern === "cmi.objectives.n.id" || pattern === "cmi.interactions.n.objectives.n.id") {
      const before = this.peek(name);
      if (pattern === "cmi.objectives.n.id" && before !== undefined && before !== value) {
        throw new ScormError("351", `${name} is already "${before}" and cannot be changed.`);
      }
      if (siblings(array, "id").some((other) => this.peek(other) === value)) {
        throw new ScormError("351", `Another entry in ${array} already has the identifier "${value}".`);
      }
    }
    if (pattern.endsWith(".pattern")) {
      const type = this.#interaction(name);
      const others = siblings(array, "pattern");
      if (type?.single && others.length > 0) {
        throw new ScormError("351", "This type of interaction can have only one correct response.");
      }
      if (type?.distinct && others.some((other) => this.peek(other) === value)) {
        throw new ScormError("351", `Another entry in ${array} already has this pattern.`);
      }
    }
  }

  #checkCount(name: string): Warning[] {
    const parts = name.split(".");
    const at = parts.map((part) => /^\d+$/.test(part)).lastIndexOf(true);
    if (at < 0) return [];
    const array = parts.slice(0, at).join(".");
    const most = ARRAYS.get(toPattern(array)) ?? Number.POSITIVE_INFINITY;
    // Only once: for the first value of the first entry that is too many.
    if (Number(parts[at]) !== most || this.#count(array) > most) return [];
    const message = `${array} has more than ${most} entries, which is as many as the standard makes an LMS keep.`;
    return [{ code: "value-too-long", message }];
  }

  #limit(name: string, pattern: string, rule: Rule, value: string) {
    const { behavior, edition } = this.#options;
    const standardMax = pattern === "cmi.suspend_data" && edition === "2nd" ? 4000 : rule.maxLength;
    const max = behavior.limits[pattern] ?? standardMax;
    if (max === undefined) return { stored: value, warnings: [] as Warning[], refused: undefined };
    const standard = max === standardMax ? `SCORM 2004 ${edition} edition` : undefined;
    // The language code in front of a text does not count.
    const { text } = rule.check === localized ? localizedText(value) : { text: value };
    const { stored, warnings, refused } = limitLength(behavior, name, text, { max, standard });
    return { stored: value.slice(0, value.length - text.length) + stored, warnings, refused };
  }
}

function splitKeyword(name: string): { base: string; keyword?: string } {
  const dot = name.lastIndexOf(".");
  const last = name.slice(dot + 1);
  return dot > 0 && name !== "cmi._version" && ["_children", "_count", "_version"].includes(last)
    ? { base: name.slice(0, dot), keyword: last }
    : { base: name };
}

function unknownElement(name: string): ScormError {
  return new ScormError("401", `${name} is not in the SCORM 2004 data model. Names are case-sensitive.`);
}
