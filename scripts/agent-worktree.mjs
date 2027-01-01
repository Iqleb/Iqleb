import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { main as issueCli } from "./agent-issue.mjs";
import { mark } from "./ci/withheld-check.mjs";
import { removeTree } from "./remove-tree.mjs";

const OWNER_FILE = "iqleb-agent-owner";
const LEFTOVERS_FILE = "iqleb-agent-leftovers";

export class Refusal extends Error {}

const refuse = (message) => {
  throw new Refusal(message);
};

const git = (cwd, ...args) =>
  execFileSync("git", args, { cwd, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 300_000 }).trim();

const tryGit = (cwd, ...args) => {
  try {
    return { ok: true, out: git(cwd, ...args) };
  } catch (error) {
    return { ok: false, out: String(error.stderr || error.message).trim() };
  }
};

const key = (p) => (process.platform === "win32" ? path.resolve(p).toLowerCase() : path.resolve(p));
const inside = (child, parent) => key(child) === key(parent) || key(child).startsWith(key(parent) + path.sep);

function locate(cwd, issue) {
  const common = git(cwd, "rev-parse", "--path-format=absolute", "--git-common-dir");
  const primary = path.dirname(common);
  const worktree = path.join(path.dirname(primary), `${path.basename(primary)}-issue-${issue}`);
  return { common, primary, worktree, leftovers: path.join(common, LEFTOVERS_FILE) };
}

function entryFor(ctx) {
  const block = git(ctx.primary, "worktree", "list", "--porcelain")
    .split(/\r?\n\r?\n/)
    .find((b) => {
      const listed = b.match(/^worktree (.+)$/m)?.[1];
      return listed && key(listed) === key(ctx.worktree);
    });
  return block && { branch: block.match(/^branch refs\/heads\/(.+)$/m)?.[1], locked: /^locked/m.test(block) };
}

function unlinkLinks(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isSymbolicLink()) fs.unlinkSync(p);
    else if (entry.isDirectory() && entry.name !== ".git") unlinkLinks(p);
  }
}

function recorded(ctx) {
  return fs.existsSync(ctx.leftovers) ? fs.readFileSync(ctx.leftovers, "utf8").split("\n").filter(Boolean) : [];
}

function deleteDirectory(ctx, owner) {
  const line = `${owner}\t${ctx.worktree}`;
  const others = recorded(ctx).filter((l) => l !== line);
  try {
    removeTree(ctx.worktree);
    fs.writeFileSync(ctx.leftovers, others.map((l) => `${l}\n`).join(""));
    return "removed";
  } catch (error) {
    fs.writeFileSync(ctx.leftovers, [...others, line].map((l) => `${l}\n`).join(""));
    return `left ${ctx.worktree} (${error.code}: a process still uses it); it is unregistered, so close that process and rerun this command`;
  }
}

function syncIssue(ctx, cli, args) {
  const repo = tryGit(ctx.primary, "config", "--get", "remote.origin.url").out.match(/^(?:(?:https?|ssh):\/\/)?(?:[^@/\s]+@)?github\.com[:/]([\w.-]+\/[\w.-]+?)(?:\.git)?\/?$/)?.[1];
  if (!repo) return { code: 0, said: "skipped (origin is not a GitHub repository)" };
  let text = "";
  const code = cli([...args, "--repo", repo], { out: (chunk) => (text += chunk), err: (chunk) => (text += chunk) });
  return { code, said: text.trim().split("\n").at(-1).replace(/^agent-issue: /, "") };
}

const claimLine = ({ code, said }) => `claim: ${code === 0 ? said : `warning: not synced with GitHub (${said})`}`;

export function start(cwd, issue, slug, owner, { withheld = false, cli = issueCli } = {}) {
  const ctx = locate(cwd, issue);
  const branch = `feature/issue-${issue}-${slug}`;
  git(ctx.primary, "fetch", "origin", "main");
  const claim = syncIssue(ctx, cli, ["claim", issue, "--branch", branch, "--session", owner]);
  if (claim.code === 4) refuse(claim.said);
  git(ctx.primary, "worktree", "add", "--no-track", "-b", branch, ctx.worktree, "origin/main");
  fs.writeFileSync(path.join(git(ctx.worktree, "rev-parse", "--absolute-git-dir"), OWNER_FILE), `${owner}\n${branch}\n`);
  if (withheld) mark(ctx.worktree);
  return `${claimLine(claim)}\n${ctx.worktree} on ${branch}${withheld ? " (withheld)" : ""}`;
}

export function finish(cwd, issue, owner, { abandoned = false, cli = issueCli } = {}) {
  const ctx = locate(cwd, issue);
  if (inside(cwd, ctx.worktree)) refuse(`run this from outside ${ctx.worktree}`);
  const entry = entryFor(ctx);
  if (!entry) {
    if (!recorded(ctx).includes(`${owner}\t${ctx.worktree}`)) refuse(`this session has no worktree at ${ctx.worktree}`);
    return `worktree: ${deleteDirectory(ctx, owner)}`;
  }
  const marker = path.join(git(ctx.worktree, "rev-parse", "--absolute-git-dir"), OWNER_FILE);
  const [markedOwner, markedBranch] = fs.existsSync(marker) ? fs.readFileSync(marker, "utf8").split("\n") : [];
  if (markedOwner !== owner) refuse(`${ctx.worktree} was not created by this session`);
  if (entry.branch !== markedBranch) refuse(`${ctx.worktree} is not on ${markedBranch}, the branch start created`);
  if (entry.locked) refuse(`${ctx.worktree} is locked with git worktree lock`);
  const nested = [...git(ctx.primary, "worktree", "list", "--porcelain").matchAll(/^worktree (.+)$/gm)]
    .map((match) => match[1])
    .find((listed) => key(listed).startsWith(key(ctx.worktree) + path.sep));
  if (nested) refuse(`${nested} is another worktree inside ${ctx.worktree}`);
  git(ctx.primary, "fetch", "--prune", "origin");
  if (git(ctx.worktree, "status", "--porcelain", "--untracked-files=all")) refuse(`${ctx.worktree} has uncommitted changes`);
  const tip = git(ctx.worktree, "rev-parse", "HEAD");
  const merged = tryGit(ctx.primary, "merge-base", "--is-ancestor", tip, "origin/main").ok;
  if (!merged && !abandoned) refuse(`${entry.branch} is not merged into origin/main`);
  if (git(ctx.primary, "rev-list", tip, "--not", "--remotes=origin")) refuse(`${entry.branch} has commits that are not on origin`);
  git(ctx.worktree, "switch", "--detach", "--quiet", "origin/main");
  const local = tryGit(ctx.worktree, "branch", "-d", entry.branch);
  unlinkLinks(ctx.worktree);
  const removed = tryGit(ctx.primary, "worktree", "remove", ctx.worktree);
  const tree = entryFor(ctx) ? `kept (${removed.out})` : fs.existsSync(ctx.worktree) ? deleteDirectory(ctx, owner) : "removed";
  const remoteTip = tryGit(ctx.primary, "ls-remote", "origin", `refs/heads/${entry.branch}`);
  const remoteSha = remoteTip.out.split(/\s/)[0];
  const remote = !merged
    ? "kept (not merged)"
    : !remoteTip.ok
      ? `kept (${remoteTip.out})`
      : !remoteSha
        ? "already gone"
        : remoteSha !== tip
          ? "kept (it moved after this session pushed it)"
          : tryGit(ctx.primary, "push", "origin", "--delete", entry.branch).ok
            ? "deleted"
            : "kept (push --delete failed)";
  return [
    `worktree: ${tree}`,
    `local branch ${entry.branch}: ${local.ok ? "deleted" : `kept (${local.out})`}`,
    `remote branch: ${remote}`,
    `primary checkout ${ctx.primary} was not touched`,
    claimLine(syncIssue(ctx, cli, ["release", issue, "--session", owner])),
  ].join("\n");
}

const readIfPresent = (file) => (fs.existsSync(file) ? fs.readFileSync(file, "utf8") : "");

const lstatIfPresent = (file) => {
  try {
    return fs.lstatSync(file);
  } catch (error) {
    if (error?.code === "ENOENT" || error?.code === "ENOTDIR") return null;
    throw error;
  }
};

const branchesInProgress = (admin) =>
  ["BISECT_START", "rebase-merge/head-name", "rebase-apply/head-name"].map((file) => readIfPresent(path.join(admin, file)).trim().replace(/^refs\/heads\//, ""));

function classify(dir, leftovers, common) {
  if (fs.lstatSync(dir).isSymbolicLink()) return { act: "remove", why: "a link left in place of a worktree" };
  const dotGit = path.join(dir, ".git");
  const isFile = fs.existsSync(dotGit) && fs.lstatSync(dotGit).isFile();
  if (fs.existsSync(dotGit) && !isFile) return { act: "keep", why: "a separate repository" };
  const gitdir = isFile ? fs.readFileSync(dotGit, "utf8").match(/^gitdir: ([^\r\n]+)$/m)?.[1].trim() : undefined;
  if (!gitdir) return leftovers.some((p) => key(p) === key(dir)) ? { act: "remove", why: "recorded as a leftover" } : { act: "keep", why: "not an orphaned worktree" };
  const admin = path.resolve(dir, gitdir);
  const worktreesDir = path.join(common, "worktrees");
  if (!inside(admin, worktreesDir) || key(path.dirname(admin)) !== key(worktreesDir)) return { act: "keep", why: "a worktree of another repository" };
  if (!fs.existsSync(admin)) return { act: "remove", why: `its git directory ${gitdir} is gone` };
  const home = readIfPresent(path.join(admin, "gitdir")).trim();
  if (home && fs.existsSync(path.resolve(admin, home))) return { act: "keep", why: "a copy of a registered worktree" };
  return { act: "repair", admin: path.basename(admin), why: "a moved worktree whose git directory still exists" };
}

function removeOrphan(dir) {
  if (fs.lstatSync(dir).isSymbolicLink()) return fs.unlinkSync(dir);
  unlinkLinks(dir);
  removeTree(dir);
}

export function clean(cwd, { apply = false } = {}) {
  const common = git(cwd, "rev-parse", "--path-format=absolute", "--git-common-dir");
  const primary = path.dirname(common);
  const leftoversFile = path.join(common, LEFTOVERS_FILE);
  const leftoverLines = recorded({ leftovers: leftoversFile });
  const leftovers = leftoverLines.map((line) => line.split("\t").at(-1));
  const missingLeftovers = apply ? leftovers.filter((p) => !lstatIfPresent(p)).map((p) => key(p)) : [];
  git(primary, "fetch", "origin", "main");
  const blocks = git(primary, "worktree", "list", "--porcelain").split(/\r?\n\r?\n/).filter(Boolean);
  const registered = blocks.map((b) => b.match(/^worktree ([^\r\n]+)$/m)?.[1]).filter(Boolean);
  const children = (dir) => (fs.existsSync(dir) ? fs.readdirSync(dir).map((name) => path.join(dir, name)) : []);
  const checkedOut = new Set([
    ...blocks.map((b) => b.match(/^branch refs\/heads\/([^\r\n]+)$/m)?.[1]),
    ...[common, ...children(path.join(common, "worktrees"))].flatMap(branchesInProgress),
  ]);
  const candidates = [
    ...children(path.join(primary, ".claude", "worktrees")),
    ...children(path.dirname(primary)).filter((p) => path.basename(p).startsWith(`${path.basename(primary)}-issue-`)),
    ...leftovers,
  ]
    .filter((p, i, all) => all.findIndex((q) => key(q) === key(p)) === i)
    .filter((p) => !registered.some((listed) => inside(listed, p)) && !inside(primary, p))
    .filter((p) => {
      const stat = lstatIfPresent(p);
      return stat !== null && (stat.isSymbolicLink() || stat.isDirectory());
    });
  const branches = git(primary, "for-each-ref", "--merged", "refs/remotes/origin/main", "--format=%(refname:lstrip=2)%09%(objectname)", "refs/heads")
    .split("\n")
    .filter(Boolean)
    .map((line) => line.split("\t"))
    .filter(([name]) => name !== "main" && !checkedOut.has(name));
  const lines = [apply ? "applied" : "dry run: nothing changed; rerun with --apply to delete"];
  const plan = candidates.map((dir) => ({ dir, ...classify(dir, leftovers, common) }));
  const repairs = plan.filter((item) => item.act === "repair");
  let repairFailed = false;
  for (const { dir, why } of repairs) {
    const done = apply ? tryGit(primary, "worktree", "repair", dir) : { ok: true };
    repairFailed ||= !done.ok;
    lines.push(`directory ${dir}: ${!apply ? "would repair" : done.ok ? "repaired" : `kept (${done.out})`} (${why})`);
  }
  if (repairFailed) lines.push("worktree prune: skipped, because a repair failed and the prune would drop that worktree");
  else {
    const prune = spawnSync("git", ["worktree", "prune", "--verbose", ...(apply ? [] : ["--dry-run"])], { cwd: primary, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], timeout: 300_000 });
    if (prune.error || prune.signal || prune.status !== 0) {
      throw new Error(prune.error?.message || `${prune.stderr || ""}`.trim() || `git worktree prune failed (${prune.signal || `exit ${prune.status}`})`);
    }
    lines.push(
      ...[prune.stdout, prune.stderr]
        .join("\n")
        .split(/\r?\n/)
        .filter((line) => line && !repairs.some(({ admin }) => line.includes(`worktrees/${admin}:`)))
        .map((line) => `worktree prune: ${line}`),
    );
  }
  for (const [name, sha] of branches) {
    const done = apply ? tryGit(primary, "update-ref", "-d", `refs/heads/${name}`, sha) : { ok: true };
    lines.push(`branch ${name}: ${!apply ? "would delete (merged into origin/main)" : done.ok ? "deleted" : `kept (${done.out})`}`);
  }
  const removed = [...missingLeftovers];
  const failed = [];
  for (const { dir, act, why } of plan.filter((item) => item.act !== "repair")) {
    if (act === "keep") lines.push(`directory ${dir}: kept (${why})`);
    else if (!apply) lines.push(`directory ${dir}: would remove (${why})`);
    else {
      try {
        removeOrphan(dir);
        removed.push(key(dir));
        lines.push(`directory ${dir}: removed (${why})`);
      } catch (error) {
        if (!leftovers.some((p) => key(p) === key(dir))) failed.push(`clean\t${dir}`);
        lines.push(`directory ${dir}: kept (${error.code}: a process may still use it)`);
      }
    }
  }
  const remaining = [...leftoverLines.filter((line) => !removed.includes(key(line.split("\t").at(-1)))), ...failed];
  if (remaining.join("\n") !== leftoverLines.join("\n")) fs.writeFileSync(leftoversFile, remaining.map((line) => `${line}\n`).join(""));
  lines.push(`registered worktrees and ${path.join(primary, "node_modules")} were not touched`);
  return lines.join("\n");
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  const [command, issue, ...rest] = process.argv.slice(2);
  const ownerAt = rest.indexOf("--owner");
  const owner = (ownerAt >= 0 && rest[ownerAt + 1]) || process.env.CLAUDE_CODE_SESSION_ID || process.env.CODEX_SESSION_ID;
  try {
    if (command === "clean") {
      if (issue !== undefined && (issue !== "--apply" || rest.length)) refuse("usage: agent-worktree.mjs clean [--apply]");
    } else if (!/^\d+$/.test(issue ?? "") || !owner) refuse("usage: agent-worktree.mjs start <issue> <slug> [--withheld] | finish <issue> [--abandoned] [--owner <session-id>] | clean [--apply]");
    if (command === "start" && !/^[a-z0-9-]+$/.test(rest[0] ?? "")) refuse("start needs a lowercase slug");
    if (!["start", "finish", "clean"].includes(command)) refuse(`unknown command ${command}`);
    console.log(
      command === "clean"
        ? clean(process.cwd(), { apply: issue === "--apply" })
        : command === "start"
          ? start(process.cwd(), issue, rest[0], owner, { withheld: rest.includes("--withheld") })
          : finish(process.cwd(), issue, owner, { abandoned: rest.includes("--abandoned") }),
    );
  } catch (error) {
    console.error(error instanceof Refusal ? `refused: ${error.message}` : String(error.stderr || error.message).trim());
    process.exitCode = 1;
  }
}
