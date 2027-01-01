import { useLayoutEffect, useRef, useState, type FocusEvent, type ReactNode } from "react";

export const WINDOW_FROM = 200;
const ROW_ESTIMATE = 27;
const OVERSCAN = 800;

type Span = readonly [number, number];

export const rowIndex = (index: number) => index + 2;
const indexOf = (row: Element) => Number(row.getAttribute("aria-rowindex")) - 2;

function scrollParent(node: HTMLElement): HTMLElement | null {
  for (let parent = node.parentElement; parent; parent = parent.parentElement) {
    if (/auto|scroll/.test(getComputedStyle(parent).overflowY)) return parent;
  }
  return null;
}

function mergeSpans(spans: Span[]): Span[] {
  const merged: [number, number][] = [];
  for (const [from, to] of spans.sort((a, b) => a[0] - b[0])) {
    const last = merged[merged.length - 1];
    if (last && from <= last[1]) last[1] = Math.max(last[1], to);
    else merged.push([from, to]);
  }
  return merged;
}

export function WindowedRows(props: {
  total: number;
  focusable: (index: number) => boolean;
  renderRow: (index: number, windowed: boolean) => ReactNode;
}) {
  const { total, focusable, renderRow } = props;
  const windowed = total > WINDOW_FROM;
  const listRef = useRef<HTMLTableSectionElement>(null);
  const scrollerRef = useRef<HTMLElement | null>(null);
  const heights = useRef<number[]>([]);
  const anchor = useRef<{ index: number; top: number } | null>(null);
  const [view, setView] = useState<Span>([0, 30]);
  const viewRef = useRef(view);
  const [focused, setFocused] = useState<number | null>(null);
  const place = useRef(() => {});
  place.current = () => {
    const list = listRef.current;
    if (!list) return;
    const area = scrollerRef.current?.getBoundingClientRect() ?? { top: 0, bottom: window.innerHeight };
    const origin = list.getBoundingClientRect().top + list.clientTop;
    const start = area.top - origin - OVERSCAN;
    const end = area.bottom - origin + OVERSCAN;
    let from = total;
    let to = total;
    let y = 0;
    for (let i = 0; i < total; i++) {
      if (from === total && y + (heights.current[i] ?? ROW_ESTIMATE) > start) from = i;
      if (y > end) {
        to = i;
        break;
      }
      y += heights.current[i] ?? ROW_ESTIMATE;
    }
    if (from === viewRef.current[0] && to === viewRef.current[1]) return;
    const first = Array.from(list.children).find((row) => row.hasAttribute("aria-rowindex") && row.getBoundingClientRect().bottom > area.top);
    anchor.current = first
      ? { index: indexOf(first), top: first.getBoundingClientRect().top }
      : null;
    viewRef.current = [from, to];
    setView([from, to]);
  };

  useLayoutEffect(() => {
    const list = listRef.current;
    if (!windowed || !list) return;
    scrollerRef.current = scrollParent(list);
    const target = scrollerRef.current ?? window;
    let frame = 0;
    const schedule = () => {
      frame ||= requestAnimationFrame(() => {
        frame = 0;
        place.current();
      });
    };
    target.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    return () => {
      cancelAnimationFrame(frame);
      target.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
    };
  }, [windowed]);

  useLayoutEffect(() => {
    const list = listRef.current;
    if (!windowed || !list) return;
    for (const row of Array.from(list.children)) {
      const height = row.getBoundingClientRect().height;
      if (row.hasAttribute("aria-rowindex") && height > 0) heights.current[indexOf(row)] = height;
    }
    const held = anchor.current;
    anchor.current = null;
    const row = held && list.querySelector(`[aria-rowindex="${rowIndex(held.index)}"]`);
    const shift = row && held ? row.getBoundingClientRect().top - held.top : 0;
    if (shift) (scrollerRef.current ?? window).scrollBy(0, shift);
    place.current();
  });

  if (!windowed) {
    return <tbody>{Array.from({ length: total }, (_, i) => renderRow(i, false))}</tbody>;
  }

  const find = (from: number, step: number) => {
    for (let i = from; i >= 0 && i < total; i += step) if (focusable(i)) return [[i, i + 1] as Span];
    return [];
  };
  const spans = mergeSpans([
    [Math.min(view[0], total), Math.min(view[1], total)],
    ...find(0, 1),
    ...find(total - 1, -1),
    ...(focused === null
      ? []
      : [
          [focused, focused + 1] as Span,
          ...find(focused + 1, 1),
          ...find(focused - 1, -1),
        ]),
  ]);
  const height = (from: number, to: number) => {
    let sum = 0;
    for (let i = from; i < to; i++) sum += heights.current[i] ?? ROW_ESTIMATE;
    return sum;
  };
  const items: ReactNode[] = [];
  let cursor = 0;
  const gap = (to: number) => {
    if (to > cursor) {
      items.push(
        <tr key={`gap:${cursor}`} className="fanout__gap" aria-hidden="true">
          <td colSpan={2} style={{ blockSize: height(cursor, to) }} />
        </tr>,
      );
    }
  };
  for (const [from, to] of spans) {
    gap(from);
    for (let i = from; i < to; i++) items.push(renderRow(i, true));
    cursor = to;
  }
  gap(total);

  return (
    <tbody
      ref={listRef}
      onFocus={(e: FocusEvent<HTMLTableSectionElement>) => {
        const row = (e.target as HTMLElement).closest("[aria-rowindex]");
        if (row) setFocused(indexOf(row));
      }}
      onBlur={(e: FocusEvent<HTMLTableSectionElement>) => {
        if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setFocused(null);
      }}
    >
      {items}
    </tbody>
  );
}
