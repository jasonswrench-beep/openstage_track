import { el } from "./dom.ts";

/** Fills the learner data pane with every element and its current value. Call it again whenever they change. */
export function showData(body: HTMLElement, values: Record<string, string>): void {
  const { scrollTop } = body;
  body.replaceChildren(
    el(
      "table",
      { "aria-labelledby": "data-heading" },
      el("thead", {}, el("tr", {}, el("th", { scope: "col" }, "Element"), el("th", { scope: "col" }, "Value"))),
      el(
        "tbody",
        {},
        ...Object.entries(values).map(([name, value]) =>
          el("tr", {}, el("th", { scope: "row" }, name), value === "" ? el("td", { class: "blank" }, "(empty)") : el("td", {}, value)),
        ),
      ),
    ),
  );
  body.scrollTop = scrollTop;
}
