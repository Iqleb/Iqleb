import { describe, expect, it } from "vitest";
import { LANGS, makeTranslator } from "./i18n";
import { foundMessages } from "./messages";
import type { NoteDetail } from "./ipc.generated";

describe.each(LANGS.map((language) => language.code))("MicroDVD in %s", (lang) => {
  const t = makeTranslator(lang);
  const bars: NoteDetail = { kind: "captionTextAsMarkup", key: "MicroDVD-line-break", count: 1, columns: [] };
  const braces = { ...bars, key: "MicroDVD" };

  it("reports the bar substitution separately from brace markup", () => {
    const [bar] = foundMessages([bars], t);
    expect(bar.title).toBe(t("noticeMicroDvdBarTitle"));
    expect(bar.body).toContain("|");
    expect(bar.body).toContain("¦");
    expect(bar.tone).toBe("loss");
    const [markup] = foundMessages([braces], t);
    expect(markup.title).toBe(t("noticeCaptionMarkupTitle"));
    for (const details of [[bars, braces], [braces, bars]]) {
      const both = foundMessages(details, t);
      expect(both).toHaveLength(2);
      expect(both).toContainEqual(markup);
      expect(both).toContainEqual(bar);
    }
  });
});
