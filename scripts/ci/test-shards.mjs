#!/usr/bin/env node
import { execFileSync, spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";

const FEATURES = ["ts-export"];
const TEST = ["test", "--workspace", "--locked", "--no-fail-fast", "--features", "iqleb/ts-export"];
export const HEAVY = [
  ["integration", "integration_text", "integration_archives"],
  ["integration_documents", "integration_spreadsheets", "integration_markup", "integration_columnar"],
];

export function testNames(metadata) {
  const targets = metadata.packages.flatMap((pkg) => pkg.targets);
  const runs = (target) => target.kind.includes("test") && target.test && (target["required-features"] ?? []).every((name) => FEATURES.includes(name));
  return [...new Set(targets.filter(runs).map((target) => target.name))].sort();
}

export function shards(names) {
  const missing = HEAVY.flat().filter((name) => !names.includes(name));
  if (missing.length) throw new Error(`no such test target: ${missing.join(", ")}`);
  const only = (selected) => [...TEST, ...selected.flatMap((name) => ["--test", name])];
  return [
    [only(HEAVY[0])],
    [only(HEAVY[1])],
    [[...TEST, "--lib", "--bins", "--examples"], [...TEST, "--doc"]],
    [only(names.filter((name) => !HEAVY.flat().includes(name)))],
  ];
}

function main([wanted]) {
  const metadata = execFileSync("cargo", ["metadata", "--no-deps", "--format-version", "1", "--locked"], { encoding: "utf8", maxBuffer: 1 << 28 });
  const commands = shards(testNames(JSON.parse(metadata)))[Number(wanted) - 1];
  if (!commands) throw new Error(`no such shard: ${wanted}`);
  let failed = false;
  for (const args of commands) {
    console.log(`$ cargo ${args.join(" ")}`);
    failed = spawnSync("cargo", args, { stdio: ["ignore", "inherit", "inherit"] }).status !== 0 || failed;
  }
  return failed ? 1 : 0;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  process.exitCode = main(process.argv.slice(2));
}
