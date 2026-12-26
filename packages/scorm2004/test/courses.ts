import type { Activity, Condition, Course, Objective, RollupRule, Rule, Sequencing } from "../src/course.ts";

/** Builds activity trees with the defaults of the published schemas. */

export const primary = (more: Partial<Objective> = {}): Objective => ({
  id: null,
  satisfiedByMeasure: false,
  minMeasure: 1,
  maps: [],
  ...more,
});

const sequencing = (more: Partial<Sequencing>): Sequencing => ({
  choice: true,
  choiceExit: true,
  flow: false,
  forwardOnly: false,
  useCurrentAttemptObjectiveInfo: true,
  useCurrentAttemptProgressInfo: true,
  constrainChoice: false,
  preventActivation: false,
  preRules: [],
  exitRules: [],
  postRules: [],
  attemptLimit: null,
  timeLimit: null,
  rollupObjectiveSatisfied: true,
  rollupProgressCompletion: true,
  objectiveMeasureWeight: 1,
  rollupRules: [],
  requiredForSatisfied: "always",
  requiredForNotSatisfied: "always",
  requiredForCompleted: "always",
  requiredForIncomplete: "always",
  measureSatisfactionIfActive: true,
  objectives: [primary()],
  selectionTiming: "never",
  selectCount: null,
  randomizationTiming: "never",
  reorderChildren: false,
  tracked: true,
  completionSetByContent: false,
  objectiveSetByContent: false,
  ...more,
});

type More = Partial<Omit<Activity, "sequencing" | "children">>;

export const lesson = (id: string, rules: Partial<Sequencing> = {}, more: More = {}): Activity => ({
  id,
  title: id,
  visible: true,
  launch: `${id}.html`,
  sco: true,
  dataFromLms: null,
  timeLimitAction: null,
  completion: { byMeasure: false, minMeasure: 1, weight: 1 },
  hideLmsUi: [],
  sharedData: [],
  sequencing: sequencing(rules),
  children: [],
  ...more,
});

export const group = (id: string, rules: Partial<Sequencing>, ...children: Activity[]): Activity => ({
  ...lesson(id, rules, { launch: null, sco: false }),
  children,
});

export const course = (rules: Partial<Sequencing>, ...children: Activity[]): Course => ({
  id: "ORG",
  root: group("ORG", rules, ...children),
});

/** Such as `rule("skip", "satisfied")` or `rule("retry", "not satisfied")`. */
export const rule = (action: string, ...conditions: string[]): Rule => ({ action, all: true, conditions: conditions.map(condition) });

export const rollup = (action: string, children: RollupRule["children"], when: string, more: Partial<RollupRule> = {}): RollupRule => ({
  ...rule(action, when),
  children,
  minimumCount: 0,
  minimumPercent: 0,
  ...more,
});

/** Such as "not satisfied" or "satisfied OBJ-1". */
function condition(text: string): Condition {
  const [, not, name = "", objective = null] = /^(not )?(\w+)(?: (\S+))?$/.exec(text) ?? [];
  return { condition: name, not: Boolean(not), objective, threshold: 0 };
}
