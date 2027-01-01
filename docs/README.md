# Iqleb documentation

This page leads to every active page, directly or through the `README.md` of a
folder, which lists the pages of that folder. A page that is split into parts
links its own parts.

## Use Iqleb

For people who convert files, write scripts or use the Rust library.

| Page | What it answers |
|---|---|
| [`README.md`](../README.md) | What Iqleb is and is not, its status, how to build it, an example, and the supported conversions. |
| [Text to Excel](reference/text-to-excel.md) | How to turn a large text file into an Excel workbook, in the desktop app or on the command line, and the limits. [Measured](engineering/text-to-excel-measurements.md) time, memory and disk on a Linux machine and a Windows laptop. |
| [Command-line reference](reference/cli.md) | Options, pipes, batches and `--verify`, with links to the JSON fields and exit codes. |
| [Reference index](reference/README.md) | Formats and their limits, beta routes, conversion notes, notices and the `iqleb-core` library preview. |
| [Large files](engineering/large-files.md) | What to expect when a file is large, and workarounds. |
| [Add-ons](reference/add-ons/README.md) | Installing, using and writing an add-on. Iqleb offers none. |
| [Windows Explorer menu](platform/windows-context-menu.md) | The right-click menu. The short menu of Windows 11 needs a signed release. |
| [Linux](platform/linux.md) and [macOS](platform/macos.md) | Packages and file-manager actions. |
| [Public promises](architecture/public-promises.md) | What will stay the same from v0.1.0 on, and what will not. |
| [How Iqleb is built](how-iqleb-is-built.md) | What AI wrote, what the maintainer decided and checked, what nobody has checked, and how to report a wrong result. |
| [Product boundaries](architecture/product-boundaries.md) | What Iqleb converts, which conversions may cross format families, and what it leaves out. |
| [`SECURITY.md`](../SECURITY.md) | What "offline" covers, local history, network shares, and how to report a vulnerability. |
| [Security model](security/README.md) | Who is trusted, guard layers, known limitations, and the Linux no-socket test. |
| [Windows installer](engineering/releases/local-builds.md#silent-install-and-uninstall) | Silent install and uninstall, what the installer changes and what it leaves. |
| [Verify a release](engineering/releases/verification-and-signing.md) | Checksums, signatures and bills of materials. |
| [Support](../.github/SUPPORT.md) | Where to ask or report. |

## Contribute

For people who change the code or the documentation.

| Page | What it answers |
|---|---|
| [`CONTRIBUTING.md`](../CONTRIBUTING.md) | Prerequisites, build and run commands, and the checks before a pull request. |
| [Contributor workflow](contributing/workflow.md) | Issues, branches, tests and delivery in detail. Parts of it are for maintainers and their coding agents. |
| [Architecture index](architecture/README.md) | System design, desktop IPC, settings and history, cancellation, shared files, and the [decision records](architecture/decisions/README.md). |
| [`DESIGN.md`](../DESIGN.md) and [design index](design/README.md) | Desktop interface: tokens, layout, components, accessibility with the [table of every control](design/accessibility-table.md), right-to-left text and recipes. |
| [Engineering index](engineering/README.md) | Memory limits, benchmarks, fuzzing, interoperability records and the [dependency policy](engineering/dependency-policy.md). |
| [Dependency index](dependencies/README.md) | Each direct dependency and the reason it is used. |
| [Local preflight](ci/local-preflight.md), [test map](ci/test-map.md) and [gates](ci/gates.md) | What the commit hook and the preflight run, and how tests are chosen. |
| [Releases](releases.md) | Points from the old address, which `CHANGELOG.md` links, to the release process. |
| [Changelog fragments](changes/README.md) | The short note that a visible change needs. |

## Maintainer process

For maintainers and their coding agents. You don't need these pages to use
Iqleb, and most pull requests don't need them either.
[`CONTRIBUTING.md`](../CONTRIBUTING.md) links the ones that some changes need.

| Page | What it covers |
|---|---|
| [Contributing index](contributing/README.md) | Merging, the merge lock, task briefs, withheld issues, cloud sessions and command timeouts. |
| [`ci.md`](ci.md) and [CI index](ci/README.md) | Which checks run on a pull request (`Live checks`), runners, host resources, the sweep benchmark and [making the public copy](ci/public-repository.md). |
| [Platform index](platform/README.md) | Manual test guides for Windows 11, Microsoft Store packaging, Smart App Control for developers, and the [check of the desktop app](platform/desktop-v8-acceptance.md) of 2026-12-26 on Windows 11 and Ubuntu 24.04. |
| [Releases](engineering/releases.md), [critical-patch runbook](engineering/critical-patch-runbook.md) and [website](engineering/website.md) | Building, signing and publishing. Only the project owner tags and releases. |
| [Legal index](legal/README.md) | [What Iqleb does not promise](legal/README.md#what-iqleb-does-not-promise), for every reader, and how the third-party notices are generated and shipped. The project's own license is [MIT](../LICENSE). |
| [Design review](design/review-and-maintenance.md), [contact sheet](design/contact-sheet.md) and [ideas left out](design/canvas-items-left-out.md) | Screenshot review, how to make a sheet of screens, and design ideas that the app leaves out. They use a design file that is not in this repository. |
| [Archive](archive/README.md) | The old roadmap, kept as history. |
