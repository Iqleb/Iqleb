# Visual/pixel-faithful

This page defines the visual/pixel-faithful profile. The profile is deferred, and
no route claims it.

The profile means that a controlled renderer preserves the appearance of
supported fixtures within documented visual tolerances under a specified backend
version, font set, operating system, and resolution. It requires visual
regression tests and a reproducible rendering environment.

"Pixel-faithful" never means byte-identical output, unlimited Word/PowerPoint
compatibility, or exact pixels across arbitrary viewers and missing fonts. No
route may use this label until it defines a measurable tolerance and proves it
against representative fixtures.

This contract selects no rendering backend for documents, and
[PDF page rendering](../../decisions/pdf-page-rendering.md) is unsupported for
now. Presentations have an in-process renderer for a documented subset, with its
own [measured thresholds](../../slide-rendering.md#fidelity-measurement).
