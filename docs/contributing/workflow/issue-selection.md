# Choosing and scoping issues

Part of [Contributor workflow](../workflow.md). This page covers how an issue is found, filed, claimed and handed off, when it is ready for work, and how issue forms and labels are used.

## Choose and scope an issue

Before starting, read the issue and its comments, and check open issues and
PRs for overlapping work. Any GitHub client satisfies this: a session without
`gh`, such as a remote agent session, uses its own GitHub tooling instead.
With the authenticated `gh` CLI:

```sh
gh issue list --state open
gh issue view <num> --comments
gh pr list --state open
```

### Before filing an issue

Run two searches across open and closed issues: one for the exact error or
refusal text, one for the main file path. Comment on a match instead of filing,
so that an old task ID or completed work does not become a duplicate. Close a
duplicate with the `duplicate` reason pointing at the original issue, never as
completed.

An issue should describe the problem, scope, acceptance criteria, verification,
owned files, and blockers or dependencies. Keep large epics as tracking issues
and implement their independently reviewable slices in linked issues.

Preserve legacy task IDs as searchable historical aliases where they already
exist; use the GitHub issue number for new work.

### Commands for issues

[`scripts/agent-issue.mjs`](../../../scripts/agent-issue.mjs) does each of these
steps in one command ([gates](../../ci/gates/pr-and-script-gates.md#agent-issue-cli) has the rules):

```sh
node scripts/agent-issue.mjs next --milestone M1
node scripts/agent-issue.mjs intake
node scripts/agent-issue.mjs ready <num>
node scripts/agent-issue.mjs file --title "<title>" --priority P2 --paths <a,b> --criteria "<one>" --criteria "<two>"
node scripts/agent-issue.mjs split --parent <num> --slices <json|file>
node scripts/agent-issue.mjs check <num> --done 1,3
node scripts/agent-issue.mjs claim <num>
node scripts/agent-issue.mjs eligibility [<num>...]
node scripts/agent-issue.mjs release <num>
```

| Command | What it does |
| --- | --- |
| `next` | Lists the [executable](#ready-means-executable) `status:ready` issues, and the `status:in-progress` ones whose claim ran out |
| `intake` | Lists the issues that [wait for triage](#from-a-report-to-ready-work) |
| `ready` | [Marks an issue as ready work](#from-a-report-to-ready-work) |
| `file` | Searches for duplicates, then files one issue |
| `split` | Files one linked sub-issue per slice of a large issue |
| `check` | Ticks acceptance checkboxes by number, counted from 1, after a `Refs #<num>` PR merged |
| `claim`, `release` | [Take an issue for a session and give it back](#claim-and-release) |
| `eligibility` | Prints whether an issue is executable, and the reasons, as JSON |

Exit 0 means done, 1 a failed or unanswered GitHub call, a
criterion number that `check` does not find, or a posted claim that GitHub does
not show yet, 2 a usage error or an issue that
`ready` refuses, 3 a possible duplicate and 4 an issue that is taken or cannot be
claimed.

`file` runs two searches, one for words of the title and one for the first path
of `--paths`, and stops with exit 3 on a match. After reading the matches,
`--not-duplicate <a,b>` names the ones that are a different problem.
`file` then writes:

- the criteria as `- [ ]` lines;
- the [found-by line](branching-and-implementation.md#found-by-line-and-hunt-labels)
  for `--found-by` and `--hunt`;
- the labels of [`auto-label-map`](#labels);
- the link to `--parent`, as a sub-issue.

A session without `gh` adds `--dry-run`: the command prints each GitHub request
and makes no call, and the session carries the requests out with its own tooling.

### Who marks an issue ready

Only a coordinator marks an issue ready, by the
[routine for new reports](#from-a-report-to-ready-work). `file` and `split` leave
a new issue for intake; the coordinator passes `--ready` when it files the
issue itself after the duplicate search.

A builder session takes work only from `next`, so only from issues the
coordinator marked ready. `claim` does not check the label, so this is a
convention.

### Claim and release

`claim` marks the issue as taken by this session: it posts the comment
`CLAIMED session:<id> branch:<branch> expires:<time>` and sets
`status:in-progress`. It exits 4 and writes no label when an open PR of
another branch names the issue, when another session holds it, or when the issue
is not [executable](#ready-means-executable). A session that renews its own
live claim is not refused for the last reason, unless the issue is closed.

A claim lasts four hours unless `--ttl` says otherwise, 24 hours at most, and
then stops holding by itself; a session that works longer runs `claim` again.

A claim of another session that ran out with no release names a branch that may
hold pushed work, so `claim` exits 4 there too. Read that branch's head, then pass
`--force-expired --head <sha>`; `--head` is needed while the branch exists.

Work on an open PR stays on that PR's branch: never retarget another session's PR.

`release` ends the claim and sets the next status:

| State of the issue | Status after `release` |
| --- | --- |
| The issue is closed | none is added; the working labels are removed |
| An open PR that is not a draft names it, so the PR is ready for review | `status:needs-review` |
| No such PR, and the issue has `status:needs-owner` | stays `status:needs-owner` |
| No such PR, and the issue is held or has `status:blocked` | `status:blocked` |
| No such PR otherwise, such as paused work | `status:ready` |

`--status <ready|needs-review>` states the result of the PR check for an open issue instead.
`release` never removes `status:needs-owner` or `status:blocked`: with such a PR,
`status:needs-review` is added beside them.

A local session gets `claim` from `agent-worktree.mjs start` and `release` from
`agent-worktree.mjs finish`.

A hosted session has no worktree. On its assigned branch it runs
`node scripts/agent-issue.mjs claim <num>` before its first edit and
`release <num>` when the PR is ready:

- It adds `--session <id>` when neither `CLAUDE_CODE_SESSION_ID` nor
  `CODEX_SESSION_ID` is set.
- It adds `--dry-run` when it has no `gh`. It posts the printed comment with its
  own tooling, reads the comments again, and runs the same command with them in
  `--recorded` to get the label requests or the notice that an earlier claim holds.
  `--recorded` takes a [JSON file](../../ci/gates/pr-and-script-gates.md#github-calls-and-the-dry-run)
  with the answer to each printed `GET` request.

The claim rests on the order of the claim comments, and GitHub does not
document that the read after the post shows an earlier comment. A session
that sees an earlier claim of another session on its issue after it started
work stops, runs `release <num>` and reports both claims on the issue
([gates](../../ci/gates/pr-and-script-gates.md#agent-issue-cli)).

### From claim to handoff

A claim covers one issue. Two successful claims can still touch the same
file. Follow the [shared-file rules](../../architecture/concurrency-and-hot-files.md#coordination-rules)
and post a separate comment after claiming. Keep the script's claim line
intact. Use the branch and session to distinguish agents sharing a login.

```text
Working on <branch> as <session>. I own <paths and sections>, including
<new test names and generated outputs>. Waiting for <issue or PR, or none>.
I will check <acceptance criterion> with <command and expected result>.
```

Update the issue when scope changes, a dependency appears or work passes
to another session. Keep [withheld details](../withheld-issues.md) private.

| State | What to do |
| --- | --- |
| Blocked | Link both issues and any open PRs. Name the contested edit, who goes first, what will unblock it and what can proceed independently. Record the [prerequisite](#ready-means-executable) before releasing a blocked issue so the next session sees it in eligibility. |
| Paused | Before release, record the pushed branch and commit, completed criteria, remaining work and last check result. Say if work exists only locally. An expired claim gives no permission to overwrite a branch. |
| In review | Link the PR on the issue and release the claim. In a PR comment name the tested commit, commands, results and any checks skipped with reasons. Update that comment after fixes. Keep the PR body in the [required format](verification-and-delivery.md#pr-body). |

### Ready means executable

`status:ready` means a session can start the work now and finish it. An issue is
not executable when it:

- is closed;
- is an epic or has open sub-issues;
- is blocked or waits for the owner;
- is held by a [`PARKED:` or `HOLD:` comment](#holds-and-lifts);
- is held by another session's claim;
- waits for a PR's verification, or is named by an open PR;
- has `status:in-progress` with no claim comment;
- is already delivered.

The branch of an open PR that names the issue can be claimed again for fixes.

`next`, `ready` and `claim` apply this one rule, and `agent-issue.mjs eligibility`
prints its verdict and reasons as JSON
([gates](../../ci/gates/pr-and-script-gates.md#agent-issue-cli)). `intake` reads no
comments or timelines, so it applies only the part that the labels, the
sub-issues, the issue dependencies, the body and the open PRs give.

#### Holds and lifts

A comment whose first line starts `PARKED:` or `HOLD:` holds the issue, whatever
its labels say, until a later comment starts `UNPARKED:`. The owner lifts a
`HOLD:`; whoever confirms the unblock condition lifts a `PARKED:`, and removes
`status:blocked` by hand before `ready`.

A hold, a lift, a claim, a release or a `DECISION:` counts only from an account
that can write to the repository. `agent-issue.mjs` checks the first four; check
the author of a `DECISION:` yourself ([rule](../../../AGENTS.md#before-editing)).

#### Prerequisites and partly blocked work

Record a prerequisite as an issue dependency or `status:blocked`; eligibility
does not read the issue body for one.

Park only the unresolved part. When one check needs another platform or a
person, `split` the issue into two slices, that check and the rest, and park
the first. The parent has open sub-issues, so `next` and a new `claim` leave
it out; the slice with the rest is the one to mark ready. A session that
already holds the parent claims that slice, or finishes on the parent, whose
claim it can renew, and leaves the slice without `status:ready`.

Run a platform-only check in a native hosted job once one exists.

#### Defaults and order

When a question has a documented default, apply it and record it on the issue.

Complete active PRs and P0 and P1 product issues before starting an optional
hunt or audit.

### Issue forms

The forms in `.github/ISSUE_TEMPLATE/` are for people who use Iqleb. The
rule for every change to them: ask people only what they know. Priority,
paths, acceptance criteria, labels and splitting are maintainer work, done after
the report arrives. When simplicity for the reporter and convenience for
maintainers conflict, the reporter wins.

"New issue" shows a visitor these three forms and a link to the security policy,
which GitHub adds by itself in a public repository with a `SECURITY.md`:

| Form | Choice a visitor sees | Labels it sets |
| --- | --- | --- |
| `00-bug-report.yml` | Something went wrong | `type:bug`, `status:triage` |
| `01-idea.yml` | Suggest a format or an idea | `type:feature`, `status:triage` |
| `02-question.yml` | Ask a question | `status:triage` |

Maintainers and agents file with [`agent-issue.mjs file`](#commands-for-issues),
which writes the priority, paths and acceptance criteria under fixed headings and
needs no form. In the browser, GitHub also shows people with write access a "Blank issue".

#### From a report to ready work

1. `node scripts/agent-issue.mjs intake --limit 1000` lists what waits for triage.
   New reports have no priority yet, so they come last.
2. Read the report and search for duplicates. Close a duplicate with a link to the
   first issue. If it holds a private file or describes a vulnerability, remove that
   text and its edit history first and follow [withheld issues](../withheld-issues.md).
   An uploaded file stays reachable after that: ask GitHub Support to remove it.
3. Answer in the language of the report if you can. Answer a question and close it.
   Close an idea outside the [product boundaries](../../architecture/product-boundaries.md)
   with the reason.
4. Ask only for what is missing to repeat the problem, in one comment, in plain words.
5. Add a priority label. Add an `### Acceptance criteria` heading with `- [ ]` lines
   below the report, and leave the reporter's own words as they are.
6. `node scripts/agent-issue.mjs ready <num>` marks it as ready work and removes
   `status:triage`. It refuses an issue without a priority or criteria. When the work
   needs more than one pull request, `split` it instead and mark the parts ready.

#### Rules for issues and forms

An issue filed through the API, `gh` or an agent's GitHub tools has a priority,
the paths, and acceptance criteria as `- [ ]` lines. A class issue also gets the
other labels of its first site's issue, added by hand.

[`issue-yield`](../../ci/gates/pr-and-script-gates.md#issue-yield) and
`agent-issue.mjs next` read the priority from the `[Pn]` title prefix, else the
answer under a `### Priority` heading, else a priority label. A title
prefix overrides the others, so leave it out or make it match.

Each form starts with a text that welcomes any language, warns against private
files and links to private security reports. It has at most seven fields and
requires only the first. A choice between answers ends with "I don't know".

`config.yml` turns blank issues off for visitors and has no contact link, so a
visitor sees four choices. The check allows one link to `SECURITY.md`, for the
case that GitHub does not show its own.

#### Checking the forms

After editing a form, run the check. The `node-script-tests` gate also runs it on
the repository's files, through `scripts/ci/issue-forms-check.test.mjs` (in the
[node-script list](../../ci/gates.md#node-script-tests--testing-the-scripts-nothing-else-exercises)):

```sh
node scripts/ci/issue-forms-check.mjs
```

It prints each form's field count and labels and exits 1 on a problem. Any
other entry in the directory is a problem too, so a fourth form needs a
change to the check.

A label a form names must be one of the labels of
[`scripts/ci/labels-schema.json`](../../../scripts/ci/labels-schema.json)
([Labels](#labels)); any other name, a name in the schema's `legacy` map
included, is a problem. The check makes no network call, so
it does not know which labels GitHub has: a PR that changes a form's labels
looks each one up.

#### The YAML the check accepts

The check reads `config.yml` and the three forms as a strict subset of YAML,
chosen so that every YAML reader gives the files the same meaning. It is an
allow-list: a line that is none of the shapes below is a problem.

| Line, after 0, 2, 4, 6 or 8 spaces | Meaning |
| --- | --- |
| `key: "string"`, `key: true`, `key: false` | an entry of a mapping |
| `key:` | opens a block; its lines sit exactly two spaces deeper |
| `- "string"` | an item of a list |
| `- key: "string"`, `- key: true`, `- key: false` | a list item that is a mapping; its other keys sit two spaces deeper |
| no character, or spaces only | ignored |

- A key is one of `about`, `attributes`, `blank_issues_enabled`, `body`,
  `contact_links`, `description`, `id`, `label`, `labels`, `name`,
  `options`, `placeholder`, `required`, `title`, `type`, `url`,
  `validations`, `value`. A form that needs another key adds it to `KEYS`
  in the check; a word YAML reads as a boolean or null (`on`, `yes`, `null`
  and the like) must never be added.
- A string holds printable ASCII (space to `~`), letters, marks, digits,
  punctuation and symbols of any language, and the escapes `\"`, `\\` and `\n`.
  A no-break space or a control, format or direction-changing character is a problem.
  Field types, ids and labels are strings too: `type: "input"`.
- Nothing comes before the indentation or after the value: no tab, comment,
  trailing space, anchor, alias, tag, block scalar (`|`, `>`), one-line list
  or mapping (`[]`, `{}`), `---`, `...`, directive, `? ` key or byte order
  mark.
- The first line is a key with no indentation, no key is repeated in its
  block, and a `key:` line is followed by its block.
- Line ends are all LF or all CRLF (a Windows checkout with
  `core.autocrlf` holds the files as CRLF); a mix or a lone carriage return
  is a problem.

The test `every malformed variant of every form is a problem` applies each
entry of a table of malformed shapes to each of the four files and expects
a problem every time:

```sh
node --test --test-name-pattern="every malformed variant" scripts/ci/issue-forms-check.test.mjs
```

### Before implementing

Read the root and relevant nested `AGENTS.md`,
[product boundaries](../../architecture/product-boundaries.md), and
[hot-file coordination rules](../../architecture/concurrency-and-hot-files.md).

Start with a plan; ambiguous, risky, architectural, or multi-file work needs
one before implementation, written yourself or delegated as `AGENTS.md`
describes. Record newly discovered adjacent work in a separate issue rather
than silently absorbing it into the current change.

Resolver sessions and their task prompts follow the [resolver brief](../resolver-brief.md).

#### When to delegate

`AGENTS.md` delegates only work that saves more than a subagent's cold start.
A subagent begins with its base prompt alone and re-reads what its parent
already knows. In 29 runs measured up to 2026-10-04, a delegated plan took a
median of 57 tool calls and about 16 minutes while the parent waited, and 28 of
them re-read `AGENTS.md` or process documents the parent already had.

Delegation still pays for broad reads the parent would not otherwise make, and
`reviewer` depends on not sharing the parent's assumptions.

### Labels

[`scripts/ci/labels-schema.json`](../../../scripts/ci/labels-schema.json) is the
list of the repository's labels: 64 labels in nine groups, each with a
color and a description.

| Group | Labels | Rule |
| --- | --- | --- |
| Priority | `P0-Critical`, `P1-High`, `P2-Medium`, `P3-Low` | At most one. A `[Pn]` title prefix decides before the label; a title `[P4]` carries `P3-Low`. |
| Type | `type:bug`, `type:feature`, `type:enhancement`, `type:refactor`, `type:docs`, `type:research`, `type:tech-debt`, `type:chore`, `type:epic` | At most one. `type:chore` is routine upkeep with no behavior change, such as a dependency bump or a manual test pass. A [defect class](branching-and-implementation.md#defect-classes) has no type of its own. |
| Area | `area:frontend`, `area:backend`, `area:cli`, `area:desktop-shell`, `area:infra`, `area:ai-agents`, `area:workflows`, `area:devops`, `area:security`, `area:dependencies` | Where the change lands; several are allowed. |
| Format family | `family:tabular`, `family:images`, `family:documents`, `family:audio`, `family:video`, `family:captions`, `family:archives`, `family:fonts`, `family:decks`, `family:contacts-cal`, `family:geodata`, `family:models` | The formats the issue is about. |
| Status | `status:triage`, `status:ready`, `status:in-progress`, `status:needs-review`, `status:blocked`, `status:needs-owner` | `status:triage` means no priority yet and is dropped when one is set or another `status:*` label is given. |
| Size | `size:XS`, `size:S`, `size:M`, `size:L`, `size:XL` | Advisory, for splitting and counting. No size stops a session from taking an issue, `size:L` and `size:XL` included. |
| Qualifier | `found-by-agent`, `agent:autonomous-ok`, `agent:done`, `security:withheld`, `release-blocker`, `regression`, `tier:beta` | `regression` goes on a defect issue once it is traced to the merged PR that introduced it. |
| OS | `os:windows`, `os:linux`, `os:macos` | For an issue that one platform has and the others do not. There is no label for "every platform". |
| Hunt | the eight `hunt:*` labels of [Found-by line and hunt labels](branching-and-implementation.md#found-by-line-and-hunt-labels) | |

#### Labels from a title, a body and paths

`node scripts/ci/auto-label-map.mjs --title <title> [--body <file>] [--labels <a,b>] [--paths <a,b>]`
prints the labels a title, a body, the existing labels and file paths give. It
states no priority that nobody stated. An issue gets `status:triage` when it has
none of these:

- a `[Pn]` title prefix;
- a priority label;
- a `### Priority` answer;
- the `release-blocker` label;
- a title that says "main is red" or "red main";
- another `status:*` label.

#### The regression label

Label a defect issue `regression` when it is traced to the merged PR that
introduced it, at filing or later. Name that PR in the body under the
`### Introduced by (PR number or unknown)` heading that `agent-issue.mjs file`
writes, from which `auto-label-map` gives the label.

The label's count per 100 merged PRs is the third number of
`node scripts/ci/throughput-numbers.mjs regressions`
([gates](../../ci/gates/pr-and-script-gates.md#throughput-numbers)), so a missed
label reads as a defect that never happened.

#### Names that are not in the schema

GitHub has every label of the schema and none of the earlier names in its
`legacy` map. A session adds only labels of the schema, never a name from that
map, because GitHub creates any label that an issue is given.
