import { afterEach, describe, expect, it } from "vitest";
import {
  BETA_TARGETS,
  TARGETS,
  betaRouteKey,
  betaRoutesFor,
  isBetaRoute,
  pathFormat,
  preferStable,
} from "./formats";

const original = { ...BETA_TARGETS };

afterEach(() => {
  for (const key of Object.keys(BETA_TARGETS)) delete BETA_TARGETS[key];
  Object.assign(BETA_TARGETS, original);
});

describe("generated beta targets", () => {
  it("declare a row for every input format the picker offers targets for", () => {
    expect(Object.keys(BETA_TARGETS).sort()).toEqual(Object.keys(TARGETS).sort());
  });

  it("only name targets the same input format offers", () => {
    for (const [format, betaTargets] of Object.entries(BETA_TARGETS)) {
      for (const target of betaTargets) expect(TARGETS[format]).toContain(target);
    }
  });
});

describe("beta route helpers", () => {
  it("treat a route as stable unless the registry lists it as beta", () => {
    expect(isBetaRoute("csv", "parquet")).toBe(false);
    expect(isBetaRoute("unknown", "parquet")).toBe(false);
    expect(betaRoutesFor(["csv", "tsv"], "parquet")).toEqual([]);
  });

  it("decide per route, not per extension or per target", () => {
    BETA_TARGETS.csv = ["parquet"];
    expect(isBetaRoute("csv", "parquet")).toBe(true);
    expect(isBetaRoute("csv", "json")).toBe(false);
    expect(isBetaRoute("tsv", "parquet")).toBe(false);
  });

  it("names each beta route once, keyed by input format and target", () => {
    BETA_TARGETS.csv = ["parquet"];
    BETA_TARGETS.tsv = ["parquet"];
    expect(betaRoutesFor(["csv", "csv", "tsv", "json"], "parquet")).toEqual([
      betaRouteKey("csv", "parquet"),
      betaRouteKey("tsv", "parquet"),
    ]);
  });

  it("reads the input format of a path from its extension in any case", () => {
    expect(pathFormat("a/report.CSV")).toBe("csv");
    expect(pathFormat("a/report.unknown")).toBeUndefined();
  });
});

describe("the default target of a conversion", () => {
  it("is the first stable target, so a beta route is never chosen for the user", () => {
    expect(isBetaRoute("pdf", "xlsx")).toBe(true);
    expect(isBetaRoute("pdf", "docx")).toBe(false);
    expect(preferStable(TARGETS.pdf, (target) => isBetaRoute("pdf", target))).toBe("docx");
  });

  it("falls back to the first target when every route is beta", () => {
    expect(preferStable(["a", "b"], () => true)).toBe("a");
  });

  it("keeps the first target when it is stable", () => {
    expect(preferStable(TARGETS.csv, (target) => isBetaRoute("csv", target))).toBe(TARGETS.csv[0]);
  });
});
