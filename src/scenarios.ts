import { invoke, isTauri } from "@tauri-apps/api/core";
import type { CourseView } from "./course.ts";
import { el } from "./dom.ts";
import { commandKey } from "./keys.ts";
import { showResults } from "./results.ts";
import type { Library, RunResult, RunStatus } from "./types.ts";

/** Makes the scenario bar work. Returns a function that moves the focus to it. */
export function setUpScenarios(byId: <T extends HTMLElement>(id: string) => T, course: CourseView): () => void {
  const scenario = byId<HTMLSelectElement>("scenario");
  const lesson = byId<HTMLSelectElement>("lesson");
  const profiles = byId<HTMLDetailsElement>("profiles");
  const run = byId<HTMLButtonElement>("run");
  const replay = byId<HTMLButtonElement>("replay");
  const stop = byId<HTMLButtonElement>("stop");
  const turn = byId("turn");
  const dialog = byId<HTMLDialogElement>("results");

  let library: Library = { scenarios: [], profiles: [], problems: [] };
  let canPlay = false;
  /** LMS profiles are about SCORM calls, so other courses run once, without a choice. */
  let usesProfiles = true;
  let status: RunStatus | null = null;
  let stage: string | null = null;
  let results: RunResult[] = [];

  const checkedProfiles = () => [...byId("profile-list").querySelectorAll<HTMLInputElement>("input:checked")].map((box) => box.value);
  const chosenProfiles = () => (usesProfiles ? checkedProfiles() : ["standard"]);
  const isRecorded = () => status?.recorded.some(([item, id]) => item === Number(lesson.value) && id === scenario.value) ?? false;

  const note = (): string => {
    if (status?.running && status.step) {
      const { step, profiles, done } = status;
      const where = profiles.length > 1 ? `${profiles[done]?.name ?? ""}, ${done + 1} of ${profiles.length}. ` : "";
      // The person's own step is spelled out below the bar.
      return `${where}Step ${step.number} of ${step.total}${status.learner ? "" : `: ${step.text}`}`;
    }
    if (!canPlay) return "Open a package to run a scenario on it.";
    return library.scenarios.find(({ id }) => id === scenario.value)?.description ?? "";
  };

  const show = () => {
    const running = status?.running ?? false;
    const chosen = chosenProfiles();
    const names = library.profiles.filter(({ id }) => chosen.includes(id)).map(({ name }) => name);
    byId("profiles-chosen").textContent = names.length > 1 ? `${names.length} profiles` : (names[0] ?? "none");
    byId("scenario-note").textContent = note();
    const hadFocus = document.activeElement;
    run.disabled = running || !canPlay || chosen.length === 0;
    replay.disabled = run.disabled || !isRecorded();
    scenario.disabled = lesson.disabled = running;
    run.hidden = replay.hidden = running;
    stop.hidden = !running;
    profiles.hidden = running || !usesProfiles;
    byId("add-scenario").hidden = running;
    byId("show-results").hidden = running || results.length === 0;
    if (running && (hadFocus === run || hadFocus === replay)) stop.focus();

    const learner = status?.learner ?? null;
    const doneHadFocus = document.activeElement === byId("turn-done");
    if (learner && turn.hidden) course.say(`Your turn. ${learner.instructions} Then press ${commandKey} 5 and choose Done.`);
    turn.hidden = learner === null;
    byId("instructions").textContent = learner?.instructions ?? "";
    if (doneHadFocus && turn.hidden) (running ? stop : run).focus();
  };

  const fill = (list: HTMLSelectElement, options: { value: string; text: string }[]) => {
    const before = list.value;
    list.replaceChildren(...options.map(({ value, text }) => el("option", { value }, text)));
    if (options.some(({ value }) => value === before)) list.value = before;
  };

  const loadLibrary = async () => {
    const chosen = checkedProfiles();
    library = await invoke<Library>("scenario_library");
    fill(scenario, library.scenarios.map(({ id, name }) => ({ value: id, text: name })));
    byId("profile-list").replaceChildren(
      ...library.profiles.map(({ id, name, description }, at) => {
        const box = el("input", { type: "checkbox", value: id, id: `profile-${at}`, "aria-describedby": `profile-about-${at}` });
        box.checked = chosen.length > 0 ? chosen.includes(id) : at === 0;
        return el(
          "div",
          { class: "profile" },
          box,
          el("label", { for: `profile-${at}` }, name),
          el("p", { id: `profile-about-${at}` }, description),
        );
      }),
    );
    if (library.problems.length > 0) course.complain(`Some files that you added can't be read. ${library.problems.join(" ")}`);
    show();
  };

  /** Shows the page of the profile that runs now, and the results once all are done. */
  const update = async () => {
    const before = status;
    status = await invoke<RunStatus>("scenario_status");
    if (status.stageUrl !== stage) {
      stage = status.stageUrl;
      course.showStage(stage, `Scenario: ${status.scenario?.name ?? ""}`);
    }
    if (before?.running && !status.running) {
      results = await invoke<RunResult[]>("scenario_results");
      if (results.length > 0) openResults();
    }
    show();
  };
  // One question at a time, so that answers can't arrive in the wrong order.
  let asking = false;
  let askAgain = false;
  const refresh = async () => {
    askAgain = true;
    if (asking) return;
    asking = true;
    try {
      while (askAgain) {
        askAgain = false;
        await update();
      }
    } catch (error) {
      course.complain(`The scenario's progress could not be shown: ${error}`);
    } finally {
      asking = false;
    }
  };

  const openResults = () => {
    const way = import.meta.env.VITE_WAY;
    const fill = () => {
      showResults(byId("results-title"), byId("results-body"), results);
      byId("results-notice").textContent = "";
      byId("save-scenario").hidden = !isRecorded();
    };
    const open = () => {
      dialog.showModal();
      byId("results-title").focus();
    };
    if (way === "fill-after") {
      open();
      fill();
    } else if (way === "later") {
      fill();
      setTimeout(open, 300);
    } else if (way === "not-modal") {
      fill();
      const rest = [...document.body.children].filter((element) => element !== dialog && element instanceof HTMLElement) as HTMLElement[];
      for (const element of rest) element.inert = true;
      const escape = (event: KeyboardEvent) => {
        if (event.key === "Escape") dialog.close();
      };
      document.addEventListener("keydown", escape);
      dialog.addEventListener("close", () => {
        document.removeEventListener("keydown", escape);
        for (const element of rest) element.inert = false;
      }, { once: true });
      dialog.show();
      byId("results-title").focus();
    } else {
      fill();
      open();
    }
  };

  const start = async (again: boolean) => {
    course.complain("");
    course.saved("");
    profiles.open = false;
    try {
      await invoke("run_scenario", { item: Number(lesson.value), scenario: scenario.value, profiles: chosenProfiles(), replay: again });
      results = [];
      await refresh();
    } catch (error) {
      course.complain(`The scenario can't run: ${error}.`);
    }
  };

  run.addEventListener("click", () => void start(false));
  replay.addEventListener("click", () => void start(true));
  stop.addEventListener("click", () => void invoke("stop_scenario"));
  byId("turn-done").addEventListener("click", () => void invoke("learner_done"));
  byId("show-results").addEventListener("click", openResults);
  for (const control of [scenario, lesson, byId("profile-list")]) control.addEventListener("change", show);

  byId("add-scenario").addEventListener("click", async () => {
    course.complain("");
    if (!isTauri()) return course.complain("Files can be added only in the OpenStage Track program, not in a browser.");
    try {
      const added = await invoke<{ kind: "scenario" | "profile"; id: string; name: string } | null>("add_scenario_file");
      if (!added) return;
      await loadLibrary();
      if (added.kind === "scenario") scenario.value = added.id;
      else byId("profile-list").querySelector<HTMLInputElement>(`input[value="${CSS.escape(added.id)}"]`)!.checked = true;
      show();
      course.say(`${added.name} was added and chosen.`);
    } catch (error) {
      course.complain(`The file was not added. ${error}`);
    }
  });

  byId("save-scenario").addEventListener("click", async () => {
    try {
      const saved = await invoke<boolean>("save_scenario", { item: Number(lesson.value), scenario: scenario.value });
      if (!saved) return;
      await loadLibrary();
      dialog.close();
      course.saved("✓ The scenario was saved and added to the list of scenarios.");
    } catch (error) {
      byId("results-notice").textContent = `The scenario was not saved. ${error}`;
    }
  });

  profiles.addEventListener("keydown", (event) => {
    if (event.key !== "Escape" || !profiles.open) return;
    profiles.open = false;
    profiles.querySelector("summary")!.focus();
  });
  document.addEventListener("pointerdown", (event) => {
    if (!profiles.contains(event.target as Node)) profiles.open = false;
  });

  course.onOpen((lessons, scorm) => {
    usesProfiles = scorm;
    canPlay = lessons.length > 0;
    results = [];
    status = null;
    stage = null;
    fill(lesson, lessons.map((text, at) => ({ value: String(at), text })));
    lesson.value = "0";
    byId("scenario-lesson").hidden = lessons.length < 2;
    show();
  });
  course.onPlay((item) => {
    lesson.value = String(item);
    show();
  });
  course.onChange(() => void refresh());

  show();
  if (isTauri()) void loadLibrary().catch((error) => course.complain(`The scenarios could not be listed: ${error}`));

  return () => (turn.hidden ? (stop.hidden ? scenario : stop) : byId("turn-done")).focus();
}
