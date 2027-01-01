# Windows imports: the refused libraries

This page describes the static check that reads which libraries the Windows
binaries import, the libraries it refuses, and the measured imports of the
shipped files.

Iqleb converts files offline. A Windows binary whose import table names no
networking library cannot open a connection through that library.
`cargo xtask check-pe-imports <file>...` reads the import table and the
delay-load import table of a PE32 or PE32+ file, and fails when either names a
library on [the refused list](#the-refused-list).

```
cargo xtask check-pe-imports target/release/iqleb.exe target/release/iqleb_shell_ext.dll target/release/iqleb-app.exe
```

`--report` prints every imported library and exits 0 even when one is refused.

The same check refuses the Visual C++ runtime, which is not part of Windows
([below](#the-visual-c-runtime)).

## Where the check runs

| Where | Files it checks | When |
|---|---|---|
| The Windows release job (`.github/workflows/release.yml`) | `target/release/iqleb.exe`, `target/release/iqleb_shell_ext.dll`, `target/release/iqleb-app.exe` | Right after the release build, so a refused import in any shipped binary fails the release before anything is packed or signed |
| `scripts/windows/build-and-package.ps1 -Installer` | The same three files | Right after it builds the installer |
| `scripts/windows/build-store-msix.ps1` | The same three files, from the release folder it packages | Before it stages the package |
| The `pe-imports` step of the full preflight, on a Windows host | `target/debug/iqleb.exe`, `target/debug/iqleb_shell_ext.dll` | After `cargo build --locked -p iqleb-cli -p iqleb-shell-ext` |

On a Linux or macOS host the preflight step prints
`SKIP  pe-imports  — Windows host only ...`. The GNU target that a Linux host can
cross-build imports `WS2_32.dll` through the standard library
([GNU target](#gnu-target)), so the step would fail for a reason no shipped file
has.

## The refused list

The single list is `REFUSED` in `xtask/src/pe_imports.rs`. A name matches
case-insensitively, with or without the `.dll` suffix.

| Library | Why it is refused |
|---|---|
| `ws2_32` | Winsock 2: sockets |
| `wsock32` | Winsock 1.1: sockets |
| `mswsock` | Winsock extensions: overlapped and accepted sockets |
| `winhttp` | WinHTTP: HTTP client |
| `wininet` | WinINet: HTTP, HTTPS and FTP client |
| `urlmon` | URL monikers: downloads by URL |
| `dnsapi` | DNS client: name resolution |
| `httpapi` | HTTP Server API: listening for requests |
| `webservices` | Windows Web Services: SOAP and HTTP client |

Two kinds of library are left out on purpose. Either kind joins the list only
with evidence, recorded on an issue, that the library belongs there.

- `iphlpapi`, `netapi32` and `mpr` have uses that are not a connection (adapter
  information, account and share management). Refusing them would flag binaries
  for reasons unrelated to the offline claim.
- Nothing on this page shows that any `api-ms-win-*` forwarder carries a
  networking function. A name added without that evidence would be a guess.

### `ws2_32` has no exception

`ws2_32` is refused even though the Rust standard library can import it. The
shipped MSVC binaries do not import it, and the standard library imports it only
on the GNU target, which Iqleb does not ship. Allowing it would take one change in
two places: the `ws2_32` entry of `REFUSED` in `xtask/src/pe_imports.rs` and the
row in the table above.

## The Visual C++ runtime

`VCRUNTIME140.dll` and its companions come with Visual Studio or the Visual
C++ Redistributable, not with Windows. A binary that imports one does not
start on a PC without them, and Iqleb neither bundles nor downloads them, so the
check refuses them. The list is `REFUSED_RUNTIMES` in `xtask/src/pe_imports.rs`.

| Prefix | Library |
|---|---|
| `vcruntime` | Visual C++ runtime |
| `msvcp` | Visual C++ standard library |
| `msvcr` | Visual C++ runtime before 2015 |
| `concrt` | Concurrency runtime |
| `vccorlib` | WinRT support |
| `vcomp` | OpenMP runtime |

A version digit must follow the prefix, so `msvcr` refuses `msvcr120.dll` and
leaves `msvcrt.dll`, which Windows has. `msvcp60.dll` and `msvcp110_win.dll`
are part of Windows too and are accepted by name.

### How the binaries avoid it

`.cargo/config.toml` builds every `x86_64-pc-windows-msvc` binary with
`-C target-feature=+crt-static`, which links the C runtime and its start-up
code into the file. The `cc` crate reads the same setting and compiles the C
dependencies with `/MT`. `iqleb-app.exe` does not depend on the setting, because
`tauri-build` links the Visual C++ runtime into it by itself.

A `RUSTFLAGS` variable replaces that setting instead of adding to it. A build
that sets one brings the import back, and the check then fails.

## What the check cannot see

The check reads import tables only. A library loaded at run time with
`LoadLibrary` and a string is invisible to it, as is a statically linked
network stack. It supports the offline rule in
[product boundaries](../architecture/product-boundaries.md); it does not prove it.

## Limits on what the file declares

The sizes the check works with come from the file, so each has a limit, and a
file past a limit is refused with a message that names it instead of being
read further. The limits are constants in `xtask/src/pe_imports.rs`.

| What | Limit | Past the limit |
|---|---|---|
| Section headers (`MAX_SECTIONS`) | 96, the Windows loader's own limit | `unsupported PE file: 97 sections, the limit is 96` |
| Imported plus delay-loaded libraries (`MAX_IMPORTS`) | 1024 | `unsupported PE file: more than 1024 imported libraries` |
| Bytes in a library name (`MAX_NAME`) | 255 | `malformed PE file: library name at <offset> is not terminated` |

The check also applies these rules to the structure of the file:

- A data directory is read when its index is below the count the optional header
  declares. A directory the count covers but the optional header's declared size
  does not hold is refused as malformed.
- An address is mapped to a file offset through the bytes a section holds in the
  file (its raw size), so an address in the part of a section that exists in
  memory alone is refused.
- A read past the end of the file is refused as truncated.
- A delay-load descriptor that uses addresses instead of RVAs is refused as
  unsupported.

## Measured results

### Static C runtime

Measured on 2026-12-23 on Windows 11 (10.0.26300, x64) with rustc 1.100.1
(20ddd0171 2026-11-25), release profile, with the static C runtime that the
repository builds use. The commands below exited 0. Neither the Visual C++
runtime nor an `api-ms-win-crt-*` library is in `iqleb.exe` or
`iqleb_shell_ext.dll`.

```
cargo build --release --locked -p iqleb -p iqleb-cli -p iqleb-shell-ext --features iqleb/custom-protocol
cargo xtask check-pe-imports target/release/iqleb.exe target/release/iqleb_shell_ext.dll target/release/iqleb-app.exe
```

```
target/release/iqleb.exe: 5 imported libraries (0 delay-loaded)
  import kernel32.dll
  import bcryptprimitives.dll
  import pdh.dll
  import ntdll.dll
  import api-ms-win-core-synch-l1-2-0.dll
target/release/iqleb_shell_ext.dll: 7 imported libraries (0 delay-loaded)
  import kernel32.dll
  import combase.dll
  import user32.dll
  import shlwapi.dll
  import oleaut32.dll
  import api-ms-win-core-synch-l1-2-0.dll
  import ntdll.dll
target/release/iqleb-app.exe: 27 imported libraries (0 delay-loaded)
  import ntdll.dll
  import kernel32.dll
  import bcryptprimitives.dll
  import user32.dll
  import gdi32.dll
  import combase.dll
  import ole32.dll
  import comctl32.dll
  import shell32.dll
  import dwmapi.dll
  import oleaut32.dll
  import ADVAPI32.dll
  import shlwapi.dll
  import api-ms-win-core-synch-l1-2-0.dll
  import imm32.dll
  import pdh.dll
  import api-ms-win-core-winrt-l1-1-0.dll
  import api-ms-win-core-winrt-error-l1-1-0.dll
  import api-ms-win-crt-runtime-l1-1-0.dll
  import api-ms-win-crt-heap-l1-1-0.dll
  import api-ms-win-crt-math-l1-1-0.dll
  import api-ms-win-crt-time-l1-1-0.dll
  import api-ms-win-crt-convert-l1-1-0.dll
  import api-ms-win-crt-string-l1-1-0.dll
  import api-ms-win-crt-utility-l1-1-0.dll
  import api-ms-win-crt-stdio-l1-1-0.dll
  import api-ms-win-crt-locale-l1-1-0.dll
```

A list can name one library twice, such as `kernel32.dll` and `KERNEL32.dll`:
the check prints import descriptors, not distinct libraries.

### Without the static C runtime

The same three files were also built with rustc 1.97.0 on Windows 11 in November
2026 without the static runtime.

- None of them imported a networking library on the refused list. The name
  `ws2_32` in `iqleb.exe` and `iqleb_shell_ext.dll`, and all nine networking
  names in `iqleb-app.exe`, occurred nowhere in the files' bytes.
- The check refuses that `iqleb.exe` and `iqleb_shell_ext.dll` for
  `VCRUNTIME140.dll`.
- A one-line `fn main() { println!("hi"); }` built with `rustc -O` for the MSVC
  target imports no networking library, unlike on the GNU target below.
- These builds used plain `cargo build`. The release job uses
  `cargo auditable build`, which embeds the dependency list in a linker section
  and is not expected to change imports. That was not measured.
- The files were unsigned. Signing does not change the import table.

### Which imports come from the web-view host

The web-view host here means the code that embeds WebView2: the static loader
`WebView2LoaderStatic.lib` that `webview2-com-sys` 0.39.1 links on the MSVC
target, the `webview2-com` 0.39.1 crate, and `wry` 0.57.0.

The measurement used the `iqleb-app.exe` built
[without the static C runtime](#without-the-static-c-runtime). The report names
libraries only, so a script read the functions under each import descriptor of the
file (426 functions over the 29 descriptors). Then:

- The loader's share is the set of `__imp_` symbols in
  `x64/WebView2LoaderStatic.lib` (SHA-256
  `89c6b872783b8f6c3cedbff618adb42082d455c615453ae10cfc753f1e8f25d8`): 25
  functions, all 25 present in the executable's import table.
- Each imported function was searched by name in the source of every crate in
  the `iqleb` package's Windows dependency closure
  (`cargo metadata --locked --filter-platform x86_64-pc-windows-msvc`),
  leaving out the binding crates `windows`, `windows-sys` and
  `webview2-com-sys`, which declare every function. The `winapi` binding crate
  was searched and is not counted as a caller below.

A name in a crate's source shows that the crate can call the function. It does
not show that the call survived linking. Where several crates name one
function the import is shared, and the table says so instead of picking one.

| Library | Functions | Web-view host | Other code that names them |
|---|---|---|---|
| `ADVAPI32.dll` | 4 | all 4 (`EventRegister`, `EventUnregister`, `EventSetInformation`, `EventWriteTransfer`): the loader's event tracing | none |
| `shlwapi.dll` | 1 | `SHCreateMemStream`: `wry` only | none |
| `advapi32.dll` | 10 | the loader's 4 registry reads (`RegOpenKeyExW`, `RegGetValueW`, `RegQueryValueExW`, `RegCloseKey`), which locate the installed WebView2 runtime | `winreg`, used by Iqleb's `src-tauri/src/shell/registry.rs`; `tao`, `open`, `sysinfo` |
| `combase.dll` | 4 | `CoTaskMemAlloc`, `CoTaskMemFree`: the loader and `webview2-com` | `windows-core`, Iqleb's own code, `rfd` |
| `ole32.dll` | 7 | `RegisterDragDrop`, `RevokeDragDrop`, `CoInitializeEx`: `wry` | `tao`, Iqleb's own code, `rfd`, `tauri-plugin-opener` |
| `shell32.dll` | 11 | `DragQueryFileW`, `DragFinish`: `wry` | `tao`, `muda`, `rfd`, `tauri-plugin-opener`, `dirs-sys`, Iqleb's own code (`SHCreateItemFromParsingName`) |
| `comctl32.dll` | 4 | the 3 window-subclass functions: `wry` | `muda`, `tauri-runtime-wry`, `rfd` |
| `gdi32.dll` | 13 | `GetDeviceCaps`: `wry` | `muda`, `tao`, `softbuffer`, `tauri`, `tauri-runtime-wry` |
| `user32.dll` | 122 | 23 named by `wry` or `webview2-com`, 5 of them by no other crate (`GetWindow`, `SetParent`, `EnumChildWindows`, `DispatchMessageA`, `GetMessageA`) | `tao`, `muda`, `tauri-runtime-wry`, `rfd`; Iqleb's own code (`MessageBoxW`) |
| `kernel32.dll`, `KERNEL32.dll` | 135 and 6 | 15 loader functions (file, module, heap, environment and debug-output calls, among them `LoadLibraryExW` and `GetProcAddress`), and 6 named by `wry`, 2 of them by no other crate (`LCIDToLocaleName`, `GetUserDefaultUILanguage`) | the Rust standard library, the C runtime start-up code, Iqleb's own code (`AttachConsole`, `GetCurrentApplicationUserModelId`, among others) |
| `dwmapi.dll` | 3 | none | `tao`, `window-vibrancy`, `tauri-runtime-wry`: window frame, not web view |
| `imm32.dll` | 3 | none | `tao`: keyboard input methods |
| `oleaut32.dll` | 4 | none | `windows-result`, `windows-strings`: COM error and string support |
| `api-ms-win-core-winrt-l1-1-0.dll`, `api-ms-win-core-winrt-error-l1-1-0.dll` | 1 each | none | `windows-core`, `windows-result`: WinRT activation, which Iqleb's `src-tauri/src/packaged_menu.rs` uses for package registration |
| `ntdll.dll` | 6 | none | `ntapi`, `mio`, `sysinfo`, `windows-version`, Iqleb's own code (`RtlGetVersion`) |
| `pdh.dll`, `bcryptprimitives.dll`, `api-ms-win-core-synch-l1-2-0.dll` | 2, 1, 3 | none | `sysinfo`, `getrandom`, `parking_lot_core`; all three are in `iqleb.exe` too |
| nine `api-ms-win-crt-*` | 85 | not attributed | the C runtime, which the loader's C++ code and the Rust code both use |

The table shows:

- Two descriptors, `ADVAPI32.dll` and `shlwapi.dll`, are there for the web-view
  host alone.
- Eight more libraries carry web-view host functions next to other code's.
- The remaining libraries are named by no web-view host code, except the C
  runtime, whose functions are not attributed.
- No library is one that only Iqleb's own code names. Every library its code
  names is also named by a dependency.

### What the imports do not show about the web view

The WebView2 runtime is not in the import table at all. The loader finds the
installed runtime through the registry and loads its client library at run time
with `LoadLibraryExW`. The name `EmbeddedBrowserWebView` is in the executable as a
UTF-16 string three times and in no import descriptor.

The runtime then renders in separate `msedgewebview2.exe` processes. Those
processes are a web browser engine with their own network stack, so a clean
import table for `iqleb-app.exe` says nothing about what the web view's processes
are able to do. This is the run-time loading case in
[What the check cannot see](#what-the-check-cannot-see). What limits the requests
a page inside the web view may make is the content security policy in
`src-tauri/tauri.conf.json`, not this check.

The executable was not run for this measurement. The run-time load and the child
processes are described from the loader's imports and the string above, not
observed.

### GNU target

Measured on Linux with `cargo build -p iqleb-cli --target x86_64-pc-windows-gnu --locked`
(rustc 1.97.0, debug profile, mingw-w64 linker). This is the GNU target, not
the MSVC release binary the release job ships, so it is evidence about the
standard library's behavior, not a release result.

- `iqleb.exe` (GNU, debug) imports 22 library entries and no delay-loaded
  library. `cargo xtask check-pe-imports` fails on it: `WS2_32.dll` is imported.
  The other entries are `kernel32`, `advapi32`, `ntdll`, `bcryptprimitives`,
  `pdh`, `powrprof`, `psapi`, `shell32`, `oleaut32`, `userenv`, `msvcrt` and
  two `api-ms-win-core-*` forwarders. `objdump -p` lists the same libraries.
- A one-line `fn main() { println!("hi"); }` built the same way, with `-O`,
  also imports `WS2_32.dll`. The import therefore comes from the Rust standard
  library for this target, not from Iqleb code, and a plain ban on `ws2_32`
  fails every binary built this way. Repeated on 2026-11-20 with
  `rustc -O --target x86_64-pc-windows-gnu` and `x86_64-w64-mingw32-objdump -p`:
  seven libraries, `WS2_32.dll` among them.
- Iqleb ships no GNU-target binary, so this result does not fail a release.

### Runs of the check on Windows

The preflight step ran on Windows on 2026-11-23, and the release-job step in a dry
run on 2026-12-05.

## Tests

`xtask/tests/pe_imports.rs` builds minimal PE32 and PE32+ images in test code:
one with no refused import, one importing `ws2_32`, one with a delay-loaded
`winhttp`, a truncated image cut at several offsets, and a file that is not a
PE image. The check fails on each image that imports a listed library.

Each limit above has a test at the limit and one step past it:

- `a_section_table_of_96_entries_is_read_and_97_is_refused`
- `an_import_table_of_1024_libraries_is_read_and_1025_is_refused`
- `a_library_name_of_255_bytes_is_read_and_256_is_refused`
- `a_name_address_is_accepted_on_the_first_and_last_byte_of_a_section_only`
- `a_directory_past_the_declared_directory_count_is_not_read`
- `a_directory_that_ends_with_the_optional_header_is_read_and_one_byte_short_is_refused`

`xtask/tests/pe_imports_runtime.rs` covers the Visual C++ runtime list. Its test
`a_workspace_binary_imports_no_visual_cpp_runtime` reads a binary of the same
build on a Windows host.
