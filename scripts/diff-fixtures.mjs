import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { parseArgs } from "node:util";
import { fileURLToPath } from "node:url";
import { entries, readFormats, readManifest, stagedName, targetsFor } from "./corpus/lib.mjs";

const SCRIPTS = path.dirname(fileURLToPath(import.meta.url));
const REPO = path.dirname(SCRIPTS);
const DEFAULT_FIXTURE_DIRS = ["core/tests/fixtures", "cli/tests/fixtures", "core/fuzz/corpus"];
const DAMAGE = { truncations: 8, headBytes: 600, step: 1024, window: 4096, flips: 3 };
const EXE = process.platform === "win32" ? ".exe" : "";
const PROFILES = {
  dev: { dir: "debug", args: [], env: {} },
  "release-fast": { dir: "release", args: ["--release"], env: { CARGO_PROFILE_RELEASE_LTO: "off", CARGO_PROFILE_RELEASE_CODEGEN_UNITS: "16" } },
  release: { dir: "release", args: ["--release"], env: {} },
};
const CARGO_BUILD = ["build", "--locked", "--workspace", "--features", "iqleb/ts-export", "--bin", "iqleb"];
const WORKSPACE_WRAPPER = process.platform === "win32" ? null : "/usr/bin/env";
const RUST_SOURCE = /(^|\/)(Cargo\.toml|Cargo\.lock|build\.rs)$|\.rs$/;

const USAGE = `usage: node scripts/diff-fixtures.mjs --base-bin BASE --head-bin HEAD [options]
       node scripts/diff-fixtures.mjs --base-ref REF [--head-bin HEAD | --head-ref REF] [--profile P] [options]

Compares two iqleb binaries over every repository fixture with scripts/diff-run.mjs.
Each fixture whose extension the base binary's \`formats --json\` lists is converted
to every allowed target and inspected with --json.

  --base-bin <path>     base binary
  --head-bin <path>     head binary
  --base-ref <ref>      base git ref, built when --base-bin is not given
  --head-ref <ref>      head git ref, built when --head-bin is not given (default: HEAD of --repo-root,
                        built in place with its uncommitted changes)
  --profile <name>      dev (default), release-fast (release with LTO off and 16 codegen units) or release;
                        applies to every side that is built
  --target-dir <dir>    CARGO_TARGET_DIR shared by both builds (default: $CARGO_TARGET_DIR, else <repo-root>/target);
                        never deleted. The head is built first and each binary is copied out right after its
                        build, because the next build overwrites <dir>/<profile>/iqleb. A ref built in a
                        worktree compiles the workspace crates under RUSTC_WORKSPACE_WRAPPER=/usr/bin/env, so a later
                        build of the checkout never takes that ref's artifacts as its own (workflow.md,
                        Differential evidence); on Windows such a ref builds in a target directory of its own,
                        removed on exit
  --corpus <dir>        extra directory of input files (repeatable); a corpus cache or one <cache>/<source>
                        folder is read with the manifest's ext field, so staged-extension files run too
  --repo-root <dir>     repository holding the fixtures and refs (default: this one)
  --out <file>          Markdown report (default: stdout)
  --jobs <n>            cases run in parallel (default 4)
  --timeout <sec>       per-run limit passed to diff-run
  --damaged <seed>      add seeded damaged copies of every fixture: 8 truncations (lengths 0..599 or
                        multiples of 1 KiB) and 3 byte flips (first 4 KiB, last 4 KiB, anywhere),
                        written to a temp directory removed on exit
  --damaged-cases <n>   stop adding damaged cases at n (default 20000)
  --damaged-bytes <n>   stop adding damaged copies at n bytes in total (default 67108864)
  --expect-digest <hex> exit 1 unless the result digest starts with these 16 to 64 hex digits
  --fail-on-new-refusal exit 1 when "new refusals" is above 0 (cases the base converts, exit 0, and the
                        head refuses), and 0 when the only differences are other ones; timeouts still exit 1
  --self-check          compare the base binary against itself and fail on any difference`;

function usageError(message) {
  console.error(`diff-fixtures: ${message}\n${USAGE}`);
  return 2;
}

function git(cwd, ...args) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8", input: "", maxBuffer: 1 << 28 });
  if (result.status !== 0) throw new Error(`git ${args.join(" ")} failed: ${result.stderr.trim()}`);
  return result.stdout;
}

function walk(dir) {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name);
    return entry.isDirectory() ? walk(full) : entry.isFile() ? [full] : [];
  });
}

function stagedNames(repoRoot) {
  const manifest = path.join(repoRoot, "scripts", "corpus", "manifest.json");
  if (!fs.existsSync(manifest)) return new Map();
  return new Map(entries(readManifest(manifest)).filter((entry) => entry.ext).map((entry) => [entry.id, stagedName(entry)]));
}

function fixtures(roots, staged) {
  return roots.flatMap(({ dir, label, corpus }) =>
    walk(dir).sort().map((file) => {
      const inside = path.relative(dir, file).split(path.sep).join("/");
      const name = corpus && (staged.get(inside) ?? staged.get(`${path.basename(dir)}/${inside}`));
      return { file, rel: `${label}/${inside}`, name: name || path.basename(file) };
    }),
  );
}

function casesFor(table, rel, input, name) {
  const outputs = targetsFor(table, name);
  if (!outputs) return [];
  const inputs = { [name]: input };
  return [
    ...outputs.map((token) => ({ id: `convert|${rel}|${token}`, args: ["convert", `{in}/${name}`, "--to", token, "--output-dir", "{out}"], inputs })),
    { id: `inspect|${rel}`, args: ["inspect", `{in}/${name}`, "--json"], inputs },
  ];
}

function randomUint(...parts) {
  return crypto.createHash("sha256").update(parts.join("\0")).digest().readUInt32BE(0);
}

function damagedCopies(bytes, seed, rel) {
  const size = bytes.length;
  const pool = Array.from({ length: Math.min(DAMAGE.headBytes, size) }, (_, length) => length);
  for (let length = DAMAGE.step; length < size; length += DAMAGE.step) pool.push(length);
  const lengths = new Set();
  for (let i = 0; lengths.size < Math.min(DAMAGE.truncations, pool.length); i++) lengths.add(pool[randomUint(seed, rel, "cut", i) % pool.length]);
  const copies = new Map([...lengths].sort((a, b) => a - b).map((length) => [`cut${length}`, bytes.subarray(0, length)]));
  const window = Math.min(DAMAGE.window, size);
  const offsets = [randomUint(seed, rel, "flip", 0) % window, size - 1 - (randomUint(seed, rel, "flip", 1) % window), randomUint(seed, rel, "flip", 2) % size];
  offsets.slice(0, size > 0 ? DAMAGE.flips : 0).forEach((offset, i) => {
    const mask = (randomUint(seed, rel, "mask", i) % 255) + 1;
    const copy = Buffer.from(bytes);
    copy[offset] ^= mask;
    copies.set(`flip${offset}x${mask}`, copy);
  });
  return copies;
}

function damagedCases(table, found, seed, dir, limits) {
  const cases = [];
  let bytes = 0;
  let index = 0;
  for (const { file, rel, name } of found) {
    if (casesFor(table, rel, file, name).length === 0) continue;
    for (const [tag, copy] of damagedCopies(fs.readFileSync(file), seed, rel)) {
      const target = path.join(dir, String(index), name);
      const made = casesFor(table, `${rel}~${tag}`, target, name);
      if (cases.length + made.length > limits.cases || bytes + copy.length > limits.bytes) return cases;
      fs.mkdirSync(path.dirname(target), { recursive: true });
      fs.writeFileSync(target, copy);
      index++;
      bytes += copy.length;
      cases.push(...made);
    }
  }
  return cases;
}

function resolveSide(repoRoot, ref, label, workDir, headSha, dirty) {
  const sha = ref === undefined ? headSha : git(repoRoot, "rev-parse", "--verify", `${ref}^{commit}`).trim();
  if (ref === undefined || (sha === headSha && !dirty)) return { sha: sha + (ref === undefined && dirty ? "+dirty" : ""), cwd: repoRoot, ref: sha };
  const worktree = path.join(workDir, `${label}-worktree`);
  git(repoRoot, "worktree", "add", "--detach", worktree, sha);
  return { sha, cwd: worktree, ref: sha, worktree: true };
}

function buildBinary(side, label, workDir, sharedTargetDir, profile) {
  const spec = PROFILES[profile];
  const apart = !side.worktree ? {} : WORKSPACE_WRAPPER ? { RUSTC_WORKSPACE_WRAPPER: WORKSPACE_WRAPPER } : { CARGO_TARGET_DIR: path.join(workDir, `${label}-target`) };
  const env = { ...process.env, ...spec.env, CARGO_TARGET_DIR: sharedTargetDir, ...apart };
  const targetDir = env.CARGO_TARGET_DIR;
  const result = spawnSync(
    process.execPath,
    [path.join(SCRIPTS, "watch-command.mjs"), "--name", `diff-fixtures-${label}`, "--dir", path.join(workDir, "watch"), "--", "cargo", ...CARGO_BUILD, ...spec.args],
    { cwd: side.cwd, env, stdio: ["ignore", 2, 2] },
  );
  if (result.status !== 0) throw new Error(`building ${label} ${side.sha} failed (exit ${result.status})`);
  const bin = path.join(workDir, `${label}-iqleb${EXE}`);
  fs.copyFileSync(path.join(targetDir, spec.dir, `iqleb${EXE}`), bin);
  fs.chmodSync(bin, 0o755);
  return bin;
}

function obtainBinaries(repoRoot, request, workDir) {
  const { values, targetDir, profile, selfCheck } = request;
  const headSha = git(repoRoot, "rev-parse", "HEAD").trim();
  const dirty = git(repoRoot, "status", "--porcelain", "--untracked-files=no").trim() !== "";
  const sides = {};
  const bins = {};
  if (values["head-bin"]) bins.head = path.resolve(values["head-bin"]);
  else if (!selfCheck) {
    sides.head = resolveSide(repoRoot, values["head-ref"], "head", workDir, headSha, dirty);
    bins.head = buildBinary(sides.head, "head", workDir, targetDir, profile);
  }
  if (values["base-bin"]) bins.base = path.resolve(values["base-bin"]);
  else {
    sides.base = resolveSide(repoRoot, values["base-ref"], "base", workDir, headSha, dirty);
    bins.base = buildBinary(sides.base, "base", workDir, targetDir, profile);
  }
  if (!bins.head) return { base: bins.base, head: bins.base, header: { profile, base: sides.base?.sha ?? values["base-bin"], head: sides.base?.sha ?? values["base-bin"] } };
  const head = sides.head?.sha ?? `${headSha}${dirty ? "+dirty" : ""} (${values["head-bin"]})`;
  const changed = sides.base
    ? git(repoRoot, "diff", "--name-only", sides.base.ref, ...(sides.head && sides.head.cwd !== repoRoot ? [sides.head.ref] : [])).split("\n").filter(Boolean)
    : [];
  if (sides.base && fs.readFileSync(bins.base).equals(fs.readFileSync(bins.head)) && changed.some((file) => RUST_SOURCE.test(file))) {
    throw Object.assign(new Error(`stale build: base and head binaries are byte-identical although ${sides.base.sha}..${head} changes Rust sources`), { exitCode: 2 });
  }
  return { ...bins, header: { profile, base: sides.base?.sha ?? values["base-bin"], head } };
}

function removeWorkDir(repoRoot, workDir) {
  for (const label of ["base", "head"]) {
    const worktree = path.join(workDir, `${label}-worktree`);
    if (fs.existsSync(worktree)) spawnSync("git", ["worktree", "remove", "--force", worktree], { cwd: repoRoot, input: "" });
  }
  spawnSync("git", ["worktree", "prune"], { cwd: repoRoot, input: "" });
  fs.rmSync(workDir, { recursive: true, force: true });
}

async function main() {
  let values;
  try {
    ({ values } = parseArgs({
      options: {
        "base-bin": { type: "string" },
        "head-bin": { type: "string" },
        "base-ref": { type: "string" },
        "head-ref": { type: "string" },
        profile: { type: "string" },
        "target-dir": { type: "string" },
        corpus: { type: "string", multiple: true, default: [] },
        "repo-root": { type: "string", default: REPO },
        out: { type: "string" },
        jobs: { type: "string", default: "4" },
        timeout: { type: "string" },
        damaged: { type: "string" },
        "damaged-cases": { type: "string", default: "20000" },
        "damaged-bytes": { type: "string", default: "67108864" },
        "expect-digest": { type: "string" },
        "fail-on-new-refusal": { type: "boolean", default: false },
        "self-check": { type: "boolean", default: false },
      },
    }));
  } catch (error) {
    return usageError(error.message.split("\n")[0]);
  }
  const selfCheck = values["self-check"];
  const both = (side) => values[`${side}-bin`] && values[`${side}-ref`];
  const building = !values["base-bin"] || !(values["head-bin"] || selfCheck);
  if (both("base") || both("head") || !(values["base-bin"] || values["base-ref"])) {
    return usageError("give --base-bin or --base-ref, and at most one of --head-bin and --head-ref per side");
  }
  if (!values["head-bin"] && !values["head-ref"] && !selfCheck && values["base-bin"]) return usageError("--base-bin needs --head-bin or --head-ref");
  const profile = values.profile ?? "dev";
  if (!PROFILES[profile]) return usageError("--profile must be dev, release-fast or release");
  if ((values.profile || values["target-dir"]) && !building) return usageError("--profile and --target-dir need a ref to build");
  const jobs = Number(values.jobs);
  if (!Number.isInteger(jobs) || jobs < 1) return usageError("--jobs must be a positive integer");
  const limits = { cases: Number(values["damaged-cases"]), bytes: Number(values["damaged-bytes"]) };
  if (!Object.values(limits).every((limit) => Number.isInteger(limit) && limit >= 0)) return usageError("--damaged-cases and --damaged-bytes must be non-negative integers");
  if (values.damaged === "") return usageError("--damaged needs a non-empty seed");
  const expected = values["expect-digest"]?.toLowerCase();
  if (expected !== undefined && !/^[0-9a-f]{16,64}$/.test(expected)) return usageError("--expect-digest must be 16 to 64 hex digits");
  const repoRoot = path.resolve(values["repo-root"]);
  const targetDir = path.resolve(values["target-dir"] || process.env.CARGO_TARGET_DIR || path.join(repoRoot, "target"));
  const roots = [
    ...DEFAULT_FIXTURE_DIRS.map((dir) => ({ dir: path.join(repoRoot, dir), label: dir })),
    ...values.corpus.map((dir) => ({ dir: path.resolve(dir), label: `corpus:${path.basename(path.resolve(dir))}`, corpus: true })),
  ].filter(({ dir }) => fs.existsSync(dir));

  const keep = fs.mkdtempSync(path.join(os.tmpdir(), "diff-fixtures-"));
  const workDir = fs.mkdtempSync(path.join(os.tmpdir(), "diff-fixtures-build-"));
  const casesFile = path.join(keep, "cases.json");
  const reportFile = values.out ? path.resolve(values.out) : path.join(keep, "report.md");
  try {
    const bins = building ? obtainBinaries(repoRoot, { values, targetDir, profile, selfCheck }, workDir) : { base: path.resolve(values["base-bin"]), head: path.resolve(values["head-bin"] ?? values["base-bin"]) };
    const table = readFormats(bins.base);
    const found = fixtures(roots, stagedNames(repoRoot));
    const cases = found.flatMap(({ file, rel, name }) => casesFor(table, rel, file, name));
    const plain = cases.length;
    if (values.damaged !== undefined) cases.push(...damagedCases(table, found, values.damaged, path.join(workDir, "damaged"), limits));
    if (cases.length === 0) return usageError("no fixture matched a supported input extension");
    fs.writeFileSync(casesFile, JSON.stringify(cases, null, 1));
    const args = [path.join(SCRIPTS, "diff-run.mjs"), "--old", bins.base, "--new", bins.head, "--cases", casesFile, "--out", reportFile, "--jobs", String(jobs)];
    if (values.timeout) args.push("--timeout", values.timeout);
    const run = spawnSync(process.execPath, args, { input: "", stdio: ["ignore", 2, 2] });
    let report = fs.existsSync(reportFile) ? fs.readFileSync(reportFile, "utf8") : "";
    if (bins.header && report) {
      const header = [`- profile: ${bins.header.profile}`, `- base: ${bins.header.base}`, `- head: ${bins.header.head}`].join("\n");
      report = report.replace(/^(# .*\n\n)/, `$1${header}\n`);
      fs.writeFileSync(reportFile, report);
    }
    const count = (name) => new RegExp(`^- ${name}: (\\d+)`, "m").exec(report)?.[1] ?? "0";
    console.error(`diff-fixtures: same: ${count("same")} different: ${count("different")} timeout: ${count("timeout")} new refusals: ${count("new refusals")} cases: ${cases.length} damaged: ${cases.length - plain} case file: ${casesFile}`);
    if (!values.out) process.stdout.write(report);
    if (selfCheck) {
      console.error(run.status === 0 ? "diff-fixtures: self-check: base versus base has no differences" : "diff-fixtures: self-check failed: base versus base differs");
    }
    const digest = /^- digest: ([0-9a-f]{64})$/m.exec(report)?.[1];
    if (digest) console.log(`digest: ${digest}`);
    if (expected !== undefined && !digest?.startsWith(expected)) {
      const rows = report.split("\n").filter((line) => line.startsWith("| ")).slice(2, 12);
      console.error(`diff-fixtures: digest mismatch: expected ${expected} got ${digest?.slice(0, expected.length)}`);
      console.error(rows.length ? `first differing cases:\n${rows.join("\n")}` : "base and head agree on every case: the outcomes differ from the run that printed the expected digest");
      return 1;
    }
    const status = run.status ?? 2;
    if (!values["fail-on-new-refusal"] || status > 1) return status;
    return Number(count("new refusals")) > 0 || Number(count("timeout")) > 0 ? 1 : 0;
  } catch (error) {
    console.error(`diff-fixtures: ${error.message}`);
    return error.exitCode ?? 2;
  } finally {
    if (building) removeWorkDir(repoRoot, workDir);
    else fs.rmSync(workDir, { recursive: true, force: true });
    if (!values.out) fs.rmSync(reportFile, { force: true });
  }
}

process.exitCode = await main();
