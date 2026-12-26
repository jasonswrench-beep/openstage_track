import { setUpCourse } from "./course.ts";
import { setUpPaneKeys, setUpSplitters } from "./panes.ts";
import { setUpTheme } from "./theme.ts";

const byId = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

setUpTheme(byId<HTMLSelectElement>("theme"));

const resetPanes = setUpSplitters(byId("workspace"));
byId("reset-panes").addEventListener("click", () => {
  resetPanes();
  byId("announce").textContent = "Pane sizes reset.";
});

// The order on screen, left to right and then down. Ctrl+1 to Ctrl+4 follow it.
const pressPaneKey = setUpPaneKeys(["pane-tree", "pane-course", "pane-data", "pane-log"].map((id) => byId(id)));

const shortcuts = byId<HTMLDialogElement>("shortcuts");
const showShortcuts = () => {
  if (!shortcuts.open) shortcuts.showModal();
};
byId("show-shortcuts").addEventListener("click", showShortcuts);
document.addEventListener("keydown", (event) => {
  if (event.key !== "F1") return;
  event.preventDefault();
  showShortcuts();
});

setUpCourse(byId, (press) => {
  if (press.key === "F1") showShortcuts();
  else pressPaneKey(press);
});

if (import.meta.env.DEV && new URLSearchParams(location.search).has("sample")) {
  const { fillWithSample } = await import("./sample.ts");
  fillWithSample(byId);
}
