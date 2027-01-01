---
name: update-docs
description: Use when a change may make documented behavior, commands, paths, setup, examples, or status stale.
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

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
