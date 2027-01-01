import { useT } from "../../hooks/useI18n";
import { formatShortName, targetsFor } from "../../formats";
import type { Routes } from "../../targets";
import { Pick } from "./Pick";
import { Switch } from "./Switch";

const FORGET = ":forget";

export function RoutesTable({
  routes,
  onTarget,
  onRemove,
  onDrop,
}: {
  routes: Routes;
  onTarget: (from: string, to: string) => void;
  onRemove: (from: string) => void;
  onDrop: (from: string, on: boolean) => void;
}) {
  const t = useT();
  const rows = Object.entries(routes)
    .map(([from, route]) => ({ from, route, name: formatShortName(from, t) }))
    .sort((a, b) => a.name.localeCompare(b.name));
  const forget = (from: string, row: HTMLElement | null) => {
    const next = (row?.nextElementSibling ?? row?.previousElementSibling)?.getAttribute("data-route");
    const around = row?.closest("table")?.parentElement;
    onRemove(from);
    window.setTimeout(() => around?.querySelector<HTMLElement>(next ? `[data-route="${next}"] select` : "[role=switch]")?.focus());
  };
  if (rows.length === 0) return <p className="set__sub">{t("routesEmpty")}</p>;
  return (
    <table className="routes" aria-label={t("routesTitle")}>
      <thead>
        <tr>
          <th scope="col">{t("routesFrom")}</th>
          <th scope="col">{t("routesTo")}</th>
          <th scope="col">{t("routesOnDrop")}</th>
        </tr>
      </thead>
      <tbody>
        {rows.map(({ from, route, name }) => (
          <tr key={from} data-route={from}>
            <th scope="row">{name}</th>
            <td>
              <Pick>
                <select
                  aria-label={t("routeTarget", { from: name })}
                  value={route.to}
                  onChange={(e) => (e.target.value === FORGET ? forget(from, e.target.closest("tr")) : onTarget(from, e.target.value))}
                >
                  {[...new Set([route.to, ...targetsFor(from)])].map((to) => (
                    <option key={to} value={to}>
                      {formatShortName(to, t)}
                    </option>
                  ))}
                  <option value={FORGET}>{t("routeForget")}</option>
                </select>
              </Pick>
            </td>
            <td>
              {from !== "fwf" && (
                <Switch
                  checked={route.onDrop === true}
                  label={t("routeOnDrop", { from: name, to: formatShortName(route.to, t) })}
                  onChange={(on) => onDrop(from, on)}
                />
              )}
            </td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
