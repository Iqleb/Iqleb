import { describe, expect, it } from "vitest";
import packageJson from "../package.json";
import { HIGHLIGHTS_VERSION, whatsNew } from "./whatsNew";

const decide = (stored: unknown, installed: string | undefined, highlights = "1.2.0") =>
  whatsNew(stored, installed, highlights);

describe("whatsNew", () => {
  it("records a fresh install without showing anything", () => {
    expect(decide(undefined, "1.2.0")).toEqual({ show: false, record: "1.2.0" });
  });

  it("shows after an upgrade that crosses the highlights", () => {
    expect(decide("1.1.0", "1.2.0")).toEqual({ show: true, record: "1.2.0" });
    expect(decide("0.9.0", "1.4.2")).toEqual({ show: true, record: "1.4.2" });
    expect(decide("1.9.0", "1.10.0", "1.10.0")).toEqual({ show: true, record: "1.10.0" });
  });

  it("records an upgrade with nothing new to say without showing anything", () => {
    expect(decide("1.2.0", "1.2.1")).toEqual({ show: false, record: "1.2.1" });
    expect(decide("1.0.0", "1.1.0")).toEqual({ show: false, record: "1.1.0" });
  });

  it("changes nothing for the same or a newer stored version", () => {
    expect(decide("1.2.0", "1.2.0")).toEqual({ show: false, record: null });
    expect(decide("2.0.0", "1.2.0")).toEqual({ show: false, record: null });
  });

  it("ignores prerelease and build suffixes", () => {
    expect(decide("1.2.0-beta.1", "1.2.0")).toEqual({ show: false, record: null });
    expect(decide("1.1.0+7", "1.2.0-rc.1")).toEqual({ show: true, record: "1.2.0-rc.1" });
  });

  it("replaces a stored value it cannot read", () => {
    for (const stored of ["", "next", "1.2", 12, null]) {
      expect(decide(stored, "1.2.0")).toEqual({ show: false, record: "1.2.0" });
    }
  });

  it("does nothing without a readable installed version", () => {
    expect(decide("1.0.0", undefined)).toEqual({ show: false, record: null });
    expect(decide("1.0.0", "next")).toEqual({ show: false, record: null });
  });

  it("has highlights written for a version no newer than this one", () => {
    expect(whatsNew("0.0.0", packageJson.version).show).toBe(true);
    expect(whatsNew(packageJson.version, packageJson.version, HIGHLIGHTS_VERSION).show).toBe(false);
  });
});
