import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { appendFileSync, cpSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { HOSTED_JOBS, STEPS, changedPaths, compare, isSampled, isSharedRemote, main, parseNameStatus, plan, quarantinedFamilies, readShared, share } from "./change-impact.mjs";

const REPO = path.resolve(import.meta.dirname, "../..");
const read = (file) => readFileSync(path.join(REPO, file), "utf8");
const selected = (result) => result.selected.map(({ step }) => step);

test("the step inventory is the full preflight's and hosted jobs exist in ci.yml", () => {
  const block = /FULL_STEPS: &\[&str\] = &\[([^\]]*)\]/.exec(read("xtask/src/preflight/steps.rs"))[1];
  const names = [...block.matchAll(/"([^"]+)"|([A-Z_]+STEP)/g)].map((m) => m[1]);
  assert.deepEqual([...STEPS].sort(), names.sort());
  const workflow = read(".github/workflows/ci.yml");
  for (const job of [...Object.keys(HOSTED_JOBS), "sparse-package", "workflow-lint"]) {
    assert.match(workflow, new RegExp(`^  ${job}:$`, "m"), job);
  }
});

test("replayed changes select every step that failed or would fail", () => {
  for (const replay of JSON.parse(read("scripts/ci/fixtures/change-impact-replays.json"))) {
    const result = plan(replay.paths);
    const steps = selected(result);
    for (const step of replay.failing) assert.ok(steps.includes(step), `${replay.name}: ${step}`);
    for (const name of replay.failingPackages ?? []) assert.ok(result.rustPackages.includes(name), `${replay.name}: ${name}`);
  }
});

test("missing, unrecognized and verification-policy diffs expand to everything", () => {
  for (const changes of [null, [], ["mystery.bin"], ["scripts/ci/change-impact.mjs"], ["core/AGENTS.md"], ["docs/ci.md", ".githooks/pre-commit"]]) {
    const result = plan(changes);
    assert.deepEqual(selected(result).sort(), [...STEPS].sort(), String(changes));
    assert.ok(result.broad.length > 0);
    assert.equal(result.testTargets, "all");
  }
});

test("narrowed plans explain selections and name excluded steps", () => {
  const result = plan(["docs/engineering/releases.md"]);
  assert.ok(result.excluded.some(({ step }) => step === "clippy"));
  assert.ok(result.selected.every(({ reasons }) => reasons.length > 0));
  assert.ok(selected(result).includes("test"));
  assert.ok(result.rustPackages.includes("xtask"));
  const mixed = plan(["docs/engineering/releases.md", "src/App.tsx"]);
  assert.ok(selected(mixed).includes("frontend"));
  assert.ok(!selected(mixed).includes("clippy"));
  assert.equal(plan(["core/tests/roundtrip_props.rs"]).testTargets, "all");
});

test("renames contribute both paths", () => {
  assert.deepEqual(parseNameStatus("R100\0core/src/a.rs\0docs/a.md\0D\0src/b.ts\0"), ["core/src/a.rs", "docs/a.md", "src/b.ts"]);
});

test("a miss quarantines its family until the rules select the missed step", () => {
  const record = compare(plan(["docs/engineering/releases.md"]), [{ name: "clippy (threads: 4)", outcome: "fail" }], "abc");
  assert.deepEqual(record.misses, ["clippy"]);
  assert.deepEqual(quarantinedFamilies([record]), ["prose"]);
  const widened = plan(["docs/engineering/releases.md"], { quarantined: ["prose"] });
  assert.deepEqual(selected(widened).sort(), [...STEPS].sort());
  assert.deepEqual(quarantinedFamilies([{ paths: ["src/App.tsx"], misses: ["test"] }]), []);
});

test("an excluded step with no comprehensive result is a coverage gap", () => {
  const record = compare(plan(["docs/engineering/releases.md"]), [{ name: "clippy", outcome: "skip" }, { name: "fmt", outcome: "pass" }], "abc");
  assert.ok(record.gaps.includes("clippy"));
  assert.ok(record.gaps.includes("typecheck"));
  assert.ok(!record.gaps.includes("fmt"));
});

test("sampling is deterministic and close to one head in ten", () => {
  const hits = Array.from({ length: 2000 }, (_, i) => isSampled(`sha-${i}`)).filter(Boolean).length;
  assert.ok(hits > 140 && hits < 260, String(hits));
  assert.equal(isSampled("sha-1"), isSampled("sha-1"));
});

function repository(t) {
  const root = mkdtempSync(path.join(tmpdir(), "impact-repo-"));
  t.after(() => rmSync(root, { recursive: true, force: true }));
  const git = (...args) => execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", ...args], { cwd: root, stdio: "pipe" });
  git("init", "--quiet");
  mkdirSync(path.join(root, "scripts/ci"), { recursive: true });
  mkdirSync(path.join(root, "src"));
  for (const name of ["change-impact.mjs", "classify-changes.mjs", "write-access.mjs"]) {
    cpSync(path.join(import.meta.dirname, name), path.join(root, "scripts/ci", name));
  }
  writeFileSync(path.join(root, ".gitignore"), "target\n");
  writeFileSync(path.join(root, "src/a.ts"), "export const a = 1;\n");
  git("add", ".");
  git("commit", "--quiet", "-m", "base");
  git("tag", "base");
  return { root, git };
}

const run = (root, args, input) =>
  spawnSync(process.execPath, ["scripts/ci/change-impact.mjs", ...args], { cwd: root, input: input ?? "", encoding: "utf8", timeout: 60_000 });

test("the diff sees a renamed file's old path and an unknown base is missing", (t) => {
  const { root, git } = repository(t);
  mkdirSync(path.join(root, "docs"));
  renameSync(path.join(root, "src/a.ts"), path.join(root, "docs/a.md"));
  git("add", "-A");
  assert.deepEqual(changedPaths(root, "base").sort(), ["docs/a.md", "src/a.ts"]);
  assert.equal(changedPaths(root, "no-such-rev"), null);
});

test("the plan comes from the base revision's rules, not the branch's", (t) => {
  const { root } = repository(t);
  writeFileSync(path.join(root, "src/a.ts"), "export const a = 2;\n");
  const trusted = JSON.parse(run(root, ["plan", "--base", "base"]).stdout);
  writeFileSync(path.join(root, "scripts/ci/change-impact.mjs"), `${readFileSync(path.join(import.meta.dirname, "change-impact.mjs"), "utf8")}\n`);
  const edited = JSON.parse(run(root, ["plan", "--base", "base"]).stdout);
  assert.deepEqual(trusted.broad, []);
  assert.ok(edited.broad.some((reason) => reason.startsWith("scripts/ci/change-impact.mjs")));
});

test("record logs the sampled head, selection, inventory and misses", (t) => {
  const { root } = repository(t);
  writeFileSync(path.join(root, "src/a.ts"), "export const a = 2;\n");
  const output = run(root, ["record", "--base", "base", "--head", "abc"], JSON.stringify([{ name: "clippy", outcome: "fail" }]));
  assert.equal(output.status, 0, output.stderr);
  assert.match(output.stdout, /MISS: clippy/);
  const log = path.join(root, "target/impact-shadow.jsonl");
  const record = JSON.parse(readFileSync(log, "utf8"));
  assert.equal(record.sha, "abc");
  assert.deepEqual(record.paths, ["src/a.ts"]);
  const next = JSON.parse(run(root, ["plan", "--base", "base"]).stdout);
  assert.ok(next.broad.some((reason) => reason.includes("unresolved miss")));
  appendFileSync(log, '{"paths":');
  const damaged = JSON.parse(run(root, ["plan", "--base", "base"]).stdout);
  assert.ok(damaged.broad.some((reason) => reason.includes("unresolved miss")));
  assert.ok(damaged.broad.some((reason) => reason.includes("unreadable record")));
});

const PERMISSION = { owner: "admin", writer: "write", reader: "read" };

function github(comments = []) {
  const posted = [];
  const api = (method, route, body) => {
    const [, login] = /\/collaborators\/(\w+)\/permission$/.exec(route) ?? [];
    if (login) {
      if (!(login in PERMISSION)) throw new Error("gh: Server Error (HTTP 502)");
      return { permission: PERMISSION[login] };
    }
    if (method === "POST") {
      posted.push(body.body);
      comments.push(comment(`${body.body}\n\n---\nfooter`));
      return {};
    }
    const page = Number(/&page=(\d+)/.exec(route)[1]);
    return comments.slice((page - 1) * 100, page * 100);
  };
  return { api, posted };
}

const miss = { sha: "abc", sampled: false, paths: ["docs/engineering/releases.md"], misses: ["clippy"], gaps: [] };
const comment = (body, login = "owner") => ({ body, user: { login }, author_association: "OWNER" });

test("shared records are read from the first lines of accounts with write access on every page", () => {
  const chatter = Array.from({ length: 100 }, () => comment("no record here"));
  const line = `IMPACT-SHADOW ${JSON.stringify(miss)}`;
  const { api } = github([...chatter, comment(`${line}\r\nfooter`), comment(line, "writer"), comment(line, "reader"), comment("IMPACT-SHADOW {", "reader"), comment(`quoted: ${line}`)]);
  assert.deepEqual(readShared(api), { records: [miss, miss], damaged: false });
  assert.equal(readShared(github([comment("IMPACT-SHADOW {")]).api).damaged, true);
  assert.equal(readShared(github([comment('IMPACT-SHADOW {"sha":"a"}')]).api).damaged, true);
});

test("a failed access lookup is reported and never drops a record silently", () => {
  assert.throws(() => readShared(github([comment(`IMPACT-SHADOW ${JSON.stringify(miss)}`, "unknown")]).api), /HTTP 502/);
});

test("only a new miss or a sampled head is shared", () => {
  const { api, posted } = github();
  assert.equal(share({ ...miss, misses: [] }, [], api), false);
  assert.equal(share(miss, [miss], api), false);
  assert.equal(share({ ...miss, misses: [], sampled: true }, [], api), true);
  assert.equal(share(miss, [{ ...miss, misses: [] }], api), true);
  assert.equal(share({ ...miss, paths: [...miss.paths, "docs/x.md"] }, [miss], api), true);
  assert.equal(posted.length, 3);
  assert.throws(() => share({ ...miss, paths: ["x".repeat(70_000)] }, [], api), /too long/);
});

test("a miss recorded in one clone quarantines its family in another", async (t) => {
  const printed = [];
  t.mock.method(console, "log", (text) => printed.push(text));
  const { api, posted } = github();
  const first = repository(t).root;
  writeFileSync(path.join(first, "src/a.ts"), "export const a = 2;\n");
  await main(["plan", "--base", "base"], { cwd: first, api, shared: true });
  assert.deepEqual(JSON.parse(printed.pop()).broad, []);
  share({ ...miss, paths: ["src/a.ts"] }, [], api);
  const second = repository(t).root;
  writeFileSync(path.join(second, "src/a.ts"), "export const a = 3;\n");
  await main(["plan", "--base", "base"], { cwd: second, api, shared: true });
  assert.ok(JSON.parse(printed.pop()).broad.some((reason) => reason.includes("unresolved miss")));
  assert.equal(posted.length, 1);
});

test("an unreachable GitHub leaves the plan on the local records", async (t) => {
  const printed = [];
  t.mock.method(console, "log", (text) => printed.push(text));
  const { root } = repository(t);
  writeFileSync(path.join(root, "src/a.ts"), "export const a = 2;\n");
  const api = () => {
    throw new Error("offline");
  };
  await main(["plan", "--base", "base"], { cwd: root, api, shared: true });
  assert.deepEqual(JSON.parse(printed.pop()).broad, []);
});

test("records are shared only from a clone of this repository", () => {
  for (const url of [
    "https://github.com/Iqleb/Iqleb",
    "https://github.com/Iqleb/Iqleb.git/",
    "git@github.com:Iqleb/iqleb.git\n",
    "ssh://git@github.com/Iqleb/Iqleb.git",
  ]) {
    assert.ok(isSharedRemote(url), url);
  }
  for (const url of ["https://github.com/other/Iqleb", "https://github.com/x-Iqleb/Iqleb", "git@github.com:ahed-jneed/Iqleb-fork.git"]) {
    assert.ok(!isSharedRemote(url), url);
  }
});
