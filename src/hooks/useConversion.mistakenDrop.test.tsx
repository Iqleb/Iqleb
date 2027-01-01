import { act, cleanup, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  invoke: vi.fn(),
  drop: null as null | ((event: { payload: { type: string; paths: string[] } }) => void),
}));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({
    onDragDropEvent: (handler: typeof mocks.drop) => {
      mocks.drop = handler;
      return Promise.resolve(() => {});
    },
  }),
}));

import type { DesktopInspection } from "../ipc.generated";
import type { Routes } from "../targets";
import { useConversion } from "./useConversion";
import { CONVERSION_ARGS } from "../testing/conversionArgs";
import { inspection } from "../testing/inspection";

const CSV = "/d/orders.csv";
const PHOTO = "/d/photo.png";
const LOCKED = "/d/locked.xlsx";
const HEIC = "/d/IMG_0412.heic";

const csv = inspection({ columns: [{ name: "id", type: "integer" }] as DesktopInspection["columns"], rowCount: 2, fileBytes: 10 });
const picture = { ...csv, format: "png", family: "image", columns: [] } as unknown as DesktopInspection;
const locked = { kind: "read-failed", message: "The file is in use.", fields: { path: "locked.xlsx" } };

let inspect: (path: string, args: { dialect: { delimiter?: string } }) => Promise<DesktopInspection>;

beforeEach(() => {
  mocks.drop = null;
  inspect = (path) => (path === LOCKED ? Promise.reject(locked) : Promise.resolve(path === PHOTO ? picture : csv));
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args) => {
    if (command === "inspect_file") return inspect(args.path, args);
    if (command === "plan_folder")
      return Promise.resolve({
        root: args.paths[0] === "/d/reports" ? "/d/reports" : null,
        files: args.paths.length > 1 ? args.paths.map((path: string) => ({ path, rel: path, bytes: 1, format: "csv" })) : [],
      });
    if (command === "convert_file") return new Promise(() => {});
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

let chooseTarget: (target: string) => void;

function setup(routes?: Routes) {
  const view = renderHook(
    ({ target }) =>
      useConversion({
        ...CONVERSION_ARGS,
        target,
        setTarget: (next) => view.rerender({ target: next }),
        routes,
      }),
    { initialProps: { target: "parquet" } },
  );
  chooseTarget = (target) => view.rerender({ target });
  return view.result;
}

type Result = ReturnType<typeof setup>;

const drop = (...paths: string[]) => act(async () => mocks.drop?.({ payload: { type: "drop", paths } }));
const converts = () => mocks.invoke.mock.calls.filter(([command]) => command === "convert_file");
const shows = (result: Result, path: string, name = "ready") =>
  waitFor(() => expect(result.current.phase).toMatchObject({ name, path }));

async function openCsvBySemicolon() {
  const result = setup();
  act(() => result.current.openPath(CSV));
  await shows(result, CSV);
  act(() => result.current.applyDialect({ ...result.current.dialect, delimiter: ";" }));
  await shows(result, CSV);
  act(() => result.current.setColumnType("id", "text"));
  await shows(result, CSV);
  return result;
}

async function expectTheCsvAsItWas(result: Result) {
  expect(result.current.phase).toMatchObject({ name: "ready", path: CSV });
  expect(result.current.dialect.delimiter).toBe(";");
  expect(result.current.columnTypes).toEqual([{ name: "id", readAs: "text" }]);
  await act(async () => void result.current.startConvert());
  expect(converts()).toHaveLength(1);
  expect(converts()[0][1]).toMatchObject({
    input: CSV,
    dialect: { delimiter: ";" },
    extras: { columnTypes: [{ name: "id", readAs: "text" }] },
  });
}

describe("a file dropped by mistake on an open CSV", () => {
  it("keeps the CSV in the list, with its settings, when a picture opens", async () => {
    const result = await openCsvBySemicolon();
    const id = result.current.selectedId;

    await drop(PHOTO);
    await shows(result, PHOTO);
    expect(result.current.dialect.delimiter).not.toBe(";");
    act(() => result.current.select(id));

    await expectTheCsvAsItWas(result);
  });

  for (const path of [LOCKED, HEIC]) {
    it(`keeps the CSV open, with its settings, when ${path} can't be opened`, async () => {
      const result = await openCsvBySemicolon();

      await drop(path);

      await waitFor(() => expect(result.current.notOpened).toMatchObject({ path }));
      expect(result.current.error).toBeNull();
      expect(result.current.conversions).toHaveLength(1);
      await expectTheCsvAsItWas(result);
      expect(result.current.notOpened).toBeNull();
    });
  }

  it("keeps the settings the table was read with when the drop comes during a re-read", async () => {
    const result = await openCsvBySemicolon();
    const id = result.current.selectedId;
    const read = inspect;
    inspect = (path, args) => (args.dialect.delimiter === "|" ? new Promise(() => {}) : read(path, args));
    act(() => result.current.applyDialect({ ...result.current.dialect, delimiter: "|" }));
    expect(result.current.phase.name).toBe("inspecting");

    await drop(PHOTO);
    await shows(result, PHOTO);
    act(() => result.current.select(id));

    await expectTheCsvAsItWas(result);
  });

  it("goes back to the CSV when a second drop replaces one still being read and fails", async () => {
    const result = await openCsvBySemicolon();
    const read = inspect;
    inspect = (path, args) => (path === PHOTO ? new Promise(() => {}) : read(path, args));

    await drop(PHOTO);
    await shows(result, PHOTO, "inspecting");
    await drop(LOCKED);

    await waitFor(() => expect(result.current.notOpened).toMatchObject({ path: LOCKED }));
    await expectTheCsvAsItWas(result);
  });

  it("goes on reading a file when an unsupported one is dropped meanwhile", async () => {
    const result = setup();
    let release: (info: DesktopInspection) => void = () => {};
    inspect = () => new Promise((resolve) => (release = resolve));
    act(() => result.current.openPath(CSV));

    await drop(HEIC);
    await act(async () => release(csv));

    await shows(result, CSV);
    expect(result.current.notOpened).toMatchObject({ path: HEIC });
  });

  it("keeps the CSV in the list when a folder opens as a plan", async () => {
    const result = await openCsvBySemicolon();
    const id = result.current.selectedId;

    await drop("/d/reports");
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    act(() => result.current.select(id));

    await expectTheCsvAsItWas(result);
  });

  it("does not convert the open file when the same file is dropped again and can't be read", async () => {
    const result = setup({ csv: { to: "parquet", updatedAt: 1, onDrop: true } });
    act(() => result.current.openPath(CSV));
    await shows(result, CSV);
    inspect = () => Promise.reject(locked);

    await drop(CSV);

    await waitFor(() => expect(result.current.notOpened).toMatchObject({ path: CSV }));
    expect(result.current.phase).toMatchObject({ name: "ready", path: CSV });
    expect(converts()).toHaveLength(0);
  });

  it("does not convert the kept row of a file when a drop of the same file is left while it is read", async () => {
    const result = setup({ csv: { to: "parquet", updatedAt: 1, onDrop: true } });
    act(() => result.current.openPath(CSV));
    await shows(result, CSV);
    const id = result.current.selectedId;
    act(() => result.current.startNew());
    inspect = () => new Promise(() => {});
    await drop(CSV);
    await shows(result, CSV, "inspecting");

    act(() => result.current.select(id));

    await shows(result, CSV);
    expect(converts()).toHaveLength(0);
  });

  it("opens the same file again in place, with one row", async () => {
    const result = await openCsvBySemicolon();
    await drop(CSV);
    await shows(result, CSV);
    expect(result.current.conversions).toHaveLength(1);
    expect(result.current.dialect.delimiter).not.toBe(";");
  });

  it("keeps the table when the same file is dropped again and only a text option could read it", async () => {
    const result = await openCsvBySemicolon();
    inspect = () => Promise.reject({ kind: "duplicate-column", message: "", fields: { name: "id" } });
    await drop(CSV);
    await waitFor(() => expect(result.current.notOpened).toMatchObject({ path: CSV }));
    await expectTheCsvAsItWas(result);
  });

  it("keeps a plan of several files when its first file is opened alone", async () => {
    const result = setup();
    await drop(CSV, "/d/b.csv");
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    act(() => result.current.openPath(CSV));
    await shows(result, CSV);
    expect(result.current.conversions.map(({ phase }) => phase.name)).toEqual(["plan", "ready"]);
  });

  it("shows Text options for a plan's first file when only they can read it", async () => {
    const result = setup();
    await drop(CSV, "/d/b.csv");
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    inspect = () => Promise.reject({ kind: "duplicate-column", message: "", fields: { name: "id" } });
    act(() => result.current.openPath(CSV));
    await shows(result, CSV, "unread");
    expect(result.current.textOptionsOpen).toBe(true);
    expect(result.current.conversions.map(({ phase }) => phase.name)).toEqual(["plan", "unread"]);
  });

  describe("while the same CSV is being opened again", () => {
    async function reopening() {
      const result = await openCsvBySemicolon();
      const read = inspect;
      inspect = (path, args) => (path === CSV ? new Promise(() => {}) : read(path, args));
      const id = result.current.selectedId;
      await drop(CSV);
      await shows(result, CSV, "inspecting");
      return { result, id };
    }

    it("keeps the CSV in the list when a picture opens", async () => {
      const { result, id } = await reopening();
      await drop(PHOTO);
      await shows(result, PHOTO);
      act(() => result.current.select(id));
      await expectTheCsvAsItWas(result);
    });

    it("keeps the CSV in the list when a new conversion starts", async () => {
      const { result, id } = await reopening();
      act(() => result.current.startNew());
      act(() => result.current.select(id));
      await expectTheCsvAsItWas(result);
    });

    it("shows the CSV as it was after Cancel", async () => {
      const { result } = await reopening();
      act(() => result.current.reset());
      await expectTheCsvAsItWas(result);
    });
  });

  it("goes back to the CSV when reading the dropped file is cancelled", async () => {
    const result = await openCsvBySemicolon();
    inspect = () => new Promise(() => {});
    await drop(PHOTO);
    await shows(result, PHOTO, "inspecting");
    act(() => result.current.reset());
    expect(result.current.notOpened).toBeNull();
    expect(result.current.conversions).toHaveLength(1);
    await expectTheCsvAsItWas(result);
  });

  it("remembers that a file which did not open was to keep the chosen target", async () => {
    const result = await openCsvBySemicolon();
    act(() => result.current.openPath(LOCKED, undefined, true));
    await waitFor(() => expect(result.current.notOpened).toMatchObject({ path: LOCKED, keep: true }));
    await drop(LOCKED);
    await waitFor(() => expect(result.current.notOpened).toMatchObject({ path: LOCKED, keep: false }));
  });

  it("drops the message about a file that did not open once another file opens", async () => {
    const result = await openCsvBySemicolon();
    const id = result.current.selectedId;
    await drop(HEIC);
    expect(result.current.notOpened).not.toBeNull();
    await drop(PHOTO);
    await shows(result, PHOTO);
    act(() => result.current.select(id));
    expect(result.current.notOpened).toBeNull();
  });

  it("opens the same folder again in place, with one row", async () => {
    const result = setup();
    await drop("/d/reports");
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    await drop("/d/reports");
    expect(result.current.conversions.map(({ phase }) => phase.name)).toEqual(["plan"]);
  });

  it("keeps an unread file and its own reason when the dropped file can't be opened", async () => {
    const result = await openCsvBySemicolon();
    const read = inspect;
    inspect = (path, args) => (args.dialect.delimiter === "|" ? Promise.reject({ ...locked, fields: {} }) : read(path, args));
    act(() => result.current.applyDialect({ ...result.current.dialect, delimiter: "|" }));
    await shows(result, CSV, "unread");
    const reason = result.current.error;

    await drop(LOCKED);

    await waitFor(() => expect(result.current.notOpened).toMatchObject({ path: LOCKED }));
    expect(result.current.phase).toMatchObject({ name: "unread", path: CSV });
    expect(result.current.dialect.delimiter).toBe("|");
    expect(result.current.error).toEqual(reason);
  });

  it("re-reads another sheet of the kept file without calling its preview stale", async () => {
    const result = await openCsvBySemicolon();
    await drop(LOCKED);
    await waitFor(() => expect(result.current.notOpened).not.toBeNull());
    inspect = () => Promise.reject(locked);
    await act(async () => void result.current.loadFile(CSV, "Other"));
    expect(result.current.phase).toMatchObject({ name: "ready", path: CSV });
    expect(result.current.notOpened).toBeNull();
  });

  it("converts a dropped file whose format converts on drop when it opens over another file", async () => {
    const result = setup({ csv: { to: "parquet", updatedAt: 1, onDrop: true } });
    act(() => result.current.openPath(CSV));
    await shows(result, CSV);
    await drop("/d/b.csv");
    await waitFor(() => expect(converts().map(([, args]) => args.input)).toEqual(["/d/b.csv"]));
  });

  it("keeps a plan open when a file dropped on it can't be opened", async () => {
    const result = setup();
    await drop("/d/reports");
    await waitFor(() => expect(result.current.phase.name).toBe("plan"));
    await drop(LOCKED);
    await waitFor(() => expect(result.current.notOpened).toMatchObject({ path: LOCKED }));
    expect(result.current.phase).toMatchObject({ name: "plan", root: "/d/reports" });
    await drop("/d/reports");
    await waitFor(() => expect(result.current.notOpened).toBeNull());
  });

  it("shows the error on the start screen after New conversion, not over the file kept in the list", async () => {
    const result = await openCsvBySemicolon();
    await drop(PHOTO);
    await shows(result, PHOTO);
    act(() => result.current.startNew());
    await drop(LOCKED);
    await waitFor(() => expect(result.current.error).toMatchObject({ kind: "read-failed" }));
    expect(result.current.phase.name).toBe("idle");
    expect(result.current.notOpened).toBeNull();
    expect(result.current.conversions).toHaveLength(3);
  });

  it("goes back to the separator the kept file was read with after another file was read", async () => {
    const result = await openCsvBySemicolon();
    const id = result.current.selectedId;
    await drop(PHOTO);
    await shows(result, PHOTO);
    act(() => result.current.select(id));
    const read = inspect;
    inspect = (path, args) => (args.dialect.delimiter === "|" ? new Promise(() => {}) : read(path, args));
    act(() => result.current.applyDialect({ ...result.current.dialect, delimiter: "|" }));
    await drop(LOCKED);
    await waitFor(() => expect(result.current.notOpened).toMatchObject({ path: LOCKED }));
    await expectTheCsvAsItWas(result);
  });

  it("keeps the CSV in the list when a folder named like a file is dropped", async () => {
    const folder = "/d/reports.csv";
    const result = await openCsvBySemicolon();
    const id = result.current.selectedId;
    const read = inspect;
    inspect = (path, args) => (path === folder ? Promise.reject({ kind: "input-is-folder", message: "", fields: {} }) : read(path, args));
    let answer: (plan: unknown) => void = () => {};
    mocks.invoke.mockImplementation((command: string, args) =>
      command === "plan_folder" ? new Promise((resolve) => (answer = resolve)) : command === "inspect_file" ? inspect(args.path, args) : new Promise(() => {}),
    );
    await drop(folder);
    await shows(result, CSV);
    await act(async () => answer({ root: folder, files: [] }));
    expect(result.current.phase).toMatchObject({ name: "plan", root: folder });
    act(() => result.current.select(id));
    await expectTheCsvAsItWas(result);
  });

  it("goes back with the target chosen for the open file, not the one it was opened with", async () => {
    const result = await openCsvBySemicolon();
    act(() => chooseTarget("json"));
    await drop(LOCKED);
    await waitFor(() => expect(result.current.notOpened).toMatchObject({ path: LOCKED }));
    await act(async () => void result.current.startConvert());
    expect(converts()[0][1]).toMatchObject({ input: CSV, to: "json" });
  });

  it("goes to the start screen when Start over leaves a re-read, not to the file open before", async () => {
    const result = await openCsvBySemicolon();
    await drop("/d/b.csv");
    await shows(result, "/d/b.csv");
    inspect = () => new Promise(() => {});
    act(() => result.current.applyDialect({ ...result.current.dialect, delimiter: "|" }));
    expect(result.current.phase.name).toBe("inspecting");
    act(() => result.current.reset());
    expect(result.current.phase.name).toBe("idle");
    expect(result.current.conversions).toHaveLength(2);
  });
});
