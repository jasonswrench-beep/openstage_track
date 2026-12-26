import { clamp, DEFAULT_LAYOUT, type Layout, LIMITS, parseLayout, resizeByKey, type Side } from "./layout.ts";

const STORED = "track.layout";
const SIDES: Side[] = ["tree", "data", "log"];

/** Makes the bars between the panes work by mouse and by keyboard. Returns a function that restores the default sizes. */
export function setUpSplitters(workspace: HTMLElement): () => void {
  let layout: Layout = parseLayout(localStorage.getItem(STORED));

  const bar = (side: Side) => document.getElementById(`split-${side}`)!;

  const show = () => {
    for (const side of SIDES) {
      workspace.style.setProperty(`--${side}`, `${layout[side]}fr`);
      bar(side).setAttribute("aria-valuenow", String(Math.round(layout[side])));
    }
    workspace.style.setProperty("--course", `${100 - layout.tree - layout.data}fr`);
    workspace.style.setProperty("--upper", `${100 - layout.log}fr`);
  };
  const save = () => localStorage.setItem(STORED, JSON.stringify(layout));

  for (const side of SIDES) {
    const element = bar(side);
    element.setAttribute("aria-valuemin", String(LIMITS[side].min));
    element.setAttribute("aria-valuemax", String(LIMITS[side].max));

    element.addEventListener("keydown", (event) => {
      if (event.ctrlKey || event.altKey || event.metaKey) return;
      const size = resizeByKey(side, layout[side], event.key);
      if (size === null) return;
      event.preventDefault();
      layout[side] = size;
      show();
      save();
    });

    element.addEventListener("pointerdown", (event) => {
      if (event.button !== 0) return;
      element.setPointerCapture(event.pointerId);
    });
    element.addEventListener("pointermove", (event) => {
      if (!element.hasPointerCapture(event.pointerId)) return;
      const box = workspace.getBoundingClientRect();
      const across = ((event.clientX - box.left) / box.width) * 100;
      const down = ((event.clientY - box.top) / box.height) * 100;
      layout[side] = clamp(side, { tree: across, data: 100 - across, log: 100 - down }[side]);
      show();
    });
    element.addEventListener("lostpointercapture", save);
  }

  show();
  return () => {
    layout = { ...DEFAULT_LAYOUT };
    show();
    save();
  };
}

/** F6 and Shift+F6 move between panes, and Ctrl+1 to Ctrl+4 go straight to one. */
export function setUpPaneKeys(panes: HTMLElement[]): void {
  const focusPane = (pane: HTMLElement) => {
    // A filled package tree takes the focus on its current item; an ordinary pane takes it itself.
    const target = pane.querySelector<HTMLElement>('.pane-body[tabindex="0"], [role="treeitem"][tabindex="0"]');
    target?.focus();
  };

  document.addEventListener("keydown", (event) => {
    if (document.querySelector("dialog[open]") || event.altKey || event.metaKey) return;
    const plainCtrl = event.ctrlKey && !event.shiftKey;
    if (event.key === "F6" && !event.ctrlKey) {
      event.preventDefault();
      const current = panes.findIndex((pane) => pane.contains(document.activeElement));
      const step = event.shiftKey ? -1 : 1;
      const next = current < 0 ? (event.shiftKey ? panes.length - 1 : 0) : (current + step + panes.length) % panes.length;
      focusPane(panes[next]);
    } else if (plainCtrl && /^[1-9]$/.test(event.key) && Number(event.key) <= panes.length) {
      event.preventDefault();
      focusPane(panes[Number(event.key) - 1]);
    }
  });
}
