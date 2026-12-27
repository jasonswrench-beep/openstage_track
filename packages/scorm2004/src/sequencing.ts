import type { Activity, Edition } from "./course.ts";
import type { Request } from "./requests.ts";
import type { Tracking } from "./tracking.ts";

/**
 * The sequencing behaviors of SCORM 2004 Sequencing and Navigation. Names such
 * as SB.2.9 are the standard's own. The README lists what is left out.
 */

/** Sequencing said no. The message is for the author of the course. */
export class Refusal extends Error {}

export interface Outcome {
  /** The activity to open, or null if there is none. */
  delivered: Activity | null;
  /** The learner's session with the course is over. */
  ended: boolean;
  /** Why nothing opens, if something should have. */
  refused: string | null;
}

type Direction = "forward" | "backward";
type Next = "continue" | "previous" | "retry" | "exit" | "choice" | "jump" | "start" | "resumeAll";

const quote = (activity: Activity) => `"${activity.title || activity.id}"`;

export class Sequencer {
  readonly #tracking: Tracking;
  readonly #edition: Edition;
  readonly #assumeDone: boolean;
  /** What the course's rules did, in order, for the log. */
  readonly notes: string[] = [];

  /**
   * With `assumeDone`, as the standard has it, a lesson that ends without
   * saying otherwise counts as completed and satisfied.
   */
  constructor(tracking: Tracking, edition: Edition, assumeDone = true) {
    this.#tracking = tracking;
    this.#edition = edition;
    this.#assumeDone = assumeDone;
  }

  /** Overall sequencing process, OP.1. */
  process(request: Request): Outcome {
    try {
      const target = this.#checkNavigation(request);
      const next = this.#terminate(request);
      const found = this.#sequence(next, target);
      if (found === "end") {
        this.#endSession();
        return { delivered: null, ended: true, refused: null };
      }
      if (!found) return { delivered: null, ended: false, refused: null };
      this.#deliver(found);
      return { delivered: found, ended: false, refused: null };
    } catch (error) {
      if (error instanceof Refusal) return { delivered: null, ended: false, refused: error.message };
      throw error;
    }
  }

  get #current(): Activity | undefined {
    return this.#tracking.find(this.#tracking.state.current);
  }

  set #current(activity: Activity | undefined) {
    this.#tracking.state.current = activity?.id ?? null;
  }

  #requireCurrent(): Activity {
    const current = this.#current;
    if (!current) throw new Refusal("No lesson is open.");
    return current;
  }

  #parentOf(activity: Activity): Activity {
    const parent = this.#tracking.parent(activity);
    if (!parent) throw new Refusal("The whole course has no lesson before or after it.");
    return parent;
  }

  #isActive(activity: Activity): boolean {
    return this.#tracking.progress(activity).active;
  }

  // --- Navigation request process, NB.2.1 --------------------------------------

  /** Refuses a request that makes no sense now, before anything changes. Returns the target, if it has one. */
  #checkNavigation({ type, target: id }: Request): Activity | undefined {
    const { state } = this.#tracking;
    if (type === "start" || type === "resumeAll") {
      if (state.current !== null) throw new Refusal("The course is already open.");
      if (type === "resumeAll" && state.suspended === null) throw new Refusal("The course was not suspended.");
      return undefined;
    }
    if (type === "choice" || type === "jump") {
      const target = this.#tracking.find(id);
      if (!target) throw new Refusal(`The course has no item "${id}".`);
      if (type === "choice") this.#checkChoice(target);
      else this.#requireCurrent();
      return target;
    }
    const current = this.#requireCurrent();
    if (type === "continue" || type === "previous") {
      const parent = this.#parentOf(current);
      if (!parent.sequencing.flow) {
        throw new Refusal(`${quote(parent)} does not have flow turned on, so learners can't use Continue or Previous in it.`);
      }
      if (type === "previous" && parent.sequencing.forwardOnly) {
        throw new Refusal(`${quote(parent)} only lets learners go forward.`);
      }
    }
    if ((type === "exit" || type === "abandon") && !this.#isActive(current)) throw new Refusal("This lesson has already ended.");
    return undefined;
  }

  #checkChoice(target: Activity): void {
    const parent = this.#tracking.parent(target);
    if (parent && !parent.sequencing.choice) {
      throw new Refusal(`${quote(parent)} does not have choice turned on, so learners can't choose ${quote(target)}.`);
    }
    const current = this.#current;
    if (!current || this.#tracking.parent(current) === parent) return;
    const ancestor = this.#tracking.commonAncestor(current, target);
    for (const activity of this.#below(current, ancestor)) this.#checkChoiceExit(activity);
  }

  #checkChoiceExit(activity: Activity): void {
    if (this.#isActive(activity) && !activity.sequencing.choiceExit) {
      throw new Refusal(`${quote(activity)} has choice exit turned off, so learners can't choose a lesson outside it.`);
    }
  }

  /** From the activity up to the ancestor, without the ancestor. */
  #below(activity: Activity, ancestor: Activity): Activity[] {
    const path = this.#tracking.path(activity);
    return path.slice(0, path.indexOf(ancestor));
  }

  // --- Termination request process, TB.2.3 --------------------------------------

  /** Ends what the request ends, and returns the sequencing request that follows. */
  #terminate({ type }: Request): Next {
    switch (type) {
      case "start":
      case "resumeAll":
        return type;
      case "exitAll":
        return this.#exitAll("exit");
      case "suspendAll":
        return this.#suspendAll();
      case "abandon":
        this.#abandon(this.#requireCurrent());
        return "exit";
      case "abandonAll":
        for (const activity of this.#tracking.path(this.#requireCurrent())) this.#abandon(activity);
        this.#current = this.#tracking.root;
        return "exit";
      default: {
        const current = this.#current;
        return current && this.#isActive(current) ? this.#exit(type) : type;
      }
    }
  }

  #abandon(activity: Activity): void {
    Object.assign(this.#tracking.progress(activity), { active: false, suspended: false, values: null });
  }

  #exit(pending: Next): Next {
    this.#endAttempt(this.#requireCurrent());
    this.#applyExitRules();
    for (;;) {
      const current = this.#requireCurrent();
      const { root } = this.#tracking;
      // Post condition rules subprocess, TB.2.2.
      const suspended = this.#tracking.progress(current).suspended;
      const action = suspended ? undefined : this.#tracking.action(current, current.sequencing.postRules);
      if (action) this.notes.push(`After ${quote(current)}, a rule of the course asked for "${action}".`);
      switch (action) {
        case "exitAll":
          return this.#exitAll("exit");
        case "retryAll":
          return this.#exitAll("retry");
        case "exitParent": {
          const parent = this.#parentOf(current);
          this.#current = parent;
          this.#endAttempt(parent);
          continue;
        }
        case "retry":
        case "continue":
        case "previous":
          return action;
        default:
          return current === root ? "exit" : pending;
      }
    }
  }

  #exitAll(next: Next): Next {
    const current = this.#requireCurrent();
    if (this.#isActive(current)) this.#endAttempt(current);
    this.#endDescendants(this.#tracking.root);
    this.#endAttempt(this.#tracking.root);
    this.#current = this.#tracking.root;
    return next;
  }

  #suspendAll(): Next {
    const { state } = this.#tracking;
    const current = this.#requireCurrent();
    const { active, suspended } = this.#tracking.progress(current);
    const from = active || suspended ? current : this.#parentOf(current);
    this.#tracking.rollUp();
    state.suspended = from.id;
    for (const activity of this.#tracking.path(from)) {
      Object.assign(this.#tracking.progress(activity), { active: false, suspended: true });
    }
    this.#current = this.#tracking.root;
    return "exit";
  }

  /** Sequencing exit action rules subprocess, TB.2.1. */
  #applyExitRules(): void {
    const path = this.#tracking.path(this.#requireCurrent()).slice(1).reverse();
    const leaving = path.find((activity) => this.#tracking.action(activity, activity.sequencing.exitRules));
    if (!leaving) return;
    this.notes.push(`A rule of the course ended ${quote(leaving)}.`);
    this.#endDescendants(leaving);
    this.#endAttempt(leaving);
    this.#current = leaving;
  }

  /** End attempt process, UP.4. The course's own data is already recorded. */
  #endAttempt(activity: Activity): void {
    const progress = this.#tracking.progress(activity);
    if (activity.children.length > 0) {
      progress.suspended = activity.children.some((child) => this.#tracking.progress(child).suspended);
    } else if (progress.active && !progress.suspended) {
      this.#assume(activity);
    }
    progress.active = false;
    this.#tracking.rollUp();
  }

  #assume(activity: Activity): void {
    const { tracked, completionSetByContent, objectiveSetByContent } = activity.sequencing;
    if (!this.#assumeDone || !tracked) return;
    const known = this.#tracking.progress(activity).objectives[0]!;
    if (!completionSetByContent && known.completion === null) this.#tracking.set(activity, { completion: true });
    if (!objectiveSetByContent && known.satisfied === null) this.#tracking.set(activity, { satisfied: true });
  }

  /** Terminate descendent attempts process, UP.3. */
  #endDescendants(activity: Activity): void {
    const current = this.#current;
    if (!current || current === activity) return;
    const ancestor = this.#tracking.commonAncestor(current, activity);
    for (const step of this.#below(current, ancestor).slice(1)) this.#endAttempt(step);
  }

  #endSession(): void {
    this.#current = undefined;
  }

  // --- Sequencing request process, SB.2.12 -----------------------------------------

  #sequence(next: Next, target: Activity | undefined): Activity | "end" | undefined {
    const { root, state } = this.#tracking;
    switch (next) {
      case "start":
        return root.children.length === 0 ? root : this.#flow(root, "forward", true);
      case "resumeAll":
        return this.#tracking.find(state.suspended);
      case "continue":
      case "previous": {
        const current = this.#requireCurrent();
        if (!this.#parentOf(current).sequencing.flow) {
          throw new Refusal(`${quote(this.#parentOf(current))} does not have flow turned on.`);
        }
        return this.#flow(current, next === "continue" ? "forward" : "backward", false);
      }
      case "retry": {
        const current = this.#requireCurrent();
        const { active, suspended } = this.#tracking.progress(current);
        if (active || suspended) throw new Refusal(`${quote(current)} can't be tried again before it has ended.`);
        return current.children.length === 0 ? current : this.#flow(current, "forward", true);
      }
      case "exit":
        return this.#requireCurrent() === root ? "end" : undefined;
      case "jump":
        return target;
      case "choice":
        return this.#choose(target!);
    }
  }

  /** Flow subprocess, SB.2.3: the first activity to deliver in a direction. */
  #flow(from: Activity, direction: Direction, considerChildren: boolean): Activity | "end" {
    const step = this.#traverse(from, direction, undefined, considerChildren);
    return step === "end" ? this.#walkOff() : this.#consider(step.activity, step.direction, undefined);
  }

  #walkOff(): "end" {
    if (this.#edition === "2nd") throw new Refusal("There is no lesson after this one.");
    this.#endDescendants(this.#tracking.root);
    this.#endAttempt(this.#tracking.root);
    this.notes.push("The learner went past the last lesson, which ends the course.");
    return "end";
  }

  /** Flow tree traversal subprocess, SB.2.1. */
  #traverse(
    activity: Activity,
    wanted: Direction,
    previous: Direction | undefined,
    considerChildren: boolean,
  ): { activity: Activity; direction: Direction } | "end" {
    let direction = wanted;
    let reversed = false;
    const parent = this.#tracking.parent(activity);
    const siblings = parent ? this.#tracking.children(parent) : [];
    if (previous === "backward" && siblings.at(-1) === activity) {
      direction = "backward";
      activity = siblings[0]!;
      reversed = true;
    }
    const children = this.#tracking.children(activity);
    if (activity.children.length > 0 && considerChildren) {
      if (children.length === 0) throw new Refusal(`${quote(activity)} has no lesson to open.`);
      if (direction === "forward") return { activity: children[0]!, direction };
      return activity.sequencing.forwardOnly
        ? { activity: children[0]!, direction: "forward" }
        : { activity: children.at(-1)!, direction };
    }
    if (!parent) {
      if (direction === "forward") return "end";
      throw new Refusal("There is no lesson before this one.");
    }
    if (direction === "backward" && !reversed && parent.sequencing.forwardOnly) {
      throw new Refusal(`${quote(parent)} only lets learners go forward.`);
    }
    const sibling = siblings[siblings.indexOf(activity) + (direction === "forward" ? 1 : -1)];
    return sibling ? { activity: sibling, direction } : this.#traverse(parent, direction, undefined, false);
  }

  /** Flow activity traversal subprocess, SB.2.2. */
  #consider(activity: Activity, direction: Direction, previous: Direction | undefined): Activity | "end" {
    const parent = this.#tracking.parent(activity);
    if (parent && !parent.sequencing.flow) {
      throw new Refusal(`${quote(parent)} does not have flow turned on, so the LMS can't pick a lesson in it. The learner has to choose one.`);
    }
    if (this.#tracking.action(activity, activity.sequencing.preRules, "skip")) {
      this.notes.push(`A rule of the course skipped ${quote(activity)}.`);
      const step = this.#traverse(activity, direction, previous, false);
      if (step === "end") return this.#walkOff();
      const turnedBack = previous === "backward" && step.direction === "backward";
      return this.#consider(step.activity, step.direction, turnedBack ? undefined : previous);
    }
    this.#checkActivity(activity);
    if (activity.children.length === 0) return activity;
    const step = this.#traverse(activity, direction, undefined, true);
    if (step === "end") return this.#walkOff();
    const turned = direction === "backward" && step.direction === "forward";
    return this.#consider(step.activity, step.direction, turned ? "backward" : undefined);
  }

  /** Check activity process, UP.5. */
  #checkActivity(activity: Activity): void {
    if (this.#tracking.action(activity, activity.sequencing.preRules, "disabled")) {
      throw new Refusal(`A rule of the course has disabled ${quote(activity)}.`);
    }
    const { active, suspended } = this.#tracking.progress(activity);
    if (activity.sequencing.tracked && !active && !suspended && this.#tracking.limitReached(activity)) {
      const limit = activity.sequencing.attemptLimit;
      throw new Refusal(`${quote(activity)} allows ${limit === 1 ? "1 attempt" : `${limit} attempts`}, and the learner has used them.`);
    }
  }

  /** Choice sequencing request process, SB.2.9. */
  #choose(target: Activity): Activity | "end" {
    const tracking = this.#tracking;
    if (!tracking.isAvailable(target)) throw new Refusal(`The learner does not get ${quote(target)} in this attempt.`);
    for (const activity of tracking.path(target)) {
      if (tracking.action(activity, activity.sequencing.preRules, "hiddenFromChoice")) {
        throw new Refusal(`A rule of the course hides ${quote(activity)} from choice.`);
      }
    }
    this.#checkChoice(target);

    const current = this.#current;
    const ancestor = current ? tracking.commonAncestor(current, target) : tracking.root;
    const down = this.#below(target, ancestor).slice(1).reverse();
    if (current && current !== target && tracking.parent(current) === tracking.parent(target)) {
      const siblings = tracking.children(this.#parentOf(target));
      const [from, to] = [siblings.indexOf(current), siblings.indexOf(target)];
      const between = from < to ? siblings.slice(from, to) : siblings.slice(to + 1, from + 1);
      for (const activity of between) this.#checkPassage(activity, from < to ? "forward" : "backward");
    } else if (!current || current === ancestor) {
      if (target !== ancestor) this.#checkPassage(ancestor, "forward");
      this.#checkWayIn(down, true);
    } else if (target !== ancestor) {
      const up = this.#below(current, ancestor);
      for (const activity of up) this.#checkChoiceExit(activity);
      const order = tracking.all();
      const forward = order.indexOf(target) > order.indexOf(current);
      const constrained = up.find(({ sequencing }) => sequencing.constrainChoice);
      if (constrained) this.#checkConstraint(constrained, target, forward);
      if (forward) this.#checkPassage(ancestor, "forward");
      this.#checkWayIn(down, forward);
    }

    if (target.children.length === 0) return target;
    try {
      return this.#flow(target, "forward", true);
    } catch (error) {
      this.#endDescendants(ancestor);
      this.#endAttempt(ancestor);
      this.#current = target;
      throw error;
    }
  }

  /** Choice activity traversal subprocess, SB.2.4. Flow does not look at this kind of rule. */
  #checkPassage(activity: Activity, direction: Direction): void {
    if (direction === "forward") {
      if (this.#tracking.action(activity, activity.sequencing.preRules, "stopForwardTraversal")) {
        throw new Refusal(`A rule of the course does not let learners choose anything after ${quote(activity)}.`);
      }
      return;
    }
    const parent = this.#parentOf(activity);
    if (parent.sequencing.forwardOnly) throw new Refusal(`${quote(parent)} only lets learners go forward.`);
  }

  #checkWayIn(down: Activity[], forward: boolean): void {
    for (const activity of down) {
      if (forward) this.#checkPassage(activity, "forward");
      if (!this.#isActive(activity) && activity.sequencing.preventActivation) {
        throw new Refusal(`${quote(activity)} has prevent activation turned on, so learners can't choose a lesson inside it from outside.`);
      }
    }
  }

  /** With constrained choice, only the neighbor in the chosen direction can be chosen. */
  #checkConstraint(constrained: Activity, target: Activity, forward: boolean): void {
    let from = constrained;
    let neighbor: Activity | undefined;
    for (let parent = this.#tracking.parent(from); parent && !neighbor; parent = this.#tracking.parent(from)) {
      const siblings = this.#tracking.children(parent);
      neighbor = siblings[siblings.indexOf(from) + (forward ? 1 : -1)];
      from = parent;
    }
    if (neighbor && this.#tracking.path(target).includes(neighbor)) return;
    throw new Refusal(`${quote(constrained)} has constrained choice turned on, so learners can only choose what is next to it.`);
  }

  // --- Delivery, DB.1.1 and DB.2 ------------------------------------------------------

  #deliver(activity: Activity): void {
    const { state } = this.#tracking;
    if (activity.children.length > 0) throw new Refusal(`${quote(activity)} is a group of lessons, not a lesson.`);
    const path = this.#tracking.path(activity).reverse();
    for (const step of path) this.#checkActivity(step);

    const suspended = this.#tracking.find(state.suspended);
    if (suspended && suspended !== activity) {
      // Clear suspended activity subprocess, DB.2.1.
      for (const step of this.#below(suspended, this.#tracking.commonAncestor(activity, suspended))) {
        this.#tracking.progress(step).suspended = step.children.some((child) => this.#tracking.progress(child).suspended);
      }
    }
    this.#endDescendants(activity);
    for (const step of path) {
      const progress = this.#tracking.progress(step);
      if (progress.active) continue;
      if (progress.suspended) progress.suspended = false;
      else this.#tracking.startAttempt(step);
      progress.active = true;
    }
    state.suspended = null;
    this.#current = activity;
  }
}
