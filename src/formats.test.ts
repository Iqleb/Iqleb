import { describe, expect, it } from "vitest";
import { makeTranslator } from "./i18n";
import {
  ALL_TARGETS,
  COMPRESSION_EXTENSIONS,
  DECOMPRESSED_INPUT_EXTENSIONS,
  EXT_TO_FORMAT,
  INPUT_EXTENSIONS,
  TARGETS,
  clampImageQuality,
  clampRowGroupSize,
  clampZstdLevel,
  compressionWrapperRefused,
  familyOf,
  formatExtension,
  formatName,
  formatShortName,
  hasSupportedExtension,
  IMAGE_QUALITY_DEFAULT,
  IMAGE_QUALITY_MAX,
  IMAGE_QUALITY_MIN,
  isDelimitedPath,
  isImageTarget,
  pathFormat,
  ROW_GROUP_SIZE_DEFAULT,
  ROW_GROUP_SIZE_MAX,
  ROW_GROUP_SIZE_MIN,
  supportsLossless,
  targetsFor,
  usesQuality,
  ZSTD_DEFAULT_LEVEL,
  ZSTD_MAX_LEVEL,
  ZSTD_MIN_LEVEL,
} from "./formats";

describe("familyOf", () => {
  it("reads the family of a registered target", () => {
    expect(familyOf("png")).toBe("image");
    expect(familyOf("docx")).toBe("document");
  });

  it("falls back to tabular for an unregistered target", () => {
    expect(familyOf("not-a-real-format")).toBe("tabular");
  });
});

describe("isImageTarget", () => {
  it("is true for a picture and false for data or an unregistered target", () => {
    expect(isImageTarget("png")).toBe(true);
    expect(isImageTarget("parquet")).toBe(false);
    expect(isImageTarget("not-a-real-format")).toBe(false);
  });
});

describe("clampImageQuality", () => {
  it("passes an in-range value through, rounded to the nearest integer", () => {
    expect(clampImageQuality(50)).toBe(50);
    expect(clampImageQuality("50")).toBe(50);
    expect(clampImageQuality(50.4)).toBe(50);
    expect(clampImageQuality(50.6)).toBe(51);
  });

  it("clamps below the minimum and above the maximum", () => {
    expect(clampImageQuality(IMAGE_QUALITY_MIN - 1)).toBe(IMAGE_QUALITY_MIN);
    expect(clampImageQuality(-100)).toBe(IMAGE_QUALITY_MIN);
    expect(clampImageQuality(IMAGE_QUALITY_MAX + 1)).toBe(IMAGE_QUALITY_MAX);
    expect(clampImageQuality(9999)).toBe(IMAGE_QUALITY_MAX);
  });

  it("falls back to the default for a non-numeric string", () => {
    expect(clampImageQuality("abc")).toBe(IMAGE_QUALITY_DEFAULT);
    expect(clampImageQuality("NaN")).toBe(IMAGE_QUALITY_DEFAULT);
    expect(clampImageQuality("Infinity")).toBe(IMAGE_QUALITY_DEFAULT);
  });

  it("treats an empty or blank string as zero rather than the default, so it clamps to the minimum", () => {
    expect(clampImageQuality("")).toBe(IMAGE_QUALITY_MIN);
    expect(clampImageQuality("   ")).toBe(IMAGE_QUALITY_MIN);
  });
});

describe("clampZstdLevel", () => {
  it("passes an in-range level through, rounded to the nearest integer", () => {
    expect(clampZstdLevel("7")).toBe(7);
    expect(clampZstdLevel("7.4")).toBe(7);
    expect(clampZstdLevel("7.6")).toBe(8);
  });

  it("clamps below the minimum and above the maximum", () => {
    expect(clampZstdLevel(String(ZSTD_MIN_LEVEL - 1))).toBe(ZSTD_MIN_LEVEL);
    expect(clampZstdLevel("0")).toBe(ZSTD_MIN_LEVEL);
    expect(clampZstdLevel(String(ZSTD_MAX_LEVEL + 1))).toBe(ZSTD_MAX_LEVEL);
    expect(clampZstdLevel("999")).toBe(ZSTD_MAX_LEVEL);
  });

  it("falls back to the default for a non-numeric string", () => {
    expect(clampZstdLevel("abc")).toBe(ZSTD_DEFAULT_LEVEL);
    expect(clampZstdLevel("Infinity")).toBe(ZSTD_DEFAULT_LEVEL);
  });

  it("treats an empty string as zero rather than the default, so it clamps to the minimum", () => {
    expect(clampZstdLevel("")).toBe(ZSTD_MIN_LEVEL);
  });
});

describe("clampRowGroupSize", () => {
  it("passes an in-range value through, rounded to the nearest integer", () => {
    expect(clampRowGroupSize(50_000)).toBe(50_000);
    expect(clampRowGroupSize("50000")).toBe(50_000);
    expect(clampRowGroupSize(50_000.4)).toBe(50_000);
    expect(clampRowGroupSize(50_000.6)).toBe(50_001);
  });

  it("clamps below the minimum and above the maximum", () => {
    expect(clampRowGroupSize(ROW_GROUP_SIZE_MIN - 1)).toBe(ROW_GROUP_SIZE_MIN);
    expect(clampRowGroupSize(0)).toBe(ROW_GROUP_SIZE_MIN);
    expect(clampRowGroupSize(-100)).toBe(ROW_GROUP_SIZE_MIN);
    expect(clampRowGroupSize(ROW_GROUP_SIZE_MAX + 1)).toBe(ROW_GROUP_SIZE_MAX);
    expect(clampRowGroupSize(20_000_000)).toBe(ROW_GROUP_SIZE_MAX);
  });

  it("falls back to the default for a non-numeric string", () => {
    expect(clampRowGroupSize("abc")).toBe(ROW_GROUP_SIZE_DEFAULT);
    expect(clampRowGroupSize("NaN")).toBe(ROW_GROUP_SIZE_DEFAULT);
    expect(clampRowGroupSize("Infinity")).toBe(ROW_GROUP_SIZE_DEFAULT);
  });

  it("treats an empty string as zero rather than the default, so it clamps to the minimum", () => {
    expect(clampRowGroupSize("")).toBe(ROW_GROUP_SIZE_MIN);
    expect(clampRowGroupSize("   ")).toBe(ROW_GROUP_SIZE_MIN);
  });
});

describe("supportsLossless", () => {
  it("is true for an image target that can hold every pixel and false for a lossy one or data", () => {
    expect(supportsLossless("png")).toBe(true);
    expect(supportsLossless("jpg")).toBe(false);
    expect(supportsLossless("parquet")).toBe(false);
  });
});

describe("usesQuality", () => {
  it("is true for jpg alone among every registered target", () => {
    expect(ALL_TARGETS.filter(usesQuality)).toEqual(["jpg"]);
  });
});

describe("formatExtension", () => {
  it("reads the trailing extension, lowercased, from any path style", () => {
    expect(formatExtension("report.csv")).toBe("csv");
    expect(formatExtension("report.CSV")).toBe("csv");
    expect(formatExtension("dir/report.CSV")).toBe("csv");
    expect(formatExtension("C:\\data\\report.CSV")).toBe("csv");
  });

  it("peels one recognized compression suffix to read the format underneath", () => {
    expect(formatExtension("report.csv.gz")).toBe("csv");
    expect(formatExtension("report.csv.GZ")).toBe("csv");
    expect(formatExtension("report.jsonl.zst")).toBe("jsonl");
  });

  it("only peels the outermost compression-shaped suffix, not a second one", () => {
    expect(formatExtension("report.zst.gz")).toBe("zst");
  });

  it("returns empty for a bare compression suffix with nothing underneath", () => {
    expect(formatExtension("archive.gz")).toBe("");
  });

  it("returns empty for a path with no extension at all", () => {
    expect(formatExtension("report")).toBe("");
    expect(formatExtension("")).toBe("");
  });

  it("reads the part after a leading dot as the extension, same as any other dot", () => {
    expect(formatExtension(".csv")).toBe("csv");
  });
});

describe("targetsFor", () => {
  it("returns the generated matrix entry for every known input format", () => {
    for (const format of Object.keys(TARGETS)) {
      expect(targetsFor(format)).toEqual(TARGETS[format]);
    }
  });

  it("falls back to a Parquet-only list for an unregistered format", () => {
    expect(targetsFor("not-a-real-format")).toEqual(["parquet"]);
  });

  it("registers both Markdown extensions with DOCX and plain-text as targets", () => {
    expect(INPUT_EXTENSIONS).toEqual(expect.arrayContaining(["md", "markdown"]));
    expect(targetsFor("markdown")).toEqual(["docx", "plain-text", "html", "epub", "odt"]);
    expect(targetsFor("txt")).not.toContain("docx");
    expect(targetsFor("plaintext")).toEqual(["docx", "markdown", "html", "epub", "odt"]);
    expect(ALL_TARGETS).not.toEqual(expect.arrayContaining(["md", "markdown", "pdf", "txt"]));
  });
});

describe("hasSupportedExtension", () => {
  it("is true for every registered input extension", () => {
    for (const ext of INPUT_EXTENSIONS) {
      expect(hasSupportedExtension(`file.${ext}`)).toBe(true);
    }
  });

  it("is true for a supported extension under a recognized compression suffix", () => {
    expect(hasSupportedExtension("data.csv.gz")).toBe(true);
  });

  it("is true for a .dat file, which is fixed-width text like a .fwf file", () => {
    expect(hasSupportedExtension("LEDGER.DAT")).toBe(true);
    expect(hasSupportedExtension("ledger.dat.gz")).toBe(false);
    expect(pathFormat("d/ledger.dat")).toBe("fwf");
  });

  it("is false for an unrecognized extension, and for a bare compression suffix", () => {
    expect(hasSupportedExtension("file.notareal")).toBe(false);
    expect(hasSupportedExtension("archive.gz")).toBe(false);
  });

  it("is false for a registered extension the engine will not decompress", () => {
    expect(hasSupportedExtension("source.parquet.gz")).toBe(false);
    expect(hasSupportedExtension("book.xlsx.zst")).toBe(false);
    expect(hasSupportedExtension("notes.pdf.bz2")).toBe(false);
  });
});

describe("compressionWrapperRefused", () => {
  it("matches the engine for every registered extension under every wrapper", () => {
    for (const ext of INPUT_EXTENSIONS) {
      const decompressed = DECOMPRESSED_INPUT_EXTENSIONS.includes(ext);
      for (const wrapper of COMPRESSION_EXTENSIONS) {
        expect(compressionWrapperRefused(`source.${ext}.${wrapper}`)).toBe(
          !decompressed,
        );
      }
      expect(compressionWrapperRefused(`source.${ext}`)).toBe(false);
    }
  });

  it("ignores case in both the wrapper and the inner extension", () => {
    expect(compressionWrapperRefused("SOURCE.PARQUET.GZ")).toBe(true);
    expect(compressionWrapperRefused("LEDGER.DAT.GZ")).toBe(true);
    expect(compressionWrapperRefused("SOURCE.CSV.GZ")).toBe(false);
  });

  it("leaves a bare compression suffix to the unrecognized-extension path", () => {
    for (const wrapper of COMPRESSION_EXTENSIONS) {
      expect(compressionWrapperRefused(`archive.${wrapper}`)).toBe(false);
    }
    expect(compressionWrapperRefused("report.zst.gz")).toBe(false);
  });

  it("is false for an unregistered inner extension under a wrapper", () => {
    expect(compressionWrapperRefused("mystery.notareal.gz")).toBe(false);
  });
});

describe("formatName", () => {
  const t = makeTranslator("en");

  it("names every input and output format instead of showing its token", () => {
    for (const token of [...new Set(Object.values(EXT_TO_FORMAT)), ...ALL_TARGETS]) {
      const name = formatName(token, t);
      expect(name, token).not.toBe(token);
      expect(name, token).not.toMatch(/^to /);
    }
  });

  it("uses the engine's labels and translates the generic ones", () => {
    expect(formatName("parquet", t)).toBe("Parquet");
    expect(formatName("xlsx", t)).toBe("Excel");
    expect(formatName("arrow", t)).toBe("Arrow IPC");
    expect(formatName("sqlite", t)).toBe("SQLite");
    expect(formatName("plain-text", t)).toBe("Plain text");
    expect(formatName("plain-text", makeTranslator("fr"))).toBe("Texte brut");
  });

  it.each([
    ["asciidoc", "AsciiDoc"],
    ["stata", "Stata"],
    ["vcard", "vCard"],
    ["icalendar", "iCalendar"],
    ["shapefile", "Shapefile"],
    ["geopackage", "GeoPackage"],
    ["oggvorbis", "Ogg Vorbis"],
    ["threegp", "3GP"],
    ["threeg2", "3G2"],
    ["mpegts", "MPEG-TS"],
    ["mpegps", "MPEG-PS"],
    ["targz", "TAR.GZ"],
    ["tarzst", "TAR.ZST"],
    ["tarxz", "TAR.XZ"],
    ["tarbz2", "TAR.BZ2"],
    ["sevenz", "7Z"],
  ])("writes %s as %s in both lengths", (token, written) => {
    expect(formatName(token, t)).toBe(written);
    expect(formatShortName(token, t)).toBe(written);
  });

  it("writes a token in capitals only where the token is what files of the kind end with", () => {
    const capitals = [...new Set(Object.values(EXT_TO_FORMAT))].filter((token) => formatName(token, t) === token.toUpperCase());
    expect(capitals.filter((token) => !(INPUT_EXTENSIONS as readonly string[]).includes(token) && token !== "sevenz")).toEqual(["raw"]);
  });
});

describe("formatShortName", () => {
  const t = makeTranslator("en");

  it("is the one short name a format has in the window", () => {
    const names = ["docx", "xlsx", "xls", "pptx", "jpg", "jpeg", "vtt", "markdown", "plain-text", "ttf", "gz", "bz2"].map((token) => formatShortName(token, t));
    expect(names).toEqual(["DOCX", "XLSX", "XLS", "PPTX", "JPG", "JPG", "VTT", "Markdown", "Plain text", "TTF", "GZ", "BZ2"]);
  });

  it("leaves the long name to the File tab and to typing in the target list", () => {
    const sources = import.meta.glob<string>(["./**/*.{ts,tsx}", "!./**/*.test.{ts,tsx}"], { query: "?raw", import: "default", eager: true });
    const users = Object.entries(sources).filter(([, text]) => /\bformatName\b/.test(text)).map(([path]) => path);
    expect(users.sort()).toEqual(["./components/bar/TargetList.tsx", "./components/inspect/FileTab.tsx", "./formats.ts"]);
  });
});

describe("names that match Object.prototype members", () => {
  const t = makeTranslator("en");
  const spellings = [
    "constructor",
    "toString",
    "valueOf",
    "hasOwnProperty",
    "__proto__",
    "isPrototypeOf",
    "propertyIsEnumerable",
    "toLocaleString",
  ];

  it.each(spellings)("treats the extension %s like an unknown extension", (name) => {
    expect(pathFormat(`b.${name}`)).toBeUndefined();
    expect(isDelimitedPath(`b.${name}`)).toBe(false);
    expect(hasSupportedExtension(`b.${name}`)).toBe(false);
  });

  it("treats upper-case spellings like their lower-case form", () => {
    expect(pathFormat("B.Constructor")).toBeUndefined();
    expect(isDelimitedPath("B.ToString")).toBe(false);
  });

  it.each(spellings)("falls back for the token %s", (name) => {
    expect(targetsFor(name)).toEqual(["parquet"]);
    expect(familyOf(name)).toBe("tabular");
    expect(formatName(name, t)).toBe(name.toUpperCase());
  });
});
