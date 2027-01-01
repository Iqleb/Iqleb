import { afterEach, describe, expect, it } from "vitest";
import { errorBody, errorTitle, makeTranslator } from "./i18n";
import { detectPlatform, setPlatform } from "./platform";
import { CODES } from "./testing/locales";

const PANE = "System Settings > Privacy & Security > Files and Folders";
const DENIED = "Operation not permitted (os error 1)";

const failed = (kind: string, detail: string, detailTag = "foreign") => ({
  kind,
  message: "engine text",
  fields: { path: "/Users/u/Downloads/orders.parquet", detail, detailTag },
});

const missing = (format: string) => ({ kind: "missing-addon", message: "engine text", fields: { path: "a.heic", format } });

afterEach(() => setPlatform(detectPlatform(navigator.userAgent)));

describe("an output macOS does not let Iqleb create", () => {
  it.each(["output-reservation-failed", "write-failed"])("points to the privacy settings for %s", (kind) => {
    setPlatform("macos");
    const body = errorBody(makeTranslator("en"), failed(kind, DENIED));
    expect(body).toContain("/Users/u/Downloads/orders.parquet");
    expect(body).toContain(PANE);
    expect(body).toContain("Save to");
  });

  it("points there when making the output folder was what failed", () => {
    setPlatform("macos");
    const error = failed("write-failed", `${DENIED}. Choose another output directory.`, "output-directory-reservation-failed");
    expect(errorBody(makeTranslator("en"), error)).toContain(PANE);
  });

  it.each(CODES)("names the file without an English remainder in %s", (lang) => {
    setPlatform("macos");
    const body = errorBody(makeTranslator(lang), failed("write-failed", DENIED));
    expect(body).toContain("orders.parquet");
    expect(body).toContain("Iqleb");
    expect(body).not.toContain("engine text");
    expect(body).not.toContain("os error");
  });

  it.each([
    ["macos", failed("write-failed", "Permission denied (os error 13)")],
    ["macos", failed("write-failed", `${DENIED}. The existing file can’t be replaced.`, "output-replace-refused")],
    ["linux", failed("write-failed", DENIED)],
    ["windows", failed("output-reservation-failed", "Incorrect function. (os error 1)")],
  ] as const)("says nothing of it on %s for another cause", (platform, error) => {
    setPlatform(platform);
    expect(errorBody(makeTranslator("en"), error)).not.toContain(PANE);
  });
});

describe("a file only an add-on converts, on macOS", () => {
  it.each(CODES)("never sends the user to a command line in %s", (lang) => {
    setPlatform("macos");
    for (const format of ["HEIC", "AAC"]) {
      const body = errorBody(makeTranslator(lang), missing(format));
      expect(body).toContain(format);
      expect(body).toContain("macOS");
      expect(body).not.toMatch(/iqleb addons|Linux/);
    }
  });

  it("offers Preview for a HEIC photo and nothing else", () => {
    setPlatform("macos");
    expect(errorBody(makeTranslator("en"), missing("HEIC"))).toContain("Open the photo in Preview");
    expect(errorBody(makeTranslator("en"), missing("AAC"))).not.toContain("Preview");
  });

  it("does not head the box with a need for an add-on that cannot be met", () => {
    const t = makeTranslator("en");
    setPlatform("macos");
    expect(errorTitle(t, "missing-addon", missing("HEIC").fields)).toBe("Iqleb doesn’t convert HEIC");
    setPlatform("linux");
    expect(errorTitle(t, "missing-addon", missing("HEIC").fields)).toBe("Needs an add-on");
  });

  it("keeps the command line on the other platforms", () => {
    setPlatform("linux");
    expect(errorBody(makeTranslator("en"), missing("HEIC"))).toContain("iqleb addons");
  });
});

describe("a file macOS could not open", () => {
  const refused = { kind: "no-application", message: "engine text", fields: {} };

  it.each(CODES)("does not send a Mac user to desktop file settings in %s", (lang) => {
    setPlatform("macos");
    const body = errorBody(makeTranslator(lang), refused);
    setPlatform("linux");
    expect(body).not.toBe(errorBody(makeTranslator(lang), refused));
    expect(body).not.toContain("engine text");
  });

  it("points to Finder and Open With", () => {
    setPlatform("macos");
    const body = errorBody(makeTranslator("en"), refused);
    expect(body).toContain("Show in Finder");
    expect(body).toContain("Open With");
    expect(body).not.toContain("wrote");
  });
});
