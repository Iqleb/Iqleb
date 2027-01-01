Closes #<n>

<!--
Closes needs every acceptance checkbox of the issue met. Otherwise write
Refs #<n> and add a "Left undone" section with an issue number for each open one.
Write no sha, full test log or Evidence section.
Outside contributors who used an AI tool: say under "Behavior and scope" which
tool and for which part, and show under "Falsifying scenario" the command you ran
and the lines of its output that show the result.
-->

## Behavior and scope

<!--
What now behaves differently, for whom, and what the change leaves alone. For a
defect: its cause, and the other readers, commands and platforms it could reach.
-->

## Falsifying scenario

<!--
The input, command or steps that would show this change is wrong, and the result
that would show it. Name the test that covers it.
-->

## Risks and coverage gaps

<!--
What could break, and what was not run: platforms, tests, real devices.
`none, because <reason>` is an answer; a bare none is not.

Add a part below only when it applies. `scripts/ci/pr-body-check.mjs`, which is
not a CI job, asks for the ones the changed paths need.
- "Native manual evidence": src-tauri, Windows-only code or packaging. What was
  run on which system, or `not run: <reason>`.
- "Independent fixtures": a reader. The file and the program that wrote it.
- "Tests changed": an existing test expects something else now. Which and why.
- Negative control, for Rust and high-risk paths: the `mutation-sweep-v1` block
  that the sweep printed, or the words Mutation sweep, a colon,
  `not applicable - ` and a reason of 20 characters or more.
- Differential, for conversion code outside the readers: the command to replay
  (docs/contributing/workflow/evidence-and-sweeps.md), or the word
  Differential, a colon, `not applicable - ` and such a reason.
-->
