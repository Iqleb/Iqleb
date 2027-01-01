import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterAll, afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ invoke: (_cmd: string, _args: unknown): Promise<unknown> => Promise.resolve(null) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => host.invoke(cmd, args) }));

import { makeTranslator } from "../../i18n";
import type { DesktopInspection } from "../../ipc.generated";
import { inspection } from "../../testing/inspection";
import { PHASES } from "../../testing/stagePanels";
import { readyPhase, tableStage } from "../../testing/tableViews";

const t = makeTranslator("en");

beforeEach(() => {
  host.invoke = () => Promise.resolve(null);
  HTMLCanvasElement.prototype.getContext = (() => null) as typeof HTMLCanvasElement.prototype.getContext;
});

afterEach(cleanup);

afterAll(() => {
  Reflect.deleteProperty(HTMLCanvasElement.prototype, "getContext");
});

const photo = (image: Partial<NonNullable<DesktopInspection["image"]>> = {}, over: Partial<DesktopInspection> = {}) =>
  inspection({
    format: "png",
    family: "image",
    fileBytes: 2048,
    image: { width: 4032, height: 3024, colorType: "RGBA8", frames: 1, ...image },
    ...over,
  });
const inspect = () => screen.getByRole("button", { name: t("inspect") });
const outline = () => screen.queryByRole("navigation", { name: "The picture" });
const facts = () =>
  [...outline()!.querySelectorAll(".outline__facts > div")].map((fact) => [fact.querySelector("dt")!.textContent, fact.querySelector("dd")!.textContent]);
const captions = () => [...document.querySelectorAll(".filestage > .data__caption")].map((caption) => caption.textContent);

describe("the picture outline", () => {
  it("lists the size, format, size on disk and the engine's colour type", () => {
    render(tableStage(readyPhase(photo(), "/d/photo.png"), { target: "jpg" }));
    expect(outline()).toBeNull();
    fireEvent.click(inspect());
    expect(within(outline()!).getByRole("heading", { level: 2 }).textContent).toBe("The picture");
    expect(facts()).toEqual([
      ["Size", "4032 × 3024 px"],
      ["Format", "PNG"],
      ["On disk", "2.0 KB"],
      ["Colour", "RGBA8"],
    ]);
  });

  it("adds the frames only when the picture has more than one", () => {
    render(tableStage(readyPhase(photo({ frames: 12 }, { format: "gif" }), "/d/clip.gif"), { target: "png" }));
    fireEvent.click(inspect());
    expect(facts().at(-1)).toEqual(["Frames", "12"]);
  });

  it("leaves out the size on disk the engine did not report", () => {
    render(tableStage(readyPhase(photo({}, { fileBytes: null }), "/d/photo.png"), { target: "jpg" }));
    fireEvent.click(inspect());
    expect(facts().map(([label]) => label)).toEqual(["Size", "Format", "Colour"]);
  });

  it("captions the picture as the file as it is, with no view choice before converting", () => {
    render(tableStage(readyPhase(photo(), "/d/photo.png"), { target: "jpg" }));
    expect(captions()).toEqual(["The file as it is4032 × 3024 px"]);
    fireEvent.click(inspect());
    expect(captions()).toEqual(["The file as it is4032 × 3024 px"]);
    expect(document.querySelector(".viewbar")).toBeNull();
    expect(document.querySelector(".filestage [role=radiogroup]")).toBeNull();
  });

  it("describes the written picture once it was read back, under its own caption", () => {
    const back = photo({ width: 800, height: 600, colorType: "RGB8" }, { format: "jpeg", fileBytes: 1024 });
    render(tableStage({ ...PHASES.done, info: photo(), to: "jpg", readBack: back }, { target: "jpg" }));
    fireEvent.click(inspect());
    expect(facts()).toEqual([
      ["Size", "800 × 600 px"],
      ["Format", "JPG"],
      ["On disk", "1.0 KB"],
      ["Colour", "RGB8"],
    ]);
    expect(captions()).not.toContain("The file as it is");
  });

  it("is named and worded in Arabic", () => {
    render(tableStage(readyPhase(photo(), "/d/photo.png"), { target: "jpg" }, "ar"));
    fireEvent.click(screen.getByRole("button", { name: makeTranslator("ar")("inspect") }));
    const nav = screen.getByRole("navigation", { name: "الصورة" });
    expect([...nav.querySelectorAll("dt")].map((term) => term.textContent)).toEqual(["الحجم", "الصيغة", "على القرص", "اللون"]);
    expect(nav.querySelector("dd")!.textContent).toBe("\u20664032 × 3024\u2069 بكسل");
    expect([...nav.querySelectorAll("dd")].map((value) => [value.hasAttribute("dir"), value.firstElementChild!.tagName])).toEqual(Array(4).fill([false, "BDI"]));
  });
});
