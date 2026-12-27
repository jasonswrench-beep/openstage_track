import type { Behavior } from "./behavior.ts";
import { type CallRecord, Calls, type Effects } from "./calls.ts";
import { ERROR_STRINGS, ScormError } from "./errors.ts";
import { DataModel } from "./model.ts";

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

export function createScorm12Api(options: EmulatorOptions): Scorm12Api {
  const { behavior } = options;
  const model = new DataModel(options.data, behavior);
  const lenient = behavior.callOrder === "lenient";
  const calls = new Calls(options.onCall, ERROR_STRINGS, options.now);
  let state: "not initialized" | "running" | "finished" = "not initialized";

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
      calls.run("LMSInitialize", [parameter], "false", () => {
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
      calls.run("LMSFinish", [parameter], "false", (effects) => {
        requireRunning();
        requireEmpty(parameter);
        settleStatus(effects);
        state = "finished";
        return "true";
      }),

    LMSGetValue: (element) =>
      calls.run("LMSGetValue", [element], "", () => {
        requireRunning();
        return model.get(elementName(element));
      }),

    LMSSetValue: (element, value) =>
      calls.run("LMSSetValue", [element, value], "false", (effects) => {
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
      calls.run("LMSCommit", [parameter], "false", () => {
        requireRunning();
        requireEmpty(parameter);
        return "true";
      }),

    LMSGetLastError: () => calls.lastError("LMSGetLastError"),
    LMSGetErrorString: (code) => calls.errorString("LMSGetErrorString", code),
    LMSGetDiagnostic: (code) => calls.diagnostic("LMSGetDiagnostic", code),
  };
}

function elementName(element: unknown): string {
  if (typeof element === "string" && element !== "") return element;
  throw new ScormError("201", "The course sent no element name.");
}
