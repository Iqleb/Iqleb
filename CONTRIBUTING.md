# Contributing to Iqleb

To report a problem, suggest something or ask a question you don't need this
page: see [Support](.github/SUPPORT.md).

## Your first change

1. Fork the repository, clone your fork and create a branch from `main`. Any
   branch name works in a fork.
2. Install the [prerequisites](#prerequisites), then run `pnpm install`,
   `cargo fetch --locked` and `git config core.hooksPath .githooks`. The hook
   checks each commit; the first commit of code compiles the workspace. The
   fetch gets the dependencies of every platform, which some tests read offline.
3. Make the change with a test. Add no comments to code or tests: put a reason
   that a reader needs on a page under `docs/`. The `///` texts that become
   command-line help are not comments in this sense. For a defect, the test fails
   without the fix. After you add a Rust file to the `tests/` folder
   of `core`, `cli`, `iqleb-image` or `xtask`, run `cargo xtask gen-test-registry`
   ([why](docs/contributing/workflow/testing-and-placement.md#registry-files)).
4. Run the tests your change can affect: `pnpm test` for the frontend,
   `cargo xtask test-map run` for Rust. When `test-map run` names failed tests or
   a build error, fix those. When it stops because it can't choose the tests, or
   because git can't fetch the commit that the test map names, run
   `cargo test --workspace` instead. The first full Rust build and test run can
   take over an hour and tens of gigabytes of disk
   ([disk needs](docs/contributing/workflow/testing-and-placement.md#disk-space-for-a-build)).
5. Open a pull request against `main` and fill in its template. A "negative
   control" there is a deliberate fault in your change that makes a test fail
   ([mutation sweeps](docs/contributing/workflow/evidence-and-sweeps.md#mutation-sweeps));
   if you did not run one, write so with the reason. A maintainer
   reviews and merges it.

Commands on this page compare your branch with `origin/main`, which in a fork is
your fork's `main`. Bring that up to date first, with **Sync fork** on GitHub and
`git fetch origin`.

Some sample `#<number>` and `ISSUE-<number>` marks in the tests of the scripts
and of `xtask` belong to the private repository in which Iqleb began. In the
public repository the same number is a different issue.

Before you start on an [issue](https://github.com/Iqleb/Iqleb/issues), read
its comments and look for open pull requests on the same subject. When your
change has no issue, open one first, because the pull request names its number. For
a vulnerability, open no issue and no pull request:
[report it privately](SECURITY.md#reporting-a-vulnerability).
Changes must stay inside the
[product boundaries](docs/architecture/product-boundaries.md);
[shared files](docs/architecture/concurrency-and-hot-files.md) have extra rules; its parts on claims and owners are for maintainers and their
coding agents.

The [contributor workflow](docs/contributing/workflow.md) has the details, among
them when a pull request says `Closes #<num>` and when `Refs #<num>`
([closing rules](docs/contributing/workflow/verification-and-delivery.md#closing-rules)). Its rules on
claims, labels, sessions and merging, and the scripts named `merge-batch`,
`merge-lock` and `agent-*`, are for maintainers and their coding agents. You don't
need to claim an issue, and the handoff between a test writer and a builder does not
apply to you.

## Contributing with AI

You may use AI tools. You are responsible for what you submit:

- Understand the change, test it, and be able to explain it in the review. Have a
  separate AI session review it before you open the pull request.
- Say under "Behavior and scope" in the pull request which tool you used and for
  which part. The ban on tool attribution in [`AGENTS.md`](AGENTS.md) does not
  cover this statement. Commit messages name no tool.
- Show how you checked the change, under "Falsifying scenario": the command you
  ran and its output, cut to the lines that show the result.
- Point your agent at `AGENTS.md`.

[How Iqleb is built](docs/how-iqleb-is-built.md) says how the project itself uses AI.

## Prerequisites

- Rust, through [rustup](https://rustup.rs). `rust-toolchain.toml` pins the
  version, and `rustup` installs it the first time you run `cargo` here, unless
  you switched automatic installs off.
- Node.js 22.22.2 or later in the 22 series, 24.15 or later in the 24
  series, or 26 and later: the versions that the test tools declare.
- pnpm, through [Corepack](https://nodejs.org/api/corepack.html): run
  `corepack enable pnpm`. Node 25 and later do not bundle Corepack, so run
  `npm install -g corepack` first. When Node is installed system-wide on Linux,
  run these commands with `sudo`; Fedora packages Corepack separately, as
  `nodejs-corepack`. `package.json` pins the pnpm version.

### Linux

- `bash`, `strace` and permission to `ptrace`, for the
  [offline socket guard test](docs/security/offline-socket-guard.md), which fails
  without them. `IQLEB_ALLOW_NO_STRACE=1` skips it, and the run then shows `ok`;
  such a run is no evidence.
- A C compiler, and the GTK and WebKitGTK development packages for the
  desktop app, which `cargo build --workspace` includes. On Debian or Ubuntu:

  ```sh
  sudo apt-get install build-essential libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev \
    libsoup-3.0-dev libjavascriptcoregtk-4.1-dev patchelf xdg-utils
  ```

### macOS

A C compiler, from `xcode-select --install`.

### Windows

The MSVC build tools (Visual Studio Build Tools, "Desktop development with C++").
They include the Windows SDK, whose `makeappx.exe` and `signtool.exe` you need
only for the shell extension (`src-tauri/shell-ext/`) or the sparse package; see
the [Windows 11 testing guide](docs/platform/win11-testing-guide.md).

### What builds and is tested on each platform

The core engine, CLI and desktop app are set up to build on Linux, Windows and
macOS. The shell extension works only on Windows, and packing or signing the
MSIX needs Windows.

`.github/workflows/ci.yml` is written to test a pull request on Linux, and the
merge queue and `main` on Linux and Windows. Two of its jobs use Windows on a
pull request too, when the changed paths select them: `sparse-package`, which
packs and signs the Windows package, and `msrv`, which checks the
[minimum Rust version](#the-minimum-rust-version) on Linux and Windows. The
workflow has no macOS runner.

On macOS, the `macos` job of `release.yml` builds the app and the
command line, packages them, and checks their imports, layout and signature.

[Current Actions status](docs/ci.md#current-actions-status) says which checks
run on a pull request today.

### The minimum Rust version

`rust-version` in the root [`Cargo.toml`](Cargo.toml) is the oldest Rust that
should build Iqleb, for people who build it with another toolchain. It is the
highest `rust-version` that a dependency declares on the three supported
platforms. It is raised only when a dependency or a language feature needs it,
and the `msrv` job of `ci.yml` changes in the same commit; `cargo test` fails
when the two differ or when a workspace member does not inherit the version.

`cargo xtask preflight --msrv` runs the full preflight and adds this check on
your platform. It does not install the older toolchain. Without it the summary
says `SKIP msrv` and names the `rustup toolchain install` command; that skip is
not evidence that the older version compiles.

## Build & run

```sh
# Frontend dependencies, needed by the desktop app
pnpm install

# Rust dependencies of every platform, which some tests read offline
cargo fetch --locked

# Command line
cargo xtask run cli [-- <args>...]             # or: pnpm cli
# For example
cargo xtask run cli -- convert data.csv --to parquet

# Desktop app, with built assets or with hot reload
cargo xtask run desktop                        # or: pnpm desktop
cargo xtask run desktop --dev                  # or: pnpm tauri dev

# Build and stage the Windows shell extension; with files, probe its menu (Windows)
cargo xtask run explorer [-- <files>]          # or: pnpm explorer

# Build all products, run `iqleb --version` and check that the other files exist
cargo xtask run all                            # or: pnpm all

# Delete the Vite cache, dist/ (which can hold packages you built) and staged files
cargo xtask clean                              # or: pnpm clean

# Everything in the workspace
cargo build --workspace
cargo test --workspace
```

`cargo xtask --help` lists the other commands.
[Developer commands](docs/contributing/workflow/developer-commands.md) covers a
full disk, build speed, and debugging into a dependency.

A debug build of the desktop app, from `pnpm tauri dev` or
`pnpm tauri build --debug`, runs under the identifier `com.iqleb.desktop.dev`; a
release build keeps `com.iqleb.desktop`. Tauri names the settings folder after
the identifier, and on Windows and Linux the webview's data folder too. So,
unless `IQLEB_CONFIG_DIR` is set, a debug build doesn't read or change an
installed Iqleb's saved settings or, on those two platforms, its webview data.
On Windows a debug build keeps its settings in
`%APPDATA%\com.iqleb.desktop.dev\settings.json` and its WebView2 profile under
`%LOCALAPPDATA%\com.iqleb.desktop.dev\`; delete both folders to start it from
the defaults.

## Before opening a PR

Run the tests your change can affect, as in [Your first change](#your-first-change),
and the frontend checks below when it touches the desktop app. To run what
applies as one command, commit your work and run:

```sh
cargo xtask preflight --merged
```

It refuses to run unless `origin/main` is merged into `HEAD` and `git status`
shows no uncommitted or untracked files. It also stops before a build when
[free disk space is low](docs/contributing/workflow/developer-commands.md#low-disk). Steps that your
change cannot reach are skipped by name. A missing tool skips some steps, such as
`gui-smoke` without a browser, and fails others, such as `deny` without
`cargo-deny`. The exit code is not 0 when a step ends in `FAIL`. A `SKIP` does
not change it, so read the summary to see what did not run. `cargo xtask
preflight --help` lists the flags, such as `--skip <step>`. Don't paste its
full output into the pull request; the template says what to write.

In the public repository the `CI` check tests the pull request and the merge
queue merges it ([public repository](docs/ci/public-repository.md)). On a pull
request from an outside contributor, `CI` starts only after a maintainer approves
the run.

### The commit hook

`git config core.hooksPath .githooks` installs the hook once for each clone. It
refuses:

- a file over 1 MiB, or a build output such as a path under `target/`,
  `node_modules/` or `dist/`;
- `CHANGELOG.md`, `Cargo.lock` without a dependency change, and a generated file
  without its source (the tests check `completions/` and `man/` instead);
- conflict markers;
- a commit message with a known tool attribution line, or one that breaks the
  [withheld-issue policy](docs/contributing/withheld-issues.md).

It then runs a fast check: formatting, clippy, the generated files, the type
check and a few policy checks. Commits that change only `docs/`, `scripts/` or
top-level Markdown files get a shorter one. The fast check does not replace the
tests. [Local preflight](docs/ci/local-preflight.md) has the steps, limits and
exceptions in detail.

A merge commit passes the same hook. When it fails, the merge stays in progress:
fix the problem and run `git commit`, or run `git merge --abort`. To see whether
a branch merges cleanly without committing, run
`git merge-tree --write-tree HEAD origin/main` (git 2.38 or newer). To test the
merged files, run `git merge --no-ff --no-commit origin/main` in a throwaway
worktree and `git merge --abort` afterward.

### Generated files

Never edit these by hand. Change the source, then run the command:

| File | Source | Command |
|---|---|---|
| `src/formats.generated.ts` | `core-formats/src/` | `cargo xtask gen-frontend-formats` |
| `website/data/formats.json` | `core-formats/src/` | `cargo xtask gen-site-data` |
| `src/ipc.generated.ts` | `src-tauri/src/ipc_contract.rs` and the types it uses | `cargo xtask gen-ipc-contract` |
| `completions/`, `man/` | The command-line definition in `cli/` | `cargo xtask gen-cli-docs` |

A new input format changes all four, and a new output format most of them: add it
to `core-formats/src/`
([how to register a format](docs/architecture/decisions/family-scaffolding-and-route-options.md#registering-a-format-one-table-line)),
then run the four commands. Its reader or writer belongs in `core/`, or in
`iqleb-image/` for a picture format.

These places are edited by hand and are easy to miss:

- For every new format, add it to the table under
  [Supported conversions](README.md#supported-conversions), which a test compares
  with the registry.
- For a new input format, also follow
  [Tests that cut a file](docs/contributing/workflow/testing-and-placement.md#tests-that-cut-a-file).
- Each exhaustive match on the formats outside `core-formats` needs an arm; the
  compiler names them.
- A beta route needs a heading in
  [Beta routes](docs/reference/beta-routes.md), which a test checks.

No new format family is added before v0.1.0 is tagged
([decision](docs/architecture/decisions/product-boundary-families-and-routes.md)).

`cargo test --workspace --features iqleb/ts-export` fails when one of the generated
files in the table is stale; without the feature it does not check
`src/ipc.generated.ts`.

The skill files of coding agents are generated too; see
[Repository skills](.agents/skills/README.md).

### Frontend and fuzzing build

```sh
pnpm test && pnpm build && pnpm gui-smoke      # unit tests, then the real UI in Chromium
cargo build -p iqleb-core --features fuzzing   # code that a normal cargo test does not compile
```

`gui-smoke` runs the built frontend in headless Chromium with the Tauri host
stubbed, under the Content-Security-Policy of `src-tauri/tauri.conf.json`, and
fails if a screen it visits breaks that policy. Run `pnpm build` first.

It looks for a browser in `$CHROME`, then in the Playwright folders
(`$PLAYWRIGHT_BROWSERS_PATH`, `/opt/pw-browsers`), then at a few fixed Linux and
macOS paths. There is no Windows path in that list, so set `$CHROME` there, to
Chrome, Edge or another recent Chromium browser. In Windows PowerShell 5.1:

```powershell
$env:CHROME = "C:\Program Files\Google\Chrome\Application\chrome.exe"
pnpm test
pnpm build
pnpm gui-smoke
```

With no browser it prints a message and skips itself, so nothing was tested. When
`$CI` is set it fails instead.

`gui-smoke` can't reach the native file dialog, real drag-and-drop or the
Explorer menu. Test those by hand with the
[Windows 11 testing guide](docs/platform/win11-testing-guide.md). Some tests
drive the [real app](docs/engineering/real-app-tests.md) on Windows and Linux.

### Dependencies

Read the [dependency policy](docs/engineering/dependency-policy.md) before you add
one, and write its evidence on the issue. For a contributor without write access, a
maintainer then [records the decision](docs/engineering/dependency-policy.md#added-packages).
A new direct dependency also needs a row in the
[dependency ledger](docs/dependencies/ledger.md#how-to-read-and-change-a-row), and one
of `iqleb-core` the same entry in `core/fuzz/Cargo.lock`
([lock files](docs/contributing/workflow/branching-and-implementation.md#lock-files)).

If you changed the public items of `iqleb-core`, `CI` fails until the
[list of the public surface](docs/ci/gates/ci-jobs.md#api-surface-failures-and-skips)
is regenerated.

If you changed a `Cargo.toml` or `Cargo.lock`, check advisories, licenses,
banned crates and sources against `deny.toml`:

```sh
cargo install --locked cargo-deny@0.20.2   # the version CI pins
cargo xtask deny                     # or `cargo xtask deny advisories` for one check
```

If you changed `Cargo.lock` or `pnpm-lock.yaml`, run
`cargo xtask gen-third-party-notices` and commit `THIRD-PARTY-NOTICES.md` when it
changes ([legal notices](docs/legal/README.md#generate-the-file)).

[Dependabot](.github/dependabot.yml) opens most routine version updates.

### The Windows package

If you changed `xtask/`, `src-tauri/shell-ext/` or anything the sparse package
manifest depends on, pack it on Windows to catch manifest errors:

```powershell
cargo xtask gen-sparse-package --publisher "CN=Your Test Cert" --out-dir target/sparse-package
$makeappx = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
  Sort-Object FullName -Descending | Select-Object -First 1 -ExpandProperty FullName
if (Test-Path target/iqleb-sparse.msix) { Remove-Item target/iqleb-sparse.msix }
& $makeappx pack /d target/sparse-package /p target/iqleb-sparse.msix /nv
```

To test the menu on Windows 11, run `scripts/windows/new-dev-certificate.ps1`
once, then `scripts/windows/build-and-package.ps1`, which builds, signs and
stages the package, and `scripts/windows/register.ps1`, which registers it. See
the [testing guide](docs/platform/win11-testing-guide.md) and, for installing,
upgrading and uninstalling, the
[lifecycle tests](docs/platform/win11-lifecycle-testing.md).

## Changing the desktop UI

Read [DESIGN.md](DESIGN.md) first. It covers the tokens, components and layout,
the class names and roles that tests depend on, and recipes for common changes.

- Style components only with the semantic tokens in `src/styles/tokens.css`.
  Color literals and brand `var(--iq-*)` tokens belong only in
  `src/styles/tokens.css` and `src/styles/brand-tokens.css`; `pnpm test` fails
  otherwise, and it also checks contrast, logical properties and the dark-theme
  blocks.
- Run `pnpm test`, `pnpm build` and `pnpm gui-smoke`.
- Attach before and after images to the pull request.
  [Visual review](docs/design/review-and-maintenance.md) says how to take them
  with `GUI_SMOKE_SCREENSHOTS` and how to compare with a baseline. The images are
  not committed.

## Adding a UI locale

A language is one folder under [`src/locales/`](src/locales/). See
[Adding a language](docs/design/rtl-and-i18n.md#adding-a-language), or
[Adding a string](docs/design/rtl-and-i18n.md#adding-a-string) for a single
string. For a language, also update the
language list in `README.md` and `website/src/index.html`, and add a user-facing
`docs/changes/issue-<num>.md` fragment.

## Changelog fragments

If your change is visible to someone who *uses* Iqleb, add one file to
[`docs/changes/`](docs/changes/) named for the GitHub issue number:

```markdown
Category: Added

Reads gzip-compressed CSV directly, so `data.csv.gz` converts without unpacking
it first.
```

Don't edit `CHANGELOG.md`; it is assembled from these files at a release. A
refactor, a test or a CI change needs no fragment.
[The full convention](docs/changes/README.md) lists the categories.

## Project layout

| Path | What |
|---|---|
| `core/` | Conversion engine (Arrow-based) with the format readers and writers |
| `core-formats/` | The list of formats, their extensions and the allowed conversions |
| `iqleb-image/` | Image codecs: decoding and encoding pictures, and rendering static SVG |
| `cli/` | `iqleb` CLI binary; `completions/` and `man/` are generated from it |
| `src-tauri/` | Desktop app (Tauri + Rust); `src/` at the repo root is its React/Vite frontend |
| `src-tauri/shell-ext/` | Windows Explorer context-menu COM extension |
| `src/styles/` | Desktop UI stylesheets and their guard tests; see [DESIGN.md](DESIGN.md) |
| `addons/`, `addon-runner/`, `addon-author/` | Add-on support |
| `xtask/` | Repository automation behind `cargo xtask` |
| `bench/` | Criterion benchmarks for the engine, over a generated corpus; not published |
| `scripts/` | Checks, test tools and packaging scripts; `scripts/brand/` holds the brand tooling |
| `website/` | Source of the project website |
| `tools/`, `data/` | Test-data generators and a small sample dataset; larger sets are generated |
| `docs/` | Documentation; see the [index](docs/README.md) |

## Troubleshooting (Windows)

### An application control policy blocks `cargo`

`cargo` fails with "An application control policy has blocked this file" (os
error 4551), in German "Eine Anwendungssteuerungsrichtlinie hat diese Datei
blockiert". On Windows 11 this is often Smart App Control, which blocks the
unsigned programs that `rustup` installs and has no list of allowed apps. See
[the guide](docs/platform/windows-smart-app-control.md) for the diagnosis.

The only fix the guide knows is to turn Smart App Control off, which lowers the
protection of the computer. On Windows without recent updates, only a reset or a
reinstallation turns it on again; read the guide's warning first.

### Antivirus or EDR software blocks `cargo` or `rustup`

Allow `%USERPROFILE%\.rustup\toolchains\*\bin\*.exe` and
`%USERPROFILE%\.cargo\bin\*.exe` in that software. Such a rule lets any program
in these folders run.

### `corepack enable` fails with `EPERM ... yarnpkg.CMD`

Without a name, Corepack installs shims for Yarn too. Run `corepack enable pnpm`,
or use a per-user Node install (such as `fnm` or `nvm-windows`), so that Corepack
doesn't need admin rights to write into `Program Files`.
