import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { useFinderMenu } from "../../hooks/useFinderMenu";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type TKey } from "../../i18n";
import { COMMAND_SET_FINDER_MENU, type FinderMenu, type FinderMenuState } from "../../ipc.generated";
import { platform, setPlatform } from "../../platform";
import { deferred } from "../../testing/deferred";
import { settingsControl } from "../../testing/settingsControl";
import { CODES } from "../../testing/locales";
import { SettingsPanel, type SettingsControl } from "./SettingsPanel";

const t = makeTranslator("en");

function open(overrides: Partial<SettingsControl>) {
  render(
    <I18nContext.Provider value={t}>
      <SettingsPanel page="root" onPage={vi.fn()} onClose={vi.fn()} control={settingsControl(overrides)} />
    </I18nContext.Provider>,
  );
}

const toggle = () => screen.getByRole("switch", { name: t("finderMenu") });
const described = () => document.getElementById(toggle().getAttribute("aria-describedby")!)!.textContent;
const failure = () => screen.getAllByRole("status").map((line) => line.textContent).join("");

function Live() {
  return (
    <I18nContext.Provider value={t}>
      <SettingsPanel page="root" onPage={vi.fn()} onClose={vi.fn()} control={settingsControl(useFinderMenu())} />
    </I18nContext.Provider>
  );
}

const started = platform();

afterEach(() => {
  cleanup();
  setPlatform(started);
});

describe("Finder menu setting", () => {
  it("is not offered where there is no menu to manage", () => {
    open({ finderMenu: null });

    expect(screen.queryByRole("switch")).toBeNull();
    expect(screen.queryByText(t("finderMenu"))).toBeNull();
  });

  it.each([
    ["installed", true, "finderMenuWhere"],
    ["absent", false, "finderMenuWhere"],
    ["moveToApplications", true, "finderMenuMove"],
    ["otherMenuExists", true, "finderMenuOther"],
  ] as [FinderMenuState, boolean, TKey][])("shows the stored choice and what to know when the menu is %s", (state, enabled, key) => {
    open({ finderMenu: { enabled, state } });

    expect(toggle().getAttribute("aria-checked")).toBe(String(enabled));
    expect(described()).toBe(t(key));
    expect(failure()).toBe("");
  });

  it("says so when the menu is wanted and not there", () => {
    open({ finderMenu: { enabled: true, state: "absent" } });

    expect(failure()).toBe(t("finderMenuFailed"));
  });

  it.each(["installed", "absent"] as const)("says nothing while the menu is being added, and after it is %s only what is true", async (state) => {
    setPlatform("macos");
    const answer = deferred<FinderMenu>();
    mocks.invoke.mockImplementation((command: string) =>
      command === COMMAND_SET_FINDER_MENU ? answer.promise : Promise.resolve({ enabled: false, state: "absent" }),
    );
    await act(async () => void render(<Live />));

    await act(async () => void fireEvent.click(toggle()));

    expect(toggle().getAttribute("aria-checked")).toBe("true");
    expect(failure()).toBe("");

    await act(async () => answer.resolve({ enabled: true, state }));

    expect(failure()).toBe(state === "absent" ? t("finderMenuFailed") : "");
  });

  it("sends the other choice and says when it could not be made", async () => {
    const setFinderMenu = vi.fn().mockRejectedValueOnce({ kind: "app-file-failed", message: "denied", fields: {} }).mockResolvedValue(undefined);
    open({ finderMenu: { enabled: true, state: "installed" }, setFinderMenu });

    await act(async () => void fireEvent.click(toggle()));

    expect(setFinderMenu).toHaveBeenLastCalledWith(false);
    expect(failure()).toBe(t("finderMenuFailed"));

    await act(async () => void fireEvent.click(toggle()));

    expect(failure()).toBe("");
  });

  it.each(CODES)("keeps the menu's own name in %s", (lang) => {
    const translated = makeTranslator(lang);

    expect(translated("finderMenu")).toContain("Convert with Iqleb");
    expect(translated("finderMenuOther")).toContain("Convert with Iqleb");
  });
});
