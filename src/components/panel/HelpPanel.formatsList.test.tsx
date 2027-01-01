import { cleanup, render } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { TARGETS, formatShortName } from "../../formats";
import { I18nContext } from "../../hooks/useI18n";
import { makeTranslator, type Lang } from "../../i18n";
import { HelpPanel } from "./HelpPanel";

afterEach(cleanup);

it.each<[Lang, string]>([
  ["en", ", "],
  ["ar", "، "],
  ["es", ", "],
  ["fr", ", "],
])("joins the targets of a format as %s writes a list", (lang, separator) => {
  const t = makeTranslator(lang);
  render(
    <I18nContext.Provider value={t}>
      <HelpPanel tab="formats" onTab={() => {}} onClose={() => {}} onSearch={() => {}} onTerminal={() => {}} onSettings={() => {}} />
    </I18nContext.Provider>,
  );
  expect(document.querySelector('tr[data-format="csv"] > td')!.textContent).toBe(
    TARGETS.csv.map((target) => formatShortName(target, t)).join(separator),
  );
});
