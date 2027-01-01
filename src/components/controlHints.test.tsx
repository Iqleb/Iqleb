import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));

import { I18nContext } from "../hooks/useI18n";
import { makeTranslator, type Translator } from "../i18n";
import { DEFAULT_SAVING, type Saving } from "../saving";
import { defaultName } from "../settingsRegistry";
import { showInFolderTitle } from "../shownName";
import { NO_DIALECT } from "../state";
import { settingsControl } from "../testing/settingsControl";
import { ProofRow } from "./bar/ProofRow";
import { SavingGroup } from "./bar/SavingGroup";
import { Segmented } from "./inspect/Segmented";
import { RowsContext, SettingRow } from "./options/SettingRow";
import { TextOptions } from "./options/TextOptions";
import { BulkRow } from "./plan/BulkRow";
import { KeyboardPage } from "./settings/KeyboardPage";
import { SettingsPanel, type SettingsControl } from "./settings/SettingsPanel";
import { OpenWith } from "./stage/OpenWith";
import { WrittenFile } from "./stage/WrittenFile";
import { folderPlan, ready } from "../testing/folderPlan";

const none = () => {};
const RESULT = "/data/clients/northern-region/orders.parquet";

const settings = (over: Partial<SettingsControl> = {}, page: "root" | "files" = "root") => <SettingsPanel page={page} onPage={none} onClose={none} control={settingsControl(over)} />;
const adjust = (ifExists: Saving["ifExists"]) => <SavingGroup saving={{ ...DEFAULT_SAVING, ifExists }} planned={null} onChange={none} />;
const row = (byHand: boolean) => (
  <RowsContext.Provider value={{ only: ["codec"], set: byHand ? ["codec"] : [], titled: true }}>
    <SettingRow setting="codec">
      <label className="field">
        <span>Compression</span>
        <select defaultValue="zstd">
          <option>zstd</option>
        </select>
      </label>
    </SettingRow>
  </RowsContext.Provider>
);
const delimiter = (
  <RowsContext.Provider value={{ only: ["separator"], set: ["separator"], titled: true }}>
    <TextOptions dialect={{ ...NO_DIALECT, delimiter: ";" }} apply={none} />
  </RowsContext.Provider>
);
const views = (unavailable?: string) => (
  <Segmented
    label="View"
    items={[
      { value: "stored", label: "As stored" },
      { value: "written", label: "As written", unavailable },
    ]}
    value="stored"
    onChange={none}
  />
);
const claim = <ProofRow proof={{ written: "All 2 rows written", level: "counts", to: "parquet" }} />;
const keys = <KeyboardPage overrides={{}} onSet={none} onResetAll={none} />;
const openWith = <OpenWith path={RESULT} role="result" onError={none} />;
const picked = <BulkRow kinds={[]} ticked={new Set(["/d/a.csv"])} onFiles={none} onClear={none} />;
const written = <WrittenFile path={RESULT} nameId="orders" onError={none} />;

const select = (name: string) => screen.getByRole("combobox", { name: new RegExp(`^${name}`) });
const lastMenuItem = () => {
  fireEvent.click(screen.getByRole("button", { expanded: false }));
  return screen.getAllByRole("menuitem").at(-1)!;
};

type Hint = { control: string; says: string; also?: string; node: ReactNode; find: () => HTMLElement };

const hints = (t: Translator): Hint[] => [
  { control: "If it exists in Adjust", says: t("ifExistsNumberTitle"), node: adjust("number"), find: () => select(t("ifExists")) },
  { control: "If it exists, set to Replace, in Adjust", says: t("ifExistsReplaceTitle"), node: adjust("replace"), find: () => select(t("ifExists")) },
  {
    control: "If it exists in Settings",
    says: t("ifExistsReplaceTitle"),
    node: settings({ saving: { ...DEFAULT_SAVING, ifExists: "replace" } }),
    find: () => select(t("ifExists")),
  },
  { control: "column types that depend on the target", says: t("columnTypesTitle"), node: settings({}, "files"), find: () => select(t("columnTypesSetting")) },
  { control: "a setting set by hand", says: t("setDefaultTitle", { value: "snappy" }), node: row(true), find: () => select("Compression") },
  {
    control: "a text field with a line of help, set by hand",
    says: t("setDefaultTitle", { value: defaultName("separator", t) }),
    also: t("delimiterHint"),
    node: delimiter,
    find: () => screen.getByRole("textbox", { name: `${t("delimiter")}${t("setByYou")}` }),
  },
  { control: "the claim of the check", says: t("checkShow"), node: claim, find: () => screen.getByRole("button", { expanded: false }) },
  { control: "a view that is not available yet", says: "Reading the file", node: views("Reading the file"), find: () => screen.getByRole("radio", { name: "As written" }) },
  { control: "Show in folder in the Open with menu", says: showInFolderTitle(RESULT, t), node: openWith, find: lastMenuItem },
  { control: "Show in folder in a row of results", says: showInFolderTitle(RESULT, t), node: written, find: () => screen.getByText(t("showInFolder")) },
  { control: "Follow their kind", says: t("planBulkFollowTitle"), node: picked, find: () => screen.getByText(t("planBulkFollow")) },
  {
    control: "Open alone",
    says: t("planOpenAloneTitle"),
    node: folderPlan(ready()),
    find: () => {
      fireEvent.click(screen.getAllByRole("button", { expanded: false }).find((button) => button.matches(".plan__disclose"))!);
      return screen.getAllByText(t("planOpenAlone"))[0];
    },
  },
];

const silent = (t: Translator): Hint[] => [
  {
    control: "column types that are always guessed",
    says: t("columnTypesTitle"),
    node: settings({ columnTypesDefault: "guessed" }, "files"),
    find: () => select(t("columnTypesSetting")),
  },
  { control: "a setting at its default", says: t("setDefaultTitle", { value: "snappy" }), node: row(false), find: () => select("Compression") },
  {
    control: "the claim whose list is open",
    says: t("checkShow"),
    node: claim,
    find: () => {
      fireEvent.click(screen.getByRole("button", { expanded: false }));
      return screen.getByRole("button", { expanded: true });
    },
  },
  { control: "a view that is available", says: "Reading the file", node: views(), find: () => screen.getByRole("radio", { name: "As written" }) },
];

const tip = () => document.querySelector(".tooltip")?.textContent ?? null;
const wait = (ms: number) => act(() => void vi.advanceTimersByTime(ms));
const described = (control: HTMLElement) =>
  (control.getAttribute("aria-describedby") ?? "")
    .split(" ")
    .map((id) => document.getElementById(id)?.textContent)
    .concat(control.getAttribute("aria-description") ?? "")
    .join(" ");

function show({ node, find }: Hint, t: Translator) {
  render(<I18nContext.Provider value={t}>{node}</I18nContext.Provider>);
  return find();
}

function focusByKeyboard(control: HTMLElement) {
  const matches = control.matches.bind(control);
  vi.spyOn(control, "matches").mockImplementation((selector) => selector === ":focus-visible" || matches(selector));
  act(() => control.focus());
  wait(10);
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe.each(["en", "ar"] as const)("what a control explains, in %s", (lang) => {
  const t = makeTranslator(lang);

  it.each(hints(t))("is in the tooltip of $control on hover", (hint) => {
    fireEvent.mouseEnter(show(hint, t));
    wait(300);
    expect(tip()).toBe(hint.says);
  });

  it.each(hints(t))("is in the tooltip of $control on keyboard focus", (hint) => {
    focusByKeyboard(show(hint, t));
    expect(tip()).toBe(hint.says);
  });

  it.each(hints(t))("is in the description of $control, not in a title", (hint) => {
    const control = show(hint, t);
    expect(described(control)).toContain(hint.says);
    expect(described(control)).toContain(hint.also ?? "");
    expect(control.closest("[title]")).toBeNull();
  });

  it.each(silent(t))("is left out for $control", (hint) => {
    const control = show(hint, t);
    fireEvent.mouseEnter(control);
    wait(300);
    expect(tip()).toBeNull();
    focusByKeyboard(control);
    expect(tip()).toBeNull();
    expect(described(control)).not.toContain(hint.says);
  });

  it.each(['[data-key="cancel"]', '[data-key="closePanel"]', '[data-fixed="arrows"]'])("says that the keys of %s are fixed on hover", (selector) => {
    const fixed = show({ control: "", says: "", node: keys, find: () => document.querySelector<HTMLElement>(selector)! }, t);
    fireEvent.mouseEnter(fixed);
    wait(300);
    expect(tip()).toBe(t("kbFixed"));
    expect(fixed.closest("[title]")).toBeNull();
    expect(fixed.textContent).toContain(t("kbFixed"));
  });
});
