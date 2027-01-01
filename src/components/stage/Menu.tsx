import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useEscape } from "../../hooks/useEscape";
import { Tooltip } from "../controls/Tooltip";
import { moveMenu } from "../table/TypeMenu";

export type MenuItem = {
  id: string;
  label: string;
  title?: string;
  separated?: boolean;
  run: () => void;
};

export function Menu({
  className,
  label,
  children,
  items,
  footer,
  wide = false,
}: {
  className: string;
  label?: string;
  children: ReactNode;
  items: readonly MenuItem[];
  footer?: string;
  wide?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const listId = useId();
  const fromEnd = useRef(false);
  const root = useRef<HTMLSpanElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const footId = useId();
  const entries = () => [...(list.current?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? [])];

  useLayoutEffect(() => {
    if (!open) return;
    const opener = trigger.current!;
    const follow = () => {
      const button = opener.getBoundingClientRect();
      const under = { left: 0, right: Infinity, top: button.bottom, bottom: Infinity };
      moveMenu(list.current!, button, under, document.documentElement.dir !== "rtl");
    };
    follow();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(follow);
    observer?.observe(opener.closest("main") ?? opener);
    document.addEventListener("scroll", follow, true);
    return () => {
      observer?.disconnect();
      document.removeEventListener("scroll", follow, true);
    };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    entries().at(fromEnd.current ? -1 : 0)?.focus();
    const outside = (e: Event) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", outside, true);
    return () => document.removeEventListener("pointerdown", outside, true);
  }, [open]);

  const close = () => {
    trigger.current?.focus();
    setOpen(false);
  };
  useEscape(open, close);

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
      all[next]?.focus();
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === "Tab") {
      close();
    }
  };

  const button = (
    <button
      ref={trigger}
      type="button"
      className={className}
      aria-label={label}
      aria-haspopup="menu"
      aria-expanded={open}
      aria-controls={open ? listId : undefined}
      onClick={() => {
        fromEnd.current = false;
        setOpen(!open);
      }}
      onKeyDown={(e) => {
        if (open || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
        e.preventDefault();
        fromEnd.current = e.key === "ArrowUp";
        setOpen(true);
      }}
    >
      {children}
    </button>
  );

  return (
    <span ref={root} className="menu">
      {label === undefined ? button : <Tooltip label={label} disabled={open}>{button}</Tooltip>}
      {open && (
        <div ref={list} className="menu__pop" data-wide={wide ? "" : undefined} style={{ left: 0, top: 0 }} onKeyDown={onKeyDown}>
          <div id={listId} role="menu" aria-label={label} aria-describedby={footer && footId}>
            {items.map((item) => (
              <Fragment key={item.id}>
                {item.separated && <div className="menu__sep" role="separator" />}
                <Tooltip label={item.title ?? ""} disabled={!item.title}>
                  <button
                    type="button"
                    className="menu__item"
                    role="menuitem"
                    tabIndex={-1}
                    aria-description={item.title}
                    onClick={() => {
                      close();
                      item.run();
                    }}
                  >
                    {item.label}
                  </button>
                </Tooltip>
              </Fragment>
            ))}
          </div>
          {footer !== undefined && (
            <p className="menu__foot" id={footId} dir="auto">
              {footer}
            </p>
          )}
        </div>
      )}
    </span>
  );
}
