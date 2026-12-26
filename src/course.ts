import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { showLog } from "./calllog.ts";
import { showData } from "./datamodel.ts";
import { el } from "./dom.ts";
import { showFindings } from "./findings.ts";
import type { KeyPress } from "./panes.ts";
import { showTree } from "./tree.ts";
import type { CourseUpdate, LaunchItem, OpenedPackage, TreeNode } from "./types.ts";

/** How long a closed course gets to report its last calls before the program is told that it has gone. */
const LAST_CALLS = 1000;

const titleOf = (item: LaunchItem) => item.title?.trim() || item.identifier;

/** The package as a tree. An item's id is its place in the report, because a faulty package can repeat identifiers. */
export function treeOf({ name, report }: OpenedPackage): TreeNode {
  const lessons = report.items.map((item, at) => ({ id: String(at), label: titleOf(item), organization: item.organization }));
  const organizations = [...new Set(report.items.map((item) => item.organization))];
  if (organizations.length < 2) return { id: "package", label: name, children: lessons };
  return {
    id: "package",
    label: name,
    children: organizations.map((id) => ({
      id: `organization ${id}`,
      label: id === report.default_organization ? `${id} (default)` : id,
      children: lessons.filter((lesson) => lesson.organization === id),
    })),
  };
}

/** Opens packages and plays their lessons. `onKey` gets the key presses that the course passes back to the window. */
export function setUpCourse(byId: (id: string) => HTMLElement, onKey: (press: KeyPress) => void): void {
  const tree = byId("tree");
  const course = byId("course");
  const openButton = byId("open-package") as HTMLButtonElement;
  const saveButton = byId("save-report") as HTMLButtonElement;
  const startOver = byId("start-over");
  const closeCourse = byId("close-course");
  const say = (text: string) => (byId("announce").textContent = text);
  const complain = (text: string) => (byId("notice").textContent = text);

  const saved = (text: string) => (byId("saved").textContent = text);

  // What the course, data and log panes show while they are empty.
  const blank = new Map([course, byId("data"), byId("log")].map((body) => [body, [...body.childNodes]]));
  const clear = (body: HTMLElement) => body.replaceChildren(...blank.get(body)!);

  let items: LaunchItem[] = [];
  let playing: number | null = null;
  let frame: HTMLIFrameElement | null = null;
  let ending: ReturnType<typeof setTimeout> | undefined;

  let addLines: ReturnType<typeof showLog> | null = null;
  let nextLine = 0;
  /** Counts opened packages, so that news about an earlier one is not shown. */
  let generation = 0;
  let updating = false;
  let changed = false;

  const update = async () => {
    changed = true;
    if (updating) return;
    updating = true;
    try {
      while (changed) {
        changed = false;
        const asked = generation;
        const { log, data } = await invoke<CourseUpdate>("course_update", { first: nextLine });
        if (asked !== generation) {
          changed = true;
          continue;
        }
        if (log.length > 0) {
          addLines ??= showLog(byId("log"));
          addLines(log);
          nextLine = log.at(-1)!.index + 1;
        }
        if (Object.keys(data.values).length > 0) showData(byId("data"), data.values);
      }
    } catch (error) {
      complain(`The call log could not be updated: ${error}`);
    } finally {
      updating = false;
    }
  };

  const showFrame = (next: HTMLIFrameElement | null) => {
    clearTimeout(ending);
    const hadFocus = course.contains(document.activeElement);
    frame = next;
    startOver.hidden = closeCourse.hidden = !next;
    if (next) {
      course.replaceChildren(next);
      // The frame takes the focus now, so the pane itself is no longer a stop.
      course.removeAttribute("tabindex");
      if (hadFocus) next.focus();
    } else {
      playing = null;
      course.tabIndex = 0;
      clear(course);
    }
  };

  const play = async (item: number, newAttempt = false) => {
    complain("");
    const title = titleOf(items[item]);
    try {
      const url = await invoke<string>("play", { item, newAttempt });
      playing = item;
      showFrame(el("iframe", { title, src: url, allow: "autoplay; fullscreen" }));
      say(`Playing ${title}. Press Control 2 to go to it.`);
    } catch (error) {
      complain(`${title} can't be played: ${error}`);
    }
  };

  const show = (opened: OpenedPackage) => {
    generation++;
    nextLine = 0;
    addLines = null;
    items = opened.report.items;
    showFrame(null);
    clear(byId("data"));
    clear(byId("log"));

    if (opened.cannotPlay === null) {
      showTree(tree, [treeOf(opened)], (node) => {
        if (/^\d+$/.test(node.id)) void play(Number(node.id));
      });
    } else {
      tree.tabIndex = 0;
      tree.setAttribute("role", "group");
      tree.setAttribute("aria-labelledby", "tree-heading");
      tree.replaceChildren(el("p", { class: "empty" }, `${opened.name} can't be played. ${opened.cannotPlay}`));
    }

    saveButton.hidden = false;
    saved("");
    const { findings } = opened.report;
    byId("problems-heading").textContent = `Problems (${findings.length})`;
    byId("problems-heading").hidden = byId("problems").hidden = false;
    showFindings(byId("problems"), findings);
    say(`${opened.name} is open. ${findings.length === 1 ? "1 problem" : `${findings.length || "No"} problems`} found.`);
  };

  /** Opens the package that `choose` names, unless it names none. */
  const open = async (choose: () => Promise<string | null>) => {
    if (openButton.disabled) return;
    const hadFocus = document.activeElement === openButton;
    openButton.disabled = true;
    complain("");
    try {
      const name = await choose();
      if (name === null) return;
      openButton.textContent = "Opening…";
      say(`Opening ${name}.`);
      show(await invoke<OpenedPackage>("open_package"));
    } catch (error) {
      complain(`The package could not be opened: ${error}`);
    } finally {
      openButton.textContent = "Open package";
      openButton.disabled = false;
      if (hadFocus && document.activeElement === document.body) openButton.focus();
    }
  };
  const chooseAndOpen = () => {
    if (isTauri()) void open(() => invoke("choose_package"));
    else complain("Packages can be opened only in the OpenStage Track program, not in a browser.");
  };

  openButton.addEventListener("click", chooseAndOpen);

  const saveReport = async () => {
    if (saveButton.hidden || saveButton.disabled) return;
    const hadFocus = document.activeElement === saveButton;
    saveButton.disabled = true;
    complain("");
    saved("");
    try {
      const name = await invoke<string | null>("save_report");
      if (name !== null) saved(`✓ The report was saved as ${name}.`);
    } catch (error) {
      complain(`The report could not be saved: ${error}`);
    } finally {
      saveButton.disabled = false;
      if (hadFocus && document.activeElement === document.body) saveButton.focus();
    }
  };
  saveButton.addEventListener("click", () => void saveReport());

  document.addEventListener("keydown", (event) => {
    const key = event.key.toLowerCase();
    if ((key !== "o" && key !== "s") || !event.ctrlKey || event.shiftKey || event.altKey || event.metaKey) return;
    event.preventDefault();
    if (document.querySelector("dialog[open]")) return;
    if (key === "o") chooseAndOpen();
    else void saveReport();
  });

  startOver.addEventListener("click", () => {
    if (playing !== null) void play(playing, true);
  });
  closeCourse.addEventListener("click", () => {
    showFrame(null);
    course.focus();
    say("Course closed.");
    // A page that closes normally reports it. This is for one that no longer answers.
    ending = setTimeout(() => void invoke("end_course"), LAST_CALLS);
  });

  addEventListener("message", (event) => {
    if (!frame || event.source !== frame.contentWindow || event.origin !== new URL(frame.src).origin) return;
    const { type, key, shiftKey, ctrlKey } = Object(event.data) as Record<string, unknown>;
    if (type === "openstage-track:key" && typeof key === "string") onKey({ key, shiftKey: shiftKey === true, ctrlKey: ctrlKey === true });
  });

  // Without this, a file dropped on the window would replace Track's page.
  for (const kind of ["dragover", "drop"]) document.addEventListener(kind, (event) => event.preventDefault());

  if (isTauri()) {
    void listen("course-changed", () => void update());
    // The program may have been started with a package. Asked first, so that Open package is never held up by the answer.
    void invoke<string | null>("chosen_package").then((name) => {
      if (name !== null) void open(async () => name);
    });
  }
}
