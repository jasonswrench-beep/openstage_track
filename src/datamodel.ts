import { brief, el } from "./dom.ts";

/** Lets a long element name, such as cmi.student_data.max_time_allowed, wrap after a dot or underscore. */
const breakable = (name: string) => name.split(/(?<=[._])/).flatMap((part, at) => (at ? [el("wbr"), part] : [part]));

/**
 * Fills the learner data pane with every element and its current value. Call it again whenever they change. `earlier` says
 * that the lesson has sent nothing this time, so that its last results don't pass for new ones.
 */
export function showData(body: HTMLElement, values: Record<string, string>, earlier = false): void {
  const { scrollTop } = body;
  // What the person opened, and where the focus is, must outlast new values.
  const nameOf = (node: Element) => node.closest("tr")!.querySelector("th")!.textContent!;
  const open = new Set([...body.querySelectorAll("details[open]")].map(nameOf));
  const focused = body.contains(document.activeElement) && document.activeElement!.localName === "summary" ? nameOf(document.activeElement!) : null;
  body.replaceChildren(
    ...(earlier
      ? [
          el(
            "p",
            { class: "earlier" },
            el("strong", {}, "⚠ Not from this visit. "),
            "The lesson has sent nothing since you opened it. The results below are from an earlier visit, and an LMS keeps them.",
          ),
        ]
      : []),
    el(
      "table",
      { "aria-labelledby": "data-heading" },
      el("thead", {}, el("tr", {}, el("th", { scope: "col" }, "Element"), el("th", { scope: "col" }, "Value"))),
      el(
        "tbody",
        {},
        ...Object.entries(values).map(([name, value]) =>
          el("tr", {}, el("th", { scope: "row" }, ...breakable(name)), value === "" ? el("td", { class: "blank" }, "(empty)") : el("td", {}, brief(value))),
        ),
      ),
    ),
  );
  for (const details of body.querySelectorAll("details")) {
    const name = nameOf(details);
    details.open = open.has(name);
    if (name === focused) details.querySelector("summary")!.focus({ preventScroll: true });
  }
  body.scrollTop = scrollTop;
}
