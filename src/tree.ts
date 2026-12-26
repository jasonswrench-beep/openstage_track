import { el } from "./dom.ts";
import type { TreeNode } from "./types.ts";

/**
 * Fills the package pane with a tree that works by keyboard: arrows, Home, End, and typing the start of a name to move;
 * Enter or Space to choose. Returns a function that marks a node as chosen without choosing it.
 */
export function showTree(body: HTMLElement, nodes: TreeNode[], onChoose: (node: TreeNode) => void): (id: string) => void {
  const tree = el("ul", { role: "tree", "aria-labelledby": "tree-heading" });
  const nodeOf = new Map<HTMLElement, TreeNode>();

  const build = (node: TreeNode): HTMLElement => {
    const labelId = `tree-label-${nodeOf.size}`;
    const item = el("li", { role: "treeitem", tabindex: "-1", "aria-selected": "false", "aria-labelledby": labelId });
    nodeOf.set(item, node);
    item.append(el("span", { class: "tree-label", id: labelId }, node.label));
    if (node.children?.length) {
      item.setAttribute("aria-expanded", "true");
      item.append(el("ul", { role: "group" }, ...node.children.map(build)));
    }
    return item;
  };
  tree.append(...nodes.map(build));

  const parentOf = (item: HTMLElement) => item.parentElement!.closest<HTMLElement>('[role="treeitem"]');
  const visible = () =>
    [...nodeOf.keys()].filter((item) => {
      for (let parent = parentOf(item); parent; parent = parentOf(parent)) {
        if (parent.getAttribute("aria-expanded") === "false") return false;
      }
      return true;
    });
  const moveTo = (item: HTMLElement | null | undefined) => {
    if (!item) return;
    tree.querySelector('[tabindex="0"]')?.setAttribute("tabindex", "-1");
    item.tabIndex = 0;
    item.focus();
  };
  const mark = (item: HTMLElement) => {
    tree.querySelector('[aria-selected="true"]')?.setAttribute("aria-selected", "false");
    item.setAttribute("aria-selected", "true");
  };
  const choose = (item: HTMLElement) => {
    mark(item);
    onChoose(nodeOf.get(item)!);
  };
  const expand = (item: HTMLElement, open: boolean) => item.setAttribute("aria-expanded", String(open));

  tree.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const item = (event.target as HTMLElement).closest<HTMLElement>('[role="treeitem"]');
    if (!item) return;
    const items = visible();
    const at = items.indexOf(item);
    const expanded = item.getAttribute("aria-expanded");
    if (event.key === "ArrowDown") moveTo(items[at + 1]);
    else if (event.key === "ArrowUp") moveTo(items[at - 1]);
    else if (event.key === "Home") moveTo(items[0]);
    else if (event.key === "End") moveTo(items.at(-1));
    else if (event.key === "ArrowRight") {
      if (expanded === "false") expand(item, true);
      else if (expanded === "true") moveTo(items[at + 1]);
    } else if (event.key === "ArrowLeft") {
      if (expanded === "true") expand(item, false);
      else moveTo(parentOf(item));
    } else if (event.key === "Enter" || event.key === " ") choose(item);
    else if (event.key.length === 1) {
      const start = event.key.toLocaleLowerCase();
      const after = [...items.slice(at + 1), ...items.slice(0, at)];
      moveTo(after.find((other) => nodeOf.get(other)!.label.toLocaleLowerCase().startsWith(start)));
    } else return;
    event.preventDefault();
  });

  tree.addEventListener("click", (event) => {
    const item = (event.target as HTMLElement).closest<HTMLElement>('[role="treeitem"]');
    if (!item) return;
    moveTo(item);
    choose(item);
    if (item.hasAttribute("aria-expanded")) expand(item, item.getAttribute("aria-expanded") === "false");
  });

  tree.querySelector<HTMLElement>('[role="treeitem"]')?.setAttribute("tabindex", "0");
  // The tree's items take the focus now, so the pane itself is no longer a stop.
  body.removeAttribute("tabindex");
  body.removeAttribute("role");
  body.removeAttribute("aria-labelledby");
  body.replaceChildren(tree);

  return (id) => {
    const item = [...nodeOf.keys()].find((item) => nodeOf.get(item)!.id === id);
    if (!item) return;
    mark(item);
    for (let parent = parentOf(item); parent; parent = parentOf(parent)) expand(parent, true);
  };
}
