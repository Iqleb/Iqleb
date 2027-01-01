# Resolver brief

This page is for a resolver session, which implements an issue, and for the orchestrator that writes its task prompt. It lists the fields of a task prompt and the rules that a resolver gets wrong when it is not told them.

Attribution, `CHANGELOG.md`, `Cargo.lock`, generated files, comments, test placement and branch naming are in `AGENTS.md`, the `task`, `pr-ready` and `finish` skills and the hooks. A task prompt links them and does not restate them.

A task prompt for an audit or hunter run links [Audit and hunter runs](workflow/branching-and-implementation.md#audit-and-hunter-runs) for the cap, the grouping rule and the run report. It starts the run on the open `release-blocker` issues before any new finding.

## Task prompt fields

- The issue number, and the sibling issues or PRs that run in parallel.
- For a fork PR, the open fork PRs that run in parallel. The orchestrator runs `node scripts/fork-merge-check.mjs` on their heads before the first of them merges.
- The files the resolver may touch, the files it must not touch, and the hot files from [concurrency-and-hot-files.md](../architecture/concurrency-and-hot-files.md) that apply.
- The decision rules already made, so the resolver does not ask.
- For a withheld issue, the start of the worktree with `node scripts/agent-worktree.mjs start <issue> <slug> --withheld`. The resolver writes the words of the private brief to the deny list ([withheld issues](withheld-issues.md#before-the-first-push)).
- Reproduction first: the command or measurement that shows the issue's claim.
- The evidence expected:
  - narrow test runs, or the comment-only classifier output;
  - the differential and the mutation table when they apply, with each mutant `not run` until the resolver runs the sweep;
  - for a reader PR, rules 12 to 17 below, and for a pre-flight, rule 19.
- The merge: after the independent review the resolver turns on auto-merge ([verify and deliver](workflow/verification-and-delivery.md#verify-and-deliver)).
- The shape of the final message: PR number and URL, shas, check result, files changed, and out-of-scope findings as numbered issues.
- The head freeze: after `REVIEW_READY` at sha S the branch is frozen until the review of S is posted. A push needs a new `REVIEW_READY`.

## Rules a resolver gets wrong when not told

Other pages refer to these rules by number. Rules 2, 7 and 8 live in the `finish` and `pr-ready` skills and `pr-body-check`.

The rules that name PR body sections describe an older body. A new PR follows [PR body](workflow/verification-and-delivery.md#pr-body). `pr-body-check` takes a body as new when it has a `Behavior and scope`, `Falsifying scenario` or `Risks and coverage gaps` heading. The names translate as follows:

| Older body | New body |
|---|---|
| Siblings under `Where else` | `Behavior and scope` |
| The commands of `Claims` | `Falsifying scenario` |
| `Not exercised` | `Risks and coverage gaps` |
| Run lines and digests (rules 3 and 13) | None. The resolver runs a reader's differential and corpus replay before the merge |

### Rule 1: reproduce before editing

Reproduce on `origin/main` before editing. If the issue's claim, counts or proposed fix are stale, say so in the PR under "Re-scoped" and fix the real problem.

Use `Refs`, not `Closes`, unless every criterion is met. Give each unmet or re-scoped criterion a numbered issue labeled `status:needs-owner`. Never drop or rewrite a criterion: only the owner does, and the owner's answer on that issue settles it ([closing rules](workflow/verification-and-delivery.md#closing-rules)).

### Rule 3: compare the old and the new behavior

A behavior change gets a `scripts/diff-run.mjs` old-versus-new run that also covers inputs the issue does not name ([differential evidence](workflow/evidence-and-sweeps.md#differential-evidence)).

A reader PR runs this command and quotes its `new refusals: N` line:

```sh
node scripts/diff-fixtures.mjs --base-ref origin/main --damaged 1 --fail-on-new-refusal
```

- The command makes two dev builds in one shared target directory. On Windows the base builds in a target directory of its own.
- With `--fail-on-new-refusal` it exits 1 on a new refusal or a timeout.
- Every new refusal it lists is either removed or named in the PR as a refusal the issue asks for.
- A change to arithmetic, buffer sizes or timing adds a `--profile release-fast` run and pastes its digest next to the dev one.

The same command also replays the `valid_shapes` corpus of valid files at format limits ([valid-shapes.md](../engineering/valid-shapes.md)). Generate it, then add `--corpus "$DIR"`:

```sh
uv run --project tools/mockdata python -m mockdata corpus valid_shapes --seed 1 --count 36 --scale ci --out "$DIR"
```

`$DIR` is outside the checkout. In PowerShell, use `"$env:DIR"` or a literal path.

A change to a reader also replays the pinned public conformance corpus ([conformance-corpus.md](../engineering/conformance-corpus.md)) and quotes its digest in the PR.

A PR that reports 50 or more generated inputs uses or adds a `mockdata corpus` family and pastes its `corpus <family> seed S count N digest <hex>` line next to the `diff-fixtures` digest. A reviewer regenerates with the printed seed and compares both digests ([seeded generated corpora](workflow/evidence-and-sweeps.md#seeded-generated-corpora)).

### Rule 4: mutate every new or changed branch

Every new or changed branch gets a `scripts/mutation-sweep.mjs` mutation. Each survivor gets a test or a written equivalence reason ([mutation sweeps](workflow/evidence-and-sweeps.md#mutation-sweeps)). Run:

```sh
node scripts/mutation-sweep.mjs --changed-since origin/main --cmd '<the narrowest test command that covers the changed code>' --fail-on-survivor
```

Paste the `mutation-sweep-v1` block from the tool's output, never retyped, because a reviewer can replay it with `--verify-body`.

`pr-body-check` requires the block for a Rust diff (`--rust`) in any body, and for a [high-risk path](../ci/gates/pr-and-script-gates.md#risk) in a new body. It refuses a body without a block that parses and holds a `killed`, `survived` or `timeout` entry. A retyped table or a prose sweep line is not enough. A diff where a sweep makes no sense says `Mutation sweep: not applicable - <reason of at least 20 characters>` instead.

The generated sweep covers deleted statements, `if` guards, `!`, min/max and constants, match arms and arm guards, `|` alternatives, `saturating_*`, `div_ceil` and `.max(<number>)`. Hand-written mutants are for swapped arguments, indices and cache keys, dropped multipliers and multi-line shapes. They are added to the generated sweep, not a replacement for it.

### Rule 5: register a new test target

A new `[[test]]` target in `core/Cargo.toml` also goes into `CORE_TEST_TARGETS` in `scripts/ci/classify-changes.mjs` in the same commit ([registration](../ci/gates/ci-jobs.md#registration--core-test-targets-in-the-classifier)).

### Rule 6: a red test the change did not cause

Run it once on a clean `origin/main` worktree, give its full test id in the PR, and leave it alone unless the issue is about it.

### Rule 9: conflicts in generated files

A conflict in a generated file is resolved in its hand-written source, then regenerated with its `cargo xtask gen-*` command, never hand-merged. `docs/reference/cli.md` is hand-written ([trying a merge](workflow/developer-commands.md#trying-a-merge)).

When free disk is short, run `cargo xtask clean --agent`, then `export CARGO_INCREMENTAL=0` (`$env:CARGO_INCREMENTAL = "0"` in PowerShell) ([Low disk](workflow/developer-commands.md#low-disk)).

### Rule 10: prove a code move

A change that moves code (a split) runs `node scripts/move-proof.mjs` and pastes its block. If it moves `#[cfg(windows)]` or `#[cfg(unix)]` code, the preflight summary must show `PASS  other-platform`, not `SKIP` ([proving a code move](workflow/evidence-and-sweeps.md#proving-a-code-move)).

### Rule 11: manifest changes need Linux tests

A PR that changes `Cargo.lock` or a `Cargo.toml` runs the Linux lib tests on a Linux host and quotes the result. A Windows preflight alone is not evidence for it. Run one of:

- `cargo xtask merge-check --tests`, which selects the whole workspace for a dependency change;
- `cargo test --workspace --lib`.

### Rule 12: equivalent mutants and ordered output

A mutation survivor is called equivalent only with both of these:

- a stated input class for which both versions give the same output;
- both versions run on three inputs outside that class, with the outputs pasted.

A mutant that removes or flips a guard (`if`, `.min`, `sort`, `<=`/`<`) is not accepted as equivalent without a test that fails when the guard is deleted or the order reversed. The PR names the test beside each such survivor.

A `HashMap` or `HashSet` iteration that reaches output is sorted, and a test encodes twice in one process and compares the bytes.

### Rule 13: run the evidence on the final code head

The mutation sweep, the differential and the corpus replay run on the final code head, each with the `Run on (<kind>)` or `<Name>: not applicable` line that `pr-body-check` requires ([pr-body-check](../ci/gates/pr-and-script-gates.md#pr-body-check)).

Pipe `git diff --name-only origin/main...HEAD` into `node scripts/ci/pr-body-check.mjs --body <file> --head <sha> --files -` to print `stale <kind> evidence`.

A body with `MOVE PROOF: IDENTICAL` derives no run, mutation-table or `Where else` requirement from `--files`: a pure move adds no branch to mutate and no defect to search siblings for.

### Rule 14: test each limit on both sides

Each new comparison against a limit (`>`, `>=`, `<`, `<=`, `min`, `max`) has two tests, one at the limit and one at the limit plus one. The PR names both beside the mutant that flips the operator.

### Rule 15: choose a refusal sentence from a fact

A refusal sentence is chosen from a typed error variant or a byte-level fact about the file, never by searching a message that can hold a file, sheet, part or column name.

For each new refusal:

- one test names a file, sheet, part or column with the words of another Iqleb sentence;
- one test feeds a valid file with trailing bytes, an unsupported-but-legal feature and a cut multi-byte character, and expects the old result.

An error that carries an operating-system code (`os error N`, `EIO`, `ENOSPC`, `EACCES`) is never mapped to a damaged-file sentence. One test makes the read fail with a real I/O error (a directory, a FIFO or `/dev/full`) and expects the old sentence.

### Rule 16: check a size from the file before allocating

Every `Vec::with_capacity`, `vec![0; n]`, `reserve` or `read_exact` into a buffer whose size `n` comes from the file follows a check of `n` against the remaining bytes or the memory budget. A memory charge covers every copy the reader makes of the declared size, names cloned per record included.

Prefer the `Budget` helpers (`charged_vec`, `charged_read_exact`, `charged_repeat`) in `core/src/read/guard/budget.rs` to a hand-written check; see [Charging a size read from a file](../engineering/large-files/5-size-reads-pdf-and-workarounds.md#charging-a-size-read-from-a-file).

`cargo xtask alloc-lint` fails a new raw site with no allowlist entry and an entry that matches no site ([the alloc-lint check](../ci/local-preflight.md#the-alloc-lint-check)). The PR therefore lists the sites it adds to or removes from `.agents/policy/alloc-lint-allowlist.txt`.

A pure move of code only changes the path of its entries. Run `cargo xtask alloc-lint --rewrite-moves` and commit the rewrite instead of editing the allowlist by hand. It never rewrites an edited line or an ambiguous snippet, and `merge-check` fails when it would rewrite.

### Rule 17: back absolute statements with a test

A sentence in the PR, the docs or a code reply that says a branch is unreachable, a figure is an upper bound or exact, or a list covers every type, names the test or fixture that fails when it is false.

| Statement | Proof |
|---|---|
| A branch is unreachable | It is removed only after a test fed three inputs of the shape it guards passed on the old code |
| A figure is a bound | A fixture at the largest size that still converts, with peak memory measured against the figure |
| A list covers every type | A differential file for each logical and physical type the changed reader maps (Parquet INTERVAL, DECIMAL, UUID, INT96 among them). A rewritten function is re-run on that matrix |

### Rule 18: every name in a doc or Where else exists

Every path, function and issue number a doc or the `Where else` section names exists at the head, and "the table below" is followed by a table in the same diff.

`docs-lint` ([documentation gate](../ci/gates/ci-jobs.md#docs-lint--the-fast-documentation-gate)) and `pr-body-check --root .` ([pr-body-check](../ci/gates/pr-and-script-gates.md#pr-body-check)) print the misses. They also print an issue number no source names and a `see "<heading>"` that names no heading. A `REVIEW` line is an unproven number to look up.

An identifier of another project is written without backticks, since only backticked tokens are checked. An issue number of another project is written in backticks.

### Rule 19: bound the loops before a decode

A changed function that runs before a decode or a budget refusal (a pre-flight, guard, validator or dimension scan) gets a `Loop bounds` list in the PR. It holds one `<fn>: O(<file counts>)` line per loop or lookup whose count comes from the file. Find them with:

```sh
rg -n 'for |while |\.iter\(\)|\.contains\(|\.position\(|\.find\(|\.any\(|\.retain\(' <changed files and pre-boundary callees>
```

A product of two file counts is removed, or has a test that reads a `#[cfg(test)]` step counter ([ci.md](../ci.md#elapsed-time-bounds-in-tests)) at N and at 8N file items and asserts `steps(8N) <= 8 * steps(N) + c`. The PR quotes both values, and the test fails on the quadratic form. A "linear" sentence names the test.

A recipe for a path still super-linear goes in a private report ([SECURITY.md](../../SECURITY.md)), never into a PR, issue, comment or doc; see [withheld issues](withheld-issues.md).

### Rule 20: run the selfcheck before REVIEW_READY

`REVIEW_READY` quotes the last line of `node scripts/ci/resolver-selfcheck.mjs --body <file> --no-evidence` run after the last push. A later push repeats the run ([resolver selfcheck](../ci/gates/pr-and-script-gates.md#resolver-selfcheck)).

- A survivor is `test: <id>` or `equivalent: <input class>` with three `outside:` inputs separated by `;`. A survivor with neither is a finding.
- Each sentence the script prints as `REVIEW` has a `## Claims` bullet with the command that fails if it is false.
- A reviewer may have to run a `Claims` command offline on Windows. A result from Linux, macOS, WSL, `gh` or the web goes under `## Not exercised` with its host and date. The script fails a `Claims`, `Where else`, `Falsifying scenario` or `Tests` bullet that names one.
- For every `match` or enum whose arms the diff touches, the PR names one test per touched arm or says why the arms share a path. The script prints each added arm in a source file as a `REVIEW` item.

### Rule 21: run narrow Rust tests through xtask

Narrow Rust test runs go through `cargo xtask test`, never `cargo test -p`: the first `-p` run costs 187 to 314 s and another copy of the dependency graph. `-p` is the fallback only on a host without the GTK and WebKit libraries ([narrow Rust test runs](workflow/testing-and-placement.md#narrow-rust-test-runs)).

Two runs typed by hand may keep `-p`:

- `cargo test -p xtask` in a tooling-only PR. The preflight runs the same tests for a docs and tooling diff, but in the feature set of its own build ([the narrowed `test` step](../ci/gates/ci-jobs.md#documents-and-the-narrowed-test-step));
- `cargo test -p iqleb-formats`, a crate with no default dependencies.

### Rule 22: replay damage on a changed reader

A PR that adds or changes a reader runs `cargo xtask damage-replay --format <format>` on its fixtures and records the seed, the digest line and the count of `VALUE CHANGE` lines. A new one is a finding unless the offset is proven to lie inside a data value ([damage replay](../engineering/stability/status-and-replays.md#damage-replay)).

### Rule 23: record producers of valid files

A PR that fixes a refusal of a valid file adds the (producer, format) pair that wrote it to `tools/mockdata/mockdata/corpus/producers.py` and `scripts/corpus/producers.expected.json`, or changes its entry from `refused` to `converts`. It records the `cargo xtask producer-replay` line for that producer.

A PR that adds a refusal runs the command and names every pair that changed ([producer replay](../engineering/stability/status-and-replays.md#producer-replay)).

### Rule 24: read back a body that holds an exclamation mark before a bracket

A PR body or comment that holds a `!` directly before `[` (a regex lookahead `(?![`, a Rust `vec![`, a Markdown image) is read back after every post.

The GitHub MCP write tools of hosted sessions (`add_issue_comment`, `update_issue_comment` and the PR-body write) remove every `!` that stands before `[` once one such `![` has a `]` later in the same paragraph. Five probe writes lost it each time that held, and kept every `!` when no `]` followed. A sixth kept the JSON escape that the `sed` command of this rule writes. `gh pr edit --body-file` kept the `!`.

Check and read back:

```sh
grep -n '!\[' <body-file>
gh api repos/Iqleb/Iqleb/pulls/<n> --jq .body > <posted-file>
diff <body-file> <posted-file>
node scripts/ci/pr-body-check.mjs --body <posted-file> --head <sha> --root .
```

In Windows PowerShell 5.1, `>` writes UTF-16LE with a BOM, and `[System.IO.File]::WriteAllText` resolves relative paths against `[Environment]::CurrentDirectory` instead of `$PWD`. Use:

```powershell
Select-String -Path <body-file> -Pattern '!\['
[Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)
$posted = gh api repos/Iqleb/Iqleb/pulls/<n> --jq .body
[System.IO.File]::WriteAllText((Join-Path $PWD "<posted-file>"), ($posted -join "`n"), [System.Text.UTF8Encoding]::new($false))
Compare-Object (Get-Content -Encoding UTF8 <body-file>) (Get-Content -Encoding UTF8 <posted-file>)
node scripts/ci/pr-body-check.mjs --body <posted-file> --head <sha> --root .
```

For a comment, read `repos/Iqleb/Iqleb/issues/comments/<id>` instead.

- No `grep` match means the defect cannot touch the text.
- When the post is intact, the `diff` shows only the footer the hosting platform appends.

On a lost `!`, a session with an authenticated `gh` reposts byte for byte with one of these commands and reads back again:

```sh
gh pr edit <n> --body-file <body-file>
gh api -X PATCH repos/Iqleb/Iqleb/issues/comments/<id> -F body=@<body-file>
```

`gh pr edit` fails in a cloud session, whose proxy rejects GraphQL ([GitHub access](cloud-sessions.md#github-access)).

A session without an authenticated `gh` never retypes the text. Every reader parses the `mutation-sweep-v1` block as JSON, so this command writes the same entries with no `![` in the block, and the read-back `pr-body-check` passes:

````sh
sed -i '/^```mutation-sweep-v1$/,/^```$/ s/!\[/\\u0021[/g' <body-file>
````

For byte-for-byte text, that session posts `base64 -w0 <body-file>` in a fenced block of a `WALL:` comment, for a session with `gh` to decode with `base64 -d` and post.

### Where else in an older body

A PR with a `.rs` diff (`--rust`) or a reader diff (`--readers`, a diff under `core/src/read` or `iqleb-image/src`) and an older body has a `## Where else` section naming the sibling readers searched for the same defect. `pr-body-check` checks it, and `--files` turns both flags on from the changed paths.
