import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/react";
import type { DesktopInspection } from "../../ipc.generated";
import { inShell, openAllSettings } from "../../testing/settingsTab";
import { filePanel } from "../../testing/stagePanels";
import { inspection } from "../../testing/inspection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

afterEach(cleanup);

const collections = [
  {
    part: "font",
    format: "ttc",
    info: (members: number) => inspection({ format: "ttc", family: "font", font: { members } as DesktopInspection["font"] }),
    targets: ["ttf", "otf", "woff", "woff2"],
    otherTarget: "png",
  },
  {
    part: "slide",
    format: "pptx",
    info: (slides: number) =>
      inspection({
        format: "pptx",
        family: "presentation",
        presentation: { slides, hiddenSlides: [], unsupported: [] } as unknown as DesktopInspection["presentation"],
      }),
    targets: ["png", "jpg"],
    otherTarget: "pdf",
  },
];

describe.each(collections)("FilePanel every-$part control", ({ part, format, info, targets, otherTarget }) => {
  const keep = new RegExp(`Keep the ${part}s already written`);

  function renderReady(target: string, count = 3, allFrames = false) {
    render(
      inShell(
        filePanel({ name: "ready", path: `a.${format}`, info: info(count), sheet: null }, {}, { target, allFrames, keepPartial: false, setKeepPartial: () => {} }),
      ),
    );
    openAllSettings();
  }

  it.each(targets)("offers the control for several parts going to %s", (target) => {
    renderReady(target);
    expect(screen.getByLabelText(`Convert every ${part}`)).toBeTruthy();
  });

  it("offers no control for one part or for another kind of target", () => {
    renderReady(targets[0], 1);
    expect(screen.queryByLabelText(`Convert every ${part}`)).toBeNull();
    cleanup();
    renderReady(otherTarget);
    expect(screen.queryByLabelText(`Convert every ${part}`)).toBeNull();
  });

  it("offers the keep-partial choice and the count only once every part is chosen", () => {
    const target = targets.at(-1)!;
    renderReady(target);
    expect(screen.queryByLabelText(keep)).toBeNull();
    cleanup();
    renderReady(target, 7, true);
    expect(screen.getByLabelText(keep)).toBeTruthy();
    expect(screen.getByRole("button", { name: `Convert 7 ${part}s` })).toBeTruthy();
  });
});
