import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator } from "../../i18n";
import { CopyLabel } from "./CopyLabel";

afterEach(cleanup);

it.each([
  [false, "Copy"],
  [true, "Copied"],
])("gives a copy button one of its two words as its name (copied: %s)", (copied, name) => {
  render(
    <I18nContext.Provider value={makeTranslator("en")}>
      <button type="button">
        <CopyLabel copied={copied}>Copy</CopyLabel>
      </button>
    </I18nContext.Provider>,
  );
  expect(screen.getByRole("button", { name })).toBeTruthy();
});
