import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import { StatusLine } from "./StatusLine";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));

afterEach(cleanup);

it("puts the Terminal item before the platform sentence", () => {
  const t = makeTranslator("en");
  render(
    <I18nContext.Provider value={t}>
      <StatusLine word="ready" onAbout={vi.fn()} terminal={{ open: false, onToggle: vi.fn() }} />
    </I18nContext.Provider>,
  );
  const toggle = screen.getByRole("button", { name: t("terminal") });
  const platform = screen.getByText(/^Runs on this/);
  expect(toggle.compareDocumentPosition(platform) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
});

it.each([
  [false, "Show the terminal"],
  [true, "Hide the terminal"],
])("with the terminal open: %s, its tooltip says what a press does", async (open, says) => {
  render(
    <I18nContext.Provider value={makeTranslator("en")}>
      <StatusLine word="ready" onAbout={vi.fn()} terminal={{ open, onToggle: vi.fn() }} />
    </I18nContext.Provider>,
  );
  const toggle = screen.getByRole("button", { name: "Terminal", pressed: open });
  fireEvent.mouseEnter(toggle);
  await waitFor(() => expect(document.querySelector(".tooltip")?.textContent).toBe(says));
});
