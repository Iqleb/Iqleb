import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import type { Preset } from "../../presets";
import { settingsControl } from "../../testing/settingsControl";
import { PresetsPage, type PresetsControl } from "./PresetsPage";

const t = makeTranslator("en");
const archive: Preset = { id: "a", name: "Archive", target: "parquet", options: { kind: "tabular", codec: "zstd", zstdLevel: 9, rowGroupSize: 1024 } };
const web: Preset = { id: "w", name: "Web", target: "webp", options: { kind: "image", quality: 80, lossless: false, stripMetadata: true } };

function show(over: Partial<PresetsControl> = {}) {
  const control: PresetsControl = {
    ...settingsControl().presets,
    list: [archive, web],
    onSave: vi.fn(() => ({ id: "new" })),
    onRename: vi.fn(() => null),
    onDelete: vi.fn(),
    onChoose: vi.fn(() => ({ ok: true as const, target: "parquet", options: archive.options })),
    onOpenWith: vi.fn(),
    ...over,
  };
  render(
    <I18nContext.Provider value={t}>
      <PresetsPage {...control} />
    </I18nContext.Provider>,
  );
  return control;
}

const item = (id: string) => document.querySelector<HTMLElement>(`[data-preset="${id}"]`)!;
const button = (id: string, name: string) => item(id).querySelector<HTMLButtonElement>(`[data-do="${name}"]`)!;
const status = () => screen.getByRole("status").textContent;

afterEach(cleanup);

describe("Presets page", () => {
  it("lists each preset with its target and three named actions", () => {
    show();
    const rows = within(screen.getByRole("list", { name: t("startPresets") })).getAllByRole("listitem");
    expect(rows.map((row) => row.querySelector(".presetlist__name")!.textContent)).toEqual(["ArchiveParquet", "WebWebP"]);
    expect(within(rows[0]).getAllByRole("button").map((control) => control.getAttribute("aria-label"))).toEqual([
      t("presetApplyNamed", { name: "Archive" }),
      t("presetRenameNamed", { name: "Archive" }),
      t("presetDeleteNamed", { name: "Archive" }),
    ]);
  });

  it("says where presets come from when there are none", () => {
    show({ list: [] });
    expect(screen.queryByRole("list")).toBeNull();
    expect(screen.getByText(t("presetsEmpty"))).toBeTruthy();
  });

  it("opens a file with a preset when no file is open", () => {
    const control = show();
    fireEvent.click(button("w", "apply"));
    expect(control.onOpenWith).toHaveBeenCalledExactlyOnceWith(web);
    expect(control.onChoose).not.toHaveBeenCalled();
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("applies a preset to the open file and says so", () => {
    const control = show({ offered: ["parquet", "xlsx"] });
    fireEvent.click(button("a", "apply"));
    expect(control.onChoose).toHaveBeenCalledExactlyOnceWith("a", ["parquet", "xlsx"]);
    expect(status()).toBe(t("presetApplied", { name: "Archive" }));
  });

  it("adds what an applied preset changes for new text files", () => {
    show({
      offered: ["parquet"],
      onChoose: () => ({ ok: true, target: "parquet", options: archive.options, columnTypesDefault: "text" }),
    });
    fireEvent.click(button("a", "apply"));
    expect(status()).toBe(`${t("presetApplied", { name: "Archive" })} ${t("presetImportText")}`);
  });

  it("explains a preset that cannot apply and changes nothing", () => {
    show({ offered: ["jpg"], onChoose: () => ({ ok: false, problem: "target-not-offered" }) });
    fireEvent.click(button("a", "apply"));
    expect(status()).toBe(t("presetTargetNotOffered", { name: "Archive", target: "Parquet" }));
  });

  it("saves the current settings under a name while a file is open", () => {
    const control = show({ offered: ["parquet"] });
    const name = screen.getByRole("textbox", { name: t("presetName") }) as HTMLInputElement;
    fireEvent.change(name, { target: { value: " Monthly " } });
    fireEvent.click(screen.getByRole("button", { name: t("presetSave") }));
    expect(control.onSave).toHaveBeenCalledExactlyOnceWith(" Monthly ");
    expect(status()).toBe(t("presetSaved", { name: "Monthly" }));
    expect(name.value).toBe("");
  });

  it("marks the name field when a new name is empty or taken, and clears the mark on typing", () => {
    for (const problem of ["empty", "taken"] as const) {
      show({ offered: ["parquet"], onSave: () => ({ problem }) });
      const name = screen.getByRole("textbox", { name: t("presetName") });
      fireEvent.click(screen.getByRole("button", { name: t("presetSave") }));
      expect(status()).toBe(t(problem === "empty" ? "presetNameEmpty" : "presetNameTaken"));
      expect(name.getAttribute("aria-invalid")).toBe("true");
      expect(name.getAttribute("aria-describedby")).toBe(screen.getByRole("status").id);
      fireEvent.change(name, { target: { value: "x" } });
      expect(name.getAttribute("aria-invalid")).toBeNull();
      expect(status()).toBe("");
      cleanup();
    }
  });

  it("renames in place with Enter and returns focus to the Rename button", async () => {
    const control = show();
    fireEvent.click(button("a", "rename"));
    const name = within(item("a")).getByRole("textbox", { name: t("presetName") });
    expect(document.activeElement).toBe(name);
    fireEvent.change(name, { target: { value: "Cold storage" } });
    expect(fireEvent.keyDown(name, { key: "Enter" })).toBe(false);
    expect(control.onRename).toHaveBeenCalledExactlyOnceWith("a", "Cold storage");
    expect(status()).toBe(t("presetRenamed", { name: "Cold storage" }));
    expect(within(item("a")).queryByRole("textbox")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(button("a", "rename")));
  });

  it("keeps the rename field open and marked when the new name is taken", () => {
    show({ onRename: () => "taken" });
    fireEvent.click(button("a", "rename"));
    fireEvent.click(button("a", "rename"));
    const name = within(item("a")).getByRole("textbox");
    expect(name.getAttribute("aria-invalid")).toBe("true");
    expect(status()).toBe(t("presetNameTaken"));
  });

  it("takes the mark and its sentence away when another preset is renamed instead", () => {
    show({ onRename: vi.fn(() => "taken" as const) });
    fireEvent.click(button("a", "rename"));
    fireEvent.click(button("a", "rename"));
    expect(status()).toBe(t("presetNameTaken"));
    fireEvent.click(button("w", "rename"));
    const field = item("w").querySelector("input")!;
    expect(field.hasAttribute("aria-invalid")).toBe(false);
    expect(field.hasAttribute("aria-describedby")).toBe(false);
    expect(status()).toBe("");
  });

  it("gives up a rename on Escape without closing the panel around it", async () => {
    const control = show();
    const onWindow = vi.fn();
    window.addEventListener("keydown", onWindow);
    fireEvent.click(button("a", "rename"));
    fireEvent.keyDown(within(item("a")).getByRole("textbox"), { key: "Escape" });
    window.removeEventListener("keydown", onWindow);
    expect(onWindow).not.toHaveBeenCalled();
    expect(control.onRename).not.toHaveBeenCalled();
    expect(within(item("a")).queryByRole("textbox")).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(button("a", "rename")));
  });

  it.each(["Enter", "Escape"])("leaves the %s of a text composition to the field", (key) => {
    const control = show();
    fireEvent.click(button("a", "rename"));
    const field = screen.getByRole("textbox", { name: t("presetName") });
    fireEvent.keyDown(field, { key, isComposing: true });
    expect(control.onRename).not.toHaveBeenCalled();
    expect(screen.getByRole("textbox", { name: t("presetName") })).toBe(field);
    fireEvent.keyDown(field, { key });
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(control.onRename).toHaveBeenCalledTimes(key === "Enter" ? 1 : 0);
  });

  it("deletes a preset, says so and keeps focus on the page", async () => {
    const control = show();
    fireEvent.click(button("w", "delete"));
    expect(control.onDelete).toHaveBeenCalledExactlyOnceWith("w");
    expect(status()).toBe(t("presetDeleted", { name: "Web" }));
    await waitFor(() => expect(document.activeElement).toBe(button("a", "apply")));
  });

  it("says that a newer version hid the presets, never that there are none, and offers no form that can’t save", () => {
    show({ list: [], newer: true, offered: ["parquet"] });
    expect(screen.queryByText(t("presetsEmpty"))).toBeNull();
    expect(screen.getByText(t("presetsNewer")).closest("[role=status]")).toBeNull();
    expect(screen.queryByRole("button", { name: t("presetSave") })).toBeNull();
    expect(screen.queryByRole("textbox")).toBeNull();
  });

  it("says once that presets could not be read, and keeps the status line for the last action", () => {
    show({ dropped: 2, offered: ["parquet"], onSave: () => ({ problem: "taken" }) });
    expect(status()).toBe("");
    const dropped = screen.getByText(t("presetsDropped", { count: 2 }));
    fireEvent.click(screen.getByRole("button", { name: t("presetSave") }));
    expect(status()).toBe(t("presetNameTaken"));
    expect(dropped.isConnected).toBe(true);
    fireEvent.click(button("w", "delete"));
    expect(status()).toBe(t("presetDeleted", { name: "Web" }));
  });

  it("says both that presets could not be read and that a newer version hid the rest", () => {
    show({ list: [], dropped: 2, newer: true });
    expect([...document.querySelectorAll("p.set__sub:not([role])")].map((line) => line.textContent)).toEqual([
      t("presetsNewer"),
      t("presetsDropped", { count: 2 }),
    ]);
    expect(status()).toBe("");
  });
});
