import type { TKey, Translator } from "../../i18n";
import type { DesktopInspection, PdfPagePlan } from "../../ipc.generated";
import { formatNumber } from "../../numbers";
import { isTableTarget } from "../../stageMarks";
import { scannedPages, type Held } from "./outlines";

export type Surface = "document" | "paper" | "preview";
export type FamilyView = "result" | "structure" | "allPages" | "onePage" | "streams" | "tags";

export const VIEW_LABELS: Record<FamilyView, TKey> = {
  result: "pictureViewResult",
  structure: "viewStructure",
  allPages: "viewAllPages",
  onePage: "viewOnePage",
  streams: "outlineStreams",
  tags: "viewTags",
};

export function structureRows(info: DesktopInspection, t: Translator): { label: string; value: string }[] {
  const number = (value: number) => formatNumber(t.lang, value);
  const list = (pages: number[]) => new Intl.ListFormat(t.lang, { style: "long", type: "conjunction" }).format(pages.map(number));
  const rows: { label: string; value: string }[] = [];
  const counted = (pictures: number) => rows.push({ label: t("structurePictures"), value: t("structureCounted", { pictures: number(pictures) }) });
  if (info.pdf) {
    const pdf = info.pdf;
    rows.push({ label: t("outlinePages"), value: number(pdf.pages) });
    if (pdf.tables > 0) {
      const found = pdf.pdfTables ?? [];
      const pages = [...new Set(found.map((table) => table.page))].sort((a, b) => a - b);
      rows.push({
        label: t("structureTables"),
        value:
          found.length === pdf.tables
            ? t("factPair", { first: number(pdf.tables), second: t("structureOnPages", { count: pages.length, pages: list(pages) }) })
            : number(pdf.tables),
      });
    }
    if (pdf.images > 0) counted(pdf.images);
    const scanned = scannedPages(info);
    if (pdf.imageFallbackPages > 0 || scanned.length > 0) {
      rows.push({
        label: t("structureScanned"),
        value:
          scanned.length > 0 && scanned.length >= pdf.imageFallbackPages
            ? t("factPair", { first: number(scanned.length), second: t("structureOnPages", { count: scanned.length, pages: list(scanned) }) })
            : number(pdf.imageFallbackPages),
      });
    }
  } else if (info.document) {
    if (info.document.headings > 0) rows.push({ label: t("structureHeadings"), value: number(info.document.headings) });
    if (info.document.paragraphs > 0) rows.push({ label: t("structureParagraphs"), value: number(info.document.paragraphs) });
    if (info.document.tables > 0) rows.push({ label: t("structureTables"), value: number(info.document.tables) });
    if (info.document.images > 0) counted(info.document.images);
  }
  return rows;
}

const hasTags = (info: DesktopInspection): boolean =>
  !!info.audio && ((info.audio.tags?.length ?? 0) > 0 || info.audio.coverBytes !== undefined);

export function familyViews(surface: Surface | null, info: DesktopInspection, plan: PdfPagePlan | null, t: Translator): readonly FamilyView[] {
  if (surface === "document") return structureRows(info, t).length > 0 ? ["result", "structure"] : [];
  if (surface === "paper") return plan && plan.pages.length > 1 ? ["allPages", "onePage"] : [];
  if (surface === "preview" && !info.presentation && !info.video && hasTags(info)) return ["streams", "tags"];
  return [];
}

export function heldBy(surface: Surface | null, view: FamilyView | null, info: DesktopInspection, target: string, before: boolean): Held {
  if (surface === "document") return view === "structure" ? null : before && info.pdf && isTableTarget(target) ? "tables" : "reading";
  if (surface === "paper") return "paper";
  if (surface === "preview") return view === "tags" ? null : "list";
  return null;
}
