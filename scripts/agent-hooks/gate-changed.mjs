import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { isFrontendRelevant, isRustRelevant } from "../../.agents/policy/changed-files.mjs";
import { classifyCommentOnly } from "../ci/comment-only.mjs";
import { git, gitPath, normalizeCwd, readStdin, repoRoot, sanitizeSessionId } from "./lib.mjs";

function exitIfSweepRunning(root) {
  let names;
  try {
    names = readdirSync(gitPath(root, "iqleb-mutation-sweep"));
  } catch {
    return;
  }
  for (const name of names.filter((entry) => /^[1-9]\d*$/.test(entry))) {
    try {
      process.kill(Number(name), 0);
    } catch (error) {
      if (error.code !== "EPERM") continue;
    }
    console.error(
      `Stop gate: a mutation sweep (pid ${name}) is running and mutating files in this ` +
        "checkout, so the fast checks are skipped; they run again at the first stop after it ends."
    );
    process.exit(0);
  }
}

function readSessionBase(root, marker) {
  const markerPath = gitPath(root, marker);
  if (!markerPath) return "";
  try {
    const recorded = readFileSync(markerPath, "utf8").trim();
    return recorded
      ? git(root, ["rev-parse", "--verify", "--quiet", `${recorded}^{commit}`]).trim()
      : "";
  } catch {
    return "";
  }
}

function computeSignature({ root, base, relevantFiles, signatureVersion }) {
  const hash = createHash("sha256");
  hash.update(`${signatureVersion}\0`);
  hash.update(base);
  hash.update("\0");
  hash.update(git(root, ["rev-parse", "HEAD"]).trim());
  for (const file of relevantFiles) {
    hash.update("\0");
    hash.update(file);
    hash.update("\0");
    try {
      hash.update(readFileSync(resolve(root, file)));
    } catch {
      hash.update("<missing>");
    }
  }
  return hash.digest("hex");
}

function runFastChecks(root, { touchedRust, touchedFrontend }) {
  const failures = [];
  if (touchedRust) {
    const result = spawnSync(
      "cargo",
      ["clippy", "--workspace", "--locked", "--", "-D", "warnings"],
      { cwd: root, encoding: "utf8" }
    );
    if (result.status !== 0) {
      failures.push(
        "cargo clippy --workspace --locked -- -D warnings:\n" +
          `${result.stdout || ""}\n${result.stderr || result.error?.message || ""}`
      );
    }
  }

  if (touchedFrontend) {
    const result =
      process.platform === "win32"
        ? spawnSync(process.env.ComSpec || "cmd.exe", ["/d", "/s", "/c", "pnpm typecheck"], {
            cwd: root,
            encoding: "utf8",
          })
        : spawnSync("pnpm", ["typecheck"], { cwd: root, encoding: "utf8" });
    if (result.status !== 0) {
      failures.push(
        `pnpm typecheck:\n${result.stdout || ""}\n` +
          `${result.stderr || result.error?.message || ""}`
      );
    }
  }
  return failures;
}

export async function runGateChangedHook({
  vendorPrefix,
  defaultBaseMarker,
  signatureVersion,
  skipWhenStopHookActive,
  failureHeader,
  onFailure,
}) {
  const payload = JSON.parse(await readStdin());
  if (skipWhenStopHookActive && payload.stop_hook_active) process.exit(0);

  const cwd = normalizeCwd(payload.cwd);
  const root = repoRoot(cwd);
  const sessionId = sanitizeSessionId(payload.session_id);

  exitIfSweepRunning(root);

  const changed = new Set();
  for (const file of git(root, ["diff", "--name-only", "-z", "HEAD"]).split("\0")) {
    if (file) changed.add(file);
  }
  for (const file of git(root, ["ls-files", "--others", "--exclude-standard", "-z"]).split("\0")) {
    if (file) changed.add(file);
  }

  const baseMarker = sessionId
    ? `${vendorPrefix}-session-base-${sessionId}`
    : defaultBaseMarker;
  const base =
    readSessionBase(root, baseMarker) || git(root, ["merge-base", "origin/main", "HEAD"]).trim();
  if (base) {
    for (const file of git(root, ["diff", "--name-only", "-z", base, "HEAD"]).split("\0")) {
      if (file) changed.add(file);
    }
  }

  if (changed.size === 0) process.exit(0);

  const relevantFiles = [...changed]
    .filter((file) => isRustRelevant(file) || isFrontendRelevant(file))
    .sort();
  if (relevantFiles.length === 0) process.exit(0);

  if (base && classifyCommentOnly(root, { base }).commentOnly) process.exit(0);

  const signature = computeSignature({ root, base, relevantFiles, signatureVersion });
  const cacheName = sessionId
    ? `${vendorPrefix}-stop-gate-${sessionId}.sha256`
    : `${vendorPrefix}-stop-gate.sha256`;
  const cachePath = gitPath(root, cacheName);
  if (cachePath) {
    try {
      if (readFileSync(cachePath, "utf8").trim() === signature) process.exit(0);
    } catch {}
  }

  const failures = runFastChecks(root, {
    touchedRust: relevantFiles.some(isRustRelevant),
    touchedFrontend: relevantFiles.some(isFrontendRelevant),
  });

  if (failures.length > 0) {
    exitIfSweepRunning(root);
    onFailure({ payload, message: failureHeader + failures.join("\n\n") });
    return;
  }

  if (cachePath) {
    try {
      writeFileSync(cachePath, `${signature}\n`, "utf8");
    } catch (error) {
      console.error(`gate-changed: could not write cache: ${error.message}`);
    }
  }

  process.exit(0);
}
