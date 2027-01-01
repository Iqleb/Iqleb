#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { protectedOffenders } from "./protected-paths.mjs";
import { lockedOffenders } from "./locked-tests.mjs";

const MAX_BYTES = 1024 * 1024;
const ALLOWLIST = ".agents/policy/large-file-allowlist.txt";
const BANNED_DIRECTORY = /^(target|target-.*|node_modules|dist)$/i;
const BANNED_NAME = /^(target|node_modules|dist)$/i;
const BANNED_SUFFIX = /\.(rlib|rmeta|so|dylib|dll|exe|pdb|o|a)$/i;
const SUBMODULE_MODE = "160000";

function git(args, input) {
  const env = { ...process.env };
  if (process.env.IQLEB_STAGED_INDEX) env.GIT_INDEX_FILE = process.env.IQLEB_STAGED_INDEX;
  return execFileSync("git", args, { encoding: "utf8", input, env, maxBuffer: 1 << 28, stdio: ["pipe", "pipe", "pipe"] });
}

function addedBlobs(base) {
  const raw = git(["diff", "--raw", "--no-abbrev", "-z", "--no-renames", "--diff-filter=AM", ...(base ? [`${base}...HEAD`] : ["--cached"])]);
  const tokens = raw.split("\0");
  const entries = new Map();
  for (let i = 0; i + 1 < tokens.length; i += 2) {
    const [, mode, , sha] = tokens[i].trim().split(/\s+/);
    if (mode !== SUBMODULE_MODE) entries.set(tokens[i + 1], sha);
  }
  return entries;
}

function blobSizes(shas) {
  const lines = git(["cat-file", "--batch-check=%(objectsize)"], shas.map((sha) => `${sha}\n`).join("")).split("\n");
  return new Map(shas.map((sha, i) => {
    if (!/^\d+$/.test(lines[i])) throw new Error(`cannot read the size of object ${sha}: ${lines[i]}`);
    return [sha, Number(lines[i])];
  }));
}

function allowlisted(root) {
  try {
    return new Set(fs.readFileSync(path.join(root, ALLOWLIST), "utf8").split("\n").map((line) => line.trim()));
  } catch {
    return new Set();
  }
}

function offenders(root, base) {
  const entries = addedBlobs(base);
  const sizes = blobSizes([...new Set(entries.values())]);
  const allowed = allowlisted(root);
  const found = [];
  for (const [file, sha] of entries) {
    const segments = file.split("/");
    const name = segments.pop();
    if (segments.some((segment) => BANNED_DIRECTORY.test(segment)) || BANNED_NAME.test(name) || BANNED_SUFFIX.test(name)) {
      found.push(`${file}: build output or dependency path; unstage it (git rm --cached) and ignore it`);
    } else if (sizes.get(sha) > MAX_BYTES && !allowed.has(file)) {
      found.push(`${file}: ${sizes.get(sha)} bytes exceeds ${MAX_BYTES}; keep it out of git or add the path to ${ALLOWLIST}`);
    }
  }
  return found;
}

function main(argv) {
  let base;
  if (argv.length === 2 && argv[0] === "--base") {
    base = argv[1];
  } else if (argv.length) {
    process.stderr.write("usage: node scripts/ci/staged-guard.mjs [--base <commit-ish>]\n");
    return 2;
  }
  try {
    const root = git(["rev-parse", "--show-toplevel"]).trim();
    const found = [...offenders(root, base), ...protectedOffenders(git, base), ...lockedOffenders(git, base)];
    if (!found.length) return 0;
    process.stderr.write(`STAGED GUARD FAILED:\n${found.map((line) => `  ${line}\n`).join("")}`);
    return 1;
  } catch (error) {
    process.stderr.write(`STAGED GUARD ERROR: ${String(error.stderr || error.message).trim()}\n`);
    return 1;
  }
}

process.exitCode = main(process.argv.slice(2));
