import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { useT } from "../../hooks/useI18n";
import type { TKey } from "../../i18n";
import { ISLANDS, type IslandSide } from "../../hooks/useIslandWidths";

const NAMES = { list: "widthList", panel: "widthPanel" } as const;
const STEP = 16;
const LONG_STEP = 48;

export function WidthHandle({
  side,
  name,
  width,
  max,
  onWidth,
}: {
  side: IslandSide;
  name?: TKey;
  width: number;
  max: number;
  onWidth: (width: number, keep: boolean) => void;
}) {
  const t = useT();
  const { min, default: fallback } = ISLANDS[side];
  const drag = useRef<{ x: number; from: number; to: number | null } | null>(null);
  const [dragging, setDragging] = useState(false);
  const set = (next: number, keep: boolean) => onWidth(Math.round(Math.min(Math.max(next, min), max)), keep);
  const toward = () => (side === "list" ? 1 : -1) * (document.documentElement.dir === "rtl" ? -1 : 1);
  const resizing = (on: boolean) => document.documentElement.toggleAttribute("data-resizing", on);

  useEffect(() => () => void resizing(false), []);

  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const step = (event.shiftKey ? LONG_STEP : STEP) * toward();
    const moves: Record<string, number> = { ArrowRight: width + step, ArrowLeft: width - step, Home: min, End: max, Enter: fallback };
    const next = moves[event.key];
    if (next === undefined) return;
    event.preventDefault();
    event.stopPropagation();
    set(next, true);
  };
  const onPointerDown = (event: PointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return;
    event.currentTarget.setPointerCapture(event.pointerId);
    drag.current = { x: event.clientX, from: width, to: null };
    setDragging(true);
    resizing(true);
  };
  const onPointerMove = (event: PointerEvent<HTMLDivElement>) => {
    if (!drag.current) return;
    drag.current.to = drag.current.from + (event.clientX - drag.current.x) * toward();
    set(drag.current.to, false);
  };
  const onPointerEnd = () => {
    const to = drag.current?.to;
    drag.current = null;
    setDragging(false);
    resizing(false);
    if (typeof to === "number") set(to, true);
  };

  return (
    <div
      className="widthhandle"
      role="separator"
      aria-orientation="vertical"
      tabIndex={0}
      aria-label={t(name ?? NAMES[side])}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={width}
      data-side={side}
      data-dragging={dragging ? "" : undefined}
      onKeyDown={onKeyDown}
      onPointerDown={onPointerDown}
      onPointerMove={onPointerMove}
      onPointerUp={onPointerEnd}
      onPointerCancel={onPointerEnd}
      onDoubleClick={() => set(fallback, true)}
    />
  );
}
