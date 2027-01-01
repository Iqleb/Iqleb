import { cleanup, render, screen } from "@testing-library/react";
import type { ReactElement } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => Promise.resolve(null) }));

import { makeTranslator, type Lang } from "../../i18n";
import { historyEntry } from "../../testing/sessionFixtures";
import type { Phase } from "../../state";
import { InspectShell } from "../../testing/inspectShell";
import { PHASES, filePanel, framesPanel, pastPanel, sheetsPanel } from "../../testing/stagePanels";

afterEach(cleanup);

const failure = { kind: "io", message: "disk", fields: {} };
const inspect = (lang: Lang = "en") => screen.queryByRole("button", { name: makeTranslator(lang)("inspect") });
const show = (phase: object, panel: ReactElement | null, shell: Partial<Parameters<typeof InspectShell>[0]> = {}) =>
  render(
    <InspectShell phase={phase as Phase} {...shell}>
      {panel}
    </InspectShell>,
  );

describe("the Inspect button", () => {
  it.each([
    ["ready", PHASES.ready, undefined],
    ["converting", PHASES.converting, undefined],
    ["done", PHASES.done, undefined],
    ["stopped", PHASES.stopped, undefined],
    ["failed", PHASES.failed, failure],
  ] as const)("is in the header tools row, before Open with and More, for one open file: %s", (_face, phase, error) => {
    show(phase, filePanel(phase, { error }));
    const tools = [...document.querySelectorAll(".filehead__tools button")].filter((button) => button.textContent !== makeTranslator("en")("chooseAnother"));
    expect(tools[0]).toBe(inspect());
    expect(inspect()!.className).toContain("small");
    expect(inspect()!.getAttribute("aria-pressed")).toBe("false");
  });

  it.each([
    ["en", "Inspect"],
    ["ar", "تفحّص"],
    ["es", "Inspeccionar"],
    ["fr", "Inspecter"],
  ] as const)("is named in %s", (lang, name) => {
    show(PHASES.ready, filePanel(PHASES.ready), { lang });
    expect(screen.getByRole("button", { name })).toBe(inspect(lang));
  });

  it("is not rendered on the start screen", () => {
    show({ name: "idle" }, null);
    expect(screen.getByRole("button", { name: makeTranslator("en")("startOpenFiles") })).toBeTruthy();
    expect(inspect()).toBeNull();
  });

  it("is not rendered on a refusal", () => {
    show({ name: "idle" }, null, { refusal: { name: "clip.heic", format: "HEIC", reason: "patent", addon: true } });
    expect(document.querySelector(".refusal")).toBeTruthy();
    expect(inspect()).toBeNull();
  });

  it.each([
    ["sheets", () => sheetsPanel(true)],
    ["frames", () => framesPanel(true)],
    ["past", () => pastPanel(historyEntry())],
  ] as const)("is not rendered for the %s panel", (name, panel) => {
    show({ name: name.split(",")[0], path: "/d/a.csv", inputs: [], results: [], entry: historyEntry() }, panel());
    expect(document.querySelector(".filehead")).toBeTruthy();
    expect(inspect()).toBeNull();
  });

  it("is not rendered for a file panel outside the window shell", () => {
    render(filePanel(PHASES.ready));
    expect(inspect()).toBeNull();
  });
});
