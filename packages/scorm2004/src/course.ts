/**
 * A SCORM 2004 course as the manifest describes it, with every default filled
 * in. crates/inspect/src/scorm2004.rs writes it and explains each field.
 */

export type Edition = "2nd" | "3rd" | "4th";

export interface Course {
  id: string;
  root: Activity;
}

export interface Activity {
  id: string;
  title: string;
  visible: boolean;
  launch: string | null;
  sco: boolean;
  dataFromLms: string | null;
  timeLimitAction: string | null;
  completion: { byMeasure: boolean; minMeasure: number; weight: number };
  hideLmsUi: string[];
  sharedData: { target: string; read: boolean; write: boolean }[];
  sequencing: Sequencing;
  children: Activity[];
}

export interface Sequencing {
  choice: boolean;
  choiceExit: boolean;
  flow: boolean;
  forwardOnly: boolean;
  useCurrentAttemptObjectiveInfo: boolean;
  useCurrentAttemptProgressInfo: boolean;
  constrainChoice: boolean;
  preventActivation: boolean;
  preRules: Rule[];
  exitRules: Rule[];
  postRules: Rule[];
  attemptLimit: number | null;
  timeLimit: string | null;
  rollupObjectiveSatisfied: boolean;
  rollupProgressCompletion: boolean;
  objectiveMeasureWeight: number;
  rollupRules: RollupRule[];
  requiredForSatisfied: Consideration;
  requiredForNotSatisfied: Consideration;
  requiredForCompleted: Consideration;
  requiredForIncomplete: Consideration;
  measureSatisfactionIfActive: boolean;
  /** The primary objective is first. */
  objectives: Objective[];
  selectionTiming: string;
  selectCount: number | null;
  randomizationTiming: string;
  reorderChildren: boolean;
  tracked: boolean;
  completionSetByContent: boolean;
  objectiveSetByContent: boolean;
}

export type Consideration = "always" | "ifAttempted" | "ifNotSkipped" | "ifNotSuspended";

export interface Condition {
  condition: string;
  not: boolean;
  objective: string | null;
  threshold: number;
}

export interface Rule {
  action: string;
  all: boolean;
  conditions: Condition[];
}

export interface RollupRule extends Rule {
  children: "all" | "any" | "none" | "atLeastCount" | "atLeastPercent";
  minimumCount: number;
  minimumPercent: number;
}

export interface Objective {
  id: string | null;
  satisfiedByMeasure: boolean;
  minMeasure: number;
  maps: { target: string; read: Shared[]; write: Shared[] }[];
}

/** What a global objective can hold. */
export type Shared = "satisfied" | "measure" | "raw" | "min" | "max" | "completion" | "progress";
