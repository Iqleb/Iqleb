import { useContext, useEffect, useState, type KeyboardEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { GUESSED_INPUTS } from "../../columnTypes";
import { formatShortName } from "../../formats";
import { useT } from "../../hooks/useI18n";
import { InspectContext, type OutlineKind } from "../../hooks/useInspect";
import type { ColumnInfo, DesktopInspection } from "../../ipc.generated";
import { shownName } from "../../shownName";
import { pixelSize } from "../../stageFacts";
import { formatBytes } from "../../state";
import { TYPE_ICONS, columnTypeLabel } from "../table/types";
import { Tooltip } from "../controls/Tooltip";

export const MOVES: Record<string, (at: number, count: number) => number> = {
  ArrowDown: (at, count) => Math.min(count - 1, at + 1),
  ArrowUp: (at) => Math.max(0, at - 1),
  Home: () => 0,
  End: (_, count) => count - 1,
};

export const isTyped = (columns: readonly ColumnInfo[]): boolean => columns.some((column) => column.type !== "string");

export function Outline({ kind, children }: { kind: OutlineKind | null; children: ReactNode }) {
  const inspect = useContext(InspectContext);
  const outline = inspect?.outline;
  useEffect(() => {
    outline?.(kind);
    return () => outline?.(null);
  }, [outline, kind]);
  const host = inspect?.open && kind ? inspect.outlineHost : null;
  return host ? createPortal(children, host) : null;
}

export function ColumnsOutline({
  format,
  columns,
  differ,
  current,
  onChoose,
  perColumn = false,
  changeable = false,
}: {
  perColumn?: boolean;
  changeable?: boolean;
  format: string;
  columns: readonly ColumnInfo[];
  differ: readonly number[] | null;
  current: number | null;
  onChoose: (column: number) => void;
}) {
  const t = useT();
  const [focused, setFocused] = useState(-1);
  const tabStop = focused in columns ? focused : (current ?? 0);
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const move = event.altKey || event.ctrlKey || event.metaKey ? undefined : MOVES[event.key];
    if (!move) return;
    const rows = [...event.currentTarget.querySelectorAll<HTMLElement>("[data-column]")];
    const at = rows.indexOf(document.activeElement as HTMLElement);
    if (at < 0) return;
    event.preventDefault();
    rows[move(at, rows.length)]?.focus();
  };
  return (
    <>
      <h2 className="outline__head">
        {t("outlineColumns")}
        <span className="outline__count">{columns.length}</span>
      </h2>
      <ul
        className="outline__rows"
        onKeyDown={onKeyDown}
        onFocus={(event) => setFocused(Number(event.target.dataset.column ?? -1))}
        onBlur={() => setFocused(-1)}
      >
        {columns.map((column, index) => {
          const count = differ?.[index] ?? 0;
          const type = columnTypeLabel(column.type, t);
          const differs = count > 0 ? [t("viewDiffer", { count })] : [];
          return (
            <li key={index}>
              <Tooltip label={[shownName(column.name, t, false), type, ...differs].join(" · ")}>
                <button
                  type="button"
                  className="outline__row"
                  data-column={index}
                  aria-current={index === current ? "true" : undefined}
                  tabIndex={index === tabStop ? 0 : -1}
                  onClick={() => onChoose(index)}
                >
                  <span className={`icon icon--${TYPE_ICONS[column.type] ?? "text"}`} aria-hidden="true" />
                  <bdi className="outline__name">{column.name}</bdi>
                  {count > 0 && (
                    <span className="outline__differ">
                      <span className="visually-hidden">, </span>
                      {t("outlineDiffer", { count })}
                    </span>
                  )}
                  <span className="visually-hidden">, {type}</span>
                </button>
              </Tooltip>
            </li>
          );
        })}
      </ul>
      <p className="outline__foot">
        {t(perColumn ? "outlinePerColumn" : !isTyped(columns) ? "outlineAllText" : GUESSED_INPUTS.includes(format) ? "outlineDetected" : "outlineSetByFile")}
        {changeable && <span data-change-hint=""> {t("outlineChangeTypes")}</span>}
      </p>
    </>
  );
}

export function PictureOutline({ info }: { info: DesktopInspection }) {
  const t = useT();
  const image = info.image;
  if (!image) return null;
  const facts = [
    [t("inspectSize"), pixelSize(image, t)],
    [t("inspectFormat"), formatShortName(info.format, t)],
    ...(info.fileBytes === null ? [] : [[t("outlineOnDisk"), formatBytes(info.fileBytes, t.lang)]]),
    [t("outlineColour"), image.colorType],
    ...(image.frames > 1 ? [[t("outlineFrames"), String(image.frames)]] : []),
  ];
  return (
    <>
      <h2 className="outline__head">{t("outlinePicture")}</h2>
      <dl className="outline__facts">
        {facts.map(([label, value]) => (
          <div key={label}>
            <dt>{label}</dt>
            <dd>
              <bdi>{value}</bdi>
            </dd>
          </div>
        ))}
      </dl>
    </>
  );
}
