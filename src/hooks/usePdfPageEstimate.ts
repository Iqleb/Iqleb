import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { toAppError } from "../i18n";
import { COMMAND_ESTIMATE_PDF_PAGES, type AppError, type PdfPageEstimate } from "../ipc.generated";
import { pdfArgs, type PdfOptions } from "../state";

export const PDF_ESTIMATE_MAX_BYTES = 32 * 1024 * 1024;
const DEBOUNCE_MS = 300;

export type PdfPageEstimateState =
  | { status: "pending" }
  | { status: "ready"; pages: number; maxPages: number }
  | { status: "refused"; error: AppError };

export type PdfPageEstimateRequest = {
  path: string;
  sheet: string | null;
  allSheets: boolean;
  pdf: PdfOptions;
};

export function usePdfPageEstimate(request: PdfPageEstimateRequest | null): PdfPageEstimateState | null {
  const [state, setState] = useState<PdfPageEstimateState | null>(null);
  const { path, sheet, allSheets, pdf } = request ?? { path: "", sheet: null, allSheets: false, pdf: null };
  const active = request !== null;

  useEffect(() => {
    if (!active || pdf === null) {
      setState(null);
      return;
    }
    let current = true;
    setState({ status: "pending" });
    const timer = setTimeout(() => {
      invoke<PdfPageEstimate>(COMMAND_ESTIMATE_PDF_PAGES, {
        input: path,
        sheet,
        pdf: pdfArgs(pdf, false, allSheets),
      }).then(
        (estimate) => {
          if (current) setState({ status: "ready", pages: estimate.pages, maxPages: estimate.maxPages });
        },
        (error) => {
          if (current) setState({ status: "refused", error: toAppError(error) });
        },
      );
    }, DEBOUNCE_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [active, path, sheet, allSheets, pdf]);

  return active ? state : null;
}
