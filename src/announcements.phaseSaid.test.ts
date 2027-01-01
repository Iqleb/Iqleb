import { describe, expect, it } from "vitest";
import { phaseSaid } from "./announcements";
import { openPlan } from "./components/plan/model";
import { makeTranslator } from "./i18n";
import { PLAN, ok, ready, running } from "./testing/folderPlan";
import { PHASES } from "./testing/stagePanels";

const t = makeTranslator("en");
const RESULTS = PLAN.files.filter((file) => file.format).map((file) => ok(file.path));

describe("phaseSaid says each change once", () => {
  it("says no start and no end when another conversion comes on screen", () => {
    expect(phaseSaid(PHASES.converting, PHASES.failed, false, t)).toBeNull();
    expect(phaseSaid(PHASES.converting, PHASES.done, false, t)).toBeNull();
    expect(phaseSaid(PHASES.done, PHASES.converting, false, t)).toBeNull();
  });

  it("says that the new file is being checked, once, when that step begins", () => {
    const checking = { ...PHASES.converting, percent: null, stage: "checking" } as unknown as typeof PHASES.converting;
    expect(phaseSaid(PHASES.converting, checking, true, t)).toBe("Checking the file…");
    expect(phaseSaid(PHASES.converting, checking, false, t)).toBeNull();
    expect(phaseSaid(checking, { ...checking }, true, t)).toBeNull();
    expect(phaseSaid(PHASES.converting, { ...PHASES.converting, rows: 4 }, true, t)).toBeNull();
  });

  it("says the folder run ended only on the change that ends it", () => {
    const started = running(ready(), []);
    const finished = running(started, RESULTS, true);
    expect(phaseSaid(started, finished, true, t)).not.toBeNull();
    expect(phaseSaid(finished, { ...finished }, true, t)).toBeNull();
  });

  it("counts every picture that goes into one PDF when it says what a folder holds", () => {
    const pictures = ready((phase) => ({ ...phase, kinds: { ...phase.kinds, jpeg: "pdf" }, combine: true }));
    expect(phaseSaid({ name: "idle" }, pictures, false, t)).toContain("7 files");
    expect(phaseSaid({ name: "idle" }, pictures, false, t)).toContain("5 to convert");
  });

  it("says a newly opened folder even while another plan is shown", () => {
    const first = ready();
    const second = openPlan("/d/other", { ...PLAN }, {});
    expect(phaseSaid(first, second, false, t)).toMatch(/^Opened other/);
    expect(phaseSaid(first, { ...first }, false, t)).toBeNull();
  });
});
