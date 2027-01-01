import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import type { FolderPlan as Plan } from "../../ipc.generated";
import { type ImageOptions } from "../../state";
import { folderPlan, handlers } from "../../testing/folderPlan";
import { InspectShell } from "../../testing/inspectShell";
import { CODES } from "../../testing/locales";
import { openAllSettings } from "../../testing/settingsTab";
import { inspection } from "../../testing/inspection";
import { videoInfo } from "../../tests/video-streams/fixtures";
import { openPlan } from "../plan/model";
import { StripMetadataField } from "./StripMetadataField";
import { filePanel } from "../../testing/stagePanels";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => new Promise(() => {})) }));
afterEach(cleanup);

const IMAGE: ImageOptions = { quality: 80, lossless: false, stripMetadata: true };
const box = (name = "Remove camera and location data") => screen.queryByRole<HTMLInputElement>("checkbox", { name });

describe("the choice about camera and location data", () => {
  it.each(CODES)("shows the setting and gives back the changed one in %s", (lang) => {
    const setOptions = vi.fn();
    const t = makeTranslator(lang);
    render(
      <I18nContext.Provider value={t}>
        <StripMetadataField options={IMAGE} setOptions={setOptions} />
      </I18nContext.Provider>,
    );
    const field = box(t("imageStripMetadata"))!;
    expect(field.checked).toBe(true);
    expect(t("imageStripMetadata")).not.toContain("EXIF");
    fireEvent.click(field);
    expect(setOptions).toHaveBeenCalledWith({ ...IMAGE, stripMetadata: false });
  });

  const letter = inspection({ format: "docx", family: "document" });
  it.each([
    ["clip.mkv", "mp4", true, videoInfo()],
    ["clip.mkv", "m4a", true, videoInfo()],
    ["clip.mkv", "wav", false, videoInfo()],
    ["letter.docx", "html", true, letter],
    ["letter.docx", "markdown", false, letter],
  ])("stands among the settings of %s going to %s: %s", (path, target, shown, info) => {
    const phase = { name: "ready", path, info, sheet: null } as const;
    render(
      <InspectShell phase={phase}>
        {filePanel(phase, {}, { target, image: IMAGE, onAgain: undefined })}
      </InspectShell>,
    );
    openAllSettings();
    expect(box() !== null).toBe(shown);
  });

  it.each([
    ["mov", "video", "mkv", true],
    ["jpeg", "image", "png", false],
    ["docx", "document", "epub", true],
    ["markdown", "document", "epub", false],
  ] as const)("stands among the settings of a folder with a %s file going to %s: %s", (format, family, to, shown) => {
    const plan: Plan = { root: "/d/trip", files: [{ path: `/d/trip/a.${format}`, rel: `a.${format}`, bytes: 10, format, family }] };
    const phase = openPlan("/d/trip", plan, { [format]: { to, updatedAt: 1 } });
    render(<InspectShell phase={phase}>{folderPlan(phase, handlers())}</InspectShell>);
    fireEvent.click(document.querySelector(".planline")!);
    expect(box() !== null).toBe(shown);
  });

  it("gives back the choice made for a folder", () => {
    const setImage = vi.fn();
    const plan: Plan = { root: "/d/trip", files: [{ path: "/d/trip/a.mov", rel: "a.mov", bytes: 10, format: "mov", family: "video" }] };
    const phase = openPlan("/d/trip", plan, { mov: { to: "mkv", updatedAt: 1 } });
    render(<InspectShell phase={phase}>{folderPlan(phase, handlers(), { setImage })}</InspectShell>);
    fireEvent.click(document.querySelector(".planline")!);
    fireEvent.click(box()!);
    expect(setImage).toHaveBeenCalledWith(expect.objectContaining({ stripMetadata: false }));
  });
});
