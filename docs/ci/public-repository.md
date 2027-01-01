# The public repository and its CI

This page describes what CI runs in the public repository, `Iqleb/Iqleb`, and how to make, rehearse and launch that repository. The parts on the copy, the rehearsal and the launch are the project owner's checklist.

The public repository starts with one commit and without the old history. Until the launch all work stays in the private repository, where no job starts by itself and [merging](../contributing/merging.md) is local.

## What runs when

All of it is [`ci.yml`](../../.github/workflows/ci.yml), on free standard runners.

| Event | Rust | Other jobs |
| --- | --- | --- |
| Pull request | Linux: lints and static checks, and the tests that the change can affect | Those the changed files need, and always `Node script tests` and `Docs lint` |
| Merge queue | The same on Linux and Windows, on the merged result | The same as for a pull request |
| Push to `main` | Linux and Windows: every lint and build check, and every test in four parallel parts | All |

- `CI` is the one required check. A job that was skipped without the plan asking for it fails the check. An agent opens its pull request, turns on auto-merge (`gh pr merge <n> --auto --merge`) and stops; the merge queue does the rest.
- The [test map](test-map.md) chooses the affected tests. When it cannot judge a change, such as a new dependency, every test runs, which is much slower.
- `scripts/ci/test-shards.mjs` splits the full tests. A new test target joins the last part by itself.
- While one run on `main` is busy, only the newest later push waits, so one run can cover several merges.
- When the run on `main` fails, `Report main` opens an issue labeled `main-red`, and closes it when `main` is green again. The merge queue does not stop meanwhile.
- [`links.yml`](../../.github/workflows/links.yml) runs weekly.
- No workflow runs the fuzz targets, because its log and artifacts would publish crash inputs. The `Rust checks` job compiles them, and [fuzzing is local](../engineering/fuzz-runs.md#local-smoke-routine).

## Making the public copy

```sh
git fetch origin
node scripts/public-export.mjs ../iqleb-public --author "<name> <id+login@users.noreply.github.com>"
```

It copies `origin/main` into a new or empty folder as one commit and pushes nothing. `--commit <commit>` copies another commit. The author address must be a GitHub no-reply address.

In the copy:

- the address of the repository is the new one;
- in a Markdown page, a link to an issue, pull request, commit or run of the private repository is plain text;
- the `Live checks` line names `CI`, which switches the agent instructions from [local merging](../contributing/merging.md) to auto-merge.

The command stops and names the file when a file holds a key, a token, the owner's home folder or an e-mail address from the history. It searches the bytes as they are stored: it does not look inside compressed or encoded content, such as images and archives. A file that holds a zero byte and the fuzz seeds in `core/fuzz/corpus/` are searched too, but copied unchanged.

The command does not change the files or the history of the private repository, so it can be repeated at any time.

## Rehearsal

A rehearsal shows time, disk use and Windows results on hosted runners before anything is public. It uses the free minutes of the organization, so check first that its spending limit is $0.

1. Create a private repository `Iqleb/ci-rehearsal` and push a copy to it.
2. Start `CI` by hand under Actions. A manual run is the full one: every job on Linux and Windows. The merge queue is not available there, and the runners are smaller than the public ones.
3. Repair what fails in the private repository that the copy came from, not in the rehearsal copy. Delete `Iqleb/ci-rehearsal` afterward.

Two rehearsals on 28 and 29 December 2026, on the runners of a private repository, gave these times:

| Job | Linux | Windows |
| --- | --- | --- |
| Rust checks | 25 to 29 min | 54 to 68 min |
| Each of the four test parts | 23 to 48 min | 28 to 79 min |
| `frontend`, with the screen test | 35 to 40 min | - |

The first run took 96 minutes and about 8.5 machine hours. The fullest Linux disk kept 19 GB free.

A full run can find an outdated test on `main`. That is why nothing is announced before the first full run after the launch is green. Repair a `main` that is known to be red before making the launch copy.

## Launch

The project owner runs the launch.

### Before the launch

- Every open security issue is fixed, or the project owner has accepted it.
- The wanted pull requests are merged.
- On GitHub, under Settings, Emails, "Keep my email addresses private" and "Block command line pushes that expose my email" are ticked, and the no-reply address is set as `user.email` in git: the export protects only its own commit.
- The two forks that `Cargo.toml` pins, `orc-rust` and `resvg`, are public: open both while signed out of GitHub. Every build fetches them.
- The mailbox in `CODE_OF_CONDUCT.md` works. To check it, send it a message from an address outside the domain and see that somebody reads it.

### Launch steps

1. Stop merging in the private repository, make the [copy](#making-the-public-copy) and push it to `Iqleb/Iqleb`. That repository is still private and empty. Copy the labels: `gh label clone <private repository> --repo Iqleb/Iqleb`. GitHub drops a label that an issue form names and the repository lacks.
2. Make it public. At once switch on private vulnerability reporting, secret scanning with push protection, and approval for workflow runs of all outside contributors. Then check the two ways to report:
   - Open "New issue" with an account that has no write access: it shows the three [forms](../contributing/workflow/issue-selection.md#issue-forms) and GitHub's own link for security reports. If that link is missing, add one contact link to `SECURITY.md` in `config.yml`.
   - Send a test message with the topic Security through <https://iqleb.com/contact> and check that somebody reads it.
3. Import [`main.json`](../../.github/rulesets/main.json) under Settings, Rules, Rulesets, and tick "Allow auto-merge" under Settings, General.
4. Start `CI` by hand under Actions: the push of step 1 ran no job, because the repository was private. This first full run is the first to check this `main` on both systems: every Rust test on Linux and Windows, and the frontend, screen and script tests on Linux. Announce and release nothing before it is green on both. When it fails, repair `main` through a pull request and start `CI` again.
5. Run `cargo xtask test-map record --from-scratch` on Linux and merge the result ([what a recording needs](test-map.md)). The map names a commit of the old history, so until then every pull request runs every test.
6. Install the Claude GitHub App on the organization, so that cloud sessions reach the repository, and archive the private one.
7. Under Settings, Pages, set the source to "GitHub Actions", then start `Pages` by hand under Actions: it publishes the [website](../engineering/website.md).
8. Remove `merge-batch`, `merge-lock`, `public-export` and their documents, [with everything that uses them](#what-uses-the-removed-scripts). This is a good first pull request for the merge queue.

### What uses the removed scripts

| Part | Where it is used |
| --- | --- |
| The `guard-merge.mjs` hook, which reads the merge lock | `scripts/agent-hooks/`, `.claude/hooks/`, `.codex/hooks/`, `.claude/settings.json`, `.codex/hooks.json`, `xtask/src/agent_config_check/hooks.rs` |
| The tests of the scripts | `.github/workflows/ci.yml`, `xtask/src/preflight/steps.rs`, `docs/ci/gates.md` |
| `merge-batch.mjs` | `scripts/bench-merge.mjs` runs it, and `scripts/sweep-evidence.mjs` names its `revert` |
| The names of the scripts | `scripts/ci/pr-contract.mjs` and its test, `xtask/src/preflight/usage.rs`, `CONTRIBUTING.md` and pages under `docs/` |
| `merging.md` and `merge-lock.md` | `AGENTS.md`, the agent skills (`xtask/src/agent_skills/`) and other pages link to them |

### Before the first release

`release.yml` needs a `release` environment:

1. Create the environment and add its required reviewer.
2. Add its secrets after that, so that no workflow can read them unreviewed.
3. Bind the signing identity to the new address.

### Outside the repository

Three things outside the repository have to keep working:

- The `orc-rust` fork that `Cargo.toml` pins has to stay public. Every build fetches it, until `iqleb-orc-rust` is published.
- The `resvg` fork that `Cargo.toml` pins for `usvg` has to stay public too, until [the pin is removed](../engineering/dependency-policy.md#usvg-comes-from-a-fork).
- The mailbox in `CODE_OF_CONDUCT.md` has to reach somebody who reads it.

## Not covered

- Times on the larger public runners, the merge queue, `Report main` and cache sizes: a private repository cannot show them. The first days after the launch do.
- macOS, `closure-copies`, `independent-readers` and the mutation sweep.
- `pe-imports` first runs in the queue. Tests that only Windows compiles run in the queue when the test map picks them, and always on `main`.
- `docs-lint`, `conflict-markers` and `test-hygiene` read only the files or lines that a change touches, so they check pull requests and the queue, not `main`.
