#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { basename } from "node:path";
import { readStdin, normalizeCwd } from "../../scripts/agent-hooks/lib.mjs";

const RESET = "\x1b[0m";
const DIM = "\x1b[2m";
const GREEN = "\x1b[32m";
const YELLOW = "\x1b[33m";
const RED = "\x1b[31m";
const CYAN = "\x1b[36m";

let payload;
try {
  payload = JSON.parse(await readStdin());
} catch {
  process.exit(0);
}

const cwd = normalizeCwd(payload.workspace?.current_dir || payload.cwd);
const model = payload.model?.display_name || "Claude";
const project = basename(payload.workspace?.project_dir || cwd || "project");

function gitSummary() {
  const result = spawnSync(
    "git",
    ["status", "--porcelain=v1", "--branch", "--untracked-files=normal"],
    { cwd, encoding: "utf8", timeout: 1000 }
  );
  if (result.status !== 0) return "";

  const lines = result.stdout.trimEnd().split(/\r?\n/);
  const header = lines.shift() || "";
  let branch = payload.worktree?.branch || "";
  if (!branch && header.startsWith("## ")) {
    branch = header.slice(3).split("...")[0].split(" ")[0];
  }
  if (!branch) branch = "detached";

  let staged = 0;
  let modified = 0;
  let untracked = 0;
  for (const line of lines) {
    if (line.startsWith("??")) {
      untracked += 1;
      continue;
    }
    if (line[0] && line[0] !== " ") staged += 1;
    if (line[1] && line[1] !== " ") modified += 1;
  }

  const state = [
    staged ? `${GREEN}+${staged}${RESET}` : "",
    modified ? `${YELLOW}~${modified}${RESET}` : "",
    untracked ? `${RED}?${untracked}${RESET}` : "",
  ]
    .filter(Boolean)
    .join(" ");
  return `${CYAN}${branch}${RESET}${state ? ` ${state}` : ""}`;
}

const remainingRaw = payload.context_window?.remaining_percentage;
const remainingValue = remainingRaw == null ? Number.NaN : Number(remainingRaw);
const remaining = Number.isFinite(remainingValue)
  ? Math.max(0, Math.min(100, Math.round(remainingValue)))
  : null;
const contextColor = remaining === null || remaining >= 50
  ? GREEN
  : remaining >= 25
    ? YELLOW
    : RED;
const context = remaining === null
  ? `${DIM}context --${RESET}`
  : `${contextColor}context ${remaining}% left${RESET}`;

const costValue = Number(payload.cost?.total_cost_usd);
const cost = Number.isFinite(costValue) && costValue > 0
  ? ` | ${DIM}$${costValue.toFixed(2)}${RESET}`
  : "";
const session = payload.session_name ? ` | ${payload.session_name}` : "";
const git = gitSummary();

process.stdout.write(
  `[${model}] ${project}${git ? `@${git}` : ""} | ${context}${cost}${session}\n`
);
