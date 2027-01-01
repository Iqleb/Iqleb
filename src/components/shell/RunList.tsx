import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useT } from "../../hooks/useI18n";
import { sharedBinding, useBinding } from "../../hooks/useKeymap";
import { displayName } from "../../names";
import { dayLabel, groupByDay, hasMark, runFormat, runStatusText, type RunRow } from "../../sessions/runRows";
import { shownName } from "../../shownName";
import { Tooltip } from "../controls/Tooltip";

const MOVES: Record<string, (at: number, count: number) => number> = {
  ArrowDown: (at, count) => Math.min(count - 1, at + 1),
  ArrowUp: (at) => Math.max(0, at - 1),
  Home: () => 0,
  End: (_, count) => count - 1,
};

function revealSelected(list: HTMLElement) {
  const row = list.querySelector("[data-run][aria-current]")?.getBoundingClientRect();
  if (!row) return;
  const view = list.getBoundingClientRect();
  if (row.top < view.top) list.scrollTop += row.top - view.top;
  else if (row.bottom > view.bottom) list.scrollTop += row.bottom - view.bottom;
}

export function RunList({
  rows,
  openId,
  now,
  covers = false,
  onSelect,
  children,
}: {
  rows: RunRow[];
  openId: string;
  now: number;
  covers?: boolean;
  onSelect: (row: RunRow) => void;
  children?: ReactNode;
}) {
  const t = useT();
  const base = useId();
  const chords = sharedBinding(useBinding("previousConversion"), useBinding("nextConversion"));
  const layer = covers ? { "data-dismissable": "", "data-panel": "" } : {};
  const nav = useRef<HTMLElement>(null);
  const revealed = useRef<string | undefined>(undefined);
  const selected = rows.find((row) => row.selected);
  const [focused, setFocused] = useState<string | undefined>(undefined);
  const tabStop = rows.find((row) => row.id === focused) ?? selected ?? rows[0];

  useLayoutEffect(() => {
    const list = nav.current;
    if (revealed.current !== openId) revealed.current = undefined;
    if (!list || selected?.id === undefined || revealed.current === openId) return;
    const reveal = () => {
      revealed.current = openId;
      revealSelected(list);
    };
    const drawn = () => list.getBoundingClientRect().height > 0;
    if (drawn() || typeof ResizeObserver === "undefined") return reveal();
    const observer = new ResizeObserver(() => {
      if (!drawn()) return;
      observer.disconnect();
      reveal();
    });
    observer.observe(list);
    return () => observer.disconnect();
  }, [selected?.id, openId]);

  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const move = event.altKey || event.ctrlKey || event.metaKey ? undefined : MOVES[event.key];
    if (!move) return;
    const buttons = [...event.currentTarget.querySelectorAll<HTMLElement>("[data-run]")];
    const at = buttons.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    event.preventDefault();
    buttons[move(at, buttons.length)]?.focus();
  };

  return (
    <nav
      ref={nav}
      className="runlist"
      aria-label={t("conversions")}
      data-region="runlist"
      onKeyDown={onKeyDown}
      onFocus={(event) => setFocused(event.target.dataset.run)}
      onBlur={() => setFocused(undefined)}
      {...layer}
      {...chords}
    >
      {groupByDay(rows, now).map((group) => (
        <section key={group.daysAgo} className="runlist__group" aria-labelledby={`${base}-${group.daysAgo}`}>
          <h2 id={`${base}-${group.daysAgo}`} className="runlist__day">
            {dayLabel(group, now, t)}
          </h2>
          <ul className="runlist__rows">
            {group.rows.map((row) => {
              const status = runStatusText(row, t);
              return (
                <li key={row.id}>
                  <Tooltip label={`${shownName(row.name, t, false)} · ${status}`}>
                    <button
                      type="button"
                      className="runlist__row"
                      data-run={row.id}
                      data-status={row.status}
                      aria-current={row.selected ? "true" : undefined}
                      tabIndex={row === tabStop ? 0 : -1}
                      onClick={() => onSelect(row)}
                    >
                      <bdi className="runlist__name">{displayName(row.name)}</bdi>
                      {hasMark(row) && (
                        <span
                          className={`icon icon--${row.partly ? "warning" : "circle-x"} runlist__mark`}
                          data-tone={row.partly ? "warning" : undefined}
                          aria-hidden="true"
                        />
                      )}
                      <span className="runlist__to" dir="ltr">
                        {runFormat(row, t)}
                      </span>
                      <span className="visually-hidden">{status}</span>
                    </button>
                  </Tooltip>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
      {children}
    </nav>
  );
}
