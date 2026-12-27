import { setUpCourse } from "./course.ts";
import { nameKeysForMac, onMac, pressOf } from "./keys.ts";
import { type KeyPress, setUpPaneKeys, setUpSplitters } from "./panes.ts";
import { setUpScenarios } from "./scenarios.ts";
import { setUpTheme } from "./theme.ts";

const byId = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

if (onMac) nameKeysForMac(document);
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

const isBarKey = ({ key, ctrlKey, shiftKey }: KeyPress) => ctrlKey && !shiftKey && key === "5";
const course = setUpCourse(byId, (press) => {
  if (press.key === "F1") showShortcuts();
  else if (isBarKey(press)) goToBar();
  else pressPaneKey(press);
});
const goToBar = setUpScenarios(byId, course);
document.addEventListener("keydown", (event) => {
  const press = pressOf(event);
  if (!press || !isBarKey(press) || document.querySelector("dialog[open]")) return;
  event.preventDefault();
  goToBar();
});

if (import.meta.env.DEV && new URLSearchParams(location.search).has("sample")) {
  const { fillWithSample } = await import("./sample.ts");
  fillWithSample(byId);
}
