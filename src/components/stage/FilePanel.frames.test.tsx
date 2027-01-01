import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import type { DesktopInspection, InputFormat } from "../../ipc.generated";
import { inShell, openAllSettings } from "../../testing/settingsTab";
import { filePanel } from "../../testing/stagePanels";
import { inspection } from "../../testing/inspection";

vi.mock("@tauri-apps/api/core", () => ({ invoke: () => new Promise(() => {}) }));

afterEach(cleanup);

const imageInfo = (format: InputFormat): DesktopInspection => inspection({
  format,
  family: "image",
  image: { width: 60, height: 20, colorType: "RGBA8", frames: 3 },
});

function renderReady(format: InputFormat, target: string) {
  render(
    inShell(
      filePanel({ name: "ready", path: `a.${format}`, info: imageInfo(format), sheet: null }, {}, { target }),
    ),
  );
  openAllSettings();
}

describe("FilePanel frame option", () => {
  it("offers no frame box and no notice for a multi-page TIFF going to PDF", () => {
    renderReady("tiff", "pdf");
    expect(screen.queryByLabelText("Put every frame in the PDF, one per page")).toBeNull();
    expect(screen.queryByText(/Only the first is converted/)).toBeNull();
  });

  it("offers the PDF frame box and the notice for an animated GIF", () => {
    renderReady("gif", "pdf");
    expect(screen.getByLabelText("Put every frame in the PDF, one per page")).toBeTruthy();
    fireEvent.click(document.querySelector("[data-count]")!);
    expect(screen.getByText(/Only the first is converted/)).toBeTruthy();
  });

  it("keeps the frame box and the notice for a multi-page TIFF going to PNG", () => {
    renderReady("tiff", "png");
    expect(screen.getByLabelText("Convert every frame")).toBeTruthy();
    fireEvent.click(document.querySelector("[data-count]")!);
    expect(screen.getByText(/Only the first is converted/)).toBeTruthy();
  });
});
