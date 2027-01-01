#!/usr/bin/env node
import { mkdirSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { git, normalizeCwd, readStdin } from "../../scripts/agent-hooks/lib.mjs";

const raw = await readStdin();
const payload = raw ? JSON.parse(raw) : {};
const cwd = normalizeCwd(payload.cwd);
const sessionId = /^[a-zA-Z0-9_-]+$/.test(payload.session_id || "")
  ? payload.session_id
  : "";
const head = git(cwd, ["rev-parse", "--verify", "HEAD"]).trim();
const marker = sessionId
  ? git(cwd, [
      "rev-parse",
      "--git-path",
      `codex-session-base-${sessionId}`,
    ]).trim()
  : "";

if (head && marker) {
  const markerPath = resolve(cwd, marker);
  const stateDir = dirname(markerPath);
  mkdirSync(stateDir, { recursive: true });
  try {
    writeFileSync(markerPath, `${head}\n`, { encoding: "utf8", flag: "wx" });
  } catch (error) {
    if (error.code !== "EEXIST") throw error;
  }

  const cutoff = Date.now() - 14 * 24 * 60 * 60 * 1000;
  for (const entry of readdirSync(stateDir)) {
    if (!/^codex-(?:session-base|stop-gate)-/.test(entry)) continue;
    const path = resolve(stateDir, entry);
    if (path === markerPath) continue;
    try {
      if (statSync(path).isFile() && statSync(path).mtimeMs < cutoff) {
        rmSync(path);
      }
    } catch {
      // Concurrent sessions may replace their own cache while this one starts.
    }
  }
}
