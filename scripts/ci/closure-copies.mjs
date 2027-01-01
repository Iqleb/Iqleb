#!/usr/bin/env node
import { spawn } from "node:child_process";
import { closeSync, openSync, readSync } from "node:fs";
import path from "node:path";
import readline from "node:readline";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const USAGE = `usage: node scripts/ci/closure-copies.mjs --binary <test executable> --max <count>

Lists the symbols of one built iqleb-core test binary with \`nm -C\` and counts
the distinct iqleb_core functions instantiated with a closure type of the test
crate, the crate the binary is named after (integration for
integration-<hash>). Prints PASS and exits 0 at or below --max, FAIL and exits 1
above it, when the binary holds no iqleb_core symbol or when nm fails, and SKIP
and exits 3 for a Windows executable, whose symbol names are in a separate PDB:
a SKIP is never a pass. Exit 2 on a usage error.`;

export const EXIT = { PASS: 0, FAIL: 1, SKIP: 3 };

export function bare(name) {
  let out = "";
  let from = 0;
  let depth = 0;
  for (let i = 0; i < name.length; i++) {
    const c = name[i];
    if (depth > 0) {
      if (c === "<") depth++;
      else if (c === ">" && name[i - 1] !== "-" && --depth === 0) from = i + 1;
    } else if (c === "<" && /[\w:]/.test(name[i - 1] ?? "")) {
      out += name.slice(from, i);
      depth = 1;
    }
  }
  if (depth === 0) out += name.slice(from);
  return out.replaceAll("::::", "::").replace(/::$/, "");
}

function pathAt(name, at) {
  let out = "";
  let depth = 0;
  for (let i = at; i < name.length; i++) {
    const c = name[i];
    if (c === "<") depth++;
    else if (c === ">" && name[i - 1] !== "-") {
      if (depth === 0) break;
      depth--;
    } else if (depth === 0) {
      if (!/[\w:{}#]/.test(c)) break;
      out += c;
    }
  }
  return out;
}

export function namesClosureOf(name, crate) {
  const root = `${crate}::`;
  for (let at = name.indexOf(root); at >= 0; at = name.indexOf(root, at + 1)) {
    if (/[\w:]/.test(name[at - 1] ?? "")) continue;
    if (/::\{closure#\d+\}$/.test(pathAt(name, at))) return true;
  }
  return false;
}

export async function count(names, crate) {
  const functions = new Set();
  let core = 0;
  for await (const name of names) {
    const key = bare(name);
    if (!/^<?iqleb_core::/.test(key)) continue;
    core++;
    if (namesClosureOf(name, crate)) functions.add(key);
  }
  return { core, functions: [...functions].sort() };
}

export async function* nmSymbols(binary, nm = ["nm"]) {
  const child = spawn(nm[0], [...nm.slice(1), "-C", "--defined-only", binary], { stdio: ["ignore", "pipe", "pipe"] });
  let stderr = "";
  child.stderr.on("data", (chunk) => (stderr += chunk));
  const exit = new Promise((resolve) => {
    child.on("error", (error) => resolve(`cannot run ${nm[0]}: ${error.message}`));
    child.on("close", (code) => resolve(code === 0 ? null : `${nm.join(" ")} exited with ${code}: ${stderr.trim().split("\n")[0]}`));
  });
  for await (const line of readline.createInterface({ input: child.stdout, crlfDelay: Infinity })) {
    const symbol = line.match(/^[0-9a-fA-F]+ \S (.+)$/);
    if (symbol) yield symbol[1];
  }
  const failure = await exit;
  if (failure) throw new Error(failure);
}

export function crateOf(binary) {
  return path.basename(binary).replace(/-[0-9a-f]{16}$/, "");
}

function windowsExecutable(binary) {
  const fd = openSync(binary, "r");
  try {
    const head = Buffer.alloc(2);
    readSync(fd, head, 0, 2, 0);
    return head.toString("latin1") === "MZ";
  } finally {
    closeSync(fd);
  }
}

export async function check(binary, max, { out = process.stdout, symbols = nmSymbols } = {}) {
  try {
    if (windowsExecutable(binary)) {
      out.write(`closure-copies: SKIP ${binary} is a Windows executable without symbol names (they are in its PDB, which this check does not read); run it on a Linux build\n`);
      return EXIT.SKIP;
    }
    const crate = crateOf(binary);
    const { core, functions } = await count(symbols(binary), crate);
    if (core === 0) {
      out.write(`closure-copies: FAIL no iqleb_core symbol in ${binary}; pass an iqleb-core test binary that keeps its symbols\n`);
      return EXIT.FAIL;
    }
    const pass = functions.length <= max;
    if (!pass) for (const name of functions) out.write(`  ${name}\n`);
    out.write(`closure-copies: ${pass ? "PASS" : "FAIL"} ${functions.length} iqleb_core functions instantiated with a closure of ${crate} (max ${max}) in ${binary}\n`);
    return pass ? EXIT.PASS : EXIT.FAIL;
  } catch (error) {
    out.write(`closure-copies: FAIL ${error.message}\n`);
    return EXIT.FAIL;
  }
}

export async function main(argv, options = {}) {
  let values;
  try {
    values = parseArgs({ args: argv, options: { binary: { type: "string" }, max: { type: "string" } }, strict: true }).values;
  } catch {
    values = {};
  }
  if (!values.binary || !/^\d+$/.test(values.max ?? "")) {
    (options.out ?? process.stdout).write(`${USAGE}\n`);
    return 2;
  }
  return check(values.binary, Number(values.max), options);
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  process.exitCode = await main(process.argv.slice(2));
}
