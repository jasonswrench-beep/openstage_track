import { ApiError, type Warning } from "./errors.ts";

/** One call the course made, as sent to the call log. */
export interface CallRecord {
  time: string;
  function: string;
  arguments: string[];
  returned: string;
  errorCode: string;
  /** Why the call failed, in plain words. Empty when it succeeded. */
  diagnostic: string;
  warnings: Warning[];
  /** What the LMS itself did as a result, such as changing the status. */
  notes: string[];
  /** Data-model values this call changed. */
  changes: Record<string, string>;
}

export type Effects = Pick<CallRecord, "warnings" | "notes" | "changes">;

const noEffects = (): Effects => ({ warnings: [], notes: [], changes: {} });

/** Answers calls, records each one, and keeps the error state that the error functions report. */
export class Calls {
  readonly #onCall: (record: CallRecord) => void;
  readonly #errorStrings: Readonly<Record<string, string>>;
  readonly #now: () => Date;
  #lastError = "0";
  #lastDiagnostic = "";

  constructor(
    onCall: (record: CallRecord) => void,
    errorStrings: Readonly<Record<string, string>>,
    now: () => Date = () => new Date(),
  ) {
    this.#onCall = onCall;
    this.#errorStrings = errorStrings;
    this.#now = now;
  }

  /** Runs a call that sets the error state. A refused call returns `refused`. */
  run(name: string, args: unknown[], refused: string, body: (effects: Effects) => string): string {
    const effects = noEffects();
    let returned = refused;
    this.#lastError = "0";
    this.#lastDiagnostic = "";
    try {
      returned = body(effects);
    } catch (error) {
      this.#lastError = error instanceof ApiError ? error.code : "101";
      this.#lastDiagnostic = error instanceof Error ? error.message : String(error);
      if (error instanceof ApiError && error.warning) effects.warnings.push(error.warning);
    }
    return this.#record(name, args, returned, effects);
  }

  // The three error functions report the last error without changing it.

  lastError(name: string): string {
    return this.#record(name, [], this.#lastError);
  }

  errorString(name: string, code: unknown): string {
    return this.#record(name, [code], this.#errorString(toText(code)));
  }

  diagnostic(name: string, code: unknown): string {
    const key = toText(code) || this.#lastError;
    const text = key === this.#lastError && this.#lastDiagnostic ? this.#lastDiagnostic : this.#errorString(key);
    return this.#record(name, [code], text);
  }

  #errorString(code: string): string {
    return Object.prototype.hasOwnProperty.call(this.#errorStrings, code) ? this.#errorStrings[code]! : "";
  }

  #record(name: string, args: unknown[], returned: string, effects = noEffects()): string {
    this.#onCall({
      time: this.#now().toISOString(),
      function: name,
      arguments: args.map(toText),
      returned,
      errorCode: this.#lastError,
      diagnostic: this.#lastDiagnostic,
      ...effects,
    });
    return returned;
  }
}

function toText(value: unknown): string {
  try {
    return String(value);
  } catch {
    return "[object]";
  }
}
