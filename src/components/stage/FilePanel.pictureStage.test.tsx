import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ invoke: (_cmd: string, _args: unknown): Promise<unknown> => Promise.resolve(null) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => host.invoke(cmd, args) }));

import { makeTranslator } from "../../i18n";
import { COMMAND_IMAGE_THUMBNAIL, type DesktopInspection } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";
import { PHASES } from "../../testing/stagePanels";
import { captionItems } from "../../testing/stagePreview";
import { readyPhase, tableStage } from "../../testing/tableViews";

const t = makeTranslator("en");
const asked: string[] = [];
const waiting: ((bytes: ArrayBuffer) => void)[] = [];

beforeEach(() => {
  asked.length = 0;
  host.invoke = (cmd, args) => {
    if (cmd !== COMMAND_IMAGE_THUMBNAIL) return Promise.resolve(null);
    asked.push((args as { path: string }).path);
    return new Promise((resolve) => waiting.push(resolve));
  };
  HTMLCanvasElement.prototype.getContext = (() => null) as typeof HTMLCanvasElement.prototype.getContext;
});
afterEach(async () => {
  await act(async () => waiting.splice(0).forEach((resolve) => resolve(new ArrayBuffer(0))));
  cleanup();
});
afterAll(() => {
  Reflect.deleteProperty(HTMLCanvasElement.prototype, "getContext");
});

const photo = (format: DesktopInspection["format"], width: number, height: number, colorType: string, fileBytes: number) =>
  inspection({ format, family: "image", fileBytes, image: { width, height, colorType, frames: 1 } });
const source = photo("png", 4032, 3024, "RGBA8", 2048);
const back = photo("jpeg", 800, 600, "RGB8", 1024);
const done = (readBack: DesktopInspection | null) =>
  tableStage({ ...PHASES.done, path: "/d/photo.png", info: source, to: "jpg", readBack }, { target: "jpg" });
const titles = () => [...document.querySelectorAll(".picpair__fig figcaption b")].map((title) => title.textContent);
const choice = () => screen.queryByRole("radiogroup", { name: t("viewLabel") });
const inspect = () => screen.getByRole("button", { name: t("inspect") });

describe("a picture on the stage", () => {
  it("is shown once, as the file as it is, with no view choice before converting", () => {
    render(tableStage(readyPhase(source, "/d/photo.png"), { target: "jpg" }));
    expect(asked).toEqual(["/d/photo.png"]);
    expect(titles()).toEqual([]);
    expect(captionItems()).toEqual(["The file as it is", "4032 × 3024 px"]);
    fireEvent.click(inspect());
    expect(choice()).toBeNull();
    for (const name of ["Result", "Original", "Side by side", "Fit", "100%"]) expect(screen.queryByRole("radio", { name })).toBeNull();
  });

  it("stands beside the result once the result was read back, each under its own title", () => {
    render(done(back));
    expect(titles()).toEqual(["The original", "The result"]);
    expect(asked).toEqual(["/d/photo.png", PHASES.done.outcome.outputPath]);
    expect(captionItems()).toEqual(["The picture as JPG holds it", "800 × 600 px"]);
    expect(choice()).toBeNull();
  });

  it("offers Result, Original and Side by side in Inspect on the done face, and each one changes what is drawn", () => {
    render(done(back));
    fireEvent.click(inspect());
    expect([...choice()!.querySelectorAll("[role=radio]")].map((item) => [item.textContent, item.getAttribute("aria-checked")])).toEqual([
      ["Result", "false"],
      ["Original", "false"],
      ["Side by side", "true"],
    ]);
    expect(document.querySelectorAll(".picpair canvas")).toHaveLength(2);
    fireEvent.click(screen.getByRole("radio", { name: "Result" }));
    expect(titles()).toEqual(["The result"]);
    fireEvent.click(screen.getByRole("radio", { name: "Original" }));
    expect(titles()).toEqual(["The original"]);
    expect(captionItems()).toEqual(["The file as it is", "4032 × 3024 px"]);
    fireEvent.click(screen.getByRole("radio", { name: "Side by side" }));
    expect(titles()).toEqual(["The original", "The result"]);
    for (const name of ["Fit", "100%"]) expect(screen.queryByRole("radio", { name })).toBeNull();
  });

  it("shows only the original, with the existing caption, when the result could not be read back", () => {
    render(done(null));
    expect(asked).toEqual(["/d/photo.png"]);
    expect(titles()).toEqual([]);
    expect(document.body.textContent).toContain(t("captionSourceView"));
    fireEvent.click(inspect());
    expect(choice()).toBeNull();
  });
});
