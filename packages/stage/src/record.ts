import type { Action } from "./act.ts";
import { documentsIn, nameOf, targetOf } from "./target.ts";

/** Keys that a course may act on by itself. Others only fill in fields or press buttons, which is recorded as such. */
const KEYS = ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "PageUp", "PageDown", "Home", "End", "Escape", "Enter", " "];
const DRAG_DISTANCE = 12;

const isTextField = (element: Element) =>
  element.localName === "textarea" ||
  (element as HTMLElement).isContentEditable ||
  (element.localName === "input" && !["button", "submit", "reset", "checkbox", "radio", "file", "image"].includes((element as HTMLInputElement).type));

/** Notes what a person does in the course, so that Track can do it again. */
export class Watcher {
  readonly #course: () => Window | null;
  readonly #now: () => number;
  readonly #seen = new WeakSet<Document>();
  readonly #timer: ReturnType<typeof setInterval>;
  #actions: Action[] = [];
  #last: number;
  #stopped = false;
  /** The checkbox or field that the browser clicks too when its label is clicked. */
  #labelled: Element | null = null;
  #pressed: { element: Element; x: number; y: number } | null = null;

  constructor(course: () => Window | null, now: () => number = () => performance.now()) {
    this.#course = course;
    this.#now = now;
    this.#last = now();
    this.#watch();
    // A lesson moves from page to page, and each is a new document.
    this.#timer = setInterval(() => this.#watch(), 50);
  }

  stop(): Action[] {
    this.#stopped = true;
    clearInterval(this.#timer);
    this.#pause();
    return this.#actions;
  }

  #watch(): void {
    const course = this.#course();
    if (!course) return;
    for (const { document } of documentsIn(course)) {
      if (this.#seen.has(document)) continue;
      this.#seen.add(document);
      const on = <K extends keyof DocumentEventMap>(kind: K, note: (element: Element, event: DocumentEventMap[K]) => void) =>
        document.addEventListener(
          kind,
          (event) => {
            // The person's own doing only, not what the course's scripts do.
            const element = event.composedPath()[0] as Element | undefined;
            if (!this.#stopped && event.isTrusted && element?.nodeType === 1) note(element, event);
          },
          true,
        );
      on("click", (element, event) => this.#click(element, event));
      on("input", (element) => this.#input(element));
      on("keydown", (element, event) => this.#key(element, event));
      on("pointerdown", (element, { clientX: x, clientY: y }) => (this.#pressed = { element, x, y }));
      on("pointerup", (_, { clientX, clientY }) => {
        const start = this.#pressed;
        this.#pressed = null;
        if (!start || Math.hypot(clientX - start.x, clientY - start.y) < DRAG_DISTANCE) return;
        // Selecting text is not dragging, and a slider reports its new value by itself.
        if (isTextField(start.element) || !document.getSelection()?.isCollapsed) return;
        this.#add({ do: "drag", target: this.#target(start.element) });
      });
      on("dragstart", (element) => {
        this.#pressed = null;
        this.#add({ do: "drag", target: this.#target(element) });
      });
    }
  }

  #target(element: Element): string {
    return targetOf(this.#course()!, element);
  }

  #pause(): void {
    const now = this.#now();
    const seconds = Math.round((now - this.#last) / 100) / 10;
    this.#last = now;
    if (seconds > 0) this.#actions.push({ do: "wait", seconds });
  }

  #add(action: Action): void {
    this.#pause();
    this.#actions.push(action);
  }

  #click(element: Element, event: MouseEvent): void {
    if (element === this.#labelled) {
      this.#labelled = null;
      return;
    }
    // Clicking in a text field only moves the cursor, and a list or slider is recorded by its value.
    if (isTextField(element) || element.localName === "select" || element.localName === "option") return;
    const label = element.closest("label");
    this.#labelled = label && label.control !== element ? label.control : null;

    const name = nameOf(element).slice(0, 80);
    const action: Action = { do: "click", target: this.#target(element), ...(name && { label: name }) };
    if (element.localName === "canvas" || element.localName === "img" || element.localName === "svg") {
      const box = element.getBoundingClientRect();
      const part = (from: number, size: number) => Math.round((from / size) * 1000) / 1000;
      if (event.detail > 0) action.at = [part(event.clientX - box.left, box.width), part(event.clientY - box.top, box.height)];
    }
    this.#add(action);
  }

  #input(element: Element): void {
    if (element.localName === "select") {
      this.#add({ do: "choose", target: this.#target(element), option: (element as HTMLSelectElement).value });
      return;
    }
    const field = element.closest<HTMLElement>("[contenteditable]") ?? (element as HTMLElement);
    if (!isTextField(field)) return;
    const text = (field.isContentEditable ? field.textContent : (field as HTMLInputElement).value) ?? "";
    const target = this.#target(field);
    const last = this.#actions.at(-1);
    // One entry for the finished text, not one for each letter.
    if (last?.do === "type" && last.target === target) last.text = text;
    else this.#add({ do: "type", target, text });
  }

  #key(element: Element, event: KeyboardEvent): void {
    if (!KEYS.includes(event.key) || event.ctrlKey || event.altKey || event.metaKey || event.repeat) return;
    if (isTextField(element) || element.localName === "select") return;
    // The browser turns these into a click, which is recorded.
    const clicks = event.key === "Enter" ? "button, a[href], summary, input" : "button, summary, input";
    if ((event.key === "Enter" || event.key === " ") && element.matches(clicks)) return;
    this.#add({ do: "press", key: event.key });
  }
}
