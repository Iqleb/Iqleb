import { beforeEach, describe, expect, it, vi } from "vitest";
import type { AppError, AppInfo, FileSkip, PlannedFile } from "./ipc.generated";
import { appInfo } from "./platform";
import { errorOffer, planOffer, unsupportedOffer, updatePageUrl } from "./updateOffer";

vi.mock("./platform", async (load) => ({ ...(await load<typeof import("./platform")>()), appInfo: vi.fn() }));

const info = (installKind: string, updatePageUrl?: string) => vi.mocked(appInfo).mockReturnValue({ installKind, updatePageUrl } as AppInfo);
const error = (kind: string, fields: Record<string, string> = {}) => ({ kind, message: "", fields }) as AppError;
const skipped = (path: string, kind = "unknown-extension") => ({ path, bytes: 1, skip: { kind } as FileSkip }) as PlannedFile;

beforeEach(() => void info("other", "https://example.test/page"));

describe("the update page address", () => {
  it("is offered except from the Microsoft Store and without an address", () => {
    expect(updatePageUrl()).toBe("https://example.test/page");
    info("microsoft-store", "https://example.test/page");
    expect(updatePageUrl()).toBeUndefined();
    info("deb");
    expect(updatePageUrl()).toBeUndefined();
    vi.mocked(appInfo).mockReturnValue(null);
    expect(updatePageUrl()).toBeUndefined();
  });
});

describe("an unsupported file", () => {
  it.each([
    ["notes.xyz", "xyz"],
    ["/d/a.b/Report.XYZ", "xyz"],
    ["C:\\data\\a.q2x", "q2x"],
    ["old.DOC", "doc"],
    ["sales.pages", "pages"],
    ["x.abcdefghijklmnop", "abcdefghijklmnop"],
  ])("offers the extension of %s", (path, extension) => {
    expect(unsupportedOffer(path)).toEqual({ extension });
  });

  it.each(["notes", ".xyz", "/d/a.xyz/notes", "notes.", "a.123", "a.x-y", "a.abcdefghijklmnopq", "a.csv"])("offers a plain check for %s", (path) => {
    expect(unsupportedOffer(path)).toEqual({ extension: undefined });
  });

  it.each(["a.heic", "a.aac", "a.avif", "a.arw", "a.opus", ".doc"])("offers nothing for the refused format of %s", (path) => {
    expect(unsupportedOffer(path)).toBeNull();
  });
});

describe("an error", () => {
  it("takes the extension from the path, else the name", () => {
    expect(errorOffer(error("unsupported-input", { path: "/d/a.abc", name: "b.def" }))).toEqual({ extension: "abc" });
    expect(errorOffer(error("unsupported-input", { name: "b.def" }))).toEqual({ extension: "def" });
  });

  it.each([
    error("unsupported-compressed-input", { path: "a.xyz.gz" }),
    error("unsupported-parquet-column"),
    error("unsupported-arrow-column"),
    error("document-refused", { code: "unsupported-feature" }),
    error("document-refused", { code: "unsupported-content" }),
    error("document-refused", { code: "unsupported-encoding" }),
    error("invalid-data", { detailTag: "parquet-codec-unsupported" }),
    error("video-refused", { refusal: "video-container-unsupported" }),
  ])("offers a plain check for $kind $fields", (refused) => {
    expect(errorOffer(refused)).toEqual({});
  });

  it.each([
    error("internal"),
    error("read-failed", { path: "a.xyz" }),
    error("write-failed"),
    error("cancelled"),
    error("missing-addon", { name: "a.heic" }),
    error("unsupported-conversion"),
    error("unsupported-compressed-output"),
    error("document-refused", { code: "encrypted" }),
    error("invalid-data", { detailTag: "lossless-image-color-unsupported" }),
    error("unsupported-input", { name: "a.heic" }),
  ])("offers nothing for $kind $fields", (refused) => {
    expect(errorOffer(refused)).toBeNull();
  });
});

describe("a folder plan", () => {
  it("names the one extension its unsupported files share", () => {
    const files = [skipped("/d/a.xyz"), skipped("/d/b.XYZ"), skipped("/d/c.heic", "unsupported"), skipped("/d/d", "no-extension")];
    expect(planOffer(files)).toEqual({ extension: "xyz" });
  });

  it("offers a plain check for several extensions", () => {
    expect(planOffer([skipped("a.xyz"), skipped("b.doc", "unsupported")])).toEqual({});
  });

  it("offers nothing when no skipped file has an extension to ask about", () => {
    expect(planOffer([skipped("a.heic", "unsupported"), skipped("a.123"), skipped("a.xyz", "not-a-regular-file")])).toBeNull();
  });
});
