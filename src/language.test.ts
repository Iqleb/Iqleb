import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { applyLang, rememberLang, storedLang } from "./language";

const KEY = "iqleb.language";

beforeEach(() => {
  window.localStorage.clear();
  document.documentElement.setAttribute("lang", "en");
  document.documentElement.setAttribute("dir", "ltr");
});

afterEach(() => vi.restoreAllMocks());

describe("storedLang", () => {
  it.each(["en", "ar", "es", "fr"])("returns the remembered %s", (code) => {
    window.localStorage.setItem(KEY, code);
    expect(storedLang()).toBe(code);
  });

  it.each([[null], ["xx"], ["ar-SA"], ["AR"], [" ar"], ["1"], ["{}"], [""]])(
    "falls back to en for %j",
    (value) => {
      if (value !== null) window.localStorage.setItem(KEY, value);
      expect(storedLang()).toBe("en");
    },
  );

  it("falls back to en when storage throws", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(storedLang()).toBe("en");
  });
});

describe("storedLang with nothing saved", () => {
  const computer = (language: string) => vi.spyOn(window.navigator, "language", "get").mockReturnValue(language);

  it.each([["ar", "ar"], ["ar-SY", "ar"], ["es-419", "es"], ["fr-CA", "fr"], ["de-AT", "de"], ["pt-PT", "pt-BR"], ["zh-CN", "zh-CN"], ["zh-SG", "zh-CN"]])("follows a computer set to %s", (language, expected) => {
    computer(language);
    expect(storedLang()).toBe(expected);
  });

  it.each(["zh-TW", "arn", "ar-Latn", "est-EE", ""])("is English on a computer set to %j", (language) => {
    computer(language);
    expect(storedLang()).toBe("en");
  });

  it("follows the computer when storage throws", () => {
    computer("ar-SY");
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(storedLang()).toBe("ar");
  });

  it("keeps a saved language on a computer set to another one", () => {
    computer("ar-SY");
    window.localStorage.setItem(KEY, "en");
    expect(storedLang()).toBe("en");
  });
});

describe("rememberLang", () => {
  it("writes the code under the mirror key", () => {
    rememberLang("fr");
    expect(window.localStorage.getItem(KEY)).toBe("fr");
  });

  it("ignores a storage that throws", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("full");
    });
    expect(() => rememberLang("ar")).not.toThrow();
  });
});

describe("applyLang", () => {
  it("sets lang and a right-to-left dir for ar", () => {
    applyLang("ar");
    expect(document.documentElement.getAttribute("lang")).toBe("ar");
    expect(document.documentElement.getAttribute("dir")).toBe("rtl");
  });

  it.each(["en", "es", "fr"] as const)("sets lang and a left-to-right dir for %s", (code) => {
    applyLang("ar");
    applyLang(code);
    expect(document.documentElement.getAttribute("lang")).toBe(code);
    expect(document.documentElement.getAttribute("dir")).toBe("ltr");
  });
});
