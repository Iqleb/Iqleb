import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { targetsFor } from "../../formats";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import type { Routes } from "../../targets";
import { RoutesTable } from "./RoutesTable";

const t = makeTranslator("en");
const onTarget = vi.fn();
const onRemove = vi.fn();
const onDrop = vi.fn();

const routes: Routes = {
  png: { to: "jpg", updatedAt: 2 },
  csv: { to: "parquet", updatedAt: 1, onDrop: true },
};

function show(shown: Routes = routes) {
  return render(
    <I18nContext.Provider value={t}>
      <RoutesTable routes={shown} onTarget={onTarget} onRemove={onRemove} onDrop={onDrop} />
    </I18nContext.Provider>,
  );
}

const row = (from: string) => document.querySelector<HTMLTableRowElement>(`[data-route="${from}"]`)!;

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("Remembered targets table", () => {
  it("lists each remembered route by name with its target and switch", () => {
    show();
    const table = screen.getByRole("table", { name: t("routesTitle") });
    expect(within(table).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      t("routesFrom"),
      t("routesTo"),
      t("routesOnDrop"),
    ]);
    expect(within(table).getAllByRole("rowheader").map((cell) => cell.textContent)).toEqual(["CSV", "PNG"]);
    expect((within(row("csv")).getByRole("combobox") as HTMLSelectElement).value).toBe("parquet");
    expect(within(row("csv")).getByRole("switch").getAttribute("aria-checked")).toBe("true");
    expect(within(row("png")).getByRole("switch").getAttribute("aria-checked")).toBe("false");
  });

  it("has no switch for fixed-width text, which waits for its layout when it is dropped", () => {
    show({ ...routes, fwf: { to: "xlsx", updatedAt: 3 } });
    expect(within(row("fwf")).getByRole("combobox")).not.toBeNull();
    expect(within(row("fwf")).queryByRole("switch")).toBeNull();
  });

  it("says when nothing is remembered yet", () => {
    show({});
    expect(screen.queryByRole("table")).toBeNull();
    expect(screen.getByText(t("routesEmpty"))).toBeTruthy();
  });

  it("offers every target of the kind and changes the route to the one chosen", () => {
    show();
    const select = within(row("csv")).getByRole("combobox", { name: t("routeTarget", { from: "CSV" }) }) as HTMLSelectElement;
    expect([...select.options].map((option) => option.value)).toEqual([
      "parquet",
      ...targetsFor("csv").filter((to) => to !== "parquet"),
      ":forget",
    ]);
    fireEvent.change(select, { target: { value: "xlsx" } });
    expect(onTarget).toHaveBeenCalledExactlyOnceWith("csv", "xlsx");
    expect(onRemove).not.toHaveBeenCalled();
  });

  it("keeps a remembered target the kind no longer offers selectable", () => {
    show({ csv: { to: "gone", updatedAt: 1 } });
    expect((within(row("csv")).getByRole("combobox") as HTMLSelectElement).value).toBe("gone");
  });

  it("removes a route from its own row", () => {
    show();
    const select = within(row("png")).getByRole("combobox");
    expect(within(select).getByRole("option", { name: t("routeForget") })).toBeTruthy();
    fireEvent.change(select, { target: { value: ":forget" } });
    expect(onRemove).toHaveBeenCalledExactlyOnceWith("png");
    expect(onTarget).not.toHaveBeenCalled();
  });

  it("moves focus to the next row, the previous row, then the Remember switch when a target is forgotten", async () => {
    function Live() {
      const [shown, setShown] = useState<Routes>({ ...routes, wav: { to: "flac", updatedAt: 3 } });
      return (
        <I18nContext.Provider value={t}>
          <div>
            <button type="button" role="switch" aria-checked="true" data-remember="" />
            <RoutesTable
              routes={shown}
              onTarget={onTarget}
              onRemove={(from) => setShown(Object.fromEntries(Object.entries(shown).filter(([kind]) => kind !== from)))}
              onDrop={onDrop}
            />
          </div>
        </I18nContext.Provider>
      );
    }
    render(<Live />);
    const forget = (from: string) => fireEvent.change(within(row(from)).getByRole("combobox"), { target: { value: ":forget" } });
    forget("png");
    await waitFor(() => expect(document.activeElement).toBe(within(row("wav")).getByRole("combobox")));
    forget("wav");
    await waitFor(() => expect(document.activeElement).toBe(within(row("csv")).getByRole("combobox")));
    forget("csv");
    await waitFor(() => expect(document.activeElement).toBe(document.querySelector("[data-remember]")));
  });

  it("turns Convert on drop on and off for one route, naming the route on the switch", () => {
    show();
    fireEvent.click(within(row("png")).getByRole("switch", { name: t("routeOnDrop", { from: "PNG", to: "JPG" }) }));
    expect(onDrop).toHaveBeenLastCalledWith("png", true);
    fireEvent.click(within(row("csv")).getByRole("switch", { name: t("routeOnDrop", { from: "CSV", to: "Parquet" }) }));
    expect(onDrop).toHaveBeenLastCalledWith("csv", false);
  });
});
