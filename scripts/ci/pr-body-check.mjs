#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import { parseArgs } from "node:util";
import { headingSlugs, slugify } from "./docs-lint.mjs";
import { inlineCodeTokens, issueRefFindings, pathDefect, seeHeadingDefects, treeDefects } from "./path-claims.mjs";
import { RUN_PATH, READER_PATH, contractDefects, contractFlags, usesContract } from "./pr-contract.mjs";
import { attributionDefects } from "./pr-body-attribution.mjs";
import { parseBlock, sweepDefects } from "./pr-body-sweep.mjs";
import { check as withheldDefects } from "./withheld-check.mjs";
import { CLOSING_KEYWORD, FULL, proseClosingRefs, PREFIX, RUN_KINDS, RUN_PREFIX, field, kindField, section, summaryLines } from "./pr-body-parse.mjs";

const USAGE = `usage: node scripts/ci/pr-body-check.mjs --body <file|-> --head <sha> [--base <sha>] [--files <file|->] [--rust] [--runs] [--readers] [--pending] [--root <dir>]

Reads a PR body and prints one line per defect on stderr; exit 0 when there is
none, 1 when there is any, 2 on a usage error. Makes no network call.
--files names the changed paths, one per line, and implies --rust, --runs and
--readers from them; a flag given on the command line is never turned off.
A body with a Behavior and scope, Falsifying scenario or Risks and coverage gaps
heading follows the short contract, and --files then also decides which native,
fixture, negative-control and differential evidence it needs. Any other body
follows the older rules.
--root is the work tree at the PR head (default .) that the Where else paths and names are checked against.
--pending checks a body whose Evidence block and sweep results are still to come,
for example before the preflight ran.
An Evidence Base that is not --base is tolerated, printed and not counted when
the head descends from it and either the PR's paths (--files, else
git diff --name-only <base>...<head>) share none with <evidence>..<base> or the
body has one "- Base lag:" line with 0 overlapping files or merge-check passed: yes.`;
const VERDICT_NO = /^PREFLIGHT ON THE FINAL HEAD: NO\b.*/m;
const CRITERION_LINE = /criteri/i;
const UNMET_PHRASE = /\b(?:unmet|not met|re-?scoped|deferred|out of scope|separate issue|orchestrator(?:'s)? (?:decision|rule)s?|decision rules?)\b/i;
const FILES_SINCE = /^(?:none\b.*|\d+ files?, .+)$/i;
const DIGEST = /^[0-9a-f]{16,}$/i;
const RUN_LINE_WITHOUT_KIND = /^[\s>*-]*\*{0,2}Run on\*{0,2}:/im;
const MOVE_IDENTICAL = /^[\s>*`-]*MOVE PROOF: IDENTICAL\b/m;
const SWEEP_VERDICTS = new Set(["killed", "survived", "timeout"]);
const SWEEP_NOT_APPLICABLE = /^[\s>*-]*\*{0,2}Mutation sweep\*{0,2}:\*{0,2}[\s*]*not applicable[ \t]+[-\u2013\u2014][ \t]+(\S.*)$/im;
const SWEEP_REASON_MIN = 20;
const TABLE_ROW = /^\s*\|.*\|\s*$/gm;
const COMPILE_ERROR_CELL = /^[\s*`_]*compile-error\b/i;
const CELL_DISCARDED = /\b(?:invalid|removed)\b/i;
const BASE_LAG = "- Base lag: ";
const BASE_LAG_FORM = /^\+?\d+ commits, \+?(\d+) overlapping files \(\.rs or manifest overlap: (?:(?!; merge-check passed: )[^])*; merge-check passed: (yes|no)\)$/;

function gitLines(root, args) {
  const result = spawnSync("git", args, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 1 << 30 });
  return result.status === 0 ? result.stdout.split("\0").filter(Boolean) : null;
}

function baseLagAccepts(body) {
  const lines = body.split(/\r?\n/).filter((line) => line.startsWith(BASE_LAG));
  if (lines.length !== 1) return false;
  const match = lines[0].slice(BASE_LAG.length).match(BASE_LAG_FORM);
  return match !== null && (Number(match[1]) === 0 || match[2] === "yes");
}

function evidenceBaseStatus(body, { evidence, base, head, files, root = "." }) {
  const prefix = `Evidence Base ${evidence} is not ${base}`;
  const refuse = (reason) => ({ tolerated: false, line: `${prefix}: not tolerated (${reason})` });
  if (gitLines(root, ["rev-parse", "--verify", "--quiet", "--end-of-options", `${evidence}^{commit}`]) === null) return refuse(`${evidence} is not a commit in ${root}`);
  if (gitLines(root, ["merge-base", "--is-ancestor", evidence, head]) === null) return refuse(`head ${head} does not descend from ${evidence}`);
  if (baseLagAccepts(body)) return { tolerated: true, line: `${prefix}: tolerated (head descends from it; the Base lag line has 0 overlapping files or merge-check passed: yes)` };
  const incoming = gitLines(root, ["diff", "--name-only", "-z", `${evidence}..${base}`]);
  const own = files ?? gitLines(root, ["diff", "--name-only", "-z", `${base}...${head}`]);
  if (incoming === null || own === null) return refuse(`git diff --name-only failed in ${root}`);
  const overlap = incoming.filter((file) => own.includes(file));
  if (overlap.length > 0) return refuse(`${evidence}..${base} changes ${overlap.length} of the PR's paths: ${overlap.join(" ")}; no Base lag line with 0 overlapping files or merge-check passed: yes`);
  return { tolerated: true, line: `${prefix}: tolerated (head descends from it; ${evidence}..${base} changes ${incoming.length} paths, none of the PR's ${own.length})` };
}

function notApplicable(body, kind) {
  return new RegExp(`^[\\s>*-]*\\*{0,2}${kind}\\*{0,2}:\\*{0,2}[\\s*]*not applicable`, "im").test(body);
}

function sweepRequired(body, evidence) {
  const block = parseBlock(body);
  if (block === null) return [];
  if (Array.isArray(block) && block.some((entry) => SWEEP_VERDICTS.has(entry?.verdict) || (!evidence && entry?.verdict === "not run"))) return [];
  if ((body.match(SWEEP_NOT_APPLICABLE)?.[1].trim().length ?? 0) >= SWEEP_REASON_MIN) return [];
  return [`no mutation-sweep-v1 block with a killed, survived or timeout entry and no "Mutation sweep: not applicable - <reason of at least ${SWEEP_REASON_MIN} characters>" line`];
}

function runDefects(body, head, required) {
  const defects = [];
  const anyKind = RUN_KINDS.some((kind) => kindField(body, "Run on", kind) !== undefined || notApplicable(body, kind));
  if (required && !anyKind && RUN_LINE_WITHOUT_KIND.test(body)) return [`Run on line has no (${RUN_KINDS.join("|")}) kind`];
  for (const kind of RUN_KINDS) {
    if (notApplicable(body, kind)) continue;
    const run = kindField(body, "Run on", kind)?.split(/\s+/)[0];
    if (run === undefined) {
      if (required) defects.push(`no Run on (${kind}) line (or a "${kind}: not applicable" line)`);
      continue;
    }
    if (!RUN_PREFIX.test(run)) defects.push(`Run on (${kind}) is not 8 to 40 hex digits: ${run}`);
    else if (!head.toLowerCase().startsWith(run.toLowerCase()) && !run.toLowerCase().startsWith(head.toLowerCase())) {
      const since = kindField(body, "Files since", kind);
      if (since === undefined) defects.push(`stale ${kind} evidence: run on ${run}, head is ${head}`);
      else if (!FILES_SINCE.test(since)) defects.push(`Files since (${kind}) is neither "none" nor "<n> files, <reason>": ${since}`);
    }
    if (kind === "corpus replay" && !DIGEST.test(kindField(body, "Digest", kind) ?? "")) defects.push("no Digest (corpus replay) line with a hex digest");
  }
  return defects;
}

function notExercised(body) {
  const match = body.match(/^#+\s*not exercised\s*$([\s\S]*?)(?=^#+\s|(?![\s\S]))/im);
  return match !== null && match[1].trim() !== "";
}

function closingDefects(body, contract) {
  const defects = [];
  const closes = CLOSING_KEYWORD.test(body);
  const undone = section(body, "left undone");
  const none = undone !== null && /^(?:[*_`-]*\s*)?none\.?[*_`]*$/i.test(undone);
  if (closes && undone === null && !contract) defects.push("Closes #N without a Left undone section (write `none` or list the follow-up issue numbers)");
  if (undone === "") defects.push("Left undone section is empty (write `none` or list the follow-up issue numbers)");
  if (undone && !none && !/#\d+/.test(undone)) defects.push("Left undone names no issue number");
  if (closes && undone && !none) defects.push("Closes #N although Left undone is not `none`; use Refs #N");
  for (const { number } of proseClosingRefs(body)) defects.push(`prose would close #${number} on merge: reword it or write Closes #${number} on its own line`);
  return defects;
}

function unmetDefects(body) {
  const defects = [];
  let fenced = false;
  let undone = false;
  for (const line of body.split("\n")) {
    if (line.startsWith("```")) fenced = !fenced;
    else if (fenced) continue;
    else if (/^#+\s/.test(line)) undone = /^#+\s*left undone\s*$/i.test(line);
    else if (!undone && CRITERION_LINE.test(line) && UNMET_PHRASE.test(line) && !/#\d+/.test(line)) {
      defects.push(`line says a criterion is unmet, deferred or re-scoped but names no issue number: ${line.trim()}`);
    }
  }
  return defects;
}

export function flagsFromFiles(body, files) {
  const paths = files.map((file) => file.trim().replaceAll("\\", "/"));
  const moved = MOVE_IDENTICAL.test(body);
  const applicable = contractFlags(paths);
  return {
    ...applicable,
    highRisk: !moved && applicable.highRisk,
    replay: !moved && applicable.replay,
    rust: !moved && paths.some((file) => file.endsWith(".rs")),
    runs: !moved && paths.some((file) => RUN_PATH.test(file)),
    readers: !moved && paths.some((file) => READER_PATH.test(file)),
  };
}

export function check(body, { head, base, rust = false, runs = false, readers = false, native = false, highRisk = false, replay = false, root, files, notes = [], evidence = true }) {
  const defects = evidence ? evidenceDefects(body, { head, base, root, files, notes }) : [];
  const verdict = body.match(VERDICT_NO);
  if (verdict) defects.push(verdict[0].trim());
  for (const row of body.match(TABLE_ROW) ?? []) {
    const marked = row.split(/(?<!\\)\|/).find((cell) => COMPILE_ERROR_CELL.test(cell));
    if (marked !== undefined && !CELL_DISCARDED.test(marked)) defects.push(`mutation row is a compile-error, not a kill; fix the mutant or mark the row removed: ${row.trim()}`);
  }
  const contract = usesContract(body);
  if (rust || (contract && highRisk)) defects.push(...sweepRequired(body, evidence));
  if (rust || runs) defects.push(...runDefects(body, head, runs && !contract));
  if (!contract && (readers || rust) && !section(body, "where else")) defects.push("no non-empty Where else section (name the sibling readers and writers searched for the same defect)");
  defects.push(...closingDefects(body, contract), ...unmetDefects(body), ...whereElseDefects(body, root ?? "."), ...sweepDefects(body, root, { pending: !evidence }));
  if (!contract && rust && section(body, "tests changed") === null) defects.push("no Tests changed section (write `none` or name each changed expectation and why)");
  if (contract) defects.push(...contractDefects(body, { native, readers, replay }));
  else if (!notExercised(body)) defects.push("no non-empty Not exercised section");
  defects.push(...withheldDefects(body).map((defect) => `withheld: ${defect}`));
  defects.push(...attributionDefects(body));
  return defects;
}

function evidenceDefects(body, { head, base, root, files, notes }) {
  const defects = [];
  const same = (sha, want) => FULL.test(sha) && sha.toLowerCase().startsWith(want.toLowerCase());
  const covers = (sha) => same(sha, head);
  const evidenceHead = field(body, "Head");
  if (evidenceHead === undefined) defects.push("no Head: line in the Evidence block");
  else if (!covers(evidenceHead)) defects.push(`Evidence Head ${evidenceHead} is not the PR head ${head}`);
  const tree = field(body, "Tree");
  if (tree === undefined || !FULL.test(tree)) defects.push(`Tree is ${tree === undefined ? "missing" : `not 40 hex digits: ${tree}`}`);
  const evidenceBase = field(body, "Base");
  if (evidenceBase === undefined || !FULL.test(evidenceBase)) defects.push(`Base is ${evidenceBase === undefined ? "missing" : `not 40 hex digits: ${evidenceBase}`}`);
  else if (base !== undefined && !same(evidenceBase, base)) {
    const status = evidenceBaseStatus(body, { evidence: evidenceBase, base, head, files, root });
    (status.tolerated ? notes : defects).push(status.line);
  }
  const summary = summaryLines(body);
  if (summary === null) defects.push("no preflight summary block (`=== preflight summary` or a `HEAD <sha>` line)");
  else {
    const summaryHead = summary.find((line) => /^HEAD\s/.test(line))?.split(/\s+/)[1];
    if (summaryHead === undefined) defects.push("preflight summary has no HEAD line");
    else if (!covers(summaryHead)) defects.push(`preflight summary HEAD ${summaryHead} is not the PR head ${head}`);
    for (const line of summary.filter((line) => /^FAIL\b/.test(line))) defects.push(`preflight summary has ${line.trim()}`);
  }
  return defects;
}

function whereElseDefects(body, root) {
  const text = section(body, "where else") ?? "";
  const tokens = inlineCodeTokens(text).map(({ token }) => token);
  const paths = [...new Set(tokens)].flatMap((token) => pathDefect(root, token) ?? []);
  const refs = issueRefFindings(root, text).findings.map(({ text: finding }) => `Where else: ${finding}`);
  const sees = seeHeadingDefects(text, headingSlugs(body), slugify, "the PR body").map(({ text: finding }) => `Where else ${finding}`);
  return [...paths.map((defect) => `Where else ${defect}`), ...treeDefects(root, tokens).map((token) => `Where else names '${token}' which is not in the tree`), ...refs, ...sees];
}

function whereElseReview(body, root) {
  return issueRefFindings(root, section(body, "where else") ?? "").review.map(({ text }) => `REVIEW Where else: ${text}`);
}

function usage(message) {
  process.stderr.write(`${message}\n${USAGE}\n`);
  process.exit(2);
}

function main() {
  let values;
  try {
    ({ values } = parseArgs({ options: { body: { type: "string" }, head: { type: "string" }, base: { type: "string" }, files: { type: "string" }, rust: { type: "boolean" }, runs: { type: "boolean" }, readers: { type: "boolean" }, pending: { type: "boolean" }, root: { type: "string" } } }));
  } catch (error) {
    usage(error.message);
  }
  if (values.body === undefined) usage("--body is required");
  if (values.head === undefined || !PREFIX.test(values.head)) usage("--head must be 12 to 40 hex digits");
  if (values.base !== undefined && !PREFIX.test(values.base)) usage("--base must be 12 to 40 hex digits");
  if (values.files === "-" && values.body === "-") usage("--body and --files cannot both read stdin");
  const text = fs.readFileSync(values.body === "-" ? 0 : values.body, "utf8");
  const files = values.files === undefined ? undefined : fs.readFileSync(values.files === "-" ? 0 : values.files, "utf8").split("\n");
  const derived = files === undefined ? {} : flagsFromFiles(text, files);
  const notes = [];
  let defects;
  try {
    defects = check(text, { head: values.head, base: values.base, rust: values.rust || derived.rust, runs: values.runs || derived.runs, readers: values.readers || derived.readers, native: derived.native, highRisk: derived.highRisk, replay: derived.replay, root: values.root, files: files?.map((file) => file.trim().replaceAll("\\", "/")).filter(Boolean), notes, evidence: !values.pending });
  } catch (error) {
    usage(error.message);
  }
  const review = [...notes, ...whereElseReview(text, values.root ?? ".")];
  if (review.length > 0) process.stderr.write(`${review.join("\n")}\n`);
  if (defects.length > 0) {
    process.stderr.write(`${defects.join("\n")}\n`);
    process.exit(1);
  }
  process.stdout.write("pr-body-check: ok\n");
}

if (process.argv[1] && fs.realpathSync(process.argv[1]) === import.meta.filename) main();
