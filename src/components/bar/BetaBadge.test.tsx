import { afterEach, describe, expect, it } from "vitest";
import { cleanup, render } from "@testing-library/react";
import { BetaBadge } from "./BetaBadge";
import { I18nContext } from "../../hooks/useI18n";
import { LANGS, MESSAGES, makeTranslator } from "../../i18n";

afterEach(cleanup);

describe("BetaBadge", () => {
  for (const { code } of LANGS) {
    it(`shows the badge word and a screen-reader sentence in ${code}`, () => {
      const { container } = render(
        <I18nContext.Provider value={makeTranslator(code)}>
          <BetaBadge />
        </I18nContext.Provider>,
      );
      const visible = container.querySelector('[aria-hidden="true"]');
      const spoken = container.querySelector(".visually-hidden");
      expect(visible?.textContent).toBe(MESSAGES[code].betaBadge);
      expect(spoken?.textContent).toBe(MESSAGES[code].betaBadgeLabel);
      expect(container.querySelector(".badge")?.getAttribute("data-tone")).toBe("beta");
    });
  }
});
