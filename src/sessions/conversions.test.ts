import { describe, expect, it } from "vitest";
import { ONE_PDF, openPlan, type PlanPhase } from "../components/plan/model";
import type { DesktopInspection } from "../ipc.generated";
import type { Phase } from "../state";
import {
  closeConversion,
  conversionForRun,
  mapPhases,
  newConversion,
  openConversion,
  pastConversion,
  patchConversion,
  phasePath,
  runningConversion,
  selectConversion,
  selectedConversion,
  startSessions,
} from "./conversions";
import { historyEntry } from "../testing/sessionFixtures";

const info = { format: "csv" } as DesktopInspection;
const ready = (path: string): Phase => ({ name: "ready", path, info, sheet: null });
const converting = (path: string, operationId: string): Phase => ({
  name: "converting",
  path,
  info,
  to: "parquet",
  rows: 0,
  percent: 0,
  operationId,
  stage: null,
  completedPages: null,
  totalPages: null,
  cancelRequested: false,
});

const one = () => startSessions(newConversion("a", 1));
const ids = (sessions: { conversions: { id: string }[] }) => sessions.conversions.map((conversion) => conversion.id);

describe("conversions", () => {
  it("starts with one selected idle conversion", () => {
    const sessions = one();
    expect(ids(sessions)).toEqual(["a"]);
    expect(selectedConversion(sessions).phase).toEqual({ name: "idle" });
  });

  it("keeps the earlier conversion in the list when a new one opens", () => {
    const sessions = openConversion(patchConversion(one(), "a", { phase: ready("/d/a.csv") }), newConversion("b", 2), "parquet");
    expect(ids(sessions)).toEqual(["a", "b"]);
    expect(sessions.selectedId).toBe("b");
    expect(sessions.conversions[0].target).toBe("parquet");
    expect(sessions.conversions[0].phase.name).toBe("ready");
  });

  it("drops a conversion that holds nothing once another is selected", () => {
    const idle = openConversion(one(), newConversion("b", 2));
    expect(ids(idle)).toEqual(["b"]);
    const reading = patchConversion(one(), "a", { phase: { name: "inspecting", path: "/d/a.csv" } });
    expect(ids(openConversion(reading, newConversion("b", 2)))).toEqual(["b"]);
    const past = openConversion(one(), pastConversion("p", 2, historyEntry()));
    expect(ids(openConversion(past, newConversion("c", 3)))).toEqual(["c"]);
  });

  it("selects an existing conversion and ignores an unknown one", () => {
    const two = openConversion(patchConversion(one(), "a", { phase: ready("/d/a.csv") }), newConversion("b", 2));
    const back = selectConversion(patchConversion(two, "b", { phase: ready("/d/b.csv") }), "a", "json");
    expect(back.selectedId).toBe("a");
    expect(ids(back)).toEqual(["a", "b"]);
    expect(back.conversions[1].target).toBe("json");
    expect(selectConversion(back, "missing")).toBe(back);
    expect(selectConversion(back, "a")).toBe(back);
  });

  it("closes the selected conversion and leaves the others", () => {
    const two = openConversion(patchConversion(one(), "a", { phase: ready("/d/a.csv") }), newConversion("b", 2));
    const closed = closeConversion(patchConversion(two, "b", { phase: ready("/d/b.csv") }), newConversion("c", 3));
    expect(ids(closed)).toEqual(["a", "c"]);
    expect(closed.selectedId).toBe("c");
  });

  it("patches one conversion by id and returns the same state when nothing changes", () => {
    const sessions = one();
    expect(patchConversion(sessions, "a", { allSheets: false })).toBe(sessions);
    expect(patchConversion(sessions, "gone", { allSheets: true })).toBe(sessions);
    const patched = patchConversion(sessions, "a", (conversion) => ({ allSheets: !conversion.allSheets }));
    expect(patched.conversions[0].allSheets).toBe(true);
  });

  it("remembers every operation a conversion ran so history rows are not listed twice", () => {
    let sessions = patchConversion(one(), "a", { phase: converting("/d/a.csv", "gui-1") });
    sessions = patchConversion(sessions, "a", { phase: ready("/d/a.csv") });
    sessions = patchConversion(sessions, "a", { phase: converting("/d/a.csv", "gui-2") });
    expect(sessions.conversions[0].runIds).toEqual(["gui-1", "gui-2"]);
    expect(conversionForRun(sessions, "gui-1")?.id).toBe("a");
    expect(conversionForRun(sessions, "gui-9")).toBeNull();
  });

  it("finds the one running conversion and updates phases across the list", () => {
    let sessions = patchConversion(one(), "a", { phase: converting("/d/a.csv", "gui-1") });
    sessions = openConversion(sessions, newConversion("b", 2));
    expect(runningConversion(sessions)?.id).toBe("a");
    const progressed = mapPhases(sessions, (phase) =>
      phase.name === "converting" && phase.operationId === "gui-1" ? { ...phase, percent: 40 } : phase,
    );
    expect(progressed.conversions[0].phase).toMatchObject({ percent: 40 });
    expect(progressed.conversions[1]).toBe(sessions.conversions[1]);
    expect(runningConversion(one())).toBeNull();
  });

  it("names a conversion by its first input", () => {
    expect(phasePath({ name: "idle" })).toBeNull();
    expect(phasePath(ready("/d/a.csv"))).toBe("/d/a.csv");
    expect(phasePath(pastConversion("p", 1, historyEntry()).phase)).toBe("/data/orders.csv");
    expect(phasePath(pastConversion("p", 1, historyEntry({ inputs: [] })).phase)).toBe("orders.csv");
  });

  it("names a run of chosen files by the first one it sends, as it is stored", () => {
    const files = ["a.heic", "b.csv", "x.jpg", "y.jpg"].map((name) => ({ path: `/d/${name}`, rel: name, bytes: 1 }));
    const chosen = openPlan(null, { files }, {});
    const sent = (change: Partial<PlanPhase>) => phasePath({ ...chosen, started: true, ...change });
    expect(phasePath(chosen)).toBe("/d/a.heic");
    expect(sent({ items: [{ input: "/d/b.csv", to: "parquet" }] })).toBe("/d/b.csv");
    expect(sent({ items: [{ input: ONE_PDF, to: "pdf" }, { input: "/d/b.csv", to: "parquet" }], together: ["/d/x.jpg", "/d/y.jpg"] })).toBe("/d/b.csv");
    expect(sent({ items: [{ input: ONE_PDF, to: "pdf" }], together: ["/d/x.jpg", "/d/y.jpg"] })).toBe("/d/x.jpg");
    expect(sent({ root: "/d", items: [{ input: "/d/b.csv", to: "parquet" }] })).toBe("/d");
  });
});
