# Concurrent work and hot files

Several issues can proceed in parallel when their edits are independent.
Record owned files, blockers, dependencies, and the linked branch or PR in each
[GitHub Issue](https://github.com/ahed-jneed/Iqleb/issues). Ownership is current
issue state, not a permanent assignment in this document.

## Files that need coordination

| Hot file | Why it is shared | How to avoid collisions |
|---|---|---|
| `src/App.tsx` | Shared frontend UI entry point | Prefer focused components and hooks; coordinate changes to the entry point before editing. |
| `cli/src/lib.rs` | Clap flags and generated CLI documentation | Serialize overlapping CLI interface changes and regenerate the related documentation together. |
| `core/src/convert.rs` and `core/src/convert/*.rs` | Conversion entry points, pipeline, temporary-output commit, and recovery loop | Agree on pipeline ownership and sequence overlapping changes through merged prerequisite PRs. |
| `.github/workflows/ci.yml` | Shared jobs and workflow dependencies | Keep additions focused, coordinate shared-job edits, and update `ci-ok`'s `needs:` list when jobs change; follow [CI architecture](../ci.md). |
| `src-tauri/src/lib.rs` | Desktop app initialization and shared module wiring | Prefer the existing modules under `src-tauri/src/`; coordinate any required app-initialization changes. |
| `core-formats/src/**` | Canonical format matrix used by every surface | Sequence overlapping format changes and regenerate every affected surface from the agreed matrix. |
| `core/src/read/mod.rs` | Reader dispatch and shared resource ceilings | Coordinate dispatch and limit changes so parallel reader work preserves one consistent resource policy. |
| `core/tests/integration.rs`, `cli/tests/integration.rs` | Test registries: every new test file adds a `#[path]` and `mod` line | Add your line at the end of the module list and merge main often. `.gitattributes` sets `merge=union`, so a local `git merge` keeps both sides; GitHub's server-side merge ignores merge drivers, so merge main locally before pushing. The compiler rejects a duplicate `mod` and a resurrected registration of a deleted file, so recheck deleted tests after merging. |
| `core/Cargo.toml` | `[[test]]` stanzas for `core/tests/integration.rs` and each standalone test binary (`autotests = false`) next to other manifest sections | An ordinary test file needs no stanza: register it in `core/tests/integration.rs` as the row above says. Add a stanza only for a standalone test binary, at the end of the `[[test]]` list, and merge main often. No merge driver applies because the file holds other sections; resolve adjacent additions by keeping both. |

## Coordination rules

1. Read the issue and its linked dependencies with `gh issue view` before
   starting. Inspect open issues and PRs for planned edits to the same hot
   files; a separate worktree does not prevent merge conflicts.
2. Give overlapping hot-file edits one active owner at a time. Record the
   sequence and blocking issue or PR in the affected issues. After a
   prerequisite merges, integrate current `origin/main` before continuing.
3. When a small shared-file edit is necessary, agree on its scope, keep the
   hunk minimal, and call it out in the PR. Avoid unrelated formatting,
   cleanup, and prose rewrites in shared files.
4. Use separate branches and worktrees for independent issues. Within a
   single issue, collaborating agents need explicit, disjoint file ownership
   and must preserve each other's edits.
5. New files under `core/fuzz/`, `bench/`, `core/tests/`, `docs/`, or `xtask/`
   often work well in parallel. These are lower-conflict areas, not blanket
   permission to edit shared helpers, generators, manifests, or indexes at
   the same time.

Keep `README.md` and `CONTRIBUTING.md` edits to the paragraphs made stale by
the change. Add user-visible release notes as independent
`docs/changes/issue-<num>.md` fragments instead of editing `CHANGELOG.md`.
See the [contributor workflow](../contributing/workflow.md) for issue and PR
conventions.
