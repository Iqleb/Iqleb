import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AnnounceContext } from "../../hooks/useAnnounce";
import { CommandLineContext, type CommandLine } from "../../hooks/useCommandLine";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import { COMMAND_APP_INFO } from "../../ipc.generated";
import { loadAppInfo } from "../../platform";
import { CommandRow } from "./CommandRow";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const t = makeTranslator("en");
const TEXT = "iqleb convert '/data/my orders.csv' --to parquet -o '/data/my orders.parquet'";

async function show(command: CommandLine, cliInstalled = true, platform = "linux") {
  invoke.mockImplementation((name: string) =>
    name === COMMAND_APP_INFO ? Promise.resolve({ version: "0.1.0", platform, cliInstalled }) : Promise.resolve(),
  );
  await loadAppInfo();
  const announce = vi.fn();
  render(
    <I18nContext.Provider value={t}>
      <AnnounceContext.Provider value={announce}>
        <CommandLineContext.Provider value={command}>
          <CommandRow />
        </CommandLineContext.Provider>
      </AnnounceContext.Provider>
    </I18nContext.Provider>,
  );
  return announce;
}

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("the command line in Inspect", () => {
  it("draws nothing while there is no command", async () => {
    await show(null);
    expect(screen.queryByRole("button", { name: t("copyAsCommand") })).toBeNull();
  });

  it("shows the whole command left to right and copies it untruncated", async () => {
    const writeText = vi.fn(() => Promise.resolve());
    Object.assign(navigator, { clipboard: { writeText } });
    const announce = await show({ text: TEXT });
    const code = screen.getByRole("group", { name: t("commandLineTitle") }).querySelector("code")!;
    expect(code.textContent).toBe(TEXT);
    expect(code.getAttribute("dir")).toBe("ltr");
    await act(async () => fireEvent.click(screen.getByRole("button", { name: t("copyAsCommand") })));
    expect(writeText).toHaveBeenCalledWith(TEXT);
    expect(announce).toHaveBeenCalledWith(t("copiedCommand"));
  });

  it("announces a refused clipboard", async () => {
    Object.assign(navigator, { clipboard: { writeText: vi.fn(() => Promise.reject(new Error("no"))) } });
    document.execCommand = vi.fn(() => false);
    const announce = await show({ text: TEXT });
    await act(async () => fireEvent.click(screen.getByRole("button", { name: t("copyAsCommand") })));
    expect(announce).toHaveBeenCalledWith(t("copyCommandFailed"));
  });

  it.each([
    [false, true],
    [true, false],
  ])("says the command-line tool is missing only when it is (installed: %s)", async (installed, says) => {
    await show({ text: TEXT }, installed);
    vi.useFakeTimers();
    fireEvent.mouseEnter(screen.getByText(TEXT).parentElement!);
    act(() => vi.advanceTimersByTime(300));
    expect(document.querySelector(".tooltip")!.textContent!.includes(t("commandNeedsCli"))).toBe(says);
  });

  it("says where the tool is inside the app on a Mac, and not that it is missing", async () => {
    await show({ text: TEXT }, false, "macos");
    vi.useFakeTimers();
    fireEvent.mouseEnter(screen.getByText(TEXT).parentElement!);
    act(() => vi.advanceTimersByTime(300));
    const tooltip = document.querySelector(".tooltip")!.textContent!;
    expect(tooltip).toContain("Iqleb.app, at Contents/MacOS/iqleb");
    expect(tooltip).not.toContain(t("commandNeedsCli"));
  });
});
