# Attributing a failure on main

`scripts/sweep-evidence.mjs` answers one question offline: does a failing test
command fail the same way on a pinned baseline as on the candidate?

It changes no merge or release rule. It reads and writes no ref, lock or remote,
and `merge-batch.mjs` does not call it ([merging](merging.md)).

## Record both sides

Record the last green or the last known commit as the baseline and the red one as
the candidate, one after the other on the same host, each in a clean checkout of
its own with its own build folder. Name the person or session that will repair.

```sh
node scripts/watch-command.mjs --heavy --name evidence-base -- node scripts/sweep-evidence.mjs record --out <new dir> --owner <name> -- cargo test -p iqleb-core --test integration --no-fail-fast --locked -- the_failing_module
```

`record` runs the command exactly twice, the repository's two-failure limit, with
stdin closed. Exit 0 means recorded, not that the tests passed; exit 2 is a usage
error or a refusal from the list below. It prints
`EVIDENCE <file>@<digest> ...`: keep that text on the issue, because `compare`
accepts only the file with that digest.

- `--out` must be a path outside the checkout that does not exist yet, in a folder
  that does; an existing file, folder or link is refused.
- A checkout that git cannot read is refused.
- Evidence expires after 24 hours; `--ttl-hours` allows up to 72.
- Variables whose names look like credentials are not passed to the command.

### What a record holds

The folder holds each log and `evidence.json` with:

- the SHA-256 of each log;
- the commit, whether the checkout was clean, and the working directory relative
  to the checkout;
- the command, the Node, rustc and cargo versions, the host, the owner and the
  times;
- only digests of the build environment (`RUST*`, `CARGO*`, `NODE*`, test-tool,
  `IQLEB_*`, compiler, `PATH`, `CI`, time zone, locale, color and
  `SOURCE_DATE_EPOCH` variables) and of the user's Cargo configuration.
  `CARGO_TARGET_DIR`, `IQLEB_WATCH_*`, `IQLEB_HEAVY_*` and `IQLEB_RUN_LEDGER` are
  left out, so they may differ between the two sides.

### Report formats

`compare` reads two report formats: `cargo test` output, and
`node --test --test-reporter=tap <files>`. On Windows, run another launcher as
`cmd /c ...`.

## Compare

Run this in a checkout that has both commits.

```sh
node scripts/sweep-evidence.mjs compare --baseline <file>@<digest> --baseline-commit <sha> --candidate <file>@<digest> --candidate-commit <sha>
```

| Exit | `VERDICT` | Meaning |
| --- | --- | --- |
| 0 | `clear` | Every recorded candidate test passed |
| 1 | `regression` | A failure is new, or the same test now reports another cause |
| 3 | `baseline` | Every candidate failure also happens on the baseline, with the same report |
| 4 | `incomplete` | The evidence cannot support either answer |

Exit 2 is a usage error.

### Incomplete evidence

`incomplete` is never read as `baseline`. Its causes, each printed as `PROBLEM`:

- a changed, missing or unpinned file, an expired record, another commit than the
  pinned one, a dirty or moved checkout, or a record from another host;
- another working directory, command, toolchain, host, build environment or
  Cargo configuration on the two sides, or a baseline that is not an ancestor of
  the candidate;
- not exactly two runs, or runs that disagree (flaky);
- broken verification: a build failure or unexplained Cargo `error:` line, an
  unfinished command, a failing exit without parsed test failures or with a code
  other than 1 and 101, exit 0 with parsed test failures, a failed preflight step
  other than `test`, a log over 64 MiB, a test file that crashed, or no executed
  test;
- an incomplete report: a TAP plan, numbering or total that differs from the
  results, or Cargo failed tests, causes, failure list and counts that do not
  match one another;
- a test that the baseline ran and the candidate did not;
- overlap: the report of a matching failure names a file that the candidate
  changed.

### Critical failures

A failure in any run that mentions a crash, memory exhaustion, data loss,
overwriting or deletion, security, privacy, secrets, credentials, a leak, network access,
hostile input, traversal, signing, release or a denied dependency, or a text given
to `compare` with `--critical <text>` (repeatable), is also printed as `CRITICAL`
with `ESCALATE NOW`. The exit code stays that of the verdict. Tell the
maintainers at once, whatever the verdict. These are keywords, so judge every
other failure yourself too.

## Ownership, recovery and release

The `--owner` of the candidate record owns the repair, whatever the verdict:

1. Revert with `node scripts/merge-batch.mjs revert <pr>`, or repair and merge
   it. For a `baseline` verdict the fault predates the pinned
   range: file or update its issue and repair it there.
2. If the owner cannot do either before the evidence expires, they say so on the
   issue and hand it to the maintainers. Expired evidence is recorded again,
   never extended.
3. No release while the failure stands, whatever this comparison says.

For an `incomplete` verdict, remove the cause and record both sides again. A
flaky test is a defect with its own issue, not a baseline failure.

## Limits

- The digests and the host check find mistakes, not a forged record: anyone who
  can run the command can write evidence. `record` runs the checked out code
  under your account and is no sandbox; it drops variables whose names look like
  credentials.
- A cause is the text of the test report. Output that changes on every run, such
  as an address or a random name, reads as flaky. Output printed outside the
  report, such as `console.log` in a Node test, is not compared. A line moved in a
  test file can read as a changed cause, or a moved doc test as a missing one.
- Overlap sees only files that the report names, not a change that reaches the
  failure through other code. A `baseline` verdict is not proof of innocence.
- A command that covers part of the tests attributes only that part.

## Removing the script

No merge or release step calls the script, so it can be removed without changing
how anything merges. Its test is listed in `.github/workflows/ci.yml`,
`xtask/src/preflight/steps.rs` and `docs/ci/gates.md`. Delete old evidence folders by hand.
