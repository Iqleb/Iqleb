# Threat model and trust boundary

This page says what the document adapters treat as hostile and where the checks
sit. Every rich-document byte, package path, XML event, relationship, PDF
object, decoded stream and helper output is attacker controlled.

A small file may:

- lie about sizes;
- multiply work through compression or references;
- traverse outside a staging directory;
- request network or local-file access;
- form a recursive graph;
- trigger a parser panic;
- leave executable or partial output behind.

For document packages and PDF files, the shared boundary therefore sits before and
around the adapter. The [Markdown](05-markdown-adapter-enforcement.md),
[HTML](12-html-reader-enforcement.md) and [mail](13-mail-reader-enforcement.md)
readers work on text in memory and enforce their own limits.

```text
read-only local input
  -> strict raw/package preflight
  -> cooperative cancellation/deadline checkpoints
  -> bounded parser accounting and external-content refusal
  -> private staging directory, removed when the operation ends
  -> independent output validation
  -> atomic destination commit, outside this layer
```

The input stays read-only, and this layer commits no destination. No code here
opens a socket, resolves a URL, downloads a backend, runs macros or launches an
executable.
