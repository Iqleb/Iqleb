#!/usr/bin/env node

import { execFileSync } from "node:child_process";
import fs from "node:fs";

const MAX_BYTES = 4 * 1024 * 1024;
const ALLOWLIST = ".agents/policy/conflict-marker-allowlist.txt";
const USAGE = `usage: node scripts/ci/conflict-markers.mjs [--base <ref>] | --staged

Refuses unresolved merge-conflict markers in the files a branch changed.
--base <ref>  files changed by HEAD against the merge base with <ref> (default origin/main)
--staged      files staged in the index, read from the index

A marker is a line that is exactly seven '<' or seven '>' characters, optionally
followed by a space and a label, or exactly seven '=' characters. A line of
seven '=' is also a Markdown setext heading underline, so it is reported only
when the same file also has a seven-'<' line and a seven-'>' line. Binary files
and files over 4 MiB are skipped. Paths listed in ${ALLOWLIST}
(one per line) are skipped. Exit 1 when a marker is found.
`;

const args = process.argv.slice(2);
const staged = args[0] === "--staged" && args.length === 1;
const base = args[0] === "--base" && args.length === 2 ? args[1] : args.length === 0 ? "origin/main" : null;
if (!staged && base === null) {
  process.stderr.write(USAGE);
  process.exit(2);
}

const env = { ...process.env };
if (process.env.IQLEB_STAGED_INDEX) env.GIT_INDEX_FILE = process.env.IQLEB_STAGED_INDEX;
const git = (gitArgs) => execFileSync("git", gitArgs, { env, maxBuffer: 1 << 30, stdio: ["ignore", "pipe", "pipe"] });

const refuse = (message) => {
  console.error(`conflict-markers: ${message}`);
  process.exit(2);
};
const probe = (gitArgs) => {
  try {
    return git(gitArgs).toString("utf8").trim();
  } catch {
    return null;
  }
};

let listing;
try {
  listing = git(staged ? ["diff", "--cached", "--name-only", "--no-renames", "-z"] : ["diff", "--name-only", "--no-renames", "-z", `${base}...HEAD`]);
} catch (error) {
  const reason = String(error.stderr || error.message).trim().replace(/\s+/g, " ");
  const fix =
    !staged && probe(["rev-parse", "--verify", "--quiet", `${base}^{commit}`]) === null
      ? `fetch it, for example 'git fetch origin ${base.replace(/^origin\//, "")}'`
      : probe(["rev-parse", "--is-shallow-repository"]) === "true"
        ? "the clone is shallow, run 'git fetch --unshallow'"
        : "check the ref and the repository";
  refuse(`cannot compute the changed files against ${staged ? "the index" : base}: ${reason}; ${fix}`);
}
const files = listing.toString("utf8").split("\0").filter(Boolean);
const allowed = new Set(fs.existsSync(ALLOWLIST) ? fs.readFileSync(ALLOWLIST, "utf8").split("\n").filter(Boolean) : []);

const isMarker = (line) => /^(<{7}|>{7})( .*)?$/.test(line) || line === "=======";

let checked = 0;
let found = 0;
for (const file of files) {
  if (allowed.has(file)) continue;
  let content;
  try {
    content = git(["show", `${staged ? "" : "HEAD"}:${file}`]);
  } catch {
    continue;
  }
  if (content.length > MAX_BYTES) {
    console.error(`conflict-markers: skipped ${file} (${content.length} bytes, over the 4 MiB cap)`);
    continue;
  }
  if (content.includes(0)) continue;
  checked += 1;
  const hits = content
    .toString("utf8")
    .split("\n")
    .map((line, index) => ({ line: line.replace(/\r$/, ""), number: index + 1 }))
    .filter(({ line }) => isMarker(line));
  const opens = hits.some(({ line }) => line.startsWith("<<<<<<<"));
  const closes = hits.some(({ line }) => line.startsWith(">>>>>>>"));
  for (const { line, number } of hits) {
    if (line === "=======" && !(opens && closes)) continue;
    found += 1;
    console.log(`${file}:${number}: conflict marker ${JSON.stringify(line)}`);
  }
}

if (found > 0) {
  console.error(`conflict-markers: ${found} marker line(s) in ${checked} file(s) checked; resolve them or list the path in ${ALLOWLIST}`);
  process.exit(1);
}
console.log(`conflict-markers: ${checked} file(s) checked`);
