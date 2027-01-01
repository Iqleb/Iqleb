# Part 1 — Prerequisites (one-time)

This page lists the tools that the build and the tests need.

Skip anything already installed and working.

1. **Git** — [git-scm.com](https://git-scm.com/download/win), default
   options.
2. **Rust** — `rustup-init.exe` from [rustup.rs](https://rustup.rs),
   default installation. Needs the C++ linker from step 4 — if `rustup-init`
   warns about missing "Visual C++ Build Tools", do step 4 first, then
   re-run. Verify in a **new** PowerShell window: `rustc --version` and
   `cargo --version` both print a version. If `cargo` is blocked by Smart
   App Control instead, see
   [`windows-smart-app-control.md`](../windows-smart-app-control.md).
3. **Node.js + pnpm** — Node.js LTS from [nodejs.org](https://nodejs.org),
   then in a new PowerShell window: `npm install -g corepack` (Node 25 and
   later do not bundle it), `corepack enable pnpm` and `pnpm --version`. (The context-menu
   build shares a pipeline with the desktop app, which needs the frontend toolchain.)
4. **Visual Studio Build Tools** — from
   [visualstudio.microsoft.com/visual-cpp-build-tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/),
   check **"Desktop development with C++"** with its default optional
   components (they include the Windows SDK, which provides `makeappx.exe`
   and `signtool.exe`). Several GB, 15–30 minutes. Restart if prompted.
5. **Developer Mode** — **Settings** → **System** → **Advanced** → **For
   developers** → on (before Windows 11 25H2: the **For developers** page). Sparse packages
   signed by a local test certificate (never chained to a public CA) need it to
   register.
6. **Windows build check** — **Settings** → **System** → **About**: OS
   Build must be `22000+`. Below that the feature is a no-op by design
   (the registry-based menu applies instead). The package built here is x64 only;
   [arm64 is deferred](../windows-context-menu/5-windows-11-architecture-iexplorercommand--sparse-msix/4-sparse-msix-packaging-package-with-external.md).
