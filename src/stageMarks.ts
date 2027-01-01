import { TARGET_FAMILIES } from "./formats.generated";
import type { TKey } from "./i18n";
import type { DesktopInspection, PresentationInspection } from "./ipc.generated";

type StageMarks = { scanned: TKey | null; picture: TKey | null };

const SCANNED_NOTICE = "pdf-scanned";
const PLAIN_TEXT_NOTICE = "plain-text";

export const PICTURE_PAGES: readonly string[] = ["docx", "pptx"];

export function isTableTarget(target: string): boolean {
  return Object.hasOwn(TARGET_FAMILIES, target) && TARGET_FAMILIES[target] === "tabular";
}

export function stageMarks(info: DesktopInspection, target: string, notices: readonly { id: string }[]): StageMarks {
  const has = (id: string) => notices.some((notice) => notice.id === id);
  const scanned = !info.pdf || !has(SCANNED_NOTICE) ? null : PICTURE_PAGES.includes(target) ? "markStaysPicture" : isTableTarget(target) ? "markNoTables" : "markPictureLeftOut";
  const picture = target === "plain-text" && has(PLAIN_TEXT_NOTICE) ? "markPictureLeftOut" : null;
  return { scanned, picture };
}

const KIND_WORDS = new Map<string, TKey>([
  ["chart", "slideChart"],
  ["smartart", "slideSmartArt"],
  ["ole-object", "slideObject"],
  ["media", "slideMedia"],
  ["ink", "slideInk"],
  ["3d-model", "slideModel"],
  ["metafile", "pictureRow"],
  ["picture-format", "pictureRow"],
  ["animation", "slideAnimation"],
  ["transition", "slideTransition"],
]);
const WITHOUT_BOX = new Set(["animation", "transition"]);

export type SlideMark = { words: Set<TKey>; boxed: boolean };

export function slideMarks(deck: PresentationInspection): Map<number, SlideMark> {
  const marks = new Map<number, SlideMark>();
  const at = (slide: number) => {
    let mark = marks.get(slide);
    if (!mark) marks.set(slide, (mark = { words: new Set(), boxed: false }));
    return mark;
  };
  for (const { kind, slides } of deck.unsupported) {
    for (const slide of slides) {
      const mark = at(slide);
      mark.words.add(KIND_WORDS.get(kind) ?? "slideOtherObject");
      mark.boxed ||= !WITHOUT_BOX.has(kind);
    }
  }
  for (const slide of deck.hiddenSlides) at(slide).words.add("slideHidden");
  return marks;
}
