import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { toAppError } from "../i18n";
import { COMMAND_PLAN_PDF_PAGES, type AppError, type PdfPagePlan } from "../ipc.generated";
import { DEFAULT_PDF_OPTIONS, pdfArgs, type PdfOptions } from "../state";

export const PAGE_PLAN_DEBOUNCE_MS = 300;

type PdfPagePlanState =
  | { status: "ready"; path: string; plan: PdfPagePlan; marginMm: number; original: boolean }
  | { status: "refused"; path: string; error: AppError };

export type PdfPagePlanRequest = { path: string; pdf: PdfOptions; allFrames: boolean };

export function usePdfPagePlan(request: PdfPagePlanRequest | null): PdfPagePlanState | null {
  const [state, setState] = useState<PdfPagePlanState | null>(null);
  const active = request !== null;
  const path = request?.path ?? "";
  const pageSize = request?.pdf.pageSize;
  const marginMm = request?.pdf.marginMm ?? 0;
  const allFrames = request?.allFrames ?? false;

  useEffect(() => {
    if (!active || pageSize === undefined) {
      setState(null);
      return;
    }
    let current = true;
    const timer = setTimeout(() => {
      invoke<PdfPagePlan>(COMMAND_PLAN_PDF_PAGES, {
        input: path,
        pdf: pdfArgs({ ...DEFAULT_PDF_OPTIONS, pageSize, marginMm }, allFrames),
      }).then(
        (plan) => {
          if (current) setState({ status: "ready", path, plan, marginMm, original: pageSize === "original" });
        },
        (error) => {
          if (current) setState({ status: "refused", path, error: toAppError(error) });
        },
      );
    }, PAGE_PLAN_DEBOUNCE_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [active, path, pageSize, marginMm, allFrames]);

  return active && state?.path === path ? state : null;
}
