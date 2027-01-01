import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { afterEach, beforeEach, test } from "node:test";
import { get, languages, missing, readLanguage, serialize, set } from "./locales.mjs";

let root;
const text = (file) => readFileSync(path.join(root, file), "utf8");

beforeEach(() => {
  root = mkdtempSync(path.join(tmpdir(), "locales-"));
  for (const [language, stage] of Object.entries({ ar: { open: "افتح", close: "أغلق" }, en: { open: "Open", close: "Close" } })) {
    mkdirSync(path.join(root, language, "reasons"), { recursive: true });
    writeFileSync(path.join(root, language, "meta.json"), "{}");
    writeFileSync(path.join(root, language, "checks.json"), "{}");
    writeFileSync(path.join(root, language, "stage.json"), serialize(stage));
    writeFileSync(path.join(root, language, "reasons/pdf.json"), serialize({ reasonPdf: `${language} {count}` }));
  }
});
afterEach(() => rmSync(root, { recursive: true, force: true }));

test("lists English first and only message files", () => {
  assert.deepEqual(languages(root), ["en", "ar"]);
  assert.deepEqual(Object.keys(readLanguage(root, "ar")), ["reasons/pdf", "stage"]);
});

test("get shows one key, or a prefix, in every language", () => {
  assert.deepEqual(get(root, "open"), [{ key: "open", file: "stage", texts: { en: "Open", ar: "افتح" } }]);
  assert.deepEqual(get(root, "reason*").map(({ key }) => key), ["reasonPdf"]);
  assert.deepEqual(get(root, "ope"), []);
});

test("set replaces one text and keeps the others", () => {
  assert.equal(set(root, "open", "ar", "\u2068{name}\u2069"), "stage");
  assert.equal(text("ar/stage.json"), '{\n  "open": "\\u2068{name}\\u2069",\n  "close": "أغلق"\n}\n');
});

test("set adds a key to English first and then in the English order", () => {
  assert.throws(() => set(root, "help", "ar", "مساعدة"), /English has no help/);
  assert.throws(() => set(root, "help", "en", "Help", "nowhere"), /no file nowhere/);
  assert.throws(() => set(root, "open", "xx", "x"), /no language xx/);
  set(root, "help", "en", "Help", "stage");
  assert.deepEqual(missing(root), [{ language: "ar", file: "stage", key: "help" }]);
  set(root, "help", "ar", "مساعدة");
  assert.deepEqual(missing(root), []);
});
