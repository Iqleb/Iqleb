import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

import { I18nContext } from "../hooks/useI18n";
import { makeTranslator } from "../i18n";
import type { DesktopInspection } from "../ipc.generated";
import type { Phase } from "../state";
import { defaults, inspection, picture } from "../testing/inspection";
import { settingsControl } from "../testing/settingsControl";
import { AppShell } from "./AppShell";
import { filePanel } from "../testing/stagePanels";

HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) {
  this.setAttribute("open", "");
};

const t = makeTranslator("en");
const noop = () => {};
const csv = inspection({
  columns: [{ name: "id", type: "integer", stats: { nullCount: 0, min: "1", max: "2", distinct: 2, distinctExact: true } }],
  rowCount: 2,
  sample: [["1"], ["2"]],
});
const tiff = inspection({ format: "tiff", family: "image", image: picture });

function open(info: DesktopInspection, target: string) {
  const values = defaults();
  const phase = { name: "ready" as const, path: `C:/data/orders.${info.format}`, info, sheet: null };
  render(
    <I18nContext.Provider value={t}>
      <AppShell phase={phase} dragging={false} target={target} settings={settingsControl()} onOpen={noop} onOpenFolder={noop} onNew={noop}>
        {filePanel(phase, {}, {
          target,
          codec: values.codec,
          image: values.image,
          pdf: values.pdf,
          dialect: values.dialect,
          savePreset: () => ({ id: "p1" }),
          onAgain: undefined,
        })}
      </AppShell>
    </I18nContext.Provider>,
  );
}

const search = () => fireEvent.keyDown(window, { key: "k", code: "KeyK", ctrlKey: true });
const input = () => screen.getByRole("combobox", { name: t("searchPlaceholder") }) as HTMLInputElement;
const choose = (query: string) => {
  search();
  fireEvent.change(input(), { target: { value: query } });
  fireEvent.keyDown(input(), { key: "Enter", code: "Enter" });
};
const adjust = () => document.querySelector<HTMLElement>(".adjust[role=dialog]");
const planLine = () => document.querySelector<HTMLButtonElement>("button.planline")!;

afterEach(() => {
  cleanup();
  Reflect.deleteProperty(HTMLElement.prototype, "checkVisibility");
});

describe("the plan line's settings from the search", () => {
  it("opens Adjust on the option the plan line showed, with the keyboard alone", () => {
    open(csv, "parquet");
    expect(Array.from(planLine().querySelectorAll(".planline__part"), (part) => part.textContent)).toEqual([
      "snappy compression",
      "Next to the original",
    ]);
    choose("conversion settings");
    expect(screen.queryByRole("dialog", { name: t("search") })).toBeNull();
    const dialog = adjust()!;
    expect(dialog.getAttribute("aria-label")).toBe("Settings for CSV to Parquet");
    expect(dialog.contains(document.activeElement)).toBe(true);
    const compression = dialog.querySelector<HTMLElement>('[data-setting="codec"]')!;
    expect(within(compression).getByRole("combobox")).toBeTruthy();
    expect(compression.closest("[role=group]")?.getAttribute("aria-label")).toBe("Output");
  });

  it("reaches both page settings of an image printed to PDF", () => {
    open(tiff, "pdf");
    choose("conversion settings");
    const rows = Array.from(adjust()!.querySelectorAll("[data-setting]"), (row) => row.getAttribute("data-setting"));
    expect(rows).toEqual(expect.arrayContaining(["pageSize", "margin"]));
  });

  it("gives focus back to the plan line on Esc while the line is drawn", () => {
    open(csv, "parquet");
    choose("conversion settings");
    fireEvent.keyDown(document.activeElement!, { key: "Escape", code: "Escape" });
    expect(adjust()).toBeNull();
    expect(document.activeElement).toBe(planLine());
  });

  it("gives focus to Convert on Esc where the stage is too narrow to draw the line", () => {
    HTMLElement.prototype.checkVisibility = function (this: HTMLElement) {
      return !this.matches(".planline");
    };
    open(csv, "parquet");
    choose("conversion settings");
    expect(adjust()!.contains(document.activeElement)).toBe(true);
    fireEvent.keyDown(document.activeElement!, { key: "Escape", code: "Escape" });
    expect(adjust()).toBeNull();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Convert" }));
  });

  it("is not offered when no plan line is open", () => {
    render(
      <I18nContext.Provider value={t}>
        <AppShell phase={{ name: "idle" } as Phase} dragging={false} settings={settingsControl()} onOpen={noop} onOpenFolder={noop} onNew={noop}>
          {null}
        </AppShell>
      </I18nContext.Provider>,
    );
    search();
    fireEvent.change(input(), { target: { value: "conversion settings" } });
    expect(screen.queryByRole("option", { name: /Conversion settings/ })).toBeNull();
  });
});
