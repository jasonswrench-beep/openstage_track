/**
 * A target names one part of the course, as text in a scenario file:
 *
 * - "#next" is a CSS selector.
 * - "text=Next" is a control or, failing that, any part with that text.
 * - "host >>> #next" looks inside the shadow root of the part before the arrows.
 * - "frame 0.1 >>> #next" looks only in the second frame of the first frame.
 *   Without it, every frame of the course is searched.
 */

const INNER = " >>> ";
const CONTROLS =
  'button, a, summary, label, option, input[type="button"], input[type="submit"], [role="button"], [role="link"], [role="tab"], [role="menuitem"], [role="radio"], [role="checkbox"], [role="option"], [onclick]';

const tidy = (text: string) => text.replace(/\s+/g, " ").trim();

/** Every document that can be reached from a window, outermost first, with its place among the frames. */
export function documentsIn(page: Window, place: number[] = []): { document: Document; place: string }[] {
  let found: { document: Document; place: string }[] = [];
  try {
    found = [{ document: page.document, place: place.join(".") }];
    for (let index = 0; index < page.length; index += 1) {
      const frame = page[index];
      if (frame) found.push(...documentsIn(frame, [...place, index]));
    }
  } catch {
    // A page from another site can't be looked into.
  }
  return found;
}

export function isVisible(element: Element): boolean {
  if (element.getClientRects().length === 0) return false;
  const style = element.ownerDocument.defaultView?.getComputedStyle(element);
  return style?.visibility !== "hidden" && style?.visibility !== "collapse";
}

const isUsable = (element: Element) => isVisible(element) && !element.matches(":disabled, [aria-disabled='true']");

export function nameOf(element: Element): string {
  const field = element as HTMLInputElement;
  const isButton = element.localName === "input" && ["button", "submit", "reset"].includes(field.type);
  return tidy(element.getAttribute("aria-label") || (isButton ? field.value : (element.textContent ?? "")) || element.getAttribute("title") || "");
}

function byText(root: ParentNode, wanted: string): Element[] {
  const text = tidy(wanted);
  const controls = [...root.querySelectorAll(CONTROLS)];
  const same = controls.filter((element) => nameOf(element) === text);
  const similar = controls.filter((element) => nameOf(element).toLowerCase().includes(text.toLowerCase()));
  // Of nested parts with the same text, the innermost is the one a learner clicks.
  const others = [...root.querySelectorAll("body *")]
    .filter((element) => !element.matches("script, style") && tidy(element.textContent ?? "") === text)
    .reverse();
  return [...same, ...others, ...similar];
}

const select = (root: ParentNode, selector: string) =>
  selector.startsWith("text=") ? byText(root, selector.slice("text=".length)) : [...root.querySelectorAll(selector)];

/** Finds what a target names, among the parts that a learner can see and use. Throws if the target is not valid. */
export function find(course: Window, target: string): Element | undefined {
  const parts = target.split(INNER);
  const frame = /^frame ([\d.]*)$/.exec(parts[0] ?? "")?.[1];
  if (frame !== undefined) parts.shift();
  for (const { document, place } of documentsIn(course)) {
    if (frame !== undefined && frame !== place) continue;
    let roots: ParentNode[] = [document];
    parts.forEach((part, at) => {
      const matches = roots.flatMap((root) => select(root, part));
      roots = at === parts.length - 1 ? matches : matches.flatMap((host) => host.shadowRoot ?? []);
    });
    const element = (roots as Element[]).find(isUsable);
    if (element) return element;
  }
  return undefined;
}

/** A selector for an element that is alone in its document or shadow root. */
function selectorIn(root: Document | ShadowRoot, element: Element): string {
  const escape = (text: string) => CSS.escape(text);
  const steps: string[] = [];
  for (let current: Element | null = element; current; current = current.parentElement) {
    if (current.id && root.querySelectorAll(`#${escape(current.id)}`).length === 1) {
      steps.unshift(`#${escape(current.id)}`);
      break;
    }
    const siblings: Element[] = [...(current.parentNode?.children ?? [])].filter((other) => other.localName === current!.localName);
    const position = siblings.length > 1 ? `:nth-of-type(${siblings.indexOf(current) + 1})` : "";
    steps.unshift(`${escape(current.localName)}${position}`);
  }
  return steps.join(" > ");
}

/** The target that names an element again when the scenario is repeated. */
export function targetOf(course: Window, element: Element): string {
  const parts: string[] = [];
  let current = element;
  for (;;) {
    const root = current.getRootNode() as Document | ShadowRoot;
    parts.unshift(selectorIn(root, current));
    if (!("host" in root)) break;
    current = root.host;
  }
  const target = parts.join(INNER);
  if (find(course, target) === element) return target;
  const place = documentsIn(course).find(({ document }) => document === element.ownerDocument)?.place;
  return place === undefined ? target : [`frame ${place}`, target].join(INNER);
}

/** All text that is visible in the course. */
export function visibleText(course: Window): string {
  return documentsIn(course)
    .map(({ document }) => tidy(document.body?.innerText ?? ""))
    .filter((text) => text !== "")
    .join("\n");
}
