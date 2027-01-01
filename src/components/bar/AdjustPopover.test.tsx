import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import type { SettingId } from "../../settingsRegistry";
import { DEFAULT_PDF_OPTIONS } from "../../state";
import { AdvancedOptions } from "../options/AdvancedOptions";
import { PdfOptions } from "../options/PdfOptions";
import { AdjustPopover, type SavePreset } from "./AdjustPopover";

const setCodec = vi.fn();
const setPdf = vi.fn();
const noop = () => {};

const settings = (
  <>
    <AdvancedOptions
      codec="zstd"
      setCodec={setCodec}
      zstdLevel="22"
      setZstdLevel={noop}
      rowGroupSize="122880"
      setRowGroupSize={noop}
    />
    <PdfOptions
      options={{ ...DEFAULT_PDF_OPTIONS, pageSize: "a4" }}
      setOptions={setPdf}
      tables={false}
      sheets={false}
      estimate={null}
    />
  </>
);

function show(over: Partial<Parameters<typeof AdjustPopover>[0]> = {}) {
  const props = {
    from: "TIFF",
    to: "PDF",
    rows: ["pageSize", "margin", "codec"] as SettingId[],
    set: ["pageSize"] as SettingId[],
    onReset: vi.fn(),
    onClose: vi.fn(),
    onSavePreset: vi.fn<SavePreset>(() => ({ id: "p1" })),
    ...over,
  };
  render(<AdjustPopover {...props}>{settings}</AdjustPopover>);
  return props;
}

const dialog = () => screen.getByRole("dialog", { name: "Settings for TIFF to PDF" });
const rows = (group: string) =>
  Array.from(within(dialog()).getByRole("group", { name: group }).querySelectorAll("[data-setting]"), (row) =>
    row.getAttribute("data-setting"),
  );

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("Adjust", () => {
  it("is a dismissable dialog named for the route", () => {
    show();
    expect(dialog().hasAttribute("data-dismissable")).toBe(true);
    expect(within(dialog()).getByRole("heading", { level: 2 }).textContent).toBe("Settings for TIFF → PDF");
  });

  it("groups the route's rows in registry order and leaves the others out", () => {
    show();
    expect(within(dialog()).getAllByRole("group").map((group) => group.getAttribute("aria-label"))).toEqual([
      "Page layout",
      "Output",
    ]);
    expect(rows("Page layout")).toEqual(["pageSize", "margin"]);
    expect(rows("Output")).toEqual(["codec"]);
    expect(dialog().querySelector('[data-setting="zstdLevel"]')).toBeNull();
    expect(dialog().querySelector("details")).toBeNull();
  });

  it("draws each row as its control alone, with no caption over the group and no sentence under the row", () => {
    show();
    expect(within(dialog()).queryByRole("heading", { level: 3 })).toBeNull();
    expect(dialog().querySelector(".adjust__group p")).toBeNull();
    expect(Array.from(dialog().querySelector('[data-setting="margin"]')!.children, (child) => child.tagName)).toEqual(["LABEL"]);
  });

  it("marks the row set by hand and says so in the label of its control", () => {
    show();
    const pageSize = dialog().querySelector('[data-setting="pageSize"]')!;
    expect(pageSize.hasAttribute("data-set")).toBe(true);
    expect(pageSize.querySelector("label > span")?.textContent).toBe("Page size, set by you");
    const margin = dialog().querySelector('[data-setting="margin"]')!;
    expect(margin.hasAttribute("data-set")).toBe(false);
    expect(margin.textContent).not.toContain("set by you");
  });

  it.each([
    ["en", "Set by you; the default is Original (the image’s own size)", "Set by you; the default is snappy"],
    ["ar", "بتحديدك؛ القيمة الافتراضية: \u2068الأصلي (حجم الصورة نفسها)\u2069", "بتحديدك؛ القيمة الافتراضية: \u2068snappy\u2069"],
    ["es", "Elegido por ti; el valor predeterminado es Original (el tamaño de la imagen)", "Elegido por ti; el valor predeterminado es snappy"],
    ["fr", "Choisi par vous\u202f; la valeur par défaut est Original (la taille de l’image)", "Choisi par vous\u202f; la valeur par défaut est snappy"],
  ] as const)("describes a control set by hand with its own default in %s", (lang, pageSize, codec) => {
    const translator = makeTranslator(lang);
    render(
      <I18nContext.Provider value={translator}>
        <AdjustPopover from="TIFF" to="PDF" rows={["pageSize", "margin", "codec"]} set={["pageSize", "codec"]} onReset={noop} onClose={noop}>
          {settings}
        </AdjustPopover>
      </I18nContext.Provider>,
    );
    const said = (id: string) => {
      const control = document.querySelector(`[data-setting="${id}"] :is(select, input)`)!;
      return document.getElementById(control.getAttribute("aria-describedby") ?? "")?.textContent;
    };
    expect(said("pageSize")).toBe(pageSize);
    expect(said("codec")).toBe(codec);
    expect(said("margin")).toBeUndefined();
  });

  it("puts Save as preset at the end of the foot, after the spacer", () => {
    show();
    const foot = dialog().querySelector(".adjust__foot")!;
    expect(foot.querySelector(".bar__grow + .tooltip-anchor > button")?.textContent).toBe("Save as preset");
    expect(foot.lastElementChild?.textContent).toBe("Save as preset");
  });

  it("drives the same controls the options use", () => {
    show();
    fireEvent.change(within(dialog().querySelector('[data-setting="codec"]') as HTMLElement).getByRole("combobox"), {
      target: { value: "gzip" },
    });
    expect(setCodec).toHaveBeenCalledWith("gzip");
    expect(document.activeElement).toBe(dialog().querySelector('[data-setting="pageSize"] select'));
  });

  it("offers Reset only while a setting is set by hand", () => {
    const { onReset } = show();
    expect(within(dialog()).getByRole("button", { name: "Reset" }).className).toBe("adjust__reset");
    fireEvent.click(within(dialog()).getByRole("button", { name: "Reset" }));
    expect(onReset).toHaveBeenCalledOnce();
    cleanup();
    show({ set: [] });
    expect(within(dialog()).queryByRole("button", { name: "Reset" })).toBeNull();
  });

  it("keeps Save as preset disabled until a setting is set by hand", () => {
    const { onSavePreset } = show({ set: [] });
    const save = within(dialog()).getByRole("button", { name: "Save as preset" });
    expect(save.getAttribute("aria-disabled")).toBe("true");
    expect(save.getAttribute("aria-keyshortcuts")).toBe("Control+S");
    fireEvent.click(save);
    expect(within(dialog()).queryByRole("textbox")).toBeNull();
    expect(onSavePreset).not.toHaveBeenCalled();
  });

  it("asks for a name, saves the preset and says so", () => {
    const { onSavePreset } = show();
    const save = within(dialog()).getByRole("button", { name: "Save as preset" });
    expect(save.hasAttribute("aria-disabled")).toBe(false);
    fireEvent.click(save);
    const name = within(dialog()).getByRole("textbox", { name: "Preset name" });
    expect(document.activeElement).toBe(name);
    fireEvent.change(name, { target: { value: " Print " } });
    expect(fireEvent.keyDown(name, { key: "Enter" })).toBe(false);
    expect(onSavePreset).toHaveBeenCalledWith(" Print ");
    expect(within(dialog()).getByRole("status").textContent).toBe("Saved preset “Print”.");
    expect(within(dialog()).queryByRole("textbox")).toBeNull();
  });

  it("opens on the name when asked to, and reports a name it cannot use", () => {
    show({ naming: true, onSavePreset: vi.fn<SavePreset>(() => ({ problem: "taken" })) });
    const name = within(dialog()).getByRole("textbox", { name: "Preset name" });
    expect(document.activeElement).toBe(name);
    fireEvent.click(within(dialog()).getByRole("button", { name: "Save as preset" }));
    expect(within(dialog()).getByRole("status").textContent).toBe("A preset with that name already exists.");
    expect(within(dialog()).getByRole("textbox", { name: "Preset name" })).toBeTruthy();
  });

  it("closes on Escape without letting the key reach the conversion", () => {
    const onWindow = vi.fn();
    window.addEventListener("keydown", onWindow);
    const { onClose } = show();
    fireEvent.keyDown(dialog(), { key: "Escape" });
    window.removeEventListener("keydown", onWindow);
    expect(onClose).toHaveBeenCalledOnce();
    expect(onWindow).not.toHaveBeenCalled();
  });

  it("says a fixed route has nothing to choose and draws no dead control", () => {
    show({ rows: [], set: [], onSavePreset: undefined });
    expect(within(dialog()).getByText("TIFF → PDF has nothing to choose.")).toBeTruthy();
    expect(within(dialog()).queryAllByRole("group")).toHaveLength(0);
    expect(within(dialog()).queryAllByRole("button")).toHaveLength(0);
  });
});
