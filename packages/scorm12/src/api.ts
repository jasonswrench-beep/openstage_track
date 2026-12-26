import type { Behavior } from "./behavior.ts";
import { ERROR_STRINGS, type ErrorCode, isErrorCode, ScormError, type Warning } from "./errors.ts";
import { DataModel } from "./model.ts";

/** One call the course made, as sent to the call log. */
export interface CallRecord {
  time: string;
  function: string;
  arguments: string[];
  returned: string;
  errorCode: ErrorCode;
  /** Why the call failed, in plain words. Empty when it succeeded. */
  diagnostic: string;
  warnings: Warning[];
  /** What the LMS itself did as a result, such as changing the status. */
  notes: string[];
  /** Data-model values this call changed. */
  changes: Record<string, string>;
}

export interface EmulatorOptions {
  /** Every data-model value at launch, as prepared by the server. */
  data: Record<string, string>;
  behavior: Behavior;
  onCall: (record: CallRecord) => void;
  now?: () => Date;
}

/** The object a SCORM 1.2 course looks for as `window.API`. */
export interface Scorm12Api {
  LMSInitialize(parameter: unknown): string;
  LMSFinish(parameter: unknown): string;
  LMSGetValue(element: unknown): string;
  LMSSetValue(element: unknown, value: unknown): string;
  LMSCommit(parameter: unknown): string;
  LMSGetLastError(): string;
  LMSGetErrorString(code: unknown): string;
  LMSGetDiagnostic(code: unknown): string;
}

type Effects = Pick<CallRecord, "warnings" | "notes" | "changes">;

const noEffects = (): Effects => ({ warnings: [], notes: [], changes: {} });

export function createScorm12Api(options: EmulatorOptions): Scorm12Api {
  const { behavior } = options;
  const model = new DataModel(options.data, behavior);
  const lenient = behavior.callOrder === "lenient";
  const now = options.now ?? (() => new Date());
  let state: "not initialized" | "running" | "finished" = "not initialized";
  let lastError: ErrorCode = "0";
  let lastDiagnostic = "";

  const record = (name: string, args: unknown[], returned: string, effects: Effects) => {
    options.onCall({
      time: now().toISOString(),
      function: name,
      arguments: args.map(toText),
      returned,
      errorCode: lastError,
      diagnostic: lastDiagnostic,
      ...effects,
    });
    return returned;
  };

  /** Runs a call that sets the error state. A refused call returns `refused`. */
  const run = (
    name: string,
    args: unknown[],
    refused: string,
    body: (effects: Effects) => string,
  ) => {
    const effects: Effects = noEffects();
    let returned = refused;
    lastError = "0";
    lastDiagnostic = "";
    try {
      returned = body(effects);
    } catch (error) {
      lastError = error instanceof ScormError ? error.code : "101";
      lastDiagnostic = error instanceof Error ? error.message : String(error);
      if (error instanceof ScormError && error.warning) effects.warnings.push(error.warning);
    }
    return record(name, args, returned, effects);
  };

  const requireRunning = () => {
    if (state === "running" || lenient) return;
    throw new ScormError(
      "301",
      state === "finished"
        ? "The course already called LMSFinish."
        : "The course has not called LMSInitialize yet.",
    );
  };

  const requireEmpty = (parameter: unknown) => {
    if (parameter === "") return;
    throw new ScormError("201", 'The parameter must be an empty string ("").');
  };

  /** Status rules the LMS applies when a course finishes (3.4.4, lesson_status). */
  const settleStatus = ({ changes, notes }: Effects) => {
    const change = (status: string, reason: string) => {
      if (model.peek("cmi.core.lesson_status") === status) return;
      model.poke("cmi.core.lesson_status", status);
      changes["cmi.core.lesson_status"] = status;
      notes.push(`The LMS set cmi.core.lesson_status to "${status}" because ${reason}.`);
    };
    const browsing = model.peek("cmi.core.lesson_mode") === "browse";
    if (behavior.completeOnTerminate && model.peek("cmi.core.lesson_status") === "not attempted") {
      change(browsing ? "browsed" : "completed", "the course finished without setting a status");
    }
    const mastery = model.peek("cmi.student_data.mastery_score");
    const raw = model.peek("cmi.core.score.raw");
    const forCredit = model.peek("cmi.core.credit") === "credit" && !browsing;
    if (behavior.scoreDecidesStatus && forCredit && mastery !== "" && raw !== "" && Number.isFinite(Number(mastery))) {
      const passed = Number(raw) >= Number(mastery);
      change(
        passed ? "passed" : "failed",
        `the score of ${raw} is ${passed ? "at or above" : "below"} the mastery score of ${mastery}`,
      );
    }
  };

  return {
    LMSInitialize: (parameter) =>
      run("LMSInitialize", [parameter], "false", () => {
        requireEmpty(parameter);
        if (state !== "not initialized" && !lenient) {
          throw new ScormError(
            "101",
            state === "running"
              ? "The course already called LMSInitialize."
              : "The course cannot start again after LMSFinish.",
          );
        }
        state = "running";
        return "true";
      }),

    LMSFinish: (parameter) =>
      run("LMSFinish", [parameter], "false", (effects) => {
        requireRunning();
        requireEmpty(parameter);
        settleStatus(effects);
        state = "finished";
        return "true";
      }),

    LMSGetValue: (element) =>
      run("LMSGetValue", [element], "", () => {
        requireRunning();
        return model.get(elementName(element));
      }),

    LMSSetValue: (element, value) =>
      run("LMSSetValue", [element, value], "false", (effects) => {
        requireRunning();
        const name = elementName(element);
        if (value === undefined || value === null) {
          throw new ScormError("201", `The course sent no value for ${name}.`);
        }
        const { stored, warnings, notes } = model.set(name, String(value));
        effects.changes[name] = stored;
        effects.notes.push(...notes);
        effects.warnings.push(...warnings);
        return "true";
      }),

    LMSCommit: (parameter) =>
      run("LMSCommit", [parameter], "false", () => {
        requireRunning();
        requireEmpty(parameter);
        return "true";
      }),

    // The three error functions report the last error without changing it.
    LMSGetLastError: () =>
      record("LMSGetLastError", [], lastError, noEffects()),

    LMSGetErrorString: (code) => {
      const key = toText(code);
      return record("LMSGetErrorString", [code], isErrorCode(key) ? ERROR_STRINGS[key] : "", noEffects());
    },

    LMSGetDiagnostic: (code) => {
      const key = toText(code) || lastError;
      const text =
        key === lastError && lastDiagnostic
          ? lastDiagnostic
          : isErrorCode(key)
            ? ERROR_STRINGS[key]
            : "";
      return record("LMSGetDiagnostic", [code], text, noEffects());
    },
  };
}

function elementName(element: unknown): string {
  if (typeof element === "string" && element !== "") return element;
  throw new ScormError("201", "The course sent no element name.");
}

function toText(value: unknown): string {
  try {
    return String(value);
  } catch {
    return "[object]";
  }
}
