#!/usr/bin/env node
import fs from "node:fs";
import path, { toNamespacedPath } from "node:path";
import { pathToFileURL } from "node:url";
import { isPlainDoc, isReleaseFragment } from "./classify-changes.mjs";
import { inlineCodeTokens, issueRefFindings, maskFencedCodeBlocks, pathDefect, seeHeadingDefects, tableBelowDefects } from "./path-claims.mjs";

const REPO_ROOT = process.cwd();
const reviews = new Map();
let changedSlugs = new Set();

function changedDocSlugs(rawPaths) {
  const slugs = new Set();
  for (const rawPath of rawPaths) {
    const absPath = path.resolve(REPO_ROOT, rawPath);
    if (!rawPath.endsWith(".md") || !fs.existsSync(absPath) || !fs.statSync(absPath).isFile()) continue;
    try {
      headingSlugs(readTextFile(absPath)).forEach((slug) => slugs.add(slug));
    } catch {
      continue;
    }
  }
  return slugs;
}

function slugify(heading) {
  return heading
    .toLowerCase()
    .trim()
    .replace(/[`*~]/g, "")
    .replace(/[^\w\- ]/g, "")
    .trim()
    .replace(/ /g, "-");
}

function headingSlugs(content) {
  const slugs = new Set();
  for (const line of maskFencedCodeBlocks(content).split("\n")) {
    const match = /^(#{1,6})\s+(.*)$/.exec(line);
    if (match) slugs.add(slugify(match[2]));
  }
  return slugs;
}

function readTextFile(absPath) {
  return new TextDecoder("utf-8", { fatal: true }).decode(fs.readFileSync(absPath));
}

function checkTextHygiene(relPath, content, errors) {
  if (content.includes("\r\n")) {
    errors.push(`${relPath}: contains CRLF line endings — use LF`);
  }
  if (content.length > 0 && !content.endsWith("\n")) {
    errors.push(`${relPath}: missing a trailing newline`);
  }
  const lines = content.split("\n");
  lines.forEach((line, index) => {
    if (/[ \t]+$/.test(line)) {
      errors.push(`${relPath}:${index + 1}: trailing whitespace`);
    }
  });
}

function checkHeadingsAndLinks(relPath, absPath, content, errors) {
  const masked = maskFencedCodeBlocks(content);
  const ownSlugs = new Set();
  for (const line of masked.split("\n")) {
    const match = /^(#{1,6})\s+(.*)$/.exec(line);
    if (!match) continue;
    const slug = slugify(match[2]);
    if (ownSlugs.has(slug)) {
      errors.push(`${relPath}: duplicate heading anchor #${slug} ("${match[2]}")`);
    }
    ownSlugs.add(slug);
  }

  const linkPattern = /\[([^\]]*)\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g;
  let linkMatch;
  while ((linkMatch = linkPattern.exec(masked)) !== null) {
    const target = linkMatch[2];
    if (/^([a-z]+:)?\/\//i.test(target) || target.startsWith("mailto:")) continue;

    if (target.startsWith("#")) {
      const slug = target.slice(1);
      if (!ownSlugs.has(slug)) {
        errors.push(`${relPath}: link to #${slug} does not match any heading in this file`);
      }
      continue;
    }

    const [filePart, fragment] = target.split("#");
    const resolved = path.resolve(path.dirname(absPath), filePart);
    if (!fs.existsSync(resolved)) {
      errors.push(`${relPath}: link target '${filePart}' does not exist`);
      continue;
    }
    if (fragment && resolved.endsWith(".md") && fs.statSync(resolved).isFile()) {
      const targetSlugs = headingSlugs(readTextFile(resolved));
      if (!targetSlugs.has(fragment)) {
        errors.push(`${relPath}: link to '${target}' — no #${fragment} heading in ${filePart}`);
      }
    }
  }
}

function checkClaims(relPath, absPath, content, errors) {
  if (!relPath.startsWith("docs/")) return;
  for (const { token, line } of inlineCodeTokens(content)) {
    const defect = pathDefect(REPO_ROOT, token, path.dirname(absPath));
    if (defect !== null) errors.push(`${relPath}:${line}: ${defect}`);
  }
  for (const line of tableBelowDefects(content)) errors.push(`${relPath}:${line}: 'the table below' is not followed by a table`);
  const refs = issueRefFindings(REPO_ROOT, content, relPath);
  for (const { line, text } of refs.findings) errors.push(`${relPath}:${line}: ${text}`);
  for (const { line, text } of refs.review) {
    const seen = reviews.get(text);
    if (seen) seen.more++;
    else reviews.set(text, { where: `${relPath}:${line}`, more: 0 });
  }
  for (const { line, text } of seeHeadingDefects(content, changedSlugs, slugify, "this doc or the changed docs")) errors.push(`${relPath}:${line}: ${text}`);
}

// A newly added doc under docs/ (excluding docs/changes/ and docs/archive/,
// which are indexed by their own README/convention rather than the top-level
// one) should be reachable from some link somewhere in docs/**.md — catches
// "wrote the page, forgot to index it" without re-auditing every existing
// file's indexing on every run.
function checkIndexed(relPath, errors) {
  if (!relPath.startsWith("docs/") || !relPath.endsWith(".md")) return;
  if (relPath.startsWith("docs/changes/") || relPath.startsWith("docs/archive/")) return;
  if (relPath === "docs/README.md") return;

  const targetAbs = path.resolve(REPO_ROOT, relPath);
  const docFiles = listMarkdownFiles(path.resolve(REPO_ROOT, "docs"));
  const linked = docFiles.some((candidateAbs) => {
    if (candidateAbs === targetAbs) return false;
    const content = readTextFile(candidateAbs);
    const linkPattern = /\]\(([^)\s]+)\)/g;
    let match;
    while ((match = linkPattern.exec(content)) !== null) {
      const filePart = match[1].split("#")[0];
      if (!filePart || /^([a-z]+:)?\/\//i.test(filePart)) continue;
      const resolved = path.resolve(path.dirname(candidateAbs), filePart);
      if (resolved === targetAbs) return true;
    }
    return false;
  });

  if (!linked) {
    errors.push(
      `${relPath}: not linked from any file under docs/ — add it to docs/README.md or the relevant category index`,
    );
  }
}

function listMarkdownFiles(dir) {
  const results = [];
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const abs = path.join(dir, entry.name);
    if (entry.isDirectory()) results.push(...listMarkdownFiles(abs));
    else if (entry.isFile() && entry.name.endsWith(".md")) results.push(abs);
  }
  return results;
}

async function readStdin() {
  if (process.stdin.isTTY) return "";
  const chunks = [];
  const timeout = setTimeout(() => {
    process.stdin.destroy(
      new Error(
        "docs-lint: stdin read timed out after 5 seconds; pass paths as arguments or ensure piped input completes within 5 seconds",
      ),
    );
  }, 5_000);
  try {
    for await (const chunk of process.stdin) chunks.push(chunk);
  } finally {
    clearTimeout(timeout);
  }
  return Buffer.concat(chunks).toString("utf8");
}

function checkDocPathsInCode(relPath, illustrative, errors) {
  if (/^docs\/|\.md$|^scripts\/ci\/(fixtures\/|.*\.test\.mjs$)/.test(relPath)) return;
  let content;
  try {
    content = readTextFile(path.resolve(REPO_ROOT, relPath));
  } catch {
    return;
  }
  for (const mention of new Set([...content.matchAll(/(?=(docs\/[A-Za-z0-9_./-]*))/g)].map((match) => match[1].replace(/\.+$/, "")))) {
    if (!mention.endsWith(".md") || illustrative.has(mention)) continue;
    if (!fs.statSync(path.resolve(REPO_ROOT, mention), { throwIfNoEntry: false })?.isFile()) errors.push(`${relPath}: names '${mention}', which does not exist`);
  }
}

function isExempt(relPath) {
  return relPath.startsWith("docs/archive/") || relPath === "CHANGELOG.md";
}

async function main() {
  let paths = process.argv.slice(2);
  const fromArgv = paths.length > 0;
  const errors = [];
  let checkedCount = 0;

  if (!fromArgv) {
    const stdin = await readStdin();
    const rawLines = stdin
      .split("\n")
      .map((line) => line.replace(/\r$/, ""))
      .filter((line) => line.length > 0);

    if (rawLines.length === 0) {
      console.error("docs-lint: no input paths provided");
      process.exitCode = 1;
      return;
    }

    paths = rawLines
      .filter((line) => !isExempt(line))
      .filter((line) => isPlainDoc(line) || isReleaseFragment(line));
    if (paths.length < rawLines.length) {
      console.error(
        `docs-lint: skipped ${rawLines.length - paths.length} input line(s) that are not documentation or are exempt`,
      );
    }

    const list = path.resolve(REPO_ROOT, "scripts/ci/illustrative-doc-paths.txt");
    const illustrative = new Set(fs.existsSync(list) ? fs.readFileSync(list, "utf8").split(/\r?\n/) : []);
    for (const line of rawLines) checkDocPathsInCode(line, illustrative, errors);
  }

  changedSlugs = changedDocSlugs(paths);
  for (const rawPath of paths) {
    const absPath = path.resolve(REPO_ROOT, rawPath);
    const relPath = path.relative(REPO_ROOT, absPath).split(path.sep).join("/");
    if (!fs.existsSync(absPath)) {
      errors.push(`${relPath}: file does not exist`);
      continue;
    }
    if (!fs.statSync(absPath).isFile()) {
      errors.push(`${relPath}: not a regular file`);
      continue;
    }
    if (fromArgv && isExempt(relPath)) {
      errors.push(`${relPath}: exempt from docs-lint`);
      continue;
    }
    if (fromArgv && !isPlainDoc(relPath) && !isReleaseFragment(relPath)) {
      errors.push(`${relPath}: not a documentation file`);
      continue;
    }

    let content;
    try {
      content = readTextFile(absPath);
    } catch {
      errors.push(`${relPath}: not valid UTF-8`);
      continue;
    }

    checkedCount += 1;
    checkTextHygiene(relPath, content, errors);
    if (relPath.endsWith(".md")) {
      checkHeadingsAndLinks(relPath, absPath, content, errors);
      checkIndexed(relPath, errors);
      checkClaims(relPath, absPath, content, errors);
    }
  }

  for (const [text, { where, more }] of reviews) {
    console.error(`REVIEW ${where}: ${text}${more ? ` (and ${more} more place${more === 1 ? "" : "s"})` : ""}`);
  }
  if (errors.length > 0) {
    console.error(`docs-lint found ${errors.length} issue(s):\n`);
    for (const error of errors) console.error(`  ${error}`);
    process.exitCode = 1;
    return;
  }

  if (fromArgv && checkedCount === 0) {
    process.exitCode = 1;
    return;
  }

  if (checkedCount === 0) {
    console.log("docs-lint: 0 file(s) checked");
    return;
  }

  console.log(`docs-lint: ${checkedCount} file(s) checked, no issues`);
}

const isMain =
  process.argv[1] && import.meta.url === pathToFileURL(toNamespacedPath(process.argv[1])).href;
if (isMain) {
  main().catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}

export { slugify, headingSlugs };
