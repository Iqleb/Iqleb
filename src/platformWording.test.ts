import { describe, expect, it } from "vitest";
import { MESSAGES, type Lang, type TKey } from "./i18n";

const en = MESSAGES.en;

const components = import.meta.glob<string>(["./components/**/*.tsx", "!./components/**/*.test.tsx"], { query: "?raw", import: "default", eager: true });

const linuxKeys = (Object.keys(en) as TKey[]).filter((key) => key.endsWith("Linux"));

describe("platform wording", () => {
  it("has a Linux sentence for where Iqleb runs", () => {
    expect(linuxKeys).toContain("statusRunsOnLinux");
  });

  it("keeps Windows words out of every Linux string in every language", () => {
    for (const lang of Object.keys(MESSAGES) as Lang[]) {
      for (const key of linuxKeys) expect(MESSAGES[lang][key], `${lang}.${key}`).not.toMatch(/\bPC\b|Windows|Explorer/i);
    }
  });

  it("words Show in folder for each platform", () => {
    expect(linuxKeys).toContain("showInFolderTitleLinux");
    expect(en.showInFolderTitle).toBe("Opens {folder} with {name} selected");
    expect(en.showInFolderTitleLinux).toBe("Opens {folder} in your file manager");
  });

  it("words Show in folder in one place, so that macOS says Finder everywhere", () => {
    expect(Object.keys(components).length).toBeGreaterThan(30);
    expect(Object.entries(components).filter(([, source]) => /["'`]showInFolder["'`]/.test(source)).map(([path]) => path)).toEqual([]);
  });

  it("says PC only on Windows in English", () => {
    expect(en.statusRunsOn).toBe("Runs on this PC");
    expect(en.statusRunsOnLinux).toBe("Runs on this computer");
  });

  it("writes the product name in Arabic script in the Arabic status line", () => {
    for (const key of ["statusRunsOnTitle", "statusVersion", "statusVersionReleased"] as const) {
      expect(MESSAGES.ar[key], key).toContain("إقلب");
      expect(MESSAGES.ar[key], key).not.toContain("Iqleb");
    }
  });

  it("claims only what Iqleb's own code guarantees about the network", () => {
    expect(en.statusRunsOnTitle).toBe("Iqleb’s own code contains no networking. Network folders still work.");
  });

  it("makes the same network claim wherever updates are explained, in every language", () => {
    for (const lang of Object.keys(MESSAGES) as Lang[]) {
      const claim = MESSAGES[lang].statusRunsOnTitle.match(/^.*?[.。]/)?.[0] ?? "";
      expect(claim, lang).not.toBe("");
      for (const key of ["aboutUpdate", "updatePageSends", "aboutUpdateStore"] as const) expect(MESSAGES[lang][key], `${lang}.${key}`).toContain(claim);
    }
  });
});
