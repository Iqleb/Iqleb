import { describe, expect, it } from "vitest";
import { initialEta, stepEta, timeLeft, timeLeftText, type EtaState } from "./eta";
import { makeTranslator } from "./i18n";

const t = makeTranslator("en");

function run(steps: [number, number | null, string?][]): EtaState {
  return steps.reduce((state, [at, percent, key]) => stepEta(state, at, percent, key ?? "rows"), initialEta(0));
}

describe("stepEta", () => {
  it("stays hidden for the first seconds and below a few percent", () => {
    expect(run([[0, 0], [2000, 50]]).shown).toBeNull();
    expect(run([[0, 0], [5000, 2]]).shown).toBeNull();
  });

  it("projects the remaining time from the rate so far", () => {
    expect(run([[0, 0], [4000, 40]]).shown).toBeCloseTo(6);
  });

  it("starts over when the stage changes or the percent drops", () => {
    expect(run([[0, 0], [4000, 40], [5000, 50, "writing"]]).shown).toBeNull();
    expect(run([[0, 0], [4000, 40], [5000, 10]]).shown).toBeNull();
  });

  it("follows a big drop at once and a rise slowly", () => {
    const settled = run([[0, 0], [10_000, 10]]);
    expect(settled.shown).toBeCloseTo(90);
    expect(stepEta(settled, 11_000, 60, "rows").shown).toBeLessThan(45);
    const stalled = stepEta(settled, 20_000, 10, "rows");
    expect(stalled.shown!).toBeGreaterThan(81);
    expect(stalled.shown!).toBeLessThan(180);
  });
});

describe("timeLeft", () => {
  it("says finishing near the end and nothing while hidden", () => {
    const state = run([[0, 0], [4000, 40]]);
    expect(timeLeft(state, 40)).toBeCloseTo(6);
    expect(timeLeft(state, 99.6)).toBe("finishing");
    expect(timeLeft(initialEta(0), 40)).toBeNull();
  });
});

describe("timeLeftText", () => {
  it("rounds up to whole seconds, then to fives, then to minutes", () => {
    expect(timeLeftText(3.2, t)).toBe("about 4 seconds left");
    expect(timeLeftText(12, t)).toBe("about 15 seconds left");
    expect(timeLeftText(170, t)).toBe("about 3 minutes left");
    expect(timeLeftText("finishing", t)).toBe("Finishing…");
  });
});
