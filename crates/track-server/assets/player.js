"use strict";
(() => {
  var __typeError = (msg) => {
    throw TypeError(msg);
  };
  var __accessCheck = (obj, member, msg) => member.has(obj) || __typeError("Cannot " + msg);
  var __privateGet = (obj, member, getter) => (__accessCheck(obj, member, "read from private field"), getter ? getter.call(obj) : member.get(obj));
  var __privateAdd = (obj, member, value) => member.has(obj) ? __typeError("Cannot add the same private member more than once") : member instanceof WeakSet ? member.add(obj) : member.set(obj, value);
  var __privateSet = (obj, member, value, setter) => (__accessCheck(obj, member, "write to private field"), setter ? setter.call(obj, value) : member.set(obj, value), value);
  var __privateMethod = (obj, member, method) => (__accessCheck(obj, member, "access private method"), method);
  var __privateWrapper = (obj, member, setter, getter) => ({
    set _(value) {
      __privateSet(obj, member, value, setter);
    },
    get _() {
      return __privateGet(obj, member, getter);
    }
  });

  // src/errors.ts
  var ERROR_STRINGS = {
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
    "405": "Incorrect data type"
  };
  var ApiError = class extends Error {
    constructor(code, diagnostic, warning) {
      super(diagnostic);
      this.code = code;
      if (warning) this.warning = { code: warning, message: diagnostic };
    }
  };
  var ScormError = class extends ApiError {
  };

  // src/calls.ts
  var noEffects = () => ({ warnings: [], notes: [], changes: {} });
  var _onCall, _errorStrings, _now, _lastError, _lastDiagnostic, _Calls_instances, errorString_fn, record_fn;
  var Calls = class {
    constructor(onCall, errorStrings, now = () => /* @__PURE__ */ new Date()) {
      __privateAdd(this, _Calls_instances);
      __privateAdd(this, _onCall);
      __privateAdd(this, _errorStrings);
      __privateAdd(this, _now);
      __privateAdd(this, _lastError, "0");
      __privateAdd(this, _lastDiagnostic, "");
      __privateSet(this, _onCall, onCall);
      __privateSet(this, _errorStrings, errorStrings);
      __privateSet(this, _now, now);
    }
    /** Runs a call that sets the error state. A refused call returns `refused`. */
    run(name, args, refused, body) {
      const effects = noEffects();
      let returned = refused;
      __privateSet(this, _lastError, "0");
      __privateSet(this, _lastDiagnostic, "");
      try {
        returned = body(effects);
      } catch (error) {
        __privateSet(this, _lastError, error instanceof ApiError ? error.code : "101");
        __privateSet(this, _lastDiagnostic, error instanceof Error ? error.message : String(error));
        if (error instanceof ApiError && error.warning) effects.warnings.push(error.warning);
      }
      return __privateMethod(this, _Calls_instances, record_fn).call(this, name, args, returned, effects);
    }
    // The three error functions report the last error without changing it.
    lastError(name) {
      return __privateMethod(this, _Calls_instances, record_fn).call(this, name, [], __privateGet(this, _lastError));
    }
    errorString(name, code) {
      return __privateMethod(this, _Calls_instances, record_fn).call(this, name, [code], __privateMethod(this, _Calls_instances, errorString_fn).call(this, toText(code)));
    }
    diagnostic(name, code) {
      const key = toText(code) || __privateGet(this, _lastError);
      const text2 = key === __privateGet(this, _lastError) && __privateGet(this, _lastDiagnostic) ? __privateGet(this, _lastDiagnostic) : __privateMethod(this, _Calls_instances, errorString_fn).call(this, key);
      return __privateMethod(this, _Calls_instances, record_fn).call(this, name, [code], text2);
    }
  };
  _onCall = new WeakMap();
  _errorStrings = new WeakMap();
  _now = new WeakMap();
  _lastError = new WeakMap();
  _lastDiagnostic = new WeakMap();
  _Calls_instances = new WeakSet();
  errorString_fn = function(code) {
    return Object.prototype.hasOwnProperty.call(__privateGet(this, _errorStrings), code) ? __privateGet(this, _errorStrings)[code] : "";
  };
  record_fn = function(name, args, returned, effects = noEffects()) {
    __privateGet(this, _onCall).call(this, {
      time: __privateGet(this, _now).call(this).toISOString(),
      function: name,
      arguments: args.map(toText),
      returned,
      errorCode: __privateGet(this, _lastError),
      diagnostic: __privateGet(this, _lastDiagnostic),
      ...effects
    });
    return returned;
  };
  function toText(value) {
    try {
      return String(value);
    } catch {
      return "[object]";
    }
  }

  // ../scorm2004/src/errors.ts
  var ERROR_STRINGS2 = {
    "0": "No Error",
    "101": "General Exception",
    "102": "General Initialization Failure",
    "103": "Already Initialized",
    "104": "Content Instance Terminated",
    "111": "General Termination Failure",
    "112": "Termination Before Initialization",
    "113": "Termination After Termination",
    "122": "Retrieve Data Before Initialization",
    "123": "Retrieve Data After Termination",
    "132": "Store Data Before Initialization",
    "133": "Store Data After Termination",
    "142": "Commit Before Initialization",
    "143": "Commit After Termination",
    "201": "General Argument Error",
    "301": "General Get Failure",
    "351": "General Set Failure",
    "391": "General Commit Failure",
    "401": "Undefined Data Model Element",
    "402": "Unimplemented Data Model Element",
    "403": "Data Model Element Value Not Initialized",
    "404": "Data Model Element Is Read Only",
    "405": "Data Model Element Is Write Only",
    "406": "Data Model Element Type Mismatch",
    "407": "Data Model Element Value Out Of Range",
    "408": "Data Model Dependency Not Established"
  };
  var ScormError2 = class extends ApiError {
  };

  // ../scorm2004/src/api.ts
  function createScorm2004Api(options) {
    const { model, behavior } = options;
    const calls = new Calls(options.onCall, ERROR_STRINGS2, options.now);
    const lenient = behavior.callOrder === "lenient";
    let state = "not initialized";
    const requireRunning = (before, after) => {
      if (state === "running" || lenient) return;
      if (state === "terminated") throw new ScormError2(after, "The course already called Terminate.");
      throw new ScormError2(before, "The course has not called Initialize yet.");
    };
    const requireEmpty = (parameter) => {
      if (parameter === "") return;
      throw new ScormError2("201", 'The parameter must be an empty string ("").');
    };
    const warnAboutLostPlace = ({ warnings }) => {
      const kept = ["cmi.location", "cmi.suspend_data"].filter((name) => model.peek(name));
      const suspends = model.peek("cmi.exit") === "suspend" || model.peek("adl.nav.request") === "suspendAll";
      if (suspends || kept.length === 0 || model.peek("cmi.completion_status") === "completed") return;
      const message = `The course set ${kept.join(" and ")} but not cmi.exit to "suspend", so the learner's next visit starts from the beginning.`;
      warnings.push({ code: "data-not-resumed", message });
    };
    return {
      version: "1.0",
      Initialize: (parameter) => calls.run("Initialize", [parameter], "false", () => {
        requireEmpty(parameter);
        if (state === "running" && !lenient) throw new ScormError2("103", "The course already called Initialize.");
        if (state === "terminated" && !lenient) throw new ScormError2("104", "The course cannot start again after Terminate.");
        state = "running";
        return "true";
      }),
      Terminate: (parameter) => {
        const returned = calls.run("Terminate", [parameter], "false", (effects) => {
          requireRunning("112", "113");
          requireEmpty(parameter);
          effects.warnings.push(...model.overruled());
          warnAboutLostPlace(effects);
          state = "terminated";
          return "true";
        });
        if (returned === "true") options.onTerminated?.();
        return returned;
      },
      GetValue: (element) => calls.run("GetValue", [element], "", () => {
        requireRunning("122", "123");
        return model.get(elementName(element, "301"));
      }),
      SetValue: (element, value) => calls.run("SetValue", [element, value], "false", (effects) => {
        requireRunning("132", "133");
        const name = elementName(element, "351");
        if (value === void 0 || value === null) throw new ScormError2("406", `The course sent no value for ${name}.`);
        Object.assign(effects, model.set(name, String(value)));
        return "true";
      }),
      Commit: (parameter) => calls.run("Commit", [parameter], "false", () => {
        requireRunning("142", "143");
        requireEmpty(parameter);
        return "true";
      }),
      GetLastError: () => calls.lastError("GetLastError"),
      GetErrorString: (code) => calls.errorString("GetErrorString", code),
      GetDiagnostic: (code) => calls.diagnostic("GetDiagnostic", code)
    };
  }
  function elementName(element, error) {
    if (typeof element === "string" && element !== "") return element;
    throw new ScormError2(error, "The course sent no element name.");
  }

  // src/behavior.ts
  function isUnsupported({ unsupported }, pattern) {
    return unsupported.some((name) => pattern === name || pattern.startsWith(`${name}.`));
  }
  function isIgnored({ ignoredChanges }, pattern, from, to) {
    const covers = (values, value) => values.length === 0 || values.includes(value);
    return ignoredChanges.some(
      (change) => change.element === pattern && covers(change.from, from) && covers(change.to, to)
    );
  }
  function lengthOf({ lengthIn }, text2) {
    return lengthIn === "bytes" ? new TextEncoder().encode(text2).length : text2.length;
  }
  function cut(behavior, text2, max) {
    let kept = "";
    let length = 0;
    for (const character of text2) {
      length += lengthOf(behavior, character);
      if (length > max) break;
      kept += character;
    }
    return kept;
  }

  // src/limits.ts
  function limitLength(behavior, name, value, { max, standard }) {
    const length = lengthOf(behavior, value);
    if (length > max) {
      const limit = standard ? `The ${standard} limit is` : "This LMS's limit is";
      const problem2 = `${name} is ${length} ${behavior.lengthIn}. ${limit} ${max}`;
      if (behavior.overLimit === "reject") return { stored: value, warnings: [], refused: `${problem2}, so the LMS refused it.` };
      const cutOff = behavior.overLimit === "truncate";
      const message = cutOff ? `${problem2}, so the LMS cut off the rest without telling the course.` : `${problem2}, so a strict LMS would refuse it or cut it off.`;
      return { stored: cutOff ? cut(behavior, value, max) : value, warnings: [{ code: "value-too-long", message }] };
    }
    const near = (message) => ({ stored: value, warnings: [{ code: "value-near-limit", message }] });
    const bytes = lengthOf({ ...behavior, lengthIn: "bytes" }, value);
    if (bytes > max) {
      return near(
        `${name} is within ${max} characters but takes ${bytes} bytes, so an LMS that counts bytes would refuse it or cut it off.`
      );
    }
    if (length >= max * 0.9) {
      return near(`${name} is ${length} ${behavior.lengthIn}, close to ${standard ? `the ${standard}` : "this LMS's"} limit of ${max}.`);
    }
    return { stored: value, warnings: [] };
  }

  // ../scorm2004/src/datatypes.ts
  var REAL = /^[+-]?(\d+(\.\d*)?|\.\d+)$/;
  var when = (ok, problem2) => ok ? void 0 : problem2;
  var oneOf = (...words2) => (value) => when(words2.includes(value), `must be one of: ${words2.map((word) => `"${word}"`).join(", ")}`);
  var isReal = (value) => REAL.test(value);
  var real = (value) => when(isReal(value), "must be a decimal number such as 0.85");
  var identifier = (value) => when(
    /^\S+$/.test(value) && (!/^urn:/i.test(value) || /^urn:[a-z0-9][a-z0-9-]{1,31}:\S+$/i.test(value)),
    "must be an identifier: not blank and with no spaces"
  );
  var LANGUAGE = /^([a-z]{2,3}|[ix])(-[a-z0-9]{1,8})*$/i;
  var language = (value) => when(value === "" || LANGUAGE.test(value), 'must be a language code such as "en" or "en-US"');
  function localizedText(value) {
    const [prefix, code] = /^\{lang=([^}]*)\}/.exec(value) ?? [];
    if (prefix === void 0 || code === void 0) return { text: value };
    const text2 = value.slice(prefix.length);
    return LANGUAGE.test(code) ? { text: text2 } : { text: text2, problem: `has an unknown language code, "${code}"` };
  }
  var localized = (value) => localizedText(value).problem;
  var DURATION = /^P(?=.)(?:(\d+)Y)?(?:(\d+)M)?(?:(\d+)D)?(?:T(?=.)(?:(\d+)H)?(?:(\d+)M)?(?:(\d+(?:\.\d{1,2})?)S)?)?$/;
  var duration = (value) => when(DURATION.test(value), "must be a time span such as PT1H30M5.25S, with at most 2 decimals");
  function addDurations(first, second) {
    const parts = [first, second].map((value) => (DURATION.exec(value) ?? []).slice(1).map((part) => Number(part ?? 0)));
    const sum = (at) => (parts[0]?.[at] ?? 0) + (parts[1]?.[at] ?? 0);
    const hundredths = Math.round(((sum(3) * 60 + sum(4)) * 60 + sum(5)) * 100);
    const seconds = hundredths % 6e3 / 100;
    const minutes = Math.floor(hundredths / 6e3);
    const unit = (amount, letter) => amount > 0 ? `${amount}${letter}` : "";
    const date = unit(sum(0), "Y") + unit(sum(1), "M") + unit(sum(2), "D");
    return `P${date}T${Math.floor(minutes / 60)}H${minutes % 60}M${seconds}S`;
  }
  var TIMESTAMP = /^(\d{4})(?:-(\d{2})(?:-(\d{2})(?:T(\d{2})(?::(\d{2})(?::(\d{2})(?:\.\d{1,2})?)?)?(?:Z|[+-](\d{2})(?::(\d{2}))?)?)?)?)?$/;
  var timestamp = (value) => {
    const match = TIMESTAMP.exec(value);
    const problem2 = "must be a date and time such as 2026-01-31T09:30:00, with at most 2 decimals";
    if (!match) return problem2;
    const [year, month, day, hour, minute, second, zoneHour, zoneMinute] = match.slice(1).map((part) => part === void 0 ? void 0 : Number(part));
    if (year < 1970 || year > 2038) return "must have a year from 1970 to 2038";
    const days = new Date(Date.UTC(year, month ?? 1, 0)).getUTCDate();
    const within = (part, min, max) => part === void 0 || part >= min && part <= max;
    const ok = within(month, 1, 12) && within(day, 1, days) && [hour, zoneHour].every((part) => within(part, 0, 23)) && [minute, second, zoneMinute].every((part) => within(part, 0, 59));
    return when(ok, problem2);
  };
  var interactionResult = (value) => isReal(value) ? void 0 : oneOf("correct", "incorrect", "unanticipated", "neutral")(value);
  var each = (parts, check) => parts.map(check).find((problem2) => problem2 !== void 0);
  var list = (value) => value === "" ? [] : value.split("[,]");
  var hasRepeats = (parts) => new Set(parts).size < parts.length;
  var ids = (value, repeats) => each(list(value), identifier) ?? when(repeats || !hasRepeats(list(value)), "must not name the same answer twice");
  var pairs = (value) => each(list(value), (part) => {
    const sides = part.split("[.]");
    return sides.length === 2 ? each(sides, identifier) : 'must be pairs such as "a[.]1[,]b[.]2"';
  });
  var numberRange = (value) => {
    const ends = value.split("[:]");
    const [min, max] = ends.map((end) => end === "" ? void 0 : Number(end));
    return when(
      ends.length === 2 && ends.every((end) => end === "" || isReal(end)) && !(min > max),
      'must be a range such as "1[:]10", where either end may be left out'
    );
  };
  var steps = (value, answer) => each(list(value), (part) => {
    const sides = part.split("[.]");
    if (sides.length !== 2 || part === "[.]") return 'must be steps such as "open[.]twice", with a name, an answer or both';
    const [name = "", given = ""] = sides;
    return (name === "" ? void 0 : identifier(name)) ?? answer(given);
  });
  function withoutOptions(pattern, names) {
    let rest = pattern;
    for (; ; ) {
      const [option, name = "", value = ""] = /^\{(case_matters|order_matters)=([^}]*)\}/.exec(rest) ?? [];
      if (option === void 0) return { rest };
      if (!names.includes(name)) return { rest, problem: `must not use ${name} here` };
      if (!/^(true|false)$/.test(value)) return { rest, problem: `must have true or false for ${name}` };
      rest = rest.slice(option.length);
    }
  }
  var withOptions = (names, check) => (value) => {
    const { rest, problem: problem2 } = withoutOptions(value, names);
    return problem2 ?? check(rest);
  };
  var anything = () => void 0;
  var texts = (value) => each(list(value), localized);
  var inOrder = { pattern: (value) => ids(value, true), response: (value) => ids(value, true), distinct: true };
  var INTERACTIONS = {
    "true-false": { pattern: oneOf("true", "false"), response: oneOf("true", "false"), single: true },
    choice: { pattern: (value) => ids(value, false), response: (value) => ids(value, false), distinct: true },
    "fill-in": { pattern: withOptions(["case_matters", "order_matters"], texts), response: texts },
    "long-fill-in": { pattern: withOptions(["case_matters"], localized), response: localized },
    matching: { pattern: pairs, response: pairs },
    performance: {
      pattern: withOptions(
        ["order_matters"],
        (value) => steps(value, (answer) => answer.includes("[:]") ? numberRange(answer) : void 0)
      ),
      response: (value) => steps(value, anything)
    },
    sequencing: inOrder,
    likert: { pattern: identifier, response: identifier, single: true },
    numeric: { pattern: numberRange, response: real, single: true },
    other: { pattern: anything, response: anything, single: true }
  };

  // ../scorm2004/src/requests.ts
  function parseRequest(text2, edition, query = false) {
    const [, first, second] = (query ? /^(choice|jump)\.\{target=(.+)\}$/ : /^\{target=([^}]+)\}(choice|jump)$/).exec(text2) ?? [];
    if (first !== void 0 && second !== void 0) {
      const [type, target] = query ? [first, second] : [second, first];
      return type === "jump" && edition !== "4th" ? void 0 : { type, target };
    }
    const plain = query ? ["continue", "previous"] : ["continue", "previous", "exit", "exitAll", "abandon", "abandonAll", ...edition === "2nd" ? [] : ["suspendAll"]];
    return plain.includes(text2) ? { type: text2 } : void 0;
  }

  // ../scorm2004/src/model.ts
  var readOnly = { access: "read-only" };
  var readWrite = (check, more = {}) => ({ access: "read-write", check, ...more });
  var writeOnly = (check) => ({ access: "write-only", check });
  var id = readWrite(identifier, { maxLength: 4e3 });
  var text = (maxLength) => readWrite(localized, { maxLength });
  var completion = readWrite(oneOf("completed", "incomplete", "not attempted", "unknown"));
  var success = readWrite(oneOf("passed", "failed", "unknown"));
  var scaled = readWrite(real, { range: [-1, 1] });
  var share = readWrite(real, { range: [0, 1] });
  var level = readWrite(real, { range: [0, Number.POSITIVE_INFINITY] });
  var ELEMENTS = /* @__PURE__ */ new Map([
    ["cmi._version", readOnly],
    ["cmi.comments_from_learner.n.comment", text(4e3)],
    ["cmi.comments_from_learner.n.location", readWrite(void 0, { maxLength: 250 })],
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
    ["cmi.location", readWrite(void 0, { maxLength: 1e3 })],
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
    ["cmi.suspend_data", readWrite(void 0, { maxLength: 64e3 })],
    ["cmi.time_limit_action", readOnly],
    ["cmi.total_time", readOnly],
    ["adl.nav.request", readWrite()],
    ["adl.data.n.id", readOnly],
    ["adl.data.n.store", readWrite(void 0, { maxLength: 64e3 })]
  ]);
  var COMMENTS = "comment,location,timestamp";
  var SCORE = "scaled,raw,min,max";
  var CHILDREN = /* @__PURE__ */ new Map([
    ["cmi.comments_from_learner", COMMENTS],
    ["cmi.comments_from_lms", COMMENTS],
    [
      "cmi.interactions",
      "id,type,objectives,timestamp,correct_responses,weighting,learner_response,result,latency,description"
    ],
    ["cmi.learner_preference", "audio_level,language,delivery_speed,audio_captioning"],
    ["cmi.objectives", "id,score,success_status,completion_status,progress_measure,description"],
    ["cmi.objectives.n.score", SCORE],
    ["cmi.score", SCORE],
    ["adl.data", "id,store"]
  ]);
  var ARRAYS = /* @__PURE__ */ new Map([
    ["cmi.comments_from_learner", 250],
    ["cmi.comments_from_lms", 100],
    ["cmi.interactions", 250],
    ["cmi.interactions.n.objectives", 10],
    ["cmi.interactions.n.correct_responses", 10],
    ["cmi.objectives", 100],
    ["adl.data", Number.POSITIVE_INFINITY]
  ]);
  var NEW_OBJECTIVE = { success_status: "unknown", completion_status: "unknown" };
  var toPattern = (name) => /\.n(?=\.|$)/.test(name) ? "" : name.replace(/\.(0|[1-9]\d*)(?=\.|$)/g, ".n");
  var isGroup = (pattern) => pattern === "cmi" || pattern === "adl" || pattern === "adl.nav" || CHILDREN.has(pattern) || ARRAYS.has(pattern);
  var _reported, _values, _options, _DataModel_instances, write_fn, evaluate_fn, storeRights_fn, requestValid_fn, getKeyword_fn, count_fn, findRule_fn, checkSupport_fn, checkIndexes_fn, checkOrder_fn, interaction_fn, check_fn, checkUnique_fn, checkCount_fn, limit_fn;
  var DataModel = class {
    constructor(options) {
      __privateAdd(this, _DataModel_instances);
      /** The statuses as the course set them. */
      __privateAdd(this, _reported, /* @__PURE__ */ new Map());
      __privateAdd(this, _values);
      __privateAdd(this, _options);
      __privateSet(this, _options, options);
      __privateSet(this, _values, new Map(Object.entries(options.values)));
    }
    values() {
      return Object.fromEntries(__privateGet(this, _values));
    }
    /** Reads a value the way the LMS itself can, with no access rules. */
    peek(name) {
      return __privateGet(this, _values).get(name);
    }
    get(name) {
      if (name.startsWith("adl.nav.request_valid.")) return __privateMethod(this, _DataModel_instances, requestValid_fn).call(this, name);
      const { base, keyword } = splitKeyword(name);
      const pattern = toPattern(base);
      if (keyword) return __privateMethod(this, _DataModel_instances, getKeyword_fn).call(this, name, base, pattern, keyword);
      const rule = __privateMethod(this, _DataModel_instances, findRule_fn).call(this, name, pattern, "301");
      if (rule.access === "write-only") throw new ScormError2("405", `${name} can be set but not read.`);
      __privateMethod(this, _DataModel_instances, checkIndexes_fn).call(this, base, "301");
      if (pattern === "adl.data.n.store" && !__privateMethod(this, _DataModel_instances, storeRights_fn).call(this, name)?.read) {
        throw new ScormError2("405", `The manifest does not let this activity read ${name}.`);
      }
      if (name === "cmi._version") return "1.0";
      const value = this.peek(name);
      if (value === void 0) {
        if (name === "adl.nav.request") return "_none_";
        throw new ScormError2("403", `${name} has no value yet.`);
      }
      return value;
    }
    set(name, value) {
      const { base, keyword } = splitKeyword(name);
      const pattern = toPattern(name);
      if (name === "cmi._version" || name.startsWith("adl.nav.request_valid.")) {
        throw new ScormError2("404", `${name} is set by the LMS and cannot be changed by the course.`);
      }
      if (keyword && isGroup(toPattern(base))) throw new ScormError2("404", `${keyword} is a keyword and cannot be set.`);
      const rule = __privateMethod(this, _DataModel_instances, findRule_fn).call(this, name, pattern, "351");
      if (rule.access === "read-only") {
        throw new ScormError2("404", `${name} is set by the LMS and cannot be changed by the course.`);
      }
      if (pattern === "adl.data.n.store" && __privateMethod(this, _DataModel_instances, storeRights_fn).call(this, name)?.write === false) {
        throw new ScormError2("404", `The manifest does not let this activity change ${name}.`);
      }
      __privateMethod(this, _DataModel_instances, checkIndexes_fn).call(this, name, "351");
      __privateMethod(this, _DataModel_instances, checkOrder_fn).call(this, name, pattern);
      const problem2 = __privateMethod(this, _DataModel_instances, check_fn).call(this, rule, name, pattern)(value);
      if (problem2) throw new ScormError2("406", `${name} ${problem2}. The course sent "${value}".`);
      const { range } = rule;
      if (range && (Number(value) < range[0] || Number(value) > range[1])) {
        const limits = Number.isFinite(range[1]) ? `from ${range[0]} to ${range[1]}` : `${range[0]} or more`;
        throw new ScormError2("407", `${name} must be ${limits}. The course sent "${value}".`, "value-out-of-range");
      }
      __privateMethod(this, _DataModel_instances, checkUnique_fn).call(this, name, pattern, value);
      return __privateMethod(this, _DataModel_instances, write_fn).call(this, name, pattern, rule, value);
    }
    /**
     * Statuses that ended up different from what the course said. Only worth asking at the end, since the course may
     * report its score or progress after its status.
     */
    overruled() {
      return [...__privateGet(this, _reported)].flatMap(([status, reported]) => {
        const counts = this.peek(status);
        const harmless = counts === "unknown" && !["completed", "passed", "failed"].includes(reported);
        if (counts === reported || harmless) return [];
        const [measure, threshold] = status === "cmi.completion_status" ? ["cmi.progress_measure", "cmi.completion_threshold"] : ["cmi.score.scaled", "cmi.scaled_passing_score"];
        const message = `The course set ${status} to "${reported}", but the LMS counts it as "${counts}". The manifest sets ${threshold} to ${this.peek(threshold)}, so ${measure} decides, and the course ${this.peek(measure) === void 0 ? "never set it" : `set it to ${this.peek(measure)}`}.`;
        return [{ code: "status-overridden", message }];
      });
    }
  };
  _reported = new WeakMap();
  _values = new WeakMap();
  _options = new WeakMap();
  _DataModel_instances = new WeakSet();
  write_fn = function(name, pattern, rule, value) {
    const { behavior } = __privateGet(this, _options);
    const before = this.peek(name);
    if (isIgnored(behavior, pattern, before ?? "", value)) {
      const kept = before === void 0 ? "without a value" : `at "${before}"`;
      return { warnings: [], notes: [`The LMS answered "true" but kept ${name} ${kept}, as this profile says.`], changes: {} };
    }
    const changes = {};
    const { stored, warnings, refused } = __privateMethod(this, _DataModel_instances, limit_fn).call(this, name, pattern, rule, value);
    if (refused) throw new ScormError2("406", refused, "value-too-long");
    const notes = [];
    const entry = /^(cmi\.objectives\.\d+)\.id$/.exec(name)?.[1];
    if (entry && before === void 0) {
      for (const [child, initial] of Object.entries(NEW_OBJECTIVE)) changes[`${entry}.${child}`] = initial;
    }
    if (before === void 0) warnings.push(...__privateMethod(this, _DataModel_instances, checkCount_fn).call(this, name));
    changes[name] = stored;
    for (const [changed, to] of Object.entries(changes)) __privateGet(this, _values).set(changed, to);
    if (name === "cmi.completion_status" || name === "cmi.success_status") __privateGet(this, _reported).set(name, value);
    __privateMethod(this, _DataModel_instances, evaluate_fn).call(this, name, { notes, changes });
    return { warnings, notes, changes };
  };
  /** Lets progress and the score decide the statuses, where the manifest has a threshold for them. */
  evaluate_fn = function(name, { notes, changes }) {
    const decide = (status, threshold, measure, reached, missed) => {
      if (name !== status && name !== measure) return;
      const limit = this.peek(threshold);
      if (limit === void 0) return;
      const reading = this.peek(measure);
      const wanted = reading === void 0 ? "unknown" : Number(reading) >= Number(limit) ? reached : missed;
      const current = this.peek(status);
      if (current === wanted) return;
      __privateGet(this, _values).set(status, wanted);
      changes[status] = wanted;
      const reason = reading === void 0 ? `the manifest sets ${threshold} and the course has not set ${measure}` : `${measure} is ${reading} and ${threshold} is ${limit}`;
      notes.push(`The LMS set ${status} to "${wanted}" because ${reason}.`);
    };
    decide("cmi.completion_status", "cmi.completion_threshold", "cmi.progress_measure", "completed", "incomplete");
    if (__privateGet(this, _options).behavior.scoreDecidesStatus) {
      decide("cmi.success_status", "cmi.scaled_passing_score", "cmi.score.scaled", "passed", "failed");
    }
  };
  storeRights_fn = function(name) {
    return __privateGet(this, _options).sharedData?.[Number(name.split(".")[2])];
  };
  requestValid_fn = function(name) {
    const request = parseRequest(name.slice("adl.nav.request_valid.".length), __privateGet(this, _options).edition, true);
    if (!request) throw unknownElement(name);
    const allowed = __privateGet(this, _options).allows?.(request);
    return allowed === void 0 ? "unknown" : String(allowed);
  };
  getKeyword_fn = function(name, base, pattern, keyword) {
    if (!isGroup(pattern)) {
      if (keyword === "_version" || !ELEMENTS.has(pattern)) throw unknownElement(name);
      throw new ScormError2("301", keyword === "_children" ? `${base} has no child elements.` : `${base} is not an array.`);
    }
    __privateMethod(this, _DataModel_instances, checkSupport_fn).call(this, name, pattern);
    __privateMethod(this, _DataModel_instances, checkIndexes_fn).call(this, base, "301");
    if (keyword === "_children") {
      const children = CHILDREN.get(pattern);
      if (children === void 0) throw new ScormError2("301", `${base} does not answer _children.`);
      const supported = (child) => !isUnsupported(__privateGet(this, _options).behavior, `${pattern}.${child}`);
      return children.split(",").filter(supported).join(",");
    }
    if (!ARRAYS.has(pattern)) throw new ScormError2("301", `${base} is not an array.`);
    return String(__privateMethod(this, _DataModel_instances, count_fn).call(this, base));
  };
  count_fn = function(array) {
    const prefix = `${array}.`;
    let count = 0;
    for (const name of __privateGet(this, _values).keys()) {
      if (!name.startsWith(prefix)) continue;
      const index = Number.parseInt(name.slice(prefix.length), 10);
      if (index >= count) count = index + 1;
    }
    return count;
  };
  findRule_fn = function(name, pattern, groupError) {
    const rule = ELEMENTS.get(pattern);
    if (!rule && isGroup(pattern)) {
      throw new ScormError2(groupError, `${name} is a group of elements and has no value of its own.`);
    }
    if (!rule) throw unknownElement(name);
    __privateMethod(this, _DataModel_instances, checkSupport_fn).call(this, name, pattern);
    return rule;
  };
  checkSupport_fn = function(name, pattern) {
    if (pattern.startsWith("adl.data") && __privateGet(this, _options).edition !== "4th") {
      throw new ScormError2("401", `${name} came with the 4th edition. This course says it uses the ${__privateGet(this, _options).edition} edition.`);
    }
    if (isUnsupported(__privateGet(this, _options).behavior, pattern)) throw new ScormError2("402", `This LMS does not support ${name}.`);
  };
  /** A set may use the next free index. Anything beyond that would leave a gap. */
  checkIndexes_fn = function(name, error) {
    const parts = name.split(".");
    parts.forEach((part, position) => {
      if (!/^\d+$/.test(part)) return;
      const array = parts.slice(0, position).join(".");
      const count = __privateMethod(this, _DataModel_instances, count_fn).call(this, array);
      if (Number(part) < count || error === "351" && Number(part) === count && array !== "adl.data") return;
      throw new ScormError2(
        error,
        error === "351" ? `${array} has ${count} entries, so the next index is ${count}, not ${part}.` : `${array} has ${count} entries, so index ${part} does not exist.`
      );
    });
  };
  /** Some elements can only be set once another says what they belong to. */
  checkOrder_fn = function(name, pattern) {
    const [, entry, rest] = /^(cmi\.(?:objectives|interactions)\.\d+)\.(.+)$/.exec(name) ?? [];
    if (!entry || rest === "id") return;
    const need = (element) => {
      if (this.peek(element) === void 0) {
        throw new ScormError2("408", `${name} can be set only after ${element}.`);
      }
    };
    need(`${entry}.id`);
    if (/\.(pattern|learner_response)$/.test(pattern)) need(`${entry}.type`);
  };
  interaction_fn = function(name) {
    return INTERACTIONS[this.peek(`${name.split(".").slice(0, 3).join(".")}.type`) ?? ""];
  };
  check_fn = function(rule, name, pattern) {
    const passes = () => void 0;
    if (pattern.endsWith(".pattern")) return __privateMethod(this, _DataModel_instances, interaction_fn).call(this, name)?.pattern ?? passes;
    if (pattern.endsWith(".learner_response")) return __privateMethod(this, _DataModel_instances, interaction_fn).call(this, name)?.response ?? passes;
    if (pattern === "adl.nav.request") {
      return (value) => value === "_none_" || parseRequest(value, __privateGet(this, _options).edition) ? void 0 : 'must be a navigation request such as "continue", "exitAll" or "{target=ITEM-2}choice"';
    }
    return rule.check ?? passes;
  };
  checkUnique_fn = function(name, pattern, value) {
    const siblings = (array2, child) => Array.from({ length: __privateMethod(this, _DataModel_instances, count_fn).call(this, array2) }, (_, index) => `${array2}.${index}.${child}`).filter((other) => other !== name);
    const array = name.split(".").slice(0, -2).join(".");
    if (pattern === "cmi.objectives.n.id" || pattern === "cmi.interactions.n.objectives.n.id") {
      const before = this.peek(name);
      if (pattern === "cmi.objectives.n.id" && before !== void 0 && before !== value) {
        throw new ScormError2("351", `${name} is already "${before}" and cannot be changed.`);
      }
      if (siblings(array, "id").some((other) => this.peek(other) === value)) {
        throw new ScormError2("351", `Another entry in ${array} already has the identifier "${value}".`);
      }
    }
    if (pattern.endsWith(".pattern")) {
      const type = __privateMethod(this, _DataModel_instances, interaction_fn).call(this, name);
      const others = siblings(array, "pattern");
      if (type?.single && others.length > 0) {
        throw new ScormError2("351", "This type of interaction can have only one correct response.");
      }
      if (type?.distinct && others.some((other) => this.peek(other) === value)) {
        throw new ScormError2("351", `Another entry in ${array} already has this pattern.`);
      }
    }
  };
  checkCount_fn = function(name) {
    const parts = name.split(".");
    const at = parts.map((part) => /^\d+$/.test(part)).lastIndexOf(true);
    if (at < 0) return [];
    const array = parts.slice(0, at).join(".");
    const most = ARRAYS.get(toPattern(array)) ?? Number.POSITIVE_INFINITY;
    if (Number(parts[at]) !== most || __privateMethod(this, _DataModel_instances, count_fn).call(this, array) > most) return [];
    const message = `${array} has more than ${most} entries, which is as many as the standard makes an LMS keep.`;
    return [{ code: "value-too-long", message }];
  };
  limit_fn = function(name, pattern, rule, value) {
    const { behavior, edition } = __privateGet(this, _options);
    const standardMax = pattern === "cmi.suspend_data" && edition === "2nd" ? 4e3 : rule.maxLength;
    const max = behavior.limits[pattern] ?? standardMax;
    if (max === void 0) return { stored: value, warnings: [], refused: void 0 };
    const standard = max === standardMax ? `SCORM 2004 ${edition} edition` : void 0;
    const { text: text2 } = rule.check === localized ? localizedText(value) : { text: value };
    const { stored, warnings, refused } = limitLength(behavior, name, text2, { max, standard });
    return { stored: value.slice(0, value.length - text2.length) + stored, warnings, refused };
  };
  function splitKeyword(name) {
    const dot = name.lastIndexOf(".");
    const last = name.slice(dot + 1);
    return dot > 0 && name !== "cmi._version" && ["_children", "_count", "_version"].includes(last) ? { base: name.slice(0, dot), keyword: last } : { base: name };
  }
  function unknownElement(name) {
    return new ScormError2("401", `${name} is not in the SCORM 2004 data model. Names are case-sensitive.`);
  }

  // ../scorm2004/src/sequencing.ts
  var Refusal = class extends Error {
  };
  var quote = (activity) => `"${activity.title || activity.id}"`;
  var _tracking, _edition, _assumeDone, _Sequencer_instances, current_get, current_set, requireCurrent_fn, parentOf_fn, isActive_fn, checkNavigation_fn, checkChoice_fn, checkChoiceExit_fn, below_fn, terminate_fn, abandon_fn, exit_fn, exitAll_fn, suspendAll_fn, applyExitRules_fn, endAttempt_fn, assume_fn, endDescendants_fn, endSession_fn, sequence_fn, flow_fn, walkOff_fn, traverse_fn, consider_fn, checkActivity_fn, choose_fn, checkPassage_fn, checkWayIn_fn, checkConstraint_fn, deliver_fn;
  var Sequencer = class {
    /**
     * With `assumeDone`, as the standard has it, a lesson that ends without
     * saying otherwise counts as completed and satisfied.
     */
    constructor(tracking, edition, assumeDone = true) {
      __privateAdd(this, _Sequencer_instances);
      __privateAdd(this, _tracking);
      __privateAdd(this, _edition);
      __privateAdd(this, _assumeDone);
      /** What the course's rules did, in order, for the log. */
      this.notes = [];
      __privateSet(this, _tracking, tracking);
      __privateSet(this, _edition, edition);
      __privateSet(this, _assumeDone, assumeDone);
    }
    /** Overall sequencing process, OP.1. */
    process(request) {
      try {
        const target = __privateMethod(this, _Sequencer_instances, checkNavigation_fn).call(this, request);
        const next = __privateMethod(this, _Sequencer_instances, terminate_fn).call(this, request);
        const found = __privateMethod(this, _Sequencer_instances, sequence_fn).call(this, next, target);
        if (found === "end") {
          __privateMethod(this, _Sequencer_instances, endSession_fn).call(this);
          return { delivered: null, ended: true, refused: null };
        }
        if (!found) return { delivered: null, ended: false, refused: null };
        __privateMethod(this, _Sequencer_instances, deliver_fn).call(this, found);
        return { delivered: found, ended: false, refused: null };
      } catch (error) {
        if (error instanceof Refusal) return { delivered: null, ended: false, refused: error.message };
        throw error;
      }
    }
  };
  _tracking = new WeakMap();
  _edition = new WeakMap();
  _assumeDone = new WeakMap();
  _Sequencer_instances = new WeakSet();
  current_get = function() {
    return __privateGet(this, _tracking).find(__privateGet(this, _tracking).state.current);
  };
  current_set = function(activity) {
    __privateGet(this, _tracking).state.current = activity?.id ?? null;
  };
  requireCurrent_fn = function() {
    const current = __privateGet(this, _Sequencer_instances, current_get);
    if (!current) throw new Refusal("No lesson is open.");
    return current;
  };
  parentOf_fn = function(activity) {
    const parent = __privateGet(this, _tracking).parent(activity);
    if (!parent) throw new Refusal("The whole course has no lesson before or after it.");
    return parent;
  };
  isActive_fn = function(activity) {
    return __privateGet(this, _tracking).progress(activity).active;
  };
  // --- Navigation request process, NB.2.1 --------------------------------------
  /** Refuses a request that makes no sense now, before anything changes. Returns the target, if it has one. */
  checkNavigation_fn = function({ type, target: id2 }) {
    const { state } = __privateGet(this, _tracking);
    if (type === "start" || type === "resumeAll") {
      if (state.current !== null) throw new Refusal("The course is already open.");
      if (type === "resumeAll" && state.suspended === null) throw new Refusal("The course was not suspended.");
      return void 0;
    }
    if (type === "choice" || type === "jump") {
      const target = __privateGet(this, _tracking).find(id2);
      if (!target) throw new Refusal(`The course has no item "${id2}".`);
      if (type === "choice") __privateMethod(this, _Sequencer_instances, checkChoice_fn).call(this, target);
      else __privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this);
      return target;
    }
    const current = __privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this);
    if (type === "continue" || type === "previous") {
      const parent = __privateMethod(this, _Sequencer_instances, parentOf_fn).call(this, current);
      if (!parent.sequencing.flow) {
        throw new Refusal(`${quote(parent)} does not have flow turned on, so learners can't use Continue or Previous in it.`);
      }
      if (type === "previous" && parent.sequencing.forwardOnly) {
        throw new Refusal(`${quote(parent)} only lets learners go forward.`);
      }
    }
    if ((type === "exit" || type === "abandon") && !__privateMethod(this, _Sequencer_instances, isActive_fn).call(this, current)) throw new Refusal("This lesson has already ended.");
    return void 0;
  };
  checkChoice_fn = function(target) {
    const parent = __privateGet(this, _tracking).parent(target);
    if (parent && !parent.sequencing.choice) {
      throw new Refusal(`${quote(parent)} does not have choice turned on, so learners can't choose ${quote(target)}.`);
    }
    const current = __privateGet(this, _Sequencer_instances, current_get);
    if (!current || __privateGet(this, _tracking).parent(current) === parent) return;
    const ancestor = __privateGet(this, _tracking).commonAncestor(current, target);
    for (const activity of __privateMethod(this, _Sequencer_instances, below_fn).call(this, current, ancestor)) __privateMethod(this, _Sequencer_instances, checkChoiceExit_fn).call(this, activity);
  };
  checkChoiceExit_fn = function(activity) {
    if (__privateMethod(this, _Sequencer_instances, isActive_fn).call(this, activity) && !activity.sequencing.choiceExit) {
      throw new Refusal(`${quote(activity)} has choice exit turned off, so learners can't choose a lesson outside it.`);
    }
  };
  /** From the activity up to the ancestor, without the ancestor. */
  below_fn = function(activity, ancestor) {
    const path = __privateGet(this, _tracking).path(activity);
    return path.slice(0, path.indexOf(ancestor));
  };
  // --- Termination request process, TB.2.3 --------------------------------------
  /** Ends what the request ends, and returns the sequencing request that follows. */
  terminate_fn = function({ type }) {
    switch (type) {
      case "start":
      case "resumeAll":
        return type;
      case "exitAll":
        return __privateMethod(this, _Sequencer_instances, exitAll_fn).call(this, "exit");
      case "suspendAll":
        return __privateMethod(this, _Sequencer_instances, suspendAll_fn).call(this);
      case "abandon":
        __privateMethod(this, _Sequencer_instances, abandon_fn).call(this, __privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this));
        return "exit";
      case "abandonAll":
        for (const activity of __privateGet(this, _tracking).path(__privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this))) __privateMethod(this, _Sequencer_instances, abandon_fn).call(this, activity);
        __privateSet(this, _Sequencer_instances, __privateGet(this, _tracking).root, current_set);
        return "exit";
      default: {
        const current = __privateGet(this, _Sequencer_instances, current_get);
        return current && __privateMethod(this, _Sequencer_instances, isActive_fn).call(this, current) ? __privateMethod(this, _Sequencer_instances, exit_fn).call(this, type) : type;
      }
    }
  };
  abandon_fn = function(activity) {
    Object.assign(__privateGet(this, _tracking).progress(activity), { active: false, suspended: false, values: null });
  };
  exit_fn = function(pending) {
    __privateMethod(this, _Sequencer_instances, endAttempt_fn).call(this, __privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this));
    __privateMethod(this, _Sequencer_instances, applyExitRules_fn).call(this);
    for (; ; ) {
      const current = __privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this);
      const { root } = __privateGet(this, _tracking);
      const suspended = __privateGet(this, _tracking).progress(current).suspended;
      const action = suspended ? void 0 : __privateGet(this, _tracking).action(current, current.sequencing.postRules);
      if (action) this.notes.push(`After ${quote(current)}, a rule of the course asked for "${action}".`);
      switch (action) {
        case "exitAll":
          return __privateMethod(this, _Sequencer_instances, exitAll_fn).call(this, "exit");
        case "retryAll":
          return __privateMethod(this, _Sequencer_instances, exitAll_fn).call(this, "retry");
        case "exitParent": {
          const parent = __privateMethod(this, _Sequencer_instances, parentOf_fn).call(this, current);
          __privateSet(this, _Sequencer_instances, parent, current_set);
          __privateMethod(this, _Sequencer_instances, endAttempt_fn).call(this, parent);
          continue;
        }
        case "retry":
        case "continue":
        case "previous":
          return action;
        default:
          return current === root ? "exit" : pending;
      }
    }
  };
  exitAll_fn = function(next) {
    const current = __privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this);
    if (__privateMethod(this, _Sequencer_instances, isActive_fn).call(this, current)) __privateMethod(this, _Sequencer_instances, endAttempt_fn).call(this, current);
    __privateMethod(this, _Sequencer_instances, endDescendants_fn).call(this, __privateGet(this, _tracking).root);
    __privateMethod(this, _Sequencer_instances, endAttempt_fn).call(this, __privateGet(this, _tracking).root);
    __privateSet(this, _Sequencer_instances, __privateGet(this, _tracking).root, current_set);
    return next;
  };
  suspendAll_fn = function() {
    const { state } = __privateGet(this, _tracking);
    const current = __privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this);
    const { active, suspended } = __privateGet(this, _tracking).progress(current);
    const from = active || suspended ? current : __privateMethod(this, _Sequencer_instances, parentOf_fn).call(this, current);
    __privateGet(this, _tracking).rollUp();
    state.suspended = from.id;
    for (const activity of __privateGet(this, _tracking).path(from)) {
      Object.assign(__privateGet(this, _tracking).progress(activity), { active: false, suspended: true });
    }
    __privateSet(this, _Sequencer_instances, __privateGet(this, _tracking).root, current_set);
    return "exit";
  };
  /** Sequencing exit action rules subprocess, TB.2.1. */
  applyExitRules_fn = function() {
    const path = __privateGet(this, _tracking).path(__privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this)).slice(1).reverse();
    const leaving = path.find((activity) => __privateGet(this, _tracking).action(activity, activity.sequencing.exitRules));
    if (!leaving) return;
    this.notes.push(`A rule of the course ended ${quote(leaving)}.`);
    __privateMethod(this, _Sequencer_instances, endDescendants_fn).call(this, leaving);
    __privateMethod(this, _Sequencer_instances, endAttempt_fn).call(this, leaving);
    __privateSet(this, _Sequencer_instances, leaving, current_set);
  };
  /** End attempt process, UP.4. The course's own data is already recorded. */
  endAttempt_fn = function(activity) {
    const progress = __privateGet(this, _tracking).progress(activity);
    if (activity.children.length > 0) {
      progress.suspended = activity.children.some((child) => __privateGet(this, _tracking).progress(child).suspended);
    } else if (progress.active && !progress.suspended) {
      __privateMethod(this, _Sequencer_instances, assume_fn).call(this, activity);
    }
    progress.active = false;
    __privateGet(this, _tracking).rollUp();
  };
  assume_fn = function(activity) {
    const { tracked, completionSetByContent, objectiveSetByContent } = activity.sequencing;
    if (!__privateGet(this, _assumeDone) || !tracked) return;
    const known = __privateGet(this, _tracking).progress(activity).objectives[0];
    if (!completionSetByContent && known.completion === null) __privateGet(this, _tracking).set(activity, { completion: true });
    if (!objectiveSetByContent && known.satisfied === null) __privateGet(this, _tracking).set(activity, { satisfied: true });
  };
  /** Terminate descendent attempts process, UP.3. */
  endDescendants_fn = function(activity) {
    const current = __privateGet(this, _Sequencer_instances, current_get);
    if (!current || current === activity) return;
    const ancestor = __privateGet(this, _tracking).commonAncestor(current, activity);
    for (const step of __privateMethod(this, _Sequencer_instances, below_fn).call(this, current, ancestor).slice(1)) __privateMethod(this, _Sequencer_instances, endAttempt_fn).call(this, step);
  };
  endSession_fn = function() {
    __privateSet(this, _Sequencer_instances, void 0, current_set);
  };
  // --- Sequencing request process, SB.2.12 -----------------------------------------
  sequence_fn = function(next, target) {
    const { root, state } = __privateGet(this, _tracking);
    switch (next) {
      case "start":
        return root.children.length === 0 ? root : __privateMethod(this, _Sequencer_instances, flow_fn).call(this, root, "forward", true);
      case "resumeAll":
        return __privateGet(this, _tracking).find(state.suspended);
      case "continue":
      case "previous": {
        const current = __privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this);
        if (!__privateMethod(this, _Sequencer_instances, parentOf_fn).call(this, current).sequencing.flow) {
          throw new Refusal(`${quote(__privateMethod(this, _Sequencer_instances, parentOf_fn).call(this, current))} does not have flow turned on.`);
        }
        return __privateMethod(this, _Sequencer_instances, flow_fn).call(this, current, next === "continue" ? "forward" : "backward", false);
      }
      case "retry": {
        const current = __privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this);
        const { active, suspended } = __privateGet(this, _tracking).progress(current);
        if (active || suspended) throw new Refusal(`${quote(current)} can't be tried again before it has ended.`);
        return current.children.length === 0 ? current : __privateMethod(this, _Sequencer_instances, flow_fn).call(this, current, "forward", true);
      }
      case "exit":
        return __privateMethod(this, _Sequencer_instances, requireCurrent_fn).call(this) === root ? "end" : void 0;
      case "jump":
        return target;
      case "choice":
        return __privateMethod(this, _Sequencer_instances, choose_fn).call(this, target);
    }
  };
  /** Flow subprocess, SB.2.3: the first activity to deliver in a direction. */
  flow_fn = function(from, direction, considerChildren) {
    const step = __privateMethod(this, _Sequencer_instances, traverse_fn).call(this, from, direction, void 0, considerChildren);
    return step === "end" ? __privateMethod(this, _Sequencer_instances, walkOff_fn).call(this) : __privateMethod(this, _Sequencer_instances, consider_fn).call(this, step.activity, step.direction, void 0);
  };
  walkOff_fn = function() {
    if (__privateGet(this, _edition) === "2nd") throw new Refusal("There is no lesson after this one.");
    __privateMethod(this, _Sequencer_instances, endDescendants_fn).call(this, __privateGet(this, _tracking).root);
    __privateMethod(this, _Sequencer_instances, endAttempt_fn).call(this, __privateGet(this, _tracking).root);
    this.notes.push("The learner went past the last lesson, which ends the course.");
    return "end";
  };
  /** Flow tree traversal subprocess, SB.2.1. */
  traverse_fn = function(activity, wanted, previous, considerChildren) {
    let direction = wanted;
    let reversed = false;
    const parent = __privateGet(this, _tracking).parent(activity);
    const siblings = parent ? __privateGet(this, _tracking).children(parent) : [];
    if (previous === "backward" && siblings.at(-1) === activity) {
      direction = "backward";
      activity = siblings[0];
      reversed = true;
    }
    const children = __privateGet(this, _tracking).children(activity);
    if (activity.children.length > 0 && considerChildren) {
      if (children.length === 0) throw new Refusal(`${quote(activity)} has no lesson to open.`);
      if (direction === "forward") return { activity: children[0], direction };
      return activity.sequencing.forwardOnly ? { activity: children[0], direction: "forward" } : { activity: children.at(-1), direction };
    }
    if (!parent) {
      if (direction === "forward") return "end";
      throw new Refusal("There is no lesson before this one.");
    }
    if (direction === "backward" && !reversed && parent.sequencing.forwardOnly) {
      throw new Refusal(`${quote(parent)} only lets learners go forward.`);
    }
    const sibling = siblings[siblings.indexOf(activity) + (direction === "forward" ? 1 : -1)];
    return sibling ? { activity: sibling, direction } : __privateMethod(this, _Sequencer_instances, traverse_fn).call(this, parent, direction, void 0, false);
  };
  /** Flow activity traversal subprocess, SB.2.2. */
  consider_fn = function(activity, direction, previous) {
    const parent = __privateGet(this, _tracking).parent(activity);
    if (parent && !parent.sequencing.flow) {
      throw new Refusal(`${quote(parent)} does not have flow turned on, so the LMS can't pick a lesson in it. The learner has to choose one.`);
    }
    if (__privateGet(this, _tracking).action(activity, activity.sequencing.preRules, "skip")) {
      this.notes.push(`A rule of the course skipped ${quote(activity)}.`);
      const step2 = __privateMethod(this, _Sequencer_instances, traverse_fn).call(this, activity, direction, previous, false);
      if (step2 === "end") return __privateMethod(this, _Sequencer_instances, walkOff_fn).call(this);
      const turnedBack = previous === "backward" && step2.direction === "backward";
      return __privateMethod(this, _Sequencer_instances, consider_fn).call(this, step2.activity, step2.direction, turnedBack ? void 0 : previous);
    }
    __privateMethod(this, _Sequencer_instances, checkActivity_fn).call(this, activity);
    if (activity.children.length === 0) return activity;
    const step = __privateMethod(this, _Sequencer_instances, traverse_fn).call(this, activity, direction, void 0, true);
    if (step === "end") return __privateMethod(this, _Sequencer_instances, walkOff_fn).call(this);
    const turned = direction === "backward" && step.direction === "forward";
    return __privateMethod(this, _Sequencer_instances, consider_fn).call(this, step.activity, step.direction, turned ? "backward" : void 0);
  };
  /** Check activity process, UP.5. */
  checkActivity_fn = function(activity) {
    if (__privateGet(this, _tracking).action(activity, activity.sequencing.preRules, "disabled")) {
      throw new Refusal(`A rule of the course has disabled ${quote(activity)}.`);
    }
    const { active, suspended } = __privateGet(this, _tracking).progress(activity);
    if (activity.sequencing.tracked && !active && !suspended && __privateGet(this, _tracking).limitReached(activity)) {
      const limit = activity.sequencing.attemptLimit;
      throw new Refusal(`${quote(activity)} allows ${limit === 1 ? "1 attempt" : `${limit} attempts`}, and the learner has used them.`);
    }
  };
  /** Choice sequencing request process, SB.2.9. */
  choose_fn = function(target) {
    const tracking = __privateGet(this, _tracking);
    if (!tracking.isAvailable(target)) throw new Refusal(`The learner does not get ${quote(target)} in this attempt.`);
    for (const activity of tracking.path(target)) {
      if (tracking.action(activity, activity.sequencing.preRules, "hiddenFromChoice")) {
        throw new Refusal(`A rule of the course hides ${quote(activity)} from choice.`);
      }
    }
    __privateMethod(this, _Sequencer_instances, checkChoice_fn).call(this, target);
    const current = __privateGet(this, _Sequencer_instances, current_get);
    const ancestor = current ? tracking.commonAncestor(current, target) : tracking.root;
    const down = __privateMethod(this, _Sequencer_instances, below_fn).call(this, target, ancestor).slice(1).reverse();
    if (current && current !== target && tracking.parent(current) === tracking.parent(target)) {
      const siblings = tracking.children(__privateMethod(this, _Sequencer_instances, parentOf_fn).call(this, target));
      const [from, to] = [siblings.indexOf(current), siblings.indexOf(target)];
      const between = from < to ? siblings.slice(from, to) : siblings.slice(to + 1, from + 1);
      for (const activity of between) __privateMethod(this, _Sequencer_instances, checkPassage_fn).call(this, activity, from < to ? "forward" : "backward");
    } else if (!current || current === ancestor) {
      if (target !== ancestor) __privateMethod(this, _Sequencer_instances, checkPassage_fn).call(this, ancestor, "forward");
      __privateMethod(this, _Sequencer_instances, checkWayIn_fn).call(this, down, true);
    } else if (target !== ancestor) {
      const up = __privateMethod(this, _Sequencer_instances, below_fn).call(this, current, ancestor);
      for (const activity of up) __privateMethod(this, _Sequencer_instances, checkChoiceExit_fn).call(this, activity);
      const order = tracking.all();
      const forward = order.indexOf(target) > order.indexOf(current);
      const constrained = up.find(({ sequencing }) => sequencing.constrainChoice);
      if (constrained) __privateMethod(this, _Sequencer_instances, checkConstraint_fn).call(this, constrained, target, forward);
      if (forward) __privateMethod(this, _Sequencer_instances, checkPassage_fn).call(this, ancestor, "forward");
      __privateMethod(this, _Sequencer_instances, checkWayIn_fn).call(this, down, forward);
    }
    if (target.children.length === 0) return target;
    try {
      return __privateMethod(this, _Sequencer_instances, flow_fn).call(this, target, "forward", true);
    } catch (error) {
      __privateMethod(this, _Sequencer_instances, endDescendants_fn).call(this, ancestor);
      __privateMethod(this, _Sequencer_instances, endAttempt_fn).call(this, ancestor);
      __privateSet(this, _Sequencer_instances, target, current_set);
      throw error;
    }
  };
  /** Choice activity traversal subprocess, SB.2.4. Flow does not look at this kind of rule. */
  checkPassage_fn = function(activity, direction) {
    if (direction === "forward") {
      if (__privateGet(this, _tracking).action(activity, activity.sequencing.preRules, "stopForwardTraversal")) {
        throw new Refusal(`A rule of the course does not let learners choose anything after ${quote(activity)}.`);
      }
      return;
    }
    const parent = __privateMethod(this, _Sequencer_instances, parentOf_fn).call(this, activity);
    if (parent.sequencing.forwardOnly) throw new Refusal(`${quote(parent)} only lets learners go forward.`);
  };
  checkWayIn_fn = function(down, forward) {
    for (const activity of down) {
      if (forward) __privateMethod(this, _Sequencer_instances, checkPassage_fn).call(this, activity, "forward");
      if (!__privateMethod(this, _Sequencer_instances, isActive_fn).call(this, activity) && activity.sequencing.preventActivation) {
        throw new Refusal(`${quote(activity)} has prevent activation turned on, so learners can't choose a lesson inside it from outside.`);
      }
    }
  };
  /** With constrained choice, only the neighbor in the chosen direction can be chosen. */
  checkConstraint_fn = function(constrained, target, forward) {
    let from = constrained;
    let neighbor;
    for (let parent = __privateGet(this, _tracking).parent(from); parent && !neighbor; parent = __privateGet(this, _tracking).parent(from)) {
      const siblings = __privateGet(this, _tracking).children(parent);
      neighbor = siblings[siblings.indexOf(from) + (forward ? 1 : -1)];
      from = parent;
    }
    if (neighbor && __privateGet(this, _tracking).path(target).includes(neighbor)) return;
    throw new Refusal(`${quote(constrained)} has constrained choice turned on, so learners can only choose what is next to it.`);
  };
  // --- Delivery, DB.1.1 and DB.2 ------------------------------------------------------
  deliver_fn = function(activity) {
    const { state } = __privateGet(this, _tracking);
    if (activity.children.length > 0) throw new Refusal(`${quote(activity)} is a group of lessons, not a lesson.`);
    const path = __privateGet(this, _tracking).path(activity).reverse();
    for (const step of path) __privateMethod(this, _Sequencer_instances, checkActivity_fn).call(this, step);
    const suspended = __privateGet(this, _tracking).find(state.suspended);
    if (suspended && suspended !== activity) {
      for (const step of __privateMethod(this, _Sequencer_instances, below_fn).call(this, suspended, __privateGet(this, _tracking).commonAncestor(activity, suspended))) {
        __privateGet(this, _tracking).progress(step).suspended = step.children.some((child) => __privateGet(this, _tracking).progress(child).suspended);
      }
    }
    __privateMethod(this, _Sequencer_instances, endDescendants_fn).call(this, activity);
    for (const step of path) {
      const progress = __privateGet(this, _tracking).progress(step);
      if (progress.active) continue;
      if (progress.suspended) progress.suspended = false;
      else __privateGet(this, _tracking).startAttempt(step);
      progress.active = true;
    }
    state.suspended = null;
    __privateSet(this, _Sequencer_instances, activity, current_set);
  };

  // ../scorm2004/src/tracking.ts
  var FIELDS = ["satisfied", "measure", "raw", "min", "max", "completion", "progress"];
  var nothingKnown = () => ({
    satisfied: null,
    measure: null,
    raw: null,
    min: null,
    max: null,
    completion: null,
    progress: null
  });
  function combine(answers, all) {
    const decisive = !all;
    if (answers.includes(decisive)) return decisive;
    return answers.includes(null) ? null : all;
  }
  var _activities, _parents, _Tracking_instances, answer_fn, rollUpStatus_fn, rollupAnswers_fn;
  var Tracking = class {
    constructor(course, state) {
      __privateAdd(this, _Tracking_instances);
      __privateAdd(this, _activities, /* @__PURE__ */ new Map());
      __privateAdd(this, _parents, /* @__PURE__ */ new Map());
      this.root = course.root;
      const visit = (activity) => {
        __privateGet(this, _activities).set(activity.id, activity);
        for (const child of activity.children) {
          __privateGet(this, _parents).set(child, activity);
          visit(child);
        }
      };
      visit(this.root);
      this.state = state ? JSON.parse(JSON.stringify(state)) : { activities: {}, globals: {}, stores: {}, current: null, suspended: null, earlier: {} };
    }
    // --- The tree -------------------------------------------------------------
    all() {
      return [...__privateGet(this, _activities).values()];
    }
    find(id2) {
      return id2 == null ? void 0 : __privateGet(this, _activities).get(id2);
    }
    parent(activity) {
      return __privateGet(this, _parents).get(activity);
    }
    /** The children that learners get. Track always selects the first ones, in the manifest's order. */
    children({ children, sequencing }) {
      const { selectionTiming, selectCount } = sequencing;
      return selectionTiming === "never" || selectCount === null ? children : children.slice(0, selectCount);
    }
    /** From the activity up to the root, both included. */
    path(activity) {
      const path = [activity];
      for (let up = this.parent(activity); up; up = this.parent(up)) path.push(up);
      return path;
    }
    commonAncestor(first, second) {
      const others = this.path(second);
      return this.path(first).find((activity) => others.includes(activity)) ?? this.root;
    }
    /** Whether the learner can get to the activity at all, given which children are selected. */
    isAvailable(activity) {
      return this.path(activity).every((step) => {
        const parent = this.parent(step);
        return !parent || this.children(parent).includes(step);
      });
    }
    // --- What is known ----------------------------------------------------------
    progress(activity) {
      var _a, _b;
      return (_a = this.state.activities)[_b = activity.id] ?? (_a[_b] = {
        active: false,
        suspended: false,
        attempts: 0,
        objectives: activity.sequencing.objectives.map(nothingKnown),
        values: null
      });
    }
    get(activity, field, objective = 0) {
      const { satisfiedByMeasure, minMeasure, maps } = activity.sequencing.objectives[objective];
      const progress = this.progress(activity);
      if (field === "satisfied" && satisfiedByMeasure) {
        const measure = this.get(activity, "measure", objective);
        const waits = progress.active && !activity.sequencing.measureSatisfactionIfActive;
        return measure === null || waits ? null : measure >= minMeasure;
      }
      const own = progress.objectives[objective][field];
      if (own !== null) return own;
      const map = maps.find(({ target, read }) => read.includes(field) && this.state.globals[target]?.[field] != null);
      return map ? this.state.globals[map.target][field] : null;
    }
    set(activity, changes, objective = 0) {
      var _a;
      const { satisfiedByMeasure, minMeasure, maps } = activity.sequencing.objectives[objective];
      Object.assign(this.progress(activity).objectives[objective], changes);
      const shared = { ...changes };
      if (satisfiedByMeasure) {
        delete shared.satisfied;
        if (changes.measure != null) shared.satisfied = changes.measure >= minMeasure;
      }
      for (const { target, write } of maps) {
        for (const field of FIELDS) {
          const value = shared[field];
          if (write.includes(field) && value != null) Object.assign((_a = this.state.globals)[target] ?? (_a[target] = {}), { [field]: value });
        }
      }
    }
    /** Begins a new attempt, which forgets what the last one recorded. */
    startAttempt(activity) {
      const progress = this.progress(activity);
      progress.attempts += 1;
      progress.values = null;
      progress.objectives = activity.sequencing.objectives.map(nothingKnown);
      const { useCurrentAttemptObjectiveInfo, useCurrentAttemptProgressInfo } = activity.sequencing;
      const forget = (below) => {
        const { objectives } = this.progress(below);
        for (const status of objectives) {
          const { completion: completion2, progress: progress2 } = status;
          if (useCurrentAttemptObjectiveInfo) Object.assign(status, nothingKnown(), { completion: completion2, progress: progress2 });
          if (useCurrentAttemptProgressInfo) Object.assign(status, { completion: null, progress: null });
        }
        below.children.forEach(forget);
      };
      activity.children.forEach(forget);
    }
    // --- Rules --------------------------------------------------------------------
    limitReached(activity) {
      const { attemptLimit } = activity.sequencing;
      return attemptLimit !== null && this.progress(activity).attempts >= attemptLimit;
    }
    evaluate(activity, { all, conditions }) {
      const answers = conditions.map((condition) => {
        const answer = __privateMethod(this, _Tracking_instances, answer_fn).call(this, activity, condition);
        return condition.not && answer !== null ? !answer : answer;
      });
      return combine(answers, all);
    }
    /** The action of the first rule that applies, among those with one of the given actions. */
    action(activity, rules, ...actions) {
      return rules.find(
        (rule) => (actions.length === 0 || actions.includes(rule.action)) && this.evaluate(activity, rule) === true
      )?.action;
    }
    // --- Rollup ---------------------------------------------------------------------
    /** Works out every cluster's status from its children, from the bottom up. */
    rollUp(activity = this.root) {
      if (activity.children.length === 0) return;
      const children = this.children(activity);
      children.forEach((child) => this.rollUp(child));
      if (!activity.sequencing.tracked) return;
      const tracked = children.filter((child) => child.sequencing.tracked);
      const measure = average(tracked.map((child) => [this.get(child, "measure"), child.sequencing.objectiveMeasureWeight]));
      const progress = average(tracked.map((child) => [this.get(child, "progress"), child.completion.weight]));
      this.set(activity, { measure, progress });
      const satisfied = __privateMethod(this, _Tracking_instances, rollUpStatus_fn).call(this, activity, tracked, "satisfied", "notSatisfied", "satisfied", "objectiveStatusKnown");
      if (satisfied !== null && !activity.sequencing.objectives[0].satisfiedByMeasure) this.set(activity, { satisfied });
      const { byMeasure, minMeasure } = activity.completion;
      const completion2 = byMeasure ? progress === null ? null : progress >= minMeasure : __privateMethod(this, _Tracking_instances, rollUpStatus_fn).call(this, activity, tracked, "completed", "incomplete", "completed", "activityProgressKnown");
      if (completion2 !== null) this.set(activity, { completion: completion2 });
    }
  };
  _activities = new WeakMap();
  _parents = new WeakMap();
  _Tracking_instances = new WeakSet();
  answer_fn = function(activity, { condition, objective: id2, threshold }) {
    const objective = id2 === null ? 0 : activity.sequencing.objectives.findIndex((one) => one.id === id2);
    if (objective < 0) return null;
    const measure = () => this.get(activity, "measure", objective);
    const compare = (test) => {
      const value = measure();
      return value === null ? null : test(value);
    };
    switch (condition) {
      case "always":
        return true;
      case "satisfied":
        return this.get(activity, "satisfied", objective);
      case "objectiveStatusKnown":
        return this.get(activity, "satisfied", objective) !== null;
      case "objectiveMeasureKnown":
        return measure() !== null;
      case "objectiveMeasureGreaterThan":
        return compare((value) => value > threshold);
      case "objectiveMeasureLessThan":
        return compare((value) => value < threshold);
      case "completed":
        return this.get(activity, "completion");
      case "activityProgressKnown":
        return this.get(activity, "completion") !== null;
      case "attempted":
        return this.progress(activity).attempts > 0;
      case "attemptLimitExceeded":
        return this.limitReached(activity);
      default:
        return null;
    }
  };
  rollUpStatus_fn = function(activity, children, yes, no, condition, known) {
    const rules = activity.sequencing.rollupRules.filter(({ action }) => action === yes || action === no);
    if (rules.length === 0) {
      const everyChild = (wanted, action) => {
        const conditions = [{ condition: wanted, not: false, objective: null, threshold: 0 }];
        const answers = __privateMethod(this, _Tracking_instances, rollupAnswers_fn).call(this, children, action, { all: true, conditions });
        return answers.length > 0 && answers.every((answer) => answer === true);
      };
      return everyChild(condition, yes) ? true : everyChild(known, no) ? false : null;
    }
    const applies = (action) => rules.some((rule) => {
      if (rule.action !== action) return false;
      const answers = __privateMethod(this, _Tracking_instances, rollupAnswers_fn).call(this, children, action, rule);
      const count = answers.filter((answer) => answer === true).length;
      if (answers.length === 0) return false;
      switch (rule.children) {
        case "all":
          return count === answers.length;
        case "any":
          return count > 0;
        case "none":
          return answers.every((answer) => answer === false);
        case "atLeastCount":
          return count >= rule.minimumCount;
        case "atLeastPercent":
          return count / answers.length >= rule.minimumPercent;
      }
    });
    return applies(yes) ? true : applies(no) ? false : null;
  };
  rollupAnswers_fn = function(children, action, rule) {
    return children.filter((child) => {
      const { sequencing } = child;
      const { attempts, suspended } = this.progress(child);
      const [counts, consideration] = {
        satisfied: [sequencing.rollupObjectiveSatisfied, sequencing.requiredForSatisfied],
        notSatisfied: [sequencing.rollupObjectiveSatisfied, sequencing.requiredForNotSatisfied],
        completed: [sequencing.rollupProgressCompletion, sequencing.requiredForCompleted],
        incomplete: [sequencing.rollupProgressCompletion, sequencing.requiredForIncomplete]
      }[action];
      if (!counts) return false;
      if (consideration === "ifNotSuspended") return !(attempts > 0 && suspended);
      if (consideration === "ifAttempted") return attempts > 0;
      if (consideration === "ifNotSkipped") return !this.action(child, sequencing.preRules, "skip");
      return true;
    }).map((child) => this.evaluate(child, rule));
  };
  function average(parts) {
    const counted = parts.filter(([, weight]) => weight > 0);
    if (counted.every(([value]) => value === null)) return null;
    const total = counted.reduce((sum, [value, weight]) => sum + (value ?? 0) * weight, 0);
    return total / counted.reduce((sum, [, weight]) => sum + weight, 0);
  }

  // ../scorm2004/src/visit.ts
  var ASK_AGAIN = "Choose a lesson to go on.";
  var _visit, _CourseRun_instances, sequencer_fn, follow_fn, afterRefusal_fn, openLesson_fn, reopen_fn, delivery_fn, stores_fn;
  var CourseRun = class {
    constructor(visit) {
      __privateAdd(this, _CourseRun_instances);
      __privateAdd(this, _visit);
      __privateSet(this, _visit, visit);
      if (visit.startOver && visit.state) {
        const old = visit.state;
        this.tracking = new Tracking(visit.course);
        for (const [id2, { attempts }] of Object.entries(old.activities)) {
          this.tracking.state.earlier[id2] = (old.earlier[id2] ?? 0) + attempts;
        }
      } else {
        this.tracking = new Tracking(visit.course, visit.state ?? void 0);
      }
    }
    open() {
      const { previous, startOver } = __privateGet(this, _visit);
      let { request } = __privateGet(this, _visit);
      let left = startOver ? null : previous;
      if (left) {
        const leave = record(__privateGet(this, _visit), this.tracking, left, request?.type);
        if (leave && request?.type === "open") {
          __privateMethod(this, _CourseRun_instances, sequencer_fn).call(this).process(leave);
          left = null;
        } else {
          request = leave ?? request ?? { type: "open", target: left.activity };
        }
      }
      if (!request) return { delivery: null, message: ASK_AGAIN, notes: [] };
      return request.type === "open" ? __privateMethod(this, _CourseRun_instances, openLesson_fn).call(this, request.target, left) : __privateMethod(this, _CourseRun_instances, follow_fn).call(this, request, left);
    }
    /** Whether sequencing would follow a request if the open lesson ended now with these values. */
    try(request, activity, values) {
      const trial = new Tracking(__privateGet(this, _visit).course, this.tracking.state);
      if (activity !== null) record(__privateGet(this, _visit), trial, { activity, values, initialized: true, terminated: true }, request.type);
      const { delivered, refused } = __privateMethod(this, _CourseRun_instances, sequencer_fn).call(this, trial).process(request);
      return { opens: delivered !== null, refused };
    }
  };
  _visit = new WeakMap();
  _CourseRun_instances = new WeakSet();
  sequencer_fn = function(tracking = this.tracking) {
    const { edition, behavior, learner } = __privateGet(this, _visit);
    return new Sequencer(tracking, edition, behavior.completeOnTerminate && learner.mode === "normal");
  };
  follow_fn = function(request, left) {
    const sequencer = __privateMethod(this, _CourseRun_instances, sequencer_fn).call(this);
    const { delivered, ended, refused } = sequencer.process(request);
    const { notes } = sequencer;
    if (delivered) return { delivery: __privateMethod(this, _CourseRun_instances, delivery_fn).call(this, delivered), message: null, notes };
    if (refused !== null) return __privateMethod(this, _CourseRun_instances, afterRefusal_fn).call(this, refused, left, notes);
    const suspended = this.tracking.state.suspended !== null;
    const message = !ended ? `This lesson has ended. ${ASK_AGAIN}` : suspended ? "The course is suspended. Choose a lesson to come back to it." : "The course has ended. Choose a lesson to start it again.";
    return { delivery: null, message, notes };
  };
  /** Goes back to the lesson, or ends it properly if it had already said goodbye. */
  afterRefusal_fn = function(refused, left, notes) {
    const activity = this.tracking.find(left?.activity);
    if (left && activity && this.tracking.progress(activity).active) {
      if (!left.terminated || this.tracking.progress(activity).suspended) return __privateMethod(this, _CourseRun_instances, reopen_fn).call(this, activity, left, refused, notes);
      const { delivery, notes: more } = __privateMethod(this, _CourseRun_instances, follow_fn).call(this, { type: "exit" }, null);
      return { delivery, message: refused, notes: [...notes, ...more] };
    }
    return { delivery: null, message: `${refused} ${ASK_AGAIN}`, notes };
  };
  openLesson_fn = function(id2, left) {
    const { state } = this.tracking;
    const lesson = this.tracking.find(id2);
    if (!lesson) return { delivery: null, message: `The course has no lesson "${id2}".`, notes: [] };
    if (left?.activity === id2 && this.tracking.progress(lesson).active) {
      if (!left.terminated || this.tracking.progress(lesson).suspended) return __privateMethod(this, _CourseRun_instances, reopen_fn).call(this, lesson, left, null, []);
    }
    if (state.current === null && state.suspended === id2) return __privateMethod(this, _CourseRun_instances, follow_fn).call(this, { type: "resumeAll" }, left);
    const choice = { type: "choice", target: id2 };
    const { refused } = new Sequencer(new Tracking(__privateGet(this, _visit).course, state), __privateGet(this, _visit).edition).process(choice);
    if (refused === null || state.current !== null && left?.activity !== id2) return __privateMethod(this, _CourseRun_instances, follow_fn).call(this, choice, left);
    if (state.current !== null) __privateMethod(this, _CourseRun_instances, sequencer_fn).call(this).process({ type: "exitAll" });
    const resumes = state.suspended !== null;
    const { delivery, message, notes } = __privateMethod(this, _CourseRun_instances, follow_fn).call(this, { type: resumes ? "resumeAll" : "start" }, null);
    const instead = `${refused} So the course opened ${resumes ? "where the learner left it" : "at its beginning"}.`;
    return delivery?.activity === lesson ? { delivery, message, notes: [...notes, instead] } : { delivery, message: delivery ? instead : `${refused} ${message ?? ""}`.trim(), notes };
  };
  /** Opens a lesson again within the same attempt. */
  reopen_fn = function(activity, left, message, notes) {
    const progress = this.tracking.progress(activity);
    const before = left.values["cmi.entry"];
    const entry = progress.suspended ? "resume" : left.initialized ? "" : before;
    progress.suspended = false;
    return { delivery: __privateMethod(this, _CourseRun_instances, delivery_fn).call(this, activity, entry), message, notes };
  };
  delivery_fn = function(activity, entry) {
    const { attempts, values } = this.tracking.progress(activity);
    const { overrides } = __privateGet(this, _visit);
    const starts = entry ?? (values === null ? "ab-initio" : "resume");
    return {
      activity,
      attempt: attempts + (this.tracking.state.earlier[activity.id] ?? 0),
      entry: starts,
      values: {
        ...initialValues(__privateGet(this, _visit), this.tracking, activity),
        ...values,
        ...__privateMethod(this, _CourseRun_instances, stores_fn).call(this, activity),
        ...overrides?.activity === activity.id ? overrides.values : {},
        "cmi.entry": starts
      }
    };
  };
  stores_fn = function(activity) {
    const values = {};
    activity.sharedData.forEach(({ target }, index) => {
      values[`adl.data.${index}.id`] = target;
      const store = this.tracking.state.stores[target];
      if (store !== void 0) values[`adl.data.${index}.store`] = store;
    });
    return values;
  };
  function record({ edition, behavior, learner }, tracking, left, next) {
    const activity = tracking.find(left.activity);
    if (!activity || next === "abandon" || next === "abandonAll") return null;
    const progress = tracking.progress(activity);
    const values = { ...left.values };
    const take = (name) => {
      const value = values[name];
      delete values[name];
      return value;
    };
    const exit = take("cmi.exit");
    take("adl.nav.request");
    const session = take("cmi.session_time");
    if (session) values["cmi.total_time"] = addDurations(values["cmi.total_time"] ?? "PT0H0M0S", session);
    progress.suspended = exit === "suspend" || !left.initialized && values["cmi.entry"] === "resume";
    if (!progress.suspended && next !== "suspendAll" && !behavior.keepWithoutSuspend) {
      take("cmi.suspend_data");
      take("cmi.location");
    }
    progress.values = values;
    activity.sharedData.forEach(({ target, write }, index) => {
      const store = values[`adl.data.${index}.store`];
      if (write && store !== void 0) tracking.state.stores[target] = store;
    });
    if (activity.sequencing.tracked && learner.mode === "normal") track(tracking, activity, values);
    if (!left.terminated) return null;
    if (exit === "time-out") return { type: "exitAll" };
    if (exit === "logout") return { type: edition === "2nd" ? "suspendAll" : "exitAll" };
    return null;
  }
  function track(tracking, activity, values) {
    const known = (prefix) => {
      const number = (name) => values[prefix + name] === void 0 ? {} : Number(values[prefix + name]);
      const completion2 = values[`${prefix}completion_status`];
      const success2 = values[`${prefix}success_status`];
      const found = {
        measure: number("score.scaled"),
        raw: number("score.raw"),
        min: number("score.min"),
        max: number("score.max"),
        progress: number("progress_measure"),
        completion: completion2 === "completed" ? true : completion2 === "incomplete" || completion2 === "not attempted" ? false : {},
        satisfied: success2 === "passed" ? true : success2 === "failed" ? false : {}
      };
      return Object.fromEntries(Object.entries(found).filter(([, value]) => typeof value !== "object"));
    };
    for (let index = 0; values[`cmi.objectives.${index}.id`] !== void 0; index += 1) {
      const id2 = values[`cmi.objectives.${index}.id`];
      const objective = activity.sequencing.objectives.findIndex((one) => one.id === id2);
      if (objective >= 0) tracking.set(activity, known(`cmi.objectives.${index}.`), objective);
    }
    tracking.set(activity, known("cmi."));
  }
  function initialValues({ learner }, tracking, activity) {
    const { sequencing, completion: completion2 } = activity;
    const [primary] = sequencing.objectives;
    const values = {
      "cmi.completion_status": "unknown",
      "cmi.completion_threshold": completion2.byMeasure ? String(completion2.minMeasure) : null,
      "cmi.credit": learner.credit && learner.mode === "normal" ? "credit" : "no-credit",
      "cmi.launch_data": activity.dataFromLms,
      "cmi.learner_id": learner.id,
      "cmi.learner_name": learner.name,
      "cmi.learner_preference.audio_level": "1",
      "cmi.learner_preference.language": "",
      "cmi.learner_preference.delivery_speed": "1",
      "cmi.learner_preference.audio_captioning": "0",
      "cmi.max_time_allowed": sequencing.timeLimit,
      "cmi.mode": learner.mode,
      "cmi.scaled_passing_score": primary?.satisfiedByMeasure ? String(primary.minMeasure) : null,
      "cmi.success_status": "unknown",
      "cmi.time_limit_action": activity.timeLimitAction ?? "continue,no message",
      "cmi.total_time": "PT0H0M0S"
    };
    let count = 0;
    sequencing.objectives.forEach(({ id: id2 }, at) => {
      if (id2 === null) return;
      const name = `cmi.objectives.${count++}`;
      const satisfied = tracking.get(activity, "satisfied", at);
      const completed = tracking.get(activity, "completion", at);
      const number = (field) => {
        const value = tracking.get(activity, field, at);
        return value === null ? null : String(value);
      };
      values[`${name}.id`] = id2;
      values[`${name}.success_status`] = satisfied === null ? "unknown" : satisfied ? "passed" : "failed";
      values[`${name}.completion_status`] = completed === null ? "unknown" : completed ? "completed" : "incomplete";
      values[`${name}.score.scaled`] = number("measure");
      values[`${name}.score.raw`] = number("raw");
      values[`${name}.score.min`] = number("min");
      values[`${name}.score.max`] = number("max");
      values[`${name}.progress_measure`] = number("progress");
    });
    return Object.fromEntries(Object.entries(values).filter((entry) => entry[1] !== null));
  }

  // ../scorm2004/src/player.ts
  var UNSET = [
    "cmi.exit",
    "cmi.location",
    "cmi.progress_measure",
    "cmi.score.max",
    "cmi.score.min",
    "cmi.score.raw",
    "cmi.score.scaled",
    "cmi.session_time",
    "cmi.suspend_data"
  ];
  var LAST_CALLS = 2e3;
  var words = ({ type, target }) => target === void 0 ? type : `${type} ${target}`;
  function openCourse(visit, recorder, show) {
    const run = new CourseRun(visit);
    const { delivery, message, notes } = run.open();
    const asked = visit.request;
    const opened = delivery?.activity.id ?? null;
    const plain = asked === null || asked.type === "open" && asked.target === opened;
    recorder.add({
      kind: "opened",
      state: run.tracking.state,
      navigation: plain && notes.length === 0 && message === null ? null : { request: asked ? words(asked) : "reload", opened, notes: message === null ? notes : [...notes, message] },
      delivery: delivery && {
        activity: opened,
        attempt: delivery.attempt,
        asset: !delivery.activity.sco,
        entry: delivery.entry,
        values: delivery.values,
        unset: UNSET
      }
    });
    let leaving = false;
    const leave = async (request) => {
      if (leaving) return;
      leaving = true;
      recorder.add({ kind: "navigate", request });
      await recorder.delivered(LAST_CALLS);
      location.reload();
    };
    const model = delivery && new DataModel({
      edition: visit.edition,
      behavior: visit.behavior,
      values: delivery.values,
      sharedData: delivery.activity.sharedData,
      allows: (request) => attempt(request).opens
    });
    const attempt = (request) => run.try(request, opened, model?.values() ?? {});
    const say = showNavigation(visit, run, delivery?.activity ?? null, (request) => {
      const { refused } = attempt(request);
      if (refused === null) void leave(request);
      else say(refused);
    });
    say(message ?? "");
    if (model) {
      window.API_1484_11 = createScorm2004Api({
        model,
        behavior: visit.behavior,
        onCall: (record2) => recorder.call(record2),
        onTerminated: () => {
          const request = parseRequest(model.peek("adl.nav.request") ?? "", visit.edition);
          if (request) setTimeout(() => void leave(request));
        }
      });
    }
    show(delivery?.activity ?? null);
  }
  function showNavigation({ course }, { tracking }, open, go) {
    const bar = document.querySelector("nav");
    const status = document.querySelector("[role=status]");
    const current = open ?? tracking.find(tracking.state.current);
    const flows = current !== void 0 && tracking.parent(current)?.sequencing.flow === true;
    const button = (label, type, use) => {
      if (!use || open?.hideLmsUi.includes(type)) return;
      const button2 = document.createElement("button");
      button2.type = "button";
      button2.textContent = label;
      button2.addEventListener("click", () => go({ type }));
      bar.append(button2);
    };
    if (current && (course.root.children.length > 1 || course.root.children[0]?.children.length)) {
      button("Previous", "previous", flows);
      button("Continue", "continue", flows);
      button("Save and leave", "suspendAll", true);
      button("Exit course", "exitAll", true);
    }
    bar.hidden = bar.childElementCount === 0;
    return (message) => {
      status.textContent = message;
      status.classList.toggle("empty", message === "");
    };
  }

  // src/model.ts
  var DECIMAL = /^-?(\d+(\.\d*)?|\.\d+)$/;
  var oneOf2 = (...words2) => (value) => words2.includes(value) ? void 0 : `must be one of: ${words2.map((word) => `"${word}"`).join(", ")}`;
  var decimal = (value) => DECIMAL.test(value) ? void 0 : "must be a decimal number";
  var wholeNumber = (value) => /^-?\d+$/.test(value) ? void 0 : "must be a whole number";
  var timespan = (value) => /^\d{2,4}:\d{2}:\d{2}(\.\d{1,2})?$/.test(value) ? void 0 : "must look like HHHH:MM:SS.SS";
  var time = (value) => /^([01]\d|2[0-3]):[0-5]\d:[0-5]\d(\.\d{1,2})?$/.test(value) ? void 0 : "must be a time of day like HH:MM:SS.SS";
  var identifier2 = (value) => /^[\x21-\x7e]{1,255}$/.test(value) ? void 0 : "must be 1 to 255 plain characters with no spaces";
  var result = (value) => DECIMAL.test(value) ? void 0 : oneOf2("correct", "wrong", "unanticipated", "neutral")(value);
  var readOnly2 = { access: "read-only" };
  var readWrite2 = (check) => ({ access: "read-write", check });
  var writeOnly2 = (check) => ({ access: "write-only", check });
  var score = {
    access: "read-write",
    check: (value) => value === "" || DECIMAL.test(value) ? void 0 : "must be a number or blank",
    range: [0, 100]
  };
  var preference = (min, max) => ({
    access: "read-write",
    check: wholeNumber,
    range: [min, max]
  });
  var ELEMENTS2 = /* @__PURE__ */ new Map([
    ["cmi.core.student_id", readOnly2],
    ["cmi.core.student_name", readOnly2],
    ["cmi.core.lesson_location", { access: "read-write", maxLength: 255 }],
    ["cmi.core.credit", readOnly2],
    // "not attempted" is in the vocabulary, but only the LMS may set it (3.4.4).
    [
      "cmi.core.lesson_status",
      readWrite2(oneOf2("passed", "completed", "failed", "incomplete", "browsed"))
    ],
    ["cmi.core.entry", readOnly2],
    ["cmi.core.score.raw", score],
    ["cmi.core.score.min", score],
    ["cmi.core.score.max", score],
    ["cmi.core.total_time", readOnly2],
    ["cmi.core.lesson_mode", readOnly2],
    ["cmi.core.exit", writeOnly2(oneOf2("time-out", "suspend", "logout", ""))],
    ["cmi.core.session_time", writeOnly2(timespan)],
    ["cmi.suspend_data", { access: "read-write", maxLength: 4096 }],
    ["cmi.launch_data", readOnly2],
    ["cmi.comments", { access: "read-write", maxLength: 4096, appends: true }],
    ["cmi.comments_from_lms", readOnly2],
    ["cmi.objectives.n.id", readWrite2(identifier2)],
    ["cmi.objectives.n.score.raw", score],
    ["cmi.objectives.n.score.min", score],
    ["cmi.objectives.n.score.max", score],
    [
      "cmi.objectives.n.status",
      readWrite2(oneOf2("passed", "completed", "failed", "incomplete", "browsed", "not attempted"))
    ],
    ["cmi.student_data.mastery_score", readOnly2],
    ["cmi.student_data.max_time_allowed", readOnly2],
    ["cmi.student_data.time_limit_action", readOnly2],
    ["cmi.student_preference.audio", preference(-1, 100)],
    ["cmi.student_preference.language", { access: "read-write", maxLength: 255 }],
    ["cmi.student_preference.speed", preference(-100, 100)],
    ["cmi.student_preference.text", preference(-1, 1)],
    ["cmi.interactions.n.id", writeOnly2(identifier2)],
    ["cmi.interactions.n.objectives.n.id", writeOnly2(identifier2)],
    ["cmi.interactions.n.time", writeOnly2(time)],
    [
      "cmi.interactions.n.type",
      writeOnly2(
        oneOf2(
          "true-false",
          "choice",
          "fill-in",
          "matching",
          "performance",
          "sequencing",
          "likert",
          "numeric"
        )
      )
    ],
    ["cmi.interactions.n.correct_responses.n.pattern", { access: "write-only", maxLength: 255 }],
    ["cmi.interactions.n.weighting", writeOnly2(decimal)],
    ["cmi.interactions.n.student_response", { access: "write-only", maxLength: 255 }],
    ["cmi.interactions.n.result", writeOnly2(result)],
    ["cmi.interactions.n.latency", writeOnly2(timespan)]
  ]);
  var CHILDREN2 = /* @__PURE__ */ new Map([
    [
      "cmi",
      "core,suspend_data,launch_data,comments,comments_from_lms,objectives,student_data,student_preference,interactions"
    ],
    [
      "cmi.core",
      "student_id,student_name,lesson_location,credit,lesson_status,entry,score,total_time,lesson_mode,exit,session_time"
    ],
    ["cmi.core.score", "raw,min,max"],
    ["cmi.objectives", "id,score,status"],
    ["cmi.objectives.n.score", "raw,min,max"],
    ["cmi.student_data", "mastery_score,max_time_allowed,time_limit_action"],
    ["cmi.student_preference", "audio,language,speed,text"],
    [
      "cmi.interactions",
      "id,objectives,time,type,correct_responses,weighting,student_response,result,latency"
    ]
  ]);
  var ARRAYS2 = /* @__PURE__ */ new Set([
    "cmi.objectives",
    "cmi.interactions",
    "cmi.interactions.n.objectives",
    "cmi.interactions.n.correct_responses"
  ]);
  var KEYWORDS = ["_children", "_count", "_version"];
  var toPattern2 = (name) => /\.n(?=\.|$)/.test(name) ? "" : name.replace(/\.(0|[1-9]\d*)(?=\.|$)/g, ".n");
  var isGroup2 = (pattern) => CHILDREN2.has(pattern) || ARRAYS2.has(pattern);
  var _values2, _behavior, _DataModel_instances2, checkSupport_fn2, getKeyword_fn2, count_fn2, checkIndexes_fn2;
  var DataModel2 = class {
    constructor(initial, behavior) {
      __privateAdd(this, _DataModel_instances2);
      __privateAdd(this, _values2);
      __privateAdd(this, _behavior);
      __privateSet(this, _values2, new Map(Object.entries(initial)));
      __privateSet(this, _behavior, behavior);
    }
    /** Reads a value the way the LMS itself can, with no access rules. */
    peek(name) {
      return __privateGet(this, _values2).get(name) ?? "";
    }
    /** Writes a value the way the LMS itself can, with no access rules. */
    poke(name, value) {
      __privateGet(this, _values2).set(name, value);
    }
    get(name) {
      const { base, keyword } = splitKeyword2(name);
      const pattern = toPattern2(base);
      if (keyword) return __privateMethod(this, _DataModel_instances2, getKeyword_fn2).call(this, name, base, pattern, keyword);
      const rule = findRule(name, pattern);
      __privateMethod(this, _DataModel_instances2, checkSupport_fn2).call(this, name, pattern);
      if (rule.access === "write-only") {
        throw new ScormError("404", `${name} can be set but not read.`);
      }
      __privateMethod(this, _DataModel_instances2, checkIndexes_fn2).call(this, base, false);
      return this.peek(name);
    }
    set(name, value) {
      const { base, keyword } = splitKeyword2(name);
      const pattern = toPattern2(base);
      if (keyword && (ELEMENTS2.has(pattern) || isGroup2(pattern))) {
        throw new ScormError("402", `${keyword} is a keyword and cannot be set.`);
      }
      const rule = findRule(name, toPattern2(name));
      __privateMethod(this, _DataModel_instances2, checkSupport_fn2).call(this, name, pattern);
      if (rule.access === "read-only") {
        throw new ScormError("403", `${name} is set by the LMS and cannot be changed by the course.`);
      }
      __privateMethod(this, _DataModel_instances2, checkIndexes_fn2).call(this, name, true);
      const problem2 = rule.check?.(value);
      if (problem2) throw new ScormError("405", `${name} ${problem2}. The course sent "${value}".`);
      if (rule.range && (Number(value) < rule.range[0] || Number(value) > rule.range[1])) {
        throw new ScormError(
          "405",
          `${name} must be from ${rule.range[0]} to ${rule.range[1]}. The course sent "${value}".`,
          "value-out-of-range"
        );
      }
      const before = this.peek(name);
      if (isIgnored(__privateGet(this, _behavior), pattern, before, value)) {
        const note = `The LMS answered "true" but kept ${name} at "${before}", as this profile says.`;
        return { stored: before, warnings: [], notes: [note] };
      }
      const wanted = rule.appends ? before + value : value;
      const max = __privateGet(this, _behavior).limits[pattern] ?? rule.maxLength;
      const { stored, warnings, refused } = max === void 0 ? { stored: wanted, warnings: [], refused: void 0 } : limitLength(__privateGet(this, _behavior), name, wanted, { max, standard: max === rule.maxLength ? "SCORM 1.2" : void 0 });
      if (refused) throw new ScormError("405", refused, "value-too-long");
      __privateGet(this, _values2).set(name, stored);
      return { stored, warnings, notes: [] };
    }
  };
  _values2 = new WeakMap();
  _behavior = new WeakMap();
  _DataModel_instances2 = new WeakSet();
  checkSupport_fn2 = function(name, pattern) {
    if (isUnsupported(__privateGet(this, _behavior), pattern)) {
      throw new ScormError("401", `This LMS does not support ${name}.`);
    }
  };
  getKeyword_fn2 = function(name, base, pattern, keyword) {
    if (!ELEMENTS2.has(pattern) && !isGroup2(pattern)) throw unknownElement2(name);
    __privateMethod(this, _DataModel_instances2, checkSupport_fn2).call(this, name, pattern);
    if (keyword === "_version") {
      if (base === "cmi") return "3.4";
      throw unknownElement2(name);
    }
    __privateMethod(this, _DataModel_instances2, checkIndexes_fn2).call(this, base, false);
    if (keyword === "_children") {
      const children = CHILDREN2.get(pattern);
      if (children === void 0) throw new ScormError("202", `${base} has no child elements.`);
      const supported = (child) => !isUnsupported(__privateGet(this, _behavior), `${pattern}.${child}`);
      return children.split(",").filter(supported).join(",");
    }
    if (!ARRAYS2.has(pattern)) throw new ScormError("203", `${base} is not an array.`);
    return String(__privateMethod(this, _DataModel_instances2, count_fn2).call(this, base));
  };
  count_fn2 = function(array) {
    const prefix = `${array}.`;
    let count = 0;
    for (const name of __privateGet(this, _values2).keys()) {
      if (!name.startsWith(prefix)) continue;
      const index = Number.parseInt(name.slice(prefix.length), 10);
      if (index >= count) count = index + 1;
    }
    return count;
  };
  /** A set may use the next free index. Anything beyond that would leave a gap. */
  checkIndexes_fn2 = function(name, creating) {
    const parts = name.split(".");
    parts.forEach((part, position) => {
      if (!/^\d+$/.test(part)) return;
      const array = parts.slice(0, position).join(".");
      const count = __privateMethod(this, _DataModel_instances2, count_fn2).call(this, array);
      if (Number(part) < count || creating && Number(part) === count) return;
      throw new ScormError(
        "201",
        creating ? `${array} has ${count} entries, so the next index is ${count}, not ${part}.` : `${array} has ${count} entries, so index ${part} does not exist.`
      );
    });
  };
  function splitKeyword2(name) {
    const dot = name.lastIndexOf(".");
    const last = name.slice(dot + 1);
    return dot > 0 && KEYWORDS.includes(last) ? { base: name.slice(0, dot), keyword: last } : { base: name };
  }
  function findRule(name, pattern) {
    const rule = ELEMENTS2.get(pattern);
    if (rule) return rule;
    if (isGroup2(pattern)) {
      throw new ScormError("201", `${name} is a group of elements and has no value of its own.`);
    }
    throw unknownElement2(name);
  }
  function unknownElement2(name) {
    return name === "cmi" || name.startsWith("cmi.") ? new ScormError("201", `${name} is not in the SCORM 1.2 data model. Names are case-sensitive.`) : new ScormError("401", `"${name}" is not part of the cmi data model.`);
  }

  // src/api.ts
  function createScorm12Api(options) {
    const { behavior } = options;
    const model = new DataModel2(options.data, behavior);
    const lenient = behavior.callOrder === "lenient";
    const calls = new Calls(options.onCall, ERROR_STRINGS, options.now);
    let state = "not initialized";
    const requireRunning = () => {
      if (state === "running" || lenient) return;
      throw new ScormError(
        "301",
        state === "finished" ? "The course already called LMSFinish." : "The course has not called LMSInitialize yet."
      );
    };
    const requireEmpty = (parameter) => {
      if (parameter === "") return;
      throw new ScormError("201", 'The parameter must be an empty string ("").');
    };
    const settleStatus = ({ changes, notes }) => {
      const change = (status, reason) => {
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
          `the score of ${raw} is ${passed ? "at or above" : "below"} the mastery score of ${mastery}`
        );
      }
    };
    return {
      LMSInitialize: (parameter) => calls.run("LMSInitialize", [parameter], "false", () => {
        requireEmpty(parameter);
        if (state !== "not initialized" && !lenient) {
          throw new ScormError(
            "101",
            state === "running" ? "The course already called LMSInitialize." : "The course cannot start again after LMSFinish."
          );
        }
        state = "running";
        return "true";
      }),
      LMSFinish: (parameter) => calls.run("LMSFinish", [parameter], "false", (effects) => {
        requireRunning();
        requireEmpty(parameter);
        settleStatus(effects);
        state = "finished";
        return "true";
      }),
      LMSGetValue: (element) => calls.run("LMSGetValue", [element], "", () => {
        requireRunning();
        return model.get(elementName2(element));
      }),
      LMSSetValue: (element, value) => calls.run("LMSSetValue", [element, value], "false", (effects) => {
        requireRunning();
        const name = elementName2(element);
        if (value === void 0 || value === null) {
          throw new ScormError("201", `The course sent no value for ${name}.`);
        }
        const { stored, warnings, notes } = model.set(name, String(value));
        effects.changes[name] = stored;
        effects.notes.push(...notes);
        effects.warnings.push(...warnings);
        return "true";
      }),
      LMSCommit: (parameter) => calls.run("LMSCommit", [parameter], "false", () => {
        requireRunning();
        requireEmpty(parameter);
        return "true";
      }),
      LMSGetLastError: () => calls.lastError("LMSGetLastError"),
      LMSGetErrorString: (code) => calls.errorString("LMSGetErrorString", code),
      LMSGetDiagnostic: (code) => calls.diagnostic("LMSGetDiagnostic", code)
    };
  }
  function elementName2(element) {
    if (typeof element === "string" && element !== "") return element;
    throw new ScormError("201", "The course sent no element name.");
  }

  // src/keys.ts
  var hasCommand = (event) => event.ctrlKey !== event.metaKey;
  function isWindowShortcut(event) {
    if (event.altKey) return false;
    if (event.ctrlKey || event.metaKey) return hasCommand(event) && !event.shiftKey && /^[1-5os]$/i.test(event.key);
    return event.key === "F6" || event.key === "F1" && !event.shiftKey;
  }
  function forwardShortcuts(page) {
    const pass = (event) => {
      if (event.defaultPrevented || !isWindowShortcut(event)) return;
      event.preventDefault();
      const { key, shiftKey } = event;
      const message = { type: "openstage-track:key", key, shiftKey, ctrlKey: hasCommand(event) };
      page.parent.postMessage(message, "*");
    };
    const onKey = (event) => {
      event.currentTarget?.removeEventListener("keydown", pass);
      event.currentTarget?.addEventListener("keydown", pass);
    };
    const visit = () => watch(page);
    const visitNext = () => page.setTimeout(visit);
    const watch = (target) => {
      try {
        target.addEventListener("keydown", onKey, true);
        target.addEventListener("blur", visit);
        target.addEventListener("pagehide", visitNext);
        target.document.addEventListener("load", visit, true);
      } catch {
        return;
      }
      for (let index = 0; index < target.length; index += 1) {
        const frame2 = target[index];
        if (frame2) watch(frame2);
      }
    };
    watch(page);
  }

  // src/recorder.ts
  var _send, _retryDelay, _unconfirmed, _nextSeq, _sending, _closing, _Recorder_instances, pump_fn, sendLast_fn;
  var Recorder = class {
    constructor(send, retryDelay = 250) {
      __privateAdd(this, _Recorder_instances);
      __privateAdd(this, _send);
      __privateAdd(this, _retryDelay);
      __privateAdd(this, _unconfirmed, []);
      __privateAdd(this, _nextSeq, 1);
      __privateAdd(this, _sending, false);
      __privateAdd(this, _closing, false);
      __privateSet(this, _send, send);
      __privateSet(this, _retryDelay, retryDelay);
    }
    call(record2) {
      this.add({ kind: "call", ...record2 });
    }
    add(body) {
      const message = { seq: __privateWrapper(this, _nextSeq)._++, ...body };
      if (__privateGet(this, _closing)) {
        __privateMethod(this, _Recorder_instances, sendLast_fn).call(this, [message]);
        return;
      }
      __privateGet(this, _unconfirmed).push(message);
      void __privateMethod(this, _Recorder_instances, pump_fn).call(this);
    }
    /** Waits until the server has everything, but no longer than `patience` milliseconds. */
    async delivered(patience) {
      const deadline = Date.now() + patience;
      while (__privateGet(this, _unconfirmed).length > 0 && Date.now() < deadline) await new Promise((resolve) => setTimeout(resolve, 10));
    }
    /** The page is going away. Calls the course makes from now on are sent at once. */
    close() {
      if (__privateGet(this, _closing)) return;
      __privateSet(this, _closing, true);
      __privateGet(this, _unconfirmed).push({ seq: __privateWrapper(this, _nextSeq)._++, kind: "closing" });
      __privateMethod(this, _Recorder_instances, sendLast_fn).call(this, __privateGet(this, _unconfirmed));
    }
  };
  _send = new WeakMap();
  _retryDelay = new WeakMap();
  _unconfirmed = new WeakMap();
  _nextSeq = new WeakMap();
  _sending = new WeakMap();
  _closing = new WeakMap();
  _Recorder_instances = new WeakSet();
  pump_fn = async function() {
    if (__privateGet(this, _sending)) return;
    __privateSet(this, _sending, true);
    while (__privateGet(this, _unconfirmed).length > 0 && !__privateGet(this, _closing)) {
      const batch = [...__privateGet(this, _unconfirmed)];
      try {
        await __privateGet(this, _send).call(this, JSON.stringify(batch), false);
        __privateGet(this, _unconfirmed).splice(0, batch.length);
      } catch {
        await new Promise((resolve) => setTimeout(resolve, __privateGet(this, _retryDelay)));
      }
    }
    __privateSet(this, _sending, false);
  };
  sendLast_fn = function(messages) {
    __privateGet(this, _send).call(this, JSON.stringify(messages), true).catch(() => {
    });
  };

  // src/player.ts
  var KEEPALIVE_LIMIT = 6e4;
  async function post(url, body, keepalive) {
    const response = await fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body,
      keepalive
    });
    if (!response.ok) throw new Error(`${url} answered ${response.status}`);
    return response;
  }
  async function start(frame2) {
    const launch = await (await post("start", "{}", false)).json();
    const recorder = new Recorder(async (body, unloading) => {
      const small = new TextEncoder().encode(body).length < KEEPALIVE_LIMIT;
      await post(`launches/${launch.launch}/calls`, body, unloading && small);
    });
    window.addEventListener("pagehide", () => recorder.close());
    const show = (title, url) => {
      document.title = title;
      frame2.title = title;
      frame2.src = url;
    };
    if (launch.scorm2004) {
      openCourse({ ...launch.scorm2004, behavior: launch.behavior }, recorder, (activity) => {
        if (activity) show(activity.title, `${launch.courseUrl}${activity.launch}`);
        else frame2.remove();
      });
      return;
    }
    window.API = createScorm12Api({
      data: launch.data,
      behavior: launch.behavior,
      onCall: (record2) => recorder.call(record2)
    });
    show(launch.title, launch.courseUrl);
  }
  if (window.parent !== window) forwardShortcuts(window);
  var frame = document.querySelector("iframe");
  var problem = document.querySelector("[role=alert]");
  if (frame && problem) {
    start(frame).catch((error) => {
      frame.hidden = true;
      problem.hidden = false;
      problem.textContent = `The course could not be started. ${String(error)}`;
    });
  }
})();
