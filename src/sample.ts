import { showLog } from "./calllog.ts";
import { showData } from "./datamodel.ts";
import { showTree } from "./tree.ts";

/** Invented content that fills the panes at http://localhost:1432/?sample. Development and tests only; never in a build. */
export function fillWithSample(byId: (id: string) => HTMLElement): void {
  showTree(
    byId("tree"),
    [
      {
        id: "course",
        label: "Safe Ladder Use",
        children: [
          { id: "intro", label: "Introduction" },
          { id: "setup", label: "Setting up", children: [{ id: "ground", label: "Check the ground" }, { id: "angle", label: "Set the angle" }] },
          { id: "quiz", label: "Quiz" },
        ],
      },
    ],
    (node) => {
      byId("announce").textContent = `${node.label} chosen`;
    },
  );

  const call = { kind: "call", diagnostic: "", errorCode: "0", returned: "true", warnings: [], notes: [] } as const;
  showLog(byId("log"))([
    { index: 0, kind: "launched", time: "2026-01-05T09:00:00.000Z", sco: "intro", attempt: 1, entry: "ab-initio" },
    { ...call, index: 1, time: "2026-01-05T09:00:00.120Z", function: "LMSInitialize", arguments: [""] },
    { ...call, index: 2, time: "2026-01-05T09:00:04.310Z", function: "LMSSetValue", arguments: ["cmi.core.lesson_location", "<b>page-2</b>"] },
    {
      ...call,
      index: 3,
      time: "2026-01-05T09:00:09.875Z",
      function: "LMSSetValue",
      arguments: ["cmi.core.score.raw", "140"],
      returned: "false",
      errorCode: "405",
      diagnostic: "Incorrect data type",
      warnings: [{ code: "value-out-of-range", message: "The score must be from 0 to 100." }],
    },
    { index: 4, kind: "closed", time: "2026-01-05T09:00:12.000Z", finished: false, warnings: [{ code: "finish-missing", message: "The page closed without LMSFinish." }] },
  ]);

  showData(byId("data"), {
    "cmi.core.lesson_location": "<b>page-2</b>",
    "cmi.core.lesson_status": "incomplete",
    "cmi.core.score.raw": "",
    "cmi.core.student_name": "Learner, Sample",
  });
}
