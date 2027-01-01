import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import { PLAN, folderPlan, ok, ready, running } from "../../testing/folderPlan";
import { Stage } from "../../testing/stagePanels";
import { FILES_SHOWN, openPlan, type PlanPhase } from "./model";

const show = (phase: PlanPhase) => render(<Stage>{folderPlan(phase)}</Stage>);

afterEach(cleanup);

describe("the columns and the length of the folder plan's table", () => {
  it.each([
    ["Becomes", ready()],
    ["Result", running(ready(), [])],
  ])("ends its header row with %s", (last, phase) => {
    show(phase);
    expect(screen.getAllByRole("columnheader").map((head) => head.textContent)).toEqual(["Kind", "Files", "Size", last]);
  });

  it("counts no file a run leaves out as converted while the run goes on", () => {
    const [a, b] = PLAN.files.map((file) => file.path);
    show(running(ready(), [{ index: 0, input: a, ok: false, skipped: true }]));
    expect(document.querySelector(".plan__kind .plan__status")?.textContent).toMatch(/^0 of 2/);
    cleanup();
    show(running(ready(), [{ index: 0, input: a, ok: false, skipped: true }, ok(b)]));
    expect(document.querySelector(".plan__kind .plan__status")?.textContent).toMatch(/^1 of 2/);
  });

  it("lists the first files of a long kind and counts the rest", () => {
    const files = Array.from({ length: FILES_SHOWN + 3 }, (_, index) => ({ ...PLAN.files[0], path: `/d/shoot/${index}.csv`, rel: `${index}.csv` }));
    show(openPlan("/d/shoot", { ...PLAN, files }, {}));
    fireEvent.click(screen.getByRole("button", { name: "Show the 203 files" }));
    expect(screen.getAllByRole("combobox", { name: /^What \d+\.csv becomes$/ })).toHaveLength(200);
    expect(screen.getByRole("cell", { name: "and 3 more" })).toBeTruthy();
  });
});
