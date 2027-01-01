import { invoke } from "@tauri-apps/api/core";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import { COMMAND_OPEN_OUTPUT_PATH, COMMAND_REVEAL_OUTPUT_PATH, type BatchFileOutcome } from "../../ipc.generated";
import { cancelled, folderPlan, ok, ready, running } from "../../testing/folderPlan";
import { Stage } from "../../testing/stagePanels";
import { planItems, type PlanPhase } from "./model";

beforeEach(() => vi.mocked(invoke).mockClear());
afterEach(cleanup);

const inputs = planItems(ready()).map((item) => item.input);
const failing = (input: string): BatchFileOutcome => ({ index: 0, input, ok: false, error: { kind: "invalid-data", message: "", fields: {} } });
const show = (phase: PlanPhase) => render(<Stage>{folderPlan(phase)}</Stage>);
const button = () => within(screen.getByRole("group", { name: "Conversion" })).queryByRole("button", { name: "Show in folder" });
const finished = (results: BatchFileOutcome[]) => running(ready(), results, true);

it("holds the notice and Convert in one group, so a row that wraps cannot part them", () => {
  show(ready());
  const group = document.querySelector("[data-plan-convert]")!.closest(".bar__acts")!;
  expect([...group.querySelectorAll("button")].map((one) => one.className)).toEqual(["ntoken", "primary"]);
});

describe("Show in folder after a folder run", () => {
  it.each([
    ["every file was written", finished(inputs.map((input) => ok(input))), "/d/shoot/a.csv.out"],
    ["some files failed", finished([failing(inputs[0]), ...inputs.slice(1).map((input) => ok(input))]), "/d/shoot/b.csv.out"],
    ["the run was stopped", finished([ok(inputs[0]), ...inputs.slice(1).map(cancelled)]), "/d/shoot/a.csv.out"],
    ["the files were written over two runs", { ...finished([ok(inputs[4])]), kept: inputs.slice(0, 4).map((input) => ok(input)) }, "/d/shoot/a.csv.out"],
  ])("shows a written file in the one folder that holds the results when %s", (_, phase, path) => {
    show(phase);
    fireEvent.click(button()!);
    expect(invoke).toHaveBeenCalledExactlyOnceWith(COMMAND_REVEAL_OUTPUT_PATH, { path });
  });

  it.each([
    ["the results are in two folders", finished([...inputs.slice(1).map((input) => ok(input)), { ...ok(inputs[0]), outputPath: "/d/shoot/day/a.csv.out" }])],
    ["nothing was written", finished(inputs.map(failing))],
    ["the run has not finished", running(ready(), [ok(inputs[0])])],
    ["the files were written to two places", { ...finished([...inputs.slice(1).map((input) => ok(input)), { ...ok(inputs[0]), outputPath: "/out/a.csv.out" }]), savedTo: undefined }],
  ])("is not offered when %s", (_, phase) => {
    show(phase);
    expect(button()).toBeNull();
  });

  it("opens the chosen folder when results are saved there, also from subfolders", () => {
    show({ ...finished([ok(inputs[0]), { ...ok(inputs[1]), outputPath: "/out/day/b.csv.out" }]), savedTo: "/out" });
    fireEvent.click(button()!);
    expect(invoke).toHaveBeenCalledExactlyOnceWith(COMMAND_OPEN_OUTPUT_PATH, { path: "/out" });
  });
});
