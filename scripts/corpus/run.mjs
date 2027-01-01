import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";
import { EXPECTED, MANIFEST, defaultCache, pool, readFormats, readManifest } from "./lib.mjs";
import { buildCases, classify, compareExpected, digestOf, observe, renderReport, runCase, singleRecord, summarise } from "./runner.mjs";

const USAGE = `usage: node scripts/corpus/run.mjs --base-bin BASE --head-bin HEAD [options]
       node scripts/corpus/run.mjs --single BIN [options]

Converts every cached corpus file to every target the base binary's \`formats --json\`
allows, and inspects it with --json. Fetch the cache first with scripts/corpus/fetch.mjs.

Compare mode classifies each case as same, output changed, exit code changed,
message changed, or crash or timeout (a signal, a timeout, exit 101 or a panic).
--single records exit code, error kind and message per case for one binary.

  --cache <dir>       cache directory (default: $IQLEB_CORPUS_CACHE, else the user cache dir)
  --manifest <file>   manifest to use (default: scripts/corpus/manifest.json)
  --source <id>       only this source (repeatable)
  --jobs <n>          cases in parallel (default 4)
  --timeout <sec>     per-run limit (default 60)
  --out <file>        Markdown report (compare) or JSON records (--single); default stdout
  --expected <file>   with --single: compare against this expectation file and exit 1 on any difference
                      (default scripts/corpus/expected.json when it exists)
  --write-expected <file> --only <id,...>
                      with --single: write the records of the listed case ids as an expectation file`;

function parse(argv) {
  const { values } = parseArgs({
    args: argv,
    options: {
      "base-bin": { type: "string" },
      "head-bin": { type: "string" },
      single: { type: "string" },
      cache: { type: "string" },
      manifest: { type: "string", default: MANIFEST },
      source: { type: "string", multiple: true, default: [] },
      jobs: { type: "string", default: "4" },
      timeout: { type: "string", default: "60" },
      out: { type: "string" },
      expected: { type: "string" },
      "write-expected": { type: "string" },
      only: { type: "string" },
    },
  });
  return values;
}

async function execute(bin, cases, cache, jobs, timeoutMs) {
  const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "corpus-run-"));
  try {
    return await pool(cases, jobs, (spec, index) => runCase(bin, spec, cache, path.join(scratch, String(index)), timeoutMs));
  } finally {
    fs.rmSync(scratch, { recursive: true, force: true });
  }
}

async function main(argv) {
  let values;
  try {
    values = parse(argv);
  } catch (error) {
    console.error(`corpus run: ${error.message.split("\n")[0]}\n${USAGE}`);
    return 2;
  }
  const usage = (message) => {
    console.error(`corpus run: ${message}\n${USAGE}`);
    return 2;
  };
  const jobs = Number(values.jobs);
  const seconds = Number(values.timeout);
  if (!Number.isInteger(jobs) || jobs < 1) return usage("--jobs must be a positive integer");
  if (!(seconds > 0)) return usage("--timeout must be a positive number");
  const single = values.single !== undefined;
  if (single ? values["base-bin"] || values["head-bin"] : !(values["base-bin"] && values["head-bin"])) return usage("give --base-bin and --head-bin, or --single");
  if ((values["write-expected"] || values.only) && !(single && values["write-expected"] && values.only)) return usage("--write-expected and --only go together and need --single");
  const cache = path.resolve(values.cache ?? defaultCache());
  try {
    const manifest = readManifest(values.manifest);
    const baseBin = path.resolve(single ? values.single : values["base-bin"]);
    const cases = buildCases(manifest, cache, readFormats(baseBin), values.source);
    if (cases.length === 0) return usage(`no cached corpus file matches a supported input extension in ${cache}; run scripts/corpus/fetch.mjs`);
    const emit = (text) => (values.out ? fs.writeFileSync(values.out, text) : process.stdout.write(text));
    if (single) {
      const runs = await execute(baseBin, cases, cache, jobs, seconds * 1000);
      const records = Object.fromEntries(cases.map((spec, index) => [spec.id, singleRecord(runs[index])]).sort(([a], [b]) => (a < b ? -1 : 1)));
      if (values["write-expected"]) {
        const wanted = new Set(values.only.split(","));
        const missing = [...wanted].filter((id) => !records[id]);
        if (missing.length > 0) return usage(`no such case: ${missing.join(", ")}`);
        fs.writeFileSync(values["write-expected"], `${JSON.stringify(Object.fromEntries(Object.entries(records).filter(([id]) => wanted.has(id))), null, 1)}\n`);
        return 0;
      }
      const expectedFile = values.expected ?? (fs.existsSync(EXPECTED) ? EXPECTED : null);
      emit(`${JSON.stringify(records, null, 1)}\n`);
      if (!expectedFile) return 0;
      const problems = compareExpected(records, JSON.parse(fs.readFileSync(expectedFile, "utf8")));
      for (const problem of problems) console.error(`corpus run: ${problem}`);
      console.error(`corpus run: ${Object.keys(records).length} cases, ${problems.length} differ from ${expectedFile}`);
      return problems.length === 0 ? 0 : 1;
    }
    const baseRuns = await execute(baseBin, cases, cache, jobs, seconds * 1000);
    const headRuns = await execute(path.resolve(values["head-bin"]), cases, cache, jobs, seconds * 1000);
    const results = cases.map((spec, index) => {
      const base = observe(baseRuns[index]);
      const head = observe(headRuns[index]);
      return { id: spec.id, base, head, class: classify(base, head) };
    });
    const counts = summarise(results);
    const digest = digestOf(results);
    emit(renderReport({ results, counts, digest }));
    console.error(`corpus run: ${results.length} cases ${Object.entries(counts).map(([name, count]) => `${name}: ${count}`).join(", ")} digest: ${digest}`);
    return results.every((result) => result.class === "same") ? 0 : 1;
  } catch (error) {
    console.error(`corpus run: ${error.message}`);
    return 2;
  }
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) process.exitCode = await main(process.argv.slice(2));
