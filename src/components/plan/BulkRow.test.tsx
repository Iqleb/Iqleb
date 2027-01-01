import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

import type { Lang } from "../../i18n";
import type { FolderPlan as Plan } from "../../ipc.generated";
import { LivePlan, PLAN, folderPlan, ok, ready, running } from "../../testing/folderPlan";
import { Stage } from "../../testing/stagePanels";
import { SKIP, openPlan, planItems, type PlanPhase } from "./model";

afterEach(cleanup);

const WITH_AUDIO: Plan = {
  ...PLAN,
  files: [...PLAN.files, { path: "/d/shoot/s.mp3", rel: "s.mp3", bytes: 30, format: "mp3", family: "audio" }],
};

function live(start: PlanPhase = ready(), lang: Lang = "en") {
  const announce = vi.fn();
  let phase = start;
  render(
    <Stage lang={lang} announce={announce}>
      <LivePlan start={start} seen={(next) => (phase = next)} />
    </Stage>,
  );
  return { announce, phase: () => phase };
}

const box = (name: string) => screen.getByRole("checkbox", { name }) as HTMLInputElement;
const tick = (name: string) => fireEvent.click(box(name));
const open = (name: string) => fireEvent.click(screen.getByRole("button", { name }));
const toolbar = () => screen.queryByRole("group", { name: "Selected files" });

describe("ticking files on the ready plan", () => {
  it("offers a header checkbox, one per kind and one per file, and none on skipped rows", () => {
    live();
    expect(box("Select every file")).toBeTruthy();
    expect(box("Select all CSV tables")).toBeTruthy();
    expect(box("Select all JPG pictures")).toBeTruthy();
    open("Show the 3 files");
    expect(box("Select a.csv")).toBeTruthy();
    open("Show the 1 file");
    expect(screen.queryByRole("checkbox", { name: "Select README" })).toBeNull();
    expect(screen.getAllByRole("checkbox")).toHaveLength(6);
  });

  it("reports mixed on the header and the kind when part of their files are ticked", () => {
    live();
    open("Show the 3 files");
    tick("Select a.csv");
    expect(box("Select all CSV tables").getAttribute("aria-checked")).toBe("mixed");
    expect(box("Select every file").getAttribute("aria-checked")).toBe("mixed");
    expect(box("Select all JPG pictures").getAttribute("aria-checked")).toBeNull();
    tick("Select all CSV tables");
    expect(box("Select all CSV tables").checked).toBe(true);
    expect(box("Select all CSV tables").getAttribute("aria-checked")).toBeNull();
    tick("Select every file");
    expect(box("Select every file").checked).toBe(true);
    expect(box("Select every file").getAttribute("aria-checked")).toBeNull();
  });

  it("names each kind row's header by its kind alone", () => {
    live();
    expect(screen.getByRole("rowheader", { name: "CSV tables" }).querySelector("[data-select-all]")).toBeNull();
    expect(screen.getByRole("rowheader", { name: "JPG pictures" })).toBeTruthy();
  });

  it("groups the bulk row's controls, each its own Tab stop", () => {
    live();
    tick("Select all JPG pictures");
    expect(screen.queryByRole("toolbar")).toBeNull();
    const group = screen.getByRole("group", { name: "Selected files" });
    expect([...group.querySelectorAll("select, button")].every((control) => control.getAttribute("tabindex") === null)).toBe(true);
  });

  it("shows the bulk row only while a file is ticked, counting the ticked files", () => {
    live();
    expect(toolbar()).toBeNull();
    tick("Select all JPG pictures");
    expect(toolbar()!.textContent).toContain("2 files selected");
  });

  it("says two kinds with no shared format share none", () => {
    live(openPlan("/d/shoot", WITH_AUDIO, {}));
    tick("Select all CSV tables");
    tick("Select all MP3 audio files");
    expect(screen.getByText("These kinds share no format: tick one kind to choose one")).toBeTruthy();
    expect(screen.queryByRole("combobox", { name: "Convert the selected files to" })).toBeNull();
  });

  it("sets exactly the ticked files to a shared target in the items to convert", () => {
    const { phase, announce } = live();
    open("Show the 3 files");
    open("Show the 2 files");
    tick("Select a.csv");
    tick("Select x.jpg");
    const select = screen.getByRole("combobox", { name: "Convert the selected files to" }) as HTMLSelectElement;
    expect([...select.options].map((option) => option.value)).toEqual(["", "pdf"]);
    expect(select.options[0].textContent).toBe("Convert to…");
    fireEvent.change(select, { target: { value: "pdf" } });
    const before = planItems(ready());
    const after = planItems(phase());
    expect(after.filter((item, index) => item.to !== before[index].to)).toEqual([
      { input: "/d/shoot/a.csv", to: "pdf" },
      { input: "/d/shoot/x.jpg", to: "pdf" },
    ]);
    expect(announce.mock.calls.filter(([text]) => text === "2 files set to PDF")).toHaveLength(1);
  });

  it("Skip and Follow their kind change exactly the ticked files", () => {
    const { phase, announce } = live(ready((p) => ({ ...p, files: { "/d/shoot/b.csv": "xlsx", "/d/shoot/c.csv": "json" } })));
    open("Show the 3 files");
    tick("Select a.csv");
    tick("Select b.csv");
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    expect(phase().files).toEqual({ "/d/shoot/a.csv": SKIP, "/d/shoot/b.csv": SKIP, "/d/shoot/c.csv": "json" });
    const follow = screen.getByRole("button", { name: "Follow their kind" });
    expect(follow.getAttribute("aria-description")).toBe("Remove the exception: these files follow the choice for their kind again");
    fireEvent.click(follow);
    expect(phase().files).toEqual({ "/d/shoot/c.csv": "json" });
    expect(announce.mock.calls.filter(([text]) => text === "2 files skipped")).toHaveLength(1);
    expect(announce.mock.calls.filter(([text]) => text === "2 files follow their kind again")).toHaveLength(1);
  });

  it("Clear selection unticks every file and returns focus to the header checkbox", () => {
    live();
    tick("Select all CSV tables");
    tick("Select all JPG pictures");
    fireEvent.click(screen.getByRole("button", { name: "Clear selection" }));
    expect(screen.getAllByRole("checkbox").some((check) => (check as HTMLInputElement).checked)).toBe(false);
    expect(toolbar()).toBeNull();
    expect(document.activeElement).toBe(box("Select every file"));
  });

  it("announces one file in the singular, and in Arabic with the Arabic plural", () => {
    const en = live();
    open("Show the 3 files");
    tick("Select a.csv");
    fireEvent.click(screen.getByRole("button", { name: "Skip" }));
    expect(en.announce.mock.calls.filter(([text]) => text === "1 file skipped")).toHaveLength(1);
    cleanup();
    const ar = live(ready(), "ar");
    fireEvent.click(screen.getByRole("checkbox", { name: "تحديد كل الملفات" }));
    fireEvent.click(screen.getByRole("button", { name: "تخطٍّ" }));
    expect(ar.announce.mock.calls.filter(([text]) => text === "تُخطّيت 5 ملفات")).toHaveLength(1);
    fireEvent.click(screen.getByRole("button", { name: "اتباع نوعها" }));
    expect(ar.announce.mock.calls.filter(([text]) => text === "5 ملفات تتبع نوعها مجددًا")).toHaveLength(1);
  });

  it("says in the caption that several files can be ticked", () => {
    live();
    expect(screen.getByText("Choose what each kind becomes; open a kind to set a single file, or tick several to set them together")).toBeTruthy();
  });
});

describe("no ticking once the plan runs", () => {
  const items = planItems(ready());
  it.each([
    ["running", running(ready(), [ok(items[0].input)])],
    ["done", running(ready(), items.map((item) => ok(item.input)), true)],
    ["stopped", running(ready(), [ok(items[0].input), { ...ok(items[1].input), ok: false, error: { kind: "cancelled", message: "", fields: {} } }], true)],
  ] as const)("renders no checkbox and no bulk row: %s", (_face, phase) => {
    render(<Stage>{folderPlan(phase)}</Stage>);
    fireEvent.click(screen.getByRole("button", { name: "More" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Show every file" }));
    expect(screen.queryAllByRole("checkbox")).toHaveLength(0);
    expect(toolbar()).toBeNull();
  });
});
