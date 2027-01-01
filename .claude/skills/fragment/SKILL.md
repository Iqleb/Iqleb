---
name: fragment
description: Use to decide whether a task needs a release note and create the correct change fragment.
argument-hint: <issue-number>
disable-model-invocation: true
---
<!-- AUTO-GENERATED — do not edit by hand. Run `cargo xtask gen-agent-skills`. -->

# Write a change fragment

Read the actual diff (`git diff origin/main...HEAD` or the working tree
changes) and `docs/changes/README.md`. If the change is genuinely
user-visible, use the GitHub Issue number to create
`docs/changes/issue-<num>.md` in this form:

```markdown
Category: Added|Changed|Deprecated|Removed|Fixed|Security

One or two sentences for an Iqleb user, not a commit log.
```

A change a Rust caller of the `iqleb-core` library preview sees (a public
path added, removed or renamed, a changed signature, a new enum variant)
starts with `Library: <category>` instead of `Category:` and is written for
that caller. Name it `issue-<num>-library.md` when the issue also has a
fragment for people who convert files.

Choose the category by observable user impact. Pure refactors, tests, CI,
agent setup, and internal tooling need no fragment; say so instead of
inventing one. Never edit `CHANGELOG.md` directly — it's assembled from these
fragments by `cargo xtask release-notes`.
