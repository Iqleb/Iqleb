import ts from "typescript";
import { describe, expect, it } from "vitest";
import { MESSAGES, pluralForms, type TKey } from "./i18n";
import { KEYMAP, type ActionId } from "./keymap";

const [page = ""] = Object.values(
  import.meta.glob<string>("../docs/design/accessibility-table.md", { query: "?raw", import: "default", eager: true }),
);
const components = import.meta.glob<string>(["./**/*.tsx", "!./**/*.test.tsx", "!./testing/**"], { query: "?raw", import: "default", eager: true });
const DRAWN_NOWHERE = ["showAllNotices", "audioQuality"];
const COLUMNS = ["Screen", "Control", "Role", "Accessible name", "Keyboard", "Focus after use", "Announcement", "Minimum size (px)"];

const cells = (line: string) => line.slice(1, line.lastIndexOf("|")).split("|").map((cell) => cell.trim());
const lines = page.split(/\r?\n/).filter((line) => line.startsWith("|")).map(cells);
const tableUnder = (head: string[]) => {
  const at = lines.findIndex((line) => line.join() === head.join());
  if (at < 0) return [];
  const rest = lines.slice(at + 2);
  const end = rest.findIndex((line) => line.length !== head.length);
  return end < 0 ? rest : rest.slice(0, end);
};
const screens = tableUnder(["Screen", "Element"]);
const rows = tableUnder(COLUMNS);
const row = (line: string[]) => `${line[0]}: ${line[1]}`;

const keysIn = (node: ts.Node): string[] =>
  ts.isCallExpression(node) && node.expression.getText() === "t"
    ? [...node.arguments[0].getText().matchAll(/"(\w+)"/g)].map(([, key]) => key).filter((key) => key !== "setByYou" && Object.hasOwn(MESSAGES.en, key))
    : node.getText().startsWith('<span aria-hidden="true">') ? [] : node.getChildren().flatMap(keysIn);

function controlNames(source: string): string[] {
  const names: string[] = [];
  const visit = (node: ts.Node, label: readonly ts.Node[]) => {
    if (ts.isJsxElement(node) || ts.isJsxSelfClosingElement(node)) {
      const head = ts.isJsxElement(node) ? node.openingElement : node;
      const tag = head.tagName.getText();
      const spoken = head.attributes.properties.filter((attribute) => attribute.name?.getText() === (tag === "SettingSelect" ? "label" : "aria-label"));
      const words = ts.isJsxElement(node) ? node.children : [];
      if (tag === "label") label = words.filter((part) => part.getText().startsWith("<span")).slice(0, 1);
      if (["button", "input", "select", "textarea", "SettingSelect"].includes(tag)) names.push(...(spoken.length ? spoken : tag === "button" ? words : label).flatMap(keysIn));
    }
    ts.forEachChild(node, (child) => visit(child, label));
  };
  visit(ts.createSourceFile("a.tsx", source, ts.ScriptTarget.Latest, true), []);
  return names;
}

describe("the accessibility table", () => {
  it("fills all eight columns of every row, on a screen it has named", () => {
    expect(rows.length).toBeGreaterThan(100);
    for (const line of rows) {
      expect(line.every((cell) => cell !== ""), row(line)).toBe(true);
      expect(screens.map(([name]) => name), row(line)).toContain(line[0]);
    }
  });

  it("quotes each accessible name and announcement as the English interface says it, with its locale key", () => {
    const quoted = rows.flatMap((line) =>
      [...`${line[3]} ${line[6]}`.matchAll(/((?:"[^"]+"(?:, )?)+) \((?:`(\w+)`(, in parts)?|from the file|in parts)\)/g)].map(([, names, key, parts]) => ({
        at: row(line),
        names: [...names.matchAll(/"([^"]+)"/g)].map((name) => name[1]),
        key,
        parts,
      })),
    );
    expect(quoted.length).toBeGreaterThan(100);
    for (const { at, names, key, parts } of quoted) {
      if (key === undefined) continue;
      expect(Object.hasOwn(MESSAGES.en, key), `${at} names the key ${key}`).toBe(true);
      const text = MESSAGES.en[key as TKey];
      const words = [...new Set(pluralForms(text)?.values() ?? [text])];
      expect(names, `${at}, ${key}`).toEqual(parts ? words.map((part) => `${part} {name}`) : words);
    }
  });

  it("has a row for every button, field and list that a component names", () => {
    const named = new Set(rows.flatMap((line) => [...line[3].matchAll(/`(\w+)`/g)].map(([, key]) => key)));
    const controls = Object.entries(components).flatMap(([path, source]) => controlNames(source).map((key) => `${path} ${key}`));
    expect(controls.length).toBeGreaterThan(80);
    expect(controls.filter((control) => ![...named, ...DRAWN_NOWHERE].includes(control.split(" ")[1]))).toEqual([]);
  });

  it("finds the name of a control in its label, its text or its label element, and in nothing else", () => {
    const source = `const a = <><p>{t("sheet")}</p><button aria-label={on ? t("open") : t("close")}>{t("copied")}</button>
      <button>{t(said === "ready" ? "cancel" : "cancelling")}<span aria-hidden="true">{t("table")}</span></button>
      <label><span>{t("theme")}</span><select><option>{t("sheet")}</option></select><span>{t("table")}</span></label></>;`;
    expect(controlNames(source)).toEqual(["open", "close", "cancel", "cancelling", "theme"]);
  });

  it("gives every shortcut of the keymap a row, with its default chord", () => {
    const chords = rows.flatMap((line) =>
      [...line[4].replaceAll("&#96;", "`").matchAll(/(\S+) \(`(\w+)`\)/g)].map(([, chord, action]) => ({ at: row(line), chord, action })),
    );
    for (const { at, chord, action } of chords) expect(KEYMAP[action as ActionId], `${at}, ${action}`).toBe(chord);
    expect([...new Set(chords.map(({ action }) => action))].sort()).toEqual(Object.keys(KEYMAP).sort());
  });
});
