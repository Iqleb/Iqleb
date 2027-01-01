import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import { PLAN, cancelled, folderPlan, handlers, ok, ready, running } from "../../testing/folderPlan";
import { detectPlatform, setPlatform } from "../../platform";
import { defaults } from "../../testing/inspection";
import { Stage } from "../../testing/stagePanels";
import { SKIP, openPlan, planItems, type PlanPhase } from "./model";

const show = (phase: PlanPhase, on = handlers()) => {
  render(<Stage>{folderPlan(phase, on)}</Stage>);
  return on;
};

afterEach(cleanup);

const region = () => screen.getByRole("region", { name: "Plan for shoot" });
const meta = () => screen.getAllByRole("listitem").map((item) => item.textContent);
const more = () => fireEvent.click(screen.getByRole("button", { name: "More" }));

describe("the folder plan's stage", () => {
  it.each([
    ["ready", ready()],
    ["running", running(ready(), [])],
    ["stopped", running(ready(), planItems(ready()).map((item) => cancelled(item.input)), true)],
  ])("is a file's stage with its bar as the last part when %s", (_, phase) => {
    show(phase);
    const stage = region().closest("section");
    expect(stage?.className).toBe("panel filestage");
    expect(stage?.lastElementChild?.classList.contains("bar")).toBe(true);
  });
});

describe("More on the folder plan", () => {
  it.each([
    ["before Convert", ready(), true],
    ["while it converts", running(ready(), [ok("/d/shoot/a.csv")]), false],
    ["after the run", running(ready(), planItems(ready()).map((item) => ok(item.input)), true), true],
  ])("shows or hides every file and, unless it converts, removes the folder from the list: %s", (_, phase, removable) => {
    show(phase);
    more();
    expect(screen.getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Show every file",
      "Hide every file",
      ...(removable ? ["Remove from the list"] : []),
    ]);
  });
});

describe("the folder plan when ready", () => {
  afterEach(() => setPlatform(detectPlatform(navigator.userAgent)));

  it("tells a Mac user how to convert a skipped HEIC photo, and nobody else", () => {
    setPlatform("linux");
    show(ready());
    expect(region().textContent).not.toContain("Preview");
    cleanup();
    setPlatform("macos");
    show(ready());
    expect(within(region()).getAllByRole("row")[3].textContent).toContain("Open the photo in Preview");
  });

  it("lists a row per kind with a choice, a named skipped row and Other files, and counts the folder", () => {
    show(ready());
    expect(meta()).toEqual(["Folder", "7 files", "76 B", "5 to convert", "2 skipped"]);
    expect(document.querySelector(".filename .icon--folder")).not.toBeNull();
    const rows = within(region()).getAllByRole("row").slice(1);
    expect(rows.map((row) => within(row).getAllByRole("rowheader")[0].textContent)).toEqual([
      "CSV tables",
      "JPG pictures",
      "HEIC",
      "Other files",
    ]);
    expect(screen.getByRole("combobox", { name: "What CSV tables become" })).toBeTruthy();
    expect(screen.getByRole("combobox", { name: "What JPG pictures become" })).toBeTruthy();
    expect(within(rows[2]).queryByRole("combobox")).toBeNull();
    expect(rows[2].textContent).toContain("Skipped. It isn’t built in because HEIC isn’t confirmed free of patent claims.");
    expect(rows[3].textContent).toContain("Skipped: open to see why");
    expect(screen.getByRole("button", { name: "Convert 5 files" })).toBeTruthy();
  });

  it("offers each kind its targets and Skip last", () => {
    const on = show(ready());
    const select = screen.getByRole("combobox", { name: "What CSV tables become" }) as HTMLSelectElement;
    const options = [...select.options].map((option) => option.value);
    expect(options[options.length - 1]).toBe(SKIP);
    expect(options).not.toContain("csv");
    fireEvent.change(select, { target: { value: "xlsx" } });
    expect(on.onKind).toHaveBeenCalledWith("csv", "xlsx");
  });

  it("opens a kind to set one file on its own or open it alone", () => {
    const on = show(ready((phase) => ({ ...phase, files: { "/d/shoot/b.csv": "xlsx" } })));
    expect(screen.getByText("1 set on its own").parentElement!.textContent).toBe("CSV tables 1 set on its own");
    fireEvent.click(screen.getByRole("button", { name: "Show the 3 files" }));
    const file = screen.getByRole("combobox", { name: "What a.csv becomes" }) as HTMLSelectElement;
    expect(file.options[0].textContent).toMatch(/^Same as the others \(/);
    fireEvent.change(file, { target: { value: SKIP } });
    expect(on.onFile).toHaveBeenCalledWith("/d/shoot/a.csv", SKIP);
    expect(screen.getAllByRole("img", { name: "Set for this file" })).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "Open alone a.csv" }));
    expect(on.onOpenAlone).toHaveBeenCalledWith("/d/shoot/a.csv");
  });

  it("explains each file under Other files", () => {
    show(ready());
    fireEvent.click(screen.getByRole("button", { name: "Show the 1 file" }));
    expect(screen.getByText("No file extension")).toBeTruthy();
  });

  it("Show every file and Hide every file open and close every kind", () => {
    show(ready());
    expect(screen.queryByRole("combobox", { name: "What x.jpg becomes" })).toBeNull();
    more();
    fireEvent.click(screen.getByRole("menuitem", { name: "Show every file" }));
    expect(screen.getByRole("combobox", { name: "What x.jpg becomes" })).toBeTruthy();
    expect(screen.getByRole("combobox", { name: "What a.csv becomes" })).toBeTruthy();
    expect(screen.getByText("No file extension")).toBeTruthy();
    more();
    fireEvent.click(screen.getByRole("menuitem", { name: "Hide every file" }));
    expect(screen.queryByRole("combobox", { name: "What a.csv becomes" })).toBeNull();
  });

  it("opens a sole small kind by itself", () => {
    show(openPlan("/d/shoot", { ...PLAN, files: PLAN.files.slice(0, 3) }, {}));
    expect(screen.getByRole("combobox", { name: "What a.csv becomes" })).toBeTruthy();
  });

  it("counts only convertible files as listed when a capped folder also has skipped files", () => {
    show(openPlan("/d/shoot", { ...PLAN, truncated: 5000 }, {}));
    fireEvent.click(screen.getByRole("button", { name: /^Before you convert: .+, 1 more$/ }));
    expect(screen.getByText("Only the first 5 of 5,000 files are listed")).toBeTruthy();
  });

  it("opens a new folder's kinds afresh instead of keeping the last folder's", () => {
    const view = render(<Stage>{folderPlan(ready())}</Stage>);
    view.rerender(<Stage>{folderPlan(openPlan("/d/shoot", { ...PLAN, files: PLAN.files.slice(3, 5) }, {}))}</Stage>);
    expect(screen.getByRole("combobox", { name: "What x.jpg becomes" })).toBeTruthy();
    more();
    fireEvent.click(screen.getByRole("menuitem", { name: "Show every file" }));
    view.rerender(<Stage>{folderPlan(ready())}</Stage>);
    expect(screen.queryByRole("combobox", { name: "What x.jpg becomes" })).toBeNull();
    expect(screen.queryByText("No file extension")).toBeNull();
  });

  it("has no Inspect or Open with control", () => {
    show(ready());
    expect(screen.queryByRole("button", { name: "Inspect" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Open with/ })).toBeNull();
  });

  it("says that a folder has no files, without a table of kinds or a hint about them", () => {
    show(ready((phase) => ({ ...phase, plan: { ...phase.plan, files: [] } })));
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.queryByText(/Choose what each kind becomes/)).toBeNull();
    expect(screen.getByRole("status").textContent).toBe("Nothing to convert: this folder has no files.");
    const button = screen.getByRole("button", { name: "Convert 0 files" });
    expect(button.getAttribute("aria-description")).toBe("Nothing to convert: this folder has no files.");
    expect(button.getAttribute("aria-disabled")).toBe("true");
  });

  it("refuses to convert when every file is skipped", () => {
    const on = show(ready((phase) => ({ ...phase, kinds: { csv: SKIP, jpeg: SKIP } })));
    const button = screen.getByRole("button", { name: "Convert 0 files" });
    expect(button.getAttribute("aria-disabled")).toBe("true");
    expect(screen.getByRole("status").textContent).toBe("Nothing to convert: every file is skipped.");
    fireEvent.click(button);
    expect(on.onConvert).not.toHaveBeenCalled();
  });

  it("puts back the level of a compression with it, although a level is only sent with its compression", () => {
    const setZstdLevel = vi.fn();
    const tables = ready((phase) => ({ ...phase, kinds: { ...phase.kinds, csv: "parquet" } }));
    render(<Stage>{folderPlan(tables, handlers(), { codec: "zstd", zstdLevel: "19", setZstdLevel })}</Stage>);
    fireEvent.click(document.querySelector(".planline")!);
    fireEvent.click(screen.getByRole("button", { name: "Reset" }));
    expect(setZstdLevel).toHaveBeenCalledExactlyOnceWith(defaults().zstdLevel);
  });

  it("names the skipped files and own choices in the notice token", () => {
    show(ready((phase) => ({ ...phase, files: { "/d/shoot/b.csv": "xlsx" } })));
    expect(screen.getByRole("button", { name: /^Before you convert: .+, 1 more$/ })).toBeTruthy();
  });
});

describe("the folder plan while converting", () => {
  it("counts finished files and drops every choice", () => {
    show(running(ready(), [ok("/d/shoot/a.csv"), ok("/d/shoot/b.csv")]));
    expect(screen.getByText("Converting 2 of 5…")).toBeTruthy();
    expect(screen.queryByRole("combobox")).toBeNull();
    expect(within(region()).getAllByRole("row")[0].textContent).toContain("Result");
    expect(screen.getByText(/^2 of 3 · /)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Cancel" })).toBeTruthy();
    expect(screen.getByText("The originals are unchanged", { selector: ".bar span" })).toBeTruthy();
  });

  it("tells the files being converted from those waiting and those done", () => {
    show({ ...running(ready(), [ok("/d/shoot/a.csv")]), underway: ["/d/shoot/a.csv", "/d/shoot/b.csv"] });
    fireEvent.click(screen.getByRole("button", { name: "Show the 3 files" }));
    const row = (name: string) => within(region()).getByText(name).closest("tr")!.textContent;
    expect(row("a.csv")).toContain("a.csv.out");
    expect(row("a.csv")).not.toContain("Converting to");
    expect(row("b.csv")).toMatch(/Converting to \S+$/);
    expect(row("c.csv")).toMatch(/Waiting · \S+$/);
  });

  it("says mixed for a kind whose files go to different targets", () => {
    show(running(ready((phase) => ({ ...phase, files: { "/d/shoot/b.csv": "parquet" } })), []));
    expect(screen.getByText("0 of 3 · mixed")).toBeTruthy();
  });
});

describe("the folder plan when finished", () => {
  const all = (verified: boolean) => planItems(ready()).map((item) => ok(item.input, verified));

  it("proves the run and says every result was read back only when each was", () => {
    show(running(ready(), all(true), true));
    expect(screen.getByText("Converted 5 of 5 files")).toBeTruthy();
    const proof = document.querySelector(".bar__proof")!.textContent;
    expect(proof).toContain("5 files written");
    expect(proof).toContain("2 skipped");
    expect(proof).toContain("the originals are unchanged");
    expect(proof).toContain("every result checked by reading it back");
    expect(screen.getByText("Saved next to the originals")).toBeTruthy();
    cleanup();
    show(running(ready(), [...all(true).slice(0, 4), ok("/d/shoot/y.jpg", false)], true));
    expect(document.querySelector(".bar__proof")!.textContent).not.toContain("reading it back");
  });

  it("counts a file left out because it is already in the chosen folder as skipped, not waiting", () => {
    const inside = {
      index: 0,
      input: "/d/shoot/x.jpg",
      ok: false,
      skipped: true,
      error: { kind: "inside-output-folder", message: "", fields: { path: "/d/shoot/x.jpg", folder: "/d/shoot" } },
    };
    show(running(ready(), [...all(true).slice(0, 3), inside, ok("/d/shoot/y.jpg")], true));
    expect(screen.getByText("Converted 4 of 4 files")).toBeTruthy();
    expect(document.querySelector(".bar__proof")!.textContent).toContain("3 skipped");
    expect(document.querySelector(".bar__proof")!.textContent).not.toContain("failed");
    expect(meta()).toEqual(["Folder", "7 files", "76 B", "3 skipped"]);
    expect(within(region()).getByRole("row", { name: /^JPG pictures/ }).textContent).toContain("1 of 1 · PNG");
    more();
    fireEvent.click(screen.getByRole("menuitem", { name: "Show every file" }));
    expect(screen.getByText("Already in the folder to save in")).toBeTruthy();
    expect(screen.queryByText(/Waiting/)).toBeNull();
  });

  it("says that nothing was converted, without a check mark or a place, when every file was left out", () => {
    const inside = (input: string) => ({ index: 0, input, ok: false, skipped: true, error: { kind: "inside-output-folder", message: "", fields: {} } });
    show(running(ready(), planItems(ready()).map((item) => inside(item.input)), true));
    expect(document.querySelector(".bar__state")!.textContent).toBe("Nothing to convert: every file is skipped.");
    expect(document.querySelector(".bar__mark")).toBeNull();
    expect(document.querySelector(".bar__res")).toBeNull();
    expect(document.querySelector(".bar__proof")!.textContent).toContain("7 skipped");
  });

  it("opens a kind with a failure and offers to change and convert again or convert another", () => {
    const failing = { ...ok("/d/shoot/x.jpg"), ok: false, outputPath: undefined, error: { kind: "internal", message: "", fields: {} } };
    const on = show(running(ready(), [...all(true).slice(0, 3), failing, ok("/d/shoot/y.jpg")], true));
    expect(document.querySelector(".bar__proof")!.textContent).toContain("1 failed");
    expect(screen.getByRole("button", { name: "Hide the 2 files" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Change and convert again" }));
    expect(on.onChangeAgain).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Convert another" }));
    expect(on.onReset).toHaveBeenCalled();
  });

  it("after a stop counts the files that failed, too", () => {
    const [first, second, third, ...rest] = planItems(ready()).map(({ input }) => input);
    const failing = { ...ok(third), ok: false, outputPath: undefined, error: { kind: "internal", message: "", fields: {} } };
    show(running(ready(), [ok(first), ok(second), failing, ...rest.map(cancelled)], true));
    expect(screen.getByText("Stopped after 3 of 5 files")).toBeTruthy();
    expect([...document.querySelectorAll(".bar__proof > span")].slice(0, 3).map((part) => part.textContent)).toEqual(["2 files written", "1 failed", "2 not started"]);
  });

  it("after a stop counts the files not started and offers Convert the rest", () => {
    const items = planItems(ready());
    const on = show(
      running(ready(), [ok(items[0].input), ok(items[1].input), ok(items[2].input), cancelled(items[3].input), cancelled(items[4].input)], true),
    );
    expect(screen.getByText("Stopped after 3 of 5 files")).toBeTruthy();
    const proof = document.querySelector(".bar__proof")!.textContent;
    expect(proof).toContain("3 files written");
    expect(proof).toContain("2 not started");
    expect(proof).toContain("the originals are unchanged");
    more();
    fireEvent.click(screen.getByRole("menuitem", { name: "Show every file" }));
    expect(screen.getAllByText("Stopped")).toHaveLength(2);
    fireEvent.click(screen.getByRole("button", { name: "Convert the rest" }));
    expect(on.onConvertRest).toHaveBeenCalled();
  });
});
