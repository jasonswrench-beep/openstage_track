/** Pane sizes, as percentages of the workspace. The course view gets what is left. */
export interface Layout {
  tree: number;
  data: number;
  log: number;
}

export type Side = keyof Layout;

export const DEFAULT_LAYOUT: Readonly<Layout> = { tree: 20, data: 26, log: 34 };

/** Whatever the sizes, the course view keeps at least a fifth of the width and 30 percent of the height. */
export const LIMITS: Readonly<Record<Side, { min: number; max: number }>> = {
  tree: { min: 12, max: 40 },
  data: { min: 12, max: 40 },
  log: { min: 15, max: 70 },
};

const STEP = 2;

export function clamp(side: Side, size: number): number {
  const { min, max } = LIMITS[side];
  return Math.min(max, Math.max(min, Math.round(size * 10) / 10));
}

/** The new size after a key press on a pane's bar, or null if the key does nothing there. */
export function resizeByKey(side: Side, size: number, key: string): number | null {
  // The arrow points the way the bar moves. The tree is before its bar; the other two are after theirs.
  const [grow, shrink] = { tree: ["ArrowRight", "ArrowLeft"], data: ["ArrowLeft", "ArrowRight"], log: ["ArrowUp", "ArrowDown"] }[side];
  switch (key) {
    case grow:
      return clamp(side, size + STEP);
    case shrink:
      return clamp(side, size - STEP);
    case "Home":
      return LIMITS[side].min;
    case "End":
      return LIMITS[side].max;
    default:
      return null;
  }
}

/** Reads a saved layout. Anything missing or damaged falls back to the default. */
export function parseLayout(saved: string | null): Layout {
  const layout = { ...DEFAULT_LAYOUT };
  try {
    const values = JSON.parse(saved ?? "null") as Record<string, unknown> | null;
    for (const side of Object.keys(layout) as Side[]) {
      const value = values?.[side];
      if (typeof value === "number" && Number.isFinite(value)) layout[side] = clamp(side, value);
    }
  } catch {
    // Not JSON: keep the default.
  }
  return layout;
}
