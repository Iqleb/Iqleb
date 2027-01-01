import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { useState, type ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn(), platform: vi.fn(() => "windows") }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("../../platform", async (original) => ({ ...(await original<object>()), platform: mocks.platform }));

import { LANGS, errorBody, errorTitle, makeTranslator, toAppError, type Lang } from "../../i18n";
import {
  COMMAND_CHOOSE_APP_FOR_PATH,
  COMMAND_FILE_SIZES,
  COMMAND_OPEN_OUTPUT_PATH,
  COMMAND_OPEN_SOURCE_PATH,
  COMMAND_REVEAL_OUTPUT_PATH,
  COMMAND_REVEAL_SOURCE_PATH,
  type AppError,
} from "../../ipc.generated";
import { historyEntry } from "../../testing/sessionFixtures";
import {
  PHASES,
  RESULT,
  SOURCE,
  Stage,
  filePanel,
  framesPanel,
  pastPanel,
  sheetsPanel,
  type StageHost,
} from "../../testing/stagePanels";
import { RefusalBlock } from "./RefusalBlock";

const t = makeTranslator("en");
let sizes: (number | null)[] = [1024];
let opening: (command: string) => Promise<unknown> = () => Promise.resolve(null);

beforeEach(() => {
  sizes = [1024];
  opening = () => Promise.resolve(null);
  mocks.platform.mockReturnValue("windows");
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string) => (command === COMMAND_FILE_SIZES ? Promise.resolve(sizes) : opening(command)));
});

afterEach(cleanup);

const show = (panel: ReactElement, host: StageHost = {}) => render(<Stage {...host}>{panel}</Stage>);
const openWith = (lang: Lang = "en") => screen.queryByRole("button", { name: makeTranslator(lang)("openWith") });
const opened = () => mocks.invoke.mock.calls.filter(([command]) => command !== COMMAND_FILE_SIZES);

function menu() {
  fireEvent.click(openWith()!);
  return {
    items: screen.getAllByRole("menuitem").map((item) => item.textContent),
    foot: document.querySelector(".menu__foot")!.textContent,
  };
}

describe("Open with: the button", () => {
  it.each([
    ["en", "Open with"],
    ["ar", "فتح باستخدام"],
    ["es", "Abrir con"],
    ["fr", "Ouvrir avec"],
  ] as const)("is named in %s", (lang, name) => {
    show(filePanel(PHASES.ready), { lang });
    const button = screen.getByRole("button", { name });
    expect(button.getAttribute("aria-haspopup")).toBe("menu");
    expect(button.className).toContain("filehead__open");
  });

  it("sits before More in the tools row", () => {
    show(filePanel(PHASES.ready));
    const tools = document.querySelector(".filehead__tools")!;
    expect(tools.lastElementChild!.previousElementSibling!.contains(openWith())).toBe(true);
    expect(tools.lastElementChild!.querySelector(".filehead__more")).not.toBeNull();
  });

  it.each([
    ["converting", () => filePanel(PHASES.converting)],
    ["every sheet, running", () => sheetsPanel(false)],
    ["every frame, running", () => framesPanel(false)],
    ["a past row with neither file kept", () => pastPanel(historyEntry({ status: "failed", inputs: [], outputs: [], outputCount: 0 }))],
  ] as const)("is absent: %s", (_state, panel) => {
    show(panel());
    expect(openWith()).toBeNull();
  });

  it("is absent on the refusal block", () => {
    show(<RefusalBlock refusal={{ name: "IMG_0412.heic", format: "HEIC", reason: "patent", addon: true }} onOpen={() => {}} />);
    expect(openWith()).toBeNull();
  });
});

describe("Open with: what it opens", () => {
  it.each([
    ["ready", () => filePanel(PHASES.ready), SOURCE, "orders.csv"],
    ["stopped", () => filePanel(PHASES.stopped), SOURCE, "orders.csv"],
    ["failed", () => filePanel(PHASES.failed), SOURCE, "orders.csv"],
    ["every sheet, finished", () => sheetsPanel(true), "/d/book.xlsx", "book.xlsx"],
    ["every frame, finished", () => framesPanel(true), "/d/clip.gif", "clip.gif"],
    ["a past row that stopped", () => pastPanel(historyEntry({ status: "stopped", outputs: [], outputCount: 0 })), "/data/orders.csv", "orders.csv"],
    [
      "a past row with several results",
      () => pastPanel(historyEntry({ outputs: ["/data/out/a.parquet", "/data/out/b.parquet"], outputCount: 2 })),
      "/data/orders.csv",
      "orders.csv",
    ],
  ] as const)("opens the original: %s", async (_state, panel, path, name) => {
    show(panel());
    expect(menu()).toEqual({
      items: [t("openWithDefault"), t("openWithChoose"), t("showInFolder")],
      foot: `Opens the original, ${name}, in another app. Iqleb doesn’t change it.`,
    });

    fireEvent.click(screen.getByRole("menuitem", { name: t("openWithDefault") }));
    await waitFor(() => expect(opened()).toEqual([[COMMAND_OPEN_SOURCE_PATH, { path }]]));
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(openWith());

    fireEvent.click(openWith()!);
    fireEvent.click(screen.getByRole("menuitem", { name: t("showInFolder") }));
    await waitFor(() => expect(opened()[1]).toEqual([COMMAND_REVEAL_SOURCE_PATH, { path }]));
  });

  it.each([
    ["done", () => filePanel(PHASES.done), RESULT],
    ["a past row whose result is still there", () => pastPanel(historyEntry()), "/data/out/orders.parquet"],
  ] as const)("opens the result: %s", async (_state, panel, path) => {
    show(panel());
    await waitFor(() => expect(openWith()).not.toBeNull());
    expect(menu()).toEqual({
      items: [t("openWithDefault"), t("openWithChoose"), t("showInFolder")],
      foot: "Opens the result, orders.parquet, in another app. Iqleb doesn’t change it.",
    });

    fireEvent.click(screen.getByRole("menuitem", { name: t("openWithDefault") }));
    await waitFor(() => expect(opened()).toEqual([[COMMAND_OPEN_OUTPUT_PATH, { path }]]));

    fireEvent.click(openWith()!);
    fireEvent.click(screen.getByRole("menuitem", { name: t("showInFolder") }));
    await waitFor(() => expect(opened()[1]).toEqual([COMMAND_REVEAL_OUTPUT_PATH, { path }]));
  });

  it("opens the original of a past row whose result is gone", async () => {
    sizes = [null];
    show(pastPanel(historyEntry()));
    await waitFor(() => expect(openWith()).not.toBeNull());
    expect(menu().foot).toBe("Opens the original, orders.csv, in another app. Iqleb doesn’t change it.");
    fireEvent.click(screen.getByRole("menuitem", { name: t("openWithDefault") }));
    await waitFor(() => expect(opened()).toEqual([[COMMAND_OPEN_SOURCE_PATH, { path: "/data/orders.csv" }]]));
  });

  it("stays hidden for a past row until it knows whether the result is still there", async () => {
    let settle: (value: (number | null)[]) => void = () => {};
    mocks.invoke.mockImplementation(() => new Promise((resolve) => (settle = resolve)));
    show(pastPanel(historyEntry()));
    await Promise.resolve();
    expect(openWith()).toBeNull();
    settle([1024]);
    await waitFor(() => expect(openWith()).not.toBeNull());
  });

  it("separates Show in folder from Default app and says where it leads", () => {
    show(filePanel(PHASES.done));
    fireEvent.click(openWith()!);
    const pop = screen.getByRole("menu");
    expect(Array.from(pop.children).map((child) => (child.firstElementChild ?? child).getAttribute("role") ?? child.className)).toEqual([
      "menuitem",
      "menuitem",
      "separator",
      "menuitem",
    ]);
    expect(pop.closest(".menu__pop")!.hasAttribute("data-wide")).toBe(true);
    expect(screen.getByRole("menuitem", { name: t("showInFolder") }).getAttribute("aria-description")).toBe(
      t("showInFolderTitle", { folder: "/d/out", name: "orders.parquet" }),
    );
  });

  it("names the file manager, not a selected file, on Linux", () => {
    mocks.platform.mockReturnValue("linux");
    show(filePanel(PHASES.ready));
    fireEvent.click(openWith()!);
    expect(screen.getByRole("menuitem", { name: t("showInFolder") }).getAttribute("aria-description")).toBe(
      t("showInFolderTitleLinux", { folder: "/d" }),
    );
  });

  it.each(LANGS.map(({ code }) => code))("says which file it opens in %s", (lang) => {
    const tr = makeTranslator(lang);
    const { unmount } = show(filePanel(PHASES.ready), { lang });
    fireEvent.click(openWith(lang)!);
    expect(document.querySelector(".menu__foot")!.textContent).toBe(tr("openWithFootSource", { name: "orders.csv" }));
    expect(screen.getAllByRole("menuitem").map((item) => item.textContent)).toEqual([tr("openWithDefault"), tr("openWithChoose"), tr("showInFolder")]);
    unmount();
    show(filePanel(PHASES.done), { lang });
    fireEvent.click(openWith(lang)!);
    expect(document.querySelector(".menu__foot")!.textContent).toBe(tr("openWithFootResult", { name: "orders.parquet" }));
  });
});

describe("Open with: Choose another app", () => {
  it("comes after Default app on Windows, before the separator, Show in folder and the footer", () => {
    show(filePanel(PHASES.ready));
    fireEvent.click(openWith()!);
    const pop = screen.getByRole("menu");
    expect(Array.from(pop.children).map((child) => (child.getAttribute("role") === "separator" ? "—" : child.textContent))).toEqual([
      "Default app",
      "Choose another app…",
      "—",
      "Show in folder",
    ]);
    const foot = pop.nextElementSibling!;
    expect(foot.textContent).toBe("Opens the original, orders.csv, in another app. Iqleb doesn’t change it.");
    expect(pop.getAttribute("aria-describedby")).toBe(foot.id);
  });

  it.each(["linux", "macos"] as const)("is not offered on %s, and no item there asks for the chooser", async (system) => {
    mocks.platform.mockReturnValue(system);
    show(filePanel(PHASES.ready));
    fireEvent.click(openWith()!);
    const labels = screen.getAllByRole("menuitem").map((item) => item.textContent);
    expect(labels).toEqual([t("openWithDefault"), t(system === "macos" ? "showInFinder" : "showInFolder")]);
    expect(screen.queryByRole("menuitem", { name: t("openWithChoose") })).toBeNull();
    expect(screen.getAllByRole("separator")).toHaveLength(1);

    for (const label of labels) {
      if (!screen.queryByRole("menu")) fireEvent.click(openWith()!);
      fireEvent.click(screen.getByRole("menuitem", { name: label }));
    }
    await waitFor(() => expect(opened().map(([command]) => command)).toEqual([COMMAND_OPEN_SOURCE_PATH, COMMAND_REVEAL_SOURCE_PATH]));
    expect(mocks.invoke.mock.calls.some(([command]) => command === COMMAND_CHOOSE_APP_FOR_PATH)).toBe(false);
  });

  it.each([
    ["the original", () => filePanel(PHASES.ready), SOURCE],
    ["the result", () => filePanel(PHASES.done), RESULT],
  ] as const)("asks the system to choose an app for %s, closes the menu and returns focus", async (_file, panel, path) => {
    show(panel());
    fireEvent.click(openWith()!);
    fireEvent.click(screen.getByRole("menuitem", { name: t("openWithChoose") }));
    await waitFor(() => expect(opened()).toEqual([[COMMAND_CHOOSE_APP_FOR_PATH, { path }]]));
    expect(screen.queryByRole("menu")).toBeNull();
    expect(document.activeElement).toBe(openWith());
  });

  it("is the second stop of the arrow keys and has no tooltip", () => {
    show(filePanel(PHASES.ready));
    fireEvent.click(openWith()!);
    fireEvent.keyDown(document.activeElement!, { key: "ArrowDown" });
    const choose = screen.getByRole("menuitem", { name: t("openWithChoose") });
    expect(document.activeElement).toBe(choose);
    expect(choose.hasAttribute("aria-description")).toBe(false);
  });

  it.each([
    ["en", "Choose another app…"],
    ["ar", "اختيار تطبيق آخر…"],
    ["es", "Elegir otra aplicación…"],
    ["fr", "Choisir une autre application…"],
  ] as const)("is named in %s", (lang, name) => {
    show(filePanel(PHASES.ready), { lang });
    fireEvent.click(openWith(lang)!);
    expect(screen.getByRole("menuitem", { name })).not.toBeNull();
  });
});

function Failing({ lang }: { lang: Lang }) {
  const [error, setError] = useState<AppError | null>(null);
  return <Stage lang={lang}>{filePanel(PHASES.ready, { error, onError: (e) => setError(toAppError(e)) })}</Stage>;
}

const REFUSALS: AppError[] = [
  {
    kind: "source-missing",
    message: "orders.csv is no longer in C:\\data. It may have been moved, renamed or deleted.",
    fields: { file: "orders.csv", folder: "C:\\data" },
  },
  {
    kind: "output-missing",
    message: "orders.parquet is no longer in C:\\data. It may have been moved, renamed or deleted.",
    fields: { file: "orders.parquet", folder: "C:\\data" },
  },
  { kind: "no-application", message: "No application is set to open this file.", fields: {} },
  { kind: "no-file-manager", message: "No file manager could be reached to show the folder.", fields: {} },
];

describe("Open with: a refused open", () => {
  it.each(REFUSALS.flatMap((error) => LANGS.map(({ code }) => [error.kind, code, error] as const)))(
    "shows the localized %s message in %s",
    async (_kind, lang, error) => {
      opening = () => Promise.reject(error);
      const tr = makeTranslator(lang);
      render(<Failing lang={lang} />);

      fireEvent.click(openWith(lang)!);
      fireEvent.click(screen.getByRole("menuitem", { name: tr("openWithDefault") }));

      const alert = await screen.findByRole("alert");
      expect(alert.querySelector("strong")!.textContent).toBe(errorTitle(tr, error.kind, error.fields));
      expect(alert.querySelector("p")!.textContent).toBe(errorBody(tr, error));
      expect(errorTitle(tr, error.kind, error.fields)).not.toBe(tr("errorInternal"));
      expect(errorBody(tr, error)).not.toContain("{");
      if (lang !== "en") expect(errorBody(tr, error)).not.toBe(error.message);
      for (const value of Object.values(error.fields)) expect(alert.textContent).toContain(value);
      expect(document.querySelector(".bar")!.textContent).not.toContain(tr("nothingWritten"));
    },
  );

  it("says after a failed conversion that nothing was saved", () => {
    render(<Stage lang="en">{filePanel(PHASES.failed, { error: REFUSALS[0] })}</Stage>);
    expect(document.querySelector(".bar")!.textContent).toContain(t("nothingWritten"));
  });

  it.each(LANGS.map(({ code }) => code))("reports a file that is gone when the chooser is asked for, in %s", async (lang) => {
    opening = () => Promise.reject(REFUSALS[0]);
    const tr = makeTranslator(lang);
    render(<Failing lang={lang} />);
    fireEvent.click(openWith(lang)!);
    fireEvent.click(screen.getByRole("menuitem", { name: tr("openWithChoose") }));
    const alert = await screen.findByRole("alert");
    expect(alert.querySelector("strong")!.textContent).toBe(errorTitle(tr, "source-missing", REFUSALS[0].fields));
    expect(alert.textContent).toContain("orders.csv");
  });

  it("reports a refused Show in folder the same way", async () => {
    opening = () => Promise.reject(REFUSALS[3]);
    render(<Failing lang="en" />);
    fireEvent.click(openWith()!);
    fireEvent.click(screen.getByRole("menuitem", { name: t("showInFolder") }));
    expect((await screen.findByRole("alert")).textContent).toContain(t("errorNoFileManager"));
  });
});
