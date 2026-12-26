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
  function isErrorCode(code) {
    return Object.prototype.hasOwnProperty.call(ERROR_STRINGS, code);
  }
  var ScormError = class extends Error {
    constructor(code, diagnostic, warning) {
      super(diagnostic);
      this.code = code;
      if (warning) this.warning = { code: warning, message: diagnostic };
    }
  };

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
  function lengthOf({ lengthIn }, text) {
    return lengthIn === "bytes" ? new TextEncoder().encode(text).length : text.length;
  }
  function cut(behavior, text, max) {
    let kept = "";
    let length = 0;
    for (const character of text) {
      length += lengthOf(behavior, character);
      if (length > max) break;
      kept += character;
    }
    return kept;
  }

  // src/model.ts
  var DECIMAL = /^-?(\d+(\.\d*)?|\.\d+)$/;
  var oneOf = (...words) => (value) => words.includes(value) ? void 0 : `must be one of: ${words.map((word) => `"${word}"`).join(", ")}`;
  var decimal = (value) => DECIMAL.test(value) ? void 0 : "must be a decimal number";
  var wholeNumber = (value) => /^-?\d+$/.test(value) ? void 0 : "must be a whole number";
  var timespan = (value) => /^\d{2,4}:\d{2}:\d{2}(\.\d{1,2})?$/.test(value) ? void 0 : "must look like HHHH:MM:SS.SS";
  var time = (value) => /^([01]\d|2[0-3]):[0-5]\d:[0-5]\d(\.\d{1,2})?$/.test(value) ? void 0 : "must be a time of day like HH:MM:SS.SS";
  var identifier = (value) => /^[\x21-\x7e]{1,255}$/.test(value) ? void 0 : "must be 1 to 255 plain characters with no spaces";
  var result = (value) => DECIMAL.test(value) ? void 0 : oneOf("correct", "wrong", "unanticipated", "neutral")(value);
  var readOnly = { access: "read-only" };
  var readWrite = (check) => ({ access: "read-write", check });
  var writeOnly = (check) => ({ access: "write-only", check });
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
  var ELEMENTS = /* @__PURE__ */ new Map([
    ["cmi.core.student_id", readOnly],
    ["cmi.core.student_name", readOnly],
    ["cmi.core.lesson_location", { access: "read-write", maxLength: 255 }],
    ["cmi.core.credit", readOnly],
    // "not attempted" is in the vocabulary, but only the LMS may set it (3.4.4).
    [
      "cmi.core.lesson_status",
      readWrite(oneOf("passed", "completed", "failed", "incomplete", "browsed"))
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
      readWrite(oneOf("passed", "completed", "failed", "incomplete", "browsed", "not attempted"))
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
          "numeric"
        )
      )
    ],
    ["cmi.interactions.n.correct_responses.n.pattern", { access: "write-only", maxLength: 255 }],
    ["cmi.interactions.n.weighting", writeOnly(decimal)],
    ["cmi.interactions.n.student_response", { access: "write-only", maxLength: 255 }],
    ["cmi.interactions.n.result", writeOnly(result)],
    ["cmi.interactions.n.latency", writeOnly(timespan)]
  ]);
  var CHILDREN = /* @__PURE__ */ new Map([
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
  var ARRAYS = /* @__PURE__ */ new Set([
    "cmi.objectives",
    "cmi.interactions",
    "cmi.interactions.n.objectives",
    "cmi.interactions.n.correct_responses"
  ]);
  var KEYWORDS = ["_children", "_count", "_version"];
  var toPattern = (name) => /\.n(?=\.|$)/.test(name) ? "" : name.replace(/\.(0|[1-9]\d*)(?=\.|$)/g, ".n");
  var isGroup = (pattern) => CHILDREN.has(pattern) || ARRAYS.has(pattern);
  var _values, _behavior, _DataModel_instances, checkSupport_fn, getKeyword_fn, count_fn, checkIndexes_fn, limitLength_fn;
  var DataModel = class {
    constructor(initial, behavior) {
      __privateAdd(this, _DataModel_instances);
      __privateAdd(this, _values);
      __privateAdd(this, _behavior);
      __privateSet(this, _values, new Map(Object.entries(initial)));
      __privateSet(this, _behavior, behavior);
    }
    /** Reads a value the way the LMS itself can, with no access rules. */
    peek(name) {
      return __privateGet(this, _values).get(name) ?? "";
    }
    /** Writes a value the way the LMS itself can, with no access rules. */
    poke(name, value) {
      __privateGet(this, _values).set(name, value);
    }
    get(name) {
      const { base, keyword } = splitKeyword(name);
      const pattern = toPattern(base);
      if (keyword) return __privateMethod(this, _DataModel_instances, getKeyword_fn).call(this, name, base, pattern, keyword);
      const rule = findRule(name, pattern);
      __privateMethod(this, _DataModel_instances, checkSupport_fn).call(this, name, pattern);
      if (rule.access === "write-only") {
        throw new ScormError("404", `${name} can be set but not read.`);
      }
      __privateMethod(this, _DataModel_instances, checkIndexes_fn).call(this, base, false);
      return this.peek(name);
    }
    set(name, value) {
      const { base, keyword } = splitKeyword(name);
      const pattern = toPattern(base);
      if (keyword && (ELEMENTS.has(pattern) || isGroup(pattern))) {
        throw new ScormError("402", `${keyword} is a keyword and cannot be set.`);
      }
      const rule = findRule(name, toPattern(name));
      __privateMethod(this, _DataModel_instances, checkSupport_fn).call(this, name, pattern);
      if (rule.access === "read-only") {
        throw new ScormError("403", `${name} is set by the LMS and cannot be changed by the course.`);
      }
      __privateMethod(this, _DataModel_instances, checkIndexes_fn).call(this, name, true);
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
      const { stored, warnings } = max === void 0 ? { stored: wanted, warnings: [] } : __privateMethod(this, _DataModel_instances, limitLength_fn).call(this, name, wanted, max, max === rule.maxLength);
      __privateGet(this, _values).set(name, stored);
      return { stored, warnings, notes: [] };
    }
  };
  _values = new WeakMap();
  _behavior = new WeakMap();
  _DataModel_instances = new WeakSet();
  checkSupport_fn = function(name, pattern) {
    if (isUnsupported(__privateGet(this, _behavior), pattern)) {
      throw new ScormError("401", `This LMS does not support ${name}.`);
    }
  };
  getKeyword_fn = function(name, base, pattern, keyword) {
    if (!ELEMENTS.has(pattern) && !isGroup(pattern)) throw unknownElement(name);
    __privateMethod(this, _DataModel_instances, checkSupport_fn).call(this, name, pattern);
    if (keyword === "_version") {
      if (base === "cmi") return "3.4";
      throw unknownElement(name);
    }
    __privateMethod(this, _DataModel_instances, checkIndexes_fn).call(this, base, false);
    if (keyword === "_children") {
      const children = CHILDREN.get(pattern);
      if (children === void 0) throw new ScormError("202", `${base} has no child elements.`);
      const supported = (child) => !isUnsupported(__privateGet(this, _behavior), `${pattern}.${child}`);
      return children.split(",").filter(supported).join(",");
    }
    if (!ARRAYS.has(pattern)) throw new ScormError("203", `${base} is not an array.`);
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
  /** A set may use the next free index. Anything beyond that would leave a gap. */
  checkIndexes_fn = function(name, creating) {
    const parts = name.split(".");
    parts.forEach((part, position) => {
      if (!/^\d+$/.test(part)) return;
      const array = parts.slice(0, position).join(".");
      const count = __privateMethod(this, _DataModel_instances, count_fn).call(this, array);
      if (Number(part) < count || creating && Number(part) === count) return;
      throw new ScormError(
        "201",
        creating ? `${array} has ${count} entries, so the next index is ${count}, not ${part}.` : `${array} has ${count} entries, so index ${part} does not exist.`
      );
    });
  };
  limitLength_fn = function(name, value, max, standard) {
    const behavior = __privateGet(this, _behavior);
    const length = lengthOf(behavior, value);
    const limit = standard ? "The SCORM 1.2 limit is" : "This LMS's limit is";
    if (length > max) {
      const problem2 = `${name} is ${length} ${behavior.lengthIn}. ${limit} ${max}`;
      if (behavior.overLimit === "reject") {
        throw new ScormError("405", `${problem2}, so the LMS refused it.`, "value-too-long");
      }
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
      return near(`${name} is ${length} ${behavior.lengthIn}, close to ${standard ? "the SCORM 1.2" : "this LMS's"} limit of ${max}.`);
    }
    return { stored: value, warnings: [] };
  };
  function splitKeyword(name) {
    const dot = name.lastIndexOf(".");
    const last = name.slice(dot + 1);
    return dot > 0 && KEYWORDS.includes(last) ? { base: name.slice(0, dot), keyword: last } : { base: name };
  }
  function findRule(name, pattern) {
    const rule = ELEMENTS.get(pattern);
    if (rule) return rule;
    if (isGroup(pattern)) {
      throw new ScormError("201", `${name} is a group of elements and has no value of its own.`);
    }
    throw unknownElement(name);
  }
  function unknownElement(name) {
    return name === "cmi" || name.startsWith("cmi.") ? new ScormError("201", `${name} is not in the SCORM 1.2 data model. Names are case-sensitive.`) : new ScormError("401", `"${name}" is not part of the cmi data model.`);
  }

  // src/api.ts
  var noEffects = () => ({ warnings: [], notes: [], changes: {} });
  function createScorm12Api(options) {
    const { behavior } = options;
    const model = new DataModel(options.data, behavior);
    const lenient = behavior.callOrder === "lenient";
    const now = options.now ?? (() => /* @__PURE__ */ new Date());
    let state = "not initialized";
    let lastError = "0";
    let lastDiagnostic = "";
    const record = (name, args, returned, effects) => {
      options.onCall({
        time: now().toISOString(),
        function: name,
        arguments: args.map(toText),
        returned,
        errorCode: lastError,
        diagnostic: lastDiagnostic,
        ...effects
      });
      return returned;
    };
    const run = (name, args, refused, body) => {
      const effects = noEffects();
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
      LMSInitialize: (parameter) => run("LMSInitialize", [parameter], "false", () => {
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
      LMSFinish: (parameter) => run("LMSFinish", [parameter], "false", (effects) => {
        requireRunning();
        requireEmpty(parameter);
        settleStatus(effects);
        state = "finished";
        return "true";
      }),
      LMSGetValue: (element) => run("LMSGetValue", [element], "", () => {
        requireRunning();
        return model.get(elementName(element));
      }),
      LMSSetValue: (element, value) => run("LMSSetValue", [element, value], "false", (effects) => {
        requireRunning();
        const name = elementName(element);
        if (value === void 0 || value === null) {
          throw new ScormError("201", `The course sent no value for ${name}.`);
        }
        const { stored, warnings, notes } = model.set(name, String(value));
        effects.changes[name] = stored;
        effects.notes.push(...notes);
        effects.warnings.push(...warnings);
        return "true";
      }),
      LMSCommit: (parameter) => run("LMSCommit", [parameter], "false", () => {
        requireRunning();
        requireEmpty(parameter);
        return "true";
      }),
      // The three error functions report the last error without changing it.
      LMSGetLastError: () => record("LMSGetLastError", [], lastError, noEffects()),
      LMSGetErrorString: (code) => {
        const key = toText(code);
        return record("LMSGetErrorString", [code], isErrorCode(key) ? ERROR_STRINGS[key] : "", noEffects());
      },
      LMSGetDiagnostic: (code) => {
        const key = toText(code) || lastError;
        const text = key === lastError && lastDiagnostic ? lastDiagnostic : isErrorCode(key) ? ERROR_STRINGS[key] : "";
        return record("LMSGetDiagnostic", [code], text, noEffects());
      }
    };
  }
  function elementName(element) {
    if (typeof element === "string" && element !== "") return element;
    throw new ScormError("201", "The course sent no element name.");
  }
  function toText(value) {
    try {
      return String(value);
    } catch {
      return "[object]";
    }
  }

  // src/keys.ts
  var hasCommand = (event) => event.ctrlKey !== event.metaKey;
  function isWindowShortcut(event) {
    if (event.altKey) return false;
    if (event.ctrlKey || event.metaKey) return hasCommand(event) && !event.shiftKey && /^[1-5]$/.test(event.key);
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
  var _send, _retryDelay, _unconfirmed, _nextSeq, _sending, _closing, _Recorder_instances, add_fn, pump_fn, sendLast_fn;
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
    call(record) {
      __privateMethod(this, _Recorder_instances, add_fn).call(this, { seq: __privateWrapper(this, _nextSeq)._++, kind: "call", ...record });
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
  add_fn = function(message) {
    if (__privateGet(this, _closing)) {
      __privateMethod(this, _Recorder_instances, sendLast_fn).call(this, [message]);
      return;
    }
    __privateGet(this, _unconfirmed).push(message);
    void __privateMethod(this, _Recorder_instances, pump_fn).call(this);
  };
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
    window.API = createScorm12Api({
      data: launch.data,
      behavior: launch.behavior,
      onCall: (record) => recorder.call(record)
    });
    window.addEventListener("pagehide", () => recorder.close());
    document.title = launch.title;
    frame2.title = launch.title;
    frame2.src = launch.courseUrl;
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
