#!/usr/bin/env node
import crypto from "node:crypto";
import fs from "node:fs";
import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import { parseArgs } from "node:util";

const USAGE = `usage: node scripts/ci/frontend-audit.mjs [--scope prod|all]

Runs \`pnpm audit --json\` (with --prod for the default scope) against the
committed pnpm-lock.yaml, which it never rewrites, and prints the pnpm version,
the lockfile sha256, the scan time and every advisory with its timestamps.
Prints PASS and exits 0 when the registry answered with no vulnerabilities,
FAIL and exits 1 when it reported any, and SKIP and exits 3 when no answer was
obtained (pnpm missing, no network, registry error, unreadable output): a SKIP
is never a pass. Exit 2 on a usage error.`;
const SEVERITIES = ["info", "low", "moderate", "high", "critical"];
const MAX_BUFFER = 64 * 1024 * 1024;
const TIMEOUT_MS = 120_000;

function runPnpm(args) {
  const result = spawnSync("pnpm", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: MAX_BUFFER, timeout: TIMEOUT_MS });
  if (result.error) return { status: null, stdout: "", stderr: String(result.error.message) };
  return { status: result.status, stdout: result.stdout, stderr: result.stderr };
}

export function classify(output) {
  let report;
  try {
    report = JSON.parse(output.stdout);
  } catch {
    return { verdict: "SKIP", reason: `no JSON report (exit ${output.status}): ${firstLine(output.stderr || output.stdout)}`, advisories: [] };
  }
  if (report?.error) return { verdict: "SKIP", reason: `${report.error.code ?? "error"}: ${firstLine(report.error.message ?? "")}`, advisories: [] };
  const counts = report?.metadata?.vulnerabilities;
  if (!counts || typeof report.advisories !== "object" || report.advisories === null) return { verdict: "SKIP", reason: "report has no advisories or vulnerability counts", advisories: [] };
  const advisories = Object.values(report.advisories).map((advisory) => ({
    id: advisory.github_advisory_id ?? advisory.id ?? "unknown",
    module: advisory.module_name ?? "unknown",
    severity: advisory.severity ?? "unknown",
    vulnerable: advisory.vulnerable_versions ?? "unknown",
    patched: advisory.patched_versions ?? "unknown",
    published: advisory.created ?? advisory.published ?? "unknown",
    updated: advisory.updated ?? "unknown",
    paths: [...new Set((advisory.findings ?? []).flatMap((finding) => finding.paths ?? []))],
  }));
  const total = SEVERITIES.reduce((sum, severity) => sum + (counts[severity] ?? 0), 0);
  const failed = total > 0 || advisories.length > 0;
  return { verdict: failed ? "FAIL" : "PASS", reason: failed ? `${total} vulnerabilities` : "no known vulnerabilities", advisories };
}

export function scan({ scope, run = runPnpm, lockfile = "pnpm-lock.yaml", now = () => new Date() }) {
  const version = run(["--version"]);
  const pnpmVersion = version.status === 0 ? version.stdout.trim() : "unavailable";
  const lockSha = fs.existsSync(lockfile) ? crypto.createHash("sha256").update(fs.readFileSync(lockfile)).digest("hex") : "missing";
  const args = scope === "prod" ? ["audit", "--prod", "--json"] : ["audit", "--json"];
  const outcome = version.status === 0 ? classify(run(args)) : { verdict: "SKIP", reason: `pnpm --version failed: ${firstLine(version.stderr)}`, advisories: [] };
  return { scope, pnpmVersion, lockSha, command: `pnpm ${args.join(" ")}`, scannedAt: now().toISOString(), ...outcome };
}

export function format(result) {
  const lines = [
    `command: ${result.command}`,
    `pnpm: ${result.pnpmVersion}`,
    `pnpm-lock.yaml sha256: ${result.lockSha}`,
    `scanned at (UTC): ${result.scannedAt}`,
    `scope: ${result.scope}`,
  ];
  for (const advisory of result.advisories) {
    lines.push(`advisory ${advisory.id} ${advisory.module} ${advisory.severity} vulnerable ${advisory.vulnerable} patched ${advisory.patched} published ${advisory.published} updated ${advisory.updated} via ${advisory.paths.join(", ") || "unknown"}`);
  }
  lines.push(`${result.verdict}: ${result.reason}`);
  return lines.join("\n");
}

export const EXIT = { PASS: 0, FAIL: 1, SKIP: 3 };

const firstLine = (text) => text.trim().split("\n")[0] ?? "";

function main(argv) {
  let options;
  try {
    options = parseArgs({ args: argv, options: { scope: { type: "string", default: "prod" }, help: { type: "boolean", short: "h" } }, strict: true }).values;
  } catch (error) {
    console.error(`${error.message}\n${USAGE}`);
    return 2;
  }
  if (options.help) {
    console.log(USAGE);
    return 0;
  }
  if (!["prod", "all"].includes(options.scope)) {
    console.error(USAGE);
    return 2;
  }
  const result = scan({ scope: options.scope });
  console.log(format(result));
  return EXIT[result.verdict];
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) process.exitCode = main(process.argv.slice(2));
