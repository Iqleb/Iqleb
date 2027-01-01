import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { READER_AMBIGUOUS, READER_FORMAT, READER_TOKENS, namesReaderFormat, isoWeek, parseExport, priorityOf, render, summarize } from "./issue-yield.mjs";

const SCRIPT = path.resolve(import.meta.dirname, "issue-yield.mjs");
const NOW = Date.parse("2026-10-20T03:00:00Z");
const DAYS = {
  "2026-10-11": { P2: 2, P3: 5, P4: 3, none: 0 },
  "2026-10-12": { P2: 0, P3: 4, P4: 4, none: 0 },
  "2026-10-17": { P2: 1, P3: 13, P4: 3, none: 2 },
  "2026-10-18": { P2: 15, P3: 62, P4: 64, none: 2 },
  "2026-10-19": { P2: 3, P3: 25, P4: 14, none: 41 },
  "2026-10-20": { P2: 6, P3: 3, P4: 1, none: 1 },
};
const OPEN = { P2: 14, P3: 59, P4: 46, none: 36 };

function corpus() {
  const issues = [];
  const left = { ...OPEN };
  let number = 1;
  for (const [day, counts] of Object.entries(DAYS)) {
    for (const [priority, count] of Object.entries(counts)) {
      for (let index = 0; index < count; index += 1) {
        const open = left[priority] > 0;
        if (open) left[priority] -= 1;
        const minute = String(index % 50).padStart(2, "0");
        const last = day === "2026-10-20" && priority === "P2" && index === count - 1;
        const created = last ? "2026-10-20T02:37:00Z" : `${day}T01:${minute}:00Z`;
        issues.push({
          number: number++,
          title: priority === "none" ? "plain title" : `[${priority}] ${last ? "parquet" : "other"} finding`,
          state: open ? "open" : "closed",
          labels: [{ name: "found-by-agent" }],
          created_at: created,
          closed_at: open ? null : "2026-10-20T01:00:00Z",
          user: { login: "agent" },
        });
      }
    }
  }
  return issues;
}

const issue = (fields) => ({ number: 1, title: "x", state: "open", labels: [], created_at: "2026-10-20T00:00:00Z", closed_at: null, ...fields });
const run = (input, ...args) => {
  const result = spawnSync("node", [SCRIPT, ...args], { encoding: "utf8", timeout: 30000, input });
  return { status: result.status, out: result.stdout, err: result.stderr };
};

test("the 274 issue corpus reproduces the day table, 27 P2 and the open counts", () => {
  const issues = corpus();
  assert.equal(issues.length, 274);
  const summary = summarize(parseExport(JSON.stringify(issues)), { now: NOW });
  for (const row of summary.filedByDay) assert.deepEqual({ P2: row.P2, P3: row.P3, P4: row.P4, none: row.none }, DAYS[row.period]);
  assert.equal(summary.filedByDay.reduce((sum, row) => sum + row.P2, 0), 27);
  assert.deepEqual(summary.filedByDay.map((row) => row.total), [10, 8, 19, 143, 83, 11]);
  assert.deepEqual({ P2: summary.open.P2, P3: summary.open.P3, P4: summary.open.P4, none: summary.open.none }, OPEN);
  assert.equal(summary.agentFound.count, 274);
});

test("days since the last reader P2 is 0 on the corpus and the hours are 0.4", () => {
  const summary = summarize(parseExport(JSON.stringify(corpus())), { now: NOW });
  assert.equal(summary.newP2Clock.daysSinceLastReaderP1P2, 0);
  assert.equal(summary.newP2Clock.hoursSinceLastP1P2.toFixed(1), "0.4");
  assert.equal(summary.newP2Clock.p2Last24Hours, 6);
  assert.equal(summary.newP2Clock.p2Last72Hours, 24);
});

test("priority comes from the title prefix, then a label, and not from a tag inside the title", () => {
  assert.equal(priorityOf({ title: "[P1] a", labels: ["P3"] }), "P1");
  assert.equal(priorityOf({ title: " [p2] a", labels: [] }), "P2");
  assert.equal(priorityOf({ title: "a [P2] b", labels: [] }), "none");
  assert.equal(priorityOf({ title: "a", labels: ["priority: P3"] }), "P3");
  assert.equal(priorityOf({ title: "[P5] a", labels: ["P9", "bug"] }), "none");
});

test("pull requests mixed into the export are ignored", () => {
  const items = [issue({ number: 1, title: "[P2] a" }), issue({ number: 2, title: "[P2] b", pull_request: { url: "x" } })];
  assert.equal(parseExport(JSON.stringify(items)).length, 1);
});

test("a closed-as-not-planned issue counts as filed and closed, not open", () => {
  const summary = summarize(parseExport(JSON.stringify([issue({ title: "[P3] a", state: "closed", state_reason: "not_planned", closed_at: "2026-10-20T02:00:00Z" })])), { now: NOW });
  assert.equal(summary.open.P3, 0);
  assert.equal(summary.filedByDay[0].P3, 1);
  assert.equal(summary.closedByDay[0].P3, 1);
});

test("UTC day boundaries: 23:59:59Z and 00:00:00Z fall on different days and weeks", () => {
  const items = [issue({ number: 1, created_at: "2026-10-18T23:59:59Z" }), issue({ number: 2, created_at: "2026-10-19T00:00:00Z" }), issue({ number: 3, created_at: "2026-10-19T01:30:00+02:00" })];
  const summary = summarize(parseExport(JSON.stringify(items)), { now: NOW });
  assert.deepEqual(summary.filedByDay.map((row) => [row.period, row.total]), [["2026-10-18", 2], ["2026-10-19", 1]]);
  assert.deepEqual(summary.filedByWeek.map((row) => [row.period, row.total]), [["2026-W42", 2], ["2026-W43", 1]]);
});

test("an empty export prints empty tables, a full-window gap and no clock", () => {
  const summary = summarize(parseExport("[]"), { now: NOW });
  assert.deepEqual(summary.filedByDay, []);
  assert.equal(summary.newP2Clock.hoursSinceLastP1P2, null);
  assert.equal(summary.newP2Clock.daysSinceLastReaderP1P2, null);
  assert.equal(summary.newP2Clock.longestGapHoursLast14Days, 336);
  assert.equal(summary.agentFound, null);
  assert.match(render(summary), /no P0, P1 or P2 filed/);
  assert.deepEqual(parseExport(""), []);
});

test("the longest gap in 14 days is measured between P0, P1 and P2 filings and the window ends", () => {
  const items = [issue({ number: 1, title: "[P2] a", created_at: "2026-10-10T00:00:00Z" }), issue({ number: 2, title: "[P1] b", created_at: "2026-10-12T00:00:00Z" }), issue({ number: 3, title: "[P3] c", created_at: "2026-10-15T00:00:00Z" })];
  const summary = summarize(parseExport(JSON.stringify(items)), { now: NOW });
  assert.equal(summary.newP2Clock.longestGapHoursLast14Days, (NOW - Date.parse("2026-10-12T00:00:00Z")) / 3_600_000);
});

test("a reader format in the title or label is needed for the reader clock", () => {
  const items = [issue({ number: 1, title: "[P2] csv reader", created_at: "2026-10-15T00:00:00Z" }), issue({ number: 2, title: "[P2] gui crash", created_at: "2026-10-19T00:00:00Z" }), issue({ number: 3, title: "[P3] parquet", created_at: "2026-10-20T00:00:00Z" }), issue({ number: 4, title: "[P2] a", labels: ["xlsx"], created_at: "2026-10-17T00:00:00Z" })];
  const summary = summarize(parseExport(JSON.stringify(items)), { now: NOW });
  assert.equal(summary.newP2Clock.daysSinceLastReaderP1P2, 3);
});

test("the agent share is null without the label and a fraction with it", () => {
  const items = [issue({ number: 1, labels: ["found-by-agent"] }), issue({ number: 2 }), issue({ number: 3, labels: [{ name: "found-by-agent" }] }), issue({ number: 4 })];
  assert.equal(summarize(parseExport(JSON.stringify(items)), { now: NOW }).agentFound.share, 0.5);
});

test("hunt labels produce a per-theme row", () => {
  const items = [issue({ number: 1, title: "[P2] a", labels: ["hunt:csv"] }), issue({ number: 2, title: "[P3] b", labels: ["hunt:csv"] })];
  const summary = summarize(parseExport(JSON.stringify(items)), { now: NOW });
  assert.deepEqual([summary.themes["hunt:csv"].P2, summary.themes["hunt:csv"].P3], [1, 1]);
});

test("--since drops earlier day rows but not the open counts", () => {
  const items = [issue({ number: 1, created_at: "2026-10-01T00:00:00Z", title: "[P2] a" }), issue({ number: 2, created_at: "2026-10-19T00:00:00Z" })];
  const summary = summarize(parseExport(JSON.stringify(items)), { now: NOW, since: "2026-10-10" });
  assert.deepEqual(summary.filedByDay.map((row) => row.period), ["2026-10-19"]);
  assert.equal(summary.open.P2, 1);
});

test("the TSV export with escaped titles gives the same priorities as JSON", () => {
  const tsv = "1\topen\t2026-10-19T10:00:00Z\tfound-by-agent,bug\t[P2] a\\tb\\\\c\n2\tclosed\t2026-10-19T11:00:00Z\t\tno prefix\t2026-10-20T00:00:00Z\r\n";
  const parsed = parseExport(tsv);
  assert.equal(parsed[0].title, "[P2] a\tb\\c");
  assert.deepEqual(parsed.map((item) => item.open), [true, false]);
  assert.equal(summarize(parsed, { now: NOW }).closedByDay[0].none, 1);
  assert.throws(() => parseExport("x\topen\n"), /line 1/);
});

test("--waves groups by UTC hour", () => {
  const items = [issue({ number: 1, created_at: "2026-10-19T10:05:00Z" }), issue({ number: 2, created_at: "2026-10-19T10:55:00Z" }), issue({ number: 3, created_at: "2026-10-19T11:00:00Z" })];
  const summary = summarize(parseExport(JSON.stringify(items)), { now: NOW });
  assert.deepEqual(summary.filedByHour.map((row) => [row.period, row.total]), [["2026-10-19 10", 2], ["2026-10-19 11", 1]]);
  assert.match(render(summary, { waves: true }), /filed per UTC hour/);
  assert.doesNotMatch(render(summary), /filed per UTC hour/);
});

test("the command reads a file or stdin, prints text or JSON, and exits 2 on bad input", () => {
  const file = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "issue-yield-")), "issues.json");
  fs.writeFileSync(file, JSON.stringify(corpus()));
  const text = run("", "--issues", file, "--now", "2026-10-20T03:00:00Z");
  assert.equal(text.status, 0);
  assert.match(text.out, /days since the last reader-format P0, P1 or P2: 0/);
  const json = run(fs.readFileSync(file, "utf8"), "--json", "--now", "2026-10-20T03:00:00Z");
  assert.equal(JSON.parse(json.out).filedByDay.length, 6);
  assert.equal(run("[", "--issues", "-").status, 2);
  assert.equal(run("[]", "--bogus").status, 2);
  assert.equal(run("[]", "--since", "yesterday").status, 2);
  assert.equal(run("", "--issues", "/nonexistent/file").status, 2);
});

test("the script imports no network module and calls no fetch", () => {
  const source = fs.readFileSync(SCRIPT, "utf8");
  assert.doesNotMatch(source, /node:(?:https?|net|tls|dgram|dns|http2)\b/);
  assert.doesNotMatch(source, /\bfetch\s*\(|child_process|XMLHttpRequest|WebSocket/);
  assert.deepEqual([...source.matchAll(/^import .* from "([^"]+)"/gm)].map((match) => match[1]), ["node:fs", "node:util"]);
});

test("boundaries: P5 label, upper-case state, since day, 24 h edge, future P2, floor of days, hunt prefix, TSV width, closed without a closed_at", () => {
  assert.equal(priorityOf({ title: "a", labels: ["P5"] }), "none");
  assert.equal(parseExport(JSON.stringify([issue({ state: "OPEN" })]))[0].open, true);
  const since = summarize(parseExport(JSON.stringify([issue({ created_at: "2026-10-19T00:00:00Z" })])), { now: NOW, since: "2026-10-19" });
  assert.equal(since.filedByDay.length, 1);
  const edge = summarize(parseExport(JSON.stringify([issue({ title: "[P2] a", created_at: "2026-10-19T03:00:00Z" })])), { now: NOW });
  assert.equal(edge.newP2Clock.p2Last24Hours, 0);
  assert.equal(edge.newP2Clock.p2Last72Hours, 1);
  const future = summarize(parseExport(JSON.stringify([issue({ title: "[P2] a", created_at: "2026-10-21T00:00:00Z" })])), { now: NOW });
  assert.equal(future.newP2Clock.hoursSinceLastP1P2, null);
  assert.equal(future.newP2Clock.p2Last24Hours, 0);
  const floor = summarize(parseExport(JSON.stringify([issue({ title: "[P2] csv", created_at: "2026-10-18T15:00:00Z" })])), { now: NOW });
  assert.equal(floor.newP2Clock.daysSinceLastReaderP1P2, 1);
  const themes = summarize(parseExport(JSON.stringify([issue({ labels: ["hunting", "xhunt:a"] })])), { now: NOW });
  assert.deepEqual(themes.themes, {});
  assert.throws(() => parseExport("1\topen\t2026-10-19T10:00:00Z\ttitle\n"), /line 1/);
  const closed = summarize(parseExport(JSON.stringify([issue({ title: "[P3] a", state: "closed" })])), { now: NOW });
  assert.equal(closed.open.P3, 0);
});

function referenceIsoWeek(day) {
  const date = Date.parse(`${day}T00:00:00Z`);
  const monday = (year) => {
    const jan4 = new Date(Date.UTC(year, 0, 4));
    return jan4.getTime() - ((jan4.getUTCDay() + 6) % 7) * 86400000;
  };
  const year = new Date(date).getUTCFullYear();
  const isoYear = [year + 1, year, year - 1].find((candidate) => monday(candidate) <= date);
  return `${isoYear}-W${String(Math.floor((date - monday(isoYear)) / 604800000) + 1).padStart(2, "0")}`;
}

test("isoWeek equals an independent implementation on every day from 2015 to 2036", () => {
  const first = Date.parse("2015-01-01T00:00:00Z");
  const last = Date.parse("2036-12-31T00:00:00Z");
  for (let time = first; time <= last; time += 86400000) {
    const day = new Date(time).toISOString().slice(0, 10);
    assert.equal(isoWeek(day), referenceIsoWeek(day), day);
  }
  const named = { "2020-12-31": "2020-W53", "2021-01-03": "2020-W53", "2021-01-04": "2021-W01", "2026-12-28": "2026-W53", "2027-01-03": "2026-W53", "2027-01-04": "2027-W01", "2024-02-29": "2024-W09" };
  for (const [day, week] of Object.entries(named)) assert.equal(isoWeek(day), week);
});

test("closed tables count each priority on the day and week of closing", () => {
  const items = ["P0", "P1", "P2", "P3", "P4"].map((priority, index) => issue({ number: index + 1, title: `[${priority}] a`, state: "closed", created_at: "2026-10-01T00:00:00Z", closed_at: "2026-10-19T10:00:00Z" }));
  items.push(issue({ number: 5, title: "plain", state: "closed", created_at: "2026-10-01T00:00:00Z", closed_at: "2026-10-18T10:00:00Z" }));
  const summary = summarize(parseExport(JSON.stringify(items)), { now: NOW });
  const pick = (row) => [row.P0, row.P1, row.P2, row.P3, row.P4, row.none, row.total];
  assert.deepEqual(summary.closedByDay.map((row) => [row.period, ...pick(row)]), [["2026-10-18", 0, 0, 0, 0, 0, 1, 1], ["2026-10-19", 1, 1, 1, 1, 1, 0, 5]]);
  assert.deepEqual(summary.closedByWeek.map((row) => [row.period, ...pick(row)]), [["2026-W42", 0, 0, 0, 0, 0, 1, 1], ["2026-W43", 1, 1, 1, 1, 1, 0, 5]]);
  assert.match(render(summary), /closed per UTC day\n\| day \| P0 \| P1 \| P2 \| P3 \| P4 \| none \| total \|\n\|---\|---\|---\|---\|---\|---\|---\|---\|\n\| 2026-10-18 \| 0 \| 0 \| 0 \| 0 \| 0 \| 1 \| 1 \|/);
});

test("an object wrapping the issues is read like the array, and closed issues without closed_at get a note", () => {
  const items = [issue({ number: 1, title: "[P2] a", state: "closed" }), issue({ number: 2, title: "[P3] b" })];
  const wrapped = parseExport(JSON.stringify({ issues: items, pageInfo: { hasNextPage: false } }));
  assert.deepEqual(wrapped, parseExport(JSON.stringify(items)));
  assert.deepEqual(parseExport(JSON.stringify({ items })), wrapped);
  const summary = summarize(wrapped, { now: NOW });
  assert.equal(summary.closedWithoutDate, 1);
  assert.match(render(summary), /note: 1 closed issues carry no closed_at/);
  assert.doesNotMatch(render(summarize(parseExport(JSON.stringify([items[1]])), { now: NOW })), /carry no closed_at/);
  assert.throws(() => parseExport(JSON.stringify({ total: 1 })), /neither an array/);
  assert.throws(() => parseExport("{"), SyntaxError);
});

const labelNames = ["P0-Critical", "P1-High", "P2-Medium", "P3-Low", "p0", "P4", "priority: P0-Critical", "priority/P1-High"];

test("priority parses P0 to P4 in titles and in bare and suffixed labels", () => {
  for (const level of [0, 1, 2, 3, 4]) assert.equal(priorityOf({ title: `[P${level}] a`, labels: [] }), `P${level}`);
  assert.equal(priorityOf({ title: "[P0-Critical] a", labels: [] }), "P0");
  assert.equal(priorityOf({ title: " [p3-low] a", labels: [] }), "P3");
  assert.deepEqual(labelNames.map((name) => priorityOf({ title: "a", labels: [name] })), ["P0", "P1", "P2", "P3", "P0", "P4", "P0", "P1"]);
  assert.equal(priorityOf({ title: "a", labels: ["P0-", "P0 Critical", "P5-High"] }), "none");
});

test("P0 counts in the open, filed and closed tables and the urgency clock", () => {
  const items = [
    issue({ number: 1, title: "[P0] csv reader", created_at: "2026-10-19T00:00:00Z" }),
    issue({ number: 2, title: "a", labels: ["P0-Critical"], state: "closed", created_at: "2026-10-10T00:00:00Z", closed_at: "2026-10-12T00:00:00Z" }),
  ];
  const summary = summarize(parseExport(JSON.stringify(items)), { now: NOW });
  assert.equal(summary.open.P0, 1);
  assert.equal(summary.filedByDay.reduce((sum, row) => sum + row.P0, 0), 2);
  assert.equal(summary.closedByDay[0].P0, 1);
  assert.equal(summary.newP2Clock.hoursSinceLastP1P2, 27);
  assert.equal(summary.newP2Clock.daysSinceLastReaderP1P2, 1);
  assert.equal(summary.newP2Clock.longestGapHoursLast14Days, 216);
  assert.match(render(summary), /\| day \| P0 \| P1 \|/);
});

function declaredInputTokens() {
  const source = fs.readFileSync(path.resolve(import.meta.dirname, "../../core-formats/src/input_format.rs"), "utf8");
  const table = source.slice(source.indexOf("\ninput_formats! {"));
  const tokens = new Set();
  for (const row of table.matchAll(/=> "[^"]*",\s*\[([^\]]*)\](?:\s*\+\s*\[([^\]]*)\])?/g)) {
    for (const list of [row[1], row[2]]) for (const token of (list ?? "").matchAll(/"([^"]+)"/g)) tokens.add(token[1]);
  }
  for (const token of source.match(/COMPOUND_INPUT_EXTENSIONS[^=]*=\s*&\[([^\]]*)\]/)[1].matchAll(/"([^"]+)"/g)) tokens.add(token[1]);
  return [...tokens];
}

test("READER_TOKENS and READER_AMBIGUOUS together are exactly the tokens declared in core-formats", () => {
  const declared = declaredInputTokens().sort();
  assert.deepEqual([...READER_TOKENS, ...READER_AMBIGUOUS].sort(), declared);
  assert.equal(new Set([...READER_TOKENS, ...READER_AMBIGUOUS]).size, declared.length);
});

test("READER_FORMAT matches each unambiguous token and no ambiguous one", () => {
  for (const token of READER_TOKENS) assert.ok(READER_FORMAT.test(`[P1] ${token} reader`), token);
  for (const token of READER_AMBIGUOUS) assert.equal(READER_FORMAT.test(`[P1] ${token} stuff`), false, token);
  assert.ok(READER_FORMAT.test("[P1] tar.gz reader") && READER_FORMAT.test("[P1] html-tables reader"));
});

test("non-reader urgent titles do not match READER_FORMAT", () => {
  for (const title of [
    "[P1] gui crash",
    "[P1] Windows installer rejects signed upgrade (details withheld, see SECURITY.md)",
    "[P2] fix ts typecheck in the settings page",
    "[P1] sub-process hangs on exit",
    "[P2] ISO date shown in the wrong zone",
  ]) assert.equal(namesReaderFormat({ title, labels: [] }), false, title);
});

test("ambiguous tokens name a reader in a label, with a leading dot, or next to a reader word", () => {
  for (const title of [
    "[P0] tar archive path traversal",
    "[P1] zip archive reader loops forever",
    "[P1] MOV atom parser reads past end",
    "[P2] cab extraction hang",
    "[P1] .zip entries with a bad name",
    "[P2] sub converter drops cues",
    "[P1] csv_reader hangs",
    "[P1] parquet_reader panics",
  ]) {
    assert.equal(namesReaderFormat({ title, labels: [] }), true, title);
  }
  for (const label of ["zip", "tar", "iso", "mov", "format:zip", "reader:tar", "md", "ts", "db"]) assert.equal(namesReaderFormat({ title: "[P1] hangs", labels: [label] }), true, label);
  assert.equal(namesReaderFormat({ title: "[P2] SECURITY.md notes", labels: ["security"] }), false);
});

test("a long or underscored priority suffix is accepted", () => {
  assert.equal(priorityOf({ title: "[P0-Critical-Security] a", labels: [] }), "P0");
  assert.equal(priorityOf({ title: "a", labels: ["P1_High"] }), "P1");
  assert.equal(priorityOf({ title: "a", labels: ["P1-"] }), "none");
});

test("bound title forms hold on both sides, across at most two words, and for whole words", () => {
  for (const title of [
    "[P1] archive of tar entries is truncated",
    "[P1] reader for the mov atoms loops",
    "[P1] mov a b parser",
    "[P2] au decoder clips the last frame",
    "[P2] iso image listing is empty",
    "[P1] tar.gz bundle is refused",
  ]) {
    assert.equal(namesReaderFormat({ title, labels: [] }), true, title);
  }
  for (const title of [
    "[P1] mov a b c parser",
    "[P1] parser a b c mov",
    "[P1] gzip archive is refused",
    "[P1] notjson setting is ignored",
    "[P2] ts file is missing from the bundle",
    "[P2] md file is missing from the bundle",
    "[P1] tar-gz bundle is refused",
  ]) {
    assert.equal(namesReaderFormat({ title, labels: [] }), false, title);
  }
});

test("a multi-part priority suffix is accepted on a label", () => {
  assert.equal(priorityOf({ title: "a", labels: ["P0-Critical-Security"] }), "P0");
  assert.equal(priorityOf({ title: "a", labels: ["priority: P2-Medium-Reader"] }), "P2");
});

const FORM = "### Problem\n\nx\n\n### Priority\n\nP2\n\n### Size\n\nS";

test("a body-only form answer P2 is counted as P2", () => {
  assert.equal(priorityOf({ title: "a", body: FORM, labels: [] }), "P2");
  assert.equal(priorityOf({ title: "a", body: "### Priority\n\nP2 - Medium", labels: [] }), "P2");
  assert.equal(priorityOf({ title: "a", body: "### Priority\r\n\r\np1-high\r\n", labels: [] }), "P1");
  const issues = parseExport(JSON.stringify([{ number: 1, title: "a", body: FORM, state: "open", labels: [], created_at: "2026-11-20T00:00:00Z", closed_at: null }]));
  assert.equal(summarize(issues, { now: Date.parse("2026-11-21T00:00:00Z") }).open.P2, 1);
});

test("a title prefix wins over the form answer", () => {
  assert.equal(priorityOf({ title: "[P4] a", body: FORM, labels: [] }), "P4");
});

test("the form answer wins over a label, and the label is used when neither title nor body names one", () => {
  assert.equal(priorityOf({ title: "a", body: FORM, labels: ["P4-Low"] }), "P2");
  assert.equal(priorityOf({ title: "a", body: "### Priority\n\n_No response_", labels: ["P3-Low"] }), "P3");
  assert.equal(priorityOf({ title: "a", body: "Priority\n\nP0", labels: ["P3-Low"] }), "P3");
  assert.equal(priorityOf({ title: "a", body: "### Priority\n\nP5", labels: [] }), "none");
  assert.equal(priorityOf({ title: "a", labels: [] }), "none");
});
