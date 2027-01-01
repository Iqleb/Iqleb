import { describe, expect, it } from "vitest";
import { MESSAGES } from "./i18n";
import { CODES, namesSide, TRANSLATED } from "./testing/locales";
const KEYS = ["widthList", "widthPanel", "paletteAdjust"] as const;

describe("the wording of the width handles", () => {
  it("is translated, not copied from English", () => {
    for (const key of KEYS) {
      for (const lang of TRANSLATED) expect(MESSAGES[lang][key]).not.toBe(MESSAGES.en[key]);
    }
  });

  it("names no side of the screen, so it holds in a right-to-left window", () => {
    for (const lang of CODES) {
      for (const key of KEYS) expect(MESSAGES[lang][key]).not.toMatch(namesSide(lang));
    }
  });

  it("says what the issue asks for", () => {
    expect(MESSAGES.en.widthList).toBe("Width of the Conversions list");
    expect(MESSAGES.ar.widthList).toBe("عرض قائمة التحويلات");
    expect(MESSAGES.es.widthPanel).toBe("Ancho del panel");
    expect(MESSAGES.fr.widthPanel).toBe("Largeur du panneau");
  });
});
