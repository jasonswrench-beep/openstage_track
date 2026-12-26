/**
 * The data types of the SCORM 2004 Run-Time Environment, section 4.1.1. Each
 * check returns why a value is not acceptable, or undefined when it is.
 */

export type Check = (value: string) => string | undefined;

const REAL = /^[+-]?(\d+(\.\d*)?|\.\d+)$/;

const when = (ok: boolean, problem: string) => (ok ? undefined : problem);

export const oneOf =
  (...words: string[]): Check =>
  (value) =>
    when(words.includes(value), `must be one of: ${words.map((word) => `"${word}"`).join(", ")}`);

export const isReal = (value: string) => REAL.test(value);

export const real: Check = (value) => when(isReal(value), "must be a decimal number such as 0.85");

/** A long or short identifier, which is a URI and so has no spaces. */
export const identifier: Check = (value) =>
  when(
    /^\S+$/.test(value) && (!/^urn:/i.test(value) || /^urn:[a-z0-9][a-z0-9-]{1,31}:\S+$/i.test(value)),
    "must be an identifier: not blank and with no spaces",
  );

const LANGUAGE = /^([a-z]{2,3}|[ix])(-[a-z0-9]{1,8})*$/i;

export const language: Check = (value) =>
  when(value === "" || LANGUAGE.test(value), 'must be a language code such as "en" or "en-US"');

/** Takes the language off the front of a text such as "{lang=fr}Oui". */
export function localizedText(value: string): { text: string; problem?: string } {
  const [prefix, code] = /^\{lang=([^}]*)\}/.exec(value) ?? [];
  if (prefix === undefined || code === undefined) return { text: value };
  const text = value.slice(prefix.length);
  return LANGUAGE.test(code) ? { text } : { text, problem: `has an unknown language code, "${code}"` };
}

export const localized: Check = (value) => localizedText(value).problem;

const DURATION =
  /^P(?=.)(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)D)?(?:T(?=.)(?:(\d+)H)?(?:(\d+)M)?(?:(\d+(?:\.\d{1,2})?)S)?)?$/;

export const duration: Check = (value) =>
  when(DURATION.test(value), "must be a time span such as PT1H30M5.25S, with at most 2 decimals");

/**
 * Adds two time spans. The larger units stay as they are written, because a
 * month has no fixed length, but seconds to hours carry over.
 */
export function addDurations(first: string, second: string): string {
  const parts = [first, second].map((value) => (DURATION.exec(value) ?? []).slice(1).map((part) => Number(part ?? 0)));
  const sum = (at: number) => (parts[0]?.[at] ?? 0) + (parts[1]?.[at] ?? 0);
  const hundredths = Math.round(((sum(3) * 60 + sum(4)) * 60 + sum(5)) * 100);
  const seconds = (hundredths % 6000) / 100;
  const minutes = Math.floor(hundredths / 6000);
  const unit = (amount: number, letter: string) => (amount > 0 ? `${amount}${letter}` : "");
  const date = unit(sum(0), "Y") + unit(sum(1), "M") + unit(sum(2), "D");
  return `P${date}T${Math.floor(minutes / 60)}H${minutes % 60}M${seconds}S`;
}

const TIMESTAMP =
  /^(\d{4})(?:-(\d{2})(?:-(\d{2})(?:T(\d{2})(?::(\d{2})(?::(\d{2})(?:\.\d{1,2})?)?)?(?:Z|[+-](\d{2})(?::(\d{2}))?)?)?)?)?$/;

export const timestamp: Check = (value) => {
  const match = TIMESTAMP.exec(value);
  const problem = "must be a date and time such as 2026-01-31T09:30:00, with at most 2 decimals";
  if (!match) return problem;
  const [year, month, day, hour, minute, second, zoneHour, zoneMinute] = match
    .slice(1)
    .map((part) => (part === undefined ? undefined : Number(part)));
  if (year! < 1970 || year! > 2038) return "must have a year from 1970 to 2038";
  const days = new Date(Date.UTC(year!, month ?? 1, 0)).getUTCDate();
  const within = (part: number | undefined, min: number, max: number) =>
    part === undefined || (part >= min && part <= max);
  const ok =
    within(month, 1, 12) &&
    within(day, 1, days) &&
    [hour, zoneHour].every((part) => within(part, 0, 23)) &&
    [minute, second, zoneMinute].every((part) => within(part, 0, 59));
  return when(ok, problem);
};

export const interactionResult: Check = (value) =>
  isReal(value) ? undefined : oneOf("correct", "incorrect", "unanticipated", "neutral")(value);

/** Finds the first problem among the parts of a list. */
const each = (parts: string[], check: Check) => parts.map(check).find((problem) => problem !== undefined);

const list = (value: string) => (value === "" ? [] : value.split("[,]"));

const hasRepeats = (parts: string[]) => new Set(parts).size < parts.length;

const ids = (value: string, repeats: boolean) =>
  each(list(value), identifier) ??
  when(repeats || !hasRepeats(list(value)), "must not name the same answer twice");

const pairs = (value: string) =>
  each(list(value), (part) => {
    const sides = part.split("[.]");
    return sides.length === 2 ? each(sides, identifier) : 'must be pairs such as "a[.]1[,]b[.]2"';
  });

const numberRange: Check = (value) => {
  const ends = value.split("[:]");
  const [min, max] = ends.map((end) => (end === "" ? undefined : Number(end)));
  return when(
    ends.length === 2 && ends.every((end) => end === "" || isReal(end)) && !(min! > max!),
    'must be a range such as "1[:]10", where either end may be left out',
  );
};

/** Steps of a performance, such as "open[.]3[,]close". */
const steps = (value: string, answer: Check) =>
  each(list(value), (part) => {
    const sides = part.split("[.]");
    if (sides.length !== 2 || part === "[.]") return 'must be steps such as "open[.]twice", with a name, an answer or both';
    const [name = "", given = ""] = sides;
    return (name === "" ? undefined : identifier(name)) ?? answer(given);
  });

/** Removes {case_matters=...} and similar from the front of a pattern. */
function withoutOptions(pattern: string, names: string[]): { rest: string; problem?: string } {
  let rest = pattern;
  for (;;) {
    const [option, name = "", value = ""] = /^\{(case_matters|order_matters)=([^}]*)\}/.exec(rest) ?? [];
    if (option === undefined) return { rest };
    if (!names.includes(name)) return { rest, problem: `must not use ${name} here` };
    if (!/^(true|false)$/.test(value)) return { rest, problem: `must have true or false for ${name}` };
    rest = rest.slice(option.length);
  }
}

const withOptions =
  (names: string[], check: Check): Check =>
  (value) => {
    const { rest, problem } = withoutOptions(value, names);
    return problem ?? check(rest);
  };

interface Interaction {
  pattern: Check;
  response: Check;
  /** Only one pattern makes sense for this type. */
  single?: boolean;
  /** Two equal patterns are an error. */
  distinct?: boolean;
}

const anything: Check = () => undefined;
const texts: Check = (value) => each(list(value), localized);
const inOrder: Interaction = { pattern: (value) => ids(value, true), response: (value) => ids(value, true), distinct: true };

/** The form of right answers and learner answers, by type of interaction. */
export const INTERACTIONS: Readonly<Record<string, Interaction>> = {
  "true-false": { pattern: oneOf("true", "false"), response: oneOf("true", "false"), single: true },
  choice: { pattern: (value) => ids(value, false), response: (value) => ids(value, false), distinct: true },
  "fill-in": { pattern: withOptions(["case_matters", "order_matters"], texts), response: texts },
  "long-fill-in": { pattern: withOptions(["case_matters"], localized), response: localized },
  matching: { pattern: pairs, response: pairs },
  performance: {
    pattern: withOptions(["order_matters"], (value) =>
      steps(value, (answer) => (answer.includes("[:]") ? numberRange(answer) : undefined)),
    ),
    response: (value) => steps(value, anything),
  },
  sequencing: inOrder,
  likert: { pattern: identifier, response: identifier, single: true },
  numeric: { pattern: numberRange, response: real, single: true },
  other: { pattern: anything, response: anything, single: true },
};
