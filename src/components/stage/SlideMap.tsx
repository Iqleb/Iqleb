import { useContext, useLayoutEffect, useRef, useState } from "react";
import { useT } from "../../hooks/useI18n";
import { OutlineMarkContext, useOutlineMark } from "../../hooks/useInspect";
import type { PresentationInspection } from "../../ipc.generated";
import { slideMarks, type SlideMark } from "../../stageMarks";

export const SLIDE_WINDOW_FROM = 500;
const CELL_MIN = 96;
const LINE = 20;
const GAP = 8;
const OVERSCAN_ROWS = 4;

const slideHeight = (marks: Map<number, SlideMark>): number =>
  32 + LINE * [...marks.values()].reduce((most, { words }) => Math.max(most, words.size), 1);

export function slideWindow(
  total: number,
  row: number,
  view: { columns: number; top: number; height: number },
): { first: number; last: number; before: number; after: number } {
  const columns = Math.max(1, view.columns);
  const rows = Math.ceil(total / columns);
  const from = Math.min(rows, Math.max(0, Math.floor(view.top / row) - OVERSCAN_ROWS));
  const to = Math.min(rows, Math.ceil((view.top + view.height) / row) + OVERSCAN_ROWS);
  return { first: from * columns + 1, last: Math.min(total, to * columns), before: from * row, after: (rows - to) * row };
}

export function SlideMap({ deck, name }: { deck: PresentationInspection; name: string }) {
  const t = useT();
  const scroller = useRef<HTMLDivElement>(null);
  const grid = useRef<HTMLOListElement>(null);
  const windowed = deck.slides > SLIDE_WINDOW_FROM;
  const marks = slideMarks(deck);
  const height = slideHeight(marks);
  const row = height + GAP;
  const [view, setView] = useState({ columns: 8, top: 0, height: 640 });
  useLayoutEffect(() => {
    const node = scroller.current;
    if (!windowed || !node) return;
    const measure = () => {
      const width = grid.current?.clientWidth ?? 0;
      const next = {
        columns: width > 0 ? Math.max(1, Math.floor((width + GAP) / (CELL_MIN + GAP))) : 8,
        top: node.scrollTop,
        height: node.clientHeight || 640,
      };
      setView((was) => (was.columns === next.columns && was.top === next.top && was.height === next.height ? was : next));
    };
    measure();
    node.addEventListener("scroll", measure, { passive: true });
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    observer?.observe(node);
    return () => {
      node.removeEventListener("scroll", measure);
      observer?.disconnect();
    };
  }, [windowed]);
  const target = useOutlineMark();
  const chosen = Number(/^slide-(\d+)$/.exec(useContext(OutlineMarkContext) ?? "")?.[1] ?? 0);
  useLayoutEffect(() => {
    const node = scroller.current;
    if (!windowed || !node || chosen < 1) return;
    const top = Math.floor((chosen - 1) / view.columns) * row;
    const seen = node.clientHeight || 640;
    if (top >= node.scrollTop && top + row <= node.scrollTop + seen) return;
    node.scrollTop = top;
    setView((was) => ({ ...was, top, height: seen }));
  }, [windowed, chosen]);

  const shown = windowed ? slideWindow(deck.slides, row, view) : { first: 1, last: deck.slides, before: 0, after: 0 };
  const numbers = Array.from({ length: Math.max(0, shown.last - shown.first + 1) }, (_, i) => shown.first + i);
  return (
    <div ref={scroller} className="slidemap" role="region" tabIndex={0} aria-label={t("slideMapOf", { name })}>
      <ol
        ref={grid}
        className="slidemap__grid"
        style={{
          gridAutoRows: height,
          ...(windowed && { gridTemplateColumns: `repeat(${view.columns}, minmax(0, 1fr))`, paddingBlock: `${shown.before}px ${shown.after}px` }),
        }}
      >
        {numbers.map((number) => {
          const mark = marks.get(number);
          return (
            <li
              key={number}
              value={number}
              data-mark={mark?.boxed ? "unsupported" : mark?.words.has("slideHidden") ? "hidden" : undefined}
              aria-posinset={windowed ? number : undefined}
              aria-setsize={windowed ? deck.slides : undefined}
              {...target(`slide-${number}`)}
            >
              <span>
                {mark?.boxed && <span className="icon icon--warning" aria-hidden="true" />}
                <bdi>{number}</bdi>
              </span>
              {mark && (
                <small>
                  {mark.boxed && <span className="visually-hidden">{t("warningPrefix")} </span>}
                  {[...mark.words].map((word) => (
                    <span key={word}>{t(word)} </span>
                  ))}
                </small>
              )}
            </li>
          );
        })}
      </ol>
    </div>
  );
}
