import { describe, expect, it, vi } from "vitest";
import { LANGS, makeTranslator } from "../../i18n";
import { matchItems, paletteItems, type PaletteSource } from "./items";
import { paletteSource } from "../../testing/paletteSource";

const t = makeTranslator("en");

const typeItems = (over: Partial<PaletteSource>, translate = t) =>
  paletteItems(translate, paletteSource({ idle: false, ...over })).filter((item) => item.id === "command-types-text" || item.id === "command-types-detect");

describe("palette column type commands", () => {
  it("lists both commands, of the kind Column types, for a table whose types can change", () => {
    const onAllTypes = vi.fn();
    const items = typeItems({ onAllTypes });
    expect(items.map((item) => [item.group, item.label, item.hint])).toEqual([
      ["commands", "Every column as text", "Column types"],
      ["commands", "Detect column types", "Column types"],
    ]);
    for (const item of items) if ("run" in item) item.run();
    expect(onAllTypes.mock.calls).toEqual([[true], [false]]);
  });

  it("lists neither when the shown file sets its own types", () => {
    expect(typeItems({ onAllTypes: null })).toEqual([]);
    expect(typeItems({})).toEqual([]);
  });

  it("finds them by their kind", () => {
    const found = matchItems(paletteItems(t, paletteSource({ onAllTypes: vi.fn() })), "column types");
    expect(found.map((item) => item.id)).toEqual(expect.arrayContaining(["command-types-text", "command-types-detect"]));
  });

  it.each(LANGS.map((lang) => lang.code))("words them in %s", (lang) => {
    const translate = makeTranslator(lang);
    expect(typeItems({ onAllTypes: vi.fn() }, translate).map((item) => item.label)).toEqual([
      translate("typesEveryText"),
      translate("typesDetectColumns"),
    ]);
  });
});
