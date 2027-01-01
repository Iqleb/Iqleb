import { isAbsolute, resolve } from "node:path";
import { protectedFileReason } from "../../.agents/policy/changed-files.mjs";
import { normalizeCwd, readStdin, repoRelativePath, repoRoot } from "./lib.mjs";

function findProtectedFileReason(cwd, rawPaths) {
  const normalizedCwd = normalizeCwd(cwd);
  const root = repoRoot(normalizedCwd);
  for (const rawPath of rawPaths) {
    if (!rawPath) continue;
    const absolute = isAbsolute(rawPath) ? rawPath : resolve(normalizedCwd, rawPath);
    const reason = protectedFileReason(repoRelativePath(root, absolute));
    if (reason) return reason;
  }
  return "";
}

export async function runGuardHook({ extractPaths, onDeny }) {
  const payload = JSON.parse(await readStdin());
  const reason = findProtectedFileReason(payload.cwd, extractPaths(payload));
  if (reason) {
    onDeny(reason);
    return;
  }
  process.exit(0);
}
