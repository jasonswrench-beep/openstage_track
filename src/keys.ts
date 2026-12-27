import type { KeyPress } from "./panes.ts";

export const onMac = /^Mac/.test(navigator.platform);

/** What to call the key that shortcuts are pressed with. */
export const commandKey = onMac ? "Command" : "Control";

/** A key press with Command counted as Ctrl, or null for a combination that Track never uses. */
export function pressOf({ key, shiftKey, ctrlKey, altKey, metaKey }: KeyboardEvent): KeyPress | null {
  if (altKey || (ctrlKey && metaKey)) return null;
  return { key, shiftKey, ctrlKey: ctrlKey || metaKey };
}

/** The page is written with the Windows names of keys. This gives them their Mac names. */
export function nameKeysForMac(page: Document): void {
  for (const key of page.querySelectorAll("kbd")) if (key.textContent === "Ctrl") key.textContent = "Command";
  for (const control of page.querySelectorAll("[aria-keyshortcuts]")) {
    control.setAttribute("aria-keyshortcuts", control.getAttribute("aria-keyshortcuts")!.replace("Control", "Meta"));
  }
  page.getElementById("mac-keys")!.hidden = false;
}
