import fs from "node:fs";
import path from "node:path";

const posix = path.posix;
const LITERAL = /\/\*[\s\S]*?\*\/|\/\/.*$|r(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"|'(?:\\.[^']*|[^\\'])'/gm;
const MODULE_DECLARATION = /(?:\bpub(?:\s*\([^)]*\))?\s+)?\bmod\s+(\w+)\s*;/g;
const MODULE_HOMES = ["mod.rs", "lib.rs", "main.rs"];

const blank = (text) => text.replace(LITERAL, (found) => (found.startsWith("/") ? found.replace(/[^\n]/g, " ") : `"${found.slice(1, -1).replace(/[^\n]/g, " ")}"`));

function evaluate(tokens) {
  let at = 0;
  const predicate = () => {
    const name = tokens[at++];
    if (tokens[at] === "=") {
      at += 2;
      return null;
    }
    if (tokens[at] !== "(") return name === "test" ? false : null;
    at++;
    const args = [];
    while (at < tokens.length && tokens[at] !== ")") {
      args.push(predicate());
      if (tokens[at] === ",") at++;
    }
    at++;
    if (name === "not") return args[0] === null || args[0] === undefined ? null : !args[0];
    if (name === "all") return args.includes(false) ? false : args.every((value) => value === true) ? true : null;
    if (name === "any") return args.includes(true) ? true : args.every((value) => value === false) ? false : null;
    return null;
  };
  return predicate();
}

function testOnlyAttribute(body) {
  const cfg = /^cfg\s*\(([\s\S]*)\)$/.exec(body);
  if (cfg) return evaluate(cfg[1].match(/"\s*"|[\w:]+|[(),=]/g) ?? []) === false;
  return /^(?:\w+::)*test$/.test(body);
}

function closing(text, open) {
  const pairs = { "(": ")", "[": "]", "{": "}" };
  let depth = 0;
  for (let i = open; i < text.length; i++) {
    if (pairs[text[i]]) depth++;
    else if (")]}".includes(text[i]) && --depth === 0) return i;
  }
  return text.length - 1;
}

function itemEnd(text, from) {
  let depth = 0;
  for (let i = from; i < text.length; i++) {
    const char = text[i];
    if (char === "(" || char === "[") depth++;
    else if (char === ")" || char === "]") depth--;
    else if (depth === 0 && char === ";") return i;
    else if (depth === 0 && char === "{") return closing(text, i);
  }
  return text.length - 1;
}

function scan(source) {
  const masked = blank(source);
  const lineOf = (offset) => masked.slice(0, offset).split("\n").length;
  const excluded = new Set();
  const groups = new Map();
  let whole = false;
  let resume = 0;
  for (const found of masked.matchAll(/#(!?)\s*\[/g)) {
    if (found.index < resume) continue;
    let gate = false;
    let target = null;
    let end = found.index;
    let inner = found[1] === "!";
    let next = found;
    while (next) {
      const open = next.index + next[0].length - 1;
      const close = closing(masked, open);
      const body = masked.slice(open + 1, close).trim();
      gate ||= testOnlyAttribute(body);
      if (/^path\s*=/.test(body)) target = /"([^"]*)"/.exec(source.slice(open + 1, close))?.[1] ?? null;
      end = close + 1;
      next = inner ? null : /^\s*#\s*\[/.exec(masked.slice(end));
      if (next) next = { index: end + next[0].indexOf("#"), 0: next[0].trim() };
    }
    resume = end;
    if (inner) {
      whole ||= gate;
      continue;
    }
    const start = end + /^\s*/.exec(masked.slice(end))[0].length;
    groups.set(start, { gate, path: target });
    if (gate) for (let line = lineOf(found.index); line <= lineOf(itemEnd(masked, start)); line++) excluded.add(line);
  }
  const mods = [...masked.matchAll(MODULE_DECLARATION)].map((found) => {
    const group = groups.get(found.index);
    return { name: found[1], path: group?.path ?? null, testOnly: Boolean(group?.gate) };
  });
  return { whole, excluded, mods };
}

export function createTestCodeIndex(root) {
  const scans = new Map();
  const scanFile = (file) => {
    if (!scans.has(file)) {
      let text = null;
      try {
        text = fs.readFileSync(path.resolve(root, file), "utf8");
      } catch {}
      scans.set(file, text === null ? null : scan(text));
    }
    return scans.get(file);
  };
  const parentsOf = (file) => {
    const parents = [];
    for (let up = posix.dirname(file); ; up = posix.dirname(up)) {
      try {
        parents.push(...fs.readdirSync(path.resolve(root, up)).filter((entry) => entry.endsWith(".rs")).map((entry) => posix.join(up, entry)));
      } catch {}
      if (up === ".") break;
    }
    return parents.filter((parent) => parent !== file);
  };
  const files = (parent, mod) => {
    const dir = posix.dirname(parent);
    if (mod.path) return [posix.join(dir, mod.path)];
    const base = posix.basename(parent);
    const home = MODULE_HOMES.includes(base) ? dir : posix.join(dir, base.slice(0, -3));
    return [posix.join(home, `${mod.name}.rs`), posix.join(home, mod.name, "mod.rs")];
  };
  const testModule = (file, seen) => {
    if (seen.has(file)) return false;
    seen.add(file);
    return parentsOf(file).some((parent) => {
      const parentScan = scanFile(parent);
      return parentScan?.mods.some((mod) => files(parent, mod).includes(file) && (mod.testOnly || parentScan.whole || testModule(parent, seen)));
    });
  };
  return (file) => {
    const own = scanFile(file);
    return !own || own.whole || testModule(file, new Set()) ? true : own.excluded;
  };
}
