import { describe, expect, it } from "vitest";
import brandTokens from "./brand-tokens.css?raw";
import calm from "./calm.css?raw";
import endpanel from "./endpanel.css?raw";
import frame from "./frame.css?raw";
import inspect from "./inspect.css?raw";
import menu from "./menu.css?raw";
import plan from "./plan.css?raw";
import terminal from "./terminal.css?raw";
import tokens from "./tokens.css?raw";

const TEXT = 4.5;
const MORE_TEXT = 7;
const NON_TEXT = 3;
const SEPARATES = 1.2;
const PAINT = /^--v8-(sans|mono|gl-|fl-)|-shadow$/;

type Theme = Record<string, string>;
type Rgba = [number, number, number, number];
type Pair = [string, string, number];

const on = (fgs: string[], bgs: string[], min: number) => fgs.flatMap((fg) => bgs.map((bg): Pair => [fg, bg, min]));

const PAIRS: Pair[] = [
  ...on(
    ["v8-tx"],
    [
      "v8-frame",
      "v8-win",
      "v8-up2",
      "v8-fill/v8-win",
      "v8-hover/v8-win",
      "v8-sel/v8-win",
      "v8-press/v8-win",
      "v8-hover/v8-up2",
      "v8-sel/v8-up2",
      "v8-hover/v8-frame",
      "v8-sel/v8-frame",
      "v8-text-sel/v8-win",
      "v8-warn-bg/v8-win",
      "v8-err-bg/v8-win",
    ],
    TEXT,
  ),
  ...on(["v8-cell"], ["v8-win", "v8-hover/v8-win", "v8-sel/v8-win", "v8-sel/v8-up2", "v8-fill/v8-hover/v8-win", "v8-fill/v8-sel/v8-win"], TEXT),
  ...on(
    ["v8-mut"],
    ["v8-frame", "v8-win", "v8-up2", "v8-fill/v8-win", "v8-hover/v8-win", "v8-hover/v8-up2", "v8-err-bg/v8-win"],
    TEXT,
  ),
  ...on(["v8-faint"], ["v8-win"], TEXT),
  ...on(["v8-ok", "v8-warn", "v8-err"], ["v8-win", "v8-up2", "v8-hover/v8-win"], TEXT),
  ...on(["v8-warn"], ["v8-warn-bg/v8-win", "v8-warn-bg/v8-sel/v8-win"], TEXT),
  ["v8-err", "v8-err-bg/v8-win", TEXT],
  ...on(["v8-on-pri"], ["v8-pri", "v8-pri-hover"], TEXT),
  ["v8-tip-tx", "v8-tip", TEXT],
  ["v8-on-close", "v8-close", TEXT],
  ...on(["v8-t-tx", "v8-t-mut"], ["v8-t-bg", "v8-t-hover/v8-t-bg"], TEXT),
  ...on(["v8-t-dim", "v8-t-warn", "v8-t-err"], ["v8-t-bg"], TEXT),
  ...on(["v8-icon-dim", "v8-warn-mark", "v8-sw-on"], ["v8-win"], NON_TEXT),
  ...on(["v8-warn-mark"], ["v8-frame", "v8-warn-bg/v8-win", "v8-warn-bg/v8-sel/v8-win"], NON_TEXT),
  ...on(["v8-ctl"], ["v8-win", "v8-up2"], NON_TEXT),
  ["v8-ctl-f", "v8-frame", NON_TEXT],
  ...on(["v8-focus"], ["v8-frame", "v8-win", "v8-up2", "v8-hover/v8-win", "v8-sel/v8-win", "v8-err-bg/v8-win"], NON_TEXT),
  ...on(["v8-ok"], ["v8-track/v8-win", "v8-line/v8-win"], NON_TEXT),
  ["v8-t-link-line", "v8-t-bg", NON_TEXT],
  ...on(["v8-line", "v8-btn-edge"], ["v8-win", "v8-up2"], SEPARATES),
  ["v8-t-line", "v8-t-bg", SEPARATES],
  ["v8-up2", "v8-scrim/v8-win", SEPARATES],
  ...on(["text", "text-secondary", "text-tertiary", "text-accent"], ["canvas", "raised", "fill-hover/canvas", "fill-hover/raised"], TEXT),
  ["text", "fill-selected/canvas", TEXT],
  ["text", "selection-bg/canvas", TEXT],
  ...on(["text", "text-secondary", "danger-text"], ["danger-surface/canvas"], TEXT),
  ...on(["action-text"], ["action-bg", "action-bg-hover", "action-bg-pressed"], TEXT),
  ...on(["warning-text", "danger-text"], ["canvas", "raised", "fill-hover/canvas"], TEXT),
  ...on(["tooltip-fg"], ["tooltip-bg"], TEXT),
  ...on(["border-control"], ["canvas", "raised"], NON_TEXT),
  ...on(["focus-ring"], ["canvas", "raised", "fill-hover/canvas", "fill-selected/canvas", "danger-surface/canvas"], NON_TEXT),
  ...on(["progress-fill"], ["border/canvas", "canvas"], NON_TEXT),
];

const MUST_FAIL: [Theme, Pair][] = [
  [{ "--ink": "#767676", "--veil": "rgba(0, 0, 0, 0.5)", "--paper": "#FFFFFF" }, ["ink", "veil/paper", TEXT]],
  [{ "--ink": "#A6A6A6", "--paper": "#808080" }, ["ink", "paper", NON_TEXT]],
];

function declarations(source: string, selector: string): Theme {
  const start = source.search(new RegExp(`(^|\\n)${selector.replace(/[[\]()"]/g, "\\$&")} \\{`));
  if (start < 0) return {};
  const body = source.slice(source.indexOf("{", start) + 1, source.indexOf("}", start));
  return Object.fromEntries([...body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
}

const light = { ...declarations(brandTokens, ":root"), ...declarations(tokens, ":root") };
const dark = {
  ...light,
  ...declarations(brandTokens, '[data-theme="dark"]'),
  ...declarations(tokens, '[data-theme="dark"]'),
};
const THEMES = { light, dark } as const;
const MORE = declarations(tokens.slice(tokens.indexOf("@media (prefers-contrast: more)")).replace(/^ {2}/gm, ""), ":root:root");

function resolve(theme: Theme, name: string): string {
  const value = theme[name];
  if (value === undefined) throw new Error(`${name} is not declared`);
  const ref = /^var\((--[\w-]+)\)$/.exec(value);
  return ref ? resolve(theme, ref[1]) : value;
}

function parse(value: string): Rgba {
  const hex = /^#([0-9A-Fa-f]{6})$/.exec(value);
  if (hex) return [0, 2, 4].map((i) => parseInt(hex[1].slice(i, i + 2), 16)).concat(1) as Rgba;
  const rgba = /^rgba\((\d+), (\d+), (\d+), ([\d.]+)\)$/.exec(value);
  if (!rgba) throw new Error(`${value} is neither #RRGGBB nor rgba(r, g, b, a)`);
  return rgba.slice(1).map(Number) as Rgba;
}

function over([r, g, b, a]: Rgba, base: Rgba): Rgba {
  if (base[3] !== 1) throw new Error("the lowest layer must be opaque");
  return [r * a + base[0] * (1 - a), g * a + base[1] * (1 - a), b * a + base[2] * (1 - a), 1];
}

function paint(theme: Theme, layers: string): Rgba {
  const [base, ...above] = layers.split("/").reverse();
  return above.reduce((under, name) => over(parse(resolve(theme, `--${name}`)), under), over(parse(resolve(theme, `--${base}`)), [0, 0, 0, 1]));
}

function luminance(color: Rgba) {
  const [r, g, b] = color.slice(0, 3).map((channel) => {
    const c = channel / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function ratio(theme: Theme, fg: string, bg: string) {
  const back = paint(theme, bg);
  const [hi, lo] = [luminance(over(parse(resolve(theme, `--${fg}`)), back)), luminance(back)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

describe("token contrast", () => {
  for (const [themeName, theme] of Object.entries(THEMES)) {
    for (const [fg, bg, min] of PAIRS) {
      it(`${themeName}: --${fg} on ${bg} reaches ${min}:1`, () => {
        expect(ratio(theme, fg, bg)).toBeGreaterThanOrEqual(min);
      });
    }

    it(`${themeName}: the terminal's focus ring reaches ${NON_TEXT}:1 on its surface and on a hovered link`, () => {
      const island = { ...theme, ...declarations(terminal, ".term") };
      for (const bg of ["v8-t-bg", "v8-t-hover/v8-t-bg"]) expect(ratio(island, "focus-ring", bg), bg).toBeGreaterThanOrEqual(NON_TEXT);
    });

    it(`${themeName}: muted and faint text reach ${MORE_TEXT}:1 on the islands when the system asks for more contrast`, () => {
      const more = { ...theme, ...MORE };
      expect(Object.keys(MORE).sort()).toEqual(["--v8-faint", "--v8-mut", "--v8-t-dim", "--v8-t-mut"]);
      for (const fg of ["v8-mut", "v8-faint"]) expect(ratio(more, fg, "v8-win"), fg).toBeGreaterThanOrEqual(MORE_TEXT);
      for (const fg of ["v8-t-mut", "v8-t-dim"]) expect(ratio(more, fg, "v8-t-bg"), fg).toBeGreaterThanOrEqual(MORE_TEXT);
    });

    it(`${themeName}: the width handle's line reaches ${NON_TEXT}:1 on the frame while it shows`, () => {
      const shown = /\.widthhandle\[data-dragging\]::after \{\s+opacity: ([\d.]+);/.exec(frame)![1];
      const line = parse(resolve(theme, "--v8-tx")).slice(0, 3).join(", ");
      expect(frame).toMatch(/\.widthhandle::after \{[^}]*background: var\(--v8-tx\);/);
      expect(ratio({ ...theme, "--line": `rgba(${line}, ${shown})` }, "line", "v8-frame")).toBeGreaterThanOrEqual(NON_TEXT);
    });
  }

  it("writes a key cap in the cell colour on a hovered or open row, where muted falls under 4.5:1 in dark", () => {
    expect(ratio(dark, "v8-mut", "v8-fill/v8-hover/v8-win")).toBeLessThan(TEXT);
    expect(endpanel).toMatch(
      /button:is\(\.keyrow, \.keyrow__chord\):is\(:hover, \[aria-expanded="true"\]\) \.keycap \{\s+color: var\(--v8-cell\);/,
    );
  });

  it("writes muted text in the cell colour on a selected fill, where muted falls under 4.5:1 in dark", () => {
    expect(ratio(dark, "v8-mut", "v8-sel/v8-win")).toBeLessThan(TEXT);
    const places: [string, string][] = [
      [calm, '.bar .planline[aria-expanded="true"]'],
      [calm, '.targetlist__list > li[aria-selected="true"] .targetlist__beta'],
      [menu, '.palette__option[aria-selected="true"] > .palette__hint'],
      [inspect, ".outline__row[aria-current] > :is(.outline__differ, .outline__note)"],
      [inspect, ".filestage :is(.reading__page, .reading__scanned, .reading__picture, blockquote)[data-outline-current]"],
      [inspect, ".filestage [data-outline-current] :is(small, figcaption, .data__row, .pdftables__rule)"],
      [plan, ".plan__bulk > :is(.ghost, .plan__none)"],
    ];
    for (const [css, selector] of places) {
      expect(css, selector).toContain(selector);
      expect(css.slice(css.indexOf(selector), css.indexOf("}", css.indexOf(selector))), selector).toContain("color: var(--v8-cell);");
    }
  });

  it("composites a translucent layer over its real background", () => {
    expect(paint({ "--veil": "rgba(255, 255, 255, 0.5)", "--paper": "#000000" }, "veil/paper").map(Math.round)).toEqual([128, 128, 128, 1]);
    expect(() => paint({ "--veil": "rgba(0, 0, 0, 0.5)" }, "veil")).not.toThrow();
    expect(() => over([0, 0, 0, 1], [0, 0, 0, 0.5])).toThrow();
    expect(() => parse("red")).toThrow();
  });

  it("rejects the fixtures that are too faint", () => {
    for (const [theme, [fg, bg, min]] of MUST_FAIL) expect(ratio(theme, fg, bg), `${fg} on ${bg}`).toBeLessThan(min);
    expect(ratio(MUST_FAIL[0][0], "ink", "paper")).toBeGreaterThanOrEqual(TEXT);
  });

  it("tests every colour role as a foreground or a background", () => {
    const declared = Object.entries(declarations(tokens, ":root"));
    expect(declared.length).toBeGreaterThan(100);
    const tested = new Set(PAIRS.flatMap(([fg, bg]) => [fg, ...bg.split("/")]).map((name) => `--${name}`));
    for (const [name] of declared) {
      if (name.startsWith("--v8-") && !PAINT.test(name)) expect(tested, name).toContain(name);
    }
    for (const name of ["text", "text-secondary", "text-tertiary", "text-accent", "action-text", "warning-text", "danger-text", "tooltip-fg", "border-control", "focus-ring", "progress-fill"]) {
      expect(tested, name).toContain(`--${name}`);
    }
  });
});
