#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, rmSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const USAGE = 'usage: node scripts/public-export.mjs <new folder> --author "Name <id+login@users.noreply.github.com>" [--commit <commit, default origin/main>]';
const NAME = "Iqleb";
const OLD_OWNER = ["ahed", "jneed"].join("-");
const NEW_OWNER = "Iqleb";
const STATUS = "docs/ci.md";
const PRIVATE_STATUS = "**Live checks: none.**";
const PUBLIC_STATUS = "**Live checks: `CI`.**";
const SEEDS = "core/fuzz/corpus/";
const RECORD_LINK = new RegExp(String.raw`\[((?:[^\[\]]|\[[^\[\]]*\])*)\]\(https://github\.com/${OLD_OWNER}/${NAME}/(?:issues|pull|commit|actions/runs)/[0-9a-f]+[^)\s]*\)`, "g");
const ADDRESS = new RegExp(String.raw`${OLD_OWNER}(\\?/|%2F)(${NAME})(?![\w-])`, "gi");
const OWNER_FIELD = new RegExp(`owner: "${OLD_OWNER}", name: "${NAME}"`, "g");
const SECRETS = {
  "private key": /-----BEGIN (?:[A-Z]+ )*PRIVATE KEY-----\s+[A-Za-z0-9+/=]{40}/,
  "access token": /\b(?:gh[pousr]_[A-Za-z0-9]{36}|github_pat_[A-Za-z0-9_]{60}|AKIA[0-9A-Z]{16}|sk-ant-[A-Za-z0-9-]{30}|xox[baprs]-[0-9A-Za-z-]{20})/,
  "home folder of the owner": /[\\/](?:Users|home)[\\/]+ahed/i,
};

export function publicText(file, text) {
  if (file.startsWith(SEEDS)) return text;
  let result = file.endsWith(".md") ? text.replace(RECORD_LINK, "$1") : text;
  result = result.replace(ADDRESS, `${NEW_OWNER}$1$2`).replace(OWNER_FIELD, `owner: "${NEW_OWNER}", name: "${NAME}"`);
  if (file !== STATUS) return result;
  if (result.split(PRIVATE_STATUS).length !== 2) throw new Error(`${STATUS} must hold ${PRIVATE_STATUS} once`);
  return result.replace(PRIVATE_STATUS, PUBLIC_STATUS);
}

export function findings(file, text, addresses) {
  const found = Object.entries(SECRETS).filter(([, pattern]) => pattern.test(text)).map(([name]) => name);
  const lower = text.toLowerCase();
  if (addresses.some((address) => lower.includes(address))) found.push("e-mail address of a commit");
  return found.map((name) => `${file}: ${name}`);
}

function git(cwd, args, { input = "", env = {} } = {}) {
  const run = spawnSync("git", args, { cwd, input, env: { ...process.env, ...env }, maxBuffer: 2 ** 31 });
  if (run.error || run.status !== 0) throw new Error(`git ${args[0]} failed: ${run.error?.message ?? run.stderr}`);
  return run.stdout;
}

function* blobs(folder, entries) {
  const data = git(folder, ["cat-file", "--batch"], { input: entries.map(({ id }) => `${id}\n`).join("") });
  let at = 0;
  for (const entry of entries) {
    const start = data.indexOf(10, at) + 1;
    const size = Number(data.toString("latin1", at, start).split(" ")[2]);
    at = start + size + 1;
    yield { ...entry, bytes: data.subarray(start, start + size) };
  }
}

export function exportPublic({ source, folder, author, commit = "origin/main" }) {
  const [, name, email] = /^([^<>]+) <([^<>\s]+@users\.noreply\.github\.com)>$/.exec(author ?? "") ?? [];
  if (!email) throw new Error("--author needs a GitHub no-reply address");
  if (existsSync(folder) && readdirSync(folder).length) throw new Error(`${folder} is not empty`);
  const text = (cwd, ...args) => git(cwd, args).toString().trim();
  const sha = text(source, "rev-parse", "--verify", `${commit}^{commit}`);
  const addresses = [...new Set(text(source, "log", "--format=%ae%n%ce", sha).toLowerCase().split("\n"))].filter((address) => address.includes("@") && !/noreply|@example\./.test(address));

  git(source, ["init", "--quiet", "--initial-branch=main", folder]);
  git(folder, ["fetch", "--quiet", "--depth=1", "--no-tags", path.resolve(source, text(source, "rev-parse", "--git-common-dir")), sha]);
  git(folder, ["read-tree", sha]);
  const entries = git(folder, ["ls-files", "--stage", "-z"]).toString().split("\0").filter(Boolean).map((line) => {
    const [, mode, id, file] = /^(\d+) (\w+) \d\t([\s\S]+)$/.exec(line);
    return { mode, id, file };
  });
  const problems = [];
  const changed = [];
  for (const { mode, file, bytes } of blobs(folder, entries)) {
    const before = bytes.toString("latin1");
    const after = bytes.includes(0) ? before : publicText(file, before);
    problems.push(...findings(file, after, addresses));
    if (after === before) continue;
    const id = git(folder, ["hash-object", "-w", "--stdin"], { input: Buffer.from(after, "latin1") }).toString().trim();
    changed.push(`${mode} ${id}\t${file}\0`);
  }
  if (problems.length) throw new Error(`not exported, remove these from the private repository first:\n  ${problems.join("\n  ")}`);
  git(folder, ["update-index", "-z", "--index-info"], { input: changed.join("") });
  const who = { GIT_AUTHOR_NAME: name, GIT_AUTHOR_EMAIL: email, GIT_COMMITTER_NAME: name, GIT_COMMITTER_EMAIL: email };
  const root = git(folder, ["commit-tree", text(folder, "write-tree"), "-m", `Import ${NAME}`], { env: who }).toString().trim();
  git(folder, ["update-ref", "refs/heads/main", root]);
  for (const left of ["FETCH_HEAD", "shallow"]) rmSync(path.join(folder, ".git", left), { force: true });
  git(folder, ["reset", "--quiet", "--hard"]);
  git(folder, ["reflog", "expire", "--expire=now", "--all"]);
  git(folder, ["gc", "--quiet", "--prune=now"]);
  return { sha, root, files: entries.length, changed: changed.length };
}

function main(argv) {
  const options = { source: path.resolve(import.meta.dirname, "..") };
  const args = [...argv];
  while (args.length) {
    const arg = args.shift();
    if (arg === "--author" || arg === "--commit") options[arg.slice(2)] = args.shift();
    else if (!arg.startsWith("-") && !options.folder) options.folder = path.resolve(arg);
    else throw new Error(USAGE);
  }
  if (!options.folder || !options.author) throw new Error(USAGE);
  const { sha, root, files, changed } = exportPublic(options);
  console.log(`Exported ${sha} to ${options.folder}\n${files} files, ${changed} of them changed, one commit ${root}\nNothing was pushed.`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    console.error(`public-export: ${error.message}`);
    process.exitCode = 1;
  }
}
