import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));

import { makeTranslator } from "../i18n";
import type { RunRow } from "../sessions/runRows";
import type { Phase } from "../state";
import { InspectShell } from "../testing/inspectShell";
import { PHASES, filePanel } from "../testing/stagePanels";
import { settingsControl } from "../testing/settingsControl";

const t = makeTranslator("en");
const showModal = HTMLDialogElement.prototype.showModal;
const frame = window.innerWidth;

beforeAll(() => {
  HTMLDialogElement.prototype.showModal = function open(this: HTMLDialogElement) {
    this.setAttribute("open", "");
  };
});

afterAll(() => {
  HTMLDialogElement.prototype.showModal = showModal;
  window.innerWidth = frame;
});

afterEach(cleanup);

const run = (id: string, selected: boolean): RunRow => ({
  id,
  name: `${id}.csv`,
  to: "parquet",
  status: "waiting",
  failures: false,
  at: 0,
  selected,
  conversionId: id,
  entry: null,
});
const rows = [run("orders", true), run("clients", false)];

function shell(over: Partial<Parameters<typeof InspectShell>[0]> = {}, phase: Phase = PHASES.ready) {
  const fileOpen = phase.name === "ready" || phase.name === "converting" || phase.name === "done";
  return (
    <InspectShell phase={phase} {...over}>
      {fileOpen && filePanel(phase)}
    </InspectShell>
  );
}

const inspect = () => screen.getByRole("button", { name: t("inspect") });
const panel = (name: string) => screen.queryByRole("complementary", { name });
const inspector = () => panel(t("inspector"));
const runList = () => screen.queryByRole("navigation", { name: t("conversions") });
const planLine = () => document.querySelector("button.planline");
const ctrlK = () => fireEvent.keyDown(window, { key: "k", code: "KeyK", ctrlKey: true });
const commands = () =>
  within(within(screen.getByRole("listbox")).getByRole("group", { name: t("paletteCommands") }))
    .getAllByRole("option")
    .map((option) => option.querySelector("bdi")!.textContent);
const choose = (label: string) =>
  fireEvent.click(within(screen.getByRole("listbox")).getAllByRole("option").find((option) => option.querySelector("bdi")!.textContent === label)!);

describe("Inspect and the end panel", () => {
  it("opening Settings closes Inspect, and opening Inspect closes Settings", () => {
    render(shell());
    fireEvent.click(inspect());
    expect(inspector()).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: t("settings") }));
    expect(inspector()).toBeNull();
    expect(panel(t("settings"))).toBeTruthy();
    expect(inspect().getAttribute("aria-pressed")).toBe("false");
    fireEvent.click(inspect());
    expect(panel(t("settings"))).toBeNull();
    expect(inspector()).toBeTruthy();
    expect(document.querySelectorAll("aside.endpanel")).toHaveLength(1);
  });

  it("opening Help or About closes Inspect", () => {
    render(shell());
    fireEvent.click(inspect());
    fireEvent.click(screen.getByRole("button", { name: t("help") }));
    expect(inspector()).toBeNull();
    expect(panel(t("helpTitle"))).toBeTruthy();
    fireEvent.click(inspect());
    expect(panel(t("helpTitle"))).toBeNull();
    ctrlK();
    choose(t("aboutTitle"));
    expect(inspector()).toBeNull();
    expect(screen.getByRole("heading", { level: 2, name: t("aboutTitle") })).toBeTruthy();
    expect(document.querySelectorAll("aside.endpanel")).toHaveLength(1);
  });
});

describe("what Inspect takes off the window", () => {
  const runs = { rows, openId: "open", now: 0, open: true, onToggle: vi.fn(), onSelect: vi.fn(), onClear: vi.fn() };

  afterEach(() => vi.clearAllMocks());

  it("draws neither the run list nor the plan line while it is open, and both again once closed", () => {
    render(shell({ runs }));
    expect(runList()).toBeTruthy();
    expect(planLine()).toBeTruthy();
    fireEvent.click(inspect());
    expect(runList()).toBeNull();
    expect(planLine()).toBeNull();
    expect(screen.queryAllByRole("separator").map((handle) => handle.getAttribute("aria-label"))).not.toContain(t("widthList"));
    fireEvent.click(inspect());
    expect(runList()).toBeTruthy();
    expect(planLine()).toBeTruthy();
  });

  it("gives way to the run list when the list is asked for", () => {
    render(shell({ runs }));
    fireEvent.click(inspect());
    const toggle = document.querySelector<HTMLElement>('[data-action="toggleConversions"]')!;
    expect(toggle.getAttribute("aria-pressed") ?? toggle.getAttribute("aria-expanded")).toBe("false");
    fireEvent.click(toggle);
    expect(inspector()).toBeNull();
    expect(runList()).toBeTruthy();
    expect(runs.onToggle).not.toHaveBeenCalled();
  });

  it("closes when another conversion is shown with the keyboard", () => {
    render(shell({ runs }));
    fireEvent.click(inspect());
    fireEvent.keyDown(window, { key: "ArrowDown", code: "ArrowDown", altKey: true });
    expect(runs.onSelect).toHaveBeenCalledWith(rows[1]);
    expect(inspector()).toBeNull();
  });

  it("closes when another file takes the stage, and stays closed for it", () => {
    const { rerender } = render(shell());
    fireEvent.click(inspect());
    const other = { ...PHASES.ready, path: "/d/clients.csv" };
    rerender(shell({}, other));
    expect(inspector()).toBeNull();
    expect(inspect().getAttribute("aria-pressed")).toBe("false");
  });

  it("stays open through converting and done for the same file", () => {
    const { rerender } = render(shell());
    fireEvent.click(inspect());
    rerender(shell({}, PHASES.converting));
    expect(inspector()).toBeTruthy();
    rerender(shell({}, PHASES.done));
    expect(inspector()).toBeTruthy();
    expect(inspect().getAttribute("aria-pressed")).toBe("true");
  });

  it("closes on New conversion and is closed when the file is opened again", () => {
    const { rerender } = render(shell());
    fireEvent.click(inspect());
    rerender(shell({}, { name: "idle" }));
    expect(inspector()).toBeNull();
    expect(document.querySelectorAll("aside.endpanel")).toHaveLength(0);
    rerender(shell());
    expect(inspector()).toBeNull();
  });

  it("closes on Remove from the list", () => {
    const remove = vi.fn();
    render(shell({ remove }));
    fireEvent.click(inspect());
    fireEvent.click(screen.getByRole("button", { name: t("more") }));
    fireEvent.click(screen.getByRole("menuitem", { name: t("removeFromList") }));
    expect(remove).toHaveBeenCalledTimes(1);
    expect(inspector()).toBeNull();
  });
});

describe("the width of the Inspect panel", () => {
  it("is the stored panel width, changed with the panel's own handle and stored as that one width", () => {
    window.innerWidth = 1440;
    const setIslandWidth = vi.fn();
    const { container } = render(shell({ settings: settingsControl({ islandWidths: { list: 240, panel: 420 }, setIslandWidth }) }));
    expect(screen.queryAllByRole("separator")).toHaveLength(0);
    fireEvent.click(inspect());
    const body = container.querySelector<HTMLElement>(".frame__body")!;
    expect(body.style.getPropertyValue("--panel-w")).toBe("420px");
    const handles = screen.getAllByRole("separator");
    expect(handles.map((handle) => handle.getAttribute("aria-label"))).toEqual([t("widthPanel")]);
    expect(handles[0].getAttribute("aria-valuenow")).toBe("420");
    expect(handles[0].parentElement).toBe(inspector());
    fireEvent.keyDown(handles[0], { key: "ArrowLeft" });
    expect(setIslandWidth.mock.calls).toEqual([["panel", 436, true]]);
  });

  it("has no handle in a 560px frame, where the panel lies over the stage", () => {
    window.innerWidth = 560;
    const { container } = render(shell());
    fireEvent.click(inspect());
    expect(screen.queryAllByRole("separator")).toHaveLength(0);
    expect(container.querySelector<HTMLElement>(".frame__body")!.style.getPropertyValue("--panel-w")).toBe("");
    expect(inspector()).toBeTruthy();
  });
});

describe("Inspect in the search", () => {
  it("lists Inspect while a file is open, then Close Inspect, and each does what it says", () => {
    render(shell());
    ctrlK();
    expect(commands()).toContain("Inspect");
    expect(commands()).not.toContain("Close Inspect");
    choose("Inspect");
    expect(inspector()).toBeTruthy();
    expect(document.activeElement).toBe(within(inspector()!).getAllByRole("tab")[0]);
    ctrlK();
    expect(commands()).toContain("Close Inspect");
    expect(commands()).not.toContain("Inspect");
    choose("Close Inspect");
    expect(inspector()).toBeNull();
    expect(document.activeElement).toBe(inspect());
  });

  it("lists neither on the start screen", () => {
    render(shell({}, { name: "idle" }));
    ctrlK();
    expect(commands()).not.toContain("Inspect");
    expect(commands()).not.toContain("Close Inspect");
  });
});
