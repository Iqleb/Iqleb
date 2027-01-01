import { describe, expect, it } from "vitest";
import type { BatchFileOutcome, FolderPlan } from "../../ipc.generated";
import { TARGETS } from "../../formats.generated";
import { SKIP, chooseFile, chooseFiles, firstTarget, kindTargets, offersOnePdf, openPlan, tally } from "./model";

const PLAN: FolderPlan = {
  root: "/d/shoot",
  files: [
    { path: "/d/shoot/a.csv", rel: "a.csv", bytes: 10, format: "csv", family: "tabular" },
    { path: "/d/shoot/x.png", rel: "x.png", bytes: 20, format: "png", family: "image" },
    { path: "/d/shoot/y.png", rel: "y.png", bytes: 20, format: "png", family: "image" },
  ],
};

const ready = () => openPlan(PLAN.root ?? null, PLAN, { csv: { to: "parquet", updatedAt: 1 } });

describe("one PDF for all pictures", () => {
  it("is offered for exactly two pictures going to PDF", () => {
    const phase = ready();
    expect(offersOnePdf({ ...phase, kinds: { ...phase.kinds, png: "pdf" } })).toBe(true);
  });
});

describe("the target a folder starts with", () => {
  const video = (format: "mp4" | "mov") => openPlan("/d", { root: "/d", files: [{ path: `/d/a.${format}`, rel: `a.${format}`, bytes: 1, format, family: "video" }] }, {});

  it.each(["mp4", "mov"] as const)("is MKV for %s with nothing remembered", (format) => {
    expect(video(format).kinds[format]).toBe("mkv");
  });

  it("is one the format offers, for every format", () => {
    for (const format of Object.keys(TARGETS)) {
      const target = firstTarget(format, {});
      expect(target === SKIP ? [SKIP] : kindTargets(format), format).toContain(target);
    }
  });

  it("is the remembered one when there is one", () => {
    expect(firstTarget("mp4", { mp4: { to: "wav", updatedAt: 1 } })).toBe("wav");
  });
});

describe("setting ticked files together", () => {
  it("setting files back to their kind's target puts them back under the kind", () => {
    const phase = chooseFile(ready(), "/d/shoot/a.csv", "json");
    expect(chooseFiles(phase, ["/d/shoot/a.csv"], phase.kinds.csv).files).toEqual({});
  });
});

describe("the read-back proof", () => {
  it("is not claimed when no file was written", () => {
    const failed: BatchFileOutcome = { index: 0, input: "/d/shoot/a.csv", ok: false, error: { kind: "io", message: "", fields: {} } };
    const phase = { ...ready(), items: [{ input: "/d/shoot/a.csv", to: "parquet" }], started: true, finished: true, results: [failed] };
    expect(tally(phase)).toMatchObject({ written: 0, failed: 1, verified: false });
  });
});
