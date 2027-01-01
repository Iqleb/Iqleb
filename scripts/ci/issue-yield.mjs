#!/usr/bin/env node
import fs from "node:fs";
import { parseArgs } from "node:util";

const USAGE = `usage: node scripts/ci/issue-yield.mjs [--issues <file|->] [--since YYYY-MM-DD] [--now <ISO>] [--waves] [--json]

--issues holds either a JSON array of issues as the GitHub API or MCP lists them
(number, title, body, state, labels, created_at, closed_at; an item with a
pull_request key is ignored), or an object whose issues or items key holds that
array or one "<number><TAB><state><TAB><created ISO><TAB>
<labels, comma separated><TAB><title>[<TAB><closed ISO>]" line per issue, where
the title writes a tab as \\t, a line feed as \\n, a carriage return as \\r and a
backslash as \\\\. Standard input is read when --issues is absent or "-".
Priority is the "[Pn]" prefix of the title, else the first line after a "### Priority" heading of the body (such as "P2" or "P2 - Medium"), else a "Pn", "priority: Pn", "priority/Pn" or "priority-Pn" label (any case, n from 0 to 4), each with an optional suffix such as P0-Critical, else none.
Prints issues filed and closed per UTC day and ISO week by priority, the open
count per priority, the share of found-by-agent issues, the new P0/P1/P2 clock,
the days since the last reader-format P0/P1/P2, and with --waves the issues filed
per UTC hour. --json prints the same data as JSON. --since limits the day and
week rows; --now fixes the clock for a reproducible run.
Makes no network call. Exit 0 when done, 2 on a usage error.`;

const PRIORITIES = ["P0", "P1", "P2", "P3", "P4", "none"];
const URGENT = new Set(["P0", "P1", "P2"]);
const TITLE_PRIORITY = /^\s*\[(P[0-4])(?:[-_][a-z0-9]+)*\]/i;
const LABEL_PRIORITY = /^(?:priority[\s:/-]*)?(P[0-4])(?:[-_][a-z0-9]+)*$/i;
const FORM_PRIORITY = /^###[ \t]+Priority[ \t]*\r?\n(?:[ \t]*\r?\n)*[ \t]*(P[0-4])(?![a-z0-9])/im;
export const READER_TOKENS = [
  "csv", "tsv", "psv", "txt", "json", "jsonl", "ndjson", "msgpack",
  "mpk", "bson", "cbor", "xlsx", "xlsm", "xltx", "xltm", "xlam",
  "xls", "xlsb", "ods", "pdf", "docx", "markdown", "rtf", "rtfd", "textclipping", "html",
  "htm", "adoc", "asciidoc", "rst", "epub", "odt", "fb2", "fb2.zip",
  "ipynb", "eml", "mbox", "parquet", "avro", "orc", "arrow", "feather",
  "sqlite", "sqlite3", "vcf", "vcard", "ics", "ical", "icalendar", "dbf",
  "fwf", "dta", "xpt", "xml", "html-tables", "geojson", "gpx", "kml",
  "kmz", "shp", "gpkg", "png", "jpg", "jpeg", "jfif", "bmp",
  "tif", "tiff", "webp", "gif", "tga", "pbm", "pgm", "ppm",
  "pnm", "pam", "qoi", "ico", "icns", "wav", "aiff", "aif",
  "aifc", "flac", "mp3", "ogg", "oga", "m4a", "caf", "svg",
  "psd", "psb", "dng", "cr2", "cr3", "nef", "nrw", "pef",
  "srw", "mp4", "mkv", "webm", "3gp", "3g2", "m4v", "mts",
  "m2ts", "mpg", "mpeg", "vob", "srt", "vtt", "ssa", "lrc",
  "ttml", "dfxp", "sbv", "tgz", "tar.gz", "tzst", "tar.zst", "txz",
  "tar.xz", "tbz2", "tar.bz2", "lz4", "7z", "cbz", "cb7", "ttf",
  "otf", "woff", "woff2", "eot", "ttc", "otc", "pptx", "ppsx",
  "potx", "pptm", "ppsm", "potm", "odp", "fodp", "stl", "obj",
  "ply",
];
export const READER_AMBIGUOUS = ["md", "ts", "db", "sub", "au", "dat", "iso", "zip", "tar", "mov", "ass", "snd", "cab", "wave"];
const WORD = (alternatives) => `(?<![a-z0-9])(?:${alternatives})(?![a-z0-9])`;
const escapeToken = (token) => token.replace(/\./g, "\\.");
const NEVER_IN_TITLES = ["md", "ts"];
const AMBIGUOUS_ALTERNATIVES = READER_AMBIGUOUS.filter((token) => !NEVER_IN_TITLES.includes(token)).map(escapeToken).join("|");
const READER_WORD = "reader|decoder|parser|writer|converter|conversion|archive|extraction|extractor|file|files|format|image";
const GAP = "(?:\\s+[a-z0-9]+){0,2}\\s+";
export const READER_FORMAT = new RegExp(WORD(READER_TOKENS.map(escapeToken).join("|")), "i");
const READER_FORMAT_BOUND = new RegExp(`\\.(?:${AMBIGUOUS_ALTERNATIVES})(?![a-z0-9])|${WORD(`(?:${AMBIGUOUS_ALTERNATIVES})${GAP}(?:${READER_WORD})|(?:${READER_WORD})${GAP}(?:${AMBIGUOUS_ALTERNATIVES})`)}`, "i");
const READER_LABEL_FORMAT = new RegExp(WORD([...READER_TOKENS, ...READER_AMBIGUOUS].map(escapeToken).join("|")), "i");
export const namesReaderFormat = (issue) => READER_FORMAT.test(issue.title) || READER_FORMAT_BOUND.test(issue.title) || issue.labels.some((label) => READER_LABEL_FORMAT.test(label));
const AGENT_LABEL = "found-by-agent";
const HOUR = 3_600_000;
const DAY = 24 * HOUR;
const GAP_WINDOW_DAYS = 14;
const ESCAPES = { n: "\n", r: "\r", t: "\t", "\\": "\\" };

export function priorityOf(issue) {
  const fromTitle = issue.title.match(TITLE_PRIORITY);
  if (fromTitle) return fromTitle[1].toUpperCase();
  const fromForm = (issue.body ?? "").match(FORM_PRIORITY);
  if (fromForm) return fromForm[1].toUpperCase();
  for (const label of issue.labels) {
    const fromLabel = label.match(LABEL_PRIORITY);
    if (fromLabel) return fromLabel[1].toUpperCase();
  }
  return "none";
}

export function isoWeek(day) {
  const date = new Date(`${day}T00:00:00Z`);
  const weekday = (date.getUTCDay() + 6) % 7;
  date.setUTCDate(date.getUTCDate() - weekday + 3);
  const year = date.getUTCFullYear();
  const week = 1 + Math.floor((date - Date.UTC(year, 0, 1)) / DAY / 7);
  return `${year}-W${String(week).padStart(2, "0")}`;
}

const instant = (text) => {
  const time = Date.parse(text);
  if (Number.isNaN(time)) throw new Error(`not a timestamp: ${text}`);
  return time;
};

const labelName = (label) => (typeof label === "string" ? label : label.name);

function fromJson(data) {
  const items = Array.isArray(data) ? data : data?.issues ?? data?.items;
  if (!Array.isArray(items)) throw new Error("the JSON export is neither an array nor an object with an issues array");
  return items
    .filter((item) => !("pull_request" in item))
    .map((item) => ({
      title: item.title ?? "",
      open: String(item.state).toLowerCase() === "open",
      body: item.body ?? "",
      labels: (item.labels ?? []).map(labelName),
      created: instant(item.created_at),
      closed: item.closed_at ? instant(item.closed_at) : null,
    }));
}

function fromTsv(text) {
  return text.split("\n").map((line) => line.replace(/\r$/, "")).filter((line) => line !== "").map((line, index) => {
    const parts = line.split("\t");
    if (parts.length < 5 || parts.length > 6 || !/^\d+$/.test(parts[0])) throw new Error(`line ${index + 1} is not "<number><TAB><state><TAB><created><TAB><labels><TAB><title>"`);
    return {
      title: parts[4].replace(/\\([nrt\\])/g, (_, escape) => ESCAPES[escape]),
      open: parts[1].trim().toLowerCase() === "open",
      labels: parts[3].split(",").map((label) => label.trim()).filter(Boolean),
      created: instant(parts[2]),
      closed: parts[5] ? instant(parts[5]) : null,
    };
  });
}

export function parseExport(text) {
  const trimmed = text.trim();
  if (trimmed === "") return [];
  return /^[[{]/.test(trimmed) ? fromJson(JSON.parse(trimmed)) : fromTsv(text);
}

const dayOf = (time) => new Date(time).toISOString().slice(0, 10);
const hourOf = (time) => new Date(time).toISOString().slice(0, 13).replace("T", " ");
const emptyRow = () => Object.fromEntries(PRIORITIES.map((priority) => [priority, 0]));

function tally(entries, key, since) {
  const rows = new Map();
  for (const [time, priority] of entries) {
    const bucket = key(time);
    if (since !== null && dayOf(time) < since) continue;
    if (!rows.has(bucket)) rows.set(bucket, emptyRow());
    rows.get(bucket)[priority] += 1;
  }
  return [...rows].sort((a, b) => (a[0] < b[0] ? -1 : 1)).map(([period, counts]) => ({ period, ...counts, total: PRIORITIES.reduce((sum, priority) => sum + counts[priority], 0) }));
}

function longestGap(times, now) {
  const start = now - GAP_WINDOW_DAYS * DAY;
  const points = [start, ...times.filter((time) => time >= start && time <= now).sort((a, b) => a - b), now];
  return Math.max(...points.slice(1).map((time, index) => time - points[index])) / HOUR;
}

export function summarize(issues, { since = null, now = Date.now() } = {}) {
  const rated = issues.map((issue) => ({ ...issue, priority: priorityOf(issue) }));
  const filed = rated.map((issue) => [issue.created, issue.priority]);
  const closed = rated.filter((issue) => issue.closed !== null).map((issue) => [issue.closed, issue.priority]);
  const open = emptyRow();
  for (const issue of rated) if (issue.open) open[issue.priority] += 1;
  const agent = rated.filter((issue) => issue.labels.includes(AGENT_LABEL)).length;
  const urgent = rated.filter((issue) => URGENT.has(issue.priority) && issue.created <= now);
  const lastUrgent = urgent.reduce((last, issue) => Math.max(last, issue.created), -Infinity);
  const lastReader = urgent.filter(namesReaderFormat).reduce((last, issue) => Math.max(last, issue.created), -Infinity);
  const p2Within = (hours) => rated.filter((issue) => issue.priority === "P2" && issue.created > now - hours * HOUR && issue.created <= now).length;
  const themes = new Map();
  for (const issue of rated) {
    for (const label of issue.labels.filter((label) => label.startsWith("hunt:"))) {
      if (!themes.has(label)) themes.set(label, []);
      themes.get(label).push([issue.created, issue.priority]);
    }
  }
  return {
    since,
    now: new Date(now).toISOString(),
    filedByDay: tally(filed, dayOf, since),
    filedByWeek: tally(filed, (time) => isoWeek(dayOf(time)), since),
    closedByDay: tally(closed, dayOf, since),
    closedByWeek: tally(closed, (time) => isoWeek(dayOf(time)), since),
    filedByHour: tally(filed, hourOf, since),
    themes: Object.fromEntries([...themes].sort().map(([theme, entries]) => [theme, tally(entries, () => "all", since)[0] ?? null])),
    open,
    closedWithoutDate: rated.filter((issue) => !issue.open && issue.closed === null).length,
    agentFound: agent === 0 ? null : { count: agent, total: rated.length, share: agent / rated.length },
    newP2Clock: {
      hoursSinceLastP1P2: lastUrgent === -Infinity ? null : (now - lastUrgent) / HOUR,
      longestGapHoursLast14Days: longestGap(urgent.map((issue) => issue.created), now),
      daysSinceLastReaderP1P2: lastReader === -Infinity ? null : Math.floor((now - lastReader) / DAY),
      p2Last24Hours: p2Within(24),
      p2Last72Hours: p2Within(72),
    },
  };
}

function table(rows, first) {
  const head = `| ${first} | ${PRIORITIES.join(" | ")} | total |`;
  const lines = rows.map((row) => `| ${row.period} | ${PRIORITIES.map((priority) => row[priority]).join(" | ")} | ${row.total} |`);
  return [head, `|${"---|".repeat(PRIORITIES.length + 2)}`, ...(lines.length === 0 ? ["| (none) |"] : lines)].join("\n");
}

export function render(summary, { waves = false } = {}) {
  const clock = summary.newP2Clock;
  const hours = (value) => (value === null ? "no P0, P1 or P2 filed" : `${value.toFixed(1)} h`);
  const parts = [
    `as of ${summary.now}${summary.since ? `, since ${summary.since}` : ""}`,
    `filed per UTC day\n${table(summary.filedByDay, "day")}`,
    `filed per ISO week\n${table(summary.filedByWeek, "week")}`,
    `closed per UTC day\n${table(summary.closedByDay, "day")}`,
    `closed per ISO week\n${table(summary.closedByWeek, "week")}`,
    ...(summary.closedWithoutDate > 0 ? [`note: ${summary.closedWithoutDate} closed issues carry no closed_at, so the closed tables omit them`] : []),
    `open now: ${PRIORITIES.map((priority) => `${priority} ${summary.open[priority]}`).join(", ")}`,
    summary.agentFound === null ? `${AGENT_LABEL}: no issue carries the label` : `${AGENT_LABEL}: ${summary.agentFound.count} of ${summary.agentFound.total} (${(summary.agentFound.share * 100).toFixed(1)}%)`,
  ];
  for (const [theme, row] of Object.entries(summary.themes)) parts.push(`${theme}\n${table(row === null ? [] : [{ ...row, period: "all" }], "theme")}`);
  parts.push(
    `hours since the last P0, P1 or P2 filed: ${hours(clock.hoursSinceLastP1P2)}`,
    `longest gap between P0, P1 or P2 in the last 14 days: ${clock.longestGapHoursLast14Days.toFixed(1)} h`,
    `days since the last reader-format P0, P1 or P2: ${clock.daysSinceLastReaderP1P2 ?? "none filed"}`,
    `P2 filed in the last 24 h: ${clock.p2Last24Hours}, in the last 72 h: ${clock.p2Last72Hours}`,
  );
  if (waves) parts.push(`filed per UTC hour\n${table(summary.filedByHour, "hour")}`);
  return `${parts.join("\n\n")}\n`;
}

function usage(message) {
  process.stderr.write(`${message}\n${USAGE}\n`);
  process.exit(2);
}

function main() {
  let values;
  try {
    ({ values } = parseArgs({ options: { issues: { type: "string" }, since: { type: "string" }, now: { type: "string" }, waves: { type: "boolean" }, json: { type: "boolean" } } }));
  } catch (error) {
    usage(error.message);
  }
  if (values.since !== undefined && !/^\d{4}-\d{2}-\d{2}$/.test(values.since)) usage("--since must be YYYY-MM-DD");
  let summary;
  try {
    const source = values.issues === undefined || values.issues === "-" ? 0 : values.issues;
    const now = values.now === undefined ? Date.now() : instant(values.now);
    summary = summarize(parseExport(fs.readFileSync(source, "utf8")), { since: values.since ?? null, now });
  } catch (error) {
    usage(error.message);
  }
  process.stdout.write(values.json ? `${JSON.stringify(summary, null, 2)}\n` : render(summary, { waves: values.waves }));
}

if (process.argv[1] && fs.realpathSync(process.argv[1]) === import.meta.filename) main();
