/** SCORM 1.2 Run-Time Environment, section 3.3.3. */
export const ERROR_STRINGS = {
  "0": "No error",
  "101": "General exception",
  "201": "Invalid argument error",
  "202": "Element cannot have children",
  "203": "Element not an array - cannot have count",
  "301": "Not initialized",
  "401": "Not implemented error",
  "402": "Invalid set value, element is a keyword",
  "403": "Element is read only",
  "404": "Element is write only",
  "405": "Incorrect data type",
} as const;

export type ErrorCode = keyof typeof ERROR_STRINGS;

export function isErrorCode(code: string): code is ErrorCode {
  return Object.prototype.hasOwnProperty.call(ERROR_STRINGS, code);
}

/** Something the author should fix even if this LMS let it through. */
export interface Warning {
  /** Stable name, for reports and tests. */
  code: "value-too-long" | "value-near-limit" | "value-out-of-range";
  message: string;
}

/** A refused API call: the code the course sees and an explanation for the author. */
export class ScormError extends Error {
  readonly code: ErrorCode;
  readonly warning?: Warning;

  constructor(code: ErrorCode, diagnostic: string, warning?: Warning["code"]) {
    super(diagnostic);
    this.code = code;
    if (warning) this.warning = { code: warning, message: diagnostic };
  }
}
