import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { SavingGroup } from "./components/bar/SavingGroup";
import { makeTranslator } from "./i18n";
import { DEFAULT_SAVING, folderLabels, place } from "./saving";
import { showInFolderTitle } from "./shownName";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const MARK = "\u202E";
const FOLDER = `C:\\data\\in${MARK}gpj`;
const saving = { ...DEFAULT_SAVING, saveTo: FOLDER, recentFolders: [FOLDER, `D:\\more\\in${MARK}gpj`] };
const planned = { path: `${FOLDER}\\a${MARK}vsc.csv`, replaces: false, renamed: false };
const t = makeTranslator("en");

describe("a direction mark in the name of the folder to save in", () => {
  it("is written out in the list of folders, by name and by path", () => {
    expect(folderLabels([FOLDER])).toEqual(["\u2068in<U+202E>gpj\u2069"]);
    expect(folderLabels(saving.recentFolders)[0]).toBe("\u2068C:\\data\\in<U+202E>gpj\u2069");
  });

  it.each([
    ["saved there", {}],
    ["saved under another name", { renamed: true }],
    ["replaced there", { replaces: true }],
  ])("is written out in the plan line of a file %s", (_, over) => {
    const where = place(saving, { ...planned, ...over }, t);
    const said = [where.saved, where.title, ...where.parts.flatMap((part) => [part.text, part.said])].join("|");
    expect(said).toContain("in<U+202E>gpj");
    expect(said).not.toContain(MARK);
  });

  it("is written out under Save to and in the tooltip of Show in folder", () => {
    const { container } = render(<SavingGroup saving={saving} planned={planned} onChange={() => {}} />);
    expect(container.querySelector(".adjust__path")!.textContent).toBe("C:\\data\\in<U+202E>gpj\\a<U+202E>vsc.csv");
    expect(container.textContent).not.toContain(MARK);
    expect(showInFolderTitle(planned.path, t)).not.toContain(MARK);
  });
});
