import { invoke } from "@tauri-apps/api/core";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import { COMMAND_OPEN_OUTPUT_PATH, COMMAND_REVEAL_OUTPUT_PATH, type PlannedFile } from "../../ipc.generated";
import { folderPlan, ok, ready, running } from "../../testing/folderPlan";
import { Stage } from "../../testing/stagePanels";
import { ONE_PDF, openPlan, planItems, type PlanPhase } from "./model";

afterEach(() => {
  cleanup();
  vi.mocked(invoke).mockClear();
});

const csv = (path: string, rel: string): PlannedFile => ({ path, rel, bytes: 4, format: "csv", family: "tabular" });
const show = (phase: PlanPhase) => render(<Stage>{folderPlan(phase)}</Stage>);
const named = (name: string) => screen.getAllByRole("rowheader", { name });

describe("the headers of the folder plan's table", () => {
  it("name each file row by its path, spaces included, and by its own choice, not by its checkbox", () => {
    show({ ...openPlan("/d", { root: "/d", files: [csv("/d/my data/a b.csv", "my data/a b.csv"), csv("/d/c.csv", "c.csv")] }, {}), files: { "/d/c.csv": "xlsx" } });
    expect(named("my data/a b.csv")).toHaveLength(1);
    expect(named("c.csv Set for this file")).toHaveLength(1);
  });

  it("add the folder to files that share a name", () => {
    show(openPlan(null, { files: [csv("/d/one/a.csv", "a.csv"), csv("/d/two/a.csv", "a.csv")] }, {}));
    expect(named("a.csv one")).toHaveLength(1);
    expect(named("a.csv two")).toHaveLength(1);
  });

  it("name the Kind column and the Other files row by their words, not by the control beside them", () => {
    show(ready());
    expect(screen.getByRole("columnheader", { name: "Kind" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Show the 1 file" }));
    expect(named("Other files")).toHaveLength(1);
    expect(named("HEIC")).toHaveLength(1);
    expect(named("README")).toHaveLength(1);
  });

  it("keep their names once the plan has run", () => {
    show(running(ready(), planItems(ready()).map((item) => ok(item.input)), true));
    expect(screen.getByRole("columnheader", { name: "Kind" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Show the 3 files" }));
    expect(["CSV tables", "a.csv", "b.csv", "c.csv", "JPG pictures", "HEIC", "Other files"].map((name) => named(name).length)).toEqual([1, 1, 1, 1, 1, 1, 1]);
  });
});

describe("a button that every row repeats", () => {
  const named = (name: string) => screen.getByRole("button", { name });

  it("says which file it opens alone", () => {
    show(ready());
    fireEvent.click(named("Show the 3 files"));
    expect(["a.csv", "b.csv", "c.csv"].map((file) => named(`Open alone ${file}`).textContent)).toEqual(["Open alone", "Open alone", "Open alone"]);
  });

  it("says which file's result it opens or shows, and in which folder", () => {
    show(running(ready(), planItems(ready()).map((item) => ok(item.input)), true));
    fireEvent.click(named("Show the 3 files"));
    fireEvent.click(named("Open b.csv"));
    fireEvent.click(named("Show in folder b.csv"));
    expect(vi.mocked(invoke).mock.calls).toEqual([
      [COMMAND_OPEN_OUTPUT_PATH, { path: "/d/shoot/b.csv.out" }],
      [COMMAND_REVEAL_OUTPUT_PATH, { path: "/d/shoot/b.csv.out" }],
    ]);
    expect(named("Show in folder b.csv").getAttribute("aria-description")).toContain("/d/shoot");
  });

  it("says which failed file it fixes, under a heading that leaves saying the failure to the window's live region", () => {
    const failure = { index: 0, input: "/d/shoot/a.csv", ok: false, error: { kind: "io", message: "", fields: {} } };
    show(running(ready(), [failure, ...planItems(ready()).slice(1).map((item) => ok(item.input))], true));
    expect(named("Try again a.csv").textContent).toBe("Try again");
    expect(screen.getByRole("heading", { name: "1 file failed" })).toBeTruthy();
    expect(screen.getByRole("table", { name: "1 file failed" })).toBeTruthy();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("adds the folder to files that share a name", () => {
    const plan = openPlan(null, { files: [csv("/d/one/a.csv", "a.csv"), csv("/d/two/a.csv", "a.csv")] }, {});
    const view = show(plan);
    expect(named("Open alone a.csv two").textContent).toBe("Open alone");
    view.rerender(<Stage>{folderPlan(running(plan, planItems(plan).map((item) => ok(item.input)), true))}</Stage>);
    expect(["Open a.csv one", "Show in folder a.csv one"].map((name) => named(name).textContent)).toEqual(["Open", "Show in folder"]);
  });

  it("names the one PDF of all pictures", () => {
    const phase = { ...ready(), kinds: { csv: "parquet", jpeg: "pdf" }, combine: true, together: ["/d/shoot/x.jpg", "/d/shoot/y.jpg"] };
    show(running(phase, planItems(phase).map((item) => (item.input === ONE_PDF ? { ...ok(ONE_PDF), outputPath: "/d/shoot/x.pdf" } : ok(item.input))), true));
    expect(named("Open One PDF").textContent).toBe("Open");
  });
});

describe("the caption under the folder plan's table", () => {
  it("is there only while the plan is ready, because the bar says the rest", () => {
    const captions = () => document.querySelectorAll(".stagecap").length;
    const view = show(ready());
    expect(captions()).toBe(1);
    view.rerender(<Stage>{folderPlan(running(ready(), []))}</Stage>);
    expect(captions()).toBe(0);
    expect(screen.getAllByText("The originals are unchanged")).toHaveLength(1);
    view.rerender(<Stage>{folderPlan(running(ready(), planItems(ready()).map((item) => ok(item.input)), true))}</Stage>);
    expect(captions()).toBe(0);
    expect(screen.getAllByText("the originals are unchanged")).toHaveLength(1);
  });
});
