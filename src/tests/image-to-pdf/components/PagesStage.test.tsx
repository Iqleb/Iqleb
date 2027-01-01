import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ invoke: (_cmd: string, _args: unknown): Promise<unknown> => Promise.resolve(null) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: (cmd: string, args: unknown) => host.invoke(cmd, args) }));

import { PAGE_PLAN_DEBOUNCE_MS } from "../../../hooks/usePdfPagePlan";
import { makeTranslator } from "../../../i18n";
import { COMMAND_IMAGE_THUMBNAIL, COMMAND_PLAN_PDF_PAGES, type PdfPagePlan } from "../../../ipc.generated";
import type { PdfOptions } from "../../../state";
import { scan } from "../../../testing/outlineFixtures";
import { captionItems } from "../../../testing/stagePreview";
import { readyPhase, tableStage } from "../../../testing/tableViews";
import { PDF_DEFAULTS } from "../fixtures";
import { FOUR_PAGES } from "../pagePlans";

const t = makeTranslator("en");
const phase = readyPhase(scan, "/d/scan.tiff");
const A4: PdfOptions = { ...PDF_DEFAULTS, pageSize: "a4" };

const plans: { args: { input: string; pdf: { marginMm: number; pageSize: string; allFrames: boolean } }; resolve: (plan: PdfPagePlan) => void; reject: (error: unknown) => void }[] = [];
const thumbnails: ((bytes: ArrayBuffer) => void)[] = [];

beforeEach(() => {
  vi.useFakeTimers();
  plans.length = 0;
  host.invoke = (cmd, args) => {
    if (cmd === COMMAND_PLAN_PDF_PAGES) return new Promise((resolve, reject) => plans.push({ args: args as (typeof plans)[number]["args"], resolve, reject }));
    if (cmd === COMMAND_IMAGE_THUMBNAIL) return new Promise((resolve) => thumbnails.push(resolve));
    return Promise.resolve(null);
  };
});
afterEach(async () => {
  await act(async () => thumbnails.splice(0).forEach((resolve) => resolve(new ArrayBuffer(0))));
  cleanup();
  vi.useRealTimers();
});

const stage = (pdf: PdfOptions, target = "pdf") => tableStage(phase, { target, pdf, allFrames: true });
const tick = () => act(async () => vi.advanceTimersByTime(PAGE_PLAN_DEBOUNCE_MS));
const answer = (index: number) => act(async () => plans[index].resolve(FOUR_PAGES));
const papers = () => document.querySelectorAll(".paper");

describe("a picture going to PDF on the stage", () => {
  it("draws the engine's pages in place of the picture, and says it is laying them out until they arrive", async () => {
    render(stage(A4));
    expect(screen.getByRole("status", { name: "" }).textContent).toBe("Laying out the pages…");
    expect(document.querySelector(".image-preview")).toBeNull();
    await tick();
    expect(plans.map((plan) => plan.args)).toEqual([{ input: "/d/scan.tiff", pdf: expect.objectContaining({ pageSize: "a4", marginMm: 0, allFrames: true }) }]);
    await answer(0);
    expect(papers()).toHaveLength(4);
    expect(document.querySelector("[data-planning]")).toBeNull();
    expect(captionItems()).toEqual(["Every page as it will sit in the PDF"]);
  });

  it("asks once more when the margin goes from 0 to 20, keeps the drawing meanwhile, then shows the margin line while Adjust is open", async () => {
    const view = render(stage(A4));
    await tick();
    await answer(0);
    view.rerender(stage({ ...A4, marginMm: 20 }));
    expect(plans).toHaveLength(1);
    expect(papers()).toHaveLength(4);
    await tick();
    expect(plans).toHaveLength(2);
    expect(plans[1].args.pdf.marginMm).toBe(20);
    expect(papers()).toHaveLength(4);
    await answer(1);
    await tick();
    expect(plans).toHaveLength(2);
    expect(document.querySelector(".paper__margin")).toBeNull();
    fireEvent.click(document.querySelector<HTMLButtonElement>(".plan button")!);
    expect(document.querySelectorAll(".paper__margin")).toHaveLength(4);
    expect(captionItems()).toEqual(["Every page as it will sit in the PDF", "the dashed line is the 20 mm margin"]);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(document.querySelector(".paper__margin")).toBeNull();
  });

  it("shows the margin line while Inspect is open", async () => {
    render(stage({ ...A4, marginMm: 20 }));
    await tick();
    await answer(0);
    fireEvent.click(screen.getByRole("button", { name: t("inspect") }));
    expect(document.querySelectorAll(".paper__margin")).toHaveLength(4);
  });

  it("shows the engine's refusal by the Convert button, draws no page and leaves Convert alone", async () => {
    render(stage(A4));
    await tick();
    await act(async () => plans[0].reject({ kind: "read-failed", message: "frame 3 is damaged", fields: {} }));
    expect(papers()).toHaveLength(0);
    expect(document.querySelector(".image-preview")).toBeNull();
    const alert = screen.getByRole("alert");
    expect(alert.closest(".bar")).not.toBeNull();
    expect(alert.querySelector("strong")!.textContent).not.toBe("");
    expect(alert.textContent).toContain("frame 3 is damaged");
    expect(alert.closest(".bar")!.querySelector<HTMLButtonElement>("button.primary")!.disabled).toBe(false);
  });

  it("keeps the picture itself for any other target, and asks for no page plan", async () => {
    render(stage(A4, "png"));
    await tick();
    expect(plans).toHaveLength(0);
    expect(document.querySelector(".image-preview")).not.toBeNull();
    expect(papers()).toHaveLength(0);
  });
});
