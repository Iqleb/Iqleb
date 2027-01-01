import { useEffect, useId, useLayoutEffect, useRef, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useEscape } from "../../hooks/useEscape";
import { useT } from "../../hooks/useI18n";
import type { ReadAs } from "../../ipc.generated";
import { READ_AS, READ_AS_TYPES } from "./readAs";
import { TYPE_ICONS, TYPE_KEYS } from "./types";

type Box = { left: number; right: number; top: number; bottom: number };
export type MenuAnchor = HTMLElement | { x: number; y: number };

export const GAP = 4;

export function placeMenu(anchor: Box, size: { width: number; height: number }, bounds: Box, rtl: boolean): { left: number; top: number } {
  const wanted = rtl ? anchor.right - size.width : anchor.left;
  const left = Math.max(bounds.left + GAP, Math.min(wanted, bounds.right - GAP - size.width));
  const below = anchor.bottom + GAP;
  const above = anchor.top - GAP - size.height;
  const near = above < bounds.top + GAP ? bounds.bottom - GAP - size.height : above;
  const top = below + size.height > bounds.bottom ? Math.max(bounds.top + GAP, near) : below;
  return { left, top };
}

export function placeOnScreen(anchor: Box, size: { width: number; height: number }, stage: Box | undefined, view: Box, rtl: boolean): { left: number; top: number } {
  const seen =
    stage && stage.right > stage.left
      ? { left: Math.max(stage.left, view.left), right: Math.min(stage.right, view.right), top: Math.max(stage.top, view.top), bottom: Math.min(stage.bottom, view.bottom) }
      : view;
  const { left, top } = placeMenu(anchor, size, seen, rtl);
  return { left, top: Math.max(view.top + GAP, Math.min(top, view.bottom - GAP - size.height)) };
}

export function moveMenu(menu: HTMLElement, anchor: Box, stage: Box | undefined, rtl: boolean) {
  const drawn = menu.getBoundingClientRect();
  const view = { left: 0, top: 0, right: document.documentElement.clientWidth, bottom: document.documentElement.clientHeight };
  const spot = placeOnScreen(anchor, drawn, stage, view, rtl);
  menu.style.left = `${Number.parseFloat(menu.style.left) + spot.left - drawn.left}px`;
  menu.style.top = `${Number.parseFloat(menu.style.top) + spot.top - drawn.top}px`;
}

const boxOf = (anchor: MenuAnchor): Box =>
  anchor instanceof HTMLElement ? anchor.getBoundingClientRect() : { left: anchor.x, right: anchor.x, top: anchor.y, bottom: anchor.y };

export function TableMenu({
  label,
  foot,
  anchor,
  within,
  onClose,
  children,
}: {
  label: string;
  foot?: string;
  anchor: MenuAnchor;
  within: HTMLElement | null;
  onClose: (refocus: boolean) => void;
  children: ReactNode;
}) {
  const footId = useId();
  const menu = useRef<HTMLDivElement>(null);
  const closing = useRef(onClose);
  closing.current = onClose;
  const entries = () => [...(menu.current?.querySelectorAll<HTMLElement>('[role^="menuitem"]') ?? [])];

  useLayoutEffect(() => {
    const follow = () =>
      moveMenu(menu.current!, boxOf(anchor), within?.closest(".filestage")?.getBoundingClientRect(), document.documentElement.dir === "rtl");
    follow();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(follow);
    observer?.observe(within?.closest("main") ?? document.body);
    return () => observer?.disconnect();
  }, [anchor, within]);

  useEffect(() => {
    const all = entries();
    (all.find((item) => item.getAttribute("aria-checked") === "true") ?? all[0])?.focus();
    const outside = (e: Event) => {
      const target = e.target as Node;
      if (menu.current?.contains(target) || (e.type === "pointerdown" && anchor instanceof HTMLElement && anchor.contains(target))) return;
      closing.current(e.type === "scroll" && !!menu.current?.contains(document.activeElement));
    };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("scroll", outside, true);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("scroll", outside, true);
    };
  }, []);

  useEscape(true, () => onClose(true));

  const onKeyDown = (e: KeyboardEvent) => {
    const all = entries();
    const at = all.indexOf(document.activeElement as HTMLElement);
    const next =
      e.key === "ArrowDown"
        ? (at + 1) % all.length
        : e.key === "ArrowUp"
          ? (at - 1 + all.length) % all.length
          : e.key === "Home"
            ? 0
            : e.key === "End"
              ? all.length - 1
              : -1;
    if (next >= 0) {
      e.preventDefault();
      e.stopPropagation();
      all[next]?.focus();
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      onClose(true);
    } else if (e.key === "Tab") {
      onClose(true);
    }
  };

  return createPortal(
    <div
      ref={menu}
      className="menu__pop"
      data-wide=""
      style={{ left: 0, top: 0 }}
      onKeyDown={onKeyDown}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div role="menu" aria-label={label} aria-describedby={foot && footId}>
        <div className="menu__head" dir="auto" aria-hidden="true">
          {label}
        </div>
        {children}
      </div>
      {foot && (
        <>
          <div className="menu__sep" />
          <p className="menu__foot" id={footId}>
            {foot}
          </p>
        </>
      )}
    </div>,
    within?.closest("main") ?? document.body,
  );
}

export function MenuChoice({
  icon,
  label,
  hint,
  checked,
  onChoose,
}: {
  icon: string;
  label: string;
  hint?: string;
  checked?: boolean;
  onChoose: () => void;
}) {
  return (
    <button
      type="button"
      className="menu__item"
      role={checked === undefined ? "menuitem" : "menuitemradio"}
      aria-checked={checked}
      tabIndex={-1}
      onClick={onChoose}
    >
      <span className={`icon icon--${icon}`} aria-hidden="true" />
      <span className="menu__text">
        <span className="menu__label" dir="auto">
          {label}
        </span>
        {hint && <span className="menu__hint">{hint}</span>}
      </span>
      {checked && <span className="icon icon--check menu__check" aria-hidden="true" />}
    </button>
  );
}

export function TypeMenu({
  column,
  current,
  guessed,
  anchor,
  within,
  onChoose,
  onClose,
}: {
  column: string;
  current: ReadAs | null;
  guessed: ReadAs | null;
  anchor: MenuAnchor;
  within: HTMLElement | null;
  onChoose: (readAs: ReadAs) => void;
  onClose: (refocus: boolean) => void;
}) {
  const t = useT();
  const heading = t("typeMenuOf", { column });
  return (
    <TableMenu label={heading} foot={t("typeMenuFoot")} anchor={anchor} within={within} onClose={onClose}>
      {READ_AS.map((readAs) => (
        <MenuChoice
          key={readAs}
          icon={TYPE_ICONS[READ_AS_TYPES[readAs]]}
          label={t(TYPE_KEYS[READ_AS_TYPES[readAs]])}
          hint={readAs === guessed && readAs !== "text" ? t("typeDetected") : undefined}
          checked={readAs === current}
          onChoose={() => onChoose(readAs)}
        />
      ))}
    </TableMenu>
  );
}
