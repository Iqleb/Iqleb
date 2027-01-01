import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), copyText: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("../../clipboard", () => ({ copyText: mocks.copyText }));

import { makeTranslator, type Lang } from "../../i18n";
import { COMMAND_FILE_SIZES } from "../../ipc.generated";
import { historyEntry } from "../../testing/sessionFixtures";
import {
  PHASES,
  Stage,
  filePanel,
  framesPanel,
  pastPanel,
  sheetsPanel,
  type StageHost,
} from "../../testing/stagePanels";
import { RefusalBlock } from "./RefusalBlock";
import { StageHeader } from "./StageHeader";

const t = makeTranslator("en");
const COPY = t("copyFileName");
const REMOVE = t("removeFromList");

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string) => Promise.resolve(command === COMMAND_FILE_SIZES ? [1024] : null));
  mocks.copyText.mockReset();
  mocks.copyText.mockResolvedValue(true);
});

afterEach(cleanup);

const show = (panel: ReactElement, host: StageHost = {}) => render(<Stage {...host}>{panel}</Stage>);
const more = (lang: Lang = "en") => screen.queryByRole("button", { name: makeTranslator(lang)("more") });

function moreItems() {
  fireEvent.click(more()!);
  const labels = screen.getAllByRole("menuitem").map((item) => item.textContent);
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  return labels;
}

const failure = { kind: "io", message: "disk", fields: {} };

describe("stage header: the More button", () => {
  it.each([
    ["en", "More"],
    ["ar", "المزيد"],
    ["es", "Más"],
    ["fr", "Plus"],
  ] as const)("is named in %s", (lang, name) => {
    show(<StageHeader name="orders.csv" facts={[]} tools={{ copyName: "orders.csv" }} />, { lang });
    const button = screen.getByRole("button", { name });
    expect(button.getAttribute("aria-haspopup")).toBe("menu");
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(button.className).toContain("iconbtn");
  });

  it("ends the row of tools, which starts with the header's own buttons, so they go under a name together", () => {
    show(filePanel(PHASES.ready));
    const head = document.querySelector(".filehead")!;
    const tools = head.querySelector(":scope > div.filehead__tools")!;
    expect(head.lastElementChild).toBe(tools);
    expect(tools.lastElementChild!.contains(more())).toBe(true);
    expect(tools.firstElementChild).toBe(screen.getByRole("button", { name: t("chooseAnother") }));
    expect(head.childElementCount).toBe(2);
    expect(head.querySelectorAll("h2.filename")).toHaveLength(1);
    expect(head.querySelectorAll(".meta li").length).toBeGreaterThan(0);
  });
});

describe("stage header: a header without tools", () => {
  it("still draws the buttons it is given, and no empty row without them", () => {
    const { rerender } = show(<StageHeader name="orders.csv" facts={[]}><button type="button">Again</button></StageHeader>);
    expect(document.querySelector(".filehead__tools")!.textContent).toBe("Again");
    rerender(<Stage><StageHeader name="orders.csv" facts={[]} /></Stage>);
    expect(document.querySelector(".filehead__tools")).toBeNull();
  });
});

describe("stage header: what the More menu offers", () => {
  it.each([
    ["ready", () => filePanel(PHASES.ready)],
    ["stopped", () => filePanel(PHASES.stopped)],
    ["failed", () => filePanel(PHASES.failed, { error: failure })],
    ["done", () => filePanel(PHASES.done)],
    ["a past row", () => pastPanel(historyEntry())],
    ["a past row that failed", () => pastPanel(historyEntry({ status: "failed", outputs: [], outputCount: 0 }))],
    ["every sheet, finished", () => sheetsPanel(true)],
    ["every frame, finished", () => framesPanel(true)],
  ] as const)("offers Copy the file name, then Remove from the list, for one file: %s", (_state, panel) => {
    show(panel());
    expect(moreItems()).toEqual([COPY, REMOVE]);
  });

  it.each([
    ["converting", () => filePanel(PHASES.converting)],
    ["every sheet, running", () => sheetsPanel(false)],
    ["every frame, running", () => framesPanel(false)],
  ] as const)("offers only Copy the file name while it runs: %s", (_state, panel) => {
    show(panel());
    expect(moreItems()).toEqual([COPY]);
  });

  it("has no More button on the refusal block", () => {
    show(<RefusalBlock refusal={{ name: "IMG_0412.heic", format: "HEIC", reason: "patent", addon: true }} onOpen={() => {}} />);
    expect(more()).toBeNull();
    expect(screen.queryByRole("button", { name: t("openWith") })).toBeNull();
  });

  it("leaves Remove from the list out when nothing can remove the conversion", () => {
    show(filePanel(PHASES.ready), { remove: null });
    expect(moreItems()).toEqual([COPY]);
  });
});

describe("stage header: Copy the file name", () => {
  it.each([
    ["the source name before converting", () => filePanel(PHASES.ready), "orders.csv"],
    ["the source name while converting", () => filePanel(PHASES.converting), "orders.csv"],
    ["the result name once done", () => filePanel(PHASES.done), "orders.parquet"],
    ["the stored name of a past row", () => pastPanel(historyEntry({ name: "old orders.csv" })), "old orders.csv"],
    ["the source name of a sheet run", () => sheetsPanel(true), "book.xlsx"],
  ] as const)("copies exactly %s and says so", async (_what, panel, name) => {
    const announce = vi.fn();
    show(panel(), { announce });

    fireEvent.click(more()!);
    fireEvent.click(screen.getByRole("menuitem", { name: COPY }));

    expect(mocks.copyText.mock.calls).toEqual([[name]]);
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(more());
    await waitFor(() => expect(announce).toHaveBeenLastCalledWith("Copied the file name"));
  });

  it("copies the name without the direction marks the Arabic header adds around it", async () => {
    show(filePanel(PHASES.ready), { lang: "ar" });
    fireEvent.click(more("ar")!);
    fireEvent.click(screen.getByRole("menuitem", { name: makeTranslator("ar")("copyFileName") }));
    expect(mocks.copyText.mock.calls).toEqual([["orders.csv"]]);
  });

  it("says the copy failed when the clipboard refuses", async () => {
    mocks.copyText.mockResolvedValue(false);
    const announce = vi.fn();
    show(filePanel(PHASES.ready), { announce });

    fireEvent.click(more()!);
    fireEvent.click(screen.getByRole("menuitem", { name: COPY }));

    await waitFor(() => expect(announce).toHaveBeenLastCalledWith("Couldn’t copy the file name"));
  });
});

describe("stage header: Remove from the list", () => {
  it("removes the shown conversion at once, with no question, and touches no file", () => {
    const remove = vi.fn();
    show(filePanel(PHASES.done), { remove });

    fireEvent.click(more()!);
    fireEvent.click(screen.getByRole("menuitem", { name: REMOVE }));

    expect(remove).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(mocks.copyText).not.toHaveBeenCalled();
    expect(mocks.invoke.mock.calls.map(([command]) => command).filter((command) => /open|reveal|remove|convert/.test(command))).toEqual([]);
  });
});
