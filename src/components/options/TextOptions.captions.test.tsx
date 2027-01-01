import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TextOptions } from "./TextOptions";
import { NO_DIALECT, dialectArgs } from "../../state";
import { isCaptionFormat, textOptionCanFix } from "../../formats";
import { makeTranslator } from "../../i18n";
import type { AppError } from "../../ipc.generated";

afterEach(cleanup);

const t = makeTranslator("en");

describe("TextOptions for captions", () => {
  it("offers only the encoding, including the Arabic and Hebrew code pages", () => {
    render(<TextOptions dialect={NO_DIALECT} apply={vi.fn()} encodingOnly />);
    const select = screen.getByLabelText(t("inputEncoding")) as HTMLSelectElement;
    const values = [...select.options].map((option) => option.value);
    expect(values).toEqual(expect.arrayContaining(["windows-1256", "windows-1255", "iso-8859-6"]));
    expect(screen.queryByLabelText(t("delimiter"))).toBeNull();
    expect(screen.queryByLabelText(t("noHeader"))).toBeNull();
    expect(screen.queryByLabelText(t("settingColumnTypes"))).toBeNull();
  });

  it("passes the chosen encoding to the host as the input encoding", () => {
    const apply = vi.fn();
    render(<TextOptions dialect={NO_DIALECT} apply={apply} encodingOnly />);
    fireEvent.change(screen.getByLabelText(t("inputEncoding")), { target: { value: "windows-1256" } });
    expect(apply).toHaveBeenCalledWith({ ...NO_DIALECT, encoding: "windows-1256" });
    expect(dialectArgs({ ...NO_DIALECT, encoding: "windows-1256" }).encoding).toBe("windows-1256");
  });
});

describe("caption text option recovery", () => {
  const refusal = (detailTag: string): AppError => ({ kind: "invalid-data", message: "", fields: { detailTag } }) as AppError;

  it("recognises every subtitle and lyrics format", () => {
    expect(["srt", "vtt", "ass", "ssa", "lrc", "ttml", "sbv", "microdvd"].filter((format) => !isCaptionFormat(format))).toEqual([]);
    expect(isCaptionFormat("csv")).toBe(false);
  });

  it.each(["a.srt", "a.vtt", "a.ass", "a.ssa", "a.lrc", "a.ttml", "a.dfxp", "a.sbv", "a.sub"])(
    "opens the encoding choice for %s when it is not UTF-8",
    (name) => {
      expect(textOptionCanFix(name, refusal("not-utf8"))).toBe(true);
      expect(textOptionCanFix(name, refusal("not-utf8-delimited"))).toBe(true);
      expect(textOptionCanFix(name, refusal("other"))).toBe(false);
    },
  );
});
