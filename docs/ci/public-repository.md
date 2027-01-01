# The public repository and its CI

This page describes what CI runs in the public repository, `Iqleb/Iqleb`, its release environment, and what outside its files has to keep working.

The repository starts with one commit and without the old history.

## What runs when

All of it is [`ci.yml`](../../.github/workflows/ci.yml), on free standard runners.

| Event | Rust | Other jobs |
| --- | --- | --- |
| Pull request | Linux: lints and static checks, and the tests that the change can affect | Those the changed files need, and always `Node script tests` and `Docs lint` |
| Merge queue | The same on Linux and Windows, on the merged result | The same as for a pull request |
| Push to `main` | Linux and Windows: every lint and build check, and every test in four parallel parts | All |

- `CI` is the one required check. A job that was skipped without the plan asking for it fails the check. An agent opens its pull request, turns on auto-merge (`gh pr merge <n> --auto --merge --match-head-commit <reviewed sha>`) and stops; the merge queue does the rest.
- The [test map](test-map.md) chooses the affected tests. When it cannot judge a change, such as a new dependency, every test runs, which is much slower.
- `scripts/ci/test-shards.mjs` splits the full tests. A new test target joins the last part by itself.
- While one run on `main` is busy, only the newest later push waits, so one run can cover several merges.
- When the run on `main` fails, `Report main` opens an issue labeled `main-red`, and closes it when `main` is green again. The merge queue does not stop meanwhile.
- [`links.yml`](../../.github/workflows/links.yml) runs weekly.
- No workflow runs the fuzz targets, because its log and artifacts would publish crash inputs. The `Rust checks` job compiles them, and [fuzzing is local](../engineering/fuzz-runs.md#local-smoke-routine).

## Open launch steps

These steps are for the project owner:

- Run `cargo xtask test-map record --from-scratch` on Linux and merge the result ([what a recording needs](test-map.md)). The map names a commit of the old history, so until then every pull request runs every test.
- Archive the private repository in which Iqleb began.

## The release environment

`release.yml` needs a `release` environment:

1. Create the environment and add its required reviewer.
2. Add its secrets after that, so that no workflow can read them unreviewed.
3. Bind the signing identity to the new address.

## Outside the repository

These things outside the files of the repository have to keep working:

- The `orc-rust` fork that `Cargo.toml` pins has to stay public. Every build fetches it, until `iqleb-orc-rust` is published.
- The `resvg` fork that `Cargo.toml` pins for `usvg` has to stay public too, until [the pin is removed](../engineering/dependency-policy.md#usvg-comes-from-a-fork).
- The mailbox in `CODE_OF_CONDUCT.md` has to reach somebody who reads it. So does the topic Security of <https://iqleb.com/contact>.
- The rules of `main` are imported from [`main.json`](../../.github/rulesets/main.json) under Settings, Rules, Rulesets. GitHub does not read later changes to the file. "Allow auto-merge" under Settings, General, has to stay on.
- Private vulnerability reporting, secret scanning with push protection, and approval for workflow runs of all outside contributors have to stay on.

## Not covered

- macOS, `closure-copies`, `independent-readers` and the mutation sweep.
- `pe-imports` first runs in the queue. Tests that only Windows compiles run in the queue when the test map picks them, and always on `main`.
- `docs-lint`, `conflict-markers` and `test-hygiene` read only the files or lines that a change touches, so they check pull requests and the queue, not `main`.
