#!/usr/bin/env node
import fs from "node:fs";
import { parseArgs } from "node:util";
import { priorityOf } from "./issue-yield.mjs";

const USAGE = `usage: node scripts/ci/auto-label-map.mjs [--title <text>] [--body <file|->] [--labels <a,b>] [--paths <a,b>] [--json]

Prints the canonical labels of scripts/ci/labels-schema.json that the title, the
body, the labels the issue already carries and the file paths give, one per
line, or as a JSON array with --json. --labels and --paths are comma separated;
--body reads a file, or standard input for "-".
A priority comes only from a "[Pn]" title prefix, a priority label, a
"### Priority" answer in the body, the release-blocker label or a title that
says main is red; with none of them the issue gets status:triage and no
priority. A type, an area or a family comes only from an existing label, a
title prefix, a file path or a format name; nothing is guessed. An
"### Introduced by" answer that names a PR number gives regression.
Makes no network call. Exit 0 when done, 2 on a usage error.`;

export const SCHEMA = JSON.parse(fs.readFileSync(new URL("./labels-schema.json", import.meta.url), "utf8"));
export const CANONICAL = new Set(SCHEMA.labels.map((label) => label.name));
export const PRIORITY_LABELS = { P0: "P0-Critical", P1: "P1-High", P2: "P2-Medium", P3: "P3-Low", P4: "P3-Low" };
export const TYPE_PRECEDENCE = ["type:epic", "type:bug", "type:feature", "type:enhancement", "type:refactor", "type:docs", "type:research", "type:tech-debt", "type:chore"];
export const FAMILY_TOKENS = {
  "family:tabular": ["csv", "tsv", "psv", "json", "jsonl", "ndjson", "msgpack", "mpk", "bson", "cbor", "xlsx", "xlsm", "xltx", "xltm", "xlam", "xls", "xlsb", "ods", "parquet", "avro", "orc", "arrow", "feather", "sqlite", "sqlite3", "dbf", "fwf", "dta", "xpt", "xml", "html-tables"],
  "family:documents": ["txt", "pdf", "docx", "markdown", "rtf", "rtfd", "textclipping", "html", "htm", "adoc", "asciidoc", "rst", "epub", "odt", "fb2", "fb2.zip", "ipynb", "eml", "mbox"],
  "family:contacts-cal": ["vcf", "vcard", "ics", "ical", "icalendar"],
  "family:geodata": ["geojson", "gpx", "kml", "kmz", "shp", "gpkg"],
  "family:images": ["png", "jpg", "jpeg", "jfif", "bmp", "tif", "tiff", "webp", "gif", "tga", "pbm", "pgm", "ppm", "pnm", "pam", "qoi", "ico", "icns", "svg", "psd", "psb", "dng", "cr2", "cr3", "nef", "nrw", "pef", "srw"],
  "family:audio": ["wav", "aiff", "aif", "aifc", "flac", "mp3", "ogg", "oga", "m4a", "caf"],
  "family:video": ["mp4", "mkv", "webm", "3gp", "3g2", "m4v", "mts", "m2ts", "mpg", "mpeg", "vob"],
  "family:captions": ["srt", "vtt", "ssa", "lrc", "ttml", "dfxp", "sbv"],
  "family:archives": ["tgz", "tar.gz", "tzst", "tar.zst", "txz", "tar.xz", "tbz2", "tar.bz2", "lz4", "7z", "cbz", "cb7"],
  "family:fonts": ["ttf", "otf", "woff", "woff2", "eot", "ttc", "otc"],
  "family:decks": ["pptx", "ppsx", "potx", "pptm", "ppsm", "potm", "odp", "fodp"],
  "family:models": ["stl", "obj", "ply"],
};
export const GENERIC_TOKENS = ["json", "xml", "html", "htm", "txt", "markdown", "obj", "arrow", "orc", "feather", "rst", "ico", "pam", "ply", "caf", "mts", "eot"];
const FAMILY_HEADS = {
  "family:tabular": ["tabular", "spreadsheets?"],
  "family:documents": ["documents?", "books?", "pages"],
  "family:contacts-cal": ["contacts?", "calendars?", "people"],
  "family:geodata": ["maps?", "geodata"],
  "family:images": ["images?", "pictures?"],
  "family:audio": ["audio", "sound"],
  "family:video": ["video", "motion"],
  "family:captions": ["captions?", "subtitles?"],
  "family:archives": ["archives?", "bundles?"],
  "family:fonts": ["fonts?", "typefaces?"],
  "family:decks": ["decks?", "presentations?"],
  "family:models": ["3d models?"],
};
const word = (alternatives) => new RegExp(`(?<![a-z0-9])(?:${alternatives.map((token) => token.replace(/\./g, "\\.")).join("|")})(?![a-z0-9])`, "i");
const FAMILY_RULES = Object.entries(FAMILY_TOKENS).map(([label, tokens]) => ({
  label,
  token: word(tokens.filter((token) => !GENERIC_TOKENS.includes(token))),
  head: new RegExp(`^(?:${FAMILY_HEADS[label].join("|")})\\b`, "i"),
}));
export const PATH_RULES = [
  ["src-tauri/", "area:desktop-shell"],
  ["src/", "area:frontend"],
  ["core/fuzz/", "area:security"],
  ["core/", "area:backend"],
  ["core-formats/", "area:backend"],
  ["addons/", "area:backend"],
  ["addon-runner/", "area:security"],
  ["addon-author/", "area:backend"],
  ["iqleb-image/", "area:backend"],
  ["cli/", "area:cli"],
  ["xtask/src/agent_skills/", "area:ai-agents"],
  [".agents/", "area:ai-agents"],
  [".claude/", "area:ai-agents"],
  [".codex/", "area:ai-agents"],
  ["scripts/agent-hooks/", "area:ai-agents"],
  ["AGENTS.md", "area:ai-agents"],
  ["CLAUDE.md", "area:ai-agents"],
  [".github/dependabot.yml", "area:dependencies"],
  [".github/ISSUE_TEMPLATE/", "area:workflows"],
  [".github/pull_request_template.md", "area:workflows"],
  [".github/", "area:devops"],
  [".githooks/", "area:devops"],
  ["scripts/ci/", "area:devops"],
  ["xtask/src/preflight/", "area:devops"],
  ["docs/contributing/", "area:workflows"],
  ["docs/ci", "area:devops"],
  ["Cargo.lock", "area:dependencies"],
  ["deny.toml", "area:dependencies"],
  ["pnpm-lock.yaml", "area:dependencies"],
  ["package.json", "area:dependencies"],
  ["SECURITY.md", "area:security"],
  ["xtask/", "area:infra"],
  ["scripts/", "area:infra"],
  ["tools/", "area:infra"],
  ["bench/", "area:infra"],
];
const TITLE_RULES = [
  [/^(?:epic|tracking)\s*:/i, "type:epic"],
  [/^docs?\s*:/i, "type:docs"],
  [/^refactor\s*:/i, "type:refactor"],
  [/^(?:research|proposal|spike)\s*:/i, "type:research"],
  [/^(?:decision|owner action)\s*:/i, "status:needs-owner"],
  [/^workflow\s*:/i, "area:workflows"],
  [/^dependenc(?:y|ies)\s*:/i, "area:dependencies"],
];
const TITLE_PREFIX = /^\s*\[P[0-4](?:[-_][a-z0-9]+)*\]\s*/i;
const WITHHELD = /details withheld/i;
const RED_MAIN = /(?<![a-z0-9])(?:main is red|red main)(?![a-z0-9])/i;
const BODY_PRIORITY = /^###\s+Priority\s*\n+\s*(P[0-4])(?![a-z0-9])/im;
const INTRODUCED_BY = /^###\s+Introduced by[^\n]*\n\s*(?:#|https:\/\/github\.com\/[^\s/]+\/[^\s/]+\/pull\/)?\d+(?![\w.])/im;
const CODE_SPAN = /`([^`\s]+)`/g;
const SCOPE_SECTION = /^##\s+Scope\s*\n([\s\S]*?)(?=^##\s|(?![\s\S]))/im;
const PATHS_SECTION = /^###\s+Affected paths\s*\n([\s\S]*?)(?=^#{1,3}\s|(?![\s\S]))/im;

export const pathLabel = (file) => PATH_RULES.find(([prefix]) => file.replace(/^\.\//, "").startsWith(prefix))?.[1] ?? null;

const spans = (text) => [...text.matchAll(CODE_SPAN)].map((match) => match[1]);

export function inferPriority({ title = "", body = "", labels = [] }) {
  const named = priorityOf({ title, labels });
  if (named !== "none") return PRIORITY_LABELS[named];
  const answered = body.match(BODY_PRIORITY);
  if (answered) return PRIORITY_LABELS[answered[1].toUpperCase()];
  if (RED_MAIN.test(title)) return "P0-Critical";
  if (labels.includes("release-blocker")) return "P1-High";
  return null;
}

export function inferLabels({ title = "", body = "", labels = [], paths = [] } = {}) {
  const found = new Set(labels.filter((label) => CANONICAL.has(label)));
  const bare = title.replace(TITLE_PREFIX, "");
  const head = bare.includes(":") ? bare.slice(0, bare.indexOf(":")) : "";
  for (const [pattern, label] of TITLE_RULES) if (pattern.test(bare)) found.add(label);
  if (!/^workflow\s*:/i.test(bare)) {
    for (const rule of FAMILY_RULES) if (rule.token.test(bare) || rule.head.test(head)) found.add(rule.label);
  }
  const scope = body.match(SCOPE_SECTION)?.[1] ?? "";
  const answered = (body.match(PATHS_SECTION)?.[1] ?? "").split(/[\s,`]+/);
  for (const file of [...paths, ...spans(title), ...spans(scope), ...answered]) {
    const label = pathLabel(file);
    if (label) found.add(label);
  }
  if (INTRODUCED_BY.test(body)) found.add("regression");
  if (WITHHELD.test(title)) {
    found.add("security:withheld");
    found.add("area:security");
  }
  const type = TYPE_PRECEDENCE.find((label) => found.has(label));
  for (const label of TYPE_PRECEDENCE) if (label !== type) found.delete(label);
  const priority = inferPriority({ title, body, labels });
  for (const label of new Set(Object.values(PRIORITY_LABELS))) found.delete(label);
  if (priority) found.add(priority);
  const otherStatus = [...found].some((label) => label.startsWith("status:") && label !== "status:triage");
  if (priority || otherStatus) found.delete("status:triage");
  else found.add("status:triage");
  return SCHEMA.labels.map((label) => label.name).filter((name) => found.has(name));
}

function usage(message) {
  process.stderr.write(`${message}\n${USAGE}\n`);
  process.exit(2);
}

function main() {
  let values;
  try {
    ({ values } = parseArgs({ options: { title: { type: "string" }, body: { type: "string" }, labels: { type: "string" }, paths: { type: "string" }, json: { type: "boolean" }, help: { type: "boolean", short: "h" } } }));
  } catch (error) {
    usage(error.message);
  }
  if (values.help) {
    process.stdout.write(`${USAGE}\n`);
    return;
  }
  if (values.title === undefined && values.body === undefined && values.labels === undefined && values.paths === undefined) usage("nothing to classify: give --title, --body, --labels or --paths");
  const list = (text) => (text ?? "").split(",").map((item) => item.trim()).filter(Boolean);
  let body = "";
  try {
    if (values.body !== undefined) body = fs.readFileSync(values.body === "-" ? 0 : values.body, "utf8");
  } catch (error) {
    usage(error.message);
  }
  const found = inferLabels({ title: values.title ?? "", body: body.replace(/\r\n/g, "\n"), labels: list(values.labels), paths: list(values.paths) });
  process.stdout.write(values.json ? `${JSON.stringify(found)}\n` : `${found.join("\n")}\n`);
}

if (process.argv[1] && fs.realpathSync(process.argv[1]) === import.meta.filename) main();
