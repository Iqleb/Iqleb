# DOCX writer containment

The DOCX writer takes Iqleb's own in-memory document model, never OOXML from the
input file.
Model strings, media bytes, links and destination I/O are still treated as
untrusted operation inputs.

## Before staging

The writer validates model invariants and refuses:

- XML 1.0 control characters;
- link targets over 2,048 bytes, or other than `http`, `https`, simple `mailto` or a
  same-document `#fragment` (written as `w:hyperlink w:anchor`), as defined in
  [links](05-markdown-adapter-enforcement.md#links-and-unsupported-content);
- non-local media references;
- embedded media, headers or footers in the model that no content refers to;
- unsupported or mismatched media.

It never uses a model ID or link value as a ZIP part name. The supported media set
is PNG and JPEG with checked headers and a 64 MiB retained-media cap.

## Staging and commit

The writer creates a private `TempDir` package with fixed OOXML part ordering,
relationship IDs, ZIP timestamps and permissions. It validates the completed
package through the same DOCX ZIP, XML and relationship boundary and reopens it
through the DOCX reader. Only then does it copy the package into Iqleb's
same-directory atomic-output guard.

Any validation, reopen, write or copy failure drops both the staging directory and
the uncommitted output guard, and preserves any old destination bytes.
