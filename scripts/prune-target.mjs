#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

import { removeTree } from "./remove-tree.mjs";

const UNIT_DIR = /^[0-9a-f]{16}$/;
const subdirs = (dir) => fs.readdirSync(dir, { withFileTypes: true }).filter((entry) => entry.isDirectory()).map((entry) => path.join(dir, entry.name));

function unitUse(dir) {
  let used = fs.lstatSync(dir).mtimeMs;
  let bytes = 0;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const file = path.join(dir, entry.name);
    const inner = entry.isDirectory() ? unitUse(file) : null;
    const stat = inner ? null : fs.lstatSync(file);
    used = Math.max(used, inner ? inner.used : Math.max(stat.atimeMs, stat.mtimeMs));
    bytes += inner ? inner.bytes : stat.size;
  }
  return { used, bytes };
}

export function pruneBuild(build, maxAgeMs, now = Date.now()) {
  const pruned = { freed: 0, removed: 0, kept: 0 };
  for (const unit of fs.existsSync(build) ? subdirs(build).flatMap(subdirs).filter((dir) => UNIT_DIR.test(path.basename(dir))) : []) {
    try {
      const { used, bytes } = unitUse(unit);
      if (!(now - used >= maxAgeMs)) {
        pruned.kept += 1;
        continue;
      }
      removeTree(unit, { retries: 3 });
      pruned.freed += bytes;
      pruned.removed += 1;
    } catch {
      pruned.kept += 1;
    }
  }
  return pruned;
}

const USAGE = `usage: node scripts/prune-target.mjs [--hours <n>] [--target <dir>]

Removes the cargo unit folders under <target>/debug/build that no build used
for <n> hours (default 2) and prints what it freed. <target> defaults to
$CARGO_TARGET_DIR, else ./target. See docs/contributing/workflow.md#low-disk.
`;

export function prune(argv, env = process.env, cwd = process.cwd()) {
  const { values } = parseArgs({ args: argv, options: { hours: { type: "string", default: "2" }, target: { type: "string" } } });
  const hours = Number(values.hours);
  if (!(hours >= 0)) throw new Error(`--hours takes a non-negative number, got '${values.hours}'`);
  const build = path.join(path.resolve(cwd, values.target ?? env.CARGO_TARGET_DIR ?? "target"), "debug", "build");
  const { freed, removed, kept } = pruneBuild(build, hours * 3600e3);
  return `prune: freed ${(freed / 2 ** 30).toFixed(1)} GiB by removing ${removed} unit folders unused for ${hours} h under ${build}; kept ${kept}`;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  try {
    process.stdout.write(`${prune(process.argv.slice(2))}\n`);
  } catch (error) {
    process.stderr.write(`${error.message}\n${USAGE}`);
    process.exit(2);
  }
}
