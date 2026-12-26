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

function click(element: HTMLElement, [across, down]: [number, number]): void {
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
  element.dispatchEvent(new page.PointerEvent("pointerdown", { ...init, buttons: 1 }));
  if (element.dispatchEvent(new page.MouseEvent("mousedown", { ...init, buttons: 1, detail: 1 }))) element.focus({ preventScroll: true });
  element.dispatchEvent(new page.PointerEvent("pointerup", init));
  element.dispatchEvent(new page.MouseEvent("mouseup", { ...init, detail: 1 }));
  element.dispatchEvent(new page.MouseEvent("click", { ...init, detail: 1 }));
}

function tellChanged(element: HTMLElement): void {
  const page = windowOf(element);
  element.dispatchEvent(new page.Event("input", { bubbles: true, composed: true }));
  element.dispatchEvent(new page.Event("change", { bubbles: true }));
}

function type(element: HTMLElement, text: string): void {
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
  tellChanged(element);
}

function choose(element: HTMLElement, wanted: string): void {
  if (element.localName !== "select") throw new Error("This part of the course is not a drop-down list.");
  const list = element as HTMLSelectElement;
  const options = [...list.options];
  const option = options.find(({ value }) => value === wanted) ?? options.find(({ text }) => text.trim() === wanted.trim());
  if (!option) throw new Error(`The list has no option "${wanted}".`);
  list.focus();
  list.selectedIndex = option.index;
  tellChanged(list);
}

function press(course: Window, key: string, target?: HTMLElement): void {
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
    element.dispatchEvent(new page.KeyboardEvent(kind, { key, code: key, bubbles: true, cancelable: true, composed: true }));
  }
}
