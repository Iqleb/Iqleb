import { describe, expect, it } from "vitest";
import type { Phase } from "../state";
import { inspection } from "../testing/inspection";
import { historyEntry } from "../testing/sessionFixtures";
import { newConversion, pastConversion, removeConversion, type Conversion, type Sessions } from "./conversions";

const ready = (id: string): Conversion => ({
  ...newConversion(id, Number(id.slice(1))),
  phase: { name: "ready", path: `/d/${id}.csv`, info: inspection(), sheet: null } satisfies Phase,
  runIds: [`run-${id}`],
});

const fresh = newConversion("fresh", 99);
const list = (ids: string[], selectedId: string): Sessions => ({ conversions: ids.map(ready), selectedId });
const ids = (sessions: Sessions) => sessions.conversions.map((conversion) => conversion.id);

describe("removeConversion", () => {
  it("removes the first conversion and shows the one after it", () => {
    const next = removeConversion(list(["c1", "c2", "c3"], "c1"), "c1", fresh);
    expect(ids(next)).toEqual(["c2", "c3"]);
    expect(next.selectedId).toBe("c2");
  });

  it("removes a middle conversion and shows the one before it", () => {
    const next = removeConversion(list(["c1", "c2", "c3"], "c2"), "c2", fresh);
    expect(ids(next)).toEqual(["c1", "c3"]);
    expect(next.selectedId).toBe("c1");
  });

  it("removes the last conversion and shows the one before it", () => {
    const next = removeConversion(list(["c1", "c2", "c3"], "c3"), "c3", fresh);
    expect(ids(next)).toEqual(["c1", "c2"]);
    expect(next.selectedId).toBe("c2");
  });

  it("removes the only conversion and shows a fresh, empty one", () => {
    const next = removeConversion(list(["c1"], "c1"), "c1", fresh);
    expect(next.conversions).toEqual([fresh]);
    expect(next.selectedId).toBe("fresh");
  });

  it("removes a conversion that is not shown and keeps the shown one", () => {
    const next = removeConversion(list(["c1", "c2", "c3"], "c3"), "c1", fresh);
    expect(ids(next)).toEqual(["c2", "c3"]);
    expect(next.selectedId).toBe("c3");
  });

  it("removes an opened past row and shows the newest conversion", () => {
    const sessions = list(["c1", "c2"], "past");
    sessions.conversions.push(pastConversion("past", 50, historyEntry()));
    const next = removeConversion(sessions, "past", fresh);
    expect(ids(next)).toEqual(["c1", "c2"]);
    expect(next.selectedId).toBe("c2");
  });

  it("never shows an empty conversion left in the list, and drops it", () => {
    const sessions = list(["c1"], "c1");
    sessions.conversions.unshift(newConversion("empty", 0));
    const next = removeConversion(sessions, "c1", fresh);
    expect(next.conversions).toEqual([fresh]);
  });

  it("changes nothing for an id that is not in the list", () => {
    const sessions = list(["c1", "c2"], "c1");
    expect(removeConversion(sessions, "nope", fresh)).toBe(sessions);
  });
});
