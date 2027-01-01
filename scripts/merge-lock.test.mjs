import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { mergeDenial } from "./agent-hooks/guard-merge.mjs";
import { main, readLocks } from "./merge-lock.mjs";

const START = Date.parse("2026-01-01T00:00:00Z");
const MINUTE = 60_000;
const OWNER = { login: "owner" };
const ACCESS = "/collaborators/owner/permission";

function board() {
  const state = { now: START, comments: [], next: 1, output: "", beforePost: null };
  const api = (method, path, body) => {
    if (path.endsWith(ACCESS)) return { permission: "admin" };
    if (method === "GET") return [...state.comments].reverse();
    if (method === "POST") {
      state.beforePost?.();
      state.comments.push({ id: state.next++, body: body.body, user: OWNER });
    } else if (method === "PATCH") {
      state.comments.find((c) => path.endsWith(`/comments/${c.id}`)).body = body.body;
    } else {
      state.comments = state.comments.filter((c) => !path.endsWith(`/comments/${c.id}`));
    }
    return null;
  };
  const now = () => state.now;
  const read = () => readLocks({ api, now });
  const run = (session, ...args) =>
    main(args, { api, now, env: { CLAUDE_CODE_SESSION_ID: session }, print: (text) => { state.output = text; }, sleep: (ms) => { state.now += ms; state.onSleep?.(); } });
  return { state, run, read, holder: () => read()[0]?.session };
}

const merge = (session_id, command = "gh pr merge 5 --merge") => ({
  session_id,
  tool_name: "Bash",
  tool_input: { command },
});

test("the first session holds the lock and the next one is in line", () => {
  const { run, holder, state } = board();
  assert.equal(run("a", "take"), 0);
  assert.equal(run("b", "take", "--minutes", "180"), 4);
  assert.equal(state.output, "1. a until 2026-01-01T02:00:00.000Z\n2. b until 2026-01-01T03:00:00.000Z");
  assert.equal(run("a", "take"), 0);
  assert.equal(state.comments.length, 2);
  assert.equal(run("a", "release"), 0);
  assert.equal(state.output, "1. b until 2026-01-01T03:00:00.000Z");
  assert.equal(holder(), "b");
  run("b", "release");
  assert.equal(run("a", "status"), 0);
  assert.equal(state.output, "merge lock free");
});

test("two sessions that take the lock at the same time never both hold it", () => {
  const { run, holder, state } = board();
  let other;
  state.beforePost = () => {
    state.beforePost = null;
    other = run("b", "take");
  };
  assert.equal(run("a", "take"), 4);
  assert.equal(other, 0);
  assert.equal(holder(), "b");
});

test("the guard refuses a merge only while another session holds a live lock", () => {
  const { run, read, state } = board();
  assert.equal(mergeDenial(merge("b"), read), "");
  run("a", "take", "--minutes", "10");
  assert.match(mergeDenial(merge("b"), read), /session a holds the merge lock/);
  assert.equal(mergeDenial(merge("a"), read), "");
  state.now += 10 * MINUTE;
  assert.equal(mergeDenial(merge("b"), read), "");
});

const LINE = "MERGE-LOCK session:a expires:2026-01-01T01:00:00Z";
const readWith = (comments, access) => {
  const lookups = [];
  const api = (_method, path) => {
    if (!path.includes("/collaborators/")) return comments;
    lookups.push(path);
    return access(path);
  };
  return { api, lookups, locks: () => readLocks({ api, now: () => START }).length };
};
const lock = (login, body = LINE) => ({ id: 1, body, user: login && { login }, author_association: "OWNER" });

test("only a whole lock line of an account with write access counts", () => {
  const counted = (permission, body) => readWith([lock("x", body)], () => ({ permission })).locks();
  assert.equal(counted("admin"), 1);
  assert.equal(counted("write"), 1);
  assert.equal(counted("admin", `${LINE}\n\n---\n_a footer that the platform adds_`), 1);
  assert.equal(counted("read"), 0);
  assert.equal(counted("none"), 0);
  assert.equal(counted("admin", `Quote: ${LINE}`), 0);
  assert.equal(counted("admin", "MERGE-LOCK session:a expires:soon"), 0);
  assert.equal(readWith([lock(null)], () => ({ permission: "admin" })).locks(), 0);
});

test("access is looked up once per author and only for a live lock", () => {
  const ended = "MERGE-LOCK session:a expires:2025-12-31T23:59:00Z";
  const { locks, lookups } = readWith([lock("x"), lock("x"), lock("y"), lock("z", "chatter"), lock("z", ended)], () => ({ permission: "write" }));
  assert.equal(locks(), 3);
  assert.deepEqual(lookups, ["x", "y"].map((login) => `repos/Iqleb/Iqleb/collaborators/${login}/permission`));
});

test("an account that GitHub does not know has no access, and any other failed lookup never frees the lock", () => {
  const failing = (message) => readWith([lock("x")], () => { throw new Error(message); });
  assert.equal(failing("gh: Not Found (HTTP 404)").locks(), 0);
  const { api, locks } = failing("gh: Server Error (HTTP 502)");
  assert.throws(locks, /HTTP 502/);
  const printed = [];
  assert.equal(main(["take"], { api, now: () => START, env: { CODEX_SESSION_ID: "b" }, print: (text) => printed.push(text) }), 1);
  assert.deepEqual(printed, ["gh: Server Error (HTTP 502)"]);
});

test("wrong arguments exit 2 and a failed GitHub call exits 1", () => {
  const { run } = board();
  for (const args of [[], ["steal"], ["take", "x"], ["take", "--minutes", "0"], ["take", "--minutes", "181"], ["take", "--minutes", "x"]]) {
    assert.equal(run("a", ...args), 2, args.join(" "));
  }
  assert.equal(run("", "take"), 2);
  const api = () => { throw new Error("offline"); };
  assert.equal(main(["status"], { api, env: { CODEX_SESSION_ID: "a" }, print: () => {} }), 1);
});

test("a lock that cannot be read holds up nobody", () => {
  assert.equal(mergeDenial(merge("a"), () => { throw new Error("offline"); }), "");
});

test("the guard looks at merges into main and at nothing else", () => {
  const { run, read } = board();
  run("a", "take");
  const refused = (payload) => mergeDenial(payload, read) !== "";
  for (const command of [
    "gh pr merge 5 --merge",
    "gh -R o/r pr merge 5",
    "gh api -X PUT repos/o/r/pulls/5/merge -f sha=x",
    "git push origin main",
    "git push origin HEAD:main && echo ok",
    "git -C x push origin +main",
    'git push origin "main"',
    "cd x && gh pr merge 5",
    "if true; then gh pr merge 5; fi",
    "for p in 5; do time gh pr merge $p; done",
    "gh api -X PUT \\\n  repos/o/r/pulls/5/merge",
    "gh pr `\r\n merge 5",
    "git --no-pager push origin main",
    "node scripts/watch-command.mjs --name m -- gh pr merge 5",
    "git push origin HEAD:refs/heads/main",
    "if gh pr merge 5; then :; fi",
    "while ! gh pr merge 5; do :; done",
    "until gh pr merge 5; do :; done",
    "if false; then :; else gh pr merge 5; fi",
    "{ gh pr merge 5; }",
    "sudo env A=1 gh pr merge 5",
    "gh --repo=o/r pr merge 5",
    "gh pr -R o/r merge 5",
    "git commit -F - <<'EOF'\ntext\nEOF\ngh pr merge 5",
    "cat <<EOF && gh pr merge 5\ntext\nEOF",
  ]) {
    assert.equal(refused(merge("b", command)), true, command);
  }
  assert.equal(refused({ session_id: "b", tool_name: "mcp__github__merge_pull_request" }), true);
  for (const command of [
    "git merge origin/main",
    "git fetch origin main",
    "git push origin feature/main-menu",
    "git push -u origin main-menu",
    "git push origin fix/main",
    "git push origin topic; git log main",
    "git push origin topic # not main",
    'git commit -m "Refuse a push to main"',
    'git stash push -m "rebase onto main"',
    'grep -rn "gh pr merge" docs',
    'gh pr create --body "Refuses gh pr merge and pulls/5/merge"',
    "gh pr list | grep merge",
    "git commit -F - <<'EOF'\nsubject\n\ngh pr merge is now held\nEOF",
    "gh pr -R o/r view 5 --json mergeable",
    "gh api repos/o/r/pulls/5",
  ]) {
    assert.equal(refused(merge("b", command)), false, command);
  }
  assert.equal(refused({ session_id: "b", tool_name: "Read" }), false);
});

test("both hooks deny in the form their agent reads", { skip: process.platform === "win32" && "the fake gh is a POSIX shell script" }, () => {
  const dir = mkdtempSync(join(tmpdir(), "iqleb-merge-lock-"));
  try {
    const expires = new Date(Date.now() + 30 * MINUTE).toISOString();
    const comments = [{ id: 1, body: `MERGE-LOCK session:a expires:${expires}`, user: OWNER }];
    writeFileSync(join(dir, "comments.json"), JSON.stringify(comments));
    writeFileSync(join(dir, "gh"), `#!/bin/sh\ncase "$4" in *${ACCESS}) echo '{"permission":"admin"}' ;; *) cat "${join(dir, "comments.json")}" ;; esac\n`);
    chmodSync(join(dir, "gh"), 0o755);
    const hook = (agent, session) =>
      spawnSync(process.execPath, [fileURLToPath(new URL(`../.${agent}/hooks/guard-merge.mjs`, import.meta.url))], {
        input: JSON.stringify(merge(session)),
        encoding: "utf8",
        env: { ...process.env, PATH: `${dir}${delimiter}${process.env.PATH}` },
      });
    const claude = hook("claude", "b");
    assert.equal(claude.status, 2);
    assert.match(claude.stderr, /session a holds the merge lock/);
    const codex = hook("codex", "b");
    assert.equal(codex.status, 0);
    assert.equal(JSON.parse(codex.stdout).hookSpecificOutput.permissionDecision, "deny");
    for (const agent of ["claude", "codex"]) {
      const allowed = hook(agent, "a");
      assert.deepEqual([allowed.status, allowed.stdout, allowed.stderr], [0, "", ""]);
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("the command line reads and posts through gh", { skip: process.platform === "win32" && "the fake gh is a POSIX shell script" }, () => {
  const dir = mkdtempSync(join(tmpdir(), "iqleb-merge-lock-"));
  try {
    writeFileSync(join(dir, "gh"), `#!/bin/sh\necho "$*" >> "${dir}/log"\ncat >> "${dir}/log"\n[ "$3" = GET ] && echo "[]"\nexit 0\n`);
    chmodSync(join(dir, "gh"), 0o755);
    const before = Date.now();
    const result = spawnSync(process.execPath, [fileURLToPath(new URL("merge-lock.mjs", import.meta.url)), "take"], {
      encoding: "utf8",
      env: { ...process.env, CLAUDE_CODE_SESSION_ID: "a", PATH: `${dir}${delimiter}${process.env.PATH}` },
    });
    assert.equal(result.status, 4);
    assert.equal(result.stdout, "merge lock free\n");
    const log = readFileSync(join(dir, "log"), "utf8");
    const comments = "repos/Iqleb/Iqleb/issues/6607/comments";
    const since = Date.parse(log.match(/^api -X GET (\S+)\?per_page=100&since=(\S+)$/m)[2]);
    assert.ok(log.startsWith(`api -X GET ${comments}?`));
    assert.ok(since >= before - 180 * MINUTE && since <= Date.now() - 180 * MINUTE);
    assert.ok(log.includes(`api -X POST ${comments} --input -\n{"body":"MERGE-LOCK session:a expires:`));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("both agents run the guard before a shell command and a merge tool", () => {
  for (const file of [".claude/settings.json", ".codex/hooks.json"]) {
    const { hooks } = JSON.parse(readFileSync(new URL(`../${file}`, import.meta.url), "utf8"));
    const [group] = hooks.PreToolUse.filter((entry) => JSON.stringify(entry).includes("/hooks/guard-merge.mjs"));
    for (const tool of ["Bash", ...(file.startsWith(".claude") ? ["PowerShell"] : []), "mcp__github__merge_pull_request"]) assert.match(tool, new RegExp(group.matcher), file);
  }
});

test("take --wait returns when the lock ahead ends and counts the minutes from then", () => {
  const { run, state } = board();
  run("a", "take", "--minutes", "180");
  assert.equal(run("b", "take", "--wait", "--minutes", "30"), 0);
  assert.equal(state.output, `1. b until ${new Date(state.now + 30 * MINUTE).toISOString()}`);
  assert.ok(state.now >= START + 180 * MINUTE && state.now < START + 181 * MINUTE);
});

test("a waiting session keeps its place and a dead one loses it", () => {
  const { run, state, read } = board();
  run("a", "take", "--minutes", "180");
  let polls = 0;
  let seen;
  state.onSleep = () => {
    if (++polls === 1) run("dead", "take", "--minutes", "20");
    if (polls === 2) run("c", "take", "--minutes", "180");
    if (polls === 300) seen = read().map((lock) => lock.session);
  };
  assert.equal(run("b", "take", "--wait"), 0);
  assert.ok(state.now < START + 181 * MINUTE);
  assert.deepEqual(seen, ["a", "b", "c"]);
});

test("a wait never renews a place that is about to end, because another session may hold the lock by then", () => {
  const { run, state, holder } = board();
  run("b", "take", "--minutes", "4");
  run("c", "take", "--minutes", "10");
  assert.equal(run("b", "take", "--wait"), 0);
  assert.ok(state.now >= START + 10 * MINUTE);
  assert.equal(holder(), "b");
  assert.equal(state.comments.filter((c) => c.body.includes("session:b ")).length, 1);
});

test("a holder that waits again gets the new minutes", () => {
  const { run, state } = board();
  run("a", "take", "--minutes", "30");
  assert.equal(run("a", "take", "--wait", "--minutes", "180"), 0);
  assert.equal(state.output, "1. a until 2026-01-01T03:00:00.000Z");
  assert.equal(state.comments.length, 1);
});

test("a wait outlasts a short GitHub failure and ends with exit 1 on a long one", () => {
  const { state } = board();
  const wait = (failures) => {
    let calls = 0;
    const comments = [];
    const api = (method, path, body) => {
      if (calls++ < failures) throw new Error("offline");
      if (path.endsWith(ACCESS)) return { permission: "admin" };
      if (method === "GET") return comments;
      if (method === "POST") comments.push({ id: 1, body: body.body, user: OWNER });
      else comments[0].body = body.body;
      return null;
    };
    return main(["take", "--wait"], { api, now: () => state.now, env: { CODEX_SESSION_ID: "a" }, print: () => {}, sleep: (ms) => { state.now += ms; } });
  };
  assert.equal(wait(9), 0);
  assert.equal(wait(10), 1);
});

test("only take accepts --wait", () => {
  const { run } = board();
  assert.equal(run("a", "release", "--wait"), 2);
  assert.equal(run("a", "status", "--wait"), 2);
});

test("a wait that cannot read its own place back stops after three posts", () => {
  let posts = 0;
  const api = (method) => (method === "GET" ? [] : void (posts += 1));
  const env = { CLAUDE_CODE_SESSION_ID: "a" };
  assert.equal(main(["take", "--wait"], { api, now: () => START, env, print: () => {}, sleep: () => {} }), 1);
  assert.equal(posts, 3);
});
