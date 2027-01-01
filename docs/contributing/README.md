# Contributing and agent workflows

[`workflow.md`](workflow.md) is for every contributor, though parts of it are for maintainers and their coding agents. The other pages are only for maintainers and their coding agents: merging, task briefs, withheld issues, cloud sessions and command timeouts. For local prerequisites and quickstart commands, see the root [`CONTRIBUTING.md`](../../CONTRIBUTING.md).

## Documents

| Document | What it covers |
|---|---|
| [`workflow.md`](workflow.md) | The contributor workflow: issue scoping, branching, testing, evidence and sweeps, developer commands, and delivery. It links a page for each topic. |
| [`merging.md`](merging.md) | What a merge in the private repository needs, and the optional batch tool. |
| [`merge-failures.md`](merge-failures.md) | Comparing a failing test command with a recorded baseline. |
| [`merge-lock.md`](merge-lock.md) | The courtesy lock between sessions that merge into `main`. |
| [`resolver-brief.md`](resolver-brief.md) | Task-prompt conventions and recurring rules for implementation sessions. |
| [`withheld-issues.md`](withheld-issues.md) | Policy for `(details withheld, see SECURITY.md)` tracking issues, and `scripts/ci/withheld-check.mjs`. |
| [`ai-context-ignore.md`](ai-context-ignore.md) | Tracked bulk data that `Read` deny rules keep out of Claude Code context, paths that are deliberately not denied, and the `agent-config-check` command that checks the list. |
| [`cloud-sessions.md`](cloud-sessions.md) | Unattended cloud sessions: environment differences, permission modes, REST-only GitHub access, and the rules for ending work without a person. |
| [`long-command-watch.md`](long-command-watch.md) | The launcher `scripts/watch-command.mjs` for long commands: its design, its stall and time limits, and how to use it. |
| [`hung-command-options.md`](hung-command-options.md) | Interpreter processes on Windows that hang on standard input, and the timeout wrappers that stop them. |
