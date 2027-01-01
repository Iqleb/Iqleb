import ts from "typescript";
import { describe, expect, it } from "vitest";
import iconsCss from "./icons.css?raw";

const icons = import.meta.glob<string>("../assets/icons/*.svg", { query: "?raw", import: "default", eager: true });
const light = import.meta.glob<string>("../assets/light/*.svg", { query: "?raw", import: "default", eager: true });

const sources = import.meta.glob<string>(["../**/*.{ts,tsx}", "!../**/*.test.{ts,tsx}", "!../**/*.generated.ts", "!../testing/**", "!../tests/**"], {
  query: "?raw",
  import: "default",
  eager: true,
});

const CANVAS_BATCH =
  "settings layout-sidebar plus search help terminal-2 device-desktop file-import folder folder-open history adjustments arrow-right arrow-left chevron-down chevron-right x check file-upload adjustments-horizontal typography file keyboard refresh dots copy file-spreadsheet file-text presentation music movie badge-cc file-zip box photo file-off circle-x alert-triangle info-circle circle-check".split(
    " ",
  );
const COLUMN_TYPES = ["number-123", "decimal", "abc", "toggle-left", "calendar", "calendar-time", "binary", "braces"];
const WINDOW = ["window-minimize", "window-maximize", "window-restore", "window-close"];
const LARGE = ["file-import-lg"];
const DRAWN_BY_A_RULE: Record<string, string> = { "alert-circle": ".error::before", "loader-2": ".panel > .muted:only-child::before" };

const TABLER =
  /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="black" stroke-width="1\.5" stroke-linecap="round" stroke-linejoin="round">(<path d="[^"]+"\/>)+<\/svg>\n$/;
const GLYPH = /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" viewBox="0 0 10 10" width="10" height="10" fill="none" stroke="black" stroke-width="1"><path d="[^"]+"\/><\/svg>\n$/;

const names = Object.keys(icons).map((path) => path.slice("../assets/icons/".length, -".svg".length));

function maskFiles(css: string): Map<string, string> {
  const files = new Map<string, string>();
  for (const [, selectors, body] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const file = /mask-image: url\("\.\.\/assets\/icons\/([\w-]+)\.svg"\)/.exec(body)?.[1];
    if (file) for (const selector of selectors.split(",")) files.set(selector.trim(), file);
  }
  return files;
}

function usedIcons(files: Record<string, string>): Map<string, Set<string>> {
  const nodes: ts.Node[] = [];
  const visit = (node: ts.Node) => {
    nodes.push(node);
    ts.forEachChild(node, visit);
  };
  for (const [path, text] of Object.entries(files)) {
    if (/icon/i.test(text)) visit(ts.createSourceFile(path, text, ts.ScriptTarget.Latest, true));
  }
  const fileOf = (node: ts.Node) => node.getSourceFile().fileName;
  const nameOf = (node: ts.Node | undefined) => (node && (ts.isIdentifier(node) || ts.isStringLiteral(node)) ? node.text : undefined);
  const refuse = (node: ts.Node): never => {
    throw new Error(`cannot tell which icon this names: ${fileOf(node)}: ${node.getText()}`);
  };
  const bare = (node: ts.Expression): ts.Expression =>
    ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isSatisfiesExpression(node) || ts.isNonNullExpression(node) ? bare(node.expression) : node;
  const calls = nodes.filter(ts.isCallExpression);
  const variables = nodes.filter(ts.isVariableDeclaration);
  const givers = new Map<string, ts.Expression[]>();
  for (const node of nodes) {
    let value: ts.Expression | undefined;
    if (ts.isPropertyAssignment(node)) value = node.initializer;
    if (ts.isShorthandPropertyAssignment(node)) value = node.name;
    if (ts.isJsxAttribute(node)) value = node.initializer && ts.isJsxExpression(node.initializer) ? node.initializer.expression : (node.initializer as ts.StringLiteral);
    const name = value && nameOf((node as ts.PropertyAssignment).name);
    if (value && name) givers.set(name, [...(givers.get(name) ?? []), value]);
  }
  const visiting = new Set<ts.Node>();

  const fromProperty = (name: string, at: ts.Node) => (givers.get(name) ?? refuse(at)).flatMap(values);

  const fromTable = (table: ts.Node, key?: string): string[] | undefined => {
    const literals = variables
      .filter((variable) => nameOf(variable.name) === nameOf(table) && variable.initializer)
      .map((variable) => bare(variable.initializer!))
      .filter(ts.isObjectLiteralExpression);
    const entries = literals.flatMap((literal) => literal.properties.map((entry) => (ts.isPropertyAssignment(entry) ? entry : refuse(entry))));
    const chosen = entries.filter((entry) => key === undefined || nameOf(entry.name) === key);
    return chosen.length > 0 ? chosen.flatMap((entry) => values(entry.initializer)) : undefined;
  };

  const fromParameter = (declared: ts.ParameterDeclaration): string[] => {
    const owner = declared.parent;
    const name = nameOf(ts.isVariableDeclaration(owner.parent) ? owner.parent.name : owner.name);
    const given = calls.filter((call) => name && nameOf(call.expression) === name);
    return given.length > 0 ? given.flatMap((call) => values(call.arguments[owner.parameters.indexOf(declared)])) : refuse(declared);
  };

  const fromBinding = (declared: ts.BindingElement): string[] => {
    const pattern = declared.parent;
    if (ts.isObjectBindingPattern(pattern)) return fromProperty(nameOf(declared.propertyName ?? declared.name)!, declared);
    const call = ts.findAncestor(declared, ts.isCallExpression);
    const list = call && ts.isPropertyAccessExpression(call.expression) ? bare(call.expression.expression) : declared.parent;
    if (!ts.isArrayLiteralExpression(list)) return refuse(declared);
    return list.elements.flatMap((row) => (ts.isArrayLiteralExpression(row) ? values(row.elements[pattern.elements.indexOf(declared)]) : refuse(row)));
  };

  const fromName = (used: ts.Identifier): string[] => {
    const declared = nodes.filter(
      (node) => (ts.isVariableDeclaration(node) || ts.isParameter(node) || ts.isBindingElement(node)) && nameOf(node.name) === used.text && fileOf(node) === fileOf(used),
    );
    if (declared.length === 0) return refuse(used);
    return declared.flatMap((node) => {
      if (ts.isVariableDeclaration(node)) return node.initializer ? values(node.initializer) : refuse(node);
      const fallback = (node as ts.ParameterDeclaration | ts.BindingElement).initializer;
      return [...(fallback ? values(fallback) : []), ...(ts.isParameter(node) ? fromParameter(node) : fromBinding(node as ts.BindingElement))];
    });
  };

  const values = (wrapped: ts.Expression): string[] => {
    const node = bare(wrapped);
    if (ts.isStringLiteralLike(node)) return [node.text];
    if (ts.isConditionalExpression(node)) return [...values(node.whenTrue), ...values(node.whenFalse)];
    if (ts.isBinaryExpression(node) && ["??", "||"].includes(node.operatorToken.getText())) return [...values(node.left), ...values(node.right)];
    if (visiting.has(node) || node.kind === ts.SyntaxKind.NullKeyword || nameOf(node) === "undefined") return [];
    visiting.add(node);
    try {
      if (ts.isIdentifier(node)) return fromName(node);
      if (ts.isPropertyAccessExpression(node)) return fromTable(node.expression, node.name.text) ?? fromProperty(node.name.text, node);
      return (ts.isElementAccessExpression(node) && fromTable(node.expression)) || refuse(node);
    } finally {
      visiting.delete(node);
    }
  };

  const used = new Map<string, Set<string>>();
  const add = (name: string, node: ts.Node) => used.set(name, (used.get(name) ?? new Set()).add(fileOf(node)));
  for (const node of nodes) {
    const spans = ts.isTemplateExpression(node) ? node.templateSpans : [];
    const texts = ts.isTemplateExpression(node) ? [node.head.text, ...spans.map((span) => span.literal.text)] : ts.isStringLiteralLike(node) ? [node.text] : [];
    texts.forEach((text, i) => {
      for (const { 0: whole, 1: name, index } of text.matchAll(/\bicon--([\w-]*)/g)) {
        if (index + whole.length < text.length || i === spans.length) {
          add(name, node);
          continue;
        }
        const ends = values(spans[i].expression).filter(Boolean);
        if (ends.length === 0) refuse(spans[i].expression);
        for (const end of ends) add(name + end + /^[\w-]*/.exec(texts[i + 1])![0], node);
      }
    });
  }
  return used;
}

let drawn: ReturnType<typeof usedIcons> | undefined;
const interfaceIcons = () => (drawn ??= usedIcons(sources));

function undrawnIcons(css: string, used: Map<string, Set<string>>): string[] {
  return [...maskFiles(css)]
    .filter(([selector]) => selector.startsWith(".icon--") && !used.has(selector.slice(".icon--".length)))
    .map(([selector, file]) => `${selector}: ${file}.svg`);
}

describe("bundled icons", () => {
  it("bundles exactly the canvas batch, the column types, the window glyphs and the icons that a rule draws", () => {
    expect(names.sort()).toEqual([...CANVAS_BATCH, ...COLUMN_TYPES, ...WINDOW, ...LARGE, ...Object.keys(DRAWN_BY_A_RULE)].sort());
  });

  it("draws every Tabler icon on the 24 grid with one 1.5 stroke", () => {
    for (const name of names.filter((n) => !WINDOW.includes(n) && !LARGE.includes(n))) expect(icons[`../assets/icons/${name}.svg`], name).toMatch(TABLER);
  });

  it("draws the 32 px start glyph with a 1.25 stroke and the paths of its 24 px icon", () => {
    expect(icons["../assets/icons/file-import-lg.svg"]).toBe(icons["../assets/icons/file-import.svg"].replace('stroke-width="1.5"', 'stroke-width="1.25"'));
  });

  it("draws the window glyphs on a 10 px grid with a 1 px stroke on whole pixels", () => {
    for (const name of WINDOW) {
      const source = icons[`../assets/icons/${name}.svg`];
      expect(source, name).toMatch(GLYPH);
      for (const [, fraction] of source.slice(source.indexOf(' d="')).matchAll(/\d*(\.\d+)/g)) expect(fraction, name).toBe(".5");
    }
  });

  it("gives every bundled icon a mask rule", () => {
    for (const name of names) expect(iconsCss, name).toContain(`mask-image: url("../assets/icons/${name}.svg");`);
  });

  it("names every canvas glyph and window glyph by an icon class", () => {
    const semantic: Record<string, string> = { "alert-triangle": "warning", "info-circle": "info" };
    for (const name of [...CANVAS_BATCH, ...WINDOW]) expect(iconsCss, name).toMatch(new RegExp(String.raw`\.icon--${semantic[name] ?? name}[ ,]`));
  });

  it("gives every icon class the interface uses a mask rule", () => {
    const masks = maskFiles(iconsCss);
    const bare = [...interfaceIcons()].filter(([name]) => !masks.has(`.icon--${name}`)).map(([name, paths]) => `icon--${name}: ${[...paths].sort().join(", ")}`);
    expect(bare).toEqual([]);
  });

  it("draws every icon class that has a mask rule", () => {
    expect(undrawnIcons(iconsCss, interfaceIcons()), "delete the rule in src/styles/icons.css, and its file in src/assets/icons when no other rule shows it").toEqual([]);
  });

  it("reports an icon class that no component draws, also one that shares its rule", () => {
    const css = '.icon--one { mask-image: url("../assets/icons/one.svg"); }\n.icon--two,\n.mark::before { mask-image: url("../assets/icons/shape.svg"); }';
    expect(undrawnIcons(css, usedIcons({ "a.tsx": 'const a = <i className="icon icon--one" />;' }))).toEqual([".icon--two: shape.svg"]);
  });

  it("shows each icon without a class of its own through the rule named for it", () => {
    const masks = maskFiles(iconsCss);
    for (const [name, selector] of Object.entries(DRAWN_BY_A_RULE)) expect(masks.get(selector), selector).toBe(name);
  });

  it("follows an icon name through a choice, a prop, a table and an argument, and refuses one it cannot follow", () => {
    const read = (text: string) => [...usedIcons({ "a.tsx": text }).keys()].sort();
    expect(read('const a = <i className={`icon icon--${loss ? "one" : "two"} mark`} />;')).toEqual(["one", "two"]);
    expect(read('const A = ({ icon }) => <i className={`icon icon--${icon}`} />; const b = <A icon="one" />;')).toEqual(["one"]);
    expect(read('const T = { a: "one", b: "two" }; const c = <i className={`icon icon--${T[key] ?? "three"}`} />;')).toEqual(["one", "three", "two"]);
    expect(read('const draw = (name) => <i className={`icon icon--box-${name}`} />; draw("one");')).toEqual(["box-one"]);
    expect(read('const A = ({ icon = "two" }) => <i className={`icon icon--${icon}`} />; const b = <A icon={on ? "one" : undefined} />;')).toEqual(["one", "two"]);
    expect(read('const T = { a: "one" } satisfies Names; const c = <i className={`icon icon--${T.a}`} />;')).toEqual(["one"]);
    expect(read('const d = "icon icon--one";')).toEqual(["one"]);
    expect(() => read("const e = <i className={`icon icon--${pick()}`} />;")).toThrow("cannot tell which icon this names: a.tsx: pick()");
  });

  it("draws a loss and a note in different shapes", () => {
    const masks = maskFiles(iconsCss);
    expect(masks.get(".icon--alert-triangle")).toBe("alert-triangle");
    expect(masks.get(".icon--info-circle")).toBe("info-circle");
  });

  it("bundles the first-light masks and grain as files without scripts or outside references", () => {
    expect(Object.keys(light).sort()).toEqual(["grain", "mask-a", "mask-b"].map((name) => `../assets/light/${name}.svg`));
    for (const [path, source] of Object.entries(light)) {
      expect(source, path).toMatch(/^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" [^>]+><filter id="[an]"/);
      expect(source, path).not.toMatch(/<script|href=|data:|url\((?!#[an]\))/);
    }
  });
});
