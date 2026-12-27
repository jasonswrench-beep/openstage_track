import { find } from "./target.ts";

/** What a learner does, with the names that scenario files use. */
export type Action =
  | { do: "click"; target: string; label?: string; at?: [number, number] }
  | { do: "type"; target: string; text: string }
  | { do: "choose"; target: string; option: string }
  | { do: "press"; key: string; target?: string }
  | { do: "wait"; seconds: number }
  | { do: "drag"; target: string };

export const sleep = (milliseconds: number) => new Promise<void>((resolve) => setTimeout(resolve, milliseconds));

/** How long a part of the course may take to appear. */
const PATIENCE = 10_000;

async function locate(course: Window, target: string, patience: number): Promise<HTMLElement> {
  const deadline = Date.now() + patience;
  for (;;) {
    const element = find(course, target);
    if (element) return element as HTMLElement;
    if (Date.now() >= deadline) {
      throw new Error(`Nothing on screen matches "${target}", or it can't be used yet. Track waited ${patience / 1000} seconds.`);
    }
    await sleep(50);
  }
}

/** Does what a person would do. Events have the course's own types, so its scripts see nothing odd. */
export async function act(course: Window, action: Action, patience = PATIENCE): Promise<void> {
  switch (action.do) {
    case "wait":
      return sleep(action.seconds * 1000);
    case "click":
      return click(await locate(course, action.target, patience), action.at ?? [0.5, 0.5]);
    case "type":
      return type(await locate(course, action.target, patience), action.text);
    case "choose":
      return choose(await locate(course, action.target, patience), action.option);
    case "press":
      return press(course, action.key, action.target === undefined ? undefined : await locate(course, action.target, patience));
    case "drag":
      throw new Error("The learner dragged something here, and Track can't repeat that. This part has to be played by hand.");
  }
}

const windowOf = (element: Element) => element.ownerDocument.defaultView as Window & typeof globalThis;

/** How long to wait for an event to arrive in the course, whose scripts may keep its page busy. */
const BUSY = 5_000;

/**
 * Sends an event to the course from a timer of its own page, and says whether the course let it through.
 *
 * WebKit completes an address like "next.html" from the page whose script started it all. If this page sent the event
 * itself, a course that opens a window or another page on a click would look for it in the wrong folder.
 */
async function send(element: Element, event: Event): Promise<boolean> {
  const page = windowOf(element);
  let done = page === null;
  if (page) {
    page.setTimeout(element.dispatchEvent.bind(element, event));
    page.setTimeout(() => (done = true));
  }
  // The timers never come if an earlier event has made the course leave this page.
  for (const end = Date.now() + BUSY; !done && Date.now() < end && element.ownerDocument.defaultView === page; ) await sleep(1);
  return !event.defaultPrevented;
}

async function click(element: HTMLElement, [across, down]: [number, number]): Promise<void> {
  element.scrollIntoView({ block: "nearest", inline: "nearest" });
  const page = windowOf(element);
  const box = element.getBoundingClientRect();
  const init: PointerEventInit = {
    bubbles: true,
    cancelable: true,
    composed: true,
    view: page,
    clientX: box.left + box.width * across,
    clientY: box.top + box.height * down,
    pointerId: 1,
    pointerType: "mouse",
    isPrimary: true,
  };
  await send(element, new page.PointerEvent("pointerdown", { ...init, buttons: 1 }));
  if (await send(element, new page.MouseEvent("mousedown", { ...init, buttons: 1, detail: 1 }))) element.focus({ preventScroll: true });
  await send(element, new page.PointerEvent("pointerup", init));
  await send(element, new page.MouseEvent("mouseup", { ...init, detail: 1 }));
  await send(element, new page.MouseEvent("click", { ...init, detail: 1 }));
}

async function tellChanged(element: HTMLElement): Promise<void> {
  const page = windowOf(element);
  await send(element, new page.Event("input", { bubbles: true, composed: true }));
  await send(element, new page.Event("change", { bubbles: true }));
}

async function type(element: HTMLElement, text: string): Promise<void> {
  element.focus();
  if (element.isContentEditable) {
    element.textContent = text;
  } else {
    // Libraries that watch a field replace its own `value`, so use the browser's.
    const page = windowOf(element);
    const kind = element.localName === "textarea" ? page.HTMLTextAreaElement : page.HTMLInputElement;
    const setter = Object.getOwnPropertyDescriptor(kind.prototype, "value")?.set;
    if (!setter || !(element instanceof kind)) throw new Error("This part of the course does not take text.");
    setter.call(element, text);
  }
  await tellChanged(element);
}

async function choose(element: HTMLElement, wanted: string): Promise<void> {
  if (element.localName !== "select") throw new Error("This part of the course is not a drop-down list.");
  const list = element as HTMLSelectElement;
  const options = [...list.options];
  const option = options.find(({ value }) => value === wanted) ?? options.find(({ text }) => text.trim() === wanted.trim());
  if (!option) throw new Error(`The list has no option "${wanted}".`);
  list.focus();
  list.selectedIndex = option.index;
  await tellChanged(list);
}

async function press(course: Window, key: string, target?: HTMLElement): Promise<void> {
  let element: Element | null | undefined = target;
  if (!element) {
    // The focus sits in a frame inside a frame, so follow it down.
    element = course.document.activeElement;
    while (element?.localName === "iframe" || element?.localName === "frame") {
      const inside: Document | null = (element as HTMLIFrameElement).contentDocument;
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
