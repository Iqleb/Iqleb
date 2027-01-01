import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { DEFAULT_SAVING } from "../../saving";
import { folderPlan, ready } from "../../testing/folderPlan";
import { PHASES, Stage, filePanel } from "../../testing/stagePanels";

afterEach(cleanup);

const saving = { ...DEFAULT_SAVING, ifExists: "replace" as const };
const setSaving = () => {};
const kept = () => [...document.querySelectorAll(".planline__part[data-place]")].map((part) => part.textContent);
const noticed = () => document.querySelector(".ntoken__title")?.textContent;

describe("the choice that replaces older files", () => {
  it("is named in the line beside Convert of a folder, also where a narrow window drops the other parts", () => {
    render(<Stage>{folderPlan(ready(), undefined, { saving })}</Stage>);
    expect(kept()).toEqual(["If it exists: Replace", "Next to the original"]);
  });

  it.each([
    ["all its sheets", { allSheets: true }],
    ["every frame in a file of its own", { allFrames: true }],
  ])("is a notice beside Convert of a file with %s, which stays where the line is cut", (_, every) => {
    render(<Stage>{filePanel(PHASES.ready, {}, { ...every, saving, setSaving })}</Stage>);
    expect(noticed()).toBe("If it exists: Replace");
    cleanup();
    render(<Stage>{filePanel(PHASES.ready, {}, { ...every, saving: DEFAULT_SAVING, setSaving })}</Stage>);
    expect(noticed()).toBeUndefined();
  });

  it("is not named for one file, where the replaced file is named once the host knows it", () => {
    render(<Stage>{filePanel(PHASES.ready, {}, { saving, setSaving })}</Stage>);
    expect(kept()).toEqual(["Next to the original"]);
    expect(noticed()).toBeUndefined();
  });
});
