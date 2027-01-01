import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useEffect, useRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));

vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: () => Promise.resolve(() => {}) }));
vi.mock("@tauri-apps/api/webview", () => ({
  getCurrentWebview: () => ({ onDragDropEvent: () => Promise.resolve(() => {}) }),
}));

import { useConversion } from "../../hooks/useConversion";
import { makeTranslator } from "../../i18n";
import { COMMAND_CONVERT_FILE, COMMAND_INSPECT_FILE, COMMAND_PLAN_OUTPUT, type DesktopInspection } from "../../ipc.generated";
import { DEFAULT_SAVING, savingArgs } from "../../saving";
import { SETTINGS, SETTING_GROUPS, type SettingId } from "../../settingsRegistry";
import { defaults, inspection, picture } from "../../testing/inspection";
import { InspectShell } from "../../testing/inspectShell";
import { inspector, openAllSettings } from "../../testing/settingsTab";
import { FilePanel } from "../stage/FilePanel";

const t = makeTranslator("en");
const noop = () => {};

const FILES: Record<string, Partial<DesktopInspection>> = {
  "/d/orders.csv": { format: "csv", rowCount: 2 },
  "/d/book.xlsx": { format: "xlsx", sheetNames: ["First", "Second"] },
  "/d/scan.tiff": { format: "tiff", family: "image", image: picture },
  "/d/photo.jpeg": { format: "jpeg", family: "image", image: picture },
};

function Bench({ path, to }: { path: string; to: string }) {
  const start = defaults();
  const [target, setTarget] = useState(to);
  const [codec, setCodec] = useState(start.codec);
  const [zstdLevel, setZstdLevel] = useState(start.zstdLevel);
  const [rowGroupSize, setRowGroupSize] = useState(start.rowGroupSize);
  const [image, setImage] = useState(start.image);
  const [pdf, setPdf] = useState(start.pdf);
  const [audio, setAudio] = useState(start.audio);
  const [saving, setSaving] = useState(DEFAULT_SAVING);
  const conversion = useConversion({ t, target, setTarget, codec, zstdLevel, rowGroupSize, image, pdf, audio, saving: savingArgs(saving) });
  const { openPath } = conversion;
  useEffect(() => openPath(path), [openPath, path]);
  const lastReady = useRef<Extract<typeof conversion.phase, { name: "ready" }> | null>(null);
  if (conversion.phase.name === "ready") lastReady.current = conversion.phase;
  const rereading = conversion.phase.name === "inspecting" && lastReady.current !== null;
  const phase = rereading ? lastReady.current! : conversion.phase;
  return (
    <InspectShell phase={phase}>
      {phase.name === "ready" && (
        <FilePanel
          phase={phase}
          rereading={rereading}
          target={target}
          setTarget={setTarget}
          codec={codec}
          setCodec={setCodec}
          zstdLevel={zstdLevel}
          setZstdLevel={setZstdLevel}
          rowGroupSize={rowGroupSize}
          setRowGroupSize={setRowGroupSize}
          image={image}
          setImage={setImage}
          pdf={pdf}
          setPdf={setPdf}
          audio={audio}
          setAudio={setAudio}
          textOptionsOpen={conversion.textOptionsOpen}
          dialect={conversion.dialect}
          applyDialect={conversion.applyDialect}
          columnTypesTouched={conversion.columnTypesTouched}
          allSheets={conversion.allSheets}
          setAllSheets={conversion.setAllSheets}
          allFrames={conversion.allFrames}
          setAllFrames={conversion.setAllFrames}
          keepPartial={conversion.keepPartial}
          setKeepPartial={conversion.setKeepPartial}
          videoSelection={conversion.videoSelection}
          setVideoSelection={conversion.setVideoSelection}
          onSheetChange={(sheet) => void conversion.loadFile(phase.path, sheet)}
          onConvert={() => void conversion.startConvert()}
          onCancel={noop}
          onReset={conversion.reset}
          error={conversion.error}
          onDismissError={conversion.dismissError}
          onError={conversion.showError}
          saving={saving}
          setSaving={setSaving}
        />
      )}
    </InspectShell>
  );
}

beforeEach(() => {
  mocks.invoke.mockReset();
  mocks.invoke.mockImplementation((command: string, args: { path?: string }) => {
    if (command === COMMAND_INSPECT_FILE) return Promise.resolve(inspection(FILES[args.path!]));
    if (command === COMMAND_PLAN_OUTPUT) return Promise.resolve([{ path: "/d/out.bin", replaces: false, renamed: false }]);
    if (command === COMMAND_CONVERT_FILE) return new Promise(() => {});
    return Promise.resolve(null);
  });
});

afterEach(cleanup);

const inspectButton = () => screen.getByRole("button", { name: t("inspect") });
const planLine = () => document.querySelector<HTMLElement>("button.planline")!;
const control = (root: HTMLElement, id: SettingId) =>
  root.querySelector<HTMLInputElement | HTMLSelectElement>(`[data-setting="${id}"] :is(select, input)`)!;
const shownValue = (input: HTMLInputElement | HTMLSelectElement) =>
  input instanceof HTMLInputElement && input.type === "checkbox" ? input.checked : input.value;

type Case = {
  path: string;
  to: string;
  row: SettingId;
  value: string | boolean;
  line?: string;
  request: Record<string, unknown>;
};

const CASES: Case[] = [
  { path: "/d/orders.csv", to: "parquet", row: "firstLine", value: true, request: { dialect: expect.objectContaining({ noHeader: true }) } },
  { path: "/d/book.xlsx", to: "csv", row: "sheet", value: "Second", request: { sheet: "Second" } },
  { path: "/d/scan.tiff", to: "pdf", row: "pageSize", value: "a4", line: "A4", request: { pdf: expect.objectContaining({ pageSize: "a4" }) } },
  { path: "/d/orders.csv", to: "parquet", row: "codec", value: "zstd", line: "zstd compression", request: { codec: expect.stringMatching(/^zstd:/) } },
  { path: "/d/photo.jpeg", to: "png", row: "lossless", value: true, request: { image: expect.objectContaining({ lossless: true }) } },
  {
    path: "/d/orders.csv",
    to: "parquet",
    row: "ifExists",
    value: "replace",
    request: { extras: { saving: { onExisting: "replace" } } },
  },
];

async function change({ path, to, row, value }: Case) {
  render(<Bench path={path} to={to} />);
  await waitFor(() => expect(inspectButton()).toBeTruthy());
  openAllSettings();
  const input = control(inspector()!, row);
  if (typeof value === "boolean") fireEvent.click(input);
  else fireEvent.change(input, { target: { value } });
  await waitFor(() => expect(shownValue(control(inspector()!, row))).toBe(value));
}

describe("a setting changed in Inspect", () => {
  it("is tried once for every group of settings", () => {
    const groups = CASES.map(({ row }) => SETTINGS.find((setting) => setting.id === row)!.group);
    expect([...groups].sort()).toEqual(SETTING_GROUPS.map(([group]) => group).sort());
  });

  it.each(CASES)("$row: Adjust and the plan line show the value, and the conversion carries it", async (entry) => {
    await change(entry);
    await act(async () => fireEvent.click(inspectButton()));
    expect(inspector()).toBeNull();
    await waitFor(() => expect(planLine()).toBeTruthy());
    if (entry.line) {
      const parts = [...planLine().querySelectorAll(".planline__part")].map((part) => part.textContent!.toLocaleLowerCase());
      expect(parts).toContain(entry.line.toLocaleLowerCase());
    }
    fireEvent.click(planLine());
    const adjust = document.querySelector<HTMLElement>(".adjust[role=dialog]")!;
    expect(shownValue(control(adjust, entry.row))).toBe(entry.value);
    fireEvent.keyDown(adjust, { key: "Escape" });
    await act(async () => fireEvent.click(within(screen.getByRole("group", { name: "Conversion" })).getByRole("button", { name: t("convert") })));
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_CONVERT_FILE, expect.objectContaining(entry.request)));
  });

  it("reaches the conversion with Inspect still open", async () => {
    await change(CASES[3]);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: t("convert") })));
    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith(COMMAND_CONVERT_FILE, expect.objectContaining(CASES[3].request)));
  });
});
