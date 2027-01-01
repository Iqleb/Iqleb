import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

const SHOW_DELAY = 250;
const HIDE_DELAY = 100;
const GAP = 6;
const EDGE = 8;

type Point = { clientX: number; clientY: number };
const pointer = { at: "", moved: false, listUsed: false };
const spot = ({ clientX, clientY }: Point) => `${clientX},${clientY}`;
let pressed = false;
export const pointerLed = () => pressed;
const onList = (event: Event) => event.target instanceof HTMLSelectElement;
document.addEventListener("mousedown", (event) => {
  pressed = true;
  pointer.listUsed = onList(event);
}, true);
document.addEventListener("change", (event) => { pointer.listUsed ||= onList(event); }, true);
document.addEventListener("keydown", () => { pressed = false; }, true);
for (const crossing of ["mouseout", "mouseover"] as const) {
  document.addEventListener(crossing, (event) => {
    if (pointer.listUsed) pointer.at = spot(event);
  }, true);
}
document.addEventListener(
  "mousemove",
  (event) => {
    pointer.moved = spot(event) !== pointer.at;
    pointer.at = spot(event);
    pointer.listUsed &&= onList(event);
  },
  true,
);

const holds = (bubble: Element, { clientX, clientY }: Point) => {
  const { left, right, top, bottom } = bubble.getBoundingClientRect();
  return clientX >= left && clientX < right && clientY >= top && clientY < bottom;
};
export const underBubble = (point: Point) => [...document.querySelectorAll(".tooltip")].some((bubble) => holds(bubble, point));

export function keyboardFocused(element: Element | null) {
  try {
    return !pressed && !!element?.matches(":focus-visible") && !element.hasAttribute("data-quiet-focus");
  } catch {
    return false;
  }
}

export function Tooltip({
  label,
  disabled = false,
  children,
}: {
  label: string;
  disabled?: boolean;
  children: ReactNode;
}) {
  const anchor = useRef<HTMLSpanElement>(null);
  const tip = useRef<HTMLDivElement>(null);
  const timer = useRef<number | undefined>(undefined);
  const resting = useRef(true);
  const [open, setOpen] = useState(false);
  const [position, setPosition] = useState<{ top: number; left: number } | null>(null);

  const clear = () => window.clearTimeout(timer.current);
  const show = (delay: number) => {
    clear();
    timer.current = window.setTimeout(() => setOpen(true), delay);
  };
  const hide = (delay: number) => {
    clear();
    timer.current = window.setTimeout(() => setOpen(false), delay);
  };

  useEffect(() => clear, []);

  const place = () => {
    const target = anchor.current?.firstElementChild;
    const bubble = tip.current;
    if (!target || !bubble) return;
    const a = target.getBoundingClientRect();
    const b = bubble.getBoundingClientRect();
    const width = document.documentElement.clientWidth;
    const height = document.documentElement.clientHeight;
    const below = a.bottom + GAP;
    const top = a.top < height / 2 && below + b.height + EDGE <= height ? below : Math.max(EDGE, a.top - GAP - b.height);
    const centred = a.left + a.width / 2 - b.width / 2;
    const left = Math.min(Math.max(EDGE, centred), Math.max(EDGE, width - EDGE - b.width));
    setPosition((at) => (at?.top === top && at.left === left ? at : { top, left }));
  };

  useEffect(() => {
    if (disabled) {
      clear();
      setOpen(false);
    }
  }, [disabled]);

  useLayoutEffect(() => {
    if (!open) return;
    const close = () => {
      clear();
      resting.current = false;
      setOpen(false);
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") close();
    };
    const onScroll = () => {
      const target = anchor.current!.firstElementChild!;
      const { left, top, width, height } = target.getBoundingClientRect();
      if (target.contains(document.elementFromPoint(left + width / 2, top + height / 2))) place();
      else close();
    };
    let over = false;
    const onMouseMove = (e: MouseEvent) => {
      const now = e.type === "mousemove" && holds(tip.current!, e);
      if (now) clear();
      else if (over && !anchor.current!.contains(e.target as Node)) hide(HIDE_DELAY);
      over = now;
    };
    document.addEventListener("keydown", onKeyDown);
    document.addEventListener("pointerdown", close);
    document.addEventListener("scroll", onScroll, true);
    document.addEventListener("mousemove", onMouseMove);
    document.documentElement.addEventListener("mouseleave", onMouseMove);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    return () => {
      document.removeEventListener("keydown", onKeyDown);
      document.removeEventListener("pointerdown", close);
      document.removeEventListener("scroll", onScroll, true);
      document.removeEventListener("mousemove", onMouseMove);
      document.documentElement.removeEventListener("mouseleave", onMouseMove);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
    };
  }, [open]);

  useLayoutEffect(() => {
    if (open) place();
    else setPosition(null);
  });

  return (
    <span
      ref={anchor}
      className="tooltip-anchor"
      onMouseEnter={(e) => {
        resting.current = spot(e) === pointer.at || underBubble(e);
        if (!disabled && !resting.current) show(SHOW_DELAY);
      }}
      onMouseMove={(e) => {
        if (disabled || !resting.current || !pointer.moved || underBubble(e)) return;
        resting.current = false;
        show(SHOW_DELAY);
      }}
      onMouseLeave={() => {
        resting.current = true;
        hide(HIDE_DELAY);
      }}
      onFocus={(e) => !disabled && keyboardFocused(e.target) && show(0)}
      onBlur={() => hide(0)}
      onPointerDown={() => {
        clear();
        resting.current = false;
        setOpen(false);
      }}
      onClick={() => {
        resting.current = false;
        hide(0);
      }}
    >
      {children}
      {open &&
        createPortal(
          <div
            ref={tip}
            className="tooltip"
            aria-hidden="true"
            style={position ? { top: position.top, left: position.left } : { top: 0, left: 0, visibility: "hidden" }}
          >
            <span>{label}</span>
          </div>,
          document.body,
        )}
    </span>
  );
}
