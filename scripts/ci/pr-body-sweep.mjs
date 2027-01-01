import fs from "node:fs";
import path from "node:path";

const BLOCK = /^```mutation-sweep-v1\n([\s\S]*?)\n```/m;
const REMOVED = /^[\s>*-]*\*{0,2}Removed mutants\*{0,2}:\*{0,2}[ \t]*(.*)$/im;
const VERDICT_ROW = /^\s*\|.*(?<!\\)\|[\s*_`]*(?:killed|survived)\b[^|]*\|/i;
const KILLED_COUNT = /(?<!\ball\s)\b(\d+)\s+killed\b/gi;
const SURVIVED_COUNT = /\b(\d+)\s+(?:survived|survivors?)\b/gi;
const ALL_KILLED = /\ball\s+(\d+)\s+(?:(?:mutants?|mutations?|rows?)\s+)?(?:(?:are|were)\s+)?killed\b/gi;
const bare = (text) => text.trim().replace(/^[`*_]+|[`*_]+$/g, "").trim();

function prose(text) {
  let fenced = false;
  return text.split("\n").filter((line) => {
    const fence = line.startsWith("```");
    if (fence) fenced = !fenced;
    return !fenced && !fence;
  });
}

function blockSection(body) {
  const start = body.search(BLOCK);
  const heads = [...body.matchAll(/^#+\s.*$/gm)].map((match) => match.index);
  const from = heads.filter((index) => index < start).pop() ?? 0;
  const to = heads.find((index) => index > start) ?? body.length;
  return body.slice(from, to);
}

function cells(row) {
  return row.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map(bare);
}

function explained(row) {
  const parts = cells(row);
  const at = parts.findIndex((cell) => /^survived\b/i.test(cell));
  const inline = parts[at].replace(/^survived\b[\s:,;.\-—–]*/i, "");
  return inline !== "" || parts.slice(at + 1).some((cell) => !/^[-—–]*$/.test(cell));
}

function described(text, id) {
  const word = new RegExp(`(?<![\\w-])${id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?![\\w-])`);
  return prose(text).some((line) => !VERDICT_ROW.test(line) && !/^\s*\|/.test(line) && word.test(line));
}

function fromDefect(root, entry) {
  const file = path.resolve(root, entry.file);
  const place = `${entry.file}${entry.line === undefined ? "" : `:${entry.line}`}`;
  if (path.relative(path.resolve(root), file).startsWith("..") || !fs.existsSync(file)) return `mutation ${entry.id}: ${place} does not exist at the PR head`;
  const text = fs.readFileSync(file, "utf8");
  const scope = entry.line === undefined ? text : (text.split("\n")[entry.line - 1] ?? "");
  if (scope.split(entry.from).length === 2) return undefined;
  return `mutation ${entry.id}: '${entry.from.slice(0, 40)}' ${scope.includes(entry.from) ? "occurs more than once" : "not found"} in ${place} at the PR head`;
}

function countDefects(scope, entries) {
  const lines = prose(scope).filter((line) => !VERDICT_ROW.test(line));
  const text = lines.join("\n");
  const killed = entries.filter((entry) => entry.verdict === "killed").length;
  const survived = entries.filter((entry) => entry.verdict === "survived").length;
  const defects = [];
  const claim = (pattern, actual, word) => {
    for (const match of text.matchAll(pattern)) if (Number(match[1]) !== actual) defects.push(`body says ${match[0].trim()} but the mutation-sweep-v1 block has ${actual} ${word}`);
  };
  claim(KILLED_COUNT, killed, "killed");
  claim(SURVIVED_COUNT, survived, "survived");
  for (const match of text.matchAll(ALL_KILLED)) if (Number(match[1]) !== entries.length || survived > 0) defects.push(`body says ${match[0].trim()} but the mutation-sweep-v1 block has ${killed} killed and ${survived} survived of ${entries.length}`);
  return defects;
}

export function parseBlock(body) {
  const match = body.match(BLOCK);
  if (match === null) return undefined;
  try {
    return JSON.parse(match[1]);
  } catch {
    return null;
  }
}

const removedIds = (body) => new Set((body.match(REMOVED)?.[1] ?? "").split(/[\s,]+/).map(bare).filter(Boolean));

export function sweepDefects(body, root, { pending = false } = {}) {
  const all = parseBlock(body);
  if (all === undefined) return [];
  if (!Array.isArray(all) || all.some((entry) => entry === null || typeof entry !== "object" || typeof entry.id !== "string" || typeof entry.file !== "string" || typeof entry.from !== "string")) return ["mutation-sweep-v1 block is not a JSON array of entries with id, file, from and verdict"];
  const removed = removedIds(body);
  const defects = [];
  const entries = all.filter((entry) => !removed.has(entry.id));
  for (const entry of entries) {
    if (entry.verdict !== "killed" && entry.verdict !== "survived" && !(pending && entry.verdict === "not run")) defects.push(`mutation ${entry.id}: verdict is ${entry.verdict} in the mutation-sweep-v1 block; fix the mutant or list the id in a Removed mutants: line`);
    else if (root !== undefined) {
      const defect = fromDefect(root, entry);
      if (defect !== undefined) defects.push(defect);
    }
  }
  const counted = entries.filter((entry) => entry.verdict === "killed" || entry.verdict === "survived");
  const near = blockSection(body);
  const scoped = prose(near).some((line) => VERDICT_ROW.test(line)) ? near : body;
  const rows = prose(scoped).filter((line) => VERDICT_ROW.test(line));
  if (rows.length !== counted.length) defects.push(`mutation table has ${rows.length} killed/survived rows but the mutation-sweep-v1 block has ${counted.length} entries`);
  defects.push(...countDefects(scoped, counted));
  for (const entry of counted.filter((item) => item.verdict === "survived")) {
    const row = rows.find((line) => cells(line).includes(entry.id));
    if (row === undefined) defects.push(`mutation ${entry.id}: survived but no table row names it`);
    else if (!explained(row) && !described(body, entry.id)) defects.push(`mutation ${entry.id}: survived with no explanation in its table row or in a prose line naming it`);
  }
  return defects;
}
