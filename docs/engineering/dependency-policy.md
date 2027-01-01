# Dependency policy

This page says when Iqleb may depend on a library, crate, package or tool, and which checks enforce that. It also records the version floors, advisory exceptions, bans and bundled C code of the current dependency graph.

## Choosing a dependency

These rules apply to every library, crate, package and tool. `AGENTS.md` carries a short summary; this section is the full text.

1. Build, do not import, when Iqleb needs a few functions and they are not hard. Straightforward, well-specified code up to a few hundred lines (a small binary format, a checksum, a tag parser) is written in-house. No speculative abstractions.
2. Do not reinvent what is hard or security-critical. Compression, image, audio and video codecs, cryptography and large binary parsers use a vetted library when one qualifies.
3. A library qualifies only if all of these hold:
   - open source under a license `deny.toml` allows (permissive or MPL-2.0);
   - no known patent claims over the technique; if patents cover it, only expired ones or an irrevocable royalty-free grant with no field-of-use limit qualify;
   - no usage restrictions: no non-commercial or field-of-use clause, no paid tier, no telemetry or network use at runtime;
   - maintained, with no known unfixed advisory;
   - builds on Windows, macOS and Linux within the repository MSRV, with a small transitive graph;
   - `cargo xtask deny` passes.
4. Unverifiable means no. If license, patent or restriction status cannot be confirmed from a primary source, the library does not qualify.
5. Copyleft code (LGPL, GPL, AGPL) is never linked into Iqleb and never distributed with it. It may run only in an add-on process under the add-on contract: a program the user installed and enabled, which Iqleb starts in a sandbox and which is part of no Iqleb artifact. An add-on the Iqleb project publishes contains no copyleft code itself; it may only bridge to a program the user installed, and needs a recorded decision.
6. Operating-system codecs and frameworks are proprietary and do not qualify as dependencies. No Iqleb binary calls them. An add-on may call them in its own process under the add-on contract; a first-party add-on that does needs a recorded decision.
7. Record every adoption or rejection in the issue, before any code depends on the package: crate, license, patent finding, the in-house alternative and its estimated size, and the `cargo xtask deny` result, in a comment starting `DECISION:`. This holds for a new package, crate version or feature flag. Work already started on a package with no recorded decision stops until one exists. A package that fails or cannot be confirmed is not adopted: build in-house or refuse the feature by name.
8. A dependency that meets rules 1 to 6, 9 and 10 is approved in advance. Change `Cargo.toml` and `Cargo.lock` and put the evidence in the pull request. Apart from the recorded decision of rule 7, no further approval is needed. If the rules cannot decide, record an analysis and a decision. Ask the project owner only when no qualifying option exists.
9. Default to in-house. In-house code keeps control over the code in the project, so it is the starting point, not the fallback. A library must justify itself against an in-house implementation of its estimated size. When the need is simple, or it is unclear whether it is simple, build it.
10. Adopt only popular, continuously maintained packages. A crate, package or tool that few projects use, or that has no steady maintenance and releases, does not qualify. A crate meets this rule when every row of the [thresholds](#thresholds-for-rule-10) holds. A miss needs a recorded reason in the `DECISION:` comment and is never passed silently.

"Unsupported" is a valid outcome for a feature whose only options fail the rules.

The add-on contract that rules 5 and 6 name is the [add-on system decision](../architecture/decisions/add-on-system.md).

### Thresholds for rule 10

| Signal | Threshold |
|---|---|
| Adoption | at least 1,000,000 downloads in the last 90 days, or at least 100 reverse dependencies |
| Age | first release at least 12 months ago |
| Release cadence | at least one non-yanked release in the last 12 months, or upstream commits in that time for a finished crate |
| Maintainers | at least two crates.io owners, or one owner plus a recorded fallback (fork or in-house plan) |
| Advisory response | every past RustSec advisory fixed in a release within 90 days |
| Responsiveness | a maintainer reply on issues or pull requests in the last 90 days |
| API stability | 1.0 or later, or pre-1.0 with no more than two breaking releases in 12 months; record it, do not reject on it alone |
| Graph | adds at most 10 packages to `Cargo.lock`, no new build-script C library |
| MSRV | the latest version's `rust-version` is at or below the workspace MSRV |

The `DECISION:` comment records this evidence:

- total and recent downloads, and reverse dependencies;
- the number of active maintainers;
- the releases in the last 12 months and the date of the latest;
- how quickly past advisories were fixed;
- issue and pull request responsiveness;
- the crate's age and whether it is pre-1.0;
- the number of crates it adds to `Cargo.lock`.

### Examples

- In-house: a tag parser or a small fixed-layout binary format is a few hundred lines of specified code, so it is written in the crate that needs it and tested there. Importing a crate for it would add a license, a patent and an advisory surface for a few functions.
- From a library: a compression codec such as `liblzma` is hard and reads hostile input, so a vetted library is used once it passes rule 3. The evidence is a permissive or MPL-2.0 license, no live patent claims, a recent release with no open advisory, builds on all three systems, and a green `cargo xtask deny`.

### Checklist

- [ ] Is a `DECISION:` comment on the issue recording the license, patent, usage-restriction, maintenance, MSRV, platform and `cargo xtask deny` check before any code depends on the package, version or feature flag?
- [ ] Could the need be met in a few hundred lines of well-specified code? If so, build it. If it is unclear, build it (rule 9).
- [ ] Does the `DECISION:` comment record every rule 10 row against its threshold, with a reason for each miss?
- [ ] If the work is hard or security-critical, does a library pass every item of rule 3?
- [ ] Is every license, patent and restriction claim confirmed from a primary source?
- [ ] Is the library free of copyleft and operating-system codec dependence? Only an add-on process may use either (rules 5 and 6).
- [ ] Does the issue record the crate, license, patent finding, in-house alternative and size, and the `cargo xtask deny` result?
- [ ] Does the pull request carry the same evidence alongside the `Cargo.toml` and `Cargo.lock` change?

## Checks that enforce the rule

These checks are development tooling; none touches the product runtime. `cargo xtask lock-packages`, `cargo xtask unused-deps`, the protected-paths guard and `cargo xtask deny bans` run offline from local state.

### Added packages

`cargo xtask lock-packages`, the `lock-packages` step of the full preflight, compares `Cargo.lock` with the merge base of `HEAD` and `origin/main` (or `main`). It prints `+ name version` and `- name version`, or `SKIP: Cargo.lock unchanged` when the two match.

The check fails when a package name that the merge base lacks is added and no line that starts with `DECISION:` and names the decision is present. It looks for that line in the commit messages in `origin/main..HEAD` and in the file named by `IQLEB_PR_TEXT`. A new version of a package that `main` already has is printed and needs no line: the check does not enforce rule 7 for version changes.

To pass the check:

1. Record the decision on the issue (rule 7). A `DECISION:` comment counts only from an account that can write to the repository. For the pull request of an outside contributor, a maintainer posts it after reading the evidence.
2. Save the body of the pull request to a file, and keep a line such as `DECISION: liblzma, <link to the issue comment>` in it.
3. Run `IQLEB_PR_TEXT=<file> cargo xtask preflight`.
4. Put the same line in a commit message of the branch too. `CI` runs the check without `IQLEB_PR_TEXT`, so it finds the line only there.

The check cannot verify that the link resolves; the reviewer does.

### Unused dependencies

`cargo xtask unused-deps` fails when a workspace member declares a dependency its Rust sources never name. The `xtask` tests run it ([gates](../ci/gates/ci-jobs.md#unused-deps-and-unused-pub--nothing-declared-and-unused)).

Its allow list, `KEPT_DEPENDENCIES`, holds the `url`, `cookie`, `field-offset`, `pin-project-lite` and `tao` [version floors](#version-floors) and `windows-core` of `iqleb-shell-ext`. Remove a floor's entry together with the floor.

### Lock-only advisory fixes

A fix for an advisory in a crate that no workspace `Cargo.toml` names changes `Cargo.lock` alone:

```sh
cargo update -p <crate>@<old> --precise <new>
```

The protected-paths guard (`scripts/ci/protected-paths.mjs`, run by the pre-commit gate and `cargo xtask preflight --merged`) accepts that change without a `Cargo.toml` edit when the same diff adds one line per bumped package to `.agents/policy/advisory-lock-updates.txt`. Prefer this to a cosmetic version floor in a `Cargo.toml`.

The line has the form `<advisory-id> <crate> <new-version> #<issue>`, for example `RUSTSEC-2026-0486 rustix 1.1.6 #1`. The id is `RUSTSEC-YYYY-NNNN`, `GHSA-xxxx-xxxx-xxxx` or `CVE-YYYY-N…`. A line counts only when it is new in the diff (compared after trimming), so a second bump to an already recorded version needs a new line, for example with its own issue number. One added line in another form, other than a `#` comment or a blank line, makes the guard refuse the change.

The guard compares lock entries by name and version. It accepts the change only when all of these hold:

- Every new entry is named with its version.
- Each crate keeps its number of locked versions. No package is added or removed, and an old version is replaced, not kept beside the new one.
- A new entry has a registry `source`, the same as the version it replaces, and a `checksum`. A workspace or git package is therefore never bumped this way.
- Every other entry stays identical, except that its `dependencies` point from a replaced version to its own replacement. When two versions of a crate are replaced at once, the first maps to the first and the second to the second, in lock order.
- The lines before the first package (the format `version`) do not change.

Both sides of the lock file must also be in the layout Cargo writes:

- Before the first `[[package]]` there are only comments and one `version = <number>`.
- A package holds only `name`, `version`, `source` and `checksum` as plain double-quoted strings, and `dependencies = [` with one ` "<string>",` line per item and a closing `]`.
- Each key appears once, `name` and `version` are required, and no entry appears twice.
- Nothing else is present: no other table, key, value form or comment.

Limits of the guard:

- It does not refuse a recorded downgrade.
- It checks the form of the id, not that the advisory exists; `cargo xtask deny` and the reviewer do.
- The record line does not replace a `DECISION:` line for a new package name, which this path refuses anyway.

### Feature bans

`[[bans.features]]` in `deny.toml` denies the unsafe-surface features of the zstd crates, which no Iqleb dependency enables:

| Crate | Denied features |
|---|---|
| `zstd` | `experimental`, `zstdmt` |
| `zstd-safe`, `zstd-sys` | `experimental`, `seekable`, `zstdmt` |

The crates are named without a version, so the bans cover any locked version, and `cargo-deny` enforces them with no Iqleb code. Enable one of these features only with a reviewed decision. The ban on the `net` feature of `tokio` belongs to the [network bans](#network-crates-are-banned-on-the-desktop-targets).

### Standard-library replacements

`[bans] std-replacements = { level = "deny" }` fails a crate whose function `std` or `core` provides. cargo-deny 0.20.2 takes a table here; its keys are `scope`, `level`, `rust-version`, `ignore` and `ignore-rust-version`.

With the default scope the check flags nothing, so there is no allow-list entry. `scope = "all"` would flag `cfg-if`, `lazy_static`, `memoffset` and `once_cell`, all transitive and not Iqleb's to remove. The default scope is kept so that the check covers what Iqleb chose.

If the check flags a direct dependency, allow it with `ignore` and a recorded reason; do not remove the dependency in the same pull request.

### Seven-day cooldown

`.cargo/config.toml` sets `registry.global-min-publish-age = "7 days"`. Cargo 1.100 or later then skips any crate version published less than seven days ago when it resolves (`cargo update`, `cargo add`, a missing lock entry). Versions already in `Cargo.lock` stay, and `cargo install` ignores the setting.

- `rust-toolchain.toml` pins `channel = "1.100.1"`, so contributor hosts, Docker builds and CI jobs that keep the default toolchain run a Cargo that enforces the setting. Cargo older than 1.100 ignores the key without a warning (checked on 1.97.0).
- Dependabot resolves its cargo updates on its own Cargo, so the same seven days are set as `cooldown.default-days` on the cargo entry in `.github/dependabot.yml`.

For an advisory fix that cannot wait, override the setting for one command and record why in the pull request:

```sh
CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow cargo update -p <crate> --precise <version>
```

Sources: the Cargo [config](https://doc.rust-lang.org/cargo/reference/config.html) and [resolver](https://doc.rust-lang.org/cargo/reference/resolver.html) references and the [Rust 1.100.0 announcement](https://blog.rust-lang.org/2026/11/12/Rust-1.100.0/).

### MSRV-aware resolution

`.cargo/config.toml` sets `resolver.incompatible-rust-versions = "fallback"`, so `cargo update` prefers versions whose `rust-version` the MSRV satisfies. The setting alone changes no locked version: `cargo update --workspace --dry-run --offline` reports `Locking 0 packages to latest Rust 1.90.0 compatible versions` and leaves `Cargo.lock` unchanged.

## Arrow, Parquet and prost are held by the `orc-rust` fork

`Cargo.toml` pins an `orc-rust` fork (branch `iqleb-orc09`) whose public types are built on Arrow 59 and prost 0.13. Iqleb passes those types to its own `arrow` and `parquet` code and calls `prost::Message` on the fork's `proto::Footer`, so a second copy of either crate in the graph does not compile. `arrow`, `parquet` and `prost` therefore cannot move one at a time, or before the fork does.

With only `arrow` 60, only `parquet` 60 or only `prost` 0.14, `cargo check --workspace --locked --all-targets` fails with `E0308`/`E0599` errors that name two versions of `arrow_schema` or `prost`. The `arrow`, `parquet` and fork versions therefore change together.

`zstd` is held to the 0.13 line that `arrow`, `parquet`, `apache-avro` and `orc-rust` resolve, so the graph builds one `zstd` and one `zstd-safe`.

`.github/dependabot.yml` has an `ignore` entry for each of the four crates, so Dependabot does not open pull requests that cannot pass:

| Crate | Ignored updates | Still proposed |
|---|---|---|
| `arrow` | major | minor and patch, in the `cargo-minor` group |
| `parquet` | major | minor and patch, in the `cargo-minor` group |
| `prost` | major and minor (a `0.x` minor is a breaking bump) | patch, in the `cargo-minor` group |
| `zstd` | major and minor (a `0.x` minor is a breaking bump) | patch, in the `cargo-minor` group |

Shared third-party crates are declared once in the root `[workspace.dependencies]`; members write `{ workspace = true }` and add only the features they need.

### Recheck

When the fork has a revision built on the new Arrow and prost, one pull request moves the `orc-rust` pin in `Cargo.toml`, bumps `arrow`, `parquet` and `prost`, and removes their `ignore` entries. Remove the `zstd` entry in the pull request that moves `arrow`, `parquet`, `apache-avro` and `orc-rust` to a newer `zstd`.

`Cargo.toml` records the date the pin was last verified; recheck the entries whenever that date or the pin changes. Dependabot cannot be run locally, so the entries are checked by reading the list of pull requests of the next weekly run.

## ORC fixes may move the fork pin

A defect whose cause is inside `orc-rust` is fixed on the fork's `iqleb-orc09` branch, which is based on upstream v0.9.0. The Iqleb pull request then moves the `rev` in `Cargo.toml` to that commit, which is an explicit dependency requirement under `AGENTS.md`. Such a pull request:

- limits its `Cargo.lock` and `core/fuzz/Cargo.lock` changes to the `orc-rust` package;
- names the fork commit it pins and updates the pin's verification date in `Cargo.toml`;
- starts only from a fork head on which `node scripts/fork-merge-check.mjs --fork <clone>` printed `FORK MERGE CHECK: pass` for the head sha being pinned, and quotes that line in its description;
- offers the fix upstream to `datafusion-contrib/orc-rust` where it is not Iqleb-specific, so the fork can shrink toward the crates.io release.

A fix pull request never bumps `arrow`, `parquet` or `prost`. That bump has its own pull request, which moves the pin too (see [Recheck](#recheck)).

### The fork merge check

Parallel pull requests of the fork are developed on bases that do not contain each other's fixtures. Each can be green alone while the merged `iqleb-orc09` fails, for example in the schema snapshot test when two of them add fixtures. A fork fix that adds a fixture or a snapshot entry says so in its pull request, and the second fork pull request to land after it runs the check again before merging.

`scripts/fork-merge-check.mjs` works in these steps:

1. It creates a scratch branch in a temporary worktree from `--base` (default `iqleb-orc09`).
2. It merges the open pull request heads into that branch, in number order.
3. It runs the fork tests on the result.
4. It prints the merged tree id and `FORK MERGE CHECK: pass|fail <head> <n> PRs <m> tests`.

It pushes nothing, and removes its branch, worktree and fetched refs on exit. It reports:

- each pull request that conflicts with the base;
- the first pull request whose cumulative merge conflicts, with the pairs it conflicts with;
- when the tests fail, the first cumulative prefix that breaks them.

The default test command is `cargo test --all-targets --no-fail-fast`; `--test-cmd` overrides it. `--no-fail-fast` lets the run list every failing test, which the known-failure list and the search for the first bad prefix need. `--all-targets` covers the integration and snapshot tests. A run killed at `--timeout` fails whatever its output names.

With no list of pull requests, the script lists every `refs/pull/<n>/head` of `--remote` (default `origin`) with `git ls-remote`, skips heads that `--base` already contains and merges the rest. `git ls-remote` also lists closed pull requests that were never merged. When one exists, name the open ones with `--prs 7,8,12` or `--prs-file`. The script fetches each head from `--remote` when the clone has no such ref.

### How the check reads test output

The failures in `scripts/fork-merge-check.json` (`alltypes_test`, `test_lzo`) are known and do not fail the check. A name there matches either of these:

- a segment of a failing test's name, read without the ` - should panic` that libtest prints after a `#[should_panic]` test;
- the cargo target the test ran in.

The target is read from the test binary that cargo's `Running` line names:

- A test kept in `tests/<name>/main.rs` is the target `<name>`. For example, the main file in the folder `basic` is the target `basic`, the name cargo's `--test basic` line uses.
- The unit tests of a binary crate take the binary's name. Only the library's unit tests, `unittests src/lib.rs`, keep the name `lib`.
- A hyphen and an underscore in a target name count as the same character, because cargo writes the binary of a target `my-test` as `my_test`.

For a test binary that fails, cargo prints ``test failed, to rerun pass `--test basic` ``, or the `--lib`, `--bin <name>`, `--bench <name>` or `--example <name>` form (after `-p <package>` in a workspace). That line adds a failure of the target in two cases:

- No failing test of the target is named, or the target did not print its `test result:` line.
- Cargo follows the line with `Caused by:`, which it prints when the test binary ends other than with libtest's exit status 101, by a signal for example.

A test binary that crashed, before or after its `test result:` line, therefore still fails the check.

Doc-tests run only under a `--test-cmd` that runs them, since `--all-targets` leaves them out. After cargo's `Doc-tests orc_rust` line the target is `doc-tests orc_rust`. A failing doc-test is named as cargo prints it, such as `src/lib.rs - reader (line 3)`, without a ` - should panic` ending. Cargo's ``doctest failed, to rerun pass `--doc` `` line (`-p <package> --doc` in a workspace) adds a failure of that target under the same rule as for a test binary.

A run that exits non-zero also fails when its `test result:` lines count more failures than the `test ... FAILED` lines of the targets that printed them name. `TESTS failed:` then says how many, for example `2 failures that no test line names`.

The parser reads the uncolored output of a single-package fork. It misreads three other kinds of output:

| Output | Effect |
|---|---|
| A workspace: the `-p <package> --lib` line is read as the target `lib`, whatever the package | A crash in one package's library can be taken for another package's allowed `lib` failure, a wrong pass |
| A library with a custom `[lib] path` | The library is named after its binary, while the rerun line says `--lib`, so a spurious `lib` failure is added, a wrong fail |
| `CARGO_TERM_COLOR=always` | No pattern matches the colored lines, so named failures read as unnamed or as an incomplete run, a wrong fail |

## `usvg` comes from a fork

`[patch.crates-io]` in `Cargo.toml` and in `core/fuzz/Cargo.toml` replaces `usvg` with one commit of the branch `iqleb-0.51` of `ahed-jneed/resvg`. The branch is upstream v0.51.0 plus two kinds of change:

- It skips or limits what it cannot represent, instead of panicking.
- It limits the total work of reading a drawing.

It is a patch and not a git dependency, so that `resvg` in the tests uses the same `usvg` types and `iqleb-image` keeps a version it can be published with.

Cargo applies `[patch]` only from the top-level workspace. A program that depends on `iqleb-core` or `iqleb-image`, from crates.io, Git or a folder, gets the upstream `usvg` unless its own workspace [repeats the patch](../reference/library.md#add-the-crate). There a panic is still caught, and the file is refused as damaged (`iqleb-image/src/svg/containment.rs`).

### Move or remove the `usvg` pin

To move the pin, change both `rev` values and both lockfiles together, and keep the change to the `usvg` package. `cargo test -p usvg` must pass in the fork, from a checkout with LF line endings.

Upstream `main` holds part of the fix. When a `usvg` release passes `iqleb-image/tests/svg_seeded.rs` without the patch, remove these together:

- both patch entries
- the `allow-git` line for the fork in `deny.toml`
- the `usvg` and `resvg` entries in `.github/dependabot.yml`
- the patch instructions in `docs/reference/library.md` and `core/README.md`
- this section and the links to it

The next recheck is due on 2027-02-01.

## Replaced crates are banned

Some crates are replaced on purpose; the [dependency ledger](../dependencies/ledger.md#replaced-crates) names each one and its replacement. `deny.toml` lists them under `[bans] deny`, each with a `reason` that names the replacement. A pull request that brings one back, directly or through a new dependency, fails `cargo deny check bans` in the preflight's `deny` step, which runs whenever `Cargo.toml`, `Cargo.lock` or `deny.toml` changes.

| Crate | Replacement |
|---|---|
| `thrift` | Iqleb-owned Parquet wire types |
| `xz2`, `lzma-sys` | `liblzma` / `liblzma-sys` |

To lift a ban, remove its entry in the same pull request that explains why the replacement no longer holds, and update the ledger row.

## Network crates are banned on the desktop targets

Iqleb is offline, so `deny.toml` bans the crates that open sockets or speak a network protocol. The list is the `[bans] deny` entries whose `reason` starts `network:`, plus the named exceptions below. It lives only in `deny.toml`, so any xtask check that needs the list reads it from there.

### Targets the bans cover

`[graph] targets` holds the five triples the desktop builds ship for:

- `x86_64-pc-windows-msvc`
- `aarch64-pc-windows-msvc`
- `x86_64-unknown-linux-gnu`
- `x86_64-apple-darwin`
- `aarch64-apple-darwin`

They are the same as `TARGETS` in `xtask/src/third_party_notices/graph.rs`, so the bans judge what the desktop builds ship; `xtask/tests/deny_network_bans.rs` fails when the two lists differ.

Without `targets`, cargo-deny walks every platform and flags `reqwest`, `hyper`, `mio` and `socket2`. `cargo tree --locked --offline --all-features --target all` shows these only for Android and iOS and in no desktop tree: tauri 2.12.4 and 2.12.6 put `reqwest` under `cfg(any(target_os = "android", all(target_vendor = "apple", not(target_os = "macos"))))`.

`targets` also scopes the advisory, license and source checks, so they do not examine a crate that only a non-desktop platform builds. `exclude-dev` is not set: dev dependencies stay in every check.

### Banned categories

| Category | Crates |
|---|---|
| HTTP clients and servers | `reqwest`, `hyper`, `ureq`, `curl`, `axum`, `tiny_http`, and others |
| Protocol crates | HTTP/2, HTTP/3, QUIC, gRPC, WebSocket and peer-to-peer crates |
| TLS stacks and bindings | `rustls`, `native-tls`, `openssl`, `schannel`, `security-framework`, and their companion crates |
| DNS resolvers | `hickory-resolver`, `hickory-proto`, `hickory-client`, `hickory-server`, `trust-dns-resolver`, `trust-dns-proto`, `c-ares`, `dns-lookup` |
| Socket crates and socket runtimes | `mio`, `socket2`, `net2`, `async-std`, `smol`, `async-net` |
| Tauri plugins | the HTTP, updater and WebSocket plugins |

`tokio` also has `[[bans.features]]` denying `net`, the feature that brings in `mio` and `socket2`.

`http`, `httparse` and `url` are not banned: they are parsing and vocabulary crates with no I/O. `tauri` uses `http` for its custom protocol handlers, and the app's webview serves its own assets.

### Exceptions to the network bans

Exceptions use `wrappers`, so a crate is allowed only when a named crate depends on it directly. All belong to the desktop binary `iqleb-app`, built from the package `iqleb` in `src-tauri`. The CLI binary, which is also named `iqleb` but is built from the package `iqleb-cli`, and `iqleb-core` reach none of them.

| Crate | Allowed under | Binary | Targets | Why |
|---|---|---|---|---|
| `tokio` | `tauri` | `iqleb-app` | all five | tauri's async command runtime; `net` is denied, so it opens no socket |
| `zbus` | `tauri-plugin-opener` | `iqleb-app` | Linux | local D-Bus session bus for the file manager; `notify-rust` is Windows-only in this tree and is built without its default `z` feature, so it adds no `zbus` edge |
| `async-io` | `zbus`, `async-process`, `async-signal` | `iqleb-app` | Linux | `zbus`'s local executor |
| `async-process` | `zbus` | `iqleb-app` | Linux | `zbus`'s local executor |
| `polling` | `async-io` | `iqleb-app` | Linux | `async-io`'s event poller |
| `dbus` | `tao` | `iqleb-app` | Linux | libdbus binding for the local desktop session bus |
| `soup3` | `webkit2gtk`, `wry` | `iqleb-app` | Linux | WebKitGTK's libsoup binding behind the webview |
| `soup3-sys` | `soup3`, `webkit2gtk-sys` | `iqleb-app` | Linux | raw libsoup bindings behind `soup3` |

`cargo tree --locked --offline --all-features -e normal,build --target <triple> -i <crate>` found each of these with no other parent on all five targets on 2026-11-21, with tauri 2.12.6, wry 0.57.0 and tao 0.37.1. With tauri 2.12.4 and the same wry and tao, it found the same parents on `x86_64-pc-windows-msvc`, `x86_64-unknown-linux-gnu` and `aarch64-apple-darwin` on 2026-11-18, and on `aarch64-pc-windows-msvc` and `x86_64-apple-darwin` on 2026-11-20. The runs of 2026-11-18 and 2026-11-20 also showed `http` and `url` on all five targets, and no `rustls`, `openssl`, `schannel`, `security-framework`, `hickory-resolver`, `mio` or `socket2` on any.

### Changing the list

- To add a network crate, add a `network:` entry.
- To allow one for the desktop framework, give it `wrappers` naming the direct parent, and put the crate, the binary (`iqleb-app`) and the reason in the entry's `reason` and in the table above.

cargo-deny reports a direct parent that is missing from `wrappers` as an error. A wrapper that names a crate that is not a direct parent only prints a warning and exits 0, so an exception is narrow in one direction only; read the warnings.

`xtask/tests/deny_network_bans.rs` guards that every exception names `iqleb-app` and that the table above lists exactly the crates `deny.toml` excepts, not the parents. Run `cargo xtask deny bans`; it needs no advisory database.

## Version floors

A version floor is a minimum version in a `Cargo.toml` that stops a later lock update from resolving back to an affected or yanked release. `deny.toml` has no `ignore` entry for any advisory or yanked version in this section.

### Crates that Iqleb does not call

`src-tauri/Cargo.toml` names these crates only as floors: no workspace crate calls them. The entry is also the `Cargo.toml` change that the protected-paths guard requires beside a `Cargo.lock` change that is not a [lock-only advisory fix](#lock-only-advisory-fixes). A floor adds no package to the lock file, only the edge from the desktop package `iqleb` to the crate. Move a locked version with `cargo update -p <crate> --precise <version>`.

| Crate | Floor | What the floor excludes | Arrives through | Remove the floor when |
|---|---|---|---|---|
| `url` | 2.5.9 (requires `form_urlencoded` 1.2.3) | RUSTSEC-2026-0592, fixed in 2.5.9: stack overflow in `Url::origin()` on nested `blob:` URLs | `tauri`, `tauri-utils`, `tao`, `urlpattern` and `schemars`, which accept `^2` | `tauri` itself requires 2.5.9 or later |
| `cookie` | 0.18.4 | RUSTSEC-2026-0594, fixed in 0.18.3: private cookie nonces can repeat in processes that fork. The floor is 0.18.4 because a routine update raised it; the fix needs only 0.18.3 | `tauri`, `tauri-runtime` and `wry`, which accept `0.18` | `tauri`, `tauri-runtime` and `wry` all require 0.18.3 or later |
| `tao` | 0.37.2, with `default-features = false`, so it turns on no feature | RUSTSEC-2026-0717, fixed in 0.37.2: null pointer dereference on Linux and the BSDs when no X11 display can be opened | `tauri-runtime-wry` | `tauri-runtime-wry` itself requires 0.37.2 or later |
| `pin-project-lite` | 0.2.19 | the yanked 0.2.17, which fails `cargo xtask deny` with `error[yanked]` because `deny.toml` sets `yanked = "deny"` | `tokio` and `tracing`, which accept `0.2` | `tokio` and `tracing` both require 0.2.19 or later |
| `field-offset` | 0.3.8, Linux only | the yanked 0.3.2 to 0.3.7 | `gtk` 0.18.2, which accepts `0.3` | `gtk` requires 0.3.8 or later, or leaves the graph |

### Yanked field-offset releases

The versions 0.3.2 to 0.3.7 of `field-offset` were yanked on 2026-12-27, when 0.3.8 came out. Version 0.3.8 makes a field offset invariant in both of its types, so that safe code can no longer extend a lifetime with it. It also checks the alignment of a reference before it returns one.

The floor is in the Linux dependencies of `src-tauri/Cargo.toml`, because `gtk` is in the Linux graph only.

The update to 0.3.8 was a one-time exception from the [seven-day cooldown](#seven-day-cooldown), for this crate and version only, because the release was one day old. Its whole source was compared with 0.3.6 first. The setting in `.cargo/config.toml` did not change; the override applied to one command:

```sh
CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE="0 days" cargo update -p field-offset --precise 0.3.8
```

For crates.io this has the same effect as `CARGO_RESOLVER_INCOMPATIBLE_PUBLISH_AGE=allow`, the override to use for an advisory fix: one sets the minimum age to zero, the other ignores it.

### serde and serde_json

The workspace calls both crates directly. The root `[workspace.dependencies]` floors are `serde = "1.0.230"` and `serde_json = "1.0.157"`, and both lock files, the root `Cargo.lock` and `core/fuzz/Cargo.lock`, follow them. The floors exclude:

| Excluded | Fixed in |
|---|---|
| RUSTSEC-2026-0649: deserializing `RawValue` from a map skips JSON validation | `serde_json` 1.0.157 |
| RUSTSEC-2026-0650: parsing a `Value` from untrusted input can overflow the stack | `serde_json` 1.0.157 |
| RUSTSEC-2026-0659: a `bool` map key can produce a non-UTF-8 error message | `serde_json` 1.0.156 |
| The yanked `serde`, `serde_core` and `serde_derive` 1.0.229 | 1.0.230 |

### libsqlite3-sys

RUSTSEC-2026-0459: SQLite before 3.54.0 can return uninitialized page-cache memory when a database is opened with a sibling `-wal` file whose page size differs from the database's. Iqleb reaches this code. The SQLite and GeoPackage readers open the user's file read-only through the bundled SQLite, which reads a `-wal` file beside it, and no Iqleb check compares the two page sizes. With an affected SQLite, a crafted database and `-wal` pair could therefore put stale process memory into the converted output.

The fix is `libsqlite3-sys` 0.39.0 or later, which `rusqlite` 0.41 is the first line to accept (`rusqlite` 0.40 requires `libsqlite3-sys` 0.38). The workspace requires `rusqlite` 0.44, which locks `libsqlite3-sys` 0.41.0 (SQLite 3.55.0) and holds the fix. Do not move `rusqlite` below 0.41.

From `rusqlite` 0.41, `Connection::progress_handler` takes `&mut self`, which shapes two places in the SQLite reader:

- The schema-size check (`check_schema_size` in `core/src/read/sqlite/tables.rs`) and the probe's `InterruptGuard` (`core/src/read/sqlite/probe.rs`) take the connection mutably. The guard hands the connection back through `Deref` while it is installed.
- The schema-size check prepares its schema query once under the budget handler, removes the handler, and prepares the query again to read the rows, because the handler cannot be removed while a statement borrows the connection.

The connection is opened by `connect` in `core/src/read/sqlite/connection.rs`.

### zstd, zbus and zvariant

These fixes are held by `Cargo.lock`:

| Advisories | Version with the fix | Arrives through |
|---|---|---|
| RUSTSEC-2026-0391 | `zstd` 0.13.4 | `arrow-ipc`, `parquet`, `apache-avro` and the `orc-rust` fork, which accept `zstd ^0.13`; `iqleb-core` also names `zstd` |
| RUSTSEC-2026-0395 to -0406 | `zstd-safe` 7.4.0 | `zstd` |
| RUSTSEC-2026-0740 (`zbus` 5.19.0), RUSTSEC-2026-0724 | `zbus` and `zbus_macros` 5.19.2 | `tauri-plugin-opener` alone, in the Linux desktop app |
| RUSTSEC-2026-0752 | `zbus` and `zbus_macros` 5.19.3, the locked version | `tauri-plugin-opener` alone, in the Linux desktop app |
| RUSTSEC-2026-0741 (`zvariant` 5.15.1) | `zvariant` 5.15.2 and `zvariant_utils` 4.2.1 | `tauri-plugin-opener` alone, in the Linux desktop app |

The workspace requirement `zstd = "0.13.5"` is a floor above the `zstd` fix, and the [feature bans](#feature-bans) cover the same crates. The `zbus` and `zvariant` versions are [lock-only advisory fixes](#lock-only-advisory-fixes). They were taken less than a day after their release, under the cooldown override for an advisory fix that cannot wait.

## Advisory exceptions in `deny.toml`

`deny.toml` ignores two advisories. An entry names one advisory id, so a vulnerability or unsound advisory filed later against the same crate still fails `cargo xtask deny`. `unused-ignored-advisory = "deny"` fails the gate when an entry no longer matches a locked crate.

| Advisory | Crate | Revisit by |
|---|---|---|
| RUSTSEC-2026-0543 | `chrono` | 2027-03-31 |
| RUSTSEC-2024-0429 | `glib` 0.18.5 | 2027-02-15 |

No check enforces a revisit date: an entry still applies after its date has passed. Maintainers do the revisit, and then remove the entry or set the next date.

A reachable vulnerability with no fix is not ignored. It blocks the release, and the project owner decides what to do.

### RUSTSEC-2026-0543: chrono is unmaintained

The advisory (2026-09-14) says `chrono` is unmaintained and that all versions are affected. It is informational, names no affected function and has no patched version, so no lock update clears it. The findings below are of 2026-11-19, with the advisory database at commit `074ea9a7`, unless they say otherwise.

`unmaintained = "workspace"` reports an unmaintained crate only when a workspace crate names it, and `iqleb-core` does (`chrono = "0.4"` in the root `[workspace.dependencies]`). `cargo tree --locked --offline -i chrono --depth 1 --target all` lists:

- `iqleb-core`;
- `arrow-array`, `arrow-arith`, `arrow-cast`, `arrow-csv`, `arrow-json` and `parquet` 59.3.3;
- `calamine` 0.39.0;
- `rust_xlsxwriter` 0.102.0 (its `chrono` feature, which Iqleb enables);
- `chrono-tz` 0.10.4;
- the `orc-rust` fork.

`chrono` converts between epoch counts and calendar dates, and parses and formats date, time and timestamp values read from a file. The current source of `iqleb-core` has 47 `chrono::` uses in twelve non-test files under `core/src`:

- `nested/`: `temporal.rs` and `json_text.rs`;
- `read/`: `avro/temporal.rs`, `csv/strict.rs`, `excel/cells.rs`, `dbf/cells.rs` and `binary_json/cbor.rs`;
- `write/`: `binary_json/cbor.rs`, `geodata/typed.rs`, `json/cells.rs`, `xlsx/cells.rs` and `ods.rs`.

The `arrow` crates use it the same way for temporal arrays, casts and time-zone offsets. A search for `Local::`, `Utc::now` and `Local::now` in the non-test sources of Iqleb, those six `arrow` and `parquet` crates, `calamine`, `rust_xlsxwriter`, `chrono-tz` and the fork finds nothing. The clock and the local-time-zone lookup, the part of `chrono` that touches the operating system, are compiled in by the `clock` feature and not called.

No open vulnerability matched 0.4.45, the version locked on that date. The database's only other `chrono` advisory, RUSTSEC-2020-0159 (`localtime_r`), is patched in `>=0.4.20`.

Iqleb cannot build without `chrono`: it is a required dependency of `arrow-array`, not a feature. The crates.io index lists `chrono ^0.4.40` as non-optional for every `arrow-array` from 59.0.0 to 59.3.3 and for 60.0.0 and 60.1.0; only `chrono-tz` is optional there, and the `orc-rust` fork turns it on.

The ignore does not cover RUSTSEC-2026-0555 (`chrono-tz` unmaintained). That advisory is in the database and is not reported, because no workspace crate names `chrono-tz`.

Remove the ignore when the advisory is withdrawn, a patched `chrono` is locked, or `iqleb-core` stops naming `chrono`. Replacing `chrono` in `iqleb-core` is a dependency decision of its own: `jiff` and `time` are new package names, and `arrow`'s temporal API returns `chrono` types. At each revisit, read `crates/chrono/` in the advisory database for new entries before extending the date.

### RUSTSEC-2024-0429: glib

The advisory covers the iterator of `VariantStrIter` in `glib` below 0.20. `glib` 0.18.5 is in the Linux desktop app only, through `tauri` > `muda` > `gtk` > `atk` > `glib`. Iqleb calls no `VariantStrIter`, and no manifest this project owns names `glib`.

No lock update clears it. With `tauri` 2.12.4 and `tao` 0.37.1 locked, `cargo update --dry-run -p glib`, `-p atk`, `-p gtk` and `-p muda` lock 0 packages; `-p tauri` (2.12.4 to 2.12.5) and `-p tao` (0.37.1 to 0.37.2) do not move `glib`.

The fix needs the gtk-rs 0.20 series. On 2026-11-15, no released tauri, muda, tao or wry carried it, and the upstream manifests said:

| Crate | Manifest read (`dev` branch) | Version there | gtk-rs dependency |
|---|---|---|---|
| muda | raw.githubusercontent.com/tauri-apps/muda/dev/Cargo.toml | 0.21.2 | `gtk = "0.18"` (default feature `gtk3`); an optional, non-default `gtk4 = "0.11"` feature |
| tao | raw.githubusercontent.com/tauri-apps/tao/dev/Cargo.toml | 0.37.2 | `gtk = "0.18"`, `gdkx11-sys` and `gdkwayland-sys` 0.18 |
| wry | raw.githubusercontent.com/tauri-apps/wry/dev/Cargo.toml | 0.57.2 | `webkit2gtk =2.0.2`, `gtk` (the same 0.18 series) |
| tauri | raw.githubusercontent.com/tauri-apps/tauri/dev/crates/tauri/Cargo.toml | 2.12.5 | `gtk = { version = "0.18", features = ["v3_24"] }` |

The versions locked on that day were `glib` 0.18.5, `gtk` 0.18.2, `atk` 0.18.2, `muda` 0.20.0, `tao` 0.37.1, `tauri` 2.12.4 and `wry` 0.57.0.

Revisit the entry by 2027-02-15, or sooner in any of these cases:

- tauri, muda, tao or wry releases with a gtk-rs 0.20 series;
- muda's gtk4 backend becomes selectable by tauri;
- Dependabot proposes such a bump.

## Advisory scans for a release candidate

The scans are development tooling; the shipped product stays offline. Each scan reads the committed lock file and never rewrites it. A scan that could not reach its advisory source is `SKIP`, never `PASS`.

### Commands

| Scan | Command | Result when nothing is wrong |
|---|---|---|
| Rust, whole workspace | `cargo xtask deny` (runs `cargo deny check`, cargo-deny 0.20.2 pinned in the xtask) | `advisories ok, bans ok, licenses ok, sources ok` |
| Frontend, shipped packages | `node scripts/ci/frontend-audit.mjs` (runs `pnpm audit --prod --json`) | `PASS: no known vulnerabilities`, exit 0 |
| Frontend, build and test tools | `node scripts/ci/frontend-audit.mjs --scope all` (runs `pnpm audit --json`) | the same |

`frontend-audit.mjs` prints the command, the pnpm version, the sha256 of `pnpm-lock.yaml` and the scan time in UTC. For each advisory it prints the id, package, severity, vulnerable and patched ranges, publish and update timestamps and dependency paths. Its test is `scripts/ci/frontend-audit.test.mjs`.

| Exit code | Meaning |
|---|---|
| 0 | `PASS` |
| 1 | `FAIL`: any vulnerability |
| 2 | Usage error |
| 3 | `SKIP`: pnpm missing, no network, registry error or unreadable output |

Run both scans by hand for a candidate:

- Nothing in `build` or the preflight runs the frontend scan, because it needs the npm registry.
- `cargo xtask deny` runs in the preflight only when `Cargo.toml`, `Cargo.lock` or `deny.toml` changes.

Build-tool findings (`--scope all`) are read separately from shipped-package findings. They are not shipped, but a compromised build tool can alter what ships, so they are assessed, not dismissed.

### Scan coverage per shipped artifact

The components are those of the [artifact-to-component map](releases/packaging-and-publishing.md#artifact-to-component-map-and-sbom-file-set). `cargo tree --locked -e normal --target all -p <package>` lists the normal closure of a package.

| Component (artifacts) | Package and workspace crates in its normal closure | Covered by |
|---|---|---|
| CLI (`iqleb-cli-x64.exe`, `iqleb-cli-x64.tar.gz`, `iqleb-cli-macos-universal.tar.gz`, the Windows installer, the `.deb`, the `.dmg`) | `iqleb-cli`, `iqleb-addons`, `iqleb-addon-runner`, `iqleb-core`, `iqleb-formats`, `iqleb-image` | `cargo xtask deny` |
| Desktop app (`iqleb-windows-x64.zip`, the Windows installer, the `.deb`, the `.dmg`) | `iqleb`, `iqleb-core`, `iqleb-formats`, `iqleb-image`, `iqleb-shell-ext` | `cargo xtask deny` |
| Shell extension DLL (`iqleb-windows-x64.zip`, the Windows installer) | `iqleb-shell-ext`, `iqleb-formats` | `cargo xtask deny` |
| Sparse MSIX (`iqleb-windows-x64.zip`, the Windows installer) | no crates: a manifest and logo assets | nothing to scan |
| Frontend bundle (embedded in the desktop app) | the production closure of `pnpm-lock.yaml` | `node scripts/ci/frontend-audit.mjs` |

`cargo xtask deny` walks every workspace member, so it covers all three Rust components. It also includes `xtask`, `bench` and dev-dependencies, which over-includes rather than omits. To place a finding in a component, run `cargo tree -i <crate>` per package.

### Recorded scans

Both scans ran on Linux x86_64 with cargo 1.97.0, rustc 1.97.0, cargo-deny 0.20.2 and pnpm 10.33.0. Both scanned the main branch, not a release candidate. The targets and features of the scan of 2026-11-24 are those of `[graph]` in `deny.toml` (five desktop targets, all features); the frontend scan has no target.

| | 2026-11-05 | 2026-11-24 |
|---|---|---|
| node | v22.23.4 | v22.23.5 |
| `Cargo.lock` sha256 | `557c692e1fc37829de77d0820b168588dfb8351a4172f6105260ca2bbd43f949` | `adb931b13e88ef727e4f3d2424ad9ac4ca7d369ba1b46c1acdfad58b6d7dab7b` |
| `pnpm-lock.yaml` sha256 | `f6284284f9cd223f48973373e08a74111af5fe55ad5c4898f2bd1f8eb5a6c748` | `202d58b38abcb5764b12cbc5a378684b3f0cf8072a9d323950280f7957843351` |
| RustSec advisory-db commit | `965bf9ad083b58e6340d65829d85217b18be9290` (2026-11-03T21:34:28+01:00) | `52384ab5581a4487b62c549eef95cf7ba7e8bad5` (2026-11-23T17:01:22+01:00) |
| `cargo xtask deny` | FAIL, exit 1: `advisories FAILED, bans ok, licenses ok, sources ok` | PASS, exit 0: `advisories ok, bans ok, licenses ok, sources ok`; 25 warnings, all `duplicate` (more than one locked version of a crate), no errors |
| `node scripts/ci/frontend-audit.mjs` | PASS (six production packages) | PASS, exit 0, scanned at 2026-11-24T02:47:31Z |
| `node scripts/ci/frontend-audit.mjs --scope all` | PASS | PASS, exit 0, scanned at 2026-11-24T02:47:34Z |

On 2026-11-05, `npm_config_registry=http://127.0.0.1:1 node scripts/ci/frontend-audit.mjs` gave SKIP, exit 3 (`ECONNREFUSED`), which shows that an unavailable scan is not a pass.

On 2026-11-24, `cargo deny --manifest-path core/fuzz/Cargo.toml --config deny.toml check advisories` found no advisory that matches `core/fuzz/Cargo.lock`. The command exits non-zero only with two `advisory-not-detected` errors, because the two workspace ignores match nothing in that lock file. The fuzz harness is for development only and is not shipped.

The scan of 2026-11-05 reported three findings. None appears in the scan of 2026-11-24:

| Finding | Locked on 2026-11-05 | Fixed in |
|---|---|---|
| RUSTSEC-2026-0433, pulldown-cmark quadratic parsing of nested image wikilinks with `ENABLE_WIKILINKS` | 0.13.5 | 0.13.6 |
| yanked `async-executor` | 1.14.0 | 1.14.1 |
| RUSTSEC-2026-0436, calamine panic and unbounded allocation in the CFB/OLE2 parser | 0.37.0 | 0.38.0 |

The advisories that concern the lock file of 2026-11-24 are listed below. None fails the gate, and none is a release blocker. The frontend scans report no advisory in either scope.

| Advisory | Crate, locked version | Affected | Shipped in | Reachability | Status |
|---|---|---|---|---|---|
| RUSTSEC-2026-0594 | `cookie` 0.18.3 | below 0.18.3 | desktop app only (through `tauri`, `tauri-runtime`, `wry`) | no workspace crate calls `cookie` | Not affected: the locked version has the fix, and the [version floor](#crates-that-iqleb-does-not-call) keeps it |
| RUSTSEC-2024-0429 | `glib` 0.18.5 | below 0.20 | desktop app on Linux only (`.deb`); absent from the Windows desktop build, the CLI and the shell extension | Iqleb calls no `VariantStrIter` | [Exception in `deny.toml`](#rustsec-2024-0429-glib) |
| RUSTSEC-2026-0543 (informational, unmaintained) | `chrono` 0.4.45 | all versions | CLI and desktop app, every target; absent from the shell extension | calendar arithmetic, parsing and formatting only; the clock and local-time-zone code is not called | [Exception in `deny.toml`](#rustsec-2026-0543-chrono-is-unmaintained) |

### What the scans cannot show

- Unpublished and unreported issues: both scans compare versions with advisories someone already filed. They say nothing about undiscovered defects, and nothing about the C code a `-sys` crate compiles beyond the crate's own advisories (see [C code bundled by `-sys` crates](#c-code-bundled-by--sys-crates)).
- Reachability: an advisory match means a vulnerable version is locked, not that Iqleb calls the vulnerable function. Each ignore carries a written reachability reason; nothing enforces it except the feature bans.
- Staleness: `pnpm audit` prints no database date; the scan time is when the registry answered. `cargo deny` uses the local advisory-db checkout, which can be older than the live database, so a record names its commit and date. A green result is evidence for that time and lock file only; rescan after any lock file change.
- Contents of an artifact: `cargo deny` walks the whole workspace for the five desktop targets and all features, so it also covers the Windows shell extension and the desktop crate. The frontend scan covers `pnpm-lock.yaml`, whose production packages are `@tauri-apps/api`, `@tauri-apps/plugin-dialog`, `react` and `react-dom` and their dependencies. Neither says which of those packages a given artifact contains. [Scan coverage per shipped artifact](#scan-coverage-per-shipped-artifact) places a finding from the lock file, not from a built artifact; the SBOM files of a release list the packages per component and target.
- Lock files outside both scans: `core/fuzz/Cargo.lock` (the fuzz harness) is checked only by the separate command under [Recorded scans](#recorded-scans), and `tools/mockdata/uv.lock` (the Python test-data generator) by no scan. Neither is shipped.
- Unmaintained transitive crates: `unmaintained = "workspace"` reports an unmaintained crate only when a workspace crate names it, so an unmaintained crate deeper in the tree passes.
- Prerequisites and system libraries: libraries the host supplies (a system `liblzma` or libbzip2 found by `pkg-config`, WebView2, WebKitGTK) are outside both scans.
- Packaged files: neither scan inspects a downloaded candidate package. Rescan the final candidate when it is chosen.

An unavailable or stale source is not a pass. `frontend-audit.mjs` exits 3 with `SKIP` when the registry did not answer. `cargo xtask deny` fetches the advisory database first and exits 1 with `failed to fetch advisory database` when it cannot (seen on 2026-11-24 with the proxy pointed at a closed port). `cargo deny --offline check`, however, passes against whatever local checkout exists, so an offline run is not a candidate result.

## C code bundled by `-sys` crates

`cargo deny` reads only a crate's declared license, so `deny.toml` does not check the license of C source that a `-sys` crate compiles. This table records it. Every row was read in the crate source that `cargo fetch --locked` put under `~/.cargo/registry/src` for the versions in `Cargo.lock`, and each crate's place in the graph from `cargo tree --locked --offline -i <crate>`.

| Crate (version in `Cargo.lock`) | Reached through | C code it compiles | License of the C code (file read) | Declared crate license |
|---|---|---|---|---|
| `bzip2-sys` 0.1.13+1.0.8 | `bzip2` 0.5.2, `iqleb-core` | libbzip2 1.0.8 of 13 July 2019 (`bzip2-1.0.8/`) | BSD-style, four clauses, copyright 1996-2019 Julian R Seward (`bzip2-1.0.8/LICENSE`) | `MIT/Apache-2.0` |
| `libsqlite3-sys` 0.41.0 | `rusqlite` 0.44.0 with `bundled`, `iqleb-core` | SQLite 3.55.0 amalgamation (`sqlite3/sqlite3.c`, `#define SQLITE_VERSION "3.55.0"`) | The source says "The author disclaims copyright to this source code" and carries a blessing instead of a license (`sqlite3/sqlite3.c`, line 35 onward); the public-domain claim is the author's own and no license file ships | `MIT` |
| `liblzma-sys` 0.4.9 | `liblzma` 0.4.9, `iqleb-core` | xz 5.8.4 liblzma (`xz/src/liblzma/api/lzma/version.h`): `common`, `lzma`, `lz`, `check`, `delta`, `rangecoder`, `simple` and the two `tuklib` files named in `build.rs`; the multithreaded files only with the `parallel` feature, which is off | 0BSD for liblzma (`xz/COPYING`, `// SPDX-License-Identifier: 0BSD` in the compiled files) | `MIT OR Apache-2.0` |
| `zstd-sys` 2.2.0+zstd.1.6.0 | `zstd-safe` 7.4.2, `zstd` 0.13.6, `apache-avro`, `arrow`, `parquet`, `orc-rust` and `iqleb-core` | zstd 1.6.0 `lib/common`, `compress`, `decompress`, `dictBuilder` and `legacy` (`build.rs`); the seekable format only with the `seekable` feature, and the `cmake` and `rust-backend` builds only with their features, all off | Dual: "licensed under both the BSD-style license (`LICENSE`) and the GPLv2 (`COPYING`) ... select, at your option, one" (`zstd/lib/zstd.h`). Iqleb takes the BSD terms. The legacy decoders `zstd/lib/legacy/zstd_v01.c` to `zstd_v07.c` also carry Yann Collet's "BSD 2-Clause License" header, as in 1.5.7; 2.2.0 names it in `LICENSE.BSD-2-Clause` | `BSD-3-Clause AND BSD-2-Clause` (`BSD-3-Clause` up to 2.1.2) |

Recheck when any of these crates changes version in `Cargo.lock`: re-read the license file and the `build.rs` file list, and update the row.

The table covers these four crates only. Other crates that compile C or C++ (for example under the Tauri graph) are not audited.

### bzip2 and the OSI and FSF lists

SPDX names the text `bzip2-1.0.6`. The SPDX list data read from `raw.githubusercontent.com/spdx/license-list-data` (the `bzip2-1.0.6` details file of the JSON data, list version `8791eda`) has `isOsiApproved` false and no FSF-free flag for it. The FSF's own list was not reachable on 2026-12-23, so whether it lists the license is unknown.

In a normalized comparison, the 1.0.8 `LICENSE` differs from the SPDX text only in rules of dashes, the copyright years (1996-2019), the contact address and the version and date lines. The license text allows use and redistribution with conditions, so it passes the open-source and no-restriction tests of rule 3 as read. It is not on `deny.toml`'s allow-list. `cargo xtask deny` still passes, because it reads only the license that `bzip2-sys` declares, `MIT/Apache-2.0`; no check fails if the C license changes.

### liblzma and the LGPL code

`xz/COPYING` says the GNU `getopt_long` code in `xz/lib/` is LGPLv2.1+ and is compiled only into the command-line tools. `liblzma-sys`'s `build.rs` lists only the `src/liblzma` directories above and two `src/common` files, so `xz/lib/getopt*.c` is not compiled. It is present in the crate archive, with the GPL and LGPL texts, and is not linked.

### System libraries

The table describes the bundled copies. A build can link the host's library instead, and the license of a system library is not checked:

- `liblzma-sys` links a system `liblzma` 5.8.0 or newer that `pkg-config` finds, and then compiles nothing, unless the build is for MSVC or `static` is on.
- `bzip2-sys` also tries `pkg-config` unless `static` is on, and can then link the host's libbzip2.

## Third-party notices

Every release artifact must carry the notices the dependency licenses require. `THIRD-PARTY-NOTICES.md` is generated from the locked graph by `cargo xtask gen-third-party-notices`; see [the legal index](../legal/README.md) for the sources.

After any change to `Cargo.lock`, to `core/fonts/`, to `public/licenses/` or to `docs/legal/bundled-notices.md`, run `cargo fetch --locked` once, then `cargo xtask gen-third-party-notices`, and commit the result. The `third-party-notices` step of the full preflight runs `--check` and fails on a stale file.

### Release notices

The application build puts the notices in two places:

- The Tauri bundle: `src-tauri/tauri.conf.json` sets `copyright`, `license` and `licenseFile`, and ships the notices as a bundle resource (`bundle.resources`) and in the `.deb` under `/usr/share/doc/iqleb/` (`bundle.linux.deb.files`).
- The desktop `dist`: it carries a copy in its `licenses` folder, written from the root file by `vite.config.ts`.

The release workflow `.github/workflows/release.yml` adds and checks the notices per artifact:

| Artifact | How the notices get in | Check |
|---|---|---|
| Windows zip | `cargo xtask stage-install-dir` copies `LICENSE` and `THIRD-PARTY-NOTICES.md` into the staged directory (the `stage_notices` call in `xtask/src/stage.rs`), and `Compress-Archive` zips that directory | `check-release-layout --layout windows-zip` |
| Windows installer | `cargo xtask stage-install-dir` stages the same notices into `target/installer-files`, and `pnpm tauri bundle --bundles nsis` builds the published `*-setup.exe` | The `windows` job installs that file silently on its runner, and `check-release-layout --layout windows-installer` verifies the installed copy; `scripts/windows/installer-lifecycle.ps1` runs the same check locally |
| Standalone `iqleb-cli-x64.exe` | The `windows` job publishes `LICENSE` and `THIRD-PARTY-NOTICES.md` as release assets next to it; both are provenance subjects | `verify-checksums` expects both in the `windows` and `publish` jobs |
| CLI tarballs (Linux and macOS) | `tar` packs `LICENSE` and `THIRD-PARTY-NOTICES.md` next to `iqleb` | `check-release-layout --layout cli-tarball` on the extracted tarball |
| `.deb` | The Tauri bundle, as above | `dpkg-deb -x` unpacks it, and `check-release-layout --layout deb` verifies the notices file under `/usr/share/doc/iqleb/` |
| macOS `.dmg` | The app carries the notices in `Contents/Resources` | The `macos` job checks the file |

Known gap: no workflow run has yet exercised the two release assets beside the standalone CLI or the check of the installed copy.

### `symphonia` under MPL-2.0

Iqleb keeps `symphonia` (MPL-2.0) and complies through the third-party notices. MPL-2.0 is on the `deny.toml` license allow-list (the `"MPL-2.0"` entry) and is permitted by rule 3.

| Crates | How they are held |
|---|---|
| `symphonia-core`, `symphonia-bundle-mp3`, `symphonia-codec-vorbis` | direct dependencies, pinned with `=0.6.1` by the `symphonia-*` keys in `core/Cargo.toml` |
| `symphonia-common`, `symphonia-metadata` | transitive, locked at 0.6.1 in `Cargo.lock` |

They are linked unmodified. The MPL-2.0 section 3.2 source statement is the `MPL-2.0 source availability` section of `THIRD-PARTY-NOTICES.md`, which names each crate with its crates.io page and `.crate` URL.

## Exact pins in a published crate

`core/Cargo.toml` names nine dependencies with an exact `=` requirement:

| Crates | Used for |
|---|---|
| `harfrust`, `unicode-bidi`, `icu_segmenter`, `subsetter` | the text stack of [the text-layout decision](../architecture/decisions/text-layout-shaping-font-policy.md) |
| `icu_normalizer` | output names, and attachment names in an RTFD bundle, that differ only in Unicode form |
| `symphonia-bundle-mp3`, `symphonia-core`, `symphonia-codec-vorbis` | the [media-engine decision](../architecture/decisions/media-engine.md) |
| `tiny-skia` | slide drawing |

The pins have a cost for a caller. Cargo keeps one version per compatible line, so a caller whose own graph needs, say, `harfrust` 0.16.3 cannot resolve next to `iqleb-core`'s `=0.16.2`. A range would let both pick one version.

They stay for 0.1.x because generated PDFs and decoded audio are compared byte for byte in tests, and a newer shaper, segmenter or decoder can change those bytes without changing its API. The pins of the text stack, the `symphonia` crates and `tiny-skia` are the versions that recorded decisions examined. `iqleb-core` 0.1 is a preview whose API can change in any release, so its [README](../../core/README.md) also tells callers to pin `iqleb-core` itself exactly.

Revisit the pins before 1.0. At the same time, maintainers reconsider `#[non_exhaustive]` on the public error and format enums ([library API review](../architecture/library-api-review/caller-review-and-checks.md)). Move a pin to a range only with a test run that shows the outputs do not change across the range.
