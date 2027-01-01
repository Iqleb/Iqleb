import { describe, expect, it } from "vitest";

const css = import.meta.glob<string>("./*.css", { query: "?raw", import: "default", eager: true });
const tsx = import.meta.glob<string>(["../**/*.tsx", "!../**/*.test.tsx"], {
  query: "?raw",
  import: "default",
  eager: true,
});
const modules = import.meta.glob<string>(["../**/*.{ts,tsx}", "!../**/*.test.{ts,tsx}", "!../testing/**", "!../tests/**"], {
  query: "?raw",
  import: "default",
  eager: true,
});
const assets = new Set(Object.keys(import.meta.glob("../assets/**/*")));

const TOKEN_FILES = new Set(["./brand-tokens.css", "./tokens.css"]);
const IMPORT_ORDER = [
  "brand-tokens",
  "tokens",
  "fonts",
  "base",
  "icons",
  "controls",
  "feedback",
  "frame",
  "shell",
  "stage",
  "sessions",
  "endpanel",
  "inspect",
  "bar",
  "calm",
  "glow",
  "panels",
  "preview",
  "plan",
  "fanout",
  "terminal",
  "menu",
  "motion",
];
const COLOR_LITERAL = /#[0-9a-fA-F]{3,8}\b|\brgba?\(|\bhsla?\(/;
const PHYSICAL =
  /(?:^|[\s;{])(?:(?:margin|padding|border|inset|scroll-margin|scroll-padding)-(?:left|right|top|bottom)|border-(?:top|bottom)-(?:left|right)-radius|left|right|top|bottom)\s*:|(?:text-align|float|clear)\s*:\s*(?:left|right)\b/m;
const ALLOWED_CSS: Record<string, string[]> = { "./glow.css": ["blur("] };
const FORBIDDEN_CSS = ["text-transform", "backdrop-filter", "blur(", "-glow", "data:", "http:", "https:", "@import url("];

const LEGACY_COLOR_TOKENS: Record<string, string> = {
  canvas: "preview",
  raised: "menu",
  "fill-hover": "preview",
  "fill-selected": "controls",
  border: "preview",
  "border-strong": "preview",
  "border-control": "controls",
  text: "preview",
  "text-secondary": "preview",
  "text-tertiary": "preview",
  "text-accent": "plan",
  "focus-ring": "preview",
  "action-bg": "controls",
  "action-bg-hover": "controls",
  "action-bg-pressed": "controls",
  "action-text": "controls",
  "progress-fill": "feedback",
  "warning-text": "preview",
  "danger-text": "plan",
  "danger-surface": "feedback",
  "danger-border": "feedback",
  "tooltip-bg": "menu",
  "tooltip-fg": "menu",
  "selection-bg": "base",
  "shadow-raised": "menu",
};
const CLASS_NAME = /\bclassName\s*=\s*("[^"]*"|\{(?:[^{}]|\{[^{}]*\})*\})/g;
const CLASS_TEXT = /"([^"]*)"|[`}]([^`$]*)(?:`|\$\{)/g;
const NAMED_VALUE = /\{(\w+)[[}]/g;
const BUILT_AT_RUN_TIME = ["winbtn--close", "reading__h--1", "reading__h--2", "reading__h--3"];

const cssEntries = Object.entries(css);
const componentCss = cssEntries.filter(([path]) => !TOKEN_FILES.has(path));

function block(source: string, selector: string) {
  const start = source.indexOf(`${selector} {`);
  if (start < 0) return "";
  let depth = 0;
  for (let i = source.indexOf("{", start); i < source.length; i++) {
    if (source[i] === "{") depth++;
    if (source[i] === "}" && --depth === 0) return source.slice(source.indexOf("{", start) + 1, i);
  }
  return "";
}

const normalise = (s: string) => s.replace(/\s+/g, " ").trim();

function classValues(source: string): string[] {
  const values = [...source.matchAll(CLASS_NAME)].map(([, value]) => value);
  const names = values.flatMap((value) => [...value.matchAll(NAMED_VALUE)].map(([, name]) => name));
  return [...values, ...names.map((name) => new RegExp(`\\bconst ${name}\\b[^=;]*=([^;]*);`).exec(source)?.[1] ?? "")];
}

function unusedClasses(styles: Record<string, string>, files: Record<string, string>): string[] {
  const drawn = new Set(
    Object.values(files)
      .flatMap(classValues)
      .flatMap((value) => [...value.matchAll(CLASS_TEXT)])
      .flatMap(([, text, piece]) => (text ?? piece).split(/\s+/)),
  );
  const built = (name: string) => BUILT_AT_RUN_TIME.includes(name) && drawn.has(name.replace(/[^-]+$/, ""));
  return Object.entries(styles).flatMap(([path, source]) => {
    const selectors = [...source.replace(/"[^"]*"/g, "").matchAll(/([^{}]+)\{/g)].map((match) => match[1].trim()).filter((selector) => !selector.startsWith("@"));
    const names = new Set(selectors.flatMap((selector) => [...selector.matchAll(/\.([a-z][\w-]*)/g)]).map((match) => match[1]));
    return [...names].filter((name) => !name.startsWith("icon--") && !drawn.has(name) && !built(name)).map((name) => `${path}: .${name}`);
  });
}

function strayAliases(users: Record<string, string>, styles: Record<string, string>): string[] {
  const uses = (path: string, name: string) => styles[path]?.includes(`var(--${name})`);
  return Object.entries(users)
    .filter(([name, user]) => !uses(`./${user}.css`, name))
    .map(([name, user]) => `--${name}: not in ./${user}.css, used in ${Object.keys(styles).filter((path) => uses(path, name)).join(", ") || "no stylesheet"}`);
}

describe("design system guards", () => {
  it("loads every stylesheet as text", () => {
    expect(Object.keys(css).sort()).toEqual([...IMPORT_ORDER, "index"].map((name) => `./${name}.css`).sort());
    for (const [path, source] of cssEntries) expect(source.length, path).toBeGreaterThan(40);
  });

  it("imports the stylesheets in cascade order and nothing else", () => {
    expect(css["./index.css"].trim().split(/\r?\n/)).toEqual(IMPORT_ORDER.map((name) => `@import "./${name}.css";`));
  });

  it("keeps color literals inside the token files", () => {
    for (const [path, source] of componentCss) expect(source, path).not.toMatch(COLOR_LITERAL);
    for (const [path, source] of Object.entries(tsx)) expect(source, path).not.toMatch(COLOR_LITERAL);
  });

  it("keeps brand tokens behind the semantic layer", () => {
    for (const [path, source] of componentCss) expect(source, path).not.toContain("var(--iq-");
  });

  it("uses logical properties only", () => {
    for (const [path, source] of cssEntries) expect(source, path).not.toMatch(PHYSICAL);
  });

  it("avoids CSP-blocked, decorative and innerText-changing CSS", () => {
    for (const [path, source] of cssEntries) {
      for (const word of FORBIDDEN_CSS.filter((word) => !ALLOWED_CSS[path]?.includes(word))) expect(source, `${path} contains ${word}`).not.toContain(word);
      expect(source, path).not.toContain("/*");
    }
    for (const [path, source] of Object.entries(tsx)) {
      expect(source, path).not.toContain("<style");
      expect(source, path).not.toContain("dangerouslySetInnerHTML");
    }
  });

  it("points every url() at a bundled asset", () => {
    const urls = cssEntries.flatMap(([, source]) => [...source.matchAll(/url\(\s*["']?([^"')]+)["']?\s*\)/g)].map((m) => m[1]));
    expect(urls.length).toBeGreaterThanOrEqual(60);
    for (const url of urls) expect(assets, url).toContain(url);
  });

  it("references only declared custom properties", () => {
    const declared = new Set(cssEntries.flatMap(([, source]) => [...source.matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1])));
    for (const [path, source] of cssEntries) {
      for (const [, name] of source.matchAll(/var\(\s*(--[\w-]+)\s*\)/g)) expect(declared, `${path} uses ${name}`).toContain(name);
    }
  });

  it("reads every custom property that tokens.css declares", () => {
    const code = [...Object.values(css), ...Object.values(tsx)].join("\n");
    const read = new Set([...code.matchAll(/var\((--[\w-]+)/g)].map(([, name]) => name));
    const unread = [...css["./tokens.css"].matchAll(/^\s+(--[\w-]+):/gm)].map(([, name]) => name).filter((name) => !read.has(name));
    expect(unread, "delete it, or read it with var()").toEqual([]);
  });

  it("declares identical dark values for the attribute and the media query", () => {
    for (const path of TOKEN_FILES) {
      const attribute = normalise(block(css[path], '[data-theme="dark"]'));
      expect(attribute.length, path).toBeGreaterThan(100);
      expect(normalise(block(css[path], ':root:not([data-theme="light"])')), path).toBe(attribute);
    }
  });

  it("declares every dark colour role in the light theme too", () => {
    const names = (selector: string) => [...block(css["./tokens.css"], selector).matchAll(/(--[\w-]+)\s*:/g)].map((m) => m[1]);
    const lightNames = new Set(names(":root"));
    expect(names('[data-theme="dark"]').filter((name) => name.startsWith("--v8-")).length).toBeGreaterThan(40);
    for (const name of names('[data-theme="dark"]')) expect(lightNames, name).toContain(name);
  });

  it("keeps the earlier colour names as aliases of the canvas roles", () => {
    const root = block(css["./tokens.css"], ":root");
    for (const name of Object.keys(LEGACY_COLOR_TOKENS)) expect(root, name).toMatch(new RegExp(`\\n  --${name}: [^;#]*var\\(--v8-[a-z0-9-]+\\)[^;#]*;`));
    for (const selector of ['[data-theme="dark"]', ':root:lang(ar)']) {
      for (const name of Object.keys(LEGACY_COLOR_TOKENS)) expect(block(css["./tokens.css"], selector), name).not.toContain(`--${name}:`);
    }
  });

  it("names a stylesheet that uses each earlier colour name", () => {
    expect(strayAliases(LEGACY_COLOR_TOKENS, css), "name a stylesheet that uses it in LEGACY_COLOR_TOKENS; when none does, delete the alias there and in src/styles/tokens.css").toEqual([]);
  });

  it("reports an alias whose named stylesheet does not use it, with the ones that do", () => {
    const styles = { "./base.css": "a { color: var(--text); background: var(--canvas); }", "./menu.css": "" };
    expect(strayAliases({ text: "base", canvas: "menu", scrim: "menu" }, styles)).toEqual([
      "--canvas: not in ./menu.css, used in ./base.css",
      "--scrim: not in ./menu.css, used in no stylesheet",
    ]);
  });

  it("draws every class that a stylesheet names", () => {
    expect(unusedClasses(css, modules), "delete the rule in src/styles, or draw the class; a class put together at run time belongs in BUILT_AT_RUN_TIME").toEqual([]);
  });

  it("reports a class that no component draws, also under a media query, in :not() and once its builder is gone, and finds one in a named table", () => {
    const component = { "../a.tsx": 'const TONE = { on: "eight" }; <p className={TONE[kind]} /><i className="one" /><b className={on ? "two" : `three winbtn--${name} four`} />; const five = "five";' };
    const styles = { "./a.css": '.one > .two, .eight, .three:not(.five) { content: ".six"; }\n@media (width < 1.5em) { .four .seven::before { inset: 0; } }\n.winbtn--close, .reading__h--1 { inset: 0; }' };
    expect(unusedClasses(styles, component)).toEqual(["./a.css: .five", "./a.css: .seven", "./a.css: .reading__h--1"]);
  });

  it("keeps type on the 12, 13, 15, 20 scale with weights 400, 500 and 600", () => {
    const types = [...css["./tokens.css"].matchAll(/--type-[a-z]+: (\d+) ([\d.]+)px\//g)];
    expect(types.length).toBeGreaterThanOrEqual(13);
    for (const [, weight, size] of types) {
      expect(["400", "500", "600"]).toContain(weight);
      expect(["12", "13", "15", "20"]).toContain(size);
    }
  });

  it("takes every font from a type token, so Arabic text gets its taller lines", () => {
    const own = componentCss.flatMap(([path, source]) => [...source.matchAll(/\bfont:\s*([^;]+);/g)].map(([, value]) => [path, value]));
    expect(own.filter(([, value]) => !/^(var\(--type-[a-z]+\)|inherit)$/.test(value))).toEqual([["./terminal.css", "12px/1.7 var(--v8-mono)"]]);
  });

  it("keeps radii on the 4, 8, 12 scale", () => {
    const root = block(css["./tokens.css"], ":root");
    expect(normalise(root)).toContain("--radius-control: var(--iq-r-xs); --radius-layer: var(--iq-r-sm); --radius-island: var(--iq-r-md);");
    const brand = block(css["./brand-tokens.css"], ":root");
    expect(normalise(brand)).toContain("--iq-r-xs: 4px; --iq-r-sm: 8px; --iq-r-md: 12px;");
    for (const [path, source] of componentCss) expect(source, path).not.toMatch(/border-radius:\s*\d+px/);
  });

  it("gives every masked icon a forced-colors fallback", () => {
    for (const [path, source] of cssEntries) {
      if (source.includes("mask")) expect(source, path).toContain("@media (forced-colors: active)");
    }
  });
});
