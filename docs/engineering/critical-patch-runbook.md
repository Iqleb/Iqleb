# Critical-patch runbook

This runbook covers how a serious report is triaged, a verified patch is shipped and users are pointed at a safe manual update. It applies to the offline product only: Iqleb has no automatic updates, telemetry or in-app feedback, and this runbook adds none ([product boundaries](../architecture/product-boundaries.md)).

Nothing here publishes, withdraws or announces a release. Only the project owner does that, through the release path in [`releases.md`](releases.md).

## Triage categories

Each report gets one category. The decision point is the step where the project owner, not an automated tool, decides.

| Category | Examples | Owner decision point | Channel |
|---|---|---|---|
| Source or output damage | A conversion alters or removes the user's input; an output is unusable | Whether to disable the route or withdraw the download, before any fix is merged | Private if the cause could be exploited; otherwise a public issue with sanitized details |
| Silent wrong values | An output opens cleanly but a value differs from the input | Whether the route is disabled until fixed or documented as limited | Public issue with a sanitized example |
| Exploitable input | A hostile file costs far more time or memory than it is worth, or reaches beyond the output folder | Emergency options and advisory timing | Private only, see [`SECURITY.md`](../../SECURITY.md) |
| Install or startup failure | The installer or app does not start on a supported OS | Whether to withdraw the affected download | Public issue |
| Lower-impact defect | Cosmetic, wrong message, slow but correct | None; normal backlog | Public issue |

When the category is unclear, treat the report as the more severe of the two candidates until the reproduction says otherwise.

## Intake

1. A vulnerability goes through the private channel in [`SECURITY.md`](../../SECURITY.md). Never copy its details into a public issue, PR, comment, test name or commit message.
2. An ordinary bug becomes a public issue with the minimum needed to reproduce it: version, OS, input format, target format, and a sanitized or synthetic file.
3. A report that must stay private is filed as a withheld issue and follows [`withheld-issues.md`](../contributing/withheld-issues.md). The issue is public, and the details stay in the private channel. It states the format reader (the code, not a person), the function, the defect class in one phrase and, once there is one, the fix commit. It states no sizes, timings, figures or input shapes.
4. Save the proposed public text to a file and check it before posting it:

   ```sh
   node scripts/ci/withheld-check.mjs --text <file> < /dev/null
   ```

   In Windows PowerShell 5.1:

   ```powershell
   $null | node scripts/ci/withheld-check.mjs --text <file>
   ```

### Acknowledgment and update expectations

Maintainers plan to acknowledge each report and to keep it private until a fix ships ([`SECURITY.md`](../../SECURITY.md)). There is no promised response time. Only the project owner sets target times; see [Reserved for the owner](#reserved-for-the-owner).

## Patch flow

One report is one issue, one branch and one PR. A report is never batched with other issues, because each carries its own owner decisions and withheld details.

1. Isolate a reproduction. Build the smallest synthetic input that shows the defect. Use a seeded `mockdata` family, never the reporter's file.
2. Write a failing regression test. Where a defect is fixable in code, add an ignored failing test first, then enable it with the fix.
3. Keep the fix scoped. Change only what the defect needs. Make no dependency or lockfile change unless the fix requires one.
4. Integrate the current `main`. Run `git fetch origin main`, then merge `origin/main` into the branch.
5. Run the checks. Run the focused tests for the touched crate, then `cargo xtask preflight --merged`. A diff that is only supported prose comments is accepted by `node scripts/ci/comment-only.mjs --base origin/main --merged`.
6. Check the release candidate that carries the fix. Repeat the affected hostile-input and format checks named in [`stability.md`](stability.md) and [`fuzz-runs.md`](fuzz-runs.md). Repeat them again if the candidate changes.
7. Verify the signed artifacts as in [Manual download, verification and upgrade](#manual-download-verification-and-upgrade).
8. Write the release note. Add `docs/changes/issue-<num>.md` for the user-visible change, and never edit `CHANGELOG.md`. Use neutral wording for a withheld issue.

## Emergency options

Each option needs the project owner's decision. Choose the narrowest one that protects users.

| Option | What to do |
|---|---|
| Disable an affected route | Refuse the route with a clear message through the registry in `core-formats/`, then regenerate the frontend lists with `cargo xtask gen-frontend-formats`. Other routes stay available. |
| Withdraw a broken download | The project owner edits or removes the affected release asset on GitHub (see [`releases.md`](releases.md)). Keep every known-safe signed artifact and its `SHA256SUMS` entry in place. |
| State the status | Update the release notes with the affected versions, the fixed version, and any limit on going back to an older version. Do not leave a withdrawn version without a note. |

A known-safe signed recovery artifact is always kept. Withdrawal never removes the last one.

## Manual download, verification and upgrade

Users update by hand. There is no in-app updater.

1. Open the releases page and read the notes for the version you want. Only the latest release is supported ([`SECURITY.md`](../../SECURITY.md)).
2. Download the asset for your platform and `SHA256SUMS` into one folder.
3. Verify the checksum. Do not run a file that fails.
   - Linux: `sha256sum -c SHA256SUMS --ignore-missing`.
   - macOS: `shasum -a 256 -c SHA256SUMS --ignore-missing`.
   - Windows: compare `Get-FileHash <file> -Algorithm SHA256` with the line of the file in `SHA256SUMS`.

   `SHA256SUMS` lists the files of every platform. `--ignore-missing` skips the ones you did not download.
4. Where available, verify the [build provenance](releases/verification-and-signing.md#verifying-build-provenance) and the [Windows signature](releases/verification-and-signing.md#verifying-the-authenticode-signature-windows). Those sections have the exact commands.
5. Install over the old version. Your converted files are separate outputs, and installing does not touch them.
6. To go back, install the previous signed version the same way. The Windows files of v0.1.0 are not signed, so for them only the checksum and the build provenance can be checked. The release notes of each version list its rollback limits.

Upgrade and rollback between signed packages have not been verified yet.

## Reserved for the owner

- Response-time expectations for acknowledgment and fixes.
- Signed-artifact hashes for any real release.
- Publication or withdrawal of a release.
- Upgrade and rollback evidence.
