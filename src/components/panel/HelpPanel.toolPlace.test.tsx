import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { LANGS, makeTranslator, type Lang } from "../../i18n";
import { COMMAND_APP_INFO } from "../../ipc.generated";
import { loadAppInfo, setPlatform } from "../../platform";
import { HelpPanel } from "./HelpPanel";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

async function place(info: { platform: string; cliInstalled: boolean } | null, lang: Lang = "en") {
  invoke.mockImplementation((command: string) => (command === COMMAND_APP_INFO && info ? Promise.resolve(info) : Promise.reject(new Error("no host"))));
  await loadAppInfo();
  render(
    <I18nContext.Provider value={makeTranslator(lang)}>
      <HelpPanel tab="cli" onTab={vi.fn()} onClose={vi.fn()} onSearch={vi.fn()} onTerminal={vi.fn()} onSettings={vi.fn()} />
    </I18nContext.Provider>,
  );
  return document.querySelector(".help > :last-child")!.textContent!;
}

afterEach(() => {
  cleanup();
  setPlatform("windows");
});

describe("where Help says the command-line tool is", () => {
  it.each([
    ["the Windows installer", "windows", true, "The tool is already installed."],
    ["the Windows zip", "windows", false, "To get the tool, download iqleb-cli-x64.exe from the Iqleb releases page."],
    ["the .deb package", "linux", true, "The tool is already installed."],
    ["the AppImage", "linux", false, "To get the tool, download iqleb-cli-x64.tar.gz from the Iqleb releases page."],
    ["the macOS .dmg", "macos", false, "The Iqleb command-line tool is inside Iqleb.app, at Contents/MacOS/iqleb."],
  ])("is true for a copy from %s", async (_from, platform, cliInstalled, says) => {
    expect(await place({ platform, cliInstalled })).toBe(says);
  });

  it("does not say that the tool is installed when the host cannot tell", async () => {
    expect(await place(null)).toBe("To get the tool, download iqleb-cli-x64.exe from the Iqleb releases page.");
  });

  it.each(LANGS.map(({ code }) => code))("names no download for an installed copy in %s", async (lang) => {
    expect(await place({ platform: "windows", cliInstalled: true }, lang)).not.toContain("iqleb-cli");
  });
});
