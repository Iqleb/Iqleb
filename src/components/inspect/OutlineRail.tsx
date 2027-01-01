import { useLayoutEffect, useRef, useState, type KeyboardEvent } from "react";
import { flushSync } from "react-dom";
import { useT } from "../../hooks/useI18n";
import { OUTLINE_HEADINGS } from "../../hooks/useInspect";
import { isRtl } from "../../i18n";
import { formatNumber } from "../../numbers";
import { Tooltip } from "../controls/Tooltip";
import { MOVES } from "./Outline";
import type { FamilyOutline, OutlineRow } from "./outlines";

export const RAIL_WINDOW_FROM = 200;
const PITCH = 34;
const OVERSCAN = 12;
const NUMBERED = ["slides", "streams", "pages"];
const FALLBACK_HEIGHT = 640;

const clipped = (node: HTMLElement) => node.scrollWidth > node.clientWidth;
const fullText = (row: OutlineRow, rtl: boolean) =>
  [row.name, row.note].flatMap((part) => (part === undefined ? [] : [rtl ? `\u2068${part}\u2069` : part])).join(" · ");

export function railWindow(total: number, view: { top: number; height: number }): { first: number; last: number } {
  return {
    first: Math.min(total, Math.max(0, Math.floor(view.top / PITCH) - OVERSCAN)),
    last: Math.min(total, Math.ceil((view.top + view.height) / PITCH) + OVERSCAN),
  };
}

function Row({ row, changes }: { row: OutlineRow; changes: string }) {
  return (
    <>
      <span className={row.warn ? "icon icon--warning" : undefined} aria-hidden="true" />
      <bdi className="outline__name">{row.name}</bdi>
      {row.note !== undefined && (
        <span className="outline__note">
          <span className="visually-hidden">, </span>
          <bdi>{row.note}</bdi>
        </span>
      )}
      {row.warn && <span className="visually-hidden">, {changes}</span>}
    </>
  );
}

export function OutlineRail({
  outline,
  current,
  onChoose,
}: {
  outline: FamilyOutline;
  current: number | null;
  onChoose: (row: number) => void;
}) {
  const t = useT();
  const list = useRef<HTMLDivElement>(null);
  const rows = outline.rows;
  const windowed = rows.length > RAIL_WINDOW_FROM;
  const [view, setView] = useState({ top: 0, height: FALLBACK_HEIGHT });
  const [focused, setFocused] = useState(-1);
  const held = useRef(false);
  useLayoutEffect(() => {
    const node = list.current;
    if (!windowed || !node) return;
    const measure = () => {
      const next = { top: node.scrollTop, height: node.clientHeight || FALLBACK_HEIGHT };
      held.current = node.contains(document.activeElement);
      setView((was) => (was.top === next.top && was.height === next.height ? was : next));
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
  const [cut, setCut] = useState("");
  const measured = useRef("");
  useLayoutEffect(() => {
    const node = list.current;
    if (!node) return;
    const measure = () =>
      setCut(
        (measured.current = [...node.querySelectorAll<HTMLElement>("[data-cut-row]")]
          .filter((row) => [...row.querySelectorAll<HTMLElement>(".outline__name, .outline__note")].some(clipped))
          .map((row) => row.dataset.cutRow)
          .join(" ")),
      );
    measure();
    window.addEventListener("resize", measure);
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    observer?.observe(node);
    return () => {
      window.removeEventListener("resize", measure);
      observer?.disconnect();
    };
  }, [rows, view, current]);
  useLayoutEffect(() => {
    if (measured.current !== cut) return;
    if (held.current && document.activeElement === document.body) {
      const next = focused < 0 ? ['span[tabindex="0"]', 'li:not([style]) button[tabindex="0"]'] : ['button[tabindex="0"]'];
      next.map((one) => list.current?.querySelector<HTMLElement>(one)).find(Boolean)?.focus({ preventScroll: true });
    }
    held.current = false;
  }, [view, cut]);

  const head = (
    <h2 className="outline__head">
      {t(OUTLINE_HEADINGS[outline.kind])}
      {outline.count !== undefined && <span className="outline__count">{formatNumber(t.lang, outline.count)}</span>}
    </h2>
  );
  if (outline.facts) {
    return (
      <>
        {head}
        <dl className="outline__facts">
          {rows.map((row) => (
            <div key={row.name}>
              <dt>{row.name}</dt>
              <dd>
                <bdi>{row.note}</bdi>
              </dd>
            </div>
          ))}
        </dl>
      </>
    );
  }
  if (rows.length === 0) {
    return (
      <>
        {head}
        {outline.empty !== undefined && <p className="outline__foot">{outline.empty}</p>}
      </>
    );
  }

  const shown = windowed ? railWindow(rows.length, view) : { first: 0, last: rows.length };
  const stops = rows.flatMap((row, index) => (row.target === undefined ? [] : [index]));
  const near = stops.filter((index) => index >= shown.first && index < shown.last);
  const tabStop: number | undefined =
    [focused, current ?? -1].find((index) => near.includes(index)) ?? near[0] ?? stops.filter((index) => index < shown.first).at(-1) ?? stops[0];
  const from = Math.min(shown.first, tabStop ?? shown.first);
  const to = Math.max(shown.last, (tabStop ?? 0) + 1);
  const numbers = [
    ...(from < shown.first ? [from] : []),
    ...Array.from({ length: shown.last - shown.first }, (_, index) => shown.first + index),
    ...(to > shown.last ? [to - 1] : []),
  ];
  const apart = (index: number) => {
    if (index < shown.first) return { marginBlockEnd: (shown.first - index - 1) * PITCH };
    return index >= shown.last ? { marginBlockStart: (index - shown.last) * PITCH } : undefined;
  };
  const focusRow = (index: number) => {
    const node = list.current;
    if (!node) return;
    const top = index * PITCH;
    const height = node.clientHeight || FALLBACK_HEIGHT;
    if (windowed && (top < node.scrollTop || top + PITCH > node.scrollTop + height)) {
      node.scrollTop = Math.max(0, top - Math.floor(height / 2));
      flushSync(() => setView({ top: node.scrollTop, height }));
    }
    node.querySelector<HTMLElement>(`[data-row="${index}"]`)?.focus();
  };
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const move = event.altKey || event.ctrlKey || event.metaKey ? undefined : MOVES[event.key];
    const at = Number((document.activeElement as HTMLElement | null)?.dataset.row ?? -1);
    if (!move || !event.currentTarget.contains(document.activeElement)) return;
    const position = stops.indexOf(at);
    if (position < 0) return;
    event.preventDefault();
    focusRow(stops[move(position, stops.length)]);
  };
  const choose = (index: number) => {
    flushSync(() => onChoose(index));
    document.querySelector(`.filestage [data-outline-target="${rows[index].target}"]`)?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  };
  const changes = t("outlineChanges");
  const cutRows = new Set(cut.split(" "));
  return (
    <>
      {head}
      <div ref={list} className="outline__scroll">
        <ul
          className="outline__rows"
          data-numbered={NUMBERED.includes(outline.kind) ? "" : undefined}
          onKeyDown={onKeyDown}
          onFocus={(event) => setFocused(Number(event.target.dataset.row ?? -1))}
          onBlur={() => {
            held.current = false;
            setFocused(-1);
          }}
          style={windowed ? { paddingBlock: `${from * PITCH}px ${(rows.length - to) * PITCH + 8}px` } : undefined}
        >
          {numbers.map((index) => {
            const row = rows[index];
            return (
              <li key={index} aria-posinset={windowed ? index + 1 : undefined} aria-setsize={windowed ? rows.length : undefined} style={apart(index)}>
                <Tooltip label={fullText(row, isRtl(t.lang))} disabled={!cutRows.has(String(index))}>
                  {row.target === undefined ? (
                    <span className="outline__row" data-cut-row={index} tabIndex={cutRows.has(String(index)) ? 0 : undefined}>
                      <Row row={row} changes={changes} />
                    </span>
                  ) : (
                    <button
                      type="button"
                      className="outline__row"
                      data-row={index}
                      data-cut-row={index}
                      aria-current={index === current ? "true" : undefined}
                      tabIndex={index === tabStop ? 0 : -1}
                      onClick={() => choose(index)}
                    >
                      <Row row={row} changes={changes} />
                    </button>
                  )}
                </Tooltip>
              </li>
            );
          })}
        </ul>
      </div>
    </>
  );
}
