import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";

const EXTENSIONS = "rs|md|mjs|py|ts|tsx|toml|json|yml|txt";
const PATH_TOKEN = new RegExp(`^(?=[^\\s*<{():]*/)[^\\s*<{():]+\\.(?:${EXTENSIONS})(?::(\\d+))?$`);
const BARE_FILE = new RegExp(`^[\\w.-]+\\.(?:${EXTENSIONS})$`);
const IDENTIFIER = /^(?:[a-z_][a-z0-9_]*|[A-Z][A-Za-z0-9_]*::[A-Za-z_][A-Za-z0-9_]*)$/;
const TABLE_ROW = /^\s*\|.*\|\s*$/;

const FENCE_OPEN = /^ {0,3}(`{3,}(?=[^`]*$)|~{3,})/;

export function maskFencedCodeBlocks(content) {
  let closing = null;
  return content
    .split("\n")
    .map((line) => {
      if (closing === null) {
        const opening = FENCE_OPEN.exec(line);
        if (opening === null) return line;
        closing = new RegExp(`^ {0,3}${opening[1][0]}{${opening[1].length},}\\s*$`);
        return "";
      }
      if (closing.test(line)) closing = null;
      return "";
    })
    .join("\n");
}

export function inlineCodeTokens(text) {
  const tokens = [];
  maskFencedCodeBlocks(text)
    .split("\n")
    .forEach((line, index) => {
      for (const match of line.matchAll(/`([^`]+)`/g)) tokens.push({ token: match[1], line: index + 1 });
    });
  return tokens;
}

function lineCount(file) {
  const content = fs.readFileSync(file, "utf8");
  return content.split("\n").length - (content.endsWith("\n") ? 1 : 0);
}

const trackedByRoot = new Map();

function trackedFiles(root) {
  if (!trackedByRoot.has(root)) {
    const result = spawnSync("git", ["-C", root, "ls-files"], { encoding: "utf8", maxBuffer: 1 << 28 });
    trackedByRoot.set(root, result.status === 0 ? result.stdout.split("\n").filter(Boolean) : []);
  }
  return trackedByRoot.get(root);
}

function inside(root, candidate) {
  return candidate.startsWith(path.resolve(root) + path.sep);
}

function resolved(realRoot, candidate) {
  try {
    const real = fs.realpathSync(candidate);
    return { real, outside: !inside(realRoot, real) };
  } catch {
    return null;
  }
}

export function pathDefect(root, token, docDir) {
  const match = PATH_TOKEN.exec(token);
  if (match === null) return null;
  const target = match[1] === undefined ? token : token.slice(0, token.lastIndexOf(":"));
  const direct = [root, docDir].filter((dir) => dir !== undefined).map((dir) => path.resolve(dir, target)).filter((candidate) => inside(root, candidate));
  if (direct.length === 0) return `path '${token}' is outside the repository`;
  const suffixed = trackedFiles(root).filter((file) => file.endsWith(`/${target}`)).map((file) => path.resolve(root, file));
  const realRoot = fs.realpathSync(root);
  const candidates = [...direct, ...suffixed].map((candidate) => resolved(realRoot, candidate)).filter((candidate) => candidate !== null);
  if (candidates.length === 0) return `path '${token}' does not exist`;
  const found = candidates.filter((candidate) => !candidate.outside).map((candidate) => candidate.real);
  if (found.length === 0) return `path '${token}' is outside the repository`;
  if (match[1] === undefined) return null;
  const most = Math.max(0, ...found.filter((candidate) => fs.statSync(candidate).isFile()).map(lineCount));
  return most < Number(match[1]) ? `path '${token}' has only ${most} lines` : null;
}

function git(root, args) {
  const result = spawnSync("git", ["-C", root, ...args], { encoding: "utf8", maxBuffer: 1 << 28 });
  if (result.status !== 0 && result.status !== 1) throw new Error(`git ${args[0]} failed in ${root}: ${(result.stderr ?? "").trim()}`);
  return result;
}

export function treeDefects(root, tokens) {
  const defects = [];
  let files;
  for (const token of new Set(tokens)) {
    if (BARE_FILE.test(token)) {
      files ??= git(root, ["ls-files", "--cached", "--others", "--exclude-standard"]).stdout.split("\n");
      if (!files.some((file) => file === token || file.endsWith(`/${token}`))) defects.push(token);
    } else if (IDENTIFIER.test(token) && git(root, ["grep", "-q", "-w", "-e", token]).status !== 0) defects.push(token);
  }
  return defects;
}

export function tableBelowDefects(content) {
  const lines = maskFencedCodeBlocks(content).split("\n");
  const defects = [];
  lines.forEach((line, index) => {
    if (/\bthe table below\b/i.test(line.replace(/"[^"]*"|`[^`]*`/g, "")) && !lines.slice(index + 1).some((later) => TABLE_ROW.test(later))) defects.push(index + 1);
  });
  return defects;
}

const ISSUE_REF = /(?<![\w&/#])#(\d{1,7})\b(?![\w-])/g;
const SEE_HEADING = /\bsee\s+(?:the\s+)?(?:section\s+)?(?:"([^"<]+)"|`([^`<]+)`(?=\s+(?:section|heading)\b))/gi;
const MAIN_REFS = ["origin/main", "HEAD"];
const sourcesByRoot = new Map();

function numbersIn(text) {
  return [...text.matchAll(/#(\d+)\b/g)].map((match) => Number(match[1]));
}

function issueSources(root) {
  if (sourcesByRoot.has(root)) return sourcesByRoot.get(root);
  const log = new Set();
  for (const ref of MAIN_REFS) {
    const result = spawnSync("git", ["-C", root, "log", "--format=%s%n%b", ref], { encoding: "utf8", maxBuffer: 1 << 28 });
    if (result.status === 0) numbersIn(result.stdout).forEach((number) => log.add(number));
  }
  const named = new Set();
  const byDoc = new Map();
  for (const file of trackedFiles(root).filter((file) => file.endsWith(".md"))) {
    const fragment = /^docs\/changes\/issue-(\d+)\.md$/.exec(file);
    if (fragment !== null) named.add(Number(fragment[1]));
    try {
      byDoc.set(file, new Set(numbersIn(fs.readFileSync(path.join(root, file), "utf8"))));
    } catch {
      continue;
    }
  }
  const sources = { log, named, byDoc, highest: log.size === 0 ? Infinity : Math.max(...log) };
  sourcesByRoot.set(root, sources);
  return sources;
}

function prose(text, keepCode = false) {
  return maskFencedCodeBlocks(text)
    .split("\n")
    .map((line) => line.replace(/\[[^\]]*\]\(https?:\/\/[^)]*\)/g, ""))
    .map((line) => (keepCode ? line : line.replace(/`[^`]*`/g, "")).replace(/\]\([^)]*\)/g, "]").replace(/https?:\/\/\S+/g, ""));
}

export function issueRefFindings(root, text, ownDoc) {
  const { log, named, byDoc, highest } = issueSources(root);
  const findings = [];
  const review = [];
  prose(text).forEach((line, index) => {
    for (const match of line.matchAll(ISSUE_REF)) {
      const number = Number(match[1]);
      const others = [...byDoc].filter(([doc]) => doc !== ownDoc).map(([, numbers]) => numbers);
      const known = log.has(number) || named.has(number) || others.some((numbers) => numbers.has(number));
      if (known) continue;
      if (number < 1) findings.push({ line: index + 1, text: `issue #${number} is below 1` });
      else if (number > highest && !others.some((numbers) => [...numbers].some((other) => other > number))) findings.push({ line: index + 1, text: `issue #${number} is above the highest number in the git log (#${highest})` });
      else review.push({ line: index + 1, text: `issue #${number} is in no git log subject or body, docs/changes name or other committed doc; look it up` });
    }
  });
  return { findings, review };
}

export function seeHeadingDefects(text, slugs, slugify, where) {
  const defects = [];
  prose(text, true).forEach((line, index) => {
    if (/\.md\b|[\w.-]+\/[\w.-]+/.test(line)) return;
    for (const match of line.matchAll(SEE_HEADING)) {
      if (!slugs.has(slugify(match[1] ?? match[2]))) defects.push({ line: index + 1, text: `'see "${match[1] ?? match[2]}"' names no heading in ${where}` });
    }
  });
  return defects;
}
