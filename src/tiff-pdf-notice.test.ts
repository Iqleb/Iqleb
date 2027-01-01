import { expect, it } from "vitest";
import { makeTranslator } from "./i18n";
import { framesNeedOption, railMessages } from "./messages";
import type { DesktopInspection } from "./ipc.generated";
import { inspection } from "./testing/inspection";

const info = (format: string, frames = 3) =>
  inspection({ format: format as DesktopInspection["format"], family: "image", image: { width: 32, height: 24, colorType: "rgb8", frames } });
const t = makeTranslator("en");
const ids = (format: string, target: string) => railMessages(info(format), target, false, t).map((m) => m.id);

it("does not tell a multi-page TIFF going to PDF that only its first page is converted", () => {
  expect(ids("tiff", "pdf")).not.toContain("frames");
  expect(framesNeedOption(info("tiff"), "pdf")).toBe(false);
});
it.each(["gif", "webp", "png"])("still tells an animated %s going to PDF that only its first frame is converted", (format) => {
  expect(ids(format, "pdf")).toContain("frames");
  expect(framesNeedOption(info(format), "pdf")).toBe(true);
});
it.each(["png", "jpg", "webp", "bmp"])("keeps the notice for a multi-page TIFF going to %s", (target) => {
  expect(ids("tiff", target)).toContain("frames");
  expect(framesNeedOption(info("tiff"), target)).toBe(true);
});
it("shows nothing for a single-frame image", () => {
  expect(framesNeedOption(info("gif", 1), "pdf")).toBe(false);
  expect(framesNeedOption(info("tiff", 1), "png")).toBe(false);
});
it("never reads the image of a file without one", () => {
  expect(framesNeedOption({ ...info("csv"), image: null }, "pdf")).toBe(false);
});
