import { USUAL_TARGETS } from "./formats.generated";
import { formatShortName } from "./formats";
import type { Translator } from "./i18n";
import type { DesktopInspection } from "./ipc.generated";
import { XLSX_MAX_DATA_ROWS } from "./messages";
import { isTableTarget } from "./stageMarks";

export type Routes = Record<string, { to: string; updatedAt: number; onDrop?: boolean }>;

export function parseRoutes(raw: unknown): Routes {
  if (typeof raw !== "object" || raw === null) return {};
  return Object.fromEntries(
    Object.entries(raw).flatMap(([from, route]) =>
      typeof route?.to === "string" && typeof route.updatedAt === "number"
        ? [[from, { to: route.to, updatedAt: route.updatedAt, ...(route.onDrop === true ? { onDrop: true } : {}) }]]
        : [],
    ),
  );
}

export type RowCount = number | null;

export const tooLongForExcel = (format: string, rows: RowCount): rows is number =>
  rows !== null && rows > XLSX_MAX_DATA_ROWS && usualTarget(format)?.to === "xlsx";

export function usualTarget(format: string, rows: RowCount = null): { to: string; beta: boolean } | undefined {
  if (!Object.hasOwn(USUAL_TARGETS, format)) return undefined;
  return tooLongForExcel(format, rows) ? { to: "csv", beta: false } : USUAL_TARGETS[format];
}

const offeredOr = (target: string | undefined, offered: readonly string[]) =>
  target !== undefined && offered.includes(target) ? target : undefined;

export const proposable = (info: DesktopInspection, offered: string[]) =>
  info.pdf?.tables === 0 ? offered.filter((target) => !isTableTarget(target)) : offered;

export function proposeTarget(
  format: string,
  offered: readonly string[],
  routes: Routes,
  legacy?: string | null,
  rows: RowCount = null,
): string {
  const usual = usualTarget(format, rows);
  return (
    offeredOr(routes[format]?.to, offered) ??
    offeredOr(legacy ?? undefined, offered) ??
    offeredOr(usual?.beta ? undefined : usual?.to, offered) ??
    ""
  );
}

export function targetTitle(
  format: string,
  target: string,
  offered: readonly string[],
  routes: Routes,
  t: Translator,
  rows: RowCount = null,
): string {
  const source = formatShortName(format, t);
  const name = (token: string) => formatShortName(token, t);
  const remembered = offeredOr(routes[format]?.to, offered);
  const usual = offeredOr(usualTarget(format, rows)?.to, offered);
  const background = remembered
    ? t("targetUsualRemembered", { target: name(remembered), format: source })
    : usual
      ? t("targetUsualCounterpart", { target: name(usual), format: source })
      : t("targetUsualNone", { format: source });
  if (target === "") {
    return usual
      ? background
      : t("targetUnsetTitle", { list: offered.map((token) => formatShortName(token, t)).join(t("listSeparator")), format: source });
  }
  if (target === remembered) return t("targetRemembered", { format: source });
  if (target === usual && tooLongForExcel(format, rows)) {
    return t("noticeExcelRowsBody", { max: XLSX_MAX_DATA_ROWS, count: rows });
  }
  if (target === usual && !usualTarget(format)?.beta) return t("targetProposed", { format: source });
  return t("targetChosen", { target: name(target), usual: background });
}
