#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";

const USAGE = `usage: node scripts/ci/withheld-check.mjs --text <file|-> [--withheld]
       node scripts/ci/withheld-check.mjs --names --staged
       node scripts/ci/withheld-check.mjs --mark | --unmark

--text reads an issue body, PR body, change fragment, commit message or verifier
comment. When it refers to a withheld issue ("details withheld" or SECURITY.md),
or --withheld is given, it prints one "line <n>: <text>" per line that holds a
figure, a recipe or a measurement on stderr; exit 0 when there is none or the
text is not about a withheld issue, 1 when there is any, 2 on a usage error.
--names --staged prints one "name <file>:<line>: <name> (<reason>)" per added test or
fixture name with a figure, a hex constant or a word of the per-worktree deny
list. In a merge it skips a name that a pushed merged commit has at the same place.
--mark and --unmark create and remove the per-worktree flag the Git hooks
read. Makes no network call.
Policy: docs/contributing/withheld-issues.md`;
const FLAG = "iqleb-withheld";
const DENY = "iqleb-withheld-deny";
const MARKER = /details withheld|(?<![\w-][\/\\]|[\w.-])SECURITY\.md|\/blob\/[^/\s]+\/SECURITY\.md/i;
const ISSUE_REF = /#\d+\b/g;
const SUMMARY_STEP = /^\s*(?:(?:PASS|FAIL|SKIP|WARN)\s{2}|slowest:)/;
const SHA = "[0-9a-f]{40}";
const EVIDENCE_FIELD = new RegExp(
  `^- (?:Host: (?:(?:Linux|Darwin|FreeBSD|(?:MINGW(?:32|64)|MSYS|CYGWIN)_NT-[\\d.-]+) \\d+\\.\\d+[\\w.+-]*|\\(unavailable\\)), \\d+ CPUs, euid \\d+|(?:Head|Tree): ${SHA}|Base: ${SHA} \\((?:origin/main, merged: yes|preflight base, origin/main ${SHA} not merged)\\)|Base lag: \\d+ commits, \\d+ overlapping files \\(\\.rs or manifest overlap: (?:yes|no); merge-check passed: (?:yes|no)\\))$`,
);
const LEAKS = [
  /\d[\d.,_]*\s*(?:[KMGT]i?B|bytes?|ms|s|seconds?|x|times|levels?)\b/i,
  /\b\d+-fold\b/i,
  /\bRSS\b.*\d|\d.*\bRSS\b/,
  /\b(?:reproduced|measured)\b.*\d|\d.*\b(?:reproduced|measured)\b/i,
  /\bcrafted\b/i,
  /\bpython3?\s+-c\b|\/dev\/(?:zero|urandom)|["']\s*\*\s*\d/,
  /\b0x[0-9a-f]{4,}\b|(?<!comment )\b\d{5,}\b|\b\d{1,3}(?:,\d{3}){2,}\b/i,
];

export const isWithheld = (text) => MARKER.test(text);

const UNIT = "(?:[kmgt]i?b|bytes?|ms|s|secs?|seconds?|x|times|levels?|fold)";
const NAME_LEAKS = [
  ["size, time or ratio unit", new RegExp(`(?<![a-z0-9])\\d+[\\s_-]*${UNIT}(?![a-z0-9])`, "i")],
  ["hex constant", /(?<![a-z0-9])0x[0-9a-f]{4,}/i],
  ["five or more digits", /\d{5,}/],
];
const NAME_PATH = /tests|\.test\.|fixtures|mockdata/;

const gitPath = (cwd, name) =>
  path.resolve(cwd, execFileSync("git", ["rev-parse", "--git-path", name], { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim());

export const mark = (cwd) => {
  const file = gitPath(cwd, FLAG);
  fs.writeFileSync(file, "");
  return file;
};

export const unmark = (cwd) => {
  const file = gitPath(cwd, FLAG);
  fs.rmSync(file, { force: true });
  return file;
};

export function check(text, { force = false } = {}) {
  if (!force && !isWithheld(text)) return [];
  return text
    .split("\n")
    .map((line, index) => [index + 1, line.trim()])
    .filter(([, line]) => !SUMMARY_STEP.test(line) && !EVIDENCE_FIELD.test(line) && LEAKS.some((leak) => leak.test(line.replace(ISSUE_REF, "#"))))
    .map(([number, line]) => `line ${number}: ${line}`);
}

const names = (line) => [line.match(/\bfn\s+(\w+)/)?.[1], line.match(/\b(?:test|it)\(\s*(["'`])(.*?)\1/)?.[2]].filter((name) => name !== undefined);

export function checkNames(cwd) {
  const git = (...args) => {
    const env = { ...process.env };
    if (env.IQLEB_STAGED_INDEX) env.GIT_INDEX_FILE = env.IQLEB_STAGED_INDEX;
    return execFileSync("git", args, { cwd, env, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
  };
  const denyFile = gitPath(cwd, DENY);
  const deny = (fs.existsSync(denyFile) ? fs.readFileSync(denyFile, "utf8").split("\n") : []).map((word) => word.trim().toLowerCase()).filter((word) => word !== "" && !word.startsWith("#"));
  const reasons = (name) => [...NAME_LEAKS.filter(([, leak]) => leak.test(name)).map(([reason]) => reason), ...(deny.some((word) => name.toLowerCase().includes(word)) ? ["deny list word"] : [])];
  const added = (base) => {
    const found = [];
    const flag = (file, line, name) => {
      const why = reasons(name);
      if (why.length > 0) found.push(`name ${file}:${line}: ${name} (${why.join(", ")})`);
    };
    for (const file of git("diff", "--cached", "--name-only", "--diff-filter=A", "--no-renames", "-z", ...base).split("\0").filter(Boolean)) {
      if (NAME_PATH.test(file)) flag(file, 0, file);
    }
    let file = "";
    let at = 0;
    for (const line of git("diff", "--cached", "-U0", "--no-color", "--no-renames", "--diff-filter=AM", ...base).split("\n")) {
      if (line.startsWith("+++ ")) file = line.slice(4).replace(/^b\//, "");
      else if (line.startsWith("@@")) at = Number(line.match(/\+(\d+)/)[1]);
      else if (line.startsWith("+")) {
        if (NAME_PATH.test(file)) for (const name of names(line)) flag(file, at, name);
        at++;
      }
    }
    return found;
  };
  const mergeFile = gitPath(cwd, "MERGE_HEAD");
  const merging = fs.existsSync(mergeFile)
    ? fs.readFileSync(mergeFile, "utf8").trim().split("\n")
    : process.env.IQLEB_PRE_MERGE === "1"
      ? Object.keys(process.env).filter((name) => /^GITHEAD_[0-9a-f]{40,64}$/.test(name)).map((name) => name.slice("GITHEAD_".length))
      : [];
  const merged = merging.filter((head) => git("for-each-ref", "--count=1", "--contains", head, "refs/remotes/origin") !== "");
  return merged.reduce((found, head) => {
    const alsoNew = added([head]);
    return found.filter((name) => alsoNew.includes(name));
  }, added([]));
}

function main() {
  try {
    const { values } = parseArgs({
      options: { text: { type: "string" }, withheld: { type: "boolean" }, names: { type: "boolean" }, staged: { type: "boolean" }, mark: { type: "boolean" }, unmark: { type: "boolean" } },
    });
    const modes = [values.text !== undefined, values.names === true, values.mark === true, values.unmark === true].filter(Boolean).length;
    if (modes !== 1 || (values.names === true) !== (values.staged === true)) {
      process.stderr.write(`exactly one of --text, --names --staged, --mark and --unmark is required\n${USAGE}\n`);
      process.exit(2);
    }
    if (values.mark || values.unmark) {
      process.stdout.write(`withheld-check: ${values.mark ? "marked" : "unmarked"} ${(values.mark ? mark : unmark)(process.cwd())}\n`);
      return;
    }
    const defects = values.names
      ? checkNames(process.cwd())
      : check(fs.readFileSync(values.text === "-" ? 0 : values.text, "utf8"), { force: values.withheld === true });
    if (defects.length > 0) {
      process.stderr.write(`${defects.join("\n")}\n`);
      process.exit(1);
    }
    process.stdout.write("withheld-check: ok\n");
  } catch (error) {
    process.stderr.write(`${String(error.stderr || error.message).trim()}\n${USAGE}\n`);
    process.exit(2);
  }
}

if (process.argv[1] && fs.realpathSync(process.argv[1]) === import.meta.filename) main();
