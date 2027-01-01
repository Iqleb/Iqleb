import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { parseArgs } from "node:util";
import { fileURLToPath } from "node:url";
import { analyse, compareCounts, countOf, rewrapped } from "./move-proof-rust.mjs";

const USAGE = `usage: node scripts/move-proof.mjs --base <ref> --old <file>... [options]

Proves that Rust code was only moved: compares the old files at --base with
the new files at --head and prints a Markdown block for a PR body.

  --base <ref>              git ref holding the old files (required)
  --head <ref|worktree>     where the new files are read (default: worktree)
  --old <file>              old file at base; repeatable (at least one)
  --new <file|dir|glob>     new files at head; repeatable; a directory means every .rs file under it
  --keep <file>             file that exists at both ends: old at base, new at head; repeatable
  --list-old <file>         'cargo test -- --list' output at base
  --list-new <file>         'cargo test -- --list' output at head
  --strip-module-segments   compare listed tests by their last path segment
  --root <dir>              git work tree the paths are relative to (default: repository root)
  --limit <n>               entries printed per residue list (default 20)

New files that exist at base with the same bytes are skipped as unchanged.
Exit codes: 0 IDENTICAL, 1 DIFFERENT, 2 invalid usage or unreadable input.`;

class UsageError extends Error {}

const OPTIONS = {
  base: { type: "string" },
  head: { type: "string", default: "worktree" },
  old: { type: "string", multiple: true, default: [] },
  new: { type: "string", multiple: true, default: [] },
  keep: { type: "string", multiple: true, default: [] },
  "list-old": { type: "string" },
  "list-new": { type: "string" },
  "strip-module-segments": { type: "boolean", default: false },
  root: { type: "string", default: fileURLToPath(new URL("..", import.meta.url)) },
  limit: { type: "string", default: "20" },
  help: { type: "boolean", default: false },
};

function git(root, args) {
  const result = spawnSync("git", args, { cwd: root, encoding: "buffer", maxBuffer: 1 << 30, stdio: ["ignore", "pipe", "pipe"] });
  if (result.status !== 0) throw new UsageError(`git ${args.join(" ")}: ${result.stderr.toString().trim()}`);
  return result.stdout;
}

function listFiles(root, ref) {
  const raw =
    ref === "worktree"
      ? git(root, ["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
      : git(root, ["ls-tree", "-r", "-z", "--name-only", ref]);
  return raw.toString().split("\0").filter(Boolean);
}

function readFile(root, ref, file) {
  return ref === "worktree" ? fs.readFileSync(path.join(root, file)) : git(root, ["show", `${ref}:${file}`]);
}

function globPattern(spec) {
  let source = "";
  for (let at = 0; at < spec.length; at++) {
    if (spec.startsWith("**/", at)) {
      source += "(?:.*/)?";
      at += 2;
    } else if (spec.startsWith("**", at)) {
      source += ".*";
      at++;
    } else if (spec[at] === "*") source += "[^/]*";
    else if (spec[at] === "?") source += "[^/]";
    else source += spec[at].replace(/[.+^${}()|[\]\\]/g, "\\$&");
  }
  return new RegExp(`^${source}$`);
}

function expand(spec, files) {
  const clean = spec.replace(/^\.\//, "");
  if (/[*?]/.test(clean)) {
    const pattern = globPattern(clean);
    return files.filter((file) => pattern.test(file) && file.endsWith(".rs"));
  }
  if (files.includes(clean)) return [clean];
  const prefix = clean.endsWith("/") ? clean : `${clean}/`;
  return files.filter((file) => file.startsWith(prefix) && file.endsWith(".rs"));
}

function parseList(text, stripModules) {
  const names = [];
  for (const line of text.split(/\r?\n/)) {
    const match = /^(.*): (test|benchmark)$/.exec(line.trim());
    if (!match) continue;
    names.push(stripModules ? `${match[1].split("::").at(-1)}: ${match[2]}` : line.trim());
  }
  return names;
}

function analyseAll(root, ref, files) {
  const total = { units: [], lineCount: 0, fns: [], tests: [] };
  for (const file of files) {
    const result = analyse(readFile(root, ref, file).toString("utf8"));
    total.units.push(...result.units);
    total.lineCount += result.lineCount;
    total.fns.push(...result.fns);
    total.tests.push(...result.tests);
  }
  return total;
}

function shorten(text, width = 140) {
  const flat = text.replace(/\n/g, " ⏎ ");
  return flat.length > width ? `${flat.slice(0, width - 1)}…` : flat;
}

function section(title, entries, limit) {
  if (!entries.length) return [];
  const total = entries.reduce((sum, [, count]) => sum + count, 0);
  const out = [`**${title} (${total})**`, ""];
  for (const [item, count] of entries.slice(0, limit)) out.push(`- ${count > 1 ? `${count} × ` : ""}\`${shorten(item)}\``);
  if (entries.length > limit) out.push(`- … ${entries.length - limit} more`);
  out.push("");
  return out;
}

function prove(argv) {
  const { values } = parseArgs({ args: argv, options: OPTIONS, allowPositionals: false });
  if (values.help) return { code: 0, text: USAGE };
  const limit = Number(values.limit);
  if (!values.base) throw new UsageError("--base is required");
  if (!values.old.length && !values.keep.length) throw new UsageError("at least one --old or --keep file is required");
  if (!values.new.length && !values.keep.length) throw new UsageError("at least one --new or --keep path is required");
  if (!Number.isInteger(limit) || limit < 1) throw new UsageError("--limit must be a positive integer");
  if (Boolean(values["list-old"]) !== Boolean(values["list-new"])) throw new UsageError("--list-old and --list-new go together");
  const root = path.resolve(values.root);
  const baseFiles = listFiles(root, values.base);
  const headFiles = listFiles(root, values.head);

  const oldFiles = [...new Set([...values.old, ...values.keep].map((file) => file.replace(/^\.\//, "")))].sort();
  for (const file of oldFiles) if (!baseFiles.includes(file)) throw new UsageError(`${file} does not exist at ${values.base}`);

  const skipped = [];
  const newFiles = new Set(values.keep.map((file) => file.replace(/^\.\//, "")));
  for (const spec of values.new) {
    const matched = expand(spec, headFiles);
    if (!matched.length) throw new UsageError(`--new ${spec} matches no .rs file at ${values.head}`);
    for (const file of matched) {
      const unchanged =
        baseFiles.includes(file) &&
        !oldFiles.includes(file) &&
        readFile(root, values.base, file).equals(readFile(root, values.head, file));
      if (unchanged) skipped.push(file);
      else newFiles.add(file);
    }
  }
  const newSorted = [...newFiles].sort();
  for (const file of newSorted) if (!headFiles.includes(file)) throw new UsageError(`${file} does not exist at ${values.head}`);

  const before = analyseAll(root, values.base, oldFiles);
  const after = analyseAll(root, values.head, newSorted);
  const units = compareCounts(countOf(before.units.map((unit) => unit.key)), countOf(after.units.map((unit) => unit.key)));
  const fns = compareCounts(countOf(before.fns), countOf(after.fns));
  const tests = compareCounts(countOf(before.tests), countOf(after.tests));
  const wrapped = rewrapped(before.units, after.units);

  let lists = null;
  if (values["list-old"]) {
    const read = (file) => parseList(fs.readFileSync(file, "utf8"), values["strip-module-segments"]);
    const oldList = read(values["list-old"]);
    const newList = read(values["list-new"]);
    lists = { oldCount: oldList.length, newCount: newList.length, ...compareCounts(countOf(oldList), countOf(newList)) };
  }

  const differences =
    units.onlyOld.length + units.onlyNew.length + fns.onlyOld.length + fns.onlyNew.length + tests.onlyOld.length + tests.onlyNew.length;
  const listDifferences = lists ? lists.onlyOld.length + lists.onlyNew.length : 0;
  const identical = differences + listDifferences === 0;

  const out = ["## Move proof", ""];
  out.push(`- base \`${values.base}\`, head \`${values.head}\``);
  out.push(`- old files (${oldFiles.length}): ${oldFiles.map((file) => `\`${file}\``).join(", ")}`);
  out.push(`- new files (${newSorted.length}): ${newSorted.map((file) => `\`${file}\``).join(", ")}`);
  if (skipped.length) out.push(`- unchanged files skipped (${skipped.length}): ${skipped.sort().map((file) => `\`${file}\``).join(", ")}`);
  out.push("", "| | lines | units | fns | tests |", "| --- | ---: | ---: | ---: | ---: |");
  out.push(`| old | ${before.lineCount} | ${before.units.length} | ${before.fns.length} | ${before.tests.length} |`);
  out.push(`| new | ${after.lineCount} | ${after.units.length} | ${after.fns.length} | ${after.tests.length} |`, "");
  out.push(...section("rewrapped units, same tokens in another layout", wrapped.map(({ key, count }) => [key, count]), limit));
  out.push(...section("units only in old", units.onlyOld, limit));
  out.push(...section("units only in new", units.onlyNew, limit));
  out.push(...section("fn names only in old", fns.onlyOld, limit));
  out.push(...section("fn names only in new", fns.onlyNew, limit));
  out.push(...section("test names only in old", tests.onlyOld, limit));
  out.push(...section("test names only in new", tests.onlyNew, limit));
  if (lists) {
    if (listDifferences === 0) out.push(`TEST LISTS: LISTS-IDENTICAL (${lists.oldCount} before, ${lists.newCount} after)`, "");
    else {
      out.push(`TEST LISTS: DIFFERENT (${lists.oldCount} before, ${lists.newCount} after)`, "");
      out.push(...section("listed tests only in old", lists.onlyOld, limit));
      out.push(...section("listed tests only in new", lists.onlyNew, limit));
    }
  }
  const counts = `units ${before.units.length} -> ${after.units.length}, rewrapped ${wrapped.reduce((sum, item) => sum + item.count, 0)}, fns ${before.fns.length} -> ${after.fns.length}, tests ${before.tests.length} -> ${after.tests.length}`;
  const total = (entries) => entries.reduce((sum, [, count]) => sum + count, 0);
  const nameDifferences = total(fns.onlyOld) + total(fns.onlyNew) + total(tests.onlyOld) + total(tests.onlyNew);
  const listed = lists ? `, listed ${total(lists.onlyOld) + total(lists.onlyNew)}` : "";
  const residue = `only-old ${total(units.onlyOld)}, only-new ${total(units.onlyNew)}, names ${nameDifferences}${listed}`;
  out.push(`MOVE PROOF: ${identical ? "IDENTICAL" : "DIFFERENT"} (${identical ? counts : `${residue}; ${counts}`})`);
  return { code: identical ? 0 : 1, text: out.join("\n") };
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const { code, text } = prove(process.argv.slice(2));
    process.stdout.write(`${text}\n`);
    process.exitCode = code;
  } catch (error) {
    process.stderr.write(`move-proof: ${error.message}\n${USAGE}\n`);
    process.exitCode = 2;
  }
}
