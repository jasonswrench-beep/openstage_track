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

  // src/target.ts
  var INNER = " >>> ";
  var CONTROLS = 'button, a, summary, label, option, input[type="button"], input[type="submit"], [role="button"], [role="link"], [role="tab"], [role="menuitem"], [role="radio"], [role="checkbox"], [role="option"], [onclick]';
  var tidy = (text) => text.replace(/\s+/g, " ").trim();
  function documentsIn(page, place = []) {
    let found = [];
    try {
      found = [{ document: page.document, place: place.join(".") }];
      for (let index = 0; index < page.length; index += 1) {
        const frame2 = page[index];
        if (frame2) found.push(...documentsIn(frame2, [...place, index]));
      }
    } catch {
    }
    return found;
  }
  function isVisible(element) {
    if (element.getClientRects().length === 0) return false;
    const style = element.ownerDocument.defaultView?.getComputedStyle(element);
    return style?.visibility !== "hidden" && style?.visibility !== "collapse";
  }
  var isUsable = (element) => isVisible(element) && !element.matches(":disabled, [aria-disabled='true']");
  function nameOf(element) {
    const field = element;
    const isButton = element.localName === "input" && ["button", "submit", "reset"].includes(field.type);
    return tidy(element.getAttribute("aria-label") || (isButton ? field.value : element.textContent ?? "") || element.getAttribute("title") || "");
  }
  function byText(root, wanted) {
    const text = tidy(wanted);
    const controls = [...root.querySelectorAll(CONTROLS)];
    const same = controls.filter((element) => nameOf(element) === text);
    const similar = controls.filter((element) => nameOf(element).toLowerCase().includes(text.toLowerCase()));
    const others = [...root.querySelectorAll("body *")].filter((element) => !element.matches("script, style") && tidy(element.textContent ?? "") === text).reverse();
    return [...same, ...others, ...similar];
  }
  var select = (root, selector) => selector.startsWith("text=") ? byText(root, selector.slice("text=".length)) : [...root.querySelectorAll(selector)];
  function find(course, target) {
    const parts = target.split(INNER);
    const frame2 = /^frame ([\d.]*)$/.exec(parts[0] ?? "")?.[1];
    if (frame2 !== void 0) parts.shift();
    for (const { document: document2, place } of documentsIn(course)) {
      if (frame2 !== void 0 && frame2 !== place) continue;
      let roots = [document2];
      parts.forEach((part, at) => {
        const matches = roots.flatMap((root) => select(root, part));
        roots = at === parts.length - 1 ? matches : matches.flatMap((host) => host.shadowRoot ?? []);
      });
      const element = roots.find(isUsable);
      if (element) return element;
    }
    return void 0;
  }
  function selectorIn(root, element) {
    const escape = (text) => CSS.escape(text);
    const steps = [];
    for (let current = element; current; current = current.parentElement) {
      if (current.id && root.querySelectorAll(`#${escape(current.id)}`).length === 1) {
        steps.unshift(`#${escape(current.id)}`);
        break;
      }
      const siblings = [...current.parentNode?.children ?? []].filter((other) => other.localName === current.localName);
      const position = siblings.length > 1 ? `:nth-of-type(${siblings.indexOf(current) + 1})` : "";
      steps.unshift(`${escape(current.localName)}${position}`);
    }
    return steps.join(" > ");
  }
  function targetOf(course, element) {
    const parts = [];
    let current = element;
    for (; ; ) {
      const root = current.getRootNode();
      parts.unshift(selectorIn(root, current));
      if (!("host" in root)) break;
      current = root.host;
    }
    const target = parts.join(INNER);
    if (find(course, target) === element) return target;
    const place = documentsIn(course).find(({ document: document2 }) => document2 === element.ownerDocument)?.place;
    return place === void 0 ? target : [`frame ${place}`, target].join(INNER);
  }
  function visibleText(course) {
    return documentsIn(course).map(({ document: document2 }) => tidy(document2.body?.innerText ?? "")).filter((text) => text !== "").join("\n");
  }

  // src/act.ts
  var sleep = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds));
  var PATIENCE = 1e4;
  async function locate(course, target, patience) {
    const deadline = Date.now() + patience;
    for (; ; ) {
      const element = find(course, target);
      if (element) return element;
      if (Date.now() >= deadline) {
        throw new Error(`Nothing on screen matches "${target}", or it can't be used yet. Track waited ${patience / 1e3} seconds.`);
      }
      await sleep(50);
    }
  }
  async function act(course, action, patience = PATIENCE) {
    switch (action.do) {
      case "wait":
        return sleep(action.seconds * 1e3);
      case "click":
        return click(await locate(course, action.target, patience), action.at ?? [0.5, 0.5]);
      case "type":
        return type(await locate(course, action.target, patience), action.text);
      case "choose":
        return choose(await locate(course, action.target, patience), action.option);
      case "press":
        return press(course, action.key, action.target === void 0 ? void 0 : await locate(course, action.target, patience));
      case "drag":
        throw new Error("The learner dragged something here, and Track can't repeat that. This part has to be played by hand.");
    }
  }
  var windowOf = (element) => element.ownerDocument.defaultView;
  var BUSY = 5e3;
  async function send(element, event) {
    const page = windowOf(element);
    let done = page === null;
    if (page) {
      page.setTimeout(element.dispatchEvent.bind(element, event));
      page.setTimeout(() => done = true);
    }
    for (const end = Date.now() + BUSY; !done && Date.now() < end && element.ownerDocument.defaultView === page; ) await sleep(1);
    return !event.defaultPrevented;
  }
  async function click(element, [across, down]) {
    element.scrollIntoView({ block: "nearest", inline: "nearest" });
    const page = windowOf(element);
    const box = element.getBoundingClientRect();
    const init = {
      bubbles: true,
      cancelable: true,
      composed: true,
      view: page,
      clientX: box.left + box.width * across,
      clientY: box.top + box.height * down,
      pointerId: 1,
      pointerType: "mouse",
      isPrimary: true
    };
    await send(element, new page.PointerEvent("pointerdown", { ...init, buttons: 1 }));
    if (await send(element, new page.MouseEvent("mousedown", { ...init, buttons: 1, detail: 1 }))) element.focus({ preventScroll: true });
    await send(element, new page.PointerEvent("pointerup", init));
    await send(element, new page.MouseEvent("mouseup", { ...init, detail: 1 }));
    await send(element, new page.MouseEvent("click", { ...init, detail: 1 }));
  }
  async function tellChanged(element) {
    const page = windowOf(element);
    await send(element, new page.Event("input", { bubbles: true, composed: true }));
    await send(element, new page.Event("change", { bubbles: true }));
  }
  async function type(element, text) {
    element.focus();
    if (element.isContentEditable) {
      element.textContent = text;
    } else {
      const page = windowOf(element);
      const kind = element.localName === "textarea" ? page.HTMLTextAreaElement : page.HTMLInputElement;
      const setter = Object.getOwnPropertyDescriptor(kind.prototype, "value")?.set;
      if (!setter || !(element instanceof kind)) throw new Error("This part of the course does not take text.");
      setter.call(element, text);
    }
    await tellChanged(element);
  }
  async function choose(element, wanted) {
    if (element.localName !== "select") throw new Error("This part of the course is not a drop-down list.");
    const list = element;
    const options = [...list.options];
    const option = options.find(({ value }) => value === wanted) ?? options.find(({ text }) => text.trim() === wanted.trim());
    if (!option) throw new Error(`The list has no option "${wanted}".`);
    list.focus();
    list.selectedIndex = option.index;
    await tellChanged(list);
  }
  async function press(course, key, target) {
    let element = target;
    if (!element) {
      element = course.document.activeElement;
      while (element?.localName === "iframe" || element?.localName === "frame") {
        const inside = element.contentDocument;
        if (!inside) break;
        element = inside.activeElement ?? inside.body;
      }
    }
    if (!element) return;
    target?.focus();
    const page = windowOf(element);
    for (const kind of ["keydown", "keyup"]) {
      await send(element, new page.KeyboardEvent(kind, { key, code: key, bubbles: true, cancelable: true, composed: true }));
    }
  }

  // src/record.ts
  var KEYS = ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End", "Escape", "Enter", " "];
  var DRAG_DISTANCE = 12;
  var isTextField = (element) => element.localName === "textarea" || element.isContentEditable || element.localName === "input" && !["button", "submit", "reset", "checkbox", "radio", "file", "image"].includes(element.type);
  var _course, _now, _seen, _timer, _actions, _last, _stopped, _labelled, _pressed, _Watcher_instances, watch_fn, target_fn, pause_fn, add_fn, click_fn, input_fn, key_fn;
  var Watcher = class {
    constructor(course, now = () => performance.now()) {
      __privateAdd(this, _Watcher_instances);
      __privateAdd(this, _course);
      __privateAdd(this, _now);
      __privateAdd(this, _seen, /* @__PURE__ */ new WeakSet());
      __privateAdd(this, _timer);
      __privateAdd(this, _actions, []);
      __privateAdd(this, _last);
      __privateAdd(this, _stopped, false);
      /** The checkbox or field that the browser clicks too when its label is clicked. */
      __privateAdd(this, _labelled, null);
      __privateAdd(this, _pressed, null);
      __privateSet(this, _course, course);
      __privateSet(this, _now, now);
      __privateSet(this, _last, now());
      __privateMethod(this, _Watcher_instances, watch_fn).call(this);
      __privateSet(this, _timer, setInterval(() => __privateMethod(this, _Watcher_instances, watch_fn).call(this), 50));
    }
    stop() {
      __privateSet(this, _stopped, true);
      clearInterval(__privateGet(this, _timer));
      __privateMethod(this, _Watcher_instances, pause_fn).call(this);
      return __privateGet(this, _actions);
    }
  };
  _course = new WeakMap();
  _now = new WeakMap();
  _seen = new WeakMap();
  _timer = new WeakMap();
  _actions = new WeakMap();
  _last = new WeakMap();
  _stopped = new WeakMap();
  _labelled = new WeakMap();
  _pressed = new WeakMap();
  _Watcher_instances = new WeakSet();
  watch_fn = function() {
    const course = __privateGet(this, _course).call(this);
    if (!course) return;
    for (const { document: document2 } of documentsIn(course)) {
      if (__privateGet(this, _seen).has(document2)) continue;
      __privateGet(this, _seen).add(document2);
      const on = (kind, note) => document2.addEventListener(
        kind,
        (event) => {
          const element = event.composedPath()[0];
          if (!__privateGet(this, _stopped) && event.isTrusted && element?.nodeType === 1) note(element, event);
        },
        true
      );
      on("click", (element, event) => __privateMethod(this, _Watcher_instances, click_fn).call(this, element, event));
      on("input", (element) => __privateMethod(this, _Watcher_instances, input_fn).call(this, element));
      on("keydown", (element, event) => __privateMethod(this, _Watcher_instances, key_fn).call(this, element, event));
      on("pointerdown", (element, { clientX: x, clientY: y }) => __privateSet(this, _pressed, { element, x, y }));
      on("pointerup", (_, { clientX, clientY }) => {
        const start = __privateGet(this, _pressed);
        __privateSet(this, _pressed, null);
        if (!start || Math.hypot(clientX - start.x, clientY - start.y) < DRAG_DISTANCE) return;
        if (isTextField(start.element) || !document2.getSelection()?.isCollapsed) return;
        __privateMethod(this, _Watcher_instances, add_fn).call(this, { do: "drag", target: __privateMethod(this, _Watcher_instances, target_fn).call(this, start.element) });
      });
      on("dragstart", (element) => {
        __privateSet(this, _pressed, null);
        __privateMethod(this, _Watcher_instances, add_fn).call(this, { do: "drag", target: __privateMethod(this, _Watcher_instances, target_fn).call(this, element) });
      });
    }
  };
  target_fn = function(element) {
    return targetOf(__privateGet(this, _course).call(this), element);
  };
  pause_fn = function() {
    const now = __privateGet(this, _now).call(this);
    const seconds = Math.round((now - __privateGet(this, _last)) / 100) / 10;
    __privateSet(this, _last, now);
    if (seconds > 0) __privateGet(this, _actions).push({ do: "wait", seconds });
  };
  add_fn = function(action) {
    __privateMethod(this, _Watcher_instances, pause_fn).call(this);
    __privateGet(this, _actions).push(action);
  };
  click_fn = function(element, event) {
    if (element === __privateGet(this, _labelled)) {
      __privateSet(this, _labelled, null);
      return;
    }
    if (isTextField(element) || element.localName === "select" || element.localName === "option") return;
    const label = element.closest("label");
    __privateSet(this, _labelled, label && label.control !== element ? label.control : null);
    const name = nameOf(element).slice(0, 80);
    const action = { do: "click", target: __privateMethod(this, _Watcher_instances, target_fn).call(this, element), ...name && { label: name } };
    if (element.localName === "canvas" || element.localName === "img" || element.localName === "svg") {
      const box = element.getBoundingClientRect();
      const part = (from, size) => Math.round(from / size * 1e3) / 1e3;
      if (event.detail > 0) action.at = [part(event.clientX - box.left, box.width), part(event.clientY - box.top, box.height)];
    }
    __privateMethod(this, _Watcher_instances, add_fn).call(this, action);
  };
  input_fn = function(element) {
    if (element.localName === "select") {
      __privateMethod(this, _Watcher_instances, add_fn).call(this, { do: "choose", target: __privateMethod(this, _Watcher_instances, target_fn).call(this, element), option: element.value });
      return;
    }
    const field = element.closest("[contenteditable]") ?? element;
    if (!isTextField(field)) return;
    const text = (field.isContentEditable ? field.textContent : field.value) ?? "";
    const target = __privateMethod(this, _Watcher_instances, target_fn).call(this, field);
    const last = __privateGet(this, _actions).at(-1);
    if (last?.do === "type" && last.target === target) last.text = text;
    else __privateMethod(this, _Watcher_instances, add_fn).call(this, { do: "type", target, text });
  };
  key_fn = function(element, event) {
    if (!KEYS.includes(event.key) || event.ctrlKey || event.altKey || event.metaKey || event.repeat) return;
    if (isTextField(element) || element.localName === "select") return;
    const clicks = event.key === "Enter" ? "button, a[href], summary, input" : "button, summary, input";
    if ((event.key === "Enter" || event.key === " ") && element.matches(clicks)) return;
    __privateMethod(this, _Watcher_instances, add_fn).call(this, { do: "press", key: event.key });
  };

  // src/stage.ts
  var LOAD_PATIENCE = 3e4;
  var FULL_LOAD_PATIENCE = 1e4;
  var CLOSE_PATIENCE = 5e3;
  var DONE = { kind: "done" };
  var main = document.querySelector("main");
  var blank = [...main.childNodes];
  var frame = null;
  var watcher = null;
  var courseWindow = () => {
    if (!frame?.contentWindow) throw new Error("The course is not open.");
    return frame.contentWindow;
  };
  function isLoaded(player, fully) {
    const problem = player.document.querySelector('[role="alert"]:not([hidden])');
    if (problem) throw new Error(problem.textContent ?? "The course could not be started.");
    const holder = player.document.querySelector("iframe");
    try {
      if (holder && holder.contentWindow?.location.href === "about:blank") return false;
    } catch {
      return holder?.dataset.loading === void 0;
    }
    return documentsIn(player).every(({ document: document2 }) => document2.readyState === "complete" || !fully && document2.readyState === "interactive");
  }
  async function open(url) {
    const next = document.createElement("iframe");
    next.title = "Course";
    next.allow = "autoplay; fullscreen; loopback-network";
    next.src = url;
    const loaded = new Promise((resolve) => next.addEventListener("load", resolve, { once: true }));
    main.replaceChildren(next);
    frame = next;
    const start = Date.now();
    await Promise.race([loaded, sleep(LOAD_PATIENCE)]);
    while (!isLoaded(courseWindow(), Date.now() - start < FULL_LOAD_PATIENCE)) {
      if (Date.now() - start >= LOAD_PATIENCE) throw new Error(`The course was still loading after ${LOAD_PATIENCE / 1e3} seconds.`);
      await sleep(20);
    }
    return DONE;
  }
  async function close() {
    if (frame) {
      const left = new Promise((resolve) => frame.addEventListener("load", resolve, { once: true }));
      frame.contentWindow?.location.replace("about:blank");
      await Promise.race([left, sleep(CLOSE_PATIENCE)]);
      frame = null;
      main.replaceChildren(...blank);
    }
    return DONE;
  }
  async function perform(command) {
    switch (command.kind) {
      case "open":
        return open(command.url);
      case "close":
        return close();
      case "act":
        await act(courseWindow(), command.action);
        return DONE;
      case "record":
        watcher?.stop();
        watcher = new Watcher(() => frame?.contentWindow ?? null);
        return DONE;
      case "endRecording": {
        const actions = watcher?.stop() ?? [];
        watcher = null;
        return { kind: "recorded", actions };
      }
      case "read":
        return { kind: "text", text: visibleText(courseWindow()) };
    }
  }
  async function run() {
    let answer = null;
    let failures = 0;
    while (failures < 20) {
      try {
        const response = await fetch("stage/next", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(answer)
        });
        failures = 0;
        answer = null;
        if (response.status === 204) continue;
        if (!response.ok) return;
        const { id, command } = await response.json();
        const reply = await perform(command).catch((error) => ({ kind: "failed", problem: error instanceof Error ? error.message : String(error) }));
        answer = { id, reply };
      } catch {
        failures += 1;
        await sleep(100);
      }
    }
  }
  addEventListener("message", (event) => {
    if (window.parent !== window && event.source === frame?.contentWindow && event.origin === location.origin) window.parent.postMessage(event.data, "*");
  });
  void run();
})();
