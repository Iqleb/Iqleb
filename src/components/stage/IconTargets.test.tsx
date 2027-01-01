import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";

const mocks = vi.hoisted(() => ({ invoke: vi.fn((..._args: unknown[]) => Promise.resolve<unknown>(undefined)) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

import { FilePanel } from "./FilePanel";
import { COMMAND_FILE_SIZES, COMMAND_ICON_FITS, type DesktopInspection, type IconFit } from "../../ipc.generated";
import { NO_DIALECT } from "../../state";
import { inspection } from "../../testing/inspection";

afterEach(() => {
  cleanup();
  mocks.invoke.mockReset();
});

const noop = () => {};
const fit = (width: number, ico: boolean, icns: boolean): IconFit => ({ width, height: width, ico, icns });

function answerFits(fits: Record<string, IconFit | null>) {
  mocks.invoke.mockImplementation((command: unknown, args: unknown) => {
    const { paths } = args as { paths: string[] };
    if (command === COMMAND_ICON_FITS) return Promise.resolve(paths.map((path) => fits[path] ?? null));
    if (command === COMMAND_FILE_SIZES) return Promise.resolve(paths.map(() => null));
    return Promise.resolve(undefined);
  });
}

const info = (width: number): DesktopInspection => inspection({
  format: "png",
  family: "image",
  image: { width, height: width, colorType: "RGBA8", frames: 1 },
});

const shared = {
  codec: "snappy",
  setCodec: noop,
  zstdLevel: "22",
  setZstdLevel: noop,
  rowGroupSize: "122880",
  setRowGroupSize: noop,
  image: { quality: 85, lossless: false, stripMetadata: false },
  setImage: noop,
  pdf: { pageSize: "original" as const, marginMm: 0, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const },
  setPdf: noop,
  dialect: NO_DIALECT,
  applyDialect: noop,
  allFrames: false,
  setAllFrames: noop,
  onConvert: noop,
  onCancel: noop,
  onReset: noop,
};

function renderFile(path: string, width: number, target = "png", setTarget: (t: string) => void = noop) {
  render(
    <FilePanel
      {...shared}
      phase={{ name: "ready", path, info: info(width), sheet: null }}
      rereading={false}
      target={target}
      setTarget={setTarget}
      textOptionsOpen={null}
      allSheets={false}
      setAllSheets={noop}
      onSheetChange={noop}
      error={null}
      onDismissError={noop}
      onError={noop}
    />,
  );
}

const optionNames = () => {
  const list = screen.queryByRole("button", { name: /^Convert to: / });
  if (list && !screen.queryByRole("listbox")) fireEvent.click(list);
  const scope = list ? within(screen.getByRole("listbox")) : screen;
  return scope.getAllByRole("option").map((option) => option.textContent);
};

describe("desktop icon targets for one picture", () => {
  it("lists neither ICO nor ICNS for a 300 px picture and says why", async () => {
    answerFits({ "C:/a/logo.png": fit(300, false, false) });
    renderFile("C:/a/logo.png", 300);

    expect(await screen.findAllByText(/isn’t offered: logo\.png is 300 × 300 px/)).toHaveLength(2);
    expect(optionNames()).not.toContain("ICO");
    expect(optionNames()).not.toContain("ICNS");
    expect(screen.getByText(/ICO holds only 1 to 256 px wide and 1 to 256 px tall\. Iqleb doesn’t resize\./)).toBeTruthy();
  });

  it("lists both for a 256 px picture", async () => {
    answerFits({ "C:/a/logo.png": fit(256, true, true) });
    renderFile("C:/a/logo.png", 256);

    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_ICON_FITS, { paths: ["C:/a/logo.png"] }));
    expect(optionNames()).toEqual(expect.arrayContaining(["ICO", "ICNS"]));
    expect(screen.queryByText(/isn’t offered/)).toBeNull();
  });

  it("drops only ICNS for a 48 px picture", async () => {
    answerFits({ "C:/a/logo.png": fit(48, true, false) });
    renderFile("C:/a/logo.png", 48);

    await screen.findByText(/ICNS isn’t offered/);
    expect(optionNames()).toContain("ICO");
    expect(optionNames()).not.toContain("ICNS");
  });

  it("moves the target off a refused icon format", async () => {
    answerFits({ "C:/a/logo.png": fit(300, false, false) });
    const setTarget = vi.fn();
    renderFile("C:/a/logo.png", 300, "ico", setTarget);

    await waitFor(() => expect(setTarget).toHaveBeenCalledWith("png"));
  });

  it("keeps ICO listed when the size cannot be read", async () => {
    answerFits({});
    renderFile("C:/a/logo.png", 300);

    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_ICON_FITS, expect.anything()));
    expect(optionNames()).toContain("ICO");
  });
});
