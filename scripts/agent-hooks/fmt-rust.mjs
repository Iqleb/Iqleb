import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, isAbsolute, join, resolve } from "node:path";
import { classifyCommentOnly } from "../ci/comment-only.mjs";
import { normalizeCwd, readStdin, repoRelativePath, repoRoot } from "./lib.mjs";

export function inRepoExistingRustPaths(cwd, root, rawPaths) {
  return [
    ...new Set(
      rawPaths
        .map((rawPath) => (isAbsolute(rawPath) ? rawPath : resolve(cwd, rawPath)))
        .filter((filePath) => {
          const repoRelative = repoRelativePath(root, filePath);
          return (
            filePath.endsWith(".rs") &&
            existsSync(filePath) &&
            repoRelative !== ".." &&
            !repoRelative.startsWith("../") &&
            !isAbsolute(repoRelative)
          );
        })
    ),
  ];
}

function packageManifest(cwd, filePath) {
  let directory = dirname(resolve(cwd, filePath));
  while (
    !existsSync(join(directory, "Cargo.toml")) &&
    directory !== resolve(cwd) &&
    directory !== dirname(directory)
  ) {
    directory = dirname(directory);
  }
  return join(directory, "Cargo.toml");
}

export function formatRustPackages(cwd, filePaths) {
  let failed = false;
  for (const manifest of new Set(filePaths.map((filePath) => packageManifest(cwd, filePath)))) {
    const result = spawnSync("cargo", ["fmt", "--manifest-path", manifest], {
      cwd,
      encoding: "utf8",
    });
    if (result.error) {
      console.error(`fmt-rust: couldn't run cargo fmt: ${result.error.message}`);
      failed = true;
    } else if (result.status !== 0) {
      console.error(`fmt-rust: cargo fmt --manifest-path ${manifest} failed:\n${result.stderr}`);
      failed = true;
    }
  }
  return failed ? 1 : 0;
}

export function formatRustFiles(root, rustPaths) {
  const result = spawnSync(
    "rustfmt",
    ["--edition", "2021", "--config", "skip_children=true", ...rustPaths],
    { cwd: root, encoding: "utf8" }
  );
  if (result.error || result.status !== 0) {
    console.error(
      "fmt-rust: rustfmt could not format the patched Rust files:\n" +
        (result.stderr || result.error?.message || "unknown failure")
    );
    return 1;
  }
  return 0;
}

export async function runFmtRustHook({ extractPaths, format }) {
  const payload = JSON.parse(await readStdin());
  const cwd = normalizeCwd(payload.cwd);
  let cachedRoot;
  const getRoot = () => (cachedRoot ??= repoRoot(cwd));
  const filePaths = extractPaths(payload, { cwd, getRoot });
  if (filePaths.length === 0) process.exit(0);
  const root = getRoot();
  if (classifyCommentOnly(root, { base: "HEAD" }).commentOnly) process.exit(0);
  process.exit(format({ cwd, root, filePaths }));
}
