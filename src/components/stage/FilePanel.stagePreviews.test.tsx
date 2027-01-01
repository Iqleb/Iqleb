import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { makeTranslator } from "../../i18n";
import type { DesktopInspection } from "../../ipc.generated";
import { NO_DIALECT, type Phase } from "../../state";
import { inspection } from "../../testing/inspection";
import { inShell, openAllSettings } from "../../testing/settingsTab";
import { FAMILY_FIXTURES, captions } from "../../testing/stageFixtures";
import { PHASES, Stage, filePanel } from "../../testing/stagePanels";
import { captionItems, gridRows } from "../../testing/stagePreview";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

afterEach(cleanup);

const t = makeTranslator("en");
const ready = (info: DesktopInspection, path = "/d/clip.bin"): Extract<Phase, { name: "ready" }> => ({ name: "ready", path, info, sheet: null });
const show = (info: DesktopInspection, target = "pdf") => render(<Stage>{filePanel(ready(info), {}, { target })}</Stage>);
const meta = () => [...document.querySelectorAll(".meta li")].map((item) => item.textContent);
const dataColumns = () => document.querySelectorAll("[data-card-region] thead th:not(.data__row)").length;
const BARE: DesktopInspection[] = (["presentation", "video", "audio", "subtitle", "archive", "font", "model"] as const).map((family) =>
  inspection({ format: "csv", family: family as DesktopInspection["family"] }),
);

describe("file stage previews", () => {
  it.each(Object.entries(FAMILY_FIXTURES))("draws no data table without columns and no column count for %s", (family, info) => {
    show(info);
    if (family === "tabular") {
      expect(dataColumns()).toBe(1);
      expect(meta()).toContain("1 column");
      return;
    }
    expect(document.querySelector("[data-card-region]")).toBeNull();
    expect(meta().join(" ")).not.toMatch(/\bcolumns?\b/);
  });

  it("draws no data table for a family whose inspection holds no facts", () => {
    for (const info of BARE) {
      show(info);
      expect(document.querySelector("table"), info.family).toBeNull();
      expect(meta().join(" "), info.family).not.toMatch(/\bcolumns?\b/);
      cleanup();
    }
  });

  it("shows the MOV facts line and its three streams", () => {
    show(FAMILY_FIXTURES.video, "mp4");
    expect(meta().filter((item) => item !== "2.0 KB").slice(1)).toEqual(["38:31", "1 video stream", "2 audio streams"]);
    expect(gridRows().map((row) => row[0])).toEqual(["Video 1", "Audio 1", "Audio 2"]);
  });

  it("leaves the grey-box item out for a PPTX target and adds it for a picture target", () => {
    show(FAMILY_FIXTURES.presentation, "pptx");
    expect(document.querySelectorAll(".slidemap li[data-mark]")).toHaveLength(6);
    expect(captionItems()).toEqual([t("captionSlides")]);
    cleanup();
    show(FAMILY_FIXTURES.presentation, "png");
    expect(captionItems()).toEqual([t("captionSlides"), t("captionSlidesGrey")]);
  });

  it("re-reads on an Encoding change and names the encoding the file was then read as", () => {
    const applyDialect = vi.fn();
    const srt = (encoding: string) =>
      inspection({ format: "srt", family: "subtitle", subtitle: captions({ encoding }) });
    const panel = (encoding: string) =>
      inShell(filePanel(ready(srt(encoding), "/d/clip.srt"), {}, { target: "vtt", applyDialect }));
    const view = render(panel("windows-1256"));
    expect(captionItems()).toEqual(["First 3 cues, read as Windows-1256"]);
    openAllSettings();
    fireEvent.change(screen.getByLabelText(t("inputEncoding")), { target: { value: "utf-8" } });
    expect(applyDialect).toHaveBeenCalledWith({ ...NO_DIALECT, encoding: "utf-8" });
    view.rerender(panel("utf-8"));
    expect(captionItems()).toEqual(["First 3 cues, read as UTF-8"]);
    expect(gridRows()).toHaveLength(3);
  });

  it("shows the read-back of the written file with the same components", () => {
    const done = (info: DesktopInspection, readBack: DesktopInspection | null, to: string) =>
      render(<Stage>{filePanel({ ...PHASES.done, info, to, readBack }, {}, { target: to })}</Stage>);
    done(FAMILY_FIXTURES.video, FAMILY_FIXTURES.video, "mp4");
    expect(gridRows()).toHaveLength(3);
    expect(captionItems()).toEqual([t("readBackHeader")]);
    cleanup();
    done(FAMILY_FIXTURES.archive, FAMILY_FIXTURES.archive, "zip");
    expect(gridRows()).toHaveLength(4);
    expect(captionItems()).toEqual([t("captionArchive")]);
    cleanup();
    done(FAMILY_FIXTURES.model, null, "stl");
    expect(document.querySelectorAll("dl.kv > div")).toHaveLength(4);
    expect(captionItems()).toEqual([t("captionSourceView")]);
  });

  it("puts no button, link or field inside a preview", () => {
    for (const info of Object.values(FAMILY_FIXTURES)) {
      show(info);
      expect(document.querySelectorAll(":is(.factlist, .slidemap, .kvfacts, .stagecap) :is(button, a, input, select)")).toHaveLength(0);
      cleanup();
    }
  });
});
