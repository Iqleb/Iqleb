import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import { HIGHLIGHT_KEYS } from "../../whatsNew";
import { WhatsNew } from "./WhatsNew";

afterEach(cleanup);

describe("WhatsNew", () => {
  it("lists the highlights, reports that it was shown and hands focus to Open files on dismiss", () => {
    const onShown = vi.fn();
    const onDismiss = vi.fn();
    render(
      <I18nContext.Provider value={makeTranslator("en")}>
        <main>
          <WhatsNew onShown={onShown} onDismiss={onDismiss} />
          <button type="button" data-focus="start">
            Open files
          </button>
        </main>
      </I18nContext.Provider>,
    );
    expect(screen.getByRole("region", { name: "What’s new in Iqleb 0.1.0" })).toBeTruthy();
    expect(screen.getAllByRole("listitem")).toHaveLength(HIGHLIGHT_KEYS.length);
    expect(onShown).toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    expect(onDismiss).toHaveBeenCalledOnce();
    expect(document.activeElement?.getAttribute("data-focus")).toBe("start");
  });
});
