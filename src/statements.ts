import { invoke } from "@tauri-apps/api/core";
import { el } from "./dom.ts";
import type { StatementEntry } from "./types.ts";

type Json = Record<string, unknown>;

/** Reads a value inside a statement. A refused statement can have any shape, so nothing about it is certain. */
const inside = (value: unknown, ...path: string[]): unknown =>
  path.reduce<unknown>((at, name) => (typeof at === "object" && at !== null ? (at as Json)[name] : undefined), value);

const text = (value: unknown): string => (typeof value === "string" ? value : value === undefined ? "" : JSON.stringify(value));

/** The first text of a language map, such as {"en-US": "completed"}. */
const firstText = (map: unknown): string => {
  const found = typeof map === "object" && map !== null ? Object.values(map).find((value) => typeof value === "string" && value.trim()) : undefined;
  return text(found);
};

const lastPart = (iri: string): string => iri.replace(/\/+$/, "").split(/[/#]/).at(-1) || iri;

/** What identifies the actor. Two people can have the same name. */
export function actorKey(statement: unknown): string {
  const actor = inside(statement, "actor");
  for (const name of ["mbox", "openid", "mbox_sha1sum"]) {
    const value = inside(actor, name);
    if (value !== undefined) return text(value).replace(/^mailto:/, "");
  }
  const account = inside(actor, "account");
  return account === undefined ? "" : `${text(inside(account, "name"))} at ${text(inside(account, "homePage"))}`;
}

export function actorName(statement: unknown): string {
  return text(inside(statement, "actor", "name")) || actorKey(statement) || "(no actor)";
}

export const verbKey = (statement: unknown): string => text(inside(statement, "verb", "id"));

export function verbName(statement: unknown): string {
  return firstText(inside(statement, "verb", "display")) || lastPart(verbKey(statement)) || "(no verb)";
}

export function objectName(statement: unknown): string {
  const object = inside(statement, "object");
  const name = firstText(inside(object, "definition", "name")) || text(inside(object, "name"));
  const id = text(inside(object, "id")) || actorKey({ actor: object });
  return name && id ? `${name} (${id})` : name || id || "(no object)";
}

/** The result in words. The whole of it is in the JSON. */
export function resultText(statement: unknown): string {
  const result = inside(statement, "result");
  const parts: string[] = [];
  for (const [name, path] of [
    ["completion", ["completion"]],
    ["success", ["success"]],
    ["scaled score", ["score", "scaled"]],
    ["raw score", ["score", "raw"]],
    ["duration", ["duration"]],
    ["response", ["response"]],
  ] as const) {
    const value = inside(result, ...path);
    if (value !== undefined) parts.push(`${name} ${text(value)}`);
  }
  return parts.join(", ");
}

/** When it happened, as far as the statement says, or else when it arrived. */
export function momentOf(entry: StatementEntry): Date {
  const said = new Date(text(inside(entry.statement, "timestamp")));
  return Number.isNaN(said.getTime()) ? new Date(entry.received) : said;
}

export interface Filter {
  verb: string;
  actor: string;
  /** Values of the date fields, read as UTC. Empty means no limit. */
  from: string;
  to: string;
}

export function matches(entry: StatementEntry, { verb, actor, from, to }: Filter): boolean {
  const at = momentOf(entry).getTime();
  return (
    (!verb || verbKey(entry.statement) === verb) &&
    (!actor || actorKey(entry.statement) === actor) &&
    (!from || at >= Date.parse(`${from}Z`)) &&
    // The field has whole seconds, and the chosen one counts in full.
    (!to || at < Date.parse(`${to}Z`) + 1000)
  );
}

export interface StatementView {
  /** Empties the list. Only cmi5 and xAPI courses have statements, so for others the view is hidden. */
  reset(used: boolean): void;
  /** Adds what arrived since the last time. */
  update(): Promise<void>;
}

/** Sets up the Statements view in the pane of the call log. */
export function setUpStatements(byId: (id: string) => HTMLElement, say: (text: string) => void, saved: (text: string) => void, complain: (text: string) => void): StatementView {
  const views = byId("log-views");
  const showCalls = byId("show-calls");
  const showStatements = byId("show-statements");
  const panel = byId("statements-view");
  const body = byId("statements");
  const count = byId("statement-count");
  const verb = byId("filter-verb") as HTMLSelectElement;
  const actor = byId("filter-actor") as HTMLSelectElement;
  const from = byId("filter-from") as HTMLInputElement;
  const to = byId("filter-to") as HTMLInputElement;
  const exportButton = byId("export-statements") as HTMLButtonElement;

  const blank = [...body.childNodes];
  let inUse = false;
  let generation = 0;
  /** The log that the statements belong to: the lessons played by hand, or one scenario run. */
  let source = 0;
  let shown: { entry: StatementEntry; row: HTMLElement; json: HTMLElement | null }[] = [];
  let rows: HTMLElement | null = null;

  const choose = (statements: boolean) => {
    panel.hidden = !statements;
    byId("log").hidden = statements;
    byId("log-heading").textContent = statements ? "Statements" : "Call log";
    showCalls.setAttribute("aria-pressed", String(!statements));
    showStatements.setAttribute("aria-pressed", String(statements));
  };
  showCalls.addEventListener("click", () => choose(false));
  showStatements.addEventListener("click", () => choose(true));

  const filter = (): Filter => ({ verb: verb.value, actor: actor.value, from: from.value, to: to.value });
  const visible = () => shown.filter(({ row }) => !row.hidden);

  const refresh = () => {
    const total = shown.length;
    const seen = visible();
    count.textContent = `${seen.length === total ? total : `${seen.length} of ${total}`} ${total === 1 ? "statement" : "statements"}`;
    exportButton.disabled = !seen.some(({ entry }) => entry.accepted);
  };

  const apply = () => {
    const wanted = filter();
    for (const item of shown) {
      item.row.hidden = !matches(item.entry, wanted);
      if (item.json) item.json.hidden = item.row.hidden || item.row.querySelector("button")?.getAttribute("aria-expanded") !== "true";
    }
    refresh();
    say(`${count.textContent} shown.`);
  };
  for (const field of [verb, actor, from, to]) field.addEventListener("change", apply);
  byId("clear-filters").addEventListener("click", () => {
    verb.value = actor.value = from.value = to.value = "";
    apply();
  });

  const offer = (select: HTMLSelectElement, value: string, label: string) => {
    if (!value || [...select.options].some((option) => option.value === value)) return;
    select.append(el("option", { value }, label));
  };

  const add = (entry: StatementEntry) => {
    const { statement } = entry;
    const at = momentOf(entry);
    const button = el("button", { type: "button", "aria-expanded": "false", "aria-label": `JSON of statement ${entry.index + 1}` }, "JSON");
    const check = el("td");
    if (!entry.accepted) check.append(el("p", { class: "warning" }, "✗ Refused"));
    else if (entry.problems.length === 0) check.append("✓ Valid");
    for (const problem of entry.problems) {
      check.append(el("p", entry.accepted ? { class: "warning" } : {}, `${entry.accepted ? "⚠ Warning: " : ""}${problem.message} (${problem.code})`));
    }
    const verbCell = el("td", {}, verbName(statement));
    if (entry.source === "track") verbCell.append(el("p", { class: "note" }, "Written by Track as the LMS"));
    const row = el(
      "tr",
      {},
      el("td", {}, String(entry.index + 1)),
      el("td", {}, at.toISOString().replace("T", " ").slice(0, 23)),
      el("td", {}, actorName(statement)),
      verbCell,
      el("td", {}, objectName(statement)),
      el("td", {}, resultText(statement)),
      check,
      el("td", {}, button),
    );
    const item = { entry, row, json: null as HTMLElement | null };
    button.addEventListener("click", () => {
      const open = button.getAttribute("aria-expanded") !== "true";
      button.setAttribute("aria-expanded", String(open));
      if (!item.json) {
        item.json = el("tr", { class: "json" }, el("td", { colspan: "8" }, el("pre", {}, JSON.stringify(statement, null, 2))));
        row.after(item.json);
      }
      item.json.hidden = !open;
    });
    row.hidden = !matches(entry, filter());
    shown.push(item);
    offer(verb, verbKey(statement), verbName(statement));
    offer(actor, actorKey(statement), actorName(statement) === actorKey(statement) ? actorKey(statement) : `${actorName(statement)}, ${actorKey(statement)}`);
    if (!rows) {
      const heads = ["No.", "Time (UTC)", "Actor", "Verb", "Object", "Result", "Check", "Details"];
      rows = el("tbody");
      const head = el("thead", {}, el("tr", {}, ...heads.map((name) => el("th", { scope: "col" }, name))));
      body.replaceChildren(el("table", { "aria-labelledby": "log-heading" }, head, rows));
    }
    rows.append(row);
  };

  exportButton.addEventListener("click", async () => {
    complain("");
    saved("");
    try {
      const indexes = visible().map(({ entry }) => entry.index);
      const count = await invoke<number | null>("export_statements", { source, indexes });
      if (count !== null) saved(`✓ ${count} ${count === 1 ? "statement was" : "statements were"} saved.`);
    } catch (error) {
      complain(`The statements could not be saved: ${error}`);
    }
  });

  const empty = () => {
    shown = [];
    rows = null;
    body.replaceChildren(...blank);
    for (const select of [verb, actor]) select.replaceChildren(select.options[0]);
    verb.value = actor.value = from.value = to.value = "";
  };

  return {
    reset(used) {
      generation++;
      source = 0;
      inUse = used;
      empty();
      views.hidden = !used;
      if (!used || panel.hidden) choose(false);
      refresh();
    },
    async update() {
      if (!inUse) return;
      const asked = generation;
      const { source: now, entries: news } = await invoke<{ source: number; entries: StatementEntry[] }>("course_statements", { source, first: shown.length });
      if (asked !== generation) return;
      if (now !== source) {
        source = now;
        empty();
        refresh();
      }
      if (news.length === 0) return;
      const following = body.scrollHeight - body.scrollTop - body.clientHeight < 8;
      news.forEach(add);
      refresh();
      if (following) body.scrollTop = body.scrollHeight;
    },
  };
}
