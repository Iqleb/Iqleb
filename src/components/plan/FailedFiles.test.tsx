import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(() => Promise.resolve(null)) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_CHOOSE_OUTPUT_FOLDER, type BatchFileOutcome, type FolderPlan as Plan } from "../../ipc.generated";
import { errorBody, makeTranslator } from "../../i18n";
import { LivePlan, PLAN, cancelled, folderPlan, handlers, ok, ready, running } from "../../testing/folderPlan";
import { Stage } from "../../testing/stagePanels";
import { FILES_SHOWN, openPlan, planItems, type PlanPhase } from "./model";

afterEach(cleanup);

const COMIC: Plan = {
  ...PLAN,
  files: [...PLAN.files, { path: "/d/shoot/strip.cbz", rel: "strip.cbz", bytes: 40, format: "cbz", family: "archive" }],
};

const failing = (input: string, kind: string): BatchFileOutcome => ({
  index: 0,
  input,
  ok: false,
  error: { kind, message: "The disk stopped answering.", fields: {} },
});

function finished(outcomes: Record<string, BatchFileOutcome>, plan = COMIC, change: (phase: PlanPhase) => PlanPhase = (phase) => phase) {
  const phase = change(openPlan("/d/shoot", plan, {}));
  return running(phase, planItems(phase).map((item) => outcomes[item.input] ?? ok(item.input)), true);
}

const THREE = {
  "/d/shoot/a.csv": failing("/d/shoot/a.csv", "io"),
  "/d/shoot/x.jpg": failing("/d/shoot/x.jpg", "invalid-data"),
  "/d/shoot/strip.cbz": failing("/d/shoot/strip.cbz", "invalid-data"),
};

const table = () => screen.getByRole("table", { name: "3 files failed" });
const rowOf = (rel: string) => within(table()).getByRole("row", { name: new RegExp(rel.replace(".", "\\.")) });

describe("the failed files of a finished plan", () => {
  it("lists each failed file with its target, its problem in two tones and the fix that applies", () => {
    render(<Stage>{folderPlan(finished(THREE))}</Stage>);
    expect(screen.getByRole("heading", { level: 3, name: "3 files failed" })).toBeTruthy();
    const csv = rowOf("a.csv");
    expect(within(csv).getByRole("button").textContent).toBe("Try again");
    expect(within(rowOf("x.jpg")).getByRole("button").textContent).toBe("Choose another format");
    const comic = rowOf("strip.cbz");
    expect(within(comic).getByRole("button").textContent).toBe("Open alone");
    expect(comic.textContent).toContain("PDF");
    const problem = csv.querySelector(".plan__problem")!;
    expect(problem.children).toHaveLength(2);
    expect(problem.querySelector(".plan__why")!.textContent).not.toBe("");
    expect(document.activeElement).toBe(within(csv).getByRole("button"));
  });

  it.each([
    ["leaves the focus in a panel, the search or the terminal", "aside", (field: HTMLElement) => expect(document.activeElement).toBe(field)],
    ["takes the focus from the stage", "div.stage", (field: HTMLElement) => expect(document.activeElement).not.toBe(field)],
  ])("%s", (_, place, holds) => {
    const [tag, name = ""] = place.split(".");
    const outside = document.body.appendChild(document.createElement(tag));
    outside.className = name;
    const field = outside.appendChild(document.createElement("input"));
    field.focus();
    render(<Stage>{folderPlan(finished(THREE))}</Stage>);
    holds(field);
    outside.remove();
  });

  it("offers to try again, not another format, after an unexpected fault", () => {
    const on = handlers();
    const crashed = { ...failing("/d/shoot/a.csv", "internal"), error: { kind: "internal", message: "task 12 panicked", fields: { detail: "task 12 panicked" } } };
    render(<Stage>{folderPlan(finished({ "/d/shoot/a.csv": crashed }), on)}</Stage>);
    const row = within(screen.getByRole("table", { name: "1 file failed" })).getByRole("row", { name: /a\.csv/ });
    expect(row.textContent).not.toContain("panicked");
    expect(within(row).getByRole("button").textContent).toBe("Try again");
    fireEvent.click(within(row).getByRole("button"));
    expect(on.onRetry).toHaveBeenCalledWith(["/d/shoot/a.csv"]);
  });

  it("explains a failed file with the translated sentence, never the engine's own", () => {
    const error = { kind: "write-failed", message: "Failed while writing 'a.csv': disk full", fields: { path: "a.csv", detail: "disk full", detailTag: "foreign" } };
    render(<Stage lang="ar">{folderPlan(finished({ "/d/shoot/a.csv": { ...failing("/d/shoot/a.csv", "write-failed"), error } }))}</Stage>);
    expect([...document.querySelectorAll(".plan__why")].map((why) => why.textContent)).toEqual([errorBody(makeTranslator("ar"), error)]);
    expect(document.body.textContent).not.toContain(error.message);
  });

  it.each([
    ["Settings for this folder", "/d/shoot"],
    ["Settings for these files", null],
  ])("sends to %s for another encoding", (place, root) => {
    const fields = { path: "a.csv", expected: "UTF-8 text", expectedTag: "name", detail: "x", detailTag: "not-utf8-delimited", byte: "0xE9", line: "2" };
    const unread = { ...failing("/d/shoot/a.csv", "invalid-data"), error: { kind: "invalid-data", message: "", fields } };
    render(<Stage>{folderPlan({ ...finished({ "/d/shoot/a.csv": unread }), root })}</Stage>);
    expect(document.querySelector(".plan__why")!.textContent).toContain(`Windows-1254 under Text encoding in ${place};`);
  });

  it("adds the folder to failed files that share a name, on screen and in the name of their button", () => {
    const files = ["one", "two"].map((folder) => ({ ...PLAN.files[0], path: `/d/${folder}/a.csv`, rel: "a.csv" }));
    render(<Stage>{folderPlan(running(openPlan(null, { files }, {}), files.map((file) => failing(file.path, "io")), true))}</Stage>);
    const list = within(screen.getByRole("table", { name: "2 files failed" }));
    expect(list.getAllByRole("rowheader").map((head) => [...head.querySelectorAll("[dir=ltr]")].map((part) => part.textContent))).toEqual([["a.csv", "one"], ["a.csv", "two"]]);
    expect(list.getAllByRole("button").map((button) => button === list.getByRole("button", { name: /^Try again a\.csv one$/ }))).toEqual([true, false]);
  });

  it("offers another format only for a file whose row can be shown", () => {
    const files = Array.from({ length: FILES_SHOWN + 1 }, (_, index) => ({ ...PLAN.files[3], path: `/d/shoot/${index}.jpg`, rel: `${index}.jpg` }));
    const [first, last] = [files[0], files[FILES_SHOWN]].map((file) => file.path);
    render(<Stage>{folderPlan(finished({ [first]: failing(first, "invalid-data"), [last]: failing(last, "invalid-data") }, { ...PLAN, files }))}</Stage>);
    expect(within(screen.getByRole("table", { name: "2 files failed" })).getAllByRole("button").map((button) => button.textContent)).toEqual(["Choose another format", "Open alone"]);
  });

  it("names what another try waits for while another conversion runs, and leaves the other fixes usable", () => {
    const on = handlers();
    render(<Stage>{folderPlan(finished(THREE), on, { waitFor: "Wait for b.csv to finish" })}</Stage>);
    for (const button of [within(rowOf("a.csv")).getByRole("button"), screen.getByRole("button", { name: "Try the failed files again" })]) {
      expect(button.getAttribute("aria-disabled")).toBe("true");
      expect(button.getAttribute("aria-description")).toBe("Wait for b.csv to finish");
      fireEvent.click(button);
    }
    expect(on.onRetry).not.toHaveBeenCalled();
    fireEvent.click(within(rowOf("strip.cbz")).getByRole("button"));
    expect(on.onOpenAlone).toHaveBeenCalledOnce();
  });

  it("opens the kind that failed again when another run with the same kind is shown", () => {
    const run = () => finished({ "/d/shoot/x.jpg": THREE["/d/shoot/x.jpg"] }, { ...PLAN });
    const view = render(<Stage>{folderPlan(run())}</Stage>);
    view.rerender(<Stage>{folderPlan(run())}</Stage>);
    expect(screen.getAllByRole("button", { name: /^Hide the/ })).toHaveLength(1);
  });

  it("focuses the first fix only after every kind that failed is open", () => {
    const { rerender } = render(<Stage>{folderPlan(running(ready(), []))}</Stage>);
    const openAtFocus: number[] = [];
    const seen = () => openAtFocus.push(screen.queryAllByRole("button", { name: /^Hide the/ }).length);
    document.addEventListener("focusin", seen, { once: true });
    rerender(<Stage>{folderPlan(finished({ "/d/shoot/a.csv": THREE["/d/shoot/a.csv"], "/d/shoot/x.jpg": THREE["/d/shoot/x.jpg"] }, PLAN))}</Stage>);
    document.removeEventListener("focusin", seen);
    expect(openAtFocus).toEqual([2]);
  });

  it("Try again retries that file alone and Open alone opens it as its own conversion", () => {
    const on = handlers();
    render(<Stage>{folderPlan(finished(THREE), on)}</Stage>);
    fireEvent.click(within(rowOf("a.csv")).getByRole("button"));
    expect(on.onRetry).toHaveBeenCalledWith(["/d/shoot/a.csv"]);
    fireEvent.click(within(rowOf("strip.cbz")).getByRole("button"));
    expect(on.onOpenAlone).toHaveBeenCalledWith("/d/shoot/strip.cbz");
  });

  it("Choose another format returns to ready with the kind open, the file's select focused and every other choice kept", () => {
    let phase: PlanPhase | null = null;
    const start = finished(
      { "/d/shoot/x.jpg": failing("/d/shoot/x.jpg", "invalid-data") },
      PLAN,
      (p) => ({ ...p, kinds: { ...p.kinds, csv: "xlsx" }, files: { "/d/shoot/b.csv": "json" } }),
    );
    render(
      <Stage>
        <LivePlan start={start} seen={(next) => (phase = next)} />
      </Stage>,
    );
    fireEvent.click(screen.getByRole("button", { name: "Choose another format x.jpg" }));
    expect(phase!).toMatchObject({ started: false, kinds: { csv: "xlsx" }, files: { "/d/shoot/b.csv": "json" } });
    const select = screen.getByRole("combobox", { name: "What x.jpg becomes" });
    expect(document.activeElement).toBe(select);
    expect(screen.queryByRole("table", { name: /failed/ })).toBeNull();
  });

  it("the bar warns, counts the failures and offers to try the failed files again", () => {
    const on = handlers();
    render(<Stage>{folderPlan(finished({ "/d/shoot/x.jpg": failing("/d/shoot/x.jpg", "io") }, PLAN), on)}</Stage>);
    expect(screen.getByText("Converted 4 of 5 files")).toBeTruthy();
    expect(document.querySelector(".bar__mark.icon--warning")).not.toBeNull();
    expect([...document.querySelectorAll(".bar__proof span")].map((part) => part.textContent)).toContain("1 failed");
    expect(screen.getByText("1 of 2 converted, 1 failed")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Try the failed files again" }));
    expect(on.onRetry).toHaveBeenCalledWith();
    fireEvent.click(screen.getByRole("button", { name: "Convert another" }));
    expect(on.onReset).toHaveBeenCalled();
  });

  it("does not count a cancelled file as failed", () => {
    render(
      <Stage>
        {folderPlan(finished({ "/d/shoot/x.jpg": failing("/d/shoot/x.jpg", "io"), "/d/shoot/y.jpg": cancelled("/d/shoot/y.jpg") }, PLAN))}
      </Stage>,
    );
    expect(screen.getByRole("heading", { level: 3, name: "1 file failed" })).toBeTruthy();
    expect(within(screen.getByRole("table", { name: "1 file failed" })).queryByText("y.jpg")).toBeNull();
  });

  it("come before the kinds, for the eye, the keyboard and a screen reader, and leave them in place when nothing failed", () => {
    const parts = () => [...document.querySelectorAll(".filestage > :is(.plan__failed, .plan__table)")].map((part) => part.className);
    render(<Stage>{folderPlan(finished(THREE))}</Stage>);
    expect(parts()).toEqual(["plan__failed", "plan__table"]);
    cleanup();
    render(<Stage>{folderPlan(finished({}))}</Stage>);
    expect(parts()).toEqual(["plan__table"]);
  });

  it("shows no failed files on a run without failures", () => {
    render(<Stage>{folderPlan(running(ready(), planItems(ready()).map((item) => ok(item.input)), true))}</Stage>);
    expect(screen.queryByRole("table", { name: /failed/ })).toBeNull();
  });
});

describe("an output folder refusal", () => {
  it("shows the bar's failed face with Choose a folder and no failed files table", async () => {
    const error = { kind: "output-folder-missing", message: "", fields: { path: "/gone" } };
    render(<Stage>{folderPlan(ready(), handlers(), { error })}</Stage>);
    expect(document.querySelector('.bar[data-face="failed"]')).not.toBeNull();
    expect(screen.queryByRole("table", { name: /failed/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /^Convert 5 files/ })).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Choose a folder…" }));
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_CHOOSE_OUTPUT_FOLDER));
  });
  it("says beside the button that no folder could be chosen, and keeps the refusal on screen", async () => {
    mocks.invoke.mockRejectedValueOnce({ kind: "internal", message: "task 3 panicked", fields: { detail: "task 3 panicked" } });
    const on = handlers();
    const error = { kind: "output-folder-missing", message: "", fields: { path: "/gone" } };
    render(<Stage>{folderPlan(ready(), on, { error })}</Stage>);
    fireEvent.click(screen.getByRole("button", { name: "Choose a folder…" }));
    const face = document.querySelector<HTMLElement>('.bar[data-face="failed"]')!;
    await waitFor(() => expect(within(face).getByRole("status").textContent).toMatch(/^The folder couldn’t be chosen, so nothing changed\. Try again;/));
    expect(within(face).getByRole("alert").textContent).toContain("The folder to save in is gone");
    expect(on.onError).not.toHaveBeenCalled();
  });

  it("still shows the failed face when a retry after a finished run is refused", () => {
    const error = { kind: "output-folder-missing", message: "", fields: { path: "/gone" } };
    render(<Stage>{folderPlan(finished({ "/d/shoot/x.jpg": failing("/d/shoot/x.jpg", "io") }), handlers(), { error })}</Stage>);
    expect(document.querySelector('.bar[data-face="failed"]')).not.toBeNull();
    expect(screen.getByRole("button", { name: "Choose a folder…" })).toBeTruthy();
  });
});
