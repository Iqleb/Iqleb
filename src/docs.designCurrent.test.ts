import { describe, expect, it } from "vitest";
import index from "./styles/index.css?raw";

const pages = import.meta.glob<string>(["../DESIGN.md", "../docs/design/**/*.md"], { query: "?raw", import: "default", eager: true });
const styles = import.meta.glob<string>("./styles/*.css", { query: "?raw", import: "default", eager: true });
const components = import.meta.glob<string>(["./**/*.tsx", "!./**/*.test.tsx"], { query: "?raw", import: "default", eager: true });
const others = Object.keys(import.meta.glob("./**/*")).map((file) => file.replace(/^\.\//, "src/"));
const files = [...others, "src/docs.designCurrent.test.ts"];
const [{ SHOT_STATES, statesIn }] = Object.values(
  import.meta.glob<{ SHOT_STATES: string[]; statesIn: (cell: string) => string[] }>("../scripts/gui-smoke-shots.mjs", { eager: true }),
);

const DESIGN = "../DESIGN.md";
const LEFT_OUT = "../docs/design/canvas-items-left-out.md";
const SCREENS = "../docs/design/layout-and-screens/workspace-stage-and-screens.md";
const GONE = /BatchPanel|HelpDialog|AboutDialog|settings gear|sticky dock|details\.advanced|queue-meter/gi;
const EXTENSION = /^`\w*\.(?:dat|deb|docx|fwf|icns|ods|rpm|tsx?|txt|xls[bx]?)`$/;
const TAG = "(?:aside|button|details|dialog|div|dl|footer|h[1-6]|header|li|main|p|section|span|svg|table|td|th|tr|ul)";

const escaped = (text: string) => text.replace(/[.+?^${}()|[\]\\]/g, "\\$&");
const glob = (path: string) => escaped(path).split("**").map((part) => part.replace(/\*|<[\w-]+>/g, "[^/]*")).join(".*");
const pathExists = (path: string) => files.some((file) => new RegExp(`^${glob(path)}(?:/|$)`).test(file));
const classNames = [...(Object.values(styles).join("\n").match(/\.[a-z][\w-]*/g) ?? []), ...(Object.values(components).join("\n").match(/className=(?:"[^"]*"|\{[^\n]*)/g) ?? [])].join("\n");
const classExists = (name: string) => new RegExp(`(?<![\\w-])${name.endsWith("*") ? name.slice(0, -1) : `${name}(?![\\w-])`}`).test(classNames);

const pathsIn = (text: string) => text.match(/(?<![\w/.-])src\/[\w./*<>-]*[\w*>]/g) ?? [];
const selectorsIn = (text: string) => (text.match(new RegExp(`\`${TAG}?\\.[a-z][^\`]*\``, "g")) ?? []).filter((span) => !EXTENSION.test(span));
const classesIn = (text: string) => selectorsIn(text).flatMap((span) => span.replace(/\[[^\]]*\]/g, "").match(/\.[a-z][\w-]*\*?/g) ?? []).map((name) => name.slice(1));

const found = (find: (text: string) => string[], wrong: (item: string) => boolean = () => true) =>
  Object.entries(pages).flatMap(([page, text]) => [...new Set(find(text))].filter(wrong).map((item) => `${page}: ${item}`));

describe("the design docs", () => {
  it("name no path under src that is gone", () => {
    expect(found(pathsIn, (path) => !pathExists(path))).toEqual([]);
  });

  it("name no class that neither a stylesheet nor a component has", () => {
    expect(found(classesIn, (name) => !classExists(name))).toEqual([]);
  });

  it("name what the new design replaced only where it was left out", () => {
    expect(found((text) => text.match(GONE) ?? []).filter((line) => !line.startsWith(LEFT_OUT))).toEqual([]);
  });

  it("describe every stylesheet and list them in cascade order", () => {
    const order = [...index.matchAll(/@import "\.\/([\w-]+)\.css"/g)].map(([, name]) => name);
    expect(/`@import` lines: ([^|]+) \|/.exec(pages[DESIGN])?.[1].split(", ")).toEqual(order);
    expect(order.filter((name) => !pages[DESIGN].includes(`| \`src/styles/${name}.css\` |`))).toEqual([]);
  });

  it("list the screens gui-smoke captures, in the order it captures them", () => {
    const table = pages[SCREENS].slice(pages[SCREENS].indexOf("\n## 8. Screens"));
    const rows = [...table.matchAll(/^\| (`[^|]+) \|/gm)].map(([, cell]) => statesIn(cell));
    expect(rows.flat().sort()).toEqual([...SHOT_STATES].sort());
    const first = rows.map((row) => Math.min(...row.map((state) => SHOT_STATES.indexOf(state))));
    expect(first).toEqual([...first].sort((a, b) => a - b));
  });
});
