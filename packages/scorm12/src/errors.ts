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

/** Something the author should fix even if this LMS let it through. */
export interface Warning {
  /** Stable name, for reports and tests. */
  code: "value-too-long" | "value-near-limit" | "value-out-of-range" | "status-overridden" | "data-not-resumed";
  message: string;
}

/** A refused API call: the code the course sees and an explanation for the author. */
export class ApiError<Code extends string = string> extends Error {
  readonly code: Code;
  readonly warning?: Warning;

  constructor(code: Code, diagnostic: string, warning?: Warning["code"]) {
    super(diagnostic);
    this.code = code;
    if (warning) this.warning = { code: warning, message: diagnostic };
  }
}

export class ScormError extends ApiError<ErrorCode> {}
