import { isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

export type ThemeChoice = "system" | "light" | "dark";

const STORED = "track.theme";

export function parseTheme(saved: string | null): ThemeChoice {
  return saved === "light" || saved === "dark" ? saved : "system";
}

/** Applies the saved theme and keeps the menu, the page and the title bar in step with it. */
export function setUpTheme(menu: HTMLSelectElement): void {
  const systemDark = matchMedia("(prefers-color-scheme: dark)");
  let choice = parseTheme(localStorage.getItem(STORED));

  const paint = () => {
    document.documentElement.dataset.theme = choice === "system" ? (systemDark.matches ? "dark" : "light") : choice;
  };
  const apply = () => {
    paint();
    if (isTauri()) {
      getCurrentWindow()
        .setTheme(choice === "system" ? null : choice)
        .catch((error: unknown) => console.error("The title bar's theme could not be set.", error));
    }
  };

  menu.value = choice;
  menu.addEventListener("change", () => {
    choice = parseTheme(menu.value);
    localStorage.setItem(STORED, choice);
    apply();
  });
  systemDark.addEventListener("change", paint);
  apply();
}
