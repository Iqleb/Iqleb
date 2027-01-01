# Changelog fragments

If your change is visible to someone who uses Iqleb, add **one file** here:

```
docs/changes/issue-<num>.md
```

Name new fragments for the GitHub issue number, for example `issue-253.md`.
Existing fragments with legacy task IDs keep their names; do not rename them
as part of the tracking migration. Follow the
[contributor workflow](../contributing/workflow.md) for issue and PR linking.
One file and one entry per issue; a batch branch (one PR that closes several issues) keeps one fragment per issue. When one commit closes several issues, describe each issue's behavior in its own fragment; `cargo xtask release-notes` refuses two fragments in the same category with the same description. Never edit `CHANGELOG.md` directly, and never
edit somebody else's fragment.

The rule covers the header of `CHANGELOG.md` too, so its link to the release
process keeps the path from before the docs moved. A short page at
that path, [docs/releases.md](../releases.md), sends readers on to
[docs/engineering/releases.md](../engineering/releases.md), which has the process.

## Why fragments instead of a changelog

A shared `CHANGELOG.md` is the most reliable way to make parallel branches
conflict: every branch appends to the same list, under the same heading, at the
same line, so every pair of branches collides and every merge is hand-resolved.
Fragments have no shared line and no shared file, so two branches that each add
one merge cleanly in either order. `CHANGELOG.md` is only written at release
time, by one command, on one branch.

## The format

```markdown
Category: Added

Reads gzip-compressed CSV directly, so `data.csv.gz` converts without unpacking
it first.
```

That is the whole format: a `Category:` line, a blank line, and one or two
sentences. A change for Rust callers of the library preview uses a `Library:`
line instead; see [Library fragments](#library-fragments).

**Category** is one of the six [Keep a Changelog](https://keepachangelog.com)
headings, and picking the right one is most of the work:

| Category | Use it for |
|---|---|
| `Added` | A capability that did not exist before — a new format, flag, or surface |
| `Changed` | Different behavior in something that already existed |
| `Deprecated` | Still works, but is going away; say what replaces it |
| `Removed` | Gone in this release |
| `Fixed` | Something that was broken and now isn't |
| `Security` | A vulnerability closed or a hardening measure |

**The sentences** are the part people actually read. Write them for someone who
converts files with Iqleb and has never seen this repository — what they can now
do, or what stopped going wrong. Not a commit log:

- Yes — "Converting a 2 GB CSV no longer loads it entirely into memory, so large
  files finish instead of failing."
- No — "Refactor `convert.rs` to stream row groups; extract `RowGroupWriter`."

Prose is joined onto one line when it renders, so hard-wrapping in your editor
is fine. Markdown inline formatting (`` `code` ``, links) works; lists and
headings do not — a fragment is one bullet.

## Library fragments

`iqleb-core` is also offered as a Rust library, as a preview with no stability
promise before 1.0. A change that a Rust caller of the crate sees gets a
fragment whose first line is `Library:` instead of `Category:`:

```markdown
Library: Removed

`iqleb_core::audio::open_au` is no longer public; nothing replaces it.
```

- The word after `Library:` is one of the same six categories.
- Write the sentences for someone who calls the crate from Rust: name the
  path, and say what to use instead when something is removed or renamed.
- Use one for a public path that is added, removed, renamed or moved behind
  the `unstable-api` feature, a changed signature or field, and a new enum
  variant, which breaks a caller that matches every variant. A change behind
  `unstable-api` alone needs none: those paths are not part of the preview.
- Name the file `issue-<num>.md`. When the same issue also changes something
  for people who convert files, that fragment keeps `issue-<num>.md` and the
  library one is `issue-<num>-library.md`, so each file is still one entry.

`cargo xtask release-notes` collects these fragments under one
`### Library (preview)` heading after the six category sections. Each bullet
starts with its category and ends with the file name in capitals,
`- Removed: <sentences> (ISSUE-<num>)` or `(ISSUE-<num>-LIBRARY)`, ordered by
category and then by fragment name. A release with no library fragment has no
such heading.

## Not everything needs one

Internal-only work — a refactor, a test, a CI tweak, a docs edit — has nothing
to tell a user, so it gets no fragment. If you can't write the sentence without
naming a file or a function, that's the signal. Skip it.

## What happens at release time

`cargo xtask release-notes` reads every fragment here, groups them under their
category headings, orders them by fragment name, and renders the section:

```sh
cargo xtask release-notes                                   # print it
cargo xtask release-notes --version 0.2.0 --write           # add it to CHANGELOG.md
cargo xtask release-notes --version 0.2.0 --from-changelog  # print CHANGELOG.md's section
```

In the release commit, the one the tag points at, `--write` adds the section to
`CHANGELOG.md` and the fragments are deleted, so the tagged tree holds its own
section and no fragments. The tagged release workflow (`.github/workflows/release.yml`) runs
`--from-changelog` and attaches that section to the GitHub Release as
`iqleb-changes.md`, so the change list is exactly what the fragments said. The
release text only counts the changes by kind (`--body`), because GitHub accepts
at most 125,000 characters there.
[Cutting a release](../engineering/releases.md#cutting-a-release) lists the
steps.

A few properties worth knowing:

- **Order is deterministic.** Categories print in Keep a Changelog order,
  followed by `Library (preview)`, and
  within a category, fragment names sort with numbers compared as numbers
  (`issue-2` before `issue-10`, and legacy `SEC-2` before `SEC-10`). The same
  fragments always render identically.
- **A malformed fragment fails the command.** An unknown category or a missing
  description stops the release rather than being quietly dropped — a silently
  missing changelog entry is worse than a loud failure. `cargo test -p xtask`
  checks the fragments in this directory, so a bad one is caught long before a
  tag.
- **This README is not a fragment** and is skipped, as is anything that isn't a
  `.md` file.
- **Fragments are consumed, not archived.** After `--write` folds them into
  `CHANGELOG.md`, delete them in the same release commit, keeping this README:
  `git rm -q -- 'docs/changes/*.md' ':!docs/changes/README.md'`. The tag build
  refuses a fragment left in the tagged tree, whose entry would be missing
  from the release's section or repeated in the next one.
- **`--write` refuses a version that has a section.** It exits 1 and changes
  nothing when `CHANGELOG.md` already has a `## [<version>]` section. Printing
  to stdout (no `--write`) is always safe to repeat.
