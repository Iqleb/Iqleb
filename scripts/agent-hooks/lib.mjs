import { spawnSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { dirname, isAbsolute, join, relative, resolve } from "node:path";

export async function readStdin() {
  const chunks = [];
  for await (const chunk of process.stdin) chunks.push(chunk);
  return Buffer.concat(chunks).toString("utf8");
}

export function normalizeCwd(cwd) {
  if (!cwd) return process.cwd();
  if (process.platform !== "win32") return cwd;
  const match = /^\/([a-zA-Z])\/(.*)$/.exec(cwd);
  if (!match) return cwd;
  return `${match[1].toUpperCase()}:\\${match[2].replaceAll("/", "\\")}`;
}

function physicalPath(targetPath) {
  try {
    return realpathSync.native(targetPath);
  } catch {
    return targetPath;
  }
}

export function repoRelativePath(root, targetPath) {
  const physicalRoot = physicalPath(root);
  const ancestors = [resolve(targetPath)];
  while (dirname(ancestors[0]) !== ancestors[0]) ancestors.unshift(dirname(ancestors[0]));
  for (const ancestor of ancestors) {
    const inside = relative(physicalRoot, physicalPath(ancestor));
    if (inside.startsWith("..") || isAbsolute(inside)) continue;
    const joined = join(inside, relative(ancestor, targetPath)).replaceAll("\\", "/");
    return joined === "." ? "" : joined;
  }
  return relative(root, targetPath).replaceAll("\\", "/");
}

export function git(cwd, args) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8" });
  if (result.status === 0) return result.stdout;
  const fallback = spawnSync("git", ["--work-tree", cwd, ...args], {
    cwd,
    encoding: "utf8",
  });
  return fallback.status === 0 ? fallback.stdout : "";
}

export function repoRoot(cwd) {
  return git(cwd, ["rev-parse", "--show-toplevel"]).trim() || cwd;
}

export function gitPath(root, name) {
  const target = git(root, ["rev-parse", "--git-path", name]).trim();
  if (!target) return "";
  return isAbsolute(target) ? target : resolve(root, target);
}

export function sanitizeSessionId(sessionId) {
  return /^[a-zA-Z0-9_-]+$/.test(sessionId || "") ? sessionId : "";
}
