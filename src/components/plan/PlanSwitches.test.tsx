import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import type { FolderPlan as Plan, PlannedFile } from "../../ipc.generated";
import { DEFAULT_SAVING } from "../../saving";
import { LivePlan, folderPlan, ok, running } from "../../testing/folderPlan";
import { Stage } from "../../testing/stagePanels";
import { ONE_PDF, SKIP, openPlan, pictureInputs, planItems, type PlanPhase } from "./model";

afterEach(cleanup);

const picture = (path: string, rel = path.split("/").pop()!): PlannedFile => ({ path, rel, bytes: 4, format: "png", family: "image" });
const NESTED: Plan = { files: [picture("/d/shoot/a.png", "a.png"), picture("/d/shoot/day/b.png", "day/b.png")] };
const FLAT: Plan = { files: [picture("/d/shoot/a.png"), picture("/d/shoot/b.png")] };
const savedTo = { saving: { ...DEFAULT_SAVING, saveTo: "/out" } };

const keepSwitch = () => screen.queryByRole("switch", { name: "Keep subfolders" });
const onePdfSwitch = () => screen.queryByRole("switch", { name: "One PDF for all pictures" });
const everyFrameSwitch = () => screen.queryByRole("switch", { name: "Put every frame in the PDF, one per page" });
const planLine = () => document.querySelector<HTMLButtonElement>(".planline")!;
const adjust = () => fireEvent.click(planLine());

function live(start: PlanPhase, extra = {}) {
  let phase = start;
  render(
    <Stage>
      <LivePlan start={start} seen={(next) => (phase = next)} extra={extra} />
    </Stage>,
  );
  return () => phase;
}

describe("Keep subfolders", () => {
  it("is offered on by default for a folder with subfolders saved to a chosen folder, and its words follow it", () => {
    const now = live(openPlan("/d/shoot", NESTED, {}), savedTo);
    expect(planLine().getAttribute("aria-label")).toBe("Settings: in out, JPG, Subfolders kept. Change them");
    adjust();
    const keep = keepSwitch()!;
    expect(keep.getAttribute("aria-checked")).toBe("true");
    expect(document.getElementById(keep.getAttribute("aria-describedby")!)!.textContent).toBe(
      "Writes each result in the same subfolder as its original.",
    );
    fireEvent.click(keep);
    expect(now().keep).toBe(false);
    expect(planLine().getAttribute("aria-label")).toContain("One flat folder");
  });

  it.each([
    ["next to the originals", openPlan("/d/shoot", NESTED, {}), {}],
    ["a folder without subfolders", openPlan("/d/shoot", FLAT, {}), savedTo],
    ["a selection", openPlan(null, NESTED, {}), savedTo],
  ])("is not offered when saving %s", (_, phase, extra) => {
    render(<Stage>{folderPlan(phase, undefined, extra)}</Stage>);
    expect(planLine().getAttribute("aria-label")).not.toMatch(/Subfolders kept|One flat folder/);
    adjust();
    expect(keepSwitch()).toBeNull();
  });
});

describe("the page size of a folder's PDFs", () => {
  const table: PlannedFile = { path: "/d/a.csv", rel: "a.csv", bytes: 1, format: "csv", family: "tabular" };

  it.each([
    ["only tables", [table], ["A4", "US Letter"]],
    ["pictures and tables", [table, picture("/d/b.png")], ["Original (the image’s own size)", "A4", "US Letter"]],
  ])("is one that %s can have", (_, files, sizes) => {
    render(<Stage>{folderPlan({ ...openPlan(null, { files }, {}), kinds: { csv: "pdf", png: "pdf" } })}</Stage>);
    adjust();
    const select = screen.getByRole<HTMLSelectElement>("combobox", { name: /^Page size/ });
    expect([...select.options].map((option) => option.textContent)).toEqual(sizes);
  });
});

describe("One PDF for all pictures", () => {
  const three: Plan = { files: ["a", "b", "c"].map((name) => picture(`/d/${name}.png`)) };
  const toPdf = (plan: Plan) => {
    const phase = openPlan(null, plan, {});
    return { ...phase, kinds: { ...phase.kinds, png: "pdf" } };
  };

  it("is offered off by default for two or more pictures going to PDF, and makes them one item", () => {
    const now = live(toPdf(three));
    adjust();
    const onePdf = onePdfSwitch()!;
    expect(onePdf.getAttribute("aria-checked")).toBe("false");
    expect(document.getElementById(onePdf.getAttribute("aria-describedby")!)!.textContent).toBe(
      "Writes one PDF with a page for each picture, in the order listed.",
    );
    fireEvent.click(onePdf);
    expect(now().combine).toBe(true);
    expect(planItems(now())).toEqual([{ input: ONE_PDF, to: "pdf" }]);
    expect(planLine().getAttribute("aria-label")).toContain("One PDF");
  });

  it.each([
    ["one picture", toPdf({ files: [picture("/d/a.png")] })],
    ["a kind that is not a picture", openPlan(null, { files: [{ path: "/d/a.csv", rel: "a.csv", bytes: 1, format: "csv", family: "tabular" }, { path: "/d/b.csv", rel: "b.csv", bytes: 1, format: "csv", family: "tabular" }] }, {})],
    ["pictures going to another format", (() => { const phase = openPlan(null, three, {}); return { ...phase, kinds: { png: "jpg" } }; })()],
  ])("is not offered for %s", (_, phase) => {
    render(<Stage>{folderPlan(phase)}</Stage>);
    adjust();
    expect(onePdfSwitch()).toBeNull();
  });

  it.each([
    ["none", {}, [], 0],
    ["a picture set to Skip and a file Iqleb cannot read", { "/d/c.png": SKIP }, [{ path: "/d/z.heic", rel: "z.heic", bytes: 1, skip: { kind: "unsupported", name: "HEIC", reason: "patent" } }], 2],
  ])("counts every page of the one PDF as converted, so the files left out before, during and after the run are %s", (_, files, unread, count) => {
    const tables = ["a", "b", "c"].map((name): PlannedFile => ({ path: `/d/${name}.csv`, rel: `${name}.csv`, bytes: 1, format: "csv", family: "tabular" }));
    const phase: PlanPhase = { ...toPdf({ files: [...tables, ...three.files, ...(unread as PlannedFile[])] }), files, combine: true };
    const started = { ...phase, together: pictureInputs(phase) };
    const results = planItems(phase).map((item) => ok(item.input));
    const said = count === 0 ? [] : [`${count} skipped`];
    const skipped = () => [...document.querySelectorAll(".meta li, .bar__proof > span")].map((part) => part.textContent).filter((part) => part!.includes("skipped"));
    const view = render(<Stage>{folderPlan(phase)}</Stage>);
    expect(skipped()).toEqual(said);
    view.rerender(<Stage>{folderPlan(running(started, results.slice(0, 3)))}</Stage>);
    expect(skipped()).toEqual(said);
    view.rerender(<Stage>{folderPlan(running(started, results, true))}</Stage>);
    expect(screen.getByText("Converted 4 of 4 files")).toBeTruthy();
    expect(skipped()).toEqual([...said, ...said]);
  });

  it("says in the head how many files go in and how many results come out, and counts the files on Convert", () => {
    const tables = ["a", "b", "c"].map((name): PlannedFile => ({ path: `/d/${name}.csv`, rel: `${name}.csv`, bytes: 1, format: "csv", family: "tabular" }));
    const each = toPdf({ files: [...tables, ...three.files] });
    const head = () => [...document.querySelectorAll(".meta li")].map((fact) => fact.textContent);
    const view = render(<Stage>{folderPlan(each)}</Stage>);
    expect(head()).toEqual(["Selection", "6 files", "15 B", "6 to convert"]);
    view.rerender(<Stage>{folderPlan({ ...each, combine: true })}</Stage>);
    expect(head()).toEqual(["Selection", "6 files", "15 B", "6 to convert", "4 results"]);
    expect(screen.getByRole("button", { name: "Convert 6 files" })).toBeTruthy();
  });

  it("says that the one PDF is being written once nothing else is left", () => {
    const table: PlannedFile = { path: "/d/t.csv", rel: "t.csv", bytes: 1, format: "csv", family: "tabular" };
    const phase = { ...toPdf({ files: [table, ...three.files] }), combine: true, together: three.files.map((file) => file.path) };
    const says = () => document.querySelector("[data-one-pdf] .plan__status")!.textContent;
    const view = render(<Stage>{folderPlan(running(phase, []))}</Stage>);
    expect(says()).toBe("Waiting · PDF");
    view.rerender(<Stage>{folderPlan(running(phase, [ok("/d/t.csv")]))}</Stage>);
    expect(says()).toBe("Converting to PDF");
  });

  it("shows one result row for three pictures written as one PDF", () => {
    const phase = { ...toPdf(three), combine: true, together: three.files.map((file) => file.path) };
    render(<Stage>{folderPlan(running(phase, [ok(ONE_PDF)], true))}</Stage>);
    expect(screen.getByText("Converted 1 of 1 file")).toBeTruthy();
    expect(document.querySelectorAll("[data-one-pdf]")).toHaveLength(1);
    expect(document.querySelector(".bar__proof")!.textContent).toContain("1 file written");
  });

  it.each([
    [3, ["Page 1 of the one PDF", "Page 2 of the one PDF", "Page 3 of the one PDF"]],
    [6, ["Part of the one PDF", "Part of the one PDF", "Part of the one PDF"]],
    [undefined, ["Part of the one PDF", "Part of the one PDF", "Part of the one PDF"]],
  ])("names the page of each of three pictures only when the PDF has a page for each: %s pages", (pages, said) => {
    const phase = { ...toPdf(three), combine: true, together: three.files.map((file) => file.path) };
    const outcome = pages === undefined ? [] : [{ ...ok(ONE_PDF), document: { pages, fallbackPages: 0, fidelity: "image-pages" as const, diagnostics: [] } }];
    render(<Stage>{folderPlan(running(phase, outcome, pages !== undefined))}</Stage>);
    expect([...document.querySelectorAll("tr:not([data-one-pdf]) .plan__status")].map((status) => status.textContent)).toEqual(said);
  });
});

describe("every frame in the one PDF", () => {
  const onePdf = (...names: string[]): PlanPhase => {
    const files = names.map((name) => ({ ...picture(`/d/${name}`), format: name.split(".")[1] as PlannedFile["format"] }));
    const phase = openPlan(null, { files }, {});
    return { ...phase, kinds: Object.fromEntries(Object.keys(phase.kinds).map((format) => [format, "pdf"])), combine: true };
  };

  it("is offered off with an animation among the pictures, says what off means and is named in the plan line once it is on", () => {
    const now = live(onePdf("a.gif", "b.jpeg"));
    expect(planLine().getAttribute("aria-label")).not.toContain("Every frame");
    adjust();
    const every = everyFrameSwitch()!;
    expect(every.getAttribute("aria-checked")).toBe("false");
    expect(document.getElementById(every.getAttribute("aria-describedby")!)!.textContent).toBe("When off, an animation gives only its first frame.");
    fireEvent.click(every);
    expect(now().everyFrame).toBe(true);
    expect(planLine().getAttribute("aria-label")).toContain("Every frame");
    fireEvent.click(onePdfSwitch()!);
    expect(everyFrameSwitch()).toBeNull();
    expect(planLine().getAttribute("aria-label")).not.toContain("Every frame");
  });

  it("is not offered for pictures that hold one frame, nor for a TIFF, whose pages always go in", () => {
    live(onePdf("a.jpeg", "b.tiff"));
    adjust();
    expect(onePdfSwitch()!.getAttribute("aria-checked")).toBe("true");
    expect(everyFrameSwitch()).toBeNull();
  });

  it("is not offered for an animation that does not go into the PDF", () => {
    const phase = onePdf("a.gif", "b.jpeg", "c.jpeg");
    live({ ...phase, kinds: { ...phase.kinds, gif: "png" } });
    adjust();
    expect(onePdfSwitch()!.getAttribute("aria-checked")).toBe("true");
    expect(everyFrameSwitch()).toBeNull();
  });
});

describe("a selection", () => {
  it("names the files, says Selection and titles its settings for these files", () => {
    render(<Stage>{folderPlan(openPlan(null, FLAT, {}))}</Stage>);
    expect(screen.getAllByRole("listitem")[0].textContent).toBe("Selection");
    expect(screen.getByRole("region", { name: "Plan for 2 files" })).toBeTruthy();
    adjust();
    expect(screen.getByRole("dialog", { name: "Settings for these files" })).toBeTruthy();
  });

  it("shows the parent folder only beside files that share a name", () => {
    const plan: Plan = { files: [picture("/d/one/a.png"), picture("/d/two/a.png"), picture("/d/two/b.png")] };
    render(<Stage>{folderPlan(openPlan(null, plan, {}))}</Stage>);
    expect([...document.querySelectorAll(".plan__parent")].map((parent) => parent.textContent)).toEqual(["one", "two"]);
  });
});
