import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import type { PlannedFile } from "../../ipc.generated";
import { folderPlan, ok, running } from "../../testing/folderPlan";
import { Stage } from "../../testing/stagePanels";
import { openPlan, planItems, type PlanPhase } from "./model";

afterEach(cleanup);

const OVERRIDE = "invoice\u202Evsc.csv";
const ESCAPED = "invoice<U+202E>vsc.csv";
const LOSSY = "caf\uFFFD.csv";

const csv = (folder: string, name: string): PlannedFile => ({ path: `${folder}/${name}`, rel: name, bytes: 4, format: "csv", family: "tabular" });
const failure = (input: string) => ({ index: 0, input, ok: false, error: { kind: "io", message: "No such file or directory (os error 2)", fields: {} } });
const show = (phase: PlanPhase) => render(<Stage>{folderPlan(phase)}</Stage>);
const paths = (within: string) => [...document.querySelectorAll(`${within} .plan__path`)].map((path) => path.textContent);

describe("file names in the plan", () => {
  it("draw a direction override as text in the ready row and the folder beside a shared name", () => {
    show(openPlan(null, { files: [csv("/d/a\u202Eb", OVERRIDE), csv("/d/c", OVERRIDE)] }, {}));
    expect(paths(".plan__table")).toEqual([ESCAPED, ESCAPED]);
    expect([...document.querySelectorAll(".plan__parent")].map((folder) => folder.textContent)).toEqual(["a<U+202E>b", "c"]);
  });

  it("draw a direction override as text in a finished row, its result and the failed files", () => {
    const phase = openPlan(null, { files: [csv("/d", OVERRIDE), csv("/d", "b.csv")] }, {});
    const [first, second] = planItems(phase);
    show(running(phase, [failure(first.input), { ...ok(second.input), outputPath: `/d/${OVERRIDE}` }], true));
    expect(paths(".plan__table")).toEqual([ESCAPED, "b.csv", ESCAPED]);
    expect(paths(".plan__failed")).toEqual([ESCAPED]);
  });

  it("keep a name the folder walk could not carry in full, whose file then fails with its own row and a fix", () => {
    const phase = openPlan("/d", { root: "/d", files: [csv("/d", LOSSY), csv("/d", "b.csv")] }, {});
    const [first, second] = planItems(phase);
    show(running(phase, [failure(first.input), ok(second.input)], true));
    expect(paths(".plan__table")[0]).toBe(LOSSY);
    expect(paths(".plan__failed")).toEqual([LOSSY]);
    expect(document.querySelectorAll(".plan__fix")).toHaveLength(1);
  });
});
