import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { COMMAND_LOAD_SETTINGS, COMMAND_SAVE_SETTINGS } from "../ipc.generated";
import {
  IMAGE_QUALITY_DEFAULT,
  ROW_GROUP_SIZE_DEFAULT,
  ROW_GROUP_SIZE_MAX,
  ROW_GROUP_SIZE_MIN,
  ZSTD_DEFAULT_LEVEL,
} from "../formats";
import { PRESETS_VERSION } from "../presets";
import { DEFAULT_IMAGE_OPTIONS, useSettings } from "./useSettings";
import { deferred } from "../testing/deferred";

function mockBackend(load: Promise<Record<string, unknown>>) {
  mocks.invoke.mockImplementation((command: string) =>
    command === COMMAND_LOAD_SETTINGS ? load : Promise.resolve(undefined),
  );
}

function saveCalls() {
  return mocks.invoke.mock.calls.filter(([command]) => command === COMMAND_SAVE_SETTINGS);
}

beforeEach(() => {
  mocks.invoke.mockReset();
  window.localStorage.clear();
  document.documentElement.removeAttribute("data-theme");
});

afterEach(cleanup);

describe("useSettings load", () => {
  it("hydrates target, codec, zstd level, row group size, image options, and language independently", async () => {
    mockBackend(
      Promise.resolve({
        target: "csv",
        codec: "gzip",
        zstdLevel: 5,
        rowGroupSize: 50_000,
        imageQuality: 50,
        imageLossless: true,
        imageStripMetadata: false,
        language: "ar",
        theme: "dark",
      }),
    );

    const { result } = renderHook(() => useSettings());

    await waitFor(() => expect(result.current.lang).toBe("ar"));
    expect(result.current.theme).toBe("dark");
    expect(result.current.target).toBe("csv");
    expect(result.current.codec).toBe("gzip");
    expect(result.current.zstdLevel).toBe("5");
    expect(result.current.rowGroupSize).toBe("50000");
    expect(result.current.image).toEqual({
      quality: 50,
      lossless: true,
      stripMetadata: false,
    });
  });

  it.each([true, false])("keeps a saved choice about camera and location data (%s), and a preset for pictures leaves it alone", async (strip) => {
    const preset = { id: "p1", name: "Photos", target: "jpg", options: { kind: "image", quality: 70, lossless: false, stripMetadata: !strip } };
    mockBackend(Promise.resolve({ imageQuality: 50, imageStripMetadata: strip, presetsVersion: 1, presets: [preset] }));
    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.image.quality).toBe(50));
    expect(result.current.image.stripMetadata).toBe(strip);
    act(() => void result.current.choosePreset("p1", ["jpg"]));
    expect(result.current.image).toEqual({ quality: 70, lossless: false, stripMetadata: strip });
  });

  it("keeps every default for a field missing from an older settings file", async () => {
    mockBackend(Promise.resolve({ target: "xlsx" }));

    const { result } = renderHook(() => useSettings());

    await waitFor(() => expect(result.current.target).toBe("xlsx"));
    expect(result.current.codec).toBe("snappy");
    expect(result.current.zstdLevel).toBe(String(ZSTD_DEFAULT_LEVEL));
    expect(result.current.rowGroupSize).toBe(String(ROW_GROUP_SIZE_DEFAULT));
    expect(result.current.image).toEqual(DEFAULT_IMAGE_OPTIONS);
    expect(result.current.lang).toBe("en");
  });

  it("clamps an out-of-range persisted zstd level and image quality", async () => {
    mockBackend(
      Promise.resolve({ zstdLevel: 999, rowGroupSize: 999_999_999, imageQuality: -5 }),
    );

    const { result } = renderHook(() => useSettings());

    await waitFor(() => expect(result.current.image.quality).toBe(1));
    expect(result.current.zstdLevel).toBe("22");
    expect(result.current.rowGroupSize).toBe(String(ROW_GROUP_SIZE_MAX));
  });

  it("ignores an unregistered language code from the settings file", async () => {
    mockBackend(Promise.resolve({ language: "klingon" }));

    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_LOAD_SETTINGS));
    await act(async () => {
      await Promise.resolve();
    });

    expect(result.current.lang).toBe("en");
  });

  it.each([
    ["an unlisted string", "brotli"],
    ["a number", 5],
    ["null", null],
    ["an inherited name", "constructor"],
  ])("keeps the default codec and saves it when the saved codec is %s", async (_label, saved) => {
    mockBackend(Promise.resolve({ codec: saved, target: "bogus" }));

    const { result } = renderHook(() => useSettings());

    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.codec).toBe("snappy");
    expect(result.current.target).toBe("parquet");
    await waitFor(() => expect(saveCalls().length).toBeGreaterThan(0));
    expect(saveCalls().at(-1)?.[1]).toMatchObject({ patch: { codec: "snappy", target: "parquet" } });
  });

  it.each(["snappy", "zstd", "gzip", "lz4", "none"])("keeps the saved codec %s", async (saved) => {
    mockBackend(Promise.resolve({ codec: saved }));

    const { result } = renderHook(() => useSettings());

    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.codec).toBe(saved);
  });

  it("ignores wrongly typed or non-finite numbers and booleans, keeping every default", async () => {
    mockBackend(
      Promise.resolve({
        zstdLevel: "9",
        rowGroupSize: Number.NaN,
        imageQuality: "50",
        imageLossless: "true",
        imageStripMetadata: 0,
        allStringsDefault: "true",
        language: ["ar"],
        theme: null,
      }),
    );

    const { result } = renderHook(() => useSettings());

    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.zstdLevel).toBe(String(ZSTD_DEFAULT_LEVEL));
    expect(result.current.rowGroupSize).toBe(String(ROW_GROUP_SIZE_DEFAULT));
    expect(result.current.image).toEqual(DEFAULT_IMAGE_OPTIONS);
    expect(result.current.columnTypesDefault).toBe("byTarget");
    expect(result.current.lang).toBe("en");
    expect(result.current.theme).toBe("system");
  });

  it.each([[null], [[]], ["text"], [{ ["__proto__"]: { codec: "zstd" } }]])(
    "keeps every default when the settings value is %j",
    async (saved) => {
      mockBackend(Promise.resolve(saved as unknown as Record<string, unknown>));

      const { result } = renderHook(() => useSettings());

      await waitFor(() => expect(result.current.loaded).toBe(true));
      expect(result.current.codec).toBe("snappy");
      expect(result.current.target).toBe("parquet");
      expect(result.current.image).toEqual(DEFAULT_IMAGE_OPTIONS);
    },
  );

  it("keeps every default when the load rejects, without throwing", async () => {
    mockBackend(Promise.reject(new Error("no settings file yet")));

    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.loaded).toBe(true));

    expect(result.current.columnTypesDefault).toBe("byTarget");
    expect(result.current.target).toBe("parquet");
    expect(result.current.codec).toBe("snappy");
    expect(result.current.zstdLevel).toBe(String(ZSTD_DEFAULT_LEVEL));
    expect(result.current.rowGroupSize).toBe(String(ROW_GROUP_SIZE_DEFAULT));
    expect(result.current.image).toEqual(DEFAULT_IMAGE_OPTIONS);
    expect(result.current.lang).toBe("en");
  });
});

describe("useSettings save", () => {
  it("persists a change made after hydration, with the clamped patch shape", async () => {
    const load = deferred<Record<string, unknown>>();
    mockBackend(load.promise);
    const { result } = renderHook(() => useSettings());

    await act(async () => {
      load.resolve({});
      await load.promise;
    });
    mocks.invoke.mockClear();

    act(() => result.current.setCodec("gzip"));

    await waitFor(() => expect(saveCalls()).toHaveLength(1));
    const patch = {
      target: "parquet",
      codec: "gzip",
      zstdLevel: ZSTD_DEFAULT_LEVEL,
      rowGroupSize: ROW_GROUP_SIZE_DEFAULT,
      imageQuality: IMAGE_QUALITY_DEFAULT,
      imageLossless: false,
      imageStripMetadata: true,
      pdfPageSize: "original",
      pdfMarginMm: 0,
      pdfOrientation: "auto",
      pdfRepeatHeader: true,
      pdfSheets: "combined",
      audioSampleRate: null,
      audioChannels: null,
      audioFlacLevel: null,
      audioQuality: null,
      audioAuEncoding: null,
      columnTypesDefault: "byTarget",
      allStringsDefault: false,
      routes: {},
      shortcuts: {},
      rememberTargets: true,
      saveTo: null,
      ifExists: "number",
      recentFolders: [],
      betaNoticesSeen: [],
      language: "en",
      theme: "system",
      presetsVersion: PRESETS_VERSION,
      presets: [],
    };
    expect(saveCalls()[0][1]).toEqual({ patch });

    mocks.invoke.mockClear();
    act(() => result.current.setRowGroupSize("500"));

    await waitFor(() => expect(saveCalls()).toHaveLength(1));
    expect(saveCalls()[0][1]).toEqual({ patch: { ...patch, rowGroupSize: ROW_GROUP_SIZE_MIN } });
  });
});

describe("useSettings column types default", () => {
  it("migrates a saved all-text opt-in to Text and reports the load as finished", async () => {
    mockBackend(Promise.resolve({ allStringsDefault: true }));

    const { result } = renderHook(() => useSettings());
    expect(result.current.columnTypesDefault).toBe("byTarget");
    expect(result.current.loaded).toBe(false);

    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.columnTypesDefault).toBe("text");
  });

  it.each([["byTarget"], ["guessed"], ["text"]] as const)("hydrates a saved %s over the older flag", async (saved) => {
    mockBackend(Promise.resolve({ columnTypesDefault: saved, allStringsDefault: saved !== "text" }));

    const { result } = renderHook(() => useSettings());

    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.columnTypesDefault).toBe(saved);
  });

  it("migrates a saved Auto to the target rule", async () => {
    mockBackend(Promise.resolve({ allStringsDefault: false }));

    const { result } = renderHook(() => useSettings());

    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.columnTypesDefault).toBe("byTarget");
  });

  it.each([["true"], [1], [null], [{}], ["yes"]])(
    "treats a corrupted value %j as the target rule",
    async (corrupted) => {
      mockBackend(Promise.resolve({ allStringsDefault: corrupted, columnTypesDefault: corrupted }));

      const { result } = renderHook(() => useSettings());

      await waitFor(() => expect(result.current.loaded).toBe(true));
      expect(result.current.columnTypesDefault).toBe("byTarget");
    },
  );

  it("saves the choice with the older flag beside it and rewrites a corrupted value", async () => {
    const load = deferred<Record<string, unknown>>();
    mockBackend(load.promise);
    const { result } = renderHook(() => useSettings());
    await act(async () => {
      load.resolve({ allStringsDefault: "garbage" });
      await load.promise;
    });
    await waitFor(() => expect(result.current.loaded).toBe(true));
    mocks.invoke.mockClear();

    act(() => result.current.setColumnTypesDefault("text"));

    await waitFor(() => expect(saveCalls()).toHaveLength(1));
    expect(saveCalls()[0][1]).toMatchObject({ patch: { columnTypesDefault: "text", allStringsDefault: true } });
  });
});

describe("useSettings language reflected on the document", () => {
  it("defaults the document to English, left-to-right, before the load settles", () => {
    mockBackend(deferred<Record<string, unknown>>().promise);
    renderHook(() => useSettings());

    expect(document.documentElement.getAttribute("lang")).toBe("en");
    expect(document.documentElement.getAttribute("dir")).toBe("ltr");
  });

  it("switches the document to right-to-left once Arabic loads", async () => {
    mockBackend(Promise.resolve({ language: "ar" }));
    renderHook(() => useSettings());

    await waitFor(() => expect(document.documentElement.getAttribute("dir")).toBe("rtl"));
    expect(document.documentElement.getAttribute("lang")).toBe("ar");
  });
});

describe("useSettings theme", () => {
  it("starts from the theme mirrored in local storage and ignores an unknown saved theme", async () => {
    window.localStorage.setItem("iqleb.theme", "light");
    mockBackend(Promise.resolve({ theme: "sepia" }));

    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_LOAD_SETTINGS));

    expect(result.current.theme).toBe("light");
    expect(document.documentElement.getAttribute("data-theme")).toBe("light");
  });

  it("applies, mirrors and saves a chosen theme, and clears the attribute for System", async () => {
    const load = deferred<Record<string, unknown>>();
    mockBackend(load.promise);
    const { result } = renderHook(() => useSettings());
    await act(async () => {
      load.resolve({});
      await load.promise;
    });
    mocks.invoke.mockClear();

    act(() => result.current.setTheme("dark"));

    await waitFor(() => expect(saveCalls()).toHaveLength(1));
    expect(saveCalls()[0][1]).toMatchObject({ patch: { theme: "dark" } });
    expect(document.documentElement.getAttribute("data-theme")).toBe("dark");
    expect(window.localStorage.getItem("iqleb.theme")).toBe("dark");

    act(() => result.current.setTheme("system"));

    expect(document.documentElement.hasAttribute("data-theme")).toBe(false);
    expect(window.localStorage.getItem("iqleb.theme")).toBe("system");
  });
});

describe("useSettings presets", () => {
  const stored = {
    id: "p1",
    name: "Photos",
    target: "jpg",
    options: { kind: "image", quality: 70, lossless: false, stripMetadata: false },
  };

  it("loads saved presets, applies one, and persists new ones without touching other settings", async () => {
    mockBackend(Promise.resolve({ target: "csv", presetsVersion: 1, presets: [stored] }));
    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.presets).toHaveLength(1);

    act(() => {
      expect(result.current.choosePreset("p1", ["jpg"]).ok).toBe(true);
    });
    expect(result.current.target).toBe("jpg");
    expect(result.current.image).toEqual({ quality: 70, lossless: false, stripMetadata: true });

    act(() => {
      expect(result.current.savePreset("Mine")).toHaveProperty("id");
    });
    const last = saveCalls().at(-1)![1].patch;
    expect(last.presets.map((p: { name: string }) => p.name)).toEqual(["Photos", "Mine"]);
    expect(last.presetsVersion).toBe(PRESETS_VERSION);
    expect(last.target).toBe("jpg");
  });

  it("rename and delete update the persisted list", async () => {
    mockBackend(Promise.resolve({ presetsVersion: 1, presets: [stored] }));
    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.loaded).toBe(true));
    act(() => {
      expect(result.current.renamePreset("p1", "Pics")).toBeNull();
    });
    expect(saveCalls().at(-1)![1].patch.presets[0].name).toBe("Pics");
    act(() => result.current.deletePreset("p1"));
    expect(saveCalls().at(-1)![1].patch.presets).toEqual([]);
  });

  it("does not overwrite presets written by a newer version", async () => {
    mockBackend(Promise.resolve({ presetsVersion: PRESETS_VERSION + 1, presets: [stored] }));
    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.presetsNewer).toBe(true);
    expect(result.current.savePreset("x")).toEqual({ problem: "newer" });
    for (const [, args] of saveCalls()) expect(args.patch).not.toHaveProperty("presets");
  });

  it("leaves legacy settings without presets intact", async () => {
    mockBackend(Promise.resolve({ target: "csv", codec: "gzip" }));
    const { result } = renderHook(() => useSettings());
    await waitFor(() => expect(result.current.loaded).toBe(true));
    expect(result.current.target).toBe("csv");
    expect(result.current.codec).toBe("gzip");
    expect(result.current.presets).toEqual([]);
    expect(result.current.presetsDropped).toBe(0);
  });
});
