import { describe, expect, it } from "vitest";
import { MESSAGES, type Lang, type TKey } from "./i18n";

const en = MESSAGES.en;

const sources = import.meta.glob<string>(["./**/*.tsx", "!./**/*.test.tsx"], { query: "?raw", import: "default", eager: true });
const styles = import.meta.glob<string>("./styles/*.css", { query: "?raw", import: "default", eager: true });

const PRINTED_KEY = /\b(?:Ctrl|Cmd|Alt|Shift|Control|Meta)\s?\+|[⌘⌥⇧⌃]|\bEsc\b|\bF(?:1|6)\b/;

describe("no printed keys", () => {
  it("recognises a printed key", () => {
    for (const text of ["Ctrl+O", "Press Esc to close", "Cmd + ,", "⌘N", "F6 moves on", "Shift+F6"]) {
      expect(PRINTED_KEY.test(text), text).toBe(true);
    }
    for (const text of ["Open a file", "Escape hatch", "MP4 and F4V", "Shift the rows"]) {
      expect(PRINTED_KEY.test(text), text).toBe(false);
    }
  });

  it("prints no shortcut in any translated string", () => {
    const keys = Object.keys(en) as TKey[];
    expect(keys.length).toBeGreaterThan(500);
    for (const lang of Object.keys(MESSAGES) as Lang[]) {
      for (const key of keys) expect(PRINTED_KEY.test(MESSAGES[lang][key]), `${lang}.${key}`).toBe(false);
    }
  });

  it("renders no kbd element and styles none", () => {
    for (const [path, source] of Object.entries(sources)) expect(source, path).not.toMatch(/<kbd\b/);
    for (const [path, source] of Object.entries(styles)) expect(source, path).not.toMatch(/\bkbd\b/);
  });
});
