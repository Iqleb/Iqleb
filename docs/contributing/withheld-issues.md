# Withheld issues

A withheld issue is one whose title ends `(details withheld, see SECURITY.md)`. This page says what may be public about such an issue and describes the script and the hooks that check it.

A withheld issue exists because the defect lets a hostile input cost far more time or memory than the input is worth, and a public recipe would be a public attack ([SECURITY.md](../../SECURITY.md), [resolver brief, rule 19](resolver-brief.md#rule-19-bound-the-loops-before-a-decode)). Issues, PR bodies and comments are cached and indexed. Editing a leak afterward does not recall it, so the text is right the first time.

## The marker

The one wording is `(details withheld, see SECURITY.md)` at the end of the title. A PR, change fragment or comment about a withheld issue says `details withheld, see SECURITY.md` once. That is also what turns [`scripts/ci/withheld-check.mjs`](../../scripts/ci/withheld-check.mjs) on for that text.

The script checks a text that has the marker words or a reference to the root `SECURITY.md`: bare, after `./`, `../` or `/`, or in a GitHub `/blob/<ref>/` link. A file of that name inside another directory, such as `docs/security/security.md`, does not count. Text with neither is not checked, unless `--withheld` is given.

A withheld issue carries the labels `type:bug`, `area:backend`, `area:security`, `security:withheld` and `found-by-agent` ([labels](workflow/issue-selection.md#labels)), and notes that reproduction details are held privately under [SECURITY.md](../../SECURITY.md).

## What may be public

An issue body, PR body, change fragment, test name and review comment about a withheld issue may state only:

- the reader and the function;
- the defect class in one phrase, such as "super-linear work on a file-controlled count";
- the acceptance criterion as a step counter compared at N and at 8N (rule 19 of the resolver brief);
- the fix commit.

## What may not be public

- Input sizes, ratios, timings, memory figures and limit values.
- A "reproduced" or "measured" claim that carries a measurement.
- Field, record or part names that form the trigger, and the shape of a crafted input, including generator snippets and byte-level layouts.
- A mechanism-level root cause precise enough to rebuild the input. Name the class, not the path the input takes through the code.
- The same data in a title, a label, a test name, a fixture name or a commit message.

A test that needs a hostile input builds it from a seeded `mockdata` family named for the reader, not for the trigger.

## Private disclosure channel

Recipes, measurements and root-cause detail are handled exclusively through the private vulnerability reporting channel in [SECURITY.md](../../SECURITY.md), never in public issues, PR bodies, comments, or commit messages.

A follow-up finding on a withheld issue gets its own private report or withheld tracking issue with the marker, never a public sentence naming the trigger mechanism.

## The script

```text
node scripts/ci/withheld-check.mjs --text <file|-> [--withheld]
```

Pipe the draft of an issue or a comment through the script before you post it. `--text -` reads standard input, and `--withheld` checks a text that does not have the marker. The script makes no network call. The modes that the hooks use are under [Before the first push](#before-the-first-push) and have the same exit codes.

| Exit code | Meaning |
|---|---|
| 0 | Nothing is reported, or the text is not checked |
| 1 | At least one line or name is reported |
| 2 | Usage error, or the script cannot read the text or run Git |

For a checked text it prints `line <n>: <line>` on standard error for each line that holds:

- a number with a size, time or ratio unit, or an `N-fold` figure;
- `RSS` with a number;
- `reproduced` or `measured` with a number;
- `crafted`;
- a generator snippet;
- a hex constant or a number of five or more digits.

An issue reference such as `#<number>` is not a number.

### Lines the script skips

Preflight summary step lines (`PASS  fmt  (4.8s)`) are skipped. So are the Evidence field lines that `cargo xtask pr-evidence` writes, but only in their exact shape:

- `- Host: <uname -sr>, <n> CPUs, euid <n>`, with a Linux, Darwin, FreeBSD, MINGW, MSYS or CYGWIN system name and a numeric release, or `(unavailable)`;
- `- Head: <sha>`;
- `- Tree: <sha>`;
- `- Base: <sha> (origin/main, merged: yes)` or `(preflight base, origin/main <sha> not merged)`;
- `- Base lag: <n> commits, <n> overlapping files (...)`.

The same figures anywhere else, or with extra words on the line, are still reported.

### Limits

The script is a pattern filter, not a proof. A clean result does not make a sentence safe, and the author still reads the text against the lists above.

`scripts/ci/pr-body-check.mjs` runs it on the PR body and prefixes each defect with `withheld:`. The script reads only the text it is given, so a PR body that never says the marker but closes a withheld issue is not checked. Say the marker.

## Before the first push

The policy also holds in the worktree, so a leak is refused before it is committed ([gates](../ci/gates/pr-and-script-gates.md#withheld-hooks)).

### The worktree flag

The task prompt of a withheld issue starts the worktree with `node scripts/agent-worktree.mjs start <issue> <slug> --withheld`, which sets the same flag as `node scripts/ci/withheld-check.mjs --mark`.

The flag is the file `git rev-parse --git-path iqleb-withheld` names. It belongs to that worktree, is never tracked and is removed with the worktree. `--unmark` removes it by hand.

### The deny list

The deny list is the file `git rev-parse --git-path iqleb-withheld-deny` names. It holds one word per line and ignores letter case; `#` starts a comment line. The resolver writes it from the private brief and never commits it.

### The commit message hook

`.githooks/commit-msg` runs `withheld-check --text` on the message when the flag exists, or when the message says `details withheld`, and refuses the commit with the offending lines.

### The pre-commit hook

`.githooks/pre-commit` runs `withheld-check --names --staged` when the flag exists. It reads only the added lines and added paths of the staged diff, in paths with `tests`, `.test.`, `fixtures` or `mockdata`:

- every added `fn <name>`, `test("<name>")` or `it("<name>")`;
- every added path.

It refuses a name with digits next to a size, time or ratio unit (`_64_mib`, `_5_s`), a hex constant, a run of five digits or a word of the deny list. A name like `seeded_family_reads` is not refused.

In a merge the check skips a name that a merged commit has at the same place, when that commit is in a branch of `origin`, so a name that came from main is not refused. A local branch that was never pushed there is still checked in full.

### When the hooks do not check

The hooks fail open: with no flag and no marker words, or a missing or crashing script, a commit is unchanged, and `git commit --no-verify` skips them. Without `node`, `commit-msg` lets the commit through but `pre-commit` refuses it. They are a pattern filter like the script, not a proof.
