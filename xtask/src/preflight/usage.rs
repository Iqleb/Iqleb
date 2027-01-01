pub(super) const USAGE: &str = "\
usage: cargo xtask preflight [--profile <fast|full>] [--merged [--base <commit>]] [--msrv] [--all-steps] [--moved-only <proof-file>] [--carry-test] [--affected] [--test-threads <N>] [--skip <step>]...

  Runs a named local-check profile and prints a pass/fail/skip summary
  headed by the root and HEAD commit of the checkout it checked.
  The default is full, which is the CONTRIBUTING.md pre-PR evidence gate.
  Eligible comment-only diffs skip code checks. For this shortcut, fast
  checks the index; full --merged requires a clean committed branch.
  Use `node scripts/ci/comment-only.mjs --base origin/main --merged` to
  classify a comment-only PR without building xtask.

  --profile <name> Choose fast development checks or the full PR gate.
                    fast: fmt, clippy (workspace lib/bin depth, plus
                    --all-targets for crates with a staged .rs), generated
                    frontend formats, generated site data, generated agent
                    skills,
                    generated IPC contract (plus its test
                    suite), agent parity, and pnpm typecheck — or, when
                    every staged path is documentation, docs-lint and
                    conflict-markers alone.
                    Staged paths only under core/tests, cli/tests, docs,
                    scripts, .agents, .claude and .githooks also skip
                    frontend-formats, site-data, ipc-contract,
                    ipc-contract-tests
                    and typecheck.
                    full: the complete pre-PR checklist documented below.
  --merged          Full profile only. Refuse to run unless origin/main is
                    merged into HEAD (CONTRIBUTING.md says to run the checklist
                    \"on the merged tree\") and the working tree has no
                    uncommitted or untracked files.
  --base <commit>   With --merged only. Use this commit instead of the current
                    origin/main as the base of the run, so a fetch by another
                    session after the merge does not refuse it. Refuses a
                    commit that is not the newest one HEAD and origin/main
                    share: one outside either, or older than the last merge of
                    origin/main. merge-batch passes the commit it merged.
  --msrv            Full profile only. Also run the local equivalent of CI's
                    toolchain-selected check: `cargo +<declared MSRV> check
                    --workspace --locked --all-targets`. Never installs the
                    requested MSRV toolchain; reports a named skip if unavailable.
  --all-steps       Full profile only. Run every step even when the diff vs
                    origin/main touches only paths a step cannot see (the
                    default prints SKIP ... [diff-safe] for those steps, and
                    runs the tests of `xtask` instead of the workspace test
                    when only docs and tooling changed).
  --moved-only <file> Full profile only. A saved `node scripts/move-proof.mjs`
                    output (run with --list-old/--list-new) that has
                    TEST LISTS: LISTS-IDENTICAL and ends MOVE PROOF: IDENTICAL
                    replaces the workspace test by `cargo test --workspace
                    --no-run` plus the tests of `xtask` when its --base
                    is the merge base with origin/main, its --head resolves
                    to HEAD, the work tree is clean and every changed path
                    is named by the proof or cannot affect the test (docs
                    and tooling). Any other case prints why and runs the
                    full test. The step line is `test: moved-only [proof <sha>]`.
  --test-threads <N> Cap test concurrency when running cargo test (also reads
                    RUST_TEST_THREADS if unset; 4 when neither is set).
                    Bounds test concurrency to prevent allocation failures,
                    OOM kills, and starved deadline tests.
  --skip <step>     Skip one step by name; repeatable. Fast steps:
                    fmt, clippy, frontend-formats, site-data, agent-skills,
                    ipc-contract, ipc-contract-tests, agent-parity, typecheck,
                    docs-lint, conflict-markers, test-hygiene, alloc-lint,
                    module-graph. Full steps: fmt,
                    clippy, clippy-features, test, closure-copies, ipc-contract, msrv,
                    fuzzing-build, api-surface, typecheck, frontend,
                    node-script-tests, gui-smoke, docs-lint,
                    conflict-markers, test-hygiene, alloc-lint,
                    module-graph, independent-readers, mockdata, test-registry,
                    deny, lock-packages, network-crates, pe-imports,
                    third-party-notices, other-platform.

  Every run first prints `free disk: <N> GiB on <mount>`. The full profile then
  refuses (exit 1, before any build) when free disk is below the floor for the
  stages that will run: 10 GiB with the workspace test, clippy-features or
  fuzzing-build, 7 GiB with only clippy, other-platform or the xtask test, no
  check with no cargo stage. It checks again before `test`.
  IQLEB_PREFLIGHT_MIN_FREE_GIB=<N> replaces the floor, 0 disables it. See
  docs/contributing/workflow.md#low-disk.

  --allow-skip other-platform
                    Full profile only. Keeps the SKIP of the other-platform
                    step when the rustup target or the C cross compiler is
                    missing and the diff vs origin/main changes Cargo.toml,
                    a member Cargo.toml or Cargo.lock; without it that case
                    is a FAIL. The line reads SKIP ... (allowed).

  --carry-test      Full profile only. Carries over the test step's PASS from the
                    saved summary of the last full run in this worktree when
                    that run had the same HEAD, tree, base commit, rustc,
                    test threads and test scope and both trees are clean; any difference
                    runs the step. The line ends [carried over]. Meant for a
                    repeat after a flaky test.

  --affected        Full profile only. The test step runs only the tests that the
                    diff can affect, by the test map (docs/ci/test-map.md), or
                    a sample when these are more than 1,000.
                    Builds incrementally. Runs every test when it cannot tell.
                    The summary shows test-affected, and test as SKIP, so
                    it is no evidence for a merge.

  Fast is for commit/development feedback and is not PR evidence. Full first
  runs the other-platform refusal, node-modules (node_modules exists, unless
  typecheck, frontend and gui-smoke all skip) and third-party-notices, and
  stops before fmt or any build when one fails. Next it runs fast static and
  policy checks — fmt, docs-lint (every document changed vs origin/main,
  committed or not; skipped when the diff is empty or can't be computed),
  conflict-markers (`node scripts/ci/conflict-markers.mjs`: no merge-conflict
  marker in a file the branch changed; staged files in the fast profile; never
  diff-skipped), test-hygiene (`node scripts/ci/test-hygiene.mjs`: no added
  wall-clock assertion, unguarded platform-specific test or host-memory test in
  the Rust test lines the branch adds; staged lines in the fast profile; never
  diff-skipped), alloc-lint (`cargo xtask alloc-lint`), test-registry (`cargo
  xtask gen-test-registry --check`), deny (only if a
  Cargo.toml, Cargo.lock or deny.toml differs from origin/main — pass --skip
  deny to force it off, or run `cargo xtask deny` directly to force it on
  regardless), lock-packages (`cargo xtask lock-packages`: prints the packages
  Cargo.lock adds and removes vs the merge base and fails on an added package name
  with no `DECISION:` line in a commit message or the IQLEB_PR_TEXT file; prints
  SKIP: Cargo.lock unchanged otherwise) and network-crates (`cargo xtask
  network-crates`: fails when a deny.toml network crate is in the iqleb-cli,
  iqleb-core or iqleb-shell-ext tree, or in the desktop app outside the
  deny.toml `wrappers` entries; needs the cargo cache) — and stops before the
  lanes when one fails. Then it runs two lanes at once. The Cargo lane runs
  clippy, clippy-features (clippy
  over the ts-export and fuzzing feature-gated code, then over iqleb-core
  alone with default features, then its documentation with warnings
  denied; when either fails, the lane stops once both have run), api-surface
  (the public surface of iqleb-core against
  docs/architecture/library-api-surface.tsv, when the diff touches core/src,
  core-formats/src, iqleb-image/src or the check's own files; a failure
  stops the lane too, and after any of the three the run ends once the Node
  lane is done, before test and every later step), test (--no-fail-fast,
  with iqleb's ts-export feature so the IPC contract suite runs in the same
  build), closure-copies (right after the test step's `--no-run --test
  integration` pass: `node scripts/ci/closure-copies.mjs` on the iqleb-core
  integration binary that pass built, failing when more iqleb_core functions
  than the recorded maximum are instantiated with a closure of the test crate;
  skipped on a Windows host, whose test executables keep their symbol names in
  a PDB, and when the test step builds no such binary), ipc-contract
  (generated IPC contract freshness), msrv (opt-in) and fuzzing-build. The Node
  lane runs typecheck and frontend (pnpm test + pnpm
  build), and prints its output once it finishes. Then node-script-tests
  (the suites of CI's node-script-tests job that the diff can affect, all of
  them with --all-steps) and then gui-smoke
  (pnpm gui-smoke; --skip frontend skips it too) run after both lanes, with no
  Cargo work running; the output of gui-smoke prints once it has finished. Then independent-readers, mockdata (`uv run --project
  tools/mockdata --locked pytest`; only if tools/mockdata/** or
  data/test_datasets/** differs from origin/main, and skipped with a reason
  when uv is not on PATH), pe-imports (Windows host only, skipped
  elsewhere with its reason: `cargo build --locked -p iqleb-cli -p iqleb-shell-ext`, then
  `cargo xtask check-pe-imports` on target/debug/iqleb.exe and iqleb_shell_ext.dll, failing on a
  refused library),
  third-party-notices (`cargo xtask gen-third-party-notices --check`: fails when the committed
  THIRD-PARTY-NOTICES.md differs from the locked graph; needs the cargo cache),
  other-platform (`cargo clippy --target <other OS> --workspace
  --all-targets -D warnings`: Windows from a Linux or macOS host, Linux from a
  Windows host; [diff-safe] skipped unless a .rs or Cargo file differs from
  origin/main, and skipped with a reason when the rustup target or the C cross compiler is
  missing, or a FAIL when that diff changes a Cargo.toml or Cargo.lock; it compiles and lints but runs no test).";
