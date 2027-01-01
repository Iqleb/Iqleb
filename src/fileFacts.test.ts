import { expect, it } from "vitest";
import { readingFacts } from "./fileFacts";
import { makeTranslator } from "./i18n";
import { inspection } from "./testing/inspection";

const t = makeTranslator("en");

it.each([
  ["xlsx", "sheet"],
  ["sqlite", "table"],
  ["htmltables", "table"],
] as const)("calls the part of a %s file that was read a %s", (format, word) => {
  const facts = readingFacts(inspection({ format, inspectedSheet: "People" }), t);
  expect(facts).toEqual([t("inspectFactLabelled", { option: t(word), value: "People" })]);
});
