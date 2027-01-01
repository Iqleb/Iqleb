# Add-on system decision

This record describes how Iqleb can convert formats that its own rules keep out of it, by running add-ons that the user installs: the contract with an add-on, the sandbox, installation and what the user is told. Status: accepted on 2026-11-18. Statements about licenses and patents are not legal advice.

On the command line, add-ons are built for Linux on x86-64 with kernel 6.2 or later. Every other system refuses to start one. The desktop page, the menus, the installer option and the manifest signature are not built, and each section below says where it describes one of them. The [build plan](#10-build-plan-for-v02) has the state of each phase, and the [add-on reference](../../reference/add-ons/README.md) describes the commands.

## Summary

Iqleb has an optional add-on system. The core stays small and network-free, and formats the rules keep out of it ([unsupported formats](../../reference/formats/unsupported-and-beta.md)) can arrive as separately installed, opt-in add-ons.

- An add-on is a separate program in its own sandboxed process. It speaks a small versioned protocol with the core over standard input and output, and is never loaded into Iqleb.
- The core defines what, an add-on supplies how. The format registry lists the routes an add-on may fulfill, and only routes from that list are used.
- The core starts every process. An add-on never starts one. A bridge add-on asks the core to run the one program its manifest names and the user confirmed.
- Every add-on process runs with the network blocked, or not at all. Where the operating system cannot prove the sandbox, the route is refused.
- Iqleb never downloads, bundles, updates or installs an add-on. The user puts it in one fixed folder and enables it. Add-on support itself is off until the user turns it on.
- Add-on output is hostile input. The core validates it with its own code before publishing it through the normal atomic commit.

## What exists today

- The [helper and packaging contract](document-format-feasibility/4-helper-and-packaging-contract.md) and the [local helper contract](../../security/document-processing/10-local-helper-contract-and-platform-boundary.md) describe a fail-closed helper boundary that was never built. This record replaces their packaging model: nothing is packaged with Iqleb. It keeps their rules:
  - explicit identity and hash
  - literal arguments
  - private staging
  - operating-system network denial
  - limits
  - whole-tree termination
  - validated output
  - `sandbox-unavailable` when the sandbox is unproven
- The media and image decisions do not use a helper, because a separate process cures a license but not a patent ([media engine](media-engine.md), [image codecs](image-codec-backends.md)). That reasoning stands for anything Iqleb distributes. The add-on system changes who supplies the codec: the user.
- Formats, routes and tiers are closed enums in [`core-formats/src/`](../../../core-formats/src/). The frontend table, the Windows package manifest, the Explorer menu and the Linux file-manager actions are generated from them at build or package time. No surface can show a route that is not in the registry.
- Conversions publish through `TempOutput` (reserve, write, commit) and stop cooperatively through `ConversionCancellation` ([conversion cancellation](../conversion-cancellation.md)).

Product code starts a process in four places:

| Place | What starts | Source |
|---|---|---|
| Explorer menu on Windows | The Iqleb app | `src-tauri/shell-ext/src/command.rs` |
| Desktop app | The system's opener or app chooser, for a file or folder, or for Iqleb's update page | `src-tauri/src/commands/open.rs`, `src-tauri/src/commands/update_page.rs`, `src-tauri/src/shell/shell_open.rs` |
| Desktop app on macOS | The system tools that reload the Services menu after the Finder menu changes | `src-tauri/src/finder_menu.rs` |
| Command line on Linux | The add-ons the user enabled or checks with `iqleb addons check`, and the programs they use | `addon-runner/src/linux.rs` |

`clippy.toml` bans no process creation. A test, `xtask/tests/process_creation.rs`, searches the product sources for it and fails when it finds any outside the add-on runner and the files it lists.

Four checks stand behind the networking claim:

- `deny.toml` bans network crates in the dependency graph.
- `cargo xtask network-crates` checks the dependencies of each package.
- The [offline socket guard](../../security/offline-socket-guard.md), a Linux test, traces command-line conversions and fails on any network system call.
- `cargo xtask check-pe-imports` checks the libraries the Windows binaries import.

There are precedents, by category:

- An audio editor does not ship a codec library because of patents and lets the user point it at a copy they installed.
- A browser receives one video codec as a separately downloaded binary from a vendor that pays the license.
- A Linux distribution leaves patent-encumbered decoders out of its own repositories.

No patent pool states that a user-installed helper removes a developer's exposure.

## 1. What an add-on is

| Option | For | Against | Verdict |
|---|---|---|---|
| A. Out-of-process helper with a versioned protocol over standard input and output | Any language; a crash, a hang or hostile input stays in another process; the operating system can deny it the network; the core gains no codec, no copyleft code and no networking code | Needs a sandbox per platform and a process per job | Adopted |
| B. WebAssembly component in a sandboxing runtime | Isolation by construction and one artifact for three systems | Needs a runtime inside Iqleb. The optimizing kind fails the graph and in-house parts of [dependency rules](../../engineering/dependency-policy.md#choosing-a-dependency) 9 and 10; an in-house or interpreting one is too slow for video and has no threads. It cannot reach a program the user installed, and a compiled codec inside a component is still a codec someone distributes | Not chosen for v0.2. The protocol messages do not depend on the transport, so it can return as a second transport |
| C. Declarative wrapper: a manifest with argument templates for a user-installed program | No add-on code runs at all | Probing, option mapping and error mapping need logic; a template language that covers them becomes a second programming language to secure | Not chosen as the only form. Its good part is kept: the core, not the add-on, starts the program |
| D. In-process native plugin (a loaded library) | Fast, no protocol | The plugin's code is Iqleb's process: it can open sockets, so the offline claim stops being checkable; copyleft code would be linked (dependency rule 5); a fault in native code on hostile input takes the application down; no sandbox boundary can be drawn inside a process; Rust has no stable binary interface | Not chosen |

The decision is option A, with one extension for bridges. An add-on is a folder that holds a manifest and one executable per platform.

A *bridge* add-on also names one external program, for example a media transcoder the user installed. The add-on does not start it:

1. The add-on sends the core a `run` message with literal arguments.
2. The core starts that program in the same sandbox, with the same limits.
3. The core returns the exit status and bounded output.

This keeps one rule on every platform: no add-on process ever creates a process.

A bridge that loads the program's shared libraries instead was not chosen, because it ties the bridge to library versions and loads copyleft code into a process that the Iqleb project publishes.

One process serves one job and then exits. A long-lived add-on service is a non-goal: per-job processes need no state handling and are cleaned up by termination.

## 2. The contract

The normative texts are the [manifest](../../reference/add-ons/manifest.md) and [protocol 1](../../reference/add-ons/protocol.md) pages, with test vectors. This section gives the design and its reasons. [A later part](#where-the-specification-is-stricter-or-fuller-than-this-section) lists where those pages go further.

### Registry: add-on-fulfilled routes

An add-on-fulfilled route, such as HEIC to JPG, is declared in `core-formats` with its family, its options from the existing option vocabulary and its output validator. It has no built-in implementation. An add-on can only provide such routes.

Add-on routes are a table of their own, `core-formats/src/addon.rs`, next to the format matrix and not in it. The consequences are:

- There is still one matrix, and extensions stay unambiguous.
- The fences in [product boundaries](../product-boundaries.md) apply, because the core owns the options.
- The matrix is the same with and without the table. The Windows package manifest, the Explorer menu and the Linux actions, which are generated from the matrix, offer no add-on route.
- Two generated files do use the table: `src/formats.generated.ts` marks the unsupported formats that an add-on can convert, and `website/data/formats.json` lists the add-on routes.
- The table holds the validator of each route, so a route without one does not compile.
- A format nobody has registered needs an Iqleb release before an add-on can provide it. Fully dynamic formats are a non-goal for v0.2.

If two enabled add-ons claim one route, the conversion is refused until the user picks one with `iqleb addons prefer <id> <route>`. The core never picks silently. The same choice on a desktop settings page is not built.

### Manifest

The manifest is `addon.json` in the add-on's folder. Unknown keys are ignored, except inside `permissions`. A missing required key, a wrong type or a value over its bound makes the add-on invalid, and it is listed as such with the reason.

| Key | Meaning |
|---|---|
| `manifest` | Schema version, `1` |
| `id` | Lower-case identifier, `[a-z0-9-]{3,40}`, equal to the folder name |
| `name`, `publisher`, `homepage` | Display text, bounded and shown as untrusted text; `homepage` is shown, never opened |
| `version` | Semantic version of the add-on |
| `protocol` | Protocol versions the add-on speaks, for example `[1]` |
| `executable` | File name per platform and architecture; a platform that is absent is unsupported |
| `files` | SHA-256 of every file in the folder that the add-on runs or loads |
| `routes` | List of `{ input, output, options }` using registry tokens; `inspect: true` if it answers inspection for an input |
| `licence`, `licenceFile` | SPDX expression and the license text file in the folder |
| `patentNote` | Plain statement of what patent position the user takes on by using it, at most 600 characters |
| `permissions.network` | Must be `false` in protocol 1; `true` makes the add-on invalid |
| `permissions.program` | Present for a bridge: display name, purpose, the arguments that print the program's version, and the version range the add-on accepts |
| `deterministic` | `true` if equal inputs, options, add-on and program give equal bytes |

Protocol 1 has no permission for extra paths, environment variables or devices. What an add-on gets is fixed.

### Protocol 1

Control messages are UTF-8 JSON, one object per line, at most 64 KiB per line, on the add-on's standard input and output. File contents never travel through the pipes.

| Direction | Message | Content |
|---|---|---|
| core to add-on | `hello` | Supported protocol versions, core version, feature list |
| add-on to core | `hello` | Chosen version, `id` and `version` (must equal the manifest), feature list |
| core to add-on | `convert` | Job id, input (handle number, for a bridge also a path, registry format, size), output (directory, exact file name, registry format), options, limits |
| core to add-on | `inspect` | Job id, input and limits |
| add-on to core | `inspected` | Reply to `inspect`: a bounded list of fields (container, streams, codec names, duration, dimensions) |
| add-on to core | `progress` | Fraction from 0 to 1; the core clamps it and forces it monotone |
| add-on to core | `note` | A fidelity note from a fixed code list plus bounded text; at most 64 per job |
| add-on to core | `run` | Bridge only: literal argument list for the declared program; at most 8 per job |
| core to add-on | `ran` | Exit status and the bounded tails of the program's output streams |
| add-on to core | `done` | Job finished; names no file, because the core chose the output name |
| add-on to core | `error` | A code from the list under [Errors](#errors) and bounded text |
| core to add-on | `cancel` | Stop; the core terminates the whole process tree 2 seconds later, or as soon as the add-on exits |

#### Large files

The core opens the input read-only and hands it over as an inherited handle, or as a path where the sandbox can grant read access to exactly that file. The output is a file the add-on creates in a private staging directory under the name the core gave.

Both are seekable, so containers with an index at the end work, and neither side buffers a file in memory. Piping contents through standard input and output was not chosen because pipes cannot seek.

#### Limits

The core sets the limits per family and states in `convert` and `inspect` the ones an add-on needs. The enforcement column covers the design for every platform; only Linux runs add-ons.

| Limit | Default | Enforcement |
|---|---|---|
| Wall clock | 2 minutes for a still image, 30 minutes for audio and video; fixed in v0.2 | Core watchdog, then tree termination |
| Processor time | The wall-clock limit times the number of processors available to Iqleb, per process | Resource limit on Linux. Design for Windows: Job Object |
| No message and no output growth | 120 seconds | Core watchdog |
| Memory | The conversion's memory share, at most 4 GiB, for the add-on and a bridge's program together | Resource limit on Linux. Design for other systems: Job Object on Windows, watchdog sampling where no hard limit exists |
| Output bytes | 4 GiB for an image, 32 GiB for audio, and never more than the free space of the staging volume | File-size resource limit where available, staging watchdog, final check |
| Processes | 1 per sandbox | System-call filter on Linux. Design for other systems: Job Object, sandbox profile |
| Control traffic | 64 KiB per line, 10,000 messages, 64 KiB kept of the error stream | Protocol reader |

No add-on route reads or writes video in v0.2, so there is no output limit for video; the time for video applies to no route yet.

These time limits apply to add-on jobs only.

#### Errors

An add-on may report `invalid-data`, `unsupported-content`, `needs-memory`, `limit-exceeded`, `program-missing-feature` and `internal`. `iqleb convert --json` reports them with the kind `addon-refused` and the code in `errorFields.code`.

The core adds its own codes, which an add-on cannot produce. `iqleb convert --json` reports each of them as the kind itself, in `errorKind`:

- `missing-addon`
- `addon-disabled`
- `addon-changed`
- `addon-incompatible`
- `addon-crashed`
- `addon-timeout`
- `addon-protocol`
- `addon-output-rejected`
- `program-missing`
- `sandbox-unavailable`

`addon-incompatible` means that the enabled add-on has no executable for this computer. A bridge's program whose version is outside the accepted range is `program-missing`. The [protocol page](../../reference/add-ons/protocol.md#codes-of-the-core) gives the meaning of every code.

Add-on text is shown with the add-on's name and id in front, capped in length and stripped of control characters.

#### Cancellation

Cancellation uses the existing `ConversionCancellation` flag. The runner sends `cancel`, waits up to 2 seconds, terminates the tree and removes the staging directory. Cleanup runs on success, error, timeout and cancellation.

#### Determinism

The environment is replaced by a fixed minimal one, the working directory is the staging directory, and the job carries no time of day. The [conformance kit](#conformance-kit), `iqleb addons check`, which add-on authors run, checks a route whose add-on declares `deterministic: true`. The conversion report repeats the add-on's own claim in `provider.deterministic`; `false` means that equal output is not guaranteed. Built-in routes keep their existing promise.

### Where the specification is stricter or fuller than this section

The [manifest](../../reference/add-ons/manifest.md) and [protocol 1](../../reference/add-ons/protocol.md) pages add these rules on purpose:

- An `id` starts and ends with a letter or digit and is no reserved device name, so it is never read as an option and is a legal folder name on every system.
- `files` holds plain file names, no folders. A file that is not listed cannot be read by the add-on, so nothing unpinned in its folder is ever loaded.
- A route Iqleb converts itself, does not allow or does not know is listed and never used, so one manifest can serve two versions of Iqleb and no add-on can take over a built-in conversion.
- An unknown key inside `permissions` makes the manifest invalid, and so does a repeated key anywhere.
- The check of `run` arguments is not a boundary, because a program can read paths from an option or a list file. The boundary is that the program runs in the same sandbox, also when it is asked for its version.
- The output is checked after the process has ended, not when `done` arrives.
- Text is cleaned of invisible characters as well as control characters.
- `permissions.program` names the arguments that print the program's version, because the core has to read it.
- `output.directory` is always the working folder, and the input path a bridge gets on Linux is the inherited handle's own path. A path that is not valid text therefore never has to travel through JSON.
- Threads are limited to fewer than 256 per process, of which 128 are certain. Step 6 of the [mechanism](#mechanism-in-the-order-it-is-applied) gives the reason.
- The staging folder holds at most 64 files.

## 3. Trust and safety

### The core still contains no networking code

- The [four networking checks](#what-exists-today) stay the proof for the core: banned network crates in the dependency graph, no network crate in a package that may not have one, no networking library imported by the Windows binaries, and a traced conversion that makes no network system call.
- On Linux the runner uses local socket pairs to start an add-on, so an inspection of the program's imports is no proof there by itself. The trace is ([offline proof](../../security/add-on-proof.md)).
- Product crates may create a process only in the runner crate and in the other places listed in [What exists today](#what-exists-today). `xtask/tests/process_creation.rs` fails on any other use it finds.
- The runner, the protocol and the manifest reader add no network crate. The add-on author crate is a separate package that no Iqleb binary links.
- Add-on processes are not Iqleb's code, and the claim says so ([section 5](#5-honesty-toward-the-user)). What Iqleb promises about them is the sandbox below.

### Sandbox per platform

The policy is the same everywhere: no network, read the one input, write only the staging directory, no further process, bounded memory and time, and the whole tree dies with the job. The runner asks the operating system whether the mechanism applied and refuses the route as `sandbox-unavailable` when it cannot tell.

| Platform | State | Mechanism (operating-system facilities only) | Proof at start |
|---|---|---|---|
| Linux on x86-64, kernel 6.2 or later | Built | Landlock for files and a system-call filter that allows a fixed list, so refuses socket creation, process creation and tracing; `no_new_privs`; resource limits for memory, file size and CPU time | Checks in the add-on's own process before its code runs, among them that opening a socket, opening the root folder and creating a process fail; [Proof at start](#proof-at-start) lists all of them |
| Windows 10 and 11 | Refused in v0.2, not built | Proposed: AppContainer with no capability (which alone does not refuse every socket); a Job Object with one active process, memory and time limits and kill-on-close; restricted child-process policy; a per-job container identity granted on the staging directory only | Proposed: the child token reports it is an AppContainer; the Job Object limits read back |
| macOS | Refused in v0.2, not built | The only known mechanism that fits is the profile-based process sandbox, which the vendor marks deprecated and unsupported for third parties and may stop honoring in a coming release | None documented; only a probe (a connection attempt that must fail) |

On Linux:

- No user namespace is needed, so the sandbox works inside sandboxed desktop packages and where unprivileged namespaces are restricted. What was tried is in the [findings](#sandbox-findings-linux).
- Memory is shared out between the add-on and a bridge's program, which the core starts.

On Windows, the mechanism was measured on Windows 11 only, and the [findings](#sandbox-findings-windows) give the reasons for the refusal. A program that accepts only a path would get a private copy of the input, because granting the container access to the user's file would edit that file's permissions.

On macOS, add-on routes are refused in v0.2, and the command line says so. The decision dates from 2026-12-24: the only known mechanism is deprecated and unsupported for third parties, and a route whose sandbox cannot be proven is refused. Whether a supported mechanism exists for a helper started by an unsandboxed parent is open. The refusal is `why_not` in `addon-runner/src/sandbox.rs` and its test is `addon-runner/tests/platforms.rs`.

The sandbox needs `unsafe` system calls. `cli` and `core-formats` forbid `unsafe` code, and `core` denies it apart from narrow exceptions. The runner therefore lives in its own crate with a narrow, reviewed `unsafe` surface, and the other crates keep their settings. The runner's only platform-interface dependency is `libc`, on Linux.

### What an add-on can never do

- Use the network, including loopback.
- Read the contents of anything but the files its manifest lists, the one input, the staging directory, a small test file of the runner and, for a dynamically linked program, the system library folders and the loader's cache file. [Known limits of the protection](#known-limits-of-the-protection) lists what it can still learn about other files.
- Write anything but the staging directory.
- Touch the input (it is opened read-only) or the destination (only the core publishes).
- Start a process. A bridge's declared program is started by the core.
- Choose the output file name, add options the registry does not define, or widen a fence in the product boundaries.
- Run when add-on support is off, when it is not enabled, when a file's hash changed, or when the sandbox cannot be proven. The one exception is `iqleb addons check`: it runs the add-on in the folder its author names, in the same sandbox, without that add-on being enabled. Add-on support must be on for it too.
- See the environment, the settings, other jobs or other add-ons.

### Validating hostile output

1. Only the file with the exact name the core chose is considered. It must be a regular file inside the staging directory with no second name, and the core looks at it without following links. Everything else in the directory is deleted.
2. Its size must be within the job's output limit.
3. The core copies the file to a temporary file next to the destination and checks the copy with its own guarded code for the declared output format:
   - the full reader where Iqleb reads the format: PNG, JPG, BMP, TIFF, WebP, WAV, AIFF, FLAC and MP3
   - a structural validator where it only knows the container: the box walk for AAC in M4A

   A route without a validator cannot be registered.
4. `TempOutput` publishes the validated file with the existing overwrite policy. A refused file is deleted and the job fails with `addon-output-rejected`.
5. Iqleb never opens, previews or executes the output beyond that check, and an add-on's `done` message is not evidence of anything.

While the job runs, the core measures the working folder. The code for this also handles Windows, although no add-on runs there in v0.2: on Windows a file whose deletion is pending answers "access denied" for a moment, so the core asks again, for up to 100 ms in one measurement, before it treats that answer as a refusal.

The [convert page](../../reference/add-ons/convert.md#what-iqleb-checks) lists what these checks do not judge.

## 4. Installation and discovery

Iqleb makes no network call for any of this. The commands are on the [install and manage](../../reference/add-ons/manage.md) page.

### One fixed folder per user

| System | Folder |
|---|---|
| Linux | `$XDG_DATA_HOME/iqleb/addons/<id>/` (default `~/.local/share`) |
| Windows | `%LOCALAPPDATA%\Iqleb\addons\<id>\` |
| macOS | `~/Library/Application Support/Iqleb/addons/<id>/` |

Iqleb searches nowhere else and never searches `PATH`. The user obtains the add-on themselves and unpacks it there.

### Switch, enable, remove

- Add-on support is off after installation. Until the user turns it on, Iqleb reads no manifest and starts no add-on process, so a default installation behaves exactly as v0.1.
- Detected is not enabled. `iqleb addons list` shows each detected add-on with its state. `iqleb addons show <id>` shows its name, version, publisher, license, patent note, permissions, routes and the SHA-256 of its manifest, which holds the hash of every file it lists.
- Enabling is an explicit act per add-on that shows the same sheet. For a bridge the user also names the absolute path of the program. Iqleb never searches for it and never picks one itself.
- `iqleb addons disable <id>` keeps the files. Removal is deleting the folder; `iqleb addons remove <id>` does that after confirmation and drops the lock entry.

A desktop settings page with the same sheet and a toggle per add-on is part of the design and is not built.

### Integrity

Enabling records the hashes of the manifest and of every file it lists (trust on first use) in `addons.lock.json` next to the add-ons folder. The command line reads that file; in the design the desktop app and the Explorer menu read it too, which is not built. Before every launch Iqleb hashes those files again. A mismatch disables the add-on with `addon-changed` until the user enables it again.

A bridge's program belongs to the user and may be updated by their system. Its path is pinned. Its version and hash are recorded per conversion and not pinned.

### Optional signature

This is not built. A detached signature over the manifest would let Iqleb show "signed by the Iqleb project" for first-party add-ons without tying a core release to an add-on release. Verification is cryptography, so it needs a library that qualifies under the [dependency policy](../../engineering/dependency-policy.md#choosing-a-dependency). If none qualifies, v0.2 has hash pinning only. An unsigned add-on would be allowed and labeled.

### Installer

No installer contains an add-on. The design adds one unticked box, which is not built: "Allow add-ons. Add-ons are separate programs you install yourself to add formats such as HEIC or AAC. They are not part of Iqleb." Ticking it would only set the master switch.

## 5. Honesty toward the user

### The offline promise with add-ons

The approved wording, long form, is:

> Iqleb's own code contains no networking. Add-ons are separate programs that you install yourself; Iqleb does not download, update or include them. Iqleb runs every add-on with network access blocked by the operating system, and refuses to run one where it cannot.

The first sentence speaks of Iqleb's own code because the system web view and network shares are outside Iqleb's control.

The short form, for the app and the installer, is: "Iqleb's own code contains no networking. Add-ons are separate programs you install yourself, and Iqleb runs them with the network blocked."

Both forms depend on the rule that no add-on may use the network. If add-ons that declare network use were ever allowed, the wording would have to fall back to: "Iqleb's own code contains no networking. An optional add-on, installed separately, can." The separate wording about the system web view in [`SECURITY.md`](../../../SECURITY.md) does not change with add-ons.

### Labels

On the command line:

- `iqleb formats` lists the routes of an enabled add-on in their own section, headed by the add-on's name and version, with `(add-on)` after each target. In JSON each route has a `providers` list of `{ kind, id, name, version }`.
- A route with no enabled add-on is listed under "Needs an add-on that you install yourself (see 'iqleb addons'):".
- `convert` prints one line before starting: the add-on's name, id and version and, for a bridge, the program it runs. With `--json` only the report names them.
- A file that only an add-on can convert is refused as `missing-addon`. The message names the format, says that Iqleb does not convert it itself and why, adds that an add-on can do it on Linux, and points to `iqleb addons`. Windows shows this same message. On macOS it says instead that add-ons are not available there. No link is opened.

The desktop app starts no add-on. When it refuses such a file on Windows or Linux, it says that an add-on can convert the file from the command line on Linux, and names `iqleb addons`. On macOS it says that add-ons are not available there.

These labels are designed and not built:

- Desktop app: an "Add-on" badge on the target, the add-on's name in the tooltip and in the result row, and a settings page that is the only place in the app where add-ons are enabled.
- Explorer menu: it reads the lock file and shows a target with the suffix ` (add-on)` only while its add-on is enabled.
- Linux actions: they are fixed when they are installed, so they gain one entry, "Convert with Iqleb (add-on)...", for add-on inputs, which opens the app.

Neither menu may ever show an add-on route without the label.

### Records

`inspect` output and the conversion report have a `provider` object for add-on routes. It holds:

- the add-on's id, name, version and fingerprint, which is the SHA-256 of its manifest
- the protocol version
- for a bridge, the program's name, path, reported version and SHA-256
- the sandbox mechanism that was applied
- whether determinism was declared

In a run in which an add-on takes part, an entry that Iqleb converts itself has `{ "kind": "built-in" }`. A run without an add-on has no `provider`.

The error message names the limit that ended a job, except memory: an add-on that ends for lack of memory is reported as one that ended without a last message.

## 6. Policy rules for add-ons

Three policy rules make room for add-ons. The texts below are the approved wording. The policy pages carry the same rules, and the add-on contract they name is this record.

Dependency rule 5, in [`dependency-policy.md`](../../engineering/dependency-policy.md#choosing-a-dependency):

> Copyleft code (LGPL, GPL, AGPL) is never linked into Iqleb and never distributed with it. It may run only in an add-on process under the add-on contract: a program the user installed and enabled, which Iqleb starts in a sandbox and which is part of no Iqleb artifact. An add-on the Iqleb project publishes contains no copyleft code itself; it may only bridge to a program the user installed, and needs a recorded decision.

Dependency rule 6, on the same page:

> Operating-system codecs and frameworks are proprietary and do not qualify as dependencies. No Iqleb binary calls them. An add-on may call them in its own process under the add-on contract; a first-party add-on that does needs a recorded decision.

The product boundary, under Runtime scope in [`product-boundaries.md`](../product-boundaries.md):

> Start no external program, with one exception: an add-on the user installed and enabled, under the add-on contract. Add-on support is off until the user turns it on. Iqleb never downloads, updates, bundles or installs an add-on and never searches `PATH`. An add-on gets no network access, reads only the input, writes only a private staging directory, and starts no process. An add-on route is declared in the format registry, obeys every fence in this document, is labeled as an add-on route on every surface, and is not part of Iqleb's supported matrix.

The no-networking rule of the same page covers add-ons too:

> This covers every process Iqleb starts: an add-on runs with the network blocked by the operating system, or is not run.

### License and patent position of the first candidates (not legal advice)

None of these add-ons is built.

| Candidate | What the Iqleb project would publish | License | Patent position |
|---|---|---|---|
| Media bridge | A small adapter with no codec in it | Iqleb's own license for the adapter. The transcoder is the user's copy, under LGPL or GPL terms depending on its build; Iqleb neither links nor distributes it | Unchanged for the formats: the pools for HEVC, H.264 and AAC are active. Iqleb distributes no implementation; whoever built and whoever uses the transcoder carries the question. Publishing a bridge whose purpose is to drive such codecs may still be argued to be inducement in some jurisdictions; no pool says otherwise. The project owner should take advice before publishing it |
| System codecs | A helper that calls the operating system's own media and image frameworks | Iqleb's own license; the frameworks are proprietary and stay in the system | The system vendor licenses its codecs to the system's user. Whether that license reaches use through a third-party helper is not stated in a source that was read |
| Office bridge | An adapter with no document engine | Iqleb's own license; the office suite is the user's copy under weak-copyleft terms | No pool claim is known for the legacy formats; unverified, so [dependency rule 4](../../engineering/dependency-policy.md#choosing-a-dependency) (a library whose license, patent or restriction status cannot be confirmed from a primary source does not qualify) would still say "unsupported" for anything built in |

## 7. First add-ons, order, and the Rust library

The planned order is below. No add-on of the Iqleb project exists yet.

1. Media bridge to a user-installed media transcoder.
   - Scope: HEIC and HEIF decode to the image targets, AAC decode and encode, MP3 encode, then H.264 and HEVC transcode. Image and audio routes ship first; video follows when the limits are measured. The registry declares the image and audio routes and no video route.
   - It is first because these are the refusals users meet most and the transcoder exists on all three systems.
2. System codecs, on macOS and Windows.
   - Scope: the same formats with nothing for the user to install beyond the helper.
   - Evidence: both systems ship licensed decoders, and rule 6 is the only reason that Iqleb itself does not use them.
   - It depends on rule 6, which is in force, and on a proof that the frameworks run inside the sandbox.
   - It is second because it needs compiled code per system.
3. Office bridge to a user-installed office suite.
   - Scope: legacy decks and documents that are unsupported today.
   - Evidence: the [helper and packaging contract](document-format-feasibility/4-helper-and-packaging-contract.md) already named a user-installed suite as the only acceptable form.
   - It is third because a suite needs a private profile and its own refusal rules.

A page-rendering add-on built on a browser's PDF engine was considered and is not proposed. The [rendering decision](pdf-page-rendering.md) records its patent condition and a prepared pure-Rust route.

### One way to add formats

The importable Rust library embeds Iqleb's engine in another program. It is not a way to add formats, and it gets no in-process plugin trait. Formats are added in exactly one way: an add-on speaking the protocol.

The library and the add-on system meet in two places:

- The library exposes add-on routes through functions of their own (`resolve_addon`, `convert_with_addon`, `inspect_with_addon`), behind an explicit opt-in that is off by default: the Cargo feature `addons`. An embedder therefore keeps "this library starts no process" unless they ask.
- Add-on authors who write Rust get a small author crate, [`iqleb-addon-author`](../../../addon-author/README.md), with the protocol types and the message loop. It is written by hand and tested against the same shared vectors as the core's reader. No Iqleb binary links it.

## 8. Versioning and compatibility

- Protocol versions are whole numbers. The manifest lists the versions an add-on speaks, so an incompatibility is shown at discovery without starting anything. The `hello` exchange then picks the highest common version.
- Inside one version, change is additive only: both sides ignore unknown keys, and a new optional message is used only when both `hello` messages list its feature.
- An add-on that speaks only versions older than the core supports is listed as "needs a newer add-on"; one that speaks only newer versions as "needs a newer Iqleb". In both cases nothing runs: it cannot be enabled, so its routes are refused as `missing-addon`.
- Only protocol 1 exists, so no enabled add-on can lose its version yet. A release that drops a version must refuse such an add-on with `addon-incompatible`. The current code does not do this: it would report `addon-changed`.
- The manifest schema has its own version with the same rules.
- Protocol 1 is a preview and may change in a minor release with a release note. From the release that declares it stable, the core supports each protocol version for at least 12 months after the release that introduces its successor, and never removes one in a patch release.

## 9. Testing

### Conformance kit

`iqleb addons check <folder> --samples <folder>` is for add-on authors and needs nothing else installed. Add-on support must be on; the add-on does not have to be enabled. The kit covers:

- manifest validation;
- the `hello` exchange;
- every declared route that Iqleb uses, on the author's sample files, with the output put through the same validators;
- damaged input;
- cancellation at three points: at the start, after `hello` and while the add-on works;
- a run with little memory (32 MiB);
- malformed and oversized messages from the core side;
- two runs compared when `deterministic` is declared.

On a computer where Iqleb cannot run add-ons, the kit fails the sandbox check after the manifest and stops.

It prints pass, warn or fail per check and exits non-zero on any failure. The [author guide](../../reference/add-ons/author-guide.md#test-it) lists every check.

### Escape suite

The core's own tests use fake add-ons: tiny fixture programs that misbehave on request. Together with the tests of the add-on store, they cover an add-on that:

- opens a socket, reads and writes outside its directories, or starts a process;
- floods its output, hangs, or ignores `cancel`;
- exceeds memory;
- writes a link, an oversized file or the wrong format;
- lies in `hello`;
- has a changed file after it was enabled.

The required result depends on the misbehavior:

- A forbidden system call, or a request for memory above the limit, fails inside the sandbox. The tests check that nothing got through and that the limit held.
- A flood of error text is cut to its bound.
- An add-on that ignores `cancel` is stopped, and the job ends as canceled.
- All other misbehavior must end in the named refusal.

The staging directory must be gone in every case. The suite must pass on each platform the sandbox ships for, which today is Linux on x86-64 with kernel 6.2 or later. It is the evidence behind the offline wording.

### Fuzzing and regression

- There are three fuzz targets with a seeded corpus, under the [fuzz campaign rules](../../engineering/fuzz-campaigns.md): `addon_protocol` for the protocol line reader and message decoder, `addon_manifest` for the manifest reader, and `addon_output` for the output validators.
- A state-machine test feeds every order of messages, up to five steps long, and checks that each out-of-order message is refused.
- Existing routes must behave identically with add-on support off and on. The [offline proof](../../security/add-on-proof.md#add-ons-off-the-same-results) compares the conversions with add-ons off with those of a build without the add-on system.

### Where the tests are

| Subject | Test |
|---|---|
| Misbehavior outside and inside the sandbox | `addon-runner/tests/misbehaviour.rs`, `addon-runner/tests/linux_sandbox.rs` |
| Order of messages | `addon-runner/tests/message_order.rs` |
| Refused output, and the same `iqleb formats` list with add-ons off as without one | `cli/tests/addon_conversion.rs` |
| Changed files | `addons/tests/store.rs`, `cli/tests/addon_changes.rs` |
| Conformance kit | `cli/tests/addons_check.rs` |
| Library opt-in | `core/tests/addons_opt_in.rs` |
| Places that may create a process | `xtask/tests/process_creation.rs` |

## 10. Build plan for v0.2

The table shows the state as of 2026-12-30. The policy rules come first. Phase 1 gates the rest, platform by platform.

| # | Phase | State |
|---|---|---|
| P-A | Dependency rule 5 | In force |
| P-B | Dependency rule 6 | In force |
| P-C | Product boundary and offline wording | In force |
| 1 | Sandbox spike on Windows, Linux and macOS; findings recorded here | Measured on Linux and Windows 11 |
| 2 | Protocol 1 and manifest specification with test vectors | Built |
| 3 | Registry: add-on-fulfilled routes, generated surfaces, `missing-addon` refusal | Built |
| 4 | Add-on store: discovery, manifest reader, hash pinning, enable, disable, remove, `iqleb addons` | Built |
| 5 | Runner: launch, protocol reader, limits, cancellation, staging, fake add-on | Built |
| 6 | Sandbox on Windows with the escape suite | Not built, as the [Windows findings](#sandbox-findings-windows) recommend. Windows refuses with `sandbox-unavailable` |
| 7 | Sandbox on Linux with the escape suite | Built for x86-64 with kernel 6.2 or later. Everything else on Linux is refused |
| 8 | Sandbox on macOS, or the recorded refusal | The refusal is built. No sandbox is built |
| 9 | Output validators, publishing, report and `inspect` fields | Built |
| 10 | Program broker for bridge add-ons: the core starts the user's program for the add-on | Built |
| 11 | Surfaces: CLI labels, desktop page and badges, menus, installer switch | The command line only. The desktop page and badges, the menus and the installer switch are not built |
| 12 | Conformance kit, fuzz targets and the process-creation lint | Built |
| 13 | First add-on: the media bridge | Not built, and not being worked on |
| 14 | Library opt-in and the author crate | Built. The author crate is not published |
| 15 | Launch QA, user documentation and the offline wording | User documentation is written, and the [offline proof](../../security/add-on-proof.md) is recorded for Linux. The other platforms are open |
| 16 | Optional manifest signature | Not built, and not being worked on |

Phases 6 to 8 and 13 need a manual-test record per operating system.

Phases 2 to 5, 9, 10, 12 and 14 ran on Linux. The tests of the add-ons folder, the commands and the refusal also passed on Windows 11.

### Non-goals for v0.2

- a marketplace or catalog;
- download, update or update checks from inside Iqleb;
- an add-on inside any Iqleb installer or package;
- in-process plugins;
- a WebAssembly transport;
- add-ons with network access;
- formats the registry does not declare;
- long-lived add-on services;
- add-ons that edit, filter or transform content;
- a system-wide add-ons folder.

## Rules that apply

These rules apply to add-ons.

1. An add-on never uses the network. Protocol 1 refuses a manifest that asks for it, every add-on runs network-denied, and the offline wording of section 5 holds with add-ons too.
2. The three policy rules of section 6 apply as written. Rule 6 allows a system-codecs add-on to be evaluated; such an add-on needs its own recorded decision before any code.
3. The Iqleb project publishes the media bridge as its own release asset with no codec in it, but only after taking advice on the inducement question. The bridge is not built. No Iqleb installer carries any add-on, only the unticked master switch, which is not built yet.
4. Where the sandbox cannot be proven, the route is refused with `sandbox-unavailable`, and v0.2 offers no override. This holds even if it means no add-ons on macOS at first. Today the rule applies to macOS, Windows, Linux kernels older than 6.2, Linux with Landlock turned off and Linux on processors other than x86-64.

## Sandbox findings: Linux

Add-ons ship on Linux with kernel 6.2 or later, on x86-64. Everything else on Linux is refused with `sandbox-unavailable`.

The evidence is a probe kept outside the repository, run on 2026-12-24. A small launcher starts a test program under the protection, and the program then tries 83 things it must or must not be able to do. An independent attack on a simpler recipe found five ways around it. The recipe below [closes them](#ways-around-a-simpler-recipe), and all tests were run with it.

### Mechanism, in the order it is applied

Between `fork` and `exec`, in the child:

1. `setsid`, then `prctl(PR_SET_PDEATHSIG, SIGKILL)` and a check that the parent is still the launcher.
2. `setrlimit` for address space, file size, processor time, core files and locked memory. The launcher sets the limit of 64 open files later, when the first `execve` arrives, because the child still holds the launcher's descriptors before that. If that limit cannot be set, the `execve` is refused.
3. `prctl(PR_SET_NO_NEW_PRIVS)`.
4. `landlock_restrict_self` with a rule set the parent built before the fork.
5. `capset` with nothing, so a start as root gives the add-on no capability. `no_new_privs` keeps `exec` from giving one back.
6. A first `seccomp` filter that sends every `execve` and `clone` to the launcher (`SECCOMP_RET_USER_NOTIF`). Its listener goes to the launcher over a socket pair, and a thread there answers:
   - The first `execve` may continue. Every later one fails.
   - A new thread may continue while the process has fewer than 128. A thread that was allowed but does not exist yet is not in that count, so threads that start others at the same moment can pass 128. They never reach 256, because each of at most 127 threads can wait for one.
7. The input is moved to descriptor 3 and `close_range` marks every higher descriptor close-on-exec. Descriptors 0 to 2 are always pipes to the launcher, never the user's terminal or files.
8. A second `seccomp` filter with an allow list. Anything not on it returns `ENOSYS`, so a C library falls back to an older call or fails cleanly. A call through another architecture's entry (32-bit `int 0x80`, x32) kills the process.
9. The [proof at start](#proof-at-start), then `exec`.

The second filter allows ordinary file, memory, thread, clock, polling and signal-handler calls. It looks at the arguments of a few:

| Call | Allowed only |
|---|---|
| `clone` | For a full thread that shares memory and descriptors, without a new namespace |
| `kill`, `tgkill` | At the process itself |
| `prctl` | To name a thread |
| `prlimit64` | To read |
| `fcntl` | For descriptor duplication and flags, never with `O_ASYNC` |
| `fallocate` | In its plain mode |
| `open`, `openat` | Without `O_TMPFILE` |

The second filter allows no `socket`, `socketpair`, `sendmsg`, `io_uring_setup`, `ptrace`, `memfd_create`, `ioctl`, `chmod`, `utimensat`, `setxattr`, `unlink`, `rename`, `link`, `symlink` or `mkdir`.

Landlock allows the add-on to:

- read and execute its own executable
- read each file its manifest lists. The folder itself is not allowed, so a file nobody pinned stays closed
- read and write files in the staging folder, list it, and create ordinary files there
- read the launcher's small test file that the [proof at start](#proof-at-start) uses
- for a program that is dynamically linked: read the system library folders (`/lib`, `/lib64`, `/usr/lib`, `/usr/lib64`) and `/etc/ld.so.cache`, and execute the dynamic loader

No removal, folder, link, device, pipe or socket right is given.

A program that the core starts for an add-on runs under the same protection. It may also read the input by its path, which the add-on itself may not.

### What was shown

| Question | Result |
|---|---|
| Network | 2,688 combinations of 64 socket families, 7 types and 6 protocols: none opened. `socketpair` and `io_uring_setup` fail too. A loopback connection needs a socket, so it is covered |
| Files | Opening `/etc/passwd`, home and temporary folders, `/proc`, `/dev` and the launcher's memory and environment fails. Creating a file outside the staging folder fails |
| The user's input | Reading through the handle works. Writing, truncating, changing permissions, times or attributes, locking and linking fail; permissions, times and size were unchanged afterward |
| New processes | `fork`, `vfork`, `clone` without a thread, `clone3`, `execveat` and every `exec` after the start fail, also from a second thread and also of the add-on itself. Threads work up to the limit |
| Tracing and signals | `ptrace`, `process_vm_readv`, `pidfd_open` and signals to any other process fail |
| Death of the launcher | Killing the launcher with `SIGKILL` ends the add-on |
| Limits | Address space stops private and shared memory alike; the file-size limit ends the process with `SIGXFSZ`; the program cannot raise a limit |
| No user namespace, no privileges | Works as an ordinary user and as root |
| Inside a desktop sandbox | Works inside a `bubblewrap` container with new user, process and network namespaces. A real Flatpak or Snap was not tried |
| Ordinary dynamic programs | A Python interpreter, `openssl` and `xz` run and are confined in the same way |
| Cost | About 1 ms per start |

The same probe without any protection reports 23 failures, so its checks do detect a missing protection.

### Proof at start

Landlock leaves no trace that another process can read, so asking the kernel from outside is not enough. The proof runs in the child after step 8 and before `exec`, so in the very process that becomes the add-on and before any of its code runs:

- Opening two kinds of socket must fail.
- Opening the root folder must fail with `EACCES`.
- A file of the launcher that the rule set lets the add-on read must open for reading. Opening it for writing or with `O_TRUNC` must fail with `EACCES`, and so must creating a file next to it.
- Creating a process must fail.
- A `prctl` call that the second filter does not allow must fail.

The launcher itself sees that the proof was passed, because the first `execve` arrives at its listener only then. Neither Landlock nor the filter can be taken off again, and `exec` keeps both.

If a step or a check fails, `exec` never happens and the launcher reports `sandbox-unavailable`. With Landlock left out, with only a part of its rights handled, and with the filter left out, the start was refused each time.

### The minimum kernel is 6.2, not 5.13

The same probe ran on these kernels. All except 6.18.44 were started in an emulator:

| Kernel | Landlock version | Result |
|---|---|---|
| 5.4.0-216 | none | refused |
| 5.15.0-217 | 1 | refused; when forced, the program emptied the user's input file |
| 5.19.0-50 | 2 | refused; when forced, the program emptied the user's input file |
| 6.2.0-39 | 3 | all 83 checks pass |
| 6.8.0-163 | 4 | all 83 checks pass |
| 6.18.44 | 7 | all 83 checks pass |
| 7.0.0-56 | 8 | all 83 checks pass |

Before Landlock version 3 the kernel does not check truncation, and opening a readable file with `O_RDONLY` and `O_TRUNC` empties it. The filter could catch that one case, but the kernel's own check is the safer floor. This leaves out Debian 12 (6.1) and Ubuntu 22.04 with its original kernel (5.15).

### Memory across the add-on and a program it asks for

The address-space limit counts one process, so the core divides the job's memory between the two:

1. Before the core starts the program, it lowers the waiting add-on's limit to what that add-on uses at that moment, and reads that size.
2. It gives the program the rest of the job's memory.

Measured with a 256 MiB job, the add-on was held at 3 MiB and could map nothing more, and the program stopped at 240 MiB. The memory the two processes can map can therefore never pass the job's limit. This works without control groups, which an ordinary user cannot always use.

The kernel's own memory for a process is not in that count. It is bounded by other limits: 256 threads and 64 descriptors. The limit counts reserved address space, so a runtime that reserves a large range at start needs a larger limit.

Files are the second place to hide memory or disk space. Without `memfd_create`, `O_TMPFILE` and removal, every byte an add-on writes is in a file the core can see in the staging folder. The file-size limit holds for each file, not for their sum (40 files of 8 MiB passed a limit of 8 MiB), so the core must count files and allocated blocks while the job runs. Between two counts an add-on can write more than its limit. On a staging folder in memory, what it writes takes up memory.

### Ways around a simpler recipe

| Way around the simpler recipe | Protection |
|---|---|
| A second thread could `exec` the add-on again. The parent-death signal belongs to a thread, so the new process outlived a killed launcher | The launcher refuses every `execve` after the first |
| 12,000 threads used about 290 MB of kernel memory under a 32 MiB limit | The launcher refuses new threads from 128 on, which keeps the process below 256 |
| `fallocate` with `FALLOC_FL_KEEP_SIZE` took 1 GiB of disk despite the file-size limit | Refused by the filter |
| With the user's terminal as standard error, `O_ASYNC` made the kernel send the launcher a deadly signal | Refused by the filter, and no terminal is passed on |
| The proof accepted a rule set that did not handle writing, and the add-on emptied the input | The proof tries to write, truncate and create |

The attacks were repeated against the [recipe above](#mechanism-in-the-order-it-is-applied) as an ordinary user and as root on 6.18, and all failed. On 6.2, 6.8 and 7.0 they were repeated too, except the terminal one.

### Consequences for the design

- A system library folder is readable by a dynamically linked add-on. It holds no user data. A static add-on is given none of it.
- The loader named inside an executable is untrusted: only a loader inside a system library folder gets a rule.
- The parent-death signal follows the thread that started the add-on, so that thread must stay until the job ends.
- If another filter in the add-on's process already uses a listener, the kernel refuses a second one, and the start is refused.
- The runner crate depends on `libc` directly, for system-call numbers and structures. The dependency adds no new crate to `Cargo.lock`.

### The runner's own code

The recipe is built in `addon-runner/src/linux/`. Its tests in `addon-runner/tests/linux_sandbox.rs` start a fake add-on that tries the 83 things of the probe and reports what got through. The fake add-on also tries two more: opening the add-on's own folder, and opening a file in it that the manifest does not list. Those two checks ran on 6.18.44 only. The tests in `addon-runner/src/linux/tests.rs` leave out parts of the protection and check that the start is refused.

| Where | Result |
|---|---|
| 5.4.0-216, 5.15.0-217, 5.19.0-50, in an emulator | every start refused with `sandbox-unavailable` and a message that names Linux 6.2 |
| 6.2.0-39, 6.8.0-163, 7.0.0-56, in an emulator | all sandbox tests pass |
| 6.18.44, as root and as an ordinary user | all sandbox tests pass |
| 6.18.44, inside `bubblewrap` with new user, process and network namespaces | all sandbox tests pass |

A failure before `exec` is reported as `sandbox-unavailable` with the number of the step, or without a number when the start ended before it could report one. Steps 1 to 8 have the numbers of the [mechanism](#mechanism-in-the-order-it-is-applied). The proof uses four numbers: 9 for the sockets, 10 for the files, 11 for creating a process, and 12 for a last check that the filter refuses a `prctl` call.

A program that cannot be started although the protection was complete is `addon-crashed`. So is a file that is not a program for 64-bit x86 Linux, or one that names a loader outside the system library folders: the runner refuses both before it prepares the protection.

### Known limits of the protection

- An add-on can read the target of a symbolic link whose path it guesses.
- A dynamically linked add-on can load any library or program from the system library folders into its own process. It gains nothing: the protection stays.
- The input's descriptor shares its position and flags with the one it was copied from, so the core must open the input again for its own reading.
- An add-on can ask for the size and times of a file whose path it guesses, because no Landlock version controls that call. It cannot read such a file, or list a folder outside its staging folder and the system library folders.
- It can read the path of its own input from the system. Only the output file could carry that out, and it stays with the user.
- Processor side channels are not addressed.

### Not tested

The protection was not tested:

- on the 64-bit ARM architecture or any other processor except x86-64. Add-ons are refused on those, and ARM stays refused until the protection has been run there
- in a real Flatpak or Snap
- on a distribution with another main security module enforcing a policy
- on a hardened kernel, including a distribution's own
- on any kernel between those in the tables

## Sandbox findings: Windows

Add-ons are refused on Windows in v0.2, with `sandbox-unavailable`. The protection is not built, because two rules of this record cannot be shown to hold: not every socket family is refused, and the add-on can write outside the staging folder.

The evidence is a probe kept outside the repository, run on 2026-12-30 on one machine with Windows 11 Home, build 26300, as an ordinary user. Windows 10 was not exercised, and no other build of Windows 11.

### Windows mechanism that was tried

The probe started the program suspended in a container profile without a capability, with these process attributes:

- the container identity
- a list of exactly three inherited handles
- a Job Object: one process, 256 MiB, 4 seconds of processor time, kill on close, and in some runs every user-interface limit
- the restricted child-process policy

The strict container also opts out of the rights Windows gives to all application packages. The plain container does not.

### What the Windows probe showed

| Question | Plain container | Strict container |
|---|---|---|
| IPv4 and IPv6 sockets | Can be created. A connection to the launcher over loopback did not arrive, but over IPv4 the program can bind, listen and connect to itself (IPv6 to itself was not tried). A multicast send was accepted; whether it left the machine was not checked | Refused by the socket driver itself, also when the program goes around the socket library (`0xC0000022`) |
| Local (`AF_UNIX`) sockets | Can be created, and connect to a socket of the launcher in the staging folder | The driver still opens an endpoint. Whether it can connect was not shown |
| Hyper-V (`AF_HYPERV`) sockets | Can be created. A connection to the launcher is refused (10013); outside the container the same call connects | The driver still opens an endpoint. Whether it can connect was not shown |
| Bluetooth sockets | Can be created | No endpoint. The machine gave the same answer outside the container, so this shows nothing |
| The user's files, their folder, `C:\ProgramData`, another process, a named pipe, an administrative network share | Refused | Refused |
| The user's environment variables in the registry | Can be read | Refused |
| The system and program folders | Can be read and listed, which tells an add-on what is installed | The same |
| Starting a program | Refused (error 367) | Refused (error 367) |
| Text of the clipboard, a picture of the screen, the title of the front window | All three can be read | All three can be read |

No internet address was tried; the name `example.com` could not be looked up from either container. One run of the strict container with the user-interface limits refused every request to the socket driver, with `0xC0000005`. A later run with the limits did not repeat this, and the cause is unknown.

With the user-interface limits, a window station and a desktop of its own, the strict container could read neither the clipboard, nor the screen, nor the window title. The limits alone still allowed the picture of the screen. Turning off the graphics calls of the kernel is no way out: a program that links the ordinary window library then does not start.

Other results:

| Subject | Result |
|---|---|
| Input | An inherited read-only handle works. Writing, truncating, deleting, changing times or attributes and opening the file again for writing were refused, and its permissions and time were the same afterward |
| A program outside the system folders | It started from a folder that gives the container no right, without a change to any permission, because the launcher opens it. A program that loads its own libraries from such a folder was not tried |
| A copy of the input for a program that needs a path | 5 ms for 10 MiB, about 50 ms for 100 MiB and 350 ms for 1,000 MiB, on this machine's internal drive with the file in the cache |
| Proof at start | The container, its identity, zero capabilities, the job, its limits and the child-process policy can all be read back while the program is still suspended. The question whether the container is the strict one was answered with an error (87), so that part has no proof yet |
| Limits | Memory stopped at 254 of 256 MiB. The time limit ended the program. Kill on close and the one-process limit were set and read back, but not exercised on their own. A Job Object has no limit for the size of a file |

### Why this is not enough

1. Every socket family has to be refused. In the strict container two are not (`AF_UNIX` and `AF_HYPERV`), and no process attribute that was tried turns them off.
2. The probe started a program only with a registered container profile. Whether a program can start without one is open: that was not tried with the environment in which later starts worked. With a profile, Windows gives the add-on a data folder of its own under the user's `Packages` folder. The add-on wrote there, outside the staging folder, where the core does not count its bytes. The profile is also an entry in the user's account that would stay behind if Iqleb were killed (not tried).
3. The staging folder gave more than the contract allows: a folder, a second name for a file and a hidden stream could be created. Narrower rights might stop this; that was not tried.

### What would reopen it

Reopening the question for Windows needs all of these:

- a change of this record's rule, so that "no socket can reach anything" is enough in place of "no socket can be created"
- a proof that the two open families reach nothing in the strict container
- a way to close the data folder
- a run on Windows 10

The cost of the start, about 75 to 145 ms without creating the profile, is no obstacle.

## What would change this decision

| Trigger | Effect |
|---|---|
| The sandbox measurement (phase 1) cannot deny the network on a platform | Add-on routes are refused there; the plan loses that platform's sandbox phase |
| A supported macOS mechanism for confining a helper appears | Reopen phase 8, the macOS sandbox |
| A qualifying WebAssembly runtime within dependency rules 9 and 10 | Reopen option B, a WebAssembly component, as a second transport |
| Legal advice against publishing a bridge | Phase 13, the media bridge, becomes documentation of the protocol only; third parties may still write add-ons |

## Verification limits

| Subject | Evidence |
|---|---|
| Linux sandbox | Measured on 2026-12-24 on one machine ([findings](#sandbox-findings-linux)). Release builds were traced the same day ([offline proof](../../security/add-on-proof.md)) |
| Windows mechanism | Measured on 2026-12-30 on one machine with Windows 11 ([findings](#sandbox-findings-windows)) |
| Windows 10 | Not measured |
| The parts of the [sandbox table](#sandbox-per-platform) that were not measured | Public operating-system documentation read on 2026-11-18. Whether a supported macOS mechanism exists was not confirmed from a primary source and is in the scope of phase 1 |
| The license and patent table | Restates the evidence of the [media engine](media-engine.md) and [image codec](image-codec-backends.md) decisions and adds no new primary source |
