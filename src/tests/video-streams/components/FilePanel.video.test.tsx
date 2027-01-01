import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { FilePanel } from "../../../components/stage/FilePanel";
import { makeTranslator, type Lang } from "../../../i18n";
import type { VideoPlan } from "../../../ipc.generated";
import { NO_DIALECT } from "../../../state";
import { DEFAULT_VIDEO_SELECTION, type VideoSelection } from "../../../video";
import { InspectShell } from "../../../testing/inspectShell";
import { inShell, inspector, openAllSettings } from "../../../testing/settingsTab";
import { PHASES, filePanel } from "../../../testing/stagePanels";
import { REFUSED_PLAN, REMUX_PLAN, videoInfo } from "../fixtures";

const mocks = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: mocks.invoke }));

beforeEach(() => mocks.invoke.mockReset());
afterEach(cleanup);

const noop = () => {};

function renderReady(plan: VideoPlan, selection: VideoSelection = DEFAULT_VIDEO_SELECTION, lang: Lang = "en", target = "mp4") {
  mocks.invoke.mockResolvedValue(plan);
  const setVideoSelection = vi.fn();
  const phase = { name: "ready", path: "clip.mkv", info: videoInfo(), sheet: null } as const;
  render(
    <InspectShell phase={phase} lang={lang}>
      <FilePanel
        phase={phase}
        target={target}
        setTarget={noop}
        codec="snappy"
        setCodec={noop}
        zstdLevel="22"
        setZstdLevel={noop}
        rowGroupSize="122880"
        setRowGroupSize={noop}
        image={{ quality: 85, lossless: false, stripMetadata: true }}
        setImage={noop}
        pdf={{ pageSize: "original", marginMm: 0, orientation: "auto" as const, repeatHeader: true, sheets: "combined" as const }}
        setPdf={noop}
        textOptionsOpen={null}
        dialect={NO_DIALECT}
        applyDialect={noop}
        allSheets={false}
        setAllSheets={noop}
        allFrames={false}
        setAllFrames={noop}
        videoSelection={selection}
        setVideoSelection={setVideoSelection}
        onSheetChange={noop}
        onConvert={noop}
        onCancel={noop}
        onReset={noop}
        error={null}
        onDismissError={noop}
        onError={noop}
      />
    </InspectShell>,
  );
  return setVideoSelection;
}

const convertButton = () => screen.getByRole("button", { name: "Convert" }) as HTMLButtonElement;

describe("the video file panel", () => {
  it("asks the engine for the plan of the chosen streams and shows it in a status region", async () => {
    renderReady(REMUX_PLAN, { videoStream: null, audioStream: 2 });

    const region = await screen.findByRole("status");
    fireEvent.click(await screen.findByRole("button", { name: /What will happen/ }));
    expect(screen.getByRole("dialog").textContent).toContain("Copies video stream 0 (H.264) and audio stream 2 (Opus) into MP4");
    expect(mocks.invoke).toHaveBeenCalledWith("plan_video", {
      input: "clip.mkv",
      to: "mp4",
      video: { videoStream: null, audioStream: 2 },
      stripMetadata: true,
    });
    expect(region.getAttribute("aria-live")).toBe("polite");
    expect(region.id).toBe("video-plan");
  });

  it("asks for no plan while there is no target, and still offers the audio stream", () => {
    renderReady(REMUX_PLAN, DEFAULT_VIDEO_SELECTION, "en", "");
    openAllSettings();

    expect(mocks.invoke).not.toHaveBeenCalledWith("plan_video", expect.anything());
    expect(document.getElementById("video-plan")).toBeNull();
    expect(screen.getByRole("combobox", { name: "Audio stream" }).getAttribute("aria-describedby")).not.toContain("video-plan");
    expect(screen.queryByText("What will happen")).toBeNull();
  });

  it("keeps Convert enabled for a plan that remuxes and points it at the plan", async () => {
    renderReady(REMUX_PLAN);

    await screen.findByText("What will happen");
    expect(convertButton().hasAttribute("aria-disabled")).toBe(false);
    expect(convertButton().getAttribute("aria-describedby")).toBe("notice-token");
  });

  it("disables Convert when the plan is a refusal and shows the reason", async () => {
    renderReady(REFUSED_PLAN);

    await screen.findByText("This conversion would be refused");
    fireEvent.click(document.querySelector("[data-count]")!);
    expect(screen.getByText(/Choose another format\.$/)).toBeTruthy();
    expect(screen.queryByText(REFUSED_PLAN.refusal!.message)).toBeNull();
    expect(convertButton().getAttribute("aria-disabled")).toBe("true");
    expect(convertButton().getAttribute("aria-description")).toBe("This conversion would be refused");
  });

  it("asks the engine whether the sound can be written with the chosen audio settings", async () => {
    renderReady({ ...REFUSED_PLAN, outcome: "convert", refusal: null }, { videoStream: null, audioStream: 2 }, "en", "m4a");

    await waitFor(() => expect(mocks.invoke).toHaveBeenCalledWith("plan_video", expect.anything()));
    expect(mocks.invoke.mock.calls.filter(([command]) => command === "plan_video")).toEqual([
      [
        "plan_video",
        {
          input: "clip.mkv",
          to: "m4a",
          video: { videoStream: null, audioStream: 2 },
          audio: { sampleRate: null, channels: null, flacLevel: null, quality: null, auEncoding: null },
          stripMetadata: true,
        },
      ],
    ]);
    expect(document.getElementById("video-plan")?.textContent).toBe("");
    expect(screen.queryByText("What will happen")).toBeNull();
    expect(convertButton().hasAttribute("aria-disabled")).toBe(false);
  });

  it.each([
    ["video-refused", "video-no-audio-stream", /^There is no sound in this file\./],
    ["audio-refused", "audio-target-channels", /can’t turn 6 channels into 2, or WAV can’t hold 2\./],
  ])("disables Convert and says why for the %s refusal %s", async (kind, refusal, reason) => {
    const fields = { refusal, output: "clip.wav", codec: "WAV", from: "6", to: "2" };
    renderReady({ ...REFUSED_PLAN, refusal: { kind, message: "", fields } }, DEFAULT_VIDEO_SELECTION, "en", "wav");

    await screen.findByText("This conversion would be refused");
    fireEvent.click(document.querySelector("[data-count]")!);
    expect(screen.getByText(reason)).toBeTruthy();
    expect(convertButton().getAttribute("aria-disabled")).toBe("true");
  });

  it("shows no quality, speed or hardware control for a route that only copies", async () => {
    renderReady(REMUX_PLAN);

    await screen.findByText("What will happen");
    for (const name of [/quality/i, /speed/i, /hardware/i]) {
      expect(screen.queryByLabelText(name)).toBeNull();
    }
  });

  it("changes the chosen audio stream through the selection callback", async () => {
    const setSelection = renderReady(REMUX_PLAN);
    await screen.findByText("What will happen");
    openAllSettings();

    fireEvent.change(screen.getByRole("combobox", { name: "Audio stream" }), { target: { value: "2" } });

    expect(setSelection).toHaveBeenCalledWith({ videoStream: null, audioStream: 2 });
  });

  it.each([
    ["keeps the plan of a film under Changes while that film is converted", "clip.mkv", "mp4", true],
    ["leaves it out while only the sound of the film is written", "clip.mkv", "m4a", false],
    ["leaves it out while another film is converted again", "other.mkv", "mp4", false],
  ])("%s", async (_, path, to, kept) => {
    mocks.invoke.mockResolvedValue(REMUX_PLAN);
    const info = videoInfo();
    const view = render(inShell(filePanel({ name: "ready", path: "clip.mkv", info, sheet: null }, {}, { target: "mp4" })));
    await screen.findByText("What will happen");
    view.rerender(inShell(filePanel({ ...PHASES.converting, path, info, to }, {}, { target: to })));
    fireEvent.click(screen.getByRole("button", { name: "Inspect" }));
    fireEvent.click(within(inspector()!).getByRole("tab", { name: /^Changes/ }));
    expect(within(inspector()!).queryAllByText(/Copies video stream 0/)).toHaveLength(kept ? 1 : 0);
  });

  it("keeps the plan of a film that is converted while another file was on screen in between", async () => {
    mocks.invoke.mockResolvedValue(REMUX_PLAN);
    const info = videoInfo();
    const film = inShell(filePanel({ ...PHASES.converting, path: "clip.mkv", info, to: "mp4" }, {}, { target: "mp4" }));
    const view = render(inShell(filePanel({ name: "ready", path: "clip.mkv", info, sheet: null }, {}, { target: "mp4" })));
    await screen.findByText("What will happen");
    for (const shown of [film, inShell(filePanel(PHASES.ready)), film]) view.rerender(shown);
    fireEvent.click(screen.getByRole("button", { name: "Inspect" }));
    fireEvent.click(within(inspector()!).getByRole("tab", { name: /^Changes/ }));
    expect(within(inspector()!).getAllByText(/Copies video stream 0/)).toHaveLength(1);
  });

  it("renders the plan in Arabic", async () => {
    renderReady(REMUX_PLAN, DEFAULT_VIDEO_SELECTION, "ar");

    const t = makeTranslator("ar");
    expect(await screen.findByText(t("videoPlanTitle"))).toBeTruthy();
  });
});
