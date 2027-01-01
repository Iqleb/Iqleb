#!/usr/bin/env node
import fs from "node:fs";
import { spawnSync } from "node:child_process";
import { parseArgs } from "node:util";
import { CANONICAL, PRIORITY_LABELS, SCHEMA, inferLabels, inferPriority } from "./ci/auto-label-map.mjs";
import { priorityOf } from "./ci/issue-yield.mjs";
import { WRITE_ACCESS, accessPath } from "./ci/write-access.mjs";

const USAGE = `usage: node scripts/agent-issue.mjs <command> [options]

  file   --title <text> --criteria <text>... [--priority <P0..P4>] [--type <name>] [--paths <a,b>]
         [--body <file|->] [--parent <num>] [--found-by <text>] [--hunt <theme>] [--needs-owner]
         [--withheld] [--not-duplicate <a,b>] [--ready]
  split  --parent <num> --slices <json|file> [--not-duplicate <a,b>] [--ready]
  check  <issue> --done <a,b>
  next   [--limit <n>] [--milestone <name>]
  intake [--limit <n>] [--milestone <name>]
  ready  <issue> [--session <id>]
  claim  <issue> [--ttl <4h>] [--branch <name>] [--session <id>] [--force-expired [--head <sha>]]
  eligibility [<issue>...]
  release <issue> [--status <ready|needs-review>] [--session <id>]

Every command also takes --dry-run, --recorded <file> and --repo <owner/name>.
file searches open and closed issues twice (the title's words, the first path)
and stops with exit 3 when either search finds an issue; --not-duplicate names
the matches that were read and are a different problem. It then files the
issue with the labels scripts/ci/auto-label-map.mjs gives and links --parent
as a sub-issue. --criteria and --paths repeat; a criterion per line also works.
split files one linked sub-issue per slice ({title, criteria, paths, priority,
type, body}) with the parent's area and family labels and its milestone.
file and split set status:ready only with --ready, which the coordinator
passes after the duplicate search; without it a new issue waits for intake.
check ticks the numbered checkboxes (from 1) of the Acceptance criteria section.
next, intake, ready and claim share one eligibility rule. It refuses an epic, a
parent with open sub-issues, status:blocked or an open dependency,
status:needs-owner, a PARKED: or HOLD: comment that is not lifted,
and delivered work (every box ticked, agent:done on an issue with no box, or a
merged PR that closes it). next and ready also refuse a live claim,
status:needs-review and an open PR that names the issue. next lists the status:ready issues left, and the
status:in-progress ones whose claim ran out, by priority, then milestone, then
number. A PARKED: or HOLD: comment is lifted only by UNPARKED:. These two,
CLAIMED and RELEASED comments count only from an account with write access to
the repository; a lookup of that access that fails counts as none. eligibility prints
that verdict with its reasons as JSON for the named
issues, or for every status:ready and status:in-progress one.
intake lists the open issues with no status or only status:triage that no
open PR names: the coordinator's queue. ready checks that the issue has a
priority and at least one acceptance checkbox, sets status:ready and posts
"READY session:<id>"; it refuses an issue that is blocked, needs the owner,
is in progress or in review.
claim posts "CLAIMED session:<id> branch:<branch> expires:<ISO>" on the issue
and sets status:in-progress. It stops with exit 4 when an open PR of another
branch names the issue, when another session holds it, or when another
session's claim ran out with no release and --force-expired is not given. The
comment GitHub numbers first holds the issue: claim reads the comments again
after posting and takes its own comment back when an earlier one holds.
GitHub does not document that this second read shows every earlier comment.
A session that later sees an earlier claim of another session on its issue
stops work, runs release and reports both claims. --force-expired also needs
--head with the live commit of the old claim's branch when that branch exists.
--ttl takes minutes or hours (30m, 4h), at most 24h; a second claim by the
holder posts a new comment only when less than half of --ttl is left, also
after the issue was blocked, parked, held for the owner or split.
--session defaults to CLAUDE_CODE_SESSION_ID or CODEX_SESSION_ID, --branch to
the current branch.
release sets status:needs-review (an open PR that is no draft names the issue)
or status:ready, then posts "RELEASED session:<id> status:<status>". A held
issue becomes status:blocked instead, and status:needs-owner stays.
GitHub is reached through "gh api" only. With --dry-run every request is
printed and no call is made; a read is answered from --recorded, a JSON object
whose keys are the printed "GET <path>" lines, so a session without gh makes
the calls with its own tooling.
With --dry-run claim prints the comment to post: post it, record the comments
again and run the same command to get the label requests.
Exit 0 when done, 1 on a failed or unanswered GitHub call, 2 on a usage error,
3 when a possible duplicate stopped the filing, 4 when the issue is taken.`;

const DEFAULT_REPO = "Iqleb/Iqleb";
const MARKER = "(details withheld, see SECURITY.md)";
const WITHHELD_SENTENCE = "Recipes and measurements are in the resolver/orchestrator report.";
const NO_RESPONSE = "_No response_";
const THEMES = ["mutation", "docs-vs-binary", "fuzz", "corpus", "limits", "verifier", "audit", "resolver"];
const STOP_WORDS = new Set(["this", "that", "with", "from", "into", "when", "then", "than", "does", "should", "must", "have", "after", "before", "instead", "issue", "details", "withheld", "security.md"]);
const TITLE_PREFIX = /^\s*\[P[0-4](?:[-_][a-z0-9]+)*\]\s*/i;
const HEADING = /^(#{1,6})\s+(.*?)\s*$/;
const FENCE = /^\s*(`{3,}(?=[^`]*$)|~{3,})/;
const CHECKBOX = /^(\s*(?:[-*+]|\d+[.)])\s+\[)([ xX])\]/;
const KEYWORD_REFS = /\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?|refs)\b:?\s+((?:#\d+(?:\s*(?:,|and)\s*)?)+)/gi;
const CLAIM_LINE = /^CLAIMED session:(\S+) branch:(\S+) expires:(\S+)\s*$/;
const RELEASE_LINE = /^RELEASED session:(\S+)(?:\s|$)/;
const MINUTE_MS = 60_000;
const MAX_TTL_MS = 24 * 60 * MINUTE_MS;
const HOLD_LINE = /^[\s*_#]*(?:PARKED|HOLD)(?:\s*\([^)]*\))?\**:/;
const LIFT_LINE = /^[\s*_#]*UNPARKED(?:\s*\([^)]*\))?\**:/;
const CONTROL_LINES = [CLAIM_LINE, RELEASE_LINE, HOLD_LINE, LIFT_LINE];
const CLOSING_REFS = /\b(?:close[sd]?|fix(?:e[sd])?|resolve[sd]?)\b:?\s+((?:#\d+(?:\s*(?:,|and)\s*)?)+)/gi;
const NOT_PROSE = /<!--[\s\S]*?-->|(?<!`)(`+)(?!`).*?(?<!`)\1(?!`)/g;
const NEGATED = /(?:(?<!\bor )\b(?:(?:can)?not(?! only\b)|never|no longer)|n['’]t)\**(?:[ \t]+\w+){0,3}[ \t]+$/i;
const IN_PROGRESS = "status:in-progress";
const RANK = { P0: 0, P1: 1, P2: 2, P3: 3, P4: 4, none: 5 };

class UsageError extends Error {}
class DuplicateStop extends Error {}
class Taken extends Error {}

const labelNames = (issue) => (issue.labels ?? []).map((label) => (typeof label === "string" ? label : label.name));
const milestoneTitle = (issue) => (typeof issue.milestone === "string" ? issue.milestone : issue.milestone?.title ?? "");
const numbers = (text, name) => (text ?? "").split(/[,\s]+/).filter(Boolean).map((item) => {
  if (!/^#?[1-9]\d*$/.test(item)) throw new UsageError(`${name} takes issue numbers, got "${item}"`);
  return Number(item.replace("#", ""));
});

const gh = (args, input) => spawnSync("gh", args, { input, encoding: "utf8", stdio: [input === undefined ? "ignore" : "pipe", "pipe", "pipe"], maxBuffer: 256 * 1024 * 1024, timeout: MINUTE_MS });
const currentBranch = () => spawnSync("git", ["branch", "--show-current"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).stdout?.trim() ?? "";
const stamp = (ms) => new Date(ms).toISOString().replace(/\.\d{3}Z$/, "Z");

export function createGitHub({ dryRun = false, recorded = {}, run = gh, out = () => {}, warn = () => {} } = {}) {
  let placeholders = 0;
  return {
    dryRun,
    warn,
    writers: new Map(),
    request({ method = "GET", path, body, pages = false }) {
      const key = `${method} ${path}`;
      if (dryRun) {
        out(`REQUEST ${key}${body ? `\n${JSON.stringify(body, null, 2)}` : ""}\n`);
        if (key in recorded) return recorded[key];
        if (method === "GET") {
          out("UNANSWERED: no recorded answer\n");
          return null;
        }
        if (!path.endsWith("/issues")) return {};
        placeholders += 1;
        return { number: `<new-${placeholders}>`, id: `<id of new-${placeholders}>`, html_url: `<url of new-${placeholders}>` };
      }
      const args = ["api", "--method", method, path, ...(pages ? ["--paginate", "--jq", ".[]"] : []), ...(body ? ["--input", "-"] : [])];
      const result = run(args, body ? JSON.stringify(body) : undefined);
      if (result.error || result.status !== 0) {
        const reason = result.error ? result.error.message : (result.stderr ?? "").trim() || `exit ${result.status}`;
        throw new Error(`${key} failed: ${reason}`);
      }
      if (pages) return result.stdout.split("\n").filter((line) => line.trim() !== "").map((line) => JSON.parse(line));
      return result.stdout.trim() === "" ? {} : JSON.parse(result.stdout);
    },
  };
}

export function titleTerms(title) {
  const bare = title.replace(TITLE_PREFIX, "").toLowerCase();
  const words = bare.match(/[a-z0-9]+(?:[._-][a-z0-9]+)*/g) ?? [];
  return [...new Set(words)].filter((word) => word.length >= 4 && !STOP_WORDS.has(word)).slice(0, 5);
}

export function searchPaths(repo, title, paths) {
  const query = (terms) => `search/issues?q=${encodeURIComponent(`repo:${repo} is:issue ${terms}`)}&sort=updated&order=desc&per_page=5`;
  const terms = titleTerms(title);
  return [...(terms.length ? [query(`in:title ${terms.join(" ")}`)] : []), ...(paths.length ? [query(`in:body "${paths[0]}"`)] : [])];
}

function foundByLine(foundBy, theme) {
  if (!foundBy) return theme ? `Found by: theme ${theme}` : null;
  if (/^found while /i.test(foundBy)) return foundBy;
  if (!theme || new RegExp(`\\btheme ${theme}\\b`, "i").test(foundBy)) return `Found by: ${foundBy}`;
  const parts = foundBy.split(/;\s*/);
  const at = /^wave\b/i.test(parts[0]) ? 1 : 0;
  return `Found by: ${[...parts.slice(0, at), `theme ${theme}`, ...parts.slice(at)].join("; ")}`;
}

export function issueBody({ title, problem = "", criteria, paths = [], priority = null, parent = null, foundBy = null, hunt = null, withheld = false }) {
  const blocks = [];
  const found = foundByLine(foundBy, hunt);
  if (found) blocks.push(found);
  const summary = [problem.trim() || title.replace(TITLE_PREFIX, "").trim(), ...(withheld ? [WITHHELD_SENTENCE] : [])];
  blocks.push(`### Priority\n\n${priority ?? NO_RESPONSE}`);
  blocks.push(`### Summary and reproduction\n\n${summary.join("\n\n")}`);
  blocks.push(`### Affected paths\n\n${paths.length ? paths.map((file) => `\`${file}\``).join(", ") : NO_RESPONSE}`);
  blocks.push(`### Acceptance criteria\n\n${criteria.map((item) => `- [ ] ${item.replace(/^\s*(?:[-*+]\s+)?(?:\[[ xX]\]\s*)?/, "")}`).join("\n")}`);
  blocks.push(`### Introduced by (PR number or unknown)\n\n${NO_RESPONSE}`);
  if (parent) blocks.push(`Part of #${parent}`);
  return `${blocks.join("\n\n")}\n`;
}

export function draftIssue({ title, problem, criteria = [], paths = [], priority = null, type = null, parent = null, foundBy = null, hunt = null, needsOwner = false, withheld = false, inherited = [], ready = false }) {
  if (!title?.trim()) throw new UsageError("an issue needs a title");
  if (criteria.length === 0) throw new UsageError(`"${title}" needs at least one acceptance criterion`);
  if (hunt && !THEMES.includes(hunt)) throw new UsageError(`--hunt takes one of ${THEMES.join(", ")}`);
  const stated = [...inherited];
  if (priority) {
    const label = PRIORITY_LABELS[priority.toUpperCase()] ?? (CANONICAL.has(priority) && /^P\d-/.test(priority) ? priority : null);
    if (!label) throw new UsageError(`--priority takes P0 to P4 or a priority label, got "${priority}"`);
    stated.push(label);
  }
  if (type) {
    const label = type.startsWith("type:") ? type : `type:${type}`;
    if (!CANONICAL.has(label)) throw new UsageError(`"${type}" is no type of scripts/ci/labels-schema.json`);
    stated.push(label);
  }
  if (hunt) stated.push(hunt === "docs-vs-binary" ? "hunt:docs" : `hunt:${hunt}`);
  if (foundBy || hunt) stated.push("found-by-agent");
  const fullTitle = withheld && !title.includes(MARKER) ? `${title.trim()} ${MARKER}` : title.trim();
  if (withheld) stated.push("type:bug", "area:backend", "found-by-agent");
  const settled = inferPriority({ title: fullTitle, labels: stated });
  const body = issueBody({ title: fullTitle, problem, criteria, paths, priority: settled?.slice(0, 2) ?? null, parent, foundBy, hunt, withheld });
  if (needsOwner) stated.push("status:needs-owner");
  else if (settled && ready) stated.push("status:ready");
  return { title: fullTitle, body, labels: inferLabels({ title: fullTitle, body, labels: stated, paths }) };
}

export function liveLabels(wanted, repoLabels) {
  if (!repoLabels) return { labels: wanted, notes: ["labels on GitHub not read: add none that does not exist there"] };
  const present = new Set(repoLabels.map((label) => (typeof label === "string" ? label : label.name)));
  const labels = [];
  const notes = [];
  for (const name of wanted) {
    const earlier = Object.keys(SCHEMA.legacy).find((old) => present.has(old) && SCHEMA.legacy[old].length === 1 && SCHEMA.legacy[old][0] === name);
    if (present.has(name)) labels.push(name);
    else if (earlier) {
      labels.push(earlier);
      notes.push(`label ${name} is not on GitHub yet: used ${earlier}`);
    } else notes.push(`label ${name} is not on GitHub yet: left out`);
  }
  return { labels, notes };
}

function fencedLines(lines) {
  let open = null;
  return lines.map((line) => {
    const mark = line.match(FENCE)?.[1];
    if (open === null) {
      if (mark) open = mark;
      return Boolean(mark);
    }
    if (mark && mark[0] === open[0] && mark.length >= open.length && line.trim() === mark) open = null;
    return true;
  });
}

export function tickCriteria(body, indices) {
  const lines = body.split("\n");
  const fenced = fencedLines(lines);
  const sectioned = lines.some((line, index) => !fenced[index] && /^acceptance criteria\b/i.test(line.match(HEADING)?.[2] ?? ""));
  let level = sectioned ? 0 : -1;
  let count = 0;
  const ticked = [];
  const already = [];
  let checked = 0;
  const next = lines.map((line, index) => {
    if (fenced[index]) return line;
    const heading = line.replace(/\r$/, "").match(HEADING);
    if (heading && sectioned) {
      if (/^acceptance criteria\b/i.test(heading[2])) level = heading[1].length;
      else if (heading[1].length <= level) level = 0;
      return line;
    }
    const box = line.match(CHECKBOX);
    if (!box || level === 0) return line;
    count += 1;
    const wanted = indices.includes(count);
    if (box[2] !== " ") {
      checked += 1;
      if (wanted) already.push(count);
      return line;
    }
    if (!wanted) return line;
    checked += 1;
    ticked.push(count);
    return `${box[1]}x${line.slice(box[1].length + 1)}`;
  });
  return { body: next.join("\n"), ticked, already, missing: indices.filter((index) => index > count), checked, total: count };
}

export function namedIssues(prs) {
  const taken = new Set();
  for (const pr of prs) {
    const branch = String(pr.head?.ref ?? pr.headRefName ?? "").match(/(?:^|[/-])issue-(\d+)(?!\d)/);
    if (branch) taken.add(Number(branch[1]));
    for (const match of String(pr.title ?? "").matchAll(/#(\d+)/g)) taken.add(Number(match[1]));
    for (const match of String(pr.body ?? "").matchAll(KEYWORD_REFS)) for (const ref of match[1].matchAll(/#(\d+)/g)) taken.add(Number(ref[1]));
  }
  return taken;
}

export function parseTtl(text) {
  const match = String(text).match(/^([1-9]\d*)([mh])$/);
  const ms = match ? Number(match[1]) * (match[2] === "h" ? 60 : 1) * MINUTE_MS : NaN;
  if (!(ms <= MAX_TTL_MS)) throw new UsageError(`--ttl takes minutes or hours up to 24h, such as 30m or 4h, got "${text}"`);
  return ms;
}

export function claimState(comments, now) {
  let holder = null;
  let lost = [];
  for (const comment of [...comments].sort((a, b) => Number(a.id) - Number(b.id))) {
    const line = firstLine(comment);
    const created = Date.parse(comment.created_at ?? "") || now;
    const released = line.match(RELEASE_LINE);
    if (released && holder?.session === released[1]) {
      holder = null;
      lost = [];
    }
    const claim = line.match(CLAIM_LINE);
    const stated = claim ? Date.parse(claim[3]) : NaN;
    if (Number.isNaN(stated)) continue;
    const entry = { id: comment.id, session: claim[1], branch: claim[2], expires: Math.min(stated, created + MAX_TTL_MS) };
    if (holder && holder.session !== entry.session && holder.expires > created) lost.push(entry);
    else {
      holder = entry;
      lost = [];
    }
  }
  return { holder, lost, active: holder !== null && holder.expires > now };
}

const firstLine = (comment) => String(comment.body ?? "").split(/\r?\n/, 1)[0];

function holdLine(comments) {
  let held = null;
  for (const comment of [...comments].sort((a, b) => Number(a.id) - Number(b.id))) {
    if (HOLD_LINE.test(firstLine(comment))) held = firstLine(comment).trim();
    else if (LIFT_LINE.test(firstLine(comment))) held = null;
  }
  return held;
}

function labelBlocks(issue) {
  const labels = labelNames(issue);
  const subs = issue.sub_issues_summary;
  const reasons = [];
  const add = (found, code, detail) => found && reasons.push({ code, detail });
  add(String(issue.state ?? "open").toLowerCase() !== "open", "closed", "the issue is closed");
  add(labels.includes("type:epic"), "epic", "an epic is tracked through its children");
  add(subs && subs.total > subs.completed, "parent", `${subs?.total - subs?.completed} sub-issues are open`);
  add(labels.includes("status:blocked") || issue.issue_dependencies_summary?.blocked_by > 0, "blocked", "it waits on another issue or an outside event");
  add(labels.includes("status:needs-owner") || labels.includes("needs-owner"), "needs-owner", "only the owner can move it");
  const boxes = tickCriteria(issue.body ?? "", []);
  add(boxes.total === 0 && labels.includes("agent:done"), "delivered", "a session marked it agent:done");
  add(boxes.total > 0 && boxes.checked === boxes.total, "delivered", "every acceptance criterion is ticked");
  return reasons;
}

function closesIssue(body, number) {
  const lines = body.split(/\r?\n/);
  const fenced = fencedLines(lines);
  const prose = lines.filter((line, index) => !fenced[index]).join("\n").replace(NOT_PROSE, " ");
  return [...prose.matchAll(CLOSING_REFS)].some((match) => !NEGATED.test(prose.slice(0, match.index))
    && [...match[1].matchAll(/#(\d+)/g)].some((ref) => Number(ref[1]) === number));
}

function deliveredBy(issue, timeline) {
  if (issue.state_reason === "reopened") return null;
  return timeline.map((event) => event.source?.issue).find((pr) => pr?.pull_request?.merged_at && closesIssue(String(pr.body ?? ""), Number(issue.number))) ?? null;
}

export function eligibility(issue, { comments, prs, timeline, now }) {
  const reasons = labelBlocks(issue);
  const add = (code, detail) => reasons.some((reason) => reason.code === code) || reasons.push({ code, detail });
  const status = labelNames(issue).filter((label) => label.startsWith("status:"));
  const { holder, active } = claimState(comments, now);
  const held = holdLine(comments);
  const merged = deliveredBy(issue, timeline);
  const open = prs.find((pr) => namedIssues([pr]).has(Number(issue.number)));
  if (status.includes("status:needs-review")) add("needs-review", "a PR waits for verification");
  if (held) add("parked", held);
  if (merged) add("delivered", `merged PR #${merged.number} closes it`);
  if (active) add("claimed", `session ${holder.session} on ${holder.branch} until ${stamp(holder.expires)}`);
  else if (status.includes(IN_PROGRESS) && !holder) add("in-progress", "status:in-progress with no claim comment");
  if (open) add("open-pr", `open PR #${open.number} on ${prBranch(open)} names it`);
  return { number: Number(issue.number), title: issue.title, eligible: reasons.length === 0, reasons };
}

export function rankQueue(issues, prs = [], { milestone = null, limit = 10, statuses = ["status:ready"] } = {}) {
  const taken = namedIssues(prs);
  const rank = (issue) => RANK[priorityOf({ title: issue.title ?? "", body: issue.body ?? "", labels: labelNames(issue) })];
  const fits = (issue) => {
    const title = milestoneTitle(issue);
    return !milestone || title === milestone || title.startsWith(`${milestone} `);
  };
  return issues
    .filter((issue) => !("pull_request" in issue) && !taken.has(Number(issue.number)) && fits(issue))
    .filter((issue) => labelBlocks(issue).length === 0)
    .filter((issue) => statuses.includes(labelNames(issue).filter((label) => label.startsWith("status:")).join()))
    .sort((a, b) => rank(a) - rank(b)
      || Number(milestoneTitle(a) === "") - Number(milestoneTitle(b) === "")
      || milestoneTitle(a).localeCompare(milestoneTitle(b), "en", { numeric: true })
      || Number(a.number) - Number(b.number))
    .slice(0, limit);
}

export function renderQueue(queue) {
  if (queue.length === 0) return "no status:ready issue without an open PR or a claim\n";
  const rows = queue.map((issue) => {
    const labels = labelNames(issue);
    const priority = priorityOf({ title: issue.title ?? "", body: issue.body ?? "", labels });
    return [`#${issue.number}`, priority === "none" ? "-" : priority, labels.find((label) => label.startsWith("size:"))?.slice(5) ?? "-", milestoneTitle(issue).split(/\s+/)[0] || "-", issue.title];
  });
  return `${[["issue", "pri", "size", "milestone", "title"], ...rows].map((row) => row.join("  ")).join("\n")}\n`;
}

function needed(answer, what) {
  if (answer === null) throw new Error(`${what} is unanswered: pass --recorded with its answer`);
  return answer;
}

function mayWrite(github, repo, login) {
  if (!login) return false;
  if (!github.writers.has(login)) {
    const path = accessPath(repo, login);
    let answer;
    try {
      answer = github.request({ path });
    } catch (error) {
      github.warn(`agent-issue: ignored the control comments of ${login}: ${error.message}\n`);
      answer = {};
    }
    github.writers.set(login, WRITE_ACCESS.includes(needed(answer, `GET ${path}`).permission));
  }
  return github.writers.get(login);
}

const withoutForeignControls = (github, repo, comments) => comments.filter((comment) => !CONTROL_LINES.some((line) => line.test(firstLine(comment))) || mayWrite(github, repo, comment.user?.login));

const readComments = (github, repo, number) => withoutForeignControls(github, repo, readList(github, commentsPath(repo, number)));

function readTimeline(github, repo, number) {
  return readList(github, `repos/${repo}/issues/${number}/timeline`);
}

function liveHead(github, repo, branch) {
  const refs = readList(github, `repos/${repo}/git/matching-refs/heads/${branch}`);
  return refs.find((ref) => ref.ref === `refs/heads/${branch}`)?.object?.sha ?? null;
}

const report = (verdict) => verdict.reasons.map((reason) => `${reason.code} (${reason.detail})`).join(", ");

function findDuplicates(github, repo, draft, paths, skip) {
  const found = new Map();
  let unanswered = false;
  for (const path of searchPaths(repo, draft.title, paths)) {
    const answer = github.request({ path });
    if (answer === null) unanswered = true;
    for (const item of answer?.items ?? answer?.issues ?? (Array.isArray(answer) ? answer : [])) {
      if (!("pull_request" in item) && !skip.includes(Number(item.number))) found.set(Number(item.number), item);
    }
  }
  return { found: [...found.values()], unanswered };
}

function fileAll(github, repo, drafts, { parent = null, milestone = null, skip = [], out }) {
  const checks = drafts.map(({ draft, paths }) => findDuplicates(github, repo, draft, paths, skip));
  const matches = checks.flatMap((check, index) => check.found.map((item) => `${drafts.length > 1 ? `slice ${index + 1}: ` : ""}possible duplicate: #${item.number} [${String(item.state).toLowerCase()}] ${item.title}\n`));
  if (matches.length) {
    out(matches.join(""));
    throw new DuplicateStop("nothing filed: comment on a match instead, or name the ones that are a different problem with --not-duplicate");
  }
  if (checks.some((check) => check.unanswered)) out("duplicate search unanswered: run the printed searches before filing\n");
  const repoLabels = github.request({ path: `repos/${repo}/labels?per_page=100`, pages: true });
  const filed = [];
  for (const { draft } of drafts) {
    const { labels, notes } = liveLabels(draft.labels, repoLabels);
    try {
      const created = github.request({ method: "POST", path: `repos/${repo}/issues`, body: { title: draft.title, body: draft.body, labels, ...(milestone ? { milestone } : {}) } });
      filed.push(created.number);
      if (parent) github.request({ method: "POST", path: `repos/${repo}/issues/${parent}/sub_issues`, body: { sub_issue_id: created.id } });
      out(`${github.dryRun ? "would file" : "filed"} #${created.number} ${created.html_url ?? ""}\nlabels: ${labels.join(", ")}\n${notes.map((note) => `${note}\n`).join("")}`);
    } catch (error) {
      throw new Error(`${error.message}; ${filed.length} of ${drafts.length} filed${filed.length ? ` (${filed.map((number) => `#${number}`).join(", ")})` : ""}`);
    }
  }
}

const commentsPath = (repo, number) => `repos/${repo}/issues/${number}/comments`;
const prBranch = (pr) => pr.head?.ref ?? pr.headRefName;

function oneIssue(positionals, name) {
  if (positionals.length !== 1) throw new UsageError(`${name} takes one issue number`);
  return numbers(positionals[0], name)[0];
}

function sessionOf(values, env) {
  const session = values.session ?? env.CLAUDE_CODE_SESSION_ID ?? env.CODEX_SESSION_ID ?? "";
  if (!/^[\w.:-]+$/.test(session)) throw new UsageError("--session takes an id of letters, digits, '.', ':', '_' and '-' (default CLAUDE_CODE_SESSION_ID or CODEX_SESSION_ID)");
  return session;
}

function setStatus(github, repo, issue, status, dropped) {
  const base = `repos/${repo}/issues/${issue.number}/labels`;
  const have = labelNames(issue);
  if (status && !have.includes(status)) github.request({ method: "POST", path: base, body: { labels: [status] } });
  for (const name of have.filter((label) => label !== status && dropped.includes(label))) github.request({ method: "DELETE", path: `${base}/${encodeURIComponent(name)}` });
}

function readIssue(github, repo, number) {
  const path = `repos/${repo}/issues/${number}`;
  const issue = needed(github.request({ path }), `GET ${path}`);
  if ("pull_request" in issue) throw new UsageError(`#${number} is a pull request`);
  return { ...issue, number, open: String(issue.state).toLowerCase() === "open" };
}

function readList(github, path, joiner = "?") {
  const full = `${path}${joiner}per_page=100`;
  return needed(github.request({ path: full, pages: true }), `GET ${full}`);
}

const openPrs = (github, repo) => readList(github, `repos/${repo}/pulls?state=open`, "&");

const COMMON = { "dry-run": { type: "boolean" }, recorded: { type: "string" }, repo: { type: "string", default: DEFAULT_REPO }, help: { type: "boolean", short: "h" } };
const lines = (values) => (values ?? []).flatMap((value) => value.split("\n")).map((item) => item.trim()).filter(Boolean);
const paths = (values) => (values ?? []).flatMap((value) => value.split(/[,\n]/)).map((item) => item.trim()).filter(Boolean);

const COMMANDS = {
  file: {
    options: { title: { type: "string" }, criteria: { type: "string", multiple: true }, priority: { type: "string" }, type: { type: "string" }, paths: { type: "string", multiple: true }, body: { type: "string" }, parent: { type: "string" }, "found-by": { type: "string" }, hunt: { type: "string" }, "needs-owner": { type: "boolean" }, withheld: { type: "boolean" }, "not-duplicate": { type: "string" }, ready: { type: "boolean" } },
    run({ values }, github, out) {
      const parent = values.parent === undefined ? null : numbers(values.parent, "--parent")[0];
      const files = paths(values.paths);
      let problem = "";
      try {
        if (values.body !== undefined) problem = fs.readFileSync(values.body === "-" ? 0 : values.body, "utf8").replace(/\r\n/g, "\n");
      } catch (error) {
        throw new UsageError(error.message);
      }
      const draft = draftIssue({ title: values.title, problem, criteria: lines(values.criteria), paths: files, priority: values.priority, type: values.type, parent, foundBy: values["found-by"], hunt: values.hunt, needsOwner: values["needs-owner"], withheld: values.withheld, ready: values.ready });
      fileAll(github, values.repo, [{ draft, paths: files }], { parent, skip: [...numbers(values["not-duplicate"], "--not-duplicate"), ...(parent ? [parent] : [])], out });
    },
  },
  split: {
    options: { parent: { type: "string" }, slices: { type: "string" }, "not-duplicate": { type: "string" }, ready: { type: "boolean" } },
    run({ values }, github, out) {
      const parent = numbers(values.parent, "--parent")[0];
      if (!parent) throw new UsageError("split needs --parent <num>");
      const slices = readSlices(values.slices);
      const skip = [parent, ...numbers(values["not-duplicate"], "--not-duplicate")];
      const issue = needed(github.request({ path: `repos/${values.repo}/issues/${parent}` }), `GET repos/${values.repo}/issues/${parent}`);
      const carried = labelNames(issue).flatMap((name) => (name in SCHEMA.legacy ? SCHEMA.legacy[name] : [name]));
      const priority = inferPriority({ title: issue.title ?? "", body: issue.body ?? "", labels: carried });
      const inherited = carried.filter((name) => name.startsWith("area:") || name.startsWith("family:"));
      const drafts = slices.map((slice) => ({ paths: slice.paths ?? [], draft: draftIssue({ title: slice.title, problem: slice.body, criteria: slice.criteria, paths: slice.paths, priority: slice.priority ?? priority, type: slice.type, parent, inherited, ready: values.ready }) }));
      if (milestoneTitle(issue) && !issue.milestone.number) out(`milestone "${milestoneTitle(issue)}" has no number in the answer: set it on the new issues by hand\n`);
      fileAll(github, values.repo, drafts, { parent, milestone: issue.milestone?.number ?? null, skip, out });
    },
  },
  check: {
    options: { done: { type: "string" } },
    positionals: true,
    run({ values, positionals }, github, out) {
      const number = oneIssue(positionals, "check");
      const indices = numbers(values.done, "--done");
      if (indices.length === 0) throw new UsageError("check needs --done <a,b>");
      const path = `repos/${values.repo}/issues/${number}`;
      const issue = needed(github.request({ path }), `GET ${path}`);
      const result = tickCriteria(issue.body ?? "", indices);
      if (result.missing.length) throw new Error(`#${number} has ${result.total} criteria, no ${result.missing.join(", ")}; nothing written`);
      if (result.ticked.length) github.request({ method: "PATCH", path, body: { body: result.body } });
      out(`#${number}: ${result.ticked.length ? `${github.dryRun ? "would tick" : "ticked"} ${result.ticked.join(", ")}` : "nothing to tick"}${result.already.length ? `; already ticked ${result.already.join(", ")}` : ""}; ${result.checked} of ${result.total} checked\n`);
    },
  },
  next: {
    options: { limit: { type: "string", default: "10" }, milestone: { type: "string" } },
    run({ values }, github, out, clock) {
      if (!/^[1-9]\d*$/.test(values.limit)) throw new UsageError("--limit takes a positive number");
      const listed = (status) => readList(github, `repos/${values.repo}/issues?state=open&labels=${status}`, "&");
      const issues = [...listed("status:ready"), ...listed(IN_PROGRESS)];
      const prs = openPrs(github, values.repo);
      const ranked = rankQueue(issues, prs, { milestone: values.milestone ?? null, limit: Infinity, statuses: ["status:ready", IN_PROGRESS] });
      const now = clock.now();
      const queue = [];
      const unanswered = [];
      const read = (path) => {
        const answer = github.request({ path, pages: true });
        if (answer === null) unanswered.push(`GET ${path}`);
        return answer;
      };
      for (const issue of ranked) {
        if (queue.length + unanswered.length >= Number(values.limit)) break;
        const listing = issue.comments === 0 ? [] : read(`${commentsPath(values.repo, issue.number)}?per_page=100`);
        if (listing === null) continue;
        const comments = withoutForeignControls(github, values.repo, listing);
        const { holder, active } = claimState(comments, now);
        const claimed = labelNames(issue).includes(IN_PROGRESS);
        if (active || holdLine(comments) || (claimed && !holder)) continue;
        const timeline = read(`repos/${values.repo}/issues/${issue.number}/timeline?per_page=100`);
        if (timeline === null || !eligibility(issue, { comments, prs, timeline, now }).eligible) continue;
        queue.push({ ...issue, title: claimed ? `${issue.title} (claim of ${holder.session} on ${holder.branch} ran out ${stamp(holder.expires)})` : issue.title });
      }
      if (unanswered.length) throw new Error(`${unanswered.join(", ")} unanswered: pass --recorded with the answers`);
      out(renderQueue(queue));
    },
  },
  eligibility: {
    options: {},
    positionals: true,
    run({ values, positionals }, github, out, clock) {
      const wanted = positionals.flatMap((item) => numbers(item, "eligibility"));
      const listed = (status) => readList(github, `repos/${values.repo}/issues?state=open&labels=${status}`, "&");
      const issues = wanted.length ? wanted.map((number) => readIssue(github, values.repo, number)) : [...listed("status:ready"), ...listed(IN_PROGRESS)].filter((issue) => !("pull_request" in issue));
      const prs = openPrs(github, values.repo);
      const verdicts = issues.map((issue) => {
        const comments = issue.comments === 0 ? [] : readComments(github, values.repo, issue.number);
        const verdict = eligibility(issue, { comments, prs, timeline: readTimeline(github, values.repo, issue.number), now: clock.now() });
        const queued = labelNames(issue).includes("status:ready") || (labelNames(issue).includes(IN_PROGRESS) && claimState(comments, clock.now()).holder);
        if (!queued && verdict.reasons.length === 0) verdict.reasons.push({ code: "not-ready", detail: "no status:ready label and no claim that ran out" });
        return { ...verdict, eligible: verdict.reasons.length === 0 };
      });
      out(`${JSON.stringify(verdicts, null, 2)}\n`);
    },
  },
  intake: {
    options: { limit: { type: "string", default: "20" }, milestone: { type: "string" } },
    run({ values }, github, out) {
      if (!/^[1-9]\d*$/.test(values.limit)) throw new UsageError("--limit takes a positive number");
      const issues = readList(github, `repos/${values.repo}/issues?state=open`, "&");
      const queue = rankQueue(issues, openPrs(github, values.repo), { milestone: values.milestone ?? null, limit: Number(values.limit), statuses: ["", "status:triage"] });
      out(queue.length ? renderQueue(queue) : "no open issue waits for intake\n");
    },
  },
  ready: {
    options: { session: { type: "string" } },
    positionals: true,
    run({ values, positionals }, github, out, clock) {
      const number = oneIssue(positionals, "ready");
      const session = sessionOf(values, clock.env);
      const issue = readIssue(github, values.repo, number);
      if (!issue.open) throw new UsageError(`#${number} is closed`);
      const held = labelNames(issue).filter((label) => label.startsWith("status:") && label !== "status:triage" && label !== "status:ready");
      if (held.length) throw new UsageError(`#${number} has ${held.join(", ")}; only an issue waiting for intake is marked ready`);
      if (priorityOf({ title: issue.title ?? "", body: issue.body ?? "", labels: labelNames(issue) }) === "none") throw new UsageError(`#${number} has no priority: set one first`);
      if (tickCriteria(issue.body ?? "", []).total === 0) throw new UsageError(`#${number} has no acceptance checkbox: add the criteria first`);
      const verdict = eligibility(issue, { comments: readComments(github, values.repo, number), prs: openPrs(github, values.repo), timeline: readTimeline(github, values.repo, number), now: clock.now() });
      if (!verdict.eligible) throw new UsageError(`#${number} is not executable: ${report(verdict)}`);
      if (labelNames(issue).includes("status:ready") && !labelNames(issue).includes("status:triage")) {
        out(`#${number}: already ready\n`);
        return;
      }
      setStatus(github, values.repo, issue, "status:ready", ["status:triage"]);
      github.request({ method: "POST", path: commentsPath(values.repo, number), body: { body: `READY session:${session}` } });
      out(`#${number}: ${github.dryRun ? "would mark" : "marked"} ready\n`);
    },
  },
  claim: {
    options: { ttl: { type: "string", default: "4h" }, branch: { type: "string" }, session: { type: "string" }, "force-expired": { type: "boolean" }, head: { type: "string" } },
    positionals: true,
    run({ values, positionals }, github, out, clock) {
      const number = oneIssue(positionals, "claim");
      const ttl = parseTtl(values.ttl);
      const session = sessionOf(values, clock.env);
      const branch = values.branch ?? clock.branch();
      if (!/^\S+$/.test(branch)) throw new UsageError("claim needs --branch <name> outside a checked-out branch");
      const issue = readIssue(github, values.repo, number);
      if (!issue.open) throw new Taken(`#${number} is closed`);
      const prs = openPrs(github, values.repo);
      const pr = prs.find((open) => prBranch(open) !== branch && namedIssues([open]).has(number));
      if (pr) throw new Taken(`#${number} is named by open PR #${pr.number} on ${prBranch(pr)}`);
      const merged = deliveredBy(issue, readTimeline(github, values.repo, number));
      const blocks = [...labelBlocks(issue), ...(merged ? [{ code: "delivered", detail: `merged PR #${merged.number} closes it` }] : [])];
      const resumed = prs.some((open) => prBranch(open) === branch && namedIssues([open]).has(number));
      for (let posted = false; ; posted = true) {
        const now = clock.now();
        const comments = readComments(github, values.repo, number);
        const { holder, lost, active } = claimState(comments, now);
        const mine = holder?.session === session;
        const own = lost.filter((claim) => claim.session === session);
        if (!mine && (active || own.length)) {
          for (const claim of own) github.request({ method: "DELETE", path: `repos/${values.repo}/issues/comments/${claim.id}` });
          const verdict = active ? `#${number} is held by session ${holder.session} on ${holder.branch} until ${stamp(holder.expires)}` : `#${number} lost to session ${holder.session} on ${holder.branch}, whose claim holds until ${stamp(holder.expires)} by GitHub's comment times`;
          throw new Taken(`${verdict}${own.length ? `; ${github.dryRun ? "delete" : "deleted"} this session's later claim` : ""}`);
        }
        if (!active) {
          const ours = resumed || mine;
          const reasons = blocks.filter((reason) => reason.code !== "delivered" || !ours);
          if (!ours && labelNames(issue).includes("status:needs-review")) reasons.push({ code: "needs-review", detail: "a PR waits for verification" });
          if (!ours && !holder && labelNames(issue).includes(IN_PROGRESS)) reasons.push({ code: "in-progress", detail: "status:in-progress with no claim comment" });
          if (reasons.length) throw new Taken(`#${number} is not executable: ${report({ reasons })}`);
          const held = holdLine(comments);
          if (held) throw new Taken(`#${number} is not executable: parked (${held})`);
        }
        if (active && holder.expires - now >= ttl / 2) {
          setStatus(github, values.repo, issue, IN_PROGRESS, ["status:ready", "status:triage", "status:needs-review"]);
          out(`#${number}: held by session ${session} on ${holder.branch} until ${stamp(holder.expires)}\n`);
          return;
        }
        if (posted) throw new Error(`the claim on #${number} was posted but GitHub's comment list does not show it yet: run claim again`);
        if (holder && !mine && !values["force-expired"]) throw new Taken(`#${number}: the claim of session ${holder.session} on ${holder.branch} ran out ${stamp(holder.expires)} with no release; read that branch, then pass --force-expired`);
        const head = !posted && holder && !mine ? liveHead(github, values.repo, holder.branch) : null;
        if (head && !(/^[0-9a-f]{7,40}$/.test(values.head ?? "") && head.startsWith(values.head))) throw new Taken(`#${number}: ${holder.branch} is at ${head}; read that commit, then pass --force-expired --head ${head}`);
        github.request({ method: "POST", path: commentsPath(values.repo, number), body: { body: `CLAIMED session:${session} branch:${branch} expires:${stamp(now + ttl)}` } });
        if (github.dryRun) {
          out(`#${number}: post the comment, record the comments again and run claim again for the label requests\n`);
          return;
        }
      }
    },
  },
  release: {
    options: { status: { type: "string" }, session: { type: "string" } },
    positionals: true,
    run({ values, positionals }, github, out, clock) {
      const number = oneIssue(positionals, "release");
      if (values.status !== undefined && !["ready", "needs-review"].includes(values.status)) throw new UsageError("--status takes ready or needs-review");
      const session = sessionOf(values, clock.env);
      const issue = readIssue(github, values.repo, number);
      const comments = readComments(github, values.repo, number);
      const { holder, active } = claimState(comments, clock.now());
      if (holder?.session !== session) {
        if (active) throw new Taken(`#${number} is held by session ${holder.session} on ${holder.branch} until ${stamp(holder.expires)}`);
        out(`#${number}: session ${session} holds no claim; nothing released\n`);
        return;
      }
      let status = !issue.open ? "closed" : values.status ?? (openPrs(github, values.repo).some((pr) => pr.draft !== true && namedIssues([pr]).has(number)) ? "needs-review" : "ready");
      if (status === "ready" && labelBlocks(issue).some((reason) => reason.code === "needs-owner")) status = "needs-owner";
      else if (status === "ready" && (holdLine(comments) || labelNames(issue).includes("status:blocked"))) status = "blocked";
      setStatus(github, values.repo, issue, issue.open ? `status:${status}` : null, [IN_PROGRESS, "status:ready", "status:triage", "status:needs-review"]);
      github.request({ method: "POST", path: commentsPath(values.repo, number), body: { body: `RELEASED session:${session} status:${status}` } });
      out(`#${number}: ${github.dryRun ? "would release" : "released"} as ${status}\n`);
    },
  },
};

export function readSlices(input) {
  if (!input?.trim()) throw new UsageError("split needs --slices <json|file>");
  let slices;
  try {
    slices = JSON.parse(/^\s*[[{]/.test(input) ? input : fs.readFileSync(input, "utf8"));
  } catch (error) {
    throw new UsageError(`--slices is neither JSON nor a readable JSON file: ${error.message}`);
  }
  if (!Array.isArray(slices) || slices.length === 0) throw new UsageError("--slices needs a JSON array with at least one slice");
  for (const slice of slices) {
    const listed = (value) => value === undefined || (Array.isArray(value) && value.every((item) => typeof item === "string"));
    if (typeof slice?.title !== "string" || !Array.isArray(slice.criteria) || !listed(slice.criteria) || !listed(slice.paths)) throw new UsageError("each slice needs a title and a criteria array of strings; paths is an array of strings");
  }
  return slices;
}

export function main(argv, { out = (text) => process.stdout.write(text), err = (text) => process.stderr.write(text), run = gh, env = process.env, now = Date.now, branch = currentBranch } = {}) {
  const [name, ...rest] = argv;
  if (name === undefined || name === "--help" || name === "-h") {
    out(`${USAGE}\n`);
    return name === undefined ? 2 : 0;
  }
  try {
    const command = COMMANDS[name];
    if (!command) throw new UsageError(`unknown command "${name}"`);
    let parsed;
    try {
      parsed = parseArgs({ args: rest, options: { ...COMMON, ...command.options }, allowPositionals: command.positionals === true });
    } catch (error) {
      throw new UsageError(error.message);
    }
    if (parsed.values.help) {
      out(`${USAGE}\n`);
      return 0;
    }
    if (!/^[\w.-]+\/[\w.-]+$/.test(parsed.values.repo)) throw new UsageError("--repo takes owner/name");
    if (parsed.values.recorded !== undefined && !parsed.values["dry-run"]) throw new UsageError("--recorded answers the reads of --dry-run");
    let recorded = {};
    try {
      if (parsed.values.recorded !== undefined) recorded = JSON.parse(fs.readFileSync(parsed.values.recorded, "utf8"));
    } catch (error) {
      throw new UsageError(`--recorded: ${error.message}`);
    }
    command.run(parsed, createGitHub({ dryRun: parsed.values["dry-run"] === true, recorded, run, out, warn: err }), out, { env, now, branch });
    if (parsed.values["dry-run"]) out("dry run: no call made\n");
    return 0;
  } catch (error) {
    if (error instanceof UsageError) {
      err(`agent-issue: ${error.message}\n${USAGE}\n`);
      return 2;
    }
    err(`agent-issue: ${error.message}\n`);
    return error instanceof DuplicateStop ? 3 : error instanceof Taken ? 4 : 1;
  }
}

if (process.argv[1] && fs.realpathSync(process.argv[1]) === import.meta.filename) process.exitCode = main(process.argv.slice(2));
