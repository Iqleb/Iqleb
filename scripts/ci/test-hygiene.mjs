#!/usr/bin/env node

import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";

const ALLOWLIST = ".agents/policy/test-hygiene-allowlist.txt";
const USAGE = `usage: node scripts/ci/test-hygiene.mjs [--base <ref>] | --staged

Reads the lines a branch adds to Rust test code and refuses tests that depend on the host
(docs/ci.md#test-hygiene). Output: one \`path:line: <rule>: <text>\` line per finding, exit 1.
--base <ref>  added lines of HEAD against the merge base with <ref> (default origin/main)
--staged      added lines of the index; in a merge, only lines that differ from both parents
Rules: wall-clock, platform, host-memory. An accepted exception is a line of ${ALLOWLIST}.
`;

const GUARD = /#\[cfg(_attr)?\([^\]]*\b(unix|windows|target_os|target_family)\b/;
const INNER_GUARD = /^\s*#!\[cfg\([^\n]*\b(unix|windows|target_os|target_family)\b/m;
const WALL_CLOCK = /\.elapsed\(\)|\bInstant::now\(\)|\bSystemTime::now\(\)/;
const ASSERT_CALL = /\b(debug_)?assert\w*!\s*[([{]/;
const PLATFORM = /\bsh -c\b|Command::new\(\s*"(\/bin\/)?(sh|bash)"\s*\)|\bulimit\s+-\w+\s+[{\d$]|\/proc\/|\/dev\/full|\bRLIMIT|\blibc::|\bmkfifo\b|std::os::(unix|windows)/;
const MEMORY_READ = /\b(memory_share|available_memory|process_resources)\s*\(\s*\)|\/proc\/meminfo/;
const MEMORY_ENV = /\bIQLEB_MEMORY_BUDGET_MB\b/;
const MEMORY_IGNORED = /#\[ignore\b/;
const CALL_REACH = 4000;
const BUILDS = /\b(tempdir|TempDir|NamedTempFile|File::create|fs::write|set_len|Command::new|cargo_bin)\b/;
const TEST_ITEM = /#\[(cfg\(test\)|test)\]/;
const FN_HEADER = /\bfn\s+\w/;
const ASSERT_NAME = /^(debug_)?assert\w*$/;
const LARGE = 1n << 28n;
const SINGLE_LITERAL = 1n << 30n;
const HUGE = 1n << 34n;
const BUDGET_ARGUMENT = 1n << 20n;

const WINDOW = 200;
const DECLARATION = "^[[:space:]]*(pub(\\([^)]*\\))?[[:space:]]+)?mod[[:space:]]+[A-Za-z0-9_]+[[:space:]]*;";

const git = (args) => execFileSync("git", ["-c", "core.quotepath=false", ...args], { encoding: "utf8", maxBuffer: 1 << 30, stdio: ["ignore", "pipe", "pipe"] });
const tryGit = (args) => {
  try {
    return git(args);
  } catch {
    return null;
  }
};

function addedLines(diff) {
  const files = new Map();
  let current = null;
  let number = 0;
  for (const line of diff.split("\n")) {
    if (line.startsWith("+++ ")) {
      current = line.startsWith("+++ b/") ? line.slice(6).replace(/\t.*$/, "") : null;
      if (current !== null && !files.has(current)) files.set(current, []);
    } else if (line.startsWith("@@")) {
      number = Number(/\+(\d+)/.exec(line)?.[1] ?? 0);
    } else if (line.startsWith("+") && current !== null) {
      files.get(current).push({ number, text: line.slice(1) });
      number += 1;
    }
  }
  return files;
}

function contentReader(staged) {
  const revision = staged ? "" : "HEAD";
  const cache = new Map();
  const load = (files) => {
    const wanted = [...new Set(files)].filter((file) => !cache.has(file));
    if (wanted.length === 0) return;
    const result = spawnSync("git", ["cat-file", "--batch"], { input: `${wanted.map((file) => `${revision}:${file}`).join("\n")}\n`, maxBuffer: Infinity, stdio: ["pipe", "pipe", "pipe"] });
    if (result.status !== 0) {
      const reason = String(result.stderr?.length ? result.stderr : (result.error?.message ?? `signal ${result.signal}`)).trim().replace(/\s+/g, " ");
      process.stderr.write(`test-hygiene: cannot read the changed files with git cat-file: ${reason}\n`);
      process.exit(2);
    }
    const out = result.stdout;
    let position = 0;
    for (const file of wanted) {
      const end = out.indexOf(10, position);
      if (end === -1) {
        cache.set(file, null);
        continue;
      }
      const header = out.toString("latin1", position, end);
      if (header.endsWith(" missing")) {
        cache.set(file, null);
        position = end + 1;
        continue;
      }
      const size = Number(header.slice(header.lastIndexOf(" ") + 1));
      cache.set(file, out.toString("utf8", end + 1, end + 1 + size));
      position = end + size + 2;
    }
  };
  const show = (file) => {
    load([file]);
    return cache.get(file) ?? null;
  };
  const declarationsByDirectory = new Map();
  const declarations = (dir) => {
    if (declarationsByDirectory.has(dir)) return declarationsByDirectory.get(dir);
    const output = tryGit(["grep", ...(staged ? ["--cached"] : []), "-z", "-n", "-B12", "-E", DECLARATION, ...(staged ? [] : ["HEAD"]), "--", `:(glob)${dir}/*.rs`, `${dir}.rs`]) ?? "";
    const perFile = new Map();
    for (const row of output.split("\n")) {
      const cut = row.indexOf("\0");
      const parsed = cut === -1 ? null : /^(\d+)\0([\s\S]*)$/.exec(row.slice(cut + 1));
      if (parsed === null) continue;
      const file = row.slice(0, cut).slice(staged ? 0 : revision.length + 1);
      perFile.set(file, [...(perFile.get(file) ?? []), { number: Number(parsed[1]), text: parsed[2] }]);
    }
    const byName = new Map();
    for (const [file, rows] of perFile) {
      const attributesAbove = (number) => {
        const lines = [];
        for (let above = number - 1; rows.some((row) => row.number === above && /^\s*#\[/.test(row.text)); above -= 1) lines.unshift(rows.find((row) => row.number === above).text);
        return lines.join("\n");
      };
      for (const row of rows) {
        const name = /^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;/.exec(row.text)?.[1];
        if (name !== undefined) byName.set(name, [...(byName.get(name) ?? []), { file, attributes: attributesAbove(row.number) }]);
      }
    }
    for (const found of byName.values()) found.sort((a, b) => Number(b.file === `${dir}/mod.rs`) * 2 + Number(b.file === `${dir}.rs`) - (Number(a.file === `${dir}/mod.rs`) * 2 + Number(a.file === `${dir}.rs`)));
    declarationsByDirectory.set(dir, byName);
    return byName;
  };
  return { load, show, declarations };
}

const isWord = (c) => {
  const code = c.charCodeAt(0);
  return (code >= 48 && code <= 57) || (code >= 65 && code <= 90) || code === 95 || (code >= 97 && code <= 122);
};
const isSpace = (c) => c === " " || c === "\n" || c === "\t" || c === "\r" || c === "\f" || c === "\v" || (c > "\x7f" && /\s/.test(c));

function lex(text) {
  const tops = [null];
  const opened = new Map();
  const spanEdges = [];
  const openSpans = [];
  let top = null;
  let level = 0;
  let line = 0;
  let buf = "";
  let bufBlank = true;
  let bufStart = 0;
  let depth = 0;
  let word = "";
  let macro = "";
  let i = 0;
  const newline = () => {
    line += 1;
    tops[line] = top;
  };
  const skipTo = (end) => {
    while (i < text.length && !text.startsWith(end, i)) {
      if (text[i] === "\n") newline();
      i += 1;
    }
    i += end.length;
  };
  while (i < text.length) {
    const c = text[i];
    const next = text[i + 1];
    if (c === "\n") {
      newline();
      i += 1;
    } else if (c === "/" && next === "/") {
      while (i < text.length && text[i] !== "\n") i += 1;
    } else if (c === "/" && next === "*") {
      i += 2;
      skipTo("*/");
    } else if ((c === "r" || c === "b") && /^b?r#*"/.test(text.slice(i, i + 40))) {
      const hashes = /^b?r(#*)"/.exec(text.slice(i, i + 40))[1];
      i = text.indexOf('"', i) + 1;
      skipTo(`"${hashes}`);
      buf += '""';
      bufBlank = false;
    } else if (c === '"') {
      i += 1;
      while (i < text.length && text[i] !== '"') {
        if (text[i] === "\n") newline();
        i += text[i] === "\\" ? 2 : 1;
      }
      i += 1;
      buf += '""';
      bufBlank = false;
    } else if (c === "'" && (next === "\\" || text[i + 2] === "'")) {
      const from = i;
      i += next === "\\" ? 3 : 2;
      while (i < text.length && i - from < 12 && text[i] !== "'") i += 1;
      i += 1;
      buf += "''";
      bufBlank = false;
    } else {
      const wasMacro = macro;
      if (!isWord(c)) {
        if (c === "!") macro = word;
        else if (!isSpace(c)) macro = "";
        word = "";
      } else word += c;
      if (c === "{") {
        const header = buf.trim();
        const block = { start: bufStart, end: -1, depth, parent: top };
        block.guarded = (top?.guarded ?? false) || GUARD.test(header);
        block.testItem = (top?.testItem ?? false) || TEST_ITEM.test(header);
        block.fn = FN_HEADER.test(header) ? block : (top?.fn ?? null);
        top = block;
        level += 1;
        const here = opened.get(line);
        if (here) here.push(block);
        else opened.set(line, [block]);
        buf = "";
        bufBlank = true;
        depth = 0;
      } else if (c === "}") {
        if (top) {
          top.end = line;
          depth = top.depth;
          top = top.parent;
          level -= 1;
        }
        buf = "";
        bufBlank = true;
      } else if (c === ";" && depth === 0) {
        buf = "";
        bufBlank = true;
      } else {
        if (c === "(" || c === "[") {
          depth += 1;
          if (ASSERT_NAME.test(wasMacro)) openSpans.push({ start: line, depth, level });
        } else if (c === ")" || c === "]") {
          const open = openSpans[openSpans.length - 1];
          if (open && open.depth === depth && open.level === level) spanEdges.push([open.start, line]), openSpans.pop();
          depth -= 1;
        }
        if (bufBlank && !isSpace(c)) {
          bufStart = line;
          bufBlank = false;
        }
        buf += c;
      }
      i += 1;
    }
  }
  for (let block = top; block; block = block.parent) block.end = line;
  const cover = new Int32Array(line + 2);
  for (const [start, end] of spanEdges) {
    cover[start] += 1;
    cover[end + 1] -= 1;
  }
  for (let index = 1; index < cover.length; index += 1) cover[index] += cover[index - 1];
  return { tops, opened, inSpan: (index) => cover[index] > 0 };
}

const collapse = (text) => text.trim().replace(/\s+/g, " ");

const SUFFIX = "(?:u8|u16|u32|u64|u128|usize|i8|i16|i32|i64|i128|isize)?";
const FACTOR = `(?:0x[0-9a-fA-F_]+${SUFFIX}|\\d[\\d_]*${SUFFIX}|\\bKIB\\b|\\bMIB\\b|\\bGIB\\b|\\(\\s*1${SUFFIX}\\s*<<\\s*\\d+\\s*\\))`;
const CHAIN = new RegExp(`(?<![\\w.])${FACTOR}(?:\\s*(?:\\*|<<)\\s*${FACTOR})*`, "g");
const NAMED_SIZES = { KIB: 1n << 10n, MIB: 1n << 20n, GIB: 1n << 30n };

function shifted(value, amount) {
  return amount < 64n ? value << amount : 0n;
}

function factorValue(token) {
  if (token in NAMED_SIZES) return NAMED_SIZES[token];
  try {
    return BigInt(token.replace(/_/g, "").replace(/[ui](?:8|16|32|64|128|size)$/, ""));
  } catch {
    return 0n;
  }
}

function chainValue(chain) {
  const flat = chain.replace(/\(\s*1\w*\s*<<\s*(\d+)\s*\)/g, (_, amount) => String(shifted(1n, BigInt(amount))));
  const [first, ...shifts] = flat.split("<<").map((part) => part.split("*").reduce((product, factor) => {
    const value = product * factorValue(factor.trim());
    return value > HUGE ? HUGE + 1n : value;
  }, 1n));
  return shifts.reduce((value, amount) => shifted(value, amount), first);
}

function sanitize(text, keepStrings) {
  let out = "";
  let i = 0;
  const literal = (from, to) => {
    out += keepStrings ? text.slice(from, to) : '""';
  };
  while (i < text.length) {
    const c = text[i];
    const next = text[i + 1];
    if (c === "/" && next === "/") {
      while (i < text.length && text[i] !== "\n") i += 1;
    } else if (c === "/" && next === "*") {
      const found = text.indexOf("*/", i + 2);
      i = found === -1 ? text.length : found + 2;
    } else if ((c === "r" || c === "b") && /^b?r#*"/.test(text.slice(i, i + 40))) {
      const from = i;
      const hashes = /^b?r(#*)"/.exec(text.slice(i, i + 40))[1];
      i = text.indexOf('"', i) + 1;
      const found = text.indexOf(`"${hashes}`, i);
      i = found === -1 ? text.length : found + 1 + hashes.length;
      literal(from, i);
    } else if (c === '"') {
      const from = i;
      i += 1;
      while (i < text.length && text[i] !== '"') i += text[i] === "\\" ? 2 : 1;
      i += 1;
      literal(from, Math.min(i, text.length));
    } else if (c === "'" && (next === "\\" || text[i + 2] === "'")) {
      const from = i;
      i += next === "\\" ? 3 : 2;
      while (i < text.length && i - from < 12 && text[i] !== "'") i += 1;
      i += 1;
      literal(from, Math.min(i, text.length));
    } else {
      out += c;
      i += 1;
    }
  }
  return out;
}

function sizeChains(source) {
  const text = source.replace(/"(\\.|[^"\\])*"/g, '""');
  return [...text.matchAll(CHAIN)].map((found) => {
    const single = !/[*<]/.test(found[0]) && /^\d|^0x/.test(found[0]);
    const size = single ? factorValue(found[0]) : chainValue(found[0]);
    const before = text.slice(Math.max(0, found.index - WINDOW), found.index).replace(/(?:\w+\s*(?:\*|<<|\+)\s*)+$/, "");
    const after = text.slice(found.index + found[0].length, found.index + found[0].length + WINDOW).replace(/^(?:\s*(?:\*|<<|\+)\s*\w+)+/, "");
    const argument = (/(\w\(|,)\s*$/.test(before) || /^\s*(?:&(?:mut\s+)?)?$/.test(before)) && /^\s*(?:[,)]|$)/.test(after);
    return { single, size, argument, index: found.index, before, after };
  });
}

function declaresLargeSize(source) {
  return sizeChains(source).some(({ single, size, argument }) => (single ? size >= SINGLE_LITERAL && (size & (size - 1n)) === 0n : size >= LARGE) && size <= HUGE && !argument);
}

const namesBudget = (name) => name.split(/::|_|(?<=[a-z0-9])(?=[A-Z])/).some((token) => token.toLowerCase() === "budget");

function callee(code, index) {
  let nesting = 0;
  for (let at = index - 1; at >= Math.max(0, index - CALL_REACH); at -= 1) {
    const c = code[at];
    if (c === ")" || c === "]" || c === "}") nesting += 1;
    else if (c === "(" && nesting === 0) return /(\w+(?:\s*::\s*\w+)*)\s*$/.exec(code.slice(Math.max(0, at - 200), at))?.[1] ?? "";
    else if (c === "(") nesting -= 1;
    else if ((c === "[" || c === "{") && nesting === 0) return "";
    else if (c === "[" || c === "{") nesting -= 1;
  }
  return "";
}

function passesBudgetArgument(block) {
  block.budgeted ??= (() => {
    const code = sanitize(block.text, false);
    return sizeChains(code).some(({ size, argument, index, before, after }) => {
      if (size < BUDGET_ARGUMENT) return false;
      const field = /^\s*(?:[,)}]|$)/.test(after) && /(\w+)\s*:\s*(?:&(?:mut\s+)?)?$/.exec(before);
      return field ? namesBudget(field[1]) : argument && namesBudget(callee(code, index));
    });
  })();
  return block.budgeted;
}

function parentDeclaration(file, reader) {
  const base = path.posix.basename(file, ".rs");
  if (base === "lib" || base === "main") return null;
  const dir = path.posix.dirname(file);
  const [name, parentDir] = base === "mod" ? [path.posix.basename(dir), path.posix.dirname(dir)] : [base, dir];
  const found = reader.declarations(parentDir).get(name)?.find((candidate) => candidate.file !== file);
  return found ? { parent: found.file, attributes: found.attributes } : null;
}

function fileGuarded(file, reader, depth = 0) {
  const text = reader.show(file);
  if (text === null || depth > 8) return false;
  if (INNER_GUARD.test(text)) return true;
  const declaration = parentDeclaration(file, reader);
  if (declaration === null) return false;
  return GUARD.test(declaration.attributes) || fileGuarded(declaration.parent, reader, depth + 1);
}

function isTestPath(file) {
  return /(^|\/)tests\//.test(file) || /(^|\/)tests\.rs$/.test(file) || /_tests\.rs$/.test(file);
}

function blockFacts(block, lines) {
  block.text ??= lines.slice(block.start, block.end + 1).join("\n");
  block.exempt ??= MEMORY_ENV.test(sanitize(block.text, true)) || MEMORY_IGNORED.test(sanitize(block.text, false));
  block.builds ??= BUILDS.test(block.text);
  return block;
}

function findings(file, added, reader) {
  if (added.length === 0) return [];
  const text = reader.show(file);
  if (text === null) return [];
  const lines = text.split("\n").map((line) => line.replace(/\r$/, ""));
  const testPath = isTestPath(file);
  const { tops, opened, inSpan } = lex(text);
  const fileGuard = fileGuarded(file, reader);
  let guardAbove = null;
  const attributeGuardAbove = (index) => {
    if (guardAbove === null) {
      guardAbove = new Uint8Array(lines.length + 1);
      for (let at = 1; at <= lines.length; at += 1) guardAbove[at] = /^\s*#\[/.test(lines[at - 1]) ? Number(guardAbove[at - 1] === 1 || GUARD.test(lines[at - 1])) : 0;
    }
    return guardAbove[index] === 1;
  };
  const out = [];
  for (const { number, text: source } of added) {
    const index = number - 1;
    if (/^\s*\/\//.test(source)) continue;
    const top = tops[index] ?? null;
    const here = opened.get(index) ?? [];
    if (!testPath && !(top?.testItem || here.some((block) => block.testItem))) continue;
    const item = [...here].reverse().find((block) => block.fn)?.fn ?? top?.fn ?? null;
    const facts = item ? blockFacts(item, lines) : { exempt: false, builds: false };
    const add = (rule) => out.push({ file, number, rule, text: source.trim(), snippet: collapse(source) });
    const window = lines.slice(Math.max(0, index - 3), index + 4);
    if (WALL_CLOCK.test(source) && (window.some((line) => ASSERT_CALL.test(line)) || inSpan(index))) add("wall-clock");
    if (PLATFORM.test(source) && !fileGuard && !GUARD.test(source) && !attributeGuardAbove(index) && !top?.guarded && !here.some((block) => block.guarded)) add("platform");
    if (!facts.exempt) {
      if (MEMORY_READ.test(source)) add("host-memory");
      else if (facts.builds && !passesBudgetArgument(item) && declaresLargeSize(source)) add("host-memory");
    }
  }
  return out;
}

function allowlistEntries(root) {
  const file = path.join(root, ALLOWLIST);
  if (!fs.existsSync(file)) return { entries: [], problems: [] };
  const lines = fs.readFileSync(file, "utf8").split(/\r?\n/);
  const entries = [];
  const problems = [];
  lines.forEach((line, index) => {
    if (line.trim() === "" || line.startsWith("#")) return;
    const cut = line.indexOf("  # ");
    const body = cut === -1 ? line : line.slice(0, cut);
    const colon = body.indexOf(":");
    if (cut === -1 || colon === -1) return problems.push(`${ALLOWLIST}:${index + 1}: allowlist: entry needs \`path:snippet  # reason\``);
    entries.push({ key: `${body.slice(0, colon)}:${collapse(body.slice(colon + 1))}`, file: body.slice(0, colon), snippet: collapse(body.slice(colon + 1)), line: index + 1 });
  });
  const header = /^# entries: (\d+)$/.exec(lines[0] ?? "");
  if (header === null || Number(header[1]) !== entries.length) problems.push(`${ALLOWLIST}:1: allowlist: first line must be \`# entries: ${entries.length}\``);
  return { entries, problems };
}

function staleEntries(entries, reader) {
  const wanted = new Map();
  for (const entry of entries) wanted.set(entry.key, [...(wanted.get(entry.key) ?? []), entry]);
  const out = [];
  for (const group of wanted.values()) {
    const text = reader.show(group[0].file);
    const present = text === null ? 0 : text.split("\n").filter((line) => collapse(line) === group[0].snippet).length;
    for (const entry of group.slice(present)) out.push(`${ALLOWLIST}:${entry.line}: stale-allowlist: ${entry.key}`);
  }
  return out;
}

function applyAllowlist(found, entries) {
  const budget = new Map();
  for (const entry of entries) budget.set(entry.key, (budget.get(entry.key) ?? 0) + 1);
  const spent = new Set();
  return found.filter((finding) => {
    const key = `${finding.file}:${finding.snippet}`;
    const line = `${finding.file}:${finding.number}`;
    if (spent.has(line)) return false;
    if ((budget.get(key) ?? 0) === 0) return true;
    budget.set(key, budget.get(key) - 1);
    spent.add(line);
    return false;
  });
}

function main() {
  let values;
  try {
    ({ values } = parseArgs({ options: { base: { type: "string" }, staged: { type: "boolean" } }, strict: true }));
  } catch (error) {
    process.stderr.write(`${error.message}\n${USAGE}`);
    process.exit(2);
  }
  if (values.staged && values.base !== undefined) {
    process.stderr.write(USAGE);
    process.exit(2);
  }
  const base = values.base ?? "origin/main";
  const root = process.cwd();
  const reader = contentReader(Boolean(values.staged));
  let diff;
  try {
    diff = git(values.staged ? ["diff", "--cached", "-U0", "--no-renames", "--", "*.rs"] : ["diff", "-U0", "--no-renames", `${base}...HEAD`, "--", "*.rs"]);
  } catch (error) {
    const reason = String(error.stderr || error.message).trim().replace(/\s+/g, " ");
    process.stderr.write(`test-hygiene: cannot read the diff against ${values.staged ? "the index" : base}: ${reason}; fetch the base ref or unshallow the clone\n`);
    process.exit(2);
  }
  const files = addedLines(diff);
  if (values.staged && tryGit(["rev-parse", "-q", "--verify", "MERGE_HEAD"]) !== null) {
    const theirs = addedLines(git(["diff", "--cached", "-U0", "--no-renames", "MERGE_HEAD", "--", "*.rs"]));
    for (const [file, added] of files) {
      const numbers = new Set((theirs.get(file) ?? []).map(({ number }) => number));
      files.set(file, added.filter(({ number }) => numbers.has(number)));
    }
  }
  reader.load([...files.keys()]);
  const { entries, problems } = allowlistEntries(root);
  const found = [...files].flatMap(([file, added]) => findings(file, added, reader));
  const unlisted = applyAllowlist(found, entries);
  const lines = [...unlisted.map((item) => `${item.file}:${item.number}: ${item.rule}: ${item.text}`), ...problems, ...staleEntries(entries, reader)];
  if (lines.length > 0) {
    process.stdout.write(`${lines.join("\n")}\n`);
    process.exit(1);
  }
  console.log(`test-hygiene: ${files.size} changed Rust file(s) checked`);
}

main();
