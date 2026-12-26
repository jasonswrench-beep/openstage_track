import type { Behavior } from "../../scorm12/src/behavior.ts";
import { type CallRecord, Calls, type Effects } from "../../scorm12/src/calls.ts";
import { ERROR_STRINGS, ScormError } from "./errors.ts";
import type { DataModel } from "./model.ts";

/** The object a SCORM 2004 course looks for as `window.API_1484_11`. */
export interface Scorm2004Api {
  readonly version: "1.0";
  Initialize(parameter: unknown): string;
  Terminate(parameter: unknown): string;
  GetValue(element: unknown): string;
  SetValue(element: unknown, value: unknown): string;
  Commit(parameter: unknown): string;
  GetLastError(): string;
  GetErrorString(code: unknown): string;
  GetDiagnostic(code: unknown): string;
}

export interface EmulatorOptions {
  model: DataModel;
  behavior: Behavior;
  onCall: (record: CallRecord) => void;
  /** After a call that makes the LMS save, and after a successful Terminate. */
  onSaved?: (terminated: boolean) => void;
  now?: () => Date;
}

export function createScorm2004Api(options: EmulatorOptions): Scorm2004Api {
  const { model, behavior } = options;
  const calls = new Calls(options.onCall, ERROR_STRINGS, options.now);
  const lenient = behavior.callOrder === "lenient";
  let state: "not initialized" | "running" | "terminated" = "not initialized";

  const requireRunning = (before: "112" | "122" | "132" | "142", after: "113" | "123" | "133" | "143") => {
    if (state === "running" || lenient) return;
    if (state === "terminated") throw new ScormError(after, "The course already called Terminate.");
    throw new ScormError(before, "The course has not called Initialize yet.");
  };

  const requireEmpty = (parameter: unknown) => {
    if (parameter === "") return;
    throw new ScormError("201", 'The parameter must be an empty string ("").');
  };

  /** Without an exit of "suspend", the next visit is a new attempt with none of this one's data. */
  const warnAboutLostPlace = ({ warnings }: Effects) => {
    const kept = ["cmi.location", "cmi.suspend_data"].filter((name) => model.peek(name));
    const suspends = model.peek("cmi.exit") === "suspend" || model.peek("adl.nav.request") === "suspendAll";
    if (suspends || kept.length === 0 || model.peek("cmi.completion_status") === "completed") return;
    const message = `The course set ${kept.join(" and ")} but not cmi.exit to "suspend", so the learner's next visit starts from the beginning.`;
    warnings.push({ code: "data-not-resumed", message });
  };

  return {
    version: "1.0",

    Initialize: (parameter) =>
      calls.run("Initialize", [parameter], "false", () => {
        requireEmpty(parameter);
        if (state === "running" && !lenient) throw new ScormError("103", "The course already called Initialize.");
        if (state === "terminated" && !lenient) throw new ScormError("104", "The course cannot start again after Terminate.");
        state = "running";
        return "true";
      }),

    Terminate: (parameter) => {
      const returned = calls.run("Terminate", [parameter], "false", (effects) => {
        requireRunning("112", "113");
        requireEmpty(parameter);
        warnAboutLostPlace(effects);
        state = "terminated";
        return "true";
      });
      if (returned === "true") options.onSaved?.(true);
      return returned;
    },

    GetValue: (element) =>
      calls.run("GetValue", [element], "", () => {
        requireRunning("122", "123");
        return model.get(elementName(element, "301"));
      }),

    SetValue: (element, value) => {
      const returned = calls.run("SetValue", [element, value], "false", (effects) => {
        requireRunning("132", "133");
        const name = elementName(element, "351");
        if (value === undefined || value === null) throw new ScormError("406", `The course sent no value for ${name}.`);
        Object.assign(effects, model.set(name, String(value)));
        return "true";
      });
      if (returned === "true" && behavior.save === "always") options.onSaved?.(false);
      return returned;
    },

    Commit: (parameter) => {
      const returned = calls.run("Commit", [parameter], "false", () => {
        requireRunning("142", "143");
        requireEmpty(parameter);
        return "true";
      });
      if (returned === "true" && behavior.save !== "terminate") options.onSaved?.(false);
      return returned;
    },

    GetLastError: () => calls.lastError("GetLastError"),
    GetErrorString: (code) => calls.errorString("GetErrorString", code),
    GetDiagnostic: (code) => calls.diagnostic("GetDiagnostic", code),
  };
}

function elementName(element: unknown, error: "301" | "351"): string {
  if (typeof element === "string" && element !== "") return element;
  throw new ScormError(error, "The course sent no element name.");
}
