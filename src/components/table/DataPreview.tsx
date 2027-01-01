import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type MouseEvent } from "react";
import { GUESSED_INPUTS } from "../../columnTypes";
import { formatShortName } from "../../formats";
import { useT } from "../../hooks/useI18n";
import type { ColumnTypeArg, Inspection, ReadAs, UiType } from "../../ipc.generated";
import type { Translator } from "../../i18n";
import { shownName } from "../../shownName";
import type { CellDifference, Differences, Sample } from "../inspect/differences";
import { Facts } from "../bar/Notices";
import { AllTypesMenu } from "./AllTypesMenu";
import { READ_AS_TYPES, readAsOf, type DeclaredFallback, type GuessedType } from "./readAs";
import { TableCaption, type ColumnTypesControl } from "./TableCaption";
import { sourceLines, targetLines } from "./targetLine";
import { TypeCard, useCards } from "./TypeCard";
import { TypeMenu, type MenuAnchor } from "./TypeMenu";
import { TYPE_ICONS, columnTypeLabel } from "./types";
import { Tooltip } from "../controls/Tooltip";

export type RefusedValue = { column: string; value?: string; line: string };
export type TypesControl = {
  allText: boolean;
  detects: boolean;
  hand: readonly ColumnTypeArg[];
  guessed: readonly GuessedType[] | null;
  onColumn: (name: string, readAs: ReadAs) => void;
  onAll: (allText: boolean) => void;
  onGuess: () => void;
};
type OpenMenu = { kind: "type" | "all"; column: number | null; anchor: MenuAnchor; opener: HTMLElement | null };
type PreviewViews = { view: "stored" | "written" | "differences"; written: Sample | null; diff: Differences | null };

const said = (value: string | null, t: Translator) => (value === null ? t("nullValue") : value === "" ? t("emptyText") : value);

function Cell({
  value,
  type,
  pos,
  cut,
  active,
  onActive,
  bad,
  current,
  diff,
  t,
}: {
  value: string | null;
  type: UiType;
  pos: string;
  cut: boolean;
  active: boolean;
  onActive: () => void;
  bad: boolean;
  current: boolean;
  diff: CellDifference | null;
  t: Translator;
}) {
  const mark = current ? "" : undefined;
  const stop = { "data-cell": pos, tabIndex: cut ? (active ? 0 : -1) : undefined, onFocus: cut ? onActive : undefined };
  if (diff) {
    const whole = t("diffCell", { written: said(diff.written, t), stored: said(diff.stored, t) });
    const text = (
      <span className="data__value" dir="auto" data-diff="" {...stop}>
        <span className="visually-hidden" dir="auto">
          {whole}
        </span>
        <span role="img" aria-hidden="true">
          {diff.stored === null && diff.added === "" ? <span className="data__null">null</span> : diff.same}
          {diff.added !== "" && <ins>{diff.added}</ins>}
          {diff.removed !== "" && <del>{diff.removed}</del>}
        </span>
      </span>
    );
    return (
      <td data-type={type} data-current={mark} data-diff="" aria-label={whole}>
        {cut ? <Tooltip label={whole}>{text}</Tooltip> : text}
      </td>
    );
  }
  if (value === null) {
    return (
      <td data-type={type} data-current={mark}>
        <span className="data__null">
          <span aria-hidden="true">null</span>
          <span className="visually-hidden">{t("nullValue")}</span>
        </span>
      </td>
    );
  }
  if (value === "") {
    return (
      <td data-type={type} data-current={mark}>
        <span className="visually-hidden">{t("emptyText")}</span>
      </td>
    );
  }
  const text = (
    <span className="data__value" dir="auto" {...stop}>
      {value}
    </span>
  );
  return (
    <td
      data-type={type}
      data-false={type === "boolean" && value === "false" ? "" : undefined}
      data-bad={bad ? "" : undefined}
      data-current={mark}
    >
      {cut ? <Tooltip label={value}>{text}</Tooltip> : text}
      {bad && <span className="visually-hidden">{t("dateExcelCantHold")}</span>}
    </td>
  );
}

function rowsText(info: Inspection, t: Translator): string {
  const shown = info.sample.length;
  if (shown === 0) return t("previewNoRows", { count: info.columns.length });
  if (info.rowCount !== null && info.rowCount <= shown) return t("previewAllRows", { count: shown });
  return t("previewFirstRows", { count: shown });
}

export function DataPreview({
  info,
  facts = [],
  flags = new Map(),
  target = "",
  caption: captionText,
  label,
  path = "",
  columnTypes,
  types,
  reading = types,
  fallbacks = [],
  refused,
  views,
  chosen = null,
}: {
  info: Inspection;
  facts?: string[];
  flags?: ReadonlyMap<string, string>;
  target?: string;
  caption?: string;
  label?: string;
  path?: string;
  columnTypes?: ColumnTypesControl;
  types?: TypesControl;
  reading?: Pick<TypesControl, "allText" | "hand">;
  fallbacks?: readonly DeclaredFallback[];
  refused?: RefusedValue | null;
  views?: PreviewViews;
  chosen?: { at: number } | null;
}) {
  const current = chosen?.at ?? null;
  const t = useT();
  const cards = useCards();
  const scroller = useRef<HTMLDivElement>(null);
  const corner = useRef<HTMLButtonElement>(null);
  const [openedState, setOpenedState] = useState<{ path: string; menu: OpenMenu } | null>(null);
  const opened = openedState?.path === path ? openedState.menu : null;
  const setMenu = (next: OpenMenu | null) => setOpenedState(next === null ? null : { path, menu: next });
  const menu = types && opened && (opened.column === null || opened.column < info.columns.length) ? opened : null;
  const closeMenu = (refocus: boolean) => {
    if (refocus) menu?.opener?.focus({ preventScroll: true });
    setMenu(null);
  };
  const openType = (column: number, opener: HTMLElement, anchor: MenuAnchor = opener) => {
    if (types?.allText && types.guessed === null) types.onGuess();
    setMenu({ kind: "type", column, anchor, opener });
  };
  const typeButton = (column: number) => scroller.current?.querySelectorAll<HTMLElement>(".data__typebtn")[column] ?? null;
  const onHeaderMenu = (e: MouseEvent<HTMLTableSectionElement>) => {
    if (!types) return;
    e.preventDefault();
    const th = (e.target as Element).closest("th[data-type]");
    const column = th ? [...(th.parentElement?.children ?? [])].indexOf(th) - 1 : null;
    const opener = column === null ? corner.current : typeButton(column);
    const pointed = e.clientX !== 0 || e.clientY !== 0;
    setMenu({ kind: "all", column, anchor: pointed || !opener ? { x: e.clientX, y: e.clientY } : opener, opener });
  };
  const [requestedState, setRequestedState] = useState<{ path: string; at: number }>({ path, at: 0 });
  const requested = requestedState.path === path ? requestedState.at : 0;
  const setActive = useCallback((at: number) => setRequestedState({ path, at }), [path]);
  const active = Math.min(requested, Math.max(0, info.columns.length - 1));
  const [more, setMore] = useState({ start: false, end: false, below: false, barWidth: 0, barHeight: 0 });
  const [cut, setCut] = useState("[[],[]]");
  const [activeCellState, setActiveCellState] = useState<{ path: string; cell: string }>({ path, cell: "" });
  const activeCell = activeCellState.path === path ? activeCellState.cell : "";
  const setActiveCell = useCallback((cell: string) => setActiveCellState({ path, cell }), [path]);
  const [cutNames, cutCells] = useMemo(() => JSON.parse(cut) as [number[], string[]], [cut]);
  const cells = new Set(cutCells);
  const focusableCell = cells.has(activeCell) ? activeCell : (cutCells[0] ?? "");
  const allText = !!columnTypes?.allText && GUESSED_INPUTS.includes(info.format);
  const view = views?.view ?? "stored";
  const written = view === "written" ? views?.written : null;
  const diff = view === "differences" ? views?.diff : null;
  const sample = written ?? info.sample;
  const shownRows = info.sample.length;
  const base = rowsText(info, t);
  const rows =
    !views || shownRows === 0
      ? base
      : written
        ? t("rowsAsWritten", { count: shownRows, rows: base })
        : target === ""
          ? base
          : t("rowsAsStored", { count: shownRows, rows: base, format: formatShortName(target, t) });

  const measure = useCallback(() => {
    const el = scroller.current;
    if (!el) return;
    const hidden = el.scrollWidth - el.clientWidth;
    const offset = Math.abs(el.scrollLeft);
    setMore({
      start: offset > 1,
      end: hidden - offset > 1,
      below: el.scrollHeight - el.clientHeight - el.scrollTop > 1,
      barWidth: el.offsetWidth - el.clientWidth,
      barHeight: el.offsetHeight - el.clientHeight,
    });
    const clipped = (e: HTMLElement) => e.scrollWidth > e.clientWidth;
    const names = [...el.querySelectorAll<HTMLElement>(".data__name")].flatMap((n, i) => (clipped(n) ? [i] : []));
    const values = [...el.querySelectorAll<HTMLElement>(".data__value")].filter(clipped).map((v) => v.dataset.cell);
    setCut(JSON.stringify([names, values]));
  }, []);

  useLayoutEffect(() => {
    const el = scroller.current;
    if (el) {
      el.scrollLeft = 0;
      el.scrollTop = 0;
    }
  }, [path]);

  useLayoutEffect(() => {
    measure();
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    observer?.observe(scroller.current!);
    return () => observer?.disconnect();
  }, [measure, info, view, path]);

  useEffect(() => {
    if (!chosen) return;
    setActive(chosen.at);
    scroller.current?.querySelectorAll<HTMLElement>("thead th[data-type]")[chosen.at]?.scrollIntoView?.({ block: "nearest", inline: "center" });
  }, [chosen]);

  const moveAcrossHeader = (e: KeyboardEvent<HTMLTableRowElement>) => {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const last = info.columns.length - 1;
    const forward = document.documentElement.dir === "rtl" ? -1 : 1;
    const step: Record<string, number> = { ArrowRight: forward, ArrowLeft: -forward };
    const next =
      e.key === "Home" ? 0 : e.key === "End" ? last : e.key in step ? active + step[e.key] : null;
    if (next === null) return;
    e.preventDefault();
    const target = Math.min(last, Math.max(0, next));
    setActive(target);
    const kind = (e.target as Element).closest(".data__typebtn") ? ".data__typebtn" : ".data__col";
    const stop = e.currentTarget.querySelectorAll<HTMLElement>(kind)[target];
    stop?.focus();
    stop?.closest("th")?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  };

  const moveAcrossValues = (e: KeyboardEvent<HTMLTableSectionElement>) => {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    const values = [...e.currentTarget.querySelectorAll<HTMLElement>(".data__value[tabindex]")];
    const here = values.indexOf(e.target as HTMLElement);
    const forward = document.documentElement.dir === "rtl" ? -1 : 1;
    const step: Record<string, number> = { ArrowRight: forward, ArrowLeft: -forward, ArrowDown: 1, ArrowUp: -1 };
    const next = e.key === "Home" ? 0 : e.key === "End" ? values.length - 1 : e.key in step ? here + step[e.key] : null;
    if (here < 0 || next === null) return;
    e.preventDefault();
    values[Math.min(values.length - 1, Math.max(0, next))].focus();
  };

  const regionLabel =
    label ?? (path === "" ? t("previewLabel") : t(allText ? "previewOfAllText" : "previewOf", { name: shownName(path, t) }));

  return (
    <div className="data" data-all-text={allText ? "" : undefined} data-view={views ? view : undefined} data-card-region="">
      <div
        className="data__frame"
        data-more-start={more.start ? "" : undefined}
        data-more-end={more.end ? "" : undefined}
        data-more-below={more.below ? "" : undefined}
        style={{ "--bar-w": `${more.barWidth}px`, "--bar-h": `${more.barHeight}px` } as CSSProperties}
      >
        <div
          ref={scroller}
          className="data__scroll"
          tabIndex={0}
          role="region"
          aria-label={regionLabel}
          data-card-region=""
          onScroll={measure}
        >
          <table>
            <thead onContextMenu={onHeaderMenu}>
              <tr onKeyDown={moveAcrossHeader}>
                <th scope="col" className="data__row">
                  <span className="visually-hidden">{t("rowNumber")}</span>
                  {types && (
                    <Tooltip label={t("typesCorner")} disabled={menu?.opener === corner.current}>
                      <button
                        ref={corner}
                        type="button"
                        className="data__corner"
                        aria-label={t("typesCorner")}
                        aria-haspopup="menu"
                        aria-expanded={menu?.kind === "all" && menu.opener === corner.current}
                        onClick={(e) =>
                          menu?.opener === e.currentTarget
                            ? closeMenu(false)
                            : setMenu({ kind: "all", column: null, anchor: e.currentTarget, opener: e.currentTarget })
                        }
                      >
                        <span className="icon icon--adjustments" aria-hidden="true" />
                      </button>
                    </Tooltip>
                  )}
                </th>
                {info.columns.map((col, i) => {
                  const id = String(i);
                  const type = columnTypeLabel(col.type, t);
                  const hand = reading?.hand.find((column) => column.name === col.name);
                  const fallback = fallbacks.find((column) => column.column === col.name);
                  const fell =
                    fallback &&
                    t(fallback.line === null ? "typeFallbackLineAny" : "typeFallbackLine", {
                      type: columnTypeLabel(READ_AS_TYPES[fallback.readAs], t),
                      n: fallback.line ?? 0,
                    });
                  const flag = fell ?? flags.get(col.name);
                  const bad = refused?.column === col.name ? refused : null;
                  const values = info.sample.map((row) => row[i] ?? null);
                  const asWritten = reading ? reading.allText && !hand : allText;
                  const [guessedOrigin, ...kept] = sourceLines(info.format, col.type, values, asWritten, t);
                  const origin = hand ? t("typeSourceByYou") : guessedOrigin;
                  const menuOpen = menu?.kind === "type" && menu.column === i;
                  const icon = <span className={`icon icon--${TYPE_ICONS[col.type] ?? "text"} data__type`} aria-hidden="true" />;
                  return (
                    <th key={col.name} scope="col" data-type={col.type} data-current={i === current ? "" : undefined} {...cards.wrap(id)}>
                      <span className="data__head">
                      {types && (
                        <Tooltip label={t("typeButtonTip", { type })} disabled={menuOpen}>
                          <button
                            type="button"
                            className="data__typebtn"
                            tabIndex={i === active ? 0 : -1}
                            aria-haspopup="menu"
                            aria-expanded={menuOpen}
                            aria-label={t(hand ? "typeButtonSet" : types.allText ? "typeButton" : "typeButtonDetected", {
                              column: col.name,
                              type,
                            })}
                            onFocus={() => setActive(i)}
                            onClick={(e) => (menuOpen ? closeMenu(false) : openType(i, e.currentTarget))}
                          >
                            {icon}
                          </button>
                        </Tooltip>
                      )}
                      <button
                        type="button"
                        className="data__col"
                        tabIndex={i === active ? 0 : -1}
                        {...cards.trigger(id)}
                        onFocus={(e) => {
                          setActive(i);
                          cards.trigger(id).onFocus(e);
                        }}
                      >
                        {!types && icon}
                        <span className="data__name" dir="auto">
                          {col.name}
                        </span>
                        {bad ? (
                          <span className="icon icon--circle-x data__mark" data-mark="refused" aria-hidden="true" />
                        ) : (
                          flag && <span className="icon icon--warning data__mark data__flag" data-mark="changed" aria-hidden="true" />
                        )}
                        <span className="visually-hidden">
                          , {type}
                          {bad && t("cantBeWrittenToExcel")}
                        </span>
                      </button>
                      <TypeCard id={cards.cardId(id)} open={cards.open === id && !menu}>
                        <span className={`icon icon--${TYPE_ICONS[col.type] ?? "text"}`} aria-hidden="true" />
                        <strong>{type}</strong>
                        {cutNames.includes(i) && <span dir="auto">{shownName(col.name, t, false)}</span>}
                        {origin && <span data-origin="">{origin}</span>}
                        {targetLines(col.type, col.arrowType, target, asWritten, t).map((line) => (
                          <span key={line.text} data-target="">
                            {line.text}
                            {line.code && <code>{line.code}</code>}
                            {line.after}
                          </span>
                        ))}
                        {kept.map((line) => (
                          <span key={line}>{line}</span>
                        ))}
                        {flag && !bad && (
                          <span data-line="changed">
                            <span className="icon icon--warning" aria-hidden="true" />
                            {flag}
                          </span>
                        )}
                        {bad && (
                          <span data-line="refused">
                            <span className="icon icon--circle-x" aria-hidden="true" />
                            {bad.line}
                          </span>
                        )}
                      </TypeCard>
                      </span>
                    </th>
                  );
                })}
              </tr>
            </thead>
            <tbody onKeyDown={moveAcrossValues}>
              {sample.map((row, r) => (
                <tr key={r}>
                  <th scope="row" className="data__row">
                    {r + 1}
                  </th>
                  {row.map((cell, c) => (
                    <Cell
                      key={c}
                      value={cell}
                      type={info.columns[c]?.type ?? "string"}
                      pos={`${r}:${c}`}
                      cut={cells.has(`${r}:${c}`)}
                      active={focusableCell === `${r}:${c}`}
                      onActive={() => setActiveCell(`${r}:${c}`)}
                      bad={!!refused && refused.value !== undefined && refused.column === info.columns[c]?.name && cell === refused.value}
                      current={c === current}
                      diff={diff?.cells[r]?.[c] ?? null}
                      t={t}
                    />
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </div>
      <span className="visually-hidden">{t(types ? "headerHintTypes" : "headerHint")}</span>
      {menu?.kind === "type" && menu.column !== null && types && (
        <TypeMenu
          key={menu.column}
          column={info.columns[menu.column].name}
          current={
            types.hand.find((column) => column.name === info.columns[menu.column!].name)?.readAs ??
            readAsOf(info.columns[menu.column].type)
          }
          guessed={readAsOf(types.guessed?.find((column) => column.name === info.columns[menu.column!].name)?.type)}
          anchor={menu.anchor}
          within={scroller.current}
          onChoose={(readAs) => {
            types.onColumn(info.columns[menu.column!].name, readAs);
            closeMenu(true);
          }}
          onClose={closeMenu}
        />
      )}
      {menu?.kind === "all" && types && (
        <AllTypesMenu
          mode={types.hand.length > 0 ? "perColumn" : types.allText ? "text" : "detected"}
          detects={types.detects}
          column={
            menu.column === null
              ? null
              : {
                  name: info.columns[menu.column].name,
                  type: columnTypeLabel(info.columns[menu.column].type, t),
                  icon: TYPE_ICONS[info.columns[menu.column].type] ?? "text",
                }
          }
          anchor={menu.anchor}
          within={scroller.current}
          onAll={(allText) => {
            types.onAll(allText);
            closeMenu(true);
          }}
          onColumn={() => menu.column !== null && menu.opener && openType(menu.column, menu.opener, menu.anchor)}
          onClose={closeMenu}
        />
      )}
      {captionText !== undefined ? (
        <p className="data__caption">{captionText}</p>
      ) : (
        <TableCaption
          path={path}
          format={info.format}
          target={target}
          rows={rows}
          note={diff ? t("diffStruck") : undefined}
          columnTypes={columnTypes}
          changed={info.columns.filter((col) => flags.has(col.name) && refused?.column !== col.name).length}
          cards={cards}
        />
      )}
      <Facts facts={facts} />
    </div>
  );
}
