import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { useT } from "../../hooks/useI18n";
import { useOutlineMark } from "../../hooks/useInspect";
import type { Translator } from "../../i18n";
import type { PdfPagePlacement, PdfPagePlan } from "../../ipc.generated";
import { formatNumber } from "../../numbers";
import { ImageThumbnail } from "./ImagePreview";
import { StageCaption } from "./StageCaption";

const PAPERS_PX = { block: 267, inline: 267 };
const ONE_PAPER_PX = { block: 440, inline: 520 };
const TOUCHES_PT = 0.5;

export function paperScale(pages: readonly PdfPagePlacement[], most = PAPERS_PX): number {
  const tallest = Math.max(...pages.map((page) => page.pageHeightPt));
  const widest = Math.max(...pages.map((page) => page.pageWidthPt));
  return Math.min(most.block / tallest, most.inline / widest);
}

export function pageLabel(page: PdfPagePlacement, original: boolean, t: Translator): string {
  if (page.scale < 1) return t("pageScaled", { percent: formatNumber(t.lang, Math.max(1, Math.min(99, Math.round(page.scale * 100)))) });
  const inlineRoom = page.pageWidthPt - 2 * page.marginPt - page.imageWidthPt;
  const blockRoom = page.pageHeightPt - 2 * page.marginPt - page.imageHeightPt;
  return original || (inlineRoom > TOUCHES_PT && blockRoom > TOUCHES_PT) ? t("pageOwnSize") : t("pageFills");
}

function useInView(): [RefObject<HTMLLIElement | null>, boolean] {
  const ref = useRef<HTMLLIElement>(null);
  const [inView, setInView] = useState(typeof IntersectionObserver === "undefined");
  useEffect(() => {
    const item = ref.current;
    if (!item || typeof IntersectionObserver === "undefined") return;
    const observer = new IntersectionObserver((entries) => setInView(entries[entries.length - 1].isIntersecting), {
      root: item.closest(".paperpages"),
    });
    observer.observe(item);
    return () => observer.disconnect();
  }, []);
  return [ref, inView];
}

function Paper({
  path,
  name,
  page,
  number,
  scale,
  margin,
  label,
}: {
  path: string;
  name: string;
  page: PdfPagePlacement;
  number: number;
  scale: number;
  margin: boolean;
  label: string;
}) {
  const t = useT();
  const mark = useOutlineMark();
  const paper = useRef<HTMLDivElement>(null);
  const [item, inView] = useInView();
  const [painted, setPainted] = useState(false);
  const px = (points: number) => `${(points * scale).toFixed(2)}px`;
  const box = {
    "--paper-w": px(page.pageWidthPt),
    "--paper-h": px(page.pageHeightPt),
    "--pic-x": px(page.imageXPt),
    "--pic-y": px(page.pageHeightPt - page.imageYPt - page.imageHeightPt),
    "--pic-w": px(page.imageWidthPt),
    "--pic-h": px(page.imageHeightPt),
    "--paper-margin": px(page.marginPt),
  };
  const sizes = JSON.stringify(box);
  useLayoutEffect(() => {
    for (const [property, value] of Object.entries(JSON.parse(sizes) as Record<string, string>)) {
      paper.current?.style.setProperty(property, value);
    }
  }, [sizes]);
  return (
    <li ref={item} className="paperpages__page" {...mark(`page-${number}`)}>
      <figure>
        <div ref={paper} className="paper" dir="ltr">
          <div className="paper__pic">
            {(inView || painted) && (
              <ImageThumbnail
                path={path}
                frame={page.frame}
                label={t("pageOfName", { page: number, name })}
                silent
                onShown={() => setPainted(true)}
              />
            )}
          </div>
          {margin && page.marginPt > 0 && <div className="paper__margin" />}
        </div>
        <figcaption>
          <b>{t("previewPage", { page: number })}</b>
          <span>{label}</span>
        </figcaption>
      </figure>
    </li>
  );
}

export function PagesOnPaper({
  path,
  name,
  plan,
  original,
  marginMm,
  marginShown,
  only,
}: {
  path: string;
  name: string;
  plan: PdfPagePlan;
  original: boolean;
  marginMm: number;
  marginShown: boolean;
  only?: number;
}) {
  const t = useT();
  const scroller = useRef<HTMLDivElement>(null);
  const one = only !== undefined;
  useLayoutEffect(() => {
    if (scroller.current) scroller.current.scrollLeft = 0;
  }, [one]);
  if (plan.pages.length === 0) return null;
  const numbered = plan.pages.map((page, index) => ({ page, number: index + 1 }));
  const drawn = one ? [numbered[only - 1] ?? numbered[0]] : numbered;
  const scale = paperScale(
    drawn.map(({ page }) => page),
    one ? ONE_PAPER_PX : PAPERS_PX,
  );
  const margin = marginShown && marginMm > 0;
  return (
    <>
      <div ref={scroller} className="paperpages" role="region" tabIndex={0} aria-label={t("pagesOnPaperOf", { name })} data-one-page={one ? "" : undefined}>
        <ol className="paperpages__row">
          {drawn.map(({ page, number }) => (
            <Paper
              key={`${path}:${page.frame}:${number}`}
              path={path}
              name={name}
              page={page}
              number={number}
              scale={scale}
              margin={margin}
              label={pageLabel(page, original, t)}
            />
          ))}
        </ol>
      </div>
      <StageCaption
        items={[
          t(only === undefined ? "captionPagesOnPaper" : "captionOnePage"),
          ...(margin ? [t("captionPagesMargin", { mm: marginMm })] : []),
          ...(plan.truncated && only === undefined ? [t("pagesFirst", { shown: plan.pages.length, pages: plan.totalPages })] : []),
        ]}
      />
    </>
  );
}
