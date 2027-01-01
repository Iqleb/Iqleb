#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path, { toNamespacedPath } from "node:path";
import { pathToFileURL } from "node:url";
import { TextDecoder } from "node:util";

const decoder = new TextDecoder("utf-8", { fatal: true });
const MAX_BYTES = 1024 * 1024;
export const RUSTFMT_EDITION = "2021";
export const CLIPPY_ARGS = ["clippy", "--workspace", "--all-targets", "--locked", "--", "-D", "warnings"];

function fail(reason, evidence = {}) {
  return { commentOnly: false, reason, files: [], ...evidence };
}

function git(root, args) {
  try {
    return {
      ok: true,
      stdout: execFileSync("git", args, {
        cwd: root,
        encoding: "buffer",
        stdio: ["ignore", "pipe", "pipe"],
        windowsHide: true,
      }),
    };
  } catch (error) {
    return {
      ok: false,
      status: error.status,
      stderr: Buffer.isBuffer(error.stderr) ? error.stderr.toString("utf8").trim() : String(error.message),
    };
  }
}

function rootFor(root) {
  const result = git(root, ["rev-parse", "--show-toplevel"]);
  if (!result.ok) throw new Error(`cannot resolve repository root: ${result.stderr}`);
  return decoder.decode(result.stdout).trim();
}

function commitFor(root, ref) {
  const result = git(root, ["rev-parse", "--verify", `${ref}^{commit}`]);
  if (!result.ok) throw new Error(`cannot resolve ${ref} to a commit`);
  const oid = decoder.decode(result.stdout).trim();
  if (!/^[0-9a-f]{40,64}$/i.test(oid)) throw new Error(`invalid commit object for ${ref}`);
  const verified = git(root, ["cat-file", "-e", `${oid}^{commit}`]);
  if (!verified.ok) throw new Error(`cannot verify commit object for ${ref}`);
  return oid;
}

function splitNul(buffer) {
  const parts = [];
  let start = 0;
  for (let index = 0; index < buffer.length; index++) {
    if (buffer[index] !== 0) continue;
    parts.push(buffer.subarray(start, index));
    start = index + 1;
  }
  if (start !== buffer.length) throw new Error("git returned a malformed NUL-delimited record");
  return parts;
}

function text(buffer, label) {
  if (buffer.length > MAX_BYTES) throw new Error(`${label} exceeds the ${MAX_BYTES}-byte limit`);
  let value;
  try {
    value = decoder.decode(buffer);
  } catch {
    throw new Error(`${label} is not valid UTF-8`);
  }
  if (value.includes("\0")) throw new Error(`${label} contains NUL bytes`);
  return value;
}

function parseRaw(buffer) {
  const parts = splitNul(buffer);
  const changes = [];
  for (let index = 0; index < parts.length; ) {
    if (parts[index].length === 0) {
      index++;
      continue;
    }
    const header = text(parts[index++], "git raw header");
    const match = /^:([0-7]{6}) ([0-7]{6}) ([0-9a-f]{40,64}) ([0-9a-f]{40,64}) ([A-Z][0-9]*)$/.exec(header);
    if (!match) throw new Error(`unsupported git raw record: ${header}`);
    const status = match[5];
    const pathCount = /^[RC]/.test(status) ? 2 : 1;
    if (index + pathCount > parts.length) throw new Error("git raw record has no path");
    const paths = [];
    for (let pathIndex = 0; pathIndex < pathCount; pathIndex++) {
      paths.push(text(parts[index++], "git path"));
    }
    changes.push({
      oldMode: match[1],
      newMode: match[2],
      oldOid: match[3],
      newOid: match[4],
      status,
      path: paths[pathCount - 1],
      paths,
    });
  }
  return changes;
}

function isRegular(mode) {
  return mode === "100644" || mode === "100755";
}

function validPath(file) {
  return (
    file.endsWith(".rs") &&
    !file.startsWith("/") &&
    !file.includes("\\") &&
    !file.split("/").some((segment) => segment === "" || segment === "." || segment === "..")
  );
}

function readBlob(root, oid, label) {
  const size = git(root, ["cat-file", "-s", oid]);
  if (!size.ok) throw new Error(`cannot read ${label}`);
  const bytes = Number.parseInt(decoder.decode(size.stdout).trim(), 10);
  if (!Number.isSafeInteger(bytes) || bytes < 0 || bytes > MAX_BYTES) {
    throw new Error(`${label} has an unsupported size`);
  }
  const result = git(root, ["cat-file", "blob", oid]);
  if (!result.ok) throw new Error(`cannot read ${label}`);
  return text(result.stdout, label);
}

function readWorktree(root, file) {
  const absolute = path.join(root, ...file.split("/"));
  const stat = fs.lstatSync(absolute);
  if (!stat.isFile() || stat.isSymbolicLink() || stat.size > MAX_BYTES) {
    throw new Error(`${file} is not a supported regular worktree file`);
  }
  return text(fs.readFileSync(absolute), file);
}

function rawDiff(root, args) {
  const result = git(root, ["diff", "--raw", "-z", "--no-abbrev", "--no-ext-diff", ...args]);
  if (!result.ok) throw new Error(`git diff failed: ${result.stderr}`);
  return parseRaw(result.stdout);
}

function requireNoUntrackedOrUnmerged(root) {
  const untracked = git(root, ["ls-files", "--others", "--exclude-standard", "-z"]);
  if (!untracked.ok) throw new Error("cannot inspect untracked files");
  if (untracked.stdout.length > 0) throw new Error("untracked files are present");
  const unmerged = git(root, ["ls-files", "-u", "-z"]);
  if (!unmerged.ok) throw new Error("cannot inspect unmerged files");
  if (unmerged.stdout.length > 0) throw new Error("unmerged paths are present");
}

function normalizeTransportLineEndings(source) {
  let output = "";
  let index = 0;
  let state = { kind: "normal" };
  while (index < source.length) {
    const ch = source[index];
    const next = source[index + 1];
    if (state.kind !== "raw" && ch === "\r") {
      if (next !== "\n") throw new Error("source contains a bare carriage return outside a raw string");
      output += "\n";
      index += 2;
      if (state.kind === "line") state = { kind: "normal" };
      continue;
    }
    if (state.kind === "raw") {
      if (ch === '"' && source.slice(index + 1, index + 1 + state.hashes) === "#".repeat(state.hashes)) {
        output += source.slice(index, index + 1 + state.hashes);
        index += 1 + state.hashes;
        state = { kind: "normal" };
      } else {
        output += ch;
        index++;
      }
      continue;
    }
    if (state.kind === "block") {
      if (ch === "/" && next === "*") {
        state.depth++;
        output += "/*";
        index += 2;
      } else if (ch === "*" && next === "/") {
        state.depth--;
        output += "*/";
        index += 2;
        if (state.depth === 0) state = { kind: "normal" };
      } else {
        output += ch;
        index++;
      }
      continue;
    }
    if (state.kind === "line") {
      output += ch;
      index++;
      if (ch === "\n") state = { kind: "normal" };
      continue;
    }
    if (state.kind === "string") {
      output += ch;
      index++;
      if (ch === "\\" && index < source.length) {
        if (source[index] === "\r" && source[index + 1] === "\n") {
          output += "\n";
          index += 2;
          continue;
        }
        output += source[index++];
      } else if (ch === '"') {
        state = { kind: "normal" };
      }
      continue;
    }
    if (ch === "/" && next === "/") {
      output += "//";
      index += 2;
      state = { kind: "line" };
      continue;
    }
    if (ch === "/" && next === "*") {
      output += "/*";
      index += 2;
      state = { kind: "block", depth: 1 };
      continue;
    }
    if (ch === "'") {
      const end = charEnd(source, index) ?? lifetimeEnd(source, index);
      output += source.slice(index, end);
      index = end;
      continue;
    }
    const raw = rawStart(source, index);
    if (raw) {
      output += source.slice(index, raw.end);
      index = raw.end;
      state = { kind: "raw", hashes: raw.hashes };
      continue;
    }
    output += ch;
    index++;
    if (ch === '"') state = { kind: "string" };
  }
  if (state.kind !== "normal" && state.kind !== "line") throw new Error("source ends in an unsupported lexical context");
  return output;
}

function rawStart(source, index) {
  let cursor = index;
  if (source[cursor] === "b" && source[cursor + 1] === "r") cursor++;
  if (source[cursor] !== "r") return null;
  let hashes = 0;
  while (source[cursor + 1 + hashes] === "#") hashes++;
  if (source[cursor + 1 + hashes] !== '"') return null;
  return { hashes, end: cursor + 2 + hashes };
}

function charEnd(line, index) {
  let cursor = index + 1;
  if (cursor >= line.length || line[cursor] === "\n" || line[cursor] === "'") return null;
  if (line[cursor] === "\\") {
    cursor++;
    if (line[cursor] === "u" && line[cursor + 1] === "{") {
      cursor += 2;
      while (cursor < line.length && line[cursor] !== "}") cursor++;
      if (line[cursor] !== "}") return null;
      cursor++;
    } else if (line[cursor] === "x") {
      cursor += 3;
    } else {
      cursor++;
    }
  } else {
    cursor += String.fromCodePoint(line.codePointAt(cursor)).length;
  }
  return line[cursor] === "'" ? cursor + 1 : null;
}

function lifetimeEnd(source, index) {
  const name = /\p{XID_Continue}*/uy;
  name.lastIndex = index + 1;
  name.exec(source);
  return name.lastIndex;
}

function lineInfo(source) {
  const normalized = normalizeTransportLineEndings(source);
  const lines = normalized.split("\n");
  let state = { kind: "normal" };
  let depth = 0;
  const records = [];
  for (const line of lines) {
    const first = line.search(/\S/);
    let kind = "code";
    let content = null;
    let index = 0;
    while (index < line.length) {
      const ch = line[index];
      const next = line[index + 1];
      if (state.kind === "raw") {
        if (ch === '"' && line.slice(index + 1, index + 1 + state.hashes) === "#".repeat(state.hashes)) {
          index += 1 + state.hashes;
          state = { kind: "normal" };
        } else {
          index++;
        }
        continue;
      }
      if (state.kind === "block") {
        if (ch === "/" && next === "*") {
          state.depth++;
          index += 2;
        } else if (ch === "*" && next === "/") {
          state.depth--;
          index += 2;
          if (state.depth === 0) state = { kind: "normal" };
        } else {
          index++;
        }
        continue;
      }
      if (state.kind === "string") {
        if (ch === "\\") {
          index += 2;
        } else if (ch === '"') {
          index++;
          state = { kind: "normal" };
        } else {
          index++;
        }
        continue;
      }
      if (ch === "/" && next === "/") {
        if (index === first) {
          content = line.slice(index + 2);
          kind = content.startsWith("/") || content.startsWith("!") ? "doc" : "ordinary";
        }
        break;
      }
      if (ch === "/" && next === "*") {
        state = { kind: "block", depth: 1 };
        index += 2;
        continue;
      }
      const raw = rawStart(line, index);
      if (raw) {
        state = { kind: "raw", hashes: raw.hashes };
        index = raw.end;
        continue;
      }
      if (ch === '"') {
        state = { kind: "string" };
        index++;
        continue;
      }
      if (ch === "'") {
        index = charEnd(line, index) ?? lifetimeEnd(line, index);
        continue;
      }
      if (ch === "{") depth++;
      if (ch === "}") depth--;
      if (depth < 0) throw new Error("source has an unsupported brace context");
      index++;
    }
    records.push({ raw: line, kind, content });
  }
  if (depth !== 0) throw new Error("source has an unsupported brace context");
  if (state.kind !== "normal") throw new Error("source ends in an unsupported lexical context");
  return records;
}

function changedComments(before, after) {
  const counts = new Map();
  for (const record of before) {
    if (record.kind === "ordinary" || record.kind === "doc") {
      const key = `${record.kind}\0${record.raw}`;
      counts.set(key, (counts.get(key) ?? 0) + 1);
    }
  }
  const changed = [];
  for (const record of after) {
    if (record.kind !== "ordinary" && record.kind !== "doc") continue;
    const key = `${record.kind}\0${record.raw}`;
    const remaining = counts.get(key) ?? 0;
    if (remaining > 0) counts.set(key, remaining - 1);
    else changed.push(record);
  }
  for (const record of before) {
    if (record.kind !== "ordinary" && record.kind !== "doc") continue;
    const key = `${record.kind}\0${record.raw}`;
    const remaining = counts.get(key) ?? 0;
    if (remaining > 0) {
      changed.push(record);
      counts.set(key, remaining - 1);
    }
  }
  return changed;
}

function isUnsafeComment(record) {
  const value = record.content ?? "";
  return /(?:@generated|generated by|do not edit|copyright|spdx|licensed under|license\s*:|rustfmt::|clippy::|cargo:rustc)/i.test(value);
}

function maskForAttributes(source) {
  const records = lineInfo(source);
  return records
    .map((record) => (record.kind === "ordinary" || record.kind === "doc" ? "" : record.raw))
    .join("\n");
}

const GUARDED_MACROS = "column|dbg|file|include|include_bytes|include_str|line|module_path|stringify";
const GUARDED_CALL = new RegExp(String.raw`\b(?:${GUARDED_MACROS})\s*!\s*[\(\{\[]`);
const GUARDED_IMPORT = new RegExp(String.raw`(?:^|::|[{,])\s*(?:${GUARDED_MACROS})\s*(?=as\b|,|\}|$)`);

function stripInlineComments(source) {
  let output = "";
  let index = 0;
  let state = { kind: "normal" };
  while (index < source.length) {
    const ch = source[index];
    const next = source[index + 1];
    if (state.kind === "raw") {
      if (ch === '"' && source.slice(index + 1, index + 1 + state.hashes) === "#".repeat(state.hashes)) {
        output += source.slice(index, index + 1 + state.hashes);
        index += 1 + state.hashes;
        state = { kind: "normal" };
      } else {
        output += ch;
        index++;
      }
      continue;
    }
    if (state.kind === "string") {
      if (ch === "\\") {
        output += source.slice(index, index + 2);
        index += 2;
      } else {
        output += ch;
        index++;
        if (ch === '"') state = { kind: "normal" };
      }
      continue;
    }
    if (ch === "/" && next === "/") {
      while (index < source.length && source[index] !== "\n") index++;
      output += " ";
      continue;
    }
    if (ch === "/" && next === "*") {
      let depth = 1;
      index += 2;
      while (index < source.length && depth > 0) {
        if (source[index] === "/" && source[index + 1] === "*") {
          depth++;
          index += 2;
        } else if (source[index] === "*" && source[index + 1] === "/") {
          depth--;
          index += 2;
        } else {
          index++;
        }
      }
      output += " ";
      continue;
    }
    if (ch === "'") {
      const end = charEnd(source, index) ?? lifetimeEnd(source, index);
      output += source.slice(index, end);
      index = end;
      continue;
    }
    const raw = rawStart(source, index);
    if (raw) {
      output += source.slice(index, raw.end);
      index = raw.end;
      state = { kind: "raw", hashes: raw.hashes };
      continue;
    }
    output += ch;
    index++;
    if (ch === '"') state = { kind: "string" };
  }
  return output;
}

function codeView(source) {
  return stripInlineComments(maskForAttributes(source));
}

function importsGuardedMacro(view) {
  return [...view.matchAll(/\buse\b([^;]*);/g)].some((declaration) => GUARDED_IMPORT.test(declaration[1]));
}

function hasProtectedContext(records, source) {
  if (records.some((record) => (record.kind === "ordinary" || record.kind === "doc") && isUnsafeComment(record))) {
    return true;
  }
  const view = codeView(source);
  return GUARDED_CALL.test(view) || importsGuardedMacro(view);
}

function compareRust(file, beforeText, afterText) {
  const before = lineInfo(beforeText);
  const after = lineInfo(afterText);
  const changed = changedComments(before, after);
  if (changed.length === 0) return { ok: false, reason: `${file} has no comment-line change` };
  if (hasProtectedContext(before, beforeText) || hasProtectedContext(after, afterText)) {
    return { ok: false, reason: `${file} has a generated, directive, or compiler-visible comment context` };
  }
  if (changed.some((record) => record.kind === "ordinary" && isUnsafeComment(record))) {
    return { ok: false, reason: `${file} changes a generated, license, or tool directive comment` };
  }
  if (changed.some((record) => record.kind === "doc")) {
    return { ok: false, reason: `${file} changes documentation comments` };
  }
  if (changed.some((record) => /[\u202A-\u202E\u2066-\u2069]/.test(record.raw))) {
    return { ok: false, reason: `${file} changes a comment with bidirectional text controls` };
  }
  const comparable = (records) => records.filter((record) => record.kind !== "ordinary").map((record) => record.raw);
  const left = comparable(before);
  const right = comparable(after);
  if (left.length !== right.length || left.some((line, index) => line !== right[index])) {
    const index = left.findIndex((line, lineIndex) => line !== right[lineIndex]);
    const position = index === -1 ? Math.min(left.length, right.length) + 1 : index + 1;
    return {
      ok: false,
      reason: `${file} changes code, inline comments, block comments, or whitespace near line ${position}`,
    };
  }
  return { ok: true };
}

function validateChanges(root, changes, readAfter) {
  if (changes.length === 0) return fail("no changes to classify");
  const files = [];
  const sources = [];
  for (const change of changes) {
    if (change.status !== "M" || change.paths.length !== 1) {
      return fail(`unsupported change status ${change.status}`, { files });
    }
    if (!validPath(change.path)) return fail(`unsupported path ${change.path}`, { files });
    if (!isRegular(change.oldMode) || !isRegular(change.newMode) || change.oldMode !== change.newMode) {
      return fail(`unsupported file mode for ${change.path}`, { files });
    }
    if (/^0+$/.test(change.oldOid)) return fail(`missing base blob for ${change.path}`, { files });
    const before = readBlob(root, change.oldOid, `${change.path} base blob`);
    const after = readAfter(change);
    const compared = compareRust(change.path, before, after);
    if (!compared.ok) return fail(compared.reason, { files });
    files.push(change.path);
    sources.push({ file: change.path, text: after });
  }
  return { commentOnly: true, reason: "only supported full-line Rust comments changed", files, sources };
}

function classifyStaged(root, head) {
  const changes = rawDiff(root, ["--cached", head]);
  return validateChanges(root, changes, (change) => {
    if (/^0+$/.test(change.newOid)) throw new Error(`missing index blob for ${change.path}`);
    return readBlob(root, change.newOid, `${change.path} index blob`);
  });
}

function classifyWorking(root, base) {
  requireNoUntrackedOrUnmerged(root);
  const indexChanges = rawDiff(root, ["--cached", base]);
  const workingChanges = rawDiff(root, [base]);
  if (indexChanges.length === 0 && workingChanges.length === 0) return fail("no changes to classify");
  const indexed =
    indexChanges.length === 0
      ? { commentOnly: true, files: [], sources: [] }
      : validateChanges(root, indexChanges, (change) => {
          if (/^0+$/.test(change.newOid)) throw new Error(`missing index blob for ${change.path}`);
          return readBlob(root, change.newOid, `${change.path} index blob`);
        });
  if (!indexed.commentOnly) return indexed;
  const working =
    workingChanges.length === 0
      ? { commentOnly: true, files: [], sources: [] }
      : validateChanges(root, workingChanges, (change) => readWorktree(root, change.path));
  if (!working.commentOnly) return working;
  return {
    commentOnly: true,
    reason: "only supported full-line Rust comments changed",
    files: [...new Set([...indexed.files, ...working.files])].sort(),
    sources: [...indexed.sources, ...working.sources],
  };
}

function classifyMerged(root, base) {
  const ancestor = git(root, ["merge-base", "--is-ancestor", base, "HEAD"]);
  if (!ancestor.ok) return fail("base is not an ancestor of HEAD");
  const status = git(root, ["status", "--porcelain=v1", "-z"]);
  if (!status.ok) return fail("cannot inspect worktree status");
  if (status.stdout.length > 0) return fail("merged comparison requires a clean worktree and index");
  const changes = rawDiff(root, [base, "HEAD"]);
  return validateChanges(root, changes, (change) => {
    if (/^0+$/.test(change.newOid)) throw new Error(`missing HEAD blob for ${change.path}`);
    return readBlob(root, change.newOid, `${change.path} HEAD blob`);
  });
}

export function requireSafeSourceInclusions(root, snapshots, changed) {
  for (const snapshot of snapshots) {
    const args = snapshot === "index" ? ["--cached"] : snapshot === "worktree" ? [] : [snapshot];
    const found = git(root, ["grep", "-l", "-z", "-e", "include", ...args, "--", "*.rs"]);
    if (!found.ok && found.status === 1) continue;
    if (!found.ok) throw new Error("cannot inspect source inclusions");
    for (const entry of splitNul(found.stdout)) {
      const name = text(entry, "source inclusion path");
      const file = args.length && snapshot !== "index" ? name.slice(snapshot.length + 1) : name;
      const spec = snapshot === "index" ? `:${file}` : `${snapshot}:${file}`;
      const source = snapshot === "worktree" ? readWorktree(root, file) : readBlob(root, spec, file);
      const masked = codeView(source);
      for (const match of masked.matchAll(/\binclude(?:_str|_bytes)?\s*!\s*[({\[]/g)) {
        const literal = /^include_(?:str|bytes)\s*!\s*\(\s*"([^"\\\r\n]+)"\s*,?\s*\)/.exec(masked.slice(match.index));
        if (!literal) throw new Error(`unsupported source inclusion in ${file}`);
        const target = path.posix.normalize(path.posix.join(path.posix.dirname(file), literal[1]));
        if (path.posix.isAbsolute(literal[1]) || target.startsWith("../")) {
          throw new Error(`unsupported source inclusion in ${file}`);
        }
        const included = path.posix.basename(target).toLowerCase();
        const consumed = changed.find((candidate) => path.posix.basename(candidate).toLowerCase() === included);
        if (consumed) throw new Error(`${consumed} may be consumed by a source inclusion in ${file}`);
        const listed = snapshot === "index" || snapshot === "worktree"
          ? git(root, ["ls-files", "--stage", "-z", "--", target])
          : git(root, ["ls-tree", "-z", snapshot, "--", target]);
        if (!listed.ok || !/^100(?:644|755) /.test(decoder.decode(listed.stdout))) {
          throw new Error(`unsupported source inclusion target ${target}`);
        }
        if (snapshot === "worktree" && !fs.lstatSync(path.join(root, ...target.split("/"))).isFile()) {
          throw new Error(`unsupported source inclusion target ${target}`);
        }
      }
    }
  }
}

function requireRustfmtClean(root, file, source) {
  const text = normalizeTransportLineEndings(source);
  let formatted;
  try {
    formatted = execFileSync(process.env.RUSTFMT || "rustfmt", ["--edition", RUSTFMT_EDITION, "--config", "newline_style=Unix"], {
      cwd: root,
      input: text,
      encoding: "utf8",
      stdio: ["pipe", "pipe", "pipe"],
      timeout: 60_000,
      windowsHide: true,
    });
  } catch (error) {
    throw new Error(`rustfmt cannot format ${file}: ${(error.stderr?.trim() || error.message).split("\n")[0]}`);
  }
  if (formatted !== text) throw new Error(`rustfmt would reformat ${file}`);
}

function requireClippyClean(root) {
  try {
    execFileSync(process.env.CARGO || "cargo", CLIPPY_ARGS, {
      cwd: root,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
      maxBuffer: 64 * 1024 * 1024,
      timeout: 1_800_000,
      windowsHide: true,
    });
  } catch (error) {
    const firstError = String(error.stderr ?? "").split("\n").find((line) => line.startsWith("error"));
    throw new Error(`cargo ${CLIPPY_ARGS.join(" ")} failed: ${firstError || error.message.split("\n")[0]}`);
  }
}

export function classifyCommentOnly(root, { staged = false, base = "HEAD", merged = false } = {}) {
  try {
    if (staged && merged) return fail("--staged and --merged cannot be combined");
    const repository = rootFor(root);
    const resolvedBase = commitFor(repository, staged ? "HEAD" : base);
    const head = commitFor(repository, "HEAD");
    const { sources = [], ...result } = staged
      ? classifyStaged(repository, resolvedBase)
      : merged
        ? classifyMerged(repository, resolvedBase)
        : classifyWorking(repository, resolvedBase);
    if (result.commentOnly) {
      requireSafeSourceInclusions(repository, staged ? [resolvedBase, "index"] : merged ? [resolvedBase, head] : [resolvedBase, "index", "worktree"], result.files);
      for (const { file, text } of sources) requireRustfmtClean(repository, file, text);
      if (merged) requireClippyClean(repository);
    }
    return {
      ...result,
      base: resolvedBase,
      head,
      mode: staged ? "staged" : merged ? "merged" : "working",
    };
  } catch (error) {
    return fail(error instanceof Error ? error.message : String(error));
  }
}

function usage() {
  process.stderr.write("usage: node scripts/ci/comment-only.mjs (--staged | --base <commit-ish> [--merged])\n");
}

function main(argv) {
  let staged = false;
  let base;
  let merged = false;
  for (let index = 0; index < argv.length; index++) {
    if (argv[index] === "--staged") {
      staged = true;
    } else if (argv[index] === "--base") {
      base = argv[++index];
      if (!base) {
        usage();
        return 2;
      }
    } else if (argv[index] === "--merged") {
      merged = true;
    } else {
      usage();
      return 2;
    }
  }
  if ((staged && base) || (!staged && !base) || (staged && merged)) {
    usage();
    return 2;
  }
  const result = classifyCommentOnly(process.cwd(), { staged, base, merged });
  if (!result.commentOnly) {
    process.stderr.write(`COMMENT-ONLY INELIGIBLE: ${result.reason}\n`);
    return 1;
  }
  const checks = result.mode === "merged" ? `PASS cargo ${CLIPPY_ARGS.join(" ")}\nSKIP other code checks` : "SKIP code checks";
  process.stdout.write(`COMMENT-ONLY PASS: ${result.files.join(", ")}\nBASE ${result.base}\nHEAD ${result.head}\n${checks}\n`);
  return 0;
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(toNamespacedPath(process.argv[1])).href;
if (isMain) process.exitCode = main(process.argv.slice(2));
