# Helper and packaging contract

This page states what a local helper program, such as `soffice` or a PDFium sidecar, must satisfy before Iqleb may run it. No helper for document or presentation conversion, such as these two, is built or enabled.

The only helpers Iqleb starts are [add-on processes](../../../security/document-processing/10-local-helper-contract-and-platform-boundary.md). An add-on is a separate program that the user installs and enables, and Iqleb runs it in a sandbox. On the command line, add-ons are built for Linux x86-64 with kernel 6.2 or later, and every other system refuses them with `sandbox-unavailable`. The [add-on system decision](../add-on-system.md) keeps the rules on this page for them but replaces the packaging model in [Packaging](#packaging): nothing is packaged with Iqleb.

## Boundary

The helper boundary is deliberately capability-neutral.

- It accepts a local input handle, declared input and output formats, fixed resource limits and a private staging directory.
- It returns a result, structured backend diagnostics and at most a validated staged output.
- It must not accept a shell fragment, URL or arbitrary command path.

This boundary preserves the offline product rule. A local helper may process a local file, but it receives no network capability, and Iqleb does no runtime download, telemetry, cloud conversion or OAuth.

## Requirements before a helper is enabled

The shared helper must meet all of these requirements.

- Executable: resolve only an explicitly configured or packaged executable, and verify its version and hash. It never searches the network or installs software.
- Process setup: pass a literal argument vector, scrub environment variables, create a fresh private user profile and staging directory for each job, and use read-only input.
- Isolation: deny network access at the operating-system sandbox layer, and disable macros and external updates.
- Refusals: treat external relationships, active content, encrypted input and password prompts as refusal conditions.
- Limits: enforce limits for each job on wall-clock time, CPU, RSS, output files, stdout and stderr, pages or slides, and child processes.
- Termination: cancellation kills the complete process tree, and cleanup runs for success, error, timeout and cancellation.
- Output: validate the staged output with an independent parser or a controlled reopen before the normal atomic destination commit.

### Packaging

- A helper ships only as a separately versioned optional sidecar package.
- A PDFium package needs its exact revision, SHA-256, SBOM and every third-party notice.
- LibreOffice stays explicitly user-installed until a separate legal, reproducible multi-platform bundle decision is approved.
