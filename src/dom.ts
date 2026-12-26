/** Makes an element. Text is always set as text: much of what Track shows is written by a course, which is not trusted. */
export function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attributes: Record<string, string> = {},
  ...children: (Node | string)[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
  element.append(...children);
  return element;
}

const LONGEST = 300;

/** A value for a table cell. A long one is cut short, and opens in full by mouse or keyboard. */
export function brief(text: string): Node {
  if (text.length <= LONGEST) return document.createTextNode(text);
  const summary = el("summary", {}, `${text.slice(0, LONGEST / 3)}… `, el("span", { class: "more" }, "Show all"));
  return el("details", { class: "long" }, summary, el("div", {}, text));
}
