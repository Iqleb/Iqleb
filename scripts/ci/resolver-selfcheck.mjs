#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { parseArgs } from "node:util";
import { check as bodyDefects, flagsFromFiles } from "./pr-body-check.mjs";
import { usesContract } from "./pr-contract.mjs";
import { field, kindField, section, summaryLines } from "./pr-body-parse.mjs";
import { check as withheldDefects, isWithheld } from "./withheld-check.mjs";

const USAGE = `usage: node scripts/ci/resolver-selfcheck.mjs --body <file> [--base origin/main] [--upstream <ref>] [--withheld] [--root <dir>] [--alloc-cmd "<command>"] [--no-evidence]

Runs the mechanical verifier findings on the pushed head before REVIEW_READY.
Prints PASS <check>, FAIL <check>: <detail> or REVIEW <file>:<line>: <text>,
then "RESOLVER SELFCHECK: pass (<n> review items)" or "fail". Exit 0 on pass,
1 on fail, 2 on a usage error. Makes no network call. A bullet under Claims,
Where else, Falsifying scenario or a Tests heading may not run on Linux, macOS or WSL or use the
network, and a differential may not be older than a core/src or
iqleb-image/src file the PR changed after it.`;
const CLAIM = /\b(?:before (?:any|all|every)|only|any|every|never|always|at most|at least|exactly|unreachable|upper bound)\b|~?\d+ ?(?:s|ms|x)\b/i;
const OFF_HOST = /\b(?:on|under|in) (?:Linux|macOS|WSL2?)\b|\b(?:Linux|macOS|WSL2?)-only\b|`\s*(?:gh [a-z][\w-]*|curl|wget|Invoke-(?:WebRequest|RestMethod))\s|^[^`]*https?:\/\/[^`]*$|(?<![\w-])live\s+(?:[\w-]+\s+){0,2}`|`[^`]+`\s+(?:[\w-]+\s+){0,3}live(?![\w-])|(?<![\w-])live (?:GitHub|network)\b/i;
const CLAIM_SECTION = /^(?:claims|where else|falsifying scenario|tests\b.*)$/i;
const TEST_NAME = /^\+\s*(?:(?:pub )?(?:async )?fn |#\[test\]|test\(|it\()/;
const TEST_FILE = /tests|\.test\./;
const MATCH_ARM = /^\s*[\w:"'(_|&*.,\s]+?(?:\s+if\s.+?)?\s*=>(?:\s|$)/;
const ISSUE = /\b(?:closes|fixes|resolves|refs)\s+#(\d+)/i;
const SURVIVOR_BLOCK = /^```mutation-sweep-v1\n([\s\S]*?)\n```/m;
const SOURCE_PATH = /^(?:core|iqleb-image)\/src\//;
const MARKER_LINE = "details withheld\n";

function git(root, args) {
  const result = spawnSync("git", args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 30 });
  if (result.status !== 0) throw new Error(`git ${args.join(" ")}: ${result.stderr.trim()}`);
  return result.stdout;
}

function addedLines(root, range, pathspec) {
  const lines = [];
  let file = "";
  let at = 0;
  for (const line of git(root, ["diff", "-U0", "--no-color", "--no-renames", range, "--", ...pathspec]).split("\n")) {
    if (line.startsWith("+++ ")) file = line.slice(4).replace(/^b\//, "");
    else if (line.startsWith("@@")) at = Number(line.match(/\+(\d+)/)[1]);
    else if (line.startsWith("+")) lines.push({ file, line: at++, text: line });
  }
  return lines;
}

function proseLines(body) {
  let fenced = false;
  return body.split("\n").flatMap((text, index) => {
    if (text.startsWith("```")) fenced = !fenced;
    return fenced || text.startsWith("```") ? [] : [{ file: "PR body", line: index + 1, text }];
  });
}

function headChecks(body, root, head, upstream, evidence) {
  const out = [];
  const tip = git(root, ["rev-parse", upstream]).trim();
  if (tip !== head) out.push(`HEAD ${head} is not the upstream tip ${tip}; push first`);
  if (git(root, ["status", "--porcelain"]).trim() !== "") out.push("the work tree is not clean");
  if (!evidence) return out;
  const covers = (sha) => sha !== undefined && head.startsWith(sha.toLowerCase());
  const stated = field(body, "Head");
  if (!covers(stated)) out.push(`Evidence Head ${stated} is not HEAD ${head}`);
  const base = field(body, "Base");
  if (/^[0-9a-f]{40}$/i.test(base ?? "") && spawnSync("git", ["merge-base", "--is-ancestor", base, head], { cwd: root }).status !== 0) out.push(`Evidence Base ${base} is not an ancestor of HEAD ${head}; merge origin/main into the branch, then rerun cargo xtask preflight --merged and cargo xtask pr-evidence`);
  const summary = summaryLines(body)?.find((line) => /^HEAD\s/.test(line))?.split(/\s+/)[1];
  if (!covers(summary)) out.push(`preflight summary HEAD ${summary} is not HEAD ${head}`);
  return out;
}

function withheldChecks(body, root, range, forced) {
  const issue = body.match(ISSUE)?.[1];
  const fragmentPath = issue === undefined ? undefined : path.join(root, "docs", "changes", `issue-${issue}.md`);
  const fragment = fragmentPath !== undefined && fs.existsSync(fragmentPath) ? fs.readFileSync(fragmentPath, "utf8") : "";
  if (!forced && !isWithheld(body) && !isWithheld(fragment)) return null;
  const names = addedLines(root, range, ["*"]).filter((added) => TEST_FILE.test(added.file) && TEST_NAME.test(added.text)).map((added) => added.text.slice(1)).join("\n");
  const sources = [["PR body", body], [`docs/changes/issue-${issue}.md`, fragment], ["commit messages", git(root, ["log", range.replace("...", ".."), "--format=%B"])], ["test names", names]];
  return sources.flatMap(([label, text]) => withheldDefects(MARKER_LINE + text).map((defect) => `${label}: ${defect.replace(/^line (\d+)/, (_, n) => `line ${n - 1}`)}`));
}

function allocChecks(root, command) {
  const [program, ...args] = command.split(/\s+/);
  const run = (extra) => spawnSync(program, [...args, ...extra], { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 1 << 30 });
  const lint = run([]);
  if (lint.status === 0) return [];
  if (lint.error) return [`${command} did not run: ${lint.error.message}`];
  const entry = (line) => line.split("  # ")[0];
  const listed = fs.readFileSync(path.join(root, ".agents/policy/alloc-lint-allowlist.txt"), "utf8").split("\n").filter((line) => line !== "" && !line.startsWith("#"));
  const sites = run(["--print"]).stdout.split("\n").filter((line) => line !== "" && !line.startsWith("#"));
  const have = new Set(listed.map(entry));
  const found = new Set(sites.map(entry));
  const defects = [
    ...sites.filter((line) => !have.has(entry(line))).map((line) => `unlisted site, add to the allowlist: ${line}`),
    ...listed.filter((line) => !found.has(entry(line))).map((line) => `stale allowlist entry, remove: ${line}`),
  ];
  return defects.length > 0 ? defects : [`${command} exited ${lint.status}: ${lint.stderr.trim()}`];
}

function survivorChecks(body) {
  const match = body.match(SURVIVOR_BLOCK);
  if (match === null) return [];
  let entries;
  try {
    entries = JSON.parse(match[1]);
  } catch {
    return [];
  }
  const removed = new Set((body.match(/^[\s>*-]*\*{0,2}Removed mutants\*{0,2}:\*{0,2}[ \t]*(.*)$/im)?.[1] ?? "").split(/[\s,`*]+/).filter(Boolean));
  const lines = proseLines(body).map(({ text }) => text);
  return entries.filter((entry) => entry?.verdict === "survived" && !removed.has(entry.id)).flatMap((entry) => {
    const word = new RegExp(`(?<![\\w-])${entry.id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?![\\w-])`);
    const text = lines.filter((line) => word.test(line)).join("\n");
    if (/\btest:\s*[`\w]/i.test(text)) return [];
    const equivalent = text.match(/\bequivalent:\s*([^|;\n]*\S)/i);
    const outside = [...text.matchAll(/\boutside:\s*([^|\n]*)/gi)].flatMap((found) => found[1].split(";")).filter((item) => item.replace(/[`*\s.]/g, "") !== "");
    if (equivalent === null) return [`survivor ${entry.id} has neither \`test: <id>\` nor \`equivalent: <input class>\``];
    return outside.length === 3 ? [] : [`survivor ${entry.id} has ${outside.length} \`outside:\` inputs separated by \`;\`, needs 3`];
  });
}

function claimBullets(body) {
  let heading = "";
  let level = 0;
  let fenced = false;
  return body.split("\n").flatMap((line) => {
    const depth = line.match(/^(#+)\s/)?.[1].length;
    if (/^\s*(?:```|~~~)/.test(line)) fenced = !fenced;
    else if (!fenced && depth !== undefined && (level === 0 || depth <= level)) [heading, level] = [line.replace(/^#+\s*/, "").trim(), depth];
    return !fenced && CLAIM_SECTION.test(heading) && /^\s*[-*]\s+\S/.test(line) ? [{ heading, line }] : [];
  });
}

function claimChecks(body, root, range) {
  const docs = addedLines(root, range, [":(glob)docs/**/*.md"]).map((added) => ({ ...added, text: added.text.slice(1) }));
  const claims = section(body, "claims");
  const prose = proseLines(body).filter(({ text }) => !text.trimStart().startsWith("|") && !/^#+\s/.test(text));
  const claimsLines = new Set((claims ?? "").split("\n"));
  const flagged = [...docs, ...prose.filter(({ text }) => !claimsLines.has(text))].filter(({ text }) => CLAIM.test(text));
  const bullets = (claims ?? "").split("\n").filter((line) => /^\s*[-*]\s+\S/.test(line));
  return { flagged, missing: flagged.length > 0 && bullets.length === 0 && !usesContract(body), offHost: claimBullets(body).filter(({ line }) => OFF_HOST.test(line)) };
}

function differentialChecks(body, root, head, files) {
  const run = kindField(body, "Run on", "differential")?.split(/\s+/)[0].toLowerCase();
  if (run === undefined || !/^[0-9a-f]{8,40}$/.test(run) || head.startsWith(run)) return [];
  const since = spawnSync("git", ["log", "--no-merges", "--first-parent", "--name-only", "--format=", `${run}..HEAD`], { cwd: root, encoding: "utf8", maxBuffer: 1 << 30 });
  if (since.status !== 0) return [];
  const stale = [...new Set(since.stdout.split("\n"))].filter((file) => SOURCE_PATH.test(file) && !TEST_FILE.test(file) && files.includes(file));
  if (stale.length === 0) return [];
  return [`Run on (differential) ${run} is older than ${stale.length} conversion source file${stale.length === 1 ? "" : "s"} this PR changed after it (${stale.slice(0, 3).join(" ")}${stale.length > 3 ? " ..." : ""}); run the differential again on the head`];
}

function armLines(root, range) {
  return addedLines(root, range, ["*.rs"]).filter(({ file, text }) => !TEST_FILE.test(file) && MATCH_ARM.test(text.slice(1))).map((added) => ({ ...added, text: `match arm touched, name one test for it or say why arms share a path: ${added.text.slice(1).trim()}` }));
}

function hygieneChecks(root, base) {
  const script = path.join(root, "scripts/ci/test-hygiene.mjs");
  if (!fs.existsSync(script)) return [];
  const result = spawnSync("node", [script, "--base", base], { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
  return result.status === 0 ? [] : `${result.stdout}${result.stderr}`.split("\n").filter(Boolean);
}

export function selfcheck(body, { root = ".", base = "origin/main", upstream = "@{u}", withheld = false, allocCmd = "cargo xtask alloc-lint", evidence = true }) {
  const head = git(root, ["rev-parse", "HEAD"]).trim();
  const range = `${base}...HEAD`;
  const files = git(root, ["diff", "--name-only", "--no-renames", range]).split("\n").filter(Boolean);
  const out = [];
  let failed = false;
  let review = 0;
  const report = (name, defects) => {
    if (defects === null) return out.push(`PASS ${name} (not applicable)`);
    if (defects.length === 0) return out.push(`PASS ${name}`);
    failed = true;
    out.push(...defects.map((defect) => `FAIL ${name}: ${defect}`));
  };
  report("head", headChecks(body, root, head, upstream, evidence));
  report("body", bodyDefects(body, { head, base: git(root, ["rev-parse", base]).trim(), root, ...flagsFromFiles(body, files), evidence }));
  report("withheld", withheldChecks(body, root, range, withheld));
  if (allocCmd === "") out.push("SKIP alloc-lint");
  else report("alloc-lint", files.some((file) => SOURCE_PATH.test(file)) ? allocChecks(root, allocCmd) : null);
  const claims = claimChecks(body, root, range);
  report("claims", [...(claims.missing ? [`${claims.flagged.length} flagged sentences and the body has no \`## Claims\` bullet naming the command that fails if each is false`] : []), ...claims.offHost.map(({ heading, line }) => `a bullet under \`## ${heading}\` needs Linux, macOS, WSL or the network, which a reviewer may not have; move it to \`## ${usesContract(body) ? "Risks and coverage gaps" : "Not exercised"}\`: ${line.trim().slice(0, 120)}`)]);
  report("differential", differentialChecks(body, root, head, files));
  report("survivors", survivorChecks(body));
  for (const { file, line, text } of claims.flagged) out.push(`REVIEW ${file}:${line}: ${text.trim()}`), review++;
  for (const { file, line, text } of armLines(root, range)) out.push(`REVIEW ${file}:${line}: ${text}`), review++;
  for (const text of hygieneChecks(root, base)) out.push(`REVIEW test-hygiene: ${text}`), review++;
  out.push(`RESOLVER SELFCHECK: ${failed ? "fail" : "pass"} (${review} review items)`);
  return { failed, lines: out };
}

function main() {
  let values;
  try {
    ({ values } = parseArgs({ options: { body: { type: "string" }, base: { type: "string" }, upstream: { type: "string" }, withheld: { type: "boolean" }, "no-evidence": { type: "boolean" }, root: { type: "string" }, "alloc-cmd": { type: "string" } } }));
  } catch (error) {
    process.stderr.write(`${error.message}\n${USAGE}\n`);
    process.exit(2);
  }
  if (values.body === undefined) {
    process.stderr.write(`--body is required\n${USAGE}\n`);
    process.exit(2);
  }
  let result;
  try {
    result = selfcheck(fs.readFileSync(values.body, "utf8"), { root: values.root, base: values.base, upstream: values.upstream, withheld: values.withheld, allocCmd: values["alloc-cmd"], evidence: !values["no-evidence"] });
  } catch (error) {
    process.stderr.write(`${error.message}\n`);
    process.exit(2);
  }
  process.stdout.write(`${result.lines.join("\n")}\n`);
  process.exit(result.failed ? 1 : 0);
}

if (process.argv[1] && fs.realpathSync(process.argv[1]) === import.meta.filename) main();
