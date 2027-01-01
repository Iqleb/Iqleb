# PR body, script and quality gates

Part of [CI pipeline gates](../gates.md). This page covers `pr-body-check`, the review packet, the withheld hooks, `resolver-selfcheck`, `issue-yield`, the label schema, the throughput numbers, `agent-issue`, the mutant time limit, `staged-guard`, `node-script-tests`, the README matrix check, fuzzing and the cost of the sweep operators.

Most of these scripts have a test file in the [node-script list](../gates.md#node-script-tests--testing-the-scripts-nothing-else-exercises). Each section names its own.

## PR body check

[`scripts/ci/pr-body-check.mjs`](../../../scripts/ci/pr-body-check.mjs) checks a published PR body offline. It is a convention, not a CI job: the resolver runs it before the PR leaves draft, and the maintainer runs it at merge time.

```sh
node scripts/ci/pr-body-check.mjs --body <file|-> --head <sha> [--base <sha>] [--files <file|->] [--rust] [--runs] [--readers] [--pending] [--root <dir>]
```

| Option | Meaning |
| --- | --- |
| `--body` | The PR body. `--body` and `--files` cannot both be `-` |
| `--head` | The PR's `head.sha` taken from GitHub, 12 to 40 hex digits |
| `--base` | Optional; the base that the Evidence `Base:` is compared with, 12 to 40 hex digits |
| `--files` | The changed paths, one per line (`git diff --name-only origin/main...HEAD`). It derives the next three options, and for a [contract body](#current-contract) the evidence that the paths need |
| `--rust` | The diff touches Rust code. Derived when any path ends in `.rs` |
| `--runs` | Every kind of [run evidence](#run-evidence) is required in an older body; in a contract body only the run lines that are present are checked. Derived when a path is under `core/src` or `iqleb-image/src` |
| `--readers` | The diff touches a reader. Derived when a path is under `core/src/read` or `iqleb-image/src`; pass it for such a diff when `--files` is not given |
| `--pending` | The Evidence block and the sweep results are still to come: the Evidence block is not checked, and a sweep entry may have the verdict `not run` |
| `--root` | The work tree at the PR head (default `.`) |

A flag given on the command line is never turned off by `--files`. A body with a `MOVE PROOF: IDENTICAL` line derives none of `--rust`, `--runs` and `--readers`, because a pure move adds no branch for a mutation table, a run or a sibling search to cover.

| Exit | Meaning |
| ---: | --- |
| 0 | No defect; prints `pr-body-check: ok` |
| 1 | At least one defect; prints one line per defect on standard error |
| 2 | Usage error, or a `--root` that is not a git work tree when a [Where else](#where-else-claims) check needs one |

### Contract bodies and older bodies

A body with a `## Behavior and scope`, `## Falsifying scenario` or `## Risks and coverage gaps` heading is a contract body and follows the [current contract](#current-contract). Any other body follows the older rules. The tables below say which rules apply to one kind only.

### Defects

These are defects in every body. With `--pending` the first five, which judge the Evidence block and the preflight summary, are not checked:

- The Evidence `Head:` is missing or is not the PR head.
- `Tree:` or `Base:` is missing or is not 40 hex digits.
- `Base:` is not `--base` and is not [tolerated](#evidence-base-tolerance).
- There is no preflight summary: neither a `=== preflight summary` line nor a line that starts with `HEAD <sha>`.
- The summary has no `HEAD` line, a `HEAD` that is not the PR head, or a `FAIL` step.
- The body says `PREFLIGHT ON THE FINAL HEAD: NO`.
- A table row has a `compile-error` verdict that does not say `removed` or `invalid`.
- A `Left undone` section is empty, or is not `none` and names no issue number.
- A closing keyword stands beside a `Left undone` other than `none`.
- A [closing reference](#closing-references) is not on a line that starts with `Closes`, `Fixes` or `Resolves #N`.
- A line outside code fences and the `Left undone` section mentions a criterion and has no `#N`, and says that the criterion is `unmet`, `not met`, `re-scoped`, `deferred` or `out of scope`, or names a `separate issue`, an `orchestrator decision`, an `orchestrator rule` or a `decision rule`.

With `--rust`, and for a contract body also on a [high-risk path](#risk) in any language, the body needs a sweep:

- a `mutation-sweep-v1` block that parses and holds an entry with a `killed`, `survived` or `timeout` verdict; or
- a line `Mutation sweep: not applicable - <reason of at least 20 characters>`.

With `--pending` an entry with the verdict `not run` is enough. A `timeout` entry meets this requirement but is itself a defect of [sweep block claims](#sweep-block-claims) until a `Removed mutants:` line lists it. A retyped table or a prose sweep line does not count. A block that does not parse gets only the not-a-JSON-array defect of [sweep block claims](#sweep-block-claims).

These are defects only in an older body:

| Condition | Defect |
| --- | --- |
| Always | No non-empty `Not exercised` section |
| `Closes`, `Fixes` or `Resolves #N` | No `## Left undone` section |
| `--rust` | No `## Tests changed` section |
| `--rust` or `--readers` | No non-empty `## Where else` section |

### Evidence labels

The three Evidence shas accept the labels `Head`, `Head sha`, `Base`, `Base sha`, `Tree` and `Tree sha`, each with an optional parenthetical such as `Base sha (origin/main head)`. The line may be a list item or a plain line, bold or not, with the sha plain or in backticks: ``- Head sha: `<sha>` ``, `Head: <sha>`, `**Head sha:** <sha>`. Surrounding backticks and `*` are stripped before the 40-hex check.

### Evidence Base tolerance

An Evidence `Base:` other than `--base` is judged by the [rule for a tolerated Evidence Base](../solo-maintainer-policy.md#a-tolerated-evidence-base) that `merge-check --pr-body` applies, with local `git` in `--root` (default `.`). It is tolerated when the PR head descends from it and one of these holds:

- `git diff --name-only <evidence base>..<base>` shares no path with the PR's paths (`--files`, else `git diff --name-only <base>...<head>`);
- the body has exactly one well-formed `- Base lag:` line with 0 overlapping files or `merge-check passed: yes`.

A tolerated line is printed as `Evidence Base <a> is not <b>: tolerated (<reason>)` on standard error and does not change the exit code. Any other is the defect `Evidence Base <a> is not <b>: not tolerated (<reason>)`, whose reason names the overlapping paths, the missing ancestry, or an Evidence Base that is not a commit there. Both lines start with `Evidence Base `, the form in which `merge-check` recognizes them before it applies the rule again itself.

### Run evidence

With `--rust` or `--runs`, the check reads the lines of the three run kinds `differential`, `mutation sweep` and `corpus replay` (rule 13 of the [resolver brief](../../contributing/resolver-brief.md#rule-13-run-the-evidence-on-the-final-code-head)):

| Line | Rule |
| --- | --- |
| `Run on (<kind>): <sha>` | 8 to 40 hex digits (`--head` needs at least 12). It may be a list item, bold or in backticks, like the Evidence shas |
| `Files since (<kind>): none` or `Files since (<kind>): <n> files, <reason>` | Needed when the `Run on` sha is not a prefix of `--head`. Free text may follow `none`, as in `none; merged origin/main changed other code only`. Without the line the defect is `stale <kind> evidence: run on <sha>, head is <head>` |
| `Digest (corpus replay): <hex of 16 or more digits>` | Needed with a corpus replay |

In an older body `--runs` also requires, for every kind, a `Run on` line or a `<Kind>: not applicable` line, so a body without any is a defect. A body whose only `Run on:` line has no `(<kind>)` gets the single defect `Run on line has no (differential|mutation sweep|corpus replay) kind`. Without `--runs`, a missing `Run on` line is no defect, so pass `--runs`, or `--files`, which derives it.

The check verifies that the head is stated, not that the run is correct.

### Closing references

GitHub closes an issue for `close`, `closes`, `closed`, `fix`, `fixes`, `fixed`, `resolve`, `resolves` or `resolved`, in any case and with an optional colon, followed by whitespace and `#N`, anywhere in the body outside code spans and fences. `closingRefs` in `scripts/ci/pr-body-parse.mjs` finds each of them:

- It skips inline code spans and `~~~` and backtick fences. A fence ends only at a line that holds nothing but a run of its own character at least as long as its opening run. A backtick run followed by another backtick on its line opens none.
- It does not read `owner/repo#N` and URL forms.

A line whose raw text starts with `Closes`, `Fixes` or `Resolves #N`, after any `>`, `*`, `-` or spaces, is a keyword line, and the `Left undone` rules above apply to it. A code span before the keyword, as in ``- `a.mjs` fixes #N``, makes the line prose.

Any other reference, in prose or after `Refs` on the same line (`Refs #M, fixes #N`), is the defect `prose would close #N on merge: reword it or write Closes #N on its own line`. GitHub would close that issue although the check reads the PR as leaving it open. This includes wording such as `Close #N and #M when ...` and `this does not close #N`.

### Tool attribution

In the author-written part of the body, a line is refused with `line <n> carries tool attribution or a session link in the author-written text ...` when it holds a hosted coding-session URL or matches the `.githooks/commit-msg` pattern, which is, case-insensitive and after any leading non-alphanumerics:

- `Co-authored-by:` naming claude, codex, copilot, chatgpt, gemini, anthropic or openai;
- `Claude-Session:`;
- `Generated with` or `Generated by` claude or codex.

The footer that the hosting platform appends is not author text. It is the last non-blank line of the body, in one of two forms:

- one italic line that holds a Markdown link, on the line directly after a `---` rule. A bare session-URL line just before the rule, with or without blank lines between, belongs to the footer too;
- a bare session-URL line, with or without that rule.

Repeated footer blocks at the end are all removed, each with its bare URL line, because the platform appends a new footer on every body edit through the API. A session URL or attribution anywhere else in the author part is still refused, and a footer that is not the last block, or a rule followed by other text, hides nothing. The check lives in [`scripts/ci/pr-body-attribution.mjs`](../../../scripts/ci/pr-body-attribution.mjs).

### Where else claims

A present `## Where else` section is checked against the tree under `--root`, outside code fences (rule 18 of the [resolver brief](../../contributing/resolver-brief.md#rule-18-every-name-in-a-doc-or-where-else-exists)). Only a token in backticks is checked:

| Token | Rule | Defect |
| --- | --- | --- |
| A path: it has a `/`, ends in `.rs .md .mjs .py .ts .tsx .toml .json .yml .txt`, optionally `:<line>`, and has no whitespace, `*`, `<`, `{`, `(`, `)`, or `:` before the line number, so a URL is never a path | It must exist under `--root` or end a tracked file's path | `Where else path '<token>' does not exist` |
| A path with `:<line>` | The file must have that many lines | `Where else path '<token>' has only <n> lines` |
| A path that resolves outside `--root` | Never read | `Where else path '<token>' is outside the repository` |
| A bare file name (`levels.rs`) | It must be the name of a tracked file or of an untracked file that is not ignored | `Where else names '<token>' which is not in the tree` |
| A lower-case identifier or `Type::name` | It must match `git grep -w` at the root | The same |

- A path that the PR adds passes, because the work tree holds it.
- To name an identifier that is not in this repository (a Parquet thrift field, a library function), write it without backticks.
- A method written `Type::name` (`Lexer::next`) is looked up as the literal text `Lexer::next`. If the source only has `fn next` inside `impl Lexer`, write it without backticks or as `next`.
- The rule reads the work tree, so run it with `--root` at the PR head. For any commit, `git archive <sha> | tar -x -C <dir>`, then `git init` and `git add -A` in `<dir>` works. A raw archive is not a git work tree, and a root that is not one is a usage error (exit 2).

The section may also name issues and headings:

- A `#N` is checked as `docs-lint` checks it (same sources and exclusions, read at `--root`). A number below 1 is the defect `Where else: issue #N is below 1`. A number above the highest in the git log and in every tracked `.md` file is the defect `Where else: issue #N is above the highest number in the git log (#H)`. Any other unknown number is printed as `REVIEW Where else: issue #N ...` on standard error and does not fail. The rest of the body is not checked, because a body names the issue and follow-ups it files itself.
- `see "<heading>"` must name a heading of the PR body, otherwise the defect is `Where else 'see "<heading>"' names no heading in the PR body`.

The fixture `scripts/ci/fixtures/body-with-missing-names.txt` is a Where else section that names `levels.rs` and `page_body_agrees`, which the throwaway tree of its test lacks.

### Withheld issues in a body

A body with `details withheld` or `SECURITY.md` is also run through `scripts/ci/withheld-check.mjs`. Each defect is printed as `withheld: line <n>: <text>` ([withheld issues](../../contributing/withheld-issues.md)).

### Sweep block claims

When the body has a fenced `mutation-sweep-v1` block, `scripts/ci/pr-body-sweep.mjs` checks the claims about it. A block that is not a JSON array of entries with `id`, `file` and `from` is the one defect `mutation-sweep-v1 block is not a JSON array of entries with id, file, from and verdict`. Otherwise four checks run:

1. An entry whose `verdict` is not `killed` or `survived` (`invalid`, `compile-error`, `timeout`, `error: ...`, and `not run` without `--pending`) is `mutation <id>: verdict is <v> in the mutation-sweep-v1 block; ...`.
2. With `--root` given explicitly, the `from` of every other entry must occur exactly once on its `line` in `file` under the root, or exactly once in the file when the entry has no `line`. The defects are `mutation <id>: '<first 40 chars>' not found in <file>:<line> at the PR head`, `... occurs more than once in ...`, and `mutation <id>: <file>:<line> does not exist at the PR head` for a missing file or a path outside the root. Without `--root` this check does not run, because the work tree is then not known to be the PR head.
3. The numbers must agree:
   - The number of killed and survived table rows must be the number of killed and survived entries, otherwise `mutation table has <n> killed/survived rows but the mutation-sweep-v1 block has <m> entries`. Such a row has a cell after the first, after an unescaped `|`, that starts with `killed` or `survived`, emphasis allowed, so a `not run` row that quotes the word in its change text is not one. The rows are counted in the section that holds the block, or in the whole body when that section has none, outside code fences.
   - A sentence outside the table that says `N killed`, `N survived`, `N survivors` or `all N killed` with a number the block does not have is `body says <text> but the mutation-sweep-v1 block has ...`.
4. A `survived` entry needs a table row with its id in a cell, otherwise `mutation <id>: survived but no table row names it`. It also needs an explanation: text after `survived`, a non-empty later cell, or a prose line that names the id. Otherwise the defect is `mutation <id>: survived with no explanation in its table row or in a prose line naming it`.

An id listed in a `Removed mutants: <id>, <id>` line is skipped by all four, and that line is the only way to skip a mutant.

All four checks are static: no build, no network, no git. A body without the block gets none of them, but the block can be [required](#defects).

Paste the block from the output of `scripts/mutation-sweep.mjs`; do not retype it. A reviewer re-runs it with `node scripts/mutation-sweep.mjs --verify-body <file|->` ([mutation sweeps](../../contributing/workflow/evidence-and-sweeps.md#mutation-sweeps)). `--sample <n|all>` sets how many claimed `killed` entries are replayed besides every other entry, and `--seed <n>` makes the pick repeatable. `pr-body-check` itself never runs the sweep.

### Current contract

A contract body follows [PR body](../../contributing/workflow/verification-and-delivery.md#pr-body), and `scripts/ci/pr-contract.mjs` holds its rules. Each of the three sections `Behavior and scope`, `Falsifying scenario` and `Risks and coverage gaps` needs text:

- A heading inside a code fence is no section.
- HTML comments, `none`, `n/a`, `not applicable`, `todo` and `tbd` do not count.
- `none, because <reason>` counts, among these three, for the risks alone, with a reason of at least 19 characters.
- A sentence that starts with `None of` counts when at least 19 characters follow those words. `None of the above` never counts.

`--files` adds these requirements. The defects for the first two rows are `no non-empty Native manual evidence section` and `no non-empty Independent fixtures section`, each followed by a hint.

| Changed paths | Needed |
| --- | --- |
| `src-tauri/`, Windows-only code or sparse packaging, Markdown in `src-tauri/` apart | A non-empty `Native manual evidence` section. `not run: <reason>` counts with a reason of at least 10 characters |
| Readers (`--readers`) | A non-empty `Independent fixtures` section. `none, because <reason>` counts with a reason of at least 19 characters |
| Rust, and [high-risk](#risk) paths in any language | The sweep block or the `Mutation sweep: not applicable` line |
| `core/src` outside the readers | A named `diff-fixtures.mjs` command, or `Differential: not applicable - <reason of at least 20 characters>`; otherwise the defect starts with `no differential` |

A `MOVE PROOF: IDENTICAL` line lifts all of these but the native record.

The rules that require `Where else`, `Tests changed`, `Not exercised`, `Run on` lines, or `Left undone` beside `Closes` do not apply to a contract body. `Refs` without a closing keyword line needs `## Left undone`. A section or run line that is present is still checked, and so is the generated Evidence block unless `--pending` is given.

### PR template

[`.github/pull_request_template.md`](../../../.github/pull_request_template.md) follows this check, not the reverse. It has the three required headings, and its guidance is in HTML comments, which count as no answer. The older rules do not strip comments, so a comment never starts a line with a field label (`Head:`, `Mutation sweep: not applicable`) and never names `diff-fixtures.mjs`, which would count as a named differential for each PR.

`scripts/ci/fixtures/pr-template-4945.txt` is a template for an older body; `scripts/ci/pr-body-check.test.mjs` keeps it passing.

### What the check does not cover

Apart from the Evidence Base tolerance, the Where else section and the sweep block, which are compared with the repository, the check reads only the body. It does not check the PR's shas against git, the diff, or the wording of the claims. It catches omission and a stale block, not bad faith. It does not count closing keywords, because a batch PR may close several issues ([branch and implement](../../contributing/workflow/branching-and-implementation.md#branch-and-implement)).

### Replays and tests

The rules were replayed on real PR bodies:

| Rule | Bodies | Result |
| --- | --- | --- |
| Tool attribution | The 20 merged last before the replay | None is flagged, including three that end in a bare session URL |
| Required sweep block | All 84 merged between 2026-10-18 04:00 and 16:42 UTC that changed Rust under `core/`, `cli/`, `core-formats/` or `iqleb-image/src` | All 84 are flagged, because none of them carried a block. 6 cite a pure move, 2 of those with the `MOVE PROOF: IDENTICAL` line that exempts a body |
| Sweep block claims | The five merged last before the replay, each against its own head tree | No defect |
| Older rules beside the contract | The 300 most recently updated on 2026-12-22, each with five path sets, with and without `--pending` | The same result with and without the contract rules |

Tests: `scripts/ci/pr-body-check.test.mjs` (also the Evidence Base cases: tolerated, overlap, not an ancestor, not a commit, `Base lag` with `k` 0 or `merge-check passed: yes`, and a repeated or malformed `Base lag` line), `scripts/ci/pr-body-sweep.test.mjs`, `scripts/ci/pr-body-attribution.test.mjs` and `scripts/ci/pr-contract.test.mjs`. The last one replays two merged older bodies, with the checkout path in `ROOT` replaced, and one of them rewritten to the contract.

## Review packet and verdict

Machine evidence and behavioral review are separate. Programs state which
revision was tested, which jobs ran and what they returned; a reviewer judges
whether the behavior is right. The two JSON formats below are the contract
between them, defined by
[`scripts/ci/review-packet.mjs`](../../../scripts/ci/review-packet.mjs). They
are meant for a hosted reviewer; no workflow or gate calls the script yet. It
makes no network call and changes nothing. Tests:
`scripts/ci/review-packet.test.mjs`.

```sh
node scripts/ci/review-packet.mjs packet --base <sha> --head <sha> --body <file> [--jobs <file>] [--root <dir>]
node scripts/ci/review-packet.mjs settle --packet <file> --review <file>
```

`packet` exits 0 when it prints a packet. A usage or git error is exit 2 for
both commands.

### Packet

The packet (`iqleb-review-packet-v1`) holds:

| Field | Content | Source |
| --- | --- | --- |
| `revisions` | `base`, `head`, `mergeBase` and `mergedTree`; a conflict stops the command | git |
| `risk` | `level` and the path and reason behind a `high` | changed paths |
| `files` | path, status, added and removed lines (`null` for a binary file) | git |
| `editedTests` | test files that lost lines, and changed binary files in test folders, so a changed expectation is seen without being declared | git |
| `families` | path families of the [impact plan](ci-jobs.md#change-impact-classifier-shadow) | changed paths |
| `jobs` | each job the impact plan expects, and each one given: `pass`, `fail`, `skip`, `stale` (another head), `missing` or `unknown`; of several results for one name the worst counts | `--jobs`, an array of `{name, conclusion, head}` |
| `claims` | the author's contract sections, `null` when absent | PR body |

- `claims` is untrusted text to test, never evidence. The rest of the body, such
  as an older body's root cause and pasted results, and earlier verdicts stay
  out, so the reviewer is not led by them.
- File paths and job names are also strings a PR author can choose.
- The caller vouches for `--jobs`: take it from the check runs or the gate
  log, never from the PR body. Without `--jobs` every expected job is `missing`.
- A job `name` is a preflight step of the impact plan (`clippy`, `frontend`),
  not the display name of a check run; `HOSTED_JOBS` in
  [`scripts/ci/change-impact.mjs`](../../../scripts/ci/change-impact.mjs) maps a
  job of `ci.yml` to its steps. A job given under another name is listed with
  `expected: false`, and the step stays `missing`.
- Run the command from a checkout of the base, not of the PR. It reads the PR
  through git objects and runs none of its code.
- The packet has no diff. The reviewer's runner adds it and reports what it
  left out.

### Review and verdict

A review is the reviewer's JSON reply:

```json
{
  "packet": "<sha256 that settle computes for the packet>",
  "defects": [{ "path": "", "line": 1, "trigger": "", "consequence": "" }],
  "unresolved": [{ "evidence": "", "reason": "" }],
  "advisory": [""]
}
```

or `{ "unavailable": "<reason>" }`, which the runner writes when no reply came.
The runner, not the model, fills in `packet` with `packetId` from the module.
`settle` turns it into the verdict (`iqleb-review-verdict-v1`), which repeats
the packet id, head and merged tree:

| `outcome` | When | Exit |
| --- | --- | ---: |
| `pass` | a complete review with no defect and, on a high-risk change, nothing unresolved | 0 |
| `defects` | at least one defect; each needs a concrete trigger and consequence | 1 |
| `unresolved` | a high-risk change with evidence the reviewer could not settle | 1 |
| `unavailable` | no reply, a reply that does not follow the format, or one about another packet | 3 |

- Only `pass` approves, and it approves the behavior alone: `settle` does not
  judge `jobs`, so the merge gate also requires the expected jobs to pass.
- `advisory` holds suggestions and style and never blocks.
- On a lower risk `unresolved` is reported and does not block.
- A new head or base makes a new packet, so an old review no longer fits it.

### Risk

`riskOf` in [`scripts/ci/pr-contract.mjs`](../../../scripts/ci/pr-contract.mjs)
takes the highest level of the changed paths:

| Level | Paths |
| --- | --- |
| `high` | Any of the groups below, or an unknown diff |
| `low` | Markdown and `docs/` alone |
| `standard` | Everything else |

The high-risk groups are:

- code that reads or parses untrusted files: `core/src/read`, `iqleb-image/src`
  and the document, archive, image, audio, video, subtitle and font modules of
  `core/src`;
- dependencies, lockfiles and the toolchain;
- desktop permissions, packaging and shell integration;
- merge gates, the scripts that produce evidence, hooks, agent definitions and
  workflows;
- verification policy: `AGENTS.md`, `CLAUDE.md`, `.agents/policy/`,
  `.claude/settings.json` and `docs/ci.md` with its status, local preflight and merge policy pages.

Size is not a risk level.

## Withheld hooks

`scripts/ci/withheld-check.mjs` and two hooks enforce the policy of [withheld issues](../../contributing/withheld-issues.md) before the first push.

- `withheld-check.mjs --mark` and `--unmark` create and remove the per-worktree flag `git rev-parse --git-path iqleb-withheld`. `scripts/agent-worktree.mjs start <issue> <slug> --withheld` marks the worktree it creates.
- `--text <file|-> --withheld` checks text that has no marker words.
- `.githooks/commit-msg`, after the attribution check: with the flag, or with `details withheld` in the message, it pipes the message (comment lines removed) through `withheld-check --text -` and refuses the commit, printing `line <n>: <text>`.
- `.githooks/pre-commit`, before the comment-only shortcut: with the flag, `withheld-check --names --staged` prints `name <file>:<line>: <name> (<reason>)` for each added test or fixture name that breaks the policy, and the hook refuses the commit. In a merge, a name that a pushed merged commit has at the same place is skipped.

`withheld-check` exits 0 with no defect, 1 with a defect and 2 on a usage error or a failed command. For this policy, both hooks refuse only on exit 1 with the output format above. A missing script, a crash or exit 2 lets the commit through this check, and so does a worktree without the flag, unless the message has the marker words. Without `node`, `commit-msg` skips this check and `pre-commit` refuses the commit. `git commit --no-verify` skips both.

Tests: `scripts/ci/withheld-hooks.test.mjs` (throwaway repositories with `core.hooksPath` set), `withheld-check.test.mjs`, `agent-worktree.test.mjs`.

## Resolver selfcheck

[`scripts/ci/resolver-selfcheck.mjs`](../../../scripts/ci/resolver-selfcheck.mjs) runs the mechanical checks of a verifier on the pushed head before `REVIEW_READY`. It composes `pr-body-check`, `withheld-check` and `cargo xtask alloc-lint`, makes no network call and closes standard input:

```sh
node scripts/ci/resolver-selfcheck.mjs --body <file> [--base origin/main] [--upstream <ref>] [--withheld] [--root <dir>] [--alloc-cmd "<command>"] [--no-evidence]
```

| Option | Meaning |
| --- | --- |
| `--upstream` | Defaults to `@{u}` |
| `--alloc-cmd` | Defaults to `cargo xtask alloc-lint`; an empty `--alloc-cmd ""` prints `SKIP alloc-lint` |
| `--no-evidence` | Checks a body with no Evidence block: it skips the Evidence Head, Base and preflight-summary checks and accepts a sweep entry whose verdict is `not run` |

Each check prints `PASS <check>`, `FAIL <check>: <detail>` or `REVIEW <file>:<line>: <text>`. The last line is `RESOLVER SELFCHECK: pass (<n> review items)` or `fail`. The exit code is 1 on fail, and 2 on a usage error or a failed git command.

| Check | Rule |
| --- | --- |
| `head` | `HEAD` equals the upstream tip, the work tree is clean, the body Evidence `Head` and the preflight summary `HEAD` are `HEAD`, and `HEAD` contains the body Evidence `Base` |
| `body` | `pr-body-check` on the body with `--head HEAD`, `--base` resolved from `--base`, the work tree as `--root`, and every flag that `--files` would derive from `git diff --name-only <base>...HEAD` |
| `withheld` | See [withheld text](#withheld-text-in-the-selfcheck) |
| `alloc-lint` | Runs when the diff touches `core/src` or `iqleb-image/src`. On failure it prints each site from `--print` that the allowlist lacks (`unlisted site, add to the allowlist`) and each allowlist line with no site (`stale allowlist entry, remove`) |
| `claims` | See [claims](#claims-in-the-selfcheck) |
| `differential` | A `Run on (differential)` commit fails when a non-merge commit of the branch after it changed a `core/src` or `iqleb-image/src` file that the PR changes, test files apart; the line names up to three files. A merge of `origin/main` does not count, and a commit this checkout does not have is left to the `Files since` line |
| `survivors` | Each `survived` entry of the `mutation-sweep-v1` block outside `Removed mutants:` needs one of two answers on a body line outside code fences that names its id: `test: <id>` alone, or `equivalent: <input class>` together with an `outside:` list of exactly three inputs separated by `;` |
| `arms` | Each line the diff adds to a `.rs` file outside `tests` that looks like a match arm (a pattern, an optional `if` guard, then `=>`) is printed as `REVIEW <file>:<line>: match arm touched, ...`. It never fails; a reviewer checks that the body names one test per touched arm or says why the arms share a path (rule 20 of the [resolver brief](../../contributing/resolver-brief.md#rule-20-run-the-selfcheck-before-review_ready)) |
| `test-hygiene` | When `scripts/ci/test-hygiene.mjs` exists under `--root`, it is run with `--base`, and when it fails each output line becomes a `REVIEW test-hygiene:` item |

When `HEAD` does not contain the Evidence `Base`, the line is `FAIL head: Evidence Base <sha> is not an ancestor of HEAD <sha>; merge origin/main into the branch, ...`. A `Run on (<kind>)` head that differs needs a `Files since` line, which `body` checks.

### Withheld text in the selfcheck

The `withheld` check runs when `--withheld` is given, or when the body or `docs/changes/issue-<n>.md` has the withheld marker. `<n>` is the first `Closes`, `Fixes`, `Resolves` or `Refs` number. `withheld-check` then reads:

- the body and the fragment;
- the commit messages, `git log <base>..HEAD --format=%B`;
- the added test names: an added `fn `, `#[test]`, `test(` or `it(` line in a path with `tests` or `.test.`.

`withheld-check` matches a figure with a unit only when the unit follows it, with or without spaces, and ends at a word boundary, so `40mb()` is a leak and `40mb_input` is not.

### Claims in the selfcheck

The `claims` check has two parts.

The first part prints as `REVIEW` each added line in `docs/**/*.md` and each body line outside code fences, tables, headings and the `## Claims` section that matches one of these:

- `before any`, `before all`, `before every`, `only`, `any`, `every`, `never`, `always`, `at most`, `at least`, `exactly`, `unreachable` or `upper bound`;
- a figure with `s`, `ms` or `x`.

It fails when any line is flagged and an older body has no `## Claims` section with a bullet; the reviewer reads the bullets (rule 20 of the [resolver brief](../../contributing/resolver-brief.md#rule-20-run-the-selfcheck-before-review_ready)). A contract body answers with its `## Falsifying scenario`, which `pr-body-check` requires.

The second part fails for a bullet that a reviewer could not rerun, because a reviewer may have neither such a host nor the network. It reads bullets outside code fences (`` ``` `` or `~~~`, indented or not) under `## Falsifying scenario`, `## Claims`, `## Where else` or any heading that starts with `Tests` (such as `## Tests (failing before, mutation table)` and `## Tests changed`), or under a deeper heading inside one of them. Case is ignored, and only the bullet's first line is read. A bullet fails when it:

- says `on`, `under` or `in` `Linux`, `macOS` or `WSL`, or says `Linux-only` or the same for the other two;
- starts a command in backticks with `gh <subcommand>`, `curl`, `wget`, `Invoke-WebRequest` or `Invoke-RestMethod` followed by an argument (a bare name in backticks is a mention, not a run);
- has an `http(s)://` address and no backticks;
- says `live` up to two words before a backticked command or up to three words after one, or says `live GitHub` or `live network`.

`## Not exercised` and other sections are not read, nor prose lines that are not bullets. The line names the section and the bullet and says to move it to `## Not exercised`, or to `## Risks and coverage gaps` in a contract body.

Tests: `scripts/ci/resolver-selfcheck.test.mjs`. They build throwaway repositories and use the PR body in `scripts/ci/fixtures/body-without-evidence-block.txt`.

## Issue yield

[`scripts/ci/issue-yield.mjs`](../../../scripts/ci/issue-yield.mjs) prints how many issues were filed and closed per UTC day and ISO week by priority (P0 to P4 plus none), so the [stability criteria](../../engineering/stability.md) need no `gh`. It is a convention, not a CI job. It makes no network call and reads one file or standard input:

```sh
node scripts/ci/issue-yield.mjs [--issues <file|->] [--since YYYY-MM-DD] [--now <ISO>] [--waves] [--json]
```

Without `--issues` the script reads standard input. `--since` limits the day and week rows, `--waves` adds issues filed per UTC hour, and `--now <ISO>` fixes the clock. Exit 2 is a usage error.

### Input

The caller writes the input from its own tooling. Three forms are read:

- One JSON array of issues as the GitHub REST API lists them (`number`, `title`, `body`, `state`, `labels`, `created_at`, `closed_at`). An item with a `pull_request` key is skipped.
- An object whose `issues` or `items` key holds that array.
- One line per issue, `<number><TAB><state><TAB><created ISO><TAB><labels, comma separated><TAB><title>[<TAB><closed ISO>]`, with `\t`, `\n`, `\r` and `\\` in the title. These lines have no body, so their priority comes from the title and labels only.

With `gh` and `jq`:

```sh
gh api --paginate 'repos/Iqleb/Iqleb/issues?state=all&per_page=100' | jq -s 'add' > issues.json
```

In Windows PowerShell 5.1, `>` writes a UTF-16LE BOM, the default `$OutputEncoding` corrupts non-ASCII UTF-8 to `?`, and `jq` may be absent. Use this there:

```powershell
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false); $OutputEncoding = [System.Text.UTF8Encoding]::new($false); gh api --paginate 'repos/Iqleb/Iqleb/issues?state=all&per_page=100' --slurp | node -e "const fs=require('fs'); fs.writeFileSync('issues.json', JSON.stringify(JSON.parse(fs.readFileSync(0,'utf8')).flat()))"
```

With the GitHub MCP tools:

- `list_issues` returns `{issues, pageInfo}` without `closed_at` (it has no such field), so the closed tables are empty and the script prints `note: N closed issues carry no closed_at`.
- `search_issues` with `fields` including `number`, `title`, `state`, `labels`, `created_at`, `closed_at` returns that field.
- Concatenate the pages' `issues` arrays into one array, or pass one page's object.

### Priority of an issue

`priorityOf` takes the first of these that exists:

1. The `[Pn]` title prefix. A `[P2]` inside the title is not a prefix.
2. The first non-blank line after a `### Priority` heading of the body, which `agent-issue.mjs file` writes (`P2`, `P2 - Medium` or `P2-Medium`; `_No response_` gives none).
3. A label `Pn`, `priority: Pn`, `priority/Pn` or `priority-Pn` (any case, n from 0 to 4).
4. `none`.

The title and label forms take a suffix of hyphen or underscore parts made of letters and digits, such as `P0-Critical`, `P1-High`, `P2-Medium`, `P3-Low`, `P0-Critical-Security` or `P1_High`. A space or a bare trailing hyphen is not a suffix.

### Output of the yield report

- Filed and closed per day and per week by priority, and open counts per priority.
- The `found-by-agent` share, and a table per `hunt:*` label.
- The new-P2 clock: hours since the last P0, P1 or P2 was filed, the longest gap between them in the last 14 days, the days since the last P0, P1 or P2 whose title or labels name a reader format (stability criterion 1), and the P2 filed in the last 24 and 72 hours.

The JSON clock fields are named `hoursSinceLastP1P2` and `daysSinceLastReaderP1P2` and include P0.

### Reader formats in titles and labels

A reader format is an input extension or token declared in `core-formats/src/input_format.rs`. `READER_TOKENS` and `READER_AMBIGUOUS` together equal that set exactly, and a unit test fails otherwise. Matching is on whole words, where `_`, `-`, `.` and a space all separate words (`csv_reader` matches `csv`).

- `READER_TOKENS` match as a word in a title or a label.
- The 14 `READER_AMBIGUOUS` tokens (`md`, `ts`, `db`, `sub`, `au`, `dat`, `iso`, `zip`, `tar`, `mov`, `ass`, `snd`, `cab`, `wave`) are also common words, so they match in a label (`zip`, `format:zip`), and in a title only with a leading dot (`.zip`) or with at most two other words between it and a reader word on either side, as in `zip archive reader` or `MOV atom parser`. The reader words are `reader`, `decoder`, `parser`, `writer`, `converter`, `conversion`, `archive`, `extraction`, `extractor`, `file`, `files`, `format` and `image`.
- `md` and `ts` never match in a title, so `SECURITY.md` and `ts typecheck` do not.

The match is approximate. Common-word tokens in `READER_TOKENS` match (`arrow keys`, `latest.json`, `ico missing from the tray`). `gzip`, `zstd`, `xz`, `bzip2` and plain text declare no extension, so a title naming only them does not match; add a label or another format word.

Tests: `scripts/ci/issue-yield.test.mjs` (the form answer: the tests named "a body-only form answer P2 is counted as P2" and "a title prefix wins over the form answer").

## Label schema

[`scripts/ci/labels-schema.json`](../../../scripts/ci/labels-schema.json) holds the 64 labels of the repository (`labels`: name, six-digit color, description) and the `legacy` map from each earlier label to its successors; an empty list means the label has no successor. The groups and their rules are in [labels](../../contributing/workflow/issue-selection.md#labels).

`auto-label-map` reads the schema. It is a convention, not a CI job. It makes no network call and prints canonical labels in schema order, one per line:

```sh
node scripts/ci/auto-label-map.mjs [--title <text>] [--body <file|->] [--labels <a,b>] [--paths <a,b>] [--json]
```

| Group | Source |
| --- | --- |
| Priority | The first of: [the title prefix or a priority label](#priority-of-an-issue) (`P0` to `P3` by name, `P4` as `P3-Low`); the first non-blank line after a `### Priority` heading of the body; `P0-Critical` for a title with the words "main is red" or "red main"; `P1-High` for the `release-blocker` label |
| Triage | With no priority the result has `status:triage`. It is left out beside a priority or another `status:*` label |
| Type | An existing `type:*` label, or the title prefix `Epic:` or `Tracking:` (`type:epic`), `docs:`, `refactor:`, `research:`, `proposal:` or `spike:`, each after an optional `[Pn]`. No other wording gives a type. Of several types the first of epic, bug, feature, enhancement, refactor, docs, research, tech-debt, chore stays |
| Area | `PATH_RULES`, a path prefix per area with the narrower prefix first, applied to the paths listed below. The title prefix `workflow:` gives `area:workflows`, and `Dependency:` or `Dependencies:` gives `area:dependencies` |
| Owner action | The title prefix `Decision:` or `Owner action:` gives `status:needs-owner` |
| Family | A reader token of `issue-yield` as a whole word of the title, or a family word (`Audio`, `Archives`, `Decks`, `3D models` and the like) at the start of the text before the title's first colon |
| Security | `details withheld` in the title gives `security:withheld` and `area:security` |
| Regression | A `### Introduced by` heading of the body whose first non-blank line starts with a PR number (`#<number>`, `<number>` or the PR's URL) gives `regression`; `unknown`, `_No response_` and other text give none |

The area rules read these paths; a path elsewhere in the body is not read:

- `--paths`;
- paths in backticks in the title;
- every word of the answer under a `### Affected paths` heading, which `agent-issue.mjs file` writes, with or without backticks, split at commas and spaces;
- paths in backticks in the body's `## Scope` section, the earlier issue layout.

`FAMILY_TOKENS` holds each of `READER_TOKENS` once, and a unit test fails otherwise. The 17 `GENERIC_TOKENS` (`json`, `xml`, `html`, `htm`, `txt`, `markdown`, `obj`, `arrow`, `orc`, `feather`, `rst`, `ico`, `pam`, `ply`, `caf`, `mts`, `eot`) and the ambiguous tokens of `issue-yield` are also common words and give no family. A title that starts with `workflow:` gives none either.

`.github/dependabot.yml` names `area:dependencies` (and `area:devops` for the workflow actions). Dependabot leaves out a label the repository lacks.

Tests: `scripts/ci/auto-label-map.test.mjs` (the schema's counts, colors and descriptions, each rule above, and the review title `[P1] fix sub crash`).

## Throughput numbers

[`scripts/ci/throughput-numbers.mjs`](../../../scripts/ci/throughput-numbers.mjs) prints the [three numbers of the workflow throughput design](../../engineering/workflow-throughput-design/decisions-and-metrics.md#three-numbers-to-track), each with n and its date range. It is a convention, not a CI job. It reads GitHub through `gh api graphql`, which a hosted session cannot reach; the product stays offline.

```sh
node scripts/ci/throughput-numbers.mjs [cargo-minutes | first-commit-to-merge | regressions] [options]
```

| Subcommand | Options | Prints |
| --- | --- | --- |
| `cargo-minutes` | `--ledger <file>` | The median and mean cargo minutes per merged PR that has at least one ledger line, not per merged PR |
| `first-commit-to-merge` | `--count 200`, `--max-lines 300`, `--until <ISO date>` | The median and quartiles of hours from the earlier of the PR's opening and its first commit to its merge, for product-code PRs under `--max-lines` changed lines |
| `regressions` | `--since <ISO date>`, `--until <ISO date>` | Issues labeled `regression` created in the range per 100 PRs merged in the range. The default range is the 30 days ending today |

- `cargo-minutes` reads the [run ledger](../../contributing/long-command-watch.md#run-ledger) (`$IQLEB_RUN_LEDGER`, else `iqleb-runs.jsonl` in the Git common directory). It keeps lines whose `command` starts with `cargo ` and whose `branch` is named, and gives each to the first PR of that head branch merged at or after the line's `start`. Merged PRs are paged 20 at a time by update date until a page ends before the first ledger line.
- `first-commit-to-merge` pages merged PRs 20 at a time and keeps the `--count` last merged. `--until` drops PRs merged after it before taking the last `--count`; a bare date keeps that whole UTC day.
- `regressions` makes one GraphQL call with two `issueCount` aliases.

With no subcommand the script prints all three, one line each. A number it cannot read is then printed as `<name>: <reason>`, and the exit code is 1. With a subcommand, exit 1 is a failed `gh` call and exit 2 a usage error or a missing ledger.

Tests: `scripts/ci/throughput-numbers.test.mjs` (synthetic merged PRs, and the recorded `regressions` answer in `scripts/ci/fixtures/throughput-regressions.json`; no test reads GitHub).

## Agent issue CLI

[`scripts/agent-issue.mjs`](../../../scripts/agent-issue.mjs) files an issue, splits one into sub-issues, ticks acceptance checkboxes, prints the ready queue, and claims and releases an issue for a session, one command each. It is a convention, not a CI job, and adds no dependency:

```sh
node scripts/agent-issue.mjs file --title <text> --criteria <text>... [--priority <P0..P4>] [--type <name>] [--paths <a,b>] [--body <file|->] [--parent <num>] [--found-by <text>] [--hunt <theme>] [--needs-owner] [--withheld] [--not-duplicate <a,b>] [--ready]
node scripts/agent-issue.mjs split --parent <num> --slices <json|file> [--not-duplicate <a,b>] [--ready]
node scripts/agent-issue.mjs check <issue> --done <a,b>
node scripts/agent-issue.mjs next [--limit <n>] [--milestone <name>]
node scripts/agent-issue.mjs intake [--limit <n>] [--milestone <name>]
node scripts/agent-issue.mjs ready <issue> [--session <id>]
node scripts/agent-issue.mjs claim <issue> [--ttl <4h>] [--branch <name>] [--session <id>] [--force-expired [--head <sha>]]
node scripts/agent-issue.mjs eligibility [<issue>...]
node scripts/agent-issue.mjs release <issue> [--status <ready|needs-review>] [--session <id>]
```

Each command also takes `--dry-run`, `--recorded <file>` and `--repo <owner/name>` (default `Iqleb/Iqleb`).

| Exit | Meaning |
| ---: | --- |
| 0 | Done |
| 1 | A failed GitHub call, a read that `check`, `split`, `next`, `intake`, `ready`, `claim`, `eligibility` or `release` needs and the dry run has no answer for, or a checkbox number above the count in `check` |
| 2 | A usage error, or an issue that `ready` refuses |
| 3 | A possible duplicate, with nothing filed |
| 4 | `claim` cannot take the issue, because another session holds it or for any other refusal in [the order of one run](#order-of-one-run), or `release` finds that another session holds it. No label is written |

### GitHub calls and the dry run

Each GitHub read and write is one `gh api --method <M> <path>` call made by `createGitHub`, with a JSON body on standard input and standard input closed otherwise. A list is read with `--paginate`. A `gh` call that runs longer than 60 seconds is ended and counts as failed.

With `--dry-run` each request is printed as `REQUEST <METHOD> <path>` followed by its JSON body, and `gh` is not called. A read is then answered from `--recorded`, a JSON object whose keys are those `GET <path>` lines; a read with no answer prints `UNANSWERED: no recorded answer`. A session without `gh` runs the dry run, makes the printed calls with its own GitHub tooling, and records the answers of the reads when the command needs them.

Labels may be names or `{name}` objects and a milestone a title or a `{number, title}` object, so the answers of the GitHub MCP tools are read too. `split` sends a milestone by its number. For a parent whose milestone has none it prints `milestone "<title>" has no number in the answer: set it on the new issues by hand` and sends none.

### `file`

The command first looks for duplicates. It makes two searches over open and closed issues, most recently updated first, five results each:

- `in:title`, with the first five distinct words of the title, after the `[Pn]` prefix, that have four or more characters and are not a common word of `STOP_WORDS`;
- `in:body`, with the first path in quotes.

A match that is not a pull request, the parent or a `--not-duplicate` number is printed as `possible duplicate: #<n> [<state>] <title>` (after `slice <k>: ` in a `split` of several slices). The command then stops with exit 3 before it reads or writes anything else.

Labels come from [`auto-label-map`](#label-schema) on the title, the body and the paths, plus what the options state:

| Option | Labels |
| --- | --- |
| `--priority` | `P0` to `P3` or the label name; `P4` is `P3-Low` |
| `--type` | A `type:*` of the schema |
| `--hunt` | Its `hunt:*` label and `found-by-agent` |
| `--found-by` | `found-by-agent` |
| `--withheld` | `type:bug`, `area:backend`, `security:withheld`, `area:security` and `found-by-agent`, and the title marker of [withheld issues](../../contributing/withheld-issues.md) when the title lacks it |
| `--needs-owner` | `status:needs-owner` |
| `--ready` | `status:ready`, only without `--needs-owner` and with a priority from `--priority` or the title (its `[Pn]` prefix or the "main is red" words) |

With neither `status:ready` nor `status:needs-owner`, an issue with no priority gets `status:triage` and any other issue gets no status label, so it waits for the coordinator's `intake`. The command states no priority that nobody stated.

The command reads the repository's labels and adds no label the repository lacks, because GitHub creates a label that an issue names. A schema label that GitHub lacks is sent under an earlier name that GitHub still has and that the schema's `legacy` map gives it as the single successor (`bug` for `type:bug`). With no such name it is left out and printed as `label <name> is not on GitHub yet: left out`.

The body starts with the [found-by line](../../contributing/workflow/branching-and-implementation.md#found-by-line-and-hunt-labels). Five sections follow, written as GitHub writes a form answer, and then `Part of #<parent>`:

| Section | Content |
| --- | --- |
| `### Priority` | `P0` to `P3`, the priority the labels get, or `_No response_` with none |
| `### Summary and reproduction` | The `--body` file, or the title, and the withheld sentence with `--withheld` |
| `### Affected paths` | Each path in backticks, comma separated, or `_No response_` |
| `### Acceptance criteria` | One `- [ ]` line per `--criteria` value or line |
| `### Introduced by (PR number or unknown)` | Always `_No response_`: the command has no option for it |

`auto-label-map` reads the priority and the paths back from these sections, and `check` ticks the boxes under `### Acceptance criteria`. Issues in the earlier layout (`## Problem and outcome`, `## Scope`, `## Acceptance criteria`) are read the same way. A unit test fixes the headings and their order.

A `--found-by` that starts `Found while` is written as it is. Otherwise the line is `Found by: <text>`, with `theme <t>` of `--hunt` added after a leading `wave <n>` part when the text does not name it. `--parent` is also linked with `POST repos/<repo>/issues/<parent>/sub_issues`.

### `split`

`split` reads the parent, then files one issue per slice of the JSON array (`title`, `criteria`, and optionally `paths`, `priority`, `type`, `body`) the same way as `file`. Each child gets:

- the parent's `area:*` and `family:*` labels (an earlier label name counts as its successor);
- the parent's priority unless the slice states one;
- the parent's milestone, and the sub-issue link.

`--ready` applies to every slice as in `file`, and the parent's priority counts as stated. The duplicate searches of every slice run before the first write, so one match files nothing. A write that fails after others succeeded exits 1 and prints `<k> of <n> filed` with the numbers.

### `check`

`check` counts the checkboxes of the `Acceptance criteria` section from 1, or of the whole body when no heading starts with those words. A box inside a code fence is not counted, and a fence ends at a line of the same marker, at least as long, with no other text. The command changes one character per named box, so CRLF line ends and the rest of the Markdown stay as they are. A box that is already ticked is reported and left. When nothing changes, no write is made. A number above the count exits 1 with nothing written.

### Who may control an issue

A comment whose first line is a claim, a release, a `PARKED:`, `HOLD:` or `UNPARKED:` counts only when `GET repos/<repo>/collaborators/<login>/permission` answers `admin` or `write` for its author. Every command that reads comments drops the others before it decides.

`author_association` is not read, because it can hide a private organization membership. The answer is read once per author and run, and only for authors of such comments. A lookup that fails counts as no access, and the command names the author and the failure on standard error, because a hold of the owner is then ignored too. In a dry run a missing answer exits 1 like every other read; record `{"permission":"none"}` for an author whose access cannot be read.

### Reasons that exclude an issue

`next`, `ready`, `claim` and `eligibility` share one set of reasons that exclude an issue, and `intake` applies [part of it](#commands-that-apply-the-reasons-differently). Each reason has a code:

| Code | When |
| --- | --- |
| `closed` | The issue is closed |
| `epic` | `type:epic` |
| `parent` | Open sub-issues |
| `blocked` | `status:blocked` or an open issue dependency |
| `needs-owner` | The label `status:needs-owner`, or the earlier label `needs-owner` |
| `needs-review` | The label `status:needs-review` |
| `parked` | The latest comment whose first line starts `PARKED:` or `HOLD:`, with no later `UNPARKED:`, whatever the labels say. A `DECISION:` lifts nothing. Each word may carry a note in parentheses before the colon |
| `delivered` | See below |
| `claimed` | A session holds the issue |
| `in-progress` | `status:in-progress` with no claim comment |
| `open-pr` | An open PR names the issue |

An issue is `delivered` in one of these cases:

- Every checkbox is ticked.
- It has `agent:done` and no checkbox. `agent:done` says that a session ended, also after a PR with `Refs` or after partial work, so it delivers nothing while a checkbox is open.
- `GET repos/<repo>/issues/<n>/timeline` shows a merged PR with `Closes`, `Fixes` or `Resolves` for it, while the issue was not reopened. This is work merged into a branch other than the default.

A closing keyword does not count in a code fence, in a code span on one line, in an HTML comment, or up to three words after `not`, `cannot`, `never`, `no longer` or a word ending in `n't` on the same line; `not only` and `or not` are no negation.

#### Commands that apply the reasons differently

Two commands do not apply every reason to every issue:

- `claim` refuses `needs-review`, `in-progress` and `delivered` only for a session that neither holds the issue nor claims the branch of an open PR that names it.
- `intake` reads no comments or timelines, so it applies only the reasons that the state, labels, sub-issues, issue dependencies and the body give, and the open-PR rule.

### `eligibility`

The command prints a JSON array of `{number, title, eligible, reasons: [{code, detail}]}` for the named issues, or for every open `status:ready` and `status:in-progress` one, and writes nothing. It gives the reason `not-ready` to an issue that has no other reason and neither `status:ready` nor a claim that ran out. A prerequisite written only in the issue body is not read; record it as an issue dependency or `status:blocked`.

### `next`

`next` reads the open issues labeled `status:ready`, those labeled `status:in-progress`, and the open PRs. It leaves out:

- an issue that carries a second `status:*` label;
- an issue that an open PR names by a branch with `issue-<n>`, by `#<n>` in its title, or by `Closes`, `Fixes`, `Resolves` or `Refs` in its body. A bare `#<n>` in a PR body does not count, and a `Closes owner/repo#<n>` or an issue URL after the keyword is not read;
- a `status:ready` issue that a session holds;
- each other candidate that [eligibility](#reasons-that-exclude-an-issue) refuses.

A `status:in-progress` issue is listed only when its claim ran out with no release, with ` (claim of <session> on <branch> ran out <time>)` after its title. One with no claim comment was labeled by hand and stays out.

The order is:

1. Priority, by [the rules of `issue-yield`](#priority-of-an-issue); an issue with none comes last.
2. Milestone title in numeric order, with no milestone last.
3. Number.

`--milestone` takes a milestone title or its first words; `--limit` defaults to 10. The table has one line per issue: number, priority, size, the first word of the milestone, title. Issues get `status:ready` from the coordinator's `ready`, or from `file` and `split` with `--ready`.

In that order the command reads the comments of each candidate whose `comments` count is not 0 (`GET repos/<repo>/issues/<n>/comments?per_page=100`), and the timeline of each candidate that no claim or hold excludes, until `--limit` rows are found. A queue of ten therefore costs about ten more comment reads and ten more timeline reads. In a dry run the comment and timeline reads that have no recorded answer are named together in one exit-1 line.

### `intake`

`intake` reads the open issues and the open PRs. It lists, in the order of `next`, the issues whose only `status:*` label is `status:triage` or that have none, that are no pull request, that no open PR names, and that [eligibility](#reasons-that-exclude-an-issue) does not exclude. `--limit` defaults to 20. It writes nothing; with nothing to list it prints `no open issue waits for intake`.

### `ready`

`ready` reads one issue and refuses these with exit 2, writing nothing:

- a closed issue;
- one with a `status:*` label other than `status:triage` or `status:ready`;
- one with no [priority](#priority-of-an-issue);
- one with no acceptance checkbox (counted as `check` counts);
- one that [eligibility](#reasons-that-exclude-an-issue) refuses.

Otherwise it adds `status:ready`, removes `status:triage`, and posts `READY session:<id>`, with `--session` as in `claim`. An issue that already has `status:ready` and no `status:triage` gets no write and prints `already ready`. `claim` does not read the label, so builders taking only ready issues is a convention of `next` and the `task` skill.

### `claim`

`claim` marks an issue as taken by one session, for a local worktree and for a hosted session alike.

The claim is an issue comment whose first line is exactly `CLAIMED session:<id> branch:<branch> expires:<ISO time>`; other lines are free text. `RELEASED session:<id> status:<status>` as a first line ends that session's claim.

| Option | Default |
| --- | --- |
| `--session` | `CLAUDE_CODE_SESSION_ID`, then `CODEX_SESSION_ID` |
| `--branch` | The checked-out branch |
| `--ttl` | `4h`; takes whole minutes or hours from `1m` to `24h` |

#### Who holds an issue

Who holds an issue is a function of the comments that [may control it](#who-may-control-an-issue) alone (`claimState`), read in the order of GitHub's comment ids. A claim takes the issue in one of these cases:

- Nobody holds it at the claim's `created_at`.
- The holder's time ran out by then.
- The holder itself posted it (a renewal).

Any other claim has lost and never holds, not even after the holder's time runs out. A claim holds until its `expires`, and in no case longer than 24 hours after its `created_at`, so a comment cannot hold an issue for good. The `status:in-progress` label is a display of this state and decides nothing.

#### The atomic step

The atomic step is the one call `POST repos/<repo>/issues/<n>/comments`: GitHub numbers the comments, and of two sessions that post a claim the one with the lower id holds. GitHub's REST API has no conditional write for a comment or a label, so the command posts first and then reads the comments again:

- When an earlier claim holds, it deletes its own comment (`DELETE repos/<repo>/issues/comments/<id>`) and exits 4.
- That includes a claim that `--force-expired` posted while GitHub's clock is behind the local one, whose `created_at` precedes the holder's `expires`. It prints `#<n> lost to session <id> on <branch>, whose claim holds until <time> by GitHub's comment times; deleted this session's later claim`, so a rerun inside the gap never leaves a second comment.
- When the list does not show the posted comment, it exits 1 and writes no label.

This is safe as long as the second read returns every comment that was created before the command's own. That is not a documented GitHub guarantee: if the second read misses an earlier claim, two sessions believe they hold the issue. A session that sees an earlier claim of another session on its issue after it started work (in the comments, in `next`, or as an exit 4 of a later `claim`) stops, runs `release`, and reports both claims on the issue. The open-PR check shows the same collision at the first push. A git ref created with a conditional call is not used in place of the comment order.

A loser that stops before the delete leaves a comment that holds nothing.

#### Order of one run

1. Read the issue. A closed one exits 4.
2. Read the open PRs. One that names the issue from another branch than `--branch` exits 4.
3. Read the timeline.
4. Read the comments. An issue another session holds exits 4. So does an epic, parent, blocked, owner-held, delivered or parked issue, and one with `status:needs-review` or with `status:in-progress` and no claim comment. The exceptions follow this list.
5. Post the claim.
6. Read the comments again.
7. Add `status:in-progress` with `POST repos/<repo>/issues/<n>/labels`, and remove each of `status:ready`, `status:triage` and `status:needs-review` the issue carries with one `DELETE repos/<repo>/issues/<n>/labels/<name>`. Other labels stay.

The holder, and a session on the branch of an open PR that names the issue, may claim one that is delivered, in review or in progress. The holder of a live claim may also renew it on an issue that became blocked, parked, owner-held, an epic or a parent.

#### Claims that ran out

A claim of another session that ran out with no release also exits 4 and names its branch, which may hold pushed work. `--force-expired` takes the issue over after that branch was read. The flag never overrides a claim that still holds. When the old claim's branch exists (`GET repos/<repo>/git/matching-refs/heads/<branch>`), the takeover also needs `--head` with its live commit, at least seven characters; otherwise it exits 4 and prints the commit, so a session cannot take over a head it has not read.

A session whose own claim ran out claims again without the flag, but by the rules for a new claim: a blocked, parked, owner-held, epic or parent issue exits 4.

A second `claim` by the holder writes the labels and posts nothing while at least half of `--ttl` is left. With less left it posts a new claim, which renews the hold.

#### Claiming without `gh`

With `--dry-run` the first run prints the comment to post and stops. After posting it, the session records the comments again and runs the same command: it prints the label requests, or the delete request and exit 4 when it lost.

A session whose tools have no timeline read answers `GET repos/<repo>/issues/<n>/timeline?per_page=100` in its `--recorded` file from a search for merged PRs that mention the number: `[{"source":{"issue":{"number":<pr>,"body":"<PR body>","pull_request":{"merged_at":"<time>"}}}}]`, one entry per PR, or `[]` when there is none. Only these fields are read.

### `release`

`release` ends the session's claim, with `--session` as in `claim`. It sets the status label, removes `status:in-progress` and the other two of `status:ready`, `status:triage` and `status:needs-review`, then posts `RELEASED session:<id> status:<status>`. The labels are written before the comment, so a run that stops between the two leaves an issue that the claim's expiry frees.

| Issue | New status |
| --- | --- |
| An open PR that is not a draft names it, or `--status needs-review` | `status:needs-review` |
| Otherwise, or `--status ready` | `status:ready`, except for the next two rows |
| In place of `status:ready`, labeled `status:needs-owner` or `needs-owner` | `status:needs-owner` |
| In place of `status:ready`, held or `status:blocked` | `status:blocked` |
| Closed | Removes `status:in-progress`, `status:ready`, `status:triage` and `status:needs-review`, adds no label and posts `status:closed` |

`--status` skips the PR read. When the session holds no claim, the command writes nothing and exits 0; when another session holds the issue, it exits 4.

### Claims of worktrees

`scripts/agent-worktree.mjs start` runs `claim` with the session and the new branch after its fetch and before it creates the worktree. `finish` runs `release` after the cleanup. Both use the repository that `remote.origin.url` names on `github.com`.

- An issue that is taken (exit 4) stops `start` with nothing created.
- Each other failure (no `gh`, not signed in, no network) is one `claim: warning: not synced with GitHub (<reason>)` line in the output, and the worktree is created or removed regardless.
- With an origin that is not on `github.com` the line is `claim: skipped (origin is not a GitHub repository)` and no call is made.

Tests: `scripts/agent-issue.test.mjs` and, for the worktree calls, `scripts/agent-worktree.test.mjs`. They use the dry run with recorded answers and an injected runner in place of `gh`, a fixed clock, and for the race the recorded comment list that both sessions read after posting; none makes a network call.

## Mutant time limit

`scripts/mutation-sweep.mjs` times each command's unmutated baseline run and stops a mutant run of that command after `min(--timeout, 3 x baseline + --margin)` seconds (`--timeout` default 900, `--margin` default 300). A mutant run stopped by this limit gets the verdict `timeout`, not `killed`. Tests: `scripts/mutation-sweep.test.mjs`.

---

## `staged-guard` — protected paths in a merge

[`scripts/ci/protected-paths.mjs`](../../../scripts/ci/protected-paths.mjs) judges a merge commit only on paths that differ from both parents (`git diff --cached` against `HEAD` and against `MERGE_HEAD`). The command, the rules for an ordinary commit and the exception for a release commit are in [the staged guard](../local-preflight.md#the-staged-guard).

For a generated file it looks for a changed source among the paths that differ from either parent. A branch that changed `src-tauri/src/ipc_contract.rs` and a `main` that changed `core/src/note.rs` leave every source equal to one parent, yet the regenerated `src/ipc.generated.ts` is accepted. A generated file whose own sources changed on neither side is refused. Freshness stays with `cargo xtask gen-ipc-contract --check`.

A `Cargo.lock` that differs from both parents is accepted in one of these cases:

- The dependencies of one `Cargo.toml` differ from both parents too.
- Each parent changed that lock or a dependency since their merge base, and at least one of them a dependency. When all of these changes come from one parent, the right result is the lock of that parent, so an edit is refused.
- The commit is a [lock-only advisory fix](../../engineering/dependency-policy.md), and lines added to `.agents/policy/advisory-lock-updates.txt` name every bumped package and version.

Tests: [`scripts/ci/protected-paths.test.mjs`](../../../scripts/ci/protected-paths.test.mjs).

## `staged-guard` — locked tests

[`scripts/ci/locked-tests.mjs`](../../../scripts/ci/locked-tests.mjs) enforces the [test-writer handoff](../../contributing/workflow/branching-and-implementation.md#test-writer-handoff). A non-merge commit of the branch (`origin/main..HEAD`, or `<base>..HEAD` with `--base`) locks each path its message names in a `Locked-tests: <a>, <b>` line. Entries are exact file paths from the repository root: a directory locks nothing. A branch with no such line locks nothing.

| | Without `--base` | With `--base`, which `preflight --merged` and so the merge gate run |
| --- | --- | --- |
| Refused | A staged change to a locked path, unless `IQLEB_TEST_WRITER=1` is set | A later non-merge commit of the branch that changes a locked path, unless its own message locks that path again |
| Merges | Only a path that also differs from `MERGE_HEAD` counts, so `main`'s own change to the file passes | A commit reachable from the base and a merge resolution are not judged |
| Missing history | A missing `origin/main` locks nothing | A failed `git log` is an error |

The guard stops a builder's accidental edit, not a deliberate one: a commit whose message names the path again, or a rebase that drops the line, unlocks it, and the reviewer reads the test diff. Tests: [`scripts/ci/locked-tests.test.mjs`](../../../scripts/ci/locked-tests.test.mjs).

---

## `node-script-tests`

The authoritative list of Node test suites checked by `xtask` lives in [`gates.md`](../gates.md#node-script-tests--testing-the-scripts-nothing-else-exercises).

## README conversion matrix

`cli/tests/readme_matrix.rs` (module of the `integration` binary) runs `iqleb formats --json` and parses the `Supported Conversions` table of `README.md`. It fails, naming each difference, when:

- a family row is missing;
- an input extension or output token is listed that the registry lacks, or is missing although the registry has it;
- the beta mark of an entry differs.

A mark means every route of the entry is beta (inputs: every route of the format; outputs: every route to that output within the family); entries with mixed tiers carry none. `*(read-only)*` and other annotations are ignored. Mutations checked: a renamed registry route, a dropped beta mark, a removed extension and a renamed family row each fail it.

## Fuzzing: compiled in CI, run locally

No workflow runs the fuzz targets: in a public repository its log and artifacts would publish crash inputs, which [`SECURITY.md`](../../../SECURITY.md) forbids.

- In CI, the `Rust checks` part of the `rust` job in `ci.yml` compiles every target through the preflight step `fuzzing-build`.
- Locally, `cargo xtask fuzz-smoke --minutes N` runs the targets under `-rss_limit_mb`, `-malloc_limit_mb` and `-timeout` from the committed seeds plus the cached conformance corpus. It minimizes crashes into `$IQLEB_FUZZ_ARTIFACTS` outside the repository and prints only counts and a generic crash class. A crash may be a memory-class finding, so it is reported privately, never in public text. The nightly routine is in [fuzz runs](../../engineering/fuzz-runs.md#local-smoke-routine).

`parquet_walk_diff` runs its bare decoder in a direct child with ASan's `hard_rss_limit_mb=2048` cap, so the shadow arena is not constrained by `RLIMIT_AS` and the target remains in smoke runs. The child reads pages only when the reader's page-header check admits them: the target tests the footer walk, which never looks at a page. The cap is fixed, while that check's budget follows free memory unless `IQLEB_MEMORY_BUDGET_MB` is set.

## Sweep operator cost

This section gives the extra sweep time of the current mutation operators compared with the smaller earlier set, measured on two heads of one Avro reader change.

Measured 2026-11-04 on one container (Intel Xeon @ 2.10GHz, 4 CPUs, Linux 6.18) with `CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0` and a scratch `CARGO_TARGET_DIR` removed before each head. `scripts/mutation-sweep.mjs` ran with `--root` on a worktree of each head, `--changed-since <merge base> --cmd 'cargo test -p iqleb-core --test integration -- avro' --fail-on-survivor`, one rustc at a time.

| Head | Mutants, earlier operators | Mutants, current operators | Killed | Survived | Wall time |
| --- | --- | --- | --- | --- | --- |
| Earlier head | 12 | 18 | 13 | 5 (`reuse.rs` lines 71 and 72 `wrapping_add`; the Array, Map and Union arms) | 2950 s |
| Final head | 12 | 18 | 17 | 1 (`reuse.rs:71` `saturating_add` to `wrapping_add`) | 3026 s |

- The survivors on the earlier head are the five that the added operators are meant to expose. The final head kills the three arm mutants and the line 72 `wrapping_add`; the line 71 `wrapping_add` still survives.
- The added operators give 6 more mutants on each head. A run, including the cargo build, took about 155 s (2950 s over the baseline plus 18 runs) to 159 s (3026 s over 19), so they add about 15.5 to 16 minutes to a head of this size. That figure includes the cold first compile in the average, so it is an upper bound.
- Two heads of a change to `core/src/read/parquet` have mutant counts from `--dry-run` only: 28 against 9 with the earlier operators, and 24 against 7. The `avro` filter never runs that code, so their sweep used `-- parquet`. The first sweep reached its 2 hour `watch-command` cap with no verdict recorded, and the second never started.
