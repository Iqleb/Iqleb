import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import type { DesktopInspection } from "../../ipc.generated";
import { COMMAND_IMAGE_THUMBNAIL } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";
import { Stage } from "../../testing/stagePanels";
import { captionItems } from "../../testing/stagePreview";
import type { Lang } from "../../i18n";
import { PicturePair, type PictureResult, type PictureView } from "./PicturePair";

const waiting: ((bytes: ArrayBuffer) => void)[] = [];

beforeEach(() => {
  invoke.mockReset();
  invoke.mockImplementation(() => new Promise((resolve) => waiting.push(resolve)));
});
afterEach(async () => {
  await act(async () => waiting.splice(0).forEach((resolve) => resolve(new ArrayBuffer(0))));
  cleanup();
});

const photo = (format: DesktopInspection["format"], width: number, height: number, colorType = "RGBA8") =>
  inspection({ format, family: "image", image: { width, height, colorType, frames: 1 } });
const source = photo("png", 4032, 3024);
const written: PictureResult = { path: "/d/out/photo.jpg", format: "jpeg", bytes: 1024, sourceBytes: 4096, read: photo("jpeg", 800, 600, "RGB8") };

function show(result: PictureResult | null, view: PictureView = "both", info = source, lang: Lang = "en") {
  return render(
    <Stage lang={lang}>
      <PicturePair info={info} path="/d/photo.png" result={result} view={view} />
    </Stage>,
  );
}
const figures = () =>
  [...document.querySelectorAll(".picpair__fig")].map((figure) => [...(figure.querySelector("figcaption")?.children ?? [])].map((part) => part.textContent));
const asked = () => invoke.mock.calls.filter(([command]) => command === COMMAND_IMAGE_THUMBNAIL).map(([, args]) => (args as { path: string }).path);

describe("the picture stage", () => {
  it("shows the file as it is, once, before converting", () => {
    show(null);
    expect(figures()).toEqual([[]]);
    expect(asked()).toEqual(["/d/photo.png"]);
    expect(captionItems()).toEqual(["The file as it is", "4032 × 3024 px"]);
    expect(document.querySelector(".picpair")!.getAttribute("data-count")).toBeNull();
  });

  it("puts the original and the result side by side, each under its format and size", () => {
    show(written);
    expect(figures()).toEqual([
      ["The original", "PNG · 4.0 KB"],
      ["The result", "JPG · 1.0 KB"],
    ]);
    expect(asked()).toEqual(["/d/photo.png", "/d/out/photo.jpg"]);
    expect(document.querySelector(".picpair")!.getAttribute("data-count")).toBe("2");
    expect(captionItems()).toEqual(["The picture as JPG holds it", "800 × 600 px"]);
  });

  it("shows the result alone or the original alone when asked", () => {
    show(written, "result");
    expect(figures()).toEqual([["The result", "JPG · 1.0 KB"]]);
    expect(captionItems()).toEqual(["The picture as JPG holds it", "800 × 600 px"]);
    cleanup();
    show(written, "original");
    expect(figures()).toEqual([["The original", "PNG · 4.0 KB"]]);
    expect(captionItems()).toEqual(["The file as it is", "4032 × 3024 px"]);
    expect(document.querySelector(".picpair")!.getAttribute("data-count")).toBe("1");
  });

  it("shows only the original, uncaptioned, when the result could not be read back", () => {
    show({ ...written, read: null });
    expect(figures()).toEqual([[]]);
    expect(asked()).toEqual(["/d/photo.png"]);
    expect(captionItems()).toEqual([]);
  });

  it("shows the written picture alone when the source was not a picture", () => {
    show(written, "both", inspection({ format: "svg", family: "image" }));
    expect(figures()).toEqual([[]]);
    expect(asked()).toEqual(["/d/out/photo.jpg"]);
  });

  it("is worded in Arabic", () => {
    show(written, "both", source, "ar");
    expect(document.body.textContent).not.toMatch(/The original|The result|holds it/);
    expect(figures()).toHaveLength(2);
  });
});
