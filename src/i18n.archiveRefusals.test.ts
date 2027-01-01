import { describe, expect, it } from "vitest";
import { errorBody, errorTitle, LANGS, makeTranslator } from "./i18n";

const REFUSALS: Record<string, Record<string, string>> = {
  "archive-name-empty": { path: "a.zip", entry: "x" },
  "archive-name-length": { path: "a.zip", entry: "x", bytes: "5000", limit: "4096" },
  "archive-name-nul": { path: "a.zip", entry: "x" },
  "archive-name-absolute": { path: "a.zip", entry: "/x" },
  "archive-name-drive": { path: "a.zip", entry: "C:x" },
  "archive-name-parent": { path: "a.zip", entry: "../x" },
  "archive-name-duplicate": { path: "a.zip", entry: "x" },
  "archive-encrypted": { path: "a.zip", entry: "x" },
  "archive-encrypted-headers": { path: "a.7z" },
  "archive-multi-volume": { path: "a.zip" },
  "archive-self-extracting": { path: "a.exe" },
  "archive-entry-limit": { path: "a.zip", limit: "1000000" },
  "archive-total-limit": { path: "a.zip", size: "70.0 GiB", limit: "64.0 GiB" },
  "archive-entry-ratio": { path: "a.zip", entry: "x", size: "100.0 MiB", ceiling: "64.0 MiB" },
  "archive-size-mismatch": { path: "a.zip", entry: "x", declared: "10", actual: "3" },
  "archive-hardlink-limit": { path: "a.tar", entry: "x", size: "300.0 MiB", limit: "256.0 MiB" },
  "archive-hardlink-target": { path: "a.tar", entry: "x" },
  "archive-symlink-unsupported": { output: "o.zip", format: "zip", entry: "x" },
  "archive-needs-memory": { path: "a.zip", size: "2.0 GiB", limit: "1.0 GiB" },
  "archive-disk-space": { output: "o.tar", size: "2.0 GiB", available: "1.0 GiB" },
  "archive-same-format": { output: "o.tar", format: "tar" },
  "archive-level-unsupported": { output: "o.tar", format: "tar" },
  "archive-level-range": { output: "o.tar.gz", level: "23", min: "0", max: "9" },
  "archive-cab-span": { path: "a.cab" },
  "archive-single-entry": { path: "a.zip", output: "o.gz", format: "gz" },
  "archive-not-regular-file": { path: "a.tar", output: "o.gz", format: "gz", entry: "dir/" },
  "archive-no-entries": { path: "a.zip", output: "o.gz", format: "gz" },
};

const RAW = "RAW ENGLISH SENTENCE";

function body(lang: (typeof LANGS)[number]["code"], refusal: string, over: Record<string, string> = {}) {
  return errorBody(makeTranslator(lang), {
    kind: "archive-refused",
    message: RAW,
    fields: { refusal, message: RAW, ...REFUSALS[refusal], ...over },
  });
}

describe.each(LANGS.map((language) => language.code))("archive refusals in %s", (lang) => {
  it.each(Object.keys(REFUSALS))("words %s without the raw sentence or a stray placeholder", (refusal) => {
    const text = body(lang, refusal);
    expect(text).not.toContain(RAW);
    expect(text).not.toMatch(/[{}]/);
  });

  it("words a growing entry as more than declared", () => {
    const text = body(lang, "archive-size-mismatch", { declared: "3", actual: "4" });
    expect(text).not.toContain(RAW);
    expect(text).not.toMatch(/[{}]/);
    expect(text).not.toBe(body(lang, "archive-size-mismatch", { declared: "3", actual: "2" }));
  });

  it("titles archive-refused apart from the generic fallback", () => {
    const t = makeTranslator(lang);
    expect(errorTitle(t, "archive-refused")).not.toBe(t("errorInternal"));
  });

  it("falls back to the engine sentence for a refusal it has no wording for", () => {
    expect(body(lang, "archive-unheard-of")).toBe(RAW);
  });
});

describe("archive refusal numbers and names", () => {
  it("groups counts with the separators of the language", () => {
    expect(body("en", "archive-entry-limit")).toContain("1,000,000");
    expect(body("fr", "archive-entry-limit").replace(/\s/g, " ")).toContain("1 000 000");
  });

  it("keeps the English sentence of the CLI in English", () => {
    expect(body("en", "archive-encrypted")).toBe(
      "'a.zip' has an encrypted entry ('x'). Iqleb does not handle passwords; decrypt the archive with the tool that made it, then convert it.",
    );
    expect(body("en", "archive-level-range")).toBe("Can’t write 'o.tar.gz': compression level 23 is outside the 0 to 9 its format accepts.");
  });

  it("never formats an all-digit entry name as a number", () => {
    expect(body("en", "archive-encrypted", { entry: "1234567" })).toContain("('1234567')");
  });

  it("shows formats in capitals", () => {
    expect(body("en", "archive-same-format")).toContain("same TAR archive");
  });

  it("isolates file names, entry names and sizes in Arabic", () => {
    expect(body("ar", "archive-entry-ratio")).toContain("⁦a.zip⁩");
    expect(body("ar", "archive-entry-ratio")).toContain("⁦x⁩");
    expect(body("ar", "archive-entry-ratio")).toContain("⁦100.0 MiB⁩");
  });

  it("shows bidirectional controls in a name as visible text", () => {
    expect(body("en", "archive-encrypted", { entry: "a‮b.txt" })).toContain("<U+202E>");
    expect(body("en", "archive-disk-space", { output: "a‮b.tar" })).toContain("<U+202E>");
  });
});
