# CI pipeline architecture

This page covers the shape of the CI pipeline: its jobs and files, the caches, concurrency, permissions and third-party actions. The other pages in this directory specify the gates and describe how to run the checks.

The entry point is [`docs/ci.md`](../ci.md):

- [Current Actions status](../ci.md#current-actions-status) states which checks are live. It is authoritative.
- [Solo-maintainer PR policy](../ci.md#solo-maintainer-pr-policy) holds the PR merge rules for the solo maintainer.

## Pages in this directory

| Document | Purpose |
|---|---|
| [`ci.md`](../ci.md) | Canonical entry point, current Actions status, and solo-maintainer policy. |
| [`gates.md`](gates.md) | Hub for CI job gates (`gates/ci-jobs.md`) and PR/script gates (`gates/pr-and-script-gates.md`), and the `node-script-tests` gate. |
| [`public-repository.md`](public-repository.md) | What runs on pull requests, in the merge queue and on `main`, the release environment, and what outside the repository has to keep working. |
| [`local-preflight.md`](local-preflight.md) | Local preflight checks: `staged-guard`, `other-platform`, `network-crates`, `pe-imports`, and `alloc-lint`. |
| [`test-map.md`](test-map.md) | The recorded test map and `--affected`: how the tests that a change can affect are chosen. |
| [`sweep-benchmark.md`](sweep-benchmark.md) | Capturing and comparing full sweeps: named test inventories, timings and host pressure. |
| [`host-resources.md`](host-resources.md) | Disk budgets, sandbox resources, build job parallelism, test lanes, the Windows linker, and the builds that preflight steps share. |
| [`solo-maintainer-policy.md`](solo-maintainer-policy.md) | Solo-maintainer merge policy, `pr-evidence`, `--carry-test`, `merge-check`, and test timing output. |
| [`environment.md`](environment.md) | Runner environments, toolchains (`RUSTUP_TOOLCHAIN`), system dependencies, `actionlint`, where to add a check, and coverage boundaries. |

---

## Shape

```
pull_request ─┐
push: main   ─┼─> changes ─┬─> rust (matrix: system × part) ─────┬─> ci-ok
merge_group  ─┤            ├─> frontend ────────────────────────────┤
dispatch     ─┘            ├─> sparse-package ──────────────────────┤
                           ├─> workflow-lint ───────────────────────┤
                           ├─> msrv (ubuntu + windows) ─────────────┤
                           ├─> supply-chain ────────────────────────┤
                           ├─> python-mockdata ─────────────────────┤
                           └─> docs-lint ───────────────────────────┤
node-script-tests (no changes-job gate; always runs) ───────────────┘
```

`ci-ok`, which GitHub shows as `CI`, is [the one required check](gates/ci-jobs.md#ci-ok--the-required-check).

After `ci-ok`, a push to `main` also runs `main-red`, which [opens or closes the issue about a red `main`](public-repository.md#what-runs-when).

[CI on the public repository](public-repository.md) describes what runs on each event. [Current Actions status](../ci.md#current-actions-status) owns what runs automatically.

The pipeline is split across six workflow files and three layers:

| Layer | Files | Holds |
|---|---|---|
| Orchestrators | `benchmark-hosted.yml`, `ci.yml`, `links.yml`, `pages.yml`, `release.yml` | Triggers, concurrency, permissions, the job graph and the steps of the jobs that only one workflow needs. |
| Reusable workflows | `benchmark-rust.yml` | A whole job, parameterized. [The benchmark](#hosted-benchmark) calls it. |
| Composite actions | `.github/actions/{setup-rust,setup-node,windows-sdk}` | The repeated step blocks: system deps, toolchains, caches, SDK discovery. |

The number of jobs that need a component determines its layer:

- A step block needed by three or more jobs is extracted into a composite action.
- A complete job that another workflow calls is a reusable workflow.
- Single-use jobs remain inline where they are immediately visible.

The `rust` job of `ci.yml` runs `cargo xtask preflight` for the lints, builds and static checks on every event, and for the affected tests of a pull request or a merge-queue run. On a push to `main` and on a manual dispatch, `scripts/ci/test-shards.mjs` runs every test in four parts instead of the affected tests.

MSRV has its own job for two reasons:

- `rustfmt` and `clippy` pinned to an older toolchain fail for reasons unrelated to compiler floor compatibility.
- A dedicated `cargo check` costs far less than a full multi-tool matrix.

The frontend, sparse-package and MSRV jobs remain inline in `ci.yml`.

### Hosted benchmark

`benchmark-hosted.yml` compares the CI jobs of two revisions. Only the
project owner starts it, and it has not run yet. `base` and `head` are full
SHAs on a branch of this repository; the commit of a fork is refused.

Every suite starts with the `guard` job, which checks the inputs and classifies
the diff, and ends with the `report` job. Both run on `ubuntu-latest`.

| Suite | Jobs between them | Where they run |
| --- | --- | --- |
| `bridge` | The light jobs: docs lint, Node suites, frontend | `ubuntu-latest` |
| `self-hosted` | Rust on `base` and on `head` | Owned runners named by `runner_labels`, which must include `self-hosted` |
| `public` | The light jobs, and a cold Rust job on `base`, then a warm one on `head`, on Linux, Linux with disk reclaim and Windows | Hosted; refused while the repository is private |

The summary of the `report` job has the queue time, run time and seconds per
step of every other job.

A run fails in these cases:

- Two Rust jobs of one revision and one OS list different tests.
- A Rust job starts with an `iqleb` or `xtask` artifact already built.
- The warm job restores nothing from the cache of the cold job.

---

## Caching

GitHub Actions caches are managed via `Swatinem/rust-cache` across discrete buckets:

| Bucket (`shared-key`) | Filled by | Holds |
|---|---|---|
| `checks`, `tests` | `ci.yml` | Dependencies of the root workspace, as the lints and as the tests build them |
| `msrv` | `ci.yml` | `cargo check` artifacts, built by the MSRV toolchain |
| `sparse-package` | `ci.yml` | `xtask` + its dependency crates (Windows build) |
| `supply-chain` | `ci.yml` | `xtask` + its dependency crates (Linux build). The bucket is separate from `sparse-package` because the OS differs |
| `docs-lint` | `ci.yml` | `xtask` + its dependency crates (Linux build), only when `release_fragments` triggers `cargo xtask release-notes` |
| `release-windows`, `release-linux-24.04`, `release-macos`; `release-linux` for `publish` | `release.yml` | Release-profile artifacts |
| `bench-<run>-<attempt>-<os>-<reclaim>` | `benchmark-rust.yml`, public suite only | Debug test build of one benchmark run |

Pull requests and the merge queue only restore a cache, so they do not fill the 10 GB limit. Every other run of `ci.yml` and `release.yml` saves one, and the runs on `main` save the caches that pull requests restore.

Separate keys prevent debug and release artifacts from evicting each other, as neither profile benefits from the other's cache.

The Windows release build keeps its intermediate files in `C:\b`, outside the cached `target` folder, so its dependencies compile again in every run.

### The role of `push: main`

Actions caches are scoped to a branch, and a lookup falls back to the default branch (`main`). A cache written by a `pull_request` run would land in the scope of that PR, where no other PR could read it, so builds would start cold on every branch. Only a run on `main` publishes a cache that every branch can read.

A run on `main` also checks the merged tree. Some incompatibilities between branches, such as one PR adding an output format while another updates format scripts, do not show in the run of either PR and only surface after the merge.

---

## Concurrency

- `ci.yml` groups runs per PR (`github.event.pull_request.number`, falling back to `github.ref`). It cancels a run in progress only for `pull_request`. A run in progress on `main` is never canceled, so that it can publish the cache and check the merged tree.
- `release.yml` sets `cancel-in-progress: false` unconditionally. Canceling the `publish` job while it uploads leaves a broken, half-published release tag.

---

## Permissions

Every workflow follows the principle of least privilege:

- `benchmark-hosted.yml`, `ci.yml`, `links.yml`, `pages.yml`, and `release.yml` begin with empty top-level permissions (`permissions: {}`). Each of their jobs declares only the exact token scopes it requires, such as `contents: read` for checkout. `ci-ok` requests no scopes, because it only inspects upstream job statuses.
- `benchmark-rust.yml` declares `contents: read` at the top level instead, and its one job inherits that scope rather than declaring its own. A called workflow never gets more than its caller grants, and stating the scope keeps the file safe to call from anywhere.

`release.yml` grants `contents: write` only to the `publish` job, which creates the release. The `windows`, `linux`, `macos` and `publish` jobs have these scopes:

| Scope | Used for |
|---|---|
| `id-token: write` | OIDC tokens for the Sigstore signing certificates of the build provenance attestations and, in the `windows` job, for the Azure login of Azure Trusted Signing |
| `attestations: write`, `artifact-metadata: write` | Storing the cryptographic provenance records against the artifacts |

The scopes are set per job, because GitHub Actions does not support step-level permissions.

### Windows Authenticode via Azure Trusted Signing

Windows binary signing uses Azure Trusted Signing (rebranded Azure Artifact Signing at GA) rather than a stored `.pfx` certificate file:

- `azure/login` performs an OIDC exchange, so no long-lived credential is stored.
- Seven non-secret identifiers (Entra tenant/client/subscription IDs, and the Trusted Signing account name, endpoint, certificate profile name and certificate subject) are read as `secrets.*` and belong on the `release` GitHub Environment; `release.yml`'s header lists them.
- Access is restricted via federated credentials bound to the repository's `release` GitHub Environment.
- The `windows` job's `environment: release` line stays commented out until Azure Trusted Signing is set up. Until it is uncommented, the job reads none of the environment's secrets and its OIDC subject doesn't match the federated credential, so it can't sign. See [How signing is wired](../engineering/releases.md#how-signing-is-wired).
- Environment scoping ensures secrets and signing access are readable only by authorized jobs and can require human approval gates.

### macOS Developer ID and notarization

The `macos` job names `environment: release` and reads seven Apple secrets from it. The certificate goes into a temporary keychain that the job deletes. See [macOS signing](../engineering/releases/macos-signing.md).

---

## Third-party actions

The pipeline uses few third-party GitHub Actions, to limit external dependencies and supply-chain exposure:

| Action | Reason |
|---|---|
| `Swatinem/rust-cache` | Accurate Cargo cache key derivation and target directory pruning across platforms. |
| `pnpm/action-setup` | Official pnpm action; reads `packageManager` directly from `package.json` to maintain a single source of truth. |
| `taiki-e/install-action` | Prebuilt binaries for `cargo-deny`, `cargo-auditable`, and `cargo-cyclonedx`, so that no run compiles them from source. |
| `astral-sh/setup-uv` | Official `uv` action; downloads and configures the Python interpreter required by `tools/mockdata` without requiring a separate `setup-python` action. |
| `azure/login` | Exchanges the release `windows` job's OIDC token for an Azure login, so Windows signing needs no stored client secret. |
| `azure/artifact-signing-action` | Signs the release executables, the shell-extension DLL, and the sparse package inside Azure's HSM, so the signing key never reaches the runner. |
| `lycheeverse/lychee-action` | Runs the lychee link checker for `links.yml`'s sweep of `docs/`, `README.md`, and `CONTRIBUTING.md`, external URLs included. |
| `actions/attest-build-provenance` | Sigstore keyless signing and GitHub attestations API integration for verifiable build provenance. |
| `actions/*` | Official first-party GitHub actions (`checkout`, `upload-artifact`, etc.). |

`.github/actions/setup-rust` invokes `rustup` directly instead of using an action such as `dtolnay/rust-toolchain`. `rustup` is pre-installed on GitHub runner images and needs only a few shell lines, and no third-party action gets access to the workflow token for it.

Every action from another repository is pinned to a full commit, with its release in a comment, because a tag can be moved to other code. Dependabot (`.github/dependabot.yml`) updates both, and `scripts/ci/workflow-rules.test.mjs` refuses a tag.
