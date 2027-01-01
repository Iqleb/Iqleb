import { CAPTION_TARGET_DROPS } from "../../formats.generated";
import type { OutlineKind } from "../../hooks/useInspect";
import { isRtl, type Translator } from "../../i18n";
import type { DesktopInspection, PdfPagePlan } from "../../ipc.generated";
import { captionName } from "../../messages";
import { displayName } from "../../names";
import { formatNumber } from "../../numbers";
import { readingItems } from "../../preview";
import { codecName, languageName, streamCodec } from "../../stageFacts";
import { slideMarks } from "../../stageMarks";
import { isCollection } from "../stage/FontFacts";
import { pageLabel } from "../stage/PagesOnPaper";
import { streamName } from "../stage/StreamList";

export type Held = "reading" | "tables" | "paper" | "list" | null;
export type OutlineRow = { name: string; note?: string; warn?: boolean; target?: string };
export type FamilyOutline = { kind: OutlineKind; count?: number; rows: OutlineRow[]; facts?: boolean; empty?: string };
export type OutlineSource = {
  held: Held;
  target: string;
  pictureLeftOut?: boolean;
  plan?: PdfPagePlan | null;
  original?: boolean;
};

export function scannedPages(info: DesktopInspection): number[] {
  if (!info.pdf) return [];
  const pages = new Set<number>();
  for (const diagnostic of info.pdf.diagnostics) {
    if (diagnostic.action === "rasterized" && diagnostic.location.page !== null) pages.add(diagnostic.location.page);
  }
  for (const block of info.previewBlocks) if (block.kind === "imagePage" && block.page !== null) pages.add(block.page);
  return [...pages].sort((a, b) => a - b);
}

function readingPageTargets(info: DesktopInspection): Map<number, string> {
  const targets = new Map<number, string>();
  const items = readingItems(info.previewBlocks);
  items.forEach((item, index) => {
    if (item.kind === "page" && !targets.has(item.page)) targets.set(item.page, `item-${index}`);
    if (item.kind === "scanned") {
      for (let page = item.first; page <= item.last; page += 1) if (!targets.has(page)) targets.set(page, `item-${index}`);
    }
  });
  const pages = new Set(info.previewBlocks.flatMap((block) => (block.page === null ? [] : [block.page])));
  if (items.length > 0 && pages.size === 1) for (const page of pages) if (!targets.has(page)) targets.set(page, "item-0");
  return targets;
}

function pdfPages(info: DesktopInspection, held: Held, t: Translator): FamilyOutline {
  const pdf = info.pdf!;
  const tables = new Map<number, number>();
  const targets = held === "reading" ? readingPageTargets(info) : new Map<number, string>();
  (pdf.pdfTables ?? []).forEach((table, index) => {
    tables.set(table.page, (tables.get(table.page) ?? 0) + 1);
    if (held === "tables" && !targets.has(table.page)) targets.set(table.page, `table-${index}`);
  });
  const scanned = new Set(scannedPages(info));
  return {
    kind: "pages",
    count: pdf.pages,
    rows: Array.from({ length: pdf.pages }, (_, index) => {
      const page = index + 1;
      const count = tables.get(page) ?? 0;
      return {
        name: t("previewPage", { page }),
        ...(scanned.has(page) ? { note: t("pictureRow"), warn: true } : count > 0 ? { note: t("tableCount", { count }) } : {}),
        target: targets.get(page),
      };
    }),
  };
}

function documentOutline(info: DesktopInspection, source: OutlineSource, t: Translator): FamilyOutline | null {
  const rows: OutlineRow[] = [];
  readingItems(info.previewBlocks).forEach((item, index) => {
    const target = source.held === "reading" ? `item-${index}` : undefined;
    if (item.kind === "heading") rows.push({ name: item.text, target });
    else if (item.kind === "list") rows.push({ name: t("outlineList"), note: t("outlineItems", { count: item.items.length }), target });
    else if (item.kind === "table") {
      const columns = Math.max(...item.rows.map((row) => row.length));
      rows.push({ name: t("outlineTable"), note: t("outlineTableSize", { rows: item.rows.length, columns }), target });
    } else if (item.kind === "code") rows.push({ name: t("outlineCode"), note: t("outlineLines", { count: item.text.split("\n").length }), target });
    else if (item.kind === "picture") {
      rows.push({ name: t("pictureRow"), ...(source.pictureLeftOut ? { note: t("factLeftOut"), warn: true } : {}), target });
    }
  });
  return rows.length === 0 ? null : { kind: "outline", count: rows.length, rows };
}

function paperPages(plan: PdfPagePlan, source: OutlineSource, t: Translator): FamilyOutline {
  return {
    kind: "pages",
    count: plan.totalPages,
    rows: plan.pages.map((page, index) => ({
      name: t("previewPage", { page: index + 1 }),
      note: page.pageWidthPt > page.pageHeightPt ? t("pdfOrientationLandscape") : pageLabel(page, source.original ?? false, t),
      target: source.held === "paper" ? `page-${index + 1}` : undefined,
    })),
  };
}

function inPageOrder(text: string, t: Translator): string {
  return isRtl(t.lang) ? `\u2067${text}\u2069` : text;
}

function stagedOutline(info: DesktopInspection, source: OutlineSource, t: Translator): FamilyOutline | null {
  const row = (index: number) => (source.held === "list" ? `row-${index}` : undefined);
  if (info.presentation) {
    const marks = slideMarks(info.presentation);
    return {
      kind: "slides",
      count: info.presentation.slides,
      rows: Array.from({ length: info.presentation.slides }, (_, index) => {
        const mark = marks.get(index + 1);
        return {
          name: t("outlineSlide", { number: index + 1 }),
          ...(mark ? { note: [...mark.words].map((word) => t(word)).join(t("listSeparator")) } : {}),
          ...(mark?.boxed ? { warn: true } : {}),
          target: source.held === "list" ? `slide-${index + 1}` : undefined,
        };
      }),
    };
  }
  if (info.video) {
    const seen: Record<string, number> = {};
    return {
      kind: "streams",
      count: info.video.streams.length,
      rows: info.video.streams.map((stream, index) => ({
        name: streamName(stream, seen, t),
        note:
          stream.language === undefined
            ? streamCodec(stream.codec, t)
            : inPageOrder(t("outlineCodecLanguage", { codec: streamCodec(stream.codec, t), language: displayName(languageName(stream.language, t)) }), t),
        target: row(index),
      })),
    };
  }
  if (info.audio) {
    const codec = codecName(info.audio.codec, info.audio.bitDepth, t);
    return {
      kind: "streams",
      count: 1,
      rows: [{ name: t("streamAudio", { index: 1 }), note: info.audio.bitDepth === null ? codec : inPageOrder(codec, t), target: row(0) }],
    };
  }
  if (info.subtitle) {
    const drops = Object.hasOwn(CAPTION_TARGET_DROPS, source.target) ? CAPTION_TARGET_DROPS[source.target] : [];
    const entries = [
      ...info.subtitle.markup.map((entry) => ["captionConstruct", entry] as const),
      ...info.subtitle.timing.map((entry) => ["captionTiming", entry] as const),
    ];
    return {
      kind: "cues",
      count: info.subtitle.cues,
      rows: entries.map(([prefix, entry]) => ({
        name: captionName(prefix, entry.key, t) ?? entry.label,
        note: formatNumber(t.lang, entry.count),
        ...(drops.includes(entry.key) ? { warn: true } : {}),
      })),
      empty: t("outlineOnlyText"),
    };
  }
  if (info.archive) {
    const entries = info.archive.topLevelEntries;
    if (entries === undefined) return null;
    return {
      kind: "folders",
      count: entries.length,
      rows: entries.map((entry, index) => ({
        name: displayName(entry.directory && !entry.name.endsWith("/") ? `${entry.name}/` : entry.name),
        note: t("archiveFileCount", { count: entry.files }),
        target: row(index),
      })),
    };
  }
  if (info.font) {
    const font = info.font;
    if (isCollection(font)) {
      return {
        kind: "families",
        count: font.members ?? font.memberFonts!.length,
        rows: font.memberFonts!.map((member, index) => ({
          name: member.family === undefined ? member.outlines : displayName(member.family),
          ...(member.style === undefined ? {} : { note: displayName(member.style) }),
          target: row(index),
        })),
      };
    }
    return {
      kind: "font",
      facts: true,
      rows: [
        ...(font.family === undefined ? [] : [{ name: t("fontFamily"), note: displayName(font.family) }]),
        ...(font.style === undefined ? [] : [{ name: t("fontStyle"), note: displayName(font.style) }]),
        { name: t("fontOutlines"), note: font.outlines },
        ...(font.glyphCount === undefined ? [] : [{ name: t("fontGlyphs"), note: formatNumber(t.lang, font.glyphCount) }]),
        ...(font.variable ? [{ name: t("fontVariable"), note: t("fontVariableYes") }] : []),
      ],
    };
  }
  if (info.model) {
    return {
      kind: "model",
      facts: true,
      rows: [
        { name: t("modelTriangles"), note: formatNumber(t.lang, info.model.triangles) },
        { name: t("modelGroups"), note: formatNumber(t.lang, info.model.groups) },
        { name: t("modelMaterials"), note: formatNumber(t.lang, info.model.materials) },
      ],
    };
  }
  return null;
}

export function familyOutline(
  surface: "document" | "paper" | "preview" | null,
  info: DesktopInspection,
  source: OutlineSource,
  t: Translator,
): FamilyOutline | null {
  if (surface === "document") return info.pdf ? pdfPages(info, source.held, t) : documentOutline(info, source, t);
  if (surface === "paper") return source.plan ? paperPages(source.plan, source, t) : null;
  if (surface === "preview") return stagedOutline(info, source, t);
  return null;
}
