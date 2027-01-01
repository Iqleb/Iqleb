import { describe, expect, it } from "vitest";
import { MESSAGES } from "./i18n";
import { reasonKey } from "./messages";
import { CODES } from "./testing/locales";

const sources = import.meta.glob<string>(
  ["./**/*.{ts,tsx}", "!./**/*.test.{ts,tsx}", "!./**/*.generated.ts", "!./testing/**", "!./tests/**", "!./locales/**"],
  { query: "?raw", import: "default", eager: true },
);
const locales = import.meta.glob<string>(["./locales/**/*.json", "!./locales/*/checks.json", "!./locales/*/meta.json"], { query: "?raw", import: "default", eager: true });
const engine = import.meta.glob<string>(["../core/src/rich_content/reasons/*.rs", "../core/src/subtitle/*.rs", "../core-formats/src/subtitle.rs"], {
  query: "?raw",
  import: "default",
  eager: true,
});

const codes = Object.values(engine).flatMap((source) => [...source.matchAll(/"([a-z0-9-]+)"/g)].map(([, code]) => reasonKey(code).slice("reason".length)));
const NOUNS = ["Rows", "Pages", "Duration"];
const COMPOSED: Record<string, string[]> = {
  reason: codes,
  reasonTitle: codes,
  captionConstruct: codes,
  captionTiming: codes,
  proof: NOUNS,
  summaryWord: NOUNS,
};
const READ = /(?<!\bid: )["'`](\w+)["'`]|\bmessages\.(\w+)/g;

function unusedKeys(files: Record<string, string>, keys: string[]): string[] {
  const code = Object.values(files).join("\n");
  const read = new Set([...code.matchAll(READ)].map((match) => match[1] ?? match[2]));
  for (const [prefix, ends] of Object.entries(COMPOSED)) {
    if (new RegExp(`["'\`]${prefix}(?:["'\`]|\\$\\{)`).test(code)) for (const end of ends) read.add(prefix + end);
  }
  return keys.filter((key) => !read.has(key));
}

const keptIn = (key: string) => Object.keys(locales).filter((path) => new RegExp(`^ +"${key}": `, "m").test(locales[path]));

describe("unused strings", () => {
  it("reads every string key in some module", () => {
    const unused = unusedKeys(sources, Object.keys(MESSAGES.en)).map((key) => `${key}: ${keptIn(key).join(", ")}`);
    expect(unused, "delete each key from the locale files named beside it, or read it; a key put together at run time needs its prefix and ends in COMPOSED").toEqual([]);
  });

  it("names the file of every language that holds a key", () => {
    expect(keptIn("helpConvertBody").map((path) => path.split("/")[2]).sort()).toEqual([...CODES].sort());
  });

  it("names a key that nothing reads, one that is only an id and one that no engine code completes", () => {
    const code = 't("one"); t(on ? "two" : "three"); messages.four; reveal({ id: "five" }); `reason${id}`; "reasonTitle";';
    const keys = ["one", "two", "three", "four", "five", "six", "reasonDocxListFlattened", "reasonTitleDocxListFlattened", "reasonSix", "proofRows"];
    expect(unusedKeys({ "./a.tsx": code }, keys)).toEqual(["five", "six", "reasonSix", "proofRows"]);
  });
});
