pub(super) const USAGE: &str = "\
usage: cargo xtask gen-sparse-package --publisher <cert-subject> \\
           [--version <1.2.3[.4]>] [--arch <x64|arm64>] [--out-dir <dir>]
       cargo xtask gen-store-package --publisher <cert-subject> \\
           [--package-name <name>] [--display-name <name>] \\
           [--publisher-display-name <name>] [--version <1.2.3[.4]>] \\
           [--arch <x64|arm64|x86|neutral>] [--exe <path>] [--cli <path>] \\
           [--dll <path>] [--out-dir <dir>] [--listing-assets-dir <dir>] \\
           [--manifest-only]
       cargo xtask stage-install-dir [--exe <path>] [--dll <path>] \\
           [--msix <path>] [--out-dir <dir>]
       cargo xtask check-release-layout --layout <windows-zip|windows-installer|windows-store|cli-tarball|deb> \\
           --dir <dir>
       cargo xtask check-pe-imports [--report] <file>...
       cargo xtask sha256sums [--out <path>] [--dir <dir>] [<file>...]
       cargo xtask sbom-files [--job <windows|linux|macos>] [--format <names|table>]
       cargo xtask frontend-sbom [--out <file>] [--root <dir>]
       cargo xtask sbom-manifest --dir <dir> --source-sha <sha> --out <file>
           [--without-macos]
       cargo xtask deny [<cargo-deny check args>...]
       cargo xtask fuzz-smoke (--minutes <N> | --per-target-seconds <S>) \\
           [--targets <a,b,...>]
       cargo xtask release-notes [--version <x.y.z>] [--date <YYYY-MM-DD>] \\
           [--dir <dir>] [--changelog <path>] [--out <path>] \
           [--body <path>] [--without-macos] [--signed-windows]
           [--write | --from-changelog]
       cargo xtask preflight [--profile <fast|full>] [--merged [--base <commit>]] [--msrv] \
           [--test-threads <N>] [--skip <step>]...
       cargo xtask test [<cargo test args>...]
       cargo xtask test-map <run|list|record> [--base <ref>] [--head <ref>] [--wide] [--from-scratch]
       cargo xtask pr-evidence [--fetch]
       cargo xtask api-surface [--json <file> --preview-json <file>] \\
           [--list <file>]
       cargo xtask merge-check [<pr-ref>] [--base <branch>] [--tests] \\
           [--pr-body <file>]
       cargo xtask merge-check --batch <pr-head-sha>... [--base <branch>] \\
           [--tests | --full] [--bisect] [--pr-body <file>]...
       cargo xtask merge-check --expect-tree <tree-sha> [--base <branch>]
       cargo xtask gen-linux-actions [--out-dir <dir>]
       cargo xtask gen-macos-actions [--out-dir <dir>]
       cargo xtask gen-frontend-formats [--check] [--out <path>]
       cargo xtask gen-ipc-contract [--check] [--out <path>]
       cargo xtask gen-site-data [--check | --release <x.y.z> | --check-released <x.y.z>] \\
           [--out <path>]
       cargo xtask gen-test-registry [--check]
       cargo xtask verify-checksums [--dir <dir>] [--out <path>] \\
           --expect <name>...
       cargo xtask gen-cli-docs [--out-dir <dir>]
       cargo xtask gen-sample-images [--out-dir <dir>]
       cargo xtask bench generate [--tier smoke|standard|large] [--corpus-dir <path>] \\
           [--force]
       cargo xtask bench run [--tier smoke|standard|large] [--group all|tabular] \\
           [--threads single|default|both] [--iterations <N>] [--warmup <N>] \\
           [--cold-cache] [--bin <path>] [--tools <csv>] [--corpus-dir <path>] \\
           [--output <path>] [--markdown <path>]
       cargo xtask bench stress [--tier smoke|standard|large] [--budgets <csv>] \\
           [--docker] [--ulimit-probe] [--bin <path>] [--corpus-dir <path>] \\
           [--output <path>] [--markdown <path>]
       cargo xtask bench render --input <json> [--output <md>]
       cargo xtask gen-agent-skills [--check]
       cargo xtask hostile-replay [--reader <name>] [--exe <path>] [--verbose]
       cargo xtask damage-replay [--format <name>] [--budget <N>] [--seed <S>] \
           [--exe <path>] [--fixtures <dir>] [--accepted <file>]
       cargo xtask producer-replay [--producer <name>] [--require-all] [--exe <path>] \
           [--python <path>] [--expected <file>]
       cargo xtask agent-parity
       cargo xtask alloc-lint [--print | --summary | --rewrite-moves]
       cargo xtask lock-packages
       cargo xtask network-crates
       cargo xtask unused-deps
       cargo xtask unused-pub
       cargo xtask gen-third-party-notices [--check] [--root <dir>]
       cargo xtask agent-config-check
       cargo xtask independent-readers
       cargo xtask run <cli|desktop|explorer|all> [-- <args>...]
       cargo xtask build-all [--release]
       cargo xtask clean [--agent [--dry-run] [--deep]]

preflight:
  Runs fast development checks or the full CONTRIBUTING.md pre-PR checklist.
  Full is the default PR gate; fast is the commit-time feedback loop.
  Eligible comment-only diffs skip code checks. Run `cargo xtask preflight
  --help` for flags, step lists, and the comment-only PR command.

deny:
  Runs cargo-deny's supply-chain checks (advisories, licenses, bans,
  sources) against deny.toml. Requires cargo-deny; forwards any arguments
  to `cargo deny check`.

fuzz-smoke:
  Runs the cargo-fuzz targets for a bounded time under an RSS limit with
  seed corpora and crash minimisation. Requires nightly and cargo-fuzz; run
  `cargo xtask fuzz-smoke --help` for flags.

independent-readers:
  Runs the ignored ODT writer tests against LibreOffice (soffice) and pandoc,
  and the ignored PDF render test against pdftoppm (poppler-utils), when
  they are on PATH. Prints FOUND or SKIP per tool and a final PASSED or
  SKIPPED line; exits non-zero when a check fails. See
  docs/engineering/independent-readers.md.

gen-sparse-package flags:
  --publisher   REQUIRED. Must byte-match the subject of the certificate
                that will sign the package (e.g. \"CN=Ahed Jneed\"), or
                registration fails on end machines.
  --version     Package version; padded to four numeric parts.
                Default: this workspace's version.
  --arch        ProcessorArchitecture. Default: x64.
  --out-dir     Staging directory to (re)create.
                Default: target/sparse-package.

gen-store-package flags:
  --publisher               REQUIRED. Partner Center or dev cert subject.
  --package-name            Identity Name. Default: AhedJneed.Iqleb.
  --display-name            App and tile DisplayName. Default: Iqleb.
  --publisher-display-name  PublisherDisplayName. Default: Iqleb.
  --version                 Package version; padded to four numeric parts.
                            Default: this workspace's version.
  --arch                    x64, arm64, x86 or neutral. Default: x64.
  --exe / --cli / --dll     Built binaries to stage. Defaults:
                            target/release/iqleb-app.exe,
                            target/release/iqleb.exe,
                            target/release/iqleb_shell_ext.dll.
  --out-dir                 Staging directory. Default: target/store-package.
  --listing-assets-dir      Optional directory for Partner Center listing PNGs
                            (store-logo-300x300.png, box-art-1080x1080.png,
                            poster-art-720x1080.png).
  --manifest-only           Write AppxManifest.xml and Assets/ without
                            requiring or copying binaries and notices.

stage-install-dir flags:
  --exe / --dll / --msix   Built artifacts to stage. Defaults:
                           target/release/iqleb-app.exe,
                           target/release/iqleb_shell_ext.dll,
                           target/iqleb-sparse.msix.
  --out-dir                Install directory to (re)create.
                           Default: target/install-dir.

check-pe-imports flags:
  --report  Print the imports and exit 0 even when a refused library is
            imported.
  <file>    Windows executables or DLLs; the import and delay-load import
            tables are read. Refused list: docs/engineering/windows-imports.md.

sha256sums flags:
  --out    Checksum manifest to write. Default: SHA256SUMS.
  --dir    Checksum every regular file directly inside <dir> (repeatable);
           the output file itself is always skipped.
  <file>   Explicit files to include, on top of any --dir contents.

check-release-layout flags:
  --layout  Deliverable <dir> holds: windows-zip (the stage-install-dir
            output), windows-installer (the NSIS install directory),
            windows-store (the full non-sparse MSIX staging directory),
            cli-tarball (the extracted CLI tarball) or deb (the extracted
            payload).
  --dir     Directory the deliverable was extracted or staged into.
  Fails, naming each file, when a notice file declared for the layout is
  missing or empty.

sbom-files flags:
  --job     Only the SBOM files this release.yml job produces. Default: all.
  --format  names (default): one file name per line, the list a
            `verify-checksums --expect` call needs. table: name, job,
            package and target, tab separated.

frontend-sbom flags:
  --out     File to write the CycloneDX 1.3 JSON to. Default: stdout.
  --root    Checkout to read. Default: the repository root.
  Renders the production closure of pnpm-lock.yaml; needs no node_modules
  (a licence is NOASSERTION when the package is not installed).

sbom-manifest flags:
  --dir         Directory with every deliverable and SBOM file of the build jobs.
  --source-sha  Full commit id the deliverables were built from.
  --out         File to write the JSON manifest to.
  --without-macos
                The release has no macOS files, because that build failed.
  Fails on a missing or unmapped file, or an SBOM whose package, version or
  target does not match its file name.

verify-checksums flags:
  --dir     Directory whose files the manifest claims to cover.
            Default: current directory.
  --out     Checksum manifest to read. Default: SHA256SUMS (in --dir).
  --expect  One expected file name per occurrence (repeatable); `*` matches
            any run of characters. The manifest must cover exactly the
            expected set: every entry matches one pattern and vice versa.

release-notes flags:
  --version  Version for the section heading. Default: the workspace version.
  --date     Release date, YYYY-MM-DD. Default: today (UTC).
  --dir      Fragment directory. Default: docs/changes.
  --changelog
             Changelog to write or read. Default: CHANGELOG.md.
  --out      Write the section here. Default: stdout.
  --body     Write the GitHub Release text here, within GitHub's length limit.
  --without-macos
             Say in the --body text that the release has no macOS files.
  --signed-windows
             Say in the --body text that the Windows files are signed.
  --write    Also splice the section into CHANGELOG.md.
  --from-changelog
             Take the version's section from the changelog instead of
             assembling it. Cannot be combined with --write.

test:
  Runs `cargo test` with the full preflight's own arguments (--workspace
  --locked --no-fail-fast --features iqleb/ts-export) followed by yours, so a
  narrow run reuses every artifact the preflight builds instead of compiling
  a second feature set. Needs `--no-run` (the warm-up) or at least one
  argument after `--`, so it never runs every test binary. Example:
  cargo xtask test --test integration -- count_wording::

test-map:
  Runs the tests that a change can affect, by xtask/test-map.zst.
  run     Build and run them for the work tree against --base (default: the
          merge base with origin/main). Fails when it must run every test.
  list    Name the recorded tests, for the work tree or --head. Builds nothing.
  record  Linux only: record a map for HEAD, from the present map unless
          --from-scratch.
  --wide  Every test that executed the change, not a sample when these are more
          than 1,000, every test that it could affect by name, however
          indirectly, and the tests that always run.
  See docs/ci/test-map.md.

merge-check:
  Merges the head (or, with --batch, every head in order) into origin/<base>
  in a throwaway worktree and runs fmt, clippy, clippy-features, ipc-contract,
  frontend-formats and agent-skills there. --batch also runs test-hygiene
  (node scripts/ci/test-hygiene.mjs --base origin/<base>) on the merged
  commit, so a host-dependent test added by any head fails the batch;
  --full adds the per-crate test commands after it. Every --batch step
  prints PASS or FAIL with its time.
  A clean exit 0 records HEAD and base for pr-evidence.

gen-linux-actions flags:
  --out-dir  Directory to (re)write nautilus/, kde/ and xfce/ into.
             Default: scripts/linux.
  Also rewrites src-tauri/linux/iqleb.desktop and the targets table in
  docs/platform/linux/04-registered-extensions-and-their-targets.md.

gen-macos-actions flags:
  --out-dir  Directory to (re)write 'Convert with Iqleb.workflow' into.
             Default: scripts/macos.

gen-frontend-formats flags:
  --check    Fail if src/formats.generated.ts differs from what iqleb_formats
             currently renders, without writing anything. The pre-commit hook
             runs this.
  --out      File to (re)write. Default: src/formats.generated.ts.

gen-site-data flags:
  --check           Fail if website/data/formats.json differs from what
                    iqleb_formats currently renders, without writing anything.
                    The fast preflight profile runs this.
  --release         Rewrite the file, giving every key with no release yet this
                    version as its first release.
  --check-released  Fail if any key has no first release, or one newer than
                    this version.
  --out             File to read and write. Default: website/data/formats.json.

gen-ipc-contract flags:
  --check    Compare src/ipc.generated.ts against what the Rust IPC contract
             (Tauri command/event names, shared constants, error kinds, and
             DTOs) currently renders and fail on any difference, without
             writing anything. The fast preflight profile runs this.
  --out      File to (re)write. Default: src/ipc.generated.ts.

gen-cli-docs flags:
  --out-dir  Directory to (re)write completions/ and man/ into.
             Default: repository root.

gen-sample-images flags:
  --out-dir  Directory to write the manual-test image fixtures into.
             Default: data/test_datasets/images (git-ignored; these are
             regenerated, not committed). See docs/platform/win11-image-testing.md.

bench flags:
  generate      Write the deterministic real-scale benchmark corpus and its
                manifest.json (docs/engineering/benchmark-methodology.md).
  --tier        smoke (default), standard (~1 GiB CSV) or large (multi-GB).
  --corpus-dir  Corpus root; the tier is written to <path>/<tier>/.
                Default: target/bench-corpus/real-scale-v1.
  --force       Regenerate even when manifest.json matches every fixture.
  run           Time the release iqleb and the installed baseline tools on the
                corpus, check every output and write benchmark-results.v1.json.
                Exit 1 when a tool fails or an output does not hold the data.
  --threads     single, default or both (default).
  --iterations  Timed rounds; default 3, or 5 for the standard tier.
  --warmup      Untimed rounds before them; default 1.
  --cold-cache  Drop the input from the page cache before each round (Linux).
  --bin         Measure this iqleb instead of building target/release/iqleb.
  --tools       Baseline tools to run, by ID; iqleb always runs.
  --output      Default: target/bench-results/run-<tier>.v1.json;
                stress writes stress-<tier>.v1.json.
  --markdown    Also write the rendered tables here.
  stress        Convert under small memory budgets, below the budget floor, with an
                interruption and under a 512 MiB cap (Linux), and check the
                peak memory, the outputs and that no temporary file stays.
  --budgets     Memory budgets in MiB, at least 256; default 256,512.
  --docker      Also convert in a 512 MiB container; needs the image
                debian:stable-slim, which is never downloaded.
  --ulimit-probe  Also find the smallest address space that converts (Linux).
  render        Render a result file as Markdown, to stdout or --output.

gen-agent-skills flags:
  --check    Compare every generated skill file against what the canonical
             SKILLS array currently renders and fail on any difference,
             without writing anything. The fast preflight profile runs this.

agent-parity:
  Checks that specific facts shared between .claude/agents/*.md and
  .codex/agents/*.toml haven't silently drifted apart on one side. Takes no
  flags.

api-surface:
  Builds the rustdoc JSON of iqleb-core with the unstable-api feature and
  with default features (RUSTC_BOOTSTRAP=1, --document-hidden-items) into
  <target>/api-surface and runs scripts/api-surface.mjs --check --preview
  against docs/architecture/library-api-surface.tsv. Exit 1 when a public
  path, its kind, members, trait impls, doc-hidden or cfg flag differs from
  the list, or the default build reaches a path not tagged keep. Prints
  SKIP api-surface - <reason> and exits 0 when the JSON cannot be built
  (no registry cache offline, a compiler that refuses the flags) or the
  list was made with another format_version.
  --json, --preview-json  Compare these two files instead of building.
  --list                  The list to compare with.

alloc-lint:
  Scans non-test Rust under core/src and iqleb-image/src for allocations
  (with_capacity, vec![x; n], reserve, resize, read_exact, read_to_end,
  repeat) sized by something that is not a literal, a const or a charged
  helper call. Fails on a site missing from
  .agents/policy/alloc-lint-allowlist.txt and on an entry that no longer
  matches a site. --print writes the current sites as allowlist entries;
  --summary prints the count per crate and family. --rewrite-moves rewrites
  the path of an entry whose snippet equals that of exactly one unmatched site
  at a different path and prints each rewrite; it never adds, deletes or edits
  a snippet.

lock-packages:
  Prints the packages Cargo.lock adds and removes against the merge base of
  HEAD and origin/main. Prints SKIP: Cargo.lock unchanged when it is
  identical. Fails when a package name the merge base lacks is added and no
  line starting with DECISION: is in a commit message in origin/main..HEAD or
  in the file named by IQLEB_PR_TEXT. Takes no flags. The full preflight profile runs it as lock-packages.

network-crates:
  Fails when a network crate named in deny.toml appears in the dependency tree
  of iqleb-cli, iqleb-core or iqleb-shell-ext, or in the desktop app outside
  the deny.toml `wrappers` entries. Needs the cargo cache. Takes no flags. The
  full preflight profile runs it as network-crates.

unused-deps:
  Fails when a workspace member declares a dependency that its Rust sources
  never name: a normal dependency in src/, a build dependency in build.rs, a
  dev-dependency in any other file of the member. Dependencies kept on purpose
  are listed in KEPT_DEPENDENCIES of xtask/src/unused.rs; an entry that is used
  or no longer declared fails too. Local state only. Takes no flags. The xtask
  tests run it on the repository.

unused-pub:
  Fails when an unrestricted `pub` item in src/ of iqleb, iqleb-bench, iqleb-cli or
  xtask is named nowhere else in the repository's Rust sources; a `pub use` is not a
  use. Items are matched by name, so one that shares its name with another
  identifier passes. Local state only. Takes no flags. The xtask tests run it
  on the repository.

gen-third-party-notices:
  Writes THIRD-PARTY-NOTICES.md from the locked dependency graph, the licence
  files in the local cargo cache (run cargo fetch --locked first) and the
  repository's own notices. --check fails when the committed file differs from a
  fresh render, without writing. --root names another checkout. The full
  preflight profile runs --check as third-party-notices.

pr-evidence:
  Prints the PR Evidence block: origin/main sha and whether HEAD contains it,
  HEAD, its tree, the branch, whether the working tree is clean, the host, and
  the preflight summary saved by the last full run in this worktree. The last
  line, `PREFLIGHT ON THE FINAL HEAD: yes` or `NO (<reason>)`, is yes only when
  that run covered the current HEAD on a clean tree with no required step
  skipped. A moved origin/main is accepted when the files it changed do not
  overlap the branch's .rs or manifest files, or when a clean merge-check run
  recorded this HEAD and base; the `Base lag` line reports the commits behind,
  the overlapping files and whether merge-check passed. Needs no network and
  no built preflight; --fetch runs `git fetch origin main` first. Base is
  origin/main when HEAD contains it, else the saved preflight's BASE when HEAD
  contains that; otherwise no block is written and the command fails, naming
  the fix: merge origin/main into the branch and rerun the preflight.

agent-config-check:
  Parses every tracked .claude/agents/*.md and .codex/agents/*.toml role
  file and confirms the role matrix is complete (no file on either side is
  unaccounted-for). Also checks each Codex agent's sandbox_mode against its
  documented table, confirms both vendors' guard-files hooks import the
  shared protected-file classifier, checks the minimum protected-path deny
  coverage holds in Claude's settings, and confirms every hook script any
  vendor's config promises to run actually exists on disk. Checks every AI
  context ignore entry exists, has a Read deny rule in Claude's settings,
  and has a row in docs/contributing/ai-context-ignore.md. Coexists with
  agent-parity.
  Takes no flags.

run:
  Runs unified developer product workflows:
  - cli: runs the CLI binary (iqleb) forwarding any extra arguments.
  - desktop: launches the desktop application, building frontend assets first.
             Pass --dev for hot-reloading dev server via Tauri CLI.
  - explorer: builds and stages the Windows Shell Extension for local testing.
             Pass --probe or file arguments to probe context menus in-process.
  - all: builds and verifies CLI, Desktop, and Explorer products together.

build-all:
  Builds and verifies all three products (CLI, Desktop, Explorer) together.

clean:
  Purges node_modules/.vite, dist/, and temporary staging build artifacts.
  --agent removes only `incremental` directories under $CARGO_TARGET_DIR (else
  target/), core/fuzz/target and src-tauri/target, then prints `freed <N> MiB;
  <M> GiB free on <mount>`. --dry-run prints the same and deletes nothing.
  --deep removes the whole target directories of a linked worktree and is
  refused in the primary checkout.
";
