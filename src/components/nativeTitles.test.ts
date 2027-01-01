import ts from "typescript";
import { expect, it } from "vitest";

const sources = import.meta.glob<string>(["./**/*.tsx", "!./**/*.test.tsx"], { query: "?raw", import: "default", eager: true });

function titled(path: string, text: string): string[] {
  const found: string[] = [];
  const visit = (node: ts.Node) => {
    if (ts.isJsxOpeningLikeElement(node) && /^[a-z]/.test(node.tagName.getText())) {
      if (node.attributes.properties.some((attribute) => ts.isJsxAttribute(attribute) && attribute.name.getText() === "title")) {
        found.push(`${path} <${node.tagName.getText()}>`);
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(ts.createSourceFile(path, text, ts.ScriptTarget.Latest, true));
  return found;
}

it("tells a native title from the title of a component", () => {
  expect(titled("a.tsx", 'const a = <Face title="x"><p title="y">z</p><input title={w} /></Face>;')).toEqual(["a.tsx <p>", "a.tsx <input>"]);
});

it("puts no native title on an element, because the keyboard cannot reach it", () => {
  const all = Object.entries(sources);
  expect(all.length).toBeGreaterThan(80);
  expect(all.flatMap(([path, text]) => titled(path, text))).toEqual([]);
});
