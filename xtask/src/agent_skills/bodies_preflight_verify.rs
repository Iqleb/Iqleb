pub(super) const BODY_PREFLIGHT: &str = r#"
# Run preflight

First classify the merged branch from the repository root:

```sh
node scripts/ci/comment-only.mjs --base origin/main --merged
```

When it accepts, retain its output as the sole evidence and stop. It recognizes
a strict supported prose-comment diff; do not run functionality checks, builds,
typechecks, manual tests, or a broad audit. When it rejects, run:

```sh
cargo xtask preflight --merged <optional repeated --skip step>
```

An implementation session does not run it for a merge, which needs only the
affected tests on the merged result (`docs/contributing/merging.md`). When a
change needs every test, run it once,
last, after the independent review, the mutation sweep and the merge of
`origin/main`
(`docs/contributing/workflow.md#one-check-of-the-merged-tree-run-last`).

If `--merged` refuses because `origin/main` is not merged into `HEAD`, fetch
and merge it once, then rerun (`docs/ci.md#integrating-originmain`). Do not remove the flag merely to
obtain a pass. If any step fails, fix the cause and rerun the whole command
unless the user explicitly requested a narrower diagnostic.

The typecheck and frontend steps run alongside the Cargo steps; their output
is held back and printed under `=== node lane output ===` after the Cargo steps
finish, so look there for a failure in one of them. `node-script-tests` and
then `gui-smoke` run after both lanes.

Its clippy step passes `--all-targets`, as does CI. The pre-commit hook runs
the fast profile, which passes the flag only for the crates a staged `.rs`
file belongs to, so a lint like `clippy::items_after_test_module` in a crate
you did not touch can pass the hook and still red preflight on a file your
branch never touched. Check `git diff origin/main -- <file>`
before assuming it's your regression — an empty diff means it's pre-existing
and will red the next preflight too until fixed.

A cold run rebuilds the whole dependency graph more than once and peaks
around 20GB of disk, above the 11GB one worktree's built `target/`
occupies — see `$ci-precheck` for why. Check free space before a
from-clean run.

Run a narrow Rust test as `cargo xtask test --test <binary> -- <filter>`
(`cargo xtask test --no-run` warms the set), never `cargo test -p`: it adds the
preflight's own arguments, so it reuses the artifacts the preflight builds.
Two runs typed by hand may keep `-p`: `cargo test -p xtask` in a tooling-only
PR, which the preflight itself runs for a docs and tooling diff, and
`cargo test -p iqleb-formats`, a crate with no default dependencies.

When it passes, reproduce the block headed
`=== preflight summary — paste this into the PR body ===` exactly, including
per-step timings. Paste that block into the PR body or provide it to the
reviewer without paraphrasing, dropping skips, or substituting a stale run.
A failed `test` step lists up to 20 failing test names per test binary under
`FAIL  test` (`failed: <binary>::<name>`, then `+N more` when truncated, or
`no failing test names found` for a compile error or timeout); check that list
against a clean `origin/main` before calling the failure pre-existing.
Read [`docs/ci.md`](../../../docs/ci.md#current-actions-status) for the current
Actions status and whether this local evidence substitutes for a CI checkmark.
"#;

pub(super) const BODY_SKILLS_REFRESH: &str = r#"
# Refresh the agent setup

Run this periodically — monthly, or after a Claude Code or Codex version
bump — to keep this repo's skills and per-vendor configuration aligned with
current official guidance.

1. Fetch each vendor's current official docs. This repo's own
   `.claude/README.md` and `.codex/README.md` each keep a primary-references
   section with the canonical URL list — follow that list rather than
   duplicating it here. Look for new or deprecated frontmatter fields, schema
   changes, and changes to permission, hook, or worktree behavior.
2. Diff the repo's configuration against that guidance: on the Claude side,
   `.claude/agents/*.md` and `.claude/settings.json` (validate against its
   `$schema`, then run `/doctor`); on the Codex side, `.codex/config.toml`,
   `.codex/hooks.json`, and `.codex/agents/*.toml` (record `codex --version`,
   run `codex doctor` and `codex features list`). Confirm every
   `.agents/skills/*/SKILL.md` still has only `name` and `description` in
   frontmatter, one trigger sentence under 120 characters, and that
   `cargo xtask gen-agent-skills --check` is clean.
3. Update only stale setup facts: deprecated fields, new recommended fields,
   changed URLs or version references. Keep shared Git, docs, verification,
   and learning policy aligned across vendors without copying a vendor-specific
   field into the wrong format.
4. Run `cargo xtask preflight`, `node .claude/hooks/smoke.mjs`, and
   `node .codex/hooks/smoke.mjs` to confirm nothing broke, then inspect the
   final diff. When agent files change, record in the PR what was checked by
   hand and by whom.

Never rewrite historical branch records, application code, or unrelated
documentation while doing this.
"#;

pub(super) const BODY_TASK: &str = r#"
# Start a scoped task

Each `gh` command below is one way to reach GitHub; without `gh`, do the same
through your GitHub tooling.

1. Use `node scripts/agent-issue.mjs next` (the `status:ready` queue, which
   only the coordinator marks) to find work; take no issue it does not list.
   If no issue number or explicit task scope is supplied, ask which issue to
   take; do not choose ownership silently. GitHub Issues are the source for
   active work; do not recreate a local task registry. File an issue found
   mid-task with `node scripts/agent-issue.mjs file`, which searches for
   duplicates first and leaves the issue for the coordinator's intake.
2. Read the issue with `gh issue view <num> --comments`, including scope,
   acceptance criteria, dependencies, and current ownership. Read
   `docs/contributing/workflow.md`, `docs/architecture/product-boundaries.md`,
   and `docs/architecture/concurrency-and-hot-files.md`.
3. Check related open issues, `gh pr list --state open`, and `git branch -a`
   for overlapping ownership or an existing implementation. Confirm the
   issue is not already landed or blocked by a human-only dependency. Stop
   and report a real conflict. If no tool can reach GitHub, state which facts
   cannot be verified; do not infer current ownership from archived plans.
4. A local session runs
   `node scripts/agent-worktree.mjs start <num> <short-slug>`, which fetches
   `origin`, claims the issue on GitHub (it stops when the issue is taken,
   and warns and goes on when GitHub cannot be reached), creates the worktree
   `<repo>-issue-<num>` on `feature/issue-<num>-<short-slug>` from
   `origin/main`, and records the session as its owner. The session then works in that worktree. A session
   without `CLAUDE_CODE_SESSION_ID` or `CODEX_SESSION_ID` adds `--owner <id>`
   with an id unique to it. If offline, `start` stops at the fetch: create
   that worktree and branch by hand with `git worktree add -b` from the local
   `origin/main`, state that the base may be stale, and remove the worktree
   by hand after the merge, since `finish` refuses any worktree that `start`
   did not create. A hosted session whose environment assigns a branch keeps
   that branch instead, names `#<num>` in the PR title, and claims the issue
   itself with `node scripts/agent-issue.mjs claim <num>` (`--dry-run`
   without `gh`; `docs/contributing/workflow.md#choose-and-scope-an-issue`).
   Exit 4 means the issue is taken: stop and report it.
5. Never choose an AI tool, vendor, model, or agent name as a branch prefix;
   only an environment-assigned branch may carry one.
6. Restate the issue's acceptance criteria before editing.
7. Stay within issue scope. Record adjacent findings in a separate GitHub
   Issue when authorized, or report them for follow-up. Before filing, search
   open and closed issues for the exact error or refusal text and for the main
   file path, and comment on a match instead of filing; a duplicate is closed
   with the `duplicate` reason pointing at the original, never as completed.
   Use
   `docs/changes/issue-<num>.md` for user-visible changes and `Closes #<num>`
   or `Refs #<num>` in the implementing PR per
   `docs/contributing/workflow.md#closing-rules`; file a numbered issue for
   every unmet or re-scoped criterion (labelled `status:needs-owner`) and every
   adjacent finding.
8. A change to a reader (`core/src` input adapters) also replays the pinned
   public conformance corpus with `node scripts/corpus/run.mjs`; see
   `docs/engineering/conformance-corpus.md`. The PR body carries no digest.
9. A fix for a defect lists under `## Behavior and scope` of the PR body the
   other readers, commands, surfaces (CLI, desktop, piping) and platforms the
   same defect could reach, each fixed in the PR or filed with its issue
   number, or says why there are none
   (`docs/contributing/workflow.md#pr-body`). A defect class that returns a second time
   gets one class issue per `docs/contributing/workflow.md#defect-classes`.
10. Run narrow Rust tests as `cargo xtask test --test <binary> -- <filter>`,
   not `cargo test -p`, which builds a second feature set. Two runs typed by
   hand may keep `-p`: `cargo test -p xtask` in a tooling-only PR and
   `cargo test -p iqleb-formats`
   (`docs/contributing/workflow.md#narrow-rust-test-runs`).
"#;

pub(super) const BODY_UPDATE_DOCS: &str = r#"
# Update documentation from evidence

Treat the current tree and live systems as the source of truth. Never copy a
claim from another document without checking the mechanism it describes.

Delegate a substantive sweep to Codex's `docs_truth` agent, or Claude's
`docs-truth` agent, so the claim-checking and noisy searches run in a fresh
context. Handle a small, obvious update directly, then review the resulting
diff either way.

Skip that delegation when the diff is documentation-only — every changed path
is prose (`scripts/ci/classify-changes.mjs`'s `docs_only`) — or when the
merged-branch comment-only classifier accepts it. `docs-lint` and the
classifier respectively cover those cases. Only continue when the diff
includes a classifier-rejected non-doc change that could have invalidated a
documentation claim, or the user explicitly asked for an audit.

1. Inspect `git diff --name-status` plus the relevant code, tests, generated
   files, configuration, and docs. Identify only claims made false, incomplete,
   or newly necessary by the change.
2. Read the root and applicable nested `AGENTS.md`, the target document, and
   `docs/README.md`. Follow ownership and historical-record rules.
3. Make the smallest coherent update. Update commands, examples, paths,
   behavior, limitations, and setup. Keep `.codex/README.md`, `AGENTS.md`, and
   `.claude/README.md` aligned when a shared agent workflow changes.
4. Add or remove the `docs/README.md` index entry when a document is added,
   moved, or removed. For a user-visible change, add the correctly named
   `docs/changes/issue-<num>.md` fragment. Never edit `CHANGELOG.md` or the
   historical `docs/archive/roadmap.md`; GitHub Issues track current work.
5. Verify links and paths. Run examples or inspect their implementation. Check
   time-sensitive claims against the live source and include a recheck date.
6. Review for contradictions, unsupported promises, duplicated guidance,
   accidental broad rewrites, and missing fragments.

Report changed documents, supporting evidence, and anything unverified. If no
documentation needs changing, explain why instead of creating cosmetic edits.
"#;

pub(super) const BODY_VERIFY: &str = r#"
# Independently verify work

1. Identify the target branch, commit, or PR and the base (normally
   `origin/main`). Do not switch or overwrite the user's active checkout.
2. Prefer a fresh, isolated worktree. If the current surface cannot place a
   subagent in that worktree, keep verification read-only in the current
   tree or start the whole verification chat in a worktree; state the
   limitation.
3. Verify from a fresh context given only the target and raw artifacts, not
   the author's intended conclusion. Codex spawns its `verifier` subagent; on
   Claude this skill already runs as the forked `reviewer` in
   independent-verification mode.
4. Inspect the actual diff and look first for unfinished deliberate
   mutations, temporary bypasses, or comments claiming a revert that the
   tree contradicts.
5. Run `node scripts/ci/comment-only.mjs --base origin/main --merged` first.
   Its accepted output establishes the limited supported-comment classification;
   otherwise re-run the command that proves each factual claim, including
   `cargo xtask preflight --merged` when its merged-tree precondition holds.
6. Check scope and acceptance criteria against the issue, ownership
   against `docs/architecture/concurrency-and-hot-files.md`, and the required
   `docs/changes/issue-<num>.md` fragment.
7. A reader change must carry the corpus replay digest from
   `node scripts/corpus/run.mjs` in its PR body
   (`docs/engineering/conformance-corpus.md`); re-run it when the claim matters.

Return CONFIRMED, REFUTED, or UNVERIFIABLE for each material claim with exact
commands and evidence. Do not modify source, stage, commit, reset, or clean
the target checkout.
"#;
