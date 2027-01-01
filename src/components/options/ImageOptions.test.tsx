import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { ImageOptions } from "./ImageOptions";
import { IMAGE_QUALITY_MAX, IMAGE_QUALITY_MIN } from "../../formats";
import { makeTranslator } from "../../i18n";
import type { ImageOptions as ImageOptionsValue } from "../../state";

afterEach(cleanup);

const t = makeTranslator("en");
const OPTIONS: ImageOptionsValue = { quality: 80, lossless: false, stripMetadata: true };

function renderOptions(target: string | string[], options: ImageOptionsValue = OPTIONS) {
  const setOptions = vi.fn();
  render(
    <ImageOptions
      target={target}
      options={options}
      setOptions={setOptions}
    />,
  );
  return { setOptions };
}

describe("ImageOptions quality control", () => {
  it("is enabled and named by the normal label alone for jpg, the one target that reads it", () => {
    renderOptions("jpg");
    const slider = screen.getByRole<HTMLInputElement>("slider", { name: t("imageQuality", { min: IMAGE_QUALITY_MIN, max: IMAGE_QUALITY_MAX }) });
    expect(slider.disabled).toBe(false);
    expect(slider.value).toBe(String(OPTIONS.quality));
  });

  it("is disabled and named by an ignored label alone for a target that doesn't read it", () => {
    renderOptions("png");
    const slider = screen.getByRole<HTMLInputElement>("slider", { name: t("imageQualityIgnored", { format: "PNG" }) });
    expect(slider.disabled).toBe(true);
  });

  it("clamps and merges a quality change into the existing options", () => {
    const { setOptions } = renderOptions("jpg", OPTIONS);
    fireEvent.change(screen.getByRole("slider"), { target: { value: "999" } });
    expect(setOptions).toHaveBeenCalledWith({ ...OPTIONS, quality: IMAGE_QUALITY_MAX });
  });
});

describe("ImageOptions PNG compression", () => {
  const compression = () => screen.getByRole<HTMLSelectElement>("combobox", { name: t("pngPreset") });

  it.each([
    ["Fast, larger file", undefined, "best"],
    ["Balanced", "default", undefined],
    ["Smallest file, slower", "best", undefined],
  ])("asks the converter for %s as %s", (label, sent, before) => {
    const { setOptions } = renderOptions("png", { ...OPTIONS, pngPreset: before });
    const choice = within(compression()).getByRole<HTMLOptionElement>("option", { name: label });
    fireEvent.change(compression(), { target: { value: choice.value } });
    expect(setOptions).toHaveBeenCalledExactlyOnceWith({ ...OPTIONS, pngPreset: sent });
  });

  it("names the preselected choice after the file it writes", () => {
    renderOptions("png");
    expect(compression().selectedOptions[0].textContent).toBe("Fast, larger file");
  });
});

describe("ImageOptions lossless control", () => {
  it("is enabled and reflects the option for a target with a lossless mode", () => {
    renderOptions("png", { ...OPTIONS, lossless: true });
    const checkbox = screen.getByRole("checkbox", { name: t("imageLossless") }) as HTMLInputElement;
    expect(checkbox.disabled).toBe(false);
    expect(checkbox.checked).toBe(true);
  });

  it("is disabled and forced unchecked for jpg, even if the stored option is true", () => {
    renderOptions("jpg", { ...OPTIONS, lossless: true });
    const checkbox = screen.getByRole("checkbox", {
      name: t("imageLosslessUnavailable", { format: "JPG" }),
    }) as HTMLInputElement;
    expect(checkbox.disabled).toBe(true);
    expect(checkbox.checked).toBe(false);
  });

  it("merges a lossless change into the existing options", () => {
    const { setOptions } = renderOptions("png", { ...OPTIONS, lossless: false });
    fireEvent.click(screen.getByRole("checkbox", { name: t("imageLossless") }));
    expect(setOptions).toHaveBeenCalledWith({ ...OPTIONS, lossless: true });
  });
});

describe("ImageOptions for the targets of a folder", () => {
  const quality = () => screen.getByRole<HTMLInputElement>("slider");
  const lossless = () => screen.getByRole<HTMLInputElement>("checkbox");
  const compression = () => screen.queryByRole("combobox", { name: t("pngPreset") });

  it.each([
    ["png", "jpg"],
    ["jpg", "png"],
  ])("offers what any of them reads, in either order: %s and %s", (...targets) => {
    renderOptions(targets, { ...OPTIONS, lossless: true });
    expect(quality().disabled).toBe(false);
    expect(compression()).not.toBeNull();
    expect([lossless().disabled, lossless().checked]).toEqual([true, false]);
  });

  it("offers to keep every pixel when all of them can", () => {
    renderOptions(["webp", "tiff"], { ...OPTIONS, lossless: true });
    expect([lossless().disabled, lossless().checked]).toEqual([false, true]);
    expect(quality().disabled).toBe(true);
    expect(compression()).toBeNull();
  });
});

describe("ImageOptions camera and location data", () => {
  it("offers no choice about it, because it is never carried", () => {
    renderOptions("jpg");
    expect(screen.getAllByRole("checkbox")).toHaveLength(1);
    expect(screen.queryByText(/EXIF/)).toBeNull();
  });
});
