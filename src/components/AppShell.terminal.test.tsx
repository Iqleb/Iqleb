import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../hooks/useI18n";
import { makeTranslator } from "../i18n";
import type { Phase } from "../state";
import type { LogLine } from "../terminalLog";
import { settingsControl } from "../testing/settingsControl";
import { AppShell, type TerminalControl } from "./AppShell";

const t = makeTranslator("en");

function shell(open: boolean, lines: LogLine[] = []) {
  const terminal: TerminalControl = { lines, open, setOpen: vi.fn() };
  const view = render(
    <I18nContext.Provider value={t}>
      <AppShell phase={{ name: "idle" } as Phase} dragging={false} settings={settingsControl()} onOpen={vi.fn()} onOpenFolder={vi.fn()} onNew={vi.fn()} terminal={terminal}>
        {null}
      </AppShell>
    </I18nContext.Provider>,
  );
  return { terminal, view };
}

afterEach(cleanup);

describe("the terminal in the shell", () => {
  it("sits under the stage, before the status line in F6 order, while open", () => {
    const { view } = shell(true);
    expect([...view.container.querySelectorAll("[data-region]")].map((region) => region.getAttribute("data-region"))).toEqual([
      "topbar",
      "stage",
      "terminal",
      "status",
    ]);
    expect(view.container.querySelector(".frame__main > .stage + .term")).not.toBeNull();
  });

  it("is absent while closed and opens from Control+`", () => {
    const { terminal, view } = shell(false);
    expect(view.container.querySelector(".term")).toBeNull();
    const toggle = screen.getByRole("button", { name: t("terminal") });
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    fireEvent.keyDown(window, { key: "`", code: "Backquote", ctrlKey: true });
    expect(terminal.setOpen).toHaveBeenCalledWith(true);
  });

  it("announces a copied command once", async () => {
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: () => Promise.resolve() } });
    shell(true, [{ id: 1, kind: "command", at: 0, text: "iqleb convert a.csv --to parquet", sentence: "" }]);
    fireEvent.click(screen.getByRole("button", { name: t("terminalCopy") }));
    const said = () => [...document.querySelectorAll("[role=status], [aria-live=polite]")].map((region) => region.textContent).filter(Boolean);
    await waitFor(() => expect(said()).toEqual([t("copied")]));
  });

  it("returns focus to the status item when hidden", () => {
    const { terminal } = shell(true);
    fireEvent.click(screen.getByRole("button", { name: t("terminalHideShort") }));
    expect(terminal.setOpen).toHaveBeenCalledWith(false);
    expect(document.activeElement).toBe(screen.getByRole("button", { name: t("terminal") }));
  });
});
