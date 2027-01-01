import { cleanup, render, screen, waitFor } from "@testing-library/react";
import { useLayoutEffect } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import { COMMAND_IMAGE_THUMBNAIL } from "../../ipc.generated";
import { deferred } from "../../testing/deferred";
import { ImageThumbnail } from "./ImagePreview";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

const t = makeTranslator("en");
const drawImage = vi.fn();
const close = vi.fn();

beforeEach(() => {
  vi.stubGlobal("createImageBitmap", vi.fn(() => Promise.resolve({ width: 60, height: 20, close })));
  HTMLCanvasElement.prototype.getContext = vi.fn(() => ({ drawImage })) as unknown as HTMLCanvasElement["getContext"];
});

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  invoke.mockReset();
  drawImage.mockReset();
  close.mockReset();
});

function renderPreview() {
  return render(
    <I18nContext.Provider value={t}>
      <ImageThumbnail path="C:/photos/sunset.png" />
    </I18nContext.Provider>,
  );
}

function CommitObserver({ onLayout }: { onLayout: () => void }) {
  useLayoutEffect(onLayout);
  return null;
}

describe("ImageThumbnail", () => {
  it("paints the thumbnail from the host on a canvas at its own size", async () => {
    invoke.mockResolvedValue(new ArrayBuffer(8));
    renderPreview();
    const canvas = document.querySelector("canvas")!;
    expect(canvas.hidden).toBe(true);
    await waitFor(() => expect(canvas.hidden).toBe(false));
    expect(screen.getByRole("img", { name: "Preview of sunset.png" })).toBe(canvas);
    expect(invoke).toHaveBeenCalledWith(COMMAND_IMAGE_THUMBNAIL, { path: "C:/photos/sunset.png" });
    expect([canvas.width, canvas.height]).toEqual([60, 20]);
    expect(drawImage).toHaveBeenCalledOnce();
    expect(close).toHaveBeenCalledOnce();
  });

  it("says so when the host cannot give a thumbnail", async () => {
    invoke.mockRejectedValue({ kind: "invalid-data", message: "bad image", fields: {} });
    renderPreview();
    expect(await screen.findByText("No preview for this image")).toBeTruthy();
    expect(document.querySelector("canvas")!.hidden).toBe(true);
  });

  it("hides the canvas at DOM commit before effects run when path changes", async () => {
    const first = deferred<ArrayBuffer>();
    const second = deferred<ArrayBuffer>();
    invoke.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);

    let hiddenAtCommit: boolean | undefined;
    const view = render(
      <I18nContext.Provider value={t}>
        <ImageThumbnail path="C:/photos/first.png" />
        <CommitObserver onLayout={() => { hiddenAtCommit = document.querySelector("canvas")?.hidden; }} />
      </I18nContext.Provider>,
    );
    const canvas = document.querySelector("canvas")!;
    first.resolve(new ArrayBuffer(8));
    await waitFor(() => expect(canvas.hidden).toBe(false));

    view.rerender(
      <I18nContext.Provider value={t}>
        <ImageThumbnail path="C:/photos/second.png" />
        <CommitObserver onLayout={() => { hiddenAtCommit = document.querySelector("canvas")?.hidden; }} />
      </I18nContext.Provider>,
    );
    expect(hiddenAtCommit).toBe(true);
    expect(canvas.hidden).toBe(true);

    second.resolve(new ArrayBuffer(8));
    await waitFor(() => expect(canvas.hidden).toBe(false));
  });

  it("hides the canvas at DOM commit when frame changes and calls clearRect when available", async () => {
    const clearRect = vi.fn();
    HTMLCanvasElement.prototype.getContext = vi.fn(() => ({ drawImage, clearRect })) as unknown as HTMLCanvasElement["getContext"];
    const first = deferred<ArrayBuffer>();
    const second = deferred<ArrayBuffer>();
    invoke.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);

    let hiddenAtCommit: boolean | undefined;
    const view = render(
      <I18nContext.Provider value={t}>
        <ImageThumbnail path="C:/photos/anim.gif" frame={0} />
        <CommitObserver onLayout={() => { hiddenAtCommit = document.querySelector("canvas")?.hidden; }} />
      </I18nContext.Provider>,
    );
    const canvas = document.querySelector("canvas")!;
    first.resolve(new ArrayBuffer(8));
    await waitFor(() => expect(canvas.hidden).toBe(false));

    view.rerender(
      <I18nContext.Provider value={t}>
        <ImageThumbnail path="C:/photos/anim.gif" frame={1} />
        <CommitObserver onLayout={() => { hiddenAtCommit = document.querySelector("canvas")?.hidden; }} />
      </I18nContext.Provider>,
    );
    expect(hiddenAtCommit).toBe(true);
    expect(canvas.hidden).toBe(true);
    expect(clearRect).toHaveBeenCalledWith(0, 0, 60, 20);

    second.resolve(new ArrayBuffer(8));
    await waitFor(() => expect(canvas.hidden).toBe(false));
  });
});
