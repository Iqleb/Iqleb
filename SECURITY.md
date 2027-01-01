# Security

Iqleb is a local, offline file converter: it reads the files you give it and,
for a few formats, a companion file beside them, such as the `.mtl` of a 3D
model. By default it writes each converted file next to its input; you can
choose another folder.

Iqleb's own code contains no networking. These checks support that claim. None
of them proves it alone, and each has a limit:

| Check | What it covers | What it does not cover |
|---|---|---|
| Bans in `deny.toml` ([dependency policy](docs/engineering/dependency-policy.md#network-crates-are-banned-on-the-desktop-targets)) | A list of network crates, on the desktop targets | Named exceptions of the desktop app, such as the D-Bus libraries that reach the file manager over the local session bus on Linux, the Rust standard library and JavaScript packages |
| [Network-crates check](docs/ci/local-preflight.md#the-network-crates-check) | Fails when a crate of that list is in the normal dependencies of the CLI, the core library, the shell extension or the desktop app | Crates that are not on the list, and the named exceptions of the desktop app |
| [Linux no-socket test](docs/security/offline-socket-guard.md) | Traces one conversion of the `iqleb` CLI for each format family and fails on a network system call | Other conversions, the desktop app and add-ons |
| [Windows import check](docs/engineering/windows-imports.md) | Stops the release build when the CLI, the shell extension or the desktop app imports a listed networking library | Libraries loaded while the program runs |
| [Real-app test `no-network`](docs/engineering/real-app-tests.md#scenarios) | Looks for requests of the desktop window, on Windows and Linux | On Windows, connections of the app process and of WebView2 itself. It is started by hand |

The app window uses the system web view (WebView2 on Windows, WKWebView on
macOS, WebKitGTK on Linux), which Iqleb does not control. Whether that component
opens connections of its own is up to its maker and its settings on the computer. A file on a network
share is read and written over the network by the operating system; see
[Files on network shares](#files-on-network-shares).

## Files you don't trust

Iqleb reads files in its own process, with the rights of your user account.
There is no sandbox around its own readers. Limits and checks lower the risk
from a hostile file but do not remove it. The
[security model](docs/security/security.md) describes who is trusted, the guard
layers between a hostile file and your machine, and the
[known limitations](docs/security/security.md#known-limitations-register).

Iqleb does not change cell text that looks like a formula. A spreadsheet program
may run it when you open a CSV made from data you don't trust. In `.xlsx` output
Iqleb stores such text as text.

[Add-ons](docs/reference/add-ons/README.md) are separate programs that you
install yourself. Iqleb includes none, and they are off until you turn them on.
They run only from the command line on Linux x86-64 with kernel 6.2 or later and
Landlock turned on. Iqleb runs an add-on with network access blocked by the
operating system, and refuses to run one where it cannot; see
[add-on processes](docs/security/security.md#add-on-processes).

## Sharing a structure report

Run `iqleb inspect --structure <file>` with one file and no other option. Read the
report before copying it. Iqleb sends nothing. Ordinary `inspect` output,
including JSON, can contain private text.

The report contains the three numbers of the Iqleb version, the operating
system, the input format, a recognized writing program or `unknown`, and
structural counts. Counts can themselves be sensitive. Before printing, the CLI
checks that the whole report consists of digits and words from
[a fixed list](cli/src/structure.txt). No path, file name, sheet or column name,
author, company, sample or preview of the contents, or detailed error message is
included. An unrecognized
program is counted as `writer unknown 1`. On failure the only message is
`inspection failed`.

## The update page

The desktop app can ask your system to open your web browser at one page, after
you press Open in a dialog that shows the whole address:

`https://iqleb.github.io/Iqleb/update#v=<version>&os=<system>-<processor>`

The Rust side of the app fixes the site, the path, the version, the system
(`windows`, `linux` or `macos`) and the processor (`x64` or `arm64`). The window
can add one thing, which the Rust side checks: when you ask from a file Iqleb
does not convert, the address can carry that file's extension
(`&ext=<extension>`, at most 16 letters and digits). Apart from that extension,
no part of the file's name, path or content is in it.

A browser does not send the part after the `#` to the server; the page's own
script reads it. GitHub Pages receives the browser's request, including your IP
address, as any website does. Iqleb does not open the page by itself, and the
command line does not open it. If the page cannot be reached, the browser shows
an error.

Iqleb is not in the Microsoft Store. The app does not offer the update page when
it runs as a Store package, because the Store is meant to update such a copy.

## Conversion history

The desktop app stores the conversions you start in its window, at most the
newest 500, in `history.json` beside its [settings file](docs/architecture/desktop-settings-file.md#where-the-file-lives)
(`%APPDATA%\com.iqleb.desktop\` on Windows, `~/.config/com.iqleb.desktop/` on
Linux unless `XDG_CONFIG_HOME` names another place, and
`~/Library/Application Support/com.iqleb.desktop/` on macOS). Entries hold local paths
and file names. Iqleb sends them nowhere; a backup or a Windows roaming profile
can still copy the file.

"Clear the conversions list" in Settings empties the stored list. Conversions of
the running session stay on the screen. The button does not delete a
damaged list that Iqleb set aside (`history.json.corrupt`,
`history.json.corrupt.1` and so on). Delete those by hand.

Iqleb reads the file as data and opens a path from it only when you ask.

### Source files

On a source file, "Open with" and "Show in folder" act only if all of this is
true:

- The file was opened in this session or is named in the list.
- It still exists.
- It has an extension that Iqleb reads.

The last condition leaves out names such as `.exe`, `.lnk`, `.bat` and `.ps1`,
but not `.ts` files (which can be TypeScript), Office files with macros, HTML
pages or disk images. On Windows the system's "Open with" dialog starts the app
you pick; Iqleb does not ask it to change a default app.

### Results

Open, "Open with" and "Show in folder" accept a stored result unless it names a
folder or is gone. Iqleb does not check that it wrote that file. Someone who can
edit `history.json` can therefore make Open act on a file of their choice. Open
uses the system's default handler, so it can start a program, shortcut or script
named in an edited file. Iqleb assumes that someone who can edit the file already
has your account's access.

### What the list does not limit

The convert and inspect commands take any path the window sends, whether or not
it is in the list. The Explorer item "Open in Excel" hands only the workbook it
has just written to the system's default handler.

Details: [desktop history](docs/architecture/desktop-history.md).

## What stays after an uninstall

These statements describe the Windows installer. Its uninstaller has an
unticked box that deletes `%APPDATA%\com.iqleb.desktop`, with the settings and
the conversion history, and `%LOCALAPPDATA%\com.iqleb.desktop`. Without the
tick, and after a silent uninstall, both folders stay. A silent uninstall also
leaves the registry key `HKCU\Software\Iqleb`, where the installer remembers its
folder. The uninstaller does not delete converted files. See [Windows
installer](docs/engineering/releases/local-builds.md#silent-install-and-uninstall).

The uninstaller does not delete [add-ons](docs/reference/add-ons/manage.md) that you
unpacked. When a program still uses the Explorer
menu, its library and the install folder can also stay until they are deleted by
hand or at the next restart.

On Linux and macOS, removing the app leaves the folder of the settings and the
history; delete it by hand. The same holds for an app that you built yourself.

The command line keeps no conversion history. Iqleb reads no policy settings of
Windows.

## Files on network shares

Iqleb opens a file on a network path like any local file, and the operating
system reads and writes it over the network. This applies to a Windows network
path (`\\server\share\...`), a mapped drive, and a remote folder mounted on Linux
or macOS (SMB, NFS, WebDAV, sshfs or another network file system). Iqleb is not
tested on each kind of network file system.

By default the converted file is written next to the input, so it goes over the
network as well. "Save to" in the desktop app, and `--output` and `--output-dir`
in the CLI, can send it elsewhere.

On Linux, an SMB share whose server has opportunistic locks or leases turned off
can refuse the write with "Permission denied". Mount it with the `nobrl` option,
or write to a local folder with `--output-dir`.

A cloud-sync placeholder, such as a OneDrive file that is only online, is
normally downloaded by the sync client when a program reads it.

A conversion does not check where a path lives, does not warn about it, and has
no option to refuse it. Some of these places, such as a network block device or a
cloud-sync folder, look like local files to a program, so such a check could not
be complete. To keep a conversion off the network, copy the file to a local disk
first, and keep the output folder and the system's temporary folder on a local
disk too.

## The `IQLEB_CONFIG_DIR` variable

`IQLEB_CONFIG_DIR` moves the desktop app's `settings.json` and `history.json` to
another folder when it names an absolute path to an existing folder
([desktop settings file](docs/architecture/desktop-settings-file.md#where-the-file-lives)).
It exists for the automated desktop tests, and the app does not create the
folder. Settings hold preferences, window geometry and the output folders you
chose; they hold no credentials and no cell values. A
saved preset can hold the names of columns whose type you set. Iqleb assumes that someone
who can set a variable in your session already has your account's access to your
files.

Iqleb also reads other variables, such as `IQLEB_MEMORY_BUDGET_MB`, which sets
the [memory cap](docs/reference/formats/tabular/parquet-arrow.md#conversion-memory),
the total for all conversions.

## Supported versions

Only the latest release gets security fixes. A release is a `v*` release
published on GitHub with a `SHA256SUMS` file
([releases](docs/engineering/releases.md)). Fixes ship in a new release, not as
a backport. You can also report a vulnerability in the current `main` branch.
For how a serious report becomes a fixed release, and for manual download,
checksum and upgrade steps, see the
[critical-patch runbook](docs/engineering/critical-patch-runbook.md).

## Reporting a vulnerability

Do not open a public issue with vulnerability details, proof-of-concept inputs,
or reproduction steps. Report vulnerabilities privately:

- With a GitHub account: open the repository's **Security** tab and select
  **Report a vulnerability**. Only the maintainers can read it.
- Without an account, or when that button is missing: send a short message
  with the topic Security through <https://iqleb.com/contact>. Say only that you
  found a security problem and how we can reach you. Leave out the details and do
  not send the file; we agree on a private way for them first.
- Never open a public issue instead, not even one without details.

A file that makes Iqleb crash, hang or use far too much memory can be a
vulnerability. Report it in the same private way.

Include in the private report on GitHub, or in the private way we agreed, but not in
a first message through the contact form:

- The Iqleb version, or the commit (`git rev-parse HEAD`) if you built it from
  source, and your OS/architecture.
- The input file and target format involved, and the steps to reproduce.
- What you expected to happen versus what actually happened.
- A sample or minimal input, attached privately rather than posted publicly.

We plan to acknowledge each report and to keep it private until a fix ships.
There is no promised response time.

Maintainers may track a known defect in a public issue whose title ends in
`(details withheld, see SECURITY.md)`. It leaves out the details that would help
an attacker; see
[withheld issues](docs/contributing/withheld-issues.md).
