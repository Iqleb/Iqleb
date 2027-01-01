# Helper and packaging contract

The helper boundary is deliberately capability-neutral: it accepts a local
input handle, declared input/output formats, fixed resource limits, and a
private staging directory; it returns a result, structured backend diagnostics,
and at most a validated staged output. It must not accept a shell fragment,
URL, or arbitrary command path.

Before `soffice` or a PDFium sidecar can be enabled, the shared helper must:

- resolve only an explicitly configured or packaged executable and verify its
  version and hash; it never searches the network or installs software;
- pass a literal argument vector, scrub environment variables, create a fresh
  private user profile and staging directory per job, and use read-only input;
- deny network access at the operating-system sandbox layer, disable macros
  and external updates, and treat external relationships, active content,
  encrypted input, and password prompts as refusal conditions;
- enforce per-job wall-clock, CPU, RSS, output-file, stdout/stderr, page/slide,
  and child-process limits; cancellation kills the complete process tree and
  cleanup runs for success, error, timeout, and cancellation;
- validate the staged output with an independent parser or controlled reopen
  before the normal atomic destination commit; and
- ship only a separately versioned optional sidecar package. A PDFium package
  needs its exact revision, SHA-256, SBOM, and every third-party notice.
  LibreOffice stays explicitly user-installed until a separate legal,
  reproducible multi-platform bundle decision is approved.

This boundary preserves the offline product rule: a local helper may process a
local file, but it receives no network capability and Iqleb does no runtime
download, telemetry, cloud conversion, or OAuth.
