import { useEffect, useId, useLayoutEffect, useRef, useState, type FocusEvent, type MouseEvent, type ReactNode } from "react";
import { keyboardFocused, underBubble } from "../controls/Tooltip";
import { GAP, placeMenu } from "./TypeMenu";

export const CARD_HOVER_MS = 500;
const CARD_OUTSET = 6;

function pin(card: HTMLElement, region: Element) {
  const header = card.closest("th");
  const words = (header ?? card.parentElement!).getBoundingClientRect();
  const drawn = card.getBoundingClientRect();
  const { left, right } = region.getBoundingClientRect();
  const { top, bottom } = (card.closest(".app") ?? document.documentElement).getBoundingClientRect();
  const anchor = { left: words.left - CARD_OUTSET, right: words.right + CARD_OUTSET, top: words.top, bottom: words.bottom };
  const spot = placeMenu(anchor, drawn, { left, right, top, bottom }, document.documentElement.dir === "rtl");
  card.style.left = `${(Number.parseFloat(card.style.left) || 0) + spot.left - drawn.left}px`;
  const gone = words.right <= left || words.left >= right || words.bottom <= top || words.top >= bottom;
  card.style.visibility = gone ? "hidden" : "";
  const above = words.top - GAP - drawn.height;
  const covers = spot.top < words.bottom && spot.top + drawn.height > words.top;
  const clear = !covers ? spot.top : above >= 0 ? above : words.bottom + GAP;
  const edge = header ? clear : above >= top + GAP ? above : spot.top;
  card.style.top = `${(Number.parseFloat(card.style.top) || 0) + edge - drawn.top}px`;
}

export function useCards() {
  const prefix = useId();
  const timer = useRef<number | undefined>(undefined);
  const covered = useRef(false);
  const [open, setOpen] = useState<string | null>(null);
  const clear = () => {
    window.clearTimeout(timer.current);
    covered.current = false;
  };
  const hover = (id: string, e: MouseEvent) => {
    clear();
    covered.current = underBubble(e);
    if (!covered.current) timer.current = window.setTimeout(() => setOpen(id), CARD_HOVER_MS);
  };
  const close = (id: string) => {
    clear();
    setOpen((current) => (current === id ? null : current));
  };

  useEffect(() => clear, []);

  useEffect(() => {
    if (open === null) return;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      clear();
      setOpen(null);
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [open]);

  return {
    open,
    cardId: (id: string) => `${prefix}card-${id}`,
    wrap: (id: string) => ({
      onMouseEnter: (e: MouseEvent) => hover(id, e),
      onMouseMove: (e: MouseEvent) => covered.current && hover(id, e),
      onMouseLeave: () => close(id),
    }),
    trigger: (id: string) => ({
      "aria-describedby": `${prefix}card-${id}`,
      onFocus: (e: FocusEvent<HTMLElement>) => {
        if (!keyboardFocused(e.target)) return;
        clear();
        setOpen(id);
      },
      onBlur: () => close(id),
      onClick: () => {
        clear();
        setOpen((current) => (current === id ? null : id));
      },
    }),
  };
}

export type Cards = ReturnType<typeof useCards>;

export function TypeCard({
  id,
  open,
  children,
}: {
  id: string;
  open: boolean;
  children: ReactNode;
}) {
  const card = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const el = card.current;
    const region = el?.closest("[data-card-region]");
    if (!open || !el || !region) return;
    const place = () => pin(el, region);
    place();
    window.addEventListener("resize", place);
    document.addEventListener("scroll", place, true);
    return () => {
      window.removeEventListener("resize", place);
      document.removeEventListener("scroll", place, true);
    };
  });
  return (
    <span
      ref={card}
      id={id}
      role="tooltip"
      className="typecard"
      data-open={open ? "" : undefined}
    >
      {children}
    </span>
  );
}
