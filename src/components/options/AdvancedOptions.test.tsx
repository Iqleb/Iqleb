import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { AdvancedOptions } from "./AdvancedOptions";
import {
  CODECS,
  ROW_GROUP_SIZE_DEFAULT,
  ROW_GROUP_SIZE_MAX,
  ROW_GROUP_SIZE_MIN,
  ZSTD_MAX_LEVEL,
  ZSTD_MIN_LEVEL,
} from "../../formats";
import { makeTranslator } from "../../i18n";

afterEach(cleanup);

const t = makeTranslator("en");

function renderOptions(over: Partial<Parameters<typeof AdvancedOptions>[0]> = {}) {
  const props = {
    codec: "snappy",
    setCodec: vi.fn(),
    zstdLevel: "12",
    setZstdLevel: vi.fn(),
    rowGroupSize: String(ROW_GROUP_SIZE_DEFAULT),
    setRowGroupSize: vi.fn(),
    ...over,
  };
  render(<AdvancedOptions {...props} />);
  return props;
}

describe("AdvancedOptions codec select", () => {
  it("lists every codec and hides the zstd level field for a non-zstd codec", () => {
    renderOptions({ codec: "snappy" });
    const select = screen.getByRole("combobox") as HTMLSelectElement;
    expect(select.value).toBe("snappy");
    expect([...select.options].map((o) => o.value)).toEqual([...CODECS]);
    expect(
      screen.queryByLabelText(
        t("zstdLevel", { min: ZSTD_MIN_LEVEL, max: ZSTD_MAX_LEVEL }),
      ),
    ).toBeNull();
  });

  it("reports a codec change through setCodec", () => {
    const props = renderOptions({ codec: "snappy" });
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "gzip" } });
    expect(props.setCodec).toHaveBeenCalledWith("gzip");
  });
});

describe("AdvancedOptions zstd level field", () => {
  it("shows the field, with its bounds in the label, only when the codec is zstd", () => {
    renderOptions({ codec: "zstd", zstdLevel: "12" });
    const level = screen.getByLabelText(
      t("zstdLevel", { min: ZSTD_MIN_LEVEL, max: ZSTD_MAX_LEVEL }),
    ) as HTMLInputElement;
    expect(level.value).toBe("12");
    expect(level.min).toBe(String(ZSTD_MIN_LEVEL));
    expect(level.max).toBe(String(ZSTD_MAX_LEVEL));
  });

  it("commits the raw value as it's typed, and only clamps on blur", () => {
    const props = renderOptions({ codec: "zstd", zstdLevel: "12" });
    const level = screen.getByLabelText(
      t("zstdLevel", { min: ZSTD_MIN_LEVEL, max: ZSTD_MAX_LEVEL }),
    );

    fireEvent.change(level, { target: { value: "999" } });
    expect(props.setZstdLevel).toHaveBeenCalledWith("999");
    expect(props.setZstdLevel).not.toHaveBeenCalledWith(String(ZSTD_MAX_LEVEL));

    fireEvent.blur(level, { target: { value: "999" } });
    expect(props.setZstdLevel).toHaveBeenLastCalledWith(String(ZSTD_MAX_LEVEL));
  });
});

describe("AdvancedOptions row group size field", () => {
  it("shows the field with its bounds in the label for any Parquet codec", () => {
    renderOptions({ codec: "snappy", rowGroupSize: "122880" });
    const field = screen.getByLabelText(
      t("rowGroupSize", { min: ROW_GROUP_SIZE_MIN, max: ROW_GROUP_SIZE_MAX }),
    ) as HTMLInputElement;
    expect(field.value).toBe("122880");
    expect(field.min).toBe(String(ROW_GROUP_SIZE_MIN));
    expect(field.max).toBe(String(ROW_GROUP_SIZE_MAX));
  });

  it("commits the raw value as it's typed, and clamps on blur", () => {
    const props = renderOptions({ rowGroupSize: "122880" });
    const field = screen.getByLabelText(
      t("rowGroupSize", { min: ROW_GROUP_SIZE_MIN, max: ROW_GROUP_SIZE_MAX }),
    );

    fireEvent.change(field, { target: { value: "500" } });
    expect(props.setRowGroupSize).toHaveBeenCalledWith("500");
    expect(props.setRowGroupSize).not.toHaveBeenCalledWith(String(ROW_GROUP_SIZE_MIN));

    fireEvent.blur(field, { target: { value: "500" } });
    expect(props.setRowGroupSize).toHaveBeenLastCalledWith(String(ROW_GROUP_SIZE_MIN));

    fireEvent.blur(field, { target: { value: "99999999" } });
    expect(props.setRowGroupSize).toHaveBeenLastCalledWith(String(ROW_GROUP_SIZE_MAX));
  });
});
