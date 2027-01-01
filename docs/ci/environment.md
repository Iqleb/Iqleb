# CI environments and workflow maintenance

This page covers runner environments, toolchain configuration, dependency layers, workflow linting, and known boundaries of Iqleb's CI system.

For architectural overview, see [`README.md`](README.md). For gate definitions, see [`gates.md`](gates.md).

---

## `RUSTUP_TOOLCHAIN`, and why `setup-rust` exports it

The repository root defines a [`rust-toolchain.toml`](../../rust-toolchain.toml) pinning `channel = "1.100.1"`. Inside the repository, a toolchain file takes precedence over `rustup default`, so a workflow that installs a nightly or MSRV toolchain and then invokes `cargo` would still run `1.100.1`.

To ensure the requested toolchain is active, `.github/actions/setup-rust` exports:

```sh
echo "RUSTUP_TOOLCHAIN=$TOOLCHAIN" >> "$GITHUB_ENV"
```

The step passes the input in as the `TOOLCHAIN` variable of its `env:` block.

### Invariant on components

Exporting `RUSTUP_TOOLCHAIN` completely bypasses `rust-toolchain.toml`, including its `components` list. Any component that a job requires, such as `clippy` or `rustfmt`, must be declared explicitly in the action's `components` input. The `rust` job of `ci.yml` supplies both.

---

## Linux system dependencies in `setup-rust`

`.github/actions/setup-rust` installs the Linux packages in two tiers.

### Workspace libraries

`liblzma-dev` is installed on every Linux runner (`runner.os == 'Linux'`). `iqleb-core` depends on `liblzma`/`liblzma-sys`, so every crate that depends on `iqleb-core` links an XZ library.

`liblzma-sys` links the system `-llzma` only when `pkg-config` reports liblzma 5.8.0 or newer. Otherwise, and always on MSVC, it compiles its bundled xz 5.8 source. Because the package is always installed, narrowed jobs (`tauri-deps: "false"`) and full builds make the same choice on Ubuntu runners, without cache contamination.

### Tauri GUI libraries

`libwebkit2gtk-4.1-dev`, `libgtk-3-dev` and the other GUI packages are installed only when `inputs.tauri-deps == 'true' && runner.os == 'Linux'`. Only `src-tauri` (`iqleb`) links against the GTK and WebKit libraries. Jobs that build only `xtask` (`sparse-package`, `supply-chain`, `docs-lint`) pass `"false"`.

---

## Workflow lint

The `workflow-lint` job executes [actionlint](https://github.com/rhysd/actionlint) across `.github/workflows/`:

- It is installed at a pinned release tag (`v1.7.12`) through the Go proxy.
- It uses the `shellcheck` of the runner image to check the body of every embedded `run:` bash block.
- It checks workflow syntax and flag quoting that unit tests cannot exercise.

To run `actionlint` locally:

```sh
go install github.com/rhysd/actionlint/cmd/actionlint@v1.7.12
"$(go env GOPATH)/bin/actionlint"
```

In Windows PowerShell 5.1:

```powershell
go install github.com/rhysd/actionlint/cmd/actionlint@v1.7.12
& "$(go env GOPATH)\bin\actionlint.exe"
```

> [!NOTE]
> `actionlint` does not parse composite actions under `.github/actions/*/action.yml`. Scripts in composite actions must be checked manually with `shellcheck`.

---

## Adding a check

Put a new check in the layer that matches its blast radius:

| Check | Where it goes |
|---|---|
| A step that every Rust job should run | A step of `cargo xtask preflight`, which the `rust` job of `ci.yml` runs, such as `cargo build -p iqleb-core --features fuzzing` |
| A step for the frontend GUI | The `frontend` job in `ci.yml`, such as `pnpm test` or `pnpm build` ([details](#a-frontend-step)) |
| An independent CI check | A job of its own in `ci.yml` ([details](#an-independent-ci-job)) |
| A script that the classifier cannot tell when to run | A job without a `changes` gate, such as `node-script-tests`. Add it to the `needs:` array of `ci-ok`, but not to `$gates` |
| Setup that three or more jobs share | A composite action under `.github/actions/` |
| Fast local feedback | The fast preflight profile in `xtask/src/preflight/steps.rs` and `xtask/src/preflight/fast.rs`, which `.githooks/pre-commit` runs |
| A full local check | The full preflight profile (`cargo xtask preflight --merged`) |

Always execute `actionlint` before pushing changes to `.github/workflows/`.

### A frontend step

Add the `pnpm` script before `pnpm gui-smoke` in the `frontend` job, and at the same position in `FRONTEND_SCRIPTS` in `xtask/src/preflight/steps.rs`. The `frontend` step of the full preflight runs that list, and a separate `gui-smoke` step runs `pnpm gui-smoke`. An xtask test fails while the job and the preflight differ.

### An independent CI job

1. Gate the job on an output of the `changes` job.
2. Always add the job name to the `needs:` array of `ci-ok`. Without it, a failure does not block pull request merges.
3. Add the job and its output to the `$gates` map in `ci-ok`. Without it, `ci-ok` fails when the plan skips the job.

`scripts/ci/workflow-rules.test.mjs` fails while `ci-ok` and the jobs disagree.

---

## What CI does not cover

A green pipeline does not mean that every runtime environment is tested.

### Native desktop surfaces

File picker dialogs, drag-and-drop interactions and Windows Explorer shell menus require real desktop environments. See [`win11-testing-guide.md`](../platform/win11-testing-guide.md) and [`linux.md`](../platform/linux.md).

### The release workflow

`release.yml` is only partly tested. Two `workflow_dispatch` dry runs show what works:

- The run of 2026-12-05 built and packaged Windows and Linux, import-checked the Windows binaries and verified the `SHA256SUMS` of each job.
- The run of 2026-12-25 built, signed, notarized and verified the macOS deliverables and passed Linux. Its Windows build failed. The cause is fixed, but the fixed build has not run live.

These parts have not run live:

- the Windows signing steps, because no signing account is configured;
- the attestations;
- the `publish` job, which merges the builds into one manifest and, on a tag, creates the release;
- the NSIS installer steps, which come after the Windows build.

### Unsafe code

`unsafe` Windows API and COM code lives in these places:

- `src-tauri/shell-ext`, the Explorer COM extension;
- the Windows modules of `src-tauri/src` that `git grep -l unsafe -- src-tauri/src` lists;
- `replace_existing` (`ReplaceFileW`) and `move_noreplace` (`MoveFileExW`) in `core/src/claim/claimed.rs`, outside `src-tauri`.

The Windows runner compiles this code and runs its unit tests. No test reaches the `unsafe` calls in `packaged_menu.rs`, `shell/console.rs`, `shell/notify.rs`, `keyboard.rs`, or `commands/open/choose_app.rs`, and CI does not exercise Explorer COM DLL lifecycles. Changes require manual validation per [`win11-testing-guide.md`](../platform/win11-testing-guide.md).

Elsewhere, `unsafe` appears in these places:

| Place | Calls |
|---|---|
| `src-tauri/src/commands/announce.rs` | ATK and GObject on Linux |
| `src-tauri/src/finder_menu.rs` | `access` on Unix |
| `src-tauri/src/open_files.rs` | `getrlimit` and `setrlimit` on macOS, and on Linux in tests |
| `addon-runner/src/linux.rs` and `addon-runner/src/linux/` | The system calls of the Linux add-on sandbox |
| `core/src/address_space.rs` | glibc `mallopt` |
| `core/src/hangup.rs` | Two libc `signal` calls that keep an ignored SIGHUP ignored |
| `xtask/src/hostile_replay/spawn.rs` | Windows Job Objects, process and console calls; Unix `setrlimit`, `wait4`, `kill`; glibc `malloc_trim` |
| Test and benchmark helpers | Such as Linux `setrlimit` memory caps and allocation-tracking `GlobalAlloc` wrappers |

### Fuzzing

CI compiles the fuzz targets and runs none of them. A clean local `cargo xtask fuzz-smoke` shows that no panic escaped the error guards within its time budget. It does not certify that allocator aborts cannot occur.

`parquet_walk_diff` uses an ASan RSS cap in its direct child. Windows can compile the target but does not exercise the Linux nightly `cargo fuzz` runtime.
