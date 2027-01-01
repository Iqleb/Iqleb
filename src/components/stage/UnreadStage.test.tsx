import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

let answer: () => Promise<unknown> = () => Promise.resolve(null);

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => answer() }));

import { errorBody, errorTitle, makeTranslator, type Lang } from "../../i18n";
import type { AppError } from "../../ipc.generated";
import { NO_DIALECT, type Dialect } from "../../state";
import { InspectShell } from "../../testing/inspectShell";
import { inspector, openAllSettings, settingRows } from "../../testing/settingsTab";
import { PHASES, SOURCE, filePanel } from "../../testing/stagePanels";
import { UnreadStage } from "./UnreadStage";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  answer = () => Promise.resolve(null);
});

const t = makeTranslator("en");

type Over = Partial<Parameters<typeof UnreadStage>[0]> & { path?: string; lang?: Lang };

function stage({ path = "/x/a.csv", lang = "en", ...over }: Over = {}) {
  const phase = { name: "unread" as const, path, sheet: null };
  return (
    <InspectShell phase={over.rereading ? { name: "inspecting", path } : phase} lang={lang}>
      <UnreadStage
        phase={phase}
        rereading={false}
        target="parquet"
        dialect={NO_DIALECT}
        applyDialect={vi.fn()}
        columnTypesDefault="guessed"
        onReset={vi.fn()}
        error={null}
        {...over}
      />
    </InspectShell>
  );
}

const failure = (kind: AppError["kind"], fields: Record<string, string> = {}): AppError => ({ kind, message: "m", fields });
const narrow = () =>
  vi.stubGlobal("matchMedia", (query: string) => ({
    matches: query === "(max-width: 560px)",
    addEventListener: () => {},
    removeEventListener: () => {},
  }));
const ready = <InspectShell phase={PHASES.ready}>{filePanel(PHASES.ready, {}, { textOptionsOpen: true })}</InspectShell>;
const rowIds = () => settingRows().map((row) => row.dataset.setting);
const field = (name: "delimiter" | "quote" | "escape" | "comment" | "fixedWidths") => screen.getByLabelText(t(name));
const invalid = (name: Parameters<typeof field>[0]) => field(name).getAttribute("aria-invalid");

describe("the stage of an unread file", () => {
  it("names the file and says the failure on the failed face", () => {
    const error = failure("duplicate-column", { path: "/x/a.csv", name: "id" });
    render(stage({ error }));
    expect(screen.getByRole("heading", { level: 2, name: "a.csv" })).toBeTruthy();
    const bar = screen.getByRole("group", { name: t("barLabel") });
    expect(bar.getAttribute("data-face")).toBe("failed");
    expect(within(bar).getByRole("alert").textContent).toBe(errorTitle(t, error.kind, error.fields) + errorBody(t, error));
    expect(screen.getByRole("region", { name: t("stageFailedLabel", { name: "a.csv" }) })).toBeTruthy();
    expect(screen.queryByRole("button", { name: t("convert") })).toBeNull();
  });

  it("keeps the failure while the file is unread and says nothing about an output nobody asked for", () => {
    render(stage({ error: failure("duplicate-column", { name: "id" }) }));
    expect(screen.queryByRole("button", { name: t("dismiss") })).toBeNull();
    expect(document.body.textContent).not.toContain(t("nothingWritten"));
  });

  it("asks for the layout of a fixed-width file until it has one", () => {
    const view = render(stage({ path: "/x/a.fwf" }));
    const line = () => document.querySelector(".bar .bar__note")?.textContent;
    expect(line()).toBe(t("unreadLayout", { field: t("fixedWidths"), place: t("inspect") }));
    view.rerender(stage({ path: "/x/a.fwf", error: failure("invalid-fixed-widths", { reason: "zero" }) }));
    expect(line()).toBeUndefined();
    view.rerender(stage({ path: "/x/a.csv" }));
    expect(document.querySelector(".bar")).toBeNull();
  });

  it("shows a refused Open with until Dismiss or the next read, and then the reason the file is unread", async () => {
    const error = failure("duplicate-column", { name: "id" });
    const refusal = failure("no-application");
    const title = () => screen.getByRole("alert").querySelector("strong")!.textContent;
    const open = async () => {
      fireEvent.click(screen.getByRole("button", { name: t("openWith") }));
      fireEvent.click(screen.getByRole("menuitem", { name: t("openWithDefault") }));
      await waitFor(() => expect(title()).toBe(errorTitle(t, refusal.kind, refusal.fields)));
      expect(document.body.textContent).not.toContain(t("nothingWritten"));
    };
    answer = () => Promise.reject(refusal);
    const view = render(stage({ error }));
    await open();
    fireEvent.click(screen.getByRole("button", { name: t("dismiss") }));
    expect(title()).toBe(errorTitle(t, error.kind, error.fields));
    await open();
    view.rerender(stage({ error: { ...error } }));
    expect(title()).toBe(errorTitle(t, error.kind, error.fields));
  });

  it.each([
    ["/x/a.csv", true],
    ["/x/a.fwf", false],
    ["/x/a.dat", false],
  ])("offers Open with for %s: %s, because the host has not read a file without its layout", (path, offered) => {
    render(stage({ path, error: failure("invalid-fixed-widths", { reason: "zero" }) }));
    expect(screen.queryByRole("button", { name: t("openWith") }) !== null).toBe(offered);
  });

  it("reads the file again from Try again only when a second read could succeed", () => {
    const applyDialect = vi.fn();
    const dialect = { ...NO_DIALECT, quote: "'" };
    const view = render(stage({ error: failure("read-failed"), dialect, applyDialect }));
    fireEvent.click(screen.getByRole("button", { name: t("tryAgain") }));
    expect(applyDialect).toHaveBeenCalledWith(dialect);
    view.rerender(stage({ error: failure("duplicate-column", { name: "id" }) }));
    expect(screen.queryByRole("button", { name: t("tryAgain") })).toBeNull();
  });

  it("says the file is being read during a re-read and keeps the options", () => {
    const view = render(stage({ error: failure("duplicate-column", { name: "id" }) }));
    const encoding = screen.getByLabelText(t("inputEncoding"));
    view.rerender(stage({ rereading: true }));
    expect(document.querySelector('.bar [role="status"]')!.textContent).toBe(t("reading", { name: "a.csv" }));
    expect(screen.getByLabelText(t("inputEncoding"))).toBe(encoding);
  });

  it("moves focus from Try again to the line that says the file is being read", () => {
    const view = render(stage({ error: failure("read-failed") }));
    screen.getByRole("button", { name: t("tryAgain") }).focus();
    fireEvent.keyDown(document.activeElement!, { key: "Enter" });
    view.rerender(stage({ rereading: true }));
    expect(document.activeElement).toBe(document.querySelector('.bar [role="status"]'));
  });
});

describe("Inspect for an unread file", () => {
  it("opens on the Input group with the Settings tab alone and leaves focus where it was", () => {
    render(stage());
    const panel = inspector()!;
    expect(within(panel).getAllByRole("tab").map((tab) => tab.textContent)).toEqual([t("settings")]);
    expect(within(panel).getByRole("group", { name: t("groupInput") })).toBeTruthy();
    expect(panel.contains(document.activeElement)).toBe(false);
    expect(panel.querySelector(".inspect__caption")!.firstElementChild!.textContent).toBe("CSV");
  });

  it.each([
    ["/x/a.csv", ["encoding", "separator", "quote", "escape", "comment", "firstLine", "columnTypes"]],
    ["/x/a.txt", ["encoding", "fixedWidths", "separator", "quote", "escape", "comment", "firstLine", "columnTypes"]],
    ["/x/a.fwf", ["encoding", "fixedWidths", "firstLine"]],
    ["/x/a.dat", ["encoding", "fixedWidths", "firstLine"]],
    ["/x/a.srt", ["encoding"]],
  ])("draws every text option of %s and counts them", (path, ids) => {
    render(stage({ path }));
    expect(rowIds()).toEqual(ids);
    expect(inspector()!.querySelector(".inspect__caption")!.textContent).toContain(t("inspectSettingCount", { count: ids.length }));
  });

  it("stays closed once closed, and opens again for another file", () => {
    const view = render(stage());
    fireEvent.click(screen.getByRole("button", { name: t("inspectClose") }));
    view.rerender(stage({ error: failure("duplicate-column", { name: "id" }) }));
    expect(inspector()).toBeNull();
    view.rerender(stage({ path: "/x/b.csv" }));
    expect(inspector()).toBeTruthy();
  });

  it("leaves the failure in view in a narrow window and opens on every option when asked", () => {
    narrow();
    render(stage({ error: failure("duplicate-column", { name: "id" }) }));
    expect(inspector()).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
    expect(rowIds()).toContain("quote");
    cleanup();
    render(stage({ path: "/x/a.fwf" }));
    expect(rowIds()).toContain("fixedWidths");
  });

  it("resets the options set by hand and keeps the default column types", () => {
    const applyDialect = vi.fn();
    const dialect: Dialect = { ...NO_DIALECT, delimiter: ";", noHeader: true, allStrings: true };
    render(stage({ dialect, applyDialect, columnTypesDefault: "text" }));
    expect(settingRows().filter((row) => row.dataset.set !== undefined).map((row) => row.dataset.setting)).toEqual(["separator", "firstLine"]);
    fireEvent.click(screen.getByRole("button", { name: t("inspectResetAll") }));
    expect(applyDialect).toHaveBeenCalledWith({ ...NO_DIALECT, allStrings: true });
  });
});

describe("what an unread file says about its options", () => {
  const said = (id: string) =>
    screen.getByLabelText(t(id as Parameters<typeof t>[0])).getAttribute("aria-describedby")!.split(" ").map((part) => document.getElementById(part)?.textContent).join(" ");

  it("does not send the reader to a table that is not there", () => {
    render(stage());
    expect(said("settingColumnTypes")).toContain(t("whyColumnTypesUnread"));
    expect(said("settingColumnTypes")).not.toContain(t("whyColumnTypes"));
    cleanup();
    render(ready);
    openAllSettings();
    expect(said("settingColumnTypes")).toContain(t("whyColumnTypes"));
  });

  it("does not offer an empty layout where the file needs one", () => {
    render(stage({ path: "/x/a.fwf" }));
    expect(said("fixedWidths")).toContain(t("fixedWidthsHintOnly"));
    expect(said("fixedWidths")).not.toContain(t("fixedWidthsHint"));
    cleanup();
    render(stage({ path: "/x/a.txt" }));
    expect(said("fixedWidths")).toContain(t("fixedWidthsHint"));
  });
});

describe("the change between a ready and an unread file", () => {
  it("shows the options of the unread file with focus still on the refused one", () => {
    const view = render(ready);
    screen.getByLabelText(t("delimiter")).focus();
    view.rerender(stage({ path: SOURCE, error: failure("invalid-delimiter", { option: "delimiter", given: "ab" }) }));
    expect(rowIds()).toContain("quote");
    expect(invalid("delimiter")).toBe("true");
    expect(document.activeElement).toBe(field("delimiter"));
  });

  it.each([
    ["ready", "unread", <InspectShell phase={PHASES.ready}>{filePanel(PHASES.ready)}</InspectShell>, stage({ path: SOURCE })],
    ["unread", "ready", stage({ path: SOURCE }), ready],
  ])("leaves focus alone when the %s file becomes %s while Inspect is open", (_from, _to, before, after) => {
    const view = render(before);
    const button = screen.getByRole("button", { name: t("inspect") });
    if (button.getAttribute("aria-pressed") === "true") fireEvent.click(button);
    fireEvent.click(button);
    const outside = screen.getByRole("button", { name: t("help") });
    outside.focus();
    view.rerender(after);
    expect(inspector()).toBeTruthy();
    expect(document.activeElement).toBe(outside);
  });

  it("opens Inspect on the Input group of the ready file once it is read", () => {
    const view = render(stage({ path: SOURCE }));
    view.rerender(ready);
    expect(within(inspector()!).getByRole("group", { name: t("groupInput") })).toBeTruthy();
    expect(within(inspector()!).getAllByRole("tab")).toHaveLength(3);
  });
});

describe("focus on a text option while the file becomes readable or unreadable", () => {
  const unread = stage({ path: SOURCE, error: failure("duplicate-column", { name: "id" }) });

  it("stays on the option", () => {
    const view = render(unread);
    field("delimiter").focus();
    view.rerender(ready);
    expect(screen.getByRole("button", { name: t("convert") })).toBeTruthy();
    expect(document.activeElement).toBe(field("delimiter"));
    view.rerender(unread);
    expect(screen.queryByRole("button", { name: t("convert") })).toBeNull();
    expect(document.activeElement).toBe(field("delimiter"));
  });

  it("goes to the Inspect button where Inspect closes in a narrow window", () => {
    narrow();
    const view = render(ready);
    field("delimiter").focus();
    view.rerender(unread);
    expect(inspector()).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("inspect") }));
  });

  it("goes to Convert when the option is not offered for the readable file", () => {
    const view = render(unread);
    field("delimiter").focus();
    view.rerender(<InspectShell phase={PHASES.ready}>{filePanel({ ...PHASES.ready, info: { ...PHASES.ready.info, format: "parquet" } })}</InspectShell>);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("convert") }));
  });
});

describe("a rejected text option of an unread file", () => {
  it("marks the delimiter and describes it with the text of the failure", () => {
    render(stage({ error: failure("invalid-delimiter", { option: "delimiter", given: "ab" }) }));
    expect(invalid("delimiter")).toBe("true");
    const alert = screen.getByRole("alert");
    expect(alert.id).not.toBe("");
    expect(field("delimiter").getAttribute("aria-describedby")!.split(" ")).toContain(alert.id);
    expect(invalid("quote")).toBeNull();
  });

  it("does not describe the delimiter with the refusal of Open with", async () => {
    answer = () => Promise.reject(failure("no-application"));
    render(stage({ error: failure("invalid-delimiter", { option: "delimiter", given: "ab" }) }));
    fireEvent.click(screen.getByRole("button", { name: t("openWith") }));
    fireEvent.click(screen.getByRole("menuitem", { name: t("openWithDefault") }));
    await screen.findByRole("button", { name: t("dismiss") });
    expect(invalid("delimiter")).toBe("true");
    expect(field("delimiter").getAttribute("aria-describedby")?.split(" ") ?? []).not.toContain(screen.getByRole("alert").id);
  });

  it.each(["quote", "escape", "comment"] as const)("marks the %s field from an invalid-dialect-marker error", (option) => {
    render(stage({ error: failure("invalid-dialect-marker", { option, given: "ab" }) }));
    expect(invalid(option)).toBe("true");
    expect(invalid("delimiter")).toBeNull();
  });

  it("marks the layout of a fixed-width file", () => {
    render(stage({ path: "/x/a.fwf", error: failure("invalid-fixed-widths", { reason: "zero" }) }));
    expect(invalid("fixedWidths")).toBe("true");
  });

  it.each([
    ["a marker error naming an unknown option", failure("invalid-dialect-marker", { option: "bogus", given: "ab" })],
    ["an unrelated error", failure("io")],
    ["no error", null],
  ])("marks nothing for %s", (_, error) => {
    render(stage({ error }));
    for (const name of ["delimiter", "quote", "escape", "comment"] as const) expect(invalid(name)).toBeNull();
  });
});
