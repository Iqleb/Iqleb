# Public promises from v0.1.0

This page states what Iqleb promises users, scripts and packagers from the first release on, and what it does not promise.

From v0.1.0 on, a promise is broken only in a release whose notes say so, and never in a patch release, unless a security fix leaves no other way.

The summary gives each promise, its state on the `main` branch, and where the behavior is recorded. Each later section gives one promise in full, with its limits. A pull request that changes a behavior named here changes this page too.

## Summary

| Promise | State on `main` | Source |
|---|---|---|
| [`iqleb convert` does not replace existing files](#existing-files) unless `--overwrite` is given | Holds | [collision handling](../reference/cli.md#collision-handling) |
| [`--fail-on-loss`](#loss-and---fail-on-loss) refuses a conversion that has any loss note | Holds where the option applies | [Conversion notes](../reference/notes.md#--fail-on-loss) |
| [JSON fields](#json-reports) are added, never removed, renamed or retyped | Holds | [JSON fields](../reference/cli/json-schemas.md#inspect-and-formats-json-fields) |
| [Exit codes](#exit-codes) keep their meaning | Holds | [Exit codes](../reference/cli/execution-and-planning.md#exit-codes) |
| [Stable and beta](#stable-and-beta-routes) are said per route | Holds; no review of routes is recorded | [Beta routes](../reference/beta-routes.md) |
| [Iqleb's own code uses no network](#offline) | Holds | [`SECURITY.md`](../../SECURITY.md) |
| [How AI was used](#ai) is stated openly | Holds | [How Iqleb is built](../how-iqleb-is-built.md) |
| [Vulnerabilities are reported privately](#security-reports) | Works through the contact form; on GitHub while the **Security** tab shows **Report a vulnerability** | [`SECURITY.md`](../../SECURITY.md#reporting-a-vulnerability) |
| [The Windows package identity](#windows-package-identity) stays the same | The publisher is set when the certificate is issued | [Windows package identity](#windows-package-identity) |
| [The project's address and identifiers](#addresses-and-identifiers) stay the same | The public repository is `Iqleb/Iqleb` | [Public repository](../ci/public-repository.md) |

## Existing files

`iqleb convert` never replaces an existing file unless `--overwrite` is given. It does not ask, and it does not add a number to the name.

- In a batch, a file whose output already exists fails and the others still convert.
- When two inputs would write the same output, or an output would replace a selected input, the whole run stops before anything is converted.
- An input is never overwritten by its own output, with or without `--overwrite`.

This holds today ([collision handling](../reference/cli.md#collision-handling)). Slide images are checked as a set: one existing image stops its whole deck, unless `--keep-partial` is given.

The desktop app and the Windows Explorer menu do not refuse. They choose a free name, such as `data (1).xlsx`; in the app you can choose to replace the file instead.

## Loss and `--fail-on-loss`

With `--fail-on-loss`, a conversion that would give any note classed as a loss is refused with the error kind `fidelity-loss`, writes no output and leaves an existing file as it was. The [Loss column](../reference/notes.md) says which kinds count.

The option does not apply to output to standard output, or to a document converted to anything but Markdown, DOCX or PPTX. When `--fail-on-loss` is given for such a conversion, the conversion is refused and writes nothing, and the run exits with `1`. In a batch the other files still convert.

The list of kinds is open and is not promised. A later release may add a kind, or class an existing kind as a loss, so a conversion that passes today can be refused after an update. That is the flag working: Iqleb noticed something it did not report before. A script must treat an unknown kind as valid. A kind that exists keeps its name.

On `main` today:

- Left-out sheets and tables (`sheetChosen`) are a loss and stop `--fail-on-loss`.
- Whole numbers of more than 15 digits written to `.xlsx` or `.ods` as text give a note (`numbersAsText`) that is not a loss. A CSV column with a number above 9223372036854775807 is read as text and gives no such note.
- A dry run checks for loss only on video and video to audio routes whose loss shows in the file's header. It can plan any other conversion that `--fail-on-loss` then refuses.

## JSON reports

For `convert --json`, `inspect --json`, `inspect --list-sheets --json`, `formats --json` and `convert --dry-run --json`, a documented field is not removed, renamed or given another type. If that ever becomes necessary, the output's version number is raised where it has one (`schemaVersion`, or `plan` for a dry run). `errorKind` values keep their names.

These parts are not promised:

- New fields, new `errorKind` values and new note kinds can appear in any release, so a reader must ignore fields it does not know.
- The wording of `error` and of every other sentence can change: read `status`, `errorKind` and `errorFields`, not the text.
- A failed result can come without `errorKind`.
- `convert --json` can't be used when the input comes from standard input or the converted file goes to standard output (`-o -`).

The promise holds today. On `main` today, `inspect --json` has no `schemaVersion` field. [Implementation and tests](#implementation-and-tests) lists which fields are pinned.

## Exit codes

These exit codes keep their meaning:

| Code | Meaning |
|---|---|
| `0` | Success |
| `1` | A failure |
| `2` | A usage error |
| `3` | Only `--fail-on-loss` refusals failed |
| `130` | An interrupt canceled the run |

A new code can be added only for a case that is a failure today.

## Stable and beta routes

Stable or beta is a property of one conversion route, such as Parquet to XLSX, never of a whole format. `iqleb formats` and `iqleb formats --json` give the tier of every built-in route, and [Beta routes](../reference/beta-routes.md) gives the limits of each beta one.

- A beta route needs no extra setting or flag for being beta, and its output can change in any release.
- A stable route becomes beta only with a line in the release notes.
- Before the first release, a route with an open serious bug that silently loses or changes data loses the word Stable.

For a single file the app does not preselect a beta route today, unless you chose that target before. For a folder it can: it proposes the usual target of each format, which is a beta route for some, such as SVG to PNG. The plan marks that target "(beta)", and nothing is converted before you press Convert.

The Rust library `iqleb-core` is a preview and promises nothing before 1.0 ([library](../reference/library.md)).

## Offline

Iqleb's own code contains no networking: no upload, account, telemetry or automatic update, now or later ([product boundaries](product-boundaries.md)). [`SECURITY.md`](../../SECURITY.md) lists the checks behind the claim.

The promise does not cover these cases:

- The app window uses the system web view, which Iqleb does not control.
- The operating system uses the network for a file on a network share.
- The desktop app can ask your system to open one fixed web page in your browser, after you press Open ([the update page](../../SECURITY.md#the-update-page)).

## AI

AI coding agents wrote Iqleb's code. Iqleb itself contains no AI model and sends no file to one.

[How Iqleb is built](../how-iqleb-is-built.md) says what AI wrote, what the maintainer decided and checked, and what was not checked.

## Security reports

Vulnerabilities are reported privately and never through a public issue: through GitHub private vulnerability reporting, or for a first message without an account through the contact form ([how to report](../../SECURITY.md#reporting-a-vulnerability)). The latest release is the one that gets security fixes ([`SECURITY.md`](../../SECURITY.md#supported-versions)).

When the **Security** tab does not show **Report a vulnerability**, use the contact form for a first message.

## Windows package identity

In the package that the installer registers, the name `AhedJneed.Iqleb` and the class id of the Explorer menu do not change between releases. A Microsoft Store package would use the name that the Store assigns.

The promise takes effect with the first signed release. The Windows files of v0.1.0 are not signed, and Windows does not register an unsigned package.

### Publisher

Windows builds the package's identity from its name and its `Publisher`, and `Publisher` must equal the certificate subject byte for byte. It is copied from the issued certificate and never predicted. A self-signed test build has another publisher, and so another identity.

### Certificate renewal

- The renewal starts about 60 days before the certificate expires.
- With the same subject, the package identity stays the same. An update across a renewed certificate has not been tested yet.
- With another subject, Windows sees another package. The old one could stay registered next to the new one, because the app removes the old package only after two specific conflict errors. This case is known from the code and has not been run. A release with a changed subject will ship only after an upgrade from the previous release was tested, and its notes will say so.
- Signed files will keep a valid signature after the certificate expires, because the release check refuses a signature without a timestamp.

## Addresses and identifiers

From the first release these stay the same:

- the organization and name of the public repository, which is `Iqleb/Iqleb` in the GitHub organization `Iqleb`
- the app identifier `com.iqleb.desktop`, which names the settings folder
- the command name `iqleb`

Other addresses in this repository are not promises.

Settings saved by a build from before 2026-12-28, which has another app identifier, are not carried over.

## Implementation and tests

- `cli/tests/json_field_sets.rs` pins the fields of `inspect` and `formats` and the top-level fields of `convert`. `cli/tests/dry_run.rs` pins the top-level fields of a dry run. No test pins the fields inside the `results` of `convert` as a set.
- `src-tauri/src/packaged_menu.rs` holds the two conflict errors after which the old Windows package is removed.
