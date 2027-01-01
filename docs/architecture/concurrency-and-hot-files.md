# Concurrent work and hot files

This page lists the files that many changes share and says how contributors coordinate edits to them.

Several issues can proceed in parallel when their edits are independent. Record owned files, blockers, dependencies, and the linked branch or PR in each issue. Ownership is the current state of an issue, not a permanent assignment on this page.

## Files that need coordination

| Hot file | Why it is shared | How to avoid collisions |
|---|---|---|
| `src/App.tsx` | Shared frontend UI entry point | Prefer focused components and hooks; coordinate changes to the entry point before editing. |
| `cli/src/lib.rs` | Clap flags and generated CLI documentation | Serialize overlapping CLI interface changes and regenerate the related documentation together. |
| `core/src/convert.rs` and `core/src/convert/*.rs` | Conversion entry points, pipeline, temporary-output commit, and recovery loop | Agree on pipeline ownership and sequence overlapping changes through merged prerequisite PRs. |
| `.github/workflows/ci.yml` | Shared jobs and workflow dependencies | Keep additions focused, coordinate shared-job edits, and update `ci-ok`'s `needs:` list when jobs change; follow [CI architecture](../ci.md). |
| `src-tauri/src/lib.rs` | Desktop app initialization and shared module wiring | Prefer the existing modules under `src-tauri/src/`; coordinate any required app-initialization changes. |
| `core-formats/src/**` | Canonical format matrix used by every surface | Sequence overlapping format changes and regenerate every affected surface from the agreed matrix. Register a format with one line in its family's block of `input_formats!` or `output_formats!` and its rows in the family module ([how](decisions/family-scaffolding-and-route-options.md#registering-a-format-one-table-line)), so slices in different families do not conflict. |
| `core/src/read/mod.rs` | Reader dispatch and shared resource ceilings | Coordinate dispatch and limit changes so parallel reader work preserves one consistent resource policy. |
| `core/tests/integration*.rs` and the `tests/integration.rs` of `cli`, `iqleb-image` and `xtask` | Every new test file adds a `#[path]` and a `mod` line | Do not edit them by hand; see [Test registries](#test-registries). |
| `core/Cargo.toml` | `[[test]]` stanzas (`autotests = false`) next to other manifest sections | Add a stanza only for a standalone test binary; see [Test stanzas in `core/Cargo.toml`](#test-stanzas-in-corecargotoml). |
| `docs/reference/formats/tabular/refused-inputs.md` | Refusals that several tabular readers share, in one section per kind of refusal | Edit only the section that your refusal belongs to, or add a section for a new kind. The refusals of a single reader belong on that reader's page under `docs/reference/formats/tabular/`, which the section "Refusals of one reader" links to. |

### Test registries

A test registry is a `core/tests/integration*.rs` file, or the `tests/integration.rs` of `cli`, `iqleb-image` or `xtask`. `core` has eight registries ([which one to use](../contributing/workflow/testing-and-placement.md#core-test-binaries)).

- To register a test, add the file and run `cargo xtask gen-test-registry`.
- After a merge or a conflict in a registry, run the command again instead of resolving by hand. It refuses a file that holds conflict markers (`unrecognised registry line`), so first take either side of the whole file.
- `.gitattributes` sets `merge=union`, so a local `git merge` keeps both sides. GitHub's server-side merge ignores merge drivers, so merge `main` locally before pushing.
- When GitHub calls the PR `dirty` only because of `merge=union`, merge locally and do not retry the API merge ([rule](../contributing/workflow.md#trying-a-merge)).
- The compiler rejects a duplicate `mod` and a registration of a deleted file that a merge brought back, so check deleted tests again after merging.

### Test stanzas in `core/Cargo.toml`

The manifest holds one `[[test]]` stanza for each of the eight `core` registries and for each standalone test binary.

- An ordinary test file needs no stanza: register it as described in [Test registries](#test-registries).
- Add the stanza of a standalone test binary at the end of the `[[test]]` list, and merge `main` often.
- No merge driver applies, because the file holds other sections. Resolve adjacent additions by keeping both.

## Coordination rules

1. Read the issue and its linked dependencies with `gh issue view` before starting. Inspect open issues and PRs for planned edits to the same hot files. Compare [claim follow-ups](../contributing/workflow/issue-selection.md#from-claim-to-handoff) and PR file lists against planned paths, including files absent from `origin/main`. Check remote branches with `git ls-remote --heads origin` for work pushed before a PR. Repeat before expanding scope or pushing.
2. Give overlapping hot-file edits one active owner at a time. Record the sequence and blocking issue or PR in the affected issues. After a prerequisite merges, integrate current `origin/main` before continuing.
3. When a small shared-file edit is necessary, agree on its scope, keep the edit minimal, and call it out in the PR. Avoid unrelated formatting, cleanup, and prose rewrites in shared files.
4. Use separate branches and worktrees for independent issues. Within a single issue, contributors who work together need explicit, disjoint file ownership and must preserve each other's edits.
5. New files under `core/fuzz/`, `bench/`, `core/tests/`, `docs/`, or `xtask/` often work well in parallel. These are lower-conflict areas, not blanket permission to edit shared helpers, generators, manifests, or indexes at the same time.

### When two issues touch the same path

Suppose that both branches plan to add a file named `empty_parts.rs` under `core/tests/geodata/`. Compare the expected results first. For the same regression, link the existing test work and drop the duplicate. For different cases, choose distinct names that describe each case and record them on both issues. Check the parent `mod.rs` too. Agree which branch adds its entry first. For a generated registry, use the generator named in [Test registries](#test-registries).

If the expected results disagree, link the competing assertions on the issues and resolve the intended behavior before changing either test. Continue on disjoint files. Leave the other branch to its author. Coordinate changes to shared jobs or gates on the linked issue or PR before editing them.

After integrating a prerequisite, inspect the combined diff for lost or duplicate entries. Run the [narrow tests](../contributing/workflow/testing-and-placement.md#narrow-rust-test-runs) for both cases and confirm each actually ran. A successful filter that selected zero tests proves neither case. For a new defect, first add the ignored regression, run it explicitly to confirm the failure, then enable it with the fix. Keep all [delivery checks](../contributing/workflow/verification-and-delivery.md).

Keep `README.md` and `CONTRIBUTING.md` edits to the paragraphs made stale by the change. Add user-visible release notes as independent `docs/changes/issue-<num>.md` fragments instead of editing `CHANGELOG.md`. See the [contributor workflow](../contributing/workflow.md) for issue and PR conventions.
