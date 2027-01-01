import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render } from "@testing-library/react";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { FanoutRun, type FanoutPhase } from "./FanoutRun";
import { inspection } from "../../testing/inspection";

afterEach(cleanup);

const NAMES = ["archive/2024", "reports/2024", "C:\\data\\t", "a\u202Eb"];
const SHOWN = ["archive/2024", "reports/2024", "C:\\data\\t", "a<U+202E>b"];
const RUN = { to: "csv", saveTo: null, path: "/data/app.db", info: inspection({ format: "sqlite" }), results: [], operationId: "op-1", cancelRequested: false };
const results = NAMES.map((input, index) => ({ index, input, ok: true, outputPath: "/data/invoice\u202Evsc.pdf" }));

const shown = (phase: FanoutPhase) => {
  render(<FanoutRun phase={phase} onCancel={() => {}} onReset={() => {}} onError={() => {}} />);
  return [...document.querySelectorAll(".fanout__name")].map((name) => name.textContent);
};

describe("row names", () => {
  it("shows each SQLite table by its full name with controls as text", () => {
    expect(shown({ ...RUN, name: "sheets", sheets: NAMES, finished: false })).toEqual(SHOWN);
  });

  it("shows finished rows by their full name", () => {
    expect(shown({ ...RUN, name: "sheets", sheets: NAMES, finished: true, results })).toEqual(SHOWN);
  });

  it("shows each frame by its full name", () => {
    expect(shown({ ...RUN, name: "frames", frames: NAMES, finished: false })).toEqual(SHOWN);
  });

  it("shows controls in an output name as text", () => {
    shown({ ...RUN, name: "sheets", sheets: NAMES, finished: true, results });
    expect(document.querySelector(".fanout .plan__path")!.textContent).toBe("invoice<U+202E>vsc.pdf");
  });
});
