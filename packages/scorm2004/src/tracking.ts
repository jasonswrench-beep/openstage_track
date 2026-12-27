import type { Activity, Condition, Course, Rule, Shared } from "./course.ts";

/** What is known about one objective. `null` means nothing yet. */
export type Status = Record<"satisfied" | "completion", boolean | null> &
  Record<"measure" | "raw" | "min" | "max" | "progress", number | null>;

/** What the LMS keeps about one activity. */
export interface Progress {
  active: boolean;
  suspended: boolean;
  attempts: number;
  /**
   * In the order of the activity's objectives. The first, which is the primary
   * objective, also holds the completion and progress of the activity itself.
   */
  objectives: Status[];
  /** Data-model values to resume with, if the current attempt was suspended. */
  values: Record<string, string> | null;
}

/** Everything the LMS keeps about a learner in a course. It is plain JSON. */
export interface CourseState {
  activities: Record<string, Progress>;
  /** Global objectives, which activities share through their maps. */
  globals: Record<string, Partial<Status>>;
  /** Contents of the 4th edition data stores. */
  stores: Record<string, string>;
  /** The activity that was open last in this session, or null outside a session. */
  current: string | null;
  /** Where Suspend All left off. */
  suspended: string | null;
  /** Attempts from before the learner's data was last wiped, by activity. */
  earlier: Record<string, number>;
}

const FIELDS: readonly Shared[] = ["satisfied", "measure", "raw", "min", "max", "completion", "progress"];

const nothingKnown = (): Status => ({
  satisfied: null,
  measure: null,
  raw: null,
  min: null,
  max: null,
  completion: null,
  progress: null,
});

/** True, false, or null when it is not known. */
export type Answer = boolean | null;

function combine(answers: Answer[], all: boolean): Answer {
  const decisive = !all;
  if (answers.includes(decisive)) return decisive;
  return answers.includes(null) ? null : all;
}

/** The activity tree together with what is known about each activity. */
export class Tracking {
  readonly root: Activity;
  readonly state: CourseState;
  readonly #activities = new Map<string, Activity>();
  readonly #parents = new Map<Activity, Activity>();

  constructor(course: Course, state?: CourseState) {
    this.root = course.root;
    const visit = (activity: Activity) => {
      this.#activities.set(activity.id, activity);
      for (const child of activity.children) {
        this.#parents.set(child, activity);
        visit(child);
      }
    };
    visit(this.root);
    this.state = state
      ? (JSON.parse(JSON.stringify(state)) as CourseState)
      : { activities: {}, globals: {}, stores: {}, current: null, suspended: null, earlier: {} };
  }

  // --- The tree -------------------------------------------------------------

  all(): Activity[] {
    return [...this.#activities.values()];
  }

  find(id: string | null | undefined): Activity | undefined {
    return id == null ? undefined : this.#activities.get(id);
  }

  parent(activity: Activity): Activity | undefined {
    return this.#parents.get(activity);
  }

  /** The children that learners get. Track always selects the first ones, in the manifest's order. */
  children({ children, sequencing }: Activity): Activity[] {
    const { selectionTiming, selectCount } = sequencing;
    return selectionTiming === "never" || selectCount === null ? children : children.slice(0, selectCount);
  }

  /** From the activity up to the root, both included. */
  path(activity: Activity): Activity[] {
    const path = [activity];
    for (let up = this.parent(activity); up; up = this.parent(up)) path.push(up);
    return path;
  }

  commonAncestor(first: Activity, second: Activity): Activity {
    const others = this.path(second);
    return this.path(first).find((activity) => others.includes(activity)) ?? this.root;
  }

  /** Whether the learner can get to the activity at all, given which children are selected. */
  isAvailable(activity: Activity): boolean {
    return this.path(activity).every((step) => {
      const parent = this.parent(step);
      return !parent || this.children(parent).includes(step);
    });
  }

  // --- What is known ----------------------------------------------------------

  progress(activity: Activity): Progress {
    return (this.state.activities[activity.id] ??= {
      active: false,
      suspended: false,
      attempts: 0,
      objectives: activity.sequencing.objectives.map(nothingKnown),
      values: null,
    });
  }

  get<Field extends Shared>(activity: Activity, field: Field, objective = 0): Status[Field] {
    const { satisfiedByMeasure, minMeasure, maps } = activity.sequencing.objectives[objective]!;
    const progress = this.progress(activity);
    if (field === "satisfied" && satisfiedByMeasure) {
      const measure = this.get(activity, "measure", objective);
      const waits = progress.active && !activity.sequencing.measureSatisfactionIfActive;
      return (measure === null || waits ? null : measure >= minMeasure) as Status[Field];
    }
    // The activity's own value counts first, and a global one only fills a gap.
    const own = progress.objectives[objective]![field];
    if (own !== null) return own;
    const map = maps.find(({ target, read }) => read.includes(field) && this.state.globals[target]?.[field] != null);
    return (map ? this.state.globals[map.target]![field]! : null) as Status[Field];
  }

  set(activity: Activity, changes: Partial<Status>, objective = 0): void {
    const { satisfiedByMeasure, minMeasure, maps } = activity.sequencing.objectives[objective]!;
    Object.assign(this.progress(activity).objectives[objective]!, changes);
    const shared = { ...changes };
    if (satisfiedByMeasure) {
      delete shared.satisfied;
      if (changes.measure != null) shared.satisfied = changes.measure >= minMeasure;
    }
    for (const { target, write } of maps) {
      for (const field of FIELDS) {
        const value = shared[field];
        if (write.includes(field) && value != null) Object.assign((this.state.globals[target] ??= {}), { [field]: value });
      }
    }
  }

  /** Begins a new attempt, which forgets what the last one recorded. */
  startAttempt(activity: Activity): void {
    const progress = this.progress(activity);
    progress.attempts += 1;
    progress.values = null;
    progress.objectives = activity.sequencing.objectives.map(nothingKnown);
    const { useCurrentAttemptObjectiveInfo, useCurrentAttemptProgressInfo } = activity.sequencing;
    const forget = (below: Activity) => {
      const { objectives } = this.progress(below);
      for (const status of objectives) {
        const { completion, progress } = status;
        if (useCurrentAttemptObjectiveInfo) Object.assign(status, nothingKnown(), { completion, progress });
        if (useCurrentAttemptProgressInfo) Object.assign(status, { completion: null, progress: null });
      }
      below.children.forEach(forget);
    };
    activity.children.forEach(forget);
  }

  // --- Rules --------------------------------------------------------------------

  limitReached(activity: Activity): boolean {
    const { attemptLimit } = activity.sequencing;
    return attemptLimit !== null && this.progress(activity).attempts >= attemptLimit;
  }

  #answer(activity: Activity, { condition, objective: id, threshold }: Condition): Answer {
    const objective = id === null ? 0 : activity.sequencing.objectives.findIndex((one) => one.id === id);
    if (objective < 0) return null;
    const measure = () => this.get(activity, "measure", objective);
    const compare = (test: (measure: number) => boolean) => {
      const value = measure();
      return value === null ? null : test(value);
    };
    switch (condition) {
      case "always":
        return true;
      case "satisfied":
        return this.get(activity, "satisfied", objective);
      case "objectiveStatusKnown":
        return this.get(activity, "satisfied", objective) !== null;
      case "objectiveMeasureKnown":
        return measure() !== null;
      case "objectiveMeasureGreaterThan":
        return compare((value) => value > threshold);
      case "objectiveMeasureLessThan":
        return compare((value) => value < threshold);
      case "completed":
        return this.get(activity, "completion");
      case "activityProgressKnown":
        return this.get(activity, "completion") !== null;
      case "attempted":
        return this.progress(activity).attempts > 0;
      case "attemptLimitExceeded":
        return this.limitReached(activity);
      default:
        return null; // Time limits, which Track does not follow.
    }
  }

  evaluate(activity: Activity, { all, conditions }: Pick<Rule, "all" | "conditions">): Answer {
    const answers = conditions.map((condition) => {
      const answer = this.#answer(activity, condition);
      return condition.not && answer !== null ? !answer : answer;
    });
    return combine(answers, all);
  }

  /** The action of the first rule that applies, among those with one of the given actions. */
  action(activity: Activity, rules: Rule[], ...actions: string[]): string | undefined {
    return rules.find(
      (rule) => (actions.length === 0 || actions.includes(rule.action)) && this.evaluate(activity, rule) === true,
    )?.action;
  }

  // --- Rollup ---------------------------------------------------------------------

  /** Works out every cluster's status from its children, from the bottom up. */
  rollUp(activity = this.root): void {
    if (activity.children.length === 0) return;
    const children = this.children(activity);
    children.forEach((child) => this.rollUp(child));
    if (!activity.sequencing.tracked) return;
    const tracked = children.filter((child) => child.sequencing.tracked);

    const measure = average(tracked.map((child) => [this.get(child, "measure"), child.sequencing.objectiveMeasureWeight]));
    const progress = average(tracked.map((child) => [this.get(child, "progress"), child.completion.weight]));
    this.set(activity, { measure, progress });

    // A status that is satisfied by measure is worked out from the measure when it is read.
    const satisfied = this.#rollUpStatus(activity, tracked, "satisfied", "notSatisfied", "satisfied", "objectiveStatusKnown");
    if (satisfied !== null && !activity.sequencing.objectives[0]!.satisfiedByMeasure) this.set(activity, { satisfied });
    const { byMeasure, minMeasure } = activity.completion;
    const completion = byMeasure
      ? progress === null
        ? null
        : progress >= minMeasure
      : this.#rollUpStatus(activity, tracked, "completed", "incomplete", "completed", "activityProgressKnown");
    if (completion !== null) this.set(activity, { completion });
  }

  #rollUpStatus(activity: Activity, children: Activity[], yes: string, no: string, condition: string, known: string): Answer {
    const rules = activity.sequencing.rollupRules.filter(({ action }) => action === yes || action === no);
    if (rules.length === 0) {
      // The defaults: every child has the status, or at least every child's status is known.
      const everyChild = (wanted: string, action: string) => {
        const conditions = [{ condition: wanted, not: false, objective: null, threshold: 0 }];
        const answers = this.#rollupAnswers(children, action, { all: true, conditions });
        return answers.length > 0 && answers.every((answer) => answer === true);
      };
      return everyChild(condition, yes) ? true : everyChild(known, no) ? false : null;
    }
    const applies = (action: string) =>
      rules.some((rule) => {
        if (rule.action !== action) return false;
        const answers = this.#rollupAnswers(children, action, rule);
        const count = answers.filter((answer) => answer === true).length;
        if (answers.length === 0) return false;
        switch (rule.children) {
          case "all":
            return count === answers.length;
          case "any":
            return count > 0;
          case "none":
            return answers.every((answer) => answer === false);
          case "atLeastCount":
            return count >= rule.minimumCount;
          case "atLeastPercent":
            return count / answers.length >= rule.minimumPercent;
        }
      });
    return applies(yes) ? true : applies(no) ? false : null;
  }

  #rollupAnswers(children: Activity[], action: string, rule: Pick<Rule, "all" | "conditions">): Answer[] {
    return children
      .filter((child) => {
        const { sequencing } = child;
        const { attempts, suspended } = this.progress(child);
        const [counts, consideration] = (
          {
            satisfied: [sequencing.rollupObjectiveSatisfied, sequencing.requiredForSatisfied],
            notSatisfied: [sequencing.rollupObjectiveSatisfied, sequencing.requiredForNotSatisfied],
            completed: [sequencing.rollupProgressCompletion, sequencing.requiredForCompleted],
            incomplete: [sequencing.rollupProgressCompletion, sequencing.requiredForIncomplete],
          } as const
        )[action as "satisfied"];
        if (!counts) return false;
        if (consideration === "ifNotSuspended") return !(attempts > 0 && suspended);
        if (consideration === "ifAttempted") return attempts > 0;
        if (consideration === "ifNotSkipped") return !this.action(child, sequencing.preRules, "skip");
        return true;
      })
      .map((child) => this.evaluate(child, rule));
  }
}

/** A weighted average, in which a child without a value counts as 0. Null if none has a value. */
function average(parts: [number | null, number][]): number | null {
  const counted = parts.filter(([, weight]) => weight > 0);
  if (counted.every(([value]) => value === null)) return null;
  const total = counted.reduce((sum, [value, weight]) => sum + (value ?? 0) * weight, 0);
  return total / counted.reduce((sum, [, weight]) => sum + weight, 0);
}
