import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { showLog } from "./calllog.ts";
import { showData } from "./datamodel.ts";
import { el } from "./dom.ts";
import { addPlayProblems, type PlayProblem, showFindings } from "./findings.ts";
import { commandKey, pressOf } from "./keys.ts";
import type { KeyPress } from "./panes.ts";
import { setUpStatements } from "./statements.ts";
import { showTree } from "./tree.ts";
import type { CourseUpdate, Finding, Group, LaunchItem, OpenedPackage, TreeNode } from "./types.ts";

/** How long a closed course gets to report its last calls before the program is told that it has gone. */
const LAST_CALLS = 1000;

/** The last one is for a lesson on another website, which has to reach the record store on this computer. */
const FRAME_RIGHTS = "autoplay; fullscreen; loopback-network";

const titleOf = (item: Group) => item.title?.trim() || item.identifier;

/** The website that a cmi5 or xAPI lesson is on, if it is not in the package. Playing it connects to that site. */
function siteOf({ activity, href }: LaunchItem): string | null {
  if (!activity || !/^https?:/i.test(href)) return null;
  try {
    return new URL(href).host;
  } catch {
    return null;
  }
}

/** The package as a tree. A lesson's id is its place in the report, because a faulty package can repeat identifiers. */
export function treeOf({ name, report }: OpenedPackage): TreeNode {
  const groups = report.course?.blocks ?? report.modules ?? [];
  const organizations = [...new Set(report.items.map((item) => item.organization))];
  const children = organizations.map((id): TreeNode => {
    const organization = report.organizations?.find(({ identifier }) => identifier === id) ?? { identifier: id, title: null };
    const label = titleOf(organization);
    const top: TreeNode = { id: `organization ${id}`, label: id === report.default_organization ? `${label} (default)` : label, children: [] };
    const nodes = new Map<number, TreeNode>();
    report.items.forEach((item, at) => {
      if (item.organization !== id) return;
      let parent = top;
      for (const place of item.activity?.blocks ?? item.modules ?? []) {
        let node = nodes.get(place);
        if (!node) {
          node = { id: `group ${place}`, label: titleOf(groups[place]), children: [] };
          nodes.set(place, node);
          parent.children!.push(node);
        }
        parent = node;
      }
      const site = siteOf(item);
      parent.children!.push({ id: String(at), label: site ? `${titleOf(item)} (on ${site})` : titleOf(item) });
    });
    return top;
  });
  return { id: "package", label: name, children: children.length === 1 ? children[0].children : children };
}

/** What the scenario bar needs from the package and course panes. */
export interface CourseView {
  /** Calls back with the lessons that can be played whenever a package opens. */
  onOpen(listener: (lessons: string[], scorm: boolean) => void): void;
  /** Calls back when a lesson is played by hand. */
  onPlay(listener: (item: number) => void): void;
  /** Calls back whenever the program has news about the course or a scenario. */
  onChange(listener: () => void): void;
  /** Shows a scenario's page in the course pane in place of what is there, or nothing. */
  showStage(url: string | null, title: string): void;
  complain(text: string): void;
  say(text: string): void;
  /** Shows and announces that something was saved. */
  saved(text: string): void;
}

/** Opens packages and plays their lessons. `onKey` gets the key presses that the course passes back to the window. */
export function setUpCourse(byId: (id: string) => HTMLElement, onKey: (press: KeyPress) => void): CourseView {
  const tree = byId("tree");
  const course = byId("course");
  const openButton = byId("open-package") as HTMLButtonElement;
  const saveButton = byId("save-report") as HTMLButtonElement;
  const startOver = byId("start-over");
  const closeCourse = byId("close-course");
  const say = (text: string) => (byId("announce").textContent = text);
  const complain = (text: string) => (byId("notice").textContent = text);

  const saved = (text: string) => (byId("saved").textContent = text);
  const statements = setUpStatements(byId, say, saved, complain);

  // What the course, data and log panes show while they are empty.
  const blank = new Map([course, byId("data"), byId("log")].map((body) => [body, [...body.childNodes]]));
  const clear = (body: HTMLElement) => body.replaceChildren(...blank.get(body)!);

  let items: LaunchItem[] = [];
  let findings: Finding[] = [];
  let playable = true;
  let playProblems: PlayProblem[] = [];
  /** The lesson that a person chose, and the one that plays. SCORM 2004 rules can open another one. */
  let asked: number | null = null;
  let playing: number | null = null;
  let markLesson = (_: string) => {};
  let frame: HTMLIFrameElement | null = null;
  let ending: ReturnType<typeof setTimeout> | undefined;

  const listeners = { open: (_: string[], _scorm: boolean) => {}, play: (_: number) => {}, change: () => {} };

  /** The log on show, and how much of it is. */
  let source = 0;
  let addLines: ReturnType<typeof showLog> | null = null;
  let nextLine = 0;
  /** Counts opened packages, so that news about an earlier one is not shown. */
  let generation = 0;
  let updating = false;
  let changed = false;

  const startLog = () => {
    nextLine = 0;
    addLines = null;
    clear(byId("data"));
    clear(byId("log"));
  };

  const showProblems = () => {
    byId("problems-heading").textContent = `Problems (${findings.length + playProblems.length})`;
    showFindings(byId("problems"), findings, playProblems, playable);
  };

  /** Shows which lesson plays now that the course has opened another one by itself. */
  const follow = (item: number) => {
    if (playing === null || item === playing) return;
    playing = item;
    const title = titleOf(items[item]);
    if (frame) frame.title = title;
    markLesson(String(item));
    listeners.play(item);
    say(`Playing ${title}. Press ${commandKey} 2 to go to it.`);
  };

  const update = async () => {
    changed = true;
    if (updating) return;
    updating = true;
    try {
      while (changed) {
        changed = false;
        const asked = generation;
        const { source: now, byHand, item, log, data } = await invoke<CourseUpdate>("course_update", { source, first: nextLine });
        if (asked !== generation) {
          changed = true;
          continue;
        }
        if (now !== source) {
          source = now;
          startLog();
          // The log of the lessons played by hand now comes from its beginning. A scenario shows its warnings in its results.
          if (byHand) playProblems = [];
        }
        if (item !== null) follow(item);
        if (log.length > 0) {
          addLines ??= showLog(byId("log"));
          addLines(log);
          nextLine = log.at(-1)!.index + 1;
          if (byHand) {
            const found = addPlayProblems(playProblems, log);
            showProblems();
            if (found.length > 0) say(`Problem found while playing: ${found.map(({ message }) => message).join(" ")}`);
          }
        }
        if (Object.keys(data.values).length > 0) showData(byId("data"), data.values, data.fromEarlierVisit);
        await statements.update();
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
    startOver.hidden = closeCourse.hidden = !next || playing === null;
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

  const closePlayed = () => {
    showFrame(null);
    // A page that closes normally reports it. This is for one that no longer answers.
    ending = setTimeout(() => void invoke("end_course"), LAST_CALLS);
  };

  const play = async (item: number, newAttempt = false) => {
    complain("");
    const title = titleOf(items[item]);
    try {
      const url = await invoke<string>("play", { item, newAttempt });
      playing = asked = item;
      showFrame(el("iframe", { title, src: url, allow: FRAME_RIGHTS }));
      listeners.play(item);
      say(`Playing ${title}. Press ${commandKey} 2 to go to it.`);
    } catch (error) {
      complain(`${title} can't be played: ${error}`);
    }
  };

  const show = (opened: OpenedPackage) => {
    generation++;
    source = 0;
    startLog();
    items = opened.report.items;
    findings = opened.report.findings;
    playable = opened.cannotPlay === null;
    playProblems = [];
    showFrame(null);
    const usesStatements = opened.report.standard === "cmi5" || opened.report.standard === "xapi";
    listeners.open(playable ? items.map(titleOf) : [], !usesStatements);
    statements.reset(usesStatements);

    if (playable) {
      markLesson = showTree(tree, [treeOf(opened)], (node) => {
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
    byId("problems-heading").hidden = byId("problems").hidden = false;
    showProblems();
    say(`${opened.name} ${playable ? "is open" : "can't be played"}. ${findings.length === 1 ? "1 problem" : `${findings.length || "No"} problems`} found.`);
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
      // So that the next key press goes somewhere that can be seen.
      if (!hadFocus && document.activeElement === document.body) (tree.querySelector<HTMLElement>('[tabindex="0"]') ?? tree).focus();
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

  /** Acts on Ctrl+O and Ctrl+S. Says whether the key press was one of them. */
  const pressFileKey = (press: KeyPress): boolean => {
    const key = press.key.toLowerCase();
    if ((key !== "o" && key !== "s") || !press.ctrlKey || press.shiftKey) return false;
    if (document.querySelector("dialog[open]")) return true;
    if (key === "o") chooseAndOpen();
    else void saveReport();
    return true;
  };
  document.addEventListener("keydown", (event) => {
    const press = pressOf(event);
    if (press && pressFileKey(press)) event.preventDefault();
  });

  startOver.addEventListener("click", () => {
    if (playing !== null && asked !== null) void play(asked, true);
  });
  closeCourse.addEventListener("click", () => {
    closePlayed();
    course.focus();
    say("Course closed.");
  });

  addEventListener("message", (event) => {
    if (!frame || event.source !== frame.contentWindow || event.origin !== new URL(frame.src).origin) return;
    const { type, key, shiftKey, ctrlKey } = Object(event.data) as Record<string, unknown>;
    if (type === "openstage-track:key" && typeof key === "string") {
      const press = { key, shiftKey: shiftKey === true, ctrlKey: ctrlKey === true };
      if (!pressFileKey(press)) onKey(press);
    }
  });

  // Without this, a file dropped on the window would replace Track's page.
  for (const kind of ["dragover", "drop"]) document.addEventListener(kind, (event) => event.preventDefault());

  if (isTauri()) {
    void listen("course-changed", () => {
      void update();
      listeners.change();
    });
    // The program may have been started with a package. Asked first, so that Open package is never held up by the answer.
    void invoke<string | null>("chosen_package").then((name) => {
      if (name !== null) void open(async () => name);
    });
  }

  return {
    onOpen: (listener) => (listeners.open = listener),
    onPlay: (listener) => (listeners.play = listener),
    onChange: (listener) => (listeners.change = listener),
    showStage: (url, title) => {
      if (playing !== null) closePlayed();
      playing = null;
      showFrame(url === null ? null : el("iframe", { title, src: url, allow: FRAME_RIGHTS }));
    },
    complain,
    say,
    saved,
  };
}
