/**
 * Hands the Track window its shortcut keys. A key pressed inside a frame is
 * invisible to the page around it, so without this the keyboard would be stuck
 * in the course.
 */
export interface KeyMessage {
  type: "openstage-track:key";
  key: string;
  shiftKey: boolean;
  /** Also true for Command on a Mac. */
  ctrlKey: boolean;
}

/** Ctrl, or Command on a Mac. Not both. */
const hasCommand = (event: Pick<KeyboardEvent, "ctrlKey" | "metaKey">) => event.ctrlKey !== event.metaKey;

export function isWindowShortcut(
  event: Pick<KeyboardEvent, "key" | "shiftKey" | "ctrlKey" | "altKey" | "metaKey">,
): boolean {
  if (event.altKey) return false;
  if (event.ctrlKey || event.metaKey) return hasCommand(event) && !event.shiftKey && /^[1-5os]$/i.test(event.key);
  return event.key === "F6" || (event.key === "F1" && !event.shiftKey);
}

/** Passes on shortcuts pressed in this page or in any same-origin frame in it. */
export function forwardShortcuts(page: Window): void {
  const pass = (event: KeyboardEvent) => {
    if (event.defaultPrevented || !isWindowShortcut(event)) return;
    event.preventDefault();
    const { key, shiftKey } = event;
    const message: KeyMessage = { type: "openstage-track:key", key, shiftKey, ctrlKey: hasCommand(event) };
    // Holds nothing private, and the window checks the sender.
    page.parent.postMessage(message, "*");
  };

  // Moves `pass` behind every listener the course has added by now, so that the
  // course gets to use the key first.
  const onKey = (event: KeyboardEvent) => {
    event.currentTarget?.removeEventListener("keydown", pass as EventListener);
    event.currentTarget?.addEventListener("keydown", pass as EventListener);
  };

  // Adding the same listener twice does nothing, so frames can be visited again
  // whenever they might hold a new page: when one loads, and when the focus
  // moves into one or a page gives way to the next, which may be slow to load.
  const visit = () => watch(page);
  const visitNext = () => page.setTimeout(visit);
  const watch = (target: Window) => {
    try {
      target.addEventListener("keydown", onKey, true);
      target.addEventListener("blur", visit);
      target.addEventListener("pagehide", visitNext);
      // A frame's load event does not bubble, but it can be captured.
      target.document.addEventListener("load", visit, true);
    } catch {
      return; // A frame from another site.
    }
    for (let index = 0; index < target.length; index += 1) {
      const frame = target[index];
      if (frame) watch(frame);
    }
  };
  watch(page);
}
