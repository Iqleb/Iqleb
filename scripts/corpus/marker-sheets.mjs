import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { isDeepStrictEqual, parseArgs } from "node:util";
import { PRODUCER_SHEETS } from "./marker-sheets-producers.mjs";
import { SHEETS } from "./marker-sheets-tables.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const USAGE = `usage: node scripts/corpus/marker-sheets.mjs --bin <iqleb> [--keep <dir>]

Builds one marker sheet per table format, converts each to JSON Lines and prints
one state per construct: right, refused, noted, documented or silent. It exits 1
on a silent item that names no issue, on an item that names an issue and is no
longer silent, on a refusal the sheet does not declare, and on a documented item
whose phrase left the document.`;

export const ALL_SHEETS = [...SHEETS, ...PRODUCER_SHEETS];

export function cellsMatch(rows, cells) {
  return cells.every(([row, column, want]) => rows[row] !== undefined && isDeepStrictEqual(rows[row][column], want));
}

export function parseRows(text, target) {
  const exact = text.replace(/([:\[,])(-?\d{16,})(?=[,\]}])/g, '$1"#$2"');
  if (target === "json") return JSON.parse(exact);
  return exact.split("\n").filter(Boolean).map((line) => JSON.parse(line));
}

export function stateOf(item, outcome, readDoc) {
  if (outcome.refused) return { state: "refused" };
  if (cellsMatch(outcome.rows, item.cells)) return { state: "right" };
  if ("reads" in item) {
    const [row, column] = item.cells[0];
    if (!cellsMatch(outcome.rows, [[row, column, item.reads]])) return { state: "silent", lost: `${column} no longer reads as ${JSON.stringify(item.reads)}` };
  }
  const names = (note) => note.kind === item.note && (!item.noteColumn || note.columns.includes(item.noteColumn));
  if (item.note && outcome.notes.some(names)) return { state: "noted" };
  if (item.doc) {
    const [file, phrase] = item.doc;
    return readDoc(file).includes(phrase) ? { state: "documented" } : { state: "silent", lost: `${file} no longer says "${phrase}"` };
  }
  return { state: "silent" };
}

export function problemsOf(sheet, outcome, results) {
  const problems = [];
  if (outcome.crashed) problems.push(`${sheet.format}: the run ended on a signal, timed out or panicked`);
  if (outcome.refused && !sheet.refusal) problems.push(`${sheet.format}: refused without a declared refusal: ${outcome.error}`);
  if (!outcome.refused && sheet.refusal) problems.push(`${sheet.format}: declares a refusal but converts`);
  for (const { item, state, lost } of results) {
    const name = `${sheet.format}/${item.id}`;
    if (state === "silent" && !item.issue) problems.push(`${name}: silent and names no issue${lost ? `; ${lost}` : ""}`);
    if (state !== "silent" && item.issue) problems.push(`${name}: names issue #${item.issue} but is ${state}`);
  }
  return problems;
}

export function convertSheet(bin, sheet, dir) {
  const input = path.join(dir, sheet.file);
  fs.writeFileSync(input, sheet.build(input));
  const target = sheet.to ?? "jsonl";
  const output = path.join(dir, `${sheet.format}-out.${target}`);
  const run = spawnSync(bin, ["convert", input, "--to", target, "-o", output, "--overwrite", "--json", ...(sheet.args ?? [])], {
    stdio: ["ignore", "pipe", "pipe"],
    encoding: "utf8",
    timeout: 60_000,
    env: { PATH: process.env.PATH ?? "" },
  });
  const crashed = run.error !== undefined || run.signal !== null || run.status === 101 || (run.stderr ?? "").includes("panicked");
  const result = JSON.parse(run.stdout || "{}").results?.[0];
  if (run.status !== 0 || !result) return { refused: true, crashed, error: result?.error ?? run.stderr, rows: [], notes: [] };
  const rows = parseRows(fs.readFileSync(output, "utf8"), target);
  return { refused: false, crashed, rows, notes: (result.noteDetails ?? []).map(({ kind, columns }) => ({ kind, columns: columns ?? [] })) };
}

function run({ bin, dir }) {
  const readDoc = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
  return ALL_SHEETS.map((sheet) => {
    const outcome = convertSheet(bin, sheet, dir);
    const results = sheet.items.map((item) => ({ item, ...stateOf(item, outcome, readDoc) }));
    return { sheet, outcome, results, problems: problemsOf(sheet, outcome, results) };
  });
}

function main() {
  const { values } = parseArgs({ options: { bin: { type: "string" }, keep: { type: "string" }, help: { type: "boolean" } } });
  if (values.help || !values.bin) {
    console.log(USAGE);
    process.exit(values.help ? 0 : 2);
  }
  const started = Date.now();
  const dir = values.keep ? path.resolve(values.keep) : fs.mkdtempSync(path.join(os.tmpdir(), "marker-sheets-"));
  fs.mkdirSync(dir, { recursive: true });
  try {
    const reports = run({ bin: path.resolve(values.bin), dir });
    const totals = {};
    for (const { sheet, results } of reports) {
      for (const { item, state } of results) {
        totals[state] = (totals[state] ?? 0) + 1;
        console.log(`${state.padEnd(10)} ${sheet.format}/${item.id}${item.issue ? ` (#${item.issue})` : ""}`);
      }
    }
    const problems = reports.flatMap((report) => report.problems);
    console.log(`\n${reports.length} sheets; ${Object.entries(totals).map(([state, count]) => `${count} ${state}`).join(", ")}; ${((Date.now() - started) / 1000).toFixed(1)} s`);
    for (const problem of problems) console.error(problem);
    process.exitCode = problems.length ? 1 : 0;
  } finally {
    if (!values.keep) fs.rmSync(dir, { recursive: true, force: true });
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) main();
