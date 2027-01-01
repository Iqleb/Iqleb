import type { PdfPagePlan } from "../../ipc.generated";
import { placement } from "../../testing/outlineFixtures";

const A4_W = 595.28;
const A4_H = 841.89;
const MARGIN_20MM = 56.69;

export const FOUR_PAGES: PdfPagePlan = {
  totalPages: 4,
  pages: [
    placement({ frame: 0 }),
    placement({ frame: 1, sourceWidthPx: 400, sourceHeightPx: 500, scale: 1, imageWidthPt: 481.9, imageHeightPt: 728.51, imageYPt: MARGIN_20MM }),
    placement({
      frame: 2,
      sourceWidthPx: 1000,
      sourceHeightPx: 500,
      pageWidthPt: A4_H,
      pageHeightPt: A4_W,
      imageXPt: MARGIN_20MM,
      imageYPt: 113.38,
      imageWidthPt: 728.51,
      imageHeightPt: 364.26,
      scale: 0.994,
    }),
    placement({ frame: 3, sourceWidthPx: 100, sourceHeightPx: 100, imageXPt: 260.14, imageYPt: 383.45, imageWidthPt: 75, imageHeightPt: 75, scale: 1 }),
  ],
};
